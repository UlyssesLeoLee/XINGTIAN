//! Custom-method/header `HttpFetcher` extensions and progressive streaming response reader.
//!
//! Scope and honest limits:
//! - Plaintext HTTP/1.1 subset only (`http://`), plus a narrow `file://` GET path on
//!   `fetch_with` (GET with no custom headers only; no progressive `file://` body stream).
//! - HTTPS/TLS is never attempted in pure `std`: `https://` is refused pre-socket with
//!   `https_tls_unsupported_pure_std` on the initial URL and every redirect hop, with no
//!   HTTPS-to-HTTP downgrade. Other schemes return `unsupported_fetch_scheme: ...`.
//! - `EgressPolicy::LoopbackOnly` is the default and keeps public internet egress closed;
//!   egress policy, extra policy hooks, and request-target safety checks run before pool
//!   checkout and before socket connect on every hop. This is not a full SSRF sandbox.
//! - No compression: transport always sends `Accept-Encoding: identity` and refuses
//!   non-`identity` response `Content-Encoding`. No HTTP/2, no Chromium compatibility
//!   claim, and no security/sandbox acceptance claim.
//! - `max_body_bytes` bounds decoded body bytes (checked at head time for `Content-Length`
//!   and cumulatively while reading chunked/EOF bodies) and `timeout_ms` is ONE total
//!   wall-clock budget from `open_stream` start across connect, redirects, and progressive
//!   body `read_chunk` calls. Long-lived streams must raise `HttpFetcher.timeout_ms` above
//!   its default 5000ms. Synchronous `read_chunk` blocks only until at least one body byte
//!   (or framing completion/error) is available, never for the whole body.
//! - `Transfer-Encoding` on stream responses must be exactly `chunked` (case-insensitive);
//!   non-`chunked` transfer codings return `unsupported_transfer_encoding: ...` (the
//!   buffered loader applies the same strict single-token check). EOF-delimited bodies are supported when
//!   neither `Content-Length` nor `Transfer-Encoding` is present, and are never pooled.
//! - After any `read_chunk` error the stream is permanently failed: later calls return
//!   `Err("http_stream_already_failed")`. Dropping a stream mid-body performs no network
//!   I/O and closes (never pools) the socket, so unread bytes cannot leak into a reused
//!   keep-alive connection.

use std::io::{BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::http_client::{
    apply_read_timeout, connection_has_token, header_value, read_line_bounded, remaining_budget,
    request_target_has_unsafe_chars, strip_line_ending, ConnectionPool, CountingStream,
    FetchResponse, HttpFetcher, PageFetcher,
};
use crate::url::Url;

const MAX_STALE_RETRIES: usize = 1;
const CHUNK_SIZE_LINE_MAX: usize = 1024;

const FORBIDDEN_REQUEST_HEADERS: [&str; 12] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authorization",
    "te",
    "trailer",
    "upgrade",
    "cookie",
    "accept-encoding",
];

/// Custom HTTP request description for [`HttpFetcher::fetch_with`] and [`HttpFetcher::open_stream`].
///
/// Header/method syntax is validated when the request is opened or sent, not in builders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchRequest {
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Default for FetchRequest {
    fn default() -> Self {
        Self {
            method: "GET".to_string(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }
}

impl FetchRequest {
    pub fn new(method: &str) -> Self {
        Self {
            method: method.to_string(),
            ..Self::default()
        }
    }

    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

#[derive(Clone, Copy)]
enum ChunkStage {
    Size,
    Data(usize),
    DataCrlf,
    Trailers,
}

#[derive(Clone, Copy)]
enum StreamFraming {
    Empty,
    ContentLength(usize),
    Chunked(ChunkStage),
    Eof,
}

/// Progressive HTTP/1.1 response body reader returned by [`HttpFetcher::open_stream`].
///
/// A connection is returned to the idle pool at most once, and only on clean completion
/// of a `Content-Length` or chunked body with keep-alive, an empty `BufReader` buffer,
/// status != 101, and an unexpired total deadline. `is_complete()` becomes `true` as soon
/// as clean end-of-body is observed (for `Content-Length`, immediately when the last body
/// bytes are returned, so the socket is already pooled before `read_chunk` yields `Ok(None)`).
pub struct HttpBodyStream {
    reader: Option<BufReader<CountingStream>>,
    pool: Arc<ConnectionPool>,
    origin_key: String,
    max_idle_per_origin: usize,
    pool_idle_timeout_ms: u64,
    max_body_bytes: usize,
    max_header_bytes: usize,
    deadline: Instant,
    status: u16,
    reason: String,
    headers: Vec<(String, String)>,
    final_url: String,
    framing: StreamFraming,
    length_delimited: bool,
    keep_alive: bool,
    decoded_bytes: usize,
    trailer_bytes: usize,
    complete: bool,
    failed: bool,
    allow_pool: bool,
}

impl std::fmt::Debug for HttpBodyStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpBodyStream")
            .field("status", &self.status)
            .field("reason", &self.reason)
            .field("headers", &self.headers)
            .field("final_url", &self.final_url)
            .field("complete", &self.complete)
            .field("failed", &self.failed)
            .finish()
    }
}

impl HttpBodyStream {
    pub fn status(&self) -> u16 {
        self.status
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn final_url(&self) -> &str {
        &self.final_url
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    fn fail(&mut self, message: String) -> String {
        self.failed = true;
        // Drop the socket immediately: failed connections are never pooled or reused.
        self.reader = None;
        message
    }

    fn complete_stream(&mut self) {
        self.complete = true;
        if let Some(reader) = self.reader.take() {
            let within_deadline = self
                .deadline
                .checked_duration_since(Instant::now())
                .is_some();
            if self.allow_pool
                && self.length_delimited
                && self.keep_alive
                && self.status != 101
                && reader.buffer().is_empty()
                && within_deadline
            {
                let tcp: TcpStream = reader.into_inner().into_inner();
                self.pool.put_idle(
                    self.origin_key.clone(),
                    tcp,
                    self.max_idle_per_origin,
                    Duration::from_millis(self.pool_idle_timeout_ms.max(1)),
                );
            }
            // Otherwise `reader` drops here and closes the socket without pooling.
        }
    }

    fn body_read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        let reader = self
            .reader
            .as_mut()
            .ok_or_else(|| "http_stream_already_failed".to_string())?;
        apply_read_timeout(reader, self.deadline)?;
        match reader.read(buf) {
            Ok(n) => Ok(n),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                Err("http_total_deadline_exceeded".to_string())
            }
            Err(e) => Err(format!("body_read_failed: {e}")),
        }
    }

    fn read_exact_small(&mut self, buf: &mut [u8]) -> Result<(), String> {
        let reader = self
            .reader
            .as_mut()
            .ok_or_else(|| "http_stream_already_failed".to_string())?;
        apply_read_timeout(reader, self.deadline)?;
        match reader.read_exact(buf) {
            Ok(()) => Ok(()),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                Err("http_total_deadline_exceeded".to_string())
            }
            Err(_) => Err("invalid_chunk_terminator_expected_crlf".to_string()),
        }
    }

    pub fn read_chunk(&mut self, max_bytes: usize) -> Result<Option<Vec<u8>>, String> {
        if self.failed {
            return Err("http_stream_already_failed".to_string());
        }
        let limit = max_bytes.max(1);
        loop {
            if self.complete {
                // Deferred finalization for zero-length/bodyless streams opened complete.
                if self.reader.is_some() {
                    self.complete_stream();
                }
                return Ok(None);
            }
            if let Err(e) = remaining_budget(self.deadline) {
                return Err(self.fail(e));
            }

            match self.framing {
                StreamFraming::Empty => {
                    self.complete_stream();
                    return Ok(None);
                }
                StreamFraming::ContentLength(remaining) => {
                    if remaining == 0 {
                        self.complete_stream();
                        return Ok(None);
                    }
                    let budget = self.max_body_bytes.saturating_sub(self.decoded_bytes);
                    let want = limit.min(remaining).min(budget.max(1));
                    let mut buf = vec![0u8; want];
                    match self.body_read(&mut buf) {
                        Ok(0) => {
                            return Err(self.fail(format!(
                                "body_truncated: eof with {remaining} content-length bytes remaining"
                            )));
                        }
                        Ok(n) => {
                            self.decoded_bytes = self.decoded_bytes.saturating_add(n);
                            let left = remaining - n;
                            self.framing = StreamFraming::ContentLength(left);
                            if left == 0 {
                                self.complete_stream();
                            }
                            buf.truncate(n);
                            return Ok(Some(buf));
                        }
                        Err(e) => return Err(self.fail(e)),
                    }
                }
                StreamFraming::Chunked(stage) => match stage {
                    ChunkStage::Size => {
                        let mut line_total = 0usize;
                        let read_res = {
                            let reader = match self.reader.as_mut() {
                                Some(r) => r,
                                None => return Err(self.fail("http_stream_already_failed".into())),
                            };
                            if let Err(e) = apply_read_timeout(reader, self.deadline) {
                                return Err(self.fail(e));
                            }
                            read_line_bounded(
                                reader,
                                CHUNK_SIZE_LINE_MAX,
                                &mut line_total,
                                CHUNK_SIZE_LINE_MAX,
                            )
                        };
                        let line = match read_res {
                            Ok(l) => l,
                            Err(e) => return Err(self.fail(e)),
                        };
                        if line.is_empty() {
                            return Err(
                                self.fail("body_truncated: eof before chunk size".to_string())
                            );
                        }
                        let text = match std::str::from_utf8(strip_line_ending(&line)) {
                            Ok(t) => t,
                            Err(_) => {
                                return Err(self.fail("chunk_size_line_not_utf8".to_string()));
                            }
                        };
                        let hex = text.split(';').next().unwrap_or("").trim();
                        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                            return Err(self.fail(format!("invalid_chunk_size: '{hex}'")));
                        }
                        let size = match usize::from_str_radix(hex, 16) {
                            Ok(n) => n,
                            Err(_) => {
                                return Err(self.fail(format!("chunk_size_overflow: '{hex}'")));
                            }
                        };
                        if size > self.max_body_bytes.saturating_sub(self.decoded_bytes) {
                            return Err(self.fail(format!(
                                "body_too_large: chunked body exceeds max {}",
                                self.max_body_bytes
                            )));
                        }
                        self.framing = if size == 0 {
                            self.trailer_bytes = 0;
                            StreamFraming::Chunked(ChunkStage::Trailers)
                        } else {
                            StreamFraming::Chunked(ChunkStage::Data(size))
                        };
                    }
                    ChunkStage::Data(remaining) => {
                        if remaining == 0 {
                            self.framing = StreamFraming::Chunked(ChunkStage::DataCrlf);
                            continue;
                        }
                        let budget = self.max_body_bytes.saturating_sub(self.decoded_bytes);
                        let want = limit.min(remaining).min(budget);
                        if want == 0 {
                            return Err(self.fail(format!(
                                "body_too_large: chunked body exceeds max {}",
                                self.max_body_bytes
                            )));
                        }
                        let mut buf = vec![0u8; want];
                        match self.body_read(&mut buf) {
                            Ok(0) => {
                                return Err(
                                    self.fail("body_truncated: eof inside chunk data".to_string())
                                );
                            }
                            Ok(n) => {
                                if self.decoded_bytes.saturating_add(n) > self.max_body_bytes {
                                    return Err(self.fail(format!(
                                        "body_too_large: chunked body exceeds max {}",
                                        self.max_body_bytes
                                    )));
                                }
                                self.decoded_bytes += n;
                                let left = remaining - n;
                                self.framing = if left == 0 {
                                    StreamFraming::Chunked(ChunkStage::DataCrlf)
                                } else {
                                    StreamFraming::Chunked(ChunkStage::Data(left))
                                };
                                buf.truncate(n);
                                return Ok(Some(buf));
                            }
                            Err(e) => return Err(self.fail(e)),
                        }
                    }
                    ChunkStage::DataCrlf => {
                        let mut crlf = [0u8; 2];
                        if let Err(e) = self.read_exact_small(&mut crlf) {
                            return Err(self.fail(e));
                        }
                        if crlf != *b"\r\n" {
                            return Err(
                                self.fail("invalid_chunk_terminator_expected_crlf".to_string())
                            );
                        }
                        self.framing = StreamFraming::Chunked(ChunkStage::Size);
                    }
                    ChunkStage::Trailers => {
                        let mut trailer_bytes = self.trailer_bytes;
                        let max_line = self.max_header_bytes.max(256);
                        let read_res = {
                            let reader = match self.reader.as_mut() {
                                Some(r) => r,
                                None => return Err(self.fail("http_stream_already_failed".into())),
                            };
                            if let Err(e) = apply_read_timeout(reader, self.deadline) {
                                return Err(self.fail(e));
                            }
                            read_line_bounded(
                                reader,
                                max_line,
                                &mut trailer_bytes,
                                self.max_header_bytes,
                            )
                        };
                        self.trailer_bytes = trailer_bytes;
                        let line = match read_res {
                            Ok(l) => l,
                            Err(e) => return Err(self.fail(e)),
                        };
                        if line.is_empty() {
                            return Err(
                                self.fail("body_truncated: eof in chunk trailers".to_string())
                            );
                        }
                        let raw_text = strip_line_ending(&line);
                        if raw_text.is_empty() {
                            self.complete_stream();
                            return Ok(None);
                        }
                        match std::str::from_utf8(raw_text) {
                            Ok(text) if !text.chars().any(|c| c.is_control() && c != '\t') => {}
                            _ => {
                                return Err(
                                    self.fail("chunk_trailer_invalid_characters".to_string())
                                );
                            }
                        }
                    }
                },
                StreamFraming::Eof => {
                    let budget = self.max_body_bytes.saturating_sub(self.decoded_bytes);
                    let want = limit.clamp(1, 64 * 1024).min(budget.max(1));
                    let mut buf = vec![0u8; want];
                    match self.body_read(&mut buf) {
                        Ok(0) => {
                            self.complete_stream();
                            return Ok(None);
                        }
                        Ok(n) => {
                            if self.decoded_bytes.saturating_add(n) > self.max_body_bytes {
                                return Err(self.fail(format!(
                                    "body_too_large: eof-delimited body exceeds max {}",
                                    self.max_body_bytes
                                )));
                            }
                            self.decoded_bytes += n;
                            buf.truncate(n);
                            return Ok(Some(buf));
                        }
                        Err(e) => return Err(self.fail(e)),
                    }
                }
            }
        }
    }

    pub fn read_all(mut self) -> Result<FetchResponse, String> {
        let mut body = Vec::new();
        while let Some(chunk) = self.read_chunk(16 * 1024)? {
            body.extend_from_slice(&chunk);
        }
        Ok(FetchResponse {
            final_url: self.final_url.clone(),
            status: self.status,
            reason: self.reason.clone(),
            headers: self.headers.clone(),
            body,
        })
    }
}

impl Drop for HttpBodyStream {
    fn drop(&mut self) {
        // Never perform network I/O here and never pool a partial/failed body.
        // A clean stream already returned its socket (or has an empty length/bodyless
        // remainder finalized on read_chunk); dropping closes any remaining socket.
        if self.complete && self.allow_pool && self.reader.is_some() {
            self.complete_stream();
        }
    }
}

struct ValidatedRequest {
    method: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn is_tchar(b: u8) -> bool {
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

fn validate_request(req: &FetchRequest) -> Result<ValidatedRequest, String> {
    if req.method.is_empty() || !req.method.bytes().all(is_tchar) {
        return Err("invalid_http_method".to_string());
    }
    let method = req.method.to_ascii_uppercase();
    let mut headers = Vec::with_capacity(req.headers.len());
    for (name, value) in &req.headers {
        if name.is_empty() || !name.bytes().all(is_tchar) {
            return Err("invalid_http_header_name".to_string());
        }
        let lower = name.to_ascii_lowercase();
        if FORBIDDEN_REQUEST_HEADERS.contains(&lower.as_str()) {
            return Err(format!("http_forbidden_request_header: {lower}"));
        }
        if value.chars().any(|c| c.is_control() && c != '\t') {
            return Err("invalid_http_header_value".to_string());
        }
        let trimmed = value.trim_matches(|c: char| c == ' ' || c == '\t');
        headers.push((name.clone(), trimmed.to_string()));
    }
    Ok(ValidatedRequest {
        method,
        headers,
        body: req.body.clone(),
    })
}

fn origin_key(url: &Url) -> String {
    format!(
        "{}:{}:{}",
        url.scheme,
        url.host.to_ascii_lowercase(),
        url.effective_port().unwrap_or(80)
    )
}

fn cross_origin(a: &Url, b: &Url) -> bool {
    a.scheme != b.scheme
        || !a.host.eq_ignore_ascii_case(&b.host)
        || a.effective_port() != b.effective_port()
}

impl HttpFetcher {
    /// Fetch with custom method, headers, and body into a buffered [`FetchResponse`].
    ///
    /// `http` uses `open_stream(url, req)?.read_all()`. `file` accepts only `GET` without
    /// custom headers (delegates to `PageFetcher::fetch`), otherwise
    /// `fetch_with_file_get_only_no_headers`. `https` fails pre-socket with
    /// `https_tls_unsupported_pure_std`; other schemes fail with `unsupported_fetch_scheme`.
    pub fn fetch_with(&self, url: &Url, req: &FetchRequest) -> Result<FetchResponse, String> {
        match url.scheme.as_str() {
            "http" => self.open_stream(url, req)?.read_all(),
            "https" => Err("https_tls_unsupported_pure_std".to_string()),
            "file" => {
                if !req.method.eq_ignore_ascii_case("GET") || !req.headers.is_empty() {
                    return Err("fetch_with_file_get_only_no_headers".to_string());
                }
                PageFetcher::fetch(self, url)
            }
            other => Err(format!("unsupported_fetch_scheme: '{other}'")),
        }
    }

    /// Open an HTTP/1.1 request and return a progressive body reader.
    ///
    /// Follows `301|302|303|307|308` redirects with `Location` up to `max_redirects`
    /// (closing redirect-hop sockets without pooling them). Every hop enforces `https`
    /// refusal before policy checks before pool checkout/connect.
    pub fn open_stream(&self, url: &Url, req: &FetchRequest) -> Result<HttpBodyStream, String> {
        match url.scheme.as_str() {
            "https" => return Err("https_tls_unsupported_pure_std".to_string()),
            "http" => {}
            other => return Err(format!("unsupported_fetch_scheme: '{other}'")),
        }
        let validated = validate_request(req)?;
        let deadline = Instant::now() + Duration::from_millis(self.timeout_ms.max(1));
        let mut current = url.clone();
        let mut method = validated.method;
        let mut custom_headers = validated.headers;
        let mut body = validated.body;
        let mut hops = 0usize;

        'redirects: loop {
            match current.scheme.as_str() {
                "https" => return Err("https_tls_unsupported_pure_std".to_string()),
                "http" => {}
                other => return Err(format!("unsupported_fetch_scheme: '{other}'")),
            }
            if request_target_has_unsafe_chars(&current) {
                return Err("http_request_unsafe_characters".to_string());
            }
            // Runs before pool checkout on every hop, including redirected hops.
            self.policy_chain().check_pre_connect(&current, hops)?;

            let key = origin_key(&current);
            let idle_timeout = Duration::from_millis(self.pool_idle_timeout_ms.max(1));
            for attempt in 0..=MAX_STALE_RETRIES {
                let pooled = if attempt == 0 {
                    self.pool.take_idle(&key, idle_timeout)
                } else {
                    None
                };
                let reused = pooled.is_some();
                let tcp = match pooled {
                    Some(s) => s,
                    None => self.connect_tcp(&current, deadline)?,
                };
                let (result, saw_response_bytes) = self.open_http_on_stream(
                    &current,
                    &key,
                    &method,
                    &custom_headers,
                    &body,
                    tcp,
                    deadline,
                );
                match result {
                    Ok(mut stream) => {
                        self.store_cookies(&current, stream.headers());
                        let location = if matches!(stream.status(), 301 | 302 | 303 | 307 | 308) {
                            stream.header("location").map(str::to_string)
                        } else {
                            None
                        };
                        if let Some(location) = location {
                            hops = hops.saturating_add(1);
                            if hops > self.max_redirects {
                                stream.allow_pool = false;
                                return Err(format!(
                                    "too_many_redirects: exceeded max_redirects {}",
                                    self.max_redirects
                                ));
                            }
                            let next = match current.resolve(&location) {
                                Ok(u) => u,
                                Err(e) => {
                                    stream.allow_pool = false;
                                    return Err(format!("invalid_redirect_location: {e}"));
                                }
                            };
                            if !matches!(stream.status(), 307 | 308)
                                && method != "GET"
                                && method != "HEAD"
                            {
                                method = "GET".to_string();
                                body.clear();
                            }
                            if cross_origin(&current, &next) {
                                custom_headers
                                    .retain(|(k, _)| !k.eq_ignore_ascii_case("authorization"));
                            }
                            // Redirect hop streams are closed, never pooled.
                            stream.allow_pool = false;
                            drop(stream);
                            current = next;
                            continue 'redirects;
                        }
                        return Ok(stream);
                    }
                    Err(e) => {
                        // Retry only a reused pooled socket that yielded zero response
                        // bytes, at most once, never after partial response bytes.
                        if reused && !saw_response_bytes && attempt < MAX_STALE_RETRIES {
                            continue;
                        }
                        return Err(e);
                    }
                }
            }
            return Err("http_total_deadline_exceeded".to_string());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn open_http_on_stream(
        &self,
        url: &Url,
        key: &str,
        method: &str,
        custom_headers: &[(String, String)],
        body: &[u8],
        mut tcp: TcpStream,
        deadline: Instant,
    ) -> (Result<HttpBodyStream, String>, bool) {
        let mut target = if url.path.is_empty() {
            "/".to_string()
        } else {
            url.path.clone()
        };
        if let Some(q) = &url.query {
            target.push('?');
            target.push_str(q);
        }
        let mut head = format!(
            "{method} {target} HTTP/1.1\r\nHost: {}\r\n",
            url.authority()
        );
        if !custom_headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        {
            head.push_str("User-Agent: XingtianStdHttp/1.0\r\n");
        }
        if !custom_headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("accept"))
        {
            head.push_str("Accept: */*\r\n");
        }
        head.push_str("Accept-Encoding: identity\r\nConnection: keep-alive\r\n");
        if let Some(c) = self.cookie_header(url) {
            head.push_str(&format!("Cookie: {c}\r\n"));
        }
        for (name, value) in custom_headers {
            head.push_str(name);
            head.push_str(": ");
            head.push_str(value);
            head.push_str("\r\n");
        }
        if !body.is_empty() || matches!(method, "POST" | "PUT" | "PATCH") {
            head.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        head.push_str("\r\n");

        let write_res = (|| -> Result<(), String> {
            tcp.set_write_timeout(Some(remaining_budget(deadline)?))
                .map_err(|e| format!("set_write_timeout_failed: {e}"))?;
            tcp.write_all(head.as_bytes())
                .map_err(|e| format!("request_write_failed: {e}"))?;
            if !body.is_empty() {
                tcp.write_all(body)
                    .map_err(|e| format!("request_write_failed: {e}"))?;
            }
            tcp.flush()
                .map_err(|e| format!("request_flush_failed: {e}"))
        })();
        if let Err(e) = write_res {
            return (Err(e), false);
        }

        let mut reader = BufReader::new(CountingStream::new(tcp));
        let mut header_bytes_total = 0usize;
        let max_line = self.max_header_bytes.max(256);
        let mut interim_blocks = 0usize;
        let parsed = loop {
            if let Err(e) = apply_read_timeout(&reader, deadline) {
                let saw = reader.get_ref().bytes_read > 0;
                return (Err(e), saw);
            }
            match self.read_header_block(&mut reader, &mut header_bytes_total, max_line) {
                Ok(h) => {
                    if (100..200).contains(&h.status) && h.status != 101 {
                        interim_blocks += 1;
                        if interim_blocks > 4 {
                            let saw = reader.get_ref().bytes_read > 0;
                            return (Err("too_many_interim_responses".to_string()), saw);
                        }
                        continue;
                    }
                    break h;
                }
                Err(e) => {
                    let saw = reader.get_ref().bytes_read > 0;
                    return (Err(e), saw);
                }
            }
        };
        let saw_response_bytes = reader.get_ref().bytes_read > 0;

        let prepared = prepare_framing(&parsed, self.max_body_bytes);
        let (framing, length_delimited, complete_now) = match prepared {
            Ok(parts) => parts,
            Err(e) => return (Err(e), saw_response_bytes),
        };

        let close_tok = connection_has_token(&parsed.headers, "close");
        let keep_alive_tok = connection_has_token(&parsed.headers, "keep-alive");
        let keep_alive = (parsed.http11 || keep_alive_tok) && !close_tok;
        let mut stream = HttpBodyStream {
            reader: Some(reader),
            pool: Arc::clone(&self.pool),
            origin_key: key.to_string(),
            max_idle_per_origin: self.max_idle_per_origin,
            pool_idle_timeout_ms: self.pool_idle_timeout_ms,
            max_body_bytes: self.max_body_bytes,
            max_header_bytes: self.max_header_bytes,
            deadline,
            status: parsed.status,
            reason: parsed.reason,
            headers: parsed.headers,
            final_url: url.to_url_string(),
            framing,
            length_delimited,
            keep_alive,
            decoded_bytes: 0,
            trailer_bytes: 0,
            complete: complete_now,
            failed: false,
            allow_pool: true,
        };
        if complete_now {
            stream.complete = true;
        }
        (Ok(stream), saw_response_bytes)
    }
}

fn prepare_framing(
    head: &crate::http_client::ParsedHead,
    max_body_bytes: usize,
) -> Result<(StreamFraming, bool, bool), String> {
    if let Some(enc) = header_value(&head.headers, "content-encoding") {
        if !enc.trim().eq_ignore_ascii_case("identity") && !enc.trim().is_empty() {
            return Err(format!("unsupported_content_encoding: {enc}"));
        }
    }
    let cl_values: Vec<&str> = head
        .headers
        .iter()
        .filter(|(k, _)| k == "content-length")
        .map(|(_, v)| v.as_str())
        .collect();
    let te_values: Vec<&str> = head
        .headers
        .iter()
        .filter(|(k, _)| k == "transfer-encoding")
        .map(|(_, v)| v.as_str())
        .collect();
    let has_cl = !cl_values.is_empty();
    let has_te = !te_values.is_empty();

    if has_te && has_cl {
        return Err(
            "invalid_http_response: both Transfer-Encoding and Content-Length present".to_string(),
        );
    }
    if cl_values.len() > 1 || cl_values.iter().any(|v| v.contains(',')) {
        return Err(
            "invalid_http_response: multiple or comma-separated Content-Length values".to_string(),
        );
    }

    let bodyless_status = head.status == 101 || head.status == 204 || head.status == 304;
    if bodyless_status {
        return Ok((StreamFraming::Empty, head.status != 101, true));
    }
    if has_cl {
        let s = cl_values[0].trim();
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("invalid_content_length: '{s}'"));
        }
        let len: usize = s
            .parse()
            .map_err(|_| format!("content_length_out_of_range: '{s}'"))?;
        if len > max_body_bytes {
            return Err(format!(
                "body_too_large: content-length {len} exceeds max {max_body_bytes}"
            ));
        }
        return Ok((StreamFraming::ContentLength(len), true, len == 0));
    }
    if has_te {
        let joined = te_values.join(",");
        let tokens: Vec<&str> = joined
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .collect();
        if tokens.len() != 1 || !tokens[0].eq_ignore_ascii_case("chunked") {
            return Err(format!("unsupported_transfer_encoding: {joined}"));
        }
        return Ok((StreamFraming::Chunked(ChunkStage::Size), true, false));
    }
    Ok((StreamFraming::Eof, false, false))
}
