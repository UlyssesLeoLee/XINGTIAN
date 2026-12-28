//! 边界声明（中文）：受控进程内夹具（controlled in-process fixture）批量场景 API 回归测试；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 持久化审计验收证据。仅在进程内存中执行
//! 既有 `aiweb-core` 夹具编排，不联网、不读写文件系统、不启动进程或线程。
//!
//! Boundary (English): controlled in-process fixture batch scenario API regression tests;
//! NOT browser / headless browser / sandbox / security / durable audit acceptance evidence.
//! Session state lives in process memory only and is lost on restart.

#[path = "../src/api.rs"]
mod api;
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
#[path = "../src/ui.rs"]
mod ui;

use api::handle_request;
use http::render_response;

fn get_request(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
}

fn post_request(path: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    )
}

fn scenario_result(id: &str) -> scenarios::ScenarioResult {
    match scenarios::run_scenario(id) {
        Some(result) => result,
        None => panic!("scenario {id} must exist"),
    }
}

fn aggregate(ids: &[&str]) -> (usize, usize, usize) {
    let mut steps = 0;
    let mut rejected = 0;
    let mut unexpected = 0;
    for id in ids {
        let result = scenario_result(id);
        steps += result.steps.len();
        rejected += result
            .steps
            .iter()
            .filter(|step| step.outcome == "rejected")
            .count();
        unexpected += result
            .steps
            .iter()
            .filter(|step| step.outcome == "unexpected")
            .count();
    }
    (steps, rejected, unexpected)
}

#[test]
fn red_p7_01_api_run_appends_record() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let response = handle_request(&post_request(
        "/api/run",
        "{\"scenario\":\"origin-isolation\"}",
    ));
    assert_eq!(response.status, 200);
    assert_eq!(response.reason, "OK");
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    assert!(
        response.body.contains("\"ok\":true"),
        "body: {}",
        response.body
    );

    let result = scenario_result("origin-isolation");
    let rejected = result
        .steps
        .iter()
        .filter(|step| step.outcome == "rejected")
        .count();
    let unexpected = result
        .steps
        .iter()
        .filter(|step| step.outcome == "unexpected")
        .count();
    let runs = handle_request(&get_request("/api/runs"));
    assert_eq!(runs.status, 200);
    assert_eq!(runs.content_type, "application/json; charset=utf-8");
    assert_eq!(
        runs.body,
        format!(
            "[{{\"seq\":1,\"kind\":\"single\",\"scenario\":\"origin-isolation\",\"ok\":true,\"step_count\":{},\"rejected_count\":{},\"unexpected_count\":{}}}]",
            result.steps.len(),
            rejected,
            unexpected
        )
    );
}

#[test]
fn red_p7_01_api_batch_all_runs_eight() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let response = handle_request(&post_request("/api/run-batch", "{\"all\":true}"));
    assert_eq!(response.status, 200);
    assert_eq!(response.reason, "OK");
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    let body = response.body.as_str();
    assert!(body.contains("\"ok\":true"), "body: {body}");
    assert!(body.contains("\"batch_id\":\"batch-1\""), "body: {body}");
    assert!(body.contains("\"count\":8"), "body: {body}");
    assert_eq!(body.matches("\"ok\":true").count(), 9, "body: {body}");

    let ids = scenarios::scenario_ids();
    assert_eq!(ids.len(), 8);
    let mut previous = 0usize;
    for id in ids {
        let pos = body
            .find(&format!("\"scenario\":\"{id}\""))
            .unwrap_or_else(|| panic!("missing {id} in batch body: {body}"));
        assert!(pos > previous, "scenario {id} out of order: {body}");
        previous = pos;
    }

    let runs = handle_request(&get_request("/api/runs"));
    assert_eq!(runs.status, 200);
    assert_eq!(
        runs.body.matches("\"seq\":").count(),
        1,
        "body: {}",
        runs.body
    );
    let (step_total, rejected_total, unexpected_total) = aggregate(ids);
    assert_eq!(
        runs.body,
        format!(
            "[{{\"seq\":1,\"kind\":\"batch\",\"scenario\":\"__batch__\",\"ok\":true,\"step_count\":{step_total},\"rejected_count\":{rejected_total},\"unexpected_count\":{unexpected_total}}}]"
        )
    );
}

#[test]
fn red_p7_01_api_batch_explicit_ids() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let response = handle_request(&post_request(
        "/api/run-batch",
        "{\"scenarios\":[\"handoff\",\"page-ownership\"]}",
    ));
    assert_eq!(response.status, 200);
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    let body = response.body.as_str();
    assert!(body.contains("\"ok\":true"), "body: {body}");
    assert!(body.contains("\"batch_id\":\"batch-1\""), "body: {body}");
    assert!(body.contains("\"count\":2"), "body: {body}");
    assert_eq!(body.matches("\"ok\":true").count(), 3, "body: {body}");
    let handoff = body
        .find("\"scenario\":\"handoff\"")
        .expect("handoff entry");
    let ownership = body
        .find("\"scenario\":\"page-ownership\"")
        .expect("page-ownership entry");
    assert!(handoff < ownership, "body: {body}");

    let runs = handle_request(&get_request("/api/runs"));
    let (step_total, rejected_total, unexpected_total) = aggregate(&["handoff", "page-ownership"]);
    assert_eq!(
        runs.body,
        format!(
            "[{{\"seq\":1,\"kind\":\"batch\",\"scenario\":\"__batch__\",\"ok\":true,\"step_count\":{step_total},\"rejected_count\":{rejected_total},\"unexpected_count\":{unexpected_total}}}]"
        )
    );
}

#[test]
fn red_p7_01_api_batch_unknown_scenario_400() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let response = handle_request(&post_request(
        "/api/run-batch",
        "{\"scenarios\":[\"origin-isolation\",\"does-not-exist\"]}",
    ));
    assert_eq!(response.status, 400);
    assert_eq!(response.reason, "Bad Request");
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    assert_eq!(
        response.body,
        "{\"ok\":false,\"error\":\"unknown_scenario\"}"
    );
    let runs = handle_request(&get_request("/api/runs"));
    assert_eq!(runs.status, 200);
    assert_eq!(runs.body, "[]");
}

#[test]
fn red_p7_01_api_batch_invalid_input_400() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let nine = "[\"handoff\",\"handoff\",\"handoff\",\"handoff\",\"handoff\",\"handoff\",\"handoff\",\"handoff\",\"handoff\"]";
    let bodies = [
        "{}".to_string(),
        "{\"scenarios\":[]}".to_string(),
        "{\"all\":false}".to_string(),
        format!("{{\"scenarios\":{nine}}}"),
        "{\"scenarios\":[\"\"]}".to_string(),
        "{\"scenarios\":[\"handoff\",]}".to_string(),
        "{\"scenarios\":[\"handoff\"]} trailing".to_string(),
        "{\"all\":\"true\"}".to_string(),
    ];
    for body in bodies {
        let response = handle_request(&post_request("/api/run-batch", &body));
        assert_eq!(response.status, 400, "case: {body}");
        assert_eq!(response.reason, "Bad Request", "case: {body}");
        assert_eq!(
            response.body, "{\"ok\":false,\"error\":\"invalid_scenario\"}",
            "case: {body}"
        );
    }
    let runs = handle_request(&get_request("/api/runs"));
    assert_eq!(runs.body, "[]");
}

#[test]
fn red_p7_01_api_runs_and_report_shape() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    let single = handle_request(&post_request(
        "/api/run",
        "{\"scenario\":\"origin-isolation\"}",
    ));
    assert_eq!(single.status, 200);
    let batch = handle_request(&post_request("/api/run-batch", "{\"all\":true}"));
    assert_eq!(batch.status, 200);

    let runs = handle_request(&get_request("/api/runs"));
    assert_eq!(runs.status, 200);
    assert_eq!(runs.content_type, "application/json; charset=utf-8");
    assert!(!runs.body.contains('\n'), "body: {}", runs.body);
    assert_eq!(
        runs.body.matches("\"seq\":").count(),
        2,
        "body: {}",
        runs.body
    );
    assert!(runs.body.contains("\"seq\":1,\"kind\":\"single\""));
    assert!(runs.body.contains("\"seq\":2,\"kind\":\"batch\""));
    let first = runs.body.find("\"seq\":1").expect("seq 1");
    let second = runs.body.find("\"seq\":2").expect("seq 2");
    assert!(first < second, "body: {}", runs.body);

    let report = handle_request(&get_request("/api/report"));
    assert_eq!(report.status, 200);
    assert_eq!(report.reason, "OK");
    assert_eq!(report.content_type, "application/json; charset=utf-8");
    assert!(!report.body.contains('\n'), "body: {}", report.body);
    for expected in [
        "\"fixture_only\":true",
        "\"acceptance\":\"fixture_only\"",
        "\"boundary\":\"",
        "\"total_runs\":2",
        "\"passed_runs\":2",
        "\"step_total\":",
        "\"expected_rejected_total\":",
        "\"unexpected_total\":0",
        "\"records\":[",
    ] {
        assert!(
            report.body.contains(expected),
            "missing {expected} in {}",
            report.body
        );
    }
    assert!(report.body.contains("进程内存"), "body: {}", report.body);
    assert!(
        report.body.contains("NOT durable audit evidence"),
        "body: {}",
        report.body
    );
}

#[test]
fn red_p7_01_api_reset_clears_records() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    assert_eq!(
        handle_request(&post_request("/api/run", "{\"scenario\":\"handoff\"}")).status,
        200
    );
    assert_eq!(
        handle_request(&post_request("/api/run", "{\"scenario\":\"handoff\"}")).status,
        200
    );
    let reset = handle_request(&post_request("/api/reset", ""));
    assert_eq!(reset.status, 200);
    assert_eq!(reset.reason, "OK");
    assert_eq!(reset.content_type, "application/json; charset=utf-8");
    assert_eq!(reset.body, "{\"ok\":true,\"reset\":true}");

    let runs = handle_request(&get_request("/api/runs"));
    assert_eq!(runs.body, "[]");
    let report = handle_request(&get_request("/api/report"));
    assert!(
        report.body.contains("\"total_runs\":0"),
        "body: {}",
        report.body
    );

    assert_eq!(
        handle_request(&post_request("/api/run", "{\"scenario\":\"handoff\"}")).status,
        200
    );
    let after = handle_request(&get_request("/api/runs"));
    assert_eq!(
        after.body.matches("\"seq\":").count(),
        1,
        "body: {}",
        after.body
    );
    assert!(after.body.contains("\"seq\":3,"), "body: {}", after.body);
    assert!(!after.body.contains("\"seq\":1,"), "body: {}", after.body);
    assert!(!after.body.contains("\"seq\":2,"), "body: {}", after.body);
}

#[test]
fn red_p7_01_api_batch_route_guards() {
    let _guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    for (method, path) in [
        ("GET", "/api/run-batch"),
        ("POST", "/api/runs"),
        ("POST", "/api/report"),
        ("GET", "/api/reset"),
    ] {
        let raw = if method == "POST" {
            post_request(path, "{}")
        } else {
            get_request(path)
        };
        let response = handle_request(&raw);
        assert_eq!(response.status, 404, "case: {method} {path}");
        assert_eq!(response.reason, "Not Found", "case: {method} {path}");
        assert_eq!(
            response.body, "{\"ok\":false,\"error\":\"not_found\"}",
            "case: {method} {path}"
        );
        assert!(
            render_response(&response).starts_with("HTTP/1.1 404 Not Found\r\n"),
            "case: {method} {path}"
        );
    }

    let oversized = format!("{{\"scenarios\":[\"{}\"]}}", "a".repeat(65_536));
    let raw = post_request("/api/run-batch", &oversized);
    assert!(raw.len() > 65_536);
    let response = handle_request(&raw);
    assert_eq!(response.status, 400);
    assert_eq!(response.reason, "Bad Request");
    assert_eq!(
        response.body,
        "{\"ok\":false,\"error\":\"malformed_request\"}"
    );

    let home = handle_request(&get_request("/"));
    assert_eq!(home.status, 200);
    assert_eq!(home.content_type, "text/html; charset=utf-8");
    assert!(home.body == ui::page_html());
    assert!(home.body.contains("<title>AIWEB fixture console</title>"));
}
