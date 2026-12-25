//! 边界声明（中文）：受控进程内夹具（controlled in-process fixture）会话记录回归测试；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 持久化审计验收证据。会话状态仅驻留进程内存，
//! 进程重启即丢失；不联网、不读写文件系统、不启动进程或线程。
//!
//! Boundary (English): controlled in-process fixture session-log regression tests;
//! NOT browser / headless browser / sandbox / security / durable audit acceptance evidence.
//! Session state lives in process memory only and is lost on restart.

#[path = "../src/scenarios.rs"]
mod scenarios;
#[path = "../src/session.rs"]
mod session;

fn scenario_result(id: &str) -> scenarios::ScenarioResult {
    match scenarios::run_scenario(id) {
        Some(result) => result,
        None => panic!("scenario {id} must exist"),
    }
}

#[test]
fn red_p7_01_session_initially_empty() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    assert!(session::records().is_empty());
    let report = session::report();
    assert!(report.fixture_only);
    assert_eq!(report.acceptance, "fixture_only");
    assert!(!report.boundary.is_empty());
    assert_eq!(report.total_runs, 0);
    assert_eq!(report.passed_runs, 0);
    assert_eq!(report.step_total, 0);
    assert_eq!(report.expected_rejected_total, 0);
    assert_eq!(report.unexpected_total, 0);
    assert!(report.records.is_empty());
}

#[test]
fn red_p7_01_record_single_counts() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let result = scenario_result("origin-isolation");
    let expected_rejected = result
        .steps
        .iter()
        .filter(|step| step.outcome == "rejected")
        .count();
    let expected_unexpected = result
        .steps
        .iter()
        .filter(|step| step.outcome == "unexpected")
        .count();
    let record = session::record_single(&result);
    assert_eq!(record.seq, 1);
    assert_eq!(record.kind, "single");
    assert_eq!(record.scenario, "origin-isolation");
    assert_eq!(record.ok, result.all_expected);
    assert_eq!(record.step_count, result.steps.len());
    assert_eq!(record.rejected_count, expected_rejected);
    assert_eq!(record.unexpected_count, expected_unexpected);
    assert_eq!(session::records(), vec![record.clone()]);
    let report = session::report();
    assert_eq!(report.total_runs, 1);
    assert_eq!(report.passed_runs, 1);
    assert_eq!(report.step_total, result.steps.len());
    assert_eq!(report.expected_rejected_total, expected_rejected);
    assert_eq!(report.unexpected_total, expected_unexpected);
    assert_eq!(report.records, vec![record]);
}

#[test]
fn red_p7_01_record_batch_aggregates() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let results: Vec<scenarios::ScenarioResult> = scenarios::scenario_ids()
        .iter()
        .map(|id| scenario_result(id))
        .collect();
    let step_total: usize = results.iter().map(|r| r.steps.len()).sum();
    let rejected_total: usize = results
        .iter()
        .map(|r| r.steps.iter().filter(|s| s.outcome == "rejected").count())
        .sum();
    let unexpected_total: usize = results
        .iter()
        .map(|r| r.steps.iter().filter(|s| s.outcome == "unexpected").count())
        .sum();
    let record = session::record_batch(&results);
    assert_eq!(record.seq, 1);
    assert_eq!(record.kind, "batch");
    assert_eq!(record.scenario, "__batch__");
    assert!(record.ok);
    assert_eq!(record.step_count, step_total);
    assert_eq!(record.rejected_count, rejected_total);
    assert_eq!(record.unexpected_count, unexpected_total);
    assert_eq!(session::records(), vec![record]);
    let report = session::report();
    assert_eq!(report.total_runs, 1);
    assert_eq!(report.passed_runs, 1);
    assert_eq!(report.step_total, step_total);
    assert_eq!(report.expected_rejected_total, rejected_total);
    assert_eq!(report.unexpected_total, unexpected_total);
}

#[test]
fn red_p7_01_seq_monotonic_after_reset() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let result = scenario_result("handoff");
    assert_eq!(session::record_single(&result).seq, 1);
    assert_eq!(session::record_single(&result).seq, 2);
    session::reset();
    assert!(session::records().is_empty());
    let after = session::record_single(&result);
    assert_eq!(after.seq, 3);
    assert_eq!(session::records(), vec![after]);
}

#[test]
fn red_p7_01_bounded_retention() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let result = scenario_result("handoff");
    for _ in 0..70 {
        session::record_single(&result);
    }
    let kept = session::records();
    assert_eq!(kept.len(), session::MAX_RECORDS);
    assert_eq!(kept.len(), 64);
    assert_eq!(kept.first().map(|r| r.seq), Some(7));
    assert_eq!(kept.last().map(|r| r.seq), Some(70));
    for pair in kept.windows(2) {
        assert_eq!(pair[1].seq, pair[0].seq + 1);
    }
    assert_eq!(session::report().total_runs, 64);
}

#[test]
fn red_p7_01_validate_batch_empty_rejected() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    assert_eq!(session::validate_batch_ids(&[]), Err("invalid_scenario"));
}

#[test]
fn red_p7_01_validate_batch_unknown_rejected() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let mixed = vec!["origin-isolation".to_string(), "does-not-exist".to_string()];
    assert_eq!(session::validate_batch_ids(&mixed), Err("unknown_scenario"));
    let single = vec!["does-not-exist".to_string()];
    assert_eq!(
        session::validate_batch_ids(&single),
        Err("unknown_scenario")
    );
}

#[test]
fn red_p7_01_validate_batch_oversize_rejected() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let oversize = vec!["handoff".to_string(); session::MAX_BATCH_SIZE + 1];
    assert_eq!(
        session::validate_batch_ids(&oversize),
        Err("invalid_scenario")
    );
    let max_valid: Vec<String> = scenarios::scenario_ids()
        .iter()
        .map(|id| (*id).to_string())
        .collect();
    assert_eq!(max_valid.len(), session::MAX_BATCH_SIZE);
    assert_eq!(
        session::validate_batch_ids(&max_valid),
        Ok(max_valid.clone())
    );
    assert_eq!(
        session::validate_batch_ids(&max_valid[..2]),
        Ok(max_valid[..2].to_vec())
    );
}
