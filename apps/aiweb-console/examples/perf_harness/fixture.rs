use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use aiweb_console::headless_json::{field, JsonValue};

pub fn build_page(tag: usize) -> String {
    let mut html = String::from(
        "<!doctype html><html><head><title>perf harness fixture</title>\
         <style>.row { color: #222222; margin: 2px; } .lnk { color: #1144aa; }</style></head><body>",
    );
    for i in 0..120 {
        html.push_str(&format!(
            "<div class=\"row\"><a class=\"lnk\" href=\"/fast\">link {} item {}</a><span>sample text block {} content {}</span></div>",
            tag, i, i, tag * 31 + i
        ));
    }
    html.push_str("</body></html>");
    html
}

fn handle_conn(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 65_536 {
                    break;
                }
            }
        }
    }
    let line_end = buf.iter().position(|b| *b == b'\n').unwrap_or(buf.len());
    let req_line = String::from_utf8_lossy(&buf[..line_end]).to_string();
    let target = req_line.split_whitespace().nth(1).unwrap_or("/fast");
    let path_only = target.split('?').next().unwrap_or("/fast");
    if path_only.starts_with("/slow") {
        let mut ms = 20u64;
        if let Some((_, query)) = target.split_once('?') {
            for pair in query.split('&') {
                if let Some(v) = pair.strip_prefix("ms=") {
                    if let Ok(parsed) = v.parse::<u64>() {
                        ms = parsed.min(5_000);
                    }
                }
            }
        }
        thread::sleep(Duration::from_millis(ms));
    }
    let tag = path_only
        .trim_start_matches("/page/")
        .parse::<usize>()
        .unwrap_or(0);
    let body = build_page(tag);
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

pub struct FixtureServer {
    pub base_url: String,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl FixtureServer {
    pub fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let handle = thread::Builder::new()
            .name("p18-perf-fixture".to_string())
            .spawn(move || {
                while !stop_flag.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = thread::Builder::new().spawn(move || handle_conn(stream));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(2));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                }
            })?;
        Ok(Self {
            base_url: format!("http://127.0.0.1:{port}"),
            stop,
            handle: Some(handle),
        })
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

pub fn session_args(sid: &str, extra: Vec<(String, JsonValue)>) -> JsonValue {
    let mut entries = vec![field("session_id", JsonValue::str(sid))];
    entries.extend(extra);
    JsonValue::Object(entries)
}
