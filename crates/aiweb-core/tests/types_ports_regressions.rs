//! Fixture regressions for P1-05 stable types and the ports boundary.
//! In-process only; NOT a browser, sandbox, or live network boundary.

use aiweb_core::ports::{Clock, EvidenceWriter, PolicyEvaluator, TaskStore};
use aiweb_core::types::{
    compare_boot_stamps, BootId, BootStamp, ContextId, Generation, PageId, TaskId, UtcTime,
    VersionVector,
};
use aiweb_core::{EngineError, EngineResult};
use std::cmp::Ordering;

#[test]
fn empty_identifiers_are_rejected() {
    assert_eq!(TaskId::new(""), Err(EngineError::InvalidPrecondition));
    assert_eq!(ContextId::new("   "), Err(EngineError::InvalidPrecondition));
    assert_eq!(PageId::new(""), Err(EngineError::InvalidPrecondition));
    assert_eq!(BootId::new(""), Err(EngineError::InvalidPrecondition));

    let id = TaskId::new("task-1").unwrap();
    assert_eq!(id.as_str(), "task-1");
    assert_eq!(Generation::new(0), Err(EngineError::InvalidPrecondition));
    assert_eq!(Generation::first().get(), 1);
}

#[test]
fn generation_is_monotonic() {
    let first = Generation::first();
    let second = first.next().unwrap();
    assert_eq!(second.get(), 2);
    assert!(second > first);
    assert_eq!(first.advance_to(first), Err(EngineError::StaleSnapshot));
    assert_eq!(second.advance_to(first), Err(EngineError::StaleSnapshot));
    assert_eq!(first.advance_to(second), Ok(second));
}

#[test]
fn version_vector_strict_partial_order_and_concurrent() {
    let mut a = VersionVector::new();
    a.set("A", 1).unwrap();
    let mut b = VersionVector::new();
    b.set("A", 2).unwrap();
    let mut c = VersionVector::new();
    c.set("A", 1).unwrap();
    c.set("B", 1).unwrap();
    let mut d = VersionVector::new();
    d.set("B", 1).unwrap();
    let mut e = VersionVector::new();
    e.set("A", 3).unwrap();

    assert!(a.happens_before(&b));
    assert!(a.happens_before(&c));
    assert!(b.happens_before(&e));
    assert!(a.happens_before(&e));
    assert!(!a.happens_before(&a));
    assert!(!b.happens_before(&a));
    assert!(!c.happens_before(&a));

    assert!(a.concurrent_with(&d));
    assert!(b.concurrent_with(&c));
    assert!(!a.concurrent_with(&b));

    assert_eq!(e.set("", 1), Err(EngineError::InvalidPrecondition));
}

#[test]
fn version_vector_merge_is_incremental_max() {
    let mut a = VersionVector::new();
    a.set("A", 1).unwrap();
    a.set("B", 1).unwrap();
    let mut incoming = VersionVector::new();
    incoming.set("A", 3).unwrap();
    incoming.set("C", 2).unwrap();

    a.merge(&incoming);
    assert_eq!(a.get("A"), 3);
    assert_eq!(a.get("B"), 1);
    assert_eq!(a.get("C"), 2);
    assert!(incoming.happens_before(&a));

    a.merge(&incoming);
    assert_eq!(a.get("A"), 3);
    assert_eq!(a.get("C"), 2);
}

struct FixtureClock {
    boot: BootId,
    tick: UtcTime,
}

impl Clock for FixtureClock {
    fn boot_id(&self) -> &BootId {
        &self.boot
    }

    fn now(&self) -> EngineResult<UtcTime> {
        Ok(self.tick)
    }
}

fn stamp_of(clock: &dyn Clock) -> BootStamp {
    BootStamp {
        boot_id: clock.boot_id().clone(),
        time: clock.now().unwrap(),
    }
}

#[test]
fn cross_boot_clock_readings_are_rejected() {
    let old = FixtureClock {
        boot: BootId::new("boot-1").unwrap(),
        tick: UtcTime::new(100),
    };
    let new_boot = FixtureClock {
        boot: BootId::new("boot-2").unwrap(),
        tick: UtcTime::new(900),
    };
    let same_boot_later = FixtureClock {
        boot: BootId::new("boot-1").unwrap(),
        tick: UtcTime::new(200),
    };

    assert_eq!(
        compare_boot_stamps(&stamp_of(&old), &stamp_of(&new_boot)),
        Err(EngineError::Expired)
    );
    assert_eq!(
        compare_boot_stamps(&stamp_of(&old), &stamp_of(&same_boot_later)),
        Ok(Ordering::Less)
    );
}

#[derive(Default)]
struct FixtureTaskStore {
    tasks: Vec<TaskId>,
}

impl TaskStore for FixtureTaskStore {
    type Task = TaskId;

    fn insert(&mut self, task: TaskId) -> EngineResult<()> {
        self.tasks.push(task);
        Ok(())
    }

    fn get(&self, id: &TaskId) -> EngineResult<Option<TaskId>> {
        Ok(self
            .tasks
            .iter()
            .find(|t| t.as_str() == id.as_str())
            .cloned())
    }
}

#[derive(Default)]
struct FixtureEvidence {
    records: Vec<String>,
}

impl EvidenceWriter for FixtureEvidence {
    fn write(&mut self, record: &str) -> EngineResult<()> {
        self.records.push(record.to_string());
        Ok(())
    }
}

struct AllowAll;

impl PolicyEvaluator for AllowAll {
    fn allows(&self, _subject: &str, _operation: &str, _context: &ContextId) -> EngineResult<bool> {
        Ok(true)
    }
}

#[test]
fn fixture_adapters_are_injectable_through_trait_objects() {
    let mut store = FixtureTaskStore::default();
    let injected_store: &mut dyn TaskStore<Task = TaskId> = &mut store;
    let id = TaskId::new("t-1").unwrap();
    injected_store.insert(id.clone()).unwrap();
    assert_eq!(injected_store.get(&id), Ok(Some(id.clone())));
    assert_eq!(
        injected_store.get(&TaskId::new("missing").unwrap()),
        Ok(None)
    );

    let mut evidence = FixtureEvidence::default();
    let injected_writer: &mut dyn EvidenceWriter = &mut evidence;
    injected_writer.write("event").unwrap();
    assert_eq!(evidence.records, vec!["event".to_string()]);

    let policy = AllowAll;
    let injected_policy: &dyn PolicyEvaluator = &policy;
    let context = ContextId::new("ctx").unwrap();
    assert_eq!(injected_policy.allows("agent", "read", &context), Ok(true));
}
