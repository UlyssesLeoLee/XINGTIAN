//! Page / realm generation and agent-loop ordering fixture (DD-001 v1.1).
//!
//! fixture only; ADR-RED-001 not frozen; no real event loop.
//!
//! Each Page owns an independent realm and agent-loop. `page_generation`
//! advances on navigation, `document_epoch` advances on document replacement.
//! Realms are never reused across pages or tenants. Event order is
//! deterministic WITHIN one page (all microtasks before macrotasks, FIFO
//! inside each class); NO global order is promised ACROSS pages. Everything
//! here is an in-process value fixture: no browser, no threads, no OS events.

use crate::types::{Generation, PageId};
use crate::{EngineError, EngineResult};
use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

/// Process-wide monotonic realm token source. Tokens are never reused, even
/// after a page is destroyed or a registry is dropped. Fixture marker only.
static NEXT_REALM_TOKEN: AtomicU64 = AtomicU64::new(1);

fn fresh_realm_token() -> u64 {
    NEXT_REALM_TOKEN.fetch_add(1, AtomicOrdering::Relaxed)
}

/// Client-held reference to one page lineage. Dereferencing is mediated by
/// `PageRegistry`, so cross-tenant, stale or destroyed handles fail closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageHandle {
    pub page_id: PageId,
    pub tenant: String,
    /// Advances on navigation; a navigation invalidates every older handle.
    pub page_generation: Generation,
    /// Advances on document replacement within the same page generation.
    pub document_epoch: Generation,
    /// Fixture stand-in for an exclusive realm; never a real JS realm.
    pub realm_token: u64,
}

/// A live page record kept by the registry.
#[derive(Clone, Debug)]
struct LivePage {
    tenant: String,
    page_generation: Generation,
    document_epoch: Generation,
    realm_token: u64,
}

/// In-process registry of live pages. fixture only; no real browser pages.
#[derive(Default)]
pub struct PageRegistry {
    next_page_id: u64,
    live: BTreeMap<PageId, LivePage>,
}

impl PageRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a page with first generations and a fresh realm token.
    /// An empty (or whitespace-only) tenant is rejected.
    pub fn create_page(&mut self, tenant: &str) -> EngineResult<PageHandle> {
        if tenant.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        self.next_page_id += 1;
        let page_id = PageId::new(format!("page-{}", self.next_page_id))?;
        let realm_token = fresh_realm_token();
        self.live.insert(
            page_id.clone(),
            LivePage {
                tenant: tenant.to_string(),
                page_generation: Generation::first(),
                document_epoch: Generation::first(),
                realm_token,
            },
        );
        Ok(PageHandle {
            page_id,
            tenant: tenant.to_string(),
            page_generation: Generation::first(),
            document_epoch: Generation::first(),
            realm_token,
        })
    }

    /// Navigate: bump `page_generation`, reset `document_epoch` to first and
    /// issue a fresh realm. The old handle becomes stale immediately.
    pub fn navigate(&mut self, tenant: &str, handle: &PageHandle) -> EngineResult<PageHandle> {
        let entry = self.live_entry(tenant, handle)?;
        let page_generation = entry.page_generation.next()?;
        let document_epoch = Generation::first();
        let realm_token = fresh_realm_token();
        let entry = self
            .live
            .get_mut(&handle.page_id)
            .ok_or(EngineError::Expired)?;
        entry.page_generation = page_generation;
        entry.document_epoch = document_epoch;
        entry.realm_token = realm_token;
        Ok(PageHandle {
            page_id: handle.page_id.clone(),
            tenant: handle.tenant.clone(),
            page_generation,
            document_epoch,
            realm_token,
        })
    }

    /// Replace the document: bump `document_epoch` with a fresh realm while
    /// `page_generation` stays unchanged. The old handle becomes stale.
    pub fn replace_document(
        &mut self,
        tenant: &str,
        handle: &PageHandle,
    ) -> EngineResult<PageHandle> {
        let entry = self.live_entry(tenant, handle)?;
        let page_generation = entry.page_generation;
        let document_epoch = entry.document_epoch.next()?;
        let realm_token = fresh_realm_token();
        let entry = self
            .live
            .get_mut(&handle.page_id)
            .ok_or(EngineError::Expired)?;
        entry.document_epoch = document_epoch;
        entry.realm_token = realm_token;
        Ok(PageHandle {
            page_id: handle.page_id.clone(),
            tenant: handle.tenant.clone(),
            page_generation,
            document_epoch,
            realm_token,
        })
    }

    /// Dereference a handle as `tenant`. Cross-tenant is Unauthorized, a
    /// destroyed page is Expired, a stale lineage is StaleSnapshot.
    pub fn resolve(&self, tenant: &str, handle: &PageHandle) -> EngineResult<()> {
        self.live_entry(tenant, handle).map(|_| ())
    }

    /// Destroy a page. A second destroy is Expired; a stale handle is
    /// StaleSnapshot. The realm token is retired and never reissued.
    pub fn destroy(&mut self, tenant: &str, handle: &PageHandle) -> EngineResult<()> {
        self.live_entry(tenant, handle)?;
        self.live.remove(&handle.page_id);
        Ok(())
    }

    /// Number of live pages; zero once every create is matched by a destroy.
    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    fn live_entry(&self, tenant: &str, handle: &PageHandle) -> EngineResult<&LivePage> {
        if tenant != handle.tenant.as_str() {
            return Err(EngineError::Unauthorized);
        }
        let entry = self.live.get(&handle.page_id).ok_or(EngineError::Expired)?;
        if entry.tenant != handle.tenant.as_str() {
            return Err(EngineError::Unauthorized);
        }
        if entry.page_generation != handle.page_generation
            || entry.document_epoch != handle.document_epoch
            || entry.realm_token != handle.realm_token
        {
            return Err(EngineError::StaleSnapshot);
        }
        Ok(entry)
    }
}

/// Event class of the fixture agent-loop. Microtasks always run before
/// macrotasks within one page; this is a model, NOT a real event loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventClass {
    Microtask,
    Macrotask,
}

/// One queued fixture event, carrying a page-local monotonic sequence number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageEvent {
    pub page_id: PageId,
    /// Monotonic within one page, assigned at enqueue time across classes.
    pub seq: u64,
    pub class: EventClass,
    pub payload: String,
}

/// Per-page FIFO queues, one per event class.
#[derive(Default)]
struct PageQueue {
    next_seq: u64,
    microtasks: VecDeque<PageEvent>,
    macrotasks: VecDeque<PageEvent>,
}

/// Deterministic in-process agent-loop fixture. Each page has its own queues
/// and sequence space; drain order is fixed WITHIN a page (all microtasks
/// before macrotasks, FIFO per class). ADR-RED-001 promises NO global order
/// across pages: the page-id grouping in `drain` is a stable presentation
/// choice, not a cross-page scheduling guarantee.
#[derive(Default)]
pub struct AgentLoop {
    queues: BTreeMap<PageId, PageQueue>,
}

impl AgentLoop {
    pub fn new() -> Self {
        Self::default()
    }

    /// Enqueue an event for one page, assigning the next page-local seq.
    pub fn enqueue(
        &mut self,
        page_id: &PageId,
        class: EventClass,
        payload: impl Into<String>,
    ) -> PageEvent {
        let queue = self.queues.entry(page_id.clone()).or_default();
        queue.next_seq += 1;
        let event = PageEvent {
            page_id: page_id.clone(),
            seq: queue.next_seq,
            class,
            payload: payload.into(),
        };
        match class {
            EventClass::Microtask => queue.microtasks.push_back(event.clone()),
            EventClass::Macrotask => queue.macrotasks.push_back(event.clone()),
        }
        event
    }

    /// Drain every queued event deterministically: per page, all microtasks
    /// (FIFO) then all macrotasks (FIFO). Pages are visited in page-id order
    /// for reproducibility only; no cross-page ordering is implied.
    pub fn drain(&mut self) -> Vec<PageEvent> {
        let mut out = Vec::new();
        for queue in self.queues.values_mut() {
            out.extend(queue.microtasks.drain(..));
            out.extend(queue.macrotasks.drain(..));
        }
        out
    }

    /// Total number of queued events across all pages.
    pub fn pending(&self) -> usize {
        self.queues
            .values()
            .map(|q| q.microtasks.len() + q.macrotasks.len())
            .sum()
    }
}

/// Compare two events only within the same page. Events from different pages
/// have NO global order (ADR-RED-001 draft), so the comparison is rejected.
pub fn compare_event_order(a: &PageEvent, b: &PageEvent) -> EngineResult<Ordering> {
    if a.page_id != b.page_id {
        return Err(EngineError::InvalidPrecondition);
    }
    Ok(a.seq.cmp(&b.seq))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: &str) -> PageId {
        PageId::new(id).unwrap()
    }

    #[test]
    fn empty_tenant_is_rejected() {
        let mut r = PageRegistry::new();
        assert_eq!(
            r.create_page("").err(),
            Some(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            r.create_page("   ").err(),
            Some(EngineError::InvalidPrecondition)
        );
        assert_eq!(r.live_count(), 0);
    }

    #[test]
    fn fresh_handle_starts_at_first_generations() {
        let mut r = PageRegistry::new();
        let h = r.create_page("t").unwrap();
        assert_eq!(h.page_generation, Generation::first());
        assert_eq!(h.document_epoch, Generation::first());
        assert!(r.resolve("t", &h).is_ok());
    }

    #[test]
    fn replace_document_issues_fresh_realm_and_stales_old_handle() {
        let mut r = PageRegistry::new();
        let h1 = r.create_page("t").unwrap();
        let h2 = r.replace_document("t", &h1).unwrap();
        assert_ne!(h1.realm_token, h2.realm_token);
        assert_eq!(r.resolve("t", &h1).err(), Some(EngineError::StaleSnapshot));
        assert!(r.resolve("t", &h2).is_ok());
    }

    #[test]
    fn forged_realm_token_is_stale_snapshot() {
        let mut r = PageRegistry::new();
        let mut h = r.create_page("t").unwrap();
        h.realm_token = fresh_realm_token();
        assert_eq!(r.resolve("t", &h).err(), Some(EngineError::StaleSnapshot));
        assert_eq!(r.destroy("t", &h), Err(EngineError::StaleSnapshot));
    }

    #[test]
    fn double_destroy_is_expired() {
        let mut r = PageRegistry::new();
        let h = r.create_page("t").unwrap();
        r.destroy("t", &h).unwrap();
        assert_eq!(r.resolve("t", &h).err(), Some(EngineError::Expired));
        assert_eq!(r.destroy("t", &h), Err(EngineError::Expired));
        assert!(r.is_empty());
    }

    #[test]
    fn cross_tenant_destroy_is_unauthorized() {
        let mut r = PageRegistry::new();
        let h = r.create_page("tenant-A").unwrap();
        assert_eq!(r.destroy("tenant-B", &h), Err(EngineError::Unauthorized));
        assert_eq!(r.live_count(), 1);
    }

    #[test]
    fn seq_is_monotonic_across_classes_within_a_page() {
        let mut l = AgentLoop::new();
        let p = page("p1");
        let a = l.enqueue(&p, EventClass::Macrotask, "a");
        let b = l.enqueue(&p, EventClass::Microtask, "b");
        let c = l.enqueue(&p, EventClass::Macrotask, "c");
        assert_eq!((a.seq, b.seq, c.seq), (1, 2, 3));
        assert_eq!(l.pending(), 3);
    }

    #[test]
    fn drain_is_repeatable_and_empties_queues() {
        let mut l = AgentLoop::new();
        let p = page("p1");
        l.enqueue(&p, EventClass::Macrotask, "m1");
        l.enqueue(&p, EventClass::Microtask, "u1");
        let first = l.drain();
        assert_eq!(l.pending(), 0);
        assert!(l.drain().is_empty());
        let payloads: Vec<&str> = first.iter().map(|e| e.payload.as_str()).collect();
        assert_eq!(payloads, vec!["u1", "m1"]);
    }

    #[test]
    fn same_page_event_compare_uses_seq() {
        let mut l = AgentLoop::new();
        let p = page("p1");
        let a = l.enqueue(&p, EventClass::Macrotask, "a");
        let b = l.enqueue(&p, EventClass::Microtask, "b");
        assert_eq!(compare_event_order(&a, &b), Ok(Ordering::Less));
        assert_eq!(compare_event_order(&a, &a), Ok(Ordering::Equal));
    }

    #[test]
    fn independent_pages_have_independent_seq_spaces() {
        let mut l = AgentLoop::new();
        let a = l.enqueue(&page("p1"), EventClass::Microtask, "x");
        let b = l.enqueue(&page("p2"), EventClass::Microtask, "y");
        assert_eq!(a.seq, 1);
        assert_eq!(b.seq, 1);
        assert_eq!(
            compare_event_order(&a, &b),
            Err(EngineError::InvalidPrecondition)
        );
    }
}
