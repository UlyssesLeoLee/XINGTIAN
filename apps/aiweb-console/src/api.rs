//! 边界声明：受控进程内夹具；不是浏览器 / 无头浏览器 / 沙箱 / 安全验收；
//! 仅监听回环地址，供 AI 调用展示。
//! Boundary: controlled in-process fixture; NOT browser / headless browser /
//! sandbox / security acceptance; loopback-only listener for AI invocation display.

#[cfg(not(test))]
use crate::contract;
use crate::http::{json_escape, parse_request, Response};
use crate::scenarios;
use crate::session;
#[cfg(not(test))]
use crate::transcript;
use aiweb_core::action::FixturePage;
use aiweb_core::action_status::ActionStatus;
use aiweb_core::capability_manifest::CapabilityManifest;
use aiweb_core::effects::{BusinessOutcome, Effect, EffectState};
use aiweb_core::state::{Dependency, Precondition};
use aiweb_core::task::{EffectClass, EffectsState, Task, TaskSpec};

const JSON_CONTENT_TYPE: &str = "application/json; charset=utf-8";

fn json_response(status: u16, reason: &'static str, body: String) -> Response {
    Response {
        status,
        reason,
        content_type: JSON_CONTENT_TYPE,
        body,
    }
}

fn error_response(status: u16, reason: &'static str, code: &str) -> Response {
    json_response(
        status,
        reason,
        format!("{{\"ok\":false,\"error\":\"{}\"}}", json_escape(code)),
    )
}

pub fn handle_request(raw: &str) -> Response {
    let Some(request) = parse_request(raw) else {
        return error_response(400, "Bad Request", "malformed_request");
    };
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => Response {
            status: 200,
            reason: "OK",
            content_type: "text/html; charset=utf-8",
            body: crate::ui::page_html().to_string(),
        },
        ("GET", "/api/health") => json_response(
            200,
            "OK",
            "{\"status\":\"ok\",\"engine\":\"fixture-console\",\"acceptance\":\"fixture_only\"}"
                .into(),
        ),
        ("GET", "/api/capabilities") => capabilities_json(),
        ("POST", "/api/invoke") => invoke(&request.body),
        ("GET", "/api/scenarios") => scenarios_list_json(),
        ("POST", "/api/run") => run_scenario_route(&request.body),
        ("POST", "/api/run-batch") => run_batch_route(&request.body),
        ("GET", path) if path.starts_with("/api/runs?") => runs_query_json(path),
        ("GET", "/api/runs") => runs_json(),
        ("GET", "/api/report") => report_json(),
        ("POST", "/api/reset") => reset_route(),
        ("GET", "/api/contract") => json_response(200, "OK", contract::contract_json()),
        ("GET", "/api/transcript") => json_response(200, "OK", transcript::transcript_json()),
        ("POST", "/api/compare") => compare_route(&request.body),
        _ => error_response(404, "Not Found", "not_found"),
    }
}

fn capabilities_json() -> Response {
    let manifest = CapabilityManifest::current();
    let entries: Vec<String> = manifest
        .entries
        .iter()
        .map(|entry| {
            format!(
                "{{\"feature_id\":\"{}\",\"version\":\"{}\",\"behavior_level\":\"{}\",\"oracle_test_id\":\"{}\",\"limitations\":\"{}\"}}",
                json_escape(entry.feature_id),
                json_escape(entry.version),
                json_escape(entry.behavior_level.as_str()),
                json_escape(entry.oracle_test_id),
                json_escape(entry.limitations)
            )
        })
        .collect();
    json_response(200, "OK", format!("[{}]", entries.join(",")))
}

fn scenarios_list_json() -> Response {
    let entries: Vec<String> = scenarios::scenario_ids()
        .iter()
        .map(|id| {
            let title = scenarios::scenario_title(id).unwrap_or("");
            format!(
                "{{\"id\":\"{}\",\"title\":\"{}\"}}",
                json_escape(id),
                json_escape(title)
            )
        })
        .collect();
    json_response(200, "OK", format!("[{}]", entries.join(",")))
}

fn run_scenario_route(body: &str) -> Response {
    let Some(scenario) = parse_string_field(body, "scenario") else {
        return error_response(400, "Bad Request", "invalid_scenario");
    };
    let Some(result) = scenarios::run_scenario(&scenario) else {
        return error_response(400, "Bad Request", "unknown_scenario");
    };
    session::record_single(&result);
    let steps: Vec<String> = result
        .steps
        .iter()
        .map(|step| {
            format!(
                "{{\"step\":\"{}\",\"expected\":\"{}\",\"outcome\":\"{}\",\"detail\":\"{}\"}}",
                json_escape(&step.step),
                json_escape(step.expected),
                json_escape(step.outcome),
                json_escape(&step.detail)
            )
        })
        .collect();
    json_response(
        200,
        "OK",
        format!(
            "{{\"scenario\":\"{}\",\"title\":\"{}\",\"ok\":{},\"steps\":[{}]}}",
            json_escape(&result.scenario),
            json_escape(&result.title),
            result.all_expected,
            steps.join(",")
        ),
    )
}

fn parse_command(body: &str) -> Option<String> {
    let key = "\"command\"";
    let mut rest = &body[body.find(key)? + key.len()..];
    rest = rest.trim_start().strip_prefix(':')?.trim_start();
    rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if out.is_empty() {
                    return None;
                }
                return Some(out);
            }
            '\\' => match chars.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                _ => return None,
            },
            c if c.is_control() => return None,
            c => out.push(c),
        }
    }
    None
}

fn parse_json_string(rest: &str) -> Option<(String, &str)> {
    let rest = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, c)) = chars.next() {
        match c {
            '"' => {
                if out.is_empty() {
                    return None;
                }
                return Some((out, &rest[idx + 1..]));
            }
            '\\' => match chars.next()?.1 {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                _ => return None,
            },
            c if c.is_control() => return None,
            c => out.push(c),
        }
    }
    None
}

fn parse_string_field(body: &str, key: &str) -> Option<String> {
    let quoted_key = format!("\"{key}\"");
    let mut rest = &body[body.find(&quoted_key)? + quoted_key.len()..];
    rest = rest.trim_start().strip_prefix(':')?.trim_start();
    parse_json_string(rest).map(|(value, _)| value)
}

fn valid_array_tail(after_close: &str) -> bool {
    let tail = after_close.trim();
    if tail.is_empty() || tail == "}" {
        return true;
    }
    if let Some(rest) = tail.strip_prefix(',') {
        let rest = rest.trim_start();
        return rest.starts_with('"') && rest.contains(':');
    }
    false
}

fn parse_string_array_field(body: &str, key: &str) -> Option<Vec<String>> {
    let quoted_key = format!("\"{key}\"");
    let mut rest = &body[body.find(&quoted_key)? + quoted_key.len()..];
    rest = rest
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('[')?;
    let mut items = Vec::new();
    let mut expect_item = true;
    loop {
        rest = rest.trim_start();
        if let Some(after_close) = rest.strip_prefix(']') {
            if !valid_array_tail(after_close) || (!items.is_empty() && expect_item) {
                return None;
            }
            return Some(items);
        }
        if !expect_item {
            rest = rest.strip_prefix(',')?;
            expect_item = true;
            continue;
        }
        let (item, tail) = parse_json_string(rest)?;
        items.push(item);
        rest = tail;
        expect_item = false;
    }
}

fn parse_bool_field(body: &str, key: &str) -> Option<bool> {
    let quoted_key = format!("\"{key}\"");
    let mut rest = &body[body.find(&quoted_key)? + quoted_key.len()..];
    rest = rest.trim_start().strip_prefix(':')?.trim_start();
    for (literal, value) in [("true", true), ("false", false)] {
        if let Some(after) = rest.strip_prefix(literal) {
            let after = after.trim_start();
            if after.is_empty() || after.starts_with(',') || after.starts_with('}') {
                return Some(value);
            }
        }
    }
    None
}

fn scenario_entry_json(result: &scenarios::ScenarioResult) -> String {
    let steps: Vec<String> = result
        .steps
        .iter()
        .map(|step| {
            format!(
                "{{\"step\":\"{}\",\"expected\":\"{}\",\"outcome\":\"{}\",\"detail\":\"{}\"}}",
                json_escape(&step.step),
                json_escape(step.expected),
                json_escape(step.outcome),
                json_escape(&step.detail)
            )
        })
        .collect();
    format!(
        "{{\"scenario\":\"{}\",\"title\":\"{}\",\"ok\":{},\"steps\":[{}]}}",
        json_escape(&result.scenario),
        json_escape(&result.title),
        result.all_expected,
        steps.join(",")
    )
}

fn run_record_json(record: &session::RunRecord) -> String {
    format!(
        "{{\"seq\":{},\"kind\":\"{}\",\"scenario\":\"{}\",\"ok\":{},\"step_count\":{},\"rejected_count\":{},\"unexpected_count\":{}}}",
        record.seq,
        json_escape(record.kind),
        json_escape(&record.scenario),
        record.ok,
        record.step_count,
        record.rejected_count,
        record.unexpected_count
    )
}

fn run_batch_route(body: &str) -> Response {
    let ids = if parse_bool_field(body, "all") == Some(true) {
        scenarios::scenario_ids()
            .iter()
            .map(|id| (*id).to_string())
            .collect()
    } else {
        let Some(ids) = parse_string_array_field(body, "scenarios") else {
            return error_response(400, "Bad Request", "invalid_scenario");
        };
        ids
    };
    let ids = match session::validate_batch_ids(&ids) {
        Ok(ids) => ids,
        Err(code) => return error_response(400, "Bad Request", code),
    };
    let mut results = Vec::with_capacity(ids.len());
    for id in &ids {
        if let Some(result) = scenarios::run_scenario(id) {
            results.push(result);
        }
    }
    let record = session::record_batch(&results);
    let entries: Vec<String> = results.iter().map(scenario_entry_json).collect();
    json_response(
        200,
        "OK",
        format!(
            "{{\"ok\":true,\"batch_id\":\"batch-{}\",\"count\":{},\"results\":[{}]}}",
            record.seq,
            results.len(),
            entries.join(",")
        ),
    )
}

fn runs_json() -> Response {
    let entries: Vec<String> = session::records().iter().map(run_record_json).collect();
    json_response(200, "OK", format!("[{}]", entries.join(",")))
}

fn runs_query_json(path: &str) -> Response {
    let Ok((kind, limit)) = transcript::parse_runs_query(path) else {
        return error_response(400, "Bad Request", "invalid_query");
    };
    let Ok(records) = transcript::filter_runs(kind, limit) else {
        return error_response(400, "Bad Request", "invalid_query");
    };
    let entries: Vec<String> = records.iter().map(run_record_json).collect();
    json_response(200, "OK", format!("[{}]", entries.join(",")))
}

fn parse_compare_digest(body: &str) -> Option<String> {
    let digest = parse_string_field(body, "digest")?;
    let quoted_key = "\"digest\"";
    let mut rest = &body[body.find(quoted_key)? + quoted_key.len()..];
    rest = rest.trim_start().strip_prefix(':')?.trim_start();
    let (_, tail) = parse_json_string(rest)?;
    if !valid_array_tail(tail) {
        return None;
    }
    Some(digest)
}

fn compare_route(body: &str) -> Response {
    let Some(digest) = parse_compare_digest(body) else {
        return error_response(400, "Bad Request", "invalid_digest");
    };
    if !contract::is_sha256_hex(&digest) {
        return error_response(400, "Bad Request", "invalid_digest");
    }
    json_response(200, "OK", transcript::compare_json(&digest))
}

fn report_json() -> Response {
    let report = session::report();
    let entries: Vec<String> = report.records.iter().map(run_record_json).collect();
    json_response(
        200,
        "OK",
        format!(
            r#"{{"fixture_only":true,"acceptance":"{}","boundary":"{}","total_runs":{},"passed_runs":{},"step_total":{},"expected_rejected_total":{},"unexpected_total":{},"records":[{}]}}"#,
            json_escape(report.acceptance),
            json_escape(report.boundary),
            report.total_runs,
            report.passed_runs,
            report.step_total,
            report.expected_rejected_total,
            report.unexpected_total,
            entries.join(",")
        ),
    )
}

fn reset_route() -> Response {
    session::reset();
    json_response(200, "OK", "{\"ok\":true,\"reset\":true}".into())
}

fn invoke(body: &str) -> Response {
    let Some(command) = parse_command(body) else {
        return error_response(400, "Bad Request", "invalid_command");
    };
    let output = match command.as_str() {
        "capabilities" => capabilities_lines(),
        "demo" => demo_lines(),
        "task-demo" => task_demo_lines(),
        "status-demo" => status_demo_lines(),
        _ => return error_response(400, "Bad Request", "unknown_command"),
    };
    let items: Vec<String> = output
        .iter()
        .map(|line| format!("\"{}\"", json_escape(line)))
        .collect();
    json_response(
        200,
        "OK",
        format!(
            "{{\"command\":\"{}\",\"ok\":true,\"output\":[{}]}}",
            json_escape(&command),
            items.join(",")
        ),
    )
}

fn capabilities_lines() -> Vec<String> {
    let manifest = CapabilityManifest::current();
    let mut lines = vec![format!(
        "engine_id={} backend={} engine_version={} protocol_version={}",
        manifest.engine_id, manifest.backend, manifest.engine_version, manifest.protocol_version
    )];
    lines.push(format!(
        "supported={} unsupported={}",
        manifest.supported_count(),
        manifest.unsupported_count()
    ));
    for entry in &manifest.entries {
        lines.push(format!(
            "{}|{}|{}|{}|{}",
            entry.feature_id,
            entry.version,
            entry.behavior_level.as_str(),
            entry.oracle_test_id,
            entry.limitations
        ));
    }
    lines
}

fn demo_lines() -> Vec<String> {
    let page = FixturePage::new();
    page.insert("#query", "old");
    let snapshot = page.snapshot();
    let precondition = Precondition {
        expected: snapshot.version,
        read_footprint: vec![
            Dependency::FormValue,
            Dependency::DomTree,
            Dependency::Policy,
        ],
    };
    let first = page.fill_cas("#query", "agent-A", &precondition);
    let first_label = if first.is_ok() {
        "accepted"
    } else {
        "rejected"
    };
    let second = page.fill_cas("#query", "agent-B", &precondition);
    vec![format!(
        "native_fixture_demo={{first:{first_label},second:{second:?},dispatch_count:{}}}",
        page.dispatch_count()
    )]
}

fn task_demo_lines() -> Vec<String> {
    let spec = TaskSpec {
        task_id: "task-01".into(),
        owner_agent: "agent-A".into(),
        priority: 5,
        idempotency_key: "key-01".into(),
        deadline: None,
        effect_class: EffectClass::SideEffect,
    };
    let Ok(mut task) = Task::new(spec) else {
        return vec!["task_demo_error=invalid_spec".into()];
    };
    if let Err(err) = task.admit() {
        return vec![format!("task_demo_error={err:?}")];
    }
    if let Err(err) = task.mark_effects(EffectsState::Uncertain, false) {
        return vec![format!("task_demo_error={err:?}")];
    }
    if let Err(err) = task.cancel() {
        return vec![format!("task_demo_error={err:?}")];
    }
    let final_status = task.final_status();
    vec![format!(
        "task_demo={{lifecycle:{:?},effects_state:{:?},retry_safe:{}}}",
        final_status.lifecycle, final_status.effects_state, final_status.retry_safe
    )]
}

fn status_demo_lines() -> Vec<String> {
    let effect = Effect {
        id: "e-1".into(),
        action_id: "act-1".into(),
        state: EffectState::ConfirmedTransport,
        business: BusinessOutcome::Unverified,
        attempts: 1,
    };
    match ActionStatus::from_effect(&effect, "aiweb-native") {
        Ok(status) => vec![status.to_json()],
        Err(err) => vec![format!("status_demo_error={err:?}")],
    }
}

// Integration-test crates include this file via `#[path]` without declaring root
// `contract` / `transcript` modules. Under `cfg(test)` we therefore bind those
// names inside `api` itself (reusing contract.rs verbatim; transcript mirrors
// src/transcript.rs with `super::contract` instead of `crate::contract`).
#[cfg(test)]
#[allow(clippy::duplicate_mod)]
#[path = "contract.rs"]
mod contract;

#[cfg(test)]
mod transcript {
    #![allow(dead_code)]

    use super::contract::{sha256_hex, CONTRACT_BOUNDARY, CONTRACT_VERSION};
    use crate::http::json_escape;
    use crate::session::{records, RunRecord};

    const DIGEST_SCOPE: &str =
        "reproducibility checksum of in-process session; NOT durable audit evidence";

    fn run_record_json(record: &RunRecord) -> String {
        format!(
            "{{\"seq\":{},\"kind\":\"{}\",\"scenario\":\"{}\",\"ok\":{},\"step_count\":{},\"rejected_count\":{},\"unexpected_count\":{}}}",
            record.seq,
            json_escape(record.kind),
            json_escape(&record.scenario),
            record.ok,
            record.step_count,
            record.rejected_count,
            record.unexpected_count
        )
    }

    pub fn canonical_payload() -> String {
        let entries: Vec<String> = records().iter().map(run_record_json).collect();
        format!(
            r#"{{"contract_version":"{}","records":[{}]}}"#,
            json_escape(CONTRACT_VERSION),
            entries.join(",")
        )
    }

    pub fn transcript_digest() -> String {
        sha256_hex(&canonical_payload())
    }

    pub fn transcript_json() -> String {
        let records = records();
        let record_count = records.len();
        let entries: Vec<String> = records.iter().map(run_record_json).collect();
        let canonical = canonical_payload();
        let digest = sha256_hex(&canonical);
        format!(
            r#"{{"fixture_only":true,"acceptance":"fixture_only","boundary":"{}","digest_algorithm":"sha256","digest_scope":"{}","digest":"{}","canonical":"{}","record_count":{},"records":[{}]}}"#,
            json_escape(CONTRACT_BOUNDARY),
            json_escape(DIGEST_SCOPE),
            json_escape(&digest),
            json_escape(&canonical),
            record_count,
            entries.join(",")
        )
    }

    pub fn compare_json(expected_digest: &str) -> String {
        let actual = transcript_digest();
        let matched = expected_digest == actual;
        format!(
            r#"{{"fixture_only":true,"boundary":"{}","expected":"{}","actual":"{}","match":{}}}"#,
            json_escape(CONTRACT_BOUNDARY),
            json_escape(expected_digest),
            json_escape(&actual),
            matched
        )
    }

    pub fn parse_runs_query(path: &str) -> Result<(Option<&str>, Option<usize>), &'static str> {
        if path == "/api/runs" {
            return Ok((None, None));
        }
        let query = path.strip_prefix("/api/runs?").ok_or("invalid_query")?;
        if query.is_empty() {
            return Err("invalid_query");
        }
        let mut kind: Option<&str> = None;
        let mut limit: Option<usize> = None;
        for part in query.split('&') {
            let (key, value) = part.split_once('=').ok_or("invalid_query")?;
            if value.is_empty() {
                return Err("invalid_query");
            }
            match key {
                "kind" => {
                    if kind.is_some() || (value != "single" && value != "batch") {
                        return Err("invalid_query");
                    }
                    kind = Some(value);
                }
                "limit" => {
                    if limit.is_some()
                        || value.starts_with('0')
                        || !value.bytes().all(|b| b.is_ascii_digit())
                    {
                        return Err("invalid_query");
                    }
                    let parsed = value.parse::<usize>().map_err(|_| "invalid_query")?;
                    if !(1..=64).contains(&parsed) {
                        return Err("invalid_query");
                    }
                    limit = Some(parsed);
                }
                _ => return Err("invalid_query"),
            }
        }
        Ok((kind, limit))
    }

    pub fn filter_runs(
        kind: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Vec<RunRecord>, &'static str> {
        if let Some(kind) = kind {
            if kind != "single" && kind != "batch" {
                return Err("invalid_query");
            }
        }
        let mut result: Vec<RunRecord> = records()
            .into_iter()
            .filter(|record| match kind {
                Some(expected) => record.kind == expected,
                None => true,
            })
            .collect();
        if let Some(limit) = limit {
            result.truncate(limit);
        }
        Ok(result)
    }
}
