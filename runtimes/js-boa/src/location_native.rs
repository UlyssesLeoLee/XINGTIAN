//! Native Rust `location`, `history`, `Storage` (localStorage/sessionStorage),
//! `navigator`, `screen` and small window environment helpers.

use aiweb_core::url::Url;
use boa_engine::object::ObjectInitializer;
use boa_engine::prelude::*;
use boa_engine::property::Attribute;
use boa_engine::{Context, JsResult};

use crate::{engine, events_native, host};

fn n_loc_href_get(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::js_str(&host::current_href()))
}

fn n_loc_href_set(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw = host::arg_str(a, 0, ctx)?;
    let resolved = host::resolve_against_page(&raw);
    host::LOCATION_HREF.with(|h| *h.borrow_mut() = resolved);
    Ok(JsValue::undefined())
}

fn loc_field(field: &str) -> JsResult<JsValue> {
    let href = host::current_href();
    let u = Url::parse(&href).ok();
    let val = match (field, &u) {
        ("protocol", Some(u)) => format!("{}:", u.scheme),
        ("hostname", Some(u)) => u.host.clone(),
        ("port", Some(u)) => {
            let p = u.port.filter(|p| {
                !((u.scheme == "http" && *p == 80) || (u.scheme == "https" && *p == 443))
            });
            p.map(|p| p.to_string()).unwrap_or_default()
        }
        ("host", Some(u)) => {
            let hostname = if u.host.contains(':') {
                format!("[{}]", u.host)
            } else {
                u.host.clone()
            };
            let p = u.port.filter(|p| {
                !((u.scheme == "http" && *p == 80) || (u.scheme == "https" && *p == 443))
            });
            match p {
                Some(p) => format!("{hostname}:{p}"),
                None => hostname,
            }
        }
        ("pathname", Some(u)) => {
            if u.scheme == "about" {
                format!("/{}", u.path.trim_start_matches('/'))
            } else if u.path.starts_with('/') {
                u.path.clone()
            } else {
                format!("/{}", u.path)
            }
        }
        ("search", Some(u)) => u
            .query
            .as_ref()
            .map(|q| format!("?{q}"))
            .unwrap_or_default(),
        ("hash", Some(u)) => u
            .fragment
            .as_ref()
            .map(|f| format!("#{f}"))
            .unwrap_or_default(),
        ("origin", Some(u)) => {
            if u.scheme == "http" || u.scheme == "https" {
                let hostname = if u.host.contains(':') {
                    format!("[{}]", u.host)
                } else {
                    u.host.clone()
                };
                let p = u.port.filter(|p| {
                    !((u.scheme == "http" && *p == 80) || (u.scheme == "https" && *p == 443))
                });
                let auth = match p {
                    Some(p) => format!("{hostname}:{p}"),
                    None => hostname,
                };
                format!("{}://{}", u.scheme, auth)
            } else {
                "null".to_string()
            }
        }
        _ => String::new(),
    };
    Ok(host::js_str(&val))
}

macro_rules! loc_getter {
    ($fname:ident, $field:expr) => {
        fn $fname(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
            loc_field($field)
        }
    };
}

loc_getter!(n_loc_protocol_get, "protocol");
loc_getter!(n_loc_hostname_get, "hostname");
loc_getter!(n_loc_port_get, "port");
loc_getter!(n_loc_host_get, "host");
loc_getter!(n_loc_pathname_get, "pathname");
loc_getter!(n_loc_search_get, "search");
loc_getter!(n_loc_hash_get, "hash");
loc_getter!(n_loc_origin_get, "origin");

fn n_loc_to_string(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::js_str(&host::current_href()))
}

fn n_loc_assign(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw = host::arg_str(a, 0, ctx)?;
    host::NAV_LOG.with(|l| l.borrow_mut().push(format!("location.assign:{raw}")));
    let resolved = host::resolve_against_page(&raw);
    host::LOCATION_HREF.with(|h| *h.borrow_mut() = resolved);
    Ok(JsValue::undefined())
}

fn n_loc_replace(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw = host::arg_str(a, 0, ctx)?;
    host::NAV_LOG.with(|l| l.borrow_mut().push(format!("location.replace:{raw}")));
    let resolved = host::resolve_against_page(&raw);
    host::LOCATION_HREF.with(|h| *h.borrow_mut() = resolved);
    Ok(JsValue::undefined())
}

fn n_loc_reload(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    host::RELOAD_COUNT.with(|c| c.set(c.get().saturating_add(1)));
    host::NAV_LOG.with(|l| l.borrow_mut().push("location.reload".to_string()));
    Ok(JsValue::undefined())
}

fn n_origin_item_null(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::null())
}

fn build_location(ctx: &mut Context) -> JsResult<JsObject> {
    let loc = ObjectInitializer::new(ctx).build();
    engine::def_acc(
        &loc,
        ctx,
        "href",
        NativeFunction::from_fn_ptr(n_loc_href_get),
        Some(NativeFunction::from_fn_ptr(n_loc_href_set)),
    )?;
    engine::def_acc(
        &loc,
        ctx,
        "protocol",
        NativeFunction::from_fn_ptr(n_loc_protocol_get),
        None,
    )?;
    engine::def_acc(
        &loc,
        ctx,
        "host",
        NativeFunction::from_fn_ptr(n_loc_host_get),
        None,
    )?;
    engine::def_acc(
        &loc,
        ctx,
        "hostname",
        NativeFunction::from_fn_ptr(n_loc_hostname_get),
        None,
    )?;
    engine::def_acc(
        &loc,
        ctx,
        "port",
        NativeFunction::from_fn_ptr(n_loc_port_get),
        None,
    )?;
    engine::def_acc(
        &loc,
        ctx,
        "pathname",
        NativeFunction::from_fn_ptr(n_loc_pathname_get),
        None,
    )?;
    engine::def_acc(
        &loc,
        ctx,
        "search",
        NativeFunction::from_fn_ptr(n_loc_search_get),
        None,
    )?;
    engine::def_acc(
        &loc,
        ctx,
        "hash",
        NativeFunction::from_fn_ptr(n_loc_hash_get),
        None,
    )?;
    engine::def_acc(
        &loc,
        ctx,
        "origin",
        NativeFunction::from_fn_ptr(n_loc_origin_get),
        None,
    )?;
    engine::def_method(
        &loc,
        ctx,
        "toString",
        NativeFunction::from_fn_ptr(n_loc_to_string),
        0,
    )?;
    engine::def_method(
        &loc,
        ctx,
        "assign",
        NativeFunction::from_fn_ptr(n_loc_assign),
        1,
    )?;
    engine::def_method(
        &loc,
        ctx,
        "replace",
        NativeFunction::from_fn_ptr(n_loc_replace),
        1,
    )?;
    engine::def_method(
        &loc,
        ctx,
        "reload",
        NativeFunction::from_fn_ptr(n_loc_reload),
        0,
    )?;
    let ao = ObjectInitializer::new(ctx)
        .property(
            JsString::from("length"),
            JsValue::from(0),
            Attribute::ENUMERABLE,
        )
        .build();
    engine::def_method(
        &ao,
        ctx,
        "item",
        NativeFunction::from_fn_ptr(n_origin_item_null),
        1,
    )?;
    engine::def_val(&loc, ctx, "ancestorOrigins", ao)?;
    Ok(loc)
}

// ---- history ----

fn history_url_arg(a: &[JsValue], idx: usize, ctx: &mut Context) -> JsResult<Option<String>> {
    match a.get(idx) {
        Some(v) if !v.is_undefined() && !v.is_null() => {
            Ok(Some(v.to_string(ctx)?.to_std_string_lossy()))
        }
        _ => Ok(None),
    }
}

fn n_history_push_state(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let st = a.first().cloned().unwrap_or(JsValue::null());
    let cur = host::current_href();
    let u = match history_url_arg(a, 2, ctx)? {
        Some(rel) => crate::url_native::resolve_url_canonical(&rel, &cur),
        None => cur,
    };
    host::LOCATION_HREF.with(|h| *h.borrow_mut() = u.clone());
    host::HISTORY_STACK.with(|s| {
        let mut b = s.borrow_mut();
        let idx = host::HISTORY_IDX.with(|c| c.get());
        if idx + 1 < b.len() {
            b.truncate(idx + 1);
        }
        b.push((u.clone(), st));
    });
    let len = host::HISTORY_STACK.with(|s| s.borrow().len());
    host::HISTORY_IDX.with(|c| c.set(len.saturating_sub(1)));
    host::NAV_LOG.with(|l| l.borrow_mut().push(format!("pushState:{u}")));
    Ok(JsValue::undefined())
}

fn n_history_replace_state(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let st = a.first().cloned().unwrap_or(JsValue::null());
    let cur = host::current_href();
    let u = match history_url_arg(a, 2, ctx)? {
        Some(rel) => crate::url_native::resolve_url_canonical(&rel, &cur),
        None => cur,
    };
    host::LOCATION_HREF.with(|h| *h.borrow_mut() = u.clone());
    let idx = host::HISTORY_IDX.with(|c| c.get());
    host::HISTORY_STACK.with(|s| {
        let mut b = s.borrow_mut();
        if idx < b.len() {
            b[idx] = (u.clone(), st);
        } else {
            b.push((u.clone(), st));
        }
    });
    host::NAV_LOG.with(|l| l.borrow_mut().push(format!("replaceState:{u}")));
    Ok(JsValue::undefined())
}

fn n_history_state_get(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let idx = host::HISTORY_IDX.with(|c| c.get());
    Ok(host::HISTORY_STACK
        .with(|s| s.borrow().get(idx).map(|(_, st)| st.clone()))
        .unwrap_or(JsValue::null()))
}

fn n_history_length_get(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        host::HISTORY_STACK.with(|s| s.borrow().len()) as f64,
    ))
}

fn n_history_go(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let delta = a.first().and_then(JsValue::as_number).unwrap_or(0.0) as i64;
    let (len, cur_idx) = (
        host::HISTORY_STACK.with(|s| s.borrow().len()),
        host::HISTORY_IDX.with(|c| c.get()),
    );
    if len == 0 {
        return Ok(JsValue::undefined());
    }
    let ni = (cur_idx as i64 + delta).clamp(0, len as i64 - 1) as usize;
    if ni != cur_idx {
        host::HISTORY_IDX.with(|c| c.set(ni));
        let entry = host::HISTORY_STACK.with(|s| s.borrow().get(ni).cloned());
        if let Some((url, st)) = entry {
            host::LOCATION_HREF.with(|h| *h.borrow_mut() = url);
            let ev = events_native::create_event(
                ctx,
                events_native::EventKind::PopStateEvent,
                "popstate",
                false,
                false,
            )?;
            ev.set(JsString::from("state"), st, false, ctx)?;
            let g = ctx.global_object();
            let _ = events_native::dispatch_event_impl(host::WINDOW_KEY, &g, &ev, ctx);
        }
    }
    Ok(JsValue::undefined())
}

fn n_history_back(t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_history_go(t, &[JsValue::from(-1)], ctx)
}

fn n_history_forward(t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_history_go(t, &[JsValue::from(1)], ctx)
}

// ---- Storage ----

fn n_storage_length_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let n = this
        .as_object()
        .and_then(|o| o.downcast_ref::<host::StorageData>().map(|d| d.items.len()))
        .unwrap_or(0);
    Ok(JsValue::from(n as f64))
}

fn n_storage_key(this: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let i = a.first().and_then(JsValue::as_number).unwrap_or(-1.0) as usize;
    let k = this.as_object().and_then(|o| {
        o.downcast_ref::<host::StorageData>()
            .and_then(|d| d.items.get(i).map(|(k, _)| k.clone()))
    });
    Ok(match k {
        Some(k) => host::js_str(&k),
        None => JsValue::null(),
    })
}

fn n_storage_get_item(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let key = host::arg_str(a, 0, ctx)?;
    let v = this.as_object().and_then(|o| {
        o.downcast_ref::<host::StorageData>().and_then(|d| {
            d.items
                .iter()
                .find(|(k, _)| k == &key)
                .map(|(_, v)| v.clone())
        })
    });
    Ok(match v {
        Some(val) => host::js_str(&val),
        None => JsValue::null(),
    })
}

fn n_storage_set_item(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let key = host::arg_str(a, 0, ctx)?;
    let val = host::arg_str(a, 1, ctx)?;
    if let Some(o) = this.as_object() {
        if let Some(mut d) = o.downcast_mut::<host::StorageData>() {
            if let Some(slot) = d.items.iter_mut().find(|(k, _)| k == &key) {
                slot.1 = val;
            } else {
                d.items.push((key, val));
            }
        }
    }
    Ok(JsValue::undefined())
}

fn n_storage_remove_item(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let key = host::arg_str(a, 0, ctx)?;
    if let Some(o) = this.as_object() {
        if let Some(mut d) = o.downcast_mut::<host::StorageData>() {
            d.items.retain(|(k, _)| k != &key);
        }
    }
    Ok(JsValue::undefined())
}

fn n_storage_clear(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        if let Some(mut d) = o.downcast_mut::<host::StorageData>() {
            d.items.clear();
        }
    }
    Ok(JsValue::undefined())
}

fn make_storage_obj(ctx: &mut Context, proto: &JsObject) -> JsObject {
    ObjectInitializer::with_native_data_and_proto(
        host::StorageData { items: Vec::new() },
        proto.clone(),
        ctx,
    )
    .build()
}

// ---- misc env helpers ----

fn n_noop(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}
fn n_false(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(false))
}
fn n_null(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::null())
}
fn n_empty_str(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::js_str(""))
}

pub fn build_storage_proto(ctx: &mut Context) -> JsResult<JsObject> {
    let p = engine::mk_root_proto(ctx);
    engine::def_acc(
        &p,
        ctx,
        "length",
        NativeFunction::from_fn_ptr(n_storage_length_get),
        None,
    )?;
    engine::def_method(
        &p,
        ctx,
        "key",
        NativeFunction::from_fn_ptr(n_storage_key),
        1,
    )?;
    engine::def_method(
        &p,
        ctx,
        "getItem",
        NativeFunction::from_fn_ptr(n_storage_get_item),
        1,
    )?;
    engine::def_method(
        &p,
        ctx,
        "setItem",
        NativeFunction::from_fn_ptr(n_storage_set_item),
        2,
    )?;
    engine::def_method(
        &p,
        ctx,
        "removeItem",
        NativeFunction::from_fn_ptr(n_storage_remove_item),
        1,
    )?;
    engine::def_method(
        &p,
        ctx,
        "clear",
        NativeFunction::from_fn_ptr(n_storage_clear),
        0,
    )?;
    Ok(p)
}

pub fn register_location_history_env(ctx: &mut Context, storage_proto: &JsObject) -> JsResult<()> {
    let loc = build_location(ctx)?;
    engine::set_global(ctx, "location", loc.clone())?;
    engine::set_global(ctx, "__xt_loc_obj", loc)?;

    let history = ObjectInitializer::new(ctx).build();
    engine::def_method(
        &history,
        ctx,
        "pushState",
        NativeFunction::from_fn_ptr(n_history_push_state),
        3,
    )?;
    engine::def_method(
        &history,
        ctx,
        "replaceState",
        NativeFunction::from_fn_ptr(n_history_replace_state),
        3,
    )?;
    engine::def_method(
        &history,
        ctx,
        "go",
        NativeFunction::from_fn_ptr(n_history_go),
        1,
    )?;
    engine::def_method(
        &history,
        ctx,
        "back",
        NativeFunction::from_fn_ptr(n_history_back),
        0,
    )?;
    engine::def_method(
        &history,
        ctx,
        "forward",
        NativeFunction::from_fn_ptr(n_history_forward),
        0,
    )?;
    engine::def_acc(
        &history,
        ctx,
        "state",
        NativeFunction::from_fn_ptr(n_history_state_get),
        None,
    )?;
    engine::def_acc(
        &history,
        ctx,
        "length",
        NativeFunction::from_fn_ptr(n_history_length_get),
        None,
    )?;
    engine::def_val(&history, ctx, "scrollRestoration", JsString::from("auto"))?;
    engine::set_global(ctx, "history", history)?;

    let nav = ObjectInitializer::new(ctx)
        .property(JsString::from("userAgent"), host::js_str("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36 XINGTIAN-BoaPOC"), Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE)
        .property(JsString::from("language"), host::js_str("zh-CN"), Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE)
        .property(JsString::from("platform"), host::js_str("Win32"), Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE)
        .property(JsString::from("hardwareConcurrency"), JsValue::from(4), Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE)
        .property(JsString::from("maxTouchPoints"), JsValue::from(0), Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE)
        .property(JsString::from("onLine"), JsValue::from(true), Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE)
        .property(JsString::from("cookieEnabled"), JsValue::from(true), Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE)
        .build();
    let langs = boa_engine::object::builtins::JsArray::from_iter(
        [host::js_str("zh-CN"), host::js_str("zh")],
        ctx,
    );
    let langs_obj: JsObject = langs.into();
    engine::def_val(&nav, ctx, "languages", langs_obj)?;
    engine::def_method(
        &nav,
        ctx,
        "sendBeacon",
        NativeFunction::from_fn_ptr(n_false),
        2,
    )?;
    engine::def_method(
        &nav,
        ctx,
        "javaEnabled",
        NativeFunction::from_fn_ptr(n_false),
        0,
    )?;
    engine::set_global(ctx, "navigator", nav)?;

    let screen = ObjectInitializer::new(ctx)
        .property(
            JsString::from("width"),
            JsValue::from(1920),
            Attribute::WRITABLE | Attribute::ENUMERABLE,
        )
        .property(
            JsString::from("height"),
            JsValue::from(1080),
            Attribute::WRITABLE | Attribute::ENUMERABLE,
        )
        .property(
            JsString::from("availWidth"),
            JsValue::from(1920),
            Attribute::WRITABLE | Attribute::ENUMERABLE,
        )
        .property(
            JsString::from("availHeight"),
            JsValue::from(1040),
            Attribute::WRITABLE | Attribute::ENUMERABLE,
        )
        .property(
            JsString::from("colorDepth"),
            JsValue::from(24),
            Attribute::WRITABLE | Attribute::ENUMERABLE,
        )
        .property(
            JsString::from("pixelDepth"),
            JsValue::from(24),
            Attribute::WRITABLE | Attribute::ENUMERABLE,
        )
        .build();
    engine::set_global(ctx, "screen", screen)?;

    let ls = make_storage_obj(ctx, storage_proto);
    let ss = make_storage_obj(ctx, storage_proto);
    engine::set_global(ctx, "localStorage", ls)?;
    engine::set_global(ctx, "sessionStorage", ss)?;

    let g = ctx.global_object();
    for (k, v) in [
        ("innerWidth", 1920.0),
        ("innerHeight", 1080.0),
        ("outerWidth", 1920.0),
        ("outerHeight", 1080.0),
        ("devicePixelRatio", 1.0),
        ("screenX", 0.0),
        ("screenY", 0.0),
        ("scrollX", 0.0),
        ("scrollY", 0.0),
        ("pageXOffset", 0.0),
        ("pageYOffset", 0.0),
    ] {
        g.set(JsString::from(k), JsValue::from(v), false, ctx)?;
    }
    for name in ["scrollTo", "scroll", "scrollBy", "alert", "close", "print"] {
        engine::def_method(&g, ctx, name, NativeFunction::from_fn_ptr(n_noop), 0)?;
    }
    engine::def_method(&g, ctx, "confirm", NativeFunction::from_fn_ptr(n_false), 1)?;
    engine::def_method(&g, ctx, "prompt", NativeFunction::from_fn_ptr(n_null), 1)?;
    engine::def_method(&g, ctx, "open", NativeFunction::from_fn_ptr(n_null), 1)?;
    engine::def_method(
        &g,
        ctx,
        "getSelection",
        NativeFunction::from_fn_ptr(n_get_selection),
        0,
    )?;
    Ok(())
}

fn n_get_selection(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = ObjectInitializer::new(ctx)
        .property(
            JsString::from("rangeCount"),
            JsValue::from(0),
            Attribute::ENUMERABLE | Attribute::WRITABLE,
        )
        .build();
    engine::def_method(
        &s,
        ctx,
        "removeAllRanges",
        NativeFunction::from_fn_ptr(n_noop),
        0,
    )?;
    engine::def_method(&s, ctx, "addRange", NativeFunction::from_fn_ptr(n_noop), 1)?;
    engine::def_method(
        &s,
        ctx,
        "toString",
        NativeFunction::from_fn_ptr(n_empty_str),
        0,
    )?;
    Ok(JsValue::from(s))
}

pub fn set_window_aliases(ctx: &mut Context) -> JsResult<()> {
    let g = ctx.global_object();
    for alias in ["window", "self", "top", "parent", "frames"] {
        g.set(JsString::from(alias), g.clone(), false, ctx)?;
    }
    Ok(())
}
