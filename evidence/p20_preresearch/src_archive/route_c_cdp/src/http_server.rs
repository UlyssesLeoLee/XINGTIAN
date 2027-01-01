//! Tiny loopback-only HTTP/1.1 server for deterministic local fixtures.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub struct LoopbackServer {
    pub port: u16,
    pub hits: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

pub fn load_forms_html_fixture() -> (String, bool) {
    let p = Path::new("F:/XINGTIAN/tests/fixtures/forms.html");
    match std::fs::read_to_string(p) {
        Ok(s) => (s, true),
        Err(_) => (
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>fallback</title></head><body><form id=\"f\"><input id=\"name\" value=\"old\"><button id=\"submit\" type=\"submit\">Submit</button></form><p id=\"result\"></p><script>document.querySelector('#f').addEventListener('submit',e=>{e.preventDefault();document.querySelector('#result').textContent=document.querySelector('#name').value;});</script></body></html>".to_string(),
            false,
        ),
    }
}

fn handle_conn(mut stream: TcpStream, hits: &Arc<Mutex<Vec<String>>>, forms_html: &str) {
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .ok();
    let mut buf = Vec::with_capacity(1024);
    let mut b = [0u8; 256];
    loop {
        match stream.read(&mut b) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                buf.extend_from_slice(&b[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 16384 {
                    break;
                }
            }
        }
    }
    let req = String::from_utf8_lossy(&buf);
    let first = req.lines().next().unwrap_or("");
    let path = first.split_whitespace().nth(1).unwrap_or("/");
    let path_only = path.split('?').next().unwrap_or("/").to_string();
    if let Ok(mut h) = hits.lock() {
        h.push(path_only.clone());
    }

    match path_only.as_str() {
        "/" => {
            let body = forms_html.as_bytes();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(body);
        }
        "/second" => {
            let body = b"<!doctype html><html><head><meta charset=\"utf-8\"><title>Route C Second Page</title></head><body><h1 id=\"second-marker\">Second Page</h1></body></html>";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(body);
        }
        _ => {
            let resp = "HTTP/1.1 204 No Content\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes());
        }
    }
    let _ = stream.flush();
}

impl LoopbackServer {
    pub fn start() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        listener
            .set_nonblocking(true)
            .map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let hits = Arc::new(Mutex::new(Vec::new()));
        let stop_c = stop.clone();
        let hits_c = hits.clone();
        let (forms_html, _) = load_forms_html_fixture();
        let handle = thread::spawn(move || {
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => handle_conn(stream, &hits_c, &forms_html),
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Ok(Self { port, hits, stop, handle: Some(handle) })
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for LoopbackServer {
    fn drop(&mut self) {
        self.stop();
    }
}
