//! Isolated `--serve` child process lifecycle and framed JSON-RPC client.

use crate::json::{field, JsonValue};
use std::collections::VecDeque;
use std::fmt;
use std::io::Read;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::discovery::{apply_clean_env, probe_runtime_info};
use super::framing::{decode_response, read_frame, request_envelope, write_frame};
use super::{resolve_runtime_executable, RuntimeManagerConfig, PROTOCOL_VERSION};

/// Bounded stderr tail buffer capacity (last 64 KiB retained).
const STDERR_RING_CAP: usize = 64 * 1024;
/// Bounded number of decoded response frames buffered before applying backpressure.
const FRAME_CHANNEL_CAP: usize = 8;
/// Allowlist of explicit `--serve` child arguments (ADV-08). An empty
/// `serve_args` is equivalent to `["--serve"]`; anything else is rejected
/// before spawning so `--self-test <arbitrary path>` cannot be injected.
const ALLOWED_SERVE_ARGS: &[&str] = &["--serve"];

fn validate_serve_args(args: &[String]) -> Result<(), String> {
    for arg in args {
        if !ALLOWED_SERVE_ARGS.contains(&arg.as_str()) {
            return Err(format!(
                "js_runtime_invalid_serve_args: argument not in allowlist: {arg}"
            ));
        }
    }
    Ok(())
}

type FrameMsg = Result<Option<JsonValue>, String>;

/// Handle to a spawned external JS runtime `--serve` child process.
///
/// Lifecycle guarantees:
/// - Environment is `.env_clear()` + minimal allowlist + `config.extra_env`.
/// - Stdout frames are decoded on a reader thread feeding a bounded 8-frame
///   `sync_channel` so a slow host caller exerts pipe backpressure on the child.
/// - Stderr is drained continuously into a 64 KiB ring so verbose child stderr
///   can never deadlock pipe IO.
/// - Request timeout kills and reaps the child (`mark_broken_and_kill`) so a late
///   response can never desynchronize subsequent request IDs.
/// - `Drop` closes stdin, kills/reaps the child, drops the frame receiver and
///   joins IO threads without blocking indefinitely.
pub struct JsWorkerHandle {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Option<Receiver<FrameMsg>>,
    stderr_ring: Arc<Mutex<VecDeque<u8>>>,
    next_id: u64,
    healthy: bool,
    child_done: bool,
    reader_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for JsWorkerHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JsWorkerHandle")
            .field("pid", &self.child.id())
            .field("healthy", &self.healthy)
            .field("child_done", &self.child_done)
            .field("next_id", &self.next_id)
            .finish()
    }
}

fn stderr_preview(ring: &Mutex<VecDeque<u8>>, max_chars: usize) -> String {
    let bytes: Vec<u8> = {
        let guard = ring.lock().unwrap_or_else(|e| e.into_inner());
        guard.iter().copied().collect()
    };
    let text = String::from_utf8_lossy(&bytes);
    let chars: Vec<char> = text.chars().collect();
    chars[chars.len().saturating_sub(max_chars)..]
        .iter()
        .collect()
}

impl JsWorkerHandle {
    /// Discovers, probes and spawns a `--serve` runtime child, completing the
    /// IPC `hello` handshake before returning a healthy handle.
    pub fn spawn(config: &RuntimeManagerConfig) -> Result<Self, String> {
        validate_serve_args(&config.serve_args)?;
        let exe = resolve_runtime_executable(config)?;
        let info = probe_runtime_info(&exe, config.probe_timeout_ms)?;
        if info.name != config.expected_runtime_name {
            return Err(format!(
                "js_runtime_name_mismatch: expected={} got={}",
                config.expected_runtime_name, info.name
            ));
        }
        if info.protocol_version != PROTOCOL_VERSION {
            return Err(format!(
                "js_runtime_protocol_version_mismatch: expected={} got={}",
                PROTOCOL_VERSION, info.protocol_version
            ));
        }
        if !config.expected_engine_version.is_empty()
            && info.engine_version != config.expected_engine_version
        {
            return Err(format!(
                "js_runtime_engine_version_mismatch: expected={} got={}",
                config.expected_engine_version, info.engine_version
            ));
        }

        let default_serve_args = ["--serve".to_string()];
        let serve_args: &[String] = if config.serve_args.is_empty() {
            &default_serve_args
        } else {
            &config.serve_args
        };
        let mut cmd = Command::new(&exe);
        cmd.args(serve_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_clear();
        apply_clean_env(&mut cmd);
        for (k, v) in &config.extra_env {
            cmd.env(k, v);
        }
        if let Some(wd) = &config.workdir {
            cmd.current_dir(wd);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("js_runtime_spawn_failed: {e}"))?;

        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "js_runtime_missing_stdout".to_string())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "js_runtime_missing_stderr".to_string())?;

        let stderr_ring = Arc::new(Mutex::new(VecDeque::new()));
        let stderr_ring_thread = Arc::clone(&stderr_ring);
        let stderr_thread = thread::spawn(move || drain_stderr(stderr, stderr_ring_thread));

        let (tx, rx) = mpsc::sync_channel::<FrameMsg>(FRAME_CHANNEL_CAP);
        let reader_thread = thread::spawn(move || run_stdout_reader(stdout, tx));

        let mut worker = Self {
            child,
            stdin,
            rx: Some(rx),
            stderr_ring,
            next_id: 1,
            healthy: true,
            child_done: false,
            reader_thread: Some(reader_thread),
            stderr_thread: Some(stderr_thread),
        };

        let hello_params = JsonValue::obj(vec![field(
            "protocol_version",
            JsonValue::num_u64(u64::from(PROTOCOL_VERSION)),
        )]);
        let hello = worker.call("hello", hello_params, config.probe_timeout_ms)?;
        let proto_ok = hello.get("protocol_version").and_then(JsonValue::as_u64)
            == Some(u64::from(PROTOCOL_VERSION));
        if !hello.is_object() || !proto_ok {
            return Err("js_runtime_hello_protocol_mismatch".to_string());
        }
        // If the server reports engine_version in hello, it must agree with config.
        if let Some(ev) = hello.get("engine_version") {
            if let Some(ev_str) = ev.as_str() {
                if !config.expected_engine_version.is_empty()
                    && ev_str != config.expected_engine_version
                {
                    return Err(format!(
                        "js_runtime_hello_engine_version_mismatch: expected={} got={ev_str}",
                        config.expected_engine_version
                    ));
                }
            }
        }
        Ok(worker)
    }

    /// OS process ID of the child runtime.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Whether the worker is still marked healthy (no timeout, crash or protocol desync).
    pub fn is_healthy(&self) -> bool {
        self.healthy
    }

    /// Checks health flag plus `try_wait()` liveness of the child process.
    pub fn is_alive(&mut self) -> bool {
        self.healthy && matches!(self.child.try_wait(), Ok(None))
    }

    /// Returns the retained stderr ring buffer (at most 64 KiB) lossily decoded as UTF-8.
    pub fn stderr_tail(&self) -> String {
        stderr_preview(&self.stderr_ring, STDERR_RING_CAP)
    }

    fn mark_broken_and_kill(&mut self) {
        self.healthy = false;
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.child_done = true;
        self.stdin.take();
    }

    fn disconnected_error(&self, detail: &str) -> String {
        // Give the stderr drain thread a brief moment to finish reading
        // already-piped crash output (bounded so errors stay fast).
        thread::sleep(Duration::from_millis(10));
        let tail = stderr_preview(&self.stderr_ring, 512);
        format!("js_runtime_disconnected: {detail} stderr_tail={tail}")
    }

    /// Sends one framed JSON-RPC request and waits up to `timeout_ms` for its reply.
    ///
    /// Timeout kills and reaps the child (preventing late-response ID desync).
    /// Remote errors (`ok: false`) return `Err("js_runtime_remote_error: ...")`
    /// without killing the worker. Transport disconnects, malformed responses
    /// and response `id` mismatches mark the worker unhealthy and kill the child.
    pub fn call(
        &mut self,
        method: &str,
        params: JsonValue,
        timeout_ms: u64,
    ) -> Result<JsonValue, String> {
        if !self.healthy {
            return Err("js_runtime_worker_unhealthy".to_string());
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let frame = request_envelope(id, method, params);

        let write_result = match self.stdin.as_mut() {
            Some(stdin) => write_frame(stdin, &frame),
            None => Err("stdin_closed".to_string()),
        };
        if let Err(e) = write_result {
            self.mark_broken_and_kill();
            return Err(format!("js_runtime_write_failed: {e}"));
        }

        let received = match self.rx.as_ref() {
            Some(rx) => rx.recv_timeout(Duration::from_millis(timeout_ms.max(1))),
            None => return Err("js_runtime_worker_unhealthy".to_string()),
        };
        match received {
            Ok(Ok(Some(v))) => match decode_response(id, &v) {
                Ok(result) => Ok(result),
                Err(e) if e.starts_with("js_runtime_remote_error:") => Err(e),
                Err(e) => {
                    // Protocol/id mismatch: stream sync can no longer be trusted.
                    self.mark_broken_and_kill();
                    Err(e)
                }
            },
            Ok(Ok(None)) => {
                self.mark_broken_and_kill();
                Err(self.disconnected_error("eof"))
            }
            Ok(Err(e)) => {
                self.mark_broken_and_kill();
                Err(self.disconnected_error(&e))
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.mark_broken_and_kill();
                Err(self.disconnected_error("channel_disconnected"))
            }
            Err(RecvTimeoutError::Timeout) => {
                self.mark_broken_and_kill();
                Err(format!(
                    "js_runtime_request_timeout: method={method} timeout_ms={timeout_ms}"
                ))
            }
        }
    }

    /// Calls the `ping` method and maps any success result to `Ok(())`.
    pub fn ping(&mut self, timeout_ms: u64) -> Result<(), String> {
        self.call("ping", JsonValue::obj(vec![]), timeout_ms)
            .map(|_| ())
    }

    /// Graceful shutdown: best-effort `shutdown` RPC, closes stdin, waits up to
    /// 1s, kills if still running, reaps child and joins IO threads.
    ///
    /// Returns `Err` when the child does not exit cleanly with code 0 (ADV-01):
    /// a nonzero exit code, signal termination, or kill-on-timeout is never
    /// treated as a successful normal shutdown.
    pub fn shutdown(mut self) -> Result<(), String> {
        let rpc_result = self.call("shutdown", JsonValue::obj(vec![]), 1000);
        self.stdin.take();
        let deadline = Instant::now() + Duration::from_millis(1000);
        let mut wait_status: Option<std::process::ExitStatus> = None;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    wait_status = Some(status);
                    self.child_done = true;
                    break;
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        break;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
        self.healthy = false;
        if !self.child_done {
            let _ = self.child.kill();
            let _ = self.child.wait();
            self.child_done = true;
            return Err("js_runtime_shutdown_timeout: killed unresponsive child".to_string());
        }
        match wait_status.and_then(|s| s.code()) {
            Some(0) => rpc_result.map(|_| ()),
            Some(code) => Err(format!(
                "js_runtime_abnormal_exit: exit_code={code} stderr_tail={}",
                stderr_preview(&self.stderr_ring, 512)
            )),
            None => Err(format!(
                "js_runtime_abnormal_exit: terminated_by_signal stderr_tail={}",
                stderr_preview(&self.stderr_ring, 512)
            )),
        }
    }
}

fn run_stdout_reader(stdout: ChildStdout, tx: mpsc::SyncSender<FrameMsg>) {
    let mut reader = std::io::BufReader::new(stdout);
    loop {
        let msg = read_frame(&mut reader);
        let terminal = !matches!(msg, Ok(Some(_)));
        if tx.send(msg).is_err() || terminal {
            break;
        }
    }
}

fn drain_stderr(stderr: std::process::ChildStderr, ring: Arc<Mutex<VecDeque<u8>>>) {
    let mut reader = stderr;
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let mut guard = ring.lock().unwrap_or_else(|e| e.into_inner());
                for &b in &buf[..n] {
                    if guard.len() == STDERR_RING_CAP {
                        guard.pop_front();
                    }
                    guard.push_back(b);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

impl Drop for JsWorkerHandle {
    fn drop(&mut self) {
        // Close stdin first so a cooperative child exits on EOF.
        self.stdin.take();
        if !self.child_done {
            let _ = self.child.kill();
            let _ = self.child.wait();
            self.child_done = true;
        }
        self.healthy = false;
        // Drop receiver BEFORE joining: unblocks a reader thread blocked on a
        // full bounded channel, and child death closes pipes -> EOF.
        self.rx = None;
        if let Some(h) = self.reader_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.stderr_thread.take() {
            let _ = h.join();
        }
    }
}
