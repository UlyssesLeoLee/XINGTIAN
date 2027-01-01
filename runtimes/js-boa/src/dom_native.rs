//! Core native DOM wrapper cache (`DomHandle`), node lists, special `html`/`head`/`body`
//! creation, dynamic script/stylesheet insertion hooks, native `Document.prototype`,
//! and the top-level host installation routine wiring all native prototypes together.

use boa_engine::object::builtins::JsArray;
use boa_engine::object::ObjectInitializer;
use boa_engine::prelude::*;
use boa_engine::property::Attribute;
use boa_engine::{Context, JsError, JsResult};

use crate::{
    dom_element, dom_node, engine, events_native, fetch_native, host, location_native, selector,
    text_native, timers_native, url_native,
};

fn type_err(msg: &str) -> JsError {
    JsError::from(boa_engine::JsNativeError::typ().with_message(msg.to_string()))
}

/// Returns the cached JS wrapper for DOM `node_id`, creating a `DomHandle` native object
/// with the right prototype for its node kind/tag. The same `node_id` always maps to the
/// identical `JsObject` (`el1 === el2` holds for React fiber caches).
pub fn wrap_node(ctx: &mut Context, id: usize) -> JsObject {
    let cached = host::WRAPPERS.with(|m| m.borrow().get(&id).cloned());
    if let Some(obj) = cached {
        return obj;
    }
    let proto = host::PROTOS
        .with(|p| {
            p.borrow().as_ref().map(|ps| {
                let nt = host::with_doc(|d| d.node_type(id)).flatten().unwrap_or(1);
                match nt {
                    9 => ps.document.clone(),
                    3 => ps.text.clone(),
                    8 => ps.comment.clone(),
                    11 => ps.fragment.clone(),
                    _ => {
                        let tag = host::with_doc(|d| d.tag_name(id).map(str::to_string))
                            .flatten()
                            .unwrap_or_default()
                            .to_ascii_lowercase();
                        ps.element_proto_for_tag(&tag)
                    }
                }
            })
        })
        .unwrap_or_else(|| ObjectInitializer::new(ctx).build());
    let obj =
        ObjectInitializer::with_native_data_and_proto(host::DomHandle { node_id: id }, proto, ctx)
            .build();
    host::WRAPPERS.with(|m| {
        m.borrow_mut().insert(id, obj.clone());
    });
    obj
}

fn n_node_list_item(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let idx = a.first().and_then(JsValue::as_number).unwrap_or(-1.0);
    if idx < 0.0 {
        return Ok(JsValue::null());
    }
    if let Some(o) = this.as_object() {
        return o.get(idx as usize, ctx);
    }
    Ok(JsValue::null())
}

/// Builds a JS Array of node wrappers with a non-enumerable `.item(i)` method (L1 parity).
pub fn make_node_list(ctx: &mut Context, objs: Vec<JsObject>) -> JsObject {
    let arr: JsArray = JsArray::from_iter(objs.into_iter().map(JsValue::from), ctx);
    let obj: JsObject = arr.into();
    let _ = engine::def_method(
        &obj,
        ctx,
        "item",
        NativeFunction::from_fn_ptr(n_node_list_item),
        1,
    );
    obj
}

fn collect_tag_descendants(
    doc: &aiweb_core::html::HtmlDocument,
    root: usize,
    tag: &str,
    out: &mut Vec<usize>,
) {
    for child in doc.child_nodes(root) {
        if doc.node_type(child) == Some(1) {
            if tag == "*"
                || doc
                    .tag_name(child)
                    .is_some_and(|t| t.eq_ignore_ascii_case(tag))
            {
                out.push(child);
            }
            collect_tag_descendants(doc, child, tag, out);
        }
    }
}

pub fn collect_tag_list(ctx: &mut Context, root: usize, tag: &str) -> JsObject {
    let tag_l = tag.to_ascii_lowercase();
    let mut ids = Vec::new();
    host::with_doc(|d| collect_tag_descendants(d, root, &tag_l, &mut ids));
    let objs: Vec<JsObject> = ids.into_iter().map(|id| wrap_node(ctx, id)).collect();
    make_node_list(ctx, objs)
}

/// Finds or creates `html`/`head`/`body` elements so `document.documentElement`/`head`/`body`
/// always exist even on fragment-only or blank documents (L1 `native_special` parity).
pub fn ensure_special(_ctx: &mut Context, tag: &str) -> usize {
    let existing = host::with_doc(|d| d.elements_by_tag(tag).into_iter().next()).flatten();
    if let Some(id) = existing {
        return id;
    }
    match tag {
        "html" => host::with_doc_mut(|d| {
            let id = d.create_element("html").unwrap_or(0);
            let _ = d.append_child(d.root, id);
            id
        })
        .unwrap_or(0),
        "head" | "body" => {
            let html_id = ensure_special(_ctx, "html");
            host::with_doc_mut(|d| {
                let id = d.create_element(tag).unwrap_or(0);
                let _ = d.append_child(html_id, id);
                id
            })
            .unwrap_or(0)
        }
        _ => 0,
    }
}

/// Inspects inserted subtree node IDs and queues external `<script src>` loads and
/// `<link rel=stylesheet href>` load-event firings (deduplicated by `QUEUED_DYN`).
pub fn hook_inserted_nodes(candidates: &[usize]) {
    for &nid in candidates {
        let info = host::with_doc(|d| {
            let tag = d.tag_name(nid)?.to_ascii_lowercase();
            match tag.as_str() {
                "script" => {
                    let src = d.attr(nid, "src").unwrap_or("");
                    if src.trim().is_empty() {
                        None
                    } else {
                        Some(("external".to_string(), host::resolve_against_page(src)))
                    }
                }
                "link" => {
                    let rel = d.attr(nid, "rel").unwrap_or("").to_ascii_lowercase();
                    let href = d.attr(nid, "href").unwrap_or("");
                    if rel.split_whitespace().any(|r| r == "stylesheet") && !href.trim().is_empty()
                    {
                        Some(("stylesheet".to_string(), host::resolve_against_page(href)))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        })
        .flatten();
        if let Some((kind, url)) = info {
            let already = host::QUEUED_DYN.with(|q| !q.borrow_mut().insert(nid));
            if !already {
                host::PENDING_DYN.with(|p| {
                    p.borrow_mut().push(host::DynItem {
                        node_id: nid,
                        kind,
                        url,
                    });
                });
            }
        }
    }
}

// ---- Document native getters/setters/methods ----

fn n_doc_element_get(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = ensure_special(ctx, "html");
    Ok(JsValue::from(wrap_node(ctx, id)))
}

fn n_doc_head_get(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = ensure_special(ctx, "head");
    Ok(JsValue::from(wrap_node(ctx, id)))
}

fn n_doc_body_get(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = ensure_special(ctx, "body");
    Ok(JsValue::from(wrap_node(ctx, id)))
}

fn n_doc_title_get(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::with_doc(|d| {
        d.elements_by_tag("title")
            .into_iter()
            .next()
            .map(|id| d.text_content(id))
            .unwrap_or_default()
    })
    .unwrap_or_default();
    Ok(host::js_str(&s))
}

fn n_doc_title_set(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let v = host::arg_dom_str(a, 0, ctx)?;
    host::with_doc_mut(|d| {
        if let Some(tid) = d.elements_by_tag("title").into_iter().next() {
            let _ = d.set_text_content(tid, &v);
        } else {
            if let Ok(tid) = d.create_element("title") {
                let _ = d.set_text_content(tid, &v);
                let head_id = d
                    .elements_by_tag("head")
                    .into_iter()
                    .next()
                    .unwrap_or(d.root);
                let _ = d.append_child(head_id, tid);
            }
        }
    });
    Ok(JsValue::undefined())
}

fn n_doc_default_view_get(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(ctx.global_object()))
}

fn n_doc_active_element_get(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = host::ACTIVE_ELEMENT
        .with(|a| *a.borrow())
        .unwrap_or_else(|| host::with_doc(|d| d.body()).unwrap_or(0));
    Ok(JsValue::from(wrap_node(ctx, id)))
}

fn n_doc_ready_state_get(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::READY_STATE.with(|s| host::js_str(&s.borrow())))
}

fn n_doc_ready_state_set(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::arg_dom_str(a, 0, ctx)?;
    host::READY_STATE.with(|r| *r.borrow_mut() = s);
    Ok(JsValue::undefined())
}

fn n_doc_cookie_get(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::COOKIE_STR.with(|c| host::js_str(&c.borrow())))
}

fn n_doc_cookie_set(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let v = host::arg_dom_str(a, 0, ctx)?;
    host::COOKIE_STR.with(|c| {
        let mut b = c.borrow_mut();
        if b.is_empty() {
            b.push_str(&v);
        } else {
            b.push_str("; ");
            b.push_str(&v);
        }
    });
    Ok(JsValue::undefined())
}

fn n_doc_current_script_get(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let top = host::CURRENT_SCRIPT.with(|s| s.borrow().last().copied());
    Ok(match top {
        Some(id) => JsValue::from(wrap_node(ctx, id)),
        None => JsValue::null(),
    })
}

fn n_doc_location_get(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    ctx.global_object().get(JsString::from("location"), ctx)
}

fn n_doc_url_get(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::js_str(&host::current_href()))
}

fn n_doc_create_element(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let tag = host::arg_dom_str(a, 0, ctx)?.to_ascii_lowercase();
    let id = host::with_doc_mut(|d| d.create_element(&tag)).and_then(Result::ok);
    match id {
        Some(id) => Ok(JsValue::from(wrap_node(ctx, id))),
        None => Err(type_err("createElement failed")),
    }
}

fn n_doc_create_element_ns(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw = host::arg_dom_str(a, 1, ctx)?;
    let clean = raw.rsplit(':').next().unwrap_or(&raw).to_ascii_lowercase();
    let id = host::with_doc_mut(|d| d.create_element(&clean)).and_then(Result::ok);
    match id {
        Some(id) => Ok(JsValue::from(wrap_node(ctx, id))),
        None => Err(type_err("createElementNS failed")),
    }
}

fn n_doc_create_text_node(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::arg_dom_str(a, 0, ctx)?;
    match host::with_doc_mut(|d| d.create_text_node(&s)).and_then(Result::ok) {
        Some(id) => Ok(JsValue::from(wrap_node(ctx, id))),
        None => Err(type_err("createTextNode failed")),
    }
}

fn n_doc_create_comment(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::arg_dom_str(a, 0, ctx)?;
    match host::with_doc_mut(|d| d.create_comment(&s)).and_then(Result::ok) {
        Some(id) => Ok(JsValue::from(wrap_node(ctx, id))),
        None => Err(type_err("createComment failed")),
    }
}

fn n_doc_create_fragment(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    match host::with_doc_mut(|d| d.create_document_fragment()).and_then(Result::ok) {
        Some(id) => Ok(JsValue::from(wrap_node(ctx, id))),
        None => Err(type_err("createDocumentFragment failed")),
    }
}

fn n_doc_get_element_by_id(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id_s = host::arg_dom_str(a, 0, ctx)?;
    let found = host::with_doc(|d| d.find_by_id(&id_s)).flatten();
    Ok(match found {
        Some(id) => JsValue::from(wrap_node(ctx, id)),
        None => JsValue::null(),
    })
}

fn n_doc_get_elements_by_tag_name(
    _t: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let tag = host::arg_dom_str(a, 0, ctx)?;
    Ok(JsValue::from(collect_tag_list(ctx, 0, &tag)))
}

fn all_elements_with_class(doc: &aiweb_core::html::HtmlDocument, classes: &[String]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![doc.root];
    while let Some(cur) = stack.pop() {
        if doc.node_type(cur) == Some(1) {
            let cls_attr = doc.attr(cur, "class").unwrap_or("");
            let have: Vec<&str> = cls_attr.split_whitespace().collect();
            if classes.iter().all(|c| have.contains(&c.as_str())) {
                out.push(cur);
            }
            for &ch in doc.child_nodes(cur).iter().rev() {
                stack.push(ch);
            }
        }
    }
    out
}

fn n_doc_get_elements_by_class_name(
    _t: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let cls = host::arg_dom_str(a, 0, ctx)?;
    let classes: Vec<String> = cls.split_whitespace().map(str::to_string).collect();
    let ids = host::with_doc(|d| all_elements_with_class(d, &classes)).unwrap_or_default();
    let objs = ids.into_iter().map(|id| wrap_node(ctx, id)).collect();
    Ok(JsValue::from(make_node_list(ctx, objs)))
}

fn n_doc_get_elements_by_name(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let name = host::arg_dom_str(a, 0, ctx)?;
    let ids: Vec<usize> =
        host::with_doc(|d| collect_tag_list_ids(d, "name", &name)).unwrap_or_default();
    let objs = ids.into_iter().map(|id| wrap_node(ctx, id)).collect();
    Ok(JsValue::from(make_node_list(ctx, objs)))
}

fn collect_tag_list_ids(doc: &aiweb_core::html::HtmlDocument, attr: &str, val: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![doc.root];
    while let Some(cur) = stack.pop() {
        if doc.node_type(cur) == Some(1) && doc.attr(cur, attr) == Some(val) {
            out.push(cur);
        }
        for &ch in doc.child_nodes(cur).iter().rev() {
            stack.push(ch);
        }
    }
    out
}

fn n_doc_query_selector(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = host::arg_str(a, 0, ctx)?;
    let found =
        host::with_doc(|d| selector::query_all(d, 0, &sel, false).into_iter().next()).flatten();
    Ok(match found {
        Some(id) => JsValue::from(wrap_node(ctx, id)),
        None => JsValue::null(),
    })
}

fn n_doc_query_selector_all(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = host::arg_str(a, 0, ctx)?;
    let ids = host::with_doc(|d| selector::query_all(d, 0, &sel, true)).unwrap_or_default();
    let objs = ids.into_iter().map(|id| wrap_node(ctx, id)).collect();
    Ok(JsValue::from(make_node_list(ctx, objs)))
}

fn n_doc_create_event(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let ev = events_native::create_event(ctx, events_native::EventKind::Event, "", false, false)?;
    Ok(JsValue::from(ev))
}

fn n_range_noop(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

fn n_range_set_start(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        let v = a.first().cloned().unwrap_or(JsValue::null());
        o.set(JsString::from("startContainer"), v, false, ctx)?;
        o.set(
            JsString::from("collapsed"),
            JsValue::from(false),
            false,
            ctx,
        )?;
    }
    Ok(JsValue::undefined())
}

fn n_range_set_end(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        let v = a.first().cloned().unwrap_or(JsValue::null());
        o.set(JsString::from("endContainer"), v, false, ctx)?;
    }
    Ok(JsValue::undefined())
}

fn n_range_insert_node(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

fn n_range_create_contextual_fragment(
    _t: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let html = host::arg_dom_str(a, 0, ctx)?;
    let fid = host::with_doc_mut(|d| d.create_document_fragment()).and_then(Result::ok);
    let Some(fid) = fid else {
        return Err(type_err("createDocumentFragment failed"));
    };
    let tmp = host::with_doc_mut(|d| {
        let tmp_id = d.create_element("div")?;
        d.set_inner_html(tmp_id, &html)?;
        Ok::<usize, String>(tmp_id)
    })
    .and_then(Result::ok);
    if let Some(tmp_id) = tmp {
        let children = host::with_doc(|d| d.child_nodes(tmp_id)).unwrap_or_default();
        for ch in children {
            let _ = host::with_doc_mut(|d| d.append_child(fid, ch));
        }
    }
    Ok(JsValue::from(wrap_node(ctx, fid)))
}

fn n_doc_create_range(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let o = ObjectInitializer::new(ctx)
        .property(
            JsString::from("startContainer"),
            JsValue::null(),
            Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("endContainer"),
            JsValue::null(),
            Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("collapsed"),
            JsValue::from(true),
            Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
        )
        .build();
    engine::def_method(
        &o,
        ctx,
        "setStart",
        NativeFunction::from_fn_ptr(n_range_set_start),
        2,
    )?;
    engine::def_method(
        &o,
        ctx,
        "setEnd",
        NativeFunction::from_fn_ptr(n_range_set_end),
        2,
    )?;
    engine::def_method(
        &o,
        ctx,
        "selectNode",
        NativeFunction::from_fn_ptr(n_range_set_start),
        1,
    )?;
    engine::def_method(
        &o,
        ctx,
        "selectNodeContents",
        NativeFunction::from_fn_ptr(n_range_set_start),
        1,
    )?;
    engine::def_method(
        &o,
        ctx,
        "collapse",
        NativeFunction::from_fn_ptr(n_range_noop),
        1,
    )?;
    engine::def_method(
        &o,
        ctx,
        "detach",
        NativeFunction::from_fn_ptr(n_range_noop),
        0,
    )?;
    engine::def_method(
        &o,
        ctx,
        "insertNode",
        NativeFunction::from_fn_ptr(n_range_insert_node),
        1,
    )?;
    engine::def_method(
        &o,
        ctx,
        "createContextualFragment",
        NativeFunction::from_fn_ptr(n_range_create_contextual_fragment),
        1,
    )?;
    Ok(JsValue::from(o))
}

fn node_id_of_val(v: Option<&JsValue>) -> Option<usize> {
    v.and_then(JsValue::as_object)
        .and_then(|o| o.downcast_ref::<host::DomHandle>().map(|h| h.node_id))
}

fn n_doc_import_node(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let id = node_id_of_val(a.first());
    let deep = a.get(1).map(JsValue::to_boolean).unwrap_or(false);
    let Some(id) = id else {
        return Err(type_err("importNode requires a Node"));
    };
    match host::with_doc_mut(|d| d.clone_node(id, deep)).and_then(Result::ok) {
        Some(nid) => Ok(JsValue::from(wrap_node(ctx, nid))),
        None => Err(type_err("importNode clone failed")),
    }
}

fn n_doc_adopt_node(_t: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(a.first().cloned().unwrap_or(JsValue::null()))
}

fn n_doc_null_method(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::null())
}

fn n_doc_empty_list_method(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(make_node_list(ctx, Vec::new())))
}

fn n_doc_has_focus(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(true))
}

fn n_doc_noop(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

fn n_document_ctor(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(wrap_node(ctx, 0)))
}

fn build_document_proto(ctx: &mut Context, node_proto: &JsObject) -> JsResult<JsObject> {
    let doc = engine::mk_plain_proto(ctx, node_proto);
    engine::def_acc(
        &doc,
        ctx,
        "documentElement",
        NativeFunction::from_fn_ptr(n_doc_element_get),
        None,
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "head",
        NativeFunction::from_fn_ptr(n_doc_head_get),
        None,
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "body",
        NativeFunction::from_fn_ptr(n_doc_body_get),
        None,
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "title",
        NativeFunction::from_fn_ptr(n_doc_title_get),
        Some(NativeFunction::from_fn_ptr(n_doc_title_set)),
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "defaultView",
        NativeFunction::from_fn_ptr(n_doc_default_view_get),
        None,
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "activeElement",
        NativeFunction::from_fn_ptr(n_doc_active_element_get),
        None,
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "readyState",
        NativeFunction::from_fn_ptr(n_doc_ready_state_get),
        Some(NativeFunction::from_fn_ptr(n_doc_ready_state_set)),
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "cookie",
        NativeFunction::from_fn_ptr(n_doc_cookie_get),
        Some(NativeFunction::from_fn_ptr(n_doc_cookie_set)),
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "currentScript",
        NativeFunction::from_fn_ptr(n_doc_current_script_get),
        None,
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "location",
        NativeFunction::from_fn_ptr(n_doc_location_get),
        None,
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "URL",
        NativeFunction::from_fn_ptr(n_doc_url_get),
        None,
    )?;
    engine::def_acc(
        &doc,
        ctx,
        "documentURI",
        NativeFunction::from_fn_ptr(n_doc_url_get),
        None,
    )?;
    for (name, val) in [
        ("characterSet", "UTF-8"),
        ("charset", "UTF-8"),
        ("compatMode", "CSS1Compat"),
        ("visibilityState", "visible"),
        ("contentType", "text/html"),
    ] {
        engine::def_val(&doc, ctx, name, host::js_str(val))?;
    }
    engine::def_val(&doc, ctx, "hidden", JsValue::from(false))?;

    engine::def_method(
        &doc,
        ctx,
        "createElement",
        NativeFunction::from_fn_ptr(n_doc_create_element),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "createElementNS",
        NativeFunction::from_fn_ptr(n_doc_create_element_ns),
        2,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "createTextNode",
        NativeFunction::from_fn_ptr(n_doc_create_text_node),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "createComment",
        NativeFunction::from_fn_ptr(n_doc_create_comment),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "createDocumentFragment",
        NativeFunction::from_fn_ptr(n_doc_create_fragment),
        0,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "getElementById",
        NativeFunction::from_fn_ptr(n_doc_get_element_by_id),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "getElementsByTagName",
        NativeFunction::from_fn_ptr(n_doc_get_elements_by_tag_name),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "getElementsByClassName",
        NativeFunction::from_fn_ptr(n_doc_get_elements_by_class_name),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "getElementsByName",
        NativeFunction::from_fn_ptr(n_doc_get_elements_by_name),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "querySelector",
        NativeFunction::from_fn_ptr(n_doc_query_selector),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "querySelectorAll",
        NativeFunction::from_fn_ptr(n_doc_query_selector_all),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "createEvent",
        NativeFunction::from_fn_ptr(n_doc_create_event),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "createRange",
        NativeFunction::from_fn_ptr(n_doc_create_range),
        0,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "importNode",
        NativeFunction::from_fn_ptr(n_doc_import_node),
        2,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "adoptNode",
        NativeFunction::from_fn_ptr(n_doc_adopt_node),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "hasFocus",
        NativeFunction::from_fn_ptr(n_doc_has_focus),
        0,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "elementFromPoint",
        NativeFunction::from_fn_ptr(n_doc_null_method),
        2,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "elementsFromPoint",
        NativeFunction::from_fn_ptr(n_doc_empty_list_method),
        2,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "open",
        NativeFunction::from_fn_ptr(n_doc_noop),
        0,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "close",
        NativeFunction::from_fn_ptr(n_doc_noop),
        0,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "write",
        NativeFunction::from_fn_ptr(n_doc_noop),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "writeln",
        NativeFunction::from_fn_ptr(n_doc_noop),
        1,
    )?;
    engine::def_method(
        &doc,
        ctx,
        "getSelection",
        NativeFunction::from_fn_ptr(n_doc_null_method),
        0,
    )?;
    Ok(doc)
}

/// Builds all native prototypes and classes, registers globals, and loads JS glue.
pub fn install_dom_and_globals(ctx: &mut Context, page_url: &str) -> Result<(), String> {
    let et_proto =
        events_native::build_event_target_proto(ctx).map_err(|e| format!("et_proto: {e}"))?;
    let node_fam = dom_node::build_node_family_protos(ctx, &et_proto)
        .map_err(|e| format!("node protos: {e}"))?;
    let element_proto = dom_element::build_element_proto(ctx, &node_fam.node)
        .map_err(|e| format!("element proto: {e}"))?;
    let html_el_proto = dom_element::build_html_element_proto(ctx, &element_proto)
        .map_err(|e| format!("html element proto: {e}"))?;
    let tag_res = dom_element::build_tag_protos(ctx, &html_el_proto, &element_proto)
        .map_err(|e| format!("tag protos: {e}"))?;
    let ev_protos = events_native::build_event_protos(ctx, &et_proto)
        .map_err(|e| format!("event protos: {e}"))?;
    let url_protos = url_native::build_url_protos(ctx).map_err(|e| format!("url protos: {e}"))?;

    text_native::register_text_and_base64(ctx).map_err(|e| format!("text globals: {e}"))?;
    let (te_proto, td_proto) =
        text_native::text_protos().ok_or_else(|| "text protos missing".to_string())?;
    let storage_proto =
        location_native::build_storage_proto(ctx).map_err(|e| format!("storage proto: {e}"))?;
    let headers_proto =
        fetch_native::build_headers_proto(ctx).map_err(|e| format!("headers proto: {e}"))?;
    let document_proto =
        build_document_proto(ctx, &node_fam.node).map_err(|e| format!("document proto: {e}"))?;

    let all_tag_protos = tag_res.tag_protos.clone();

    host::PROTOS.with(|p| {
        *p.borrow_mut() = Some(host::ProtoSet {
            event_target: et_proto.clone(),
            html_element: html_el_proto.clone(),
            text: node_fam.text.clone(),
            comment: node_fam.comment.clone(),
            fragment: node_fam.fragment.clone(),
            document: document_proto.clone(),
            tag_protos: all_tag_protos,
            event: ev_protos.event.clone(),
            ui_event: ev_protos.ui_event.clone(),
            custom_event: ev_protos.custom_event.clone(),
            mouse_event: ev_protos.mouse_event.clone(),
            keyboard_event: ev_protos.keyboard_event.clone(),
            input_event: ev_protos.input_event.clone(),
            pop_state_event: ev_protos.pop_state_event.clone(),
            headers: headers_proto.clone(),
            url: url_protos.url.clone(),
            url_search_params: url_protos.url_search_params.clone(),
            text_encoder: te_proto.clone(),
            text_decoder: td_proto.clone(),
            abort_signal: ev_protos.abort_signal.clone(),
            message_port: ev_protos.message_port.clone(),
        });
    });

    dom_node::register_node_family_globals(ctx, &node_fam, &element_proto, &html_el_proto)
        .map_err(|e| format!("register node globals: {e}"))?;
    events_native::register_event_globals(ctx, &ev_protos)
        .map_err(|e| format!("register event globals: {e}"))?;
    url_native::register_url_globals(ctx, &url_protos)
        .map_err(|e| format!("register url globals: {e}"))?;
    engine::register_class(
        ctx,
        "Document",
        &document_proto,
        NativeFunction::from_fn_ptr(n_document_ctor),
        0,
    )
    .map_err(|e| format!("register Document: {e}"))?;

    location_native::register_location_history_env(ctx, &storage_proto)
        .map_err(|e| format!("location/history: {e}"))?;
    timers_native::register_timers_and_performance(ctx).map_err(|e| format!("timers/perf: {e}"))?;
    host::register_console(ctx).map_err(|e| format!("console: {e}"))?;
    location_native::set_window_aliases(ctx).map_err(|e| format!("window aliases: {e}"))?;

    fetch_native::register_fetch_globals(ctx, &headers_proto)
        .map_err(|e| format!("fetch globals: {e}"))?;

    let doc_obj = wrap_node(ctx, 0);
    engine::set_global(ctx, "document", doc_obj).map_err(|e| format!("document global: {e}"))?;

    engine::load_js_glue(ctx, page_url)?;
    Ok(())
}
