//! Public API error codes and HTTP semantic mapping (controlled fixture only).
//! HTTP mapping is a design proposal, not a live server; no sockets.
//! Rules follow DD §8.4.1 / §8.6; no browser, security or production claim.

use crate::EngineError;

/// Stable public error vocabulary; internal `EngineError` is never exposed as-is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ApiErrorCode {
    InvalidRequest,
    InvalidDag,
    Unauthenticated,
    PermissionDenied,
    PolicyViolation,
    NotFound,
    Conflict,
    StaleSnapshot,
    IdempotencyKeyReuse,
    UnsupportedFeature,
    ResourceExhausted,
    Timeout,
    SnapshotUnavailable,
    EffectUncertain,
    EventGap,
    SandboxFailure,
    InternalError,
    // v1.1 additions (DD §8.4.1).
    InvalidPrecondition,
    UnsupportedConsistency,
    FencedLease,
    BusinessOutcomeUnknown,
    StreamCursorIncomplete,
}

impl ApiErrorCode {
    /// Canonical uppercase code for API/SDK payloads.
    pub fn as_str(self) -> &'static str {
        match self {
            ApiErrorCode::InvalidRequest => "INVALID_REQUEST",
            ApiErrorCode::InvalidDag => "INVALID_DAG",
            ApiErrorCode::Unauthenticated => "UNAUTHENTICATED",
            ApiErrorCode::PermissionDenied => "PERMISSION_DENIED",
            ApiErrorCode::PolicyViolation => "POLICY_VIOLATION",
            ApiErrorCode::NotFound => "NOT_FOUND",
            ApiErrorCode::Conflict => "CONFLICT",
            ApiErrorCode::StaleSnapshot => "STALE_SNAPSHOT",
            ApiErrorCode::IdempotencyKeyReuse => "IDEMPOTENCY_KEY_REUSE",
            ApiErrorCode::UnsupportedFeature => "UNSUPPORTED_FEATURE",
            ApiErrorCode::ResourceExhausted => "RESOURCE_EXHAUSTED",
            ApiErrorCode::Timeout => "TIMEOUT",
            ApiErrorCode::SnapshotUnavailable => "SNAPSHOT_UNAVAILABLE",
            ApiErrorCode::EffectUncertain => "EFFECT_UNCERTAIN",
            ApiErrorCode::EventGap => "EVENT_GAP",
            ApiErrorCode::SandboxFailure => "SANDBOX_FAILURE",
            ApiErrorCode::InternalError => "INTERNAL_ERROR",
            ApiErrorCode::InvalidPrecondition => "INVALID_PRECONDITION",
            ApiErrorCode::UnsupportedConsistency => "UNSUPPORTED_CONSISTENCY",
            ApiErrorCode::FencedLease => "FENCED_LEASE",
            ApiErrorCode::BusinessOutcomeUnknown => "BUSINESS_OUTCOME_UNKNOWN",
            ApiErrorCode::StreamCursorIncomplete => "STREAM_CURSOR_INCOMPLETE",
        }
    }
}

/// Client handling contract. None of these variants authorizes blind replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryPolicy {
    NoRetry,
    RereadAndReplan,
    RespectRetryAfter,
    QueryActionStatus,
}

impl RetryPolicy {
    /// Only capacity rejections allow a delayed retry of side-effect-free jobs.
    pub fn permits_side_effect_free_retry(self) -> bool {
        matches!(self, RetryPolicy::RespectRetryAfter)
    }

    /// Conflicts and uncertain effects require fresh reads or reconciliation.
    pub fn requires_reconciliation(self) -> bool {
        matches!(
            self,
            RetryPolicy::RereadAndReplan | RetryPolicy::QueryActionStatus
        )
    }
}

/// Proposed HTTP status only; dual-status families pick the primary status here.
pub fn http_status(code: ApiErrorCode) -> u16 {
    match code {
        ApiErrorCode::InvalidRequest
        | ApiErrorCode::InvalidDag
        | ApiErrorCode::InvalidPrecondition => 400,
        ApiErrorCode::Unauthenticated => 401,
        ApiErrorCode::PermissionDenied | ApiErrorCode::PolicyViolation => 403,
        ApiErrorCode::NotFound => 404,
        ApiErrorCode::Timeout => 408,
        // Conflict family: 409 only; 410 Gone is a separate resync-window signal.
        ApiErrorCode::Conflict
        | ApiErrorCode::StaleSnapshot
        | ApiErrorCode::IdempotencyKeyReuse
        | ApiErrorCode::EffectUncertain
        | ApiErrorCode::EventGap
        | ApiErrorCode::FencedLease
        | ApiErrorCode::BusinessOutcomeUnknown
        | ApiErrorCode::StreamCursorIncomplete => 409,
        ApiErrorCode::UnsupportedFeature | ApiErrorCode::UnsupportedConsistency => 422,
        // 503 is the alternate status for capacity rejection; fixture reports 429.
        ApiErrorCode::ResourceExhausted => 429,
        ApiErrorCode::SnapshotUnavailable | ApiErrorCode::SandboxFailure => 503,
        ApiErrorCode::InternalError => 500,
    }
}

/// Handling semantics: conflict = re-read/replan, uncertain = reconcile, capacity = Retry-After.
pub fn retry_policy(code: ApiErrorCode) -> RetryPolicy {
    match code {
        ApiErrorCode::Conflict
        | ApiErrorCode::StaleSnapshot
        | ApiErrorCode::IdempotencyKeyReuse
        | ApiErrorCode::FencedLease
        | ApiErrorCode::EventGap
        | ApiErrorCode::StreamCursorIncomplete => RetryPolicy::RereadAndReplan,
        ApiErrorCode::ResourceExhausted | ApiErrorCode::SnapshotUnavailable => {
            RetryPolicy::RespectRetryAfter
        }
        // Timeout may have left side effects; reconcile instead of retrying.
        ApiErrorCode::EffectUncertain
        | ApiErrorCode::BusinessOutcomeUnknown
        | ApiErrorCode::Timeout => RetryPolicy::QueryActionStatus,
        ApiErrorCode::InvalidRequest
        | ApiErrorCode::InvalidDag
        | ApiErrorCode::InvalidPrecondition
        | ApiErrorCode::Unauthenticated
        | ApiErrorCode::PermissionDenied
        | ApiErrorCode::PolicyViolation
        | ApiErrorCode::NotFound
        | ApiErrorCode::UnsupportedFeature
        | ApiErrorCode::UnsupportedConsistency
        | ApiErrorCode::SandboxFailure
        | ApiErrorCode::InternalError => RetryPolicy::NoRetry,
    }
}

/// Map an internal engine error to the public vocabulary; never leak internal variants.
pub fn from_engine_error(error: &EngineError) -> ApiErrorCode {
    match error {
        EngineError::InvalidDag => ApiErrorCode::InvalidDag,
        EngineError::InvalidLocator | EngineError::ActionabilityFailed => {
            ApiErrorCode::InvalidRequest
        }
        // EngineError::Unauthorized is emitted for cross-tenant dereference,
        // forged identities and policy violations — an authorization denial
        // (403), not a missing/invalid credential (401). See DD §8.6.
        EngineError::Unauthorized => ApiErrorCode::PermissionDenied,
        EngineError::Conflict | EngineError::InvalidTransition => ApiErrorCode::Conflict,
        EngineError::StaleSnapshot => ApiErrorCode::StaleSnapshot,
        EngineError::InvalidPrecondition => ApiErrorCode::InvalidPrecondition,
        EngineError::UnsupportedFeature => ApiErrorCode::UnsupportedFeature,
        EngineError::IdempotencyKeyReuse => ApiErrorCode::IdempotencyKeyReuse,
        EngineError::StaleLease => ApiErrorCode::FencedLease,
        EngineError::EffectUncertain => ApiErrorCode::EffectUncertain,
        EngineError::EventGap => ApiErrorCode::EventGap,
        EngineError::Expired => ApiErrorCode::Timeout,
        EngineError::ResourceExhausted => ApiErrorCode::ResourceExhausted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_status_follows_design_table() {
        let cases = [
            (ApiErrorCode::InvalidRequest, 400),
            (ApiErrorCode::InvalidDag, 400),
            (ApiErrorCode::InvalidPrecondition, 400),
            (ApiErrorCode::Unauthenticated, 401),
            (ApiErrorCode::PermissionDenied, 403),
            (ApiErrorCode::PolicyViolation, 403),
            (ApiErrorCode::NotFound, 404),
            (ApiErrorCode::Timeout, 408),
            (ApiErrorCode::Conflict, 409),
            (ApiErrorCode::StaleSnapshot, 409),
            (ApiErrorCode::IdempotencyKeyReuse, 409),
            (ApiErrorCode::EffectUncertain, 409),
            (ApiErrorCode::EventGap, 409),
            (ApiErrorCode::FencedLease, 409),
            (ApiErrorCode::BusinessOutcomeUnknown, 409),
            (ApiErrorCode::StreamCursorIncomplete, 409),
            (ApiErrorCode::UnsupportedFeature, 422),
            (ApiErrorCode::UnsupportedConsistency, 422),
            (ApiErrorCode::ResourceExhausted, 429),
            (ApiErrorCode::SnapshotUnavailable, 503),
            (ApiErrorCode::SandboxFailure, 503),
            (ApiErrorCode::InternalError, 500),
        ];
        for (code, expected) in cases {
            assert_eq!(http_status(code), expected, "{:?}", code);
        }
    }

    #[test]
    fn retry_policy_families_are_disjoint() {
        for code in [
            ApiErrorCode::Conflict,
            ApiErrorCode::StaleSnapshot,
            ApiErrorCode::IdempotencyKeyReuse,
            ApiErrorCode::FencedLease,
            ApiErrorCode::EventGap,
            ApiErrorCode::StreamCursorIncomplete,
        ] {
            let policy = retry_policy(code);
            assert_eq!(policy, RetryPolicy::RereadAndReplan, "{:?}", code);
            assert!(policy.requires_reconciliation());
            assert!(!policy.permits_side_effect_free_retry());
        }
        for code in [
            ApiErrorCode::EffectUncertain,
            ApiErrorCode::BusinessOutcomeUnknown,
            ApiErrorCode::Timeout,
        ] {
            let policy = retry_policy(code);
            assert_eq!(policy, RetryPolicy::QueryActionStatus, "{:?}", code);
            assert!(policy.requires_reconciliation());
            assert!(!policy.permits_side_effect_free_retry());
        }
        for code in [
            ApiErrorCode::ResourceExhausted,
            ApiErrorCode::SnapshotUnavailable,
        ] {
            let policy = retry_policy(code);
            assert_eq!(policy, RetryPolicy::RespectRetryAfter, "{:?}", code);
            assert!(policy.permits_side_effect_free_retry());
        }
        for code in [
            ApiErrorCode::InvalidRequest,
            ApiErrorCode::InvalidDag,
            ApiErrorCode::InvalidPrecondition,
            ApiErrorCode::Unauthenticated,
            ApiErrorCode::PermissionDenied,
            ApiErrorCode::PolicyViolation,
            ApiErrorCode::NotFound,
            ApiErrorCode::UnsupportedFeature,
            ApiErrorCode::UnsupportedConsistency,
            ApiErrorCode::SandboxFailure,
            ApiErrorCode::InternalError,
        ] {
            assert_eq!(retry_policy(code), RetryPolicy::NoRetry, "{:?}", code);
        }
    }

    #[test]
    fn all_engine_errors_have_public_mapping() {
        let cases = [
            (EngineError::InvalidDag, ApiErrorCode::InvalidDag),
            (EngineError::InvalidLocator, ApiErrorCode::InvalidRequest),
            (
                EngineError::ActionabilityFailed,
                ApiErrorCode::InvalidRequest,
            ),
            (EngineError::Unauthorized, ApiErrorCode::PermissionDenied),
            (EngineError::Conflict, ApiErrorCode::Conflict),
            (EngineError::InvalidTransition, ApiErrorCode::Conflict),
            (EngineError::StaleSnapshot, ApiErrorCode::StaleSnapshot),
            (
                EngineError::InvalidPrecondition,
                ApiErrorCode::InvalidPrecondition,
            ),
            (
                EngineError::UnsupportedFeature,
                ApiErrorCode::UnsupportedFeature,
            ),
            (
                EngineError::IdempotencyKeyReuse,
                ApiErrorCode::IdempotencyKeyReuse,
            ),
            (EngineError::StaleLease, ApiErrorCode::FencedLease),
            (EngineError::EffectUncertain, ApiErrorCode::EffectUncertain),
            (EngineError::EventGap, ApiErrorCode::EventGap),
            (EngineError::Expired, ApiErrorCode::Timeout),
            (
                EngineError::ResourceExhausted,
                ApiErrorCode::ResourceExhausted,
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(from_engine_error(&error), expected, "{:?}", error);
        }
    }

    #[test]
    fn code_strings_are_canonical() {
        assert_eq!(ApiErrorCode::StaleSnapshot.as_str(), "STALE_SNAPSHOT");
        assert_eq!(
            ApiErrorCode::BusinessOutcomeUnknown.as_str(),
            "BUSINESS_OUTCOME_UNKNOWN"
        );
        assert_eq!(
            ApiErrorCode::StreamCursorIncomplete.as_str(),
            "STREAM_CURSOR_INCOMPLETE"
        );
    }
}
