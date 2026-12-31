//! P16-01 parallel `HeadlessPool` and thread-safe kernel integration tests.
//!
//! Pure `std` + loopback TCP fixture server only. `/slow` rendezvous uses an mpsc
//! arrival signal from the server thread (never a blind startup sleep).

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_json::JsonValue;
use aiweb_console::headless_pool::{
    pool_operation_plugins, CANONICAL_OPS, MAX_SESSIONS, MAX_TABS_PER_SESSION,
};
use aiweb_console::headless_pool::{HeadlessPool, PoolError};
use aiweb_core::browser::BrowserSession;
use aiweb_core::http_client::HttpFetcher;

fn assert_send<T: Send>() {}
fn assert_send_sync<T: Send + Sync>() {}

struct FixtureServer {
    port: u16,
    stop: Arc<AtomicBool>,
    acceptor: Option<thread::JoinHandle<()>>,
}

impl FixtureServer {
    fn start() -> Self {
        Self::start_with_slow_hook(None)
    }

    fn start_with_slow_hook(slow_tx: Option<mpsc::Sender<()>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback fixture");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_in = Arc::clone(&stop);
        let acceptor = thread::Builder::new()
            .name("p16-fixture-accept".to_string())
            .spawn(move || {
                while !stop_in.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let tx = slow_tx.clone();
                            thread::spawn(move || handle_fixture_conn(stream, tx));
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(3));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(10)),
                    }
                }
            })
            .expect("spawn acceptor");
        Self {
            port,
            stop,
            acceptor: Some(acceptor),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{}", self.port, path)
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.acceptor.take() {
            let _ = h.join();
        }
    }
}

fn handle_fixture_conn(mut stream: TcpStream, slow_tx: Option<mpsc::Sender<()>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).ok().unwrap_or(0) == 0 {
        return;
    }
    let mut cookie_hdr = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok().unwrap_or(0) == 0 {
            return;
        }
        if line == "\r\n" || line == "\n" || line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("cookie") {
                cookie_hdr = v.trim().to_string();
            }
        }
    }
    let path = req_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .to_string();

    if path.starts_with("/slow") {
        if let Some(tx) = slow_tx {
            let _ = tx.send(());
        }
        thread::sleep(Duration::from_millis(600));
    }

    let mut extra_headers = String::new();
    let body = if let Some(rest) = path.strip_prefix("/cookie/set/") {
        let val = rest.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-');
        extra_headers.push_str(&format!("Set-Cookie: sid={val}; Path=/\r\n"));
        format!("<html><head><title>Cookie {val}</title></head><body><p>cookie set {val}</p></body></html>")
    } else if path.starts_with("/cookie/echo") {
        format!(
            "<html><head><title>CookieEcho</title></head><body><p>COOKIEHEADER=[{}]</p></body></html>",
            cookie_hdr
        )
    } else {
        format!(
            "<html><head><title>Page {path}</title></head><body><h1>Heading {path}</h1><a href=\"/link\">Link {path}</a><p>Body text {path}</p></body></html>"
        )
    };
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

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

#[test]
fn compile_time_send_bounds_and_browser_session_thread_move() {
    assert_send_sync::<HttpFetcher>();
    assert_send::<BrowserSession>();
    assert_send_sync::<HeadlessPool>();

    let site = FixtureServer::start();
    let mut session = BrowserSession::new("p16-move", 1024.0).unwrap();
    let port = site.port;
    let handle = thread::spawn(move || {
        session
            .navigate(&format!("http://127.0.0.1:{port}/moved"))
            .expect("navigate after moving session to thread");
        assert_eq!(session.title(), "Page /moved");
        session
    });
    let mut session = handle.join().unwrap();
    session
        .navigate(&site.url("/back_on_main"))
        .expect("navigate after moving session back");
    assert_eq!(session.title(), "Page /back_on_main");
}

#[test]
fn slow_fetch_in_session_a_does_not_block_session_b() {
    let (slow_tx, slow_rx) = mpsc::channel();
    let site = FixtureServer::start_with_slow_hook(Some(slow_tx));
    let pool = HeadlessPool::new();
    pool.execute("session_create", &sid_args("slow_a")).unwrap();
    pool.execute("session_create", &sid_args("fast_b")).unwrap();

    let slow_done = Arc::new(AtomicBool::new(false));
    let flag_in = Arc::clone(&slow_done);
    let p_slow = pool.clone();
    let slow_url = site.url("/slow");
    let t_slow = thread::spawn(move || {
        let res = p_slow.execute(
            "navigate",
            &obj(vec![
                ("session_id", JsonValue::str("slow_a")),
                ("url", JsonValue::str(slow_url)),
            ]),
        );
        flag_in.store(true, Ordering::SeqCst);
        res
    });

    // Deterministic rendezvous: server signals when /slow request has arrived.
    slow_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("/slow request must reach fixture server");
    assert!(
        !slow_done.load(Ordering::SeqCst),
        "slow fetch still running"
    );

    let t0 = Instant::now();
    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", JsonValue::str("fast_b")),
            ("url", JsonValue::str(site.url("/fast"))),
        ]),
    )
    .expect("fast session navigate while slow session fetching");
    let snap = pool
        .execute(
            "snapshot",
            &obj(vec![
                ("session_id", JsonValue::str("fast_b")),
                ("scope", JsonValue::str("viewport")),
            ]),
        )
        .expect("fast session snapshot while slow session fetching");
    let info = pool.execute("session_info", &sid_args("fast_b")).unwrap();
    let b_elapsed = t0.elapsed();

    assert_eq!(jstr(&snap, "title"), "Page /fast");
    assert_eq!(jstr(&info, "session_id"), "fast_b");
    assert!(
        !slow_done.load(Ordering::SeqCst),
        "B ops must finish before A's 600ms /slow response completes (elapsed={b_elapsed:?})"
    );
    assert!(
        b_elapsed < Duration::from_millis(400),
        "B ops should complete well under slow fetch latency, took {b_elapsed:?}"
    );

    let a_res = t_slow.join().expect("slow navigate thread join");
    assert!(
        a_res.is_ok(),
        "slow navigate eventually succeeds: {a_res:?}"
    );
    assert!(slow_done.load(Ordering::SeqCst));
}

#[test]
fn long_wait_in_session_a_does_not_block_session_b_or_session_list() {
    let site = FixtureServer::start();
    let pool = HeadlessPool::new();
    for sid in ["wait_a", "obs_b"] {
        pool.execute(
            "session_create",
            &obj(vec![
                ("session_id", JsonValue::str(sid)),
                ("initial_url", JsonValue::str(site.url("/fast"))),
            ]),
        )
        .unwrap();
    }

    let (start_tx, start_rx) = mpsc::channel();
    let wait_done = Arc::new(AtomicBool::new(false));
    let done_in = Arc::clone(&wait_done);
    let p_wait = pool.clone();
    let h = thread::spawn(move || {
        start_tx.send(()).unwrap();
        let res = p_wait.execute(
            "wait",
            &obj(vec![
                ("session_id", JsonValue::str("wait_a")),
                ("time_ms", JsonValue::num_u64(1200)),
            ]),
        );
        done_in.store(true, Ordering::SeqCst);
        res
    });
    start_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    thread::sleep(Duration::from_millis(50));
    assert!(!wait_done.load(Ordering::SeqCst));

    let t0 = Instant::now();
    pool.execute("session_info", &sid_args("obs_b")).unwrap();
    pool.execute("session_list", &JsonValue::obj(Vec::new()))
        .unwrap();
    let snap = pool
        .execute(
            "snapshot",
            &obj(vec![
                ("session_id", JsonValue::str("obs_b")),
                ("scope", JsonValue::str("viewport")),
            ]),
        )
        .unwrap();
    let b_elapsed = t0.elapsed();
    assert_eq!(jstr(&snap, "title"), "Page /fast");
    assert!(
        !wait_done.load(Ordering::SeqCst),
        "session_info/session_list/snapshot on B must complete while A's 1200ms wait is still running"
    );
    assert!(
        b_elapsed < Duration::from_millis(400),
        "B ops during A wait took too long: {b_elapsed:?}"
    );

    let w = h.join().unwrap().unwrap();
    assert!(w.get("satisfied").and_then(JsonValue::as_bool) == Some(true));
}

#[test]
fn parallel_four_sessions_and_session_cookie_sharing() {
    let site = FixtureServer::start();
    let pool = HeadlessPool::new();
    // Cookies live in each session's shared cookie jar: tabs within one session share
    // cookies, while different sessions keep isolated jars. Session 0..3 tab 0 each
    // gets a distinct cookie.
    for s in 0..4 {
        let sid = format!("par_{s}");
        pool.execute(
            "session_create",
            &obj(vec![
                ("session_id", JsonValue::str(sid.as_str())),
                (
                    "initial_url",
                    JsonValue::str(site.url(&format!("/cookie/set/secret{s}"))),
                ),
            ]),
        )
        .unwrap();
    }

    let handles: Vec<_> = (0..4)
        .map(|s| {
            let p = pool.clone();
            let base = site.url("");
            thread::spawn(move || {
                let sid = format!("par_{s}");
                for k in 0..8 {
                    let path = format!("/page/{s}_{k}");
                    let nav = p
                        .execute(
                            "navigate",
                            &obj(vec![
                                ("session_id", JsonValue::str(sid.as_str())),
                                ("url", JsonValue::str(format!("{base}{path}"))),
                            ]),
                        )
                        .expect("parallel navigate");
                    assert_eq!(jstr(&nav, "title"), format!("Page {path}"));
                    let snap = p
                        .execute("snapshot", &sid_args(&sid))
                        .expect("parallel snapshot");
                    assert_eq!(jstr(&snap, "title"), format!("Page {path}"));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    for s in 0..4 {
        let sid = format!("par_{s}");
        pool.execute(
            "navigate",
            &obj(vec![
                ("session_id", JsonValue::str(sid.as_str())),
                ("url", JsonValue::str(site.url("/cookie/echo"))),
            ]),
        )
        .unwrap();
        let snap = pool.execute("snapshot", &sid_args(&sid)).unwrap();
        let text = jstr(&snap, "text");
        assert!(
            text.contains(&format!("COOKIEHEADER=[Cookie: sid=secret{s}]"))
                || text.contains(&format!("COOKIEHEADER=[sid=secret{s}]")),
            "session {sid} must carry its own cookie, got text: {text}"
        );
        for other in 0..4 {
            if other != s {
                assert!(
                    !text.contains(&format!("secret{other}")),
                    "cookie from session {other} leaked into {sid}: {text}"
                );
            }
        }
    }

    // Verify session-level cookie jar sharing on a brand new tab in session par_0.
    pool.execute("tab_new", &sid_args("par_0")).unwrap();
    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", JsonValue::str("par_0")),
            ("url", JsonValue::str(site.url("/cookie/echo"))),
        ]),
    )
    .unwrap();
    let snap_new_tab = pool.execute("snapshot", &sid_args("par_0")).unwrap();
    let text_new = jstr(&snap_new_tab, "text");
    assert!(
        text_new.contains("sid=secret0") && !text_new.contains("sid=secret1"),
        "new tab in session par_0 must share session cookies without cross-session leak, got: {text_new}"
    );
}

#[test]
fn concurrent_session_create_duplicate_and_capacity_storms() {
    // 8 threads racing to create the SAME custom session_id.
    let pool = Arc::new(HeadlessPool::new());
    let barrier = Arc::new(Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let p = Arc::clone(&pool);
            let b = Arc::clone(&barrier);
            thread::spawn(move || {
                b.wait();
                p.execute("session_create", &sid_args("dup_race"))
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let oks = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(oks, 1, "exactly one concurrent create of same id succeeds");
    let errs: Vec<PoolError> = results.into_iter().filter_map(Result::err).collect();
    assert_eq!(errs.len(), 7);
    for e in errs {
        assert_eq!(e.code, "session_already_exists");
        assert_eq!(e.http_status, 409);
    }

    // Invalid session_id inputs are rejected cleanly without creating entries.
    let too_long = "x".repeat(129);
    for bad in [too_long.as_str(), "bad\nid"] {
        let err = pool.execute("session_create", &sid_args(bad)).unwrap_err();
        assert_eq!(err.code, "invalid_argument");
    }

    // 16 threads x 8 creates = 128 attempts on fresh pool: never > MAX_SESSIONS live.
    let storm_pool = Arc::new(HeadlessPool::new());
    let storm_barrier = Arc::new(Barrier::new(16));
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let p = Arc::clone(&storm_pool);
            let b = Arc::clone(&storm_barrier);
            thread::spawn(move || {
                b.wait();
                let mut oks = 0u32;
                let mut caps = 0u32;
                for _ in 0..8 {
                    match p.execute("session_create", &JsonValue::obj(Vec::new())) {
                        Ok(_) => oks += 1,
                        Err(e) => {
                            assert_eq!(e.code, "capacity_exceeded");
                            assert_eq!(e.http_status, 429);
                            caps += 1;
                        }
                    }
                }
                (oks, caps)
            })
        })
        .collect();
    let mut total_ok = 0usize;
    for h in handles {
        let (o, _) = h.join().unwrap();
        total_ok += o as usize;
    }
    assert_eq!(total_ok, MAX_SESSIONS);
    let list = storm_pool
        .execute("session_list", &JsonValue::obj(Vec::new()))
        .unwrap();
    assert_eq!(
        list.get("count").and_then(JsonValue::as_u64),
        Some(MAX_SESSIONS as u64)
    );
    let mut unique_ids = HashSet::new();
    for s in list.get("sessions").and_then(JsonValue::as_array).unwrap() {
        unique_ids.insert(jstr(s, "session_id").to_string());
    }
    assert_eq!(unique_ids.len(), MAX_SESSIONS);
}

#[test]
fn concurrent_tab_new_limits_and_global_tab_id_uniqueness_and_events() {
    let site = FixtureServer::start();
    let pool = Arc::new(HeadlessPool::new());
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("tab_s")),
            ("initial_url", JsonValue::str(site.url("/p0"))),
        ]),
    )
    .unwrap();

    // 8 threads x 5 attempts = 40 tab_new attempts on one session -> max 16 tabs.
    let barrier = Arc::new(Barrier::new(8));
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let p = Arc::clone(&pool);
            let b = Arc::clone(&barrier);
            thread::spawn(move || {
                b.wait();
                for _ in 0..5 {
                    let _ = p.execute("tab_new", &sid_args("tab_s"));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let tabs = pool.execute("tab_list", &sid_args("tab_s")).unwrap();
    assert_eq!(
        tabs.get("count").and_then(JsonValue::as_u64),
        Some(MAX_TABS_PER_SESSION as u64)
    );
    let mut tab_ids = HashSet::new();
    for t in tabs.get("tabs").and_then(JsonValue::as_array).unwrap() {
        tab_ids.insert(t.get("tab_id").and_then(JsonValue::as_u64).unwrap());
    }
    assert_eq!(tab_ids.len(), MAX_TABS_PER_SESSION);

    // Second session: tab ids must never overlap and remain unique.
    pool.execute("session_create", &sid_args("tab_s2")).unwrap();
    pool.execute("tab_new", &sid_args("tab_s2")).unwrap();
    let tabs2 = pool.execute("tab_list", &sid_args("tab_s2")).unwrap();
    for t in tabs2.get("tabs").and_then(JsonValue::as_array).unwrap() {
        assert!(tab_ids.insert(t.get("tab_id").and_then(JsonValue::as_u64).unwrap()));
    }

    // Concurrent tab_select pushes events on the same session; seq must be strictly
    // contiguous and monotonic with no duplicates or gaps within capacity.
    let first_two: Vec<u64> = tabs
        .get("tabs")
        .and_then(JsonValue::as_array)
        .unwrap()
        .iter()
        .take(2)
        .map(|t| t.get("tab_id").and_then(JsonValue::as_u64).unwrap())
        .collect();
    let ev_handles: Vec<_> = (0..6)
        .map(|i| {
            let p = Arc::clone(&pool);
            let tids = first_two.clone();
            thread::spawn(move || {
                for k in 0..20 {
                    let tid = tids[(i + k) % 2];
                    p.execute(
                        "tab_select",
                        &obj(vec![
                            ("session_id", JsonValue::str("tab_s")),
                            ("tab_id", JsonValue::num_u64(tid)),
                        ]),
                    )
                    .unwrap();
                }
            })
        })
        .collect();
    for h in ev_handles {
        h.join().unwrap();
    }
    let ev = pool
        .execute(
            "events",
            &obj(vec![
                ("session_id", JsonValue::str("tab_s")),
                ("limit", JsonValue::num_u64(500)),
            ]),
        )
        .unwrap();
    let items = ev.get("events").and_then(JsonValue::as_array).unwrap();
    let expected_events = 2 + (MAX_TABS_PER_SESSION - 1) + 120;
    assert_eq!(
        items.len(),
        expected_events,
        "session_create + 16 tab_new + 120 tab_select events"
    );
    let mut last_seq = 0u64;
    for e in items {
        let seq = e.get("seq").and_then(JsonValue::as_u64).unwrap();
        assert_eq!(seq, last_seq + 1, "event seq contiguous and monotonic");
        last_seq = seq;
    }
    assert_eq!(
        ev.get("next_seq").and_then(JsonValue::as_u64),
        Some(last_seq + 1)
    );
}

#[test]
fn session_close_racing_readers_never_panics_or_corrupts() {
    let site = FixtureServer::start();
    let pool = Arc::new(HeadlessPool::new());
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("rc_s")),
            ("initial_url", JsonValue::str(site.url("/p0"))),
        ]),
    )
    .unwrap();
    let barrier = Arc::new(Barrier::new(5));
    let readers: Vec<_> = (0..4)
        .map(|_| {
            let p = Arc::clone(&pool);
            let b = Arc::clone(&barrier);
            thread::spawn(move || {
                b.wait();
                for _ in 0..40 {
                    for op in ["session_info", "snapshot", "tab_list"] {
                        match p.execute(op, &sid_args("rc_s")) {
                            Ok(v) => assert!(v.is_object()),
                            Err(e) => assert_eq!(e.code, "session_not_found"),
                        }
                    }
                }
            })
        })
        .collect();
    barrier.wait();
    pool.execute("session_close", &sid_args("rc_s")).unwrap();
    for h in readers {
        h.join().expect("reader thread never panics");
    }
    let err = pool.execute("session_info", &sid_args("rc_s")).unwrap_err();
    assert_eq!(err.code, "session_not_found");
    assert_eq!(err.http_status, 404);
}

#[test]
fn handoff_epoch_fencing_under_concurrency_and_batch_non_nesting() {
    let site = FixtureServer::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("ho_s")),
            ("initial_url", JsonValue::str(site.url("/start"))),
        ]),
    )
    .unwrap();

    pool.execute(
        "handoff",
        &obj(vec![
            ("session_id", JsonValue::str("ho_s")),
            ("action", JsonValue::str("takeover")),
        ]),
    )
    .unwrap();

    let pool_arc = Arc::new(pool);
    let blocked_url = site.url("/blocked");
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let p = Arc::clone(&pool_arc);
            let u = blocked_url.clone();
            thread::spawn(move || {
                for _ in 0..5 {
                    let nav_err = p
                        .execute(
                            "navigate",
                            &obj(vec![
                                ("session_id", JsonValue::str("ho_s")),
                                ("url", JsonValue::str(u.as_str())),
                            ]),
                        )
                        .unwrap_err();
                    assert_eq!(nav_err.code, "control_owner_conflict");
                    assert_eq!(nav_err.http_status, 409);

                    let snap = p
                        .execute("snapshot", &sid_args("ho_s"))
                        .expect("read-only snapshot allowed while user owns tab");
                    assert_eq!(jstr(&snap, "title"), "Page /start");
                    let links = p.execute("links", &sid_args("ho_s")).unwrap();
                    assert!(links.get("count").and_then(JsonValue::as_u64) == Some(1));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    pool_arc
        .execute(
            "handoff",
            &obj(vec![
                ("session_id", JsonValue::str("ho_s")),
                ("action", JsonValue::str("release")),
            ]),
        )
        .unwrap();
    let nav = pool_arc
        .execute(
            "navigate",
            &obj(vec![
                ("session_id", JsonValue::str("ho_s")),
                ("url", JsonValue::str(site.url("/after_release"))),
            ]),
        )
        .unwrap();
    assert_eq!(jstr(&nav, "title"), "Page /after_release");

    // Nested batch rejected atomically without executing earlier steps.
    let b_err = pool_arc
        .execute(
            "batch",
            &obj(vec![
                ("session_id", JsonValue::str("ho_s")),
                (
                    "steps",
                    JsonValue::arr(vec![
                        obj(vec![
                            ("op", JsonValue::str("navigate")),
                            (
                                "args",
                                obj(vec![("url", JsonValue::str(site.url("/should_not_run")))]),
                            ),
                        ]),
                        obj(vec![("op", JsonValue::str("batch"))]),
                    ]),
                ),
            ]),
        )
        .unwrap_err();
    assert_eq!(b_err.code, "invalid_argument");
    let snap_after = pool_arc.execute("snapshot", &sid_args("ho_s")).unwrap();
    assert_eq!(jstr(&snap_after, "url"), site.url("/after_release"));
}

#[test]
fn operation_plugin_registry_descriptors_and_unknown_op_contract() {
    let plugins = pool_operation_plugins();
    // P19-03: pool has 33 canonical ops (31 MCP-advertised + export/import_session_state
    // which are pool/REST-only and intentionally absent from the 31-tool MCP catalog).
    assert_eq!(plugins.len(), 33);
    let pool = HeadlessPool::new();
    assert_eq!(pool.operation_plugins(), plugins);

    let names: Vec<&str> = plugins.iter().map(|p| p.name).collect();
    assert_eq!(names.as_slice(), CANONICAL_OPS);
    let mut set = HashSet::new();
    for p in &plugins {
        assert!(set.insert(p.name), "unique plugin names");
    }

    for pure_read in [
        "capabilities",
        "session_list",
        "session_info",
        "tab_list",
        "snapshot",
        "find_elements",
        "element_info",
        "links",
        "find",
        "extract",
        "events",
    ] {
        let d = plugins.iter().find(|p| p.name == pure_read).unwrap();
        assert!(d.read_only, "{pure_read} must be marked read_only");
    }
    for write_op in [
        "session_create",
        "session_close",
        "tab_new",
        "tab_close",
        "navigate",
        "click",
        "screenshot",
        "scroll",
        "zoom",
        "viewport",
        "batch",
        "handoff",
    ] {
        let d = plugins.iter().find(|p| p.name == write_op).unwrap();
        assert!(!d.read_only, "{write_op} must not be marked read_only");
    }

    let err = pool
        .execute("definitely_not_an_op", &JsonValue::obj(Vec::new()))
        .unwrap_err();
    assert_eq!(err.code, "unsupported_operation");
    assert_eq!(err.http_status, 501);
    assert_eq!(err.message, "unknown pool operation 'definitely_not_an_op'");
    let err_json = err.to_json();
    assert_eq!(jstr(&err_json, "code"), "unsupported_operation");
    assert_eq!(
        err_json.get("http_status").and_then(JsonValue::as_u64),
        Some(501)
    );
    assert_eq!(
        err_json.get("retryable").and_then(JsonValue::as_bool),
        Some(false)
    );

    let caps = pool
        .execute("capabilities", &JsonValue::obj(Vec::new()))
        .unwrap();
    assert_eq!(
        caps.get("concurrency_model").and_then(JsonValue::as_str),
        Some("per_session_parallel")
    );
}

#[test]
fn wait_on_explicit_non_active_tab_reports_that_tabs_url_and_title() {
    let site = FixtureServer::start();
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", JsonValue::str("wt_s")),
            ("initial_url", JsonValue::str(site.url("/tab_one"))),
        ]),
    )
    .unwrap();
    let info1 = pool.execute("session_info", &sid_args("wt_s")).unwrap();
    let tab1_id = info1
        .get("active_tab_id")
        .and_then(JsonValue::as_u64)
        .unwrap();

    // tab_new makes tab2 active; tab1 becomes non-active.
    let t2 = pool
        .execute(
            "tab_new",
            &obj(vec![
                ("session_id", JsonValue::str("wt_s")),
                ("initial_url", JsonValue::str(site.url("/tab_two"))),
            ]),
        )
        .unwrap();
    let tab2_id = t2.get("tab_id").and_then(JsonValue::as_u64).unwrap();
    assert!(tab2_id != tab1_id);

    // Pure time wait on non-active tab1.
    let w1 = pool
        .execute(
            "wait",
            &obj(vec![
                ("session_id", JsonValue::str("wt_s")),
                ("tab_id", JsonValue::num_u64(tab1_id)),
                ("time_ms", JsonValue::num_u64(120)),
            ]),
        )
        .unwrap();
    assert_eq!(jstr(&w1, "url"), site.url("/tab_one"));
    assert_eq!(jstr(&w1, "title"), "Page /tab_one");

    // Condition wait with url_contains matching non-active tab1.
    let w2 = pool
        .execute(
            "wait",
            &obj(vec![
                ("session_id", JsonValue::str("wt_s")),
                ("tab_id", JsonValue::num_u64(tab1_id)),
                ("url_contains", JsonValue::str("tab_one")),
                ("time_ms", JsonValue::num_u64(500)),
            ]),
        )
        .unwrap();
    assert!(w2.get("satisfied").and_then(JsonValue::as_bool) == Some(true));
    assert_eq!(jstr(&w2, "url"), site.url("/tab_one"));
    assert_eq!(jstr(&w2, "title"), "Page /tab_one");

    // Nonexistent tab_id falls back to active tab (tab2) as before.
    let w3 = pool
        .execute(
            "wait",
            &obj(vec![
                ("session_id", JsonValue::str("wt_s")),
                ("tab_id", JsonValue::num_u64(999_999)),
                ("time_ms", JsonValue::num_u64(60)),
            ]),
        )
        .unwrap();
    assert_eq!(jstr(&w3, "title"), "Page /tab_two");
}

#[test]
fn cross_session_batch_and_cross_session_ops_do_not_deadlock() {
    let site = FixtureServer::start();
    let pool = Arc::new(HeadlessPool::new());
    for s in 0..4 {
        pool.execute(
            "session_create",
            &obj(vec![
                ("session_id", JsonValue::str(format!("bs_{s}"))),
                ("initial_url", JsonValue::str(site.url("/init"))),
            ]),
        )
        .unwrap();
    }
    // Simultaneously run cross-session batches from several threads: no lock is held
    // across step dispatch so sessions can execute in parallel without deadlocks.
    let handles: Vec<_> = (0..4)
        .map(|i| {
            let p = Arc::clone(&pool);
            let u = site.url(&format!("/batch_{i}"));
            thread::spawn(move || {
                for _ in 0..5 {
                    let mut steps = Vec::new();
                    for s in 0..4 {
                        steps.push(obj(vec![
                            ("op", JsonValue::str("navigate")),
                            (
                                "args",
                                obj(vec![
                                    ("session_id", JsonValue::str(format!("bs_{s}"))),
                                    ("url", JsonValue::str(u.as_str())),
                                ]),
                            ),
                        ]));
                    }
                    let res = p
                        .execute("batch", &obj(vec![("steps", JsonValue::arr(steps))]))
                        .unwrap();
                    assert_eq!(res.get("completed").and_then(JsonValue::as_u64), Some(4));
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    for s in 0..4 {
        let info = pool
            .execute("session_info", &sid_args(&format!("bs_{s}")))
            .unwrap();
        let tabs = info.get("tabs").and_then(JsonValue::as_array).unwrap();
        assert!(tabs[0]
            .get("url")
            .and_then(JsonValue::as_str)
            .unwrap()
            .contains("/batch_"));
    }
}
