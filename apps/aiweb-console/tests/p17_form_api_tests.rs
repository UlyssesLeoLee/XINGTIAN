//! P17-02 pool / REST / WebDriver / MCP integration tests for the live DOM
//! form value model (`fill`, `type`, `input_value`).
//!
//! Fixed semantics:
//! - pool `fill` and MCP `browser_fill` REPLACE the live value;
//! - pool `type`, MCP `browser_type` and WebDriver `POST /element/{id}/value`
//!   APPEND text; WebDriver `POST /element/{id}/clear` clears;
//! - `input_value` returns the REAL live value (even for password); layout,
//!   snapshot labels and `element_info` `text`/`value` mask password as `********`;
//! - no JS `input`/`change` events are dispatched; no form POST, no file upload.

use aiweb_console::headless_api::handle_request;
use aiweb_console::headless_http::{HttpRequest, HttpResponse};
use aiweb_console::headless_json::{parse_json, JsonValue};
use aiweb_console::headless_pool::{pool_operation_plugins, HeadlessPool, CANONICAL_OPS};
use aiweb_console::mcp_catalog::{server_instructions, tool_definitions, HONESTY_BOUNDARY_TEXT};
use aiweb_console::mcp_protocol::{handle_json_rpc_message, McpSessionContext};
use aiweb_console::mcp_tools::{
    call_tool_via_pool, tool_name_to_op, unsupported_tool_result, PoolMcpExecutor,
};
use aiweb_console::webdriver_compat::{handle_webdriver_request, W3C_ELEMENT_KEY};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const FORM_HTML: &str = r#"<!DOCTYPE html>
<html><head><title>P17 Form Fixture</title></head><body>
<form id="form" action="/submit" method="post">
  <input id="txt" type="text" name="q" value="init-text">
  <textarea id="area" name="ta">init-area</textarea>
  <input id="pw" type="password" name="pw" value="initial-pw-secret">
  <input id="file" type="file" name="upload">
  <input id="chk" type="checkbox" value="on">
  <input id="rad" type="radio" name="r">
  <select id="sel" name="sel">
    <option value="opt-a">Option A</option>
    <option value="opt-b" selected>Option B</option>
  </select>
  <div id="div">not a form control</div>
  <button id="btn" type="submit">Submit</button>
</form>
</body></html>"#;

const OTHER_HTML: &str =
    r#"<html><body><input id="txt" type="text" value="page2-init"></body></html>"#;

struct TestSite {
    base: String,
    port: u16,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for TestSite {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn serve_site() -> TestSite {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback test site");
    listener.set_nonblocking(false).unwrap();
    let port = listener.local_addr().unwrap().port();
    let base = format!("http://127.0.0.1:{port}");
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let handle = thread::spawn(move || {
        for stream in listener.incoming() {
            if stop_thread.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut buf = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                }
            }
            let head = String::from_utf8_lossy(&buf);
            let path = head
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");
            let body = match path {
                "/other" => OTHER_HTML,
                "/submit" => "<html><body>submitted</body></html>",
                _ => FORM_HTML,
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    TestSite {
        base,
        port,
        stop,
        handle: Some(handle),
    }
}

fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::obj(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn s(text: impl Into<String>) -> JsonValue {
    JsonValue::str(text)
}

fn site_url(site: &TestSite, path: &str) -> String {
    format!("{}{path}", site.base)
}

fn pool_on_url(url: &str, sid: &str) -> HeadlessPool {
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![("session_id", s(sid)), ("initial_url", s(url))]),
    )
    .expect("session_create on form url");
    pool
}

fn elem_ref(pool: &HeadlessPool, sid: &str, selector: &str) -> String {
    let res = pool
        .execute(
            "find_elements",
            &obj(vec![
                ("session_id", s(sid)),
                ("selector", s(selector)),
                ("limit", JsonValue::num_u64(1)),
            ]),
        )
        .expect("find_elements");
    res.get("elements")
        .and_then(JsonValue::as_array)
        .and_then(|a| a.first())
        .and_then(|e| e.get("element_ref"))
        .and_then(JsonValue::as_str)
        .unwrap_or_else(|| panic!("no element_ref for selector {selector}"))
        .to_string()
}

fn pool_live_value(pool: &HeadlessPool, sid: &str, element_ref: &str) -> String {
    let res = pool
        .execute(
            "input_value",
            &obj(vec![
                ("session_id", s(sid)),
                ("element_ref", s(element_ref)),
            ]),
        )
        .expect("input_value ok");
    res.get("value")
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string()
}

fn pool_fill_err(pool: &HeadlessPool, sid: &str, element_ref: &str, value: &str) -> (String, u16) {
    let err = pool
        .execute(
            "fill",
            &obj(vec![
                ("session_id", s(sid)),
                ("element_ref", s(element_ref)),
                ("value", s(value)),
            ]),
        )
        .expect_err("fill expected to fail");
    (err.code, err.http_status)
}

fn http_req(method: &str, path: &str, body: Option<&str>) -> HttpRequest {
    HttpRequest {
        method: method.to_string(),
        path: path.to_string(),
        query: vec![],
        headers: vec![("content-type".into(), "application/json".into())],
        body: body.unwrap_or("").as_bytes().to_vec(),
    }
}

fn resp_json(resp: &HttpResponse) -> JsonValue {
    parse_json(std::str::from_utf8(&resp.body).unwrap()).expect("response JSON")
}

// ---------- Pool tests ----------

#[test]
fn pool_ops_31_plugins_and_capabilities_reflect_form_support() {
    // P19-03: pool CANONICAL_OPS is 31 + 2 pool/REST-only state IO ops = 33; the
    // export/import_session_state pair is intentionally not on MCP (stays 31 tools).
    assert_eq!(CANONICAL_OPS.len(), 33);
    for op in [
        "fill",
        "type",
        "input_value",
        "export_session_state",
        "import_session_state",
    ] {
        assert!(CANONICAL_OPS.contains(&op), "missing canonical op {op}");
    }
    let plugins = pool_operation_plugins();
    assert_eq!(plugins.len(), 33);
    let pool = HeadlessPool::new();
    assert_eq!(pool.operation_plugins(), plugins);
    let names: Vec<&str> = plugins.iter().map(|p| p.name).collect();
    assert_eq!(names.as_slice(), CANONICAL_OPS);

    let caps = pool.execute("capabilities", &obj(vec![])).unwrap();
    assert_eq!(
        caps.get("form_text_value_model")
            .and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        caps.get("form_value_max_bytes").and_then(JsonValue::as_u64),
        Some(65536)
    );
    assert_eq!(
        caps.get("form_js_events_dispatched")
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        caps.get("javascript_supported")
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    let unsupported = caps
        .get("unsupported_tools")
        .and_then(JsonValue::as_array)
        .unwrap();
    let unsupported_names: Vec<&str> = unsupported
        .iter()
        .filter_map(|u| u.get("name")?.as_str())
        .collect();
    assert!(unsupported_names.contains(&"browser_evaluate"));
    assert!(!unsupported_names.contains(&"browser_fill"));
    assert!(!unsupported_names.contains(&"browser_type"));
}

#[test]
fn pool_fill_replaces_type_appends_input_value_reads_and_attr_separate() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p1");
    let er = elem_ref(&pool, "p1", "#txt");
    assert_eq!(pool_live_value(&pool, "p1", &er), "init-text");

    let r = pool
        .execute(
            "fill",
            &obj(vec![
                ("session_id", s("p1")),
                ("element_ref", s(&er)),
                ("value", s("hello")),
            ]),
        )
        .unwrap();
    assert_eq!(r.get("value").and_then(JsonValue::as_str), Some("hello"));

    pool.execute(
        "type",
        &obj(vec![
            ("session_id", s("p1")),
            ("element_ref", s(&er)),
            ("value", s(" world")),
        ]),
    )
    .unwrap();
    pool.execute(
        "type",
        &obj(vec![
            ("session_id", s("p1")),
            ("element_ref", s(&er)),
            ("value", s("!")),
        ]),
    )
    .unwrap();
    assert_eq!(pool_live_value(&pool, "p1", &er), "hello world!");

    // HTML value attribute stays untouched.
    let info = pool
        .execute(
            "element_info",
            &obj(vec![
                ("session_id", s("p1")),
                ("element_ref", s(&er)),
                ("attr", s("value")),
            ]),
        )
        .unwrap();
    assert_eq!(
        info.get("attr_value").and_then(JsonValue::as_str),
        Some("init-text")
    );
    assert_eq!(
        info.get("value").and_then(JsonValue::as_str),
        Some("hello world!")
    );
}

#[test]
fn pool_element_info_live_value_field_not_html_value_attr() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_info");
    let er = elem_ref(&pool, "p_info", "#txt");
    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_info")),
            ("element_ref", s(&er)),
            ("value", s("live-only-value-xyz")),
        ]),
    )
    .unwrap();
    let info = pool
        .execute(
            "element_info",
            &obj(vec![("session_id", s("p_info")), ("element_ref", s(&er))]),
        )
        .unwrap();
    assert_eq!(
        info.get("value").and_then(JsonValue::as_str),
        Some("live-only-value-xyz")
    );
    assert_ne!(
        info.get("value").and_then(JsonValue::as_str),
        Some("init-text")
    );

    // Non-form element has null live `value`.
    let div_ref = elem_ref(&pool, "p_info", "#div");
    let div_info = pool
        .execute(
            "element_info",
            &obj(vec![
                ("session_id", s("p_info")),
                ("element_ref", s(&div_ref)),
            ]),
        )
        .unwrap();
    assert!(div_info.get("value").is_some_and(JsonValue::is_null));
}

#[test]
fn pool_password_masked_everywhere_except_input_value() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_pw");
    let er = elem_ref(&pool, "p_pw", "#pw");
    assert_eq!(pool_live_value(&pool, "p_pw", &er), "initial-pw-secret");

    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_pw")),
            ("element_ref", s(&er)),
            ("value", s("new-topsecret-99")),
        ]),
    )
    .unwrap();

    let info = pool
        .execute(
            "element_info",
            &obj(vec![("session_id", s("p_pw")), ("element_ref", s(&er))]),
        )
        .unwrap();
    assert_eq!(
        info.get("value").and_then(JsonValue::as_str),
        Some("********")
    );
    assert_eq!(
        info.get("text").and_then(JsonValue::as_str),
        Some("********")
    );

    let snap = pool
        .execute(
            "snapshot",
            &obj(vec![("session_id", s("p_pw")), ("scope", s("full"))]),
        )
        .unwrap();
    let snap_text = snap.to_json_string();
    assert!(
        !snap_text.contains("new-topsecret-99"),
        "snapshot leaked new password"
    );
    assert!(
        !snap_text.contains("initial-pw-secret"),
        "snapshot leaked initial password"
    );
    assert!(snap_text.contains("********"));

    // input_value returns REAL unmasked live password.
    assert_eq!(pool_live_value(&pool, "p_pw", &er), "new-topsecret-99");
}

#[test]
fn pool_rejects_file_input_400_invalid_argument() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_file");
    let er = elem_ref(&pool, "p_file", "#file");
    assert_eq!(
        pool_fill_err(&pool, "p_file", &er, "evil.exe"),
        ("invalid_argument".into(), 400)
    );
    let err = pool
        .execute(
            "type",
            &obj(vec![
                ("session_id", s("p_file")),
                ("element_ref", s(&er)),
                ("value", s("append")),
            ]),
        )
        .unwrap_err();
    assert_eq!(err.code, "invalid_argument");
    assert_eq!(err.http_status, 400);
}

#[test]
fn pool_rejects_checkbox_radio_div_button_with_400() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_badtype");
    for sel in ["#chk", "#rad", "#div", "#btn"] {
        let er = elem_ref(&pool, "p_badtype", sel);
        assert_eq!(
            pool_fill_err(&pool, "p_badtype", &er, "x"),
            ("invalid_argument".to_string(), 400),
            "selector {sel} must be invalid_argument 400"
        );
    }
}

#[test]
fn pool_select_validates_option_and_textarea_append() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_sel");
    let sel_ref = elem_ref(&pool, "p_sel", "#sel");
    assert_eq!(pool_live_value(&pool, "p_sel", &sel_ref), "opt-b");

    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_sel")),
            ("element_ref", s(&sel_ref)),
            ("value", s("opt-a")),
        ]),
    )
    .unwrap();
    assert_eq!(pool_live_value(&pool, "p_sel", &sel_ref), "opt-a");

    assert_eq!(
        pool_fill_err(&pool, "p_sel", &sel_ref, "nonexistent"),
        ("invalid_argument".to_string(), 400)
    );
    assert_eq!(pool_live_value(&pool, "p_sel", &sel_ref), "opt-a");

    let ta_ref = elem_ref(&pool, "p_sel", "#area");
    pool.execute(
        "type",
        &obj(vec![
            ("session_id", s("p_sel")),
            ("element_ref", s(&ta_ref)),
            ("value", s("+tail")),
        ]),
    )
    .unwrap();
    assert_eq!(pool_live_value(&pool, "p_sel", &ta_ref), "init-area+tail");
}

#[test]
fn pool_64kib_boundary_and_overlimit() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_len");
    let er = elem_ref(&pool, "p_len", "#txt");

    let exact = "b".repeat(65536);
    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_len")),
            ("element_ref", s(&er)),
            ("value", s(exact.clone())),
        ]),
    )
    .expect("65536 bytes allowed");
    assert_eq!(pool_live_value(&pool, "p_len", &er).len(), 65536);

    let over = "b".repeat(65537);
    assert_eq!(
        pool_fill_err(&pool, "p_len", &er, &over),
        ("invalid_argument".to_string(), 400)
    );
    assert_eq!(pool_live_value(&pool, "p_len", &er).len(), 65536);

    let err = pool
        .execute(
            "type",
            &obj(vec![
                ("session_id", s("p_len")),
                ("element_ref", s(&er)),
                ("value", s("c")),
            ]),
        )
        .unwrap_err();
    assert_eq!(err.code, "invalid_argument");
    assert_eq!(pool_live_value(&pool, "p_len", &er).len(), 65536);
}

#[test]
fn pool_stale_element_ref_and_stale_at_ref_return_409_stale_element_reference() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_stale");
    let old_er = elem_ref(&pool, "p_stale", "#txt");
    let snap = pool
        .execute("snapshot", &obj(vec![("session_id", s("p_stale"))]))
        .unwrap();
    let first_ref = snap
        .get("refs")
        .and_then(JsonValue::as_array)
        .and_then(|a| a.first())
        .and_then(|r| r.get("ref"))
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string();

    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", s("p_stale")),
            ("url", s(site_url(&site, "/other"))),
        ]),
    )
    .unwrap();

    assert_eq!(
        pool_fill_err(&pool, "p_stale", &old_er, "x"),
        ("stale_element_reference".to_string(), 409)
    );
    let at_err = pool
        .execute(
            "fill",
            &obj(vec![
                ("session_id", s("p_stale")),
                ("ref", s(&first_ref)),
                ("value", s("x")),
            ]),
        )
        .unwrap_err();
    assert_eq!(at_err.code, "stale_element_reference");
    assert_eq!(at_err.http_status, 409);

    // Malformed element_ref -> 400 invalid_argument.
    let bad_ref_err = pool
        .execute(
            "fill",
            &obj(vec![
                ("session_id", s("p_stale")),
                ("element_ref", s("garbage")),
                ("value", s("x")),
            ]),
        )
        .unwrap_err();
    assert_eq!(bad_ref_err.code, "invalid_argument");
    assert_eq!(bad_ref_err.http_status, 400);
}

#[test]
fn pool_unknown_using_and_bad_locator_or_value_params_400() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_using");
    let er = elem_ref(&pool, "p_using", "#txt");

    let unknown_using = pool
        .execute(
            "fill",
            &obj(vec![
                ("session_id", s("p_using")),
                ("using", s("xpath")),
                ("value", s("//input")),
            ]),
        )
        .unwrap_err();
    assert_eq!(unknown_using.code, "invalid_argument");
    assert_eq!(unknown_using.http_status, 400);

    for bad_args in [
        obj(vec![("session_id", s("p_using")), ("value", s("x"))]),
        obj(vec![
            ("session_id", s("p_using")),
            ("element_ref", s(&er)),
            ("ref", s("@1")),
            ("value", s("x")),
        ]),
        obj(vec![("session_id", s("p_using")), ("element_ref", s(&er))]),
        obj(vec![
            ("session_id", s("p_using")),
            ("element_ref", s(&er)),
            ("value", JsonValue::num_i64(42)),
        ]),
    ] {
        let err = pool.execute("fill", &bad_args).unwrap_err();
        assert_eq!(err.code, "invalid_argument", "{bad_args}");
        assert_eq!(err.http_status, 400);
    }
}

#[test]
fn pool_handoff_owner_and_epoch_fencing_for_fill_and_type() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_ho");
    let er = elem_ref(&pool, "p_ho", "#txt");
    let epoch_before = pool
        .execute("snapshot", &obj(vec![("session_id", s("p_ho"))]))
        .unwrap()
        .get("epoch")
        .and_then(JsonValue::as_u64)
        .unwrap();

    pool.execute(
        "handoff",
        &obj(vec![("session_id", s("p_ho")), ("action", s("handoff"))]),
    )
    .unwrap();

    for op in ["fill", "type"] {
        let err = pool
            .execute(
                op,
                &obj(vec![
                    ("session_id", s("p_ho")),
                    ("element_ref", s(&er)),
                    ("value", s("blocked")),
                ]),
            )
            .unwrap_err();
        assert_eq!(err.code, "control_owner_conflict", "{op}");
        assert_eq!(err.http_status, 409);
    }
    // Read-only input_value still works during human ownership and sees old value.
    assert_eq!(pool_live_value(&pool, "p_ho", &er), "init-text");

    pool.execute(
        "handoff",
        &obj(vec![("session_id", s("p_ho")), ("action", s("release"))]),
    )
    .unwrap();

    // Explicit stale epoch argument rejected even after release back to agent.
    let stale_epoch_err = pool
        .execute(
            "fill",
            &obj(vec![
                ("session_id", s("p_ho")),
                ("element_ref", s(&er)),
                ("value", s("stale-epoch")),
                ("epoch", JsonValue::num_u64(epoch_before)),
            ]),
        )
        .unwrap_err();
    assert_eq!(stale_epoch_err.code, "control_owner_conflict");
    assert_eq!(stale_epoch_err.http_status, 409);
    assert_eq!(pool_live_value(&pool, "p_ho", &er), "init-text");

    // Fresh implicit epoch succeeds.
    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_ho")),
            ("element_ref", s(&er)),
            ("value", s("after-release")),
        ]),
    )
    .unwrap();
    assert_eq!(pool_live_value(&pool, "p_ho", &er), "after-release");
}

#[test]
fn pool_failed_nav_preserves_live_value_and_successful_nav_resets() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_nav");
    let er1 = elem_ref(&pool, "p_nav", "#txt");
    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_nav")),
            ("element_ref", s(&er1)),
            ("value", s("unsaved-typed-value")),
        ]),
    )
    .unwrap();

    // Reserve then drop a listener port so connecting fails immediately.
    let unused_port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let bad_url = format!("http://127.0.0.1:{unused_port}/dead");
    assert!(pool
        .execute(
            "navigate",
            &obj(vec![("session_id", s("p_nav")), ("url", s(&bad_url))]),
        )
        .is_err());
    assert_eq!(pool_live_value(&pool, "p_nav", &er1), "unsaved-typed-value");
    let info = pool
        .execute("session_info", &obj(vec![("session_id", s("p_nav"))]))
        .unwrap();
    let urls = info.to_json_string();
    assert!(urls.contains("/form"));

    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", s("p_nav")),
            ("url", s(site_url(&site, "/other"))),
        ]),
    )
    .unwrap();
    let er2 = elem_ref(&pool, "p_nav", "#txt");
    assert_eq!(pool_live_value(&pool, "p_nav", &er2), "page2-init");
}

#[test]
fn pool_batch_fill_type_input_value_and_session_tab_isolation() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_b1");
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", s("p_b2")),
            ("initial_url", s(site_url(&site, "/form"))),
        ]),
    )
    .unwrap();

    let er_b1 = elem_ref(&pool, "p_b1", "#txt");
    let batch = pool
        .execute(
            "batch",
            &obj(vec![
                ("session_id", s("p_b1")),
                (
                    "steps",
                    JsonValue::arr(vec![
                        obj(vec![
                            ("op", s("fill")),
                            (
                                "args",
                                obj(vec![("selector", s("#txt")), ("value", s("batch-fill"))]),
                            ),
                        ]),
                        obj(vec![
                            ("op", s("type")),
                            (
                                "args",
                                obj(vec![("selector", s("#txt")), ("value", s("-appended"))]),
                            ),
                        ]),
                        obj(vec![
                            ("op", s("input_value")),
                            ("args", obj(vec![("selector", s("#txt"))])),
                        ]),
                    ]),
                ),
            ]),
        )
        .unwrap();
    assert_eq!(batch.get("completed").and_then(JsonValue::as_u64), Some(3));
    let results = batch.get("results").and_then(JsonValue::as_array).unwrap();
    assert_eq!(
        results[2]
            .get("result")
            .and_then(|r| r.get("value"))
            .and_then(JsonValue::as_str),
        Some("batch-fill-appended")
    );

    // Different sessions isolated.
    let er_b2 = elem_ref(&pool, "p_b2", "#txt");
    assert_eq!(pool_live_value(&pool, "p_b2", &er_b2), "init-text");
    assert_eq!(
        pool_live_value(&pool, "p_b1", &er_b1),
        "batch-fill-appended"
    );

    // Different tabs within same session isolated via explicit tab_id argument.
    let tab1_id = pool
        .execute("session_info", &obj(vec![("session_id", s("p_b1"))]))
        .unwrap()
        .get("active_tab_id")
        .and_then(JsonValue::as_u64)
        .unwrap();
    let tab2 = pool
        .execute(
            "tab_new",
            &obj(vec![
                ("session_id", s("p_b1")),
                ("url", s(site_url(&site, "/form"))),
            ]),
        )
        .unwrap();
    let tab2_id = tab2.get("tab_id").and_then(JsonValue::as_u64).unwrap();
    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_b1")),
            ("tab_id", JsonValue::num_u64(tab2_id)),
            ("selector", s("#txt")),
            ("value", s("tab2-only")),
        ]),
    )
    .unwrap();
    let v_tab1 = pool
        .execute(
            "input_value",
            &obj(vec![
                ("session_id", s("p_b1")),
                ("tab_id", JsonValue::num_u64(tab1_id)),
                ("selector", s("#txt")),
            ]),
        )
        .unwrap();
    assert_eq!(
        v_tab1.get("value").and_then(JsonValue::as_str),
        Some("batch-fill-appended"),
        "tab1 live value must be isolated from tab2"
    );
    let v_tab2 = pool
        .execute(
            "input_value",
            &obj(vec![
                ("session_id", s("p_b1")),
                ("tab_id", JsonValue::num_u64(tab2_id)),
                ("selector", s("#txt")),
            ]),
        )
        .unwrap();
    assert_eq!(
        v_tab2.get("value").and_then(JsonValue::as_str),
        Some("tab2-only")
    );
}

#[test]
fn pool_fill_plus_layout_average_under_50ms() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_perf");
    let er = elem_ref(&pool, "p_perf", "#txt");
    // Warmup.
    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_perf")),
            ("element_ref", s(&er)),
            ("value", s("warm")),
        ]),
    )
    .unwrap();

    let rounds = 30u32;
    let mut total = Duration::ZERO;
    for i in 0..rounds {
        let t0 = Instant::now();
        pool.execute(
            "fill",
            &obj(vec![
                ("session_id", s("p_perf")),
                ("element_ref", s(&er)),
                ("value", s(format!("value-{i}"))),
            ]),
        )
        .unwrap();
        // Touch layout-observable element_info rect to exercise layout read path.
        let info = pool
            .execute(
                "element_info",
                &obj(vec![("session_id", s("p_perf")), ("element_ref", s(&er))]),
            )
            .unwrap();
        assert!(info.get("rect").is_some());
        total += t0.elapsed();
    }
    let avg_ms = total.as_secs_f64() * 1000.0 / f64::from(rounds);
    assert!(
        avg_ms < 50.0,
        "fill+layout avg {avg_ms:.3}ms must be < 50ms"
    );
}

// ---------- REST API tests ----------

#[test]
fn rest_fill_type_input_value_success_and_http_error_codes() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "rest1");
    let base = "/api/v1/sessions/rest1";

    let r1 = handle_request(
        &pool,
        &http_req(
            "POST",
            &format!("{base}/fill"),
            Some(r##"{"selector":"#txt","value":"rest-filled"}"##),
        ),
    );
    assert_eq!(r1.status, 200);
    assert_eq!(
        resp_json(&r1).get("value").and_then(JsonValue::as_str),
        Some("rest-filled")
    );

    let r2 = handle_request(
        &pool,
        &http_req(
            "POST",
            &format!("{base}/type"),
            Some(r##"{"selector":"#txt","value":"+typed"}"##),
        ),
    );
    assert_eq!(r2.status, 200);

    let r3 = handle_request(
        &pool,
        &http_req(
            "POST",
            &format!("{base}/input_value"),
            Some(r##"{"selector":"#txt"}"##),
        ),
    );
    assert_eq!(r3.status, 200);
    assert_eq!(
        resp_json(&r3).get("value").and_then(JsonValue::as_str),
        Some("rest-filled+typed")
    );

    // File input -> HTTP 400 invalid_argument envelope.
    let rf = handle_request(
        &pool,
        &http_req(
            "POST",
            &format!("{base}/fill"),
            Some(r##"{"selector":"#file","value":"a.txt"}"##),
        ),
    );
    assert_eq!(rf.status, 400);
    assert_eq!(
        resp_json(&rf)
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_str),
        Some("invalid_argument")
    );

    // Invalid select -> 400 invalid_argument.
    let rs = handle_request(
        &pool,
        &http_req(
            "POST",
            &format!("{base}/fill"),
            Some(r##"{"selector":"#sel","value":"bad-opt"}"##),
        ),
    );
    assert_eq!(rs.status, 400);

    // Over 64 KiB -> 400 invalid_argument.
    let big = format!(
        "{{\"selector\":\"#txt\",\"value\":\"{}\"}}",
        "x".repeat(65537)
    );
    let rl = handle_request(
        &pool,
        &http_req("POST", &format!("{base}/fill"), Some(&big)),
    );
    assert_eq!(rl.status, 400);

    // Stale ref -> 409 stale_element_reference over REST.
    let old_er = elem_ref(&pool, "rest1", "#txt");
    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", s("rest1")),
            ("url", s(site_url(&site, "/other"))),
        ]),
    )
    .unwrap();
    let stale_body = format!("{{\"element_ref\":\"{old_er}\",\"value\":\"x\"}}");
    let rst = handle_request(
        &pool,
        &http_req("POST", &format!("{base}/fill"), Some(&stale_body)),
    );
    assert_eq!(rst.status, 409);
    assert_eq!(
        resp_json(&rst)
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_str),
        Some("stale_element_reference")
    );

    // Human handoff -> 409 control_owner_conflict over REST.
    let fresh_er = elem_ref(&pool, "rest1", "#txt");
    pool.execute(
        "handoff",
        &obj(vec![("session_id", s("rest1")), ("action", s("handoff"))]),
    )
    .unwrap();
    let ho_body = format!("{{\"element_ref\":\"{fresh_er}\",\"value\":\"x\"}}");
    let rho = handle_request(
        &pool,
        &http_req("POST", &format!("{base}/fill"), Some(&ho_body)),
    );
    assert_eq!(rho.status, 409);
    assert_eq!(
        resp_json(&rho)
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_str),
        Some("control_owner_conflict")
    );
}

// ---------- WebDriver tests ----------

fn find_wd_element_ref(pool: &HeadlessPool, sid: &str, selector: &str) -> String {
    let path = format!("/session/{sid}/element");
    let body = format!("{{\"using\":\"css selector\",\"value\":\"{selector}\"}}");
    let resp = handle_webdriver_request(pool, &http_req("POST", &path, Some(&body)));
    assert_eq!(
        resp.status,
        200,
        "wd find_element failed: {:?}",
        resp_json(&resp)
    );
    resp_json(&resp)
        .get("value")
        .and_then(|v| v.get(W3C_ELEMENT_KEY))
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string()
}

#[test]
fn webdriver_value_appends_and_clear_clears_real_pool() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "wd1");
    let el_id = find_wd_element_ref(&pool, "wd1", "#txt");

    for text in ["first-", "second"] {
        let body = format!("{{\"text\":\"{text}\"}}");
        let resp = handle_webdriver_request(
            &pool,
            &http_req(
                "POST",
                &format!("/session/wd1/element/{el_id}/value"),
                Some(&body),
            ),
        );
        assert_eq!(resp.status, 200);
        assert!(resp_json(&resp).get("value").unwrap().is_null());
    }
    let er = elem_ref(&pool, "wd1", "#txt");
    // Initial "init-text" plus two appended send-keys payloads.
    assert_eq!(pool_live_value(&pool, "wd1", &er), "init-textfirst-second");

    // W3C `value` array body also appends.
    let resp = handle_webdriver_request(
        &pool,
        &http_req(
            "POST",
            &format!("/session/wd1/element/{el_id}/value"),
            Some(r#"{"value":["-v1","-v2"]}"#),
        ),
    );
    assert_eq!(resp.status, 200);
    assert_eq!(
        pool_live_value(&pool, "wd1", &er),
        "init-textfirst-second-v1-v2"
    );

    // Clear empties live value.
    let clear_resp = handle_webdriver_request(
        &pool,
        &http_req(
            "POST",
            &format!("/session/wd1/element/{el_id}/clear"),
            Some("{}"),
        ),
    );
    assert_eq!(clear_resp.status, 200);
    assert_eq!(pool_live_value(&pool, "wd1", &er), "");
}

#[test]
fn webdriver_value_error_codes_and_execute_still_unsupported() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "wd_err");
    let file_id = find_wd_element_ref(&pool, "wd_err", "#file");
    let resp = handle_webdriver_request(
        &pool,
        &http_req(
            "POST",
            &format!("/session/wd_err/element/{file_id}/value"),
            Some(r#"{"text":"x"}"#),
        ),
    );
    assert_eq!(resp.status, 400);
    assert_eq!(
        resp_json(&resp)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("invalid argument")
    );

    // Unknown locator using still 400 invalid argument (xpath never supported).
    let r_xpath = handle_webdriver_request(
        &pool,
        &http_req(
            "POST",
            "/session/wd_err/element",
            Some(r#"{"using":"xpath","value":"//input"}"#),
        ),
    );
    assert_eq!(r_xpath.status, 400);

    // Stale generation element id on /value -> stale element reference (404 W3C).
    let txt_id = find_wd_element_ref(&pool, "wd_err", "#txt");
    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", s("wd_err")),
            ("url", s(site_url(&site, "/other"))),
        ]),
    )
    .unwrap();
    let r_stale = handle_webdriver_request(
        &pool,
        &http_req(
            "POST",
            &format!("/session/wd_err/element/{txt_id}/value"),
            Some(r#"{"text":"x"}"#),
        ),
    );
    assert_eq!(
        resp_json(&r_stale)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("stale element reference")
    );

    // /execute/* stays unsupported operation.
    for path in [
        "/session/wd_err/execute/sync",
        "/session/wd_err/execute/async",
    ] {
        let r = handle_webdriver_request(
            &pool,
            &http_req("POST", path, Some(r#"{"script":"return 1"}"#)),
        );
        assert_eq!(r.status, 404);
        assert_eq!(
            resp_json(&r)
                .get("value")
                .and_then(|v| v.get("error"))
                .and_then(JsonValue::as_str),
            Some("unsupported operation")
        );
    }
}

// ---------- MCP tests ----------

#[test]
fn mcp_catalog_31_schemas_honesty_text_and_evaluate_absent() {
    let tools = tool_definitions();
    assert_eq!(tools.len(), 31);
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t.get("name")?.as_str())
        .collect();
    for name in ["browser_fill", "browser_type", "browser_input_value"] {
        assert!(names.contains(&name), "{name} missing from MCP catalog");
    }
    assert!(!names.contains(&"browser_evaluate"));
    assert!(unsupported_tool_result("browser_evaluate")
        .is_some_and(|r| { r.get("isError").and_then(JsonValue::as_bool) == Some(true) }));
    assert_eq!(tool_name_to_op("browser_fill"), Some("fill"));
    assert_eq!(tool_name_to_op("browser_type"), Some("type"));
    assert_eq!(tool_name_to_op("browser_input_value"), Some("input_value"));

    for name in ["browser_fill", "browser_type", "browser_input_value"] {
        let t = tools
            .iter()
            .find(|t| t.get("name").and_then(JsonValue::as_str) == Some(name))
            .unwrap();
        assert!(t
            .get("description")
            .and_then(JsonValue::as_str)
            .is_some_and(|d| d.len() > 80));
        let schema = t.get("inputSchema").unwrap();
        assert_eq!(
            schema.get("type").and_then(JsonValue::as_str),
            Some("object")
        );
        assert_eq!(
            schema
                .get("additionalProperties")
                .and_then(JsonValue::as_bool),
            Some(false)
        );
        let props = schema
            .get("properties")
            .and_then(JsonValue::as_object)
            .unwrap();
        for req_key in schema
            .get("required")
            .and_then(JsonValue::as_array)
            .unwrap()
        {
            let rk = req_key.as_str().unwrap();
            assert!(props.iter().any(|(k, _)| k == rk));
        }
    }
    let fill_desc = tools[28]
        .get("description")
        .and_then(JsonValue::as_str)
        .unwrap();
    let type_desc = tools[29]
        .get("description")
        .and_then(JsonValue::as_str)
        .unwrap();
    assert!(fill_desc.contains("REPLACE"));
    assert!(type_desc.contains("APPEND"));

    assert!(!HONESTY_BOUNDARY_TEXT.contains("NO writable DOM input value model"));
    assert!(HONESTY_BOUNDARY_TEXT.contains("browser_fill"));
    assert!(HONESTY_BOUNDARY_TEXT.contains("input/change"));
    assert!(HONESTY_BOUNDARY_TEXT.contains("file upload"));
    assert!(HONESTY_BOUNDARY_TEXT.contains("POST"));
    assert!(server_instructions().contains("browser_fill"));
    assert!(server_instructions().contains("REPLACES"));
}

#[test]
fn mcp_call_tool_via_pool_routes_form_ops_and_returns_iserror_on_failures() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "mcp_p");
    let er = elem_ref(&pool, "mcp_p", "#txt");

    // Must NOT be routed to unsupported (mutation guard ⑥).
    let f = call_tool_via_pool(
        &pool,
        "browser_fill",
        &obj(vec![
            ("session_id", s("mcp_p")),
            ("element_ref", s(&er)),
            ("value", s("via-mcp")),
        ]),
    );
    assert_eq!(
        f.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "{f}"
    );

    let t = call_tool_via_pool(
        &pool,
        "browser_type",
        &obj(vec![
            ("session_id", s("mcp_p")),
            ("element_ref", s(&er)),
            ("value", s("-app")),
        ]),
    );
    assert_eq!(
        t.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "{t}"
    );

    let iv = call_tool_via_pool(
        &pool,
        "browser_input_value",
        &obj(vec![("session_id", s("mcp_p")), ("element_ref", s(&er))]),
    );
    assert_eq!(iv.get("isError").and_then(JsonValue::as_bool), Some(false));
    assert_eq!(
        iv.get("structuredContent")
            .and_then(|sc| sc.get("value"))
            .and_then(JsonValue::as_str),
        Some("via-mcp-app")
    );

    // Error cases -> isError:true with expected error codes.
    let file_er = elem_ref(&pool, "mcp_p", "#file");
    for (tool, args, expected_code) in [
        (
            "browser_fill",
            obj(vec![
                ("session_id", s("mcp_p")),
                ("element_ref", s(&file_er)),
                ("value", s("x")),
            ]),
            "invalid_argument",
        ),
        (
            "browser_fill",
            obj(vec![
                ("session_id", s("mcp_p")),
                ("selector", s("#sel")),
                ("value", s("bad-opt")),
            ]),
            "invalid_argument",
        ),
        (
            "browser_fill",
            obj(vec![
                ("session_id", s("mcp_p")),
                ("element_ref", s(&er)),
                ("value", s("z".repeat(65537))),
            ]),
            "invalid_argument",
        ),
    ] {
        let r = call_tool_via_pool(&pool, tool, &args);
        assert_eq!(r.get("isError").and_then(JsonValue::as_bool), Some(true));
        assert_eq!(
            r.get("structuredContent")
                .and_then(|sc| sc.get("error"))
                .and_then(|e| e.get("code"))
                .and_then(JsonValue::as_str),
            Some(expected_code)
        );
    }

    // Stale generation ref via MCP -> isError true, stale_element_reference.
    pool.execute(
        "navigate",
        &obj(vec![
            ("session_id", s("mcp_p")),
            ("url", s(site_url(&site, "/other"))),
        ]),
    )
    .unwrap();
    let stale = call_tool_via_pool(
        &pool,
        "browser_fill",
        &obj(vec![
            ("session_id", s("mcp_p")),
            ("element_ref", s(&er)),
            ("value", s("x")),
        ]),
    );
    assert_eq!(
        stale.get("isError").and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        stale
            .get("structuredContent")
            .and_then(|sc| sc.get("error"))
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_str),
        Some("stale_element_reference")
    );

    // browser_evaluate stays isError true.
    let ev = call_tool_via_pool(&pool, "browser_evaluate", &obj(vec![("script", s("1+1"))]));
    assert_eq!(ev.get("isError").and_then(JsonValue::as_bool), Some(true));
}

#[test]
fn mcp_password_mask_consistency_across_pool_snapshot_and_tools() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "mcp_pw");
    let secret = "pw-via-mcp-secret-777";
    let fill = call_tool_via_pool(
        &pool,
        "browser_fill",
        &obj(vec![
            ("session_id", s("mcp_pw")),
            ("selector", s("#pw")),
            ("value", s(secret)),
        ]),
    );
    assert_eq!(
        fill.get("isError").and_then(JsonValue::as_bool),
        Some(false)
    );

    let info = pool
        .execute(
            "element_info",
            &obj(vec![
                ("session_id", s("mcp_pw")),
                ("element_ref", s(elem_ref(&pool, "mcp_pw", "#pw"))),
                ("attr", s("value")),
            ]),
        )
        .unwrap();
    assert_eq!(
        info.get("value").and_then(JsonValue::as_str),
        Some("********")
    );
    assert_eq!(
        info.get("attr_value").and_then(JsonValue::as_str),
        Some("********")
    );
    assert!(!info.to_json_string().contains(secret));

    let iv = call_tool_via_pool(
        &pool,
        "browser_input_value",
        &obj(vec![("session_id", s("mcp_pw")), ("selector", s("#pw"))]),
    );
    assert_eq!(
        iv.get("structuredContent")
            .and_then(|sc| sc.get("value"))
            .and_then(JsonValue::as_str),
        Some(secret)
    );
}

#[test]
fn mcp_in_process_protocol_tools_list_and_form_calls() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "mcp_proto");
    let exec = PoolMcpExecutor(pool.clone());
    let mut ctx = McpSessionContext::default();

    let list_req = obj(vec![
        ("jsonrpc", s("2.0")),
        ("id", JsonValue::num_i64(1)),
        ("method", s("tools/list")),
        ("params", obj(vec![])),
    ]);
    let listed = handle_json_rpc_message(&exec, &list_req, &mut ctx).unwrap();
    assert_eq!(
        listed
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(JsonValue::as_array)
            .map(<[JsonValue]>::len),
        Some(31)
    );

    let mut call = |id: i64, name: &str, args: JsonValue| -> JsonValue {
        let req = obj(vec![
            ("jsonrpc", s("2.0")),
            ("id", JsonValue::num_i64(id)),
            ("method", s("tools/call")),
            ("params", obj(vec![("name", s(name)), ("arguments", args)])),
        ]);
        let resp = handle_json_rpc_message(&exec, &req, &mut ctx).unwrap();
        resp.get("result").unwrap().clone()
    };

    let f = call(
        2,
        "browser_fill",
        obj(vec![
            ("session_id", s("mcp_proto")),
            ("selector", s("#txt")),
            ("value", s("proto-fill")),
        ]),
    );
    assert_eq!(f.get("isError").and_then(JsonValue::as_bool), Some(false));
    let t = call(
        3,
        "browser_type",
        obj(vec![
            ("session_id", s("mcp_proto")),
            ("selector", s("#txt")),
            ("value", s("+more")),
        ]),
    );
    assert_eq!(t.get("isError").and_then(JsonValue::as_bool), Some(false));
    let iv = call(
        4,
        "browser_input_value",
        obj(vec![
            ("session_id", s("mcp_proto")),
            ("selector", s("#txt")),
        ]),
    );
    assert_eq!(
        iv.get("structuredContent")
            .and_then(|sc| sc.get("value"))
            .and_then(JsonValue::as_str),
        Some("proto-fill+more")
    );
}

fn stdio_send(stdin: &mut impl Write, v: &JsonValue) {
    let mut line = v.to_json_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).unwrap();
    stdin.flush().unwrap();
}

fn stdio_recv(rx: &mpsc::Receiver<String>) -> JsonValue {
    let line = rx
        .recv_timeout(Duration::from_secs(15))
        .expect("stdio MCP response timeout");
    parse_json(line.trim_end()).expect("valid JSON line from MCP server")
}

fn stdio_tool_call(
    stdin: &mut impl Write,
    rx: &mpsc::Receiver<String>,
    id: i64,
    name: &str,
    args: JsonValue,
) -> JsonValue {
    let req = obj(vec![
        ("jsonrpc", s("2.0")),
        ("id", JsonValue::num_i64(id)),
        ("method", s("tools/call")),
        ("params", obj(vec![("name", s(name)), ("arguments", args)])),
    ]);
    stdio_send(stdin, &req);
    let resp = stdio_recv(rx);
    assert_eq!(
        resp.get("id").and_then(JsonValue::as_i64),
        Some(id),
        "{resp}"
    );
    resp.get("result").unwrap().clone()
}

fn spawn_stdio_mcp() -> (
    Child,
    mpsc::Receiver<String>,
    JoinHandle<()>,
    JoinHandle<()>,
) {
    let bin = env!("CARGO_BIN_EXE_aiweb-mcp");
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn aiweb-mcp stdio");
    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel::<String>();
    let reader = thread::spawn(move || {
        let br = BufReader::new(stdout);
        for line in br.lines() {
            match line {
                Ok(l) => {
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let err_drain = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf);
    });
    (child, rx, reader, err_drain)
}

#[test]
fn real_stdio_mcp_fill_type_input_value_password_and_errors() {
    let site = serve_site();
    let (mut child, rx, reader, err_drain) = spawn_stdio_mcp();
    let mut stdin = child.stdin.take().unwrap();

    stdio_send(
        &mut stdin,
        &obj(vec![
            ("jsonrpc", s("2.0")),
            ("id", JsonValue::num_i64(1)),
            ("method", s("initialize")),
            (
                "params",
                obj(vec![
                    ("protocolVersion", s("2025-11-25")),
                    ("capabilities", obj(vec![])),
                    (
                        "clientInfo",
                        obj(vec![("name", s("p17-stdio")), ("version", s("1"))]),
                    ),
                ]),
            ),
        ]),
    );
    let init = stdio_recv(&rx);
    assert_eq!(init.get("id").and_then(JsonValue::as_i64), Some(1));
    stdio_send(
        &mut stdin,
        &obj(vec![
            ("jsonrpc", s("2.0")),
            ("method", s("notifications/initialized")),
        ]),
    );

    stdio_send(
        &mut stdin,
        &obj(vec![
            ("jsonrpc", s("2.0")),
            ("id", JsonValue::num_i64(2)),
            ("method", s("tools/list")),
            ("params", obj(vec![])),
        ]),
    );
    let tools_resp = stdio_recv(&rx);
    let tools = tools_resp
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(tools.len(), 31);
    let tool_names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t.get("name")?.as_str())
        .collect();
    assert!(tool_names.contains(&"browser_fill"));
    assert!(tool_names.contains(&"browser_type"));
    assert!(tool_names.contains(&"browser_input_value"));
    assert!(!tool_names.contains(&"browser_evaluate"));

    let sid = "stdio_form";
    let sc = stdio_tool_call(
        &mut stdin,
        &rx,
        3,
        "browser_session_create",
        obj(vec![
            ("session_id", s(sid)),
            ("initial_url", s(site_url(&site, "/form"))),
        ]),
    );
    assert_eq!(
        sc.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "{sc}"
    );

    let fe = stdio_tool_call(
        &mut stdin,
        &rx,
        4,
        "browser_find_elements",
        obj(vec![("session_id", s(sid)), ("selector", s("#txt"))]),
    );
    let er = fe
        .get("structuredContent")
        .and_then(|sc| sc.get("elements"))
        .and_then(JsonValue::as_array)
        .and_then(|a| a.first())
        .and_then(|e| e.get("element_ref"))
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string();

    let fill = stdio_tool_call(
        &mut stdin,
        &rx,
        5,
        "browser_fill",
        obj(vec![
            ("session_id", s(sid)),
            ("element_ref", s(&er)),
            ("value", s("stdio-fill")),
        ]),
    );
    assert_eq!(
        fill.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "{fill}"
    );

    let ty = stdio_tool_call(
        &mut stdin,
        &rx,
        6,
        "browser_type",
        obj(vec![
            ("session_id", s(sid)),
            ("element_ref", s(&er)),
            ("value", s("-typed")),
        ]),
    );
    assert_eq!(ty.get("isError").and_then(JsonValue::as_bool), Some(false));

    let iv = stdio_tool_call(
        &mut stdin,
        &rx,
        7,
        "browser_input_value",
        obj(vec![("session_id", s(sid)), ("element_ref", s(&er))]),
    );
    assert_eq!(
        iv.get("structuredContent")
            .and_then(|sc| sc.get("value"))
            .and_then(JsonValue::as_str),
        Some("stdio-fill-typed")
    );

    // Password masking over stdio snapshot + element_info, real value via input_value.
    let pw_secret = "stdio-pw-secret-abc";
    let pw_fill = stdio_tool_call(
        &mut stdin,
        &rx,
        8,
        "browser_fill",
        obj(vec![
            ("session_id", s(sid)),
            ("selector", s("#pw")),
            ("value", s(pw_secret)),
        ]),
    );
    assert_eq!(
        pw_fill.get("isError").and_then(JsonValue::as_bool),
        Some(false)
    );
    let snap = stdio_tool_call(
        &mut stdin,
        &rx,
        9,
        "browser_snapshot",
        obj(vec![("session_id", s(sid)), ("scope", s("full"))]),
    );
    let snap_str = snap.to_json_string();
    assert!(
        !snap_str.contains(pw_secret),
        "stdio snapshot leaked password"
    );
    assert!(snap_str.contains("********"));
    let pw_fe = stdio_tool_call(
        &mut stdin,
        &rx,
        10,
        "browser_find_elements",
        obj(vec![("session_id", s(sid)), ("selector", s("#pw"))]),
    );
    let pw_er = pw_fe
        .get("structuredContent")
        .and_then(|sc| sc.get("elements"))
        .and_then(JsonValue::as_array)
        .and_then(|a| a.first())
        .and_then(|e| e.get("element_ref"))
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string();
    let pw_info = stdio_tool_call(
        &mut stdin,
        &rx,
        11,
        "browser_element_info",
        obj(vec![("session_id", s(sid)), ("element_ref", s(&pw_er))]),
    );
    assert_eq!(
        pw_info.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "{pw_info}"
    );
    assert_eq!(
        pw_info
            .get("structuredContent")
            .and_then(|sc| sc.get("value"))
            .and_then(JsonValue::as_str),
        Some("********")
    );
    let pw_iv = stdio_tool_call(
        &mut stdin,
        &rx,
        12,
        "browser_input_value",
        obj(vec![("session_id", s(sid)), ("element_ref", s(&pw_er))]),
    );
    assert_eq!(
        pw_iv
            .get("structuredContent")
            .and_then(|sc| sc.get("value"))
            .and_then(JsonValue::as_str),
        Some(pw_secret)
    );

    // File input via stdio MCP -> isError:true invalid_argument.
    let file_fill = stdio_tool_call(
        &mut stdin,
        &rx,
        13,
        "browser_fill",
        obj(vec![
            ("session_id", s(sid)),
            ("selector", s("#file")),
            ("value", s("x.txt")),
        ]),
    );
    assert_eq!(
        file_fill.get("isError").and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        file_fill
            .get("structuredContent")
            .and_then(|sc| sc.get("error"))
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_str),
        Some("invalid_argument")
    );

    // Human handoff via stdio MCP -> browser_type isError control_owner_conflict.
    let ho = stdio_tool_call(
        &mut stdin,
        &rx,
        14,
        "browser_handoff",
        obj(vec![("session_id", s(sid)), ("action", s("handoff"))]),
    );
    assert_eq!(ho.get("isError").and_then(JsonValue::as_bool), Some(false));
    let ho_fill = stdio_tool_call(
        &mut stdin,
        &rx,
        15,
        "browser_type",
        obj(vec![
            ("session_id", s(sid)),
            ("element_ref", s(&er)),
            ("value", s("no")),
        ]),
    );
    assert_eq!(
        ho_fill.get("isError").and_then(JsonValue::as_bool),
        Some(true)
    );
    assert_eq!(
        ho_fill
            .get("structuredContent")
            .and_then(|sc| sc.get("error"))
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_str),
        Some("control_owner_conflict")
    );

    let eval = stdio_tool_call(
        &mut stdin,
        &rx,
        16,
        "browser_evaluate",
        obj(vec![("script", s("1+1"))]),
    );
    assert_eq!(eval.get("isError").and_then(JsonValue::as_bool), Some(true));

    drop(stdin);
    let mut exited = false;
    for _ in 0..50 {
        if child.try_wait().unwrap().is_some() {
            exited = true;
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    if !exited {
        let _ = child.kill();
        panic!("stdio MCP server did not exit cleanly after stdin EOF");
    }
    assert_eq!(child.wait().unwrap().code(), Some(0));
    reader.join().unwrap();
    err_drain.join().unwrap();
}

#[test]
fn rest_flat_form_op_routes_and_events_do_not_leak_password() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "rest_flat");
    let r1 = handle_request(
        &pool,
        &http_req(
            "POST",
            "/api/v1/fill",
            Some(r##"{"session_id":"rest_flat","selector":"#txt","value":"flat-v"}"##),
        ),
    );
    assert_eq!(r1.status, 200);
    let r2 = handle_request(
        &pool,
        &http_req(
            "POST",
            "/api/v1/type",
            Some(r##"{"session_id":"rest_flat","selector":"#txt","value":"-t"}"##),
        ),
    );
    assert_eq!(r2.status, 200);
    let r3 = handle_request(
        &pool,
        &http_req(
            "POST",
            "/api/v1/input_value",
            Some(r##"{"session_id":"rest_flat","selector":"#txt"}"##),
        ),
    );
    assert_eq!(r3.status, 200);
    assert_eq!(
        resp_json(&r3).get("value").and_then(JsonValue::as_str),
        Some("flat-v-t")
    );

    // Password value must not leak into session events log.
    let pw_secret = "event-log-pw-secret-123";
    let pw_body =
        format!("{{\"session_id\":\"rest_flat\",\"selector\":\"#pw\",\"value\":\"{pw_secret}\"}}");
    let pw_r = handle_request(&pool, &http_req("POST", "/api/v1/fill", Some(&pw_body)));
    assert_eq!(pw_r.status, 200);
    let ev = pool
        .execute("events", &obj(vec![("session_id", s("rest_flat"))]))
        .unwrap();
    assert!(!ev.to_json_string().contains(pw_secret));
}

#[test]
fn webdriver_clear_password_and_textarea_and_method_not_allowed() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "wd_clear2");
    let ta_id = find_wd_element_ref(&pool, "wd_clear2", "#area");
    let clear = handle_webdriver_request(
        &pool,
        &http_req(
            "POST",
            &format!("/session/wd_clear2/element/{ta_id}/clear"),
            Some("{}"),
        ),
    );
    assert_eq!(clear.status, 200);
    assert_eq!(pool_live_value(&pool, "wd_clear2", &ta_id), "");

    let pw_id = find_wd_element_ref(&pool, "wd_clear2", "#pw");
    handle_webdriver_request(
        &pool,
        &http_req(
            "POST",
            &format!("/session/wd_clear2/element/{pw_id}/value"),
            Some(r#"{"text":"clear-me-pw"}"#),
        ),
    );
    assert_eq!(
        pool_live_value(&pool, "wd_clear2", &pw_id),
        "initial-pw-secretclear-me-pw"
    );
    let clear_pw = handle_webdriver_request(
        &pool,
        &http_req(
            "POST",
            &format!("/session/wd_clear2/element/{pw_id}/clear"),
            Some("{}"),
        ),
    );
    assert_eq!(clear_pw.status, 200);
    assert_eq!(pool_live_value(&pool, "wd_clear2", &pw_id), "");

    let get_clear = handle_webdriver_request(
        &pool,
        &http_req(
            "GET",
            &format!("/session/wd_clear2/element/{pw_id}/clear"),
            None,
        ),
    );
    assert_eq!(get_clear.status, 405);
}

#[test]
fn pool_form_fill_type_event_and_layout_mask_consistency_for_textarea_live() {
    let site = serve_site();
    let pool = pool_on_url(&site_url(&site, "/form"), "p_area2");
    pool.execute(
        "fill",
        &obj(vec![
            ("session_id", s("p_area2")),
            ("selector", s("#area")),
            ("value", s("area-live-xyz")),
        ]),
    )
    .unwrap();
    let er_area = elem_ref(&pool, "p_area2", "#area");
    let info = pool
        .execute(
            "element_info",
            &obj(vec![
                ("session_id", s("p_area2")),
                ("element_ref", s(&er_area)),
            ]),
        )
        .unwrap();
    assert_eq!(
        info.get("value").and_then(JsonValue::as_str),
        Some("area-live-xyz")
    );
    let find = pool
        .execute(
            "find",
            &obj(vec![
                ("session_id", s("p_area2")),
                ("query", s("area-live-xyz")),
            ]),
        )
        .unwrap();
    assert!(find.to_json_string().contains("area-live-xyz"));
}
