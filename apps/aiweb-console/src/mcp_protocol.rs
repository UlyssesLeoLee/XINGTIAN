//! MCP protocol state machine and transports (stdio + Streamable HTTP POST).
//!
//! Dual-era compatibility:
//! - Classic handshake era (`2025-11-25` and earlier): `initialize`,
//!   `notifications/initialized`, `ping`, `tools/*`, `resources/*`, `prompts/*`.
//! - Stateless era (`2026-07-28`): `server/discover`, `_meta` protocol version,
//!   `resultType`/`ttlMs`/`cacheScope` list metadata, `Mcp-Method` header check,
//!   resource-not-found mapped to `-32602`.
//!
//! `tools/list` pagination policy: the advertised tool catalog is small (fixed 31
//! tools) and is NEVER paginated — `tools/list` always returns the full catalog
//! (`resultType: "complete"`, no `nextCursor`). A non-empty `params.cursor`
//! (non-empty string or any other non-null/non-empty-string value) is rejected
//! with JSON-RPC `-32602` Invalid params; omitting `cursor` or passing `""` returns
//! the full list. Other unknown params fields are ignored and never rejected here.

use crate::headless_http::{HttpRequest, HttpResponse};
use crate::headless_json::{field, parse_json, JsonValue};
use crate::headless_pool::PoolError;
use crate::mcp_catalog::{
    get_prompt, resource_definitions, resource_template_definitions, server_instructions,
    tool_definitions, DEFAULT_PROTOCOL_VERSION, LATEST_PROTOCOL_VERSION, SERVER_NAME,
    SERVER_VERSION, SUPPORTED_PROTOCOL_VERSIONS,
};
use std::io::{self, BufRead, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub const JSONRPC_PARSE_ERROR: i64 = -32700;
pub const JSONRPC_INVALID_REQUEST: i64 = -32600;
pub const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
pub const JSONRPC_INVALID_PARAMS: i64 = -32602;
pub const JSONRPC_INTERNAL_ERROR: i64 = -32603;

const MAX_HTTP_HEADER_BYTES: usize = 65_536;
const MAX_HTTP_BODY_BYTES: usize = 8 * 1024 * 1024;
const MAX_STDIO_LINE_BYTES: usize = 16 * 1024 * 1024;

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Executes a tool and returns a full MCP `CallToolResult` object
/// (`{"content": [...], "structuredContent"?: ..., "isError"?: bool}`).
pub trait McpExecutor: Send + Sync {
    fn execute_tool(&self, name: &str, arguments: &JsonValue) -> JsonValue;

    fn read_resource(&self, uri: &str) -> Result<JsonValue, PoolError> {
        crate::mcp_catalog::read_resource_static_fallback(uri)
    }

    fn get_prompt(&self, name: &str, arguments: &JsonValue) -> Result<JsonValue, PoolError> {
        get_prompt(name, arguments)
    }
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
            protocol_version: crate::mcp_catalog::DEFAULT_PROTOCOL_VERSION.to_string(),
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

fn server_capabilities() -> JsonValue {
    JsonValue::obj(vec![
        field(
            "tools",
            JsonValue::obj(vec![field("listChanged", JsonValue::Bool(false))]),
        ),
        field(
            "resources",
            JsonValue::obj(vec![
                field("subscribe", JsonValue::Bool(false)),
                field("listChanged", JsonValue::Bool(false)),
            ]),
        ),
        field(
            "prompts",
            JsonValue::obj(vec![field("listChanged", JsonValue::Bool(false))]),
        ),
    ])
}

fn list_meta(entries: Vec<(String, JsonValue)>) -> JsonValue {
    let mut obj = entries;
    obj.push(field("resultType", JsonValue::str("complete")));
    obj.push(field("ttlMs", JsonValue::num_u64(3_600_000)));
    obj.push(field("cacheScope", JsonValue::str("private")));
    JsonValue::obj(obj)
}

fn params_object(msg: &JsonValue) -> Result<Option<&JsonValue>, ()> {
    match msg.get("params") {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) if v.is_object() => Ok(Some(v)),
        Some(_) => Err(()),
    }
}

/// Handles a single parsed JSON-RPC message. Returns `None` for notifications
/// (and for responses sent by a client). Never writes to stdout itself.
pub fn handle_json_rpc_message(
    executor: &dyn McpExecutor,
    msg: &JsonValue,
    ctx: &mut McpSessionContext,
) -> Option<JsonValue> {
    if !msg.is_object() {
        return Some(rpc_error(
            &JsonValue::Null,
            JSONRPC_INVALID_REQUEST,
            "Invalid Request",
            None,
        ));
    }
    let id_ref = msg.get("id");
    let response_id = id_ref.cloned().unwrap_or(JsonValue::Null);
    if msg.get("jsonrpc").and_then(JsonValue::as_str) != Some("2.0") {
        return Some(rpc_error(
            &response_id,
            JSONRPC_INVALID_REQUEST,
            "Invalid Request: jsonrpc must be '2.0'",
            None,
        ));
    }
    let Some(method) = msg.get("method").and_then(JsonValue::as_str) else {
        // Client responses (or malformed objects without method) never get notifications back.
        if id_ref.is_some() {
            return Some(rpc_error(
                &response_id,
                JSONRPC_INVALID_REQUEST,
                "Invalid Request: method is required",
                None,
            ));
        }
        return None;
    };

    if id_ref.is_none() || method.starts_with("notifications/") {
        return None;
    }

    let params = match params_object(msg) {
        Ok(p) => p,
        Err(()) => {
            return Some(rpc_error(
                &response_id,
                JSONRPC_INVALID_PARAMS,
                "Invalid params: params must be an object",
                None,
            ));
        }
    };

    let meta_version = params
        .and_then(|p| p.get("_meta"))
        .and_then(|m| m.get("io.modelcontextprotocol/protocolVersion"))
        .and_then(JsonValue::as_str);

    match method {
        "initialize" => {
            let requested = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(JsonValue::as_str);
            let selected = match requested {
                Some(v) if SUPPORTED_PROTOCOL_VERSIONS.contains(&v) => v,
                _ => DEFAULT_PROTOCOL_VERSION,
            };
            ctx.initialized = true;
            ctx.protocol_version = selected.to_string();
            Some(rpc_result(
                &response_id,
                JsonValue::obj(vec![
                    field("protocolVersion", JsonValue::str(selected)),
                    field("capabilities", server_capabilities()),
                    field(
                        "serverInfo",
                        JsonValue::obj(vec![
                            field("name", JsonValue::str(SERVER_NAME)),
                            field("version", JsonValue::str(SERVER_VERSION)),
                            field("title", JsonValue::str("XINGTIAN AIWEB Native Engine MCP")),
                        ]),
                    ),
                    field("instructions", JsonValue::str(server_instructions())),
                ]),
            ))
        }
        "server/discover" => Some(rpc_result(
            &response_id,
            JsonValue::obj(vec![
                field("protocolVersion", JsonValue::str(LATEST_PROTOCOL_VERSION)),
                field(
                    "supportedVersions",
                    JsonValue::arr(
                        SUPPORTED_PROTOCOL_VERSIONS
                            .iter()
                            .map(|v| JsonValue::str(*v))
                            .collect(),
                    ),
                ),
                field("capabilities", server_capabilities()),
                field(
                    "serverInfo",
                    JsonValue::obj(vec![
                        field("name", JsonValue::str(SERVER_NAME)),
                        field("version", JsonValue::str(SERVER_VERSION)),
                    ]),
                ),
                field("instructions", JsonValue::str(server_instructions())),
                field("resultType", JsonValue::str("complete")),
            ]),
        )),
        "ping" => Some(rpc_result(&response_id, JsonValue::obj(Vec::new()))),
        "tools/list" => {
            // Small fixed catalog: never paginated, always returns the full list.
            // Only omitted/null cursor or empty string cursor is accepted; any
            // non-empty (or non-string non-null) cursor is an invalid param.
            if let Some(cursor) = params.and_then(|p| p.get("cursor")) {
                let allowed = matches!(cursor, JsonValue::Null)
                    || matches!(cursor, JsonValue::String(s) if s.is_empty());
                if !allowed {
                    return Some(rpc_error(
                        &response_id,
                        JSONRPC_INVALID_PARAMS,
                        "Invalid params: tools/list does not support non-empty pagination cursors because the 31-tool catalog is small and always returned in full (omit cursor or pass cursor='')",
                        Some(JsonValue::obj(vec![
                            field("parameter", JsonValue::str("cursor")),
                            field("pagination_supported", JsonValue::Bool(false)),
                        ])),
                    ));
                }
            }
            if let Some(v) = meta_version {
                ctx.protocol_version = v.to_string();
            }
            Some(rpc_result(
                &response_id,
                list_meta(vec![field("tools", JsonValue::arr(tool_definitions()))]),
            ))
        }
        "tools/call" => {
            if let Some(v) = meta_version {
                ctx.protocol_version = v.to_string();
            }
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            if name.is_empty() {
                return Some(rpc_error(
                    &response_id,
                    JSONRPC_INVALID_PARAMS,
                    "Invalid params: tool name required",
                    None,
                ));
            }
            let args = match params.and_then(|p| p.get("arguments")) {
                None | Some(JsonValue::Null) => JsonValue::obj(Vec::new()),
                Some(v) if v.is_object() => v.clone(),
                Some(_) => {
                    return Some(rpc_error(
                        &response_id,
                        JSONRPC_INVALID_PARAMS,
                        "Invalid params: arguments must be an object",
                        None,
                    ));
                }
            };
            let result = executor.execute_tool(name, &args);
            Some(rpc_result(&response_id, result))
        }
        "resources/list" => Some(rpc_result(
            &response_id,
            list_meta(vec![field(
                "resources",
                JsonValue::arr(resource_definitions()),
            )]),
        )),
        "resources/templates/list" => Some(rpc_result(
            &response_id,
            list_meta(vec![field(
                "resourceTemplates",
                JsonValue::arr(resource_template_definitions()),
            )]),
        )),
        "resources/read" => {
            let uri = params
                .and_then(|p| p.get("uri"))
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            if uri.is_empty() {
                return Some(rpc_error(
                    &response_id,
                    JSONRPC_INVALID_PARAMS,
                    "Invalid params: non-empty uri required",
                    None,
                ));
            }
            match executor.read_resource(uri) {
                Ok(val) => Some(rpc_result(&response_id, val)),
                Err(err) => {
                    let code = if err.code == "not_found" || err.code == "resource_not_found" {
                        JSONRPC_INVALID_PARAMS
                    } else {
                        JSONRPC_INTERNAL_ERROR
                    };
                    Some(rpc_error(
                        &response_id,
                        code,
                        &format!("resources/read failed ({}): {}", err.code, err.message),
                        Some(err.to_json()),
                    ))
                }
            }
        }
        "prompts/list" => Some(rpc_result(
            &response_id,
            list_meta(vec![field(
                "prompts",
                JsonValue::arr(crate::mcp_catalog::prompt_definitions()),
            )]),
        )),
        "prompts/get" => {
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            if name.is_empty() {
                return Some(rpc_error(
                    &response_id,
                    JSONRPC_INVALID_PARAMS,
                    "Invalid params: non-empty prompt name required",
                    None,
                ));
            }
            let args = match params.and_then(|p| p.get("arguments")) {
                None | Some(JsonValue::Null) => JsonValue::obj(Vec::new()),
                Some(v) if v.is_object() => v.clone(),
                Some(_) => {
                    return Some(rpc_error(
                        &response_id,
                        JSONRPC_INVALID_PARAMS,
                        "Invalid params: arguments must be an object",
                        None,
                    ));
                }
            };
            match executor.get_prompt(name, &args) {
                Ok(val) => Some(rpc_result(&response_id, val)),
                Err(err) => Some(rpc_error(
                    &response_id,
                    JSONRPC_INVALID_PARAMS,
                    &format!("prompts/get failed ({}): {}", err.code, err.message),
                    Some(err.to_json()),
                )),
            }
        }
        _ => Some(rpc_error(
            &response_id,
            JSONRPC_METHOD_NOT_FOUND,
            &format!("Method not found: {method}"),
            None,
        )),
    }
}

fn valid_origin_port(port: &str) -> bool {
    !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().ok().is_some_and(|p| p > 0)
}

/// Strict loopback Origin check for DNS-rebinding defense (independent of D1 helpers).
pub fn mcp_origin_allowed(origin: &str) -> bool {
    if origin.is_empty() || origin.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = origin.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("http://") {
        r
    } else if let Some(r) = lower.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    if rest.is_empty()
        || rest.contains('@')
        || rest.contains('/')
        || rest.contains('?')
        || rest.contains('#')
    {
        return false;
    }
    if let Some(bracket_rest) = rest.strip_prefix('[') {
        let Some(close) = bracket_rest.find(']') else {
            return false;
        };
        let host = &bracket_rest[..close];
        let tail = &bracket_rest[close + 1..];
        if host != "::1" {
            return false;
        }
        return tail.is_empty() || tail.strip_prefix(':').is_some_and(valid_origin_port);
    }
    let mut parts = rest.split(':');
    let Some(host) = parts.next() else {
        return false;
    };
    let host_ok = host.eq_ignore_ascii_case("127.0.0.1") || host.eq_ignore_ascii_case("localhost");
    if !host_ok {
        return false;
    }
    match parts.next() {
        None => true,
        Some(port) => valid_origin_port(port) && parts.next().is_none(),
    }
}

fn origin_forbidden_response() -> HttpResponse {
    HttpResponse::json(
        403,
        &JsonValue::obj(vec![field(
            "error",
            JsonValue::obj(vec![
                field("code", JsonValue::str("origin_forbidden")),
                field(
                    "message",
                    JsonValue::str("Origin header not allowed (DNS rebinding protection)"),
                ),
            ]),
        )]),
    )
}

fn method_not_allowed_response() -> HttpResponse {
    HttpResponse::json(
        405,
        &JsonValue::obj(vec![field(
            "error",
            JsonValue::obj(vec![
                field("code", JsonValue::str("method_not_allowed")),
                field(
                    "message",
                    JsonValue::str("Only POST is supported for Streamable HTTP MCP; standalone SSE GET is not offered."),
                ),
            ]),
        )]),
    )
    .with_header("Allow", "POST")
}

fn http_rpc_error(status: u16, code: i64, message: &str) -> HttpResponse {
    HttpResponse::json(status, &rpc_error(&JsonValue::Null, code, message, None))
}

fn next_session_id() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        SESSION_COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Handles an MCP Streamable HTTP POST request, including DNS-rebinding Origin checks.
pub fn handle_mcp_http_post(
    executor: &dyn McpExecutor,
    req: &HttpRequest,
    ctx: &mut McpSessionContext,
) -> HttpResponse {
    if let Some(origin) = req.origin() {
        if !mcp_origin_allowed(origin) {
            return origin_forbidden_response();
        }
    }
    if req.method != "POST" {
        return method_not_allowed_response();
    }
    if let Some(ct) = req.content_type() {
        if !ct.to_ascii_lowercase().contains("application/json") {
            return http_rpc_error(
                415,
                JSONRPC_INVALID_REQUEST,
                "Unsupported Content-Type: expected application/json",
            );
        }
    }
    if let Some(accept) = req.header("accept") {
        let lower = accept.to_ascii_lowercase();
        if !lower.contains("application/json")
            && !lower.contains("*/*")
            && !lower.contains("text/event-stream")
        {
            return http_rpc_error(
                406,
                JSONRPC_INVALID_REQUEST,
                "Accept header must allow application/json or text/event-stream",
            );
        }
    }

    let Ok(text) = std::str::from_utf8(&req.body) else {
        return http_rpc_error(400, JSONRPC_PARSE_ERROR, "Parse error");
    };
    let Ok(body) = parse_json(text) else {
        return http_rpc_error(400, JSONRPC_PARSE_ERROR, "Parse error");
    };

    if let Some(header_method) = req.header("mcp-method") {
        if let Some(body_method) = body.get("method").and_then(JsonValue::as_str) {
            if header_method != body_method {
                return http_rpc_error(400, JSONRPC_INVALID_REQUEST, "Mcp-Method header mismatch");
            }
        }
    }

    if let Some(header_ver) = req.header("mcp-protocol-version") {
        if !SUPPORTED_PROTOCOL_VERSIONS.contains(&header_ver) {
            return http_rpc_error(
                400,
                JSONRPC_INVALID_REQUEST,
                "Unsupported Mcp-Protocol-Version header",
            );
        }
        if body.get("method").and_then(JsonValue::as_str) != Some("initialize") {
            ctx.protocol_version = header_ver.to_string();
        }
    }

    if let JsonValue::Array(items) = &body {
        if items.is_empty() {
            return http_rpc_error(400, JSONRPC_INVALID_REQUEST, "Invalid Request: empty batch");
        }
        let responses: Vec<JsonValue> = items
            .iter()
            .filter_map(|item| handle_json_rpc_message(executor, item, ctx))
            .collect();
        if responses.is_empty() {
            return HttpResponse::empty(202);
        }
        return HttpResponse::json(200, &JsonValue::arr(responses));
    }

    if !body.is_object() {
        return http_rpc_error(
            400,
            JSONRPC_INVALID_REQUEST,
            "Invalid Request: expected JSON-RPC object",
        );
    }
    let is_initialize_body = body.get("method").and_then(JsonValue::as_str) == Some("initialize");
    let Some(resp) = handle_json_rpc_message(executor, &body, ctx) else {
        return HttpResponse::empty(202);
    };

    let mut http_resp =
        HttpResponse::json(200, &resp).with_header("Mcp-Protocol-Version", &ctx.protocol_version);
    let requested_session = req.header("mcp-session-id").map(str::to_string);
    if is_initialize_body && ctx.session_id.is_none() {
        ctx.session_id = requested_session
            .clone()
            .or_else(|| Some(next_session_id()));
    } else if ctx.session_id.is_none() {
        ctx.session_id = requested_session;
    }
    if let Some(sid) = &ctx.session_id {
        http_resp = http_resp.with_header("Mcp-Session-Id", sid);
    }
    http_resp
}

/// Handles non-POST MCP Streamable HTTP verbs (never opens an empty hanging SSE stream).
pub fn handle_mcp_http_other_method(req: &HttpRequest) -> HttpResponse {
    if let Some(origin) = req.origin() {
        if !mcp_origin_allowed(origin) {
            return origin_forbidden_response();
        }
    }
    match req.method.as_str() {
        "DELETE" => HttpResponse::empty(200),
        "GET" | "OPTIONS" => method_not_allowed_response(),
        _ => method_not_allowed_response(),
    }
}

fn decode_component(input: &str, plus_as_space: bool) -> io::Result<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "truncated percent escape",
                    ));
                }
                let hi = (bytes[i + 1] as char).to_digit(16);
                let lo = (bytes[i + 2] as char).to_digit(16);
                let (Some(h), Some(l)) = (hi, lo) else {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid percent escape",
                    ));
                };
                out.push(((h << 4) | l) as u8);
                i += 3;
            }
            b'+' if plus_as_space => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "non-UTF8 URL component"))
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

struct McpHttpHead {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body_len: usize,
}

fn parse_mcp_http_request_head(head_bytes: &[u8]) -> io::Result<McpHttpHead> {
    let header_text = std::str::from_utf8(head_bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "non-UTF8 HTTP headers"))?;
    let normalized = header_text.replace("\r\n", "\n");
    let mut lines = normalized.split('\n');
    let request_line = lines
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing request line"))?;
    let mut rl = request_line.split_whitespace();
    let (Some(method), Some(target), Some(version), None) =
        (rl.next(), rl.next(), rl.next(), rl.next())
    else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "malformed HTTP request line",
        ));
    };
    if !version.starts_with("HTTP/1.") || method.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported HTTP method or version",
        ));
    }
    let (raw_path, raw_query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };
    let path = decode_component(raw_path, false)?;
    let mut query = Vec::new();
    if let Some(q) = raw_query {
        for pair in q.split('&').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            query.push((decode_component(k, true)?, decode_component(v, true)?));
        }
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    let mut content_length: Option<usize> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "folded HTTP header rejected",
            ));
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "malformed HTTP header line",
            ));
        };
        let lname = name.trim().to_ascii_lowercase();
        let val = value.trim().to_string();
        if lname == "content-length" {
            if content_length.is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "duplicate Content-Length rejected",
                ));
            }
            content_length = Some(val.parse::<usize>().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "invalid Content-Length")
            })?);
        }
        if lname == "transfer-encoding" && !val.eq_ignore_ascii_case("identity") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "only identity Transfer-Encoding supported",
            ));
        }
        headers.push((lname, val));
    }

    let te_present = headers.iter().any(|(k, _)| k == "transfer-encoding");
    if te_present && content_length.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Content-Length with Transfer-Encoding rejected",
        ));
    }
    let body_len = content_length.unwrap_or(0);
    if body_len > MAX_HTTP_BODY_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "HTTP body exceeds 8 MiB limit",
        ));
    }

    Ok(McpHttpHead {
        method: method.to_string(),
        path,
        query,
        headers,
        body_len,
    })
}

/// Reads exactly ONE MCP HTTP request from a persistent `BufRead` and consumes
/// only its header bytes plus `Content-Length` body bytes, leaving any pipelined
/// bytes in the reader for subsequent requests. Returns `Ok(None)` on clean EOF
/// at a request boundary (before reading any byte of a next request).
pub fn try_read_mcp_http_request_buffered<R: BufRead>(
    reader: &mut R,
) -> io::Result<Option<HttpRequest>> {
    let mut buf = Vec::with_capacity(4096);
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if buf.is_empty() {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "EOF before complete HTTP headers",
            ));
        }

        let mut candidate = Vec::with_capacity(buf.len() + available.len());
        candidate.extend_from_slice(&buf);
        candidate.extend_from_slice(available);
        let found = find_subslice(&candidate, b"\r\n\r\n")
            .map(|pos| (pos, 4))
            .or_else(|| find_subslice(&candidate, b"\n\n").map(|pos| (pos, 2)));

        if let Some((header_pos, delim_len)) = found {
            if header_pos > MAX_HTTP_HEADER_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "HTTP header block exceeds 64 KiB",
                ));
            }
            let header_end = header_pos + delim_len;
            let take_from_available = header_end.saturating_sub(buf.len());
            buf.extend_from_slice(&available[..take_from_available]);
            reader.consume(take_from_available);

            let head = parse_mcp_http_request_head(&buf[..header_pos])?;
            let mut body = vec![0u8; head.body_len];
            if let Err(e) = reader.read_exact(&mut body) {
                if e.kind() == io::ErrorKind::UnexpectedEof {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "EOF before complete HTTP body",
                    ));
                }
                return Err(e);
            }
            return Ok(Some(HttpRequest {
                method: head.method,
                path: head.path,
                query: head.query,
                headers: head.headers,
                body,
            }));
        }

        let consumed_len = available.len();
        buf.extend_from_slice(available);
        reader.consume(consumed_len);
        if buf.len() > MAX_HTTP_HEADER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HTTP header block exceeds 64 KiB",
            ));
        }
    }
}

/// Exact-framed, non-overreading MCP HTTP request reader over a persistent
/// `BufRead` (used by keep-alive loops and directly by single-request callers).
pub fn read_mcp_http_request_buffered<R: BufRead>(reader: &mut R) -> io::Result<HttpRequest> {
    match try_read_mcp_http_request_buffered(reader)? {
        Some(req) => Ok(req),
        None => Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "EOF before complete HTTP headers",
        )),
    }
}

/// Self-contained HTTP/1.x Content-Length request reader for MCP Streamable HTTP.
pub fn read_mcp_http_request(stream: &mut TcpStream) -> io::Result<HttpRequest> {
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = io::BufReader::new(stream);
    read_mcp_http_request_buffered(&mut reader)
}

fn write_stdio_json(out: &mut impl Write, value: &JsonValue) -> io::Result<()> {
    out.write_all(value.to_json_string().as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()
}

/// Runs newline-delimited JSON-RPC over stdio until EOF.
/// STDOUT MUST carry only compact JSON-RPC messages, one per line; all logs go
/// to STDERR.
pub fn run_stdio_server(executor: &dyn McpExecutor) -> io::Result<()> {
    eprintln!("aiweb-mcp: stdio JSON-RPC server ready (no banners on stdout)");
    let stdin = io::stdin();
    let mut reader = io::BufReader::new(stdin.lock());
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut ctx = McpSessionContext::default();

    loop {
        let mut line = Vec::new();
        let n = reader.read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        while line.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
            line.pop();
        }
        if line.iter().all(|b| b.is_ascii_whitespace()) {
            continue;
        }
        if line.len() > MAX_STDIO_LINE_BYTES {
            write_stdio_json(
                &mut out,
                &rpc_error(
                    &JsonValue::Null,
                    JSONRPC_INVALID_REQUEST,
                    "Invalid Request: line exceeds 16 MiB limit",
                    None,
                ),
            )?;
            continue;
        }
        let parsed = std::str::from_utf8(&line)
            .map_err(|e| e.to_string())
            .and_then(|s| parse_json(s).map_err(|e| e.to_string()));
        let msg = match parsed {
            Ok(v) => v,
            Err(_) => {
                write_stdio_json(
                    &mut out,
                    &rpc_error(&JsonValue::Null, JSONRPC_PARSE_ERROR, "Parse error", None),
                )?;
                continue;
            }
        };
        match msg {
            JsonValue::Array(items) => {
                if items.is_empty() {
                    write_stdio_json(
                        &mut out,
                        &rpc_error(
                            &JsonValue::Null,
                            JSONRPC_INVALID_REQUEST,
                            "Invalid Request: empty batch",
                            None,
                        ),
                    )?;
                    continue;
                }
                let responses: Vec<JsonValue> = items
                    .iter()
                    .filter_map(|m| handle_json_rpc_message(executor, m, &mut ctx))
                    .collect();
                if !responses.is_empty() {
                    write_stdio_json(&mut out, &JsonValue::arr(responses))?;
                }
            }
            single => {
                if let Some(resp) = handle_json_rpc_message(executor, &single, &mut ctx) {
                    write_stdio_json(&mut out, &resp)?;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_tools::{format_tool_error_result, PoolMcpExecutor};

    fn sample_request(method: &str, params: JsonValue, id: i64) -> JsonValue {
        JsonValue::obj(vec![
            field("jsonrpc", JsonValue::str("2.0")),
            field("id", JsonValue::num_i64(id)),
            field("method", JsonValue::str(method)),
            field("params", params),
        ])
    }

    fn http_post(executor: &dyn McpExecutor, body: &str, headers: &[(&str, &str)]) -> HttpResponse {
        let mut all_headers = vec![("content-type".to_string(), "application/json".to_string())];
        for (k, v) in headers {
            all_headers.retain(|(existing, _)| !existing.eq_ignore_ascii_case(k));
            all_headers.push((k.to_string(), v.to_string()));
        }
        let req = HttpRequest {
            method: "POST".into(),
            path: "/mcp".into(),
            query: vec![],
            headers: all_headers,
            body: body.as_bytes().to_vec(),
        };
        handle_mcp_http_post(executor, &req, &mut McpSessionContext::default())
    }

    #[test]
    fn initialize_negotiation_notifications_ping_and_discover() {
        let exec = |_name: &str, _args: &JsonValue| JsonValue::obj(vec![]);
        let mut ctx = McpSessionContext::default();
        let init = handle_json_rpc_message(
            &exec,
            &sample_request(
                "initialize",
                JsonValue::obj(vec![field("protocolVersion", JsonValue::str("2025-11-25"))]),
                1,
            ),
            &mut ctx,
        )
        .unwrap();
        let result = init.get("result").unwrap();
        assert_eq!(
            result.get("protocolVersion").and_then(JsonValue::as_str),
            Some("2025-11-25")
        );
        assert_eq!(
            result
                .get("serverInfo")
                .and_then(|s| s.get("name"))
                .and_then(JsonValue::as_str),
            Some(SERVER_NAME)
        );
        assert_eq!(
            result
                .get("serverInfo")
                .and_then(|s| s.get("version"))
                .and_then(JsonValue::as_str),
            Some("0.1.0")
        );
        assert!(result
            .get("capabilities")
            .and_then(|c| c.get("tools"))
            .is_some());
        assert!(result
            .get("capabilities")
            .and_then(|c| c.get("resources"))
            .is_some());
        assert!(result
            .get("capabilities")
            .and_then(|c| c.get("prompts"))
            .is_some());
        assert!(result
            .get("instructions")
            .and_then(JsonValue::as_str)
            .is_some());
        assert!(ctx.initialized && ctx.protocol_version == "2025-11-25");

        let fallback = handle_json_rpc_message(
            &exec,
            &sample_request(
                "initialize",
                JsonValue::obj(vec![field("protocolVersion", JsonValue::str("1999-01-01"))]),
                2,
            ),
            &mut ctx,
        )
        .unwrap();
        assert_eq!(
            fallback
                .get("result")
                .and_then(|r| r.get("protocolVersion"))
                .and_then(JsonValue::as_str),
            Some(DEFAULT_PROTOCOL_VERSION)
        );

        let notif = JsonValue::obj(vec![
            field("jsonrpc", JsonValue::str("2.0")),
            field("method", JsonValue::str("notifications/initialized")),
        ]);
        assert!(handle_json_rpc_message(&exec, &notif, &mut ctx).is_none());
        let custom_notif = sample_request("custom", JsonValue::obj(vec![]), 3);
        let no_id = JsonValue::obj(vec![
            field("jsonrpc", JsonValue::str("2.0")),
            field("method", JsonValue::str("tools/list")),
        ]);
        assert!(handle_json_rpc_message(&exec, &no_id, &mut ctx).is_none());
        let _ = custom_notif;

        let ping = handle_json_rpc_message(
            &exec,
            &sample_request("ping", JsonValue::obj(vec![]), 4),
            &mut ctx,
        )
        .unwrap();
        assert!(ping.get("result").unwrap().as_object().unwrap().is_empty());

        let discover = handle_json_rpc_message(
            &exec,
            &sample_request("server/discover", JsonValue::obj(vec![]), 5),
            &mut ctx,
        )
        .unwrap();
        let dr = discover.get("result").unwrap();
        assert_eq!(
            dr.get("protocolVersion").and_then(JsonValue::as_str),
            Some("2026-07-28")
        );
        assert_eq!(
            dr.get("supportedVersions")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            SUPPORTED_PROTOCOL_VERSIONS.len()
        );

        let fresh = &mut McpSessionContext::default();
        let listed = handle_json_rpc_message(
            &exec,
            &sample_request("tools/list", JsonValue::obj(vec![]), 6),
            fresh,
        )
        .unwrap();
        let lr = listed.get("result").unwrap();
        assert_eq!(lr.get("tools").unwrap().as_array().unwrap().len(), 31);
        assert_eq!(
            lr.get("resultType").and_then(JsonValue::as_str),
            Some("complete")
        );
        assert_eq!(lr.get("ttlMs").and_then(JsonValue::as_u64), Some(3_600_000));
        assert_eq!(
            lr.get("cacheScope").and_then(JsonValue::as_str),
            Some("private")
        );
    }

    #[test]
    fn tools_list_cursor_policy_rejects_nonempty_and_ignores_other_params() {
        let exec = |_name: &str, _args: &JsonValue| JsonValue::obj(vec![]);
        let mut ctx = McpSessionContext::default();

        for (i, bad_cursor) in [
            JsonValue::str("abc"),
            JsonValue::str(" "),
            JsonValue::num_i64(0),
            JsonValue::Bool(false),
        ]
        .into_iter()
        .enumerate()
        {
            let resp = handle_json_rpc_message(
                &exec,
                &sample_request(
                    "tools/list",
                    JsonValue::obj(vec![field("cursor", bad_cursor)]),
                    200 + i as i64,
                ),
                &mut ctx,
            )
            .unwrap();
            assert_eq!(
                resp.get("error")
                    .and_then(|e| e.get("code"))
                    .and_then(JsonValue::as_i64),
                Some(JSONRPC_INVALID_PARAMS)
            );
            assert!(resp.get("result").is_none());
            let msg = resp
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            assert!(msg.contains("cursor") && msg.contains("Invalid params"));
        }

        for params in [
            None,
            Some(JsonValue::obj(vec![])),
            Some(JsonValue::obj(vec![field("cursor", JsonValue::str(""))])),
            Some(JsonValue::obj(vec![field("cursor", JsonValue::Null)])),
            Some(JsonValue::obj(vec![
                field("cursor", JsonValue::str("")),
                field("unknown_future_param", JsonValue::Bool(true)),
            ])),
        ] {
            let mut req = JsonValue::obj(vec![
                field("jsonrpc", JsonValue::str("2.0")),
                field("id", JsonValue::num_u64(300)),
                field("method", JsonValue::str("tools/list")),
            ]);
            if let Some(p) = params {
                req = JsonValue::obj(vec![
                    field("jsonrpc", JsonValue::str("2.0")),
                    field("id", JsonValue::num_u64(300)),
                    field("method", JsonValue::str("tools/list")),
                    field("params", p),
                ]);
            }
            let resp = handle_json_rpc_message(&exec, &req, &mut ctx).unwrap();
            assert!(resp.get("error").is_none(), "{resp}");
            let result = resp.get("result").unwrap();
            assert_eq!(result.get("tools").unwrap().as_array().unwrap().len(), 31);
            assert!(result.get("nextCursor").is_none());
            assert_eq!(
                result.get("resultType").and_then(JsonValue::as_str),
                Some("complete")
            );
        }
    }

    #[test]
    fn tools_call_and_rpc_error_paths_keep_tool_errors_as_results() {
        let exec = |name: &str, args: &JsonValue| {
            format_tool_error_result(&PoolError::new(
                "unsupported_operation",
                format!("{name} rejected: {}", args.to_json_string()),
            ))
        };
        let mut ctx = McpSessionContext::default();
        let called = handle_json_rpc_message(
            &exec,
            &sample_request(
                "tools/call",
                JsonValue::obj(vec![
                    field("name", JsonValue::str("browser_click")),
                    field("arguments", JsonValue::obj(vec![])),
                ]),
                10,
            ),
            &mut ctx,
        )
        .unwrap();
        assert!(called.get("error").is_none());
        assert_eq!(
            called
                .get("result")
                .and_then(|r| r.get("isError"))
                .and_then(JsonValue::as_bool),
            Some(true)
        );

        for bad in [
            sample_request("tools/call", JsonValue::obj(vec![]), 11),
            sample_request(
                "tools/call",
                JsonValue::obj(vec![
                    field("name", JsonValue::str("")),
                    field("arguments", JsonValue::obj(vec![])),
                ]),
                12,
            ),
            sample_request(
                "tools/call",
                JsonValue::obj(vec![
                    field("name", JsonValue::str("x")),
                    field("arguments", JsonValue::arr(vec![])),
                ]),
                13,
            ),
            sample_request("tools/list", JsonValue::arr(vec![]), 14),
        ] {
            let resp = handle_json_rpc_message(&exec, &bad, &mut ctx).unwrap();
            assert_eq!(
                resp.get("error")
                    .and_then(|e| e.get("code"))
                    .and_then(JsonValue::as_i64),
                Some(-32602)
            );
        }
        let unknown = handle_json_rpc_message(
            &exec,
            &sample_request("bogus/method", JsonValue::obj(vec![]), 15),
            &mut ctx,
        )
        .unwrap();
        assert_eq!(
            unknown
                .get("error")
                .and_then(|e| e.get("code"))
                .and_then(JsonValue::as_i64),
            Some(-32601)
        );

        let non_obj = handle_json_rpc_message(&exec, &JsonValue::str("nope"), &mut ctx).unwrap();
        assert_eq!(
            non_obj
                .get("error")
                .and_then(|e| e.get("code"))
                .and_then(JsonValue::as_i64),
            Some(-32600)
        );
        let bad_ver = JsonValue::obj(vec![
            field("jsonrpc", JsonValue::str("1.0")),
            field("id", JsonValue::num_i64(99)),
            field("method", JsonValue::str("ping")),
        ]);
        let bv = handle_json_rpc_message(&exec, &bad_ver, &mut ctx).unwrap();
        assert_eq!(bv.get("id").and_then(JsonValue::as_i64), Some(99));
        assert_eq!(
            bv.get("error")
                .and_then(|e| e.get("code"))
                .and_then(JsonValue::as_i64),
            Some(-32600)
        );
    }

    #[test]
    fn resources_and_prompts_rpc_paths() {
        let pool = crate::headless_pool::HeadlessPool::new();
        let exec = PoolMcpExecutor(pool);
        let mut ctx = McpSessionContext::default();
        for method in ["resources/list", "resources/templates/list", "prompts/list"] {
            let r = handle_json_rpc_message(
                &exec,
                &sample_request(method, JsonValue::obj(vec![]), 20),
                &mut ctx,
            )
            .unwrap();
            assert!(
                r.get("result").is_some() && r.get("error").is_none(),
                "{method}"
            );
        }
        for (uri, ok) in [
            ("aiweb://capabilities", true),
            ("aiweb://boundary", true),
            ("aiweb://unknown", false),
        ] {
            let r = handle_json_rpc_message(
                &exec,
                &sample_request(
                    "resources/read",
                    JsonValue::obj(vec![field("uri", JsonValue::str(uri))]),
                    21,
                ),
                &mut ctx,
            )
            .unwrap();
            assert_eq!(r.get("error").is_none(), ok, "{uri}");
            if !ok {
                assert_eq!(
                    r.get("error")
                        .and_then(|e| e.get("code"))
                        .and_then(JsonValue::as_i64),
                    Some(-32602)
                );
            }
        }
        let gp = handle_json_rpc_message(
            &exec,
            &sample_request(
                "prompts/get",
                JsonValue::obj(vec![
                    field("name", JsonValue::str("browse_and_extract")),
                    field(
                        "arguments",
                        JsonValue::obj(vec![field("url", JsonValue::str("about:blank"))]),
                    ),
                ]),
                22,
            ),
            &mut ctx,
        )
        .unwrap();
        assert!(gp.get("result").and_then(|r| r.get("messages")).is_some());
        let missing = handle_json_rpc_message(
            &exec,
            &sample_request(
                "prompts/get",
                JsonValue::obj(vec![field("name", JsonValue::str("unknown"))]),
                23,
            ),
            &mut ctx,
        )
        .unwrap();
        assert_eq!(
            missing
                .get("error")
                .and_then(|e| e.get("code"))
                .and_then(JsonValue::as_i64),
            Some(-32602)
        );
    }

    #[test]
    fn http_origin_content_type_headers_batch_and_methods_guards() {
        assert!(mcp_origin_allowed("http://127.0.0.1:9999"));
        assert!(mcp_origin_allowed("http://localhost"));
        assert!(mcp_origin_allowed("https://[::1]:8443"));
        for bad in [
            "http://evil.com",
            "http://127.0.0.1@evil.com",
            "http://localhost:0",
            "http://localhost:1/x",
        ] {
            assert!(!mcp_origin_allowed(bad), "{bad} must be rejected");
        }

        let exec = |_name: &str, _args: &JsonValue| {
            JsonValue::obj(vec![field("ok", JsonValue::Bool(true))])
        };
        assert_eq!(
            http_post(&exec, r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#, &[]).status,
            200
        );
        for origin in ["http://127.0.0.1:9999", "http://localhost"] {
            assert_eq!(
                http_post(
                    &exec,
                    r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
                    &[("Origin", origin)]
                )
                .status,
                200
            );
        }
        for origin in ["http://evil.com", "http://127.0.0.1@evil.com"] {
            let resp = http_post(
                &exec,
                r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
                &[("Origin", origin)],
            );
            assert_eq!(resp.status, 403);
            assert!(String::from_utf8_lossy(&resp.body).contains("origin_forbidden"));
        }
        let notif = http_post(
            &exec,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &[],
        );
        assert_eq!(notif.status, 202);
        assert!(notif.body.is_empty());

        let ct = http_post(&exec, "{}", &[("Content-Type", "text/plain")]);
        assert_eq!(ct.status, 415);
        let acc = http_post(
            &exec,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
            &[("Accept", "text/plain")],
        );
        assert_eq!(acc.status, 406);

        let mismatch = http_post(
            &exec,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
            &[("Mcp-Method", "tools/list")],
        );
        assert_eq!(mismatch.status, 400);
        assert!(String::from_utf8_lossy(&mismatch.body).contains("Mcp-Method header mismatch"));
        let matching = http_post(
            &exec,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
            &[("Mcp-Method", "ping")],
        );
        assert_eq!(matching.status, 200);
        let bad_ver = http_post(
            &exec,
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#,
            &[("Mcp-Protocol-Version", "1900-01-01")],
        );
        assert_eq!(bad_ver.status, 400);

        let bad_json = http_post(&exec, "{broken", &[]);
        assert_eq!(bad_json.status, 400);
        assert!(String::from_utf8_lossy(&bad_json.body).contains("-32700"));

        let batch = http_post(
            &exec,
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"}]"#,
            &[],
        );
        assert_eq!(batch.status, 200);
        let parsed = parse_json(&String::from_utf8_lossy(&batch.body)).unwrap();
        assert_eq!(parsed.as_array().unwrap().len(), 1);

        let all_notif = http_post(
            &exec,
            r#"[{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","method":"notifications/cancelled"}]"#,
            &[],
        );
        assert_eq!(all_notif.status, 202);
        assert_eq!(http_post(&exec, "[]", &[]).status, 400);

        for (method, expected) in [("GET", 405), ("OPTIONS", 405), ("DELETE", 200)] {
            let req = HttpRequest {
                method: method.into(),
                path: "/mcp".into(),
                query: vec![],
                headers: vec![],
                body: vec![],
            };
            let resp = crate::mcp_protocol::handle_mcp_http_other_method(&req);
            assert_eq!(resp.status, expected);
            if method != "DELETE" {
                assert!(resp
                    .extra_headers
                    .iter()
                    .any(|(k, v)| k == "Allow" && v == "POST"));
            }
        }
        let evil_get = HttpRequest {
            method: "GET".into(),
            path: "/mcp".into(),
            query: vec![],
            headers: vec![("origin".into(), "http://evil.example".into())],
            body: vec![],
        };
        assert_eq!(handle_mcp_http_other_method(&evil_get).status, 403);
    }
}
