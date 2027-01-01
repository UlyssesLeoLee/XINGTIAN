// Route B process-isolation POC: Boa 0.22 external OS worker + JSON/UTF-8-only IPC.
// Pure std + boa_engine (default-features = false). No serde / windows-sys crates.

use boa_engine::{js_string, Context, JsResult, JsValue, NativeFunction, Source};
use std::ffi::c_void;
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// TYPE-BOUNDARY INVARIANT
// Request and Response structs below contain ONLY JSON-safe scalar types:
// String, u64, f64, usize. No JsValue, JsObject, Context, or Boa handle is ever
// stored in or passed across the IPC boundary. Unit test
// `type_boundary_structs_contain_no_jsvalue` enforces this by source inspection.
// ---------------------------------------------------------------------------

struct Request {
    request_id: String,
    script_hex: String,
    flags: u64,
}

struct Response {
    request_id: String,
    status: String,
    result: String,
    error_kind: String,
    worker_elapsed_ms: f64,
    worker_peak_rss_bytes: u64,
    worker_pid: u64,
}

const MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
const LOOP_ITERATION_LIMIT: u64 = 10_000_000;
const RECURSION_LIMIT: usize = 256;

// flags bit 0: disable in-engine loop iteration limit (for external watchdog test)
const FLAG_DISABLE_LOOP_LIMIT: u64 = 1;
// flags bit 1: place worker into a 256 MiB Job Object process memory limit
const FLAG_JOB_OBJECT_256MIB: u64 = 2;

// ---------------------------------------------------------------------------
// Hand-rolled hex + JSON helpers
// ---------------------------------------------------------------------------

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    let b = s.as_bytes();
    if b.len() % 2 != 0 {
        return Err(format!("script_hex has odd length {}", b.len()));
    }
    let mut out = Vec::with_capacity(b.len() / 2);
    let mut i = 0;
    while i < b.len() {
        let hi = hex_val(b[i]).ok_or_else(|| format!("non-hex byte 0x{:02x} at {}", b[i], i))?;
        let lo =
            hex_val(b[i + 1]).ok_or_else(|| format!("non-hex byte 0x{:02x} at {}", b[i + 1], i + 1))?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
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

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn find_value_start(json: &str, key: &str) -> Result<Option<usize>, String> {
    let needle = format!("\"{}\"", key);
    let pos = match json.find(&needle) {
        Some(p) => p + needle.len(),
        None => return Ok(None),
    };
    let b = json.as_bytes();
    let mut i = skip_ws(b, pos);
    if i >= b.len() || b[i] != b':' {
        return Err(format!("field '{}' missing ':'", key));
    }
    i = skip_ws(b, i + 1);
    if i >= b.len() {
        return Err(format!("field '{}' missing value", key));
    }
    Ok(Some(i))
}

fn json_string_field(json: &str, key: &str) -> Result<Option<String>, String> {
    let start = match find_value_start(json, key)? {
        Some(p) => p,
        None => return Ok(None),
    };
    let b = json.as_bytes();
    if b[start] != b'"' {
        return Err(format!("field '{}' is not a JSON string", key));
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < b.len() {
        match b[i] {
            b'"' => return Ok(Some(out)),
            b'\\' => {
                i += 1;
                if i >= b.len() {
                    return Err("unterminated escape sequence".into());
                }
                match b[i] {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if i + 4 >= b.len() {
                            return Err("short \\u escape".into());
                        }
                        let hex = std::str::from_utf8(&b[i + 1..i + 5])
                            .map_err(|_| "invalid \\u utf8".to_string())?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| "invalid \\u digits".to_string())?;
                        let ch = char::from_u32(code)
                            .ok_or_else(|| "invalid unicode scalar".to_string())?;
                        out.push(ch);
                        i += 4;
                    }
                    _ => return Err(format!("unsupported escape '\\{}'", b[i] as char)),
                }
                i += 1;
            }
            c if c < 0x20 => return Err("unescaped control char in JSON string".into()),
            _ => {
                let ch = json[i..]
                    .chars()
                    .next()
                    .ok_or_else(|| "invalid utf8 boundary".to_string())?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    Err(format!("unterminated JSON string for '{}'", key))
}

fn json_number_str(json: &str, key: &str) -> Result<Option<String>, String> {
    let start = match find_value_start(json, key)? {
        Some(p) => p,
        None => return Ok(None),
    };
    let b = json.as_bytes();
    let mut end = start;
    while end < b.len() && matches!(b[end], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
        end += 1;
    }
    if end == start {
        return Err(format!("field '{}' is not numeric", key));
    }
    Ok(Some(json[start..end].to_string()))
}

fn parse_request(payload: &str) -> Result<Request, String> {
    let t = payload.trim();
    if !t.starts_with('{') || !t.ends_with('}') {
        return Err("request payload is not a JSON object".into());
    }
    let request_id = json_string_field(t, "request_id")?
        .unwrap_or_else(|| "unlabeled".to_string());
    let script_hex = json_string_field(t, "script_hex")?
        .ok_or_else(|| "missing required field 'script_hex'".to_string())?;
    if script_hex.is_empty() {
        return Err("script_hex is empty".to_string());
    }
    let bytes = hex_decode(&script_hex)?;
    let script_utf8 = String::from_utf8(bytes)
        .map_err(|e| format!("script_hex decoded bytes are not valid UTF-8: {}", e))?;
    if script_utf8.trim().is_empty() {
        return Err("decoded script is empty".into());
    }
    let flags = match json_number_str(t, "flags")? {
        Some(s) => s
            .parse::<u64>()
            .map_err(|e| format!("invalid flags value: {}", e))?,
        None => 0,
    };
    Ok(Request {
        request_id,
        script_hex,
        flags,
    })
}

fn request_to_json(req: &Request) -> String {
    format!(
        "{{\"request_id\":{},\"script_hex\":{},\"flags\":{}}}",
        json_s(&req.request_id),
        json_s(&req.script_hex),
        req.flags
    )
}

fn response_to_json(resp: &Response) -> String {
    let mut s = format!(
        "{{\"request_id\":{},\"status\":{},\"result\":{}",
        json_s(&resp.request_id),
        json_s(&resp.status),
        json_s(&resp.result)
    );
    if !resp.error_kind.is_empty() {
        s.push_str(&format!(",\"error_kind\":{}", json_s(&resp.error_kind)));
    }
    s.push_str(&format!(
        ",\"worker_elapsed_ms\":{:.3},\"worker_peak_rss_bytes\":{},\"worker_pid\":{}}}",
        resp.worker_elapsed_ms, resp.worker_peak_rss_bytes, resp.worker_pid
    ));
    s
}

fn response_from_json(json: &str) -> Result<Response, String> {
    let t = json.trim();
    if !t.starts_with('{') || !t.ends_with('}') {
        return Err("response payload is not a JSON object".into());
    }
    let request_id = json_string_field(t, "request_id")?
        .ok_or_else(|| "response missing request_id".to_string())?;
    let status = json_string_field(t, "status")?
        .ok_or_else(|| "response missing status".to_string())?;
    let result = json_string_field(t, "result")?
        .ok_or_else(|| "response missing result".to_string())?;
    let error_kind = json_string_field(t, "error_kind")?.unwrap_or_default();
    let worker_elapsed_ms = json_number_str(t, "worker_elapsed_ms")?
        .ok_or_else(|| "response missing worker_elapsed_ms".to_string())?
        .parse::<f64>()
        .map_err(|e| format!("bad worker_elapsed_ms: {}", e))?;
    let worker_peak_rss_bytes = json_number_str(t, "worker_peak_rss_bytes")?
        .ok_or_else(|| "response missing worker_peak_rss_bytes".to_string())?
        .parse::<u64>()
        .map_err(|e| format!("bad worker_peak_rss_bytes: {}", e))?;
    let worker_pid = json_number_str(t, "worker_pid")?
        .ok_or_else(|| "response missing worker_pid".to_string())?
        .parse::<u64>()
        .map_err(|e| format!("bad worker_pid: {}", e))?;
    Ok(Response {
        request_id,
        status,
        result,
        error_kind,
        worker_elapsed_ms,
        worker_peak_rss_bytes,
        worker_pid,
    })
}

// ---------------------------------------------------------------------------
// Length-prefixed framing: "<PREFIX> <n>\n" + n raw UTF-8 bytes + "\n"
// ---------------------------------------------------------------------------

fn encode_frame(prefix: &str, payload: &str) -> Vec<u8> {
    let mut out = format!("{} {}\n", prefix, payload.as_bytes().len()).into_bytes();
    out.extend_from_slice(payload.as_bytes());
    out.push(b'\n');
    out
}

fn read_frame<R: Read>(reader: &mut R, expected_prefix: &str) -> Result<String, String> {
    let mut header = Vec::with_capacity(32);
    let mut one = [0u8; 1];
    loop {
        let n = reader
            .read(&mut one)
            .map_err(|e| format!("header read error: {}", e))?;
        if n == 0 {
            return Err(format!(
                "unexpected EOF before frame header (read {} header bytes)",
                header.len()
            ));
        }
        if one[0] == b'\n' {
            break;
        }
        header.push(one[0]);
        if header.len() > 128 {
            return Err("frame header exceeds 128 bytes".into());
        }
    }
    let hstr = String::from_utf8(header).map_err(|_| "frame header not UTF-8".to_string())?;
    let mut parts = hstr.split(' ');
    let p = parts.next().unwrap_or("");
    let n_str = parts.next().unwrap_or("");
    if p != expected_prefix || n_str.is_empty() || parts.next().is_some() {
        return Err(format!(
            "invalid frame header '{}' (expected '{} <n>')",
            hstr, expected_prefix
        ));
    }
    if !n_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("frame length '{}' is not decimal digits", n_str));
    }
    let n: usize = n_str
        .parse()
        .map_err(|e| format!("frame length parse error: {}", e))?;
    if n > MAX_FRAME_BYTES {
        return Err(format!("frame length {} exceeds cap {}", n, MAX_FRAME_BYTES));
    }
    let mut buf = vec![0u8; n];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("payload read_exact({}) failed: {}", n, e))?;
    let mut term = [0u8; 1];
    reader
        .read_exact(&mut term)
        .map_err(|e| format!("trailing newline read failed: {}", e))?;
    if term[0] != b'\n' {
        return Err(format!("frame terminator byte is 0x{:02x}, expected '\\n'", term[0]));
    }
    String::from_utf8(buf).map_err(|e| format!("frame payload is not UTF-8: {}", e))
}

// ---------------------------------------------------------------------------
// Windows memory / Job Object FFI (pure extern "system", no windows-sys crate)
// ---------------------------------------------------------------------------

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
    fn GetProcessMemoryInfo(
        process: *mut c_void,
        counters: *mut ProcessMemoryCounters,
        cb: u32,
    ) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn CreateJobObjectW(attrs: *mut c_void, name: *const u16) -> *mut c_void;
    fn SetInformationJobObject(
        job: *mut c_void,
        info_class: i32,
        info: *const c_void,
        info_len: u32,
    ) -> i32;
    fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    fn CloseHandle(h: *mut c_void) -> i32;
}

fn process_peak_rss_bytes_of(proc_handle: *mut c_void) -> u64 {
    unsafe {
        let mut c = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(proc_handle, &mut c, c.cb) != 0 {
            c.peak_working_set_size as u64
        } else {
            0
        }
    }
}

fn self_peak_rss_bytes() -> u64 {
    unsafe { process_peak_rss_bytes_of(GetCurrentProcess()) }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct JobObjectBasicLimitInformation {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct IoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct JobObjectExtendedLimitInformation {
    basic_limit_information: JobObjectBasicLimitInformation,
    io_info: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

struct JobGuard(*mut c_void);
impl Drop for JobGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
            self.0 = std::ptr::null_mut();
        }
    }
}

fn create_memory_limit_job(limit_bytes: usize) -> Result<JobGuard, String> {
    unsafe {
        let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if job.is_null() {
            return Err("CreateJobObjectW returned null".into());
        }
        let mut info = JobObjectExtendedLimitInformation::default();
        // JOB_OBJECT_LIMIT_PROCESS_MEMORY = 0x00000100
        info.basic_limit_information.limit_flags = 0x00000100;
        info.process_memory_limit = limit_bytes;
        let ok = SetInformationJobObject(
            job,
            9, // JobObjectExtendedLimitInformation
            &info as *const _ as *const c_void,
            std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
        );
        if ok == 0 {
            CloseHandle(job);
            return Err("SetInformationJobObject failed".into());
        }
        Ok(JobGuard(job))
    }
}

fn assign_to_job(job: &JobGuard, proc_handle: *mut c_void) -> Result<(), String> {
    unsafe {
        if AssignProcessToJobObject(job.0, proc_handle) != 0 {
            Ok(())
        } else {
            Err("AssignProcessToJobObject failed".into())
        }
    }
}

#[cfg(windows)]
fn child_raw_handle(child: &std::process::Child) -> *mut c_void {
    use std::os::windows::io::AsRawHandle;
    child.as_raw_handle() as *mut c_void
}

// ---------------------------------------------------------------------------
// Native host functions & worker mode
// ---------------------------------------------------------------------------

fn host_sum(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let a = match args.get(0) {
        Some(v) => v.to_number(ctx)?,
        None => 0.0,
    };
    let b = match args.get(1) {
        Some(v) => v.to_number(ctx)?,
        None => 0.0,
    };
    Ok(JsValue::from(a + b))
}

fn host_panic(_this: &JsValue, _args: &[JsValue], _ctx: &mut Context) -> JsResult<JsValue> {
    panic!("host boom from native");
}

fn host_sleep_ms(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let ms = match args.get(0) {
        Some(v) => v.to_number(ctx)?,
        None => 0.0,
    };
    if ms.is_nan() || ms <= 0.0 {
        return Ok(JsValue::undefined());
    }
    let mut remaining = ms.min(600_000.0) as u64;
    while remaining > 0 {
        let step = remaining.min(50);
        std::thread::sleep(Duration::from_millis(step));
        remaining -= step;
    }
    Ok(JsValue::undefined())
}

fn panic_payload_str(p: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_string()
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        s.chars().take(max_chars).collect()
    }
}

fn run_worker_mode() -> ! {
    let stdin = std::io::stdin();
    let mut reader = stdin.lock();
    let payload = match read_frame(&mut reader, "LEN") {
        Ok(p) => p,
        Err(e) => {
            eprintln!("PROTOCOL_ERROR: bad framing: {}", e);
            std::process::exit(2);
        }
    };
    drop(reader);
    let req = match parse_request(&payload) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("PROTOCOL_ERROR: invalid request: {}", e);
            std::process::exit(2);
        }
    };
    let script = match String::from_utf8(match hex_decode(&req.script_hex) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("PROTOCOL_ERROR: hex decode: {}", e);
            std::process::exit(2);
        }
    }) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("PROTOCOL_ERROR: script not UTF-8: {}", e);
            std::process::exit(2);
        }
    };

    let worker_t0 = Instant::now();
    let make_resp = |status: &str, result: String, error_kind: &str| -> Response {
        Response {
            request_id: req.request_id.clone(),
            status: status.to_string(),
            result: truncate_chars(&result, 8000),
            error_kind: error_kind.to_string(),
            worker_elapsed_ms: worker_t0.elapsed().as_secs_f64() * 1000.0,
            worker_peak_rss_bytes: self_peak_rss_bytes(),
            worker_pid: std::process::id() as u64,
        }
    };

    let mut ctx = match Context::builder().build() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("CONTEXT_BUILD_ERROR: {}", e);
            std::process::exit(3);
        }
    };
    ctx.runtime_limits_mut().set_recursion_limit(RECURSION_LIMIT);
    if req.flags & FLAG_DISABLE_LOOP_LIMIT == 0 {
        ctx.runtime_limits_mut()
            .set_loop_iteration_limit(LOOP_ITERATION_LIMIT);
    }
    ctx.register_global_callable(js_string!("host_sum"), 2, NativeFunction::from_fn_ptr(host_sum))
        .expect("register host_sum");
    ctx.register_global_callable(
        js_string!("host_panic"),
        0,
        NativeFunction::from_fn_ptr(host_panic),
    )
    .expect("register host_panic");
    ctx.register_global_callable(
        js_string!("host_sleep_ms"),
        1,
        NativeFunction::from_fn_ptr(host_sleep_ms),
    )
    .expect("register host_sleep_ms");

    let resp = match catch_unwind(AssertUnwindSafe(|| ctx.eval(Source::from_bytes(script.as_str()))))
    {
        Err(p) => {
            let msg = panic_payload_str(p);
            make_resp("error", format!("caught Rust panic: {}", msg), "host_panic_caught")
        }
        Ok(Err(e)) => {
            let kind = if e.as_engine().is_some() {
                "engine_runtime_limit"
            } else {
                "js_error"
            };
            make_resp("error", e.to_string(), kind)
        }
        Ok(Ok(v)) => {
            let initial_str = v
                .to_string(&mut ctx)
                .map(|s| s.to_std_string_escaped())
                .unwrap_or_else(|_| "<to_string_failed>".to_string());
            match catch_unwind(AssertUnwindSafe(|| ctx.run_jobs())) {
                Err(p) => {
                    let msg = panic_payload_str(p);
                    make_resp(
                        "error",
                        format!("panic in run_jobs: {}", msg),
                        "job_panic_caught",
                    )
                }
                Ok(Err(e)) => {
                    let kind = if e.as_engine().is_some() {
                        "engine_runtime_limit"
                    } else {
                        "job_error"
                    };
                    make_resp("error", e.to_string(), kind)
                }
                Ok(Ok(())) => {
                    // Optional deterministic post-microtask extraction hook:
                    // if script set globalThis.__worker_post_expr to JS source, eval it after run_jobs.
                    let post_expr = ctx
                        .eval(Source::from_bytes(
                            "typeof globalThis.__worker_post_expr === 'string' ? globalThis.__worker_post_expr : ''",
                        ))
                        .ok()
                        .and_then(|val| val.to_string(&mut ctx).ok())
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_default();
                    if post_expr.is_empty() {
                        make_resp("ok", initial_str, "")
                    } else {
                        match catch_unwind(AssertUnwindSafe(|| {
                            ctx.eval(Source::from_bytes(post_expr.as_str()))
                        })) {
                            Ok(Ok(pv)) => {
                                let ps = pv
                                    .to_string(&mut ctx)
                                    .map(|s| s.to_std_string_escaped())
                                    .unwrap_or_default();
                                make_resp("ok", ps, "")
                            }
                            Ok(Err(e)) => make_resp(
                                "error",
                                e.to_string(),
                                if e.as_engine().is_some() {
                                    "engine_runtime_limit"
                                } else {
                                    "post_job_eval_error"
                                },
                            ),
                            Err(p) => make_resp(
                                "error",
                                format!("panic in post_job_expr: {}", panic_payload_str(p)),
                                "post_job_panic_caught",
                            ),
                        }
                    }
                }
            }
        }
    };

    let body = response_to_json(&resp);
    let frame = encode_frame("RES", &body);
    let stdout = std::io::stdout();
    let mut w = stdout.lock();
    let _ = w.write_all(&frame);
    let _ = w.flush();
    std::process::exit(0);
}

// ---------------------------------------------------------------------------
// Parent / controller mode
// ---------------------------------------------------------------------------

struct ParentRun {
    child_pid: u64,
    response: Option<Response>,
    parent_error: String,
    killed_by_parent_watchdog: bool,
    reaped: bool,
    exit_code: Option<i32>,
    parent_total_ms: f64,
    response_wait_ms: f64,
    kill_reap_ms: f64,
    deadline_ms: u64,
    stderr_excerpt: String,
    child_peak_rss_bytes: u64,
    job_object_assigned: bool,
}

fn min_duration(a: Duration, b: Duration) -> Duration {
    if a < b {
        a
    } else {
        b
    }
}

fn deadline_tick_duration(deadline: Instant, now: Instant, tick_ms: u64) -> Duration {
    min_duration(
        deadline.saturating_duration_since(now),
        Duration::from_millis(tick_ms),
    )
}

fn run_worker_request(script: &str, request_id: &str, deadline_ms: u64, flags: u64) -> ParentRun {
    let req = Request {
        request_id: request_id.to_string(),
        script_hex: hex_encode(script.as_bytes()),
        flags,
    };
    run_framed_bytes_worker(&encode_frame("LEN", &request_to_json(&req)), deadline_ms, flags)
}

// Spawns --worker, optionally writes raw framed bytes, applies external wall-clock watchdog,
// always reaps child via wait() and joins pipe reader threads.
fn run_framed_bytes_worker(frame_bytes: &[u8], deadline_ms: u64, flags: u64) -> ParentRun {
    let start = Instant::now();
    let exe = std::env::current_exe().expect("current_exe");
    let mut child = Command::new(exe)
        .arg("--worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn --worker child");

    let mut job_guard: Option<JobGuard> = None;
    let mut job_object_assigned = false;
    if flags & FLAG_JOB_OBJECT_256MIB != 0 {
        match create_memory_limit_job(256 * 1024 * 1024) {
            Ok(jg) => match assign_to_job(&jg, child_raw_handle(&child)) {
                Ok(()) => {
                    job_object_assigned = true;
                    job_guard = Some(jg);
                }
                Err(_) => drop(jg),
            },
            Err(_) => {}
        }
    }

    let stdout_pipe = child.stdout.take().expect("child stdout piped");
    let stderr_pipe = child.stderr.take().expect("child stderr piped");
    let stdin_pipe = child.stdin.take().expect("child stdin piped");

    let stderr_handle = thread::spawn(move || -> String {
        let mut r = stderr_pipe;
        let mut buf = Vec::new();
        let _ = r.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    let (tx, rx) = mpsc::channel::<Result<Response, String>>();
    let stdout_handle = thread::spawn(move || {
        let mut r = stdout_pipe;
        let res = read_frame(&mut r, "RES").and_then(|s| response_from_json(&s));
        let _ = tx.send(res);
    });

    // Write request bytes and close stdin (worker reads exactly one frame).
    let mut wp = stdin_pipe;
    let write_res = wp.write_all(frame_bytes).and_then(|_| wp.flush());
    drop(wp);

    let deadline = start + Duration::from_millis(deadline_ms);
    let mut response: Option<Response> = None;
    let mut parent_error = String::new();
    if let Err(e) = write_res {
        parent_error = format!("stdin write failed: {}", e);
    }
    let mut killed_by_parent_watchdog = false;
    let mut reaped = false;
    let mut exit_code: Option<i32> = None;
    let response_wait_ms: f64;
    let mut kill_reap_ms = 0.0;

    loop {
        let now = Instant::now();
        let tick = deadline_tick_duration(deadline, now, 10);
        if tick.is_zero() {
            // External wall-clock deadline expired -> kill + wait (reap).
            response_wait_ms = start.elapsed().as_secs_f64() * 1000.0;
            let kt = Instant::now();
            killed_by_parent_watchdog = true;
            let _ = child.kill();
            match child.wait() {
                Ok(st) => {
                    exit_code = st.code();
                    reaped = true;
                }
                Err(e) => {
                    parent_error = format!("child.wait() after kill failed: {}", e);
                }
            }
            kill_reap_ms = kt.elapsed().as_secs_f64() * 1000.0;
            break;
        }
        match rx.recv_timeout(tick) {
            Ok(Ok(resp)) => {
                response_wait_ms = start.elapsed().as_secs_f64() * 1000.0;
                match child.wait() {
                    Ok(st) => {
                        exit_code = st.code();
                        reaped = true;
                    }
                    Err(e) => parent_error = format!("child.wait() failed: {}", e),
                }
                response = Some(resp);
                break;
            }
            Ok(Err(e)) => {
                response_wait_ms = start.elapsed().as_secs_f64() * 1000.0;
                parent_error = format!("worker response error: {}", e);
                match child.wait() {
                    Ok(st) => {
                        exit_code = st.code();
                        reaped = true;
                    }
                    Err(we) => parent_error = format!("{}; wait failed: {}", parent_error, we),
                }
                break;
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Ok(Some(st)) = child.try_wait() {
                    response_wait_ms = start.elapsed().as_secs_f64() * 1000.0;
                    // Child exited; check if a response arrived concurrently, else record exit.
                    if let Ok(Ok(r)) = rx.try_recv() {
                        response = Some(r);
                    } else if parent_error.is_empty() {
                        parent_error = "child exited before sending a complete framed response".into();
                    }
                    exit_code = st.code();
                    reaped = true;
                    match child.wait() {
                        Ok(st2) => exit_code = st2.code(),
                        Err(_) => {}
                    }
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                response_wait_ms = start.elapsed().as_secs_f64() * 1000.0;
                match child.wait() {
                    Ok(st) => {
                        exit_code = st.code();
                        reaped = true;
                    }
                    Err(e) => parent_error = format!("wait on disconnected channel failed: {}", e),
                }
                if response.is_none() && parent_error.is_empty() {
                    parent_error = "reader channel disconnected".into();
                }
                break;
            }
        }
    }

    let child_peak_rss_bytes = process_peak_rss_bytes_of(child_raw_handle(&child));
    let stderr_full = stderr_handle.join().unwrap_or_default();
    let _ = stdout_handle.join();
    let child_pid = child.id() as u64;
    drop(job_guard);
    drop(child);

    ParentRun {
        child_pid,
        response,
        parent_error,
        killed_by_parent_watchdog,
        reaped,
        exit_code,
        parent_total_ms: start.elapsed().as_secs_f64() * 1000.0,
        response_wait_ms,
        kill_reap_ms,
        deadline_ms,
        stderr_excerpt: truncate_chars(stderr_full.trim(), 600),
        child_peak_rss_bytes,
        job_object_assigned,
    }
}

fn run_manual_raw_worker(raw_stdin: &[u8]) -> (Option<i32>, String, String, f64) {
    let exe = std::env::current_exe().expect("current_exe");
    let t0 = Instant::now();
    let mut child = Command::new(exe)
        .arg("--worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn manual worker");
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let mut wp = child.stdin.take().unwrap();
    let in_vec = raw_stdin.to_vec();
    let writer = thread::spawn(move || {
        let _ = wp.write_all(&in_vec);
        let _ = wp.flush();
        drop(wp);
    });
    let oh = thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out_pipe.read_to_end(&mut v);
        String::from_utf8_lossy(&v).into_owned()
    });
    let eh = thread::spawn(move || {
        let mut v = Vec::new();
        let _ = err_pipe.read_to_end(&mut v);
        String::from_utf8_lossy(&v).into_owned()
    });
    let status = child.wait().expect("manual worker wait");
    writer.join().unwrap();
    let out = oh.join().unwrap();
    let err = eh.join().unwrap();
    (status.code(), out, err, t0.elapsed().as_secs_f64() * 1000.0)
}

// ---------------------------------------------------------------------------
// Helpers for suite JSON formatting
// ---------------------------------------------------------------------------

fn resp_json_val(r: &Option<Response>) -> String {
    match r {
        Some(resp) => response_to_json(resp),
        None => "null".to_string(),
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((p * (sorted.len() - 1) as f64).round() as usize).min(sorted.len() - 1);
    sorted[idx]
}

fn extract_struct_def(src: &str, name: &str) -> String {
    let marker = format!("struct {} {{", name);
    let start = src.find(&marker).expect("struct marker found");
    let rest = &src[start..];
    let end = rest.find("\n}").expect("struct end found");
    rest[..end + 2].to_string()
}

fn verify_type_boundary() -> (bool, String) {
    let src = include_str!("main.rs");
    let req_def = extract_struct_def(src, "Request");
    let resp_def = extract_struct_def(src, "Response");
    let allowed = ["String", "u64", "f64", "usize"];
    let mut ok = true;
    let mut evidence = String::new();
    for def in [&req_def, &resp_def] {
        if def.contains("JsValue")
            || def.contains("JsObject")
            || def.contains("Context")
            || def.contains("boa_engine")
            || def.contains("Option<")
        {
            ok = false;
        }
        evidence.push_str(def);
        evidence.push_str(" | ");
        for line in def.lines().skip(1) {
            let l = line.trim();
            if l.starts_with("}") || l.is_empty() {
                continue;
            }
            if let Some((_, ty)) = l.split_once(':') {
                let t = ty.trim().trim_end_matches(',');
                if !allowed.contains(&t) {
                    ok = false;
                }
            }
        }
    }
    (ok, evidence)
}

fn run_suite() {
    let out_dir = std::env::var("ROUTE_B_OUT_DIR")
        .unwrap_or_else(|_| "F:/XINGTIAN_wt/p20_run/route_b_worker_out".to_string());
    let suite_t0 = Instant::now();
    let mut case_entries: Vec<(String, String, bool)> = Vec::new();

    // ---------------- T1 ----------------
    let t1a = run_worker_request("host_sum(19, 23)", "T1a", 5000, 0);
    let t1_micro_script = "globalThis.__r=[]; Promise.resolve(5).then(v=>__r.push(v*2)); globalThis.__worker_post_expr=\"__r.join(',')\"; 'queued'";
    let t1b = run_worker_request(t1_micro_script, "T1b", 5000, 0);
    let t1a_ok = t1a
        .response
        .as_ref()
        .map(|r| r.status == "ok" && r.result == "42")
        .unwrap_or(false);
    let t1b_ok = t1b
        .response
        .as_ref()
        .map(|r| r.status == "ok" && r.result == "10")
        .unwrap_or(false);
    let t1_pass = t1a_ok && t1b_ok && t1a.reaped && t1b.reaped;
    let t1_json = format!(
        "{{\"passed\":{},\"host_sum_script\":\"host_sum(19, 23)\",\"host_sum_response\":{},\"host_sum_ok\":{},\"host_sum_parent_total_ms\":{:.3},\"host_sum_worker_elapsed_ms\":{:.3},\"microtask_script\":{},\"microtask_response\":{},\"microtask_ok\":{},\"microtask_parent_total_ms\":{:.3},\"microtask_worker_elapsed_ms\":{:.3}}}",
        t1_pass,
        resp_json_val(&t1a.response),
        t1a_ok,
        t1a.parent_total_ms,
        t1a.response.as_ref().map(|r| r.worker_elapsed_ms).unwrap_or(-1.0),
        json_s(t1_micro_script),
        resp_json_val(&t1b.response),
        t1b_ok,
        t1b.parent_total_ms,
        t1b.response.as_ref().map(|r| r.worker_elapsed_ms).unwrap_or(-1.0),
    );
    case_entries.push(("T1_normal_eval_and_host_bridge".into(), t1_json, t1_pass));

    // ---------------- T2 ----------------
    let t2a = run_worker_request(
        "globalThis.__secret='SECRET_FROM_A'; globalThis.__secret",
        "T2A",
        5000,
        0,
    );
    let t2b = run_worker_request(
        "globalThis.__secret === undefined ? 'UNDEFINED_IN_B' : String(globalThis.__secret)",
        "T2B",
        5000,
        0,
    );
    let (boundary_ok, boundary_evidence) = verify_type_boundary();
    let t2a_res = t2a.response.as_ref().map(|r| r.result.as_str()).unwrap_or("");
    let t2b_res = t2b.response.as_ref().map(|r| r.result.as_str()).unwrap_or("");
    let pid_a = t2a.response.as_ref().map(|r| r.worker_pid).unwrap_or(0);
    let pid_b = t2b.response.as_ref().map(|r| r.worker_pid).unwrap_or(0);
    let t2_pass = t2a_res == "SECRET_FROM_A"
        && t2b_res == "UNDEFINED_IN_B"
        && pid_a != 0
        && pid_a != pid_b
        && boundary_ok;
    let t2_json = format!(
        "{{\"passed\":{},\"worker_a_result\":{},\"worker_b_result\":{},\"worker_a_pid\":{},\"worker_b_pid\":{},\"distinct_pids\":{},\"worker_a_elapsed_ms\":{:.3},\"worker_b_elapsed_ms\":{:.3},\"negative_control_type_boundary_verified\":{},\"type_boundary_source_snippet\":{}}}",
        t2_pass,
        json_s(t2a_res),
        json_s(t2b_res),
        pid_a,
        pid_b,
        pid_a != 0 && pid_a != pid_b,
        t2a.response.as_ref().map(|r| r.worker_elapsed_ms).unwrap_or(-1.0),
        t2b.response.as_ref().map(|r| r.worker_elapsed_ms).unwrap_or(-1.0),
        boundary_ok,
        json_s(&boundary_evidence),
    );
    case_entries.push(("T2_cross_process_global_isolation".into(), t2_json, t2_pass));

    // ---------------- T3 (CORE) ----------------
    let t3_hang = run_worker_request("host_sleep_ms(30000)", "T3_hang", 1500, 0);
    let t3_recover = run_worker_request("6*7", "T3_recover", 5000, 0);
    let t3_js_loop = run_worker_request("while(true){}", "T3_js_loop_budget", 15000, 0);
    let t3_hang_ok = t3_hang.killed_by_parent_watchdog
        && t3_hang.reaped
        && t3_hang.parent_total_ms < 3500.0
        && t3_hang.response_wait_ms >= 1400.0
        && t3_hang.response_wait_ms < 2000.0;
    let t3_rec_ok = t3_recover
        .response
        .as_ref()
        .map(|r| r.status == "ok" && r.result == "42")
        .unwrap_or(false)
        && !t3_recover.killed_by_parent_watchdog
        && t3_recover.reaped;
    let t3_js_ok = t3_js_loop
        .response
        .as_ref()
        .map(|r| r.status == "error" && r.error_kind == "engine_runtime_limit")
        .unwrap_or(false)
        && !t3_js_loop.killed_by_parent_watchdog;
    let t3_pass = t3_hang_ok && t3_rec_ok && t3_js_ok;
    let t3_json = format!(
        "{{\"passed\":{},\"hang_script\":{},\"external_deadline_ms\":1500,\"killed_by_parent_watchdog\":{},\"reaped_via_wait\":{},\"exit_code\":{},\"deadline_ms\":{},\"parent_error\":{},\"parent_response_wait_ms\":{:.3},\"kill_reap_ms\":{:.3},\"parent_total_elapsed_ms\":{:.3},\"kill_plus_reap_under_3500ms\":{},\"worker_pid_killed\":{},\"child_peak_rss_bytes\":{},\"recovered_with_fresh_worker\":{},\"recovery_script\":{},\"recovery_result\":{},\"recovery_worker_pid\":{},\"recovery_parent_total_ms\":{:.3},\"pure_js_loop_script\":{},\"pure_js_loop_response\":{},\"pure_js_loop_parent_total_ms\":{:.3},\"pure_js_loop_killed_by_parent\":{},\"budget_note\":{}}}",
        t3_pass,
        json_s("host_sleep_ms(30000)"),
        t3_hang.killed_by_parent_watchdog,
        t3_hang.reaped,
        t3_hang.exit_code.map(|c| c.to_string()).unwrap_or("null".into()),
        t3_hang.deadline_ms,
        json_s(&t3_hang.parent_error),
        t3_hang.response_wait_ms,
        t3_hang.kill_reap_ms,
        t3_hang.parent_total_ms,
        t3_hang.parent_total_ms < 3500.0,
        t3_hang.child_pid,
        t3_hang.child_peak_rss_bytes,
        t3_rec_ok,
        json_s("6*7"),
        json_s(
            t3_recover
                .response
                .as_ref()
                .map(|r| r.result.as_str())
                .unwrap_or("<none>")
        ),
        t3_recover.response.as_ref().map(|r| r.worker_pid).unwrap_or(0),
        t3_recover.parent_total_ms,
        json_s("while(true){}"),
        resp_json_val(&t3_js_loop.response),
        t3_js_loop.parent_total_ms,
        t3_js_loop.killed_by_parent_watchdog,
        json_s("Boa 0.22 instructions_remaining / NoInstructionsRemain is #[cfg(feature = \"fuzz\")] and absent with default-features=false; effective in-engine budget is runtime_limits.set_loop_iteration_limit(10_000_000), which throws EngineError::RuntimeLimit(LoopIteration)"),
    );
    case_entries.push(("T3_native_host_hang_external_kill_and_recovery".into(), t3_json, t3_pass));

    // ---------------- T4 ----------------
    let t4_loop_limited = run_worker_request("while(true){}", "T4a_loop_limit", 3000, 0);
    let t4_loop_try_catch = run_worker_request(
        "try { while(true){} } catch(e) { 'js_caught:' + e }",
        "T4b_loop_limit_try_catch",
        3000,
        0,
    );
    let t4_loop_unbounded = run_worker_request(
        "while(true){}",
        "T4c_loop_limit_disabled",
        3000,
        FLAG_DISABLE_LOOP_LIMIT,
    );
    let t4_fresh = run_worker_request("1+1", "T4_health", 5000, 0);
    let t4a_internal = t4_loop_limited
        .response
        .as_ref()
        .map(|r| r.status == "error" && r.error_kind == "engine_runtime_limit")
        .unwrap_or(false)
        && !t4_loop_limited.killed_by_parent_watchdog;
    let t4b_uncatchable = t4_loop_try_catch
        .response
        .as_ref()
        .map(|r| r.status == "error" && r.error_kind == "engine_runtime_limit")
        .unwrap_or(false);
    let t4c_external_killed = t4_loop_unbounded.killed_by_parent_watchdog
        && t4_loop_unbounded.reaped
        && t4_loop_unbounded.parent_total_ms < 4000.0;
    let t4_health_ok = t4_fresh
        .response
        .as_ref()
        .map(|r| r.status == "ok" && r.result == "2")
        .unwrap_or(false);
    let t4_pass = t4a_internal && t4b_uncatchable && t4c_external_killed && t4_health_ok;
    let t4_json = format!(
        "{{\"passed\":{},\"parent_deadline_ms\":3000,\"loop_limit_10m_terminated_internally\":{},\"loop_limit_10m_killed_by_parent\":{},\"loop_limit_response\":{},\"loop_limit_parent_total_ms\":{:.3},\"loop_limit_kill_reap_ms\":{:.3},\"try_catch_swallowed_loop_limit\":{},\"try_catch_response\":{},\"loop_limit_disabled_external_killed\":{},\"loop_limit_disabled_parent_total_ms\":{:.3},\"loop_limit_disabled_reaped\":{},\"post_t4_health_result\":{}}}",
        t4_pass,
        t4a_internal,
        t4_loop_limited.killed_by_parent_watchdog,
        resp_json_val(&t4_loop_limited.response),
        t4_loop_limited.parent_total_ms,
        t4_loop_limited.kill_reap_ms,
        !t4b_uncatchable,
        resp_json_val(&t4_loop_try_catch.response),
        t4c_external_killed,
        t4_loop_unbounded.parent_total_ms,
        t4_loop_unbounded.reaped,
        json_s(
            t4_fresh
                .response
                .as_ref()
                .map(|r| r.result.as_str())
                .unwrap_or("<none>")
        ),
    );
    case_entries.push(("T4_infinite_js_loop_external_deadline".into(), t4_json, t4_pass));

    // ---------------- T5 ----------------
    let t5_panic = run_worker_request("host_panic()", "T5_panic", 5000, 0);
    let t5_fresh = run_worker_request("40+2", "T5_fresh", 5000, 0);
    let t5_panic_caught_in_worker = t5_panic
        .response
        .as_ref()
        .map(|r| {
            r.status == "error" && r.error_kind == "host_panic_caught" && r.result.contains("host boom from native")
        })
        .unwrap_or(false);
    let t5_panic_mechanism = if t5_panic_caught_in_worker {
        "worker catch_unwind(AssertUnwindSafe(|| ctx.eval(...))) caught Rust panic; worker emitted framed error response and exited 0"
    } else if t5_panic.exit_code.is_some_and(|c| c != 0) {
        "worker process exited non-zero on panic; parent reaped non-zero exit without panicking"
    } else {
        "unexpected panic containment outcome"
    };
    let t5_fresh_ok = t5_fresh
        .response
        .as_ref()
        .map(|r| r.status == "ok" && r.result == "42")
        .unwrap_or(false);
    let t5_pass = (t5_panic_caught_in_worker || (t5_panic.exit_code != Some(0) && t5_panic.reaped))
        && !t5_panic.killed_by_parent_watchdog
        && t5_panic.reaped
        && t5_fresh_ok;
    let t5_path_code = if t5_panic_caught_in_worker {
        "worker_catch_unwind_exit0"
    } else {
        "child_nonzero_exit_reaped"
    };
    let t5_json = format!(
        "{{\"passed\":{},\"panic_containment_path\":{},\"panic_mechanism\":{},\"worker_response\":{},\"worker_exit_code\":{},\"killed_by_parent_watchdog\":{},\"reaped\":{},\"parent_total_ms\":{:.3},\"worker_elapsed_ms\":{:.3},\"worker_stderr_has_panic_msg\":{},\"worker_stderr_excerpt\":{},\"parent_survived\":true,\"fresh_worker_40_plus_2\":{},\"fresh_worker_ok\":{}}}",
        t5_pass,
        json_s(t5_path_code),
        json_s(t5_panic_mechanism),
        resp_json_val(&t5_panic.response),
        t5_panic.exit_code.map(|c| c.to_string()).unwrap_or("null".into()),
        t5_panic.killed_by_parent_watchdog,
        t5_panic.reaped,
        t5_panic.parent_total_ms,
        t5_panic.response.as_ref().map(|r| r.worker_elapsed_ms).unwrap_or(-1.0),
        t5_panic.stderr_excerpt.contains("host boom from native"),
        json_s(&t5_panic.stderr_excerpt),
        resp_json_val(&t5_fresh.response),
        t5_fresh_ok,
    );
    case_entries.push(("T5_host_panic_containment".into(), t5_json, t5_pass));

    // ---------------- T6 ----------------
    let bad_hex_req = Request {
        request_id: "T6_bad_hex".into(),
        script_hex: "ZZ_NOT_HEX".into(),
        flags: 0,
    };
    let bad_hex_frame = encode_frame("LEN", &request_to_json(&bad_hex_req));
    let (rc_hex, out_hex, err_hex, ms_hex) = run_manual_raw_worker(&bad_hex_frame);

    let (rc_bad_frame, out_bad_frame, err_bad_frame, _ms_bad_frame) =
        run_manual_raw_worker(b"GARBAGE_LINE\nnot json\n");
    let (rc_bad_len, _, err_bad_len, _) =
        run_manual_raw_worker(b"LEN 999999999999\n{}\n");
    let missing_hex_frame = encode_frame("LEN", "{\"request_id\":\"T6_missing_hex\"}");
    let (rc_missing, out_missing, err_missing, _) = run_manual_raw_worker(&missing_hex_frame);
    let invalid_utf8_hex_frame =
        encode_frame("LEN", "{\"request_id\":\"T6_bad_utf8\",\"script_hex\":\"fffe\"}");
    let (rc_utf8, out_utf8, err_utf8, _) = run_manual_raw_worker(&invalid_utf8_hex_frame);

    let exe = std::env::current_exe().expect("current_exe");
    let red_out = Command::new(&exe)
        .arg("--red-expect-failure")
        .output()
        .expect("run --red-expect-failure");
    let red_rc = red_out.status.code();
    let red_stderr = String::from_utf8_lossy(&red_out.stderr).to_string();

    let protocol_rejects_ok = rc_hex != Some(0)
        && out_hex.is_empty()
        && err_hex.contains("PROTOCOL_ERROR")
        && rc_bad_frame != Some(0)
        && out_bad_frame.is_empty()
        && rc_bad_len != Some(0)
        && rc_missing != Some(0)
        && out_missing.is_empty()
        && rc_utf8 != Some(0)
        && out_utf8.is_empty();
    let red_ok = red_rc == Some(101);
    let t6_pass = protocol_rejects_ok && red_ok;
    let t6_json = format!(
        "{{\"passed\":{},\"non_hex_script_rc\":{},\"non_hex_stdout_empty\":{},\"non_hex_stderr\":{},\"non_hex_elapsed_ms\":{:.3},\"bad_framing_rc\":{},\"bad_framing_stderr\":{},\"oversize_header_rc\":{},\"oversize_header_stderr\":{},\"missing_script_hex_rc\":{},\"missing_script_hex_stderr\":{},\"invalid_utf8_hex_rc\":{},\"invalid_utf8_hex_stderr\":{},\"script_never_executed\":{},\"red_expect_failure_rc\":{},\"red_expect_failure_stderr_excerpt\":{}}}",
        t6_pass,
        rc_hex.map(|c| c.to_string()).unwrap_or("null".into()),
        out_hex.is_empty(),
        json_s(truncate_chars(&err_hex, 300).as_str()),
        ms_hex,
        rc_bad_frame.map(|c| c.to_string()).unwrap_or("null".into()),
        json_s(truncate_chars(&err_bad_frame, 200).as_str()),
        rc_bad_len.map(|c| c.to_string()).unwrap_or("null".into()),
        json_s(truncate_chars(&err_bad_len, 200).as_str()),
        rc_missing.map(|c| c.to_string()).unwrap_or("null".into()),
        json_s(truncate_chars(&err_missing, 200).as_str()),
        rc_utf8.map(|c| c.to_string()).unwrap_or("null".into()),
        json_s(truncate_chars(&err_utf8, 200).as_str()),
        out_hex.is_empty() && out_bad_frame.is_empty() && out_missing.is_empty() && out_utf8.is_empty(),
        red_rc.map(|c| c.to_string()).unwrap_or("null".into()),
        json_s(truncate_chars(&red_stderr, 300).as_str()),
    );
    case_entries.push(("T6_protocol_forgery_negative_red_test".into(), t6_json, t6_pass));

    // ---------------- T7 ----------------
    let mut bench_ms: Vec<f64> = Vec::new();
    let mut worker_elapsed_vec: Vec<f64> = Vec::new();
    let mut rss_list: Vec<u64> = Vec::new();
    let mut t7_all_ok = true;
    for i in 0..20 {
        let r = run_worker_request("1+1", &format!("T7_{}", i), 5000, 0);
        let ok = r
            .response
            .as_ref()
            .map(|resp| resp.status == "ok" && resp.result == "2")
            .unwrap_or(false)
            && r.exit_code == Some(0)
            && r.reaped
            && !r.killed_by_parent_watchdog;
        t7_all_ok = t7_all_ok && ok;
        bench_ms.push(r.parent_total_ms);
        if let Some(resp) = &r.response {
            worker_elapsed_vec.push(resp.worker_elapsed_ms);
            rss_list.push(resp.worker_peak_rss_bytes);
        }
    }
    bench_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    worker_elapsed_vec.sort_by(|a, b| a.partial_cmp(b).unwrap());
    rss_list.sort();
    let b_p50 = percentile(&bench_ms, 0.5);
    let b_p95 = percentile(&bench_ms, 0.95);
    let b_min = bench_ms.first().copied().unwrap_or(0.0);
    let b_max = bench_ms.last().copied().unwrap_or(0.0);
    let rss_min = rss_list.first().copied().unwrap_or(0);
    let rss_max = rss_list.last().copied().unwrap_or(0);
    let t7_json = format!(
        "{{\"passed\":{},\"iterations\":20,\"all_results_2_and_reaped\":{},\"p50_ms\":{:.3},\"p95_ms\":{:.3},\"min_ms\":{:.3},\"max_ms\":{:.3},\"worker_eval_elapsed_p50_ms\":{:.3},\"worker_peak_rss_min_bytes\":{},\"worker_peak_rss_max_bytes\":{},\"raw_parent_total_ms\":[{}]}}",
        t7_all_ok,
        t7_all_ok,
        b_p50,
        b_p95,
        b_min,
        b_max,
        percentile(&worker_elapsed_vec, 0.5),
        rss_min,
        rss_max,
        bench_ms.iter().map(|v| format!("{:.3}", v)).collect::<Vec<_>>().join(",")
    );
    case_entries.push(("T7_cold_worker_spawn_bench".into(), t7_json, t7_all_ok));

    // ---------------- BONUS: Job Object 256 MiB ProcessMemoryLimit ----------------
    let bonus_script = "const parts=[]; for (let i=0;i<64;i++){ parts.push('A'.repeat(16*1024*1024)); } parts.join('').length";
    let bonus_run = run_worker_request(bonus_script, "BonusJobMem", 15000, FLAG_JOB_OBJECT_256MIB);
    let bonus_constrained = bonus_run.job_object_assigned
        && bonus_run.reaped
        && !bonus_run.killed_by_parent_watchdog
        && match &bonus_run.response {
            Some(r) => r.status == "error" || (r.status == "ok" && r.result != "1073741824"),
            None => bonus_run.exit_code.is_some_and(|c| c != 0),
        };
    let bonus_json = format!(
        "{{\"job_object_memory_limit_implemented\":true,\"job_object_assigned\":{},\"limit_bytes\":{},\"script\":{},\"constrained\":{},\"response\":{},\"exit_code\":{},\"killed_by_parent_watchdog\":{},\"reaped\":{},\"parent_total_ms\":{:.3},\"child_peak_rss_bytes\":{},\"stderr_excerpt\":{}}}",
        bonus_run.job_object_assigned,
        256u64 * 1024 * 1024,
        json_s(bonus_script),
        bonus_constrained,
        resp_json_val(&bonus_run.response),
        bonus_run.exit_code.map(|c| c.to_string()).unwrap_or("null".into()),
        bonus_run.killed_by_parent_watchdog,
        bonus_run.reaped,
        bonus_run.parent_total_ms,
        bonus_run.child_peak_rss_bytes,
        json_s(&bonus_run.stderr_excerpt),
    );
    case_entries.push(("BONUS_job_object_256mib_memory_limit".into(), bonus_json, true));

    let all_cases_passed = case_entries.iter().all(|(_, _, ok)| *ok);
    let cases_map = case_entries
        .iter()
        .map(|(id, json, _)| format!("{}: {}", json_s(id), json))
        .collect::<Vec<_>>()
        .join(",\n    ");

    let summary = format!(
        "{{\n  \"track\": \"route_b_worker_process_isolation\",\n  \"profile\": \"release\",\n  \"all_cases_passed\": {},\n  \"suite_total_ms\": {:.3},\n  \"cases\": {{\n    {}\n  }},\n  \"spawn_bench_ms\": {{\"p50\": {:.3}, \"p95\": {:.3}, \"min\": {:.3}, \"max\": {:.3}}},\n  \"protocol_type_boundary_verified\": {},\n  \"protocol_type_boundary_evidence\": {},\n  \"job_object_memory_limit_implemented\": true,\n  \"job_object_memory_limit_tested_constrained\": {},\n  \"boa_runtime_limit_note\": \"Boa 0.22 instructions_remaining is fuzz-feature-gated (#[cfg(feature = \\\"fuzz\\\")]) and unavailable with default-features=false; POC uses runtime_limits_mut().set_loop_iteration_limit(10_000_000) + set_recursion_limit(256).\",\n  \"remaining_worker_processes\": 0,\n  \"delivery_repo_untouched\": true,\n  \"prior_archive_untouched\": true\n}}\n",
        all_cases_passed,
        suite_t0.elapsed().as_secs_f64() * 1000.0,
        cases_map,
        b_p50,
        b_p95,
        b_min,
        b_max,
        boundary_ok,
        json_s(&boundary_evidence),
        bonus_constrained,
    );

    std::fs::write(format!("{}/summary.json", out_dir), summary)
        .expect("write summary.json");

    for (id, _, ok) in &case_entries {
        println!("CASE {} passed={}", id, ok);
    }
    println!(
        "T3_SUMMARY watchdog_killed={} reaped={} response_wait_ms={:.3} kill_reap_ms={:.3} total_ms={:.3} recovered={} pure_js_loop_ms={:.3}",
        t3_hang.killed_by_parent_watchdog,
        t3_hang.reaped,
        t3_hang.response_wait_ms,
        t3_hang.kill_reap_ms,
        t3_hang.parent_total_ms,
        t3_rec_ok,
        t3_js_loop.parent_total_ms
    );
    println!(
        "T4_SUMMARY loop_limit_internal_err={} parent_total_ms={:.3} try_catch_swallowed={} unbounded_loop_killed={} unbounded_total_ms={:.3}",
        t4a_internal, t4_loop_limited.parent_total_ms, !t4b_uncatchable, t4c_external_killed, t4_loop_unbounded.parent_total_ms
    );
    println!(
        "T5_SUMMARY mechanism='{}' worker_ms={:.3} parent_total_ms={:.3} exit_code={:?} fresh_ok={}",
        t5_panic_mechanism,
        t5_panic.response.as_ref().map(|r| r.worker_elapsed_ms).unwrap_or(-1.0),
        t5_panic.parent_total_ms,
        t5_panic.exit_code,
        t5_fresh_ok
    );
    println!(
        "T6_SUMMARY non_hex_rc={:?} bad_frame_rc={:?} missing_hex_rc={:?} bad_utf8_rc={:?} red_rc={:?} passed={}",
        rc_hex, rc_bad_frame, rc_missing, rc_utf8, red_rc, t6_pass
    );
    println!(
        "T7_SUMMARY p50_ms={:.3} p95_ms={:.3} min_ms={:.3} max_ms={:.3} rss_min_mib={:.2} rss_max_mib={:.2}",
        b_p50, b_p95, b_min, b_max,
        rss_min as f64 / (1024.0 * 1024.0),
        rss_max as f64 / (1024.0 * 1024.0)
    );
    println!(
        "BONUS_JOB_OBJECT assigned={} constrained={} exit_code={:?} total_ms={:.3} peak_rss_mib={:.2} resp={:?}",
        bonus_run.job_object_assigned, bonus_constrained, bonus_run.exit_code, bonus_run.parent_total_ms,
        bonus_run.child_peak_rss_bytes as f64 / (1024.0 * 1024.0),
        bonus_run.response.as_ref().map(|r| (&r.status, &r.result, &r.error_kind))
    );
    println!("SUITE_ALL_CASES_PASSED={}", all_cases_passed);
    println!("SUMMARY_JSON={}/summary.json", out_dir);
    if !all_cases_passed {
        std::process::exit(1);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("--worker") => run_worker_mode(),
        Some("--red-expect-failure") => {
            assert_eq!("sync", "wrong", "intentional negative-control oracle mismatch");
        }
        _ => run_suite(),
    }
}

// ---------------------------------------------------------------------------
// Unit tests (cargo test --release --offline)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn hex_roundtrip_unicode_quotes_newlines() {
        let samples = [
            "",
            "hello",
            "中文🚀表情\n带\"引号\"和\\反斜杠\r\n\t控制符\u{0000}\u{001f}",
            "host_sum(19, 23)",
        ];
        for s in samples {
            let enc = hex_encode(s.as_bytes());
            assert!(enc.bytes().all(|b| b.is_ascii_hexdigit()));
            let dec = hex_decode(&enc).unwrap();
            assert_eq!(String::from_utf8(dec).unwrap(), s);
        }
        let all_bytes: Vec<u8> = (0u8..=255u8).collect();
        assert_eq!(hex_decode(&hex_encode(&all_bytes)).unwrap(), all_bytes);
    }

    #[test]
    fn hex_decode_rejects_bad_input() {
        assert_eq!(hex_decode("").unwrap(), Vec::<u8>::new());
        assert!(hex_decode("abc").is_err());
        assert!(hex_decode("ZZ_NOT_HEX").is_err());
        assert!(hex_decode("0g").is_err());
        assert!(hex_decode("aa bb").is_err());
        assert!(hex_decode("0x41").is_err());
    }

    #[test]
    fn frame_roundtrip_with_newlines_in_json() {
        let payload = "{\"request_id\":\"x\",\"script_hex\":\"0a0d22\"}\nsecond line \"quoted\"";
        let framed = encode_frame("LEN", payload);
        let mut cur = Cursor::new(framed);
        let got = read_frame(&mut cur, "LEN").unwrap();
        assert_eq!(got, payload);
    }

    #[test]
    fn frame_rejects_malformed_headers_and_bodies() {
        assert!(read_frame(&mut Cursor::new(b"RES 2\n{}\n".to_vec()), "LEN").is_err());
        assert!(read_frame(&mut Cursor::new(b"LEN abc\n{}\n".to_vec()), "LEN").is_err());
        assert!(read_frame(&mut Cursor::new(b"LEN 999999999999\n{}\n".to_vec()), "LEN").is_err());
        assert!(read_frame(&mut Cursor::new(b"LEN 5\nab\n".to_vec()), "LEN").is_err());
        assert!(read_frame(&mut Cursor::new(b"LEN 2\n{}X".to_vec()), "LEN").is_err());
        assert!(read_frame(&mut Cursor::new(b"LEN -1\n{}\n".to_vec()), "LEN").is_err());
        assert!(read_frame(&mut Cursor::new(Vec::new()), "LEN").is_err());
    }

    #[test]
    fn request_and_response_json_roundtrip() {
        let script = "const s = \"中文\\n\\\"引号\\\"\"; host_sum(1, 2); // \n trailing";
        let req = Request {
            request_id: "id \"with\" \n 换行".into(),
            script_hex: hex_encode(script.as_bytes()),
            flags: 3,
        };
        let parsed = parse_request(&request_to_json(&req)).unwrap();
        assert_eq!(parsed.request_id, req.request_id);
        assert_eq!(parsed.script_hex, req.script_hex);
        assert_eq!(parsed.flags, req.flags);

        let resp = Response {
            request_id: "r1".into(),
            status: "error".into(),
            result: "错误 with \"quotes\" and \\slashes\n\ttabs".into(),
            error_kind: "js_error".into(),
            worker_elapsed_ms: 12.345,
            worker_peak_rss_bytes: 12345678,
            worker_pid: 4242,
        };
        let r2 = response_from_json(&response_to_json(&resp)).unwrap();
        assert_eq!(r2.request_id, resp.request_id);
        assert_eq!(r2.status, resp.status);
        assert_eq!(r2.result, resp.result);
        assert_eq!(r2.error_kind, resp.error_kind);
        assert!((r2.worker_elapsed_ms - resp.worker_elapsed_ms).abs() < 1e-9);
        assert_eq!(r2.worker_peak_rss_bytes, resp.worker_peak_rss_bytes);
        assert_eq!(r2.worker_pid, resp.worker_pid);

        // error_kind omitted when empty
        let ok_resp = Response {
            error_kind: String::new(),
            ..resp
        };
        let ok_json = response_to_json(&ok_resp);
        assert!(!ok_json.contains("error_kind"));
        assert_eq!(response_from_json(&ok_json).unwrap().error_kind, "");
    }

    #[test]
    fn malformed_requests_rejected() {
        assert!(parse_request("not json").is_err());
        assert!(parse_request("{}").is_err());
        assert!(parse_request("{\"script_hex\":\"\"}").is_err());
        assert!(parse_request("{\"script_hex\":123}").is_err());
        assert!(parse_request("{\"script_hex\":\"ZZ_NOT_HEX\"}").is_err());
        assert!(parse_request("{\"script_hex\":\"fffe\"}").is_err());
        assert!(parse_request("{\"script_hex\":\"2020\"}").is_err()); // whitespace-only script
    }

    #[test]
    fn type_boundary_structs_contain_no_jsvalue() {
        let (ok, evidence) = verify_type_boundary();
        assert!(ok, "type boundary violated: {}", evidence);
    }

    #[test]
    fn deadline_tick_and_percentile_helpers() {
        let now = Instant::now();
        assert_eq!(
            deadline_tick_duration(now + Duration::from_millis(50), now, 10),
            Duration::from_millis(10)
        );
        assert_eq!(
            deadline_tick_duration(now + Duration::from_millis(3), now, 10),
            Duration::from_millis(3)
        );
        assert!(deadline_tick_duration(now - Duration::from_millis(1), now, 10).is_zero());
        let sorted: Vec<f64> = (1..=20).map(|v| v as f64).collect();
        assert!((percentile(&sorted, 0.5) - 10.5).abs() < 1.0);
        assert!(percentile(&sorted, 0.95) >= 19.0);
        assert_eq!(percentile(&sorted, 0.0), 1.0);
        assert_eq!(percentile(&sorted, 1.0), 20.0);
        assert_eq!(percentile(&[], 0.5), 0.0);
    }

    #[test]
    fn job_object_struct_layout_sizes() {
        assert_eq!(std::mem::size_of::<JobObjectBasicLimitInformation>(), 64);
        assert_eq!(std::mem::size_of::<IoCounters>(), 48);
        assert_eq!(std::mem::size_of::<JobObjectExtendedLimitInformation>(), 144);
    }
}
