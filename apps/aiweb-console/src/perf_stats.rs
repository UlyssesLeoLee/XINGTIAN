//! Pure-`std` deterministic statistics, PRNG and process resource sampling for
//! local performance harness calibration (P18-06).
//!
//! Conventions (frozen):
//! - Percentiles use linear interpolation on an internally sorted copy with
//!   position `pos = (p / 100) * (n - 1)` where `p` is in `[0, 100]` (clamped).
//!   `percentile(&[], p)` and `summarize(&[])` return `0.0` / all-zero fields
//!   with `count == 0` (empty input is never treated as NaN).
//! - `stddev` and `stddev_diff` are **sample** standard deviations (denominator
//!   `n - 1`); for `n < 2` they are `0.0`.
//! - Paired differences are `d_i = b_i - a_i` (second slice minus first slice).
//!   95% CI uses two-sided Student t quantiles from a table for df 1..=30 and
//!   normal approximation `z = 1.96` for df > 30.
//! - Cross-platform resource sampling is read-only: Linux `/proc/self/status`
//!   and `/proc/self/stat`, Windows `psapi`/`kernel32` FFI.

use std::io;

/// Canonical task-set definition shared by harness output, preregistration and tests.
pub const TASK_SET_CANONICAL_DEFINITION: &str = "{\"version\":1,\"scenarios\":{\"l1_pool_nav_extract\":{\"sessions\":4,\"ops_per_round\":48,\"pattern\":\"16x(navigate about:home|about:guide|about:styles + extract text max_chars=400 + snapshot viewport max_chars=600)\",\"order\":\"seeded_fisher_yates_per_round\"},\"l2_http_mixed\":{\"sessions\":4,\"threads\":4,\"tasks_per_round\":32,\"task\":\"navigate + extract text max_chars=400\",\"endpoints\":{\"fast\":\"/fast\",\"slow\":\"/slow?ms=20\",\"slow_tasks_per_round\":8}},\"l3_long_short_mix\":{\"long_sessions\":4,\"short_sessions\":4,\"long_threads\":4,\"long_ops_per_thread\":4,\"long_op\":\"wait time_ms=100\",\"short_threads\":4,\"short_op\":\"alternate session_info and navigate about:home until long done and >=8 short ops\"},\"session_churn\":{\"cycles_per_round\":16,\"cycle_ops\":[\"session_create(initial_url=about:home)\",\"tab_new(initial_url=about:guide)\",\"tab_close(tab_id)\",\"session_close\"]}}}";

/// Precomputed SHA-256 hex of [`TASK_SET_CANONICAL_DEFINITION`] (verified by tests
/// against `contract::sha256_hex` and the preregistration JSON).
pub const TASK_SET_SHA256: &str =
    "1436b33cf4ea93f6fe0b834fdf4776788ea35dbcfcb236da6c472c0c61c2ea53";

/// Frozen evidence boundary for all local benchmark / calibration outputs.
pub const EVIDENCE_BOUNDARY: &str =
    "LOCAL_ENGINEERING_BENCHMARK_ONLY; NOT_FORMAL_ST_EVIDENCE; NOT_AC03_CHROMIUM_COMPARISON";

/// Deterministic SplitMix64 PRNG (`prng_algorithm = "splitmix64"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeededRng(pub u64);

impl SeededRng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform integer in `0..upper`. Panics if `upper == 0`.
    pub fn gen_range_usize(&mut self, upper: usize) -> usize {
        assert!(upper > 0, "gen_range_usize upper bound must be > 0");
        let bound = upper as u64;
        // Rejection threshold eliminates modulo bias deterministically.
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let r = self.next_u64();
            if r >= threshold {
                return (r % bound) as usize;
            }
        }
    }

    /// In-place Fisher-Yates shuffle using this RNG stream.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.gen_range_usize(i + 1);
            items.swap(i, j);
        }
    }

    /// Deterministic random permutation of `0..len` for run-order randomization.
    pub fn shuffled_indices(&mut self, len: usize) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..len).collect();
        self.shuffle(&mut indices);
        indices
    }
}

/// Percentile (`p` in `[0, 100]`) via linear interpolation on a sorted copy.
/// Returns `0.0` for empty input; single-element input returns that element.
pub fn percentile(samples: &[f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    if samples.len() == 1 {
        return samples[0];
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let p_clamped = p.clamp(0.0, 100.0);
    let pos = (p_clamped / 100.0) * (sorted.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    if lo == hi {
        return sorted[lo];
    }
    let frac = pos - lo as f64;
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}

/// Sample mean, sample stddev (`n - 1`) and linear-interpolated percentiles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SummaryStats {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub stddev: f64,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
}

pub fn summarize(samples: &[f64]) -> SummaryStats {
    if samples.is_empty() {
        return SummaryStats {
            count: 0,
            min: 0.0,
            max: 0.0,
            mean: 0.0,
            stddev: 0.0,
            p50: 0.0,
            p95: 0.0,
            p99: 0.0,
        };
    }
    let count = samples.len();
    let min = samples.iter().copied().fold(f64::INFINITY, f64::min);
    let max = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mean = samples.iter().sum::<f64>() / count as f64;
    let stddev = if count < 2 {
        0.0
    } else {
        let var = samples.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (count - 1) as f64;
        var.sqrt()
    };
    SummaryStats {
        count,
        min,
        max,
        mean,
        stddev,
        p50: percentile(samples, 50.0),
        p95: percentile(samples, 95.0),
        p99: percentile(samples, 99.0),
    }
}

/// Paired difference statistics for `d_i = b_i - a_i` over `n = min(a.len(), b.len())`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairedStats {
    pub count: usize,
    pub mean_diff: f64,
    pub stddev_diff: f64,
    pub std_error: f64,
    pub ci95_low: f64,
    pub ci95_high: f64,
}

fn t_critical_95(df: usize) -> f64 {
    const TABLE: [f64; 30] = [
        12.706_204, 4.302_653, 3.182_446, 2.776_445, 2.570_582, 2.446_912, 2.364_624, 2.306_004,
        2.262_157, 2.228_139, 2.200_985, 2.178_813, 2.160_369, 2.144_787, 2.131_450, 2.119_905,
        2.109_816, 2.100_922, 2.093_024, 2.085_963, 2.079_614, 2.073_873, 2.068_658, 2.063_899,
        2.059_539, 2.055_529, 2.051_831, 2.048_407, 2.045_230, 2.042_272,
    ];
    if df == 0 {
        return 0.0;
    }
    if df <= 30 {
        TABLE[df - 1]
    } else {
        1.96
    }
}

pub fn paired_diff_stats(a: &[f64], b: &[f64]) -> PairedStats {
    let n = a.len().min(b.len());
    if n == 0 {
        return PairedStats {
            count: 0,
            mean_diff: 0.0,
            stddev_diff: 0.0,
            std_error: 0.0,
            ci95_low: 0.0,
            ci95_high: 0.0,
        };
    }
    let diffs: Vec<f64> = (0..n).map(|i| b[i] - a[i]).collect();
    let mean_diff = diffs.iter().sum::<f64>() / n as f64;
    let stddev_diff = if n < 2 {
        0.0
    } else {
        (diffs
            .iter()
            .map(|d| (d - mean_diff) * (d - mean_diff))
            .sum::<f64>()
            / (n - 1) as f64)
            .sqrt()
    };
    let std_error = stddev_diff / (n as f64).sqrt();
    let half_width = t_critical_95(n - 1) * std_error;
    PairedStats {
        count: n,
        mean_diff,
        stddev_diff,
        std_error,
        ci95_low: mean_diff - half_width,
        ci95_high: mean_diff + half_width,
    }
}

/// Paired bootstrap 95% CI for the mean of `b_i - a_i`, resampling pair indices
/// with replacement using `SeededRng(seed)`. Deterministic for fixed arguments.
pub fn bootstrap_mean_diff_ci95(a: &[f64], b: &[f64], seed: u64, iterations: usize) -> (f64, f64) {
    let n = a.len().min(b.len());
    if n == 0 || iterations == 0 {
        return (0.0, 0.0);
    }
    let mut rng = SeededRng::new(seed);
    let mut means = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let mut sum = 0.0;
        for _ in 0..n {
            let idx = rng.gen_range_usize(n);
            sum += b[idx] - a[idx];
        }
        means.push(sum / n as f64);
    }
    (percentile(&means, 2.5), percentile(&means, 97.5))
}

/// Process memory and cumulative CPU time snapshot (read-only OS metrics).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessSample {
    pub rss_bytes: u64,
    pub peak_rss_bytes: u64,
    pub cpu_time_ms: u64,
}

/// Reusable read-only process sampler handle.
#[derive(Debug, Default)]
pub struct ProcessSampler;

impl ProcessSampler {
    pub fn new() -> Self {
        Self
    }

    pub fn sample(&self) -> io::Result<ProcessSample> {
        sample_process()
    }
}

#[cfg(target_os = "linux")]
pub fn sample_process() -> io::Result<ProcessSample> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let mut rss_bytes = 0u64;
    let mut peak_rss_bytes = 0u64;
    for line in status.lines() {
        let val_kb = line
            .strip_prefix("VmRSS:")
            .or_else(|| line.strip_prefix("VmHWM:"))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|tok| tok.parse::<u64>().ok());
        if let Some(kb) = val_kb {
            if line.starts_with("VmRSS:") {
                rss_bytes = kb * 1024;
            } else {
                peak_rss_bytes = kb * 1024;
            }
        }
    }
    let stat = std::fs::read_to_string("/proc/self/stat")?;
    // comm may contain spaces and ')' characters: split after the LAST ')'.
    let close_paren = stat.rfind(')').ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "malformed /proc/self/stat comm field",
        )
    })?;
    let fields: Vec<&str> = stat[close_paren + 1..].split_whitespace().collect();
    // fields[0] is field 3 (state), so utime (field 14) is index 11 and stime index 12.
    let utime: u64 = fields
        .get(11)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing utime in /proc stat"))?;
    let stime: u64 = fields
        .get(12)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing stime in /proc stat"))?;
    // Linux USER_HZ clock tick ABI is 100 Hz on supported architectures.
    let cpu_time_ms = (utime + stime) * 1000 / 100;
    Ok(ProcessSample {
        rss_bytes,
        peak_rss_bytes: peak_rss_bytes.max(rss_bytes),
        cpu_time_ms,
    })
}

#[cfg(windows)]
mod windows_ffi {
    use super::ProcessSample;
    use core::ffi::c_void;
    use std::io;
    use std::mem::{size_of, zeroed};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct FileTime {
        pub dw_low_date_time: u32,
        pub dw_high_date_time: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct ProcessMemoryCounters {
        pub cb: u32,
        pub page_fault_count: u32,
        pub peak_working_set_size: usize,
        pub working_set_size: usize,
        pub quota_peak_paged_pool_usage: usize,
        pub quota_paged_pool_usage: usize,
        pub quota_peak_non_paged_pool_usage: usize,
        pub quota_non_paged_pool_usage: usize,
        pub pagefile_usage: usize,
        pub peak_pagefile_usage: usize,
    }

    #[allow(non_snake_case)]
    #[link(name = "psapi")]
    extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    #[allow(non_snake_case)]
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn GetProcessHandleCount(process: *mut c_void, handle_count: *mut u32) -> i32;
        fn GetProcessTimes(
            process: *mut c_void,
            creation_time: *mut FileTime,
            exit_time: *mut FileTime,
            kernel_time: *mut FileTime,
            user_time: *mut FileTime,
        ) -> i32;
    }

    pub fn sample_handles() -> Option<u64> {
        let mut count = 0u32;
        // SAFETY: GetCurrentProcess returns the current-process pseudo-handle,
        // which must not be closed; `count` is a valid stack out-pointer.
        unsafe {
            let process = GetCurrentProcess();
            if process.is_null() || GetProcessHandleCount(process, &mut count) == 0 {
                None
            } else {
                Some(u64::from(count))
            }
        }
    }

    fn filetime_100ns(ft: FileTime) -> u64 {
        ((ft.dw_high_date_time as u64) << 32) | ft.dw_low_date_time as u64
    }

    pub fn sample_windows() -> io::Result<ProcessSample> {
        // SAFETY: GetCurrentProcess returns the constant pseudo-handle for the
        // current process, valid for the lifetime of the process and never needing
        // CloseHandle. All out-pointers point to stack structs with exact #[repr(C)]
        // layout and initialized size (`cb`) for the Windows SDK contract.
        unsafe {
            let handle = GetCurrentProcess();
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut counters = ProcessMemoryCounters {
                cb: size_of::<ProcessMemoryCounters>() as u32,
                ..zeroed()
            };
            if GetProcessMemoryInfo(
                handle,
                &mut counters,
                size_of::<ProcessMemoryCounters>() as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mut creation = FileTime::default();
            let mut exit = FileTime::default();
            let mut kernel = FileTime::default();
            let mut user = FileTime::default();
            if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) == 0 {
                return Err(io::Error::last_os_error());
            }
            let total_100ns = filetime_100ns(kernel) + filetime_100ns(user);
            Ok(ProcessSample {
                rss_bytes: counters.working_set_size as u64,
                peak_rss_bytes: (counters.peak_working_set_size as u64)
                    .max(counters.working_set_size as u64),
                cpu_time_ms: total_100ns / 10_000,
            })
        }
    }
}

#[cfg(windows)]
pub fn sample_process() -> io::Result<ProcessSample> {
    windows_ffi::sample_windows()
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn sample_process() -> io::Result<ProcessSample> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "process sampling is implemented for Windows and Linux",
    ))
}

/// Read-only OS handle count (open FD count on Linux), `None` when unsupported/failed.
#[cfg(windows)]
pub fn sample_handle_count() -> Option<u64> {
    windows_ffi::sample_handles()
}

#[cfg(target_os = "linux")]
pub fn sample_handle_count() -> Option<u64> {
    std::fs::read_dir("/proc/self/fd")
        .ok()
        .map(|entries| entries.count() as u64)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn sample_handle_count() -> Option<u64> {
    None
}

/// Bounded reservoir sampler (Vitter Algorithm R) using deterministic `SeededRng`.
/// Non-finite values (`NaN`/`inf`) are skipped and do not increment `seen`.
/// Storage never exceeds `capacity` `f64` values; `capacity == 0` stores nothing.
pub struct ReservoirSampler {
    capacity: usize,
    seen: u64,
    values: Vec<f64>,
    rng: SeededRng,
}

impl ReservoirSampler {
    pub fn new(capacity: usize, seed: u64) -> Self {
        Self {
            capacity,
            seen: 0,
            values: Vec::with_capacity(capacity),
            rng: SeededRng::new(seed),
        }
    }

    pub fn record(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        if self.capacity == 0 {
            self.seen = self.seen.saturating_add(1);
            return;
        }
        if self.values.len() < self.capacity {
            self.values.push(value);
            self.seen = self.seen.saturating_add(1);
            return;
        }
        let seen_before = self.seen;
        self.seen = self.seen.saturating_add(1);
        if seen_before == u64::MAX {
            return;
        }
        let j = self.rng.next_u64() % (seen_before + 1);
        if j < self.capacity as u64 {
            self.values[j as usize] = value;
        }
    }

    pub fn samples(&self) -> &[f64] {
        &self.values[..self.values.len().min(self.capacity)]
    }

    pub fn len(&self) -> usize {
        self.values.len().min(self.capacity)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

/// Ordinary least-squares slope `sum((x-x̄)(y-ȳ)) / sum((x-x̄)^2)`.
/// Returns `0.0` for `<2` pairs, unequal lengths, near-zero denominator or non-finite result.
pub fn linear_slope(xs: &[f64], ys: &[f64]) -> f64 {
    if xs.len() < 2 || xs.len() != ys.len() {
        return 0.0;
    }
    let n = xs.len() as f64;
    let mean_x = xs.iter().sum::<f64>() / n;
    let mean_y = ys.iter().sum::<f64>() / n;
    let mut num = 0.0;
    let mut den = 0.0;
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        let dx = x - mean_x;
        num += dx * (y - mean_y);
        den += dx * dx;
    }
    if !num.is_finite() || !den.is_finite() || den.abs() <= 1e-12 {
        return 0.0;
    }
    let slope = num / den;
    if slope.is_finite() {
        slope
    } else {
        0.0
    }
}

/// Ratio `last / first` when `first > 0` and both inputs are finite (else `1.0` if non-finite).
/// Convention for `first <= 0.0`: always returns `1.0` (no meaningful positive-baseline ratio).
pub fn relative_change_ratio(first: f64, last: f64) -> f64 {
    if !first.is_finite() || !last.is_finite() || first <= 0.0 {
        return 1.0;
    }
    let ratio = last / first;
    if ratio.is_finite() {
        ratio
    } else {
        1.0
    }
}

pub const SOAK_CONCURRENCY_TIERS: [u64; 3] = [8, 16, 32];

/// Six equal windows over `total_secs`, cycling `8 -> 16 -> 32` (`window >= 1s`).
pub fn soak_tier_for_elapsed(elapsed_secs: f64, total_secs: f64) -> u64 {
    let total = if total_secs.is_finite() && total_secs > 0.0 {
        total_secs
    } else {
        0.0
    };
    let elapsed = if elapsed_secs.is_finite() && elapsed_secs > 0.0 {
        elapsed_secs
    } else {
        0.0
    };
    let window = (total / 6.0).max(1.0);
    let idx = ((elapsed / window).floor() as u64) % 3;
    SOAK_CONCURRENCY_TIERS[idx as usize]
}

/// Latency-summary window length: `total / 60` clamped to at least 5 seconds.
pub fn soak_latency_window_secs(total_secs: f64) -> f64 {
    let total = if total_secs.is_finite() && total_secs > 0.0 {
        total_secs
    } else {
        0.0
    };
    (total / 60.0).max(5.0)
}
