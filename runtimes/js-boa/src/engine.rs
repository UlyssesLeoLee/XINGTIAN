//! Boa `Context` construction, property/method definition helpers, safe eval/job execution,
//! pure-Rust promise rejection tracking hook, and the host pump event loop.

use aiweb_core::js_runtime::bootstrap_source;
use boa_engine::builtins::promise::{OperationType, Promise};
use boa_engine::context::HostHooks;
use boa_engine::object::builtins::{JsFunction, JsPromise};
use boa_engine::object::{FunctionObjectBuilder, ObjectInitializer};
use boa_engine::prelude::*;
use boa_engine::property::PropertyDescriptor;
use boa_engine::{Context, JsResult};
use std::cell::Cell;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::{dom_native, events_native, fetch_native, host, timers_native};

pub const LOOP_LIMIT: u64 = 5_000_000;
pub const REC_LIMIT: usize = 200;
/// Maximum pump / RPC time budget in milliseconds (ADV-12).
pub const MAX_TIME_MS: u64 = 60_000;

pub const STREAMS_JS: &str = include_str!("streams.js");
pub const BOOTSTRAP_JS: &str = include_str!("bootstrap.js");

/// SHA-256 hex of the runtime's own JS glue files combined (`streams.js` + `\0` + `bootstrap.js`).
pub fn js_glue_sha256() -> String {
    let mut data = Vec::with_capacity(STREAMS_JS.len() + BOOTSTRAP_JS.len() + 1);
    data.extend_from_slice(STREAMS_JS.as_bytes());
    data.push(0);
    data.extend_from_slice(BOOTSTRAP_JS.as_bytes());
    aiweb_core::js_runtime::sha256_hex(&data)
}

pub fn def_method(
    target: &JsObject,
    ctx: &mut Context,
    name: &str,
    nf: NativeFunction,
    len: usize,
) -> JsResult<()> {
    let f = FunctionObjectBuilder::new(ctx.realm(), nf)
        .name(JsString::from(name))
        .length(len)
        .constructor(false)
        .build();
    target.define_property_or_throw(
        JsString::from(name),
        PropertyDescriptor::builder()
            .value(f)
            .writable(true)
            .enumerable(false)
            .configurable(true)
            .build(),
        ctx,
    )?;
    Ok(())
}

pub fn make_getter(ctx: &mut Context, name: &str, nf: NativeFunction) -> JsFunction {
    FunctionObjectBuilder::new(ctx.realm(), nf)
        .name(JsString::from(format!("get {name}")))
        .length(0)
        .constructor(false)
        .build()
}

pub fn make_setter(ctx: &mut Context, name: &str, nf: NativeFunction) -> JsFunction {
    FunctionObjectBuilder::new(ctx.realm(), nf)
        .name(JsString::from(format!("set {name}")))
        .length(1)
        .constructor(false)
        .build()
}

pub fn def_acc(
    target: &JsObject,
    ctx: &mut Context,
    name: &str,
    get: NativeFunction,
    set: Option<NativeFunction>,
) -> JsResult<()> {
    let gf = make_getter(ctx, name, get);
    let sf = set.map(|nf| make_setter(ctx, name, nf));
    target.define_property_or_throw(
        JsString::from(name),
        PropertyDescriptor::builder()
            .maybe_get(Some(gf))
            .maybe_set(sf)
            .enumerable(true)
            .configurable(true)
            .build(),
        ctx,
    )?;
    Ok(())
}

pub fn def_val(
    target: &JsObject,
    ctx: &mut Context,
    name: &str,
    value: impl Into<JsValue>,
) -> JsResult<()> {
    target.define_property_or_throw(
        JsString::from(name),
        PropertyDescriptor::builder()
            .value(value)
            .writable(true)
            .enumerable(true)
            .configurable(true)
            .build(),
        ctx,
    )?;
    Ok(())
}

pub fn def_static_val(
    target: &JsObject,
    ctx: &mut Context,
    name: &str,
    value: impl Into<JsValue>,
) -> JsResult<()> {
    target.define_property_or_throw(
        JsString::from(name),
        PropertyDescriptor::builder()
            .value(value)
            .writable(false)
            .enumerable(false)
            .configurable(true)
            .build(),
        ctx,
    )?;
    Ok(())
}

pub fn mk_plain_proto(ctx: &mut Context, parent: &JsObject) -> JsObject {
    let p = ObjectInitializer::new(ctx).build();
    p.set_prototype(Some(parent.clone()));
    p
}

pub fn mk_root_proto(ctx: &mut Context) -> JsObject {
    ObjectInitializer::new(ctx).build()
}

/// Registers a global class-like constructor bound to `proto` and returns the `JsFunction`.
pub fn register_class(
    ctx: &mut Context,
    name: &str,
    proto: &JsObject,
    nf: NativeFunction,
    len: usize,
) -> JsResult<JsFunction> {
    let ctor = FunctionObjectBuilder::new(ctx.realm(), nf)
        .name(JsString::from(name))
        .length(len)
        .constructor(true)
        .build();
    ctor.define_property_or_throw(
        JsString::from("prototype"),
        PropertyDescriptor::builder()
            .value(proto.clone())
            .writable(false)
            .enumerable(false)
            .configurable(false)
            .build(),
        ctx,
    )?;
    proto.define_property_or_throw(
        JsString::from("constructor"),
        PropertyDescriptor::builder()
            .value(ctor.clone())
            .writable(true)
            .enumerable(false)
            .configurable(true)
            .build(),
        ctx,
    )?;
    ctx.global_object()
        .set(JsString::from(name), ctor.clone(), false, ctx)?;
    Ok(ctor)
}

pub fn set_global(ctx: &mut Context, name: &str, value: impl Into<JsValue>) -> JsResult<()> {
    ctx.global_object()
        .set(JsString::from(name), value.into(), false, ctx)?;
    Ok(())
}

thread_local! {
    static IN_REJECTION_HOOK: Cell<bool> = const { Cell::new(false) };
}

/// Pure-Rust rejection handler attached to rejected promises: records the reason into
/// `PROMISE_REJECTIONS` without any JS bootstrap probe function.
fn native_record_rejection(
    _this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    if let Some(reason) = args.first() {
        let text = host::format_js_value(reason, ctx);
        host::PROMISE_REJECTIONS.with(|v| {
            let mut b = v.borrow_mut();
            if b.len() < 100 {
                b.push(host::trunc(&text, 700));
            }
        });
    }
    Ok(JsValue::undefined())
}

struct RejectionHooks;

impl HostHooks for RejectionHooks {
    fn promise_rejection_tracker(
        &self,
        promise: &JsObject<Promise>,
        operation: OperationType,
        context: &mut Context,
    ) {
        if operation != OperationType::Reject {
            return;
        }
        if IN_REJECTION_HOOK.with(Cell::get) {
            return;
        }
        let obj: JsObject = promise.clone().upcast();
        let already = host::REJECTED_PROMISES.with(|list| {
            list.borrow().iter().any(|seen| {
                JsValue::strict_equals(&JsValue::from(seen.clone()), &JsValue::from(obj.clone()))
            })
        });
        if already {
            return;
        }
        IN_REJECTION_HOOK.with(|c| c.set(true));
        host::REJECTED_PROMISES.with(|list| {
            let mut b = list.borrow_mut();
            if b.len() < 500 {
                b.push(obj.clone());
            }
        });
        if let Ok(promise_obj) = JsPromise::from_object(obj) {
            let on_rej = FunctionObjectBuilder::new(
                context.realm(),
                NativeFunction::from_fn_ptr(native_record_rejection),
            )
            .name(JsString::from("xtNativeOnRejected"))
            .length(1)
            .constructor(false)
            .build();
            let _ = promise_obj.then(None, Some(on_rej), context);
        }
        IN_REJECTION_HOOK.with(|c| c.set(false));
    }
}

/// Bounded microtask executor: drains Promise/Generic jobs in FIFO order up to a budget
/// so runaway microtask chains cannot block the host thread forever. Unlike Boa's
/// `SimpleJobExecutor`, it never blocks `run_jobs` on `NativeAsyncJob` futures that may
/// never resolve (e.g. module loader futures for unsupported native `import()`).
#[derive(Default)]
pub struct XtJobExecutor {
    promise_jobs: std::cell::RefCell<std::collections::VecDeque<boa_engine::job::PromiseJob>>,
    generic_jobs: std::cell::RefCell<std::collections::VecDeque<boa_engine::job::GenericJob>>,
}

const MAX_JOBS_PER_RUN: usize = 50_000;

impl boa_engine::job::JobExecutor for XtJobExecutor {
    fn enqueue_job(self: Rc<Self>, job: boa_engine::job::Job, context: &mut Context) {
        match job {
            boa_engine::job::Job::PromiseJob(p) => self.promise_jobs.borrow_mut().push_back(p),
            boa_engine::job::Job::GenericJob(g) => self.generic_jobs.borrow_mut().push_back(g),
            boa_engine::job::Job::AsyncJob(a) => {
                if std::env::var_os("XT_RUNTIME_TRACE").is_some() {
                    host::trace("enqueue NativeAsyncJob (poll bounded)");
                }
                let cell = std::cell::RefCell::new(&mut *context);
                let mut fut = a.call(&cell);
                for _ in 0..8 {
                    let mut tctx = std::task::Context::from_waker(std::task::Waker::noop());
                    match std::pin::Pin::new(&mut fut).poll(&mut tctx) {
                        std::task::Poll::Ready(_) => break,
                        std::task::Poll::Pending => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn run_jobs(self: Rc<Self>, context: &mut Context) -> JsResult<()> {
        let mut ran = 0usize;
        while ran < MAX_JOBS_PER_RUN {
            let pj = self.promise_jobs.borrow_mut().pop_front();
            if let Some(job) = pj {
                job.call(context)?;
                ran += 1;
                continue;
            }
            let gj = self.generic_jobs.borrow_mut().pop_front();
            if let Some(job) = gj {
                job.call(context)?;
                ran += 1;
                continue;
            }
            break;
        }
        if std::env::var_os("XT_RUNTIME_TRACE").is_some() {
            let left = self.promise_jobs.borrow().len() + self.generic_jobs.borrow().len();
            host::trace(&format!("XtJobExecutor ran={ran} remaining={left}"));
        }
        if ran >= MAX_JOBS_PER_RUN {
            host::push_diag("microtask budget reached in single drain slice".to_string());
        }
        Ok(())
    }
}

pub fn make_context() -> Result<Context, String> {
    let mut ctx = Context::builder()
        .host_hooks(Rc::new(RejectionHooks))
        .job_executor(Rc::new(XtJobExecutor::default()))
        .build()
        .map_err(|e| format!("context build failed: {e}"))?;
    ctx.runtime_limits_mut()
        .set_loop_iteration_limit(LOOP_LIMIT);
    ctx.runtime_limits_mut().set_recursion_limit(REC_LIMIT);
    Ok(ctx)
}

pub fn js_err_text(e: boa_engine::JsError, ctx: &mut Context) -> String {
    let disp = format!("{e}");
    if disp.contains("object Object")
        || disp.starts_with("TypeError")
        || disp.is_empty()
        || disp.starts_with("Error")
    {
        if let Ok(v) = e.into_opaque(ctx) {
            if let Ok(s) = v.to_string(ctx) {
                let extra = s.to_std_string_lossy();
                if !extra.is_empty() && extra != disp {
                    return format!("{disp} [{extra}]");
                }
            }
        }
    }
    disp
}

pub fn safe_eval(ctx: &mut Context, code: &str) -> Result<JsValue, String> {
    match catch_unwind(AssertUnwindSafe(|| {
        ctx.eval(boa_parser::Source::from_bytes(code.as_bytes()))
    })) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(js_err_text(e, ctx)),
        Err(p) => {
            let msg = if let Some(s) = p.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = p.downcast_ref::<String>() {
                s.clone()
            } else {
                "unknown panic payload".to_string()
            };
            Err(format!("PANIC in JS eval: {msg}"))
        }
    }
}

pub fn safe_run_jobs(ctx: &mut Context) -> Result<(), String> {
    match catch_unwind(AssertUnwindSafe(|| ctx.run_jobs())) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(js_err_text(e, ctx)),
        Err(_) => Err("PANIC in ctx.run_jobs()".to_string()),
    }
}

pub fn json_stringify_value(ctx: &mut Context, v: &JsValue) -> Result<String, String> {
    let json_obj = ctx
        .global_object()
        .get(JsString::from("JSON"), ctx)
        .map_err(|e| format!("{e}"))?;
    let json_o = json_obj
        .as_object()
        .ok_or_else(|| "JSON missing".to_string())?;
    let stringify = json_o
        .get(JsString::from("stringify"), ctx)
        .map_err(|e| format!("{e}"))?;
    let Some(sfn) = stringify.as_object() else {
        return Err("JSON.stringify missing".to_string());
    };
    let res = sfn
        .call(&json_obj, std::slice::from_ref(v), ctx)
        .map_err(|e| js_err_text(e, ctx))?;
    Ok(res
        .as_string()
        .map(|s| s.to_std_string_lossy())
        .unwrap_or_else(|| "null".to_string()))
}

/// Evaluates aiweb-core's embedded `sitecustomize` bootstrap + our tiny JS glue files
/// (`streams.js`, then `bootstrap.js`) and calls the glue init hook.
pub fn load_js_glue(ctx: &mut Context, page_url: &str) -> Result<(), String> {
    safe_eval(ctx, bootstrap_source()).map_err(|e| format!("sitecustomize failed: {e}"))?;
    safe_eval(ctx, STREAMS_JS).map_err(|e| format!("streams.js failed: {e}"))?;
    safe_eval(ctx, BOOTSTRAP_JS).map_err(|e| format!("bootstrap.js failed: {e}"))?;
    safe_eval(
        ctx,
        &format!(
            "globalThis.__xtGlueInit({});",
            aiweb_core::json::quote_str(page_url)
        ),
    )
    .map_err(|e| format!("__xtGlueInit failed: {e}"))?;
    Ok(())
}

#[derive(Default, Clone)]
pub struct PumpStats {
    pub hydrated_at_ms: Option<u128>,
    pub elapsed_ms: u64,
}

fn is_hydrated_ctx(ctx: &mut Context) -> bool {
    let flag_ok = ctx
        .global_object()
        .get(JsString::from("__HYDRATED__"), ctx)
        .ok()
        .and_then(|v| v.as_number())
        .map(|n| n >= 1.0)
        .unwrap_or(false);
    if !flag_ok {
        return false;
    }
    host::with_doc(|doc| {
        doc.find_by_id("effect-mark")
            .map(|id| doc.text_content(id) == "effect-ran")
            .unwrap_or(false)
    })
    .unwrap_or(false)
}

pub fn selector_has_nonempty_match(sel: &str) -> bool {
    if sel.trim().is_empty() {
        return false;
    }
    host::with_doc(|doc| {
        crate::selector::query_all(doc, doc.root, sel, false)
            .into_iter()
            .next()
            .map(|id| !doc.text_content(id).is_empty())
            .unwrap_or(false)
    })
    .unwrap_or(false)
}

/// Loads one external dynamic script synchronously (L1 semantics): push currentScript stack,
/// eval with panic/exception guard, pop stack unconditionally, fire `load` event.
pub fn load_dynamic_script(ctx: &mut Context, script_id: usize, url_s: &str) -> bool {
    let res = host::PAGE_FETCHER.with(|f| {
        aiweb_core::url::Url::parse(url_s)
            .map_err(|e| e.to_string())
            .and_then(|u| {
                aiweb_core::http_client::PageFetcher::fetch(f, &u).map_err(|e| e.to_string())
            })
    });
    match res {
        Ok(resp) => {
            let code = resp.body_text();
            host::DYN_BYTES.with(|c| c.set(c.get().saturating_add(code.len() as u64)));
            host::CURRENT_SCRIPT.with(|s| s.borrow_mut().push(script_id));
            let r = safe_eval(ctx, &code);
            host::CURRENT_SCRIPT.with(|s| {
                s.borrow_mut().pop();
            });
            let _ =
                events_native::dispatch_simple_event_on_node(ctx, script_id, "load", false, false);
            if let Err(e) = r {
                host::DYN_FAILED.with(|c| c.set(c.get().saturating_add(1)));
                host::push_diag(format!("dyn script {url_s} err: {}", host::trunc(&e, 200)));
                return false;
            }
            host::DYN_LOADED.with(|c| c.set(c.get().saturating_add(1)));
            true
        }
        Err(e) => {
            host::DYN_FAILED.with(|c| c.set(c.get().saturating_add(1)));
            host::push_diag(format!(
                "dyn fetch failed {url_s}: {}",
                host::trunc(&e, 200)
            ));
            false
        }
    }
}

fn run_pump_slice(ctx: &mut Context) {
    timers_native::drain_due_timers(ctx);
    events_native::flush_port_queue(ctx);
    fetch_native::poll_streams(ctx);
    // Drain dynamic scripts/stylesheets queued by DOM insertion.
    let pending: Vec<host::DynItem> =
        host::PENDING_DYN.with(|q| std::mem::take(&mut *q.borrow_mut()));
    if !pending.is_empty() {
        let ids: Vec<usize> = pending.iter().map(|d| d.node_id).collect();
        host::QUEUED_DYN.with(|q| {
            let mut b = q.borrow_mut();
            for id in ids {
                b.remove(&id);
            }
        });
        for item in pending {
            if item.kind == "stylesheet" {
                let _ = events_native::dispatch_simple_event_on_node(
                    ctx,
                    item.node_id,
                    "load",
                    false,
                    false,
                );
            } else {
                load_dynamic_script(ctx, item.node_id, &item.url);
            }
        }
    }
    if let Err(e) = safe_run_jobs(ctx) {
        host::JOB_ERRORS.with(|c| c.set(c.get().saturating_add(1)));
        host::push_diag(format!("run_jobs error: {}", host::trunc(&e, 240)));
    }
}

/// Pumps the event loop for up to `ms` milliseconds.
/// - `early_hydrate`: records `hydrated_at_ms` (pump-relative) once hydration condition holds,
///   then pumps an extra 200ms settle window (capped at `ms`) and returns early (L1口径).
/// - `wait_selector`: if non-empty, early-stops once the selector matches an element with
///   non-empty `textContent`, then pumps an extra 80ms settle window before returning.
pub fn pump(
    ctx: &mut Context,
    ms: u64,
    early_hydrate: bool,
    wait_selector: Option<&str>,
) -> PumpStats {
    let mut out = PumpStats::default();
    let start = Instant::now();
    let budget_ms = ms.clamp(1, MAX_TIME_MS);
    let budget = Duration::from_millis(budget_ms);
    let mut iter = 0u32;
    let mut settle_deadline: Option<Duration> = None;
    while start.elapsed() < budget {
        iter = iter.wrapping_add(1);
        run_pump_slice(ctx);
        if settle_deadline.is_some() {
            if let Some(sd) = settle_deadline {
                if start.elapsed() >= sd {
                    break;
                }
            }
        } else if early_hydrate && iter.is_multiple_of(4) && is_hydrated_ctx(ctx) {
            let h_ms = start.elapsed().as_millis();
            out.hydrated_at_ms = Some(h_ms);
            settle_deadline = Some(Duration::from_millis((h_ms as u64).saturating_add(200)));
        } else if let Some(sel) = wait_selector.filter(|s| !s.is_empty()) {
            if selector_has_nonempty_match(sel) {
                settle_deadline = Some(start.elapsed() + Duration::from_millis(80));
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    out.elapsed_ms = start.elapsed().as_millis() as u64;
    out
}

/// Used by DOM glue init to touch `document.documentElement`, `head`, `body` (L1 parity).
pub fn touch_special_elements(ctx: &mut Context) {
    let _ = dom_native::ensure_special(ctx, "html");
    let _ = dom_native::ensure_special(ctx, "head");
    let _ = dom_native::ensure_special(ctx, "body");
}
