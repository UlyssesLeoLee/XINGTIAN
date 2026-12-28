//! 边界声明（中文）：受控进程内夹具（controlled in-process fixture）契约 API 回归测试；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 持久化审计验收证据。仅在进程内存中以
//! 原始 HTTP 字符串调用夹具路由；不联网、不读写文件系统、不启动进程或线程。
//!
//! Boundary (English): controlled in-process fixture contract API regression tests;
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

fn json_body(response: &http::Response, status: u16) -> String {
    assert_eq!(response.status, status, "body: {}", response.body);
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    response.body.clone()
}

fn string_field(body: &str, key: &str) -> String {
    let needle = format!("\"{key}\":\"");
    let start = body
        .find(&needle)
        .unwrap_or_else(|| panic!("missing {key} in {body}"));
    let rest = &body[start + needle.len()..];
    let end = rest
        .find('"')
        .unwrap_or_else(|| panic!("unterminated {key} in {body}"));
    rest[..end].to_string()
}

fn assert_single_record(body: &str, seq: u64, kind: &str) {
    assert!(body.starts_with('[') && body.ends_with(']'), "body: {body}");
    assert_eq!(body.matches("\"seq\":").count(), 1, "body: {body}");
    assert!(body.contains(&format!("\"seq\":{seq}")), "body: {body}");
    assert!(
        body.contains(&format!("\"kind\":\"{kind}\"")),
        "body: {body}"
    );
    for key in [
        "\"scenario\":",
        "\"ok\":",
        "\"step_count\":",
        "\"rejected_count\":",
        "\"unexpected_count\":",
    ] {
        assert!(body.contains(key), "missing {key} in {body}");
    }
}

#[test]
fn red_p8_04_contract_route_shape() {
    let _guard = begin();
    let response = handle_request(&get_request("/api/contract"));
    assert_eq!(response.reason, "OK");
    let body = json_body(&response, 200);
    assert!(!body.contains('\n') && !body.contains('\r'), "body: {body}");
    assert_eq!(body, contract::contract_json());
    for needle in [
        "\"fixture_only\":true",
        "\"acceptance\":\"fixture_only\"",
        "\"boundary\"",
        "\"endpoints\"",
        "\"scenario_ids\"",
        "\"error_codes\"",
        "\"examples\"",
        "\"digest_algorithm\":\"sha256\"",
        "/api/contract",
        "/api/transcript",
        "/api/compare",
    ] {
        assert!(body.contains(needle), "missing {needle} in {body}");
    }
}

#[test]
fn red_p8_04_transcript_route_shape() {
    let _guard = begin();
    let response = handle_request(&get_request("/api/transcript"));
    assert_eq!(response.reason, "OK");
    let body = json_body(&response, 200);
    assert!(!body.contains('\n') && !body.contains('\r'), "body: {body}");
    assert_eq!(body, transcript::transcript_json());
    for needle in [
        "\"fixture_only\":true",
        "\"acceptance\":\"fixture_only\"",
        "\"digest\"",
        "\"canonical\"",
        "\"record_count\"",
        "\"records\"",
        "\"digest_algorithm\":\"sha256\"",
        "NOT durable audit evidence",
    ] {
        assert!(body.contains(needle), "missing {needle} in {body}");
    }
    let digest = string_field(&body, "digest");
    assert_eq!(
        digest,
        contract::sha256_hex(&transcript::canonical_payload())
    );
    assert_eq!(digest, transcript::transcript_digest());
}

#[test]
fn red_p8_04_compare_route_match_and_mismatch() {
    let _guard = begin();
    let actual = transcript::transcript_digest();
    let matched_body = format!("{{\"digest\":\"{actual}\"}}");
    let response = handle_request(&post_request("/api/compare", &matched_body));
    assert_eq!(response.reason, "OK");
    let body = json_body(&response, 200);
    assert!(body.contains("\"fixture_only\":true"), "body: {body}");
    assert!(
        body.contains(&format!("\"expected\":\"{actual}\"")),
        "body: {body}"
    );
    assert!(
        body.contains(&format!("\"actual\":\"{actual}\"")),
        "body: {body}"
    );
    assert!(body.contains("\"match\":true"), "body: {body}");

    let other = if actual == "0".repeat(64) {
        "1".repeat(64)
    } else {
        "0".repeat(64)
    };
    assert!(contract::is_sha256_hex(&other));
    let mismatched_body = format!("{{\"digest\":\"{other}\"}}");
    let response = handle_request(&post_request("/api/compare", &mismatched_body));
    let body = json_body(&response, 200);
    assert!(body.contains("\"fixture_only\":true"), "body: {body}");
    assert!(
        body.contains(&format!("\"expected\":\"{other}\"")),
        "body: {body}"
    );
    assert!(
        body.contains(&format!("\"actual\":\"{actual}\"")),
        "body: {body}"
    );
    assert!(body.contains("\"match\":false"), "body: {body}");
}

#[test]
fn red_p8_04_compare_route_invalid_digest_400() {
    let _guard = begin();
    let valid = "0".repeat(64);
    let uppercase = format!("{}{}", "ABCDEF".repeat(10), "ABCD");
    assert_eq!(uppercase.len(), 64);
    let bodies = [
        "{}".to_string(),
        "{\"digest\":\"\"}".to_string(),
        format!("{{\"digest\":\"{uppercase}\"}}"),
        "{\"digest\":\"short\"}".to_string(),
        format!("{{\"digest\":\"{}\"}}", "g".repeat(64)),
        "{\"digest\":123}".to_string(),
        format!("{{\"digest\":\"{valid}\"}} trailing"),
        format!("{{\"digest\":\"{valid} trailing\"}}"),
    ];
    for body in bodies {
        let response = handle_request(&post_request("/api/compare", &body));
        assert_eq!(response.status, 400, "case: {body}");
        assert_eq!(response.reason, "Bad Request", "case: {body}");
        assert_eq!(
            response.body, "{\"ok\":false,\"error\":\"invalid_digest\"}",
            "case: {body}"
        );
    }
    for raw in [
        get_request("/api/compare"),
        post_request("/api/transcript", ""),
        post_request("/api/contract", ""),
    ] {
        let response = handle_request(&raw);
        assert_eq!(response.status, 404, "case: {raw:?}");
        assert_eq!(response.reason, "Not Found", "case: {raw:?}");
        assert_eq!(
            response.body, "{\"ok\":false,\"error\":\"not_found\"}",
            "case: {raw:?}"
        );
    }
}

#[test]
fn red_p8_04_runs_query_kind_and_limit() {
    let _guard = begin();
    let single = handle_request(&post_request(
        "/api/run",
        "{\"scenario\":\"origin-isolation\"}",
    ));
    assert_eq!(single.status, 200, "body: {}", single.body);
    let batch = handle_request(&post_request("/api/run-batch", "{\"all\":true}"));
    assert_eq!(batch.status, 200, "body: {}", batch.body);

    let all = json_body(&handle_request(&get_request("/api/runs")), 200);
    assert!(all.starts_with('[') && all.ends_with(']'), "body: {all}");
    assert_eq!(all.matches("\"seq\":").count(), 2, "body: {all}");
    assert!(all.contains("\"seq\":1"), "body: {all}");
    assert!(all.contains("\"seq\":2"), "body: {all}");
    assert!(all.contains("\"kind\":\"single\""), "body: {all}");
    assert!(all.contains("\"kind\":\"batch\""), "body: {all}");

    let cases = [
        ("/api/runs?kind=batch", 2, "batch"),
        ("/api/runs?limit=1", 1, "single"),
        ("/api/runs?kind=single&limit=1", 1, "single"),
        ("/api/runs?kind=batch&limit=2", 2, "batch"),
    ];
    for (path, seq, kind) in cases {
        let body = json_body(&handle_request(&get_request(path)), 200);
        assert_single_record(&body, seq, kind);
    }
}

#[test]
fn red_p8_04_runs_query_invalid_400() {
    let _guard = begin();
    for query in [
        "/api/runs?kind=unknown",
        "/api/runs?limit=0",
        "/api/runs?limit=65",
        "/api/runs?limit=01",
        "/api/runs?limit=abc",
        "/api/runs?foo=bar",
        "/api/runs?kind=batch&kind=single",
        "/api/runs?limit=1&limit=2",
        "/api/runs?",
        "/api/runs?kind=",
    ] {
        let response = handle_request(&get_request(query));
        assert_eq!(response.status, 400, "case: {query}");
        assert_eq!(response.reason, "Bad Request", "case: {query}");
        assert_eq!(
            response.body, "{\"ok\":false,\"error\":\"invalid_query\"}",
            "case: {query}"
        );
    }
    let response = handle_request(&post_request("/api/runs?kind=batch", "{}"));
    assert_eq!(response.status, 404);
    assert_eq!(response.body, "{\"ok\":false,\"error\":\"not_found\"}");
}

#[test]
fn red_p8_04_contract_route_guards_and_reset() {
    let _guard = begin();
    let empty_digest = transcript::transcript_digest();
    let run = handle_request(&post_request(
        "/api/run",
        "{\"scenario\":\"origin-isolation\"}",
    ));
    assert_eq!(run.status, 200);
    let after_run_body = json_body(&handle_request(&get_request("/api/transcript")), 200);
    assert!(
        after_run_body.contains("\"record_count\":1"),
        "body: {after_run_body}"
    );
    let after_run_digest = string_field(&after_run_body, "digest");
    assert_ne!(after_run_digest, empty_digest);

    let reset = handle_request(&post_request("/api/reset", ""));
    assert_eq!(reset.status, 200);
    assert_eq!(reset.body, "{\"ok\":true,\"reset\":true}");
    let reset_body = json_body(&handle_request(&get_request("/api/transcript")), 200);
    assert_eq!(string_field(&reset_body, "digest"), empty_digest);
    assert!(
        reset_body.contains("\"record_count\":0"),
        "body: {reset_body}"
    );
    assert!(reset_body.contains("\"records\":[]"), "body: {reset_body}");

    let reset_again = handle_request(&post_request("/api/reset", ""));
    assert_eq!(reset_again.status, 200);
    let reset_body_again = json_body(&handle_request(&get_request("/api/transcript")), 200);
    assert_eq!(string_field(&reset_body_again, "digest"), empty_digest);

    let compare_body = format!("{{\"digest\":\"{after_run_digest}\"}}");
    let compared = json_body(
        &handle_request(&post_request("/api/compare", &compare_body)),
        200,
    );
    assert!(compared.contains("\"match\":false"), "body: {compared}");
    assert!(
        compared.contains(&format!("\"expected\":\"{after_run_digest}\"")),
        "body: {compared}"
    );
    assert!(
        compared.contains(&format!("\"actual\":\"{empty_digest}\"")),
        "body: {compared}"
    );
}

#[test]
fn red_p8_04_existing_routes_unchanged() {
    let _guard = begin();
    let root = handle_request(&get_request("/"));
    assert_eq!(root.status, 200);
    assert_eq!(root.reason, "OK");
    assert_eq!(root.content_type, "text/html; charset=utf-8");
    assert_eq!(root.body, ui::page_html());
    for needle in [
        "btn-contract",
        "btn-transcript",
        "btn-verify",
        "CONTRACT_ENDPOINTS",
    ] {
        assert!(root.body.contains(needle), "missing {needle} in /");
    }

    let health = json_body(&handle_request(&get_request("/api/health")), 200);
    assert_eq!(
        health,
        "{\"status\":\"ok\",\"engine\":\"fixture-console\",\"acceptance\":\"fixture_only\"}"
    );

    let capabilities = json_body(&handle_request(&get_request("/api/capabilities")), 200);
    assert!(capabilities.starts_with('[') && capabilities.ends_with(']'));
    assert!(capabilities.contains("\"feature_id\""));

    let invoke = json_body(
        &handle_request(&post_request("/api/invoke", "{\"command\":\"demo\"}")),
        200,
    );
    assert!(invoke.contains("\"command\":\"demo\""));
    assert!(invoke.contains("\"ok\":true"));
    assert!(invoke.contains("first:accepted"));
    assert!(invoke.contains("dispatch_count:1"));

    let scenarios_body = json_body(&handle_request(&get_request("/api/scenarios")), 200);
    assert_eq!(
        scenarios_body.matches("\"id\":").count(),
        scenarios::scenario_ids().len()
    );
    assert!(scenarios_body.contains("\"id\":\"origin-isolation\""));

    let run = json_body(
        &handle_request(&post_request(
            "/api/run",
            "{\"scenario\":\"origin-isolation\"}",
        )),
        200,
    );
    assert!(run.contains("\"scenario\":\"origin-isolation\""));
    assert!(run.contains("\"ok\":true"));

    let batch = json_body(
        &handle_request(&post_request("/api/run-batch", "{\"all\":true}")),
        200,
    );
    assert!(batch.contains("\"ok\":true"));
    assert!(batch.contains("\"batch_id\":\"batch-2\""));
    assert!(batch.contains("\"count\":8"));

    let runs = json_body(&handle_request(&get_request("/api/runs")), 200);
    assert_eq!(runs.matches("\"seq\":").count(), 2, "body: {runs}");

    let report = json_body(&handle_request(&get_request("/api/report")), 200);
    assert!(report.contains("\"fixture_only\":true"));
    assert!(report.contains("\"total_runs\":2"));
    assert!(report.contains("\"records\":["));
    assert_eq!(report.matches("\"seq\":").count(), 2);

    let reset = json_body(&handle_request(&post_request("/api/reset", "")), 200);
    assert_eq!(reset, "{\"ok\":true,\"reset\":true}");

    let malformed = handle_request("");
    assert_eq!(malformed.status, 400);
    assert_eq!(malformed.reason, "Bad Request");
    assert_eq!(
        malformed.body,
        "{\"ok\":false,\"error\":\"malformed_request\"}"
    );
}
