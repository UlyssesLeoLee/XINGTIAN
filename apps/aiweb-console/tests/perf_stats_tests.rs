use std::time::{Duration, Instant};

use aiweb_console::contract::sha256_hex;
use aiweb_console::headless_json::{parse_json, JsonValue};
use aiweb_console::perf_stats::{
    bootstrap_mean_diff_ci95, linear_slope, paired_diff_stats, percentile, relative_change_ratio,
    sample_handle_count, sample_process, soak_latency_window_secs, soak_tier_for_elapsed,
    summarize, ProcessSampler, ReservoirSampler, SeededRng, EVIDENCE_BOUNDARY,
    SOAK_CONCURRENCY_TIERS, TASK_SET_CANONICAL_DEFINITION, TASK_SET_SHA256,
};

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

#[test]
fn percentile_1_to_100_known_values_and_unsorted_input() {
    let mut v: Vec<f64> = (1..=100).map(f64::from).collect();
    // Reverse input to prove percentile sorts internally rather than trusting order.
    v.reverse();
    assert!((percentile(&v, 50.0) - 50.5).abs() < 1e-12);
    assert!((percentile(&v, 95.0) - 95.05).abs() < 1e-9);
    assert!((percentile(&v, 99.0) - 99.01).abs() < 1e-9);
}

#[test]
fn percentile_odd_and_even_sample_medians() {
    assert_eq!(percentile(&[30.0, 10.0, 20.0], 50.0), 20.0);
    assert_eq!(percentile(&[40.0, 10.0, 30.0, 20.0], 50.0), 25.0);
}

#[test]
fn percentile_zero_hundred_and_clamped_bounds() {
    let v = [10.0, 20.0, 30.0, 40.0];
    assert_eq!(percentile(&v, 0.0), 10.0);
    assert_eq!(percentile(&v, 100.0), 40.0);
    assert_eq!(percentile(&v, -5.0), 10.0);
    assert_eq!(percentile(&v, 150.0), 40.0);
}

#[test]
fn percentile_empty_and_single_sample_defined() {
    assert_eq!(percentile(&[], 50.0), 0.0);
    assert_eq!(percentile(&[], 95.0), 0.0);
    assert_eq!(percentile(&[42.25], 95.0), 42.25);
}

#[test]
fn summarize_min_max_mean_count_exact() {
    let v: Vec<f64> = (1..=10).map(f64::from).collect();
    let s = summarize(&v);
    assert_eq!(s.count, 10);
    assert_eq!(s.min, 1.0);
    assert_eq!(s.max, 10.0);
    assert_eq!(s.mean, 5.5);
    assert_eq!(s.p50, 5.5);
}

#[test]
fn summarize_sample_stddev_hand_calculated() {
    // Mean 4, squared deviations sum = 8, sample variance = 8/(3-1) = 4 -> stddev = 2.
    let s = summarize(&[2.0, 4.0, 6.0]);
    assert_eq!(s.stddev, 2.0);
    // Mean 3, squared deviations sum = 10 -> sample variance 2.5.
    let s2 = summarize(&[1.0, 2.0, 3.0, 4.0, 5.0]);
    assert!(approx(s2.stddev * s2.stddev, 2.5));
}

#[test]
fn summarize_single_and_empty_samples() {
    let one = summarize(&[7.5]);
    assert_eq!(one.count, 1);
    assert_eq!(one.min, 7.5);
    assert_eq!(one.max, 7.5);
    assert_eq!(one.mean, 7.5);
    assert_eq!(one.stddev, 0.0);
    assert_eq!(one.p50, 7.5);
    assert_eq!(one.p95, 7.5);
    assert_eq!(one.p99, 7.5);

    let empty = summarize(&[]);
    assert_eq!(empty.count, 0);
    assert_eq!(empty.min, 0.0);
    assert_eq!(empty.max, 0.0);
    assert_eq!(empty.mean, 0.0);
    assert_eq!(empty.stddev, 0.0);
    assert_eq!(empty.p50, 0.0);
    assert_eq!(empty.p95, 0.0);
    assert_eq!(empty.p99, 0.0);
}

#[test]
fn prng_same_seed_identical_and_different_seed_differs() {
    let mut a = SeededRng::new(20261231);
    let mut b = SeededRng::new(20261231);
    let mut c = SeededRng::new(20261232);
    let seq_a: Vec<u64> = (0..64).map(|_| a.next_u64()).collect();
    let seq_b: Vec<u64> = (0..64).map(|_| b.next_u64()).collect();
    let seq_c: Vec<u64> = (0..64).map(|_| c.next_u64()).collect();
    assert_eq!(seq_a, seq_b);
    assert_ne!(seq_a, seq_c);
}

#[test]
fn prng_gen_range_usize_bounds_and_upper_one() {
    let mut rng = SeededRng::new(99);
    for _ in 0..10_000 {
        let x = rng.gen_range_usize(7);
        assert!(x < 7);
    }
    assert_eq!(rng.gen_range_usize(1), 0);
}

#[test]
fn prng_shuffle_preserves_permutation_and_is_deterministic() {
    let original: Vec<usize> = (0..200).collect();
    let mut a = original.clone();
    let mut b = original.clone();
    SeededRng::new(777).shuffle(&mut a);
    SeededRng::new(777).shuffle(&mut b);
    assert_eq!(a, b);
    let mut sorted = a.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, original);
    let mut rng = SeededRng::new(5);
    let idx = rng.shuffled_indices(50);
    let mut sorted_idx = idx.clone();
    sorted_idx.sort_unstable();
    assert_eq!(sorted_idx, (0..50).collect::<Vec<usize>>());
}

#[test]
fn paired_diff_stats_mean_stddev_and_ci_symmetry() {
    let a = [1.0, 2.0, 3.0, 4.0];
    let b = [3.0, 5.0, 7.0, 9.0];
    // diffs = [2,3,4,5], mean 3.5, sample var = 5/3.
    let st = paired_diff_stats(&a, &b);
    assert_eq!(st.count, 4);
    assert!(approx(st.mean_diff, 3.5));
    assert!(approx(st.stddev_diff * st.stddev_diff, 5.0 / 3.0));
    assert!(approx(st.std_error, st.stddev_diff / 2.0));
    assert!(st.ci95_high > st.ci95_low);
    assert!(approx(st.ci95_high + st.ci95_low, 2.0 * st.mean_diff));
    // df=3 -> t=3.182446
    let expected_half = 3.182_446 * st.std_error;
    assert!(approx(st.ci95_high - st.mean_diff, expected_half));
}

#[test]
fn paired_diff_sign_reversal_and_empty_single_cases() {
    let a = [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0];
    let b = [12.0, 19.0, 34.0, 39.0, 53.0, 58.0, 72.0, 77.0];
    let ab = paired_diff_stats(&a, &b);
    let ba = paired_diff_stats(&b, &a);
    assert!(approx(ab.mean_diff, -ba.mean_diff));
    assert!(approx(ab.ci95_low, -ba.ci95_high));
    assert!(approx(ab.ci95_high, -ba.ci95_low));

    let empty = paired_diff_stats(&[], &[]);
    assert_eq!(empty.count, 0);
    assert_eq!(empty.mean_diff, 0.0);
    assert_eq!(empty.ci95_low, 0.0);
    assert_eq!(empty.ci95_high, 0.0);

    let single = paired_diff_stats(&[5.0], &[8.0]);
    assert_eq!(single.mean_diff, 3.0);
    assert_eq!(single.stddev_diff, 0.0);
    assert_eq!(single.ci95_low, 3.0);
    assert_eq!(single.ci95_high, 3.0);
}

#[test]
fn paired_ci_width_nonnegative_and_grows_with_spread() {
    let control = [10.0; 20];
    let identical_shift = [12.0; 20];
    let zero_var = paired_diff_stats(&control, &identical_shift);
    assert_eq!(zero_var.ci95_high - zero_var.ci95_low, 0.0);
    assert_eq!(zero_var.mean_diff, 2.0);

    let noisy: Vec<f64> = (0..20)
        .map(|i| if i % 2 == 0 { 12.0 } else { -4.0 })
        .collect();
    let spread = paired_diff_stats(&control, &noisy);
    assert!(spread.ci95_high - spread.ci95_low >= 0.0);
    assert!(spread.ci95_high - spread.ci95_low > zero_var.ci95_high - zero_var.ci95_low);
}

#[test]
fn bootstrap_ci_deterministic_and_constant_shift_exact() {
    let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    let b: Vec<f64> = a.iter().map(|x| x + 5.0).collect();
    let (lo1, hi1) = bootstrap_mean_diff_ci95(&a, &b, 12345, 2000);
    let (lo2, hi2) = bootstrap_mean_diff_ci95(&a, &b, 12345, 2000);
    assert_eq!((lo1, hi1), (lo2, hi2));
    assert_eq!(lo1, 5.0);
    assert_eq!(hi1, 5.0);
    assert_eq!(bootstrap_mean_diff_ci95(&[], &[], 1, 2000), (0.0, 0.0));
}

#[test]
fn bootstrap_seed_changes_resampling_draws_on_varied_pairs() {
    let a = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
    let b = [1.0, -2.0, 5.0, 0.0, 9.0, -1.0, 4.0, 8.0];
    let r1 = bootstrap_mean_diff_ci95(&a, &b, 11, 500);
    let r2 = bootstrap_mean_diff_ci95(&a, &b, 12, 500);
    assert!(r1.0 <= r1.1);
    assert!(r2.0 <= r2.1);
    // Deterministic replay of same seed still equal.
    assert_eq!(r1, bootstrap_mean_diff_ci95(&a, &b, 11, 500));
}

#[test]
fn canonical_task_set_sha256_matches_preregistration_file() {
    assert_eq!(sha256_hex(TASK_SET_CANONICAL_DEFINITION), TASK_SET_SHA256);
    let raw = include_str!("../../../docs/assessment/p18-local-perf-preregistration.json");
    let parsed = parse_json(raw).expect("preregistration JSON must parse");
    assert_eq!(
        parsed.get("task_set_sha256").and_then(JsonValue::as_str),
        Some(TASK_SET_SHA256)
    );
    assert_eq!(
        parsed
            .get("task_set_canonical_definition")
            .and_then(JsonValue::as_str),
        Some(TASK_SET_CANONICAL_DEFINITION)
    );
    assert_eq!(
        parsed.get("seed").and_then(JsonValue::as_u64),
        Some(20_261_231)
    );
    assert!(
        parsed
            .get("rounds_min")
            .and_then(JsonValue::as_u64)
            .unwrap_or(0)
            >= 5
    );
    assert_eq!(
        parsed.get("evidence_boundary").and_then(JsonValue::as_str),
        Some(EVIDENCE_BOUNDARY)
    );
    assert!(parsed.get("exclusion_rules").is_some());
    assert!(parsed.get("decision_rule").is_some());
    assert_eq!(
        parsed.get("prng_algorithm").and_then(JsonValue::as_str),
        Some("splitmix64")
    );
}

#[test]
fn process_sampler_reports_nonzero_rss_and_monotonic_cpu_time() {
    let s1 = sample_process().expect("first process sample");
    assert!(s1.rss_bytes > 0, "RSS must be positive: {s1:?}");
    assert!(s1.peak_rss_bytes >= s1.rss_bytes);
    let start = Instant::now();
    let mut acc = 0u64;
    while start.elapsed() < Duration::from_millis(15) {
        acc = acc.wrapping_add(1);
    }
    assert!(acc > 0);
    let s2 = sample_process().expect("second process sample");
    assert!(s2.rss_bytes > 0);
    assert!(
        s2.cpu_time_ms >= s1.cpu_time_ms,
        "cpu time must be monotonic"
    );

    let sampler = ProcessSampler::new();
    let s3 = sampler.sample().expect("ProcessSampler::sample");
    assert!(s3.rss_bytes > 0);
    assert!(s3.cpu_time_ms >= s2.cpu_time_ms);
}

#[test]
fn reservoir_sampler_capacity_is_strictly_bounded() {
    let mut r = ReservoirSampler::new(100, 42);
    assert_eq!(r.capacity(), 100);
    assert!(r.is_empty());
    for i in 0..10_000 {
        r.record(i as f64);
    }
    assert_eq!(r.len(), 100);
    assert_eq!(r.samples().len(), 100);
    assert!(r.samples().iter().all(|v| (0.0..10_000.0).contains(v)));
}

#[test]
fn reservoir_sampler_skips_nonfinite_and_zero_capacity_stores_nothing() {
    let mut r = ReservoirSampler::new(8, 7);
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        r.record(v);
    }
    assert!(r.is_empty());
    assert_eq!(r.samples(), &[]);
    r.record(1.5);
    r.record(2.5);
    assert_eq!(r.samples(), &[1.5, 2.5]);

    let mut zero = ReservoirSampler::new(0, 7);
    for i in 0..100 {
        zero.record(i as f64);
    }
    assert_eq!(zero.capacity(), 0);
    assert_eq!(zero.len(), 0);
    assert!(zero.is_empty());
    assert!(zero.samples().is_empty());
}

#[test]
fn reservoir_sampler_same_seed_is_deterministic() {
    let mut a = ReservoirSampler::new(64, 123_456);
    let mut b = ReservoirSampler::new(64, 123_456);
    for i in 0..5_000 {
        let v = (i % 37) as f64;
        a.record(v);
        b.record(v);
    }
    assert_eq!(a.samples(), b.samples());
}

#[test]
fn linear_slope_recovers_linear_trend_and_handles_degenerate_inputs() {
    let xs: Vec<f64> = (0..20).map(|i| i as f64 * 0.25).collect();
    let ys: Vec<f64> = xs.iter().map(|x| 3.0 * x + 7.0).collect();
    assert!((linear_slope(&xs, &ys) - 3.0).abs() < 1e-9);
    let neg = linear_slope(&[0.0, 1.0, 2.0], &[10.0, 5.0, 0.0]);
    assert!((neg + 5.0).abs() < 1e-9);
    assert_eq!(linear_slope(&[], &[]), 0.0);
    assert_eq!(linear_slope(&[1.0], &[2.0]), 0.0);
    assert_eq!(linear_slope(&[1.0, 2.0], &[1.0]), 0.0);
    assert_eq!(linear_slope(&[2.0, 2.0], &[1.0, 5.0]), 0.0);
    assert_eq!(linear_slope(&[0.0, f64::NAN], &[0.0, 1.0]), 0.0);
}

#[test]
fn relative_change_ratio_never_returns_nan_or_inf() {
    assert!((relative_change_ratio(10.0, 12.5) - 1.25).abs() < 1e-12);
    assert!((relative_change_ratio(10.0, 5.0) - 0.5).abs() < 1e-12);
    for (first, last) in [
        (0.0, 0.0),
        (0.0, 10.0),
        (-2.0, 4.0),
        (f64::NAN, 1.0),
        (1.0, f64::NAN),
        (1.0, f64::INFINITY),
        (1e-320, 1e300),
    ] {
        let ratio = relative_change_ratio(first, last);
        assert!(
            ratio.is_finite(),
            "ratio must be finite for ({first}, {last})"
        );
    }
    assert_eq!(relative_change_ratio(0.0, 0.0), 1.0);
    assert_eq!(relative_change_ratio(0.0, 5.0), 1.0);
}

#[test]
fn soak_tier_for_elapsed_rotates_8_16_32_over_7200s() {
    assert_eq!(SOAK_CONCURRENCY_TIERS, [8, 16, 32]);
    assert_eq!(soak_tier_for_elapsed(0.0, 7200.0), 8);
    assert_eq!(soak_tier_for_elapsed(1199.9, 7200.0), 8);
    assert_eq!(soak_tier_for_elapsed(1200.0, 7200.0), 16);
    assert_eq!(soak_tier_for_elapsed(2400.0, 7200.0), 32);
    assert_eq!(soak_tier_for_elapsed(3600.0, 7200.0), 8);
    assert_eq!(soak_tier_for_elapsed(4800.0, 7200.0), 16);
    assert_eq!(soak_tier_for_elapsed(6000.0, 7200.0), 32);
    let mut sequence = Vec::new();
    for t in 0..7200 {
        let tier = soak_tier_for_elapsed(f64::from(t), 7200.0);
        assert!([8, 16, 32].contains(&tier));
        if sequence.last().copied() != Some(tier) {
            sequence.push(tier);
        }
    }
    assert_eq!(sequence, vec![8, 16, 32, 8, 16, 32]);
}

#[test]
fn soak_tier_handles_negative_nan_and_short_runs() {
    assert_eq!(soak_tier_for_elapsed(-10.0, 7200.0), 8);
    assert_eq!(soak_tier_for_elapsed(f64::NAN, f64::NAN), 8);
    assert_eq!(soak_tier_for_elapsed(f64::INFINITY, 20.0), 8);
    // Short runs (20s -> 3.333s window) still cover all three tiers.
    let tiers: Vec<u64> = [0.0, 4.0, 8.0]
        .into_iter()
        .map(|t| soak_tier_for_elapsed(t, 20.0))
        .collect();
    assert_eq!(tiers, vec![8, 16, 32]);
}

#[test]
fn soak_latency_window_secs_scales_and_clamps_minimum() {
    assert_eq!(soak_latency_window_secs(7200.0), 120.0);
    assert_eq!(soak_latency_window_secs(20.0), 5.0);
    assert!(soak_latency_window_secs(10.0) >= 5.0);
    assert_eq!(soak_latency_window_secs(f64::NAN), 5.0);
}

#[test]
fn sample_handle_count_is_callable_and_positive_on_windows() {
    let first = sample_handle_count();
    let second = sample_handle_count();
    if cfg!(windows) {
        assert!(first.is_some(), "Windows handle count should be available");
        assert!(first.unwrap_or(0) > 0);
        assert!(second.unwrap_or(0) > 0);
    }
}
