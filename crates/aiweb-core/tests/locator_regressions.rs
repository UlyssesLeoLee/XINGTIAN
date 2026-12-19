//! Integration red tests for P1-08 dynamic locator + strict CAS arbitration.
//!
//! fixture only; ADR-RED-002 not frozen; no real DOM.
//! All "concurrency" below is sequential submission against one arbiter.
use aiweb_core::locator::{
    resolve, use_locator, FixtureNode, FixtureTree, LocatorDesc, Mutation, WriteArbiter,
};
use aiweb_core::types::VersionVector;
use aiweb_core::EngineError;

fn node(id: &str, role: &str, name: &str) -> FixtureNode {
    FixtureNode {
        node_id: id.into(),
        role: role.into(),
        name: name.into(),
        value: String::new(),
    }
}

fn tree_with(nodes: Vec<FixtureNode>) -> FixtureTree {
    let mut tree = FixtureTree::new();
    for n in nodes {
        tree.mutate(Mutation::Insert(n)).unwrap();
    }
    tree
}

/// Red test 1: zero matches must fail closed with InvalidLocator.
#[test]
fn zero_match_rejected() {
    let tree = tree_with(vec![node("n1", "button", "OK")]);
    let desc = LocatorDesc {
        role: Some("checkbox".into()),
        ..LocatorDesc::default()
    };
    assert_eq!(resolve(&tree, &desc), Err(EngineError::InvalidLocator));
}

/// Red test 2: ambiguous multi-match must fail closed, never guess.
#[test]
fn ambiguous_multi_match_rejected() {
    let tree = tree_with(vec![node("n1", "button", "OK"), node("n2", "button", "OK")]);
    let desc = LocatorDesc {
        role: Some("button".into()),
        name: Some("OK".into()),
        ..LocatorDesc::default()
    };
    assert_eq!(resolve(&tree, &desc), Err(EngineError::InvalidLocator));
}

/// Red test 3: any tree mutation invalidates a previously resolved locator;
/// the caller must re-resolve (no cached stale element handles).
#[test]
fn stale_resolved_locator_after_mutation() {
    let mut tree = tree_with(vec![node("n1", "textbox", "query")]);
    let desc = LocatorDesc {
        name: Some("query".into()),
        ..LocatorDesc::default()
    };
    let resolved = resolve(&tree, &desc).unwrap();
    assert!(use_locator(&tree, &resolved).is_ok());
    tree.mutate(Mutation::SetValue {
        node_id: "n1".into(),
        value: "typed".into(),
    })
    .unwrap();
    assert_eq!(
        use_locator(&tree, &resolved),
        Err(EngineError::StaleSnapshot)
    );
    // Re-resolution against the new generation succeeds again.
    let fresh = resolve(&tree, &desc).unwrap();
    assert_eq!(use_locator(&tree, &fresh).unwrap().value, "typed");
}

/// Red test 4: strict CAS rejects any expected version that is not exactly
/// the current one (both behind and ahead).
#[test]
fn strict_cas_version_mismatch_rejected() {
    let mut arb = WriteArbiter::new();
    arb.register("n1", "old").unwrap();
    let v0 = arb.version("n1").unwrap();
    arb.write("n1", &v0, "first", "k1").unwrap();
    // Behind: old expected after a successful write.
    assert_eq!(
        arb.write("n1", &v0, "second", "k2"),
        Err(EngineError::Conflict)
    );
    // Ahead: a fabricated future version is also rejected.
    let mut ahead = arb.version("n1").unwrap();
    ahead.set("fixture-writer", 99).unwrap();
    assert_eq!(
        arb.write("n1", &ahead, "third", "k3"),
        Err(EngineError::Conflict)
    );
    assert_eq!(arb.value("n1").unwrap(), "first");
    assert_eq!(arb.dispatch_count(), 1);
}

/// Red test 5: two writers holding the same expected version — modeled as
/// sequential submissions, fixture has no real concurrency — exactly one
/// write succeeds and one dispatch is recorded.
#[test]
fn concurrent_double_write_single_winner() {
    let mut arb = WriteArbiter::new();
    arb.register("n1", "old").unwrap();
    let shared_expected = arb.version("n1").unwrap();
    // Writer A submits first and wins.
    assert_eq!(arb.write("n1", &shared_expected, "A", "ka"), Ok(()));
    // Writer B submits with the same stale expected and must lose.
    assert_eq!(
        arb.write("n1", &shared_expected, "B", "kb"),
        Err(EngineError::Conflict)
    );
    assert_eq!(arb.value("n1").unwrap(), "A");
    assert_eq!(arb.dispatch_count(), 1);
}

/// Red test 6: resubmitting a consumed idempotency key is rejected even when
/// the expected version is fresh.
#[test]
fn idempotency_key_reuse_rejected() {
    let mut arb = WriteArbiter::new();
    arb.register("n1", "old").unwrap();
    let v0 = arb.version("n1").unwrap();
    arb.write("n1", &v0, "first", "dup-key").unwrap();
    let v1 = arb.version("n1").unwrap();
    assert_eq!(
        arb.write("n1", &v1, "again", "dup-key"),
        Err(EngineError::IdempotencyKeyReuse)
    );
    assert_eq!(arb.value("n1").unwrap(), "first");
    assert_eq!(arb.dispatch_count(), 1);
}

/// Extra: an all-empty descriptor is an invalid precondition, not a wildcard.
#[test]
fn empty_descriptor_rejected() {
    let tree = tree_with(vec![node("n1", "button", "OK")]);
    assert_eq!(
        resolve(&tree, &LocatorDesc::default()),
        Err(EngineError::InvalidPrecondition)
    );
}

/// Extra: resolving by node_id after removal fails closed; no dispatch occurs
/// on any rejected arbiter write.
#[test]
fn removed_node_fails_closed_and_no_dispatch_on_reject() {
    let mut tree = tree_with(vec![node("n1", "button", "OK")]);
    tree.mutate(Mutation::Remove("n1".into())).unwrap();
    let desc = LocatorDesc {
        node_id: Some("n1".into()),
        ..LocatorDesc::default()
    };
    assert_eq!(resolve(&tree, &desc), Err(EngineError::InvalidLocator));

    let mut arb = WriteArbiter::new();
    arb.register("n1", "old").unwrap();
    let wrong = VersionVector::new();
    let mut bumped = wrong.clone();
    bumped.set("other-actor", 1).unwrap();
    assert_eq!(
        arb.write("n1", &bumped, "x", "k1"),
        Err(EngineError::Conflict)
    );
    assert_eq!(arb.dispatch_count(), 0);
}
