//! `aiweb-mcp` executable: MCP stdio server by default, optional loopback Streamable HTTP.

use aiweb_console::headless_http::{connection_header_has_token, HttpRequest, HttpResponse};
use aiweb_console::headless_json::{field, parse_json, JsonValue};
use aiweb_console::headless_pool::HeadlessPool;
use aiweb_console::mcp_protocol::{
    handle_mcp_http_other_method, handle_mcp_http_post, rpc_error, run_stdio_server,
    try_read_mcp_http_request_buffered, McpSessionContext,
};
use aiweb_console::mcp_tools::PoolMcpExecutor;
use std::collections::HashMap;
use std::io::{self, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const DEFAULT_HTTP_PORT: u16 = 8788;
const MAX_HTTP_CONNECTIONS: usize = 64;
const MAX_MCP_REQUESTS_PER_CONNECTION: usize = 512;
const FIRST_HTTP_READ_TIMEOUT_SECS: u64 = 15;
const IDLE_MCP_KEEP_ALIVE_TIMEOUT_SECS: u64 = 10;

fn print_help() {
    println!(
        "aiweb-mcp - XINGTIAN native headless engine MCP server\n\
\n\
USAGE:\n\
  aiweb-mcp [--stdio]                       Run newline-delimited JSON-RPC over stdio (default)\n\
  aiweb-mcp --http [--http-port PORT]       Run loopback Streamable HTTP MCP (default port 8788)\n\
  aiweb-mcp --http-port PORT [--host HOST]  Run Streamable HTTP on PORT (HOST must be loopback)\n\
  aiweb-mcp --help | -h                     Show this help\n\
\n\
ENVIRONMENT:\n\
  AIWEB_MCP_HTTP_PORT   Default HTTP port when --http-port is omitted (default 8788).\n\
  AIWEB_MCP_INIT_URL    Optional initial URL attempted at startup via session_create (LoopbackOnly).\n\
\n\
LOOPBACK / HONESTY BOUNDARY:\n\
  HTTP binds 127.0.0.1 only; non-loopback --host (including 0.0.0.0) is refused with exit code 2.\n\
  Browser Origin headers must be loopback HTTP(S) origins (DNS rebinding defense).\n\
  Engine has NO JavaScript, NO HTTPS/TLS, NO WebSocket, loopback-only HTTP egress, and in-memory-only sessions.\n\
\n\
CLIENT CONFIG (Claude Desktop / WorkBuddy mcpServers JSON, stdio recommended):\n\
  {{\"mcpServers\":{{\"aiweb\":{{\"command\":\"aiweb-mcp.exe\"}}}}}}\n\
  Linux/macOS: {{\"mcpServers\":{{\"aiweb\":{{\"command\":\"/path/to/aiweb-mcp\"}}}}}}\n\
  Streamable HTTP URL: http://127.0.0.1:8788/mcp (start with `aiweb-mcp --http`).\n"
    );
}

struct Cli {
    http: bool,
    port: Option<u16>,
    host: String,
    help: bool,
}

fn parse_cli() -> Result<Cli, String> {
    let mut http = false;
    let mut port: Option<u16> = None;
    let mut host = "127.0.0.1".to_string();
    let mut help = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => help = true,
            "--stdio" => http = false,
            "--http" => http = true,
            "--http-port" => {
                let value = args.next().ok_or("--http-port requires a u16 port value")?;
                let p: u16 = value
                    .parse()
                    .map_err(|_| format!("invalid --http-port '{value}'"))?;
                port = Some(p);
                http = true;
            }
            "--host" => {
                host = args.next().ok_or("--host requires an address value")?;
            }
            _ => {
                if let Some(value) = arg.strip_prefix("--http-port=") {
                    let p: u16 = value
                        .parse()
                        .map_err(|_| format!("invalid --http-port '{value}'"))?;
                    port = Some(p);
                    http = true;
                } else if let Some(value) = arg.strip_prefix("--host=") {
                    host = value.to_string();
                } else {
                    return Err(format!("unknown argument '{arg}' (use --help)"));
                }
            }
        }
    }
    Ok(Cli {
        http,
        port,
        host,
        help,
    })
}

fn host_is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("127.0.0.1")
        || host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host == "[::1]"
}

fn write_simple_error(stream: &mut TcpStream, status: u16, code: &str, message: &str) {
    let body = JsonValue::obj(vec![field(
        "error",
        JsonValue::obj(vec![
            field("code", JsonValue::str(code)),
            field("message", JsonValue::str(message)),
        ]),
    )]);
    let resp = HttpResponse::json(status, &body);
    let _ = stream.write_all(&resp.to_http_bytes());
    let _ = stream.flush();
}

struct ConnectionPermit {
    active: Arc<AtomicUsize>,
}

impl Drop for ConnectionPermit {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
    }
}

fn request_is_initialize(req: &HttpRequest) -> bool {
    req.method == "POST"
        && std::str::from_utf8(&req.body)
            .ok()
            .and_then(|s| parse_json(s).ok())
            .is_some_and(|v| v.get("method").and_then(JsonValue::as_str) == Some("initialize"))
}

fn serve_http_connection(
    stream: TcpStream,
    executor: &PoolMcpExecutor,
    sessions: &Arc<Mutex<HashMap<String, McpSessionContext>>>,
    _permit: ConnectionPermit,
) {
    // MCP Streamable HTTP is CLOSE-BY-DEFAULT for simple session-oriented POST
    // clients that read to EOF without a `Connection` header. Only an explicit
    // `keep-alive` token in `Connection` (and no `close` token) opts a request
    // into persistent reuse; every response carries exact `Content-Length`.
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(stream);
    let mut last_ctx: Option<McpSessionContext> = None;

    for index in 0..MAX_MCP_REQUESTS_PER_CONNECTION {
        let idle_secs = if index == 0 {
            FIRST_HTTP_READ_TIMEOUT_SECS
        } else {
            IDLE_MCP_KEEP_ALIVE_TIMEOUT_SECS
        };
        if reader
            .get_mut()
            .set_read_timeout(Some(Duration::from_secs(idle_secs)))
            .is_err()
        {
            break;
        }

        let req = match try_read_mcp_http_request_buffered(&mut reader) {
            Ok(Some(r)) => r,
            Ok(None) => break, // clean EOF on idle keep-alive: close silently
            Err(e) => {
                if e.kind() != io::ErrorKind::WouldBlock && e.kind() != io::ErrorKind::TimedOut {
                    let resp = rpc_error(
                        &JsonValue::Null,
                        -32600,
                        &format!("Invalid HTTP request: {e}"),
                        None,
                    );
                    let out = HttpResponse::json(400, &resp).with_keep_alive(false);
                    let _ = reader.get_mut().write_all(&out.to_http_bytes());
                    let _ = reader.get_mut().flush();
                }
                break;
            }
        };

        let wants_keep_alive = connection_header_has_token(&req.headers, "keep-alive")
            && !connection_header_has_token(&req.headers, "close");
        let requested_session = req.header("mcp-session-id").map(str::to_string);
        let is_initialize = request_is_initialize(&req);
        let mut ctx = if let Some(key) = &requested_session {
            let map = sessions.lock().unwrap_or_else(|e| e.into_inner());
            map.get(key).cloned().unwrap_or_else(|| McpSessionContext {
                session_id: requested_session.clone(),
                ..McpSessionContext::default()
            })
        } else if is_initialize {
            // A fresh initialize without an explicit session header starts a new
            // session context and lets handle_mcp_http_post mint its session id.
            McpSessionContext::default()
        } else if let Some(base) = last_ctx.clone() {
            // Carry the server-minted session context forward on this connection
            // even if the client omits the mcp-session-id request header.
            if let Some(sid) = &base.session_id {
                let map = sessions.lock().unwrap_or_else(|e| e.into_inner());
                map.get(sid).cloned().unwrap_or(base)
            } else {
                base
            }
        } else {
            McpSessionContext::default()
        };

        let resp: HttpResponse = if req.method == "POST" {
            handle_mcp_http_post(executor, &req, &mut ctx)
        } else {
            handle_mcp_http_other_method(&req)
        };

        {
            let mut map = sessions.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(key) = requested_session.or_else(|| ctx.session_id.clone()) {
                map.insert(key, ctx.clone());
            }
        }
        last_ctx = Some(ctx);

        // Keep-alive only for well-framed non-error responses (200 and 202
        // notifications with Content-Length: 0 included); parse/framing and
        // 4xx/5xx errors are answered with Connection: close.
        let keep_alive =
            wants_keep_alive && resp.status < 400 && index + 1 < MAX_MCP_REQUESTS_PER_CONNECTION;
        let out = resp.with_keep_alive(keep_alive);
        if reader.get_mut().write_all(&out.to_http_bytes()).is_err()
            || reader.get_mut().flush().is_err()
        {
            break;
        }
        if !keep_alive {
            break;
        }
    }
}

fn run_http(pool: HeadlessPool, port: u16) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let bound_port = listener.local_addr()?.port();
    eprintln!("aiweb-mcp Streamable HTTP listening on http://127.0.0.1:{bound_port}/mcp");
    let executor = Arc::new(PoolMcpExecutor(pool));
    let sessions: Arc<Mutex<HashMap<String, McpSessionContext>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let active = Arc::new(AtomicUsize::new(0));

    for incoming in listener.incoming() {
        let mut stream = match incoming {
            Ok(s) => s,
            Err(e) => {
                eprintln!("aiweb-mcp accept error: {e}");
                continue;
            }
        };
        if active.load(Ordering::SeqCst) >= MAX_HTTP_CONNECTIONS {
            write_simple_error(
                &mut stream,
                503,
                "capacity_exceeded",
                "too many concurrent MCP HTTP connections",
            );
            continue;
        }
        active.fetch_add(1, Ordering::SeqCst);
        let exec = Arc::clone(&executor);
        let sessions_cloned = Arc::clone(&sessions);
        let active_cloned = Arc::clone(&active);
        let spawn_result = std::thread::Builder::new()
            .name("aiweb-mcp-http".to_string())
            .spawn(move || {
                let permit = ConnectionPermit {
                    active: active_cloned,
                };
                serve_http_connection(stream, &exec, &sessions_cloned, permit);
            });
        if let Err(e) = spawn_result {
            active.fetch_sub(1, Ordering::SeqCst);
            eprintln!("aiweb-mcp failed to spawn connection thread: {e}");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = match parse_cli() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("aiweb-mcp: {e}");
            return ExitCode::from(2);
        }
    };
    if cli.help {
        print_help();
        return ExitCode::SUCCESS;
    }
    if !host_is_loopback(&cli.host) {
        eprintln!(
            "aiweb-mcp: refusing --host '{}' (including 0.0.0.0): MCP HTTP may bind loopback only to prevent DNS rebinding and unauthorized access",
            cli.host
        );
        return ExitCode::from(2);
    }

    let pool = HeadlessPool::new();
    if let Ok(init_url) = std::env::var("AIWEB_MCP_INIT_URL") {
        if !init_url.trim().is_empty() {
            let args = JsonValue::obj(vec![field("initial_url", JsonValue::str(init_url))]);
            if let Err(err) = pool.execute("session_create", &args) {
                eprintln!(
                    "aiweb-mcp: AIWEB_MCP_INIT_URL pre-navigation warning ({}): {}",
                    err.code, err.message
                );
            }
        }
    }

    if cli.http {
        let port = match cli.port {
            Some(p) => p,
            None => match std::env::var("AIWEB_MCP_HTTP_PORT") {
                Ok(raw) => match raw.parse::<u16>() {
                    Ok(p) => p,
                    Err(_) => {
                        eprintln!("aiweb-mcp: invalid AIWEB_MCP_HTTP_PORT '{raw}'");
                        return ExitCode::from(2);
                    }
                },
                Err(_) => DEFAULT_HTTP_PORT,
            },
        };
        return match run_http(pool, port) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("aiweb-mcp HTTP server failed: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let exec = PoolMcpExecutor(pool);
    match run_stdio_server(&exec) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("aiweb-mcp stdio server error: {e}");
            ExitCode::FAILURE
        }
    }
}
