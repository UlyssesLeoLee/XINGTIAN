//! In-process effect journal fixture: append-only records plus deterministic
//! crash-recovery classification for a controlled POC.
//!
//! Scope and non-guarantees:
//! - This is a controlled in-process test fixture. It is **not** a real storage
//!   engine, **not** a write-ahead log, and performs **no** fsync or disk
//!   persistence. It gives **no** cross-process crash-recovery guarantee and is
//!   **not** a browser or security acceptance artifact.
//! - "Crash" is modelled purely as missing tail records: `crash_drop_tail(n)`
//!   removes the last `n` records from the in-memory log. A torn write is
//!   treated as equivalent to the torn tail record never having existed.
//!   Recovery over the surviving prefix therefore returns the same verdict as
//!   a journal that was only ever built from that prefix (`recover()` is a
//!   pure, repeatable read of `&self`; calling it twice yields equal reports
//!   and never mutates the log).
//! - Invariants carried over from the effect ledger (B-1): an uncertain effect
//!   is never `retry_safe`; transport confirmation is not business success; a
//!   business outcome is only ever confirmed by trusted reconciliation, and
//!   nothing in this module automatically replays any effect.
//!
//! Journal layout and error mapping:
//! - `EffectJournal::append` only accepts `seq = previous seq + 1` (first is
//!   `1`). Blank `effect_id`/`action_id` and missing prerequisites (a
//!   `Dispatched` without `Intent`, or any terminal record without
//!   `Dispatched`) fail closed with `EngineError::InvalidPrecondition`.
//!   Duplicate records of the same kind, the same `effect_id` paired with a
//!   different `action_id`, the mutually exclusive terminals
//!   `TransportObserved`/`FailedNoEffect`, and any write after a terminal
//!   (`ReconcileConfirmed` or `FailedNoEffect`) fail closed with
//!   `EngineError::Conflict`. A rejected append leaves the log untouched.
//! - `TransportObserved` is not terminal in the strict sense: it may be
//!   followed by `ReconcileConfirmed`, which is how transport evidence and
//!   business confirmation stay separate. `ReconcileConfirmed` never implies
//!   retry safety.
//! - `from_records_unchecked` imports a possibly damaged journal image without
//!   validation (for recovery drills / red-team injection). Validation happens
//!   in `recover()`.
//! - `recover()` validation priority: (1) `seq` must be exactly `1..=n`
//!   contiguous in order, otherwise `EngineError::EventGap` — this is checked
//!   first, before any semantic rule; (2) blank ids yield
//!   `EngineError::InvalidPrecondition`; (3) transition/terminal violations,
//!   mixed `action_id`s for one effect, and duplicate kinds in a seq-contiguous
//!   log yield `EngineError::Conflict`. An empty journal recovers to an empty
//!   report.
use crate::{EngineError, EngineResult};
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

/// Kind of an append-only journal record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JournalKind {
    Intent,
    Dispatched,
    TransportObserved,
    FailedNoEffect,
    ReconcileConfirmed,
}

/// A single append-only journal record with a contiguous 1-based sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JournalRecord {
    pub seq: u64,
    pub effect_id: String,
    pub action_id: String,
    pub kind: JournalKind,
}

/// Post-crash classification of one effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveredState {
    /// Only `Intent` survived: never dispatched, safe to dispatch.
    NotSent,
    /// `Dispatched` survived without a terminal record: outcome unknown, never retry-safe.
    Uncertain,
    /// `TransportObserved` without reconciliation: transport evidence only, never business success.
    TransportConfirmedUnverified,
    /// `FailedNoEffect` recorded: dispatch known to have had no effect, retry-safe.
    FailedNoEffect,
    /// `ReconcileConfirmed` recorded: business outcome confirmed, must not be replayed.
    BusinessConfirmed,
}

/// Recovered view of one effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveredEffect {
    pub effect_id: String,
    pub action_id: String,
    pub state: RecoveredState,
    pub retry_safe: bool,
    pub dispatched: bool,
}

/// Deterministic recovery report keyed by `effect_id`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    pub effects: BTreeMap<String, RecoveredEffect>,
}

impl RecoveryReport {
    pub fn len(&self) -> usize {
        self.effects.len()
    }

    pub fn is_empty(&self) -> bool {
        self.effects.is_empty()
    }

    pub fn get(&self, effect_id: &str) -> Option<&RecoveredEffect> {
        self.effects.get(effect_id)
    }
}

/// Append-only in-memory journal fixture. See module docs for non-guarantees.
#[derive(Clone, Debug, Default)]
pub struct EffectJournal {
    records: Vec<JournalRecord>,
}

#[derive(Default)]
struct EffectProgress {
    action_id: String,
    intent: bool,
    dispatched: bool,
    transport: bool,
    failed: bool,
    reconciled: bool,
}

impl EffectProgress {
    fn any_record(&self) -> bool {
        self.intent || self.dispatched || self.transport || self.failed || self.reconciled
    }

    /// Strict transition check used by `recover()`: every violation is `Conflict`.
    fn apply_strict(&mut self, kind: JournalKind) -> EngineResult<()> {
        match kind {
            JournalKind::Intent => {
                if self.any_record() {
                    return Err(EngineError::Conflict);
                }
                self.intent = true;
            }
            JournalKind::Dispatched => {
                if !self.intent
                    || self.dispatched
                    || self.transport
                    || self.failed
                    || self.reconciled
                {
                    return Err(EngineError::Conflict);
                }
                self.dispatched = true;
            }
            JournalKind::TransportObserved => {
                if !self.dispatched || self.transport || self.failed || self.reconciled {
                    return Err(EngineError::Conflict);
                }
                self.transport = true;
            }
            JournalKind::FailedNoEffect => {
                if !self.dispatched || self.failed || self.transport || self.reconciled {
                    return Err(EngineError::Conflict);
                }
                self.failed = true;
            }
            JournalKind::ReconcileConfirmed => {
                if !self.dispatched || self.reconciled || self.failed {
                    return Err(EngineError::Conflict);
                }
                self.reconciled = true;
            }
        }
        Ok(())
    }
}

impl EffectJournal {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a record after validating the minimal fail-closed transition rules.
    ///
    /// Errors: `InvalidPrecondition` for blank ids or a missing prerequisite;
    /// `Conflict` for duplicate kinds, an `action_id` mismatch for the same
    /// effect, mutually exclusive terminals, or a write after a terminal.
    /// Nothing is written when an error is returned.
    pub fn append(
        &mut self,
        effect_id: &str,
        action_id: &str,
        kind: JournalKind,
    ) -> EngineResult<u64> {
        if effect_id.trim().is_empty() || action_id.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }

        let (mut intent, mut dispatched, mut transport, mut failed, mut reconciled) =
            (false, false, false, false, false);
        for r in &self.records {
            if r.effect_id != effect_id {
                continue;
            }
            if r.action_id != action_id {
                return Err(EngineError::Conflict);
            }
            match r.kind {
                JournalKind::Intent => intent = true,
                JournalKind::Dispatched => dispatched = true,
                JournalKind::TransportObserved => transport = true,
                JournalKind::FailedNoEffect => failed = true,
                JournalKind::ReconcileConfirmed => reconciled = true,
            }
        }

        match kind {
            JournalKind::Intent => {
                if intent || dispatched || transport || failed || reconciled {
                    return Err(EngineError::Conflict);
                }
            }
            JournalKind::Dispatched => {
                if !intent {
                    return Err(EngineError::InvalidPrecondition);
                }
                if dispatched || transport || failed || reconciled {
                    return Err(EngineError::Conflict);
                }
            }
            JournalKind::TransportObserved => {
                if !dispatched {
                    return Err(EngineError::InvalidPrecondition);
                }
                if transport || failed || reconciled {
                    return Err(EngineError::Conflict);
                }
            }
            JournalKind::FailedNoEffect => {
                if !dispatched {
                    return Err(EngineError::InvalidPrecondition);
                }
                if failed || transport || reconciled {
                    return Err(EngineError::Conflict);
                }
            }
            JournalKind::ReconcileConfirmed => {
                if !dispatched {
                    return Err(EngineError::InvalidPrecondition);
                }
                if reconciled || failed {
                    return Err(EngineError::Conflict);
                }
            }
        }

        let seq = match self.records.last() {
            Some(last) => last
                .seq
                .checked_add(1)
                .ok_or(EngineError::ResourceExhausted)?,
            None => 1,
        };
        self.records.push(JournalRecord {
            seq,
            effect_id: effect_id.to_string(),
            action_id: action_id.to_string(),
            kind,
        });
        Ok(seq)
    }

    /// Read-only view of the retained records in append order.
    pub fn records(&self) -> &[JournalRecord] {
        &self.records
    }

    /// Simulate a crash losing the last `n` records (torn tail write == the
    /// missing tail records never existed in the log). `n == 0` is a no-op;
    /// `n > records().len()` is `InvalidPrecondition` and leaves the log as is.
    pub fn crash_drop_tail(&mut self, n: usize) -> EngineResult<()> {
        let len = self.records.len();
        if n > len {
            return Err(EngineError::InvalidPrecondition);
        }
        self.records.truncate(len - n);
        Ok(())
    }

    /// Import a possibly damaged journal image without validation.
    /// Use `recover()` to validate it.
    pub fn from_records_unchecked(records: Vec<JournalRecord>) -> Self {
        Self { records }
    }

    /// Deterministically classify every effect in the surviving prefix.
    /// Pure and repeatable: never mutates `self`.
    pub fn recover(&self) -> EngineResult<RecoveryReport> {
        for (idx, r) in self.records.iter().enumerate() {
            if r.seq != idx as u64 + 1 {
                return Err(EngineError::EventGap);
            }
        }

        let mut progress: BTreeMap<&str, EffectProgress> = BTreeMap::new();
        for r in &self.records {
            if r.effect_id.trim().is_empty() || r.action_id.trim().is_empty() {
                return Err(EngineError::InvalidPrecondition);
            }
            let entry = match progress.entry(r.effect_id.as_str()) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(v) => v.insert(EffectProgress {
                    action_id: r.action_id.clone(),
                    ..EffectProgress::default()
                }),
            };
            if entry.action_id != r.action_id {
                return Err(EngineError::Conflict);
            }
            entry.apply_strict(r.kind)?;
        }

        let mut effects = BTreeMap::new();
        for (effect_id, p) in progress {
            let (state, retry_safe, dispatched) = if p.reconciled {
                (RecoveredState::BusinessConfirmed, false, true)
            } else if p.failed {
                (RecoveredState::FailedNoEffect, true, true)
            } else if p.transport {
                (RecoveredState::TransportConfirmedUnverified, false, true)
            } else if p.dispatched {
                (RecoveredState::Uncertain, false, true)
            } else {
                (RecoveredState::NotSent, true, false)
            };
            effects.insert(
                effect_id.to_string(),
                RecoveredEffect {
                    effect_id: effect_id.to_string(),
                    action_id: p.action_id,
                    state,
                    retry_safe,
                    dispatched,
                },
            );
        }
        Ok(RecoveryReport { effects })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(seq: u64, effect: &str, action: &str, kind: JournalKind) -> JournalRecord {
        JournalRecord {
            seq,
            effect_id: effect.into(),
            action_id: action.into(),
            kind,
        }
    }

    #[test]
    fn append_assigns_contiguous_seq_and_rejects_blank() {
        let mut j = EffectJournal::new();
        assert_eq!(j.append("e1", "a1", JournalKind::Intent), Ok(1));
        assert_eq!(j.append("e2", "a2", JournalKind::Intent), Ok(2));
        assert_eq!(j.append("e1", "a1", JournalKind::Dispatched), Ok(3));
        assert_eq!(j.records().len(), 3);
        assert_eq!(j.records()[2].seq, 3);
        assert_eq!(
            j.append("", "a1", JournalKind::Intent),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            j.append("e3", "   ", JournalKind::Intent),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(j.records().len(), 3);
    }

    #[test]
    fn append_transition_checks_fail_closed_without_writing() {
        let mut j = EffectJournal::new();
        assert_eq!(
            j.append("e1", "a1", JournalKind::Dispatched),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            j.append("e1", "a1", JournalKind::TransportObserved),
            Err(EngineError::InvalidPrecondition)
        );
        assert!(j.records().is_empty());

        j.append("e1", "a1", JournalKind::Intent).unwrap();
        assert_eq!(
            j.append("e1", "a1", JournalKind::Intent),
            Err(EngineError::Conflict)
        );
        assert_eq!(
            j.append("e1", "other", JournalKind::Dispatched),
            Err(EngineError::Conflict)
        );
        j.append("e1", "a1", JournalKind::Dispatched).unwrap();
        assert_eq!(
            j.append("e1", "a1", JournalKind::Dispatched),
            Err(EngineError::Conflict)
        );
        j.append("e1", "a1", JournalKind::TransportObserved)
            .unwrap();
        assert_eq!(
            j.append("e1", "a1", JournalKind::TransportObserved),
            Err(EngineError::Conflict)
        );
        assert_eq!(
            j.append("e1", "a1", JournalKind::FailedNoEffect),
            Err(EngineError::Conflict)
        );
        j.append("e1", "a1", JournalKind::ReconcileConfirmed)
            .unwrap();
        assert_eq!(
            j.append("e1", "a1", JournalKind::ReconcileConfirmed),
            Err(EngineError::Conflict)
        );
        assert_eq!(j.records().len(), 4);

        // FailedNoEffect terminal is exclusive with TransportObserved and ReconcileConfirmed.
        let mut k = EffectJournal::new();
        k.append("e", "a", JournalKind::Intent).unwrap();
        k.append("e", "a", JournalKind::Dispatched).unwrap();
        k.append("e", "a", JournalKind::FailedNoEffect).unwrap();
        assert_eq!(
            k.append("e", "a", JournalKind::TransportObserved),
            Err(EngineError::Conflict)
        );
        assert_eq!(
            k.append("e", "a", JournalKind::ReconcileConfirmed),
            Err(EngineError::Conflict)
        );
        assert_eq!(
            k.append("e", "a", JournalKind::FailedNoEffect),
            Err(EngineError::Conflict)
        );
        assert_eq!(k.records().len(), 3);
    }

    #[test]
    fn crash_drop_tail_boundaries() {
        let mut j = EffectJournal::new();
        j.append("e", "a", JournalKind::Intent).unwrap();
        j.append("e", "a", JournalKind::Dispatched).unwrap();
        j.append("e", "a", JournalKind::TransportObserved).unwrap();

        assert_eq!(j.crash_drop_tail(0), Ok(()));
        assert_eq!(j.records().len(), 3);

        assert_eq!(j.crash_drop_tail(4), Err(EngineError::InvalidPrecondition));
        assert_eq!(j.records().len(), 3);

        j.crash_drop_tail(1).unwrap();
        assert_eq!(j.records().len(), 2);
        let report = j.recover().unwrap();
        let e = report.get("e").unwrap();
        assert_eq!(e.state, RecoveredState::Uncertain);
        assert!(!e.retry_safe);
        assert!(e.dispatched);

        j.crash_drop_tail(2).unwrap();
        assert!(j.records().is_empty());
        let empty = j.recover().unwrap();
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
    }

    #[test]
    fn recover_empty_and_repeatable_without_mutation() {
        let j = EffectJournal::new();
        let report = j.recover().unwrap();
        assert!(report.is_empty());
        assert_eq!(report, RecoveryReport::default());

        let mut k = EffectJournal::new();
        k.append("e1", "a1", JournalKind::Intent).unwrap();
        k.append("e1", "a1", JournalKind::Dispatched).unwrap();
        k.append("e2", "a2", JournalKind::Intent).unwrap();
        let before = k.records().to_vec();
        let r1 = k.recover().unwrap();
        let r2 = k.recover().unwrap();
        assert_eq!(r1, r2);
        assert_eq!(k.records(), before.as_slice());
        assert_eq!(r1.len(), 2);
        assert_eq!(r1.get("e1").unwrap().state, RecoveredState::Uncertain);
        assert_eq!(r1.get("e2").unwrap().state, RecoveredState::NotSent);
        assert!(r1.get("missing").is_none());
    }

    #[test]
    fn recover_seq_continuity_has_priority_over_semantics() {
        // Middle gap combined with a duplicate kind: gap wins.
        let gap = EffectJournal::from_records_unchecked(vec![
            rec(1, "e", "a", JournalKind::Intent),
            rec(2, "e", "a", JournalKind::Dispatched),
            rec(4, "e", "a", JournalKind::Dispatched),
        ]);
        assert_eq!(gap.recover(), Err(EngineError::EventGap));

        let starts_at_zero =
            EffectJournal::from_records_unchecked(vec![rec(0, "e", "a", JournalKind::Intent)]);
        assert_eq!(starts_at_zero.recover(), Err(EngineError::EventGap));

        let dup_seq = EffectJournal::from_records_unchecked(vec![
            rec(1, "e", "a", JournalKind::Intent),
            rec(1, "e", "a", JournalKind::Intent),
        ]);
        assert_eq!(dup_seq.recover(), Err(EngineError::EventGap));

        let out_of_order = EffectJournal::from_records_unchecked(vec![
            rec(1, "e", "a", JournalKind::Intent),
            rec(3, "e", "a", JournalKind::Dispatched),
            rec(2, "e", "a", JournalKind::Intent),
        ]);
        assert_eq!(out_of_order.recover(), Err(EngineError::EventGap));
    }

    #[test]
    fn recover_semantic_conflicts_and_blank_ids() {
        let duplicate_terminal = EffectJournal::from_records_unchecked(vec![
            rec(1, "e", "a", JournalKind::Intent),
            rec(2, "e", "a", JournalKind::Dispatched),
            rec(3, "e", "a", JournalKind::TransportObserved),
            rec(4, "e", "a", JournalKind::TransportObserved),
        ]);
        assert_eq!(duplicate_terminal.recover(), Err(EngineError::Conflict));

        let mixed_action = EffectJournal::from_records_unchecked(vec![
            rec(1, "e", "a1", JournalKind::Intent),
            rec(2, "e", "a2", JournalKind::Dispatched),
        ]);
        assert_eq!(mixed_action.recover(), Err(EngineError::Conflict));

        let dispatch_without_intent =
            EffectJournal::from_records_unchecked(vec![rec(1, "e", "a", JournalKind::Dispatched)]);
        assert_eq!(
            dispatch_without_intent.recover(),
            Err(EngineError::Conflict)
        );

        let terminal_without_dispatch = EffectJournal::from_records_unchecked(vec![
            rec(1, "e", "a", JournalKind::Intent),
            rec(2, "e", "a", JournalKind::FailedNoEffect),
        ]);
        assert_eq!(
            terminal_without_dispatch.recover(),
            Err(EngineError::Conflict)
        );

        let double_terminal = EffectJournal::from_records_unchecked(vec![
            rec(1, "e", "a", JournalKind::Intent),
            rec(2, "e", "a", JournalKind::Dispatched),
            rec(3, "e", "a", JournalKind::FailedNoEffect),
            rec(4, "e", "a", JournalKind::TransportObserved),
        ]);
        assert_eq!(double_terminal.recover(), Err(EngineError::Conflict));

        let write_after_reconcile = EffectJournal::from_records_unchecked(vec![
            rec(1, "e", "a", JournalKind::Intent),
            rec(2, "e", "a", JournalKind::Dispatched),
            rec(3, "e", "a", JournalKind::ReconcileConfirmed),
            rec(4, "e", "a", JournalKind::TransportObserved),
        ]);
        assert_eq!(write_after_reconcile.recover(), Err(EngineError::Conflict));

        let blank =
            EffectJournal::from_records_unchecked(vec![rec(1, " ", "a", JournalKind::Intent)]);
        assert_eq!(blank.recover(), Err(EngineError::InvalidPrecondition));
    }
}
