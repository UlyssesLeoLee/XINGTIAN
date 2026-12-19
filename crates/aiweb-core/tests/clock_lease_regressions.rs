//! Red regressions for WP P2-03: deterministic in-process clock / lease / fencing fixture.
//! Controlled in-process fixture only: NOT a browser/DOM/JS engine, NOT an OS sandbox,
//! network or persistence component, and NOT a compatibility or security acceptance result.
//! No real clocks, threads, randomness, network or filesystem are used.
use aiweb_core::clock_lease::{LeaseClock, LeaseManager};
use aiweb_core::EngineError;

fn mk_clock(boot_id: &str, start_ms: u64) -> LeaseClock {
    LeaseClock::new(boot_id, start_ms).expect("valid boot id")
}

#[test]
fn red_p2_03_expired_lease_rejected_at_boundary() {
    let mut clock = mk_clock("boot-a", 1_000);
    let mut manager = LeaseManager::new();
    let lease = manager.issue("holder-a", 100, &clock).unwrap();
    assert_eq!(lease.issued_ms, 1_000);
    assert_eq!(lease.expires_ms, 1_100);

    // Last millisecond inside the half-open window [issued_ms, expires_ms).
    clock.advance(99).unwrap();
    assert_eq!(clock.now_ms(), 1_099);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &clock),
        Ok(())
    );
    assert_eq!(manager.active(&clock), 1);

    // now == expires_ms is expired: boundary is inclusive on the rejecting side.
    clock.advance(1).unwrap();
    assert_eq!(clock.now_ms(), 1_100);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &clock),
        Err(EngineError::Expired)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-a", 100, &clock),
        Err(EngineError::Expired)
    );
    assert_eq!(manager.active(&clock), 0);
    assert_eq!(manager.get(&lease.lease_id).unwrap().epoch, 1);

    // Further advance stays expired.
    clock.advance(1).unwrap();
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &clock),
        Err(EngineError::Expired)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-a", 100, &clock),
        Err(EngineError::Expired)
    );
}

#[test]
fn red_p2_03_stale_epoch_fenced_after_renew() {
    let mut clock = mk_clock("boot-a", 1_000);
    let mut manager = LeaseManager::new();
    let first = manager.issue("holder-a", 100, &clock).unwrap();
    assert_eq!(first.epoch, 1);

    clock.advance(50).unwrap();
    let second = manager
        .renew(&first.lease_id, "holder-a", 100, &clock)
        .unwrap();
    assert_eq!(second.lease_id, first.lease_id);
    assert_eq!(second.epoch, 2);
    assert_eq!(second.issued_ms, 1_050);
    assert_eq!(second.expires_ms, 1_150);
    assert_eq!(second.boot_id, "boot-a");
    assert_eq!(second.holder, "holder-a");

    // The renewed window extends past the original expiry.
    clock.advance(70).unwrap(); // now = 1_120 > original expires_ms (1_100)
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-a", 2, &clock),
        Ok(())
    );
    // The old epoch is fenced even though the holder string still matches.
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-a", 1, &clock),
        Err(EngineError::StaleLease)
    );

    // A second renew bumps the epoch again; both prior epochs stay rejected.
    clock.advance(10).unwrap(); // now = 1_130
    let third = manager
        .renew(&first.lease_id, "holder-a", 100, &clock)
        .unwrap();
    assert_eq!(third.epoch, 3);
    assert_eq!(third.issued_ms, 1_130);
    assert_eq!(third.expires_ms, 1_230);
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-a", 1, &clock),
        Err(EngineError::StaleLease)
    );
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-a", 2, &clock),
        Err(EngineError::StaleLease)
    );
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-a", 3, &clock),
        Ok(())
    );
    // A future epoch is not accepted either.
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-a", 4, &clock),
        Err(EngineError::StaleLease)
    );

    // A non-holder cannot take over the lease: renew is Unauthorized (holder is checked
    // before any epoch bump), and the holder field is never rewritten by renew.
    clock.advance(10).unwrap(); // now = 1_140
    assert_eq!(
        manager.renew(&first.lease_id, "holder-b", 100, &clock),
        Err(EngineError::Unauthorized)
    );
    let still_a = manager.get(&first.lease_id).unwrap();
    assert_eq!(still_a.holder, "holder-a");
    assert_eq!(still_a.epoch, 3);
    assert_eq!(still_a.issued_ms, 1_130);
    assert_eq!(still_a.expires_ms, 1_230);
    // The non-holder is also rejected for writes with the current and stale epochs.
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-b", 3, &clock),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-b", 2, &clock),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        manager.authorize_write(&first.lease_id, "holder-a", 3, &clock),
        Ok(())
    );
}

#[test]
fn red_p2_03_revoked_lease_cannot_write_or_renew() {
    let mut clock = mk_clock("boot-a", 500);
    let mut manager = LeaseManager::new();
    let lease = manager.issue("holder-a", 1_000, &clock).unwrap();
    assert_eq!(manager.active(&clock), 1);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &clock),
        Ok(())
    );

    manager.revoke(&lease.lease_id).unwrap();
    assert_eq!(manager.active(&clock), 0);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &clock),
        Err(EngineError::StaleLease)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-a", 1_000, &clock),
        Err(EngineError::StaleLease)
    );
    assert_eq!(manager.get(&lease.lease_id).unwrap().epoch, lease.epoch);

    // Repeated revoke is idempotent; unknown leases are invalid preconditions.
    assert_eq!(manager.revoke(&lease.lease_id), Ok(()));
    assert_eq!(
        manager.revoke("lease-999"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.renew("lease-999", "holder-a", 10, &clock),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.authorize_write("lease-999", "holder-a", 1, &clock),
        Err(EngineError::InvalidPrecondition)
    );

    // Revocation does not rewind epochs: the next issue gets a strictly higher epoch.
    let next = manager.issue("holder-a", 100, &clock).unwrap();
    assert_eq!(next.lease_id, "lease-2");
    assert_eq!(next.epoch, lease.epoch + 1);
    assert_eq!(
        manager.authorize_write(&next.lease_id, "holder-a", next.epoch, &clock),
        Ok(())
    );
    // The revoked lease stays revoked even if the caller advances time.
    clock.advance(10).unwrap();
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &clock),
        Err(EngineError::StaleLease)
    );
}

#[test]
fn red_p2_03_cross_boot_lease_invalid() {
    let mut old_clock = mk_clock("boot-old", 5_000);
    let mut manager = LeaseManager::new();
    let lease = manager.issue("holder-a", 10_000, &old_clock).unwrap();
    assert_eq!(lease.boot_id, "boot-old");
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &old_clock),
        Ok(())
    );

    // New boot reports a much smaller tick: still Expired, not "valid because tick is small".
    let new_clock = mk_clock("boot-new", 1);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &new_clock),
        Err(EngineError::Expired)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-a", 10_000, &new_clock),
        Err(EngineError::Expired)
    );
    assert_eq!(manager.active(&new_clock), 0);

    // A larger tick on the new boot is equally invalid.
    let later_new_clock = mk_clock("boot-new", 50_000);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &later_new_clock),
        Err(EngineError::Expired)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-a", 10_000, &later_new_clock),
        Err(EngineError::Expired)
    );
    assert_eq!(manager.active(&later_new_clock), 0);

    // Leases issued on the new boot carry the new boot id and higher epochs (no reuse).
    old_clock.advance(1).unwrap();
    let fresh = manager.issue("holder-a", 100, &later_new_clock).unwrap();
    assert_eq!(fresh.boot_id, "boot-new");
    assert_eq!(fresh.lease_id, "lease-2");
    assert!(fresh.epoch > lease.epoch);
    assert_eq!(
        manager.authorize_write(&fresh.lease_id, "holder-a", fresh.epoch, &later_new_clock),
        Ok(())
    );
    // The old-boot lease is still rejected from the new boot, and the new lease is rejected
    // from the old boot.
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &later_new_clock),
        Err(EngineError::Expired)
    );
    assert_eq!(
        manager.authorize_write(&fresh.lease_id, "holder-a", fresh.epoch, &old_clock),
        Err(EngineError::Expired)
    );
    // active() is evaluated against the supplied clock's boot: the old lease is still
    // active for its own boot's clock, but the boot-new lease is not counted there.
    assert_eq!(manager.active(&later_new_clock), 1);
    assert_eq!(manager.active(&old_clock), 1);
}

#[test]
fn red_p2_03_clock_rollback_rejected() {
    let mut clock = mk_clock("boot-a", 1_000);
    let mut manager = LeaseManager::new();
    let lease = manager.issue("holder-a", 100, &clock).unwrap();
    assert_eq!(lease.issued_ms, 1_000);
    assert_eq!(lease.expires_ms, 1_100);

    clock.advance(50).unwrap(); // now = 1_050
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &clock),
        Ok(())
    );

    // Same boot id, but the clock now reports an earlier tick than issued_ms.
    let rolled_back = mk_clock("boot-a", 900);
    assert!(rolled_back.now_ms() < lease.issued_ms);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &rolled_back),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-a", 100, &rolled_back),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(manager.active(&rolled_back), 0);
    // One millisecond before the issuance is still a rollback.
    let just_before = mk_clock("boot-a", 999);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &just_before),
        Err(EngineError::InvalidPrecondition)
    );
    // At exactly issued_ms the clock is not rolled back.
    let exactly_issued = mk_clock("boot-a", 1_000);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &exactly_issued),
        Ok(())
    );

    // After renew, issued_ms moves forward; a tick between the old and new issued_ms is now
    // a rollback even though it is still before expires_ms.
    clock.advance(10).unwrap(); // now = 1_060
    let renewed = manager
        .renew(&lease.lease_id, "holder-a", 100, &clock)
        .unwrap();
    assert_eq!(renewed.issued_ms, 1_060);
    assert_eq!(renewed.expires_ms, 1_160);
    assert_eq!(renewed.epoch, 2);
    let between = mk_clock("boot-a", 1_055);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", renewed.epoch, &between),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-a", 100, &between),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(manager.get(&lease.lease_id).unwrap().epoch, 2);
    assert_eq!(manager.get(&lease.lease_id).unwrap().expires_ms, 1_160);

    // The original clock is unaffected by the rejected rollback attempts.
    assert_eq!(clock.now_ms(), 1_060);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", renewed.epoch, &clock),
        Ok(())
    );
}

#[test]
fn red_p2_03_non_holder_unauthorized_and_epoch_monotonic() {
    let mut clock = mk_clock("boot-a", 100);
    let mut manager = LeaseManager::default();
    let a = manager.issue("holder-a", 500, &clock).unwrap();
    let b = manager.issue("holder-b", 500, &clock).unwrap();
    assert_eq!(manager.active(&clock), 2);
    assert_ne!(a.lease_id, b.lease_id);
    assert!(b.epoch > a.epoch);

    // Non-holder cannot write, even with the correct epoch.
    assert_eq!(
        manager.authorize_write(&a.lease_id, "holder-b", a.epoch, &clock),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        manager.authorize_write(&a.lease_id, "holder-b", b.epoch, &clock),
        Err(EngineError::Unauthorized)
    );
    // Holder strings are exact; no trimming or case folding.
    assert_eq!(
        manager.authorize_write(&a.lease_id, " holder-a", a.epoch, &clock),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        manager.authorize_write(&a.lease_id, "HOLDER-A", a.epoch, &clock),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        manager.authorize_write(&a.lease_id, "", a.epoch, &clock),
        Err(EngineError::Unauthorized)
    );
    // Non-holder cannot renew.
    assert_eq!(
        manager.renew(&a.lease_id, "holder-b", 500, &clock),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(manager.get(&a.lease_id).unwrap().epoch, a.epoch);

    // Holder string equality is required; the right holder succeeds.
    assert_eq!(
        manager.authorize_write(&a.lease_id, "holder-a", a.epoch, &clock),
        Ok(())
    );

    // Epochs strictly increase by 1 across issues and renews, never reused after expiry,
    // revocation, or failed (unauthorized) renew attempts.
    let mut seen = vec![a.epoch, b.epoch];
    let a2 = manager.renew(&a.lease_id, "holder-a", 500, &clock).unwrap();
    seen.push(a2.epoch);
    clock.advance(500).unwrap(); // both original windows expire exactly at now == expires
    assert_eq!(manager.active(&clock), 0);
    let c = manager.issue("holder-c", 10, &clock).unwrap();
    seen.push(c.epoch);
    manager.revoke(&c.lease_id).unwrap();
    let d = manager.issue("holder-c", 10, &clock).unwrap();
    seen.push(d.epoch);
    let d2 = manager.renew(&d.lease_id, "holder-c", 10, &clock).unwrap();
    seen.push(d2.epoch);
    // A further successful renew continues the sequence: 6 -> 7.
    assert_eq!(
        manager
            .renew(&d.lease_id, "holder-c", 10, &clock)
            .unwrap()
            .epoch,
        d2.epoch + 1
    );
    assert_eq!(seen, vec![1, 2, 3, 4, 5, 6]);
    assert_eq!(manager.get(&a.lease_id).unwrap().epoch, 3);
    assert_eq!(manager.get(&b.lease_id).unwrap().epoch, b.epoch);
}

#[test]
fn red_p2_03_invalid_inputs_rejected() {
    // Blank boot ids are rejected.
    assert_eq!(
        LeaseClock::new("", 0),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        LeaseClock::new("   ", 0),
        Err(EngineError::InvalidPrecondition)
    );

    let clock = mk_clock("boot-a", 100);
    let mut manager = LeaseManager::new();

    // Blank holders and zero TTL are rejected and consume no lease id or epoch.
    assert_eq!(
        manager.issue("", 100, &clock),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.issue(" \t\n", 100, &clock),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.issue("holder-a", 0, &clock),
        Err(EngineError::InvalidPrecondition)
    );
    let first = manager.issue("holder-a", 100, &clock).unwrap();
    assert_eq!(first.lease_id, "lease-1");
    assert_eq!(first.epoch, 1);

    // Unknown lease ids.
    assert_eq!(
        manager.renew("lease-0", "holder-a", 10, &clock),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.revoke("lease-0"),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.authorize_write("lease-0", "holder-a", 1, &clock),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(manager.get("lease-0"), None);

    // Zero TTL and blank holder on renew are rejected without bumping the epoch.
    assert_eq!(
        manager.renew(&first.lease_id, "holder-a", 0, &clock),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.renew(&first.lease_id, "  ", 10, &clock),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(manager.get(&first.lease_id).unwrap().epoch, 1);

    // expires_ms overflow on issue: InvalidPrecondition, nothing recorded.
    let near_max = LeaseClock::new("boot-a", u64::MAX - 5).unwrap();
    assert_eq!(
        manager.issue("holder-a", 6, &near_max),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(manager.get("lease-2"), None);
    let top = manager.issue("holder-a", 5, &near_max).unwrap();
    assert_eq!(top.lease_id, "lease-2");
    assert_eq!(top.epoch, 2);
    assert_eq!(top.expires_ms, u64::MAX);
    assert_eq!(
        manager.authorize_write(&top.lease_id, "holder-a", top.epoch, &near_max),
        Ok(())
    );

    // advance() overflow is ResourceExhausted and leaves the clock unchanged.
    let mut at_max = LeaseClock::new("boot-a", u64::MAX).unwrap();
    assert_eq!(at_max.advance(1), Err(EngineError::ResourceExhausted));
    assert_eq!(at_max.now_ms(), u64::MAX);
    assert_eq!(
        manager.authorize_write(&top.lease_id, "holder-a", top.epoch, &at_max),
        Err(EngineError::Expired)
    );
}

#[test]
fn red_p2_03_check_order_is_fixed_and_fail_closed() {
    let mut clock = mk_clock("boot-a", 1_000);
    let mut manager = LeaseManager::new();
    let lease = manager.issue("holder-a", 100, &clock).unwrap(); // expires 1_100

    // Expiry precedes revocation and holder/epoch checks.
    manager.revoke(&lease.lease_id).unwrap();
    clock.advance(100).unwrap(); // now == 1_100
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-b", 99, &clock),
        Err(EngineError::Expired)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-b", 100, &clock),
        Err(EngineError::Expired)
    );

    // Rollback precedes revocation and holder checks.
    let rolled_back = LeaseClock::new("boot-a", 999).unwrap();
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-b", 99, &rolled_back),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-b", 100, &rolled_back),
        Err(EngineError::InvalidPrecondition)
    );

    // Cross-boot precedes rollback/revocation/holder checks (new boot tick is far in future).
    let other_boot = LeaseClock::new("boot-b", 9_999).unwrap();
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-b", 99, &other_boot),
        Err(EngineError::Expired)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-b", 100, &other_boot),
        Err(EngineError::Expired)
    );
    // Cross-boot precedes rollback even when the new boot tick is tiny.
    let other_boot_small = LeaseClock::new("boot-b", 0).unwrap();
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-a", lease.epoch, &other_boot_small),
        Err(EngineError::Expired)
    );

    // Revocation precedes holder and epoch checks (within a valid window).
    let live_clock = mk_clock("boot-a", 1_050);
    assert_eq!(
        manager.authorize_write(&lease.lease_id, "holder-b", 99, &live_clock),
        Err(EngineError::StaleLease)
    );
    assert_eq!(
        manager.renew(&lease.lease_id, "holder-b", 100, &live_clock),
        Err(EngineError::StaleLease)
    );

    // Holder mismatch precedes epoch check for a live, non-revoked lease.
    let live = manager.issue("holder-a", 100, &live_clock).unwrap();
    assert_eq!(
        manager.authorize_write(&live.lease_id, "holder-b", live.epoch + 7, &live_clock),
        Err(EngineError::Unauthorized)
    );
    assert_eq!(
        manager.renew(&live.lease_id, "holder-b", 0, &live_clock),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        manager.renew(&live.lease_id, "holder-b", 100, &live_clock),
        Err(EngineError::Unauthorized)
    );

    // Full window edge on the new lease: issued 1_050, expires 1_150.
    assert_eq!(live.issued_ms, 1_050);
    assert_eq!(live.expires_ms, 1_150);
    let mut edge = mk_clock("boot-a", 1_149);
    assert_eq!(
        manager.authorize_write(&live.lease_id, "holder-a", live.epoch, &edge),
        Ok(())
    );
    edge.advance(1).unwrap(); // now == 1_150
    assert_eq!(
        manager.authorize_write(&live.lease_id, "holder-a", live.epoch, &edge),
        Err(EngineError::Expired)
    );
    assert_eq!(manager.active(&edge), 0);
    assert_eq!(manager.active(&live_clock), 1);
}
