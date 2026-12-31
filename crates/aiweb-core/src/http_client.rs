//! Pure-`std` HTTP/1.1 and `file://` resource loader for XINGTIAN.
//!
//! Scope and honest limits:
//! - HTTP/1.1 over plaintext TCP only. **HTTPS/TLS is not supported** in pure `std` and is
//!   refused unconditionally *before* any socket connect (`https_tls_unsupported_pure_std`);
//!   there is never an HTTPS-to-HTTP downgrade.
//! - Default public internet egress is **closed**: `EgressPolicy::default()` is
//!   `EgressPolicy::LoopbackOnly`, which rejects non-loopback hosts before DNS resolution
//!   or connection, including on redirect hops. This is not a full SSRF sandbox (e.g. DNS
//!   rebinding or OS proxy settings are out of scope).
//! - No compression (only `identity` `Content-Encoding` is accepted), no HTTP/2, no
//!   persistent connections (`Connection: close`), minimal per-host cookie jar without
//!   domain/path/secure attribute isolation, and no claim of browser compatibility or
//!   sandbox/security acceptance. `about:` URLs are left to the browser session layer.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::time::Duration;

use crate::url::Url;

type HeaderBlock = (u16, String, Vec<(String, String)>);

/// Outbound network policy for HTTP fetches. Defaults to loopback-only (egress closed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EgressPolicy {
    #[default]
    LoopbackOnly,
    AllowAll,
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
pub struct HttpFetcher {
    pub policy: EgressPolicy,
    pub max_body_bytes: usize,
    pub max_header_bytes: usize,
    pub max_redirects: usize,
    pub timeout_ms: u64,
    cookies: Mutex<BTreeMap<String, BTreeMap<String, String>>>,
}

impl Default for HttpFetcher {
    fn default() -> Self {
        Self {
            policy: EgressPolicy::LoopbackOnly,
            max_body_bytes: 2 * 1024 * 1024,
            max_header_bytes: 64 * 1024,
            max_redirects: 5,
            timeout_ms: 5000,
            cookies: Mutex::new(BTreeMap::new()),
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

    fn check_policy(&self, url: &Url) -> Result<(), String> {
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

    fn store_cookies(&self, host: &str, headers: &[(String, String)]) {
        let mut jar = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        let entry = jar.entry(host.to_ascii_lowercase()).or_default();
        for (name, value) in headers {
            if name == "set-cookie" {
                let pair = value.split(';').next().unwrap_or("");
                if let Some((k, v)) = pair.split_once('=') {
                    let k = k.trim();
                    let v = v.trim();
                    if !k.is_empty() {
                        entry.insert(k.to_string(), v.to_string());
                    }
                }
            }
        }
    }

    fn cookie_header(&self, host: &str) -> Option<String> {
        let jar = self.cookies.lock().unwrap_or_else(|e| e.into_inner());
        let map = jar.get(&host.to_ascii_lowercase())?;
        if map.is_empty() {
            return None;
        }
        Some(
            map.iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; "),
        )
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

    fn fetch_http_once(&self, url: &Url) -> Result<FetchResponse, String> {
        if request_target_has_unsafe_chars(url) {
            return Err("http_request_unsafe_characters".to_string());
        }
        self.check_policy(url)?;
        let port = url.effective_port().unwrap_or(80);
        let addr_string = if url.host.contains(':') {
            format!("[{}]:{port}", url.host)
        } else {
            format!("{}:{port}", url.host)
        };
        let policy = self.policy;
        let addrs: Vec<_> = addr_string
            .to_socket_addrs()
            .map_err(|e| format!("dns_resolution_failed ({addr_string}): {e}"))?
            .filter(|addr: &std::net::SocketAddr| {
                policy == EgressPolicy::AllowAll || addr.ip().is_loopback()
            })
            .collect();
        if addrs.is_empty() {
            return Err(format!("no_socket_addresses_for_host: {addr_string}"));
        }
        let connect_timeout = Duration::from_millis(self.timeout_ms.clamp(1, 3000));
        let io_timeout = Duration::from_millis(self.timeout_ms.max(1));
        let mut last_err = String::new();
        let mut connected: Option<TcpStream> = None;
        for addr in &addrs {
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
        stream
            .set_read_timeout(Some(io_timeout))
            .map_err(|e| format!("set_read_timeout_failed: {e}"))?;
        stream
            .set_write_timeout(Some(io_timeout))
            .map_err(|e| format!("set_write_timeout_failed: {e}"))?;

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
            "GET {target} HTTP/1.1\r\nHost: {}\r\nUser-Agent: XingtianStdHttp/1.0\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n",
            url.authority()
        );
        if let Some(c) = self.cookie_header(&url.host) {
            req.push_str(&format!("Cookie: {c}\r\n"));
        }
        req.push_str("\r\n");

        let mut writer_stream = stream
            .try_clone()
            .map_err(|e| format!("stream_clone_failed: {e}"))?;
        writer_stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("request_write_failed: {e}"))?;
        writer_stream
            .flush()
            .map_err(|e| format!("request_flush_failed: {e}"))?;
        drop(writer_stream);

        let mut reader = BufReader::new(stream);
        let mut header_bytes_total = 0usize;
        let max_line = self.max_header_bytes.max(256);
        let mut interim_blocks = 0;
        let (status, reason, headers) = loop {
            let (status, reason, hdrs) =
                self.read_header_block(&mut reader, &mut header_bytes_total, max_line)?;
            if (100..200).contains(&status) && status != 101 {
                interim_blocks += 1;
                if interim_blocks > 4 {
                    return Err("too_many_interim_responses".to_string());
                }
                continue;
            }
            break (status, reason, hdrs);
        };

        if let Some(enc) = header_value(&headers, "content-encoding") {
            if !enc.trim().eq_ignore_ascii_case("identity") && !enc.trim().is_empty() {
                return Err(format!("unsupported_content_encoding: {enc}"));
            }
        }

        let body = if let Some(cl) = header_value(&headers, "content-length") {
            let s = cl.trim();
            if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!("invalid_content_length: '{s}'"));
            }
            let len: usize = s
                .parse()
                .map_err(|_| format!("content_length_out_of_range: '{s}'"))?;
            if len > self.max_body_bytes {
                return Err(format!(
                    "body_too_large: content-length {len} exceeds max {}",
                    self.max_body_bytes
                ));
            }
            let mut buf = vec![0u8; len];
            reader
                .read_exact(&mut buf)
                .map_err(|_| "body_truncated: eof before content-length reached".to_string())?;
            buf
        } else if let Some(te) = header_value(&headers, "transfer-encoding") {
            if te.to_ascii_lowercase().contains("chunked") {
                self.read_chunked_body(&mut reader)?
            } else {
                self.read_eof_body(&mut reader)?
            }
        } else {
            self.read_eof_body(&mut reader)?
        };

        Ok(FetchResponse {
            final_url: url.to_url_string(),
            status,
            reason,
            headers,
            body,
        })
    }

    fn read_header_block(
        &self,
        reader: &mut BufReader<TcpStream>,
        header_bytes_total: &mut usize,
        max_line: usize,
    ) -> Result<HeaderBlock, String> {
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
        Ok((status, reason_str.to_string(), headers))
    }

    fn read_exact_bounded(
        &self,
        reader: &mut BufReader<TcpStream>,
        buf: &mut [u8],
    ) -> Result<(), String> {
        reader
            .read_exact(buf)
            .map_err(|_| "body_truncated: unexpected eof during body read".to_string())
    }

    fn read_chunked_body(&self, reader: &mut BufReader<TcpStream>) -> Result<Vec<u8>, String> {
        let mut out: Vec<u8> = Vec::new();
        loop {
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
                    let tline = read_line_bounded(
                        reader,
                        self.max_header_bytes.max(256),
                        &mut trailer_bytes,
                        self.max_header_bytes,
                    )?;
                    if tline.is_empty() {
                        return Err("body_truncated: eof in chunk trailers".to_string());
                    }
                    if strip_line_ending(&tline).is_empty() {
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
            self.read_exact_bounded(reader, &mut out[start..])?;
            let mut crlf = [0u8; 2];
            self.read_exact_bounded(reader, &mut crlf)?;
            if crlf != *b"\r\n" {
                return Err("invalid_chunk_terminator_expected_crlf".to_string());
            }
        }
        Ok(out)
    }

    fn read_eof_body(&self, reader: &mut BufReader<TcpStream>) -> Result<Vec<u8>, String> {
        let mut out: Vec<u8> = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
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

fn read_line_bounded(
    reader: &mut BufReader<TcpStream>,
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

fn strip_line_ending(mut bytes: &[u8]) -> &[u8] {
    if bytes.last() == Some(&b'\n') {
        bytes = &bytes[..bytes.len() - 1];
    }
    if bytes.last() == Some(&b'\r') {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

fn request_target_has_unsafe_chars(url: &Url) -> bool {
    let unsafe_chars = |s: &str| s.chars().any(|c| c.is_control() || c.is_whitespace());
    unsafe_chars(&url.path)
        || url.query.as_deref().is_some_and(unsafe_chars)
        || unsafe_chars(&url.host)
        || unsafe_chars(&url.authority())
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

impl PageFetcher for HttpFetcher {
    fn fetch(&self, url: &Url) -> Result<FetchResponse, String> {
        let mut current = url.clone();
        let mut hops: usize = 0;
        loop {
            match current.scheme.as_str() {
                "https" => return Err("https_tls_unsupported_pure_std".to_string()),
                "about" => return Err("about_scheme_is_handled_by_browser_session".to_string()),
                "file" => return self.fetch_file(&current),
                "http" => {
                    self.check_policy(&current)?;
                }
                other => return Err(format!("unsupported_fetch_scheme: '{other}'")),
            }

            let resp = self.fetch_http_once(&current)?;
            self.store_cookies(&current.host, &resp.headers);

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
