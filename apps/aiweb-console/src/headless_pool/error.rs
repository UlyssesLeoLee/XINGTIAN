use crate::headless_json::{field, JsonValue};
use std::fmt;

/// Structured, machine-readable pool error shared by REST, WebDriver and MCP.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    pub http_status: u16,
    pub hint: String,
}

impl PoolError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        let code = code.into();
        let http_status = default_http_status(&code);
        Self {
            code,
            message: message.into(),
            retryable: false,
            http_status,
            hint: String::new(),
        }
    }

    pub fn with_http_status(mut self, status: u16) -> Self {
        self.http_status = status;
        self
    }

    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new("invalid_argument", message)
    }

    pub fn from_engine_message(message: impl Into<String>) -> Self {
        let msg = message.into();
        if msg.contains("StaleSnapshot") {
            Self::new(
                "stale_snapshot",
                format!("snapshot reference is stale (take a fresh snapshot): {msg}"),
            )
        } else if msg.contains("InvalidLocator") {
            Self::new(
                "no_such_element",
                format!("element reference not found: {msg}"),
            )
        } else if msg.contains("https_tls_unsupported")
            || msg.contains("https") && msg.contains("tls")
        {
            Self::new("https_unsupported", msg).with_hint(
                "Use http:// on loopback, file:// local files or about: pages; TLS is not implemented in pure-std core.",
            )
        } else if msg.contains("egress_blocked") {
            Self::new("egress_blocked", msg)
                .with_http_status(403)
                .with_hint(
                    "Outbound HTTP is loopback-only by default (EgressPolicy::LoopbackOnly).",
                )
        } else if msg.contains("StaleLease")
            || msg.contains("Unauthorized")
            || msg.contains("Conflict")
        {
            Self::new(
                "control_owner_conflict",
                format!("control ownership/epoch conflict: {msg}"),
            )
            .with_http_status(409)
            .with_hint("User currently controls the tab or epoch was fenced; inspect handoff state and wait for release.")
        } else if msg.contains("StaleElement") || msg.contains("stale element") {
            Self::new("stale_element_reference", msg)
        } else {
            Self::new("navigation_failed", msg).with_http_status(400)
        }
    }

    pub fn to_json(&self) -> JsonValue {
        JsonValue::Object(vec![
            field("code", JsonValue::str(self.code.clone())),
            field("message", JsonValue::str(self.message.clone())),
            field("retryable", JsonValue::Bool(self.retryable)),
            field("http_status", JsonValue::num_u64(self.http_status as u64)),
            field("hint", JsonValue::str(self.hint.clone())),
        ])
    }
}

impl fmt::Display for PoolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for PoolError {}

fn default_http_status(code: &str) -> u16 {
    match code {
        "invalid_argument" | "invalid_selector" | "batch_limit_exceeded" => 400,
        "not_implemented" | "unsupported_operation" => 501,
        "https_unsupported" => 400,
        "egress_blocked" | "origin_forbidden" => 403,
        "not_found" | "session_not_found" | "tab_not_found" | "no_such_element" => 404,
        "method_not_allowed" => 405,
        "stale_snapshot" | "stale_element_reference" | "control_owner_conflict" => 409,
        "payload_too_large" => 413,
        "unsupported_media_type" => 415,
        "capacity_exceeded" | "pool_overloaded" => 429,
        "command_timeout" | "timeout" => 504,
        "worker_unavailable" => 503,
        _ => 400,
    }
}
