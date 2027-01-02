//! Native Rust timer queue (`setTimeout`/`setInterval`/`clear*`/`setImmediate`/rAF/idle),
//! `queueMicrotask` via Boa Promise jobs (verified FIFO with Promise reactions),
//! and native `performance.now()`.

use boa_engine::object::builtins::{JsFunction, JsPromise};
use boa_engine::object::ObjectInitializer;
use boa_engine::prelude::*;
use boa_engine::{Context, JsError, JsNativeError, JsResult};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use crate::{engine, host};

/// Bounded timer queue quota (ADV-12): rejects new registrations once full without
/// touching any already-scheduled timer.
pub const MAX_TIMERS: usize = 10_000;

fn quota_err(what: &str) -> JsError {
    JsError::from(
        JsNativeError::error().with_message(format!("{what} quota exceeded ({MAX_TIMERS})")),
    )
}

fn make_timer_fn(
    kind: u8,
    default_delay: Option<u64>,
    is_interval: bool,
    cb_arg_offset: usize,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<u64> {
    let cb_val = args.first().cloned().unwrap_or(JsValue::undefined());
    let delay_ms = default_delay.unwrap_or_else(|| {
        let d = args
            .get(cb_arg_offset)
            .and_then(|v| v.as_number().or_else(|| v.to_number(ctx).ok()))
            .unwrap_or(0.0);
        if !d.is_finite() || d < 0.0 {
            0
        } else {
            d as u64
        }
    });
    let delay_ms = delay_ms.min(engine::MAX_TIME_MS);
    let extra_args: Vec<JsValue> = args.get(cb_arg_offset + 1..).unwrap_or(&[]).to_vec();
    host::TIMERS.with(|t| {
        if t.borrow().len() >= MAX_TIMERS {
            return Err(quota_err("timer"));
        }
        let id = host::NEXT_TIMER_ID.with(|c| {
            let id = c.get();
            c.set(id.wrapping_add(1));
            id
        });
        let interval_ms = if is_interval { delay_ms.max(1) } else { 0 };
        let entry = host::TimerEntry {
            id,
            due: Instant::now() + Duration::from_millis(delay_ms),
            interval_ms,
            cb: cb_val,
            args: extra_args,
            kind,
        };
        t.borrow_mut().push(entry);
        Ok(id)
    })
}

fn n_set_timeout(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let kind = if a
        .first()
        .and_then(JsValue::as_object)
        .is_some_and(|o| o.is_callable())
    {
        0
    } else {
        4
    };
    Ok(JsValue::from(
        make_timer_fn(kind, None, false, 1, a, ctx)? as f64
    ))
}

fn n_set_interval(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        make_timer_fn(0, None, true, 1, a, ctx)? as f64
    ))
}

fn n_clear_timer(_t: &JsValue, a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let id = a.first().and_then(JsValue::as_number).unwrap_or(-1.0);
    if id >= 0.0 {
        let tid = id as u64;
        host::TIMERS.with(|t| t.borrow_mut().retain(|e| e.id != tid));
    }
    Ok(JsValue::undefined())
}

fn n_set_immediate(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        make_timer_fn(0, Some(0), false, 1, a, ctx)? as f64
    ))
}

fn n_request_animation_frame(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        make_timer_fn(1, Some(16), false, 1, a, ctx)? as f64
    ))
}

fn n_request_idle_callback(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let mut delay = 1u64;
    if let Some(opts) = a.get(1).and_then(JsValue::as_object) {
        if let Ok(to) = opts.get(JsString::from("timeout"), ctx) {
            if let Some(ms) = to.as_number() {
                if ms > 0.0 {
                    delay = (ms as u64).min(10);
                }
            }
        }
    }
    Ok(JsValue::from(
        make_timer_fn(2, Some(delay), false, 2, a, ctx)? as f64,
    ))
}

fn n_queue_microtask(_t: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(cb_obj) = a.first().and_then(JsValue::as_object) {
        if cb_obj.is_callable() {
            if let Some(f) = JsFunction::from_object(cb_obj) {
                if let Ok(p) = JsPromise::resolve(JsValue::undefined(), ctx) {
                    let _ = p.then(Some(f), None, ctx);
                }
            }
        }
    }
    Ok(JsValue::undefined())
}

pub fn schedule_abort_timeout(_ctx: &mut Context, sig: &JsObject, ms: u64) -> JsResult<()> {
    host::TIMERS.with(|t| {
        if t.borrow().len() >= MAX_TIMERS {
            return Err(quota_err("timer"));
        }
        let entry = host::TimerEntry {
            id: host::NEXT_TIMER_ID.with(|c| {
                let id = c.get();
                c.set(id.wrapping_add(1));
                id
            }),
            due: Instant::now() + Duration::from_millis(ms.min(engine::MAX_TIME_MS)),
            interval_ms: 0,
            cb: JsValue::from(sig.clone()),
            args: Vec::new(),
            kind: 3,
        };
        t.borrow_mut().push(entry);
        Ok(())
    })
}

fn n_time_remaining(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(15.0))
}

fn n_perf_now(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let ms = host::START_INSTANT
        .with(|c| c.get())
        .map(|i| i.elapsed().as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    Ok(JsValue::from(ms))
}

fn n_perf_empty_array(_t: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let arr = boa_engine::object::builtins::JsArray::from_iter(Vec::<JsValue>::new(), ctx);
    let obj: JsObject = arr.into();
    Ok(JsValue::from(obj))
}

fn n_perf_noop(_t: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

pub fn register_timers_and_performance(ctx: &mut Context) -> JsResult<()> {
    let g = ctx.global_object();
    engine::def_method(
        &g,
        ctx,
        "setTimeout",
        NativeFunction::from_fn_ptr(n_set_timeout),
        2,
    )?;
    engine::def_method(
        &g,
        ctx,
        "setInterval",
        NativeFunction::from_fn_ptr(n_set_interval),
        2,
    )?;
    engine::def_method(
        &g,
        ctx,
        "clearTimeout",
        NativeFunction::from_fn_ptr(n_clear_timer),
        1,
    )?;
    engine::def_method(
        &g,
        ctx,
        "clearInterval",
        NativeFunction::from_fn_ptr(n_clear_timer),
        1,
    )?;
    engine::def_method(
        &g,
        ctx,
        "setImmediate",
        NativeFunction::from_fn_ptr(n_set_immediate),
        1,
    )?;
    engine::def_method(
        &g,
        ctx,
        "clearImmediate",
        NativeFunction::from_fn_ptr(n_clear_timer),
        1,
    )?;
    engine::def_method(
        &g,
        ctx,
        "requestAnimationFrame",
        NativeFunction::from_fn_ptr(n_request_animation_frame),
        1,
    )?;
    engine::def_method(
        &g,
        ctx,
        "cancelAnimationFrame",
        NativeFunction::from_fn_ptr(n_clear_timer),
        1,
    )?;
    engine::def_method(
        &g,
        ctx,
        "requestIdleCallback",
        NativeFunction::from_fn_ptr(n_request_idle_callback),
        1,
    )?;
    engine::def_method(
        &g,
        ctx,
        "cancelIdleCallback",
        NativeFunction::from_fn_ptr(n_clear_timer),
        1,
    )?;
    engine::def_method(
        &g,
        ctx,
        "queueMicrotask",
        NativeFunction::from_fn_ptr(n_queue_microtask),
        1,
    )?;

    let perf = ObjectInitializer::new(ctx).build();
    engine::def_method(
        &perf,
        ctx,
        "now",
        NativeFunction::from_fn_ptr(n_perf_now),
        0,
    )?;
    engine::def_method(
        &perf,
        ctx,
        "getEntries",
        NativeFunction::from_fn_ptr(n_perf_empty_array),
        0,
    )?;
    engine::def_method(
        &perf,
        ctx,
        "getEntriesByType",
        NativeFunction::from_fn_ptr(n_perf_empty_array),
        1,
    )?;
    engine::def_method(
        &perf,
        ctx,
        "getEntriesByName",
        NativeFunction::from_fn_ptr(n_perf_empty_array),
        2,
    )?;
    for m in [
        "mark",
        "measure",
        "clearMarks",
        "clearMeasures",
        "clearResourceTimings",
        "setResourceTimingBufferSize",
        "toJSON",
    ] {
        engine::def_method(&perf, ctx, m, NativeFunction::from_fn_ptr(n_perf_noop), 1)?;
    }
    let nav_info = ObjectInitializer::new(ctx)
        .property(
            JsString::from("type"),
            JsValue::from(0),
            boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("redirectCount"),
            JsValue::from(0),
            boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .build();
    let timing = ObjectInitializer::new(ctx)
        .property(
            JsString::from("navigationStart"),
            JsValue::from(host::now_epoch_ms()),
            boa_engine::property::Attribute::ENUMERABLE
                | boa_engine::property::Attribute::WRITABLE
                | boa_engine::property::Attribute::CONFIGURABLE,
        )
        .build();
    engine::def_val(&perf, ctx, "navigation", nav_info)?;
    engine::def_val(&perf, ctx, "timing", timing)?;
    engine::set_global(ctx, "performance", perf)?;
    Ok(())
}

pub fn drain_due_timers(ctx: &mut Context) {
    let now = Instant::now();
    let mut to_run: Vec<host::TimerEntry> = Vec::new();
    host::TIMERS.with(|t| {
        let mut list = t.borrow_mut();
        let mut due_ids: Vec<(u128, u64)> = list
            .iter()
            .filter(|e| e.due <= now)
            .map(|e| (e.due.elapsed().as_micros(), e.id))
            .collect();
        due_ids.sort_by_key(|(d, id)| (*d, *id));
        let mut executed = 0usize;
        for (_, id) in due_ids {
            if executed >= 500 {
                break;
            }
            if let Some(pos) = list.iter().position(|e| e.id == id) {
                let mut entry = list.remove(pos);
                if entry.interval_ms > 0 {
                    let interval_ms = entry.interval_ms;
                    let next_entry = host::TimerEntry {
                        id: entry.id,
                        due: Instant::now() + Duration::from_millis(interval_ms),
                        interval_ms,
                        cb: entry.cb.clone(),
                        args: entry.args.clone(),
                        kind: entry.kind,
                    };
                    list.push(next_entry);
                }
                entry.due = now;
                to_run.push(entry);
                executed += 1;
            }
        }
    });

    for entry in to_run {
        let run = catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            match entry.kind {
                0 => {
                    if let Some(o) = entry.cb.as_object().filter(|o| o.is_callable()) {
                        o.call(&JsValue::undefined(), &entry.args, ctx)
                            .map(|_| ())
                            .map_err(|e| format!("{e}"))
                    } else {
                        Ok(())
                    }
                }
                1 => {
                    if let Some(o) = entry.cb.as_object().filter(|o| o.is_callable()) {
                        o.call(
                            &JsValue::undefined(),
                            &[JsValue::from(host::now_epoch_ms())],
                            ctx,
                        )
                        .map(|_| ())
                        .map_err(|e| format!("{e}"))
                    } else {
                        Ok(())
                    }
                }
                2 => {
                    if let Some(o) = entry.cb.as_object().filter(|o| o.is_callable()) {
                        let deadline = ObjectInitializer::new(ctx)
                            .property(
                                JsString::from("didTimeout"),
                                JsValue::from(false),
                                boa_engine::property::Attribute::ENUMERABLE
                                    | boa_engine::property::Attribute::WRITABLE
                                    | boa_engine::property::Attribute::CONFIGURABLE,
                            )
                            .build();
                        engine::def_method(
                            &deadline,
                            ctx,
                            "timeRemaining",
                            NativeFunction::from_fn_ptr(n_time_remaining),
                            0,
                        )
                        .map_err(|e| format!("{e}"))?;
                        o.call(&JsValue::undefined(), &[JsValue::from(deadline)], ctx)
                            .map(|_| ())
                            .map_err(|e| format!("{e}"))
                    } else {
                        Ok(())
                    }
                }
                3 => {
                    if let Some(sig) = entry.cb.as_object() {
                        crate::events_native::do_abort_signal(&sig, None, ctx);
                    }
                    Ok(())
                }
                4 => {
                    if let Some(code) = entry.cb.as_string() {
                        crate::engine::safe_eval(ctx, &code.to_std_string_lossy()).map(|_| ())
                    } else {
                        Ok(())
                    }
                }
                _ => Ok(()),
            }
        }));
        match run {
            Ok(Ok(())) => {}
            Ok(Err(e)) => host::record_uncaught(&format!("timer: {e}")),
            Err(_) => host::record_uncaught("timer: PANIC in timer callback"),
        }
    }
}
