//! Red regressions for WP P3-03: deterministic in-process human/agent handoff fixture.
//! Controlled in-process fixture only: NOT real browser control authority, UI suspension,
//! input injection or a security boundary, and NOT a compatibility or security acceptance
//! result. No real clocks, threads, randomness, network or filesystem are used.
use aiweb_core::handoff::{ControlOwner, HandoffSession};
use aiweb_core::EngineError;

fn session(task_id: &str) -> HandoffSession {
    HandoffSession::new(task_id).expect("valid task id")
}

#[test]
fn red_p3_03_handoff_suspends_agent_with_stale_epoch() {
    let mut s = session("task-1");
    assert_eq!(s.epoch(), 1);
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.agent_step(1, "click"), Ok(()));

    let new_epoch = s.handoff_to_user(1, "user pressed stop").unwrap();
    assert_eq!(new_epoch, 2);
    assert_eq!(s.owner(), ControlOwner::User);
    assert_eq!(s.epoch(), 2);
    assert_eq!(s.handoff_reason(), Some("user pressed stop"));
    assert!(!s.is_finished());

    // The agent's old epoch is fenced, even for a valid action.
    let handed_off = s.clone();
    assert_eq!(s.agent_step(1, "click"), Err(EngineError::StaleLease));
    assert_eq!(s.handoff_to_user(1, "retry"), Err(EngineError::StaleLease));
    // The new epoch is useless to the agent while the user owns the session.
    assert_eq!(s.agent_step(2, "click"), Err(EngineError::Unauthorized));
    assert_eq!(
        s.handoff_to_user(2, "retry"),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(s, handed_off);
}

#[test]
fn red_p3_03_user_takeover_preempts_agent() {
    let mut s = session("task-2");
    assert_eq!(s.agent_step(1, "type"), Ok(()));

    // The user can take over at any time without presenting an epoch.
    assert_eq!(s.user_takeover().unwrap(), 2);
    assert_eq!(s.owner(), ControlOwner::User);
    assert_eq!(s.epoch(), 2);
    assert_eq!(s.handoff_reason(), Some("user_takeover"));
    assert_eq!(s.user_takeovers(), 1);

    // The agent loses control immediately: its epoch is stale and its calls fail.
    let taken = s.clone();
    assert_eq!(s.agent_step(1, "type"), Err(EngineError::StaleLease));
    assert_eq!(
        s.handoff_to_user(1, "hand back"),
        Err(EngineError::StaleLease)
    );
    assert_eq!(s.agent_step(2, "type"), Err(EngineError::Unauthorized));
    assert_eq!(
        s.handoff_to_user(2, "hand back"),
        Err(EngineError::Unauthorized)
    );
    // A second takeover while user-owned is rejected as Conflict, not silently accepted.
    assert_eq!(s.user_takeover(), Err(EngineError::Conflict));
    assert_eq!(s, taken);

    // Only the user can hand control back; the returned epoch is fresh.
    assert_eq!(s.user_release().unwrap(), 3);
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.handoff_reason(), None);
    assert_eq!(s.epoch(), 3);
    assert_eq!(s.user_takeovers(), 1);

    // Pre-takeover epochs (1 and 2) stay fenced after release; only epoch 3 works.
    assert_eq!(s.agent_step(1, "type"), Err(EngineError::StaleLease));
    assert_eq!(s.agent_step(2, "type"), Err(EngineError::StaleLease));
    assert_eq!(
        s.handoff_to_user(2, "hand back"),
        Err(EngineError::StaleLease)
    );
    assert_eq!(s.agent_step(3, "type"), Ok(()));
    assert_eq!(s.handoff_to_user(3, "hand back").unwrap(), 4);
    assert_eq!(s.owner(), ControlOwner::User);
}

#[test]
fn red_p3_03_agent_cannot_self_reclaim_or_release() {
    let mut s = session("task-3");
    assert_eq!(s.handoff_to_user(1, "user owns this now").unwrap(), 2);
    let user_owned = s.clone();

    // Every epoch-holding API the agent can call fails and leaves the user in control.
    for epoch in [0u64, 1, 2, 3, u64::MAX] {
        if epoch == 2 {
            assert_eq!(s.agent_step(epoch, "click"), Err(EngineError::Unauthorized));
            assert_eq!(
                s.handoff_to_user(epoch, "reclaim"),
                Err(EngineError::Unauthorized)
            );
            assert_eq!(s.agent_step(epoch, ""), Err(EngineError::Unauthorized));
            assert_eq!(s.handoff_to_user(epoch, ""), Err(EngineError::Unauthorized));
        } else {
            assert_eq!(s.agent_step(epoch, "click"), Err(EngineError::StaleLease));
            assert_eq!(
                s.handoff_to_user(epoch, "reclaim"),
                Err(EngineError::StaleLease)
            );
            assert_eq!(s.agent_step(epoch, ""), Err(EngineError::StaleLease));
            assert_eq!(s.handoff_to_user(epoch, ""), Err(EngineError::StaleLease));
        }
    }
    assert_eq!(s, user_owned);
    assert_eq!(s.owner(), ControlOwner::User);
    assert_eq!(s.epoch(), 2);

    // The module exposes no agent-side reclaim/release: the only path back to Agent is
    // `user_release`, which models the human's own action and mints a new epoch.
    assert_eq!(s.user_release().unwrap(), 3);
    assert_eq!(s.owner(), ControlOwner::Agent);
    // Agent cannot self-release once it holds control: it used to hold the epoch, but
    // after user_release the session is already agent-owned and there is nothing to release.
    assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
    assert_eq!(s.epoch(), 3);
}

#[test]
fn red_p3_03_old_epoch_never_valid_after_release() {
    let mut s = session("task-4");
    let e1 = s.epoch();
    assert_eq!(e1, 1);

    let e2 = s.handoff_to_user(e1, "review").unwrap();
    assert_eq!((e1, e2), (1, 2));
    let e3 = s.user_release().unwrap();
    assert_eq!(e3, 3);
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.epoch(), 3);

    // Old epochs 1 and 2 are rejected with StaleLease even though the agent owns it again;
    // non-current epochs never yield Unauthorized/InvalidPrecondition here.
    for old in [0u64, 1, 2, 4, u64::MAX] {
        assert_eq!(s.agent_step(old, "click"), Err(EngineError::StaleLease));
        assert_eq!(s.agent_step(old, ""), Err(EngineError::StaleLease));
        assert_eq!(
            s.handoff_to_user(old, "again"),
            Err(EngineError::StaleLease)
        );
        assert_eq!(s.handoff_to_user(old, ""), Err(EngineError::StaleLease));
    }
    // Only the epoch returned by user_release is accepted.
    assert_eq!(s.agent_step(3, "click"), Ok(()));
    let e4 = s.handoff_to_user(3, "second review").unwrap();
    assert_eq!(e4, 4);

    let e5 = s.user_release().unwrap();
    assert_eq!(e5, 5);
    for old in 1..5u64 {
        assert_eq!(s.agent_step(old, "click"), Err(EngineError::StaleLease));
        assert_eq!(
            s.handoff_to_user(old, "again"),
            Err(EngineError::StaleLease)
        );
    }
    assert_eq!(s.agent_step(5, "click"), Ok(()));

    // Epochs are never reused across further cycles either.
    let e6 = s.user_takeover().unwrap();
    assert_eq!(e6, 6);
    let e7 = s.user_release().unwrap();
    assert_eq!(e7, 7);
    for old in 1..7u64 {
        assert_eq!(s.agent_step(old, "click"), Err(EngineError::StaleLease));
        assert_eq!(
            s.handoff_to_user(old, "again"),
            Err(EngineError::StaleLease)
        );
    }
    assert_eq!(s.agent_step(7, "click"), Ok(()));
}

#[test]
fn red_p3_03_handoff_requires_reason_and_changes_state_atomically() {
    let mut s = session("task-5");
    let fresh = s.clone();

    // Blank reasons are rejected and leave owner, epoch, reason and finished untouched.
    for blank in ["", " ", "\t", "\n  \t "] {
        assert_eq!(
            s.handoff_to_user(1, blank),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(s, fresh);
    }
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.epoch(), 1);
    assert_eq!(s.handoff_reason(), None);
    assert!(!s.is_finished());

    // A valid handoff succeeds and records the reason verbatim.
    assert_eq!(s.handoff_to_user(1, "needs human review").unwrap(), 2);
    assert_eq!(s.owner(), ControlOwner::User);
    assert_eq!(s.epoch(), 2);
    assert_eq!(s.handoff_reason(), Some("needs human review"));

    // While user-owned, a blank reason with the current epoch is Unauthorized (check order).
    let user_owned = s.clone();
    assert_eq!(s.handoff_to_user(2, "   "), Err(EngineError::Unauthorized));
    assert_eq!(s, user_owned);

    // After release, blank reasons fail atomically just the same: no epoch bump, no owner move.
    assert_eq!(s.user_release().unwrap(), 3);
    let agent_owned = s.clone();
    assert_eq!(
        s.handoff_to_user(3, "  "),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        s.handoff_to_user(3, ""),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(s, agent_owned);
    assert_eq!(s.epoch(), 3);
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.handoff_reason(), None);
}

#[test]
fn red_p3_03_user_release_requires_user_ownership() {
    // Fresh agent-owned session cannot be "released" by the user.
    let mut s = session("task-6");
    let fresh = s.clone();
    assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
    assert_eq!(s, fresh);
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.epoch(), 1);

    // After a user-owned handoff, release works exactly once.
    assert_eq!(s.handoff_to_user(1, "take over").unwrap(), 2);
    assert_eq!(s.owner(), ControlOwner::User);
    assert_eq!(s.user_release().unwrap(), 3);
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.handoff_reason(), None);

    // Releasing again with agent ownership is InvalidTransition and leaves epoch at 3.
    let released = s.clone();
    assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
    assert_eq!(s, released);
    assert_eq!(s.epoch(), 3);

    // Same rule after a takeover-based user ownership.
    assert_eq!(s.user_takeover().unwrap(), 4);
    assert_eq!(s.owner(), ControlOwner::User);
    assert_eq!(s.user_release().unwrap(), 5);
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
    assert_eq!(s.epoch(), 5);
}

#[test]
fn red_p3_03_finished_session_rejects_all_actions() {
    let scenarios: [(&str, HandoffSession); 4] = [
        ("task-fresh", session("task-fresh")),
        ("task-handed", {
            let mut x = session("task-handed");
            x.handoff_to_user(1, "review").unwrap();
            x
        }),
        ("task-agent", {
            let mut x = session("task-agent");
            x.user_takeover().unwrap();
            x.user_release().unwrap();
            x
        }),
        ("task-rehanded", {
            let mut x = session("task-rehanded");
            x.handoff_to_user(1, "first").unwrap();
            x.user_release().unwrap();
            x.handoff_to_user(3, "second").unwrap();
            x
        }),
    ];

    for (_, mut s) in scenarios {
        assert!(!s.is_finished());
        s.finish().unwrap();
        assert!(s.is_finished());
        let done = s.clone();
        let epoch = s.epoch();

        // Every method, including finish again and user actions, is InvalidTransition.
        assert_eq!(s.finish(), Err(EngineError::InvalidTransition));
        assert_eq!(s.user_takeover(), Err(EngineError::InvalidTransition));
        assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
        for arg_epoch in [0u64, 1, epoch, epoch.wrapping_add(1), u64::MAX] {
            assert_eq!(
                s.agent_step(arg_epoch, "click"),
                Err(EngineError::InvalidTransition)
            );
            assert_eq!(
                s.agent_step(arg_epoch, ""),
                Err(EngineError::InvalidTransition)
            );
            assert_eq!(
                s.handoff_to_user(arg_epoch, "reason"),
                Err(EngineError::InvalidTransition)
            );
            assert_eq!(
                s.handoff_to_user(arg_epoch, ""),
                Err(EngineError::InvalidTransition)
            );
        }
        assert_eq!(s, done);
        assert_eq!(s.epoch(), epoch);
    }
}

#[test]
fn red_p3_03_invalid_inputs_rejected() {
    // Blank task ids are rejected at construction.
    for blank in ["", " ", "   ", "\t\n"] {
        assert_eq!(
            HandoffSession::new(blank),
            Err(EngineError::InvalidPrecondition)
        );
    }

    let mut s = session("task-8");
    let fresh = s.clone();

    // Blank actions are InvalidPrecondition for the agent at the current epoch and change
    // nothing (no epoch bump, no ownership change).
    for blank in ["", " ", "\t\n  "] {
        assert_eq!(
            s.agent_step(1, blank),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(s, fresh);
    }
    assert_eq!(s.epoch(), 1);
    assert_eq!(s.agent_step(1, "click"), Ok(()));
    assert_eq!(s, fresh);

    // Wrong epochs without a blank action are still StaleLease, never InvalidPrecondition.
    assert_eq!(s.agent_step(2, ""), Err(EngineError::StaleLease));
    assert_eq!(s.agent_step(2, "click"), Err(EngineError::StaleLease));
    assert_eq!(s.handoff_to_user(2, ""), Err(EngineError::StaleLease));

    // Blank reasons are InvalidPrecondition and the session remains usable afterwards.
    assert_eq!(
        s.handoff_to_user(1, ""),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(s, fresh);
    assert_eq!(s.handoff_to_user(1, "ok").unwrap(), 2);
}

#[test]
fn red_p3_03_epochs_strictly_monotonic_across_handoff_cycles() {
    let mut s = session("task-cycles");
    let mut epochs = vec![s.epoch()];
    assert_eq!(epochs[0], 1);

    for cycle in 0..24u64 {
        let current = s.epoch();
        assert_eq!(s.owner(), ControlOwner::Agent);
        assert_eq!(s.agent_step(current, "click"), Ok(()));

        let user_epoch = if cycle % 2 == 0 {
            s.handoff_to_user(current, "human review").unwrap()
        } else {
            s.user_takeover().unwrap()
        };
        assert_eq!(user_epoch, current + 1);
        assert_eq!(s.owner(), ControlOwner::User);
        assert_eq!(s.epoch(), user_epoch);
        epochs.push(user_epoch);

        let released = s.user_release().unwrap();
        assert_eq!(released, user_epoch + 1);
        assert_eq!(s.owner(), ControlOwner::Agent);
        assert_eq!(s.epoch(), released);
        epochs.push(released);

        // Every earlier epoch is stale; only the newest is accepted.
        for &old in &epochs[..epochs.len() - 1] {
            assert_eq!(s.agent_step(old, "click"), Err(EngineError::StaleLease));
            assert_eq!(
                s.handoff_to_user(old, "retry"),
                Err(EngineError::StaleLease)
            );
        }
    }

    assert_eq!(epochs.len(), 49);
    for pair in epochs.windows(2) {
        assert_eq!(pair[1], pair[0] + 1);
    }
    assert_eq!(s.epoch(), 49);
    assert_eq!(s.user_takeovers(), 12);
    assert_eq!(s.handoff_reason(), None);
    assert!(!s.is_finished());
}

#[test]
fn red_p3_03_handoff_reason_lifecycle_and_accessors() {
    let mut s = session("  task accessor  ");
    assert_eq!(s.task_id(), "  task accessor  ");
    assert_eq!(s.owner(), ControlOwner::Agent);
    assert_eq!(s.epoch(), 1);
    assert_eq!(s.handoff_reason(), None);
    assert_eq!(s.user_takeovers(), 0);
    assert!(!s.is_finished());

    // The handoff reason is kept verbatim and persists while the user owns the session.
    assert_eq!(s.handoff_to_user(1, "  captured screenshot  ").unwrap(), 2);
    assert_eq!(s.handoff_reason(), Some("  captured screenshot  "));
    assert_eq!(s.agent_step(2, "click"), Err(EngineError::Unauthorized));
    assert_eq!(s.handoff_reason(), Some("  captured screenshot  "));

    // user_release is the only call that clears the reason back to None.
    assert_eq!(s.user_release().unwrap(), 3);
    assert_eq!(s.handoff_reason(), None);

    // user_takeover records the documented synthetic reason and counts the takeover.
    assert_eq!(s.user_takeover().unwrap(), 4);
    assert_eq!(s.handoff_reason(), Some("user_takeover"));
    assert_eq!(s.user_takeovers(), 1);

    // A handoff after release records the new caller-supplied reason instead.
    assert_eq!(s.user_release().unwrap(), 5);
    assert_eq!(s.handoff_to_user(5, "verification needed").unwrap(), 6);
    assert_eq!(s.handoff_reason(), Some("verification needed"));
    assert_eq!(s.user_takeovers(), 1);
    assert_eq!(s.task_id(), "  task accessor  ");
}
