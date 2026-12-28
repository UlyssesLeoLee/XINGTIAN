//! 边界声明（中文）：Phase 9 P9-01 步骤级轨迹与可复现快照核心回归测试；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 持久化审计验收证据。
//! 所有轨迹、快照与摘要仅驻留进程内存、重启即丢失；不联网、不读写文件系统、
//! 不启动进程或线程、不使用时钟 / 随机数。
//!
//! Boundary (English): Phase 9 P9-01 step trace and reproducible snapshot core
//! regression tests; NOT browser / headless browser / sandbox / security / durable
//! audit acceptance evidence. All state lives in process memory only and is lost
//! on restart.

#[path = "../src/contract.rs"]
mod contract;
#[path = "../src/http.rs"]
mod http;
#[path = "../src/scenarios.rs"]
mod scenarios;
#[path = "../src/session.rs"]
mod session;
#[path = "../src/trace.rs"]
mod trace;
#[path = "../src/transcript.rs"]
mod transcript;

fn begin() -> std::sync::MutexGuard<'static, ()> {
    let guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    guard
}

fn scenario_result(id: &str) -> scenarios::ScenarioResult {
    scenarios::run_scenario(id).unwrap_or_else(|| panic!("scenario {id} must exist"))
}

fn root(input: &str) -> trace::JsonValue {
    trace::parse_json(input).unwrap_or_else(|err| panic!("valid json ({err}): {input}"))
}

fn string_field(input: &str, key: &str) -> String {
    root(input)
        .get(key)
        .and_then(trace::JsonValue::as_str)
        .unwrap_or_else(|| panic!("string field {key}"))
        .to_string()
}

fn bool_field(input: &str, key: &str) -> bool {
    root(input)
        .get(key)
        .and_then(trace::JsonValue::as_bool)
        .unwrap_or_else(|| panic!("bool field {key}"))
}

fn number_field(input: &str, key: &str) -> String {
    match root(input).get(key) {
        Some(trace::JsonValue::Number(raw)) => raw.clone(),
        other => panic!("number field {key}: {other:?}"),
    }
}

fn count_field(input: &str, key: &str) -> usize {
    root(input)
        .get(key)
        .and_then(trace::JsonValue::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or_else(|| panic!("count field {key}"))
}

fn tamper_last_digit(input: &str, marker: &str) -> String {
    let index = input
        .find(marker)
        .unwrap_or_else(|| panic!("marker {marker} not found"));
    let start = index + marker.len();
    let mut end = start;
    while end < input.len() && input.as_bytes()[end].is_ascii_digit() {
        end += 1;
    }
    assert!(end > start, "no digits after {marker}");
    let last = end - 1;
    let replacement = if input.as_bytes()[last] == b'0' {
        '1'
    } else {
        '0'
    };
    let mut out = input.to_string();
    out.replace_range(last..end, &replacement.to_string());
    out
}

fn tamper_hex_digest(input: &str, key: &str) -> String {
    let marker = format!("\"{key}\":\"");
    let index = input
        .find(&marker)
        .unwrap_or_else(|| panic!("marker {marker} not found"));
    let start = index + marker.len();
    let replacement = if input.as_bytes()[start] == b'0' {
        '1'
    } else {
        '0'
    };
    let mut out = input.to_string();
    out.replace_range(start..start + 1, &replacement.to_string());
    out
}

#[test]
fn red_p9_01_trace_captures_steps_and_digest() {
    let _guard = begin();
    let empty_canonical = trace::canonical_trace();
    let empty_digest = trace::trace_digest();
    assert_eq!(empty_canonical, trace::canonical_trace());
    assert_eq!(empty_digest, trace::trace_digest());
    assert_eq!(empty_digest, contract::sha256_hex(&empty_canonical));
    assert_eq!(empty_digest, trace::trace_digest_for(&[]));
    assert!(contract::is_sha256_hex(&empty_digest));
    assert!(!empty_canonical.contains('\n'));

    let first = scenario_result("origin-isolation");
    let second = scenario_result("ssrf-guard");
    let record_one = session::record_single(&first);
    let record_two = session::record_single(&second);
    let entries = session::trace_entries();
    assert_eq!(entries.len(), first.steps.len() + second.steps.len());
    let mut offset = 0;
    for (result, record) in [(&first, &record_one), (&second, &record_two)] {
        for step in &result.steps {
            let entry = &entries[offset];
            assert_eq!(entry.seq, record.seq);
            assert_eq!(entry.scenario, result.scenario);
            assert_eq!(entry.step, step.step);
            assert_eq!(entry.expected, step.expected);
            assert_eq!(entry.outcome, step.outcome);
            assert_eq!(entry.detail, step.detail);
            offset += 1;
        }
    }
    assert_eq!(
        trace::canonical_trace(),
        trace::canonical_trace_for(&entries)
    );
    assert_eq!(trace::trace_digest(), trace::trace_digest_for(&entries));
    assert!(contract::is_sha256_hex(&trace::trace_digest()));

    let rendered = trace::trace_json();
    assert!(!rendered.contains('\n'));
    assert!(bool_field(&rendered, "fixture_only"));
    assert_eq!(string_field(&rendered, "digest"), trace::trace_digest());
    assert_eq!(
        string_field(&rendered, "canonical"),
        trace::canonical_trace()
    );
    assert_eq!(count_field(&rendered, "entry_count"), entries.len());
    assert!(rendered.contains("NOT durable audit evidence"));
}

#[test]
fn red_p9_01_trace_bounded_and_reset() {
    let _guard = begin();
    let empty_canonical = trace::canonical_trace();
    let empty_digest = trace::trace_digest();
    let result = scenario_result("origin-isolation");
    for _ in 0..70 {
        session::record_single(&result);
    }
    let entries = session::trace_entries();
    assert_eq!(entries.len(), session::MAX_TRACE_ENTRIES);
    for pair in entries.windows(2) {
        assert!(pair[1].seq == pair[0].seq || pair[1].seq == pair[0].seq + 1);
    }
    assert_eq!(entries.last().map(|entry| entry.seq), Some(70));
    assert!(entries.first().map(|entry| entry.seq).unwrap_or(0) > 1);

    session::reset();
    assert!(session::records().is_empty());
    assert!(session::trace_entries().is_empty());
    assert_eq!(trace::canonical_trace(), empty_canonical);
    assert_eq!(trace::trace_digest(), empty_digest);
}

#[test]
fn red_p9_01_snapshot_deterministic_and_self_consistent() {
    let _guard = begin();
    session::record_single(&scenario_result("credential-broker"));
    session::record_single(&scenario_result("handoff"));
    let first = trace::snapshot_json();
    let second = trace::snapshot_json();
    assert_eq!(first, second);
    assert!(!first.contains('\n') && !first.contains('\r'));
    assert!(bool_field(&first, "fixture_only"));
    assert_eq!(
        string_field(&first, "snapshot_digest"),
        trace::snapshot_digest()
    );
    assert_eq!(
        trace::snapshot_digest(),
        contract::sha256_hex(&trace::canonical_snapshot())
    );
    let parsed = trace::parse_snapshot(&first).expect("snapshot must parse");
    assert_eq!(parsed.session_digest, transcript::transcript_digest());
    assert_eq!(parsed.trace_digest, trace::trace_digest());
    assert_eq!(parsed.snapshot_digest, trace::snapshot_digest());
    assert_eq!(parsed.records, session::records());
    assert_eq!(parsed.entries, session::trace_entries());
    assert_eq!(
        string_field(&first, "session_digest"),
        transcript::transcript_digest()
    );
    assert_eq!(string_field(&first, "trace_digest"), trace::trace_digest());
}

#[test]
fn red_p9_01_snapshot_verify_detects_tampering() {
    let _guard = begin();
    session::record_single(&scenario_result("origin-isolation"));
    let snapshot = trace::snapshot_json();
    let verified = trace::verify_json(&snapshot);
    assert!(bool_field(&verified, "valid"));
    assert_eq!(
        string_field(&verified, "snapshot_digest"),
        trace::snapshot_digest()
    );
    assert!(bool_field(&verified, "matches_current_session"));
    assert!(bool_field(&verified, "matches_current_trace"));

    let tampered_step_count = tamper_last_digit(&snapshot, "\"step_count\":");
    assert_eq!(
        trace::parse_snapshot(&tampered_step_count),
        Err("invalid_snapshot")
    );
    let rejected = trace::verify_json(&tampered_step_count);
    assert!(!bool_field(&rejected, "valid"));
    assert_eq!(string_field(&rejected, "reason"), "invalid_snapshot");

    let tampered_digest = tamper_hex_digest(&snapshot, "snapshot_digest");
    assert_eq!(
        trace::parse_snapshot(&tampered_digest),
        Err("invalid_snapshot")
    );
    assert!(!bool_field(&trace::verify_json(&tampered_digest), "valid"));

    let non_json = "not json at all";
    assert_eq!(trace::parse_snapshot(non_json), Err("invalid_snapshot"));
    assert!(!bool_field(&trace::verify_json(non_json), "valid"));

    let missing_field = snapshot.replacen("\"acceptance\":\"fixture_only\",", "", 1);
    assert_ne!(missing_field, snapshot);
    assert_eq!(
        trace::parse_snapshot(&missing_field),
        Err("invalid_snapshot")
    );
    assert_eq!(
        string_field(&trace::verify_json(&missing_field), "reason"),
        "invalid_snapshot"
    );

    let duplicate_key = format!("{{\"fixture_only\":true,{}", &snapshot[1..]);
    assert_eq!(
        trace::parse_snapshot(&duplicate_key),
        Err("invalid_snapshot")
    );
    assert!(trace::verify_json(&duplicate_key).contains("\"valid\":false"));
}

#[test]
fn red_p9_01_snapshot_import_restores_session_and_trace() {
    let _guard = begin();
    session::record_single(&scenario_result("origin-isolation"));
    session::record_single(&scenario_result("handoff"));
    let expected_records = session::records();
    let expected_entries = session::trace_entries();
    let expected_session_digest = transcript::transcript_digest();
    let expected_trace_digest = trace::trace_digest();
    let max_imported_seq = expected_records
        .iter()
        .map(|record| record.seq)
        .chain(expected_entries.iter().map(|entry| entry.seq))
        .max()
        .expect("imported seq");
    let snapshot = trace::snapshot_json();

    session::reset();
    assert!(session::records().is_empty());
    assert!(session::trace_entries().is_empty());

    let imported = trace::import_json(&snapshot);
    assert!(bool_field(&imported, "ok"));
    assert_eq!(
        count_field(&imported, "restored_records"),
        expected_records.len()
    );
    assert_eq!(
        count_field(&imported, "restored_entries"),
        expected_entries.len()
    );
    assert_eq!(transcript::transcript_digest(), expected_session_digest);
    assert_eq!(trace::trace_digest(), expected_trace_digest);
    assert_eq!(session::records(), expected_records);
    assert_eq!(session::trace_entries(), expected_entries);

    let next = session::record_single(&scenario_result("ssrf-guard"));
    assert!(next.seq > max_imported_seq);
    assert_eq!(
        session::trace_entries().last().map(|entry| entry.seq),
        Some(next.seq)
    );

    let before_records = session::records();
    let before_entries = session::trace_entries();
    let tampered = tamper_last_digit(&snapshot, "\"step_count\":");
    let failed = trace::import_json(&tampered);
    assert!(!bool_field(&failed, "ok"));
    assert_eq!(string_field(&failed, "reason"), "invalid_snapshot");
    assert_eq!(session::records(), before_records);
    assert_eq!(session::trace_entries(), before_entries);
}

#[test]
fn red_p9_01_snapshot_diff_reports_differences() {
    let _guard = begin();
    session::record_single(&scenario_result("origin-isolation"));
    let left = trace::snapshot_json();
    let same = trace::diff_json(&left, &left);
    assert!(bool_field(&same, "valid"));
    assert!(bool_field(&same, "equal"));
    assert!(bool_field(&same, "session_digest_equal"));
    assert!(bool_field(&same, "trace_digest_equal"));
    assert_eq!(number_field(&same, "first_record_mismatch"), "-1");
    assert_eq!(number_field(&same, "first_entry_mismatch"), "-1");
    assert_eq!(count_field(&same, "records_left"), 1);
    assert_eq!(count_field(&same, "records_right"), 1);

    session::reset();
    session::reset_seq_for_test();
    session::record_single(&scenario_result("ssrf-guard"));
    let right = trace::snapshot_json();
    let diff = trace::diff_json(&left, &right);
    assert!(bool_field(&diff, "valid"));
    assert!(!bool_field(&diff, "equal"));
    assert!(!bool_field(&diff, "session_digest_equal"));
    assert!(!bool_field(&diff, "trace_digest_equal"));
    assert!(
        number_field(&diff, "first_record_mismatch")
            .parse::<isize>()
            .unwrap_or(-1)
            >= 0
    );
    assert!(
        number_field(&diff, "first_entry_mismatch")
            .parse::<isize>()
            .unwrap_or(-1)
            >= 0
    );

    let invalid_left = trace::diff_json("not json", &right);
    assert!(!bool_field(&invalid_left, "valid"));
    assert_eq!(string_field(&invalid_left, "reason"), "invalid_snapshot");
    let invalid_right = trace::diff_json(&left, "{}");
    assert!(!bool_field(&invalid_right, "valid"));
    assert_eq!(string_field(&invalid_right, "reason"), "invalid_snapshot");
}

#[test]
fn red_p9_01_extension_contract_describes_p9_routes() {
    let raw = trace::extension_contract_json();
    assert!(!raw.contains('\n') && !raw.contains('\r'));
    let parsed = root(&raw);
    assert!(bool_field(&raw, "fixture_only"));
    assert_eq!(string_field(&raw, "version"), "1.1.0");
    assert_eq!(string_field(&raw, "extends"), "/api/contract");
    assert_eq!(string_field(&raw, "base_version"), "1.0.0");
    let boundary = string_field(&raw, "boundary");
    assert_eq!(boundary, contract::CONTRACT_BOUNDARY);
    for keyword in [
        "fixture_only",
        "in-process memory only",
        "lost on restart",
        "NOT durable audit evidence",
        "NOT browser / headless browser / sandbox / security acceptance",
    ] {
        assert!(boundary.contains(keyword), "boundary missing {keyword}");
    }
    let endpoints = parsed
        .get("endpoints")
        .and_then(trace::JsonValue::as_array)
        .expect("endpoints array");
    assert_eq!(endpoints.len(), 6);
    let expected_routes = [
        ("GET", "/api/trace"),
        ("GET", "/api/export"),
        ("POST", "/api/verify"),
        ("POST", "/api/import"),
        ("POST", "/api/diff"),
        ("GET", "/api/contract-p9"),
    ];
    for (index, (method, path)) in expected_routes.iter().enumerate() {
        assert_eq!(
            endpoints[index]
                .get("method")
                .and_then(trace::JsonValue::as_str),
            Some(*method)
        );
        assert_eq!(
            endpoints[index]
                .get("path")
                .and_then(trace::JsonValue::as_str),
            Some(*path)
        );
        assert!(endpoints[index].get("purpose").is_some());
        assert!(endpoints[index].get("request").is_some());
        assert!(endpoints[index]
            .get("errors")
            .and_then(trace::JsonValue::as_array)
            .is_some());
    }
    let error_codes = parsed
        .get("error_codes")
        .and_then(trace::JsonValue::as_array)
        .expect("error_codes array");
    assert_eq!(error_codes.len(), 2);
    assert_eq!(
        error_codes[0]
            .get("code")
            .and_then(trace::JsonValue::as_str),
        Some("invalid_snapshot")
    );
    assert_eq!(
        error_codes[1]
            .get("code")
            .and_then(trace::JsonValue::as_str),
        Some("invalid_diff")
    );
    let examples = parsed
        .get("examples")
        .and_then(trace::JsonValue::as_array)
        .expect("examples array");
    assert_eq!(examples.len(), 3);
    for (index, name) in ["export-snapshot", "verify-snapshot", "diff-snapshots"]
        .iter()
        .enumerate()
    {
        assert_eq!(
            examples[index]
                .get("name")
                .and_then(trace::JsonValue::as_str),
            Some(*name)
        );
        let body = examples[index]
            .get("body")
            .and_then(trace::JsonValue::as_str)
            .expect("example body");
        assert!(trace::parse_json(body).is_ok(), "example body must be JSON");
    }
}
