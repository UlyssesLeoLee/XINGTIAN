use aiweb_core::html::{DomNode, ElementData, HtmlDocument, NodeKind};
use aiweb_core::url::Url;
use boa_engine::{Context, JsResult, JsString, JsValue, NativeFunction};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::json::quote;

thread_local! {
    static DOM: RefCell<Option<HtmlDocument>> = const { RefCell::new(None) };
    static NODE_OVERRIDES: RefCell<HashMap<usize, u32>> = RefCell::new(HashMap::new());
    static LIVE_VALUES: RefCell<HashMap<usize, String>> = RefCell::new(HashMap::new());
}

pub fn reset_document_with_overrides(doc: HtmlDocument, overrides: HashMap<usize, u32>) {
    DOM.with(|d| *d.borrow_mut() = Some(doc));
    NODE_OVERRIDES.with(|m| *m.borrow_mut() = overrides);
}

pub fn reset_document(doc: HtmlDocument) {
    reset_document_with_overrides(doc, HashMap::new());
    LIVE_VALUES.with(|m| m.borrow_mut().clear());
}

pub fn dom_snapshot_summary(max_chars: usize) -> String {
    with_doc(|doc| doc.to_outline_text(max_chars)).unwrap_or_default()
}

fn with_doc<T>(f: impl FnOnce(&HtmlDocument) -> T) -> Option<T> {
    DOM.with(|d| d.borrow().as_ref().map(f))
}

fn valid_node(doc: &HtmlDocument, id: usize) -> bool {
    id < doc.nodes.len()
}

fn arg_id(args: &[JsValue], idx: usize) -> Option<usize> {
    let n = args.get(idx).and_then(|v| v.as_number()).unwrap_or(-1.0);
    if n.is_finite() && n >= 0.0 { Some(n as usize) } else { None }
}

fn arg_str(args: &[JsValue], idx: usize, ctx: &mut Context) -> JsResult<String> {
    match args.get(idx) {
        None => Ok(String::new()),
        Some(v) => Ok(v.to_string(ctx)?.to_std_string_escaped()),
    }
}

fn js_str(s: &str) -> JsValue { JsValue::from(JsString::from(s)) }
fn num(n: f64) -> JsValue { JsValue::from(n) }

fn node_type_inner(overrides: &HashMap<usize, u32>, doc: &HtmlDocument, id: usize) -> u32 {
    if let Some(t) = overrides.get(&id) { return *t; }
    match doc.nodes.get(id).map(|n| &n.kind) {
        Some(NodeKind::Document) => 9,
        Some(NodeKind::Element(_)) => 1,
        Some(NodeKind::Text(_)) => 3,
        None => 0,
    }
}

fn is_fragment_id(overrides: &HashMap<usize, u32>, id: usize) -> bool {
    overrides.get(&id).copied() == Some(11)
}

fn detach(doc: &mut HtmlDocument, child: usize) {
    let old_parent = doc.nodes.get(child).and_then(|n| n.parent);
    if let Some(p) = old_parent {
        if let Some(pn) = doc.nodes.get_mut(p) {
            pn.children.retain(|&c| c != child);
        }
    }
    if let Some(n) = doc.nodes.get_mut(child) {
        n.parent = None;
    }
}

fn would_cycle(doc: &HtmlDocument, parent: usize, child: usize) -> bool {
    if parent == child || child == 0 { return true; }
    let mut cur = Some(parent);
    let mut steps = 0;
    while let Some(c) = cur {
        if c == child { return true; }
        steps += 1;
        if steps > 100_000 { return true; }
        cur = doc.nodes.get(c).and_then(|n| n.parent);
    }
    false
}

fn attach_one(doc: &mut HtmlDocument, parent: usize, child: usize) -> bool {
    if !valid_node(doc, parent) || !valid_node(doc, child) { return false; }
    if would_cycle(doc, parent, child) { return false; }
    detach(doc, child);
    doc.nodes[parent].children.push(child);
    doc.nodes[child].parent = Some(parent);
    true
}

fn insert_one_before(doc: &mut HtmlDocument, parent: usize, child: usize, ref_id: i64) -> bool {
    if !valid_node(doc, parent) || !valid_node(doc, child) || child == 0 { return false; }
    if would_cycle(doc, parent, child) { return false; }
    detach(doc, child);
    let pos = if ref_id < 0 {
        None
    } else {
        doc.nodes[parent].children.iter().position(|&c| c as i64 == ref_id)
    };
    match pos {
        Some(idx) => doc.nodes[parent].children.insert(idx, child),
        None => doc.nodes[parent].children.push(child),
    }
    doc.nodes[child].parent = Some(parent);
    true
}

fn push_node(kind: NodeKind) -> Option<usize> {
    DOM.with(|d| {
        let mut b = d.borrow_mut();
        let doc = b.as_mut()?;
        if doc.nodes.len() > 200_000 { return None; }
        let id = doc.nodes.len();
        doc.nodes.push(DomNode { id, parent: None, children: Vec::new(), kind });
        Some(id)
    })
}

fn native_node_type(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let t = with_doc(|doc| NODE_OVERRIDES.with(|ov| node_type_inner(&ov.borrow(), doc, id))).unwrap_or(0);
    Ok(num(t as f64))
}

fn native_tag_name(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let t = with_doc(|doc| doc.tag_name(id).unwrap_or("").to_string()).unwrap_or_default();
    Ok(js_str(&t))
}

fn native_parent_id(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let p = with_doc(|doc| doc.nodes.get(id).and_then(|n| n.parent)).flatten();
    Ok(num(p.map(|v| v as f64).unwrap_or(-1.0)))
}

fn native_child_ids(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let s = with_doc(|doc| {
        let kids = doc.nodes.get(id).map(|n| n.children.clone()).unwrap_or_default();
        let parts: Vec<String> = kids.iter().map(|k| k.to_string()).collect();
        format!("[{}]", parts.join(","))
    }).unwrap_or_else(|| "[]".to_string());
    Ok(js_str(&s))
}

fn native_create_element(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let mut tag = arg_str(args, 0, ctx)?.to_ascii_lowercase();
    if tag.is_empty() { tag = "div".to_string(); }
    let id = push_node(NodeKind::Element(ElementData { tag, attributes: Vec::new() }));
    Ok(num(id.map(|v| v as f64).unwrap_or(-1.0)))
}

fn native_create_text(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let text = arg_str(args, 0, ctx)?;
    Ok(num(push_node(NodeKind::Text(text)).map(|v| v as f64).unwrap_or(-1.0)))
}

fn native_create_fragment(_this: &JsValue, _args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = push_node(NodeKind::Document);
    if let Some(i) = id { NODE_OVERRIDES.with(|m| m.borrow_mut().insert(i, 11)); }
    Ok(num(id.map(|v| v as f64).unwrap_or(-1.0)))
}

fn native_create_comment(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let text = arg_str(args, 0, ctx)?;
    let id = push_node(NodeKind::Text(text));
    if let Some(i) = id { NODE_OVERRIDES.with(|m| m.borrow_mut().insert(i, 8)); }
    Ok(num(id.map(|v| v as f64).unwrap_or(-1.0)))
}

fn native_append_child(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let p = args.get(0).and_then(|v| v.as_number()).unwrap_or(-1.0) as i64;
    let c = arg_id(args, 1).unwrap_or(usize::MAX);
    let ok = DOM.with(|d| {
        let mut b = d.borrow_mut();
        let Some(doc) = b.as_mut() else { return false; };
        if p < 0 { return false; }
        let p = p as usize;
        let is_frag = NODE_OVERRIDES.with(|ov| is_fragment_id(&ov.borrow(), c));
        if is_frag {
            let kids = doc.nodes.get(c).map(|n| n.children.clone()).unwrap_or_default();
            for ch in kids { attach_one(doc, p, ch); }
            if let Some(n) = doc.nodes.get_mut(c) { n.children.clear(); }
            true
        } else {
            attach_one(doc, p, c)
        }
    });
    Ok(num(if ok { c as f64 } else { -1.0 }))
}

fn native_remove_child(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let p = args.get(0).and_then(|v| v.as_number()).unwrap_or(-1.0) as i64;
    let c = arg_id(args, 1).unwrap_or(usize::MAX);
    DOM.with(|d| {
        let mut b = d.borrow_mut();
        if let Some(doc) = b.as_mut() {
            if valid_node(doc, c) && (p < 0 || doc.nodes[c].parent == Some(p as usize)) {
                detach(doc, c);
            }
        }
    });
    Ok(num(if valid_node_ret(c) { c as f64 } else { -1.0 }))
}

fn valid_node_ret(c: usize) -> bool { c != usize::MAX }

fn native_insert_before(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let p = args.get(0).and_then(|v| v.as_number()).unwrap_or(-1.0) as i64;
    let n = arg_id(args, 1).unwrap_or(usize::MAX);
    let ref_id = args.get(2).and_then(|v| v.as_number()).unwrap_or(-1.0) as i64;
    let ok = DOM.with(|d| {
        let mut b = d.borrow_mut();
        let Some(doc) = b.as_mut() else { return false; };
        if p < 0 { return false; }
        let p = p as usize;
        let is_frag = NODE_OVERRIDES.with(|ov| is_fragment_id(&ov.borrow(), n));
        if is_frag {
            let kids = doc.nodes.get(n).map(|n2| n2.children.clone()).unwrap_or_default();
            for ch in kids { insert_one_before(doc, p, ch, ref_id); }
            if let Some(node) = doc.nodes.get_mut(n) { node.children.clear(); }
            true
        } else {
            insert_one_before(doc, p, n, ref_id)
        }
    });
    Ok(num(if ok { n as f64 } else { -1.0 }))
}

fn native_set_attr(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let k = arg_str(args, 1, ctx)?.to_ascii_lowercase();
    let v = arg_str(args, 2, ctx)?;
    DOM.with(|d| {
        let mut b = d.borrow_mut();
        if let Some(doc) = b.as_mut() {
            if let Some(node) = doc.nodes.get_mut(id) {
                if let NodeKind::Element(el) = &mut node.kind {
                    if let Some(slot) = el.attributes.iter_mut().find(|(key, _)| key == &k) {
                        slot.1 = v;
                    } else {
                        el.attributes.push((k, v));
                    }
                }
            }
        }
    });
    Ok(JsValue::undefined())
}

fn native_get_attr(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let k = arg_str(args, 1, ctx)?.to_ascii_lowercase();
    let val = with_doc(|doc| {
        doc.attr(id, &k).map(|s| s.to_string())
    }).flatten();
    Ok(match val {
        Some(v) => js_str(&v),
        None => JsValue::null(),
    })
}

fn native_remove_attr(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let k = arg_str(args, 1, ctx)?.to_ascii_lowercase();
    DOM.with(|d| {
        let mut b = d.borrow_mut();
        if let Some(doc) = b.as_mut() {
            if let Some(node) = doc.nodes.get_mut(id) {
                if let NodeKind::Element(el) = &mut node.kind {
                    el.attributes.retain(|(key, _)| key != &k);
                }
            }
        }
    });
    Ok(JsValue::undefined())
}

fn native_attr_names(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let names: Vec<String> = with_doc(|doc| match &doc.nodes[id].kind {
        NodeKind::Element(el) => el.attributes.iter().map(|(k, _)| k.clone()).collect(),
        _ => Vec::new(),
    }).unwrap_or_default();
    Ok(js_str(&crate::json::json_array_of_strings(&names)))
}

fn text_content_excluding_comments(doc: &HtmlDocument, ov: &HashMap<usize, u32>, id: usize, top: bool) -> String {
    if !valid_node(doc, id) { return String::new(); }
    let nt = node_type_inner(ov, doc, id);
    if nt == 8 { return if top { match &doc.nodes[id].kind { NodeKind::Text(s) => s.clone(), _ => String::new() } } else { String::new() }; }
    if let NodeKind::Text(s) = &doc.nodes[id].kind { return s.clone(); }
    let mut out = String::new();
    for &c in &doc.nodes[id].children {
        out.push_str(&text_content_excluding_comments(doc, ov, c, false));
    }
    out
}

fn native_text_content(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let s = with_doc(|doc| NODE_OVERRIDES.with(|ov| text_content_excluding_comments(doc, &ov.borrow(), id, true))).unwrap_or_default();
    Ok(js_str(&s))
}

fn native_set_text_content(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let text = arg_str(args, 1, ctx)?;
    DOM.with(|d| {
        let mut b = d.borrow_mut();
        let Some(doc) = b.as_mut() else { return; };
        if !valid_node(doc, id) { return; }
        if let NodeKind::Text(s) = &mut doc.nodes[id].kind {
            *s = text;
            return;
        }
        let kids = std::mem::take(&mut doc.nodes[id].children);
        for ch in kids {
            if let Some(cn) = doc.nodes.get_mut(ch) { cn.parent = None; }
        }
        if !text.is_empty() {
            let tid = doc.nodes.len();
            doc.nodes.push(DomNode { id: tid, parent: Some(id), children: Vec::new(), kind: NodeKind::Text(text) });
            doc.nodes[id].children.push(tid);
        }
    });
    Ok(JsValue::undefined())
}

fn escape_text(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

fn is_void_tag(tag: &str) -> bool {
    matches!(tag, "area"|"base"|"br"|"col"|"embed"|"hr"|"img"|"input"|"link"|"meta"|"param"|"source"|"track"|"wbr")
}

fn serialize_node(doc: &HtmlDocument, ov: &HashMap<usize, u32>, id: usize, out: &mut String, seen: &mut HashSet<usize>) {
    if !valid_node(doc, id) || !seen.insert(id) { return; }
    let t = node_type_inner(ov, doc, id);
    match &doc.nodes[id].kind {
        NodeKind::Text(s) => {
            if t == 8 {
                out.push_str("<!--");
                out.push_str(s);
                out.push_str("-->");
            } else {
                escape_text(s, out);
            }
        }
        NodeKind::Element(el) => {
            out.push('<');
            out.push_str(&el.tag);
            for (k, v) in &el.attributes {
                out.push(' ');
                out.push_str(k);
                out.push_str("=\"");
                escape_text(v, out);
                out.push('"');
            }
            out.push('>');
            if !is_void_tag(&el.tag) {
                for &c in &doc.nodes[id].children {
                    serialize_node(doc, ov, c, out, seen);
                }
                out.push_str("</");
                out.push_str(&el.tag);
                out.push('>');
            }
        }
        NodeKind::Document => {
            for &c in &doc.nodes[id].children {
                serialize_node(doc, ov, c, out, seen);
            }
        }
    }
}

fn native_inner_html(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let s = with_doc(|doc| {
        NODE_OVERRIDES.with(|ov| {
            let mut out = String::new();
            let mut seen = HashSet::new();
            if let Some(n) = doc.nodes.get(id) {
                for &c in &n.children { serialize_node(doc, &ov.borrow(), c, &mut out, &mut seen); }
            }
            out
        })
    }).unwrap_or_default();
    Ok(js_str(&s))
}

fn native_outer_html(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let s = with_doc(|doc| {
        NODE_OVERRIDES.with(|ov| {
            let mut out = String::new();
            serialize_node(doc, &ov.borrow(), id, &mut out, &mut HashSet::new());
            out
        })
    }).unwrap_or_default();
    Ok(js_str(&s))
}

fn copy_foreign_subtree(dst: &mut HtmlDocument, src: &HtmlDocument, src_id: usize, parent: usize) -> Option<usize> {
    let sn = src.nodes.get(src_id)?;
    let kind = match &sn.kind {
        NodeKind::Text(s) => NodeKind::Text(s.clone()),
        NodeKind::Element(el) => NodeKind::Element(el.clone()),
        NodeKind::Document => NodeKind::Document,
    };
    let id = dst.nodes.len();
    if id > 200_000 { return None; }
    dst.nodes.push(DomNode { id, parent: Some(parent), children: Vec::new(), kind });
    dst.nodes[parent].children.push(id);
    for &ch in &sn.children {
        copy_foreign_subtree(dst, src, ch, id);
    }
    Some(id)
}

fn native_set_inner_html(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let html = arg_str(args, 1, ctx)?;
    let wrapped = format!("<div>{}</div>", html);
    let parsed = HtmlDocument::parse(&wrapped);
    let Some(&div_id) = parsed.elements_by_tag("div").first() else { return Ok(JsValue::undefined()); };
    DOM.with(|d| {
        let mut b = d.borrow_mut();
        let Some(doc) = b.as_mut() else { return; };
        if !valid_node(doc, id) { return; }
        let kids = std::mem::take(&mut doc.nodes[id].children);
        for ch in kids {
            if let Some(cn) = doc.nodes.get_mut(ch) { cn.parent = None; }
        }
        for &ch in &parsed.nodes[div_id].children {
            copy_foreign_subtree(doc, &parsed, ch, id);
        }
    });
    Ok(JsValue::undefined())
}

fn clone_subtree(doc: &mut HtmlDocument, live_values: &HashMap<usize, String>, src_id: usize, deep: bool) -> Option<usize> {
    let sn = doc.nodes.get(src_id)?.clone();
    let id = doc.nodes.len();
    let kind = match sn.kind {
        NodeKind::Text(s) => NodeKind::Text(s),
        NodeKind::Element(el) => NodeKind::Element(el),
        NodeKind::Document => NodeKind::Document,
    };
    doc.nodes.push(DomNode { id, parent: None, children: Vec::new(), kind });
    if let Some(v) = live_values.get(&src_id) {
        // handled by caller live_values insertion
        let _ = v;
    }
    if deep {
        let orig_kids: Vec<usize> = sn.children;
        for ch in orig_kids {
            if let Some(cid) = clone_subtree(doc, live_values, ch, true) {
                doc.nodes[id].children.push(cid);
                doc.nodes[cid].parent = Some(id);
            }
        }
    }
    Some(id)
}

fn native_clone_node(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let src_id = arg_id(args, 0).unwrap_or(usize::MAX);
    let deep = args.get(1).and_then(|v| v.as_boolean()).unwrap_or(true);
    let new_id = DOM.with(|d| {
        let mut b = d.borrow_mut();
        b.as_mut().and_then(|doc| {
            let before_kids = doc.nodes.get(src_id).map(|n| n.children.len()).unwrap_or(0);
            let _ = before_kids;
            clone_subtree(doc, &LIVE_VALUES.with(|m| m.borrow().clone()), src_id, deep)
        })
    });
    if let Some(nid) = new_id {
        let kind_ov: Option<u32> = NODE_OVERRIDES.with(|m| m.borrow().get(&src_id).copied());
        if let Some(k) = kind_ov { NODE_OVERRIDES.with(|m| m.borrow_mut().insert(nid, k)); }
        let lv = LIVE_VALUES.with(|m| m.borrow().get(&src_id).cloned());
        if let Some(v) = lv { LIVE_VALUES.with(|m| m.borrow_mut().insert(nid, v)); }
    }
    Ok(num(new_id.map(|v| v as f64).unwrap_or(-1.0)))
}

fn native_get_value(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let v = LIVE_VALUES.with(|m| m.borrow().get(&id).cloned());
    let val = v.or_else(|| {
        with_doc(|doc| {
            let live_attr = doc.attr(id, "value").map(|s| s.to_string());
            match live_attr {
                Some(s) => Some(s),
                None if doc.tag_name(id) == Some("textarea") => Some(doc.text_content(id)),
                None => Some(String::new()),
            }
        }).flatten()
    }).unwrap_or_default();
    Ok(js_str(&val))
}

fn native_set_value(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = arg_id(args, 0).unwrap_or(usize::MAX);
    let v = arg_str(args, 1, ctx)?;
    LIVE_VALUES.with(|m| m.borrow_mut().insert(id, v));
    Ok(JsValue::undefined())
}

fn native_get_rect(_this: &JsValue, _args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(js_str("{\"x\":0,\"y\":0,\"width\":200,\"height\":30,\"top\":0,\"left\":0,\"right\":200,\"bottom\":30}"))
}

fn native_special(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let tag = arg_str(args, 0, ctx)?.to_ascii_lowercase();
    let id = DOM.with(|d| {
        let mut b = d.borrow_mut();
        let doc = b.as_mut()?;
        let existing = doc.elements_by_tag(&tag).into_iter().next();
        if let Some(e) = existing { return Some(e); }
        let parent = if tag == "html" {
            doc.root
        } else if tag == "head" || tag == "body" {
            let html = doc.elements_by_tag("html").into_iter().next().unwrap_or(doc.root);
            let hid = html;
            let eid = doc.nodes.len();
            doc.nodes.push(DomNode { id: eid, parent: Some(hid), children: Vec::new(), kind: NodeKind::Element(ElementData { tag: tag.clone(), attributes: Vec::new() }) });
            doc.nodes[hid].children.push(eid);
            return Some(eid);
        } else {
            doc.root
        };
        let eid = doc.nodes.len();
        doc.nodes.push(DomNode { id: eid, parent: Some(parent), children: Vec::new(), kind: NodeKind::Element(ElementData { tag, attributes: Vec::new() }) });
        doc.nodes[parent].children.push(eid);
        Some(eid)
    }).unwrap_or(0);
    Ok(num(id as f64))
}

fn native_contains(_this: &JsValue, args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let a = arg_id(args, 0).unwrap_or(usize::MAX);
    let b = arg_id(args, 1).unwrap_or(usize::MAX);
    let res = with_doc(|doc| {
        let mut cur = Some(b);
        let mut steps = 0;
        while let Some(c) = cur {
            if c == a { return true; }
            steps += 1;
            if steps > 100_000 { return false; }
            cur = doc.nodes.get(c).and_then(|n| n.parent);
        }
        false
    }).unwrap_or(false);
    Ok(JsValue::from(res))
}

fn native_find_by_id(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id_str = arg_str(args, 0, ctx)?;
    let found = with_doc(|doc| doc.find_by_id(&id_str)).flatten();
    Ok(num(found.map(|v| v as f64).unwrap_or(-1.0)))
}

fn native_elements_by_tag(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let tag = arg_str(args, 0, ctx)?.to_ascii_lowercase();
    let root_id = args.get(1).and_then(|v| v.as_number()).unwrap_or(0.0) as usize;
    let s = with_doc(|doc| {
        let mut out = Vec::new();
        let root = if root_id < doc.nodes.len() { root_id } else { doc.root };
        let mut stack = vec![root];
        while let Some(cur) = stack.pop() {
            if let Some(t) = doc.tag_name(cur) {
                if tag == "*" || t == tag { out.push(cur); }
            }
            if let Some(n) = doc.nodes.get(cur) {
                for &c in n.children.iter().rev() { stack.push(c); }
            }
        }
        let parts: Vec<String> = out.iter().map(|k| k.to_string()).collect();
        format!("[{}]", parts.join(","))
    }).unwrap_or_else(|| "[]".to_string());
    Ok(js_str(&s))
}

fn decode_chunked(raw: &[u8]) -> Vec<u8> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    while pos < raw.len() {
        let Some(nl) = raw[pos..].windows(2).position(|w| w == b"\r\n") else { break };
        let line = String::from_utf8_lossy(&raw[pos..pos + nl]);
        let hex_part = line.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(hex_part, 16) else { break };
        pos += nl + 2;
        if size == 0 { break; }
        if pos + size > raw.len() {
            out.extend_from_slice(&raw[pos..]);
            return out;
        }
        out.extend_from_slice(&raw[pos..pos + size]);
        pos += size + 2;
    }
    out
}

fn simple_header_pairs(headers_json: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    // Minimal parser for a flat string-to-string JSON object produced by our own JS.
    let s = headers_json.trim();
    if !s.starts_with('{') || !s.ends_with('}') { return out; }
    let inner = &s[1..s.len() - 1];
    let mut chars = inner.chars().peekable();
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            if c == '\\' {
                if let Some(n) = chars.next() { cur.push(n); }
            } else if c == '"' {
                in_str = false;
                tokens.push(std::mem::take(&mut cur));
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_str = true;
        } else if c == ':' || c == ',' {
            tokens.push(std::mem::take(&mut cur).trim().to_string());
        }
    }
    let rest = cur.trim();
    if !rest.is_empty() { tokens.push(rest.to_string()); }
    // Expect sequence: key, value, key, value (with possible bare empty between commas)
    let mut clean: Vec<String> = tokens.into_iter().filter(|t| !t.is_empty()).collect();
    if clean.len() % 2 != 0 { clean.pop(); }
    for pair in clean.chunks(2) {
        out.push((pair[0].clone(), pair[1].clone()));
    }
    out
}

fn std_loopback_http(
    url: &Url,
    method: &str,
    body: &str,
    extra_headers: &[(String, String)],
) -> Result<(u16, String, Vec<(String, String)>, Vec<u8>), String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;
    if url.scheme != "http" {
        return Err("non_http_scheme".to_string());
    }
    if url.host != "127.0.0.1" && url.host != "localhost" {
        return Err(format!("loopback_only_guard_rejected_host:{}", url.host));
    }
    let port = url.port.unwrap_or(80);
    let mut path = url.path.clone();
    if !path.starts_with('/') { path = format!("/{}", path); }
    if let Some(q) = &url.query {
        if !q.is_empty() { path.push_str(&format!("?{}", q)); }
    }
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_millis(8000))).ok();
    s.set_write_timeout(Some(Duration::from_millis(5000))).ok();
    let m = if method.is_empty() { "GET" } else { method };
    let mut req = format!(
        "{} {} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\nAccept: */*\r\nAccept-Encoding: identity\r\n",
        m, path, url.host, port
    );
    let has_cl = extra_headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-length"));
    for (k, v) in extra_headers {
        if k.eq_ignore_ascii_case("host") || k.eq_ignore_ascii_case("connection")
            || k.eq_ignore_ascii_case("content-length") || k.eq_ignore_ascii_case("accept-encoding") {
            continue;
        }
        req.push_str(&format!("{}: {}\r\n", k, v.replace(['\r', '\n'], "")));
    }
    if m.eq_ignore_ascii_case("POST") || !body.is_empty() {
        if !has_cl { req.push_str(&format!("Content-Length: {}\r\n", body.len())); }
        req.push_str(&format!("Content-Type: {}\r\n", "text/plain;charset=UTF-8"));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    if !body.is_empty() {
        s.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    }
    let mut buf = Vec::new();
    let mut tmp = [0u8; 16384];
    loop {
        match s.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() > 32 * 1024 * 1024 { break; }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => break,
            Err(e) => {
                if !buf.is_empty() { break; }
                return Err(e.to_string());
            }
        }
    }
    let Some(sep) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(format!("malformed_http_response:{} bytes", buf.len()));
    };
    let head = String::from_utf8_lossy(&buf[..sep]).to_string();
    let raw_body = &buf[sep + 4..];
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line.split_whitespace().nth(1).and_then(|x| x.parse().ok()).unwrap_or(0);
    let reason = status_line.split_whitespace().skip(2).collect::<Vec<_>>().join(" ");
    let mut hdrs: Vec<(String, String)> = Vec::new();
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            hdrs.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    let is_chunked = hdrs.iter().any(|(k, v)| k == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked"));
    let body_bytes = if is_chunked { decode_chunked(raw_body) } else { raw_body.to_vec() };
    Ok((status, reason, hdrs, body_bytes))
}

fn native_fetch_sync(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let url_s = arg_str(args, 0, ctx)?;
    let method = arg_str(args, 1, ctx)?;
    let body = arg_str(args, 2, ctx)?;
    let headers_json = if args.len() >= 4 { arg_str(args, 3, ctx)? } else { "{}".to_string() };
    let extra_headers = simple_header_pairs(&headers_json);
    let mut current_url_s = url_s.clone();
    let mut hops = 0u32;
    loop {
        let parsed = Url::parse(&current_url_s);
        let Ok(url) = parsed else {
            let msg = parsed.err().unwrap_or_else(|| "url parse error".to_string());
            return Ok(js_str(&format!(
                "{{\"transport_error\":true,\"status\":0,\"status_text\":\"\",\"body\":\"\",\"ok\":false,\"content_type\":\"\",\"error\":{}}}",
                quote(&format!("invalid_url: {}", msg))
            )));
        };
        match std_loopback_http(&url, &method, &body, &extra_headers) {
            Ok((status, reason, hdrs, body_bytes)) => {
                let loc = hdrs.iter().find(|(k, _)| k == "location").map(|(_, v)| v.clone());
                if (status == 301 || status == 302 || status == 303 || status == 307 || status == 308) && loc.is_some() && hops < 5 {
                    hops += 1;
                    let next_u = Url::parse(loc.as_ref().unwrap()).or_else(|_| url.resolve(loc.as_ref().unwrap()));
                    match next_u {
                        Ok(nu) => { current_url_s = nu.to_url_string(); continue; }
                        Err(_) => {}
                    }
                }
                let body = String::from_utf8_lossy(&body_bytes).to_string();
                let ct = hdrs.iter().find(|(k, _)| k == "content-type").map(|(_, v)| v.clone()).unwrap_or_default();
                let h_obj: Vec<String> = hdrs.iter().map(|(k, v)| format!("{}:{}", quote(k), quote(v))).collect();
                let ok = (200..300).contains(&status);
                let out = format!(
                    "{{\"transport_error\":false,\"status\":{},\"status_text\":{},\"body\":{},\"ok\":{},\"content_type\":{},\"headers\":{{{}}},\"url\":{},\"method_note\":{}}}",
                    status, quote(&reason), quote(&body), ok, quote(&ct), h_obj.join(","), quote(&current_url_s), quote("pure_std_tcpstream_custom_headers_chunked_decoded_loopback_only")
                );
                return Ok(js_str(&out));
            }
            Err(e) => {
                return Ok(js_str(&format!(
                    "{{\"transport_error\":true,\"status\":0,\"status_text\":\"\",\"body\":\"\",\"ok\":false,\"content_type\":\"\",\"error\":{}}}",
                    quote(&e)
                )));
            }
        }
    }
}

pub fn register_all(ctx: &mut Context) -> Result<(), String> {
    let regs: &[(&str, usize, NativeFunction)] = &[
        ("__dom_node_type", 1, NativeFunction::from_fn_ptr(native_node_type)),
        ("__dom_tag_name", 1, NativeFunction::from_fn_ptr(native_tag_name)),
        ("__dom_parent_id", 1, NativeFunction::from_fn_ptr(native_parent_id)),
        ("__dom_child_ids", 1, NativeFunction::from_fn_ptr(native_child_ids)),
        ("__dom_create_element", 1, NativeFunction::from_fn_ptr(native_create_element)),
        ("__dom_create_text", 1, NativeFunction::from_fn_ptr(native_create_text)),
        ("__dom_create_fragment", 0, NativeFunction::from_fn_ptr(native_create_fragment)),
        ("__dom_create_comment", 1, NativeFunction::from_fn_ptr(native_create_comment)),
        ("__dom_append_child", 2, NativeFunction::from_fn_ptr(native_append_child)),
        ("__dom_remove_child", 2, NativeFunction::from_fn_ptr(native_remove_child)),
        ("__dom_insert_before", 3, NativeFunction::from_fn_ptr(native_insert_before)),
        ("__dom_set_attr", 3, NativeFunction::from_fn_ptr(native_set_attr)),
        ("__dom_get_attr", 2, NativeFunction::from_fn_ptr(native_get_attr)),
        ("__dom_remove_attr", 2, NativeFunction::from_fn_ptr(native_remove_attr)),
        ("__dom_attr_names", 1, NativeFunction::from_fn_ptr(native_attr_names)),
        ("__dom_text_content", 1, NativeFunction::from_fn_ptr(native_text_content)),
        ("__dom_set_text_content", 2, NativeFunction::from_fn_ptr(native_set_text_content)),
        ("__dom_inner_html", 1, NativeFunction::from_fn_ptr(native_inner_html)),
        ("__dom_set_inner_html", 2, NativeFunction::from_fn_ptr(native_set_inner_html)),
        ("__dom_outer_html", 1, NativeFunction::from_fn_ptr(native_outer_html)),
        ("__dom_clone_node", 2, NativeFunction::from_fn_ptr(native_clone_node)),
        ("__dom_get_value", 1, NativeFunction::from_fn_ptr(native_get_value)),
        ("__dom_set_value", 2, NativeFunction::from_fn_ptr(native_set_value)),
        ("__dom_get_rect", 0, NativeFunction::from_fn_ptr(native_get_rect)),
        ("__dom_special", 1, NativeFunction::from_fn_ptr(native_special)),
        ("__dom_contains", 2, NativeFunction::from_fn_ptr(native_contains)),
        ("__dom_find_by_id", 1, NativeFunction::from_fn_ptr(native_find_by_id)),
        ("__dom_elements_by_tag", 2, NativeFunction::from_fn_ptr(native_elements_by_tag)),
        ("__fetch_sync", 4, NativeFunction::from_fn_ptr(native_fetch_sync)),
    ];
    for (name, len, f) in regs {
        ctx.register_global_builtin_callable(JsString::from(*name), *len, f.clone())
            .map_err(|e| format!("register {} failed: {}", name, e))?;
    }
    Ok(())
}


fn hex_encode_bytes(b: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(b.len() * 2);
    for &x in b { s.push(H[(x >> 4) as usize] as char); s.push(H[(x & 15) as usize] as char); }
    s
}
fn hex_decode_str(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16).unwrap_or(0);
        let lo = (bytes[i + 1] as char).to_digit(16).unwrap_or(0);
        out.push(((hi << 4) | lo) as u8);
        i += 2;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// Compensate for aiweb-core html parser dropping HTML comments (needed by React Suspense / text markers).
pub fn parse_html_preserving_comments(html: &str) -> (HtmlDocument, HashMap<usize, u32>) {
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 4 <= bytes.len() && &bytes[i..i + 4] == b"<!--" {
            if let Some(end_rel) = html[i + 4..].find("-->") {
                let inner = &html[i + 4..i + 4 + end_rel];
                out.push_str("<x-xt-cmt data-hex=\"");
                out.push_str(&hex_encode_bytes(inner.as_bytes()));
                out.push_str("\"></x-xt-cmt>");
                i += 4 + end_rel + 3;
                continue;
            }
        }
        // Skip rawtext blocks (script/style) untouched so '<!--' inside JS strings is not rewritten.
        let low_tail = html[i..].get(..8).unwrap_or("").to_ascii_lowercase();
        if low_tail.starts_with("<script") || low_tail.starts_with("<style") {
            let close_tag = if low_tail.starts_with("<script") { "</script" } else { "</style" };
            if let Some(cpos) = html[i..].to_ascii_lowercase().find(close_tag) {
                let after_close = cpos + close_tag.len();
                if let Some(gt) = html[i + after_close..].find('>') {
                    let end = i + after_close + gt + 1;
                    out.push_str(&html[i..end]);
                    i = end;
                    continue;
                }
            }
        }
        let ch = html[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    let mut doc = HtmlDocument::parse(&out);
    let mut overrides = HashMap::new();
    let cmt_ids = doc.elements_by_tag("x-xt-cmt");
    for id in cmt_ids {
        let hex = doc.attr(id, "data-hex").unwrap_or("").to_string();
        let text = hex_decode_str(&hex);
        doc.nodes[id].kind = NodeKind::Text(text);
        overrides.insert(id, 8u32);
    }
    (doc, overrides)
}
