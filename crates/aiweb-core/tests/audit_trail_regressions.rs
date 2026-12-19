//! Deterministic red regressions for WP P2-08 audit trail fixture.
//! Controlled in-process semantic model only: NOT a production audit system,
//! NOT a logging service, NOT durable storage, NOT a compliance or security
//! certification. No clock, threads, randomness, network or filesystem.
use aiweb_core::audit_trail::{AuditLog, REDACTED, TRUNCATED};
use aiweb_core::EngineError;

#[test]
fn red_p2_08_sensitive_headers_never_stored_raw() {
    let mut log = AuditLog::new(8).unwrap();
    log.append(
        "tenant-a",
        "worker-1",
        "net.response",
        &[
            ("Authorization", "Bearer sk-live-123"),
            ("proxy-authorization", "Basic cHJveHk6cHc="),
            ("cookie", "sid=abc"),
            ("set-cookie", "sid=abc; HttpOnly"),
            ("x-api-key", "k-9"),
            ("api_key", "ak-1"),
            ("client_secret", "shh-1"),
            ("db_password", "pw-1"),
            ("X-CSRF-Token", "tok-1"),
            ("status", "200"),
        ],
    )
    .unwrap();
    let records = log.records("tenant-a").unwrap();
    assert_eq!(records.len(), 1);
    let fields = records[0].fields();
    for (key, value) in fields {
        if key == "status" {
            assert_eq!(value, "200");
        } else {
            assert_eq!(value, REDACTED, "key {key} must be redacted");
        }
    }
    for raw in [
        "sk-live-123",
        "cHJveHk6cHc=",
        "sid=abc",
        "k-9",
        "ak-1",
        "shh-1",
        "pw-1",
        "tok-1",
    ] {
        assert!(!log.export_jsonl().contains(raw), "leaked {raw}");
        assert!(records
            .iter()
            .all(|r| r.fields().values().all(|v| !v.contains(raw))));
    }
    assert_eq!(log.verify_chain(), Ok(()));
}

#[test]
fn red_p2_08_bearer_value_redacted_under_plain_key() {
    let mut log = AuditLog::new(8).unwrap();
    log.append(
        "tenant-a",
        "worker-1",
        "net.request",
        &[
            ("note", "Bearer tok-abc"),
            ("trace", "  basic dXNlcjpwYXNz"),
            ("literal", "Bearer"),
            ("sentence", "value with bearer inside is fine"),
        ],
    )
    .unwrap();
    let records = log.records("tenant-a").unwrap();
    assert_eq!(records[0].field("note"), Some(REDACTED));
    assert_eq!(records[0].field("trace"), Some(REDACTED));
    assert_eq!(records[0].field("literal"), Some("Bearer"));
    assert_eq!(
        records[0].field("sentence"),
        Some("value with bearer inside is fine")
    );
    let dump = log.export_jsonl();
    assert!(!dump.contains("tok-abc"));
    assert!(!dump.contains("dXNlcjpwYXNz"));
}

#[test]
fn red_p2_08_overlong_value_truncated_with_marker() {
    let exact = "a".repeat(256);
    let over = "b".repeat(400);
    let mut log = AuditLog::new(8).unwrap();
    log.append(
        "tenant-a",
        "worker-1",
        "io",
        &[
            ("exact", exact.as_str()),
            ("over", over.as_str()),
            ("empty", ""),
        ],
    )
    .unwrap();
    let records = log.records("tenant-a").unwrap();
    let kept = records[0].field("exact").unwrap();
    assert_eq!(kept, exact);
    assert!(!kept.ends_with(TRUNCATED));
    let cut = records[0].field("over").unwrap();
    assert_eq!(cut, format!("{}{}", "b".repeat(256), TRUNCATED));
    assert_eq!(records[0].field("empty"), Some(""));
    // Raw oversize value never appears verbatim.
    assert!(!log.export_jsonl().contains(&over));
    assert!(log.export_jsonl().contains(TRUNCATED));
    assert_eq!(log.verify_chain(), Ok(()));
}

#[test]
fn red_p2_08_capacity_eviction_counts_dropped_and_chain_ok() {
    let mut log = AuditLog::new(3).unwrap();
    assert_eq!(log.capacity(), 3);
    assert_eq!(log.len(), 0);
    assert!(log.is_empty());
    assert_eq!(log.dropped(), 0);
    assert_eq!(log.verify_chain(), Ok(()));

    let mut seqs = Vec::new();
    for i in 0..10u64 {
        let seq = log
            .append("tenant-a", "worker-1", "tick", &[("i", &i.to_string())])
            .unwrap();
        seqs.push(seq);
        let expected_dropped = (i + 1).saturating_sub(3);
        assert_eq!(log.dropped(), expected_dropped);
        assert_eq!(log.len(), usize::min((i + 1) as usize, 3));
    }
    assert_eq!(seqs, (1..=10).collect::<Vec<u64>>());
    // Sequence numbers never rewind even after eviction.
    assert_eq!(log.append("tenant-a", "worker-1", "tick", &[]).unwrap(), 11);
    assert_eq!(log.len(), 3);
    assert_eq!(log.dropped(), 8);
    assert_eq!(log.verify_chain(), Ok(()));

    let retained: Vec<u64> = log
        .records("tenant-a")
        .unwrap()
        .iter()
        .map(|r| r.seq())
        .collect();
    assert_eq!(retained, vec![9, 10, 11]);
    let exported = log.export_jsonl();
    assert_eq!(exported.lines().count(), log.len());
    assert!(!exported.contains("\"seq\":1,"));
    assert!(exported.contains("\"seq\":11,"));
}

#[test]
fn red_p2_08_tenant_query_isolated_and_empty_unauthorized() {
    let mut log = AuditLog::new(16).unwrap();
    log.append("tenant-a", "bot", "k", &[("v", "a1")]).unwrap();
    log.append("tenant-b", "bot", "k", &[("v", "b1")]).unwrap();
    log.append("tenant-a", "bot", "k", &[("v", "a2")]).unwrap();
    log.append("tenant-b", "bot", "k", &[("v", "b2")]).unwrap();

    let a = log.records("tenant-a").unwrap();
    assert_eq!(a.len(), 2);
    assert!(a.iter().all(|r| r.tenant() == "tenant-a"));
    assert_eq!(a.iter().map(|r| r.seq()).collect::<Vec<_>>(), vec![1, 3]);
    let b = log.records("tenant-b").unwrap();
    assert_eq!(b.len(), 2);
    assert!(b.iter().all(|r| r.tenant() == "tenant-b"));
    assert_eq!(b.iter().map(|r| r.seq()).collect::<Vec<_>>(), vec![2, 4]);
    assert!(log.records("tenant-c").unwrap().is_empty());

    assert_eq!(log.records(""), Err(EngineError::Unauthorized));
    assert_eq!(log.records("   "), Err(EngineError::Unauthorized));
    assert_eq!(log.records("\t\n"), Err(EngineError::Unauthorized));
}

#[test]
fn red_p2_08_export_jsonl_escapes_and_contains_no_secret() {
    let mut log = AuditLog::new(8).unwrap();
    log.append(
        "tenant-a",
        "bot\"quoted",
        "kind\\slash",
        &[
            ("quote", "say \"hi\""),
            ("path", "c:\\temp\\x"),
            ("lines", "line1\nline2\r\nline3"),
            ("tabs", "a\tb"),
            ("ctrl", "bell\u{07}end"),
            ("z-last", "1"),
            ("a-first", "2"),
            ("Authorization", "Bearer sk-live-123"),
        ],
    )
    .unwrap();
    let dump = log.export_jsonl();
    assert_eq!(dump.lines().count(), log.len());
    assert_eq!(dump.matches('\n').count(), log.len());
    assert!(dump.ends_with('\n'));
    assert!(dump.contains("\\\"hi\\\""));
    assert!(dump.contains("c:\\\\temp\\\\x"));
    assert!(dump.contains("line1\\nline2\\r\\nline3"));
    assert!(dump.contains("a\\tb"));
    assert!(dump.contains("bell\\u0007end"));
    assert!(dump.contains("bot\\\"quoted"));
    assert!(dump.contains("kind\\\\slash"));
    // Fixed key order and sorted field keys within each line.
    assert!(dump.starts_with("{\"seq\":1,\"tenant\":\"tenant-a\",\"actor\":"));
    let fields_pos = dump.find("\"fields\":{").unwrap();
    let fields_part = &dump[fields_pos..];
    let auth_pos = fields_part.find("\"Authorization\"").unwrap();
    let first_pos = fields_part.find("\"a-first\"").unwrap();
    let last_pos = fields_part.find("\"z-last\"").unwrap();
    assert!(auth_pos < first_pos && first_pos < last_pos);
    assert!(!dump.contains("sk-live-123"));
    assert_eq!(log.verify_chain(), Ok(()));
}

#[test]
fn red_p2_08_invalid_inputs_rejected() {
    assert_eq!(
        AuditLog::new(0).unwrap_err(),
        EngineError::InvalidPrecondition
    );

    let mut log = AuditLog::new(4).unwrap();
    assert_eq!(
        log.append("", "bot", "k", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        log.append("  ", "bot", "k", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        log.append("t", "", "k", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        log.append("t", " \t", "k", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        log.append("t", "bot", "", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        log.append("t", "bot", "   ", &[]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        log.append("t", "bot", "k", &[("", "v")]),
        Err(EngineError::InvalidPrecondition)
    );
    assert_eq!(
        log.append("t", "bot", "k", &[("ok", "v"), ("  ", "v")]),
        Err(EngineError::InvalidPrecondition)
    );
    // Nothing was stored and no seq was consumed by rejected appends.
    assert!(log.is_empty());
    assert_eq!(log.dropped(), 0);
    assert_eq!(log.append("t", "bot", "k", &[("ok", "v")]).unwrap(), 1);
    assert_eq!(log.len(), 1);
    assert_eq!(log.verify_chain(), Ok(()));
}

#[test]
fn red_p2_08_chain_verifies_after_many_appends() {
    let mut log = AuditLog::new(64).unwrap();
    for i in 0..500u64 {
        let tenant = if i % 2 == 0 { "tenant-a" } else { "tenant-b" };
        let seq = log
            .append(
                tenant,
                "worker",
                "step",
                &[
                    ("i", &i.to_string()),
                    ("Authorization", "Bearer sk-live-123"),
                    ("payload", &"p".repeat(300)),
                ],
            )
            .unwrap();
        assert_eq!(seq, i + 1);
        assert_eq!(log.verify_chain(), Ok(()));
    }
    assert_eq!(log.len(), 64);
    assert_eq!(log.dropped(), 500 - 64);
    assert_eq!(log.verify_chain(), Ok(()));
    let dump = log.export_jsonl();
    assert_eq!(dump.lines().count(), 64);
    assert!(!dump.contains("sk-live-123"));
    assert!(!dump.contains(&"p".repeat(300)));

    let a = log.records("tenant-a").unwrap();
    let b = log.records("tenant-b").unwrap();
    assert_eq!(a.len() + b.len(), 64);
    assert!(a.iter().all(|r| r.tenant() == "tenant-a"));
    assert!(b.iter().all(|r| r.tenant() == "tenant-b"));
    let mut all: Vec<u64> = a.iter().chain(b.iter()).map(|r| r.seq()).collect();
    all.sort_unstable();
    assert_eq!(all, (500 - 63..=500).collect::<Vec<u64>>());
}

#[test]
fn red_p2_08_duplicate_field_keys_last_value_wins() {
    let mut log = AuditLog::new(4).unwrap();
    log.append(
        "tenant-a",
        "bot",
        "k",
        &[("status", "100"), ("status", "200"), ("Authorization", "x")],
    )
    .unwrap();
    let records = log.records("tenant-a").unwrap();
    assert_eq!(records[0].fields().len(), 2);
    assert_eq!(records[0].field("status"), Some("200"));
    assert_eq!(records[0].field("Authorization"), Some(REDACTED));
    assert_eq!(log.verify_chain(), Ok(()));
}
