//! 边界声明（中文）：Phase 9 P9-04 控制台诊断 API 路由回归测试；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 持久化审计验收证据。
//! 所有轨迹、快照与摘要仅驻留进程内存、重启即丢失；仅在进程内存中以
//! 原始 HTTP 字符串调用夹具路由；不联网、不读写文件系统、不启动进程或线程。
//!
//! Boundary (English): Phase 9 P9-04 console diagnostics API route regression
//! tests; NOT browser / headless browser / sandbox / security / durable audit
//! acceptance evidence. All state lives in process memory only and is lost on
//! restart.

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
#[allow(clippy::duplicate_mod)]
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

fn send(method: &str, path: &str, body: &str) -> http::Response {
    let raw = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    handle_request(&raw)
}

fn req(method: &str, path: &str, body: &str) -> String {
    send(method, path, body).body
}

fn json_body(response: &http::Response, status: u16) -> String {
    assert_eq!(response.status, status, "body: {}", response.body);
    assert_eq!(response.content_type, "application/json; charset=utf-8");
    response.body.clone()
}

fn root(input: &str) -> trace::JsonValue {
    trace::parse_json(input).unwrap_or_else(|err| panic!("valid json ({err}): {input}"))
}

fn string_field(input: &str, key: &str) -> String {
    root(input)
        .get(key)
        .and_then(trace::JsonValue::as_str)
        .unwrap_or_else(|| panic!("string field {key} in {input}"))
        .to_string()
}

fn number_field(input: &str, key: &str) -> String {
    match root(input).get(key) {
        Some(trace::JsonValue::Number(raw)) => raw.clone(),
        other => panic!("number field {key}: {other:?} in {input}"),
    }
}

fn count_field(input: &str, key: &str) -> usize {
    root(input)
        .get(key)
        .and_then(trace::JsonValue::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or_else(|| panic!("count field {key} in {input}"))
}

fn array_len(input: &str, key: &str) -> usize {
    root(input)
        .get(key)
        .and_then(trace::JsonValue::as_array)
        .map(<[_]>::len)
        .unwrap_or_else(|| panic!("array field {key} in {input}"))
}

fn wrap(body: &str, key: &str) -> String {
    format!("{{\"{key}\":{}}}", trace::json_string(body))
}

fn wrap_pair(left: &str, right: &str) -> String {
    format!(
        "{{\"left\":{},\"right\":{}}}",
        trace::json_string(left),
        trace::json_string(right)
    )
}

fn assert_not_found(method: &str, path: &str) {
    let response = send(method, path, "");
    assert_eq!(response.status, 404, "case: {method} {path}");
    assert_eq!(response.reason, "Not Found", "case: {method} {path}");
    assert_eq!(
        response.body, "{\"ok\":false,\"error\":\"not_found\"}",
        "case: {method} {path}"
    );
}

fn assert_error_400(body: &str, code: &str) {
    assert_eq!(
        body,
        format!("{{\"ok\":false,\"error\":\"{code}\"}}"),
        "expected 400 {code}"
    );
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
fn red_p9_04_trace_route_shape() {
    let _guard = begin();
    let response = send("GET", "/api/trace", "");
    assert_eq!(response.reason, "OK");
    let body = json_body(&response, 200);
    assert!(!body.contains('\n') && !body.contains('\r'), "body: {body}");
    assert_eq!(body, trace::trace_json());
    for needle in [
        "\"fixture_only\":true",
        "\"acceptance\":\"fixture_only\"",
        "\"digest_algorithm\":\"sha256\"",
        "\"digest\":",
        "\"canonical\":",
        "\"entry_count\":0",
        "\"entries\":[",
        "NOT durable audit evidence",
    ] {
        assert!(body.contains(needle), "missing {needle} in {body}");
    }
    assert_eq!(string_field(&body, "digest"), trace::trace_digest());
    assert_eq!(string_field(&body, "canonical"), trace::canonical_trace());

    let run = send("POST", "/api/run", "{\"scenario\":\"origin-isolation\"}");
    assert!(json_body(&run, 200).contains("\"ok\":true"));
    let after = json_body(&send("GET", "/api/trace", ""), 200);
    assert!(count_field(&after, "entry_count") > 0, "body: {after}");
    assert_eq!(
        count_field(&after, "entry_count"),
        array_len(&after, "entries")
    );
    assert_eq!(string_field(&after, "digest"), trace::trace_digest());
    assert_eq!(string_field(&after, "canonical"), trace::canonical_trace());

    assert_not_found("POST", "/api/trace");
}

#[test]
fn red_p9_04_export_route_shape() {
    let _guard = begin();
    let response = send("GET", "/api/export", "");
    assert_eq!(response.reason, "OK");
    let body = json_body(&response, 200);
    assert!(!body.contains('\n') && !body.contains('\r'), "body: {body}");
    assert_eq!(body, trace::snapshot_json());
    for needle in [
        "\"fixture_only\":true",
        "\"acceptance\":\"fixture_only\"",
        "\"snapshot_version\":\"1.0.0\"",
        "\"contract_version\":\"1.0.0\"",
        "\"trace_version\":\"1.0.0\"",
        "\"digest_algorithm\":\"sha256\"",
        "\"session_digest\":",
        "\"trace_digest\":",
        "\"snapshot_digest\":",
        "\"records\":[",
        "\"entries\":[",
        "NOT durable audit evidence",
    ] {
        assert!(body.contains(needle), "missing {needle} in {body}");
    }
    assert!(trace::parse_snapshot(&body).is_ok(), "body: {body}");
    assert_eq!(
        string_field(&body, "snapshot_digest"),
        trace::snapshot_digest()
    );
    assert_eq!(
        string_field(&body, "session_digest"),
        transcript::transcript_digest()
    );
    assert_eq!(string_field(&body, "trace_digest"), trace::trace_digest());

    assert_not_found("POST", "/api/export");
}

#[test]
fn red_p9_04_verify_route_valid_and_tampered() {
    let _guard = begin();
    let snapshot = req("GET", "/api/export", "");
    let valid = json_body(
        &send("POST", "/api/verify", &wrap(&snapshot, "snapshot")),
        200,
    );
    assert!(valid.contains("\"valid\":true"), "body: {valid}");
    assert!(
        valid.contains("\"matches_current_session\":true"),
        "body: {valid}"
    );
    assert!(
        valid.contains("\"matches_current_trace\":true"),
        "body: {valid}"
    );
    assert_eq!(
        string_field(&valid, "snapshot_digest"),
        string_field(&snapshot, "snapshot_digest")
    );

    let tampered = tamper_hex_digest(&snapshot, "snapshot_digest");
    let tampered_body = req("POST", "/api/verify", &wrap(&tampered, "snapshot"));
    assert_eq!(
        send("POST", "/api/verify", &wrap(&tampered, "snapshot")).status,
        400
    );
    assert_error_400(&tampered_body, "invalid_snapshot");

    let deleted = snapshot.replace("\"trace_version\":\"1.0.0\",", "");
    assert_ne!(deleted, snapshot);
    let deleted_response = send("POST", "/api/verify", &wrap(&deleted, "snapshot"));
    assert_eq!(deleted_response.status, 400);
    assert_error_400(&deleted_response.body, "invalid_snapshot");

    assert_not_found("GET", "/api/verify");
}

#[test]
fn red_p9_04_import_route_valid_and_invalid() {
    let _guard = begin();
    let run = send("POST", "/api/run", "{\"scenario\":\"origin-isolation\"}");
    assert_eq!(run.status, 200, "body: {}", run.body);
    let snapshot = req("GET", "/api/export", "");
    let expected_session_digest = string_field(&req("GET", "/api/transcript", ""), "digest");
    let expected_trace_digest = string_field(&req("GET", "/api/trace", ""), "digest");
    let expected_entries = array_len(&snapshot, "entries");

    let reset = json_body(&send("POST", "/api/reset", ""), 200);
    assert_eq!(reset, "{\"ok\":true,\"reset\":true}");

    let imported = json_body(
        &send("POST", "/api/import", &wrap(&snapshot, "snapshot")),
        200,
    );
    assert!(imported.contains("\"ok\":true"), "body: {imported}");
    assert_eq!(count_field(&imported, "restored_records"), 1);
    assert_eq!(count_field(&imported, "restored_entries"), expected_entries);
    assert_eq!(
        string_field(&imported, "session_digest"),
        expected_session_digest
    );
    assert_eq!(
        string_field(&imported, "trace_digest"),
        expected_trace_digest
    );
    assert_eq!(
        string_field(&req("GET", "/api/transcript", ""), "digest"),
        expected_session_digest
    );
    assert_eq!(
        string_field(&req("GET", "/api/trace", ""), "digest"),
        expected_trace_digest
    );

    let tampered = tamper_hex_digest(&snapshot, "snapshot_digest");
    let invalid_response = send("POST", "/api/import", &wrap(&tampered, "snapshot"));
    assert_eq!(invalid_response.status, 400);
    assert_error_400(&invalid_response.body, "invalid_snapshot");
    assert_eq!(
        string_field(&req("GET", "/api/transcript", ""), "digest"),
        expected_session_digest
    );
    assert_eq!(
        string_field(&req("GET", "/api/trace", ""), "digest"),
        expected_trace_digest
    );

    assert_not_found("GET", "/api/import");
}

#[test]
fn red_p9_04_diff_route_equal_and_different() {
    let _guard = begin();
    let snapshot = req("GET", "/api/export", "");
    let equal = json_body(
        &send("POST", "/api/diff", &wrap_pair(&snapshot, &snapshot)),
        200,
    );
    assert!(equal.contains("\"valid\":true"), "body: {equal}");
    assert!(equal.contains("\"equal\":true"), "body: {equal}");
    assert_eq!(number_field(&equal, "first_record_mismatch"), "-1");
    assert_eq!(number_field(&equal, "first_entry_mismatch"), "-1");

    let single = send("POST", "/api/run", "{\"scenario\":\"origin-isolation\"}");
    assert_eq!(single.status, 200);
    let left = req("GET", "/api/export", "");
    assert_eq!(send("POST", "/api/reset", "").status, 200);
    let batch = send("POST", "/api/run-batch", "{\"all\":true}");
    assert_eq!(batch.status, 200);
    let right = req("GET", "/api/export", "");
    let different = json_body(&send("POST", "/api/diff", &wrap_pair(&left, &right)), 200);
    assert!(different.contains("\"valid\":true"), "body: {different}");
    assert!(different.contains("\"equal\":false"), "body: {different}");

    for body in [
        wrap_pair("{}", "{}"),
        wrap_pair(&left, "{}"),
        wrap_pair("{}", &right),
    ] {
        let response = send("POST", "/api/diff", &body);
        assert_eq!(response.status, 400, "case: {body}");
        assert_error_400(&response.body, "invalid_diff");
    }

    assert_not_found("GET", "/api/diff");
}

#[test]
fn red_p9_04_extension_contract_route_shape() {
    let _guard = begin();
    let response = send("GET", "/api/contract-p9", "");
    assert_eq!(response.reason, "OK");
    let body = json_body(&response, 200);
    assert!(!body.contains('\n') && !body.contains('\r'), "body: {body}");
    assert_eq!(body, trace::extension_contract_json());
    for needle in [
        "\"fixture_only\":true",
        "\"acceptance\":\"fixture_only\"",
        "\"version\":\"1.1.0\"",
        "\"extends\":\"/api/contract\"",
        "\"method\":\"GET\",\"path\":\"/api/trace\"",
        "\"method\":\"GET\",\"path\":\"/api/export\"",
        "\"method\":\"POST\",\"path\":\"/api/verify\"",
        "\"method\":\"POST\",\"path\":\"/api/import\"",
        "\"method\":\"POST\",\"path\":\"/api/diff\"",
        "\"method\":\"GET\",\"path\":\"/api/contract-p9\"",
        "\"code\":\"invalid_snapshot\",\"http_status\":400",
        "\"code\":\"invalid_diff\",\"http_status\":400",
        "\"name\":\"export-snapshot\"",
        "\"name\":\"verify-snapshot\"",
        "\"name\":\"diff-snapshots\"",
        "NOT durable audit evidence",
    ] {
        assert!(body.contains(needle), "missing {needle} in {body}");
    }
    assert_eq!(body.matches("\"http_status\":").count(), 2);
    assert_eq!(array_len(&body, "endpoints"), 6);
    assert_eq!(array_len(&body, "examples"), 3);

    assert_not_found("POST", "/api/contract-p9");
}

#[test]
fn red_p9_04_invalid_bodies_return_400() {
    let _guard = begin();
    let snapshot_bodies = [
        "",
        "{}",
        "{\"snapshot\":\"\"}",
        "{\"snapshot\":\"not json\"}",
        "{\"snapshot\":123}",
    ];
    for body in snapshot_bodies {
        for path in ["/api/verify", "/api/import"] {
            let response = send("POST", path, body);
            assert_eq!(response.status, 400, "case: {path} body={body:?}");
            assert_eq!(response.reason, "Bad Request", "case: {path} body={body:?}");
            assert_error_400(&response.body, "invalid_snapshot");
        }
    }

    let diff_bodies = [
        "",
        "{}",
        "{\"left\":\"{}\",\"right\":\"{}\"}",
        "{\"left\":\"x\",\"right\":\"y\"}",
    ];
    for body in diff_bodies {
        let response = send("POST", "/api/diff", body);
        assert_eq!(response.status, 400, "case: /api/diff body={body:?}");
        assert_eq!(
            response.reason, "Bad Request",
            "case: /api/diff body={body:?}"
        );
        assert_error_400(&response.body, "invalid_diff");
    }

    let malformed = handle_request("");
    assert_eq!(malformed.status, 400);
    assert_eq!(malformed.reason, "Bad Request");
    assert_error_400(&malformed.body, "malformed_request");
}

#[test]
fn red_p9_04_existing_p8_routes_unchanged() {
    let _guard = begin();
    let root = send("GET", "/", "");
    assert_eq!(root.status, 200);
    assert_eq!(root.reason, "OK");
    assert_eq!(root.content_type, "text/html; charset=utf-8");
    assert_eq!(root.body, ui::page_html());
    for needle in [
        "btn-verify-snapshot",
        "TRACE_ENDPOINTS",
        "CONTRACT_ENDPOINTS",
        "btn-contract",
        "btn-transcript",
        "btn-verify",
    ] {
        assert!(root.body.contains(needle), "missing {needle} in /");
    }

    let health = json_body(&send("GET", "/api/health", ""), 200);
    assert_eq!(
        health,
        "{\"status\":\"ok\",\"engine\":\"fixture-console\",\"acceptance\":\"fixture_only\"}"
    );

    let capabilities = json_body(&send("GET", "/api/capabilities", ""), 200);
    assert!(capabilities.starts_with('[') && capabilities.ends_with(']'));
    assert!(capabilities.contains("\"feature_id\""));

    let invoke = json_body(&send("POST", "/api/invoke", "{\"command\":\"demo\"}"), 200);
    assert!(invoke.contains("\"command\":\"demo\""));
    assert!(invoke.contains("\"ok\":true"));
    assert!(invoke.contains("first:accepted"));
    assert!(invoke.contains("dispatch_count:1"));

    let scenarios_body = json_body(&send("GET", "/api/scenarios", ""), 200);
    assert_eq!(
        scenarios_body.matches("\"id\":").count(),
        scenarios::scenario_ids().len()
    );
    assert!(scenarios_body.contains("\"id\":\"origin-isolation\""));

    let run = json_body(
        &send("POST", "/api/run", "{\"scenario\":\"origin-isolation\"}"),
        200,
    );
    assert!(run.contains("\"scenario\":\"origin-isolation\""));
    assert!(run.contains("\"ok\":true"));

    let batch = json_body(&send("POST", "/api/run-batch", "{\"all\":true}"), 200);
    assert!(batch.contains("\"ok\":true"));
    assert!(batch.contains("\"batch_id\":\"batch-2\""));
    assert!(batch.contains("\"count\":8"));

    let runs = json_body(&send("GET", "/api/runs", ""), 200);
    assert_eq!(runs.matches("\"seq\":").count(), 2, "body: {runs}");

    let runs_query = json_body(&send("GET", "/api/runs?kind=batch&limit=1", ""), 200);
    assert_eq!(
        runs_query.matches("\"seq\":").count(),
        1,
        "body: {runs_query}"
    );
    assert!(runs_query.contains("\"seq\":2"), "body: {runs_query}");
    assert!(
        runs_query.contains("\"kind\":\"batch\""),
        "body: {runs_query}"
    );

    let report = json_body(&send("GET", "/api/report", ""), 200);
    assert!(report.contains("\"fixture_only\":true"));
    assert!(report.contains("\"total_runs\":2"));
    assert!(report.contains("\"records\":["));
    assert_eq!(report.matches("\"seq\":").count(), 2);

    let reset = json_body(&send("POST", "/api/reset", ""), 200);
    assert_eq!(reset, "{\"ok\":true,\"reset\":true}");

    let contract_body = json_body(&send("GET", "/api/contract", ""), 200);
    assert_eq!(contract_body, contract::contract_json());
    assert_eq!(contract_body.matches("\"purpose\":").count(), 13);
    assert_eq!(contract_body.matches("\"http_status\":").count(), 8);
    assert_eq!(contract_body.matches("\"name\":").count(), 4);

    let transcript_body = json_body(&send("GET", "/api/transcript", ""), 200);
    assert_eq!(transcript_body, transcript::transcript_json());
    let digest = string_field(&transcript_body, "digest");
    assert_eq!(digest, transcript::transcript_digest());

    let compared = json_body(
        &send(
            "POST",
            "/api/compare",
            &format!("{{\"digest\":\"{digest}\"}}"),
        ),
        200,
    );
    assert!(compared.contains("\"match\":true"), "body: {compared}");
    assert!(
        compared.contains(&format!("\"expected\":\"{digest}\"")),
        "body: {compared}"
    );
    assert!(
        compared.contains(&format!("\"actual\":\"{digest}\"")),
        "body: {compared}"
    );
}
