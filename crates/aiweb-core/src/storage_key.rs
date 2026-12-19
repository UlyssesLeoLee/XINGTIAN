//! Deterministic in-memory partitioned-storage fixture for controlled tests only.
//! in-memory fixture only; not real Cookies/Cache/DB; no durable storage.
//! NOT browser-compatible and NOT a security boundary: no cross-tenant reuse claim.

use crate::{EngineError, EngineResult};
use std::collections::BTreeMap;

/// Full identity of one storage partition.
///
/// tenant + site/origin + realm/context_generation + policy_revision
/// are all part of the key so data never aliases across those axes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PartitionKey {
    pub tenant: String,
    pub site: String,
    pub context_generation: u64,
    pub policy_revision: u64,
}

impl PartitionKey {
    /// Reject empty tenant/site: a partition must always be scoped.
    pub fn new(
        tenant: &str,
        site: &str,
        context_generation: u64,
        policy_revision: u64,
    ) -> EngineResult<Self> {
        if tenant.trim().is_empty() || site.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Self {
            tenant: tenant.into(),
            site: site.into(),
            context_generation,
            policy_revision,
        })
    }
}

/// Trusted access capability, bound by the harness (Supervisor/Broker analogue).
/// Never construct from renderer-controlled input in a real system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartitionHandle {
    pub tenant: String,
    pub site: String,
    pub context_generation: u64,
    pub policy_revision: u64,
}

impl PartitionHandle {
    pub fn new(
        tenant: &str,
        site: &str,
        context_generation: u64,
        policy_revision: u64,
    ) -> EngineResult<Self> {
        PartitionKey::new(tenant, site, context_generation, policy_revision)?;
        Ok(Self {
            tenant: tenant.into(),
            site: site.into(),
            context_generation,
            policy_revision,
        })
    }
}

/// Values of a single live partition. Pure in-memory bytes; no persistence.
#[derive(Debug, Default)]
pub struct StoragePartition {
    entries: BTreeMap<String, Vec<u8>>,
}

/// Registry of live partitions plus the currently active key per (tenant, site).
#[derive(Default)]
pub struct StorageRegistry {
    partitions: BTreeMap<PartitionKey, StoragePartition>,
    active: BTreeMap<(String, String), PartitionKey>,
}

impl StorageRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a fresh empty partition and make it the active one for its
    /// (tenant, site). Any prior generation for that slot is discarded, which
    /// guarantees zero residual data for the new context.
    pub fn create_partition(&mut self, key: PartitionKey) -> EngineResult<()> {
        let slot = (key.tenant.clone(), key.site.clone());
        self.partitions
            .retain(|k, _| k.tenant != key.tenant || k.site != key.site);
        self.partitions
            .insert(key.clone(), StoragePartition::default());
        self.active.insert(slot, key);
        Ok(())
    }

    /// Resolve a handle against the active partition. Cross-tenant/cross-site
    /// access has no active slot and is Unauthorized; stale generation or
    /// policy revision is StaleSnapshot. Never returns foreign data.
    fn resolve(&self, handle: &PartitionHandle) -> EngineResult<PartitionKey> {
        let slot = (handle.tenant.clone(), handle.site.clone());
        let active = self.active.get(&slot).ok_or(EngineError::Unauthorized)?;
        if handle.context_generation != active.context_generation
            || handle.policy_revision != active.policy_revision
        {
            return Err(EngineError::StaleSnapshot);
        }
        Ok(active.clone())
    }

    /// Read one key from the caller's own active partition only.
    pub fn read(&self, handle: &PartitionHandle, key: &str) -> EngineResult<Option<Vec<u8>>> {
        let pk = self.resolve(handle)?;
        Ok(self
            .partitions
            .get(&pk)
            .and_then(|p| p.entries.get(key).cloned()))
    }

    /// Inject/overwrite a value into the caller's own active partition.
    pub fn write(
        &mut self,
        handle: &PartitionHandle,
        key: &str,
        value: Vec<u8>,
    ) -> EngineResult<()> {
        if key.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let pk = self.resolve(handle)?;
        let part = self
            .partitions
            .get_mut(&pk)
            .ok_or(EngineError::Unauthorized)?;
        part.entries.insert(key.into(), value);
        Ok(())
    }

    /// Drop one destroyed context's partition, scoped to (tenant, site, generation).
    /// Generations are per-(tenant,site), so filtering by generation alone would
    /// destroy other tenants' data at the same generation number. Fail closed on
    /// a handle that does not match the active partition.
    pub fn drop_partition(&mut self, handle: &PartitionHandle) -> EngineResult<usize> {
        let key = self.resolve(handle)?;
        self.partitions.remove(&key);
        self.active.remove(&(key.tenant.clone(), key.site.clone()));
        Ok(1)
    }

    /// Number of currently live partitions.
    pub fn live_partitions(&self) -> usize {
        self.partitions.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle(tenant: &str, site: &str, gen: u64, rev: u64) -> PartitionHandle {
        PartitionHandle::new(tenant, site, gen, rev).unwrap()
    }

    #[test]
    fn empty_partition_key_rejected() {
        assert_eq!(
            PartitionKey::new("", "site", 1, 1),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            PartitionKey::new("tenant", "  ", 1, 1),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(PartitionHandle::new("t", "s", 1, 1).is_ok());
    }

    #[test]
    fn generation_and_policy_isolation() {
        let mut reg = StorageRegistry::new();
        reg.create_partition(PartitionKey::new("t", "s", 1, 1).unwrap())
            .unwrap();
        let h1 = handle("t", "s", 1, 1);
        reg.write(&h1, "k", vec![7]).unwrap();
        reg.create_partition(PartitionKey::new("t", "s", 2, 1).unwrap())
            .unwrap();
        assert_eq!(reg.read(&h1, "k"), Err(EngineError::StaleSnapshot));
        assert_eq!(reg.read(&handle("t", "s", 2, 1), "k"), Ok(None));
        assert_eq!(
            reg.read(&handle("t", "s", 2, 2), "k"),
            Err(EngineError::StaleSnapshot)
        );
    }

    #[test]
    fn destroy_leaves_zero_residual() {
        let mut reg = StorageRegistry::new();
        reg.create_partition(PartitionKey::new("A", "s", 1, 1).unwrap())
            .unwrap();
        reg.write(&handle("A", "s", 1, 1), "marker", vec![1, 2, 3])
            .unwrap();
        assert_eq!(reg.drop_partition(&handle("A", "s", 1, 1)), Ok(1));
        assert_eq!(reg.live_partitions(), 0);
        reg.create_partition(PartitionKey::new("B", "s", 2, 1).unwrap())
            .unwrap();
        assert_eq!(reg.read(&handle("B", "s", 2, 1), "marker"), Ok(None));
    }
}
