//! `aiweb-browserd`: localhost-only HTTP daemon for the pure-`std` native
//! HTML/CSS subset engine (`aiweb-core`).
//!
//! Transport: HTTP/1.1 persistent connections (keep-alive by default unless
//! `Connection: close`; HTTP/1.0 opt-in via `Connection: keep-alive`) with exact
//! `Content-Length` request framing on a per-connection `BufReader`, bounded per
//! connection by 512 requests and a 5s idle keep-alive read timeout. Still no
//! WebSocket, no SSE push and no HTTPS/TLS.
//!
//! Honesty boundary: this is NOT Chromium/WebKit compatible, has NO JavaScript,
//! NO HTTPS/TLS and NO WebSocket; outbound HTTP egress defaults to loopback-only
//! (`EgressPolicy::LoopbackOnly`), binding is restricted to `127.0.0.1`, and all
//! sessions/cookies/events live in process memory only (lost on restart, NOT
//! durable audit evidence; OS sandbox = false, security acceptance = false).

use std::env;
use std::io::{BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use aiweb_console::headless_api::handle_request;
use aiweb_console::headless_http::{
    connection_should_keep_alive, try_read_http_request_buf_versioned, HttpResponse,
};
use aiweb_console::headless_json::{field, JsonValue};
use aiweb_console::headless_pool::{HeadlessPool, PoolError};

const MAX_CONCURRENT_CONNECTIONS: usize = 64;
const MAX_REQUESTS_PER_CONNECTION: usize = 512;
const FIRST_REQUEST_TIMEOUT_SECS: u64 = 10;
const IDLE_KEEP_ALIVE_TIMEOUT_SECS: u64 = 5;
const DEFAULT_PORT: u16 = 8790;

const USAGE: &str = "\
aiweb-browserd - localhost-only headless HTTP API for native pure-std subset engine

Usage:
  aiweb-browserd [--port <u16>] [--host 127.0.0.1]

Options:
  --port <u16>   Listening port on 127.0.0.1 (default: env AIWEB_BROWSERD_PORT or 8790)
  --host <ip>    Must be 127.0.0.1 (refuses non-loopback hosts with exit code 2)
  -h, --help     Print this help and exit 0

Environment:
  AIWEB_BROWSERD_PORT      Default port override
  AIWEB_BROWSERD_INIT_URL  Optional initial URL pre-loaded into 'default' session

Boundaries: pure-std HTML/CSS subset + software rasterizer; no JavaScript, no TLS/HTTPS,
loopback-only HTTP egress (plus file:// and about:), in-memory sessions only (NOT durable
audit evidence), no OS sandbox, not a security acceptance artifact.";

fn fail_exit(code: i32, message: &str) -> ! {
    eprintln!("aiweb-browserd error: {message}");
    process::exit(code);
}

fn write_busy_response(stream: &mut TcpStream) {
    let err = PoolError::new(
        "worker_unavailable",
        "concurrent connection limit reached (64)",
    )
    .with_http_status(503)
    .with_retryable(true);
    let body = JsonValue::Object(vec![
        field("ok", JsonValue::Bool(false)),
        field("error", err.to_json()),
    ]);
    let bytes = HttpResponse::json(503, &body).to_http_bytes();
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let _ = stream.write_all(&bytes);
    let _ = stream.flush();
}

fn handle_one_connection(stream: TcpStream, pool: HeadlessPool) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(stream);
    for index in 0..MAX_REQUESTS_PER_CONNECTION {
        let idle_secs = if index == 0 {
            FIRST_REQUEST_TIMEOUT_SECS
        } else {
            IDLE_KEEP_ALIVE_TIMEOUT_SECS
        };
        if reader
            .get_mut()
            .set_read_timeout(Some(Duration::from_secs(idle_secs)))
            .is_err()
        {
            break;
        }
        match try_read_http_request_buf_versioned(&mut reader) {
            Ok(None) => break, // clean EOF at request boundary: close silently
            Ok(Some((req, version))) => {
                let mut keep_alive = connection_should_keep_alive(&version, &req.headers)
                    && index + 1 < MAX_REQUESTS_PER_CONNECTION;
                let mut response = handle_request(&pool, &req);
                if response.status >= 500 {
                    keep_alive = false;
                }
                response.set_connection_keep_alive(keep_alive);
                let bytes = response.to_http_bytes();
                if reader.get_mut().write_all(&bytes).is_err() || reader.get_mut().flush().is_err()
                {
                    break;
                }
                if !keep_alive {
                    break;
                }
            }
            Err(err) => {
                // Framing errors can leave the byte stream desynchronised: send
                // the error with `Connection: close` and close the socket.
                let body = JsonValue::Object(vec![
                    field("ok", JsonValue::Bool(false)),
                    field("error", err.to_json()),
                ]);
                let response = HttpResponse::json(err.http_status, &body).with_keep_alive(false);
                let _ = reader.get_mut().write_all(&response.to_http_bytes());
                let _ = reader.get_mut().flush();
                break;
            }
        }
    }
}

fn main() {
    let mut port_arg: Option<String> = None;
    let mut host_arg: Option<String> = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            "--port" => {
                let Some(v) = args.next() else {
                    fail_exit(2, "--port requires a value");
                };
                port_arg = Some(v);
            }
            "--host" => {
                let Some(v) = args.next() else {
                    fail_exit(2, "--host requires a value");
                };
                host_arg = Some(v);
            }
            _ if arg.starts_with("--port=") => {
                port_arg = Some(arg["--port=".len()..].to_string());
            }
            _ if arg.starts_with("--host=") => {
                host_arg = Some(arg["--host=".len()..].to_string());
            }
            other => fail_exit(2, &format!("unknown argument '{other}' (see --help)")),
        }
    }

    if let Some(host) = &host_arg {
        if host != "127.0.0.1" {
            fail_exit(
                2,
                "only binding 127.0.0.1 is allowed (non-loopback/wildcard hosts refused)",
            );
        }
    }

    let port: u16 = if let Some(p) = port_arg {
        p.parse::<u16>().unwrap_or_else(|_| {
            fail_exit(2, &format!("invalid --port value '{p}'"));
        })
    } else if let Ok(env_port) = env::var("AIWEB_BROWSERD_PORT") {
        if env_port.trim().is_empty() {
            DEFAULT_PORT
        } else {
            env_port.trim().parse::<u16>().unwrap_or_else(|_| {
                fail_exit(
                    2,
                    &format!("invalid AIWEB_BROWSERD_PORT value '{env_port}'"),
                );
            })
        }
    } else {
        DEFAULT_PORT
    };

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .unwrap_or_else(|e| fail_exit(1, &format!("failed to bind 127.0.0.1:{port}: {e}")));
    let local_addr = listener
        .local_addr()
        .map(|a| a.to_string())
        .unwrap_or_else(|_| format!("127.0.0.1:{port}"));

    eprintln!(
        "aiweb-browserd listening on http://{local_addr} (pure-std HTML/CSS subset; no JS; no HTTPS/TLS; loopback-only HTTP egress; in-memory sessions only, NOT durable audit evidence)"
    );

    let pool = HeadlessPool::new();
    if let Ok(init_url) = env::var("AIWEB_BROWSERD_INIT_URL") {
        if !init_url.trim().is_empty() {
            let init_args = JsonValue::Object(vec![
                field("session_id", JsonValue::str("default")),
                field("label", JsonValue::str("Default session")),
                field("initial_url", JsonValue::str(init_url.trim())),
            ]);
            match pool.execute("session_create", &init_args) {
                Ok(_) => eprintln!("preloaded initial URL into default session"),
                Err(err) => eprintln!("warning: failed to preload AIWEB_BROWSERD_INIT_URL: {err}"),
            }
        }
    }

    let active = Arc::new(AtomicUsize::new(0));
    for incoming in listener.incoming() {
        match incoming {
            Ok(mut stream) => {
                if active.load(Ordering::SeqCst) >= MAX_CONCURRENT_CONNECTIONS {
                    write_busy_response(&mut stream);
                    continue;
                }
                active.fetch_add(1, Ordering::SeqCst);
                let pool_handle = pool.clone();
                let active_ref = Arc::clone(&active);
                let spawn_res = thread::Builder::new()
                    .name("aiweb-browserd-conn".to_string())
                    .spawn(move || {
                        handle_one_connection(stream, pool_handle);
                        active_ref.fetch_sub(1, Ordering::SeqCst);
                    });
                if let Err(e) = spawn_res {
                    active.fetch_sub(1, Ordering::SeqCst);
                    eprintln!("failed to spawn connection thread: {e}");
                }
            }
            Err(e) => {
                eprintln!("accept error: {e}");
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
