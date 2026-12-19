//! Protocol version + feature-capability negotiation fixture (controlled, in-process).
//!
//! This module is an in-process fixture only. It is NOT a network protocol
//! implementation, ships NO real HTTP/SSE/WS server or transport, and is NOT a
//! browser, compatibility, or security acceptance artifact. It models only the
//! decision semantics of explicit negotiation:
//!
//! * explicit negotiation: the client offers versions, the server picks the
//!   highest mutually supported version at or above its `minimum` floor;
//! * no silent downgrade: if the client offers nothing the server supports,
//!   negotiation fails with `UnsupportedFeature` — it never picks a version the
//!   client did not offer. A lower version is only returned when the client
//!   explicitly offered it, and `client_offered_higher` reports the gap;
//! * unknown / insufficient features are explicitly rejected or listed:
//!   they never enter `enabled`, and `strict` mode fails closed.

use std::collections::BTreeMap;
use std::fmt;

use crate::{EngineError, EngineResult};

/// A protocol version `major.minor`, ordered major-first then minor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

fn parse_segment(segment: &str) -> EngineResult<u16> {
    if segment.is_empty() || !segment.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EngineError::InvalidPrecondition);
    }
    segment
        .parse::<u16>()
        .map_err(|_| EngineError::InvalidPrecondition)
}

impl Version {
    /// Parse a strict `<digits>.<digits>` version string.
    ///
    /// Rejects: empty segments, non-ASCII-digit characters, whitespace, a `v`
    /// prefix, extra segments, signs, and values overflowing `u16`.
    pub fn parse(s: &str) -> EngineResult<Version> {
        let mut segments = s.split('.');
        let major = segments.next().ok_or(EngineError::InvalidPrecondition)?;
        let minor = segments.next().ok_or(EngineError::InvalidPrecondition)?;
        if segments.next().is_some() {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Version {
            major: parse_segment(major)?,
            minor: parse_segment(minor)?,
        })
    }
}

/// Server-side policy: supported versions, minimum acceptable floor, and
/// versions marked deprecated (still honoured, only flagged for upper layers).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerPolicy {
    pub supported: Vec<Version>,
    pub minimum: Version,
    pub deprecated: Vec<Version>,
}

impl ServerPolicy {
    /// Build a policy, failing closed on inconsistent configuration.
    ///
    /// Rejects: empty `supported`; any `deprecated` version not in `supported`;
    /// a `minimum` above every supported version. `supported` and `deprecated`
    /// are de-duplicated and sorted for deterministic comparison.
    pub fn new(
        supported: Vec<Version>,
        minimum: Version,
        deprecated: Vec<Version>,
    ) -> EngineResult<Self> {
        if supported.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let mut supported = supported;
        supported.sort();
        supported.dedup();
        if !supported.iter().any(|v| *v >= minimum) {
            return Err(EngineError::InvalidPrecondition);
        }
        let mut deprecated = deprecated;
        deprecated.sort();
        deprecated.dedup();
        if deprecated.iter().any(|v| !supported.contains(v)) {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(ServerPolicy {
            supported,
            minimum,
            deprecated,
        })
    }
}

/// Result of a successful version negotiation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Negotiated {
    pub version: Version,
    /// True only when the selected version is marked deprecated by the policy.
    pub deprecated: bool,
    /// True when the client offered a version above the selected one. This is
    /// an explicitly agreed fallback to a lower offered version, not a silent
    /// downgrade: the selected version was itself offered by the client.
    pub client_offered_higher: bool,
}

/// Negotiate the highest mutually supported version.
///
/// * empty `client_offers` → `InvalidPrecondition`;
/// * candidates = offers ∩ `policy.supported` with version `>= policy.minimum`;
/// * no candidate → `UnsupportedFeature` (never invents a version the client
///   did not offer);
/// * duplicates and offer ordering do not affect the result.
pub fn negotiate(policy: &ServerPolicy, client_offers: &[Version]) -> EngineResult<Negotiated> {
    if client_offers.is_empty() {
        return Err(EngineError::InvalidPrecondition);
    }
    let selected = client_offers
        .iter()
        .copied()
        .filter(|v| policy.supported.contains(v) && *v >= policy.minimum)
        .max()
        .ok_or(EngineError::UnsupportedFeature)?;
    let deprecated = policy.deprecated.contains(&selected);
    let client_offered_higher = client_offers.iter().any(|v| *v > selected);
    Ok(Negotiated {
        version: selected,
        deprecated,
        client_offered_higher,
    })
}

/// Feature name → minimum protocol version required for that feature.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureCatalog {
    min_versions: BTreeMap<String, Version>,
}

impl FeatureCatalog {
    pub fn new() -> Self {
        FeatureCatalog {
            min_versions: BTreeMap::new(),
        }
    }

    /// Register a feature's minimum required version. Empty or whitespace-only
    /// names are rejected with `InvalidPrecondition`.
    pub fn insert(&mut self, feature: &str, min_version: Version) -> EngineResult<()> {
        if feature.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        self.min_versions.insert(feature.to_string(), min_version);
        Ok(())
    }

    pub fn get(&self, feature: &str) -> Option<Version> {
        self.min_versions.get(feature).copied()
    }

    pub fn contains(&self, feature: &str) -> bool {
        self.min_versions.contains_key(feature)
    }

    pub fn len(&self) -> usize {
        self.min_versions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.min_versions.is_empty()
    }
}

/// Explicit feature negotiation outcome. All three lists are sorted and
/// de-duplicated; `enabled` only ever contains known, version-satisfied
/// features.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureAgreement {
    pub enabled: Vec<String>,
    pub unsupported: Vec<String>,
    pub disabled_below_version: Vec<String>,
}

impl FeatureAgreement {
    /// True when every requested feature was enabled (no explicit gaps).
    pub fn all_satisfied(&self) -> bool {
        self.unsupported.is_empty() && self.disabled_below_version.is_empty()
    }
}

/// Negotiate requested features against the catalog at the agreed `version`.
///
/// * empty / whitespace-only requested names → `InvalidPrecondition`;
/// * unknown feature → `unsupported` (never silently enabled);
/// * known feature with `version < minimum` → `disabled_below_version`;
/// * `strict == true` and any unsupported / below-version entry →
///   `UnsupportedFeature` (fails closed, error takes precedence);
/// * `strict == false` returns the explicit agreement listing every gap;
/// * empty `requested` → `Ok` with three empty lists.
pub fn negotiate_features(
    version: Version,
    requested: &[String],
    catalog: &FeatureCatalog,
    strict: bool,
) -> EngineResult<FeatureAgreement> {
    if requested.iter().any(|name| name.trim().is_empty()) {
        return Err(EngineError::InvalidPrecondition);
    }
    let mut agreement = FeatureAgreement::default();
    for name in requested {
        match catalog.get(name) {
            None => agreement.unsupported.push(name.clone()),
            Some(min) if version < min => agreement.disabled_below_version.push(name.clone()),
            Some(_) => agreement.enabled.push(name.clone()),
        }
    }
    agreement.enabled.sort();
    agreement.enabled.dedup();
    agreement.unsupported.sort();
    agreement.unsupported.dedup();
    agreement.disabled_below_version.sort();
    agreement.disabled_below_version.dedup();
    if strict && !agreement.all_satisfied() {
        return Err(EngineError::UnsupportedFeature);
    }
    Ok(agreement)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(major: u16, minor: u16) -> Version {
        Version { major, minor }
    }

    #[test]
    fn version_parse_and_display_roundtrip() {
        assert_eq!(Version::parse("1.2"), Ok(v(1, 2)));
        assert_eq!(Version::parse("0.0"), Ok(v(0, 0)));
        assert_eq!(Version::parse("65535.65535"), Ok(v(65535, 65535)));
        assert_eq!(v(3, 4).to_string(), "3.4");
        assert_eq!(v(1, 20).to_string(), "1.20");
        let parsed = Version::parse("12.7").unwrap();
        assert_eq!(parsed.to_string(), "12.7");
    }

    #[test]
    fn version_parse_rejects_malformed_inputs() {
        for bad in [
            "", "1", "1.", ".2", "1.2.3", "v1.2", " 1.2", "1.2 ", "1. 2", "+1.2", "-1.2", "1.2a",
            "a.b", "1..2", "65536.0", "0.65536", "١.٢",
        ] {
            assert_eq!(
                Version::parse(bad),
                Err(EngineError::InvalidPrecondition),
                "expected rejection for {bad:?}"
            );
        }
    }

    #[test]
    fn version_ordering_is_major_then_minor() {
        assert!(v(1, 9) < v(2, 0));
        assert!(v(1, 2) < v(1, 10));
        assert_eq!(v(1, 2).cmp(&v(1, 2)), std::cmp::Ordering::Equal);
    }

    #[test]
    fn feature_catalog_rejects_blank_names_and_lookup_works() {
        let mut catalog = FeatureCatalog::new();
        assert!(catalog.is_empty());
        assert_eq!(
            catalog.insert("", v(1, 0)),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            catalog.insert("   \t", v(1, 0)),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(catalog.is_empty());
        catalog.insert("streaming", v(1, 2)).unwrap();
        assert_eq!(catalog.get("streaming"), Some(v(1, 2)));
        assert_eq!(catalog.get("missing"), None);
        assert!(catalog.contains("streaming"));
        assert!(!catalog.contains("missing"));
        assert_eq!(catalog.len(), 1);
    }

    #[test]
    fn empty_feature_request_yields_empty_agreement_even_in_strict_mode() {
        let catalog = FeatureCatalog::new();
        for strict in [false, true] {
            let agreement = negotiate_features(v(1, 0), &[], &catalog, strict).unwrap();
            assert_eq!(agreement, FeatureAgreement::default());
            assert!(agreement.all_satisfied());
        }
    }

    #[test]
    fn policy_rejects_inconsistent_configuration() {
        assert_eq!(
            ServerPolicy::new(vec![], v(1, 0), vec![]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            ServerPolicy::new(vec![v(1, 0), v(1, 1)], v(2, 0), vec![]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            ServerPolicy::new(vec![v(1, 0), v(1, 1)], v(1, 0), vec![v(2, 0)]),
            Err(EngineError::InvalidPrecondition)
        );
        let policy = ServerPolicy::new(
            vec![v(1, 2), v(1, 0), v(1, 2)],
            v(1, 0),
            vec![v(1, 2), v(1, 2)],
        )
        .unwrap();
        assert_eq!(policy.supported, vec![v(1, 0), v(1, 2)]);
        assert_eq!(policy.deprecated, vec![v(1, 2)]);
    }

    #[test]
    fn negotiate_rejects_empty_offers_and_unknown_only_offers() {
        let policy = ServerPolicy::new(vec![v(1, 0), v(1, 1)], v(1, 0), vec![]).unwrap();
        assert_eq!(
            negotiate(&policy, &[]),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            negotiate(&policy, &[v(1, 2), v(0, 9)]),
            Err(EngineError::UnsupportedFeature)
        );
    }

    #[test]
    fn feature_agreement_helpers_and_strict_validation_order() {
        let mut catalog = FeatureCatalog::new();
        catalog.insert("a", v(1, 0)).unwrap();
        catalog.insert("b", v(1, 5)).unwrap();
        let req = vec!["a".to_string(), "b".to_string(), "z".to_string()];
        let agreement = negotiate_features(v(1, 2), &req, &catalog, false).unwrap();
        assert_eq!(agreement.enabled, vec!["a".to_string()]);
        assert_eq!(agreement.unsupported, vec!["z".to_string()]);
        assert_eq!(agreement.disabled_below_version, vec!["b".to_string()]);
        assert!(!agreement.all_satisfied());
        // Malformed input fails before classification even in non-strict mode.
        let bad = vec!["a".to_string(), " ".to_string()];
        assert_eq!(
            negotiate_features(v(1, 2), &bad, &catalog, false),
            Err(EngineError::InvalidPrecondition)
        );
    }
}
