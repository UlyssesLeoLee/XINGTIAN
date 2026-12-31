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
use crate::headless_png::{
    base64_encode, draw_rect_outline, encode_bgra_png, fill_rect, sha256_hex_bytes,
};
use aiweb_core::browser::BrowserSession;
use aiweb_core::html::{collapse_whitespace, HtmlDocument, NodeId};
use aiweb_core::http_client::HttpFetcher;
use aiweb_core::layout::{paint_to_bgra, Rect};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
            Self::new(
                "no_such_element",
                format!("element reference not found: {msg}"),
            )
        } else if msg.contains("https_tls_unsupported")
            || msg.contains("https") && msg.contains("tls")
        {
            Self::new(
                "https_unsupported",
                msg,
            )
            .with_hint("Use http:// on loopback, file:// local files or about: pages; TLS is not implemented in pure-std core.")
        } else if msg.contains("egress_blocked") {
            Self::new("egress_blocked", msg)
                .with_http_status(403)
                .with_hint(
                    "Outbound HTTP is loopback-only by default (EgressPolicy::LoopbackOnly).",
                )
        } else if msg.contains("StaleLease")
            || msg.contains("Unauthorized")
            || msg.contains("Conflict")
        {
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
        "invalid_argument" | "invalid_selector" | "batch_limit_exceeded" => 400,
        "not_implemented" | "unsupported_operation" => 501,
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
            .map_err(|_| {
                PoolError::new("worker_unavailable", "pool worker thread is not running")
            })?;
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

struct TabEntry {
    tab_id: u64,
    session: BrowserSession,
    viewport_width: f32,
    viewport_height: f32,
    label: String,
}

struct EventRecord {
    seq: u64,
    kind: String,
    detail: String,
    url: String,
    tab_id: u64,
    at_ms: u64,
}

struct SessionEntry {
    id: String,
    label: String,
    tabs: Vec<TabEntry>,
    active_tab: usize,
    next_event_seq: u64,
    events: VecDeque<EventRecord>,
    created_order: u64,
}

struct PoolState {
    sessions: HashMap<String, SessionEntry>,
    next_session_num: u64,
    next_tab_id: u64,
    next_session_order: u64,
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
                format!(
                    "operation '{}' panicked internally and was contained",
                    cmd.op
                ),
            )
            .with_http_status(500))
        });
        let _ = cmd.reply.send(result);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    match s.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => s[..byte_idx].to_string(),
        None => s.to_string(),
    }
}

fn rect_json(r: Rect) -> JsonValue {
    JsonValue::Object(vec![
        field("x", JsonValue::num_f64(r.x as f64)),
        field("y", JsonValue::num_f64(r.y as f64)),
        field("w", JsonValue::num_f64(r.w as f64)),
        field("h", JsonValue::num_f64(r.h as f64)),
    ])
}

fn layout_rect(layout_rects: &[(NodeId, Rect)], node_id: NodeId) -> Option<Rect> {
    layout_rects
        .iter()
        .find(|(id, _)| *id == node_id)
        .map(|(_, r)| *r)
}

fn with_field(v: JsonValue, key: &str, value: JsonValue) -> JsonValue {
    match v {
        JsonValue::Object(mut entries) => {
            if let Some(slot) = entries.iter_mut().find(|(k, _)| k == key) {
                slot.1 = value;
            } else {
                entries.push(field(key, value));
            }
            JsonValue::Object(entries)
        }
        other => other,
    }
}

fn opt_str<'a>(args: &'a JsonValue, key: &str) -> Result<Option<&'a str>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => v.as_str().map(Some).ok_or_else(|| {
            PoolError::invalid_argument(format!("argument '{key}' must be a string"))
        }),
    }
}

fn opt_bool(args: &JsonValue, key: &str) -> Result<Option<bool>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => {
            if let Some(b) = v.as_bool() {
                return Ok(Some(b));
            }
            if let Some(s) = v.as_str() {
                if s.eq_ignore_ascii_case("true") {
                    return Ok(Some(true));
                }
                if s.eq_ignore_ascii_case("false") {
                    return Ok(Some(false));
                }
            }
            Err(PoolError::invalid_argument(format!(
                "argument '{key}' must be a boolean"
            )))
        }
    }
}

fn opt_u64(args: &JsonValue, key: &str) -> Result<Option<u64>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => {
            if let Some(n) = v.as_u64() {
                return Ok(Some(n));
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<u64>() {
                    return Ok(Some(n));
                }
            }
            Err(PoolError::invalid_argument(format!(
                "argument '{key}' must be a non-negative integer"
            )))
        }
    }
}

fn opt_f64(args: &JsonValue, key: &str) -> Result<Option<f64>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => {
            if let Some(n) = v.as_f64() {
                return Ok(Some(n));
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<f64>() {
                    if n.is_finite() {
                        return Ok(Some(n));
                    }
                }
            }
            Err(PoolError::invalid_argument(format!(
                "argument '{key}' must be a finite number"
            )))
        }
    }
}

fn viewport_dims(
    args: &JsonValue,
    default_vw: f32,
    default_vh: f32,
) -> Result<(f32, f32), PoolError> {
    let w_key = if args.get("viewport_width").is_some() {
        "viewport_width"
    } else {
        "width"
    };
    let h_key = if args.get("viewport_height").is_some() {
        "viewport_height"
    } else {
        "height"
    };
    let vw = opt_f64(args, w_key)?.unwrap_or(default_vw as f64) as f32;
    let vh = opt_f64(args, h_key)?.unwrap_or(default_vh as f64) as f32;
    Ok((vw.clamp(120.0, 4000.0), vh.clamp(100.0, 4000.0)))
}

fn make_browser_session(
    vw: f32,
    vh: f32,
    initial_url: Option<&str>,
) -> Result<BrowserSession, PoolError> {
    let mut session = match initial_url {
        Some(url) if !url.trim().is_empty() => BrowserSession::with_fetcher(
            "aiweb-headless",
            vw,
            Box::new(HttpFetcher::default()),
            url.trim(),
        ),
        _ => BrowserSession::new("aiweb-headless", vw),
    }
    .map_err(PoolError::from_engine_message)?;
    session.set_viewport_size(vw, vh);
    Ok(session)
}

fn push_session_event(entry: &mut SessionEntry, kind: &str, detail: &str, tab_id: u64) {
    let url = entry
        .tabs
        .iter()
        .find(|t| t.tab_id == tab_id)
        .or_else(|| entry.tabs.get(entry.active_tab))
        .map(|t| t.session.current_url().to_string())
        .unwrap_or_default();
    let seq = entry.next_event_seq;
    entry.next_event_seq = entry.next_event_seq.saturating_add(1);
    entry.events.push_back(EventRecord {
        seq,
        kind: kind.to_string(),
        detail: truncate_chars(detail, 200),
        url,
        tab_id,
        at_ms: now_ms(),
    });
    while entry.events.len() > MAX_EVENTS_PER_SESSION {
        entry.events.pop_front();
    }
}

fn tab_summary_json(tab: &TabEntry, session_id: &str, active: bool) -> JsonValue {
    let s = &tab.session;
    JsonValue::Object(vec![
        field("tab_id", JsonValue::num_u64(tab.tab_id)),
        field("session_id", JsonValue::str(session_id)),
        field("label", JsonValue::str(tab.label.clone())),
        field("url", JsonValue::str(s.current_url())),
        field("title", JsonValue::str(s.title())),
        field("status", JsonValue::num_u64(s.status() as u64)),
        field("active", JsonValue::Bool(active)),
        field("generation", JsonValue::num_u64(s.generation())),
        field("zoom", JsonValue::num_f64(s.zoom() as f64)),
        field("scroll_y", JsonValue::num_f64(s.scroll_y() as f64)),
        field(
            "viewport_width",
            JsonValue::num_f64(tab.viewport_width as f64),
        ),
        field(
            "viewport_height",
            JsonValue::num_f64(tab.viewport_height as f64),
        ),
        field(
            "content_height",
            JsonValue::num_f64(s.layout().content_height as f64),
        ),
        field("back_count", JsonValue::num_u64(s.back_count() as u64)),
        field(
            "forward_count",
            JsonValue::num_u64(s.forward_count() as u64),
        ),
        field("can_go_back", JsonValue::Bool(s.can_go_back())),
        field("can_go_forward", JsonValue::Bool(s.can_go_forward())),
        field("link_count", JsonValue::num_u64(s.link_count() as u64)),
        field(
            "interactive_count",
            JsonValue::num_u64(s.interactive_count() as u64),
        ),
        field("epoch", JsonValue::num_u64(s.epoch())),
        field("owner", JsonValue::str(s.control_label())),
        field("control_label", JsonValue::str(s.control_label())),
    ])
}

fn session_summary_json(entry: &SessionEntry) -> JsonValue {
    let active_idx = entry.active_tab.min(entry.tabs.len().saturating_sub(1));
    let active_tab_id = entry.tabs.get(active_idx).map(|t| t.tab_id).unwrap_or(0);
    let (owner, epoch) = entry
        .tabs
        .get(active_idx)
        .map(|t| (t.session.control_label(), t.session.epoch()))
        .unwrap_or(("AGENT", 0));
    let tabs: Vec<JsonValue> = entry
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| tab_summary_json(t, &entry.id, i == active_idx))
        .collect();
    JsonValue::Object(vec![
        field("session_id", JsonValue::str(&entry.id)),
        field("id", JsonValue::str(&entry.id)),
        field("label", JsonValue::str(&entry.label)),
        field("active_tab_id", JsonValue::num_u64(active_tab_id)),
        field("tab_count", JsonValue::num_u64(tabs.len() as u64)),
        field("tabs", JsonValue::arr(tabs)),
        field(
            "events_count",
            JsonValue::num_u64(entry.events.len() as u64),
        ),
        field("owner", JsonValue::str(owner)),
        field("control_label", JsonValue::str(owner)),
        field("epoch", JsonValue::num_u64(epoch)),
        field("in_memory_only", JsonValue::Bool(true)),
        field(
            "persistence_note",
            JsonValue::str("in-memory only; lost on process restart; NOT durable audit evidence"),
        ),
    ])
}

fn ensure_agent_owner(session: &BrowserSession) -> Result<(), PoolError> {
    if session.owner_is_user() {
        return Err(PoolError::new(
            "control_owner_conflict",
            "human user currently owns this tab; write actions are fenced until user release",
        )
        .with_http_status(409)
        .with_hint("Inspect handoff state and wait for user release (handoff action='release') before agent writes."));
    }
    Ok(())
}

fn parse_element_ref(raw: &str) -> Result<(u64, NodeId), PoolError> {
    let Some(rest) = raw.strip_prefix('e') else {
        return Err(PoolError::invalid_argument(
            "element_ref must have format e<generation>-<node_id>",
        ));
    };
    let Some((gen_s, node_s)) = rest.split_once('-') else {
        return Err(PoolError::invalid_argument(
            "element_ref must have format e<generation>-<node_id>",
        ));
    };
    if gen_s.is_empty() || node_s.is_empty() {
        return Err(PoolError::invalid_argument("malformed element_ref numbers"));
    }
    let gen = gen_s
        .parse::<u64>()
        .map_err(|_| PoolError::invalid_argument("element_ref generation must be an integer"))?;
    let node_id = node_s
        .parse::<usize>()
        .map_err(|_| PoolError::invalid_argument("element_ref node_id must be an integer"))?;
    Ok((gen, node_id))
}

fn resolved_href(session: &BrowserSession, node_id: NodeId) -> JsonValue {
    match session.doc().attr(node_id, "href") {
        Some(raw) => {
            let resolved = session
                .url()
                .resolve(raw)
                .map(|u| u.to_url_string())
                .unwrap_or_else(|_| raw.to_string());
            JsonValue::str(resolved)
        }
        None => JsonValue::Null,
    }
}

fn element_href_string(session: &BrowserSession, node_id: NodeId) -> Option<String> {
    let raw = session.doc().attr(node_id, "href")?;
    Some(
        session
            .url()
            .resolve(raw)
            .map(|u| u.to_url_string())
            .unwrap_or_else(|_| raw.to_string()),
    )
}

fn find_node_rect(tab: &TabEntry, node_id: NodeId) -> Option<Rect> {
    layout_rect(&tab.session.layout().node_rects, node_id)
}

impl PoolState {
    fn default_init() -> Self {
        Self {
            sessions: HashMap::new(),
            next_session_num: 1,
            next_tab_id: 1,
            next_session_order: 1,
        }
    }

    fn alloc_tab_id(&mut self) -> u64 {
        let id = self.next_tab_id.max(1);
        self.next_tab_id = id.saturating_add(1);
        id
    }

    fn session_not_found(id: &str) -> PoolError {
        PoolError::new(
            "session_not_found",
            format!("session '{id}' does not exist"),
        )
        .with_http_status(404)
    }

    fn tab_not_found(tab_id: u64) -> PoolError {
        PoolError::new(
            "tab_not_found",
            format!("tab_id {tab_id} not found in session"),
        )
        .with_http_status(404)
    }

    fn create_session_entry(
        &mut self,
        id: String,
        label: Option<String>,
        args: &JsonValue,
    ) -> Result<(), PoolError> {
        if self.sessions.len() >= MAX_SESSIONS {
            return Err(PoolError::new(
                "capacity_exceeded",
                format!("maximum of {MAX_SESSIONS} concurrent sessions reached"),
            ));
        }
        let (vw, vh) = viewport_dims(args, DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT)?;
        let initial_url = opt_str(args, "initial_url")?
            .filter(|u| !u.trim().is_empty())
            .or(opt_str(args, "url")?.filter(|u| !u.trim().is_empty()));
        // Build BrowserSession before inserting anything into the map so a failed
        // initial navigation never leaves a half-initialized session behind.
        let session = make_browser_session(vw, vh, initial_url)?;
        let tab_id = self.alloc_tab_id();
        let tab_label = opt_str(args, "tab_label")?
            .map(str::to_string)
            .unwrap_or_else(|| format!("Tab {tab_id}"));
        let session_label = label.unwrap_or_else(|| format!("Session {id}"));
        let entry = SessionEntry {
            id: id.clone(),
            label: session_label,
            tabs: vec![TabEntry {
                tab_id,
                session,
                viewport_width: vw,
                viewport_height: vh,
                label: tab_label,
            }],
            active_tab: 0,
            next_event_seq: 1,
            events: VecDeque::new(),
            created_order: self.next_session_order,
        };
        self.next_session_order = self.next_session_order.saturating_add(1);
        self.sessions.insert(id.clone(), entry);
        if let Some(entry) = self.sessions.get_mut(&id) {
            push_session_event(
                entry,
                "session_create",
                &format!("created session {id}"),
                tab_id,
            );
            push_session_event(entry, "tab_new", "initial tab created", tab_id);
        }
        Ok(())
    }

    fn resolve_session_id(
        &mut self,
        args: &JsonValue,
        auto_create_default: bool,
    ) -> Result<String, PoolError> {
        let explicit = opt_str(args, "session_id")?
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(id) = explicit {
            if self.sessions.contains_key(id) {
                return Ok(id.to_string());
            }
            return Err(Self::session_not_found(id));
        }
        if self.sessions.contains_key("default") {
            return Ok("default".to_string());
        }
        if auto_create_default {
            self.create_session_entry(
                "default".to_string(),
                Some("Default session".to_string()),
                &JsonValue::Object(Vec::new()),
            )?;
            return Ok("default".to_string());
        }
        Err(Self::session_not_found("default"))
    }

    fn resolve_tab_index(entry: &SessionEntry, args: &JsonValue) -> Result<usize, PoolError> {
        if entry.tabs.is_empty() {
            return Err(
                PoolError::new("tab_not_found", "session has no open tabs").with_http_status(404)
            );
        }
        match opt_u64(args, "tab_id")? {
            Some(tid) => entry
                .tabs
                .iter()
                .position(|t| t.tab_id == tid)
                .ok_or_else(|| Self::tab_not_found(tid)),
            None => Ok(entry.active_tab.min(entry.tabs.len() - 1)),
        }
    }

    fn dispatch(&mut self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
        if !args.is_object() {
            return Err(PoolError::invalid_argument(
                "pool arguments must be a JSON object",
            ));
        }
        match op {
            "capabilities" => Ok(capabilities_document()),
            "session_create" => self.op_session_create(args),
            "session_list" => self.op_session_list(),
            "session_info" => self.op_session_info(args),
            "session_close" => self.op_session_close(args),
            "tab_list" => self.op_tab_list(args),
            "tab_new" => self.op_tab_new(args),
            "tab_select" => self.op_tab_select(args),
            "tab_close" => self.op_tab_close(args),
            "navigate" => self.op_navigate(args),
            "back" => self.op_history(args, "back"),
            "forward" => self.op_history(args, "forward"),
            "reload" => self.op_history(args, "reload"),
            "snapshot" => self.op_snapshot(args),
            "screenshot" => self.op_screenshot(args),
            "click" => self.op_click(args),
            "find_elements" => self.op_find_elements(args),
            "element_info" => self.op_element_info(args),
            "links" => self.op_links(args, None),
            "find" => self.op_find(args),
            "scroll" => self.op_scroll(args),
            "zoom" => self.op_zoom(args),
            "viewport" => self.op_viewport(args),
            "extract" => self.op_extract(args),
            "wait" => self.op_wait(args),
            "batch" => self.op_batch(args),
            "events" => self.op_events(args),
            "handoff" => self.op_handoff(args),
            _ => Err(PoolError::new(
                "unsupported_operation",
                format!("unknown pool operation '{op}'"),
            )
            .with_http_status(501)),
        }
    }

    fn op_session_create(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let explicit = opt_str(args, "session_id")?
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let id = match explicit {
            Some(custom) => {
                if custom.chars().count() > 128 || custom.chars().any(|c| c.is_control()) {
                    return Err(PoolError::invalid_argument(
                        "session_id must be <=128 chars and contain no control characters",
                    ));
                }
                if self.sessions.contains_key(&custom) {
                    return Err(PoolError::new(
                        "session_already_exists",
                        format!("session '{custom}' already exists"),
                    )
                    .with_http_status(409));
                }
                custom
            }
            None => loop {
                let candidate = format!("s{}", self.next_session_num);
                self.next_session_num = self.next_session_num.saturating_add(1);
                if !self.sessions.contains_key(&candidate) {
                    break candidate;
                }
            },
        };
        let label = opt_str(args, "label")?.map(str::to_string);
        self.create_session_entry(id.clone(), label, args)?;
        let entry = self.sessions.get(&id).ok_or_else(|| {
            PoolError::new("internal_engine_panic", "session missing after insert")
        })?;
        Ok(session_summary_json(entry))
    }

    fn op_session_list(&self) -> Result<JsonValue, PoolError> {
        let mut entries: Vec<&SessionEntry> = self.sessions.values().collect();
        entries.sort_by_key(|e| e.created_order);
        let list: Vec<JsonValue> = entries.iter().map(|e| session_summary_json(e)).collect();
        Ok(JsonValue::Object(vec![
            field("count", JsonValue::num_u64(list.len() as u64)),
            field("sessions", JsonValue::arr(list)),
            field("in_memory_only", JsonValue::Bool(true)),
        ]))
    }

    fn op_session_info(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        Ok(session_summary_json(entry))
    }

    fn op_session_close(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let sid = self.resolve_session_id(args, false)?;
        let removed = self
            .sessions
            .remove(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        Ok(JsonValue::Object(vec![
            field("closed", JsonValue::str(sid)),
            field("closed_session_id", JsonValue::str(removed.id)),
            field(
                "removed_tabs",
                JsonValue::num_u64(removed.tabs.len() as u64),
            ),
        ]))
    }

    fn op_tab_list(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let active_idx = entry.active_tab.min(entry.tabs.len().saturating_sub(1));
        let tabs: Vec<JsonValue> = entry
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| tab_summary_json(t, &entry.id, i == active_idx))
            .collect();
        let active_tab_id = tabs
            .get(active_idx)
            .and_then(|v| v.get("tab_id"))
            .and_then(JsonValue::as_u64)
            .unwrap_or(0);
        Ok(JsonValue::Object(vec![
            field("session_id", JsonValue::str(&entry.id)),
            field("active_tab_id", JsonValue::num_u64(active_tab_id)),
            field("count", JsonValue::num_u64(tabs.len() as u64)),
            field("tabs", JsonValue::arr(tabs)),
        ]))
    }

    fn op_tab_new(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let sid = self.resolve_session_id(args, true)?;
        let (default_vw, default_vh) = self
            .sessions
            .get(&sid)
            .and_then(|e| e.tabs.get(e.active_tab))
            .map(|t| (t.viewport_width, t.viewport_height))
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let (vw, vh) = viewport_dims(args, default_vw, default_vh)?;
        let initial_url = opt_str(args, "initial_url")?
            .or(opt_str(args, "url")?)
            .map(str::to_string);
        {
            let entry = self
                .sessions
                .get(&sid)
                .ok_or_else(|| Self::session_not_found(&sid))?;
            if entry.tabs.len() >= MAX_TABS_PER_SESSION {
                return Err(PoolError::new(
                    "capacity_exceeded",
                    format!("session '{sid}' reached max {MAX_TABS_PER_SESSION} tabs"),
                ));
            }
        }
        // Construct the session before mutating the tab vector.
        let browser = make_browser_session(vw, vh, initial_url.as_deref())?;
        let tab_id = self.alloc_tab_id();
        let label = opt_str(args, "label")?
            .map(str::to_string)
            .unwrap_or_else(|| format!("Tab {tab_id}"));
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        entry.tabs.push(TabEntry {
            tab_id,
            session: browser,
            viewport_width: vw,
            viewport_height: vh,
            label,
        });
        entry.active_tab = entry.tabs.len() - 1;
        push_session_event(entry, "tab_new", &format!("opened tab {tab_id}"), tab_id);
        Ok(tab_summary_json(
            &entry.tabs[entry.active_tab],
            &entry.id,
            true,
        ))
    }

    fn op_tab_select(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let sid = self.resolve_session_id(args, true)?;
        if opt_u64(args, "tab_id")?.is_none() {
            return Err(PoolError::invalid_argument("tab_select requires tab_id"));
        }
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        entry.active_tab = idx;
        let tab_id = entry.tabs[idx].tab_id;
        push_session_event(
            entry,
            "tab_select",
            &format!("selected tab {tab_id}"),
            tab_id,
        );
        Ok(tab_summary_json(&entry.tabs[idx], &entry.id, true))
    }

    fn op_tab_close(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let sid = self.resolve_session_id(args, true)?;
        let (idx, tab_count, vw, vh) = {
            let entry = self
                .sessions
                .get(&sid)
                .ok_or_else(|| Self::session_not_found(&sid))?;
            let idx = Self::resolve_tab_index(entry, args)?;
            (
                idx,
                entry.tabs.len(),
                entry.tabs[idx].viewport_width,
                entry.tabs[idx].viewport_height,
            )
        };
        if tab_count == 1 {
            // Prepare replacement about:home tab before removing the last tab.
            let browser = make_browser_session(vw, vh, Some("about:home"))?;
            let new_id = self.alloc_tab_id();
            let entry = self
                .sessions
                .get_mut(&sid)
                .ok_or_else(|| Self::session_not_found(&sid))?;
            let closed_tab_id = entry.tabs[idx].tab_id;
            entry.tabs.clear();
            entry.tabs.push(TabEntry {
                tab_id: new_id,
                session: browser,
                viewport_width: vw,
                viewport_height: vh,
                label: format!("Tab {new_id}"),
            });
            entry.active_tab = 0;
            let active_tab_id = entry.tabs[0].tab_id;
            push_session_event(
                entry,
                "tab_close",
                &format!("closed tab {closed_tab_id}"),
                closed_tab_id,
            );
            Ok(JsonValue::Object(vec![
                field("closed_tab_id", JsonValue::num_u64(closed_tab_id)),
                field("active_tab_id", JsonValue::num_u64(active_tab_id)),
                field(
                    "remaining_tabs",
                    JsonValue::num_u64(entry.tabs.len() as u64),
                ),
                field("session_id", JsonValue::str(&entry.id)),
            ]))
        } else {
            let entry = self
                .sessions
                .get_mut(&sid)
                .ok_or_else(|| Self::session_not_found(&sid))?;
            let closed_tab_id = entry.tabs[idx].tab_id;
            entry.tabs.remove(idx);
            entry.active_tab = idx.min(entry.tabs.len() - 1);
            let active_tab_id = entry.tabs[entry.active_tab].tab_id;
            push_session_event(
                entry,
                "tab_close",
                &format!("closed tab {closed_tab_id}"),
                closed_tab_id,
            );
            Ok(JsonValue::Object(vec![
                field("closed_tab_id", JsonValue::num_u64(closed_tab_id)),
                field("active_tab_id", JsonValue::num_u64(active_tab_id)),
                field(
                    "remaining_tabs",
                    JsonValue::num_u64(entry.tabs.len() as u64),
                ),
                field("session_id", JsonValue::str(&entry.id)),
            ]))
        }
    }

    fn op_navigate(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        if let Some(action) = opt_str(args, "action")?
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            return match action {
                "back" => self.op_history(args, "back"),
                "forward" => self.op_history(args, "forward"),
                "reload" => self.op_history(args, "reload"),
                other => Err(PoolError::invalid_argument(format!(
                    "unsupported navigate action '{other}' (expected back|forward|reload)"
                ))),
            };
        }
        let url = opt_str(args, "url")?.map(str::trim).unwrap_or("");
        if url.is_empty() {
            return Err(PoolError::invalid_argument(
                "navigate requires a non-empty 'url'",
            ));
        }
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let tab = &mut entry.tabs[idx];
        ensure_agent_owner(&tab.session)?;
        tab.session
            .agent_navigate(tab.session.epoch(), url)
            .map_err(PoolError::from_engine_message)?;
        let tab_id = tab.tab_id;
        let result = with_field(
            tab_summary_json(tab, &entry.id, idx == entry.active_tab),
            "changed",
            JsonValue::Bool(true),
        );
        push_session_event(entry, "navigate", &format!("navigate {url}"), tab_id);
        Ok(result)
    }

    fn op_history(&mut self, args: &JsonValue, kind: &str) -> Result<JsonValue, PoolError> {
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let tab = &mut entry.tabs[idx];
        ensure_agent_owner(&tab.session)?;
        let changed = match kind {
            "back" => tab
                .session
                .go_back()
                .map_err(PoolError::from_engine_message)?,
            "forward" => tab
                .session
                .go_forward()
                .map_err(PoolError::from_engine_message)?,
            "reload" => {
                tab.session
                    .reload()
                    .map_err(PoolError::from_engine_message)?;
                true
            }
            _ => return Err(PoolError::invalid_argument("unknown history op")),
        };
        let tab_id = tab.tab_id;
        let result = with_field(
            tab_summary_json(tab, &entry.id, idx == entry.active_tab),
            "changed",
            JsonValue::Bool(changed),
        );
        push_session_event(entry, kind, &format!("{kind} changed={changed}"), tab_id);
        Ok(result)
    }

    fn op_snapshot(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let scope = opt_str(args, "scope")?.unwrap_or("viewport");
        if scope != "viewport" && scope != "full" {
            return Err(PoolError::invalid_argument(
                "snapshot scope must be 'viewport' or 'full'",
            ));
        }
        let max_chars = opt_u64(args, "max_chars")?.unwrap_or(12_000).min(100_000) as usize;
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let tab = &mut entry.tabs[idx];
        let tab_id = tab.tab_id;
        // Read-only snapshot intentionally does NOT require AGENT owner.
        let snap = tab
            .session
            .take_snapshot(scope)
            .map_err(PoolError::from_engine_message)?;
        let total_chars = snap.text_summary.chars().count();
        let refs: Vec<JsonValue> = snap
            .refs
            .iter()
            .map(|r| {
                JsonValue::Object(vec![
                    field("ref", JsonValue::str(&r.reference)),
                    field("node_id", JsonValue::num_u64(r.node_id as u64)),
                    field("role", JsonValue::str(&r.role)),
                    field("label", JsonValue::str(&r.label)),
                    field(
                        "href",
                        match &r.href {
                            Some(h) => JsonValue::str(h),
                            None => JsonValue::Null,
                        },
                    ),
                    field("rect", r.rect.map_or(JsonValue::Null, rect_json)),
                ])
            })
            .collect();
        Ok(JsonValue::Object(vec![
            field("generation", JsonValue::num_u64(snap.generation)),
            field("scope", JsonValue::str(&snap.scope)),
            field("url", JsonValue::str(tab.session.current_url())),
            field("title", JsonValue::str(tab.session.title())),
            field("control", JsonValue::str(tab.session.control_label())),
            field("owner", JsonValue::str(tab.session.control_label())),
            field("epoch", JsonValue::num_u64(tab.session.epoch())),
            field("tab_id", JsonValue::num_u64(tab_id)),
            field("session_id", JsonValue::str(&sid)),
            field(
                "text",
                JsonValue::str(truncate_chars(&snap.text_summary, max_chars)),
            ),
            field("text_truncated", JsonValue::Bool(total_chars > max_chars)),
            field("refs", JsonValue::arr(refs)),
        ]))
    }

    fn op_screenshot(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let highlight_refs = opt_bool(args, "highlight_refs")?.unwrap_or(false);
        let full_page = opt_bool(args, "full_page")?.unwrap_or(false);
        let max_width = opt_u64(args, "max_width")?.unwrap_or(1600).clamp(64, 4000) as usize;
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;

        let (bgra, out_w, out_h, effective_scroll, ref_count, tab_id) = {
            let tab = &mut self
                .sessions
                .get_mut(&sid)
                .ok_or_else(|| Self::session_not_found(&sid))?
                .tabs[idx];
            let draw_w = tab.viewport_width.round().max(1.0) as usize;
            let draw_h = if full_page {
                tab.session
                    .layout()
                    .content_height
                    .ceil()
                    .max(tab.viewport_height)
                    .clamp(1.0, 8000.0) as usize
            } else {
                tab.viewport_height.round().max(1.0) as usize
            };
            let effective_scroll = if full_page {
                0.0
            } else {
                tab.session.scroll_y()
            };
            let refs_snapshot = if highlight_refs {
                let scope = if full_page { "full" } else { "viewport" };
                Some(
                    tab.session
                        .take_snapshot(scope)
                        .map_err(PoolError::from_engine_message)?,
                )
            } else {
                None
            };
            let mut pixels = paint_to_bgra(tab.session.layout(), effective_scroll, draw_w, draw_h);
            let mut final_w = draw_w;
            let mut final_h = draw_h;
            if draw_w > max_width {
                final_w = max_width;
                final_h = ((draw_h as f64) * (max_width as f64) / (draw_w as f64))
                    .round()
                    .max(1.0) as usize;
                pixels = nearest_neighbor_downsample(&pixels, draw_w, draw_h, final_w, final_h);
            }
            let ref_count = refs_snapshot.as_ref().map(|s| s.refs.len()).unwrap_or(0);
            if let Some(snap) = refs_snapshot {
                let scale = final_w as f32 / draw_w as f32;
                for r in &snap.refs {
                    if let Some(rect) = r.rect {
                        let color = match r.role.as_str() {
                            "link" => (230u8, 130u8, 20u8),
                            "button" => (40u8, 80u8, 230u8),
                            "input" => (40u8, 170u8, 40u8),
                            _ => (200u8, 40u8, 160u8),
                        };
                        let screen_rect = Rect {
                            x: rect.x * scale,
                            y: (rect.y - effective_scroll) * scale,
                            w: rect.w * scale,
                            h: rect.h * scale,
                        };
                        draw_rect_outline(&mut pixels, final_w, final_h, screen_rect, color, 3);
                        fill_rect(
                            &mut pixels,
                            final_w,
                            final_h,
                            Rect {
                                x: screen_rect.x,
                                y: screen_rect.y,
                                w: 10.0,
                                h: 10.0,
                            },
                            color,
                        );
                    }
                }
            }
            (
                pixels,
                final_w,
                final_h,
                effective_scroll,
                ref_count,
                tab.tab_id,
            )
        };

        let png = encode_bgra_png(&bgra, out_w, out_h).map_err(PoolError::invalid_argument)?;
        let data_base64 = base64_encode(&png);
        let sha256 = sha256_hex_bytes(&png);
        let result = JsonValue::Object(vec![
            field("mime_type", JsonValue::str("image/png")),
            field("data_base64", JsonValue::str(data_base64)),
            field("width", JsonValue::num_u64(out_w as u64)),
            field("height", JsonValue::num_u64(out_h as u64)),
            field("bytes", JsonValue::num_u64(png.len() as u64)),
            field("sha256", JsonValue::str(sha256)),
            field("scroll_y", JsonValue::num_f64(effective_scroll as f64)),
            field("full_page", JsonValue::Bool(full_page)),
            field("highlight_refs", JsonValue::Bool(highlight_refs)),
            field("ref_count", JsonValue::num_u64(ref_count as u64)),
        ]);
        push_session_event(
            self.sessions
                .get_mut(&sid)
                .ok_or_else(|| Self::session_not_found(&sid))?,
            "screenshot",
            &format!("screenshot {out_w}x{out_h} highlight={highlight_refs}"),
            tab_id,
        );
        Ok(result)
    }

    fn op_click(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let ref_param = opt_str(args, "ref")?.filter(|s| !s.is_empty());
        let elem_param = opt_str(args, "element_ref")?.filter(|s| !s.is_empty());
        let x_param = opt_f64(args, "x")?;
        let y_param = opt_f64(args, "y")?;
        if x_param.is_some() != y_param.is_some() {
            return Err(PoolError::invalid_argument(
                "both 'x' and 'y' are required for coordinate click",
            ));
        }
        let mode_count = usize::from(ref_param.is_some())
            + usize::from(elem_param.is_some())
            + usize::from(x_param.is_some());
        if mode_count != 1 {
            return Err(PoolError::invalid_argument(
                "provide exactly one locator for click: 'ref', 'element_ref', or 'x'+'y'",
            ));
        }
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let tab = &mut entry.tabs[idx];
        let tab_id = tab.tab_id;
        ensure_agent_owner(&tab.session)?;

        let result = if let Some(reference) = ref_param {
            // Pre-validate ref against current snapshot generation without silent re-snapshot.
            let label = tab
                .session
                .resolve_ref(reference)
                .map(|e| e.label)
                .map_err(PoolError::from_engine_message)?;
            let before_url = tab.session.current_url().to_string();
            let target = tab
                .session
                .agent_activate_ref(tab.session.epoch(), reference)
                .map_err(PoolError::from_engine_message)?;
            let after_url = tab.session.current_url().to_string();
            let navigated = after_url != before_url || target == after_url;
            let result_kind = if navigated {
                "navigated"
            } else {
                "non_link_label"
            };
            push_session_event(
                entry,
                "click",
                &format!("click ref {reference} -> {result_kind}"),
                tab_id,
            );
            JsonValue::Object(vec![
                field("activated", JsonValue::str(reference)),
                field("result_kind", JsonValue::str(result_kind)),
                field("target", JsonValue::str(target)),
                field("label", JsonValue::str(label)),
                field("url", JsonValue::str(after_url)),
                field("navigated", JsonValue::Bool(navigated)),
            ])
        } else if let Some(element_ref) = elem_param {
            let (gen, node_id) = parse_element_ref(element_ref)?;
            if gen != tab.session.generation() {
                return Err(PoolError::new(
                    "stale_element_reference",
                    format!(
                        "element_ref generation {gen} does not match current generation {}",
                        tab.session.generation()
                    ),
                )
                .with_http_status(409)
                .with_hint(
                    "Re-run find_elements or snapshot to obtain current element references.",
                ));
            }
            if tab.session.doc().nodes.get(node_id).is_none()
                || tab.session.doc().tag_name(node_id).is_none()
            {
                return Err(PoolError::new(
                    "no_such_element",
                    format!("node_id {node_id} not found as element in current document"),
                )
                .with_http_status(404));
            }
            let label = truncate_chars(
                &collapse_whitespace(&tab.session.doc().text_content(node_id)),
                200,
            );
            if let Some(href) = element_href_string(&tab.session, node_id) {
                tab.session
                    .agent_navigate(tab.session.epoch(), &href)
                    .map_err(PoolError::from_engine_message)?;
                let after_url = tab.session.current_url().to_string();
                push_session_event(
                    entry,
                    "click",
                    &format!("click element {element_ref} -> navigated"),
                    tab_id,
                );
                JsonValue::Object(vec![
                    field("activated", JsonValue::str(element_ref)),
                    field("result_kind", JsonValue::str("navigated")),
                    field("target", JsonValue::str(&after_url)),
                    field("href", JsonValue::str(href)),
                    field("label", JsonValue::str(label)),
                    field("url", JsonValue::str(after_url)),
                    field("navigated", JsonValue::Bool(true)),
                ])
            } else {
                let cur_url = tab.session.current_url().to_string();
                push_session_event(
                    entry,
                    "click",
                    &format!("click element {element_ref} non_link"),
                    tab_id,
                );
                JsonValue::Object(vec![
                    field("activated", JsonValue::str(element_ref)),
                    field("result_kind", JsonValue::str("non_link_label")),
                    field("target", JsonValue::str(&label)),
                    field("label", JsonValue::str(&label)),
                    field("url", JsonValue::str(cur_url)),
                    field("navigated", JsonValue::Bool(false)),
                ])
            }
        } else {
            let x = x_param.unwrap_or(0.0) as f32;
            let y = y_param.unwrap_or(0.0) as f32;
            let before_url = tab.session.current_url().to_string();
            let hit = tab
                .session
                .activate_at(x, y)
                .map_err(PoolError::from_engine_message)?;
            let after_url = tab.session.current_url().to_string();
            let navigated = after_url != before_url;
            push_session_event(
                entry,
                "click",
                &format!("click xy ({x},{y}) hit={hit}"),
                tab_id,
            );
            JsonValue::Object(vec![
                field("clicked", JsonValue::Bool(true)),
                field("hit", JsonValue::Bool(hit)),
                field("navigated", JsonValue::Bool(navigated)),
                field("url", JsonValue::str(after_url)),
            ])
        };
        Ok(result)
    }

    fn op_find_elements(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let selector = opt_str(args, "selector")?.unwrap_or("").trim().to_string();
        if selector.is_empty() {
            return Err(PoolError::invalid_argument(
                "find_elements requires non-empty 'selector'",
            ));
        }
        let limit = opt_u64(args, "limit")?.unwrap_or(50).min(500) as usize;
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let tab = &entry.tabs[idx];
        let session = &tab.session;
        let ids = selector_query(session.doc(), &selector, limit)
            .map_err(|e| PoolError::new("invalid_selector", e).with_http_status(400))?;
        let generation = session.generation();
        let elements: Vec<JsonValue> = ids
            .into_iter()
            .map(|nid| {
                let tag = session.doc().tag_name(nid).unwrap_or("");
                let text =
                    truncate_chars(&collapse_whitespace(&session.doc().text_content(nid)), 200);
                let rect = find_node_rect(tab, nid).map_or(JsonValue::Null, rect_json);
                JsonValue::Object(vec![
                    field(
                        "element_ref",
                        JsonValue::str(format!("e{generation}-{nid}")),
                    ),
                    field("node_id", JsonValue::num_u64(nid as u64)),
                    field("tag", JsonValue::str(tag)),
                    field("text", JsonValue::str(text)),
                    field("rect", rect),
                    field("href", resolved_href(session, nid)),
                ])
            })
            .collect();
        Ok(JsonValue::Object(vec![
            field("generation", JsonValue::num_u64(generation)),
            field("selector", JsonValue::str(selector)),
            field("count", JsonValue::num_u64(elements.len() as u64)),
            field("elements", JsonValue::arr(elements)),
            field("tab_id", JsonValue::num_u64(tab.tab_id)),
        ]))
    }

    fn op_element_info(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let element_ref = opt_str(args, "element_ref")?.unwrap_or("").to_string();
        if element_ref.is_empty() {
            return Err(PoolError::invalid_argument(
                "element_info requires 'element_ref'",
            ));
        }
        let attr_name = opt_str(args, "attr")?.map(str::to_string);
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let tab = &entry.tabs[idx];
        let session = &tab.session;
        let (gen, node_id) = parse_element_ref(&element_ref)?;
        if gen != session.generation() {
            return Err(PoolError::new(
                "stale_element_reference",
                format!(
                    "element_ref generation {gen} does not match current generation {}",
                    session.generation()
                ),
            )
            .with_http_status(409)
            .with_hint("Re-run find_elements to obtain a current-generation element_ref."));
        }
        if session.doc().nodes.get(node_id).is_none() || session.doc().tag_name(node_id).is_none() {
            return Err(PoolError::new(
                "no_such_element",
                format!("node_id {node_id} not found in document"),
            )
            .with_http_status(404));
        }
        let tag = session.doc().tag_name(node_id).unwrap_or("");
        let text = truncate_chars(
            &collapse_whitespace(&session.doc().text_content(node_id)),
            2000,
        );
        let rect = find_node_rect(tab, node_id);
        let scroll_y = session.scroll_y();
        let viewport_rect = rect.map(|r| {
            rect_json(Rect {
                x: r.x,
                y: r.y - scroll_y,
                w: r.w,
                h: r.h,
            })
        });
        let attr_value = match &attr_name {
            Some(name) => session
                .doc()
                .attr(node_id, name)
                .map_or(JsonValue::Null, JsonValue::str),
            None => JsonValue::Null,
        };
        Ok(JsonValue::Object(vec![
            field("element_ref", JsonValue::str(element_ref)),
            field("node_id", JsonValue::num_u64(node_id as u64)),
            field("generation", JsonValue::num_u64(gen)),
            field("tag", JsonValue::str(tag)),
            field("text", JsonValue::str(text)),
            field("rect", rect.map_or(JsonValue::Null, rect_json)),
            field("viewport_rect", viewport_rect.unwrap_or(JsonValue::Null)),
            field("href", resolved_href(session, node_id)),
            field("attr_value", attr_value),
        ]))
    }

    fn op_links(
        &mut self,
        args: &JsonValue,
        mode_tag: Option<&str>,
    ) -> Result<JsonValue, PoolError> {
        let filter = opt_str(args, "filter")?.map(|s| s.to_ascii_lowercase());
        let limit = opt_u64(args, "limit")?.unwrap_or(200).min(1000) as usize;
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let session = &entry.tabs[idx].session;
        let mut out = Vec::new();
        for (nid, raw_href, label) in session.doc().links() {
            if out.len() >= limit {
                break;
            }
            let href = session
                .url()
                .resolve(&raw_href)
                .map(|u| u.to_url_string())
                .unwrap_or(raw_href.clone());
            if let Some(f) = &filter {
                if !f.is_empty() {
                    let text_hit = label.to_ascii_lowercase().contains(f);
                    let href_hit = href.to_ascii_lowercase().contains(f);
                    if !text_hit && !href_hit {
                        continue;
                    }
                }
            }
            out.push(JsonValue::Object(vec![
                field("node_id", JsonValue::num_u64(nid as u64)),
                field("text", JsonValue::str(label)),
                field("href", JsonValue::str(href)),
            ]));
        }
        let mut entries = vec![
            field("count", JsonValue::num_u64(out.len() as u64)),
            field("links", JsonValue::arr(out)),
            field("generation", JsonValue::num_u64(session.generation())),
            field("url", JsonValue::str(session.current_url())),
        ];
        if let Some(mode) = mode_tag {
            entries.push(field("mode", JsonValue::str(mode)));
            entries.push(field("title", JsonValue::str(session.title())));
        }
        Ok(JsonValue::Object(entries))
    }

    fn op_find(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let query = opt_str(args, "query")?.unwrap_or("").to_string();
        if query.trim().is_empty() {
            return Err(PoolError::invalid_argument(
                "find requires a non-empty 'query'",
            ));
        }
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let session = &entry.tabs[idx].session;
        let scroll_y = session.scroll_y();
        let found = session.find_in_page(&query);
        let matches: Vec<JsonValue> = found
            .into_iter()
            .map(|m| {
                JsonValue::Object(vec![
                    field("text", JsonValue::str(m.text)),
                    field("rect", rect_json(m.rect)),
                    field(
                        "viewport_rect",
                        rect_json(Rect {
                            x: m.rect.x,
                            y: m.rect.y - scroll_y,
                            w: m.rect.w,
                            h: m.rect.h,
                        }),
                    ),
                ])
            })
            .collect();
        Ok(JsonValue::Object(vec![
            field("query", JsonValue::str(query)),
            field("count", JsonValue::num_u64(matches.len() as u64)),
            field("matches", JsonValue::arr(matches)),
            field("generation", JsonValue::num_u64(session.generation())),
        ]))
    }

    fn op_scroll(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let to_y = opt_f64(args, "to_y")?;
        let delta_y = opt_f64(args, "delta_y")?;
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let tab = &mut entry.tabs[idx];
        if let Some(y) = to_y {
            tab.session.scroll_to_y(y as f32);
        } else {
            tab.session.scroll_by(delta_y.unwrap_or(0.0) as f32);
        }
        Ok(JsonValue::Object(vec![
            field(
                "scroll_y",
                JsonValue::num_f64(tab.session.scroll_y() as f64),
            ),
            field(
                "content_height",
                JsonValue::num_f64(tab.session.layout().content_height as f64),
            ),
            field(
                "viewport_height",
                JsonValue::num_f64(tab.viewport_height as f64),
            ),
        ]))
    }

    fn op_zoom(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let value = opt_f64(args, "value")?;
        let default_action = if value.is_some() { "set" } else { "in" };
        let action = opt_str(args, "action")?.unwrap_or(default_action);
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let session = &mut entry.tabs[idx].session;
        let zoom = match action {
            "in" => session.zoom_in(),
            "out" => session.zoom_out(),
            "reset" => session.reset_zoom(),
            "set" => {
                let v = value.ok_or_else(|| {
                    PoolError::invalid_argument("zoom action 'set' requires 'value'")
                })?;
                session.set_zoom(v as f32)
            }
            other => {
                return Err(PoolError::invalid_argument(format!(
                    "unknown zoom action '{other}' (expected in|out|reset|set)"
                )))
            }
        };
        Ok(JsonValue::Object(vec![
            field("zoom", JsonValue::num_f64(zoom as f64)),
            field("action", JsonValue::str(action)),
        ]))
    }

    fn op_viewport(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let width = opt_f64(args, "width")?;
        let height = opt_f64(args, "height")?;
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let idx = Self::resolve_tab_index(entry, args)?;
        let tab = &mut entry.tabs[idx];
        if width.is_none() && height.is_none() {
            return Ok(JsonValue::Object(vec![
                field("width", JsonValue::num_f64(tab.viewport_width as f64)),
                field("height", JsonValue::num_f64(tab.viewport_height as f64)),
                field("changed", JsonValue::Bool(false)),
            ]));
        }
        let w = width.unwrap_or(tab.viewport_width as f64) as f32;
        let h = height.unwrap_or(tab.viewport_height as f64) as f32;
        tab.session.set_viewport_size(w, h);
        tab.viewport_width = w.clamp(120.0, 4000.0);
        tab.viewport_height = h.clamp(100.0, 4000.0);
        Ok(JsonValue::Object(vec![
            field("width", JsonValue::num_f64(tab.viewport_width as f64)),
            field("height", JsonValue::num_f64(tab.viewport_height as f64)),
            field("changed", JsonValue::Bool(true)),
        ]))
    }

    fn op_extract(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let mode = opt_str(args, "mode")?.unwrap_or("text").to_string();
        match mode.as_str() {
            "selector" => {
                let selector = opt_str(args, "selector")?.unwrap_or("").trim().to_string();
                if selector.is_empty() {
                    return Err(PoolError::invalid_argument(
                        "extract mode 'selector' requires 'selector'",
                    ));
                }
                let limit = opt_u64(args, "limit")?.unwrap_or(100).min(500) as usize;
                let sid = self.resolve_session_id(args, true)?;
                let entry = self
                    .sessions
                    .get(&sid)
                    .ok_or_else(|| Self::session_not_found(&sid))?;
                let idx = Self::resolve_tab_index(entry, args)?;
                let session = &entry.tabs[idx].session;
                let ids = selector_query(session.doc(), &selector, limit)
                    .map_err(|e| PoolError::new("invalid_selector", e).with_http_status(400))?;
                let generation = session.generation();
                let items: Vec<JsonValue> = ids
                    .into_iter()
                    .map(|nid| {
                        let mut attrs = Vec::new();
                        for key in [
                            "id", "class", "href", "src", "title", "alt", "name", "type", "role",
                        ] {
                            if let Some(val) = session.doc().attr(nid, key) {
                                attrs.push(field(key, JsonValue::str(val)));
                            }
                        }
                        JsonValue::Object(vec![
                            field(
                                "element_ref",
                                JsonValue::str(format!("e{generation}-{nid}")),
                            ),
                            field("node_id", JsonValue::num_u64(nid as u64)),
                            field(
                                "tag",
                                JsonValue::str(session.doc().tag_name(nid).unwrap_or("")),
                            ),
                            field(
                                "text",
                                JsonValue::str(truncate_chars(
                                    &collapse_whitespace(&session.doc().text_content(nid)),
                                    1000,
                                )),
                            ),
                            field("href", resolved_href(session, nid)),
                            field("attrs", JsonValue::Object(attrs)),
                        ])
                    })
                    .collect();
                Ok(JsonValue::Object(vec![
                    field("mode", JsonValue::str("selector")),
                    field("url", JsonValue::str(session.current_url())),
                    field("title", JsonValue::str(session.title())),
                    field("generation", JsonValue::num_u64(generation)),
                    field("count", JsonValue::num_u64(items.len() as u64)),
                    field("items", JsonValue::arr(items)),
                ]))
            }
            "links" => {
                let v = self.op_links(args, Some("links"))?;
                let items = v
                    .get("links")
                    .cloned()
                    .unwrap_or(JsonValue::arr(Vec::new()));
                Ok(with_field(v, "items", items))
            }
            "headings" => {
                let sid = self.resolve_session_id(args, true)?;
                let entry = self
                    .sessions
                    .get(&sid)
                    .ok_or_else(|| Self::session_not_found(&sid))?;
                let idx = Self::resolve_tab_index(entry, args)?;
                let doc = entry.tabs[idx].session.doc();
                let mut ids = Vec::new();
                collect_matching_preorder(
                    doc,
                    &|nid| {
                        if let Some(tag) = doc.tag_name(nid) {
                            matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
                        } else {
                            false
                        }
                    },
                    &mut ids,
                    usize::MAX,
                );
                let items: Vec<JsonValue> = ids
                    .into_iter()
                    .filter_map(|nid| {
                        let tag = doc.tag_name(nid)?;
                        let level = tag[1..].parse::<u64>().ok()?;
                        Some(JsonValue::Object(vec![
                            field("tag", JsonValue::str(tag)),
                            field("level", JsonValue::num_u64(level)),
                            field(
                                "text",
                                JsonValue::str(collapse_whitespace(&doc.text_content(nid))),
                            ),
                        ]))
                    })
                    .collect();
                let session = &entry.tabs[idx].session;
                Ok(JsonValue::Object(vec![
                    field("mode", JsonValue::str("headings")),
                    field("url", JsonValue::str(session.current_url())),
                    field("title", JsonValue::str(session.title())),
                    field("generation", JsonValue::num_u64(session.generation())),
                    field("count", JsonValue::num_u64(items.len() as u64)),
                    field("headings", JsonValue::arr(items.clone())),
                    field("items", JsonValue::arr(items)),
                ]))
            }
            "outline" => {
                let max_chars = opt_u64(args, "max_chars")?.unwrap_or(8000).min(50_000) as usize;
                let sid = self.resolve_session_id(args, true)?;
                let entry = self
                    .sessions
                    .get(&sid)
                    .ok_or_else(|| Self::session_not_found(&sid))?;
                let idx = Self::resolve_tab_index(entry, args)?;
                let session = &entry.tabs[idx].session;
                Ok(JsonValue::Object(vec![
                    field("mode", JsonValue::str("outline")),
                    field("url", JsonValue::str(session.current_url())),
                    field("title", JsonValue::str(session.title())),
                    field("generation", JsonValue::num_u64(session.generation())),
                    field(
                        "text",
                        JsonValue::str(session.doc().to_outline_text(max_chars)),
                    ),
                ]))
            }
            "text" => {
                let max_chars = opt_u64(args, "max_chars")?.unwrap_or(8000).min(50_000) as usize;
                let sid = self.resolve_session_id(args, true)?;
                let entry = self
                    .sessions
                    .get(&sid)
                    .ok_or_else(|| Self::session_not_found(&sid))?;
                let idx = Self::resolve_tab_index(entry, args)?;
                let session = &entry.tabs[idx].session;
                let doc = session.doc();
                let full = collapse_whitespace(&doc.text_content(doc.body()));
                let truncated = full.chars().count() > max_chars;
                Ok(JsonValue::Object(vec![
                    field("mode", JsonValue::str("text")),
                    field("url", JsonValue::str(session.current_url())),
                    field("title", JsonValue::str(session.title())),
                    field("generation", JsonValue::num_u64(session.generation())),
                    field("text", JsonValue::str(truncate_chars(&full, max_chars))),
                    field("truncated", JsonValue::Bool(truncated)),
                ]))
            }
            other => Err(PoolError::invalid_argument(format!(
                "unsupported extract mode '{other}' (expected selector|links|headings|outline|text)"
            ))),
        }
    }

    fn op_wait(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let time_ms = opt_u64(args, "time_ms")?.unwrap_or(500).min(10_000);
        let text = opt_str(args, "text")?.map(str::to_string);
        let url_contains = opt_str(args, "url_contains")?.map(str::to_string);
        let sid = self.resolve_session_id(args, true)?;
        let start = Instant::now();
        let timeout_dur = Duration::from_millis(time_ms);

        let satisfied_now = |entry: &SessionEntry| -> bool {
            let session = &entry.tabs[entry.active_tab.min(entry.tabs.len() - 1)].session;
            let tab_id_opt = opt_u64(args, "tab_id").ok().flatten();
            let tab = match tab_id_opt {
                Some(tid) => entry
                    .tabs
                    .iter()
                    .find(|t| t.tab_id == tid)
                    .unwrap_or(&entry.tabs[entry.active_tab.min(entry.tabs.len() - 1)]),
                None => &entry.tabs[entry.active_tab.min(entry.tabs.len() - 1)],
            };
            let s = &tab.session;
            let text_ok = match &text {
                Some(t) => {
                    collapse_whitespace(&s.doc().text_content(s.doc().body())).contains(t.as_str())
                }
                None => true,
            };
            let url_ok = match &url_contains {
                Some(u) => s.current_url().contains(u.as_str()),
                None => true,
            };
            let _ = session;
            text_ok && url_ok
        };

        loop {
            let (satisfied, url, title) = {
                let entry = self
                    .sessions
                    .get(&sid)
                    .ok_or_else(|| Self::session_not_found(&sid))?;
                let ok = if text.is_none() && url_contains.is_none() {
                    start.elapsed() >= timeout_dur
                } else {
                    satisfied_now(entry)
                };
                let tab = &entry.tabs[entry.active_tab.min(entry.tabs.len() - 1)];
                (
                    ok,
                    tab.session.current_url().to_string(),
                    tab.session.title().to_string(),
                )
            };
            let elapsed_ms = start.elapsed().as_millis() as u64;
            if satisfied || elapsed_ms >= time_ms {
                return Ok(JsonValue::Object(vec![
                    field("satisfied", JsonValue::Bool(satisfied)),
                    field("waited_ms", JsonValue::num_u64(elapsed_ms)),
                    field("url", JsonValue::str(url)),
                    field("title", JsonValue::str(title)),
                ]));
            }
            let remaining_ms = time_ms.saturating_sub(elapsed_ms);
            let sleep_ms = if text.is_none() && url_contains.is_none() {
                remaining_ms.min(50)
            } else {
                remaining_ms.min(100)
            };
            thread::sleep(Duration::from_millis(sleep_ms.max(1)));
        }
    }

    fn op_batch(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let steps = args
            .get("steps")
            .and_then(JsonValue::as_array)
            .ok_or_else(|| PoolError::invalid_argument("batch requires 'steps' array"))?;
        if steps.is_empty() {
            return Err(PoolError::invalid_argument(
                "batch 'steps' must contain at least 1 step",
            ));
        }
        if steps.len() > MAX_BATCH_STEPS {
            return Err(PoolError::new(
                "batch_limit_exceeded",
                format!(
                    "batch has {} steps, exceeding MAX_BATCH_STEPS={MAX_BATCH_STEPS}",
                    steps.len()
                ),
            )
            .with_http_status(400));
        }
        // Validate every step shape up front so malformed/nested batches execute nothing.
        for (i, step) in steps.iter().enumerate() {
            if !step.is_object() {
                return Err(PoolError::invalid_argument(format!(
                    "batch step {i} must be a JSON object"
                )));
            }
            let op_name = step
                .get("op")
                .and_then(JsonValue::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    PoolError::invalid_argument(format!(
                        "batch step {i} requires non-empty string 'op'"
                    ))
                })?;
            if op_name == "batch" {
                return Err(PoolError::invalid_argument(
                    "nested 'batch' steps are not allowed",
                ));
            }
            if let Some(step_args) = step.get("args") {
                if !step_args.is_null() && !step_args.is_object() {
                    return Err(PoolError::invalid_argument(format!(
                        "batch step {i} 'args' must be an object"
                    )));
                }
            }
        }

        let stop_on_error = opt_bool(args, "stop_on_error")?.unwrap_or(true);
        let outer_session_id = opt_str(args, "session_id")?.map(str::to_string);
        let outer_tab_id = args.get("tab_id").cloned().filter(|v| !v.is_null());

        let mut results = Vec::with_capacity(steps.len());
        let mut completed = 0u64;
        let mut stopped_on_error = false;
        for (index, step) in steps.iter().enumerate() {
            let step_op = step
                .get("op")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let mut merged_entries: Vec<(String, JsonValue)> = step
                .get("args")
                .and_then(JsonValue::as_object)
                .map(|obj| obj.to_vec())
                .unwrap_or_default();
            let has_session = merged_entries.iter().any(|(k, v)| {
                k == "session_id" && v.as_str().is_some_and(|s| !s.trim().is_empty())
            });
            if !has_session {
                if let Some(osid) = &outer_session_id {
                    merged_entries.push(field("session_id", JsonValue::str(osid.clone())));
                }
            }
            let has_tab = merged_entries
                .iter()
                .any(|(k, v)| k == "tab_id" && !v.is_null());
            if !has_tab {
                if let Some(otid) = &outer_tab_id {
                    // Only inherit outer tab_id into steps targeting the same session.
                    let step_sid = merged_entries
                        .iter()
                        .find(|(k, _)| k == "session_id")
                        .and_then(|(_, v)| v.as_str());
                    let inherits_session = match (&outer_session_id, step_sid) {
                        (Some(osid), Some(ssid)) => osid == ssid,
                        _ => true,
                    };
                    if inherits_session {
                        merged_entries.push(field("tab_id", otid.clone()));
                    }
                }
            }
            let merged_args = JsonValue::Object(merged_entries);
            match self.dispatch(&step_op, &merged_args) {
                Ok(value) => {
                    completed += 1;
                    results.push(JsonValue::Object(vec![
                        field("index", JsonValue::num_u64(index as u64)),
                        field("op", JsonValue::str(step_op)),
                        field("ok", JsonValue::Bool(true)),
                        field("result", value),
                    ]));
                }
                Err(err) => {
                    results.push(JsonValue::Object(vec![
                        field("index", JsonValue::num_u64(index as u64)),
                        field("op", JsonValue::str(step_op)),
                        field("ok", JsonValue::Bool(false)),
                        field("error", err.to_json()),
                    ]));
                    if stop_on_error {
                        stopped_on_error = true;
                        break;
                    }
                }
            }
        }
        Ok(JsonValue::Object(vec![
            field("completed", JsonValue::num_u64(completed)),
            field("total", JsonValue::num_u64(steps.len() as u64)),
            field("executed", JsonValue::num_u64(results.len() as u64)),
            field("stopped_on_error", JsonValue::Bool(stopped_on_error)),
            field("results", JsonValue::arr(results)),
        ]))
    }

    fn op_events(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let since_seq = opt_u64(args, "since_seq")?.unwrap_or(0);
        let limit = opt_u64(args, "limit")?.unwrap_or(100).min(500) as usize;
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let dropped_before_seq = entry
            .events
            .front()
            .map(|ev| ev.seq.saturating_sub(1))
            .unwrap_or(0);
        let events: Vec<JsonValue> = entry
            .events
            .iter()
            .filter(|ev| ev.seq > since_seq)
            .take(limit)
            .map(|ev| {
                JsonValue::Object(vec![
                    field("seq", JsonValue::num_u64(ev.seq)),
                    field("kind", JsonValue::str(&ev.kind)),
                    field("detail", JsonValue::str(&ev.detail)),
                    field("url", JsonValue::str(&ev.url)),
                    field("tab_id", JsonValue::num_u64(ev.tab_id)),
                    field("at_ms", JsonValue::num_u64(ev.at_ms)),
                    field("in_memory_only", JsonValue::Bool(true)),
                ])
            })
            .collect();
        Ok(JsonValue::Object(vec![
            field("session_id", JsonValue::str(&entry.id)),
            field("count", JsonValue::num_u64(events.len() as u64)),
            field("events", JsonValue::arr(events)),
            field("next_seq", JsonValue::num_u64(entry.next_event_seq)),
            field("dropped_before_seq", JsonValue::num_u64(dropped_before_seq)),
            field("in_memory_only", JsonValue::Bool(true)),
        ]))
    }

    fn op_handoff(&mut self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let action = opt_str(args, "action")?.unwrap_or("").trim().to_string();
        if !matches!(action.as_str(), "handoff" | "takeover" | "release") {
            return Err(PoolError::invalid_argument(
                "handoff requires action in 'handoff'|'takeover'|'release'",
            ));
        }
        let reason = match opt_str(args, "reason")? {
            Some(r) if !r.trim().is_empty() => r.trim().to_string(),
            _ => "ai_requested_handoff".to_string(),
        };
        let sid = self.resolve_session_id(args, true)?;
        let entry = self
            .sessions
            .get_mut(&sid)
            .ok_or_else(|| Self::session_not_found(&sid))?;
        let target_indices: Vec<usize> = match opt_u64(args, "tab_id")? {
            Some(_) => vec![Self::resolve_tab_index(entry, args)?],
            None => (0..entry.tabs.len()).collect(),
        };
        let mut any_changed = false;
        let mut tab_states = Vec::with_capacity(target_indices.len());
        for i in target_indices {
            let tab_id = entry.tabs[i].tab_id;
            let session = &mut entry.tabs[i].session;
            let changed = match action.as_str() {
                "handoff" if !session.owner_is_user() => {
                    session
                        .hand_off(&reason)
                        .map_err(PoolError::from_engine_message)?;
                    true
                }
                "takeover" if !session.owner_is_user() => {
                    session
                        .user_takeover()
                        .map_err(PoolError::from_engine_message)?;
                    true
                }
                "release" if session.owner_is_user() => {
                    session
                        .user_release()
                        .map_err(PoolError::from_engine_message)?;
                    true
                }
                _ => false,
            };
            any_changed = any_changed || changed;
            let control_label = session.control_label();
            tab_states.push(JsonValue::Object(vec![
                field("tab_id", JsonValue::num_u64(tab_id)),
                field("owner", JsonValue::str(control_label)),
                field("control_label", JsonValue::str(control_label)),
                field("epoch", JsonValue::num_u64(session.epoch())),
                field("changed", JsonValue::Bool(changed)),
            ]));
        }
        let active_idx = entry.active_tab.min(entry.tabs.len() - 1);
        let active_session = &entry.tabs[active_idx].session;
        let control_label = active_session.control_label();
        let epoch = active_session.epoch();
        let active_tab_id = entry.tabs[active_idx].tab_id;
        push_session_event(
            entry,
            "handoff",
            &format!("handoff action={action}"),
            active_tab_id,
        );
        Ok(JsonValue::Object(vec![
            field("action", JsonValue::str(action)),
            field("owner", JsonValue::str(control_label)),
            field("control_label", JsonValue::str(control_label)),
            field("epoch", JsonValue::num_u64(epoch)),
            field("changed", JsonValue::Bool(any_changed)),
            field("tabs", JsonValue::arr(tab_states)),
        ]))
    }
}

fn nearest_neighbor_downsample(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
) -> Vec<u8> {
    let mut out = vec![255u8; dst_w.saturating_mul(dst_h).saturating_mul(4)];
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return out;
    }
    for y in 0..dst_h {
        let sy = (y * src_h) / dst_h;
        for x in 0..dst_w {
            let sx = (x * src_w) / dst_w;
            let si = (sy * src_w + sx) * 4;
            let di = (y * dst_w + x) * 4;
            if si + 4 <= src.len() && di + 4 <= out.len() {
                out[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
    }
    out
}

fn collect_matching_preorder<F>(
    doc: &HtmlDocument,
    predicate: &F,
    out: &mut Vec<NodeId>,
    max_items: usize,
) where
    F: Fn(NodeId) -> bool,
{
    if max_items == 0 {
        return;
    }
    let mut stack = vec![doc.root];
    while let Some(cur) = stack.pop() {
        if predicate(cur) {
            out.push(cur);
            if out.len() >= max_items {
                return;
            }
        }
        if let Some(node) = doc.nodes.get(cur) {
            stack.extend(node.children.iter().rev().copied());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
}

struct CompoundSelector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, Option<String>)>,
}

struct SelectorChain {
    parts: Vec<(Option<Combinator>, CompoundSelector)>,
}

enum RawToken {
    Compound(String),
    Child,
    Space,
}

fn tokenize_group(group: &str) -> Result<Vec<RawToken>, String> {
    let mut tokens = Vec::new();
    let mut buf = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let flush = |buf: &mut String, tokens: &mut Vec<RawToken>| {
        if !buf.is_empty() {
            tokens.push(RawToken::Compound(std::mem::take(buf)));
        }
    };
    for ch in group.chars() {
        if let Some(q) = quote {
            buf.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '[' => {
                depth += 1;
                buf.push(ch);
            }
            ']' => {
                if depth == 0 {
                    return Err("unmatched ']' in selector".to_string());
                }
                depth -= 1;
                buf.push(ch);
            }
            '\'' | '"' if depth > 0 => {
                quote = Some(ch);
                buf.push(ch);
            }
            ' ' | '\t' | '\n' | '\r' if depth == 0 => {
                flush(&mut buf, &mut tokens);
                if !matches!(tokens.last(), Some(RawToken::Space) | None) {
                    tokens.push(RawToken::Space);
                }
            }
            '>' if depth == 0 => {
                flush(&mut buf, &mut tokens);
                tokens.push(RawToken::Child);
            }
            ':' if depth == 0 => {
                return Err(
                    "unsupported pseudo-class/pseudo-element ':': selector subset supports tag, *, #id, .class, [attr], [attr='v'], descendant, child '>', comma"
                        .to_string(),
                );
            }
            other => buf.push(other),
        }
    }
    if depth != 0 || quote.is_some() {
        return Err("unbalanced brackets or quotes in selector".to_string());
    }
    flush(&mut buf, &mut tokens);
    Ok(tokens)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn parse_compound(s: &str) -> Result<CompoundSelector, String> {
    if s.is_empty() {
        return Err("empty compound selector".to_string());
    }
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut tag: Option<String> = None;
    if i < bytes.len() && bytes[i] == b'*' {
        i += 1;
    } else {
        let start = i;
        while i < bytes.len() && is_ident_byte(bytes[i]) {
            i += 1;
        }
        if i > start {
            tag = Some(s[start..i].to_ascii_lowercase());
        }
    }
    let mut id = None;
    let mut classes = Vec::new();
    let mut attrs = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'.' => {
                i += 1;
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                if start == i {
                    return Err(format!("empty class name in compound selector '{s}'"));
                }
                classes.push(s[start..i].to_string());
            }
            b'#' => {
                i += 1;
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                if start == i {
                    return Err(format!("empty id in compound selector '{s}'"));
                }
                id = Some(s[start..i].to_string());
            }
            b'[' => {
                let Some(close_rel) = s[i + 1..].find(']') else {
                    return Err("unclosed '[' in compound selector".to_string());
                };
                let inner = &s[i + 1..i + 1 + close_rel];
                i = i + 1 + close_rel + 1;
                let trimmed = inner.trim();
                if trimmed.is_empty() {
                    return Err("empty [] attribute selector".to_string());
                }
                if let Some(eq) = trimmed.find('=') {
                    let name = trimmed[..eq].trim();
                    let val_raw = trimmed[eq + 1..].trim();
                    if name.is_empty() || !name.bytes().all(is_ident_byte) || val_raw.is_empty() {
                        return Err(format!("invalid attribute selector '[{trimmed}]'"));
                    }
                    let first = val_raw.as_bytes()[0];
                    let value = if first == b'"' || first == b'\'' {
                        if val_raw.len() < 2 || !val_raw.ends_with(first as char) {
                            return Err(format!(
                                "unclosed quote in attribute selector '[{trimmed}]'"
                            ));
                        }
                        val_raw[1..val_raw.len() - 1].to_string()
                    } else {
                        if val_raw.chars().any(char::is_whitespace) {
                            return Err(format!("unquoted value with whitespace in '[{trimmed}]'"));
                        }
                        val_raw.to_string()
                    };
                    attrs.push((name.to_ascii_lowercase(), Some(value)));
                } else {
                    if !trimmed.bytes().all(is_ident_byte) {
                        return Err(format!("invalid attribute name '{trimmed}'"));
                    }
                    attrs.push((trimmed.to_ascii_lowercase(), None));
                }
            }
            _ => {
                let ch = s[i..].chars().next().unwrap_or('?');
                return Err(format!(
                    "unsupported selector token '{ch}' in compound '{s}' (pseudo-selectors, sibling '+'/'~' and unsupported syntax are rejected)"
                ));
            }
        }
    }
    Ok(CompoundSelector {
        tag,
        id,
        classes,
        attrs,
    })
}

fn parse_selector_group(group: &str) -> Result<SelectorChain, String> {
    let trimmed = group.trim();
    if trimmed.is_empty() {
        return Err("empty selector group".to_string());
    }
    let tokens = tokenize_group(trimmed)?;
    let mut i = 0usize;
    while i < tokens.len() && matches!(tokens[i], RawToken::Space) {
        i += 1;
    }
    let mut parts: Vec<(Option<Combinator>, CompoundSelector)> = Vec::new();
    let mut pending_comb: Option<Combinator> = None;
    while i < tokens.len() {
        let RawToken::Compound(text) = &tokens[i] else {
            return Err("expected compound selector, found combinator".to_string());
        };
        let compound = parse_compound(text.trim())?;
        parts.push((pending_comb, compound));
        i += 1;
        if i >= tokens.len() {
            break;
        }
        let mut saw_space = false;
        while i < tokens.len() && matches!(tokens[i], RawToken::Space) {
            saw_space = true;
            i += 1;
        }
        if i >= tokens.len() {
            break;
        }
        match &tokens[i] {
            RawToken::Child => {
                i += 1;
                while i < tokens.len() && matches!(tokens[i], RawToken::Space) {
                    i += 1;
                }
                if i >= tokens.len() || !matches!(tokens[i], RawToken::Compound(_)) {
                    return Err(
                        "child combinator '>' must be followed by a compound selector".to_string(),
                    );
                }
                pending_comb = Some(Combinator::Child);
            }
            RawToken::Compound(_) if saw_space => {
                pending_comb = Some(Combinator::Descendant);
            }
            _ => return Err("unexpected combinator sequence in selector".to_string()),
        }
    }
    if parts.is_empty() {
        return Err("selector group contains no compounds".to_string());
    }
    Ok(SelectorChain { parts })
}

fn matches_compound(doc: &HtmlDocument, node_id: NodeId, comp: &CompoundSelector) -> bool {
    let Some(tag) = doc.tag_name(node_id) else {
        return false; // Document and Text nodes never match element selectors.
    };
    if let Some(want_tag) = &comp.tag {
        if !tag.eq_ignore_ascii_case(want_tag) {
            return false;
        }
    }
    if let Some(want_id) = &comp.id {
        if doc.attr(node_id, "id") != Some(want_id.as_str()) {
            return false;
        }
    }
    if !comp.classes.is_empty() {
        let class_attr = doc.attr(node_id, "class").unwrap_or("");
        for want_class in &comp.classes {
            if !class_attr.split_whitespace().any(|have| have == want_class) {
                return false;
            }
        }
    }
    for (attr_name, want_val) in &comp.attrs {
        let Some(actual) = doc.attr(node_id, attr_name) else {
            return false;
        };
        if let Some(expected) = want_val {
            if actual != expected {
                return false;
            }
        }
    }
    true
}

fn matches_chain(doc: &HtmlDocument, node_id: NodeId, chain: &SelectorChain, pos: usize) -> bool {
    if !matches_compound(doc, node_id, &chain.parts[pos].1) {
        return false;
    }
    if pos == 0 {
        return true;
    }
    match chain.parts[pos].0 {
        Some(Combinator::Child) => doc
            .parent(node_id)
            .is_some_and(|parent| matches_chain(doc, parent, chain, pos - 1)),
        Some(Combinator::Descendant) => {
            let mut cur_parent = doc.parent(node_id);
            while let Some(anc) = cur_parent {
                if matches_chain(doc, anc, chain, pos - 1) {
                    return true;
                }
                cur_parent = doc.parent(anc);
            }
            false
        }
        None => true,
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
    if max_items == 0 {
        return Ok(Vec::new());
    }
    if selector.trim().is_empty() {
        return Err("empty selector".to_string());
    }
    if selector.len() > 2048 {
        return Err("selector too long (max 2048 bytes)".to_string());
    }
    // Split top-level comma groups outside brackets/quotes.
    let mut groups = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for ch in selector.chars() {
        if let Some(q) = quote {
            current.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '[' => {
                depth += 1;
                current.push(ch);
            }
            ']' => {
                depth -= 1;
                current.push(ch);
            }
            '\'' | '"' if depth > 0 => {
                quote = Some(ch);
                current.push(ch);
            }
            ',' if depth == 0 => {
                groups.push(std::mem::take(&mut current));
            }
            other => current.push(other),
        }
    }
    groups.push(current);
    let mut chains = Vec::with_capacity(groups.len());
    for g in &groups {
        chains.push(parse_selector_group(g)?);
    }
    let mut out = Vec::new();
    collect_matching_preorder(
        doc,
        &|nid| {
            chains
                .iter()
                .any(|chain| matches_chain(doc, nid, chain, chain.parts.len() - 1))
        },
        &mut out,
        max_items,
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_subset_matches_combinators_and_order() {
        let doc = HtmlDocument::parse(
            r#"<html><body>
            <div id="top" class="box main" data-kind="outer">
              <p class="item">first</p>
              <div class="box inner"><p class="item" data-v="yes">second</p></div>
              <span id="s1" class="item">span one</span>
            </div>
            <p id="direct">outside</p>
            </body></html>"#,
        );
        assert_eq!(selector_query(&doc, "p", 10).unwrap().len(), 3);
        let element_count = (0..doc.nodes.len())
            .filter(|i| doc.tag_name(*i).is_some())
            .count();
        assert_eq!(selector_query(&doc, "*", 100).unwrap().len(), element_count);
        let child = selector_query(&doc, "div > p.item", 10).unwrap();
        assert_eq!(child.len(), 2, "direct child combinator excludes nested p");
        assert_eq!(selector_query(&doc, "#top > p.item", 10).unwrap().len(), 1);
        assert_eq!(selector_query(&doc, "#top p.item", 10).unwrap().len(), 2);
        assert_eq!(
            selector_query(&doc, "#top > span.item", 10).unwrap().len(),
            1
        );
        assert_eq!(
            selector_query(&doc, "div.box.main[data-kind='outer'] > #s1", 10)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            selector_query(&doc, "[data-v=yes]", 10).unwrap(),
            selector_query(&doc, "[data-v='yes']", 10).unwrap()
        );
        assert_eq!(selector_query(&doc, "[data-v='yes']", 10).unwrap().len(), 1);
        // Document order + dedup across comma groups, plus max_items truncation.
        let both = selector_query(&doc, "p, .item", 10).unwrap();
        let mut sorted = both.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(both, sorted, "comma group union deduplicated in pre-order");
        assert_eq!(selector_query(&doc, "p", 2).unwrap().len(), 2);
        assert!(selector_query(&doc, "p", 0).unwrap().is_empty());
    }

    #[test]
    fn css_subset_rejects_pseudo_and_invalid_syntax() {
        let doc = HtmlDocument::parse("<html><body><p>a</p><div><p>b</p></div></body></html>");
        for bad in [
            "p:first-child",
            "p:last-child",
            "p:nth-child(2)",
            "a:hover",
            "div::before",
            ":root",
            "div >",
            "> div",
            "div + p",
            "div ~ p",
            "div,,p",
            "[unclosed",
            "p.foo-bar:has(div)",
        ] {
            assert!(
                selector_query(&doc, bad, 10).is_err(),
                "expected Err for '{bad}'"
            );
        }
    }

    #[test]
    fn element_ref_parser_strict() {
        assert_eq!(parse_element_ref("e12-34").unwrap(), (12, 34));
        assert!(parse_element_ref("x1-2").is_err());
        assert!(parse_element_ref("e1").is_err());
        assert!(parse_element_ref("e-3").is_err());
        assert!(parse_element_ref("e1-a").is_err());
    }
}
