//! AIWEB fixture console: a localhost-only control panel for AI invocation.
//!
//! Legacy P5-P9 fixture control-panel binary (`aiweb-console`). It serves a static
//! embedded HTML page and fixture JSON API over 127.0.0.1 using only the Rust stdlib;
//! this binary itself is a fixture panel, NOT a browser engine, NOT a security
//! boundary and NOT a sandbox/network/DOM/JS acceptance artifact.
//!
//! Scope clarification: the library target `aiweb_console` in the SAME package
//! (see `src/lib.rs`) additionally hosts the P15 native HTML/CSS-subset headless
//! pool, REST/WebDriver and MCP surfaces. Its `mod` declarations below are kept
//! for the binary unit-test target used by the official red-green gate (#55/#59/#60).

mod api;
mod contract;
mod http;
mod scenarios;
mod session;
mod trace;
mod transcript;
mod ui;

use std::env;
use std::io::Write;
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
        let Some(request) = http::read_request(&mut stream) else {
            continue;
        };
        let response = api::handle_request(&request);
        let bytes = http::render_response(&response);
        let _ = stream.write_all(bytes.as_bytes());
        let _ = stream.flush();
    }
}
