//! P19-02 integration tests: `HttpFetcher` tightening-only extra policy hook chain.
//!
//! Verifies that extra hooks:
//! - block first-hop and redirect-hop targets before any HTTP request is sent;
//! - run on every hop and compose by tightening (never overriding each other);
//! - cannot relax `https_tls_unsupported_pure_std` or `LoopbackOnly` (`egress_blocked`);
//! - run per URL even when a keep-alive connection is reused from the pool
//!   (only the TCP connection is reused, never path authorization), without
//!   touching or polluting the pooled socket when a path is refused.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use aiweb_core::http_client::{
    EgressPolicy, ExtraPolicyHook, HttpFetcher, PageFetcher, PolicyCheckContext,
};
use aiweb_core::url::Url;

struct FixtureReply {
    status: u16,
    location: Option<String>,
    body: String,
}

impl FixtureReply {
    fn ok(body: &str) -> Self {
        Self {
            status: 200,
            location: None,
            body: body.to_string(),
        }
    }

    fn redirect(location: &str) -> Self {
        Self {
            status: 302,
            location: Some(location.to_string()),
            body: String::new(),
        }
    }
}

struct FixtureServer {
    port: u16,
    accept_count: Arc<AtomicUsize>,
    path_counts: Arc<Mutex<HashMap<String, usize>>>,
    targets: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    accept_handle: Option<JoinHandle<()>>,
    conn_handles: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl FixtureServer {
    fn url(&self, path: &str) -> Url {
        Url::parse(&format!("http://127.0.0.1:{}{path}", self.port)).unwrap()
    }

    fn path_requests(&self, path: &str) -> usize {
        self.path_counts
            .lock()
            .unwrap()
            .get(path)
            .copied()
            .unwrap_or(0)
    }

    fn accept_count(&self) -> usize {
        self.accept_count.load(Ordering::SeqCst)
    }

    fn wire_targets(&self) -> Vec<String> {
        self.targets.lock().unwrap().clone()
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.accept_handle.take() {
            let _ = h.join();
        }
        let handles: Vec<_> = self.conn_handles.lock().unwrap().drain(..).collect();
        for h in handles {
            let _ = h.join();
        }
    }
}

fn read_crlf_line(reader: &mut BufReader<TcpStream>, stop: &AtomicBool) -> Option<String> {
    let mut line = String::new();
    loop {
        match reader.read_line(&mut line) {
            Ok(0) => return None,
            Ok(_) => {
                if line.ends_with('\n') {
                    return Some(line);
                }
                // Timed out mid-line: stop flag is checked on the outer loop via error.
                return None;
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if stop.load(Ordering::SeqCst) {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
}

fn spawn_fixture_server<F>(handler: F) -> FixtureServer
where
    F: Fn(&str) -> FixtureReply + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();

    let accept_count = Arc::new(AtomicUsize::new(0));
    let path_counts = Arc::new(Mutex::new(HashMap::new()));
    let targets = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let conn_handles: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::new(Mutex::new(Vec::new()));

    let handler = Arc::new(handler);
    let accept_count_c = Arc::clone(&accept_count);
    let path_counts_c = Arc::clone(&path_counts);
    let targets_c = Arc::clone(&targets);
    let stop_c = Arc::clone(&stop);
    let conn_handles_c = Arc::clone(&conn_handles);

    let accept_handle = thread::spawn(move || {
        while !stop_c.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    accept_count_c.fetch_add(1, Ordering::SeqCst);
                    let handler = Arc::clone(&handler);
                    let path_counts = Arc::clone(&path_counts_c);
                    let targets = Arc::clone(&targets_c);
                    let stop_conn = Arc::clone(&stop_c);
                    let h = thread::spawn(move || {
                        serve_connection(stream, handler, path_counts, targets, stop_conn);
                    });
                    conn_handles_c.lock().unwrap().push(h);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(3));
                }
                Err(_) => break,
            }
        }
    });

    FixtureServer {
        port,
        accept_count,
        path_counts,
        targets,
        stop,
        accept_handle: Some(accept_handle),
        conn_handles,
    }
}

fn serve_connection(
    stream: TcpStream,
    handler: Arc<dyn Fn(&str) -> FixtureReply + Send + Sync>,
    path_counts: Arc<Mutex<HashMap<String, usize>>>,
    targets: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
) {
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut reader = BufReader::new(stream);
    while !stop.load(Ordering::SeqCst) {
        let req_line = match read_crlf_line(&mut reader, &stop) {
            Some(l) => l,
            None => return,
        };
        if req_line.trim().is_empty() {
            continue;
        }
        loop {
            match read_crlf_line(&mut reader, &stop) {
                Some(l) if l.trim().is_empty() => break,
                Some(_) => continue,
                None => return,
            }
        }
        let target = req_line.split_whitespace().nth(1).unwrap_or("").to_string();
        let path = target.split('?').next().unwrap_or("").to_string();
        *path_counts.lock().unwrap().entry(path.clone()).or_insert(0) += 1;
        targets.lock().unwrap().push(target);

        let reply = handler(&path);
        let reason = match reply.status {
            200 => "OK",
            302 => "Found",
            _ => "Status",
        };
        let mut resp = format!(
            "HTTP/1.1 {} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n",
            reply.status,
            reply.body.len()
        );
        if let Some(loc) = reply.location {
            resp.push_str(&format!("Location: {loc}\r\n"));
        }
        resp.push_str(&format!("Connection: keep-alive\r\n\r\n{}", reply.body));
        if reader.get_mut().write_all(resp.as_bytes()).is_err() {
            return;
        }
        if reader.get_mut().flush().is_err() {
            return;
        }
    }
}

#[test]
fn hook_blocks_private_first_hop_before_any_request() {
    let server = spawn_fixture_server(|path| match path {
        "/private" => FixtureReply::ok("secret"),
        "/public" => FixtureReply::ok("public body"),
        _ => FixtureReply::ok("other"),
    });
    let fetcher = HttpFetcher::default()
        .with_extra_policy_hook(|ctx: &PolicyCheckContext<'_>| ctx.path != "/private");

    let err = fetcher.fetch(&server.url("/private")).unwrap_err();
    assert!(
        err.contains("fetch_policy_hook_blocked"),
        "unexpected error: {err}"
    );
    assert!(
        !err.contains("egress_blocked"),
        "must not be egress error: {err}"
    );
    assert_eq!(server.path_requests("/private"), 0);
    assert_eq!(server.accept_count(), 0, "no TCP socket should be opened");

    let resp = fetcher.fetch(&server.url("/public")).unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body_text(), "public body");
    assert_eq!(server.path_requests("/public"), 1);
}

#[test]
fn hook_blocks_redirect_target_and_stops_following_chain() {
    let server = spawn_fixture_server(|path| match path {
        "/start" => FixtureReply::redirect("/hop1"),
        "/hop1" => FixtureReply::redirect("/private"),
        "/private" => FixtureReply::redirect("/hop2"),
        "/hop2" => FixtureReply::ok("should never be reached"),
        _ => FixtureReply::ok("fallback"),
    });
    let fetcher = HttpFetcher::default()
        .with_extra_policy_hook(|ctx: &PolicyCheckContext<'_>| ctx.path != "/private");

    let err = fetcher.fetch(&server.url("/start")).unwrap_err();
    assert!(
        err.contains("fetch_policy_hook_blocked"),
        "unexpected error: {err}"
    );
    assert_eq!(server.path_requests("/start"), 1);
    assert_eq!(server.path_requests("/hop1"), 1);
    assert_eq!(
        server.path_requests("/private"),
        0,
        "redirect target /private must never receive a request"
    );
    assert_eq!(server.path_requests("/hop2"), 0);
}

#[test]
fn multiple_hooks_compose_by_tightening_not_override() {
    let server = spawn_fixture_server(|_| FixtureReply::ok("ok"));

    // Hook 1 allows everything; hook 2 rejects /private -> rejected (latter not ignored).
    let f1 = HttpFetcher::default()
        .with_extra_policy_hook(|_: &PolicyCheckContext<'_>| true)
        .with_extra_policy_hook(|ctx: &PolicyCheckContext<'_>| ctx.path != "/private");
    let err = f1.fetch(&server.url("/private")).unwrap_err();
    assert!(err.contains("fetch_policy_hook_blocked"), "{err}");

    // Hook 1 rejects /private; hook 2 allows everything -> still rejected (earlier not overridden).
    let f2 = HttpFetcher::default()
        .with_extra_policy_hook(|ctx: &PolicyCheckContext<'_>| ctx.path != "/private")
        .with_extra_policy_hook(|_: &PolicyCheckContext<'_>| true);
    let err = f2.fetch(&server.url("/private")).unwrap_err();
    assert!(err.contains("fetch_policy_hook_blocked"), "{err}");

    // Both allow -> passes, and both hooks are actually invoked.
    let seen1 = Arc::new(AtomicUsize::new(0));
    let seen2 = Arc::new(AtomicUsize::new(0));
    let s1 = Arc::clone(&seen1);
    let s2 = Arc::clone(&seen2);
    let mut f3 = HttpFetcher::default();
    f3.add_policy_hook(move |_: &PolicyCheckContext<'_>| {
        s1.fetch_add(1, Ordering::SeqCst);
        true
    });
    f3.add_policy_hook(move |_: &PolicyCheckContext<'_>| {
        s2.fetch_add(1, Ordering::SeqCst);
        true
    });
    assert!(f3.fetch(&server.url("/ok")).is_ok());
    assert!(seen1.load(Ordering::SeqCst) >= 1);
    assert!(seen2.load(Ordering::SeqCst) >= 1);
}

#[test]
fn allow_all_hook_cannot_bypass_https_or_public_egress() {
    let allow_all: ExtraPolicyHook = Arc::new(|_: &PolicyCheckContext<'_>| true);
    let fetcher = HttpFetcher::default().with_extra_policy_hook(move |ctx| allow_all(ctx));

    let https_err = fetcher
        .fetch(&Url::parse("https://127.0.0.1:443/").unwrap())
        .unwrap_err();
    assert!(
        https_err.contains("https_tls_unsupported_pure_std"),
        "https refusal must survive allow-all hook: {https_err}"
    );

    for url in ["http://example.com/", "http://203.0.113.5/"] {
        let err = fetcher.fetch(&Url::parse(url).unwrap()).unwrap_err();
        assert!(
            err.contains("egress_blocked"),
            "public egress must stay blocked for {url}: {err}"
        );
        assert!(!err.contains("fetch_policy_hook_blocked"), "{err}");
    }
}

#[derive(Clone, Debug)]
struct SeenContext {
    scheme: String,
    host: String,
    port: u16,
    path: String,
    query: Option<String>,
    redirect_hop: usize,
}

#[test]
fn hook_context_fields_redirect_hop_and_exact_path_match() {
    let server = spawn_fixture_server(|path| match path {
        "/entry" => FixtureReply::redirect("/admin/public"),
        "/admin/public" => FixtureReply::redirect("/admin?secret=1"),
        "/admin" => FixtureReply::ok("admin secret"),
        _ => FixtureReply::ok("other"),
    });
    let seen: Arc<Mutex<Vec<SeenContext>>> = Arc::new(Mutex::new(Vec::new()));
    let seen_c = Arc::clone(&seen);
    let fetcher =
        HttpFetcher::default().with_extra_policy_hook(move |ctx: &PolicyCheckContext<'_>| {
            seen_c.lock().unwrap().push(SeenContext {
                scheme: ctx.scheme.to_string(),
                host: ctx.host.to_string(),
                port: ctx.port,
                path: ctx.path.to_string(),
                query: ctx.query.map(str::to_string),
                redirect_hop: ctx.redirect_hop,
            });
            // Exact path match: /admin is refused, /admin/public was allowed.
            ctx.path != "/admin"
        });

    let err = fetcher.fetch(&server.url("/entry?from=home")).unwrap_err();
    assert!(
        err.contains("fetch_policy_hook_blocked"),
        "unexpected error: {err}"
    );

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].redirect_hop, 0);
    assert_eq!(seen[0].path, "/entry");
    assert_eq!(seen[0].query.as_deref(), Some("from=home"));
    assert_eq!(seen[1].redirect_hop, 1);
    assert_eq!(seen[1].path, "/admin/public");
    assert_eq!(seen[2].redirect_hop, 2);
    assert_eq!(seen[2].path, "/admin");
    assert_eq!(seen[2].query.as_deref(), Some("secret=1"));
    for c in seen.iter() {
        assert_eq!(c.scheme, "http");
        assert_eq!(c.host, "127.0.0.1");
        assert_eq!(c.port, server.port);
    }

    assert_eq!(server.path_requests("/entry"), 1);
    assert_eq!(server.path_requests("/admin/public"), 1);
    assert_eq!(server.path_requests("/admin"), 0);
}

#[test]
fn keep_alive_pool_reuse_still_enforces_path_hook_without_touching_pool() {
    let server = spawn_fixture_server(|path| match path {
        "/public" => FixtureReply::ok("first ok"),
        "/public/ok" => FixtureReply::ok("third ok"),
        "/private" => FixtureReply::ok("private secret"),
        _ => FixtureReply::ok("other"),
    });
    let fetcher = HttpFetcher::default()
        .with_extra_policy_hook(|ctx: &PolicyCheckContext<'_>| ctx.path != "/private");

    let r1 = fetcher.fetch(&server.url("/public")).unwrap();
    assert_eq!(r1.body_text(), "first ok");
    assert_eq!(server.accept_count(), 1);
    assert_eq!(fetcher.pooled_idle_connections(), 1);

    // Refused request must neither check out the idle socket nor write bytes to it.
    let err = fetcher.fetch(&server.url("/private")).unwrap_err();
    assert!(
        err.contains("fetch_policy_hook_blocked"),
        "unexpected error: {err}"
    );
    assert_eq!(server.path_requests("/private"), 0);
    assert_eq!(server.accept_count(), 1);
    assert_eq!(
        fetcher.pooled_idle_connections(),
        1,
        "refused request must not even check out the pooled connection"
    );

    let r3 = fetcher.fetch(&server.url("/public/ok")).unwrap();
    assert_eq!(r3.body_text(), "third ok");
    assert_eq!(
        server.accept_count(),
        1,
        "subsequent allowed request must reuse the same keep-alive TCP connection"
    );
    assert_eq!(server.path_requests("/public/ok"), 1);
    assert_eq!(
        server.wire_targets(),
        vec!["/public".to_string(), "/public/ok".to_string()],
        "refused path must never appear on the wire and pool protocol must stay clean"
    );
}

#[test]
fn default_fetcher_without_hooks_matches_baseline_behavior() {
    let server = spawn_fixture_server(|path| match path {
        "/a" => FixtureReply::redirect("/b"),
        "/b" => FixtureReply::redirect("/c"),
        "/c" => FixtureReply::ok("done"),
        "/loop" => FixtureReply::redirect("/loop"),
        _ => FixtureReply::ok("root ok"),
    });
    let fetcher = HttpFetcher::default();
    assert_eq!(fetcher.pooled_idle_connections(), 0);

    let root = fetcher.fetch(&server.url("/")).unwrap();
    assert_eq!(root.status, 200);
    assert_eq!(root.body_text(), "root ok");

    let redir = fetcher.fetch(&server.url("/a")).unwrap();
    assert_eq!(redir.status, 200);
    assert_eq!(redir.body_text(), "done");
    assert!(redir.final_url.ends_with("/c"));

    let loop_err = fetcher.fetch(&server.url("/loop")).unwrap_err();
    assert!(
        loop_err.contains("too_many_redirects"),
        "unexpected redirect error: {loop_err}"
    );

    let egress_err = fetcher
        .fetch(&Url::parse("http://203.0.113.5/").unwrap())
        .unwrap_err();
    assert!(egress_err.contains("egress_blocked"), "{egress_err}");

    let https_err = fetcher
        .fetch(&Url::parse("https://127.0.0.1/").unwrap())
        .unwrap_err();
    assert!(
        https_err.contains("https_tls_unsupported_pure_std"),
        "{https_err}"
    );

    let mut ftp_url = server.url("/");
    ftp_url.scheme = "ftp".to_string();
    let scheme_err = fetcher.fetch(&ftp_url).unwrap_err();
    assert!(
        scheme_err.contains("unsupported_fetch_scheme"),
        "{scheme_err}"
    );
}

#[test]
fn cloned_fetcher_inherits_hooks_and_shares_pool() {
    let server = spawn_fixture_server(|path| match path {
        "/private" => FixtureReply::ok("secret"),
        _ => FixtureReply::ok("shared ok"),
    });
    let fetcher = HttpFetcher::default()
        .with_extra_policy_hook(|ctx: &PolicyCheckContext<'_>| ctx.path != "/private");
    let cloned = fetcher.clone();

    let err = cloned.fetch(&server.url("/private")).unwrap_err();
    assert!(
        err.contains("fetch_policy_hook_blocked"),
        "cloned fetcher must inherit hooks: {err}"
    );
    assert_eq!(server.path_requests("/private"), 0);

    assert_eq!(cloned.fetch(&server.url("/ok")).unwrap().status, 200);
    assert_eq!(fetcher.fetch(&server.url("/ok")).unwrap().status, 200);
    assert_eq!(
        server.accept_count(),
        1,
        "cloned fetcher shares connection pool with original"
    );
}

#[test]
fn hook_applies_even_with_allow_all_egress_policy_for_loopback_hostnames() {
    // With EgressPolicy::AllowAll the fixed host check opens up, so extra hooks
    // become the tightening layer on loopback URLs too (still no public connect).
    let server = spawn_fixture_server(|_| FixtureReply::ok("ok"));
    let mut fetcher = HttpFetcher::new(EgressPolicy::AllowAll)
        .with_extra_policy_hook(|ctx: &PolicyCheckContext<'_>| ctx.path != "/deny");
    fetcher.timeout_ms = 2000;
    let err = fetcher.fetch(&server.url("/deny")).unwrap_err();
    assert!(err.contains("fetch_policy_hook_blocked"), "{err}");
    assert_eq!(server.path_requests("/deny"), 0);
    assert!(fetcher.fetch(&server.url("/allow")).is_ok());
}

#[test]
fn redirect_loop_is_still_capped_before_excess_hook_hops() {
    let server = spawn_fixture_server(|_| FixtureReply::redirect("/loop"));
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_c = Arc::clone(&calls);
    let mut fetcher =
        HttpFetcher::default().with_extra_policy_hook(move |_: &PolicyCheckContext<'_>| {
            calls_c.fetch_add(1, Ordering::SeqCst);
            true
        });
    fetcher.max_redirects = 2;
    let err = fetcher.fetch(&server.url("/loop")).unwrap_err();
    assert!(err.contains("too_many_redirects"), "{err}");
    assert!(calls.load(Ordering::SeqCst) <= 4);
    assert_eq!(server.path_requests("/loop"), 3);
}
