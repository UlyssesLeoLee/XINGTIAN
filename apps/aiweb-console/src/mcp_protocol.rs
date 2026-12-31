//! MCP protocol state machine and transports (stdio + Streamable HTTP POST).
//!
//! Dual-era compatibility:
//! - Classic handshake era (`2025-11-25` and earlier): `initialize`,
//!   `notifications/initialized`, `ping`, `tools/*`, `resources/*`, `prompts/*`.
//! - Stateless era (`2026-07-28`): `server/discover`, `_meta` protocol version,
//!   `resultType`/`ttlMs`/`cacheScope` list metadata, `Mcp-Method` header check,
//!   resource-not-found mapped to `-32602`.

use crate::headless_http::{HttpRequest, HttpResponse};
use crate::headless_json::JsonValue;

pub const JSONRPC_PARSE_ERROR: i64 = -32700;
pub const JSONRPC_INVALID_REQUEST: i64 = -32600;
pub const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
pub const JSONRPC_INVALID_PARAMS: i64 = -32602;
pub const JSONRPC_INTERNAL_ERROR: i64 = -32603;

/// Executes a tool and returns a full MCP `CallToolResult` object
/// (`{"content": [...], "structuredContent"?: ..., "isError"?: bool}`).
pub trait McpExecutor: Send + Sync {
    fn execute_tool(&self, name: &str, arguments: &JsonValue) -> JsonValue;
}

impl<F> McpExecutor for F
where
    F: Fn(&str, &JsonValue) -> JsonValue + Send + Sync,
{
    fn execute_tool(&self, name: &str, arguments: &JsonValue) -> JsonValue {
        self(name, arguments)
    }
}

/// Per-connection / per-session MCP state (for stdio and stateful HTTP sessions).
#[derive(Clone, Debug)]
pub struct McpSessionContext {
    pub initialized: bool,
    pub protocol_version: String,
    pub session_id: Option<String>,
}

impl Default for McpSessionContext {
    fn default() -> Self {
        Self {
            initialized: false,
            protocol_version: crate::mcp_tools::DEFAULT_PROTOCOL_VERSION.to_string(),
            session_id: None,
        }
    }
}

pub fn rpc_error(id: &JsonValue, code: i64, message: &str, data: Option<JsonValue>) -> JsonValue {
    let mut err = vec![
        ("code".to_string(), JsonValue::num_i64(code)),
        ("message".to_string(), JsonValue::str(message)),
    ];
    if let Some(d) = data {
        err.push(("data".to_string(), d));
    }
    JsonValue::Object(vec![
        ("jsonrpc".to_string(), JsonValue::str("2.0")),
        ("id".to_string(), id.clone()),
        ("error".to_string(), JsonValue::Object(err)),
    ])
}

pub fn rpc_result(id: &JsonValue, result: JsonValue) -> JsonValue {
    JsonValue::Object(vec![
        ("jsonrpc".to_string(), JsonValue::str("2.0")),
        ("id".to_string(), id.clone()),
        ("result".to_string(), result),
    ])
}

/// Handles a single parsed JSON-RPC message. Returns `None` for notifications
/// (and for responses sent by a client). Never writes to stdout itself.
pub fn handle_json_rpc_message(
    executor: &dyn McpExecutor,
    msg: &JsonValue,
    ctx: &mut McpSessionContext,
) -> Option<JsonValue> {
    let _ = (executor, msg, ctx);
    Some(rpc_error(
        &JsonValue::Null,
        JSONRPC_INTERNAL_ERROR,
        "mcp protocol handler not implemented yet",
        None,
    ))
}

/// Handles an MCP Streamable HTTP POST request (`Origin` validated by caller or
/// here via `headless_http::origin_is_allowed`; notifications-only -> 202).
pub fn handle_mcp_http_post(
    executor: &dyn McpExecutor,
    req: &HttpRequest,
    ctx: &mut McpSessionContext,
) -> HttpResponse {
    let _ = (executor, req, ctx);
    HttpResponse::json(500, &rpc_error(&JsonValue::Null, -32603, "http mcp not implemented", None))
}

/// Runs newline-delimited JSON-RPC over stdio until EOF.
/// STDOUT MUST carry only compact JSON-RPC messages, one per line; all logs go
/// to STDERR.
pub fn run_stdio_server(executor: &dyn McpExecutor) -> std::io::Result<()> {
    let _ = executor;
    Ok(())
}
