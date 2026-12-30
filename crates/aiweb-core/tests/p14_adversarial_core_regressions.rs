//! P14 adversarial core regressions: URL/HTTP protocol boundaries, file UNC decoding,
//! response control-character injection, find matching bounds and session state.
//! All socket tests bind loopback `127.0.0.1` only; no public internet traffic.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use aiweb_core::browser::BrowserSession;
use aiweb_core::http_client::{EgressPolicy, HttpFetcher, PageFetcher};
use aiweb_core::url::Url;

fn read_http_request(stream: &mut TcpStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut raw = Vec::new();
    let mut buf = [0u8; 2048];
    while raw.len() < 32 * 1024 {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
}

#[test]
fn http_request_target_crlf_injection_rejected_before_socket() {
    // Attack vector: Url fields are public, so a caller can bypass Url::parse by mutating
    // `path` or `query` after parsing and inject CRLF headers / smuggled requests into
    // an HTTP/1.1 request line. It must be refused before any socket connect.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let captured = Arc::new(Mutex::new(Vec::<String>::new()));
    let cap_thread = Arc::clone(&captured);
    let handle = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(600);
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let req = read_http_request(&mut stream);
                    cap_thread.lock().unwrap().push(req);
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    );
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });

    let mut injected_query = Url::parse(&format!("http://127.0.0.1:{port}/safe")).unwrap();
    injected_query.query =
        Some("x=1 HTTP/1.1\r\nHost: attacker.invalid\r\nX-Smuggled: 1\r\n\r\n".into());
    let err_q = HttpFetcher::default().fetch(&injected_query).unwrap_err();
    assert!(
        err_q.contains("http_request_unsafe_characters"),
        "unexpected query injection error: {err_q}"
    );

    let mut injected_path = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
    injected_path.path = "/ok\r\nX-Injected: yes".to_string();
    let err_p = HttpFetcher::default().fetch(&injected_path).unwrap_err();
    assert!(
        err_p.contains("http_request_unsafe_characters"),
        "unexpected path injection error: {err_p}"
    );

    handle.join().unwrap();
    assert!(
        captured.lock().unwrap().is_empty(),
        "attacker socket must never receive a connection for CRLF-injected URL"
    );
}

#[test]
fn http_response_bare_cr_in_header_rejected_not_stored_in_cookies() {
    // Attack vector: a malicious loopback response injects a bare CR inside Set-Cookie.
    // If accepted, the control character is stored in the cookie jar and reflected into
    // subsequent outbound request headers (request header smuggling / line confusion).
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut seen = 0usize;
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    seen += 1;
                    let _ = read_http_request(&mut stream);
                    let resp = if seen == 1 {
                        b"HTTP/1.1 200 OK\r\nSet-Cookie: evil=a\rX-Foo: smuggled\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".as_slice()
                    } else {
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                            .as_slice()
                    };
                    let _ = stream.write_all(resp);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
        seen
    });

    let fetcher = HttpFetcher::default();
    let u1 = Url::parse(&format!("http://127.0.0.1:{port}/set")).unwrap();
    let res1 = fetcher.fetch(&u1);
    let err1 = res1.expect_err("bare CR inside response header line must be rejected");
    assert!(
        err1.contains("header_line_contains_forbidden_control_characters"),
        "unexpected error: {err1}"
    );
    handle.join().unwrap();
}

#[test]
fn file_percent_encoded_double_slash_unc_and_backslash_rejected() {
    // Attack vector: `file:///%2F` decodes to `//`, a Windows UNC root, bypassing the
    // `authority` check that forbids non-localhost remote hosts. Encoded backslashes and
    // NUL bytes must also be refused before filesystem access.
    let fetcher = HttpFetcher::default();
    for input in [
        "file:///%2F",
        "file:///tmp/p14%5Cescape",
        "file:///tmp/p14%00nul",
    ] {
        let u = Url::parse(input).expect("Url parser accepts percent-encoded octets");
        let err = fetcher.fetch(&u).unwrap_err();
        assert!(
            err.contains("file_path_unc_or_control_not_allowed"),
            "{input}: unexpected error {err}"
        );
    }
}

#[test]
fn file_fetcher_direct_url_host_cannot_impersonate_remote_authority() {
    let fetcher = HttpFetcher::default();
    let u = Url {
        scheme: "file".to_string(),
        host: "remote-server.invalid".to_string(),
        port: None,
        path: "/nonexistent-p14-file".to_string(),
        query: None,
        fragment: None,
    };
    let err = fetcher.fetch(&u).unwrap_err();
    assert!(
        err.contains("file_remote_host_not_allowed") || err.contains("file_path_unc"),
        "unexpected error: {err}"
    );
}

#[test]
fn https_and_public_http_redirects_refused_before_socket_and_loopback_only() {
    // Contract lock: default EgressPolicy is LoopbackOnly, https:// (any casing) is
    // refused pre-socket, and redirect hops cannot escape loopback or downgrade https.
    let fetcher = HttpFetcher::default();
    assert_eq!(fetcher.policy, EgressPolicy::LoopbackOnly);
    for raw in [
        "https://127.0.0.1:443/",
        "HTTPS://LOCALHOST:443/x",
        "hTtPs://[::1]/",
    ] {
        let u = Url::parse(raw).unwrap();
        assert_eq!(
            fetcher.fetch(&u).unwrap_err(),
            "https_tls_unsupported_pure_std",
            "{raw}"
        );
    }

    for bad in [
        "http://127.0.0.1@public.example/",
        "http://public.example@127.0.0.1/",
        "http://127.0.0.1:0/",
        "http://127.0.0.1:65536/",
        "http://127.0.0.1:-1/",
        "http://127.0.0.1:/",
        "http://127.0.0.1:1:2/",
        "http://127.0.0.1:80/\r\nX: y",
        "file://remotehost/share/a",
    ] {
        assert!(Url::parse(bad).is_err(), "must reject {bad:?}");
    }
}

#[test]
fn find_in_page_partial_lowercase_expansion_and_long_query_safe() {
    let html = format!(
        "<html><body><p>{}</p><p>İstanbul</p></body></html>",
        "a".repeat(12000)
    );
    let s = BrowserSession::with_fetcher(
        "p14-find",
        900.0,
        Box::new(move |u: &Url| {
            Ok(aiweb_core::http_client::FetchResponse {
                final_url: u.to_url_string(),
                status: 200,
                reason: "OK".into(),
                headers: vec![("content-type".into(), "text/html".into())],
                body: html.clone().into_bytes(),
            })
        }),
        "http://127.0.0.1:8080/find",
    )
    .unwrap();

    // 'İ' lowercases to 'i' + combining dot (2 chars); single 'i' must not match half.
    assert!(s.find_in_page("i").is_empty());
    assert_eq!(s.find_in_page("İ").len(), 1);

    // Long near-miss query: non-overlapping substring search must not allocate a new
    // String + lowercase Vec per candidate character (quadratic heap churn).
    let long_q = format!("{}b", "a".repeat(5999));
    let start = Instant::now();
    let matches = s.find_in_page(&long_q);
    let elapsed = start.elapsed();
    assert!(matches.is_empty());
    assert!(
        elapsed < Duration::from_secs(2),
        "find_in_page near-miss took too long (quadratic allocations): {elapsed:?}"
    );
}

#[test]
fn browser_session_extreme_zoom_coordinates_and_about_failures_keep_invariants() {
    let mut s = BrowserSession::new("p14-core-inv", 800.0).unwrap();
    for z in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, 999.0] {
        s.set_zoom(z);
        assert!(s.zoom().is_finite() && (0.25..=5.0).contains(&s.zoom()));
    }
    for _ in 0..30 {
        s.zoom_in();
    }
    assert_eq!(s.zoom(), 5.0);
    for _ in 0..30 {
        s.zoom_out();
    }
    assert_eq!(s.zoom(), 0.25);

    for (x, y) in [
        (f32::NAN, 0.0),
        (0.0, f32::NAN),
        (f32::INFINITY, f32::INFINITY),
        (f32::NEG_INFINITY, -1.0),
        (i32::MIN as f32, i32::MIN as f32),
        (i32::MAX as f32, i32::MAX as f32),
    ] {
        assert!(s.link_at(x, y).is_none());
    }

    let url_before = s.current_url().to_string();
    let back_before = s.back_count();
    for bad in [
        "about:unknown-xyz",
        "about:searchjunk",
        "javascript:alert(1)",
    ] {
        assert!(s.navigate(bad).is_err(), "{bad}");
        assert_eq!(s.current_url(), url_before);
        assert_eq!(s.back_count(), back_before);
    }
}
