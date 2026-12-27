//! 边界声明（中文）：受控进程内夹具（controlled in-process fixture）会话抄本回归测试；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 持久化审计验收证据。会话状态仅驻留
//! 进程内存、重启即丢失；不联网、不读写文件系统、不启动进程或线程。
//!
//! Boundary (English): controlled in-process fixture session-transcript regression tests;
//! NOT browser / headless browser / sandbox / security / durable audit acceptance evidence.
//! Session state lives in process memory only and is lost on restart.

#[path = "../src/contract.rs"]
mod contract;
#[path = "../src/http.rs"]
mod http;
#[path = "../src/scenarios.rs"]
mod scenarios;
#[path = "../src/session.rs"]
mod session;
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

#[test]
fn red_p8_01_transcript_digest_deterministic() {
    let _guard = begin();
    let payload = transcript::canonical_payload();
    let digest = transcript::transcript_digest();
    assert_eq!(payload, transcript::canonical_payload());
    assert_eq!(digest, transcript::transcript_digest());
    assert!(contract::is_sha256_hex(&digest));
    assert_eq!(digest, contract::sha256_hex(&payload));
    assert_eq!(payload, "{\"contract_version\":\"1.0.0\",\"records\":[]}");
    let json = transcript::transcript_json();
    assert!(json.contains(&format!("\"digest\":\"{digest}\"")));
    assert!(json.contains(&format!(
        "\"canonical\":\"{}\"",
        http::json_escape(&payload)
    )));
    assert!(json.contains("\"record_count\":0"));
}

#[test]
fn red_p8_01_transcript_reflects_session_changes() {
    let _guard = begin();
    let empty_digest = transcript::transcript_digest();
    let result = scenario_result("origin-isolation");
    session::record_single(&result);
    let changed_digest = transcript::transcript_digest();
    assert_ne!(empty_digest, changed_digest);
    assert!(transcript::transcript_json().contains("\"record_count\":1"));
    session::reset();
    assert_eq!(transcript::transcript_digest(), empty_digest);
    assert!(transcript::transcript_json().contains("\"record_count\":0"));
}

#[test]
fn red_p8_01_transcript_boundary_and_shape() {
    let _guard = begin();
    let json = transcript::transcript_json();
    assert!(!json.contains('\n') && !json.contains('\r'));
    for field in [
        "\"fixture_only\":true",
        "\"acceptance\":\"fixture_only\"",
        "\"boundary\":",
        "\"digest_algorithm\":\"sha256\"",
        "\"digest_scope\":",
        "\"digest\":",
        "\"canonical\":",
        "\"record_count\":",
        "\"records\":",
    ] {
        assert!(json.contains(field), "missing field {field}");
    }
    assert!(json.contains(&format!(
        "\"boundary\":\"{}\"",
        http::json_escape(contract::CONTRACT_BOUNDARY)
    )));
    assert!(
        json.contains("非持久化审计证据") || json.contains("NOT durable audit evidence"),
        "boundary must disclaim durable audit evidence"
    );
    assert!(json.contains("reproducibility checksum of in-process session"));
}

#[test]
fn red_p8_01_compare_json_match_and_mismatch() {
    let _guard = begin();
    let actual = transcript::transcript_digest();
    let matched = transcript::compare_json(&actual);
    assert!(matched.contains("\"fixture_only\":true"));
    assert!(matched.contains(&format!("\"expected\":\"{actual}\"")));
    assert!(matched.contains(&format!("\"actual\":\"{actual}\"")));
    assert!(matched.contains("\"match\":true"));
    let other = if actual == "0".repeat(64) {
        "1".repeat(64)
    } else {
        "0".repeat(64)
    };
    let mismatched = transcript::compare_json(&other);
    assert!(mismatched.contains(&format!("\"expected\":\"{other}\"")));
    assert!(mismatched.contains(&format!("\"actual\":\"{actual}\"")));
    assert!(mismatched.contains("\"match\":false"));
    assert!(mismatched.contains("\"fixture_only\":true"));
}

#[test]
fn red_p8_01_runs_query_filter_and_reject() {
    let _guard = begin();
    assert_eq!(transcript::parse_runs_query("/api/runs"), Ok((None, None)));
    assert_eq!(
        transcript::parse_runs_query("/api/runs?kind=batch&limit=2"),
        Ok((Some("batch"), Some(2)))
    );
    assert_eq!(
        transcript::parse_runs_query("/api/runs?limit=1"),
        Ok((None, Some(1)))
    );
    for bad in [
        "/api/runs?kind=unknown",
        "/api/runs?limit=0",
        "/api/runs?limit=65",
        "/api/runs?limit=01",
        "/api/runs?limit=abc",
        "/api/runs?foo=bar",
        "/api/runs?kind=single&kind=batch",
        "/api/runs?limit=1&limit=2",
        "/api/runs?",
        "/api/runs/",
        "/api/runs?limit=1&",
        "/api/runs?kind=",
        "/api/runs?limit=64abc",
        "/api/runs?limit=+1",
    ] {
        assert_eq!(
            transcript::parse_runs_query(bad),
            Err("invalid_query"),
            "case: {bad:?}"
        );
    }
    let result = scenario_result("handoff");
    session::record_single(&result);
    session::record_single(&result);
    session::record_batch(&[result]);
    let all = transcript::filter_runs(None, None).expect("all records");
    assert_eq!(
        all.iter().map(|record| record.seq).collect::<Vec<u64>>(),
        vec![1, 2, 3]
    );
    assert_eq!(
        transcript::filter_runs(Some("single"), None).unwrap().len(),
        2
    );
    assert_eq!(
        transcript::filter_runs(Some("batch"), None).unwrap().len(),
        1
    );
    assert_eq!(transcript::filter_runs(None, Some(2)).unwrap().len(), 2);
    let first_single = transcript::filter_runs(Some("single"), Some(1)).unwrap();
    assert_eq!(first_single.len(), 1);
    assert_eq!(first_single[0].seq, 1);
    assert_eq!(first_single[0].kind, "single");
    assert_eq!(
        transcript::filter_runs(Some("unknown"), None),
        Err("invalid_query")
    );
}
