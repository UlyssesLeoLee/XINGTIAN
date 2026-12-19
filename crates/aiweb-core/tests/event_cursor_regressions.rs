//! Implemented deterministic fixture-level red regressions for WP-4.07.
//! Case linkage in docs/Test_Case_Catalog.md; NOT OS/browser/web standard tests.
//! No cross-stream total order; fixture only, no SSE server.
use aiweb_core::event_cursor::Subscription;
use aiweb_core::EngineError;

fn subscription(cap: usize) -> Subscription {
    let mut sub = Subscription::new("tenant-A", "scope-1", 1, 7, cap);
    sub.add_stream("tenant-A", "scope-1", "page").unwrap();
    sub.add_stream("tenant-A", "scope-1", "net").unwrap();
    sub
}

#[test]
fn red_dd_007_multi_stream_resume_watermarks() {
    let mut sub = subscription(8);
    for _ in 0..3 {
        sub.emit("page", "p").unwrap();
    }
    sub.emit("net", "n1").unwrap();
    sub.emit("net", "n2").unwrap();
    sub.ack("page", 1).unwrap();
    let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
    assert_eq!(cursor.watermarks["page"], 1);
    assert_eq!(cursor.watermarks["net"], 0);
    assert_eq!(cursor.barriers["page"], 3);
    assert_eq!(cursor.barriers["net"], 2);
    let replay = sub.resume(&cursor).unwrap();
    assert_eq!(replay.len(), 2);
    assert_eq!(
        replay["page"].iter().map(|e| e.seq).collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert_eq!(
        replay["net"].iter().map(|e| e.seq).collect::<Vec<_>>(),
        vec![1, 2]
    );
}

#[test]
fn red_dd_007_old_cursor_gap_forces_scope_resync() {
    let mut sub = subscription(1);
    let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
    for _ in 0..3 {
        sub.emit("page", "p").unwrap();
    }
    sub.emit("net", "n").unwrap();
    assert_eq!(sub.resume(&cursor), Err(EngineError::EventGap));
    let fresh = sub.full_resync("tenant-A", "scope-1").unwrap();
    assert_ne!(fresh.subscription_id, cursor.subscription_id);
    assert_eq!(fresh.watermarks["page"], 3);
    assert_eq!(fresh.watermarks["net"], 1);
    let replay = sub.resume(&fresh).unwrap();
    assert!(replay["page"].is_empty());
    assert!(replay["net"].is_empty());
}

#[test]
fn red_dd_007_cross_tenant_cursor_is_unauthorized() {
    let mut sub = subscription(8);
    sub.emit("page", "p").unwrap();
    let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
    let mut other = cursor.clone();
    other.tenant = "tenant-B".into();
    assert_eq!(sub.resume(&other), Err(EngineError::Unauthorized));
    assert_eq!(
        sub.issue_cursor("tenant-B", "scope-1"),
        Err(EngineError::Unauthorized)
    );
    let mut foreign = Subscription::new("tenant-B", "scope-1", 1, 7, 8);
    foreign.add_stream("tenant-B", "scope-1", "page").unwrap();
    assert_eq!(
        foreign.add_stream("tenant-B", "scope-1", "page"),
        Err(EngineError::Conflict)
    );
}

#[test]
fn red_dd_007_scope_and_policy_change_rejected() {
    let mut sub = subscription(8);
    sub.emit("page", "p").unwrap();
    let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
    let mut forged = cursor.clone();
    forged.scope_hash += 1;
    assert_eq!(sub.resume(&forged), Err(EngineError::Unauthorized));
    assert_eq!(
        sub.issue_cursor("tenant-A", "scope-2"),
        Err(EngineError::Unauthorized)
    );
    sub.set_policy_revision(2);
    assert_eq!(sub.resume(&cursor), Err(EngineError::StaleSnapshot));
    sub.set_policy_revision(1);
    sub.set_event_epoch(8);
    assert_eq!(sub.resume(&cursor), Err(EngineError::Conflict));
}

#[test]
fn red_dd_007_notification_seq_is_not_processed_watermark() {
    let mut sub = subscription(8);
    let mut notified = 0;
    for _ in 0..3 {
        notified = sub.emit("page", "p").unwrap();
    }
    assert_eq!(notified, 3);
    assert_eq!(sub.high_watermark("page"), Ok(3));
    assert_eq!(sub.processed_watermark("page"), Ok(0));
    let cursor = sub.issue_cursor("tenant-A", "scope-1").unwrap();
    assert_eq!(cursor.watermarks["page"], 0);
    assert_eq!(sub.resume(&cursor).unwrap()["page"].len(), 3);
    sub.ack("page", 1).unwrap();
    assert_eq!(sub.high_watermark("page"), Ok(3));
    assert_eq!(sub.processed_watermark("page"), Ok(1));
    let advanced = sub.issue_cursor("tenant-A", "scope-1").unwrap();
    assert_eq!(advanced.watermarks["page"], 1);
    assert_eq!(sub.resume(&advanced).unwrap()["page"].len(), 2);
    assert_eq!(sub.ack("page", 4), Err(EngineError::InvalidPrecondition));
}
