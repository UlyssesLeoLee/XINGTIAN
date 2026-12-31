use super::error::PoolError;
use super::session::TabEntry;
use crate::headless_json::{field, JsonValue};
use aiweb_core::browser::BrowserSession;
use aiweb_core::html::NodeId;
use aiweb_core::http_client::HttpFetcher;
use aiweb_core::layout::Rect;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn truncate_chars(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    match s.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => s[..byte_idx].to_string(),
        None => s.to_string(),
    }
}

pub(crate) fn rect_json(r: Rect) -> JsonValue {
    JsonValue::Object(vec![
        field("x", JsonValue::num_f64(r.x as f64)),
        field("y", JsonValue::num_f64(r.y as f64)),
        field("w", JsonValue::num_f64(r.w as f64)),
        field("h", JsonValue::num_f64(r.h as f64)),
    ])
}

pub(crate) fn layout_rect(layout_rects: &[(NodeId, Rect)], node_id: NodeId) -> Option<Rect> {
    layout_rects
        .iter()
        .find(|(id, _)| *id == node_id)
        .map(|(_, r)| *r)
}

pub(crate) fn with_field(v: JsonValue, key: &str, value: JsonValue) -> JsonValue {
    match v {
        JsonValue::Object(mut entries) => {
            if let Some(slot) = entries.iter_mut().find(|(k, _)| k == key) {
                slot.1 = value;
            } else {
                entries.push(field(key, value));
            }
            JsonValue::Object(entries)
        }
        other => other,
    }
}

pub(crate) fn opt_str<'a>(args: &'a JsonValue, key: &str) -> Result<Option<&'a str>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => v.as_str().map(Some).ok_or_else(|| {
            PoolError::invalid_argument(format!("argument '{key}' must be a string"))
        }),
    }
}

pub(crate) fn opt_bool(args: &JsonValue, key: &str) -> Result<Option<bool>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => {
            if let Some(b) = v.as_bool() {
                return Ok(Some(b));
            }
            if let Some(s) = v.as_str() {
                if s.eq_ignore_ascii_case("true") {
                    return Ok(Some(true));
                }
                if s.eq_ignore_ascii_case("false") {
                    return Ok(Some(false));
                }
            }
            Err(PoolError::invalid_argument(format!(
                "argument '{key}' must be a boolean"
            )))
        }
    }
}

pub(crate) fn opt_u64(args: &JsonValue, key: &str) -> Result<Option<u64>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => {
            if let Some(n) = v.as_u64() {
                return Ok(Some(n));
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<u64>() {
                    return Ok(Some(n));
                }
            }
            Err(PoolError::invalid_argument(format!(
                "argument '{key}' must be a non-negative integer"
            )))
        }
    }
}

pub(crate) fn opt_f64(args: &JsonValue, key: &str) -> Result<Option<f64>, PoolError> {
    match args.get(key) {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => {
            if let Some(n) = v.as_f64() {
                return Ok(Some(n));
            }
            if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<f64>() {
                    if n.is_finite() {
                        return Ok(Some(n));
                    }
                }
            }
            Err(PoolError::invalid_argument(format!(
                "argument '{key}' must be a finite number"
            )))
        }
    }
}

pub(crate) fn viewport_dims(
    args: &JsonValue,
    default_vw: f32,
    default_vh: f32,
) -> Result<(f32, f32), PoolError> {
    let w_key = if args.get("viewport_width").is_some() {
        "viewport_width"
    } else {
        "width"
    };
    let h_key = if args.get("viewport_height").is_some() {
        "viewport_height"
    } else {
        "height"
    };
    let vw = opt_f64(args, w_key)?.unwrap_or(default_vw as f64) as f32;
    let vh = opt_f64(args, h_key)?.unwrap_or(default_vh as f64) as f32;
    Ok((vw.clamp(120.0, 4000.0), vh.clamp(100.0, 4000.0)))
}

pub(crate) fn make_browser_session(
    vw: f32,
    vh: f32,
    initial_url: Option<&str>,
) -> Result<BrowserSession, PoolError> {
    let mut session = match initial_url {
        Some(url) if !url.trim().is_empty() => BrowserSession::with_fetcher(
            "aiweb-headless",
            vw,
            Box::new(HttpFetcher::default()),
            url.trim(),
        ),
        _ => BrowserSession::new("aiweb-headless", vw),
    }
    .map_err(PoolError::from_engine_message)?;
    session.set_viewport_size(vw, vh);
    Ok(session)
}

pub(crate) fn ensure_agent_owner(session: &BrowserSession) -> Result<(), PoolError> {
    if session.owner_is_user() {
        return Err(PoolError::new(
            "control_owner_conflict",
            "human user currently owns this tab; write actions are fenced until user release",
        )
        .with_http_status(409)
        .with_hint("Inspect handoff state and wait for user release (handoff action='release') before agent writes."));
    }
    Ok(())
}

pub(crate) fn parse_element_ref(raw: &str) -> Result<(u64, NodeId), PoolError> {
    let Some(rest) = raw.strip_prefix('e') else {
        return Err(PoolError::invalid_argument(
            "element_ref must have format e<generation>-<node_id>",
        ));
    };
    let Some((gen_s, node_s)) = rest.split_once('-') else {
        return Err(PoolError::invalid_argument(
            "element_ref must have format e<generation>-<node_id>",
        ));
    };
    if gen_s.is_empty() || node_s.is_empty() {
        return Err(PoolError::invalid_argument("malformed element_ref numbers"));
    }
    let gen = gen_s
        .parse::<u64>()
        .map_err(|_| PoolError::invalid_argument("element_ref generation must be an integer"))?;
    let node_id = node_s
        .parse::<usize>()
        .map_err(|_| PoolError::invalid_argument("element_ref node_id must be an integer"))?;
    Ok((gen, node_id))
}

pub(crate) fn resolved_href(session: &BrowserSession, node_id: NodeId) -> JsonValue {
    match session.doc().attr(node_id, "href") {
        Some(raw) => {
            let resolved = session
                .url()
                .resolve(raw)
                .map(|u| u.to_url_string())
                .unwrap_or_else(|_| raw.to_string());
            JsonValue::str(resolved)
        }
        None => JsonValue::Null,
    }
}

pub(crate) fn element_href_string(session: &BrowserSession, node_id: NodeId) -> Option<String> {
    let raw = session.doc().attr(node_id, "href")?;
    Some(
        session
            .url()
            .resolve(raw)
            .map(|u| u.to_url_string())
            .unwrap_or_else(|_| raw.to_string()),
    )
}

pub(crate) fn find_node_rect(tab: &TabEntry, node_id: NodeId) -> Option<Rect> {
    layout_rect(&tab.session.layout().node_rects, node_id)
}

pub(crate) fn nearest_neighbor_downsample(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
) -> Vec<u8> {
    let mut out = vec![255u8; dst_w.saturating_mul(dst_h).saturating_mul(4)];
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return out;
    }
    for y in 0..dst_h {
        let sy = (y * src_h) / dst_h;
        for x in 0..dst_w {
            let sx = (x * src_w) / dst_w;
            let si = (sy * src_w + sx) * 4;
            let di = (y * dst_w + x) * 4;
            if si + 4 <= src.len() && di + 4 <= out.len() {
                out[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
    }
    out
}
