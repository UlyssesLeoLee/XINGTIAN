//! Deterministic red regressions for WP-P2-04 (`effect_journal` fixture).
//!
//! This is an in-process controlled fixture, NOT a real storage engine/WAL,
//! NOT fsync-persisted, and gives NO cross-process crash-recovery guarantee.
//! "Crash" means missing tail records. Not a browser or security acceptance.
use aiweb_core::effect_journal::{
    EffectJournal, JournalKind, JournalRecord, RecoveredState, RecoveryReport,
};
use aiweb_core::EngineError;

fn rec(seq: u64, effect: &str, action: &str, kind: JournalKind) -> JournalRecord {
    JournalRecord {
        seq,
        effect_id: effect.into(),
        action_id: action.into(),
        kind,
    }
}

fn dispatched(effect: &str, action: &str) -> EffectJournal {
    let mut j = EffectJournal::new();
    j.append(effect, action, JournalKind::Intent).unwrap();
    j.append(effect, action, JournalKind::Dispatched).unwrap();
    j
}

#[test]
fn red_p2_04_crash_after_dispatch_is_uncertain_not_retry_safe() {
    // The transport observation (final record) is lost in the crash, leaving
    // Intent + Dispatched. The outcome is unknown, so retry must be unsafe.
    let mut j = dispatched("eff-1", "act-1");
    j.append("eff-1", "act-1", JournalKind::TransportObserved)
        .unwrap();
    j.crash_drop_tail(1).unwrap();
    assert_eq!(j.records().len(), 2);

    let report = j.recover().unwrap();
    let e = report.get("eff-1").unwrap();
    assert_eq!(e.effect_id, "eff-1");
    assert_eq!(e.action_id, "act-1");
    assert_eq!(e.state, RecoveredState::Uncertain);
    assert!(!e.retry_safe);
    assert!(e.dispatched);

    // A crash immediately after dispatch (only Intent + Dispatched persisted)
    // yields the same fail-closed verdict.
    let j2 = dispatched("eff-2", "act-2");
    let e2 = j2.recover().unwrap().get("eff-2").cloned().unwrap();
    assert_eq!(e2.state, RecoveredState::Uncertain);
    assert!(!e2.retry_safe);
    assert!(e2.dispatched);
}

#[test]
fn red_p2_04_crash_before_dispatch_is_not_sent_retry_safe() {
    // Crash before the Dispatched record is durable: only Intent survived.
    let mut j = dispatched("eff-1", "act-1");
    j.crash_drop_tail(1).unwrap();
    assert_eq!(j.records().len(), 1);

    let report = j.recover().unwrap();
    let e = report.get("eff-1").unwrap();
    assert_eq!(e.state, RecoveredState::NotSent);
    assert!(e.retry_safe);
    assert!(!e.dispatched);
    assert_eq!(e.action_id, "act-1");
}

#[test]
fn red_p2_04_transport_observed_is_not_business_success() {
    let mut j = dispatched("eff-1", "act-1");
    j.append("eff-1", "act-1", JournalKind::TransportObserved)
        .unwrap();

    let report = j.recover().unwrap();
    let e = report.get("eff-1").unwrap();
    assert_eq!(e.state, RecoveredState::TransportConfirmedUnverified);
    assert_ne!(e.state, RecoveredState::BusinessConfirmed);
    assert!(!e.retry_safe);
    assert!(e.dispatched);
}

#[test]
fn red_p2_04_failed_no_effect_retry_safe() {
    let mut j = dispatched("eff-1", "act-1");
    j.append("eff-1", "act-1", JournalKind::FailedNoEffect)
        .unwrap();

    let report = j.recover().unwrap();
    let e = report.get("eff-1").unwrap();
    assert_eq!(e.state, RecoveredState::FailedNoEffect);
    assert!(e.retry_safe);
    assert!(e.dispatched);
}

#[test]
fn red_p2_04_reconciled_business_never_retry_safe() {
    // Reconciliation directly after dispatch.
    let mut direct = dispatched("eff-direct", "act-1");
    direct
        .append("eff-direct", "act-1", JournalKind::ReconcileConfirmed)
        .unwrap();
    let r = direct.recover().unwrap();
    let e = r.get("eff-direct").unwrap();
    assert_eq!(e.state, RecoveredState::BusinessConfirmed);
    assert!(!e.retry_safe);
    assert!(e.dispatched);

    // Transport observation followed by trusted reconciliation: business
    // confirmation is final and still never retry-safe.
    let mut via_transport = dispatched("eff-transport", "act-2");
    via_transport
        .append("eff-transport", "act-2", JournalKind::TransportObserved)
        .unwrap();
    via_transport
        .append("eff-transport", "act-2", JournalKind::ReconcileConfirmed)
        .unwrap();
    let r = via_transport.recover().unwrap();
    let e = r.get("eff-transport").unwrap();
    assert_eq!(e.state, RecoveredState::BusinessConfirmed);
    assert!(!e.retry_safe);
    assert!(e.dispatched);
    assert!(!r.get("eff-transport").unwrap().retry_safe);
}

#[test]
fn red_p2_04_middle_gap_returns_event_gap() {
    // A seq hole in the middle of the log must fail closed, never be treated
    // as a benign tail crash.
    let hole = EffectJournal::from_records_unchecked(vec![
        rec(1, "eff-1", "act-1", JournalKind::Intent),
        rec(2, "eff-1", "act-1", JournalKind::Dispatched),
        rec(4, "eff-1", "act-1", JournalKind::ReconcileConfirmed),
    ]);
    assert_eq!(hole.recover(), Err(EngineError::EventGap));

    // A gap after a complete effect also cannot be ignored.
    let later_hole = EffectJournal::from_records_unchecked(vec![
        rec(1, "eff-1", "act-1", JournalKind::Intent),
        rec(2, "eff-1", "act-1", JournalKind::Dispatched),
        rec(3, "eff-1", "act-1", JournalKind::FailedNoEffect),
        rec(5, "eff-2", "act-2", JournalKind::Intent),
    ]);
    assert_eq!(later_hole.recover(), Err(EngineError::EventGap));
}

#[test]
fn red_p2_04_conflicting_duplicate_returns_conflict() {
    // Seq-contiguous but semantically conflicting duplicate in the image.
    let dup = EffectJournal::from_records_unchecked(vec![
        rec(1, "eff-1", "act-1", JournalKind::Intent),
        rec(2, "eff-1", "act-1", JournalKind::Dispatched),
        rec(3, "eff-1", "act-1", JournalKind::Dispatched),
    ]);
    assert_eq!(dup.recover(), Err(EngineError::Conflict));

    // One effect id paired with two different action ids.
    let mixed = EffectJournal::from_records_unchecked(vec![
        rec(1, "eff-1", "act-1", JournalKind::Intent),
        rec(2, "eff-1", "act-1", JournalKind::Dispatched),
        rec(3, "eff-1", "act-2", JournalKind::TransportObserved),
    ]);
    assert_eq!(mixed.recover(), Err(EngineError::Conflict));

    // Two conflicting terminals in one image.
    let terminals = EffectJournal::from_records_unchecked(vec![
        rec(1, "eff-1", "act-1", JournalKind::Intent),
        rec(2, "eff-1", "act-1", JournalKind::Dispatched),
        rec(3, "eff-1", "act-1", JournalKind::FailedNoEffect),
        rec(4, "eff-1", "act-1", JournalKind::ReconcileConfirmed),
    ]);
    assert_eq!(terminals.recover(), Err(EngineError::Conflict));
}

#[test]
fn red_p2_04_recover_is_idempotent() {
    let mut j = EffectJournal::new();
    j.append("eff-notsent", "act-1", JournalKind::Intent)
        .unwrap();
    j.append("eff-uncertain", "act-2", JournalKind::Intent)
        .unwrap();
    j.append("eff-uncertain", "act-2", JournalKind::Dispatched)
        .unwrap();
    j.append("eff-transport", "act-3", JournalKind::Intent)
        .unwrap();
    j.append("eff-transport", "act-3", JournalKind::Dispatched)
        .unwrap();
    j.append("eff-transport", "act-3", JournalKind::TransportObserved)
        .unwrap();
    j.append("eff-failed", "act-4", JournalKind::Intent)
        .unwrap();
    j.append("eff-failed", "act-4", JournalKind::Dispatched)
        .unwrap();
    j.append("eff-failed", "act-4", JournalKind::FailedNoEffect)
        .unwrap();
    j.append("eff-done", "act-5", JournalKind::Intent).unwrap();
    j.append("eff-done", "act-5", JournalKind::Dispatched)
        .unwrap();
    j.append("eff-done", "act-5", JournalKind::ReconcileConfirmed)
        .unwrap();

    let before = j.records().to_vec();
    let first = j.recover().unwrap();
    let second = j.recover().unwrap();
    let third = j.recover().unwrap();
    assert_eq!(first, second);
    assert_eq!(second, third);
    assert_eq!(j.records(), before.as_slice());
    assert_eq!(first.len(), 5);

    // Same verdict after a crash dropping only the last record.
    j.crash_drop_tail(1).unwrap();
    let after_crash = j.recover().unwrap();
    let after_crash_again = j.recover().unwrap();
    assert_eq!(after_crash, after_crash_again);
    assert_eq!(
        after_crash.get("eff-done").unwrap().state,
        RecoveredState::Uncertain
    );
    assert!(!after_crash.get("eff-done").unwrap().retry_safe);
}

#[test]
fn red_p2_04_invalid_inputs_rejected() {
    let mut j = EffectJournal::new();
    // Blank ids are rejected and never written.
    assert_eq!(
        j.append("", "act", JournalKind::Intent),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        j.append("   ", "act", JournalKind::Intent),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        j.append("eff", "", JournalKind::Intent),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        j.append("eff", "\t", JournalKind::Intent),
        Err(EngineError::InvalidPrecondition)
    );
    assert!(j.records().is_empty());

    // Missing prerequisites fail closed.
    assert_eq!(
        j.append("eff", "act", JournalKind::Dispatched),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        j.append("eff", "act", JournalKind::TransportObserved),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        j.append("eff", "act", JournalKind::FailedNoEffect),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        j.append("eff", "act", JournalKind::ReconcileConfirmed),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(j.append("eff", "act", JournalKind::Intent), Ok(1));
    // Different action id for the same effect conflicts; duplicate Intent conflicts.
    assert_eq!(
        j.append("eff", "other", JournalKind::Intent),
        Err(EngineError::Conflict)
    );
    assert_eq!(
        j.append("eff", "act", JournalKind::Intent),
        Err(EngineError::Conflict)
    );
    assert_eq!(j.records().len(), 1);

    // Terminal exclusivity and no-write-after-terminal.
    assert_eq!(j.append("eff", "act", JournalKind::Dispatched), Ok(2));
    assert_eq!(
        j.append("eff", "act", JournalKind::TransportObserved),
        Ok(3)
    );
    assert_eq!(
        j.append("eff", "act", JournalKind::FailedNoEffect),
        Err(EngineError::Conflict)
    );
    assert_eq!(
        j.append("eff", "act", JournalKind::ReconcileConfirmed),
        Ok(4)
    );
    assert_eq!(
        j.append("eff", "act", JournalKind::TransportObserved),
        Err(EngineError::Conflict)
    );
    assert_eq!(
        j.append("eff", "act", JournalKind::ReconcileConfirmed),
        Err(EngineError::Conflict)
    );
    assert_eq!(j.records().len(), 4);

    // crash_drop_tail boundaries.
    assert_eq!(j.crash_drop_tail(5), Err(EngineError::InvalidPrecondition));
    assert_eq!(j.records().len(), 4);
    assert_eq!(j.crash_drop_tail(0), Ok(()));
    assert_eq!(j.records().len(), 4);
}

#[test]
fn red_p2_04_torn_tail_equals_missing_records_and_multi_effect_isolation() {
    // A torn tail record must recover exactly like a log built without it.
    let mut torn = EffectJournal::new();
    torn.append("eff-1", "act-1", JournalKind::Intent).unwrap();
    torn.append("eff-1", "act-1", JournalKind::Dispatched)
        .unwrap();
    torn.append("eff-1", "act-1", JournalKind::TransportObserved)
        .unwrap();
    torn.append("eff-2", "act-2", JournalKind::Intent).unwrap();
    torn.crash_drop_tail(2).unwrap();

    let clean = EffectJournal::from_records_unchecked(torn.records().to_vec());
    assert_eq!(torn.recover().unwrap(), clean.recover().unwrap());

    let report: RecoveryReport = torn.recover().unwrap();
    assert_eq!(report.len(), 1);
    assert!(report.get("eff-2").is_none());

    // A crash removing the only record of a fresh effect leaves that effect
    // absent rather than inventing a verdict for it.
    let mut two = EffectJournal::new();
    two.append("eff-a", "act-a", JournalKind::Intent).unwrap();
    two.append("eff-b", "act-b", JournalKind::Intent).unwrap();
    two.append("eff-b", "act-b", JournalKind::Dispatched)
        .unwrap();
    two.crash_drop_tail(1).unwrap();
    let r = two.recover().unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r.get("eff-a").unwrap().state, RecoveredState::NotSent);
    assert!(r.get("eff-a").unwrap().retry_safe);
    assert_eq!(r.get("eff-b").unwrap().state, RecoveredState::NotSent);
    assert!(r.get("eff-b").unwrap().retry_safe);
}

#[test]
fn red_p2_04_uncertain_never_reported_retry_safe_across_matrix() {
    // Exhaustive check over valid prefixes: every state that contains a
    // Dispatched record without a safe terminal must not be retry-safe.
    let mut j = EffectJournal::new();
    j.append("e", "a", JournalKind::Intent).unwrap();

    let e = j.recover().unwrap().get("e").cloned().unwrap();
    assert_eq!(e.state, RecoveredState::NotSent);
    assert!(e.retry_safe);

    j.append("e", "a", JournalKind::Dispatched).unwrap();
    let e = j.recover().unwrap().get("e").cloned().unwrap();
    assert_eq!(e.state, RecoveredState::Uncertain);
    assert!(!e.retry_safe);

    j.append("e", "a", JournalKind::TransportObserved).unwrap();
    let e = j.recover().unwrap().get("e").cloned().unwrap();
    assert_eq!(e.state, RecoveredState::TransportConfirmedUnverified);
    assert!(!e.retry_safe);

    j.append("e", "a", JournalKind::ReconcileConfirmed).unwrap();
    let e = j.recover().unwrap().get("e").cloned().unwrap();
    assert_eq!(e.state, RecoveredState::BusinessConfirmed);
    assert!(!e.retry_safe);

    let mut f = dispatched("e", "a");
    f.append("e", "a", JournalKind::FailedNoEffect).unwrap();
    let e = f.recover().unwrap().get("e").cloned().unwrap();
    assert_eq!(e.state, RecoveredState::FailedNoEffect);
    assert!(e.retry_safe);
}
