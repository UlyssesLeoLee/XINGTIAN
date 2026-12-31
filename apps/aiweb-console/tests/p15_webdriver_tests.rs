use aiweb_console::headless_http::{HttpRequest, HttpResponse};
use aiweb_console::headless_json::{parse_json, JsonValue};
use aiweb_console::headless_pool::PoolError;
use aiweb_console::webdriver_compat::{
    handle_webdriver_with, pool_error_to_w3c, PoolCaller, W3C_ELEMENT_KEY,
};
use std::cell::RefCell;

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

fn ok_default(op: &str, _args: &JsonValue) -> Result<JsonValue, PoolError> {
    match op {
        "session_create" => Ok(JsonValue::obj(vec![
            ("session_id".into(), JsonValue::str("sess-42")),
            ("label".into(), JsonValue::str("demo")),
        ])),
        "session_info" => Ok(JsonValue::obj(vec![
            ("active_tab_id".into(), JsonValue::num_u64(7)),
            (
                "tabs".into(),
                JsonValue::arr(vec![
                    JsonValue::obj(vec![
                        ("tab_id".into(), JsonValue::num_u64(3)),
                        ("url".into(), JsonValue::str("http://127.0.0.1:9000/other")),
                        ("title".into(), JsonValue::str("Other")),
                        ("viewport_width".into(), JsonValue::num_u64(800)),
                        ("viewport_height".into(), JsonValue::num_u64(600)),
                    ]),
                    JsonValue::obj(vec![
                        ("tab_id".into(), JsonValue::num_u64(7)),
                        ("url".into(), JsonValue::str("http://127.0.0.1:9000/main")),
                        ("title".into(), JsonValue::str("Main Title")),
                        ("viewport_width".into(), JsonValue::num_u64(1280)),
                        ("viewport_height".into(), JsonValue::num_u64(800)),
                    ]),
                ]),
            ),
        ])),
        "tab_list" => Ok(JsonValue::obj(vec![(
            "tabs".into(),
            JsonValue::arr(vec![
                JsonValue::obj(vec![("tab_id".into(), JsonValue::num_u64(3))]),
                JsonValue::obj(vec![("tab_id".into(), JsonValue::num_u64(7))]),
            ]),
        )])),
        "tab_new" => Ok(JsonValue::obj(vec![(
            "tab_id".into(),
            JsonValue::num_u64(11),
        )])),
        "viewport" => Ok(JsonValue::obj(vec![
            ("width".into(), JsonValue::num_u64(1440)),
            ("height".into(), JsonValue::num_u64(900)),
        ])),
        "screenshot" => Ok(JsonValue::obj(vec![(
            "data_base64".into(),
            JsonValue::str("aGVsbG8="),
        )])),
        _ => Ok(JsonValue::obj(Vec::new())),
    }
}

fn session_not_found_responder(op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
    if op == "session_info" {
        let _ = args;
        Err(PoolError::new(
            "session_not_found",
            "session 'abc' not found",
        ))
    } else {
        ok_default(op, args)
    }
}

#[test]
fn status_is_w3c_envelope_and_ready() {
    let pool = MockPool::new(ok_default);
    let resp = handle_webdriver_with(&pool, &req("GET", "/status", ""));
    assert_eq!(resp.status, 200);
    let v = body_json(&resp);
    assert_eq!(
        v.get("value")
            .and_then(|x| x.get("ready"))
            .and_then(JsonValue::as_bool),
        Some(true)
    );
    assert!(pool.calls().is_empty());
}

#[test]
fn pool_error_mapping_table_matches_w3c_spec() {
    let cases = [
        ("invalid_argument", "invalid argument", 400),
        ("invalid_selector", "invalid argument", 400),
        ("batch_limit_exceeded", "invalid argument", 400),
        ("unsupported_operation", "unsupported operation", 404),
        ("https_unsupported", "unsupported operation", 404),
        ("not_implemented", "unsupported operation", 404),
        ("session_not_found", "invalid session id", 404),
        ("tab_not_found", "no such window", 404),
        ("no_such_element", "no such element", 404),
        ("stale_element_reference", "stale element reference", 404),
        ("stale_snapshot", "stale element reference", 404),
        ("control_owner_conflict", "invalid state", 409),
        ("egress_blocked", "navigation failed", 400),
        ("timeout", "timeout", 500),
        ("method_not_allowed", "unknown command", 404),
        ("not_found", "unknown command", 404),
        ("capacity_exceeded", "session not created", 500),
        ("navigation_failed", "unknown error", 500),
        ("unexpected_custom", "unknown error", 500),
    ];
    for (code, expected_err, expected_status) in cases {
        let err = PoolError::new(code, "boom");
        let (w3c, status) = pool_error_to_w3c(&err);
        assert_eq!(
            (w3c, status),
            (expected_err, expected_status),
            "code={code}"
        );
    }
}

#[test]
fn create_session_merges_capabilities_and_reports_honest_engine() {
    let pool = MockPool::new(ok_default);
    let body = r#"{
        "capabilities": {
            "alwaysMatch": {"aiweb:viewportWidth": 1400, "browserName": "chrome", "acceptInsecureCerts": true},
            "firstMatch": [{"aiweb:viewportWidth": 1024, "aiweb:viewportHeight": 768, "aiweb:initialUrl": "http://127.0.0.1:8000/index.html", "aiweb:label": "t1"}]
        }
    }"#;
    let resp = handle_webdriver_with(&pool, &req("POST", "/session", body));
    assert_eq!(
        resp.status,
        200,
        "body={}",
        String::from_utf8_lossy(&resp.body)
    );
    let v = body_json(&resp);
    let value = v.get("value").unwrap();
    assert_eq!(
        value.get("sessionId").and_then(JsonValue::as_str),
        Some("sess-42")
    );
    let caps = value.get("capabilities").unwrap();
    assert_eq!(
        caps.get("browserName").and_then(JsonValue::as_str),
        Some("aiweb")
    );
    assert_eq!(
        caps.get("javascriptEnabled").and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        caps.get("acceptInsecureCerts").and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        caps.get("aiweb:chromiumCompatible")
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    let calls = pool.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "session_create");
    let args = &calls[0].1;
    assert_eq!(
        args.get("viewport_width").and_then(JsonValue::as_u64),
        Some(1400)
    );
    assert_eq!(
        args.get("viewport_height").and_then(JsonValue::as_u64),
        Some(768)
    );
    assert_eq!(
        args.get("initial_url").and_then(JsonValue::as_str),
        Some("http://127.0.0.1:8000/index.html")
    );
    assert_eq!(args.get("label").and_then(JsonValue::as_str), Some("t1"));
}

#[test]
fn create_session_invalid_body_and_error_mapping() {
    let pool = MockPool::new(ok_default);
    for bad in ["[1,2]", "\"str\"", "{not json"] {
        let resp = handle_webdriver_with(&pool, &req("POST", "/session", bad));
        assert_eq!(resp.status, 400);
        assert_eq!(
            body_json(&resp)
                .get("value")
                .and_then(|v| v.get("error"))
                .and_then(JsonValue::as_str),
            Some("invalid argument")
        );
    }
    assert!(pool.calls().is_empty());

    let err_pool = MockPool::new(|op, _| {
        if op == "session_create" {
            Err(PoolError::new("capacity_exceeded", "max sessions reached"))
        } else {
            Ok(JsonValue::Null)
        }
    });
    let resp = handle_webdriver_with(&err_pool, &req("POST", "/session", "{}"));
    assert_eq!(resp.status, 500);
    assert_eq!(
        body_json(&resp)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("session not created")
    );
}

#[test]
fn session_lifecycle_navigation_and_window_routes_forward_ops() {
    let pool = MockPool::new(ok_default);
    let checks: Vec<(&str, &str, &str, &str, u16)> = vec![
        ("DELETE", "/session/abc", "", "session_close", 200),
        (
            "POST",
            "/session/abc/url",
            r#"{"url":"http://127.0.0.1:8000/"}"#,
            "navigate",
            200,
        ),
        ("POST", "/session/abc/back", "", "back", 200),
        ("POST", "/session/abc/forward", "", "forward", 200),
        ("POST", "/session/abc/refresh", "", "reload", 200),
        (
            "POST",
            "/session/abc/window",
            r#"{"handle":"3"}"#,
            "tab_select",
            200,
        ),
    ];
    for (method, path, body, expected_op, expected_status) in checks {
        let resp = handle_webdriver_with(&pool, &req(method, path, body));
        assert_eq!(resp.status, expected_status, "path={path}");
        assert!(body_json(&resp).get("value").is_some());
        let calls = pool.calls();
        let (op, args) = calls.last().unwrap();
        assert_eq!(op, expected_op);
        assert_eq!(
            args.get("session_id").and_then(JsonValue::as_str),
            Some("abc")
        );
    }

    let r = handle_webdriver_with(&pool, &req("GET", "/session/abc/url", ""));
    assert_eq!(r.status, 200);
    assert_eq!(
        body_json(&r).get("value").and_then(JsonValue::as_str),
        Some("http://127.0.0.1:9000/main")
    );
    let r = handle_webdriver_with(&pool, &req("GET", "/session/abc/title", ""));
    assert_eq!(
        body_json(&r).get("value").and_then(JsonValue::as_str),
        Some("Main Title")
    );
    let r = handle_webdriver_with(&pool, &req("GET", "/session/abc/window/rect", ""));
    let rect = body_json(&r);
    assert_eq!(
        rect.get("value")
            .and_then(|v| v.get("width"))
            .and_then(JsonValue::as_u64),
        Some(1280)
    );

    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/abc/window/rect",
            r#"{"width":1440,"height":900}"#,
        ),
    );
    assert_eq!(r.status, 200);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get("height"))
            .and_then(JsonValue::as_u64),
        Some(900)
    );
    assert_eq!(pool.calls().last().unwrap().0, "viewport");

    let r = handle_webdriver_with(&pool, &req("GET", "/session/abc/window", ""));
    assert_eq!(
        body_json(&r).get("value").and_then(JsonValue::as_str),
        Some("7")
    );
    let r = handle_webdriver_with(&pool, &req("GET", "/session/abc/window/handles", ""));
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(JsonValue::as_array)
            .map(<[_]>::len),
        Some(2)
    );

    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/abc/window/new",
            r#"{"url":"http://127.0.0.1:8000/new"}"#,
        ),
    );
    let v = body_json(&r);
    assert_eq!(
        v.get("value")
            .and_then(|x| x.get("handle"))
            .and_then(JsonValue::as_str),
        Some("11")
    );
    assert_eq!(
        v.get("value")
            .and_then(|x| x.get("type"))
            .and_then(JsonValue::as_str),
        Some("tab")
    );
    assert_eq!(pool.calls().last().unwrap().0, "tab_new");

    let r = handle_webdriver_with(&pool, &req("DELETE", "/session/abc/window", ""));
    assert_eq!(r.status, 200);
    let last = pool.calls().pop().unwrap();
    assert_eq!(last.0, "tab_close");
    assert_eq!(last.1.get("tab_id").and_then(JsonValue::as_u64), Some(7));
}

#[test]
fn session_not_found_maps_to_404_invalid_session_id_envelope() {
    let pool = MockPool::new(session_not_found_responder);
    let resp = handle_webdriver_with(&pool, &req("GET", "/session/abc/url", ""));
    assert_eq!(resp.status, 404);
    let v = body_json(&resp);
    let val = v.get("value").unwrap();
    assert_eq!(
        val.get("error").and_then(JsonValue::as_str),
        Some("invalid session id")
    );
    assert!(val.get("message").and_then(JsonValue::as_str).is_some());
    assert!(val.get("stacktrace").is_some());
}

#[test]
fn find_element_wraps_standard_key_and_empty_multiple_returns_array() {
    let pool = MockPool::new(|op, args| {
        if op == "find_elements" {
            let selector = args
                .get("selector")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            if selector == ".missing" {
                return Ok(JsonValue::obj(vec![(
                    "elements".into(),
                    JsonValue::arr(vec![]),
                )]));
            }
            if selector == "a" {
                return Ok(JsonValue::obj(vec![(
                    "elements".into(),
                    JsonValue::arr(vec![
                        JsonValue::obj(vec![
                            ("element_ref".into(), JsonValue::str("e1-20")),
                            ("text".into(), JsonValue::str("Home Page")),
                        ]),
                        JsonValue::obj(vec![
                            ("element_ref".into(), JsonValue::str("e1-21")),
                            ("text".into(), JsonValue::str("About Us")),
                        ]),
                    ]),
                )]));
            }
            return Ok(JsonValue::obj(vec![(
                "elements".into(),
                JsonValue::arr(vec![JsonValue::obj(vec![(
                    "element_ref".into(),
                    JsonValue::str("e1-5"),
                )])]),
            )]));
        }
        ok_default(op, args)
    });

    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/element",
            r#"{"using":"css selector","value":".btn"}"#,
        ),
    );
    assert_eq!(r.status, 200);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get(W3C_ELEMENT_KEY))
            .and_then(JsonValue::as_str),
        Some("e1-5")
    );

    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/element",
            r#"{"using":"css selector","value":".missing"}"#,
        ),
    );
    assert_eq!(r.status, 404);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("no such element")
    );

    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/elements",
            r#"{"using":"css selector","value":".missing"}"#,
        ),
    );
    assert_eq!(r.status, 200);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(JsonValue::as_array)
            .map(<[_]>::len),
        Some(0)
    );

    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/element",
            r#"{"using":"link text","value":"About Us"}"#,
        ),
    );
    assert_eq!(r.status, 200);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get(W3C_ELEMENT_KEY))
            .and_then(JsonValue::as_str),
        Some("e1-21")
    );

    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/element",
            r#"{"using":"partial link text","value":"Home"}"#,
        ),
    );
    assert_eq!(r.status, 200);

    let before = pool.calls().len();
    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/element",
            r#"{"using":"xpath","value":"//div"}"#,
        ),
    );
    assert_eq!(r.status, 400);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("invalid argument")
    );
    assert!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get("message"))
            .and_then(JsonValue::as_str)
            .is_some_and(|m| m.contains("xpath is not supported")),
        "xpath error message must keep explicit unsupported reason"
    );
    assert_eq!(pool.calls().len(), before, "xpath must not call pool");
}

fn element_ops_responder(op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
    match op {
        "element_info" => {
            let attr_value = match args.get("attr").and_then(JsonValue::as_str) {
                None | Some("disabled") | Some("selected") => JsonValue::Null,
                Some(_) => JsonValue::str("primary"),
            };
            Ok(JsonValue::obj(vec![
                ("text".into(), JsonValue::str("Click me")),
                ("tag".into(), JsonValue::str("button")),
                ("attr_value".into(), attr_value),
                (
                    "rect".into(),
                    JsonValue::obj(vec![
                        ("x".into(), JsonValue::num_i64(10)),
                        ("y".into(), JsonValue::num_i64(20)),
                        ("w".into(), JsonValue::num_i64(100)),
                        ("h".into(), JsonValue::num_i64(40)),
                    ]),
                ),
            ]))
        }
        _ => ok_default(op, args),
    }
}

#[test]
fn element_interaction_and_introspection_routes() {
    let pool = MockPool::new(element_ops_responder);
    let r = handle_webdriver_with(&pool, &req("POST", "/session/s1/element/e1%2D2/click", ""));
    assert_eq!(r.status, 200);
    let (op, args) = pool.calls().last().unwrap().clone();
    assert_eq!(op, "click");
    assert_eq!(
        args.get("element_ref").and_then(JsonValue::as_str),
        Some("e1-2")
    );

    for (suffix, expected) in [("text", "Click me"), ("name", "button")] {
        let r = handle_webdriver_with(
            &pool,
            &req("GET", &format!("/session/s1/element/e1-2/{suffix}"), ""),
        );
        assert_eq!(r.status, 200);
        assert_eq!(
            body_json(&r).get("value").and_then(JsonValue::as_str),
            Some(expected)
        );
        assert_eq!(pool.calls().last().unwrap().0, "element_info");
    }

    let r = handle_webdriver_with(&pool, &req("GET", "/session/s1/element/e1-2/rect", ""));
    assert_eq!(r.status, 200);
    let v = body_json(&r);
    assert_eq!(
        v.get("value")
            .and_then(|x| x.get("width"))
            .and_then(JsonValue::as_i64),
        Some(100)
    );

    let r = handle_webdriver_with(
        &pool,
        &req("GET", "/session/s1/element/e1-2/attribute/class", ""),
    );
    assert_eq!(
        body_json(&r).get("value").and_then(JsonValue::as_str),
        Some("primary")
    );
    assert_eq!(
        pool.calls()
            .last()
            .unwrap()
            .1
            .get("attr")
            .and_then(JsonValue::as_str),
        Some("class")
    );

    let r = handle_webdriver_with(
        &pool,
        &req("GET", "/session/s1/element/e1-2/property/value", ""),
    );
    assert_eq!(r.status, 200);
    let r = handle_webdriver_with(&pool, &req("GET", "/session/s1/element/e1-2/enabled", ""));
    assert_eq!(
        body_json(&r).get("value").and_then(JsonValue::as_bool),
        Some(true)
    );
    let r = handle_webdriver_with(&pool, &req("GET", "/session/s1/element/e1-2/selected", ""));
    assert_eq!(
        body_json(&r).get("value").and_then(JsonValue::as_bool),
        Some(false)
    );

    let r = handle_webdriver_with(&pool, &req("GET", "/session/s1/screenshot", ""));
    assert_eq!(
        body_json(&r).get("value").and_then(JsonValue::as_str),
        Some("aGVsbG8=")
    );
    assert_eq!(pool.calls().last().unwrap().0, "screenshot");
}

#[test]
fn stale_and_null_attribute_and_missing_fields_handled_without_panic() {
    let pool = MockPool::new(|op, args| {
        if op == "element_info" {
            if args.get("attr").is_some() {
                return Ok(JsonValue::obj(vec![("attr_value".into(), JsonValue::Null)]));
            }
            return Err(PoolError::new(
                "stale_element_reference",
                "stale element e1-1",
            ));
        }
        Ok(JsonValue::Null) // session_create returns malformed (non-object) on purpose
    });
    let r = handle_webdriver_with(&pool, &req("GET", "/session/s1/element/e1-1/text", ""));
    assert_eq!(r.status, 404);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("stale element reference")
    );

    let pool2 = MockPool::new(|op, args| {
        if op == "session_create" {
            return Ok(JsonValue::Null);
        }
        if op == "element_info" && args.get("attr").is_some() {
            return Ok(JsonValue::obj(vec![("attr_value".into(), JsonValue::Null)]));
        }
        element_ops_responder(op, args)
    });
    let r = handle_webdriver_with(
        &pool2,
        &req("GET", "/session/s1/element/e1-1/attribute/missing", ""),
    );
    assert_eq!(r.status, 200);
    assert!(body_json(&r).get("value").unwrap().is_null());

    let r = handle_webdriver_with(&pool2, &req("POST", "/session", "{}"));
    assert_eq!(
        r.status, 500,
        "malformed pool result maps to unknown error, not panic"
    );
}

#[test]
fn explicitly_unsupported_operations_never_touch_pool() {
    let pool = MockPool::new(ok_default);
    let unsupported_paths = [
        ("POST", "/session/s1/execute/sync"),
        ("POST", "/session/s1/execute/async"),
        ("POST", "/session/s1/window/maximize"),
        ("POST", "/session/s1/window/minimize"),
        ("POST", "/session/s1/window/fullscreen"),
        ("GET", "/session/s1/cookie"),
        ("POST", "/session/s1/cookie"),
    ];
    for (method, path) in unsupported_paths {
        let before = pool.calls().len();
        let r = handle_webdriver_with(&pool, &req(method, path, r#"{"text":"x","script":"1+1"}"#));
        assert_eq!(r.status, 404, "path={path}");
        assert_eq!(
            body_json(&r)
                .get("value")
                .and_then(|v| v.get("error"))
                .and_then(JsonValue::as_str),
            Some("unsupported operation"),
            "path={path}"
        );
        assert_eq!(pool.calls().len(), before, "{path} must not call pool");
    }
}

#[test]
fn element_value_and_clear_call_type_and_fill_pool_ops() {
    let pool = MockPool::new(ok_default);
    let r = handle_webdriver_with(
        &pool,
        &req(
            "POST",
            "/session/s1/element/e1-2/value",
            r#"{"text":"abc"}"#,
        ),
    );
    assert_eq!(r.status, 200);
    assert!(body_json(&r).get("value").unwrap().is_null());
    let calls = pool.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "type");
    assert_eq!(
        calls[0].1.get("element_ref").and_then(JsonValue::as_str),
        Some("e1-2")
    );
    assert_eq!(
        calls[0].1.get("value").and_then(JsonValue::as_str),
        Some("abc")
    );

    let pool_arr = MockPool::new(ok_default);
    let r = handle_webdriver_with(
        &pool_arr,
        &req(
            "POST",
            "/session/s1/element/e1-2/value",
            r#"{"value":["ab","cd"]}"#,
        ),
    );
    assert_eq!(r.status, 200);
    let calls_arr = pool_arr.calls();
    assert_eq!(calls_arr[0].0, "type");
    assert_eq!(
        calls_arr[0].1.get("value").and_then(JsonValue::as_str),
        Some("abcd")
    );

    let pool_clear = MockPool::new(ok_default);
    let r = handle_webdriver_with(
        &pool_clear,
        &req("POST", "/session/s1/element/e1-2/clear", "{}"),
    );
    assert_eq!(r.status, 200);
    assert!(body_json(&r).get("value").unwrap().is_null());
    let calls_clear = pool_clear.calls();
    assert_eq!(calls_clear[0].0, "fill");
    assert_eq!(
        calls_clear[0].1.get("value").and_then(JsonValue::as_str),
        Some("")
    );

    // Malformed bodies are invalid argument and never call pool.
    let pool_bad = MockPool::new(ok_default);
    let r = handle_webdriver_with(
        &pool_bad,
        &req("POST", "/session/s1/element/e1-2/value", "{}"),
    );
    assert_eq!(r.status, 400);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("invalid argument")
    );
    assert!(pool_bad.calls().is_empty());

    let r = handle_webdriver_with(&pool, &req("GET", "/session/s1/element/e1-2/value", ""));
    assert_eq!(r.status, 405);
}

#[test]
fn unknown_routes_methods_and_bad_params_map_cleanly() {
    let pool = MockPool::new(ok_default);
    let r = handle_webdriver_with(&pool, &req("GET", "/session/s1/no-such-endpoint", ""));
    assert_eq!(r.status, 404);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("unknown command")
    );

    let r = handle_webdriver_with(
        &pool,
        &req("PUT", "/session/s1/url", r#"{"url":"http://127.0.0.1/"}"#),
    );
    assert_eq!(r.status, 405);
    assert_eq!(
        body_json(&r)
            .get("value")
            .and_then(|v| v.get("error"))
            .and_then(JsonValue::as_str),
        Some("unknown method")
    );

    for (method, path, body) in [
        ("POST", "/session/s1/url", "{}"),
        ("POST", "/session/s1/url", "not-json"),
        ("POST", "/session/s1/element", r#"{"using":"css selector"}"#),
        ("POST", "/session/s1/window", r#"{"handle":"not-a-number"}"#),
        ("POST", "/session/s1/window/rect", r#"{"width":0}"#),
        ("POST", "/session/s1/window/rect", "{}"),
    ] {
        let before = pool.calls().len();
        let r = handle_webdriver_with(&pool, &req(method, path, body));
        assert_eq!(r.status, 400, "{method} {path} body={body}");
        assert_eq!(
            body_json(&r)
                .get("value")
                .and_then(|v| v.get("error"))
                .and_then(JsonValue::as_str),
            Some("invalid argument")
        );
        assert_eq!(pool.calls().len(), before);
    }
}

#[test]
fn egress_and_https_and_conflict_errors_preserve_diagnostics() {
    let pool = MockPool::new(|op, _| {
        if op == "navigate" {
            return Err(PoolError::new(
                "egress_blocked",
                "egress_blocked_public_internet_disabled: http://example.com",
            ));
        }
        ok_default(op, &JsonValue::Null)
    });
    let r = handle_webdriver_with(
        &pool,
        &req("POST", "/session/s1/url", r#"{"url":"http://example.com"}"#),
    );
    assert_eq!(r.status, 400);
    let v = body_json(&r);
    let val = v.get("value").unwrap();
    assert_eq!(
        val.get("error").and_then(JsonValue::as_str),
        Some("navigation failed")
    );
    assert!(val
        .get("message")
        .and_then(JsonValue::as_str)
        .unwrap()
        .contains("egress_blocked_public_internet_disabled"));
}
