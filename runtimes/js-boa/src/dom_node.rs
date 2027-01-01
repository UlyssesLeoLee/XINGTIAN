//! Native `Node`, `CharacterData`, `Text`, `Comment`, `DocumentFragment` prototypes and methods.

use boa_engine::prelude::*;
use boa_engine::{Context, JsError, JsResult};

use crate::{dom_native, engine, host, selector};

pub const ON_PROPS: &[&str] = &[
    "onclick",
    "ondblclick",
    "oninput",
    "onchange",
    "onbeforeinput",
    "onsubmit",
    "onreset",
    "onfocus",
    "onblur",
    "onfocusin",
    "onfocusout",
    "onkeydown",
    "onkeyup",
    "onkeypress",
    "onload",
    "onerror",
    "onmouseover",
    "onmouseout",
    "onmouseenter",
    "onmouseleave",
    "onmousemove",
    "onmousedown",
    "onmouseup",
    "oncontextmenu",
    "onscroll",
    "onresize",
    "ontouchstart",
    "ontouchmove",
    "ontouchend",
    "onanimationstart",
    "onanimationend",
    "ontransitionend",
    "onpointerdown",
    "onpointerup",
    "onpointermove",
    "onpointerover",
    "onpointerout",
    "ondragstart",
    "ondragend",
    "ondrop",
    "ondragover",
    "oninvalid",
    "onselect",
];

fn dom_type_err(msg: &str) -> JsError {
    JsError::from(boa_engine::JsNativeError::typ().with_message(msg.to_string()))
}

fn on_prop_get(
    this: &JsValue,
    _args: &[JsValue],
    cap: &host::PropCap,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        let v = o.get(JsString::from(format!("__xt_on_{}", cap.name)), ctx)?;
        if v.as_object().is_some_and(|ob| ob.is_callable()) {
            return Ok(v);
        }
    }
    Ok(JsValue::null())
}

fn on_prop_set(
    this: &JsValue,
    args: &[JsValue],
    cap: &host::PropCap,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        let v = args.first().cloned().unwrap_or(JsValue::null());
        let stored = if v.as_object().is_some_and(|ob| ob.is_callable()) {
            v
        } else {
            JsValue::null()
        };
        o.set(
            JsString::from(format!("__xt_on_{}", cap.name)),
            stored,
            false,
            ctx,
        )?;
    }
    Ok(JsValue::undefined())
}

fn n_node_type_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let t = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.node_type(id)))
        .flatten()
        .unwrap_or(0);
    Ok(JsValue::from(f64::from(t)))
}

fn n_node_name_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.node_name(id)))
        .flatten()
        .unwrap_or_default();
    Ok(host::js_str(&s))
}

fn n_node_value_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.node_value(id)))
        .flatten();
    Ok(match s {
        Some(s) => host::js_str(&s),
        None => JsValue::null(),
    })
}

fn n_node_value_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let nt = host::with_doc(|d| d.node_type(id)).flatten();
        if matches!(nt, Some(3) | Some(8)) {
            let s = host::arg_dom_str(a, 0, ctx)?;
            let _ = host::with_doc_mut(|d| d.set_node_value(id, &s));
        }
    }
    Ok(JsValue::undefined())
}

fn n_text_content_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.text_content(id)))
        .unwrap_or_default();
    Ok(host::js_str(&s))
}

fn n_text_content_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let s = host::arg_dom_str(a, 0, ctx)?;
        if let Some(Err(e)) = host::with_doc_mut(|d| d.set_text_content(id, &s)) {
            host::push_diag(format!("textContent set error: {e}"));
        }
    }
    Ok(JsValue::undefined())
}

fn n_parent_node_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let p = host::this_node_id(this).and_then(|id| host::with_doc(|d| d.parent(id)).flatten());
    Ok(match p {
        Some(pid) => JsValue::from(dom_native::wrap_node(ctx, pid)),
        None => JsValue::null(),
    })
}

fn n_parent_element_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let p = host::this_node_id(this).and_then(|id| {
        host::with_doc(|d| d.parent(id).filter(|&pid| d.node_type(pid) == Some(1))).flatten()
    });
    Ok(match p {
        Some(pid) => JsValue::from(dom_native::wrap_node(ctx, pid)),
        None => JsValue::null(),
    })
}

fn n_child_nodes_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let ids = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.child_nodes(id)))
        .unwrap_or_default();
    let objs = ids
        .into_iter()
        .map(|id| dom_native::wrap_node(ctx, id))
        .collect();
    Ok(JsValue::from(dom_native::make_node_list(ctx, objs)))
}

fn n_first_child_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let c = host::this_node_id(this).and_then(|id| host::with_doc(|d| d.first_child(id)).flatten());
    Ok(match c {
        Some(cid) => JsValue::from(dom_native::wrap_node(ctx, cid)),
        None => JsValue::null(),
    })
}

fn n_last_child_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let c = host::this_node_id(this).and_then(|id| host::with_doc(|d| d.last_child(id)).flatten());
    Ok(match c {
        Some(cid) => JsValue::from(dom_native::wrap_node(ctx, cid)),
        None => JsValue::null(),
    })
}

fn n_next_sibling_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let c =
        host::this_node_id(this).and_then(|id| host::with_doc(|d| d.next_sibling(id)).flatten());
    Ok(match c {
        Some(cid) => JsValue::from(dom_native::wrap_node(ctx, cid)),
        None => JsValue::null(),
    })
}

fn n_prev_sibling_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let c = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.previous_sibling(id)).flatten());
    Ok(match c {
        Some(cid) => JsValue::from(dom_native::wrap_node(ctx, cid)),
        None => JsValue::null(),
    })
}

fn n_owner_doc_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    match host::this_node_id(this) {
        Some(0) | None => Ok(JsValue::null()),
        Some(_) => {
            let root_id = host::with_doc(|d| d.root).unwrap_or(0);
            Ok(JsValue::from(dom_native::wrap_node(ctx, root_id)))
        }
    }
}

fn n_namespace_uri_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let nt = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.node_type(id)))
        .flatten();
    Ok(if nt == Some(1) {
        host::js_str("http://www.w3.org/1999/xhtml")
    } else {
        JsValue::null()
    })
}

fn n_base_uri_get(_this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::js_str(&host::current_href()))
}

fn n_is_connected_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let c = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.is_connected(id)))
        .unwrap_or(false);
    Ok(JsValue::from(c))
}

fn node_id_from_val(v: Option<&JsValue>) -> Option<usize> {
    v.and_then(|v| v.as_object())
        .and_then(|o| o.downcast_ref::<host::DomHandle>().map(|h| h.node_id))
}

fn subtree_ids(doc: &aiweb_core::html::HtmlDocument, root: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        out.push(cur);
        for &c in doc.child_nodes(cur).iter().rev() {
            stack.push(c);
        }
    }
    out
}

fn n_append_child(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let Some(pid) = host::this_node_id(this) else {
        return Err(dom_type_err("appendChild on non-node"));
    };
    let Some(child_val) = a
        .first()
        .cloned()
        .filter(|v| !v.is_null() && !v.is_undefined())
    else {
        return Err(dom_type_err("appendChild null"));
    };
    let Some(cid) = node_id_from_val(Some(&child_val)) else {
        return Err(dom_type_err("appendChild argument is not a DOM node"));
    };
    let candidates = host::with_doc(|d| subtree_ids(d, cid)).unwrap_or_default();
    if let Some(Err(e)) = host::with_doc_mut(|d| d.append_child(pid, cid)) {
        host::push_diag(format!("appendChild error: {e}"));
    }
    dom_native::hook_inserted_nodes(&candidates);
    Ok(child_val)
}

fn n_insert_before(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let Some(pid) = host::this_node_id(this) else {
        return Err(dom_type_err("insertBefore on non-node"));
    };
    let Some(node_val) = a
        .first()
        .cloned()
        .filter(|v| !v.is_null() && !v.is_undefined())
    else {
        return Err(dom_type_err("insertBefore null"));
    };
    let Some(nid) = node_id_from_val(Some(&node_val)) else {
        return Err(dom_type_err("insertBefore node argument invalid"));
    };
    let mut ref_id = node_id_from_val(a.get(2));
    if let Some(r) = ref_id {
        let is_child = host::with_doc(|d| d.child_nodes(pid).contains(&r)).unwrap_or(false);
        if !is_child {
            ref_id = None;
        }
    }
    let candidates = host::with_doc(|d| subtree_ids(d, nid)).unwrap_or_default();
    if let Some(Err(e)) = host::with_doc_mut(|d| d.insert_before(pid, nid, ref_id)) {
        host::push_diag(format!("insertBefore error: {e}"));
    }
    dom_native::hook_inserted_nodes(&candidates);
    Ok(node_val)
}

fn n_remove_child(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let child_val = a
        .first()
        .cloned()
        .ok_or_else(|| dom_type_err("removeChild null"))?;
    let Some(pid) = host::this_node_id(this) else {
        return Err(dom_type_err("removeChild on non-node"));
    };
    if let Some(cid) = node_id_from_val(Some(&child_val)) {
        let _ = host::with_doc_mut(|d| d.remove_child(pid, cid));
    }
    Ok(child_val)
}

fn n_replace_child(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let new_val = a
        .first()
        .cloned()
        .ok_or_else(|| dom_type_err("replaceChild invalid"))?;
    let old_val = a
        .get(1)
        .cloned()
        .ok_or_else(|| dom_type_err("replaceChild invalid"))?;
    let Some(pid) = host::this_node_id(this) else {
        return Err(dom_type_err("replaceChild on non-node"));
    };
    if let (Some(nid), Some(oid)) = (
        node_id_from_val(Some(&new_val)),
        node_id_from_val(Some(&old_val)),
    ) {
        let candidates = host::with_doc(|d| subtree_ids(d, nid)).unwrap_or_default();
        if let Some(Err(e)) = host::with_doc_mut(|d| d.replace_child(pid, nid, oid)) {
            host::push_diag(format!("replaceChild fallback: {e}"));
            let is_child = host::with_doc(|d| d.child_nodes(pid).contains(&oid)).unwrap_or(false);
            if is_child {
                let _ = host::with_doc_mut(|d| d.insert_before(pid, nid, Some(oid)));
                let _ = host::with_doc_mut(|d| d.remove_child(pid, oid));
            }
        }
        dom_native::hook_inserted_nodes(&candidates);
    }
    Ok(old_val)
}

fn n_clone_node(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(id) = host::this_node_id(this) else {
        return Err(dom_type_err("cloneNode on non-node"));
    };
    let deep = !a.first().is_some_and(|v| v.as_boolean() == Some(false));
    let nid = host::with_doc_mut(|d| d.clone_node(id, deep)).and_then(Result::ok);
    Ok(match nid {
        Some(nid) => JsValue::from(dom_native::wrap_node(ctx, nid)),
        None => JsValue::null(),
    })
}

fn n_contains(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let a_id = host::this_node_id(this).unwrap_or(usize::MAX);
    let b_id = node_id_from_val(a.first()).unwrap_or(usize::MAX);
    let ok = host::with_doc(|d| d.contains(a_id, b_id)).unwrap_or(false);
    Ok(JsValue::from(ok))
}

fn n_has_child_nodes(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let has = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.child_count(id) > 0))
        .unwrap_or(false);
    Ok(JsValue::from(has))
}

fn n_normalize(_this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

fn n_replace_children(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(id) = host::this_node_id(this) else {
        return Ok(JsValue::undefined());
    };
    let mut child_ids: Vec<usize> = Vec::new();
    for arg in a {
        if let Some(cid) = node_id_from_val(Some(arg)) {
            child_ids.push(cid);
        } else {
            let txt = arg.to_string(ctx)?.to_std_string_lossy();
            if let Some(tid) = host::with_doc_mut(|d| d.create_text_node(&txt)).and_then(Result::ok)
            {
                child_ids.push(tid);
            }
        }
    }
    let old_kids = host::with_doc(|d| d.child_nodes(id)).unwrap_or_default();
    let _ = host::with_doc_mut(|d| {
        for k in old_kids {
            let _ = d.remove_child(id, k);
        }
        for cid in child_ids {
            let _ = d.append_child(id, cid);
        }
    });
    Ok(JsValue::undefined())
}

fn n_get_root_node(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let mut cur = host::this_node_id(this).unwrap_or(0);
    cur = host::with_doc(|d| {
        let mut c = cur;
        while let Some(p) = d.parent(c) {
            if d.node_type(p).is_none() {
                break;
            }
            c = p;
        }
        c
    })
    .unwrap_or(cur);
    Ok(JsValue::from(dom_native::wrap_node(ctx, cur)))
}

fn n_remove_this(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        if id != 0 {
            let _ = host::with_doc_mut(|d| {
                if let Some(p) = d.parent(id) {
                    let _ = d.remove_child(p, id);
                }
            });
        }
    }
    Ok(JsValue::undefined())
}

fn n_compare_doc_pos(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let me = host::this_node_id(this);
    let other = node_id_from_val(a.first());
    Ok(JsValue::from(if me.is_some() && me == other {
        0
    } else {
        4
    }))
}

fn insert_adjacent_by_id(
    doc: &mut aiweb_core::html::HtmlDocument,
    this_id: usize,
    pos: &str,
    node_id: usize,
) {
    match pos {
        "beforebegin" => {
            if let Some(par) = doc.parent(this_id) {
                let _ = doc.insert_before(par, node_id, Some(this_id));
            }
        }
        "afterend" => {
            if let Some(par) = doc.parent(this_id) {
                let next = doc.next_sibling(this_id);
                let _ = doc.insert_before(par, node_id, next);
            }
        }
        "afterbegin" => {
            let first = doc.first_child(this_id);
            let _ = doc.insert_before(this_id, node_id, first);
        }
        _ => {
            let _ = doc.append_child(this_id, node_id);
        }
    }
}

fn n_insert_adjacent_element(
    this: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let pos = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let el = a.get(1).cloned().unwrap_or(JsValue::undefined());
    if let (Some(this_id), Some(el_id)) = (host::this_node_id(this), node_id_from_val(Some(&el))) {
        let candidates = host::with_doc(|d| subtree_ids(d, el_id)).unwrap_or_default();
        let _ = host::with_doc_mut(|d| insert_adjacent_by_id(d, this_id, &pos, el_id));
        dom_native::hook_inserted_nodes(&candidates);
    }
    Ok(el)
}

fn n_insert_adjacent_text(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let pos = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let txt = host::arg_dom_str(a, 1, ctx)?;
    if let Some(this_id) = host::this_node_id(this) {
        let tid = host::with_doc_mut(|d| d.create_text_node(&txt)).and_then(Result::ok);
        if let Some(tid) = tid {
            let _ = host::with_doc_mut(|d| insert_adjacent_by_id(d, this_id, &pos, tid));
        }
    }
    Ok(JsValue::undefined())
}

fn n_insert_adjacent_html(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let pos = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let html = host::arg_dom_str(a, 1, ctx)?;
    let Some(this_id) = host::this_node_id(this) else {
        return Ok(JsValue::undefined());
    };
    let ids: Vec<usize> = host::with_doc_mut(|d| {
        let Ok(tmp) = d.create_element("div") else {
            return Vec::new();
        };
        if d.set_inner_html(tmp, &html).is_err() {
            return Vec::new();
        }
        d.child_nodes(tmp)
    })
    .unwrap_or_default();
    for cid in ids {
        let candidates = host::with_doc(|d| subtree_ids(d, cid)).unwrap_or_default();
        let _ = host::with_doc_mut(|d| insert_adjacent_by_id(d, this_id, &pos, cid));
        dom_native::hook_inserted_nodes(&candidates);
    }
    Ok(JsValue::undefined())
}

// ---- CharacterData ----

fn utf16_slice(units: &[u16], offset: usize, count: Option<usize>) -> String {
    let start = offset.min(units.len());
    let end = match count {
        Some(c) => start.saturating_add(c).min(units.len()),
        None => units.len(),
    };
    String::from_utf16_lossy(&units[start..end])
}

fn n_data_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.data(id).map(str::to_string)))
        .flatten()
        .unwrap_or_default();
    Ok(host::js_str(&s))
}

fn n_data_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let s = host::arg_dom_str(a, 0, ctx)?;
        let _ = host::with_doc_mut(|d| d.set_data(id, &s));
    }
    Ok(JsValue::undefined())
}

fn n_data_length_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let n = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.data(id).map(|s| s.encode_utf16().count())))
        .flatten()
        .unwrap_or(0);
    Ok(JsValue::from(n as f64))
}

fn set_data_of(this: &JsValue, s: &str) {
    if let Some(id) = host::this_node_id(this) {
        let _ = host::with_doc_mut(|d| d.set_data(id, s));
    }
}

fn n_append_data(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let cur = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.data(id).map(str::to_string)))
        .flatten()
        .unwrap_or_default();
    let add = host::arg_dom_str(a, 0, ctx)?;
    set_data_of(this, &(cur + &add));
    Ok(JsValue::undefined())
}

fn n_delete_data(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let cur: Vec<u16> = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| d.data(id).map(|s| s.encode_utf16().collect::<Vec<u16>>()))
        })
        .flatten()
        .unwrap_or_default();
    let off = a
        .first()
        .and_then(JsValue::as_number)
        .unwrap_or(0.0)
        .max(0.0) as usize;
    let cnt = a
        .get(1)
        .and_then(JsValue::as_number)
        .unwrap_or(0.0)
        .max(0.0) as usize;
    let mut out = utf16_slice(&cur, 0, Some(off));
    out.push_str(&utf16_slice(&cur, off.saturating_add(cnt), None));
    set_data_of(this, &out);
    Ok(JsValue::undefined())
}

fn n_insert_data(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let cur: Vec<u16> = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| d.data(id).map(|s| s.encode_utf16().collect::<Vec<u16>>()))
        })
        .flatten()
        .unwrap_or_default();
    let off = a
        .first()
        .and_then(JsValue::as_number)
        .unwrap_or(0.0)
        .max(0.0) as usize;
    let s = host::arg_dom_str(a, 1, ctx)?;
    let out = format!(
        "{}{}{}",
        utf16_slice(&cur, 0, Some(off)),
        s,
        utf16_slice(&cur, off, None)
    );
    set_data_of(this, &out);
    Ok(JsValue::undefined())
}

fn n_replace_data(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let cur: Vec<u16> = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| d.data(id).map(|s| s.encode_utf16().collect::<Vec<u16>>()))
        })
        .flatten()
        .unwrap_or_default();
    let off = a
        .first()
        .and_then(JsValue::as_number)
        .unwrap_or(0.0)
        .max(0.0) as usize;
    let cnt = a
        .get(1)
        .and_then(JsValue::as_number)
        .unwrap_or(0.0)
        .max(0.0) as usize;
    let s = host::arg_dom_str(a, 2, ctx)?;
    let out = format!(
        "{}{}{}",
        utf16_slice(&cur, 0, Some(off)),
        s,
        utf16_slice(&cur, off.saturating_add(cnt), None)
    );
    set_data_of(this, &out);
    Ok(JsValue::undefined())
}

fn n_substring_data(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let cur: Vec<u16> = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| d.data(id).map(|s| s.encode_utf16().collect::<Vec<u16>>()))
        })
        .flatten()
        .unwrap_or_default();
    let off = a
        .first()
        .and_then(JsValue::as_number)
        .unwrap_or(0.0)
        .max(0.0) as usize;
    let cnt = a
        .get(1)
        .and_then(JsValue::as_number)
        .map(|n| n.max(0.0) as usize);
    Ok(host::js_str(&utf16_slice(&cur, off, cnt)))
}

fn n_split_text(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(id) = host::this_node_id(this) else {
        return Ok(JsValue::null());
    };
    let cur: Vec<u16> =
        host::with_doc(|d| d.data(id).map(|s| s.encode_utf16().collect::<Vec<u16>>()))
            .flatten()
            .unwrap_or_default();
    let off = a
        .first()
        .and_then(JsValue::as_number)
        .unwrap_or(0.0)
        .max(0.0) as usize;
    let rest = utf16_slice(&cur, off, None);
    let head = utf16_slice(&cur, 0, Some(off));
    let new_id = host::with_doc_mut(|d| {
        let _ = d.set_data(id, &head);
        let nid = d.create_text_node(&rest).ok()?;
        if let Some(p) = d.parent(id) {
            let next = d.next_sibling(id);
            let _ = d.insert_before(p, nid, next);
        }
        Some(nid)
    })
    .flatten();
    Ok(match new_id {
        Some(nid) => JsValue::from(dom_native::wrap_node(ctx, nid)),
        None => JsValue::null(),
    })
}

// ---- DocumentFragment extras ----

fn n_fragment_children_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let ids: Vec<usize> = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| {
                d.child_nodes(id)
                    .into_iter()
                    .filter(|&c| d.node_type(c) == Some(1))
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();
    let objs = ids
        .into_iter()
        .map(|i| dom_native::wrap_node(ctx, i))
        .collect();
    Ok(JsValue::from(dom_native::make_node_list(ctx, objs)))
}

fn n_frag_first_elem(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let c = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| {
                d.child_nodes(id)
                    .into_iter()
                    .find(|&c| d.node_type(c) == Some(1))
            })
        })
        .flatten();
    Ok(match c {
        Some(cid) => JsValue::from(dom_native::wrap_node(ctx, cid)),
        None => JsValue::null(),
    })
}

fn n_frag_last_elem(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let c = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| {
                d.child_nodes(id)
                    .into_iter()
                    .rev()
                    .find(|&c| d.node_type(c) == Some(1))
            })
        })
        .flatten();
    Ok(match c {
        Some(cid) => JsValue::from(dom_native::wrap_node(ctx, cid)),
        None => JsValue::null(),
    })
}

fn n_frag_child_count(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let n = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| {
                d.child_nodes(id)
                    .into_iter()
                    .filter(|&c| d.node_type(c) == Some(1))
                    .count()
            })
        })
        .unwrap_or(0);
    Ok(JsValue::from(n as f64))
}

fn n_frag_get_element_by_id(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let target = host::arg_str(a, 0, ctx)?;
    let found = host::with_doc(|d| {
        let root = host::this_node_id(this).unwrap_or(0);
        subtree_ids(d, root)
            .into_iter()
            .find(|&id| id != root && d.get_attribute(id, "id") == Some(target.as_str()))
    })
    .flatten();
    Ok(match found {
        Some(id) => JsValue::from(dom_native::wrap_node(ctx, id)),
        None => JsValue::null(),
    })
}

fn n_frag_query_selector(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = host::arg_str(a, 0, ctx)?;
    let root = host::this_node_id(this).unwrap_or(0);
    let id =
        host::with_doc(|d| selector::query_all(d, root, &sel, false).into_iter().next()).flatten();
    Ok(match id {
        Some(i) => JsValue::from(dom_native::wrap_node(ctx, i)),
        None => JsValue::null(),
    })
}

fn n_frag_query_selector_all(
    this: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let sel = host::arg_str(a, 0, ctx)?;
    let root = host::this_node_id(this).unwrap_or(0);
    let ids = host::with_doc(|d| selector::query_all(d, root, &sel, true)).unwrap_or_default();
    let objs = ids
        .into_iter()
        .map(|i| dom_native::wrap_node(ctx, i))
        .collect();
    Ok(JsValue::from(dom_native::make_node_list(ctx, objs)))
}

fn n_frag_get_tag(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let tag = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let root = host::this_node_id(this).unwrap_or(0);
    Ok(JsValue::from(dom_native::collect_tag_list(ctx, root, &tag)))
}

// ---- Node-family constructors ----

fn n_text_ctor(_this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let txt = match a.first() {
        Some(v) if !v.is_undefined() => v.to_string(ctx)?.to_std_string_lossy(),
        _ => String::new(),
    };
    let id = host::with_doc_mut(|d| d.create_text_node(&txt))
        .and_then(Result::ok)
        .ok_or_else(|| dom_type_err("create_text_node failed"))?;
    Ok(JsValue::from(dom_native::wrap_node(ctx, id)))
}

fn n_comment_ctor(_this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let txt = host::arg_dom_str(a, 0, ctx)?;
    let id = host::with_doc_mut(|d| d.create_comment(&txt))
        .and_then(Result::ok)
        .ok_or_else(|| dom_type_err("create_comment failed"))?;
    Ok(JsValue::from(dom_native::wrap_node(ctx, id)))
}

fn n_fragment_ctor(_this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = host::with_doc_mut(|d| d.create_document_fragment())
        .and_then(Result::ok)
        .ok_or_else(|| dom_type_err("create_document_fragment failed"))?;
    Ok(JsValue::from(dom_native::wrap_node(ctx, id)))
}

fn n_element_like_ctor(tag: &str, ctx: &mut Context) -> JsResult<JsValue> {
    let id = host::with_doc_mut(|d| d.create_element(tag))
        .and_then(Result::ok)
        .ok_or_else(|| dom_type_err("create_element failed"))?;
    Ok(JsValue::from(dom_native::wrap_node(ctx, id)))
}

fn n_node_ctor(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_element_like_ctor("div", ctx)
}
fn n_element_ctor(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_element_like_ctor("div", ctx)
}
fn n_character_data_ctor(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_text_ctor(&JsValue::undefined(), a, ctx)
}

pub struct NodeFamilyProtos {
    pub node: JsObject,
    pub character_data: JsObject,
    pub text: JsObject,
    pub comment: JsObject,
    pub fragment: JsObject,
}

pub fn build_node_family_protos(
    ctx: &mut Context,
    event_target_proto: &JsObject,
) -> JsResult<NodeFamilyProtos> {
    let node = engine::mk_plain_proto(ctx, event_target_proto);
    engine::def_acc(
        &node,
        ctx,
        "nodeType",
        NativeFunction::from_fn_ptr(n_node_type_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "nodeName",
        NativeFunction::from_fn_ptr(n_node_name_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "nodeValue",
        NativeFunction::from_fn_ptr(n_node_value_get),
        Some(NativeFunction::from_fn_ptr(n_node_value_set)),
    )?;
    engine::def_acc(
        &node,
        ctx,
        "textContent",
        NativeFunction::from_fn_ptr(n_text_content_get),
        Some(NativeFunction::from_fn_ptr(n_text_content_set)),
    )?;
    engine::def_acc(
        &node,
        ctx,
        "parentNode",
        NativeFunction::from_fn_ptr(n_parent_node_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "parentElement",
        NativeFunction::from_fn_ptr(n_parent_element_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "childNodes",
        NativeFunction::from_fn_ptr(n_child_nodes_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "firstChild",
        NativeFunction::from_fn_ptr(n_first_child_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "lastChild",
        NativeFunction::from_fn_ptr(n_last_child_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "nextSibling",
        NativeFunction::from_fn_ptr(n_next_sibling_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "previousSibling",
        NativeFunction::from_fn_ptr(n_prev_sibling_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "ownerDocument",
        NativeFunction::from_fn_ptr(n_owner_doc_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "namespaceURI",
        NativeFunction::from_fn_ptr(n_namespace_uri_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "baseURI",
        NativeFunction::from_fn_ptr(n_base_uri_get),
        None,
    )?;
    engine::def_acc(
        &node,
        ctx,
        "isConnected",
        NativeFunction::from_fn_ptr(n_is_connected_get),
        None,
    )?;

    engine::def_method(
        &node,
        ctx,
        "appendChild",
        NativeFunction::from_fn_ptr(n_append_child),
        1,
    )?;
    engine::def_method(
        &node,
        ctx,
        "insertBefore",
        NativeFunction::from_fn_ptr(n_insert_before),
        2,
    )?;
    engine::def_method(
        &node,
        ctx,
        "removeChild",
        NativeFunction::from_fn_ptr(n_remove_child),
        1,
    )?;
    engine::def_method(
        &node,
        ctx,
        "replaceChild",
        NativeFunction::from_fn_ptr(n_replace_child),
        2,
    )?;
    engine::def_method(
        &node,
        ctx,
        "cloneNode",
        NativeFunction::from_fn_ptr(n_clone_node),
        1,
    )?;
    engine::def_method(
        &node,
        ctx,
        "contains",
        NativeFunction::from_fn_ptr(n_contains),
        1,
    )?;
    engine::def_method(
        &node,
        ctx,
        "hasChildNodes",
        NativeFunction::from_fn_ptr(n_has_child_nodes),
        0,
    )?;
    engine::def_method(
        &node,
        ctx,
        "normalize",
        NativeFunction::from_fn_ptr(n_normalize),
        0,
    )?;
    engine::def_method(
        &node,
        ctx,
        "replaceChildren",
        NativeFunction::from_fn_ptr(n_replace_children),
        0,
    )?;
    engine::def_method(
        &node,
        ctx,
        "getRootNode",
        NativeFunction::from_fn_ptr(n_get_root_node),
        0,
    )?;
    engine::def_method(
        &node,
        ctx,
        "remove",
        NativeFunction::from_fn_ptr(n_remove_this),
        0,
    )?;
    engine::def_method(
        &node,
        ctx,
        "compareDocumentPosition",
        NativeFunction::from_fn_ptr(n_compare_doc_pos),
        1,
    )?;
    engine::def_method(
        &node,
        ctx,
        "insertAdjacentElement",
        NativeFunction::from_fn_ptr(n_insert_adjacent_element),
        2,
    )?;
    engine::def_method(
        &node,
        ctx,
        "insertAdjacentText",
        NativeFunction::from_fn_ptr(n_insert_adjacent_text),
        2,
    )?;
    engine::def_method(
        &node,
        ctx,
        "insertAdjacentHTML",
        NativeFunction::from_fn_ptr(n_insert_adjacent_html),
        2,
    )?;

    for prop in ON_PROPS {
        let cap = host::PropCap {
            name: (*prop).to_string(),
        };
        let g = NativeFunction::from_copy_closure_with_captures(
            |this, a, c: &host::PropCap, ctx| on_prop_get(this, a, c, ctx),
            cap,
        );
        let cap2 = host::PropCap {
            name: (*prop).to_string(),
        };
        let s = NativeFunction::from_copy_closure_with_captures(
            |this, a, c: &host::PropCap, ctx| on_prop_set(this, a, c, ctx),
            cap2,
        );
        engine::def_acc(&node, ctx, prop, g, Some(s))?;
    }

    let cd = engine::mk_plain_proto(ctx, &node);
    engine::def_acc(
        &cd,
        ctx,
        "data",
        NativeFunction::from_fn_ptr(n_data_get),
        Some(NativeFunction::from_fn_ptr(n_data_set)),
    )?;
    engine::def_acc(
        &cd,
        ctx,
        "length",
        NativeFunction::from_fn_ptr(n_data_length_get),
        None,
    )?;
    engine::def_method(
        &cd,
        ctx,
        "appendData",
        NativeFunction::from_fn_ptr(n_append_data),
        1,
    )?;
    engine::def_method(
        &cd,
        ctx,
        "deleteData",
        NativeFunction::from_fn_ptr(n_delete_data),
        2,
    )?;
    engine::def_method(
        &cd,
        ctx,
        "insertData",
        NativeFunction::from_fn_ptr(n_insert_data),
        2,
    )?;
    engine::def_method(
        &cd,
        ctx,
        "replaceData",
        NativeFunction::from_fn_ptr(n_replace_data),
        3,
    )?;
    engine::def_method(
        &cd,
        ctx,
        "substringData",
        NativeFunction::from_fn_ptr(n_substring_data),
        2,
    )?;

    let text = engine::mk_plain_proto(ctx, &cd);
    engine::def_method(
        &text,
        ctx,
        "splitText",
        NativeFunction::from_fn_ptr(n_split_text),
        1,
    )?;
    let comment = engine::mk_plain_proto(ctx, &cd);

    let fragment = engine::mk_plain_proto(ctx, &node);
    engine::def_acc(
        &fragment,
        ctx,
        "children",
        NativeFunction::from_fn_ptr(n_fragment_children_get),
        None,
    )?;
    engine::def_acc(
        &fragment,
        ctx,
        "firstElementChild",
        NativeFunction::from_fn_ptr(n_frag_first_elem),
        None,
    )?;
    engine::def_acc(
        &fragment,
        ctx,
        "lastElementChild",
        NativeFunction::from_fn_ptr(n_frag_last_elem),
        None,
    )?;
    engine::def_acc(
        &fragment,
        ctx,
        "childElementCount",
        NativeFunction::from_fn_ptr(n_frag_child_count),
        None,
    )?;
    engine::def_method(
        &fragment,
        ctx,
        "getElementById",
        NativeFunction::from_fn_ptr(n_frag_get_element_by_id),
        1,
    )?;
    engine::def_method(
        &fragment,
        ctx,
        "querySelector",
        NativeFunction::from_fn_ptr(n_frag_query_selector),
        1,
    )?;
    engine::def_method(
        &fragment,
        ctx,
        "querySelectorAll",
        NativeFunction::from_fn_ptr(n_frag_query_selector_all),
        1,
    )?;
    engine::def_method(
        &fragment,
        ctx,
        "getElementsByTagName",
        NativeFunction::from_fn_ptr(n_frag_get_tag),
        1,
    )?;

    Ok(NodeFamilyProtos {
        node,
        character_data: cd,
        text,
        comment,
        fragment,
    })
}

pub fn register_node_family_globals(
    ctx: &mut Context,
    p: &NodeFamilyProtos,
    element_proto: &JsObject,
    html_element_proto: &JsObject,
) -> JsResult<()> {
    engine::register_class(
        ctx,
        "Node",
        &p.node,
        NativeFunction::from_fn_ptr(n_node_ctor),
        0,
    )?;
    engine::register_class(
        ctx,
        "CharacterData",
        &p.character_data,
        NativeFunction::from_fn_ptr(n_character_data_ctor),
        0,
    )?;
    engine::register_class(
        ctx,
        "Text",
        &p.text,
        NativeFunction::from_fn_ptr(n_text_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "Comment",
        &p.comment,
        NativeFunction::from_fn_ptr(n_comment_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "DocumentFragment",
        &p.fragment,
        NativeFunction::from_fn_ptr(n_fragment_ctor),
        0,
    )?;
    engine::register_class(
        ctx,
        "Element",
        element_proto,
        NativeFunction::from_fn_ptr(n_element_ctor),
        0,
    )?;
    engine::register_class(
        ctx,
        "HTMLElement",
        html_element_proto,
        NativeFunction::from_fn_ptr(n_element_ctor),
        0,
    )?;
    Ok(())
}
