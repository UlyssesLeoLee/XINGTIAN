//! Controlled in-process human/agent handoff and control-ownership fixture (P3-03).
//!
//! This module is a **controlled in-process fixture only**. It is NOT real browser control
//! authority, NOT UI suspension or pausing, NOT input injection, and NOT a security boundary.
//! It performs no I/O, spawns no threads, reads no clock, uses no randomness, touches no
//! network and touches no filesystem. Passing these tests is an internal semantic-model check
//! and is **not** a compatibility, safety or security acceptance result.
//!
//! # Semantic model
//!
//! The fixture expresses one narrow semantic model: **the human user has priority over the
//! scripted agent, the agent must never reclaim control on its own initiative, and an old
//! fencing epoch is never valid again.**
//!
//! * A [`HandoffSession`] is created bound to a non-blank `task_id`. It starts owned by
//!   [`ControlOwner::Agent`] with `epoch == 1`, no handoff reason and `finished == false`.
//! * [`ControlOwner`] is either `Agent` (the script may drive the task) or `User` (the human
//!   has taken over; the script is suspended, not paused by any real UI).
//! * Every ownership change (handoff to the user, user takeover, user release) bumps `epoch`
//!   by exactly 1 using `checked_add`. `epoch` is strictly monotonic and is **never reused**:
//!   once bumped, every earlier epoch is permanently fenced. A failed call never bumps it.
//! * The `epoch` argument of [`HandoffSession::agent_step`] and
//!   [`HandoffSession::handoff_to_user`] is the fencing token the agent believes it holds.
//!   After any handoff or takeover, the agent's old epoch is rejected with
//!   [`EngineError::StaleLease`] — even after [`HandoffSession::user_release`] has returned
//!   ownership to the agent, because `user_release` returns a fresh epoch. Only that fresh
//!   epoch is usable.
//! * The agent has **no API that can reclaim control**: there is no `agent_reclaim` and no
//!   agent-side release. [`HandoffSession::user_takeover`] and [`HandoffSession::user_release`]
//!   model user actions only and take no epoch; the fixture has no actor parameter, so this
//!   is a naming/semantic contract, not an enforced authentication boundary.
//! * A handoff carries a mandatory, non-blank human-readable reason. Blank reasons are
//!   rejected without changing any state.
//! * [`HandoffSession::finish`] is terminal: once `finished` is true every method, including
//!   `finish` itself, returns [`EngineError::InvalidTransition`] without changing state.
//!
//! # Fixed check order (fail-closed)
//!
//! [`HandoffSession::agent_step`]:
//!
//! 1. `finished` → [`EngineError::InvalidTransition`]
//! 2. `epoch != self.epoch` → [`EngineError::StaleLease`]
//! 3. `owner != Agent` → [`EngineError::Unauthorized`]
//! 4. blank `action` → [`EngineError::InvalidPrecondition`]
//!
//! Success returns `Ok(())` and changes neither ownership nor epoch. Because `finished` is
//! checked first, a finished session reports `InvalidTransition` even for a stale epoch or a
//! non-agent owner. Because the epoch check precedes the owner check, a stale epoch from the
//! agent is `StaleLease` even while the user owns the session; a current epoch while the user
//! owns it is `Unauthorized` (even if `action` is blank).
//!
//! [`HandoffSession::handoff_to_user`]:
//!
//! 1. `finished` → [`EngineError::InvalidTransition`]
//! 2. `epoch != self.epoch` → [`EngineError::StaleLease`]
//! 3. `owner != Agent` → [`EngineError::Unauthorized`] (already handed off / user-owned)
//! 4. blank `reason` → [`EngineError::InvalidPrecondition`]
//! 5. epoch overflow (`checked_add(1)`) → [`EngineError::ResourceExhausted`]
//!
//! On success: `owner = User`, `handoff_reason = Some(reason)`, `epoch += 1`, returns the new
//! epoch. Every failure leaves `owner`, `epoch`, `handoff_reason`, `finished` and
//! `handoff_reasons` untouched.
//!
//! [`HandoffSession::user_takeover`] (user action; needs no epoch):
//!
//! 1. `finished` → [`EngineError::InvalidTransition`]
//! 2. `owner == User` → [`EngineError::Conflict`]
//! 3. epoch / counter overflow → [`EngineError::ResourceExhausted`]
//!
//! On success: `owner = User`, `handoff_reason = Some("user_takeover")`, `epoch += 1`,
//! `user_takeovers += 1`, returns the new epoch. An agent that already holds control (epoch
//! minted by initial state, a handoff, or a release) loses it immediately, and its epoch is
//! fenced.
//!
//! [`HandoffSession::user_release`] (user action; hands control back to the agent):
//!
//! 1. `finished` → [`EngineError::InvalidTransition`]
//! 2. `owner != User` → [`EngineError::InvalidTransition`] (nothing to release)
//! 3. epoch overflow → [`EngineError::ResourceExhausted`]
//!
//! On success: `owner = Agent`, `handoff_reason = None`, `epoch += 1`, returns the new epoch,
//! which is the only epoch the agent may now use.
//!
//! [`HandoffSession::finish`]:
//!
//! 1. already `finished` → [`EngineError::InvalidTransition`]
//!
//! Otherwise sets `finished = true` and returns `Ok(())`. `finish` does not change `owner` or
//! `epoch`. After it, every method returns `InvalidTransition`.
//!
//! # Semantics and boundaries
//!
//! * Strings are compared by exact byte equality after the blank check; inputs are not
//!   trimmed before being stored. `task_id` and `handoff_reason` keep the exact text supplied
//!   by the caller (the initial handoff reason is preserved verbatim while the user owns the
//!   session, and `user_release` is the only call that clears it back to `None`).
//! * `user_takeover` overwrites the reason with the literal `"user_takeover"` because it is
//!   initiated by the human rather than by an agent handoff.
//! * A takeover while already user-owned is `Conflict`, not `InvalidTransition`: the session
//!   is live and the call is a duplicate ownership state transition.
//! * A release while agent-owned is `InvalidTransition`: there is no user ownership to give
//!   back.
//! * `user_takeovers` counts successful takeovers only (not handoffs); it is available for
//!   deterministic audit assertions.
//! * `epoch` and `user_takeovers` overflow is reported as `ResourceExhausted` with no state
//!   change. Overflow is only reachable by constructing a session near `u64::MAX` inside the
//!   crate's own tests (fields are private).
//! * This fixture does not model concurrency, timing, partial handoffs, cancellation of
//!   in-flight effects or any real input pipeline.

use crate::{EngineError, EngineResult};

/// Which party currently owns control of a [`HandoffSession`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlOwner {
    /// The scripted agent may issue steps with the current epoch.
    Agent,
    /// The human user owns the session; agent calls are suspended.
    User,
}

/// Deterministic in-process handoff session. See the module docs for the model and the fixed
/// check order of every method.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffSession {
    task_id: String,
    owner: ControlOwner,
    epoch: u64,
    handoff_reason: Option<String>,
    finished: bool,
    user_takeovers: u64,
}

impl HandoffSession {
    /// Creates a session for `task_id`, owned by the agent at epoch 1, not finished.
    ///
    /// Blank (empty or whitespace-only) `task_id` is
    /// [`EngineError::InvalidPrecondition`]. Non-blank ids are stored verbatim.
    pub fn new(task_id: &str) -> EngineResult<Self> {
        if task_id.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Self {
            task_id: task_id.to_string(),
            owner: ControlOwner::Agent,
            epoch: 1,
            handoff_reason: None,
            finished: false,
            user_takeovers: 0,
        })
    }

    /// Task identifier this session is bound to (exact text given to [`Self::new`]).
    pub fn task_id(&self) -> &str {
        &self.task_id
    }

    /// Current owner of the session.
    pub fn owner(&self) -> ControlOwner {
        self.owner
    }

    /// Current fencing epoch. Starts at 1 and only increases, by 1 per ownership change.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Reason recorded by the last handoff or user takeover; `None` while freshly created or
    /// after [`Self::user_release`].
    pub fn handoff_reason(&self) -> Option<&str> {
        self.handoff_reason.as_deref()
    }

    /// Whether [`Self::finish`] has been called.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Number of successful [`Self::user_takeover`] calls.
    pub fn user_takeovers(&self) -> u64 {
        self.user_takeovers
    }

    /// Performs one agent step under fencing token `epoch`.
    ///
    /// Check order: `finished` → `InvalidTransition`; `epoch != self.epoch` → `StaleLease`;
    /// `owner != Agent` → `Unauthorized`; blank `action` → `InvalidPrecondition`. On success
    /// returns `Ok(())` without changing state or epoch.
    pub fn agent_step(&mut self, epoch: u64, action: &str) -> EngineResult<()> {
        if self.finished {
            return Err(EngineError::InvalidTransition);
        }
        if epoch != self.epoch {
            return Err(EngineError::StaleLease);
        }
        if self.owner != ControlOwner::Agent {
            return Err(EngineError::Unauthorized);
        }
        if action.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(())
    }

    /// Hands control from the agent to the user under fencing token `epoch`.
    ///
    /// Check order: `finished` → `InvalidTransition`; `epoch != self.epoch` → `StaleLease`;
    /// `owner != Agent` → `Unauthorized`; blank `reason` → `InvalidPrecondition`; epoch
    /// overflow → `ResourceExhausted`. On success sets `owner = User`,
    /// `handoff_reason = Some(reason)`, bumps `epoch` by 1 and returns the new epoch.
    pub fn handoff_to_user(&mut self, epoch: u64, reason: &str) -> EngineResult<u64> {
        if self.finished {
            return Err(EngineError::InvalidTransition);
        }
        if epoch != self.epoch {
            return Err(EngineError::StaleLease);
        }
        if self.owner != ControlOwner::Agent {
            return Err(EngineError::Unauthorized);
        }
        if reason.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let next_epoch = self
            .epoch
            .checked_add(1)
            .ok_or(EngineError::ResourceExhausted)?;
        self.owner = ControlOwner::User;
        self.handoff_reason = Some(reason.to_string());
        self.epoch = next_epoch;
        Ok(next_epoch)
    }

    /// User-initiated takeover from the agent; takes no epoch.
    ///
    /// Check order: `finished` → `InvalidTransition`; `owner == User` → `Conflict`; overflow
    /// → `ResourceExhausted`. On success sets `owner = User`,
    /// `handoff_reason = Some("user_takeover")`, bumps `epoch` by 1, increments
    /// `user_takeovers` by 1 and returns the new epoch.
    pub fn user_takeover(&mut self) -> EngineResult<u64> {
        if self.finished {
            return Err(EngineError::InvalidTransition);
        }
        if self.owner == ControlOwner::User {
            return Err(EngineError::Conflict);
        }
        let next_epoch = self
            .epoch
            .checked_add(1)
            .ok_or(EngineError::ResourceExhausted)?;
        let next_takeovers = self
            .user_takeovers
            .checked_add(1)
            .ok_or(EngineError::ResourceExhausted)?;
        self.owner = ControlOwner::User;
        self.handoff_reason = Some("user_takeover".to_string());
        self.epoch = next_epoch;
        self.user_takeovers = next_takeovers;
        Ok(next_epoch)
    }

    /// User-initiated release of control back to the agent; takes no epoch.
    ///
    /// Check order: `finished` → `InvalidTransition`; `owner != User` → `InvalidTransition`;
    /// overflow → `ResourceExhausted`. On success sets `owner = Agent`,
    /// `handoff_reason = None`, bumps `epoch` by 1 and returns the new epoch, which is the
    /// only epoch the agent may use afterwards.
    pub fn user_release(&mut self) -> EngineResult<u64> {
        if self.finished {
            return Err(EngineError::InvalidTransition);
        }
        if self.owner != ControlOwner::User {
            return Err(EngineError::InvalidTransition);
        }
        let next_epoch = self
            .epoch
            .checked_add(1)
            .ok_or(EngineError::ResourceExhausted)?;
        self.owner = ControlOwner::Agent;
        self.handoff_reason = None;
        self.epoch = next_epoch;
        Ok(next_epoch)
    }

    /// Marks the session finished. Repeating it is `InvalidTransition`.
    ///
    /// After success every method on this session returns `InvalidTransition` and changes
    /// nothing.
    pub fn finish(&mut self) -> EngineResult<()> {
        if self.finished {
            return Err(EngineError::InvalidTransition);
        }
        self.finished = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{ControlOwner, HandoffSession};
    use crate::EngineError;

    fn mk(task_id: &str) -> HandoffSession {
        HandoffSession::new(task_id).expect("valid task id")
    }

    fn at_epoch(owner: ControlOwner, epoch: u64, takeovers: u64) -> HandoffSession {
        HandoffSession {
            task_id: "task-max".to_string(),
            owner,
            epoch,
            handoff_reason: None,
            finished: false,
            user_takeovers: takeovers,
        }
    }

    #[test]
    fn new_rejects_blank_task_id_and_starts_at_epoch_one_for_agent() {
        for blank in ["", " ", "\t\n", "   \t  "] {
            assert_eq!(
                HandoffSession::new(blank),
                Err(EngineError::InvalidPrecondition)
            );
        }

        let s = mk("task-1");
        assert_eq!(s.task_id(), "task-1");
        assert_eq!(s.owner(), ControlOwner::Agent);
        assert_eq!(s.epoch(), 1);
        assert_eq!(s.handoff_reason(), None);
        assert!(!s.is_finished());
        assert_eq!(s.user_takeovers(), 0);

        // Non-blank ids with surrounding whitespace are accepted and stored verbatim.
        let padded = mk("  task-9  ");
        assert_eq!(padded.task_id(), "  task-9  ");
        assert_eq!(padded.epoch(), 1);
    }

    #[test]
    fn agent_step_check_order_is_finished_then_epoch_then_owner_then_action() {
        // finished dominates a stale epoch, user ownership and a blank action.
        let mut finished = mk("task-1");
        finished.handoff_to_user(1, "pause").unwrap();
        finished.finish().unwrap();
        let before = finished.clone();
        assert_eq!(
            finished.agent_step(0, ""),
            Err(EngineError::InvalidTransition)
        );
        assert_eq!(
            finished.agent_step(2, "click"),
            Err(EngineError::InvalidTransition)
        );
        assert_eq!(finished, before);

        // stale epoch dominates user ownership and a blank action.
        let mut s = mk("task-2");
        assert_eq!(s.handoff_to_user(1, "human step").unwrap(), 2);
        let before = s.clone();
        assert_eq!(s.agent_step(1, ""), Err(EngineError::StaleLease));
        assert_eq!(s.agent_step(0, "click"), Err(EngineError::StaleLease));
        assert_eq!(s, before);

        // current epoch plus user ownership dominates a blank action.
        assert_eq!(s.agent_step(2, ""), Err(EngineError::Unauthorized));
        assert_eq!(s.agent_step(2, "click"), Err(EngineError::Unauthorized));
        assert_eq!(s, before);

        // current epoch plus agent ownership reaches the blank-action check.
        assert_eq!(s.user_release().unwrap(), 3);
        let agent_state = s.clone();
        assert_eq!(s.agent_step(3, ""), Err(EngineError::InvalidPrecondition));
        assert_eq!(
            s.agent_step(3, " \t\n"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(s, agent_state);

        // success does not move state or epoch.
        assert_eq!(s.agent_step(3, "click"), Ok(()));
        assert_eq!(s, agent_state);
        assert_eq!(s.epoch(), 3);
        assert_eq!(s.owner(), ControlOwner::Agent);
    }

    #[test]
    fn handoff_to_user_check_order_and_overflow_are_atomic() {
        // finished dominates everything.
        let mut finished = mk("task-1");
        finished.finish().unwrap();
        let before = finished.clone();
        assert_eq!(
            finished.handoff_to_user(0, ""),
            Err(EngineError::InvalidTransition)
        );
        assert_eq!(
            finished.handoff_to_user(1, "reason"),
            Err(EngineError::InvalidTransition)
        );
        assert_eq!(finished, before);

        // stale epoch dominates user ownership and a blank reason.
        let mut s = mk("task-2");
        assert_eq!(s.handoff_to_user(1, "review").unwrap(), 2);
        let user_state = s.clone();
        assert_eq!(s.handoff_to_user(1, ""), Err(EngineError::StaleLease));
        assert_eq!(s.handoff_to_user(0, "x"), Err(EngineError::StaleLease));
        assert_eq!(s, user_state);

        // current epoch plus user ownership is Unauthorized before the blank-reason check.
        assert_eq!(s.handoff_to_user(2, ""), Err(EngineError::Unauthorized));
        assert_eq!(s.handoff_to_user(2, "x"), Err(EngineError::Unauthorized));
        assert_eq!(s, user_state);

        // back to agent: blank reason is rejected with no state or epoch change.
        assert_eq!(s.user_release().unwrap(), 3);
        let agent_state = s.clone();
        assert_eq!(
            s.handoff_to_user(3, ""),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            s.handoff_to_user(3, "   \t"),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(s, agent_state);
        assert_eq!(s.epoch(), 3);

        // valid handoff succeeds, bumps epoch by exactly 1 and keeps the reason verbatim.
        assert_eq!(s.handoff_to_user(3, "  needs human  ").unwrap(), 4);
        assert_eq!(s.owner(), ControlOwner::User);
        assert_eq!(s.epoch(), 4);
        assert_eq!(s.handoff_reason(), Some("  needs human  "));

        // epoch overflow is ResourceExhausted and changes nothing.
        let mut max = at_epoch(ControlOwner::Agent, u64::MAX, 0);
        let before = max.clone();
        assert_eq!(
            max.handoff_to_user(u64::MAX, "reason"),
            Err(EngineError::ResourceExhausted)
        );
        assert_eq!(max, before);
        assert_eq!(max.epoch(), u64::MAX);
        assert_eq!(max.owner(), ControlOwner::Agent);
        assert_eq!(max.handoff_reason(), None);
    }

    #[test]
    fn user_takeover_and_release_check_order_and_overflow() {
        // release without user ownership is InvalidTransition and changes nothing.
        let mut s = mk("task-1");
        let fresh = s.clone();
        assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
        assert_eq!(s, fresh);

        // takeover from agent ownership bumps epoch and records a synthetic reason.
        assert_eq!(s.user_takeover().unwrap(), 2);
        assert_eq!(s.owner(), ControlOwner::User);
        assert_eq!(s.epoch(), 2);
        assert_eq!(s.handoff_reason(), Some("user_takeover"));
        assert_eq!(s.user_takeovers(), 1);
        // repeated takeover is Conflict and changes nothing.
        let taken = s.clone();
        assert_eq!(s.user_takeover(), Err(EngineError::Conflict));
        assert_eq!(s, taken);

        // release clears the reason, returns control to the agent with a new epoch.
        assert_eq!(s.user_release().unwrap(), 3);
        assert_eq!(s.owner(), ControlOwner::Agent);
        assert_eq!(s.epoch(), 3);
        assert_eq!(s.handoff_reason(), None);
        assert_eq!(s.user_takeovers(), 1);
        // releasing again with no user ownership is InvalidTransition.
        let released = s.clone();
        assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
        assert_eq!(s, released);
        assert_eq!(s.epoch(), 3);

        // finished dominates both Conflict (takeover) and owner checks (release).
        assert_eq!(s.user_takeover().unwrap(), 4);
        s.finish().unwrap();
        let done = s.clone();
        assert_eq!(s.user_takeover(), Err(EngineError::InvalidTransition));
        assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
        assert_eq!(s, done);

        // epoch overflow on takeover: ResourceExhausted, no state change.
        let mut max_agent = at_epoch(ControlOwner::Agent, u64::MAX, 0);
        let before = max_agent.clone();
        assert_eq!(
            max_agent.user_takeover(),
            Err(EngineError::ResourceExhausted)
        );
        assert_eq!(max_agent, before);
        assert_eq!(max_agent.user_takeovers(), 0);

        // epoch overflow on release: ResourceExhausted, no state change.
        let mut max_user = at_epoch(ControlOwner::User, u64::MAX, 1);
        max_user.handoff_reason = Some("review".to_string());
        let before = max_user.clone();
        assert_eq!(max_user.user_release(), Err(EngineError::ResourceExhausted));
        assert_eq!(max_user, before);
        assert_eq!(max_user.owner(), ControlOwner::User);
        assert_eq!(max_user.handoff_reason(), Some("review"));

        // takeover counter overflow is also atomic (only reachable with a huge counter).
        let mut max_count = at_epoch(ControlOwner::Agent, 1, u64::MAX);
        // Take a non-final epoch so the epoch bump fits while the counter does not.
        max_count.epoch = 2;
        let before = max_count.clone();
        assert_eq!(
            max_count.user_takeover(),
            Err(EngineError::ResourceExhausted)
        );
        assert_eq!(max_count, before);
    }

    #[test]
    fn finish_is_terminal_and_second_finish_is_invalid_transition() {
        for mut s in [
            mk("task-fresh"),
            {
                let mut x = mk("task-user");
                x.handoff_to_user(1, "review").unwrap();
                x
            },
            {
                let mut x = mk("task-released");
                x.user_takeover().unwrap();
                x.user_release().unwrap();
                x
            },
        ] {
            s.finish().unwrap();
            assert!(s.is_finished());
            let done = s.clone();
            let epoch = s.epoch();
            assert_eq!(s.finish(), Err(EngineError::InvalidTransition));
            for arg_epoch in [0, epoch, epoch.wrapping_add(1), u64::MAX] {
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
            assert_eq!(s.user_takeover(), Err(EngineError::InvalidTransition));
            assert_eq!(s.user_release(), Err(EngineError::InvalidTransition));
            assert_eq!(s, done);
            assert_eq!(s.epoch(), epoch);
        }
    }

    #[test]
    fn stale_epochs_stay_fenced_across_many_ownership_cycles() {
        let mut s = mk("task-cycle");
        let mut seen = Vec::new();
        seen.push(s.epoch());
        assert_eq!(s.epoch(), 1);

        for cycle in 0..32u64 {
            // Agent is in control only with the newest epoch.
            let current = s.epoch();
            assert_eq!(s.owner(), ControlOwner::Agent);
            for &old in &seen[..seen.len() - 1] {
                assert_eq!(s.agent_step(old, "click"), Err(EngineError::StaleLease));
                assert_eq!(
                    s.handoff_to_user(old, "reason"),
                    Err(EngineError::StaleLease)
                );
            }
            assert_eq!(s.agent_step(current, "click"), Ok(()));

            // Alternate the two user-owned entry paths, then release back to the agent.
            let after_user = if cycle % 2 == 0 {
                s.handoff_to_user(current, "human review").unwrap()
            } else {
                s.user_takeover().unwrap()
            };
            assert_eq!(after_user, current + 1);
            assert_eq!(s.owner(), ControlOwner::User);
            assert_eq!(s.agent_step(current, "click"), Err(EngineError::StaleLease));
            assert_eq!(
                s.handoff_to_user(current, "human review"),
                Err(EngineError::StaleLease)
            );
            assert_eq!(
                s.agent_step(after_user, "click"),
                Err(EngineError::Unauthorized)
            );

            let released = s.user_release().unwrap();
            assert_eq!(released, after_user + 1);
            seen.push(released);
            // The epoch just fenced by release is still stale even though the agent owns it now.
            assert_eq!(
                s.agent_step(after_user, "click"),
                Err(EngineError::StaleLease)
            );
            assert_eq!(
                s.handoff_to_user(after_user, "reason"),
                Err(EngineError::StaleLease)
            );
        }

        // Epochs are strictly increasing, unique, and equal to 1 + 2 per completed cycle.
        for pair in seen.windows(2) {
            assert!(pair[1] > pair[0]);
        }
        assert_eq!(seen.len(), 33);
        assert_eq!(s.epoch(), 1 + 2 * 32);
        assert_eq!(s.user_takeovers(), 16);
    }
}
