//! 边界声明（中文）：受控进程内夹具（controlled in-process fixture）会话抄本与查询过滤；
//! 摘要只是进程内会话规范表示的可复现校验和，**不是**浏览器 / 无头浏览器 / 沙箱 /
//! 安全 / 持久化审计验收证据，进程重启即丢失；不联网、不读写文件系统、
//! 不使用时钟 / 线程 / 随机数。
//!
//! Boundary (English): controlled in-process fixture session transcript and run filters.
//! The digest is a reproducibility checksum of the canonical in-process session only;
//! NOT browser / headless browser / sandbox / security / durable audit acceptance evidence.
//! Session state is lost on restart. No network, filesystem, clock, threads or RNG.
#![allow(dead_code)]

use crate::contract::{sha256_hex, CONTRACT_BOUNDARY, CONTRACT_VERSION};
use crate::http::json_escape;
use crate::session::{records, RunRecord};

const DIGEST_SCOPE: &str =
    "reproducibility checksum of in-process session; NOT durable audit evidence";

fn run_record_json(record: &RunRecord) -> String {
    format!(
        "{{\"seq\":{},\"kind\":\"{}\",\"scenario\":\"{}\",\"ok\":{},\"step_count\":{},\"rejected_count\":{},\"unexpected_count\":{}}}",
        record.seq,
        json_escape(record.kind),
        json_escape(&record.scenario),
        record.ok,
        record.step_count,
        record.rejected_count,
        record.unexpected_count
    )
}

/// 由给定的 seq 升序会话记录与契约版本生成确定性单行规范 JSON，字段顺序固定。
/// Deterministic single-line canonical JSON from supplied seq-ordered session records.
pub fn canonical_payload_for(records: &[RunRecord]) -> String {
    let entries: Vec<String> = records.iter().map(run_record_json).collect();
    format!(
        r#"{{"contract_version":"{}","records":[{}]}}"#,
        json_escape(CONTRACT_VERSION),
        entries.join(",")
    )
}

/// 由给定会话记录计算规范抄本的 SHA-256 小写十六进制摘要（仅用于可复现性校验）。
/// SHA-256 lowercase hex digest of the canonical transcript for supplied records.
pub fn digest_for(records: &[RunRecord]) -> String {
    sha256_hex(&canonical_payload_for(records))
}

/// 由 seq 升序的会话记录与契约版本生成确定性单行规范 JSON，字段顺序固定。
/// Deterministic single-line canonical JSON from seq-ordered session records.
pub fn canonical_payload() -> String {
    canonical_payload_for(&records())
}

/// 规范抄本的 SHA-256 小写十六进制摘要（仅用于可复现性校验）。
/// SHA-256 lowercase hex digest of the canonical transcript.
pub fn transcript_digest() -> String {
    digest_for(&records())
}

/// 单行抄本 JSON；摘要不是持久化审计证据。
/// Single-line transcript JSON; digest is NOT durable audit evidence.
pub fn transcript_json() -> String {
    let records = records();
    let record_count = records.len();
    let entries: Vec<String> = records.iter().map(run_record_json).collect();
    let canonical = canonical_payload();
    let digest = sha256_hex(&canonical);
    format!(
        r#"{{"fixture_only":true,"acceptance":"fixture_only","boundary":"{}","digest_algorithm":"sha256","digest_scope":"{}","digest":"{}","canonical":"{}","record_count":{},"records":[{}]}}"#,
        json_escape(CONTRACT_BOUNDARY),
        json_escape(DIGEST_SCOPE),
        json_escape(&digest),
        json_escape(&canonical),
        record_count,
        entries.join(",")
    )
}

/// 单行摘要比较 JSON；调用方负责先用 `is_sha256_hex` 校验 `expected_digest`。
/// Single-line digest comparison JSON; caller validates `expected_digest` first.
pub fn compare_json(expected_digest: &str) -> String {
    let actual = transcript_digest();
    let matched = expected_digest == actual;
    format!(
        r#"{{"fixture_only":true,"boundary":"{}","expected":"{}","actual":"{}","match":{}}}"#,
        json_escape(CONTRACT_BOUNDARY),
        json_escape(expected_digest),
        json_escape(&actual),
        matched
    )
}

/// 解析 `/api/runs` 的可选查询参数，仅允许 `kind=single|batch` 与 `limit=1..=64`。
/// Parse optional `/api/runs` query parameters with strict validation.
pub fn parse_runs_query(path: &str) -> Result<(Option<&str>, Option<usize>), &'static str> {
    if path == "/api/runs" {
        return Ok((None, None));
    }
    let query = path.strip_prefix("/api/runs?").ok_or("invalid_query")?;
    if query.is_empty() {
        return Err("invalid_query");
    }
    let mut kind: Option<&str> = None;
    let mut limit: Option<usize> = None;
    for part in query.split('&') {
        let (key, value) = part.split_once('=').ok_or("invalid_query")?;
        if value.is_empty() {
            return Err("invalid_query");
        }
        match key {
            "kind" => {
                if kind.is_some() || (value != "single" && value != "batch") {
                    return Err("invalid_query");
                }
                kind = Some(value);
            }
            "limit" => {
                if limit.is_some()
                    || value.starts_with('0')
                    || !value.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err("invalid_query");
                }
                let parsed = value.parse::<usize>().map_err(|_| "invalid_query")?;
                if !(1..=64).contains(&parsed) {
                    return Err("invalid_query");
                }
                limit = Some(parsed);
            }
            _ => return Err("invalid_query"),
        }
    }
    Ok((kind, limit))
}

/// 先按 `kind` 过滤（None 不过滤），再取前 `limit` 条（None 不过滤）。
/// Filter in-process run records by kind, then truncate to limit.
pub fn filter_runs(
    kind: Option<&str>,
    limit: Option<usize>,
) -> Result<Vec<RunRecord>, &'static str> {
    if let Some(kind) = kind {
        if kind != "single" && kind != "batch" {
            return Err("invalid_query");
        }
    }
    let mut result: Vec<RunRecord> = records()
        .into_iter()
        .filter(|record| match kind {
            Some(expected) => record.kind == expected,
            None => true,
        })
        .collect();
    if let Some(limit) = limit {
        result.truncate(limit);
    }
    Ok(result)
}
