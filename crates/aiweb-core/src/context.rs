//! Context isolation lifecycle controlled fixture (FR-011/012/018, DD-011).
//!
//! A Context is a logical isolation boundary, NOT an OS process. Each context
//! owns a distinct semantic realm / cookie jar / storage namespace. Handles are
//! dereferenced only through `ContextRegistry`, so a cross-tenant or stale handle
//! fails closed. This is an in-process fixture only: NO OS sandbox, NO network,
//! NO persistence and NO real process reuse.

use crate::{EngineError, EngineResult};
use std::collections::BTreeMap;

/// Monotonic generation for one (tenant, site) pair. Starts at 1 and never
/// decreases, even after the previous context is destroyed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContextGeneration(pub u64);

impl ContextGeneration {
    pub fn first() -> Self {
        ContextGeneration(1)
    }

    pub fn next(self) -> Self {
        ContextGeneration(self.0 + 1)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

/// Unique identifier of a single created context instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContextId(pub u64);

impl ContextId {
    pub fn get(self) -> u64 {
        self.0
    }
}

/// Placeholder markers standing in for a JS realm, a cookie jar and a storage
/// namespace. Fixture only, NOT an OS sandbox: each token is a fresh in-memory
/// number, never a process handle or a persistent resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextIsolation {
    /// Stand-in for an exclusive JS/DOM realm binding; never shared cross-tenant.
    pub realm_token: u64,
    /// Stand-in for an independent cookie jar.
    pub cookie_jar_token: u64,
    /// Stand-in for an independent storage namespace.
    pub storage_token: u64,
}

/// Client-held reference to a context. Dereferencing is mediated by the
/// registry, so cross-tenant, stale or forged handles are rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextHandle {
    pub id: ContextId,
    pub tenant: String,
    pub site: String,
    pub generation: ContextGeneration,
    /// Fixture page/document lineage placeholders (always 1 here).
    pub page_generation: u64,
    pub document_epoch: u64,
    /// Fixture-only isolation markers; not an OS sandbox.
    pub isolation: ContextIsolation,
}

/// A live context record kept by the registry.
#[derive(Clone, Debug)]
struct LiveContext {
    tenant: String,
    site: String,
    generation: ContextGeneration,
    isolation: ContextIsolation,
}

/// In-process registry of live contexts. Fixture only, not an OS sandbox.
#[derive(Default)]
pub struct ContextRegistry {
    next_id: u64,
    next_token: u64,
    generations: BTreeMap<(String, String), ContextGeneration>,
    live: BTreeMap<ContextId, LiveContext>,
}

impl ContextRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a context, issuing a fresh realm / cookie / storage token set and
    /// the next generation for this (tenant, site) pair.
    pub fn create(&mut self, tenant: &str, site: &str) -> EngineResult<ContextHandle> {
        if tenant.trim().is_empty() || site.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        self.next_id += 1;
        let id = ContextId(self.next_id);

        let key = (tenant.to_string(), site.to_string());
        let generation = self
            .generations
            .get(&key)
            .map(|g| ContextGeneration::next(*g))
            .unwrap_or_else(ContextGeneration::first);
        self.generations.insert(key, generation);

        let isolation = ContextIsolation {
            realm_token: self.fresh_token(),
            cookie_jar_token: self.fresh_token(),
            storage_token: self.fresh_token(),
        };

        self.live.insert(
            id,
            LiveContext {
                tenant: tenant.to_string(),
                site: site.to_string(),
                generation,
                isolation: isolation.clone(),
            },
        );

        Ok(ContextHandle {
            id,
            tenant: tenant.to_string(),
            site: site.to_string(),
            generation,
            page_generation: 1,
            document_epoch: 1,
            isolation,
        })
    }

    /// Dereference a handle as `tenant`. A different tenant is Unauthorized;
    /// a destroyed context is Expired; a forged identity is StaleSnapshot.
    pub fn resolve(&self, tenant: &str, handle: &ContextHandle) -> EngineResult<&ContextIsolation> {
        if tenant != handle.tenant.as_str() {
            return Err(EngineError::Unauthorized);
        }
        let entry = self.live.get(&handle.id).ok_or(EngineError::Expired)?;
        if entry.site != handle.site || entry.generation != handle.generation {
            return Err(EngineError::StaleSnapshot);
        }
        Ok(&entry.isolation)
    }

    /// Destroy a context and drop its fixture isolation markers. Rejects a
    /// stale or mismatched handle; a second destroy is Expired.
    pub fn destroy(&mut self, handle: &ContextHandle) -> EngineResult<()> {
        let entry = self.live.get(&handle.id).ok_or(EngineError::Expired)?;
        if entry.tenant != handle.tenant
            || entry.site != handle.site
            || entry.generation != handle.generation
        {
            return Err(EngineError::StaleSnapshot);
        }
        self.live.remove(&handle.id);
        Ok(())
    }

    /// Last issued generation for a (tenant, site) pair, if any.
    pub fn current_generation(&self, tenant: &str, site: &str) -> Option<ContextGeneration> {
        self.generations
            .get(&(tenant.to_string(), site.to_string()))
            .copied()
    }

    /// Number of live contexts; zero after every create is matched by a destroy.
    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    fn fresh_token(&mut self) -> u64 {
        self.next_token += 1;
        self.next_token
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_increases_per_tenant_site() {
        let mut r = ContextRegistry::new();
        let a1 = r.create("t1", "s1").unwrap();
        let a2 = r.create("t1", "s1").unwrap();
        assert_eq!(a2.generation, a1.generation.next());
        let other_site = r.create("t1", "s2").unwrap();
        let other_tenant = r.create("t2", "s1").unwrap();
        assert_eq!(other_site.generation, ContextGeneration::first());
        assert_eq!(other_tenant.generation, ContextGeneration::first());
    }

    #[test]
    fn generation_survives_destroy() {
        let mut r = ContextRegistry::new();
        let first = r.create("t", "s").unwrap();
        r.destroy(&first).unwrap();
        let second = r.create("t", "s").unwrap();
        assert_eq!(second.generation, first.generation.next());
        assert_eq!(r.current_generation("t", "s"), Some(second.generation));
    }

    #[test]
    fn cross_tenant_dereference_is_unauthorized() {
        let mut r = ContextRegistry::new();
        let handle = r.create("tenant-A", "site").unwrap();
        assert_eq!(
            r.resolve("tenant-B", &handle).err(),
            Some(EngineError::Unauthorized)
        );
        assert!(r.resolve("tenant-A", &handle).is_ok());
    }

    #[test]
    fn destroyed_handle_is_expired() {
        let mut r = ContextRegistry::new();
        let handle = r.create("t", "s").unwrap();
        r.destroy(&handle).unwrap();
        assert_eq!(r.resolve("t", &handle).err(), Some(EngineError::Expired));
        assert_eq!(r.destroy(&handle), Err(EngineError::Expired));
        assert_eq!(r.live_count(), 0);
    }

    #[test]
    fn forged_generation_is_stale_snapshot() {
        let mut r = ContextRegistry::new();
        let mut handle = r.create("t", "s").unwrap();
        handle.generation = handle.generation.next();
        assert_eq!(
            r.resolve("t", &handle).err(),
            Some(EngineError::StaleSnapshot)
        );
        assert_eq!(r.destroy(&handle), Err(EngineError::StaleSnapshot));
    }

    #[test]
    fn isolation_tokens_are_never_shared() {
        let mut r = ContextRegistry::new();
        let a = r.create("t", "s").unwrap();
        let b = r.create("t", "s").unwrap();
        assert_ne!(a.isolation.realm_token, b.isolation.realm_token);
        assert_ne!(a.isolation.cookie_jar_token, b.isolation.cookie_jar_token);
        assert_ne!(a.isolation.storage_token, b.isolation.storage_token);
    }

    #[test]
    fn lifecycle_loop_leaves_no_live_context() {
        let mut r = ContextRegistry::new();
        for i in 0..64 {
            let h = r.create("t", "s").unwrap();
            assert_eq!(h.generation.get(), i + 1);
            r.destroy(&h).unwrap();
            assert_eq!(r.live_count(), 0);
        }
        assert!(r.is_empty());
    }
}
