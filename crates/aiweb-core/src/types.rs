//! Fixture types; not a stable public API until DEC-08 is frozen.
//!
//! In-process value types only. No live handles, no OS/network boundary, and no
//! claim of browser compatibility, security acceptance, or production use.

use crate::{EngineError, EngineResult};
use std::cmp::Ordering;
use std::collections::BTreeMap;

macro_rules! non_empty_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            /// Rejects empty (or whitespace-only) identifiers.
            pub fn new(value: impl Into<String>) -> EngineResult<Self> {
                let value = value.into();
                if value.trim().is_empty() {
                    return Err(EngineError::InvalidPrecondition);
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

non_empty_id!(TaskId, "Opaque non-empty task identifier (fixture value).");
non_empty_id!(
    ContextId,
    "Opaque non-empty context identifier (fixture value)."
);
non_empty_id!(PageId, "Opaque non-empty page identifier (fixture value).");
non_empty_id!(
    BootId,
    "Opaque non-empty boot identity used to scope clocks."
);

/// Monotonic generation counter; zero is never a valid generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Generation(u64);

impl Generation {
    pub fn first() -> Self {
        Self(1)
    }

    pub fn new(value: u64) -> EngineResult<Self> {
        if value == 0 {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Self(value))
    }

    pub fn next(self) -> EngineResult<Self> {
        self.0
            .checked_add(1)
            .map(Self)
            .ok_or(EngineError::ResourceExhausted)
    }

    /// Monotonic guard: a successor must strictly advance the generation.
    pub fn advance_to(self, next: Generation) -> EngineResult<Generation> {
        if next <= self {
            return Err(EngineError::StaleSnapshot);
        }
        Ok(next)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

/// Version vector for snapshot ordering: strict partial order plus max merge.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct VersionVector(BTreeMap<String, u64>);

impl VersionVector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set an actor counter; empty actor names are rejected.
    pub fn set(&mut self, actor: impl Into<String>, counter: u64) -> EngineResult<()> {
        let actor = actor.into();
        if actor.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        self.0.insert(actor, counter);
        Ok(())
    }

    /// Missing components are treated as zero.
    pub fn get(&self, actor: &str) -> u64 {
        self.0.get(actor).copied().unwrap_or(0)
    }

    fn leq(&self, other: &Self) -> bool {
        self.0.iter().all(|(k, v)| other.get(k) >= *v)
    }

    /// Strict happens-before: component-wise <= and not equal.
    pub fn happens_before(&self, other: &Self) -> bool {
        self.leq(other) && self != other
    }

    /// Neither happens-before the other (concurrent / incomparable).
    pub fn concurrent_with(&self, other: &Self) -> bool {
        !self.happens_before(other) && !other.happens_before(self)
    }

    /// Incremental merge via component-wise maximum (idempotent, commutative).
    pub fn merge(&mut self, other: &Self) {
        for (k, v) in &other.0 {
            let slot = self.0.entry(k.clone()).or_insert(0);
            if *slot < *v {
                *slot = *v;
            }
        }
    }
}

/// Fixture UTC reading in milliseconds; tagged with a BootId when compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UtcTime(u64);

impl UtcTime {
    pub fn new(ms: u64) -> Self {
        Self(ms)
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

/// A UTC reading bound to a boot identity (DEC-08 snapshot consistency draft).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BootStamp {
    pub boot_id: BootId,
    pub time: UtcTime,
}

/// Ordering is defined only within one boot; cross-boot reads are rejected.
pub fn compare_boot_stamps(a: &BootStamp, b: &BootStamp) -> EngineResult<Ordering> {
    if a.boot_id != b.boot_id {
        return Err(EngineError::Expired);
    }
    Ok(a.time.cmp(&b.time))
}
