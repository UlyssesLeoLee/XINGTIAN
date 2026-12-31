use super::caps::MAX_EVENTS_PER_SESSION;
use super::error::PoolError;
use super::value_util::{now_ms, opt_u64, truncate_chars};
use crate::headless_json::{field, JsonValue};
use aiweb_core::browser::BrowserSession;
use aiweb_core::http_client::HttpFetcher;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub(crate) struct TabEntry {
    pub(crate) tab_id: u64,
    pub(crate) session: BrowserSession,
    pub(crate) viewport_width: f32,
    pub(crate) viewport_height: f32,
    pub(crate) label: String,
}

pub(crate) struct EventRecord {
    pub(crate) seq: u64,
    pub(crate) kind: String,
    pub(crate) detail: String,
    pub(crate) url: String,
    pub(crate) tab_id: u64,
    pub(crate) at_ms: u64,
}

/// Per-session event notification primitive with its OWN dedicated mutex.
///
/// Lock-order invariant: the only lock ever acquired while holding `state` is
/// none (`Condvar` releases `state` during `wait_timeout`); `push_session_event`
/// may acquire `state` while the caller holds the `SessionEntry` mutex, so the
/// global lock order is always `SessionEntry -> EventNotifier::state`, NEVER the
/// reverse. Long-poll readers must never hold `state` while locking the session.
pub(crate) struct EventNotifier {
    state: Mutex<EventNotifyState>,
    condvar: Condvar,
}

struct EventNotifyState {
    generation: u64,
    closed: bool,
}

impl EventNotifier {
    pub(crate) fn new() -> Self {
        Self {
            state: Mutex::new(EventNotifyState {
                generation: 0,
                closed: false,
            }),
            condvar: Condvar::new(),
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, EventNotifyState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn notify_event(&self) {
        let mut guard = self.lock_state();
        guard.generation = guard.generation.saturating_add(1);
        self.condvar.notify_all();
    }

    pub(crate) fn close_and_notify(&self) {
        let mut guard = self.lock_state();
        guard.closed = true;
        guard.generation = guard.generation.saturating_add(1);
        self.condvar.notify_all();
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.lock_state().closed
    }

    pub(crate) fn generation(&self) -> u64 {
        self.lock_state().generation
    }

    /// Wait on the dedicated notifier condvar until the generation changes, the
    /// session is closed, or `timeout` elapses (looping on spurious wakeups).
    /// Returns the latest generation with the notifier mutex RELEASED so the
    /// caller can subsequently lock `SessionEntry` without ever holding it.
    pub(crate) fn wait_for_change(&self, observed_gen: u64, timeout: Duration) -> u64 {
        let start = Instant::now();
        let mut guard = self.lock_state();
        while !guard.closed && guard.generation == observed_gen {
            let remaining = timeout.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                break;
            }
            let (next_guard, _) = self
                .condvar
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|e| e.into_inner());
            guard = next_guard;
        }
        let latest = guard.generation;
        drop(guard);
        latest
    }
}

pub(crate) struct SessionEntry {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) tabs: Vec<TabEntry>,
    pub(crate) active_tab: usize,
    pub(crate) next_event_seq: u64,
    pub(crate) events: VecDeque<EventRecord>,
    pub(crate) event_notifier: Arc<EventNotifier>,
    pub(crate) created_order: u64,
    /// Session-level shared cookie jar and connection pool (cloned per tab fetcher).
    pub(crate) transport: HttpFetcher,
}

impl Drop for SessionEntry {
    fn drop(&mut self) {
        self.event_notifier.close_and_notify();
    }
}

pub(crate) fn push_session_event(entry: &mut SessionEntry, kind: &str, detail: &str, tab_id: u64) {
    let url = entry
        .tabs
        .iter()
        .find(|t| t.tab_id == tab_id)
        .or_else(|| entry.tabs.get(entry.active_tab))
        .map(|t| t.session.current_url().to_string())
        .unwrap_or_default();
    let seq = entry.next_event_seq;
    entry.next_event_seq = entry.next_event_seq.saturating_add(1);
    entry.events.push_back(EventRecord {
        seq,
        kind: kind.to_string(),
        detail: truncate_chars(detail, 200),
        url,
        tab_id,
        at_ms: now_ms(),
    });
    while entry.events.len() > MAX_EVENTS_PER_SESSION {
        entry.events.pop_front();
    }
    entry.event_notifier.notify_event();
}

pub(crate) fn tab_summary_json(tab: &TabEntry, session_id: &str, active: bool) -> JsonValue {
    let s = &tab.session;
    JsonValue::Object(vec![
        field("tab_id", JsonValue::num_u64(tab.tab_id)),
        field("session_id", JsonValue::str(session_id)),
        field("label", JsonValue::str(tab.label.clone())),
        field("url", JsonValue::str(s.current_url())),
        field("title", JsonValue::str(s.title())),
        field("status", JsonValue::num_u64(s.status() as u64)),
        field("active", JsonValue::Bool(active)),
        field("generation", JsonValue::num_u64(s.generation())),
        field("zoom", JsonValue::num_f64(s.zoom() as f64)),
        field("scroll_y", JsonValue::num_f64(s.scroll_y() as f64)),
        field(
            "viewport_width",
            JsonValue::num_f64(tab.viewport_width as f64),
        ),
        field(
            "viewport_height",
            JsonValue::num_f64(tab.viewport_height as f64),
        ),
        field(
            "content_height",
            JsonValue::num_f64(s.layout().content_height as f64),
        ),
        field("back_count", JsonValue::num_u64(s.back_count() as u64)),
        field(
            "forward_count",
            JsonValue::num_u64(s.forward_count() as u64),
        ),
        field("can_go_back", JsonValue::Bool(s.can_go_back())),
        field("can_go_forward", JsonValue::Bool(s.can_go_forward())),
        field("link_count", JsonValue::num_u64(s.link_count() as u64)),
        field(
            "interactive_count",
            JsonValue::num_u64(s.interactive_count() as u64),
        ),
        field("epoch", JsonValue::num_u64(s.epoch())),
        field("owner", JsonValue::str(s.control_label())),
        field("control_label", JsonValue::str(s.control_label())),
    ])
}

pub(crate) fn session_summary_json(entry: &SessionEntry) -> JsonValue {
    let active_idx = entry.active_tab.min(entry.tabs.len().saturating_sub(1));
    let active_tab_id = entry.tabs.get(active_idx).map(|t| t.tab_id).unwrap_or(0);
    let (owner, epoch) = entry
        .tabs
        .get(active_idx)
        .map(|t| (t.session.control_label(), t.session.epoch()))
        .unwrap_or(("AGENT", 0));
    let tabs: Vec<JsonValue> = entry
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| tab_summary_json(t, &entry.id, i == active_idx))
        .collect();
    JsonValue::Object(vec![
        field("session_id", JsonValue::str(&entry.id)),
        field("id", JsonValue::str(&entry.id)),
        field("label", JsonValue::str(&entry.label)),
        field("active_tab_id", JsonValue::num_u64(active_tab_id)),
        field("tab_count", JsonValue::num_u64(tabs.len() as u64)),
        field("tabs", JsonValue::arr(tabs)),
        field(
            "events_count",
            JsonValue::num_u64(entry.events.len() as u64),
        ),
        field("owner", JsonValue::str(owner)),
        field("control_label", JsonValue::str(owner)),
        field("epoch", JsonValue::num_u64(epoch)),
        field("in_memory_only", JsonValue::Bool(true)),
        field(
            "persistence_note",
            JsonValue::str("in-memory only; lost on process restart; NOT durable audit evidence"),
        ),
    ])
}
impl SessionEntry {
    pub(crate) fn resolve_tab_index(&self, args: &JsonValue) -> Result<usize, PoolError> {
        if self.tabs.is_empty() {
            return Err(
                PoolError::new("tab_not_found", "session has no open tabs").with_http_status(404)
            );
        }
        match opt_u64(args, "tab_id")? {
            Some(tid) => self
                .tabs
                .iter()
                .position(|t| t.tab_id == tid)
                .ok_or_else(|| tab_not_found(tid)),
            None => Ok(self.active_tab.min(self.tabs.len() - 1)),
        }
    }
}

pub(crate) struct SessionSlot {
    pub(crate) entry: std::sync::Mutex<SessionEntry>,
    pub(crate) notifier: Arc<EventNotifier>,
}

impl SessionSlot {
    pub(crate) fn new(entry: SessionEntry) -> Self {
        Self {
            notifier: Arc::clone(&entry.event_notifier),
            entry: std::sync::Mutex::new(entry),
        }
    }

    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, SessionEntry> {
        self.entry.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub(crate) fn session_not_found(id: &str) -> PoolError {
    PoolError::new(
        "session_not_found",
        format!("session '{id}' does not exist"),
    )
    .with_http_status(404)
}

pub(crate) fn tab_not_found(tab_id: u64) -> PoolError {
    PoolError::new(
        "tab_not_found",
        format!("tab_id {tab_id} not found in session"),
    )
    .with_http_status(404)
}
