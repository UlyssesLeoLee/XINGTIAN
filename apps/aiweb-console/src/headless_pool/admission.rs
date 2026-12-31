//! Pure-`std` pool-wide admission gate: counting semaphore (Mutex + Condvar),
//! bounded FIFO/weighted-fair queue and soft command deadlines.
//!
//! This is NOT a global actor/worker or a global execution mutex: a caller thread
//! acquires a counting permit and executes the plugin directly on that thread;
//! the permit is only a small integer token guarded briefly by `Mutex` while
//! entering/leaving the queue. Dropping an `AdmissionPermit` (including during
//! panic unwinding before `catch_unwind` in `HeadlessPool::execute`) returns the
//! token and hands off capacity to queued waiters using Smooth Weighted
//! Round-Robin across `tenant` labels.
//!
//! Reentrancy rule: if a plugin running under an admitted permit calls
//! `HeadlessPool::execute` again on the SAME thread (for example `batch` steps),
//! the inner call reuses the outer permit and deadline and never blocks waiting
//! for a second permit from itself (`is_inside_admitted_execution`).

use super::error::PoolError;
use super::resource_budget::PoolResourceLedger;
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const DEFAULT_MAX_IN_FLIGHT: usize = 16;
pub const DEFAULT_MAX_PENDING: usize = 256;
pub const DEFAULT_MAX_PER_SESSION_PENDING: usize = 128;
pub const DEFAULT_COMMAND_TIMEOUT_MS: u64 = super::caps::COMMAND_TIMEOUT_SECS * 1000;
pub const DEFAULT_QUEUE_TIMEOUT_MS: u64 = DEFAULT_COMMAND_TIMEOUT_MS;
pub const MAX_CONFIG_TIMEOUT_MS: u64 = 3_600_000;

/// Admission and soft-deadline settings for a `HeadlessPool`.
///
/// Defaults: 16 global permits, 256 globally queued requests, 128 pending
/// requests per session, 30s total command budget and 30s queue wait cap.
/// `max_pending == 0` (or `max_per_session_pending == 0`) disables queueing at
/// that scope so an arriving request with no free permit fails fast with 429.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmissionConfig {
    pub max_in_flight: usize,
    pub max_pending: usize,
    pub max_per_session_pending: usize,
    pub command_timeout_ms: u64,
    pub queue_timeout_ms: u64,
}

impl Default for AdmissionConfig {
    fn default() -> Self {
        Self {
            max_in_flight: DEFAULT_MAX_IN_FLIGHT,
            max_pending: DEFAULT_MAX_PENDING,
            max_per_session_pending: DEFAULT_MAX_PER_SESSION_PENDING,
            command_timeout_ms: DEFAULT_COMMAND_TIMEOUT_MS,
            queue_timeout_ms: DEFAULT_QUEUE_TIMEOUT_MS,
        }
    }
}

impl AdmissionConfig {
    pub(crate) fn normalized(mut self) -> Self {
        self.max_in_flight = self.max_in_flight.max(1);
        self.command_timeout_ms = self.command_timeout_ms.clamp(1, MAX_CONFIG_TIMEOUT_MS);
        self.queue_timeout_ms = self.queue_timeout_ms.clamp(1, MAX_CONFIG_TIMEOUT_MS);
        self
    }

    pub fn with_max_in_flight(mut self, value: usize) -> Self {
        self.max_in_flight = value.max(1);
        self
    }

    pub fn with_max_pending(mut self, value: usize) -> Self {
        self.max_pending = value;
        self
    }

    pub fn with_max_per_session_pending(mut self, value: usize) -> Self {
        self.max_per_session_pending = value;
        self
    }

    pub fn with_command_timeout_ms(mut self, value_ms: u64) -> Self {
        self.command_timeout_ms = value_ms.clamp(1, MAX_CONFIG_TIMEOUT_MS);
        self
    }

    pub fn with_queue_timeout_ms(mut self, value_ms: u64) -> Self {
        self.queue_timeout_ms = value_ms.clamp(1, MAX_CONFIG_TIMEOUT_MS);
        self
    }
}

const TICKET_QUEUED: u8 = 0;
const TICKET_GRANTED: u8 = 1;
const TICKET_EXPIRED: u8 = 2;

struct WaiterTicket {
    session_key: String,
    deadline: Instant,
    queue_deadline: Instant,
    state: AtomicU8, // accessed only while holding GateCore.state mutex
}

struct TenantQueue {
    name: String,
    weight: u32,
    current_weight: i64,
    items: VecDeque<Arc<WaiterTicket>>,
}

struct AdmissionState {
    config: AdmissionConfig,
    in_flight: usize,
    queued_count: usize,
    session_pending: HashMap<String, usize>,
    tenants: Vec<TenantQueue>,
}

struct GateCore {
    state: Mutex<AdmissionState>,
    cv: Condvar,
    ledger: PoolResourceLedger,
}

impl GateCore {
    fn lock_state(&self) -> MutexGuard<'_, AdmissionState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Cloneable handle around the shared admission semaphore + queue state.
#[derive(Clone)]
pub(crate) struct AdmissionGate {
    core: Arc<GateCore>,
}

/// RAII permit token. Dropping it always releases capacity and wakes waiters.
pub(crate) struct AdmissionPermit {
    core: Option<Arc<GateCore>>,
}

impl Drop for AdmissionPermit {
    fn drop(&mut self) {
        if let Some(core) = self.core.take() {
            release_core(&core);
        }
    }
}

pub(crate) struct ExecutionContextGuard {
    prev_depth: usize,
    prev_deadline: Option<Instant>,
}

thread_local! {
    static ADMISSION_DEPTH: Cell<usize> = const { Cell::new(0) };
    static ACTIVE_DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub(crate) fn is_inside_admitted_execution() -> bool {
    ADMISSION_DEPTH.with(|d| d.get()) > 0
}

/// Cooperative soft deadline for the currently executing operation on this thread.
pub(crate) fn current_command_deadline() -> Option<Instant> {
    ACTIVE_DEADLINE.with(|d| d.get())
}

impl ExecutionContextGuard {
    pub(crate) fn enter(deadline: Instant) -> Self {
        let prev_depth = ADMISSION_DEPTH.with(|d| {
            let old = d.get();
            d.set(old + 1);
            old
        });
        let prev_deadline = ACTIVE_DEADLINE.with(|d| {
            let old = d.get();
            d.set(Some(match old {
                Some(o) => o.min(deadline),
                None => deadline,
            }));
            old
        });
        Self {
            prev_depth,
            prev_deadline,
        }
    }
}

impl Drop for ExecutionContextGuard {
    fn drop(&mut self) {
        ADMISSION_DEPTH.with(|d| d.set(self.prev_depth));
        ACTIVE_DEADLINE.with(|d| d.set(self.prev_deadline));
    }
}

pub(crate) fn pool_overloaded_error(message: impl Into<String>) -> PoolError {
    PoolError::new("pool_overloaded", message)
        .with_http_status(429)
        .with_retryable(true)
        .with_hint("Admission queue or per-session pending budget is full; retry after in-flight work drains.")
}

pub(crate) fn command_timeout_error(message: impl Into<String>) -> PoolError {
    PoolError::new("command_timeout", message)
        .with_http_status(504)
        .with_retryable(true)
        .with_hint("Soft deadline exceeded: caller-thread execution is never hard-preempted or force-killed.")
}

impl AdmissionGate {
    pub(crate) fn new(config: AdmissionConfig) -> Self {
        Self {
            core: Arc::new(GateCore {
                state: Mutex::new(AdmissionState {
                    config: config.normalized(),
                    in_flight: 0,
                    queued_count: 0,
                    session_pending: HashMap::new(),
                    tenants: Vec::new(),
                }),
                cv: Condvar::new(),
                ledger: PoolResourceLedger::new(),
            }),
        }
    }

    pub(crate) fn ledger(&self) -> &PoolResourceLedger {
        &self.core.ledger
    }

    pub(crate) fn config_snapshot(&self) -> AdmissionConfig {
        self.core.lock_state().config.clone()
    }

    pub(crate) fn configure(&self, config: AdmissionConfig) {
        {
            let mut state = self.core.lock_state();
            state.config = config.normalized();
            dispatch_locked(&self.core, &mut state);
        }
        self.core.cv.notify_all();
    }

    /// Acquire an execution permit. Fast path takes a free permit immediately;
    /// otherwise queues under global/session pending caps and condvar timeouts.
    pub(crate) fn acquire(
        &self,
        session_key: &str,
        tenant: &str,
        weight: u32,
        deadline: Instant,
    ) -> Result<AdmissionPermit, PoolError> {
        let weight = weight.clamp(1, 64);
        let mut state = self.core.lock_state();
        let queue_timeout_ms = state.config.queue_timeout_ms;
        let queue_deadline = deadline.min(
            Instant::now() + Duration::from_millis(queue_timeout_ms.min(MAX_CONFIG_TIMEOUT_MS)),
        );

        if state.in_flight < state.config.max_in_flight && state.queued_count == 0 {
            state.in_flight += 1;
            self.core
                .ledger
                .set_gauges(state.in_flight, state.queued_count);
            self.core.ledger.record_admitted();
            return Ok(AdmissionPermit {
                core: Some(Arc::clone(&self.core)),
            });
        }

        if state.session_pending.get(session_key).copied().unwrap_or(0)
            >= state.config.max_per_session_pending
        {
            self.core.ledger.record_rejected_session_pending();
            return Err(pool_overloaded_error(format!(
                "per-session pending limit ({}) reached for session '{session_key}'",
                state.config.max_per_session_pending
            )));
        }

        if state.queued_count >= state.config.max_pending {
            self.core.ledger.record_rejected_queue_full();
            return Err(pool_overloaded_error(format!(
                "admission queue full (max_pending={})",
                state.config.max_pending
            )));
        }

        if queue_deadline <= Instant::now() {
            self.core.ledger.record_queue_timeout();
            return Err(command_timeout_error(
                "command deadline already exhausted before admission queueing",
            ));
        }

        let ticket = Arc::new(WaiterTicket {
            session_key: session_key.to_string(),
            deadline,
            queue_deadline,
            state: AtomicU8::new(TICKET_QUEUED),
        });
        if let Some(tq) = state.tenants.iter_mut().find(|t| t.name == tenant) {
            tq.weight = weight;
            tq.items.push_back(Arc::clone(&ticket));
        } else {
            state.tenants.push(TenantQueue {
                name: tenant.to_string(),
                weight,
                current_weight: 0,
                items: VecDeque::from([Arc::clone(&ticket)]),
            });
        }
        state.queued_count += 1;
        *state
            .session_pending
            .entry(session_key.to_string())
            .or_insert(0) += 1;
        self.core
            .ledger
            .set_gauges(state.in_flight, state.queued_count);

        loop {
            match ticket.state.load(Ordering::Acquire) {
                TICKET_GRANTED => {
                    // Permit ownership was transferred to us by dispatch_locked
                    // (state.in_flight was incremented there).
                    return Ok(AdmissionPermit {
                        core: Some(Arc::clone(&self.core)),
                    });
                }
                TICKET_EXPIRED => {
                    return Err(command_timeout_error(format!(
                        "admission queue wait exceeded deadline before a permit became available (command budget {}ms, queue timeout {}ms)",
                        state.config.command_timeout_ms, queue_timeout_ms
                    )));
                }
                _ => {}
            }
            let now = Instant::now();
            if now >= ticket.queue_deadline || now >= ticket.deadline {
                remove_ticket_locked(&mut state, &ticket);
                ticket.state.store(TICKET_EXPIRED, Ordering::Release);
                self.core.ledger.record_queue_timeout();
                self.core
                    .ledger
                    .set_gauges(state.in_flight, state.queued_count);
                return Err(command_timeout_error(format!(
                    "admission queue wait exceeded deadline (queue_timeout_ms={queue_timeout_ms})"
                )));
            }
            let remaining = ticket
                .queue_deadline
                .min(ticket.deadline)
                .saturating_duration_since(now);
            let (next_guard, _timeout) = self
                .core
                .cv
                .wait_timeout(state, remaining)
                .unwrap_or_else(|e| e.into_inner());
            state = next_guard;
        }
    }
}

fn dec_session_pending(map: &mut HashMap<String, usize>, key: &str) {
    if let Some(cnt) = map.get_mut(key) {
        *cnt = cnt.saturating_sub(1);
        if *cnt == 0 {
            map.remove(key);
        }
    }
}

fn remove_ticket_locked(state: &mut AdmissionState, ticket: &Arc<WaiterTicket>) {
    for tq in &mut state.tenants {
        if let Some(pos) = tq.items.iter().position(|t| Arc::ptr_eq(t, ticket)) {
            tq.items.remove(pos);
            break;
        }
    }
    dec_session_pending(&mut state.session_pending, &ticket.session_key);
    state.queued_count = state.queued_count.saturating_sub(1);
}

fn release_core(core: &Arc<GateCore>) {
    {
        let mut state = core.lock_state();
        state.in_flight = state.in_flight.saturating_sub(1);
        dispatch_locked(core, &mut state);
    }
    core.cv.notify_all();
}

/// Smooth Weighted Round-Robin dispatch + expired-ticket pruning. Must be called
/// with `state` locked. Keeps `in_flight` incremented for granted tickets so
/// releasing permits hand capacity directly to waiters without a free-permit gap.
fn dispatch_locked(core: &GateCore, state: &mut AdmissionState) {
    let now = Instant::now();
    {
        let AdmissionState {
            tenants,
            session_pending,
            queued_count,
            ..
        } = state;
        for tq in tenants.iter_mut() {
            let mut kept = VecDeque::with_capacity(tq.items.len());
            while let Some(t) = tq.items.pop_front() {
                if now >= t.queue_deadline || now >= t.deadline {
                    t.state.store(TICKET_EXPIRED, Ordering::Release);
                    dec_session_pending(session_pending, &t.session_key);
                    *queued_count = queued_count.saturating_sub(1);
                    core.ledger.record_queue_timeout();
                } else {
                    kept.push_back(t);
                }
            }
            tq.items = kept;
        }
    }

    loop {
        if state.in_flight >= state.config.max_in_flight {
            break;
        }
        let active: Vec<usize> = state
            .tenants
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.items.is_empty())
            .map(|(i, _)| i)
            .collect();
        if active.is_empty() {
            break;
        }
        let total_weight: i64 = active
            .iter()
            .map(|&i| state.tenants[i].weight.max(1) as i64)
            .sum();
        for &i in &active {
            let w = state.tenants[i].weight.max(1) as i64;
            state.tenants[i].current_weight += w;
        }
        let best_idx = active
            .iter()
            .copied()
            .max_by_key(|&i| state.tenants[i].current_weight)
            .unwrap_or(active[0]);
        state.tenants[best_idx].current_weight -= total_weight;
        if let Some(ticket) = state.tenants[best_idx].items.pop_front() {
            ticket.state.store(TICKET_GRANTED, Ordering::Release);
            dec_session_pending(&mut state.session_pending, &ticket.session_key);
            state.queued_count = state.queued_count.saturating_sub(1);
            state.in_flight += 1;
            core.ledger.record_admitted();
        }
    }
    state.tenants.retain(|t| !t.items.is_empty());
    core.ledger.set_gauges(state.in_flight, state.queued_count);
}
