//! AIWEB controlled-fixture POC, NOT a browser engine and NOT a security sandbox.
//! Trust assumptions are deliberately narrow: no internet, no untrusted JS, no cross-process IPC.
pub mod a2a_task;
pub mod action;
pub mod action_status;
pub mod agent_card;
pub mod audit_trail;
pub mod capabilities;
pub mod capability_manifest;
pub mod clock_lease;
pub mod context;
pub mod context_budget;
pub mod effect_journal;
pub mod effects;
pub mod error_codes;
pub mod event_cursor;
pub mod events;
pub mod experience;
pub mod fair_queue;
pub mod graph;
pub mod handoff;
pub mod locator;
pub mod negotiation;
pub mod observation_ref;
pub mod page;
pub mod page_ownership;
pub mod ports;
pub mod scheduler;
pub mod security;
pub mod snapshot;
pub mod state;
pub mod storage_key;
pub mod task;
pub mod time;
pub mod types;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    InvalidDag,
    ResourceExhausted,
    Unauthorized,
    Conflict,
    StaleSnapshot,
    InvalidPrecondition,
    InvalidLocator,
    ActionabilityFailed,
    UnsupportedFeature,
    IdempotencyKeyReuse,
    StaleLease,
    EffectUncertain,
    EventGap,
    Expired,
    InvalidTransition,
}
pub type EngineResult<T> = Result<T, EngineError>;
