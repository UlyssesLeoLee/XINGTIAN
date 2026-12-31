use super::caps::MAX_BATCH_STEPS;
use super::error::PoolError;
use super::pool::HeadlessPool;
use super::util::opt_bool;
use crate::headless_json::{field, JsonValue};

impl HeadlessPool {
    pub(crate) fn op_batch(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let steps = args
            .get("steps")
            .and_then(JsonValue::as_array)
            .ok_or_else(|| PoolError::invalid_argument("batch requires 'steps' array"))?;
        if steps.is_empty() {
            return Err(PoolError::invalid_argument(
                "batch 'steps' must contain at least 1 step",
            ));
        }
        if steps.len() > MAX_BATCH_STEPS {
            return Err(PoolError::new(
                "batch_limit_exceeded",
                format!(
                    "batch has {} steps, exceeding MAX_BATCH_STEPS={MAX_BATCH_STEPS}",
                    steps.len()
                ),
            )
            .with_http_status(400));
        }
        // Validate every step shape up front so malformed/nested batches execute nothing.
        for (i, step) in steps.iter().enumerate() {
            if !step.is_object() {
                return Err(PoolError::invalid_argument(format!(
                    "batch step {i} must be a JSON object"
                )));
            }
            let op_name = step
                .get("op")
                .and_then(JsonValue::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    PoolError::invalid_argument(format!(
                        "batch step {i} requires non-empty string 'op'"
                    ))
                })?;
            if op_name == "batch" {
                return Err(PoolError::invalid_argument(
                    "nested 'batch' steps are not allowed",
                ));
            }
            if let Some(step_args) = step.get("args") {
                if !step_args.is_null() && !step_args.is_object() {
                    return Err(PoolError::invalid_argument(format!(
                        "batch step {i} 'args' must be an object"
                    )));
                }
            }
        }

        let stop_on_error = opt_bool(args, "stop_on_error")?.unwrap_or(true);
        let outer_session_id = super::util::opt_str(args, "session_id")?.map(str::to_string);
        let outer_tab_id = args.get("tab_id").cloned().filter(|v| !v.is_null());

        // No outer session lock is held here: every step enters `execute` -> plugin
        // registry -> handler, acquiring and releasing its target session lock
        // independently. Cross-session batches never hold two session locks at once.
        let mut results = Vec::with_capacity(steps.len());
        let mut completed = 0u64;
        let mut stopped_on_error = false;
        for (index, step) in steps.iter().enumerate() {
            let step_op = step
                .get("op")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let mut merged_entries: Vec<(String, JsonValue)> = step
                .get("args")
                .and_then(JsonValue::as_object)
                .map(|obj| obj.to_vec())
                .unwrap_or_default();
            let has_session = merged_entries.iter().any(|(k, v)| {
                k == "session_id" && v.as_str().is_some_and(|s| !s.trim().is_empty())
            });
            if !has_session {
                if let Some(osid) = &outer_session_id {
                    merged_entries.push(field("session_id", JsonValue::str(osid.clone())));
                }
            }
            let has_tab = merged_entries
                .iter()
                .any(|(k, v)| k == "tab_id" && !v.is_null());
            if !has_tab {
                if let Some(otid) = &outer_tab_id {
                    // Only inherit outer tab_id into steps targeting the same session.
                    let step_sid = merged_entries
                        .iter()
                        .find(|(k, _)| k == "session_id")
                        .and_then(|(_, v)| v.as_str());
                    let inherits_session = match (&outer_session_id, step_sid) {
                        (Some(osid), Some(ssid)) => osid == ssid,
                        _ => true,
                    };
                    if inherits_session {
                        merged_entries.push(field("tab_id", otid.clone()));
                    }
                }
            }
            let merged_args = JsonValue::Object(merged_entries);
            match self.execute(&step_op, &merged_args) {
                Ok(value) => {
                    completed += 1;
                    results.push(JsonValue::Object(vec![
                        field("index", JsonValue::num_u64(index as u64)),
                        field("op", JsonValue::str(step_op)),
                        field("ok", JsonValue::Bool(true)),
                        field("result", value),
                    ]));
                }
                Err(err) => {
                    results.push(JsonValue::Object(vec![
                        field("index", JsonValue::num_u64(index as u64)),
                        field("op", JsonValue::str(step_op)),
                        field("ok", JsonValue::Bool(false)),
                        field("error", err.to_json()),
                    ]));
                    if stop_on_error {
                        stopped_on_error = true;
                        break;
                    }
                }
            }
        }
        Ok(JsonValue::Object(vec![
            field("completed", JsonValue::num_u64(completed)),
            field("total", JsonValue::num_u64(steps.len() as u64)),
            field("executed", JsonValue::num_u64(results.len() as u64)),
            field("stopped_on_error", JsonValue::Bool(stopped_on_error)),
            field("results", JsonValue::arr(results)),
        ]))
    }
}
