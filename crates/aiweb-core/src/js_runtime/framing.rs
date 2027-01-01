//! Length-prefixed (4-byte big-endian u32) JSON framing and RPC envelopes.

use crate::json::{field, parse_json, JsonValue};
use std::io::{self, Read, Write};

use super::MAX_FRAME_BYTES;

/// Serializes `value` to JSON and writes `u32 BE length || UTF-8 JSON || flush`.
///
/// Oversized frames fail with `Err("js_frame_too_large")` BEFORE writing any bytes.
pub fn write_frame<W: Write>(writer: &mut W, value: &JsonValue) -> Result<(), String> {
    let s = value.to_json_string();
    let n = s.len();
    if n > MAX_FRAME_BYTES {
        return Err("js_frame_too_large".to_string());
    }
    if n == 0 {
        return Err("js_frame_invalid_length".to_string());
    }
    writer
        .write_all(&(n as u32).to_be_bytes())
        .map_err(|e| format!("js_frame_write_failed: {e}"))?;
    writer
        .write_all(s.as_bytes())
        .map_err(|e| format!("js_frame_write_failed: {e}"))?;
    writer
        .flush()
        .map_err(|e| format!("js_frame_write_failed: {e}"))
}

/// Reads one length-prefixed JSON frame from `reader`.
///
/// - Clean EOF on the first header byte returns `Ok(None)`.
/// - Partial header or truncated body returns an `Err` (`js_frame_unexpected_eof_*`).
/// - Length 0 or `> MAX_FRAME_BYTES` fails with `Err("js_frame_invalid_length")`
///   BEFORE allocating the payload buffer.
pub fn read_frame<R: Read>(reader: &mut R) -> Result<Option<JsonValue>, String> {
    let mut header = [0u8; 4];
    let mut got = 0usize;
    while got < 4 {
        match reader.read(&mut header[got..]) {
            Ok(0) => {
                if got == 0 {
                    return Ok(None);
                }
                return Err("js_frame_unexpected_eof_header".to_string());
            }
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("js_frame_read_failed: {e}")),
        }
    }
    let len = u32::from_be_bytes(header);
    if len == 0 || u64::from(len) > MAX_FRAME_BYTES as u64 {
        return Err("js_frame_invalid_length".to_string());
    }
    let mut buf = vec![0u8; len as usize];
    let mut read_total = 0usize;
    while read_total < buf.len() {
        match reader.read(&mut buf[read_total..]) {
            Ok(0) => return Err("js_frame_unexpected_eof_body".to_string()),
            Ok(n) => read_total += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("js_frame_read_failed: {e}")),
        }
    }
    let text = std::str::from_utf8(&buf).map_err(|_| "js_frame_not_utf8".to_string())?;
    parse_json(text).map(Some)
}

/// Builds a request envelope `{"id": id, "method": method, "params": params}`.
pub fn request_envelope(id: u64, method: &str, params: JsonValue) -> JsonValue {
    JsonValue::obj(vec![
        field("id", JsonValue::num_u64(id)),
        field("method", JsonValue::str(method)),
        field("params", params),
    ])
}

/// Builds a success response envelope `{"id": id, "ok": true, "result": result}`.
pub fn response_envelope_ok(id: u64, result: JsonValue) -> JsonValue {
    JsonValue::obj(vec![
        field("id", JsonValue::num_u64(id)),
        field("ok", JsonValue::Bool(true)),
        field("result", result),
    ])
}

/// Builds an error response envelope `{"id": id, "ok": false, "error": error}`.
pub fn response_envelope_err(id: u64, error: &str) -> JsonValue {
    JsonValue::obj(vec![
        field("id", JsonValue::num_u64(id)),
        field("ok", JsonValue::Bool(false)),
        field("error", JsonValue::str(error)),
    ])
}

/// Decodes a response envelope expected to answer request `expected_id`.
///
/// On `ok == true` a missing `"result"` field decodes as `JsonValue::Null` so void
/// RPC methods work naturally. On `ok == false` returns
/// `Err("js_runtime_remote_error: <error>")`. Mismatched `id` or malformed
/// envelopes return `Err` without touching the worker.
pub fn decode_response(expected_id: u64, frame: &JsonValue) -> Result<JsonValue, String> {
    if !frame.is_object() {
        return Err("js_runtime_response_invalid".to_string());
    }
    if frame.get("id").and_then(JsonValue::as_u64) != Some(expected_id) {
        return Err("js_runtime_response_id_mismatch".to_string());
    }
    match frame.get("ok").and_then(JsonValue::as_bool) {
        Some(true) => Ok(frame.get("result").cloned().unwrap_or(JsonValue::Null)),
        Some(false) => {
            let detail = frame
                .get("error")
                .and_then(JsonValue::as_str)
                .unwrap_or("unknown_error");
            Err(format!("js_runtime_remote_error: {detail}"))
        }
        None => Err("js_runtime_response_invalid".to_string()),
    }
}
