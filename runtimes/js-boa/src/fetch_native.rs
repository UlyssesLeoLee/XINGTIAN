//! Native Rust `Headers`, `fetch()` and progressive network streaming bridge.
//!
//! Each `fetch()` spawns a background `std::thread` calling `HttpFetcher::open_stream`
//! (cloning the thread-local fetcher so cookie jar and idle connection pool `Arc`s are shared).
//! Head/chunk/end/error messages flow over one bounded `sync_channel` per fetch (bounded
//! capacity gives TCP backpressure). Main-thread `poll_streams` drains non-blocking
//! `try_recv`, resolves the `fetch` Promise on head arrival with a native `Response` object,
//! and serves `reader.read()` demand via native `__xtFetchPull` Promises so concurrent
//! streams and interleaved `fetch()` ack requests all progress inside the pump loop.

use aiweb_core::http_stream::FetchRequest;
use aiweb_core::url::Url;
use boa_engine::object::builtins::{JsArray, JsArrayBuffer, JsFunction, JsPromise, JsUint8Array};
use boa_engine::object::ObjectInitializer;
use boa_engine::prelude::*;
use boa_engine::property::PropertyDescriptor;
use boa_engine::{Context, JsError, JsResult};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc;

use crate::{engine, host, url_native};

const FORBIDDEN_REQ_HEADERS: [&str; 12] = [
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authorization",
    "te",
    "trailer",
    "upgrade",
    "cookie",
    "accept-encoding",
];

#[derive(Clone, Debug)]
pub struct FetchHead {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub final_url: String,
}

pub enum StreamMsg {
    Head(FetchHead),
    Chunk(Vec<u8>),
    End,
    Error(String),
}

type DeferredPair = (JsFunction, JsFunction);

pub struct FetchState {
    pub rx: Option<mpsc::Receiver<StreamMsg>>,
    pub initial_url: String,
    pub head: Option<FetchHead>,
    pub buffered: VecDeque<Vec<u8>>,
    pub collected: Vec<u8>,
    pub done: bool,
    pub error: Option<String>,
    pub cancelled: bool,
    pub fetch_waiter: Option<DeferredPair>,
    pub pull_waiter: Option<DeferredPair>,
    pub body_waiters: Vec<(u8, JsFunction, JsFunction)>, // kind: 0 text, 1 json, 2 arrayBuffer
    pub fetch_log_idx: Option<usize>,
}

thread_local! {
    static FETCH_STATES: RefCell<HashMap<u64, FetchState>> = RefCell::new(HashMap::new());
    static NEXT_FETCH_ID: Cell<u64> = const { Cell::new(1) };
}

pub fn clear_fetch_states() {
    FETCH_STATES.with(|m| m.borrow_mut().clear());
}

fn type_err(msg: &str) -> JsError {
    JsError::from(boa_engine::JsNativeError::typ().with_message(msg.to_string()))
}

fn make_error_value(msg: &str, ctx: &mut Context) -> JsValue {
    let e = JsError::from(boa_engine::JsNativeError::typ().with_message(msg.to_string()));
    e.into_opaque(ctx).unwrap_or_else(|_| host::js_str(msg))
}

fn reject_promise(msg: &str, ctx: &mut Context) -> JsResult<JsValue> {
    let (p, res) = JsPromise::new_pending(ctx);
    let ev = make_error_value(msg, ctx);
    res.reject.call(&JsValue::undefined(), &[ev], ctx)?;
    Ok(JsValue::from(p))
}

fn resolve_promise(val: JsValue, ctx: &mut Context) -> JsResult<JsValue> {
    let (p, res) = JsPromise::new_pending(ctx);
    res.resolve.call(&JsValue::undefined(), &[val], ctx)?;
    Ok(JsValue::from(p))
}

// ---- Headers native class ----

fn headers_proto_obj(ctx: &mut Context) -> JsObject {
    host::PROTOS
        .with(|p| p.borrow().as_ref().map(|ps| ps.headers.clone()))
        .unwrap_or_else(|| engine::mk_root_proto(ctx))
}

pub fn make_headers_obj(list: Vec<(String, String)>, ctx: &mut Context) -> JsObject {
    let proto = headers_proto_obj(ctx);
    let normalized: Vec<(String, String)> = list
        .into_iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v))
        .collect();
    ObjectInitializer::with_native_data_and_proto(
        host::HeadersData { list: normalized },
        proto,
        ctx,
    )
    .build()
}

fn h_list_get(this: &JsValue) -> Vec<(String, String)> {
    this.as_object()
        .and_then(|o| {
            o.downcast_ref::<host::HeadersData>()
                .map(|d| d.list.clone())
        })
        .unwrap_or_default()
}

fn h_list_set(this: &JsValue, list: Vec<(String, String)>) {
    if let Some(o) = this.as_object() {
        if let Some(mut d) = o.downcast_mut::<host::HeadersData>() {
            d.list = list;
        }
    }
}

fn header_values_for(list: &[(String, String)], name_lower: &str) -> Vec<String> {
    list.iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case(name_lower))
        .map(|(_, v)| v.clone())
        .collect()
}

fn n_headers_append(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let v = host::arg_str(a, 1, ctx)?;
    let mut list = h_list_get(this);
    list.push((k, v));
    h_list_set(this, list);
    Ok(JsValue::undefined())
}

fn n_headers_set(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let v = host::arg_str(a, 1, ctx)?;
    let mut list: Vec<(String, String)> = h_list_get(this)
        .into_iter()
        .filter(|(ek, _)| ek.to_ascii_lowercase() != k)
        .collect();
    list.push((k, v));
    h_list_set(this, list);
    Ok(JsValue::undefined())
}

fn n_headers_delete(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let list: Vec<(String, String)> = h_list_get(this)
        .into_iter()
        .filter(|(ek, _)| ek.to_ascii_lowercase() != k)
        .collect();
    h_list_set(this, list);
    Ok(JsValue::undefined())
}

fn n_headers_get(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let list = h_list_get(this);
    let vals = header_values_for(&list, &k);
    if vals.is_empty() {
        Ok(JsValue::null())
    } else {
        Ok(host::js_str(&vals.join(", ")))
    }
}

fn n_headers_has(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let k = host::arg_str(a, 0, ctx)?.to_ascii_lowercase();
    let list = h_list_get(this);
    Ok(JsValue::from(!header_values_for(&list, &k).is_empty()))
}

fn n_headers_get_set_cookie(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(JsArray::from_iter(
        Vec::<JsValue>::new(),
        ctx,
    )))
}

fn unique_header_keys(list: &[(String, String)]) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for (k, _) in list {
        if !keys.iter().any(|existing| existing.eq_ignore_ascii_case(k)) {
            keys.push(k.to_ascii_lowercase());
        }
    }
    keys
}

fn array_iterator(ctx: &mut Context, arr: &JsArray) -> JsResult<JsValue> {
    let obj: JsObject = arr.clone().into();
    let sym: JsSymbol = JsSymbol::iterator();
    let m = obj.get(sym, ctx)?;
    let mo = m
        .as_object()
        .ok_or_else(|| type_err("Array iterator missing"))?;
    mo.call(&JsValue::from(obj), &[], ctx)
}

fn n_headers_for_each(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(cb) = a.first().and_then(JsValue::as_object) else {
        return Err(type_err("Headers.forEach requires callback"));
    };
    if !cb.is_callable() {
        return Err(type_err("Headers.forEach callback not callable"));
    }
    let this_arg = a.get(1).cloned().unwrap_or(JsValue::undefined());
    let list = h_list_get(this);
    for k in unique_header_keys(&list) {
        let v = header_values_for(&list, &k).join(", ");
        cb.call(
            &this_arg,
            &[host::js_str(&v), host::js_str(&k), this.clone()],
            ctx,
        )?;
    }
    Ok(JsValue::undefined())
}

fn n_headers_entries(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let list = h_list_get(this);
    let mut pairs = Vec::new();
    for k in unique_header_keys(&list) {
        let v = header_values_for(&list, &k).join(", ");
        let pair: JsObject = JsArray::from_iter([host::js_str(&k), host::js_str(&v)], ctx).into();
        pairs.push(JsValue::from(pair));
    }
    let arr = JsArray::from_iter(pairs, ctx);
    array_iterator(ctx, &arr)
}

fn n_headers_keys(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let list = h_list_get(this);
    let keys: Vec<JsValue> = unique_header_keys(&list)
        .into_iter()
        .map(|k| host::js_str(&k))
        .collect();
    let arr = JsArray::from_iter(keys, ctx);
    array_iterator(ctx, &arr)
}

fn n_headers_values(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let list = h_list_get(this);
    let vals: Vec<JsValue> = unique_header_keys(&list)
        .into_iter()
        .map(|k| host::js_str(&header_values_for(&list, &k).join(", ")))
        .collect();
    let arr = JsArray::from_iter(vals, ctx);
    array_iterator(ctx, &arr)
}

/// Collects `(name, value)` pairs from a `Headers` instance, array of `[k,v]` pairs,
/// or plain object (or any object with a `forEach` method as fallback).
pub fn collect_header_pairs(init: &JsValue, ctx: &mut Context) -> Vec<(String, String)> {
    let Some(o) = init.as_object() else {
        return Vec::new();
    };
    if let Some(d) = o.downcast_ref::<host::HeadersData>() {
        return merge_header_pairs(d.list.clone());
    }
    if o.is_array() {
        let mut out = Vec::new();
        if let Ok(arr) = JsArray::from_object(o.clone()) {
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
                            let v = po
                                .get(1, ctx)
                                .ok()
                                .and_then(|x| x.to_string(ctx).ok())
                                .map(|s| s.to_std_string_lossy())
                                .unwrap_or_default();
                            out.push((k, v));
                        }
                    }
                }
            }
        }
        return merge_header_pairs(out);
    }
    let mut out = Vec::new();
    if let Ok(keys_v) = object_keys(init, ctx) {
        if let Some(ka) = keys_v.as_object() {
            if let Ok(ka_arr) = JsArray::from_object(ka.clone()) {
                if let Ok(len) = ka_arr.length(ctx) {
                    for i in 0..len {
                        if let Ok(kv) = ka_arr.get(i, ctx) {
                            let k = kv
                                .to_string(ctx)
                                .map(|s| s.to_std_string_lossy())
                                .unwrap_or_default();
                            if let Ok(vv) = o.get(JsString::from(k.as_str()), ctx) {
                                let vs = vv
                                    .to_string(ctx)
                                    .map(|s| s.to_std_string_lossy())
                                    .unwrap_or_default();
                                out.push((k, vs));
                            }
                        }
                    }
                }
            }
        }
    }
    merge_header_pairs(out)
}

fn object_keys(v: &JsValue, ctx: &mut Context) -> JsResult<JsValue> {
    let obj_g = ctx.global_object().get(JsString::from("Object"), ctx)?;
    let oo = obj_g
        .as_object()
        .ok_or_else(|| type_err("Object missing"))?;
    let kf = oo.get(JsString::from("keys"), ctx)?;
    let ko = kf
        .as_object()
        .ok_or_else(|| type_err("Object.keys missing"))?;
    ko.call(&obj_g, std::slice::from_ref(v), ctx)
}

fn merge_header_pairs(pairs: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (k, v) in pairs {
        let kl = k.to_ascii_lowercase();
        if let Some(entry) = out.iter_mut().find(|(ek, _)| ek == &kl) {
            entry.1.push_str(", ");
            entry.1.push_str(&v);
        } else {
            out.push((kl, v));
        }
    }
    out
}

fn n_headers_ctor(_this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let pairs = match a.first() {
        Some(v) if !v.is_null() && !v.is_undefined() => collect_header_pairs(v, ctx),
        _ => Vec::new(),
    };
    Ok(JsValue::from(make_headers_obj(pairs, ctx)))
}

pub fn build_headers_proto(ctx: &mut Context) -> JsResult<JsObject> {
    let p = engine::mk_root_proto(ctx);
    engine::def_method(
        &p,
        ctx,
        "append",
        NativeFunction::from_fn_ptr(n_headers_append),
        2,
    )?;
    engine::def_method(
        &p,
        ctx,
        "set",
        NativeFunction::from_fn_ptr(n_headers_set),
        2,
    )?;
    engine::def_method(
        &p,
        ctx,
        "delete",
        NativeFunction::from_fn_ptr(n_headers_delete),
        1,
    )?;
    engine::def_method(
        &p,
        ctx,
        "get",
        NativeFunction::from_fn_ptr(n_headers_get),
        1,
    )?;
    engine::def_method(
        &p,
        ctx,
        "has",
        NativeFunction::from_fn_ptr(n_headers_has),
        1,
    )?;
    engine::def_method(
        &p,
        ctx,
        "getSetCookie",
        NativeFunction::from_fn_ptr(n_headers_get_set_cookie),
        0,
    )?;
    engine::def_method(
        &p,
        ctx,
        "forEach",
        NativeFunction::from_fn_ptr(n_headers_for_each),
        1,
    )?;
    engine::def_method(
        &p,
        ctx,
        "entries",
        NativeFunction::from_fn_ptr(n_headers_entries),
        0,
    )?;
    engine::def_method(
        &p,
        ctx,
        "keys",
        NativeFunction::from_fn_ptr(n_headers_keys),
        0,
    )?;
    engine::def_method(
        &p,
        ctx,
        "values",
        NativeFunction::from_fn_ptr(n_headers_values),
        0,
    )?;
    let entries_fn = p.get(JsString::from("entries"), ctx)?;
    let sym: JsSymbol = JsSymbol::iterator();
    p.define_property_or_throw(
        sym,
        PropertyDescriptor::builder()
            .value(entries_fn)
            .writable(true)
            .enumerable(false)
            .configurable(true)
            .build(),
        ctx,
    )?;
    Ok(p)
}

// ---- Minimal native Request wrapper ----

fn n_request_ctor(_this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let raw_url = match a.first() {
        Some(v) if v.is_string() => v.to_string(ctx)?.to_std_string_lossy(),
        Some(v) => v
            .as_object()
            .and_then(|o| o.get(JsString::from("url"), ctx).ok())
            .map(|s| {
                s.to_string(ctx)
                    .map(|x| x.to_std_string_lossy())
                    .unwrap_or_default()
            })
            .unwrap_or_default(),
        None => String::new(),
    };
    let url = url_native::resolve_url_canonical(&raw_url, &host::current_href());
    let init = a.get(1).and_then(JsValue::as_object);
    let method = init
        .as_ref()
        .and_then(|i| i.get(JsString::from("method"), ctx).ok())
        .map(|v| {
            v.to_string(ctx)
                .map(|s| s.to_std_string_lossy())
                .unwrap_or_default()
        })
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "GET".to_string())
        .to_ascii_uppercase();
    let hdr_init = init
        .as_ref()
        .and_then(|i| i.get(JsString::from("headers"), ctx).ok())
        .unwrap_or(JsValue::undefined());
    let hdr_obj = make_headers_obj(collect_header_pairs(&hdr_init, ctx), ctx);
    let body_v = init
        .as_ref()
        .and_then(|i| i.get(JsString::from("body"), ctx).ok())
        .unwrap_or(JsValue::null());
    let proto = ctx
        .global_object()
        .get(JsString::from("Request"), ctx)
        .ok()
        .and_then(|r| r.as_object())
        .and_then(|r| r.get(JsString::from("prototype"), ctx).ok())
        .and_then(|p| p.as_object())
        .unwrap_or_else(|| engine::mk_root_proto(ctx));
    let obj = ObjectInitializer::new(ctx).build();
    obj.set_prototype(Some(proto));
    obj.set(JsString::from("url"), host::js_str(&url), false, ctx)?;
    obj.set(JsString::from("method"), host::js_str(&method), false, ctx)?;
    obj.set(JsString::from("headers"), hdr_obj, false, ctx)?;
    obj.set(JsString::from("body"), body_v, false, ctx)?;
    Ok(JsValue::from(obj))
}

// ---- Response native object ----

fn get_resp_stream_id(this: &JsValue, ctx: &mut Context) -> Option<u64> {
    this.as_object()
        .and_then(|o| o.get(JsString::from("_xt_stream_id"), ctx).ok())
        .and_then(|v| v.as_number())
        .map(|n| n as u64)
}

fn n_resp_body_used_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        if let Ok(bv) = o.get(JsString::from("body"), ctx) {
            if let Some(bo) = bv.as_object() {
                if let Ok(lv) = bo.get(JsString::from("locked"), ctx) {
                    return Ok(JsValue::from(lv.to_boolean()));
                }
            }
        }
    }
    Ok(JsValue::from(false))
}

fn body_value_for(kind: u8, bytes: &[u8], ctx: &mut Context) -> JsResult<JsValue> {
    match kind {
        0 => Ok(host::js_str(&String::from_utf8_lossy(bytes))),
        1 => {
            let json_g = ctx.global_object().get(JsString::from("JSON"), ctx)?;
            let jo = json_g.as_object().ok_or_else(|| type_err("JSON missing"))?;
            let pf = jo.get(JsString::from("parse"), ctx)?;
            let po = pf
                .as_object()
                .ok_or_else(|| type_err("JSON.parse missing"))?;
            let text_s = host::js_str(&String::from_utf8_lossy(bytes));
            po.call(&json_g, &[text_s], ctx)
        }
        _ => {
            let u8arr = JsUint8Array::from_iter(bytes.iter().copied(), ctx)?;
            u8arr.buffer(ctx)
        }
    }
}

fn n_resp_text(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_resp_body_call(0, this, ctx)
}

fn n_resp_json(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_resp_body_call(1, this, ctx)
}

fn n_resp_array_buffer(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_resp_body_call(2, this, ctx)
}

fn n_resp_body_call(kind: u8, this: &JsValue, ctx: &mut Context) -> JsResult<JsValue> {
    let Some(sid) = get_resp_stream_id(this, ctx) else {
        return reject_promise("invalid Response body stream", ctx);
    };
    enum Outcome {
        Immediate(Result<Vec<u8>, String>),
        Pending,
    }
    let outcome = FETCH_STATES.with(|m| {
        let map = m.borrow();
        match map.get(&sid) {
            None => Outcome::Immediate(Err("stream state gone".to_string())),
            Some(st) if st.error.is_some() => {
                Outcome::Immediate(Err(st.error.clone().unwrap_or_default()))
            }
            Some(st) if st.done => Outcome::Immediate(Ok(st.collected.clone())),
            Some(_) => Outcome::Pending,
        }
    });
    match outcome {
        Outcome::Immediate(Ok(bytes)) => {
            let v = body_value_for(kind, &bytes, ctx)?;
            resolve_promise(v, ctx)
        }
        Outcome::Immediate(Err(e)) => reject_promise(&e, ctx),
        Outcome::Pending => {
            let (p, res) = JsPromise::new_pending(ctx);
            FETCH_STATES.with(|m| {
                if let Some(st) = m.borrow_mut().get_mut(&sid) {
                    st.body_waiters.push((kind, res.resolve, res.reject));
                }
            });
            Ok(JsValue::from(p))
        }
    }
}

fn n_resp_clone(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(this.clone())
}

fn make_response_obj(
    sid: u64,
    head: &FetchHead,
    initial_url: &str,
    ctx: &mut Context,
) -> JsResult<JsObject> {
    let headers_obj = make_headers_obj(head.headers.clone(), ctx);
    let body_fn = ctx
        .global_object()
        .get(JsString::from("__xtMakeFetchBody"), ctx)?;
    let body_v = match body_fn.as_object() {
        Some(fo) if fo.is_callable() => {
            fo.call(&JsValue::undefined(), &[JsValue::from(sid as f64)], ctx)?
        }
        _ => JsValue::null(),
    };
    let ok = (200..300).contains(&head.status);
    let redirected = head.final_url != initial_url;
    let o = ObjectInitializer::new(ctx)
        .property(
            JsString::from("ok"),
            JsValue::from(ok),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("status"),
            JsValue::from(f64::from(head.status)),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("statusText"),
            host::js_str(&head.reason),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("url"),
            host::js_str(&head.final_url),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("redirected"),
            JsValue::from(redirected),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("type"),
            host::js_str("basic"),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("headers"),
            headers_obj,
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("body"),
            body_v,
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("_xt_stream_id"),
            JsValue::from(sid as f64),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .build();
    engine::def_method(&o, ctx, "text", NativeFunction::from_fn_ptr(n_resp_text), 0)?;
    engine::def_method(&o, ctx, "json", NativeFunction::from_fn_ptr(n_resp_json), 0)?;
    engine::def_method(
        &o,
        ctx,
        "arrayBuffer",
        NativeFunction::from_fn_ptr(n_resp_array_buffer),
        0,
    )?;
    engine::def_method(
        &o,
        ctx,
        "clone",
        NativeFunction::from_fn_ptr(n_resp_clone),
        0,
    )?;
    engine::def_acc(
        &o,
        ctx,
        "bodyUsed",
        NativeFunction::from_fn_ptr(n_resp_body_used_get),
        None,
    )?;
    Ok(o)
}

// ---- fetch(), __xtFetchPull, __xtFetchCancel ----

fn n_fetch(_this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let (raw_url, input_obj) = match a.first() {
        Some(v) if v.is_string() => (v.to_string(ctx)?.to_std_string_lossy(), None),
        Some(v) => {
            let o = v.as_object();
            let u = o.as_ref().and_then(|ob| {
                ob.get(JsString::from("url"), ctx)
                    .ok()
                    .filter(|v| !v.is_null() && !v.is_undefined())
                    .or_else(|| {
                        ob.get(JsString::from("href"), ctx)
                            .ok()
                            .filter(|v| !v.is_null() && !v.is_undefined())
                    })
            });
            let u_str = match u {
                Some(uv) => uv.to_string(ctx)?.to_std_string_lossy(),
                None => v.to_string(ctx)?.to_std_string_lossy(),
            };
            (u_str, o)
        }
        None => (String::new(), None),
    };
    let init = a.get(1).and_then(JsValue::as_object);
    let method = init
        .as_ref()
        .and_then(|i| i.get(JsString::from("method"), ctx).ok())
        .filter(|v| !v.is_null() && !v.is_undefined())
        .map(|v| {
            v.to_string(ctx)
                .map(|s| s.to_std_string_lossy())
                .unwrap_or_default()
        })
        .or_else(|| {
            input_obj.as_ref().and_then(|o| {
                o.get(JsString::from("method"), ctx)
                    .ok()
                    .filter(|v| !v.is_null() && !v.is_undefined())
                    .map(|v| {
                        v.to_string(ctx)
                            .map(|s| s.to_std_string_lossy())
                            .unwrap_or_default()
                    })
            })
        })
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "GET".to_string())
        .to_ascii_uppercase();

    let hdr_init = init
        .as_ref()
        .and_then(|i| i.get(JsString::from("headers"), ctx).ok())
        .filter(|v| !v.is_null() && !v.is_undefined())
        .or_else(|| {
            input_obj
                .as_ref()
                .and_then(|o| o.get(JsString::from("headers"), ctx).ok())
        });
    let raw_pairs = hdr_init
        .as_ref()
        .map(|hv| collect_header_pairs(hv, ctx))
        .unwrap_or_default();
    let mut headers: Vec<(String, String)> = Vec::new();
    for (k, v) in raw_pairs {
        let kl = k.to_ascii_lowercase();
        if FORBIDDEN_REQ_HEADERS.contains(&kl.as_str()) || k.is_empty() {
            continue;
        }
        if let Some(entry) = headers.iter_mut().find(|(ek, _)| ek == &kl) {
            entry.1.push_str(", ");
            entry.1.push_str(&v);
        } else {
            headers.push((kl, v));
        }
    }
    let req_rsc = headers
        .iter()
        .find(|(k, _)| k == "rsc")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();

    let body_val = init
        .as_ref()
        .and_then(|i| i.get(JsString::from("body"), ctx).ok())
        .filter(|v| !v.is_null() && !v.is_undefined());
    let mut body_bytes = Vec::new();
    if let Some(bv) = body_val {
        if let Some(bo) = bv.as_object() {
            if let Ok(u8a) = JsUint8Array::from_object(bo.clone()) {
                body_bytes = u8a.to_vec(ctx).unwrap_or_default();
            } else if let Ok(ab) = JsArrayBuffer::from_object(bo.clone()) {
                body_bytes = ab.to_vec().unwrap_or_default();
            } else {
                body_bytes = bv.to_string(ctx)?.to_std_string_lossy().into_bytes();
            }
        } else {
            body_bytes = bv.to_string(ctx)?.to_std_string_lossy().into_bytes();
        }
    }

    let abs_url = url_native::resolve_url_canonical(&raw_url, &host::current_href());
    let fetch_req = FetchRequest {
        method: method.clone(),
        headers,
        body: body_bytes,
    };

    // Push bounded fetch log entry now (status/bytes updated progressively by pump).
    let log_idx = host::FETCH_LOG.with(|l| {
        let mut log = l.borrow_mut();
        if log.len() < 200 {
            log.push(host::FetchLogEntry {
                url: abs_url.clone(),
                method: method.clone(),
                status: 0,
                bytes: 0,
                req_rsc,
            });
            Some(log.len() - 1)
        } else {
            None
        }
    });

    let (tx, rx) = mpsc::sync_channel::<StreamMsg>(16);
    let fetcher = host::STREAM_FETCHER.with(|f| f.clone());
    let thread_url = abs_url.clone();
    std::thread::spawn(move || {
        let url = match Url::parse(&thread_url) {
            Ok(u) => u,
            Err(e) => {
                let _ = tx.send(StreamMsg::Error(format!(
                    "invalid fetch URL '{thread_url}': {e}"
                )));
                return;
            }
        };
        match fetcher.open_stream(&url, &fetch_req) {
            Ok(mut stream) => {
                let head = FetchHead {
                    status: stream.status(),
                    reason: stream.reason().to_string(),
                    headers: stream.headers().to_vec(),
                    final_url: stream.final_url().to_string(),
                };
                if tx.send(StreamMsg::Head(head)).is_err() {
                    return;
                }
                loop {
                    match stream.read_chunk(16 * 1024) {
                        Ok(Some(bytes)) => {
                            if tx.send(StreamMsg::Chunk(bytes)).is_err() {
                                return;
                            }
                        }
                        Ok(None) => {
                            let _ = tx.send(StreamMsg::End);
                            break;
                        }
                        Err(e) => {
                            let _ = tx.send(StreamMsg::Error(e));
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(StreamMsg::Error(e));
            }
        }
    });

    let (p, resolving) = JsPromise::new_pending(ctx);
    let sid = NEXT_FETCH_ID.with(|c| {
        let id = c.get();
        c.set(id.saturating_add(1));
        id
    });
    FETCH_STATES.with(|m| {
        m.borrow_mut().insert(
            sid,
            FetchState {
                rx: Some(rx),
                initial_url: abs_url,
                head: None,
                buffered: VecDeque::new(),
                collected: Vec::new(),
                done: false,
                error: None,
                cancelled: false,
                fetch_waiter: Some((resolving.resolve, resolving.reject)),
                pull_waiter: None,
                body_waiters: Vec::new(),
                fetch_log_idx: log_idx,
            },
        );
    });
    Ok(JsValue::from(p))
}

fn n_xt_fetch_pull(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sid = a.first().and_then(JsValue::as_number).unwrap_or(0.0) as u64;
    enum Decision {
        Chunk(Vec<u8>),
        Eof,
        Err(String),
        Wait,
    }
    let decision = FETCH_STATES.with(|m| {
        let map = m.borrow();
        match map.get(&sid) {
            None => Decision::Eof,
            Some(st) if !st.buffered.is_empty() => Decision::Chunk(st.buffered[0].clone()),
            Some(st) if st.error.is_some() && st.buffered.is_empty() => {
                Decision::Err(st.error.clone().unwrap_or_default())
            }
            Some(st) if st.done || st.cancelled => Decision::Eof,
            Some(_) => Decision::Wait,
        }
    });
    match decision {
        Decision::Chunk(bytes) => {
            FETCH_STATES.with(|m| {
                if let Some(st) = m.borrow_mut().get_mut(&sid) {
                    st.buffered.pop_front();
                }
            });
            let u8arr = JsUint8Array::from_iter(bytes, ctx)?;
            let obj: JsObject = u8arr.into();
            resolve_promise(JsValue::from(obj), ctx)
        }
        Decision::Eof => resolve_promise(JsValue::null(), ctx),
        Decision::Err(msg) => reject_promise(&msg, ctx),
        Decision::Wait => {
            let (p, res) = JsPromise::new_pending(ctx);
            FETCH_STATES.with(|m| {
                if let Some(st) = m.borrow_mut().get_mut(&sid) {
                    st.pull_waiter = Some((res.resolve, res.reject));
                }
            });
            Ok(JsValue::from(p))
        }
    }
}

fn n_xt_fetch_cancel(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let sid = a.first().and_then(JsValue::as_number).unwrap_or(0.0) as u64;
    let waiter = FETCH_STATES.with(|m| {
        m.borrow_mut().get_mut(&sid).and_then(|st| {
            st.cancelled = true;
            st.buffered.clear();
            st.rx = None;
            st.pull_waiter.take()
        })
    });
    if let Some((res, _rej)) = waiter {
        res.call(&JsValue::undefined(), &[JsValue::null()], ctx)?;
    }
    Ok(JsValue::undefined())
}

// ---- Main-thread pump integration ----

enum PollAct {
    FetchOk(u64, DeferredPair, FetchHead, String),
    Reject(DeferredPair, String),
    PullChunk(DeferredPair, Vec<u8>),
    PullEof(DeferredPair),
    BodyVal(DeferredPair, u8, Vec<u8>),
}

pub fn poll_streams(ctx: &mut Context) {
    let ids: Vec<u64> = FETCH_STATES.with(|m| m.borrow().keys().copied().collect());
    for sid in ids {
        let mut acts: Vec<PollAct> = Vec::new();
        FETCH_STATES.with(|m| {
            let mut map = m.borrow_mut();
            let Some(st) = map.get_mut(&sid) else { return };
            if st.rx.is_some() {
                let mut closed = false;
                loop {
                    let next = st.rx.as_ref().map(|rx| rx.try_recv());
                    match next {
                        None | Some(Err(mpsc::TryRecvError::Empty)) => break,
                        Some(Err(mpsc::TryRecvError::Disconnected)) => {
                            closed = true;
                            break;
                        }
                        Some(Ok(StreamMsg::Head(h))) => {
                            if let Some(idx) = st.fetch_log_idx {
                                host::FETCH_LOG.with(|l| {
                                    if let Some(e) = l.borrow_mut().get_mut(idx) {
                                        e.status = h.status;
                                    }
                                });
                            }
                            st.head = Some(h);
                        }
                        Some(Ok(StreamMsg::Chunk(bytes))) => {
                            st.collected.extend_from_slice(&bytes);
                            if let Some(idx) = st.fetch_log_idx {
                                let n = st.collected.len();
                                host::FETCH_LOG.with(|l| {
                                    if let Some(e) = l.borrow_mut().get_mut(idx) {
                                        e.bytes = n;
                                    }
                                });
                            }
                            st.buffered.push_back(bytes);
                        }
                        Some(Ok(StreamMsg::End)) => st.done = true,
                        Some(Ok(StreamMsg::Error(e))) => {
                            st.done = true;
                            st.error = Some(e);
                        }
                    }
                }
                if closed {
                    st.rx = None;
                }
            }

            // Resolve or reject fetch() promise.
            if st.fetch_waiter.is_some() {
                if st.head.is_none() {
                    if st.done || st.error.is_some() {
                        if let Some(w) = st.fetch_waiter.take() {
                            let msg = st
                                .error
                                .clone()
                                .unwrap_or_else(|| "fetch ended before response head".to_string());
                            acts.push(PollAct::Reject(w, msg));
                        }
                    }
                } else if let Some(w) = st.fetch_waiter.take() {
                    if let Some(h) = st.head.clone() {
                        acts.push(PollAct::FetchOk(sid, w, h, st.initial_url.clone()));
                    }
                }
            }

            // Serve one pending reader read() per poll step (ReadableStream serializes pull).
            if st.pull_waiter.is_some() {
                if let Some(bytes) = st.buffered.pop_front() {
                    if let Some(w) = st.pull_waiter.take() {
                        acts.push(PollAct::PullChunk(w, bytes));
                    }
                } else if st.cancelled {
                    if let Some(w) = st.pull_waiter.take() {
                        acts.push(PollAct::PullEof(w));
                    }
                } else if st.error.is_some() || st.done {
                    if let Some(w) = st.pull_waiter.take() {
                        if let Some(err) = st.error.clone() {
                            acts.push(PollAct::Reject(w, err));
                        } else {
                            acts.push(PollAct::PullEof(w));
                        }
                    }
                }
            }

            if st.done && !st.body_waiters.is_empty() {
                let bws = std::mem::take(&mut st.body_waiters);
                for (kind, res, rej) in bws {
                    if let Some(err) = st.error.clone() {
                        acts.push(PollAct::Reject((res, rej), err));
                    } else {
                        acts.push(PollAct::BodyVal((res, rej), kind, st.collected.clone()));
                    }
                }
            }
        });

        for act in acts {
            match act {
                PollAct::FetchOk(sid_f, (res, rej), head, initial_url) => {
                    match make_response_obj(sid_f, &head, &initial_url, ctx) {
                        Ok(resp) => {
                            let _ = res.call(&JsValue::undefined(), &[JsValue::from(resp)], ctx);
                        }
                        Err(e) => {
                            let msg = engine::js_err_text(e, ctx);
                            let ev = make_error_value(&msg, ctx);
                            let _ = rej.call(&JsValue::undefined(), &[ev], ctx);
                        }
                    }
                }
                PollAct::Reject((_res, rej), msg) => {
                    let ev = make_error_value(&msg, ctx);
                    let _ = rej.call(&JsValue::undefined(), &[ev], ctx);
                }
                PollAct::PullChunk((res, _rej), bytes) => {
                    if let Ok(u8arr) = JsUint8Array::from_iter(bytes, ctx) {
                        let obj: JsObject = u8arr.into();
                        let _ = res.call(&JsValue::undefined(), &[JsValue::from(obj)], ctx);
                    }
                }
                PollAct::PullEof((res, _rej)) => {
                    let _ = res.call(&JsValue::undefined(), &[JsValue::null()], ctx);
                }
                PollAct::BodyVal((res, rej), kind, bytes) => {
                    match body_value_for(kind, &bytes, ctx) {
                        Ok(v) => {
                            let _ = res.call(&JsValue::undefined(), &[v], ctx);
                        }
                        Err(e) => {
                            let msg = engine::js_err_text(e, ctx);
                            let ev = make_error_value(&msg, ctx);
                            let _ = rej.call(&JsValue::undefined(), &[ev], ctx);
                        }
                    }
                }
            }
        }
    }
}

pub fn register_fetch_globals(ctx: &mut Context, headers_proto: &JsObject) -> JsResult<()> {
    engine::register_class(
        ctx,
        "Headers",
        headers_proto,
        NativeFunction::from_fn_ptr(n_headers_ctor),
        0,
    )?;
    let req_proto = engine::mk_root_proto(ctx);
    engine::register_class(
        ctx,
        "Request",
        &req_proto,
        NativeFunction::from_fn_ptr(n_request_ctor),
        1,
    )?;
    engine::def_method(
        &ctx.global_object(),
        ctx,
        "fetch",
        NativeFunction::from_fn_ptr(n_fetch),
        2,
    )?;
    engine::def_method(
        &ctx.global_object(),
        ctx,
        "__xtFetchPull",
        NativeFunction::from_fn_ptr(n_xt_fetch_pull),
        1,
    )?;
    engine::def_method(
        &ctx.global_object(),
        ctx,
        "__xtFetchCancel",
        NativeFunction::from_fn_ptr(n_xt_fetch_cancel),
        1,
    )?;
    Ok(())
}
