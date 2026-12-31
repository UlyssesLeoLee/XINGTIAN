use crate::headless_json::{field, JsonValue};

pub const MAX_SESSIONS: usize = 64;
pub const MAX_TABS_PER_SESSION: usize = 16;
pub const MAX_BATCH_STEPS: usize = 32;
pub const MAX_EVENTS_PER_SESSION: usize = 500;
pub const DEFAULT_VIEWPORT_WIDTH: f32 = 1280.0;
pub const DEFAULT_VIEWPORT_HEIGHT: f32 = 800.0;
/// Kept for capability compatibility and TCP handler compatibility. Per-session
/// lock scoping replaces the old single-worker command queue timeout.
pub const COMMAND_TIMEOUT_SECS: u64 = 30;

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
        field("form_text_value_model", JsonValue::Bool(true)),
        field("form_value_max_bytes", JsonValue::num_u64(65536)),
        field("form_password_mask", JsonValue::str("********")),
        field("form_fill_semantics", JsonValue::str("fill replaces live value; type appends; input_value returns real live value")),
        field("form_js_events_dispatched", JsonValue::Bool(false)),
        field("form_action_post_supported", JsonValue::Bool(false)),
        field("file_upload_supported", JsonValue::Bool(false)),
        field("image_rendering_supported", JsonValue::Bool(false)),
        field("unsupported_tools", JsonValue::arr(vec![
            field_json_tool("browser_evaluate", "No JavaScript engine in native core."),
            field_json_tool("browser_press_key", "Synthetic keyboard key events are not emulated; use browser_type for text append."),
            field_json_tool("browser_select_option", "Use browser_fill with an existing option value on <select>; standalone select_option tool is not exposed."),
        ])),
        field("selector_subset", JsonValue::str("tag, *, #id, .class, [attr], [attr='v'], compound, descendant ' ', child '>', comma groups; unsupported pseudo-selectors rejected explicitly")),
        field("operations", JsonValue::arr(CANONICAL_OPS.iter().map(|op| JsonValue::str(*op)).collect())),
        field("concurrency_model", JsonValue::str("per_session_parallel")),
        field(
            "plugin_model",
            JsonValue::str("static_builtin_trait_object_registry_pure_std_no_dynamic_lib_loading"),
        ),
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
    "fill",
    "type",
    "input_value",
];
