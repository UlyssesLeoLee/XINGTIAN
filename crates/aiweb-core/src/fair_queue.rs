//! Controlled in-process deterministic fixture for tenant-weighted fair queueing.
//!
//! This module is a **single-threaded semantic model only**. It is NOT a real OS or
//! distributed scheduler, it is NOT wired into [`crate::scheduler`], and it does NOT
//! constitute any performance or fairness benchmark conclusion: AC-03 / NFR-020 remain
//! gated on real benchmark evidence. It exists solely to pin down the intended semantics
//! of weighted fairness, work conservation and anti-starvation ahead of WP-5.01.
//!
//! # Dispatch algorithm (weighted round-robin with integer per-round quotas)
//!
//! * The rotation order is fixed: tenant names sorted lexicographically
//!   ([`BTreeMap`] key order). The order does not change while a round is running.
//! * Every tenant in the rotation owns an integer `quota`. A tenant that enters the
//!   rotation (first enqueue, or re-enqueue after [`WeightedFairQueue::remove_tenant`])
//!   starts with `quota = weight`.
//! * A round is a full pass over the rotation. When no tenant both has pending items
//!   and a positive quota, a new round starts and every tenant in the rotation is
//!   refilled to `quota = weight`.
//! * A cursor walks the rotation cyclically. It selects the first tenant that has
//!   pending items and positive quota, pops the front item (FIFO within a tenant) and
//!   decrements that tenant's quota. The cursor stays on the tenant while it still has
//!   quota and pending items, so a tenant's quota is served as one contiguous block; the
//!   cursor moves on once the quota hits zero or the tenant's queue empties.
//! * Work conservation: empty tenants are skipped and their unused quota is forfeited
//!   for the remainder of the round (it is never idled on). `dequeue` returns `None`
//!   only when no tenant has pending items.
//! * Fairness: while every tenant is continuously non-empty, the output is the
//!   periodic block sequence `A^wA B^wB C^wC ...` in sorted tenant order, so every
//!   consecutive `sum(weights)` dequeues contain exactly `weight_i` items of tenant `i`.
//! * Anti-starvation: between two consecutive dequeues of tenant `i`, at most
//!   `sum(weight_j for j != i)` items of other tenants are dequeued.
//! * Mid-round arrivals (a tenant that was empty or removed earlier and becomes
//!   non-empty again) keep or receive a quota equal to its weight, so they may be
//!   served inside the remainder of the current round. The full-round fairness identity
//!   is therefore stated for tenants that stay non-empty across the whole round; the
//!   anti-starvation bound holds unconditionally.
//! * [`WeightedFairQueue::remove_tenant`] drops the tenant's pending items, forgets its
//!   rotation slot and cursor position, but keeps its configured weight, so the tenant
//!   remains a known tenant and can enqueue again later. The remaining tenants keep
//!   their quotas and are fair with respect to the remaining weights once the next
//!   round starts.

use crate::{EngineError, EngineResult};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Bound;

/// Deterministic weighted fair queue fixture (see module docs for the exact model).
#[derive(Clone, Debug)]
pub struct WeightedFairQueue {
    max_queued: usize,
    weights: BTreeMap<String, u32>,
    queues: BTreeMap<String, VecDeque<String>>,
    quota: BTreeMap<String, u32>,
    present: BTreeSet<String>,
    cursor: Option<String>,
    total: usize,
}

impl WeightedFairQueue {
    /// Build a queue with a global pending-item capacity and a non-empty weight table.
    ///
    /// Rejects (with `InvalidPrecondition`): `max_queued == 0`, an empty `weights`
    /// slice, a blank tenant name, a zero weight, or a duplicate tenant name.
    pub fn new(max_queued: usize, weights: &[(&str, u32)]) -> EngineResult<Self> {
        if max_queued == 0 || weights.is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        let mut table = BTreeMap::new();
        for (tenant, weight) in weights {
            if tenant.trim().is_empty() || *weight == 0 {
                return Err(EngineError::InvalidPrecondition);
            }
            if table.insert((*tenant).to_string(), *weight).is_some() {
                return Err(EngineError::InvalidPrecondition);
            }
        }
        Ok(Self {
            max_queued,
            weights: table,
            queues: BTreeMap::new(),
            quota: BTreeMap::new(),
            present: BTreeSet::new(),
            cursor: None,
            total: 0,
        })
    }

    /// Admit `item` for `tenant`.
    ///
    /// Checks run in this fixed order: unknown tenant -> `Unauthorized`; blank item ->
    /// `InvalidPrecondition`; item id already pending under any tenant -> `Conflict`
    /// (ids that were dequeued or dropped by `remove_tenant` are free again); capacity
    /// reached -> `ResourceExhausted`.
    pub fn enqueue(&mut self, tenant: &str, item: &str) -> EngineResult<()> {
        let weight = *self.weights.get(tenant).ok_or(EngineError::Unauthorized)?;
        if item.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        if self.present.contains(item) {
            return Err(EngineError::Conflict);
        }
        if self.total >= self.max_queued {
            return Err(EngineError::ResourceExhausted);
        }
        if !self.quota.contains_key(tenant) {
            self.quota.insert(tenant.to_string(), weight);
        }
        self.queues
            .entry(tenant.to_string())
            .or_default()
            .push_back(item.to_string());
        self.present.insert(item.to_string());
        self.total += 1;
        if self.cursor.is_none() {
            self.cursor = Some(tenant.to_string());
        }
        Ok(())
    }

    /// Dequeue the next item according to the weighted quota rotation.
    ///
    /// Returns `None` only when every tenant queue is empty.
    pub fn dequeue(&mut self) -> Option<String> {
        if self.total == 0 {
            return None;
        }
        let mut cursor = self.normalize_cursor()?;
        if !self.any_eligible() {
            self.reset_quotas();
        }
        let rotation_len = self.quota.len();
        for _ in 0..rotation_len {
            let quota_left = self.quota.get(&cursor).copied().unwrap_or(0);
            let has_items = self
                .queues
                .get(&cursor)
                .is_some_and(|queue| !queue.is_empty());
            if quota_left > 0 && has_items {
                let item = self.queues.get_mut(&cursor)?.pop_front()?;
                self.present.remove(&item);
                self.total -= 1;
                if let Some(quota) = self.quota.get_mut(&cursor) {
                    *quota -= 1;
                }
                let remaining_quota = self.quota.get(&cursor).copied().unwrap_or(0);
                let now_empty = self
                    .queues
                    .get(&cursor)
                    .is_none_or(|queue| queue.is_empty());
                if remaining_quota == 0 || now_empty {
                    self.cursor = self.next_in_rotation(&cursor);
                } else {
                    self.cursor = Some(cursor);
                }
                return Some(item);
            }
            match self.next_in_rotation(&cursor) {
                Some(next) => cursor = next,
                None => break,
            }
        }
        // Defensive: unreachable while `any_eligible` guarantees a candidate.
        self.cursor = Some(cursor);
        None
    }

    /// Number of items currently pending across all tenants.
    pub fn len(&self) -> usize {
        self.total
    }

    /// Whether no items are pending in any tenant queue.
    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// Number of items currently pending for a known tenant.
    pub fn pending(&self, tenant: &str) -> EngineResult<usize> {
        if !self.weights.contains_key(tenant) {
            return Err(EngineError::Unauthorized);
        }
        Ok(self.queues.get(tenant).map_or(0, VecDeque::len))
    }

    /// Configured weight of a known tenant.
    pub fn weight(&self, tenant: &str) -> EngineResult<u32> {
        self.weights
            .get(tenant)
            .copied()
            .ok_or(EngineError::Unauthorized)
    }

    /// Configured weights in ascending tenant-name order.
    pub fn weights(&self) -> Vec<(String, u32)> {
        self.weights
            .iter()
            .map(|(tenant, weight)| (tenant.clone(), *weight))
            .collect()
    }

    /// Global pending-item capacity passed to [`Self::new`].
    pub fn max_queued(&self) -> usize {
        self.max_queued
    }

    /// Drop every pending item of a known tenant and remove it from the rotation.
    ///
    /// Returns how many pending items were discarded. The tenant stays configured (its
    /// weight is retained) and can enqueue again; while absent from the rotation its
    /// [`Self::pending`] count is zero. Unknown tenant -> `Unauthorized`.
    pub fn remove_tenant(&mut self, tenant: &str) -> EngineResult<usize> {
        if !self.weights.contains_key(tenant) {
            return Err(EngineError::Unauthorized);
        }
        let dropped = match self.queues.remove(tenant) {
            Some(items) => {
                for item in &items {
                    self.present.remove(item);
                }
                items.len()
            }
            None => 0,
        };
        self.total -= dropped;
        if self.quota.remove(tenant).is_some() && self.cursor.as_deref() == Some(tenant) {
            self.cursor = if self.quota.is_empty() {
                None
            } else {
                self.next_in_rotation(tenant)
            };
        }
        Ok(dropped)
    }

    fn any_eligible(&self) -> bool {
        self.quota.iter().any(|(tenant, quota)| {
            *quota > 0 && self.queues.get(tenant).is_some_and(|q| !q.is_empty())
        })
    }

    fn reset_quotas(&mut self) {
        for (tenant, quota) in self.quota.iter_mut() {
            *quota = self.weights.get(tenant).copied().unwrap_or(1);
        }
    }

    fn normalize_cursor(&mut self) -> Option<String> {
        let valid = self
            .cursor
            .as_ref()
            .is_some_and(|cursor| self.quota.contains_key(cursor));
        if !valid {
            self.cursor = self.quota.keys().next().cloned();
        }
        self.cursor.clone()
    }

    fn next_in_rotation(&self, from: &str) -> Option<String> {
        self.quota
            .range((Bound::Excluded(from.to_string()), Bound::Unbounded))
            .next()
            .map(|(tenant, _)| tenant.clone())
            .or_else(|| self.quota.keys().next().cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(max: usize, weights: &[(&str, u32)]) -> WeightedFairQueue {
        WeightedFairQueue::new(max, weights).unwrap()
    }

    #[test]
    fn rejects_invalid_configuration() {
        assert_eq!(
            WeightedFairQueue::new(0, &[("A", 1)]).err(),
            Some(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            WeightedFairQueue::new(4, &[]).err(),
            Some(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            WeightedFairQueue::new(4, &[("", 1)]).err(),
            Some(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            WeightedFairQueue::new(4, &[("  \t", 1)]).err(),
            Some(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            WeightedFairQueue::new(4, &[("A", 0)]).err(),
            Some(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            WeightedFairQueue::new(4, &[("A", 1), ("A", 2)]).err(),
            Some(EngineError::InvalidPrecondition)
        );
        let q = queue(4, &[("A", 1)]);
        assert_eq!(q.max_queued(), 4);
        assert!(q.is_empty());
        assert_eq!(q.len(), 0);
    }

    #[test]
    fn single_tenant_single_item_lifecycle() {
        let mut q = queue(1, &[("only", 2)]);
        assert_eq!(q.dequeue(), None);
        assert_eq!(q.pending("only"), Ok(0));
        assert_eq!(q.enqueue("only", "item-1"), Ok(()));
        assert_eq!(q.len(), 1);
        assert!(!q.is_empty());
        assert_eq!(q.pending("only"), Ok(1));
        assert_eq!(
            q.enqueue("only", "item-2"),
            Err(EngineError::ResourceExhausted)
        );
        assert_eq!(q.dequeue(), Some("item-1".to_string()));
        assert!(q.is_empty());
        assert_eq!(q.dequeue(), None);
        assert!(q.enqueue("only", "item-1").is_ok());
        assert_eq!(q.dequeue(), Some("item-1".to_string()));
    }

    #[test]
    fn single_tenant_drains_fifo_without_gaps() {
        let mut q = queue(8, &[("solo", 3), ("idle", 1)]);
        for i in 0..5 {
            q.enqueue("solo", &format!("s{i}")).unwrap();
        }
        let mut out = Vec::new();
        while let Some(item) = q.dequeue() {
            out.push(item);
        }
        assert_eq!(out, vec!["s0", "s1", "s2", "s3", "s4"]);
        assert_eq!(q.pending("solo"), Ok(0));
        assert_eq!(q.pending("idle"), Ok(0));
    }

    #[test]
    fn unknown_tenant_rejected_everywhere() {
        let mut q = queue(4, &[("A", 1)]);
        assert_eq!(q.enqueue("B", "x"), Err(EngineError::Unauthorized));
        assert_eq!(q.enqueue("a", "x"), Err(EngineError::Unauthorized));
        assert_eq!(q.enqueue(" A", "x"), Err(EngineError::Unauthorized));
        assert_eq!(q.pending("B"), Err(EngineError::Unauthorized));
        assert_eq!(q.remove_tenant("B"), Err(EngineError::Unauthorized));
        assert_eq!(q.weight("B"), Err(EngineError::Unauthorized));
        assert!(q.is_empty());
    }

    #[test]
    fn weight_table_is_sorted_and_queryable() {
        let q = queue(4, &[("zeta", 3), ("alpha", 1), ("mid", 2)]);
        assert_eq!(q.weight("alpha"), Ok(1));
        assert_eq!(q.weight("mid"), Ok(2));
        assert_eq!(q.weight("zeta"), Ok(3));
        assert_eq!(
            q.weights(),
            vec![
                ("alpha".to_string(), 1),
                ("mid".to_string(), 2),
                ("zeta".to_string(), 3),
            ]
        );
    }

    #[test]
    fn blank_item_and_duplicate_item_rules() {
        let mut q = queue(4, &[("A", 1), ("B", 1)]);
        assert_eq!(q.enqueue("A", ""), Err(EngineError::InvalidPrecondition));
        assert_eq!(q.enqueue("A", "   "), Err(EngineError::InvalidPrecondition));
        q.enqueue("A", "id-1").unwrap();
        assert_eq!(q.enqueue("A", "id-1"), Err(EngineError::Conflict));
        assert_eq!(q.enqueue("B", "id-1"), Err(EngineError::Conflict));
        assert_eq!(q.len(), 1);
        assert_eq!(q.dequeue(), Some("id-1".to_string()));
        q.enqueue("B", "id-1").unwrap();
        assert_eq!(q.remove_tenant("B"), Ok(1));
        q.enqueue("A", "id-1").unwrap();
        assert_eq!(q.pending("A"), Ok(1));
    }

    #[test]
    fn quotas_are_proportional_over_a_round() {
        let mut q = queue(16, &[("A", 3), ("B", 1)]);
        for i in 0..8 {
            q.enqueue("A", &format!("a{i}")).unwrap();
            q.enqueue("B", &format!("b{i}")).unwrap();
        }
        let out: Vec<String> = (0..8).map(|_| q.dequeue().unwrap()).collect();
        assert_eq!(out, vec!["a0", "a1", "a2", "b0", "a3", "a4", "a5", "b1"]);
        assert_eq!(q.pending("A"), Ok(2));
        assert_eq!(q.pending("B"), Ok(6));
    }

    #[test]
    fn remove_tenant_of_empty_queue_is_noop_for_others() {
        let mut q = queue(16, &[("A", 2), ("B", 1), ("C", 1)]);
        for i in 0..4 {
            q.enqueue("A", &format!("a{i}")).unwrap();
            q.enqueue("C", &format!("c{i}")).unwrap();
        }
        assert_eq!(q.remove_tenant("B"), Ok(0));
        assert_eq!(q.len(), 8);
        let out: Vec<String> = (0..8).map(|_| q.dequeue().unwrap()).collect();
        assert_eq!(out, vec!["a0", "a1", "c0", "a2", "a3", "c1", "c2", "c3"]);
    }

    #[test]
    fn removed_tenant_can_rejoin_rotation() {
        let mut q = queue(16, &[("A", 1), ("B", 2)]);
        for i in 0..4 {
            q.enqueue("A", &format!("a{i}")).unwrap();
            q.enqueue("B", &format!("b{i}")).unwrap();
        }
        assert_eq!(q.dequeue(), Some("a0".to_string()));
        assert_eq!(q.remove_tenant("A"), Ok(3));
        assert_eq!(q.remove_tenant("A"), Ok(0));
        assert_eq!(q.pending("A"), Ok(0));
        q.enqueue("A", "a-new").unwrap();
        let mut rest = Vec::new();
        while let Some(item) = q.dequeue() {
            rest.push(item);
        }
        assert_eq!(rest, vec!["b0", "b1", "a-new", "b2", "b3"]);
    }
}
