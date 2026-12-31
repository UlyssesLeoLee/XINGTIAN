//! Independent pool-level resource ledger and screenshot pixel-buffer budget meter.
//!
//! Deliberately does NOT read OS RSS/PSS/cgroup metrics and never feeds external
//! values into `aiweb_core::resource_limits` (that module's conservative rule
//! requires `rss == pss == cgroup` and is pinned by an official gate mutation).
//! All counters here are pure-`std` atomics maintained by the admission gate and
//! operation wrapper; session/tab counts are read live from the pool directory.

use crate::headless_json::{field, JsonValue};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Documented hard ceiling for peak intermediate pixel-buffer allocation per screenshot.
/// Screenshot rasterization uses bounded horizontal source strips (target chunk <= 4 MiB),
/// so peak intermediate pixel memory stays far below this ceiling.
pub const SCREENSHOT_INTERMEDIATE_BUDGET_BYTES: usize = 16 * 1024 * 1024;
/// Target maximum byte size of one rasterization strip chunk (4 MiB).
pub(crate) const SCREENSHOT_STRIP_TARGET_BYTES: usize = 4 * 1024 * 1024;

thread_local! {
    static LAST_SCREENSHOT_INTERMEDIATE_PEAK: Cell<u64> = const { Cell::new(0) };
}

pub(crate) fn begin_screenshot_intermediate_meter() {
    LAST_SCREENSHOT_INTERMEDIATE_PEAK.with(|c| c.set(0));
}

pub(crate) fn record_screenshot_intermediate_block(bytes: usize) {
    LAST_SCREENSHOT_INTERMEDIATE_PEAK.with(|c| {
        c.set(c.get().max(bytes as u64));
    });
}

/// Peak intermediate pixel-buffer bytes allocated by the most recent screenshot
/// on the calling thread (0 before any screenshot on this thread).
pub fn last_screenshot_intermediate_peak_bytes() -> u64 {
    LAST_SCREENSHOT_INTERMEDIATE_PEAK.with(|c| c.get())
}

/// Typed snapshot of pool admission/resource accounting for perf harnesses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoolAdmissionMetrics {
    pub session_count: u64,
    pub tab_count: u64,
    pub in_flight: u64,
    pub peak_in_flight: u64,
    pub permit_limit: u64,
    pub queued: u64,
    pub peak_queued: u64,
    pub max_pending: u64,
    pub max_per_session_pending: u64,
    pub command_timeout_ms: u64,
    pub queue_timeout_ms: u64,
    pub admitted_total: u64,
    pub completed_total: u64,
    pub completed_error_total: u64,
    pub rejected_total: u64,
    pub rejected_queue_full_total: u64,
    pub rejected_session_pending_total: u64,
    pub queue_timeout_total: u64,
    pub execution_timeout_total: u64,
    pub timeout_total: u64,
}

impl PoolAdmissionMetrics {
    pub fn to_json(&self) -> JsonValue {
        JsonValue::Object(vec![
            field("session_count", JsonValue::num_u64(self.session_count)),
            field("tab_count", JsonValue::num_u64(self.tab_count)),
            field("in_flight", JsonValue::num_u64(self.in_flight)),
            field("peak_in_flight", JsonValue::num_u64(self.peak_in_flight)),
            field("permit_limit", JsonValue::num_u64(self.permit_limit)),
            field("queued", JsonValue::num_u64(self.queued)),
            field("peak_queued", JsonValue::num_u64(self.peak_queued)),
            field("max_pending", JsonValue::num_u64(self.max_pending)),
            field(
                "max_per_session_pending",
                JsonValue::num_u64(self.max_per_session_pending),
            ),
            field(
                "command_timeout_ms",
                JsonValue::num_u64(self.command_timeout_ms),
            ),
            field(
                "queue_timeout_ms",
                JsonValue::num_u64(self.queue_timeout_ms),
            ),
            field("admitted_total", JsonValue::num_u64(self.admitted_total)),
            field("completed_total", JsonValue::num_u64(self.completed_total)),
            field(
                "completed_error_total",
                JsonValue::num_u64(self.completed_error_total),
            ),
            field("rejected_total", JsonValue::num_u64(self.rejected_total)),
            field(
                "rejected_queue_full_total",
                JsonValue::num_u64(self.rejected_queue_full_total),
            ),
            field(
                "rejected_session_pending_total",
                JsonValue::num_u64(self.rejected_session_pending_total),
            ),
            field(
                "queue_timeout_total",
                JsonValue::num_u64(self.queue_timeout_total),
            ),
            field(
                "execution_timeout_total",
                JsonValue::num_u64(self.execution_timeout_total),
            ),
            field("timeout_total", JsonValue::num_u64(self.timeout_total)),
        ])
    }
}

/// Pure-`std` atomic ledger for admission gauges and cumulative event counters.
pub(crate) struct PoolResourceLedger {
    in_flight: AtomicUsize,
    peak_in_flight: AtomicUsize,
    queued: AtomicUsize,
    peak_queued: AtomicUsize,
    admitted_total: AtomicU64,
    completed_total: AtomicU64,
    completed_error_total: AtomicU64,
    rejected_queue_full_total: AtomicU64,
    rejected_session_pending_total: AtomicU64,
    queue_timeout_total: AtomicU64,
    execution_timeout_total: AtomicU64,
}

impl PoolResourceLedger {
    pub(crate) fn new() -> Self {
        Self {
            in_flight: AtomicUsize::new(0),
            peak_in_flight: AtomicUsize::new(0),
            queued: AtomicUsize::new(0),
            peak_queued: AtomicUsize::new(0),
            admitted_total: AtomicU64::new(0),
            completed_total: AtomicU64::new(0),
            completed_error_total: AtomicU64::new(0),
            rejected_queue_full_total: AtomicU64::new(0),
            rejected_session_pending_total: AtomicU64::new(0),
            queue_timeout_total: AtomicU64::new(0),
            execution_timeout_total: AtomicU64::new(0),
        }
    }

    pub(crate) fn set_gauges(&self, in_flight: usize, queued: usize) {
        self.in_flight.store(in_flight, Ordering::Relaxed);
        self.peak_in_flight.fetch_max(in_flight, Ordering::Relaxed);
        self.queued.store(queued, Ordering::Relaxed);
        self.peak_queued.fetch_max(queued, Ordering::Relaxed);
    }

    pub(crate) fn record_admitted(&self) {
        self.admitted_total.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn record_completed(&self, is_error: bool) {
        self.completed_total.fetch_add(1, Ordering::Relaxed);
        if is_error {
            self.completed_error_total.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(crate) fn record_rejected_queue_full(&self) {
        self.rejected_queue_full_total
            .fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn record_rejected_session_pending(&self) {
        self.rejected_session_pending_total
            .fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn record_queue_timeout(&self) {
        self.queue_timeout_total.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn record_execution_timeout(&self) {
        self.execution_timeout_total.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn snapshot(
        &self,
        session_count: usize,
        tab_count: usize,
        config: &super::admission::AdmissionConfig,
    ) -> PoolAdmissionMetrics {
        let queue_timeouts = self.queue_timeout_total.load(Ordering::Relaxed);
        let exec_timeouts = self.execution_timeout_total.load(Ordering::Relaxed);
        let rej_queue = self.rejected_queue_full_total.load(Ordering::Relaxed);
        let rej_session = self.rejected_session_pending_total.load(Ordering::Relaxed);
        PoolAdmissionMetrics {
            session_count: session_count as u64,
            tab_count: tab_count as u64,
            in_flight: self.in_flight.load(Ordering::Relaxed) as u64,
            peak_in_flight: self.peak_in_flight.load(Ordering::Relaxed) as u64,
            permit_limit: config.max_in_flight as u64,
            queued: self.queued.load(Ordering::Relaxed) as u64,
            peak_queued: self.peak_queued.load(Ordering::Relaxed) as u64,
            max_pending: config.max_pending as u64,
            max_per_session_pending: config.max_per_session_pending as u64,
            command_timeout_ms: config.command_timeout_ms,
            queue_timeout_ms: config.queue_timeout_ms,
            admitted_total: self.admitted_total.load(Ordering::Relaxed),
            completed_total: self.completed_total.load(Ordering::Relaxed),
            completed_error_total: self.completed_error_total.load(Ordering::Relaxed),
            rejected_total: rej_queue + rej_session,
            rejected_queue_full_total: rej_queue,
            rejected_session_pending_total: rej_session,
            queue_timeout_total: queue_timeouts,
            execution_timeout_total: exec_timeouts,
            timeout_total: queue_timeouts + exec_timeouts,
        }
    }
}
