//! 边界声明：受控进程内夹具；不是浏览器 / 无头浏览器 / 沙箱 / 安全验收；
//! 仅监听回环地址，供 AI 调用展示。
//! Boundary: controlled in-process fixture; NOT browser / headless browser /
//! sandbox / security acceptance; loopback-only listener for AI invocation display.

use crate::http::{json_escape, parse_request, Response};
use crate::scenarios;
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

fn parse_string_field(body: &str, key: &str) -> Option<String> {
    let quoted_key = format!("\"{key}\"");
    let mut rest = &body[body.find(&quoted_key)? + quoted_key.len()..];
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
