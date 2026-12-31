//! P19-03 bounded session state export/restore (`export_session_state` / `import_session_state`).
//!
//! Security and honesty boundary:
//! - Exported JSON contains ONLY tab URLs, `scroll_y` and non-password text live
//!   form values addressed by deterministic CSS-subset selectors. Password inputs,
//!   non-text/hidden/file controls, cookies/credentials, DOM trees, base64 images,
//!   handoff owner fields and handoff epochs are NEVER exported. Cookie export is
//!   explicitly rejected (`include_cookies: true` -> 400 `invalid_argument`).
//! - Both ops are exposed on the pool API and REST only. They are intentionally
//!   not exposed as MCP tools to keep session data out of LLM tool context.
//! - Restore NEVER writes `session.url`/`session.doc` directly: every tab goes
//!   through the normal `op_navigate` path (LoopbackOnly egress, HTTPS refusal,
//!   normal generation bumps, live handoff epoch and owner checks), then replays
//!   values through normal `op_fill` (`agent_fill`) with the LIVE session epoch
//!   read from `BrowserSession` (any `epoch` field inside imported JSON is ignored).
//! - Handoff human ownership (or any 409 epoch/ownership conflict during restore)
//!   aborts the import with HTTP 409 `control_owner_conflict`. A pre-flight owner
//!   check over all tabs runs before any navigation or form mutation.

use super::caps::MAX_TABS_PER_SESSION;
use super::error::PoolError;
use super::pool::HeadlessPool;
use super::selector::selector_query;
use super::session::push_session_event;
use super::util::{ensure_agent_owner, opt_bool};
use crate::headless_json::{field, parse_json, JsonValue};
use aiweb_core::html::{HtmlDocument, NodeId};

pub(crate) const MAX_STATE_PAYLOAD_BYTES: usize = 1_048_576;
const MAX_STATE_TABS: usize = MAX_TABS_PER_SESSION;
const MAX_FIELDS_PER_TAB: usize = 256;
const MAX_MISSING_SELECTORS_REPORTED: usize = 20;
const MAX_WARNINGS_REPORTED: usize = 100;

const EXPORT_NOTE: &str = "Bounded session state export format v1: tab URLs, scroll positions and non-password live form values only; secret inputs and browser credentials omitted; exposed only on pool and REST and never as MCP tools to keep session data out of LLM tool context.";

fn is_owner_conflict(err: &PoolError) -> bool {
    err.code == "control_owner_conflict" || err.http_status == 409
}

fn is_safe_ident(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_safe_quoted_attr(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !value.contains('\'')
        && !value.contains(']')
        && !value.chars().any(|c| c.is_control())
}

fn push_compound_segment(doc: &HtmlDocument, node_id: NodeId, with_attrs: bool, out: &mut String) {
    let tag = doc.tag_name(node_id).unwrap_or("*");
    out.push_str(tag);
    if !with_attrs {
        return;
    }
    if let Some(id) = doc.attr(node_id, "id").filter(|v| is_safe_ident(v)) {
        out.push('#');
        out.push_str(id);
        return;
    }
    if let Some(name) = doc.attr(node_id, "name").filter(|v| is_safe_quoted_attr(v)) {
        out.push_str("[name='");
        out.push_str(name);
        out.push_str("']");
    } else if let Some(ty) = doc.attr(node_id, "type").filter(|v| is_safe_quoted_attr(v)) {
        out.push_str("[type='");
        out.push_str(ty);
        out.push_str("']");
    }
}

fn uniquely_resolves(doc: &HtmlDocument, selector: &str, node_id: NodeId) -> bool {
    if selector.is_empty() || selector.len() > 1024 {
        return false;
    }
    matches!(
        selector_query(doc, selector, 2),
        Ok(ids) if ids.len() == 1 && ids[0] == node_id
    )
}

/// Build a deterministic CSS-subset selector (no `:nth-*`, no `@N` or generation
/// refs) verified to resolve UNIQUELY to `node_id` under the pool's own
/// `selector_query` engine used by `fill`. Returns `None` when no supported
/// selector uniquely identifies the node (such fields are skipped honestly).
fn stable_selector_for(doc: &HtmlDocument, node_id: NodeId) -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(id) = doc.attr(node_id, "id").filter(|v| is_safe_ident(v)) {
        candidates.push(format!("#{id}"));
    }
    if let Some(id) = doc.attr(node_id, "id").filter(|v| is_safe_quoted_attr(v)) {
        let tag = doc.tag_name(node_id).unwrap_or("*");
        candidates.push(format!("{tag}[id='{id}']"));
    }
    if let Some(name) = doc.attr(node_id, "name").filter(|v| is_safe_quoted_attr(v)) {
        let tag = doc.tag_name(node_id).unwrap_or("*");
        candidates.push(format!("{tag}[name='{name}']"));
    }

    // Ancestor element chain (root-most element first, target last).
    let mut ancestors: Vec<NodeId> = Vec::new();
    let mut cur = Some(node_id);
    while let Some(nid) = cur {
        if doc.tag_name(nid).is_some() {
            ancestors.push(nid);
        }
        cur = doc.parent(nid);
    }
    ancestors.reverse();

    for with_attrs in [true, false] {
        let mut chain = String::new();
        for (idx, &nid) in ancestors.iter().enumerate() {
            if idx > 0 {
                chain.push_str(" > ");
            }
            push_compound_segment(doc, nid, with_attrs, &mut chain);
        }
        candidates.push(chain.clone());

        if ancestors.len() > 2 {
            let mut tail = String::new();
            for (offset, &nid) in ancestors[ancestors.len() - 2..].iter().enumerate() {
                if offset > 0 {
                    tail.push_str(" > ");
                }
                push_compound_segment(doc, nid, with_attrs, &mut tail);
            }
            candidates.push(tail);
        }
    }

    candidates
        .into_iter()
        .find(|sel| uniquely_resolves(doc, sel, node_id))
}

fn is_exportable_text_control(doc: &HtmlDocument, tag: &str, node_id: NodeId) -> bool {
    if tag != "input" {
        return matches!(tag, "textarea" | "select");
    }
    if doc
        .attr(node_id, "type")
        .map(|ty| {
            matches!(
                ty.trim().to_ascii_lowercase().as_str(),
                "password"
                    | "file"
                    | "hidden"
                    | "checkbox"
                    | "radio"
                    | "submit"
                    | "button"
                    | "reset"
                    | "image"
            )
        })
        .unwrap_or(false)
    {
        return false;
    }
    true
}

fn parse_state_payload(args: &JsonValue) -> Result<JsonValue, PoolError> {
    let raw = args
        .get("state")
        .or_else(|| args.get("payload"))
        .filter(|v| !v.is_null())
        .ok_or_else(|| {
            PoolError::invalid_argument(
                "import_session_state requires 'state' (JSON object or JSON string)",
            )
        })?;
    match raw {
        JsonValue::String(text) => {
            if text.len() > MAX_STATE_PAYLOAD_BYTES {
                return Err(PoolError::invalid_argument(
                    "session state payload exceeds the 1 MiB (1048576 byte) limit",
                ));
            }
            parse_json(text).map_err(|e| {
                PoolError::invalid_argument(format!("session state string is not valid JSON: {e}"))
            })
        }
        JsonValue::Object(_) => {
            if raw.to_json_string().len() > MAX_STATE_PAYLOAD_BYTES {
                return Err(PoolError::invalid_argument(
                    "session state payload exceeds the 1 MiB (1048576 byte) limit",
                ));
            }
            Ok(raw.clone())
        }
        _ => Err(PoolError::invalid_argument(
            "'state' must be a JSON object or a JSON string",
        )),
    }
}

fn push_warning(warnings: &mut Vec<JsonValue>, w: JsonValue) {
    if warnings.len() < MAX_WARNINGS_REPORTED {
        warnings.push(w);
    }
}

impl HeadlessPool {
    /// `export_session_state` pool op. Pool and REST only (not an MCP tool).
    pub(crate) fn op_export_session_state(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        if opt_bool(args, "include_cookies")?.unwrap_or(false) {
            return Err(PoolError::invalid_argument(
                "include_cookies=true is not supported: credential and cookie export is disabled",
            ));
        }
        self.with_session(args, |entry| {
            let active_idx = entry.active_tab.min(entry.tabs.len().saturating_sub(1));
            let mut total_skipped_passwords = 0u64;
            let mut tab_items = Vec::with_capacity(entry.tabs.len());
            for (i, tab) in entry.tabs.iter().enumerate() {
                let s = &tab.session;
                let doc = s.doc();
                let node_ids = selector_query(doc, "input, textarea, select", MAX_FIELDS_PER_TAB)
                    .unwrap_or_default();
                let mut form_values: Vec<(String, JsonValue)> = Vec::new();
                let mut skipped_password_fields = 0u64;
                for nid in node_ids {
                    let tag = doc.tag_name(nid).unwrap_or("");
                    if s.is_password_input(nid) {
                        skipped_password_fields += 1;
                        continue;
                    }
                    if !is_exportable_text_control(doc, tag, nid) {
                        continue;
                    }
                    let Ok(live_value) = s.input_value(nid) else {
                        continue;
                    };
                    let Some(selector) = stable_selector_for(doc, nid) else {
                        continue;
                    };
                    if !form_values.iter().any(|(k, _)| k == &selector) {
                        form_values.push((selector, JsonValue::str(live_value)));
                    }
                }
                form_values.sort_by(|a, b| a.0.cmp(&b.0));
                total_skipped_passwords += skipped_password_fields;
                tab_items.push(JsonValue::Object(vec![
                    field("index", JsonValue::num_u64(i as u64)),
                    field("url", JsonValue::str(s.current_url())),
                    field("active", JsonValue::Bool(i == active_idx)),
                    field("scroll_y", JsonValue::num_f64(s.scroll_y() as f64)),
                    field("form_values", JsonValue::Object(form_values)),
                    field(
                        "skipped_password_fields",
                        JsonValue::num_u64(skipped_password_fields),
                    ),
                ]));
            }
            Ok(JsonValue::Object(vec![
                field("format_version", JsonValue::num_u64(1)),
                field("source", JsonValue::str("aiweb-headless-pool")),
                field("note", JsonValue::str(EXPORT_NOTE)),
                field("session_id", JsonValue::str(&entry.id)),
                field("active_tab_index", JsonValue::num_u64(active_idx as u64)),
                field("tab_count", JsonValue::num_u64(tab_items.len() as u64)),
                field(
                    "skipped_password_fields",
                    JsonValue::num_u64(total_skipped_passwords),
                ),
                field("tabs", JsonValue::arr(tab_items)),
            ]))
        })
    }

    fn live_tab_epoch(&self, sid: &str, tab_id: u64) -> Result<u64, PoolError> {
        let session_arg = JsonValue::obj(vec![field("session_id", JsonValue::str(sid))]);
        self.with_session(&session_arg, |entry| {
            let tab = entry
                .tabs
                .iter()
                .find(|t| t.tab_id == tab_id)
                .ok_or_else(|| {
                    PoolError::new("tab_not_found", "tab disappeared during restore")
                        .with_http_status(404)
                })?;
            Ok(tab.session.epoch())
        })
    }

    /// `import_session_state` pool op. Pool and REST only (not an MCP tool).
    pub(crate) fn op_import_session_state(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let state = parse_state_payload(args)?;
        if state.get("format_version").and_then(JsonValue::as_u64) != Some(1) {
            return Err(PoolError::invalid_argument(
                "state format_version must be the integer 1",
            ));
        }
        let tabs = state
            .get("tabs")
            .and_then(JsonValue::as_array)
            .ok_or_else(|| PoolError::invalid_argument("state 'tabs' must be an array"))?;
        if tabs.len() > MAX_STATE_TABS {
            return Err(PoolError::invalid_argument(format!(
                "state 'tabs' length {} exceeds maximum of {MAX_STATE_TABS} tabs",
                tabs.len()
            )));
        }

        let (sid, slot) = self.resolve_session_slot(args, true)?;
        let session_ref = JsonValue::obj(vec![field("session_id", JsonValue::str(&sid))]);

        // Pre-flight human ownership check over EVERY existing tab BEFORE any
        // navigation or form write so human-owned sessions return 409 unchanged.
        {
            let entry = slot.lock();
            for tab in &entry.tabs {
                ensure_agent_owner(&tab.session)?;
            }
        }

        let mut warnings: Vec<JsonValue> = Vec::new();
        let mut tab_results: Vec<JsonValue> = Vec::with_capacity(tabs.len());
        let mut imported_tabs = 0u64;
        let mut failed_tabs = 0u64;
        let mut total_restored_fields = 0u64;
        let mut total_skipped_fields = 0u64;

        for (i, tab_spec) in tabs.iter().enumerate() {
            let tab_index = JsonValue::num_u64(i as u64);
            let url = tab_spec
                .get("url")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let form_entries: Vec<(String, JsonValue)> = tab_spec
                .get("form_values")
                .and_then(JsonValue::as_object)
                .map(|obj| {
                    let mut v = obj.to_vec();
                    v.sort_by(|a, b| a.0.cmp(&b.0));
                    v
                })
                .unwrap_or_default();
            let requested_fields = form_entries.len() as u64;

            if url.is_empty() {
                push_warning(
                    &mut warnings,
                    JsonValue::obj(vec![
                        field("tab_index", tab_index.clone()),
                        field("url", JsonValue::str(&url)),
                        field("stage", JsonValue::str("navigate")),
                        field("code", JsonValue::str("invalid_argument")),
                        field(
                            "reason",
                            JsonValue::str("invalid_argument: missing tab url"),
                        ),
                    ]),
                );
                failed_tabs += 1;
                total_skipped_fields += requested_fields;
                tab_results.push(state_tab_result(
                    i,
                    0,
                    "",
                    false,
                    requested_fields,
                    0,
                    requested_fields,
                    Vec::new(),
                    0.0,
                    false,
                ));
                continue;
            }

            // Resolve existing tab at this position, or append a fresh tab first.
            let existing_tid = self.with_session(&session_ref, |entry| {
                Ok(entry.tabs.get(i).map(|t| t.tab_id))
            })?;
            let tid = match existing_tid {
                Some(tid) => tid,
                None => {
                    let new_args = JsonValue::obj(vec![
                        field("session_id", JsonValue::str(&sid)),
                        field("activate", JsonValue::Bool(false)),
                    ]);
                    match self.op_tab_new(&new_args) {
                        Ok(created) => created
                            .get("tab_id")
                            .and_then(JsonValue::as_u64)
                            .unwrap_or(0),
                        Err(e) if is_owner_conflict(&e) => return Err(e),
                        Err(e) => {
                            push_warning(
                                &mut warnings,
                                JsonValue::obj(vec![
                                    field("tab_index", tab_index.clone()),
                                    field("url", JsonValue::str(&url)),
                                    field("stage", JsonValue::str("tab_new")),
                                    field("code", JsonValue::str(e.code.clone())),
                                    field(
                                        "reason",
                                        JsonValue::str(format!("{}: {}", e.code, e.message)),
                                    ),
                                ]),
                            );
                            failed_tabs += 1;
                            total_skipped_fields += requested_fields;
                            continue;
                        }
                    }
                }
            };

            // Re-check ownership right before navigation; never hold session lock
            // across `op_navigate`/`op_fill` (they lock the session themselves).
            self.with_session(&session_ref, |entry| {
                if let Some(tab) = entry.tabs.iter().find(|t| t.tab_id == tid) {
                    ensure_agent_owner(&tab.session)?;
                }
                Ok(())
            })?;

            let nav_args = JsonValue::obj(vec![
                field("session_id", JsonValue::str(&sid)),
                field("tab_id", JsonValue::num_u64(tid)),
                field("url", JsonValue::str(&url)),
            ]);
            match self.op_navigate(&nav_args) {
                Ok(_) => {}
                Err(e) if is_owner_conflict(&e) => return Err(e),
                Err(e) => {
                    push_warning(
                        &mut warnings,
                        JsonValue::obj(vec![
                            field("tab_index", tab_index.clone()),
                            field("url", JsonValue::str(&url)),
                            field("stage", JsonValue::str("navigate")),
                            field("code", JsonValue::str(e.code.clone())),
                            field(
                                "reason",
                                JsonValue::str(format!("{}: {}", e.code, e.message)),
                            ),
                        ]),
                    );
                    failed_tabs += 1;
                    total_skipped_fields += requested_fields;
                    let (cur_url, cur_scroll) = self.tab_url_and_scroll(&session_ref, tid);
                    tab_results.push(state_tab_result(
                        i,
                        tid,
                        &cur_url,
                        false,
                        requested_fields,
                        0,
                        requested_fields,
                        Vec::new(),
                        cur_scroll,
                        false,
                    ));
                    continue;
                }
            }

            imported_tabs += 1;
            let mut restored_fields = 0u64;
            let mut skipped_fields = requested_fields.saturating_sub(MAX_FIELDS_PER_TAB as u64);
            let mut missing_selectors: Vec<JsonValue> = Vec::new();

            for (selector, value) in form_entries.iter().take(MAX_FIELDS_PER_TAB) {
                // Always use the LIVE session epoch from BrowserSession; never
                // read or trust any `epoch` field embedded in the imported JSON.
                let live_epoch = self.live_tab_epoch(&sid, tid)?;
                let fill_args = JsonValue::obj(vec![
                    field("session_id", JsonValue::str(&sid)),
                    field("tab_id", JsonValue::num_u64(tid)),
                    field("selector", JsonValue::str(selector)),
                    field("value", value.clone()),
                    field("epoch", JsonValue::num_u64(live_epoch)),
                ]);
                match self.op_fill(&fill_args) {
                    Ok(_) => restored_fields += 1,
                    Err(e) if is_owner_conflict(&e) => return Err(e),
                    Err(e) => {
                        skipped_fields += 1;
                        if missing_selectors.len() < MAX_MISSING_SELECTORS_REPORTED {
                            missing_selectors.push(JsonValue::str(selector.clone()));
                        }
                        push_warning(
                            &mut warnings,
                            JsonValue::obj(vec![
                                field("tab_index", tab_index.clone()),
                                field("url", JsonValue::str(&url)),
                                field("selector", JsonValue::str(selector.clone())),
                                field("stage", JsonValue::str("fill")),
                                field("code", JsonValue::str(e.code.clone())),
                                field(
                                    "reason",
                                    JsonValue::str(format!("{}: {}", e.code, e.message)),
                                ),
                            ]),
                        );
                    }
                }
            }

            // Restore scroll position through BrowserSession's public scroll_to_y.
            let scroll_target = tab_spec
                .get("scroll_y")
                .and_then(JsonValue::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0);
            let mut scroll_restored = false;
            self.with_session(&session_ref, |entry| {
                if let Some(tab) = entry.tabs.iter_mut().find(|t| t.tab_id == tid) {
                    if let Some(y) = scroll_target {
                        tab.session.scroll_to_y(y as f32);
                        scroll_restored = true;
                    }
                }
                Ok(())
            })?;
            let (cur_url, cur_scroll) = self.tab_url_and_scroll(&session_ref, tid);
            total_restored_fields += restored_fields;
            total_skipped_fields += skipped_fields;
            tab_results.push(state_tab_result(
                i,
                tid,
                &cur_url,
                true,
                requested_fields,
                restored_fields,
                skipped_fields,
                missing_selectors,
                cur_scroll,
                scroll_restored,
            ));
        }

        // Restore active tab selection by exported active index (or active flag).
        let desired_active = state
            .get("active_tab_index")
            .and_then(JsonValue::as_u64)
            .map(|v| v as usize)
            .or_else(|| {
                tabs.iter().position(|t| {
                    t.get("active")
                        .and_then(JsonValue::as_bool)
                        .unwrap_or(false)
                })
            });
        let active_tab_index = self.with_session(&session_ref, |entry| {
            if let Some(want) = desired_active {
                if want < entry.tabs.len() {
                    entry.active_tab = want;
                }
            }
            let cur_active = entry.active_tab.min(entry.tabs.len().saturating_sub(1));
            let last_tid = entry.tabs.get(cur_active).map(|t| t.tab_id).unwrap_or(0);
            push_session_event(
                entry,
                "import_session_state",
                &format!("import restored {imported_tabs} tabs, failed {failed_tabs}"),
                last_tid,
            );
            Ok(cur_active)
        })?;

        Ok(JsonValue::Object(vec![
            field("format_version", JsonValue::num_u64(1)),
            field("session_id", JsonValue::str(&sid)),
            field("requested_tabs", JsonValue::num_u64(tabs.len() as u64)),
            field("restored_tabs", JsonValue::num_u64(imported_tabs)),
            field("imported_tabs", JsonValue::num_u64(imported_tabs)),
            field("failed_tabs", JsonValue::num_u64(failed_tabs)),
            field("restored_fields", JsonValue::num_u64(total_restored_fields)),
            field("skipped_fields", JsonValue::num_u64(total_skipped_fields)),
            field(
                "active_tab_index",
                JsonValue::num_u64(active_tab_index as u64),
            ),
            field("tabs", JsonValue::arr(tab_results)),
            field("warnings", JsonValue::arr(warnings)),
        ]))
    }

    fn tab_url_and_scroll(&self, session_ref: &JsonValue, tab_id: u64) -> (String, f64) {
        self.with_session(session_ref, |entry| {
            Ok(entry
                .tabs
                .iter()
                .find(|t| t.tab_id == tab_id)
                .map(|t| {
                    (
                        t.session.current_url().to_string(),
                        t.session.scroll_y() as f64,
                    )
                })
                .unwrap_or_default())
        })
        .unwrap_or_default()
    }
}

#[allow(clippy::too_many_arguments)]
fn state_tab_result(
    index: usize,
    tab_id: u64,
    url: &str,
    navigated: bool,
    requested_fields: u64,
    restored_fields: u64,
    skipped_fields: u64,
    missing_selectors: Vec<JsonValue>,
    scroll_y: f64,
    scroll_restored: bool,
) -> JsonValue {
    JsonValue::obj(vec![
        field("tab_index", JsonValue::num_u64(index as u64)),
        field("tab_id", JsonValue::num_u64(tab_id)),
        field("url", JsonValue::str(url)),
        field("navigated", JsonValue::Bool(navigated)),
        field("requested_fields", JsonValue::num_u64(requested_fields)),
        field("restored_fields", JsonValue::num_u64(restored_fields)),
        field("skipped_fields", JsonValue::num_u64(skipped_fields)),
        field("missing_selectors", JsonValue::arr(missing_selectors)),
        field("scroll_y", JsonValue::num_f64(scroll_y)),
        field("scroll_restored", JsonValue::Bool(scroll_restored)),
    ])
}
