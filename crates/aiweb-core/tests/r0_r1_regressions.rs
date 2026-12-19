//! R0/R1 integration regressions for the newly implemented task lifecycle,
//! ActionStatus wire contract and capability discovery. Fixture-level only.

use aiweb_core::action_status::{ActionStatus, DispatchState, TransportObservation};
use aiweb_core::capability_manifest::{BehaviorLevel, CapabilityManifest};
use aiweb_core::effects::{BusinessOutcome, Effect, EffectState};
use aiweb_core::task::{
    EffectClass, EffectsState, FinalStatus, Task, TaskSpec, TaskState, TaskTree,
};
use aiweb_core::EngineError;

fn spec(id: &str, class: EffectClass) -> TaskSpec {
    TaskSpec {
        task_id: id.into(),
        owner_agent: "agent-A".into(),
        priority: 1,
        idempotency_key: format!("k-{id}"),
        deadline: None,
        effect_class: class,
    }
}

#[test]
fn red_r1_task_state_orthogonal_to_effect_state() {
    let mut t = Task::new(spec("t-orth", EffectClass::SideEffect)).unwrap();
    t.admit().unwrap();
    t.mark_effects(EffectsState::Uncertain, false).unwrap();
    t.cancel().unwrap();
    assert_eq!(
        t.final_status(),
        FinalStatus {
            task_id: "t-orth".into(),
            lifecycle: TaskState::Cancelled,
            effects_state: EffectsState::Uncertain,
            retry_safe: false,
        }
    );
}

#[test]
fn red_r1_pure_read_cancelled_is_retry_safe() {
    let mut t = Task::new(spec("t-read", EffectClass::PureRead)).unwrap();
    t.admit().unwrap();
    t.cancel().unwrap();
    let f = t.final_status();
    assert_eq!(f.effects_state, EffectsState::None);
    assert!(f.retry_safe);
}

#[test]
fn red_r1_uncertain_effect_cannot_be_upgraded_without_proof() {
    let mut t = Task::new(spec("t-up", EffectClass::SideEffect)).unwrap();
    t.admit().unwrap();
    t.mark_effects(EffectsState::Uncertain, false).unwrap();
    assert_eq!(
        t.mark_effects(EffectsState::Confirmed, false),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(t.effects_state, EffectsState::Uncertain);
}

#[test]
fn red_r1_cancel_tree_preserves_child_uncertain_effects() {
    let mut tree = TaskTree::new();
    let mut root = Task::new(spec("root", EffectClass::PureRead)).unwrap();
    root.admit().unwrap();
    tree.add(root).unwrap();
    let mut child = Task::new(spec("child", EffectClass::SideEffect)).unwrap();
    child.parent_id = Some("root".into());
    child.admit().unwrap();
    child.mark_effects(EffectsState::Uncertain, false).unwrap();
    tree.add(child).unwrap();
    tree.cancel_tree("root").unwrap();
    assert_eq!(tree.get("root").unwrap().state, TaskState::Cancelled);
    assert_eq!(
        tree.get("child").unwrap().effects_state,
        EffectsState::Uncertain
    );
    assert!(!tree.has_orphans());
}

#[test]
fn red_r1_action_status_never_claims_business_success_from_transport() {
    let e = Effect {
        id: "e-200".into(),
        action_id: "act-200".into(),
        state: EffectState::ConfirmedTransport,
        business: BusinessOutcome::Unverified,
        attempts: 1,
    };
    let s = ActionStatus::from_effect(&e, "aiweb-native").unwrap();
    assert_eq!(s.dispatch, DispatchState::Attempted);
    assert_eq!(
        s.transport_observation,
        TransportObservation::HttpResponseObserved
    );
    assert_eq!(s.business_outcome, BusinessOutcome::Unverified);
    assert!(!s.retry_safe);
}

#[test]
fn red_r1_capability_gate_rejects_unsupported_without_fallback() {
    let manifest = CapabilityManifest::current();
    assert_eq!(
        manifest.require("javascript_execution"),
        Err(EngineError::UnsupportedFeature)
    );
    let entry = manifest.require("fixture_strict_cas").unwrap();
    assert_eq!(entry.behavior_level, BehaviorLevel::PocFixtureOnly);
    assert_eq!(entry.oracle_test_id, "RED-DD-001");
}
