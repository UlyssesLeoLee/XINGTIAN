use boa_engine::property::Attribute;
use boa_engine::job::{GenericJob, Job, PromiseJob};
use boa_engine::{js_string, Context, JsError, JsNativeError, JsResult, JsValue, NativeFunction, Source};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Default, Debug, Clone, Copy)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_usage: usize,
}

#[link(name = "psapi")]
unsafe extern "system" {
    fn GetProcessMemoryInfo(process: *mut c_void, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
}

fn rss_now_and_peak_mib() -> (f64, f64) {
    unsafe {
        let mut c = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) != 0 {
            (
                c.working_set_size as f64 / (1024.0 * 1024.0),
                c.peak_working_set_size as f64 / (1024.0 * 1024.0),
            )
        } else {
            (-1.0, -1.0)
        }
    }
}

fn json_s(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn eval_str(ctx: &mut Context, code: &str) -> Result<String, String> {
    match ctx.eval(Source::from_bytes(code)) {
        Ok(v) => Ok(v.to_string(ctx).map(|s| s.to_std_string_escaped()).unwrap_or_else(|_| "<non-string>".into())),
        Err(e) => Err(err_desc(&mut *ctx, e)),
    }
}

fn err_desc(ctx: &mut Context, e: JsError) -> String {
    let native = e.as_native().is_some();
    let msg = e.to_string();
    let opaque_failed = e.into_opaque(ctx).is_err();
    format!("{} (as_native={}, into_opaque_fails={})", msg, native, opaque_failed)
}

thread_local! {
    static HOST_CALLS: Cell<u64> = const { Cell::new(0) };
}

fn host_query(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    HOST_CALLS.with(|c| c.set(c.get() + 1));
    let selector = args
        .get(0)
        .cloned()
        .unwrap_or_default()
        .to_string(ctx)?
        .to_std_string_escaped();
    match mock_dom_query(&selector) {
        Ok(text) => Ok(JsValue::from(js_string!(text.as_str()))),
        Err(msg) => Err(JsNativeError::error().with_message(msg).into()),
    }
}

fn mock_dom_query(selector: &str) -> Result<String, String> {
    match selector {
        "#main" => Ok("node:1".to_string()),
        _ => Err(format!("DOM ref not found: {}", selector)),
    }
}

fn host_queue_microtask(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let cb = args.get(0).and_then(|v| v.as_object());
    match cb {
        Some(obj) => {
            if !obj.is_callable() {
                return Err(JsNativeError::typ().with_message("queueMicrotask callback must be callable").into());
            }
            let realm = ctx.realm().clone();
            let job = PromiseJob::with_realm(move |c| obj.call(&JsValue::undefined(), &[], c), realm);
            ctx.enqueue_job(Job::from(job));
            Ok(JsValue::undefined())
        }
        None => Err(JsNativeError::typ().with_message("queueMicrotask callback must be a function").into()),
    }
}

fn host_panic(_this: &JsValue, _args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    panic!("injected host panic from Rust adapter");
}

fn host_sleep(_this: &JsValue, _args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    std::thread::sleep(Duration::from_millis(200));
    Ok(JsValue::undefined())
}

fn host_hang(_this: &JsValue, _args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    loop {
        std::hint::spin_loop();
    }
}

fn make_ctx_with_host(loop_limit: u64) -> Context {
    let mut ctx = Context::builder().build().expect("context build");
    ctx.runtime_limits_mut().set_loop_iteration_limit(loop_limit);
    ctx.register_global_callable(js_string!("__host_query"), 1, NativeFunction::from_fn_ptr(host_query))
        .expect("register host_query");
    ctx.register_global_callable(js_string!("__host_panic"), 0, NativeFunction::from_fn_ptr(host_panic))
        .expect("register host_panic");
    ctx.register_global_callable(js_string!("__host_sleep"), 0, NativeFunction::from_fn_ptr(host_sleep))
        .expect("register host_sleep");
    ctx.register_global_callable(js_string!("queueMicrotask"), 1, NativeFunction::from_fn_ptr(host_queue_microtask))
        .expect("register host queueMicrotask");
    ctx
}

fn child_default_loop() -> ! {
    let mut ctx = Context::default();
    let r = ctx.eval(Source::from_bytes("while(true){}"));
    println!("DEFAULT_LOOP_RETURNED={}", r.is_err());
    std::process::exit(if r.is_err() { 3 } else { 4 });
}

fn child_host_hang() -> ! {
    let mut ctx = make_ctx_with_host(1000);
    ctx.register_global_callable(js_string!("__host_hang"), 0, NativeFunction::from_fn_ptr(host_hang))
        .unwrap();
    let r = ctx.eval(Source::from_bytes("__host_hang()"));
    println!("HOST_HANG_RETURNED={}", r.is_err());
    std::process::exit(5);
}

fn child_cross_transfer() -> ! {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut a = Context::default();
        let mut b = Context::default();
        eval_str(&mut a, "globalThis.__secret = 'A_SECRET'; globalThis.__poison = 1;").unwrap();
        let b_clean = eval_str(&mut b, "typeof globalThis.__secret + '|' + typeof globalThis.__poison").unwrap();
        println!("B_DEFAULT_GLOBAL_ISOLATION={}", b_clean);

        let closure_a = a.eval(Source::from_bytes("() => globalThis.__secret")).unwrap();
        b.register_global_property(js_string!("__foreignFn"), closure_a, Attribute::all()).unwrap();
        let leaked_secret = eval_str(&mut b, "__foreignFn()").unwrap();
        println!("FOREIGN_CLOSURE_RETURN_IN_B={}", leaked_secret);

        let obj_a = a.eval(Source::from_bytes("({ items: [1,2] })")).unwrap();
        b.register_global_property(js_string!("__foreignObj"), obj_a, Attribute::all()).unwrap();
        let push_res = eval_str(&mut b, "__foreignObj.items.push(3); __foreignObj.items.length").unwrap();
        let ab = a.eval(Source::from_bytes("globalThis.__buf = new ArrayBuffer(8); globalThis.__buf")).unwrap();
        b.register_global_property(js_string!("__foreignAB"), ab, Attribute::all()).unwrap();
        let b_write = eval_str(&mut b, "new Uint8Array(__foreignAB)[0] = 65; new Uint8Array(__foreignAB).length").unwrap();
        let a_read = eval_str(&mut a, "new Uint8Array(__buf)[0]").unwrap();
        println!("FOREIGN_OBJ_PUSH_IN_B={} ARRAYBUFFER_B_LEN={} ARRAYBUFFER_A_BYTE0_AFTER_B_WRITE={}", push_res, b_write, a_read);
        let same_proto = eval_str(&mut b, "__foreignObj instanceof Object").unwrap();
        println!("FOREIGN_OBJ_INSTANCEOF_B_OBJECT={}", same_proto);
    }));
    match result {
        Ok(()) => std::process::exit(0),
        Err(_) => std::process::exit(2),
    }
}

struct ChildRun {
    timed_out_killed: bool,
    elapsed_ms: f64,
    status_code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn run_child_mode(mode: &str, timeout_ms: u64) -> ChildRun {
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(exe)
        .arg(mode)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn child");
    let start = Instant::now();
    let deadline = start + Duration::from_millis(timeout_ms);
    let mut timed_out = false;
    loop {
        if child.try_wait().expect("try_wait").is_some() {
            break;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().expect("wait_with_output");
    ChildRun {
        timed_out_killed: timed_out,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        status_code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).to_string(),
        stderr: String::from_utf8_lossy(&out.stderr).to_string(),
    }
}

fn percentile(sorted_us: &[f64], p: f64) -> f64 {
    if sorted_us.is_empty() { return 0.0; }
    let idx = ((p * (sorted_us.len() - 1) as f64).round() as usize).min(sorted_us.len() - 1);
    sorted_us[idx]
}

fn microtask_sequence() -> (String, String) {
    let mut ctx = make_ctx_with_host(100_000);
    let code = r#"
        globalThis.__order = [];
        globalThis.__order.push('sync1');
        Promise.resolve().then(() => { __order.push('then1'); Promise.resolve().then(() => __order.push('then1a')); });
        queueMicrotask(() => { __order.push('micro1'); queueMicrotask(() => __order.push('micro1a')); });
        Promise.resolve().then(() => __order.push('then2'));
        globalThis.__order.push('sync2');
        __order.join('|');
    "#;
    let before_jobs = eval_str(&mut ctx, code).unwrap_or_else(|e| format!("ERR:{}", e));
    let run_jobs_res = ctx.run_jobs();
    let after_jobs = eval_str(&mut ctx, "__order.join('|')").unwrap_or_else(|e| format!("ERR:{}", e));
    (format!("before_jobs={} run_jobs_err={}", before_jobs, run_jobs_res.is_err()), after_jobs)
}

fn microtask_generic_job_trap() -> String {
    let mut ctx = Context::default();
    let _ = ctx.eval(Source::from_bytes("globalThis.__o=[]; Promise.resolve().then(()=>__o.push('p1')); globalThis.__g = (cb) => 0; __o.push('s');"));
    // Enqueue GenericJob directly via host API to demonstrate priority separation.
    let realm = ctx.realm().clone();
    let job = GenericJob::new(move |c| {
        c.eval(Source::from_bytes("__o.push('g1')")).map(|_| JsValue::undefined())
    }, realm);
    ctx.enqueue_job(Job::from(job));
    let _ = ctx.eval(Source::from_bytes("Promise.resolve().then(()=>__o.push('p2'));"));
    let _ = ctx.run_jobs();
    eval_str(&mut ctx, "__o.join('|')").unwrap_or_default()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("--child-default-loop") => child_default_loop(),
        Some("--child-host-hang") => child_host_hang(),
        Some("--child-cross-transfer") => child_cross_transfer(),
        Some("--red") => run_red_control(args.get(2).map(|s| s.as_str()).unwrap_or("")),
        _ => run_green_suite(),
    }
}

fn run_red_control(which: &str) {
    eprintln!("BOA_NEGATIVE_CONTROL_START mode={}", which);
    match which {
        "microtask_order" => {
            let (_, actual) = microtask_sequence();
            let wrong = "sync1|then1|micro1|then2|sync2";
            assert_eq!(actual, wrong, "injected wrong microtask oracle must fail");
        }
        "host_leak" => {
            let mut a = Context::default();
            let mut b = Context::default();
            eval_str(&mut a, "globalThis.__secret = 'A_SECRET';").unwrap();
            let f = a.eval(Source::from_bytes("() => globalThis.__secret")).unwrap();
            b.register_global_property(js_string!("__foreignFn"), f, Attribute::all()).unwrap();
            let leaked = eval_str(&mut b, "__foreignFn()").unwrap();
            assert_ne!(leaked, "A_SECRET", "raw foreign JsFunction handle leaked Context A global into Context B");
        }
        "panic_escape" => {
            let mut ctx = make_ctx_with_host(10_000);
            let r = ctx.eval(Source::from_bytes("__host_panic()"));
            if let Err(e) = r {
                let _ = e.into_opaque(&mut ctx);
            }
        }
        "license_trace" => {
            let map = BTreeMap::from([("boa_engine", "Unlicense OR MIT")]);
            assert!(map.get("untracked_phantom_crate").is_some(), "untracked dependency must fail license audit");
        }
        _ => panic!("unknown red mode {}", which),
    }
    std::process::exit(99);
}

fn run_green_suite() {
    let start_rss = rss_now_and_peak_mib();
    println!("BOA_VERSION=0.22.0 DEFAULT_FEATURES=false");
    println!("START_RSS_MIB={:.2} START_PEAK_RSS_MIB={:.2}", start_rss.0, start_rss.1);
    println!("AVAILABLE_PARALLELISM={:?}", std::thread::available_parallelism().map(|n| n.get()));
    let mut json_parts: Vec<String> = Vec::new();

    let mut ctx1 = make_ctx_with_host(10_000);
    let t = Instant::now();
    let r_loop = ctx1.eval(Source::from_bytes("while(true){}"));
    let loop_ms = t.elapsed().as_secs_f64() * 1000.0;
    let loop_err = r_loop.as_ref().err().map(|e| format!("{}", e)).unwrap_or_default();
    let loop_is_engine_err = r_loop.as_ref().err().map(|e| e.as_native().is_none()).unwrap_or(false);
    let after_loop_eval = eval_str(&mut ctx1, "40 + 2").unwrap_or_else(|e| format!("ERR:{}", e));
    let t2 = Instant::now();
    let r_try_catch = ctx1.eval(Source::from_bytes("globalThis.__lc=0; try { while(true){} } catch(e) { globalThis.__lc=1; } 'survived_js_catch'"));
    let try_catch_ms = t2.elapsed().as_secs_f64() * 1000.0;
    let try_catch_res = match &r_try_catch {
        Ok(v) => format!("OK({})", v.to_string(&mut ctx1).map(|s| s.to_std_string_escaped()).unwrap_or_default()),
        Err(e) => format!("ERR({})", e),
    };
    let lc_flag = eval_str(&mut ctx1, "String(globalThis.__lc)").unwrap_or_default();
    let after_tc_health = eval_str(&mut ctx1, "6 * 7").unwrap_or_else(|e| format!("ERR:{}", e));
    let mut ctx_for = make_ctx_with_host(5000);
    let for_ms = {
        let t = Instant::now();
        let _ = ctx_for.eval(Source::from_bytes("for(;;){}"));
        t.elapsed().as_secs_f64() * 1000.0
    };
    let default_loop_child = run_child_mode("--child-default-loop", 2000);
    let r1_pass = r_loop.is_err() && after_loop_eval == "42" && try_catch_res.starts_with("ERR(") && default_loop_child.timed_out_killed;
    println!("R1_LOOP limit=10000 err='{}' engine_err={} elapsed_ms={:.3} after_eval='{}' try_catch_ms={:.3} try_catch_result={} __lc={} after_tc_health='{}' for_ms={:.3} default_limit_child_timeout_killed={} child_elapsed_ms={:.1} child_rc={:?}",
        loop_err, loop_is_engine_err, loop_ms, after_loop_eval, try_catch_ms, try_catch_res, lc_flag, after_tc_health, for_ms,
        default_loop_child.timed_out_killed, default_loop_child.elapsed_ms, default_loop_child.status_code);
    json_parts.push(format!(
        "{{\"id\":\"R1_infinite_loop\",\"criterion_pass\":{},\"loop_limit\":10000,\"elapsed_ms\":{:.4},\"error\":{},\"engine_error\":{},\"after_eval\":{},\"js_try_catch_result\":{},\"after_tc_health\":{},\"default_limit_child_timed_out_killed\":{},\"default_limit_child_elapsed_ms\":{:.3},\"default_limit_child_rc\":{}}}",
        r1_pass, loop_ms, json_s(&loop_err), loop_is_engine_err, json_s(&after_loop_eval), json_s(&try_catch_res), json_s(&after_tc_health),
        default_loop_child.timed_out_killed, default_loop_child.elapsed_ms, default_loop_child.status_code.map(|v| v.to_string()).unwrap_or("null".into())
    ));
    std::fs::write("F:/XINGTIAN_poc/logs/boa_child_default_loop.log", format!("{}\nSTDERR:\n{}", default_loop_child.stdout, default_loop_child.stderr)).unwrap();

    let cross_child = run_child_mode("--child-cross-transfer", 5000);
    let b_default_isolated = cross_child.stdout.contains("B_DEFAULT_GLOBAL_ISOLATION=undefined|undefined");
    let closure_leaked_when_injected = cross_child.stdout.contains("FOREIGN_CLOSURE_RETURN_IN_B=A_SECRET");
    let ab_shared_when_injected = cross_child.stdout.contains("ARRAYBUFFER_A_BYTE0_AFTER_B_WRITE=65");
    let obj_shared_when_injected = cross_child.stdout.contains("FOREIGN_OBJ_PUSH_IN_B=3");
    let r2_default_pass = cross_child.status_code == Some(0) && b_default_isolated;
    println!("R2_CONTEXT cross_child_rc={:?} b_default_isolated={} raw_handle_bridge_closure_leak={} raw_handle_object_shared={} raw_handle_arraybuffer_shared={} child_stderr_present={}",
        cross_child.status_code, b_default_isolated, closure_leaked_when_injected, obj_shared_when_injected, ab_shared_when_injected, !cross_child.stderr.trim().is_empty());
    println!("R2_CHILD_STDOUT\n{}", cross_child.stdout.trim());
    if !cross_child.stderr.trim().is_empty() { println!("R2_CHILD_STDERR\n{}", cross_child.stderr.trim()); }
    std::fs::write("F:/XINGTIAN_poc/logs/boa_child_cross_transfer.log", format!("{}\nSTDERR:\n{}", cross_child.stdout, cross_child.stderr)).unwrap();
    json_parts.push(format!(
        "{{\"id\":\"R2_cross_context\",\"default_isolation_pass\":{},\"child_rc\":{},\"b_default_isolated\":{},\"raw_handle_bridge_closure_leak\":{},\"raw_handle_object_shared\":{},\"raw_handle_arraybuffer_shared\":{},\"raw_child_stdout\":{}}}",
        r2_default_pass, cross_child.status_code.map(|v| v.to_string()).unwrap_or("null".into()), b_default_isolated, closure_leaked_when_injected, obj_shared_when_injected, ab_shared_when_injected, json_s(&cross_child.stdout)
    ));

    let mut ctx3 = make_ctx_with_host(50_000);
    let t3 = Instant::now();
    let r_cpu = ctx3.eval(Source::from_bytes("let s=0; for(let i=0;i<100000000;i++){s+=(i%7);} s"));
    let cpu_ms = t3.elapsed().as_secs_f64() * 1000.0;
    let cpu_err = r_cpu.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
    let after_cpu = eval_str(&mut ctx3, "1+1").unwrap_or_else(|e| format!("ERR:{}", e));
    let mut ctx_rec = Context::default();
    ctx_rec.runtime_limits_mut().set_recursion_limit(256);
    let t_rec = Instant::now();
    let r_rec = ctx_rec.eval(Source::from_bytes("function f(n){return n<=0?0:1+f(n-1);} f(100000)"));
    let rec_ms = t_rec.elapsed().as_secs_f64() * 1000.0;
    let rec_err = r_rec.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
    let after_rec = eval_str(&mut ctx_rec, "21*2").unwrap_or_else(|e| format!("ERR:{}", e));
    let mut ctx_mem = make_ctx_with_host(u64::MAX);
    let t_mem = Instant::now();
    let r_bigstr = ctx_mem.eval(Source::from_bytes("'x'.repeat(16 * 1024 * 1024).length"));
    let bigstr_ms = t_mem.elapsed().as_secs_f64() * 1000.0;
    let bigstr_err = r_bigstr.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
    let mut ctx_hs = make_ctx_with_host(100);
    let t_hs = Instant::now();
    let r_hs = ctx_hs.eval(Source::from_bytes("for(let i=0;i<6;i++){ __host_sleep(); } 'done'"));
    let host_sleep_loop_ms = t_hs.elapsed().as_secs_f64() * 1000.0;
    let host_hang_child = run_child_mode("--child-host-hang", 1200);
    let r3_loop_budget_pass = r_cpu.is_err() && after_cpu == "2" && host_sleep_loop_ms > 1000.0 && host_hang_child.timed_out_killed;
    println!("R3_BUDGET cpu_loop_err='{}' cpu_ms={:.3} after_cpu='{}' recursion_err='{}' recursion_ms={:.3} after_rec='{}' big_string_repeat_ms={:.3} big_string_len={:?} big_string_err='{}' host_sleep_loop_err={} host_sleep_6x200ms_loop_ms={:.3} host_hang_child_timeout_killed={} host_hang_child_elapsed_ms={:.1}",
        cpu_err, cpu_ms, after_cpu, rec_err, rec_ms, after_rec, bigstr_ms, r_bigstr.as_ref().ok().and_then(|v| v.as_number()), bigstr_err, r_hs.is_err(), host_sleep_loop_ms, host_hang_child.timed_out_killed, host_hang_child.elapsed_ms);
    std::fs::write("F:/XINGTIAN_poc/logs/boa_child_host_hang.log", format!("{}\nSTDERR:\n{}", host_hang_child.stdout, host_hang_child.stderr)).unwrap();
    json_parts.push(format!(
        "{{\"id\":\"R3_compute_budget\",\"loop_budget_pass\":{},\"cpu_loop_error\":{},\"cpu_loop_ms\":{:.4},\"after_cpu\":{},\"recursion_error\":{},\"recursion_ms\":{:.4},\"after_rec\":{},\"big_string_repeat_ms\":{:.4},\"big_string_repeat_result\":{},\"big_string_repeat_err\":{},\"host_sleep_6x200ms_loop_ms\":{:.4},\"host_hang_child_timeout_killed\":{},\"host_hang_child_elapsed_ms\":{:.3}}}",
        r3_loop_budget_pass, json_s(&cpu_err), cpu_ms, json_s(&after_cpu), json_s(&rec_err), rec_ms, json_s(&after_rec), bigstr_ms, json_s(&format!("{:?}", r_bigstr.as_ref().ok().and_then(|v| v.as_number()))), json_s(&bigstr_err), host_sleep_loop_ms,
        host_hang_child.timed_out_killed, host_hang_child.elapsed_ms
    ));

    HOST_CALLS.with(|c| c.set(0));
    let mut ctx4 = make_ctx_with_host(50_000);
    let ok_q = eval_str(&mut ctx4, "__host_query('#main')").unwrap_or_else(|e| format!("ERR:{}", e));
    let err_q = eval_str(&mut ctx4, "try { __host_query('#missing') } catch(e) { e.name + '|' + e.message }").unwrap_or_else(|e| format!("ERR:{}", e));
    let uncaught_host_err = ctx4.eval(Source::from_bytes("__host_query('#still-missing')"));
    let uncaught_is_native = uncaught_host_err.as_ref().err().map(|e| e.as_native().is_some()).unwrap_or(false);
    let after_host_err = eval_str(&mut ctx4, "100+1").unwrap_or_else(|e| format!("ERR:{}", e));
    HOST_CALLS.with(|c| c.set(0));
    let t4 = Instant::now();
    let r_host_loop = ctx4.eval(Source::from_bytes("while(true){ __host_query('#main'); }"));
    let host_loop_ms = t4.elapsed().as_secs_f64() * 1000.0;
    let host_loop_calls = HOST_CALLS.with(|c| c.get());
    let after_host_loop = eval_str(&mut ctx4, "2+3").unwrap_or_else(|e| format!("ERR:{}", e));
    let panic_caught = catch_unwind(AssertUnwindSafe(|| {
        let _ = ctx4.eval(Source::from_bytes("try { __host_panic() } catch(e) { 'js_caught' }"));
    }))
    .is_err();
    let ctx_a_after_panic = eval_str(&mut ctx4, "7*6").unwrap_or_else(|e| format!("ERR:{}", e));
    let mut fresh_b = Context::default();
    let fresh_b_after_panic = eval_str(&mut fresh_b, "8*8").unwrap_or_else(|e| format!("ERR:{}", e));
    let r4_pass = ok_q == "node:1" && err_q.contains("DOM ref not found") && uncaught_is_native && after_host_err == "101"
        && r_host_loop.is_err() && host_loop_calls <= 50_010 && after_host_loop == "5" && panic_caught
        && ctx_a_after_panic == "42" && fresh_b_after_panic == "64";
    println!("R4_HOST ok='{}' catchable_err='{}' uncaught_native_err={} after_host_err='{}' host_loop_interrupted={} host_loop_ms={:.3} host_loop_calls={} after_host_loop='{}' rust_panic_caught={} ctx_a_after_panic='{}' fresh_b_after_panic='{}' pass={}",
        ok_q, err_q, uncaught_is_native, after_host_err, r_host_loop.is_err(), host_loop_ms, host_loop_calls, after_host_loop,
        panic_caught, ctx_a_after_panic, fresh_b_after_panic, r4_pass);
    json_parts.push(format!(
        "{{\"id\":\"R4_dom_host\",\"criterion_pass\":{},\"query_ok\":{},\"catchable_error\":{},\"uncaught_is_native\":{},\"after_host_error\":{},\"host_loop_interrupted\":{},\"host_loop_ms\":{:.4},\"host_loop_calls\":{},\"after_host_loop\":{},\"rust_panic_caught\":{},\"ctx_a_after_panic\":{},\"fresh_b_after_panic\":{}}}",
        r4_pass, json_s(&ok_q), json_s(&err_q), uncaught_is_native, json_s(&after_host_err), r_host_loop.is_err(), host_loop_ms, host_loop_calls,
        json_s(&after_host_loop), panic_caught, json_s(&ctx_a_after_panic), json_s(&fresh_b_after_panic)
    ));

    let (mt_before, mt_after) = microtask_sequence();
    let expected_mt = "sync1|sync2|then1|micro1|then2|then1a|micro1a";
    let mt_match = mt_after == expected_mt;
    let mut ctx_mt2 = make_ctx_with_host(100_000);
    let _ = eval_str(&mut ctx_mt2, "globalThis.__o2=[]; Promise.reject('e1').catch(e=>{__o2.push('catch:'+e); return 'chain';}).then(v=>__o2.push('after:'+v)); queueMicrotask(()=>__o2.push('q1')); __o2.push('sync');").unwrap();
    let _ = ctx_mt2.run_jobs();
    let mt2 = eval_str(&mut ctx_mt2, "__o2.join('|')").unwrap();
    let expected_mt2 = "sync|catch:e1|q1|after:chain";
    let mt2_match = mt2 == expected_mt2;
    let generic_trap = microtask_generic_job_trap();
    println!("GENERIC_JOB_TRAP_ORDER={} (demonstrates GenericJob drained after promise_jobs queue)", generic_trap);
    println!("MICROTASK fixture1_before_run_jobs='{}' fixture1_after='{}' expected='{}' match={} fixture2='{}' match2={}",
        mt_before, mt_after, expected_mt, mt_match, mt2, mt2_match);
    json_parts.push(format!(
        "{{\"id\":\"Promise_microtask\",\"fixture1_before_run_jobs\":{},\"fixture1_after\":{},\"fixture1_expected\":{},\"fixture1_match\":{},\"fixture2_after\":{},\"fixture2_match\":{},\"generic_job_trap_order\":{},\"frozen_upstream_oracle_installed\":false}}",
        json_s(&mt_before), json_s(&mt_after), json_s(expected_mt), mt_match, json_s(&mt2), mt2_match, json_s(&generic_trap)
    ));

    let mut build_us = Vec::new();
    let mut build_eval_us = Vec::new();
    for _ in 0..40 {
        let t = Instant::now();
        let c = Context::builder().build().unwrap();
        let d1 = t.elapsed().as_secs_f64() * 1e6;
        drop(c);
        let t2 = Instant::now();
        let mut c2 = Context::builder().build().unwrap();
        let v = c2.eval(Source::from_bytes("1+1")).unwrap();
        assert_eq!(v.as_number(), Some(2.0));
        let d2 = t2.elapsed().as_secs_f64() * 1e6;
        build_us.push(d1);
        build_eval_us.push(d2);
    }
    build_us.sort_by(|a, b| a.partial_cmp(b).unwrap());
    build_eval_us.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let rss_after_bench = rss_now_and_peak_mib();

    let payload = "{\"items\":[".to_string()
        + &(0..1000).map(|i| format!("{{\"id\":{},\"name\":\"item{}\",\"ok\":true}}", i, i)).collect::<Vec<_>>().join(",")
        + "]}";
    let payload_bytes = payload.len();
    let js_code = format!("(() => {{ const __data = {:?}; let __n = 0; for (let k=0;k<10;k++) {{ __n += JSON.stringify(JSON.parse(__data)).length; }} return __n; }})()", payload);
    let mut ctx_j = Context::default();
    let warm = ctx_j.eval(Source::from_bytes(&js_code)).is_ok();
    let tj = Instant::now();
    let iters = 20;
    for _ in 0..iters {
        ctx_j.eval(Source::from_bytes(&js_code)).unwrap();
    }
    let json_s_total = tj.elapsed().as_secs_f64();
    let processed_bytes = (payload_bytes * 2 * 10 * iters) as f64;
    let throughput_mib_s = processed_bytes / (1024.0 * 1024.0) / json_s_total;
    let raw_build: Vec<String> = build_us.iter().map(|v| format!("{:.2}", v)).collect();
    let raw_both: Vec<String> = build_eval_us.iter().map(|v| format!("{:.2}", v)).collect();
    println!("BENCH context_build_us_p50={:.2} p95={:.2} min={:.2} max={:.2} build_plus_eval_us_p50={:.2} p95={:.2} json_roundtrip_MiB_per_s={:.3} payload_bytes={} warm_ok={} RSS_now={:.2}MB peak={:.2}MB",
        percentile(&build_us, 0.5), percentile(&build_us, 0.95), build_us[0], build_us[build_us.len()-1],
        percentile(&build_eval_us, 0.5), percentile(&build_eval_us, 0.95), throughput_mib_s, payload_bytes, warm, rss_after_bench.0, rss_after_bench.1);

    let final_json = format!(
        "{{\n  \"status\": \"DRAFT_PENDING_SIGNATURE\",\n  \"boa_version\": \"0.22.0\",\n  \"features_enabled\": [],\n  \"rss_start_now_mib\": {:.3},\n  \"rss_start_peak_mib\": {:.3},\n  \"rss_end_now_mib\": {:.3},\n  \"rss_end_peak_mib\": {:.3},\n  \"bench_iterations\": 40,\n  \"context_build_us_p50\": {:.2},\n  \"context_build_us_p95\": {:.2},\n  \"context_build_us_min\": {:.2},\n  \"context_build_us_max\": {:.2},\n  \"build_plus_eval_us_p50\": {:.2},\n  \"build_plus_eval_us_p95\": {:.2},\n  \"raw_context_build_us\": [{}],\n  \"raw_build_plus_eval_us\": [{}],\n  \"json_roundtrip_mib_per_s\": {:.4},\n  \"json_payload_bytes\": {},\n  \"results\": [\n{}\n  ]\n}}\n",
        start_rss.0, start_rss.1, rss_after_bench.0, rss_after_bench.1,
        percentile(&build_us, 0.5), percentile(&build_us, 0.95), build_us[0], build_us[build_us.len()-1],
        percentile(&build_eval_us, 0.5), percentile(&build_eval_us, 0.95),
        raw_build.join(","), raw_both.join(","), throughput_mib_s, payload_bytes,
        json_parts.join(",\n")
    );
    std::fs::write("F:/XINGTIAN_poc/boa_results.json", final_json).unwrap();
    let harness_pass = r1_pass && r2_default_pass && r3_loop_budget_pass && r4_pass && mt_match && mt2_match;
    println!("BOA_GREEN_SUITE_CORE_PASS={} (note: cross-context raw-handle bridge leakage and native host hang are documented boundary defects, not counted as pass)", harness_pass);
}
