//! HTTP/1.1 request/response types and pure-`std` socket helpers for the headless
//! API daemon (`aiweb-browserd`) and MCP Streamable HTTP transport (`aiweb-mcp`).
//!
//! Unlike the legacy fixture `http.rs`, `HttpRequest` retains request headers
//! (lowercased names) and supports URL query parameters so Origin validation
//! (MCP DNS-rebinding defense) and WebDriver query routes work properly.

use crate::headless_json::{parse_json, JsonValue};
use crate::headless_pool::PoolError;
use std::io::{self, BufRead, BufReader};
use std::net::TcpStream;
use std::time::Duration;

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

    /// Returns whether an HTTP/1.1 request wants to keep the connection open:
    /// a `close` token in any `Connection` header disables it, otherwise enabled.
    /// For protocol-version-aware keep-alive decisions (HTTP/1.0 defaults to
    /// close), use [`connection_should_keep_alive`].
    pub fn wants_keep_alive(&self) -> bool {
        !connection_header_has_token(&self.headers, "close")
    }

    /// Parses the JSON body; an empty body yields an empty JSON object `{}`.
    pub fn json_body(&self) -> Result<JsonValue, PoolError> {
        if self.body.iter().all(|b| b.is_ascii_whitespace()) {
            return Ok(JsonValue::Object(Vec::new()));
        }
        let text = std::str::from_utf8(&self.body)
            .map_err(|_| PoolError::new("invalid_argument", "request body is not valid UTF-8"))?;
        parse_json(text)
            .map_err(|e| PoolError::new("invalid_argument", format!("invalid JSON body: {e}")))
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
        self.extra_headers
            .push((name.to_string(), value.to_string()));
        self
    }

    /// Sets the `Connection` header to `keep-alive` or `close`, replacing any
    /// existing `Connection` entry case-insensitively (never duplicating it).
    pub fn set_connection_keep_alive(&mut self, keep_alive: bool) {
        let value = if keep_alive { "keep-alive" } else { "close" };
        let mut found = false;
        self.extra_headers.retain_mut(|(name, existing)| {
            if name.eq_ignore_ascii_case("connection") {
                if found {
                    return false;
                }
                found = true;
                *existing = value.to_string();
            }
            true
        });
        if !found {
            self.extra_headers
                .push(("Connection".to_string(), value.to_string()));
        }
    }

    pub fn with_keep_alive(mut self, keep_alive: bool) -> Self {
        self.set_connection_keep_alive(keep_alive);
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

/// Case-insensitive comma-separated token lookup across all `Connection` headers.
pub fn connection_header_has_token(headers: &[(String, String)], token: &str) -> bool {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("connection"))
        .flat_map(|(_, v)| v.split(','))
        .any(|part| part.trim().eq_ignore_ascii_case(token))
}

/// RFC 9112 section 9.1 keep-alive rule: `close` always wins; HTTP/1.1 defaults
/// to persistent unless `close` appears; HTTP/1.0 requires `keep-alive`.
pub fn connection_should_keep_alive(version: &str, headers: &[(String, String)]) -> bool {
    if connection_header_has_token(headers, "close") {
        return false;
    }
    if version.eq_ignore_ascii_case("HTTP/1.0") {
        connection_header_has_token(headers, "keep-alive")
    } else {
        true
    }
}

pub fn request_wants_keep_alive(req: &HttpRequest) -> bool {
    req.wants_keep_alive()
}

pub fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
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
///
/// `bound_port` is informational only: any valid loopback port `1..=65535` (or no
/// explicit port) is accepted because local browser pages/tools may run on a
/// different loopback port than `aiweb-browserd`. DNS-rebinding defense relies on
/// pinning the host itself to `127.0.0.1`, `localhost` or bracketed `[::1]` and
/// refusing userinfo, extra labels, paths, queries and fragments.
pub fn origin_is_allowed(origin: &str, bound_port: Option<u16>) -> bool {
    let _ = bound_port;
    if origin.is_empty() || origin.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let rest = if let Some(r) = origin.strip_prefix("http://") {
        r
    } else if let Some(r) = origin.strip_prefix("https://") {
        r
    } else {
        return false;
    };
    if rest.is_empty()
        || rest.contains('@')
        || rest.contains('/')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('\\')
    {
        return false;
    }
    if let Some(after_bracket) = rest.strip_prefix('[') {
        let Some(close) = after_bracket.find(']') else {
            return false;
        };
        if &after_bracket[..close] != "::1" {
            return false;
        }
        let tail = &after_bracket[close + 1..];
        if tail.is_empty() {
            return true;
        }
        let Some(port_str) = tail.strip_prefix(':') else {
            return false;
        };
        return valid_origin_port(port_str);
    }
    let mut parts = rest.split(':');
    let Some(host) = parts.next() else {
        return false;
    };
    let port_part = parts.next();
    if parts.next().is_some() {
        return false; // bare IPv6 or multiple colons rejected
    }
    if !(host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1") {
        return false;
    }
    match port_part {
        Some(p) => valid_origin_port(p),
        None => true,
    }
}

fn valid_origin_port(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u32>().is_ok_and(|p| (1..=65535).contains(&p))
}

pub fn percent_decode(input: &str, plus_as_space: bool) -> Result<String, String> {
    fn hex_val(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(format!("truncated percent escape at byte {i}"));
                }
                let hi = hex_val(bytes[i + 1])
                    .ok_or_else(|| format!("invalid percent hex at byte {}", i + 1))?;
                let lo = hex_val(bytes[i + 2])
                    .ok_or_else(|| format!("invalid percent hex at byte {}", i + 2))?;
                out.push((hi << 4) | lo);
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
    String::from_utf8(out).map_err(|_| "percent-decoded value is not valid UTF-8".to_string())
}

pub fn parse_query(raw: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    if raw.is_empty() {
        return Ok(out);
    }
    for segment in raw.split('&') {
        if segment.is_empty() {
            continue;
        }
        let (k, v) = match segment.split_once('=') {
            Some((k, v)) => (k, v),
            None => (segment, ""),
        };
        let key = percent_decode(k, true).map_err(|e| format!("query key decode failed: {e}"))?;
        let value =
            percent_decode(v, true).map_err(|e| format!("query value decode failed: {e}"))?;
        out.push((key, value));
    }
    Ok(out)
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    for i in 0..buf.len() {
        if i + 4 <= buf.len() && &buf[i..i + 4] == b"\r\n\r\n" {
            return Some((i, 4));
        }
        if i + 2 <= buf.len() && &buf[i..i + 2] == b"\n\n" {
            return Some((i, 2));
        }
    }
    None
}

fn is_header_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

fn http_timeout_err(what: &str) -> PoolError {
    PoolError::new("timeout", format!("timed out reading HTTP {what}"))
        .with_http_status(408)
        .with_retryable(true)
}

struct ParsedHttpHead {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    version: String,
    content_length: usize,
}

fn parse_http_request_head(head_bytes: &[u8]) -> Result<ParsedHttpHead, PoolError> {
    let header_text = std::str::from_utf8(head_bytes)
        .map_err(|_| PoolError::invalid_argument("HTTP header block is not valid UTF-8"))?;
    let mut lines: Vec<&str> = header_text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if lines.is_empty() || lines[0].len() > 8192 {
        return Err(PoolError::invalid_argument(
            "invalid or overlong HTTP request line",
        ));
    }
    let req_parts: Vec<&str> = lines[0].split_whitespace().collect();
    if req_parts.len() != 3 {
        return Err(PoolError::invalid_argument(
            "HTTP request line must be 'METHOD PATH VERSION'",
        ));
    }
    if req_parts[2] != "HTTP/1.1" && req_parts[2] != "HTTP/1.0" {
        return Err(PoolError::invalid_argument(format!(
            "unsupported HTTP version '{}'",
            req_parts[2]
        )));
    }
    let version = req_parts[2].to_string();
    let method = req_parts[0].to_ascii_uppercase();
    if method.is_empty() || !method.bytes().all(is_header_name_byte) {
        return Err(PoolError::invalid_argument("invalid HTTP method token"));
    }
    let target = req_parts[1];
    if target.is_empty() {
        return Err(PoolError::invalid_argument("empty HTTP request target"));
    }
    let (raw_path, raw_query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target, None),
    };
    let path = percent_decode(raw_path, false)
        .map_err(|e| PoolError::invalid_argument(format!("path percent-decode failed: {e}")))?;
    if path.bytes().any(|b| b.is_ascii_control()) {
        return Err(PoolError::invalid_argument(
            "decoded request path contains control characters",
        ));
    }
    let query = match raw_query {
        Some(q) => parse_query(q).map_err(PoolError::invalid_argument)?,
        None => Vec::new(),
    };

    let mut headers: Vec<(String, String)> = Vec::with_capacity(lines.len());
    for line in lines.iter().skip(1) {
        if line.is_empty() {
            continue;
        }
        let Some(colon) = line.find(':') else {
            return Err(PoolError::invalid_argument("HTTP header line missing ':'"));
        };
        let name = &line[..colon];
        if name.is_empty() || !name.bytes().all(is_header_name_byte) {
            return Err(PoolError::invalid_argument("invalid HTTP header name"));
        }
        let value = line[colon + 1..].trim();
        if value.bytes().any(|b| b == b'\r' || b == b'\n') {
            return Err(PoolError::invalid_argument(
                "control newline inside header value",
            ));
        }
        headers.push((name.to_ascii_lowercase(), value.to_string()));
    }

    let cl_values: Vec<&str> = headers
        .iter()
        .filter(|(k, _)| k == "content-length")
        .map(|(_, v)| v.as_str())
        .collect();
    let te_values: Vec<&str> = headers
        .iter()
        .filter(|(k, _)| k == "transfer-encoding")
        .map(|(_, v)| v.as_str())
        .collect();
    if !te_values.is_empty() {
        let has_non_identity = te_values.iter().any(|v| {
            v.split(',')
                .any(|part| !part.trim().eq_ignore_ascii_case("identity"))
        });
        if has_non_identity || !cl_values.is_empty() {
            return Err(PoolError::invalid_argument(
                "ambiguous framing: Transfer-Encoding with Content-Length or non-identity Transfer-Encoding rejected",
            ));
        }
    }
    if cl_values.len() > 1 {
        return Err(PoolError::invalid_argument(
            "multiple Content-Length headers rejected",
        ));
    }
    let content_length: usize = match cl_values.first() {
        Some(raw_cl) => {
            let trimmed = raw_cl.trim();
            if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
                return Err(PoolError::invalid_argument("invalid Content-Length value"));
            }
            match trimmed.parse::<u64>() {
                Ok(v) if v <= MAX_BODY_BYTES as u64 => v as usize,
                Ok(_) => {
                    return Err(PoolError::new(
                        "payload_too_large",
                        format!(
                            "Content-Length exceeds maximum body size of {MAX_BODY_BYTES} bytes"
                        ),
                    ))
                }
                Err(_) => {
                    return Err(PoolError::new(
                        "payload_too_large",
                        "Content-Length value overflows integer range",
                    ))
                }
            }
        }
        None => 0,
    };

    Ok(ParsedHttpHead {
        method,
        path,
        query,
        headers,
        version,
        content_length,
    })
}

/// Reads exactly ONE HTTP request from a persistent `BufRead` (typically a
/// `BufReader<TcpStream>` shared across a keep-alive loop) and consumes from the
/// reader EXACTLY its header block plus `Content-Length` body bytes. Any pipelined
/// bytes already buffered inside `reader` remain there for the next call.
pub fn try_read_http_request_buf<R: BufRead>(
    reader: &mut R,
) -> Result<Option<HttpRequest>, PoolError> {
    try_read_http_request_buf_versioned(reader).map(|opt| opt.map(|(req, _)| req))
}

/// Same exact framing as [`try_read_http_request_buf`], also returning the
/// validated HTTP version string (`HTTP/1.1` or `HTTP/1.0`) for keep-alive policy.
pub fn try_read_http_request_buf_versioned<R: BufRead>(
    reader: &mut R,
) -> Result<Option<(HttpRequest, String)>, PoolError> {
    let mut buf: Vec<u8> = Vec::with_capacity(4096);
    loop {
        let available = match reader.fill_buf() {
            Ok(b) => b,
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(ref e)
                if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut =>
            {
                return Err(http_timeout_err("headers"));
            }
            Err(e) => return Err(io_err_to_pool(e)),
        };
        if available.is_empty() {
            if buf.is_empty() {
                // Clean EOF at a request boundary (client closed keep-alive).
                return Ok(None);
            }
            return Err(PoolError::invalid_argument(
                "unexpected EOF before end of HTTP headers",
            ));
        }

        // Search `buf + available` without consuming past the header terminator:
        // `reader.consume` is called ONLY for exact header bytes, so body bytes
        // and any pipelined next requests stay inside `reader` untouched.
        let mut candidate = Vec::with_capacity(buf.len() + available.len());
        candidate.extend_from_slice(&buf);
        candidate.extend_from_slice(available);

        if let Some((header_pos, terminator_len)) = find_header_end(&candidate) {
            let head_total = header_pos + terminator_len;
            if head_total > MAX_HEADER_BLOCK_BYTES {
                return Err(PoolError::new(
                    "payload_too_large",
                    format!("HTTP header block exceeds {MAX_HEADER_BLOCK_BYTES} bytes"),
                ));
            }
            let take_from_available = head_total.saturating_sub(buf.len());
            buf.extend_from_slice(&available[..take_from_available]);
            reader.consume(take_from_available);

            let head = parse_http_request_head(&buf[..header_pos])?;
            let mut body = vec![0u8; head.content_length];
            if let Err(e) = reader.read_exact(&mut body) {
                return Err(match e.kind() {
                    io::ErrorKind::UnexpectedEof => PoolError::invalid_argument(format!(
                        "unexpected EOF in request body: expected {} bytes",
                        head.content_length
                    )),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => http_timeout_err("body"),
                    _ => io_err_to_pool(e),
                });
            }
            return Ok(Some((
                HttpRequest {
                    method: head.method,
                    path: head.path,
                    query: head.query,
                    headers: head.headers,
                    body,
                },
                head.version,
            )));
        }

        // Header terminator not found yet: all currently available bytes are
        // part of the header block, so consume and append exactly them.
        let consumed_len = available.len();
        buf.extend_from_slice(available);
        reader.consume(consumed_len);

        if buf.len() > MAX_HEADER_BLOCK_BYTES {
            return Err(PoolError::new(
                "payload_too_large",
                format!("HTTP header block exceeds {MAX_HEADER_BLOCK_BYTES} bytes"),
            ));
        }
        // Reject an overlong request line early even before headers complete.
        let first_line_len = buf.iter().position(|&b| b == b'\n').unwrap_or(buf.len());
        if first_line_len > 8192 {
            return Err(PoolError::invalid_argument(
                "HTTP request line exceeds 8192 bytes",
            ));
        }
    }
}

/// Reads one HTTP/1.1 request from a `BufRead` bounded by `MAX_HEADER_BLOCK_BYTES`
/// and `MAX_BODY_BYTES` (Content-Length framing only). Clean EOF before any byte
/// of the next request is an `invalid_argument` error (same as `read_http_request`);
/// use [`try_read_http_request_buf`] for keep-alive loops that need `Ok(None)`.
pub fn read_http_request_buf<R: BufRead>(reader: &mut R) -> Result<HttpRequest, PoolError> {
    match try_read_http_request_buf(reader)? {
        Some(req) => Ok(req),
        None => Err(PoolError::invalid_argument(
            "unexpected EOF before end of HTTP headers",
        )),
    }
}

/// Reads one HTTP/1.1 request from `stream` bounded by `MAX_HEADER_BLOCK_BYTES`
/// and `MAX_BODY_BYTES` (Content-Length framing only).
///
/// Framing smuggling guards: multiple `Content-Length` headers are refused;
/// `Transfer-Encoding` combined with `Content-Length` (or any non-`identity`
/// `Transfer-Encoding`) is refused with 400 `invalid_argument`.
pub fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, PoolError> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(io_err_to_pool)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(io_err_to_pool)?;
    let mut reader = BufReader::new(stream);
    read_http_request_buf(&mut reader)
}

pub fn io_err_to_pool(err: io::Error) -> PoolError {
    PoolError::new("io_error", format!("io error: {err}")).with_http_status(500)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    #[test]
    fn origin_loopback_strict_allow_and_deny() {
        for ok in [
            "http://127.0.0.1:8790",
            "http://localhost:8788",
            "http://LOCALHOST",
            "http://[::1]:8080",
            "http://[::1]",
            "https://127.0.0.1:443",
        ] {
            assert!(origin_is_allowed(ok, Some(8790)), "expected allow: {ok}");
        }
        for bad in [
            "",
            "http://evil.com",
            "http://127.0.0.1.evil.com",
            "http://127.0.0.1@evil.com",
            "http://evil.com@127.0.0.1",
            "http://192.168.1.5",
            "https://127.0.0.1/",
            "http://127.0.0.1:8790/",
            "http://127.0.0.1/path",
            "http://127.0.0.1?x=1",
            "http://127.0.0.1#frag",
            "http://localhost:0",
            "http://localhost:99999",
            "http://localhost:+80",
            "http://::1",
            "ftp://127.0.0.1",
            "http://localhost:80\n",
            " http://localhost",
        ] {
            assert!(
                !origin_is_allowed(bad, Some(8790)),
                "expected deny: {bad:?}"
            );
        }
    }

    #[test]
    fn percent_and_query_decoding_rules() {
        assert_eq!(percent_decode("a%20b+c", false).unwrap(), "a b+c");
        assert_eq!(percent_decode("a%20b+c", true).unwrap(), "a b c");
        assert_eq!(percent_decode("%E4%B8%AD", false).unwrap(), "中");
        assert!(percent_decode("%FF", false).is_err());
        assert!(percent_decode("%", false).is_err());
        assert!(percent_decode("%2G", false).is_err());

        let q = parse_query("a=1&b=hello+world&flag&utf=%E4%B8%AD").unwrap();
        assert_eq!(
            q,
            vec![
                ("a".to_string(), "1".to_string()),
                ("b".to_string(), "hello world".to_string()),
                ("flag".to_string(), "".to_string()),
                ("utf".to_string(), "中".to_string()),
            ]
        );
        assert!(parse_query("").unwrap().is_empty());
        assert!(parse_query("x=%ZZ").is_err());
    }

    fn with_socket<F>(client_fn: F) -> Result<HttpRequest, PoolError>
    where
        F: FnOnce(TcpStream) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let res = read_http_request(&mut stream);
            let _ = tx.send(res);
        });
        let stream = TcpStream::connect(addr).unwrap();
        let handle = thread::spawn(move || client_fn(stream));
        let res = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        handle.join().unwrap();
        res
    }

    #[test]
    fn fragmented_post_reads_exact_content_length_and_decodes_path_query() {
        let body = "Hello, 世界".as_bytes().to_vec();
        let client_body = body.clone();
        let res = with_socket(move |mut s| {
            let part1 = b"post /api/v1/nav%69gate?scope=full&q=hello+world HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-";
            s.write_all(part1).unwrap();
            thread::sleep(Duration::from_millis(30));
            let part2 = format!("Length: {}\r\nX-Custom: spaced \r\n\r\n", client_body.len());
            s.write_all(part2.as_bytes()).unwrap();
            let split = client_body.len() - 3;
            s.write_all(&client_body[..split]).unwrap();
            thread::sleep(Duration::from_millis(30));
            s.write_all(&client_body[split..]).unwrap();
        });
        let req = res.unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/api/v1/navigate");
        assert_eq!(req.header("x-custom"), Some("spaced"));
        assert_eq!(req.query_param("scope"), Some("full"));
        assert_eq!(req.query_param("q"), Some("hello world"));
        assert_eq!(req.body, body);
    }

    #[test]
    fn smuggling_and_oversize_bodies_rejected() {
        let too_big = MAX_BODY_BYTES + 1;
        let err = with_socket(move |mut s| {
            let h = format!(
                "POST /api/v1/navigate HTTP/1.1\r\nHost: x\r\nContent-Length: {too_big}\r\n\r\n"
            );
            s.write_all(h.as_bytes()).unwrap();
            // Keep socket open without sending body; server must reject by header alone.
            thread::sleep(Duration::from_millis(50));
        })
        .unwrap_err();
        assert_eq!(err.code, "payload_too_large");
        assert_eq!(err.http_status, 413);

        let err2 = with_socket(|mut s| {
            s.write_all(
                b"POST / HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n0\r\n\r\n",
            )
            .unwrap();
        })
        .unwrap_err();
        assert_eq!(err2.code, "invalid_argument");
        assert_eq!(err2.http_status, 400);

        let err3 = with_socket(|mut s| {
            s.write_all(
                b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\nContent-Length: 5\r\n\r\n",
            )
            .unwrap();
        })
        .unwrap_err();
        assert_eq!(err3.code, "invalid_argument");

        let err4 = with_socket(|mut s| {
            let pad = "a".repeat(MAX_HEADER_BLOCK_BYTES + 1024);
            let _ = s.write_all(format!("GET / HTTP/1.1\r\nX-Pad: {pad}\r\n").as_bytes());
        })
        .unwrap_err();
        assert_eq!(err4.code, "payload_too_large");
    }
}
