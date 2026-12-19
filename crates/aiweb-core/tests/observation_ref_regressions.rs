//! Integration red tests for P3-05 observation references and snapshot
//! freshness.
//!
//! Controlled in-process fixture only: no real DOM/layout snapshot, no browser
//! engine, no screenshots or iframe capture. Every test is deterministic (no
//! clock, threads, randomness, network, or filesystem).
use aiweb_core::observation_ref::{Observation, ObservationScope, ObservedNode, RefResolver};
use aiweb_core::EngineError;

fn obs(page: &str, generation: u64, version: u64, nodes: &[(&str, &str, &str)]) -> Observation {
    Observation::new(page, generation, version, ObservationScope::Viewport, nodes).unwrap()
}

/// Red test 1: a reference taken from an old snapshot version is rejected as
/// StaleSnapshot, even when the same ref id exists in the newest snapshot;
/// only references resolved with the newest version succeed.
#[test]
fn red_p3_05_stale_snapshot_ref_rejected() {
    let mut resolver = RefResolver::new();
    let v1 = obs("p1", 2, 1, &[("@1", "button", "Save")]);
    assert_eq!(resolver.record(&v1), Ok(1));

    let v2 = obs("p1", 2, 2, &[("@1", "button", "Save draft")]);
    assert_eq!(resolver.record(&v2), Ok(2));

    // Old version with a ref that still exists in the latest snapshot: stale.
    assert_eq!(
        resolver.resolve("p1", 2, 1, "@1"),
        Err(EngineError::StaleSnapshot)
    );
    // Old version with an unknown ref must still report staleness first.
    assert_eq!(
        resolver.resolve("p1", 2, 1, "@404"),
        Err(EngineError::StaleSnapshot)
    );
    // A future (not yet recorded) version is also not current: stale.
    assert_eq!(
        resolver.resolve("p1", 2, 3, "@1"),
        Err(EngineError::StaleSnapshot)
    );
    // Only the exact latest (generation, version) resolves, to the new node.
    assert_eq!(
        resolver.resolve("p1", 2, 2, "@1").unwrap(),
        &ObservedNode::new("button", "Save draft")
    );
    // A ref that existed only in v1 cannot be resolved under v2.
    let v3 = obs("p1", 2, 3, &[("@2", "button", "Publish")]);
    assert_eq!(resolver.record(&v3), Ok(3));
    assert_eq!(
        resolver.resolve("p1", 2, 3, "@1"),
        Err(EngineError::InvalidLocator)
    );
}

/// Red test 2: advancing the page generation invalidates every old reference
/// and leaves the page without a snapshot until a fresh version-1 observation
/// is recorded for the new generation.
#[test]
fn red_p3_05_page_generation_advance_invalidates_refs() {
    let mut resolver = RefResolver::new();
    resolver
        .record(&obs("p1", 1, 1, &[("@1", "textbox", "Search")]))
        .unwrap();
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@1").unwrap(),
        &ObservedNode::new("textbox", "Search")
    );

    assert_eq!(resolver.advance_page_generation("p1"), Ok((2, 0)));
    assert_eq!(resolver.current("p1"), Some((2, 0)));

    // Old generation and old version are stale.
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@1"),
        Err(EngineError::StaleSnapshot)
    );
    // New generation, but no snapshot recorded yet: stale.
    assert_eq!(
        resolver.resolve("p1", 2, 1, "@1"),
        Err(EngineError::StaleSnapshot)
    );
    // Zero version is an invalid argument, not a freshness error.
    assert_eq!(
        resolver.resolve("p1", 2, 0, "@1"),
        Err(EngineError::InvalidPrecondition)
    );

    // The new generation must restart at snapshot version 1.
    assert_eq!(
        resolver.record(&obs("p1", 2, 2, &[("@5", "link", "Home")])),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        resolver.record(&obs("p1", 1, 2, &[("@5", "link", "Home")])),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(
        resolver.record(&obs("p1", 2, 1, &[("@5", "link", "Home")])),
        Ok(1)
    );
    assert_eq!(
        resolver.resolve("p1", 2, 1, "@5").unwrap(),
        &ObservedNode::new("link", "Home")
    );
    // Old generation refs stay invalid even after the new snapshot exists.
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@1"),
        Err(EngineError::StaleSnapshot)
    );
}

/// Red test 3: a ref id that is absent from the latest snapshot (or blank)
/// resolves to InvalidLocator, never to a guessed node.
#[test]
fn red_p3_05_unknown_ref_is_invalid_locator() {
    let mut resolver = RefResolver::new();
    resolver
        .record(&obs("p1", 1, 1, &[("@3", "button", "OK")]))
        .unwrap();

    assert_eq!(
        resolver.resolve("p1", 1, 1, "@4"),
        Err(EngineError::InvalidLocator)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 1, "e5"),
        Err(EngineError::InvalidLocator)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 1, ""),
        Err(EngineError::InvalidLocator)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 1, "   "),
        Err(EngineError::InvalidLocator)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@3").unwrap(),
        &ObservedNode::new("button", "OK")
    );
}

/// Red test 4: record requires strictly monotonic snapshot versions within a
/// generation, version 1 for a new generation, and version 1 on first record.
#[test]
fn red_p3_05_record_requires_monotonic_versions() {
    let mut resolver = RefResolver::new();

    // First record of a page must be snapshot version 1.
    assert_eq!(
        resolver.record(&obs("p1", 1, 2, &[("@1", "button", "A")])),
        Err(EngineError::InvalidPrecondition)
    );
    assert!(!resolver.is_registered("p1"));
    assert_eq!(
        resolver.record(&obs("p1", 1, 1, &[("@1", "button", "A")])),
        Ok(1)
    );

    // Replay / rollback -> StaleSnapshot.
    assert_eq!(
        resolver.record(&obs("p1", 1, 1, &[("@1", "button", "A")])),
        Err(EngineError::StaleSnapshot)
    );
    // Version jump -> InvalidPrecondition.
    assert_eq!(
        resolver.record(&obs("p1", 1, 3, &[("@1", "button", "A")])),
        Err(EngineError::InvalidPrecondition)
    );
    // Failures did not change the recorded state.
    assert_eq!(resolver.current("p1"), Some((1, 1)));
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@1").unwrap(),
        &ObservedNode::new("button", "A")
    );

    // Exact next version succeeds; then a replay of version 2 is stale.
    assert_eq!(
        resolver.record(&obs("p1", 1, 2, &[("@1", "button", "B")])),
        Ok(2)
    );
    assert_eq!(
        resolver.record(&obs("p1", 1, 2, &[("@1", "button", "B")])),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(
        resolver.record(&obs("p1", 1, 4, &[("@1", "button", "D")])),
        Err(EngineError::InvalidPrecondition)
    );

    // Newer generation must start at version 1.
    assert_eq!(
        resolver.record(&obs("p1", 3, 3, &[("@7", "button", "C")])),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        resolver.record(&obs("p1", 3, 1, &[("@7", "button", "C")])),
        Ok(1)
    );
    assert_eq!(resolver.current("p1"), Some((3, 1)));

    // Older generation is always stale, regardless of version.
    assert_eq!(
        resolver.record(&obs("p1", 2, 1, &[("@1", "button", "Old")])),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(
        resolver.record(&obs("p1", 2, 9, &[("@1", "button", "Old")])),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(resolver.current("p1"), Some((3, 1)));
}

/// Red test 5: duplicate ref ids inside one observation are a Conflict, and
/// the failed construction produces no usable observation.
#[test]
fn red_p3_05_duplicate_ref_ids_conflict() {
    let dup = Observation::new(
        "p1",
        1,
        1,
        ObservationScope::Viewport,
        &[
            ("@1", "button", "Save"),
            ("@2", "button", "Cancel"),
            ("@1", "link", "Save"),
        ],
    );
    assert_eq!(dup, Err(EngineError::Conflict));

    let dup_e = Observation::new(
        "p1",
        1,
        1,
        ObservationScope::FullPage,
        &[("e5", "textbox", "q"), ("e5", "textbox", "q")],
    );
    assert_eq!(dup_e, Err(EngineError::Conflict));

    // A duplicate with an invalid field reports the field problem first.
    assert_eq!(
        Observation::new(
            "p1",
            1,
            1,
            ObservationScope::Viewport,
            &[("@1", "button", "Save"), ("@1", " ", "Save")]
        ),
        Err(EngineError::InvalidPrecondition)
    );

    // Distinct ref ids in the same observation are fine.
    let ok = Observation::new(
        "p1",
        1,
        1,
        ObservationScope::Viewport,
        &[("@1", "button", "Save"), ("e5", "textbox", "q")],
    )
    .unwrap();
    assert_eq!(ok.len(), 2);
}

/// Red test 6: the scope is recorded on the observation (Viewport, FullPage,
/// FrameSubtree) and invalid scope inputs are rejected at construction.
#[test]
fn red_p3_05_scope_recorded_and_invalid_scope_rejected() {
    let nodes: &[(&str, &str, &str)] = &[("@1", "button", "OK")];

    let viewport = Observation::new("p1", 1, 1, ObservationScope::Viewport, nodes).unwrap();
    assert_eq!(viewport.scope(), &ObservationScope::Viewport);

    let full = Observation::new("p1", 1, 2, ObservationScope::FullPage, nodes).unwrap();
    assert_eq!(full.scope(), &ObservationScope::FullPage);

    let frame = Observation::new(
        "p1",
        1,
        3,
        ObservationScope::FrameSubtree("checkout-frame".into()),
        nodes,
    )
    .unwrap();
    assert_eq!(
        frame.scope(),
        &ObservationScope::FrameSubtree("checkout-frame".into())
    );

    // Invalid frame labels are rejected.
    assert_eq!(
        Observation::new(
            "p1",
            1,
            4,
            ObservationScope::FrameSubtree(String::new()),
            nodes
        ),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        Observation::new(
            "p1",
            1,
            4,
            ObservationScope::FrameSubtree("   ".into()),
            nodes
        ),
        Err(EngineError::InvalidPrecondition)
    );

    // Scopes are recorded per snapshot without affecting resolution freshness.
    let mut resolver = RefResolver::new();
    for (version, observation) in [(1, viewport), (2, full), (3, frame)] {
        assert_eq!(resolver.record(&observation), Ok(version));
    }
    assert_eq!(
        resolver.resolve("p1", 1, 3, "@1").unwrap(),
        &ObservedNode::new("button", "OK")
    );
}

/// Red test 7: the resolve check order is fixed: (1) argument/registration
/// validity -> InvalidPrecondition, (2) freshness -> StaleSnapshot,
/// (3) ref lookup -> InvalidLocator, (4) success.
#[test]
fn red_p3_05_fixed_check_order() {
    let mut resolver = RefResolver::new();

    // Step 1: unregistered page wins over everything else.
    assert_eq!(
        resolver.resolve("ghost", 0, 0, ""),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        resolver.resolve("ghost", 1, 1, "@1"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        resolver.resolve("   ", 1, 1, "@1"),
        Err(EngineError::InvalidPrecondition)
    );

    resolver
        .record(&obs("p1", 1, 1, &[("@1", "button", "OK")]))
        .unwrap();

    // Step 1 on a registered page: blank page, zero generation, zero version.
    assert_eq!(
        resolver.resolve("", 1, 1, "@1"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        resolver.resolve("p1", 0, 1, "@1"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 0, "@1"),
        Err(EngineError::InvalidPrecondition)
    );
    // A whitespace-padded page name is not registered, so step 1 rejects it.
    assert_eq!(
        resolver.resolve(" p1 ", 1, 1, "@1"),
        Err(EngineError::InvalidPrecondition)
    );

    // Step 2 precedes step 3: blank or unknown refs on stale input -> stale.
    assert_eq!(
        resolver.resolve("p1", 1, 2, ""),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 2, "@404"),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(
        resolver.resolve("p1", 2, 1, "@404"),
        Err(EngineError::StaleSnapshot)
    );

    // Step 3: fresh input reaches the ref lookup.
    assert_eq!(
        resolver.resolve("p1", 1, 1, "   "),
        Err(EngineError::InvalidLocator)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@404"),
        Err(EngineError::InvalidLocator)
    );

    // Same order holds after a generation advance (no snapshot held).
    resolver.advance_page_generation("p1").unwrap();
    assert_eq!(
        resolver.resolve("p1", 2, 1, "@404"),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(
        resolver.resolve("p1", 2, 1, ""),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@1"),
        Err(EngineError::StaleSnapshot)
    );
    // Step 1 still comes first even with no snapshot held.
    assert_eq!(
        resolver.resolve("p1", 0, 1, "@1"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        resolver.resolve("p1", 2, 0, "@1"),
        Err(EngineError::InvalidPrecondition)
    );
}

/// Red test 8: malformed inputs are rejected with InvalidPrecondition and
/// failed operations leave the resolver state untouched.
#[test]
fn red_p3_05_invalid_inputs_rejected() {
    let nodes: &[(&str, &str, &str)] = &[("@1", "button", "OK")];
    let scope = ObservationScope::Viewport;

    // Invalid page names.
    for bad in ["", "   ", "page 1", " page1", "page1\t"] {
        assert_eq!(
            Observation::new(bad, 1, 1, scope.clone(), nodes),
            Err(EngineError::InvalidPrecondition)
        );
    }
    // Zero generation / zero snapshot version.
    assert_eq!(
        Observation::new("p1", 0, 1, scope.clone(), nodes),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        Observation::new("p1", 1, 0, scope.clone(), nodes),
        Err(EngineError::InvalidPrecondition)
    );
    // Invalid ref ids, roles and names.
    for bad_ref in ["", "  ", "a b", "@ 1"] {
        assert_eq!(
            Observation::new("p1", 1, 1, scope.clone(), &[(bad_ref, "button", "OK")]),
            Err(EngineError::InvalidPrecondition)
        );
    }
    assert_eq!(
        Observation::new("p1", 1, 1, scope.clone(), &[("@1", "  ", "OK")]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        Observation::new("p1", 1, 1, scope.clone(), &[("@1", "button", "  ")]),
        Err(EngineError::InvalidPrecondition)
    );

    let mut resolver = RefResolver::new();
    // Advance on unknown or blank pages is rejected and registers nothing.
    assert_eq!(
        resolver.advance_page_generation("ghost"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        resolver.advance_page_generation("  "),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(resolver.page_count(), 0);
    assert_eq!(resolver.current("ghost"), None);

    // A failed record leaves the resolver state unchanged.
    resolver.record(&obs("p1", 1, 1, nodes)).unwrap();
    assert_eq!(
        resolver.record(&obs("p1", 1, 5, &[("@9", "link", "X")])),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(resolver.current("p1"), Some((1, 1)));
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@1").unwrap(),
        &ObservedNode::new("button", "OK")
    );
    // Generation overflow fails closed without mutating the resolver.
    let max = Observation::new(
        "p9",
        u64::MAX,
        1,
        ObservationScope::Viewport,
        &[("@1", "button", "OK")],
    )
    .unwrap();
    resolver.record(&max).unwrap();
    assert_eq!(
        resolver.advance_page_generation("p9"),
        Err(EngineError::ResourceExhausted)
    );
    assert_eq!(resolver.current("p9"), Some((u64::MAX, 1)));
    assert_eq!(
        resolver.resolve("p9", u64::MAX, 1, "@1").unwrap(),
        &ObservedNode::new("button", "OK")
    );
}

/// Red test 9: an empty node list is a valid empty snapshot; it invalidates
/// the previous snapshot and makes every lookup InvalidLocator.
#[test]
fn red_p3_05_empty_snapshot_is_valid() {
    let mut resolver = RefResolver::new();
    let empty = Observation::new("p1", 1, 1, ObservationScope::FullPage, &[]).unwrap();
    assert!(empty.is_empty());
    assert_eq!(empty.len(), 0);
    assert_eq!(resolver.record(&empty), Ok(1));
    assert_eq!(
        resolver.resolve("p1", 1, 1, "@1"),
        Err(EngineError::InvalidLocator)
    );

    resolver
        .record(&obs("p1", 1, 2, &[("@1", "button", "OK")]))
        .unwrap();
    let empty_again = Observation::new("p1", 1, 3, ObservationScope::FullPage, &[]).unwrap();
    assert_eq!(resolver.record(&empty_again), Ok(3));
    assert_eq!(
        resolver.resolve("p1", 1, 2, "@1"),
        Err(EngineError::StaleSnapshot)
    );
    assert_eq!(
        resolver.resolve("p1", 1, 3, "@1"),
        Err(EngineError::InvalidLocator)
    );
}

/// Red test 10: pages are independent namespaces; recording or advancing one
/// page never affects another, and per-page query helpers report accurately.
#[test]
fn red_p3_05_pages_are_isolated() {
    let mut resolver = RefResolver::new();
    assert_eq!(resolver.page_count(), 0);
    assert!(!resolver.is_registered("p1"));
    assert_eq!(resolver.current("p1"), None);

    resolver
        .record(&obs("p1", 1, 1, &[("@1", "button", "One")]))
        .unwrap();
    resolver
        .record(&obs("p2", 4, 1, &[("@1", "button", "Two")]))
        .unwrap();
    assert_eq!(resolver.page_count(), 2);
    assert!(resolver.is_registered("p1"));
    assert_eq!(resolver.current("p1"), Some((1, 1)));
    assert_eq!(resolver.current("p2"), Some((4, 1)));

    resolver.advance_page_generation("p1").unwrap();
    assert_eq!(resolver.current("p1"), Some((2, 0)));
    assert_eq!(resolver.current("p2"), Some((4, 1)));
    assert_eq!(
        resolver.resolve("p2", 4, 1, "@1").unwrap(),
        &ObservedNode::new("button", "Two")
    );

    // A ref id from p1 cannot be resolved on p2 even with the same key.
    resolver
        .record(&obs("p2", 4, 2, &[("@2", "link", "TwoB")]))
        .unwrap();
    assert_eq!(
        resolver.resolve("p2", 4, 2, "@1"),
        Err(EngineError::InvalidLocator)
    );
    assert_eq!(
        resolver.resolve("p2", 4, 2, "@2").unwrap(),
        &ObservedNode::new("link", "TwoB")
    );
}
