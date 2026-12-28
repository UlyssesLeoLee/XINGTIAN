//! 边界声明：受控进程内夹具；不是浏览器 / 无头浏览器 / 沙箱 / 安全验收；
//! 仅监听回环地址，供 AI 调用展示。
//! Boundary: controlled in-process fixture; NOT browser / headless browser /
//! sandbox / security acceptance; loopback-only listener for AI invocation display.
//!
//! The console is a binary-only crate, so the modules under test are included
//! by path into this integration-test crate; no process/network is started.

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

fn begin() -> std::sync::MutexGuard<'static, ()> {
    let guard = session::TEST_LOCK
        .lock()
        .unwrap_or_else(|err| err.into_inner());
    session::reset();
    session::reset_seq_for_test();
    guard
}

#[test]
fn red_p5_01_health_ok() {
    let _guard = begin();
    let response = handle_request("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert_eq!(response.status, 200);
    assert_eq!(response.reason, "OK");
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    assert_eq!(
        response.body,
        "{\"status\":\"ok\",\"engine\":\"fixture-console\",\"acceptance\":\"fixture_only\"}"
    );
}

#[test]
fn red_p5_01_unknown_command_400() {
    let _guard = begin();
    let response =
        handle_request("POST /api/invoke HTTP/1.1\r\n\r\n{\"command\":\"no-such-command\"}");
    assert_eq!(response.status, 400);
    assert_eq!(response.reason, "Bad Request");
    assert_eq!(
        response.body,
        "{\"ok\":false,\"error\":\"unknown_command\"}"
    );
}

#[test]
fn red_p5_01_invalid_command_400() {
    let _guard = begin();
    let missing = handle_request("POST /api/invoke HTTP/1.1\r\n\r\n{\"other\":1}");
    assert_eq!(missing.status, 400);
    assert_eq!(missing.body, "{\"ok\":false,\"error\":\"invalid_command\"}");

    let empty = handle_request("POST /api/invoke HTTP/1.1\r\n\r\n{\"command\":\"\"}");
    assert_eq!(empty.status, 400);
    assert_eq!(empty.body, "{\"ok\":false,\"error\":\"invalid_command\"}");
}

#[test]
fn red_p5_01_capabilities_json_shape() {
    let _guard = begin();
    let response = handle_request("GET /api/capabilities HTTP/1.1\r\n\r\n");
    assert_eq!(response.status, 200);
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    let body = response.body.as_str();
    assert!(body.starts_with('[') && body.ends_with(']'), "body: {body}");

    let expected = aiweb_core::capability_manifest::CapabilityManifest::current()
        .entries
        .len();
    assert_eq!(body.matches("\"feature_id\"").count(), expected);
    for key in [
        "feature_id",
        "version",
        "behavior_level",
        "oracle_test_id",
        "limitations",
    ] {
        assert!(body.contains(&format!("\"{key}\"")), "missing key {key}");
    }
    assert!(body.contains("\"behavior_level\":\"fixture_poc_only\""));
    assert!(body.contains("\"behavior_level\":\"unsupported\""));
}

#[test]
fn red_p5_01_capabilities_command_output() {
    let _guard = begin();
    let response =
        handle_request("POST /api/invoke HTTP/1.1\r\n\r\n{\"command\":\"capabilities\"}");
    assert_eq!(response.status, 200);
    assert!(response.body.contains("\"command\":\"capabilities\""));
    assert!(response.body.contains("\"ok\":true"));
    assert!(response.body.contains("engine_id=aiweb-native-fixture"));
    assert!(response.body.contains("fixture_strict_cas"));
    assert!(response.body.contains("html5_parser"));
}

#[test]
fn red_p5_01_demo_dispatch_count() {
    let _guard = begin();
    let response = handle_request("POST /api/invoke HTTP/1.1\r\n\r\n{\"command\":\"demo\"}");
    assert_eq!(response.status, 200);
    assert!(response.body.contains("\"command\":\"demo\""));
    assert!(response.body.contains("\"ok\":true"));
    assert!(response.body.contains("first:accepted"));
    assert!(response.body.contains("second:Err(StaleSnapshot)"));
    assert!(response.body.contains("dispatch_count:1"));
}

#[test]
fn red_p5_01_task_demo_lifecycle() {
    let _guard = begin();
    let response = handle_request("POST /api/invoke HTTP/1.1\r\n\r\n{\"command\":\"task-demo\"}");
    assert_eq!(response.status, 200);
    assert!(response.body.contains("\"command\":\"task-demo\""));
    assert!(response.body.contains("\"ok\":true"));
    assert!(response.body.contains("lifecycle:Cancelled"));
    assert!(response.body.contains("effects_state:Uncertain"));
    assert!(response.body.contains("retry_safe:false"));
}

#[test]
fn red_p5_01_status_demo_json() {
    let _guard = begin();
    let response = handle_request("POST /api/invoke HTTP/1.1\r\n\r\n{\"command\":\"status-demo\"}");
    assert_eq!(response.status, 200);
    assert!(response.body.contains("\"command\":\"status-demo\""));
    assert!(response.body.contains("\"ok\":true"));
    assert!(response.body.contains("aiweb/v1"));
    assert!(response.body.contains("act-1"));
    assert!(response.body.contains("confirmed_transport"));
    assert!(response.body.contains("unverified"));
    assert!(response.body.contains("\\\"retry_safe\\\":false"));
}

#[test]
fn red_p5_01_malformed_request_rejected() {
    let _guard = begin();
    for raw in [
        "",
        "\r\n\r\n",
        "NOT_A_REQUEST\r\n\r\n",
        "GET relative/path HTTP/1.1\r\n\r\n",
        "GET / HTTP/2.0\r\n\r\n",
        "GET / HTTP/1.1",
        "GET / HTTP/1.0\r\n\r\n",
        "GET / HTTP/1.1\r\nHeaderWithNoColon\r\n\r\n",
    ] {
        let response = handle_request(raw);
        assert_eq!(response.status, 400, "case: {raw:?}");
        assert_eq!(
            response.body, "{\"ok\":false,\"error\":\"malformed_request\"}",
            "case: {raw:?}"
        );
    }
}

#[test]
fn red_p5_01_response_headers() {
    let _guard = begin();
    let response = handle_request("GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert_eq!(response.status, 200);
    assert_eq!(response.reason, "OK");
    assert_eq!(response.content_type, "text/html; charset=utf-8");
    assert_eq!(response.body.as_str(), ui::page_html());

    let rendered = render_response(&response);
    assert!(rendered.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(rendered.contains("\r\nContent-Type: text/html; charset=utf-8\r\n"));
    assert!(rendered.contains(&format!("\r\nContent-Length: {}\r\n", response.body.len())));
    assert!(rendered.contains("\r\nConnection: close\r\n"));
    assert!(rendered.contains("\r\nCache-Control: no-store\r\n"));
    assert!(rendered.contains("\r\nX-Content-Type-Options: nosniff\r\n\r\n"));
    assert!(rendered.ends_with(&response.body));
}

#[test]
fn red_p5_01_not_found_404() {
    let _guard = begin();
    let response = handle_request("GET /api/unknown HTTP/1.1\r\n\r\n");
    assert_eq!(response.status, 404);
    assert_eq!(response.reason, "Not Found");
    assert_eq!(response.body, "{\"ok\":false,\"error\":\"not_found\"}");
}
