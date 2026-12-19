//! Versioned semantic snapshot and diff model.
//!
//! fixture only; ADR-RED-002/ADR-DD-001 not frozen; no real DOM.
//! Snapshots are in-process semantic values, never live DOM handles. Revision
//! monotonicity does not imply a transaction total order: cross-page or
//! cross-site relations are event-causal references only (AIPWE-DD-001 v1.1),
//! so concurrent versions are rejected instead of being totally ordered.

use crate::types::{compare_boot_stamps, BootStamp, Generation, PageId, VersionVector};
use crate::{EngineError, EngineResult};
use std::collections::{BTreeMap, BTreeSet};

/// A fixture semantic node; not a real DOM node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticNode {
    pub node_id: String,
    pub role: String,
    pub name: String,
    pub value: String,
}

impl SemanticNode {
    pub fn new(
        node_id: impl Into<String>,
        role: impl Into<String>,
        name: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        Self {
            node_id: node_id.into(),
            role: role.into(),
            name: name.into(),
            value: value.into(),
        }
    }
}

/// An immutable semantic snapshot bound to page identity, epoch, version and boot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub page_id: PageId,
    pub page_generation: Generation,
    pub document_epoch: Generation,
    pub version: VersionVector,
    pub nodes: BTreeMap<String, SemanticNode>,
    pub read_footprint: BTreeSet<String>,
    pub taken_at: BootStamp,
}

/// One changed node between two causally ordered snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeChange {
    pub node_id: String,
    pub before: SemanticNode,
    pub after: SemanticNode,
}

/// Deterministic diff: all lists are ordered by node_id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapshotDiff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<NodeChange>,
}

impl SnapshotDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Stateless fixture store; captures and compares in-process snapshots only.
#[derive(Debug, Clone, Copy, Default)]
pub struct SnapshotStore;

impl SnapshotStore {
    /// Captures a snapshot value. Empty or duplicate node ids are rejected.
    pub fn capture(
        &self,
        page_id: PageId,
        page_generation: Generation,
        document_epoch: Generation,
        nodes: Vec<SemanticNode>,
        version: VersionVector,
        taken_at: BootStamp,
    ) -> EngineResult<Snapshot> {
        let mut map = BTreeMap::new();
        for node in nodes {
            if node.node_id.trim().is_empty() {
                return Err(EngineError::InvalidPrecondition);
            }
            if map.insert(node.node_id.clone(), node).is_some() {
                return Err(EngineError::InvalidPrecondition);
            }
        }
        Ok(Snapshot {
            page_id,
            page_generation,
            document_epoch,
            version,
            nodes: map,
            read_footprint: BTreeSet::new(),
            taken_at,
        })
    }

    /// Records a read dependency; unknown nodes are rejected as InvalidLocator.
    pub fn mark_read(&self, snapshot: &mut Snapshot, node_id: &str) -> EngineResult<()> {
        if !snapshot.nodes.contains_key(node_id) {
            return Err(EngineError::InvalidLocator);
        }
        snapshot.read_footprint.insert(node_id.to_string());
        Ok(())
    }

    /// Compares two snapshots of the same page identity, epoch and boot.
    /// Concurrent versions yield Conflict; no global order is inferred.
    pub fn diff(&self, a: &Snapshot, b: &Snapshot) -> EngineResult<SnapshotDiff> {
        if a.page_id != b.page_id
            || a.page_generation != b.page_generation
            || a.document_epoch != b.document_epoch
        {
            return Err(EngineError::StaleSnapshot);
        }
        // Cross-boot readings are incomparable (Expired); same-boot ordering
        // itself is not used to infer causality.
        compare_boot_stamps(&a.taken_at, &b.taken_at)?;
        if a.version == b.version {
            return Ok(SnapshotDiff::default());
        }
        if a.version.concurrent_with(&b.version) {
            return Err(EngineError::Conflict);
        }
        if b.version.happens_before(&a.version) {
            return Err(EngineError::InvalidPrecondition);
        }
        // a.version happens-before b.version: compute a deterministic diff.
        let mut keys: BTreeSet<&str> = BTreeSet::new();
        keys.extend(a.nodes.keys().map(String::as_str));
        keys.extend(b.nodes.keys().map(String::as_str));
        let mut diff = SnapshotDiff::default();
        for key in keys {
            match (a.nodes.get(key), b.nodes.get(key)) {
                (None, Some(_)) => diff.added.push(key.to_string()),
                (Some(_), None) => diff.removed.push(key.to_string()),
                (Some(before), Some(after)) if before != after => diff.changed.push(NodeChange {
                    node_id: key.to_string(),
                    before: before.clone(),
                    after: after.clone(),
                }),
                _ => {}
            }
        }
        Ok(diff)
    }

    /// Draft double-write CAS check (ADR-DD-001, not frozen): a node that was
    /// read must not have been written by anyone else since the snapshot.
    pub fn check_read_footprint(
        &self,
        snapshot: &Snapshot,
        node_id: &str,
        current_version: &VersionVector,
    ) -> EngineResult<()> {
        if snapshot.read_footprint.contains(node_id) && *current_version != snapshot.version {
            return Err(EngineError::StaleSnapshot);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{BootId, UtcTime};

    fn stamp(boot: &str, ms: u64) -> BootStamp {
        BootStamp {
            boot_id: BootId::new(boot).unwrap(),
            time: UtcTime::new(ms),
        }
    }

    fn version(actor: &str, counter: u64) -> VersionVector {
        let mut v = VersionVector::new();
        v.set(actor, counter).unwrap();
        v
    }

    fn snapshot(nodes: Vec<SemanticNode>, v: VersionVector) -> Snapshot {
        SnapshotStore
            .capture(
                PageId::new("page-1").unwrap(),
                Generation::first(),
                Generation::first(),
                nodes,
                v,
                stamp("boot-1", 10),
            )
            .unwrap()
    }

    #[test]
    fn capture_rejects_empty_and_duplicate_node_ids() {
        let store = SnapshotStore;
        let bad = SemanticNode::new("  ", "textbox", "n", "v");
        assert_eq!(
            store
                .capture(
                    PageId::new("p").unwrap(),
                    Generation::first(),
                    Generation::first(),
                    vec![bad],
                    VersionVector::new(),
                    stamp("b", 1),
                )
                .err(),
            Some(EngineError::InvalidPrecondition)
        );
        let dup = SemanticNode::new("n1", "textbox", "n", "v");
        assert_eq!(
            store
                .capture(
                    PageId::new("p").unwrap(),
                    Generation::first(),
                    Generation::first(),
                    vec![dup.clone(), dup],
                    VersionVector::new(),
                    stamp("b", 1),
                )
                .err(),
            Some(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn mark_read_records_footprint_and_rejects_unknown_node() {
        let store = SnapshotStore;
        let mut snap = snapshot(
            vec![SemanticNode::new("n1", "textbox", "email", "")],
            version("A", 1),
        );
        assert_eq!(
            store.mark_read(&mut snap, "missing"),
            Err(EngineError::InvalidLocator)
        );
        assert!(snap.read_footprint.is_empty());
        assert_eq!(store.mark_read(&mut snap, "n1"), Ok(()));
        assert!(snap.read_footprint.contains("n1"));
        // Idempotent.
        assert_eq!(store.mark_read(&mut snap, "n1"), Ok(()));
        assert_eq!(snap.read_footprint.len(), 1);
    }

    #[test]
    fn equal_versions_yield_empty_diff() {
        let store = SnapshotStore;
        let v = version("A", 1);
        let a = snapshot(
            vec![SemanticNode::new("n1", "textbox", "x", "1")],
            v.clone(),
        );
        let b = snapshot(vec![SemanticNode::new("n1", "textbox", "x", "1")], v);
        let diff = store.diff(&a, &b).unwrap();
        assert!(diff.is_empty());
    }

    #[test]
    fn unchanged_nodes_are_not_reported() {
        let store = SnapshotStore;
        let a = snapshot(
            vec![SemanticNode::new("n1", "textbox", "x", "1")],
            version("A", 1),
        );
        let b = snapshot(
            vec![SemanticNode::new("n1", "textbox", "x", "1")],
            version("A", 2),
        );
        assert!(store.diff(&a, &b).unwrap().is_empty());
    }

    #[test]
    fn footprint_check_ignores_unread_nodes_and_equal_versions() {
        let store = SnapshotStore;
        let mut snap = snapshot(
            vec![
                SemanticNode::new("n1", "textbox", "x", "1"),
                SemanticNode::new("n2", "button", "y", ""),
            ],
            version("A", 1),
        );
        store.mark_read(&mut snap, "n1").unwrap();
        // n2 was never read: a foreign write does not invalidate it.
        assert_eq!(
            store.check_read_footprint(&snap, "n2", &version("B", 9)),
            Ok(())
        );
        // n1 was read but nobody wrote since: same version passes.
        assert_eq!(
            store.check_read_footprint(&snap, "n1", &version("A", 1)),
            Ok(())
        );
    }
}
