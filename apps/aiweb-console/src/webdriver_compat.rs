//! W3C WebDriver REST subset (`{ "value": ... }` envelope + W3C error strings).
//!
//! Session ids are pool `session_id` strings; WebDriver element identifiers use
//! the standard key `"element-6066-11e4-a52e-4f735466cecf"` wrapping pool
//! `element_ref` strings. Form value endpoints are live text model primitives:
//! `POST /element/{id}/value` has **append** (send-keys text) semantics (maps to
//! pool `type`) and `POST /element/{id}/clear` empties the value (maps to pool
//! `fill` with `""`); `fill` replacement is exposed via pool/REST and MCP
//! `browser_fill`. Neither endpoint dispatches JavaScript `input`/`change` events,
//! submits forms or uploads files. JavaScript endpoints (`/execute/sync`,
//! `/execute/async`) still return `unsupported operation`.
//!
//! Locator strategies supported: `css selector` (alias `css`), `tag name` (strict
//! HTML tag-name character whitelist, lowercased before querying pool selectors),
//! `link text` and `partial link text`; other strategies (including `xpath`)
//! fail with HTTP 400 `invalid argument` without calling the pool.
//! `/enabled` checks target-element `disabled` attribute presence only (no
//! ancestor `<fieldset disabled>` propagation or CSS `:enabled` semantics).
//! `/selected` returns `true` only for `<option>` elements carrying the DOM
//! `selected` attribute (initial attribute model; non-option elements return
//! `false`). `/element/{id}/screenshot` delegates to pool `screenshot` with
//! `element_ref` and crops to the visible viewport intersection (or HTTP 400
//! `invalid argument` for zero-area or fully off-viewport targets).

use crate::headless_http::{HttpRequest, HttpResponse};
use crate::headless_json::{field, JsonValue};
use crate::headless_pool::{HeadlessPool, PoolError};
use std::collections::BTreeMap;

pub const W3C_ELEMENT_KEY: &str = "element-6066-11e4-a52e-4f735466cecf";

/// Minimal indirection over `HeadlessPool::execute` so routing, envelopes,
/// capability merging and W3C error mapping can be unit-tested with a mock.
pub trait PoolCaller {
    fn call(&self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError>;
    fn capabilities_doc(&self) -> JsonValue {
        crate::headless_pool::capabilities_document()
    }
}

impl PoolCaller for HeadlessPool {
    fn call(&self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.execute(op, args)
    }
}

impl<T: PoolCaller + ?Sized> PoolCaller for &T {
    fn call(&self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
        (**self).call(op, args)
    }
}

/// Pure mapping from pool error `code` to `(W3C error string, HTTP status)`.
pub fn pool_error_to_w3c(err: &PoolError) -> (&'static str, u16) {
    match err.code.as_str() {
        "invalid_argument" | "invalid_selector" | "batch_limit_exceeded" => {
            ("invalid argument", 400)
        }
        "unsupported_operation" | "https_unsupported" | "not_implemented" => {
            ("unsupported operation", 404)
        }
        "session_not_found" => ("invalid session id", 404),
        "tab_not_found" => ("no such window", 404),
        "no_such_element" => ("no such element", 404),
        "stale_element_reference" | "stale_snapshot" => ("stale element reference", 404),
        "control_owner_conflict" => ("invalid state", 409),
        "egress_blocked" => ("navigation failed", 400),
        "timeout" | "command_timeout" => ("timeout", 500),
        "method_not_allowed" | "not_found" => ("unknown command", 404),
        "capacity_exceeded" => ("session not created", 500),
        "pool_overloaded" => ("unknown error", 429),
        _ => ("unknown error", 500),
    }
}

pub fn handle_webdriver_request(pool: &HeadlessPool, req: &HttpRequest) -> HttpResponse {
    handle_webdriver_with(pool, req)
}

pub fn handle_webdriver_with<C: PoolCaller>(caller: &C, req: &HttpRequest) -> HttpResponse {
    let trimmed = req.path.trim_end_matches('/');
    let segs: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();

    if segs.first().copied() == Some("status") {
        return if segs.len() == 1 && req.method == "GET" {
            ok_value(JsonValue::obj(vec![
                field("ready", JsonValue::Bool(true)),
                field(
                    "message",
                    JsonValue::str(
                        "aiweb native pure-std HTML/CSS subset engine (loopback-only egress, no JavaScript, no TLS, in-memory sessions)",
                    ),
                ),
            ]))
        } else if segs.len() == 1 {
            unknown_method(req)
        } else {
            unknown_command(req)
        };
    }

    if segs.first().copied() != Some("session") {
        return unknown_command(req);
    }

    if segs.len() == 1 {
        return if req.method == "POST" {
            create_session(caller, req)
        } else {
            unknown_method(req)
        };
    }

    let sid = percent_decode_segment(segs[1]);
    if sid.is_empty() {
        return w3c_error(
            "invalid session id",
            404,
            "session id must not be empty",
            Vec::new(),
        );
    }
    let rest: Vec<&str> = segs[2..].to_vec();
    route_session(caller, req, &sid, &rest)
}

fn route_session<C: PoolCaller>(
    caller: &C,
    req: &HttpRequest,
    sid: &str,
    rest: &[&str],
) -> HttpResponse {
    match rest {
        [] => method_check(req, &["DELETE"], || close_session(caller, sid)),
        ["url"] => match req.method.as_str() {
            "GET" => get_session_field(caller, sid, "url"),
            "POST" => navigate(caller, sid, req),
            _ => unknown_method(req),
        },
        ["back"] => method_check(req, &["POST"], || simple_nav_op(caller, sid, "back")),
        ["forward"] => method_check(req, &["POST"], || simple_nav_op(caller, sid, "forward")),
        ["refresh"] => method_check(req, &["POST"], || simple_nav_op(caller, sid, "reload")),
        ["title"] => method_check(req, &["GET"], || get_session_field(caller, sid, "title")),
        ["window", "rect"] => match req.method.as_str() {
            "GET" => get_window_rect(caller, sid),
            "POST" => set_window_rect(caller, sid, req),
            _ => unknown_method(req),
        },
        ["window"] => match req.method.as_str() {
            "GET" => get_active_window_handle(caller, sid),
            "POST" => switch_window(caller, sid, req),
            "DELETE" => close_window(caller, sid),
            _ => unknown_method(req),
        },
        ["window", "handles"] => method_check(req, &["GET"], || window_handles(caller, sid)),
        ["window", "new"] => method_check(req, &["POST"], || new_window(caller, sid, req)),
        ["window", "maximize"] | ["window", "minimize"] | ["window", "fullscreen"] => {
            if req.method == "POST" {
                unsupported(
                    "headless native engine has no real OS window to maximize, minimize or fullscreen",
                )
            } else {
                unknown_method(req)
            }
        }
        ["cookie"] | ["cookie", ..] => unsupported(
            "persistent cookie jar WebDriver API is not supported; cookies are in-memory only",
        ),
        ["element"] => method_check(req, &["POST"], || find_element(caller, sid, req, false)),
        ["elements"] => method_check(req, &["POST"], || find_element(caller, sid, req, true)),
        ["element", el, "click"] => method_check(req, &["POST"], || element_click(caller, sid, el)),
        ["element", el, "value"] => {
            method_check(req, &["POST"], || element_send_keys(caller, sid, el, req))
        }
        ["element", el, "clear"] => method_check(req, &["POST"], || element_clear(caller, sid, el)),
        ["element", el, "text"] => method_check(req, &["GET"], || {
            element_text_or_tag(caller, sid, el, "text")
        }),
        ["element", el, "name"] => method_check(req, &["GET"], || {
            element_text_or_tag(caller, sid, el, "tag")
        }),
        ["element", el, "rect"] => method_check(req, &["GET"], || element_rect(caller, sid, el)),
        ["element", el, "attribute", name] | ["element", el, "property", name] => {
            method_check(req, &["GET"], || element_attribute(caller, sid, el, name))
        }
        ["element", el, "enabled"] => {
            method_check(req, &["GET"], || element_bool_state(caller, sid, el, true))
        }
        ["element", el, "selected"] => {
            method_check(req, &["GET"], || element_bool_state(caller, sid, el, false))
        }
        ["element", el, "screenshot"] => {
            method_check(req, &["GET"], || element_screenshot(caller, sid, el))
        }
        ["screenshot"] => method_check(req, &["GET"], || page_screenshot(caller, sid)),
        ["execute", "sync"] | ["execute", "async"] => {
            unsupported("JavaScript execution is not supported by the pure-std native engine")
        }
        _ => unknown_command(req),
    }
}

fn method_check<F: FnOnce() -> HttpResponse>(
    req: &HttpRequest,
    allowed: &[&str],
    f: F,
) -> HttpResponse {
    if allowed.contains(&req.method.as_str()) {
        f()
    } else {
        unknown_method(req)
    }
}

fn ok_value(value: JsonValue) -> HttpResponse {
    HttpResponse::json(200, &JsonValue::obj(vec![field("value", value)]))
}

fn w3c_error(
    w3c: &str,
    status: u16,
    message: &str,
    extra: Vec<(String, JsonValue)>,
) -> HttpResponse {
    let mut entries = vec![
        field("error", JsonValue::str(w3c)),
        field("message", JsonValue::str(message)),
        field("stacktrace", JsonValue::str("")),
    ];
    entries.extend(extra);
    HttpResponse::json(
        status,
        &JsonValue::obj(vec![field("value", JsonValue::obj(entries))]),
    )
}

fn pool_err_response(err: &PoolError) -> HttpResponse {
    let (w3c, status) = pool_error_to_w3c(err);
    let mut msg = if err.message.is_empty() {
        err.code.clone()
    } else {
        err.message.clone()
    };
    if err.code == "stale_snapshot" && !msg.contains("snapshot") {
        msg.push_str(" (stale snapshot reference; take a fresh snapshot)");
    }
    let mut extra = vec![
        field("aiweb_code", JsonValue::str(err.code.clone())),
        field("aiweb_status", JsonValue::num_u64(err.http_status as u64)),
    ];
    if !err.hint.is_empty() {
        extra.push(field("hint", JsonValue::str(err.hint.clone())));
    }
    w3c_error(w3c, status, &msg, extra)
}

fn invalid_arg(msg: &str) -> HttpResponse {
    w3c_error("invalid argument", 400, msg, Vec::new())
}

fn unknown_error(msg: &str) -> HttpResponse {
    w3c_error("unknown error", 500, msg, Vec::new())
}

fn unsupported(msg: &str) -> HttpResponse {
    w3c_error("unsupported operation", 404, msg, Vec::new())
}

fn no_such_element(msg: &str) -> HttpResponse {
    w3c_error("no such element", 404, msg, Vec::new())
}

fn unknown_method(req: &HttpRequest) -> HttpResponse {
    w3c_error(
        "unknown method",
        405,
        &format!(
            "method {} is not supported on path {}",
            req.method, req.path
        ),
        Vec::new(),
    )
}

fn unknown_command(req: &HttpRequest) -> HttpResponse {
    w3c_error(
        "unknown command",
        404,
        &format!("no WebDriver command matches {} {}", req.method, req.path),
        Vec::new(),
    )
}

fn percent_decode_segment(raw: &str) -> String {
    if !raw.contains('%') {
        return raw.to_string();
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push((hi * 16 + lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn call<C: PoolCaller>(caller: &C, op: &str, args: &JsonValue) -> Result<JsonValue, HttpResponse> {
    caller.call(op, args).map_err(|e| pool_err_response(&e))
}

fn id_to_string(v: &JsonValue) -> Option<String> {
    match v {
        JsonValue::String(s) if !s.is_empty() => Some(s.clone()),
        JsonValue::Number(n) => Some(n.clone()),
        _ => None,
    }
}

fn create_session<C: PoolCaller>(caller: &C, req: &HttpRequest) -> HttpResponse {
    let body = match req.json_object_body() {
        Ok(b) => b,
        Err(e) => return pool_err_response(&e),
    };
    let mut merged: BTreeMap<String, JsonValue> = BTreeMap::new();
    if let Some(caps) = body.get("capabilities") {
        if caps.is_null() {
            // Optional null capabilities treated as empty.
        } else if !caps.is_object() {
            return invalid_arg("capabilities must be a JSON object");
        } else {
            if let Some(first_match) = caps.get("firstMatch") {
                if first_match.as_array().is_none() {
                    return invalid_arg("capabilities.firstMatch must be an array");
                }
                if let Some(first_obj) = first_match
                    .as_array()
                    .and_then(|arr| arr.iter().find(|item| item.is_object()))
                    .and_then(JsonValue::as_object)
                {
                    for (k, v) in first_obj {
                        merged.insert(k.clone(), v.clone());
                    }
                }
            }
            if let Some(always) = caps.get("alwaysMatch") {
                if !always.is_object() {
                    return invalid_arg("capabilities.alwaysMatch must be an object");
                }
                if let Some(obj) = always.as_object() {
                    for (k, v) in obj {
                        merged.insert(k.clone(), v.clone());
                    }
                }
            }
        }
    }

    let mut create_args: Vec<(String, JsonValue)> = Vec::new();
    if let Some(w) = merged
        .get("aiweb:viewportWidth")
        .and_then(JsonValue::as_u64)
    {
        create_args.push(field("viewport_width", JsonValue::num_u64(w)));
    }
    if let Some(h) = merged
        .get("aiweb:viewportHeight")
        .and_then(JsonValue::as_u64)
    {
        create_args.push(field("viewport_height", JsonValue::num_u64(h)));
    }
    if let Some(url) = merged
        .get("aiweb:initialUrl")
        .or_else(|| merged.get("aiweb:initial_url"))
        .and_then(JsonValue::as_str)
        .filter(|s| !s.is_empty())
    {
        create_args.push(field("initial_url", JsonValue::str(url)));
    }
    if let Some(label) = merged.get("aiweb:label").and_then(JsonValue::as_str) {
        create_args.push(field("label", JsonValue::str(label)));
    }

    let created = match call(caller, "session_create", &JsonValue::obj(create_args)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    if !created.is_object() {
        return unknown_error("session_create returned a non-object result");
    }
    let sid = created
        .get("session_id")
        .or_else(|| created.get("id"))
        .and_then(id_to_string);
    let Some(sid) = sid else {
        return unknown_error("session_create result missing session_id");
    };

    let mut caps = vec![
        field("browserName", JsonValue::str("aiweb")),
        field("browserVersion", JsonValue::str("0.1.0")),
        field("platformName", JsonValue::str(std::env::consts::OS)),
        field("acceptInsecureCerts", JsonValue::Bool(false)),
        field("javascriptEnabled", JsonValue::Bool(false)),
        field("aiweb:engine", JsonValue::str("pure-std-html-css-subset")),
        field("aiweb:chromiumCompatible", JsonValue::Bool(false)),
        field("aiweb:egressPolicy", JsonValue::str("LoopbackOnly")),
    ];
    let label = created
        .get("label")
        .and_then(JsonValue::as_str)
        .or_else(|| merged.get("aiweb:label").and_then(JsonValue::as_str));
    if let Some(label) = label {
        caps.push(field("aiweb:label", JsonValue::str(label)));
    }

    ok_value(JsonValue::obj(vec![
        field("sessionId", JsonValue::str(sid)),
        field("capabilities", JsonValue::obj(caps)),
    ]))
}

fn close_session<C: PoolCaller>(caller: &C, sid: &str) -> HttpResponse {
    let args = JsonValue::obj(vec![field("session_id", JsonValue::str(sid))]);
    match call(caller, "session_close", &args) {
        Ok(_) => ok_value(JsonValue::Null),
        Err(resp) => resp,
    }
}

fn session_info<C: PoolCaller>(caller: &C, sid: &str) -> Result<JsonValue, HttpResponse> {
    let args = JsonValue::obj(vec![field("session_id", JsonValue::str(sid))]);
    call(caller, "session_info", &args)
}

fn active_tab_field(session_info: &JsonValue, field_name: &str) -> Option<JsonValue> {
    let active_id = session_info.get("active_tab_id").and_then(id_to_string);
    if let Some(tabs) = session_info.get("tabs").and_then(JsonValue::as_array) {
        if let Some(active) = active_id.as_deref() {
            if let Some(found) = tabs
                .iter()
                .find(|t| t.get("tab_id").and_then(id_to_string).as_deref() == Some(active))
            {
                if let Some(v) = found.get(field_name) {
                    return Some(v.clone());
                }
            }
        }
        if let Some(first) = tabs.first() {
            if let Some(v) = first.get(field_name) {
                return Some(v.clone());
            }
        }
    }
    session_info.get(field_name).cloned()
}

fn active_tab_id_string(info: &JsonValue) -> Option<String> {
    if let Some(id) = info.get("active_tab_id").and_then(id_to_string) {
        return Some(id);
    }
    let tabs = info.get("tabs").and_then(JsonValue::as_array)?;
    tabs.first()?.get("tab_id").and_then(id_to_string)
}

fn tab_id_json(raw: &str) -> JsonValue {
    match raw.parse::<u64>() {
        Ok(n) => JsonValue::num_u64(n),
        Err(_) => JsonValue::str(raw),
    }
}

fn get_session_field<C: PoolCaller>(caller: &C, sid: &str, field_name: &str) -> HttpResponse {
    let info = match session_info(caller, sid) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match active_tab_field(&info, field_name).and_then(|v| v.as_str().map(str::to_string)) {
        Some(s) => ok_value(JsonValue::str(s)),
        None => unknown_error(&format!("session_info missing string field '{field_name}'")),
    }
}

fn navigate<C: PoolCaller>(caller: &C, sid: &str, req: &HttpRequest) -> HttpResponse {
    let body = match req.json_object_body() {
        Ok(b) => b,
        Err(e) => return pool_err_response(&e),
    };
    let Some(url) = body
        .get("url")
        .and_then(JsonValue::as_str)
        .filter(|s| !s.is_empty())
    else {
        return invalid_arg("navigate requires non-empty string field 'url'");
    };
    let args = JsonValue::obj(vec![
        field("session_id", JsonValue::str(sid)),
        field("url", JsonValue::str(url)),
    ]);
    match call(caller, "navigate", &args) {
        Ok(_) => ok_value(JsonValue::Null),
        Err(resp) => resp,
    }
}

fn simple_nav_op<C: PoolCaller>(caller: &C, sid: &str, op: &str) -> HttpResponse {
    let args = JsonValue::obj(vec![field("session_id", JsonValue::str(sid))]);
    match call(caller, op, &args) {
        Ok(_) => ok_value(JsonValue::Null),
        Err(resp) => resp,
    }
}

fn rect_from_width_height(w: &JsonValue, h: &JsonValue) -> JsonValue {
    JsonValue::obj(vec![
        field("x", JsonValue::num_i64(0)),
        field("y", JsonValue::num_i64(0)),
        field("width", w.clone()),
        field("height", h.clone()),
    ])
}

fn rect_from_session_info(info: &JsonValue) -> Option<JsonValue> {
    let w = active_tab_field(info, "viewport_width")?;
    let h = active_tab_field(info, "viewport_height")?;
    if w.as_f64()? <= 0.0 || h.as_f64()? <= 0.0 {
        return None;
    }
    Some(rect_from_width_height(&w, &h))
}

fn get_window_rect<C: PoolCaller>(caller: &C, sid: &str) -> HttpResponse {
    let info = match session_info(caller, sid) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match rect_from_session_info(&info) {
        Some(r) => ok_value(r),
        None => unknown_error("session_info missing valid viewport_width/viewport_height"),
    }
}

fn positive_num(v: &JsonValue) -> Option<JsonValue> {
    v.as_f64().filter(|n| *n > 0.0).map(|_| v.clone())
}

fn set_window_rect<C: PoolCaller>(caller: &C, sid: &str, req: &HttpRequest) -> HttpResponse {
    let body = match req.json_object_body() {
        Ok(b) => b,
        Err(e) => return pool_err_response(&e),
    };
    let w = match body.get("width") {
        Some(v) if !v.is_null() => match positive_num(v) {
            Some(w) => Some(w),
            None => return invalid_arg("width must be a positive number"),
        },
        _ => None,
    };
    let h = match body.get("height") {
        Some(v) if !v.is_null() => match positive_num(v) {
            Some(h) => Some(h),
            None => return invalid_arg("height must be a positive number"),
        },
        _ => None,
    };
    if w.is_none() && h.is_none() {
        return invalid_arg("window/rect requires at least one of width or height");
    }
    let mut args = vec![field("session_id", JsonValue::str(sid))];
    if let Some(w) = &w {
        args.push(field("width", w.clone()));
    }
    if let Some(h) = &h {
        args.push(field("height", h.clone()));
    }
    let result = match call(caller, "viewport", &JsonValue::obj(args)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let out_w = result
        .get("width")
        .or_else(|| result.get("viewport_width"))
        .and_then(positive_num)
        .or(w);
    let out_h = result
        .get("height")
        .or_else(|| result.get("viewport_height"))
        .and_then(positive_num)
        .or(h);
    if let (Some(w), Some(h)) = (out_w, out_h) {
        return ok_value(rect_from_width_height(&w, &h));
    }
    match session_info(caller, sid)
        .ok()
        .and_then(|info| rect_from_session_info(&info))
    {
        Some(r) => ok_value(r),
        None => unknown_error("viewport result missing width/height"),
    }
}

fn get_active_window_handle<C: PoolCaller>(caller: &C, sid: &str) -> HttpResponse {
    let info = match session_info(caller, sid) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match active_tab_id_string(&info) {
        Some(id) => ok_value(JsonValue::str(id)),
        None => unknown_error("session_info missing active tab_id"),
    }
}

fn window_handles<C: PoolCaller>(caller: &C, sid: &str) -> HttpResponse {
    let args = JsonValue::obj(vec![field("session_id", JsonValue::str(sid))]);
    let res = match call(caller, "tab_list", &args) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let tabs = res
        .get("tabs")
        .and_then(JsonValue::as_array)
        .or_else(|| res.as_array());
    let Some(tabs) = tabs else {
        return unknown_error("tab_list result missing tabs array");
    };
    let mut handles = Vec::with_capacity(tabs.len());
    for t in tabs {
        match t
            .get("tab_id")
            .and_then(id_to_string)
            .or_else(|| id_to_string(t))
        {
            Some(id) => handles.push(JsonValue::str(id)),
            None => return unknown_error("tab_list entry missing tab_id"),
        }
    }
    ok_value(JsonValue::arr(handles))
}

fn switch_window<C: PoolCaller>(caller: &C, sid: &str, req: &HttpRequest) -> HttpResponse {
    let body = match req.json_object_body() {
        Ok(b) => b,
        Err(e) => return pool_err_response(&e),
    };
    let handle = body
        .get("handle")
        .and_then(JsonValue::as_str)
        .and_then(|s| s.parse::<u64>().ok());
    let Some(tab_id) = handle else {
        return invalid_arg("window switch requires string 'handle' holding a u64 tab id");
    };
    let args = JsonValue::obj(vec![
        field("session_id", JsonValue::str(sid)),
        field("tab_id", JsonValue::num_u64(tab_id)),
    ]);
    match call(caller, "tab_select", &args) {
        Ok(_) => ok_value(JsonValue::Null),
        Err(resp) => resp,
    }
}

fn new_window<C: PoolCaller>(caller: &C, sid: &str, req: &HttpRequest) -> HttpResponse {
    let body = match req.json_object_body() {
        Ok(b) => b,
        Err(e) => return pool_err_response(&e),
    };
    let mut args = vec![
        field("session_id", JsonValue::str(sid)),
        field(
            "activate",
            JsonValue::Bool(
                body.get("activate")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(true),
            ),
        ),
    ];
    if let Some(url) = body
        .get("url")
        .and_then(JsonValue::as_str)
        .filter(|s| !s.is_empty())
    {
        args.push(field("url", JsonValue::str(url)));
    }
    let res = match call(caller, "tab_new", &JsonValue::obj(args)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match res.get("tab_id").and_then(id_to_string) {
        Some(id) => ok_value(JsonValue::obj(vec![
            field("handle", JsonValue::str(id)),
            field("type", JsonValue::str("tab")),
        ])),
        None => unknown_error("tab_new result missing tab_id"),
    }
}

fn close_window<C: PoolCaller>(caller: &C, sid: &str) -> HttpResponse {
    let info = match session_info(caller, sid) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let Some(tab_id_str) = active_tab_id_string(&info) else {
        return unknown_error("session_info missing active tab_id for close window");
    };
    let args = JsonValue::obj(vec![
        field("session_id", JsonValue::str(sid)),
        field("tab_id", tab_id_json(&tab_id_str)),
    ]);
    match call(caller, "tab_close", &args) {
        Ok(_) => ok_value(JsonValue::Null),
        Err(resp) => resp,
    }
}

fn wrap_element(element_ref: &str) -> JsonValue {
    JsonValue::obj(vec![field(W3C_ELEMENT_KEY, JsonValue::str(element_ref))])
}

fn find_element<C: PoolCaller>(
    caller: &C,
    sid: &str,
    req: &HttpRequest,
    multiple: bool,
) -> HttpResponse {
    let body = match req.json_object_body() {
        Ok(b) => b,
        Err(e) => return pool_err_response(&e),
    };
    let using = body.get("using").and_then(JsonValue::as_str).unwrap_or("");
    let value = body.get("value").and_then(JsonValue::as_str).unwrap_or("");
    if using.is_empty() || value.is_empty() {
        return invalid_arg("element location requires non-empty 'using' and 'value' strings");
    }

    match using {
        "css selector" | "css" | "tag name" => {
            let selector = if using == "tag name" {
                match normalize_tag_name_locator(value) {
                    Ok(tag) => tag,
                    Err(msg) => return invalid_arg(&msg),
                }
            } else {
                value.to_string()
            };
            // Pool tag selectors only accept [A-Za-z0-9_-]; namespaced tags with
            // a whitelisted ':' use the universal selector and exact tag filter.
            let filter_by_tag = using == "tag name" && selector.contains(':');
            let pool_selector = if filter_by_tag {
                "*"
            } else {
                selector.as_str()
            };
            let limit = if multiple || filter_by_tag { 500 } else { 1 };
            let args = JsonValue::obj(vec![
                field("session_id", JsonValue::str(sid)),
                field("selector", JsonValue::str(pool_selector)),
                field("limit", JsonValue::num_u64(limit)),
            ]);
            let res = match call(caller, "find_elements", &args) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let Some(items) = res.get("elements").and_then(JsonValue::as_array) else {
                return unknown_error("find_elements result missing elements array");
            };
            let filtered;
            let matched_items = if filter_by_tag {
                filtered = items
                    .iter()
                    .filter(|item| {
                        item.get("tag")
                            .and_then(JsonValue::as_str)
                            .is_some_and(|t| t.eq_ignore_ascii_case(&selector))
                    })
                    .cloned()
                    .collect::<Vec<_>>();
                filtered.as_slice()
            } else {
                items
            };
            if !multiple {
                return match matched_items.first() {
                    Some(item) => match item.get("element_ref").and_then(JsonValue::as_str) {
                        Some(r) => ok_value(wrap_element(r)),
                        None => unknown_error("find_elements item missing element_ref"),
                    },
                    None => no_such_element(&format!("no element matches selector '{selector}'")),
                };
            }
            wrap_many(matched_items)
        }
        "link text" | "partial link text" => {
            let partial = using == "partial link text";
            let args = JsonValue::obj(vec![
                field("session_id", JsonValue::str(sid)),
                field("selector", JsonValue::str("a")),
                field("limit", JsonValue::num_u64(500)),
            ]);
            let res = match call(caller, "find_elements", &args) {
                Ok(v) => v,
                Err(resp) => return resp,
            };
            let Some(items) = res.get("elements").and_then(JsonValue::as_array) else {
                return unknown_error("find_elements result missing elements array");
            };
            let matched: Vec<JsonValue> = items
                .iter()
                .filter(|item| {
                    let text = item.get("text").and_then(JsonValue::as_str).unwrap_or("");
                    let alt = item.get("value").and_then(JsonValue::as_str).unwrap_or("");
                    if partial {
                        text.contains(value) || alt.contains(value)
                    } else {
                        text == value || alt == value
                    }
                })
                .cloned()
                .collect();
            if !multiple {
                return match matched.first() {
                    Some(item) => match item.get("element_ref").and_then(JsonValue::as_str) {
                        Some(r) => ok_value(wrap_element(r)),
                        None => unknown_error("link element item missing element_ref"),
                    },
                    None => no_such_element(&format!("no link matches {using} '{value}'")),
                };
            }
            wrap_many(&matched)
        }
        other => invalid_arg(&format!(
            "unsupported locator strategy '{other}'; supported strategies: 'css selector', 'tag name', 'link text', 'partial link text' (xpath is not supported)"
        )),
    }
}

/// Strict HTML tag-name whitelist: ASCII letter first, then ASCII alphanumeric,
/// `-`, `_` or `:`. Rejects all selector combinators, whitespace, quotes and
/// punctuation so `tag name` can never inject compound/complex CSS selectors.
fn normalize_tag_name_locator(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let valid = !bytes.is_empty()
        && bytes[0].is_ascii_alphabetic()
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b':'));
    if !valid {
        return Err(format!(
            "invalid tag name '{raw}': expected ASCII letter followed by ASCII letters, digits, '-', '_' or ':'"
        ));
    }
    Ok(raw.to_ascii_lowercase())
}

fn wrap_many(items: &[JsonValue]) -> HttpResponse {
    let mut wrapped = Vec::with_capacity(items.len());
    for item in items {
        match item.get("element_ref").and_then(JsonValue::as_str) {
            Some(r) => wrapped.push(wrap_element(r)),
            None => return unknown_error("element item missing element_ref"),
        }
    }
    ok_value(JsonValue::arr(wrapped))
}

fn element_info<C: PoolCaller>(
    caller: &C,
    sid: &str,
    el: &str,
    attr: Option<&str>,
) -> Result<JsonValue, HttpResponse> {
    let mut args = vec![
        field("session_id", JsonValue::str(sid)),
        field("element_ref", JsonValue::str(percent_decode_segment(el))),
    ];
    if let Some(a) = attr {
        args.push(field("attr", JsonValue::str(percent_decode_segment(a))));
    }
    call(caller, "element_info", &JsonValue::obj(args))
}

fn element_click<C: PoolCaller>(caller: &C, sid: &str, el: &str) -> HttpResponse {
    let args = JsonValue::obj(vec![
        field("session_id", JsonValue::str(sid)),
        field("element_ref", JsonValue::str(percent_decode_segment(el))),
    ]);
    match call(caller, "click", &args) {
        Ok(_) => ok_value(JsonValue::Null),
        Err(resp) => resp,
    }
}

/// W3C Send Keys text subset with fixed **append** semantics: appends `text`
/// (or concatenated `value` array / string) to the current live value via pool
/// `type`. Special WebDriver key codes are treated as plain text characters.
fn element_send_keys<C: PoolCaller>(
    caller: &C,
    sid: &str,
    el: &str,
    req: &HttpRequest,
) -> HttpResponse {
    let body = match req.json_object_body() {
        Ok(b) => b,
        Err(e) => return pool_err_response(&e),
    };
    let append_text = match body.get("text") {
        Some(v) if !v.is_null() => match v.as_str() {
            Some(s) => s.to_string(),
            None => return invalid_arg("'text' must be a string"),
        },
        _ => match body.get("value") {
            Some(JsonValue::String(s)) => s.clone(),
            Some(JsonValue::Array(items)) => {
                let mut out = String::new();
                for item in items {
                    match item.as_str() {
                        Some(s) => out.push_str(s),
                        None => return invalid_arg("each entry of 'value' array must be a string"),
                    }
                }
                out
            }
            _ => {
                return invalid_arg(
                    "send keys requires 'text' string or 'value' string/array of strings",
                )
            }
        },
    };
    let args = JsonValue::obj(vec![
        field("session_id", JsonValue::str(sid)),
        field("element_ref", JsonValue::str(percent_decode_segment(el))),
        field("value", JsonValue::str(append_text)),
    ]);
    match call(caller, "type", &args) {
        Ok(_) => ok_value(JsonValue::Null),
        Err(resp) => resp,
    }
}

/// WebDriver Element Clear: clears the live value via pool `fill` with `""`.
fn element_clear<C: PoolCaller>(caller: &C, sid: &str, el: &str) -> HttpResponse {
    let args = JsonValue::obj(vec![
        field("session_id", JsonValue::str(sid)),
        field("element_ref", JsonValue::str(percent_decode_segment(el))),
        field("value", JsonValue::str("")),
    ]);
    match call(caller, "fill", &args) {
        Ok(_) => ok_value(JsonValue::Null),
        Err(resp) => resp,
    }
}

fn element_text_or_tag<C: PoolCaller>(
    caller: &C,
    sid: &str,
    el: &str,
    field_name: &str,
) -> HttpResponse {
    let info = match element_info(caller, sid, el, None) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let val = info
        .get(field_name)
        .or_else(|| {
            if field_name == "tag" {
                info.get("tag_name")
            } else {
                None
            }
        })
        .and_then(JsonValue::as_str);
    match val {
        Some(s) => ok_value(JsonValue::str(s)),
        None => unknown_error(&format!("element_info missing string field '{field_name}'")),
    }
}

fn element_rect<C: PoolCaller>(caller: &C, sid: &str, el: &str) -> HttpResponse {
    let info = match element_info(caller, sid, el, None) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let rect = info.get("rect").or_else(|| info.get("viewport_rect"));
    let Some(rect) = rect.filter(|r| r.is_object()) else {
        return unknown_error("element_info missing rect object");
    };
    let x = rect.get("x").filter(|v| v.as_f64().is_some());
    let y = rect.get("y").filter(|v| v.as_f64().is_some());
    let w = rect
        .get("width")
        .or_else(|| rect.get("w"))
        .filter(|v| v.as_f64().is_some());
    let h = rect
        .get("height")
        .or_else(|| rect.get("h"))
        .filter(|v| v.as_f64().is_some());
    match (x, y, w, h) {
        (Some(x), Some(y), Some(w), Some(h)) => ok_value(JsonValue::obj(vec![
            field("x", x.clone()),
            field("y", y.clone()),
            field("width", w.clone()),
            field("height", h.clone()),
        ])),
        _ => unknown_error("element_info rect missing numeric x/y/width/height"),
    }
}

fn element_attribute<C: PoolCaller>(caller: &C, sid: &str, el: &str, name: &str) -> HttpResponse {
    let info = match element_info(caller, sid, el, Some(name)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let val = info.get("attr_value").cloned().unwrap_or(JsonValue::Null);
    ok_value(val)
}

/// Element `enabled` / `selected` from DOM attributes via `element_info`:
/// - `enabled` (`enabled == true`): `disabled` attribute absent -> `true`, present
///   (any value, including `"false"` or `""`) -> `false`. Non-interactive elements
///   follow the same attribute-only rule. Ancestor `<fieldset disabled>`
///   propagation, form-owner state and CSS pseudo-class semantics are NOT modeled.
/// - `selected` (`enabled == false`): only `<option>` with `selected` attribute
///   present returns `true` (initial DOM attribute, not a live `<select>` model);
///   all non-`<option>` elements return `false` per W3C semantics.
fn element_bool_state<C: PoolCaller>(
    caller: &C,
    sid: &str,
    el: &str,
    enabled: bool,
) -> HttpResponse {
    let attr = if enabled { "disabled" } else { "selected" };
    let info = match element_info(caller, sid, el, Some(attr)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let attr_present = info.get("attr_value").is_some_and(|v| !v.is_null());
    if enabled {
        return ok_value(JsonValue::Bool(!attr_present));
    }
    let tag = info
        .get("tag")
        .or_else(|| info.get("tag_name"))
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    ok_value(JsonValue::Bool(
        tag.eq_ignore_ascii_case("option") && attr_present,
    ))
}

fn element_screenshot<C: PoolCaller>(caller: &C, sid: &str, el: &str) -> HttpResponse {
    let args = JsonValue::obj(vec![
        field("session_id", JsonValue::str(sid)),
        field("element_ref", JsonValue::str(percent_decode_segment(el))),
        field("highlight_refs", JsonValue::Bool(false)),
        field("full_page", JsonValue::Bool(false)),
    ]);
    match call(caller, "screenshot", &args) {
        Ok(res) => match res.get("data_base64").and_then(JsonValue::as_str) {
            Some(b64) => ok_value(JsonValue::str(b64)),
            None => unknown_error("screenshot result missing data_base64"),
        },
        Err(resp) => resp,
    }
}

fn page_screenshot<C: PoolCaller>(caller: &C, sid: &str) -> HttpResponse {
    let args = JsonValue::obj(vec![
        field("session_id", JsonValue::str(sid)),
        field("highlight_refs", JsonValue::Bool(false)),
        field("full_page", JsonValue::Bool(false)),
    ]);
    let res = match call(caller, "screenshot", &args) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match res.get("data_base64").and_then(JsonValue::as_str) {
        Some(b64) => ok_value(JsonValue::str(b64)),
        None => unknown_error("screenshot result missing data_base64"),
    }
}
