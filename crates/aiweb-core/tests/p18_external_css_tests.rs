//! P18-02 bounded external `<link rel="stylesheet">` integration tests.
//! All network traffic uses local 127.0.0.1 fixture servers with Content-Length
//! framed keep-alive HTTP/1.1 responses and exact request-target accounting.

use aiweb_core::browser::{BrowserSession, CssLoadWarning};
use aiweb_core::http_client::HttpFetcher;
use aiweb_core::layout::PaintItem;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct Reply {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
    extra_headers: String,
    delay_ms: u64,
}

impl Reply {
    fn new(
        status: u16,
        reason: &'static str,
        content_type: &'static str,
        body: impl Into<Vec<u8>>,
    ) -> Self {
        Self {
            status,
            reason,
            content_type,
            body: body.into(),
            extra_headers: String::new(),
            delay_ms: 0,
        }
    }

    fn html(body: impl Into<Vec<u8>>) -> Self {
        Self::new(200, "OK", "text/html; charset=utf-8", body)
    }

    fn css(body: impl Into<Vec<u8>>) -> Self {
        Self::new(200, "OK", "text/css; charset=utf-8", body)
    }

    fn redirect(location: &str) -> Self {
        let mut r = Self::new(302, "Found", "text/plain", Vec::new());
        r.extra_headers = format!("Location: {location}\r\n");
        r
    }

    fn delay(mut self, ms: u64) -> Self {
        self.delay_ms = ms;
        self
    }
}

struct TestServer {
    port: u16,
    paths: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    acceptor: Option<thread::JoinHandle<()>>,
}

impl TestServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(&str, u16) -> Reply + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback fixture");
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let paths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let paths_t = Arc::clone(&paths);
        let stop_t = Arc::clone(&stop);
        let handler = Arc::new(handler);
        let acceptor = thread::spawn(move || {
            while !stop_t.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let handler = Arc::clone(&handler);
                        let paths_c = Arc::clone(&paths_t);
                        thread::spawn(move || handle_conn(stream, port, &paths_c, &handler));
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
            paths,
            stop,
            acceptor: Some(acceptor),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn paths(&self) -> Vec<String> {
        self.paths.lock().unwrap_or_else(|e| e.into_inner()).clone()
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
    port: u16,
    paths: &Arc<Mutex<Vec<String>>>,
    handler: &Arc<F>,
) where
    F: Fn(&str, u16) -> Reply + Send + Sync + 'static,
{
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_nonblocking(false);
    let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let target = line.split_whitespace().nth(1).unwrap_or("/").to_string();
        loop {
            let mut hline = String::new();
            match reader.read_line(&mut hline) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            if hline == "\r\n" || hline == "\n" || hline.is_empty() {
                break;
            }
        }
        paths
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(target.clone());
        let reply = handler(&target, port);
        if reply.delay_ms > 0 {
            thread::sleep(Duration::from_millis(reply.delay_ms));
        }
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}Connection: keep-alive\r\n\r\n",
            reply.status,
            reply.reason,
            reply.content_type,
            reply.body.len(),
            reply.extra_headers
        );
        if stream.write_all(head.as_bytes()).is_err()
            || stream.write_all(&reply.body).is_err()
            || stream.flush().is_err()
        {
            return;
        }
    }
}

fn session_on(url: &str) -> BrowserSession {
    BrowserSession::with_fetcher(
        "p18-css-test",
        1024.0,
        Box::new(HttpFetcher::default()),
        url,
    )
    .expect("main document navigation succeeds")
}

fn text_color_and_font(session: &BrowserSession, needle: &str) -> ((u8, u8, u8), f32) {
    for item in &session.layout().paint_items {
        if let PaintItem::Text(run) = item {
            if run.text.contains(needle) {
                return (run.color, run.font_size);
            }
        }
    }
    panic!("no text paint run containing {needle:?}");
}

fn node_width(session: &BrowserSession, id: &str) -> f32 {
    let node_id = session.doc().find_by_id(id).expect("element by id");
    session
        .layout()
        .node_rects
        .iter()
        .find(|(nid, _)| *nid == node_id)
        .map(|(_, r)| r.w)
        .expect("layout rect for node")
}

fn assert_warning<'a>(warnings: &'a [CssLoadWarning], needle: &str) -> &'a CssLoadWarning {
    warnings
        .iter()
        .find(|w| w.reason.contains(needle))
        .unwrap_or_else(|| {
            panic!("expected warning reason containing {needle:?}, got {warnings:?}")
        })
}

#[test]
fn external_css_applies_and_changes_layout() {
    let server = TestServer::start(|path, _| {
        match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="/style.css"></head><body><div id="box" class="box">styled-box</div></body></html>"#,
        ),
        "/style.css" => Reply::css(
            ".box { width: 333px; background-color: rgb(12, 34, 56); color: rgb(200, 10, 20); font-size: 24px; }",
        ),
        _ => Reply::new(404, "Not Found", "text/plain", b"missing".to_vec()),
    }
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(s.status(), 200);
    assert!(s.external_css_warnings().is_empty());
    assert!((node_width(&s, "box") - 333.0).abs() < 0.01);
    assert_eq!(text_color_and_font(&s, "styled-box"), ((200, 10, 20), 24.0));
    let box_bg = s.layout().paint_items.iter().any(|item| {
        matches!(
            item,
            PaintItem::Box {
                background: Some((12, 34, 56)),
                ..
            }
        )
    });
    assert!(box_bg, "external background-color painted");
}

#[test]
fn cascade_link_before_style_inline_style_block_wins() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="/a.css"><style>.t { color: rgb(0, 0, 255); }</style></head><body><p class="t">cascade-a</p></body></html>"#,
        ),
        "/a.css" => Reply::css(".t { color: rgb(255, 0, 0); }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert!(s.external_css_warnings().is_empty());
    assert_eq!(text_color_and_font(&s, "cascade-a").0, (0, 0, 255));
}

#[test]
fn cascade_style_before_link_external_sheet_wins() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><style>.t { color: rgb(0, 0, 255); }</style><link rel="stylesheet" href="/a.css"></head><body><p class="t">cascade-b</p></body></html>"#,
        ),
        "/a.css" => Reply::css(".t { color: rgb(255, 0, 0); }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert!(s.external_css_warnings().is_empty());
    assert_eq!(text_color_and_font(&s, "cascade-b").0, (255, 0, 0));
}

#[test]
fn inline_style_attribute_still_has_highest_priority() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="/a.css"><style>.t { color: rgb(0, 0, 255); }</style></head><body><p class="t" style="color: rgb(12, 200, 34)">inline-top</p></body></html>"#,
        ),
        "/a.css" => Reply::css(".t { color: rgb(255, 0, 0); }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(text_color_and_font(&s, "inline-top").0, (12, 200, 34));
}

#[test]
fn relative_hrefs_resolve_against_post_redirect_final_url() {
    let server = TestServer::start(|path, _| match path {
        "/dir/sub/page.html" => Reply::redirect("/final/deep/index.html"),
        "/final/deep/index.html" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="/root.css"><link rel="stylesheet" href="b.css"><link rel="stylesheet" href="../c.css"></head><body><div id="box">rel</div></body></html>"#,
        ),
        "/root.css" => Reply::css("#box { margin-top: 11px; }"),
        "/final/deep/b.css" => Reply::css("#box { margin-left: 22px; }"),
        "/final/c.css" => Reply::css("#box { width: 345px; }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/dir/sub/page.html"));
    assert_eq!(s.current_url(), server.url("/final/deep/index.html"));
    assert!(s.external_css_warnings().is_empty());
    let paths = server.paths();
    for expected in ["/root.css", "/final/deep/b.css", "/final/c.css"] {
        assert!(
            paths.iter().any(|p| p == expected),
            "missing {expected} in {paths:?}"
        );
    }
    assert!(!paths.iter().any(|p| p == "/final/b.css"));
    assert!((node_width(&s, "box") - 345.0).abs() < 0.01);
}

#[test]
fn stylesheet_link_count_budget_caps_at_16_with_four_warnings() {
    let server = TestServer::start(|path, _| {
        if path == "/page" {
            let mut html = String::from("<html><head>");
            for i in 0..20 {
                html.push_str(&format!(r#"<link rel="stylesheet" href="/s{i}.css">"#));
            }
            html.push_str(r#"</head><body><div id="box">many</div></body></html>"#);
            return Reply::html(html);
        }
        if let Some(rest) = path.strip_prefix("/s").and_then(|p| p.strip_suffix(".css")) {
            if let Ok(i) = rest.parse::<usize>() {
                if i == 15 {
                    return Reply::css("#box { width: 456px; }");
                }
                return Reply::css(".unused { color: red; }");
            }
        }
        Reply::new(404, "Not Found", "text/plain", Vec::new())
    });
    let s = session_on(&server.url("/page"));
    let warnings = s.external_css_warnings();
    assert_eq!(
        warnings.len(),
        4,
        "expected 4 budget warnings: {warnings:?}"
    );
    assert!(warnings
        .iter()
        .all(|w| w.reason == "max_stylesheets_exceeded"));
    assert_eq!(
        warnings.iter().map(|w| w.index).collect::<Vec<_>>(),
        vec![16, 17, 18, 19]
    );
    let paths = server.paths();
    for i in 0..16 {
        assert!(
            paths.iter().any(|p| p == &format!("/s{i}.css")),
            "s{i} not fetched"
        );
    }
    for i in 16..20 {
        assert!(
            !paths.iter().any(|p| p == &format!("/s{i}.css")),
            "s{i} must not be fetched"
        );
    }
    assert!((node_width(&s, "box") - 456.0).abs() < 0.01);
}

#[test]
fn single_stylesheet_over_512kib_is_skipped_without_failing_page() {
    let mut oversized = b"#box { width: 777px; }\n/*".to_vec();
    oversized.resize(512 * 1024 + 1, b'x');
    oversized.extend_from_slice(b"*/");
    let server = TestServer::start(move |path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="/big.css"><link rel="stylesheet" href="/ok.css"></head><body><div id="box">bytes</div></body></html>"#,
        ),
        "/big.css" => Reply::css(oversized.clone()),
        "/ok.css" => Reply::css("#box { width: 321px; }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(s.status(), 200);
    assert_warning(s.external_css_warnings(), "stylesheet_too_large");
    assert_eq!(s.external_css_warnings().len(), 1);
    assert!((node_width(&s, "box") - 321.0).abs() < 0.01);
}

#[test]
fn total_stylesheet_bytes_over_4mib_budget_rejects_overflow_sheet() {
    let make_css = |rule: &str| -> Vec<u8> {
        let mut body = format!("{rule}\n/*").into_bytes();
        body.resize(480 * 1024, b'y');
        body.extend_from_slice(b"*/");
        body
    };
    let server = TestServer::start(move |path, _| {
        if path == "/page" {
            let mut html = String::from("<html><head><style>#box { width: 222px; }</style>");
            for i in 0..9 {
                html.push_str(&format!(r#"<link rel="stylesheet" href="/m{i}.css">"#));
            }
            html.push_str(r#"</head><body><div id="box">total</div></body></html>"#);
            return Reply::html(html);
        }
        if let Some(idx) = path.strip_prefix("/m").and_then(|p| p.strip_suffix(".css")) {
            if idx == "0" {
                return Reply::css(make_css("#box { margin-top: 5px; }"));
            }
            if idx == "8" {
                return Reply::css(make_css("#box { width: 999px; }"));
            }
            if idx.parse::<usize>().is_ok_and(|n| n < 8) {
                return Reply::css(make_css(".noop { color: red; }"));
            }
        }
        Reply::new(404, "Not Found", "text/plain", Vec::new())
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(s.status(), 200);
    assert_warning(s.external_css_warnings(), "total_css_bytes_exceeded");
    // 8 * 480 KiB = 3840 KiB < 4096 KiB; the 9th 480 KiB sheet would exceed 4 MiB.
    assert!((node_width(&s, "box") - 222.0).abs() < 0.01);
}

#[test]
fn external_css_time_budget_skips_overrun_sheet_and_later_requests() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="/slow.css"><link rel="stylesheet" href="/after.css"><style>#box { width: 222px; }</style></head><body><div id="box">slow</div></body></html>"#,
        ),
        "/slow.css" => Reply::css("#box { width: 888px; }").delay(3200),
        "/after.css" => Reply::css("#box { width: 777px; }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let start = Instant::now();
    let s = session_on(&server.url("/page"));
    let elapsed = start.elapsed();
    assert_eq!(s.status(), 200);
    let time_warnings = s
        .external_css_warnings()
        .iter()
        .filter(|w| w.reason == "external_css_time_budget_exceeded")
        .count();
    assert!(
        time_warnings >= 2,
        "expected slow+later time warnings: {:?}",
        s.external_css_warnings()
    );
    assert!(!server.paths().iter().any(|p| p == "/after.css"));
    assert!((node_width(&s, "box") - 222.0).abs() < 0.01);
    assert!(
        elapsed >= Duration::from_millis(2900) && elapsed < Duration::from_secs(5),
        "elapsed {elapsed:?}"
    );
}

#[test]
fn http_404_500_and_connection_refused_warn_but_keep_styles() {
    let closed_port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let server = TestServer::start(move |path, _| match path {
        "/page" => Reply::html(format!(
            r#"<html><head><link rel="stylesheet" href="/missing.css"><link rel="stylesheet" href="/broken.css"><link rel="stylesheet" href="http://127.0.0.1:{closed_port}/refused.css"><link rel="stylesheet" href="/ok.css"><style>.keep {{ color: rgb(7, 8, 9); }}</style></head><body><div id="box" class="keep">errs</div></body></html>"#
        )),
        "/missing.css" => Reply::new(404, "Not Found", "text/plain", Vec::new()),
        "/broken.css" => Reply::new(500, "Internal Server Error", "text/plain", Vec::new()),
        "/ok.css" => Reply::css("#box { width: 333px; }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(s.status(), 200);
    let warnings = s.external_css_warnings();
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert_warning(warnings, "http_status_404");
    assert_warning(warnings, "http_status_500");
    assert!(warnings
        .iter()
        .any(|w| w.reason.contains("tcp_connect_failed")));
    assert_eq!(text_color_and_font(&s, "errs").0, (7, 8, 9));
    assert!((node_width(&s, "box") - 333.0).abs() < 0.01);
}

#[test]
fn https_stylesheet_refused_without_opening_any_tls_or_http_socket() {
    // Point https at this server's own listening port so any accidental plain HTTP
    // or TLS socket to the fixture would be observed by `server.paths()`.
    let server = TestServer::start(|path, port| match path {
        "/page" => Reply::html(format!(
            r#"<html><head><link rel="stylesheet" href="https://127.0.0.1:{port}/secure.css"><style>#box {{ width: 234px; }}</style></head><body><div id="box">https</div></body></html>"#
        )),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(s.status(), 200);
    assert!(
        assert_warning(s.external_css_warnings(), "https_tls_unsupported_pure_std")
            .reason
            .contains("https_tls_unsupported_pure_std")
    );
    assert!(!server.paths().iter().any(|p| p == "/secure.css"));
    assert_eq!(server.paths(), vec!["/page"]);
    assert!((node_width(&s, "box") - 234.0).abs() < 0.01);
}

#[test]
fn public_internet_stylesheets_are_blocked_by_loopback_policy_fast() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="http://example.com/x.css"><link rel="stylesheet" href="http://203.0.113.1/y.css"><style>#box { width: 245px; }</style></head><body><div id="box">pub</div></body></html>"#,
        ),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let start = Instant::now();
    let s = session_on(&server.url("/page"));
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(s.status(), 200);
    let warnings = s.external_css_warnings();
    assert_eq!(warnings.len(), 2);
    assert!(warnings
        .iter()
        .all(|w| w.reason.contains("egress_blocked_public_internet_disabled")));
    assert_eq!(server.paths(), vec!["/page"]);
    assert!((node_width(&s, "box") - 245.0).abs() < 0.01);
}

#[test]
fn file_scheme_and_empty_or_invalid_href_warn_without_fetching() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="file:///etc/passwd"><link rel="stylesheet" href=""><link rel="stylesheet" href="http://[bad"></head><body><div id="box" style="width: 260px">file</div></body></html>"#,
        ),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(s.status(), 200);
    let warnings = s.external_css_warnings();
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert_warning(warnings, "external_css_scheme_not_allowed");
    assert_warning(warnings, "empty_href");
    assert_warning(warnings, "invalid_href");
    assert_eq!(server.paths(), vec!["/page"]);
    assert!((node_width(&s, "box") - 260.0).abs() < 0.01);
}

#[test]
fn import_background_images_and_img_tags_never_trigger_requests() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="/style.css"></head><body><img src="/pixel.png"><div id="box" class="card">imgs</div></body></html>"#,
        ),
        "/style.css" => Reply::css(
            r#"@import url("/imported.css"); .card { background-image: url("/bg.png"); color: rgb(10, 120, 30); }"#,
        ),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(s.status(), 200);
    assert!(s.external_css_warnings().is_empty());
    let mut paths = server.paths();
    paths.sort();
    assert_eq!(paths, vec!["/page".to_string(), "/style.css".to_string()]);
    assert_eq!(text_color_and_font(&s, "imgs").0, (10, 120, 30));
}

#[test]
fn multiple_good_external_sheets_survive_one_failing_sheet() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" href="/g1.css"><link rel="stylesheet" href="/bad.css"><link rel="stylesheet" href="/g2.css"></head><body><div id="a">A</div><p class="b">B</p></body></html>"#,
        ),
        "/g1.css" => Reply::css("#a { width: 215px; }"),
        "/bad.css" => Reply::new(500, "Internal Server Error", "text/plain", Vec::new()),
        "/g2.css" => Reply::css(".b { color: rgb(11, 22, 33); }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert_eq!(s.status(), 200);
    assert_eq!(s.external_css_warnings().len(), 1);
    assert!((node_width(&s, "a") - 215.0).abs() < 0.01);
    assert_eq!(text_color_and_font(&s, "B").0, (11, 22, 33));
}

#[test]
fn disabled_and_non_stylesheet_links_skipped_and_rel_tokens_case_insensitive() {
    let server = TestServer::start(|path, _| match path {
        "/page" => Reply::html(
            r#"<html><head><link rel="stylesheet" disabled href="/disabled.css"><link rel="icon" href="/icon.css"><link rel="StyleSheet alternate" href="/up.css"></head><body><div id="box">rel</div></body></html>"#,
        ),
        "/up.css" => Reply::css("#box { width: 275px; }"),
        _ => Reply::new(404, "Not Found", "text/plain", Vec::new()),
    });
    let s = session_on(&server.url("/page"));
    assert!(s.external_css_warnings().is_empty());
    let paths = server.paths();
    assert!(paths.contains(&"/up.css".to_string()));
    assert!(!paths.contains(&"/disabled.css".to_string()));
    assert!(!paths.contains(&"/icon.css".to_string()));
    assert!((node_width(&s, "box") - 275.0).abs() < 0.01);
}
