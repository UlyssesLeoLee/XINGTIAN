use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_json::{field, JsonValue};
use aiweb_console::headless_pool::HeadlessPool;
use aiweb_console::perf_stats::{ProcessSampler, SeededRng, EVIDENCE_BOUNDARY};

use crate::fixture::session_args;

const NOTE: &str = "NOT_FORMAL_ST_EVIDENCE";

fn active_sessions(pool: &HeadlessPool) -> u64 {
    pool.execute("session_list", &JsonValue::Object(Vec::new()))
        .ok()
        .and_then(|v| v.get("count").and_then(JsonValue::as_u64))
        .unwrap_or(0)
}

fn record_sample(
    samples: &mut Vec<JsonValue>,
    sampler: &ProcessSampler,
    start: Instant,
    ops_completed: u64,
    errors: u64,
    active: u64,
) -> u64 {
    let s = sampler
        .sample()
        .unwrap_or(aiweb_console::perf_stats::ProcessSample {
            rss_bytes: 0,
            peak_rss_bytes: 0,
            cpu_time_ms: 0,
        });
    samples.push(JsonValue::Object(vec![
        field(
            "elapsed_secs",
            JsonValue::num_f64(start.elapsed().as_secs_f64()),
        ),
        field("rss_bytes", JsonValue::num_u64(s.rss_bytes)),
        field("peak_rss_bytes", JsonValue::num_u64(s.peak_rss_bytes)),
        field("cpu_time_ms", JsonValue::num_u64(s.cpu_time_ms)),
        field("operations_completed", JsonValue::num_u64(ops_completed)),
        field("errors", JsonValue::num_u64(errors)),
        field("active_sessions", JsonValue::num_u64(active)),
    ]));
    s.rss_bytes
}

pub fn run_soak(soak_secs: u64, seed: u64, base_url: &str) -> JsonValue {
    let pool = HeadlessPool::new();
    let sampler = ProcessSampler::new();
    let mut errors = 0u64;
    for i in 0..4 {
        let sid = format!("soak_{i}");
        let args = session_args(
            &sid,
            vec![field(
                "initial_url",
                JsonValue::str(format!("{base_url}/fast")),
            )],
        );
        if pool.execute("session_create", &args).is_err() {
            errors += 1;
        }
    }

    let start = Instant::now();
    let mut rss_samples = Vec::new();
    let rss_start_bytes = record_sample(
        &mut rss_samples,
        &sampler,
        start,
        0,
        errors,
        active_sessions(&pool),
    );
    let mut rss_peak_bytes = rss_start_bytes;
    let mut next_sample_secs = 5.0f64;
    let mut cycles = 0u64;
    let mut ops_completed = 0u64;
    let mut ops_attempted = 0u64;
    let mut error_details = Vec::new();
    let mut ephemeral_seq = 0u64;
    let mut rng = SeededRng::new(seed ^ 0x50A4_C0DE_2026_1231);
    let mut max_active_sessions = active_sessions(&pool);

    while start.elapsed().as_secs_f64() < soak_secs as f64 {
        let slot = (cycles % 4) as usize;
        let sid = format!("soak_{slot}");
        let kind = rng.gen_range_usize(6);
        let mut do_op = |op: &str, args: JsonValue| {
            ops_attempted += 1;
            if let Err(e) = pool.execute(op, &args) {
                if error_details.len() < 16 {
                    error_details.push(JsonValue::Object(vec![
                        field("op", JsonValue::str(op)),
                        field("code", JsonValue::str(e.code)),
                        field("message", JsonValue::str(e.message)),
                    ]));
                }
                errors += 1;
            } else {
                ops_completed += 1;
            }
        };
        match kind {
            0 => {
                do_op(
                    "navigate",
                    session_args(&sid, vec![field("url", JsonValue::str("about:home"))]),
                );
                do_op(
                    "extract",
                    session_args(
                        &sid,
                        vec![
                            field("mode", JsonValue::str("text")),
                            field("max_chars", JsonValue::num_u64(400)),
                        ],
                    ),
                );
            }
            1 => {
                do_op(
                    "navigate",
                    session_args(&sid, vec![field("url", JsonValue::str("about:guide"))]),
                );
                do_op(
                    "snapshot",
                    session_args(
                        &sid,
                        vec![
                            field("scope", JsonValue::str("viewport")),
                            field("max_chars", JsonValue::num_u64(600)),
                        ],
                    ),
                );
            }
            2 => {
                do_op(
                    "navigate",
                    session_args(
                        &sid,
                        vec![field("url", JsonValue::str(format!("{base_url}/fast")))],
                    ),
                );
                do_op(
                    "extract",
                    session_args(
                        &sid,
                        vec![
                            field("mode", JsonValue::str("text")),
                            field("max_chars", JsonValue::num_u64(400)),
                        ],
                    ),
                );
            }
            3 => {
                do_op(
                    "navigate",
                    session_args(
                        &sid,
                        vec![field(
                            "url",
                            JsonValue::str(format!("{base_url}/slow?ms=5")),
                        )],
                    ),
                );
            }
            4 => {
                do_op("session_info", session_args(&sid, Vec::new()));
                do_op("tab_list", session_args(&sid, Vec::new()));
            }
            _ => {
                do_op(
                    "navigate",
                    session_args(&sid, vec![field("url", JsonValue::str("about:styles"))]),
                );
            }
        }
        // Periodic session churn (bounded, always closed immediately) checks lifecycle leaks.
        if cycles.is_multiple_of(25) {
            ephemeral_seq += 1;
            let esid = format!("soak_eph_{ephemeral_seq}");
            do_op(
                "session_create",
                session_args(
                    &esid,
                    vec![field("initial_url", JsonValue::str("about:home"))],
                ),
            );
            do_op("session_close", session_args(&esid, Vec::new()));
        }
        cycles += 1;
        let active_now = if cycles.is_multiple_of(16) {
            let a = active_sessions(&pool);
            max_active_sessions = max_active_sessions.max(a);
            a
        } else {
            4
        };
        if start.elapsed().as_secs_f64() >= next_sample_secs {
            let rss = record_sample(
                &mut rss_samples,
                &sampler,
                start,
                ops_completed,
                errors,
                active_now,
            );
            rss_peak_bytes = rss_peak_bytes.max(rss);
            next_sample_secs += 5.0;
        }
        thread::sleep(Duration::from_millis(2));
    }

    let duration_secs_actual = start.elapsed().as_secs_f64();
    let active_sessions_final = active_sessions(&pool);
    let rss_end_bytes = record_sample(
        &mut rss_samples,
        &sampler,
        start,
        ops_completed,
        errors,
        active_sessions_final,
    );
    rss_peak_bytes = rss_peak_bytes.max(rss_end_bytes);

    for i in 0..4 {
        let _ = pool.execute(
            "session_close",
            &session_args(&format!("soak_{i}"), Vec::new()),
        );
    }
    let active_after_cleanup = active_sessions(&pool);

    JsonValue::Object(vec![
        field("schema_version", JsonValue::num_u64(1)),
        field("mode", JsonValue::str("soak")),
        field("evidence_boundary", JsonValue::str(EVIDENCE_BOUNDARY)),
        field("note", JsonValue::str(NOTE)),
        field("seed", JsonValue::num_u64(seed)),
        field("duration_secs_requested", JsonValue::num_u64(soak_secs)),
        field(
            "duration_secs_actual",
            JsonValue::num_f64(duration_secs_actual),
        ),
        field("cycles_completed", JsonValue::num_u64(cycles)),
        field("operations_completed", JsonValue::num_u64(ops_completed)),
        field("operations_attempted", JsonValue::num_u64(ops_attempted)),
        field("errors", JsonValue::num_u64(errors)),
        field("error_details", JsonValue::arr(error_details)),
        field("rss_start_bytes", JsonValue::num_u64(rss_start_bytes)),
        field("rss_end_bytes", JsonValue::num_u64(rss_end_bytes)),
        field("rss_peak_bytes", JsonValue::num_u64(rss_peak_bytes)),
        field(
            "rss_growth_bytes",
            JsonValue::num_i64(rss_end_bytes as i64 - rss_start_bytes as i64),
        ),
        field("rss_samples", JsonValue::arr(rss_samples)),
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
    ])
}
