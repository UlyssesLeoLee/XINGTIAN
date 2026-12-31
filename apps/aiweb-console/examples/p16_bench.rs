//! Reproducible pure-`std` benchmark for headless pool concurrency and local HTTP
//! connection reuse (used for P16 before/after measurements).
//!
//! Run with:
//!   cargo build -p aiweb-console --bins --example p16_bench
//!   cargo run -p aiweb-console --example p16_bench --offline
//!
//! Only loopback sockets are used. The benchmark prints ONE JSON object to stdout.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_json::{field, JsonValue};
use aiweb_console::headless_pool::HeadlessPool;

fn build_page(tag: usize) -> String {
    let mut html = String::from(
        "<!doctype html><html><head><title>bench page</title>\
         <style>.row { color: #222222; margin: 2px; } .lnk { color: #1144aa; }</style></head><body>",
    );
    for i in 0..120 {
        html.push_str(&format!(
            "<div class=\"row\"><a class=\"lnk\" href=\"/page/{}\">link {} item {}</a><span>sample text block {} with content {}</span></div>",
            i % 16,
            tag,
            i,
            i,
            tag * 31 + i
        ));
    }
    html.push_str("</body></html>");
    html
}

fn start_fixture_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind fixture listener");
    let port = listener.local_addr().expect("local_addr").port();
    thread::Builder::new()
        .name("p16-bench-http".to_string())
        .spawn(move || {
            for incoming in listener.incoming() {
                let Ok(mut stream) = incoming else { continue };
                thread::spawn(move || {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 1024];
                    loop {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => {
                                buf.extend_from_slice(&chunk[..n]);
                                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                    break;
                                }
                            }
                        }
                    }
                    let line_end = buf.iter().position(|b| *b == b'\n').unwrap_or(buf.len());
                    let req_line = String::from_utf8_lossy(&buf[..line_end]).to_string();
                    let path = req_line.split_whitespace().nth(1).unwrap_or("/").to_string();
                    if path.starts_with("/slow") {
                        thread::sleep(Duration::from_millis(600));
                    }
                    let tag = path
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
                });
            }
        })
        .expect("spawn fixture server");
    port
}

fn session_args(sid: &str, extra: Vec<(String, JsonValue)>) -> JsonValue {
    let mut entries = vec![field("session_id", JsonValue::str(sid))];
    entries.extend(extra);
    JsonValue::Object(entries)
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .expect("free port bind")
        .local_addr()
        .expect("local_addr")
        .port()
}

fn daemon_bin_path() -> std::path::PathBuf {
    let mut p = std::env::current_exe().expect("current_exe");
    // target/<profile>/examples/p16_bench[.exe] -> target/<profile>/aiweb-browserd[.exe]
    p.pop(); // examples
    p.pop(); // <profile>
    p.push(if cfg!(windows) {
        "aiweb-browserd.exe"
    } else {
        "aiweb-browserd"
    });
    p
}

/// Reads exactly one HTTP/1.1 response from `reader` (status + headers + Content-Length body).
fn read_one_response(reader: &mut BufReader<TcpStream>) -> Option<u16> {
    let mut line = String::new();
    if reader.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let status: u16 = line.split_whitespace().nth(1)?.parse().ok()?;
    let mut content_length = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let trimmed = h.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; content_length];
    reader.read_exact(&mut body).ok()?;
    Some(status)
}

fn main() {
    let port = start_fixture_server();
    let base_url = format!("http://127.0.0.1:{port}");
    let pool = HeadlessPool::new();

    // Pre-create sessions for benchmarks.
    for sid in ["slow_s", "fast_s", "par_0", "par_1", "par_2", "par_3"] {
        pool.execute(
            "session_create",
            &session_args(
                sid,
                vec![field(
                    "initial_url",
                    JsonValue::str(format!("{base_url}/page/0")),
                )],
            ),
        )
        .expect("session_create");
    }

    // 1. Sequential 32 navigate + extract (self-calibration baseline).
    let t = Instant::now();
    for i in 0..32 {
        let sid = format!("par_{}", i % 4);
        pool.execute(
            "navigate",
            &session_args(
                &sid,
                vec![field(
                    "url",
                    JsonValue::str(format!("{base_url}/page/{}", i + 1)),
                )],
            ),
        )
        .expect("seq navigate");
        pool.execute(
            "extract",
            &session_args(
                &sid,
                vec![
                    field("mode", JsonValue::str("text")),
                    field("max_chars", JsonValue::num_u64(400)),
                ],
            ),
        )
        .expect("seq extract");
    }
    let seq_32_ms = t.elapsed().as_secs_f64() * 1000.0;

    // 2. Parallel 4 threads x 8 navigate + extract = 32 operations.
    let t = Instant::now();
    let mut handles = Vec::new();
    for s in 0..4 {
        let p = pool.clone();
        let b = base_url.clone();
        handles.push(thread::spawn(move || {
            let sid = format!("par_{s}");
            for k in 0..8 {
                p.execute(
                    "navigate",
                    &session_args(
                        &sid,
                        vec![field("url", JsonValue::str(format!("{b}/page/{}", k + 20)))],
                    ),
                )
                .expect("par navigate");
                p.execute(
                    "extract",
                    &session_args(
                        &sid,
                        vec![
                            field("mode", JsonValue::str("text")),
                            field("max_chars", JsonValue::num_u64(400)),
                        ],
                    ),
                )
                .expect("par extract");
            }
        }));
    }
    for h in handles {
        h.join().expect("join par thread");
    }
    let par_32_wall_ms = t.elapsed().as_secs_f64() * 1000.0;

    // 3. Slow network fetch in slow_s must not block fast_s navigation.
    let slow_done = Arc::new(AtomicBool::new(false));
    let slow_flag = Arc::clone(&slow_done);
    let p_slow = pool.clone();
    let slow_url = format!("{base_url}/slow");
    let slow_handle = thread::spawn(move || {
        let _ = p_slow.execute(
            "navigate",
            &session_args("slow_s", vec![field("url", JsonValue::str(slow_url))]),
        );
        slow_flag.store(true, Ordering::SeqCst);
    });
    thread::sleep(Duration::from_millis(80));
    let t = Instant::now();
    pool.execute(
        "navigate",
        &session_args(
            "fast_s",
            vec![field(
                "url",
                JsonValue::str(format!("{base_url}/page/fast")),
            )],
        ),
    )
    .expect("fast_s navigate");
    let fast_nav_while_slow_ms = t.elapsed().as_secs_f64() * 1000.0;
    let slow_still_running = !slow_done.load(Ordering::SeqCst);
    slow_handle.join().expect("join slow thread");

    // 4. Long `wait` on slow_s must not head-of-line block fast_s session_info/snapshot.
    let wait_running = Arc::new(AtomicBool::new(true));
    let wflag = Arc::clone(&wait_running);
    let p_wait = pool.clone();
    let wait_handle = thread::spawn(move || {
        let _ = p_wait.execute(
            "wait",
            &session_args("slow_s", vec![field("time_ms", JsonValue::num_u64(1200))]),
        );
        wflag.store(false, Ordering::SeqCst);
    });
    thread::sleep(Duration::from_millis(60));
    let t = Instant::now();
    pool.execute("session_info", &session_args("fast_s", vec![]))
        .expect("fast_s session_info during wait");
    let session_info_during_wait_ms = t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    pool.execute(
        "snapshot",
        &session_args(
            "fast_s",
            vec![
                field("scope", JsonValue::str("viewport")),
                field("max_chars", JsonValue::num_u64(600)),
            ],
        ),
    )
    .expect("fast_s snapshot during wait");
    let snapshot_during_wait_ms = t.elapsed().as_secs_f64() * 1000.0;
    let wait_still_running = wait_running.load(Ordering::SeqCst);
    wait_handle.join().expect("join wait thread");

    // 5. Lightweight op dispatch cost: 1000 session_info calls.
    let t = Instant::now();
    for _ in 0..1000 {
        pool.execute("session_info", &session_args("fast_s", vec![]))
            .expect("session_info bench");
    }
    let thousand_info_us = t.elapsed().as_micros();

    // 6. Real HTTP daemon: Connection: close vs keep-alive connection reuse.
    let dport = free_port();
    let mut child = Command::new(daemon_bin_path())
        .args(["--port", &dport.to_string(), "--host", "127.0.0.1"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn aiweb-browserd (build bins first)");
    for _ in 0..200 {
        if TcpStream::connect(("127.0.0.1", dport)).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }

    let t = Instant::now();
    let mut close_errors = 0u64;
    for _ in 0..100 {
        match TcpStream::connect(("127.0.0.1", dport)) {
            Ok(mut s) => {
                let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                let req = format!("GET /api/v1/sessions HTTP/1.1\r\nHost: 127.0.0.1:{dport}\r\nConnection: close\r\n\r\n");
                if s.write_all(req.as_bytes()).is_err() {
                    close_errors += 1;
                    continue;
                }
                let mut out = Vec::new();
                let _ = s.read_to_end(&mut out);
            }
            Err(_) => close_errors += 1,
        }
    }
    let http_close_100_ms = t.elapsed().as_secs_f64() * 1000.0;

    let t = Instant::now();
    let mut keepalive_conns = 0u64;
    let mut keepalive_failures = 0u64;
    let mut current: Option<(TcpStream, BufReader<TcpStream>)> = None;
    for _ in 0..100 {
        if current.is_none() {
            match TcpStream::connect(("127.0.0.1", dport)) {
                Ok(s) => {
                    keepalive_conns += 1;
                    let _ = s.set_nodelay(true);
                    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                    let r = s.try_clone().expect("try_clone stream");
                    current = Some((s, BufReader::new(r)));
                }
                Err(_) => {
                    keepalive_failures += 1;
                    current = None;
                    continue;
                }
            }
        }
        let ok = if let Some((s, r)) = current.as_mut() {
            let req = format!("GET /api/v1/sessions HTTP/1.1\r\nHost: 127.0.0.1:{dport}\r\nConnection: keep-alive\r\n\r\n");
            s.write_all(req.as_bytes()).is_ok() && matches!(read_one_response(r), Some(200))
        } else {
            false
        };
        if !ok {
            keepalive_failures += 1;
            current = None;
        }
    }
    drop(current);
    let http_keepalive_100_ms = t.elapsed().as_secs_f64() * 1000.0;

    let _ = child.kill();
    let _ = child.wait();

    let round1 = |v: f64| (v * 10.0).round() / 10.0;
    let report = JsonValue::Object(vec![
        field("loopback_only", JsonValue::Bool(true)),
        field(
            "seq_32_nav_extract_ms",
            JsonValue::num_f64(round1(seq_32_ms)),
        ),
        field(
            "par_32_nav_extract_wall_ms",
            JsonValue::num_f64(round1(par_32_wall_ms)),
        ),
        field(
            "parallel_speedup_vs_seq",
            JsonValue::num_f64(round1(seq_32_ms / par_32_wall_ms.max(0.001))),
        ),
        field(
            "fast_nav_while_slow_600ms_fetch_ms",
            JsonValue::num_f64(round1(fast_nav_while_slow_ms)),
        ),
        field(
            "slow_still_running_when_fast_nav_done",
            JsonValue::Bool(slow_still_running),
        ),
        field(
            "session_info_during_1200ms_wait_ms",
            JsonValue::num_f64(round1(session_info_during_wait_ms)),
        ),
        field(
            "snapshot_during_1200ms_wait_ms",
            JsonValue::num_f64(round1(snapshot_during_wait_ms)),
        ),
        field(
            "wait_still_running_when_fast_ops_done",
            JsonValue::Bool(wait_still_running),
        ),
        field(
            "thousand_session_info_us",
            JsonValue::num_u64(thousand_info_us as u64),
        ),
        field(
            "http_close_100_ms",
            JsonValue::num_f64(round1(http_close_100_ms)),
        ),
        field("http_close_errors", JsonValue::num_u64(close_errors)),
        field(
            "http_keepalive_100_ms",
            JsonValue::num_f64(round1(http_keepalive_100_ms)),
        ),
        field(
            "http_keepalive_tcp_connections_used",
            JsonValue::num_u64(keepalive_conns),
        ),
        field(
            "http_keepalive_failures",
            JsonValue::num_u64(keepalive_failures),
        ),
    ]);
    println!("{}", report.to_json_string());
}
