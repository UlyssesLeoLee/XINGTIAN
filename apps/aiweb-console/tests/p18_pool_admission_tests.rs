//! P18-01 global admission gate, weighted fairness, soft command deadlines,
//! pool resource ledger and screenshot intermediate pixel budget tests.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_api::handle_request;
use aiweb_console::headless_http::HttpRequest;
use aiweb_console::headless_json::JsonValue;
use aiweb_console::headless_pool::{
    AdmissionConfig, HeadlessPool, PoolError, PoolOpDescriptor, PoolOperationPlugin, CANONICAL_OPS,
    COMMAND_TIMEOUT_SECS, DEFAULT_MAX_IN_FLIGHT, DEFAULT_MAX_PENDING,
    DEFAULT_MAX_PER_SESSION_PENDING, SCREENSHOT_INTERMEDIATE_BUDGET_BYTES,
    SCREENSHOT_MAX_WIDTH_LIMIT,
};
use aiweb_console::mcp_tools::call_tool_via_pool;
use aiweb_console::webdriver_compat::pool_error_to_w3c;

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn s(v: &str) -> JsonValue {
    JsonValue::str(v)
}

fn n(v: u64) -> JsonValue {
    JsonValue::num_u64(v)
}

fn ju64(v: &JsonValue, key: &str) -> u64 {
    v.get(key)
        .and_then(JsonValue::as_u64)
        .unwrap_or_else(|| panic!("missing u64 key '{key}' in {v}"))
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return;
        }
        thread::sleep(Duration::from_millis(3));
    }
    assert!(cond(), "condition not met within {timeout:?}");
}

fn make_req(method: &str, path: &str, body: Option<&str>) -> HttpRequest {
    HttpRequest {
        method: method.to_string(),
        path: path.to_string(),
        query: Vec::new(),
        headers: Vec::new(),
        body: body.unwrap_or("").as_bytes().to_vec(),
    }
}

fn png_ihdr_dimensions(png: &[u8]) -> (u32, u32) {
    assert!(png.len() > 24, "PNG too short");
    assert_eq!(
        &png[..8],
        &[137u8, 80, 78, 71, 13, 10, 26, 10],
        "PNG signature mismatch"
    );
    assert_eq!(&png[12..16], b"IHDR", "first PNG chunk must be IHDR");
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    (w, h)
}

struct SharedSlowPlugin {
    desc: PoolOpDescriptor,
    active: Arc<AtomicUsize>,
    peak: Arc<AtomicUsize>,
    default_sleep_ms: u64,
    tenant_a_count: Arc<AtomicUsize>,
    tenant_b_count: Arc<AtomicUsize>,
}

impl PoolOperationPlugin for SharedSlowPlugin {
    fn descriptor(&self) -> PoolOpDescriptor {
        self.desc
    }

    fn execute(&self, _pool: &HeadlessPool, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let cur = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(cur, Ordering::SeqCst);
        let sleep_ms = args
            .get("sleep_ms")
            .and_then(JsonValue::as_u64)
            .unwrap_or(self.default_sleep_ms);
        thread::sleep(Duration::from_millis(sleep_ms));
        self.active.fetch_sub(1, Ordering::SeqCst);
        let tenant = args.get("tenant").and_then(JsonValue::as_str).unwrap_or("");
        if tenant == "A" {
            self.tenant_a_count.fetch_add(1, Ordering::SeqCst);
        } else if tenant == "B" {
            self.tenant_b_count.fetch_add(1, Ordering::SeqCst);
        }
        Ok(obj(vec![("slept_ms", n(sleep_ms))]))
    }
}

type SlowPluginParts = (
    Arc<dyn PoolOperationPlugin>,
    Arc<AtomicUsize>,
    Arc<AtomicUsize>,
    Arc<AtomicUsize>,
    Arc<AtomicUsize>,
);

fn make_slow_plugin(name: &'static str, default_sleep_ms: u64) -> SlowPluginParts {
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let count_a = Arc::new(AtomicUsize::new(0));
    let count_b = Arc::new(AtomicUsize::new(0));
    let plugin = Arc::new(SharedSlowPlugin {
        desc: PoolOpDescriptor {
            name,
            category: "observation",
            read_only: true,
            summary: "Controlled slow test operation.",
        },
        active: Arc::clone(&active),
        peak: Arc::clone(&peak),
        default_sleep_ms,
        tenant_a_count: Arc::clone(&count_a),
        tenant_b_count: Arc::clone(&count_b),
    });
    (plugin, active, peak, count_a, count_b)
}

struct BlockerPlugin {
    release: Arc<AtomicBool>,
}

impl PoolOperationPlugin for BlockerPlugin {
    fn descriptor(&self) -> PoolOpDescriptor {
        PoolOpDescriptor {
            name: "test_blocker",
            category: "observation",
            read_only: true,
            summary: "Blocks until shared release flag is set.",
        }
    }

    fn execute(&self, _pool: &HeadlessPool, _args: &JsonValue) -> Result<JsonValue, PoolError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.release.load(Ordering::SeqCst) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        Ok(obj(vec![("released", JsonValue::Bool(true))]))
    }
}

struct PanicPlugin;

impl PoolOperationPlugin for PanicPlugin {
    fn descriptor(&self) -> PoolOpDescriptor {
        PoolOpDescriptor {
            name: "test_panic",
            category: "observation",
            read_only: true,
            summary: "Always panics to test permit Drop unwind safety.",
        }
    }

    fn execute(&self, _pool: &HeadlessPool, _args: &JsonValue) -> Result<JsonValue, PoolError> {
        panic!("injected P18 admission test panic");
    }
}

struct ReentrantPlugin {
    inner_name: &'static str,
    inner_calls: Arc<AtomicUsize>,
}

impl PoolOperationPlugin for ReentrantPlugin {
    fn descriptor(&self) -> PoolOpDescriptor {
        PoolOpDescriptor {
            name: "test_outer_reentrant",
            category: "observation",
            read_only: true,
            summary: "Calls pool.execute recursively.",
        }
    }

    fn execute(&self, pool: &HeadlessPool, _args: &JsonValue) -> Result<JsonValue, PoolError> {
        let res = pool.execute(self.inner_name, &obj(vec![("sleep_ms", n(5))]))?;
        self.inner_calls.fetch_add(1, Ordering::SeqCst);
        Ok(res)
    }
}

struct BlockerGuard {
    flag: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for BlockerGuard {
    fn drop(&mut self) {
        self.flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn blocker_pool(config: AdmissionConfig) -> (HeadlessPool, BlockerGuard) {
    let flag = Arc::new(AtomicBool::new(false));
    let plugin = Arc::new(BlockerPlugin {
        release: Arc::clone(&flag),
    });
    let pool = HeadlessPool::from_plugins(vec![plugin]).with_admission_config(config);
    let p = pool.clone();
    let handle = thread::spawn(move || p.execute("test_blocker", &JsonValue::Object(Vec::new())));
    wait_until(Duration::from_secs(2), || {
        pool.pool_admission_snapshot().in_flight == 1
    });
    (
        pool,
        BlockerGuard {
            flag,
            handle: Some(thread::spawn(move || {
                let _ = handle.join();
            })),
        },
    )
}

#[test]
fn default_admission_config_and_canonical_ops_31_unchanged() {
    let pool = HeadlessPool::new();
    let cfg = pool.admission_config();
    assert_eq!(cfg.max_in_flight, 16);
    assert_eq!(cfg.max_in_flight, DEFAULT_MAX_IN_FLIGHT);
    assert_eq!(cfg.max_pending, 256);
    assert_eq!(cfg.max_pending, DEFAULT_MAX_PENDING);
    assert_eq!(cfg.max_per_session_pending, 128);
    assert_eq!(cfg.max_per_session_pending, DEFAULT_MAX_PER_SESSION_PENDING);
    assert_eq!(COMMAND_TIMEOUT_SECS, 30);
    assert_eq!(cfg.command_timeout_ms, 30_000);
    let expected_ops = [
        "capabilities",
        "session_create",
        "session_list",
        "session_info",
        "session_close",
        "tab_list",
        "tab_new",
        "tab_select",
        "tab_close",
        "navigate",
        "back",
        "forward",
        "reload",
        "snapshot",
        "screenshot",
        "click",
        "find_elements",
        "element_info",
        "links",
        "find",
        "scroll",
        "zoom",
        "viewport",
        "extract",
        "wait",
        "batch",
        "events",
        "handoff",
        "fill",
        "type",
        "input_value",
        // P19-03 pool/REST-only state IO ops (MCP catalog remains 31 tools).
        "export_session_state",
        "import_session_state",
    ];
    assert_eq!(CANONICAL_OPS, &expected_ops);
    assert_eq!(CANONICAL_OPS.len(), 33);
    let caps = pool.capabilities();
    assert_eq!(
        caps.get("limits")
            .and_then(|l| l.get("command_timeout_secs"))
            .and_then(JsonValue::as_u64),
        Some(30)
    );
    let model = caps.get("command_deadline_model").expect("deadline model");
    assert_eq!(
        model
            .get("hard_cancellation_supported")
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        model.get("semantics").and_then(JsonValue::as_str),
        Some("soft_deadline_no_thread_preemption")
    );
}

#[test]
fn concurrency_64_requests_respects_default_16_permits_and_runs_in_parallel() {
    let (plugin, _active, peak, _, _) = make_slow_plugin("test_slow", 35);
    let pool = HeadlessPool::from_plugins(vec![plugin]);
    let mut handles = Vec::new();
    for i in 0..64 {
        let p = pool.clone();
        handles.push(thread::spawn(move || {
            p.execute("test_slow", &obj(vec![("session_id", s(&format!("s{i}")))]))
        }));
    }
    for h in handles {
        h.join().expect("worker join").expect("slow op ok");
    }
    let peak_seen = peak.load(Ordering::SeqCst);
    assert!(peak_seen <= 16, "peak concurrent {peak_seen} > 16");
    assert!(
        peak_seen >= 4,
        "expected parallel execution, peak was {peak_seen}"
    );
    let m = pool.pool_admission_metrics();
    assert_eq!(ju64(&m, "peak_in_flight"), peak_seen as u64);
    assert_eq!(ju64(&m, "in_flight"), 0);
    assert_eq!(ju64(&m, "queued"), 0);
    assert_eq!(ju64(&m, "admitted_total"), 64);
    assert_eq!(ju64(&m, "completed_total"), 64);
    assert_eq!(ju64(&m, "permit_limit"), 16);
}

#[test]
fn concurrency_64_requests_respects_custom_permit_limit_8() {
    let (plugin, _active, peak, _, _) = make_slow_plugin("test_slow", 30);
    let pool = HeadlessPool::from_plugins(vec![plugin])
        .with_admission_config(AdmissionConfig::default().with_max_in_flight(8));
    let mut handles = Vec::new();
    for _ in 0..64 {
        let p = pool.clone();
        handles.push(thread::spawn(move || {
            p.execute("test_slow", &JsonValue::Object(Vec::new()))
        }));
    }
    for h in handles {
        h.join().expect("join").expect("ok");
    }
    let peak_seen = peak.load(Ordering::SeqCst);
    assert!(peak_seen <= 8, "peak concurrent {peak_seen} > 8");
    assert!(peak_seen >= 2);
    assert!(pool.pool_admission_snapshot().peak_in_flight <= 8);
}

#[test]
fn admission_is_counting_semaphore_not_global_serializing_lock() {
    let (plugin, _active, peak, _, _) = make_slow_plugin("test_slow", 60);
    let pool = HeadlessPool::from_plugins(vec![plugin])
        .with_admission_config(AdmissionConfig::default().with_max_in_flight(4));
    let start = Instant::now();
    let mut handles = Vec::new();
    for i in 0..4 {
        let p = pool.clone();
        handles.push(thread::spawn(move || {
            p.execute(
                "test_slow",
                &obj(vec![("session_id", s(&format!("par_{i}")))]),
            )
        }));
    }
    for h in handles {
        h.join().expect("join").expect("ok");
    }
    assert_eq!(peak.load(Ordering::SeqCst), 4);
    assert!(
        start.elapsed() < Duration::from_millis(220),
        "4 parallel 60ms ops took {:?} (serialized?)",
        start.elapsed()
    );
}

#[test]
fn global_queue_limit_rejects_fast_with_pool_overloaded_429() {
    // Uses distinct session_ids per request so the per-session pending cap cannot
    // mask a broken global queue-depth check.
    let pool_cfg = AdmissionConfig {
        max_in_flight: 1,
        max_pending: 2,
        max_per_session_pending: 64,
        command_timeout_ms: 10_000,
        queue_timeout_ms: 10_000,
    };
    let (pool, blocker) = blocker_pool(pool_cfg);
    let mut queued_handles = Vec::new();
    for i in 0..2 {
        let p = pool.clone();
        queued_handles.push(thread::spawn(move || {
            p.execute(
                "test_blocker",
                &obj(vec![("session_id", s(&format!("q{i}")))]),
            )
        }));
    }
    wait_until(Duration::from_secs(2), || {
        pool.pool_admission_snapshot().queued == 2
    });
    let t = Instant::now();
    let err = pool
        .execute(
            "test_blocker",
            &obj(vec![("session_id", s("overflow_session"))]),
        )
        .expect_err("expected pool_overloaded");
    assert_eq!(err.code, "pool_overloaded");
    assert_eq!(err.http_status, 429);
    assert!(err.retryable);
    assert!(
        t.elapsed() < Duration::from_millis(300),
        "overload rejection must be fast, took {:?}",
        t.elapsed()
    );
    let snap = pool.pool_admission_snapshot();
    assert_eq!(snap.rejected_queue_full_total, 1);
    assert_eq!(snap.rejected_session_pending_total, 0);
    assert_eq!(snap.rejected_total, 1);
    drop(blocker);
    for h in queued_handles {
        let r = h.join().expect("queued thread join");
        // Queued calls either succeed after blocker release or time out, never hang.
        let _ = r;
    }
}

#[test]
fn per_session_pending_limit_enforced_independently_of_global_queue() {
    let pool_cfg = AdmissionConfig {
        max_in_flight: 1,
        max_pending: 50,
        max_per_session_pending: 2,
        command_timeout_ms: 10_000,
        queue_timeout_ms: 10_000,
    };
    let (pool, blocker) = blocker_pool(pool_cfg);
    // Blocker itself ran on session "default" while not queued.
    let mut handles = Vec::new();
    for i in 0..2 {
        let p = pool.clone();
        handles.push(thread::spawn(move || {
            p.execute("test_blocker", &obj(vec![("session_id", s("session_a"))]))
                .map(|_| i)
        }));
    }
    wait_until(Duration::from_secs(2), || {
        pool.pool_admission_snapshot().queued == 2
    });
    let err = pool
        .execute("test_blocker", &obj(vec![("session_id", s("session_a"))]))
        .expect_err("session_a third pending request must be rejected");
    assert_eq!(err.code, "pool_overloaded");
    assert_eq!(err.http_status, 429);
    // Same instant, another session can still enter the global queue.
    let other_pool = pool.clone();
    let other_handle = thread::spawn(move || {
        other_pool.execute("test_blocker", &obj(vec![("session_id", s("session_b"))]))
    });
    wait_until(Duration::from_secs(2), || {
        pool.pool_admission_snapshot().queued == 3
    });
    let snap = pool.pool_admission_snapshot();
    assert_eq!(snap.rejected_session_pending_total, 1);
    assert_eq!(snap.rejected_queue_full_total, 0);
    drop(blocker);
    for h in handles {
        let _ = h.join();
    }
    let _ = other_handle.join();
}

#[test]
fn rest_overload_maps_to_http_429_and_webdriver_maps_gracefully() {
    let pool = HeadlessPool::new().with_admission_config(AdmissionConfig {
        max_in_flight: 1,
        max_pending: 0,
        max_per_session_pending: 0,
        ..AdmissionConfig::default()
    });
    let p_bg = pool.clone();
    let bg = thread::spawn(move || p_bg.execute("wait", &obj(vec![("time_ms", n(400))])));
    wait_until(Duration::from_secs(2), || {
        pool.pool_admission_snapshot().in_flight == 1
    });
    let resp = handle_request(&pool, &make_req("GET", "/api/v1/session_info", None));
    assert_eq!(resp.status, 429, "REST overload must map to 429");
    let body = String::from_utf8_lossy(&resp.body).to_string();
    assert!(body.contains("pool_overloaded"), "REST body: {body}");
    assert!(body.contains("429"), "REST error http_status body: {body}");

    let werr = pool
        .execute("snapshot", &JsonValue::Object(Vec::new()))
        .expect_err("snapshot should be rejected while permits full and queue disabled");
    assert_eq!(werr.code, "pool_overloaded");
    let (w3c, status) = pool_error_to_w3c(&werr);
    assert_eq!(status, 429);
    assert!(!w3c.is_empty());
    bg.join().expect("bg join").expect("wait ok");
}

#[test]
fn mcp_tool_overload_and_timeout_return_is_error_true_without_panic() {
    let pool = HeadlessPool::new().with_admission_config(AdmissionConfig {
        max_in_flight: 1,
        max_pending: 0,
        max_per_session_pending: 0,
        ..AdmissionConfig::default()
    });
    let p_bg = pool.clone();
    let bg = thread::spawn(move || p_bg.execute("wait", &obj(vec![("time_ms", n(300))])));
    wait_until(Duration::from_secs(2), || {
        pool.pool_admission_snapshot().in_flight == 1
    });
    let mcp_err = call_tool_via_pool(&pool, "browser_snapshot", &JsonValue::Object(Vec::new()));
    assert_eq!(
        mcp_err.get("isError").and_then(JsonValue::as_bool),
        Some(true)
    );
    assert!(mcp_err.to_json_string().contains("pool_overloaded"));
    bg.join().expect("join").expect("wait ok");

    let mcp_timeout = call_tool_via_pool(
        &pool,
        "browser_wait_for",
        &obj(vec![("time_ms", n(3000)), ("timeout_ms", n(70))]),
    );
    assert_eq!(
        mcp_timeout.get("isError").and_then(JsonValue::as_bool),
        Some(true)
    );
    assert!(mcp_timeout.to_json_string().contains("command_timeout"));
}

#[test]
fn queue_wait_deadline_returns_command_timeout_504() {
    let pool_cfg = AdmissionConfig {
        max_in_flight: 1,
        max_pending: 10,
        max_per_session_pending: 10,
        command_timeout_ms: 5_000,
        queue_timeout_ms: 80,
    };
    let (pool, blocker) = blocker_pool(pool_cfg);
    let t = Instant::now();
    let err = pool
        .execute("test_blocker", &obj(vec![("session_id", s("late"))]))
        .expect_err("queue wait must time out at ~80ms");
    let elapsed = t.elapsed();
    assert_eq!(err.code, "command_timeout");
    assert_eq!(err.http_status, 504);
    assert!(err.retryable);
    assert!(
        elapsed >= Duration::from_millis(50),
        "returned too early: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(700),
        "returned too late: {elapsed:?}"
    );
    assert_eq!(pool.pool_admission_snapshot().queue_timeout_total, 1);
    assert_eq!(pool.pool_admission_snapshot().in_flight, 1);
    drop(blocker);
    assert_eq!(pool.pool_admission_snapshot().in_flight, 0);
}

#[test]
fn slow_wait_op_cooperative_deadline_via_arg_timeout() {
    let pool = HeadlessPool::new();
    pool.execute("session_create", &obj(vec![("session_id", s("w1"))]))
        .expect("session_create");
    let t = Instant::now();
    let err = pool
        .execute(
            "wait",
            &obj(vec![
                ("session_id", s("w1")),
                ("time_ms", n(3000)),
                ("timeout_ms", n(90)),
            ]),
        )
        .expect_err("slow wait must exceed soft deadline");
    let elapsed = t.elapsed();
    assert_eq!(err.code, "command_timeout");
    assert_eq!(err.http_status, 504);
    assert!(
        elapsed < Duration::from_millis(1000),
        "wait took {elapsed:?}"
    );
    let snap = pool.pool_admission_snapshot();
    assert_eq!(snap.execution_timeout_total, 1);
    assert_eq!(snap.timeout_total, 1);
    assert_eq!(snap.in_flight, 0);
    // Pool remains healthy afterwards.
    pool.execute("session_info", &obj(vec![("session_id", s("w1"))]))
        .expect("session_info after timeout");
}

#[test]
fn slow_wait_op_deadline_via_pool_config_override() {
    let pool = HeadlessPool::new()
        .with_admission_config(AdmissionConfig::default().with_command_timeout_ms(110));
    assert_eq!(pool.admission_config().command_timeout_ms, 110);
    let t = Instant::now();
    let err = pool
        .execute("wait", &obj(vec![("time_ms", n(2500))]))
        .expect_err("pool-level command_timeout_ms must bound wait");
    assert_eq!(err.code, "command_timeout");
    assert!(t.elapsed() < Duration::from_millis(1200));
}

#[test]
fn pure_compute_overrun_soft_deadline_marks_timeout_and_releases_permit() {
    let (plugin, _active, _peak, _, _) = make_slow_plugin("test_slow", 30);
    let pool = HeadlessPool::from_plugins(vec![plugin])
        .with_admission_config(AdmissionConfig::default().with_command_timeout_ms(45));
    // Plugin sleeps 120ms ignoring deadline -> result is discarded as command_timeout.
    let err = pool
        .execute("test_slow", &obj(vec![("sleep_ms", n(120))]))
        .expect_err("post-deadline result must be marked timeout");
    assert_eq!(err.code, "command_timeout");
    assert_eq!(err.http_status, 504);
    assert!(err.message.contains("not hard-killed"));
    assert_eq!(pool.pool_admission_snapshot().in_flight, 0);
    assert_eq!(pool.pool_admission_snapshot().execution_timeout_total, 1);
    // Subsequent operation within budget succeeds normally on same permit pool.
    let ok = pool
        .execute("test_slow", &obj(vec![("sleep_ms", n(5))]))
        .expect("fast op after soft timeout succeeds");
    assert_eq!(ju64(&ok, "slept_ms"), 5);
}

#[test]
fn weighted_fair_admission_weight_2_to_1_throughput_ratio() {
    let (plugin, _active, _peak, count_a, count_b) = make_slow_plugin("test_slow", 12);
    let pool = HeadlessPool::from_plugins(vec![plugin]).with_admission_config(AdmissionConfig {
        max_in_flight: 1,
        max_pending: 256,
        max_per_session_pending: 128,
        ..AdmissionConfig::default()
    });
    let stop = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::new();
    for _ in 0..10 {
        let p = pool.clone();
        let st = Arc::clone(&stop);
        handles.push(thread::spawn(move || {
            while !st.load(Ordering::SeqCst) {
                let _ = p.execute(
                    "test_slow",
                    &obj(vec![
                        ("tenant", s("A")),
                        ("weight", n(2)),
                        ("sleep_ms", n(12)),
                    ]),
                );
            }
        }));
    }
    for _ in 0..10 {
        let p = pool.clone();
        let st = Arc::clone(&stop);
        handles.push(thread::spawn(move || {
            while !st.load(Ordering::SeqCst) {
                let _ = p.execute(
                    "test_slow",
                    &obj(vec![("tenant", s("B")), ("sleep_ms", n(12))]),
                );
            }
        }));
    }
    thread::sleep(Duration::from_millis(900));
    stop.store(true, Ordering::SeqCst);
    for h in handles {
        h.join().expect("fair worker join");
    }
    let a = count_a.load(Ordering::SeqCst) as f64;
    let b = count_b.load(Ordering::SeqCst) as f64;
    assert!(a >= 10.0 && b >= 5.0, "too few samples: A={a}, B={b}");
    let ratio = a / b;
    assert!(
        (1.4..3.5).contains(&ratio),
        "expected ~2:1 weighted throughput ratio, got A={a}, B={b}, ratio={ratio:.3}"
    );
}

#[test]
fn omitted_tenant_defaults_to_weight_one_and_no_starvation() {
    let (plugin, _active, _peak, _, _) = make_slow_plugin("test_slow", 8);
    let pool = HeadlessPool::from_plugins(vec![plugin])
        .with_admission_config(AdmissionConfig::default().with_max_in_flight(2));
    let mut handles = Vec::new();
    for i in 0..24 {
        let p = pool.clone();
        handles.push(thread::spawn(move || {
            p.execute(
                "test_slow",
                &obj(vec![("session_id", s(&format!("ns{i}")))]),
            )
        }));
    }
    for h in handles {
        h.join().expect("join").expect("all requests complete");
    }
    assert_eq!(pool.pool_admission_snapshot().completed_total, 24);
}

#[test]
fn panicking_plugin_releases_permit_via_raii_drop() {
    let (slow, _, _, _, _) = make_slow_plugin("test_slow", 2);
    let pool = HeadlessPool::from_plugins(vec![Arc::new(PanicPlugin), slow]).with_admission_config(
        AdmissionConfig {
            max_in_flight: 1,
            command_timeout_ms: 2_000,
            ..AdmissionConfig::default()
        },
    );
    for _ in 0..12 {
        let err = pool
            .execute("test_panic", &JsonValue::Object(Vec::new()))
            .expect_err("panic contained as internal_engine_panic");
        assert_eq!(err.code, "internal_engine_panic");
        assert_eq!(err.http_status, 500);
    }
    let snap = pool.pool_admission_snapshot();
    assert_eq!(
        snap.in_flight, 0,
        "permits must all be returned after panics"
    );
    assert_eq!(snap.queued, 0);
    // Permit is usable immediately and serial capacity of 1 still intact.
    for _ in 0..5 {
        pool.execute("test_slow", &JsonValue::Object(Vec::new()))
            .expect("post-panic slow op");
    }
    assert_eq!(pool.pool_admission_snapshot().in_flight, 0);
}

#[test]
fn panicking_plugin_under_multi_thread_contention_leaks_no_permits() {
    let (slow, _, _, _, _) = make_slow_plugin("test_slow", 5);
    let pool = Arc::new(
        HeadlessPool::from_plugins(vec![Arc::new(PanicPlugin), slow])
            .with_admission_config(AdmissionConfig::default().with_max_in_flight(4)),
    );
    let mut handles = Vec::new();
    for _ in 0..24 {
        let p = Arc::clone(&pool);
        handles.push(thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = p.execute("test_panic", &JsonValue::Object(Vec::new()));
            }));
        }));
    }
    for h in handles {
        h.join().expect("panic worker join");
    }
    assert_eq!(pool.pool_admission_snapshot().in_flight, 0);
    for _ in 0..20 {
        pool.execute("test_slow", &JsonValue::Object(Vec::new()))
            .expect("permit pool fully recovered");
    }
}

#[test]
fn nested_batch_operations_do_not_deadlock_under_single_permit() {
    let pool =
        HeadlessPool::new().with_admission_config(AdmissionConfig::default().with_max_in_flight(1));
    pool.execute("session_create", &obj(vec![("session_id", s("b1"))]))
        .expect("session_create");
    let steps: Vec<JsonValue> = (0..10)
        .map(|i| {
            if i % 2 == 0 {
                obj(vec![("op", s("session_info"))])
            } else {
                obj(vec![
                    ("op", s("wait")),
                    ("args", obj(vec![("time_ms", n(3))])),
                ])
            }
        })
        .collect();
    let t = Instant::now();
    let res = pool
        .execute(
            "batch",
            &obj(vec![
                ("session_id", s("b1")),
                ("steps", JsonValue::Array(steps)),
            ]),
        )
        .expect("batch with 10 steps must complete without self-deadlock");
    assert_eq!(ju64(&res, "completed"), 10);
    assert!(t.elapsed() < Duration::from_secs(3));
    assert_eq!(pool.pool_admission_snapshot().in_flight, 0);
}

#[test]
fn concurrent_batches_with_small_permit_pool_do_not_deadlock() {
    let pool =
        HeadlessPool::new().with_admission_config(AdmissionConfig::default().with_max_in_flight(2));
    let mut handles = Vec::new();
    for i in 0..4 {
        let p = pool.clone();
        handles.push(thread::spawn(move || {
            let sid = format!("cb{i}");
            p.execute("session_create", &obj(vec![("session_id", s(&sid))]))
                .expect("create");
            let steps = JsonValue::Array(vec![
                obj(vec![("op", s("viewport"))]),
                obj(vec![
                    ("op", s("extract")),
                    ("args", obj(vec![("mode", s("text"))])),
                ]),
                obj(vec![("op", s("session_info"))]),
            ]);
            let r = p
                .execute(
                    "batch",
                    &obj(vec![("session_id", s(&sid)), ("steps", steps)]),
                )
                .expect("concurrent batch");
            assert_eq!(ju64(&r, "completed"), 3);
        }));
    }
    for h in handles {
        h.join().expect("batch thread join");
    }
    assert_eq!(pool.pool_admission_snapshot().in_flight, 0);
}

#[test]
fn reentrant_plugin_execute_reuses_outer_permit() {
    let (inner, _, _, _, _) = make_slow_plugin("inner_probe", 5);
    let outer = Arc::new(ReentrantPlugin {
        inner_name: "inner_probe",
        inner_calls: Arc::new(AtomicUsize::new(0)),
    });
    let calls = Arc::clone(&outer.inner_calls);
    let pool = HeadlessPool::from_plugins(vec![outer, inner])
        .with_admission_config(AdmissionConfig::default().with_max_in_flight(1));
    pool.execute("test_outer_reentrant", &JsonValue::Object(Vec::new()))
        .expect("reentrant outer call completes");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(pool.pool_admission_snapshot().in_flight, 0);
    assert_eq!(pool.pool_admission_snapshot().admitted_total, 1);
}

#[test]
fn screenshot_intermediate_buffer_budget_and_png_ihdr_dimensions() {
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", s("shot1")),
            ("width", JsonValue::num_f64(1920.0)),
            ("height", JsonValue::num_f64(4000.0)),
        ]),
    )
    .expect("session_create 1920x4000");
    // Unscaled BGRA source is 1920*4000*4 = 30.72 MB; peak intermediate must be <=16 MiB.
    let res = pool
        .execute(
            "screenshot",
            &obj(vec![("session_id", s("shot1")), ("max_width", n(640))]),
        )
        .expect("screenshot ok");
    assert_eq!(ju64(&res, "width"), 640);
    assert_eq!(ju64(&res, "height"), 1333);
    let peak = pool.last_screenshot_intermediate_peak_bytes();
    assert!(
        peak > 0,
        "budget meter must record intermediate strip allocation"
    );
    assert!(
        peak <= SCREENSHOT_INTERMEDIATE_BUDGET_BYTES as u64,
        "intermediate peak {peak} exceeded 16 MiB budget"
    );
    assert!(
        peak <= 5 * 1024 * 1024,
        "strip target is ~4 MiB, observed peak {peak}"
    );
    let b64 = res.get("data_base64").and_then(JsonValue::as_str).unwrap();
    let png = aiweb_console::headless_png::base64_decode(b64).expect("base64 decode");
    assert_eq!(png_ihdr_dimensions(&png), (640, 1333));
}

#[test]
fn screenshot_max_width_extreme_is_hard_capped_and_full_page_budget_holds() {
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &obj(vec![
            ("session_id", s("shot2")),
            ("width", JsonValue::num_f64(4000.0)),
            ("height", JsonValue::num_f64(600.0)),
        ]),
    )
    .expect("session_create");
    let res = pool
        .execute(
            "screenshot",
            &obj(vec![("session_id", s("shot2")), ("max_width", n(999_999))]),
        )
        .expect("screenshot ok");
    assert_eq!(ju64(&res, "width"), SCREENSHOT_MAX_WIDTH_LIMIT as u64);
    assert_eq!(ju64(&res, "height"), 600);
    assert!(
        pool.last_screenshot_intermediate_peak_bytes()
            <= SCREENSHOT_INTERMEDIATE_BUDGET_BYTES as u64
    );
    let b64 = res.get("data_base64").and_then(JsonValue::as_str).unwrap();
    let png = aiweb_console::headless_png::base64_decode(b64).unwrap();
    assert_eq!(png_ihdr_dimensions(&png), (4000, 600));

    // full_page + highlight_refs=true also stays bounded.
    let full = pool
        .execute(
            "screenshot",
            &obj(vec![
                ("session_id", s("shot2")),
                ("full_page", JsonValue::Bool(true)),
                ("highlight_refs", JsonValue::Bool(true)),
                ("max_width", n(1280)),
            ]),
        )
        .expect("full_page screenshot ok");
    assert_eq!(ju64(&full, "width"), 1280);
    assert!(
        pool.last_screenshot_intermediate_peak_bytes()
            <= SCREENSHOT_INTERMEDIATE_BUDGET_BYTES as u64
    );
    let b64f = full.get("data_base64").and_then(JsonValue::as_str).unwrap();
    let pngf = aiweb_console::headless_png::base64_decode(b64f).unwrap();
    assert_eq!(
        png_ihdr_dimensions(&pngf),
        (1280, ju64(&full, "height") as u32)
    );
}

#[test]
fn pool_admission_metrics_counts_sessions_tabs_and_rest_diagnostic_endpoint() {
    let pool = HeadlessPool::new();
    for sid in ["m1", "m2"] {
        pool.execute("session_create", &obj(vec![("session_id", s(sid))]))
            .expect("create session");
    }
    pool.execute("tab_new", &obj(vec![("session_id", s("m1"))]))
        .expect("tab_new");
    let typed = pool.pool_admission_snapshot();
    assert_eq!(typed.session_count, 2);
    assert_eq!(typed.tab_count, 3);
    assert_eq!(typed.permit_limit, 16);
    assert_eq!(typed.in_flight, 0);
    let json = pool.pool_admission_metrics();
    assert_eq!(json, typed.to_json());
    assert_eq!(ju64(&json, "session_count"), 2);
    assert_eq!(ju64(&json, "tab_count"), 3);

    let resp = handle_request(&pool, &make_req("GET", "/api/v1/pool_metrics", None));
    assert_eq!(resp.status, 200);
    let text = String::from_utf8_lossy(&resp.body).to_string();
    assert!(text.contains("\"permit_limit\":16"), "body: {text}");
    let post = handle_request(&pool, &make_req("POST", "/api/v1/pool_metrics", Some("{}")));
    assert_eq!(post.status, 405);
}

#[test]
fn pool_error_constructors_map_overload_and_timeout_defaults() {
    let e1 = PoolError::new("pool_overloaded", "busy");
    assert_eq!(e1.http_status, 429);
    let e2 = PoolError::new("command_timeout", "late");
    assert_eq!(e2.http_status, 504);
}
