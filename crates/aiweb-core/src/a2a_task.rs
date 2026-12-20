//! A2A task lifecycle fixture (P3-02).
//!
//! # Status: controlled in-process fixture
//!
//! This module is a **controlled in-process fixture** that pins the lifecycle
//! semantics of an A2A-style task (`submitted`, `working`, `input-required`,
//! `completed`, `failed`, `canceled`). It is deliberately **not** an A2A
//! protocol implementation: there is no network, no JSON-RPC, no SSE, no
//! webhook, no persistence, no threads, no clock and no randomness. Passing
//! these tests is **not** browser, compatibility, security, or protocol
//! acceptance evidence; it only asserts the state-machine rules below.
//! It is a **controlled in-process fixture only** and is **not** protocol,
//! browser, sandbox, storage or network acceptance evidence.
//!
//! # State transition table
//!
//! | current       | allowed next                              |
//! |---------------|-------------------------------------------|
//! | `Submitted`   | `Working`, `Canceled`                     |
//! | `Working`     | `InputRequired`, `Completed`, `Failed`, `Canceled` |
//! | `InputRequired` | `Working`, `Canceled`, `Failed`         |
//! | `Completed`   | none (terminal, absorbing)                |
//! | `Failed`      | none (terminal, absorbing)                |
//! | `Canceled`    | none (terminal, absorbing)                |
//!
//! Anything not listed in the table — including a same-state self transition
//! such as `Working -> Working` — fails with [`EngineError::InvalidTransition`]
//! and leaves `state`, `history`, `artifacts` and `failure_reason` untouched.
//!
//! # Check order (fail-closed)
//!
//! 1. [`A2aTask::transition`]: the current state being terminal is checked
//!    first and always rejects (even `Completed -> Completed`). Then the table
//!    is consulted; disallowed transitions return `InvalidTransition`. Only a
//!    successful transition mutates state and appends to `history`.
//! 2. Convenience methods (`start`, `request_input`, `provide_input`,
//!    `complete`, `fail`, `cancel`) validate their argument **first**: a
//!    payload whose `trim()` is empty returns [`EngineError::InvalidPrecondition`]
//!    without touching any field (interior spaces are allowed in prompts,
//!    inputs, artifacts and failure reasons). Only after the argument passes is the state
//!    check delegated to `transition`; an illegal state returns
//!    `InvalidTransition` and records nothing (no artifact, no failure reason,
//!    no history entry).
//! 3. [`TaskBoard`] validates the identifier first (`InvalidPrecondition` for
//!    empty/whitespace ids or unknown ids), then checks duplicates on `submit`
//!    (`Conflict`).
//!
//! # Boundaries / known limitations
//!
//! - `InputRequired` carries no persisted prompt and `provide_input` carries no
//!   persisted input: the strings are validated and then discarded (no storage).
//! - `start` is accepted from both `Submitted` and `InputRequired`; it simply
//!   delegates to `transition(Working)`, so resuming after input uses the same
//!   `Working` state as the initial start.
//! - `cancel` is allowed from any non-terminal state; terminal states reject it.
//! - The board is an in-memory ordered map; there is no durability, isolation,
//!   or concurrency guarantee, and `get_mut` exposes the task for fixture use.

use crate::{EngineError, EngineResult};
use std::collections::BTreeMap;

/// A2A-style task lifecycle state (fixture subset).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum A2aState {
    Submitted,
    Working,
    InputRequired,
    Completed,
    Failed,
    Canceled,
}

impl A2aState {
    /// `Completed`, `Failed` and `Canceled` are terminal and absorbing.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            A2aState::Completed | A2aState::Failed | A2aState::Canceled
        )
    }
}

/// One task in the controlled fixture. Fields are private; all reads go through
/// accessors so the history/state invariant cannot be bypassed accidentally.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct A2aTask {
    task_id: String,
    state: A2aState,
    artifacts: Vec<String>,
    history: Vec<A2aState>,
    failure_reason: Option<String>,
}

/// Task ids must be non-empty and contain no whitespace at all.
fn validate_task_id(task_id: &str) -> EngineResult<()> {
    if task_id.trim().is_empty() || task_id.chars().any(char::is_whitespace) {
        return Err(EngineError::InvalidPrecondition);
    }
    Ok(())
}

/// Prompts, inputs, artifacts and failure reasons only need non-blank content
/// (`trim()` non-empty); interior spaces are allowed.
fn validate_payload(value: &str) -> EngineResult<()> {
    if value.trim().is_empty() {
        return Err(EngineError::InvalidPrecondition);
    }
    Ok(())
}

impl A2aTask {
    /// Creates a task in `Submitted`, with `history == [Submitted]` and no
    /// artifacts. Ids that are empty, whitespace-only, or contain any
    /// whitespace are rejected with `InvalidPrecondition`.
    pub fn new(task_id: &str) -> EngineResult<Self> {
        validate_task_id(task_id)?;
        Ok(Self {
            task_id: task_id.to_string(),
            state: A2aState::Submitted,
            artifacts: Vec::new(),
            history: vec![A2aState::Submitted],
            failure_reason: None,
        })
    }

    pub fn task_id(&self) -> &str {
        &self.task_id
    }

    pub fn state(&self) -> A2aState {
        self.state
    }

    pub fn artifacts(&self) -> &[String] {
        &self.artifacts
    }

    pub fn history(&self) -> &[A2aState] {
        &self.history
    }

    pub fn failure_reason(&self) -> Option<&str> {
        self.failure_reason.as_deref()
    }

    pub fn is_terminal(&self) -> bool {
        self.state.is_terminal()
    }

    /// Applies the fixed transition table, fail-closed. Terminal states absorb
    /// every transition (including to themselves); everything outside the table
    /// returns `InvalidTransition` without mutating the task.
    pub fn transition(&mut self, next: A2aState) -> EngineResult<()> {
        if self.state.is_terminal() {
            return Err(EngineError::InvalidTransition);
        }
        let allowed = matches!(
            (self.state, next),
            (A2aState::Submitted, A2aState::Working | A2aState::Canceled)
                | (
                    A2aState::Working,
                    A2aState::InputRequired
                        | A2aState::Completed
                        | A2aState::Failed
                        | A2aState::Canceled
                )
                | (
                    A2aState::InputRequired,
                    A2aState::Working | A2aState::Canceled | A2aState::Failed
                )
        );
        if !allowed {
            return Err(EngineError::InvalidTransition);
        }
        self.state = next;
        self.history.push(next);
        Ok(())
    }

    /// `Submitted -> Working` or `InputRequired -> Working`. Delegates to
    /// [`A2aTask::transition`] so the table stays the single source of truth.
    pub fn start(&mut self) -> EngineResult<()> {
        self.transition(A2aState::Working)
    }

    /// Requires a non-empty `prompt` (else `InvalidPrecondition`), then
    /// `Working -> InputRequired`. The prompt text is validated but not stored.
    pub fn request_input(&mut self, prompt: &str) -> EngineResult<()> {
        validate_payload(prompt)?;
        self.transition(A2aState::InputRequired)
    }

    /// Requires a non-empty `input` (else `InvalidPrecondition`), then
    /// `InputRequired -> Working` (any other current state, including
    /// `Submitted` and `Working`, returns `InvalidTransition`). The input text
    /// is validated but not stored.
    pub fn provide_input(&mut self, input: &str) -> EngineResult<()> {
        validate_payload(input)?;
        // This check is not redundant with `transition`: the shared table also
        // allows `Submitted -> Working`, which is only reachable through `start`.
        // `provide_input` must therefore require `InputRequired` explicitly.
        if self.state != A2aState::InputRequired {
            return Err(EngineError::InvalidTransition);
        }
        self.transition(A2aState::Working)
    }

    /// Requires a non-empty `artifact` (else `InvalidPrecondition`), then
    /// `Working -> Completed` and appends the artifact. `InputRequired` cannot
    /// complete directly. On any failure nothing is appended.
    pub fn complete(&mut self, artifact: &str) -> EngineResult<()> {
        validate_payload(artifact)?;
        self.transition(A2aState::Completed)?;
        self.artifacts.push(artifact.to_string());
        Ok(())
    }

    /// Requires a non-empty `reason` (else `InvalidPrecondition`), then
    /// `Working | InputRequired -> Failed` and records `failure_reason`. On any
    /// failure the previous reason (if any) is untouched.
    pub fn fail(&mut self, reason: &str) -> EngineResult<()> {
        validate_payload(reason)?;
        self.transition(A2aState::Failed)?;
        self.failure_reason = Some(reason.to_string());
        Ok(())
    }

    /// Non-terminal -> `Canceled`; terminal states reject with
    /// `InvalidTransition`.
    pub fn cancel(&mut self) -> EngineResult<()> {
        self.transition(A2aState::Canceled)
    }
}

/// In-memory task table keyed by task id (ordered, deterministic iteration).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskBoard {
    tasks: BTreeMap<String, A2aTask>,
}

impl TaskBoard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a fresh `Submitted` task. Empty/whitespace ids (or ids containing
    /// whitespace) return `InvalidPrecondition`; a duplicate id returns
    /// `Conflict` and leaves the existing task untouched.
    pub fn submit(&mut self, task_id: &str) -> EngineResult<()> {
        let task = A2aTask::new(task_id)?;
        if self.tasks.contains_key(task_id) {
            return Err(EngineError::Conflict);
        }
        self.tasks.insert(task_id.to_string(), task);
        Ok(())
    }

    pub fn get(&self, task_id: &str) -> Option<&A2aTask> {
        self.tasks.get(task_id)
    }

    pub fn get_mut(&mut self, task_id: &str) -> Option<&mut A2aTask> {
        self.tasks.get_mut(task_id)
    }

    /// Delegates to [`A2aTask::transition`]. Unknown ids fail with
    /// `InvalidPrecondition`.
    pub fn transition(&mut self, task_id: &str, next: A2aState) -> EngineResult<()> {
        let task = self
            .tasks
            .get_mut(task_id)
            .ok_or(EngineError::InvalidPrecondition)?;
        task.transition(next)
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

    const ALL: [A2aState; 6] = [
        A2aState::Submitted,
        A2aState::Working,
        A2aState::InputRequired,
        A2aState::Completed,
        A2aState::Failed,
        A2aState::Canceled,
    ];

    /// Builds a task sitting in `state` through only legal transitions.
    fn task_in(state: A2aState) -> A2aTask {
        let mut t = A2aTask::new("t").unwrap();
        match state {
            A2aState::Submitted => {}
            A2aState::Working => t.start().unwrap(),
            A2aState::InputRequired => {
                t.start().unwrap();
                t.request_input("need").unwrap();
            }
            A2aState::Completed => {
                t.start().unwrap();
                t.complete("art").unwrap();
            }
            A2aState::Failed => {
                t.start().unwrap();
                t.fail("boom").unwrap();
            }
            A2aState::Canceled => t.cancel().unwrap(),
        }
        t
    }

    fn expected_ok(from: A2aState, to: A2aState) -> bool {
        use A2aState::*;
        matches!(
            (from, to),
            (Submitted, Working | Canceled)
                | (Working, InputRequired | Completed | Failed | Canceled)
                | (InputRequired, Working | Canceled | Failed)
        )
    }

    #[test]
    fn transition_matrix_is_exhaustive() {
        for from in ALL {
            for to in ALL {
                let mut t = task_in(from);
                let before_history = t.history().to_vec();
                let before_artifacts = t.artifacts().to_vec();
                let before_reason = t.failure_reason().map(str::to_string);
                let res = t.transition(to);
                if expected_ok(from, to) {
                    assert_eq!(res, Ok(()), "{from:?} -> {to:?}");
                    assert_eq!(t.state(), to);
                    assert_eq!(t.history().len(), before_history.len() + 1);
                    assert_eq!(*t.history().last().unwrap(), to);
                } else {
                    assert_eq!(
                        res,
                        Err(EngineError::InvalidTransition),
                        "{from:?} -> {to:?}"
                    );
                    assert_eq!(t.state(), from);
                    assert_eq!(t.history(), before_history.as_slice());
                }
                assert_eq!(t.artifacts(), before_artifacts.as_slice());
                assert_eq!(t.failure_reason(), before_reason.as_deref());
            }
        }
    }

    #[test]
    fn start_request_provide_and_fail_paths() {
        let mut t = A2aTask::new("task-1").unwrap();
        assert_eq!(t.request_input("p"), Err(EngineError::InvalidTransition));
        assert_eq!(t.provide_input("x"), Err(EngineError::InvalidTransition));
        t.start().unwrap();
        assert_eq!(t.start(), Err(EngineError::InvalidTransition));
        t.request_input("need input").unwrap();
        assert_eq!(
            t.request_input("again"),
            Err(EngineError::InvalidTransition)
        );
        assert_eq!(t.complete("art"), Err(EngineError::InvalidTransition));
        t.provide_input("here").unwrap();
        assert_eq!(
            t.provide_input("again"),
            Err(EngineError::InvalidTransition)
        );
        assert_eq!(t.start(), Err(EngineError::InvalidTransition));
        t.fail("reason").unwrap();
        assert_eq!(t.state(), A2aState::Failed);
        assert_eq!(t.failure_reason(), Some("reason"));
        assert_eq!(
            t.history(),
            &[
                A2aState::Submitted,
                A2aState::Working,
                A2aState::InputRequired,
                A2aState::Working,
                A2aState::Failed
            ]
        );
    }

    #[test]
    fn input_required_can_fail_but_not_complete() {
        let mut t = task_in(A2aState::InputRequired);
        assert_eq!(t.complete("a"), Err(EngineError::InvalidTransition));
        assert!(t.artifacts().is_empty());
        assert_eq!(t.fail("gave up"), Ok(()));
        assert_eq!(t.failure_reason(), Some("gave up"));
    }

    #[test]
    fn empty_payloads_rejected_without_side_effects() {
        let mut t = task_in(A2aState::Working);
        let hist = t.history().to_vec();
        for bad in ["", "   ", "\t", " \n "] {
            assert_eq!(t.complete(bad), Err(EngineError::InvalidPrecondition));
            assert_eq!(t.fail(bad), Err(EngineError::InvalidPrecondition));
            assert_eq!(t.request_input(bad), Err(EngineError::InvalidPrecondition));
            assert_eq!(t.provide_input(bad), Err(EngineError::InvalidPrecondition));
        }
        assert_eq!(t.state(), A2aState::Working);
        assert_eq!(t.history(), hist.as_slice());
        assert!(t.artifacts().is_empty());
        assert_eq!(t.failure_reason(), None);

        // Argument validation wins over the state check (even when terminal).
        let mut done = task_in(A2aState::Completed);
        assert_eq!(done.fail(""), Err(EngineError::InvalidPrecondition));
        assert_eq!(done.cancel(), Err(EngineError::InvalidTransition));
        assert_eq!(done.failure_reason(), None);
    }

    #[test]
    fn failure_reason_is_preserved_and_terminal_is_absorbing() {
        let mut t = task_in(A2aState::Failed);
        assert_eq!(t.failure_reason(), Some("boom"));
        assert!(t.is_terminal());
        assert_eq!(t.fail("other"), Err(EngineError::InvalidTransition));
        assert_eq!(t.failure_reason(), Some("boom"));
        assert_eq!(t.cancel(), Err(EngineError::InvalidTransition));
        assert_eq!(t.start(), Err(EngineError::InvalidTransition));
        assert_eq!(
            t.history(),
            &[A2aState::Submitted, A2aState::Working, A2aState::Failed]
        );
    }

    #[test]
    fn new_rejects_bad_ids_and_board_tracks_membership() {
        for bad in ["", "   ", "a b", "x\ty", "trail "] {
            assert_eq!(A2aTask::new(bad), Err(EngineError::InvalidPrecondition));
            assert_eq!(
                TaskBoard::new().submit(bad),
                Err(EngineError::InvalidPrecondition)
            );
        }
        let mut board = TaskBoard::new();
        assert!(board.is_empty());
        assert_eq!(board.len(), 0);
        assert_eq!(board.get("missing"), None);
        board.submit("b").unwrap();
        board.submit("a").unwrap();
        assert_eq!(board.len(), 2);
        assert!(!board.is_empty());
        assert_eq!(board.get("a").unwrap().state(), A2aState::Submitted);
        assert_eq!(board.get_mut("missing"), None);
        board.get_mut("a").unwrap().start().unwrap();
        board.transition("a", A2aState::Completed).unwrap();
        assert_eq!(board.get("a").unwrap().state(), A2aState::Completed);
        assert_eq!(
            board.transition("zzz", A2aState::Working),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(board.submit("a"), Err(EngineError::Conflict));
        assert_eq!(board.get("a").unwrap().state(), A2aState::Completed);
        assert_eq!(board.len(), 2);
    }
}
