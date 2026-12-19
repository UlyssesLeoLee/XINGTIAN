//! Machine-queryable capability discovery (IF-009, FR-024/073, DD §8.4.1).
//!
//! Every entry carries feature_id / version / behavior_level / limitations /
//! oracle_test_id so an Agent can detect support before committing a task.
//! Unsupported features fail explicitly — there is NO silent fallback to a
//! Chromium backend in this POC.

use crate::capabilities::{Support, CAPABILITIES};
use crate::{EngineError, EngineResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BehaviorLevel {
    PocFixtureOnly,
    Unsupported,
}

impl BehaviorLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            BehaviorLevel::PocFixtureOnly => "fixture_poc_only",
            BehaviorLevel::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapabilityEntry {
    pub feature_id: &'static str,
    pub version: &'static str,
    pub behavior_level: BehaviorLevel,
    pub limitations: &'static str,
    pub oracle_test_id: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapabilityManifest {
    pub engine_id: &'static str,
    pub backend: &'static str,
    pub engine_version: &'static str,
    pub protocol_version: &'static str,
    pub entries: Vec<CapabilityEntry>,
}

impl Default for CapabilityManifest {
    fn default() -> Self {
        Self::current()
    }
}

impl CapabilityManifest {
    /// The authoritative manifest is derived from `capabilities::CAPABILITIES`,
    /// the same list that describes what the code really implements. This prevents
    /// a second manifest from drifting above the real support level.
    pub fn current() -> CapabilityManifest {
        let entries = CAPABILITIES
            .iter()
            .map(|(name, support)| {
                let (level, limitations, oracle) = match support {
                Support::PocFixtureOnly => (
                    BehaviorLevel::PocFixtureOnly,
                    "in-memory fixture semantics only; not a browser/OS/standard implementation",
                    "RED-DD-001",
                ),
                Support::Unsupported => (
                    BehaviorLevel::Unsupported,
                    "not implemented; returns UNSUPPORTED_FEATURE, no fallback backend",
                    "RED-DD-004",
                ),
            };
                CapabilityEntry {
                    feature_id: name,
                    version: "0.1.0",
                    behavior_level: level,
                    limitations,
                    oracle_test_id: oracle,
                }
            })
            .collect();
        CapabilityManifest {
            engine_id: "aiweb-native-fixture",
            backend: "aiweb-native",
            engine_version: "0.1.0",
            protocol_version: "aiweb/v1",
            entries,
        }
    }
}

impl CapabilityManifest {
    pub fn find(&self, feature_id: &str) -> Option<&CapabilityEntry> {
        self.entries.iter().find(|e| e.feature_id == feature_id)
    }

    /// Gate a task on a required feature. An unsupported or missing feature must
    /// produce an explicit UNSUPPORTED_FEATURE, never a degraded success (P-06).
    pub fn require(&self, feature_id: &str) -> EngineResult<&CapabilityEntry> {
        match self.find(feature_id) {
            Some(e) if e.behavior_level == BehaviorLevel::PocFixtureOnly => Ok(e),
            _ => Err(EngineError::UnsupportedFeature),
        }
    }

    pub fn supported_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.behavior_level == BehaviorLevel::PocFixtureOnly)
            .count()
    }

    pub fn unsupported_count(&self) -> usize {
        self.entries.len() - self.supported_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_matches_capability_source() {
        let m = CapabilityManifest::current();
        assert_eq!(m.entries.len(), CAPABILITIES.len());
        assert_eq!(m.supported_count() + m.unsupported_count(), m.entries.len());
    }

    #[test]
    fn fixture_feature_is_discoverable() {
        let m = CapabilityManifest::current();
        let e = m.require("fixture_strict_cas").unwrap();
        assert_eq!(e.behavior_level, BehaviorLevel::PocFixtureOnly);
        assert_eq!(e.version, "0.1.0");
        assert!(!e.limitations.is_empty());
        assert!(!e.oracle_test_id.is_empty());
    }

    #[test]
    fn unsupported_feature_fails_explicitly() {
        let m = CapabilityManifest::current();
        assert_eq!(
            m.require("html5_parser"),
            Err(EngineError::UnsupportedFeature)
        );
        assert_eq!(
            m.require("os_sandbox"),
            Err(EngineError::UnsupportedFeature)
        );
        assert_eq!(
            m.require("nonexistent"),
            Err(EngineError::UnsupportedFeature)
        );
    }

    #[test]
    fn backend_is_never_silently_chromium() {
        let m = CapabilityManifest::current();
        assert_eq!(m.backend, "aiweb-native");
        assert_eq!(m.engine_id, "aiweb-native-fixture");
    }
}
