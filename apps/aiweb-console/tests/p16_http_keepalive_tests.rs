//! P16-02 HTTP/1.1 keep-alive and exact Content-Length framing regression tests.
//!
//! Loopback TCP and child-process tests only; every socket has explicit timeouts
//! and every spawned daemon is killed and reaped via a Drop guard (also on panic).

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_http::{
    connection_header_has_token, connection_should_keep_alive, read_http_request_buf,
    try_read_http_request_buf, HttpResponse,
};
use aiweb_console::headless_json::{parse_json, JsonValue};
use aiweb_console::mcp_protocol::read_mcp_http_request_buffered;

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_daemon(bin: &str, args: &[&str], url_prefix: &str) -> (ChildGuard, u16) {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn daemon binary");
    let stderr = child.stderr.take().expect("stderr piped");
    let url_prefix = url_prefix.to_string();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let reader = BufReader::new(stderr);
        let mut sent = false;
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if !sent {
                if let Some(pos) = line.find(&url_prefix) {
                    let after = &line[pos + url_prefix.len()..];
                    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if let Ok(port) = digits.parse::<u16>() {
                        if port > 0 {
                            let _ = tx.send(port);
                            sent = true;
                        }
                    }
                }
            }
        }
    });
    let port = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("daemon listening port line");
    (ChildGuard(child), port)
}

fn spawn_browserd() -> (ChildGuard, u16) {
    spawn_daemon(
        env!("CARGO_BIN_EXE_aiweb-browserd"),
        &["--port", "0", "--host", "127.0.0.1"],
        "http://127.0.0.1:",
    )
}

fn spawn_mcp_http() -> (ChildGuard, u16) {
    spawn_daemon(
        env!("CARGO_BIN_EXE_aiweb-mcp"),
        &["--http", "--http-port", "0"],
        "http://127.0.0.1:",
    )
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback daemon");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .expect("write timeout");
    let _ = stream.set_nodelay(true);
    stream
}

struct ParsedResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl ParsedResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn text(&self) -> &str {
        std::str::from_utf8(&self.body).expect("utf8 response body")
    }
}

fn read_response(reader: &mut BufReader<TcpStream>) -> ParsedResponse {
    let mut status_line = String::new();
    let n = reader
        .read_line(&mut status_line)
        .expect("read status line");
    assert!(n > 0, "unexpected EOF before HTTP response status line");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad status line: {status_line:?}"));
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).expect("read header line");
        assert!(n > 0, "EOF inside HTTP response headers");
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        let (k, v) = trimmed.split_once(':').expect("header colon");
        headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
    let content_length: usize = headers
        .iter()
        .find(|(k, _)| k == "content-length")
        .map(|(_, v)| v.parse().expect("numeric content-length"))
        .expect("Content-Length present on response");
    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body).expect("exact response body");
    ParsedResponse {
        status,
        headers,
        body,
    }
}

fn post_raw(path: &str, body: &str, connection: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: {connection}\r\n\r\n{body}",
        body.len()
    )
}

fn get_raw(path: &str, connection: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: {connection}\r\n\r\n")
}

/// Deterministic `BufRead` that exposes only 1..=7 bytes at a time regardless of
/// how large a slice `fill_buf` is asked for.
struct TinyChunkBufRead {
    data: Vec<u8>,
    pos: usize,
    step: usize,
}

impl TinyChunkBufRead {
    fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            pos: 0,
            step: 0,
        }
    }

    fn window_len(&self) -> usize {
        const SIZES: [usize; 7] = [1, 3, 2, 7, 1, 4, 2];
        SIZES[self.step % SIZES.len()]
    }
}

impl BufRead for TinyChunkBufRead {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        let end = (self.pos + self.window_len()).min(self.data.len());
        Ok(&self.data[self.pos..end])
    }

    fn consume(&mut self, amt: usize) {
        let end = (self.pos + amt).min(self.data.len());
        self.step = self.step.wrapping_add(1);
        self.pos = end;
    }
}

impl Read for TinyChunkBufRead {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let avail = self.fill_buf()?;
        let n = avail.len().min(out.len());
        out[..n].copy_from_slice(&avail[..n]);
        self.consume(n);
        Ok(n)
    }
}

#[test]
fn tiny_chunk_bufread_exact_framing_and_connection_helpers() {
    let body1 = r#"{"msg":"你好, 世界","n":1}"#;
    let body3 = "日本語テキスト🦀";
    let r1 = format!(
        "POST /api/v1/session_create?x=%E4%B8%AD HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: keep-alive, foo\r\nContent-Length: {}\r\n\r\n{}",
        body1.len(),
        body1
    );
    let r2 = "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".to_string();
    let r3 = format!(
        "POST /api/v1/echo HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: keep-alive, Close\r\nContent-Length: {}\r\n\r\n{}",
        body3.len(),
        body3
    );
    let combined = format!("{r1}{r2}{r3}");
    let mut reader = TinyChunkBufRead::new(combined.into_bytes());

    let p1 = read_http_request_buf(&mut reader).expect("req1");
    assert_eq!(p1.method, "POST");
    assert_eq!(p1.path, "/api/v1/session_create");
    assert_eq!(p1.query_param("x"), Some("中"));
    assert_eq!(p1.body, body1.as_bytes());
    assert!(p1.wants_keep_alive());

    let p2 = read_http_request_buf(&mut reader).expect("req2");
    assert_eq!(p2.method, "GET");
    assert_eq!(p2.path, "/healthz");
    assert!(p2.body.is_empty());
    assert!(p2.wants_keep_alive());

    let p3 = read_http_request_buf(&mut reader).expect("req3");
    assert_eq!(p3.method, "POST");
    assert_eq!(p3.path, "/api/v1/echo");
    assert_eq!(p3.body, body3.as_bytes());
    assert!(
        !p3.wants_keep_alive(),
        "close token must win over keep-alive"
    );

    assert!(try_read_http_request_buf(&mut reader)
        .expect("clean eof")
        .is_none());
    let eof_err = read_http_request_buf(&mut reader).expect_err("clean EOF as Err");
    assert_eq!(eof_err.code, "invalid_argument");

    let partial = b"GET /healthz HTTP/1.1\r\nHost: 127";
    let mut partial_reader = TinyChunkBufRead::new(partial.to_vec());
    assert!(try_read_http_request_buf(&mut partial_reader).is_err());

    // Bounded header block and request-line caps keep their exact error codes.
    let big_line = format!("GET /{} HTTP/1.1\r\nHost: x\r\n\r\n", "a".repeat(9000));
    let line_err = read_http_request_buf(&mut TinyChunkBufRead::new(big_line.into_bytes()))
        .expect_err("overlong request line rejected");
    assert_eq!(line_err.code, "invalid_argument");
    let big_header = format!("GET / HTTP/1.1\r\nX-Pad: {}\r\n\r\n", "p".repeat(66_000));
    let head_err = read_http_request_buf(&mut TinyChunkBufRead::new(big_header.into_bytes()))
        .expect_err("oversize header block rejected");
    assert_eq!(head_err.code, "payload_too_large");
    assert_eq!(head_err.http_status, 413);

    // MCP buffered reader shares exact non-overreading framing.
    let m1 = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}";
    let m2 = "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}";
    let mraw = format!(
        "POST /mcp HTTP/1.1\r\nContent-Length: {}\r\n\r\n{}POST /mcp HTTP/1.1\r\nContent-Length: {}\r\n\r\n{}",
        m1.len(),
        m1,
        m2.len(),
        m2
    );
    let mut mreader = TinyChunkBufRead::new(mraw.into_bytes());
    let mp1 = read_mcp_http_request_buffered(&mut mreader).expect("mcp1");
    let mp2 = read_mcp_http_request_buffered(&mut mreader).expect("mcp2");
    assert_eq!(mp1.body, m1.as_bytes());
    assert_eq!(mp2.body, m2.as_bytes());

    // Version-aware keep-alive rules.
    let keep_alive_hdr = vec![("connection".to_string(), "foo, Keep-Alive".to_string())];
    assert!(connection_should_keep_alive("HTTP/1.0", &keep_alive_hdr));
    assert!(!connection_should_keep_alive("HTTP/1.0", &[]));
    assert!(connection_should_keep_alive("HTTP/1.1", &[]));
    let close_tokens = vec![("Connection".to_string(), "keep-alive, Close".to_string())];
    assert!(connection_header_has_token(&close_tokens, "close"));
    assert!(!connection_should_keep_alive("HTTP/1.1", &close_tokens));

    // Default HttpResponse stays close; helper updates case-insensitively once.
    let default_bytes = HttpResponse::json(200, &JsonValue::Bool(true)).to_http_bytes();
    assert!(String::from_utf8_lossy(&default_bytes).contains("Connection: close\r\n"));
    fn conn_value(resp: &HttpResponse) -> Option<&str> {
        resp.extra_headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("connection"))
            .map(|(_, v)| v.as_str())
    }
    let mut resp = HttpResponse::png(vec![137, 80, 78, 71]);
    assert_eq!(conn_value(&resp), None);
    resp.set_connection_keep_alive(true);
    resp.extra_headers
        .push(("connection".to_string(), "upgrade".to_string()));
    resp.set_connection_keep_alive(false);
    let conn_count = resp
        .extra_headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("connection"))
        .count();
    assert_eq!(conn_count, 1);
    assert_eq!(conn_value(&resp), Some("close"));
    resp.set_connection_keep_alive(true);
    assert_eq!(conn_value(&resp), Some("keep-alive"));
}

#[test]
fn browserd_pipelined_three_requests_in_one_write() {
    let (_guard, port) = spawn_browserd();
    let stream = connect(port);
    let mut write_stream = stream.try_clone().expect("clone stream");
    let mut reader = BufReader::new(stream);

    let b1 = r#"{"session_id":"pipe_alpha"}"#;
    let b2 = r#"{"session_id":"pipe_beta"}"#;
    let pipeline = format!(
        "{}{}{}",
        post_raw("/api/v1/sessions", b1, "keep-alive"),
        post_raw("/api/v1/sessions", b2, "keep-alive"),
        get_raw("/api/v1/sessions/pipe_alpha", "close")
    );
    write_stream
        .write_all(pipeline.as_bytes())
        .expect("single write pipeline");
    write_stream.flush().expect("flush");

    let resp1 = read_response(&mut reader);
    assert_eq!(resp1.status, 200, "resp1: {}", resp1.text());
    assert_eq!(resp1.header("connection"), Some("keep-alive"));
    assert!(
        resp1.text().contains("pipe_alpha"),
        "body1: {}",
        resp1.text()
    );

    let resp2 = read_response(&mut reader);
    assert_eq!(resp2.status, 200, "resp2: {}", resp2.text());
    assert_eq!(resp2.header("connection"), Some("keep-alive"));
    assert!(
        resp2.text().contains("pipe_beta"),
        "body2: {}",
        resp2.text()
    );
    assert_ne!(resp1.body, resp2.body, "distinct session bodies");

    let resp3 = read_response(&mut reader);
    assert_eq!(resp3.status, 200, "resp3: {}", resp3.text());
    assert_eq!(resp3.header("connection"), Some("close"));
    assert!(
        resp3.text().contains("pipe_alpha"),
        "body3: {}",
        resp3.text()
    );

    // Server must close after the third (Connection: close) response.
    let mut extra = Vec::new();
    let n = reader
        .read_to_end(&mut extra)
        .expect("EOF after close response");
    assert_eq!(n, 0, "unexpected trailing bytes after close: {extra:?}");
}

#[test]
fn browserd_fifty_sequential_keepalive_requests_and_close_comparison() {
    let (_guard, port) = spawn_browserd();
    let stream = connect(port);
    let mut write_stream = stream.try_clone().expect("clone stream");
    let mut reader = BufReader::new(stream);

    write_stream
        .write_all(
            post_raw(
                "/api/v1/sessions",
                r#"{"session_id":"reuse50"}"#,
                "keep-alive",
            )
            .as_bytes(),
        )
        .unwrap();
    let setup = read_response(&mut reader);
    assert_eq!(setup.status, 200);

    let start = Instant::now();
    for i in 0..50 {
        // Mix info, navigate, snapshot, 2 PNG screenshots, 404 route, 400 body.
        let (req, expected, is_png) = if i % 25 == 3 {
            (
                get_raw("/api/v1/screenshot?format=png", "keep-alive"),
                200,
                true,
            )
        } else {
            match i % 6 {
                0 | 3 => (
                    get_raw("/api/v1/sessions/reuse50", "keep-alive"),
                    200,
                    false,
                ),
                1 => (
                    post_raw(
                        "/api/v1/sessions/reuse50/navigate",
                        r#"{"url":"about:home"}"#,
                        "keep-alive",
                    ),
                    200,
                    false,
                ),
                2 => (
                    get_raw(
                        "/api/v1/sessions/reuse50/snapshot?scope=full&max_chars=300",
                        "keep-alive",
                    ),
                    200,
                    false,
                ),
                4 => (
                    get_raw("/api/v1/no_such_p16_route", "keep-alive"),
                    404,
                    false,
                ),
                _ => (
                    post_raw(
                        "/api/v1/sessions/reuse50/navigate",
                        "{not json",
                        "keep-alive",
                    ),
                    400,
                    false,
                ),
            }
        };
        write_stream
            .write_all(req.as_bytes())
            .expect("write keep-alive");
        write_stream.flush().unwrap();
        let resp = read_response(&mut reader);
        assert_eq!(
            resp.status,
            expected,
            "iteration {i} unexpected response body: {}",
            String::from_utf8_lossy(&resp.body)
        );
        assert_eq!(
            resp.header("connection"),
            Some("keep-alive"),
            "iteration {i} must keep connection open"
        );
        if is_png {
            assert_eq!(&resp.body[..8], b"\x89PNG\r\n\x1a\n");
        } else {
            let parsed = parse_json(resp.text()).expect("JSON body");
            assert!(parsed.get("ok").is_some(), "body: {}", resp.text());
        }
    }
    let keepalive_50_ms = start.elapsed().as_secs_f64() * 1000.0;

    // Socket is STILL open and usable after 50 requests + 4xx errors: close cleanly.
    write_stream
        .write_all(get_raw("/healthz", "close").as_bytes())
        .unwrap();
    let last = read_response(&mut reader);
    assert_eq!(last.status, 200);
    assert_eq!(last.header("connection"), Some("close"));
    let mut leftover = Vec::new();
    reader.read_to_end(&mut leftover).expect("EOF after close");
    assert!(leftover.is_empty());

    // Baseline: 50 requests each on a fresh Connection: close TCP socket.
    let close_start = Instant::now();
    let mut completed_close = 0usize;
    for _ in 0..50 {
        let s = connect(port);
        let mut r = BufReader::new(s);
        r.get_mut()
            .write_all(get_raw("/api/v1/sessions/reuse50", "close").as_bytes())
            .unwrap();
        r.get_mut().flush().unwrap();
        let resp = read_response(&mut r);
        if resp.status == 200 {
            completed_close += 1;
        }
        let mut tail = Vec::new();
        let _ = r.read_to_end(&mut tail);
    }
    let close_50_ms = close_start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(completed_close, 50);
    eprintln!(
        "P16_TIMING mixed-50 (incl 2 debug PNG encodes) keep-alive = {keepalive_50_ms:.2} ms; 50 close session_info = {close_50_ms:.2} ms"
    );

    // Apples-to-apples lightweight comparison on identical route.
    let t_ka = Instant::now();
    let s_k = connect(port);
    let mut w_k = s_k.try_clone().unwrap();
    let mut r_k = BufReader::new(s_k);
    for _ in 0..50 {
        w_k.write_all(get_raw("/api/v1/sessions/reuse50", "keep-alive").as_bytes())
            .unwrap();
        w_k.flush().unwrap();
        let resp = read_response(&mut r_k);
        assert_eq!(resp.status, 200);
    }
    let same_50_keepalive_ms = t_ka.elapsed().as_secs_f64() * 1000.0;

    let t_c = Instant::now();
    for _ in 0..50 {
        let mut s = connect(port);
        s.write_all(get_raw("/api/v1/sessions/reuse50", "close").as_bytes())
            .unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        assert!(String::from_utf8_lossy(&raw).starts_with("HTTP/1.1 200 "));
    }
    let same_50_close_ms = t_c.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "P16_TIMING identical session_info x50: keep-alive single socket = {same_50_keepalive_ms:.2} ms, Connection: close new socket each = {same_50_close_ms:.2} ms"
    );
}

#[test]
fn browserd_honors_connection_close_variants_and_http10() {
    let (_guard, port) = spawn_browserd();
    for conn_header in ["close", "Close", "close, upgrade", "keep-alive, CLOSE"] {
        let s = connect(port);
        let mut stream = s;
        stream
            .write_all(get_raw("/healthz", conn_header).as_bytes())
            .unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).expect("read to EOF");
        let text = String::from_utf8_lossy(&raw).to_string();
        assert!(
            text.contains("\r\nConnection: close\r\n"),
            "Connection {conn_header:?} must produce close header: {text}"
        );
    }

    // HTTP/1.0 defaults to close; HTTP/1.0 + Connection: keep-alive opts in.
    let s = connect(port);
    let mut w = s.try_clone().unwrap();
    let mut r = BufReader::new(s);
    w.write_all(b"GET /healthz HTTP/1.0\r\n\r\n").unwrap();
    let h10 = read_response(&mut r);
    assert_eq!(h10.status, 200);
    assert_eq!(h10.header("connection"), Some("close"));

    let s2 = connect(port);
    let mut w2 = s2.try_clone().unwrap();
    let mut r2 = BufReader::new(s2);
    w2.write_all(b"GET /healthz HTTP/1.0\r\nConnection: keep-alive\r\n\r\n")
        .unwrap();
    let h10ka = read_response(&mut r2);
    assert_eq!(h10ka.status, 200);
    assert_eq!(h10ka.header("connection"), Some("keep-alive"));
    w2.write_all(b"GET /healthz HTTP/1.0\r\n\r\n").unwrap();
    let h10end = read_response(&mut r2);
    assert_eq!(h10end.header("connection"), Some("close"));
}

#[test]
fn browserd_smuggling_guard_on_persistent_connection_closes_after_400() {
    let (_guard, port) = spawn_browserd();
    let s = connect(port);
    let mut w = s.try_clone().unwrap();
    let mut r = BufReader::new(s);

    let first = get_raw("/healthz", "keep-alive");
    let bad_second = "POST /api/v1/sessions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n0\r\n\r\n";
    let smuggled_third = "GET /api/v1/sessions HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    w.write_all(format!("{first}{bad_second}{smuggled_third}").as_bytes())
        .unwrap();
    w.flush().unwrap();

    let r1 = read_response(&mut r);
    assert_eq!(r1.status, 200);
    assert_eq!(r1.header("connection"), Some("keep-alive"));

    let r2 = read_response(&mut r);
    assert_eq!(r2.status, 400, "smuggling must yield 400: {}", r2.text());
    assert_eq!(r2.header("connection"), Some("close"));
    assert!(r2.text().contains("invalid_argument"));

    // Socket closes immediately; smuggled third request is never dispatched.
    let mut tail = Vec::new();
    r.read_to_end(&mut tail).expect("socket closed after 400");
    assert!(
        tail.is_empty(),
        "smuggled request produced extra response: {}",
        String::from_utf8_lossy(&tail)
    );
}

fn write_mcp_post(stream: &mut TcpStream, body: &str, extra_headers: &str) {
    let req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra_headers}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes()).expect("write mcp post");
    stream.flush().expect("flush mcp post");
}

#[test]
fn mcp_http_keepalive_opt_in_session_context_and_pipelining() {
    let (_guard, port) = spawn_mcp_http();
    let s = connect(port);
    let mut writer = s.try_clone().unwrap();
    let mut reader = BufReader::new(s);

    let init_body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#;
    write_mcp_post(
        &mut writer,
        init_body,
        "Connection: keep-alive\r\nOrigin: http://127.0.0.1",
    );
    let init_resp = read_response(&mut reader);
    assert_eq!(init_resp.status, 200, "init body: {}", init_resp.text());
    assert_eq!(init_resp.header("connection"), Some("keep-alive"));
    let sid = init_resp
        .header("mcp-session-id")
        .expect("Mcp-Session-Id on initialize")
        .to_string();

    // Notification 202 without mcp-session-id header uses forwarded connection ctx.
    let notif = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    write_mcp_post(&mut writer, notif, "Connection: keep-alive");
    let notif_resp = read_response(&mut reader);
    assert_eq!(notif_resp.status, 202, "notif body: {}", notif_resp.text());
    assert_eq!(notif_resp.header("connection"), Some("keep-alive"));
    assert!(notif_resp.body.is_empty());

    // Explicit mcp-session-id header works on keep-alive.
    let list_body = r#"{"jsonrpc":"2.0","id":3,"method":"tools/list","params":{}}"#;
    write_mcp_post(
        &mut writer,
        list_body,
        &format!("Connection: keep-alive\r\nMcp-Session-Id: {sid}\r\nMcp-Method: tools/list"),
    );
    let list_resp = read_response(&mut reader);
    assert_eq!(list_resp.status, 200, "list body: {}", list_resp.text());
    assert_eq!(list_resp.header("connection"), Some("keep-alive"));
    assert_eq!(list_resp.header("mcp-session-id"), Some(sid.as_str()));
    let list_json = parse_json(list_resp.text()).unwrap();
    assert_eq!(list_json.get("id").and_then(JsonValue::as_i64), Some(3));

    // No mcp-session-id request header: connection ctx carries session forward
    // and server emits the same Mcp-Session-Id in the response.
    let call_body = r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"browser_session_list","arguments":{}}}"#;
    write_mcp_post(
        &mut writer,
        call_body,
        "Connection: keep-alive\r\nMcp-Method: tools/call",
    );
    let call_resp = read_response(&mut reader);
    assert_eq!(call_resp.status, 200, "call body: {}", call_resp.text());
    assert_eq!(call_resp.header("connection"), Some("keep-alive"));
    assert_eq!(call_resp.header("mcp-session-id"), Some(sid.as_str()));
    let call_json = parse_json(call_resp.text()).unwrap();
    assert_eq!(call_json.get("id").and_then(JsonValue::as_i64), Some(4));

    // Two JSON-RPC requests pipelined in a single TCP write on keep-alive.
    let p1 = r#"{"jsonrpc":"2.0","id":101,"method":"ping"}"#;
    let p2 = r#"{"jsonrpc":"2.0","id":102,"method":"tools/list","params":{}}"#;
    let qa = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nConnection: keep-alive\r\nContent-Length: {}\r\n\r\n{p1}",
        p1.len()
    );
    let qb = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nConnection: keep-alive\r\nContent-Length: {}\r\n\r\n{p2}",
        p2.len()
    );
    let pipelined = format!("{qa}{qb}");
    writer.write_all(pipelined.as_bytes()).unwrap();
    writer.flush().unwrap();
    let pr1 = read_response(&mut reader);
    let pr2 = read_response(&mut reader);
    assert_eq!(pr1.status, 200, "p1: {}", pr1.text());
    assert_eq!(pr2.status, 200, "p2: {}", pr2.text());
    assert_eq!(pr1.header("connection"), Some("keep-alive"));
    assert_eq!(pr2.header("connection"), Some("keep-alive"));
    assert_eq!(
        parse_json(pr1.text())
            .unwrap()
            .get("id")
            .and_then(JsonValue::as_i64),
        Some(101)
    );
    assert_eq!(
        parse_json(pr2.text())
            .unwrap()
            .get("id")
            .and_then(JsonValue::as_i64),
        Some(102)
    );

    // Connection: close still closes immediately on a keep-alive session.
    write_mcp_post(
        &mut writer,
        r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#,
        "Connection: close",
    );
    let close_resp = read_response(&mut reader);
    assert_eq!(close_resp.status, 200);
    assert_eq!(close_resp.header("connection"), Some("close"));
    let mut tail = Vec::new();
    reader.read_to_end(&mut tail).expect("EOF after close");
    assert!(tail.is_empty());
}

#[test]
fn mcp_http_default_close_without_connection_header_and_error_close() {
    let (_guard, port) = spawn_mcp_http();

    // Same wire shape as P15 raw_http_exchange: no Connection header, read to EOF.
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#;
    let mut s1 = connect(port);
    s1.write_all(
        format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{init}",
            init.len()
        )
        .as_bytes(),
    )
    .unwrap();
    let mut raw1 = String::new();
    s1.read_to_string(&mut raw1).expect("read_to_string EOF");
    assert!(raw1.starts_with("HTTP/1.1 200 "), "{raw1}");
    assert!(raw1.contains("Connection: close\r\n"), "{raw1}");

    let mut s2 = connect(port);
    let notif = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    s2.write_all(
        format!(
            "POST /mcp HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{notif}",
            notif.len()
        )
        .as_bytes(),
    )
    .unwrap();
    let mut raw2 = String::new();
    s2.read_to_string(&mut raw2).expect("notification EOF");
    assert!(raw2.starts_with("HTTP/1.1 202 "), "{raw2}");
    assert!(raw2.contains("Connection: close\r\n"), "{raw2}");

    // Keep-alive request followed by malformed framing: first 200 kept, second 400 close.
    let s3 = connect(port);
    let mut w3 = s3.try_clone().unwrap();
    let mut r3 = BufReader::new(s3);
    let ping = r#"{"jsonrpc":"2.0","id":77,"method":"ping"}"#;
    let good = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nConnection: keep-alive\r\nContent-Length: {}\r\n\r\n{ping}",
        ping.len()
    );
    let bad = "POST /mcp HTTP/1.1\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n0\r\n\r\n";
    w3.write_all(format!("{good}{bad}").as_bytes()).unwrap();
    let ok = read_response(&mut r3);
    assert_eq!(ok.status, 200);
    assert_eq!(ok.header("connection"), Some("keep-alive"));
    let err = read_response(&mut r3);
    assert_eq!(err.status, 400);
    assert_eq!(err.header("connection"), Some("close"));
}
