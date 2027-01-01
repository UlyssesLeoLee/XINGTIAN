use aiweb_core::http_client::{HttpFetcher, PageFetcher};
use aiweb_core::url::Url;
use boa_engine::{Context, JsValue, Source};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::{Duration, Instant};

use crate::dom;

pub const LOOP_LIMIT: u64 = 5_000_000;
pub const REC_LIMIT: usize = 200;
pub const PRELUDE_JS: &str = include_str!("prelude.js");

#[derive(Default)]
pub struct PumpStats {
    pub job_error_count: u64,
    pub first_job_errors: Vec<String>,
    pub dyn_scripts_loaded: u64,
    pub dyn_scripts_failed: u64,
    pub dyn_bytes: u64,
    pub hydrated_at_ms: Option<u128>,
}

struct RejectionHooks;

thread_local! {
    static IN_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl boa_engine::context::HostHooks for RejectionHooks {
    fn promise_rejection_tracker(
        &self,
        promise: &boa_engine::object::JsObject<boa_engine::builtins::promise::Promise>,
        operation: boa_engine::builtins::promise::OperationType,
        context: &mut Context,
    ) {
        if operation != boa_engine::builtins::promise::OperationType::Reject { return; }
        if IN_HOOK.with(|c| c.get()) { return; }
        IN_HOOK.with(|c| c.set(true));
        let f_res = context.global_object().get(boa_engine::js_string!("__xt_attach_rejection_probe"), context);
        if let Ok(fv) = f_res {
            if let Some(fo) = fv.as_object() {
                let pv: JsValue = JsValue::from(promise.clone());
                let _ = fo.call(&JsValue::undefined(), &[pv], context);
            }
        }
        IN_HOOK.with(|c| c.set(false));
    }
}

pub fn make_context() -> Result<Context, String> {
    let mut ctx = Context::builder().host_hooks(std::rc::Rc::new(RejectionHooks)).build().map_err(|e| format!("context build failed: {}", e))?;
    let loop_lim = std::env::var("XT_BOA_LOOP_LIMIT").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(LOOP_LIMIT);
    let rec_lim = std::env::var("XT_BOA_RECURSION_LIMIT").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(REC_LIMIT);
    ctx.runtime_limits_mut().set_loop_iteration_limit(loop_lim);
    ctx.runtime_limits_mut().set_recursion_limit(rec_lim);
    dom::register_all(&mut ctx)?;
    Ok(ctx)
}

pub fn js_err_text(e: boa_engine::JsError, ctx: &mut Context) -> String {
    let disp = format!("{}", e);
    if disp.contains("object Object") || disp.starts_with("TypeError") || disp.is_empty() || disp.starts_with("Error") {
        if let Ok(v) = e.into_opaque(ctx) {
            if let Ok(s) = v.to_string(ctx) {
                let extra = s.to_std_string_escaped();
                if !extra.is_empty() && extra != disp { return format!("{} [{}]", disp, extra); }
            }
        }
    }
    disp
}

pub fn safe_eval(ctx: &mut Context, code: &str) -> Result<JsValue, String> {
    match catch_unwind(AssertUnwindSafe(|| ctx.eval(Source::from_bytes(code.as_bytes())))) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(js_err_text(e, ctx)),
        Err(p) => {
            let msg = if let Some(s) = p.downcast_ref::<&str>() { (*s).to_string() }
                else if let Some(s) = p.downcast_ref::<String>() { s.clone() }
                else { "unknown panic payload".to_string() };
            Err(format!("PANIC in JS eval: {}", msg))
        }
    }
}

pub fn eval_str(ctx: &mut Context, expr: &str) -> Result<String, String> {
    match catch_unwind(AssertUnwindSafe(|| -> Result<String, String> {
        let v = ctx.eval(Source::from_bytes(expr.as_bytes())).map_err(|e| format!("{}", e))?;
        v.to_string(ctx).map(|s| s.to_std_string_escaped()).map_err(|e| format!("to_string err: {}", e))
    })) {
        Ok(r) => r,
        Err(_) => Err("PANIC in eval_str".to_string()),
    }
}

pub fn json_from_js(ctx: &mut Context, expr: &str) -> String {
    match safe_eval(ctx, &format!("JSON.stringify((function(){{return ({});}})())", expr)) {
        Ok(v) => match v.as_string() { Some(s) => s.to_std_string_escaped(), None => "null".to_string() },
        Err(e) => format!("{{\"eval_error\":{}}}", crate::json::quote(&e)),
    }
}

pub fn pump(ctx: &mut Context, ms: u64, early_hydrate: bool, fetcher: &HttpFetcher) -> PumpStats {
    let mut st = PumpStats::default();
    let start = Instant::now();
    let budget = Duration::from_millis(ms.max(1));
    let mut iter = 0u32;
    while start.elapsed() < budget {
        iter = iter.wrapping_add(1);
        let r = catch_unwind(AssertUnwindSafe(|| ctx.run_jobs()));
        match r {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                st.job_error_count += 1;
                if st.first_job_errors.len() < 3 { st.first_job_errors.push(trunc(&format!("{}", e), 300)); }
            }
            Err(_) => {
                st.job_error_count += 1;
                if st.first_job_errors.len() < 3 { st.first_job_errors.push("PANIC in ctx.run_jobs()".to_string()); }
            }
        }
        let comb = "(globalThis.__xt_drain_due ? globalThis.__xt_drain_due() : '', globalThis.__xt_take_dynamic_scripts ? globalThis.__xt_take_dynamic_scripts() : '')";
        match safe_eval(ctx, comb) {
            Ok(v) => {
                if let Some(s) = v.as_string() {
                    let txt = s.to_std_string_escaped();
                    if !txt.is_empty() {
                        for line in txt.lines() {
                            let mut parts = line.splitn(3, '\t');
                            let id_s = parts.next().unwrap_or("");
                            let kind = parts.next().unwrap_or("external");
                            let url = parts.next().unwrap_or("");
                            if let Ok(id_num) = id_s.trim().parse::<usize>() {
                                if kind == "stylesheet" {
                                    let _ = safe_eval(ctx, &format!("globalThis.__xt_fire_script_load && globalThis.__xt_fire_script_load({});", id_num));
                                } else {
                                    load_dynamic_script(ctx, fetcher, &mut st, id_num, url);
                                }
                            }
                        }
                    }
                }
            }
            Err(e) => {
                st.job_error_count += 1;
                if st.first_job_errors.len() < 3 { st.first_job_errors.push(trunc(&e, 300)); }
            }
        }
        if early_hydrate && iter % 4 == 0 {
            let h = eval_str(ctx, "(window.__HYDRATED__ >= 1 && document.getElementById('effect-mark') && document.getElementById('effect-mark').textContent === 'effect-ran') ? '1' : '0'");
            if h.as_deref() == Ok("1") {
                let ms_so_far = start.elapsed().as_millis();
                if st.hydrated_at_ms.is_none() { st.hydrated_at_ms = Some(ms_so_far); }
            }
            if let Some(h_at) = st.hydrated_at_ms {
                // Convert relative hydration time back to Instant comparison.
                let total_allowed = budget.as_millis();
                if start.elapsed().as_millis() >= h_at + 200 || start.elapsed().as_millis() >= total_allowed {
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    st
}

fn load_dynamic_script(ctx: &mut Context, fetcher: &HttpFetcher, st: &mut PumpStats, script_id: usize, url_s: &str) {
    let res = Url::parse(url_s).map_err(|e| e).and_then(|u| fetcher.fetch(&u).map_err(|e| e));
    match res {
        Ok(resp) => {
            let code = resp.body_text();
            st.dyn_bytes += code.len() as u64;
            let _ = safe_eval(ctx, &format!("try {{ document.currentScript = globalThis.__xt_wrap_node_id ? globalThis.__xt_wrap_node_id({}) : null; }} catch(e) {{}}", script_id));
            let r = safe_eval(ctx, &code);
            let _ = safe_eval(ctx, "try { document.currentScript = null; } catch(e) {}");
            let _ = safe_eval(ctx, &format!("globalThis.__xt_fire_script_load && globalThis.__xt_fire_script_load({});", script_id));
            match r { Ok(_) => st.dyn_scripts_loaded += 1, Err(e) => { st.dyn_scripts_failed += 1; st.first_job_errors.push(format!("dyn script {} err: {}", url_s, trunc(&e, 200))); } }
        }
        Err(e) => { st.dyn_scripts_failed += 1; st.first_job_errors.push(format!("dyn fetch failed {}: {}", url_s, trunc(&e, 200))); }
    }
}

pub fn trunc(s: &str, n: usize) -> String { s.chars().take(n).collect() }

pub fn eval_bool(ctx: &mut Context, expr_bool: &str) -> bool {
    eval_str(ctx, &format!("({}) ? 'true' : 'false'", expr_bool)).map(|s| s == "true").unwrap_or(false)
}

pub fn init_prelude(ctx: &mut Context, page_url: &str) -> (bool, String) {
    let init = format!("globalThis.__xt_page_url = {};", crate::json::quote(page_url));
    if let Err(e) = safe_eval(ctx, &init) { return (false, format!("init url err: {}", e)); }
    match safe_eval(ctx, PRELUDE_JS) {
        Ok(_) => {
            let _ = safe_eval(ctx, "void document.documentElement; void document.head; void document.body;");
            (true, String::new())
        }
        Err(e) => (false, e),
    }
}
