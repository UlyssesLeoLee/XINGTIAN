//! Regression tests for the P3-04 context-budget ledger fixture.
//!
//! Controlled in-process fixture only: tokens are abstract caller-supplied
//! deterministic units, NOT real tokenizer counts, NOT model context-window
//! estimates, and NOT browser/security/compatibility acceptance evidence.
//! Every test is deterministic: no clock, no threads, no randomness, no
//! network and no file-system access.

use aiweb_core::context_budget::{CompactionReport, ContextItem, ContextKind, ContextLedger};
use aiweb_core::EngineError;
use std::collections::BTreeSet;

const ALL_KINDS: [ContextKind; 5] = [
    ContextKind::System,
    ContextKind::Task,
    ContextKind::Observation,
    ContextKind::ToolOutput,
    ContextKind::Memory,
];

fn snapshot_ids(ledger: &ContextLedger) -> Vec<String> {
    ledger.items().iter().map(|i| i.id().to_string()).collect()
}

fn snapshot_contents(ledger: &ContextLedger) -> Vec<String> {
    ledger
        .items()
        .iter()
        .map(|i| i.content().to_string())
        .collect()
}

fn assert_partition(report: &CompactionReport, pre_ids: &[String]) {
    let dropped: BTreeSet<&str> = report.dropped_ids.iter().map(String::as_str).collect();
    let kept: BTreeSet<&str> = report.preserved_pinned.iter().map(String::as_str).collect();
    assert_eq!(
        dropped.len(),
        report.dropped_ids.len(),
        "duplicate in dropped_ids"
    );
    assert_eq!(
        kept.len(),
        report.preserved_pinned.len(),
        "duplicate in preserved_pinned"
    );
    assert!(
        dropped.is_disjoint(&kept),
        "dropped and preserved must be disjoint"
    );
    let union: BTreeSet<&str> = dropped.union(&kept).copied().collect();
    let expected: BTreeSet<&str> = pre_ids.iter().map(String::as_str).collect();
    assert_eq!(
        union, expected,
        "dropped + preserved must cover every pre id"
    );
}

#[test]
fn red_p3_04_over_budget_append_rejected_without_mutation() {
    let mut ledger = ContextLedger::new(10).unwrap();
    ledger
        .append("a", ContextKind::Task, 6, "six units", false)
        .unwrap();
    let before = ledger.clone();

    assert_eq!(
        ledger.append("b", ContextKind::Observation, 5, "five units", false),
        Err(EngineError::ResourceExhausted)
    );
    assert_eq!(ledger, before);
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger.used_tokens(), 6);
    assert_eq!(snapshot_ids(&ledger), vec!["a".to_string()]);
    assert_eq!(snapshot_contents(&ledger), vec!["six units".to_string()]);

    // A pinned, otherwise valid item is also rejected with no state change.
    assert_eq!(
        ledger.append("c", ContextKind::System, 5, "would overflow", true),
        Err(EngineError::ResourceExhausted)
    );
    assert_eq!(ledger, before);

    // Rejection must not retire the rejected id: once there is room again
    // (after an explicit compaction) a fresh id works, and the rejected id
    // was never recorded as live or retired.
    let report = ledger.compact().unwrap();
    assert_eq!(report.dropped_ids, vec!["a".to_string()]);
    assert!(ledger.is_empty());
    ledger
        .append("b", ContextKind::Observation, 5, "now fits", false)
        .unwrap();
    assert_eq!(snapshot_ids(&ledger), vec!["b".to_string()]);
}

#[test]
fn red_p3_04_compaction_never_drops_pinned() {
    let mut ledger = ContextLedger::new(1_000).unwrap();
    let mut pinned_ids = Vec::new();
    let mut loose_ids = Vec::new();

    for (index, kind) in ALL_KINDS.iter().enumerate() {
        let pinned_id = format!("pinned-{}", index);
        let loose_id = format!("loose-{}", index);
        ledger
            .append(&pinned_id, *kind, 10 + index, "pinned payload", true)
            .unwrap();
        ledger
            .append(&loose_id, *kind, 1, "loose payload", false)
            .unwrap();
        pinned_ids.push(pinned_id);
        loose_ids.push(loose_id);
    }

    let report = ledger.compact().unwrap();

    assert_eq!(report.preserved_pinned, pinned_ids);
    assert_eq!(report.dropped_ids, loose_ids);
    assert_eq!(ledger.len(), ALL_KINDS.len());

    let remaining: Vec<&ContextItem> = ledger.items().iter().collect();
    assert_eq!(remaining.len(), pinned_ids.len());
    for (index, item) in remaining.iter().enumerate() {
        assert_eq!(item.id(), pinned_ids[index]);
        assert_eq!(item.kind(), ALL_KINDS[index]);
        assert!(item.pinned());
        assert_eq!(item.content(), "pinned payload");
    }
    // 10+11+12+13+14 = 60 units survive; each loose item contributed 1.
    assert_eq!(report.tokens_before, 65);
    assert_eq!(report.tokens_after, 60);
    assert_eq!(ledger.used_tokens(), 60);

    // Compacting again still keeps every pinned item.
    let again = ledger.compact().unwrap();
    assert!(again.dropped_ids.is_empty());
    assert_eq!(again.preserved_pinned, pinned_ids);
    assert_eq!(snapshot_ids(&ledger), pinned_ids);
}

#[test]
fn red_p3_04_compaction_report_lists_every_dropped_item() {
    let mut ledger = ContextLedger::new(100).unwrap();
    ledger
        .append("s1", ContextKind::System, 2, "sys", true)
        .unwrap();
    ledger
        .append("o1", ContextKind::Observation, 5, "obs one", false)
        .unwrap();
    ledger
        .append("t1", ContextKind::Task, 3, "task", true)
        .unwrap();
    ledger
        .append("tool1", ContextKind::ToolOutput, 7, "tool output", false)
        .unwrap();
    ledger
        .append("m1", ContextKind::Memory, 11, "memory", false)
        .unwrap();
    ledger
        .append("o2", ContextKind::Observation, 13, "obs two", true)
        .unwrap();

    let pre_ids = snapshot_ids(&ledger);
    assert_eq!(pre_ids.len(), 6);

    let report = ledger.compact().unwrap();

    assert_eq!(
        report.dropped_ids,
        vec!["o1".to_string(), "tool1".to_string(), "m1".to_string()]
    );
    assert_eq!(
        report.preserved_pinned,
        vec!["s1".to_string(), "t1".to_string(), "o2".to_string()]
    );
    assert_partition(&report, &pre_ids);
    assert_eq!(report.tokens_before, 2 + 5 + 3 + 7 + 11 + 13);
    assert_eq!(report.tokens_after, 2 + 3 + 13);
    assert_eq!(ledger.used_tokens(), report.tokens_after);
    assert_eq!(ledger.len(), report.preserved_pinned.len());
    assert!(!report.is_empty());

    let live: Vec<String> = snapshot_ids(&ledger);
    assert_eq!(live, report.preserved_pinned);

    // Every item in the ledger after compaction is pinned; every unpinned id
    // from before compaction appears exactly once in dropped_ids.
    for item in ledger.items() {
        assert!(item.pinned());
    }
    for dropped in &report.dropped_ids {
        assert!(!pre_ids.is_empty() && pre_ids.contains(dropped));
        assert!(!live.contains(dropped));
    }
}

#[test]
fn red_p3_04_compaction_is_idempotent() {
    let mut ledger = ContextLedger::new(50).unwrap();
    ledger
        .append("p", ContextKind::System, 4, "pinned", true)
        .unwrap();
    ledger
        .append("d1", ContextKind::Task, 6, "droppable", false)
        .unwrap();
    ledger
        .append("q", ContextKind::Memory, 8, "pinned too", true)
        .unwrap();
    ledger
        .append("d2", ContextKind::Observation, 9, "also droppable", false)
        .unwrap();

    let first = ledger.compact().unwrap();
    assert_eq!(first.dropped_ids, vec!["d1".to_string(), "d2".to_string()]);
    assert_eq!(
        first.preserved_pinned,
        vec!["p".to_string(), "q".to_string()]
    );
    assert_eq!(first.tokens_before, 27);
    assert_eq!(first.tokens_after, 12);

    let after_first = ledger.clone();
    let second = ledger.compact().unwrap();
    assert!(second.dropped_ids.is_empty());
    assert!(second.is_empty());
    assert_eq!(second.preserved_pinned, first.preserved_pinned);
    assert_eq!(second.tokens_before, first.tokens_after);
    assert_eq!(second.tokens_after, first.tokens_after);
    assert_eq!(ledger, after_first);

    let third = ledger.compact().unwrap();
    assert!(third.dropped_ids.is_empty());
    assert_eq!(third.tokens_before, third.tokens_after);
    assert_eq!(ledger, after_first);
}

#[test]
fn red_p3_04_duplicate_id_conflict() {
    let mut ledger = ContextLedger::new(20).unwrap();
    ledger
        .append("dup", ContextKind::Task, 10, "first body", false)
        .unwrap();
    let before = ledger.clone();

    // Duplicate of a live id is a Conflict, even though adding it would also
    // exceed the budget: the duplicate check precedes the budget check.
    assert_eq!(
        ledger.append("dup", ContextKind::Memory, 11, "too big anyway", true),
        Err(EngineError::Conflict)
    );
    assert_eq!(ledger, before);

    // A different id with too many tokens is ResourceExhausted, not Conflict.
    assert_eq!(
        ledger.append("other", ContextKind::Memory, 11, "too big", false),
        Err(EngineError::ResourceExhausted)
    );
    assert_eq!(ledger, before);

    // An in-budget duplicate is still a Conflict.
    assert_eq!(
        ledger.append("dup", ContextKind::System, 1, "small duplicate", false),
        Err(EngineError::Conflict)
    );
    assert_eq!(ledger, before);
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger.used_tokens(), 10);
}

#[test]
fn red_p3_04_budget_never_exceeded_after_operations() {
    let max = 40usize;
    let mut ledger = ContextLedger::new(max).unwrap();
    let mut accepted = 0usize;
    let mut rejected = 0usize;

    for step in 0..64usize {
        let id = format!("item-{}", step);
        let kind = ALL_KINDS[step % ALL_KINDS.len()];
        let tokens = (step % 5) + 1;
        let pinned = step % 3 == 0;
        let content = format!("payload-{}", step);

        let before = ledger.clone();
        match ledger.append(&id, kind, tokens, &content, pinned) {
            Ok(()) => {
                accepted += 1;
                assert_eq!(ledger.used_tokens(), before.used_tokens() + tokens);
                assert_eq!(ledger.len(), before.len() + 1);
                assert_eq!(ledger.items().last().unwrap().id(), id);
            }
            Err(EngineError::ResourceExhausted) => {
                rejected += 1;
                assert_eq!(ledger, before, "rejection must not mutate the ledger");
            }
            Err(other) => panic!("unexpected error at step {}: {:?}", step, other),
        }

        assert!(ledger.used_tokens() <= ledger.max_tokens());
        assert_eq!(ledger.max_tokens(), max);
        let summed: usize = ledger.items().iter().map(|i| i.tokens()).sum();
        assert_eq!(ledger.used_tokens(), summed);
        assert_eq!(ledger.len(), ledger.items().len());

        if step % 7 == 0 {
            // Pin the newest item (if any) so it must survive compaction.
            if let Some(last_id) = ledger.items().last().map(|i| i.id().to_string()) {
                ledger.pin(&last_id).unwrap();
            }
        }

        if step % 11 == 10 {
            let pre_count = ledger.len();
            let report = ledger.compact().unwrap();
            assert_eq!(
                report.dropped_ids.len() + report.preserved_pinned.len(),
                pre_count
            );
            assert_eq!(report.tokens_before, summed);
            assert_eq!(report.tokens_after, ledger.used_tokens());
            assert!(report.tokens_after <= report.tokens_before);
            assert!(ledger.used_tokens() <= max);
            assert!(ledger.len() <= pre_count);
        }

        if step % 13 == 12 {
            if let Some(first_unpinned) = ledger
                .items()
                .iter()
                .find(|i| !i.pinned())
                .map(|i| i.id().to_string())
            {
                let before_unpin = ledger.used_tokens();
                ledger.unpin(&first_unpinned).unwrap();
                assert_eq!(ledger.used_tokens(), before_unpin);
            }
        }
    }

    // Deterministic fixed sequence: the ledger reached its cap and rejected at
    // least one append, and the invariant still holds at the end.
    assert!(accepted > 0);
    assert!(rejected > 0);
    assert!(ledger.used_tokens() <= max);
    assert_eq!(ledger.len(), ledger.items().len());
    assert_eq!(
        ledger.used_tokens(),
        ledger.items().iter().map(|i| i.tokens()).sum::<usize>()
    );
}

#[test]
fn red_p3_04_pin_unpin_behavior_and_unknown_id() {
    let mut ledger = ContextLedger::new(30).unwrap();
    ledger
        .append("keep", ContextKind::Task, 5, "keep me", false)
        .unwrap();
    ledger
        .append("loose", ContextKind::Observation, 6, "drop me", false)
        .unwrap();

    // Unknown / blank ids are InvalidPrecondition for both operations.
    assert_eq!(ledger.pin("nope"), Err(EngineError::InvalidPrecondition));
    assert_eq!(ledger.pin(""), Err(EngineError::InvalidPrecondition));
    assert_eq!(ledger.unpin("nope"), Err(EngineError::InvalidPrecondition));
    assert_eq!(ledger.unpin("   "), Err(EngineError::InvalidPrecondition));

    // Pin is idempotent and does not move items or change totals.
    ledger.pin("keep").unwrap();
    ledger.pin("keep").unwrap();
    assert_eq!(
        snapshot_ids(&ledger),
        vec!["keep".to_string(), "loose".to_string()]
    );
    assert!(ledger.items()[0].pinned());
    assert!(!ledger.items()[1].pinned());
    assert_eq!(ledger.used_tokens(), 11);

    // Unpin is idempotent as well.
    ledger.unpin("loose").unwrap();
    ledger.unpin("loose").unwrap();
    assert!(!ledger.items()[1].pinned());

    let report = ledger.compact().unwrap();
    assert_eq!(report.dropped_ids, vec!["loose".to_string()]);
    assert_eq!(report.preserved_pinned, vec!["keep".to_string()]);
    assert_eq!(snapshot_ids(&ledger), vec!["keep".to_string()]);

    // Retired ids are unknown to pin/unpin.
    assert_eq!(ledger.pin("loose"), Err(EngineError::InvalidPrecondition));
    assert_eq!(ledger.unpin("loose"), Err(EngineError::InvalidPrecondition));

    // Unpinning the pinned item makes it droppable.
    ledger.unpin("keep").unwrap();
    let second = ledger.compact().unwrap();
    assert_eq!(second.dropped_ids, vec!["keep".to_string()]);
    assert!(second.preserved_pinned.is_empty());
    assert!(ledger.is_empty());
    assert_eq!(ledger.used_tokens(), 0);
}

#[test]
fn red_p3_04_invalid_inputs_rejected() {
    assert_eq!(
        ContextLedger::new(0).err(),
        Some(EngineError::InvalidPrecondition)
    );

    let mut ledger = ContextLedger::new(10).unwrap();
    let empty = ledger.clone();

    // Blank id (spaces / tabs / newline) is rejected.
    for bad_id in ["", " ", "   ", "\t", "\n  \t"] {
        assert_eq!(
            ledger.append(bad_id, ContextKind::Task, 1, "valid content", false),
            Err(EngineError::InvalidPrecondition),
            "blank id {:?} must be rejected",
            bad_id
        );
    }

    // Blank content is rejected.
    for bad_content in ["", " ", "\t\t", "\n", "  \r\n "] {
        assert_eq!(
            ledger.append("id", ContextKind::Task, 1, bad_content, false),
            Err(EngineError::InvalidPrecondition),
            "blank content {:?} must be rejected",
            bad_content
        );
    }

    // Zero tokens is rejected for every kind and pin flag.
    for kind in ALL_KINDS {
        for pinned in [false, true] {
            assert_eq!(
                ledger.append("zero", kind, 0, "content", pinned),
                Err(EngineError::InvalidPrecondition)
            );
        }
    }

    // Check order: blank id is reported before blank content / zero tokens,
    // and blank content before zero tokens.
    assert_eq!(
        ledger.append(" ", ContextKind::Task, 0, " ", false),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        ledger.append("x", ContextKind::Task, 0, " ", false),
        Err(EngineError::InvalidPrecondition)
    );

    // Every rejection above left the ledger untouched, so valid inputs work.
    assert_eq!(ledger, empty);
    assert!(ledger.is_empty());
    assert_eq!(ledger.used_tokens(), 0);
    ledger
        .append("ok", ContextKind::Task, 1, "valid", false)
        .unwrap();
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger.used_tokens(), 1);
}

#[test]
fn red_p3_04_retired_id_cannot_be_reused_after_compaction() {
    let mut ledger = ContextLedger::new(20).unwrap();
    ledger
        .append("temp", ContextKind::Observation, 4, "temporary", false)
        .unwrap();
    ledger
        .append("stay", ContextKind::System, 2, "pinned", true)
        .unwrap();

    let report = ledger.compact().unwrap();
    assert_eq!(report.dropped_ids, vec!["temp".to_string()]);
    assert_eq!(report.preserved_pinned, vec!["stay".to_string()]);

    // The retired id stays burned even though budget is now plentiful.
    assert_eq!(
        ledger.append("temp", ContextKind::Task, 1, "reused", true),
        Err(EngineError::Conflict)
    );
    assert_eq!(snapshot_ids(&ledger), vec!["stay".to_string()]);
    assert_eq!(ledger.used_tokens(), 2);

    // A never-used id is still accepted.
    ledger
        .append("fresh", ContextKind::Task, 1, "fresh body", false)
        .unwrap();
    assert_eq!(
        snapshot_ids(&ledger),
        vec!["stay".to_string(), "fresh".to_string()]
    );
}

#[test]
fn red_p3_04_checked_budget_overflow_is_resource_exhausted() {
    let mut ledger = ContextLedger::new(usize::MAX).unwrap();
    ledger
        .append(
            "near-max",
            ContextKind::Memory,
            usize::MAX - 1,
            "near max",
            false,
        )
        .unwrap();
    let before = ledger.clone();

    // usize::MAX - 1 + 2 overflows usize: must surface as ResourceExhausted,
    // never panic (no wrapping/debug-overflow) and never mutate the ledger.
    assert_eq!(
        ledger.append("over", ContextKind::Task, 2, "two more", false),
        Err(EngineError::ResourceExhausted)
    );
    assert_eq!(ledger, before);
    assert_eq!(ledger.used_tokens(), usize::MAX - 1);

    // Exactly reaching usize::MAX is allowed and still not an overflow.
    ledger
        .append("last", ContextKind::Task, 1, "one more", true)
        .unwrap();
    assert_eq!(ledger.used_tokens(), usize::MAX);
    assert_eq!(ledger.len(), 2);
}
