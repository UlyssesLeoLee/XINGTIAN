//! 边界声明（中文）：受控进程内夹具（controlled in-process fixture）API 契约回归测试；
//! **不是**浏览器 / 无头浏览器 / 沙箱 / 安全 / 持久化审计验收证据。仅校验进程内存中的
//! 契约描述与纯 std SHA-256 向量；不联网、不读写文件系统、不启动进程或线程。
//!
//! Boundary (English): controlled in-process fixture API contract regression tests;
//! NOT browser / headless browser / sandbox / security / durable audit acceptance evidence.
//! Only checks in-memory contract descriptions and pure-std SHA-256 vectors.

#[path = "../src/contract.rs"]
mod contract;
#[path = "../src/http.rs"]
mod http;
#[path = "../src/scenarios.rs"]
mod scenarios;

#[test]
fn red_p8_01_contract_fixture_only_boundary() {
    let json = contract::contract_json();
    assert!(!json.contains('\n') && !json.contains('\r'));
    assert!(json.contains("\"fixture_only\":true"));
    assert!(json.contains("\"acceptance\":\"fixture_only\""));
    assert!(json.contains(&format!(
        "\"boundary\":\"{}\"",
        http::json_escape(contract::CONTRACT_BOUNDARY)
    )));
    assert!(json.contains("NOT durable audit evidence"));
    assert!(json.contains("NOT browser / headless browser / sandbox / security acceptance"));
    let scope_key = "\"digest_scope\":\"";
    let scope_start = json.find(scope_key).expect("digest_scope field");
    let rest = &json[scope_start + scope_key.len()..];
    let scope = &rest[..rest.find('"').expect("digest_scope closing quote")];
    assert!(scope.contains("NOT durable audit evidence"));
}

#[test]
fn red_p8_01_contract_endpoints_and_scenarios() {
    let json = contract::contract_json();
    let endpoints: [(&str, &str); 13] = [
        ("GET", "/"),
        ("GET", "/api/health"),
        ("GET", "/api/capabilities"),
        ("POST", "/api/invoke"),
        ("GET", "/api/scenarios"),
        ("POST", "/api/run"),
        ("POST", "/api/run-batch"),
        ("GET", "/api/runs"),
        ("GET", "/api/report"),
        ("POST", "/api/reset"),
        ("GET", "/api/contract"),
        ("GET", "/api/transcript"),
        ("POST", "/api/compare"),
    ];
    for (method, path) in endpoints {
        let fragment = format!(
            "\"method\":\"{}\",\"path\":\"{}\"",
            http::json_escape(method),
            http::json_escape(path)
        );
        assert!(json.contains(&fragment), "missing endpoint {method} {path}");
    }
    // 13 个端点 + 4 个示例都带 method 字段 / 13 endpoints + 4 examples carry method.
    assert_eq!(json.matches("\"method\":").count(), 17);
    assert_eq!(json.matches("\"purpose\":").count(), 13);
    assert_eq!(json.matches("\"request\":").count(), 13);
    assert_eq!(json.matches("\"errors\":").count(), 13);
    let expected_ids = [
        "origin-isolation",
        "ssrf-guard",
        "credential-broker",
        "resource-limits",
        "network-broker",
        "sandbox-admission",
        "handoff",
        "page-ownership",
    ];
    assert_eq!(scenarios::scenario_ids(), &expected_ids);
    let rendered_ids: Vec<String> = expected_ids
        .iter()
        .map(|id| format!("\"{}\"", http::json_escape(id)))
        .collect();
    assert!(json.contains(&format!("\"scenario_ids\":[{}]", rendered_ids.join(","))));
}

#[test]
fn red_p8_01_contract_examples_and_error_codes() {
    let json = contract::contract_json();
    let codes: [(&str, u16); 8] = [
        ("malformed_request", 400),
        ("invalid_command", 400),
        ("unknown_command", 400),
        ("invalid_scenario", 400),
        ("unknown_scenario", 400),
        ("invalid_query", 400),
        ("invalid_digest", 400),
        ("not_found", 404),
    ];
    for (code, status) in codes {
        assert!(json.contains(&format!(
            "\"code\":\"{}\",\"http_status\":{}",
            http::json_escape(code),
            status
        )));
    }
    assert_eq!(json.matches("\"http_status\":").count(), 8);
    let examples: [(&str, &str, &str, &str); 4] = [
        (
            "invoke-demo",
            "POST",
            "/api/invoke",
            "{\"command\":\"demo\"}",
        ),
        (
            "run-scenario",
            "POST",
            "/api/run",
            "{\"scenario\":\"origin-isolation\"}",
        ),
        ("run-batch-all", "POST", "/api/run-batch", "{\"all\":true}"),
        (
            "compare-digest",
            "POST",
            "/api/compare",
            &format!("{{\"digest\":\"{}\"}}", "0".repeat(64)),
        ),
    ];
    for (name, method, path, body) in examples {
        assert!(json.contains(&format!("\"name\":\"{}\"", http::json_escape(name))));
        assert!(json.contains(&format!("\"method\":\"{}\"", http::json_escape(method))));
        assert!(json.contains(&format!("\"path\":\"{}\"", http::json_escape(path))));
        assert!(json.contains(&format!("\"body\":\"{}\"", http::json_escape(body))));
    }
    assert_eq!(json.matches("\"name\":").count(), 4);
    assert!(json.contains(&format!(
        "\"request\":\"{}\"",
        http::json_escape("{\"digest\":\"<64 lowercase sha256 hex>\"}")
    )));
    assert!(json.contains("?kind=single|batch&limit=N"));
}

#[test]
fn red_p8_01_sha256_known_vectors() {
    assert_eq!(
        contract::sha256_hex(""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        contract::sha256_hex("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        contract::sha256_hex("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_ne!(contract::sha256_hex("abc"), contract::sha256_hex("abd"));
    assert_ne!(contract::sha256_hex(""), contract::sha256_hex("a"));
    let utf8 = contract::sha256_hex("中文夹具");
    assert!(contract::is_sha256_hex(&utf8));
    assert_ne!(utf8, contract::sha256_hex("abc"));
}

#[test]
fn red_p8_01_sha256_hex_validation() {
    assert!(contract::is_sha256_hex(
        "0000000000000000000000000000000000000000000000000000000000000000"
    ));
    assert!(contract::is_sha256_hex(
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    ));
    assert!(!contract::is_sha256_hex(
        "0123456789ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef"
    ));
    assert!(!contract::is_sha256_hex(
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcde"
    ));
    assert!(!contract::is_sha256_hex(
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0"
    ));
    assert!(!contract::is_sha256_hex(
        "g123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    ));
    assert!(!contract::is_sha256_hex(""));
}
