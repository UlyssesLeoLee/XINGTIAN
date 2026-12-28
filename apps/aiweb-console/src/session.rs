//! 边界声明（中文）：本模块是**受控进程内夹具（controlled in-process fixture）**的会话记录组件，
//! 只编排既有 `aiweb-core` 夹具的确定性结果；**不是**浏览器 / 无头浏览器 / 沙箱 / 安全 /
//! 持久化审计验收证据，不联网、不读写文件系统、不使用时钟 / 线程 / 随机数。
//! 会话状态仅驻留进程内存，进程重启即丢失，不是持久化审计证据；`seq` 单调递增不复用
//! （`reset` 只清空记录，不重置序号）；记录条数有界淘汰（上限 `MAX_RECORDS`）。
//!
//! Boundary (English): controlled in-process fixture session log. It merely records
//! deterministic outcomes of existing `aiweb-core` fixtures; NOT browser / headless
//! browser / sandbox / security / durable audit acceptance evidence. Session state lives
//! in process memory only, is lost on restart, and is NOT durable audit evidence. `seq`
//! increases monotonically and is never reused; retention is bounded (`MAX_RECORDS`).
#![allow(dead_code)]

use crate::scenarios;
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

pub const MAX_RECORDS: usize = 64;
pub const MAX_BATCH_SIZE: usize = 8;
pub const MAX_TRACE_ENTRIES: usize = 512;

const BOUNDARY: &str = "进程内存、重启即丢失、非持久化审计证据 / in-process memory only, lost on restart, NOT durable audit evidence";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRecord {
    pub seq: u64,
    pub kind: &'static str,
    pub scenario: String,
    pub ok: bool,
    pub step_count: usize,
    pub rejected_count: usize,
    pub unexpected_count: usize,
}

/// 步骤级轨迹条目，仅驻留进程内存、非持久化审计证据。
/// Step-level trace entry held in process memory only; NOT durable audit evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepTraceEntry {
    pub seq: u64,
    pub scenario: String,
    pub step: String,
    pub expected: &'static str,
    pub outcome: &'static str,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionReport {
    pub fixture_only: bool,
    pub acceptance: &'static str,
    pub boundary: &'static str,
    pub total_runs: usize,
    pub passed_runs: usize,
    pub step_total: usize,
    pub expected_rejected_total: usize,
    pub unexpected_total: usize,
    pub records: Vec<RunRecord>,
}

struct SessionLog {
    next_seq: u64,
    records: VecDeque<RunRecord>,
    trace: VecDeque<StepTraceEntry>,
}

static LOG: OnceLock<Mutex<SessionLog>> = OnceLock::new();

/// 仅用于测试串行化进程内会话状态（不创建线程）。
/// Shared test-only lock serializing access to in-process session state.
#[cfg(test)]
pub static TEST_LOCK: Mutex<()> = Mutex::new(());

/// 仅用于测试隔离：将测试会话的起始序号归零为 1，不影响生产 `reset()` 语义。
/// Test-only helper restoring the starting seq for per-test isolation.
#[cfg(test)]
pub fn reset_seq_for_test() {
    let mut guard = log().lock().unwrap_or_else(|err| err.into_inner());
    guard.next_seq = 1;
}

fn log() -> &'static Mutex<SessionLog> {
    LOG.get_or_init(|| {
        Mutex::new(SessionLog {
            next_seq: 1,
            records: VecDeque::new(),
            trace: VecDeque::new(),
        })
    })
}

fn count_outcomes(steps: &[scenarios::ScenarioStep]) -> (usize, usize, usize) {
    let rejected = steps
        .iter()
        .filter(|step| step.outcome == "rejected")
        .count();
    let unexpected = steps
        .iter()
        .filter(|step| step.outcome == "unexpected")
        .count();
    (steps.len(), rejected, unexpected)
}

fn append_record(
    kind: &'static str,
    scenario: String,
    ok: bool,
    step_count: usize,
    rejected_count: usize,
    unexpected_count: usize,
    trace_sources: &[(String, &[scenarios::ScenarioStep])],
) -> RunRecord {
    let mut guard = log().lock().unwrap_or_else(|err| err.into_inner());
    let seq = guard.next_seq;
    guard.next_seq += 1;
    let record = RunRecord {
        seq,
        kind,
        scenario,
        ok,
        step_count,
        rejected_count,
        unexpected_count,
    };
    guard.records.push_back(record.clone());
    if guard.records.len() > MAX_RECORDS {
        guard.records.pop_front();
    }
    for (trace_scenario, steps) in trace_sources {
        for step in *steps {
            guard.trace.push_back(StepTraceEntry {
                seq,
                scenario: trace_scenario.clone(),
                step: step.step.clone(),
                expected: step.expected,
                outcome: step.outcome,
                detail: step.detail.clone(),
            });
            if guard.trace.len() > MAX_TRACE_ENTRIES {
                guard.trace.pop_front();
            }
        }
    }
    record
}

pub fn reset() {
    let mut guard = log().lock().unwrap_or_else(|err| err.into_inner());
    guard.records.clear();
    guard.trace.clear();
}

pub fn record_single(result: &scenarios::ScenarioResult) -> RunRecord {
    let (step_count, rejected_count, unexpected_count) = count_outcomes(&result.steps);
    let trace_sources = [(result.scenario.clone(), result.steps.as_slice())];
    append_record(
        "single",
        result.scenario.clone(),
        result.all_expected,
        step_count,
        rejected_count,
        unexpected_count,
        &trace_sources,
    )
}

pub fn record_batch(results: &[scenarios::ScenarioResult]) -> RunRecord {
    let mut step_count = 0;
    let mut rejected_count = 0;
    let mut unexpected_count = 0;
    let mut trace_sources: Vec<(String, &[scenarios::ScenarioStep])> =
        Vec::with_capacity(results.len());
    for result in results {
        let (steps, rejected, unexpected) = count_outcomes(&result.steps);
        step_count += steps;
        rejected_count += rejected;
        unexpected_count += unexpected;
        trace_sources.push((result.scenario.clone(), result.steps.as_slice()));
    }
    append_record(
        "batch",
        "__batch__".to_string(),
        results.iter().all(|r| r.all_expected),
        step_count,
        rejected_count,
        unexpected_count,
        &trace_sources,
    )
}

pub fn records() -> Vec<RunRecord> {
    let guard = log().lock().unwrap_or_else(|err| err.into_inner());
    guard.records.iter().cloned().collect()
}

pub fn trace_entries() -> Vec<StepTraceEntry> {
    let guard = log().lock().unwrap_or_else(|err| err.into_inner());
    guard.trace.iter().cloned().collect()
}

/// 从可复现快照恢复进程内会话记录与步骤轨迹；序号单调递增，绝不复用旧 seq。
/// Restore in-process records and step trace from a verified snapshot without reusing seq.
pub fn restore_snapshot(records: &[RunRecord], entries: &[StepTraceEntry]) {
    let mut guard = log().lock().unwrap_or_else(|err| err.into_inner());
    guard.records.clear();
    guard.trace.clear();
    guard
        .records
        .extend(records.iter().take(MAX_RECORDS).cloned());
    guard
        .trace
        .extend(entries.iter().take(MAX_TRACE_ENTRIES).cloned());
    let max_imported_seq = records
        .iter()
        .map(|record| record.seq)
        .chain(entries.iter().map(|entry| entry.seq))
        .max()
        .unwrap_or(0);
    guard.next_seq = guard.next_seq.max(max_imported_seq.saturating_add(1));
}

pub fn report() -> SessionReport {
    let records = records();
    let total_runs = records.len();
    let passed_runs = records.iter().filter(|record| record.ok).count();
    let step_total = records.iter().map(|record| record.step_count).sum();
    let expected_rejected_total = records.iter().map(|record| record.rejected_count).sum();
    let unexpected_total = records.iter().map(|record| record.unexpected_count).sum();
    SessionReport {
        fixture_only: true,
        acceptance: "fixture_only",
        boundary: BOUNDARY,
        total_runs,
        passed_runs,
        step_total,
        expected_rejected_total,
        unexpected_total,
        records,
    }
}

pub fn validate_batch_ids(ids: &[String]) -> Result<Vec<String>, &'static str> {
    if ids.is_empty() {
        return Err("invalid_scenario");
    }
    for id in ids {
        if !scenarios::scenario_ids().contains(&id.as_str()) {
            return Err("unknown_scenario");
        }
    }
    if ids.len() > MAX_BATCH_SIZE {
        return Err("invalid_scenario");
    }
    Ok(ids.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::MutexGuard;

    fn begin() -> MutexGuard<'static, ()> {
        let guard = TEST_LOCK.lock().unwrap_or_else(|err| err.into_inner());
        reset();
        reset_seq_for_test();
        guard
    }

    fn scenario_result(id: &str) -> scenarios::ScenarioResult {
        scenarios::run_scenario(id).unwrap_or_else(|| panic!("scenario {id} must exist"))
    }

    #[test]
    fn unit_initially_empty() {
        let _guard = begin();
        assert!(records().is_empty());
        let report = report();
        assert!(report.fixture_only);
        assert_eq!(report.acceptance, "fixture_only");
        assert_eq!(report.total_runs, 0);
        assert_eq!(report.passed_runs, 0);
        assert_eq!(report.step_total, 0);
        assert_eq!(report.expected_rejected_total, 0);
        assert_eq!(report.unexpected_total, 0);
        assert!(report.records.is_empty());
    }

    #[test]
    fn unit_record_single_counts() {
        let _guard = begin();
        let result = scenario_result("origin-isolation");
        let expected_rejected = result
            .steps
            .iter()
            .filter(|step| step.outcome == "rejected")
            .count();
        let record = record_single(&result);
        assert!(record.seq >= 1);
        assert_eq!(record.kind, "single");
        assert_eq!(record.scenario, "origin-isolation");
        assert_eq!(record.ok, result.all_expected);
        assert_eq!(record.step_count, result.steps.len());
        assert_eq!(record.rejected_count, expected_rejected);
        assert_eq!(record.unexpected_count, 0);
        assert!(records().contains(&record));
        let report = report();
        assert!(report.total_runs >= 1);
        assert!(report.passed_runs >= 1);
        assert!(report.step_total >= result.steps.len());
        assert!(report.expected_rejected_total >= expected_rejected);
        assert_eq!(report.unexpected_total, 0);
    }

    #[test]
    fn unit_record_batch_aggregates() {
        let _guard = begin();
        let results: Vec<scenarios::ScenarioResult> = scenarios::scenario_ids()
            .iter()
            .map(|id| scenario_result(id))
            .collect();
        let step_total: usize = results.iter().map(|r| r.steps.len()).sum();
        let rejected_total: usize = results
            .iter()
            .map(|r| r.steps.iter().filter(|s| s.outcome == "rejected").count())
            .sum();
        let record = record_batch(&results);
        assert!(record.seq >= 1);
        assert_eq!(record.kind, "batch");
        assert_eq!(record.scenario, "__batch__");
        assert!(record.ok);
        assert_eq!(record.step_count, step_total);
        assert_eq!(record.rejected_count, rejected_total);
        assert_eq!(record.unexpected_count, 0);
        assert!(records().contains(&record));
        let report = report();
        assert!(report.total_runs >= 1);
        assert!(report.passed_runs >= 1);
        assert!(report.step_total >= step_total);
        assert!(report.expected_rejected_total >= rejected_total);
        assert_eq!(report.unexpected_total, 0);
    }

    #[test]
    fn unit_seq_monotonic() {
        let _guard = begin();
        let result = scenario_result("handoff");
        let first = record_single(&result);
        let second = record_single(&result);
        let third = record_batch(&[result]);
        assert!(first.seq >= 1);
        assert!(second.seq > first.seq);
        assert!(third.seq > second.seq);
    }

    #[test]
    fn unit_reset_keeps_seq_monotonic() {
        let _guard = begin();
        let result = scenario_result("handoff");
        let first = record_single(&result);
        let second = record_single(&result);
        assert!(second.seq > first.seq);
        reset();
        assert!(records().is_empty());
        let after = record_single(&result);
        assert!(after.seq > second.seq);
        assert!(records().contains(&after));
    }

    #[test]
    fn unit_bounded_retention() {
        let _guard = begin();
        let result = scenario_result("handoff");
        for _ in 0..70 {
            record_single(&result);
        }
        let kept = records();
        assert_eq!(kept.len(), MAX_RECORDS);
        let first = kept.first().map(|r| r.seq).expect("first kept seq");
        let last = kept.last().map(|r| r.seq).expect("last kept seq");
        assert!(first >= 7);
        assert!(last >= 70);
        assert_eq!(last - first, (MAX_RECORDS - 1) as u64);
        for pair in kept.windows(2) {
            assert_eq!(pair[1].seq, pair[0].seq + 1);
        }
        let report = report();
        assert_eq!(report.total_runs, MAX_RECORDS);
        assert_eq!(report.records.len(), MAX_RECORDS);
    }

    #[test]
    fn unit_validate_batch_ids_rejects_empty() {
        let _guard = begin();
        assert_eq!(validate_batch_ids(&[]), Err("invalid_scenario"));
    }

    #[test]
    fn unit_validate_batch_ids_rejects_unknown() {
        let _guard = begin();
        let ids = vec!["handoff".to_string(), "does-not-exist".to_string()];
        assert_eq!(validate_batch_ids(&ids), Err("unknown_scenario"));
        assert_eq!(
            validate_batch_ids(&["".to_string()]),
            Err("unknown_scenario")
        );
    }

    #[test]
    fn unit_validate_batch_ids_rejects_oversize() {
        let _guard = begin();
        let ids = vec!["handoff".to_string(); MAX_BATCH_SIZE + 1];
        assert_eq!(validate_batch_ids(&ids), Err("invalid_scenario"));
    }

    #[test]
    fn unit_validate_batch_ids_accepts_valid() {
        let _guard = begin();
        let ids: Vec<String> = scenarios::scenario_ids()
            .iter()
            .map(|id| (*id).to_string())
            .collect();
        assert_eq!(validate_batch_ids(&ids), Ok(ids));
    }

    #[test]
    fn unit_report_boundary_declaration() {
        let _guard = begin();
        let report = report();
        assert!(report.fixture_only);
        assert_eq!(report.acceptance, "fixture_only");
        assert!(!report.boundary.is_empty());
        assert!(report.boundary.contains("进程内存"));
        assert!(report.boundary.contains("重启即丢失"));
        assert!(report.boundary.contains("非持久化审计证据"));
        assert!(report.boundary.contains("in-process memory only"));
        assert!(report.boundary.contains("lost on restart"));
        assert!(report.boundary.contains("NOT durable audit evidence"));
    }

    #[test]
    fn unit_trace_captures_steps_in_order() {
        let _guard = begin();
        let first = scenario_result("origin-isolation");
        let second = scenario_result("ssrf-guard");
        let record_one = record_single(&first);
        let record_two = record_single(&second);
        let entries = trace_entries();
        assert_eq!(entries.len(), first.steps.len() + second.steps.len());
        for (step, entry) in first
            .steps
            .iter()
            .zip(entries.iter().take(first.steps.len()))
        {
            assert_eq!(entry.seq, record_one.seq);
            assert_eq!(entry.scenario, first.scenario);
            assert_eq!(entry.step, step.step);
            assert_eq!(entry.expected, step.expected);
            assert_eq!(entry.outcome, step.outcome);
            assert_eq!(entry.detail, step.detail);
        }
        for (step, entry) in second
            .steps
            .iter()
            .zip(entries.iter().skip(first.steps.len()))
        {
            assert_eq!(entry.seq, record_two.seq);
            assert_eq!(entry.scenario, second.scenario);
            assert_eq!(entry.step, step.step);
            assert_eq!(entry.expected, step.expected);
            assert_eq!(entry.outcome, step.outcome);
            assert_eq!(entry.detail, step.detail);
        }
    }

    #[test]
    fn unit_trace_batch_uses_each_result_scenario() {
        let _guard = begin();
        let results = vec![
            scenario_result("handoff"),
            scenario_result("page-ownership"),
        ];
        let record = record_batch(&results);
        let entries = trace_entries();
        assert_eq!(
            entries.len(),
            results.iter().map(|r| r.steps.len()).sum::<usize>()
        );
        let mut offset = 0;
        for result in &results {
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
    }

    #[test]
    fn unit_trace_bounded_eviction() {
        let _guard = begin();
        let result = scenario_result("origin-isolation");
        for _ in 0..70 {
            record_single(&result);
        }
        let entries = trace_entries();
        assert_eq!(entries.len(), MAX_TRACE_ENTRIES);
        for pair in entries.windows(2) {
            assert!(pair[1].seq == pair[0].seq || pair[1].seq == pair[0].seq + 1);
        }
        assert_eq!(entries.last().map(|entry| entry.seq), Some(70));
        assert!(entries.first().map(|entry| entry.seq).unwrap_or(0) > 1);
    }

    #[test]
    fn unit_reset_clears_records_and_trace() {
        let _guard = begin();
        let result = scenario_result("handoff");
        let first = record_single(&result);
        assert!(!trace_entries().is_empty());
        reset();
        assert!(records().is_empty());
        assert!(trace_entries().is_empty());
        let after = record_single(&result);
        assert!(after.seq > first.seq);
        assert_eq!(trace_entries().len(), result.steps.len());
        assert_eq!(
            trace_entries().first().map(|entry| entry.seq),
            Some(after.seq)
        );
    }

    #[test]
    fn unit_restore_snapshot_keeps_seq_monotonic() {
        let _guard = begin();
        let result = scenario_result("handoff");
        let record = record_single(&result);
        let entries = trace_entries();
        restore_snapshot(std::slice::from_ref(&record), &entries);
        assert_eq!(records(), vec![record.clone()]);
        assert_eq!(trace_entries(), entries);
        let after = record_single(&result);
        assert!(after.seq > record.seq);
        assert_eq!(
            trace_entries().last().map(|entry| entry.seq),
            Some(after.seq)
        );
    }
}
