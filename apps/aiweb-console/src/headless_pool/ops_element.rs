use super::error::PoolError;
use super::pool::HeadlessPool;
use super::session::push_session_event;
use super::util::{element_href_string, ensure_agent_owner, opt_f64, opt_str, parse_element_ref};
use super::value_util::truncate_chars;
use crate::headless_json::{field, JsonValue};
use aiweb_core::html::collapse_whitespace;

impl HeadlessPool {
    pub(crate) fn op_click(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let ref_param = opt_str(args, "ref")?.filter(|s| !s.is_empty());
        let elem_param = opt_str(args, "element_ref")?.filter(|s| !s.is_empty());
        let x_param = opt_f64(args, "x")?;
        let y_param = opt_f64(args, "y")?;
        if x_param.is_some() != y_param.is_some() {
            return Err(PoolError::invalid_argument(
                "both 'x' and 'y' are required for coordinate click",
            ));
        }
        let mode_count = usize::from(ref_param.is_some())
            + usize::from(elem_param.is_some())
            + usize::from(x_param.is_some());
        if mode_count != 1 {
            return Err(PoolError::invalid_argument(
                "provide exactly one locator for click: 'ref', 'element_ref', or 'x'+'y'",
            ));
        }
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab = &mut entry.tabs[idx];
            let tab_id = tab.tab_id;
            ensure_agent_owner(&tab.session)?;

            let result = if let Some(reference) = ref_param {
                // Pre-validate ref against current snapshot generation without silent re-snapshot.
                let label = tab
                    .session
                    .resolve_ref(reference)
                    .map(|e| e.label)
                    .map_err(PoolError::from_engine_message)?;
                let before_url = tab.session.current_url().to_string();
                let target = tab
                    .session
                    .agent_activate_ref(tab.session.epoch(), reference)
                    .map_err(PoolError::from_engine_message)?;
                let after_url = tab.session.current_url().to_string();
                let navigated = after_url != before_url || target == after_url;
                let result_kind = if navigated {
                    "navigated"
                } else {
                    "non_link_label"
                };
                push_session_event(
                    entry,
                    "click",
                    &format!("click ref {reference} -> {result_kind}"),
                    tab_id,
                );
                JsonValue::Object(vec![
                    field("activated", JsonValue::str(reference)),
                    field("result_kind", JsonValue::str(result_kind)),
                    field("target", JsonValue::str(target)),
                    field("label", JsonValue::str(label)),
                    field("url", JsonValue::str(after_url)),
                    field("navigated", JsonValue::Bool(navigated)),
                ])
            } else if let Some(element_ref) = elem_param {
                let (gen, node_id) = parse_element_ref(element_ref)?;
                if gen != tab.session.generation() {
                    return Err(PoolError::new(
                        "stale_element_reference",
                        format!(
                            "element_ref generation {gen} does not match current generation {}",
                            tab.session.generation()
                        ),
                    )
                    .with_http_status(409)
                    .with_hint(
                        "Re-run find_elements or snapshot to obtain current element references.",
                    ));
                }
                if tab.session.doc().nodes.get(node_id).is_none()
                    || tab.session.doc().tag_name(node_id).is_none()
                {
                    return Err(PoolError::new(
                        "no_such_element",
                        format!("node_id {node_id} not found as element in current document"),
                    )
                    .with_http_status(404));
                }
                let label = truncate_chars(
                    &collapse_whitespace(&tab.session.doc().text_content(node_id)),
                    200,
                );
                if let Some(href) = element_href_string(&tab.session, node_id) {
                    tab.session
                        .agent_navigate(tab.session.epoch(), &href)
                        .map_err(PoolError::from_engine_message)?;
                    let after_url = tab.session.current_url().to_string();
                    push_session_event(
                        entry,
                        "click",
                        &format!("click element {element_ref} -> navigated"),
                        tab_id,
                    );
                    JsonValue::Object(vec![
                        field("activated", JsonValue::str(element_ref)),
                        field("result_kind", JsonValue::str("navigated")),
                        field("target", JsonValue::str(&after_url)),
                        field("href", JsonValue::str(href)),
                        field("label", JsonValue::str(label)),
                        field("url", JsonValue::str(after_url)),
                        field("navigated", JsonValue::Bool(true)),
                    ])
                } else {
                    let cur_url = tab.session.current_url().to_string();
                    push_session_event(
                        entry,
                        "click",
                        &format!("click element {element_ref} non_link"),
                        tab_id,
                    );
                    JsonValue::Object(vec![
                        field("activated", JsonValue::str(element_ref)),
                        field("result_kind", JsonValue::str("non_link_label")),
                        field("target", JsonValue::str(&label)),
                        field("label", JsonValue::str(&label)),
                        field("url", JsonValue::str(cur_url)),
                        field("navigated", JsonValue::Bool(false)),
                    ])
                }
            } else {
                let x = x_param.unwrap_or(0.0) as f32;
                let y = y_param.unwrap_or(0.0) as f32;
                let before_url = tab.session.current_url().to_string();
                let hit = tab
                    .session
                    .activate_at(x, y)
                    .map_err(PoolError::from_engine_message)?;
                let after_url = tab.session.current_url().to_string();
                let navigated = after_url != before_url;
                push_session_event(
                    entry,
                    "click",
                    &format!("click xy ({x},{y}) hit={hit}"),
                    tab_id,
                );
                JsonValue::Object(vec![
                    field("clicked", JsonValue::Bool(true)),
                    field("hit", JsonValue::Bool(hit)),
                    field("navigated", JsonValue::Bool(navigated)),
                    field("url", JsonValue::str(after_url)),
                ])
            };
            Ok(result)
        })
    }

    pub(crate) fn op_scroll(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let to_y = opt_f64(args, "to_y")?;
        let delta_y = opt_f64(args, "delta_y")?;
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab = &mut entry.tabs[idx];
            if let Some(y) = to_y {
                tab.session.scroll_to_y(y as f32);
            } else {
                tab.session.scroll_by(delta_y.unwrap_or(0.0) as f32);
            }
            Ok(JsonValue::Object(vec![
                field(
                    "scroll_y",
                    JsonValue::num_f64(tab.session.scroll_y() as f64),
                ),
                field(
                    "content_height",
                    JsonValue::num_f64(tab.session.layout().content_height as f64),
                ),
                field(
                    "viewport_height",
                    JsonValue::num_f64(tab.viewport_height as f64),
                ),
            ]))
        })
    }

    pub(crate) fn op_zoom(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let value = opt_f64(args, "value")?;
        let default_action = if value.is_some() { "set" } else { "in" };
        let action = opt_str(args, "action")?.unwrap_or(default_action);
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let session = &mut entry.tabs[idx].session;
            let zoom = match action {
                "in" => session.zoom_in(),
                "out" => session.zoom_out(),
                "reset" => session.reset_zoom(),
                "set" => {
                    let v = value.ok_or_else(|| {
                        PoolError::invalid_argument("zoom action 'set' requires 'value'")
                    })?;
                    session.set_zoom(v as f32)
                }
                other => {
                    return Err(PoolError::invalid_argument(format!(
                        "unknown zoom action '{other}' (expected in|out|reset|set)"
                    )))
                }
            };
            Ok(JsonValue::Object(vec![
                field("zoom", JsonValue::num_f64(zoom as f64)),
                field("action", JsonValue::str(action)),
            ]))
        })
    }

    pub(crate) fn op_viewport(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let width = opt_f64(args, "width")?;
        let height = opt_f64(args, "height")?;
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab = &mut entry.tabs[idx];
            if width.is_none() && height.is_none() {
                return Ok(JsonValue::Object(vec![
                    field("width", JsonValue::num_f64(tab.viewport_width as f64)),
                    field("height", JsonValue::num_f64(tab.viewport_height as f64)),
                    field("changed", JsonValue::Bool(false)),
                ]));
            }
            let w = width.unwrap_or(tab.viewport_width as f64) as f32;
            let h = height.unwrap_or(tab.viewport_height as f64) as f32;
            tab.session.set_viewport_size(w, h);
            tab.viewport_width = w.clamp(120.0, 4000.0);
            tab.viewport_height = h.clamp(100.0, 4000.0);
            Ok(JsonValue::Object(vec![
                field("width", JsonValue::num_f64(tab.viewport_width as f64)),
                field("height", JsonValue::num_f64(tab.viewport_height as f64)),
                field("changed", JsonValue::Bool(true)),
            ]))
        })
    }
}
