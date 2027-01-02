//! Managed runtime layout, uv-style discovery precedence, SHA-256 receipt
//! verification and local staging into the runtime cache.

use crate::json::{field, parse_json, JsonValue};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::discovery::{probe_runtime_info, RuntimeInfo};
use super::sha256::sha256_file;
use super::{
    RuntimeManagerConfig, PROTOCOL_VERSION, RECEIPT_FILE_NAME, RUNTIME_BIN_ENV,
    RUNTIME_RECEIPT_FORMAT, RUNTIME_ROOT_ENV,
};

/// Result of [`stage_local_runtime`] indicating whether a copy was newly staged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallOutcome {
    /// New runtime binary and receipt were staged into the managed cache.
    Installed,
    /// Identical, receipt-verified runtime was already present (idempotent).
    AlreadyPresent,
}

/// Explicit lookup sources for discovery (dependency-injected so tests never
/// mutate global process environment variables).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryLookup {
    /// Value of `XT_JS_RUNTIME` (if set).
    pub env_bin: Option<OsString>,
    /// Value of `XT_RUNTIME_HOME` (if set).
    pub env_root: Option<OsString>,
    /// Search directories from `PATH`.
    pub path_dirs: Vec<PathBuf>,
}

impl DiscoveryLookup {
    /// Captures discovery inputs from the current process environment.
    pub fn from_env() -> Self {
        Self {
            env_bin: std::env::var_os(RUNTIME_BIN_ENV),
            env_root: std::env::var_os(RUNTIME_ROOT_ENV),
            path_dirs: std::env::var_os("PATH")
                .map(|p| std::env::split_paths(&p).collect())
                .unwrap_or_default(),
        }
    }
}

/// Validates that `engine_version` is a single safe path component (no separators or `..`).
pub fn validate_version_component(engine_version: &str) -> Result<(), String> {
    if engine_version.is_empty() || engine_version == "." || engine_version.contains("..") {
        return Err(format!(
            "js_runtime_invalid_version_component: {engine_version}"
        ));
    }
    if !engine_version
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
    {
        return Err(format!(
            "js_runtime_invalid_version_component: {engine_version}"
        ));
    }
    Ok(())
}

/// Canonical managed version directory `<runtime_root>/<engine_version>`.
pub fn managed_runtime_dir(runtime_root: &Path, engine_version: &str) -> PathBuf {
    runtime_root.join(engine_version)
}

/// Canonical managed executable path `<runtime_root>/<engine_version>/xt-js-runtime[.exe]`.
pub fn managed_runtime_exe(runtime_root: &Path, engine_version: &str) -> PathBuf {
    managed_runtime_dir(runtime_root, engine_version)
        .join(format!("xt-js-runtime{}", std::env::consts::EXE_SUFFIX))
}

fn receipt_path_for(exe: &Path) -> Result<PathBuf, String> {
    exe.parent()
        .map(|dir| dir.join(RECEIPT_FILE_NAME))
        .ok_or_else(|| "js_runtime_receipt_missing_parent".to_string())
}

fn is_lowercase_hex(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Verifies the installation receipt, binary SHA-256 and byte size for a managed runtime.
///
/// Scope: SHA-256 detects accidental corruption or tampering relative to the local
/// receipt file. It is NOT a cryptographic signature or a remote trust root.
pub fn verify_managed_installation(
    exe: &Path,
    expected_engine_version: &str,
) -> Result<(), String> {
    validate_version_component(expected_engine_version)?;
    let parent_name = exe.parent().and_then(Path::file_name);
    if parent_name != Some(OsStr::new(expected_engine_version)) {
        return Err("js_runtime_receipt_version_dir_mismatch".to_string());
    }
    if !exe.is_file() {
        return Err(format!("js_runtime_managed_exe_missing: {}", exe.display()));
    }
    let receipt_file = receipt_path_for(exe)?;
    let raw = fs::read_to_string(&receipt_file)
        .map_err(|e| format!("js_runtime_receipt_read_failed: {e}"))?;
    let v = parse_json(&raw).map_err(|e| format!("js_runtime_receipt_invalid_json: {e}"))?;
    if !v.is_object() {
        return Err("js_runtime_receipt_invalid".to_string());
    }
    if v.get("format").and_then(JsonValue::as_str) != Some(RUNTIME_RECEIPT_FORMAT) {
        return Err("js_runtime_receipt_format_mismatch".to_string());
    }
    if v.get("engine_version").and_then(JsonValue::as_str) != Some(expected_engine_version) {
        return Err("js_runtime_receipt_version_mismatch".to_string());
    }
    if v.get("protocol_version").and_then(JsonValue::as_u64) != Some(u64::from(PROTOCOL_VERSION)) {
        return Err("js_runtime_receipt_protocol_mismatch".to_string());
    }
    let expected_sha = v
        .get("sha256")
        .and_then(JsonValue::as_str)
        .filter(|s| is_lowercase_hex(s))
        .ok_or_else(|| "js_runtime_receipt_invalid_sha256".to_string())?;
    let expected_size = v
        .get("size_bytes")
        .and_then(JsonValue::as_u64)
        .ok_or_else(|| "js_runtime_receipt_invalid_size".to_string())?;

    let actual_sha =
        sha256_file(exe).map_err(|e| format!("js_runtime_receipt_hash_failed: {e}"))?;
    if actual_sha != expected_sha {
        return Err("js_runtime_receipt_sha256_mismatch".to_string());
    }
    let actual_size = fs::metadata(exe)
        .map_err(|e| format!("js_runtime_receipt_stat_failed: {e}"))?
        .len();
    if actual_size != expected_size {
        return Err("js_runtime_receipt_size_mismatch".to_string());
    }
    Ok(())
}

/// Resolves the runtime binary path using real process environment discovery inputs.
pub fn resolve_runtime_executable(config: &RuntimeManagerConfig) -> Result<PathBuf, String> {
    let lookup = DiscoveryLookup::from_env();
    resolve_runtime_executable_with(config, &lookup)
}

/// Resolves the runtime executable with explicit, injectable discovery sources.
///
/// Precedence (uv `python find` analog):
/// 1. `config.executable` (fail-closed if missing — never falls back).
/// 2. `lookup.env_bin` (`XT_JS_RUNTIME`; fail-closed if missing).
/// 3. Managed runtime cache (`config.runtime_root` or `lookup.env_root` or
///    `<cwd>/.xt-runtimes`) candidate — receipt + SHA-256 verified before use
///    (tampered managed binaries are REFUSED, never silently bypassed).
/// 4. `lookup.path_dirs` search for `xt-js-runtime` (with and without `EXE_SUFFIX`).
pub fn resolve_runtime_executable_with(
    config: &RuntimeManagerConfig,
    lookup: &DiscoveryLookup,
) -> Result<PathBuf, String> {
    if let Some(p) = &config.executable {
        if p.is_file() {
            return Ok(p.clone());
        }
        return Err(format!(
            "js_runtime_explicit_executable_missing: {}",
            p.display()
        ));
    }

    if let Some(raw) = lookup.env_bin.as_ref().filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Ok(p);
        }
        return Err(format!(
            "js_runtime_env_executable_missing: {}",
            p.display()
        ));
    }

    let root = config
        .runtime_root
        .clone()
        .or_else(|| {
            lookup
                .env_root
                .as_ref()
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(".xt-runtimes")
        });
    validate_version_component(&config.expected_engine_version)?;
    let candidate = managed_runtime_exe(&root, &config.expected_engine_version);
    if candidate.is_file() {
        verify_managed_installation(&candidate, &config.expected_engine_version)?;
        return Ok(candidate);
    }

    let suffix_name = format!("xt-js-runtime{}", std::env::consts::EXE_SUFFIX);
    for dir in &lookup.path_dirs {
        let with_suffix = dir.join(&suffix_name);
        if with_suffix.is_file() {
            return Ok(with_suffix);
        }
        let bare = dir.join("xt-js-runtime");
        if bare != with_suffix && bare.is_file() {
            return Ok(bare);
        }
    }
    Err("js_runtime_not_found".to_string())
}

fn unique_tag() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn build_receipt(info: &RuntimeInfo, sha: &str, size: u64) -> JsonValue {
    JsonValue::obj(vec![
        field("format", JsonValue::str(RUNTIME_RECEIPT_FORMAT)),
        field("engine", JsonValue::str(&info.engine)),
        field("engine_version", JsonValue::str(&info.engine_version)),
        field(
            "protocol_version",
            JsonValue::num_u64(u64::from(PROTOCOL_VERSION)),
        ),
        field("sha256", JsonValue::str(sha)),
        field("size_bytes", JsonValue::num_u64(size)),
        field("staged_at_unix_ms", JsonValue::num_u64(unix_now_ms())),
    ])
}

/// Stages a verified local runtime binary + receipt into the managed cache root.
///
/// Never stages an unverifiable binary: `source_exe` must pass `--runtime-info`
/// probing with matching `protocol_version`. Identical, verified installs are
/// idempotent (`AlreadyPresent`). Conflicting installs require `overwrite = true`,
/// which swaps directories via backup-rename and restores the previous valid
/// installation on any post-install verification failure before cleaning up.
pub fn stage_local_runtime(
    source_exe: &Path,
    runtime_root: &Path,
    overwrite: bool,
) -> Result<(PathBuf, InstallOutcome), String> {
    if !source_exe.is_file() {
        return Err(format!(
            "js_runtime_stage_source_missing: {}",
            source_exe.display()
        ));
    }
    let info = probe_runtime_info(source_exe, 10_000)?;
    if info.protocol_version != PROTOCOL_VERSION {
        return Err("js_runtime_protocol_version_unsupported".to_string());
    }
    validate_version_component(&info.engine_version)?;

    let src_sha =
        sha256_file(source_exe).map_err(|e| format!("js_runtime_stage_hash_failed: {e}"))?;
    let target_dir = managed_runtime_dir(runtime_root, &info.engine_version);
    let target_exe = managed_runtime_exe(runtime_root, &info.engine_version);

    let existing_identical = target_exe.is_file()
        && verify_managed_installation(&target_exe, &info.engine_version).is_ok()
        && sha256_file(&target_exe).ok().as_deref() == Some(src_sha.as_str())
        && probe_runtime_info(&target_exe, 10_000).ok().as_ref() == Some(&info);
    if existing_identical {
        return Ok((target_exe, InstallOutcome::AlreadyPresent));
    }

    if target_dir.exists() && !overwrite {
        return Err("js_runtime_install_target_conflict".to_string());
    }

    fs::create_dir_all(runtime_root)
        .map_err(|e| format!("js_runtime_stage_root_create_failed: {e}"))?;
    let tag = unique_tag();
    let staging_dir = runtime_root.join(format!(".staging-{tag}"));
    let backup_dir = runtime_root.join(format!(".backup-{tag}"));

    fs::create_dir(&staging_dir).map_err(|e| format!("js_runtime_staging_dir_failed: {e}"))?;
    let staging_exe = staging_dir.join(
        target_exe
            .file_name()
            .ok_or_else(|| "js_runtime_staging_name_failed".to_string())?,
    );
    if let Err(e) = fs::copy(source_exe, &staging_exe) {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(format!("js_runtime_staging_copy_failed: {e}"));
    }
    let src_size = match fs::metadata(source_exe) {
        Ok(m) => m.len(),
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(format!("js_runtime_staging_stat_failed: {e}"));
        }
    };
    let receipt = build_receipt(&info, &src_sha, src_size);
    if let Err(e) = fs::write(
        staging_dir.join(RECEIPT_FILE_NAME),
        receipt.to_json_string(),
    ) {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(format!("js_runtime_staging_receipt_failed: {e}"));
    }

    let had_backup = target_dir.exists();
    if had_backup {
        if let Err(e) = fs::rename(&target_dir, &backup_dir) {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(format!("js_runtime_install_backup_failed: {e}"));
        }
    }
    if let Err(e) = fs::rename(&staging_dir, &target_dir) {
        if had_backup {
            let _ = fs::rename(&backup_dir, &target_dir);
        }
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(format!("js_runtime_install_swap_failed: {e}"));
    }

    // Keep `backup_dir` until receipt verification AND the post-install probe
    // have both passed. On any failure, restore the previous valid installation.
    let verification = (|| -> Result<(), String> {
        verify_managed_installation(&target_exe, &info.engine_version)?;
        let installed_info = probe_runtime_info(&target_exe, 10_000)?;
        if installed_info.engine_version != info.engine_version
            || installed_info.protocol_version != PROTOCOL_VERSION
        {
            return Err("js_runtime_post_install_probe_mismatch".to_string());
        }
        Ok(())
    })();
    if let Err(e) = verification {
        if had_backup {
            let _ = fs::rename(&target_dir, &staging_dir);
            if fs::rename(&backup_dir, &target_dir).is_err() {
                let _ = fs::remove_dir_all(&target_dir);
                let _ = fs::rename(&backup_dir, &target_dir);
            }
            let _ = fs::remove_dir_all(&staging_dir);
        } else {
            let _ = fs::remove_dir_all(&target_dir);
            let _ = fs::remove_dir_all(&backup_dir);
        }
        return Err(e);
    }
    if had_backup {
        let _ = fs::remove_dir_all(&backup_dir);
    }
    Ok((target_exe, InstallOutcome::Installed))
}
