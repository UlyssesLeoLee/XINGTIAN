//! Controlled in-process clock / lease / fencing fixture (ADR-DD-008 evidence gap at P1).
//!
//! This module is a **controlled in-process fixture only**. It is NOT a browser, DOM or JS
//! engine, NOT an OS sandbox, NOT a network, IPC or persistence component. It performs no
//! I/O, spawns no threads, reads no real clock, uses no randomness and touches no filesystem:
//! every notion of time comes from a caller-owned [`LeaseClock`]. Passing these tests is an
//! internal model check and is **not** a compatibility or security acceptance result.
//!
//! # Model
//!
//! * [`LeaseClock`] carries a `boot_id` and a monotonic millisecond counter `now_ms`. Time
//!   only moves forward via [`LeaseClock::advance`]. A *clock rollback* is modelled by a
//!   `LeaseClock` with the **same** `boot_id` reporting an earlier `now_ms` (for example a
//!   freshly constructed clock starting at a lower tick); a *reboot* is modelled by a clock
//!   with a **different** `boot_id`.
//! * [`Lease`] is an immutable snapshot value. Its `epoch` field is the fencing token; it is
//!   issued by [`LeaseManager`], strictly increasing (by exactly 1 per issue or renew) across
//!   the lifetime of one manager, and never reused or rolled back, even when leases expire,
//!   are revoked, or live in an older boot.
//! * [`LeaseManager`] owns the leases it issued. Lease identifiers are sequential
//!   (`lease-1`, `lease-2`, ...) and never reused. Several leases with different holders may
//!   be active at the same time. Revocation is tracked by the manager (the [`Lease`] value
//!   shape is intentionally the plain six-field record).
//! * Holder strings are compared by exact byte equality; no trimming or case folding is
//!   applied to valid holders, but a holder that is empty or whitespace-only is rejected at
//!   `issue`/`renew` time.
//!
//! # Fixed check order (fail-closed)
//!
//! [`LeaseManager::authorize_write`]:
//!
//! 1. unknown `lease_id` → [`EngineError::InvalidPrecondition`]
//! 2. `lease.boot_id != clock.boot_id` → [`EngineError::Expired`]
//! 3. clock rollback (`clock.now_ms < lease.issued_ms`) → [`EngineError::InvalidPrecondition`]
//! 4. expired (`clock.now_ms >= lease.expires_ms`, boundary inclusive) → [`EngineError::Expired`]
//! 5. revoked → [`EngineError::StaleLease`]
//! 6. `holder` mismatch → [`EngineError::Unauthorized`]
//! 7. `epoch != lease.epoch` → [`EngineError::StaleLease`]
//!
//! [`LeaseManager::renew`]:
//!
//! 1. unknown `lease_id` → [`EngineError::InvalidPrecondition`]
//! 2. `ttl_ms == 0` or blank `holder` → [`EngineError::InvalidPrecondition`]
//! 3. `lease.boot_id != clock.boot_id` → [`EngineError::Expired`]
//! 4. clock rollback (`clock.now_ms < lease.issued_ms`) → [`EngineError::InvalidPrecondition`]
//! 5. expired (`clock.now_ms >= lease.expires_ms`, boundary inclusive) → [`EngineError::Expired`]
//! 6. revoked → [`EngineError::StaleLease`]
//! 7. `holder` mismatch → [`EngineError::Unauthorized`]
//! 8. `clock.now_ms + ttl_ms` overflow → [`EngineError::InvalidPrecondition`]
//!    (the lease and the epoch counter are left untouched on every failure)
//!
//! Because the holder check precedes the epoch check, a non-holder presenting any epoch
//! (current or stale) is rejected as `Unauthorized`, while the current holder presenting a
//! stale epoch is rejected as `StaleLease`; both are fenced. `renew` never rewrites `holder`,
//! so a non-holder cannot take over a lease. An unknown lease always fails first with
//! `InvalidPrecondition`, and expiry dominates revocation, which in turn dominates holder
//! and epoch checks.
//!
//! # Semantics and boundaries
//!
//! * Expiry is a half-open window `[issued_ms, expires_ms)`: `now_ms == expires_ms` is expired.
//! * A lease from another boot is always `Expired`, even if the new clock reports a smaller
//!   tick or a tick that would otherwise be inside the window.
//! * A clock that reads earlier than the lease's last issuance/renewal time is rejected as
//!   `InvalidPrecondition` (fail-closed, never treated as valid).
//! * `renew` keeps the same `lease_id`, sets `issued_ms = clock.now_ms`,
//!   `expires_ms = clock.now_ms + ttl_ms` and increments `epoch` by 1.
//! * `revoke` on an unknown lease is `InvalidPrecondition`; repeating `revoke` on an already
//!   revoked lease is idempotent and returns `Ok(())`.
//! * [`LeaseClock::advance`] overflow returns [`EngineError::ResourceExhausted`] and leaves
//!   the clock unchanged. Overflow of `expires_ms` in `issue`/`renew` returns
//!   `InvalidPrecondition`. Overflow of the manager's internal counters returns
//!   `ResourceExhausted` (only reachable after `u64::MAX` issuances).
//! * [`LeaseManager::active`] counts leases that are boot-compatible, not revoked, and whose
//!   window contains `clock.now_ms` (`issued_ms <= now_ms < expires_ms`). Leases whose
//!   `issued_ms` is ahead of the supplied clock (rollback) are not active.
use std::collections::{BTreeMap, BTreeSet};

use crate::{EngineError, EngineResult};

/// Deterministic in-process clock scoped to one boot identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeaseClock {
    boot_id: String,
    now_ms: u64,
}

impl LeaseClock {
    /// Creates a clock for `boot_id` starting at `start_ms`.
    /// Empty or whitespace-only `boot_id` is `InvalidPrecondition`.
    pub fn new(boot_id: &str, start_ms: u64) -> EngineResult<Self> {
        if boot_id.trim().is_empty() {
            return Err(EngineError::InvalidPrecondition);
        }
        Ok(Self {
            boot_id: boot_id.to_string(),
            now_ms: start_ms,
        })
    }

    /// Advances the clock by `delta_ms`. Overflow is `ResourceExhausted` and leaves the
    /// clock unchanged.
    pub fn advance(&mut self, delta_ms: u64) -> EngineResult<()> {
        self.now_ms = self
            .now_ms
            .checked_add(delta_ms)
            .ok_or(EngineError::ResourceExhausted)?;
        Ok(())
    }

    /// Current monotonic millisecond reading.
    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Boot identity this clock belongs to.
    pub fn boot_id(&self) -> &str {
        &self.boot_id
    }
}

/// A lease record. `epoch` is the fencing token and is globally monotonic per manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub lease_id: String,
    pub holder: String,
    pub epoch: u64,
    pub issued_ms: u64,
    pub expires_ms: u64,
    pub boot_id: String,
}

/// In-process lease manager with fencing epochs. See module docs for the fixed check order.
#[derive(Clone, Debug)]
pub struct LeaseManager {
    leases: BTreeMap<String, Lease>,
    revoked: BTreeSet<String>,
    next_id: u64,
    next_epoch: u64,
}

impl LeaseManager {
    /// Creates an empty manager. Lease ids start at `lease-1`; epochs start at 1.
    pub fn new() -> Self {
        Self {
            leases: BTreeMap::new(),
            revoked: BTreeSet::new(),
            next_id: 0,
            next_epoch: 0,
        }
    }

    /// Issues a new lease to `holder` valid for `ttl_ms` from `clock.now_ms()`.
    ///
    /// Blank `holder` or `ttl_ms == 0` is `InvalidPrecondition`; `expires_ms` overflow is
    /// `InvalidPrecondition`. The lease id and epoch are consumed only on success.
    pub fn issue(&mut self, holder: &str, ttl_ms: u64, clock: &LeaseClock) -> EngineResult<Lease> {
        if holder.trim().is_empty() || ttl_ms == 0 {
            return Err(EngineError::InvalidPrecondition);
        }
        let expires_ms = clock
            .now_ms()
            .checked_add(ttl_ms)
            .ok_or(EngineError::InvalidPrecondition)?;
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or(EngineError::ResourceExhausted)?;
        let next_epoch = self
            .next_epoch
            .checked_add(1)
            .ok_or(EngineError::ResourceExhausted)?;
        self.next_id = next_id;
        self.next_epoch = next_epoch;
        let lease = Lease {
            lease_id: format!("lease-{next_id}"),
            holder: holder.to_string(),
            epoch: next_epoch,
            issued_ms: clock.now_ms(),
            expires_ms,
            boot_id: clock.boot_id().to_string(),
        };
        self.leases.insert(lease.lease_id.clone(), lease.clone());
        Ok(lease)
    }

    /// Renews an existing, non-expired, non-revoked lease held by `holder`.
    ///
    /// Keeps `lease_id`, updates `issued_ms` to `clock.now_ms()`, sets
    /// `expires_ms = clock.now_ms() + ttl_ms`, and increments `epoch` by 1. The recorded
    /// `holder` must equal `holder` and is never rewritten. Any failure leaves the lease and
    /// the epoch counter unchanged.
    pub fn renew(
        &mut self,
        lease_id: &str,
        holder: &str,
        ttl_ms: u64,
        clock: &LeaseClock,
    ) -> EngineResult<Lease> {
        {
            let lease = self
                .leases
                .get(lease_id)
                .ok_or(EngineError::InvalidPrecondition)?;
            if ttl_ms == 0 || holder.trim().is_empty() {
                return Err(EngineError::InvalidPrecondition);
            }
            if lease.boot_id != clock.boot_id() {
                return Err(EngineError::Expired);
            }
            if clock.now_ms() < lease.issued_ms {
                return Err(EngineError::InvalidPrecondition);
            }
            if clock.now_ms() >= lease.expires_ms {
                return Err(EngineError::Expired);
            }
            if self.revoked.contains(lease_id) {
                return Err(EngineError::StaleLease);
            }
            if lease.holder != holder {
                return Err(EngineError::Unauthorized);
            }
        }
        let expires_ms = clock
            .now_ms()
            .checked_add(ttl_ms)
            .ok_or(EngineError::InvalidPrecondition)?;
        let next_epoch = self
            .next_epoch
            .checked_add(1)
            .ok_or(EngineError::ResourceExhausted)?;
        self.next_epoch = next_epoch;
        let lease = self
            .leases
            .get_mut(lease_id)
            .ok_or(EngineError::InvalidPrecondition)?;
        lease.epoch = next_epoch;
        lease.issued_ms = clock.now_ms();
        lease.expires_ms = expires_ms;
        Ok(lease.clone())
    }

    /// Revokes a lease. Unknown `lease_id` is `InvalidPrecondition`; revoking an already
    /// revoked lease is idempotent and returns `Ok(())`. Revocation never rewinds epochs.
    pub fn revoke(&mut self, lease_id: &str) -> EngineResult<()> {
        if !self.leases.contains_key(lease_id) {
            return Err(EngineError::InvalidPrecondition);
        }
        self.revoked.insert(lease_id.to_string());
        Ok(())
    }

    /// Fencing write check. See module docs for the fixed check order.
    pub fn authorize_write(
        &self,
        lease_id: &str,
        holder: &str,
        epoch: u64,
        clock: &LeaseClock,
    ) -> EngineResult<()> {
        let lease = self
            .leases
            .get(lease_id)
            .ok_or(EngineError::InvalidPrecondition)?;
        if lease.boot_id != clock.boot_id() {
            return Err(EngineError::Expired);
        }
        if clock.now_ms() < lease.issued_ms {
            return Err(EngineError::InvalidPrecondition);
        }
        if clock.now_ms() >= lease.expires_ms {
            return Err(EngineError::Expired);
        }
        if self.revoked.contains(lease_id) {
            return Err(EngineError::StaleLease);
        }
        if lease.holder != holder {
            return Err(EngineError::Unauthorized);
        }
        if epoch != lease.epoch {
            return Err(EngineError::StaleLease);
        }
        Ok(())
    }

    /// Returns the current record for `lease_id`, if it was ever issued here.
    pub fn get(&self, lease_id: &str) -> Option<&Lease> {
        self.leases.get(lease_id)
    }

    /// Counts leases that are boot-compatible, not revoked, and satisfy
    /// `issued_ms <= clock.now_ms() < expires_ms`.
    pub fn active(&self, clock: &LeaseClock) -> usize {
        self.leases
            .values()
            .filter(|lease| {
                lease.boot_id == clock.boot_id()
                    && !self.revoked.contains(&lease.lease_id)
                    && clock.now_ms() >= lease.issued_ms
                    && clock.now_ms() < lease.expires_ms
            })
            .count()
    }
}

impl Default for LeaseManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_rejects_blank_boot_and_advance_overflow() {
        assert_eq!(
            LeaseClock::new("", 0),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            LeaseClock::new("   \t", 0),
            Err(EngineError::InvalidPrecondition)
        );
        let mut clock = LeaseClock::new("boot-a", u64::MAX - 10).unwrap();
        assert_eq!(clock.boot_id(), "boot-a");
        clock.advance(10).unwrap();
        assert_eq!(clock.now_ms(), u64::MAX);
        assert_eq!(clock.advance(1), Err(EngineError::ResourceExhausted));
        assert_eq!(clock.now_ms(), u64::MAX);
        assert_eq!(clock.advance(0), Ok(()));
    }

    #[test]
    fn active_counts_multiple_leases_revocation_and_boundary() {
        let clock = &mut LeaseClock::new("boot-a", 1_000).unwrap();
        let mut manager = LeaseManager::default();
        let a = manager.issue("holder-a", 100, clock).unwrap();
        let b = manager.issue("holder-b", 300, clock).unwrap();
        assert_eq!(a.lease_id, "lease-1");
        assert_eq!(b.lease_id, "lease-2");
        assert_eq!(a.epoch, 1);
        assert_eq!(b.epoch, 2);
        assert_eq!(manager.active(clock), 2);

        manager.revoke(&b.lease_id).unwrap();
        assert_eq!(manager.active(clock), 1);

        clock.advance(99).unwrap();
        assert_eq!(manager.active(clock), 1);
        // Boundary: now == expires_ms is expired, not active.
        clock.advance(1).unwrap();
        assert_eq!(manager.active(clock), 0);
        assert_eq!(
            manager.authorize_write(&a.lease_id, "holder-a", a.epoch, clock),
            Err(EngineError::Expired)
        );

        // A clock for another boot sees nothing as active.
        let other_boot = LeaseClock::new("boot-b", 1_000).unwrap();
        assert_eq!(manager.active(&other_boot), 0);
        // A rolled-back clock (issued_ms ahead of now) sees nothing as active.
        let rolled_back = LeaseClock::new("boot-a", 999).unwrap();
        assert_eq!(manager.active(&rolled_back), 0);
    }

    #[test]
    fn revoke_is_idempotent_and_unknown_is_rejected() {
        let clock = LeaseClock::new("boot-a", 0).unwrap();
        let mut manager = LeaseManager::new();
        assert_eq!(
            manager.revoke("lease-404"),
            Err(EngineError::InvalidPrecondition)
        );
        let lease = manager.issue("holder-a", 50, &clock).unwrap();
        assert_eq!(manager.active(&clock), 1);
        assert_eq!(manager.revoke(&lease.lease_id), Ok(()));
        assert_eq!(manager.active(&clock), 0);
        assert_eq!(manager.revoke(&lease.lease_id), Ok(()));
        assert_eq!(manager.revoke(&lease.lease_id), Ok(()));
        assert_eq!(
            manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &clock),
            Err(EngineError::StaleLease)
        );
        assert_eq!(
            manager.renew(&lease.lease_id, "holder-a", 50, &clock),
            Err(EngineError::StaleLease)
        );
        // Revocation does not rewind or reuse epochs.
        let next = manager.issue("holder-a", 50, &clock).unwrap();
        assert_eq!(next.lease_id, "lease-2");
        assert_eq!(next.epoch, lease.epoch + 1);
    }

    #[test]
    fn issue_and_renew_reject_invalid_inputs_and_expires_overflow() {
        let clock = &mut LeaseClock::new("boot-a", u64::MAX - 5).unwrap();
        let mut manager = LeaseManager::new();
        assert_eq!(
            manager.issue("holder-a", 0, clock),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            manager.issue("  ", 10, clock),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            manager.issue("holder-a", 10, clock),
            Err(EngineError::InvalidPrecondition)
        );
        // Failed issues consume neither lease ids nor epochs.
        let lease = manager.issue("holder-a", 5, clock).unwrap();
        assert_eq!(lease.lease_id, "lease-1");
        assert_eq!(lease.epoch, 1);
        assert_eq!(lease.expires_ms, u64::MAX);
        assert_eq!(manager.get("lease-1"), Some(&lease));
        assert_eq!(manager.get("lease-2"), None);

        // Renew input validation and expiry boundaries.
        assert_eq!(
            manager.renew("lease-1", "holder-a", 0, clock),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            manager.renew("lease-1", " \t", 5, clock),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(
            manager.renew("missing", "holder-a", 5, clock),
            Err(EngineError::InvalidPrecondition)
        );
        // Issue at the very top of the range: ttl must stay within u64.
        let top_clock = LeaseClock::new("boot-a", u64::MAX).unwrap();
        assert_eq!(
            manager.issue("holder-a", 1, &top_clock),
            Err(EngineError::InvalidPrecondition)
        );
        // here now == u64::MAX - 5 < expires_ms == u64::MAX.
        clock.advance(4).unwrap(); // now = u64::MAX - 1
        assert_eq!(
            manager
                .renew("lease-1", "holder-a", 1, clock)
                .unwrap()
                .expires_ms,
            u64::MAX
        );
        let renewed = manager.get("lease-1").unwrap();
        assert_eq!(renewed.epoch, 2);
        assert_eq!(renewed.issued_ms, u64::MAX - 1);
        assert_eq!(
            manager.renew("lease-1", "holder-a", 2, clock),
            Err(EngineError::InvalidPrecondition)
        );
        assert_eq!(manager.get("lease-1").unwrap().epoch, 2);
        clock.advance(1).unwrap(); // now == u64::MAX == expires_ms
        assert_eq!(
            manager.renew("lease-1", "holder-a", 1, clock),
            Err(EngineError::Expired)
        );
        assert_eq!(
            manager.authorize_write("lease-1", "holder-a", 2, clock),
            Err(EngineError::Expired)
        );
        assert_eq!(manager.get("lease-1").unwrap().epoch, 2);
    }

    #[test]
    fn ids_and_epochs_are_never_reused_and_increment_by_one() {
        let clock = &mut LeaseClock::new("boot-a", 0).unwrap();
        let mut manager = LeaseManager::new();
        let first = manager.issue("holder-a", 10, clock).unwrap();
        let second = manager.issue("holder-b", 10, clock).unwrap();
        clock.advance(10).unwrap();
        assert_eq!(manager.active(clock), 0);
        clock.advance(10).unwrap();
        let third = manager.issue("holder-a", 10, clock).unwrap();
        manager.revoke(&second.lease_id).unwrap();
        let renewed = manager
            .renew(&third.lease_id, "holder-a", 10, clock)
            .unwrap();

        assert_eq!(
            [first.lease_id, second.lease_id, third.lease_id.clone()],
            [
                "lease-1".to_string(),
                "lease-2".to_string(),
                "lease-3".to_string()
            ]
        );
        assert_eq!(renewed.lease_id, "lease-3");
        assert_eq!(
            [first.epoch, second.epoch, third.epoch, renewed.epoch],
            [1, 2, 3, 4]
        );
    }
}
