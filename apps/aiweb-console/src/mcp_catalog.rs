//! Pure static MCP catalog data: tool JSON Schemas, annotations, outputSchemas,
//! resource/prompt definitions, static resource fallback and protocol constants.
//!
//! Leaf module by design: this module MUST NOT depend on `mcp_protocol` or
//! `mcp_tools`, so protocol state machine (`mcp_protocol`) and tool executor
//! (`mcp_tools`) can both depend on it without creating a module cycle.

use crate::headless_json::{field, JsonValue};
use crate::headless_pool::{capabilities_document, HeadlessPool, PoolError};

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

pub const HONESTY_BOUNDARY_TEXT: &str = "aiweb-native honesty boundary:\n\
- Pure-std self-developed HTML/CSS subset layout and software rasterizer; NOT Chromium/WebKit compatible.\n\
- NO JavaScript engine: browser_evaluate does not exist and never executes script.\n\
- Writable DOM text form values exist ONLY as an in-memory live value model: browser_fill replaces, browser_type appends, browser_input_value returns the real live value. Max value 64 KiB (65536 UTF-8 bytes); type=file, checkbox/radio and unknown select options are refused. Passwords are masked as fixed ******** in layout, snapshot labels and element_info text/value (only browser_input_value exposes the real value). Form input NEVER dispatches JavaScript input/change events.\n\
- NO form action POST submission, NO file upload (type=file), NO keyboard key event synthesis (browser_press_key), NO image rendering (images are not fetched or painted).\n\
- NO HTTPS/TLS: https:// URLs are refused before socket creation and never downgrade to plaintext silently.\n\
- NO WebSocket support.\n\
- Default egress policy is LoopbackOnly: loopback http:// plus local file:// and about: pages only.\n\
- Sessions, cookies, refs and events live in process memory only and are lost on restart; event history is NOT durable audit evidence.\n\
- Handoff/epoch fencing is an in-process semantic model, not an OS input lock, privilege boundary or OS sandbox.\n\
- This server is not a security acceptance artifact and not a penetration-test sign-off.\n";

pub fn server_instructions() -> &'static str {
    "aiweb native pure-std HTML/CSS subset engine (not Chromium-compatible). Core loop: browser_navigate -> browser_snapshot (@N refs) -> browser_click(ref='@N') or browser_extract. Always snapshot before clicking and re-snapshot after navigation or DOM changes; stale @refs fail with stale_snapshot. Use element_ref ('e<gen>-<node_id>') when referring to element_info/find_elements output. For text form fields on fresh refs: browser_fill REPLACES live value, browser_type APPENDS text, and browser_input_value returns the REAL live value (use input_value for password assertions because layout, snapshot labels and element_info mask passwords as ********). Form values are in-memory only (max 64 KiB; no type=file upload, no checkbox/radio text model): filling NEVER dispatches JS input/change events, NEVER submits form action POST and NEVER uploads files. Honesty boundary: no JavaScript (browser_evaluate is intentionally absent), no key-press event synthesis (browser_press_key absent), no image rendering, no https:// (refused before connect), no WebSocket; outbound HTTP is LoopbackOnly plus local file:// and about:. Cookies, sessions and events are process-memory only (lost on restart, NOT durable audit evidence). Use browser_batch (1..=32 non-nested steps) to reduce LLM round-trips, browser_handoff for in-process human control handoff (semantic model, not an OS lock), and browser_capabilities for exact capability flags. Tool failures return CallToolResult isError:true with code/message/hint."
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

/// Fixed-order 31-tool catalog. Never advertises JS evaluation or key-press event synthesis.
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
        ToolSpec {
            name: "browser_fill",
            title: "Replace form field value",
            description: "REPLACE the live value of a text form control (<input type=text/search/tel/url/email/password>, <textarea> or <select> by existing option value) using ONE of 'element_ref' (e<gen>-<node_id>), 'ref' (@N from a fresh browser_snapshot) or 'selector' (CSS subset). Contrast browser_type which APPENDS. Max 65536 UTF-8 bytes. Rejects type=file (no file upload), checkbox/radio and unknown select options with isError:true invalid_argument (400); stale refs return 409 stale_element_reference; human control returns 409 control_owner_conflict. Does NOT dispatch JS input/change events or submit forms. Password value is masked in result, layout, snapshot and element_info (use browser_input_value for the real value).",
            props: with_common(vec![
                ("element_ref".into(), string_prop("Generation-bound element_ref 'e<generation>-<node_id>' from find_elements/element_info.")),
                ("ref".into(), string_prop("Snapshot reference '@N' from the latest browser_snapshot (or an e<gen>-<node> element_ref).")),
                ("selector".into(), string_prop("CSS-subset selector for the target form control (first match).")),
                ("using".into(), string_prop("Optional locator strategy hint: 'css selector', 'ref' or 'element_ref'. Unknown strategies fail with invalid_argument.")),
                ("value".into(), string_prop("New live value that REPLACES the current value (empty string clears text fields). Max 65536 UTF-8 bytes.")),
                ("epoch".into(), int_prop("Optional handoff fencing epoch token; mismatch fails with control_owner_conflict.")),
            ]),
            required: &["value"],
            read_only: false,
            destructive: false,
            idempotent: true,
        },
        ToolSpec {
            name: "browser_type",
            title: "Append text to form field",
            description: "APPEND text to the live value of a text form control (<input type=text/search/tel/url/email/password>, <textarea> or <select> validated against options) using ONE of 'element_ref', 'ref' (@N) or 'selector'. Contrast browser_fill which REPLACES and WebDriver POST /element/{id}/value which also APPENDS. Resulting value max 65536 UTF-8 bytes. Rejects type=file, checkbox/radio and unknown select options with invalid_argument; stale refs 409 stale_element_reference; human control 409 control_owner_conflict. No key events and no JS input/change events are dispatched and forms are never submitted. Password masked in result/layout/snapshot/element_info.",
            props: with_common(vec![
                ("element_ref".into(), string_prop("Generation-bound element_ref 'e<generation>-<node_id>'.")),
                ("ref".into(), string_prop("Snapshot reference '@N' from the latest browser_snapshot.")),
                ("selector".into(), string_prop("CSS-subset selector for the target form control (first match).")),
                ("using".into(), string_prop("Optional locator strategy hint: 'css selector', 'ref' or 'element_ref'.")),
                ("value".into(), string_prop("Text to APPEND to the current live value (also accepted as 'text'). Result max 65536 UTF-8 bytes.")),
                ("epoch".into(), int_prop("Optional handoff fencing epoch token.")),
            ]),
            required: &["value"],
            read_only: false,
            destructive: false,
            idempotent: false,
        },
        ToolSpec {
            name: "browser_input_value",
            title: "Read live form field value",
            description: "Read the REAL live DOM form value for a control located by ONE of 'element_ref', 'ref' (@N) or 'selector'. Unlike element_info.text/value, layout and snapshot labels (which mask password as ********), input_value returns the actual unmasked live value even for <input type=password>, for automation assertions. Pure in-memory read; read_only=true.",
            props: with_common(vec![
                ("element_ref".into(), string_prop("Generation-bound element_ref 'e<generation>-<node_id>'.")),
                ("ref".into(), string_prop("Snapshot reference '@N' from the latest browser_snapshot.")),
                ("selector".into(), string_prop("CSS-subset selector for the target form control (first match).")),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
        },
    ];
    specs.into_iter().map(make_tool).collect()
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
5. Honesty boundary: this engine has NO JavaScript (never call browser_evaluate), loopback-only egress, no file upload (type=file refused), no form action POST submission and no image rendering. Text form values CAN be set on fresh refs with browser_fill (replaces) or browser_type (appends), read back with browser_input_value (real live value; passwords are masked as ******** elsewhere), but form input never dispatches JS input/change events. Cookies/sessions/events are in-memory and not durable audit evidence. Batch deterministic non-nested steps with browser_batch (max 32) only when intermediate refs are not needed."
            );
            Ok(user_prompt_result("Navigate and extract without JS or stale refs", text))
        }
        "ref_safe_browsing_workflow" => Ok(user_prompt_result(
            "Reference-safe native browsing loop",
            "Follow this ref-safe loop on aiweb-native:\n\
1. browser_navigate(url=...) with a loopback http:// or local file:// URL (no https, no JS).\n\
2. browser_snapshot -> choose a fresh '@N' ref. Every click invalidates assumptions about the old page: after browser_click or navigation always call browser_snapshot again before the next ref click.\n\
3. On error code stale_snapshot or stale_element_reference, do not reuse the ref: re-run browser_snapshot (or browser_find_elements) and rebind. On other isError:true results, read structuredContent.error.message and .hint to self-correct instead of repeating blindly.\n\
4. Prefer browser_extract/browser_links for reading data instead of many clicks. For text form fields, use fresh refs with browser_fill (replaces value) or browser_type (appends value) and verify with browser_input_value; note no JS input/change events fire and forms never POST. Never try browser_evaluate: JavaScript is intentionally unsupported.".to_string(),
        )),
        "human_handoff_workflow" => Ok(user_prompt_result(
            "Human handoff and epoch-fenced resume",
            "Human handoff workflow (in-process semantic ownership model, not an OS input lock or security sandbox):\n\
1. Before yielding, capture browser_snapshot and summarize current URL, pending goal and why human input is needed (for example a file upload, checkbox/radio toggle or manual review step, since text fill/type only cover text form values and never run JS or upload files).\n\
2. Call browser_handoff with action='handoff' and a clear reason. Stop automated clicks/navigation while human control is active; control_owner_conflict errors mean user control or epoch fencing is active.\n\
3. When the human finishes and releases control, call browser_handoff action='takeover' (or 'release' as appropriate to the returned state), honoring epoch fencing. Do not bypass fencing errors.\n\
4. Always take a fresh browser_snapshot after resuming because the page or scroll position may have changed, then continue with browser_extract or fresh @N refs. Sessions and events are process-memory only and lost on restart.".to_string(),
        )),
        _ => Err(PoolError::invalid_argument(format!("unknown prompt name '{name}'"))
            .with_hint("Use prompts/list to discover supported prompts.")),
    }
}
