//! P19-01 WebDriver static-completion integration tests:
//! - `tag name` strict whitelist and lowercase selector mapping (no pool on reject)
//! - `enabled` / `selected` backed by real DOM attributes via `element_info`
//! - `GET /session/{sid}/element/{eid}/screenshot` and pool `screenshot` optional
//!   `element_ref` crop (`e<gen>-<node>`, `@ref`, selector) with `scroll_y` mapping,
//!   fixed `invalid_argument` zero-area/off-viewport code, and PNG pixel checks.
//!
//! Uses local loopback HTTP fixtures only; no external network, no JS, no Chrome.

use aiweb_console::headless_api::handle_request;
use aiweb_console::headless_http::{HttpRequest, HttpResponse};
use aiweb_console::headless_json::{field, parse_json, JsonValue};
use aiweb_console::headless_png::{base64_decode, base64_encode, encode_bgra_png};
use aiweb_console::headless_pool::{HeadlessPool, PoolError};
use aiweb_console::webdriver_compat::{
    handle_webdriver_request, handle_webdriver_with, PoolCaller, W3C_ELEMENT_KEY,
};
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

struct MockPool {
    calls: RefCell<Vec<(String, JsonValue)>>,
    responder: fn(&str, &JsonValue) -> Result<JsonValue, PoolError>,
}

impl MockPool {
    fn new(responder: fn(&str, &JsonValue) -> Result<JsonValue, PoolError>) -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            responder,
        }
    }

    fn calls(&self) -> Vec<(String, JsonValue)> {
        self.calls.borrow().clone()
    }
}

impl PoolCaller for MockPool {
    fn call(&self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.calls.borrow_mut().push((op.to_string(), args.clone()));
        (self.responder)(op, args)
    }
}

fn req(method: &str, path: &str, body: &str) -> HttpRequest {
    HttpRequest {
        method: method.to_string(),
        path: path.to_string(),
        query: vec![],
        headers: vec![],
        body: body.as_bytes().to_vec(),
    }
}

fn body_json(resp: &HttpResponse) -> JsonValue {
    let text = std::str::from_utf8(&resp.body).expect("utf8 body");
    parse_json(text).expect("valid json body")
}

fn response_value(resp: &HttpResponse) -> JsonValue {
    body_json(resp)
        .get("value")
        .cloned()
        .expect("W3C envelope value field")
}

fn response_error(resp: &HttpResponse) -> String {
    body_json(resp)
        .get("value")
        .and_then(|v| v.get("error"))
        .and_then(JsonValue::as_str)
        .unwrap_or_else(|| panic!("missing error in {}", String::from_utf8_lossy(&resp.body)))
        .to_string()
}

fn assert_invalid_without_pool(pool: &MockPool, body: &str) {
    let before = pool.calls().len();
    let resp = handle_webdriver_with(pool, &req("POST", "/session/s1/element", body));
    assert_eq!(resp.status, 400, "body={body}");
    assert_eq!(response_error(&resp), "invalid argument", "body={body}");
    assert_eq!(
        pool.calls().len(),
        before,
        "rejected locator must not call pool: {body}"
    );
}

fn ok_empty(op: &str, _args: &JsonValue) -> Result<JsonValue, PoolError> {
    if op == "find_elements" {
        return Ok(JsonValue::obj(vec![(
            "elements".into(),
            JsonValue::arr(Vec::new()),
        )]));
    }
    Ok(JsonValue::obj(Vec::new()))
}

fn sample_png_b64() -> String {
    let bgra = [120u8, 80u8, 20u8, 255u8].repeat(4 * 3);
    let png = encode_bgra_png(&bgra, 4, 3).unwrap();
    base64_encode(&png)
}

// ---------------------------------------------------------------------------
// tag name locator
// ---------------------------------------------------------------------------

#[test]
fn tag_name_mixed_case_lowercases_and_queries_pool() {
    let pool = MockPool::new(|op, _| {
        assert_eq!(op, "find_elements");
        Ok(JsonValue::obj(vec![(
            "elements".into(),
            JsonValue::arr(vec![JsonValue::obj(vec![(
                "element_ref".into(),
                JsonValue::str("e3-19"),
            )])]),
        )]))
    });
    for raw_tag in ["DiV", "DIV", "div", "sCrIpT"] {
        let resp = handle_webdriver_with(
            &pool,
            &req(
                "POST",
                "/session/s1/element",
                &format!(r#"{{"using":"tag name","value":"{raw_tag}"}}"#),
            ),
        );
        assert_eq!(resp.status, 200);
        assert_eq!(
            response_value(&resp)
                .get(W3C_ELEMENT_KEY)
                .and_then(JsonValue::as_str),
            Some("e3-19")
        );
    }
    let calls = pool.calls();
    assert_eq!(calls.len(), 4);
    let selectors: Vec<_> = calls
        .iter()
        .map(|(_, a)| a.get("selector").and_then(JsonValue::as_str).unwrap())
        .collect();
    assert_eq!(selectors, ["div", "div", "div", "script"]);
    for (_, args) in &calls {
        assert_eq!(args.get("limit").and_then(JsonValue::as_u64), Some(1));
        assert_eq!(
            args.get("session_id").and_then(JsonValue::as_str),
            Some("s1")
        );
    }
}

#[test]
fn tag_name_multiple_custom_tag_and_colon_tag_filter() {
    let pool = MockPool::new(|op, args| {
        assert_eq!(op, "find_elements");
        let selector = args.get("selector").and_then(JsonValue::as_str).unwrap();
        let elements = if selector == "my-widget" {
            assert_eq!(args.get("limit").and_then(JsonValue::as_u64), Some(500));
            vec![
                JsonValue::obj(vec![("element_ref".into(), JsonValue::str("e1-5"))]),
                JsonValue::obj(vec![("element_ref".into(), JsonValue::str("e1-6"))]),
            ]
        } else {
            assert_eq!(selector, "*");
            vec![
                JsonValue::obj(vec![
                    ("element_ref".into(), JsonValue::str("e1-9")),
                    ("tag".into(), JsonValue::str("other")),
                ]),
                JsonValue::obj(vec![
                    ("element_ref".into(), JsonValue::str("e1-10")),
                    ("tag".into(), JsonValue::str("ns:card")),
                ]),
            ]
        };
        Ok(JsonValue::obj(vec![(
            "elements".into(),
            JsonValue::arr(elements),
        )]))
    });

    let custom = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/elements",
            r#"{"using":"tag name","value":"My-Widget"}"#,
        ),
    );
    assert_eq!(custom.status, 200);
    assert_eq!(response_value(&custom).as_array().map(<[_]>::len), Some(2));

    let colon = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/element",
            r#"{"using":"tag name","value":"NS:Card"}"#,
        ),
    );
    assert_eq!(
        colon.status,
        200,
        "{}",
        String::from_utf8_lossy(&colon.body)
    );
    assert_eq!(
        response_value(&colon)
            .get(W3C_ELEMENT_KEY)
            .and_then(JsonValue::as_str),
        Some("e1-10")
    );
}

#[test]
fn tag_name_comma_space_and_combinator_injection_rejected_without_pool() {
    let pool = MockPool::new(ok_empty);
    for bad in [
        "div, a", "div,a", "div a", " div", "div ", "\tdiv", "div\n", "div>a", "div+a", "div~a", "",
    ] {
        assert_invalid_without_pool(
            &pool,
            &format!(
                r#"{{"using":"tag name","value":"{}"}}"#,
                escape_json_string(bad)
            ),
        );
    }
    assert!(pool.calls().is_empty());
}

#[test]
fn tag_name_quotes_brackets_parens_and_punctuation_rejected_without_pool() {
    let pool = MockPool::new(ok_empty);
    for bad in [
        "script>",
        "<div",
        "input[type=text]",
        "div#x",
        ".btn",
        "a.b",
        "div('x')",
        "div\"x",
        "div'x",
        "div/a",
        "*",
        "1div",
        "dïv",
        "ns:card>x",
        "tag;drop",
        "tag\\escape",
        "tag{rule}",
    ] {
        assert_invalid_without_pool(
            &pool,
            &format!(
                r#"{{"using":"tag name","value":"{}"}}"#,
                escape_json_string(bad)
            ),
        );
    }
    assert!(pool.calls().is_empty());
}

fn escape_json_string(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

#[test]
fn tag_name_missing_or_non_string_value_rejected_without_pool() {
    let pool = MockPool::new(ok_empty);
    for body in [
        r#"{"using":"tag name"}"#,
        r#"{"using":"tag name","value":12}"#,
        r#"{"using":"tag name","value":null}"#,
        r#"{"using":"tag name","value":""}"#,
    ] {
        assert_invalid_without_pool(&pool, body);
    }
}

#[test]
fn unknown_using_xpath_and_tag_alias_rejected_with_message_without_pool() {
    let pool = MockPool::new(ok_empty);
    for using in ["xpath", "tag_name", "id", "TAG NAME"] {
        let resp = handle_webdriver_with(
            &pool,
            &req(
                "POST",
                "/session/s1/element",
                &format!(r#"{{"using":"{using}","value":"div"}}"#),
            ),
        );
        assert_eq!(resp.status, 400);
        assert_eq!(response_error(&resp), "invalid argument");
        let msg = body_json(&resp)
            .get("value")
            .and_then(|v| v.get("message"))
            .and_then(JsonValue::as_str)
            .unwrap()
            .to_string();
        if using == "xpath" {
            assert!(msg.contains("xpath is not supported"), "msg={msg}");
        }
    }
    assert!(pool.calls().is_empty());
}

// ---------------------------------------------------------------------------
// enabled / selected
// ---------------------------------------------------------------------------

fn state_responder(op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
    if op != "element_info" {
        return Ok(JsonValue::obj(Vec::new()));
    }
    let elem = args
        .get("element_ref")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    let attr = args.get("attr").and_then(JsonValue::as_str);
    if elem == "e1-stale" {
        return Err(PoolError::new(
            "stale_element_reference",
            "stale element reference",
        ));
    }
    if elem == "e1-missing" {
        return Err(PoolError::new("no_such_element", "missing element").with_http_status(404));
    }
    let (tag, disabled_val, selected_val) = match elem {
        "btn-dis-empty" => ("button", JsonValue::str(""), JsonValue::Null),
        "btn-dis-false" => ("button", JsonValue::str("false"), JsonValue::Null),
        "btn-ok" => ("button", JsonValue::Null, JsonValue::Null),
        "div-plain" => ("div", JsonValue::Null, JsonValue::Null),
        "div-disabled" => ("div", JsonValue::str(""), JsonValue::Null),
        "opt-selected" => ("option", JsonValue::Null, JsonValue::str("")),
        "opt-selected-named" => ("option", JsonValue::Null, JsonValue::str("selected")),
        "opt-unselected" => ("option", JsonValue::Null, JsonValue::Null),
        "OPT-UPPER" => ("OPTION", JsonValue::Null, JsonValue::str("")),
        "input-checked" => ("input", JsonValue::Null, JsonValue::str("on")),
        _ => ("div", JsonValue::Null, JsonValue::Null),
    };
    let attr_value = match attr {
        Some("disabled") => disabled_val,
        Some("selected") => selected_val,
        _ => JsonValue::Null,
    };
    Ok(JsonValue::obj(vec![
        field("tag", JsonValue::str(tag)),
        field("attr_value", attr_value),
    ]))
}

fn get_bool_value(pool: &MockPool, elem: &str, kind: &str) -> bool {
    let resp = handle_webdriver_with(
        pool,
        &req("GET", &format!("/session/s1/element/{elem}/{kind}"), ""),
    );
    assert_eq!(
        resp.status,
        200,
        "elem={elem} kind={kind} body={}",
        String::from_utf8_lossy(&resp.body)
    );
    response_value(&resp).as_bool().expect("bool value")
}

#[test]
fn enabled_reads_disabled_attribute_presence_via_element_info() {
    let pool = MockPool::new(state_responder);
    assert!(!get_bool_value(&pool, "btn-dis-empty", "enabled"));
    assert!(
        !get_bool_value(&pool, "btn-dis-false", "enabled"),
        "HTML disabled is boolean presence, string 'false' still disables"
    );
    assert!(get_bool_value(&pool, "btn-ok", "enabled"));
    let calls = pool.calls();
    assert_eq!(calls.len(), 3);
    for (_, args) in &calls {
        assert_eq!(
            args.get("attr").and_then(JsonValue::as_str),
            Some("disabled")
        );
        assert_eq!(
            args.get("session_id").and_then(JsonValue::as_str),
            Some("s1")
        );
    }
}

#[test]
fn enabled_noninteractive_and_attribute_value_semantics() {
    let pool = MockPool::new(state_responder);
    assert!(get_bool_value(&pool, "div-plain", "enabled"));
    assert!(
        !get_bool_value(&pool, "div-disabled", "enabled"),
        "fixed subset rule: target disabled attribute presence only (no fieldset/CSS model)"
    );
}

#[test]
fn selected_true_only_for_option_with_selected_attribute() {
    let pool = MockPool::new(state_responder);
    assert!(get_bool_value(&pool, "opt-selected", "selected"));
    assert!(get_bool_value(&pool, "opt-selected-named", "selected"));
    assert!(get_bool_value(&pool, "OPT-UPPER", "selected"));
    assert!(!get_bool_value(&pool, "opt-unselected", "selected"));
    assert!(
        !get_bool_value(&pool, "input-checked", "selected"),
        "W3C: non-option element selected is false even with value/checked text"
    );
    assert!(!get_bool_value(&pool, "btn-ok", "selected"));
    for (op, args) in pool.calls() {
        assert_eq!(op, "element_info");
        assert_eq!(
            args.get("attr").and_then(JsonValue::as_str),
            Some("selected")
        );
    }
}

#[test]
fn enabled_and_selected_propagate_stale_and_not_found_errors() {
    let pool = MockPool::new(state_responder);
    for kind in ["enabled", "selected"] {
        let stale = handle_webdriver_with(
            &pool,
            &req("GET", &format!("/session/s1/element/e1-stale/{kind}"), ""),
        );
        assert_eq!(stale.status, 404);
        assert_eq!(response_error(&stale), "stale element reference");
        let missing = handle_webdriver_with(
            &pool,
            &req("GET", &format!("/session/s1/element/e1-missing/{kind}"), ""),
        );
        assert_eq!(missing.status, 404);
        assert_eq!(response_error(&missing), "no such element");
    }
}

#[test]
fn enabled_and_selected_reject_non_get_without_pool_calls() {
    let pool = MockPool::new(state_responder);
    for kind in ["enabled", "selected", "screenshot"] {
        let r = handle_webdriver_with(
            &pool,
            &req("POST", &format!("/session/s1/element/e1-1/{kind}"), "{}"),
        );
        assert_eq!(r.status, 405, "kind={kind}");
        assert_eq!(response_error(&r), "unknown method");
    }
    assert!(pool.calls().is_empty());
}

// ---------------------------------------------------------------------------
// WebDriver screenshot route over MockPool
// ---------------------------------------------------------------------------

#[test]
fn webdriver_element_screenshot_route_calls_screenshot_and_wraps_base64() {
    let expected = sample_png_b64();
    let pool = MockPool::new(|op, args| {
        assert_eq!(op, "screenshot");
        assert_eq!(
            args.get("element_ref").and_then(JsonValue::as_str),
            Some("e1-2")
        );
        assert_eq!(
            args.get("session_id").and_then(JsonValue::as_str),
            Some("s1")
        );
        Ok(JsonValue::obj(vec![field(
            "data_base64",
            JsonValue::str(sample_png_b64()),
        )]))
    });
    let r = handle_webdriver_with(
        &pool,
        &req("GET", "/session/s1/element/e1%2D2/screenshot", ""),
    );
    assert_eq!(r.status, 200);
    let b64 = response_value(&r).as_str().unwrap().to_string();
    assert_eq!(b64, expected);
    let png = base64_decode(&b64).unwrap();
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn webdriver_element_screenshot_maps_bounds_and_stale_errors() {
    let pool = MockPool::new(|_op, args| {
        let elem = args.get("element_ref").and_then(JsonValue::as_str).unwrap();
        match elem {
            "zero" | "offscreen" => Err(PoolError::invalid_argument("element crop invalid")),
            _ => Err(PoolError::new("stale_element_reference", "old generation")),
        }
    });
    for elem in ["zero", "offscreen"] {
        let r = handle_webdriver_with(
            &pool,
            &req("GET", &format!("/session/s1/element/{elem}/screenshot"), ""),
        );
        assert_eq!(r.status, 400);
        assert_eq!(response_error(&r), "invalid argument");
    }
    let stale = handle_webdriver_with(&pool, &req("GET", "/session/s1/element/old/screenshot", ""));
    assert_eq!(stale.status, 404);
    assert_eq!(response_error(&stale), "stale element reference");
}

#[test]
fn webdriver_page_screenshot_legacy_call_omits_element_ref() {
    let pool = MockPool::new(|op, _| {
        Ok(JsonValue::obj(vec![field(
            "data_base64",
            JsonValue::str(if op == "screenshot" { "aGVsbG8=" } else { "" }),
        )]))
    });
    let r = handle_webdriver_with(&pool, &req("GET", "/session/s1/screenshot", ""));
    assert_eq!(r.status, 200);
    assert_eq!(response_value(&r).as_str(), Some("aGVsbG8="));
    let calls = pool.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "screenshot");
    assert!(calls[0].1.get("element_ref").is_none());
}

// ---------------------------------------------------------------------------
// Real pool + real WebDriver REST fixture helpers
// ---------------------------------------------------------------------------

struct LocalSite {
    base_url: String,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for LocalSite {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn fixture_html() -> &'static str {
    // Note: ComputedStyle supports width/padding/margin (not CSS height); empty
    // block box height = pad_top + pad_bottom and is painted pure background.
    r#"<!doctype html><html><head><style>
body { margin: 0px; background-color: #f4f4f4; }
.box { display: block; border: 0px; margin: 0px; }
#topbox { width: 120px; padding-top: 25px; padding-bottom: 25px; background-color: #e02040; }
#spacer { width: 360px; padding-top: 350px; padding-bottom: 350px; background-color: #2030a0; }
#deepbox { width: 110px; padding-top: 35px; padding-bottom: 35px; background-color: #18a058; }
#tail { width: 360px; padding-top: 300px; padding-bottom: 300px; background-color: #2030a0; }
#zeroh { width: 40px; padding: 0px; margin: 0px; background-color: #e02040; }
#zerow { display: none; }
.snapbtn { width: 90px; background-color: #8844aa; }
</style></head><body>
<div id="topbox" class="box"></div>
<DiV id="mixed-div-a">mixed A</DiV><DIV id="mixed-div-b">mixed B</DIV>
<my-widget id="mw1">one</my-widget><my-widget id="mw2">two</my-widget>
<div id="spacer" class="box"></div>
<div id="deepbox" class="box"></div>
<div id="tail" class="box"></div>
<div id="zerow" class="box"></div>
<div id="zeroh" class="box"></div>
<button id="btn-ok" class="snapbtn">ok</button>
<button id="btn-disabled" disabled="disabled">no</button>
<input id="in-enabled" type="text" value="a"><input id="in-disabled" type="text" disabled value="b">
<select><option id="opt-a" value="a">A</option><option id="opt-b" value="b" selected>B</option></select>
</body></html>"#
}

fn serve_stream(mut stream: TcpStream, body: &[u8]) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut req_buf = Vec::new();
    let mut byte = [0u8; 1];
    while !req_buf.windows(4).any(|w| w == b"\r\n\r\n") && req_buf.len() < 16_384 {
        match stream.read(&mut byte) {
            Ok(1) => req_buf.push(byte[0]),
            _ => break,
        }
    }
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn start_site() -> LocalSite {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback fixture");
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let body = fixture_html().as_bytes().to_vec();
    let handle = thread::spawn(move || {
        while !stop_thread.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let body_c = body.clone();
                    thread::spawn(move || serve_stream(stream, &body_c));
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(_) => thread::sleep(Duration::from_millis(2)),
            }
        }
    });
    LocalSite {
        base_url: format!("http://{addr}"),
        stop,
        handle: Some(handle),
    }
}

fn n(v: u64) -> JsonValue {
    JsonValue::num_u64(v)
}

fn f(v: impl Into<f64>) -> JsonValue {
    JsonValue::num_f64(v.into())
}

fn s(v: &str) -> JsonValue {
    JsonValue::str(v)
}

fn obj(pairs: &[(&str, JsonValue)]) -> JsonValue {
    JsonValue::obj(pairs.iter().map(|(k, v)| field(*k, v.clone())).collect())
}

fn pool_exec(pool: &HeadlessPool, sid: &str, op: &str, extra: &[(&str, JsonValue)]) -> JsonValue {
    let mut args = vec![field("session_id", JsonValue::str(sid))];
    args.extend(extra.iter().map(|(k, v)| field(*k, v.clone())));
    pool.execute(op, &JsonValue::obj(args))
        .unwrap_or_else(|e| panic!("pool op {op} failed: {e}"))
}

fn create_pool_session(pool: &HeadlessPool, vw: u64, vh: u64) -> String {
    let created = pool
        .execute(
            "session_create",
            &obj(&[("viewport_width", n(vw)), ("viewport_height", n(vh))]),
        )
        .unwrap();
    created
        .get("session_id")
        .and_then(JsonValue::as_str)
        .expect("session_id")
        .to_string()
}

fn navigate_pool(pool: &HeadlessPool, sid: &str, url: &str) {
    pool_exec(pool, sid, "navigate", &[("url", s(url))]);
}

fn find_one_ref(pool: &HeadlessPool, sid: &str, selector: &str) -> String {
    let found = pool_exec(
        pool,
        sid,
        "find_elements",
        &[("selector", s(selector)), ("limit", n(1))],
    );
    found
        .get("elements")
        .and_then(JsonValue::as_array)
        .and_then(|a| a.first())
        .and_then(|e| e.get("element_ref"))
        .and_then(JsonValue::as_str)
        .unwrap_or_else(|| panic!("selector {selector} found no element: {found}"))
        .to_string()
}

fn doc_rect(pool: &HeadlessPool, sid: &str, element_ref: &str) -> (f32, f32, f32, f32) {
    let info = pool_exec(
        pool,
        sid,
        "element_info",
        &[("element_ref", s(element_ref))],
    );
    let r = info.get("rect").expect("layout rect");
    (
        r.get("x").and_then(JsonValue::as_f64).unwrap() as f32,
        r.get("y").and_then(JsonValue::as_f64).unwrap() as f32,
        r.get("w").and_then(JsonValue::as_f64).unwrap() as f32,
        r.get("h").and_then(JsonValue::as_f64).unwrap() as f32,
    )
}

fn expected_visible_crop_dims(
    rect: (f32, f32, f32, f32),
    scroll_y: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> (u32, u32) {
    let (rx, ry, rw, rh) = rect;
    let ix0 = rx.max(0.0);
    let iy0 = ry.max(scroll_y);
    let ix1 = (rx + rw).min(viewport_w);
    let iy1 = (ry + rh).min(scroll_y + viewport_h);
    assert!(ix1 > ix0 && iy1 > iy0, "expected non-empty intersection");
    ((ix1 - ix0).round() as u32, (iy1 - iy0).round() as u32)
}

fn element_screenshot_args(sid: &str, element_ref: &str) -> JsonValue {
    obj(&[
        ("session_id", s(sid)),
        ("element_ref", s(element_ref)),
        ("highlight_refs", JsonValue::Bool(false)),
        ("full_page", JsonValue::Bool(false)),
    ])
}

struct DecodedPng {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl DecodedPng {
    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.width + x) * 4;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    fn assert_interior_color(&self, rgb: [u8; 3]) {
        assert!(self.width >= 4 && self.height >= 4, "too small: {self:?}");
        for &(px, py) in &[
            (self.width / 2, self.height / 2),
            (self.width / 4, self.height / 4),
            (self.width * 3 / 4, self.height * 3 / 4),
        ] {
            assert_eq!(
                self.pixel(px, py),
                [rgb[0], rgb[1], rgb[2], 255],
                "pixel ({px},{py}) mismatch in {}x{}",
                self.width,
                self.height
            );
        }
    }
}

impl std::fmt::Debug for DecodedPng {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DecodedPng")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

fn ihdr_dims(png: &[u8]) -> (u32, u32) {
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    (
        u32::from_be_bytes([png[16], png[17], png[18], png[19]]),
        u32::from_be_bytes([png[20], png[21], png[22], png[23]]),
    )
}

fn decode_png_bytes(png: &[u8]) -> DecodedPng {
    let (w, h) = ihdr_dims(png);
    let (width, height) = (w as usize, h as usize);
    assert_eq!(&png[24..29], &[8, 6, 0, 0, 0], "RGBA8 non-interlaced IHDR");
    let mut pos = 8usize;
    let mut idat = Vec::new();
    while pos + 12 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        let kind = &png[pos + 4..pos + 8];
        let data = &png[pos + 8..pos + 8 + len];
        if kind == b"IDAT" {
            idat.extend_from_slice(data);
        }
        pos += 12 + len;
        if kind == b"IEND" {
            break;
        }
    }
    assert_eq!(&idat[0..2], &[0x78, 0x01]);
    let mut p = 2usize;
    let mut raw = Vec::new();
    loop {
        let hdr = idat[p];
        assert_eq!(hdr & 0x06, 0, "stored DEFLATE block expected");
        p += 1;
        let len = u16::from_le_bytes([idat[p], idat[p + 1]]);
        let nlen = u16::from_le_bytes([idat[p + 2], idat[p + 3]]);
        assert_eq!(len, !nlen);
        p += 4;
        raw.extend_from_slice(&idat[p..p + len as usize]);
        p += len as usize;
        if hdr & 1 == 1 {
            break;
        }
    }
    let stride = width * 4 + 1;
    assert_eq!(raw.len(), stride * height);
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in raw.chunks_exact(stride) {
        assert_eq!(row[0], 0, "PNG filter None expected");
        rgba.extend_from_slice(&row[1..]);
    }
    DecodedPng {
        width,
        height,
        rgba,
    }
}

fn decode_pool_png(res: &JsonValue) -> DecodedPng {
    let b64 = res.get("data_base64").and_then(JsonValue::as_str).unwrap();
    let png = base64_decode(b64).unwrap();
    let decoded = decode_png_bytes(&png);
    assert_eq!(
        res.get("width").and_then(JsonValue::as_u64),
        Some(decoded.width as u64)
    );
    assert_eq!(
        res.get("height").and_then(JsonValue::as_u64),
        Some(decoded.height as u64)
    );
    decoded
}

// ---------------------------------------------------------------------------
// Pool `screenshot` optional `element_ref` tests
// ---------------------------------------------------------------------------

#[test]
fn pool_screenshot_without_element_ref_or_null_is_unchanged() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_pool_session(&pool, 360, 300);
    navigate_pool(&pool, &sid, &format!("{}/fixture", site.base_url));

    let legacy = pool_exec(
        &pool,
        &sid,
        "screenshot",
        &[
            ("highlight_refs", JsonValue::Bool(false)),
            ("full_page", JsonValue::Bool(false)),
        ],
    );
    let explicit_null = pool
        .execute(
            "screenshot",
            &obj(&[
                ("session_id", s(&sid)),
                ("highlight_refs", JsonValue::Bool(false)),
                ("full_page", JsonValue::Bool(false)),
                ("element_ref", JsonValue::Null),
            ]),
        )
        .unwrap();
    assert_eq!(legacy.get("data_base64"), explicit_null.get("data_base64"));
    assert_eq!(legacy.get("sha256"), explicit_null.get("sha256"));
    assert_eq!(legacy.get("width").and_then(JsonValue::as_u64), Some(360));
    assert_eq!(legacy.get("height").and_then(JsonValue::as_u64), Some(300));
    let decoded = decode_pool_png(&legacy);
    assert_eq!((decoded.width, decoded.height), (360, 300));
}

#[test]
fn pool_element_screenshot_png_signature_ihdr_and_unscrolled_color() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_pool_session(&pool, 360, 300);
    navigate_pool(&pool, &sid, &format!("{}/fixture", site.base_url));

    let top_ref = find_one_ref(&pool, &sid, "#topbox");
    let rect = doc_rect(&pool, &sid, &top_ref);
    let (exp_w, exp_h) = expected_visible_crop_dims(rect, 0.0, 360.0, 300.0);
    assert_eq!((exp_w, exp_h), (120, 50));

    let res = pool
        .execute("screenshot", &element_screenshot_args(&sid, &top_ref))
        .unwrap();
    assert_eq!(res.get("scroll_y").and_then(JsonValue::as_f64), Some(0.0));
    let b64 = res.get("data_base64").and_then(JsonValue::as_str).unwrap();
    let raw_png = base64_decode(b64).unwrap();
    assert_eq!(&raw_png[0..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(ihdr_dims(&raw_png), (exp_w, exp_h));
    let decoded = decode_pool_png(&res);
    // #e02040 = (224, 32, 64); background is #f4f4f4 so color proves target crop.
    decoded.assert_interior_color([224, 32, 64]);
}

#[test]
fn pool_element_screenshot_after_scroll_maps_scroll_y_and_pixels() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_pool_session(&pool, 360, 300);
    navigate_pool(&pool, &sid, &format!("{}/fixture", site.base_url));

    let deep_ref = find_one_ref(&pool, &sid, "#deepbox");
    let before = doc_rect(&pool, &sid, &deep_ref);
    assert!(
        before.1 > 300.0,
        "deepbox must start below fold: {before:?}"
    );

    let target_scroll = (before.1 - 40.0).max(0.0);
    pool_exec(&pool, &sid, "scroll", &[("to_y", f(target_scroll))]);
    let info = pool_exec(
        &pool,
        &sid,
        "element_info",
        &[("element_ref", s(&deep_ref))],
    );
    let scroll_y = info
        .get("viewport_rect")
        .and_then(|vr| vr.get("y"))
        .and_then(|vy| {
            info.get("rect")
                .and_then(|r| r.get("y"))
                .and_then(JsonValue::as_f64)
                .zip(vy.as_f64())
        })
        .map(|(doc_y, view_y)| (doc_y - view_y) as f32)
        .unwrap();
    assert!(
        scroll_y > 100.0,
        "non-zero scroll required: scroll_y={scroll_y}"
    );

    let res = pool
        .execute("screenshot", &element_screenshot_args(&sid, &deep_ref))
        .unwrap();
    assert!(
        (res.get("scroll_y").and_then(JsonValue::as_f64).unwrap() as f32 - scroll_y).abs() < 0.01
    );
    let (exp_w, exp_h) =
        expected_visible_crop_dims(doc_rect(&pool, &sid, &deep_ref), scroll_y, 360.0, 300.0);
    let decoded = decode_pool_png(&res);
    assert_eq!(
        (decoded.width as u32, decoded.height as u32),
        (exp_w, exp_h)
    );
    assert_eq!((decoded.width, decoded.height), (110, 70));
    // Must sample the scrolled green element, not the blue spacer/tail rows that
    // an unshifted document-y crop (ignoring scroll_y) would land on.
    decoded.assert_interior_color([24, 160, 88]);
}

#[test]
fn pool_element_screenshot_supports_selector_and_snapshot_at_ref() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_pool_session(&pool, 360, 300);
    navigate_pool(&pool, &sid, &format!("{}/fixture", site.base_url));

    let by_e_ref = pool
        .execute("screenshot", &element_screenshot_args(&sid, "#topbox"))
        .unwrap();
    assert_eq!(by_e_ref.get("width").and_then(JsonValue::as_u64), Some(120));
    decode_pool_png(&by_e_ref).assert_interior_color([224, 32, 64]);

    let btn_ref = find_one_ref(&pool, &sid, "#btn-ok");
    let btn_node_id = pool_exec(&pool, &sid, "element_info", &[("element_ref", s(&btn_ref))])
        .get("node_id")
        .and_then(JsonValue::as_u64)
        .unwrap();
    let snap = pool_exec(&pool, &sid, "snapshot", &[("scope", s("full"))]);
    let at_ref = snap
        .get("refs")
        .and_then(JsonValue::as_array)
        .unwrap()
        .iter()
        .find(|r| r.get("node_id").and_then(JsonValue::as_u64) == Some(btn_node_id))
        .and_then(|r| r.get("ref"))
        .and_then(JsonValue::as_str)
        .expect("snapshot @ref for button")
        .to_string();
    assert!(at_ref.starts_with('@'));

    // Scroll button into view first (snapshot refs remain same document generation).
    let btn_rect = doc_rect(&pool, &sid, &btn_ref);
    pool_exec(
        &pool,
        &sid,
        "scroll",
        &[("to_y", f((btn_rect.1 - 20.0).max(0.0)))],
    );
    let res = pool
        .execute("screenshot", &element_screenshot_args(&sid, &at_ref))
        .unwrap();
    assert!(res.get("width").and_then(JsonValue::as_u64).unwrap() > 0);
    assert!(res.get("height").and_then(JsonValue::as_u64).unwrap() > 0);
}

#[test]
fn pool_element_screenshot_partial_intersection_clips_to_visible_area() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_pool_session(&pool, 360, 300);
    navigate_pool(&pool, &sid, &format!("{}/fixture", site.base_url));

    let deep_ref = find_one_ref(&pool, &sid, "#deepbox");
    let rect = doc_rect(&pool, &sid, &deep_ref);
    // Put top 20px of deepbox above the viewport so only the bottom 50px show.
    pool_exec(&pool, &sid, "scroll", &[("to_y", f(rect.1 + 20.0))]);
    let info = pool_exec(
        &pool,
        &sid,
        "element_info",
        &[("element_ref", s(&deep_ref))],
    );
    let doc_y = info
        .get("rect")
        .and_then(|r| r.get("y"))
        .and_then(JsonValue::as_f64)
        .unwrap() as f32;
    let view_y = info
        .get("viewport_rect")
        .and_then(|r| r.get("y"))
        .and_then(JsonValue::as_f64)
        .unwrap() as f32;
    let scroll_y = doc_y - view_y;
    let (exp_w, exp_h) =
        expected_visible_crop_dims(doc_rect(&pool, &sid, &deep_ref), scroll_y, 360.0, 300.0);
    assert!(
        exp_h > 0 && exp_h < 70,
        "partial visible height expected, got {exp_h}"
    );

    let res = pool
        .execute("screenshot", &element_screenshot_args(&sid, &deep_ref))
        .unwrap();
    let decoded = decode_pool_png(&res);
    assert_eq!(
        (decoded.width as u32, decoded.height as u32),
        (exp_w, exp_h)
    );
    decoded.assert_interior_color([24, 160, 88]);
}

#[test]
fn pool_element_screenshot_zero_area_uses_fixed_invalid_argument_code() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_pool_session(&pool, 360, 300);
    navigate_pool(&pool, &sid, &format!("{}/fixture", site.base_url));

    for sel in ["#zerow", "#zeroh"] {
        let eref = find_one_ref(&pool, &sid, sel);
        let err = pool
            .execute("screenshot", &element_screenshot_args(&sid, &eref))
            .unwrap_err();
        assert_eq!(err.code, "invalid_argument", "selector {sel}");
        assert_eq!(err.http_status, 400);

        // Malformed/empty explicit element_ref uses the same fixed token.
    }
    for bad in ["", "   "] {
        let err = pool
            .execute("screenshot", &element_screenshot_args(&sid, bad))
            .unwrap_err();
        assert_eq!(err.code, "invalid_argument");
    }
}

#[test]
fn pool_element_screenshot_offscreen_uses_fixed_invalid_argument_code() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_pool_session(&pool, 360, 300);
    navigate_pool(&pool, &sid, &format!("{}/fixture", site.base_url));

    let deep_ref = find_one_ref(&pool, &sid, "#deepbox");
    let err = pool
        .execute("screenshot", &element_screenshot_args(&sid, &deep_ref))
        .unwrap_err();
    assert_eq!(err.code, "invalid_argument");
    assert_eq!(err.http_status, 400);
    assert!(err.message.contains("visible"), "message={}", err.message);

    // Scrolling far past it (above viewport) is also out of visible area.
    pool_exec(&pool, &sid, "scroll", &[("to_y", f(5000.0))]);
    let top_ref = find_one_ref(&pool, &sid, "#topbox");
    let err2 = pool
        .execute("screenshot", &element_screenshot_args(&sid, &top_ref))
        .unwrap_err();
    assert_eq!(err2.code, "invalid_argument");
}

// ---------------------------------------------------------------------------
// Real pool WebDriver REST end-to-end tests
// ---------------------------------------------------------------------------

fn find_webdriver_ref(pool: &HeadlessPool, sid: &str, using: &str, value: &str) -> String {
    let resp = handle_webdriver_request(
        pool,
        &req(
            "POST",
            &format!("/session/{sid}/element"),
            &format!(
                r#"{{"using":"{}","value":"{}"}}"#,
                escape_json_string(using),
                escape_json_string(value)
            ),
        ),
    );
    assert_eq!(
        resp.status,
        200,
        "using={using} value={value} body={}",
        String::from_utf8_lossy(&resp.body)
    );
    response_value(&resp)
        .get(W3C_ELEMENT_KEY)
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string()
}

fn create_webdriver_session(pool: &HeadlessPool) -> String {
    let r = handle_webdriver_request(
        pool,
        &req(
            "POST",
            "/session",
            r#"{"capabilities":{"alwaysMatch":{"aiweb:viewportWidth":360,"aiweb:viewportHeight":300}}}"#,
        ),
    );
    assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
    response_value(&r)
        .get("sessionId")
        .and_then(JsonValue::as_str)
        .unwrap()
        .to_string()
}

#[test]
fn real_pool_tag_name_finds_mixed_case_html_and_custom_elements() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_webdriver_session(&pool);
    let nav = handle_webdriver_request(
        &pool,
        &req(
            "POST",
            &format!("/session/{sid}/url"),
            &format!(r#"{{"url":"{}/fixture"}}"#, site.base_url),
        ),
    );
    assert_eq!(nav.status, 200);

    let div1 = find_webdriver_ref(&pool, &sid, "tag name", "DiV");
    let name1 = handle_webdriver_request(
        &pool,
        &req("GET", &format!("/session/{sid}/element/{div1}/name"), ""),
    );
    assert_eq!(response_value(&name1).as_str(), Some("div"));

    // Multiple div matches include <DiV> and <DIV> source elements (plus layout divs).
    let divs = handle_webdriver_request(
        &pool,
        &req(
            "POST",
            &format!("/session/{sid}/elements"),
            r#"{"using":"tag name","value":"DIV"}"#,
        ),
    );
    assert_eq!(divs.status, 200);
    assert!(divs_value_count(&divs) >= 2);

    let mw = find_webdriver_ref(&pool, &sid, "tag name", "MY-WIDGET");
    let mw_name = handle_webdriver_request(
        &pool,
        &req("GET", &format!("/session/{sid}/element/{mw}/name"), ""),
    );
    assert_eq!(response_value(&mw_name).as_str(), Some("my-widget"));

    for bad in ["div, a", "div a", "input[type=text]", "script>"] {
        let r = handle_request(
            &pool,
            &req(
                "POST",
                &format!("/session/{sid}/element"),
                &format!(
                    r#"{{"using":"tag name","value":"{}"}}"#,
                    escape_json_string(bad)
                ),
            ),
        );
        assert_eq!(r.status, 400, "bad={bad}");
        assert_eq!(response_error(&r), "invalid argument");
    }
    let xp = handle_request(
        &pool,
        &req(
            "POST",
            &format!("/session/{sid}/element"),
            r#"{"using":"xpath","value":"//div"}"#,
        ),
    );
    assert_eq!(xp.status, 400);
    assert!(body_json(&xp)
        .get("value")
        .and_then(|v| v.get("message"))
        .and_then(JsonValue::as_str)
        .unwrap()
        .contains("xpath is not supported"));
}

fn divs_value_count(resp: &HttpResponse) -> usize {
    response_value(resp).as_array().map(<[_]>::len).unwrap_or(0)
}

#[test]
fn webdriver_rest_end_to_end_tag_enabled_selected_and_screenshot() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_webdriver_session(&pool);
    let nav = handle_webdriver_request(
        &pool,
        &req(
            "POST",
            &format!("/session/{sid}/url"),
            &format!(r#"{{"url":"{}/fixture"}}"#, site.base_url),
        ),
    );
    assert_eq!(nav.status, 200);

    for (elem, expected_enabled) in [
        (
            find_webdriver_ref(&pool, &sid, "css selector", "#btn-ok"),
            true,
        ),
        (
            find_webdriver_ref(&pool, &sid, "css selector", "#btn-disabled"),
            false,
        ),
        (
            find_webdriver_ref(&pool, &sid, "css selector", "#in-enabled"),
            true,
        ),
        (
            find_webdriver_ref(&pool, &sid, "css selector", "#in-disabled"),
            false,
        ),
    ] {
        let r = handle_webdriver_request(
            &pool,
            &req("GET", &format!("/session/{sid}/element/{elem}/enabled"), ""),
        );
        assert_eq!(r.status, 200);
        assert_eq!(
            response_value(&r).as_bool(),
            Some(expected_enabled),
            "enabled mismatch"
        );
    }

    let opt_selected = find_webdriver_ref(&pool, &sid, "css selector", "#opt-b");
    let opt_plain = find_webdriver_ref(&pool, &sid, "css selector", "#opt-a");
    let btn = find_webdriver_ref(&pool, &sid, "css selector", "#btn-ok");
    for (elem, expected) in [(opt_selected, true), (opt_plain, false), (btn, false)] {
        let r = handle_webdriver_request(
            &pool,
            &req(
                "GET",
                &format!("/session/{sid}/element/{elem}/selected"),
                "",
            ),
        );
        assert_eq!(r.status, 200);
        assert_eq!(response_value(&r).as_bool(), Some(expected));
    }

    let top_ref = find_webdriver_ref(&pool, &sid, "css selector", "#topbox");
    let shot = handle_request(
        &pool,
        &req(
            "GET",
            &format!("/session/{sid}/element/{top_ref}/screenshot"),
            "",
        ),
    );
    assert_eq!(shot.status, 200, "{}", String::from_utf8_lossy(&shot.body));
    let b64 = response_value(&shot).as_str().unwrap().to_string();
    let png = base64_decode(&b64).unwrap();
    assert_eq!(ihdr_dims(&png), (120, 50));
    decode_png_bytes(&png).assert_interior_color([224, 32, 64]);

    // Pool REST flat route also passes element_ref through without headless_api whitelist edits.
    let flat = handle_request(
        &pool,
        &HttpRequest {
            method: "POST".to_string(),
            path: format!("/api/v1/sessions/{sid}/screenshot"),
            query: vec![],
            headers: vec![],
            body: format!(r#"{{"element_ref":"{top_ref}"}}"#).into_bytes(),
        },
    );
    assert_eq!(flat.status, 200, "{}", String::from_utf8_lossy(&flat.body));
    assert_eq!(
        body_json(&flat).get("width").and_then(JsonValue::as_u64),
        Some(120)
    );
}

#[test]
fn webdriver_rest_element_screenshot_scrolled_pixels_and_stale_errors() {
    let site = start_site();
    let pool = HeadlessPool::new();
    let sid = create_webdriver_session(&pool);
    let url = format!("{}/fixture", site.base_url);
    navigate_pool(&pool, &sid, &url);

    let deep_ref = find_one_ref(&pool, &sid, "#deepbox");
    let deep_y = doc_rect(&pool, &sid, &deep_ref).1;
    pool_exec(&pool, &sid, "scroll", &[("to_y", f(deep_y - 40.0))]);
    let scrolled = handle_webdriver_request(
        &pool,
        &req(
            "GET",
            &format!("/session/{sid}/element/{deep_ref}/screenshot"),
            "",
        ),
    );
    assert_eq!(
        scrolled.status,
        200,
        "{}",
        String::from_utf8_lossy(&scrolled.body)
    );
    let b64 = response_value(&scrolled).as_str().unwrap().to_string();
    let decoded = decode_png_bytes(&base64_decode(&b64).unwrap());
    assert_eq!((decoded.width, decoded.height), (110, 70));
    decoded.assert_interior_color([24, 160, 88]);

    // Zero-area element via WebDriver route maps pool invalid_argument to HTTP 400.
    let zero_ref = find_webdriver_ref(&pool, &sid, "css selector", "#zerow");
    let zero = handle_webdriver_request(
        &pool,
        &req(
            "GET",
            &format!("/session/{sid}/element/{zero_ref}/screenshot"),
            "",
        ),
    );
    assert_eq!(zero.status, 400);
    assert_eq!(response_error(&zero), "invalid argument");
    assert_eq!(
        body_json(&zero)
            .get("value")
            .and_then(|v| v.get("aiweb_code"))
            .and_then(JsonValue::as_str),
        Some("invalid_argument")
    );

    // Off-viewport element via WebDriver route returns the same fixed code.
    let top_ref = find_webdriver_ref(&pool, &sid, "css selector", "#topbox");
    let off = handle_webdriver_request(
        &pool,
        &req(
            "GET",
            &format!("/session/{sid}/element/{top_ref}/screenshot"),
            "",
        ),
    );
    assert_eq!(off.status, 400);
    assert_eq!(response_error(&off), "invalid argument");

    // Navigation bumps generation: old refs stay stale on all three new endpoints.
    navigate_pool(&pool, &sid, &url);
    for path in [
        format!("/session/{sid}/element/{deep_ref}/screenshot"),
        format!("/session/{sid}/element/{deep_ref}/enabled"),
        format!("/session/{sid}/element/{deep_ref}/selected"),
    ] {
        let stale = handle_webdriver_request(&pool, &req("GET", &path, ""));
        assert_eq!(stale.status, 404, "path={path}");
        assert_eq!(
            response_error(&stale),
            "stale element reference",
            "path={path}"
        );
    }
}
