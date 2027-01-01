//! Native Rust `URL` and `URLSearchParams` implementations (backed by `aiweb_core::url::Url`
//! resolution and Rust string lists), replacing ~135 lines of L1 JS URL polyfill.

use aiweb_core::url::Url;
use boa_engine::object::builtins::{JsArray, JsFunction};
use boa_engine::object::ObjectInitializer;
use boa_engine::prelude::*;
use boa_engine::JsSymbol;
use boa_engine::{Context, JsError, JsResult};

use crate::{engine, host, text_native};

/// Canonicalizes a `Url` (default port 80/443 omitted) and returns `(href, Url)` parts.
pub fn canonicalize_url(mut u: Url) -> (String, Url) {
    if (u.scheme == "http" && u.port == Some(80)) || (u.scheme == "https" && u.port == Some(443)) {
        u.port = None;
    }
    let s = u.to_url_string();
    (s, u)
}

/// Resolves `raw` against `base` using `aiweb_core::url` and returns canonical URL string,
/// falling back to `raw` when unresolvable.
pub fn resolve_url_canonical(raw: &str, base: &str) -> String {
    Url::parse(base)
        .and_then(|b| b.resolve(raw))
        .map(|u| canonicalize_url(u).0)
        .unwrap_or_else(|_| raw.to_string())
}

pub fn resolve_url_checked(raw: &str, base: &str) -> Result<String, String> {
    Url::parse(base)
        .map_err(|e| format!("base URL error: {e}"))?
        .resolve(raw)
        .map(|u| canonicalize_url(u).0)
        .map_err(|e| e.to_string())
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h = |c: u8| (c as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (h(bytes[i + 1]), h(bytes[i + 2])) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '*' | '-' | '.' | '_') {
            out.push(c);
        } else if c == ' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn parse_params_from_str(input: &str) -> Vec<(String, String)> {
    let s = input.strip_prefix('?').unwrap_or(input);
    let mut list = Vec::new();
    if s.is_empty() {
        return list;
    }
    for part in s.split('&') {
        if part.is_empty() {
            continue;
        }
        match part.split_once('=') {
            Some((k, v)) => list.push((percent_decode(k), percent_decode(v))),
            None => list.push((percent_decode(part), String::new())),
        }
    }
    list
}

fn params_list_of(this: &JsValue) -> Option<Vec<(String, String)>> {
    this.as_object().and_then(|o| {
        o.downcast_ref::<host::UrlParamsData>()
            .map(|d| d.list.clone())
    })
}

fn params_data_mut<T>(
    this: &JsValue,
    f: impl FnOnce(&mut Vec<(String, String)>) -> T,
) -> Option<T> {
    let o = this.as_object()?;
    let mut r = o.downcast_mut::<host::UrlParamsData>()?;
    Some(f(&mut r.list))
}

fn collect_pairs_from_init(init: Option<&JsValue>, ctx: &mut Context) -> Vec<(String, String)> {
    let Some(v) = init.filter(|v| !v.is_null() && !v.is_undefined()) else {
        return Vec::new();
    };
    if let Some(s) = v.as_string() {
        return parse_params_from_str(&s.to_std_string_lossy());
    }
    if let Some(l) = params_list_of(v) {
        return l;
    }
    if let Some(o) = v.as_object() {
        if o.is_array() {
            if let Ok(arr) = JsArray::from_object(o.clone()) {
                let mut out = Vec::new();
                if let Ok(len) = arr.length(ctx) {
                    for i in 0..len {
                        if let Ok(pv) = arr.get(i, ctx) {
                            if let Some(po) = pv.as_object() {
                                let k = po
                                    .get(0, ctx)
                                    .ok()
                                    .and_then(|x| x.to_string(ctx).ok())
                                    .map(|s| s.to_std_string_lossy())
                                    .unwrap_or_default();
                                let val = po
                                    .get(1, ctx)
                                    .ok()
                                    .and_then(|x| x.to_string(ctx).ok())
                                    .map(|s| s.to_std_string_lossy())
                                    .unwrap_or_default();
                                out.push((k, val));
                            }
                        }
                    }
                }
                return out;
            }
        }
        // Plain record { k: v } via Object.keys(init).
        let mut out = Vec::new();
        let g = ctx.global_object();
        if let Ok(obj_v) = g.get(JsString::from("Object"), ctx) {
            if let Some(obj_fn) = obj_v.as_object() {
                if let Ok(keys_v) = obj_fn.get(JsString::from("keys"), ctx) {
                    if let Some(keys_f) = keys_v.as_object() {
                        if let Ok(keys_arr) = keys_f.call(&obj_v, std::slice::from_ref(v), ctx) {
                            if let Some(ka) = keys_arr.as_object() {
                                if let Ok(arr) = JsArray::from_object(ka) {
                                    if let Ok(len) = arr.length(ctx) {
                                        for i in 0..len {
                                            if let Ok(kv) = arr.get(i, ctx) {
                                                if let Ok(key_str) = kv.to_string(ctx) {
                                                    let ks = key_str.to_std_string_lossy();
                                                    let val_s = o
                                                        .get(JsString::from(ks.as_str()), ctx)
                                                        .ok()
                                                        .and_then(|x| x.to_string(ctx).ok())
                                                        .map(|s| s.to_std_string_lossy())
                                                        .unwrap_or_default();
                                                    out.push((ks, val_s));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        return out;
    }
    Vec::new()
}

fn build_urlsearchparams_obj(ctx: &mut Context, list: Vec<(String, String)>) -> JsResult<JsObject> {
    let proto = host::PROTOS
        .with(|p| p.borrow().as_ref().map(|ps| ps.url_search_params.clone()))
        .unwrap_or_else(|| ObjectInitializer::new(ctx).build());
    let obj =
        ObjectInitializer::with_native_data_and_proto(host::UrlParamsData { list }, proto, ctx)
            .build();
    Ok(obj)
}

fn n_usp_ctor(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let list = collect_pairs_from_init(a.first(), ctx);
    Ok(JsValue::from(build_urlsearchparams_obj(ctx, list)?))
}

fn n_usp_size_get(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        params_list_of(this).map(|l| l.len()).unwrap_or(0) as f64,
    ))
}

fn n_usp_append(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?;
    let v = host::arg_str(a, 1, ctx)?;
    params_data_mut(this, |l| l.push((k, v)));
    Ok(JsValue::undefined())
}

fn n_usp_delete(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?;
    let has_val = a.get(1).is_some_and(|v| !v.is_undefined());
    let v = if has_val {
        host::arg_str(a, 1, ctx)?
    } else {
        String::new()
    };
    params_data_mut(this, |l| {
        l.retain(|(lk, lv)| !(lk == &k && (!has_val || lv == &v)))
    });
    Ok(JsValue::undefined())
}

fn n_usp_get(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?;
    Ok(
        match params_list_of(this)
            .and_then(|l| l.into_iter().find(|(lk, _)| lk == &k).map(|(_, v)| v))
        {
            Some(v) => host::js_str(&v),
            None => JsValue::null(),
        },
    )
}

fn n_usp_get_all(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?;
    let vals: Vec<JsValue> = params_list_of(this)
        .unwrap_or_default()
        .into_iter()
        .filter(|(lk, _)| lk == &k)
        .map(|(_, v)| host::js_str(&v))
        .collect();
    let arr = JsArray::from_iter(vals, ctx);
    let o: JsObject = arr.into();
    Ok(JsValue::from(o))
}

fn n_usp_has(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?;
    let has_val = a.get(1).is_some_and(|v| !v.is_undefined());
    let v = if has_val {
        host::arg_str(a, 1, ctx)?
    } else {
        String::new()
    };
    let found = params_list_of(this)
        .map(|l| l.iter().any(|(lk, lv)| lk == &k && (!has_val || lv == &v)))
        .unwrap_or(false);
    Ok(JsValue::from(found))
}

fn n_usp_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?;
    let v = host::arg_str(a, 1, ctx)?;
    params_data_mut(this, |l| {
        let mut found = false;
        let mut out = Vec::with_capacity(l.len() + 1);
        for (lk, lv) in l.drain(..) {
            if lk == k {
                if !found {
                    out.push((k.clone(), v.clone()));
                    found = true;
                }
            } else {
                out.push((lk, lv));
            }
        }
        if !found {
            out.push((k, v));
        }
        *l = out;
    });
    Ok(JsValue::undefined())
}

fn n_usp_sort(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    params_data_mut(this, |l| l.sort_by(|a, b| a.0.cmp(&b.0)));
    Ok(JsValue::undefined())
}

fn n_usp_for_each(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let list = params_list_of(this).unwrap_or_default();
    if let Some(cb) = a
        .first()
        .and_then(JsValue::as_object)
        .filter(|o| o.is_callable())
    {
        let this_arg = a.get(1).cloned().unwrap_or(JsValue::undefined());
        for (k, v) in list {
            cb.call(
                &this_arg,
                &[host::js_str(&v), host::js_str(&k), this.clone()],
                ctx,
            )?;
        }
    }
    Ok(JsValue::undefined())
}

fn n_usp_to_string(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let list = params_list_of(this).unwrap_or_default();
    let s = list
        .iter()
        .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    Ok(host::js_str(&s))
}

fn n_usp_entries(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let list = params_list_of(this).unwrap_or_default();
    let mut items = Vec::with_capacity(list.len());
    for (k, v) in list {
        let pair = JsArray::from_iter([host::js_str(&k), host::js_str(&v)], ctx);
        let po: JsObject = pair.into();
        items.push(JsValue::from(po));
    }
    let arr = JsArray::from_iter(items, ctx);
    iterator_from_array(&arr, ctx)
}

fn n_usp_keys(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let list = params_list_of(this).unwrap_or_default();
    let arr = JsArray::from_iter(list.into_iter().map(|(k, _)| host::js_str(&k)), ctx);
    array_values_method(&arr, ctx)
}

fn n_usp_values(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let list = params_list_of(this).unwrap_or_default();
    let arr = JsArray::from_iter(list.into_iter().map(|(_, v)| host::js_str(&v)), ctx);
    array_values_method(&arr, ctx)
}

fn array_values_method(arr: &JsArray, ctx: &mut Context) -> JsResult<JsValue> {
    safe_values_iter(arr, ctx)
}

fn iterator_from_array(arr: &JsArray, ctx: &mut Context) -> JsResult<JsValue> {
    let obj: JsObject = arr.clone().into();
    let sym: JsSymbol = JsSymbol::iterator();
    let m = obj.get(sym, ctx)?;
    if let Some(mo) = m.as_object() {
        mo.call(&JsValue::from(obj), &[], ctx)
    } else {
        safe_values_iter(arr, ctx)
    }
}

// Avoid mutual recursion if Array.prototype.values were deleted by page code.
fn safe_values_iter(arr: &JsArray, ctx: &mut Context) -> JsResult<JsValue> {
    let obj: JsObject = arr.clone().into();
    let vals = obj.get(JsString::from("values"), ctx)?;
    match vals.as_object() {
        Some(vf) => vf.call(&JsValue::from(obj), &[], ctx),
        None => Err(JsError::from(
            boa_engine::JsNativeError::typ().with_message("Array iterator unavailable"),
        )),
    }
}

fn url_parts_getter(this: &JsValue, field: &str, _ctx: &mut Context) -> JsResult<JsValue> {
    let href = this
        .as_object()
        .and_then(|o| o.downcast_ref::<host::UrlData>().map(|d| d.href.clone()))
        .unwrap_or_default();
    let u = Url::parse(&href)
        .map_err(|e| JsError::from(boa_engine::JsNativeError::typ().with_message(e)))?;
    let (href_c, u) = canonicalize_url(u);
    let val = match field {
        "href" => JsString::from(href_c),
        "protocol" => JsString::from(format!("{}:", u.scheme)),
        "hostname" => JsString::from(u.host.clone()),
        "port" => JsString::from(u.port.map(|p| p.to_string()).unwrap_or_default()),
        "host" => {
            let hostname = if u.host.contains(':') {
                format!("[{}]", u.host)
            } else {
                u.host.clone()
            };
            JsString::from(match u.port {
                Some(p) => format!("{hostname}:{p}"),
                None => hostname,
            })
        }
        "pathname" => JsString::from(if u.path.starts_with('/') {
            u.path.clone()
        } else {
            format!("/{}", u.path)
        }),
        "search" => JsString::from(
            u.query
                .as_ref()
                .map(|q| format!("?{q}"))
                .unwrap_or_default(),
        ),
        "hash" => JsString::from(
            u.fragment
                .as_ref()
                .map(|f| format!("#{f}"))
                .unwrap_or_default(),
        ),
        "origin" => {
            if u.scheme == "http" || u.scheme == "https" {
                let hostname = if u.host.contains(':') {
                    format!("[{}]", u.host)
                } else {
                    u.host.clone()
                };
                let auth = match u.port {
                    Some(p) => format!("{hostname}:{p}"),
                    None => hostname,
                };
                JsString::from(format!("{}://{}", u.scheme, auth))
            } else {
                JsString::from("null")
            }
        }
        _ => JsString::from(""),
    };
    Ok(JsValue::from(val))
}

macro_rules! url_getter_fn {
    ($name:ident => $field:expr) => {
        fn $name(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
            url_parts_getter(this, $field, ctx)
        }
    };
}

url_getter_fn!(n_url_href_get => "href");
url_getter_fn!(n_url_protocol_get => "protocol");
url_getter_fn!(n_url_hostname_get => "hostname");
url_getter_fn!(n_url_port_get => "port");
url_getter_fn!(n_url_host_get => "host");
url_getter_fn!(n_url_pathname_get => "pathname");
url_getter_fn!(n_url_search_get => "search");
url_getter_fn!(n_url_hash_get => "hash");
url_getter_fn!(n_url_origin_get => "origin");

fn n_url_href_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw = host::arg_str(a, 0, ctx)?;
    if let Some(o) = this.as_object() {
        let base = o
            .downcast_ref::<host::UrlData>()
            .map(|d| d.href.clone())
            .unwrap_or_else(host::current_href);
        let resolved = resolve_url_canonical(&raw, &base);
        if let Some(mut d) = o.downcast_mut::<host::UrlData>() {
            d.href = resolved;
        }
    }
    Ok(JsValue::undefined())
}

fn n_url_ctor(_this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw = host::arg_str(a, 0, ctx)?;
    let href = match a.get(1).filter(|v| !v.is_undefined()) {
        Some(b) => {
            let bs = b.to_string(ctx)?.to_std_string_lossy();
            resolve_url_checked(&raw, &bs)
                .map_err(|e| JsError::from(boa_engine::JsNativeError::typ().with_message(e)))?
        }
        None => Url::parse(&raw)
            .map(|u| canonicalize_url(u).0)
            .map_err(|e| JsError::from(boa_engine::JsNativeError::typ().with_message(e)))?,
    };
    let proto = host::PROTOS
        .with(|p| p.borrow().as_ref().map(|ps| ps.url.clone()))
        .unwrap_or_else(|| ObjectInitializer::new(ctx).build());
    let obj =
        ObjectInitializer::with_native_data_and_proto(host::UrlData { href }, proto, ctx).build();
    Ok(JsValue::from(obj))
}

fn n_url_search_params_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        if let Ok(cached) = o.get(JsString::from("_xt_sp"), ctx) {
            if cached.is_object() {
                return Ok(cached);
            }
        }
        let q = o
            .get(JsString::from("search"), ctx)
            .ok()
            .and_then(|v| v.as_string().map(|s| s.to_std_string_lossy()))
            .unwrap_or_default();
        let sp = build_urlsearchparams_obj(ctx, parse_params_from_str(&q))?;
        o.set(
            JsString::from("_xt_sp"),
            JsValue::from(sp.clone()),
            false,
            ctx,
        )?;
        return Ok(JsValue::from(sp));
    }
    Ok(JsValue::undefined())
}

fn n_url_to_string(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    url_parts_getter(this, "href", ctx)
}

fn n_url_can_parse(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw = host::arg_str(a, 0, ctx)?;
    let ok = match a.get(1).filter(|v| !v.is_undefined()) {
        Some(b) => {
            let bs = b
                .to_string(ctx)
                .map(|s| s.to_std_string_lossy())
                .unwrap_or_default();
            resolve_url_checked(&raw, &bs).is_ok()
        }
        None => Url::parse(&raw).is_ok(),
    };
    Ok(JsValue::from(ok))
}

fn n_url_create_object_url(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(host::js_str(&text_native::alloc_blob_url()))
}

fn n_url_revoke_object_url(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

pub struct UrlProtos {
    pub url: JsObject,
    pub url_search_params: JsObject,
}

pub fn build_url_protos(ctx: &mut Context) -> JsResult<UrlProtos> {
    let url = engine::mk_root_proto(ctx);
    engine::def_acc(
        &url,
        ctx,
        "href",
        NativeFunction::from_fn_ptr(n_url_href_get),
        Some(NativeFunction::from_fn_ptr(n_url_href_set)),
    )?;
    engine::def_acc(
        &url,
        ctx,
        "protocol",
        NativeFunction::from_fn_ptr(n_url_protocol_get),
        None,
    )?;
    engine::def_acc(
        &url,
        ctx,
        "hostname",
        NativeFunction::from_fn_ptr(n_url_hostname_get),
        None,
    )?;
    engine::def_acc(
        &url,
        ctx,
        "port",
        NativeFunction::from_fn_ptr(n_url_port_get),
        None,
    )?;
    engine::def_acc(
        &url,
        ctx,
        "host",
        NativeFunction::from_fn_ptr(n_url_host_get),
        None,
    )?;
    engine::def_acc(
        &url,
        ctx,
        "pathname",
        NativeFunction::from_fn_ptr(n_url_pathname_get),
        None,
    )?;
    engine::def_acc(
        &url,
        ctx,
        "search",
        NativeFunction::from_fn_ptr(n_url_search_get),
        None,
    )?;
    engine::def_acc(
        &url,
        ctx,
        "hash",
        NativeFunction::from_fn_ptr(n_url_hash_get),
        None,
    )?;
    engine::def_acc(
        &url,
        ctx,
        "origin",
        NativeFunction::from_fn_ptr(n_url_origin_get),
        None,
    )?;
    engine::def_acc(
        &url,
        ctx,
        "searchParams",
        NativeFunction::from_fn_ptr(n_url_search_params_get),
        None,
    )?;
    engine::def_method(
        &url,
        ctx,
        "toString",
        NativeFunction::from_fn_ptr(n_url_to_string),
        0,
    )?;
    engine::def_method(
        &url,
        ctx,
        "toJSON",
        NativeFunction::from_fn_ptr(n_url_to_string),
        0,
    )?;

    let usp = engine::mk_root_proto(ctx);
    engine::def_acc(
        &usp,
        ctx,
        "size",
        NativeFunction::from_fn_ptr(n_usp_size_get),
        None,
    )?;
    engine::def_method(
        &usp,
        ctx,
        "append",
        NativeFunction::from_fn_ptr(n_usp_append),
        2,
    )?;
    engine::def_method(
        &usp,
        ctx,
        "delete",
        NativeFunction::from_fn_ptr(n_usp_delete),
        2,
    )?;
    engine::def_method(&usp, ctx, "get", NativeFunction::from_fn_ptr(n_usp_get), 1)?;
    engine::def_method(
        &usp,
        ctx,
        "getAll",
        NativeFunction::from_fn_ptr(n_usp_get_all),
        1,
    )?;
    engine::def_method(&usp, ctx, "has", NativeFunction::from_fn_ptr(n_usp_has), 2)?;
    engine::def_method(&usp, ctx, "set", NativeFunction::from_fn_ptr(n_usp_set), 2)?;
    engine::def_method(
        &usp,
        ctx,
        "sort",
        NativeFunction::from_fn_ptr(n_usp_sort),
        0,
    )?;
    engine::def_method(
        &usp,
        ctx,
        "forEach",
        NativeFunction::from_fn_ptr(n_usp_for_each),
        1,
    )?;
    engine::def_method(
        &usp,
        ctx,
        "toString",
        NativeFunction::from_fn_ptr(n_usp_to_string),
        0,
    )?;
    engine::def_method(
        &usp,
        ctx,
        "entries",
        NativeFunction::from_fn_ptr(n_usp_entries),
        0,
    )?;
    engine::def_method(
        &usp,
        ctx,
        "keys",
        NativeFunction::from_fn_ptr(n_usp_keys),
        0,
    )?;
    engine::def_method(
        &usp,
        ctx,
        "values",
        NativeFunction::from_fn_ptr(n_usp_values),
        0,
    )?;
    let sym: JsSymbol = JsSymbol::iterator();
    usp.define_property_or_throw(
        sym,
        boa_engine::property::PropertyDescriptor::builder()
            .value(url_entries_symbol_fn(ctx))
            .writable(true)
            .enumerable(false)
            .configurable(true)
            .build(),
        ctx,
    )?;

    Ok(UrlProtos {
        url,
        url_search_params: usp,
    })
}

fn url_entries_symbol_fn(ctx: &mut Context) -> JsFunction {
    let nf = NativeFunction::from_fn_ptr(n_usp_entries);
    boa_engine::object::FunctionObjectBuilder::new(ctx.realm(), nf)
        .name(JsString::from("[Symbol.iterator]"))
        .length(0)
        .constructor(false)
        .build()
}

pub fn register_url_globals(ctx: &mut Context, p: &UrlProtos) -> JsResult<()> {
    let url_ctor = engine::register_class(
        ctx,
        "URL",
        &p.url,
        NativeFunction::from_fn_ptr(n_url_ctor),
        1,
    )?;
    engine::def_method(
        &url_ctor,
        ctx,
        "canParse",
        NativeFunction::from_fn_ptr(n_url_can_parse),
        2,
    )?;
    engine::def_method(
        &url_ctor,
        ctx,
        "createObjectURL",
        NativeFunction::from_fn_ptr(n_url_create_object_url),
        1,
    )?;
    engine::def_method(
        &url_ctor,
        ctx,
        "revokeObjectURL",
        NativeFunction::from_fn_ptr(n_url_revoke_object_url),
        1,
    )?;
    engine::register_class(
        ctx,
        "URLSearchParams",
        &p.url_search_params,
        NativeFunction::from_fn_ptr(n_usp_ctor),
        0,
    )?;
    Ok(())
}
