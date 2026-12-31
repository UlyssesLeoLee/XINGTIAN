use super::error::PoolError;
use super::pool::HeadlessPool;
use super::selector::{collect_matching_preorder, selector_query};
use super::session::{push_session_event, SessionEntry};
use super::util::{
    find_node_rect, opt_bool, opt_str, parse_element_ref, rect_json, resolved_href, with_field,
};
use super::value_util::{opt_u64, truncate_chars};
use crate::headless_json::{field, JsonValue};
use crate::headless_png::{
    base64_encode, draw_rect_outline, encode_bgra_png, fill_rect, sha256_hex_bytes,
};
use aiweb_core::html::collapse_whitespace;
use aiweb_core::layout::{paint_to_bgra, Rect};

impl HeadlessPool {
    pub(crate) fn op_snapshot(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let scope = opt_str(args, "scope")?.unwrap_or("viewport");
        if scope != "viewport" && scope != "full" {
            return Err(PoolError::invalid_argument(
                "snapshot scope must be 'viewport' or 'full'",
            ));
        }
        let max_chars = opt_u64(args, "max_chars")?.unwrap_or(12_000).min(100_000) as usize;
        self.with_session(args, |entry| {
            let sid = entry.id.clone();
            let idx = entry.resolve_tab_index(args)?;
            let tab = &mut entry.tabs[idx];
            let tab_id = tab.tab_id;
            // Read-only snapshot intentionally does NOT require AGENT owner.
            let snap = tab
                .session
                .take_snapshot(scope)
                .map_err(PoolError::from_engine_message)?;
            let total_chars = snap.text_summary.chars().count();
            let refs: Vec<JsonValue> = snap
                .refs
                .iter()
                .map(|r| {
                    JsonValue::Object(vec![
                        field("ref", JsonValue::str(&r.reference)),
                        field("node_id", JsonValue::num_u64(r.node_id as u64)),
                        field("role", JsonValue::str(&r.role)),
                        field("label", JsonValue::str(&r.label)),
                        field(
                            "href",
                            match &r.href {
                                Some(h) => JsonValue::str(h),
                                None => JsonValue::Null,
                            },
                        ),
                        field("rect", r.rect.map_or(JsonValue::Null, rect_json)),
                    ])
                })
                .collect();
            Ok(JsonValue::Object(vec![
                field("generation", JsonValue::num_u64(snap.generation)),
                field("scope", JsonValue::str(&snap.scope)),
                field("url", JsonValue::str(tab.session.current_url())),
                field("title", JsonValue::str(tab.session.title())),
                field("control", JsonValue::str(tab.session.control_label())),
                field("owner", JsonValue::str(tab.session.control_label())),
                field("epoch", JsonValue::num_u64(tab.session.epoch())),
                field("tab_id", JsonValue::num_u64(tab_id)),
                field("session_id", JsonValue::str(sid)),
                field(
                    "text",
                    JsonValue::str(truncate_chars(&snap.text_summary, max_chars)),
                ),
                field("text_truncated", JsonValue::Bool(total_chars > max_chars)),
                field("refs", JsonValue::arr(refs)),
            ]))
        })
    }

    pub(crate) fn op_screenshot(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let highlight_refs = opt_bool(args, "highlight_refs")?.unwrap_or(false);
        let full_page = opt_bool(args, "full_page")?.unwrap_or(false);
        let max_width = opt_u64(args, "max_width")?.unwrap_or(1600).clamp(64, 4000) as usize;
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let (bgra, out_w, out_h, effective_scroll, ref_count, tab_id) = {
                let tab = &mut entry.tabs[idx];
                let draw_w = tab.viewport_width.round().max(1.0) as usize;
                let draw_h = if full_page {
                    tab.session
                        .layout()
                        .content_height
                        .ceil()
                        .max(tab.viewport_height)
                        .clamp(1.0, 8000.0) as usize
                } else {
                    tab.viewport_height.round().max(1.0) as usize
                };
                let effective_scroll = if full_page {
                    0.0
                } else {
                    tab.session.scroll_y()
                };
                let refs_snapshot = if highlight_refs {
                    let scope = if full_page { "full" } else { "viewport" };
                    Some(
                        tab.session
                            .take_snapshot(scope)
                            .map_err(PoolError::from_engine_message)?,
                    )
                } else {
                    None
                };
                let mut pixels =
                    paint_to_bgra(tab.session.layout(), effective_scroll, draw_w, draw_h);
                let mut final_w = draw_w;
                let mut final_h = draw_h;
                if draw_w > max_width {
                    final_w = max_width;
                    final_h = ((draw_h as f64) * (max_width as f64) / (draw_w as f64))
                        .round()
                        .max(1.0) as usize;
                    pixels = super::util::nearest_neighbor_downsample(
                        &pixels, draw_w, draw_h, final_w, final_h,
                    );
                }
                let ref_count = refs_snapshot.as_ref().map(|s| s.refs.len()).unwrap_or(0);
                if let Some(snap) = refs_snapshot {
                    let scale = final_w as f32 / draw_w as f32;
                    for r in &snap.refs {
                        if let Some(rect) = r.rect {
                            let color = match r.role.as_str() {
                                "link" => (230u8, 130u8, 20u8),
                                "button" => (40u8, 80u8, 230u8),
                                "input" => (40u8, 170u8, 40u8),
                                _ => (200u8, 40u8, 160u8),
                            };
                            let screen_rect = Rect {
                                x: rect.x * scale,
                                y: (rect.y - effective_scroll) * scale,
                                w: rect.w * scale,
                                h: rect.h * scale,
                            };
                            draw_rect_outline(&mut pixels, final_w, final_h, screen_rect, color, 3);
                            fill_rect(
                                &mut pixels,
                                final_w,
                                final_h,
                                Rect {
                                    x: screen_rect.x,
                                    y: screen_rect.y,
                                    w: 10.0,
                                    h: 10.0,
                                },
                                color,
                            );
                        }
                    }
                }
                (
                    pixels,
                    final_w,
                    final_h,
                    effective_scroll,
                    ref_count,
                    tab.tab_id,
                )
            };

            let png = encode_bgra_png(&bgra, out_w, out_h).map_err(PoolError::invalid_argument)?;
            let data_base64 = base64_encode(&png);
            let sha256 = sha256_hex_bytes(&png);
            let result = JsonValue::Object(vec![
                field("mime_type", JsonValue::str("image/png")),
                field("data_base64", JsonValue::str(data_base64)),
                field("width", JsonValue::num_u64(out_w as u64)),
                field("height", JsonValue::num_u64(out_h as u64)),
                field("bytes", JsonValue::num_u64(png.len() as u64)),
                field("sha256", JsonValue::str(sha256)),
                field("scroll_y", JsonValue::num_f64(effective_scroll as f64)),
                field("full_page", JsonValue::Bool(full_page)),
                field("highlight_refs", JsonValue::Bool(highlight_refs)),
                field("ref_count", JsonValue::num_u64(ref_count as u64)),
            ]);
            push_session_event(
                entry,
                "screenshot",
                &format!("screenshot {out_w}x{out_h} highlight={highlight_refs}"),
                tab_id,
            );
            Ok(result)
        })
    }

    pub(crate) fn op_find_elements(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let selector = opt_str(args, "selector")?.unwrap_or("").trim().to_string();
        if selector.is_empty() {
            return Err(PoolError::invalid_argument(
                "find_elements requires non-empty 'selector'",
            ));
        }
        let limit = opt_u64(args, "limit")?.unwrap_or(50).min(500) as usize;
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab = &entry.tabs[idx];
            let session = &tab.session;
            let ids = selector_query(session.doc(), &selector, limit)
                .map_err(|e| PoolError::new("invalid_selector", e).with_http_status(400))?;
            let generation = session.generation();
            let elements: Vec<JsonValue> = ids
                .into_iter()
                .map(|nid| {
                    let tag = session.doc().tag_name(nid).unwrap_or("");
                    let text =
                        truncate_chars(&collapse_whitespace(&session.doc().text_content(nid)), 200);
                    let rect = find_node_rect(tab, nid).map_or(JsonValue::Null, rect_json);
                    JsonValue::Object(vec![
                        field(
                            "element_ref",
                            JsonValue::str(format!("e{generation}-{nid}")),
                        ),
                        field("node_id", JsonValue::num_u64(nid as u64)),
                        field("tag", JsonValue::str(tag)),
                        field("text", JsonValue::str(text)),
                        field("rect", rect),
                        field("href", resolved_href(session, nid)),
                    ])
                })
                .collect();
            Ok(JsonValue::Object(vec![
                field("generation", JsonValue::num_u64(generation)),
                field("selector", JsonValue::str(selector)),
                field("count", JsonValue::num_u64(elements.len() as u64)),
                field("elements", JsonValue::arr(elements)),
                field("tab_id", JsonValue::num_u64(tab.tab_id)),
            ]))
        })
    }

    pub(crate) fn op_element_info(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let element_ref = opt_str(args, "element_ref")?.unwrap_or("").to_string();
        if element_ref.is_empty() {
            return Err(PoolError::invalid_argument(
                "element_info requires 'element_ref'",
            ));
        }
        let attr_name = opt_str(args, "attr")?.map(str::to_string);
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let tab = &entry.tabs[idx];
            let session = &tab.session;
            let (gen, node_id) = parse_element_ref(&element_ref)?;
            if gen != session.generation() {
                return Err(PoolError::new(
                    "stale_element_reference",
                    format!(
                        "element_ref generation {gen} does not match current generation {}",
                        session.generation()
                    ),
                )
                .with_http_status(409)
                .with_hint("Re-run find_elements to obtain a current-generation element_ref."));
            }
            if session.doc().nodes.get(node_id).is_none()
                || session.doc().tag_name(node_id).is_none()
            {
                return Err(PoolError::new(
                    "no_such_element",
                    format!("node_id {node_id} not found in document"),
                )
                .with_http_status(404));
            }
            let tag = session.doc().tag_name(node_id).unwrap_or("");
            let password_masked = session.is_password_input(node_id);
            let raw_text = truncate_chars(
                &collapse_whitespace(&session.doc().text_content(node_id)),
                2000,
            );
            // Password is masked in both `text` and live `value` on element_info;
            // use `input_value` to read the real live password programmatically.
            let text = if password_masked {
                aiweb_core::layout::PASSWORD_MASK.to_string()
            } else {
                raw_text
            };
            let live_value = session.display_form_value(node_id);
            let rect = find_node_rect(tab, node_id);
            let scroll_y = session.scroll_y();
            let viewport_rect = rect.map(|r| {
                rect_json(Rect {
                    x: r.x,
                    y: r.y - scroll_y,
                    w: r.w,
                    h: r.h,
                })
            });
            let attr_value = match &attr_name {
                Some(name) if password_masked && name == "value" => {
                    JsonValue::str(aiweb_core::layout::PASSWORD_MASK)
                }
                Some(name) => session
                    .doc()
                    .attr(node_id, name)
                    .map_or(JsonValue::Null, JsonValue::str),
                None => JsonValue::Null,
            };
            Ok(JsonValue::Object(vec![
                field("element_ref", JsonValue::str(element_ref)),
                field("node_id", JsonValue::num_u64(node_id as u64)),
                field("generation", JsonValue::num_u64(gen)),
                field("tag", JsonValue::str(tag)),
                field("text", JsonValue::str(text)),
                field("value", live_value.map_or(JsonValue::Null, JsonValue::str)),
                field("rect", rect.map_or(JsonValue::Null, rect_json)),
                field("viewport_rect", viewport_rect.unwrap_or(JsonValue::Null)),
                field("href", resolved_href(session, node_id)),
                field("attr_value", attr_value),
            ]))
        })
    }

    pub(crate) fn op_links(
        &self,
        args: &JsonValue,
        mode_tag: Option<&str>,
    ) -> Result<JsonValue, PoolError> {
        self.with_session(args, |entry| links_impl(entry, args, mode_tag))
    }

    pub(crate) fn op_find(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let query = opt_str(args, "query")?.unwrap_or("").to_string();
        if query.trim().is_empty() {
            return Err(PoolError::invalid_argument(
                "find requires a non-empty 'query'",
            ));
        }
        self.with_session(args, |entry| {
            let idx = entry.resolve_tab_index(args)?;
            let session = &entry.tabs[idx].session;
            let scroll_y = session.scroll_y();
            let found = session.find_in_page(&query);
            let matches: Vec<JsonValue> = found
                .into_iter()
                .map(|m| {
                    JsonValue::Object(vec![
                        field("text", JsonValue::str(m.text)),
                        field("rect", rect_json(m.rect)),
                        field(
                            "viewport_rect",
                            rect_json(Rect {
                                x: m.rect.x,
                                y: m.rect.y - scroll_y,
                                w: m.rect.w,
                                h: m.rect.h,
                            }),
                        ),
                    ])
                })
                .collect();
            Ok(JsonValue::Object(vec![
                field("query", JsonValue::str(query)),
                field("count", JsonValue::num_u64(matches.len() as u64)),
                field("matches", JsonValue::arr(matches)),
                field("generation", JsonValue::num_u64(session.generation())),
            ]))
        })
    }

    pub(crate) fn op_extract(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let mode = opt_str(args, "mode")?.unwrap_or("text").to_string();
        // Match mode BEFORE acquiring the session lock: `links` delegates to
        // op_links (or links_impl) and must never re-lock the same session mutex.
        match mode.as_str() {
            "selector" => {
                let selector = opt_str(args, "selector")?.unwrap_or("").trim().to_string();
                if selector.is_empty() {
                    return Err(PoolError::invalid_argument(
                        "extract mode 'selector' requires 'selector'",
                    ));
                }
                let limit = opt_u64(args, "limit")?.unwrap_or(100).min(500) as usize;
                self.with_session(args, |entry| {
                    let idx = entry.resolve_tab_index(args)?;
                    let session = &entry.tabs[idx].session;
                    let ids = selector_query(session.doc(), &selector, limit)
                        .map_err(|e| PoolError::new("invalid_selector", e).with_http_status(400))?;
                    let generation = session.generation();
                    let items: Vec<JsonValue> = ids
                        .into_iter()
                        .map(|nid| {
                            let mut attrs = Vec::new();
                            for key in [
                                "id", "class", "href", "src", "title", "alt", "name", "type",
                                "role",
                            ] {
                                if let Some(val) = session.doc().attr(nid, key) {
                                    attrs.push(field(key, JsonValue::str(val)));
                                }
                            }
                            JsonValue::Object(vec![
                                field(
                                    "element_ref",
                                    JsonValue::str(format!("e{generation}-{nid}")),
                                ),
                                field("node_id", JsonValue::num_u64(nid as u64)),
                                field(
                                    "tag",
                                    JsonValue::str(session.doc().tag_name(nid).unwrap_or("")),
                                ),
                                field(
                                    "text",
                                    JsonValue::str(truncate_chars(
                                        &collapse_whitespace(&session.doc().text_content(nid)),
                                        1000,
                                    )),
                                ),
                                field("href", resolved_href(session, nid)),
                                field("attrs", JsonValue::Object(attrs)),
                            ])
                        })
                        .collect();
                    Ok(JsonValue::Object(vec![
                        field("mode", JsonValue::str("selector")),
                        field("url", JsonValue::str(session.current_url())),
                        field("title", JsonValue::str(session.title())),
                        field("generation", JsonValue::num_u64(generation)),
                        field("count", JsonValue::num_u64(items.len() as u64)),
                        field("items", JsonValue::arr(items)),
                    ]))
                })
            }
            "links" => {
                let v = self.op_links(args, Some("links"))?;
                let items = v
                    .get("links")
                    .cloned()
                    .unwrap_or(JsonValue::arr(Vec::new()));
                Ok(with_field(v, "items", items))
            }
            "headings" => self.with_session(args, |entry| {
                let idx = entry.resolve_tab_index(args)?;
                let doc = entry.tabs[idx].session.doc();
                let mut ids = Vec::new();
                collect_matching_preorder(
                    doc,
                    &|nid| {
                        if let Some(tag) = doc.tag_name(nid) {
                            matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
                        } else {
                            false
                        }
                    },
                    &mut ids,
                    usize::MAX,
                );
                let items: Vec<JsonValue> = ids
                    .into_iter()
                    .filter_map(|nid| {
                        let tag = doc.tag_name(nid)?;
                        let level = tag[1..].parse::<u64>().ok()?;
                        Some(JsonValue::Object(vec![
                            field("tag", JsonValue::str(tag)),
                            field("level", JsonValue::num_u64(level)),
                            field(
                                "text",
                                JsonValue::str(collapse_whitespace(&doc.text_content(nid))),
                            ),
                        ]))
                    })
                    .collect();
                let session = &entry.tabs[idx].session;
                Ok(JsonValue::Object(vec![
                    field("mode", JsonValue::str("headings")),
                    field("url", JsonValue::str(session.current_url())),
                    field("title", JsonValue::str(session.title())),
                    field("generation", JsonValue::num_u64(session.generation())),
                    field("count", JsonValue::num_u64(items.len() as u64)),
                    field("headings", JsonValue::arr(items.clone())),
                    field("items", JsonValue::arr(items)),
                ]))
            }),
            "outline" => {
                let max_chars = opt_u64(args, "max_chars")?.unwrap_or(8000).min(50_000) as usize;
                self.with_session(args, |entry| {
                    let idx = entry.resolve_tab_index(args)?;
                    let session = &entry.tabs[idx].session;
                    Ok(JsonValue::Object(vec![
                        field("mode", JsonValue::str("outline")),
                        field("url", JsonValue::str(session.current_url())),
                        field("title", JsonValue::str(session.title())),
                        field("generation", JsonValue::num_u64(session.generation())),
                        field(
                            "text",
                            JsonValue::str(session.doc().to_outline_text(max_chars)),
                        ),
                    ]))
                })
            }
            "text" => {
                let max_chars = opt_u64(args, "max_chars")?.unwrap_or(8000).min(50_000) as usize;
                self.with_session(args, |entry| {
                    let idx = entry.resolve_tab_index(args)?;
                    let session = &entry.tabs[idx].session;
                    let doc = session.doc();
                    let full = collapse_whitespace(&doc.text_content(doc.body()));
                    let truncated = full.chars().count() > max_chars;
                    Ok(JsonValue::Object(vec![
                        field("mode", JsonValue::str("text")),
                        field("url", JsonValue::str(session.current_url())),
                        field("title", JsonValue::str(session.title())),
                        field("generation", JsonValue::num_u64(session.generation())),
                        field("text", JsonValue::str(truncate_chars(&full, max_chars))),
                        field("truncated", JsonValue::Bool(truncated)),
                    ]))
                })
            }
            other => Err(PoolError::invalid_argument(format!(
                "unsupported extract mode '{other}' (expected selector|links|headings|outline|text)"
            ))),
        }
    }

    pub(crate) fn op_events(&self, args: &JsonValue) -> Result<JsonValue, PoolError> {
        let since_seq = opt_u64(args, "since_seq")?.unwrap_or(0);
        let limit = opt_u64(args, "limit")?.unwrap_or(100).min(500) as usize;
        self.with_session(args, |entry| {
            let dropped_before_seq = entry
                .events
                .front()
                .map(|ev| ev.seq.saturating_sub(1))
                .unwrap_or(0);
            let events: Vec<JsonValue> = entry
                .events
                .iter()
                .filter(|ev| ev.seq > since_seq)
                .take(limit)
                .map(|ev| {
                    JsonValue::Object(vec![
                        field("seq", JsonValue::num_u64(ev.seq)),
                        field("kind", JsonValue::str(&ev.kind)),
                        field("detail", JsonValue::str(&ev.detail)),
                        field("url", JsonValue::str(&ev.url)),
                        field("tab_id", JsonValue::num_u64(ev.tab_id)),
                        field("at_ms", JsonValue::num_u64(ev.at_ms)),
                        field("in_memory_only", JsonValue::Bool(true)),
                    ])
                })
                .collect();
            Ok(JsonValue::Object(vec![
                field("session_id", JsonValue::str(&entry.id)),
                field("count", JsonValue::num_u64(events.len() as u64)),
                field("events", JsonValue::arr(events)),
                field("next_seq", JsonValue::num_u64(entry.next_event_seq)),
                field("dropped_before_seq", JsonValue::num_u64(dropped_before_seq)),
                field("in_memory_only", JsonValue::Bool(true)),
            ]))
        })
    }
}

fn links_impl(
    entry: &SessionEntry,
    args: &JsonValue,
    mode_tag: Option<&str>,
) -> Result<JsonValue, PoolError> {
    let filter = opt_str(args, "filter")?.map(|s| s.to_ascii_lowercase());
    let limit = opt_u64(args, "limit")?.unwrap_or(200).min(1000) as usize;
    let idx = entry.resolve_tab_index(args)?;
    let session = &entry.tabs[idx].session;
    let mut out = Vec::new();
    for (nid, raw_href, label) in session.doc().links() {
        if out.len() >= limit {
            break;
        }
        let href = session
            .url()
            .resolve(&raw_href)
            .map(|u| u.to_url_string())
            .unwrap_or(raw_href.clone());
        if let Some(f) = &filter {
            if !f.is_empty() {
                let text_hit = label.to_ascii_lowercase().contains(f);
                let href_hit = href.to_ascii_lowercase().contains(f);
                if !text_hit && !href_hit {
                    continue;
                }
            }
        }
        out.push(JsonValue::Object(vec![
            field("node_id", JsonValue::num_u64(nid as u64)),
            field("text", JsonValue::str(label)),
            field("href", JsonValue::str(href)),
        ]));
    }
    let mut entries = vec![
        field("count", JsonValue::num_u64(out.len() as u64)),
        field("links", JsonValue::arr(out)),
        field("generation", JsonValue::num_u64(session.generation())),
        field("url", JsonValue::str(session.current_url())),
    ];
    if let Some(mode) = mode_tag {
        entries.push(field("mode", JsonValue::str(mode)));
        entries.push(field("title", JsonValue::str(session.title())));
    }
    Ok(JsonValue::Object(entries))
}
