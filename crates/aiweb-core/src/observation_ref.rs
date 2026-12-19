//! Controlled in-process fixture for ephemeral observation references and
//! snapshot freshness (work package P3-05).
//!
//! # What this module is (and is not)
//!
//! This is a **controlled in-process fixture** built on deterministic semantic
//! values only. It is **not** a real DOM or layout snapshot, **not** a browser
//! engine, and performs **no** real screenshots, rendering, or iframe capture.
//! `ObservationScope::FrameSubtree` merely records a scope label; nothing is
//! fetched or traversed. The module encodes a small semantic model:
//!
//! * An `Observation` is an immutable, page-local snapshot of ephemeral
//!   observation references (`ref_id -> (role, name)`), bound to a page name,
//!   a page generation, a snapshot version, and an observation scope.
//! * References are **temporary**: they are only valid against the exact page
//!   generation and snapshot version that produced them. Once the page changes
//!   (a newer snapshot is recorded, or the page advances to a new generation),
//!   the caller must re-observe the page and take fresh references. Every old
//!   reference is invalidated as a whole, never resolved "best effort".
//! * `RefResolver` records the latest observation per page and resolves
//!   references only against that latest snapshot. It never caches or keeps
//!   historical snapshots.
//!
//! Everything is deterministic: no clock, no threads, no randomness, no
//! network, no filesystem.
//!
//! # Observation construction rules
//!
//! `Observation::new(page, page_generation, snapshot_version, scope, nodes)`:
//!
//! * `page` must be non-empty after trimming and must not contain whitespace;
//!   otherwise `InvalidPrecondition`.
//! * `page_generation` and `snapshot_version` must both be `>= 1`; zero yields
//!   `InvalidPrecondition`.
//! * `ObservationScope::FrameSubtree(frame)`: `frame` must be non-empty after
//!   trimming; otherwise `InvalidPrecondition`. (Only the trim-empty check is
//!   applied to the frame label; the label is recorded verbatim.)
//! * `nodes` is a slice of `(ref_id, role, name)` processed in input order.
//!   For each entry: `ref_id` must be non-empty after trimming and must not
//!   contain whitespace (forms such as `@3` or `e5` are fine); `role` and
//!   `name` must be non-empty after trimming; otherwise `InvalidPrecondition`.
//!   Stored `role`/`name` are kept verbatim.
//! * A `ref_id` that already appeared earlier in the same `nodes` slice yields
//!   `Conflict`. Validation of an entry happens before its duplicate check.
//! * An empty `nodes` slice is legal: an empty snapshot is a valid observation
//!   (it simply makes every reference lookup `InvalidLocator`).
//!
//! Because the fields of `Observation` are private and only `Observation::new`
//! can build one, every `Observation` value is valid by construction.
//!
//! # Recording rules (`RefResolver::record`)
//!
//! `record` registers the given observation as the *latest* snapshot of its
//! page and returns its `snapshot_version`. A failed `record` never mutates
//! the resolver. Per-page state is `(current_generation, latest_snapshot)`;
//! after `advance_page_generation` the page keeps its new generation but has
//! no latest snapshot, and its current snapshot version is treated as `0`.
//!
//! 1. **Page not yet registered**: the first observation of a page must carry
//!    `snapshot_version == 1` (any `page_generation >= 1` is accepted and
//!    becomes the page's recorded generation). Any other version yields
//!    `InvalidPrecondition`.
//! 2. **Page already registered**, comparing the observation's generation
//!    with the page's current generation:
//!    * `observation.page_generation < current_generation` -> `StaleSnapshot`
//!      (old generation; never resurrected).
//!    * `observation.page_generation == current_generation`: let `C` be the
//!      current snapshot version (`0` when no snapshot is held, i.e. right
//!      after an advance).
//!      - `snapshot_version <= C` -> `StaleSnapshot` (rollback or replay);
//!      - `snapshot_version > C + 1` -> `InvalidPrecondition` (version jump);
//!      - `snapshot_version == C + 1` -> accepted and replaces the latest
//!        snapshot. If `C == u64::MAX` the increment cannot be represented:
//!        `ResourceExhausted`.
//!    * `observation.page_generation > current_generation`: the new generation
//!      restarts snapshot numbering, so it must carry `snapshot_version == 1`;
//!      any other version yields `InvalidPrecondition`. On success both the
//!      recorded generation and the latest snapshot are replaced.
//!
//! # Advancing a page generation (`RefResolver::advance_page_generation`)
//!
//! Models navigation / document replacement of a page. A blank or unregistered
//! page yields `InvalidPrecondition`. Otherwise the generation is incremented
//! by one (overflow at `u64::MAX` yields `ResourceExhausted`, state unchanged),
//! the latest snapshot is cleared, and `(new_generation, 0)` is returned.
//! Afterwards every old observation of that page resolves to `StaleSnapshot`,
//! and the only observation accepted for the new generation is one with
//! `snapshot_version == 1`.
//!
//! # Resolution rules and fixed check order (`RefResolver::resolve`)
//!
//! `resolve(page, page_generation, snapshot_version, ref_id)` applies these
//! checks in this exact order and returns the first failure encountered:
//!
//! 1. **Argument / registration validity** -> `InvalidPrecondition` if `page`
//!    is blank, `page_generation == 0`, `snapshot_version == 0`, or `page` is
//!    not registered. (A `page` that contains whitespace cannot be registered,
//!    so it fails here as `InvalidPrecondition`.)
//! 2. **Freshness** -> `StaleSnapshot` if the page currently holds no snapshot,
//!    or `page_generation` differs from the page's current generation, or
//!    `snapshot_version` differs from the latest snapshot version. This check
//!    runs before any reference lookup, so an old generation or old version
//!    always reports `StaleSnapshot` even when `ref_id` is unknown or blank.
//! 3. **Reference lookup** -> `InvalidLocator` if `ref_id` is empty/whitespace
//!    only or is not present in the latest snapshot's reference table.
//! 4. Otherwise the matching `&ObservedNode` is returned.
//!
//! Fresh references for a changed page therefore require: record the new
//! observation (or advance the generation and record a version-1 observation),
//! then resolve using the new `(page_generation, snapshot_version)` pair.
//!
//! # Boundaries
//!
//! * The fixture does not model DOM identity, layout boxes, bounding boxes,
//!   visibility/actionability, screenshots, or iframe traversal; `role` and
//!   `name` are opaque labels used only for equality assertions.
//! * References are compared by exact string key; no normalisation is applied.
//! * `RefResolver` holds at most one snapshot per page and has no eviction
//!   beyond replacement; page count is bounded only by memory.
//! * No cross-page ordering is implied: pages are independent, and an
//!   observation only ever affects its own page.

use crate::{EngineError, EngineResult};
use std::collections::BTreeMap;

/// The scope an observation was taken over. Pure label in this fixture; no
/// rendering, screenshot, or frame traversal is performed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObservationScope {
    /// Only the visible viewport region (semantic label only).
    Viewport,
    /// The whole document/page (semantic label only).
    FullPage,
    /// A labelled frame subtree; the label must be non-empty after trimming.
    FrameSubtree(String),
}

/// A referenced node's semantic description. Fixture value only; not a DOM
/// handle and carries no live binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObservedNode {
    role: String,
    name: String,
}

impl ObservedNode {
    /// Builds a fixture node label pair. No validation is applied here;
    /// `Observation::new` enforces non-empty `role`/`name`.
    pub fn new(role: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            name: name.into(),
        }
    }

    /// The node's role label.
    pub fn role(&self) -> &str {
        &self.role
    }

    /// The node's accessible-name label.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// An immutable, page-local observation snapshot of ephemeral references.
/// Bound to page, page generation, snapshot version and scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    page: String,
    page_generation: u64,
    snapshot_version: u64,
    scope: ObservationScope,
    refs: BTreeMap<String, ObservedNode>,
}

/// Returns true when `value` is non-empty after trimming and contains no
/// whitespace anywhere.
fn is_valid_identifier(value: &str) -> bool {
    !value.trim().is_empty() && !value.chars().any(char::is_whitespace)
}

impl Observation {
    /// Builds a validated observation. See the module docs for the full list
    /// of construction rules: invalid page/generation/version/scope or
    /// node fields yield `InvalidPrecondition`; duplicate `ref_id` yields
    /// `Conflict`. An empty `nodes` slice is a valid empty snapshot.
    pub fn new(
        page: &str,
        page_generation: u64,
        snapshot_version: u64,
        scope: ObservationScope,
        nodes: &[(&str, &str, &str)],
    ) -> EngineResult<Self> {
        if !is_valid_identifier(page) {
            return Err(EngineError::InvalidPrecondition);
        }
        if page_generation == 0 || snapshot_version == 0 {
            return Err(EngineError::InvalidPrecondition);
        }
        if let ObservationScope::FrameSubtree(frame) = &scope {
            if frame.trim().is_empty() {
                return Err(EngineError::InvalidPrecondition);
            }
        }
        let mut refs = BTreeMap::new();
        for &(ref_id, role, name) in nodes {
            if !is_valid_identifier(ref_id) || role.trim().is_empty() || name.trim().is_empty() {
                return Err(EngineError::InvalidPrecondition);
            }
            if refs.contains_key(ref_id) {
                return Err(EngineError::Conflict);
            }
            refs.insert(
                ref_id.to_string(),
                ObservedNode {
                    role: role.to_string(),
                    name: name.to_string(),
                },
            );
        }
        Ok(Self {
            page: page.to_string(),
            page_generation,
            snapshot_version,
            scope,
            refs,
        })
    }

    /// The page this observation belongs to.
    pub fn page(&self) -> &str {
        &self.page
    }

    /// The page generation this observation was taken in.
    pub fn page_generation(&self) -> u64 {
        self.page_generation
    }

    /// The snapshot version within this page generation.
    pub fn snapshot_version(&self) -> u64 {
        self.snapshot_version
    }

    /// The scope label recorded for this observation.
    pub fn scope(&self) -> &ObservationScope {
        &self.scope
    }

    /// All ephemeral references of this observation, ordered by `ref_id`.
    pub fn refs(&self) -> &BTreeMap<String, ObservedNode> {
        &self.refs
    }

    /// Number of references in this observation (may be zero).
    pub fn len(&self) -> usize {
        self.refs.len()
    }

    /// True when the observation holds no references (empty snapshot).
    pub fn is_empty(&self) -> bool {
        self.refs.is_empty()
    }

    /// Looks up a reference in this observation without any freshness check.
    pub fn get_ref(&self, ref_id: &str) -> Option<&ObservedNode> {
        self.refs.get(ref_id)
    }
}

#[derive(Clone, Debug)]
struct PageSlot {
    generation: u64,
    latest: Option<Observation>,
}

/// Per-page registry of the latest observation; resolves ephemeral references
/// only against the current generation and latest snapshot version.
/// Fixture only: in-process, deterministic, no live DOM handles.
#[derive(Clone, Debug, Default)]
pub struct RefResolver {
    pages: BTreeMap<String, PageSlot>,
}

impl RefResolver {
    /// Creates an empty resolver with no registered pages.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `observation` as the latest snapshot of its page and returns
    /// its `snapshot_version`. See the module docs for the monotonic version
    /// and generation rules. A failed call leaves the resolver unchanged.
    pub fn record(&mut self, observation: &Observation) -> EngineResult<u64> {
        let page = observation.page.as_str();
        let generation = observation.page_generation;
        let version = observation.snapshot_version;
        match self.pages.get(page) {
            None => {
                if version != 1 {
                    return Err(EngineError::InvalidPrecondition);
                }
                self.pages.insert(
                    page.to_string(),
                    PageSlot {
                        generation,
                        latest: Some(observation.clone()),
                    },
                );
                Ok(version)
            }
            Some(slot) => {
                if generation < slot.generation {
                    return Err(EngineError::StaleSnapshot);
                }
                if generation == slot.generation {
                    let current_version = slot
                        .latest
                        .as_ref()
                        .map_or(0, |latest| latest.snapshot_version);
                    let next_version = current_version
                        .checked_add(1)
                        .ok_or(EngineError::ResourceExhausted)?;
                    if version <= current_version {
                        return Err(EngineError::StaleSnapshot);
                    }
                    if version > next_version {
                        return Err(EngineError::InvalidPrecondition);
                    }
                    self.pages.insert(
                        page.to_string(),
                        PageSlot {
                            generation,
                            latest: Some(observation.clone()),
                        },
                    );
                    Ok(version)
                } else {
                    if version != 1 {
                        return Err(EngineError::InvalidPrecondition);
                    }
                    self.pages.insert(
                        page.to_string(),
                        PageSlot {
                            generation,
                            latest: Some(observation.clone()),
                        },
                    );
                    Ok(version)
                }
            }
        }
    }

    /// Advances a registered page to the next generation (navigation /
    /// document replacement) and clears its latest snapshot, invalidating all
    /// previous references. Returns `(new_generation, 0)`.
    /// Blank or unregistered pages yield `InvalidPrecondition`; overflow at
    /// `u64::MAX` yields `ResourceExhausted` and leaves state unchanged.
    pub fn advance_page_generation(&mut self, page: &str) -> EngineResult<(u64, u64)> {
        if page.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let slot = self
            .pages
            .get_mut(page)
            .ok_or(EngineError::InvalidPrecondition)?;
        let next_generation = slot
            .generation
            .checked_add(1)
            .ok_or(EngineError::ResourceExhausted)?;
        slot.generation = next_generation;
        slot.latest = None;
        Ok((next_generation, 0))
    }

    /// Resolves `ref_id` against the latest snapshot of `page`, applying the
    /// fixed check order documented at module level:
    /// 1. argument/registration validity -> `InvalidPrecondition`;
    /// 2. freshness of generation and snapshot version -> `StaleSnapshot`;
    /// 3. reference lookup -> `InvalidLocator`;
    /// 4. success returns the matching node.
    pub fn resolve(
        &self,
        page: &str,
        page_generation: u64,
        snapshot_version: u64,
        ref_id: &str,
    ) -> EngineResult<&ObservedNode> {
        if page.trim().is_empty() || page_generation == 0 || snapshot_version == 0 {
            return Err(EngineError::InvalidPrecondition);
        }
        let slot = self
            .pages
            .get(page)
            .ok_or(EngineError::InvalidPrecondition)?;
        let latest = match &slot.latest {
            Some(latest)
                if page_generation == slot.generation
                    && snapshot_version == latest.snapshot_version =>
            {
                latest
            }
            _ => return Err(EngineError::StaleSnapshot),
        };
        if ref_id.trim().is_empty() {
            return Err(EngineError::InvalidLocator);
        }
        latest.refs.get(ref_id).ok_or(EngineError::InvalidLocator)
    }

    /// Returns `(current_generation, current_snapshot_version)` for a
    /// registered page, where the version is `0` when no snapshot is held
    /// (freshly advanced generation). Unregistered pages return `None`.
    pub fn current(&self, page: &str) -> Option<(u64, u64)> {
        self.pages.get(page).map(|slot| {
            (
                slot.generation,
                slot.latest
                    .as_ref()
                    .map_or(0, |latest| latest.snapshot_version),
            )
        })
    }

    /// True when `page` has been registered at least once.
    pub fn is_registered(&self, page: &str) -> bool {
        self.pages.contains_key(page)
    }

    /// Number of registered pages.
    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(page: &str, generation: u64, version: u64, nodes: &[(&str, &str, &str)]) -> Observation {
        Observation::new(page, generation, version, ObservationScope::Viewport, nodes).unwrap()
    }

    #[test]
    fn first_record_requires_version_one() {
        let mut resolver = RefResolver::new();
        let jump = obs("p1", 1, 2, &[("@1", "button", "Save")]);
        assert_eq!(
            resolver.record(&jump),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(!resolver.is_registered("p1"));
        assert_eq!(resolver.page_count(), 0);

        let first = obs("p1", 7, 1, &[("@1", "button", "Save")]);
        assert_eq!(resolver.record(&first), Ok(1));
        assert_eq!(resolver.current("p1"), Some((7, 1)));
        assert_eq!(resolver.page_count(), 1);
    }

    #[test]
    fn same_generation_versions_must_be_monotonic() {
        let mut resolver = RefResolver::new();
        assert_eq!(
            resolver.record(&obs("p1", 1, 1, &[("@1", "a", "b")])),
            Ok(1)
        );

        // Rollback / replay is stale, not a precondition error.
        assert_eq!(
            resolver.record(&obs("p1", 1, 1, &[("@1", "a", "b")])),
            Err(EngineError::StaleSnapshot)
        );
        // Version jump is rejected.
        assert_eq!(
            resolver.record(&obs("p1", 1, 3, &[("@2", "a", "b")])),
            Err(EngineError::InvalidPrecondition)
        );
        // Neither failure changed state.
        assert_eq!(resolver.current("p1"), Some((1, 1)));
        assert_eq!(
            resolver.resolve("p1", 1, 1, "@1").unwrap(),
            &ObservedNode::new("a", "b")
        );

        // Exact next version succeeds and replaces the snapshot.
        assert_eq!(
            resolver.record(&obs("p1", 1, 2, &[("@2", "a", "c")])),
            Ok(2)
        );
        assert_eq!(resolver.current("p1"), Some((1, 2)));
        assert_eq!(
            resolver.resolve("p1", 1, 2, "@2").unwrap(),
            &ObservedNode::new("a", "c")
        );
        assert_eq!(
            resolver.resolve("p1", 1, 1, "@1"),
            Err(EngineError::StaleSnapshot)
        );
    }

    #[test]
    fn new_generation_restarts_at_version_one() {
        let mut resolver = RefResolver::new();
        resolver
            .record(&obs("p1", 1, 1, &[("@1", "a", "b")]))
            .unwrap();
        resolver
            .record(&obs("p1", 1, 2, &[("@1", "a", "b")]))
            .unwrap();

        // A newer generation with a non-1 version is rejected.
        assert_eq!(
            resolver.record(&obs("p1", 2, 2, &[("@9", "a", "b")])),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(resolver.current("p1"), Some((1, 2)));

        assert_eq!(
            resolver.record(&obs("p1", 2, 1, &[("@9", "a", "b")])),
            Ok(1)
        );
        assert_eq!(resolver.current("p1"), Some((2, 1)));
        assert_eq!(
            resolver.resolve("p1", 2, 1, "@9").unwrap(),
            &ObservedNode::new("a", "b")
        );
        // Any older generation is stale, regardless of the snapshot version.
        assert_eq!(
            resolver.record(&obs("p1", 1, 1, &[("@1", "a", "b")])),
            Err(EngineError::StaleSnapshot)
        );
        assert_eq!(
            resolver.record(&obs("p1", 1, 9, &[("@1", "a", "b")])),
            Err(EngineError::StaleSnapshot)
        );
        assert_eq!(resolver.current("p1"), Some((2, 1)));
    }

    #[test]
    fn empty_snapshot_is_valid() {
        let mut resolver = RefResolver::new();
        let empty = Observation::new("p1", 1, 1, ObservationScope::FullPage, &[]).unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
        assert_eq!(resolver.record(&empty), Ok(1));
        assert_eq!(
            resolver.resolve("p1", 1, 1, "@1"),
            Err(EngineError::InvalidLocator)
        );
        // An empty snapshot replaces the latest non-empty one just the same.
        resolver
            .record(&obs("p1", 1, 2, &[("@1", "a", "b")]))
            .unwrap();
        assert!(resolver.resolve("p1", 1, 2, "@1").is_ok());
        let empty_again = Observation::new("p1", 1, 3, ObservationScope::FullPage, &[]).unwrap();
        assert_eq!(resolver.record(&empty_again), Ok(3));
        assert_eq!(
            resolver.resolve("p1", 1, 3, "@1"),
            Err(EngineError::InvalidLocator)
        );
        assert_eq!(
            resolver.resolve("p1", 1, 2, "@1"),
            Err(EngineError::StaleSnapshot)
        );
    }

    #[test]
    fn pages_are_independent() {
        let mut resolver = RefResolver::new();
        resolver
            .record(&obs("p1", 1, 1, &[("@1", "button", "One")]))
            .unwrap();
        resolver
            .record(&obs("p2", 5, 1, &[("@1", "button", "Two")]))
            .unwrap();
        assert_eq!(resolver.page_count(), 2);
        assert_eq!(
            resolver.resolve("p2", 5, 1, "@1").unwrap(),
            &ObservedNode::new("button", "Two")
        );
        // Staleness of p1 does not affect p2.
        resolver
            .record(&obs("p1", 1, 2, &[("@2", "button", "OneB")]))
            .unwrap();
        assert_eq!(
            resolver.resolve("p1", 1, 1, "@1"),
            Err(EngineError::StaleSnapshot)
        );
        assert_eq!(
            resolver.resolve("p2", 5, 1, "@1").unwrap(),
            &ObservedNode::new("button", "Two")
        );
        resolver.advance_page_generation("p1").unwrap();
        assert_eq!(resolver.current("p2"), Some((5, 1)));
        // Unknown pages are not registered and never resolved.
        assert!(!resolver.is_registered("p3"));
        assert_eq!(resolver.current("p3"), None);
        assert_eq!(
            resolver.resolve("p3", 1, 1, "@1"),
            Err(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn advance_unknown_or_blank_page_rejected() {
        let mut resolver = RefResolver::new();
        assert_eq!(
            resolver.advance_page_generation("ghost"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            resolver.advance_page_generation("   "),
            Err(EngineError::InvalidPrecondition)
        );
        resolver
            .record(&obs("p1", 3, 1, &[("@1", "a", "b")]))
            .unwrap();
        assert_eq!(resolver.advance_page_generation("p1"), Ok((4, 0)));
        assert_eq!(resolver.advance_page_generation("p1"), Ok((5, 0)));
        assert_eq!(resolver.current("p1"), Some((5, 0)));
        // After advance only version 1 of the new generation is accepted.
        assert_eq!(
            resolver.record(&obs("p1", 5, 2, &[("@1", "a", "b")])),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            resolver.record(&obs("p1", 5, 1, &[("@1", "a", "b")])),
            Ok(1)
        );
    }

    #[test]
    fn advance_overflow_fails_closed_without_mutation() {
        let mut resolver = RefResolver::new();
        let max = Observation::new(
            "p1",
            u64::MAX,
            1,
            ObservationScope::Viewport,
            &[("@1", "a", "b")],
        )
        .unwrap();
        resolver.record(&max).unwrap();
        assert_eq!(
            resolver.advance_page_generation("p1"),
            Err(EngineError::ResourceExhausted)
        );
        assert_eq!(resolver.current("p1"), Some((u64::MAX, 1)));
        assert_eq!(
            resolver.resolve("p1", u64::MAX, 1, "@1").unwrap(),
            &ObservedNode::new("a", "b")
        );
    }

    #[test]
    fn observation_accessors_and_scope_are_recorded() {
        let scoped = Observation::new(
            "p1",
            2,
            1,
            ObservationScope::FrameSubtree("frame-7".into()),
            &[("@3", "link", "Docs"), ("e5", "button", "Go")],
        )
        .unwrap();
        assert_eq!(scoped.page(), "p1");
        assert_eq!(scoped.page_generation(), 2);
        assert_eq!(scoped.snapshot_version(), 1);
        assert_eq!(
            scoped.scope(),
            &ObservationScope::FrameSubtree("frame-7".into())
        );
        assert_eq!(scoped.len(), 2);
        assert!(!scoped.is_empty());
        assert_eq!(scoped.get_ref("@3").unwrap().role(), "link");
        assert_eq!(scoped.get_ref("e5").unwrap().name(), "Go");
        assert!(scoped.get_ref("@9").is_none());
        assert_eq!(scoped.refs().keys().collect::<Vec<_>>(), vec!["@3", "e5"]);
    }

    #[test]
    fn observation_new_rejects_invalid_inputs() {
        let scope = ObservationScope::Viewport;
        let ok_nodes: &[(&str, &str, &str)] = &[("@1", "button", "OK")];
        for bad_page in ["", "  ", "p 1", " p1", "p1 "] {
            assert_eq!(
                Observation::new(bad_page, 1, 1, scope.clone(), ok_nodes),
                Err(EngineError::InvalidPrecondition)
            );
        }
        assert_eq!(
            Observation::new("p1", 0, 1, scope.clone(), ok_nodes),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            Observation::new("p1", 1, 0, scope.clone(), ok_nodes),
            Err(EngineError::InvalidPrecondition)
        );
        for bad_frame in ["", "   "] {
            assert_eq!(
                Observation::new(
                    "p1",
                    1,
                    1,
                    ObservationScope::FrameSubtree(bad_frame.into()),
                    ok_nodes
                ),
                Err(EngineError::InvalidPrecondition)
            );
        }
        for bad_ref in ["", "  ", "a b", "@ 1"] {
            assert_eq!(
                Observation::new("p1", 1, 1, scope.clone(), &[(bad_ref, "button", "OK")]),
                Err(EngineError::InvalidPrecondition)
            );
        }
        assert_eq!(
            Observation::new("p1", 1, 1, scope.clone(), &[("@1", " ", "OK")]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            Observation::new("p1", 1, 1, scope, &[("@1", "button", "")]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            Observation::new(
                "p1",
                1,
                1,
                ObservationScope::Viewport,
                &[("@1", "button", "OK"), ("@1", "link", "Dup")]
            ),
            Err(EngineError::Conflict)
        );
    }
}
