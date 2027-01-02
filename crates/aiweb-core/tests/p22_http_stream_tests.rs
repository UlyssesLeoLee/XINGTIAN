//! Integration tests for custom-header `HttpFetcher` requests and progressive body streams.
//! Pure `std` loopback servers only; every server thread sets socket timeouts and is joined.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use aiweb_core::http_client::{HttpFetcher, PageFetcher};
use aiweb_core::http_stream::FetchRequest;
use aiweb_core::url::Url;

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl RecordedRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn count_header(&self, name: &str) -> usize {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .count()
    }
}

fn accept_with_timeout(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).unwrap();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                let _ = stream.set_nodelay(true);
                return stream;
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(e) => panic!("accept failed: {e}"),
        }
    }
    panic!("timed out waiting for TCP accept");
}

fn read_request(reader: &mut BufReader<TcpStream>) -> Option<RecordedRequest> {
    let mut first = String::new();
    match reader.read_line(&mut first) {
        Ok(0) => return None,
        Ok(_) => {}
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::ConnectionReset
            ) =>
        {
            return None;
        }
        Err(e) => panic!("server failed reading request line: {e}"),
    }
    let mut parts = first.trim_end_matches(['\r', '\n']).splitn(3, ' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        let (name, value) = trimmed.split_once(':').expect("header colon");
        headers.push((name.to_string(), value.trim().to_string()));
    }
    let content_length = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body).unwrap();
    }
    Some(RecordedRequest {
        method,
        target,
        headers,
        body,
    })
}

fn url_for(port: u16, path: &str) -> Url {
    Url::parse(&format!("http://127.0.0.1:{port}{path}")).unwrap()
}

#[test]
fn nextjs_rsc_redirect_open_stream_and_fetch_with() {
    for use_stream in [true, false] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::<RecordedRequest>::new()));
        let seen_server = Arc::clone(&seen);
        let flight: Vec<u8> =
            b"0:{\"a\":1}\n1:I[\"./AboutPage\",[\"about\"]]\n2:TL5,[\"_rsc\"]\n".repeat(25);
        let expected_body = flight.clone();
        let server_body = expected_body.clone();

        let handle = thread::spawn(move || {
            for _ in 0..2 {
                let stream = accept_with_timeout(&listener);
                let mut reader = BufReader::new(stream);
                let req = read_request(&mut reader).expect("request on redirect chain");
                let is_redirect = req.target.starts_with("/next");
                seen_server.lock().unwrap().push(req);
                let resp = if is_redirect {
                    b"HTTP/1.1 307 Temporary Redirect\r\nLocation: /about?_rsc=abc\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
                } else {
                    let mut r = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/x-component\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        server_body.len()
                    )
                    .into_bytes();
                    r.extend_from_slice(&server_body);
                    r
                };
                reader.get_mut().write_all(&resp).unwrap();
            }
        });

        let fetcher = HttpFetcher::default();
        let url = url_for(port, "/next");
        let req = FetchRequest::new("GET")
            .with_header("RSC", "1")
            .with_header("Next-Router-State-Tree", "%5B%5D");
        if use_stream {
            let stream = fetcher.open_stream(&url, &req).unwrap();
            assert_eq!(stream.status(), 200);
            assert_eq!(stream.header("content-type"), Some("text/x-component"));
            assert_eq!(stream.header("Content-Type"), Some("text/x-component"));
            assert!(stream.final_url().ends_with("/about?_rsc=abc"));
            let resp = stream.read_all().unwrap();
            assert_eq!(resp.status, 200);
            assert_eq!(resp.body, expected_body);
        } else {
            let resp = fetcher.fetch_with(&url, &req).unwrap();
            assert_eq!(resp.status, 200);
            assert!(resp.final_url.ends_with("/about?_rsc=abc"));
            assert_eq!(resp.header("Content-Type"), Some("text/x-component"));
            assert_eq!(resp.body, expected_body);
        }
        handle.join().unwrap();
        let reqs = seen.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        for r in reqs.iter() {
            assert_eq!(r.header("rsc"), Some("1"));
            assert_eq!(r.header("accept-encoding"), Some("identity"));
        }
        assert_eq!(reqs[0].target, "/next");
        assert_eq!(reqs[1].target, "/about?_rsc=abc");
    }
}

/// Runs a two-part progressive framing server with the deterministic `client_got_first` handshake.
fn run_progressive_handshake(body: Vec<u8>, split_at: usize, chunked: bool) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let client_got_first = Arc::new(AtomicBool::new(false));
    let waited_full_timeout = Arc::new(AtomicBool::new(false));
    let server_sent_second = Arc::new(AtomicBool::new(false));

    let flag_client = Arc::clone(&client_got_first);
    let flag_timeout = Arc::clone(&waited_full_timeout);
    let flag_sent_second = Arc::clone(&server_sent_second);
    let expected_len = body.len();
    let server_body = body.clone();

    let handle = thread::spawn(move || {
        let mut stream = accept_with_timeout(&listener);
        let mut reader = BufReader::new(stream);
        let req = read_request(&mut reader).expect("initial request");
        assert_eq!(req.method, "GET");

        let first_part = &server_body[..split_at];
        let second_part = &server_body[split_at..];
        let mut out = if chunked {
            b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nTransfer-Encoding: chunked\r\nConnection: keep-alive\r\n\r\n".to_vec()
        } else {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {expected_len}\r\nConnection: keep-alive\r\n\r\n"
            )
            .into_bytes()
        };

        if chunked {
            out.extend_from_slice(format!("{:X}\r\n", first_part.len()).as_bytes());
            out.extend_from_slice(first_part);
            out.extend_from_slice(b"\r\n");
        } else {
            out.extend_from_slice(first_part);
        }
        stream = reader.into_inner();
        stream.write_all(&out).unwrap();
        stream.flush().unwrap();

        // Client can only observe chunk/part 1 before we release part 2. If the
        // implementation buffered the whole body, `read_chunk` would block until
        // the 2s timeout below expires and `waited_full_timeout` becomes true.
        let start = Instant::now();
        while !flag_client.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(2));
        }
        if !flag_client.load(Ordering::SeqCst) {
            flag_timeout.store(true, Ordering::SeqCst);
        }

        let mut out2 = Vec::new();
        if chunked {
            if !second_part.is_empty() {
                out2.extend_from_slice(format!("{:X}\r\n", second_part.len()).as_bytes());
                out2.extend_from_slice(second_part);
                out2.extend_from_slice(b"\r\n");
            }
            out2.extend_from_slice(b"0\r\nX-Trailer: done\r\n\r\n");
        } else {
            out2.extend_from_slice(second_part);
        }
        stream.write_all(&out2).unwrap();
        stream.flush().unwrap();
        flag_sent_second.store(true, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(50));
    });

    let mut fetcher = HttpFetcher::default();
    fetcher.timeout_ms = 10_000;
    let url = url_for(port, "/progressive");
    let mut stream = fetcher.open_stream(&url, &FetchRequest::default()).unwrap();
    assert_eq!(stream.status(), 200);
    assert!(stream.reason() == "OK");

    let mut received = Vec::new();
    while received.len() < split_at {
        match stream.read_chunk(64 * 1024).unwrap() {
            Some(bytes) => {
                assert!(!bytes.is_empty());
                assert!(!server_sent_second.load(Ordering::SeqCst));
                received.extend_from_slice(&bytes);
            }
            None => panic!("clean EOF before first part completed"),
        }
    }
    assert_eq!(received, body[..split_at]);
    assert!(!waited_full_timeout.load(Ordering::SeqCst));
    assert!(!server_sent_second.load(Ordering::SeqCst));
    client_got_first.store(true, Ordering::SeqCst);

    while let Some(bytes) = stream.read_chunk(64 * 1024).unwrap() {
        received.extend_from_slice(&bytes);
    }
    assert_eq!(received, body);
    assert!(stream.is_complete());
    assert!(stream.read_chunk(64).unwrap().is_none());
    assert_eq!(fetcher.pooled_idle_connections(), 1);
    handle.join().unwrap();
    assert!(!waited_full_timeout.load(Ordering::SeqCst));
}

#[test]
fn progressive_chunked_delivery_handshake() {
    let body: Vec<u8> = (0..18_000u32).map(|i| (i % 251) as u8).collect();
    run_progressive_handshake(body, 4096, true);
}

#[test]
fn progressive_content_length_delivery_handshake() {
    let body: Vec<u8> = (0..25_000u32).map(|i| (i % 241) as u8).collect();
    run_progressive_handshake(body, 6000, false);
}

#[test]
fn invalid_or_forbidden_request_rejected_before_any_socket() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let url = url_for(port, "/");

    let mut bad_requests = vec![
        FetchRequest::new("GET").with_header("X-Test", "abc\r\nX-Injected: 1"),
        FetchRequest::new("GET").with_header("X-Test", "abc\nX-Injected: 1"),
        FetchRequest::new("GET").with_header("X-Test", "abc\rX: 1"),
        FetchRequest::new("GET").with_header("X-Test", "a\0b"),
        FetchRequest::new("GET").with_header("Bad Header", "ok"),
        FetchRequest::new("GET").with_header("X: Y", "ok"),
        FetchRequest::new("GET").with_header("", "ok"),
        FetchRequest::new("BAD METHOD"),
        FetchRequest::new(""),
    ];
    for forbidden in [
        "Host",
        "Content-Length",
        "Transfer-Encoding",
        "Cookie",
        "Connection",
        "Accept-Encoding",
        "TE",
        "Upgrade",
    ] {
        bad_requests.push(FetchRequest::new("GET").with_header(forbidden, "anything"));
    }
    bad_requests.push(FetchRequest::new("GET").with_header("Accept-Encoding", "gzip"));
    bad_requests.push(FetchRequest::new("GET").with_header("Accept-Encoding", "identity"));

    let fetcher = HttpFetcher::default();
    for req in &bad_requests {
        assert!(
            fetcher.open_stream(&url, req).is_err(),
            "open_stream allowed {req:?}"
        );
        assert!(
            fetcher.fetch_with(&url, req).is_err(),
            "fetch_with allowed {req:?}"
        );
    }
    let host_err = fetcher
        .open_stream(&url, &FetchRequest::new("GET").with_header("Host", "evil"))
        .unwrap_err();
    assert_eq!(host_err, "http_forbidden_request_header: host");

    match listener.accept() {
        Err(e) if e.kind() == ErrorKind::WouldBlock => {}
        other => panic!("expected zero TCP connections, got {other:?}"),
    }
}

#[test]
fn https_refused_exact_error_direct_and_on_redirect() {
    let fetcher = HttpFetcher::default();
    let tls_url = Url::parse("https://127.0.0.1:1/").unwrap();
    let mut req = FetchRequest::new("POST").with_header("X-Custom", "yes");
    req.body = b"payload".to_vec();
    assert_eq!(
        fetcher.open_stream(&tls_url, &req).unwrap_err(),
        "https_tls_unsupported_pure_std"
    );
    assert_eq!(
        fetcher.fetch_with(&tls_url, &req).unwrap_err(),
        "https_tls_unsupported_pure_std"
    );

    // Even public-internet https URLs hit TLS refusal before egress/DNS policy.
    let public_tls = Url::parse("https://example.com/").unwrap();
    assert_eq!(
        fetcher
            .fetch_with(&public_tls, &FetchRequest::default())
            .unwrap_err(),
        "https_tls_unsupported_pure_std"
    );

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let stream = accept_with_timeout(&listener);
        let mut reader = BufReader::new(stream);
        let _ = read_request(&mut reader);
        reader
            .get_mut()
            .write_all(
                b"HTTP/1.1 302 Found\r\nLocation: https://127.0.0.1:1/tls\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
    });
    let start_url = url_for(port, "/start");
    assert_eq!(
        fetcher
            .open_stream(&start_url, &FetchRequest::default())
            .unwrap_err(),
        "https_tls_unsupported_pure_std"
    );
    handle.join().unwrap();
}

#[test]
fn loopback_policy_and_extra_hooks_run_before_connect_and_on_hops() {
    let public_url = Url::parse("http://example.com/").unwrap();
    let fetcher = HttpFetcher::default();
    assert!(fetcher
        .open_stream(&public_url, &FetchRequest::default())
        .unwrap_err()
        .starts_with("egress_blocked_public_internet_disabled"));
    assert!(fetcher
        .fetch_with(&public_url, &FetchRequest::default())
        .unwrap_err()
        .starts_with("egress_blocked_public_internet_disabled"));

    // Hook rejecting initial hop before any socket connect.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let blocked_fetcher = HttpFetcher::default().with_extra_policy_hook(|_| false);
    let u = url_for(port, "/");
    assert!(blocked_fetcher
        .open_stream(&u, &FetchRequest::default())
        .unwrap_err()
        .starts_with("fetch_policy_hook_blocked"));
    assert!(blocked_fetcher
        .fetch_with(&u, &FetchRequest::default())
        .unwrap_err()
        .starts_with("fetch_policy_hook_blocked"));
    assert!(matches!(listener.accept(), Err(e) if e.kind() == ErrorKind::WouldBlock));

    // Hook allowing hop 0 but rejecting redirect hop 1: second hop never hits TCP.
    let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
    let port2 = listener2.local_addr().unwrap().port();
    let hop2_fetcher = HttpFetcher::default().with_extra_policy_hook(|ctx| ctx.redirect_hop == 0);
    let handle = thread::spawn(move || {
        let stream = accept_with_timeout(&listener2);
        let mut reader = BufReader::new(stream);
        let _ = read_request(&mut reader);
        reader
            .get_mut()
            .write_all(
                b"HTTP/1.1 302 Found\r\nLocation: /second\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        listener2.set_nonblocking(true).unwrap();
        thread::sleep(Duration::from_millis(50));
        assert!(matches!(listener2.accept(), Err(e) if e.kind() == ErrorKind::WouldBlock));
    });
    let err = hop2_fetcher
        .fetch_with(&url_for(port2, "/first"), &FetchRequest::default())
        .unwrap_err();
    assert!(
        err.starts_with("fetch_policy_hook_blocked"),
        "unexpected error: {err}"
    );
    handle.join().unwrap();
}

#[test]
fn header_overrides_dedup_and_custom_headers_verbatim() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(None::<RecordedRequest>));
    let seen_srv = Arc::clone(&seen);
    let handle = thread::spawn(move || {
        let stream = accept_with_timeout(&listener);
        let mut reader = BufReader::new(stream);
        let req = read_request(&mut reader).unwrap();
        seen_srv.lock().unwrap().replace(req);
        reader
            .get_mut()
            .write_all(
                b"HTTP/1.1 200 CustomOK\r\nContent-Type: text/x-component\r\nX-Mixed-Case: Yes\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
            )
            .unwrap();
    });

    let fetcher = HttpFetcher::default();
    let req = FetchRequest::new("GET")
        .with_header("Accept", "text/x-component")
        .with_header("User-Agent", "CustomUA")
        .with_header("RSC", "1")
        .with_header("Next-Url", "/dashboard")
        .with_header("X-Empty", "  ");
    let stream = fetcher.open_stream(&url_for(port, "/hdr"), &req).unwrap();
    assert_eq!(stream.reason(), "CustomOK");
    assert_eq!(stream.header("Content-Type"), Some("text/x-component"));
    assert_eq!(stream.header("content-type"), Some("text/x-component"));
    assert_eq!(stream.header("x-mixed-case"), Some("Yes"));
    assert_eq!(stream.header("missing"), None);
    let resp = stream.read_all().unwrap();
    assert_eq!(resp.body, b"hello");
    handle.join().unwrap();

    let guard = seen.lock().unwrap();
    let r = guard.as_ref().unwrap();
    assert_eq!(r.count_header("accept"), 1);
    assert_eq!(r.header("accept"), Some("text/x-component"));
    assert_eq!(r.count_header("user-agent"), 1);
    assert_eq!(r.header("user-agent"), Some("CustomUA"));
    assert_eq!(r.header("rsc"), Some("1"));
    assert_eq!(r.header("next-url"), Some("/dashboard"));
    assert_eq!(r.header("x-empty"), Some(""));
    assert_eq!(r.header("accept-encoding"), Some("identity"));
    assert!(r.header("host").is_some());
}

#[test]
fn post_body_303_307_and_cross_origin_authorization_rules() {
    // Direct POST with body and Content-Type.
    let l1 = TcpListener::bind("127.0.0.1:0").unwrap();
    let p1 = l1.local_addr().unwrap().port();
    let h1 = thread::spawn(move || {
        let stream = accept_with_timeout(&l1);
        let mut reader = BufReader::new(stream);
        let req = read_request(&mut reader).unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.body, b"hello-body");
        assert_eq!(req.header("content-type"), Some("text/plain"));
        reader
            .get_mut()
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .unwrap();
    });
    let mut post_req = FetchRequest::new("post").with_header("Content-Type", "text/plain");
    post_req.body = b"hello-body".to_vec();
    let resp = HttpFetcher::default()
        .fetch_with(&url_for(p1, "/echo"), &post_req)
        .unwrap();
    assert_eq!(resp.body, b"ok");
    h1.join().unwrap();

    // 303 turns POST into GET with empty body; 307 preserves POST, body, custom headers.
    for status in [303u16, 307u16] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let expected_body = post_req.body.clone();
        let handle = thread::spawn(move || {
            let mut methods = Vec::new();
            let mut bodies = Vec::new();
            for hop in 0..2 {
                let stream = accept_with_timeout(&listener);
                let mut reader = BufReader::new(stream);
                if let Some(req) = read_request(&mut reader) {
                    methods.push(req.method.clone());
                    bodies.push(req.body.clone());
                    if hop == 0 {
                        let cl = req.header("content-length").map(str::to_string);
                        if status == 303 {
                            assert_eq!(cl.as_deref(), Some("10"));
                        }
                        assert_eq!(req.header("x-keep"), Some("yes"));
                    } else {
                        let loc_check = &req;
                        assert!(loc_check.header("x-keep").is_some());
                    }
                    let resp = if hop == 0 {
                        format!(
                            "HTTP/1.1 {status} Redirect\r\nLocation: /after\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                    } else {
                        "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\ndone"
                            .to_string()
                    };
                    reader.get_mut().write_all(resp.as_bytes()).unwrap();
                    if hop == 1 {
                        break;
                    }
                }
            }
            assert_eq!(methods[0], "POST");
            if status == 303 {
                assert_eq!(methods[1], "GET");
                assert!(bodies[1].is_empty());
            } else {
                assert_eq!(methods[1], "POST");
                assert_eq!(bodies[1], expected_body);
            }
        });
        let mut req = FetchRequest::new("POST").with_header("X-Keep", "yes");
        req.body = post_req.body.clone();
        let out = HttpFetcher::default()
            .fetch_with(&url_for(port, "/before"), &req)
            .unwrap();
        assert_eq!(out.body, b"done");
        handle.join().unwrap();
    }

    // Cross-origin 307 strips Authorization while preserving body.
    let target_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let target_port = target_listener.local_addr().unwrap().port();
    let source_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let source_port = source_listener.local_addr().unwrap().port();
    let th = thread::spawn(move || {
        let stream = accept_with_timeout(&target_listener);
        let mut reader = BufReader::new(stream);
        let req = read_request(&mut reader).unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.body, b"secret-payload");
        assert_eq!(req.header("authorization"), None);
        reader
            .get_mut()
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .unwrap();
    });
    let sh = thread::spawn(move || {
        let stream = accept_with_timeout(&source_listener);
        let mut reader = BufReader::new(stream);
        let _ = read_request(&mut reader);
        let resp = format!(
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:{target_port}/sink\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        reader.get_mut().write_all(resp.as_bytes()).unwrap();
    });
    let mut req = FetchRequest::new("POST").with_header("Authorization", "Bearer tok");
    req.body = b"secret-payload".to_vec();
    let out = HttpFetcher::default()
        .fetch_with(&url_for(source_port, "/start"), &req)
        .unwrap();
    assert_eq!(out.body, b"ok");
    sh.join().unwrap();
    th.join().unwrap();
}

#[test]
fn anti_smuggling_strict_headers_and_non_chunked_te_rejected_not_pooled() {
    let raw_cases: Vec<&[u8]> = vec![
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 5\r\n\r\n5\r\nhello\r\n0\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nContent-Length: 5\r\n\r\nhello",
        b"HTTP/1.1 200 OK\r\nContent-Length: 5, 5\r\n\r\nhello",
        b"HTTP/1.1 200 OK\r\nX-Bad: abc\rdef\r\nContent-Length: 5\r\n\r\nhello",
        b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: 3\r\n\r\nxyz",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\nConnection: close\r\n\r\nraw-eof-body",
    ];
    for raw in raw_cases {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let raw_owned = raw.to_vec();
        let handle = thread::spawn(move || {
            let stream = accept_with_timeout(&listener);
            let mut reader = BufReader::new(stream);
            if read_request(&mut reader).is_some() {
                reader.get_mut().write_all(&raw_owned).unwrap();
            }
        });
        let fetcher = HttpFetcher::default();
        assert!(fetcher
            .open_stream(&url_for(port, "/"), &FetchRequest::default())
            .is_err());
        assert_eq!(fetcher.pooled_idle_connections(), 0);
        handle.join().unwrap();
    }
}

#[test]
fn premature_eof_and_head_body_cap_are_errors_never_clean_completion() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let stream = accept_with_timeout(&listener);
        let mut reader = BufReader::new(stream);
        if read_request(&mut reader).is_some() {
            reader
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n0123456789")
                .unwrap();
            let _ = reader.get_mut().flush();
        }
    });
    let fetcher = HttpFetcher::default();
    let mut stream = fetcher
        .open_stream(&url_for(port, "/trunc"), &FetchRequest::default())
        .unwrap();
    let mut saw_err = false;
    for _ in 0..20 {
        match stream.read_chunk(64) {
            Ok(Some(b)) => assert!(!b.is_empty()),
            Ok(None) => panic!("truncated body returned clean EOF"),
            Err(e) => {
                assert!(
                    e.starts_with("body_truncated") || e.contains("eof"),
                    "err: {e}"
                );
                saw_err = true;
                break;
            }
        }
    }
    assert!(saw_err);
    assert!(!stream.is_complete());
    assert_eq!(
        stream.read_chunk(64).unwrap_err(),
        "http_stream_already_failed"
    );
    assert_eq!(fetcher.pooled_idle_connections(), 0);
    handle.join().unwrap();

    // Content-Length above max_body_bytes fails at head time before body read.
    let l2 = TcpListener::bind("127.0.0.1:0").unwrap();
    let p2 = l2.local_addr().unwrap().port();
    let h2 = thread::spawn(move || {
        let stream = accept_with_timeout(&l2);
        let mut reader = BufReader::new(stream);
        if read_request(&mut reader).is_some() {
            reader
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5000\r\nConnection: close\r\n\r\n")
                .unwrap();
        }
    });
    let mut small_fetcher = HttpFetcher::default();
    small_fetcher.max_body_bytes = 128;
    let err = small_fetcher
        .open_stream(&url_for(p2, "/big"), &FetchRequest::default())
        .unwrap_err();
    assert!(err.starts_with("body_too_large"), "err: {err}");
    assert_eq!(small_fetcher.pooled_idle_connections(), 0);
    h2.join().unwrap();
}

#[test]
fn invalid_chunk_framing_and_cumulative_chunk_cap() {
    // Bad hex chunk size.
    let l1 = TcpListener::bind("127.0.0.1:0").unwrap();
    let p1 = l1.local_addr().unwrap().port();
    let h1 = thread::spawn(move || {
        let stream = accept_with_timeout(&l1);
        let mut reader = BufReader::new(stream);
        if read_request(&mut reader).is_some() {
            reader
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\nZZZ\r\n")
                .unwrap();
        }
    });
    let f1 = HttpFetcher::default();
    let mut s1 = f1
        .open_stream(&url_for(p1, "/"), &FetchRequest::default())
        .unwrap();
    assert!(s1
        .read_chunk(64)
        .unwrap_err()
        .contains("invalid_chunk_size"));
    assert_eq!(f1.pooled_idle_connections(), 0);
    h1.join().unwrap();

    // Missing CRLF after chunk data.
    let l2 = TcpListener::bind("127.0.0.1:0").unwrap();
    let p2 = l2.local_addr().unwrap().port();
    let h2 = thread::spawn(move || {
        let stream = accept_with_timeout(&l2);
        let mut reader = BufReader::new(stream);
        if read_request(&mut reader).is_some() {
            reader
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n4\r\nWikiXX\r\n0\r\n\r\n")
                .unwrap();
        }
    });
    let f2 = HttpFetcher::default();
    let err = f2
        .open_stream(&url_for(p2, "/"), &FetchRequest::default())
        .and_then(|s| s.read_all().map(|_| ()))
        .unwrap_err();
    assert_eq!(err, "invalid_chunk_terminator_expected_crlf");
    assert_eq!(f2.pooled_idle_connections(), 0);
    h2.join().unwrap();

    // Cumulative cap across individually-small chunks: max 128, four 64-byte chunks.
    let l3 = TcpListener::bind("127.0.0.1:0").unwrap();
    let p3 = l3.local_addr().unwrap().port();
    let h3 = thread::spawn(move || {
        let stream = accept_with_timeout(&l3);
        let mut reader = BufReader::new(stream);
        if read_request(&mut reader).is_some() {
            let mut wire =
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n"
                    .to_vec();
            for _ in 0..4 {
                wire.extend_from_slice(b"40\r\n");
                wire.extend_from_slice(&[b'x'; 64]);
                wire.extend_from_slice(b"\r\n");
            }
            wire.extend_from_slice(b"0\r\n\r\n");
            let _ = reader.get_mut().write_all(&wire);
        }
    });
    let mut f3 = HttpFetcher::default();
    f3.max_body_bytes = 128;
    let mut s3 = f3
        .open_stream(&url_for(p3, "/"), &FetchRequest::default())
        .unwrap();
    let mut total = 0usize;
    let err_msg = loop {
        match s3.read_chunk(32) {
            Ok(Some(b)) => total += b.len(),
            Ok(None) => panic!("cumulative overflow returned clean EOF"),
            Err(e) => break e,
        }
        assert!(total <= 128, "delivered {total} bytes before enforcing cap");
    };
    assert!(err_msg.starts_with("body_too_large"), "err: {err_msg}");
    assert!(total <= 128);
    assert_eq!(f3.pooled_idle_connections(), 0);
    h3.join().unwrap();
}

#[test]
fn pool_reuse_after_full_drain_and_no_pool_after_partial_drop() {
    // Case A: full drain pools immediately, next request reuses same TCP connection.
    let l1 = TcpListener::bind("127.0.0.1:0").unwrap();
    let p1 = l1.local_addr().unwrap().port();
    let accepted1 = Arc::new(AtomicUsize::new(0));
    let acc_srv = Arc::clone(&accepted1);
    let h1 = thread::spawn(move || {
        let stream = accept_with_timeout(&l1);
        acc_srv.fetch_add(1, Ordering::SeqCst);
        let mut reader = BufReader::new(stream);
        for idx in 0..2 {
            match read_request(&mut reader) {
                Some(_) => {
                    let body = format!("response-{idx}");
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                        body.len()
                    );
                    reader.get_mut().write_all(resp.as_bytes()).unwrap();
                    reader.get_mut().flush().unwrap();
                }
                None => break,
            }
        }
    });
    let mut fetcher = HttpFetcher::default();
    fetcher.timeout_ms = 5000;
    let url = url_for(p1, "/pooled");
    let mut s1 = fetcher.open_stream(&url, &FetchRequest::default()).unwrap();
    let mut b1 = Vec::new();
    while let Some(c) = s1.read_chunk(4).unwrap() {
        b1.extend_from_slice(&c);
    }
    assert_eq!(b1, b"response-0");
    assert!(s1.is_complete());
    assert_eq!(fetcher.pooled_idle_connections(), 1);
    drop(s1);

    let r2 = fetcher.fetch_with(&url, &FetchRequest::default()).unwrap();
    assert_eq!(r2.body, b"response-1");
    drop(fetcher);
    h1.join().unwrap();
    assert_eq!(accepted1.load(Ordering::SeqCst), 1);

    // Case B: partial read then drop closes socket without pooling; next uses new TCP.
    let l2 = TcpListener::bind("127.0.0.1:0").unwrap();
    let p2 = l2.local_addr().unwrap().port();
    let accepted2 = Arc::new(AtomicUsize::new(0));
    let acc2_srv = Arc::clone(&accepted2);
    let h2 = thread::spawn(move || {
        let s_first = accept_with_timeout(&l2);
        acc2_srv.fetch_add(1, Ordering::SeqCst);
        let mut r_first = BufReader::new(s_first);
        let _ = read_request(&mut r_first);
        let full_body = vec![b'a'; 1000];
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
            full_body.len()
        );
        r_first.get_mut().write_all(head.as_bytes()).unwrap();
        r_first.get_mut().write_all(&full_body).unwrap();
        r_first.get_mut().flush().unwrap();
        // Client drops stream mid-body; socket closes so read returns EOF/reset.
        let mut scratch = [0u8; 64];
        let _ = r_first.get_mut().read(&mut scratch);

        let s_second = accept_with_timeout(&l2);
        acc2_srv.fetch_add(1, Ordering::SeqCst);
        let mut r_second = BufReader::new(s_second);
        let _ = read_request(&mut r_second);
        r_second
            .get_mut()
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntwo2")
            .unwrap();
    });
    let mut fetcher2 = HttpFetcher::default();
    fetcher2.timeout_ms = 5000;
    let url2 = url_for(p2, "/partial");
    let mut partial = fetcher2
        .open_stream(&url2, &FetchRequest::default())
        .unwrap();
    let first_ten = partial.read_chunk(10).unwrap().unwrap();
    assert_eq!(first_ten.len(), 10);
    assert!(!partial.is_complete());
    drop(partial);
    assert_eq!(fetcher2.pooled_idle_connections(), 0);
    let r2 = fetcher2
        .fetch_with(&url2, &FetchRequest::default())
        .unwrap();
    assert_eq!(r2.body, b"two2");
    h2.join().unwrap();
    assert_eq!(accepted2.load(Ordering::SeqCst), 2);
}

#[test]
fn repeated_reads_after_completion_and_zero_max_bytes_progress() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        for response in [
            &b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"[..],
            &b"HTTP/1.0 200 OK\r\nConnection: close\r\n\r\nworld"[..],
        ] {
            let stream = accept_with_timeout(&listener);
            let mut reader = BufReader::new(stream);
            if read_request(&mut reader).is_some() {
                reader.get_mut().write_all(response).unwrap();
            }
        }
    });
    let fetcher = HttpFetcher::default();
    let mut s = fetcher
        .open_stream(&url_for(port, "/a"), &FetchRequest::default())
        .unwrap();
    let mut all = Vec::new();
    while let Some(b) = s.read_chunk(0).unwrap() {
        assert_eq!(b.len(), 1);
        all.extend_from_slice(&b);
    }
    assert_eq!(all, b"hello");
    assert!(s.is_complete());
    for _ in 0..3 {
        assert!(s.read_chunk(10).unwrap().is_none());
        assert!(s.is_complete());
    }
    // Pool is untouched here because Connection: close.
    assert_eq!(fetcher.pooled_idle_connections(), 0);

    // EOF-delimited response: progressive EOF completion and never pooled.
    let mut s_eof = fetcher
        .open_stream(&url_for(port, "/b"), &FetchRequest::default())
        .unwrap();
    let mut eof_body = Vec::new();
    while let Some(c) = s_eof.read_chunk(0).unwrap() {
        assert_eq!(c.len(), 1);
        eof_body.extend_from_slice(&c);
    }
    assert_eq!(eof_body, b"world");
    assert!(s_eof.is_complete());
    assert!(s_eof.read_chunk(0).unwrap().is_none());
    assert_eq!(fetcher.pooled_idle_connections(), 0);
    drop(s);
    drop(s_eof);
    handle.join().unwrap();
}

#[test]
fn file_scheme_custom_request_rules_and_unsupported_schemes() {
    let mut path = std::env::temp_dir();
    path.push(format!("xt_p22_http_stream_{}.txt", std::process::id()));
    std::fs::write(&path, b"file-content").unwrap();
    let url = Url::parse(&format!(
        "file:///{}",
        path.to_string_lossy().replace('\\', "/")
    ))
    .unwrap();

    let fetcher = HttpFetcher::default();
    let resp = fetcher.fetch_with(&url, &FetchRequest::default()).unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body, b"file-content");

    assert_eq!(
        fetcher
            .fetch_with(&url, &FetchRequest::new("POST"))
            .unwrap_err(),
        "fetch_with_file_get_only_no_headers"
    );
    assert_eq!(
        fetcher
            .fetch_with(&url, &FetchRequest::new("GET").with_header("X-A", "1"))
            .unwrap_err(),
        "fetch_with_file_get_only_no_headers"
    );
    assert!(fetcher.open_stream(&url, &FetchRequest::default()).is_err());

    let about = Url::parse("about:blank").unwrap();
    assert!(fetcher
        .open_stream(&about, &FetchRequest::default())
        .is_err());
    assert!(fetcher
        .fetch_with(&about, &FetchRequest::default())
        .is_err());
    assert!(fetcher
        .fetch_with(&url_for(1, "/"), &FetchRequest::default())
        .is_err());

    std::fs::remove_file(&path).unwrap();
}

#[test]
fn cookies_stored_on_stream_head_and_sent_on_next_stream() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        for i in 0..2 {
            let stream = accept_with_timeout(&listener);
            let mut reader = BufReader::new(stream);
            let req = read_request(&mut reader).unwrap();
            if i == 0 {
                assert_eq!(req.header("cookie"), None);
                reader
                    .get_mut()
                    .write_all(b"HTTP/1.1 200 OK\r\nSet-Cookie: sid=abc123; Path=/\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                    .unwrap();
            } else {
                assert!(req.header("cookie").unwrap().contains("sid=abc123"));
                reader
                    .get_mut()
                    .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                    .unwrap();
            }
        }
    });
    let fetcher = HttpFetcher::default();
    let url = url_for(port, "/cookies");
    let r1 = fetcher.fetch_with(&url, &FetchRequest::default()).unwrap();
    assert_eq!(r1.status, 200);
    let mut s2 = fetcher.open_stream(&url, &FetchRequest::default()).unwrap();
    assert_eq!(s2.status(), 204);
    assert!(s2.is_complete());
    assert!(s2.read_chunk(16).unwrap().is_none());
    handle.join().unwrap();
}

#[test]
fn total_timeout_budget_covers_stream_body_reads() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let stream = accept_with_timeout(&listener);
        let mut reader = BufReader::new(stream);
        if read_request(&mut reader).is_some() {
            reader
                .get_mut()
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\nshort",
                )
                .unwrap();
            thread::sleep(Duration::from_millis(700));
        }
    });
    let mut fetcher = HttpFetcher::default();
    fetcher.timeout_ms = 250;
    let mut s = fetcher
        .open_stream(&url_for(port, "/slow"), &FetchRequest::default())
        .unwrap();
    let first = s.read_chunk(5).unwrap().unwrap();
    assert_eq!(first, b"short");
    let err = s.read_chunk(5).unwrap_err();
    assert_eq!(err, "http_total_deadline_exceeded");
    assert_eq!(s.read_chunk(5).unwrap_err(), "http_stream_already_failed");
    assert_eq!(fetcher.pooled_idle_connections(), 0);
    handle.join().unwrap();
}

fn serve_raw_response(raw: Vec<u8>, connections: usize) -> (u16, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        for _ in 0..connections {
            let stream = accept_with_timeout(&listener);
            let mut reader = BufReader::new(stream);
            if read_request(&mut reader).is_some() {
                let _ = reader.get_mut().write_all(&raw);
                let _ = reader.get_mut().flush();
            }
        }
    });
    (port, handle)
}

#[test]
fn adv06_huge_chunk_size_rejected_before_data_stage_without_panic() {
    // `ffffffffffffffff` parses to usize::MAX on 64-bit; read_chunk(usize::MAX)
    // must reject at the Size stage with body_too_large, never allocate a huge buffer.
    let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\nffffffffffffffff\r\n".to_vec();
    let (port, handle) = serve_raw_response(raw, 1);
    let mut fetcher = HttpFetcher::default();
    fetcher.max_body_bytes = 128;
    let mut stream = fetcher
        .open_stream(&url_for(port, "/huge"), &FetchRequest::default())
        .unwrap();
    let err = stream.read_chunk(usize::MAX).unwrap_err();
    assert!(err.starts_with("body_too_large"), "err: {err}");
    assert!(!stream.is_complete());
    assert_eq!(
        stream.read_chunk(1).unwrap_err(),
        "http_stream_already_failed"
    );
    assert_eq!(fetcher.pooled_idle_connections(), 0);
    handle.join().unwrap();

    // Cumulative budget: after 64 decoded bytes, a huge declared size must also
    // be rejected against max_body_bytes - decoded_bytes (64), not the total cap.
    let mut raw =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n40\r\n"
            .to_vec();
    raw.extend_from_slice(&[b'x'; 64]);
    raw.extend_from_slice(b"\r\nffffffffffffffff\r\n");
    let (port, handle) = serve_raw_response(raw, 1);
    let mut fetcher = HttpFetcher::default();
    fetcher.max_body_bytes = 128;
    let mut stream = fetcher
        .open_stream(&url_for(port, "/cumulative"), &FetchRequest::default())
        .unwrap();
    let first = stream.read_chunk(usize::MAX).unwrap().unwrap();
    assert_eq!(first.len(), 64);
    let err = stream.read_chunk(usize::MAX).unwrap_err();
    assert!(err.starts_with("body_too_large"), "err: {err}");
    assert_eq!(fetcher.pooled_idle_connections(), 0);
    handle.join().unwrap();
}

#[test]
fn adv06_read_chunk_usize_max_clamps_want_to_remaining_budget() {
    let mut raw =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n80\r\n"
            .to_vec();
    raw.extend_from_slice(&[b'z'; 128]);
    raw.extend_from_slice(b"\r\n0\r\n\r\n");
    let (port, handle) = serve_raw_response(raw, 1);
    let mut fetcher = HttpFetcher::default();
    fetcher.max_body_bytes = 128;
    let mut stream = fetcher
        .open_stream(&url_for(port, "/clamp"), &FetchRequest::default())
        .unwrap();
    let first = stream.read_chunk(usize::MAX).unwrap().unwrap();
    assert_eq!(first, vec![b'z'; 128]);
    assert!(stream.read_chunk(usize::MAX).unwrap().is_none());
    assert!(stream.is_complete());
    handle.join().unwrap();
}

#[test]
fn adv05_buffered_and_stream_paths_agree_on_strict_te_and_trailer_control_chars() {
    let reject_cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "multi-te",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\n\r\n".to_vec(),
        ),
        (
            "suffix-te",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: xchunked\r\nConnection: close\r\n\r\nraw-eof-body".to_vec(),
        ),
        (
            "duplicate-te",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked, chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\n\r\n".to_vec(),
        ),
        (
            "trailer-nul",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\nX-Bad: a\0b\r\n\r\n".to_vec(),
        ),
        (
            "trailer-cr",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\nX-Bad: a\rb\r\n\r\n".to_vec(),
        ),
        (
            "trailer-del",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\nX-Bad: a\x7fb\r\n\r\n".to_vec(),
        ),
    ];
    for (label, raw) in reject_cases {
        let (port, handle) = serve_raw_response(raw, 2);
        let url = url_for(port, "/adv05");
        let fetcher = HttpFetcher::default();
        let buffered_err = match fetcher.fetch(&url) {
            Ok(resp) => panic!("{label} buffered unexpectedly succeeded: {resp:?}"),
            Err(e) => e,
        };
        let stream_res = fetcher
            .open_stream(&url, &FetchRequest::default())
            .and_then(|s| s.read_all());
        let stream_err = match stream_res {
            Ok(resp) => panic!("{label}: open_stream/read_all unexpectedly succeeded: {resp:?}"),
            Err(e) => e,
        };
        if label.starts_with("trailer-") {
            assert_eq!(
                buffered_err, "chunk_trailer_invalid_characters",
                "{label} buffered"
            );
            assert_eq!(
                stream_err, "chunk_trailer_invalid_characters",
                "{label} stream"
            );
        } else {
            assert!(
                buffered_err.starts_with("unsupported_transfer_encoding"),
                "{label} buffered: {buffered_err}"
            );
            assert!(
                stream_err.starts_with("unsupported_transfer_encoding"),
                "{label} stream: {stream_err}"
            );
        }
        assert_eq!(fetcher.pooled_idle_connections(), 0);
        handle.join().unwrap();
    }

    // Control: a single case-insensitive `chunked` token still succeeds on both paths.
    let ok_raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: CHUNKED\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\nX-Trailer: ok\r\n\r\n".to_vec();
    let (port, handle) = serve_raw_response(ok_raw, 2);
    let url = url_for(port, "/ok");
    let fetcher = HttpFetcher::default();
    assert_eq!(fetcher.fetch(&url).unwrap().body, b"hello");
    let stream = fetcher.open_stream(&url, &FetchRequest::default()).unwrap();
    assert_eq!(stream.read_all().unwrap().body, b"hello");
    handle.join().unwrap();
}
