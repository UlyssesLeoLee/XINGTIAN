//! WP-3.09 partitioned-storage red regressions (fixture-level only).
//! In-memory storage-key isolation; NOT browser/web-standard or security tests.
use aiweb_core::storage_key::{PartitionHandle, PartitionKey, StorageRegistry};
use aiweb_core::EngineError;

fn handle(tenant: &str, site: &str, gen: u64, rev: u64) -> PartitionHandle {
    PartitionHandle::new(tenant, site, gen, rev).unwrap()
}

fn seeded() -> StorageRegistry {
    let mut reg = StorageRegistry::new();
    reg.create_partition(PartitionKey::new("tenant-A", "https://a.invalid", 1, 1).unwrap())
        .unwrap();
    reg.write(
        &handle("tenant-A", "https://a.invalid", 1, 1),
        "marker",
        vec![0xA8],
    )
    .unwrap();
    reg
}

#[test]
fn empty_partition_key_rejected() {
    assert_eq!(
        PartitionKey::new("", "https://a.invalid", 1, 1),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        PartitionKey::new("tenant-A", "", 1, 1),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        PartitionHandle::new("tenant-A", " ", 1, 1),
        Err(EngineError::InvalidPrecondition)
    );
}

#[test]
fn cross_tenant_read_rejected() {
    let mut reg = seeded();
    // No tenant-B partition exists: never fall back to tenant-A data.
    assert_eq!(
        reg.read(&handle("tenant-B", "https://a.invalid", 1, 1), "marker"),
        Err(EngineError::Unauthorized)
    );
    // Even when both tenants exist, B must see only its own empty slot.
    reg.create_partition(PartitionKey::new("tenant-B", "https://a.invalid", 1, 1).unwrap())
        .unwrap();
    assert_eq!(
        reg.read(&handle("tenant-B", "https://a.invalid", 1, 1), "marker"),
        Ok(None)
    );
    assert_eq!(
        reg.read(&handle("tenant-A", "https://a.invalid", 1, 1), "marker"),
        Ok(Some(vec![0xA8]))
    );
}

#[test]
fn cross_site_isolation() {
    let mut reg = seeded();
    // Different site, same tenant: no active slot there.
    assert_eq!(
        reg.read(&handle("tenant-A", "https://b.invalid", 1, 1), "marker"),
        Err(EngineError::Unauthorized)
    );
    reg.create_partition(PartitionKey::new("tenant-A", "https://b.invalid", 1, 1).unwrap())
        .unwrap();
    assert_eq!(
        reg.read(&handle("tenant-A", "https://b.invalid", 1, 1), "marker"),
        Ok(None)
    );
    assert_eq!(reg.live_partitions(), 2);
}

#[test]
fn stale_context_generation_cannot_read() {
    let mut reg = seeded();
    let old = handle("tenant-A", "https://a.invalid", 1, 1);
    // New realm/context generation supersedes the old one.
    reg.create_partition(PartitionKey::new("tenant-A", "https://a.invalid", 2, 1).unwrap())
        .unwrap();
    assert_eq!(reg.read(&old, "marker"), Err(EngineError::StaleSnapshot));
    assert_eq!(
        reg.read(&handle("tenant-A", "https://a.invalid", 2, 1), "marker"),
        Ok(None)
    );
    // A different policy revision is also isolated for the same generation.
    assert_eq!(
        reg.read(&handle("tenant-A", "https://a.invalid", 2, 2), "marker"),
        Err(EngineError::StaleSnapshot)
    );
}

#[test]
fn destroyed_partition_leaves_zero_residual() {
    let mut reg = seeded();
    assert_eq!(
        reg.drop_partition(&handle("tenant-A", "https://a.invalid", 1, 1)),
        Ok(1)
    );
    assert_eq!(reg.live_partitions(), 0);
    // Fresh tenant-B context after destroy cannot observe tenant-A marker.
    reg.create_partition(PartitionKey::new("tenant-B", "https://a.invalid", 2, 1).unwrap())
        .unwrap();
    assert_eq!(
        reg.read(&handle("tenant-B", "https://a.invalid", 2, 1), "marker"),
        Ok(None)
    );
    // Old tenant-A handle has no active slot either.
    assert_eq!(
        reg.read(&handle("tenant-A", "https://a.invalid", 1, 1), "marker"),
        Err(EngineError::Unauthorized)
    );
}
