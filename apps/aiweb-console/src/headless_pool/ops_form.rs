//! Pool operations for the in-memory DOM text form value model (P17-02):
//! `fill` (replace), `type` (append) and `input_value` (read real live value).
//!
//! Semantics are fixed across pool, REST, MCP and WebDriver adapters:
//! - `fill` replaces live value; `type` appends to live value.
//! - Password values are masked as fixed `********` in layout/snapshot and
//!   `element_info` `text`/`value`; `input_value` returns the REAL live value.
//! - `type=file`, checkbox/radio, invalid `<option>` and values > 65536 UTF-8
//!   bytes fail with HTTP 400 `invalid_argument` (MCP `isError: true`).
//! - Stale `element_ref` generation or stale `@N` snapshot ref returns HTTP 409
//!   `stale_element_reference`; human ownership / handoff epoch mismatch returns
//!   HTTP 409 `control_owner_conflict`.
//! - No JavaScript `input`/`change` events are dispatched and no form POST runs.

use super::error::PoolError;
use super::pool::HeadlessPool;
use super::selector::selector_query;
use super::session::push_session_event;
use super::util::{ensure_agent_owner, opt_str, parse_element_ref};
use crate::headless_json::{field, JsonValue};
use aiweb_core::browser::{BrowserSession, FormValueError};

fn opt_epoch(args: &JsonValue) -> Result<Option<u64>, PoolError> {
    match args.get("epoch") {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| PoolError::invalid_argument("argument 'epoch' must be a u64 integer")),
    }
}

fn non_empty(s: Option<&str>) -> Option<&str> {
    s.map(str::trim).filter(|s| !s.is_empty())
}

fn map_element_ref_error(gen: u64, session: &BrowserSession) -> Option<PoolError> {
    if gen != session.generation() {
        return Some(
            PoolError::new(
                "stale_element_reference",
                format!(
                    "element_ref generation {gen} does not match current generation {}",
                    session.generation()
                ),
            )
            .with_http_status(409)
            .with_hint("Re-run find_elements or snapshot to obtain current references."),
        );
    }
    None
}

/// Resolve exactly one of `element_ref`, `ref` (`@N` or `e<gen>-<node>`) or
/// `selector` to a node id in the current generation. Stale references map to
/// 409 `stale_element_reference`; malformed parameters map to 400 `invalid_argument`.
fn resolve_form_node(session: &BrowserSession, args: &JsonValue) -> Result<usize, PoolError> {
    if let Some(using) = opt_str(args, "using")?
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match using {
            "css selector" | "css" | "ref" | "element_ref" => {}
            other => {
                return Err(PoolError::invalid_argument(format!(
                    "unsupported locator strategy '{other}' for form value ops; supported: 'css selector', 'ref', 'element_ref' (xpath is not supported)"
                )))
            }
        }
    }

    let ref_param = non_empty(opt_str(args, "ref")?);
    let elem_param = non_empty(opt_str(args, "element_ref")?);
    let sel_param = non_empty(opt_str(args, "selector")?);
    let mode_count = usize::from(ref_param.is_some())
        + usize::from(elem_param.is_some())
        + usize::from(sel_param.is_some());
    if mode_count != 1 {
        return Err(PoolError::invalid_argument(
            "provide exactly one locator for form value op: 'ref' (@N), 'element_ref' (e<generation>-<node_id>), or 'selector'",
        ));
    }

    if let Some(reference) = ref_param {
        if reference.starts_with('@') {
            return session
                .resolve_ref(reference)
                .map(|e| e.node_id)
                .map_err(|msg| {
                    PoolError::new(
                        "stale_element_reference",
                        format!("snapshot ref {reference} is stale or unknown: {msg}"),
                    )
                    .with_http_status(409)
                    .with_hint("Take a fresh snapshot and rebind @N refs before form input.")
                });
        }
        if reference.starts_with('e') {
            let (gen, node_id) = parse_element_ref(reference)?;
            if let Some(err) = map_element_ref_error(gen, session) {
                return Err(err);
            }
            return Ok(node_id);
        }
        return Err(PoolError::invalid_argument(
            "ref must be a snapshot reference '@N' or element_ref 'e<generation>-<node_id>'",
        ));
    }

    if let Some(element_ref) = elem_param {
        let (gen, node_id) = parse_element_ref(element_ref)?;
        if let Some(err) = map_element_ref_error(gen, session) {
            return Err(err);
        }
        return Ok(node_id);
    }

    let selector = sel_param.unwrap_or("");
    if let Some(using) = opt_str(args, "using")?
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if matches!(using, "ref" | "element_ref") {
            return Err(PoolError::invalid_argument(format!(
                "locator 'using' = '{using}' requires corresponding 'ref' or 'element_ref' parameter, not 'selector'"
            )));
        }
    }
    let ids = selector_query(session.doc(), selector, 1).map_err(|e| {
        PoolError::invalid_argument(format!("invalid form selector '{selector}': {e}"))
    })?;
    ids.into_iter().next().ok_or_else(|| {
        PoolError::new(
            "no_such_element",
            format!("no element matches selector '{selector}'"),
        )
        .with_http_status(404)
    })
}

fn map_form_error(err: FormValueError) -> PoolError {
    match err {
        FormValueError::NoSuchElement => PoolError::new(
            "no_such_element",
            "node_id not found as element in current document",
        )
        .with_http_status(404),
        FormValueError::InvalidElement(msg) | FormValueError::InvalidOption(msg) => {
            PoolError::invalid_argument(msg)
        }
        e @ FormValueError::ValueTooLarge { .. } => PoolError::invalid_argument(e.to_string()),
        FormValueError::ControlConflict(code) => PoolError::new(
            "control_owner_conflict",
            format!("control ownership/epoch conflict on form input: {code}"),
        )
        .with_http_status(409)
        .with_hint("Human user controls this tab or epoch is stale; inspect handoff state and use a fresh epoch after release."),
    }
}

fn required_value_text<'a>(args: &'a JsonValue, op: &str) -> Result<&'a str, PoolError> {
    match args.get("value").or_else(|| args.get("text")) {
        Some(JsonValue::String(s)) => Ok(s.as_str()),
        Some(_) => Err(PoolError::invalid_argument(format!(
            "{op} 'value' must be a string"
        ))),
        None => Err(PoolError::invalid_argument(format!(
            "{op} requires string 'value'"
        ))),
    }
}

fn form_result(
    session: &BrowserSession,
    mode: &str,
    node_id: usize,
    tab_id: u64,
) -> Result<JsonValue, PoolError> {
    let masked = session.is_password_input(node_id);
    let value = session
        .display_form_value(node_id)
        .map_or(JsonValue::Null, JsonValue::str);
    Ok(JsonValue::Object(vec![
        field("mode", JsonValue::str(mode)),
        field("value", value),
        field("masked", JsonValue::Bool(masked)),
        field("node_id", JsonValue::num_u64(node_id as u64)),
        field("generation", JsonValue::num_u64(session.generation())),
        field("tab_id", JsonValue::num_u64(tab_id)),
    ]))
}

impl HeadlessPool {
    /// `fill` pool op: REPLACE the live text form value (unlike `type` which appends).
    pub(crate) fn op_fill(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let value = required_value_text(args, "fill")?.to_string();
        let epoch = opt_epoch(args)?;
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab_id = entry.tabs[idx].tab_id;
            ensure_agent_owner(&entry.tabs[idx].session)?;
            let tab = &mut entry.tabs[idx];
            let node_id = resolve_form_node(&tab.session, args)?;
            let effective_epoch = epoch.unwrap_or_else(|| tab.session.epoch());
            tab.session
                .agent_fill(effective_epoch, node_id, &value)
                .map_err(map_form_error)?;
            let result = form_result(&tab.session, "fill", node_id, tab_id)?;
            push_session_event(entry, "fill", &format!("fill node {node_id}"), tab_id);
            Ok(result)
        })
    }

    /// `type` pool op: APPEND text to the live text form value (unlike `fill` which replaces).
    pub(crate) fn op_type(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let value = required_value_text(args, "type")?.to_string();
        let epoch = opt_epoch(args)?;
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab_id = entry.tabs[idx].tab_id;
            ensure_agent_owner(&entry.tabs[idx].session)?;
            let tab = &mut entry.tabs[idx];
            let node_id = resolve_form_node(&tab.session, args)?;
            let effective_epoch = epoch.unwrap_or_else(|| tab.session.epoch());
            tab.session
                .agent_type(effective_epoch, node_id, &value)
                .map_err(map_form_error)?;
            let result = form_result(&tab.session, "type", node_id, tab_id)?;
            push_session_event(entry, "type", &format!("type node {node_id}"), tab_id);
            Ok(result)
        })
    }

    /// `input_value` pool op: read the REAL live value (unmasked even for password).
    pub(crate) fn op_input_value(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab = &entry.tabs[idx];
            let node_id = resolve_form_node(&tab.session, args)?;
            let value = tab.session.input_value(node_id).map_err(map_form_error)?;
            Ok(JsonValue::Object(vec![
                field("value", JsonValue::str(value)),
                field("masked", JsonValue::Bool(false)),
                field("node_id", JsonValue::num_u64(node_id as u64)),
                field("generation", JsonValue::num_u64(tab.session.generation())),
                field("tab_id", JsonValue::num_u64(tab.tab_id)),
            ]))
        })
    }
}
