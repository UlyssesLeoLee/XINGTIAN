//! Pure JSON argument, string and clock helpers with no pool/session state dependencies.
//!
//! Kept as a leaf module so `session.rs` does not import `util.rs` (which itself
//! depends on `session::TabEntry` for browser/layout helpers).

use super::error::PoolError;
use crate::headless_json::JsonValue;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    match s.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => s[..byte_idx].to_string(),
        None => s.to_string(),
    }
}

pub(crate) fn opt_u64(args: &JsonValue, key: &str) -> Result<Option<u64>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => {
            if let Some(n) = v.as_u64() {
                return Ok(Some(n));
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<u64>() {
                    return Ok(Some(n));
                }
            }
            Err(PoolError::invalid_argument(format!(
                "argument '{key}' must be a non-negative integer"
            )))
        }
    }
}
