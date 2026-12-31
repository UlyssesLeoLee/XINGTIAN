//! Static operation plugin registry for `HeadlessPool`.
//!
//! All 33 canonical pool operations are registered as pure-`std` trait objects
//! (`Arc<dyn PoolOperationPlugin>`) in exact `CANONICAL_OPS` order. Resolution is a
//! name lookup into a prebuilt index mapping to trait-object `execute` dispatch.
//! No runtime dynamic library loading or unsafe ABI is involved.

use super::caps::{capabilities_document, CANONICAL_OPS};
use super::error::PoolError;
use super::pool::HeadlessPool;
pub use super::pool::{PoolOpDescriptor, PoolOperationPlugin};
use crate::headless_json::JsonValue;
use std::sync::Arc;

struct BuiltinPoolOp {
    desc: PoolOpDescriptor,
    handler: fn(&HeadlessPool, &JsonValue) -> Result<JsonValue, PoolError>,
}

impl PoolOperationPlugin for BuiltinPoolOp {
    fn descriptor(&self) -> PoolOpDescriptor {
        self.desc
    }

    fn execute(&self, pool: &HeadlessPool, args: &JsonValue) -> Result<JsonValue, PoolError> {
        (self.handler)(pool, args)
    }
}

fn op_capabilities(_pool: &HeadlessPool, _args: &JsonValue) -> Result<JsonValue, PoolError> {
    Ok(capabilities_document())
}

fn op_session_create(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_session_create(a)
}
fn op_session_list(p: &HeadlessPool, _a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_session_list()
}
fn op_session_info(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_session_info(a)
}
fn op_session_close(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_session_close(a)
}
fn op_tab_list(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_tab_list(a)
}
fn op_tab_new(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_tab_new(a)
}
fn op_tab_select(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_tab_select(a)
}
fn op_tab_close(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_tab_close(a)
}
fn op_navigate(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_navigate(a)
}
fn op_back(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_back(a)
}
fn op_forward(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_forward(a)
}
fn op_reload(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_reload(a)
}
fn op_snapshot(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_snapshot(a)
}
fn op_screenshot(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_screenshot(a)
}
fn op_click(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_click(a)
}
fn op_find_elements(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_find_elements(a)
}
fn op_element_info(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_element_info(a)
}
fn op_links(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_links(a, None)
}
fn op_find(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_find(a)
}
fn op_scroll(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_scroll(a)
}
fn op_zoom(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_zoom(a)
}
fn op_viewport(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_viewport(a)
}
fn op_extract(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_extract(a)
}
fn op_wait(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_wait(a)
}
fn op_batch(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_batch(a)
}
fn op_events(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_events(a)
}
fn op_handoff(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_handoff(a)
}
fn op_fill(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_fill(a)
}
fn op_type(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_type(a)
}
fn op_input_value(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_input_value(a)
}
fn op_export_session_state(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_export_session_state(a)
}
fn op_import_session_state(p: &HeadlessPool, a: &JsonValue) -> Result<JsonValue, PoolError> {
    p.op_import_session_state(a)
}

type RawPluginSpec = (
    &'static str,
    &'static str,
    bool,
    &'static str,
    fn(&HeadlessPool, &JsonValue) -> Result<JsonValue, PoolError>,
);

const BUILTIN_PLUGIN_SPECS: &[RawPluginSpec] = &[
    (
        "capabilities",
        "session",
        true,
        "Return canonical engine capabilities and limitation document.",
        op_capabilities,
    ),
    (
        "session_create",
        "session",
        false,
        "Create an isolated session with optional initial URL.",
        op_session_create,
    ),
    (
        "session_list",
        "session",
        true,
        "List sessions ordered by creation order.",
        op_session_list,
    ),
    (
        "session_info",
        "session",
        true,
        "Get summary of a target (or default) session.",
        op_session_info,
    ),
    (
        "session_close",
        "session",
        false,
        "Close and remove a session from the pool directory.",
        op_session_close,
    ),
    (
        "tab_list",
        "tab",
        true,
        "List tabs in a session and report active tab.",
        op_tab_list,
    ),
    (
        "tab_new",
        "tab",
        false,
        "Open a new tab (up to 16 per session).",
        op_tab_new,
    ),
    (
        "tab_select",
        "tab",
        false,
        "Select a tab by tab_id as the session active tab.",
        op_tab_select,
    ),
    (
        "tab_close",
        "tab",
        false,
        "Close a tab (last tab replaced with about:home).",
        op_tab_close,
    ),
    (
        "navigate",
        "navigation",
        false,
        "Navigate active or specified tab (or back/forward/reload action).",
        op_navigate,
    ),
    (
        "back",
        "navigation",
        false,
        "Navigate back in session tab history.",
        op_back,
    ),
    (
        "forward",
        "navigation",
        false,
        "Navigate forward in session tab history.",
        op_forward,
    ),
    (
        "reload",
        "navigation",
        false,
        "Reload current page in session tab.",
        op_reload,
    ),
    (
        "snapshot",
        "observation",
        true,
        "Capture generation-bound viewport or full text/ref snapshot (does not change page state).",
        op_snapshot,
    ),
    (
        "screenshot",
        "observation",
        false,
        "Render software BGRA PNG screenshot and append session event record.",
        op_screenshot,
    ),
    (
        "click",
        "element",
        false,
        "Click by snapshot ref, generation-bound element_ref or coordinates.",
        op_click,
    ),
    (
        "find_elements",
        "element",
        true,
        "Query DOM elements by CSS-subset selector with generation-bound refs.",
        op_find_elements,
    ),
    (
        "element_info",
        "element",
        true,
        "Inspect one element by generation-bound element_ref.",
        op_element_info,
    ),
    (
        "links",
        "observation",
        true,
        "List resolved links on page with optional text/href filter.",
        op_links,
    ),
    (
        "find",
        "observation",
        true,
        "Case-insensitive in-page text search returning match rectangles.",
        op_find,
    ),
    (
        "scroll",
        "interaction",
        false,
        "Set or offset scroll position on target tab.",
        op_scroll,
    ),
    (
        "zoom",
        "interaction",
        false,
        "Adjust or set page zoom factor.",
        op_zoom,
    ),
    (
        "viewport",
        "interaction",
        false,
        "Query or set viewport dimensions for target tab.",
        op_viewport,
    ),
    (
        "extract",
        "observation",
        true,
        "Extract page content in selector|links|headings|outline|text mode.",
        op_extract,
    ),
    (
        "wait",
        "observation",
        true,
        "Wait up to time_ms for text/url condition or duration on target tab.",
        op_wait,
    ),
    (
        "batch",
        "lifecycle",
        false,
        "Execute up to 32 non-nested steps with session/tab inheritance.",
        op_batch,
    ),
    (
        "events",
        "observation",
        true,
        "Read bounded per-session event log entries after since_seq.",
        op_events,
    ),
    (
        "handoff",
        "lifecycle",
        false,
        "Handoff, user takeover or user release of control ownership.",
        op_handoff,
    ),
    (
        "fill",
        "interaction",
        false,
        "Replace live text form value (input text-like/textarea/select); rejects file/checkbox/radio and >64KiB.",
        op_fill,
    ),
    (
        "type",
        "interaction",
        false,
        "Append text to live text form value (WebDriver send-keys append semantics); no JS events dispatched.",
        op_type,
    ),
    (
        "input_value",
        "element",
        true,
        "Read real live form value (unmasked even for password; element_info/snapshot mask password).",
        op_input_value,
    ),
    (
        "export_session_state",
        "session",
        true,
        "Export bounded versioned session state (URLs, scroll_y, non-password form values; no cookies/passwords; pool/REST only, intentionally not exposed as MCP tools to keep session data out of LLM tool context).",
        op_export_session_state,
    ),
    (
        "import_session_state",
        "lifecycle",
        false,
        "Restore bounded session state via normal navigate/fill with live epoch and egress checks (pool/REST only, intentionally not exposed as MCP tools to keep session data out of LLM tool context).",
        op_import_session_state,
    ),
];

pub(crate) fn default_operation_plugins() -> Vec<Arc<dyn PoolOperationPlugin>> {
    assert_eq!(
        BUILTIN_PLUGIN_SPECS.len(),
        CANONICAL_OPS.len(),
        "built-in plugin table must cover every canonical op"
    );
    BUILTIN_PLUGIN_SPECS
        .iter()
        .map(|(name, category, read_only, summary, handler)| {
            Arc::new(BuiltinPoolOp {
                desc: PoolOpDescriptor {
                    name,
                    category,
                    read_only: *read_only,
                    summary,
                },
                handler: *handler,
            }) as Arc<dyn PoolOperationPlugin>
        })
        .collect()
}

/// Descriptors of all built-in pool operation plugins in canonical order.
pub fn pool_operation_plugins() -> Vec<PoolOpDescriptor> {
    default_operation_plugins()
        .into_iter()
        .map(|p| p.descriptor())
        .collect()
}

impl HeadlessPool {
    /// Construct a pool with all built-in operation plugins registered in canonical order.
    pub fn new() -> Self {
        Self::from_plugins(default_operation_plugins())
    }
}

impl Default for HeadlessPool {
    fn default() -> Self {
        Self::new()
    }
}
