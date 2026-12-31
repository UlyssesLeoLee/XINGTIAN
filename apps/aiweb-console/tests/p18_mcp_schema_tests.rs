//! P18-03 integration tests: concrete MCP `outputSchema` validated against real
//! `HeadlessPool` `structuredContent`, annotation side-effect cross-checks,
//! `tools/list` cursor `-32602` rejection (in-process, Streamable HTTP, stdio),
//! and `browser_events.wait_ms` input schema contract (`0..=30000` ms, out-of-range
//! rejected with 400 `invalid_argument` / MCP `isError: true`, default 0 immediate).

use aiweb_console::headless_http::{HttpRequest, HttpResponse};
use aiweb_console::headless_json::{field, parse_json, JsonValue};
use aiweb_console::headless_pool::{HeadlessPool, CANONICAL_OPS};
use aiweb_console::mcp_protocol::{
    handle_json_rpc_message, handle_mcp_http_post, McpSessionContext,
};
use aiweb_console::mcp_tools::{call_tool_via_pool, tool_name_to_op, PoolMcpExecutor};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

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

// ---------------------------------------------------------------------------
// Pure-std mini JSON Schema validator used to validate `structuredContent`.
// Supports: type (string or array: object/array/string/integer/number/boolean/
// null), required, properties, items, minimum, maximum, enum and anyOf.
// Object-only keywords are evaluated only when the instance is an object (per
// JSON Schema semantics, so nullable object types work naturally).
// ---------------------------------------------------------------------------

fn type_matches(value: &JsonValue, type_name: &str) -> bool {
    match type_name {
        "object" => value.is_object(),
        "array" => value.as_array().is_some(),
        "string" => value.as_str().is_some(),
        "boolean" => value.as_bool().is_some(),
        "null" => value.is_null(),
        "number" => value.as_f64().is_some(),
        "integer" => value.as_f64().is_some_and(|n| n.fract() == 0.0),
        _ => false,
    }
}

fn validate_against_schema(
    value: &JsonValue,
    schema: &JsonValue,
    path: &str,
    errors: &mut Vec<String>,
) {
    let Some(_) = schema.as_object() else {
        errors.push(format!("{path}: schema is not an object"));
        return;
    };
    if let Some(types) = schema.get("type") {
        let ok = match types {
            JsonValue::String(t) => type_matches(value, t),
            JsonValue::Array(list) => list
                .iter()
                .any(|t| t.as_str().is_some_and(|name| type_matches(value, name))),
            _ => false,
        };
        if !ok {
            errors.push(format!(
                "{path}: type mismatch (expected {types}, got {value})"
            ));
            return;
        }
    }
    if let Some(allowed) = schema.get("enum").and_then(JsonValue::as_array) {
        if !allowed.contains(value) {
            errors.push(format!("{path}: value {value} not in enum"));
        }
    }
    if let Some(subs) = schema.get("anyOf").and_then(JsonValue::as_array) {
        let matched = subs.iter().any(|sub| {
            let mut sub_errors = Vec::new();
            validate_against_schema(value, sub, path, &mut sub_errors);
            sub_errors.is_empty()
        });
        if !matched {
            errors.push(format!("{path}: did not match any anyOf branch"));
        }
    }
    if let Some(entries) = value.as_object() {
        if let Some(required) = schema.get("required").and_then(JsonValue::as_array) {
            for req in required {
                if let Some(key) = req.as_str() {
                    if !entries.iter().any(|(k, _)| k == key) {
                        errors.push(format!("{path}: missing required property '{key}'"));
                    }
                }
            }
        }
        if let Some(props) = schema.get("properties").and_then(JsonValue::as_object) {
            for (key, sub_schema) in props {
                if let Some((_, prop_val)) = entries.iter().find(|(k, _)| k == key) {
                    validate_against_schema(prop_val, sub_schema, &format!("{path}.{key}"), errors);
                }
            }
        }
    }
    if let (Some(items), Some(item_schema)) = (value.as_array(), schema.get("items")) {
        for (idx, item) in items.iter().enumerate() {
            validate_against_schema(item, item_schema, &format!("{path}[{idx}]"), errors);
        }
    }
    if let Some(min) = schema.get("minimum").and_then(JsonValue::as_f64) {
        if let Some(n) = value.as_f64() {
            if n < min {
                errors.push(format!("{path}: {n} is below minimum {min}"));
            }
        }
    }
    if let Some(max) = schema.get("maximum").and_then(JsonValue::as_f64) {
        if let Some(n) = value.as_f64() {
            if n > max {
                errors.push(format!("{path}: {n} exceeds maximum {max}"));
            }
        }
    }
}

/// Recursively rejects bare `{}` placeholders and schemas with neither a valid
/// non-empty `type` nor a non-empty `anyOf` combinator.
fn assert_concrete_schema_node(schema: &JsonValue, path: &str) {
    let entries = schema
        .as_object()
        .unwrap_or_else(|| panic!("schema node {path} must be an object"));
    assert!(
        !entries.is_empty(),
        "empty placeholder schema {{}} at {path}"
    );
    if let Some(types) = schema.get("type") {
        let valid = match types {
            JsonValue::String(t) => [
                "object", "array", "string", "integer", "number", "boolean", "null",
            ]
            .contains(&t.as_str()),
            JsonValue::Array(list) => {
                !list.is_empty()
                    && list.iter().all(|t| {
                        t.as_str().is_some_and(|s| {
                            [
                                "object", "array", "string", "integer", "number", "boolean", "null",
                            ]
                            .contains(&s)
                        })
                    })
            }
            _ => false,
        };
        assert!(valid, "invalid or empty 'type' at {path}: {types}");
    } else {
        assert!(
            schema
                .get("anyOf")
                .and_then(JsonValue::as_array)
                .is_some_and(|a| !a.is_empty()),
            "schema node {path} lacks concrete 'type' or 'anyOf': {schema}"
        );
    }
    assert_concrete_sub_nodes(schema, path);
}

fn assert_concrete_sub_nodes(schema: &JsonValue, path: &str) {
    if let Some(props) = schema.get("properties") {
        let props_obj = props
            .as_object()
            .unwrap_or_else(|| panic!("properties at {path} must be an object"));
        for (key, sub) in props_obj {
            assert_concrete_schema_node(sub, &format!("{path}.properties.{key}"));
        }
    }
    if let Some(items) = schema.get("items") {
        assert_concrete_schema_node(items, &format!("{path}.items"));
    }
    if let Some(subs) = schema.get("anyOf").and_then(JsonValue::as_array) {
        for (idx, sub) in subs.iter().enumerate() {
            assert_concrete_schema_node(sub, &format!("{path}.anyOf[{idx}]"));
        }
    }
}

fn tool_schema_map() -> BTreeMap<String, JsonValue> {
    let exec = |_name: &str, _args: &JsonValue| JsonValue::obj(vec![]);
    let mut ctx = McpSessionContext::default();
    let msg = obj(vec![
        ("jsonrpc", s("2.0")),
        ("id", JsonValue::num_i64(1)),
        ("method", s("tools/list")),
    ]);
    let resp = handle_json_rpc_message(&exec, &msg, &mut ctx).unwrap();
    let tools = resp
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(JsonValue::as_array)
        .expect("tools/list returns tools array");
    tools
        .iter()
        .map(|t| {
            (
                t.get("name").unwrap().as_str().unwrap().to_string(),
                t.get("outputSchema").unwrap().clone(),
            )
        })
        .collect()
}

fn mcp_call(
    exec: &dyn aiweb_console::mcp_protocol::McpExecutor,
    ctx: &mut McpSessionContext,
    id: i64,
    name: &str,
    args: Vec<(&str, JsonValue)>,
) -> JsonValue {
    let req = obj(vec![
        ("jsonrpc", s("2.0")),
        ("id", JsonValue::num_i64(id)),
        ("method", s("tools/call")),
        (
            "params",
            obj(vec![
                ("name", s(name)),
                (
                    "arguments",
                    JsonValue::obj(args.into_iter().map(|(k, v)| (k.to_string(), v)).collect()),
                ),
            ]),
        ),
    ]);
    let resp = handle_json_rpc_message(exec, &req, ctx).expect("tools/call response");
    assert!(resp.get("error").is_none(), "unexpected RPC error: {resp}");
    resp.get("result").unwrap().clone()
}

fn assert_call_matches_output_schema(
    schemas: &BTreeMap<String, JsonValue>,
    exec: &dyn aiweb_console::mcp_protocol::McpExecutor,
    ctx: &mut McpSessionContext,
    id: i64,
    name: &str,
    args: Vec<(&str, JsonValue)>,
) -> JsonValue {
    let result = mcp_call(exec, ctx, id, name, args);
    assert_eq!(
        result.get("isError").and_then(JsonValue::as_bool),
        Some(false),
        "tool {name} returned isError=true: {result}"
    );
    let sc = result
        .get("structuredContent")
        .unwrap_or_else(|| panic!("{name} missing structuredContent"));
    assert!(sc.is_object(), "{name} structuredContent must be object");
    let schema = schemas
        .get(name)
        .unwrap_or_else(|| panic!("no outputSchema for {name}"));
    let mut errors = Vec::new();
    validate_against_schema(sc, schema, name, &mut errors);
    assert!(
        errors.is_empty(),
        "{name} structuredContent violated outputSchema: {errors:#?}\nstructuredContent={sc}\nschema={schema}"
    );
    sc.clone()
}

// ---------------------------------------------------------------------------
// Loopback fixture HTTP site
// ---------------------------------------------------------------------------

const PAGE_ONE: &str = r#"<!DOCTYPE html><html><head><title>P18 Schema One</title></head><body>
<h1>Primary Heading</h1><h2>Secondary Heading</h2>
<p id="intro">Hello schema world searchable paragraph with enough body text to scroll.</p>
<a id="lnk" href="/two">Go to page two</a>
<form id="f" action="/submit" method="post">
  <input id="txt" type="text" name="q" value="initial-value">
  <input id="pw" type="password" name="pw" value="secret-pw">
</form>
</body></html>"#;

const PAGE_TWO: &str = r#"<!DOCTYPE html><html><head><title>P18 Schema Two</title></head><body><h1>Page Two</h1><a href="/">Back home</a></body></html>"#;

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
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback fixture server");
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
                "/two" => PAGE_TWO,
                _ => PAGE_ONE,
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

fn new_session_on_page_one(
    site: &TestSite,
    pool: &HeadlessPool,
    ctx: &mut McpSessionContext,
) -> String {
    let exec = PoolMcpExecutor(pool.clone());
    let sc = assert_call_matches_output_schema(
        &tool_schema_map(),
        &exec,
        ctx,
        900,
        "browser_session_create",
        vec![("initial_url", s(format!("{}/", site.base)))],
    );
    sc.get("session_id")
        .and_then(JsonValue::as_str)
        .expect("session_id string")
        .to_string()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn tools_list_31_tools_have_concrete_output_schemas_and_additional_properties() {
    let tools = tool_schema_map();
    assert_eq!(tools.len(), 31);
    assert!(!tools.contains_key("browser_evaluate"));
    for (name, schema) in &tools {
        assert_eq!(
            schema.get("type").and_then(JsonValue::as_str),
            Some("object"),
            "{name}"
        );
        assert_eq!(
            schema
                .get("additionalProperties")
                .and_then(JsonValue::as_bool),
            Some(true),
            "{name} output additionalProperties must stay true"
        );
        let props = schema
            .get("properties")
            .and_then(JsonValue::as_object)
            .unwrap_or_else(|| panic!("{name} outputSchema missing properties"));
        assert!(!props.is_empty(), "{name} outputSchema properties is empty");
        assert_concrete_schema_node(schema, name);
        let required = schema
            .get("required")
            .and_then(JsonValue::as_array)
            .unwrap_or_else(|| panic!("{name} outputSchema missing required array"));
        assert!(
            !required.is_empty(),
            "{name} required should list core fields"
        );
        for r in required {
            let key = r.as_str().unwrap();
            assert!(
                props.iter().any(|(pk, _)| pk == key),
                "{name} required '{key}' not declared in properties"
            );
        }
        if name == "browser_screenshot" {
            assert!(!required.iter().any(|r| r.as_str() == Some("data_base64")));
        }
    }
}

#[test]
fn mini_json_schema_validator_self_test_accepts_and_rejects() {
    let schema = obj(vec![
        ("type", s("object")),
        (
            "properties",
            obj(vec![
                ("ok", obj(vec![("type", s("boolean"))])),
                (
                    "count",
                    obj(vec![
                        ("type", s("integer")),
                        ("minimum", JsonValue::num_i64(0)),
                        ("maximum", JsonValue::num_i64(10)),
                    ]),
                ),
                (
                    "items",
                    obj(vec![
                        ("type", s("array")),
                        (
                            "items",
                            obj(vec![("type", JsonValue::arr(vec![s("string"), s("null")]))]),
                        ),
                    ]),
                ),
                (
                    "maybe",
                    obj(vec![("type", JsonValue::arr(vec![s("string"), s("null")]))]),
                ),
            ]),
        ),
        (
            "required",
            JsonValue::arr(vec![s("ok"), s("count"), s("items")]),
        ),
        ("additionalProperties", JsonValue::Bool(true)),
    ]);

    let good = obj(vec![
        ("ok", JsonValue::Bool(true)),
        ("count", JsonValue::num_i64(5)),
        ("items", JsonValue::arr(vec![s("a"), JsonValue::Null])),
        ("maybe", JsonValue::Null),
        ("extra", JsonValue::num_i64(1)),
    ]);
    let mut errs = Vec::new();
    validate_against_schema(&good, &schema, "root", &mut errs);
    assert!(errs.is_empty(), "{errs:?}");

    for bad in [
        obj(vec![
            ("count", JsonValue::num_i64(5)),
            ("items", JsonValue::arr(vec![])),
        ]),
        obj(vec![
            ("ok", JsonValue::Bool(true)),
            ("count", JsonValue::num_i64(99)),
            ("items", JsonValue::arr(vec![])),
        ]),
        obj(vec![
            ("ok", JsonValue::str("yes")),
            ("count", JsonValue::num_i64(1)),
            ("items", JsonValue::arr(vec![])),
        ]),
        obj(vec![
            ("ok", JsonValue::Bool(true)),
            ("count", JsonValue::num_f64(1.5)),
            ("items", JsonValue::arr(vec![])),
        ]),
        obj(vec![
            ("ok", JsonValue::Bool(true)),
            ("count", JsonValue::num_i64(1)),
            ("items", JsonValue::arr(vec![JsonValue::num_i64(3)])),
        ]),
        obj(vec![
            ("ok", JsonValue::Bool(true)),
            ("count", JsonValue::num_i64(1)),
            ("items", JsonValue::arr(vec![])),
            ("maybe", JsonValue::num_i64(1)),
        ]),
    ] {
        let mut e = Vec::new();
        validate_against_schema(&bad, &schema, "root", &mut e);
        assert!(!e.is_empty(), "validator accepted invalid sample: {bad}");
    }

    let nullable_obj = obj(vec![
        ("type", JsonValue::arr(vec![s("object"), s("null")])),
        (
            "properties",
            obj(vec![("x", obj(vec![("type", s("number"))]))]),
        ),
    ]);
    let mut e = Vec::new();
    validate_against_schema(&JsonValue::Null, &nullable_obj, "r", &mut e);
    assert!(e.is_empty(), "{e:?}");
    validate_against_schema(&obj(vec![("x", s("bad"))]), &nullable_obj, "r", &mut e);
    assert_eq!(e.len(), 1);
}

#[test]
fn real_pool_session_tab_and_navigation_tools_match_output_schemas() {
    let site = serve_site();
    let pool = HeadlessPool::new();
    let exec = PoolMcpExecutor(pool.clone());
    let schemas = tool_schema_map();
    let mut ctx = McpSessionContext::default();

    let sid = new_session_on_page_one(&site, &pool, &mut ctx);
    let mut id = 1000;
    let mut call = |name: &str, extra: Vec<(&str, JsonValue)>| {
        id += 1;
        let mut args = vec![("session_id", s(sid.clone()))];
        args.extend(extra);
        assert_call_matches_output_schema(&schemas, &exec, &mut ctx, id, name, args)
    };

    call("browser_session_list", vec![]);
    call("browser_session_info", vec![]);
    let tabs = call("browser_tab_list", vec![]);
    let first_tab_id = tabs
        .get("active_tab_id")
        .and_then(JsonValue::as_u64)
        .expect("active tab id");

    let t2 = call(
        "browser_tab_new",
        vec![
            ("url", s(format!("{}/two", site.base))),
            ("activate", JsonValue::Bool(true)),
        ],
    );
    let second_tab_id = t2.get("tab_id").and_then(JsonValue::as_u64).unwrap();

    call(
        "browser_tab_select",
        vec![("tab_id", JsonValue::num_u64(second_tab_id))],
    );
    call(
        "browser_navigate",
        vec![("url", s(format!("{}/", site.base)))],
    );
    call("browser_navigate_back", vec![]);
    call("browser_navigate_forward", vec![]);
    call("browser_reload", vec![]);
    call("browser_handoff", vec![("action", s("release"))]);
    call(
        "browser_tab_close",
        vec![("tab_id", JsonValue::num_u64(first_tab_id))],
    );
    let remaining = call("browser_tab_list", vec![]);
    assert_eq!(remaining.get("count").and_then(JsonValue::as_u64), Some(1));

    // Also exercise closing the last remaining tab (replacement about:home tab branch).
    call(
        "browser_tab_close",
        vec![("tab_id", JsonValue::num_u64(second_tab_id))],
    );
    // Close the session last so all 31 tools are validated on real pool responses.
    let closed = call("browser_session_close", vec![]);
    assert_eq!(
        closed.get("closed_session_id").and_then(JsonValue::as_str),
        Some(sid.as_str())
    );
    let after = call("browser_session_list", vec![]);
    assert_eq!(after.get("count").and_then(JsonValue::as_u64), Some(0));
}

#[test]
fn real_pool_observe_form_and_interaction_tools_match_output_schemas() {
    let site = serve_site();
    let pool = HeadlessPool::new();
    let exec = PoolMcpExecutor(pool.clone());
    let schemas = tool_schema_map();
    let mut ctx = McpSessionContext::default();

    let sid = new_session_on_page_one(&site, &pool, &mut ctx);
    let mut id = 2000;
    let mut call = |name: &str, extra: Vec<(&str, JsonValue)>| {
        id += 1;
        let mut args = vec![("session_id", s(sid.clone()))];
        args.extend(extra);
        assert_call_matches_output_schema(&schemas, &exec, &mut ctx, id, name, args)
    };

    call("browser_capabilities", vec![]);
    let snap = call("browser_snapshot", vec![]);
    let snap_refs = snap.get("refs").and_then(JsonValue::as_array).unwrap();
    let link_ref = snap_refs
        .iter()
        .find(|r| r.get("href").and_then(JsonValue::as_str).is_some())
        .and_then(|r| r.get("ref"))
        .and_then(JsonValue::as_str)
        .map(str::to_string);

    let found = call("browser_find_elements", vec![("selector", s("input"))]);
    let elem_ref = found
        .get("elements")
        .and_then(JsonValue::as_array)
        .and_then(|els| els.first())
        .and_then(|e| e.get("element_ref"))
        .and_then(JsonValue::as_str)
        .expect("at least one input element_ref")
        .to_string();

    call("browser_element_info", vec![("element_ref", s(&elem_ref))]);
    call(
        "browser_element_info",
        vec![("element_ref", s(&elem_ref)), ("attr", s("value"))],
    );
    call("browser_links", vec![]);
    call(
        "browser_links",
        vec![("filter", s("page")), ("limit", JsonValue::num_u64(5))],
    );
    call("browser_find", vec![("query", s("schema"))]);

    for mode_args in [
        vec![("mode", s("outline"))],
        vec![("mode", s("text"))],
        vec![("mode", s("links"))],
        vec![("mode", s("headings"))],
        vec![("mode", s("selector")), ("selector", s("input"))],
    ] {
        call("browser_extract", mode_args);
    }

    let filled = call(
        "browser_fill",
        vec![("selector", s("#txt")), ("value", s("hello"))],
    );
    assert_eq!(
        filled.get("value").and_then(JsonValue::as_str),
        Some("hello")
    );
    call(
        "browser_type",
        vec![("selector", s("#txt")), ("value", s("!"))],
    );
    let read_back = call("browser_input_value", vec![("selector", s("#txt"))]);
    assert_eq!(
        read_back.get("value").and_then(JsonValue::as_str),
        Some("hello!")
    );
    // Password masking/nullability branches.
    call(
        "browser_fill",
        vec![("selector", s("#pw")), ("value", s("pw2"))],
    );
    call("browser_input_value", vec![("selector", s("#pw"))]);
    // Select option branch (form_result value string).
    call(
        "browser_resize",
        vec![
            ("width", JsonValue::num_f64(1000.0)),
            ("height", JsonValue::num_f64(700.0)),
        ],
    );
    call("browser_resize", vec![]);
    call(
        "browser_scroll",
        vec![("delta_y", JsonValue::num_f64(25.0))],
    );
    call("browser_zoom", vec![("action", s("in"))]);
    call(
        "browser_wait_for",
        vec![("time_ms", JsonValue::num_u64(10))],
    );

    // Pass-through check: MCP layer forwards wait_ms untouched to pool; both default
    // (0) and small bounded waits (5 ms) are within agreed 0..=30000ms contract.
    call(
        "browser_events",
        vec![
            ("since_seq", JsonValue::num_u64(0)),
            ("wait_ms", JsonValue::num_u64(0)),
        ],
    );
    call(
        "browser_events",
        vec![
            ("limit", JsonValue::num_u64(5)),
            ("wait_ms", JsonValue::num_u64(5)),
        ],
    );

    call(
        "browser_batch",
        vec![(
            "steps",
            JsonValue::arr(vec![
                obj(vec![
                    ("op", s("snapshot")),
                    ("args", obj(vec![("scope", s("viewport"))])),
                ]),
                obj(vec![
                    ("op", s("extract")),
                    ("args", obj(vec![("mode", s("outline"))])),
                ]),
            ]),
        )],
    );

    // Click modes: coordinate xy (hit/non-hit both valid), non-link element_ref,
    // and ref click on link (last because it navigates away from page one).
    call(
        "browser_click",
        vec![
            ("x", JsonValue::num_f64(5.0)),
            ("y", JsonValue::num_f64(5.0)),
        ],
    );
    let para = call("browser_find_elements", vec![("selector", s("#intro"))]);
    if let Some(p_ref) = para
        .get("elements")
        .and_then(JsonValue::as_array)
        .and_then(|els| els.first())
        .and_then(|e| e.get("element_ref"))
        .and_then(JsonValue::as_str)
    {
        call("browser_click", vec![("element_ref", s(p_ref))]);
    }
    if let Some(r) = link_ref {
        call("browser_click", vec![("ref", s(r))]);
    }

    // Compare direct call_tool_via_pool and MCP tools/call handler structuredContent.
    let direct = call_tool_via_pool(&pool, "browser_capabilities", &obj(vec![]));
    let via_rpc = mcp_call(&exec, &mut ctx, 2999, "browser_capabilities", vec![]);
    assert_eq!(
        direct.get("structuredContent"),
        via_rpc.get("structuredContent")
    );
}

#[test]
fn screenshot_structured_content_has_no_required_base64_and_valid_image_block() {
    let site = serve_site();
    let pool = HeadlessPool::new();
    let exec = PoolMcpExecutor(pool.clone());
    let schemas = tool_schema_map();
    let mut ctx = McpSessionContext::default();
    let sid = new_session_on_page_one(&site, &pool, &mut ctx);

    let schema = schemas.get("browser_screenshot").unwrap();
    let required = schema
        .get("required")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert!(
        !required.iter().any(|r| r.as_str() == Some("data_base64")),
        "data_base64 must NOT be required in browser_screenshot outputSchema"
    );
    assert_eq!(
        schema
            .get("properties")
            .and_then(|p| p.get("data_base64"))
            .and_then(|p| p.get("type"))
            .and_then(JsonValue::as_str),
        Some("string")
    );

    let result = mcp_call(
        &exec,
        &mut ctx,
        3001,
        "browser_screenshot",
        vec![
            ("session_id", s(sid.clone())),
            ("max_width", JsonValue::num_u64(400)),
        ],
    );
    assert_eq!(
        result.get("isError").and_then(JsonValue::as_bool),
        Some(false)
    );
    let sc = result.get("structuredContent").unwrap();
    assert!(
        sc.get("data_base64").is_none(),
        "base64 should be stripped into image content"
    );
    assert_eq!(
        sc.get("image_content_included")
            .and_then(JsonValue::as_bool),
        Some(true)
    );
    assert!(sc.get("width").and_then(JsonValue::as_u64).unwrap_or(0) > 0);
    assert!(sc.get("height").and_then(JsonValue::as_u64).unwrap_or(0) > 0);
    let mut errs = Vec::new();
    validate_against_schema(sc, schema, "browser_screenshot", &mut errs);
    assert!(errs.is_empty(), "{errs:?}");

    let blocks = result.get("content").and_then(JsonValue::as_array).unwrap();
    let image_block = blocks
        .iter()
        .find(|b| b.get("type").and_then(JsonValue::as_str) == Some("image"))
        .expect("screenshot result must include an image content block");
    assert_eq!(
        image_block.get("mimeType").and_then(JsonValue::as_str),
        Some("image/png")
    );
    assert!(!image_block
        .get("data")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .is_empty());
    assert!(blocks
        .iter()
        .any(|b| b.get("type").and_then(JsonValue::as_str) == Some("text")));

    // Extra additive future field must not break schema (additionalProperties: true).
    let mut augmented = sc.as_object().unwrap().to_vec();
    augmented.push(field("future_pool_field", JsonValue::Bool(true)));
    let mut extra_errs = Vec::new();
    validate_against_schema(
        &JsonValue::Object(augmented),
        schema,
        "screenshot+extra",
        &mut extra_errs,
    );
    assert!(extra_errs.is_empty(), "{extra_errs:?}");
}

#[test]
fn annotations_cross_checked_against_pool_side_effect_table() {
    // Complete 31-tool table: (tool_name, readOnly, destructive, idempotent, openWorld).
    let expected: &[(&str, bool, bool, bool, bool)] = &[
        ("browser_session_create", false, false, false, true),
        ("browser_session_list", true, false, true, false),
        ("browser_session_info", true, false, true, false),
        ("browser_session_close", false, true, true, false),
        ("browser_tab_list", true, false, true, false),
        ("browser_tab_new", false, false, false, true),
        ("browser_tab_select", false, false, true, false),
        ("browser_tab_close", false, true, true, false),
        ("browser_navigate", false, false, false, true),
        ("browser_navigate_back", false, false, false, true),
        ("browser_navigate_forward", false, false, false, true),
        ("browser_reload", false, false, true, true),
        ("browser_snapshot", true, false, false, false),
        ("browser_click", false, false, false, true),
        ("browser_find_elements", true, false, true, false),
        ("browser_element_info", true, false, true, false),
        ("browser_links", true, false, true, false),
        ("browser_find", true, false, true, false),
        ("browser_scroll", false, false, false, false),
        ("browser_zoom", false, false, false, false),
        ("browser_resize", false, false, true, false),
        ("browser_extract", true, false, true, false),
        ("browser_screenshot", true, false, false, false),
        ("browser_wait_for", true, false, true, false),
        ("browser_batch", false, false, false, true),
        ("browser_events", true, false, true, false),
        ("browser_handoff", false, false, false, false),
        ("browser_capabilities", true, false, true, false),
        ("browser_fill", false, false, true, false),
        ("browser_type", false, false, false, false),
        ("browser_input_value", true, false, true, false),
    ];
    assert_eq!(expected.len(), 31);

    let tools: Vec<JsonValue> = aiweb_console::mcp_catalog::tool_definitions();
    assert_eq!(tools.len(), 31);
    let mut by_name: BTreeMap<String, JsonValue> = BTreeMap::new();
    for t in &tools {
        by_name.insert(
            t.get("name").unwrap().as_str().unwrap().to_string(),
            t.clone(),
        );
    }

    let mut read_only_set = BTreeSet::new();
    for (name, ro, destructive, idem, ow) in expected {
        let tool = by_name
            .get(*name)
            .unwrap_or_else(|| panic!("missing {name}"));
        let ann = tool.get("annotations").unwrap();
        assert_eq!(
            ann.get("readOnlyHint").and_then(JsonValue::as_bool),
            Some(*ro),
            "{name} readOnlyHint"
        );
        assert_eq!(
            ann.get("destructiveHint").and_then(JsonValue::as_bool),
            Some(*destructive),
            "{name} destructiveHint"
        );
        assert_eq!(
            ann.get("idempotentHint").and_then(JsonValue::as_bool),
            Some(*idem),
            "{name} idempotentHint"
        );
        assert_eq!(
            ann.get("openWorldHint").and_then(JsonValue::as_bool),
            Some(*ow),
            "{name} openWorldHint"
        );
        assert!(ann.get("title").and_then(JsonValue::as_str).is_some());
        if *ro {
            read_only_set.insert(*name);
        }
        // Read-only tools never carry destructiveHint=true; navigate never idempotent.
        if *ro {
            assert!(!*destructive);
        }
    }

    let catalog_ro: BTreeSet<&str> = tools
        .iter()
        .filter(|t| {
            t.get("annotations")
                .and_then(|a| a.get("readOnlyHint"))
                .and_then(JsonValue::as_bool)
                == Some(true)
        })
        .map(|t| t.get("name").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(catalog_ro, read_only_set);

    // Explicit navigation idempotency & write-operation readOnly guards.
    assert_eq!(
        by_name["browser_navigate"]
            .get("annotations")
            .and_then(|a| a.get("idempotentHint"))
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    for write_name in [
        "browser_navigate",
        "browser_click",
        "browser_fill",
        "browser_type",
        "browser_scroll",
        "browser_session_close",
    ] {
        assert_eq!(
            by_name[write_name]
                .get("annotations")
                .and_then(|a| a.get("readOnlyHint"))
                .and_then(JsonValue::as_bool),
            Some(false),
            "{write_name} must not be readOnly"
        );
    }
}

#[test]
fn tools_list_cursor_rejection_in_process_and_streamable_http() {
    let pool = HeadlessPool::new();
    let exec = PoolMcpExecutor(pool);

    // 1) In-process handler: non-empty cursors -> -32602; omitted/"" -> 31 tools.
    let mut ctx = McpSessionContext::default();
    for (id, cursor) in [
        (10, Some(obj(vec![("cursor", s("abc"))]))),
        (11, Some(obj(vec![("cursor", JsonValue::num_i64(42))]))),
        (12, Some(obj(vec![("cursor", s(" "))]))),
        (13, None),
        (14, Some(obj(vec![("cursor", s(""))]))),
        (
            15,
            Some(obj(vec![
                ("unknown_param", s("keep-me")),
                ("cursor", s("")),
            ])),
        ),
        (16, Some(obj(vec![("other", JsonValue::num_i64(7))]))),
    ] {
        let mut entries = vec![
            field("jsonrpc", s("2.0")),
            field("id", JsonValue::num_i64(id)),
            field("method", s("tools/list")),
        ];
        if let Some(p) = cursor {
            entries.push(field("params", p));
        }
        let resp = handle_json_rpc_message(&exec, &JsonValue::Object(entries), &mut ctx).unwrap();
        if matches!(id, 10..=12) {
            assert_eq!(
                resp.get("error")
                    .and_then(|e| e.get("code"))
                    .and_then(JsonValue::as_i64),
                Some(-32602),
                "cursor case id={id} must yield -32602: {resp}"
            );
            let msg = resp
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            assert!(msg.contains("cursor") && msg.contains("full"));
            assert!(resp.get("result").is_none());
        } else {
            assert!(resp.get("error").is_none(), "{resp}");
            let result = resp.get("result").unwrap();
            assert_eq!(result.get("tools").unwrap().as_array().unwrap().len(), 31);
            assert!(result.get("nextCursor").is_none());
        }
    }

    // 2) Streamable HTTP POST transport path shares handle_json_rpc_message.
    let post = |body: &str| -> HttpResponse {
        let req = HttpRequest {
            method: "POST".into(),
            path: "/mcp".into(),
            query: vec![],
            headers: vec![("content-type".into(), "application/json".into())],
            body: body.as_bytes().to_vec(),
        };
        handle_mcp_http_post(&exec, &req, &mut McpSessionContext::default())
    };

    let bad_http = post(
        r#"{"jsonrpc":"2.0","id":20,"method":"tools/list","params":{"cursor":"opaque-page-token"}}"#,
    );
    assert_eq!(bad_http.status, 200);
    let bad_json = parse_json(&String::from_utf8_lossy(&bad_http.body)).unwrap();
    assert_eq!(
        bad_json
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_i64),
        Some(-32602)
    );

    let ok_http = post(
        r#"{"jsonrpc":"2.0","id":21,"method":"tools/list","params":{"cursor":"","extra":"ignored"}}"#,
    );
    assert_eq!(ok_http.status, 200);
    let ok_json = parse_json(&String::from_utf8_lossy(&ok_http.body)).unwrap();
    assert_eq!(
        ok_json
            .get("result")
            .and_then(|r| r.get("tools"))
            .and_then(JsonValue::as_array)
            .map(<[JsonValue]>::len),
        Some(31)
    );
}

#[test]
fn tools_list_cursor_rejection_over_real_stdio_subprocess() {
    let bin = env!("CARGO_BIN_EXE_aiweb-mcp");
    let mut child = Command::new(bin)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn aiweb-mcp binary");
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel::<String>();
    let reader = thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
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
    let mut stdin = child.stdin.take().unwrap();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut send = |line: &str| {
            stdin.write_all(line.as_bytes()).unwrap();
            stdin.write_all(b"\n").unwrap();
            stdin.flush().unwrap();
        };
        let recv = || {
            let line = rx
                .recv_timeout(Duration::from_secs(8))
                .expect("stdio response line within timeout");
            parse_json(line.trim()).expect("valid JSON line on stdout")
        };

        send(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
        );
        let init = recv();
        assert_eq!(init.get("id").and_then(JsonValue::as_i64), Some(1));

        send(
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"cursor":"stdio-next-page"}}"#,
        );
        let bad = recv();
        assert_eq!(
            bad.get("error")
                .and_then(|e| e.get("code"))
                .and_then(JsonValue::as_i64),
            Some(-32602)
        );

        send(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list","params":{"cursor":""}}"#);
        let ok = recv();
        assert_eq!(
            ok.get("result")
                .and_then(|r| r.get("tools"))
                .and_then(JsonValue::as_array)
                .map(<[JsonValue]>::len),
            Some(31)
        );
    }));

    drop(stdin);
    let mut exited = false;
    for _ in 0..50 {
        if child.try_wait().unwrap().is_some() {
            exited = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    if !exited {
        let _ = child.kill();
    }
    let _ = child.wait();
    let _ = reader.join();
    if let Err(err) = outcome {
        std::panic::resume_unwind(err);
    }
    assert!(exited, "aiweb-mcp stdio server must exit cleanly after EOF");
}

#[test]
fn browser_events_wait_ms_schema_declares_bounded_0_to_30000_integer() {
    let tools = aiweb_console::mcp_catalog::tool_definitions();
    let events_tool = tools
        .iter()
        .find(|t| t.get("name").and_then(JsonValue::as_str) == Some("browser_events"))
        .expect("browser_events in catalog");
    let input = events_tool.get("inputSchema").unwrap();
    assert_eq!(
        input
            .get("additionalProperties")
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    let required = input.get("required").and_then(JsonValue::as_array).unwrap();
    assert!(
        !required.iter().any(|r| r.as_str() == Some("wait_ms")),
        "wait_ms must be optional"
    );
    let wait = input
        .get("properties")
        .and_then(|p| p.get("wait_ms"))
        .expect("browser_events inputSchema must declare wait_ms");
    assert_eq!(
        wait.get("type").and_then(JsonValue::as_str),
        Some("integer")
    );
    assert_eq!(wait.get("minimum").and_then(JsonValue::as_u64), Some(0));
    assert_eq!(
        wait.get("maximum").and_then(JsonValue::as_u64),
        Some(30_000)
    );
    assert_eq!(wait.get("default").and_then(JsonValue::as_u64), Some(0));
    let desc = wait
        .get("description")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    // Contract shared with P18-05: 0..=30000 ms, default 0 immediate return,
    // out-of-range (<0 or >30000) -> HTTP 400 invalid_argument (MCP isError:true).
    assert!(
        desc.contains("30000") && desc.contains("400") && desc.contains("invalid_argument"),
        "wait_ms description must pin 0..=30000 and 400 invalid_argument out-of-range rule: {desc}"
    );
}

#[test]
fn browser_evaluate_absent_and_31_tools_biject_canonical_ops() {
    let tools = aiweb_console::mcp_catalog::tool_definitions();
    // P19-03: MCP stays at 31 tools; the 2 extra pool ops (export/import_session_state)
    // are pool/REST-only and intentionally not exposed as MCP tools so session form
    // values stay out of LLM tool context. Bijection holds after excluding that pair.
    assert_eq!(tools.len(), 31);
    let names: BTreeSet<&str> = tools
        .iter()
        .map(|t| t.get("name").and_then(JsonValue::as_str).unwrap())
        .collect();
    assert!(!names.contains("browser_evaluate"));
    assert_eq!(tool_name_to_op("browser_evaluate"), None);
    assert_eq!(tool_name_to_op("browser_export_session_state"), None);
    assert_eq!(tool_name_to_op("browser_import_session_state"), None);
    assert_eq!(tool_name_to_op("export_session_state"), None);
    assert_eq!(tool_name_to_op("import_session_state"), None);

    let mapped_ops: BTreeSet<&str> = names
        .iter()
        .map(|name| {
            tool_name_to_op(name).unwrap_or_else(|| panic!("no pool op mapping for {name}"))
        })
        .collect();
    let canonical: BTreeSet<&str> = CANONICAL_OPS
        .iter()
        .copied()
        .filter(|op| !matches!(*op, "export_session_state" | "import_session_state"))
        .collect();
    assert_eq!(CANONICAL_OPS.len(), 33);
    assert_eq!(canonical.len(), 31);
    assert_eq!(mapped_ops.len(), 31);
    assert_eq!(mapped_ops, canonical);
}
