//! Shared host state, native data handles and small formatting helpers.
//! All state is thread-local to the runtime thread (Boa `Context` is single-threaded).
//! Every `reset_page_state` clears all cross-page caches/handles so a fresh Boa
//! `Context` never observes stale DOM wrappers, listeners, timers or promises.

use aiweb_core::html::HtmlDocument;
use aiweb_core::http_client::HttpFetcher;
use aiweb_core::json::{field, JsonValue};
use boa_engine::prelude::*;
use boa_engine::{Context, JsResult, JsString, JsValue};
use boa_gc::{Finalize, Trace};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant, SystemTime};

pub const WINDOW_KEY: u64 = u64::MAX;
pub const CUSTOM_TARGET_BASE: u64 = 1_000_000_000;
pub const MAX_LIST_LOG: usize = 100;

#[derive(Debug, Trace, Finalize, JsData)]
pub struct DomHandle {
    pub node_id: usize,
}

#[derive(Debug, Trace, Finalize, JsData)]
pub struct EventTargetData {
    pub target_key: u64,
}

#[derive(Debug, Trace, Finalize, JsData)]
pub struct EventState {
    pub cancelable: bool,
    pub default_prevented: bool,
    pub prop_stop: bool,
    pub all_stop: bool,
}

#[derive(Debug, Trace, Finalize, JsData)]
pub struct HeadersData {
    #[unsafe_ignore_trace]
    pub list: Vec<(String, String)>,
}

#[derive(Debug, Trace, Finalize, JsData)]
pub struct UrlParamsData {
    #[unsafe_ignore_trace]
    pub list: Vec<(String, String)>,
}

#[derive(Debug, Trace, Finalize, JsData)]
pub struct UrlData {
    #[unsafe_ignore_trace]
    pub href: String,
}

#[derive(Debug, Trace, Finalize, JsData)]
pub struct StorageData {
    #[unsafe_ignore_trace]
    pub items: Vec<(String, String)>,
}

/// Capture struct for `NativeFunction::from_copy_closure_with_captures` so reflected
/// attribute/`on*` accessors can share one Rust implementation parameterized by name.
#[derive(Debug, Clone, Trace, Finalize)]
pub struct PropCap {
    #[unsafe_ignore_trace]
    pub name: String,
}

#[derive(Debug, Clone, Trace, Finalize)]
pub struct TagCap {
    #[unsafe_ignore_trace]
    pub tag: String,
}

#[derive(Clone)]
pub struct ProtoSet {
    pub event_target: JsObject,
    pub html_element: JsObject,
    pub text: JsObject,
    pub comment: JsObject,
    pub fragment: JsObject,
    pub document: JsObject,
    pub tag_protos: HashMap<String, JsObject>,
    pub event: JsObject,
    pub ui_event: JsObject,
    pub custom_event: JsObject,
    pub mouse_event: JsObject,
    pub keyboard_event: JsObject,
    pub input_event: JsObject,
    pub pop_state_event: JsObject,
    pub headers: JsObject,
    pub url: JsObject,
    pub url_search_params: JsObject,
    pub text_encoder: JsObject,
    pub text_decoder: JsObject,
    pub abort_signal: JsObject,
    pub message_port: JsObject,
}

impl ProtoSet {
    pub fn element_proto_for_tag(&self, tag: &str) -> JsObject {
        self.tag_protos
            .get(tag)
            .cloned()
            .unwrap_or_else(|| self.html_element.clone())
    }
}

#[derive(Clone)]
pub struct ListenerEntry {
    pub cb: JsValue,
    pub capture: bool,
    pub once: bool,
}

pub struct TimerEntry {
    pub id: u64,
    pub due: Instant,
    pub interval_ms: u64,
    pub cb: JsValue,
    pub args: Vec<JsValue>,
    pub kind: u8, // 0 normal, 1 rAF, 2 idle
}

#[derive(Clone)]
pub struct DynItem {
    pub node_id: usize,
    pub kind: String, // "external" | "stylesheet"
    pub url: String,
}

#[derive(Clone)]
pub struct FetchLogEntry {
    pub url: String,
    pub method: String,
    pub status: u16,
    pub bytes: usize,
    pub req_rsc: String,
}

impl FetchLogEntry {
    pub fn to_json(&self) -> JsonValue {
        JsonValue::obj(vec![
            field("url", JsonValue::str(&self.url)),
            field("method", JsonValue::str(&self.method)),
            field("status", JsonValue::num_u64(u64::from(self.status))),
            field("bytes", JsonValue::num_u64(self.bytes as u64)),
            field("req_rsc", JsonValue::str(&self.req_rsc)),
        ])
    }
}

thread_local! {
    pub static DOM: RefCell<Option<HtmlDocument>> = const { RefCell::new(None) };
    pub static LOCATION_HREF: RefCell<String> = const { RefCell::new(String::new()) };
    pub static READY_STATE: RefCell<String> = RefCell::new(String::from("loading"));
    pub static COOKIE_STR: RefCell<String> = const { RefCell::new(String::new()) };
    pub static WRAPPERS: RefCell<HashMap<usize, JsObject>> = RefCell::new(HashMap::new());
    pub static PROTOS: RefCell<Option<ProtoSet>> = const { RefCell::new(None) };
    pub static LISTENERS: RefCell<HashMap<(u64, String), Vec<ListenerEntry>>> = RefCell::new(HashMap::new());
    pub static LISTENER_COUNT: Cell<usize> = const { Cell::new(0) };
    pub static CURRENT_SCRIPT: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    pub static ACTIVE_ELEMENT: RefCell<Option<usize>> = const { RefCell::new(None) };
    pub static PENDING_DYN: RefCell<Vec<DynItem>> = const { RefCell::new(Vec::new()) };
    pub static QUEUED_DYN: RefCell<HashSet<usize>> = RefCell::new(HashSet::new());
    pub static DYN_LOADED: Cell<u64> = const { Cell::new(0) };
    pub static DYN_FAILED: Cell<u64> = const { Cell::new(0) };
    pub static DYN_BYTES: Cell<u64> = const { Cell::new(0) };
    pub static JOB_ERRORS: Cell<u64> = const { Cell::new(0) };
    pub static RELOAD_COUNT: Cell<u64> = const { Cell::new(0) };
    pub static TIMERS: RefCell<Vec<TimerEntry>> = const { RefCell::new(Vec::new()) };
    pub static NEXT_TIMER_ID: Cell<u64> = const { Cell::new(1) };
    pub static NEXT_TARGET_KEY: Cell<u64> = const { Cell::new(CUSTOM_TARGET_BASE) };
    pub static START_INSTANT: Cell<Option<Instant>> = const { Cell::new(None) };
    pub static NAV_LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub static CONSOLE_LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub static CONSOLE_ERRORS: Cell<u64> = const { Cell::new(0) };
    pub static UNCAUGHT_ERRORS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub static PROMISE_REJECTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub static REJECTED_PROMISES: RefCell<Vec<JsObject>> = const { RefCell::new(Vec::new()) };
    pub static FETCH_LOG: RefCell<Vec<FetchLogEntry>> = const { RefCell::new(Vec::new()) };
    pub static INITIAL_SCRIPT_ERRORS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub static DIAGNOSTICS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    pub static HISTORY_STACK: RefCell<Vec<(String, JsValue)>> = const { RefCell::new(Vec::new()) };
    pub static HISTORY_IDX: Cell<usize> = const { Cell::new(0) };
    pub static PORT_PEERS: RefCell<HashMap<u64, (u64, JsObject)>> = RefCell::new(HashMap::new());
    pub static PROMISE_REJECTION_PROTO: RefCell<Option<JsObject>> = const { RefCell::new(None) };
    pub static PORT_QUEUE: RefCell<Vec<(u64, JsObject, JsValue)>> = const { RefCell::new(Vec::new()) };
}

pub fn make_page_fetcher() -> HttpFetcher {
    let mut f = HttpFetcher::default();
    f.max_body_bytes = 32 * 1024 * 1024;
    f.timeout_ms = 30_000;
    f.max_redirects = 5;
    f
}

pub fn make_stream_fetcher() -> HttpFetcher {
    let mut f = HttpFetcher::default();
    f.max_body_bytes = 64 * 1024 * 1024;
    f.timeout_ms = 60_000;
    f.max_redirects = 5;
    f
}

thread_local! {
    pub static PAGE_FETCHER: HttpFetcher = make_page_fetcher();
    pub static STREAM_FETCHER: HttpFetcher = make_stream_fetcher();
}

/// Clears all thread-local GC handles BEFORE the old `Context` is dropped.
pub fn clear_context_locals() {
    WRAPPERS.with(|m| m.borrow_mut().clear());
    PROTOS.with(|p| *p.borrow_mut() = None);
    LISTENERS.with(|m| m.borrow_mut().clear());
    LISTENER_COUNT.with(|c| c.set(0));
    TIMERS.with(|t| t.borrow_mut().clear());
    CURRENT_SCRIPT.with(|s| s.borrow_mut().clear());
    ACTIVE_ELEMENT.with(|a| *a.borrow_mut() = None);
    PENDING_DYN.with(|q| q.borrow_mut().clear());
    QUEUED_DYN.with(|q| q.borrow_mut().clear());
    REJECTED_PROMISES.with(|v| v.borrow_mut().clear());
    HISTORY_STACK.with(|h| h.borrow_mut().clear());
    PORT_PEERS.with(|m| m.borrow_mut().clear());
    PROMISE_REJECTION_PROTO.with(|pp| *pp.borrow_mut() = None);
    PORT_QUEUE.with(|q| q.borrow_mut().clear());
    crate::text_native::clear_text_locals();
    crate::fetch_native::clear_fetch_states();
}

/// Resets per-page host counters/logs and replaces the document (call after
/// `clear_context_locals`, before installing the new Context).
pub fn reset_document(doc: HtmlDocument, url: &str) {
    DOM.with(|d| *d.borrow_mut() = Some(doc));
    LOCATION_HREF.with(|h| *h.borrow_mut() = url.to_string());
    READY_STATE.with(|s| *s.borrow_mut() = String::from("loading"));
    COOKIE_STR.with(|s| s.borrow_mut().clear());
    PENDING_DYN.with(|q| q.borrow_mut().clear());
    QUEUED_DYN.with(|q| q.borrow_mut().clear());
    DYN_LOADED.with(|c| c.set(0));
    DYN_FAILED.with(|c| c.set(0));
    DYN_BYTES.with(|c| c.set(0));
    JOB_ERRORS.with(|c| c.set(0));
    RELOAD_COUNT.with(|c| c.set(0));
    NEXT_TIMER_ID.with(|c| c.set(1));
    NEXT_TARGET_KEY.with(|c| c.set(CUSTOM_TARGET_BASE));
    HISTORY_IDX.with(|c| c.set(0));
    HISTORY_STACK.with(|h| {
        let mut v = h.borrow_mut();
        v.push((url.to_string(), JsValue::null()));
    });
    NAV_LOG.with(|v| v.borrow_mut().clear());
    CONSOLE_LOG.with(|v| v.borrow_mut().clear());
    CONSOLE_ERRORS.with(|c| c.set(0));
    UNCAUGHT_ERRORS.with(|v| v.borrow_mut().clear());
    PROMISE_REJECTIONS.with(|v| v.borrow_mut().clear());
    FETCH_LOG.with(|v| v.borrow_mut().clear());
    INITIAL_SCRIPT_ERRORS.with(|v| v.borrow_mut().clear());
    DIAGNOSTICS.with(|v| v.borrow_mut().clear());
    START_INSTANT.with(|c| c.set(Some(Instant::now())));
}

pub fn alloc_target_key() -> u64 {
    NEXT_TARGET_KEY.with(|c| {
        let k = c.get();
        c.set(k.saturating_add(1));
        k
    })
}

pub fn js_str(s: &str) -> JsValue {
    JsValue::from(JsString::from(s))
}

/// `String(v)` conversion for positional arguments (missing argument -> `""`).
/// Callers that map `null`/`undefined` to `""` (like `textContent`) should check
/// `args.get(idx).is_some_and(JsValue::is_null)` etc. first.
pub fn arg_str(args: &[JsValue], idx: usize, ctx: &mut Context) -> JsResult<String> {
    match args.get(idx) {
        None => Ok(String::new()),
        Some(v) => Ok(v.to_string(ctx)?.to_std_string_lossy()),
    }
}

/// DOM setter string conversion (`v == null ? '' : String(v)`).
pub fn arg_dom_str(args: &[JsValue], idx: usize, ctx: &mut Context) -> JsResult<String> {
    match args.get(idx) {
        None => Ok(String::new()),
        Some(v) if v.is_null() || v.is_undefined() => Ok(String::new()),
        Some(v) => Ok(v.to_string(ctx)?.to_std_string_lossy()),
    }
}

pub fn this_node_id(this: &JsValue) -> Option<usize> {
    this.as_object()
        .and_then(|o| o.downcast_ref::<DomHandle>().map(|h| h.node_id))
}

pub fn with_doc<T>(f: impl FnOnce(&HtmlDocument) -> T) -> Option<T> {
    DOM.with(|d| d.borrow().as_ref().map(f))
}

pub fn with_doc_mut<T>(f: impl FnOnce(&mut HtmlDocument) -> T) -> Option<T> {
    DOM.with(|d| d.borrow_mut().as_mut().map(f))
}

pub fn current_href() -> String {
    LOCATION_HREF.with(|h| h.borrow().clone())
}

pub fn resolve_against_page(rel: &str) -> String {
    let base = current_href();
    aiweb_core::url::Url::parse(&base)
        .and_then(|u| u.resolve(rel))
        .map(|u| u.to_url_string())
        .or_else(|_| aiweb_core::url::resolve_url(&base, rel))
        .unwrap_or_else(|_| rel.to_string())
}

pub fn trunc(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

pub fn trace(msg: &str) {
    if std::env::var_os("XT_RUNTIME_TRACE").is_some() {
        eprintln!("[xt-trace] {msg}");
    }
}

pub fn push_diag(msg: String) {
    DIAGNOSTICS.with(|v| {
        let mut b = v.borrow_mut();
        if b.len() < 60 {
            b.push(trunc(&msg, 400));
        }
    });
}

pub fn record_uncaught(err_desc: &str) {
    UNCAUGHT_ERRORS.with(|v| {
        let mut b = v.borrow_mut();
        if b.len() < MAX_LIST_LOG {
            b.push(trunc(err_desc, 500));
        }
    });
}

pub fn now_epoch_ms() -> f64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_millis() as f64
}

pub fn format_js_value(v: &JsValue, ctx: &mut Context) -> String {
    if let Some(s) = v.as_string() {
        return s.to_std_string_lossy();
    }
    if v.is_null() {
        return "null".to_string();
    }
    if v.is_undefined() {
        return "undefined".to_string();
    }
    if let Some(o) = v.as_object() {
        let msg = o
            .get(JsString::from("message"), ctx)
            .ok()
            .and_then(|m| m.as_string().map(|s| s.to_std_string_lossy()))
            .unwrap_or_default();
        let name = o
            .get(JsString::from("name"), ctx)
            .ok()
            .and_then(|n| n.as_string().map(|s| s.to_std_string_lossy()))
            .unwrap_or_default();
        if !msg.is_empty() || !name.is_empty() {
            let base = if name.is_empty() {
                msg
            } else if msg.is_empty() {
                name
            } else {
                format!("{name}: {msg}")
            };
            if let Ok(st) = o.get(JsString::from("stack"), ctx) {
                if let Some(sts) = st.as_string() {
                    let s = sts.to_std_string_lossy();
                    if !s.is_empty() {
                        return format!("{base} | {}", trunc(&s, 260));
                    }
                }
            }
            return base;
        }
        if o.is_callable() {
            return "[Function]".to_string();
        }
        if let Ok(s) = v.to_string(ctx) {
            let t = s.to_std_string_lossy();
            if t != "[object Object]" {
                return t;
            }
            if let Ok(j) = crate::engine::json_stringify_value(ctx, v) {
                return j;
            }
        }
        return "[object Object]".to_string();
    }
    v.to_string(ctx)
        .map(|s| s.to_std_string_lossy())
        .unwrap_or_else(|_| "[unprintable]".to_string())
}

// Native console functions (registered on the console object).
fn console_write(level: &str, is_error: bool, args: &[JsValue], ctx: &mut Context) -> JsValue {
    if is_error {
        CONSOLE_ERRORS.with(|c| c.set(c.get().saturating_add(1)));
    }
    let parts: Vec<String> = args.iter().map(|a| format_js_value(a, ctx)).collect();
    let line = format!("[{level}] {}", parts.join(" "));
    CONSOLE_LOG.with(|l| {
        let mut b = l.borrow_mut();
        if b.len() < 200 {
            b.push(trunc(&line, 300));
        }
    });
    JsValue::undefined()
}

macro_rules! console_fns {
    ($($fname:ident => ($label:expr, $is_err:expr)),* $(,)?) => {
        $(
            fn $fname(_t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
                Ok(console_write($label, $is_err, a, c))
            }
        )*
    };
}

console_fns! {
    n_console_log => ("log", false),
    n_console_info => ("info", false),
    n_console_warn => ("warn", false),
    n_console_error => ("error", true),
    n_console_debug => ("debug", false),
    n_console_trace => ("trace", false),
}

fn n_console_assert(_t: &JsValue, a: &[JsValue], c: &mut Context) -> JsResult<JsValue> {
    if a.first().and_then(JsValue::as_boolean) == Some(true) {
        return Ok(JsValue::undefined());
    }
    Ok(console_write("error", true, a.get(1..).unwrap_or(&[]), c))
}

pub fn register_console(ctx: &mut Context) -> JsResult<()> {
    let mut o = boa_engine::object::ObjectInitializer::new(ctx);
    o.function(
        NativeFunction::from_fn_ptr(n_console_log),
        JsString::from("log"),
        0,
    );
    o.function(
        NativeFunction::from_fn_ptr(n_console_info),
        JsString::from("info"),
        0,
    );
    o.function(
        NativeFunction::from_fn_ptr(n_console_warn),
        JsString::from("warn"),
        0,
    );
    o.function(
        NativeFunction::from_fn_ptr(n_console_error),
        JsString::from("error"),
        0,
    );
    o.function(
        NativeFunction::from_fn_ptr(n_console_debug),
        JsString::from("debug"),
        0,
    );
    o.function(
        NativeFunction::from_fn_ptr(n_console_trace),
        JsString::from("trace"),
        0,
    );
    let c_obj = o.build();
    def_method(
        &c_obj,
        ctx,
        "assert",
        NativeFunction::from_fn_ptr(n_console_assert),
        1,
    )?;
    for extra in [
        "dir",
        "table",
        "group",
        "groupEnd",
        "groupCollapsed",
        "time",
        "timeEnd",
        "timeLog",
        "count",
        "countReset",
        "clear",
    ] {
        def_method(
            &c_obj,
            ctx,
            extra,
            NativeFunction::from_fn_ptr(n_console_debug),
            0,
        )?;
    }
    ctx.global_object()
        .set(JsString::from("console"), c_obj, false, ctx)?;
    Ok(())
}

fn def_method(
    obj: &JsObject,
    ctx: &mut Context,
    name: &str,
    nf: NativeFunction,
    len: usize,
) -> JsResult<()> {
    crate::engine::def_method(obj, ctx, name, nf, len)
}
