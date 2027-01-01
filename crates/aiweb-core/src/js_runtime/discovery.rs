//! Runtime metadata model and `--runtime-info` child process probe.

use crate::json::{field, parse_json, JsonValue};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const PROBE_STDOUT_CAP: usize = 4 * 1024 * 1024;
const PROBE_STDERR_CAP: usize = 1024 * 1024;

/// Metadata reported by `<runtime> --runtime-info`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeInfo {
    /// Runtime executable identity (default `xt-js-runtime`).
    pub name: String,
    /// JS engine family (e.g. `boa`).
    pub engine: String,
    /// Engine version string (also used as managed version directory name).
    pub engine_version: String,
    /// IPC protocol version supported by the runtime.
    pub protocol_version: u32,
    /// Optional runtime feature/capability tags.
    pub capabilities: Vec<String>,
}

impl RuntimeInfo {
    /// Serializes metadata to a JSON object.
    pub fn to_json(&self) -> JsonValue {
        JsonValue::obj(vec![
            field("name", JsonValue::str(&self.name)),
            field("engine", JsonValue::str(&self.engine)),
            field("engine_version", JsonValue::str(&self.engine_version)),
            field(
                "protocol_version",
                JsonValue::num_u64(u64::from(self.protocol_version)),
            ),
            field(
                "capabilities",
                JsonValue::arr(self.capabilities.iter().map(JsonValue::str).collect()),
            ),
        ])
    }

    /// Validates and converts a JSON value into `RuntimeInfo`.
    pub fn from_json(v: &JsonValue) -> Result<Self, String> {
        if !v.is_object() {
            return Err("runtime_info_invalid: expected JSON object".to_string());
        }
        let non_empty_str = |key: &str| -> Result<String, String> {
            let s = v
                .get(key)
                .and_then(JsonValue::as_str)
                .ok_or_else(|| format!("runtime_info_invalid: missing string {key}"))?;
            if s.is_empty() {
                return Err(format!("runtime_info_invalid: empty {key}"));
            }
            Ok(s.to_string())
        };
        let name = non_empty_str("name")?;
        let engine = non_empty_str("engine")?;
        let engine_version = non_empty_str("engine_version")?;
        let proto = v
            .get("protocol_version")
            .and_then(JsonValue::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| "runtime_info_invalid: invalid protocol_version".to_string())?;
        let capabilities = match v.get("capabilities") {
            None => Vec::new(),
            Some(c) => {
                let items = c.as_array().ok_or_else(|| {
                    "runtime_info_invalid: capabilities must be array".to_string()
                })?;
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(
                        item.as_str()
                            .ok_or_else(|| {
                                "runtime_info_invalid: capability must be string".to_string()
                            })?
                            .to_string(),
                    );
                }
                out
            }
        };
        Ok(Self {
            name,
            engine,
            engine_version,
            protocol_version: proto,
            capabilities,
        })
    }
}

/// Parses strict JSON text (`trim`med) into `RuntimeInfo`.
pub fn parse_runtime_info_json(raw: &str) -> Result<RuntimeInfo, String> {
    let v = parse_json(raw.trim()).map_err(|e| format!("runtime_info_json_parse_failed: {e}"))?;
    RuntimeInfo::from_json(&v)
}

/// Applies the minimal cross-platform environment allowlist to a `.env_clear()` command.
///
/// Used by both `--runtime-info` probes and long-lived `--serve` workers so the
/// child never inherits the parent's full environment (secrets, tokens, proxy vars).
pub(crate) fn apply_clean_env(cmd: &mut Command) {
    if let Some(v) = std::env::var_os("PATH") {
        cmd.env("PATH", v);
    }
    #[cfg(windows)]
    for key in ["SystemRoot", "TEMP", "TMP"] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    #[cfg(not(windows))]
    if let Some(v) = std::env::var_os("TMPDIR") {
        cmd.env("TMPDIR", v);
    }
}

fn read_pipe_bounded<R: Read>(mut pipe: R, cap: usize, out: &mut Vec<u8>) {
    let mut buf = [0u8; 8192];
    loop {
        match pipe.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                // Drain everything so the child never blocks on a full pipe, but
                // only retain up to `cap` bytes in memory.
                let room = cap.saturating_sub(out.len());
                if room > 0 {
                    out.extend_from_slice(&buf[..n.min(room)]);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

/// Spawns `<exe> --runtime-info` under a clean minimal environment with a bounded timeout.
///
/// Stdout (4 MiB cap) and stderr (1 MiB cap) are drained continuously on reader
/// threads so pipe buffers never fill. On timeout the child is killed and reaped.
pub fn probe_runtime_info(exe: &Path, timeout_ms: u64) -> Result<RuntimeInfo, String> {
    let mut cmd = Command::new(exe);
    cmd.arg("--runtime-info")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_clear();
    apply_clean_env(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("js_runtime_probe_spawn_failed: {e}"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_handle = thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(pipe) = stdout {
            read_pipe_bounded(pipe, PROBE_STDOUT_CAP, &mut out);
        }
        out
    });
    let stderr_handle = thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(pipe) = stderr {
            read_pipe_bounded(pipe, PROBE_STDERR_CAP, &mut out);
        }
        out
    });

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(50));
    let mut status_opt = None;
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                status_opt = Some(status);
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    break;
                }
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(format!("js_runtime_probe_wait_failed: {e}"));
            }
        }
    }

    if timed_out {
        let _ = child.kill();
        let _ = child.wait();
        let _ = stdout_handle.join();
        let _ = stderr_handle.join();
        return Err("js_runtime_probe_timeout".to_string());
    }

    let stdout_bytes = stdout_handle.join().unwrap_or_default();
    let stderr_bytes = stderr_handle.join().unwrap_or_default();
    let status = status_opt.expect("status captured when not timed out");
    if !status.success() {
        let stderr_text = String::from_utf8_lossy(&stderr_bytes);
        let preview: String = stderr_text.chars().take(512).collect();
        return Err(format!(
            "js_runtime_probe_exit_failed: code={:?} stderr={preview}",
            status.code()
        ));
    }
    let stdout_text =
        String::from_utf8(stdout_bytes).map_err(|_| "js_runtime_probe_non_utf8".to_string())?;
    parse_runtime_info_json(stdout_text.trim())
}
