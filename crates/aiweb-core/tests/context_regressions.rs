//! Fixture-level context-isolation regressions (FR-011/012/018, DD-011).
//! In-process only: NOT an OS sandbox, NOT browser/web-standard evidence.

use aiweb_core::context::{ContextGeneration, ContextRegistry};
use aiweb_core::EngineError;
use std::collections::BTreeSet;

#[test]
fn cross_tenant_context_handle_is_rejected() {
    let mut registry = ContextRegistry::new();
    let handle = registry.create("tenant-A", "https://site.invalid").unwrap();

    assert_eq!(
        registry.resolve("tenant-B", &handle).err(),
        Some(EngineError::Unauthorized)
    );
    assert!(registry.resolve("tenant-A", &handle).is_ok());
    assert_eq!(registry.live_count(), 1);
}

#[test]
fn generation_increases_monotonically_per_tenant_site() {
    let mut registry = ContextRegistry::new();
    let mut last: Option<ContextGeneration> = None;
    for _ in 0..8 {
        let handle = registry.create("tenant-A", "site-1").unwrap();
        let expected = last.map_or(ContextGeneration::first(), |g| g.next());
        assert_eq!(handle.generation, expected);
        last = Some(handle.generation);
        registry.destroy(&handle).unwrap();
    }
    let last = last.unwrap();

    let other_site = registry.create("tenant-A", "site-2").unwrap();
    let other_tenant = registry.create("tenant-B", "site-1").unwrap();
    assert_eq!(other_site.generation, ContextGeneration::first());
    assert_eq!(other_tenant.generation, ContextGeneration::first());
    assert_eq!(
        registry.current_generation("tenant-A", "site-1"),
        Some(last)
    );
}

#[test]
fn destroyed_context_handle_is_invalid() {
    let mut registry = ContextRegistry::new();
    let handle = registry.create("tenant-A", "site").unwrap();

    registry.destroy(&handle).unwrap();
    assert_eq!(
        registry.resolve("tenant-A", &handle).err(),
        Some(EngineError::Expired)
    );
    assert_eq!(registry.destroy(&handle), Err(EngineError::Expired));
    assert_eq!(registry.live_count(), 0);
}

#[test]
fn forged_generation_is_stale_snapshot() {
    let mut registry = ContextRegistry::new();
    let mut handle = registry.create("tenant-A", "site").unwrap();
    handle.generation = handle.generation.next();

    assert_eq!(
        registry.resolve("tenant-A", &handle).err(),
        Some(EngineError::StaleSnapshot)
    );
    assert_eq!(registry.destroy(&handle), Err(EngineError::StaleSnapshot));
}

#[test]
fn one_thousand_context_lifetimes_leave_no_residue() {
    let mut registry = ContextRegistry::new();
    let mut realm_tokens = BTreeSet::new();
    let mut cookie_tokens = BTreeSet::new();
    let mut storage_tokens = BTreeSet::new();

    for i in 0..1000 {
        let tenant = format!("tenant-{}", i % 4);
        let site = format!("https://site-{}.invalid", i % 7);
        let handle = registry.create(&tenant, &site).unwrap();

        assert!(realm_tokens.insert(handle.isolation.realm_token));
        assert!(cookie_tokens.insert(handle.isolation.cookie_jar_token));
        assert!(storage_tokens.insert(handle.isolation.storage_token));
        assert!(registry.resolve(&tenant, &handle).is_ok());

        registry.destroy(&handle).unwrap();
        assert_eq!(registry.live_count(), 0);
    }

    assert!(registry.is_empty());
    assert_eq!(registry.live_count(), 0);
    assert_eq!(realm_tokens.len(), 1000);
    assert_eq!(cookie_tokens.len(), 1000);
    assert_eq!(storage_tokens.len(), 1000);

    // i % 4 == 0 && i % 7 == 0 => i divisible by 28 => 36 lifetimes in 0..1000.
    let key_generation = registry
        .current_generation("tenant-0", "https://site-0.invalid")
        .unwrap();
    assert_eq!(key_generation.get(), 36);
    let next = registry
        .create("tenant-0", "https://site-0.invalid")
        .unwrap();
    assert_eq!(next.generation, key_generation.next());
}
