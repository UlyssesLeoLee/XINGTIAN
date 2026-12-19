//! Fixture-level regressions for the public error-code contract (DD §8.6, FR-049).
//! HTTP mapping is a design proposal only; no sockets, no live HTTP server.

use aiweb_core::error_codes::{
    from_engine_error, http_status, retry_policy, ApiErrorCode, RetryPolicy,
};
use aiweb_core::EngineError;

#[test]
fn wp205_stale_snapshot_is_409_reread_and_replan() {
    let code = from_engine_error(&EngineError::StaleSnapshot);
    assert_eq!(code, ApiErrorCode::StaleSnapshot);
    assert_eq!(http_status(code), 409);
    let policy = retry_policy(code);
    assert_eq!(policy, RetryPolicy::RereadAndReplan);
    assert!(policy.requires_reconciliation());
    assert!(!policy.permits_side_effect_free_retry());
}

#[test]
fn wp205_effect_uncertain_is_409_query_status_never_replay() {
    let code = from_engine_error(&EngineError::EffectUncertain);
    assert_eq!(code, ApiErrorCode::EffectUncertain);
    assert_eq!(code.as_str(), "EFFECT_UNCERTAIN");
    assert_eq!(http_status(code), 409);
    let policy = retry_policy(code);
    assert_eq!(policy, RetryPolicy::QueryActionStatus);
    assert_ne!(policy, RetryPolicy::RespectRetryAfter);
    assert!(policy.requires_reconciliation());
    assert!(!policy.permits_side_effect_free_retry());
}

#[test]
fn wp205_unsupported_feature_is_422_no_retry() {
    let code = from_engine_error(&EngineError::UnsupportedFeature);
    assert_eq!(code, ApiErrorCode::UnsupportedFeature);
    assert_eq!(http_status(code), 422);
    assert_eq!(retry_policy(code), RetryPolicy::NoRetry);
}

#[test]
fn wp205_resource_exhausted_is_429_respect_retry_after() {
    let code = from_engine_error(&EngineError::ResourceExhausted);
    assert_eq!(code, ApiErrorCode::ResourceExhausted);
    assert_eq!(http_status(code), 429);
    let policy = retry_policy(code);
    assert_eq!(policy, RetryPolicy::RespectRetryAfter);
    assert!(policy.permits_side_effect_free_retry());
    assert!(!policy.requires_reconciliation());
}

#[test]
fn wp205_event_gap_is_409_reread_and_replan() {
    let code = from_engine_error(&EngineError::EventGap);
    assert_eq!(code, ApiErrorCode::EventGap);
    assert_eq!(http_status(code), 409);
    assert_eq!(retry_policy(code), RetryPolicy::RereadAndReplan);
}

#[test]
fn wp205_v11_codes_have_public_contract() {
    assert_eq!(
        from_engine_error(&EngineError::InvalidPrecondition),
        ApiErrorCode::InvalidPrecondition
    );
    assert_eq!(http_status(ApiErrorCode::InvalidPrecondition), 400);
    assert_eq!(
        retry_policy(ApiErrorCode::InvalidPrecondition),
        RetryPolicy::NoRetry
    );

    assert_eq!(
        from_engine_error(&EngineError::StaleLease),
        ApiErrorCode::FencedLease
    );
    assert_eq!(http_status(ApiErrorCode::FencedLease), 409);
    assert_eq!(
        retry_policy(ApiErrorCode::FencedLease),
        RetryPolicy::RereadAndReplan
    );

    assert_eq!(http_status(ApiErrorCode::UnsupportedConsistency), 422);
    assert_eq!(
        retry_policy(ApiErrorCode::UnsupportedConsistency),
        RetryPolicy::NoRetry
    );

    assert_eq!(http_status(ApiErrorCode::BusinessOutcomeUnknown), 409);
    assert_eq!(
        retry_policy(ApiErrorCode::BusinessOutcomeUnknown),
        RetryPolicy::QueryActionStatus
    );

    assert_eq!(http_status(ApiErrorCode::StreamCursorIncomplete), 409);
    assert_eq!(
        retry_policy(ApiErrorCode::StreamCursorIncomplete),
        RetryPolicy::RereadAndReplan
    );
}
