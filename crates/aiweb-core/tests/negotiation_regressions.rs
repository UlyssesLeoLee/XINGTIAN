//! Integration red tests for P2-05 protocol version + feature negotiation fixture.
//!
//! Controlled in-process fixture only: no network, no threads, no randomness,
//! no filesystem. It is not a network protocol implementation, not a
//! browser/compatibility/security acceptance artifact. These tests pin the
//! explicit-negotiation semantics: highest common version, no silent downgrade,
//! unknown capabilities explicitly rejected.
use aiweb_core::negotiation::{
    negotiate, negotiate_features, FeatureAgreement, FeatureCatalog, Negotiated, ServerPolicy,
    Version,
};
use aiweb_core::EngineError;

fn v(major: u16, minor: u16) -> Version {
    Version { major, minor }
}

fn s(items: &[&str]) -> Vec<String> {
    items.iter().map(|x| x.to_string()).collect()
}

/// Red test 1: highest mutually supported version wins regardless of the order
/// (or duplication) in which the client offers them.
#[test]
fn red_p2_05_highest_common_version_selected_regardless_of_order() {
    let policy =
        ServerPolicy::new(vec![v(1, 0), v(1, 1), v(1, 2), v(2, 0)], v(1, 0), vec![]).unwrap();
    // The server supports 1.0, 1.1, 1.2 and 2.0; 3.0 is not supported.
    let ascending = [v(1, 0), v(1, 1), v(3, 0)];
    let descending = [v(3, 0), v(1, 1), v(1, 0)];

    let a = negotiate(&policy, &[v(1, 0), v(1, 1)]).unwrap();
    let b = negotiate(&policy, &[v(1, 1), v(1, 0)]).unwrap();
    assert_eq!(a, b);
    assert_eq!(a.version, v(1, 1));

    let c = negotiate(&policy, &[v(1, 2), v(1, 0)]).unwrap();
    assert_eq!(c.version, v(1, 2));

    // 3.0 is offered by the client but unsupported by the server; the highest
    // common version is still 1.1 and no higher unoffered version is invented.
    let d = negotiate(&policy, &descending).unwrap();
    assert_eq!(d.version, v(1, 1));
    assert!(d.client_offered_higher);
    let e = negotiate(&policy, &[v(3, 0), v(1, 1), v(1, 0), v(3, 0)]).unwrap();
    assert_eq!(d, e);
    // Unsupported higher offer first, common version last: same answer.
    assert_eq!(negotiate(&policy, &ascending).unwrap(), d);
    // Shuffled order with duplicates gives the same answer.
    let shuffled_common = [v(1, 1), v(1, 0), v(1, 1)];
    assert_eq!(
        negotiate(&policy, &shuffled_common).unwrap().version,
        v(1, 1)
    );
}

/// Red test 2: no common version is an explicit failure — never silently pick a
/// version the client did not offer, and never downgrade below what was offered.
#[test]
fn red_p2_05_no_common_version_unsupported_no_downgrade() {
    let policy = ServerPolicy::new(vec![v(1, 0), v(1, 1), v(2, 0)], v(1, 0), vec![]).unwrap();

    // Client wants 3.x only. Server supports 1.x/2.x but must not pick 2.0.
    assert_eq!(
        negotiate(&policy, &[v(3, 0), v(3, 1)]),
        Err(EngineError::UnsupportedFeature)
    );
    // Client only knows an older line the server does not support.
    assert_eq!(
        negotiate(&policy, &[v(0, 9)]),
        Err(EngineError::UnsupportedFeature)
    );
    // Server supports a version the client never offered (2.0): it must NOT be
    // silently selected when the intersection is empty.
    assert_eq!(
        negotiate(&policy, &[v(1, 2)]),
        Err(EngineError::UnsupportedFeature)
    );

    // An explicit common version is returned as-is; adding unoffered server
    // versions never leaks into the result.
    let ok = negotiate(&policy, &[v(1, 1), v(3, 0)]).unwrap();
    assert_eq!(ok.version, v(1, 1));
    assert!(ok.client_offered_higher);
    assert!(!ok.deprecated);
}

/// Red test 3: the server minimum floor is enforced even if the client only
/// offers a supported-but-too-old version.
#[test]
fn red_p2_05_minimum_floor_enforced() {
    let policy = ServerPolicy::new(vec![v(1, 0), v(1, 1), v(1, 2)], v(1, 1), vec![]).unwrap();

    // 1.0 is in `supported` but below `minimum`, so it can never be selected.
    assert_eq!(
        negotiate(&policy, &[v(1, 0)]),
        Err(EngineError::UnsupportedFeature)
    );
    assert_eq!(
        negotiate(&policy, &[v(1, 0), v(0, 9)]),
        Err(EngineError::UnsupportedFeature)
    );

    // Exactly at the floor is allowed.
    let at_floor = negotiate(&policy, &[v(1, 0), v(1, 1)]).unwrap();
    assert_eq!(at_floor.version, v(1, 1));

    // Above the floor still picks the highest common.
    let above = negotiate(&policy, &[v(1, 0), v(1, 2), v(1, 1)]).unwrap();
    assert_eq!(above.version, v(1, 2));
    assert!(!above.client_offered_higher);

    // Policy construction rejects a floor above every supported version.
    assert_eq!(
        ServerPolicy::new(vec![v(1, 0), v(1, 1)], v(1, 2), vec![]),
        Err(EngineError::InvalidPrecondition)
    );
}

/// Red test 4: deprecation is flagged only when the deprecated version is the
/// selected one, and it does not by itself cause rejection.
#[test]
fn red_p2_05_deprecated_flagged_only_when_selected() {
    let policy = ServerPolicy::new(
        vec![v(1, 0), v(1, 1), v(1, 2)],
        v(1, 0),
        vec![v(1, 0), v(1, 1)],
    )
    .unwrap();

    // Selecting the deprecated 1.1: allowed, flagged.
    let hit = negotiate(&policy, &[v(1, 0), v(1, 1)]).unwrap();
    assert_eq!(
        hit,
        Negotiated {
            version: v(1, 1),
            deprecated: true,
            client_offered_higher: false,
        }
    );
    // Lowest supported deprecated version alone: still allowed and flagged.
    let low = negotiate(&policy, &[v(1, 0)]).unwrap();
    assert_eq!(
        low,
        Negotiated {
            version: v(1, 0),
            deprecated: true,
            client_offered_higher: false,
        }
    );
    // Selecting the non-deprecated 1.2: not flagged, even though the client
    // also offered deprecated versions.
    let fresh = negotiate(&policy, &[v(1, 0), v(1, 1), v(1, 2)]).unwrap();
    assert_eq!(
        fresh,
        Negotiated {
            version: v(1, 2),
            deprecated: false,
            client_offered_higher: false,
        }
    );
    // Deprecation of an unoffered version never leaks onto another selection.
    let only_old = negotiate(&policy, &[v(1, 2)]).unwrap();
    assert!(!only_old.deprecated);
    // A policy whose deprecated set is empty never flags anything.
    let clean = ServerPolicy::new(vec![v(1, 0)], v(1, 0), vec![]).unwrap();
    assert!(!negotiate(&clean, &[v(1, 0)]).unwrap().deprecated);
}

/// Red test 5: unknown features (and features above the agreed version) never
/// enter `enabled`; they are explicitly listed in the non-strict agreement.
#[test]
fn red_p2_05_unknown_feature_never_enabled() {
    let mut catalog = FeatureCatalog::new();
    catalog.insert("dom.query", v(1, 0)).unwrap();
    catalog.insert("streaming.sse", v(1, 2)).unwrap();
    catalog.insert("capture.video", v(2, 0)).unwrap();

    let requested = s(&[
        "dom.query",
        "unknown.telepathy",
        "streaming.sse",
        "capture.video",
        "streaming.sse",
        "DOM.QUERY", // unknown: names are matched exactly
    ]);
    let agreement = negotiate_features(v(1, 2), &requested, &catalog, false).unwrap();
    assert_eq!(
        agreement,
        FeatureAgreement {
            enabled: s(&["dom.query", "streaming.sse"]),
            unsupported: s(&["DOM.QUERY", "unknown.telepathy"]),
            disabled_below_version: s(&["capture.video"]),
        }
    );
    // Invariant: no unknown or below-version feature appears in `enabled`.
    for name in &agreement.unsupported {
        assert!(!agreement.enabled.contains(name));
    }
    for name in &agreement.disabled_below_version {
        assert!(!agreement.enabled.contains(name));
    }
    // Determinism: request order does not change the agreement.
    let reversed: Vec<String> = requested.iter().rev().cloned().collect();
    assert_eq!(
        negotiate_features(v(1, 2), &reversed, &catalog, false).unwrap(),
        agreement
    );
    // At a version high enough, the previously disabled feature enables.
    let later = negotiate_features(v(2, 0), &requested, &catalog, false).unwrap();
    assert!(later.enabled.contains(&"capture.video".to_string()));
    assert!(later.disabled_below_version.is_empty());
}

/// Red test 6: strict feature negotiation fails closed with UnsupportedFeature
/// whenever any requested feature is unknown or below the agreed version;
/// it never returns a partial agreement on error.
#[test]
fn red_p2_05_strict_features_fail_closed() {
    let mut catalog = FeatureCatalog::new();
    catalog.insert("dom.query", v(1, 0)).unwrap();
    catalog.insert("streaming.sse", v(1, 2)).unwrap();

    // All satisfied -> Ok in strict mode.
    let ok =
        negotiate_features(v(1, 2), &s(&["dom.query", "streaming.sse"]), &catalog, true).unwrap();
    assert_eq!(ok.enabled, s(&["dom.query", "streaming.sse"]));
    assert!(ok.unsupported.is_empty() && ok.disabled_below_version.is_empty());

    // One unknown feature -> hard failure in strict mode.
    assert_eq!(
        negotiate_features(v(1, 2), &s(&["dom.query", "unknown.x"]), &catalog, true),
        Err(EngineError::UnsupportedFeature)
    );
    // One version-insufficient feature -> hard failure in strict mode.
    assert_eq!(
        negotiate_features(v(1, 1), &s(&["dom.query", "streaming.sse"]), &catalog, true),
        Err(EngineError::UnsupportedFeature)
    );
    // Empty catalog with any non-empty request fails strictly.
    let empty = FeatureCatalog::new();
    assert_eq!(
        negotiate_features(v(9, 9), &s(&["anything"]), &empty, true),
        Err(EngineError::UnsupportedFeature)
    );
    // Non-strict reports the same gaps instead of erroring.
    let lenient = negotiate_features(
        v(1, 1),
        &s(&["dom.query", "streaming.sse"]),
        &catalog,
        false,
    )
    .unwrap();
    assert_eq!(lenient.enabled, s(&["dom.query"]));
    assert_eq!(lenient.disabled_below_version, s(&["streaming.sse"]));
    assert!(lenient.unsupported.is_empty());
}

/// Red test 7: malformed versions, malformed feature names, empty offers and
/// inconsistent policies are rejected with InvalidPrecondition.
#[test]
fn red_p2_05_malformed_versions_and_policy_rejected() {
    assert_eq!(Version::parse("1.2"), Ok(v(1, 2)));
    assert_eq!(Version::parse("0.10"), Ok(v(0, 10)));
    assert_eq!(v(2, 3).to_string(), "2.3");

    for bad in [
        "", "1", "1.", ".1", "1.2.3", "v1.2", " 1.2", "1.2 ", "1.+2", "-1.0", "65536.1", "1.65536",
        "1,2",
    ] {
        assert_eq!(
            Version::parse(bad),
            Err(EngineError::InvalidPrecondition),
            "expected InvalidPrecondition for {bad:?}"
        );
    }

    let policy = ServerPolicy::new(vec![v(1, 0), v(1, 1)], v(1, 0), vec![]).unwrap();
    assert_eq!(
        negotiate(&policy, &[]),
        Err(EngineError::InvalidPrecondition)
    );

    // Inconsistent policy configurations fail closed.
    assert_eq!(
        ServerPolicy::new(vec![], v(1, 0), vec![]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        ServerPolicy::new(vec![v(1, 0), v(1, 1)], v(1, 0), vec![v(2, 0)]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        ServerPolicy::new(vec![v(1, 0), v(1, 1)], v(1, 2), vec![]),
        Err(EngineError::InvalidPrecondition)
    );

    // Feature catalog rejects blank names; negotiation rejects blank requests.
    let mut catalog = FeatureCatalog::new();
    assert_eq!(
        catalog.insert("  ", v(1, 0)),
        Err(EngineError::InvalidPrecondition)
    );
    catalog.insert("dom.query", v(1, 0)).unwrap();
    assert_eq!(
        negotiate_features(v(1, 0), &s(&["dom.query", ""]), &catalog, false),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        negotiate_features(v(1, 0), &s(&["\t"]), &catalog, true),
        Err(EngineError::InvalidPrecondition)
    );
}

/// Red test 8: duplicate offers and duplicate policy entries are normalised,
/// and `client_offered_higher` is set only when the client offered a version
/// above the selected one (explicit fallback, never silent downgrade).
#[test]
fn red_p2_05_duplicate_offers_deduped_and_client_higher_flagged() {
    let policy = ServerPolicy::new(
        vec![v(1, 0), v(1, 0), v(1, 1), v(1, 1), v(2, 0)],
        v(1, 0),
        vec![v(1, 0), v(1, 0)],
    )
    .unwrap();
    assert_eq!(policy.supported, vec![v(1, 0), v(1, 1), v(2, 0)]);
    assert_eq!(policy.deprecated, vec![v(1, 0)]);

    // Duplicated offers of the highest common version: no higher offered.
    let same = negotiate(&policy, &[v(1, 1), v(1, 1), v(1, 0), v(1, 0)]).unwrap();
    assert_eq!(
        same,
        Negotiated {
            version: v(1, 1),
            deprecated: false,
            client_offered_higher: false,
        }
    );

    // Client offers 2.0 (supported) and 3.0 (unsupported): highest common is
    // 2.0, and 3.0 is above it, so the flag records the gap explicitly.
    let capped = negotiate(&policy, &[v(1, 0), v(2, 0), v(2, 0), v(3, 0)]).unwrap();
    assert_eq!(
        capped,
        Negotiated {
            version: v(2, 0),
            deprecated: false,
            client_offered_higher: true,
        }
    );

    // Client offers 1.1 and 1.0 only, with 1.1 deprecated? no: 1.0 is the
    // deprecated one, and it is not selected, so no flag is raised.
    let no_flag = negotiate(&policy, &[v(1, 0), v(1, 1), v(1, 1)]).unwrap();
    assert_eq!(no_flag.version, v(1, 1));
    assert!(!no_flag.deprecated);
    assert!(!no_flag.client_offered_higher);

    // Client offers 1.0 and an unsupported 1.5: 1.5 > selected 1.0 so the flag
    // is raised, and the deprecated marker on 1.0 is also reported.
    let both = negotiate(&policy, &[v(1, 0), v(1, 5)]).unwrap();
    assert_eq!(
        both,
        Negotiated {
            version: v(1, 0),
            deprecated: true,
            client_offered_higher: true,
        }
    );

    // Full pipeline: negotiated version feeds feature negotiation.
    let agreed = negotiate(&policy, &[v(1, 1), v(3, 0)]).unwrap();
    let mut catalog = FeatureCatalog::new();
    catalog.insert("dom.query", v(1, 0)).unwrap();
    catalog.insert("streaming.sse", v(1, 2)).unwrap();
    let features = negotiate_features(
        agreed.version,
        &s(&["dom.query", "streaming.sse"]),
        &catalog,
        false,
    )
    .unwrap();
    assert_eq!(features.enabled, s(&["dom.query"]));
    assert_eq!(features.disabled_below_version, s(&["streaming.sse"]));
}

/// Extra red test 9: version negotiation is pure and repeatable, and the
/// selected version respects the major-then-minor ordering across major lines.
#[test]
fn red_p2_05_major_minor_ordering_across_major_lines() {
    let policy =
        ServerPolicy::new(vec![v(1, 9), v(2, 0), v(2, 1), v(10, 0)], v(1, 0), vec![]).unwrap();
    // 2.0 > 1.9 (major dominates), 2.1 > 2.0, 10.0 > 2.1 (numeric not lexical).
    let a = negotiate(&policy, &[v(1, 9), v(2, 0)]).unwrap();
    assert_eq!(a.version, v(2, 0));
    let b = negotiate(&policy, &[v(2, 0), v(2, 1), v(1, 9)]).unwrap();
    assert_eq!(b.version, v(2, 1));
    let c = negotiate(&policy, &[v(2, 1), v(10, 0), v(1, 9)]).unwrap();
    assert_eq!(c.version, v(10, 0));
    assert!(!c.client_offered_higher);
    // Repeating the same call yields identical results.
    assert_eq!(
        negotiate(&policy, &[v(2, 1), v(10, 0), v(1, 9)]).unwrap(),
        c
    );
}

/// Extra red test 10: feature names are matched exactly and duplicates are
/// de-duplicated in all three agreement buckets.
#[test]
fn red_p2_05_feature_duplicates_deduped() {
    let mut catalog = FeatureCatalog::new();
    catalog.insert("a", v(1, 0)).unwrap();
    catalog.insert("b", v(2, 0)).unwrap();
    let requested = s(&["b", "a", "a", "c", "c", "b"]);
    let agreement = negotiate_features(v(1, 0), &requested, &catalog, false).unwrap();
    assert_eq!(agreement.enabled, s(&["a"]));
    assert_eq!(agreement.unsupported, s(&["c"]));
    assert_eq!(agreement.disabled_below_version, s(&["b"]));
    assert!(!agreement.all_satisfied());
    // With strict mode the same request fails closed.
    assert_eq!(
        negotiate_features(v(1, 0), &requested, &catalog, true),
        Err(EngineError::UnsupportedFeature)
    );
}
