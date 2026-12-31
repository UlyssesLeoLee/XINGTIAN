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
    open_world: bool,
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
        field("outputSchema", output_schema_for(spec.name)),
        field(
            "annotations",
            JsonValue::obj(vec![
                field("title", JsonValue::str(spec.title)),
                field("readOnlyHint", JsonValue::Bool(spec.read_only)),
                field("destructiveHint", JsonValue::Bool(spec.destructive)),
                field("idempotentHint", JsonValue::Bool(spec.idempotent)),
                field("openWorldHint", JsonValue::Bool(spec.open_world)),
            ]),
        ),
    ])
}

// ---------------------------------------------------------------------------
// outputSchema builders (describe `structuredContent` on success, i.e.
// `isError == false`). `call_tool_via_pool` puts each pool op's returned JSON
// object directly into `structuredContent` (no extra `result`/`data` wrapper),
// except `browser_screenshot` where `data_base64` is moved to the image content
// block and `image_content_included: true` is added to metadata.
//
// Error results use `isError: true` with `structuredContent.error` (MCP permits
// output validation to differ on errors), so `required` lists ONLY fields that
// are guaranteed on success. Every output schema keeps
// `additionalProperties: true` for forward-compatible additive pool fields.
// ---------------------------------------------------------------------------

fn out_string(description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("string")),
        field("description", JsonValue::str(description)),
    ])
}

fn out_int(description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("integer")),
        field("description", JsonValue::str(description)),
    ])
}

fn out_num(description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("number")),
        field("description", JsonValue::str(description)),
    ])
}

fn out_bool(description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("boolean")),
        field("description", JsonValue::str(description)),
    ])
}

fn out_nullable_string(description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field(
            "type",
            JsonValue::arr(vec![JsonValue::str("string"), JsonValue::str("null")]),
        ),
        field("description", JsonValue::str(description)),
    ])
}

fn out_array(items: JsonValue, description: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("array")),
        field("description", JsonValue::str(description)),
        field("items", items),
    ])
}

fn out_object(description: &str, props: Vec<(String, JsonValue)>, required: &[&str]) -> JsonValue {
    JsonValue::obj(vec![
        field("type", JsonValue::str("object")),
        field("description", JsonValue::str(description)),
        field("properties", JsonValue::obj(props)),
        field(
            "required",
            JsonValue::arr(required.iter().map(|r| JsonValue::str(*r)).collect()),
        ),
        field("additionalProperties", JsonValue::Bool(true)),
    ])
}

fn out_nullable_object(
    description: &str,
    props: Vec<(String, JsonValue)>,
    required: &[&str],
) -> JsonValue {
    let mut obj = out_object(description, props, required);
    if let JsonValue::Object(ref mut entries) = obj {
        for (k, v) in entries.iter_mut() {
            if k == "type" {
                *v = JsonValue::arr(vec![JsonValue::str("object"), JsonValue::str("null")]);
            }
        }
    }
    obj
}

fn rect_props() -> Vec<(String, JsonValue)> {
    vec![
        (
            "x".into(),
            out_num("Rectangle X origin in page CSS pixels."),
        ),
        (
            "y".into(),
            out_num("Rectangle Y origin in page CSS pixels."),
        ),
        ("w".into(), out_num("Rectangle width in CSS pixels.")),
        ("h".into(), out_num("Rectangle height in CSS pixels.")),
    ]
}

fn rect_schema(description: &str) -> JsonValue {
    out_object(description, rect_props(), &["x", "y", "w", "h"])
}

fn nullable_rect_schema(description: &str) -> JsonValue {
    out_nullable_object(description, rect_props(), &["x", "y", "w", "h"])
}

fn tab_summary_props() -> Vec<(String, JsonValue)> {
    vec![
        ("tab_id".into(), out_int("Numeric tab identifier.")),
        ("session_id".into(), out_string("Owning session id.")),
        ("label".into(), out_string("Tab label.")),
        ("url".into(), out_string("Current tab URL.")),
        ("title".into(), out_string("Current page title.")),
        (
            "status".into(),
            out_int("Last load HTTP/status code (0 for non-HTTP pages)."),
        ),
        (
            "active".into(),
            out_bool("Whether this is the session active tab."),
        ),
        (
            "generation".into(),
            out_int("Current DOM/snapshot generation."),
        ),
        ("zoom".into(), out_num("Current layout zoom factor.")),
        (
            "scroll_y".into(),
            out_num("Current vertical scroll offset in CSS pixels."),
        ),
        (
            "viewport_width".into(),
            out_num("Viewport width in CSS pixels."),
        ),
        (
            "viewport_height".into(),
            out_num("Viewport height in CSS pixels."),
        ),
        (
            "content_height".into(),
            out_num("Layout content height in CSS pixels."),
        ),
        (
            "back_count".into(),
            out_int("Number of back-history entries."),
        ),
        (
            "forward_count".into(),
            out_int("Number of forward-history entries."),
        ),
        (
            "can_go_back".into(),
            out_bool("Whether back history is available."),
        ),
        (
            "can_go_forward".into(),
            out_bool("Whether forward history is available."),
        ),
        (
            "link_count".into(),
            out_int("Number of links in the current page."),
        ),
        (
            "interactive_count".into(),
            out_int("Number of interactive elements in the current page."),
        ),
        (
            "epoch".into(),
            out_int("Current handoff/control fencing epoch."),
        ),
        (
            "owner".into(),
            out_string("Control owner label (e.g. 'AGENT' or human label)."),
        ),
        (
            "control_label".into(),
            out_string("Human-readable control owner label."),
        ),
    ]
}

const TAB_SUMMARY_REQUIRED: &[&str] = &[
    "tab_id",
    "session_id",
    "label",
    "url",
    "title",
    "status",
    "active",
    "generation",
    "zoom",
    "scroll_y",
    "viewport_width",
    "viewport_height",
    "content_height",
    "back_count",
    "forward_count",
    "can_go_back",
    "can_go_forward",
    "link_count",
    "interactive_count",
    "epoch",
    "owner",
    "control_label",
];

fn nav_tab_output() -> JsonValue {
    let mut props = tab_summary_props();
    props.push((
        "changed".into(),
        out_bool("Whether navigation/history action changed location or reloaded."),
    ));
    out_object(
        "structuredContent: tab summary plus 'changed' after navigation/history action (isError=false).",
        props,
        &[
            "tab_id",
            "session_id",
            "label",
            "url",
            "title",
            "status",
            "active",
            "generation",
            "zoom",
            "scroll_y",
            "viewport_width",
            "viewport_height",
            "content_height",
            "back_count",
            "forward_count",
            "can_go_back",
            "can_go_forward",
            "link_count",
            "interactive_count",
            "epoch",
            "owner",
            "control_label",
            "changed",
        ],
    )
}

fn session_summary_props() -> Vec<(String, JsonValue)> {
    vec![
        ("session_id".into(), out_string("Session identifier.")),
        ("id".into(), out_string("Alias of session_id.")),
        ("label".into(), out_string("Session label.")),
        ("active_tab_id".into(), out_int("Active tab numeric id.")),
        (
            "tab_count".into(),
            out_int("Number of open tabs in the session."),
        ),
        (
            "tabs".into(),
            out_array(
                out_object(
                    "Tab summary object.",
                    tab_summary_props(),
                    &["tab_id", "session_id", "url", "active"],
                ),
                "Summaries of all open tabs.",
            ),
        ),
        (
            "events_count".into(),
            out_int("Current number of retained in-memory events."),
        ),
        (
            "owner".into(),
            out_string("Active tab control owner label."),
        ),
        (
            "control_label".into(),
            out_string("Active tab control label."),
        ),
        ("epoch".into(), out_int("Active tab fencing epoch.")),
        (
            "in_memory_only".into(),
            out_bool("Always true: session state is process-memory only."),
        ),
        (
            "persistence_note".into(),
            out_string("Explicit statement that session state is not durable across restart."),
        ),
    ]
}

fn session_summary_output(description: &str) -> JsonValue {
    out_object(
        description,
        session_summary_props(),
        &[
            "session_id",
            "id",
            "label",
            "active_tab_id",
            "tab_count",
            "tabs",
            "events_count",
            "owner",
            "control_label",
            "epoch",
            "in_memory_only",
            "persistence_note",
        ],
    )
}

fn link_item_schema() -> JsonValue {
    out_object(
        "Hyperlink entry.",
        vec![
            (
                "node_id".into(),
                out_int("DOM node id of the link element."),
            ),
            ("text".into(), out_string("Visible link text.")),
            ("href".into(), out_string("Resolved link URL.")),
        ],
        &["node_id", "text", "href"],
    )
}

fn form_value_output(description: &str, is_write: bool) -> JsonValue {
    let value_schema = if is_write {
        out_nullable_string(
            "Display value after operation (password-masked; JSON null if not a value-bearing control).",
        )
    } else {
        out_string("Real unmasked live form value.")
    };
    let mut props = vec![
        ("value".into(), value_schema),
        (
            "masked".into(),
            out_bool(
                "Whether the returned value was password-masked (input_value always returns false).",
            ),
        ),
        (
            "node_id".into(),
            out_int("Target form control DOM node id."),
        ),
        ("generation".into(), out_int("Current DOM generation.")),
        ("tab_id".into(), out_int("Tab id containing the control.")),
    ];
    let required: &[&str] = if is_write {
        props.insert(
            0,
            (
                "mode".into(),
                out_string("Operation mode ('fill' or 'type')."),
            ),
        );
        &["mode", "value", "masked", "node_id", "generation", "tab_id"]
    } else {
        &["value", "masked", "node_id", "generation", "tab_id"]
    };
    out_object(description, props, required)
}

/// Concrete outputSchema per advertised MCP tool, dynamically attached to all
/// `tool_definitions()` entries via `make_tool`. Never a bare placeholder `{}`.
fn output_schema_for(tool_name: &str) -> JsonValue {
    let success_note = "structuredContent on success (isError=false); on tool error isError=true with structuredContent.error. additionalProperties=true allows additive fields.";
    match tool_name {
        "browser_session_create" | "browser_session_info" => {
            session_summary_output(&format!("Session summary ({success_note})"))
        }
        "browser_session_list" => out_object(
            &format!("Active session list ({success_note})"),
            vec![
                ("count".into(), out_int("Number of active sessions.")),
                (
                    "sessions".into(),
                    out_array(
                        out_object(
                            "Session summary.",
                            session_summary_props(),
                            &["session_id", "tab_count", "active_tab_id"],
                        ),
                        "Session summaries sorted by creation order.",
                    ),
                ),
                (
                    "in_memory_only".into(),
                    out_bool("Always true; sessions are not persisted."),
                ),
            ],
            &["count", "sessions", "in_memory_only"],
        ),
        "browser_session_close" => out_object(
            &format!("Closed session receipt ({success_note})"),
            vec![
                ("closed".into(), out_string("Id of the closed session.")),
                (
                    "closed_session_id".into(),
                    out_string("Id of the closed session (explicit alias)."),
                ),
                (
                    "removed_tabs".into(),
                    out_int("Number of tabs removed with the session."),
                ),
            ],
            &["closed", "closed_session_id", "removed_tabs"],
        ),
        "browser_tab_list" => out_object(
            &format!("Session tab list ({success_note})"),
            vec![
                ("session_id".into(), out_string("Session id.")),
                ("active_tab_id".into(), out_int("Active tab numeric id.")),
                ("count".into(), out_int("Number of open tabs.")),
                (
                    "tabs".into(),
                    out_array(
                        out_object(
                            "Tab summary.",
                            tab_summary_props(),
                            &["tab_id", "url", "active"],
                        ),
                        "Tab summaries in tab order.",
                    ),
                ),
            ],
            &["session_id", "active_tab_id", "count", "tabs"],
        ),
        "browser_tab_new" | "browser_tab_select" => out_object(
            &format!("Tab summary ({success_note})"),
            tab_summary_props(),
            TAB_SUMMARY_REQUIRED,
        ),
        "browser_tab_close" => out_object(
            &format!("Closed tab receipt ({success_note})"),
            vec![
                ("closed_tab_id".into(), out_int("Id of the closed tab.")),
                (
                    "active_tab_id".into(),
                    out_int("Active tab id after closing (replacement tab if last tab closed)."),
                ),
                (
                    "remaining_tabs".into(),
                    out_int("Number of tabs remaining in the session."),
                ),
                ("session_id".into(), out_string("Session id.")),
            ],
            &[
                "closed_tab_id",
                "active_tab_id",
                "remaining_tabs",
                "session_id",
            ],
        ),
        "browser_navigate"
        | "browser_navigate_back"
        | "browser_navigate_forward"
        | "browser_reload" => nav_tab_output(),
        "browser_snapshot" => out_object(
            &format!("Generation-checked page snapshot ({success_note})"),
            vec![
                ("generation".into(), out_int("Snapshot generation number.")),
                (
                    "scope".into(),
                    out_string("Snapshot scope ('viewport' or 'full')."),
                ),
                ("url".into(), out_string("Current page URL.")),
                ("title".into(), out_string("Current page title.")),
                (
                    "control".into(),
                    out_string("Control label at snapshot time."),
                ),
                ("owner".into(), out_string("Owner label at snapshot time.")),
                ("epoch".into(), out_int("Fencing epoch at snapshot time.")),
                ("tab_id".into(), out_int("Tab numeric id.")),
                ("session_id".into(), out_string("Session id.")),
                (
                    "text".into(),
                    out_string("Truncated text/outline snapshot with @N references."),
                ),
                (
                    "text_truncated".into(),
                    out_bool("Whether text summary was truncated at max_chars."),
                ),
                (
                    "refs".into(),
                    out_array(
                        out_object(
                            "Snapshot @N reference entry.",
                            vec![
                                ("ref".into(), out_string("Reference token like '@1'.")),
                                ("node_id".into(), out_int("DOM node id.")),
                                ("role".into(), out_string("Accessibility-style role.")),
                                ("label".into(), out_string("Reference label.")),
                                (
                                    "href".into(),
                                    out_nullable_string("Resolved href if link, else null."),
                                ),
                                (
                                    "rect".into(),
                                    nullable_rect_schema(
                                        "Page rectangle or null when not laid out.",
                                    ),
                                ),
                            ],
                            &["ref", "node_id", "role", "label"],
                        ),
                        "Generation-checked @N references in the snapshot.",
                    ),
                ),
            ],
            &[
                "generation",
                "scope",
                "url",
                "title",
                "control",
                "owner",
                "epoch",
                "tab_id",
                "session_id",
                "text",
                "text_truncated",
                "refs",
            ],
        ),
        "browser_click" => out_object(
            &format!("Click activation result ({success_note})"),
            vec![
                (
                    "navigated".into(),
                    out_bool("Whether click caused a navigation."),
                ),
                ("url".into(), out_string("Tab URL after click activation.")),
                (
                    "activated".into(),
                    out_string("Activated ref or element_ref (ref/element_ref click modes only)."),
                ),
                (
                    "result_kind".into(),
                    out_string("'navigated' or 'non_link_label' (ref/element_ref modes only)."),
                ),
                (
                    "target".into(),
                    out_string("Resolved click target or label (ref/element_ref modes only)."),
                ),
                (
                    "label".into(),
                    out_string("Clicked element label (ref/element_ref modes only)."),
                ),
                (
                    "href".into(),
                    out_string("Link href when element_ref click navigated via href."),
                ),
                (
                    "clicked".into(),
                    out_bool("Always true on coordinate click mode."),
                ),
                (
                    "hit".into(),
                    out_bool("Whether coordinate click hit an interactive target (xy mode only)."),
                ),
            ],
            &["navigated", "url"],
        ),
        "browser_find_elements" => out_object(
            &format!("Selector query result ({success_note})"),
            vec![
                (
                    "generation".into(),
                    out_int("DOM generation for element_ref values."),
                ),
                ("selector".into(), out_string("Query selector string.")),
                ("count".into(), out_int("Number of returned elements.")),
                (
                    "elements".into(),
                    out_array(
                        out_object(
                            "Matched element summary.",
                            vec![
                                (
                                    "element_ref".into(),
                                    out_string("Generation-checked element_ref 'e<gen>-<node>'."),
                                ),
                                ("node_id".into(), out_int("DOM node id.")),
                                ("tag".into(), out_string("Element tag name.")),
                                ("text".into(), out_string("Truncated element text.")),
                                (
                                    "rect".into(),
                                    nullable_rect_schema("Layout rectangle or null."),
                                ),
                                ("href".into(), out_nullable_string("Resolved href or null.")),
                            ],
                            &["element_ref", "node_id", "tag", "text"],
                        ),
                        "Matched elements in document order.",
                    ),
                ),
                ("tab_id".into(), out_int("Tab numeric id.")),
            ],
            &["generation", "selector", "count", "elements", "tab_id"],
        ),
        "browser_element_info" => out_object(
            &format!("Element inspection result ({success_note})"),
            vec![
                ("element_ref".into(), out_string("Inspected element_ref.")),
                ("node_id".into(), out_int("DOM node id.")),
                ("generation".into(), out_int("DOM generation.")),
                ("tag".into(), out_string("Element tag name.")),
                ("text".into(), out_string("Element text (password-masked).")),
                (
                    "value".into(),
                    out_nullable_string("Display form value (password-masked) or null."),
                ),
                (
                    "rect".into(),
                    nullable_rect_schema("Page layout rectangle or null."),
                ),
                (
                    "viewport_rect".into(),
                    nullable_rect_schema("Viewport-relative rectangle or null."),
                ),
                ("href".into(), out_nullable_string("Resolved href or null.")),
                (
                    "attr_value".into(),
                    out_nullable_string(
                        "Requested attribute value (masked for password) or null when absent/not requested.",
                    ),
                ),
            ],
            &[
                "element_ref",
                "node_id",
                "generation",
                "tag",
                "text",
                "value",
                "rect",
                "viewport_rect",
                "href",
                "attr_value",
            ],
        ),
        "browser_links" => out_object(
            &format!("Hyperlink list ({success_note})"),
            vec![
                ("count".into(), out_int("Number of links returned.")),
                (
                    "links".into(),
                    out_array(link_item_schema(), "Resolved hyperlinks."),
                ),
                ("generation".into(), out_int("DOM generation.")),
                ("url".into(), out_string("Current page URL.")),
            ],
            &["count", "links", "generation", "url"],
        ),
        "browser_find" => out_object(
            &format!("In-page text search result ({success_note})"),
            vec![
                ("query".into(), out_string("Literal search query.")),
                ("count".into(), out_int("Number of matches found.")),
                (
                    "matches".into(),
                    out_array(
                        out_object(
                            "Text match entry.",
                            vec![
                                ("text".into(), out_string("Matched text context.")),
                                ("rect".into(), rect_schema("Match page rectangle.")),
                                (
                                    "viewport_rect".into(),
                                    rect_schema("Match viewport-relative rectangle."),
                                ),
                            ],
                            &["text", "rect", "viewport_rect"],
                        ),
                        "Matching text spans.",
                    ),
                ),
                ("generation".into(), out_int("DOM generation.")),
            ],
            &["query", "count", "matches", "generation"],
        ),
        "browser_scroll" => out_object(
            &format!("Viewport scroll state ({success_note})"),
            vec![
                ("scroll_y".into(), out_num("Scroll offset after scrolling.")),
                ("content_height".into(), out_num("Document content height.")),
                ("viewport_height".into(), out_num("Viewport height.")),
            ],
            &["scroll_y", "content_height", "viewport_height"],
        ),
        "browser_zoom" => out_object(
            &format!("Zoom action result ({success_note})"),
            vec![
                ("zoom".into(), out_num("Resulting zoom factor.")),
                (
                    "action".into(),
                    out_string("Zoom action performed ('in', 'out', 'reset', 'set')."),
                ),
            ],
            &["zoom", "action"],
        ),
        "browser_resize" => out_object(
            &format!("Viewport resize result ({success_note})"),
            vec![
                (
                    "width".into(),
                    out_num("Effective viewport width after clamping to [120,4000]."),
                ),
                (
                    "height".into(),
                    out_num("Effective viewport height after clamping to [100,4000]."),
                ),
                (
                    "changed".into(),
                    out_bool("Whether a resize parameter was supplied and applied."),
                ),
            ],
            &["width", "height", "changed"],
        ),
        "browser_extract" => out_object(
            &format!(
                "Content extraction result; non-required fields depend on mode ({success_note})"
            ),
            vec![
                (
                    "mode".into(),
                    out_string(
                        "Extraction mode used ('selector', 'links', 'headings', 'outline', 'text').",
                    ),
                ),
                ("url".into(), out_string("Current page URL.")),
                ("title".into(), out_string("Current page title.")),
                ("generation".into(), out_int("DOM generation.")),
                (
                    "count".into(),
                    out_int("Item count (present in selector/links/headings modes)."),
                ),
                (
                    "text".into(),
                    out_string("Extracted text/outline (outline and text modes)."),
                ),
                (
                    "truncated".into(),
                    out_bool("Whether text was truncated (text mode)."),
                ),
                (
                    "items".into(),
                    out_array(
                        out_object(
                            "Mode-specific extraction item (selector items carry element_ref/tag/attrs; links items carry node_id/href; headings items carry tag/level).",
                            vec![("text".into(), out_string("Item text content."))],
                            &[],
                        ),
                        "Mode-specific item list (selector/links/headings modes).",
                    ),
                ),
                (
                    "links".into(),
                    out_array(link_item_schema(), "Link entries (links mode only)."),
                ),
                (
                    "headings".into(),
                    out_array(
                        out_object(
                            "Heading entry.",
                            vec![
                                ("tag".into(), out_string("Heading tag h1..h6.")),
                                ("level".into(), out_int("Heading level 1..6.")),
                                ("text".into(), out_string("Heading text.")),
                            ],
                            &["tag", "level", "text"],
                        ),
                        "Heading entries (headings mode only).",
                    ),
                ),
            ],
            &["mode", "url", "title", "generation"],
        ),
        "browser_screenshot" => out_object(
            &format!(
                "Screenshot metadata in structuredContent; PNG base64 is delivered in the image content block (not duplicated as data_base64 in structuredContent, so data_base64 is optional and never required) ({success_note})"
            ),
            vec![
                (
                    "mime_type".into(),
                    out_string("MIME type of the rendered image ('image/png')."),
                ),
                (
                    "data_base64".into(),
                    out_string(
                        "Optional base64 PNG string if returned inline; omitted from structuredContent on the normal MCP path because image bytes are in the image content block.",
                    ),
                ),
                ("width".into(), out_int("Output image width in pixels.")),
                ("height".into(), out_int("Output image height in pixels.")),
                ("bytes".into(), out_int("Encoded PNG byte length.")),
                (
                    "sha256".into(),
                    out_string("Hex SHA-256 digest of the encoded PNG bytes."),
                ),
                (
                    "scroll_y".into(),
                    out_num("Effective vertical scroll offset used for capture."),
                ),
                (
                    "full_page".into(),
                    out_bool("Whether full-page capture was requested."),
                ),
                (
                    "highlight_refs".into(),
                    out_bool("Whether Set-of-Mark ref boxes were drawn."),
                ),
                (
                    "ref_count".into(),
                    out_int("Number of reference boxes highlighted."),
                ),
                (
                    "image_content_included".into(),
                    out_bool(
                        "True when the MCP result includes the PNG as an image content block.",
                    ),
                ),
            ],
            &[
                "mime_type",
                "width",
                "height",
                "bytes",
                "sha256",
                "scroll_y",
                "full_page",
                "highlight_refs",
                "ref_count",
                "image_content_included",
            ],
        ),
        "browser_wait_for" => out_object(
            &format!("Wait condition result ({success_note})"),
            vec![
                (
                    "satisfied".into(),
                    out_bool("True if condition met, false on timeout (timeout is not an error)."),
                ),
                (
                    "waited_ms".into(),
                    out_int("Elapsed wait duration in milliseconds."),
                ),
                ("url".into(), out_string("Tab URL at end of wait.")),
                ("title".into(), out_string("Tab title at end of wait.")),
            ],
            &["satisfied", "waited_ms", "url", "title"],
        ),
        "browser_batch" => out_object(
            &format!("Batch execution summary ({success_note})"),
            vec![
                (
                    "completed".into(),
                    out_int("Number of steps that succeeded."),
                ),
                ("total".into(), out_int("Number of requested steps.")),
                (
                    "executed".into(),
                    out_int("Number of steps actually executed."),
                ),
                (
                    "stopped_on_error".into(),
                    out_bool("Whether batch stopped early on a failed step."),
                ),
                (
                    "results".into(),
                    out_array(
                        out_object(
                            "Per-step batch result (carries either 'result' on ok:true or 'error' on ok:false).",
                            vec![
                                ("index".into(), out_int("Zero-based step index.")),
                                ("op".into(), out_string("Canonical pool op name executed.")),
                                ("ok".into(), out_bool("Whether the step succeeded.")),
                            ],
                            &["index", "op", "ok"],
                        ),
                        "Executed step outcomes in order.",
                    ),
                ),
            ],
            &[
                "completed",
                "total",
                "executed",
                "stopped_on_error",
                "results",
            ],
        ),
        "browser_events" => out_object(
            &format!("Session event stream page ({success_note})"),
            vec![
                ("session_id".into(), out_string("Session id.")),
                ("count".into(), out_int("Number of returned events.")),
                (
                    "events".into(),
                    out_array(
                        out_object(
                            "In-memory session event.",
                            vec![
                                ("seq".into(), out_int("Monotonic event sequence number.")),
                                ("kind".into(), out_string("Event kind.")),
                                ("detail".into(), out_string("Human-readable event detail.")),
                                ("url".into(), out_string("Event page URL.")),
                                ("tab_id".into(), out_int("Event tab id.")),
                                (
                                    "at_ms".into(),
                                    out_int("Event timestamp in milliseconds (session clock)."),
                                ),
                                (
                                    "in_memory_only".into(),
                                    out_bool("Always true; not durable audit evidence."),
                                ),
                            ],
                            &[
                                "seq",
                                "kind",
                                "detail",
                                "url",
                                "tab_id",
                                "at_ms",
                                "in_memory_only",
                            ],
                        ),
                        "Events with seq > since_seq (bounded by limit).",
                    ),
                ),
                (
                    "next_seq".into(),
                    out_int(
                        "Next event sequence number (legacy field preserved for compatibility).",
                    ),
                ),
                (
                    "dropped_before_seq".into(),
                    out_int("Ring-buffer eviction watermark; events <= this seq were evicted."),
                ),
                (
                    "in_memory_only".into(),
                    out_bool("Always true; events live only in process memory."),
                ),
                (
                    "next_cursor".into(),
                    out_int(
                        "Optional cursor for next event page (added by pool event cursor support).",
                    ),
                ),
                (
                    "has_more".into(),
                    out_bool("Optional indicator that more events exist beyond this page."),
                ),
            ],
            &[
                "session_id",
                "count",
                "events",
                "next_seq",
                "dropped_before_seq",
                "in_memory_only",
            ],
        ),
        "browser_handoff" => out_object(
            &format!("Handoff state result ({success_note})"),
            vec![
                ("action".into(), out_string("Handoff action performed.")),
                (
                    "owner".into(),
                    out_string("Resulting active tab owner label."),
                ),
                (
                    "control_label".into(),
                    out_string("Resulting active tab control label."),
                ),
                (
                    "epoch".into(),
                    out_int("Resulting active tab fencing epoch."),
                ),
                (
                    "changed".into(),
                    out_bool("Whether ownership state changed on any targeted tab."),
                ),
                (
                    "tabs".into(),
                    out_array(
                        out_object(
                            "Per-tab handoff state.",
                            vec![
                                ("tab_id".into(), out_int("Tab numeric id.")),
                                ("owner".into(), out_string("Tab owner label.")),
                                ("control_label".into(), out_string("Tab control label.")),
                                ("epoch".into(), out_int("Tab fencing epoch.")),
                                (
                                    "changed".into(),
                                    out_bool("Whether this tab changed owner."),
                                ),
                            ],
                            &["tab_id", "owner", "control_label", "epoch", "changed"],
                        ),
                        "Targeted tabs and their post-action ownership states.",
                    ),
                ),
            ],
            &[
                "action",
                "owner",
                "control_label",
                "epoch",
                "changed",
                "tabs",
            ],
        ),
        "browser_capabilities" => out_object(
            &format!("Engine capability flags and limits ({success_note})"),
            vec![
                ("engine".into(), out_string("Engine identifier string.")),
                (
                    "headless_mode".into(),
                    out_bool("Always true for the headless engine."),
                ),
                (
                    "pure_std_rust".into(),
                    out_bool("Always true: pure std Rust implementation."),
                ),
                (
                    "javascript_supported".into(),
                    out_bool("Always false: no JS engine."),
                ),
                (
                    "https_tls_supported".into(),
                    out_bool("Always false: HTTPS refused before socket connect."),
                ),
                ("websocket_supported".into(), out_bool("Always false.")),
                (
                    "css_grid_flexbox_spec_layout".into(),
                    out_bool("Whether full CSS grid/flexbox spec layout is supported."),
                ),
                (
                    "chromium_compatible".into(),
                    out_bool("Always false: not Chromium-compatible."),
                ),
                (
                    "egress_policy".into(),
                    out_string(
                        "Active egress policy identifier ('loopback_http_plus_file_and_about').",
                    ),
                ),
                (
                    "network_persistence".into(),
                    out_string("Persistence model string ('in_memory_only_restart_lost')."),
                ),
                (
                    "durable_audit_evidence".into(),
                    out_bool("Always false: in-memory state is not audit evidence."),
                ),
                ("security_acceptance".into(), out_bool("Always false.")),
                (
                    "supported_protocol_versions".into(),
                    out_array(
                        out_string("MCP protocol version."),
                        "Supported MCP protocol versions.",
                    ),
                ),
                (
                    "limits".into(),
                    out_object(
                        "Pool resource limits.",
                        vec![
                            (
                                "max_sessions".into(),
                                out_int("Maximum concurrent sessions."),
                            ),
                            (
                                "max_tabs_per_session".into(),
                                out_int("Maximum tabs per session."),
                            ),
                            ("max_batch_steps".into(), out_int("Maximum batch steps.")),
                            (
                                "max_events_per_session".into(),
                                out_int("Maximum retained events per session."),
                            ),
                            (
                                "command_timeout_secs".into(),
                                out_int("Configured command timeout budget in seconds."),
                            ),
                        ],
                        &[
                            "max_sessions",
                            "max_tabs_per_session",
                            "max_batch_steps",
                            "max_events_per_session",
                            "command_timeout_secs",
                        ],
                    ),
                ),
                (
                    "element_ref_format".into(),
                    out_string("Format description of element_ref."),
                ),
                (
                    "snapshot_ref_format".into(),
                    out_string("Format description of snapshot @N ref."),
                ),
                (
                    "form_text_value_model".into(),
                    out_bool("Whether in-memory text form value model is available."),
                ),
                (
                    "form_value_max_bytes".into(),
                    out_int("Maximum form value UTF-8 byte length (65536)."),
                ),
                (
                    "form_password_mask".into(),
                    out_string("Fixed password mask string."),
                ),
                (
                    "form_fill_semantics".into(),
                    out_string("Summary of fill/type/input_value semantics."),
                ),
                (
                    "form_js_events_dispatched".into(),
                    out_bool("Always false: form input never dispatches JS events."),
                ),
                (
                    "form_action_post_supported".into(),
                    out_bool("Always false: form action POST unsupported."),
                ),
                (
                    "file_upload_supported".into(),
                    out_bool("Always false: file upload unsupported."),
                ),
                (
                    "image_rendering_supported".into(),
                    out_bool("Always false: image resources are not painted."),
                ),
                (
                    "unsupported_tools".into(),
                    out_array(
                        out_object(
                            "Explicitly unsupported tool entry.",
                            vec![
                                ("name".into(), out_string("Unexposed tool name.")),
                                (
                                    "reason".into(),
                                    out_string("Why the tool is intentionally unavailable."),
                                ),
                            ],
                            &["name", "reason"],
                        ),
                        "Tools intentionally not advertised.",
                    ),
                ),
                (
                    "selector_subset".into(),
                    out_string("Supported CSS selector subset description."),
                ),
                (
                    "operations".into(),
                    out_array(
                        out_string("Canonical pool op name."),
                        "Canonical pool operations.",
                    ),
                ),
                (
                    "concurrency_model".into(),
                    out_string("Concurrency model identifier."),
                ),
                (
                    "plugin_model".into(),
                    out_string("Plugin registry model identifier."),
                ),
            ],
            &[
                "engine",
                "headless_mode",
                "javascript_supported",
                "https_tls_supported",
                "egress_policy",
                "limits",
                "operations",
            ],
        ),
        "browser_fill" | "browser_type" => {
            form_value_output(&format!("Form write result ({success_note})"), true)
        }
        "browser_input_value" => form_value_output(
            &format!("Live form value read result ({success_note})"),
            false,
        ),
        // Fallback stays concrete and non-empty; all 31 catalog specs hit arms above.
        _ => out_object(
            &format!("Generic object result ({success_note})"),
            vec![(
                "value".into(),
                out_string("String-serialized result value if non-object."),
            )],
            &[],
        ),
    }
}

/// Fixed-order 31-tool catalog. Never advertises JS evaluation or key-press event synthesis.
///
/// Annotation classification table (name -> readOnly / destructive / idempotent / openWorld):
/// - session_create: false/false/false/true (creates session; may fetch initial_url over HTTP)
/// - session_list: true/false/true/false | session_info: true/false/true/false
/// - session_close: false/true/true/false (destroys session state)
/// - tab_list: true/false/true/false | tab_new: false/false/false/true (may fetch url)
/// - tab_select: false/false/true/false (mutates active tab pointer) | tab_close: false/true/true/false (destroys tab)
/// - navigate: false/false/false/true (navigate is NOT idempotent; fetches URL via LoopbackOnly HTTP/file)
/// - navigate_back: false/false/false/true | navigate_forward: false/false/false/true | reload: false/false/true/true
/// - snapshot: true/false/false/false (read-only on page; advances server-side ref generation) | click: false/false/false/true (link activation may fetch)
/// - find_elements: true/false/true/false | element_info: true/false/true/false | links: true/false/true/false | find: true/false/true/false
/// - scroll: false/false/false/false | zoom: false/false/false/false | resize: false/false/true/false | extract: true/false/true/false
/// - screenshot: true/false/false/false (read-only render; logs an in-memory event) | wait_for: true/false/true/false
/// - batch: false/false/false/true (arbitrary steps incl. navigate/click can issue HTTP fetches)
/// - events: true/false/true/false | handoff: false/false/false/false (in-process ownership state) | capabilities: true/false/true/false
/// - fill: false/false/true/false (replace value; repeated same value is idempotent) | type: false/false/false/false (appends)
/// - input_value: true/false/true/false
///
/// openWorldHint semantics: true iff the tool can trigger an outbound LoopbackOnly HTTP fetch to
/// an external server process (session/tab initial URL load, navigate/history/reload, link click,
/// or batch containing such steps). LoopbackOnly narrows network scope to loopback but still
/// touches external server state outside this process. All other tools operate purely in memory.
pub fn tool_definitions() -> Vec<JsonValue> {
    let specs = vec![
        ToolSpec {
            name: "browser_session_create",
            title: "Create browser session",
            description: "Create an in-memory browser session (optional initial_url and viewport). Target URLs follow LoopbackOnly egress policy (loopback http, local file://, about:; https:// refused before socket connect).",
            props: vec![
                (
                    "label".into(),
                    string_prop("Optional human-readable session label."),
                ),
                (
                    "viewport_width".into(),
                    num_prop("Initial viewport width in CSS pixels."),
                ),
                (
                    "viewport_height".into(),
                    num_prop("Initial viewport height in CSS pixels."),
                ),
                (
                    "initial_url".into(),
                    string_prop("Optional initial URL under LoopbackOnly policy."),
                ),
            ],
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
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
            open_world: false,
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
            open_world: false,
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
            open_world: false,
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
            open_world: false,
        },
        ToolSpec {
            name: "browser_tab_new",
            title: "Open tab",
            description: "Open a new tab optionally navigating to a LoopbackOnly URL; activate defaults to true.",
            props: vec![
                common_props().remove(0),
                (
                    "url".into(),
                    string_prop("Optional initial URL (loopback http, local file:// or about:)."),
                ),
                (
                    "activate".into(),
                    bool_prop("Make the new tab active.", true),
                ),
            ],
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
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
            open_world: false,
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
            open_world: false,
        },
        ToolSpec {
            name: "browser_navigate",
            title: "Navigate tab",
            description: "Provide 'url' to navigate, OR 'action' ('back'|'forward'|'reload') for history/reload (at least one required). Only loopback http://, local file:// and about: are reachable (openWorldHint=true because navigation performs real HTTP fetches to external loopback servers, while default egress policy LoopbackOnly restricts reachable hosts to loopback and refuses https:// before connecting). Does not execute JavaScript.",
            props: with_common(vec![
                (
                    "url".into(),
                    string_prop("Destination URL (mutually exclusive with action)."),
                ),
                (
                    "action".into(),
                    enum_prop(
                        &["back", "forward", "reload"],
                        "Navigation action when url is omitted.",
                    ),
                ),
            ]),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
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
            open_world: true,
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
            open_world: true,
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
            open_world: true,
        },
        ToolSpec {
            name: "browser_snapshot",
            title: "Take page snapshot",
            description: "Return a text/accessibility-style snapshot with generation-checked '@N' references. Always snapshot before clicking and again after navigation; @refs from an older snapshot fail closed with stale_snapshot. Read-only with respect to page content (only updates server-side ref bookkeeping).",
            props: with_common(vec![
                (
                    "scope".into(),
                    enum_prop(&["viewport", "full"], "Snapshot scope (default viewport)."),
                ),
                (
                    "max_chars".into(),
                    int_prop("Maximum snapshot text characters to return."),
                ),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: false,
            open_world: false,
        },
        ToolSpec {
            name: "browser_click",
            title: "Click element or point",
            description: "Click by exactly one target form: ref ('@1' from a fresh browser_snapshot), element_ref ('e<gen>-<node_id>'), or numeric x/y coordinates. Stale @refs return stale_snapshot (take a fresh snapshot). Performs native link/form-navigation handling only: no JavaScript, no arbitrary input-value typing, no complex widget emulation.",
            props: with_common(vec![
                (
                    "ref".into(),
                    string_prop("Snapshot reference such as '@1' (fresh snapshot required)."),
                ),
                (
                    "element_ref".into(),
                    string_prop("Generation-checked element reference 'e<gen>-<node_id>'."),
                ),
                ("x".into(), num_prop("Viewport X coordinate (use with y).")),
                ("y".into(), num_prop("Viewport Y coordinate (use with x).")),
            ]),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
        },
        ToolSpec {
            name: "browser_find_elements",
            title: "Find elements by selector",
            description: "Query elements using the supported CSS selector subset (tag, *, #id, .class, [attr], compound, descendant, child >, comma groups). Unsupported pseudo-selectors fail explicitly. Returns generation-checked element_ref values.",
            props: with_common(vec![
                (
                    "selector".into(),
                    string_prop("CSS selector in the supported subset (required)."),
                ),
                (
                    "limit".into(),
                    int_prop("Maximum number of matches to return."),
                ),
            ]),
            required: &["selector"],
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        ToolSpec {
            name: "browser_element_info",
            title: "Inspect element",
            description: "Inspect tag, attributes, text/box summary of one element_ref from find_elements/extract; optionally read a single attribute.",
            props: with_common(vec![
                (
                    "element_ref".into(),
                    string_prop("Element reference 'e<gen>-<node_id>' (required)."),
                ),
                (
                    "attr".into(),
                    string_prop("Optional attribute name to read."),
                ),
            ]),
            required: &["element_ref"],
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        ToolSpec {
            name: "browser_links",
            title: "List links",
            description: "List hyperlinks and their resolved hrefs/text from the current page, optionally filtered and limited. LoopbackOnly policy applies before following links.",
            props: with_common(vec![
                (
                    "filter".into(),
                    string_prop("Optional case-insensitive text/href filter."),
                ),
                ("limit".into(), int_prop("Maximum links to return.")),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        ToolSpec {
            name: "browser_find",
            title: "Find text on page",
            description: "Search visible/rendered text for a literal query and return matching context (not a JavaScript regex or DOM script search).",
            props: with_common(vec![(
                "query".into(),
                string_prop("Literal text query to find (required)."),
            )]),
            required: &["query"],
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        ToolSpec {
            name: "browser_scroll",
            title: "Scroll viewport",
            description: "Scroll by delta_y pixels or jump to absolute to_y (clamped to document scroll bounds). Re-snapshot before using position-dependent refs/clicks.",
            props: with_common(vec![
                (
                    "delta_y".into(),
                    num_prop("Relative vertical scroll delta in pixels."),
                ),
                (
                    "to_y".into(),
                    num_prop("Absolute target scroll offset in pixels."),
                ),
            ]),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: false,
        },
        ToolSpec {
            name: "browser_zoom",
            title: "Zoom page",
            description: "Adjust native layout zoom ('in', 'out', 'reset', or 'set' with value factor/percent supported by pool). Re-snapshot after zoom before coordinate clicks.",
            props: with_common(vec![
                (
                    "action".into(),
                    enum_prop(&["in", "out", "reset", "set"], "Zoom action."),
                ),
                (
                    "value".into(),
                    num_prop("Zoom value used when action='set'."),
                ),
            ]),
            required: &["action"],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: false,
        },
        ToolSpec {
            name: "browser_resize",
            title: "Resize viewport",
            description: "Resize the tab viewport width/height in CSS pixels; values are clamped to width [120,4000] and height [100,4000].",
            props: with_common(vec![
                (
                    "width".into(),
                    num_prop("Viewport width, clamped to [120,4000]."),
                ),
                (
                    "height".into(),
                    num_prop("Viewport height, clamped to [100,4000]."),
                ),
            ]),
            required: &[],
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        ToolSpec {
            name: "browser_extract",
            title: "Extract structured content",
            description: "Extract page content in mode 'outline' (default), 'text', 'links', 'headings', or 'selector' (selector string required when mode='selector'). Uses the CSS selector subset; does not run page JavaScript.",
            props: with_common(vec![
                (
                    "mode".into(),
                    enum_prop(
                        &["selector", "links", "headings", "outline", "text"],
                        "Extraction mode (default outline).",
                    ),
                ),
                (
                    "selector".into(),
                    string_prop("CSS selector, required when mode is 'selector'."),
                ),
                ("limit".into(), int_prop("Maximum items to return.")),
                (
                    "max_chars".into(),
                    int_prop("Maximum text characters per item or overall extract."),
                ),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        ToolSpec {
            name: "browser_screenshot",
            title: "Capture screenshot",
            description: "Render a PNG screenshot. highlight_refs=true draws Set-of-Mark colored boxes/labels for '@N' elements (combine with browser_snapshot); full_page=true captures full scrollable page (bounded); max_width limits output image width. Result carries image content block plus metadata without duplicating base64 in structuredContent.",
            props: with_common(vec![
                (
                    "highlight_refs".into(),
                    bool_prop("Draw Set-of-Mark boxes for @N elements.", false),
                ),
                (
                    "full_page".into(),
                    bool_prop("Capture full scrollable page instead of viewport.", false),
                ),
                (
                    "max_width".into(),
                    int_prop("Optional maximum image width in pixels."),
                ),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: false,
            open_world: false,
        },
        ToolSpec {
            name: "browser_wait_for",
            title: "Wait for text or URL",
            description: "Poll locally for up to time_ms (default 500, max 10000) until optional text appears or URL contains url_contains (or simply sleep time_ms). Pure text/URL polling: not network idle and not a JavaScript predicate. Timeout returns satisfied:false (not a crash).",
            props: with_common(vec![
                (
                    "time_ms".into(),
                    int_prop("Maximum wait in milliseconds (default 500, max 10000)."),
                ),
                (
                    "text".into(),
                    string_prop("Optional text condition to poll for."),
                ),
                (
                    "url_contains".into(),
                    string_prop("Optional URL substring condition to poll for."),
                ),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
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
                                        field(
                                            "op",
                                            string_prop(
                                                "Canonical pool operation name (not batch).",
                                            ),
                                        ),
                                        field(
                                            "args",
                                            JsonValue::obj(vec![field(
                                                "type",
                                                JsonValue::str("object"),
                                            )]),
                                        ),
                                    ]),
                                ),
                                field("required", JsonValue::arr(vec![JsonValue::str("op")])),
                            ]),
                        ),
                    ]),
                ),
                (
                    "stop_on_error".into(),
                    bool_prop("Stop at first failed step.", true),
                ),
            ]),
            required: &["steps"],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: true,
        },
        ToolSpec {
            name: "browser_events",
            title: "Read session events",
            description: "Read a bounded in-process stream of action/navigation events since_seq up to limit. Optional wait_ms (0..=30000, default 0 returns immediately; out-of-range <0 or >30000 returns 400 invalid_argument / MCP isError:true) enables bounded long-polling. Events live only in process memory and are NOT durable audit evidence.",
            props: with_common(vec![
                (
                    "since_seq".into(),
                    int_prop("Return events with sequence > since_seq."),
                ),
                (
                    "limit".into(),
                    int_prop("Maximum events to return (bounded by pool ring buffer)."),
                ),
                (
                    "wait_ms".into(),
                    JsonValue::obj(vec![
                        field("type", JsonValue::str("integer")),
                        field("minimum", JsonValue::num_u64(0)),
                        field("maximum", JsonValue::num_u64(30_000)),
                        field("default", JsonValue::num_u64(0)),
                        field(
                            "description",
                            JsonValue::str(
                                "Maximum long-poll wait in milliseconds, range 0..=30000. Default 0 returns immediately (legacy compatible). Out-of-range values (<0 or >30000) are rejected by the pool with 400 invalid_argument (MCP isError:true), never clamped silently.",
                            ),
                        ),
                    ]),
                ),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        ToolSpec {
            name: "browser_handoff",
            title: "Human control handoff",
            description: "Perform 'handoff' (yield to human), 'takeover' (request control back), or 'release' with epoch fencing. This is an in-process ownership/epoch semantic model: it does NOT lock real OS mouse/keyboard input, grant OS privileges, or provide a sandbox boundary.",
            props: with_common(vec![
                (
                    "action".into(),
                    enum_prop(
                        &["handoff", "takeover", "release"],
                        "Handoff action (required).",
                    ),
                ),
                (
                    "reason".into(),
                    string_prop("Optional human-readable reason."),
                ),
            ]),
            required: &["action"],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: false,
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
            open_world: false,
        },
        ToolSpec {
            name: "browser_fill",
            title: "Replace form field value",
            description: "REPLACE the live value of a text form control (<input type=text/search/tel/url/email/password>, <textarea> or <select> by existing option value) using ONE of 'element_ref' (e<gen>-<node_id>), 'ref' (@N from a fresh browser_snapshot) or 'selector' (CSS subset). Contrast browser_type which APPENDS. Max 65536 UTF-8 bytes. Rejects type=file (no file upload), checkbox/radio and unknown select options with isError:true invalid_argument (400); stale refs return 409 stale_element_reference; human control returns 409 control_owner_conflict. Does NOT dispatch JS input/change events or submit forms. Password value is masked in result, layout, snapshot and element_info (use browser_input_value for the real value).",
            props: with_common(vec![
                (
                    "element_ref".into(),
                    string_prop(
                        "Generation-bound element_ref 'e<generation>-<node_id>' from find_elements/element_info.",
                    ),
                ),
                (
                    "ref".into(),
                    string_prop(
                        "Snapshot reference '@N' from the latest browser_snapshot (or an e<gen>-<node> element_ref).",
                    ),
                ),
                (
                    "selector".into(),
                    string_prop("CSS-subset selector for the target form control (first match)."),
                ),
                (
                    "using".into(),
                    string_prop(
                        "Optional locator strategy hint: 'css selector', 'ref' or 'element_ref'. Unknown strategies fail with invalid_argument.",
                    ),
                ),
                (
                    "value".into(),
                    string_prop(
                        "New live value that REPLACES the current value (empty string clears text fields). Max 65536 UTF-8 bytes.",
                    ),
                ),
                (
                    "epoch".into(),
                    int_prop(
                        "Optional handoff fencing epoch token; mismatch fails with control_owner_conflict.",
                    ),
                ),
            ]),
            required: &["value"],
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
        ToolSpec {
            name: "browser_type",
            title: "Append text to form field",
            description: "APPEND text to the live value of a text form control (<input type=text/search/tel/url/email/password>, <textarea> or <select> validated against options) using ONE of 'element_ref', 'ref' (@N) or 'selector'. Contrast browser_fill which REPLACES and WebDriver POST /element/{id}/value which also APPENDS. Resulting value max 65536 UTF-8 bytes. Rejects type=file, checkbox/radio and unknown select options with invalid_argument; stale refs 409 stale_element_reference; human control 409 control_owner_conflict. No key events and no JS input/change events are dispatched and forms are never submitted. Password masked in result/layout/snapshot/element_info.",
            props: with_common(vec![
                (
                    "element_ref".into(),
                    string_prop("Generation-bound element_ref 'e<generation>-<node_id>'."),
                ),
                (
                    "ref".into(),
                    string_prop("Snapshot reference '@N' from the latest browser_snapshot."),
                ),
                (
                    "selector".into(),
                    string_prop("CSS-subset selector for the target form control (first match)."),
                ),
                (
                    "using".into(),
                    string_prop(
                        "Optional locator strategy hint: 'css selector', 'ref' or 'element_ref'.",
                    ),
                ),
                (
                    "value".into(),
                    string_prop(
                        "Text to APPEND to the current live value (also accepted as 'text'). Result max 65536 UTF-8 bytes.",
                    ),
                ),
                (
                    "epoch".into(),
                    int_prop("Optional handoff fencing epoch token."),
                ),
            ]),
            required: &["value"],
            read_only: false,
            destructive: false,
            idempotent: false,
            open_world: false,
        },
        ToolSpec {
            name: "browser_input_value",
            title: "Read live form field value",
            description: "Read the REAL live DOM form value for a control located by ONE of 'element_ref', 'ref' (@N) or 'selector'. Unlike element_info.text/value, layout and snapshot labels (which mask password as ********), input_value returns the actual unmasked live value even for <input type=password>, for automation assertions. Pure in-memory read; read_only=true.",
            props: with_common(vec![
                (
                    "element_ref".into(),
                    string_prop("Generation-bound element_ref 'e<generation>-<node_id>'."),
                ),
                (
                    "ref".into(),
                    string_prop("Snapshot reference '@N' from the latest browser_snapshot."),
                ),
                (
                    "selector".into(),
                    string_prop("CSS-subset selector for the target form control (first match)."),
                ),
            ]),
            required: &[],
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
        },
    ];
    specs.into_iter().map(make_tool).collect()
}

pub fn resource_definitions() -> Vec<JsonValue> {
    vec![
        JsonValue::obj(vec![
            field("uri", JsonValue::str("aiweb://capabilities")),
            field("name", JsonValue::str("engine-capabilities")),
            field(
                "title",
                JsonValue::str("Engine capabilities and limitations"),
            ),
            field(
                "description",
                JsonValue::str(
                    "Machine-readable native engine capabilities, limits and unsupported feature flags.",
                ),
            ),
            field("mimeType", JsonValue::str("application/json")),
        ]),
        JsonValue::obj(vec![
            field("uri", JsonValue::str("aiweb://sessions")),
            field("name", JsonValue::str("active-sessions")),
            field("title", JsonValue::str("Active in-memory sessions")),
            field(
                "description",
                JsonValue::str(
                    "Current in-memory session summary (restart-lost, not durable state).",
                ),
            ),
            field("mimeType", JsonValue::str("application/json")),
        ]),
        JsonValue::obj(vec![
            field("uri", JsonValue::str("aiweb://boundary")),
            field("name", JsonValue::str("honesty-boundary")),
            field(
                "title",
                JsonValue::str("Engine honesty and security boundary"),
            ),
            field(
                "description",
                JsonValue::str(
                    "Plain-text statement of no-JS/no-TLS/LoopbackOnly/in-memory-only and non-Chromium boundaries.",
                ),
            ),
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
            field(
                "description",
                JsonValue::str(
                    "Loopback-safe navigation, fresh snapshot @N refs, and structured extraction workflow.",
                ),
            ),
            field(
                "arguments",
                JsonValue::arr(vec![
                    JsonValue::obj(vec![
                        field("name", JsonValue::str("url")),
                        field(
                            "description",
                            JsonValue::str(
                                "Target URL (loopback http://, local file:// or about:; https:// unsupported).",
                            ),
                        ),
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
            field(
                "description",
                JsonValue::str(
                    "How to avoid stale @N refs, handle errors, and batch deterministic steps.",
                ),
            ),
            field("arguments", JsonValue::arr(vec![])),
        ]),
        JsonValue::obj(vec![
            field("name", JsonValue::str("human_handoff_workflow")),
            field("title", JsonValue::str("Human handoff workflow")),
            field(
                "description",
                JsonValue::str(
                    "How to hand control to a human and resume with epoch fencing and fresh snapshots.",
                ),
            ),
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
