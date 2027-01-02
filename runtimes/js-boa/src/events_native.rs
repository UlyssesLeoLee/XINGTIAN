//! Native Rust Event / UIEvent / MouseEvent / ... classes, EventTarget listener table,
//! capture/target/bubble dispatch algorithm (matching L1 `invokeTargetListeners` /
//! `dispatchEventImpl` semantics), `on*` handler invocation, AbortController/AbortSignal,
//! and MessageChannel with macrotask delivery (flushed from the host pump loop).

use boa_engine::object::builtins::JsArray;
use boa_engine::object::ObjectInitializer;
use boa_engine::prelude::*;
use boa_engine::property::Attribute;
use boa_engine::{Context, JsError, JsResult};
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::{engine, host};

/// Bounded EventTarget listener quota (ADV-12).
pub const MAX_LISTENERS: usize = 10_000;

pub struct EvProtos {
    pub event_target: JsObject,
    pub event: JsObject,
    pub ui_event: JsObject,
    pub custom_event: JsObject,
    pub mouse_event: JsObject,
    pub keyboard_event: JsObject,
    pub input_event: JsObject,
    pub pop_state_event: JsObject,
    pub abort_signal: JsObject,
    pub message_port: JsObject,
}

pub fn target_key_of(this: &JsValue) -> u64 {
    if let Some(o) = this.as_object() {
        if let Some(id) = o.downcast_ref::<host::DomHandle>().map(|h| h.node_id) {
            return id as u64;
        }
        if let Some(k) = o
            .downcast_ref::<host::EventTargetData>()
            .map(|d| d.target_key)
        {
            return k;
        }
    }
    host::WINDOW_KEY
}

fn get_bool_prop(o: &JsObject, name: &str, ctx: &mut Context) -> bool {
    o.get(JsString::from(name), ctx)
        .ok()
        .and_then(|v| v.as_boolean())
        .unwrap_or(false)
}

fn ev_cancelable(ev: &JsObject, ctx: &mut Context) -> bool {
    if let Some(v) = ev.downcast_ref::<host::EventState>().map(|s| s.cancelable) {
        return v;
    }
    get_bool_prop(ev, "cancelable", ctx)
}

fn ev_default_prevented(ev: &JsObject, ctx: &mut Context) -> bool {
    if let Some(v) = ev
        .downcast_ref::<host::EventState>()
        .map(|s| s.default_prevented)
    {
        return v;
    }
    get_bool_prop(ev, "defaultPrevented", ctx)
}

fn ev_stop_flags(ev: &JsObject, ctx: &mut Context) -> (bool, bool) {
    if let Some(v) = ev
        .downcast_ref::<host::EventState>()
        .map(|s| (s.prop_stop, s.all_stop))
    {
        return v;
    }
    (
        get_bool_prop(ev, "_propStop", ctx),
        get_bool_prop(ev, "_allStop", ctx),
    )
}

fn ev_set_prop_stop(ev: &JsObject, ctx: &mut Context, v: bool) {
    if let Some(mut s) = ev.downcast_mut::<host::EventState>() {
        s.prop_stop = v;
        return;
    }
    let _ = ev.set(JsString::from("_propStop"), JsValue::from(v), false, ctx);
}

fn ev_set_all_stop(ev: &JsObject, ctx: &mut Context, v: bool) {
    if let Some(mut s) = ev.downcast_mut::<host::EventState>() {
        s.all_stop = v;
        if v {
            s.prop_stop = true;
        }
        return;
    }
    let _ = ev.set(JsString::from("_allStop"), JsValue::from(v), false, ctx);
    if v {
        ev_set_prop_stop(ev, ctx, true);
    }
}

fn ev_reset_flags(ev: &JsObject, ctx: &mut Context) {
    if let Some(mut s) = ev.downcast_mut::<host::EventState>() {
        s.prop_stop = false;
        s.all_stop = false;
        return;
    }
    let _ = ev.set(
        JsString::from("_propStop"),
        JsValue::from(false),
        false,
        ctx,
    );
    let _ = ev.set(JsString::from("_allStop"), JsValue::from(false), false, ctx);
}

fn ev_prevent_default_internal(ev: &JsObject, ctx: &mut Context) {
    if ev_cancelable(ev, ctx) {
        if let Some(mut s) = ev.downcast_mut::<host::EventState>() {
            s.default_prevented = true;
        } else {
            let _ = ev.set(
                JsString::from("defaultPrevented"),
                JsValue::from(true),
                false,
                ctx,
            );
        }
    }
}

fn norm_opts(opts: Option<&JsValue>, ctx: &mut Context) -> (bool, bool) {
    if let Some(v) = opts {
        if let Some(b) = v.as_boolean() {
            return (b, false);
        }
        if let Some(o) = v.as_object() {
            let capture = o
                .get(JsString::from("capture"), ctx)
                .ok()
                .and_then(|v| v.as_boolean())
                .unwrap_or(false);
            let once = o
                .get(JsString::from("once"), ctx)
                .ok()
                .and_then(|v| v.as_boolean())
                .unwrap_or(false);
            return (capture, once);
        }
    }
    (false, false)
}

fn add_listener_entry(
    target_key: u64,
    ev_type: &str,
    cb: &JsValue,
    capture: bool,
    once: bool,
) -> JsResult<()> {
    if cb.is_null() || cb.is_undefined() {
        return Ok(());
    }
    host::LISTENERS.with(|m| {
        let mut map = m.borrow_mut();
        let list = map.entry((target_key, ev_type.to_string())).or_default();
        for r in list.iter() {
            if r.capture == capture && r.cb.strict_equals(cb) {
                return Ok(());
            }
        }
        if host::LISTENER_COUNT.with(|c| c.get()) >= MAX_LISTENERS {
            return Err(JsError::from(
                boa_engine::JsNativeError::error()
                    .with_message(format!("listener quota exceeded ({MAX_LISTENERS})")),
            ));
        }
        list.push(host::ListenerEntry {
            cb: cb.clone(),
            capture,
            once,
        });
        host::LISTENER_COUNT.with(|c| c.set(c.get() + 1));
        Ok(())
    })
}

fn remove_listener_entry(target_key: u64, ev_type: &str, cb: &JsValue, capture: bool) {
    host::LISTENERS.with(|m| {
        let mut map = m.borrow_mut();
        if let Some(list) = map.get_mut(&(target_key, ev_type.to_string())) {
            let before = list.len();
            list.retain(|r| !(r.capture == capture && r.cb.strict_equals(cb)));
            let removed = before - list.len();
            if removed > 0 {
                host::LISTENER_COUNT.with(|c| c.set(c.get().saturating_sub(removed)));
            }
        }
    });
}

fn call_callable_or_handle(
    cb: &JsValue,
    this_val: &JsValue,
    ev_val: &JsValue,
    ctx: &mut Context,
) -> Result<JsValue, String> {
    let r = catch_unwind(AssertUnwindSafe(|| -> JsResult<JsValue> {
        if let Some(o) = cb.as_object().filter(|o| o.is_callable()) {
            return o.call(this_val, std::slice::from_ref(ev_val), ctx);
        }
        if let Some(o) = cb.as_object() {
            let h = o.get(JsString::from("handleEvent"), ctx)?;
            if let Some(ho) = h.as_object().filter(|ho| ho.is_callable()) {
                return ho.call(cb, std::slice::from_ref(ev_val), ctx);
            }
        }
        Ok(JsValue::undefined())
    }));
    match r {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(format!("{e}")),
        Err(_) => Err("PANIC in event listener callback".to_string()),
    }
}

fn invoke_target_listeners(
    target_key: u64,
    target_obj: &JsObject,
    ev: &JsObject,
    ev_type: &str,
    is_target: bool,
    event_phase: i32,
    ctx: &mut Context,
) {
    let list: Vec<host::ListenerEntry> = host::LISTENERS
        .with(|m| m.borrow().get(&(target_key, ev_type.to_string())).cloned())
        .unwrap_or_default();
    let ev_val = JsValue::from(ev.clone());
    let target_val = JsValue::from(target_obj.clone());
    for r in list {
        let (_, all_stop) = ev_stop_flags(ev, ctx);
        if all_stop {
            return;
        }
        if !is_target && r.capture != (event_phase == 1) {
            continue;
        }
        if r.once {
            remove_listener_entry(target_key, ev_type, &r.cb, r.capture);
        }
        if let Err(e) = call_callable_or_handle(&r.cb, &target_val, &ev_val, ctx) {
            host::record_uncaught(&format!("listener:{ev_type}: {e}"));
        }
    }
    if !ev_stop_flags(ev, ctx).1 {
        if let Ok(handler) = target_obj.get(JsString::from(format!("on{ev_type}")), ctx) {
            if let Some(ho) = handler.as_object().filter(|ho| ho.is_callable()) {
                let r = catch_unwind(AssertUnwindSafe(|| {
                    ho.call(&target_val, std::slice::from_ref(&ev_val), ctx)
                }));
                match r {
                    Ok(Ok(res)) => {
                        if res.as_boolean() == Some(false) && ev_cancelable(ev, ctx) {
                            ev_prevent_default_internal(ev, ctx);
                        }
                    }
                    Ok(Err(e)) => host::record_uncaught(&format!("on{ev_type}: {e}")),
                    Err(_) => host::record_uncaught(&format!("on{ev_type}: PANIC in on* handler")),
                }
            }
        }
    }
}

pub fn dispatch_event_impl(
    target_key: u64,
    target_obj: &JsObject,
    ev: &JsObject,
    ctx: &mut Context,
) -> JsResult<bool> {
    let ev_type = ev
        .get(JsString::from("type"), ctx)
        .ok()
        .and_then(|v| v.as_string().map(|s| s.to_std_string_lossy()))
        .unwrap_or_default();
    let bubbles = ev
        .get(JsString::from("bubbles"), ctx)
        .ok()
        .and_then(|v| v.as_boolean())
        .unwrap_or(false);
    ev_reset_flags(ev, ctx);
    let target_val = JsValue::from(target_obj.clone());
    ev.set(JsString::from("target"), target_val.clone(), false, ctx)?;
    ev.set(JsString::from("srcElement"), target_val.clone(), false, ctx)?;

    let mut up: Vec<(u64, JsObject)> = Vec::new();
    if target_key != host::WINDOW_KEY {
        if let Some(node_id) = target_obj
            .downcast_ref::<host::DomHandle>()
            .map(|h| h.node_id)
        {
            let ancestors: Vec<usize> = host::with_doc(|doc| {
                let mut chain = Vec::new();
                let mut cur = doc.parent(node_id);
                let mut steps = 0;
                while let Some(p) = cur {
                    chain.push(p);
                    steps += 1;
                    if steps > 100_000 {
                        break;
                    }
                    cur = doc.parent(p);
                }
                chain
            })
            .unwrap_or_default();
            for pid in ancestors {
                up.push((pid as u64, crate::dom_native::wrap_node(ctx, pid)));
            }
        }
        up.push((host::WINDOW_KEY, ctx.global_object()));
    }
    let path_arr = JsArray::from_iter(
        std::iter::once(target_val.clone()).chain(up.iter().map(|(_, o)| JsValue::from(o.clone()))),
        ctx,
    );
    let path_obj: JsObject = path_arr.into();
    ev.set(JsString::from("_path"), path_obj, false, ctx)?;

    // Capture phase: root (window last in `up`, so reverse `up`) -> parent.
    ev.set(JsString::from("eventPhase"), JsValue::from(1), false, ctx)?;
    for (k, obj) in up.iter().rev() {
        let (p, a) = ev_stop_flags(ev, ctx);
        if p || a {
            break;
        }
        ev.set(
            JsString::from("currentTarget"),
            JsValue::from(obj.clone()),
            false,
            ctx,
        )?;
        invoke_target_listeners(*k, obj, ev, &ev_type, false, 1, ctx);
    }
    // AT_TARGET: invoke both capture and non-capture listeners (L1 parity).
    let (p, a) = ev_stop_flags(ev, ctx);
    if !p && !a {
        ev.set(JsString::from("eventPhase"), JsValue::from(2), false, ctx)?;
        ev.set(
            JsString::from("currentTarget"),
            target_val.clone(),
            false,
            ctx,
        )?;
        invoke_target_listeners(target_key, target_obj, ev, &ev_type, true, 2, ctx);
    }
    if bubbles {
        ev.set(JsString::from("eventPhase"), JsValue::from(3), false, ctx)?;
        for (k, obj) in up.iter() {
            let (p, a) = ev_stop_flags(ev, ctx);
            if p || a {
                break;
            }
            ev.set(
                JsString::from("currentTarget"),
                JsValue::from(obj.clone()),
                false,
                ctx,
            )?;
            invoke_target_listeners(*k, obj, ev, &ev_type, false, 3, ctx);
        }
    }
    ev.set(JsString::from("eventPhase"), JsValue::from(0), false, ctx)?;
    ev.set(JsString::from("currentTarget"), JsValue::null(), false, ctx)?;
    Ok(!ev_default_prevented(ev, ctx))
}

// ---- Event prototype methods ----

fn n_prevent_default(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        ev_prevent_default_internal(&o, ctx);
    }
    Ok(JsValue::undefined())
}

fn n_stop_propagation(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        ev_set_prop_stop(&o, ctx, true);
    }
    Ok(JsValue::undefined())
}

fn n_stop_immediate(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        ev_set_all_stop(&o, ctx, true);
    }
    Ok(JsValue::undefined())
}

fn n_default_prevented_get(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(
        this.as_object()
            .map(|o| ev_default_prevented(&o, ctx))
            .unwrap_or(false),
    ))
}

fn n_composed_path(this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        if let Ok(p) = o.get(JsString::from("_path"), ctx) {
            if p.is_object() {
                return Ok(p);
            }
        }
    }
    let arr = JsArray::from_iter(Vec::<JsValue>::new(), ctx);
    let obj: JsObject = arr.into();
    Ok(JsValue::from(obj))
}

fn n_init_event(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        let ty = host::arg_str(a, 0, ctx)?;
        let bubbles = a.get(1).and_then(JsValue::as_boolean).unwrap_or(false);
        let cancelable = a.get(2).and_then(JsValue::as_boolean).unwrap_or(false);
        o.set(JsString::from("type"), host::js_str(&ty), false, ctx)?;
        o.set(
            JsString::from("bubbles"),
            JsValue::from(bubbles),
            false,
            ctx,
        )?;
        o.set(
            JsString::from("cancelable"),
            JsValue::from(cancelable),
            false,
            ctx,
        )?;
        if let Some(mut s) = o.downcast_mut::<host::EventState>() {
            s.cancelable = cancelable;
            s.default_prevented = false;
        }
    }
    Ok(JsValue::undefined())
}

fn n_init_custom_event(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    n_init_event(this, a, ctx)?;
    if let Some(o) = this.as_object() {
        let detail = a.get(3).cloned().unwrap_or(JsValue::null());
        o.set(JsString::from("detail"), detail, false, ctx)?;
    }
    Ok(JsValue::undefined())
}

// ---- EventTarget methods ----

fn n_add_event_listener(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let ty = host::arg_str(a, 0, ctx)?;
    if let Some(cb) = a.get(1) {
        let (cap, once) = norm_opts(a.get(2), ctx);
        add_listener_entry(target_key_of(this), &ty, cb, cap, once)?;
    }
    Ok(JsValue::undefined())
}

fn n_remove_event_listener(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let ty = host::arg_str(a, 0, ctx)?;
    if let Some(cb) = a.get(1) {
        let (cap, _) = norm_opts(a.get(2), ctx);
        remove_listener_entry(target_key_of(this), &ty, cb, cap);
    }
    Ok(JsValue::undefined())
}

fn n_dispatch_event(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let Some(ev_obj) = a.first().and_then(JsValue::as_object) else {
        return Err(JsError::from(
            boa_engine::JsNativeError::typ().with_message("dispatchEvent requires Event object"),
        ));
    };
    let key = target_key_of(this);
    let target = this.as_object().ok_or_else(|| {
        JsError::from(
            boa_engine::JsNativeError::typ().with_message("dispatchEvent illegal invocation"),
        )
    })?;
    let ok = dispatch_event_impl(key, &target, &ev_obj, ctx)?;
    Ok(JsValue::from(ok))
}

pub fn build_event_target_proto(ctx: &mut Context) -> JsResult<JsObject> {
    let base = ObjectInitializer::new(ctx).build();
    engine::def_method(
        &base,
        ctx,
        "addEventListener",
        NativeFunction::from_fn_ptr(n_add_event_listener),
        2,
    )?;
    engine::def_method(
        &base,
        ctx,
        "removeEventListener",
        NativeFunction::from_fn_ptr(n_remove_event_listener),
        2,
    )?;
    engine::def_method(
        &base,
        ctx,
        "dispatchEvent",
        NativeFunction::from_fn_ptr(n_dispatch_event),
        1,
    )?;
    Ok(base)
}

// ---- Event constructors ----

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Event,
    CustomEvent,
    UiEvent,
    MouseEvent,
    KeyboardEvent,
    InputEvent,
    PopStateEvent,
}

fn build_event_instance(
    ctx: &mut Context,
    kind: EventKind,
    ty: &str,
    init: Option<&JsObject>,
) -> JsResult<JsObject> {
    let protos = host::PROTOS.with(|p| p.borrow().clone()).ok_or_else(|| {
        JsError::from(boa_engine::JsNativeError::error().with_message("protos not initialized"))
    })?;
    let proto = match kind {
        EventKind::Event => protos.event.clone(),
        EventKind::CustomEvent => protos.custom_event.clone(),
        EventKind::UiEvent => protos.ui_event.clone(),
        EventKind::MouseEvent => protos.mouse_event.clone(),
        EventKind::KeyboardEvent => protos.keyboard_event.clone(),
        EventKind::InputEvent => protos.input_event.clone(),
        EventKind::PopStateEvent => protos.pop_state_event.clone(),
    };
    let get_init_bool = |name: &str, def: bool, ctx: &mut Context| -> bool {
        init.and_then(|i| i.get(JsString::from(name), ctx).ok())
            .and_then(|v| v.as_boolean())
            .unwrap_or(def)
    };
    let bubbles = init
        .and_then(|i| i.get(JsString::from("bubbles"), ctx).ok())
        .map(|v| v.to_boolean())
        .unwrap_or(false);
    let cancelable = init
        .and_then(|i| i.get(JsString::from("cancelable"), ctx).ok())
        .map(|v| v.to_boolean())
        .unwrap_or(false);
    let composed = init
        .and_then(|i| i.get(JsString::from("composed"), ctx).ok())
        .map(|v| v.to_boolean())
        .unwrap_or(false);
    let mut o = ObjectInitializer::with_native_data_and_proto(
        host::EventState {
            cancelable,
            default_prevented: false,
            prop_stop: false,
            all_stop: false,
        },
        proto,
        ctx,
    );
    o.property(
        JsString::from("type"),
        host::js_str(ty),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("bubbles"),
        JsValue::from(bubbles),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("cancelable"),
        JsValue::from(cancelable),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("composed"),
        JsValue::from(composed),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("isTrusted"),
        JsValue::from(false),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("timeStamp"),
        JsValue::from(host::now_epoch_ms()),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("target"),
        JsValue::null(),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("currentTarget"),
        JsValue::null(),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("srcElement"),
        JsValue::null(),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    o.property(
        JsString::from("eventPhase"),
        JsValue::from(0),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    );
    let obj = o.build();

    let get_prop = |name: &str, ctx: &mut Context| -> JsValue {
        init.and_then(|i| i.get(JsString::from(name), ctx).ok())
            .unwrap_or(JsValue::undefined())
    };
    match kind {
        EventKind::Event => {}
        EventKind::CustomEvent => {
            let d = get_prop("detail", ctx);
            engine::def_val(
                &obj,
                ctx,
                "detail",
                if d.is_undefined() { JsValue::null() } else { d },
            )?;
        }
        EventKind::UiEvent
        | EventKind::MouseEvent
        | EventKind::KeyboardEvent
        | EventKind::InputEvent => {
            let view = get_prop("view", ctx);
            let view_val = if view.is_undefined() {
                JsValue::from(ctx.global_object())
            } else {
                view
            };
            engine::def_val(&obj, ctx, "view", view_val)?;
            let detail = get_prop("detail", ctx);
            engine::def_val(&obj, ctx, "detail", detail.as_number().unwrap_or(0.0))?;
        }
        EventKind::PopStateEvent => {
            let s = get_prop("state", ctx);
            engine::def_val(
                &obj,
                ctx,
                "state",
                if s.is_undefined() { JsValue::null() } else { s },
            )?;
        }
    }
    if kind == EventKind::MouseEvent {
        for name in ["screenX", "screenY", "clientX", "clientY", "pageX", "pageY"] {
            let v = get_prop(name, ctx).as_number().unwrap_or(0.0);
            let v = if name == "pageX" || name == "pageY" {
                let base = name.trim_start_matches("page");
                if v == 0.0 {
                    get_prop(&format!("client{base}"), ctx)
                        .as_number()
                        .unwrap_or(0.0)
                } else {
                    v
                }
            } else {
                v
            };
            engine::def_val(&obj, ctx, name, v)?;
        }
        let v_off_x = get_prop("clientX", ctx).as_number().unwrap_or(0.0);
        engine::def_val(&obj, ctx, "offsetX", v_off_x)?;
        let v_off_y = get_prop("clientY", ctx).as_number().unwrap_or(0.0);
        engine::def_val(&obj, ctx, "offsetY", v_off_y)?;
        let v_btn = get_prop("button", ctx).as_number().unwrap_or(0.0);
        engine::def_val(&obj, ctx, "button", v_btn)?;
        let v_btns = get_prop("buttons", ctx).as_number().unwrap_or(0.0);
        engine::def_val(&obj, ctx, "buttons", v_btns)?;
        for bname in ["ctrlKey", "altKey", "shiftKey", "metaKey"] {
            let bv = get_init_bool(bname, false, ctx);
            engine::def_val(&obj, ctx, bname, bv)?;
        }
        let rt = get_prop("relatedTarget", ctx);
        engine::def_val(
            &obj,
            ctx,
            "relatedTarget",
            if rt.is_undefined() {
                JsValue::null()
            } else {
                rt
            },
        )?;
    }
    if kind == EventKind::KeyboardEvent {
        for sname in ["key", "code"] {
            let s = get_prop(sname, ctx)
                .as_string()
                .map(|s| s.to_std_string_lossy())
                .unwrap_or_default();
            engine::def_val(&obj, ctx, sname, JsString::from(s))?;
        }
        let kc = get_prop("keyCode", ctx).as_number().unwrap_or(0.0);
        engine::def_val(&obj, ctx, "keyCode", kc)?;
        let wh = get_prop("which", ctx).as_number().unwrap_or(kc);
        engine::def_val(&obj, ctx, "which", wh)?;
        let v_cc = get_prop("charCode", ctx).as_number().unwrap_or(0.0);
        engine::def_val(&obj, ctx, "charCode", v_cc)?;
        for bname in ["ctrlKey", "altKey", "shiftKey", "metaKey", "repeat"] {
            let bv = get_init_bool(bname, false, ctx);
            engine::def_val(&obj, ctx, bname, bv)?;
        }
        engine::def_val(&obj, ctx, "isComposing", false)?;
    }
    if kind == EventKind::InputEvent {
        let d = get_prop("data", ctx);
        engine::def_val(
            &obj,
            ctx,
            "data",
            if d.is_undefined() { JsValue::null() } else { d },
        )?;
        let it = get_prop("inputType", ctx)
            .as_string()
            .map(|s| s.to_std_string_lossy())
            .unwrap_or_default();
        engine::def_val(&obj, ctx, "inputType", JsString::from(it))?;
        let ic = get_init_bool("isComposing", false, ctx);
        engine::def_val(&obj, ctx, "isComposing", ic)?;
    }
    Ok(obj)
}

pub fn create_event(
    ctx: &mut Context,
    kind: EventKind,
    ty: &str,
    bubbles: bool,
    cancelable: bool,
) -> JsResult<JsObject> {
    let init = ObjectInitializer::new(ctx)
        .property(
            JsString::from("bubbles"),
            JsValue::from(bubbles),
            Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("cancelable"),
            JsValue::from(cancelable),
            Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
        )
        .build();
    build_event_instance(ctx, kind, ty, Some(&init))
}

pub fn dispatch_simple_event_on_node(
    ctx: &mut Context,
    node_id: usize,
    ty: &str,
    bubbles: bool,
    cancelable: bool,
) -> JsResult<bool> {
    let ev = create_event(ctx, EventKind::Event, ty, bubbles, cancelable)?;
    let target = crate::dom_native::wrap_node(ctx, node_id);
    dispatch_event_impl(node_id as u64, &target, &ev, ctx)
}

pub fn dispatch_simple_event_on_window(
    ctx: &mut Context,
    ty: &str,
    bubbles: bool,
) -> JsResult<bool> {
    let ev = create_event(ctx, EventKind::Event, ty, bubbles, false)?;
    let g = ctx.global_object();
    dispatch_event_impl(host::WINDOW_KEY, &g, &ev, ctx)
}

fn ctor_event_kind_fn(
    kind: EventKind,
) -> impl Fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue> {
    move |_this, a, ctx| {
        let ty = host::arg_str(a, 0, ctx)?;
        let init = a.get(1).and_then(JsValue::as_object);
        let obj = build_event_instance(ctx, kind, &ty, init.as_ref())?;
        Ok(JsValue::from(obj))
    }
}

fn n_event_ctor(t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
    ctor_event_kind_fn(EventKind::Event)(t, a, c)
}
fn n_custom_event_ctor(t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
    ctor_event_kind_fn(EventKind::CustomEvent)(t, a, c)
}
fn n_ui_event_ctor(t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
    ctor_event_kind_fn(EventKind::UiEvent)(t, a, c)
}
fn n_mouse_event_ctor(t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
    ctor_event_kind_fn(EventKind::MouseEvent)(t, a, c)
}
fn n_keyboard_event_ctor(t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
    ctor_event_kind_fn(EventKind::KeyboardEvent)(t, a, c)
}
fn n_input_event_ctor(t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
    ctor_event_kind_fn(EventKind::InputEvent)(t, a, c)
}
fn n_pop_state_event_ctor(t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
    ctor_event_kind_fn(EventKind::PopStateEvent)(t, a, c)
}

fn n_promise_rejection_event_ctor(
    _this: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let ty = host::arg_str(a, 0, ctx)?;
    let init = a.get(1).and_then(JsValue::as_object);
    let obj = build_event_instance(ctx, EventKind::Event, &ty, init.as_ref())?;
    let proto = host::PROMISE_REJECTION_PROTO.with(|pp| pp.borrow().clone());
    if let Some(proto) = proto {
        obj.set_prototype(Some(proto));
    }
    let mut get_init = |k: &str| -> JsValue {
        init.as_ref()
            .and_then(|o| o.get(JsString::from(k), ctx).ok())
            .unwrap_or(JsValue::undefined())
    };
    let promise_v = get_init("promise");
    let reason_v = get_init("reason");
    obj.define_property_or_throw(
        JsString::from("promise"),
        boa_engine::property::PropertyDescriptor::builder()
            .value(promise_v)
            .writable(true)
            .enumerable(true)
            .configurable(true)
            .build(),
        ctx,
    )?;
    obj.define_property_or_throw(
        JsString::from("reason"),
        boa_engine::property::PropertyDescriptor::builder()
            .value(reason_v)
            .writable(true)
            .enumerable(true)
            .configurable(true)
            .build(),
        ctx,
    )?;
    Ok(JsValue::from(obj))
}

fn n_event_target_ctor(_this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let proto = host::PROTOS
        .with(|p| p.borrow().as_ref().map(|ps| ps.event_target.clone()))
        .unwrap_or_else(|| ObjectInitializer::new(ctx).build());
    let obj = ObjectInitializer::with_native_data_and_proto(
        host::EventTargetData {
            target_key: host::alloc_target_key(),
        },
        proto,
        ctx,
    )
    .build();
    Ok(JsValue::from(obj))
}

// ---- AbortSignal / AbortController ----

fn n_abort_signal_aborted_get(
    this: &JsValue,
    _a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    Ok(this
        .as_object()
        .map(|o| get_bool_prop(&o, "_aborted", ctx))
        .map(JsValue::from)
        .unwrap_or(JsValue::from(false)))
}

fn n_abort_signal_throw_if_aborted(
    this: &JsValue,
    _a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        if get_bool_prop(&o, "_aborted", ctx) {
            let reason = o
                .get(JsString::from("reason"), ctx)
                .unwrap_or(JsValue::undefined());
            return Err(JsError::from_opaque(reason));
        }
    }
    Ok(JsValue::undefined())
}

pub fn do_abort_signal(sig: &JsObject, reason: Option<JsValue>, ctx: &mut Context) {
    if get_bool_prop(sig, "_aborted", ctx) {
        return;
    }
    let r = match reason.filter(|v| !v.is_undefined()) {
        Some(v) => v,
        None => match JsError::from(boa_engine::JsNativeError::error().with_message("AbortError"))
            .into_opaque(ctx)
        {
            Ok(v) => v,
            Err(_) => host::js_str("AbortError"),
        },
    };
    let _ = sig.set(JsString::from("_aborted"), JsValue::from(true), false, ctx);
    let _ = sig.set(JsString::from("reason"), r, false, ctx);
    if let Ok(ev) = create_event(ctx, EventKind::Event, "abort", false, false) {
        let sig_v: JsValue = JsValue::from(sig.clone());
        let _ = dispatch_event_impl(target_key_of(&sig_v), sig, &ev, ctx);
    }
}

fn new_abort_signal_obj(ctx: &mut Context) -> JsResult<JsObject> {
    let proto = host::PROTOS
        .with(|p| p.borrow().as_ref().map(|ps| ps.abort_signal.clone()))
        .ok_or_else(|| {
            JsError::from(boa_engine::JsNativeError::error().with_message("no abort proto"))
        })?;
    let obj = ObjectInitializer::with_native_data_and_proto(
        host::EventTargetData {
            target_key: host::alloc_target_key(),
        },
        proto,
        ctx,
    )
    .property(
        JsString::from("reason"),
        JsValue::undefined(),
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )
    .build();
    engine::def_val(&obj, ctx, "_aborted", false)?;
    Ok(obj)
}

fn n_abort_signal_ctor(_this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(new_abort_signal_obj(ctx)?))
}

fn n_abort_signal_static_abort(
    _this: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let s = new_abort_signal_obj(ctx)?;
    do_abort_signal(&s, a.first().cloned(), ctx);
    Ok(JsValue::from(s))
}

fn n_abort_signal_static_timeout(
    _this: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let s = new_abort_signal_obj(ctx)?;
    let ms = a
        .first()
        .and_then(JsValue::as_number)
        .unwrap_or(0.0)
        .max(0.0) as u64;
    let ms = ms.min(engine::MAX_TIME_MS);
    crate::timers_native::schedule_abort_timeout(ctx, &s, ms)?;
    Ok(JsValue::from(s))
}

fn n_abort_signal_static_any(
    _this: &JsValue,
    a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let s = new_abort_signal_obj(ctx)?;
    if let Some(arr_o) = a.first().and_then(JsValue::as_object) {
        if let Ok(arr) = JsArray::from_object(arr_o) {
            if let Ok(len) = arr.length(ctx) {
                for i in 0..len {
                    if let Ok(item) = arr.get(i, ctx) {
                        if let Some(so) = item.as_object() {
                            if get_bool_prop(&so, "_aborted", ctx) {
                                let r = so.get(JsString::from("reason"), ctx).ok();
                                do_abort_signal(&s, r, ctx);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(JsValue::from(s))
}

fn n_abort_controller_ctor(
    _this: &JsValue,
    _a: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let sig = new_abort_signal_obj(ctx)?;
    let obj = ObjectInitializer::new(ctx).build();
    obj.set(JsString::from("signal"), sig, false, ctx)?;
    Ok(JsValue::from(obj))
}

fn n_abort_controller_abort(this: &JsValue, a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    if let Some(o) = this.as_object() {
        if let Ok(sv) = o.get(JsString::from("signal"), ctx) {
            if let Some(sig) = sv.as_object() {
                do_abort_signal(&sig, a.first().cloned(), ctx);
            }
        }
    }
    Ok(JsValue::undefined())
}

// ---- MessageChannel ----

fn n_message_port_post_message(
    this: &JsValue,
    a: &[JsValue],
    _ctx: &mut Context,
) -> JsResult<JsValue> {
    let sender_key = target_key_of(this);
    let peer_info = host::PORT_PEERS.with(|m| m.borrow().get(&sender_key).cloned());
    if let Some((peer_key, peer_obj)) = peer_info {
        let data = a.first().cloned().unwrap_or(JsValue::undefined());
        host::PORT_QUEUE.with(|q| q.borrow_mut().push((peer_key, peer_obj, data)));
    }
    Ok(JsValue::undefined())
}

/// Macrotask delivery of queued MessagePort messages (called from `engine::run_pump_slice`,
/// never from the Promise microtask queue, matching HTML task-source semantics).
pub fn flush_port_queue(ctx: &mut Context) {
    let batch: Vec<(u64, JsObject, JsValue)> =
        host::PORT_QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
    for (peer_key, peer_obj, data) in batch {
        let Ok(ev) = create_event(ctx, EventKind::Event, "message", false, false) else {
            continue;
        };
        if let Err(e) = ev.set(JsString::from("data"), data, false, ctx) {
            host::record_uncaught(&format!("message-set-data: {e}"));
            continue;
        }
        let ports_arr = JsArray::from_iter(Vec::<JsValue>::new(), ctx);
        let ports_obj: JsObject = ports_arr.into();
        let _ = ev.set(JsString::from("ports"), ports_obj, false, ctx);
        let _ = ev.set(JsString::from("origin"), host::js_str(""), false, ctx);
        if let Err(e) = dispatch_event_impl(peer_key, &peer_obj, &ev, ctx) {
            host::record_uncaught(&format!("message-dispatch: {e}"));
        }
    }
}

fn n_message_port_start(_this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

fn n_message_port_close(this: &JsValue, _a: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    let k = target_key_of(this);
    host::PORT_PEERS.with(|m| {
        m.borrow_mut().remove(&k);
    });
    Ok(JsValue::undefined())
}

fn make_port_obj(ctx: &mut Context, proto: JsObject, key: u64) -> JsObject {
    ObjectInitializer::with_native_data_and_proto(
        host::EventTargetData { target_key: key },
        proto,
        ctx,
    )
    .property(
        JsString::from("onmessage"),
        JsValue::null(),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    )
    .property(
        JsString::from("onmessageerror"),
        JsValue::null(),
        Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
    )
    .build()
}

fn n_message_channel_ctor(_this: &JsValue, _a: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let proto = host::PROTOS
        .with(|p| p.borrow().as_ref().map(|ps| ps.message_port.clone()))
        .unwrap_or_else(|| ObjectInitializer::new(ctx).build());
    let k1 = host::alloc_target_key();
    let k2 = host::alloc_target_key();
    let p1 = make_port_obj(ctx, proto.clone(), k1);
    let p2 = make_port_obj(ctx, proto, k2);
    host::PORT_PEERS.with(|m| {
        let mut b = m.borrow_mut();
        b.insert(k1, (k2, p2.clone()));
        b.insert(k2, (k1, p1.clone()));
    });
    let ch = ObjectInitializer::new(ctx)
        .property(
            JsString::from("port1"),
            p1,
            Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
        )
        .property(
            JsString::from("port2"),
            p2,
            Attribute::WRITABLE | Attribute::ENUMERABLE | Attribute::CONFIGURABLE,
        )
        .build();
    Ok(JsValue::from(ch))
}

pub fn build_event_protos(ctx: &mut Context, et_proto: &JsObject) -> JsResult<EvProtos> {
    let event = engine::mk_plain_proto(ctx, et_proto);
    engine::def_method(
        &event,
        ctx,
        "preventDefault",
        NativeFunction::from_fn_ptr(n_prevent_default),
        0,
    )?;
    engine::def_method(
        &event,
        ctx,
        "stopPropagation",
        NativeFunction::from_fn_ptr(n_stop_propagation),
        0,
    )?;
    engine::def_method(
        &event,
        ctx,
        "stopImmediatePropagation",
        NativeFunction::from_fn_ptr(n_stop_immediate),
        0,
    )?;
    engine::def_method(
        &event,
        ctx,
        "composedPath",
        NativeFunction::from_fn_ptr(n_composed_path),
        0,
    )?;
    engine::def_method(
        &event,
        ctx,
        "initEvent",
        NativeFunction::from_fn_ptr(n_init_event),
        3,
    )?;
    engine::def_acc(
        &event,
        ctx,
        "defaultPrevented",
        NativeFunction::from_fn_ptr(n_default_prevented_get),
        None,
    )?;

    let custom_event = engine::mk_plain_proto(ctx, &event);
    engine::def_method(
        &custom_event,
        ctx,
        "initCustomEvent",
        NativeFunction::from_fn_ptr(n_init_custom_event),
        4,
    )?;
    let ui_event = engine::mk_plain_proto(ctx, &event);
    let mouse_event = engine::mk_plain_proto(ctx, &ui_event);
    let keyboard_event = engine::mk_plain_proto(ctx, &ui_event);
    let input_event = engine::mk_plain_proto(ctx, &ui_event);
    let pop_state_event = engine::mk_plain_proto(ctx, &event);

    let abort_signal = engine::mk_plain_proto(ctx, et_proto);
    engine::def_acc(
        &abort_signal,
        ctx,
        "aborted",
        NativeFunction::from_fn_ptr(n_abort_signal_aborted_get),
        None,
    )?;
    engine::def_method(
        &abort_signal,
        ctx,
        "throwIfAborted",
        NativeFunction::from_fn_ptr(n_abort_signal_throw_if_aborted),
        0,
    )?;
    engine::def_val(&abort_signal, ctx, "onabort", JsValue::null())?;

    let message_port = engine::mk_plain_proto(ctx, et_proto);
    engine::def_method(
        &message_port,
        ctx,
        "postMessage",
        NativeFunction::from_fn_ptr(n_message_port_post_message),
        1,
    )?;
    engine::def_method(
        &message_port,
        ctx,
        "start",
        NativeFunction::from_fn_ptr(n_message_port_start),
        0,
    )?;
    engine::def_method(
        &message_port,
        ctx,
        "close",
        NativeFunction::from_fn_ptr(n_message_port_close),
        0,
    )?;
    engine::def_val(&message_port, ctx, "onmessage", JsValue::null())?;
    engine::def_val(&message_port, ctx, "onmessageerror", JsValue::null())?;

    Ok(EvProtos {
        event_target: et_proto.clone(),
        event,
        ui_event,
        custom_event,
        mouse_event,
        keyboard_event,
        input_event,
        pop_state_event,
        abort_signal,
        message_port,
    })
}

pub fn register_event_globals(ctx: &mut Context, p: &EvProtos) -> JsResult<()> {
    let g = ctx.global_object();
    let ev_ctor = engine::register_class(
        ctx,
        "Event",
        &p.event,
        NativeFunction::from_fn_ptr(n_event_ctor),
        1,
    )?;
    for (k, v) in [
        ("NONE", 0),
        ("CAPTURING_PHASE", 1),
        ("AT_TARGET", 2),
        ("BUBBLING_PHASE", 3),
    ] {
        engine::def_static_val(&ev_ctor, ctx, k, v)?;
    }
    engine::register_class(
        ctx,
        "CustomEvent",
        &p.custom_event,
        NativeFunction::from_fn_ptr(n_custom_event_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "UIEvent",
        &p.ui_event,
        NativeFunction::from_fn_ptr(n_ui_event_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "MouseEvent",
        &p.mouse_event,
        NativeFunction::from_fn_ptr(n_mouse_event_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "KeyboardEvent",
        &p.keyboard_event,
        NativeFunction::from_fn_ptr(n_keyboard_event_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "InputEvent",
        &p.input_event,
        NativeFunction::from_fn_ptr(n_input_event_ctor),
        1,
    )?;
    let pre_proto = engine::mk_plain_proto(ctx, &p.event);
    pre_proto.set(JsString::from("promise"), JsValue::undefined(), false, ctx)?;
    pre_proto.set(JsString::from("reason"), JsValue::undefined(), false, ctx)?;
    host::PROMISE_REJECTION_PROTO.with(|pp| *pp.borrow_mut() = Some(pre_proto.clone()));
    engine::register_class(
        ctx,
        "PromiseRejectionEvent",
        &pre_proto,
        NativeFunction::from_fn_ptr(n_promise_rejection_event_ctor),
        2,
    )?;
    engine::register_class(
        ctx,
        "PopStateEvent",
        &p.pop_state_event,
        NativeFunction::from_fn_ptr(n_pop_state_event_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "FocusEvent",
        &p.ui_event,
        NativeFunction::from_fn_ptr(n_ui_event_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "WheelEvent",
        &p.mouse_event,
        NativeFunction::from_fn_ptr(n_mouse_event_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "PointerEvent",
        &p.mouse_event,
        NativeFunction::from_fn_ptr(n_mouse_event_ctor),
        1,
    )?;
    engine::register_class(
        ctx,
        "EventTarget",
        &p.event_target,
        NativeFunction::from_fn_ptr(n_event_target_ctor),
        0,
    )?;

    let ac_sig = engine::register_class(
        ctx,
        "AbortSignal",
        &p.abort_signal,
        NativeFunction::from_fn_ptr(n_abort_signal_ctor),
        0,
    )?;
    engine::def_method(
        &ac_sig,
        ctx,
        "abort",
        NativeFunction::from_fn_ptr(n_abort_signal_static_abort),
        1,
    )?;
    engine::def_method(
        &ac_sig,
        ctx,
        "timeout",
        NativeFunction::from_fn_ptr(n_abort_signal_static_timeout),
        1,
    )?;
    engine::def_method(
        &ac_sig,
        ctx,
        "any",
        NativeFunction::from_fn_ptr(n_abort_signal_static_any),
        1,
    )?;
    let ac_proto = engine::mk_plain_proto(ctx, &p.event_target);
    engine::register_class(
        ctx,
        "AbortController",
        &ac_proto,
        NativeFunction::from_fn_ptr(n_abort_controller_ctor),
        0,
    )?;
    engine::def_method(
        &ac_proto,
        ctx,
        "abort",
        NativeFunction::from_fn_ptr(n_abort_controller_abort),
        1,
    )?;
    let mc_proto = ObjectInitializer::new(ctx).build();
    engine::register_class(
        ctx,
        "MessageChannel",
        &mc_proto,
        NativeFunction::from_fn_ptr(n_message_channel_ctor),
        0,
    )?;

    // Window-level EventTarget methods on globalThis (L1 parity).
    engine::def_method(
        &g,
        ctx,
        "addEventListener",
        NativeFunction::from_fn_ptr(n_add_event_listener),
        2,
    )?;
    engine::def_method(
        &g,
        ctx,
        "removeEventListener",
        NativeFunction::from_fn_ptr(n_remove_event_listener),
        2,
    )?;
    engine::def_method(
        &g,
        ctx,
        "dispatchEvent",
        NativeFunction::from_fn_ptr(n_dispatch_event),
        1,
    )?;
    Ok(())
}
