//! Native `Element`, `HTMLElement` and tag-specific HTML prototypes, reflected attributes,
//! live form `value` accessors (React `_valueTracker` compatible), geometry rect objects and
//! DOM helper bridges (`style`, `dataset`, `classList`, `attributes` Proxies).

use boa_engine::object::builtins::JsArray;
use boa_engine::object::ObjectInitializer;
use boa_engine::prelude::*;
use boa_engine::{Context, JsError, JsResult};

use crate::{dom_native, engine, events_native, host, selector, url_native};

fn invalid_dom_err(msg: &str) -> JsError {
    JsError::from(boa_engine::JsNativeError::typ().with_message(msg.to_string()))
}

fn attr_str(id: usize, name: &str) -> String {
    host::with_doc(|d| d.get_attribute(id, name).map(str::to_string))
        .flatten()
        .unwrap_or_default()
}

fn set_attr(id: usize, name: &str, val: &str) {
    if let Some(Err(e)) = host::with_doc_mut(|d| d.set_attribute(id, name, val)) {
        host::push_diag(format!("setAttribute error: {e}"));
    }
}

fn remove_attr(id: usize, name: &str) {
    let _ = host::with_doc_mut(|d| d.remove_attribute(id, name));
}

fn input_value_of(id: usize) -> String {
    host::with_doc(|d| {
        if let Some(v) = d.input_value(id) {
            return v;
        }
        if d.tag_name(id) == Some("textarea") {
            return d.text_content(id);
        }
        String::new()
    })
    .unwrap_or_default()
}

pub fn set_input_value_native(id: usize, val: &str) {
    let _ = host::with_doc_mut(|d| d.set_input_value(id, val));
}

fn n_value_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::this_node_id(this)
        .map(|id| host::js_str(&input_value_of(id)))
        .unwrap_or(JsValue::undefined()))
}

fn n_value_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let v = host::arg_dom_str(a, 0, ctx)?;
        set_input_value_native(id, &v);
    }
    Ok(JsValue::undefined())
}

fn n_default_value_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let v = host::this_node_id(this)
        .map(|id| attr_str(id, "value"))
        .unwrap_or_default();
    Ok(host::js_str(&v))
}

fn n_default_value_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let v = host::arg_dom_str(a, 0, ctx)?;
        set_attr(id, "value", &v);
    }
    Ok(JsValue::undefined())
}

fn n_get_attribute(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let v = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.get_attribute(id, &k).map(str::to_string)).flatten());
    Ok(match v {
        Some(s) => host::js_str(&s),
        None => JsValue::null(),
    })
}

fn n_set_attribute(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let v = match a.get(1) {
        None => "null".to_string(),
        Some(x) if x.is_null() || x.is_undefined() => "null".to_string(),
        Some(x) => x.to_string(ctx)?.to_std_string_lossy(),
    };
    if let Some(id) = host::this_node_id(this) {
        set_attr(id, &k, &v);
    }
    Ok(JsValue::undefined())
}

fn n_remove_attribute(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    if let Some(id) = host::this_node_id(this) {
        remove_attr(id, &k);
    }
    Ok(JsValue::undefined())
}

fn n_has_attribute(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let has = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.has_attribute(id, &k)))
        .unwrap_or(false);
    Ok(JsValue::from(has))
}

fn n_has_attributes(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let has = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.attribute_count(id) > 0))
        .unwrap_or(false);
    Ok(JsValue::from(has))
}

fn n_toggle_attribute(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let Some(id) = host::this_node_id(this) else {
        return Ok(JsValue::from(false));
    };
    let has = host::with_doc(|d| d.has_attribute(id, &k)).unwrap_or(false);
    let want = a
        .get(1)
        .filter(|v| !v.is_undefined())
        .and_then(JsValue::as_boolean)
        .unwrap_or(!has);
    if want && !has {
        set_attr(id, &k, "");
    } else if !want && has {
        remove_attr(id, &k);
    }
    Ok(JsValue::from(want))
}

fn n_get_attribute_names(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let names: Vec<JsValue> = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.get_attribute_names(id)))
        .unwrap_or_default()
        .into_iter()
        .map(|s| host::js_str(&s))
        .collect();
    let arr = JsArray::from_iter(names, ctx);
    let o: JsObject = arr.into();
    Ok(JsValue::from(o))
}

fn n_set_attribute_ns(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let shifted = [
        a.get(1).cloned().unwrap_or(JsValue::undefined()),
        a.get(2).cloned().unwrap_or(JsValue::undefined()),
    ];
    n_set_attribute(this, &shifted, ctx)
}
fn n_get_attribute_ns(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_get_attribute(
        this,
        &[a.get(1).cloned().unwrap_or(JsValue::undefined())],
        ctx,
    )
}
fn n_remove_attribute_ns(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_remove_attribute(
        this,
        &[a.get(1).cloned().unwrap_or(JsValue::undefined())],
        ctx,
    )
}
fn n_has_attribute_ns(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_has_attribute(
        this,
        &[a.get(1).cloned().unwrap_or(JsValue::undefined())],
        ctx,
    )
}

fn n_set_attribute_node(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(attr) = a.first().and_then(JsValue::as_object) {
        let name = attr
            .get(JsString::from("name"), ctx)?
            .to_string(ctx)?
            .to_std_string_lossy();
        let val = attr
            .get(JsString::from("value"), ctx)?
            .to_string(ctx)?
            .to_std_string_lossy();
        if let Some(id) = host::this_node_id(this) {
            set_attr(id, &name, &val);
        }
    }
    Ok(a.first().cloned().unwrap_or(JsValue::undefined()))
}

fn n_remove_attribute_node(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(attr) = a.first().and_then(JsValue::as_object) {
        let name = attr
            .get(JsString::from("name"), ctx)?
            .to_string(ctx)?
            .to_std_string_lossy();
        if let Some(id) = host::this_node_id(this) {
            let v = attr_str(id, &name);
            remove_attr(id, &name);
            let obj = ObjectInitializer::new(ctx)
                .property(
                    JsString::from("name"),
                    host::js_str(&name),
                    boa_engine::property::Attribute::ENUMERABLE
                        | boa_engine::property::Attribute::WRITABLE,
                )
                .property(
                    JsString::from("value"),
                    host::js_str(&v),
                    boa_engine::property::Attribute::ENUMERABLE
                        | boa_engine::property::Attribute::WRITABLE,
                )
                .build();
            return Ok(JsValue::from(obj));
        }
    }
    Ok(JsValue::null())
}

fn n_tag_name_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let t = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.tag_name(id).map(str::to_ascii_uppercase)).flatten())
        .unwrap_or_default();
    Ok(host::js_str(&t))
}

fn n_local_name_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let t = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.tag_name(id).map(str::to_string)).flatten())
        .unwrap_or_default();
    Ok(host::js_str(&t))
}

fn reflected_get(this: &JsValue, cap: &host::PropCap, _ctx: &mut Context) -> JsResult<JsValue> {
    let v = host::this_node_id(this)
        .map(|id| attr_str(id, &cap.name))
        .unwrap_or_default();
    Ok(host::js_str(&v))
}

fn reflected_set(
    this: &JsValue,
    args: &[JsValue],
    cap: &host::PropCap,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let v = host::arg_dom_str(args, 0, ctx)?;
        set_attr(id, &cap.name, &v);
    }
    Ok(JsValue::undefined())
}

fn n_crossorigin_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let v = host::this_node_id(this).and_then(|id| {
        host::with_doc(|d| d.get_attribute(id, "crossorigin").map(str::to_string)).flatten()
    });
    Ok(match v {
        Some(s) => host::js_str(&s),
        None => JsValue::null(),
    })
}

fn n_crossorigin_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        match a.first() {
            Some(v) if v.is_null() => remove_attr(id, "crossorigin"),
            _ => {
                let s = host::arg_str(a, 0, ctx)?;
                set_attr(id, "crossorigin", &s);
            }
        }
    }
    Ok(JsValue::undefined())
}

fn resolved_url_get(this: &JsValue, attr: &str) -> JsValue {
    let Some(id) = host::this_node_id(this) else {
        return host::js_str("");
    };
    let raw = host::with_doc(|d| d.get_attribute(id, attr).map(str::to_string)).flatten();
    match raw {
        None => host::js_str(""),
        Some(h) => {
            let abs = url_native::resolve_url_canonical(&h, &host::current_href());
            host::js_str(&abs)
        }
    }
}

fn n_href_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(resolved_url_get(this, "href"))
}
fn n_src_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(resolved_url_get(this, "src"))
}

fn numeric_attr_get(this: &JsValue, cap: &host::PropCap, _ctx: &mut Context) -> JsResult<JsValue> {
    let def = if cap.name == "tabindex" { -1.0 } else { 0.0 };
    let n = host::this_node_id(this)
        .and_then(|id| {
            host::with_doc(|d| {
                d.get_attribute(id, &cap.name)
                    .and_then(|s| s.parse::<f64>().ok())
            })
            .flatten()
        })
        .unwrap_or(def);
    Ok(JsValue::from(n))
}

fn n_type_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        if let Some(t) =
            host::with_doc(|d| d.get_attribute(id, "type").map(str::to_string)).flatten()
        {
            return Ok(host::js_str(&t));
        }
        if host::with_doc(|d| d.tag_name(id) == Some("input")).unwrap_or(false) {
            return Ok(host::js_str("text"));
        }
    }
    Ok(host::js_str(""))
}

fn bool_flag_attr_get(this: &JsValue, field: &str, attr: &str, ctx: &mut Context) -> JsValue {
    if let Some(o) = this.as_object() {
        if let Ok(v) = o.get(JsString::from(field), ctx) {
            if let Some(b) = v.as_boolean() {
                return JsValue::from(b);
            }
        }
    }
    let has = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.has_attribute(id, attr)))
        .unwrap_or(false);
    JsValue::from(has)
}

fn n_checked_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(bool_flag_attr_get(this, "_checked", "checked", ctx))
}
fn n_checked_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        let b = a.first().map(|v| v.to_boolean()).unwrap_or(false);
        o.set(JsString::from("_checked"), JsValue::from(b), false, ctx)?;
    }
    Ok(JsValue::undefined())
}
fn n_default_checked_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        host::this_node_id(this)
            .and_then(|id| host::with_doc(|d| d.has_attribute(id, "checked")))
            .unwrap_or(false),
    ))
}
fn n_default_checked_set(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        if a.first().map(|v| v.to_boolean()).unwrap_or(false) {
            set_attr(id, "checked", "");
        } else {
            remove_attr(id, "checked");
        }
    }
    Ok(JsValue::undefined())
}
fn n_disabled_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(bool_flag_attr_get(this, "_disabled", "disabled", ctx))
}
fn n_disabled_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        let b = a.first().map(|v| v.to_boolean()).unwrap_or(false);
        o.set(JsString::from("_disabled"), JsValue::from(b), false, ctx)?;
        if let Some(id) = host::this_node_id(this) {
            if b {
                set_attr(id, "disabled", "");
            } else {
                remove_attr(id, "disabled");
            }
        }
    }
    Ok(JsValue::undefined())
}

fn n_inner_html_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.inner_html(id).unwrap_or_default()))
        .unwrap_or_default();
    Ok(host::js_str(&s))
}
fn n_inner_html_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let html = host::arg_dom_str(a, 0, ctx)?;
        if let Some(Err(e)) = host::with_doc_mut(|d| d.set_inner_html(id, &html)) {
            host::push_diag(format!("innerHTML set error: {e}"));
        }
    }
    Ok(JsValue::undefined())
}
fn n_outer_html_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.outer_html(id).unwrap_or_default()))
        .unwrap_or_default();
    Ok(host::js_str(&s))
}

fn helper_obj_or_cache(ctx: &mut Context, this: &JsObject, kind: &str) -> JsResult<JsValue> {
    let cache_key = format!("__xt_{kind}_helper");
    if let Ok(v) = this.get(JsString::from(cache_key.as_str()), ctx) {
        if v.is_object() {
            return Ok(v);
        }
    }
    let helper = ctx
        .global_object()
        .get(JsString::from("__xtDomHelper"), ctx)?
        .as_object()
        .ok_or_else(|| invalid_dom_err("__xtDomHelper missing"))?
        .clone();
    let res = helper.call(
        &JsValue::undefined(),
        &[host::js_str(kind), JsValue::from(this.clone())],
        ctx,
    )?;
    let _ = this.set(JsString::from(cache_key), res.clone(), false, ctx);
    Ok(res)
}

macro_rules! helper_getter_fn {
    ($fname:ident, $kind:expr) => {
        fn $fname(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
            match this.as_object() {
                Some(o) => helper_obj_or_cache(ctx, &o, $kind),
                None => Ok(JsValue::undefined()),
            }
        }
    };
}

helper_getter_fn!(n_style_get, "style");
helper_getter_fn!(n_class_list_get, "classList");
helper_getter_fn!(n_attributes_get, "attributes");
helper_getter_fn!(n_dataset_get, "dataset");

fn children_ids_of(id: usize) -> Vec<usize> {
    host::with_doc(|d| {
        d.child_nodes(id)
            .into_iter()
            .filter(|&c| d.node_type(c) == Some(1))
            .collect()
    })
    .unwrap_or_default()
}

fn n_children_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let objs: Vec<JsObject> = host::this_node_id(this)
        .map(|id| {
            children_ids_of(id)
                .into_iter()
                .map(|c| dom_native::wrap_node(ctx, c))
                .collect()
        })
        .unwrap_or_default();
    Ok(JsValue::from(dom_native::make_node_list(ctx, objs)))
}

fn n_child_element_count_get(
    this: &JsValue,
    _a: &[JsValue],
    _ctx: &mut Context,
) -> JsResult<JsValue> {
    let n = host::this_node_id(this)
        .map(|id| children_ids_of(id).len())
        .unwrap_or(0);
    Ok(JsValue::from(n as f64))
}

fn n_first_element_child_get(
    this: &JsValue,
    _a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let o = host::this_node_id(this)
        .and_then(|id| children_ids_of(id).into_iter().next())
        .map(|c| JsValue::from(dom_native::wrap_node(ctx, c)))
        .unwrap_or(JsValue::null());
    Ok(o)
}

fn n_last_element_child_get(
    this: &JsValue,
    _a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let o = host::this_node_id(this)
        .and_then(|id| children_ids_of(id).into_iter().next_back())
        .map(|c| JsValue::from(dom_native::wrap_node(ctx, c)))
        .unwrap_or(JsValue::null());
    Ok(o)
}

fn element_sibling(ctx: &mut Context, id: usize, forward: bool) -> JsValue {
    let next = host::with_doc(|d| {
        if forward {
            let mut cur = d.next_sibling(id);
            while let Some(n) = cur {
                if d.node_type(n) == Some(1) {
                    return Some(n);
                }
                cur = d.next_sibling(n);
            }
            None
        } else {
            let mut cur = d.previous_sibling(id);
            while let Some(n) = cur {
                if d.node_type(n) == Some(1) {
                    return Some(n);
                }
                cur = d.previous_sibling(n);
            }
            None
        }
    })
    .flatten();
    match next {
        Some(n) => JsValue::from(dom_native::wrap_node(ctx, n)),
        None => JsValue::null(),
    }
}

fn n_next_element_sibling_get(
    this: &JsValue,
    _a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    Ok(host::this_node_id(this)
        .map(|id| element_sibling(ctx, id, true))
        .unwrap_or(JsValue::null()))
}
fn n_prev_element_sibling_get(
    this: &JsValue,
    _a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    Ok(host::this_node_id(this)
        .map(|id| element_sibling(ctx, id, false))
        .unwrap_or(JsValue::null()))
}

fn n_get_elements_by_tag_name(
    this: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let tag = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let root = host::this_node_id(this).unwrap_or(0);
    Ok(JsValue::from(dom_native::collect_tag_list(ctx, root, &tag)))
}

fn n_get_elements_by_class_name(
    this: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let cls = host::arg_str(a, 0, ctx)?;
    let wanted: Vec<&str> = cls.split_whitespace().collect();
    let root = host::this_node_id(this).unwrap_or(0);
    let ids: Vec<usize> = host::with_doc(|d| {
        let mut out = Vec::new();
        let mut stack: Vec<usize> = d.child_nodes(root).into_iter().rev().collect();
        while let Some(cur) = stack.pop() {
            if d.node_type(cur) == Some(1) {
                let have = d.get_attribute(cur, "class").unwrap_or("");
                if wanted
                    .iter()
                    .all(|w| have.split_whitespace().any(|h| h == *w))
                {
                    out.push(cur);
                }
            }
            for &c in d.child_nodes(cur).iter().rev() {
                stack.push(c);
            }
        }
        out
    })
    .unwrap_or_default();
    let objs = ids
        .into_iter()
        .map(|i| dom_native::wrap_node(ctx, i))
        .collect();
    Ok(JsValue::from(dom_native::make_node_list(ctx, objs)))
}

fn n_query_selector(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = host::arg_str(a, 0, ctx)?;
    let root = host::this_node_id(this).unwrap_or(0);
    let id =
        host::with_doc(|d| selector::query_all(d, root, &sel, false).into_iter().next()).flatten();
    Ok(match id {
        Some(i) => JsValue::from(dom_native::wrap_node(ctx, i)),
        None => JsValue::null(),
    })
}

fn n_query_selector_all(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = host::arg_str(a, 0, ctx)?;
    let root = host::this_node_id(this).unwrap_or(0);
    let ids = host::with_doc(|d| selector::query_all(d, root, &sel, true)).unwrap_or_default();
    let objs = ids
        .into_iter()
        .map(|i| dom_native::wrap_node(ctx, i))
        .collect();
    Ok(JsValue::from(dom_native::make_node_list(ctx, objs)))
}

fn n_matches(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = host::arg_str(a, 0, ctx)?;
    let ok = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| selector::matches_selector(d, id, &sel)))
        .unwrap_or(false);
    Ok(JsValue::from(ok))
}

fn n_closest(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sel = host::arg_str(a, 0, ctx)?;
    let found = host::with_doc(|d| {
        let mut cur = host::this_node_id(this);
        while let Some(c) = cur {
            if d.node_type(c) != Some(1) {
                return None;
            }
            if selector::matches_selector(d, c, &sel) {
                return Some(c);
            }
            cur = d.parent(c).filter(|&p| d.node_type(p) == Some(1));
        }
        None
    })
    .flatten();
    Ok(match found {
        Some(i) => JsValue::from(dom_native::wrap_node(ctx, i)),
        None => JsValue::null(),
    })
}

pub fn click_on_node(ctx: &mut Context, id: usize, obj: &JsObject) -> JsResult<bool> {
    let ev = events_native::create_event(
        ctx,
        events_native::EventKind::MouseEvent,
        "click",
        true,
        true,
    )?;
    events_native::dispatch_event_impl(id as u64, obj, &ev, ctx)
}

fn n_click(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        let id = host::this_node_id(this).unwrap_or(0);
        let ok = click_on_node(ctx, id, &o)?;
        return Ok(JsValue::from(ok));
    }
    Ok(JsValue::undefined())
}

fn dispatch_focus_event(ctx: &mut Context, id: usize, ty: &str, bubbles: bool) {
    if let Ok(ev) =
        events_native::create_event(ctx, events_native::EventKind::Event, ty, bubbles, false)
    {
        let obj = dom_native::wrap_node(ctx, id);
        let _ = events_native::dispatch_event_impl(id as u64, &obj, &ev, ctx);
    }
}

fn n_focus(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        host::ACTIVE_ELEMENT.with(|a| *a.borrow_mut() = Some(id));
        dispatch_focus_event(ctx, id, "focus", false);
        dispatch_focus_event(ctx, id, "focusin", true);
    }
    Ok(JsValue::undefined())
}

fn n_blur(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let was = host::ACTIVE_ELEMENT.with(|a| *a.borrow());
        if was == Some(id) {
            host::ACTIVE_ELEMENT.with(|a| *a.borrow_mut() = None);
        }
        dispatch_focus_event(ctx, id, "blur", false);
        dispatch_focus_event(ctx, id, "focusout", true);
    }
    Ok(JsValue::undefined())
}

fn rect_object(ctx: &mut Context) -> JsObject {
    ObjectInitializer::new(ctx)
        .property(
            JsString::from("x"),
            JsValue::from(0),
            boa_engine::property::Attribute::ENUMERABLE | boa_engine::property::Attribute::WRITABLE,
        )
        .property(
            JsString::from("y"),
            JsValue::from(0),
            boa_engine::property::Attribute::ENUMERABLE | boa_engine::property::Attribute::WRITABLE,
        )
        .property(
            JsString::from("width"),
            JsValue::from(200),
            boa_engine::property::Attribute::ENUMERABLE | boa_engine::property::Attribute::WRITABLE,
        )
        .property(
            JsString::from("height"),
            JsValue::from(30),
            boa_engine::property::Attribute::ENUMERABLE | boa_engine::property::Attribute::WRITABLE,
        )
        .property(
            JsString::from("top"),
            JsValue::from(0),
            boa_engine::property::Attribute::ENUMERABLE | boa_engine::property::Attribute::WRITABLE,
        )
        .property(
            JsString::from("left"),
            JsValue::from(0),
            boa_engine::property::Attribute::ENUMERABLE | boa_engine::property::Attribute::WRITABLE,
        )
        .property(
            JsString::from("right"),
            JsValue::from(200),
            boa_engine::property::Attribute::ENUMERABLE | boa_engine::property::Attribute::WRITABLE,
        )
        .property(
            JsString::from("bottom"),
            JsValue::from(30),
            boa_engine::property::Attribute::ENUMERABLE | boa_engine::property::Attribute::WRITABLE,
        )
        .build()
}

fn n_get_rect(_this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(rect_object(ctx)))
}

fn n_get_client_rects(_this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let r = rect_object(ctx);
    let arr = JsArray::from_iter([JsValue::from(r)], ctx);
    let o: JsObject = arr.into();
    Ok(JsValue::from(o))
}

fn n_attach_shadow(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let frag_id = host::with_doc_mut(|d| d.create_document_fragment()).and_then(Result::ok);
    let Some(fid) = frag_id else {
        return Err(invalid_dom_err("createDocumentFragment failed"));
    };
    let frag = dom_native::wrap_node(ctx, fid);
    if let Some(o) = this.as_object() {
        o.set(JsString::from("_shadowRoot"), frag.clone(), false, ctx)?;
    }
    Ok(JsValue::from(frag))
}

fn n_shadow_root_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        return o.get(JsString::from("_shadowRoot"), ctx);
    }
    Ok(JsValue::null())
}

fn n_true(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(true))
}
fn n_false(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(false))
}
fn n_noop(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

fn n_attach_event(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let ev = host::arg_str(a, 0, ctx)?;
    let clean = ev.strip_prefix("on").unwrap_or(&ev).to_string();
    if let Some(o) = this.as_object() {
        if let Ok(al) = o.get(JsString::from("addEventListener"), ctx) {
            if let Some(af) = al.as_object() {
                af.call(
                    this,
                    &[
                        host::js_str(&clean),
                        a.get(1).cloned().unwrap_or(JsValue::undefined()),
                    ],
                    ctx,
                )?;
            }
        }
    }
    Ok(JsValue::undefined())
}

fn n_detach_event(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let ev = host::arg_str(a, 0, ctx)?;
    let clean = ev.strip_prefix("on").unwrap_or(&ev).to_string();
    if let Some(o) = this.as_object() {
        if let Ok(rl) = o.get(JsString::from("removeEventListener"), ctx) {
            if let Some(rf) = rl.as_object() {
                rf.call(
                    this,
                    &[
                        host::js_str(&clean),
                        a.get(1).cloned().unwrap_or(JsValue::undefined()),
                    ],
                    ctx,
                )?;
            }
        }
    }
    Ok(JsValue::undefined())
}

// ---- HTMLElement extras ----

fn n_inner_text_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::this_node_id(this)
        .and_then(|id| host::with_doc(|d| d.text_content(id)))
        .unwrap_or_default();
    Ok(host::js_str(&s))
}
fn n_inner_text_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let s = host::arg_dom_str(a, 0, ctx)?;
        let _ = host::with_doc_mut(|d| d.set_text_content(id, &s));
    }
    Ok(JsValue::undefined())
}
fn n_offset_200(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(200))
}
fn n_offset_30(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(30))
}
fn n_offset_0(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(0))
}
fn n_hidden_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        host::this_node_id(this)
            .and_then(|id| host::with_doc(|d| d.has_attribute(id, "hidden")))
            .unwrap_or(false),
    ))
}
fn n_hidden_set(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        if a.first().map(|v| v.to_boolean()).unwrap_or(false) {
            set_attr(id, "hidden", "");
        } else {
            remove_attr(id, "hidden");
        }
    }
    Ok(JsValue::undefined())
}
fn n_content_editable_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::this_node_id(this)
        .map(|id| attr_str(id, "contenteditable"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "inherit".to_string());
    Ok(host::js_str(&s))
}
fn n_content_editable_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let s = host::arg_dom_str(a, 0, ctx)?;
        set_attr(id, "contenteditable", &s);
    }
    Ok(JsValue::undefined())
}

fn tag_ctor_for_cap(
    _this: &JsValue,
    _a: &[JsValue],
    cap: &host::TagCap,
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let id = host::with_doc_mut(|d| d.create_element(&cap.tag))
        .and_then(Result::ok)
        .ok_or_else(|| invalid_dom_err("createElement failed"))?;
    Ok(JsValue::from(dom_native::wrap_node(ctx, id)))
}

pub fn register_reflected_attr(
    target: &JsObject,
    ctx: &mut Context,
    prop: &str,
    attr: &str,
) -> JsResult<()> {
    let cap = host::PropCap {
        name: attr.to_string(),
    };
    let g = NativeFunction::from_copy_closure_with_captures(
        |this, _args, c: &host::PropCap, ctx| reflected_get(this, c, ctx),
        cap.clone(),
    );
    let s = NativeFunction::from_copy_closure_with_captures(
        |this, args, c: &host::PropCap, ctx| reflected_set(this, args, c, ctx),
        cap,
    );
    engine::def_acc(target, ctx, prop, g, Some(s))
}

fn num_attr_reflected(
    target: &JsObject,
    ctx: &mut Context,
    prop: &str,
    attr: &str,
) -> JsResult<()> {
    let cap = host::PropCap {
        name: attr.to_string(),
    };
    let g = NativeFunction::from_copy_closure_with_captures(
        |this, _args, c: &host::PropCap, ctx| numeric_attr_get(this, c, ctx),
        cap,
    );
    let cap2 = host::PropCap {
        name: attr.to_string(),
    };
    let s = NativeFunction::from_copy_closure_with_captures(
        |this, args, c: &host::PropCap, ctx| reflected_set(this, args, c, ctx),
        cap2,
    );
    engine::def_acc(target, ctx, prop, g, Some(s))
}

pub fn build_element_proto(ctx: &mut Context, node_proto: &JsObject) -> JsResult<JsObject> {
    let element = engine::mk_plain_proto(ctx, node_proto);
    engine::def_acc(
        &element,
        ctx,
        "tagName",
        NativeFunction::from_fn_ptr(n_tag_name_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "localName",
        NativeFunction::from_fn_ptr(n_local_name_get),
        None,
    )?;
    register_reflected_attr(&element, ctx, "id", "id")?;
    register_reflected_attr(&element, ctx, "className", "class")?;
    engine::def_acc(
        &element,
        ctx,
        "classList",
        NativeFunction::from_fn_ptr(n_class_list_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "style",
        NativeFunction::from_fn_ptr(n_style_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "innerHTML",
        NativeFunction::from_fn_ptr(n_inner_html_get),
        Some(NativeFunction::from_fn_ptr(n_inner_html_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "outerHTML",
        NativeFunction::from_fn_ptr(n_outer_html_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "attributes",
        NativeFunction::from_fn_ptr(n_attributes_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "children",
        NativeFunction::from_fn_ptr(n_children_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "childElementCount",
        NativeFunction::from_fn_ptr(n_child_element_count_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "firstElementChild",
        NativeFunction::from_fn_ptr(n_first_element_child_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "lastElementChild",
        NativeFunction::from_fn_ptr(n_last_element_child_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "nextElementSibling",
        NativeFunction::from_fn_ptr(n_next_element_sibling_get),
        None,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "previousElementSibling",
        NativeFunction::from_fn_ptr(n_prev_element_sibling_get),
        None,
    )?;

    engine::def_method(
        &element,
        ctx,
        "getAttribute",
        NativeFunction::from_fn_ptr(n_get_attribute),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "setAttribute",
        NativeFunction::from_fn_ptr(n_set_attribute),
        2,
    )?;
    engine::def_method(
        &element,
        ctx,
        "removeAttribute",
        NativeFunction::from_fn_ptr(n_remove_attribute),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "hasAttribute",
        NativeFunction::from_fn_ptr(n_has_attribute),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "hasAttributes",
        NativeFunction::from_fn_ptr(n_has_attributes),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "toggleAttribute",
        NativeFunction::from_fn_ptr(n_toggle_attribute),
        2,
    )?;
    engine::def_method(
        &element,
        ctx,
        "setAttributeNS",
        NativeFunction::from_fn_ptr(n_set_attribute_ns),
        3,
    )?;
    engine::def_method(
        &element,
        ctx,
        "getAttributeNS",
        NativeFunction::from_fn_ptr(n_get_attribute_ns),
        2,
    )?;
    engine::def_method(
        &element,
        ctx,
        "removeAttributeNS",
        NativeFunction::from_fn_ptr(n_remove_attribute_ns),
        2,
    )?;
    engine::def_method(
        &element,
        ctx,
        "hasAttributeNS",
        NativeFunction::from_fn_ptr(n_has_attribute_ns),
        2,
    )?;
    engine::def_method(
        &element,
        ctx,
        "removeAttributeNode",
        NativeFunction::from_fn_ptr(n_remove_attribute_node),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "setAttributeNode",
        NativeFunction::from_fn_ptr(n_set_attribute_node),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "getAttributeNames",
        NativeFunction::from_fn_ptr(n_get_attribute_names),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "getElementsByTagName",
        NativeFunction::from_fn_ptr(n_get_elements_by_tag_name),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "getElementsByClassName",
        NativeFunction::from_fn_ptr(n_get_elements_by_class_name),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "querySelector",
        NativeFunction::from_fn_ptr(n_query_selector),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "querySelectorAll",
        NativeFunction::from_fn_ptr(n_query_selector_all),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "matches",
        NativeFunction::from_fn_ptr(n_matches),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "msMatchesSelector",
        NativeFunction::from_fn_ptr(n_matches),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "webkitMatchesSelector",
        NativeFunction::from_fn_ptr(n_matches),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "closest",
        NativeFunction::from_fn_ptr(n_closest),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "click",
        NativeFunction::from_fn_ptr(n_click),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "focus",
        NativeFunction::from_fn_ptr(n_focus),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "blur",
        NativeFunction::from_fn_ptr(n_blur),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "getBoundingClientRect",
        NativeFunction::from_fn_ptr(n_get_rect),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "getClientRects",
        NativeFunction::from_fn_ptr(n_get_client_rects),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "attachShadow",
        NativeFunction::from_fn_ptr(n_attach_shadow),
        1,
    )?;
    engine::def_acc(
        &element,
        ctx,
        "shadowRoot",
        NativeFunction::from_fn_ptr(n_shadow_root_get),
        None,
    )?;
    engine::def_method(
        &element,
        ctx,
        "setPointerCapture",
        NativeFunction::from_fn_ptr(n_noop),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "releasePointerCapture",
        NativeFunction::from_fn_ptr(n_noop),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "hasPointerCapture",
        NativeFunction::from_fn_ptr(n_false),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "setSelectionRange",
        NativeFunction::from_fn_ptr(n_noop),
        2,
    )?;
    engine::def_method(
        &element,
        ctx,
        "select",
        NativeFunction::from_fn_ptr(n_noop),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "setCustomValidity",
        NativeFunction::from_fn_ptr(n_noop),
        1,
    )?;
    engine::def_method(
        &element,
        ctx,
        "checkValidity",
        NativeFunction::from_fn_ptr(n_true),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "reportValidity",
        NativeFunction::from_fn_ptr(n_true),
        0,
    )?;
    engine::def_method(
        &element,
        ctx,
        "attachEvent",
        NativeFunction::from_fn_ptr(n_attach_event),
        2,
    )?;
    engine::def_method(
        &element,
        ctx,
        "detachEvent",
        NativeFunction::from_fn_ptr(n_detach_event),
        2,
    )?;

    // Form/element value accessors on Element.prototype AND prototype-level native value descriptors
    // on HTMLInputElement / HTMLTextAreaElement / HTMLSelectElement prototypes.
    engine::def_acc(
        &element,
        ctx,
        "value",
        NativeFunction::from_fn_ptr(n_value_get),
        Some(NativeFunction::from_fn_ptr(n_value_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "defaultValue",
        NativeFunction::from_fn_ptr(n_default_value_get),
        Some(NativeFunction::from_fn_ptr(n_default_value_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "checked",
        NativeFunction::from_fn_ptr(n_checked_get),
        Some(NativeFunction::from_fn_ptr(n_checked_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "defaultChecked",
        NativeFunction::from_fn_ptr(n_default_checked_get),
        Some(NativeFunction::from_fn_ptr(n_default_checked_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "disabled",
        NativeFunction::from_fn_ptr(n_disabled_get),
        Some(NativeFunction::from_fn_ptr(n_disabled_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "type",
        NativeFunction::from_fn_ptr(n_type_get),
        Some(NativeFunction::from_fn_ptr(n_type_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "href",
        NativeFunction::from_fn_ptr(n_href_get),
        Some(NativeFunction::from_fn_ptr(n_href_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "src",
        NativeFunction::from_fn_ptr(n_src_get),
        Some(NativeFunction::from_fn_ptr(n_src_set)),
    )?;
    engine::def_acc(
        &element,
        ctx,
        "crossOrigin",
        NativeFunction::from_fn_ptr(n_crossorigin_get),
        Some(NativeFunction::from_fn_ptr(n_crossorigin_set)),
    )?;
    register_reflected_attr(&element, ctx, "name", "name")?;
    register_reflected_attr(&element, ctx, "htmlFor", "for")?;
    register_reflected_attr(&element, ctx, "rel", "rel")?;
    register_reflected_attr(&element, ctx, "as", "as")?;
    register_reflected_attr(&element, ctx, "media", "media")?;
    register_reflected_attr(&element, ctx, "integrity", "integrity")?;
    register_reflected_attr(&element, ctx, "content", "content")?;
    register_reflected_attr(&element, ctx, "property", "property")?;
    register_reflected_attr(&element, ctx, "charSet", "charset")?;
    register_reflected_attr(&element, ctx, "placeholder", "placeholder")?;
    register_reflected_attr(&element, ctx, "title", "title")?;
    num_attr_reflected(&element, ctx, "tabIndex", "tabindex")?;
    num_attr_reflected(&element, ctx, "width", "width")?;
    num_attr_reflected(&element, ctx, "height", "height")?;
    Ok(element)
}

fn n_type_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let s = host::arg_dom_str(a, 0, ctx)?;
        set_attr(id, "type", &s);
    }
    Ok(JsValue::undefined())
}
fn n_href_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let s = host::arg_dom_str(a, 0, ctx)?;
        set_attr(id, "href", &s);
    }
    Ok(JsValue::undefined())
}
fn n_src_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(id) = host::this_node_id(this) {
        let s = host::arg_dom_str(a, 0, ctx)?;
        set_attr(id, "src", &s);
    }
    Ok(JsValue::undefined())
}

pub fn build_html_element_proto(ctx: &mut Context, element_proto: &JsObject) -> JsResult<JsObject> {
    let html_el = engine::mk_plain_proto(ctx, element_proto);
    engine::def_acc(
        &html_el,
        ctx,
        "innerText",
        NativeFunction::from_fn_ptr(n_inner_text_get),
        Some(NativeFunction::from_fn_ptr(n_inner_text_set)),
    )?;
    for w in ["offsetWidth", "clientWidth", "scrollWidth"] {
        engine::def_acc(
            &html_el,
            ctx,
            w,
            NativeFunction::from_fn_ptr(n_offset_200),
            None,
        )?;
    }
    for h in ["offsetHeight", "clientHeight", "scrollHeight"] {
        engine::def_acc(
            &html_el,
            ctx,
            h,
            NativeFunction::from_fn_ptr(n_offset_30),
            None,
        )?;
    }
    for z in ["offsetLeft", "offsetTop", "clientTop", "clientLeft"] {
        engine::def_acc(
            &html_el,
            ctx,
            z,
            NativeFunction::from_fn_ptr(n_offset_0),
            None,
        )?;
    }
    engine::def_acc(
        &html_el,
        ctx,
        "hidden",
        NativeFunction::from_fn_ptr(n_hidden_get),
        Some(NativeFunction::from_fn_ptr(n_hidden_set)),
    )?;
    engine::def_acc(
        &html_el,
        ctx,
        "contentEditable",
        NativeFunction::from_fn_ptr(n_content_editable_get),
        Some(NativeFunction::from_fn_ptr(n_content_editable_set)),
    )?;
    engine::def_acc(
        &html_el,
        ctx,
        "dataset",
        NativeFunction::from_fn_ptr(n_dataset_get),
        None,
    )?;
    Ok(html_el)
}

pub struct TagProtosResult {
    pub tag_protos: std::collections::HashMap<String, JsObject>,
}

pub fn build_tag_protos(
    ctx: &mut Context,
    html_el: &JsObject,
    element_proto: &JsObject,
) -> JsResult<TagProtosResult> {
    let mut map = std::collections::HashMap::new();
    let tag_names = [
        ("a", "HTMLAnchorElement"),
        ("input", "HTMLInputElement"),
        ("button", "HTMLButtonElement"),
        ("div", "HTMLDivElement"),
        ("span", "HTMLSpanElement"),
        ("html", "HTMLHtmlElement"),
        ("head", "HTMLHeadElement"),
        ("body", "HTMLBodyElement"),
        ("script", "HTMLScriptElement"),
        ("link", "HTMLLinkElement"),
        ("style", "HTMLStyleElement"),
        ("select", "HTMLSelectElement"),
        ("textarea", "HTMLTextAreaElement"),
        ("option", "HTMLOptionElement"),
        ("form", "HTMLFormElement"),
        ("iframe", "HTMLIFrameElement"),
    ];
    for (tag, cls_name) in tag_names {
        let p = engine::mk_plain_proto(ctx, html_el);
        engine::register_class(
            ctx,
            cls_name,
            &p,
            NativeFunction::from_copy_closure_with_captures(
                |this, a, cap: &host::TagCap, ctx| tag_ctor_for_cap(this, a, cap, ctx),
                host::TagCap {
                    tag: tag.to_string(),
                },
            ),
            0,
        )?;
        if matches!(tag, "input" | "textarea" | "select") {
            engine::def_acc(
                &p,
                ctx,
                "value",
                NativeFunction::from_fn_ptr(n_value_get),
                Some(NativeFunction::from_fn_ptr(n_value_set)),
            )?;
        }
        map.insert(tag.to_string(), p);
    }
    // Also expose HTMLUnknownElement for completeness (tag fallback stays HTMLElement per L1).
    let unknown_proto = engine::mk_plain_proto(ctx, html_el);
    engine::register_class(
        ctx,
        "HTMLUnknownElement",
        &unknown_proto,
        NativeFunction::from_copy_closure_with_captures(
            |this, a, cap: &host::TagCap, ctx| tag_ctor_for_cap(this, a, cap, ctx),
            host::TagCap {
                tag: "div".to_string(),
            },
        ),
        0,
    )?;

    let svg_element = engine::mk_plain_proto(ctx, element_proto);
    engine::register_class(
        ctx,
        "SVGElement",
        &svg_element,
        NativeFunction::from_copy_closure_with_captures(
            |this, a, cap: &host::TagCap, ctx| tag_ctor_for_cap(this, a, cap, ctx),
            host::TagCap {
                tag: "g".to_string(),
            },
        ),
        0,
    )?;
    let svg_svg_proto = engine::mk_plain_proto(ctx, &svg_element);
    engine::register_class(
        ctx,
        "SVGSVGElement",
        &svg_svg_proto,
        NativeFunction::from_copy_closure_with_captures(
            |this, a, cap: &host::TagCap, ctx| tag_ctor_for_cap(this, a, cap, ctx),
            host::TagCap {
                tag: "svg".to_string(),
            },
        ),
        0,
    )?;
    map.insert("svg".to_string(), svg_svg_proto);

    let mathml_element = engine::mk_plain_proto(ctx, element_proto);
    engine::register_class(
        ctx,
        "MathMLElement",
        &mathml_element,
        NativeFunction::from_copy_closure_with_captures(
            |this, a, cap: &host::TagCap, ctx| tag_ctor_for_cap(this, a, cap, ctx),
            host::TagCap {
                tag: "math".to_string(),
            },
        ),
        0,
    )?;

    Ok(TagProtosResult { tag_protos: map })
}
