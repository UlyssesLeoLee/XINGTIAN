use aiweb_core::js_runtime::{JsWorkerHandle, RuntimeManagerConfig};
use aiweb_core::json::{field, parse_json, quote_str, JsonValue};
use std::path::PathBuf;

#[test]
fn js_worker_handle_framing_40_evals_error_recovery_and_shutdown() {
    let exe = PathBuf::from(env!("CARGO_BIN_EXE_xt-js-runtime"));
    let cfg = RuntimeManagerConfig {
        executable: Some(exe),
        ..Default::default()
    };
    let mut worker =
        JsWorkerHandle::spawn(&cfg).expect("spawn worker via JsWorkerHandle (hello handshake)");
    worker.ping(5_000).expect("ping ok");
    let init = worker
        .call(
            "init_page",
            JsonValue::obj(vec![field(
                "url",
                JsonValue::str("http://127.0.0.1:1/blank"),
            )]),
            10_000,
        )
        .expect("init_page ok");
    assert_eq!(init.get("ok").and_then(JsonValue::as_bool), Some(true));

    for i in 0..40u64 {
        if i == 7 || i == 29 {
            // 512 KiB string return through framed IPC (exercises multi-KB read loop and clean stdout).
            let expected_len = 512 * 1024;
            let code = format!("'Z'.repeat({expected_len})");
            let res = worker
                .call(
                    "eval",
                    JsonValue::obj(vec![field("code", JsonValue::str(&code))]),
                    20_000,
                )
                .expect("eval 512KiB ok");
            assert_eq!(res.get("ok").and_then(JsonValue::as_bool), Some(true));
            let vs = res
                .get("value_string")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            assert_eq!(
                vs.len(),
                expected_len,
                "512KiB value_string length mismatch at i={i}"
            );
            assert!(vs.starts_with('Z') && vs.ends_with('Z'));
        } else if i % 4 == 0 {
            let s = format!("héllo-世界-🚀-{i}-\"\\\"\\\n-tab\t");
            let code = format!("({})", quote_str(&s));
            let res = worker
                .call(
                    "eval",
                    JsonValue::obj(vec![field("code", JsonValue::str(&code))]),
                    10_000,
                )
                .expect("eval unicode ok");
            assert_eq!(
                res.get("value_string").and_then(JsonValue::as_str),
                Some(s.as_str())
            );
            let vj = res
                .get("value_json")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            assert_eq!(
                parse_json(vj)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_string)),
                Some(s)
            );
        } else if i % 4 == 1 {
            let n = (i as i64) * 1_234_567 - 42;
            let code = format!("{n}");
            let res = worker
                .call(
                    "eval",
                    JsonValue::obj(vec![field("code", JsonValue::str(&code))]),
                    10_000,
                )
                .expect("eval number ok");
            let vs = res
                .get("value_string")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            assert_eq!(vs, n.to_string());
        } else {
            let code = format!("({{idx: {i}, arr: [1, 2, {i}], ok: true, label: '第{i}轮'}})");
            let res = worker
                .call(
                    "eval",
                    JsonValue::obj(vec![field("code", JsonValue::str(&code))]),
                    10_000,
                )
                .expect("eval object ok");
            let vj = res
                .get("value_json")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let parsed = parse_json(vj).expect("value_json parses");
            assert_eq!(parsed.get("idx").and_then(JsonValue::as_u64), Some(i));
            assert_eq!(parsed.get("ok").and_then(JsonValue::as_bool), Some(true));
        }
    }

    // JS syntax/runtime error: result.ok == false (envelope still ok), worker remains healthy.
    let err_res = worker
        .call(
            "eval",
            JsonValue::obj(vec![field(
                "code",
                JsonValue::str("throw new Error('boom-worker-test')"),
            )]),
            10_000,
        )
        .expect("eval error returns result envelope, not transport failure");
    assert_eq!(err_res.get("ok").and_then(JsonValue::as_bool), Some(false));
    assert!(err_res
        .get("error")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .contains("boom-worker-test"));
    worker.ping(5_000).expect("worker healthy after eval error");

    let pump = worker
        .call(
            "pump",
            JsonValue::obj(vec![field("ms", JsonValue::num_u64(50))]),
            10_000,
        )
        .expect("pump ok");
    assert_eq!(pump.get("ok").and_then(JsonValue::as_bool), Some(true));
    let snap = worker
        .call("snapshot", JsonValue::obj(vec![]), 10_000)
        .expect("snapshot ok");
    assert!(snap.get("snapshot").is_some());

    worker.shutdown().expect("clean shutdown exit code 0");
}
