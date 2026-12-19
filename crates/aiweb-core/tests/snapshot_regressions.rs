//! Fixture regressions for P1-07 versioned semantic snapshots and diffs.
//! fixture only; ADR-RED-002/ADR-DD-001 not frozen; no real DOM.

use aiweb_core::snapshot::{SemanticNode, Snapshot, SnapshotStore};
use aiweb_core::types::{BootId, BootStamp, Generation, PageId, UtcTime, VersionVector};
use aiweb_core::EngineError;

fn stamp(boot: &str, ms: u64) -> BootStamp {
    BootStamp {
        boot_id: BootId::new(boot).unwrap(),
        time: UtcTime::new(ms),
    }
}

fn version(entries: &[(&str, u64)]) -> VersionVector {
    let mut v = VersionVector::new();
    for (actor, counter) in entries {
        v.set(*actor, *counter).unwrap();
    }
    v
}

fn capture(
    page: &str,
    page_gen: u64,
    epoch: u64,
    nodes: Vec<SemanticNode>,
    v: VersionVector,
    taken_at: BootStamp,
) -> Snapshot {
    SnapshotStore
        .capture(
            PageId::new(page).unwrap(),
            Generation::new(page_gen).unwrap(),
            Generation::new(epoch).unwrap(),
            nodes,
            v,
            taken_at,
        )
        .unwrap()
}

fn node(id: &str, value: &str) -> SemanticNode {
    SemanticNode::new(id, "textbox", id, value)
}

#[test]
fn diff_across_page_generation_is_rejected() {
    let store = SnapshotStore;
    let a = capture(
        "p",
        1,
        1,
        vec![node("n1", "1")],
        version(&[("A", 1)]),
        stamp("b", 10),
    );
    let b = capture(
        "p",
        2,
        1,
        vec![node("n1", "2")],
        version(&[("A", 2)]),
        stamp("b", 20),
    );
    assert_eq!(store.diff(&a, &b), Err(EngineError::StaleSnapshot));
    assert_eq!(store.diff(&b, &a), Err(EngineError::StaleSnapshot));
}

#[test]
fn diff_across_page_or_epoch_is_rejected() {
    let store = SnapshotStore;
    let a = capture(
        "p1",
        1,
        1,
        vec![node("n1", "1")],
        version(&[("A", 1)]),
        stamp("b", 10),
    );
    let other_page = capture(
        "p2",
        1,
        1,
        vec![node("n1", "1")],
        version(&[("A", 2)]),
        stamp("b", 20),
    );
    let other_epoch = capture(
        "p1",
        1,
        2,
        vec![node("n1", "1")],
        version(&[("A", 2)]),
        stamp("b", 20),
    );
    assert_eq!(store.diff(&a, &other_page), Err(EngineError::StaleSnapshot));
    assert_eq!(
        store.diff(&a, &other_epoch),
        Err(EngineError::StaleSnapshot)
    );
}

#[test]
fn diff_across_boot_is_expired() {
    let store = SnapshotStore;
    let a = capture(
        "p",
        1,
        1,
        vec![node("n1", "1")],
        version(&[("A", 1)]),
        stamp("boot-1", 10),
    );
    let b = capture(
        "p",
        1,
        1,
        vec![node("n1", "2")],
        version(&[("A", 2)]),
        stamp("boot-2", 10),
    );
    assert_eq!(store.diff(&a, &b), Err(EngineError::Expired));
    assert_eq!(store.diff(&b, &a), Err(EngineError::Expired));
}

#[test]
fn concurrent_versions_conflict_without_total_order() {
    let store = SnapshotStore;
    // A wrote once, B wrote once: neither happens-before the other.
    let a = capture(
        "p",
        1,
        1,
        vec![node("n1", "a")],
        version(&[("A", 1)]),
        stamp("b", 10),
    );
    let b = capture(
        "p",
        1,
        1,
        vec![node("n1", "b")],
        version(&[("B", 1)]),
        stamp("b", 20),
    );
    assert_eq!(store.diff(&a, &b), Err(EngineError::Conflict));
    assert_eq!(store.diff(&b, &a), Err(EngineError::Conflict));
}

#[test]
fn ordered_diff_reports_added_removed_changed_deterministically() {
    let store = SnapshotStore;
    // Insert in shuffled order; output must still be node_id-sorted.
    let before_nodes = vec![
        node("keep", "same"),
        node("gone-b", "x"),
        node("edit-z", "old-z"),
        node("gone-a", "x"),
        node("edit-a", "old-a"),
    ];
    let after_nodes = vec![
        node("new-b", "y"),
        node("edit-a", "new-a"),
        node("keep", "same"),
        node("new-a", "y"),
        node("edit-z", "new-z"),
    ];
    let a = capture(
        "p",
        1,
        1,
        before_nodes.clone(),
        version(&[("A", 1)]),
        stamp("b", 10),
    );
    let b = capture(
        "p",
        1,
        1,
        after_nodes.clone(),
        version(&[("A", 2)]),
        stamp("b", 20),
    );
    let diff = store.diff(&a, &b).unwrap();
    assert_eq!(diff.added, vec!["new-a".to_string(), "new-b".to_string()]);
    assert_eq!(
        diff.removed,
        vec!["gone-a".to_string(), "gone-b".to_string()]
    );
    assert_eq!(
        diff.changed
            .iter()
            .map(|c| c.node_id.as_str())
            .collect::<Vec<_>>(),
        vec!["edit-a", "edit-z"]
    );
    assert_eq!(diff.changed[0].before, node("edit-a", "old-a"));
    assert_eq!(diff.changed[0].after, node("edit-a", "new-a"));
    assert_eq!(diff.changed[1].before, node("edit-z", "old-z"));
    assert_eq!(diff.changed[1].after, node("edit-z", "new-z"));
    assert!(!diff.is_empty());

    // Determinism: rebuilding snapshots from reversed insertion order yields
    // the exact same diff value.
    let mut rev_before = before_nodes;
    rev_before.reverse();
    let mut rev_after = after_nodes;
    rev_after.reverse();
    let a2 = capture("p", 1, 1, rev_before, version(&[("A", 1)]), stamp("b", 10));
    let b2 = capture("p", 1, 1, rev_after, version(&[("A", 2)]), stamp("b", 20));
    assert_eq!(store.diff(&a2, &b2).unwrap(), diff);
}

#[test]
fn read_footprint_detects_double_write() {
    let store = SnapshotStore;
    let mut snap = capture(
        "p",
        1,
        1,
        vec![node("n1", "1"), node("n2", "2")],
        version(&[("A", 1)]),
        stamp("b", 10),
    );
    store.mark_read(&mut snap, "n1").unwrap();

    // Someone else advanced the version (non-DOM value write included):
    // the read node must fail the draft double-write CAS check.
    let foreign = version(&[("A", 1), ("B", 1)]);
    assert_eq!(
        store.check_read_footprint(&snap, "n1", &foreign),
        Err(EngineError::StaleSnapshot)
    );
    // Even a same-actor advance counts as "written since".
    assert_eq!(
        store.check_read_footprint(&snap, "n1", &version(&[("A", 2)])),
        Err(EngineError::StaleSnapshot)
    );
    // Unread node stays valid; unchanged version passes.
    assert_eq!(store.check_read_footprint(&snap, "n2", &foreign), Ok(()));
    assert_eq!(
        store.check_read_footprint(&snap, "n1", &version(&[("A", 1)])),
        Ok(())
    );
}

#[test]
fn reverse_order_diff_is_invalid_precondition() {
    let store = SnapshotStore;
    let a = capture(
        "p",
        1,
        1,
        vec![node("n1", "2")],
        version(&[("A", 2)]),
        stamp("b", 20),
    );
    let b = capture(
        "p",
        1,
        1,
        vec![node("n1", "1")],
        version(&[("A", 1)]),
        stamp("b", 10),
    );
    assert_eq!(store.diff(&a, &b), Err(EngineError::InvalidPrecondition));
    // Forward direction is a valid causal diff.
    assert!(!store.diff(&b, &a).unwrap().is_empty());
}

#[test]
fn equal_version_diff_is_empty() {
    let store = SnapshotStore;
    let v = version(&[("A", 1)]);
    let a = capture("p", 1, 1, vec![node("n1", "1")], v.clone(), stamp("b", 10));
    let b = capture("p", 1, 1, vec![node("n1", "1")], v, stamp("b", 20));
    let diff = store.diff(&a, &b).unwrap();
    assert!(diff.is_empty());
    assert_eq!(store.diff(&b, &a).unwrap(), diff);
}
