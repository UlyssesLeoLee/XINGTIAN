//! Page lifecycle management (`init_page`/`navigate`/`click`/`input`/`pump`/`eval`/`snapshot`).
//! Each full page load creates a fresh Boa `Context` after clearing all thread-local GC
//! handles, timers, fetch channels, listeners and wrapper caches.

use aiweb_core::html::HtmlDocument;
use aiweb_core::http_client::PageFetcher;
use aiweb_core::json::{field, JsonValue};
use aiweb_core::url::Url;
use boa_engine::Context;

use crate::{
    dom_element, dom_native, engine, events_native, fetch_native, host, selector, url_native,
};

const DEFAULT_BLANK_URL: &str = "http://127.0.0.1/blank";

pub struct PageRuntime {
    pub ctx: Option<Context>,
    pub last_page_url: String,
}

fn is_js_type(t: &str) -> bool {
    t.is_empty()
        || matches!(
            t,
            "module"
                | "text/javascript"
                | "application/javascript"
                | "application/x-javascript"
                | "text/ecmascript"
                | "application/ecmascript"
        )
}

struct InitialScript {
    node_id: usize,
    is_external: bool,
    abs_url: String,
    code: String,
}

fn collect_initial_scripts(doc: &HtmlDocument, page_url: &str) -> Vec<InitialScript> {
    let mut out = Vec::new();
    for id in doc.elements_by_tag("script") {
        let typ = doc
            .attr(id, "type")
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let src = doc.attr(id, "src").unwrap_or("").trim().to_string();
        if !is_js_type(&typ) {
            continue;
        }
        if src.is_empty() {
            out.push(InitialScript {
                node_id: id,
                is_external: false,
                abs_url: String::new(),
                code: doc.text_content(id),
            });
        } else {
            let abs = url_native::resolve_url_canonical(&src, page_url);
            out.push(InitialScript {
                node_id: id,
                is_external: true,
                abs_url: abs,
                code: String::new(),
            });
        }
    }
    out
}

impl PageRuntime {
    pub fn new() -> Self {
        Self {
            ctx: None,
            last_page_url: String::new(),
        }
    }

    /// Drops all thread-local GC handles before dropping the old `Context`.
    pub fn teardown_context(&mut self) {
        fetch_native::clear_fetch_states();
        host::clear_context_locals();
        self.ctx.take();
    }

    pub fn init_page(&mut self, url: &str) -> Result<(), String> {
        self.teardown_context();
        let doc = HtmlDocument::parse("<html><head></head><body></body></html>");
        host::reset_document(doc, url);
        let mut ctx = engine::make_context()?;
        dom_native::install_dom_and_globals(&mut ctx, url)?;
        engine::touch_special_elements(&mut ctx);
        host::READY_STATE.with(|s| *s.borrow_mut() = String::from("complete"));
        self.last_page_url = url.to_string();
        self.ctx = Some(ctx);
        Ok(())
    }

    pub fn ensure_context(&mut self) -> Result<(), String> {
        if self.ctx.is_none() {
            self.init_page(DEFAULT_BLANK_URL)?;
        }
        Ok(())
    }

    fn exec_one_initial_script(&mut self, item: &InitialScript) {
        let code = if item.is_external {
            let fetched = host::PAGE_FETCHER.with(|f| {
                Url::parse(&item.abs_url)
                    .map_err(|e| format!("bad script URL: {e}"))
                    .and_then(|u| f.fetch(&u).map_err(|e| format!("fetch error: {e}")))
            });
            match fetched {
                Ok(resp) if (200..300).contains(&resp.status) => resp.body_text(),
                Ok(resp) => {
                    host::record_uncaught(&format!(
                        "initial script HTTP {} for {}",
                        resp.status, item.abs_url
                    ));
                    return;
                }
                Err(e) => {
                    host::record_uncaught(&format!(
                        "initial script {} failed: {}",
                        item.abs_url,
                        host::trunc(&e, 200)
                    ));
                    return;
                }
            }
        } else {
            item.code.clone()
        };
        let Some(ctx) = self.ctx.as_mut() else { return };
        host::trace(&format!(
            "script code len={} head={}",
            code.len(),
            host::trunc(&code, 160)
        ));
        host::CURRENT_SCRIPT.with(|s| s.borrow_mut().push(item.node_id));
        let r = engine::safe_eval(ctx, &code);
        host::trace(&format!("script eval done ok={}", r.is_ok()));
        host::CURRENT_SCRIPT.with(|s| {
            s.borrow_mut().pop();
        });
        if let Err(e) = r {
            host::record_uncaught(&format!(
                "initial script {} eval err: {}",
                item.abs_url_or_inline(),
                host::trunc(&e, 260)
            ));
        }
        host::trace("script run_jobs start");
        if let Err(e) = engine::safe_run_jobs(ctx) {
            host::JOB_ERRORS.with(|c| c.set(c.get().saturating_add(1)));
            host::push_diag(format!(
                "post-script run_jobs err: {}",
                host::trunc(&e, 240)
            ));
        }
        host::trace("script run_jobs done");
    }

    pub fn navigate(&mut self, url: &str, budget_ms: u64) -> JsonValue {
        let t0 = std::time::Instant::now();
        let fetched = host::PAGE_FETCHER.with(|f| {
            Url::parse(url)
                .map_err(|e| format!("invalid page URL: {e}"))
                .and_then(|u| f.fetch(&u).map_err(|e| e.to_string()))
        });
        host::trace("navigate: html fetch returned");
        let (doc, final_url, scripts) = match fetched {
            Ok(resp) => {
                let final_url = if resp.final_url.is_empty() {
                    url.to_string()
                } else {
                    resp.final_url.clone()
                };
                let doc = HtmlDocument::parse(&resp.body_text());
                let scripts = collect_initial_scripts(&doc, &final_url);
                (doc, final_url, scripts)
            }
            Err(e) => {
                let _ = self.ensure_context();
                return JsonValue::obj(vec![
                    field("ok", JsonValue::Bool(false)),
                    field("error", JsonValue::str(e)),
                    field("snapshot", self.snapshot()),
                ]);
            }
        };

        host::trace(&format!("navigate: parsed doc, {} scripts", scripts.len()));
        self.teardown_context();
        host::trace("navigate: teardown done");
        host::reset_document(doc, &final_url);
        let ctx = match engine::make_context() {
            Ok(c) => c,
            Err(e) => {
                return JsonValue::obj(vec![
                    field("ok", JsonValue::Bool(false)),
                    field("error", JsonValue::str(format!("context init failed: {e}"))),
                    field("snapshot", JsonValue::obj(Vec::new())),
                ]);
            }
        };
        self.ctx = Some(ctx);
        self.last_page_url = final_url.clone();

        let setup_res = (|| -> Result<(), String> {
            let ctx = self.ctx.as_mut().unwrap();
            host::trace("navigate: installing globals");
            dom_native::install_dom_and_globals(ctx, &final_url)?;
            host::trace("navigate: globals installed");
            engine::touch_special_elements(ctx);
            Ok(())
        })();
        if let Err(e) = setup_res {
            return JsonValue::obj(vec![
                field("ok", JsonValue::Bool(false)),
                field(
                    "error",
                    JsonValue::str(format!("page host init failed: {e}")),
                ),
                field("snapshot", self.snapshot()),
            ]);
        }

        for (idx, item) in scripts.iter().enumerate() {
            host::trace(&format!(
                "navigate: exec script {idx}/{} ext={} url={}",
                scripts.len(),
                item.is_external,
                item.abs_url
            ));
            self.exec_one_initial_script(item);
            host::trace(&format!("navigate: done script {idx}"));
        }

        // Lifecycle events natively from Rust.
        if let Some(ctx) = self.ctx.as_mut() {
            host::trace("navigate: lifecycle start");
            host::READY_STATE.with(|s| *s.borrow_mut() = String::from("interactive"));
            let _ = events_native::dispatch_simple_event_on_node(
                ctx,
                0,
                "DOMContentLoaded",
                true,
                false,
            );
            host::READY_STATE.with(|s| *s.borrow_mut() = String::from("complete"));
            let _ = events_native::dispatch_simple_event_on_window(ctx, "load", false);
            host::trace("script run_jobs start");
            if let Err(e) = engine::safe_run_jobs(ctx) {
                host::JOB_ERRORS.with(|c| c.set(c.get().saturating_add(1)));
                host::push_diag(format!("lifecycle run_jobs err: {}", host::trunc(&e, 240)));
            }
            host::trace("navigate: pump start");
            let st = engine::pump(ctx, budget_ms.max(1), true, None);
            host::trace("navigate: pump done");
            let hydrated_at_ms = st
                .hydrated_at_ms
                .map(|ms| JsonValue::num_u64(ms as u64))
                .unwrap_or(JsonValue::Null);
            let navigate_ms = t0.elapsed().as_millis() as u64;
            return JsonValue::obj(vec![
                field("ok", JsonValue::Bool(true)),
                field("navigate_ms", JsonValue::num_u64(navigate_ms)),
                field("hydrated_at_ms", hydrated_at_ms),
                field("snapshot", self.snapshot()),
            ]);
        }
        JsonValue::obj(vec![
            field("ok", JsonValue::Bool(false)),
            field("error", JsonValue::str("context missing after navigate")),
            field("snapshot", self.snapshot()),
        ])
    }

    pub fn find_first_by_selector(&self, selector_str: &str) -> Option<usize> {
        let sel = selector_str.trim();
        if sel.is_empty() {
            return None;
        }
        host::with_doc(|d| {
            if let Some(id_part) = sel
                .strip_prefix('#')
                .filter(|rest| !rest.contains([' ', '>', '[', '.', ',']))
            {
                if let Some(id) = d.find_by_id(id_part) {
                    return Some(id);
                }
            }
            selector::query_all(d, d.root, sel, false)
                .into_iter()
                .next()
        })
        .flatten()
    }

    pub fn click(
        &mut self,
        selector_str: &str,
        pump_ms: u64,
        wait_selector: Option<&str>,
    ) -> JsonValue {
        let _ = self.ensure_context();
        let mut clicked = false;
        if let Some(id) = self.find_first_by_selector(selector_str) {
            if let Some(ctx) = self.ctx.as_mut() {
                let obj = dom_native::wrap_node(ctx, id);
                clicked = dom_element::click_on_node(ctx, id, &obj).unwrap_or(false);
            }
        }
        if let Some(ctx) = self.ctx.as_mut() {
            engine::pump(ctx, pump_ms, false, wait_selector.filter(|s| !s.is_empty()));
        }
        JsonValue::obj(vec![
            field("ok", JsonValue::Bool(true)),
            field("clicked", JsonValue::Bool(clicked)),
            field("snapshot", self.snapshot()),
        ])
    }

    pub fn input(&mut self, selector_str: &str, value: &str, pump_ms: u64) -> JsonValue {
        let _ = self.ensure_context();
        if let Some(id) = self.find_first_by_selector(selector_str) {
            // Same sequence as native `value` setter + input/change events (L1 proven input probe).
            dom_element::set_input_value_native(id, value);
            host::ACTIVE_ELEMENT.with(|a| *a.borrow_mut() = Some(id));
            if let Some(ctx) = self.ctx.as_mut() {
                let _ = events_native::dispatch_simple_event_on_node(ctx, id, "input", true, false);
                let _ =
                    events_native::dispatch_simple_event_on_node(ctx, id, "change", true, false);
            }
        }
        if let Some(ctx) = self.ctx.as_mut() {
            engine::pump(ctx, pump_ms, false, None);
        }
        JsonValue::obj(vec![
            field("ok", JsonValue::Bool(true)),
            field("snapshot", self.snapshot()),
        ])
    }

    pub fn pump_rpc(&mut self, ms: u64, wait_selector: Option<&str>) -> JsonValue {
        let _ = self.ensure_context();
        if let Some(ctx) = self.ctx.as_mut() {
            engine::pump(ctx, ms, false, wait_selector.filter(|s| !s.is_empty()));
        }
        JsonValue::obj(vec![
            field("ok", JsonValue::Bool(true)),
            field("snapshot", self.snapshot()),
        ])
    }

    pub fn eval_rpc(&mut self, code: &str) -> JsonValue {
        let _ = self.ensure_context();
        let Some(ctx) = self.ctx.as_mut() else {
            return JsonValue::obj(vec![
                field("ok", JsonValue::Bool(false)),
                field("error", JsonValue::str("no context")),
                field("value_string", JsonValue::str("")),
                field("value_json", JsonValue::str("null")),
            ]);
        };
        match engine::safe_eval(ctx, code) {
            Ok(v) => {
                let value_string = if v.is_undefined() {
                    "undefined".to_string()
                } else if v.is_null() {
                    "null".to_string()
                } else {
                    v.to_string(ctx)
                        .map(|s| s.to_std_string_escaped())
                        .unwrap_or_default()
                };
                let value_json_str =
                    engine::json_stringify_value(ctx, &v).unwrap_or_else(|_| "null".to_string());
                JsonValue::obj(vec![
                    field("ok", JsonValue::Bool(true)),
                    field("value_string", JsonValue::str(value_string)),
                    field("value_json", JsonValue::str(value_json_str)),
                ])
            }
            Err(e) => JsonValue::obj(vec![
                field("ok", JsonValue::Bool(false)),
                field("error", JsonValue::str(e)),
                field("value_string", JsonValue::str("")),
                field("value_json", JsonValue::str("null")),
            ]),
        }
    }

    fn id_text_or_null(doc: &HtmlDocument, id: &str) -> JsonValue {
        match doc.find_by_id(id) {
            Some(nid) => JsonValue::str(doc.text_content(nid)),
            None => JsonValue::Null,
        }
    }

    pub fn snapshot(&mut self) -> JsonValue {
        let _ = self.ensure_context();
        let href = host::current_href();
        let pathname = Url::parse(&href)
            .map(|u| {
                if u.path.is_empty() {
                    "/".to_string()
                } else {
                    u.path.clone()
                }
            })
            .unwrap_or_else(|_| "/".to_string());

        let (
            title,
            count_text,
            input_value,
            echo_text,
            ssr_text,
            about_title,
            effect_mark,
            body_text,
        ) = host::with_doc(|d| {
            (
                d.elements_by_tag("title")
                    .into_iter()
                    .next()
                    .map(|id| d.text_content(id))
                    .unwrap_or_else(|| d.title.clone()),
                Self::id_text_or_null(d, "count"),
                host::with_doc(|dd| {
                    dd.find_by_id("name-input")
                        .and_then(|id| dd.input_value(id))
                })
                .flatten()
                .map(JsonValue::str)
                .unwrap_or(JsonValue::Null),
                Self::id_text_or_null(d, "echo"),
                Self::id_text_or_null(d, "ssr-text"),
                Self::id_text_or_null(d, "about-title"),
                Self::id_text_or_null(d, "effect-mark"),
                d.to_outline_text(20_000),
            )
        })
        .unwrap_or_else(|| {
            (
                String::new(),
                JsonValue::Null,
                JsonValue::Null,
                JsonValue::Null,
                JsonValue::Null,
                JsonValue::Null,
                JsonValue::Null,
                String::new(),
            )
        });

        let mut hydrated_flag = JsonValue::Null;
        let mut spa_marker = JsonValue::Null;
        if let Some(ctx) = self.ctx.as_mut() {
            let g = ctx.global_object();
            if let Ok(hv) = g.get(boa_engine::JsString::from("__HYDRATED__"), ctx) {
                if let Some(n) = hv.as_number() {
                    if n.is_finite() && n >= 0.0 {
                        hydrated_flag = JsonValue::num_u64(n as u64);
                    }
                }
            }
            if let Ok(sv) = g.get(boa_engine::JsString::from("__SPA_MARKER__"), ctx) {
                if sv.is_string() {
                    if let Ok(s) = sv.to_string(ctx) {
                        spa_marker = JsonValue::str(s.to_std_string_lossy());
                    }
                }
            }
        }

        let nav_log =
            host::NAV_LOG.with(|v| JsonValue::arr(v.borrow().iter().map(JsonValue::str).collect()));
        let fetch_log = host::FETCH_LOG.with(|v| {
            JsonValue::arr(
                v.borrow()
                    .iter()
                    .map(host::FetchLogEntry::to_json)
                    .collect(),
            )
        });
        let uncaught_len = host::UNCAUGHT_ERRORS.with(|v| v.borrow().len()) as u64;
        let job_errs = host::JOB_ERRORS.with(|c| c.get());
        let rej_count = host::PROMISE_REJECTIONS.with(|v| v.borrow().len()) as u64;
        let console_errs = host::CONSOLE_ERRORS.with(|c| c.get());
        let dyn_loaded = host::DYN_LOADED.with(|c| c.get());
        let dyn_failed = host::DYN_FAILED.with(|c| c.get());

        JsonValue::obj(vec![
            field("url", JsonValue::str(&href)),
            field("href", JsonValue::str(&href)),
            field("pathname", JsonValue::str(pathname)),
            field("title", JsonValue::str(title)),
            field("count_text", count_text),
            field("input_value", input_value),
            field("echo_text", echo_text),
            field("ssr_text", ssr_text),
            field("about_title", about_title),
            field("effect_mark", effect_mark),
            field("hydrated_flag", hydrated_flag),
            field("spa_marker", spa_marker),
            field("dyn_scripts_loaded", JsonValue::num_u64(dyn_loaded)),
            field("dyn_scripts_failed", JsonValue::num_u64(dyn_failed)),
            field("console_error_count", JsonValue::num_u64(console_errs)),
            field(
                "uncaught_error_count",
                JsonValue::num_u64(uncaught_len + job_errs),
            ),
            field("promise_rejection_count", JsonValue::num_u64(rej_count)),
            field("navigation_log", nav_log),
            field("fetch_log", fetch_log),
            field("body_text", JsonValue::str(body_text)),
            // Extra diagnostic arrays (ignored by the external driver; aid debugging).
            field(
                "uncaught_samples",
                host::UNCAUGHT_ERRORS
                    .with(|v| JsonValue::arr(v.borrow().iter().map(JsonValue::str).collect())),
            ),
            field("job_error_count", JsonValue::num_u64(job_errs)),
            field(
                "promise_rejection_samples",
                host::PROMISE_REJECTIONS
                    .with(|v| JsonValue::arr(v.borrow().iter().map(JsonValue::str).collect())),
            ),
            field(
                "diagnostics",
                host::DIAGNOSTICS
                    .with(|v| JsonValue::arr(v.borrow().iter().map(JsonValue::str).collect())),
            ),
            field(
                "console_samples",
                host::CONSOLE_LOG
                    .with(|v| JsonValue::arr(v.borrow().iter().map(JsonValue::str).collect())),
            ),
        ])
    }

    pub fn eval_js_bool(&mut self, expr: &str) -> bool {
        self.eval_rpc(&format!("({expr}) ? true : false"))
            .get("value_string")
            .and_then(JsonValue::as_str)
            == Some("true")
    }
}

impl InitialScript {
    fn abs_url_or_inline(&self) -> &str {
        if self.is_external {
            &self.abs_url
        } else {
            "<inline>"
        }
    }
}
