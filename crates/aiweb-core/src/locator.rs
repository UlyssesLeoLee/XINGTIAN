//! Dynamic locator resolution and strict CAS write arbitration.
//!
//! fixture only; ADR-RED-002 not frozen; no real DOM.
//!
//! This is a controlled in-process model: nodes are plain values in a
//! `BTreeMap`, "resolution" is an exact-match scan, and "concurrency" is
//! simulated by sequential submissions. No browser capability is claimed.
use crate::types::{Generation, VersionVector};
use crate::{EngineError, EngineResult};
use std::collections::{BTreeMap, BTreeSet};

/// A single fixture node. Plain value; no live handle, no real DOM backing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureNode {
    pub node_id: String,
    pub role: String,
    pub name: String,
    pub value: String,
}

/// A mutation request applied atomically by [`FixtureTree::mutate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mutation {
    Insert(FixtureNode),
    Remove(String),
    SetValue { node_id: String, value: String },
}

/// In-process fixture tree with a monotonic generation (reuses `Generation`).
#[derive(Debug, Clone)]
pub struct FixtureTree {
    pub nodes: BTreeMap<String, FixtureNode>,
    pub generation: Generation,
}

impl Default for FixtureTree {
    fn default() -> Self {
        Self::new()
    }
}

impl FixtureTree {
    pub fn new() -> Self {
        Self {
            nodes: BTreeMap::new(),
            generation: Generation::first(),
        }
    }

    /// Applies one mutation; every successful mutation advances the generation
    /// so previously resolved locators are invalidated (fail-closed staleness).
    pub fn mutate(&mut self, mutation: Mutation) -> EngineResult<()> {
        match mutation {
            Mutation::Insert(node) => {
                if node.node_id.trim().is_empty() {
                    return Err(EngineError::InvalidPrecondition);
                }
                if self.nodes.contains_key(&node.node_id) {
                    return Err(EngineError::Conflict);
                }
                self.nodes.insert(node.node_id.clone(), node);
            }
            Mutation::Remove(node_id) => {
                if self.nodes.remove(&node_id).is_none() {
                    return Err(EngineError::InvalidLocator);
                }
            }
            Mutation::SetValue { node_id, value } => {
                let node = self
                    .nodes
                    .get_mut(&node_id)
                    .ok_or(EngineError::InvalidLocator)?;
                node.value = value;
            }
        }
        self.generation = self.generation.next()?;
        Ok(())
    }
}

/// Declarative locator description; at least one non-empty condition required.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocatorDesc {
    pub role: Option<String>,
    pub name: Option<String>,
    pub node_id: Option<String>,
}

/// A locator resolved against one exact tree generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLocator {
    pub node_id: String,
    pub tree_generation: Generation,
}

fn condition_ok(value: &Option<String>) -> EngineResult<bool> {
    match value {
        None => Ok(false),
        Some(v) if v.trim().is_empty() => Err(EngineError::InvalidPrecondition),
        Some(_) => Ok(true),
    }
}

/// Resolves a descriptor against the current tree. DYNAMIC_LOCATOR contract:
/// callers must re-resolve before every action; 0 matches and >1 matches both
/// fail closed with `InvalidLocator` (no guessing, no cached element handles).
pub fn resolve(tree: &FixtureTree, desc: &LocatorDesc) -> EngineResult<ResolvedLocator> {
    let has_role = condition_ok(&desc.role)?;
    let has_name = condition_ok(&desc.name)?;
    let has_id = condition_ok(&desc.node_id)?;
    if !has_role && !has_name && !has_id {
        return Err(EngineError::InvalidPrecondition);
    }
    let mut matched: Option<&str> = None;
    for node in tree.nodes.values() {
        let hit = desc.role.as_ref().is_none_or(|r| &node.role == r)
            && desc.name.as_ref().is_none_or(|n| &node.name == n)
            && desc.node_id.as_ref().is_none_or(|i| &node.node_id == i);
        if hit {
            if matched.is_some() {
                // Ambiguous: more than one match, fail closed.
                return Err(EngineError::InvalidLocator);
            }
            matched = Some(&node.node_id);
        }
    }
    match matched {
        Some(node_id) => Ok(ResolvedLocator {
            node_id: node_id.to_string(),
            tree_generation: tree.generation,
        }),
        None => Err(EngineError::InvalidLocator),
    }
}

/// Uses a resolved locator. If the tree generation has advanced, the locator
/// is stale and the caller MUST re-resolve (`StaleSnapshot`); stale element
/// handles are never silently reused.
pub fn use_locator<'a>(
    tree: &'a FixtureTree,
    resolved: &ResolvedLocator,
) -> EngineResult<&'a FixtureNode> {
    if resolved.tree_generation != tree.generation {
        return Err(EngineError::StaleSnapshot);
    }
    tree.nodes
        .get(&resolved.node_id)
        .ok_or(EngineError::InvalidLocator)
}

/// Single-actor counter used to advance a node version after a successful CAS.
const WRITE_ACTOR: &str = "fixture-writer";

#[derive(Debug, Clone)]
struct WriteSlot {
    version: VersionVector,
    value: String,
}

/// Strict CAS write arbiter over fixture node values.
///
/// fixture only; ADR-RED-002 not frozen; no real DOM.
/// Validation and mutation are linearized inside one `&mut self` call; there
/// is no real concurrency here — "concurrent writers" are modeled as
/// sequential submissions carrying the same expected version.
#[derive(Debug, Clone, Default)]
pub struct WriteArbiter {
    slots: BTreeMap<String, WriteSlot>,
    seen_keys: BTreeSet<String>,
    dispatched: u64,
}

impl WriteArbiter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a writable node starting from the empty version vector.
    pub fn register(&mut self, node_id: &str, initial_value: &str) -> EngineResult<()> {
        if node_id.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if self.slots.contains_key(node_id) {
            return Err(EngineError::Conflict);
        }
        self.slots.insert(
            node_id.to_string(),
            WriteSlot {
                version: VersionVector::new(),
                value: initial_value.to_string(),
            },
        );
        Ok(())
    }

    /// Current version of a node; callers pass this as `expected` to `write`.
    pub fn version(&self, node_id: &str) -> EngineResult<VersionVector> {
        self.slots
            .get(node_id)
            .map(|s| s.version.clone())
            .ok_or(EngineError::InvalidLocator)
    }

    pub fn value(&self, node_id: &str) -> EngineResult<&str> {
        self.slots
            .get(node_id)
            .map(|s| s.value.as_str())
            .ok_or(EngineError::InvalidLocator)
    }

    /// STRICT_CAS: succeeds only when `expected` equals the current version
    /// exactly; any mismatch is `Conflict`. A reused idempotency key is
    /// rejected (`IdempotencyKeyReuse`). Keys are recorded only on success, so
    /// a failed attempt may be retried with the same key after re-reading.
    pub fn write(
        &mut self,
        node_id: &str,
        expected: &VersionVector,
        new_value: &str,
        idempotency_key: &str,
    ) -> EngineResult<()> {
        if idempotency_key.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if self.seen_keys.contains(idempotency_key) {
            return Err(EngineError::IdempotencyKeyReuse);
        }
        let slot = self
            .slots
            .get_mut(node_id)
            .ok_or(EngineError::InvalidLocator)?;
        if &slot.version != expected {
            return Err(EngineError::Conflict);
        }
        slot.value = new_value.to_string();
        let next = slot.version.get(WRITE_ACTOR) + 1;
        slot.version.set(WRITE_ACTOR, next)?;
        self.seen_keys.insert(idempotency_key.to_string());
        self.dispatched += 1;
        Ok(())
    }

    /// Number of successful writes; each success records exactly one dispatch.
    pub fn dispatch_count(&self) -> u64 {
        self.dispatched
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, role: &str, name: &str) -> FixtureNode {
        FixtureNode {
            node_id: id.into(),
            role: role.into(),
            name: name.into(),
            value: String::new(),
        }
    }

    #[test]
    fn empty_desc_is_invalid_precondition() {
        let tree = FixtureTree::new();
        assert_eq!(
            resolve(&tree, &LocatorDesc::default()),
            Err(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn blank_condition_is_invalid_precondition() {
        let tree = FixtureTree::new();
        let desc = LocatorDesc {
            role: Some("  ".into()),
            ..LocatorDesc::default()
        };
        assert_eq!(resolve(&tree, &desc), Err(EngineError::InvalidPrecondition));
    }

    #[test]
    fn resolve_by_role_and_name_and_id() {
        let mut tree = FixtureTree::new();
        tree.mutate(Mutation::Insert(node("n1", "button", "OK")))
            .unwrap();
        let desc = LocatorDesc {
            role: Some("button".into()),
            name: Some("OK".into()),
            node_id: Some("n1".into()),
        };
        let r = resolve(&tree, &desc).unwrap();
        assert_eq!(r.node_id, "n1");
        assert_eq!(r.tree_generation, tree.generation);
        assert_eq!(use_locator(&tree, &r).unwrap().role, "button");
    }

    #[test]
    fn mutate_advances_generation() {
        let mut tree = FixtureTree::new();
        let g0 = tree.generation;
        tree.mutate(Mutation::Insert(node("n1", "textbox", "q")))
            .unwrap();
        assert!(tree.generation > g0);
        let g1 = tree.generation;
        tree.mutate(Mutation::SetValue {
            node_id: "n1".into(),
            value: "x".into(),
        })
        .unwrap();
        assert!(tree.generation > g1);
        tree.mutate(Mutation::Remove("n1".into())).unwrap();
        assert!(tree.generation > g1.next().unwrap());
    }

    #[test]
    fn failed_mutation_keeps_generation() {
        let mut tree = FixtureTree::new();
        let g0 = tree.generation;
        assert_eq!(
            tree.mutate(Mutation::Remove("missing".into())),
            Err(EngineError::InvalidLocator)
        );
        assert_eq!(tree.generation, g0);
    }

    #[test]
    fn generation_exhaustion_fails_closed() {
        let mut tree = FixtureTree {
            nodes: BTreeMap::new(),
            generation: Generation::new(u64::MAX).unwrap(),
        };
        assert_eq!(
            tree.mutate(Mutation::Insert(node("n1", "button", "OK"))),
            Err(EngineError::ResourceExhausted)
        );
    }

    #[test]
    fn cas_success_increments_version_and_dispatch() {
        let mut arb = WriteArbiter::new();
        arb.register("n1", "old").unwrap();
        let v0 = arb.version("n1").unwrap();
        arb.write("n1", &v0, "new", "k1").unwrap();
        let v1 = arb.version("n1").unwrap();
        assert!(v0.happens_before(&v1));
        assert_eq!(arb.value("n1").unwrap(), "new");
        assert_eq!(arb.dispatch_count(), 1);
    }

    #[test]
    fn failed_write_does_not_consume_key() {
        let mut arb = WriteArbiter::new();
        arb.register("n1", "old").unwrap();
        let mut stale = VersionVector::new();
        stale.set(WRITE_ACTOR, 9).unwrap();
        assert_eq!(
            arb.write("n1", &stale, "x", "k1"),
            Err(EngineError::Conflict)
        );
        // Retry boundary: the failed attempt left the key unused.
        let v = arb.version("n1").unwrap();
        arb.write("n1", &v, "x", "k1").unwrap();
        assert_eq!(arb.dispatch_count(), 1);
    }

    #[test]
    fn unknown_node_and_blank_inputs_rejected() {
        let mut arb = WriteArbiter::new();
        let v = VersionVector::new();
        assert_eq!(
            arb.write("ghost", &v, "x", "k1"),
            Err(EngineError::InvalidLocator)
        );
        arb.register("n1", "old").unwrap();
        assert_eq!(
            arb.write("n1", &v, "x", "  "),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(arb.register("n1", "dup"), Err(EngineError::Conflict));
        assert_eq!(
            arb.register(" ", "x"),
            Err(EngineError::InvalidPrecondition)
        );
    }
}
