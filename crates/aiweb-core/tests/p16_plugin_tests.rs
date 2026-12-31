//! P16-01 core integration tests: thread-safe fetchers/sessions and static plugin registry.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

use aiweb_core::browser::BrowserSession;
use aiweb_core::http_client::{FetchResponse, HttpFetcher, PageFetcher};
use aiweb_core::plugin::{
    builtin_core_plugins, PluginDescriptor, PluginError, PluginKind, PluginRegistry,
};
use aiweb_core::url::Url;

fn assert_send<T: Send>() {}
fn assert_send_sync<T: Send + Sync>() {}

fn read_request_headers(stream: &mut TcpStream) -> String {
    let mut reader = BufReader::new(stream.try_clone().expect("clone tcp stream"));
    let mut out = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok().unwrap_or(0) == 0 {
            break;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        out.push_str(&line);
    }
    out
}

#[test]
fn compile_time_send_bounds_for_fetcher_and_browser_session() {
    assert_send_sync::<HttpFetcher>();
    assert_send::<BrowserSession>();
    assert_send_sync::<PluginRegistry<u32>>();
}

#[test]
fn browser_session_moves_and_navigates_on_another_thread() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        for i in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_request_headers(&mut stream);
            assert!(req.starts_with("GET "));
            let body = format!("<html><head><title>Worker {i}</title></head><body><h1>ThreadNav {i}</h1></body></html>");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });

    let mut session = BrowserSession::new("send-test", 1024.0).unwrap();
    let handle = thread::spawn(move || {
        session
            .navigate(&format!("http://127.0.0.1:{port}/first"))
            .expect("navigate on spawned thread");
        assert_eq!(session.title(), "Worker 0");
        session
    });
    let mut session = handle.join().expect("join browser thread");
    session
        .navigate(&format!("http://127.0.0.1:{port}/second"))
        .expect("navigate back on original thread");
    assert_eq!(session.title(), "Worker 1");
    server.join().unwrap();
}

#[test]
fn page_fetcher_send_closure_can_be_shared_and_used_across_threads() {
    let fetcher: Box<dyn PageFetcher> = Box::new(|u: &Url| {
        Ok(FetchResponse {
            final_url: u.to_url_string(),
            status: 200,
            reason: "OK".to_string(),
            headers: vec![],
            body: b"ok".to_vec(),
        })
    });
    let url = Url::parse("http://127.0.0.1:1/hello").unwrap();
    let handle = thread::spawn(move || fetcher.fetch(&url));
    let resp = handle.join().unwrap().unwrap();
    assert_eq!(resp.body, b"ok");
}

#[test]
fn http_fetcher_cookie_jar_supports_concurrent_shared_use() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_request_headers(&mut stream);
            let set_cookie = if req.contains("Cookie: sid=") {
                ""
            } else {
                "Set-Cookie: sid=shared123\r\n"
            };
            let body = "ok";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n{set_cookie}Content-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
        }
    });

    let fetcher = Arc::new(HttpFetcher::default());
    let u = Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap();
    fetcher.fetch(&u).unwrap();
    // Simulate poisoned lock on an unrelated mutex is insufficient; test shared concurrent fetch.
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let f = Arc::clone(&fetcher);
            let u = u.clone();
            thread::spawn(move || f.fetch(&u).unwrap().status)
        })
        .collect();
    for h in handles {
        assert_eq!(h.join().unwrap(), 200);
    }
    server.join().unwrap();
}

#[test]
fn core_plugin_registry_duplicate_and_capability_behavior() {
    let mut reg: PluginRegistry<Vec<u8>> = PluginRegistry::new();
    reg.register(
        PluginDescriptor::new("p1", "1.2.3", PluginKind::Fetcher, "fetcher plugin")
            .with_capabilities(["fetch"]),
        Arc::new(vec![1]),
    )
    .unwrap();
    let err = reg
        .register(
            PluginDescriptor::new("p1", "1.2.4", PluginKind::Parser, "dup"),
            Arc::new(vec![2]),
        )
        .unwrap_err();
    assert!(matches!(err, PluginError::DuplicatePluginId(ref id) if id == "p1"));
    assert_eq!(reg.len(), 1);
    assert_eq!(reg.get("p1").unwrap().as_slice(), &[1u8]);
    assert_eq!(reg.list()[0].kind.as_str(), "fetcher");
    assert!(!builtin_core_plugins().is_empty());
}
