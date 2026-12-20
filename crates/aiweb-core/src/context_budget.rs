//! Context-budget ledger and explicit compaction — controlled in-process fixture
//! (P3-04; reference mapping DD-011/DD-013, NOT a new FR).
//!
//! # Scope and honesty boundaries
//!
//! This module is a **controlled in-process fixture** built from `std` only.
//! It is:
//!
//! - **NOT** a real tokenizer: no text is split, counted, encoded or scored.
//!   A `tokens` value is an **abstract deterministic unit supplied by the
//!   caller** (for example "one caller-chosen cost unit per item"). Two items
//!   with identical text may legitimately carry different caller-supplied
//!   costs, and this module never derives a cost from `content`.
//! - **NOT** a model context-window estimator and does **NOT** claim any
//!   fixed per-page, per-document or per-model token constant. Budgets are
//!   whatever `max_tokens` the caller passes in; nothing here is a statement
//!   about real model windows or real pages.
//! - **NOT** protocol, browser, sandbox, storage or network acceptance
//!   evidence, **NOT** security or web-compatibility acceptance evidence, and
//!   NOT evidence of parity with any external system. There is no clock, no
//!   thread, no randomness, no network and no file-system access: every
//!   result is a pure deterministic function of the inputs.
//!
//! # Budget semantics (fail closed, never silently evict)
//!
//! - A [`ContextLedger`] is created with a hard `max_tokens` cap. `0` is
//!   rejected with [`EngineError::InvalidPrecondition`].
//! - `append` must never evict, drop or truncate existing items. If adding an
//!   item would exceed the cap (or overflow `usize`), the append fails with
//!   [`EngineError::ResourceExhausted`] and the ledger — items, tokens, pin
//!   flags and id history — is completely unchanged.
//! - Dropping items is possible **only** through an explicit [`compact`]
//!   call, and every drop must be enumerated in the returned
//!   [`CompactionReport`]. There is no automatic or silent compaction.
//!
//! # Check order for `append`
//!
//! Validation is performed in this fixed order, before any state change:
//!
//! 1. `id.trim().is_empty()` -> `InvalidPrecondition`;
//! 2. `content.trim().is_empty()` -> `InvalidPrecondition`;
//! 3. `tokens == 0` -> `InvalidPrecondition`;
//! 4. `id` already present among the live items **or** among the retired ids
//!    of previously compacted-away items -> `Conflict`;
//! 5. `used_tokens().checked_add(tokens)` overflows or exceeds `max_tokens`
//!    -> `ResourceExhausted`.
//!
//! Only after all five checks pass is the item appended. Ids are compared
//! byte-exactly (no normalisation; surrounding whitespace is only checked for
//! emptiness) and stored as supplied.
//!
//! # Compaction semantics
//!
//! - `compact()` removes every item whose `pinned` flag is `false`, for
//!   every [`ContextKind`], and keeps every pinned item. A pinned item is
//!   never dropped by compaction.
//! - `dropped_ids` lists every dropped id in original insertion order;
//!   `preserved_pinned` lists every kept (pinned) id in original insertion
//!   order. The two lists are disjoint and together cover every id that was
//!   present before compaction. `tokens_before` / `tokens_after` are the
//!   used-token totals before and after the compaction.
//! - `compact()` is idempotent: a second call drops nothing, returns empty
//!   `dropped_ids`, `tokens_before == tokens_after`, and leaves the items
//!   unchanged.
//! - Retired ids are burned: an id dropped by compaction stays reserved in a
//!   retired-id set and can never be appended again (it yields `Conflict`),
//!   nor pinned/unpinned (it is unknown to `pin`/`unpin` ->
//!   `InvalidPrecondition`).
//! - `compact()` is infallible and returns [`CompactionReport`] directly; it
//!   has no failure path inside compaction.
//!
//! # Pin / unpin semantics
//!
//! `pin` and `unpin` address live items only. An empty or unknown id (which
//! includes retired ids) -> `InvalidPrecondition`. Setting a flag to the value
//! it already holds is an idempotent `Ok(())`. Pinning does not change
//! `used_tokens()`; it only protects the item from future compaction. An
//! unpinned item becomes eligible for dropping at the next `compact()`.

use crate::{EngineError, EngineResult};
use std::collections::BTreeSet;

/// Coarse origin class of a context item. The kind has no effect on budget
/// accounting or compaction: only `pinned` protects an item from being
/// dropped. Fixture only — these are labels, not real prompt roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextKind {
    System,
    Task,
    Observation,
    ToolOutput,
    Memory,
}

/// One item held in a [`ContextLedger`]. `tokens` is a caller-supplied
/// abstract deterministic unit, never derived from `content` by this module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextItem {
    id: String,
    kind: ContextKind,
    tokens: usize,
    pinned: bool,
    content: String,
}

impl ContextItem {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn kind(&self) -> ContextKind {
        self.kind
    }

    /// Caller-supplied abstract token unit. Not a real tokenizer count.
    pub fn tokens(&self) -> usize {
        self.tokens
    }

    pub fn pinned(&self) -> bool {
        self.pinned
    }

    pub fn content(&self) -> &str {
        &self.content
    }
}

/// Outcome of one explicit [`ContextLedger::compact`] call. Both id lists are
/// in original insertion order and are disjoint; together they cover exactly
/// the ids present before compaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompactionReport {
    /// Ids of the unpinned items removed by this compaction, in insertion order.
    pub dropped_ids: Vec<String>,
    /// Ids of the pinned items kept by this compaction, in insertion order.
    pub preserved_pinned: Vec<String>,
    /// `used_tokens()` immediately before compaction.
    pub tokens_before: usize,
    /// `used_tokens()` immediately after compaction.
    pub tokens_after: usize,
}

impl CompactionReport {
    /// `true` when nothing was dropped (e.g. an empty ledger or a repeated
    /// compaction of an already-compacted ledger).
    pub fn is_empty(&self) -> bool {
        self.dropped_ids.is_empty()
    }
}

/// Deterministic in-memory context budget ledger. Controlled fixture only:
/// NOT a tokenizer, NOT a model window estimator, NOT security/browser
/// evidence. `max_tokens` and every item's `tokens` are abstract caller-
/// supplied units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextLedger {
    max_tokens: usize,
    items: Vec<ContextItem>,
    /// Ids of items removed by `compact()`; kept forever so a retired id can
    /// never be silently reused.
    retired_ids: BTreeSet<String>,
}

impl ContextLedger {
    /// Create an empty ledger with a hard cap of `max_tokens` abstract units.
    /// `max_tokens == 0` is rejected with `InvalidPrecondition`.
    pub fn new(max_tokens: usize) -> EngineResult<Self> {
        if max_tokens == 0 {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Self {
            max_tokens,
            items: Vec::new(),
            retired_ids: BTreeSet::new(),
        })
    }

    /// Append one item, subject to the fixed check order documented at module
    /// level. On any error the ledger is completely unchanged. This never
    /// evicts or compacts existing items: exceeding the budget fails closed
    /// with `ResourceExhausted`.
    pub fn append(
        &mut self,
        id: &str,
        kind: ContextKind,
        tokens: usize,
        content: &str,
        pinned: bool,
    ) -> EngineResult<()> {
        if id.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if content.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if tokens == 0 {
            return Err(EngineError::InvalidPrecondition);
        }
        if self.retired_ids.contains(id) || self.items.iter().any(|item| item.id.as_str() == id) {
            return Err(EngineError::Conflict);
        }
        let used = self.used_tokens();
        match used.checked_add(tokens) {
            Some(total) if total <= self.max_tokens => {}
            _ => return Err(EngineError::ResourceExhausted),
        }
        self.items.push(ContextItem {
            id: id.to_string(),
            kind,
            tokens,
            pinned,
            content: content.to_string(),
        });
        Ok(())
    }

    /// Sum of caller-supplied token units of all live items. Guaranteed not to
    /// overflow and to be `<= max_tokens()` by the `append` invariant.
    pub fn used_tokens(&self) -> usize {
        self.items.iter().map(|item| item.tokens).sum()
    }

    pub fn max_tokens(&self) -> usize {
        self.max_tokens
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Live items in original insertion order.
    pub fn items(&self) -> &[ContextItem] {
        &self.items
    }

    /// Shared implementation of `pin` / `unpin`: finds a live item by id and
    /// sets its `pinned` flag. Unknown, empty or retired ids are not live, so
    /// they yield `InvalidPrecondition`; setting an already-held value is a
    /// no-op.
    fn set_pinned(&mut self, id: &str, pinned: bool) -> EngineResult<()> {
        let item = self
            .items
            .iter_mut()
            .find(|item| item.id.as_str() == id)
            .ok_or(EngineError::InvalidPrecondition)?;
        item.pinned = pinned;
        Ok(())
    }

    /// Mark a live item as pinned so compaction can never drop it. Unknown or
    /// empty ids (including retired ids) -> `InvalidPrecondition`. Pinning an
    /// already-pinned item is an idempotent `Ok(())`.
    pub fn pin(&mut self, id: &str) -> EngineResult<()> {
        self.set_pinned(id, true)
    }

    /// Clear the pinned flag of a live item so the next compaction may drop
    /// it. Unknown or empty ids (including retired ids) ->
    /// `InvalidPrecondition`. Unpinning an already-unpinned item is an
    /// idempotent `Ok(())`.
    pub fn unpin(&mut self, id: &str) -> EngineResult<()> {
        self.set_pinned(id, false)
    }

    /// Explicitly compact the ledger: drop every unpinned item (of any
    /// [`ContextKind`]), keep every pinned item, and report exactly what was
    /// dropped and what was preserved. Pure in-memory, deterministic and
    /// infallible. Repeating `compact()` is a no-op with an empty
    /// `dropped_ids` and `tokens_before == tokens_after`.
    pub fn compact(&mut self) -> CompactionReport {
        let tokens_before = self.used_tokens();
        let previous = std::mem::take(&mut self.items);
        let mut kept: Vec<ContextItem> = Vec::with_capacity(previous.len());
        let mut dropped_ids: Vec<String> = Vec::new();
        let mut preserved_pinned: Vec<String> = Vec::new();

        for item in previous {
            if item.pinned {
                preserved_pinned.push(item.id.clone());
                kept.push(item);
            } else {
                dropped_ids.push(item.id.clone());
                self.retired_ids.insert(item.id);
            }
        }

        self.items = kept;
        let tokens_after = self.used_tokens();
        CompactionReport {
            dropped_ids,
            preserved_pinned,
            tokens_before,
            tokens_after,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_rejects_zero_budget_and_accepts_positive() {
        assert_eq!(
            ContextLedger::new(0).err(),
            Some(EngineError::InvalidPrecondition)
        );
        let ledger = ContextLedger::new(1).unwrap();
        assert_eq!(ledger.max_tokens(), 1);
        assert_eq!(ledger.used_tokens(), 0);
        assert_eq!(ledger.len(), 0);
        assert!(ledger.is_empty());
        assert!(ledger.items().is_empty());
    }

    #[test]
    fn used_tokens_accumulates_exactly() {
        let mut ledger = ContextLedger::new(100).unwrap();
        ledger
            .append("a", ContextKind::System, 7, "sys", true)
            .unwrap();
        assert_eq!(ledger.used_tokens(), 7);
        ledger
            .append("b", ContextKind::Observation, 13, "obs", false)
            .unwrap();
        assert_eq!(ledger.used_tokens(), 20);
        ledger
            .append("c", ContextKind::Memory, 5, "mem", false)
            .unwrap();
        assert_eq!(ledger.used_tokens(), 25);
        assert_eq!(ledger.len(), 3);
        assert!(!ledger.is_empty());
    }

    #[test]
    fn items_preserve_insertion_order_and_fields() {
        let mut ledger = ContextLedger::new(50).unwrap();
        ledger
            .append("first", ContextKind::Task, 3, "task body", true)
            .unwrap();
        ledger
            .append("second", ContextKind::ToolOutput, 4, "tool body", false)
            .unwrap();
        ledger
            .append("third", ContextKind::Observation, 5, "obs body", true)
            .unwrap();

        let ids: Vec<&str> = ledger.items().iter().map(|i| i.id()).collect();
        assert_eq!(ids, vec!["first", "second", "third"]);

        let first = &ledger.items()[0];
        assert_eq!(first.id(), "first");
        assert_eq!(first.kind(), ContextKind::Task);
        assert_eq!(first.tokens(), 3);
        assert!(first.pinned());
        assert_eq!(first.content(), "task body");

        let second = &ledger.items()[1];
        assert_eq!(second.kind(), ContextKind::ToolOutput);
        assert!(!second.pinned());
        assert_eq!(second.content(), "tool body");
    }

    #[test]
    fn pin_then_compact_preserves_pinned_item() {
        let mut ledger = ContextLedger::new(30).unwrap();
        ledger
            .append("keep", ContextKind::Task, 10, "important", false)
            .unwrap();
        ledger
            .append("drop", ContextKind::Observation, 8, "scratch", false)
            .unwrap();
        ledger.pin("keep").unwrap();

        let report = ledger.compact();
        assert_eq!(report.dropped_ids, vec!["drop".to_string()]);
        assert_eq!(report.preserved_pinned, vec!["keep".to_string()]);
        assert_eq!(report.tokens_before, 18);
        assert_eq!(report.tokens_after, 10);
        assert!(!report.is_empty());
        assert_eq!(ledger.len(), 1);
        assert_eq!(ledger.used_tokens(), 10);
        assert_eq!(ledger.items()[0].id(), "keep");
        assert!(ledger.items()[0].pinned());
    }

    #[test]
    fn unpin_makes_item_droppable_at_next_compaction() {
        let mut ledger = ContextLedger::new(30).unwrap();
        ledger
            .append("item", ContextKind::Memory, 9, "cached note", true)
            .unwrap();
        assert!(ledger.items()[0].pinned());

        ledger.unpin("item").unwrap();
        assert!(!ledger.items()[0].pinned());

        let report = ledger.compact();
        assert_eq!(report.dropped_ids, vec!["item".to_string()]);
        assert!(report.preserved_pinned.is_empty());
        assert_eq!(report.tokens_before, 9);
        assert_eq!(report.tokens_after, 0);
        assert!(ledger.is_empty());
        assert_eq!(ledger.used_tokens(), 0);
    }

    #[test]
    fn pinned_items_survive_compaction_across_every_kind() {
        let kinds = [
            ContextKind::System,
            ContextKind::Task,
            ContextKind::Observation,
            ContextKind::ToolOutput,
            ContextKind::Memory,
        ];
        let mut ledger = ContextLedger::new(100).unwrap();
        for (index, kind) in kinds.iter().enumerate() {
            let pinned_id = format!("pinned-{}", index);
            let loose_id = format!("loose-{}", index);
            ledger
                .append(&pinned_id, *kind, 2, "pinned content", true)
                .unwrap();
            ledger
                .append(&loose_id, *kind, 3, "loose content", false)
                .unwrap();
        }

        let report = ledger.compact();
        assert_eq!(report.dropped_ids.len(), kinds.len());
        assert_eq!(report.preserved_pinned.len(), kinds.len());
        assert_eq!(ledger.len(), kinds.len());
        assert_eq!(report.tokens_before, 25);
        assert_eq!(report.tokens_after, 10);
        assert_eq!(ledger.used_tokens(), 10);
        for item in ledger.items() {
            assert!(item.pinned());
            assert!(item.id().starts_with("pinned-"));
        }
        let remaining: BTreeSet<&str> = ledger.items().iter().map(|i| i.id()).collect();
        for index in 0..kinds.len() {
            assert!(remaining.contains(format!("pinned-{}", index).as_str()));
        }
    }

    #[test]
    fn compacting_empty_ledger_is_empty_no_op() {
        let mut ledger = ContextLedger::new(10).unwrap();
        let report = ledger.compact();
        assert!(report.is_empty());
        assert!(report.dropped_ids.is_empty());
        assert!(report.preserved_pinned.is_empty());
        assert_eq!(report.tokens_before, 0);
        assert_eq!(report.tokens_after, 0);
        assert!(ledger.is_empty());
    }

    #[test]
    fn retired_ids_cannot_be_reused_after_compaction() {
        let mut ledger = ContextLedger::new(20).unwrap();
        ledger
            .append("gone", ContextKind::Observation, 4, "drop me", false)
            .unwrap();
        ledger.compact();

        assert_eq!(
            ledger.append("gone", ContextKind::Task, 1, "new body", true),
            Err(EngineError::Conflict)
        );
        // Retired ids are unknown to pin/unpin and never resurrected.
        assert_eq!(ledger.pin("gone"), Err(EngineError::InvalidPrecondition));
        assert_eq!(ledger.unpin("gone"), Err(EngineError::InvalidPrecondition));
        assert!(ledger.is_empty());
        assert_eq!(ledger.used_tokens(), 0);
    }

    #[test]
    fn compact_report_partitions_all_pre_compaction_ids() {
        let mut ledger = ContextLedger::new(60).unwrap();
        ledger
            .append("a", ContextKind::System, 1, "a", true)
            .unwrap();
        ledger
            .append("b", ContextKind::Task, 2, "b", false)
            .unwrap();
        ledger
            .append("c", ContextKind::Memory, 4, "c", true)
            .unwrap();
        ledger
            .append("d", ContextKind::ToolOutput, 8, "d", false)
            .unwrap();
        let before_ids = ["a", "b", "c", "d"];

        let report = ledger.compact();
        assert_eq!(report.dropped_ids, vec!["b".to_string(), "d".to_string()]);
        assert_eq!(
            report.preserved_pinned,
            vec!["a".to_string(), "c".to_string()]
        );
        let dropped: BTreeSet<&str> = report.dropped_ids.iter().map(String::as_str).collect();
        let kept: BTreeSet<&str> = report.preserved_pinned.iter().map(String::as_str).collect();
        assert!(dropped.is_disjoint(&kept));
        let union: BTreeSet<&str> = dropped.union(&kept).copied().collect();
        assert_eq!(union, before_ids.iter().copied().collect::<BTreeSet<_>>());
        assert_eq!(report.tokens_before, 15);
        assert_eq!(report.tokens_after, 5);
    }

    #[test]
    fn append_over_budget_is_resource_exhausted_and_state_unchanged() {
        let mut ledger = ContextLedger::new(10).unwrap();
        ledger
            .append("a", ContextKind::Task, 6, "six units", false)
            .unwrap();
        let snapshot = ledger.clone();

        assert_eq!(
            ledger.append("b", ContextKind::Observation, 5, "five units", true),
            Err(EngineError::ResourceExhausted)
        );
        assert_eq!(ledger, snapshot);
        assert_eq!(ledger.used_tokens(), 6);
        assert_eq!(ledger.len(), 1);

        // Exact fill is allowed, after which even one more unit is rejected.
        ledger
            .append("fit", ContextKind::Memory, 4, "fills to ten", false)
            .unwrap();
        assert_eq!(ledger.used_tokens(), 10);
        assert_eq!(
            ledger.append("b", ContextKind::Observation, 1, "one unit", false),
            Err(EngineError::ResourceExhausted)
        );
    }

    #[test]
    fn append_check_order_rejects_invalid_inputs() {
        let mut ledger = ContextLedger::new(10).unwrap();
        let snapshot = ledger.clone();

        // 1. blank id wins even when everything else is also invalid.
        assert_eq!(
            ledger.append("   ", ContextKind::Task, 0, "", false),
            Err(EngineError::InvalidPrecondition)
        );
        // 2. blank content.
        assert_eq!(
            ledger.append("id", ContextKind::Task, 5, " \t ", false),
            Err(EngineError::InvalidPrecondition)
        );
        // 3. zero tokens.
        assert_eq!(
            ledger.append("id", ContextKind::Task, 0, "content", false),
            Err(EngineError::InvalidPrecondition)
        );
        // 4. conflict beats budget exhaustion.
        ledger
            .append("dup", ContextKind::Task, 10, "content", false)
            .unwrap();
        let full = ledger.clone();
        assert_eq!(
            ledger.append("dup", ContextKind::Task, 1, "more", false),
            Err(EngineError::Conflict)
        );
        assert_eq!(ledger, full);
        assert_eq!(ledger.len(), 1);
        assert_eq!(snapshot.len(), 0);
    }

    #[test]
    fn duplicate_live_id_is_conflict_without_mutation() {
        let mut ledger = ContextLedger::new(20).unwrap();
        ledger
            .append("same", ContextKind::Task, 3, "first", false)
            .unwrap();
        let snapshot = ledger.clone();
        assert_eq!(
            ledger.append("same", ContextKind::Memory, 1, "second", true),
            Err(EngineError::Conflict)
        );
        assert_eq!(ledger, snapshot);
    }

    #[test]
    fn pin_and_unpin_are_idempotent_and_reject_unknown_ids() {
        let mut ledger = ContextLedger::new(20).unwrap();
        ledger
            .append("x", ContextKind::System, 2, "x content", false)
            .unwrap();

        assert_eq!(ledger.pin("missing"), Err(EngineError::InvalidPrecondition));
        assert_eq!(ledger.pin(""), Err(EngineError::InvalidPrecondition));
        assert_eq!(
            ledger.unpin("missing"),
            Err(EngineError::InvalidPrecondition)
        );

        ledger.pin("x").unwrap();
        ledger.pin("x").unwrap();
        assert!(ledger.items()[0].pinned());
        assert_eq!(ledger.used_tokens(), 2);

        ledger.unpin("x").unwrap();
        ledger.unpin("x").unwrap();
        assert!(!ledger.items()[0].pinned());
        assert_eq!(ledger.len(), 1);
    }

    #[test]
    fn checked_add_overflow_is_resource_exhausted() {
        let mut ledger = ContextLedger::new(usize::MAX).unwrap();
        ledger
            .append(
                "huge",
                ContextKind::Memory,
                usize::MAX - 1,
                "almost max",
                false,
            )
            .unwrap();
        assert_eq!(ledger.used_tokens(), usize::MAX - 1);
        let snapshot = ledger.clone();
        assert_eq!(
            ledger.append("overflow", ContextKind::Task, 2, "two more", false),
            Err(EngineError::ResourceExhausted)
        );
        assert_eq!(ledger, snapshot);
    }
}
