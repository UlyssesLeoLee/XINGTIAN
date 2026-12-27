//! AIWEB fixture console: a localhost-only control panel for AI invocation.
//!
//! Controlled in-process fixture only. This is NOT a browser engine, NOT a
//! headless-browser implementation, NOT a security boundary and NOT a
//! sandbox/network/DOM/JS acceptance artifact. It serves a static embedded
//! HTML page and a small JSON API over 127.0.0.1 using only the Rust stdlib.

mod api;
mod contract;
mod http;
mod scenarios;
mod session;
mod transcript;
mod ui;

use std::env;
use std::io::{Read, Write};
use std::net::TcpListener;

fn main() {
    let port = env::var("AIWEB_CONSOLE_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|p| *p > 0)
        .unwrap_or(8787);
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).expect("bind localhost console");
    eprintln!("AIWEB fixture console (NOT a browser) listening on http://{addr}");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let mut raw = Vec::new();
        let mut buf = [0u8; 4096];
        let read = stream.read(&mut buf).unwrap_or(0);
        raw.extend_from_slice(&buf[..read]);
        let request = String::from_utf8_lossy(&raw);
        let response = api::handle_request(&request);
        let bytes = http::render_response(&response);
        let _ = stream.write_all(bytes.as_bytes());
        let _ = stream.flush();
    }
}
