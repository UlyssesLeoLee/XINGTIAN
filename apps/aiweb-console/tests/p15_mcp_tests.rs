//! P15 MCP integration tests: real stdio subprocess and real TCP HTTP framing.

use aiweb_console::headless_http::HttpRequest;
use aiweb_console::headless_json::{field, parse_json, JsonValue};
use aiweb_console::mcp_protocol::{
    handle_mcp_http_other_method, handle_mcp_http_post, read_mcp_http_request, McpSessionContext,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

fn send_line(stdin: &mut impl Write, value: &str) {
    stdin.write_all(value.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();
}

fn recv_json_line(rx: &mpsc::Receiver<String>) -> JsonValue {
    let line = rx
        .recv_timeout(Duration::from_secs(8))
        .expect("timed out waiting for stdio JSON-RPC line");
    parse_json(line.trim_end()).expect("stdout line must be valid JSON")
}

#[test]
fn real_stdio_subprocess_protocol_and_honesty_smoke() {
    let bin = env!("CARGO_BIN_EXE_aiweb-mcp");
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn aiweb-mcp binary");

    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let lines_for_thread = Arc::clone(&lines);
    let (tx, rx) = mpsc::channel::<String>();
    let reader_thread = thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            match line {
                Ok(l) => {
                    lines_for_thread.lock().unwrap().push(l.clone());
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let mut stdin = child.stdin.take().unwrap();
    send_line(
        &mut stdin,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"p15-test","version":"1"}}}"#,
    );
    let init = recv_json_line(&rx);
    assert_eq!(init.get("id").and_then(JsonValue::as_i64), Some(1));
    assert_eq!(
        init.get("result")
            .and_then(|r| r.get("protocolVersion"))
            .and_then(JsonValue::as_str),
        Some("2025-11-25")
    );
    assert!(init
        .get("result")
        .and_then(|r| r.get("capabilities"))
        .is_some());

    send_line(
        &mut stdin,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
    );
    assert!(
        matches!(
            rx.recv_timeout(Duration::from_millis(500)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ),
        "notifications/initialized must NOT produce any stdout response"
    );

    send_line(
        &mut stdin,
        r#"{"jsonrpc":"2.0","id":2,"method":"server/discover"}"#,
    );
    let discover = recv_json_line(&rx);
    assert_eq!(discover.get("id").and_then(JsonValue::as_i64), Some(2));
    assert_eq!(
        discover
            .get("result")
            .and_then(|r| r.get("protocolVersion"))
            .and_then(JsonValue::as_str),
        Some("2026-07-28")
    );
    assert!(discover
        .get("result")
        .and_then(|r| r.get("supportedVersions"))
        .is_some());

    send_line(
        &mut stdin,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
    );
    let tools = recv_json_line(&rx);
    assert_eq!(
        tools
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(JsonValue::as_array)
            .map(<[JsonValue]>::len),
        Some(31)
    );

    send_line(
        &mut stdin,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"browser_capabilities","arguments":{}}}"#,
    );
    let caps = recv_json_line(&rx);
    let cap_result = caps.get("result").unwrap();
    assert_eq!(
        cap_result.get("isError").and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        cap_result
            .get("structuredContent")
            .and_then(|s| s.get("javascript_supported"))
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    send_line(
        &mut stdin,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"browser_evaluate","arguments":{"script":"1+1"}}}"#,
    );
    let eval_res = recv_json_line(&rx);
    let eval_tool = eval_res
        .get("result")
        .expect("unsupported tool must be CallToolResult, not RPC error");
    assert_eq!(
        eval_tool.get("isError").and_then(JsonValue::as_bool),
        Some(true)
    );
    let eval_text = eval_tool.get("content").unwrap().as_array().unwrap()[0]
        .get("text")
        .unwrap()
        .as_str()
        .unwrap();
    assert!(eval_text.contains("JavaScript") && eval_text.contains("browser_extract"));

    send_line(
        &mut stdin,
        r#"{"jsonrpc":"2.0","id":60,"method":"tools/call","params":{"name":"browser_navigate","arguments":{"url":"about:styles"}}}"#,
    );
    let nav_styles = recv_json_line(&rx);
    assert_eq!(
        nav_styles
            .get("result")
            .and_then(|r| r.get("isError"))
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    send_line(
        &mut stdin,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"browser_fill","arguments":{"selector":"input","value":"x"}}}"#,
    );
    let fill_res = recv_json_line(&rx);
    let fill_tool = fill_res.get("result").unwrap();
    assert_eq!(
        fill_tool.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "browser_fill on text input must succeed: {fill_tool}"
    );
    assert_eq!(
        fill_tool
            .get("structuredContent")
            .and_then(|s| s.get("value"))
            .and_then(JsonValue::as_str),
        Some("x")
    );

    send_line(&mut stdin, "{not json");
    let parse_err = recv_json_line(&rx);
    assert_eq!(parse_err.get("id").unwrap(), &JsonValue::Null);
    assert_eq!(
        parse_err
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_i64),
        Some(-32700)
    );

    send_line(&mut stdin, r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#);
    let ping_after = recv_json_line(&rx);
    assert_eq!(ping_after.get("id").and_then(JsonValue::as_i64), Some(7));

    drop(stdin);
    let mut exited = false;
    for _ in 0..50 {
        if child.try_wait().unwrap().is_some() {
            exited = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if !exited {
        let _ = child.kill();
        panic!("aiweb-mcp did not exit cleanly within 5s after stdin EOF");
    }
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(0));

    reader_thread.join().unwrap();
    let mut stderr_text = String::new();
    stderr.read_to_string(&mut stderr_text).unwrap();

    let captured = lines.lock().unwrap();
    assert_eq!(
        captured.len(),
        9,
        "expected exactly 9 JSON-RPC responses, got: {captured:?}"
    );
    for line in captured.iter() {
        let v = parse_json(line).expect("every non-empty stdout line must be pure JSON");
        assert_eq!(v.get("jsonrpc").and_then(JsonValue::as_str), Some("2.0"));
    }
}

#[test]
fn binary_cli_help_and_non_loopback_host_refusal() {
    let bin = env!("CARGO_BIN_EXE_aiweb-mcp");
    let help = Command::new(bin).arg("--help").output().unwrap();
    assert_eq!(help.status.code(), Some(0));
    let out = String::from_utf8_lossy(&help.stdout);
    assert!(out.contains("mcpServers") && out.contains("stdio"));

    let refused = Command::new(bin)
        .args(["--http", "--host", "0.0.0.0"])
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));
}

#[test]
fn real_tcp_http_reader_and_streamable_http_dispatch() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();

    let server_thread = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let parsed = read_mcp_http_request(&mut stream);
        tx.send(parsed).unwrap();
    });

    let body = r#"{"jsonrpc":"2.0","id":42,"method":"tools/call","params":{"name":"demo","arguments":{"a":1}}}"#;
    let head = format!(
        "POST /mcp?foo=bar%20baz&x=1+2 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json; charset=utf-8\r\nOrigin: http://127.0.0.1:7777\r\nMcp-Method: tools/call\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let mut client = TcpStream::connect(addr).unwrap();
    client.write_all(&head.as_bytes()[..30]).unwrap();
    client.flush().unwrap();
    thread::sleep(Duration::from_millis(20));
    let mut rest = head.as_bytes()[30..].to_vec();
    rest.extend_from_slice(body.as_bytes());
    client.write_all(&rest).unwrap();
    client.flush().unwrap();

    let parsed = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    server_thread.join().unwrap();
    assert_eq!(parsed.method, "POST");
    assert_eq!(parsed.path, "/mcp");
    assert!(parsed
        .query
        .iter()
        .any(|(k, v)| k == "foo" && v == "bar baz"));
    assert!(parsed.query.iter().any(|(k, v)| k == "x" && v == "1 2"));
    assert_eq!(parsed.body.len(), body.len());

    let exec = |name: &str, _args: &JsonValue| {
        JsonValue::obj(vec![
            field(
                "content",
                JsonValue::arr(vec![JsonValue::obj(vec![
                    field("type", JsonValue::str("text")),
                    field("text", JsonValue::str(format!("called {name}"))),
                ])]),
            ),
            field(
                "structuredContent",
                JsonValue::obj(vec![field("echoed_tool", JsonValue::str(name))]),
            ),
            field("isError", JsonValue::Bool(false)),
        ])
    };
    let mut ctx = McpSessionContext::default();
    let ok_resp = handle_mcp_http_post(&exec, &parsed, &mut ctx);
    assert_eq!(ok_resp.status, 200);
    let rpc = parse_json(&String::from_utf8_lossy(&ok_resp.body)).unwrap();
    assert_eq!(rpc.get("id").and_then(JsonValue::as_i64), Some(42));

    let mut evil = parsed.clone();
    evil.headers.retain(|(k, _)| k != "origin");
    evil.headers
        .push(("origin".into(), "http://evil.invalid".into()));
    assert_eq!(handle_mcp_http_post(&exec, &evil, &mut ctx).status, 403);

    let mut get_req: HttpRequest = parsed.clone();
    get_req.method = "GET".into();
    get_req.body.clear();
    let get_resp = handle_mcp_http_other_method(&get_req);
    assert_eq!(get_resp.status, 405);

    // Oversized Content-Length must be rejected from headers without reading body.
    let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let big_server = thread::spawn(move || {
        let (mut stream, _) = listener2.accept().unwrap();
        read_mcp_http_request(&mut stream)
    });
    let mut c2 = TcpStream::connect(addr2).unwrap();
    c2.write_all(b"POST /mcp HTTP/1.1\r\nContent-Length: 9000000\r\n\r\n")
        .unwrap();
    let big_result = big_server.join().unwrap();
    assert!(big_result.is_err(), "oversized body must return io::Error");
}

fn raw_http_exchange(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    stream.flush().unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn real_http_binary_subprocess_serves_streamable_http() {
    let bin = env!("CARGO_BIN_EXE_aiweb-mcp");
    let mut child = Command::new(bin)
        .args(["--http", "--http-port", "0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn aiweb-mcp --http");

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let stderr = child.stderr.take().unwrap();
        let mut reader = BufReader::new(stderr);
        let mut port = None;
        for _ in 0..5 {
            let mut line = String::new();
            let n = reader.read_line(&mut line).unwrap();
            assert!(n > 0, "server exited before printing listening address");
            if let Some(idx) = line.find("http://127.0.0.1:") {
                let rest = &line[idx + "http://127.0.0.1:".len()..];
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                port = Some(digits.parse::<u16>().unwrap());
                break;
            }
        }
        let port = port.expect("listening port line");
        // Keep draining stderr in background so buffer never fills.
        thread::spawn(move || {
            let mut sink = String::new();
            let _ = reader.read_to_string(&mut sink);
        });

        let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#;
        let init_raw = raw_http_exchange(
            port,
            &format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        assert!(init_raw.starts_with("HTTP/1.1 200 "), "{init_raw}");
        assert!(init_raw.contains("Mcp-Session-Id:"), "{init_raw}");

        let notif = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let notif_raw = raw_http_exchange(
            port,
            &format!(
                "POST /mcp HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{notif}",
                notif.len()
            ),
        );
        assert!(notif_raw.starts_with("HTTP/1.1 202 "), "{notif_raw}");

        let evil_raw = raw_http_exchange(
            port,
            &format!(
                "POST /mcp HTTP/1.1\r\nContent-Type: application/json\r\nOrigin: http://evil.example\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        );
        assert!(evil_raw.starts_with("HTTP/1.1 403 "), "{evil_raw}");

        let get_raw = raw_http_exchange(port, "GET /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
        assert!(get_raw.starts_with("HTTP/1.1 405 "), "{get_raw}");
    }));

    let _ = child.kill();
    let _ = child.wait();
    if let Err(err) = result {
        std::panic::resume_unwind(err);
    }
}
