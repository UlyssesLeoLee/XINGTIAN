//! Thread-safe session pool (`HeadlessPool`) backed by a single dedicated worker
//! thread (actor model) so non-`Send` `BrowserSession` values never cross threads.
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

use crate::headless_json::{field, JsonValue};
use aiweb_core::html::{HtmlDocument, NodeId};
use std::fmt;
use std::sync::mpsc;
use std::time::Duration;

pub const MAX_SESSIONS: usize = 64;
pub const MAX_TABS_PER_SESSION: usize = 16;
pub const MAX_BATCH_STEPS: usize = 32;
pub const MAX_EVENTS_PER_SESSION: usize = 500;
pub const DEFAULT_VIEWPORT_WIDTH: f32 = 1280.0;
pub const DEFAULT_VIEWPORT_HEIGHT: f32 = 800.0;
pub const COMMAND_TIMEOUT_SECS: u64 = 30;

/// Structured, machine-readable pool error shared by REST, WebDriver and MCP.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    pub http_status: u16,
    pub hint: String,
}

impl PoolError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        let code = code.into();
        let http_status = default_http_status(&code);
        Self {
            code,
            message: message.into(),
            retryable: false,
            http_status,
            hint: String::new(),
        }
    }

    pub fn with_http_status(mut self, status: u16) -> Self {
        self.http_status = status;
        self
    }

    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new("invalid_argument", message)
    }

    pub fn from_engine_message(message: impl Into<String>) -> Self {
        let msg = message.into();
        if msg.contains("StaleSnapshot") {
            Self::new(
                "stale_snapshot",
                format!("snapshot reference is stale (take a fresh snapshot): {msg}"),
            )
        } else if msg.contains("InvalidLocator") {
            Self::new("no_such_element", format!("element reference not found: {msg}"))
        } else if msg.contains("https_tls_unsupported") || msg.contains("https") && msg.contains("tls") {
            Self::new(
                "https_unsupported",
                msg,
            )
            .with_hint("Use http:// on loopback, file:// local files or about: pages; TLS is not implemented in pure-std core.")
        } else if msg.contains("egress_blocked") {
            Self::new("egress_blocked", msg)
                .with_http_status(403)
                .with_hint("Outbound HTTP is loopback-only by default (EgressPolicy::LoopbackOnly).")
        } else if msg.contains("StaleLease") || msg.contains("Unauthorized") || msg.contains("Conflict") {
            Self::new(
                "control_owner_conflict",
                format!("control ownership/epoch conflict: {msg}"),
            )
            .with_http_status(409)
            .with_hint("User currently controls the tab or epoch was fenced; inspect handoff state and wait for release.")
        } else if msg.contains("StaleElement") || msg.contains("stale element") {
            Self::new("stale_element_reference", msg)
        } else {
            Self::new("navigation_failed", msg).with_http_status(400)
        }
    }

    pub fn to_json(&self) -> JsonValue {
        JsonValue::Object(vec![
            field("code", JsonValue::str(self.code.clone())),
            field("message", JsonValue::str(self.message.clone())),
            field("retryable", JsonValue::Bool(self.retryable)),
            field("http_status", JsonValue::num_u64(self.http_status as u64)),
            field("hint", JsonValue::str(self.hint.clone())),
        ])
    }
}

impl fmt::Display for PoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for PoolError {}

fn default_http_status(code: &str) -> u16 {
    match code {
        "invalid_argument" | "invalid_selector" | "batch_limit_exceeded" | "not_implemented" => 400,
        "unsupported_operation" => 501,
        "https_unsupported" => 400,
        "egress_blocked" | "origin_forbidden" => 403,
        "not_found" | "session_not_found" | "tab_not_found" | "no_such_element" => 404,
        "method_not_allowed" => 405,
        "stale_snapshot" | "stale_element_reference" | "control_owner_conflict" => 409,
        "payload_too_large" => 413,
        "unsupported_media_type" => 415,
        "capacity_exceeded" => 429,
        "worker_unavailable" => 503,
        "timeout" => 504,
        _ => 400,
    }
}

struct PoolCommand {
    op: String,
    args: JsonValue,
    reply: mpsc::Sender<Result<JsonValue, PoolError>>,
}

/// Cloneable handle to the dedicated session worker thread.
#[derive(Clone)]
pub struct HeadlessPool {
    tx: mpsc::Sender<PoolCommand>,
}

impl Default for HeadlessPool {
    fn default() -> Self {
        Self::new()
    }
}

impl HeadlessPool {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<PoolCommand>();
        std::thread::Builder::new()
            .name("aiweb-headless-pool".to_string())
            .spawn(move || worker_loop(rx))
            .expect("spawn headless pool worker thread");
        Self { tx }
    }

    pub fn execute(&self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let (rtx, rrx) = mpsc::channel();
        self.tx
            .send(PoolCommand {
                op: op.to_string(),
                args: args.clone(),
                reply: rtx,
            })
            .map_err(|_| PoolError::new("worker_unavailable", "pool worker thread is not running"))?;
        rrx.recv_timeout(Duration::from_secs(COMMAND_TIMEOUT_SECS))
            .map_err(|_| PoolError::new("timeout", "pool command timed out").with_retryable(true))?
    }

    pub fn capabilities(&self) -> JsonValue {
        capabilities_document()
    }
}

/// Canonical capability + limitation descriptor. Returned verbatim by
/// `execute("capabilities", ...)`, REST `/api/v1/capabilities` and MCP resources.
pub fn capabilities_document() -> JsonValue {
    JsonValue::Object(vec![
        field("engine", JsonValue::str("aiweb-core native HTML/CSS subset")),
        field("headless_mode", JsonValue::Bool(true)),
        field("pure_std_rust", JsonValue::Bool(true)),
        field("javascript_supported", JsonValue::Bool(false)),
        field("https_tls_supported", JsonValue::Bool(false)),
        field("websocket_supported", JsonValue::Bool(false)),
        field("css_grid_flexbox_spec_layout", JsonValue::Bool(false)),
        field("chromium_compatible", JsonValue::Bool(false)),
        field("egress_policy", JsonValue::str("loopback_http_plus_file_and_about")),
        field("network_persistence", JsonValue::str("in_memory_only_restart_lost")),
        field("durable_audit_evidence", JsonValue::Bool(false)),
        field("security_acceptance", JsonValue::Bool(false)),
        field(
            "supported_protocol_versions",
            JsonValue::arr(vec![
                JsonValue::str("2026-07-28"),
                JsonValue::str("2025-11-25"),
                JsonValue::str("2025-06-18"),
                JsonValue::str("2025-03-26"),
                JsonValue::str("2024-11-05"),
            ]),
        ),
        field("limits", JsonValue::Object(vec![
            field("max_sessions", JsonValue::num_u64(MAX_SESSIONS as u64)),
            field("max_tabs_per_session", JsonValue::num_u64(MAX_TABS_PER_SESSION as u64)),
            field("max_batch_steps", JsonValue::num_u64(MAX_BATCH_STEPS as u64)),
            field("max_events_per_session", JsonValue::num_u64(MAX_EVENTS_PER_SESSION as u64)),
            field("command_timeout_secs", JsonValue::num_u64(COMMAND_TIMEOUT_SECS)),
        ])),
        field("element_ref_format", JsonValue::str("e<generation>-<node_id>")),
        field("snapshot_ref_format", JsonValue::str("@N (generation-checked)")),
        field("unsupported_tools", JsonValue::arr(vec![
            field_json_tool("browser_evaluate", "No JavaScript engine in native core."),
            field_json_tool("browser_fill", "DOM has no writable input value model; form typing is not emulated."),
            field_json_tool("browser_type", "DOM has no writable input value model; keyboard typing is not emulated."),
        ])),
        field("selector_subset", JsonValue::str("tag, *, #id, .class, [attr], [attr='v'], compound, descendant ' ', child '>', comma groups; unsupported pseudo-selectors rejected explicitly")),
        field("operations", JsonValue::arr(CANONICAL_OPS.iter().map(|op| JsonValue::str(*op)).collect())),
    ])
}

fn field_json_tool(name: &str, reason: &str) -> JsonValue {
    JsonValue::Object(vec![
        field("name", JsonValue::str(name)),
        field("reason", JsonValue::str(reason)),
    ])
}

pub const CANONICAL_OPS: &[&str] = &[
    "capabilities",
    "session_create",
    "session_list",
    "session_info",
    "session_close",
    "tab_list",
    "tab_new",
    "tab_select",
    "tab_close",
    "navigate",
    "back",
    "forward",
    "reload",
    "snapshot",
    "screenshot",
    "click",
    "find_elements",
    "element_info",
    "links",
    "find",
    "scroll",
    "zoom",
    "viewport",
    "extract",
    "wait",
    "batch",
    "events",
    "handoff",
];

struct PoolState {
    // Filled by the headless API implementation (D1).
}

fn worker_loop(rx: mpsc::Receiver<PoolCommand>) {
    let mut state = PoolState::default_init();
    while let Ok(cmd) = rx.recv() {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            state.dispatch(&cmd.op, &cmd.args)
        }))
        .unwrap_or_else(|_| {
            Err(PoolError::new(
                "internal_engine_panic",
                format!("operation '{}' panicked internally and was contained", cmd.op),
            )
            .with_http_status(500))
        });
        let _ = cmd.reply.send(result);
    }
}

impl PoolState {
    fn default_init() -> Self {
        Self {}
    }

    fn dispatch(&mut self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
        if op == "capabilities" {
            return Ok(capabilities_document());
        }
        let _ = args;
        Err(PoolError::new(
            "not_implemented",
            format!("pool operation '{op}' not implemented yet"),
        ))
    }
}

/// Deterministic CSS-subset selector query over `HtmlDocument`.
/// Supported: tag, `*`, `#id`, `.class` (multiple), `[attr]`, `[attr="v"]`,
/// compound selectors, descendant whitespace, child `>`, comma groups.
/// Explicitly rejects unsupported pseudo-classes/pseudo-elements with `Err`.
pub fn selector_query(
    doc: &HtmlDocument,
    selector: &str,
    max_items: usize,
) -> Result<Vec<NodeId>, String> {
    let _ = (doc, selector, max_items);
    Err("not_implemented".to_string())
}
