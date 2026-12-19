//! Page/realm generation and agent-loop ordering regressions (P1-06).
//! fixture only; ADR-RED-001 not frozen; no real event loop.
//! In-process model only: NOT browser/web-standard or real event-loop evidence.

use aiweb_core::page::{compare_event_order, AgentLoop, EventClass, PageRegistry};
use aiweb_core::types::{Generation, PageId};
use aiweb_core::EngineError;
use std::collections::BTreeSet;

#[test]
fn navigation_invalidates_old_handle_and_bumps_page_generation() {
    let mut registry = PageRegistry::new();
    let old = registry.create_page("tenant-A").unwrap();

    let new = registry.navigate("tenant-A", &old).unwrap();
    assert_eq!(new.page_id, old.page_id);
    assert_eq!(new.page_generation, old.page_generation.next().unwrap());
    assert_eq!(new.document_epoch, Generation::first());
    assert_ne!(new.realm_token, old.realm_token);

    // The pre-navigation handle is stale, the new one resolves.
    assert_eq!(
        registry.resolve("tenant-A", &old).err(),
        Some(EngineError::StaleSnapshot)
    );
    assert!(registry.resolve("tenant-A", &new).is_ok());
    assert_eq!(
        registry.navigate("tenant-A", &old),
        Err(EngineError::StaleSnapshot)
    );
}

#[test]
fn document_replacement_bumps_epoch_but_not_page_generation() {
    let mut registry = PageRegistry::new();
    let first = registry.create_page("tenant-A").unwrap();

    let second = registry.replace_document("tenant-A", &first).unwrap();
    assert_eq!(second.document_epoch, first.document_epoch.next().unwrap());
    assert_eq!(second.page_generation, first.page_generation);
    assert_ne!(second.realm_token, first.realm_token);
    assert_eq!(
        registry.resolve("tenant-A", &first).err(),
        Some(EngineError::StaleSnapshot)
    );

    let third = registry.replace_document("tenant-A", &second).unwrap();
    assert_eq!(third.document_epoch.get(), 3);
    assert_eq!(third.page_generation, Generation::first());

    // Navigation after replacements resets the epoch, keeps advancing pages.
    let navigated = registry.navigate("tenant-A", &third).unwrap();
    assert_eq!(navigated.page_generation, Generation::new(2).unwrap());
    assert_eq!(navigated.document_epoch, Generation::first());
}

#[test]
fn cross_tenant_resolve_is_unauthorized() {
    let mut registry = PageRegistry::new();
    let handle = registry.create_page("tenant-A").unwrap();

    assert_eq!(
        registry.resolve("tenant-B", &handle).err(),
        Some(EngineError::Unauthorized)
    );
    assert_eq!(
        registry.navigate("tenant-B", &handle),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        registry.replace_document("tenant-B", &handle),
        Err(EngineError::Unauthorized)
    );
    assert!(registry.resolve("tenant-A", &handle).is_ok());
    assert_eq!(registry.live_count(), 1);
}

#[test]
fn one_thousand_page_lifetimes_never_reuse_realm_tokens() {
    let mut registry = PageRegistry::new();
    let mut tokens = BTreeSet::new();
    let mut last_token = 0u64;

    for i in 0..1000 {
        let tenant = format!("tenant-{}", i % 4);
        let handle = registry.create_page(&tenant).unwrap();
        assert!(handle.realm_token > last_token, "tokens must be monotonic");
        assert!(tokens.insert(handle.realm_token), "token reuse detected");
        last_token = handle.realm_token;
        assert!(registry.resolve(&tenant, &handle).is_ok());

        registry.destroy(&tenant, &handle).unwrap();
        assert_eq!(registry.live_count(), 0);
        assert_eq!(
            registry.resolve(&tenant, &handle).err(),
            Some(EngineError::Expired)
        );
    }

    assert!(registry.is_empty());
    assert_eq!(registry.live_count(), 0);
    assert_eq!(tokens.len(), 1000);

    // A page created after all destroys still gets a brand-new token.
    let after = registry.create_page("tenant-0").unwrap();
    assert!(after.realm_token > last_token);
    assert!(tokens.insert(after.realm_token));
}

#[test]
fn single_page_microtasks_run_before_macrotasks_with_fifo_per_class() {
    let mut agent_loop = AgentLoop::new();
    let page = PageId::new("page-1").unwrap();

    // Interleave enqueues; drain order must still be micro-FIFO then macro-FIFO.
    agent_loop.enqueue(&page, EventClass::Macrotask, "macro-1");
    agent_loop.enqueue(&page, EventClass::Microtask, "micro-1");
    agent_loop.enqueue(&page, EventClass::Macrotask, "macro-2");
    agent_loop.enqueue(&page, EventClass::Microtask, "micro-2");
    agent_loop.enqueue(&page, EventClass::Microtask, "micro-3");

    let drained = agent_loop.drain();
    let payloads: Vec<&str> = drained.iter().map(|e| e.payload.as_str()).collect();
    assert_eq!(
        payloads,
        vec!["micro-1", "micro-2", "micro-3", "macro-1", "macro-2"]
    );

    // Page-local seq is monotonic in enqueue order, independent of class.
    let seqs: Vec<u64> = drained.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![2, 4, 5, 1, 3]);
    assert!(agent_loop.drain().is_empty());
}

#[test]
fn cross_page_event_comparison_is_rejected() {
    let mut agent_loop = AgentLoop::new();
    let page_a = PageId::new("page-a").unwrap();
    let page_b = PageId::new("page-b").unwrap();

    let a = agent_loop.enqueue(&page_a, EventClass::Microtask, "a");
    let b = agent_loop.enqueue(&page_b, EventClass::Microtask, "b");

    // No global order across pages: comparison fails closed.
    assert_eq!(
        compare_event_order(&a, &b),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        compare_event_order(&b, &a),
        Err(EngineError::InvalidPrecondition)
    );

    // Within one page the order is total and seq-based.
    let a2 = agent_loop.enqueue(&page_a, EventClass::Macrotask, "a2");
    assert!(compare_event_order(&a, &a2).is_ok());
}

#[test]
fn destroyed_page_handle_is_expired_and_stale_epoch_is_rejected() {
    let mut registry = PageRegistry::new();
    let handle = registry.create_page("tenant-A").unwrap();
    registry.destroy("tenant-A", &handle).unwrap();

    assert_eq!(
        registry.resolve("tenant-A", &handle).err(),
        Some(EngineError::Expired)
    );
    assert_eq!(
        registry.destroy("tenant-A", &handle),
        Err(EngineError::Expired)
    );
    assert_eq!(
        registry.navigate("tenant-A", &handle),
        Err(EngineError::Expired)
    );

    // A forged document epoch on a live page is a stale snapshot.
    let mut forged = registry.create_page("tenant-A").unwrap();
    forged.document_epoch = forged.document_epoch.next().unwrap();
    assert_eq!(
        registry.resolve("tenant-A", &forged).err(),
        Some(EngineError::StaleSnapshot)
    );
}
