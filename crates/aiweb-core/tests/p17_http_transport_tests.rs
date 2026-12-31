//! P17-01 integration tests: bounded RFC 6265 cookie jar, HTTP/1.1 keep-alive pool,
//! response framing hardening, wall-clock deadline, and egress/HTTPS invariants.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use aiweb_core::cookie_jar::{
    lock_cookie_jar, CookieJar, MAX_COOKIES_PER_DOMAIN, MAX_COOKIE_VALUE_LEN,
};
use aiweb_core::http_client::{EgressPolicy, HttpFetcher, PageFetcher};
use aiweb_core::url::Url;

struct Reply {
    bytes: Vec<u8>,
    close: bool,
}

impl Reply {
    fn ok_text(body: &str, extra_headers: &str, close: bool) -> Self {
        let conn = if close {
            "Connection: close\r\n"
        } else {
            "Connection: keep-alive\r\n"
        };
        let raw = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n{extra_headers}{conn}Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        Self {
            bytes: raw.into_bytes(),
            close,
        }
    }

    fn raw(raw: impl Into<Vec<u8>>, close: bool) -> Self {
        Self {
            bytes: raw.into(),
            close,
        }
    }
}

struct TestServer {
    port: u16,
    accepts: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    acceptor: Option<JoinHandle<()>>,
}

impl TestServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(&str, &str, usize, usize) -> Reply + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let accepts = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let accepts_t = Arc::clone(&accepts);
        let requests_t = Arc::clone(&requests);
        let stop_t = Arc::clone(&stop);
        let handler = Arc::new(handler);
        let acceptor = thread::spawn(move || {
            let mut next_conn_id = 0usize;
            while !stop_t.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        next_conn_id += 1;
                        accepts_t.fetch_add(1, Ordering::SeqCst);
                        let handler = Arc::clone(&handler);
                        let requests_c = Arc::clone(&requests_t);
                        thread::spawn(move || {
                            handle_conn(stream, next_conn_id, &requests_c, &handler)
                        });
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
            requests,
            stop,
            acceptor: Some(acceptor),
        }
    }

    fn url(&self, host: &str, path: &str) -> Url {
        Url::parse(&format!("http://{host}:{}{path}", self.port)).unwrap()
    }

    fn accepts(&self) -> usize {
        self.accepts.load(Ordering::SeqCst)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.acceptor.take() {
            let _ = h.join();
        }
    }
}

fn handle_conn<F>(
    mut stream: TcpStream,
    conn_id: usize,
    requests: &Arc<Mutex<Vec<String>>>,
    handler: &Arc<F>,
) where
    F: Fn(&str, &str, usize, usize) -> Reply + Send + Sync + 'static,
{
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_nonblocking(false);
    let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
    for req_idx in 0..usize::MAX {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let target = line.split_whitespace().nth(1).unwrap_or("/").to_string();
        let mut raw = line;
        loop {
            let mut hline = String::new();
            match reader.read_line(&mut hline) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            if hline == "\r\n" || hline == "\n" || hline.is_empty() {
                break;
            }
            raw.push_str(&hline);
        }
        requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(raw.clone());
        let reply = handler(&target, &raw, conn_id, req_idx);
        if !reply.bytes.is_empty()
            && (stream.write_all(&reply.bytes).is_err() || stream.flush().is_err())
        {
            return;
        }
        if reply.close {
            return;
        }
    }
}

fn now_ms() -> u64 {
    1_700_000_000_000
}

fn header_value_of<'a>(raw: &'a str, name: &str) -> Option<&'a str> {
    raw.lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
}

#[test]
fn cookie_host_only_not_sent_to_subdomain() {
    let mut jar = CookieJar::new();
    assert!(jar.store_from_header("sid=abc; Path=/", "example.com", "/", now_ms()));
    assert_eq!(
        jar.cookie_header("example.com", "/", false, now_ms()),
        Some("sid=abc".into())
    );
    assert_eq!(
        jar.cookie_header("sub.example.com", "/", false, now_ms()),
        None
    );
    assert_eq!(
        jar.cookie_header("EXAMPLE.COM.", "/", false, now_ms()),
        Some("sid=abc".into())
    );
}

#[test]
fn cookie_domain_matches_subdomains_but_rejects_non_dot_suffix() {
    let mut jar = CookieJar::new();
    assert!(jar.store_from_header("d=1; Domain=example.com", "www.example.com", "/", now_ms()));
    assert_eq!(
        jar.cookie_header("sub.example.com", "/", false, now_ms()),
        Some("d=1".into())
    );
    assert_eq!(
        jar.cookie_header("example.com", "/", false, now_ms()),
        Some("d=1".into())
    );
    assert_eq!(
        jar.cookie_header("notexample.com", "/", false, now_ms()),
        None
    );
    assert_eq!(
        jar.cookie_header("evilnotexample.com", "/", false, now_ms()),
        None
    );
}

#[test]
fn cookie_domain_attribute_must_match_origin_host() {
    for origin in [
        "notexample.com",
        "evilnotexample.com",
        "other.org",
        "sub.example.com.evil.com",
    ] {
        let mut jar = CookieJar::new();
        assert!(
            !jar.store_from_header("d=1; Domain=example.com", origin, "/", now_ms()),
            "origin {origin} must not be allowed to set Domain=example.com"
        );
        assert_eq!(jar.cookie_header("example.com", "/", false, now_ms()), None);
        assert_eq!(jar.len(), 0);
    }
}

#[test]
fn cookie_wide_public_suffix_heuristic_without_psl() {
    let mut jar = CookieJar::new();
    assert!(!jar.store_from_header("a=1; Domain=.com", "example.com", "/", now_ms()));
    assert!(!jar.store_from_header("a=1; Domain=co.uk", "shop.co.uk", "/", now_ms()));
    assert!(jar.store_from_header(
        "a=1; Domain=example.co.uk",
        "shop.example.co.uk",
        "/",
        now_ms()
    ));
}

#[test]
fn cookie_path_boundary_foo_not_foobar_and_default_path() {
    let mut jar = CookieJar::new();
    assert!(jar.store_from_header("p=1; Path=/foo", "example.com", "/set", now_ms()));
    assert_eq!(
        jar.cookie_header("example.com", "/foo", false, now_ms()),
        Some("p=1".into())
    );
    assert_eq!(
        jar.cookie_header("example.com", "/foo/bar", false, now_ms()),
        Some("p=1".into())
    );
    assert_eq!(
        jar.cookie_header("example.com", "/foo/", false, now_ms()),
        Some("p=1".into())
    );
    assert_eq!(
        jar.cookie_header("example.com", "/foobar", false, now_ms()),
        None
    );
    assert_eq!(jar.cookie_header("example.com", "/", false, now_ms()), None);

    assert!(jar.store_from_header("d=1", "example.com", "/a/b/set", now_ms()));
    assert_eq!(
        jar.cookie_header("example.com", "/a", false, now_ms()),
        None
    );
    assert_eq!(
        jar.cookie_header("example.com", "/a/b", false, now_ms()),
        Some("d=1".into())
    );
    assert_eq!(
        jar.cookie_header("example.com", "/a/b/c", false, now_ms()),
        Some("d=1".into())
    );
    assert_eq!(
        jar.cookie_header("example.com", "/ab", false, now_ms()),
        None
    );
}

#[test]
fn cookie_secure_stored_never_sent_over_plaintext_fetcher() {
    let server = TestServer::start(|_t, raw, _c, _i| {
        if raw.starts_with("GET /set ") {
            Reply::ok_text("ok", "Set-Cookie: sec=topsecret; Path=/; Secure\r\n", false)
        } else {
            let c = header_value_of(raw, "cookie")
                .unwrap_or("<none>")
                .to_string();
            Reply::ok_text(&c, "", false)
        }
    });
    let fetcher = HttpFetcher::default();
    fetcher.fetch(&server.url("127.0.0.1", "/set")).unwrap();
    {
        let shared_jar = fetcher.cookie_jar();
        let jar = lock_cookie_jar(&shared_jar);
        assert_eq!(jar.len(), 1, "Secure cookie must still be stored in jar");
        assert_eq!(jar.cookie_header("127.0.0.1", "/", false, now_ms()), None);
        assert_eq!(
            jar.cookie_header("127.0.0.1", "/", true, now_ms()),
            Some("sec=topsecret".into())
        );
    }
    let resp = fetcher.fetch(&server.url("127.0.0.1", "/echo")).unwrap();
    assert_eq!(resp.body_text(), "<none>");
}

#[test]
fn cookie_max_age_precedence_and_expiry_eviction() {
    let base = now_ms();
    let mut jar = CookieJar::new();
    // Max-Age=60 wins over Expires in 1994 (past).
    assert!(jar.store_from_header(
        "a=1; Max-Age=60; Expires=Sun, 06 Nov 1994 08:49:37 GMT; Path=/",
        "example.com",
        "/",
        base
    ));
    assert_eq!(
        jar.cookie_header("example.com", "/", false, base + 30_000),
        Some("a=1".into())
    );
    assert_eq!(
        jar.cookie_header("example.com", "/", false, base + 61_000),
        None
    );

    // Max-Age=0 wins over future Expires and deletes an existing cookie.
    assert!(jar.store_from_header("a=2; Path=/", "example.com", "/", base));
    assert!(jar.store_from_header(
        "a=3; Max-Age=0; Expires=Wed, 21 Oct 2099 07:28:00 GMT; Path=/",
        "example.com",
        "/",
        base
    ));
    assert_eq!(
        jar.cookie_header("example.com", "/", false, base + 1000),
        None
    );
    assert_eq!(jar.len(), 0);

    // Expires in future without Max-Age works; negative Max-Age expires.
    assert!(jar.store_from_header(
        "b=1; Expires=Wed, 21 Oct 2099 07:28:00 GMT",
        "example.com",
        "/",
        base
    ));
    assert!(jar.cookie_header("example.com", "/", false, base).is_some());
    assert!(jar.store_from_header("b=2; Max-Age=-5", "example.com", "/", base + 100));
    assert_eq!(jar.len(), 0);
}

#[test]
fn cookie_value_and_count_caps_bound_memory() {
    let mut jar = CookieJar::new();
    let oversized = "x".repeat(MAX_COOKIE_VALUE_LEN + 1);
    assert!(!jar.store_from_header(&format!("big={oversized}"), "example.com", "/", now_ms()));
    assert!(!jar.store_from_header("bad=a\r\nInjected: 1", "example.com", "/", now_ms()));
    assert!(!jar.store_from_header("bad name=1", "example.com", "/", now_ms()));
    assert_eq!(jar.len(), 0);

    for i in 0..(MAX_COOKIES_PER_DOMAIN + 15) {
        assert!(jar.store_from_header(&format!("k{i}=v"), "example.com", "/", now_ms()));
    }
    assert_eq!(jar.len(), MAX_COOKIES_PER_DOMAIN);
}

#[test]
fn cookie_jar_poisoned_mutex_recovers_in_http_fetcher() {
    let shared = CookieJar::shared();
    let handle = {
        let shared = Arc::clone(&shared);
        thread::spawn(move || {
            let _guard = shared.lock().unwrap();
            panic!("intentionally poison cookie mutex for test");
        })
    };
    assert!(handle.join().is_err());
    assert!(
        shared.lock().is_err(),
        "mutex must be poisoned before recovery test"
    );

    let server = TestServer::start(|_t, raw, _c, _i| {
        let c = header_value_of(raw, "cookie").unwrap_or("").to_string();
        let set = if c.is_empty() {
            "Set-Cookie: recovered=yes; Path=/\r\n"
        } else {
            ""
        };
        Reply::ok_text(&format!("cookie={c}"), set, false)
    });
    let fetcher = HttpFetcher::with_shared_cookie_jar(Arc::clone(&shared));
    fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap();
    let resp = fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap();
    assert_eq!(resp.body_text(), "cookie=recovered=yes");
}

#[test]
fn keep_alive_twenty_consecutive_gets_accept_at_most_three() {
    let server = TestServer::start(|_t, _raw, _c, _i| Reply::ok_text("hello", "", false));
    let fetcher = HttpFetcher::default();
    for _ in 0..20 {
        let r = fetcher.fetch(&server.url("127.0.0.1", "/page")).unwrap();
        assert_eq!(r.body_text(), "hello");
    }
    assert_eq!(server.requests.lock().unwrap().len(), 20);
    println!("P17_20_GET_ACCEPTS={}", server.accepts());
    assert!(
        server.accepts() <= 3,
        "20 GETs on same origin must reuse pooled connections, accepts={}",
        server.accepts()
    );
}

#[test]
fn connection_close_token_case_and_comma_parsed_not_pooled() {
    let server = TestServer::start(|_t, _raw, _c, _i| {
        Reply::raw(
            b"HTTP/1.1 200 OK\r\nConnection: upgrade, CLOSE\r\nContent-Length: 2\r\n\r\nok"
                .to_vec(),
            false,
        )
    });
    let fetcher = HttpFetcher::default();
    for _ in 0..4 {
        assert_eq!(
            fetcher
                .fetch(&server.url("127.0.0.1", "/"))
                .unwrap()
                .body_text(),
            "ok"
        );
    }
    assert_eq!(
        server.accepts(),
        4,
        "Connection: close token response must not be pooled"
    );
}

#[test]
fn eof_delimited_body_read_and_never_pooled() {
    let server = TestServer::start(|_t, _raw, _c, _i| {
        Reply::raw(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\neof-body-ok".to_vec(),
            true,
        )
    });
    let fetcher = HttpFetcher::default();
    for _ in 0..3 {
        let r = fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap();
        assert_eq!(r.body_text(), "eof-body-ok");
    }
    assert_eq!(
        server.accepts(),
        3,
        "EOF-framed sockets must not enter the idle pool"
    );
}

#[test]
fn idle_timeout_evicts_pooled_connection() {
    let server = TestServer::start(|_t, _raw, _c, _i| Reply::ok_text("ok", "", false));
    let mut fetcher = HttpFetcher::default();
    fetcher.pool_idle_timeout_ms = 80;
    fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap();
    thread::sleep(Duration::from_millis(150));
    fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap();
    assert_eq!(
        server.accepts(),
        2,
        "idle connection past idle timeout must not be reused"
    );
}

#[test]
fn max_idle_per_origin_cap_respected_under_concurrency() {
    let mut fetcher = HttpFetcher::default();
    fetcher.max_idle_per_origin = 2;
    let fetcher = Arc::new(fetcher);
    // Handler rendezvous-blocks all 6 concurrent requests so all 6 sockets finish
    // responses before client threads return to the pool.
    let barrier2 = Arc::new(Barrier::new(6));
    let b2 = Arc::clone(&barrier2);
    let rendezvous_server = TestServer::start(move |_t, _raw, _c, _i| {
        b2.wait();
        Reply::ok_text("ok", "", false)
    });
    let handles: Vec<_> = (0..6)
        .map(|_| {
            let f = Arc::clone(&fetcher);
            let u = rendezvous_server.url("127.0.0.1", "/");
            thread::spawn(move || f.fetch(&u).unwrap().status)
        })
        .collect();
    for h in handles {
        assert_eq!(h.join().unwrap(), 200);
    }
    assert_eq!(fetcher.pooled_idle_connections(), 2);
}

#[test]
fn stale_pooled_connection_retries_once_before_response_bytes() {
    let server = TestServer::start(|_t, _raw, conn_id, req_idx| {
        if conn_id == 1 && req_idx == 0 {
            Reply::ok_text("seed", "", false)
        } else if conn_id == 1 {
            // Read second request on the pooled socket then close without any response byte.
            Reply::raw(Vec::new(), true)
        } else {
            Reply::ok_text("fresh-after-stale", "", false)
        }
    });
    let fetcher = HttpFetcher::default();
    assert_eq!(
        fetcher
            .fetch(&server.url("127.0.0.1", "/"))
            .unwrap()
            .body_text(),
        "seed"
    );
    let resp = fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap();
    assert_eq!(resp.body_text(), "fresh-after-stale");
    assert_eq!(server.accepts(), 2);
    assert_eq!(server.requests.lock().unwrap().len(), 3);
}

#[test]
fn stale_retry_never_exceeds_one_and_stops_on_budget() {
    let server = TestServer::start(|_t, _raw, conn_id, req_idx| {
        if conn_id == 1 && req_idx == 0 {
            Reply::ok_text("seed", "", false)
        } else {
            Reply::raw(Vec::new(), true)
        }
    });
    let mut fetcher = HttpFetcher::default();
    fetcher.timeout_ms = 600;
    assert_eq!(
        fetcher
            .fetch(&server.url("127.0.0.1", "/"))
            .unwrap()
            .body_text(),
        "seed"
    );
    let err = fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(
        server.accepts(),
        2,
        "stale pooled failure must retry on at most 1 fresh connection, got accepts={}",
        server.accepts()
    );
}

#[test]
fn no_retry_after_partial_response_bytes_received() {
    let server = TestServer::start(|_t, _raw, conn_id, req_idx| {
        if conn_id == 1 && req_idx == 0 {
            Reply::ok_text("seed", "", false)
        } else {
            Reply::raw(
                b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nab".to_vec(),
                true,
            )
        }
    });
    let fetcher = HttpFetcher::default();
    fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap();
    let err = fetcher.fetch(&server.url("127.0.0.1", "/")).unwrap_err();
    assert!(err.contains("body_truncated"), "unexpected error: {err}");
    assert_eq!(
        server.accepts(),
        1,
        "must never retry once response bytes arrived"
    );
}

#[test]
fn multiple_or_comma_content_length_rejected() {
    for raw_resp in [
        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
        "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 3\r\nConnection: close\r\n\r\nok",
        "HTTP/1.1 200 OK\r\nContent-Length: 2, 2\r\nConnection: close\r\n\r\nok",
    ] {
        let raw_resp = raw_resp.to_string();
        let server = TestServer::start(move |_t, _raw, _c, _i| Reply::raw(raw_resp.clone(), true));
        let err = HttpFetcher::default()
            .fetch(&server.url("127.0.0.1", "/"))
            .unwrap_err();
        assert!(err.contains("invalid_http_response"), "error was: {err}");
    }
}

#[test]
fn te_and_cl_together_rejected_never_te_or_cl_preference() {
    let server = TestServer::start(|_t, _raw, _c, _i| {
        Reply::raw(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 4\r\nConnection: close\r\n\r\n4\r\nWiki\r\n0\r\n\r\n".to_vec(),
            true,
        )
    });
    let err = HttpFetcher::default()
        .fetch(&server.url("127.0.0.1", "/"))
        .unwrap_err();
    assert!(
        err.contains("invalid_http_response"),
        "TE+CL error was: {err}"
    );
}

#[test]
fn chunked_keep_alive_reusable_when_cleanly_framed() {
    let server = TestServer::start(|_t, _raw, _c, _i| {
        Reply::raw(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n"
                .to_vec(),
            false,
        )
    });
    let fetcher = HttpFetcher::default();
    for _ in 0..5 {
        assert_eq!(
            fetcher
                .fetch(&server.url("127.0.0.1", "/"))
                .unwrap()
                .body_text(),
            "hello"
        );
    }
    assert_eq!(server.accepts(), 1, "clean chunked responses may be pooled");
}

#[test]
fn total_wall_clock_deadline_bounds_slow_drip_body() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let hdr = b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: keep-alive\r\n\r\n";
            if stream.write_all(hdr).is_err() {
                return;
            }
            for _ in 0..100 {
                if stream.write_all(b"x").is_err() || stream.flush().is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
        }
    });
    let mut fetcher = HttpFetcher::default();
    fetcher.timeout_ms = 150;
    let t0 = Instant::now();
    let err = fetcher
        .fetch(&Url::parse(&format!("http://127.0.0.1:{port}/drip")).unwrap())
        .unwrap_err();
    let elapsed = t0.elapsed();
    assert!(!err.is_empty());
    assert!(
        elapsed < Duration::from_millis(800),
        "total deadline not enforced: {elapsed:?}"
    );
    server.join().unwrap();
}

#[test]
fn https_egress_and_redirect_error_strings_preserved() {
    let https_err = HttpFetcher::default()
        .fetch(&Url::parse("https://127.0.0.1:1/").unwrap())
        .unwrap_err();
    assert_eq!(https_err, "https_tls_unsupported_pure_std");

    let egress_err = HttpFetcher::default()
        .fetch(&Url::parse("http://example.com/").unwrap())
        .unwrap_err();
    assert!(
        egress_err.contains("egress_blocked"),
        "egress error: {egress_err}"
    );
    assert_eq!(
        EgressPolicy::default(),
        EgressPolicy::LoopbackOnly,
        "default policy stays loopback-only"
    );

    let server = TestServer::start(|target, _raw, _c, _i| {
        match target {
        "/loop" => Reply::raw(
            b"HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            true,
        ),
        "/redir-https" => Reply::raw(
            b"HTTP/1.1 302 Found\r\nLocation: https://127.0.0.1:1/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            true,
        ),
        "/redir-public" => Reply::raw(
            b"HTTP/1.1 302 Found\r\nLocation: http://example.com/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            true,
        ),
        _ => Reply::ok_text("ok", "", true),
    }
    });
    let loop_err = HttpFetcher::default()
        .fetch(&server.url("127.0.0.1", "/loop"))
        .unwrap_err();
    assert_eq!(loop_err, "too_many_redirects: exceeded max_redirects 5");
    let rh_err = HttpFetcher::default()
        .fetch(&server.url("127.0.0.1", "/redir-https"))
        .unwrap_err();
    assert_eq!(rh_err, "https_tls_unsupported_pure_std");
    let rp_err = HttpFetcher::default()
        .fetch(&server.url("127.0.0.1", "/redir-public"))
        .unwrap_err();
    assert!(
        rp_err.contains("egress_blocked"),
        "redirect egress error: {rp_err}"
    );
}

#[test]
fn cross_origin_redirect_does_not_leak_host_only_cookie() {
    let server_b = TestServer::start(|_t, raw, _c, _i| {
        let c = header_value_of(raw, "cookie")
            .unwrap_or("<none>")
            .to_string();
        Reply::ok_text(&c, "", true)
    });
    let port_b = server_b.port;
    let server_a = TestServer::start(move |target, _raw, _c, _i| {
        match target {
        "/go" => Reply::raw(
            format!("HTTP/1.1 302 Found\r\nSet-Cookie: ha=secret; Path=/\r\nLocation: http://127.0.0.1:{port_b}/land\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes(),
            true,
        ),
        _ => Reply::ok_text("fallback", "", true),
    }
    });
    let fetcher = HttpFetcher::default();
    let landing = fetcher.fetch(&server_a.url("localhost", "/go")).unwrap();
    assert_eq!(
        landing.body_text(),
        "<none>",
        "host-only cookie for localhost leaked to 127.0.0.1"
    );

    // Same-domain redirect still carries the cookie.
    let server_c = TestServer::start(|target, raw, _c, _i| {
        if target == "/setredir" {
            Reply::raw(
                b"HTTP/1.1 302 Found\r\nSet-Cookie: same=yes; Path=/\r\nLocation: /land\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                true,
            )
        } else {
            let c = header_value_of(raw, "cookie")
                .unwrap_or("<none>")
                .to_string();
            Reply::ok_text(&c, "", true)
        }
    });
    let landed = fetcher
        .fetch(&server_c.url("127.0.0.1", "/setredir"))
        .unwrap();
    assert_eq!(landed.body_text(), "same=yes");
}

#[test]
fn multiple_set_cookie_headers_all_stored_and_sent() {
    let server = TestServer::start(|target, raw, _c, _i| {
        if target == "/set" {
            Reply::raw(
                b"HTTP/1.1 200 OK\r\nSet-Cookie: one=1; Path=/\r\nSet-Cookie: two=2; Path=/foo\r\nContent-Length: 2\r\nConnection: keep-alive\r\n\r\nok".to_vec(),
                false,
            )
        } else {
            let c = header_value_of(raw, "cookie").unwrap_or("").to_string();
            Reply::ok_text(&c, "", false)
        }
    });
    let fetcher = HttpFetcher::default();
    fetcher.fetch(&server.url("127.0.0.1", "/set")).unwrap();
    let at_root = fetcher
        .fetch(&server.url("127.0.0.1", "/other"))
        .unwrap()
        .body_text();
    assert_eq!(at_root, "one=1");
    let at_foo = fetcher
        .fetch(&server.url("127.0.0.1", "/foo/sub"))
        .unwrap()
        .body_text();
    assert!(
        at_foo.contains("one=1") && at_foo.contains("two=2"),
        "got {at_foo}"
    );
}
