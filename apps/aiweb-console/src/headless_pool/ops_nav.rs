use super::error::PoolError;
use super::pool::HeadlessPool;
use super::session::{
    push_session_event, session_not_found, tab_summary_json, SessionEntry, TabEntry,
};
use super::util::{ensure_agent_owner, opt_str, with_field};
use super::value_util::opt_u64;
use crate::headless_json::{field, JsonValue};
use aiweb_core::html::collapse_whitespace;
use std::thread;
use std::time::{Duration, Instant};

impl HeadlessPool {
    pub(crate) fn op_navigate(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        if let Some(action) = opt_str(args, "action")?
            .map(str::trim)
            .filter(|a| !a.is_empty())
        {
            return match action {
                "back" => self.op_history(args, "back"),
                "forward" => self.op_history(args, "forward"),
                "reload" => self.op_history(args, "reload"),
                other => Err(PoolError::invalid_argument(format!(
                    "unsupported navigate action '{other}' (expected back|forward|reload)"
                ))),
            };
        }
        let url = opt_str(args, "url")?.map(str::trim).unwrap_or("");
        if url.is_empty() {
            return Err(PoolError::invalid_argument(
                "navigate requires a non-empty 'url'",
            ));
        }
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab = &mut entry.tabs[idx];
            ensure_agent_owner(&tab.session)?;
            tab.session
                .agent_navigate(tab.session.epoch(), url)
                .map_err(PoolError::from_engine_message)?;
            let tab_id = tab.tab_id;
            let mut result = with_field(
                tab_summary_json(tab, &entry.id, idx == entry.active_tab),
                "changed",
                JsonValue::Bool(true),
            );
            let css_warnings = tab.session.external_css_warnings();
            if !css_warnings.is_empty() {
                let items = css_warnings
                    .iter()
                    .map(|w| {
                        JsonValue::Object(vec![
                            field("index", JsonValue::num_u64(w.index as u64)),
                            field("href", JsonValue::str(w.href.clone())),
                            field("url", JsonValue::str(w.url.clone())),
                            field("reason", JsonValue::str(w.reason.clone())),
                        ])
                    })
                    .collect();
                result = with_field(result, "warnings", JsonValue::Array(items));
            }
            push_session_event(entry, "navigate", &format!("navigate {url}"), tab_id);
            Ok(result)
        })
    }

    pub(crate) fn op_history(&self, args: &JsonValue, kind: &str) -> Result<JsonValue, PoolError> {
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab = &mut entry.tabs[idx];
            ensure_agent_owner(&tab.session)?;
            let changed = match kind {
                "back" => tab
                    .session
                    .go_back()
                    .map_err(PoolError::from_engine_message)?,
                "forward" => tab
                    .session
                    .go_forward()
                    .map_err(PoolError::from_engine_message)?,
                "reload" => {
                    tab.session
                        .reload()
                        .map_err(PoolError::from_engine_message)?;
                    true
                }
                _ => return Err(PoolError::invalid_argument("unknown history op")),
            };
            let tab_id = tab.tab_id;
            let result = with_field(
                tab_summary_json(tab, &entry.id, idx == entry.active_tab),
                "changed",
                JsonValue::Bool(changed),
            );
            push_session_event(entry, kind, &format!("{kind} changed={changed}"), tab_id);
            Ok(result)
        })
    }

    pub(crate) fn op_back(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.op_history(args, "back")
    }

    pub(crate) fn op_forward(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.op_history(args, "forward")
    }

    pub(crate) fn op_reload(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.op_history(args, "reload")
    }

    pub(crate) fn op_wait(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let time_ms = opt_u64(args, "time_ms")?.unwrap_or(500).min(10_000);
        let text = opt_str(args, "text")?.map(str::to_string);
        let url_contains = opt_str(args, "url_contains")?.map(str::to_string);
        let (sid, slot) = self.resolve_session_slot(args, true)?;
        let start = Instant::now();
        let timeout_dur = Duration::from_millis(time_ms);

        loop {
            // Hold this session's lock ONLY for the brief condition + URL/title read;
            // release it during sleep so same-session observation and session_list
            // never block on the full wait duration. Other sessions never touch it.
            let (satisfied, url, title) = {
                let entry = slot.lock();
                // Report url/title from the SAME tab selected for condition evaluation
                // (requested tab_id if found, else active tab fallback).
                let tab = select_wait_tab(&entry, args);
                let s = &tab.session;
                let satisfied = if text.is_none() && url_contains.is_none() {
                    start.elapsed() >= timeout_dur
                } else {
                    let text_ok = match &text {
                        Some(t) => collapse_whitespace(&s.doc().text_content(s.doc().body()))
                            .contains(t.as_str()),
                        None => true,
                    };
                    let url_ok = match &url_contains {
                        Some(u) => s.current_url().contains(u.as_str()),
                        None => true,
                    };
                    text_ok && url_ok
                };
                (
                    satisfied,
                    s.current_url().to_string(),
                    s.title().to_string(),
                )
            };
            let elapsed_ms = start.elapsed().as_millis() as u64;
            if satisfied || elapsed_ms >= time_ms {
                return Ok(JsonValue::Object(vec![
                    field("satisfied", JsonValue::Bool(satisfied)),
                    field("waited_ms", JsonValue::num_u64(elapsed_ms)),
                    field("url", JsonValue::str(url)),
                    field("title", JsonValue::str(title)),
                ]));
            }
            // Cooperative soft command deadline: stop sleeping as soon as the
            // admission command budget expires (caller thread released cleanly).
            let cmd_deadline = super::admission::current_command_deadline();
            if let Some(deadline) = cmd_deadline {
                if Instant::now() >= deadline {
                    return Err(PoolError::new(
                        "command_timeout",
                        format!(
                            "wait exceeded soft command deadline after {elapsed_ms}ms (cooperative cancellation, no thread preemption)"
                        ),
                    )
                    .with_http_status(504)
                    .with_retryable(true));
                }
            }
            if self.lookup_slot(&sid).is_none() {
                return Err(session_not_found(&sid));
            }
            let remaining_ms = time_ms.saturating_sub(elapsed_ms);
            let mut sleep_ms = if text.is_none() && url_contains.is_none() {
                remaining_ms.min(50)
            } else {
                remaining_ms.min(100)
            };
            if let Some(deadline) = cmd_deadline {
                let budget_left_ms = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis() as u64;
                sleep_ms = sleep_ms.min(budget_left_ms.max(1));
            }
            thread::sleep(Duration::from_millis(sleep_ms.max(1)));
        }
    }
}

fn select_wait_tab<'a>(entry: &'a SessionEntry, args: &JsonValue) -> &'a TabEntry {
    let active = &entry.tabs[entry.active_tab.min(entry.tabs.len() - 1)];
    match opt_u64(args, "tab_id").ok().flatten() {
        Some(tid) => entry
            .tabs
            .iter()
            .find(|t| t.tab_id == tid)
            .unwrap_or(active),
        None => active,
    }
}
