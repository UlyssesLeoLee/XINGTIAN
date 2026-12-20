//! P4-05 — 出站双重权限门与效果意图夹具（受控进程内夹具 / controlled in-process fixture）。
//!
//! 【边界声明 / Scope and non-guarantees】
//! - 本模块不发送任何字节、不打开 socket、不做 DNS 解析、不建立连接；不读写文件系统，
//!   不使用时钟、线程或随机数。它只做确定性的进程内策略与状态判定。
//! - 这不是网络 broker 实现，不是浏览器，不是沙箱，也不是安全验收证据
//!   （NOT a network broker / browser / sandbox / security acceptance artifact）。
//!   测试通过仅表示夹具语义自洽，不代表真实出口被强制阻断。
//! - DNS rebinding、连接 IP 分类、TLS/SNI 一致性、响应可见性等由外部 harness 负责；
//!   本夹具不执行这些检查，也不声称覆盖它们。
//!
//! 【规则 / Rules】
//! - 出站需“任务权限 + 目标权限”双重门：`task_grants` 中 `task_id` 必须绑定到 `origin`，
//!   且 `target_grants` 必须包含 `(origin, target_digest)` 对；缺一即 `Unauthorized`。
//! - 重定向每一跳都必须以新的目标重新调用 `check_egress`；复用上一跳授权视为越权。
//! - 可能产生外部效果的动作必须先 `record_intent`（意图先落盘语义；本夹具仅在内存记录，
//!   无真实持久化），再 `dispatch`。
//! - transport observed 不等于业务成功；`Dispatched` 仅表示夹具已记录发送决定，不代表对端成功。
//! - `Uncertain` 永不自动重发；只有受信任的 `reconcile` 才能确认业务结果并进入 `Reconciled`。
//! - `retry_safe` 仅对 `Intent` 为真；`Dispatched` / `Uncertain` / `Reconciled` 一律为假。
//!
//! 【校验顺序 / Validation order】
//! - `dispatch`：(1) `check_egress` 双重门优先，失败 -> `Unauthorized`；
//!   (2) `effect_id` 无匹配 `Intent`（含空白 id）-> `InvalidPrecondition`；
//!   (3) 已 `Dispatched` / `Uncertain` / `Reconciled` -> `Conflict`；
//!   (4) 通过才把状态置为 `Dispatched`。整个过程不发送任何字节。
//! - `mark_uncertain`：仅 `Dispatched` -> `Uncertain`；其余（含未知 id）-> `InvalidTransition`。
//! - `reconcile`：仅 `Uncertain` -> `Reconciled`；其余（含未知 id）-> `InvalidTransition`。
//! - `retry_safe` / `state`：未知 effect id -> `InvalidPrecondition`。
//!
//! EN: A deterministic in-process fixture that sends no bytes, opens no socket,
//! does no DNS resolution or connection, and touches no filesystem, clock,
//! threads or randomness. It is NOT a network broker, browser, sandbox, or
//! security acceptance evidence. Egress requires BOTH a task grant binding
//! task_id to origin AND a target grant for (origin, target_digest); every
//! redirect hop must re-run `check_egress` with the new target. Record an
//! effect intent before dispatch (in-memory here: no real durable write).
//! Transport observation is not business success; `Uncertain` is never
//! auto-replayed, and only a trusted `reconcile` confirms the outcome.
//! Dispatch validation order: egress gate first (Unauthorized), missing intent
//! second (InvalidPrecondition), non-Intent state third (Conflict), then mark
//! Dispatched.
use crate::{EngineError, EngineResult};
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

/// Lifecycle of one recorded effect attempt in the fixture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectState {
    /// Intent recorded; no dispatch decision yet. Only this state is retry-safe.
    Intent,
    /// Dispatch decision recorded. Nothing was actually sent; outcome unknown.
    Dispatched,
    /// Dispatch outcome unknown; never auto-replayed, needs trusted reconcile.
    Uncertain,
    /// Business outcome confirmed by trusted reconcile; never retry-safe.
    Reconciled,
}

/// Deterministic, in-memory dual-gate egress fixture. See module docs for scope.
#[derive(Clone, Debug, Default)]
pub struct EgressBroker {
    task_grants: BTreeMap<String, String>,
    target_grants: BTreeSet<String>,
    intents: BTreeMap<String, String>,
    states: BTreeMap<String, EffectState>,
}

/// Length-prefixed encoding keeps `(origin, target_digest)` pairs unambiguous
/// even when either component contains ':' or other delimiter-like characters.
fn target_key(origin: &str, target_digest: &str) -> String {
    let origin_len = origin.len();
    format!("{origin_len}:{origin}{target_digest}")
}

impl EgressBroker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Grant a task permission for exactly one origin. Grants are immutable:
    /// a repeated task id (same or different origin after trim) is rejected.
    pub fn grant_task(&mut self, task_id: &str, origin: &str) -> EngineResult<()> {
        let task_id = task_id.trim();
        let origin = origin.trim();
        if task_id.is_empty() || origin.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        match self.task_grants.entry(task_id.to_string()) {
            Entry::Occupied(_) => Err(EngineError::InvalidTransition),
            Entry::Vacant(slot) => {
                slot.insert(origin.to_string());
                Ok(())
            }
        }
    }

    /// Grant target permission for one `(origin, target_digest)` pair.
    /// Repeating the same pair after trim is an `InvalidTransition`.
    pub fn grant_target(&mut self, origin: &str, target_digest: &str) -> EngineResult<()> {
        let origin = origin.trim();
        let target_digest = target_digest.trim();
        if origin.is_empty() || target_digest.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if self.target_grants.insert(target_key(origin, target_digest)) {
            Ok(())
        } else {
            Err(EngineError::InvalidTransition)
        }
    }

    /// Dual permission gate: both the task->origin grant and the
    /// (origin, target_digest) target grant are required. Missing either fails.
    /// Sends nothing; callers must re-invoke this for every redirect hop.
    pub fn check_egress(
        &self,
        task_id: &str,
        origin: &str,
        target_digest: &str,
    ) -> EngineResult<()> {
        let task_id = task_id.trim();
        let origin = origin.trim();
        let target_digest = target_digest.trim();
        let granted_origin = self
            .task_grants
            .get(task_id)
            .ok_or(EngineError::Unauthorized)?;
        if granted_origin != origin {
            return Err(EngineError::Unauthorized);
        }
        if !self
            .target_grants
            .contains(&target_key(origin, target_digest))
        {
            return Err(EngineError::Unauthorized);
        }
        Ok(())
    }

    /// Record (simulate persisting) the intent for a possibly side-effecting
    /// effect before any dispatch decision. Duplicate effect id -> `Conflict`.
    pub fn record_intent(&mut self, effect_id: &str, task_id: &str) -> EngineResult<()> {
        let effect_id = effect_id.trim();
        let task_id = task_id.trim();
        if effect_id.is_empty() || task_id.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        match self.intents.entry(effect_id.to_string()) {
            Entry::Occupied(_) => Err(EngineError::Conflict),
            Entry::Vacant(slot) => {
                slot.insert(task_id.to_string());
                self.states
                    .insert(effect_id.to_string(), EffectState::Intent);
                Ok(())
            }
        }
    }

    /// Advance an intent to `Dispatched` after passing the dual gate.
    /// No bytes are sent and no connection is attempted.
    pub fn dispatch(
        &mut self,
        effect_id: &str,
        task_id: &str,
        origin: &str,
        target_digest: &str,
    ) -> EngineResult<()> {
        let task_id = task_id.trim();
        let origin = origin.trim();
        let target_digest = target_digest.trim();
        // (1) Egress gate takes precedence over every effect-level check.
        self.check_egress(task_id, origin, target_digest)?;
        // (2) A matching intent must have been recorded first.
        let effect_id = effect_id.trim();
        match self.intents.get(effect_id) {
            Some(intent_task) if intent_task == task_id => {}
            _ => return Err(EngineError::InvalidPrecondition),
        }
        // (3) The effect must still be at Intent, not dispatched/terminal.
        match self.states.get(effect_id) {
            Some(EffectState::Intent) => {}
            Some(_) => return Err(EngineError::Conflict),
            None => return Err(EngineError::InvalidPrecondition),
        }
        self.states
            .insert(effect_id.to_string(), EffectState::Dispatched);
        Ok(())
    }

    /// Mark a dispatched attempt outcome-unknown. Only `Dispatched` qualifies.
    pub fn mark_uncertain(&mut self, effect_id: &str) -> EngineResult<()> {
        let effect_id = effect_id.trim();
        match self.states.get(effect_id) {
            Some(EffectState::Dispatched) => {
                self.states
                    .insert(effect_id.to_string(), EffectState::Uncertain);
                Ok(())
            }
            _ => Err(EngineError::InvalidTransition),
        }
    }

    /// Trusted reconciliation is the only way to confirm a business outcome.
    pub fn reconcile(&mut self, effect_id: &str) -> EngineResult<()> {
        let effect_id = effect_id.trim();
        match self.states.get(effect_id) {
            Some(EffectState::Uncertain) => {
                self.states
                    .insert(effect_id.to_string(), EffectState::Reconciled);
                Ok(())
            }
            _ => Err(EngineError::InvalidTransition),
        }
    }

    /// Only a never-dispatched intent is safe to (re)attempt. Pure read:
    /// calling it never changes state and never replays an uncertain effect.
    pub fn retry_safe(&self, effect_id: &str) -> EngineResult<bool> {
        match self.states.get(effect_id.trim()) {
            Some(EffectState::Intent) => Ok(true),
            Some(_) => Ok(false),
            None => Err(EngineError::InvalidPrecondition),
        }
    }

    pub fn state(&self, effect_id: &str) -> EngineResult<EffectState> {
        self.states
            .get(effect_id.trim())
            .copied()
            .ok_or(EngineError::InvalidPrecondition)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fully_granted() -> EgressBroker {
        let mut broker = EgressBroker::new();
        broker.grant_task("task-1", "https://origin.test").unwrap();
        broker
            .grant_target("https://origin.test", "digest-1")
            .unwrap();
        broker
    }

    fn intent_ready() -> EgressBroker {
        let mut broker = fully_granted();
        broker.record_intent("eff-1", "task-1").unwrap();
        broker
    }

    #[test]
    fn grant_task_trims_and_rejects_duplicates() {
        let mut broker = EgressBroker::new();
        assert_eq!(
            broker.grant_task("  ", "https://origin.test"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            broker.grant_task("task-1", "   "),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(broker
            .grant_task(" task-1 ", " https://origin.test ")
            .is_ok());
        assert_eq!(
            broker.grant_task("task-1", "https://origin.test"),
            Err(EngineError::InvalidTransition)
        );
        assert_eq!(
            broker.grant_task("task-1", "https://other.test"),
            Err(EngineError::InvalidTransition)
        );
        assert!(broker
            .check_egress("task-1", "https://origin.test", "digest-x")
            .is_err());
    }

    #[test]
    fn grant_target_trims_and_rejects_duplicates() {
        let mut broker = EgressBroker::new();
        assert_eq!(
            broker.grant_target("", "digest-1"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            broker.grant_target("https://origin.test", "  "),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(broker
            .grant_target(" https://origin.test ", " digest-1 ")
            .is_ok());
        assert_eq!(
            broker.grant_target("https://origin.test", "digest-1"),
            Err(EngineError::InvalidTransition)
        );
    }

    #[test]
    fn check_egress_requires_both_grants() {
        let mut broker = EgressBroker::new();
        assert_eq!(
            broker.check_egress("task-1", "https://origin.test", "digest-1"),
            Err(EngineError::Unauthorized)
        );
        broker.grant_task("task-1", "https://origin.test").unwrap();
        assert_eq!(
            broker.check_egress("task-1", "https://origin.test", "digest-1"),
            Err(EngineError::Unauthorized)
        );
        broker
            .grant_target("https://origin.test", "digest-1")
            .unwrap();
        assert!(broker
            .check_egress("task-1", "https://origin.test", "digest-1")
            .is_ok());
    }

    #[test]
    fn check_egress_is_scoped_to_task_origin_and_digest() {
        let mut broker = fully_granted();
        assert_eq!(
            broker.check_egress("task-other", "https://origin.test", "digest-1"),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(
            broker.check_egress("task-1", "https://other.test", "digest-1"),
            Err(EngineError::Unauthorized)
        );
        assert_eq!(
            broker.check_egress("task-1", "https://origin.test", "digest-other"),
            Err(EngineError::Unauthorized)
        );
        // A target granted to a different origin does not authorize this origin.
        broker
            .grant_target("https://other.test", "digest-2")
            .unwrap();
        assert_eq!(
            broker.check_egress("task-1", "https://origin.test", "digest-2"),
            Err(EngineError::Unauthorized)
        );
    }

    #[test]
    fn target_key_is_unambiguous_for_delimiter_like_inputs() {
        let mut broker = EgressBroker::new();
        broker.grant_task("t", "a:b").unwrap();
        broker.grant_target("a:b", "c").unwrap();
        assert!(broker.check_egress("t", "a:b", "c").is_ok());
        assert_eq!(
            broker.check_egress("t", "a", ":bc"),
            Err(EngineError::Unauthorized)
        );
    }

    #[test]
    fn record_intent_requires_ids_and_rejects_duplicate() {
        let mut broker = fully_granted();
        assert_eq!(
            broker.record_intent(" ", "task-1"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            broker.record_intent("eff-1", " "),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(broker.record_intent(" eff-1 ", " task-1 ").is_ok());
        assert_eq!(
            broker.record_intent("eff-1", "task-1"),
            Err(EngineError::Conflict)
        );
        assert_eq!(broker.state("eff-1"), Ok(EffectState::Intent));
        assert_eq!(broker.retry_safe("eff-1"), Ok(true));
    }

    #[test]
    fn dispatch_checks_egress_before_intent() {
        let mut broker = EgressBroker::new();
        assert_eq!(
            broker.dispatch("eff-1", "task-1", "https://origin.test", "digest-1"),
            Err(EngineError::Unauthorized)
        );
        broker.grant_task("task-1", "https://origin.test").unwrap();
        broker
            .grant_target("https://origin.test", "digest-1")
            .unwrap();
        assert_eq!(
            broker.dispatch("eff-1", "task-1", "https://origin.test", "digest-1"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(broker.state("eff-1"), Err(EngineError::InvalidPrecondition));
    }

    #[test]
    fn dispatch_binds_effect_to_its_recorded_task() {
        let mut broker = fully_granted();
        broker.grant_task("task-2", "https://origin.test").unwrap();
        broker.record_intent("eff-1", "task-1").unwrap();
        assert_eq!(
            broker.dispatch("eff-1", "task-2", "https://origin.test", "digest-1"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(broker.state("eff-1"), Ok(EffectState::Intent));
    }

    #[test]
    fn dispatch_is_single_shot_and_stops_retry_safety() {
        let mut broker = intent_ready();
        assert!(broker
            .dispatch("eff-1", "task-1", "https://origin.test", "digest-1")
            .is_ok());
        assert_eq!(broker.state("eff-1"), Ok(EffectState::Dispatched));
        assert_eq!(broker.retry_safe("eff-1"), Ok(false));
        assert_eq!(
            broker.dispatch("eff-1", "task-1", "https://origin.test", "digest-1"),
            Err(EngineError::Conflict)
        );
    }

    #[test]
    fn mark_uncertain_only_from_dispatched() {
        let mut broker = intent_ready();
        assert_eq!(
            broker.mark_uncertain("eff-1"),
            Err(EngineError::InvalidTransition)
        );
        assert_eq!(
            broker.mark_uncertain("unknown"),
            Err(EngineError::InvalidTransition)
        );
        broker
            .dispatch("eff-1", "task-1", "https://origin.test", "digest-1")
            .unwrap();
        assert!(broker.mark_uncertain("eff-1").is_ok());
        assert_eq!(broker.state("eff-1"), Ok(EffectState::Uncertain));
        assert_eq!(broker.retry_safe("eff-1"), Ok(false));
        assert_eq!(
            broker.mark_uncertain("eff-1"),
            Err(EngineError::InvalidTransition)
        );
    }

    #[test]
    fn reconcile_only_from_uncertain() {
        let mut broker = intent_ready();
        assert_eq!(
            broker.reconcile("eff-1"),
            Err(EngineError::InvalidTransition)
        );
        broker
            .dispatch("eff-1", "task-1", "https://origin.test", "digest-1")
            .unwrap();
        assert_eq!(
            broker.reconcile("eff-1"),
            Err(EngineError::InvalidTransition)
        );
        broker.mark_uncertain("eff-1").unwrap();
        assert!(broker.reconcile("eff-1").is_ok());
        assert_eq!(broker.state("eff-1"), Ok(EffectState::Reconciled));
        assert_eq!(broker.retry_safe("eff-1"), Ok(false));
        assert_eq!(
            broker.reconcile("eff-1"),
            Err(EngineError::InvalidTransition)
        );
    }

    #[test]
    fn retry_safe_is_pure_and_rejects_unknown_effect() {
        let mut broker = intent_ready();
        assert_eq!(
            broker.retry_safe("unknown"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(broker.retry_safe("eff-1"), Ok(true));
        assert_eq!(broker.state("eff-1"), Ok(EffectState::Intent));
        broker
            .dispatch("eff-1", "task-1", "https://origin.test", "digest-1")
            .unwrap();
        broker.mark_uncertain("eff-1").unwrap();
        assert_eq!(broker.retry_safe("eff-1"), Ok(false));
        assert_eq!(broker.state("eff-1"), Ok(EffectState::Uncertain));
    }

    #[test]
    fn effect_state_traits_are_stable() {
        assert_eq!(EffectState::Intent, EffectState::Intent);
        assert_ne!(EffectState::Dispatched, EffectState::Uncertain);
        assert_eq!(EffectState::Reconciled.clone(), EffectState::Reconciled);
        assert_eq!(format!("{:?}", EffectState::Intent), "Intent");
        let default = EgressBroker::default();
        assert_eq!(
            default.state("eff-1"),
            Err(EngineError::InvalidPrecondition)
        );
    }
}
