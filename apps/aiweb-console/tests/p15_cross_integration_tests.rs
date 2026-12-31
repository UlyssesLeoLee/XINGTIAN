//! Main-session cross-layer integration tests for P15 (D1 pool/REST + D2 MCP +
//! D3 WebDriver merged together). Exercises the real `aiweb-browserd` and
//! `aiweb-mcp` binaries over loopback TCP and stdio against a local test site.

use aiweb_console::headless_json::{parse_json, JsonValue};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const W3C_KEY: &str = "element-6066-11e4-a52e-4f735466cecf";

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}
fn s(v: &str) -> JsonValue {
    JsonValue::str(v)
}
fn call(method: &str, id: i64, params: JsonValue) -> JsonValue {
    obj(vec![
        ("jsonrpc", s("2.0")),
        ("id", JsonValue::num_i64(id)),
        ("method", s(method)),
        ("params", params),
    ])
}
fn tool_call(id: i64, name: &str, args: JsonValue) -> JsonValue {
    call(
        "tools/call",
        id,
        obj(vec![("name", s(name)), ("arguments", args)]),
    )
}

struct KillOnDrop(Child);
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Tiny deterministic loopback-only HTML site (pure std TcpListener).
fn spawn_test_site() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for _ in 0..96 {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let first = req.lines().next().unwrap_or("").to_string();
            let path = first.split_whitespace().nth(1).unwrap_or("/");
            let body = if path.starts_with("/next") {
                "<html><head><title>Next Page</title></head><body><h1>Next Heading</h1><a href=\"/index.html\">Back home</a></body></html>".to_string()
            } else {
                "<html><head><title>Loopback Demo</title></head><body><h1 class=\"hero\">Welcome Title</h1><ul><li><a id=\"go\" class=\"nav link\" href=\"/next.html\">Go Next</a></li></ul><p>独特词alpha测试内容</p></body></html>".to_string()
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    format!("http://127.0.0.1:{}", addr.port())
}

fn raw_http(
    port: u16,
    method: &str,
    path: &str,
    body: Option<&JsonValue>,
    origin: Option<&str>,
) -> (u16, JsonValue, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback");
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let body_bytes = body
        .map(|b| b.to_json_string().into_bytes())
        .unwrap_or_default();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body_bytes.len()
    );
    if let Some(o) = origin {
        req.push_str(&format!("Origin: {o}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    if !body_bytes.is_empty() {
        stream.write_all(&body_bytes).unwrap();
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("http header terminator")
        + 4;
    let head = String::from_utf8_lossy(&raw[..header_end]).to_string();
    let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body_slice = raw[header_end..].to_vec();
    let parsed = parse_json(&String::from_utf8_lossy(&body_slice)).unwrap_or(JsonValue::Null);
    (status, parsed, body_slice)
}

fn free_loopback_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn wait_tcp_ready(port: u16, timeout: Duration) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("port {port} did not become ready in time");
}

#[test]
fn cross_browserd_rest_and_webdriver_end_to_end_over_real_tcp() {
    let site_base = spawn_test_site();
    let port = free_loopback_port();
    let bin = env!("CARGO_BIN_EXE_aiweb-browserd");
    let child = Command::new(bin)
        .arg("--port")
        .arg(port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn aiweb-browserd");
    let _guard = KillOnDrop(child);
    wait_tcp_ready(port, Duration::from_secs(10));

    let (rc, health, _) = raw_http(port, "GET", "/healthz", None, None);
    assert_eq!(rc, 200, "healthz failed: {health}");

    let create_body = obj(vec![("initial_url", s(&format!("{site_base}/index.html")))]);
    let (rc, sess, _) = raw_http(port, "POST", "/api/v1/sessions", Some(&create_body), None);
    assert_eq!(rc, 200, "REST session_create failed: {sess}");
    let sid = sess
        .get("session_id")
        .or_else(|| sess.get("id"))
        .or_else(|| sess.get("session").and_then(|v| v.get("session_id")))
        .and_then(JsonValue::as_str)
        .unwrap_or_else(|| panic!("no session_id in {sess}"))
        .to_string();

    let batch = obj(vec![
        ("session_id", s(&sid)),
        (
            "steps",
            JsonValue::arr(vec![
                obj(vec![
                    ("op", s("navigate")),
                    (
                        "args",
                        obj(vec![("url", s(&format!("{site_base}/index.html")))]),
                    ),
                ]),
                obj(vec![
                    ("op", s("find")),
                    ("args", obj(vec![("query", s("alpha"))])),
                ]),
            ]),
        ),
    ]);
    let (rc, bres, _) = raw_http(port, "POST", "/api/v1/batch", Some(&batch), None);
    assert_eq!(rc, 200, "REST batch failed: {bres}");

    let (rc, st, _) = raw_http(port, "GET", "/status", None, None);
    assert_eq!(rc, 200);
    assert_eq!(
        st.get("value")
            .and_then(|v| v.get("ready"))
            .and_then(JsonValue::as_bool),
        Some(true)
    );

    let wcap = obj(vec![(
        "capabilities",
        obj(vec![(
            "alwaysMatch",
            obj(vec![(
                "aiweb:initialUrl",
                s(&format!("{site_base}/index.html")),
            )]),
        )]),
    )]);
    let (rc, wsess, _) = raw_http(port, "POST", "/session", Some(&wcap), None);
    assert_eq!(rc, 200, "WebDriver session failed: {wsess}");
    let wval = wsess.get("value").unwrap();
    let wsid = wval
        .get("sessionId")
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string();
    assert_eq!(
        wval.get("capabilities")
            .and_then(|c| c.get("javascriptEnabled"))
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    let (rc, url_v, _) = raw_http(port, "GET", &format!("/session/{wsid}/url"), None, None);
    assert_eq!(rc, 200);
    assert_eq!(
        url_v.get("value").and_then(JsonValue::as_str),
        Some(format!("{site_base}/index.html").as_str())
    );

    let find_el = obj(vec![("using", s("css selector")), ("value", s("a.nav"))]);
    let (rc, el, _) = raw_http(
        port,
        "POST",
        &format!("/session/{wsid}/element"),
        Some(&find_el),
        None,
    );
    assert_eq!(rc, 200, "find element failed: {el}");
    let el_key = el
        .get("value")
        .and_then(|v| v.get(W3C_KEY))
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string();

    let (rc, txt, _) = raw_http(
        port,
        "GET",
        &format!("/session/{wsid}/element/{el_key}/text"),
        None,
        None,
    );
    assert_eq!(rc, 200);
    assert!(txt
        .get("value")
        .and_then(JsonValue::as_str)
        .unwrap()
        .contains("Go Next"));

    let ex_body = obj(vec![
        ("script", s("return 1")),
        ("args", JsonValue::arr(vec![])),
    ]);
    let (rc, ex, _) = raw_http(
        port,
        "POST",
        &format!("/session/{wsid}/execute/sync"),
        Some(&ex_body),
        None,
    );
    assert_eq!(rc, 404, "execute/sync should be 404: {ex}");
    assert_eq!(
        ex.get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("unsupported operation")
    );

    let (rc, shot, _) = raw_http(
        port,
        "GET",
        &format!("/session/{wsid}/screenshot"),
        None,
        None,
    );
    assert_eq!(rc, 200);
    assert!(shot.get("value").and_then(JsonValue::as_str).unwrap().len() > 500);

    let (rc, _, _) = raw_http(port, "DELETE", &format!("/session/{wsid}"), None, None);
    assert_eq!(rc, 200);
    let _ = raw_http(
        port,
        "DELETE",
        &format!("/api/v1/sessions/{sid}"),
        None,
        None,
    );
}

fn read_json_line_with_timeout(rx: &mpsc::Receiver<String>, secs: u64) -> JsonValue {
    let line = rx
        .recv_timeout(Duration::from_secs(secs))
        .expect("timed out waiting for MCP stdio line");
    parse_json(line.trim())
        .unwrap_or_else(|e| panic!("non-JSON stdout line from MCP stdio ({e}): {line:?}"))
}

#[test]
fn cross_mcp_stdio_end_to_end_with_real_pool() {
    let site_base = spawn_test_site();
    let bin = env!("CARGO_BIN_EXE_aiweb-mcp");
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn aiweb-mcp stdio");
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<String>();
    let reader_handle = thread::spawn(move || {
        let r = BufReader::new(stdout);
        for line in r.lines() {
            match line {
                Ok(l) => {
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let mut stdin = child.stdin.take().unwrap();
    macro_rules! send {
        ($v:expr) => {{
            let line = format!("{}\n", ($v).to_json_string());
            stdin.write_all(line.as_bytes()).unwrap();
            stdin.flush().unwrap();
        }};
    }

    send!(&call(
        "initialize",
        1,
        obj(vec![
            ("protocolVersion", s("2025-11-25")),
            ("capabilities", JsonValue::Object(vec![])),
            (
                "clientInfo",
                obj(vec![("name", s("cross-test")), ("version", s("1"))])
            ),
        ])
    ));
    let init = read_json_line_with_timeout(&rx, 15);
    assert_eq!(init.get("id").and_then(JsonValue::as_i64), Some(1));
    assert_eq!(
        init.get("result")
            .and_then(|r| r.get("protocolVersion"))
            .and_then(JsonValue::as_str),
        Some("2025-11-25")
    );

    send!(&obj(vec![
        ("jsonrpc", s("2.0")),
        ("method", s("notifications/initialized"))
    ]));
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "notification must not produce stdout response"
    );

    send!(&call("tools/list", 2, obj(vec![])));
    let list = read_json_line_with_timeout(&rx, 15);
    let tools = list
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(tools.len(), 28);
    assert!(tools
        .iter()
        .all(|t| t.get("name").and_then(JsonValue::as_str) != Some("browser_evaluate")));

    let mut call_tool = |id: i64, name: &str, args: JsonValue| -> JsonValue {
        send!(&tool_call(id, name, args));
        let resp = read_json_line_with_timeout(&rx, 30);
        assert_eq!(
            resp.get("id").and_then(JsonValue::as_i64),
            Some(id),
            "unexpected rpc resp: {resp}"
        );
        resp.get("result").unwrap().clone()
    };

    let nav = call_tool(
        3,
        "browser_navigate",
        obj(vec![("url", s(&format!("{site_base}/index.html")))]),
    );
    assert_eq!(
        nav.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "navigate isError: {nav}"
    );

    let snap = call_tool(4, "browser_snapshot", obj(vec![]));
    let refs = snap
        .get("structuredContent")
        .and_then(|s| s.get("refs"))
        .and_then(JsonValue::as_array)
        .expect("snapshot refs")
        .to_vec();
    assert!(!refs.is_empty(), "snapshot should expose @N refs");
    let first_ref = refs[0]
        .get("ref")
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string();

    let click = call_tool(5, "browser_click", obj(vec![("ref", s(&first_ref))]));
    assert_eq!(
        click.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "click failed: {click}"
    );

    let stale = call_tool(6, "browser_click", obj(vec![("ref", s(&first_ref))]));
    assert_eq!(
        stale.get("isError").and_then(JsonValue::as_bool),
        Some(true),
        "stale @ref should set isError:true"
    );

    let shot = call_tool(
        7,
        "browser_screenshot",
        obj(vec![("highlight_refs", JsonValue::Bool(true))]),
    );
    let content = shot.get("content").and_then(JsonValue::as_array).unwrap();
    assert_eq!(
        content[0].get("type").and_then(JsonValue::as_str),
        Some("image")
    );
    assert_eq!(
        content[0].get("mimeType").and_then(JsonValue::as_str),
        Some("image/png")
    );
    assert!(
        content[0]
            .get("data")
            .and_then(JsonValue::as_str)
            .unwrap()
            .len()
            > 500
    );

    let h = call_tool(
        8,
        "browser_handoff",
        obj(vec![("action", s("handoff")), ("reason", s("cross test"))]),
    );
    assert_eq!(
        h.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "handoff failed: {h}"
    );
    let blocked = call_tool(
        9,
        "browser_navigate",
        obj(vec![("url", s(&format!("{site_base}/next.html")))]),
    );
    assert_eq!(
        blocked.get("isError").and_then(JsonValue::as_bool),
        Some(true),
        "AI navigate should be blocked while user owns control"
    );
    let rel = call_tool(10, "browser_handoff", obj(vec![("action", s("release"))]));
    assert_eq!(rel.get("isError").and_then(JsonValue::as_bool), Some(false));
    let ok_nav = call_tool(
        11,
        "browser_navigate",
        obj(vec![("url", s(&format!("{site_base}/next.html")))]),
    );
    assert_eq!(
        ok_nav.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "post-release navigate failed: {ok_nav}"
    );

    send!(&call("server/discover", 12, obj(vec![])));
    let disc = read_json_line_with_timeout(&rx, 10);
    assert!(disc.get("result").is_some());

    drop(stdin);
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().unwrap() {
            break st;
        }
        if start.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            panic!("aiweb-mcp did not exit after stdin EOF");
        }
        thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(status.code(), Some(0), "aiweb-mcp exit code non-zero");
    let _ = reader_handle.join();
}

#[test]
fn cross_mcp_http_origin_defense_and_dual_era_over_real_tcp() {
    let port = free_loopback_port();
    let bin = env!("CARGO_BIN_EXE_aiweb-mcp");
    let child = Command::new(bin)
        .arg("--http-port")
        .arg(port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn aiweb-mcp http");
    let _guard = KillOnDrop(child);
    wait_tcp_ready(port, Duration::from_secs(10));

    let disc = call("server/discover", 1, obj(vec![]));
    let (rc, _, _) = raw_http(
        port,
        "POST",
        "/mcp",
        Some(&disc),
        Some("http://evil.example"),
    );
    assert_eq!(rc, 403);

    let (rc, init, _) = raw_http(
        port,
        "POST",
        "/mcp",
        Some(&call(
            "initialize",
            1,
            obj(vec![("protocolVersion", s("2025-11-25"))]),
        )),
        Some(&format!("http://127.0.0.1:{port}")),
    );
    assert_eq!(rc, 200);
    assert_eq!(
        init.get("result")
            .and_then(|r| r.get("protocolVersion"))
            .and_then(JsonValue::as_str),
        Some("2025-11-25")
    );

    let (rc, caps, _) = raw_http(
        port,
        "POST",
        "/mcp",
        Some(&tool_call(2, "browser_capabilities", obj(vec![]))),
        None,
    );
    assert_eq!(rc, 200);
    assert_eq!(
        caps.get("result")
            .and_then(|r| r.get("structuredContent"))
            .and_then(|s| s.get("javascript_supported"))
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    let (rc_get, _, _) = raw_http(port, "GET", "/mcp", None, None);
    assert_eq!(rc_get, 405);
}
