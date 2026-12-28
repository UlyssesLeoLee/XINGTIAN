//! P6-01 控制台场景 API 回归测试边界声明：
//! 受控进程内夹具（controlled in-process fixture）请求/响应形状检查；**不是**浏览器 /
//! 无头浏览器 / 沙箱 / 安全 / 网络验收证据，不启动进程或网络监听，不读写文件系统。
//!
//! Boundary: controlled in-process fixture request/response shape checks only;
//! NOT browser / headless browser / sandbox / security / network acceptance evidence.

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

fn scenario_body(id: &str) -> String {
    format!("{{\"scenario\":\"{id}\"}}")
}

#[test]
fn red_p6_01_api_scenarios_list_shape() {
    let _guard = begin();
    let response = handle_request(&get_request("/api/scenarios"));
    assert_eq!(response.status, 200);
    assert_eq!(response.reason, "OK");
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    let body = response.body.as_str();
    assert!(body.starts_with('['), "body: {body}");
    assert!(body.ends_with(']'), "body: {body}");
    assert_eq!(body.matches("\"id\":").count(), 8, "body: {body}");
    assert_eq!(body.matches("\"title\":").count(), 8, "body: {body}");
    assert!(body.contains("\"id\":\"origin-isolation\""), "body: {body}");
    assert!(body.contains("\"id\":\"page-ownership\""), "body: {body}");
    let first = body
        .find("\"id\":\"origin-isolation\"")
        .expect("origin-isolation entry");
    let last = body
        .find("\"id\":\"page-ownership\"")
        .expect("page-ownership entry");
    assert!(first < last, "origin-isolation must precede page-ownership");
}

#[test]
fn red_p6_01_api_run_origin_isolation_ok() {
    let _guard = begin();
    let response = handle_request(&post_request(
        "/api/run",
        "{\"scenario\":\"origin-isolation\"}",
    ));
    assert_eq!(response.status, 200);
    assert_eq!(response.reason, "OK");
    let body = response.body.as_str();
    assert!(body.contains("\"ok\":true"), "body: {body}");
    assert!(
        body.contains("\"scenario\":\"origin-isolation\""),
        "body: {body}"
    );
    assert!(
        body.contains("\"step\":\"read_cross_origin\""),
        "body: {body}"
    );
    assert!(body.contains("\"outcome\":\"rejected\""), "body: {body}");
}

#[test]
fn red_p6_01_api_run_unknown_scenario_400() {
    let _guard = begin();
    let response = handle_request(&post_request(
        "/api/run",
        "{\"scenario\":\"does-not-exist\"}",
    ));
    assert_eq!(response.status, 400);
    assert_eq!(response.reason, "Bad Request");
    assert_eq!(
        response.body,
        "{\"ok\":false,\"error\":\"unknown_scenario\"}"
    );
}

#[test]
fn red_p6_01_api_run_missing_scenario_400() {
    let _guard = begin();
    for body in ["{}", "{\"scenario\":\"\"}", "{\"other\":\"x\"}"] {
        let response = handle_request(&post_request("/api/run", body));
        assert_eq!(response.status, 400, "body {body:?}");
        assert_eq!(response.reason, "Bad Request", "body {body:?}");
        assert_eq!(
            response.body, "{\"ok\":false,\"error\":\"invalid_scenario\"}",
            "body {body:?}"
        );
    }
}

#[test]
fn red_p6_01_api_run_all_scenarios_ok() {
    let _guard = begin();
    assert_eq!(scenarios::scenario_ids().len(), 8);
    for id in scenarios::scenario_ids() {
        let response = handle_request(&post_request("/api/run", &scenario_body(id)));
        assert_eq!(response.status, 200, "scenario {id}");
        assert_eq!(response.reason, "OK", "scenario {id}");
        let body = response.body.as_str();
        assert!(body.contains("\"ok\":true"), "scenario {id} body: {body}");
        assert!(
            body.contains(&format!("\"scenario\":\"{id}\"")),
            "scenario {id} body: {body}"
        );
        let expected_steps = scenarios::run_scenario(id)
            .unwrap_or_else(|| panic!("scenario {id} must exist"))
            .steps
            .len();
        assert_eq!(
            body.matches("\"step\":").count(),
            expected_steps,
            "scenario {id} step count"
        );
    }
}

#[test]
fn red_p6_01_api_run_response_headers() {
    let _guard = begin();
    let response = handle_request(&post_request("/api/run", &scenario_body("handoff")));
    assert_eq!(response.status, 200);
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    let rendered = render_response(&response);
    assert!(rendered.contains("HTTP/1.1 200 OK\r\n"), "{rendered}");
    assert!(
        rendered.contains("Content-Type: application/json; charset=utf-8\r\n"),
        "{rendered}"
    );
    assert!(
        rendered.contains(&format!("Content-Length: {}\r\n", response.body.len())),
        "{rendered}"
    );
    assert!(rendered.contains("Connection: close\r\n"), "{rendered}");
    assert!(
        rendered.contains("Cache-Control: no-store\r\n"),
        "{rendered}"
    );
    assert!(
        rendered.contains("X-Content-Type-Options: nosniff\r\n\r\n"),
        "{rendered}"
    );
    assert!(rendered.ends_with(&response.body));
}

#[test]
fn red_p6_01_api_run_json_escaping() {
    let _guard = begin();
    assert_eq!(http::json_escape("a\"b\\c\n\t\r"), "a\\\"b\\\\c\\n\\t\\r");
    for id in scenarios::scenario_ids() {
        let response = handle_request(&post_request("/api/run", &scenario_body(id)));
        let body = response.body.as_str();
        assert!(!body.contains('\n'), "raw newline in scenario {id}");
        assert!(!body.contains('\r'), "raw carriage return in scenario {id}");
        assert!(!body.contains('\t'), "raw tab in scenario {id}");
        let expected_steps = scenarios::run_scenario(id)
            .unwrap_or_else(|| panic!("scenario {id} must exist"))
            .steps
            .len();
        for key in ["\"step\":", "\"expected\":", "\"outcome\":", "\"detail\":"] {
            assert_eq!(
                body.matches(key).count(),
                expected_steps,
                "scenario {id} key {key}"
            );
        }
    }
}

#[test]
fn red_p6_01_api_oversized_request_rejected() {
    let _guard = begin();
    let mut body = String::from("{\"scenario\":\"origin-isolation\"}");
    body.push_str(&" ".repeat(70_000usize.saturating_sub(body.len())));
    let raw = format!(
        "POST /api/run HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    );
    assert!(raw.len() > 65_536, "raw len: {}", raw.len());
    let response = handle_request(&raw);
    assert_eq!(response.status, 400);
    assert_eq!(response.reason, "Bad Request");
    assert_eq!(
        response.body,
        "{\"ok\":false,\"error\":\"malformed_request\"}"
    );
}

#[test]
fn red_p6_01_api_run_wrong_method_404() {
    let _guard = begin();
    let get_run = handle_request(&get_request("/api/run"));
    assert_eq!(get_run.status, 404);
    assert_eq!(get_run.reason, "Not Found");
    assert_eq!(get_run.body, "{\"ok\":false,\"error\":\"not_found\"}");

    let post_scenarios = handle_request(&post_request("/api/scenarios", "{}"));
    assert_eq!(post_scenarios.status, 404);
    assert_eq!(post_scenarios.reason, "Not Found");
    assert_eq!(
        post_scenarios.body,
        "{\"ok\":false,\"error\":\"not_found\"}"
    );
}

#[test]
fn red_p6_01_api_run_steps_have_required_fields() {
    let _guard = begin();
    let response = handle_request(&post_request(
        "/api/run",
        "{\"scenario\":\"origin-isolation\"}",
    ));
    assert_eq!(response.status, 200);
    let body = response.body.as_str();
    assert!(body.contains("\"step\":\"bind_origin\""), "body: {body}");
    assert!(
        body.contains("\"step\":\"read_same_origin\""),
        "body: {body}"
    );
    assert!(body.contains("\"expected\":\"rejected\""), "body: {body}");
    let expected_steps = scenarios::run_scenario("origin-isolation")
        .expect("origin-isolation must exist")
        .steps
        .len();
    assert_eq!(
        body.matches("\"detail\":\"").count(),
        expected_steps,
        "body: {body}"
    );
    assert!(body.contains("\"title\":\""), "body: {body}");
}
