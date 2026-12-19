//! Structured ActionStatus contract (FR-035/049/054, DD §8.4/8.4.1, ADR-DD-006).
//!
//! Design contract only — there is no live HTTP server in the POC. The fields
//! mirror `schemas/http/v1/ActionStatus.schema.json` and encode the v1.1 rule:
//! `dispatch`, `transport_observation` and `business_outcome` are separate; an
//! HTTP response is transport evidence, never business success; and an uncertain
//! effect is never retry-safe. No serde dependency — serialization is a simple
//! deterministic JSON writer for fixture use.

use crate::effects::{BusinessOutcome, Effect, EffectState};
use crate::{EngineError, EngineResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispatchState {
    NotStarted,
    Attempted,
    Rejected,
}

impl DispatchState {
    pub fn as_str(self) -> &'static str {
        match self {
            DispatchState::NotStarted => "not_started",
            DispatchState::Attempted => "attempted",
            DispatchState::Rejected => "rejected",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportObservation {
    None,
    HttpResponseObserved,
    ConnectionLost,
    Unknown,
}

impl TransportObservation {
    pub fn as_str(self) -> &'static str {
        match self {
            TransportObservation::None => "none",
            TransportObservation::HttpResponseObserved => "http_response_observed",
            TransportObservation::ConnectionLost => "connection_lost",
            TransportObservation::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireEffectsState {
    None,
    Pending,
    ConfirmedTransport,
    Uncertain,
    Rejected,
}

impl WireEffectsState {
    pub fn as_str(self) -> &'static str {
        match self {
            WireEffectsState::None => "none",
            WireEffectsState::Pending => "pending",
            WireEffectsState::ConfirmedTransport => "confirmed_transport",
            WireEffectsState::Uncertain => "uncertain",
            WireEffectsState::Rejected => "rejected",
        }
    }
}

/// The public ActionStatus projection. `additionalProperties` are intentionally
/// closed to match the schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionStatus {
    pub api_version: &'static str,
    pub action_id: String,
    pub backend: &'static str,
    pub dispatch: DispatchState,
    pub transport_observation: TransportObservation,
    pub business_outcome: BusinessOutcome,
    pub effects_state: WireEffectsState,
    pub retry_safe: bool,
    pub http_status: Option<u16>,
}

impl ActionStatus {
    pub const API_VERSION: &'static str = "aiweb/v1";

    /// Derive a wire status from the in-memory effect ledger entry. The mapping
    /// deliberately refuses to equate an HTTP 200 with confirmed business success.
    pub fn from_effect(effect: &Effect, backend: &'static str) -> EngineResult<Self> {
        if backend.is_empty() || effect.action_id.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let (dispatch, transport, effects) = match effect.state {
            EffectState::Accepted => (
                DispatchState::NotStarted,
                TransportObservation::None,
                WireEffectsState::None,
            ),
            EffectState::Executing => (
                DispatchState::Attempted,
                TransportObservation::Unknown,
                WireEffectsState::Pending,
            ),
            EffectState::ConfirmedTransport => (
                DispatchState::Attempted,
                TransportObservation::HttpResponseObserved,
                WireEffectsState::ConfirmedTransport,
            ),
            EffectState::FailedNoEffect => (
                DispatchState::Attempted,
                TransportObservation::ConnectionLost,
                WireEffectsState::None,
            ),
            EffectState::Uncertain => (
                DispatchState::Attempted,
                TransportObservation::ConnectionLost,
                WireEffectsState::Uncertain,
            ),
            EffectState::Rejected => (
                DispatchState::Rejected,
                TransportObservation::None,
                WireEffectsState::Rejected,
            ),
        };
        // retry_safe is independent of transport confirmation: only a business-
        // reconciled effect or a known no-effect may ever be retried. An UNCERTAIN
        // transport effect is never retry-safe even if a trusted service
        // reconciled the business outcome: reconciliation confirms WHAT happened,
        // not that the effect can be replayed. effects_state=uncertain together
        // with retry_safe=true would invite auto-replay of an unknown effect
        // (DD §6.4.1, RED-DD-008).
        let retry_safe = effects != WireEffectsState::Uncertain
            && (matches!(
                effect.business,
                BusinessOutcome::ConfirmedByTrustedReconciliation
            ) || matches!(
                effect.state,
                EffectState::FailedNoEffect | EffectState::Rejected
            ));

        Ok(Self {
            api_version: Self::API_VERSION,
            action_id: effect.action_id.clone(),
            backend,
            dispatch,
            transport_observation: transport,
            business_outcome: effect.business.clone(),
            effects_state: effects,
            retry_safe,
            http_status: None,
        })
    }

    pub fn business_str(&self) -> &'static str {
        match self.business_outcome {
            BusinessOutcome::Unverified => "unverified",
            BusinessOutcome::ConfirmedByTrustedReconciliation => {
                "confirmed_by_trusted_reconciliation"
            }
        }
    }

    /// Deterministic JSON serialization for fixture contracts (no serde).
    pub fn to_json(&self) -> String {
        let http = match self.http_status {
            Some(v) => v.to_string(),
            None => "null".to_string(),
        };
        format!(
            "{{\"api_version\":\"{}\",\"action_id\":\"{}\",\"backend\":\"{}\",\"dispatch\":\"{}\",\"transport_observation\":\"{}\",\"business_outcome\":\"{}\",\"effects_state\":\"{}\",\"retry_safe\":{},\"http_status\":{}}}",
            self.api_version,
            escape_json(&self.action_id),
            self.backend,
            self.dispatch.as_str(),
            self.transport_observation.as_str(),
            self.business_str(),
            self.effects_state.as_str(),
            self.retry_safe,
            http
        )
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(state: EffectState, business: BusinessOutcome) -> Effect {
        Effect {
            id: "e1".into(),
            action_id: "act-1".into(),
            state,
            business,
            attempts: 1,
        }
    }

    #[test]
    fn http_200_is_not_business_success() {
        let e = effect(EffectState::ConfirmedTransport, BusinessOutcome::Unverified);
        let s = ActionStatus::from_effect(&e, "aiweb-native").unwrap();
        assert_eq!(
            s.transport_observation,
            TransportObservation::HttpResponseObserved
        );
        assert_eq!(s.business_outcome, BusinessOutcome::Unverified);
        assert_eq!(s.effects_state, WireEffectsState::ConfirmedTransport);
        assert!(!s.retry_safe);
    }

    #[test]
    fn uncertain_is_never_retry_safe() {
        let e = effect(EffectState::Uncertain, BusinessOutcome::Unverified);
        let s = ActionStatus::from_effect(&e, "aiweb-native").unwrap();
        assert_eq!(s.effects_state, WireEffectsState::Uncertain);
        assert!(!s.retry_safe);
        assert!(s.to_json().contains("\"retry_safe\":false"));
    }

    #[test]
    fn reconciled_effect_is_retry_safe() {
        let e = effect(
            EffectState::ConfirmedTransport,
            BusinessOutcome::ConfirmedByTrustedReconciliation,
        );
        let s = ActionStatus::from_effect(&e, "aiweb-native").unwrap();
        assert!(s.retry_safe);
        assert!(s.to_json().contains("confirmed_by_trusted_reconciliation"));
    }

    #[test]
    fn rejected_dispatch_is_explicit() {
        let mut e = effect(EffectState::Rejected, BusinessOutcome::Unverified);
        e.action_id.clear();
        assert_eq!(
            ActionStatus::from_effect(&e, "aiweb-native"),
            Err(EngineError::InvalidPrecondition)
        );
    }

    #[test]
    fn json_field_set_is_closed() {
        let e = effect(EffectState::Accepted, BusinessOutcome::Unverified);
        let json = ActionStatus::from_effect(&e, "chromium-oracle")
            .unwrap()
            .to_json();
        for field in [
            "api_version",
            "action_id",
            "backend",
            "dispatch",
            "transport_observation",
            "business_outcome",
            "effects_state",
            "retry_safe",
            "http_status",
        ] {
            assert!(json.contains(field), "missing field {field}");
        }
    }
}
