//! Adversarial-review regressions. Each case once demonstrated a real defect;
//! they now guard the fix so the invariant cannot silently regress.
//! Fixture-level only — no browser, sandbox, network or production claim.
use aiweb_core::action_status::{ActionStatus, WireEffectsState};
use aiweb_core::context::ContextRegistry;
use aiweb_core::effects::{BusinessOutcome, EffectLedger};
use aiweb_core::error_codes::{
    from_engine_error, http_status, retry_policy, ApiErrorCode, RetryPolicy,
};
use aiweb_core::event_cursor::Subscription;
use aiweb_core::locator::{resolve, use_locator, FixtureNode, FixtureTree, LocatorDesc, Mutation};
use aiweb_core::page::{compare_event_order, AgentLoop, EventClass};
use aiweb_core::snapshot::{SemanticNode, SnapshotStore};
use aiweb_core::storage_key::{PartitionHandle, PartitionKey, StorageRegistry};
use aiweb_core::types::{BootId, BootStamp, Generation, PageId, UtcTime, VersionVector};
use aiweb_core::EngineError;
use std::cmp::Ordering;

/// Generations are per-(tenant, site). A scoped drop must never destroy a
/// different tenant's partition that happens to share the same generation number.
#[test]
fn adversarial_scoped_drop_does_not_cross_tenants() {
    let mut reg = StorageRegistry::new();
    reg.create_partition(PartitionKey::new("A", "site", 1, 1).unwrap())
        .unwrap();
    reg.create_partition(PartitionKey::new("B", "site", 1, 1).unwrap())
        .unwrap();
    let ha = PartitionHandle::new("A", "site", 1, 1).unwrap();
    let hb = PartitionHandle::new("B", "site", 1, 1).unwrap();
    reg.write(&ha, "secret", vec![9]).unwrap();
    reg.write(&hb, "secret", vec![8]).unwrap();

    assert_eq!(reg.drop_partition(&ha), Ok(1));
    assert_eq!(reg.read(&ha, "secret"), Err(EngineError::Unauthorized));
    assert_eq!(reg.read(&hb, "secret"), Ok(Some(vec![8])));
}

/// A forged/stale handle must not be able to drop the active partition.
#[test]
fn adversarial_scoped_drop_rejects_stale_handle() {
    let mut reg = StorageRegistry::new();
    reg.create_partition(PartitionKey::new("t", "s", 2, 1).unwrap())
        .unwrap();
    let stale = PartitionHandle::new("t", "s", 1, 1).unwrap();
    assert_eq!(reg.drop_partition(&stale), Err(EngineError::StaleSnapshot));
    assert_eq!(reg.live_partitions(), 1);
}

/// Context identity must be validated consistently with PartitionKey.
#[test]
fn adversarial_context_rejects_empty_identity() {
    let mut reg = ContextRegistry::new();
    assert_eq!(
        reg.create("", "").err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        reg.create("t", "  ").err(),
        Some(EngineError::InvalidPrecondition)
    );
    assert_eq!(reg.live_count(), 0);
}

/// Cross-tenant dereference and policy denial are authorization failures (403),
/// not missing credentials (401). See DD 8.6.
#[test]
fn adversarial_unauthorized_maps_to_permission_denied() {
    let code = from_engine_error(&EngineError::Unauthorized);
    assert_eq!(code, ApiErrorCode::PermissionDenied);
    assert_eq!(http_status(code), 403);
    // NoRetry must still hold: a permission denial is not retried.
    assert_eq!(
        retry_policy(ApiErrorCode::PermissionDenied),
        RetryPolicy::NoRetry
    );
}

/// Replay must be bounded by the barrier captured at cursor issue time;
/// post-barrier events belong to the live tail, not the replay backlog.
#[test]
fn adversarial_resume_never_replays_post_barrier_events() {
    let mut sub = Subscription::new("t", "s", 1, 1, 10);
    sub.add_stream("t", "s", "page").unwrap();
    for _ in 0..3 {
        sub.emit("page", "before").unwrap();
    }
    let cursor = sub.issue_cursor("t", "s").unwrap();
    let barrier = cursor.barriers["page"];
    sub.emit("page", "after-B-1").unwrap();
    sub.emit("page", "after-B-2").unwrap();

    let replay = sub.resume(&cursor).unwrap();
    let max_seq = replay["page"].iter().map(|e| e.seq).max().unwrap_or(0);
    assert_eq!(max_seq, barrier);
    assert_eq!(replay["page"].len(), 3);
}

/// A cursor missing a per-stream barrier fails closed rather than replaying all.
#[test]
fn adversarial_resume_rejects_cursor_without_barrier() {
    let mut sub = Subscription::new("t", "s", 1, 1, 10);
    sub.add_stream("t", "s", "page").unwrap();
    sub.emit("page", "p").unwrap();
    let mut cursor = sub.issue_cursor("t", "s").unwrap();
    cursor.barriers.clear();
    assert_eq!(sub.resume(&cursor), Err(EngineError::InvalidPrecondition));
}

/// Wire status must never pair effects_state=uncertain with retry_safe=true,
/// even after trusted business reconciliation (found in red-green review).
#[test]
fn adversarial_uncertain_effect_never_retry_safe() {
    let mut ledger = EffectLedger::default();
    ledger.record_intent("e", "a").unwrap();
    ledger.dispatch_once("e").unwrap();
    ledger.mark_disconnect("e").unwrap();
    ledger.reconcile_business("e", true).unwrap();
    let status = ActionStatus::from_effect(ledger.get("e").unwrap(), "aiweb-native").unwrap();
    assert_eq!(status.effects_state, WireEffectsState::Uncertain);
    assert!(!status.retry_safe);
}

/// HTTP 200 remains transport evidence only; business success is never inferred.
#[test]
fn adversarial_http_200_is_not_business_success() {
    let mut ledger = EffectLedger::default();
    ledger.record_intent("e", "a").unwrap();
    ledger.dispatch_once("e").unwrap();
    ledger.observe_http_response("e").unwrap();
    assert_eq!(
        ledger.get("e").unwrap().business,
        BusinessOutcome::Unverified
    );
}

/// ADR-RED-001 draft: pages have NO global event order. Comparing events from
/// different pages must fail closed, never fabricate a cross-page ordering.
#[test]
fn adversarial_cross_page_event_order_rejected() {
    let mut l = AgentLoop::new();
    let pa = PageId::new("page-a").unwrap();
    let pb = PageId::new("page-b").unwrap();
    let a = l.enqueue(&pa, EventClass::Macrotask, "a");
    let b = l.enqueue(&pb, EventClass::Microtask, "b");
    assert_eq!(
        compare_event_order(&a, &b),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        compare_event_order(&b, &a),
        Err(EngineError::InvalidPrecondition)
    );
    // Within one page the seq order still holds; the guard is not vacuous.
    let c = l.enqueue(&pa, EventClass::Microtask, "c");
    assert_eq!(compare_event_order(&a, &c), Ok(Ordering::Less));
}

/// Concurrent version vectors are incomparable: diff must return Conflict in
/// BOTH directions instead of silently inventing a total order (ADR-DD-001).
#[test]
fn adversarial_concurrent_snapshot_diff_conflict() {
    let store = SnapshotStore;
    let stamp = BootStamp {
        boot_id: BootId::new("boot-1").unwrap(),
        time: UtcTime::new(10),
    };
    let mut va = VersionVector::new();
    va.set("actor-A", 1).unwrap();
    let mut vb = VersionVector::new();
    vb.set("actor-B", 1).unwrap();
    let a = store
        .capture(
            PageId::new("page-1").unwrap(),
            Generation::first(),
            Generation::first(),
            vec![SemanticNode::new("n1", "textbox", "x", "a")],
            va.clone(),
            stamp.clone(),
        )
        .unwrap();
    let b = store
        .capture(
            PageId::new("page-1").unwrap(),
            Generation::first(),
            Generation::first(),
            vec![SemanticNode::new("n1", "textbox", "x", "b")],
            vb.clone(),
            stamp.clone(),
        )
        .unwrap();
    assert_eq!(store.diff(&a, &b), Err(EngineError::Conflict));
    assert_eq!(store.diff(&b, &a), Err(EngineError::Conflict));
    // A causally ordered successor still diffs; the guard is not vacuous.
    let mut vc = va;
    vc.merge(&vb);
    let c = store
        .capture(
            PageId::new("page-1").unwrap(),
            Generation::first(),
            Generation::first(),
            vec![SemanticNode::new("n1", "textbox", "x", "c")],
            vc,
            stamp,
        )
        .unwrap();
    assert_eq!(store.diff(&a, &c).unwrap().changed.len(), 1);
}

/// DYNAMIC_LOCATOR fail-closed staleness: once the tree generation advances,
/// an old ResolvedLocator must be rejected even if its node still exists.
#[test]
fn adversarial_stale_locator_rejected_after_mutation() {
    let mut tree = FixtureTree::new();
    tree.mutate(Mutation::Insert(FixtureNode {
        node_id: "n1".into(),
        role: "textbox".into(),
        name: "email".into(),
        value: String::new(),
    }))
    .unwrap();
    let desc = LocatorDesc {
        node_id: Some("n1".into()),
        ..LocatorDesc::default()
    };
    let r = resolve(&tree, &desc).unwrap();
    assert!(use_locator(&tree, &r).is_ok());
    // The node survives the mutation, but the generation advanced: the old
    // locator must fail closed instead of silently reusing a stale handle.
    tree.mutate(Mutation::SetValue {
        node_id: "n1".into(),
        value: "typed".into(),
    })
    .unwrap();
    assert_eq!(use_locator(&tree, &r), Err(EngineError::StaleSnapshot));
    // Re-resolution binds to the new generation and succeeds again.
    let r2 = resolve(&tree, &desc).unwrap();
    assert_eq!(use_locator(&tree, &r2).unwrap().value, "typed");
}
