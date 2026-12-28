//! 边界声明（中文）：步骤级轨迹与可复现快照核心（纯进程内存夹具）。
//! 所有轨迹、快照与摘要仅驻留进程内存、重启即丢失，**不是**持久化审计证据；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全验收证据；不联网、不读写文件系统、
//! 不使用时钟 / 线程 / 随机数。
//!
//! Boundary (English): step-level trace and reproducible snapshot core for the
//! controlled in-process fixture. All traces, snapshots and digests live in
//! process memory only, are lost on restart, and are NOT durable audit evidence;
//! NOT browser / headless browser / sandbox / security acceptance evidence.
//! No network, filesystem, clock, threads or RNG.
#![allow(dead_code)]

use crate::contract::{is_sha256_hex, sha256_hex, CONTRACT_VERSION};
use crate::http::json_escape;
use crate::session::{RunRecord, StepTraceEntry};

pub const TRACE_VERSION: &str = "1.0.0";
pub const P9_CONTRACT_VERSION: &str = "1.1.0";
pub const BOUNDARY: &str = "fixture_only; in-process memory only, lost on restart, NOT durable audit evidence; NOT browser / headless browser / sandbox / security acceptance";

const TRACE_DIGEST_SCOPE: &str =
    "canonical in-process step trace; reproducibility checksum only, NOT durable audit evidence";
const SNAPSHOT_DIGEST_SCOPE: &str =
    "reproducibility checksum of in-process snapshot; NOT durable audit evidence";
const MAX_DEPTH: usize = 64;
const INVALID_SNAPSHOT: &str = "invalid_snapshot";
const INVALID_JSON: &str = "invalid_json";

/// 严格 std-only JSON 值对象；对象保留键的插入顺序，数字保留原始字面量。
/// Strict std-only JSON value; object preserves insertion order and number literals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(fields) => fields
                .iter()
                .find(|(field, _)| field == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        let JsonValue::Number(raw) = self else {
            return None;
        };
        if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if raw.len() > 1 && raw.starts_with('0') {
            return None;
        }
        raw.parse::<u64>().ok()
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(items) => Some(items),
            _ => None,
        }
    }

    /// 输出紧凑规范 JSON（保持对象插入顺序与数字原始字面量）。
    /// Emit compact canonical JSON preserving key order and number literals.
    pub fn canonical(&self) -> String {
        match self {
            JsonValue::Null => "null".to_string(),
            JsonValue::Bool(value) => value.to_string(),
            JsonValue::Number(raw) => raw.clone(),
            JsonValue::String(value) => json_string(value),
            JsonValue::Array(items) => {
                let rendered: Vec<String> = items.iter().map(JsonValue::canonical).collect();
                format!("[{}]", rendered.join(","))
            }
            JsonValue::Object(fields) => {
                let rendered: Vec<String> = fields
                    .iter()
                    .map(|(key, value)| format!("{}:{}", json_string(key), value.canonical()))
                    .collect();
                format!("{{{}}}", rendered.join(","))
            }
        }
    }
}

/// 生成带引号的 JSON 字符串字面量，复用 `crate::http::json_escape`。
/// Render a quoted JSON string literal reusing `crate::http::json_escape`.
pub fn json_string(input: &str) -> String {
    format!("\"{}\"", json_escape(input))
}

fn skip_ws(input: &str, pos: &mut usize) {
    let bytes = input.as_bytes();
    while let Some(&byte) = bytes.get(*pos) {
        if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
            *pos += 1;
        } else {
            break;
        }
    }
}

fn parse_hex4(input: &str, pos: &mut usize) -> Result<u32, &'static str> {
    let bytes = input.as_bytes();
    if bytes.len() < *pos + 4 {
        return Err(INVALID_JSON);
    }
    let mut value = 0u32;
    for &byte in &bytes[*pos..*pos + 4] {
        let digit = match byte {
            b'0'..=b'9' => (byte - b'0') as u32,
            b'a'..=b'f' => (byte - b'a' + 10) as u32,
            b'A'..=b'F' => (byte - b'A' + 10) as u32,
            _ => return Err(INVALID_JSON),
        };
        value = value * 16 + digit;
    }
    *pos += 4;
    Ok(value)
}

fn parse_string(input: &str, pos: &mut usize) -> Result<String, &'static str> {
    let bytes = input.as_bytes();
    if bytes.get(*pos) != Some(&b'"') {
        return Err(INVALID_JSON);
    }
    *pos += 1;
    let mut out = String::new();
    loop {
        let Some(&byte) = bytes.get(*pos) else {
            return Err(INVALID_JSON);
        };
        match byte {
            b'"' => {
                *pos += 1;
                return Ok(out);
            }
            b'\\' => {
                *pos += 1;
                let Some(&escape) = bytes.get(*pos) else {
                    return Err(INVALID_JSON);
                };
                *pos += 1;
                match escape {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let high = parse_hex4(input, pos)?;
                        if (0xD800..=0xDBFF).contains(&high) {
                            if bytes.get(*pos..*pos + 2) != Some(b"\\u") {
                                return Err(INVALID_JSON);
                            }
                            *pos += 2;
                            let low = parse_hex4(input, pos)?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(INVALID_JSON);
                            }
                            let combined = 0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00);
                            out.push(char::from_u32(combined).ok_or(INVALID_JSON)?);
                        } else if (0xDC00..=0xDFFF).contains(&high) {
                            return Err(INVALID_JSON);
                        } else {
                            out.push(char::from_u32(high).ok_or(INVALID_JSON)?);
                        }
                    }
                    _ => return Err(INVALID_JSON),
                }
            }
            0x00..=0x1F => return Err(INVALID_JSON),
            _ => {
                let ch = input[*pos..].chars().next().ok_or(INVALID_JSON)?;
                out.push(ch);
                *pos += ch.len_utf8();
            }
        }
    }
}

fn parse_number(input: &str, pos: &mut usize) -> Result<JsonValue, &'static str> {
    let bytes = input.as_bytes();
    let start = *pos;
    if bytes.get(*pos) == Some(&b'-') {
        *pos += 1;
    }
    match bytes.get(*pos) {
        Some(b'0') => *pos += 1,
        Some(b'1'..=b'9') => {
            while matches!(bytes.get(*pos), Some(b'0'..=b'9')) {
                *pos += 1;
            }
        }
        _ => return Err(INVALID_JSON),
    }
    if bytes.get(*pos) == Some(&b'.') {
        *pos += 1;
        if !matches!(bytes.get(*pos), Some(b'0'..=b'9')) {
            return Err(INVALID_JSON);
        }
        while matches!(bytes.get(*pos), Some(b'0'..=b'9')) {
            *pos += 1;
        }
    }
    if matches!(bytes.get(*pos), Some(b'e' | b'E')) {
        *pos += 1;
        if matches!(bytes.get(*pos), Some(b'+' | b'-')) {
            *pos += 1;
        }
        if !matches!(bytes.get(*pos), Some(b'0'..=b'9')) {
            return Err(INVALID_JSON);
        }
        while matches!(bytes.get(*pos), Some(b'0'..=b'9')) {
            *pos += 1;
        }
    }
    Ok(JsonValue::Number(input[start..*pos].to_string()))
}

fn parse_literal(
    input: &str,
    pos: &mut usize,
    literal: &str,
    value: JsonValue,
) -> Result<JsonValue, &'static str> {
    if input[*pos..].starts_with(literal) {
        *pos += literal.len();
        Ok(value)
    } else {
        Err(INVALID_JSON)
    }
}

fn parse_value(input: &str, pos: &mut usize, depth: usize) -> Result<JsonValue, &'static str> {
    if depth > MAX_DEPTH {
        return Err(INVALID_JSON);
    }
    skip_ws(input, pos);
    let Some(&byte) = input.as_bytes().get(*pos) else {
        return Err(INVALID_JSON);
    };
    match byte {
        b'{' => {
            *pos += 1;
            let mut fields: Vec<(String, JsonValue)> = Vec::new();
            skip_ws(input, pos);
            if input.as_bytes().get(*pos) == Some(&b'}') {
                *pos += 1;
                return Ok(JsonValue::Object(fields));
            }
            loop {
                skip_ws(input, pos);
                let key = parse_string(input, pos)?;
                if fields.iter().any(|(existing, _)| existing == &key) {
                    return Err(INVALID_JSON);
                }
                skip_ws(input, pos);
                if input.as_bytes().get(*pos) != Some(&b':') {
                    return Err(INVALID_JSON);
                }
                *pos += 1;
                let value = parse_value(input, pos, depth + 1)?;
                fields.push((key, value));
                skip_ws(input, pos);
                match input.as_bytes().get(*pos) {
                    Some(b',') => *pos += 1,
                    Some(b'}') => {
                        *pos += 1;
                        return Ok(JsonValue::Object(fields));
                    }
                    _ => return Err(INVALID_JSON),
                }
            }
        }
        b'[' => {
            *pos += 1;
            let mut items: Vec<JsonValue> = Vec::new();
            skip_ws(input, pos);
            if input.as_bytes().get(*pos) == Some(&b']') {
                *pos += 1;
                return Ok(JsonValue::Array(items));
            }
            loop {
                items.push(parse_value(input, pos, depth + 1)?);
                skip_ws(input, pos);
                match input.as_bytes().get(*pos) {
                    Some(b',') => *pos += 1,
                    Some(b']') => {
                        *pos += 1;
                        return Ok(JsonValue::Array(items));
                    }
                    _ => return Err(INVALID_JSON),
                }
            }
        }
        b'"' => parse_string(input, pos).map(JsonValue::String),
        b't' => parse_literal(input, pos, "true", JsonValue::Bool(true)),
        b'f' => parse_literal(input, pos, "false", JsonValue::Bool(false)),
        b'n' => parse_literal(input, pos, "null", JsonValue::Null),
        b'-' | b'0'..=b'9' => parse_number(input, pos),
        _ => Err(INVALID_JSON),
    }
}

/// 严格递归下降 JSON 解析：拒绝尾随垃圾、重复对象键、非法转义与超深嵌套（>64）。
/// Strict recursive-descent JSON parser; rejects trailing data, duplicate keys,
/// invalid escapes and nesting deeper than 64.
pub fn parse_json(input: &str) -> Result<JsonValue, &'static str> {
    let mut pos = 0;
    let value = parse_value(input, &mut pos, 0)?;
    skip_ws(input, &mut pos);
    if pos != input.len() {
        return Err(INVALID_JSON);
    }
    Ok(value)
}

/// 可复现快照值对象，仅驻留进程内存。
/// Reproducible snapshot value object held in process memory only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub contract_version: String,
    pub trace_version: String,
    pub session_digest: String,
    pub trace_digest: String,
    pub snapshot_digest: String,
    pub records: Vec<RunRecord>,
    pub entries: Vec<StepTraceEntry>,
}

fn canonical_run_record(record: &RunRecord) -> String {
    format!(
        "{{\"seq\":{},\"kind\":{},\"scenario\":{},\"ok\":{},\"step_count\":{},\"rejected_count\":{},\"unexpected_count\":{}}}",
        record.seq,
        json_string(record.kind),
        json_string(&record.scenario),
        record.ok,
        record.step_count,
        record.rejected_count,
        record.unexpected_count
    )
}

fn canonical_step_entry(entry: &StepTraceEntry) -> String {
    format!(
        "{{\"seq\":{},\"scenario\":{},\"step\":{},\"expected\":{},\"outcome\":{},\"detail\":{}}}",
        entry.seq,
        json_string(&entry.scenario),
        json_string(&entry.step),
        json_string(entry.expected),
        json_string(entry.outcome),
        json_string(&entry.detail)
    )
}

pub fn canonical_trace_for(entries: &[StepTraceEntry]) -> String {
    let items: Vec<String> = entries.iter().map(canonical_step_entry).collect();
    format!(
        r#"{{"contract_version":{},"entries":[{}]}}"#,
        json_string(CONTRACT_VERSION),
        items.join(",")
    )
}

pub fn canonical_trace() -> String {
    canonical_trace_for(&crate::session::trace_entries())
}

pub fn trace_digest_for(entries: &[StepTraceEntry]) -> String {
    sha256_hex(&canonical_trace_for(entries))
}

pub fn trace_digest() -> String {
    sha256_hex(&canonical_trace())
}

pub fn trace_json() -> String {
    let entries = crate::session::trace_entries();
    let canonical = canonical_trace_for(&entries);
    let digest = sha256_hex(&canonical);
    let items: Vec<String> = entries.iter().map(canonical_step_entry).collect();
    format!(
        r#"{{"fixture_only":true,"acceptance":"fixture_only","boundary":{},"version":{},"digest_algorithm":"sha256","digest_scope":{},"digest":{},"canonical":{},"entry_count":{},"entries":[{}]}}"#,
        json_string(BOUNDARY),
        json_string(TRACE_VERSION),
        json_string(TRACE_DIGEST_SCOPE),
        json_string(&digest),
        json_string(&canonical),
        entries.len(),
        items.join(",")
    )
}

pub fn canonical_snapshot_for(
    records: &[RunRecord],
    entries: &[StepTraceEntry],
    session_digest: &str,
    trace_digest: &str,
) -> String {
    let record_items: Vec<String> = records.iter().map(canonical_run_record).collect();
    let entry_items: Vec<String> = entries.iter().map(canonical_step_entry).collect();
    format!(
        r#"{{"contract_version":{},"trace_version":{},"session_digest":{},"trace_digest":{},"records":[{}],"entries":[{}]}}"#,
        json_string(CONTRACT_VERSION),
        json_string(TRACE_VERSION),
        json_string(session_digest),
        json_string(trace_digest),
        record_items.join(","),
        entry_items.join(",")
    )
}

pub fn canonical_snapshot() -> String {
    canonical_snapshot_for(
        &crate::session::records(),
        &crate::session::trace_entries(),
        &crate::transcript::transcript_digest(),
        &trace_digest(),
    )
}

pub fn snapshot_digest() -> String {
    sha256_hex(&canonical_snapshot())
}

pub fn snapshot_json() -> String {
    let records = crate::session::records();
    let entries = crate::session::trace_entries();
    let session_digest = crate::transcript::transcript_digest();
    let trace_digest_value = trace_digest_for(&entries);
    let canonical =
        canonical_snapshot_for(&records, &entries, &session_digest, &trace_digest_value);
    let snapshot_digest_value = sha256_hex(&canonical);
    let record_items: Vec<String> = records.iter().map(canonical_run_record).collect();
    let entry_items: Vec<String> = entries.iter().map(canonical_step_entry).collect();
    format!(
        r#"{{"fixture_only":true,"acceptance":"fixture_only","boundary":{},"snapshot_version":{},"contract_version":{},"trace_version":{},"digest_algorithm":"sha256","digest_scope":{},"session_digest":{},"trace_digest":{},"snapshot_digest":{},"records":[{}],"entries":[{}]}}"#,
        json_string(BOUNDARY),
        json_string(TRACE_VERSION),
        json_string(CONTRACT_VERSION),
        json_string(TRACE_VERSION),
        json_string(SNAPSHOT_DIGEST_SCOPE),
        json_string(&session_digest),
        json_string(&trace_digest_value),
        json_string(&snapshot_digest_value),
        record_items.join(","),
        entry_items.join(",")
    )
}

fn require_string<'a>(root: &'a JsonValue, key: &str) -> Result<&'a str, &'static str> {
    root.get(key)
        .and_then(JsonValue::as_str)
        .ok_or(INVALID_SNAPSHOT)
}

fn require_sha256(root: &JsonValue, key: &str) -> Result<String, &'static str> {
    let value = require_string(root, key)?;
    if !is_sha256_hex(value) {
        return Err(INVALID_SNAPSHOT);
    }
    Ok(value.to_string())
}

fn parse_run_record(value: &JsonValue) -> Result<RunRecord, &'static str> {
    let seq = value
        .get("seq")
        .and_then(JsonValue::as_u64)
        .ok_or(INVALID_SNAPSHOT)?;
    let kind = match require_string(value, "kind")? {
        "single" => "single",
        "batch" => "batch",
        _ => return Err(INVALID_SNAPSHOT),
    };
    let scenario = require_string(value, "scenario")?.to_string();
    let ok = value
        .get("ok")
        .and_then(JsonValue::as_bool)
        .ok_or(INVALID_SNAPSHOT)?;
    let step_count = value
        .get("step_count")
        .and_then(JsonValue::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(INVALID_SNAPSHOT)?;
    let rejected_count = value
        .get("rejected_count")
        .and_then(JsonValue::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(INVALID_SNAPSHOT)?;
    let unexpected_count = value
        .get("unexpected_count")
        .and_then(JsonValue::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(INVALID_SNAPSHOT)?;
    Ok(RunRecord {
        seq,
        kind,
        scenario,
        ok,
        step_count,
        rejected_count,
        unexpected_count,
    })
}

fn static_expected(value: &str) -> Result<&'static str, &'static str> {
    match value {
        "ok" => Ok("ok"),
        "rejected" => Ok("rejected"),
        _ => Err(INVALID_SNAPSHOT),
    }
}

fn static_outcome(value: &str) -> Result<&'static str, &'static str> {
    match value {
        "ok" => Ok("ok"),
        "rejected" => Ok("rejected"),
        "unexpected" => Ok("unexpected"),
        _ => Err(INVALID_SNAPSHOT),
    }
}

fn parse_step_entry(value: &JsonValue) -> Result<StepTraceEntry, &'static str> {
    let seq = value
        .get("seq")
        .and_then(JsonValue::as_u64)
        .ok_or(INVALID_SNAPSHOT)?;
    Ok(StepTraceEntry {
        seq,
        scenario: require_string(value, "scenario")?.to_string(),
        step: require_string(value, "step")?.to_string(),
        expected: static_expected(require_string(value, "expected")?)?,
        outcome: static_outcome(require_string(value, "outcome")?)?,
        detail: require_string(value, "detail")?.to_string(),
    })
}

/// 由解析后的 JSON 严格校验并重新计算三摘要；任何不符均返回 `Err("invalid_snapshot")`。
/// Strictly validate a parsed snapshot and recompute all three digests.
pub fn parse_snapshot(input: &str) -> Result<Snapshot, &'static str> {
    let root = parse_json(input).map_err(|_| INVALID_SNAPSHOT)?;
    if root.get("fixture_only").and_then(JsonValue::as_bool) != Some(true)
        || require_string(&root, "acceptance")? != "fixture_only"
        || !require_string(&root, "boundary")?.contains("NOT durable audit evidence")
        || require_string(&root, "snapshot_version")? != TRACE_VERSION
        || require_string(&root, "contract_version")? != CONTRACT_VERSION
        || require_string(&root, "trace_version")? != TRACE_VERSION
    {
        return Err(INVALID_SNAPSHOT);
    }
    let declared_session_digest = require_sha256(&root, "session_digest")?;
    let declared_trace_digest = require_sha256(&root, "trace_digest")?;
    let declared_snapshot_digest = require_sha256(&root, "snapshot_digest")?;
    let record_values = root
        .get("records")
        .and_then(JsonValue::as_array)
        .ok_or(INVALID_SNAPSHOT)?;
    let entry_values = root
        .get("entries")
        .and_then(JsonValue::as_array)
        .ok_or(INVALID_SNAPSHOT)?;
    if record_values.len() > crate::session::MAX_RECORDS
        || entry_values.len() > crate::session::MAX_TRACE_ENTRIES
    {
        return Err(INVALID_SNAPSHOT);
    }
    let records: Vec<RunRecord> = record_values
        .iter()
        .map(parse_run_record)
        .collect::<Result<_, _>>()?;
    let entries: Vec<StepTraceEntry> = entry_values
        .iter()
        .map(parse_step_entry)
        .collect::<Result<_, _>>()?;
    let expected_session_digest = crate::transcript::digest_for(&records);
    let expected_trace_digest = trace_digest_for(&entries);
    let expected_snapshot_digest = sha256_hex(&canonical_snapshot_for(
        &records,
        &entries,
        &expected_session_digest,
        &expected_trace_digest,
    ));
    if declared_session_digest != expected_session_digest
        || declared_trace_digest != expected_trace_digest
        || declared_snapshot_digest != expected_snapshot_digest
    {
        return Err(INVALID_SNAPSHOT);
    }
    Ok(Snapshot {
        contract_version: CONTRACT_VERSION.to_string(),
        trace_version: TRACE_VERSION.to_string(),
        session_digest: declared_session_digest,
        trace_digest: declared_trace_digest,
        snapshot_digest: declared_snapshot_digest,
        records,
        entries,
    })
}

fn invalid_snapshot_json() -> String {
    format!(
        r#"{{"fixture_only":true,"boundary":{},"valid":false,"reason":{}}}"#,
        json_string(BOUNDARY),
        json_string(INVALID_SNAPSHOT)
    )
}

pub fn verify_json(input: &str) -> String {
    let Ok(snapshot) = parse_snapshot(input) else {
        return invalid_snapshot_json();
    };
    let current_session_digest = crate::transcript::transcript_digest();
    let current_trace_digest = trace_digest();
    format!(
        r#"{{"fixture_only":true,"boundary":{},"valid":true,"snapshot_digest":{},"session_digest":{},"trace_digest":{},"current_session_digest":{},"current_trace_digest":{},"matches_current_session":{},"matches_current_trace":{}}}"#,
        json_string(BOUNDARY),
        json_string(&snapshot.snapshot_digest),
        json_string(&snapshot.session_digest),
        json_string(&snapshot.trace_digest),
        json_string(&current_session_digest),
        json_string(&current_trace_digest),
        snapshot.session_digest == current_session_digest,
        snapshot.trace_digest == current_trace_digest
    )
}

pub fn import_json(input: &str) -> String {
    let Ok(snapshot) = parse_snapshot(input) else {
        return format!(
            r#"{{"fixture_only":true,"boundary":{},"ok":false,"reason":{}}}"#,
            json_string(BOUNDARY),
            json_string(INVALID_SNAPSHOT)
        );
    };
    crate::session::restore_snapshot(&snapshot.records, &snapshot.entries);
    format!(
        r#"{{"fixture_only":true,"boundary":{},"ok":true,"restored_records":{},"restored_entries":{},"session_digest":{},"trace_digest":{},"snapshot_digest":{}}}"#,
        json_string(BOUNDARY),
        snapshot.records.len(),
        snapshot.entries.len(),
        json_string(&snapshot.session_digest),
        json_string(&snapshot.trace_digest),
        json_string(&snapshot.snapshot_digest)
    )
}

fn first_mismatch<T: PartialEq>(left: &[T], right: &[T]) -> isize {
    let shared = left.len().min(right.len());
    for index in 0..shared {
        if left[index] != right[index] {
            return index as isize;
        }
    }
    if left.len() != right.len() {
        shared as isize
    } else {
        -1
    }
}

pub fn diff_json(left: &str, right: &str) -> String {
    let (Ok(left_snapshot), Ok(right_snapshot)) = (parse_snapshot(left), parse_snapshot(right))
    else {
        return invalid_snapshot_json();
    };
    let session_digest_equal = left_snapshot.session_digest == right_snapshot.session_digest;
    let trace_digest_equal = left_snapshot.trace_digest == right_snapshot.trace_digest;
    let equal = left_snapshot.snapshot_digest == right_snapshot.snapshot_digest
        && session_digest_equal
        && trace_digest_equal
        && left_snapshot.records == right_snapshot.records
        && left_snapshot.entries == right_snapshot.entries;
    format!(
        r#"{{"fixture_only":true,"boundary":{},"valid":true,"equal":{},"session_digest_equal":{},"trace_digest_equal":{},"records_left":{},"records_right":{},"entries_left":{},"entries_right":{},"first_record_mismatch":{},"first_entry_mismatch":{}}}"#,
        json_string(BOUNDARY),
        equal,
        session_digest_equal,
        trace_digest_equal,
        left_snapshot.records.len(),
        right_snapshot.records.len(),
        left_snapshot.entries.len(),
        right_snapshot.entries.len(),
        first_mismatch(&left_snapshot.records, &right_snapshot.records),
        first_mismatch(&left_snapshot.entries, &right_snapshot.entries)
    )
}

fn endpoint_json(
    method: &str,
    path: &str,
    purpose: &str,
    request: &str,
    errors: &[&str],
) -> String {
    let error_items: Vec<String> = errors.iter().map(|code| json_string(code)).collect();
    format!(
        "{{\"method\":{},\"path\":{},\"purpose\":{},\"request\":{},\"errors\":[{}]}}",
        json_string(method),
        json_string(path),
        json_string(purpose),
        json_string(request),
        error_items.join(",")
    )
}

fn example_json(name: &str, method: &str, path: &str, body: &str) -> String {
    format!(
        "{{\"name\":{},\"method\":{},\"path\":{},\"body\":{}}}",
        json_string(name),
        json_string(method),
        json_string(path),
        json_string(body)
    )
}

pub fn extension_contract_json() -> String {
    let endpoints = [
        endpoint_json(
            "GET",
            "/api/trace",
            "返回进程内步骤级轨迹与规范摘要 / return in-process step trace and digest",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "GET",
            "/api/export",
            "导出可复现进程内快照 / export reproducible in-process snapshot",
            "无请求体 / no body",
            &["not_found"],
        ),
        endpoint_json(
            "POST",
            "/api/verify",
            "校验快照完整性与摘要一致性 / verify snapshot integrity and digests",
            "{\"snapshot\":\"<snapshot json string>\"}",
            &["invalid_snapshot", "malformed_request"],
        ),
        endpoint_json(
            "POST",
            "/api/import",
            "校验并恢复进程内会话与轨迹 / verify and restore in-process session and trace",
            "{\"snapshot\":\"<snapshot json string>\"}",
            &["invalid_snapshot", "malformed_request"],
        ),
        endpoint_json(
            "POST",
            "/api/diff",
            "比对两份快照内容与摘要 / compare two snapshots and their digests",
            "{\"left\":\"<snapshot json string>\",\"right\":\"<snapshot json string>\"}",
            &["invalid_snapshot", "invalid_diff", "malformed_request"],
        ),
        endpoint_json(
            "GET",
            "/api/contract-p9",
            "返回 Phase 9 扩展契约 / return Phase 9 extension contract",
            "无请求体 / no body",
            &["not_found"],
        ),
    ];
    let placeholder = "0".repeat(64);
    let placeholder_snapshot = format!(
        r#"{{"fixture_only":true,"acceptance":"fixture_only","boundary":{},"snapshot_version":{},"contract_version":{},"trace_version":{},"digest_algorithm":"sha256","digest_scope":{},"session_digest":"{}","trace_digest":"{}","snapshot_digest":"{}","records":[],"entries":[]}}"#,
        json_string(BOUNDARY),
        json_string(TRACE_VERSION),
        json_string(CONTRACT_VERSION),
        json_string(TRACE_VERSION),
        json_string(SNAPSHOT_DIGEST_SCOPE),
        placeholder,
        placeholder,
        placeholder
    );
    let examples = [
        example_json(
            "export-snapshot",
            "GET",
            "/api/export",
            "{\"format\":\"snapshot_json\"}",
        ),
        example_json(
            "verify-snapshot",
            "POST",
            "/api/verify",
            &format!("{{\"snapshot\":{}}}", json_string(&placeholder_snapshot)),
        ),
        example_json(
            "diff-snapshots",
            "POST",
            "/api/diff",
            &format!(
                "{{\"left\":{},\"right\":{}}}",
                json_string(&placeholder_snapshot),
                json_string(&placeholder_snapshot)
            ),
        ),
    ];
    format!(
        r#"{{"fixture_only":true,"acceptance":"fixture_only","boundary":{},"version":{},"extends":"/api/contract","base_version":{},"digest_algorithm":"sha256","endpoints":[{}],"error_codes":[{{"code":"invalid_snapshot","http_status":400}},{{"code":"invalid_diff","http_status":400}}],"examples":[{}]}}"#,
        json_string(BOUNDARY),
        json_string(P9_CONTRACT_VERSION),
        json_string(CONTRACT_VERSION),
        endpoints.join(","),
        examples.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_parse_json_nested_values() {
        let input = r#"{"a":1,"b":[-2,3.5,1e+3,true,false,null],"c":{"d":"x\"y\\z\/"}}"#;
        let value = parse_json(input).expect("valid json");
        assert_eq!(value.get("a").and_then(JsonValue::as_u64), Some(1));
        assert_eq!(
            value.get("b").and_then(JsonValue::as_array).map(<[_]>::len),
            Some(6)
        );
        assert_eq!(
            value
                .get("c")
                .and_then(|c| c.get("d"))
                .and_then(JsonValue::as_str),
            Some("x\"y\\z/")
        );
        assert_eq!(
            value.canonical(),
            r#"{"a":1,"b":[-2,3.5,1e+3,true,false,null],"c":{"d":"x\"y\\z/"}}"#
        );
        assert_eq!(parse_json(&value.canonical()), Ok(value));
    }

    #[test]
    fn unit_parse_json_escapes_and_unicode() {
        let value = parse_json(r#"{"s":"\b\f\n\r\t\u0041\u4e2d\uD83D\uDE00"}"#).expect("escapes");
        assert_eq!(
            value.get("s").and_then(JsonValue::as_str),
            Some("\u{08}\u{0c}\n\r\tA中😀")
        );
        let canonical = value.canonical();
        assert_eq!(parse_json(&canonical), Ok(value));
    }

    #[test]
    fn unit_parse_json_rejects_malformed() {
        for input in [
            "",
            "{",
            "[1,]",
            "{\"a\":1,}",
            "{\"a\":1,\"a\":2}",
            "{\"a\":01}",
            "{\"a\":-01}",
            "{\"a\":+1}",
            "{\"a\":1e}",
            "{\"a\":\"\\x\"}",
            "{\"a\":\"\\u123\"}",
            "{\"a\":\"\\uD800\"}",
            "{\"a\":\"\\uDC00\"}",
            "{\"a\":\"raw\nnewline\"}",
            "true false",
            "{} {}",
            "undefined",
            "NaN",
        ] {
            assert_eq!(parse_json(input), Err(INVALID_JSON), "case: {input:?}");
        }
    }

    #[test]
    fn unit_parse_json_depth_limit() {
        let nested = format!("{}0{}", "[".repeat(64), "]".repeat(64));
        assert!(parse_json(&nested).is_ok());
        let too_deep = format!("{}0{}", "[".repeat(65), "]".repeat(65));
        assert_eq!(parse_json(&too_deep), Err(INVALID_JSON));
    }

    #[test]
    fn unit_json_value_canonical_round_trip() {
        let value = JsonValue::Object(vec![
            ("z".to_string(), JsonValue::Number("1.50".to_string())),
            ("a".to_string(), JsonValue::Bool(true)),
            (
                "m".to_string(),
                JsonValue::Array(vec![
                    JsonValue::Null,
                    JsonValue::String("a\"b\n中".to_string()),
                ]),
            ),
        ]);
        let canonical = value.canonical();
        assert!(!canonical.contains(' '));
        assert!(canonical.starts_with(r#"{"z":"#));
        assert_eq!(parse_json(&canonical), Ok(value));
    }

    #[test]
    fn unit_as_u64_strict() {
        assert_eq!(JsonValue::Number("0".to_string()).as_u64(), Some(0));
        assert_eq!(JsonValue::Number("42".to_string()).as_u64(), Some(42));
        assert_eq!(JsonValue::Number("01".to_string()).as_u64(), None);
        assert_eq!(JsonValue::Number("-1".to_string()).as_u64(), None);
        assert_eq!(JsonValue::Number("1.0".to_string()).as_u64(), None);
        assert_eq!(JsonValue::String("1".to_string()).as_u64(), None);
    }

    #[test]
    fn unit_invalid_snapshot_json_shape() {
        assert_eq!(parse_snapshot("not json"), Err(INVALID_SNAPSHOT));
        assert!(verify_json("not json").contains("\"valid\":false"));
        assert!(import_json("not json").contains("\"ok\":false"));
        assert!(diff_json("not json", "{}").contains("\"valid\":false"));
    }
}
