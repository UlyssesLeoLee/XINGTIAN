//! P4-05 集成红测 / deterministic integration regressions for the egress fixture.
//!
//! 【fixture / 非验收边界声明】
//! 本文件仅验证受控进程内夹具的确定性与 fail-closed 语义：不发送任何字节、不打开 socket、
//! 不做 DNS 解析或建立连接、不读写文件系统、不使用时钟/线程/随机数。
//! 这不是网络 broker、浏览器、沙箱，也不是安全验收证据（NOT a network broker / browser /
//! sandbox / security acceptance）。测试通过只说明夹具语义自洽，不代表真实出口被强制阻断。
//! EN: controlled in-process fixture only; no bytes sent, no sockets, no DNS, no connections.
//! Not a network broker, browser, sandbox, or security acceptance evidence.
use aiweb_core::network_broker::{EffectState, EgressBroker};
use aiweb_core::EngineError;

const ORIGIN: &str = "https://origin.test";
const DIGEST: &str = "digest-hop-1";

fn granted_broker() -> EgressBroker {
    let mut broker = EgressBroker::new();
    broker.grant_task("task-1", ORIGIN).unwrap();
    broker.grant_target(ORIGIN, DIGEST).unwrap();
    broker
}

fn intent_ready() -> EgressBroker {
    let mut broker = granted_broker();
    broker.record_intent("eff-1", "task-1").unwrap();
    broker
}

fn dispatched() -> EgressBroker {
    let mut broker = intent_ready();
    broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST).unwrap();
    broker
}

#[test]
fn red_p4_05_missing_task_grant_rejected() {
    let mut broker = EgressBroker::new();
    broker.grant_target(ORIGIN, DIGEST).unwrap();
    assert_eq!(
        broker.check_egress("task-1", ORIGIN, DIGEST),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(broker.state("eff-1"), Err(EngineError::InvalidPrecondition));
}

#[test]
fn red_p4_05_missing_target_grant_rejected() {
    let mut broker = EgressBroker::new();
    broker.grant_task("task-1", ORIGIN).unwrap();
    assert_eq!(
        broker.check_egress("task-1", ORIGIN, DIGEST),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_05_dispatch_without_intent_rejected() {
    let mut broker = granted_broker();
    assert_eq!(
        broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST),
        Err(EngineError::InvalidPrecondition)
    );
    // Even with both grants, an intent for a different task does not authorize
    // dispatching this effect under the presented task id.
    let mut broker = granted_broker();
    broker.grant_task("task-2", ORIGIN).unwrap();
    broker.record_intent("eff-1", "task-2").unwrap();
    assert_eq!(
        broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Intent));
}

#[test]
fn red_p4_05_uncertain_not_retry_safe() {
    let mut broker = dispatched();
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Dispatched));
    assert_eq!(broker.retry_safe("eff-1"), Ok(false));
    broker.mark_uncertain("eff-1").unwrap();
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Uncertain));
    assert_eq!(broker.retry_safe("eff-1"), Ok(false));
}

#[test]
fn red_p4_05_intent_duplicate_rejected() {
    let mut broker = granted_broker();
    assert!(broker.record_intent(" eff-1 ", " task-1 ").is_ok());
    assert_eq!(
        broker.record_intent("eff-1", "task-1"),
        Err(EngineError::Conflict)
    );
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Intent));
    assert_eq!(broker.retry_safe("eff-1"), Ok(true));
}

#[test]
fn red_p4_05_reconcile_without_uncertain_rejected() {
    let mut broker = granted_broker();
    assert_eq!(
        broker.reconcile("eff-1"),
        Err(EngineError::InvalidTransition)
    );
    broker.record_intent("eff-1", "task-1").unwrap();
    assert_eq!(
        broker.reconcile("eff-1"),
        Err(EngineError::InvalidTransition)
    );
    broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST).unwrap();
    assert_eq!(
        broker.reconcile("eff-1"),
        Err(EngineError::InvalidTransition)
    );
    broker.mark_uncertain("eff-1").unwrap();
    assert!(broker.reconcile("eff-1").is_ok());
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Reconciled));
}

#[test]
fn red_p4_05_redirect_requires_new_grant() {
    // A new hop is a new target: the previous hop's grant must not carry over.
    let mut broker = dispatched();
    let hop2 = "digest-hop-2";
    assert_eq!(
        broker.check_egress("task-1", ORIGIN, hop2),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        broker.dispatch("eff-2", "task-1", ORIGIN, hop2),
        Err(EngineError::Unauthorized)
    );
    broker.grant_target(ORIGIN, hop2).unwrap();
    assert!(broker.check_egress("task-1", ORIGIN, hop2).is_ok());
    // A different origin on the redirect chain still fails the task binding.
    let redirect_origin = "https://redirect.test";
    broker.grant_target(redirect_origin, hop2).unwrap();
    assert_eq!(
        broker.check_egress("task-1", redirect_origin, hop2),
        Err(EngineError::Unauthorized)
    );
}

#[test]
fn red_p4_05_uncertain_never_auto_replayed() {
    let mut broker = dispatched();
    broker.mark_uncertain("eff-1").unwrap();
    // Reading retry safety is pure: no automatic replay, no state promotion.
    assert_eq!(broker.retry_safe("eff-1"), Ok(false));
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Uncertain));
    assert_ne!(broker.state("eff-1"), Ok(EffectState::Dispatched));
    assert_ne!(broker.state("eff-1"), Ok(EffectState::Reconciled));
    // Re-dispatch is rejected as a conflict; only trusted reconcile may close it.
    assert_eq!(
        broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST),
        Err(EngineError::Conflict)
    );
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Uncertain));
    broker.reconcile("eff-1").unwrap();
    assert_eq!(broker.retry_safe("eff-1"), Ok(false));
}

#[test]
fn red_p4_05_check_egress_precedes_effect_checks() {
    let mut broker = EgressBroker::new();
    broker.record_intent("eff-1", "task-1").unwrap();
    // No grants at all: even a valid intent must be rejected as Unauthorized.
    assert_eq!(
        broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Intent));
}

#[test]
fn red_p4_05_reconciled_is_never_retry_safe() {
    let mut broker = dispatched();
    broker.mark_uncertain("eff-1").unwrap();
    broker.reconcile("eff-1").unwrap();
    assert_eq!(broker.state("eff-1"), Ok(EffectState::Reconciled));
    assert_eq!(broker.retry_safe("eff-1"), Ok(false));
    assert_eq!(
        broker.dispatch("eff-1", "task-1", ORIGIN, DIGEST),
        Err(EngineError::Conflict)
    );
}
