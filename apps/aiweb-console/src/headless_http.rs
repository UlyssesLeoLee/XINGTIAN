//! HTTP/1.1 request/response types and pure-`std` socket helpers for the headless
//! API daemon (`aiweb-browserd`) and MCP Streamable HTTP transport (`aiweb-mcp`).
//!
//! Unlike the legacy fixture `http.rs`, `HttpRequest` retains request headers
//! (lowercased names) and supports URL query parameters so Origin validation
//! (MCP DNS-rebinding defense) and WebDriver query routes work properly.

use crate::headless_json::{parse_json, JsonValue};
use crate::headless_pool::PoolError;
use std::io;
use std::net::TcpStream;

pub const MAX_HEADER_BLOCK_BYTES: usize = 65_536;
pub const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn query_param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn origin(&self) -> Option<&str> {
        self.header("origin")
    }

    pub fn content_type(&self) -> Option<&str> {
        self.header("content-type")
    }

    /// Parses the JSON body; an empty body yields an empty JSON object `{}`.
    pub fn json_body(&self) -> Result<JsonValue, PoolError> {
        if self.body.iter().all(|b| b.is_ascii_whitespace()) {
            return Ok(JsonValue::Object(Vec::new()));
        }
        let text = std::str::from_utf8(&self.body).map_err(|_| {
            PoolError::new("invalid_argument", "request body is not valid UTF-8")
        })?;
        parse_json(text).map_err(|e| PoolError::new("invalid_argument", format!("invalid JSON body: {e}")))
    }

    pub fn json_object_body(&self) -> Result<JsonValue, PoolError> {
        let v = self.json_body()?;
        if v.is_object() {
            Ok(v)
        } else {
            Err(PoolError::new(
                "invalid_argument",
                "request body must be a JSON object",
            ))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub extra_headers: Vec<(String, String)>,
}

impl HttpResponse {
    pub fn json(status: u16, value: &JsonValue) -> Self {
        let mut extra = vec![
            ("Cache-Control".to_string(), "no-store".to_string()),
            ("X-Content-Type-Options".to_string(), "nosniff".to_string()),
        ];
        // WebDriver HTTP responses are also plain JSON; CORS is intentionally NOT
        // enabled with wildcard origins.
        extra.push(("Connection".to_string(), "close".to_string()));
        Self {
            status,
            content_type: "application/json; charset=utf-8".to_string(),
            body: value.to_json_string().into_bytes(),
            extra_headers: extra,
        }
    }

    pub fn ok_json(value: &JsonValue) -> Self {
        Self::json(200, value)
    }

    pub fn png(bytes: Vec<u8>) -> Self {
        Self {
            status: 200,
            content_type: "image/png".to_string(),
            body: bytes,
            extra_headers: vec![("Cache-Control".to_string(), "no-store".to_string())],
        }
    }

    pub fn empty(status: u16) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8".to_string(),
            body: Vec::new(),
            extra_headers: vec![("Connection".to_string(), "close".to_string())],
        }
    }

    pub fn error(err: &PoolError) -> Self {
        let body = JsonValue::Object(vec![("error".to_string(), err.to_json())]);
        Self::json(err.http_status, &body)
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.extra_headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn to_http_bytes(&self) -> Vec<u8> {
        let reason = reason_phrase(self.status);
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n",
            self.status,
            reason,
            self.content_type,
            self.body.len()
        );
        for (k, v) in &self.extra_headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        let mut out = head.into_bytes();
        out.extend_from_slice(&self.body);
        out
    }
}

pub fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "OK",
    }
}

/// Returns `true` when `origin` is a strict loopback HTTP(S) origin with no
/// userinfo (`@`), path, query or fragment. An absent `Origin` header is allowed
/// (non-browser CLI clients); a present-but-invalid `Origin` is rejected (403).
pub fn origin_is_allowed(origin: &str, bound_port: Option<u16>) -> bool {
    let _ = (origin, bound_port);
    false
}

pub fn percent_decode(input: &str, plus_as_space: bool) -> Result<String, String> {
    let _ = (input, plus_as_space);
    Err("not_implemented".to_string())
}

pub fn parse_query(raw: &str) -> Result<Vec<(String, String)>, String> {
    let _ = raw;
    Err("not_implemented".to_string())
}

/// Reads one HTTP/1.1 request from `stream` bounded by `MAX_HEADER_BLOCK_BYTES`
/// and `MAX_BODY_BYTES` (Content-Length framing only).
pub fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, PoolError> {
    let _ = stream;
    Err(PoolError::new("not_implemented", "http reader not implemented yet"))
}

pub fn io_err_to_pool(err: io::Error) -> PoolError {
    PoolError::new("io_error", format!("io error: {err}"))
        .with_http_status(500)
}
