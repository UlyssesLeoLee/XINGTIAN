use super::caps::MAX_TABS_PER_SESSION;
use super::error::PoolError;
use super::pool::HeadlessPool;
use super::session::{
    push_session_event, session_not_found, session_summary_json, tab_summary_json,
};
use super::util::{make_browser_session, opt_bool, opt_str, viewport_dims};
use super::value_util::opt_u64;
use crate::headless_json::{field, JsonValue};

impl HeadlessPool {
    pub(crate) fn op_session_create(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let explicit = opt_str(args, "session_id")?
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if let Some(custom) = &explicit {
            if custom.chars().count() > 128 || custom.chars().any(|c| c.is_control()) {
                return Err(PoolError::invalid_argument(
                    "session_id must be <=128 chars and contain no control characters",
                ));
            }
        }
        let label = opt_str(args, "label")?.map(str::to_string);
        let (_id, _slot, summary) = self.create_session_slot(explicit, label, args)?;
        Ok(summary)
    }

    pub(crate) fn op_session_list(&self) -> Result<JsonValue, PoolError> {
        // Snapshot Arc handles under the directory lock only, then lock ONE session
        // at a time to build summaries (never holding two session locks at once).
        let slots: Vec<std::sync::Arc<super::session::SessionSlot>> = {
            let dir = self.lock_dir();
            dir.sessions.values().cloned().collect()
        };
        let mut entries: Vec<(u64, JsonValue)> = Vec::with_capacity(slots.len());
        for slot in slots {
            let entry = slot.lock();
            entries.push((entry.created_order, session_summary_json(&entry)));
        }
        entries.sort_by_key(|(order, _)| *order);
        let list: Vec<JsonValue> = entries.into_iter().map(|(_, v)| v).collect();
        Ok(JsonValue::Object(vec![
            field("count", JsonValue::num_u64(list.len() as u64)),
            field("sessions", JsonValue::arr(list)),
            field("in_memory_only", JsonValue::Bool(true)),
        ]))
    }

    pub(crate) fn op_session_info(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.with_session(args, |entry| Ok(session_summary_json(entry)))
    }

    pub(crate) fn op_session_close(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let (sid, _slot) = self.resolve_session_slot(args, false)?;
        // Remove from directory under directory lock only. In-flight Arc holders
        // finish safely; subsequent lookups fail with session_not_found (404).
        let removed_slot = {
            let mut dir = self.lock_dir();
            dir.sessions
                .remove(&sid)
                .ok_or_else(|| session_not_found(&sid))?
        };
        removed_slot.notifier.close_and_notify();
        let removed = removed_slot.lock();
        Ok(JsonValue::Object(vec![
            field("closed", JsonValue::str(sid.clone())),
            field("closed_session_id", JsonValue::str(removed.id.clone())),
            field(
                "removed_tabs",
                JsonValue::num_u64(removed.tabs.len() as u64),
            ),
        ]))
    }

    pub(crate) fn op_tab_list(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.with_session(args, |entry| {
            let active_idx = entry.active_tab.min(entry.tabs.len().saturating_sub(1));
            let tabs: Vec<JsonValue> = entry
                .tabs
                .iter()
                .enumerate()
                .map(|(i, t)| tab_summary_json(t, &entry.id, i == active_idx))
                .collect();
            let active_tab_id = tabs
                .get(active_idx)
                .and_then(|v| v.get("tab_id"))
                .and_then(JsonValue::as_u64)
                .unwrap_or(0);
            Ok(JsonValue::Object(vec![
                field("session_id", JsonValue::str(&entry.id)),
                field("active_tab_id", JsonValue::num_u64(active_tab_id)),
                field("count", JsonValue::num_u64(tabs.len() as u64)),
                field("tabs", JsonValue::arr(tabs)),
            ]))
        })
    }

    pub(crate) fn op_tab_new(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.with_session(args, |entry| {
            let (default_vw, default_vh) = entry
                .tabs
                .get(entry.active_tab)
                .map(|t| (t.viewport_width, t.viewport_height))
                .unwrap_or((
                    super::caps::DEFAULT_VIEWPORT_WIDTH,
                    super::caps::DEFAULT_VIEWPORT_HEIGHT,
                ));
            let (vw, vh) = viewport_dims(args, default_vw, default_vh)?;
            let initial_url = opt_str(args, "initial_url")?
                .or(opt_str(args, "url")?)
                .map(str::to_string);
            let activate = opt_bool(args, "activate")?.unwrap_or(true);
            // Capacity check and insertion happen atomically under this session lock.
            if entry.tabs.len() >= MAX_TABS_PER_SESSION {
                return Err(PoolError::new(
                    "capacity_exceeded",
                    format!(
                        "session '{}' reached max {MAX_TABS_PER_SESSION} tabs",
                        entry.id
                    ),
                ));
            }
            // Construct the session before mutating the tab vector.
            let browser = make_browser_session(vw, vh, initial_url.as_deref(), &entry.transport)?;
            // Lock-free global monotonic tab id counter: never acquires the directory mutex.
            let tab_id = self.alloc_tab_id();
            let label = opt_str(args, "label")?
                .map(str::to_string)
                .unwrap_or_else(|| format!("Tab {tab_id}"));
            let new_idx = entry.tabs.len();
            entry.tabs.push(super::session::TabEntry {
                tab_id,
                session: browser,
                viewport_width: vw,
                viewport_height: vh,
                label,
            });
            if activate {
                entry.active_tab = new_idx;
            }
            push_session_event(entry, "tab_new", &format!("opened tab {tab_id}"), tab_id);
            Ok(tab_summary_json(
                &entry.tabs[new_idx],
                &entry.id,
                entry.active_tab == new_idx,
            ))
        })
    }

    pub(crate) fn op_tab_select(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        if opt_u64(args, "tab_id")?.is_none() {
            return Err(PoolError::invalid_argument("tab_select requires tab_id"));
        }
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            entry.active_tab = idx;
            let tab_id = entry.tabs[idx].tab_id;
            push_session_event(
                entry,
                "tab_select",
                &format!("selected tab {tab_id}"),
                tab_id,
            );
            Ok(tab_summary_json(&entry.tabs[idx], &entry.id, true))
        })
    }

    pub(crate) fn op_tab_close(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab_count = entry.tabs.len();
            if tab_count == 1 {
                let (vw, vh) = (
                    entry.tabs[idx].viewport_width,
                    entry.tabs[idx].viewport_height,
                );
                // Prepare replacement about:home tab before removing the last tab.
                let browser = make_browser_session(vw, vh, Some("about:home"), &entry.transport)?;
                let new_id = self.alloc_tab_id();
                let closed_tab_id = entry.tabs[idx].tab_id;
                entry.tabs.clear();
                entry.tabs.push(super::session::TabEntry {
                    tab_id: new_id,
                    session: browser,
                    viewport_width: vw,
                    viewport_height: vh,
                    label: format!("Tab {new_id}"),
                });
                entry.active_tab = 0;
                let active_tab_id = entry.tabs[0].tab_id;
                push_session_event(
                    entry,
                    "tab_close",
                    &format!("closed tab {closed_tab_id}"),
                    closed_tab_id,
                );
                Ok(JsonValue::Object(vec![
                    field("closed_tab_id", JsonValue::num_u64(closed_tab_id)),
                    field("active_tab_id", JsonValue::num_u64(active_tab_id)),
                    field(
                        "remaining_tabs",
                        JsonValue::num_u64(entry.tabs.len() as u64),
                    ),
                    field("session_id", JsonValue::str(&entry.id)),
                ]))
            } else {
                let closed_tab_id = entry.tabs[idx].tab_id;
                entry.tabs.remove(idx);
                entry.active_tab = idx.min(entry.tabs.len() - 1);
                let active_tab_id = entry.tabs[entry.active_tab].tab_id;
                push_session_event(
                    entry,
                    "tab_close",
                    &format!("closed tab {closed_tab_id}"),
                    closed_tab_id,
                );
                Ok(JsonValue::Object(vec![
                    field("closed_tab_id", JsonValue::num_u64(closed_tab_id)),
                    field("active_tab_id", JsonValue::num_u64(active_tab_id)),
                    field(
                        "remaining_tabs",
                        JsonValue::num_u64(entry.tabs.len() as u64),
                    ),
                    field("session_id", JsonValue::str(&entry.id)),
                ]))
            }
        })
    }

    pub(crate) fn op_handoff(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let action = opt_str(args, "action")?.unwrap_or("").trim().to_string();
        if !matches!(action.as_str(), "handoff" | "takeover" | "release") {
            return Err(PoolError::invalid_argument(
                "handoff requires action in 'handoff'|'takeover'|'release'",
            ));
        }
        let reason = match opt_str(args, "reason")? {
            Some(r) if !r.trim().is_empty() => r.trim().to_string(),
            _ => "ai_requested_handoff".to_string(),
        };
        self.with_session(args, |entry| {
            let target_indices: Vec<usize> = match opt_u64(args, "tab_id")? {
                Some(_) => vec![entry.resolve_tab_index(args)?],
                None => (0..entry.tabs.len()).collect(),
            };
            let mut any_changed = false;
            let mut tab_states = Vec::with_capacity(target_indices.len());
            for i in target_indices {
                let tab_id = entry.tabs[i].tab_id;
                let session = &mut entry.tabs[i].session;
                let changed = match action.as_str() {
                    "handoff" if !session.owner_is_user() => {
                        session
                            .hand_off(&reason)
                            .map_err(PoolError::from_engine_message)?;
                        true
                    }
                    "takeover" if !session.owner_is_user() => {
                        session
                            .user_takeover()
                            .map_err(PoolError::from_engine_message)?;
                        true
                    }
                    "release" if session.owner_is_user() => {
                        session
                            .user_release()
                            .map_err(PoolError::from_engine_message)?;
                        true
                    }
                    _ => false,
                };
                any_changed = any_changed || changed;
                let control_label = session.control_label();
                tab_states.push(JsonValue::Object(vec![
                    field("tab_id", JsonValue::num_u64(tab_id)),
                    field("owner", JsonValue::str(control_label)),
                    field("control_label", JsonValue::str(control_label)),
                    field("epoch", JsonValue::num_u64(session.epoch())),
                    field("changed", JsonValue::Bool(changed)),
                ]));
            }
            let active_idx = entry.active_tab.min(entry.tabs.len() - 1);
            let active_session = &entry.tabs[active_idx].session;
            let control_label = active_session.control_label();
            let epoch = active_session.epoch();
            let active_tab_id = entry.tabs[active_idx].tab_id;
            push_session_event(
                entry,
                "handoff",
                &format!("handoff action={action}"),
                active_tab_id,
            );
            Ok(JsonValue::Object(vec![
                field("action", JsonValue::str(action)),
                field("owner", JsonValue::str(control_label)),
                field("control_label", JsonValue::str(control_label)),
                field("epoch", JsonValue::num_u64(epoch)),
                field("changed", JsonValue::Bool(any_changed)),
                field("tabs", JsonValue::arr(tab_states)),
            ]))
        })
    }
}
