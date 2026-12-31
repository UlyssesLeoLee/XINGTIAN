//! Per-session parallel pool core.
//!
//! Lock discipline (invariants enforced by every module in `headless_pool`):
//! 1. The directory mutex protects ONLY the `HashMap<String, Arc<SessionSlot>>`
//!    and monotonic session counters. It is NEVER held while acquiring a session
//!    mutex, doing network IO, sleeping, running layout/paint, or invoking a plugin.
//! 2. Session operations serialize on their own `SessionSlot` mutex (`entry`).
//!    Operations on different sessions never share a mutex and run truly in parallel
//!    on their caller threads. No worker thread hop or per-call mpsc channel exists.
//! 3. Never hold more than one session lock at once. `batch` never holds an outer
//!    session lock and routes each step through `HeadlessPool::execute` (registry
//!    dispatch), acquiring/releasing session locks per step.
//! 4. All mutex acquisitions use `.lock().unwrap_or_else(|e| e.into_inner())` so a
//!    contained panic can never poison-lock the directory or a session permanently.
//! 5. Every top-level `execute` is wrapped in `catch_unwind`; a panic is contained
//!    and returned as `internal_engine_panic` (HTTP 500).

use super::admission::{self, AdmissionConfig, AdmissionGate, ExecutionContextGuard};
use super::caps::{capabilities_document, MAX_SESSIONS};
use super::error::PoolError;
use super::resource_budget::{last_screenshot_intermediate_peak_bytes, PoolAdmissionMetrics};
use super::session::{
    push_session_event, session_not_found, session_summary_json, EventNotifier, SessionEntry,
    SessionSlot, TabEntry,
};
use super::util::{make_browser_session, opt_str, viewport_dims};
use crate::headless_json::JsonValue;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Metadata descriptor for one registered pool operation plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoolOpDescriptor {
    pub name: &'static str,
    /// One of: `session`, `tab`, `navigation`, `observation`, `element`, `interaction`, `lifecycle`.
    pub category: &'static str,
    /// Pure observation of page/session state without mutating page content,
    /// navigation, scroll/zoom/viewport, ownership, tab set or event log.
    /// Note: `snapshot` is marked `read_only = true` because it never mutates page
    /// or navigation state (it only refreshes internal snapshot-ref bookkeeping),
    /// whereas `screenshot` appends an event record and is marked `read_only = false`.
    pub read_only: bool,
    pub summary: &'static str,
}

/// Operation plugin contract. Implementations must never assume exclusive access
/// to the whole pool and must respect `HeadlessPool` lock discipline.
pub trait PoolOperationPlugin: Send + Sync {
    fn descriptor(&self) -> PoolOpDescriptor;
    fn execute(&self, pool: &HeadlessPool, args: &JsonValue) -> Result<JsonValue, PoolError>;
}

pub(crate) struct Directory {
    pub(crate) sessions: HashMap<String, Arc<SessionSlot>>,
    pub(crate) next_session_num: u64,
    pub(crate) next_session_order: u64,
}

pub(crate) struct PoolInner {
    pub(crate) directory: Mutex<Directory>,
    pub(crate) next_tab_id: AtomicU64,
    pub(crate) ops: Vec<Arc<dyn PoolOperationPlugin>>,
    pub(crate) op_index: HashMap<&'static str, usize>,
    pub(crate) admission: AdmissionGate,
}

/// Cloneable handle to the per-session parallel session pool.
#[derive(Clone)]
pub struct HeadlessPool {
    pub(crate) inner: Arc<PoolInner>,
}

impl HeadlessPool {
    /// Build a pool from an explicit ordered plugin list (public composition root
    /// for embedders/tests supplying custom `PoolOperationPlugin` implementations;
    /// `HeadlessPool::new()` registers all built-in plugins in canonical order).
    pub fn from_plugins(plugin_list: Vec<Arc<dyn PoolOperationPlugin>>) -> Self {
        let mut ops: Vec<Arc<dyn PoolOperationPlugin>> = Vec::with_capacity(plugin_list.len());
        let mut op_index = HashMap::with_capacity(plugin_list.len());
        for plugin in plugin_list {
            let name: &'static str = plugin.descriptor().name;
            op_index.insert(name, ops.len());
            ops.push(plugin);
        }
        Self {
            inner: Arc::new(PoolInner {
                directory: Mutex::new(Directory {
                    sessions: HashMap::new(),
                    next_session_num: 1,
                    next_session_order: 1,
                }),
                next_tab_id: AtomicU64::new(1),
                ops,
                op_index,
                admission: AdmissionGate::new(AdmissionConfig::default()),
            }),
        }
    }

    /// Builder-style override of global admission permit count, queue bounds and
    /// default soft command/queue timeouts. Does not change `HeadlessPool::new()`.
    pub fn with_admission_config(self, config: AdmissionConfig) -> Self {
        self.inner.admission.configure(config);
        self
    }

    pub fn admission_config(&self) -> AdmissionConfig {
        self.inner.admission.config_snapshot()
    }

    /// Typed pool-level resource/admission metrics snapshot for perf harnesses.
    pub fn pool_admission_snapshot(&self) -> PoolAdmissionMetrics {
        // Lock directory ONLY to clone slot handles (never hold directory lock
        // while acquiring a session mutex), then lock one session at a time.
        let slots: Vec<Arc<SessionSlot>> = {
            let dir = self.lock_dir();
            dir.sessions.values().cloned().collect()
        };
        let session_count = slots.len();
        let mut tab_count = 0usize;
        for slot in &slots {
            tab_count += slot.lock().tabs.len();
        }
        let cfg = self.inner.admission.config_snapshot();
        self.inner
            .admission
            .ledger()
            .snapshot(session_count, tab_count, &cfg)
    }

    /// JSON view of pool-level admission/resource metrics (no new canonical op).
    pub fn pool_admission_metrics(&self) -> JsonValue {
        self.pool_admission_snapshot().to_json()
    }

    /// Peak intermediate pixel-buffer bytes allocated by the most recent
    /// `screenshot` on the calling thread (bounded strip rasterization hook).
    pub fn last_screenshot_intermediate_peak_bytes(&self) -> u64 {
        last_screenshot_intermediate_peak_bytes()
    }

    pub fn execute(&self, op: &str, args: &JsonValue) -> Result<JsonValue, PoolError> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.execute_caught(op, args)
        }))
        .unwrap_or_else(|_| {
            Err(PoolError::new(
                "internal_engine_panic",
                format!("operation '{op}' panicked internally and was contained"),
            )
            .with_http_status(500))
        })
    }

    /// Dispatch without an outer `catch_unwind` wrapper (already protected by `execute`).
    /// Every top-level operation acquires one admission permit (RAII-released on
    /// return or panic unwind) and runs a soft command deadline. Nested calls on
    /// the same thread (e.g. `batch` steps) reuse the outer permit so a batch with
    /// `max_in_flight = 1` never deadlocks waiting on its own permit.
    pub(crate) fn execute_caught(
        &self,
        op: &str,
        args: &JsonValue,
    ) -> Result<JsonValue, PoolError> {
        if !args.is_object() {
            return Err(PoolError::invalid_argument(
                "pool arguments must be a JSON object",
            ));
        }
        let &idx = self.inner.op_index.get(op).ok_or_else(|| {
            PoolError::new(
                "unsupported_operation",
                format!("unknown pool operation '{op}'"),
            )
            .with_http_status(501)
        })?;
        if admission::is_inside_admitted_execution() {
            return self.inner.ops[idx].execute(self, args);
        }

        let cfg = self.inner.admission.config_snapshot();
        let timeout_ms = args
            .get("command_timeout_ms")
            .or_else(|| args.get("timeout_ms"))
            .and_then(JsonValue::as_u64)
            .filter(|v| *v > 0)
            .unwrap_or(cfg.command_timeout_ms)
            .clamp(1, admission::MAX_CONFIG_TIMEOUT_MS);
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let session_key = args
            .get("session_id")
            .and_then(JsonValue::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("default");
        let tenant = args
            .get("tenant")
            .and_then(JsonValue::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("default");
        let weight = args
            .get("tenant_weight")
            .or_else(|| args.get("weight"))
            .and_then(JsonValue::as_u64)
            .unwrap_or(1)
            .clamp(1, 64) as u32;

        let _permit = self
            .inner
            .admission
            .acquire(session_key, tenant, weight, deadline)?;
        let _ctx = ExecutionContextGuard::enter(deadline);
        let result = self.inner.ops[idx].execute(self, args);
        match result {
            Ok(_value) if Instant::now() > deadline => {
                self.inner.admission.ledger().record_execution_timeout();
                self.inner.admission.ledger().record_completed(true);
                Err(admission::command_timeout_error(format!(
                    "operation '{op}' exceeded soft command deadline of {timeout_ms}ms (execution completed on caller thread after budget; result discarded, thread not hard-killed)"
                )))
            }
            other => {
                if matches!(&other, Err(e) if e.code == "command_timeout") {
                    self.inner.admission.ledger().record_execution_timeout();
                }
                self.inner
                    .admission
                    .ledger()
                    .record_completed(other.is_err());
                other
            }
        }
    }

    pub fn capabilities(&self) -> JsonValue {
        capabilities_document()
    }

    /// Descriptors of all operation plugins registered on this pool, in canonical order.
    pub fn operation_plugins(&self) -> Vec<PoolOpDescriptor> {
        self.inner.ops.iter().map(|p| p.descriptor()).collect()
    }

    pub(crate) fn lock_dir(&self) -> MutexGuard<'_, Directory> {
        self.inner
            .directory
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn alloc_tab_id(&self) -> u64 {
        self.inner.next_tab_id.fetch_add(1, Ordering::SeqCst).max(1)
    }

    pub(crate) fn lookup_slot(&self, id: &str) -> Option<Arc<SessionSlot>> {
        let dir = self.lock_dir();
        dir.sessions.get(id).cloned()
    }

    /// Resolve target session slot, auto-creating `"default"` when requested and absent.
    /// Never holds the directory lock after returning; the returned `Arc<SessionSlot>`
    /// keeps the session state alive even if a concurrent `session_close` removes it.
    pub(crate) fn resolve_session_slot(
        &self,
        args: &JsonValue,
        auto_create_default: bool,
    ) -> Result<(String, Arc<SessionSlot>), PoolError> {
        let explicit = opt_str(args, "session_id")?
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(id) = explicit {
            return self
                .lookup_slot(id)
                .map(|slot| (id.to_string(), slot))
                .ok_or_else(|| session_not_found(id));
        }
        if let Some(slot) = self.lookup_slot("default") {
            return Ok(("default".to_string(), slot));
        }
        if !auto_create_default {
            return Err(session_not_found("default"));
        }
        match self.create_session_slot(
            Some("default".to_string()),
            Some("Default session".to_string()),
            &JsonValue::Object(Vec::new()),
        ) {
            Ok((id, slot, _)) => Ok((id, slot)),
            Err(e) if e.code == "session_already_exists" => self
                .lookup_slot("default")
                .map(|slot| ("default".to_string(), slot))
                .ok_or_else(|| session_not_found("default")),
            Err(e) => Err(e),
        }
    }

    pub(crate) fn with_session<T>(
        &self,
        args: &JsonValue,
        f: impl FnOnce(&mut SessionEntry) -> Result<T, PoolError>,
    ) -> Result<T, PoolError> {
        let (_sid, slot) = self.resolve_session_slot(args, true)?;
        let mut guard = slot.lock();
        f(&mut guard)
    }

    /// Create a new session slot with an optional custom or autogenerated `s<N>` id.
    /// Network `initial_url` fetch runs OUTSIDE the directory lock; capacity and
    /// uniqueness are re-checked atomically under the directory lock immediately
    /// before insertion so concurrent creators never exceed `MAX_SESSIONS` or
    /// mint duplicate ids, and failed fetches insert nothing.
    pub(crate) fn create_session_slot(
        &self,
        explicit_id: Option<String>,
        label: Option<String>,
        args: &JsonValue,
    ) -> Result<(String, Arc<SessionSlot>, JsonValue), PoolError> {
        if let Some(custom) = &explicit_id {
            if self.lookup_slot(custom).is_some() {
                return Err(already_exists_error(custom));
            }
        }
        // Early capacity pre-check (re-checked atomically below before insert).
        {
            let dir = self.lock_dir();
            if dir.sessions.len() >= MAX_SESSIONS {
                return Err(capacity_exceeded_error());
            }
        }

        let (vw, vh) = viewport_dims(
            args,
            super::caps::DEFAULT_VIEWPORT_WIDTH,
            super::caps::DEFAULT_VIEWPORT_HEIGHT,
        )?;
        let initial_url = opt_str(args, "initial_url")?
            .filter(|u| !u.trim().is_empty())
            .or(opt_str(args, "url")?.filter(|u| !u.trim().is_empty()));
        let tab_label = opt_str(args, "tab_label")?.map(str::to_string);
        // Build BrowserSession before inserting anything into the map so a failed
        // initial navigation never leaves a half-initialized session behind.
        // One transport context per session (shared across its tabs, never across sessions).
        let transport = aiweb_core::http_client::HttpFetcher::default();
        let session = make_browser_session(vw, vh, initial_url, &transport)?;

        let mut dir = self.lock_dir();
        if dir.sessions.len() >= MAX_SESSIONS {
            return Err(capacity_exceeded_error());
        }
        let id = match explicit_id {
            Some(custom) => {
                if dir.sessions.contains_key(&custom) {
                    return Err(already_exists_error(&custom));
                }
                custom
            }
            None => loop {
                let candidate = format!("s{}", dir.next_session_num);
                dir.next_session_num = dir.next_session_num.saturating_add(1);
                if !dir.sessions.contains_key(&candidate) {
                    break candidate;
                }
            },
        };
        let tab_id = self.alloc_tab_id();
        let created_order = dir.next_session_order;
        dir.next_session_order = dir.next_session_order.saturating_add(1);
        let session_label = label.unwrap_or_else(|| format!("Session {id}"));
        let mut entry = SessionEntry {
            id: id.clone(),
            label: session_label,
            tabs: vec![TabEntry {
                tab_id,
                session,
                viewport_width: vw,
                viewport_height: vh,
                label: tab_label.unwrap_or_else(|| format!("Tab {tab_id}")),
            }],
            active_tab: 0,
            next_event_seq: 1,
            events: std::collections::VecDeque::new(),
            event_notifier: Arc::new(EventNotifier::new()),
            created_order,
            transport,
        };
        push_session_event(
            &mut entry,
            "session_create",
            &format!("created session {id}"),
            tab_id,
        );
        push_session_event(&mut entry, "tab_new", "initial tab created", tab_id);
        let summary = session_summary_json(&entry);
        let slot = Arc::new(SessionSlot::new(entry));
        dir.sessions.insert(id.clone(), Arc::clone(&slot));
        drop(dir);
        Ok((id, slot, summary))
    }
}

pub(crate) fn already_exists_error(id: &str) -> PoolError {
    PoolError::new(
        "session_already_exists",
        format!("session '{id}' already exists"),
    )
    .with_http_status(409)
}

pub(crate) fn capacity_exceeded_error() -> PoolError {
    PoolError::new(
        "capacity_exceeded",
        format!("maximum of {MAX_SESSIONS} concurrent sessions reached"),
    )
}
