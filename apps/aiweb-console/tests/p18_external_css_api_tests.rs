//! P18-02 console pool / REST exposure tests for external CSS `warnings`.

use aiweb_console::headless_api::handle_request;
use aiweb_console::headless_http::{HttpRequest, HttpResponse};
use aiweb_console::headless_json::{parse_json, JsonValue};
use aiweb_console::headless_pool::HeadlessPool;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

struct TestServer {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TestServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            while !stop_t.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        thread::spawn(move || serve_one(stream));
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Self {
            port,
            stop,
            handle: Some(handle),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn serve_one(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
    let mut first = String::new();
    if reader.read_line(&mut first).ok().unwrap_or(0) == 0 {
        return;
    }
    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok().unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }
    let (status, reason, content_type, body): (u16, &str, &str, Vec<u8>) = match path.as_str() {
        "/clean" => (
            200,
            "OK",
            "text/html; charset=utf-8",
            br#"<html><head><style>#t { width: 210px; }</style></head><body><div id="t">clean</div></body></html>"#.to_vec(),
        ),
        "/with-bad-css" => (
            200,
            "OK",
            "text/html; charset=utf-8",
            br#"<html><head><link rel="stylesheet" href="/missing.css"><link rel="stylesheet" href="https://127.0.0.1/secure.css"></head><body><div id="t">css</div></body></html>"#.to_vec(),
        ),
        "/ok.css" => (200, "OK", "text/css", b"#t { width: 333px; }".to_vec()),
        _ => (404, "Not Found", "text/plain", Vec::new()),
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
}

fn s(v: impl Into<String>) -> JsonValue {
    JsonValue::str(v)
}

fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn http_req(method: &str, path: &str, body: Option<String>) -> HttpRequest {
    HttpRequest {
        method: method.to_string(),
        path: path.to_string(),
        query: vec![],
        headers: vec![("content-type".into(), "application/json".into())],
        body: body.unwrap_or_default().into_bytes(),
    }
}

fn resp_json(resp: &HttpResponse) -> JsonValue {
    parse_json(std::str::from_utf8(&resp.body).unwrap()).expect("response JSON")
}

#[test]
fn pool_navigate_attaches_optional_warnings_array_with_fields() {
    let server = TestServer::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", s("p18css")),
            ("initial_url", s(server.url("/clean"))),
        ]),
    )
    .expect("create session");

    let res = pool
        .execute(
            "navigate",
            &obj(vec![
                ("session_id", s("p18css")),
                ("url", s(server.url("/with-bad-css"))),
            ]),
        )
        .expect("navigate succeeds despite external CSS failures");
    assert_eq!(res.get("changed").and_then(JsonValue::as_bool), Some(true));
    let warnings = res
        .get("warnings")
        .and_then(JsonValue::as_array)
        .expect("warnings array on partial CSS failure");
    assert_eq!(warnings.len(), 2);
    for w in warnings {
        assert!(w.get("index").and_then(JsonValue::as_u64).is_some());
        assert!(w.get("href").and_then(JsonValue::as_str).is_some());
        assert!(w.get("url").and_then(JsonValue::as_str).is_some());
        assert!(w.get("reason").and_then(JsonValue::as_str).is_some());
    }
    assert!(warnings.iter().any(|w| w
        .get("reason")
        .and_then(JsonValue::as_str)
        .is_some_and(|r| r.contains("http_status_404"))));
    assert!(warnings.iter().any(|w| w
        .get("reason")
        .and_then(JsonValue::as_str)
        .is_some_and(|r| r.contains("https_tls_unsupported_pure_std"))));

    let clean = pool
        .execute(
            "navigate",
            &obj(vec![
                ("session_id", s("p18css")),
                ("url", s(server.url("/clean"))),
            ]),
        )
        .expect("clean navigate");
    assert!(
        clean.get("warnings").is_none(),
        "clean navigate omits warnings key"
    );
}

#[test]
fn rest_navigate_exposes_warnings_and_preserves_success_envelope() {
    let server = TestServer::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", s("p18rest")),
            ("initial_url", s(server.url("/clean"))),
        ]),
    )
    .expect("create session");

    let body = format!(r#"{{"url":"{}"}}"#, server.url("/with-bad-css"));
    let r1 = handle_request(
        &pool,
        &http_req("POST", "/api/v1/sessions/p18rest/navigate", Some(body)),
    );
    assert_eq!(r1.status, 200);
    let j1 = resp_json(&r1);
    assert_eq!(j1.get("ok").and_then(JsonValue::as_bool), Some(true));
    let warnings = j1
        .get("warnings")
        .and_then(JsonValue::as_array)
        .expect("REST warnings array");
    assert_eq!(warnings.len(), 2);

    let clean_body = format!(r#"{{"url":"{}"}}"#, server.url("/clean"));
    let r2 = handle_request(
        &pool,
        &http_req(
            "POST",
            "/api/v1/sessions/p18rest/navigate",
            Some(clean_body),
        ),
    );
    assert_eq!(r2.status, 200);
    assert!(resp_json(&r2).get("warnings").is_none());
}
