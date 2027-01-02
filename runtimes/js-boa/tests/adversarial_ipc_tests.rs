//! Adversarial IPC / boundary regression guards for WP-FIX-01:
//! ADV-01 (clean shutdown/EOF exit code 0), ADV-07 (>32MiB frame error envelope),
//! ADV-08 (serve_args allowlist), ADV-12 (time budgets, quotas, strict ids,
//! streams closed/pipeTo/tee). Uses the real `xt-js-runtime` binary only.

use aiweb_core::js_runtime::{JsWorkerHandle, RuntimeManagerConfig};
use aiweb_core::json::{field, parse_json, JsonValue};
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type Json = JsonValue;

fn write_raw_frame(stdin: &mut ChildStdin, object: &Json) {
    let s = object.to_json_string();
    stdin.write_all(&(s.len() as u32).to_be_bytes()).unwrap();
    stdin.write_all(s.as_bytes()).unwrap();
    stdin.flush().unwrap();
}

fn read_raw_frame<R: Read>(reader: &mut R) -> Option<Json> {
    let mut hdr = [0u8; 4];
    if reader.read_exact(&mut hdr).is_err() {
        return None;
    }
    let len = u32::from_be_bytes(hdr) as usize;
    if len == 0 || len > 64 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).ok()?;
    parse_json(std::str::from_utf8(&buf).ok()?).ok()
}

struct RawServe {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: Receiver<Json>,
}

impl RawServe {
    fn spawn() -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xt-js-runtime"));
        cmd.arg("--serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_clear();
        for key in ["PATH", "SystemRoot", "TEMP", "TMP"] {
            if let Ok(v) = std::env::var(key) {
                cmd.env(key, v);
            }
        }
        let mut child = cmd.spawn().expect("spawn raw --serve child");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("stdout piped");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut out = stdout;
            while let Some(frame) = read_raw_frame(&mut out) {
                if tx.send(frame).is_err() {
                    break;
                }
            }
        });
        Self { child, stdin, rx }
    }

    fn send(&mut self, frame: &Json) {
        write_raw_frame(self.stdin.as_mut().expect("stdin open"), frame);
    }

    fn recv(&mut self) -> Json {
        self.rx
            .recv_timeout(Duration::from_secs(20))
            .expect("expected response frame within 20s")
    }

    fn wait_exit(&mut self, timeout: Duration) -> Option<i32> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait().expect("try_wait") {
                return status.code();
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for RawServe {
    fn drop(&mut self) {
        self.stdin.take();
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn worker_config(exe: &str) -> RuntimeManagerConfig {
    RuntimeManagerConfig {
        executable: Some(std::path::PathBuf::from(exe)),
        ..Default::default()
    }
}

fn rpc_call(
    worker: &mut JsWorkerHandle,
    method: &str,
    params: Json,
    timeout_ms: u64,
) -> Result<Json, String> {
    worker.call(method, params, timeout_ms)
}

fn eval_bool(worker: &mut JsWorkerHandle, expr: &str) -> bool {
    rpc_call(
        worker,
        "eval",
        Json::obj(vec![field(
            "code",
            Json::str(format!("({expr}) ? true : false")),
        )]),
        30_000,
    )
    .ok()
    .and_then(|r| {
        r.get("value_string")
            .and_then(JsonValue::as_str)
            .map(str::to_string)
    }) == Some("true".to_string())
}

#[test]
fn adv01_init_page_shutdown_and_eof_exit_zero() {
    let exe = env!("CARGO_BIN_EXE_xt-js-runtime");

    // Path A: hello + init_page + shutdown -> clean exit code 0.
    let mut raw = RawServe::spawn();
    raw.send(&Json::obj(vec![
        field("id", Json::num_u64(1)),
        field("method", Json::str("hello")),
    ]));
    assert_eq!(raw.recv().get("id").and_then(JsonValue::as_u64), Some(1));
    raw.send(&Json::obj(vec![
        field("id", Json::num_u64(2)),
        field("method", Json::str("init_page")),
        field(
            "params",
            Json::obj(vec![field("url", Json::str("http://127.0.0.1:1/blank"))]),
        ),
    ]));
    let init = raw.recv();
    assert_eq!(init.get("ok").and_then(JsonValue::as_bool), Some(true));
    raw.send(&Json::obj(vec![
        field("id", Json::num_u64(3)),
        field("method", Json::str("shutdown")),
    ]));
    assert_eq!(raw.recv().get("id").and_then(JsonValue::as_u64), Some(3));
    assert_eq!(
        raw.wait_exit(Duration::from_secs(5)),
        Some(0),
        "shutdown must exit 0"
    );

    // Path B: hello + init_page + EOF (close stdin) -> clean exit code 0.
    let mut raw2 = RawServe::spawn();
    raw2.send(&Json::obj(vec![
        field("id", Json::num_u64(1)),
        field("method", Json::str("hello")),
    ]));
    assert_eq!(raw2.recv().get("id").and_then(JsonValue::as_u64), Some(1));
    raw2.send(&Json::obj(vec![
        field("id", Json::num_u64(2)),
        field("method", Json::str("init_page")),
        field(
            "params",
            Json::obj(vec![field("url", Json::str("http://127.0.0.1:1/blank"))]),
        ),
    ]));
    assert_eq!(
        raw2.recv().get("ok").and_then(JsonValue::as_bool),
        Some(true)
    );
    raw2.stdin.take();
    assert_eq!(
        raw2.wait_exit(Duration::from_secs(5)),
        Some(0),
        "EOF must exit 0"
    );

    // Path C: JsWorkerHandle::shutdown() must observe clean code 0.
    let cfg = worker_config(exe);
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    let init = rpc_call(
        &mut w,
        "init_page",
        Json::obj(vec![field("url", Json::str("http://127.0.0.1:1/blank"))]),
        10_000,
    )
    .expect("init_page");
    assert_eq!(init.get("ok").and_then(JsonValue::as_bool), Some(true));
    w.shutdown().expect("worker shutdown must see exit code 0");
}

#[test]
fn adv08_serve_args_injection_rejected_without_spawning() {
    let exe = env!("CARGO_BIN_EXE_xt-js-runtime");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pwn = std::env::temp_dir().join(format!("xt-js-serve-args-pwn-{nonce}.json"));
    let cfg = RuntimeManagerConfig {
        executable: Some(std::path::PathBuf::from(exe)),
        serve_args: vec![
            "--self-test".to_string(),
            pwn.to_string_lossy().into_owned(),
        ],
        ..Default::default()
    };
    let err = JsWorkerHandle::spawn(&cfg).expect_err("serve_args injection must be rejected");
    assert!(
        err.starts_with("js_runtime_invalid_serve_args"),
        "unexpected error: {err}"
    );
    assert!(
        !pwn.exists(),
        "injected --self-test must not write any file"
    );

    // Empty serve_args defaults to ["--serve"] and still works.
    let empty_cfg = RuntimeManagerConfig {
        executable: Some(std::path::PathBuf::from(exe)),
        serve_args: Vec::new(),
        ..Default::default()
    };
    let w = JsWorkerHandle::spawn(&empty_cfg).expect("empty serve_args defaults to --serve");
    w.shutdown().expect("clean shutdown");
}

#[test]
fn adv07_oversized_response_frame_returns_error_and_keeps_worker_alive() {
    let exe = env!("CARGO_BIN_EXE_xt-js-runtime");
    let cfg = worker_config(exe);
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    let err = rpc_call(
        &mut w,
        "eval",
        Json::obj(vec![field(
            "code",
            Json::str("var s = 'Z'.repeat(1024); for (var i = 0; i < 16; i++) s = s + s; s;"),
        )]),
        30_000,
    )
    .expect_err(">32MiB response must return an explicit error");
    assert!(
        err.contains("js_runtime_remote_error: js_frame_too_large"),
        "expected explicit js_frame_too_large error, got: {err}"
    );
    assert!(
        !err.contains("js_runtime_disconnected: eof"),
        "worker must not die: {err}"
    );
    assert!(
        w.is_healthy(),
        "worker stays healthy after oversized response"
    );
    w.ping(5_000).expect("ping after oversized frame");
    w.shutdown().expect("clean shutdown");
}

#[test]
fn adv12_huge_time_params_rejected_without_hang() {
    let exe = env!("CARGO_BIN_EXE_xt-js-runtime");
    let cfg = worker_config(exe);
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    for (method, key, default_params) in [
        ("pump", "ms", Json::obj(vec![])),
        (
            "click",
            "pump_ms",
            Json::obj(vec![field("selector", Json::str("body"))]),
        ),
        (
            "input",
            "pump_ms",
            Json::obj(vec![field("selector", Json::str("body"))]),
        ),
        (
            "navigate",
            "budget_ms",
            Json::obj(vec![field("url", Json::str("http://127.0.0.1:1/x"))]),
        ),
    ] {
        let mut params = default_params;
        // Large numeric literal > 60_000 ms.
        match params {
            Json::Object(ref mut entries) => {
                entries.push((key.to_string(), parse_json("9007199254740993").unwrap()))
            }
            _ => unreachable!(),
        }
        let err = rpc_call(&mut w, method, params, 5_000)
            .unwrap_err_or_else(|| panic!("{method} must reject huge {key}"));
        assert!(
            err.contains("js_runtime_time_budget_exceeded")
                || err.contains("js_runtime_remote_error: js_runtime_time_budget_exceeded"),
            "{method} unexpected error: {err}"
        );
    }
    w.ping(5_000)
        .expect("worker healthy after rejected time budgets");
    w.shutdown().expect("clean shutdown");
}

#[test]
fn adv12_malformed_frames_and_ids_rejected() {
    let mut raw = RawServe::spawn();
    for (bad, expect_msg) in [
        (
            Json::arr(vec![Json::num_u64(1), Json::num_u64(2)]),
            "js_frame_invalid_root",
        ),
        (Json::num_u64(123), "js_frame_invalid_root"),
        (Json::Null, "js_frame_invalid_root"),
        (
            Json::obj(vec![field("method", Json::str("ping"))]),
            "js_frame_invalid_id",
        ),
        (
            Json::obj(vec![
                field("id", Json::str("1")),
                field("method", Json::str("ping")),
            ]),
            "js_frame_invalid_id",
        ),
    ] {
        raw.send(&bad);
        let res = raw.recv();
        assert_eq!(
            res.get("id").and_then(JsonValue::as_u64),
            Some(0),
            "res={res}"
        );
        assert_eq!(
            res.get("ok").and_then(JsonValue::as_bool),
            Some(false),
            "res={res}"
        );
        let msg = res.get("error").and_then(JsonValue::as_str).unwrap_or("");
        assert!(msg.contains(expect_msg), "expected {expect_msg} in {msg}");
    }
    // Missing method on a valid u64 id is an explicit unknown-method error, not method="".
    raw.send(&Json::obj(vec![field("id", Json::num_u64(1))]));
    let res = raw.recv();
    assert_eq!(res.get("id").and_then(JsonValue::as_u64), Some(1));
    assert_eq!(
        res.get("error").and_then(JsonValue::as_str),
        Some("unknown RPC method: ")
    );

    // Valid frame afterwards proves the serve loop is still alive and synchronized.
    raw.send(&Json::obj(vec![
        field("id", Json::num_u64(9)),
        field("method", Json::str("ping")),
    ]));
    let ok = raw.recv();
    assert_eq!(ok.get("id").and_then(JsonValue::as_u64), Some(9));
    assert_eq!(ok.get("ok").and_then(JsonValue::as_bool), Some(true));
    raw.send(&Json::obj(vec![
        field("id", Json::num_u64(10)),
        field("method", Json::str("shutdown")),
    ]));
    assert_eq!(raw.recv().get("id").and_then(JsonValue::as_u64), Some(10));
    assert_eq!(raw.wait_exit(Duration::from_secs(5)), Some(0));
}

#[test]
fn adv12_timer_and_listener_quotas_enforce_bounds() {
    let exe = env!("CARGO_BIN_EXE_xt-js-runtime");
    let cfg = worker_config(exe);
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    rpc_call(
        &mut w,
        "init_page",
        Json::obj(vec![field("url", Json::str("http://127.0.0.1:1/blank"))]),
        10_000,
    )
    .expect("init_page");

    // Preseed one active timer and one listener before saturating the quota.
    let seed = rpc_call(
        &mut w,
        "eval",
        Json::obj(vec![field(
            "code",
            Json::str(
                "window.__q_keep = setTimeout(function(){ window.__q_fired = true; }, 0); \
                 window.__l_fired = 0; \
                 document.addEventListener('qtest', function(){ window.__l_fired++; });",
            ),
        )]),
        10_000,
    )
    .expect("seed eval");
    assert_eq!(seed.get("ok").and_then(JsonValue::as_bool), Some(true));

    let timer_overflow = rpc_call(
        &mut w,
        "eval",
        Json::obj(vec![field(
            "code",
            Json::str(
                "(function(){ var n = 0; for (var i = 0; i < 10005; i++) { setTimeout(function(){}, 60000); n++; } return n; })()",
            ),
        )]),
        60_000,
    )
    .expect("timer overflow must yield an error envelope, not kill the worker");
    let timer_err = timer_overflow
        .get("error")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    assert!(
        timer_err.contains("timer quota exceeded"),
        "expected timer quota error, got: {timer_err}"
    );
    assert!(
        eval_bool(
            &mut w,
            "typeof window.__q_keep === 'number' && window.__q_keep > 0"
        ),
        "existing timer handle must remain valid"
    );
    rpc_call(
        &mut w,
        "pump",
        Json::obj(vec![field("ms", Json::num_u64(60))]),
        10_000,
    )
    .expect("pump after timer overflow");
    assert!(
        eval_bool(&mut w, "window.__q_fired === true"),
        "existing timer must still fire"
    );

    let listener_overflow = rpc_call(
        &mut w,
        "eval",
        Json::obj(vec![field(
            "code",
            Json::str(
                "(function(){ for (var i = 0; i < 10005; i++) { document.addEventListener('overflow-' + i, function(){}); } })()",
            ),
        )]),
        60_000,
    )
    .expect("listener overflow must yield an error envelope, not kill the worker");
    let listener_err = listener_overflow
        .get("error")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    assert!(
        listener_err.contains("listener quota exceeded"),
        "expected listener quota error, got: {listener_err}"
    );
    assert!(
        eval_bool(
            &mut w,
            "document.dispatchEvent(new Event('qtest')) && window.__l_fired === 1"
        ),
        "existing listener must remain functional"
    );
    w.shutdown().expect("clean shutdown");
}

#[test]
fn adv12_streams_closed_pipe_to_and_tee() {
    let exe = env!("CARGO_BIN_EXE_xt-js-runtime");
    let cfg = worker_config(exe);
    let mut w = JsWorkerHandle::spawn(&cfg).expect("spawn worker");
    rpc_call(
        &mut w,
        "init_page",
        Json::obj(vec![field("url", Json::str("http://127.0.0.1:1/blank"))]),
        10_000,
    )
    .expect("init_page");

    let code = r#"(function(){
      window.__st = { closed: false, piped: '', teeA: '', teeB: '' };
      var s1 = ReadableStream.from([1, 2, 3]);
      var r1 = s1.getReader();
      r1.closed.then(function(){ window.__st.closed = true; });
      var got = [];
      function next(){ return r1.read().then(function(x){ if (x.done) return; got.push(x.value); return next(); }); }
      var sinkChunks = [];
      var dest = new WritableStream({ write: function(c){ sinkChunks.push(c); } });
      var s2 = ReadableStream.from(['a', 'b']);
      var s3 = ReadableStream.from(['x', 'y']);
      var branches = s3.tee();
      function collect(stream, key){
        var r = stream.getReader();
        var acc = [];
        function loop(){ return r.read().then(function(x){ if (x.done) { window.__st[key] = acc.join(','); return; } acc.push(x.value); return loop(); }); }
        return loop();
      }
      return Promise.all([
        next(),
        s2.pipeTo(dest).then(function(){ window.__st.piped = sinkChunks.join(','); }),
        collect(branches[0], 'teeA'),
        collect(branches[1], 'teeB')
      ]).then(function(){ return true; });
    })()"#;
    let res = rpc_call(
        &mut w,
        "eval",
        Json::obj(vec![field("code", Json::str(code))]),
        20_000,
    )
    .expect("streams eval");
    assert_eq!(
        res.get("ok").and_then(JsonValue::as_bool),
        Some(true),
        "res={res}"
    );
    rpc_call(
        &mut w,
        "pump",
        Json::obj(vec![field("ms", Json::num_u64(100))]),
        10_000,
    )
    .expect("pump streams");
    let snap = rpc_call(
        &mut w,
        "eval",
        Json::obj(vec![field(
            "code",
            Json::str("JSON.stringify(window.__st)"),
        )]),
        10_000,
    )
    .expect("snapshot streams");
    let txt = snap
        .get("value_string")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    let parsed = parse_json(txt).expect("parse stream state");
    assert_eq!(
        parsed.get("closed").and_then(JsonValue::as_bool),
        Some(true),
        "state={txt}"
    );
    assert_eq!(
        parsed.get("piped").and_then(JsonValue::as_str),
        Some("a,b"),
        "state={txt}"
    );
    assert_eq!(
        parsed.get("teeA").and_then(JsonValue::as_str),
        Some("x,y"),
        "state={txt}"
    );
    assert_eq!(
        parsed.get("teeB").and_then(JsonValue::as_str),
        Some("x,y"),
        "state={txt}"
    );
    w.shutdown().expect("clean shutdown");
}

trait UnwrapOrElse<T> {
    fn unwrap_err_or_else<F: FnOnce() -> !>(self, f: F) -> String;
}

impl<T> UnwrapOrElse<T> for Result<T, String> {
    fn unwrap_err_or_else<F: FnOnce() -> !>(self, f: F) -> String {
        match self {
            Ok(_) => f(),
            Err(e) => e,
        }
    }
}
