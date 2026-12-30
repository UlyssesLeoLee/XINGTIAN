//! AIWEB controlled-fixture POC, NOT a browser engine and NOT a security sandbox.
//! Trust assumptions are deliberately narrow: no internet, no untrusted JS, no cross-process IPC.
pub mod a2a_task;
pub mod action;
pub mod action_status;
pub mod agent_card;
pub mod audit_trail;
pub mod browser;
pub mod capabilities;
pub mod capability_manifest;
pub mod clock_lease;
pub mod context;
pub mod context_budget;
pub mod credential_broker;
pub mod css;
pub mod effect_journal;
pub mod effects;
pub mod error_codes;
pub mod event_cursor;
pub mod events;
pub mod experience;
pub mod fair_queue;
pub mod graph;
pub mod handoff;
pub mod html;
pub mod http_client;
pub mod layout;
pub mod locator;
pub mod negotiation;
pub mod network_broker;
pub mod observation_ref;
pub mod origin_isolation;
pub mod page;
pub mod page_ownership;
pub mod ports;
pub mod resource_limits;
pub mod sandbox_admission;
pub mod scheduler;
pub mod security;
pub mod snapshot;
pub mod ssrf_guard;
pub mod state;
pub mod storage_key;
pub mod task;
pub mod time;
pub mod types;
pub mod url;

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
