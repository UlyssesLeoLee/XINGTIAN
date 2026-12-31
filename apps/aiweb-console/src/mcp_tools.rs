//! MCP tool catalog (JSON Schemas, annotations, outputSchemas), resources,
//! prompts, server instructions and `PoolMcpExecutor` bridging to `HeadlessPool`.

use crate::headless_json::{field, JsonValue};
use crate::headless_pool::{capabilities_document, HeadlessPool, PoolError};
use crate::mcp_protocol::McpExecutor;

pub const SERVER_NAME: &str = "aiweb-native";
pub const SERVER_VERSION: &str = "0.1.0";
pub const LATEST_PROTOCOL_VERSION: &str = "2026-07-28";
pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-11-25";
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    "2026-07-28",
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

const MAX_TEXT_PREVIEW_CHARS: usize = 60_000;

pub const HONESTY_BOUNDARY_TEXT: &str = "aiweb-native honesty boundary:\n\
- Pure-std self-developed HTML/CSS subset layout and software rasterizer; NOT Chromium/WebKit compatible.\n\
- NO JavaScript engine: browser_evaluate does not exist and never executes script.\n\
- NO writable DOM input value model: browser_fill/browser_type and key/option emulation are not offered.\n\
- NO HTTPS/TLS: https:// URLs are refused before socket creation and never downgrade to plaintext silently.\n\
- NO WebSocket support.\n\
- Default egress policy is LoopbackOnly: loopback http:// plus local file:// and about: pages only.\n\
- Sessions, cookies, refs and events live in process memory only and are lost on restart; event history is NOT durable audit evidence.\n\
- Handoff/epoch fencing is an in-process semantic model, not an OS input lock, privilege boundary or OS sandbox.\n\
- This server is not a security acceptance artifact and not a penetration-test sign-off.\n";

pub fn server_instructions() -> &'static str {
    "aiweb native pure-std HTML/CSS subset engine (not Chromium-compatible). Core loop: browser_navigate -> browser_snapshot (@N refs) -> browser_click(ref='@N') or browser_extract. Always snapshot before clicking and re-snapshot after navigation or DOM changes; stale @refs fail with stale_snapshot. Use element_ref ('e<gen>-<node_id>') when referring to element_info/find_elements output. Honesty boundary: no JavaScript (browser_evaluate is intentionally absent), no DOM input-value typing (browser_fill/browser_type absent), no https:// (refused before connect), no WebSocket; outbound HTTP is LoopbackOnly plus local file:// and about:. Cookies, sessions and events are process-memory only (lost on restart, NOT durable audit evidence). Use browser_batch (1..=32 non-nested steps) to reduce LLM round-trips, browser_handoff for in-process human control handoff (semantic model, not an OS lock), and browser_capabilities for exact capability flags. Tool failures return CallToolResult isError:true with code/message/hint."
}

fn string_prop(description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("string")),
        field("description", JsonValue::str(description)),
    ])
}

fn int_prop(description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("integer")),
        field("description", JsonValue::str(description)),
    ])
}

fn num_prop(description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("number")),
        field("description", JsonValue::str(description)),
    ])
}

fn bool_prop(description: &str, default: bool) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("boolean")),
        field("description", JsonValue::str(description)),
        field("default", JsonValue::Bool(default)),
    ])
}

fn enum_prop(values: &[&str], description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("string")),
        field(
            "enum",
            JsonValue::arr(values.iter().map(|v| JsonValue::str(*v)).collect()),
        ),
        field("description", JsonValue::str(description)),
    ])
}

fn common_props() -> Vec<(String, JsonValue)> {
    vec![
        (
            "session_id".to_string(),
            string_prop(
                "Session id (optional; omitted or empty uses auto-created 'default' session).",
            ),
        ),
        (
            "tab_id".to_string(),
            JsonValue::obj(vec![
                field(
                    "anyOf",
                    JsonValue::arr(vec![
                        JsonValue::obj(vec![
                            field("type", JsonValue::str("integer")),
                            field("minimum", JsonValue::num_u64(1)),
                        ]),
                        string_prop("String-encoded tab id."),
                    ]),
                ),
                field(
                    "description",
                    JsonValue::str(
                        "Tab id (u64 integer or string); omitted uses the session active tab.",
                    ),
                ),
            ]),
        ),
    ]
}

fn with_common(mut extra: Vec<(String, JsonValue)>) -> Vec<(String, JsonValue)> {
    let mut props = common_props();
    props.append(&mut extra);
    props
}

struct ToolSpec<'a> {
    name: &'a str,
    title: &'a str,
    description: &'a str,
    props: Vec<(String, JsonValue)>,
    required: &'a [&'a str],
    read_only: bool,
    destructive: bool,
    idempotent: bool,
}

fn make_tool(spec: ToolSpec<'_>) -> JsonValue {
    let required = spec.required.iter().map(|r| JsonValue::str(*r)).collect();
    JsonValue::obj(vec![
        field("name", JsonValue::str(spec.name)),
        field("title", JsonValue::str(spec.title)),
        field("description", JsonValue::str(spec.description)),
        field(
            "inputSchema",
            JsonValue::obj(vec![
                field("type", JsonValue::str("object")),
                field("properties", JsonValue::obj(spec.props)),
                field("required", JsonValue::arr(required)),
                field("additionalProperties", JsonValue::Bool(false)),
            ]),
        ),
        field(
            "outputSchema",
            JsonValue::obj(vec![
                field("type", JsonValue::str("object")),
                field(
                    "description",
                    JsonValue::str("Structured tool result object (see content text and tool description for fields)."),
                ),
                field("additionalProperties", JsonValue::Bool(true)),
            ]),
        ),
        field(
            "annotations",
            JsonValue::obj(vec![
                field("title", JsonValue::str(spec.title)),
                field("readOnlyHint", JsonValue::Bool(spec.read_only)),
                field("destructiveHint", JsonValue::Bool(spec.destructive)),
                field("idempotentHint", JsonValue::Bool(spec.idempotent)),
                field("openWorldHint", JsonValue::Bool(false)),
            ]),
        ),
    ])
}

/// Fixed-order 28-tool catalog. Never advertises JS evaluation or DOM input typing.
pub fn tool_definitions() -> Vec<JsonValue> {
    let specs = vec![
        ToolSpec {
            name: "browser_session_create",
            title: "Create browser session",
            description: "Create an in-memory browser session (optional initial_url and viewport). Target URLs follow LoopbackOnly egress policy (loopback http, local file://, about:; https:// refused before socket connect).",
            props: vec![
                ("label".into(), string_prop("Optional human-readable session label.")),
                ("viewport_width".into(), num_prop("Initial viewport width in CSS pixels.")),
                ("viewport_height".into(), num_prop("Initial viewport height in CSS pixels.")),
                ("initial_url".into(), string_prop("Optional initial URL under LoopbackOnly policy.")),
            ],
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_session_list",
            title: "List browser sessions",
            description: "List active in-memory sessions (lost when the server process exits; not durable records).",
            props: vec![],
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_session_info",
            title: "Inspect browser session",
            description: "Get metadata, tabs and active tab for a session (defaults to 'default' session).",
            props: vec![common_props().remove(0)],
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_session_close",
            title: "Close browser session",
            description: "Close and discard a session and its tabs/state. Pass session_id explicitly to avoid accidentally closing the default session.",
            props: vec![common_props().remove(0)],
            required: &[],
            read_only: false,
            destructive: true,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_tab_list",
            title: "List tabs",
            description: "List tabs in a session and identify the active tab.",
            props: vec![common_props().remove(0)],
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_tab_new",
            title: "Open tab",
            description: "Open a new tab optionally navigating to a LoopbackOnly URL; activate defaults to true.",
            props: vec![
                common_props().remove(0),
                ("url".into(), string_prop("Optional initial URL (loopback http, local file:// or about:).")),
                ("activate".into(), bool_prop("Make the new tab active.", true)),
            ],
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_tab_select",
            title: "Select active tab",
            description: "Make tab_id the active tab in its session.",
            props: vec![common_props().remove(1)],
            required: &["tab_id"],
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_tab_close",
            title: "Close tab",
            description: "Close the specified tab (or active tab when tab_id is omitted).",
            props: common_props(),
            required: &[],
            read_only: false,
            destructive: true,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_navigate",
            title: "Navigate tab",
            description: "Provide 'url' to navigate, OR 'action' ('back'|'forward'|'reload') for history/reload (at least one required). Only loopback http://, local file:// and about: are reachable (openWorldHint=false reflects default public-internet-off LoopbackOnly policy; https:// is refused before connecting). Does not execute JavaScript.",
            props: with_common(vec![
                ("url".into(), string_prop("Destination URL (mutually exclusive with action).")),
                ("action".into(), enum_prop(&["back", "forward", "reload"], "Navigation action when url is omitted.")),
            ]),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_navigate_back",
            title: "History back",
            description: "Navigate one entry back in the tab history (no JavaScript execution).",
            props: common_props(),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_navigate_forward",
            title: "History forward",
            description: "Navigate one entry forward in the tab history (no JavaScript execution).",
            props: common_props(),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_reload",
            title: "Reload page",
            description: "Reload the current URL under the same LoopbackOnly/https-refusal policy.",
            props: common_props(),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_snapshot",
            title: "Take page snapshot",
            description: "Return a text/accessibility-style snapshot with generation-checked '@N' references. Always snapshot before clicking and again after navigation; @refs from an older snapshot fail closed with stale_snapshot. Read-only with respect to page content (only updates server-side ref bookkeeping).",
            props: with_common(vec![
                ("scope".into(), enum_prop(&["viewport", "full"], "Snapshot scope (default viewport).")),
                ("max_chars".into(), int_prop("Maximum snapshot text characters to return.")),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_click",
            title: "Click element or point",
            description: "Click by exactly one target form: ref ('@1' from a fresh browser_snapshot), element_ref ('e<gen>-<node_id>'), or numeric x/y coordinates. Stale @refs return stale_snapshot (take a fresh snapshot). Performs native link/form-navigation handling only: no JavaScript, no arbitrary input-value typing, no complex widget emulation.",
            props: with_common(vec![
                ("ref".into(), string_prop("Snapshot reference such as '@1' (fresh snapshot required).")),
                ("element_ref".into(), string_prop("Generation-checked element reference 'e<gen>-<node_id>'.")),
                ("x".into(), num_prop("Viewport X coordinate (use with y).")),
                ("y".into(), num_prop("Viewport Y coordinate (use with x).")),
            ]),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_find_elements",
            title: "Find elements by selector",
            description: "Query elements using the supported CSS selector subset (tag, *, #id, .class, [attr], compound, descendant, child >, comma groups). Unsupported pseudo-selectors fail explicitly. Returns generation-checked element_ref values.",
            props: with_common(vec![
                ("selector".into(), string_prop("CSS selector in the supported subset (required).")),
                ("limit".into(), int_prop("Maximum number of matches to return.")),
            ]),
            required: &["selector"],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_element_info",
            title: "Inspect element",
            description: "Inspect tag, attributes, text/box summary of one element_ref from find_elements/extract; optionally read a single attribute.",
            props: with_common(vec![
                ("element_ref".into(), string_prop("Element reference 'e<gen>-<node_id>' (required).")),
                ("attr".into(), string_prop("Optional attribute name to read.")),
            ]),
            required: &["element_ref"],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_links",
            title: "List links",
            description: "List hyperlinks and their resolved hrefs/text from the current page, optionally filtered and limited. LoopbackOnly policy applies before following links.",
            props: with_common(vec![
                ("filter".into(), string_prop("Optional case-insensitive text/href filter.")),
                ("limit".into(), int_prop("Maximum links to return.")),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_find",
            title: "Find text on page",
            description: "Search visible/rendered text for a literal query and return matching context (not a JavaScript regex or DOM script search).",
            props: with_common(vec![("query".into(), string_prop("Literal text query to find (required)."))]),
            required: &["query"],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_scroll",
            title: "Scroll viewport",
            description: "Scroll by delta_y pixels or jump to absolute to_y (clamped to document scroll bounds). Re-snapshot before using position-dependent refs/clicks.",
            props: with_common(vec![
                ("delta_y".into(), num_prop("Relative vertical scroll delta in pixels.")),
                ("to_y".into(), num_prop("Absolute target scroll offset in pixels.")),
            ]),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_zoom",
            title: "Zoom page",
            description: "Adjust native layout zoom ('in', 'out', 'reset', or 'set' with value factor/percent supported by pool). Re-snapshot after zoom before coordinate clicks.",
            props: with_common(vec![
                ("action".into(), enum_prop(&["in", "out", "reset", "set"], "Zoom action.")),
                ("value".into(), num_prop("Zoom value used when action='set'.")),
            ]),
            required: &["action"],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_resize",
            title: "Resize viewport",
            description: "Resize the tab viewport width/height in CSS pixels; values are clamped to width [120,4000] and height [100,4000].",
            props: with_common(vec![
                ("width".into(), num_prop("Viewport width, clamped to [120,4000].")),
                ("height".into(), num_prop("Viewport height, clamped to [100,4000].")),
            ]),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_extract",
            title: "Extract structured content",
            description: "Extract page content in mode 'outline' (default), 'text', 'links', 'headings', or 'selector' (selector string required when mode='selector'). Uses the CSS selector subset; does not run page JavaScript.",
            props: with_common(vec![
                ("mode".into(), enum_prop(&["selector", "links", "headings", "outline", "text"], "Extraction mode (default outline).")),
                ("selector".into(), string_prop("CSS selector, required when mode is 'selector'.")),
                ("limit".into(), int_prop("Maximum items to return.")),
                ("max_chars".into(), int_prop("Maximum text characters per item or overall extract.")),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_screenshot",
            title: "Capture screenshot",
            description: "Render a PNG screenshot. highlight_refs=true draws Set-of-Mark colored boxes/labels for '@N' elements (combine with browser_snapshot); full_page=true captures full scrollable page (bounded); max_width limits output image width. Result carries image content block plus metadata without duplicating base64 in structuredContent.",
            props: with_common(vec![
                ("highlight_refs".into(), bool_prop("Draw Set-of-Mark boxes for @N elements.", false)),
                ("full_page".into(), bool_prop("Capture full scrollable page instead of viewport.", false)),
                ("max_width".into(), int_prop("Optional maximum image width in pixels.")),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_wait_for",
            title: "Wait for text or URL",
            description: "Poll locally for up to time_ms (default 500, max 10000) until optional text appears or URL contains url_contains (or simply sleep time_ms). Pure text/URL polling: not network idle and not a JavaScript predicate. Timeout returns satisfied:false (not a crash).",
            props: with_common(vec![
                ("time_ms".into(), int_prop("Maximum wait in milliseconds (default 500, max 10000).")),
                ("text".into(), string_prop("Optional text condition to poll for.")),
                ("url_contains".into(), string_prop("Optional URL substring condition to poll for.")),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_batch",
            title: "Run batched steps",
            description: "Execute 1..=32 sequential steps [{op,args}] in one pool call to reduce LLM round-trips. Nested 'batch' steps are forbidden; stop_on_error defaults to true. Steps use canonical pool ops.",
            props: with_common(vec![
                (
                    "steps".into(),
                    JsonValue::obj(vec![
                        field("type", JsonValue::str("array")),
                        field("minItems", JsonValue::num_u64(1)),
                        field("maxItems", JsonValue::num_u64(32)),
                        field(
                            "items",
                            JsonValue::obj(vec![
                                field("type", JsonValue::str("object")),
                                field(
                                    "properties",
                                    JsonValue::obj(vec![
                                        field("op", string_prop("Canonical pool operation name (not batch).")),
                                        field("args", JsonValue::obj(vec![field("type", JsonValue::str("object"))])),
                                    ]),
                                ),
                                field("required", JsonValue::arr(vec![JsonValue::str("op")])),
                            ]),
                        ),
                    ]),
                ),
                ("stop_on_error".into(), bool_prop("Stop at first failed step.", true)),
            ]),
            required: &["steps"],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_events",
            title: "Read session events",
            description: "Read a bounded in-process stream of action/navigation events since_seq up to limit. Events live only in process memory and are NOT durable audit evidence.",
            props: with_common(vec![
                ("since_seq".into(), int_prop("Return events with sequence > since_seq.")),
                ("limit".into(), int_prop("Maximum events to return (bounded by pool ring buffer).")),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_handoff",
            title: "Human control handoff",
            description: "Perform 'handoff' (yield to human), 'takeover' (request control back), or 'release' with epoch fencing. This is an in-process ownership/epoch semantic model: it does NOT lock real OS mouse/keyboard input, grant OS privileges, or provide a sandbox boundary.",
            props: with_common(vec![
                ("action".into(), enum_prop(&["handoff", "takeover", "release"], "Handoff action (required).")),
                ("reason".into(), string_prop("Optional human-readable reason.")),
            ]),
            required: &["action"],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_capabilities",
            title: "Engine capabilities",
            description: "Return exact engine capabilities, limits and explicitly unsupported features (no JS, no TLS, no WebSocket, LoopbackOnly egress, in-memory-only state, non-Chromium compatibility).",
            props: vec![],
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
    ];
    specs.into_iter().map(make_tool).collect()
}

/// Maps only advertised tools to canonical pool ops.
pub fn tool_name_to_op(name: &str) -> Option<&'static str> {
    Some(match name {
        "browser_session_create" => "session_create",
        "browser_session_list" => "session_list",
        "browser_session_info" => "session_info",
        "browser_session_close" => "session_close",
        "browser_tab_list" => "tab_list",
        "browser_tab_new" => "tab_new",
        "browser_tab_select" => "tab_select",
        "browser_tab_close" => "tab_close",
        "browser_navigate" => "navigate",
        "browser_navigate_back" => "back",
        "browser_navigate_forward" => "forward",
        "browser_reload" => "reload",
        "browser_snapshot" => "snapshot",
        "browser_click" => "click",
        "browser_find_elements" => "find_elements",
        "browser_element_info" => "element_info",
        "browser_links" => "links",
        "browser_find" => "find",
        "browser_scroll" => "scroll",
        "browser_zoom" => "zoom",
        "browser_resize" => "viewport",
        "browser_extract" => "extract",
        "browser_screenshot" => "screenshot",
        "browser_wait_for" => "wait",
        "browser_batch" => "batch",
        "browser_events" => "events",
        "browser_handoff" => "handoff",
        "browser_capabilities" => "capabilities",
        _ => return None,
    })
}

pub fn resource_definitions() -> Vec<JsonValue> {
    vec![
        JsonValue::obj(vec![
            field("uri", JsonValue::str("aiweb://capabilities")),
            field("name", JsonValue::str("engine-capabilities")),
            field("title", JsonValue::str("Engine capabilities and limitations")),
            field("description", JsonValue::str("Machine-readable native engine capabilities, limits and unsupported feature flags.")),
            field("mimeType", JsonValue::str("application/json")),
        ]),
        JsonValue::obj(vec![
            field("uri", JsonValue::str("aiweb://sessions")),
            field("name", JsonValue::str("active-sessions")),
            field("title", JsonValue::str("Active in-memory sessions")),
            field("description", JsonValue::str("Current in-memory session summary (restart-lost, not durable state).")),
            field("mimeType", JsonValue::str("application/json")),
        ]),
        JsonValue::obj(vec![
            field("uri", JsonValue::str("aiweb://boundary")),
            field("name", JsonValue::str("honesty-boundary")),
            field("title", JsonValue::str("Engine honesty and security boundary")),
            field("description", JsonValue::str("Plain-text statement of no-JS/no-TLS/LoopbackOnly/in-memory-only and non-Chromium boundaries.")),
            field("mimeType", JsonValue::str("text/plain")),
        ]),
    ]
}

pub fn resource_template_definitions() -> Vec<JsonValue> {
    vec![JsonValue::obj(vec![
        field(
            "uriTemplate",
            JsonValue::str("aiweb://session/{session_id}/info"),
        ),
        field("name", JsonValue::str("session-info")),
        field("title", JsonValue::str("Session info by id")),
        field(
            "description",
            JsonValue::str("Live session metadata and tab summary for a specific session id."),
        ),
        field("mimeType", JsonValue::str("application/json")),
    ])]
}

fn resource_contents(uri: &str, mime: &str, text: String) -> JsonValue {
    JsonValue::obj(vec![field(
        "contents",
        JsonValue::arr(vec![JsonValue::obj(vec![
            field("uri", JsonValue::str(uri)),
            field("mimeType", JsonValue::str(mime)),
            field("text", JsonValue::str(text)),
        ])]),
    )])
}

/// Static resource fallback used when the executor does not own a pool.
pub fn read_resource_static_fallback(uri: &str) -> Result<JsonValue, PoolError> {
    match uri {
        "aiweb://capabilities" => Ok(resource_contents(
            uri,
            "application/json",
            capabilities_document().to_json_string(),
        )),
        "aiweb://boundary" => Ok(resource_contents(uri, "text/plain", HONESTY_BOUNDARY_TEXT.to_string())),
        _ => Err(PoolError::new("not_found", format!("unknown MCP resource URI: {uri}"))
            .with_hint("Use resources/list or resources/templates/list to discover supported aiweb:// URIs.")),
    }
}

pub fn read_resource(pool: &HeadlessPool, uri: &str) -> Result<JsonValue, PoolError> {
    if uri == "aiweb://capabilities" || uri == "aiweb://boundary" {
        return read_resource_static_fallback(uri);
    }
    if uri == "aiweb://sessions" {
        let val = pool.execute("session_list", &JsonValue::obj(Vec::new()))?;
        return Ok(resource_contents(
            uri,
            "application/json",
            val.to_json_string(),
        ));
    }
    if let Some(rest) = uri.strip_prefix("aiweb://session/") {
        if let Some(session_id) = rest.strip_suffix("/info") {
            if !session_id.is_empty() && !session_id.contains('/') {
                let args = JsonValue::obj(vec![field("session_id", JsonValue::str(session_id))]);
                let val = pool.execute("session_info", &args)?;
                return Ok(resource_contents(
                    uri,
                    "application/json",
                    val.to_json_string(),
                ));
            }
        }
    }
    Err(
        PoolError::new("not_found", format!("unknown MCP resource URI: {uri}")).with_hint(
            "Use resources/list or resources/templates/list to discover supported aiweb:// URIs.",
        ),
    )
}

pub fn prompt_definitions() -> Vec<JsonValue> {
    vec![
        JsonValue::obj(vec![
            field("name", JsonValue::str("browse_and_extract")),
            field("title", JsonValue::str("Navigate and extract honestly")),
            field("description", JsonValue::str("Loopback-safe navigation, fresh snapshot @N refs, and structured extraction workflow.")),
            field(
                "arguments",
                JsonValue::arr(vec![
                    JsonValue::obj(vec![
                        field("name", JsonValue::str("url")),
                        field("description", JsonValue::str("Target URL (loopback http://, local file:// or about:; https:// unsupported).")),
                        field("required", JsonValue::Bool(true)),
                    ]),
                    JsonValue::obj(vec![
                        field("name", JsonValue::str("goal")),
                        field("description", JsonValue::str("Optional extraction goal.")),
                        field("required", JsonValue::Bool(false)),
                    ]),
                ]),
            ),
        ]),
        JsonValue::obj(vec![
            field("name", JsonValue::str("ref_safe_browsing_workflow")),
            field("title", JsonValue::str("Reference-safe browsing workflow")),
            field("description", JsonValue::str("How to avoid stale @N refs, handle errors, and batch deterministic steps.")),
            field("arguments", JsonValue::arr(vec![])),
        ]),
        JsonValue::obj(vec![
            field("name", JsonValue::str("human_handoff_workflow")),
            field("title", JsonValue::str("Human handoff workflow")),
            field("description", JsonValue::str("How to hand control to a human and resume with epoch fencing and fresh snapshots.")),
            field("arguments", JsonValue::arr(vec![])),
        ]),
    ]
}

fn user_prompt_result(description: &str, text: String) -> JsonValue {
    JsonValue::obj(vec![
        field("description", JsonValue::str(description)),
        field(
            "messages",
            JsonValue::arr(vec![JsonValue::obj(vec![
                field("role", JsonValue::str("user")),
                field(
                    "content",
                    JsonValue::obj(vec![
                        field("type", JsonValue::str("text")),
                        field("text", JsonValue::str(text)),
                    ]),
                ),
            ])]),
        ),
    ])
}

pub fn get_prompt(name: &str, arguments: &JsonValue) -> Result<JsonValue, PoolError> {
    if !arguments.is_null() && !arguments.is_object() {
        return Err(PoolError::invalid_argument(
            "prompt arguments must be a JSON object",
        ));
    }
    let empty = JsonValue::obj(Vec::new());
    let args = if arguments.is_null() {
        &empty
    } else {
        arguments
    };
    match name {
        "browse_and_extract" => {
            let url = args
                .get("url")
                .and_then(JsonValue::as_str)
                .filter(|u| !u.trim().is_empty())
                .ok_or_else(|| PoolError::invalid_argument("browse_and_extract requires non-empty argument 'url'"))?;
            let goal = args.get("goal").and_then(JsonValue::as_str).unwrap_or("extract the main page outline and relevant facts");
            let text = format!(
                "Goal: {goal}\nTarget URL: {url}\n\nUse this native-engine workflow:\n\
1. Call browser_navigate with url=\"{url}\" (loopback http://, local file:// or about: only; https:// is refused before connect and must never be downgraded silently). Optionally check browser_capabilities first.\n\
2. Call browser_snapshot immediately after navigation and read the '@N' references and page outline. Never assume refs across navigations.\n\
3. Use browser_extract (outline/text/links/headings, or selector in the documented CSS subset) to collect structured facts; use browser_links or browser_find as needed.\n\
4. If a link click is needed, pass ref='@N' from the latest snapshot to browser_click, then call browser_snapshot AGAIN before any next click. If you receive stale_snapshot, take a fresh snapshot and retry with a new ref.\n\
5. Honesty boundary: this engine has NO JavaScript (never call browser_evaluate), no writable input model (browser_fill/browser_type unavailable), and loopback-only egress. Cookies/sessions/events are in-memory and not durable audit evidence. Batch deterministic non-nested steps with browser_batch (max 32) only when intermediate refs are not needed."
            );
            Ok(user_prompt_result("Navigate and extract without JS or stale refs", text))
        }
        "ref_safe_browsing_workflow" => Ok(user_prompt_result(
            "Reference-safe native browsing loop",
            "Follow this ref-safe loop on aiweb-native:\n\
1. browser_navigate(url=...) with a loopback http:// or local file:// URL (no https, no JS).\n\
2. browser_snapshot -> choose a fresh '@N' ref. Every click invalidates assumptions about the old page: after browser_click or navigation always call browser_snapshot again before the next ref click.\n\
3. On error code stale_snapshot or stale_element_reference, do not reuse the ref: re-run browser_snapshot (or browser_find_elements) and rebind. On other isError:true results, read structuredContent.error.message and .hint to self-correct instead of repeating blindly.\n\
4. Prefer browser_extract/browser_links for reading data instead of many clicks. Use browser_batch (max 32 non-nested steps, stop_on_error=true) only for steps that do not depend on inspecting new snapshot refs mid-batch. Never try browser_evaluate/browser_fill/browser_type: they are intentionally unsupported.".to_string(),
        )),
        "human_handoff_workflow" => Ok(user_prompt_result(
            "Human handoff and epoch-fenced resume",
            "Human handoff workflow (in-process semantic ownership model, not an OS input lock or security sandbox):\n\
1. Before yielding, capture browser_snapshot and summarize current URL, pending goal and why human input is needed (for example an external manual review step, noting this engine cannot type arbitrary input values or run JS).\n\
2. Call browser_handoff with action='handoff' and a clear reason. Stop automated clicks/navigation while human control is active; control_owner_conflict errors mean user control or epoch fencing is active.\n\
3. When the human finishes and releases control, call browser_handoff action='takeover' (or 'release' as appropriate to the returned state), honoring epoch fencing. Do not bypass fencing errors.\n\
4. Always take a fresh browser_snapshot after resuming because the page or scroll position may have changed, then continue with browser_extract or fresh @N refs. Sessions and events are process-memory only and lost on restart.".to_string(),
        )),
        _ => Err(PoolError::invalid_argument(format!("unknown prompt name '{name}'"))
            .with_hint("Use prompts/list to discover supported prompts.")),
    }
}

/// Executor bound to a real `HeadlessPool`; used by both stdio and HTTP MCP binaries.
#[derive(Clone)]
pub struct PoolMcpExecutor(pub HeadlessPool);

impl McpExecutor for PoolMcpExecutor {
    fn execute_tool(&self, name: &str, arguments: &JsonValue) -> JsonValue {
        call_tool_via_pool(&self.0, name, arguments)
    }

    fn read_resource(&self, uri: &str) -> Result<JsonValue, PoolError> {
        read_resource(&self.0, uri)
    }

    fn get_prompt(&self, name: &str, arguments: &JsonValue) -> Result<JsonValue, PoolError> {
        get_prompt(name, arguments)
    }
}

fn text_block(text: String) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("text")),
        field("text", JsonValue::str(text)),
    ])
}

fn is_error_result(text: String, structured: JsonValue) -> JsonValue {
    JsonValue::obj(vec![
        field("content", JsonValue::arr(vec![text_block(text)])),
        field("structuredContent", structured),
        field("isError", JsonValue::Bool(true)),
    ])
}

fn unsupported_details(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "browser_evaluate" => (
            "Engine has no JavaScript engine; browser_evaluate is intentionally not exposed and never executes scripts.",
            "Use browser_extract, browser_snapshot, browser_links or browser_find_elements to read page state without JS.",
        ),
        "browser_fill" => (
            "DOM has no writable input value model; browser_fill cannot set form field values and is not exposed.",
            "Extract or inspect the form with browser_extract/browser_snapshot; if human input is required, use browser_handoff.",
        ),
        "browser_type" => (
            "DOM has no writable input value model and keyboard typing is not emulated; browser_type is not exposed.",
            "Use browser_extract/browser_snapshot to read values, or browser_handoff for human-operated input.",
        ),
        "browser_press_key" => (
            "Synthetic keyboard key events are not part of the native DOM input model; browser_press_key is not exposed.",
            "Use browser_navigate action='back'|'reload' or supported snapshot/link tools instead.",
        ),
        "browser_select_option" => (
            "Form option selection depends on a DOM input-value model that this engine does not implement; browser_select_option is not exposed.",
            "Use browser_extract to inspect available options or browser_handoff for human selection.",
        ),
        "browser_hover" => (
            "Hover pointer emulation is not exposed in the MCP tool catalog; browser_hover is unavailable.",
            "Use browser_snapshot or browser_extract to inspect visible content, or browser_click for supported native link activation.",
        ),
        "browser_drag" => (
            "Drag-and-drop pointer emulation is not implemented by the native input subset; browser_drag is unavailable.",
            "Inspect page content with browser_extract or request human handling via browser_handoff.",
        ),
        "browser_handle_dialog" => (
            "JavaScript dialogs (alert/confirm/prompt) cannot occur because the engine has no JavaScript engine; browser_handle_dialog is unavailable.",
            "No dialog handling is needed; continue with browser_snapshot or browser_navigate.",
        ),
        _ => return None,
    })
}

/// Honest `isError:true` explanation for model-hallucinated tools that we never advertise.
pub fn unsupported_tool_result(name: &str) -> Option<JsonValue> {
    let (message, hint) = unsupported_details(name)?;
    let err = PoolError::new("unsupported_operation", message)
        .with_http_status(501)
        .with_hint(hint);
    Some(is_error_result(
        err.to_json().to_json_string(),
        JsonValue::obj(vec![field("error", err.to_json())]),
    ))
}

fn object_or_value(val: &JsonValue) -> JsonValue {
    if val.is_object() {
        val.clone()
    } else {
        JsonValue::obj(vec![field("value", val.clone())])
    }
}

/// Formats a pool `Ok` value as an MCP CallToolResult (object root for structuredContent).
pub fn format_tool_success_result(tool_name: &str, val: &JsonValue) -> JsonValue {
    if tool_name == "browser_screenshot" {
        if let Some(b64) = val.get("data_base64").and_then(JsonValue::as_str) {
            let mut meta_entries: Vec<(String, JsonValue)> = val
                .as_object()
                .unwrap_or(&[])
                .iter()
                .filter(|(k, _)| k != "data_base64")
                .cloned()
                .collect();
            meta_entries.push(field("image_content_included", JsonValue::Bool(true)));
            let metadata = JsonValue::obj(meta_entries);
            return JsonValue::obj(vec![
                field(
                    "content",
                    JsonValue::arr(vec![
                        JsonValue::obj(vec![
                            field("type", JsonValue::str("image")),
                            field("data", JsonValue::str(b64)),
                            field("mimeType", JsonValue::str("image/png")),
                        ]),
                        text_block(metadata.to_json_string()),
                    ]),
                ),
                field("structuredContent", metadata),
                field("isError", JsonValue::Bool(false)),
            ]);
        }
    }

    let full_text = val.to_json_string();
    let text = if full_text.chars().count() > MAX_TEXT_PREVIEW_CHARS {
        let mut preview: String = full_text.chars().take(MAX_TEXT_PREVIEW_CHARS).collect();
        preview.push_str("\n...[text preview truncated; complete object is in structuredContent]");
        preview
    } else {
        full_text
    };
    JsonValue::obj(vec![
        field("content", JsonValue::arr(vec![text_block(text)])),
        field("structuredContent", object_or_value(val)),
        field("isError", JsonValue::Bool(false)),
    ])
}

/// Formats a pool error as MCP tool-level `isError:true` (never a JSON-RPC error).
pub fn format_tool_error_result(err: &PoolError) -> JsonValue {
    is_error_result(
        err.to_json().to_json_string(),
        JsonValue::obj(vec![field("error", err.to_json())]),
    )
}

/// Calls a pool operation via canonical mapping and wraps results per MCP rules.
pub fn call_tool_via_pool(pool: &HeadlessPool, name: &str, arguments: &JsonValue) -> JsonValue {
    if let Some(result) = unsupported_tool_result(name) {
        return result;
    }
    let Some(op) = tool_name_to_op(name) else {
        let message = format!(
            "tool_not_found: unknown or unadvertised tool '{name}'. This server exposes {} tools (see tools/list); it has no JS evaluation or DOM input typing tools.",
            tool_definitions().len()
        );
        return is_error_result(
            message.clone(),
            JsonValue::obj(vec![field(
                "error",
                PoolError::new("tool_not_found", message)
                    .with_hint("Call tools/list for the exact 28-tool catalog.")
                    .to_json(),
            )]),
        );
    };

    let mut args = match arguments {
        JsonValue::Null => Vec::new(),
        JsonValue::Object(entries) => entries.clone(),
        _ => {
            return format_tool_error_result(&PoolError::invalid_argument(
                "tool arguments must be a JSON object (or omitted/null)",
            ))
        }
    };

    if name == "browser_wait_for" {
        let has_time_ms = args.iter().any(|(k, _)| k == "time_ms");
        if !has_time_ms {
            if let Some(seconds) = args
                .iter()
                .find(|(k, _)| k == "time")
                .and_then(|(_, v)| v.as_f64())
            {
                args.retain(|(k, _)| k != "time");
                args.push(field("time_ms", JsonValue::num_f64(seconds * 1000.0)));
            }
        }
    }

    let arg_obj = JsonValue::obj(args);
    match pool.execute(op, &arg_obj) {
        Ok(val) => format_tool_success_result(name, &val),
        Err(err) => format_tool_error_result(&err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless_pool::PoolError;
    use std::collections::BTreeSet;

    #[test]
    fn catalog_has_exact_28_tools_and_valid_schemas_annotations() {
        let tools = tool_definitions();
        assert_eq!(tools.len(), 28);
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|t| t.get("name")?.as_str())
            .collect();
        let unique: BTreeSet<&&str> = names.iter().collect();
        assert_eq!(unique.len(), 28);
        assert_eq!(names[0], "browser_session_create");
        assert_eq!(names[27], "browser_capabilities");
        for forbidden in [
            "browser_evaluate",
            "browser_fill",
            "browser_type",
            "browser_press_key",
            "browser_select_option",
            "browser_hover",
            "browser_drag",
            "browser_handle_dialog",
        ] {
            assert!(
                !names.contains(&forbidden),
                "{forbidden} must not be advertised"
            );
            assert_eq!(tool_name_to_op(forbidden), None);
            let result =
                unsupported_tool_result(forbidden).expect("honest unsupported explanation");
            assert_eq!(
                result.get("isError").and_then(JsonValue::as_bool),
                Some(true)
            );
        }
        for tool in &tools {
            let schema = tool.get("inputSchema").unwrap();
            assert_eq!(
                schema.get("type").and_then(JsonValue::as_str),
                Some("object")
            );
            assert_eq!(
                schema
                    .get("additionalProperties")
                    .and_then(JsonValue::as_bool),
                Some(false)
            );
            let props = schema
                .get("properties")
                .and_then(JsonValue::as_object)
                .unwrap();
            for req in schema
                .get("required")
                .and_then(JsonValue::as_array)
                .unwrap()
            {
                let req = req.as_str().unwrap();
                assert!(
                    props.iter().any(|(k, _)| k == req),
                    "missing required property {req}"
                );
            }
            assert_eq!(
                tool.get("outputSchema")
                    .and_then(|s| s.get("type"))
                    .and_then(JsonValue::as_str),
                Some("object")
            );
            let ann = tool.get("annotations").unwrap();
            assert!(ann.get("title").and_then(JsonValue::as_str).is_some());
            for key in [
                "readOnlyHint",
                "destructiveHint",
                "idempotentHint",
                "openWorldHint",
            ] {
                assert!(ann.get(key).and_then(JsonValue::as_bool).is_some(), "{key}");
            }
        }
        assert_eq!(tool_name_to_op("browser_navigate_back"), Some("back"));
        assert_eq!(tool_name_to_op("browser_resize"), Some("viewport"));
        assert_eq!(tool_name_to_op("browser_wait_for"), Some("wait"));
        let listed_again: Vec<String> = tool_definitions()
            .iter()
            .map(|t| t.get("name").unwrap().as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            listed_again.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn screenshot_success_splits_base64_image_from_structured_metadata() {
        let val = JsonValue::obj(vec![
            field("data_base64", JsonValue::str("iVBORw0KGgo=")),
            field("width", JsonValue::num_u64(800)),
            field("height", JsonValue::num_u64(600)),
            field("sha256", JsonValue::str("abc")),
        ]);
        let out = format_tool_success_result("browser_screenshot", &val);
        assert_eq!(out.get("isError").and_then(JsonValue::as_bool), Some(false));
        let blocks = out.get("content").and_then(JsonValue::as_array).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            blocks[0].get("type").and_then(JsonValue::as_str),
            Some("image")
        );
        assert_eq!(
            blocks[0].get("mimeType").and_then(JsonValue::as_str),
            Some("image/png")
        );
        assert_eq!(
            blocks[0].get("data").and_then(JsonValue::as_str),
            Some("iVBORw0KGgo=")
        );
        assert_eq!(
            blocks[1].get("type").and_then(JsonValue::as_str),
            Some("text")
        );
        let sc = out.get("structuredContent").unwrap();
        assert!(sc.is_object());
        assert!(sc.get("data_base64").is_none());
        assert_eq!(sc.get("width").and_then(JsonValue::as_u64), Some(800));
        assert_eq!(
            sc.get("image_content_included")
                .and_then(JsonValue::as_bool),
            Some(true)
        );

        let non_obj = format_tool_success_result("browser_session_info", &JsonValue::str("ok"));
        assert!(non_obj.get("structuredContent").unwrap().is_object());
    }

    #[test]
    fn error_and_unsupported_results_are_tool_errors_with_hints() {
        let err = PoolError::new("stale_snapshot", "old ref").with_hint("take a fresh snapshot");
        let out = format_tool_error_result(&err);
        assert_eq!(out.get("isError").and_then(JsonValue::as_bool), Some(true));
        let text = out.get("content").unwrap().as_array().unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(text.contains("stale_snapshot") && text.contains("fresh snapshot"));
        assert!(out.get("structuredContent").unwrap().get("error").is_some());

        let eval = unsupported_tool_result("browser_evaluate").unwrap();
        assert_eq!(eval.get("isError").and_then(JsonValue::as_bool), Some(true));
        let eval_text = eval.get("content").unwrap().as_array().unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(eval_text.contains("JavaScript") && eval_text.contains("browser_extract"));
        let fill_text = unsupported_tool_result("browser_fill")
            .unwrap()
            .get("content")
            .unwrap()
            .as_array()
            .unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap()
            .to_string();
        assert!(fill_text.contains("input value model"));
        assert!(unsupported_tool_result("browser_totally_unknown").is_none());
    }

    #[test]
    fn call_tool_via_pool_real_pool_capabilities_and_error_paths() {
        let pool = HeadlessPool::new();
        let cap = call_tool_via_pool(&pool, "browser_capabilities", &JsonValue::Null);
        assert_eq!(cap.get("isError").and_then(JsonValue::as_bool), Some(false));
        assert_eq!(
            cap.get("structuredContent")
                .and_then(|v| v.get("javascript_supported"))
                .and_then(JsonValue::as_bool),
            Some(false)
        );

        let real_list = call_tool_via_pool(&pool, "browser_session_list", &JsonValue::obj(vec![]));
        assert_eq!(
            real_list.get("isError").and_then(JsonValue::as_bool),
            Some(false)
        );

        let real_err = call_tool_via_pool(
            &pool,
            "browser_session_info",
            &JsonValue::obj(vec![field(
                "session_id",
                JsonValue::str("s-does-not-exist"),
            )]),
        );
        assert_eq!(
            real_err.get("isError").and_then(JsonValue::as_bool),
            Some(true)
        );
        assert!(real_err
            .get("structuredContent")
            .unwrap()
            .get("error")
            .is_some());

        let unknown = call_tool_via_pool(&pool, "made_up_tool", &JsonValue::obj(vec![]));
        assert_eq!(
            unknown.get("isError").and_then(JsonValue::as_bool),
            Some(true)
        );
        assert!(unknown.get("content").unwrap().as_array().unwrap()[0]
            .get("text")
            .unwrap()
            .as_str()
            .unwrap()
            .contains("tool_not_found"));

        let bad_args = call_tool_via_pool(&pool, "browser_capabilities", &JsonValue::num_i64(7));
        assert_eq!(
            bad_args.get("isError").and_then(JsonValue::as_bool),
            Some(true)
        );
    }

    #[test]
    fn static_resources_and_prompts_work_and_unknowns_fail_cleanly() {
        let pool = HeadlessPool::new();
        for uri in ["aiweb://capabilities", "aiweb://boundary"] {
            let r = read_resource(&pool, uri).unwrap();
            assert!(r.get("contents").unwrap().as_array().unwrap()[0]
                .get("text")
                .is_some());
        }
        assert_eq!(
            read_resource(&pool, "aiweb://nope").unwrap_err().code,
            "not_found"
        );
        assert_eq!(
            read_resource_static_fallback("aiweb://nope")
                .unwrap_err()
                .code,
            "not_found"
        );
        assert_eq!(resource_definitions().len(), 3);
        assert!(!resource_template_definitions().is_empty());

        assert_eq!(prompt_definitions().len(), 3);
        let p = get_prompt(
            "browse_and_extract",
            &JsonValue::obj(vec![field("url", JsonValue::str("http://127.0.0.1:1/"))]),
        )
        .unwrap();
        let msg = p.get("messages").unwrap().as_array().unwrap()[0]
            .get("content")
            .unwrap()
            .get("text")
            .unwrap()
            .as_str()
            .unwrap();
        assert!(msg.contains("http://127.0.0.1:1/") && msg.contains("browser_snapshot"));
        for name in ["ref_safe_browsing_workflow", "human_handoff_workflow"] {
            assert!(get_prompt(name, &JsonValue::obj(vec![])).is_ok());
        }
        assert_eq!(
            get_prompt("nope", &JsonValue::obj(vec![]))
                .unwrap_err()
                .code,
            "invalid_argument"
        );
        assert!(get_prompt("browse_and_extract", &JsonValue::obj(vec![])).is_err());
    }
}
