//! Task lifecycle + orthogonal effect state (FR-001/002/005/054/065, DD-031).
//!
//! Controlled-fixture state machine only. It models the transition rules of
//! AIPWE-RD-001 §8.2: lifecycle state and `effects_state` are orthogonal, and a
//! terminal lifecycle state never erases an uncertain external effect. This is
//! NOT a distributed scheduler, an OS process supervisor, or a network client.

use crate::time::MonotonicDeadline;
use crate::{EngineError, EngineResult};

/// Task lifecycle state. Kept distinct from effect state by design (FR-002).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Queued,
    Running,
    Blocked,
    Succeeded,
    Failed,
    Cancelled,
}

impl TaskState {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            TaskState::Succeeded | TaskState::Failed | TaskState::Cancelled
        )
    }
}

/// Orthogonal external-effect state (RD §8.2, FR-054). Independent of lifecycle:
/// a task may be `Failed`/`Cancelled` while its effect remains `Uncertain`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectsState {
    None,
    Confirmed,
    Uncertain,
}

/// Structured task input (FR-001). All fields are value data; no live handles.
#[derive(Clone, Debug)]
pub struct TaskSpec {
    pub task_id: String,
    pub owner_agent: String,
    pub priority: u8,
    pub idempotency_key: String,
    pub deadline: Option<MonotonicDeadline>,
    pub effect_class: EffectClass,
}

/// Whether an action is safe to retry. Drives the no-silent-replay rule (P-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectClass {
    PureRead,
    Idempotent,
    SideEffect,
}

impl EffectClass {
    pub fn retry_safe(self) -> bool {
        matches!(self, EffectClass::PureRead | EffectClass::Idempotent)
    }
}

/// A task in the controlled fixture: identity, lifecycle, effect state, tree links.
#[derive(Clone, Debug)]
pub struct Task {
    pub spec: TaskSpec,
    pub state: TaskState,
    pub effects_state: EffectsState,
    pub parent_id: Option<String>,
    pub child_ids: Vec<String>,
    pub lease_epoch: u64,
}

impl Task {
    pub fn new(spec: TaskSpec) -> EngineResult<Self> {
        if spec.task_id.is_empty() || spec.owner_agent.is_empty() || spec.idempotency_key.is_empty()
        {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Self {
            spec,
            state: TaskState::Queued,
            effects_state: EffectsState::None,
            parent_id: None,
            child_ids: Vec::new(),
            lease_epoch: 1,
        })
    }

    /// Only a queued task may be admitted to running (RD §8.2).
    pub fn admit(&mut self) -> EngineResult<()> {
        self.transition(TaskState::Running, &[TaskState::Queued])
    }

    /// Running -> blocked by dependency/resource/wait.
    pub fn block(&mut self) -> EngineResult<()> {
        self.transition(TaskState::Blocked, &[TaskState::Running])
    }

    pub fn unblock(&mut self) -> EngineResult<()> {
        self.transition(TaskState::Running, &[TaskState::Blocked])
    }

    pub fn succeed(&mut self) -> EngineResult<()> {
        self.transition(
            TaskState::Succeeded,
            &[TaskState::Running, TaskState::Blocked],
        )
    }

    pub fn fail(&mut self) -> EngineResult<()> {
        self.transition(
            TaskState::Failed,
            &[TaskState::Running, TaskState::Blocked, TaskState::Queued],
        )
    }

    /// Cancellation is safe only from non-terminal states. Terminal states are immutable.
    pub fn cancel(&mut self) -> EngineResult<()> {
        self.transition(
            TaskState::Cancelled,
            &[TaskState::Queued, TaskState::Running, TaskState::Blocked],
        )
    }

    fn transition(&mut self, target: TaskState, allowed: &[TaskState]) -> EngineResult<()> {
        if !allowed.contains(&self.state) {
            return Err(EngineError::InvalidTransition);
        }
        self.state = target;
        Ok(())
    }

    /// Recording an effect is orthogonal to lifecycle. Moving to `Confirmed`
    /// requires trusted reconciliation proof, so an uncertain effect can never be
    /// silently upgraded (DD §6.4.1, FR-054).
    pub fn mark_effects(&mut self, state: EffectsState, trusted_proof: bool) -> EngineResult<()> {
        if state == EffectsState::Confirmed && !trusted_proof {
            return Err(EngineError::Unauthorized);
        }
        self.effects_state = state;
        Ok(())
    }

    /// A deadline is comparable only inside the same boot identity (DD ADR-DD-008).
    pub fn deadline_expired(&self, boot_id: &str, tick_ms: u64) -> EngineResult<bool> {
        match &self.spec.deadline {
            Some(d) => d.expired(boot_id, tick_ms),
            None => Ok(false),
        }
    }

    /// Terminal lifecycle state does NOT clear an uncertain effect (FR-054, RED-BD-028).
    pub fn final_status(&self) -> FinalStatus {
        FinalStatus {
            task_id: self.spec.task_id.clone(),
            lifecycle: self.state,
            effects_state: self.effects_state,
            retry_safe: self.spec.effect_class.retry_safe()
                && self.effects_state == EffectsState::None,
        }
    }
}

/// Machine-readable final report for a task (FR-049/NFR-010 shape, fixture subset).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinalStatus {
    pub task_id: String,
    pub lifecycle: TaskState,
    pub effects_state: EffectsState,
    pub retry_safe: bool,
}

/// Ownership tree: cancel from a parent propagates and leaves no orphan (FR-065).
#[derive(Default)]
pub struct TaskTree {
    tasks: std::collections::BTreeMap<String, Task>,
}

impl TaskTree {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, task: Task) -> EngineResult<()> {
        let parent = task.parent_id.clone();
        let id = task.spec.task_id.clone();
        if self.tasks.contains_key(&id) {
            return Err(EngineError::InvalidPrecondition);
        }
        if let Some(p) = &parent {
            let parent_task = self
                .tasks
                .get_mut(p)
                .ok_or(EngineError::InvalidPrecondition)?;
            parent_task.child_ids.push(id.clone());
        }
        self.tasks.insert(id, task);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Task> {
        self.tasks.get(id)
    }

    /// Depth-first cancellation from a node; all descendants reach a terminal state.
    /// Uncertain effects on any node are preserved, never cleared (FR-065/072).
    pub fn cancel_tree(&mut self, root: &str) -> EngineResult<Vec<String>> {
        if !self.tasks.contains_key(root) {
            return Err(EngineError::InvalidPrecondition);
        }
        let mut order = Vec::new();
        self.collect_subtree(root, &mut order);
        for id in &order {
            let t = self.tasks.get_mut(id).expect("collected id exists");
            if !t.state.is_terminal() {
                t.state = TaskState::Cancelled;
            }
        }
        Ok(order)
    }

    fn collect_subtree(&self, id: &str, out: &mut Vec<String>) {
        if let Some(t) = self.tasks.get(id) {
            out.push(id.to_string());
            for c in t.child_ids.clone() {
                self.collect_subtree(&c, out);
            }
        }
    }

    /// No running/blocked/queued node whose parent is terminal (FR-065 acceptance).
    pub fn has_orphans(&self) -> bool {
        self.tasks.values().any(|t| {
            t.parent_id
                .as_ref()
                .and_then(|p| self.tasks.get(p))
                .map(|parent| parent.state.is_terminal() && !t.state.is_terminal())
                .unwrap_or(false)
        })
    }

    pub fn len(&self) -> usize {
        self.tasks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(id: &str) -> TaskSpec {
        TaskSpec {
            task_id: id.into(),
            owner_agent: "agent-A".into(),
            priority: 5,
            idempotency_key: format!("key-{id}"),
            deadline: None,
            effect_class: EffectClass::SideEffect,
        }
    }

    #[test]
    fn illegal_transition_rejected() {
        let mut t = Task::new(spec("t1")).unwrap();
        assert_eq!(t.block(), Err(EngineError::InvalidTransition));
        t.admit().unwrap();
        t.succeed().unwrap();
        assert_eq!(t.cancel(), Err(EngineError::InvalidTransition));
    }

    #[test]
    fn cancel_keeps_uncertain_effect() {
        let mut t = Task::new(spec("t2")).unwrap();
        t.admit().unwrap();
        t.mark_effects(EffectsState::Uncertain, false).unwrap();
        t.cancel().unwrap();
        let f = t.final_status();
        assert_eq!(f.lifecycle, TaskState::Cancelled);
        assert_eq!(f.effects_state, EffectsState::Uncertain);
        assert!(!f.retry_safe);
    }

    #[test]
    fn confirm_requires_trusted_proof() {
        let mut t = Task::new(spec("t3")).unwrap();
        assert_eq!(
            t.mark_effects(EffectsState::Confirmed, false),
            Err(EngineError::Unauthorized)
        );
        t.mark_effects(EffectsState::Confirmed, true).unwrap();
        assert_eq!(t.effects_state, EffectsState::Confirmed);
    }

    #[test]
    fn cancel_tree_leaves_no_orphan() {
        let mut tree = TaskTree::new();
        let mut root = Task::new(spec("root")).unwrap();
        root.admit().unwrap();
        tree.add(root).unwrap();
        let mut child = Task::new(spec("child")).unwrap();
        child.parent_id = Some("root".into());
        child.admit().unwrap();
        tree.add(child).unwrap();
        let cancelled = tree.cancel_tree("root").unwrap();
        assert_eq!(cancelled.len(), 2);
        assert_eq!(tree.get("child").unwrap().state, TaskState::Cancelled);
        assert!(!tree.has_orphans());
    }

    #[test]
    fn parent_cannot_be_attached_to_unknown_or_self() {
        let mut tree = TaskTree::new();
        let mut t = Task::new(spec("x")).unwrap();
        t.parent_id = Some("missing".into());
        assert_eq!(tree.add(t), Err(EngineError::InvalidPrecondition));
    }

    #[test]
    fn deadline_boot_mismatch_is_explicit() {
        let mut s = spec("d1");
        s.deadline = Some(MonotonicDeadline {
            boot_id: "boot-1".into(),
            tick_ms: 100,
        });
        let t = Task::new(s).unwrap();
        assert_eq!(t.deadline_expired("boot-2", 200), Err(EngineError::Expired));
        assert_eq!(t.deadline_expired("boot-1", 100), Ok(true));
    }
}
