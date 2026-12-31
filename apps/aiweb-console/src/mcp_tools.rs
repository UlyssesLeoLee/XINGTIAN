//! MCP tool catalog (JSON Schemas, annotations, outputSchemas), resources,
//! prompts, server instructions and `PoolMcpExecutor` bridging to `HeadlessPool`.

use crate::headless_json::JsonValue;
use crate::headless_pool::HeadlessPool;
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

pub fn server_instructions() -> &'static str {
    "aiweb native pure-std HTML/CSS subset engine. Core loop: browser_navigate -> browser_snapshot (@N refs) -> browser_click(@ref) or browser_extract. Always re-snapshot after navigation; stale @refs are rejected. Capabilities boundary: no JavaScript (do not call browser_evaluate), no browser_fill/type (DOM has no input value model), no https:// (use loopback http:// or local file://), outbound HTTP is loopback-only. Use browser_batch (max 32 steps) to reduce round-trips, and browser_handoff to yield control to a human."
}

pub fn tool_definitions() -> Vec<JsonValue> {
    Vec::new()
}

pub fn resource_definitions() -> Vec<JsonValue> {
    Vec::new()
}

pub fn resource_template_definitions() -> Vec<JsonValue> {
    Vec::new()
}

pub fn prompt_definitions() -> Vec<JsonValue> {
    Vec::new()
}

pub fn read_resource(_pool: &HeadlessPool, _uri: &str) -> Result<JsonValue, crate::headless_pool::PoolError> {
    Err(crate::headless_pool::PoolError::new("not_found", "resource not found"))
}

pub fn get_prompt(
    _name: &str,
    _arguments: &JsonValue,
) -> Result<JsonValue, crate::headless_pool::PoolError> {
    Err(crate::headless_pool::PoolError::new("invalid_argument", "unknown prompt"))
}

/// Executor bound to a real `HeadlessPool`; used by both stdio and HTTP MCP binaries.
pub struct PoolMcpExecutor(pub HeadlessPool);

impl McpExecutor for PoolMcpExecutor {
    fn execute_tool(&self, name: &str, arguments: &JsonValue) -> JsonValue {
        call_tool_via_pool(&self.0, name, arguments)
    }
}

/// Builds the full MCP `CallToolResult` (`content` text/image blocks +
/// `structuredContent` + `isError`) for a tool call against `pool`.
pub fn call_tool_via_pool(
    _pool: &HeadlessPool,
    _name: &str,
    _arguments: &JsonValue,
) -> JsonValue {
    JsonValue::Object(vec![
        (
            "content".to_string(),
            JsonValue::arr(vec![JsonValue::Object(vec![
                ("type".to_string(), JsonValue::str("text")),
                ("text".to_string(), JsonValue::str("mcp tools not implemented yet")),
            ])]),
        ),
        ("isError".to_string(), JsonValue::Bool(true)),
    ])
}
