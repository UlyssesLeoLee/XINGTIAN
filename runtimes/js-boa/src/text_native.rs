//! Native Rust `TextEncoder` / `TextDecoder` (UTF-8), `btoa`/`atob` base64 and `structuredClone`.

use boa_engine::object::builtins::{JsArrayBuffer, JsUint8Array};
use boa_engine::object::ObjectInitializer;
use boa_engine::prelude::*;
use boa_engine::{Context, JsResult};
use std::cell::Cell;

use crate::{engine, host};

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

thread_local! {
    static BLOB_URL_SEQ: Cell<u64> = const { Cell::new(1) };
}

fn n_text_encoder_ctor(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let proto = host::PROTOS
        .with(|p| p.borrow().as_ref().map(|ps| ps.text_encoder.clone()))
        .unwrap_or_else(|| ObjectInitializer::new(ctx).build());
    let obj = ObjectInitializer::new(ctx).build();
    obj.set_prototype(Some(proto));
    engine::def_val(&obj, ctx, "encoding", JsString::from("utf-8"))?;
    Ok(JsValue::from(obj))
}

fn utf8_bytes_of(val: &JsValue, ctx: &mut Context) -> JsResult<Vec<u8>> {
    let s = val.to_string(ctx)?;
    Ok(s.to_std_string_lossy().into_bytes())
}

fn n_text_encoder_encode(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let val = a.first().cloned().unwrap_or(JsValue::undefined());
    let bytes = utf8_bytes_of(&val, ctx)?;
    let u8arr = JsUint8Array::from_iter(bytes, ctx)?;
    let u8_obj: JsObject = u8arr.into();
    Ok(JsValue::from(u8_obj))
}

fn n_text_encoder_encode_into(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let src = a.first().cloned().unwrap_or(JsValue::undefined());
    let read_len = src.to_string(ctx)?.len() as f64;
    let bytes = utf8_bytes_of(&src, ctx)?;
    let mut written = 0usize;
    if let Some(dest) = a.get(1).and_then(JsValue::as_object) {
        if let Ok(dest_u8) = JsUint8Array::from_object(dest.clone()) {
            let cap = dest_u8.to_vec(ctx).map(|v| v.len()).unwrap_or(0);
            let n = bytes.len().min(cap);
            for (i, b) in bytes.iter().take(n).enumerate() {
                dest.set(i, JsValue::from(*b), false, ctx)?;
            }
            written = n;
        }
    }
    let res = ObjectInitializer::new(ctx)
        .property(
            JsString::from("read"),
            JsValue::from(read_len),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("written"),
            JsValue::from(written as f64),
            boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .build();
    Ok(JsValue::from(res))
}

fn extract_bytes(buf: &JsObject, ctx: &mut Context) -> Vec<u8> {
    if let Ok(ab) = JsArrayBuffer::from_object(buf.clone()) {
        if let Some(v) = ab.to_vec() {
            return v;
        }
    }
    if let Ok(u8a) = JsUint8Array::from_object(buf.clone()) {
        if let Ok(v) = u8a.to_vec(ctx) {
            return v;
        }
    }
    // DataView or other TypedArray views: slice underlying ArrayBuffer by offset/length.
    if let Ok(bv) = buf.get(JsString::from("buffer"), ctx) {
        if let Some(bo) = bv.as_object() {
            if let Ok(ab) = JsArrayBuffer::from_object(bo) {
                if let Some(full) = ab.to_vec() {
                    let off = buf
                        .get(JsString::from("byteOffset"), ctx)
                        .ok()
                        .and_then(|v| v.as_number())
                        .unwrap_or(0.0) as usize;
                    let len = buf
                        .get(JsString::from("byteLength"), ctx)
                        .ok()
                        .and_then(|v| v.as_number())
                        .unwrap_or(full.len() as f64) as usize;
                    let start = off.min(full.len());
                    let end = (off + len).min(full.len());
                    return full[start..end].to_vec();
                }
            }
        }
    }
    Vec::new()
}

fn n_text_decoder_ctor(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let proto = host::PROTOS
        .with(|p| p.borrow().as_ref().map(|ps| ps.text_decoder.clone()))
        .unwrap_or_else(|| ObjectInitializer::new(ctx).build());
    let obj = ObjectInitializer::new(ctx).build();
    obj.set_prototype(Some(proto));
    let label = a
        .first()
        .filter(|v| !v.is_undefined() && !v.is_null())
        .map(|v| v.to_string(ctx).map(|s| s.to_std_string_lossy()))
        .transpose()?
        .unwrap_or_else(|| "utf-8".to_string());
    engine::def_val(&obj, ctx, "encoding", JsString::from(label))?;
    Ok(JsValue::from(obj))
}

fn n_text_decoder_decode(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(buf) = a.first().and_then(JsValue::as_object) else {
        return Ok(host::js_str(""));
    };
    let bytes = extract_bytes(&buf, ctx);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok(host::js_str(&text))
}

fn b64_encode_bytes(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(B64[(b0 >> 2) as usize] as char);
        out.push(B64[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64[(b2 & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_decode_str(s: &str) -> Vec<u8> {
    let clean: Vec<u8> = s
        .bytes()
        .filter(|b| B64.contains(b) || *b == b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() / 4 * 3 + 3);
    for chunk in clean.chunks(4) {
        let a = B64.iter().position(|&x| x == chunk[0]).unwrap_or(0);
        let b = if chunk.len() > 1 {
            B64.iter().position(|&x| x == chunk[1]).unwrap_or(0)
        } else {
            0
        };
        out.push(((a << 2) | (b >> 4)) as u8);
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = B64.iter().position(|&x| x == chunk[2]).unwrap_or(0);
            out.push((((b & 15) << 4) | (c >> 2)) as u8);
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = B64.iter().position(|&x| x == chunk[3]).unwrap_or(0);
                out.push((((c & 3) << 6) | d) as u8);
            }
        }
    }
    out
}

fn n_btoa(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = a.first().map(|v| v.to_string(ctx)).transpose()?;
    let units: Vec<u16> = match s {
        Some(s) => s.to_vec(),
        None => Vec::new(),
    };
    let bytes: Vec<u8> = units.into_iter().map(|u| u as u8).collect();
    Ok(host::js_str(&b64_encode_bytes(&bytes)))
}

fn n_atob(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let s = host::arg_str(a, 0, ctx)?;
    let bytes = b64_decode_str(&s);
    let text: String = bytes.into_iter().map(|b| b as char).collect();
    Ok(host::js_str(&text))
}

fn n_structured_clone(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let v = a.first().cloned().unwrap_or(JsValue::undefined());
    if v.is_undefined() {
        return Ok(v);
    }
    let g = ctx.global_object();
    let json_v = g.get(JsString::from("JSON"), ctx)?;
    let Some(json_o) = json_v.as_object() else {
        return Ok(v);
    };
    let stringify = json_o.get(JsString::from("stringify"), ctx)?;
    let parse = json_o.get(JsString::from("parse"), ctx)?;
    let (Some(sf), Some(pf)) = (stringify.as_object(), parse.as_object()) else {
        return Ok(v);
    };
    let s = sf.call(&json_v, std::slice::from_ref(&v), ctx)?;
    pf.call(&json_v, &[s], ctx)
}

pub fn register_text_and_base64(ctx: &mut Context) -> JsResult<()> {
    let te_proto = engine::mk_root_proto(ctx);
    engine::def_method(
        &te_proto,
        ctx,
        "encode",
        NativeFunction::from_fn_ptr(n_text_encoder_encode),
        1,
    )?;
    engine::def_method(
        &te_proto,
        ctx,
        "encodeInto",
        NativeFunction::from_fn_ptr(n_text_encoder_encode_into),
        2,
    )?;

    let td_proto = engine::mk_root_proto(ctx);
    engine::def_method(
        &td_proto,
        ctx,
        "decode",
        NativeFunction::from_fn_ptr(n_text_decoder_decode),
        1,
    )?;

    // Store text protos in a side thread-local via PROTOS patch after full ProtoSet assembly:
    // Here register constructors with global prototype objects, then build Text proto refs.
    let te_ctor = engine::register_class(
        ctx,
        "TextEncoder",
        &te_proto,
        NativeFunction::from_fn_ptr(n_text_encoder_ctor),
        0,
    )?;
    let td_ctor = engine::register_class(
        ctx,
        "TextDecoder",
        &td_proto,
        NativeFunction::from_fn_ptr(n_text_decoder_ctor),
        0,
    )?;
    TEXT_PROTOS.with(|tp| {
        *tp.borrow_mut() = Some((te_proto, td_proto));
    });
    let _ = (te_ctor, td_ctor);

    let g = ctx.global_object();
    engine::def_method(&g, ctx, "btoa", NativeFunction::from_fn_ptr(n_btoa), 1)?;
    engine::def_method(&g, ctx, "atob", NativeFunction::from_fn_ptr(n_atob), 1)?;
    engine::def_method(
        &g,
        ctx,
        "structuredClone",
        NativeFunction::from_fn_ptr(n_structured_clone),
        1,
    )?;
    Ok(())
}

thread_local! {
    static TEXT_PROTOS: std::cell::RefCell<Option<(JsObject, JsObject)>> = const { std::cell::RefCell::new(None) };
}

pub fn text_protos() -> Option<(JsObject, JsObject)> {
    TEXT_PROTOS.with(|tp| tp.borrow().clone())
}

pub fn clear_text_locals() {
    TEXT_PROTOS.with(|tp| *tp.borrow_mut() = None);
}

pub fn alloc_blob_url() -> String {
    BLOB_URL_SEQ.with(|c| {
        let n = c.get();
        c.set(n.saturating_add(1));
        format!("blob:xt-{n}")
    })
}
