//! `--serve` framed JSON-RPC loop over stdin/stdout (4-byte BE length frames).
//! Stdout carries ONLY protocol frames; nothing else is ever printed to stdout.

use aiweb_core::js_runtime::{
    read_frame, response_envelope_err, response_envelope_ok, write_frame, PROTOCOL_VERSION,
};
use aiweb_core::json::{field, JsonValue};
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::{engine, host, page::PageRuntime};

/// Upper bound for all caller-supplied time budgets (ms), enforced both at the
/// RPC boundary and inside the pump loop so huge values can never hang the child.
const MAX_TIME_MS: u64 = engine::MAX_TIME_MS;

/// Rejects missing/wrong-typed or >60_000 ms time parameters instead of
/// silently ignoring them or blocking the child for an unbounded duration.
/// `engine::pump` additionally clamps to `MAX_TIME_MS` as defense in depth.
fn time_param(params: &JsonValue, key: &str, default_ms: u64) -> Result<u64, String> {
    let Some(v) = params.get(key) else {
        return Ok(default_ms);
    };
    let Some(ms) = v.as_u64() else {
        return Err(format!(
            "js_runtime_invalid_time_param: {key} must be a u64 millisecond value"
        ));
    };
    if ms > MAX_TIME_MS {
        return Err(format!(
            "js_runtime_time_budget_exceeded: {key}={ms} > {MAX_TIME_MS}"
        ));
    }
    Ok(ms)
}

fn dispatch(
    rt: &mut PageRuntime,
    method: &str,
    params: &JsonValue,
) -> Result<(JsonValue, bool), String> {
    match method {
        "hello" => {
            if let Some(pv) = params.get("protocol_version") {
                if pv.as_u64() != Some(u64::from(PROTOCOL_VERSION)) {
                    return Err(format!(
                        "unsupported protocol_version: {}",
                        pv.to_json_string()
                    ));
                }
            }
            Ok((
                JsonValue::obj(vec![
                    field(
                        "protocol_version",
                        JsonValue::num_u64(u64::from(PROTOCOL_VERSION)),
                    ),
                    field("engine_version", JsonValue::str("0.22.0")),
                    field("name", JsonValue::str("xt-js-runtime")),
                    field("engine", JsonValue::str("boa")),
                    field(
                        "bootstrap_sha256",
                        JsonValue::str(aiweb_core::js_runtime::bootstrap_sha256()),
                    ),
                    field("js_glue_sha256", JsonValue::str(engine::js_glue_sha256())),
                ]),
                false,
            ))
        }
        "ping" => Ok((
            JsonValue::obj(vec![field("pong", JsonValue::Bool(true))]),
            false,
        )),
        "init_page" => {
            let url = params
                .get("url")
                .and_then(JsonValue::as_str)
                .unwrap_or("about:blank")
                .to_string();
            match rt.init_page(&url) {
                Ok(()) => Ok((
                    JsonValue::obj(vec![
                        field("ok", JsonValue::Bool(true)),
                        field("url", JsonValue::str(&url)),
                    ]),
                    false,
                )),
                Err(e) => Ok((
                    JsonValue::obj(vec![
                        field("ok", JsonValue::Bool(false)),
                        field("url", JsonValue::str(&url)),
                        field("error", JsonValue::str(e)),
                    ]),
                    false,
                )),
            }
        }
        "navigate" => {
            let url = params
                .get("url")
                .and_then(JsonValue::as_str)
                .ok_or_else(|| "navigate requires params.url".to_string())?;
            let budget_ms = time_param(params, "budget_ms", 20_000)?;
            let res = rt.navigate(url, budget_ms);
            Ok((res, false))
        }
        "click" => {
            let selector_str = params
                .get("selector")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let pump_ms = time_param(params, "pump_ms", 500)?;
            let wait_selector = params
                .get("wait_selector")
                .and_then(JsonValue::as_str)
                .filter(|s| !s.is_empty());
            Ok((rt.click(selector_str, pump_ms, wait_selector), false))
        }
        "input" => {
            let selector_str = params
                .get("selector")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let value = params
                .get("value")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let pump_ms = time_param(params, "pump_ms", 500)?;
            Ok((rt.input(selector_str, value, pump_ms), false))
        }
        "pump" => {
            let ms = time_param(params, "ms", 100)?;
            let wait_selector = params
                .get("wait_selector")
                .and_then(JsonValue::as_str)
                .filter(|s| !s.is_empty());
            Ok((rt.pump_rpc(ms, wait_selector), false))
        }
        "eval" => {
            let code = params.get("code").and_then(JsonValue::as_str).unwrap_or("");
            Ok((rt.eval_rpc(code), false))
        }
        "snapshot" => Ok((
            JsonValue::obj(vec![
                field("ok", JsonValue::Bool(true)),
                field("snapshot", rt.snapshot()),
            ]),
            false,
        )),
        "shutdown" => Ok((
            JsonValue::obj(vec![field("ok", JsonValue::Bool(true))]),
            true,
        )),
        other => Err(format!("unknown RPC method: {other}")),
    }
}

pub fn run_serve() -> i32 {
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut rt = PageRuntime::new();

    'serve: loop {
        let frame = match read_frame(&mut input) {
            Ok(Some(f)) => f,
            Ok(None) => break 'serve, // Parent closed stdin (EOF).
            Err(e) => {
                let env = response_envelope_err(0, &format!("frame read error: {e}"));
                let _ = write_frame(&mut out, &env);
                break 'serve;
            }
        };

        // Reject non-object roots and missing/non-u64 ids explicitly so `[]`, `123`,
        // `null` or `{}` can never be silently interpreted as `method=""` with id=0.
        if !frame.is_object() {
            let env = response_envelope_err(0, "js_frame_invalid_root: expected JSON object");
            if write_frame(&mut out, &env).is_err() {
                break 'serve;
            }
            continue;
        }
        let Some(id) = frame.get("id").and_then(JsonValue::as_u64) else {
            let env = response_envelope_err(0, "js_frame_invalid_id: expected u64 id");
            if write_frame(&mut out, &env).is_err() {
                break 'serve;
            }
            continue;
        };

        let method = frame
            .get("method")
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .to_string();
        let params = frame.get("params").cloned().unwrap_or(JsonValue::Null);

        let outcome = catch_unwind(AssertUnwindSafe(|| dispatch(&mut rt, &method, &params)));
        let (env, should_shutdown) = match outcome {
            Ok(Ok((result, stop))) => (response_envelope_ok(id, result), stop),
            Ok(Err(err_msg)) => (response_envelope_err(id, &err_msg), false),
            Err(_) => {
                host::JOB_ERRORS.with(|c| c.set(c.get().saturating_add(1)));
                (
                    response_envelope_err(
                        id,
                        &format!("internal panic handling RPC method {method}"),
                    ),
                    false,
                )
            }
        };

        match write_frame(&mut out, &env) {
            Ok(()) => {}
            Err(e) if e == "js_frame_too_large" => {
                // ADV-07: reply with an explicit error frame and keep the worker alive.
                let err_env = response_envelope_err(id, "js_frame_too_large");
                if write_frame(&mut out, &err_env).is_err() {
                    break 'serve;
                }
            }
            Err(_) => break 'serve,
        }
        if should_shutdown {
            break 'serve;
        }
    }

    // ADV-01: drop every TLS GC handle BEFORE dropping the Boa Context and PageRuntime,
    // then return normally from main (never std::process::exit with live TLS handles).
    host::clear_context_locals();
    rt.ctx.take();
    drop(rt);
    0
}
