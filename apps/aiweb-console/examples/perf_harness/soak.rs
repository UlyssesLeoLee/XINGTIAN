use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_json::{field, JsonValue};
use aiweb_console::headless_pool::{HeadlessPool, PoolError};
use aiweb_console::perf_stats::{
    linear_slope, relative_change_ratio, sample_handle_count, soak_latency_window_secs,
    soak_tier_for_elapsed, summarize, ProcessSample, ProcessSampler, ReservoirSampler, SeededRng,
    EVIDENCE_BOUNDARY, SOAK_CONCURRENCY_TIERS,
};

use crate::fixture::session_args;

const NOTE: &str = "NOT_FORMAL_ST_EVIDENCE";
const BASE_WORKERS: usize = 32;
const RESERVOIR_CAPACITY: usize = 8192;
const MAX_ERROR_DETAILS: usize = 16;

fn lock_unpoisoned<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn active_sessions(pool: &HeadlessPool) -> u64 {
    pool.execute("session_list", &JsonValue::Object(Vec::new()))
        .ok()
        .and_then(|v| v.get("count").and_then(JsonValue::as_u64))
        .unwrap_or(0)
}

struct Metrics {
    ops_attempted: AtomicU64,
    operations_completed: AtomicU64,
    errors: AtomicU64,
    session_tab_cycles_completed: AtomicU64,
    ephemeral_seq: AtomicU64,
    error_details: Mutex<Vec<JsonValue>>,
    inflight_ephemeral: Mutex<HashSet<String>>,
}

impl Metrics {
    fn new() -> Self {
        Self {
            ops_attempted: AtomicU64::new(0),
            operations_completed: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            session_tab_cycles_completed: AtomicU64::new(0),
            ephemeral_seq: AtomicU64::new(0),
            error_details: Mutex::new(Vec::new()),
            inflight_ephemeral: Mutex::new(HashSet::new()),
        }
    }

    fn push_error(&self, op: &str, code: &str, message: &str) {
        self.errors.fetch_add(1, Ordering::Relaxed);
        let mut details = lock_unpoisoned(&self.error_details);
        if details.len() < MAX_ERROR_DETAILS {
            details.push(JsonValue::Object(vec![
                field("op", JsonValue::str(op)),
                field("code", JsonValue::str(code)),
                field("message", JsonValue::str(message)),
            ]));
        }
    }
}

fn execute_timed(
    pool: &HeadlessPool,
    metrics: &Metrics,
    op: &str,
    args: &JsonValue,
) -> (f64, Result<JsonValue, PoolError>) {
    let t0 = Instant::now();
    let result = pool.execute(op, args);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    metrics.ops_attempted.fetch_add(1, Ordering::Relaxed);
    match &result {
        Ok(_) => {
            metrics.operations_completed.fetch_add(1, Ordering::Relaxed);
        }
        Err(e) => metrics.push_error(op, &e.code, &e.message),
    }
    (ms, result)
}

struct GateState {
    active_workers: usize,
    peak_active_workers: usize,
    tier_work_units: [u64; 3],
    stop: bool,
}

struct TierGate {
    state: Mutex<GateState>,
    cv: Condvar,
}

struct GatePermit<'a> {
    gate: &'a TierGate,
    tier_idx: usize,
}

impl Drop for GatePermit<'_> {
    fn drop(&mut self) {
        let mut state = lock_unpoisoned(&self.gate.state);
        state.active_workers = state.active_workers.saturating_sub(1);
        state.tier_work_units[self.tier_idx] =
            state.tier_work_units[self.tier_idx].saturating_add(1);
        self.gate.cv.notify_all();
    }
}

fn tier_index(tier: u64) -> usize {
    SOAK_CONCURRENCY_TIERS
        .iter()
        .position(|&t| t == tier)
        .unwrap_or(0)
}

fn acquire_work_unit(gate: &TierGate, start: Instant, total_secs: f64) -> Option<GatePermit<'_>> {
    let mut state = lock_unpoisoned(&gate.state);
    loop {
        let elapsed = start.elapsed().as_secs_f64();
        if state.stop || elapsed >= total_secs {
            return None;
        }
        let tier_value = soak_tier_for_elapsed(elapsed, total_secs);
        let limit = tier_value as usize;
        if state.active_workers < limit {
            let idx = tier_index(tier_value);
            state.active_workers += 1;
            state.peak_active_workers = state.peak_active_workers.max(state.active_workers);
            drop(state);
            return Some(GatePermit {
                gate,
                tier_idx: idx,
            });
        }
        let (next, _) = gate
            .cv
            .wait_timeout(state, Duration::from_millis(50))
            .unwrap_or_else(|e| e.into_inner());
        state = next;
    }
}

struct LatencyState {
    short: ReservoirSampler,
    long: ReservoirSampler,
    short_count: u64,
    long_count: u64,
}

impl LatencyState {
    fn new(window_index: u64, seed: u64) -> Self {
        let salt = seed.wrapping_add(window_index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        Self {
            short: ReservoirSampler::new(RESERVOIR_CAPACITY, salt ^ 0xA5A5_1234_5678_9ABC),
            long: ReservoirSampler::new(RESERVOIR_CAPACITY, salt ^ 0x5A5A_FEDC_BA98_7654),
            short_count: 0,
            long_count: 0,
        }
    }
}

struct SoakShared<'a> {
    pool: &'a HeadlessPool,
    total_secs: f64,
    start: Instant,
    seed: u64,
    gate: TierGate,
    latencies: Mutex<LatencyState>,
    metrics: Metrics,
}

fn short_op(rng: &mut SeededRng, sid: &str) -> (&'static str, JsonValue) {
    match rng.gen_range_usize(7) {
        0 => ("session_info", session_args(sid, Vec::new())),
        1 => (
            "navigate",
            session_args(sid, vec![field("url", JsonValue::str("about:home"))]),
        ),
        2 => (
            "navigate",
            session_args(sid, vec![field("url", JsonValue::str("about:guide"))]),
        ),
        3 => (
            "navigate",
            session_args(sid, vec![field("url", JsonValue::str("about:styles"))]),
        ),
        4 => (
            "extract",
            session_args(
                sid,
                vec![
                    field("mode", JsonValue::str("text")),
                    field("max_chars", JsonValue::num_u64(400)),
                ],
            ),
        ),
        5 => (
            "snapshot",
            session_args(
                sid,
                vec![
                    field("scope", JsonValue::str("viewport")),
                    field("max_chars", JsonValue::num_u64(600)),
                ],
            ),
        ),
        _ => ("tab_list", session_args(sid, Vec::new())),
    }
}

fn run_short_batch(shared: &SoakShared<'_>, sid: &str, rng: &mut SeededRng) {
    let count = 2 + rng.gen_range_usize(2);
    let mut lats = Vec::with_capacity(count);
    for _ in 0..count {
        let (op, args) = short_op(rng, sid);
        let (ms, _) = execute_timed(shared.pool, &shared.metrics, op, &args);
        lats.push(ms);
    }
    let mut lat = lock_unpoisoned(&shared.latencies);
    for ms in lats {
        if ms.is_finite() {
            lat.short.record(ms);
            lat.short_count = lat.short_count.saturating_add(1);
        }
    }
}

fn run_long_task(shared: &SoakShared<'_>, sid: &str) {
    // Timer-based long task (same primitive as `l3_long_short_mix`). The fixture
    // uses `Connection: close` and Windows loopback occasionally aborts/reset
    // connections under high turnover (WSAECONNABORTED/RESET 10053/10054); using
    // `wait` keeps long-latency percentiles and error counts free of fixture TCP noise.
    let args = session_args(sid, vec![field("time_ms", JsonValue::num_u64(50))]);
    let (ms, _) = execute_timed(shared.pool, &shared.metrics, "wait", &args);
    if ms.is_finite() {
        let mut lat = lock_unpoisoned(&shared.latencies);
        lat.long.record(ms);
        lat.long_count = lat.long_count.saturating_add(1);
    }
}

fn run_churn_cycle(shared: &SoakShared<'_>) {
    let seq = shared.metrics.ephemeral_seq.fetch_add(1, Ordering::Relaxed) + 1;
    let esid = format!("soak_eph_{seq}");
    let create_args = session_args(
        &esid,
        vec![field("initial_url", JsonValue::str("about:home"))],
    );
    if execute_timed(shared.pool, &shared.metrics, "session_create", &create_args)
        .1
        .is_err()
    {
        return;
    }
    lock_unpoisoned(&shared.metrics.inflight_ephemeral).insert(esid.clone());

    let mut all_ok = true;
    let tab_args = session_args(
        &esid,
        vec![field("initial_url", JsonValue::str("about:guide"))],
    );
    let (_, tab_new_res) = execute_timed(shared.pool, &shared.metrics, "tab_new", &tab_args);
    match &tab_new_res {
        Ok(v) => match v.get("tab_id").and_then(JsonValue::as_u64) {
            Some(tab_id) => {
                let close_tab_args =
                    session_args(&esid, vec![field("tab_id", JsonValue::num_u64(tab_id))]);
                if execute_timed(shared.pool, &shared.metrics, "tab_close", &close_tab_args)
                    .1
                    .is_err()
                {
                    all_ok = false;
                }
            }
            None => {
                all_ok = false;
                shared.metrics.push_error(
                    "tab_new",
                    "invalid_response",
                    "tab_new response missing numeric tab_id",
                );
            }
        },
        Err(_) => all_ok = false,
    }

    let close_session_args = session_args(&esid, Vec::new());
    let closed = execute_timed(
        shared.pool,
        &shared.metrics,
        "session_close",
        &close_session_args,
    )
    .1
    .is_ok();
    if closed {
        lock_unpoisoned(&shared.metrics.inflight_ephemeral).remove(&esid);
    } else {
        all_ok = false;
        // One immediate cleanup retry avoids leaking a session slot for the rest of soak.
        let retried = execute_timed(
            shared.pool,
            &shared.metrics,
            "session_close",
            &close_session_args,
        )
        .1
        .is_ok();
        if retried {
            lock_unpoisoned(&shared.metrics.inflight_ephemeral).remove(&esid);
        }
    }

    if all_ok {
        shared
            .metrics
            .session_tab_cycles_completed
            .fetch_add(1, Ordering::Relaxed);
    }
}

fn worker_loop(shared: &SoakShared<'_>, worker_idx: usize) {
    let sid = format!("soak_w{worker_idx}");
    let mut rng = SeededRng::new(
        shared.seed
            ^ 0x50A4_C0DE_2026_1231
            ^ (worker_idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
    );
    while shared.start.elapsed().as_secs_f64() < shared.total_secs {
        let Some(permit) = acquire_work_unit(&shared.gate, shared.start, shared.total_secs) else {
            break;
        };
        // Mix by unit: ~78% short batches, ~12% long tasks, ~10% session/tab churn.
        match rng.gen_range_usize(100) {
            0..=77 => run_short_batch(shared, &sid, &mut rng),
            78..=89 => run_long_task(shared, &sid),
            _ => run_churn_cycle(shared),
        }
        drop(permit);
        thread::sleep(Duration::from_millis(1));
    }
}

#[derive(Default)]
struct ResourceSamples {
    samples: Vec<JsonValue>,
    rss_x: Vec<f64>,
    rss_y: Vec<f64>,
    handle_x: Vec<f64>,
    handle_y: Vec<f64>,
}

fn record_resource_sample(
    out: &mut ResourceSamples,
    sampler: &ProcessSampler,
    start: Instant,
    total_secs: f64,
    ops_completed: u64,
    errors: u64,
    active: u64,
) -> ProcessSample {
    let s = sampler.sample().unwrap_or(ProcessSample {
        rss_bytes: 0,
        peak_rss_bytes: 0,
        cpu_time_ms: 0,
    });
    let elapsed = start.elapsed().as_secs_f64();
    let handles = sample_handle_count();
    out.samples.push(JsonValue::Object(vec![
        field("elapsed_secs", JsonValue::num_f64(elapsed)),
        field("rss_bytes", JsonValue::num_u64(s.rss_bytes)),
        field("peak_rss_bytes", JsonValue::num_u64(s.peak_rss_bytes)),
        field("cpu_time_ms", JsonValue::num_u64(s.cpu_time_ms)),
        field("operations_completed", JsonValue::num_u64(ops_completed)),
        field("errors", JsonValue::num_u64(errors)),
        field("active_sessions", JsonValue::num_u64(active)),
        field(
            "handle_count",
            handles.map_or(JsonValue::Null, JsonValue::num_u64),
        ),
        field(
            "concurrency_tier",
            JsonValue::num_u64(soak_tier_for_elapsed(elapsed, total_secs)),
        ),
    ]));
    out.rss_x.push(elapsed);
    out.rss_y.push(s.rss_bytes as f64);
    if let Some(h) = handles {
        out.handle_x.push(elapsed);
        out.handle_y.push(h as f64);
    }
    s
}

fn flush_latency_window(
    shared: &SoakShared<'_>,
    window_index: u64,
    start_secs: f64,
    end_secs: f64,
    window_summaries: &mut Vec<JsonValue>,
) {
    let replacement = LatencyState::new(window_index.saturating_add(1), shared.seed);
    let prev = {
        let mut guard = lock_unpoisoned(&shared.latencies);
        std::mem::replace(&mut *guard, replacement)
    };
    if prev.short_count == 0 && prev.long_count == 0 {
        return;
    }
    let ss = summarize(prev.short.samples());
    let ls = summarize(prev.long.samples());
    let tier = soak_tier_for_elapsed((start_secs + end_secs) * 0.5, shared.total_secs);
    window_summaries.push(JsonValue::Object(vec![
        field("window_index", JsonValue::num_u64(window_index)),
        field("start_secs", JsonValue::num_f64(start_secs)),
        field("end_secs", JsonValue::num_f64(end_secs)),
        field("concurrency_tier", JsonValue::num_u64(tier)),
        field("short_count", JsonValue::num_u64(prev.short_count)),
        field("short_sample_count", JsonValue::num_u64(ss.count as u64)),
        field("short_p50_ms", JsonValue::num_f64(ss.p50)),
        field("short_p95_ms", JsonValue::num_f64(ss.p95)),
        field("short_p99_ms", JsonValue::num_f64(ss.p99)),
        field("long_count", JsonValue::num_u64(prev.long_count)),
        field("long_sample_count", JsonValue::num_u64(ls.count as u64)),
        field("long_p50_ms", JsonValue::num_f64(ls.p50)),
        field("long_p95_ms", JsonValue::num_f64(ls.p95)),
        field("long_p99_ms", JsonValue::num_f64(ls.p99)),
    ]));
}

fn window_num(window: &JsonValue, key: &str) -> f64 {
    window
        .get(key)
        .and_then(JsonValue::as_f64)
        .filter(|v| v.is_finite())
        .unwrap_or(0.0)
}

fn drift_pair(first: f64, last: f64, have_two_windows: bool) -> (f64, f64) {
    if have_two_windows {
        (last - first, relative_change_ratio(first, last))
    } else {
        (0.0, 1.0)
    }
}

pub fn run_soak(soak_secs: u64, seed: u64, base_url: &str) -> JsonValue {
    let pool = HeadlessPool::new();
    let metrics = Metrics::new();

    for i in 0..BASE_WORKERS {
        let sid = format!("soak_w{i}");
        let args = session_args(
            &sid,
            vec![field(
                "initial_url",
                JsonValue::str(format!("{base_url}/fast")),
            )],
        );
        let _ = execute_timed(&pool, &metrics, "session_create", &args);
    }

    let start = Instant::now();
    let total_secs = soak_secs as f64;
    let window_secs = soak_latency_window_secs(total_secs);
    let sampler = ProcessSampler::new();

    let mut resources = ResourceSamples::default();
    let active_initial = active_sessions(&pool);
    let s0 = record_resource_sample(
        &mut resources,
        &sampler,
        start,
        total_secs,
        metrics.operations_completed.load(Ordering::Relaxed),
        metrics.errors.load(Ordering::Relaxed),
        active_initial,
    );
    let rss_start_bytes = s0.rss_bytes;
    let mut rss_peak_bytes = s0.rss_bytes.max(s0.peak_rss_bytes);
    let handle_start = resources.handle_y.first().map(|&v| v as u64);
    let mut max_active_sessions = active_initial;
    let mut window_summaries: Vec<JsonValue> = Vec::new();

    let shared = SoakShared {
        pool: &pool,
        total_secs,
        start,
        seed,
        gate: TierGate {
            state: Mutex::new(GateState {
                active_workers: 0,
                peak_active_workers: 0,
                tier_work_units: [0; 3],
                stop: false,
            }),
            cv: Condvar::new(),
        },
        latencies: Mutex::new(LatencyState::new(0, seed)),
        metrics,
    };

    thread::scope(|scope| {
        let mut handles = Vec::with_capacity(BASE_WORKERS);
        for worker_idx in 0..BASE_WORKERS {
            let shared_ref = &shared;
            handles.push(scope.spawn(move || worker_loop(shared_ref, worker_idx)));
        }

        let mut next_sample_secs = 5.0f64;
        let mut next_window_end = window_secs;
        let mut window_index = 0u64;
        let mut last_tier = soak_tier_for_elapsed(0.0, total_secs);
        loop {
            let elapsed = start.elapsed().as_secs_f64();
            if elapsed >= total_secs {
                break;
            }
            while elapsed >= next_window_end {
                let start_secs = window_index as f64 * window_secs;
                flush_latency_window(
                    &shared,
                    window_index,
                    start_secs,
                    next_window_end.min(total_secs),
                    &mut window_summaries,
                );
                window_index += 1;
                next_window_end = (window_index + 1) as f64 * window_secs;
            }
            if elapsed >= next_sample_secs {
                let active = active_sessions(&pool);
                max_active_sessions = max_active_sessions.max(active);
                let s = record_resource_sample(
                    &mut resources,
                    &sampler,
                    start,
                    total_secs,
                    shared.metrics.operations_completed.load(Ordering::Relaxed),
                    shared.metrics.errors.load(Ordering::Relaxed),
                    active,
                );
                rss_peak_bytes = rss_peak_bytes.max(s.rss_bytes);
                next_sample_secs += 5.0;
            }
            let tier = soak_tier_for_elapsed(elapsed, total_secs);
            if tier != last_tier {
                shared.gate.cv.notify_all();
                last_tier = tier;
            }
            let now = start.elapsed().as_secs_f64();
            let nap = (total_secs - now).clamp(0.0, 0.2);
            if nap > 0.0 {
                thread::sleep(Duration::from_secs_f64(nap));
            }
        }

        {
            let mut state = lock_unpoisoned(&shared.gate.state);
            state.stop = true;
            shared.gate.cv.notify_all();
        }
        for handle in handles {
            if handle.join().is_err() {
                shared.metrics.push_error(
                    "worker_thread",
                    "worker_panicked",
                    "soak worker thread panicked",
                );
            }
        }

        let final_elapsed = start.elapsed().as_secs_f64();
        while final_elapsed >= next_window_end {
            let start_secs = window_index as f64 * window_secs;
            flush_latency_window(
                &shared,
                window_index,
                start_secs,
                next_window_end.min(total_secs),
                &mut window_summaries,
            );
            window_index += 1;
            next_window_end = (window_index + 1) as f64 * window_secs;
        }
        flush_latency_window(
            &shared,
            window_index,
            window_index as f64 * window_secs,
            final_elapsed,
            &mut window_summaries,
        );
    });

    let duration_secs_actual = start.elapsed().as_secs_f64();
    let active_sessions_final = active_sessions(&pool);
    max_active_sessions = max_active_sessions.max(active_sessions_final);
    let s_end = record_resource_sample(
        &mut resources,
        &sampler,
        start,
        total_secs,
        shared.metrics.operations_completed.load(Ordering::Relaxed),
        shared.metrics.errors.load(Ordering::Relaxed),
        active_sessions_final,
    );
    let handle_end = resources.handle_y.last().map(|&v| v as u64);
    let rss_end_bytes = s_end.rss_bytes;
    rss_peak_bytes = rss_peak_bytes.max(s_end.rss_bytes);
    // Exact maximum over all initial, periodic and final samples.
    let handle_peak_from_samples = resources
        .handle_y
        .iter()
        .fold(0u64, |acc, &v| acc.max(v as u64));

    // Cleanup: close any leftover ephemeral sessions first, then the 32 base sessions.
    let leftover: Vec<String> = lock_unpoisoned(&shared.metrics.inflight_ephemeral)
        .iter()
        .cloned()
        .collect();
    for esid in leftover {
        let args = session_args(&esid, Vec::new());
        let ok = pool.execute("session_close", &args).is_ok()
            || pool.execute("session_close", &args).is_ok();
        if ok {
            lock_unpoisoned(&shared.metrics.inflight_ephemeral).remove(&esid);
        }
    }
    for i in 0..BASE_WORKERS {
        let sid = format!("soak_w{i}");
        let args = session_args(&sid, Vec::new());
        let _ = pool.execute("session_close", &args);
    }
    let active_after_cleanup = active_sessions(&pool);

    let (tier_work_units, max_concurrent_workers_in_gate) = {
        let state = lock_unpoisoned(&shared.gate.state);
        (state.tier_work_units, state.peak_active_workers)
    };
    let cycles_completed: u64 = tier_work_units.iter().sum();
    let concurrency_tiers_covered: Vec<JsonValue> = SOAK_CONCURRENCY_TIERS
        .iter()
        .enumerate()
        .filter(|(idx, _)| tier_work_units[*idx] > 0)
        .map(|(_, &t)| JsonValue::num_u64(t))
        .collect();

    let handle_supported = handle_start.is_some() || handle_end.is_some();
    let handle_peak_json = if handle_supported {
        JsonValue::num_u64(handle_peak_from_samples)
    } else {
        JsonValue::Null
    };
    let handle_growth_json = match (handle_start, handle_end) {
        (Some(a), Some(b)) => JsonValue::num_i64(b as i64 - a as i64),
        _ => JsonValue::Null,
    };
    let handle_slope_per_hour = if resources.handle_x.len() >= 2 {
        linear_slope(&resources.handle_x, &resources.handle_y) * 3600.0
    } else {
        0.0
    };
    let rss_slope_bytes_per_hour = linear_slope(&resources.rss_x, &resources.rss_y) * 3600.0;

    let non_empty: Vec<&JsonValue> = window_summaries
        .iter()
        .filter(|w| window_num(w, "short_count") > 0.0 || window_num(w, "long_count") > 0.0)
        .collect();
    let have_two = non_empty.len() >= 2;
    let short_p95_first = non_empty
        .first()
        .map_or(0.0, |w| window_num(w, "short_p95_ms"));
    let short_p95_last = non_empty
        .last()
        .map_or(0.0, |w| window_num(w, "short_p95_ms"));
    let short_p99_first = non_empty
        .first()
        .map_or(0.0, |w| window_num(w, "short_p99_ms"));
    let short_p99_last = non_empty
        .last()
        .map_or(0.0, |w| window_num(w, "short_p99_ms"));
    let long_p95_first = non_empty
        .first()
        .map_or(0.0, |w| window_num(w, "long_p95_ms"));
    let long_p95_last = non_empty
        .last()
        .map_or(0.0, |w| window_num(w, "long_p95_ms"));
    let (short_p95_drift_ms, short_p95_drift_ratio) =
        drift_pair(short_p95_first, short_p95_last, have_two);
    let (short_p99_drift_ms, short_p99_drift_ratio) =
        drift_pair(short_p99_first, short_p99_last, have_two);
    let (long_p95_drift_ms, long_p95_drift_ratio) =
        drift_pair(long_p95_first, long_p95_last, have_two);

    let mid_hours: Vec<f64> = non_empty
        .iter()
        .map(|w| (window_num(w, "start_secs") + window_num(w, "end_secs")) * 0.5 / 3600.0)
        .collect();
    let short_p95_series: Vec<f64> = non_empty
        .iter()
        .map(|w| window_num(w, "short_p95_ms"))
        .collect();
    let short_p99_series: Vec<f64> = non_empty
        .iter()
        .map(|w| window_num(w, "short_p99_ms"))
        .collect();
    // `mid_hours` is already expressed in hours, so slope units are ms/hour directly.
    let short_p95_slope_per_hour = linear_slope(&mid_hours, &short_p95_series);
    let short_p99_slope_per_hour = linear_slope(&mid_hours, &short_p99_series);

    let error_details = lock_unpoisoned(&shared.metrics.error_details).clone();
    let peak_in_flight = pool
        .pool_admission_metrics()
        .get("peak_in_flight")
        .and_then(JsonValue::as_u64)
        .unwrap_or(0);

    JsonValue::Object(vec![
        field("schema_version", JsonValue::num_u64(2)),
        field("mode", JsonValue::str("soak")),
        field("evidence_boundary", JsonValue::str(EVIDENCE_BOUNDARY)),
        field("note", JsonValue::str(NOTE)),
        field("seed", JsonValue::num_u64(seed)),
        field("duration_secs_requested", JsonValue::num_u64(soak_secs)),
        field(
            "duration_secs_actual",
            JsonValue::num_f64(duration_secs_actual),
        ),
        field("cycles_completed", JsonValue::num_u64(cycles_completed)),
        field(
            "operations_completed",
            JsonValue::num_u64(shared.metrics.operations_completed.load(Ordering::Relaxed)),
        ),
        field(
            "operations_attempted",
            JsonValue::num_u64(shared.metrics.ops_attempted.load(Ordering::Relaxed)),
        ),
        field(
            "errors",
            JsonValue::num_u64(shared.metrics.errors.load(Ordering::Relaxed)),
        ),
        field("error_details", JsonValue::arr(error_details)),
        field("rss_start_bytes", JsonValue::num_u64(rss_start_bytes)),
        field("rss_end_bytes", JsonValue::num_u64(rss_end_bytes)),
        field("rss_peak_bytes", JsonValue::num_u64(rss_peak_bytes)),
        field(
            "rss_growth_bytes",
            JsonValue::num_i64(rss_end_bytes as i64 - rss_start_bytes as i64),
        ),
        field("rss_samples", JsonValue::arr(resources.samples)),
        field(
            "active_sessions_final",
            JsonValue::num_u64(active_sessions_final),
        ),
        field(
            "max_active_sessions",
            JsonValue::num_u64(max_active_sessions),
        ),
        field(
            "active_sessions_after_cleanup",
            JsonValue::num_u64(active_after_cleanup),
        ),
        field(
            "concurrency_tiers_planned",
            JsonValue::arr(
                SOAK_CONCURRENCY_TIERS
                    .iter()
                    .map(|&t| JsonValue::num_u64(t))
                    .collect(),
            ),
        ),
        field(
            "concurrency_tiers_covered",
            JsonValue::arr(concurrency_tiers_covered),
        ),
        field(
            "max_concurrent_workers_in_gate",
            JsonValue::num_u64(max_concurrent_workers_in_gate as u64),
        ),
        field(
            "pool_admission_peak_in_flight",
            JsonValue::num_u64(peak_in_flight),
        ),
        field(
            "session_tab_cycles_completed",
            JsonValue::num_u64(
                shared
                    .metrics
                    .session_tab_cycles_completed
                    .load(Ordering::Relaxed),
            ),
        ),
        field("handle_supported", JsonValue::Bool(handle_supported)),
        field(
            "handle_start",
            handle_start.map_or(JsonValue::Null, JsonValue::num_u64),
        ),
        field(
            "handle_end",
            handle_end.map_or(JsonValue::Null, JsonValue::num_u64),
        ),
        field("handle_peak", handle_peak_json),
        field("handle_growth", handle_growth_json),
        field(
            "rss_slope_bytes_per_hour",
            JsonValue::num_f64(rss_slope_bytes_per_hour),
        ),
        field(
            "handle_slope_per_hour",
            JsonValue::num_f64(handle_slope_per_hour),
        ),
        field("window_secs", JsonValue::num_f64(window_secs)),
        field("window_summaries", JsonValue::arr(window_summaries)),
        field("short_p95_first_ms", JsonValue::num_f64(short_p95_first)),
        field("short_p95_last_ms", JsonValue::num_f64(short_p95_last)),
        field("short_p95_drift_ms", JsonValue::num_f64(short_p95_drift_ms)),
        field(
            "short_p95_drift_ratio",
            JsonValue::num_f64(short_p95_drift_ratio),
        ),
        field("short_p99_drift_ms", JsonValue::num_f64(short_p99_drift_ms)),
        field(
            "short_p99_drift_ratio",
            JsonValue::num_f64(short_p99_drift_ratio),
        ),
        field("long_p95_drift_ms", JsonValue::num_f64(long_p95_drift_ms)),
        field(
            "long_p95_drift_ratio",
            JsonValue::num_f64(long_p95_drift_ratio),
        ),
        field(
            "short_p95_drift_slope_ms_per_hour",
            JsonValue::num_f64(short_p95_slope_per_hour),
        ),
        field(
            "short_p99_drift_slope_ms_per_hour",
            JsonValue::num_f64(short_p99_slope_per_hour),
        ),
    ])
}
