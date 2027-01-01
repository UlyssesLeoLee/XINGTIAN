//! `--serve` framed JSON-RPC loop over stdin/stdout (4-byte BE length frames).
//! Stdout carries ONLY protocol frames; nothing else is ever printed to stdout.

use aiweb_core::js_runtime::{
    read_frame, response_envelope_err, response_envelope_ok, write_frame, PROTOCOL_VERSION,
};
use aiweb_core::json::{field, JsonValue};
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::{engine, host, page::PageRuntime};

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
            let budget_ms = params
                .get("budget_ms")
                .and_then(JsonValue::as_u64)
                .unwrap_or(20_000);
            let res = rt.navigate(url, budget_ms);
            Ok((res, false))
        }
        "click" => {
            let selector_str = params
                .get("selector")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let pump_ms = params
                .get("pump_ms")
                .and_then(JsonValue::as_u64)
                .unwrap_or(500);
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
            let pump_ms = params
                .get("pump_ms")
                .and_then(JsonValue::as_u64)
                .unwrap_or(500);
            Ok((rt.input(selector_str, value, pump_ms), false))
        }
        "pump" => {
            let ms = params.get("ms").and_then(JsonValue::as_u64).unwrap_or(100);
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

    loop {
        let frame = match read_frame(&mut input) {
            Ok(Some(f)) => f,
            Ok(None) => {
                // Parent closed stdin (EOF): exit promptly with 0 without running GC destructors.
                std::process::exit(0);
            }
            Err(e) => {
                let env = response_envelope_err(0, &format!("frame read error: {e}"));
                let _ = write_frame(&mut out, &env);
                std::process::exit(0);
            }
        };

        let id = frame.get("id").and_then(JsonValue::as_u64).unwrap_or(0);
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

        if write_frame(&mut out, &env).is_err() {
            std::process::exit(0);
        }
        if should_shutdown {
            break;
        }
    }

    // Explicit exit(0) right after the loop: avoids blocking in GC/child destructors and
    // guarantees `worker.shutdown()` observes prompt clean exit code 0.
    std::process::exit(0);
}
