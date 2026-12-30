//! Offline regression tests for P13-01 native URL parser and std-only resource loader.
//! All network tests use local loopback `TcpListener`s only — never public internet.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use aiweb_core::http_client::{EgressPolicy, HttpFetcher, PageFetcher};
use aiweb_core::url::{resolve_url, Url};

struct TestServer {
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn handle_conn<F>(mut stream: TcpStream, handler: &F)
where
    F: Fn(&str, &str) -> Vec<u8>,
{
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let mut raw = Vec::new();
    let mut buf = [0u8; 2048];
    while raw.len() < 32 * 1024 {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.windows(4).any(|w| w == b"\r\n\r\n") || raw.windows(2).any(|w| w == b"\n\n")
                {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&raw).into_owned();
    let target = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .unwrap_or("/")
        .to_string();
    let resp = handler(&target, &text);
    let _ = stream.write_all(&resp);
    let _ = stream.flush();
}

fn spawn_server<F>(handler: F) -> TestServer
where
    F: Fn(&str, &str) -> Vec<u8> + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
    let port = listener.local_addr().unwrap().port();
    listener
        .set_nonblocking(true)
        .expect("set listener nonblocking");
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = thread::spawn(move || {
        while !stop_thread.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => handle_conn(stream, &handler),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(3));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
    });
    TestServer {
        port,
        stop,
        handle: Some(handle),
    }
}

fn http_url(port: u16, path: &str) -> Url {
    Url::parse(&format!("http://127.0.0.1:{port}{path}")).unwrap()
}

#[test]
fn red_p13_url_relative_resolution_and_schemes() {
    let base = Url::parse("http://127.0.0.1:8000/a/b/c/page.html?q=0#old").unwrap();
    assert_eq!(
        base.resolve("./x.html").unwrap().to_url_string(),
        "http://127.0.0.1:8000/a/b/c/x.html"
    );
    assert_eq!(
        base.resolve("../../d").unwrap().to_url_string(),
        "http://127.0.0.1:8000/a/d"
    );
    assert_eq!(
        base.resolve("../../../../../../root-escape")
            .unwrap()
            .to_url_string(),
        "http://127.0.0.1:8000/root-escape"
    );
    assert_eq!(
        base.resolve("/root").unwrap().to_url_string(),
        "http://127.0.0.1:8000/root"
    );
    assert_eq!(
        base.resolve("?q=1").unwrap().to_url_string(),
        "http://127.0.0.1:8000/a/b/c/page.html?q=1"
    );
    assert_eq!(
        base.resolve("#frag").unwrap().to_url_string(),
        "http://127.0.0.1:8000/a/b/c/page.html?q=0#frag"
    );
    assert_eq!(
        base.resolve("//127.0.0.1:8080/x").unwrap().to_url_string(),
        "http://127.0.0.1:8080/x"
    );

    let about_home = Url::parse("about:home").unwrap();
    assert_eq!(
        about_home.resolve("guide").unwrap().to_url_string(),
        "about:guide"
    );
    assert_eq!(
        about_home.resolve("about:help").unwrap().to_url_string(),
        "about:help"
    );
    assert_eq!(
        about_home
            .resolve("guide")
            .unwrap()
            .resolve("page2")
            .unwrap()
            .to_url_string(),
        "about:page2"
    );

    let norm = Url::parse("HTTP://LOCALHOST:8080/A").unwrap();
    assert_eq!(norm.scheme, "http");
    assert_eq!(norm.host, "localhost");
    assert_eq!(norm.port, Some(8080));
    assert_eq!(norm.path, "/A");
    assert_eq!(norm.authority(), "localhost:8080");
    assert_eq!(norm.effective_port(), Some(8080));
    assert_eq!(norm.to_url_string(), "http://localhost:8080/A");
    assert_eq!(Url::parse(&norm.to_url_string()).unwrap(), norm);

    let default_port = Url::parse("http://localhost").unwrap();
    assert_eq!(default_port.port, None);
    assert_eq!(default_port.effective_port(), Some(80));
    assert_eq!(default_port.authority(), "localhost");
    assert_eq!(default_port.to_url_string(), "http://localhost/");

    let v6 = Url::parse("http://[::1]/a").unwrap();
    assert_eq!(v6.host, "::1");
    assert_eq!(v6.authority(), "[::1]");
    assert_eq!(
        v6.resolve("//[::1]:9000/b").unwrap().to_url_string(),
        "http://[::1]:9000/b"
    );
    assert_eq!(
        resolve_url("http://localhost/a/b", "../c").unwrap(),
        "http://localhost/c"
    );
    assert!(Url::parse("http://127.0.0.1/a")
        .unwrap()
        .resolve("//[::1]/x")
        .is_ok());
    assert!(about_home.resolve("//127.0.0.1/x").is_err());
}

#[test]
fn red_p13_url_rejects_script_and_credentials() {
    let bad = [
        "javascript:alert(1)",
        "JavaScript:alert(1)",
        "data:text/html,x",
        "vbscript:x",
        "blob:http://127.0.0.1/uuid",
        "http://user:pass@127.0.0.1/",
        "http://user@127.0.0.1/",
        "ftp://x/",
        "http://example.com:0/",
        "http://example.com:99999/",
        "http://example.com:abc/",
        "http://example.com:/",
        " http://127.0.0.1/",
        "http://127.0.0.1/ ",
        "http://127.0.0.1/a b",
        "http://127.0.0.1/\tpath",
        "http://127.0.0.1/\u{0007}bell",
        "http://127.0.0.1\\evil/",
        "http:///nohost",
        "",
        "about:",
        "file://remotehost/share/a.html",
    ];
    for input in bad {
        assert!(Url::parse(input).is_err(), "expected Err for {input:?}");
    }
    let base = Url::parse("http://127.0.0.1/").unwrap();
    assert!(base.resolve("javascript:alert(1)").is_err());
    assert!(base.resolve("http://user:pass@127.0.0.1/").is_err());
    assert!(base.resolve("ftp://x/").is_err());
}

#[test]
fn red_p13_http_default_policy_blocks_public_egress() {
    let fetcher = HttpFetcher::default();
    assert_eq!(fetcher.policy, EgressPolicy::LoopbackOnly);
    let e1 = fetcher
        .fetch(&Url::parse("http://example.com/").unwrap())
        .unwrap_err();
    assert!(e1.contains("egress_blocked"), "unexpected error: {e1}");
    let e2 = fetcher
        .fetch(&Url::parse("http://203.0.113.10/").unwrap())
        .unwrap_err();
    assert!(e2.contains("egress_blocked"), "unexpected error: {e2}");
}

#[test]
fn red_p13_https_refused_without_plaintext_downgrade() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();

    let fetcher = HttpFetcher::default();
    let url = Url::parse(&format!("https://127.0.0.1:{port}/")).unwrap();
    let err = fetcher.fetch(&url).unwrap_err();
    assert!(
        err.contains("https_tls_unsupported"),
        "unexpected error: {err}"
    );

    thread::sleep(Duration::from_millis(50));
    match listener.accept() {
        Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::WouldBlock),
        Ok(_) => panic!("listener received a connection for refused https URL"),
    }

    // Also https on explicit port 80 must be refused, not downgraded.
    let port80 = Url::parse("https://127.0.0.1:80/").unwrap();
    let err80 = fetcher.fetch(&port80).unwrap_err();
    assert!(
        err80.contains("https_tls_unsupported"),
        "unexpected error: {err80}"
    );
}

#[test]
fn red_p13_http_loopback_get_chunked_and_redirect_fencing() {
    let expected = "hello, chunked world! 你好".to_string();
    let expected_for_server = expected.clone();
    let server = spawn_server(move |target, _headers| {
        match target {
        "/chunked" => {
            let body = expected_for_server.as_bytes();
            let part1 = body.len() / 3;
            let part2 = body.len() * 2 / 3;
            let mut resp = String::from(
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\n",
            );
            resp.push_str(&format!("{:x};ext=1\r\n", part1));
            let mut bytes = resp.into_bytes();
            bytes.extend_from_slice(&body[..part1]);
            bytes.extend_from_slice(b"\r\n");
            let h2 = format!("{:X}\r\n", part2 - part1);
            bytes.extend_from_slice(h2.as_bytes());
            bytes.extend_from_slice(&body[part1..part2]);
            bytes.extend_from_slice(b"\r\n");
            let h3 = format!("{:x}\r\n", body.len() - part2);
            bytes.extend_from_slice(h3.as_bytes());
            bytes.extend_from_slice(&body[part2..]);
            bytes.extend_from_slice(b"\r\n0\r\nX-Checksum: abc\r\n\r\n");
            bytes
        }
        "/redir-local" => b"HTTP/1.1 302 Found\r\nLocation: /target\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        "/target" => b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 6\r\nConnection: close\r\n\r\nlanded".to_vec(),
        "/redir-out" => b"HTTP/1.1 302 Found\r\nLocation: http://example.com/blocked\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        "/loop" => b"HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
    }
    });

    let fetcher = HttpFetcher::default();
    let resp = fetcher.fetch(&http_url(server.port, "/chunked")).unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body_text(), expected);
    assert_eq!(
        resp.header("Content-Type"),
        Some("text/plain; charset=utf-8")
    );

    let redir = fetcher
        .fetch(&http_url(server.port, "/redir-local"))
        .unwrap();
    assert_eq!(redir.status, 200);
    assert!(
        redir.final_url.ends_with("/target"),
        "final_url: {}",
        redir.final_url
    );
    assert_eq!(redir.body_text(), "landed");

    let out_err = fetcher
        .fetch(&http_url(server.port, "/redir-out"))
        .unwrap_err();
    assert!(
        out_err.contains("egress_blocked"),
        "unexpected error: {out_err}"
    );

    let loop_err = fetcher.fetch(&http_url(server.port, "/loop")).unwrap_err();
    assert!(
        loop_err.contains("too_many_redirects"),
        "unexpected error: {loop_err}"
    );
}

#[test]
fn red_p13_http_body_cap_cookie_jar_and_file_loader() {
    let server = spawn_server(|target, headers| {
        match target {
        "/big-cl" => {
            let mut r = b"HTTP/1.1 200 OK\r\nContent-Length: 500\r\nConnection: close\r\n\r\n".to_vec();
            r.extend_from_slice(&[b'a'; 500]);
            r
        }
        "/big-chunk" => {
            let mut r = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n40\r\n".to_vec();
            r.extend_from_slice(&[b'b'; 64]);
            r.extend_from_slice(b"\r\n0\r\n\r\n");
            r
        }
        "/set" => b"HTTP/1.1 200 OK\r\nSet-Cookie: alpha=1; Path=/\r\nSet-Cookie: beta=two; Path=/\r\nContent-Length: 4\r\nConnection: close\r\n\r\nset!".to_vec(),
        "/echo-cookie" => {
            let cookie_val = headers
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.eq_ignore_ascii_case("cookie") {
                        Some(v.trim())
                    } else {
                        None
                    }
                })
                .unwrap_or("");
            let mut r = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                cookie_val.len()
            )
            .into_bytes();
            r.extend_from_slice(cookie_val.as_bytes());
            r
        }
        _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
    }
    });

    let mut fetcher = HttpFetcher::default();
    fetcher.max_body_bytes = 32;

    let e_cl = fetcher
        .fetch(&http_url(server.port, "/big-cl"))
        .unwrap_err();
    assert!(e_cl.contains("body_too_large"), "unexpected error: {e_cl}");

    let e_ch = fetcher
        .fetch(&http_url(server.port, "/big-chunk"))
        .unwrap_err();
    assert!(e_ch.contains("body_too_large"), "unexpected error: {e_ch}");

    fetcher.max_body_bytes = 4096;
    let set_resp = fetcher.fetch(&http_url(server.port, "/set")).unwrap();
    assert_eq!(set_resp.status, 200);
    let echo = fetcher
        .fetch(&http_url(server.port, "/echo-cookie"))
        .unwrap();
    let echoed = echo.body_text();
    assert!(echoed.contains("alpha=1"), "echoed cookie: {echoed}");
    assert!(echoed.contains("beta=two"), "echoed cookie: {echoed}");

    // Non-200 status codes are returned as Ok for caller handling.
    let missing_http = fetcher.fetch(&http_url(server.port, "/nope")).unwrap();
    assert_eq!(missing_http.status, 404);

    // file:// loader
    let unique = format!(
        "xt_p13_{}_{}.html",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let mut tmp_path = std::env::temp_dir().join(&unique);
    tmp_path = tmp_path.canonicalize().unwrap_or(tmp_path);
    std::fs::write(&tmp_path, b"<html><body>p13 ok</body></html>").unwrap();
    let normalized_slashes = tmp_path.to_string_lossy().replace('\\', "/");
    let file_url_str = if normalized_slashes.starts_with('/') {
        format!("file://{normalized_slashes}")
    } else {
        format!("file:///{normalized_slashes}")
    };
    let file_url = Url::parse(&file_url_str).unwrap();

    fetcher.max_body_bytes = 4096;
    let fresp = fetcher.fetch(&file_url).unwrap();
    assert_eq!(fresp.status, 200);
    assert_eq!(fresp.content_type(), Some("text/html; charset=utf-8"));
    assert_eq!(fresp.body_text(), "<html><body>p13 ok</body></html>");
    assert_eq!(fresp.final_url, file_url.to_url_string());

    fetcher.max_body_bytes = 8;
    let fbig = fetcher.fetch(&file_url).unwrap_err();
    assert!(
        fbig.contains("file_too_large") || fbig.contains("body_too_large"),
        "unexpected error: {fbig}"
    );

    std::fs::remove_file(&tmp_path).unwrap();
    let missing_file = Url::parse(&file_url_str).unwrap();
    assert!(fetcher.fetch(&missing_file).is_err());

    // about: URLs are rejected by HttpFetcher and delegated to session.
    let about_err = fetcher
        .fetch(&Url::parse("about:home").unwrap())
        .unwrap_err();
    assert!(about_err.contains("about_scheme"));
}
