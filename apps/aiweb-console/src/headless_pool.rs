//! Per-session parallel thread-safe session pool (`HeadlessPool`).
//!
//! Concurrency model: `HeadlessPool` is a cheap `Clone` handle around
//! `Arc<PoolInner>`. Each session's state lives behind its own mutex inside an
//! `Arc<SessionSlot>` stored in a directory mutex that protects ONLY the session
//! map and counters. `execute` runs operations directly on the calling thread:
//! operations on the same session serialize on that session's mutex, while
//! operations on different sessions execute truly in parallel with no global
//! actor queue and no worker thread hop.
//!
//! Operations are dispatched through a static pure-`std` trait-object operation
//! plugin registry (`PoolOperationPlugin`), all 33 canonical operations registered
//! in `CANONICAL_OPS` order (32 and 33 — session state export/import — are pool/REST
//! only and intentionally not exposed as MCP tools).
//!
//! All public operations go through [`HeadlessPool::execute`] with a canonical
//! operation name and a JSON object of arguments. Session resolution rule:
//! - `session_id` omitted or empty targets the auto-created `"default"` session.
//! - `tab_id` omitted targets that session's active tab.
//! - `session_create` mints server-side `session_id` strings; `tab_new` mints
//!   monotonically increasing `u64` `tab_id` values (never reused within the pool).
//!
//! Element refs use `element_ref = "e<generation>-<node_id>"` so a reference from
//! an older page generation fails closed with `stale_element_reference` instead of
//! silently hitting a different node. Snapshot refs use `@N` and rely on
//! `BrowserSession`'s built-in `StaleSnapshot` protection.

mod admission;
mod caps;
mod error;
mod ops_batch;
mod ops_element;
mod ops_form;
mod ops_nav;
mod ops_observe;
mod ops_session;
mod ops_state_io;
mod pool;
mod registry;
mod resource_budget;
mod selector;
mod session;
mod util;
mod value_util;

pub use admission::{
    AdmissionConfig, DEFAULT_COMMAND_TIMEOUT_MS, DEFAULT_MAX_IN_FLIGHT, DEFAULT_MAX_PENDING,
    DEFAULT_MAX_PER_SESSION_PENDING, DEFAULT_QUEUE_TIMEOUT_MS,
};
pub use caps::{
    capabilities_document, CANONICAL_OPS, COMMAND_TIMEOUT_SECS, DEFAULT_VIEWPORT_HEIGHT,
    DEFAULT_VIEWPORT_WIDTH, MAX_BATCH_STEPS, MAX_EVENTS_PER_SESSION, MAX_SESSIONS,
    MAX_TABS_PER_SESSION,
};
pub use error::PoolError;
pub use ops_observe::SCREENSHOT_MAX_WIDTH_LIMIT;
pub use pool::HeadlessPool;
pub use registry::{pool_operation_plugins, PoolOpDescriptor, PoolOperationPlugin};
pub use resource_budget::{PoolAdmissionMetrics, SCREENSHOT_INTERMEDIATE_BUDGET_BYTES};
pub use selector::selector_query;

#[cfg(test)]
mod tests;
