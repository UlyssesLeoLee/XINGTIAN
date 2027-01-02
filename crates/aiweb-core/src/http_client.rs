//! Pure-`std` HTTP/1.1 and `file://` resource loader for XINGTIAN.
//!
//! Scope and honest limits:
//! - HTTP/1.1 over plaintext TCP only. **HTTPS/TLS is not supported** in pure `std` and is
//!   refused unconditionally *before* any socket connect (`https_tls_unsupported_pure_std`);
//!   there is never an HTTPS-to-HTTP downgrade.
//! - Default public internet egress is **closed**: `EgressPolicy::default()` is
//!   `EgressPolicy::LoopbackOnly`, which rejects non-loopback hosts before DNS resolution
//!   or connection, including on every redirect hop. This is not a full SSRF sandbox
//!   (e.g. DNS rebinding or OS proxy settings are out of scope).
//! - No compression (only `identity` `Content-Encoding` is accepted), no HTTP/2, bounded
//!   per-origin idle HTTP/1.1 keep-alive connection pool, RFC 6265-subset cookie jar
//!   (`cookie_jar` module; no Public Suffix List, Secure cookies never sent over plaintext
//!   HTTP), and no claim of browser compatibility or sandbox/security acceptance.
//!   `about:` URLs are left to the browser session layer.
//!
//! Transport safety rules:
//! - Only responses whose bodies were completely read via length-delimited framing
//!   (`Content-Length` or chunked) with no unread buffered bytes and no `Connection: close`
//!   token (case-insensitive, comma-separated) are returned to the idle pool. EOF-delimited
//!   bodies and `Connection: close` responses are never pooled.
//! - Idle pooled connections are bounded per origin and expire after `pool_idle_timeout_ms`.
//! - A stale pooled connection that fails before **any** response byte arrives (or fails
//!   request write on that pooled socket) is retried at most once on a fresh TCP connection.
//!   Errors after any response byte, and failures on fresh connections, are never retried.
//! - Multiple `Content-Length` headers or comma-joined `Content-Length` values are always
//!   rejected (`invalid_http_response`). `Transfer-Encoding` + `Content-Length` together
//!   are always rejected (`invalid_http_response`) to prevent request/response smuggling.
//! - `timeout_ms` is a total wall-clock budget across connect + read for `fetch` (including
//!   redirects), not merely a per-read timeout.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::cookie_jar::{lock_cookie_jar, CookieJar, SharedCookieJar};
use crate::url::Url;

const DEFAULT_MAX_IDLE_PER_ORIGIN: usize = 8;
const DEFAULT_POOL_IDLE_TIMEOUT_MS: u64 = 30_000;
const MAX_TOTAL_IDLE_CONNECTIONS: usize = 64;
const MAX_STALE_RETRIES: usize = 1;

pub(crate) struct ParsedHead {
    pub(crate) http11: bool,
    pub(crate) status: u16,
    pub(crate) reason: String,
    pub(crate) headers: Vec<(String, String)>,
}

struct PooledConnection {
    stream: TcpStream,
    returned_at: Instant,
}

/// Outbound network policy for HTTP fetches. Defaults to loopback-only (egress closed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EgressPolicy {
    #[default]
    LoopbackOnly,
    AllowAll,
}

/// Read-only context passed to [`ExtraPolicyHook`] before each HTTP hop connects
/// (including before checking out a pooled keep-alive socket).
///
/// `resolved_ips` is reserved for post-DNS contexts and is empty in pre-connect
/// hook invocations (extra hooks run *before* DNS resolution and pool checkout).
pub struct PolicyCheckContext<'a> {
    /// Full parsed URL of the current hop.
    pub url: &'a Url,
    /// Lowercase scheme (`"http"` when extra hooks run).
    pub scheme: &'a str,
    /// Lowercase host (IPv6 without brackets).
    pub host: &'a str,
    /// Effective port (explicit port or scheme default, e.g. 80 for `http`).
    pub port: u16,
    /// URL path only (never includes `?query`).
    pub path: &'a str,
    /// Raw query string without leading `?`, if present.
    pub query: Option<&'a str>,
    /// Redirect hop index: `0` for the initial URL, `1` after the first redirect, etc.
    pub redirect_hop: usize,
    /// Resolved IPs when invoked post-DNS; empty slice in pre-connect invocations.
    pub resolved_ips: &'a [std::net::IpAddr],
}

/// Tightening-only extra policy hook.
///
/// Returning `true` means "this hook does not object; continue" (it never waives
/// built-in scheme/egress/TLS/redirect checks). Returning `false` refuses the hop
/// with `fetch_policy_hook_blocked`.
pub type ExtraPolicyHook = Arc<dyn Fn(&PolicyCheckContext<'_>) -> bool + Send + Sync>;

/// Internal unified fetch policy chain for HTTP hops.
///
/// Execution order is strictly linear and non-short-circuitable by hooks:
/// 1. Built-in `EgressPolicy` host check (`LoopbackOnly` -> `egress_blocked...`).
/// 2. Every registered extra hook (`false` -> `fetch_policy_hook_blocked`).
///
/// Scheme/`https` refusal runs before this chain on every hop, and DNS loopback
/// IP filtering runs after this chain before any fresh socket connect.
pub(crate) struct FetchPolicyChain<'a> {
    policy: EgressPolicy,
    extra_hooks: &'a [ExtraPolicyHook],
}

impl FetchPolicyChain<'_> {
    pub(crate) fn check_pre_connect(&self, url: &Url, redirect_hop: usize) -> Result<(), String> {
        // Step 1 (always runs first, independent of hook return values): egress host policy.
        self.check_egress_host(url)?;
        // Step 2: run all extra tightening hooks in registration order; any refusal blocks.
        for hook in self.extra_hooks {
            let path = if url.path.is_empty() {
                "/"
            } else {
                url.path.as_str()
            };
            let ctx = PolicyCheckContext {
                url,
                scheme: url.scheme.as_str(),
                host: url.host.as_str(),
                port: url.effective_port().unwrap_or(80),
                path,
                query: url.query.as_deref(),
                redirect_hop,
                resolved_ips: &[],
            };
            if !(hook)(&ctx) {
                return Err(format!(
                    "fetch_policy_hook_blocked: extra policy hook rejected '{path}' (redirect_hop={redirect_hop})"
                ));
            }
        }
        Ok(())
    }

    fn check_egress_host(&self, url: &Url) -> Result<(), String> {
        if self.policy == EgressPolicy::LoopbackOnly {
            let h = url.host.to_ascii_lowercase();
            if !matches!(h.as_str(), "127.0.0.1" | "localhost" | "::1") {
                return Err(format!(
                    "egress_blocked_public_internet_disabled: '{}'",
                    url.host
                ));
            }
        }
        Ok(())
    }

    fn filter_loopback_addrs(
        &self,
        addrs: Vec<std::net::SocketAddr>,
        addr_string: &str,
    ) -> Result<Vec<std::net::SocketAddr>, String> {
        let filtered: Vec<_> = addrs
            .into_iter()
            .filter(|addr: &std::net::SocketAddr| {
                self.policy == EgressPolicy::AllowAll || addr.ip().is_loopback()
            })
            .collect();
        if filtered.is_empty() {
            return Err(format!("no_socket_addresses_for_host: {addr_string}"));
        }
        Ok(filtered)
    }
}

/// Per-origin idle TCP connection pool shared via `Arc` within a session transport context.
pub struct ConnectionPool {
    idle: Mutex<HashMap<String, Vec<PooledConnection>>>,
}

impl Default for ConnectionPool {
    fn default() -> Self {
        Self::new()
    }
}

impl ConnectionPool {
    pub fn new() -> Self {
        Self {
            idle: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn take_idle(&self, origin: &str, idle_timeout: Duration) -> Option<TcpStream> {
        let mut map = self.idle.lock().unwrap_or_else(|e| e.into_inner());
        let list = map.get_mut(origin)?;
        let now = Instant::now();
        while let Some(p) = list.pop() {
            if now.saturating_duration_since(p.returned_at) <= idle_timeout {
                return Some(p.stream);
            }
        }
        None
    }

    pub(crate) fn put_idle(
        &self,
        origin: String,
        stream: TcpStream,
        max_per_origin: usize,
        idle_timeout: Duration,
    ) {
        if max_per_origin == 0 {
            return;
        }
        let now = Instant::now();
        let mut map = self.idle.lock().unwrap_or_else(|e| e.into_inner());
        for list in map.values_mut() {
            list.retain(|p| now.saturating_duration_since(p.returned_at) <= idle_timeout);
        }
        map.retain(|_, list| !list.is_empty());
        if map.values().map(Vec::len).sum::<usize>() >= MAX_TOTAL_IDLE_CONNECTIONS {
            return;
        }
        let list = map.entry(origin).or_default();
        if list.len() >= max_per_origin {
            return;
        }
        list.push(PooledConnection {
            stream,
            returned_at: now,
        });
    }

    fn total_idle(&self) -> usize {
        let map = self.idle.lock().unwrap_or_else(|e| e.into_inner());
        map.values().map(Vec::len).sum()
    }
}

/// HTTP response (or synthetic response for `file://` loads).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchResponse {
    pub final_url: String,
    pub status: u16,
    pub reason: String,
    /// Header names are lowercased and values trimmed.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl FetchResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn content_type(&self) -> Option<&str> {
        self.header("content-type")
    }

    /// Body decoded as UTF-8 (lossy), with a leading U+FEFF BOM stripped.
    pub fn body_text(&self) -> String {
        let bytes = if self.body.starts_with(&[0xEF, 0xBB, 0xBF]) {
            &self.body[3..]
        } else {
            &self.body[..]
        };
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Trait abstracting resource fetching by URL.
pub trait PageFetcher: Send {
    fn fetch(&self, url: &Url) -> Result<FetchResponse, String>;
}

impl<F: Fn(&Url) -> Result<FetchResponse, String> + Send> PageFetcher for F {
    fn fetch(&self, url: &Url) -> Result<FetchResponse, String> {
        self(url)
    }
}

/// Pure-`std` loopback-guarded HTTP/1.1 and `file://` fetcher.
/// Cloning shares the cookie jar and connection pool (`Arc`), copying config fields.
pub struct HttpFetcher {
    pub policy: EgressPolicy,
    pub max_body_bytes: usize,
    pub max_header_bytes: usize,
    pub max_redirects: usize,
    pub timeout_ms: u64,
    pub max_idle_per_origin: usize,
    pub pool_idle_timeout_ms: u64,
    cookies: SharedCookieJar,
    pub(crate) pool: Arc<ConnectionPool>,
    extra_hooks: Vec<ExtraPolicyHook>,
}

impl Clone for HttpFetcher {
    fn clone(&self) -> Self {
        Self {
            policy: self.policy,
            max_body_bytes: self.max_body_bytes,
            max_header_bytes: self.max_header_bytes,
            max_redirects: self.max_redirects,
            timeout_ms: self.timeout_ms,
            max_idle_per_origin: self.max_idle_per_origin,
            pool_idle_timeout_ms: self.pool_idle_timeout_ms,
            cookies: Arc::clone(&self.cookies),
            pool: Arc::clone(&self.pool),
            extra_hooks: self.extra_hooks.clone(),
        }
    }
}

impl Default for HttpFetcher {
    fn default() -> Self {
        Self {
            policy: EgressPolicy::LoopbackOnly,
            max_body_bytes: 2 * 1024 * 1024,
            max_header_bytes: 64 * 1024,
            max_redirects: 5,
            timeout_ms: 5000,
            max_idle_per_origin: DEFAULT_MAX_IDLE_PER_ORIGIN,
            pool_idle_timeout_ms: DEFAULT_POOL_IDLE_TIMEOUT_MS,
            cookies: Arc::new(Mutex::new(CookieJar::new())),
            pool: Arc::new(ConnectionPool::new()),
            extra_hooks: Vec::new(),
        }
    }
}

impl HttpFetcher {
    pub fn new(policy: EgressPolicy) -> Self {
        Self {
            policy,
            ..Self::default()
        }
    }

    pub fn with_shared_cookie_jar(cookies: SharedCookieJar) -> Self {
        Self {
            cookies,
            ..Self::default()
        }
    }

    pub fn with_shared_context(cookies: SharedCookieJar, pool: Arc<ConnectionPool>) -> Self {
        Self {
            cookies,
            pool,
            ..Self::default()
        }
    }

    pub fn cookie_jar(&self) -> SharedCookieJar {
        Arc::clone(&self.cookies)
    }

    /// Point this fetcher at another fetcher's session cookie jar and connection pool.
    pub fn share_session_transport(&mut self, other: &HttpFetcher) {
        self.cookies = Arc::clone(&other.cookies);
        self.pool = Arc::clone(&other.pool);
    }

    pub fn pooled_idle_connections(&self) -> usize {
        self.pool.total_idle()
    }

    /// Append a tightening-only policy hook (builder style, consuming `self`).
    ///
    /// Hooks run on every HTTP hop (initial request and every redirect target)
    /// before connection-pool checkout and before any socket connect/write.
    /// They can only further restrict requests: built-in scheme/`https` refusal,
    /// `LoopbackOnly` egress policy, and post-DNS loopback IP filtering always run
    /// independently and cannot be bypassed by a hook returning `true`.
    pub fn with_extra_policy_hook<F>(mut self, hook: F) -> Self
    where
        F: Fn(&PolicyCheckContext<'_>) -> bool + Send + Sync + 'static,
    {
        self.add_policy_hook(hook);
        self
    }

    /// Append a tightening-only policy hook in place (`&mut self` variant).
    pub fn add_policy_hook<F>(&mut self, hook: F)
    where
        F: Fn(&PolicyCheckContext<'_>) -> bool + Send + Sync + 'static,
    {
        self.extra_hooks.push(Arc::new(hook));
    }

    pub(crate) fn policy_chain(&self) -> FetchPolicyChain<'_> {
        FetchPolicyChain {
            policy: self.policy,
            extra_hooks: &self.extra_hooks,
        }
    }

    pub(crate) fn store_cookies(&self, url: &Url, headers: &[(String, String)]) {
        let now = epoch_now_ms();
        let req_path = if url.path.is_empty() { "/" } else { &url.path };
        let mut jar = lock_cookie_jar(&self.cookies);
        for (name, value) in headers {
            if name == "set-cookie" {
                jar.store_from_header(value, &url.host, req_path, now);
            }
        }
    }

    pub(crate) fn cookie_header(&self, url: &Url) -> Option<String> {
        let now = epoch_now_ms();
        let is_secure = url.scheme == "https";
        let req_path = if url.path.is_empty() { "/" } else { &url.path };
        let jar = lock_cookie_jar(&self.cookies);
        jar.cookie_header(&url.host, req_path, is_secure, now)
    }

    /// Decode `%XX` sequences in a `file://` URL path into a UTF-8 string. Invalid escapes fail closed.
    fn percent_decode_path(path: &str) -> Result<String, String> {
        if !path.as_bytes().contains(&b'%') {
            return Ok(path.to_string());
        }
        let bytes = path.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                if i + 2 >= bytes.len() {
                    return Err("file_path_bad_percent_encoding: truncated escape".to_string());
                }
                let hi = (bytes[i + 1] as char)
                    .to_digit(16)
                    .ok_or_else(|| "file_path_bad_percent_encoding: non-hex digit".to_string())?;
                let lo = (bytes[i + 2] as char)
                    .to_digit(16)
                    .ok_or_else(|| "file_path_bad_percent_encoding: non-hex digit".to_string())?;
                out.push(((hi << 4) | lo) as u8);
                i += 3;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(out)
            .map_err(|_| "file_path_bad_percent_encoding: invalid utf-8".to_string())
    }

    fn fetch_file(&self, url: &Url) -> Result<FetchResponse, String> {
        if !url.host.is_empty() && !url.host.eq_ignore_ascii_case("localhost") {
            return Err(format!("file_remote_host_not_allowed: '{}'", url.host));
        }
        let decoded = Self::percent_decode_path(&url.path)?;
        // Percent-encoded separators (`%2F`/`%5C`) are decoded *after* URL path
        // normalization: a leading `//` would otherwise become a Windows UNC path
        // to a remote host, bypassing authority and LoopbackOnly checks.
        if decoded.starts_with("//")
            || decoded.contains('\\')
            || decoded.chars().any(char::is_control)
        {
            return Err("file_path_unc_or_control_not_allowed".to_string());
        }
        let path_str = decoded.as_str();
        #[cfg(windows)]
        let fs_path = if path_str.len() > 3
            && path_str.starts_with('/')
            && path_str.as_bytes()[1].is_ascii_alphabetic()
            && path_str.as_bytes()[2] == b':'
        {
            path_str[1..].to_string()
        } else {
            path_str.to_string()
        };
        #[cfg(not(windows))]
        let fs_path = path_str.to_string();

        if let Ok(meta) = std::fs::metadata(&fs_path) {
            if meta.len() > self.max_body_bytes as u64 {
                return Err(format!(
                    "file_too_large: {} bytes exceeds max_body_bytes {}",
                    meta.len(),
                    self.max_body_bytes
                ));
            }
        }
        let file = std::fs::File::open(&fs_path)
            .map_err(|e| format!("file_read_failed ('{fs_path}'): {e}"))?;
        let mut body = Vec::new();
        let read_limit = self.max_body_bytes.saturating_add(1);
        file.take(read_limit as u64)
            .read_to_end(&mut body)
            .map_err(|e| format!("file_read_failed ('{fs_path}'): {e}"))?;
        if body.len() > self.max_body_bytes {
            return Err("body_too_large: file exceeded max_body_bytes while reading".to_string());
        }
        let ext = std::path::Path::new(&fs_path)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let mime = match ext.as_str() {
            "html" | "htm" => "text/html; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "txt" => "text/plain; charset=utf-8",
            _ => "application/octet-stream",
        };
        Ok(FetchResponse {
            final_url: url.to_url_string(),
            status: 200,
            reason: "OK".to_string(),
            headers: vec![("content-type".to_string(), mime.to_string())],
            body,
        })
    }

    pub(crate) fn connect_tcp(&self, url: &Url, deadline: Instant) -> Result<TcpStream, String> {
        let port = url.effective_port().unwrap_or(80);
        let addr_string = if url.host.contains(':') {
            format!("[{}]:{port}", url.host)
        } else {
            format!("{}:{port}", url.host)
        };
        let resolved: Vec<_> = addr_string
            .to_socket_addrs()
            .map_err(|e| format!("dns_resolution_failed ({addr_string}): {e}"))?
            .collect();
        let addrs = self
            .policy_chain()
            .filter_loopback_addrs(resolved, &addr_string)?;
        let mut last_err = String::new();
        let mut connected: Option<TcpStream> = None;
        for addr in &addrs {
            let rem = remaining_budget(deadline)?;
            let connect_timeout = Duration::from_millis(rem.as_millis().clamp(1, 3000) as u64);
            match TcpStream::connect_timeout(addr, connect_timeout) {
                Ok(s) => {
                    connected = Some(s);
                    break;
                }
                Err(e) => last_err = e.to_string(),
            }
        }
        let stream =
            connected.ok_or_else(|| format!("tcp_connect_failed ({addr_string}): {last_err}"))?;
        let io_timeout = remaining_budget(deadline)?;
        stream
            .set_read_timeout(Some(io_timeout))
            .map_err(|e| format!("set_read_timeout_failed: {e}"))?;
        stream
            .set_write_timeout(Some(io_timeout))
            .map_err(|e| format!("set_write_timeout_failed: {e}"))?;
        let _ = stream.set_nodelay(true);
        Ok(stream)
    }

    fn build_request(&self, url: &Url) -> String {
        let mut target = if url.path.is_empty() {
            "/".to_string()
        } else {
            url.path.clone()
        };
        if let Some(q) = &url.query {
            target.push('?');
            target.push_str(q);
        }
        let mut req = format!(
            "GET {target} HTTP/1.1\r\nHost: {}\r\nUser-Agent: XingtianStdHttp/1.0\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: keep-alive\r\n",
            url.authority()
        );
        if let Some(c) = self.cookie_header(url) {
            req.push_str(&format!("Cookie: {c}\r\n"));
        }
        req.push_str("\r\n");
        req
    }

    fn fetch_http_once(
        &self,
        url: &Url,
        redirect_hop: usize,
        deadline: Instant,
    ) -> Result<FetchResponse, String> {
        if request_target_has_unsafe_chars(url) {
            return Err("http_request_unsafe_characters".to_string());
        }
        // Policy chain runs on EVERY URL/hop strictly before pool checkout: a pooled
        // TCP socket is reused only as transport, never as prior path authorization.
        self.policy_chain().check_pre_connect(url, redirect_hop)?;
        let port = url.effective_port().unwrap_or(80);
        let origin_key = format!("{}:{}:{port}", url.scheme, url.host.to_ascii_lowercase());
        let idle_timeout = Duration::from_millis(self.pool_idle_timeout_ms.max(1));

        for attempt in 0..=MAX_STALE_RETRIES {
            let pooled = if attempt == 0 {
                self.pool.take_idle(&origin_key, idle_timeout)
            } else {
                None
            };
            let reused = pooled.is_some();
            let stream = match pooled {
                Some(s) => s,
                None => self.connect_tcp(url, deadline)?,
            };
            let (result, reusable_stream, saw_response_bytes) =
                self.exchange_on_stream(url, deadline, stream);
            if let Some(s) = reusable_stream {
                self.pool.put_idle(
                    origin_key.clone(),
                    s,
                    self.max_idle_per_origin,
                    idle_timeout,
                );
            }
            match result {
                Ok(resp) => return Ok(resp),
                Err(e) => {
                    // Only a pooled connection that produced zero response bytes may
                    // be retried once on a fresh socket (never after partial response,
                    // never more than MAX_STALE_RETRIES, never endlessly on fresh sockets).
                    if reused && !saw_response_bytes && attempt < MAX_STALE_RETRIES {
                        continue;
                    }
                    return Err(e);
                }
            }
        }
        Err("http_total_deadline_exceeded".to_string())
    }

    fn exchange_on_stream(
        &self,
        url: &Url,
        deadline: Instant,
        mut stream: TcpStream,
    ) -> (Result<FetchResponse, String>, Option<TcpStream>, bool) {
        let req = self.build_request(url);
        let write_res = (|| -> Result<(), String> {
            stream
                .set_write_timeout(Some(remaining_budget(deadline)?))
                .map_err(|e| format!("set_write_timeout_failed: {e}"))?;
            stream
                .write_all(req.as_bytes())
                .map_err(|e| format!("request_write_failed: {e}"))?;
            stream
                .flush()
                .map_err(|e| format!("request_flush_failed: {e}"))
        })();
        if let Err(e) = write_res {
            return (Err(e), None, false);
        }

        let mut reader = BufReader::new(CountingStream::new(stream));
        let mut header_bytes_total = 0usize;
        let max_line = self.max_header_bytes.max(256);
        let mut interim_blocks = 0;
        let head = loop {
            if let Err(e) = apply_read_timeout(&reader, deadline) {
                let saw = reader.get_ref().bytes_read > 0;
                return (Err(e), None, saw);
            }
            match self.read_header_block(&mut reader, &mut header_bytes_total, max_line) {
                Ok(h) => {
                    if (100..200).contains(&h.status) && h.status != 101 {
                        interim_blocks += 1;
                        if interim_blocks > 4 {
                            let saw = reader.get_ref().bytes_read > 0;
                            return (Err("too_many_interim_responses".to_string()), None, saw);
                        }
                        continue;
                    }
                    break h;
                }
                Err(e) => {
                    let saw = reader.get_ref().bytes_read > 0;
                    return (Err(e), None, saw);
                }
            }
        };
        let saw_response_bytes = reader.get_ref().bytes_read > 0;

        if let Some(enc) = header_value(&head.headers, "content-encoding") {
            if !enc.trim().eq_ignore_ascii_case("identity") && !enc.trim().is_empty() {
                return (
                    Err(format!("unsupported_content_encoding: {enc}")),
                    None,
                    saw_response_bytes,
                );
            }
        }

        let cl_values: Vec<String> = head
            .headers
            .iter()
            .filter(|(k, _)| k == "content-length")
            .map(|(_, v)| v.clone())
            .collect();
        let te_values: Vec<String> = head
            .headers
            .iter()
            .filter(|(k, _)| k == "transfer-encoding")
            .map(|(_, v)| v.clone())
            .collect();
        let has_cl = !cl_values.is_empty();
        let has_te = !te_values.is_empty();

        // TE+CL must be rejected outright (never TE-first or CL-first silently).
        if has_te && has_cl {
            return (
                Err(
                    "invalid_http_response: both Transfer-Encoding and Content-Length present"
                        .to_string(),
                ),
                None,
                saw_response_bytes,
            );
        }
        if cl_values.len() > 1 || cl_values.iter().any(|v| v.contains(',')) {
            return (
                Err(
                    "invalid_http_response: multiple or comma-separated Content-Length values"
                        .to_string(),
                ),
                None,
                saw_response_bytes,
            );
        }

        let bodyless_status = head.status == 101 || head.status == 204 || head.status == 304;
        let (body_result, length_delimited): (Result<Vec<u8>, String>, bool) = if bodyless_status {
            (Ok(Vec::new()), head.status != 101)
        } else if has_cl {
            let s = cl_values[0].trim();
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return (
                    Err(format!("invalid_content_length: '{s}'")),
                    None,
                    saw_response_bytes,
                );
            }
            let len: usize = match s.parse() {
                Ok(n) => n,
                Err(_) => {
                    return (
                        Err(format!("content_length_out_of_range: '{s}'")),
                        None,
                        saw_response_bytes,
                    );
                }
            };
            if len > self.max_body_bytes {
                return (
                    Err(format!(
                        "body_too_large: content-length {len} exceeds max {}",
                        self.max_body_bytes
                    )),
                    None,
                    saw_response_bytes,
                );
            }
            let mut buf = vec![0u8; len];
            let r = self.read_fixed_body(&mut reader, &mut buf, deadline);
            (r.map(|_| buf), true)
        } else if has_te {
            let te = te_values.join(",");
            let tokens: Vec<&str> = te
                .split(',')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .collect();
            if tokens.len() == 1 && tokens[0].eq_ignore_ascii_case("chunked") {
                (self.read_chunked_body(&mut reader, deadline), true)
            } else {
                (Err(format!("unsupported_transfer_encoding: {te}")), false)
            }
        } else {
            (self.read_eof_body(&mut reader, deadline), false)
        };

        let body = match body_result {
            Ok(b) => b,
            Err(e) => return (Err(e), None, reader.get_ref().bytes_read > 0),
        };

        let close_tok = connection_has_token(&head.headers, "close");
        let keep_alive_tok = connection_has_token(&head.headers, "keep-alive");
        let keep_alive = (head.http11 || keep_alive_tok) && !close_tok;
        let can_reuse = length_delimited && keep_alive;
        let buffer_empty = reader.buffer().is_empty();
        let within_deadline = deadline.checked_duration_since(Instant::now()).is_some();
        let stream_out = if can_reuse && buffer_empty && within_deadline {
            Some(reader.into_inner().into_inner())
        } else {
            None
        };

        if !within_deadline {
            return (
                Err("http_total_deadline_exceeded".to_string()),
                stream_out,
                saw_response_bytes,
            );
        }

        (
            Ok(FetchResponse {
                final_url: url.to_url_string(),
                status: head.status,
                reason: head.reason,
                headers: head.headers,
                body,
            }),
            stream_out,
            saw_response_bytes,
        )
    }

    pub(crate) fn read_header_block(
        &self,
        reader: &mut BufReader<CountingStream>,
        header_bytes_total: &mut usize,
        max_line: usize,
    ) -> Result<ParsedHead, String> {
        let status_line =
            read_line_bounded(reader, max_line, header_bytes_total, self.max_header_bytes)?;
        if status_line.is_empty() {
            return Err("unexpected_eof_before_status_line".to_string());
        }
        let line_str = strip_line_ending(&status_line);
        let line_str =
            std::str::from_utf8(line_str).map_err(|_| "status_line_not_utf8".to_string())?;
        let (version, rest) = line_str
            .split_once(' ')
            .ok_or_else(|| format!("malformed_status_line: '{line_str}'"))?;
        if !version.starts_with("HTTP/") {
            return Err(format!("not_an_http_response: '{version}'"));
        }
        let http11 = !version.eq_ignore_ascii_case("HTTP/1.0");
        let (code_str, reason_str) = match rest.split_once(' ') {
            Some((c, r)) => (c, r.trim()),
            None => (rest.trim(), ""),
        };
        let status: u16 = code_str
            .parse()
            .map_err(|_| format!("invalid_status_code: '{code_str}'"))?;

        let mut headers: Vec<(String, String)> = Vec::new();
        loop {
            let raw =
                read_line_bounded(reader, max_line, header_bytes_total, self.max_header_bytes)?;
            if raw.is_empty() {
                return Err("unexpected_eof_in_headers".to_string());
            }
            let text = strip_line_ending(&raw);
            if text.is_empty() {
                break;
            }
            let text = std::str::from_utf8(text).map_err(|_| "header_line_not_utf8".to_string())?;
            if text.chars().any(|c| c.is_control() && c != '\t') {
                return Err("header_line_contains_forbidden_control_characters".to_string());
            }
            let (name, value) = text
                .split_once(':')
                .ok_or_else(|| format!("malformed_header_line: '{text}'"))?;
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
        Ok(ParsedHead {
            http11,
            status,
            reason: reason_str.to_string(),
            headers,
        })
    }

    fn read_exact_bounded(
        &self,
        reader: &mut BufReader<CountingStream>,
        buf: &mut [u8],
        deadline: Instant,
    ) -> Result<(), String> {
        let mut offset = 0usize;
        while offset < buf.len() {
            apply_read_timeout(reader, deadline)?;
            let n = reader
                .read(&mut buf[offset..])
                .map_err(|e| format!("body_truncated: {e}"))?;
            if n == 0 {
                return Err("body_truncated: unexpected eof during body read".to_string());
            }
            offset += n;
        }
        Ok(())
    }

    fn read_fixed_body(
        &self,
        reader: &mut BufReader<CountingStream>,
        buf: &mut [u8],
        deadline: Instant,
    ) -> Result<(), String> {
        let mut offset = 0usize;
        while offset < buf.len() {
            apply_read_timeout(reader, deadline)?;
            let n = reader
                .read(&mut buf[offset..])
                .map_err(|e| format!("body_truncated: {e}"))?;
            if n == 0 {
                return Err("body_truncated: eof before content-length reached".to_string());
            }
            offset += n;
        }
        Ok(())
    }

    fn read_chunked_body(
        &self,
        reader: &mut BufReader<CountingStream>,
        deadline: Instant,
    ) -> Result<Vec<u8>, String> {
        let mut out: Vec<u8> = Vec::new();
        loop {
            apply_read_timeout(reader, deadline)?;
            let mut ignored_header_bytes = 0usize;
            let line = read_line_bounded(reader, 1024, &mut ignored_header_bytes, 1024)?;
            if line.is_empty() {
                return Err("body_truncated: eof before chunk size".to_string());
            }
            let line_str = std::str::from_utf8(strip_line_ending(&line))
                .map_err(|_| "chunk_size_line_not_utf8".to_string())?;
            let hex = line_str.split(';').next().unwrap_or("").trim();
            if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("invalid_chunk_size: '{hex}'"));
            }
            let size = usize::from_str_radix(hex, 16)
                .map_err(|_| format!("chunk_size_overflow: '{hex}'"))?;
            if size == 0 {
                let mut trailer_bytes = 0usize;
                loop {
                    apply_read_timeout(reader, deadline)?;
                    let tline = read_line_bounded(
                        reader,
                        self.max_header_bytes.max(256),
                        &mut trailer_bytes,
                        self.max_header_bytes,
                    )?;
                    if tline.is_empty() {
                        return Err("body_truncated: eof in chunk trailers".to_string());
                    }
                    let text = std::str::from_utf8(strip_line_ending(&tline))
                        .map_err(|_| "chunk_trailer_invalid_characters".to_string())?;
                    let has_control = text.chars().any(|c| c.is_control() && c != '\t');
                    if has_control {
                        return Err("chunk_trailer_invalid_characters".to_string());
                    }
                    if text.is_empty() {
                        break;
                    }
                }
                break;
            }
            if size > self.max_body_bytes.saturating_sub(out.len()) {
                return Err(format!(
                    "body_too_large: chunked body exceeds max {}",
                    self.max_body_bytes
                ));
            }
            let start = out.len();
            out.resize(start + size, 0);
            self.read_exact_bounded(reader, &mut out[start..], deadline)?;
            let mut crlf = [0u8; 2];
            self.read_exact_bounded(reader, &mut crlf, deadline)?;
            if crlf != *b"\r\n" {
                return Err("invalid_chunk_terminator_expected_crlf".to_string());
            }
        }
        Ok(out)
    }

    fn read_eof_body(
        &self,
        reader: &mut BufReader<CountingStream>,
        deadline: Instant,
    ) -> Result<Vec<u8>, String> {
        let mut out: Vec<u8> = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            apply_read_timeout(reader, deadline)?;
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("body_read_to_eof_failed: {e}"))?;
            if n == 0 {
                break;
            }
            if n > self.max_body_bytes.saturating_sub(out.len()) {
                return Err(format!(
                    "body_too_large: eof-delimited body exceeds max {}",
                    self.max_body_bytes
                ));
            }
            out.extend_from_slice(&buf[..n]);
        }
        Ok(out)
    }
}

pub(crate) struct CountingStream {
    inner: TcpStream,
    pub(crate) bytes_read: usize,
}

impl CountingStream {
    pub(crate) fn new(stream: TcpStream) -> Self {
        Self {
            inner: stream,
            bytes_read: 0,
        }
    }

    pub(crate) fn into_inner(self) -> TcpStream {
        self.inner
    }
}

impl Read for CountingStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.bytes_read = self.bytes_read.saturating_add(n);
        Ok(n)
    }
}

pub(crate) fn remaining_budget(deadline: Instant) -> Result<Duration, String> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .map(|d| d.max(Duration::from_millis(1)))
        .ok_or_else(|| "http_total_deadline_exceeded".to_string())
}

pub(crate) fn apply_read_timeout(
    reader: &BufReader<CountingStream>,
    deadline: Instant,
) -> Result<(), String> {
    reader
        .get_ref()
        .inner
        .set_read_timeout(Some(remaining_budget(deadline)?))
        .map_err(|e| format!("set_read_timeout_failed: {e}"))
}

pub(crate) fn read_line_bounded<R: Read>(
    reader: &mut BufReader<R>,
    max_line: usize,
    accumulated: &mut usize,
    max_total: usize,
) -> Result<Vec<u8>, String> {
    let mut line = Vec::new();
    let limit = max_line.saturating_add(1) as u64;
    let n = (&mut *reader)
        .take(limit)
        .read_until(b'\n', &mut line)
        .map_err(|e| format!("line_read_error: {e}"))?;
    if n == 0 {
        return Ok(Vec::new());
    }
    *accumulated = accumulated.saturating_add(n);
    if *accumulated > max_total {
        return Err(format!(
            "header_too_large: accumulated {max_total} byte limit exceeded"
        ));
    }
    if line.len() > max_line {
        return Err(format!("header_line_too_large: exceeds {max_line} bytes"));
    }
    Ok(line)
}

pub(crate) fn strip_line_ending(mut bytes: &[u8]) -> &[u8] {
    if bytes.last() == Some(&b'\n') {
        bytes = &bytes[..bytes.len() - 1];
    }
    if bytes.last() == Some(&b'\r') {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

pub(crate) fn request_target_has_unsafe_chars(url: &Url) -> bool {
    let unsafe_chars = |s: &str| s.chars().any(|c| c.is_control() || c.is_whitespace());
    unsafe_chars(&url.path)
        || url.query.as_deref().is_some_and(unsafe_chars)
        || unsafe_chars(&url.host)
        || unsafe_chars(&url.authority())
}

pub(crate) fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

pub(crate) fn connection_has_token(headers: &[(String, String)], token: &str) -> bool {
    headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("connection"))
        .any(|(_, v)| {
            v.split(',')
                .map(str::trim)
                .any(|part| part.eq_ignore_ascii_case(token))
        })
}

fn epoch_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl PageFetcher for HttpFetcher {
    fn fetch(&self, url: &Url) -> Result<FetchResponse, String> {
        let mut current = url.clone();
        let mut hops: usize = 0;
        let deadline = Instant::now() + Duration::from_millis(self.timeout_ms.max(1));
        loop {
            match current.scheme.as_str() {
                "https" => return Err("https_tls_unsupported_pure_std".to_string()),
                "about" => return Err("about_scheme_is_handled_by_browser_session".to_string()),
                "file" => return self.fetch_file(&current),
                "http" => {}
                other => return Err(format!("unsupported_fetch_scheme: '{other}'")),
            }

            let resp = self.fetch_http_once(&current, hops, deadline)?;
            self.store_cookies(&current, &resp.headers);

            if matches!(resp.status, 301 | 302 | 303 | 307 | 308) {
                if let Some(location) = resp.header("location") {
                    hops = hops.saturating_add(1);
                    if hops > self.max_redirects {
                        return Err(format!(
                            "too_many_redirects: exceeded max_redirects {}",
                            self.max_redirects
                        ));
                    }
                    let next = current
                        .resolve(location)
                        .map_err(|e| format!("invalid_redirect_location: {e}"))?;
                    current = next;
                    continue;
                }
            }

            return Ok(resp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn defaults_and_helpers() {
        let f = HttpFetcher::default();
        assert_eq!(f.policy, EgressPolicy::LoopbackOnly);
        assert_eq!(f.max_body_bytes, 2 * 1024 * 1024);
        assert_eq!(f.max_header_bytes, 64 * 1024);
        assert_eq!(f.max_redirects, 5);
        assert_eq!(f.timeout_ms, 5000);
        let r = FetchResponse {
            final_url: "http://x/".into(),
            status: 200,
            reason: "OK".into(),
            headers: vec![("content-type".into(), "text/html".into())],
            body: vec![0xEF, 0xBB, 0xBF, b'h', b'i'],
        };
        assert_eq!(r.content_type(), Some("text/html"));
        assert_eq!(r.body_text(), "hi");
    }

    #[test]
    fn bare_lf_and_100_continue_work() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let resp = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 Fine\nContent-Type: text/plain\nContent-Length: 5\n\nhello";
                let _ = stream.write_all(resp);
            }
        });
        let url = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
        let resp = HttpFetcher::default().fetch(&url).unwrap();
        handle.join().unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(resp.reason, "Fine");
        assert_eq!(resp.body_text(), "hello");
    }
}
