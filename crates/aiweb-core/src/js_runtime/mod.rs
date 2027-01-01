//! uv-style pure-`std` external JavaScript runtime manager and framed JSON IPC client.
//!
//! ## The `uv` analogy
//!
//! Like `uv` (Astral's Python toolchain manager), `aiweb-core` never links a JS
//! engine into its delivery crate. Instead it discovers, stages/caches, verifies,
//! isolates and talks to an external standalone executable (`xt-js-runtime`,
//! built separately with Boa 0.22 in its own non-workspace package):
//!
//! | `uv` managing CPython | `aiweb-core` `js_runtime` managing JS runtime |
//! | --- | --- |
//! | Pure-Rust core never links `libpython` | Pure-`std` `aiweb-core` never links Boa/V8 into its crate |
//! | `python find` precedence (explicit `--python` > env var > managed install dir > `PATH`) | [`resolve_runtime_executable`] precedence (`config.executable` > `XT_JS_RUNTIME` > managed `<root>/<version>/` > `PATH`) |
//! | `uv python install` into versioned cache dir | [`stage_local_runtime`] into `<runtime_root>/<engine_version>/` with idempotent `AlreadyPresent` and `overwrite` swap |
//! | Receipt/metadata + interpreter verification after install | `runtime-receipt.json` + streamed SHA-256 + size check + `--runtime-info` probe after staging |
//! | Clean subprocess env (`PATH` etc.) and isolated child execution | `.env_clear()` + minimal env allowlist + `extra_env` (worker only; probe env excludes `extra_env`) |
//! | `sitecustomize` / bootstrap customization | [`bootstrap_source`] (`xt-js-sitecustomize` v1, tiny JS helper, no DOM) |
//! | Subprocess lifecycle, kill-on-timeout, cleanup on drop | [`JsWorkerHandle`] framed JSON IPC (`--serve`), `hello`/`ping` handshake, kill-on-timeout, `Drop` cleanup, [`JsRuntimePool`] warm pool |
//!
//! ## Protocol & lifecycle
//!
//! - Two-phase handshake: `--runtime-info` one-shot CLI probe (JSON object with
//!   `name`, `engine`, `engine_version`, `protocol_version`, `capabilities`),
//!   followed by an IPC `hello` request after spawning `serve_args` (default `["--serve"]`).
//! - Framing: 4-byte big-endian `u32` byte length + UTF-8 JSON, max 32 MiB
//!   ([`MAX_FRAME_BYTES`]), request IDs strictly matched by [`decode_response`].
//! - Kill-on-timeout: a request timeout kills and reaps the child immediately so
//!   a late response can never be misattributed to a subsequent request ID.
//!
//! ## Honest limits
//!
//! - **OS child process isolation, NOT a sandbox or security boundary**: the child
//!   runs with host OS user privileges; hostile JS inside the child could still
//!   act as that OS user unless an external OS sandbox is applied around it.
//! - **SHA-256 receipt integrity, NOT signatures**: [`verify_managed_installation`]
//!   checks binary SHA-256 and size against a local `runtime-receipt.json` file.
//!   This detects accidental corruption or tampering relative to the receipt; it
//!   does not provide a signature, PKI trust root or protection from someone who
//!   can rewrite both binary and receipt.
//! - **No network listener / no TLS**: IPC is local parent-child stdin/stdout
//!   pipes; this module adds no HTTPS/TLS or network transport of its own.
//! - **Test scope**: test fixtures use compiled fake `rustc` processes to prove
//!   protocol, framing and lifecycle behavior. They do NOT prove Chromium
//!   compatibility, production JavaScript semantics or security acceptance.

pub mod discovery;
pub mod framing;
pub mod install;
pub mod pool;
pub mod sha256;
pub mod worker;

pub use discovery::{parse_runtime_info_json, probe_runtime_info, RuntimeInfo};
pub use framing::{
    decode_response, read_frame, request_envelope, response_envelope_err, response_envelope_ok,
    write_frame,
};
pub use install::{
    managed_runtime_dir, managed_runtime_exe, resolve_runtime_executable,
    resolve_runtime_executable_with, stage_local_runtime, validate_version_component,
    verify_managed_installation, DiscoveryLookup, InstallOutcome,
};
pub use pool::JsRuntimePool;
pub use sha256::{sha256_file, sha256_hex};
pub use worker::JsWorkerHandle;

use std::path::PathBuf;

/// Framed IPC protocol version spoken between `aiweb-core` and `xt-js-runtime`.
pub const PROTOCOL_VERSION: u32 = 1;
/// Maximum frame payload size in bytes (32 MiB — covers Next.js chunks + HTML).
pub const MAX_FRAME_BYTES: usize = 32 * 1024 * 1024;
/// Default expected JS engine (Boa) version.
pub const DEFAULT_ENGINE_VERSION: &str = "0.22.0";
/// Default expected runtime binary identity (`info.name`).
pub const DEFAULT_RUNTIME_NAME: &str = "xt-js-runtime";
/// Environment variable overriding runtime binary discovery path.
pub const RUNTIME_BIN_ENV: &str = "XT_JS_RUNTIME";
/// Environment variable overriding managed runtime cache root directory.
pub const RUNTIME_ROOT_ENV: &str = "XT_RUNTIME_HOME";
/// File name of the JSON installation receipt inside a version directory.
pub const RECEIPT_FILE_NAME: &str = "runtime-receipt.json";
/// Receipt `"format"` discriminator string.
pub const RUNTIME_RECEIPT_FORMAT: &str = "xt-js-runtime-receipt/v1";
/// Name tag of the embedded minimal JS bootstrap.
pub const JS_BOOTSTRAP_NAME: &str = "xt-js-sitecustomize";
/// Version number of the embedded minimal JS bootstrap.
pub const JS_BOOTSTRAP_VERSION: u32 = 1;

/// Configuration for runtime discovery, probing, worker spawning and pooling.
#[derive(Clone, Debug)]
pub struct RuntimeManagerConfig {
    /// Explicit binary path (highest priority, fail-closed if missing).
    pub executable: Option<PathBuf>,
    /// Managed runtime cache root (defaults to `XT_RUNTIME_HOME` or `<cwd>/.xt-runtimes`).
    pub runtime_root: Option<PathBuf>,
    /// Expected `name` field from runtime probe/handshake.
    pub expected_runtime_name: String,
    /// Expected `engine_version` (`""` disables version equality check at spawn).
    pub expected_engine_version: String,
    /// Timeout in ms for `--runtime-info` probe and IPC `hello` handshake.
    pub probe_timeout_ms: u64,
    /// Default caller-side RPC timeout hint in ms.
    pub default_call_timeout_ms: u64,
    /// Desired warm pool capacity (effective capacity is `.max(1)`).
    pub pool_capacity: usize,
    /// Working directory for spawned `--serve` children (`None` = inherit parent cwd).
    pub workdir: Option<PathBuf>,
    /// Extra env pairs passed ONLY to `--serve` children (never to `--runtime-info` probe).
    pub extra_env: Vec<(String, String)>,
    /// Arguments for long-lived server mode (default `["--serve"]`).
    pub serve_args: Vec<String>,
}

impl Default for RuntimeManagerConfig {
    fn default() -> Self {
        Self {
            executable: None,
            runtime_root: None,
            expected_runtime_name: DEFAULT_RUNTIME_NAME.to_string(),
            expected_engine_version: DEFAULT_ENGINE_VERSION.to_string(),
            probe_timeout_ms: 5_000,
            default_call_timeout_ms: 30_000,
            pool_capacity: 4,
            workdir: None,
            extra_env: Vec::new(),
            serve_args: vec!["--serve".to_string()],
        }
    }
}

/// Returns the embedded minimal JS bootstrap source (`bootstrap.js`).
pub fn bootstrap_source() -> &'static str {
    include_str!("bootstrap.js")
}

/// Returns the lowercase SHA-256 hex digest of [`bootstrap_source`].
pub fn bootstrap_sha256() -> String {
    sha256_hex(bootstrap_source().as_bytes())
}
