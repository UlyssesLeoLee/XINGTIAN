//! P17-01 pool/WebDriver integration tests: session-scoped shared cookie jar and
//! connection pool across tabs, cross-session isolation, and `tab_new` `activate`.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use aiweb_console::headless_http::{HttpRequest, HttpResponse};
use aiweb_console::headless_json::JsonValue;
use aiweb_console::headless_pool::{HeadlessPool, PoolError};
use aiweb_console::webdriver_compat::{handle_webdriver_with, PoolCaller};

fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn sid_args(sid: &str) -> JsonValue {
    obj(vec![("session_id", JsonValue::str(sid))])
}

fn jstr<'a>(v: &'a JsonValue, key: &str) -> &'a str {
    v.get(key).and_then(JsonValue::as_str).unwrap_or("")
}

fn ju64(v: &JsonValue, key: &str) -> u64 {
    v.get(key).and_then(JsonValue::as_u64).unwrap_or(0)
}

struct Fixture {
    port: u16,
    accepts: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    acceptor: Option<JoinHandle<()>>,
}

impl Fixture {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback fixture");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let accepts = Arc::new(AtomicUsize::new(0));
        let accepts_t = Arc::clone(&accepts);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let acceptor = thread::spawn(move || {
            while !stop_t.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        accepts_t.fetch_add(1, Ordering::SeqCst);
                        thread::spawn(move || serve_conn(stream));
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
            accepts,
            stop,
            acceptor: Some(acceptor),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.acceptor.take() {
            let _ = h.join();
        }
    }
}

fn serve_conn(mut stream: TcpStream) {
    // Windows inherits listener nonblocking flag on accept; switch to blocking.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    loop {
        let mut req_line = String::new();
        match reader.read_line(&mut req_line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let mut cookie = String::new();
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            if line == "\r\n" || line == "\n" || line.is_empty() {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("cookie") {
                    cookie = v.trim().to_string();
                }
            }
        }
        let path = req_line
            .split_whitespace()
            .nth(1)
            .unwrap_or("/")
            .to_string();
        let mut extra = String::new();
        if let Some(val) = path.strip_prefix("/cookie/set/") {
            extra.push_str(&format!("Set-Cookie: sid={val}; Path=/\r\n"));
        } else if path == "/setpath" {
            extra.push_str("Set-Cookie: fp=1; Path=/foo\r\n");
        } else if path == "/setbad" {
            extra.push_str("Set-Cookie: bad=1; Domain=example.com\r\n");
        } else if path == "/setsecure" {
            extra.push_str("Set-Cookie: sec=1; Path=/; Secure\r\n");
        }
        let body = if path.starts_with("/plainpage") {
            format!("<html><head><title>Plain {path}</title></head><body><p>plain page {path}</p></body></html>")
        } else {
            format!("<html><head><title>Echo {path}</title></head><body><p>COOKIE=[{cookie}]</p></body></html>")
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n{extra}Content-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
            body.len()
        );
        if stream.write_all(resp.as_bytes()).is_err() || stream.flush().is_err() {
            return;
        }
    }
}

fn navigate(pool: &HeadlessPool, sid: &str, url: &str) {
    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", JsonValue::str(sid)),
            ("url", JsonValue::str(url)),
        ]),
    )
    .expect("navigate succeeds");
}

fn snapshot_text(pool: &HeadlessPool, sid: &str) -> String {
    let snap = pool.execute("snapshot", &sid_args(sid)).expect("snapshot");
    jstr(&snap, "text").to_string()
}

fn active_tab_id(pool: &HeadlessPool, sid: &str) -> u64 {
    let info = pool.execute("session_info", &sid_args(sid)).unwrap();
    ju64(&info, "active_tab_id")
}

#[test]
fn same_session_tabs_share_cookie_jar() {
    let site = Fixture::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("s1")),
            (
                "initial_url",
                JsonValue::str(site.url("/cookie/set/shared_alpha")),
            ),
        ]),
    )
    .unwrap();
    let first_tab = active_tab_id(&pool, "s1");
    pool.execute("tab_new", &sid_args("s1")).unwrap();
    let new_tab = active_tab_id(&pool, "s1");
    assert_ne!(first_tab, new_tab);
    navigate(&pool, "s1", &site.url("/echo"));
    let text = snapshot_text(&pool, "s1");
    assert!(
        text.contains("COOKIE=[sid=shared_alpha]"),
        "second tab did not share cookie: {text}"
    );
}

#[test]
fn different_sessions_have_zero_cookie_leak() {
    let site = Fixture::start();
    let pool = HeadlessPool::new();
    for (sid, val) in [("sa", "secretA"), ("sb", "secretB")] {
        pool.execute(
            "session_create",
            &obj(vec![
                ("session_id", JsonValue::str(sid)),
                (
                    "initial_url",
                    JsonValue::str(site.url(&format!("/cookie/set/{val}"))),
                ),
            ]),
        )
        .unwrap();
    }
    // Fresh third session starts with an empty jar.
    pool.execute(
        "session_create",
        &obj(vec![("session_id", JsonValue::str("sc"))]),
    )
    .unwrap();
    navigate(&pool, "sc", &site.url("/echo"));
    assert!(
        !snapshot_text(&pool, "sc").contains("sid="),
        "cross-session cookie leaked"
    );

    for (sid, mine, other) in [("sa", "secretA", "secretB"), ("sb", "secretB", "secretA")] {
        navigate(&pool, sid, &site.url("/echo"));
        let text = snapshot_text(&pool, sid);
        assert!(
            text.contains(&format!("sid={mine}")),
            "session {sid} missing its cookie: {text}"
        );
        assert!(
            !text.contains(other),
            "session {sid} saw foreign cookie: {text}"
        );
    }
}

#[test]
fn path_boundary_cookie_not_sent_to_foobar_in_pool() {
    let site = Fixture::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("ps")),
            ("initial_url", JsonValue::str(site.url("/setpath"))),
        ]),
    )
    .unwrap();
    navigate(&pool, "ps", &site.url("/foo/bar"));
    assert!(
        snapshot_text(&pool, "ps").contains("fp=1"),
        "Path=/foo must match /foo/bar"
    );
    navigate(&pool, "ps", &site.url("/foobar"));
    let text = snapshot_text(&pool, "ps");
    assert!(
        text.contains("COOKIE=[]"),
        "Path=/foo leaked to /foobar: {text}"
    );
}

#[test]
fn domain_mismatch_and_secure_cookies_not_sent_over_plaintext_pool() {
    let site = Fixture::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("ds")),
            ("initial_url", JsonValue::str(site.url("/setbad"))),
        ]),
    )
    .unwrap();
    navigate(&pool, "ds", &site.url("/setsecure"));
    navigate(&pool, "ds", &site.url("/echo"));
    assert!(snapshot_text(&pool, "ds").contains("COOKIE=[]"));
}

#[test]
fn pool_twenty_navigations_reuse_tcp_connections() {
    let site = Fixture::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![("session_id", JsonValue::str("ka"))]),
    )
    .unwrap();
    for i in 0..20 {
        navigate(&pool, "ka", &site.url(&format!("/plainpage/{i}")));
    }
    let accepts = site.accepts.load(Ordering::SeqCst);
    println!("P17_POOL_20_GET_ACCEPTS={accepts}");
    assert!(
        accepts <= 3,
        "20 pool navigations must accept <=3 TCP connections, got {accepts}"
    );
}

#[test]
fn connection_pool_shared_across_tabs_but_not_sessions() {
    let site = Fixture::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![("session_id", JsonValue::str("a"))]),
    )
    .unwrap();
    navigate(&pool, "a", &site.url("/plainpage/1"));
    pool.execute("tab_new", &sid_args("a")).unwrap();
    navigate(&pool, "a", &site.url("/plainpage/2"));
    assert_eq!(
        site.accepts.load(Ordering::SeqCst),
        1,
        "tabs of same session should share idle pool"
    );

    pool.execute(
        "session_create",
        &obj(vec![("session_id", JsonValue::str("b"))]),
    )
    .unwrap();
    navigate(&pool, "b", &site.url("/plainpage/3"));
    assert_eq!(
        site.accepts.load(Ordering::SeqCst),
        2,
        "distinct sessions must not share idle sockets"
    );
}

#[test]
fn closing_last_tab_replacement_keeps_session_cookie_jar() {
    let site = Fixture::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("close1")),
            (
                "initial_url",
                JsonValue::str(site.url("/cookie/set/keepme")),
            ),
        ]),
    )
    .unwrap();
    pool.execute("tab_close", &sid_args("close1")).unwrap();
    navigate(&pool, "close1", &site.url("/echo"));
    assert!(snapshot_text(&pool, "close1").contains("sid=keepme"));
}

#[test]
fn tab_new_activate_false_keeps_previous_active_tab() {
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![("session_id", JsonValue::str("act"))]),
    )
    .unwrap();
    let t1 = active_tab_id(&pool, "act");
    let out = pool
        .execute(
            "tab_new",
            &obj(vec![
                ("session_id", JsonValue::str("act")),
                ("activate", JsonValue::Bool(false)),
            ]),
        )
        .unwrap();
    let t2 = ju64(&out, "tab_id");
    assert_ne!(t1, t2);
    assert_eq!(out.get("active").and_then(JsonValue::as_bool), Some(false));
    assert_eq!(
        active_tab_id(&pool, "act"),
        t1,
        "activate:false must not change active_tab"
    );
    let list = pool.execute("tab_list", &sid_args("act")).unwrap();
    assert_eq!(ju64(&list, "active_tab_id"), t1);
    assert_eq!(list.get("count").and_then(JsonValue::as_u64), Some(2));

    // Operations without explicit tab_id still act on the original active tab t1.
    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", JsonValue::str("act")),
            ("url", JsonValue::str("about:guide")),
        ]),
    )
    .unwrap();
    let list = pool.execute("tab_list", &sid_args("act")).unwrap();
    let tabs = list.get("tabs").and_then(JsonValue::as_array).unwrap();
    let tab1 = tabs.iter().find(|t| ju64(t, "tab_id") == t1).unwrap();
    let tab2 = tabs.iter().find(|t| ju64(t, "tab_id") == t2).unwrap();
    assert_eq!(jstr(tab1, "url"), "about:guide");
    assert_ne!(jstr(tab2, "url"), "about:guide");
}

#[test]
fn tab_new_default_and_activate_true_activate_new_tab() {
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![("session_id", JsonValue::str("act2"))]),
    )
    .unwrap();
    let t1 = active_tab_id(&pool, "act2");
    let default_new = pool.execute("tab_new", &sid_args("act2")).unwrap();
    let t2 = ju64(&default_new, "tab_id");
    assert_eq!(active_tab_id(&pool, "act2"), t2);
    assert_eq!(
        default_new.get("active").and_then(JsonValue::as_bool),
        Some(true)
    );

    let explicit_true = pool
        .execute(
            "tab_new",
            &obj(vec![
                ("session_id", JsonValue::str("act2")),
                ("activate", JsonValue::Bool(true)),
            ]),
        )
        .unwrap();
    let t3 = ju64(&explicit_true, "tab_id");
    assert_ne!(t1, t3);
    assert_eq!(active_tab_id(&pool, "act2"), t3);
}

#[test]
fn tab_new_invalid_activate_type_rejected_without_side_effect() {
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![("session_id", JsonValue::str("act3"))]),
    )
    .unwrap();
    let before = pool.execute("tab_list", &sid_args("act3")).unwrap();
    let err = pool
        .execute(
            "tab_new",
            &obj(vec![
                ("session_id", JsonValue::str("act3")),
                ("activate", JsonValue::num_u64(1)),
            ]),
        )
        .unwrap_err();
    assert_eq!(err.code, "invalid_argument");
    let after = pool.execute("tab_list", &sid_args("act3")).unwrap();
    assert_eq!(ju64(&before, "count"), ju64(&after, "count"));
}

fn wd_req(method: &str, path: &str, body: &str) -> HttpRequest {
    HttpRequest {
        method: method.to_string(),
        path: path.to_string(),
        query: vec![],
        headers: vec![],
        body: body.as_bytes().to_vec(),
    }
}

fn wd_value(resp: &HttpResponse) -> JsonValue {
    let text = std::str::from_utf8(&resp.body).expect("utf8 body");
    let v = aiweb_console::headless_json::parse_json(text).expect("json body");
    v.get("value").cloned().unwrap_or(JsonValue::Null)
}

#[test]
fn webdriver_new_window_activate_false_and_default_with_real_pool() {
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![("session_id", JsonValue::str("wd1"))]),
    )
    .unwrap();
    let t1 = active_tab_id(&pool, "wd1").to_string();

    let r = handle_webdriver_with(
        &pool,
        &wd_req("POST", "/session/wd1/window/new", r#"{"activate":false}"#),
    );
    assert_eq!(
        r.status,
        200,
        "window/new failed: {}",
        String::from_utf8_lossy(&r.body)
    );
    let v = wd_value(&r);
    let h2 = v
        .get("handle")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();
    assert!(!h2.is_empty() && h2 != t1);
    assert_eq!(v.get("type").and_then(JsonValue::as_str), Some("tab"));

    let cur = handle_webdriver_with(&pool, &wd_req("GET", "/session/wd1/window", ""));
    assert_eq!(
        wd_value(&cur).as_str(),
        Some(t1.as_str()),
        "activate:false changed current window handle"
    );

    // WebDriver default (activate omitted) activates the new window.
    let r_default = handle_webdriver_with(&pool, &wd_req("POST", "/session/wd1/window/new", "{}"));
    let h3 = wd_value(&r_default)
        .get("handle")
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string();
    let cur2 = handle_webdriver_with(&pool, &wd_req("GET", "/session/wd1/window", ""));
    assert_eq!(wd_value(&cur2).as_str(), Some(h3.as_str()));

    // Explicit activate:true also activates.
    let r_true = handle_webdriver_with(
        &pool,
        &wd_req("POST", "/session/wd1/window/new", r#"{"activate":true}"#),
    );
    let h4 = wd_value(&r_true)
        .get("handle")
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string();
    let cur3 = handle_webdriver_with(&pool, &wd_req("GET", "/session/wd1/window", ""));
    assert_eq!(wd_value(&cur3).as_str(), Some(h4.as_str()));
}

struct RecordingCaller {
    calls: RefCell<Vec<(String, JsonValue)>>,
}

impl PoolCaller for RecordingCaller {
    fn call(&self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.calls.borrow_mut().push((op.to_string(), args.clone()));
        Ok(obj(vec![("tab_id", JsonValue::num_u64(77))]))
    }
}

#[test]
fn webdriver_new_window_forwards_activate_arg_defaulting_true() {
    let caller = RecordingCaller {
        calls: RefCell::new(Vec::new()),
    };
    for body in [r#"{}"#, r#"{"activate":false}"#, r#"{"activate":true}"#] {
        let r = handle_webdriver_with(&caller, &wd_req("POST", "/session/s9/window/new", body));
        assert_eq!(r.status, 200);
    }
    let calls = caller.calls.borrow();
    assert_eq!(calls.len(), 3);
    assert!(calls.iter().all(|(op, _)| op == "tab_new"));
    assert_eq!(
        calls[0].1.get("activate").and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        calls[1].1.get("activate").and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        calls[2].1.get("activate").and_then(JsonValue::as_bool),
        Some(true)
    );
}

#[test]
fn concurrent_tab_new_activate_false_preserves_cookie_transport() {
    let site = Fixture::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("pm")),
            ("initial_url", JsonValue::str(site.url("/cookie/set/pmval"))),
        ]),
    )
    .unwrap();
    // Unrelated concurrency check: multiple concurrent tab_new calls on the session.
    let arc_pool = Arc::new(pool);
    let handles: Vec<_> = (0..4)
        .map(|i| {
            let p = Arc::clone(&arc_pool);
            thread::spawn(move || {
                p.execute(
                    "tab_new",
                    &obj(vec![
                        ("session_id", JsonValue::str("pm")),
                        ("activate", JsonValue::Bool(false)),
                        ("label", JsonValue::str(format!("t{i}"))),
                    ]),
                )
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap().unwrap();
    }
    navigate(&arc_pool, "pm", &site.url("/echo"));
    assert!(snapshot_text(&arc_pool, "pm").contains("sid=pmval"));
}
