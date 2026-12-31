//! Versioned REST API (`/api/v1/...`) routing for the headless engine service.
//! Pure routing over `&HeadlessPool` so every endpoint is unit-testable without
//! opening a socket. Paths equal to `/session` or starting with `/session/`
//! (and `/status`) are delegated to `webdriver_compat`.
//!
//! Honesty boundary: routes expose the native pure-`std` HTML/CSS subset engine
//! (`aiweb-core`), NOT a Chromium/WebKit browser: no JavaScript, no HTTPS/TLS,
//! loopback-only HTTP egress by default, and all session state is in-memory only.

use crate::headless_http::{origin_is_allowed, HttpRequest, HttpResponse};
use crate::headless_json::{field, JsonValue};
use crate::headless_png::base64_decode;
use crate::headless_pool::{HeadlessPool, PoolError};

pub const API_PREFIX: &str = "/api/v1";

struct RouteTarget {
    op: String,
    args: JsonValue,
}

fn error_response(err: &PoolError) -> HttpResponse {
    let body = JsonValue::Object(vec![
        field("ok", JsonValue::Bool(false)),
        field("error", err.to_json()),
    ]);
    HttpResponse::json(err.http_status, &body)
}

fn ok_response(value: JsonValue) -> HttpResponse {
    match value {
        JsonValue::Object(entries) => {
            let mut out = vec![field("ok", JsonValue::Bool(true))];
            out.extend(entries.into_iter().filter(|(k, _)| k != "ok"));
            HttpResponse::json(200, &JsonValue::Object(out))
        }
        JsonValue::Array(items) => HttpResponse::json(
            200,
            &JsonValue::Object(vec![
                field("ok", JsonValue::Bool(true)),
                field("items", JsonValue::arr(items)),
            ]),
        ),
        other => HttpResponse::json(
            200,
            &JsonValue::Object(vec![
                field("ok", JsonValue::Bool(true)),
                field("data", other),
            ]),
        ),
    }
}

fn method_not_allowed(method: &str, path: &str, allowed: &[&str]) -> PoolError {
    PoolError::new(
        "method_not_allowed",
        format!(
            "method {method} is not allowed for {path}; allowed: {}",
            allowed.join(", ")
        ),
    )
    .with_http_status(405)
}

/// Returns `(canonical_op, allowed_methods)` for operations exposed as flat
/// `/api/v1/{op}` or session-scoped `/api/v1/sessions/{sid}/{op}`.
fn flat_op_spec(seg: &str) -> Option<(&'static str, &'static [&'static str])> {
    const GET_POST: &[&str] = &["GET", "POST"];
    const POST_ONLY: &[&str] = &["POST"];
    match seg {
        "navigate" => Some(("navigate", POST_ONLY)),
        "back" => Some(("back", POST_ONLY)),
        "forward" => Some(("forward", POST_ONLY)),
        "reload" => Some(("reload", POST_ONLY)),
        "snapshot" => Some(("snapshot", GET_POST)),
        "screenshot" => Some(("screenshot", GET_POST)),
        "click" => Some(("click", POST_ONLY)),
        "fill" => Some(("fill", POST_ONLY)),
        "type" => Some(("type", POST_ONLY)),
        "input_value" => Some(("input_value", GET_POST)),
        "find_elements" => Some(("find_elements", GET_POST)),
        "element_info" => Some(("element_info", GET_POST)),
        "links" => Some(("links", GET_POST)),
        "find" => Some(("find", GET_POST)),
        "scroll" => Some(("scroll", GET_POST)),
        "zoom" => Some(("zoom", GET_POST)),
        "viewport" => Some(("viewport", GET_POST)),
        "extract" => Some(("extract", GET_POST)),
        "wait" => Some(("wait", POST_ONLY)),
        "batch" => Some(("batch", POST_ONLY)),
        "events" => Some(("events", GET_POST)),
        "handoff" => Some(("handoff", POST_ONLY)),
        "tab_list" => Some(("tab_list", GET_POST)),
        "tab_new" => Some(("tab_new", POST_ONLY)),
        "tab_select" => Some(("tab_select", POST_ONLY)),
        "tab_close" => Some(("tab_close", POST_ONLY)),
        "session_info" => Some(("session_info", GET_POST)),
        "session_create" => Some(("session_create", POST_ONLY)),
        "session_close" => Some(("session_close", POST_ONLY)),
        // P19-03 pool/REST-only state IO (deliberately absent from MCP catalog).
        "export_session_state" => Some(("export_session_state", POST_ONLY)),
        "import_session_state" => Some(("import_session_state", POST_ONLY)),
        _ => None,
    }
}

fn check_method(req: &HttpRequest, allowed: &[&str]) -> Result<(), PoolError> {
    if allowed.iter().any(|m| *m == req.method) {
        Ok(())
    } else {
        Err(method_not_allowed(&req.method, &req.path, allowed))
    }
}

fn build_args(
    req: &HttpRequest,
    sid: Option<&str>,
    extra: &[(String, JsonValue)],
) -> Result<JsonValue, PoolError> {
    let mut entries: Vec<(String, JsonValue)> = Vec::new();
    for (k, v) in &req.query {
        // URL query strings are text; parse numeric `wait_ms` so pool strict JSON
        // type validation still rejects non-numeric/negative values as 400.
        let val = if k == "wait_ms" {
            v.parse::<u64>()
                .map(JsonValue::num_u64)
                .unwrap_or_else(|_| JsonValue::str(v.clone()))
        } else {
            JsonValue::str(v.clone())
        };
        if let Some(slot) = entries.iter_mut().find(|(ek, _)| ek == k) {
            slot.1 = val;
        } else {
            entries.push(field(k.clone(), val));
        }
    }
    if req.method != "GET" && req.method != "HEAD" {
        let body_obj = req.json_object_body()?;
        if let Some(body_entries) = body_obj.as_object() {
            for (k, v) in body_entries {
                if let Some(slot) = entries.iter_mut().find(|(ek, _)| ek == k) {
                    slot.1 = v.clone();
                } else {
                    entries.push(field(k.clone(), v.clone()));
                }
            }
        }
    }
    if let Some(id) = sid {
        if let Some(slot) = entries.iter_mut().find(|(k, _)| k == "session_id") {
            slot.1 = JsonValue::str(id);
        } else {
            entries.push(field("session_id", JsonValue::str(id)));
        }
    }
    for (k, v) in extra {
        if let Some(slot) = entries.iter_mut().find(|(ek, _)| ek == k) {
            slot.1 = v.clone();
        } else {
            entries.push(field(k.clone(), v.clone()));
        }
    }
    Ok(JsonValue::Object(entries))
}

fn resolve_route(req: &HttpRequest) -> Result<RouteTarget, PoolError> {
    let tail = req.path.strip_prefix(API_PREFIX).unwrap_or("");
    let segs: Vec<&str> = tail.split('/').filter(|s| !s.is_empty()).collect();
    match segs.as_slice() {
        ["capabilities"] => {
            check_method(req, &["GET"])?;
            Ok(RouteTarget {
                op: "capabilities".to_string(),
                args: JsonValue::Object(Vec::new()),
            })
        }
        ["sessions"] => match req.method.as_str() {
            "GET" => Ok(RouteTarget {
                op: "session_list".to_string(),
                args: build_args(req, None, &[])?,
            }),
            "POST" => Ok(RouteTarget {
                op: "session_create".to_string(),
                args: build_args(req, None, &[])?,
            }),
            _ => Err(method_not_allowed(&req.method, &req.path, &["GET", "POST"])),
        },
        ["sessions", sid] => match req.method.as_str() {
            "GET" => Ok(RouteTarget {
                op: "session_info".to_string(),
                args: build_args(req, Some(sid), &[])?,
            }),
            "DELETE" => Ok(RouteTarget {
                op: "session_close".to_string(),
                args: build_args(req, Some(sid), &[])?,
            }),
            _ => Err(method_not_allowed(
                &req.method,
                &req.path,
                &["GET", "DELETE"],
            )),
        },
        ["sessions", "state", sub @ ("export" | "import")] => {
            check_method(req, &["POST"])?;
            let op = if *sub == "export" {
                "export_session_state"
            } else {
                "import_session_state"
            };
            Ok(RouteTarget {
                op: op.to_string(),
                args: build_args(req, None, &[])?,
            })
        }
        ["sessions", sid, "state", sub @ ("export" | "import")] => {
            check_method(req, &["POST"])?;
            let op = if *sub == "export" {
                "export_session_state"
            } else {
                "import_session_state"
            };
            Ok(RouteTarget {
                op: op.to_string(),
                args: build_args(req, Some(sid), &[])?,
            })
        }
        ["sessions", sid, "tabs"] => match req.method.as_str() {
            "GET" => Ok(RouteTarget {
                op: "tab_list".to_string(),
                args: build_args(req, Some(sid), &[])?,
            }),
            "POST" => Ok(RouteTarget {
                op: "tab_new".to_string(),
                args: build_args(req, Some(sid), &[])?,
            }),
            _ => Err(method_not_allowed(&req.method, &req.path, &["GET", "POST"])),
        },
        ["sessions", sid, "tabs", "select"] => {
            check_method(req, &["POST"])?;
            Ok(RouteTarget {
                op: "tab_select".to_string(),
                args: build_args(req, Some(sid), &[])?,
            })
        }
        ["sessions", sid, "tabs", "close"] => {
            check_method(req, &["POST"])?;
            Ok(RouteTarget {
                op: "tab_close".to_string(),
                args: build_args(req, Some(sid), &[])?,
            })
        }
        ["sessions", sid, "tabs", tab_id] => {
            check_method(req, &["DELETE"])?;
            let extra = vec![("tab_id".to_string(), JsonValue::str(*tab_id))];
            Ok(RouteTarget {
                op: "tab_close".to_string(),
                args: build_args(req, Some(sid), &extra)?,
            })
        }
        ["sessions", sid, op_seg] => {
            let Some((canonical, methods)) = flat_op_spec(op_seg) else {
                return Err(PoolError::new(
                    "not_found",
                    format!("unknown REST route '{}'", req.path),
                )
                .with_http_status(404));
            };
            check_method(req, methods)?;
            Ok(RouteTarget {
                op: canonical.to_string(),
                args: build_args(req, Some(sid), &[])?,
            })
        }
        [op_seg] => {
            let Some((canonical, methods)) = flat_op_spec(op_seg) else {
                return Err(PoolError::new(
                    "not_found",
                    format!("unknown REST route '{}'", req.path),
                )
                .with_http_status(404));
            };
            check_method(req, methods)?;
            Ok(RouteTarget {
                op: canonical.to_string(),
                args: build_args(req, None, &[])?,
            })
        }
        _ => Err(
            PoolError::new("not_found", format!("unknown REST route '{}'", req.path))
                .with_http_status(404),
        ),
    }
}

pub fn handle_request(pool: &HeadlessPool, req: &HttpRequest) -> HttpResponse {
    // WebDriver compatibility delegation (W3C /session and /status routes).
    if req.path == "/status" || req.path == "/session" || req.path.starts_with("/session/") {
        return crate::webdriver_compat::handle_webdriver_request(pool, req);
    }

    if req.path == "/healthz" {
        if req.method != "GET" {
            return error_response(&method_not_allowed(&req.method, &req.path, &["GET"]));
        }
        return HttpResponse::json(
            200,
            &JsonValue::Object(vec![
                field("ok", JsonValue::Bool(true)),
                field("service", JsonValue::str("aiweb-browserd")),
                field("engine", JsonValue::str("aiweb-core pure-std subset")),
            ]),
        );
    }

    if req.path != API_PREFIX && !req.path.starts_with("/api/v1/") {
        return error_response(
            &PoolError::new("not_found", format!("no route for path '{}'", req.path))
                .with_http_status(404),
        );
    }

    // DNS-rebinding guard for browser-originated requests to the local REST API.
    if let Some(origin) = req.origin() {
        if !origin_is_allowed(origin, None) {
            return error_response(
                &PoolError::new(
                    "origin_forbidden",
                    format!("Origin '{origin}' is not a strict loopback origin"),
                )
                .with_http_status(403),
            );
        }
    }

    // Read-only pool admission/resource metrics endpoint (diagnostic route, NOT a
    // canonical operation — `CANONICAL_OPS` holds the 33 pool operations).
    if req.path == "/api/v1/pool_metrics" {
        if req.method != "GET" {
            return error_response(&method_not_allowed(&req.method, &req.path, &["GET"]));
        }
        return ok_response(pool.pool_admission_metrics());
    }

    let route = match resolve_route(req) {
        Ok(r) => r,
        Err(err) => return error_response(&err),
    };

    let raw_png = route.op == "screenshot"
        && (req
            .query_param("format")
            .is_some_and(|f| f.eq_ignore_ascii_case("png"))
            || req
                .header("accept")
                .is_some_and(|a| a.to_ascii_lowercase().contains("image/png")));

    match pool.execute(&route.op, &route.args) {
        Ok(value) => {
            if raw_png {
                if let Some(b64) = value.get("data_base64").and_then(JsonValue::as_str) {
                    if let Ok(bytes) = base64_decode(b64) {
                        return HttpResponse::png(bytes);
                    }
                }
                return error_response(
                    &PoolError::new(
                        "internal_engine_panic",
                        "screenshot result missing valid PNG base64",
                    )
                    .with_http_status(500),
                );
            }
            ok_response(value)
        }
        Err(err) => error_response(&err),
    }
}
