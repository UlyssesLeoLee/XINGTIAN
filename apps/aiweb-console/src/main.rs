//! AIWEB fixture console: a localhost-only control panel for AI invocation.
//!
//! Legacy P5-P9 fixture control-panel binary (`aiweb-console`). It serves a static
//! embedded HTML page and fixture JSON API over 127.0.0.1 using only the Rust stdlib;
//! this binary itself is a fixture panel, NOT a browser engine, NOT a security
//! boundary and NOT a sandbox/network/DOM/JS acceptance artifact.
//!
//! P18-04 S2: module tree now links the shared `aiweb_console` library target
//! instead of re-declaring `mod` copies for `--bin` unit tests; console `ui`
//! unit tests run under `--lib` in the red-green gate (`"lib": true`).

use aiweb_console::{api, http};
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
