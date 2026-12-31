use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_json::{field, JsonValue};
use aiweb_console::headless_pool::{AdmissionConfig, HeadlessPool};
use aiweb_console::perf_stats::{summarize, ProcessSampler, SeededRng, SummaryStats};

use crate::fixture::session_args;

const ABOUT_PAGES: [&str; 3] = ["about:home", "about:guide", "about:styles"];

pub const SCENARIO_NAMES: [&str; 4] = [
    "l1_pool_nav_extract",
    "l2_http_mixed",
    "l3_long_short_mix",
    "session_churn",
];

pub fn summary_json(s: SummaryStats) -> JsonValue {
    JsonValue::Object(vec![
        field("count", JsonValue::num_u64(s.count as u64)),
        field("min", JsonValue::num_f64(s.min)),
        field("max", JsonValue::num_f64(s.max)),
        field("mean", JsonValue::num_f64(s.mean)),
        field("stddev", JsonValue::num_f64(s.stddev)),
        field("p50", JsonValue::num_f64(s.p50)),
        field("p95", JsonValue::num_f64(s.p95)),
        field("p99", JsonValue::num_f64(s.p99)),
    ])
}

pub fn floats_json(v: &[f64]) -> JsonValue {
    JsonValue::arr(v.iter().map(|x| JsonValue::num_f64(*x)).collect())
}

struct RoundSamples {
    wall_ms: f64,
    latencies: Vec<f64>,
    errors: u64,
}

pub struct ScenarioContext<'a> {
    pub base_url: &'a str,
    pub rounds: usize,
    pub seed: u64,
    pub admission_permits: usize,
}

fn pool_with_permits(admission_permits: usize) -> HeadlessPool {
    HeadlessPool::new()
        .with_admission_config(AdmissionConfig::default().with_max_in_flight(admission_permits))
}

fn exec_timed(pool: &HeadlessPool, op: &str, args: &JsonValue) -> (f64, bool) {
    let t = Instant::now();
    let res = pool.execute(op, args);
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    (ms, res.is_ok())
}

fn active_session_count(pool: &HeadlessPool) -> u64 {
    pool.execute("session_list", &JsonValue::Object(Vec::new()))
        .ok()
        .and_then(|v| v.get("count").and_then(JsonValue::as_u64))
        .unwrap_or(0)
}

struct ScenarioMeta<'a> {
    name: &'a str,
    rounds: usize,
    seed: u64,
    admission_permits: usize,
    task_set_sha256: &'a str,
    latency_scope: &'a str,
}

struct ResourceSummary {
    rss_start: u64,
    rss_end: u64,
    rss_peak: u64,
    cpu_start_ms: u64,
    cpu_end_ms: u64,
    active_final: u64,
}

fn build_scenario_json(
    meta: ScenarioMeta<'_>,
    rounds_data: &[RoundSamples],
    res: ResourceSummary,
    extra: Vec<(String, JsonValue)>,
) -> JsonValue {
    let ScenarioMeta {
        name,
        rounds,
        seed,
        admission_permits,
        task_set_sha256,
        latency_scope,
    } = meta;
    let ResourceSummary {
        rss_start,
        rss_end,
        rss_peak,
        cpu_start_ms,
        cpu_end_ms,
        active_final,
    } = res;
    let walls: Vec<f64> = rounds_data.iter().map(|r| r.wall_ms).collect();
    let wall_sum = summarize(&walls);
    let all_lat: Vec<f64> = rounds_data
        .iter()
        .flat_map(|r| r.latencies.iter().copied())
        .collect();
    let lat_sum = summarize(&all_lat);
    let total_wall_ms: f64 = walls.iter().sum();
    let errors: u64 = rounds_data.iter().map(|r| r.errors).sum();
    let mut entries = vec![
        field("scenario", JsonValue::str(name)),
        field("rounds", JsonValue::num_u64(rounds as u64)),
        field("seed", JsonValue::num_u64(seed)),
        field(
            "admission_permits",
            JsonValue::num_u64(admission_permits as u64),
        ),
        field("task_set_sha256", JsonValue::str(task_set_sha256)),
        field("latency_scope", JsonValue::str(latency_scope)),
        field("wall_ms", floats_json(&walls)),
        field("wall_ms_summary", summary_json(wall_sum)),
        field("wall_ms_p50", JsonValue::num_f64(wall_sum.p50)),
        field("wall_ms_p95", JsonValue::num_f64(wall_sum.p95)),
        field("wall_ms_p99", JsonValue::num_f64(wall_sum.p99)),
        field("latency_ms", floats_json(&all_lat)),
        field("latency_ms_summary", summary_json(lat_sum)),
        field("latency_ms_p50", JsonValue::num_f64(lat_sum.p50)),
        field("latency_ms_p95", JsonValue::num_f64(lat_sum.p95)),
        field("latency_ms_p99", JsonValue::num_f64(lat_sum.p99)),
        field(
            "throughput_ops_per_sec",
            JsonValue::num_f64(all_lat.len() as f64 / (total_wall_ms.max(0.001) / 1000.0)),
        ),
        field("tasks_attempted", JsonValue::num_u64(all_lat.len() as u64)),
        field("errors", JsonValue::num_u64(errors)),
        field("excluded_samples", JsonValue::num_u64(0)),
        field("rss_start_bytes", JsonValue::num_u64(rss_start)),
        field("rss_end_bytes", JsonValue::num_u64(rss_end)),
        field("rss_peak_bytes", JsonValue::num_u64(rss_peak)),
        field(
            "rss_growth_bytes",
            JsonValue::num_i64(rss_end as i64 - rss_start as i64),
        ),
        field("cpu_time_ms_start", JsonValue::num_u64(cpu_start_ms)),
        field("cpu_time_ms_end", JsonValue::num_u64(cpu_end_ms)),
        field("active_sessions_final", JsonValue::num_u64(active_final)),
    ];
    entries.extend(extra);
    JsonValue::Object(entries)
}

fn resource_bounds() -> (u64, u64) {
    let s = ProcessSampler::new()
        .sample()
        .unwrap_or(aiweb_console::perf_stats::ProcessSample {
            rss_bytes: 0,
            peak_rss_bytes: 0,
            cpu_time_ms: 0,
        });
    (s.rss_bytes, s.cpu_time_ms)
}

fn run_l1(ctx: &ScenarioContext, task_set_sha256: &str) -> JsonValue {
    let pool = pool_with_permits(ctx.admission_permits);
    let mut setup_errors = 0u64;
    for i in 0..4 {
        let sid = format!("l1_{i}");
        let args = session_args(
            &sid,
            vec![field("initial_url", JsonValue::str("about:home"))],
        );
        if pool.execute("session_create", &args).is_err() {
            setup_errors += 1;
        }
    }
    let (rss_start, cpu_start) = resource_bounds();
    let sampler = ProcessSampler::new();
    let mut rounds_data = Vec::new();
    let mut rss_peak = rss_start;
    for r in 0..ctx.rounds {
        let mut tasks: Vec<(&str, JsonValue)> = Vec::with_capacity(48);
        for j in 0..16 {
            let sid = format!("l1_{}", j % 4);
            let url = ABOUT_PAGES[j % ABOUT_PAGES.len()];
            tasks.push((
                "navigate",
                session_args(&sid, vec![field("url", JsonValue::str(url))]),
            ));
            tasks.push((
                "extract",
                session_args(
                    &sid,
                    vec![
                        field("mode", JsonValue::str("text")),
                        field("max_chars", JsonValue::num_u64(400)),
                    ],
                ),
            ));
            tasks.push((
                "snapshot",
                session_args(
                    &sid,
                    vec![
                        field("scope", JsonValue::str("viewport")),
                        field("max_chars", JsonValue::num_u64(600)),
                    ],
                ),
            ));
        }
        let mut rng = SeededRng::new(ctx.seed.wrapping_add(r as u64).wrapping_mul(0x9E37_79B9));
        rng.shuffle(&mut tasks);
        let t0 = Instant::now();
        let mut latencies = Vec::with_capacity(tasks.len());
        let mut errors = 0u64;
        for (op, args) in &tasks {
            let (ms, ok) = exec_timed(&pool, op, args);
            latencies.push(ms);
            if !ok {
                errors += 1;
            }
        }
        let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Ok(s) = sampler.sample() {
            rss_peak = rss_peak.max(s.rss_bytes);
        }
        rounds_data.push(RoundSamples {
            wall_ms,
            latencies,
            errors,
        });
    }
    let (rss_end, cpu_end) = resource_bounds();
    rss_peak = rss_peak.max(rss_end);
    for i in 0..4 {
        let _ = pool.execute(
            "session_close",
            &session_args(&format!("l1_{i}"), Vec::new()),
        );
    }
    let active_final = active_session_count(&pool);
    let mut out = build_scenario_json(
        ScenarioMeta {
            name: "l1_pool_nav_extract",
            rounds: ctx.rounds,
            seed: ctx.seed,
            admission_permits: ctx.admission_permits,
            task_set_sha256,
            latency_scope: "all_pool_ops (about: pages, zero external network)",
        },
        &rounds_data,
        ResourceSummary {
            rss_start,
            rss_end,
            rss_peak,
            cpu_start_ms: cpu_start,
            cpu_end_ms: cpu_end,
            active_final,
        },
        vec![field("setup_errors", JsonValue::num_u64(setup_errors))],
    );
    if let JsonValue::Object(entries) = &mut out {
        if setup_errors > 0 {
            entries.push(field("setup_errors_recorded", JsonValue::Bool(true)));
        }
    }
    out
}

#[derive(Clone, Debug)]
enum L2Task {
    Fast,
    Slow,
}

fn run_l2(ctx: &ScenarioContext, task_set_sha256: &str) -> JsonValue {
    let pool = pool_with_permits(ctx.admission_permits);
    let mut setup_errors = 0u64;
    for i in 0..4 {
        let sid = format!("l2_{i}");
        let args = session_args(
            &sid,
            vec![field(
                "initial_url",
                JsonValue::str(format!("{}/fast", ctx.base_url)),
            )],
        );
        if pool.execute("session_create", &args).is_err() {
            setup_errors += 1;
        }
    }
    let (rss_start, cpu_start) = resource_bounds();
    let sampler = ProcessSampler::new();
    let mut rounds_data = Vec::new();
    let mut rss_peak = rss_start;
    for r in 0..ctx.rounds {
        let mut tasks = Vec::with_capacity(32);
        for idx in 0..32 {
            tasks.push(if idx < 8 { L2Task::Slow } else { L2Task::Fast });
        }
        let mut rng = SeededRng::new(ctx.seed.wrapping_add(r as u64).wrapping_mul(0x85EB_CA6B));
        rng.shuffle(&mut tasks);
        let t0 = Instant::now();
        let mut handles = Vec::new();
        for tid in 0..4 {
            let p = pool.clone();
            let b = ctx.base_url.to_string();
            let slice = tasks[tid * 8..(tid + 1) * 8].to_vec();
            handles.push(thread::spawn(move || {
                let sid = format!("l2_{tid}");
                let mut lat = Vec::with_capacity(16);
                let mut errs = 0u64;
                for task in slice {
                    let url = match task {
                        L2Task::Fast => format!("{b}/fast"),
                        L2Task::Slow => format!("{b}/slow?ms=20"),
                    };
                    let (ms1, ok1) = exec_timed(
                        &p,
                        "navigate",
                        &session_args(&sid, vec![field("url", JsonValue::str(url))]),
                    );
                    let (ms2, ok2) = exec_timed(
                        &p,
                        "extract",
                        &session_args(
                            &sid,
                            vec![
                                field("mode", JsonValue::str("text")),
                                field("max_chars", JsonValue::num_u64(400)),
                            ],
                        ),
                    );
                    lat.push(ms1);
                    lat.push(ms2);
                    if !ok1 {
                        errs += 1;
                    }
                    if !ok2 {
                        errs += 1;
                    }
                }
                (lat, errs)
            }));
        }
        let mut latencies = Vec::new();
        let mut errors = 0u64;
        for h in handles {
            match h.join() {
                Ok((mut l, e)) => {
                    latencies.append(&mut l);
                    errors += e;
                }
                Err(_) => errors += 1,
            }
        }
        let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Ok(s) = sampler.sample() {
            rss_peak = rss_peak.max(s.rss_bytes);
        }
        rounds_data.push(RoundSamples {
            wall_ms,
            latencies,
            errors,
        });
    }
    let (rss_end, cpu_end) = resource_bounds();
    rss_peak = rss_peak.max(rss_end);
    for i in 0..4 {
        let _ = pool.execute(
            "session_close",
            &session_args(&format!("l2_{i}"), Vec::new()),
        );
    }
    let active_final = active_session_count(&pool);
    build_scenario_json(
        ScenarioMeta {
            name: "l2_http_mixed",
            rounds: ctx.rounds,
            seed: ctx.seed,
            admission_permits: ctx.admission_permits,
            task_set_sha256,
            latency_scope: "all_pool_ops (loopback /fast and /slow?ms=20 navigate+extract)",
        },
        &rounds_data,
        ResourceSummary {
            rss_start,
            rss_end,
            rss_peak,
            cpu_start_ms: cpu_start,
            cpu_end_ms: cpu_end,
            active_final,
        },
        vec![
            field("setup_errors", JsonValue::num_u64(setup_errors)),
            field("loopback_only", JsonValue::Bool(true)),
        ],
    )
}

fn run_l3_round(pool: &HeadlessPool, seed: u64) -> (f64, Vec<f64>, Vec<f64>, u64, u64, u64) {
    const LONG_THREADS: usize = 4;
    const LONG_OPS_PER_THREAD: usize = 4;
    const SHORT_THREADS: usize = 4;
    let barrier = Arc::new(Barrier::new(LONG_THREADS + SHORT_THREADS + 1));
    // Tracks long worker THREADS still running (each thread decrements once at exit).
    let remaining_long = Arc::new(AtomicUsize::new(LONG_THREADS));
    let long_done = Arc::new(AtomicBool::new(false));

    let mut long_handles = Vec::new();
    for lt in 0..LONG_THREADS {
        let p = pool.clone();
        let b = barrier.clone();
        let rem = remaining_long.clone();
        let done = long_done.clone();
        long_handles.push(thread::spawn(move || {
            let sid = format!("l3_long_{lt}");
            b.wait();
            let mut lats = Vec::with_capacity(LONG_OPS_PER_THREAD);
            let mut errs = 0u64;
            for _ in 0..LONG_OPS_PER_THREAD {
                let (ms, ok) = exec_timed(
                    &p,
                    "wait",
                    &session_args(&sid, vec![field("time_ms", JsonValue::num_u64(100))]),
                );
                lats.push(ms);
                if !ok {
                    errs += 1;
                }
            }
            if rem.fetch_sub(1, Ordering::SeqCst) == 1 {
                done.store(true, Ordering::SeqCst);
            }
            let ok_count = LONG_OPS_PER_THREAD as u64 - errs.min(LONG_OPS_PER_THREAD as u64);
            (lats, errs, ok_count)
        }));
    }

    let mut short_handles = Vec::new();
    for st in 0..SHORT_THREADS {
        let p = pool.clone();
        let b = barrier.clone();
        let done = long_done.clone();
        let mut rng = SeededRng::new(seed.wrapping_add(st as u64).wrapping_mul(0xC2B2_AE35));
        let first_is_info = rng.gen_range_usize(2) == 0;
        short_handles.push(thread::spawn(move || {
            let sid = format!("l3_short_{st}");
            b.wait();
            let loop_start = Instant::now();
            let mut lats = Vec::new();
            let mut errs = 0u64;
            let mut idx = 0usize;
            loop {
                let is_info = (idx + usize::from(first_is_info)).is_multiple_of(2);
                let (op, args) = if is_info {
                    ("session_info", session_args(&sid, Vec::new()))
                } else {
                    (
                        "navigate",
                        session_args(&sid, vec![field("url", JsonValue::str("about:home"))]),
                    )
                };
                let (ms, ok) = exec_timed(&p, op, &args);
                lats.push(ms);
                if !ok {
                    errs += 1;
                }
                idx += 1;
                if done.load(Ordering::SeqCst) && idx >= 8 {
                    break;
                }
                if loop_start.elapsed() > Duration::from_secs(30) {
                    // Safety guard against runaway loops; recorded honestly as an error.
                    errs += 1;
                    break;
                }
            }
            (lats, errs, idx as u64)
        }));
    }

    let t0 = Instant::now();
    barrier.wait();
    let mut long_lats = Vec::new();
    let mut short_lats = Vec::new();
    let mut errors = 0u64;
    let mut completed_long = 0u64;
    for h in long_handles {
        match h.join() {
            Ok((mut l, e, c)) => {
                long_lats.append(&mut l);
                errors += e;
                completed_long += c;
            }
            Err(_) => errors += 1,
        }
    }
    let long_wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let mut short_completed = 0u64;
    for h in short_handles {
        match h.join() {
            Ok((mut l, e, c)) => {
                short_completed += c;
                short_lats.append(&mut l);
                errors += e;
            }
            Err(_) => errors += 1,
        }
    }
    // Keep raw arrays for L3: short latencies are primary `latency_ms`, long latencies
    // are reported separately in `long_latency_ms` via per-round aggregation below.
    let _ = long_wall_ms;
    let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
    (
        wall_ms,
        short_lats,
        long_lats,
        errors,
        completed_long,
        short_completed,
    )
}

fn run_l3(ctx: &ScenarioContext, task_set_sha256: &str) -> JsonValue {
    let pool = pool_with_permits(ctx.admission_permits);
    let mut setup_errors = 0u64;
    for i in 0..4 {
        for prefix in ["l3_long_", "l3_short_"] {
            let sid = format!("{prefix}{i}");
            let args = session_args(
                &sid,
                vec![field("initial_url", JsonValue::str("about:home"))],
            );
            if pool.execute("session_create", &args).is_err() {
                setup_errors += 1;
            }
        }
    }
    let (rss_start, cpu_start) = resource_bounds();
    let sampler = ProcessSampler::new();
    let mut rounds_data = Vec::new();
    let mut rss_peak = rss_start;
    let mut long_samples_flat = Vec::new();
    let mut total_planned_long = 0u64;
    let mut total_completed_long = 0u64;
    let mut total_short_completed = 0u64;
    let mut long_walls_total_ms = 0.0;
    for r in 0..ctx.rounds {
        let rseed = ctx.seed.wrapping_add(r as u64).wrapping_mul(0xD1B5_4A32);
        let (wall_ms, short_lats, long_lats, errors, completed_long, sc) =
            run_l3_round(&pool, rseed);
        let planned_long = 16u64;
        long_samples_flat.extend_from_slice(&long_lats);
        total_planned_long += planned_long;
        total_completed_long += completed_long;
        total_short_completed += sc;
        long_walls_total_ms += wall_ms;
        rounds_data.push(RoundSamples {
            wall_ms,
            latencies: short_lats,
            errors,
        });
        if let Ok(s) = sampler.sample() {
            rss_peak = rss_peak.max(s.rss_bytes);
        }
    }
    let (rss_end, cpu_end) = resource_bounds();
    rss_peak = rss_peak.max(rss_end);
    for i in 0..4 {
        for prefix in ["l3_long_", "l3_short_"] {
            let _ = pool.execute(
                "session_close",
                &session_args(&format!("{prefix}{i}"), Vec::new()),
            );
        }
    }
    let active_final = active_session_count(&pool);
    let mut short_all = Vec::new();
    for rd in &rounds_data {
        short_all.extend_from_slice(&rd.latencies);
    }
    let short_s = summarize(&short_all);
    let long_s = summarize(&long_samples_flat);
    let long_ratio = if total_planned_long > 0 {
        total_completed_long as f64 / total_planned_long as f64
    } else {
        0.0
    };
    let short_to_long = if total_completed_long > 0 {
        total_short_completed as f64 / total_completed_long as f64
    } else {
        0.0
    };
    let long_tp = total_completed_long as f64 / (long_walls_total_ms.max(0.001) / 1000.0);
    build_scenario_json(
        ScenarioMeta {
            name: "l3_long_short_mix",
            rounds: ctx.rounds,
            seed: ctx.seed,
            admission_permits: ctx.admission_permits,
            task_set_sha256,
            latency_scope:
                "short_task_ops (session_info + navigate about:home during concurrent long waits)",
        },
        &rounds_data,
        ResourceSummary {
            rss_start,
            rss_end,
            rss_peak,
            cpu_start_ms: cpu_start,
            cpu_end_ms: cpu_end,
            active_final,
        },
        vec![
            field("setup_errors", JsonValue::num_u64(setup_errors)),
            field("mixed_short_p50_ms", JsonValue::num_f64(short_s.p50)),
            field("mixed_short_p95_ms", JsonValue::num_f64(short_s.p95)),
            field("mixed_short_p99_ms", JsonValue::num_f64(short_s.p99)),
            field("long_latency_ms", floats_json(&long_samples_flat)),
            field("long_latency_ms_summary", summary_json(long_s)),
            field(
                "mixed_long_throughput_ops_per_sec",
                JsonValue::num_f64(long_tp),
            ),
            field(
                "mixed_long_completion_ratio",
                JsonValue::num_f64(long_ratio),
            ),
            field(
                "mixed_short_to_long_completed_ratio",
                JsonValue::num_f64(short_to_long),
            ),
            field(
                "mixed_short_completed",
                JsonValue::num_u64(total_short_completed),
            ),
            field(
                "mixed_long_completed",
                JsonValue::num_u64(total_completed_long),
            ),
            field("mixed_long_planned", JsonValue::num_u64(total_planned_long)),
        ],
    )
}

fn run_churn(ctx: &ScenarioContext, task_set_sha256: &str) -> JsonValue {
    let pool = pool_with_permits(ctx.admission_permits);
    let (rss_start, cpu_start) = resource_bounds();
    let sampler = ProcessSampler::new();
    let mut rounds_data = Vec::new();
    let mut rss_peak = rss_start;
    let mut max_active_seen = 0u64;
    for r in 0..ctx.rounds {
        let t0 = Instant::now();
        let mut latencies = Vec::with_capacity(64);
        let mut errors = 0u64;
        for c in 0..16 {
            let sid = format!("churn_{r}_{c}");
            let (ms1, ok1) = exec_timed(
                &pool,
                "session_create",
                &session_args(
                    &sid,
                    vec![field("initial_url", JsonValue::str("about:home"))],
                ),
            );
            let t_tab = Instant::now();
            let tab_new_res = pool.execute(
                "tab_new",
                &session_args(
                    &sid,
                    vec![field("initial_url", JsonValue::str("about:guide"))],
                ),
            );
            let ms2 = t_tab.elapsed().as_secs_f64() * 1000.0;
            let ok2 = tab_new_res.is_ok();
            let close_tab_args = match &tab_new_res {
                Ok(v) => match v.get("tab_id").and_then(JsonValue::as_u64) {
                    Some(id) => session_args(&sid, vec![field("tab_id", JsonValue::num_u64(id))]),
                    None => session_args(&sid, Vec::new()),
                },
                Err(_) => session_args(&sid, Vec::new()),
            };
            let (ms3, ok3) = exec_timed(&pool, "tab_close", &close_tab_args);
            let (ms4, ok4) = exec_timed(&pool, "session_close", &session_args(&sid, Vec::new()));
            latencies.extend_from_slice(&[ms1, ms2, ms3, ms4]);
            errors += u64::from(!ok1) + u64::from(!ok2) + u64::from(!ok3) + u64::from(!ok4);
            if c % 4 == 0 {
                max_active_seen = max_active_seen.max(active_session_count(&pool));
            }
        }
        let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if let Ok(s) = sampler.sample() {
            rss_peak = rss_peak.max(s.rss_bytes);
        }
        rounds_data.push(RoundSamples {
            wall_ms,
            latencies,
            errors,
        });
    }
    let (rss_end, cpu_end) = resource_bounds();
    rss_peak = rss_peak.max(rss_end);
    let active_final = active_session_count(&pool);
    build_scenario_json(
        ScenarioMeta {
            name: "session_churn",
            rounds: ctx.rounds,
            seed: ctx.seed,
            admission_permits: ctx.admission_permits,
            task_set_sha256,
            latency_scope: "all_pool_ops in session/tab create-close cycles (64 ops/round)",
        },
        &rounds_data,
        ResourceSummary {
            rss_start,
            rss_end,
            rss_peak,
            cpu_start_ms: cpu_start,
            cpu_end_ms: cpu_end,
            active_final,
        },
        vec![
            field(
                "max_active_sessions_observed",
                JsonValue::num_u64(max_active_seen),
            ),
            field("cycles_per_round", JsonValue::num_u64(16)),
        ],
    )
}

pub fn run_named_scenario(
    name: &str,
    base_url: &str,
    rounds: usize,
    seed: u64,
    task_set_sha256: &str,
    admission_permits: usize,
) -> JsonValue {
    let ctx = ScenarioContext {
        base_url,
        rounds,
        seed,
        admission_permits: admission_permits.max(1),
    };
    match name {
        "l1_pool_nav_extract" => run_l1(&ctx, task_set_sha256),
        "l2_http_mixed" => run_l2(&ctx, task_set_sha256),
        "l3_long_short_mix" => run_l3(&ctx, task_set_sha256),
        "session_churn" => run_churn(&ctx, task_set_sha256),
        other => panic!("unknown scenario '{other}'"),
    }
}
