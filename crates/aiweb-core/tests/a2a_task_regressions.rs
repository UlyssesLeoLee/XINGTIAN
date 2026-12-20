//! Integration red tests for P3-02 A2A task lifecycle fixture.
//!
//! Controlled in-process fixture only: no network, no JSON-RPC/SSE/webhook, no
//! persistence, no threads, no clock, no randomness, no filesystem. These tests
//! are NOT browser, compatibility, security, or A2A protocol acceptance
//! evidence; they pin the explicit transition table, terminal absorption, and
//! the argument-before-state check order. They are also NOT sandbox, storage
//! or network acceptance evidence.
use aiweb_core::a2a_task::{A2aState, A2aTask, TaskBoard};
use aiweb_core::EngineError;

fn working(id: &str) -> A2aTask {
    let mut t = A2aTask::new(id).unwrap();
    t.start().unwrap();
    t
}

fn input_required(id: &str) -> A2aTask {
    let mut t = working(id);
    t.request_input("need more data").unwrap();
    t
}

/// Red 1: Completed/Failed/Canceled absorb every transition, including to
/// themselves, and nothing about the task changes.
#[test]
fn red_p3_02_terminal_states_are_absorbing() {
    let terminals = [A2aState::Completed, A2aState::Failed, A2aState::Canceled];
    let all = [
        A2aState::Submitted,
        A2aState::Working,
        A2aState::InputRequired,
        A2aState::Completed,
        A2aState::Failed,
        A2aState::Canceled,
    ];
    for terminal in terminals {
        let base = match terminal {
            A2aState::Completed => {
                let mut t = working("t");
                t.complete("artifact-1").unwrap();
                t
            }
            A2aState::Failed => {
                let mut t = working("t");
                t.fail("boom").unwrap();
                t
            }
            A2aState::Canceled => {
                let mut t = working("t");
                t.cancel().unwrap();
                t
            }
            _ => unreachable!(),
        };
        assert!(base.is_terminal());
        let snapshot = base.clone();
        for next in all {
            let mut t = base.clone();
            assert_eq!(
                t.transition(next),
                Err(EngineError::InvalidTransition),
                "{terminal:?} -> {next:?}"
            );
            assert_eq!(t, snapshot);
        }
        let mut t = base.clone();
        assert_eq!(t.complete("late"), Err(EngineError::InvalidTransition));
        assert_eq!(t.fail("late"), Err(EngineError::InvalidTransition));
        assert_eq!(t.request_input("late"), Err(EngineError::InvalidTransition));
        assert_eq!(t.provide_input("late"), Err(EngineError::InvalidTransition));
        assert_eq!(t.start(), Err(EngineError::InvalidTransition));
        assert_eq!(t.cancel(), Err(EngineError::InvalidTransition));
        assert_eq!(t, snapshot);
    }
}

/// Red 2: Every transition outside the table (including same-state) is rejected
/// with InvalidTransition and leaves state/history untouched.
#[test]
fn red_p3_02_invalid_transitions_rejected() {
    let mut t = A2aTask::new("fresh").unwrap();
    // Submitted may only go to Working or Canceled.
    for bad in [
        A2aState::Submitted,
        A2aState::InputRequired,
        A2aState::Completed,
        A2aState::Failed,
    ] {
        let before = t.history().to_vec();
        assert_eq!(t.transition(bad), Err(EngineError::InvalidTransition));
        assert_eq!(t.state(), A2aState::Submitted);
        assert_eq!(t.history(), before.as_slice());
    }
    t.start().unwrap();
    // Working may not go back to Submitted nor stay Working.
    for bad in [A2aState::Submitted, A2aState::Working] {
        let before = t.history().to_vec();
        assert_eq!(t.transition(bad), Err(EngineError::InvalidTransition));
        assert_eq!(t.state(), A2aState::Working);
        assert_eq!(t.history(), before.as_slice());
    }
    assert_eq!(t.transition(A2aState::InputRequired), Ok(()));
    // InputRequired may not go back to Submitted or complete directly.
    for bad in [
        A2aState::Submitted,
        A2aState::InputRequired,
        A2aState::Completed,
    ] {
        let before = t.history().to_vec();
        assert_eq!(t.transition(bad), Err(EngineError::InvalidTransition));
        assert_eq!(t.state(), A2aState::InputRequired);
        assert_eq!(t.history(), before.as_slice());
    }
    // Submitted -> Completed is also illegal without ever starting.
    let mut fresh = A2aTask::new("fresh-2").unwrap();
    assert_eq!(
        fresh.transition(A2aState::Completed),
        Err(EngineError::InvalidTransition)
    );
    assert_eq!(fresh.history(), &[A2aState::Submitted]);
}

/// Red 3: InputRequired must resume to Working via provide_input before it can
/// complete; direct completion is illegal and leaves artifacts empty.
#[test]
fn red_p3_02_input_required_requires_resume_before_complete() {
    let mut t = input_required("t");
    assert_eq!(t.state(), A2aState::InputRequired);

    assert_eq!(t.complete("premature"), Err(EngineError::InvalidTransition));
    assert!(t.artifacts().is_empty());
    assert_eq!(t.state(), A2aState::InputRequired);

    assert_eq!(t.provide_input("here is the answer"), Ok(()));
    assert_eq!(t.state(), A2aState::Working);
    assert_eq!(t.complete("final-artifact"), Ok(()));
    assert_eq!(t.state(), A2aState::Completed);
    assert_eq!(t.artifacts(), &["final-artifact".to_string()]);
    assert_eq!(
        t.history(),
        &[
            A2aState::Submitted,
            A2aState::Working,
            A2aState::InputRequired,
            A2aState::Working,
            A2aState::Completed
        ]
    );
}

/// Red 4: complete/fail/request_input/provide_input reject empty or
/// whitespace-only payloads with InvalidPrecondition before the state check,
/// leaving state, history, artifacts and failure_reason unchanged.
#[test]
fn red_p3_02_complete_requires_non_empty_artifact() {
    let mut t = working("t");
    let snapshot = t.clone();
    for bad in ["", " ", "   \t  ", "\n", "  \r\n  "] {
        assert_eq!(t.complete(bad), Err(EngineError::InvalidPrecondition));
        assert_eq!(t, snapshot);
    }
    assert!(t.artifacts().is_empty());
    assert_eq!(t.state(), A2aState::Working);

    // A valid artifact succeeds once and only once.
    assert_eq!(t.complete("report.txt"), Ok(()));
    assert_eq!(t.artifacts(), &["report.txt".to_string()]);
    assert_eq!(
        t.complete("second.txt"),
        Err(EngineError::InvalidTransition)
    );
    assert_eq!(t.artifacts(), &["report.txt".to_string()]);

    // Same validation order for fail on an already-failed task: empty reason is
    // InvalidPrecondition (argument first), non-empty reason is InvalidTransition.
    let mut failed = working("t2");
    assert_eq!(failed.fail("   "), Err(EngineError::InvalidPrecondition));
    assert_eq!(failed.failure_reason(), None);
    assert_eq!(failed.state(), A2aState::Working);
    assert_eq!(failed.fail("disk full"), Ok(()));
    assert_eq!(failed.failure_reason(), Some("disk full"));
    assert_eq!(failed.fail(""), Err(EngineError::InvalidPrecondition));
    assert_eq!(failed.fail("again"), Err(EngineError::InvalidTransition));
    assert_eq!(failed.failure_reason(), Some("disk full"));
}

/// Red 5: cancel succeeds from every non-terminal state and is rejected from
/// every terminal state.
#[test]
fn red_p3_02_cancel_allowed_only_non_terminal() {
    for state in [
        A2aState::Submitted,
        A2aState::Working,
        A2aState::InputRequired,
    ] {
        let mut t = match state {
            A2aState::Submitted => A2aTask::new("c").unwrap(),
            A2aState::Working => working("c"),
            A2aState::InputRequired => input_required("c"),
            _ => unreachable!(),
        };
        assert_eq!(t.cancel(), Ok(()));
        assert_eq!(t.state(), A2aState::Canceled);
        assert!(t.is_terminal());
        assert_eq!(t.history().last(), Some(&A2aState::Canceled));
        // Second cancel is rejected and does not append history again.
        let hist_len = t.history().len();
        assert_eq!(t.cancel(), Err(EngineError::InvalidTransition));
        assert_eq!(t.history().len(), hist_len);
    }
    let mut completed = working("c2");
    completed.complete("a").unwrap();
    assert_eq!(completed.cancel(), Err(EngineError::InvalidTransition));
    let mut failed = working("c3");
    failed.fail("r").unwrap();
    assert_eq!(failed.cancel(), Err(EngineError::InvalidTransition));
    assert_eq!(failed.state(), A2aState::Failed);
}

/// Red 6: duplicate ids on the board are Conflict and leave the original task
/// intact; board-level transition on an unknown id is InvalidPrecondition.
#[test]
fn red_p3_02_task_board_duplicate_conflict() {
    let mut board = TaskBoard::new();
    assert!(board.is_empty());
    assert_eq!(board.len(), 0);
    board.submit("task-1").unwrap();
    board.get_mut("task-1").unwrap().start().unwrap();
    let before = board.get("task-1").unwrap().clone();

    assert_eq!(board.submit("task-1"), Err(EngineError::Conflict));
    assert_eq!(board.len(), 1);
    assert_eq!(board.get("task-1").unwrap(), &before);
    assert_eq!(board.get("task-1").unwrap().state(), A2aState::Working);

    // Duplicate of a terminal task is still Conflict, not a reset.
    board.transition("task-1", A2aState::Completed).unwrap();
    assert_eq!(board.submit("task-1"), Err(EngineError::Conflict));
    assert_eq!(board.get("task-1").unwrap().state(), A2aState::Completed);

    assert_eq!(
        board.transition("never-submitted", A2aState::Working),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(board.get("never-submitted"), None);
    assert!(board.get_mut("never-submitted").is_none());
}

/// Red 7: empty/whitespace task ids and artifacts are rejected up front.
#[test]
fn red_p3_02_empty_task_id_or_artifact_rejected() {
    for bad in ["", " ", "\t\n", "has space", " leading"] {
        assert_eq!(A2aTask::new(bad), Err(EngineError::InvalidPrecondition));
        let mut board = TaskBoard::new();
        assert_eq!(board.submit(bad), Err(EngineError::InvalidPrecondition));
        assert!(board.is_empty());
    }
    let t = A2aTask::new(" ok-id ").unwrap_err();
    assert_eq!(t, EngineError::InvalidPrecondition);
    // A clean id works and is preserved verbatim.
    let t = A2aTask::new("task:/a2a/1").unwrap();
    assert_eq!(t.task_id(), "task:/a2a/1");
    assert_eq!(t.state(), A2aState::Submitted);
    assert_eq!(t.history(), &[A2aState::Submitted]);
    assert!(t.artifacts().is_empty());
    assert_eq!(t.failure_reason(), None);
    assert!(!t.is_terminal());

    let mut t = working("t");
    assert_eq!(t.complete(""), Err(EngineError::InvalidPrecondition));
    assert_eq!(t.complete("  \n "), Err(EngineError::InvalidPrecondition));
    assert!(t.artifacts().is_empty());
}

/// Red 8: history only records successful transitions, in order, and failed
/// attempts never leave a trace.
#[test]
fn red_p3_02_history_is_deterministic() {
    fn run(noise: bool) -> Vec<A2aState> {
        let mut t = A2aTask::new("h").unwrap();
        assert_eq!(t.history(), &[A2aState::Submitted]);
        if noise {
            let _ = t.complete("");
            let _ = t.request_input("x");
            let _ = t.complete("a");
        }
        t.start().unwrap();
        if noise {
            let _ = t.start();
            let _ = t.provide_input("x");
            let _ = t.complete("");
        }
        t.request_input("prompt").unwrap();
        if noise {
            let _ = t.request_input("again");
            let _ = t.complete("a");
        }
        t.provide_input("data").unwrap();
        if noise {
            let _ = t.provide_input("again");
        }
        t.complete("artifact").unwrap();
        if noise {
            let _ = t.cancel();
            let _ = t.fail("r");
        }
        t.history().to_vec()
    }
    let clean = run(false);
    let with_noise = run(true);
    assert_eq!(clean, with_noise);
    assert_eq!(
        clean,
        vec![
            A2aState::Submitted,
            A2aState::Working,
            A2aState::InputRequired,
            A2aState::Working,
            A2aState::Completed,
        ]
    );

    // Failure path records Failed exactly once with its reason.
    let mut t = input_required("h2");
    let _ = t.fail("");
    t.fail("timeout").unwrap();
    let _ = t.fail("ignored");
    let _ = t.cancel();
    assert_eq!(
        t.history(),
        &[
            A2aState::Submitted,
            A2aState::Working,
            A2aState::InputRequired,
            A2aState::Failed
        ]
    );
    assert_eq!(t.failure_reason(), Some("timeout"));

    // Cancel path records Canceled exactly once.
    let mut c = A2aTask::new("h3").unwrap();
    c.cancel().unwrap();
    let _ = c.cancel();
    assert_eq!(c.history(), &[A2aState::Submitted, A2aState::Canceled]);
}
