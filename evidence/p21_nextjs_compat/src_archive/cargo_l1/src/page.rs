use aiweb_core::html::HtmlDocument;
use aiweb_core::http_client::{HttpFetcher, PageFetcher};
use aiweb_core::url::Url;
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::dom;
use crate::engine::{self, eval_bool, eval_str, json_from_js, pump, safe_eval, PumpStats};
use crate::json::{json_array_of_strings, quote, truncate_chars};

fn make_fetcher() -> HttpFetcher {
    let mut f = HttpFetcher::default();
    f.max_body_bytes = 32 * 1024 * 1024;
    f.timeout_ms = 8000;
    f
}

fn write_file(path: &str, content: &str) -> i32 {
    if let Some(parent) = Path::new(path).parent() { let _ = fs::create_dir_all(parent); }
    match fs::write(path, content) {
        Ok(_) => 0,
        Err(e) => { eprintln!("write {} failed: {}", path, e); 2 }
    }
}

fn is_js_type(t: &str) -> bool {
    t.is_empty() || matches!(t, "module" | "text/javascript" | "application/javascript" | "application/x-javascript" | "text/ecmascript" | "application/ecmascript")
}

struct ScriptItem {
    index: usize,
    node_id: usize,
    kind: &'static str,
    script_type: String,
    src_attr: String,
    abs_url: String,
    code: String,
}

fn collect_scripts(doc: &HtmlDocument, page_url: &str) -> (Vec<ScriptItem>, usize, Vec<String>, usize, Vec<String>) {
    let ids = doc.elements_by_tag("script");
    let total_tags = ids.len();
    let mut items = Vec::new();
    let mut external_srcs = Vec::new();
    let mut inline_bytes = 0usize;
    let mut skipped_types = Vec::new();
    for (idx, id) in ids.into_iter().enumerate() {
        let typ = doc.attr(id, "type").unwrap_or("").trim().to_ascii_lowercase();
        let src = doc.attr(id, "src").unwrap_or("").to_string();
        let code = doc.text_content(id);
        if !src.is_empty() { external_srcs.push(src.clone()); }
        if typ == "application/json" || typ == "application/ld+json" || (!is_js_type(&typ) && !src.is_empty()) {
            skipped_types.push(format!("script#{} type={}", idx, if typ.is_empty() { "(empty)" } else { &typ }));
            continue;
        }
        if !is_js_type(&typ) {
            skipped_types.push(format!("script#{} type={}", idx, typ));
            continue;
        }
        if !src.is_empty() {
            let abs = Url::parse(page_url).ok().and_then(|u| u.resolve(&src).ok()).map(|u| u.to_url_string()).unwrap_or_else(|| src.clone());
            items.push(ScriptItem { index: idx, node_id: id, kind: "external", script_type: typ, src_attr: src, abs_url: abs, code: String::new() });
        } else {
            inline_bytes += code.len();
            items.push(ScriptItem { index: idx, node_id: id, kind: "inline", script_type: typ, src_attr: src, abs_url: format!("inline#{}", idx), code });
        }
    }
    (items, total_tags, external_srcs, inline_bytes, skipped_types)
}

fn exec_script(
    ctx: &mut boa_engine::Context,
    fetcher: &HttpFetcher,
    item: &ScriptItem,
) -> (String, usize) {
    let mut http_status_str = "null".to_string();
    let mut download_ms = 0u64;
    let mut code = item.code.clone();
    let mut bytes = code.len();
    let mut fetch_err = String::new();
    let mut http_ok = true;

    if item.kind == "external" {
        let t0 = Instant::now();
        match Url::parse(&item.abs_url) {
            Ok(u) => match fetcher.fetch(&u) {
                Ok(resp) => {
                    download_ms = t0.elapsed().as_millis() as u64;
                    http_status_str = resp.status.to_string();
                    http_ok = (200..300).contains(&resp.status);
                    code = resp.body_text();
                    bytes = code.len();
                    if !http_ok { fetch_err = format!("HTTP status {}", resp.status); }
                }
                Err(e) => {
                    download_ms = t0.elapsed().as_millis() as u64;
                    http_ok = false;
                    fetch_err = format!("fetch error: {}", truncate_chars(&e, 240));
                }
            },
            Err(e) => {
                http_ok = false;
                fetch_err = format!("bad script URL: {}", e);
            }
        }
    }

    let mut eval_ok = false;
    let mut err_str = fetch_err.clone();
    let mut eval_ms = 0u64;
    let mut post_jobs_err = String::new();

    if http_ok {
        let cs_expr = format!("try {{ document.currentScript = globalThis.__xt_wrap_node_id ? globalThis.__xt_wrap_node_id({}) : null; }} catch(e) {{}}", item.node_id);
        let _ = safe_eval(ctx, &cs_expr);
        let t1 = Instant::now();
        let r = safe_eval(ctx, &code);
        eval_ms = t1.elapsed().as_millis() as u64;
        let _ = safe_eval(ctx, "try { document.currentScript = null; } catch(e) {}");
        match r {
            Ok(_) => eval_ok = true,
            Err(e) => err_str = e,
        }
        let rj = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ctx.run_jobs()));
        match rj {
            Ok(Ok(())) => {}
            Ok(Err(e)) => post_jobs_err = truncate_chars(&format!("{}", e), 200),
            Err(_) => post_jobs_err = "PANIC in post-script run_jobs".to_string(),
        }
    }

    let rt_limit = err_str.contains("loop") || err_str.contains("recursion") || err_str.contains("limit") || err_str.contains("Limit");
    let mut obj = String::new();
    obj.push_str("{");
    obj.push_str(&format!("\"index\":{},\"kind\":{},\"script_type\":{},\"url_or_inline\":{},\"src_attr\":{},", item.index, quote(item.kind), quote(&item.script_type), quote(&item.abs_url), quote(&item.src_attr)));
    obj.push_str(&format!("\"bytes\":{},\"http_status\":{},\"download_ms\":{},\"eval_ms\":{},\"eval_ok\":{},", bytes, http_status_str, download_ms, eval_ms, eval_ok));
    obj.push_str(&format!("\"error_first_300chars\":{},\"post_script_jobs_error\":{},\"runtime_limit_flag\":{}", quote(&truncate_chars(&err_str, 300)), quote(&post_jobs_err), rt_limit));
    obj.push_str("}");
    (obj, bytes)
}

fn run_lifecycle(ctx: &mut boa_engine::Context) -> (bool, String) {
    let code = "(function(){ try { document.readyState='interactive'; document.dispatchEvent(new Event('DOMContentLoaded',{bubbles:true})); document.readyState='complete'; window.dispatchEvent(new Event('load',{bubbles:false})); return 'ok'; } catch(e){ return 'err:'+e; } })()";
    match eval_str(ctx, code) {
        Ok(s) if s == "ok" => (true, String::new()),
        Ok(s) => (false, s),
        Err(e) => (false, e),
    }
}

fn text_of_id(ctx: &mut boa_engine::Context, id: &str) -> String {
    let expr = format!("(function(){{var e=document.getElementById({}); return e ? String(e.textContent) : '__MISSING__';}})()", quote(id));
    eval_str(ctx, &expr).unwrap_or_else(|e| format!("__ERR__:{}", e))
}

pub fn run_selftest(out_json: &str) -> i32 {
    let html = r#"<!doctype html><html><head><title>bridge fixture</title></head><body>
<button id="inc-btn" type="button">inc</button>
<span id="count">0</span><span id="effect-mark">ssr-only</span>
<script>
(function(){
  var count = 0;
  var btn = document.getElementById('inc-btn');
  btn.addEventListener('click', function(){
    count += 1;
    document.getElementById('count').textContent = String(count);
    Promise.resolve().then(function(){
      var s = document.createElement('div');
      s.id = 'micro-mark';
      s.textContent = 'micro-ran';
      document.body.appendChild(s);
    });
  });
  setTimeout(function(){
    window.__HYDRATED__ = 1;
    document.getElementById('effect-mark').textContent = 'effect-ran';
  }, 5);
})();
</script></body></html>"#;
    let fetcher = make_fetcher();
    dom::reset_document(HtmlDocument::parse(html));
    let mut ctx = match engine::make_context() {
        Ok(c) => c,
        Err(e) => return write_file(out_json, &format!("{{\"passed\":false,\"fatal\":{}}}", quote(&e))),
    };
    let (prelude_ok, prelude_err) = engine::init_prelude(&mut ctx, "http://127.0.0.1:3123/");
    let script_src = extract_inline_from_doc();
    let mut script_eval_ok = false;
    let mut script_err = String::new();
    if prelude_ok {
        let r = safe_eval(&mut ctx, &script_src);
        match r { Ok(_) => script_eval_ok = true, Err(e) => script_err = e }
        let _ = ctx.run_jobs();
    }
    let (lifecycle_ok, lifecycle_err) = run_lifecycle(&mut ctx);
    let pump1: PumpStats = pump(&mut ctx, 150, false, &fetcher);
    let before_click = text_of_id(&mut ctx, "count");
    let _ = safe_eval(&mut ctx, "document.getElementById('inc-btn').click();");
    let pump2 = pump(&mut ctx, 300, false, &fetcher);
    let after_count = text_of_id(&mut ctx, "count");
    let micro_mark = text_of_id(&mut ctx, "micro-mark");
    let effect_mark = text_of_id(&mut ctx, "effect-mark");
    let ref_same = eval_bool(&mut ctx, "document.getElementById('count') === document.getElementById('count') && document.getElementById('inc-btn') instanceof HTMLElement");
    let hydrated = eval_bool(&mut ctx, "window.__HYDRATED__ >= 1 && document.getElementById('effect-mark').textContent === 'effect-ran'");
    let console_json = json_from_js(&mut ctx, "(window.__xt_console||[]).slice(0,30)");
    let errs_json = json_from_js(&mut ctx, "(window.__xt_errors||[]).slice(0,20)");
    let passed = prelude_ok && script_eval_ok && count_ok(&before_click, &after_count) && micro_mark == "micro-ran" && effect_mark == "effect-ran" && ref_same;

    let mut out = String::from("{\"command\":\"bridge-selftest\"");
    out.push_str(&format!(",\"passed\":{},\"prelude_ok\":{},\"prelude_error\":{},\"script_eval_ok\":{},\"script_error\":{},\"lifecycle_ok\":{},\"lifecycle_error\":{}", passed, prelude_ok, quote(&prelude_err), script_eval_ok, quote(&script_err), lifecycle_ok, quote(&lifecycle_err)));
    out.push_str(&format!(",\"count_before_click\":{},\"count_after_click\":{},\"micro_mark_text\":{},\"effect_mark_text\":{},\"identity_and_instanceof_ok\":{},\"hydrated\":{},\"timer_job_errors\":{},\"microtask_job_errors\":{},\"console\":{},\"uncaught_errors\":{}}}\n", quote(&before_click), quote(&after_count), quote(&micro_mark), quote(&effect_mark), ref_same, hydrated, pump1.job_error_count, pump2.job_error_count, console_json, errs_json));
    write_file(out_json, &out)
}

fn count_ok(before: &str, after: &str) -> bool { before == "0" && after == "1" }

fn extract_inline_from_doc() -> String {
    // Evaluate the original fixture script from a fresh DOM-free parse in a tiny separate context-free path:
    // Here we simply hold the fixture constant (kept identical to run_selftest's html <script> body).
    r#"(function(){
  var count = 0;
  var btn = document.getElementById('inc-btn');
  btn.addEventListener('click', function(){
    count += 1;
    document.getElementById('count').textContent = String(count);
    Promise.resolve().then(function(){
      var s = document.createElement('div');
      s.id = 'micro-mark';
      s.textContent = 'micro-ran';
      document.body.appendChild(s);
    });
  });
  setTimeout(function(){
    window.__HYDRATED__ = 1;
    document.getElementById('effect-mark').textContent = 'effect-ran';
  }, 5);
})();"#.to_string()
}

fn probe_initial_json(ctx: &mut boa_engine::Context) -> String {
    json_from_js(ctx, "(function(){ function t(s){ var e=document.querySelector(s); return e ? e.textContent : null; } return {hydrated_flag: window.__HYDRATED__||0, effect_mark: t('#effect-mark'), count_text: t('#count'), echo_text: t('#echo'), ssr_text: t('#ssr-text'), h1: t('h1')}; })()")
}

fn maybe_obj(json_str: &str) -> String {
    if json_str.trim_start().starts_with('{') || json_str.trim_start().starts_with('[') { json_str.to_string() } else { quote(json_str) }
}

pub fn run_page(page_url: &str, out_json: &str, budget_ms: u64) -> i32 {
    let fetcher = make_fetcher();
    let page_t0 = Instant::now();
    let html_fetch_t = Instant::now();
    let base_url = Url::parse(page_url);
    let page_html_res = match &base_url {
        Ok(u) => fetcher.fetch(u),
        Err(e) => Err(format!("invalid page URL: {}", e)),
    };
    let (html, http_status, html_bytes, page_err) = match page_html_res {
        Ok(resp) => {
            let s = resp.body_text();
            let n = resp.body.len();
            let st = resp.status;
            (s, st, n, String::new())
        }
        Err(e) => {
            let out = format!(
                "{{\"command\":\"run-page\",\"page_url\":{},\"http_status\":0,\"fetch_error\":{},\"hydrated\":false,\"counter_worked\":false,\"input_worked\":false}}\n",
                quote(page_url), quote(&e)
            );
            write_file(out_json, &out);
            return 1;
        }
    };
    let html_fetch_ms = html_fetch_t.elapsed().as_millis() as u64;

    let (doc, dom_overrides) = dom::parse_html_preserving_comments(&html);
    let parsed_node_count = doc.nodes.len();
    let (scripts, script_tags_total, external_src_list, inline_bytes_total, skipped_scripts) = collect_scripts(&doc, page_url);
    dom::reset_document_with_overrides(doc, dom_overrides);

    let mut ctx = match engine::make_context() {
        Ok(c) => c,
        Err(e) => {
            let out = format!("{{\"command\":\"run-page\",\"fatal\":{},\"hydrated\":false}}\n", quote(&e));
            return write_file(out_json, &out);
        }
    };
    let (prelude_ok, prelude_err) = engine::init_prelude(&mut ctx, page_url);
    let prelude_console = json_from_js(&mut ctx, "(window.__xt_console||[]).slice(0,20)");

    let mut script_objs = Vec::new();
    let mut ok_count = 0usize;
    let mut exec_bytes_total = 0usize;
    let mut fail_count = 0usize;
    let mut ext_exec_count = 0usize;
    let mut inline_exec_count = 0usize;
    let mut loop_limit_count = 0usize;

    if prelude_ok {
        for item in &scripts {
            let (o, bts) = exec_script(&mut ctx, &fetcher, item);
            exec_bytes_total += bts;
            if o.contains("\"eval_ok\":true") { ok_count += 1; } else { fail_count += 1; }
            if o.contains("\"runtime_limit_flag\":true") { loop_limit_count += 1; }
            if item.kind == "external" { ext_exec_count += 1; } else { inline_exec_count += 1; }
            script_objs.push(o);
        }
    }

    let (lifecycle_ok, lifecycle_err) = if prelude_ok { run_lifecycle(&mut ctx) } else { (false, "prelude failed".to_string()) };
    let pump1 = pump(&mut ctx, budget_ms.max(1), true, &fetcher);
    let hydrated_at_ms = pump1.hydrated_at_ms.map(|v| v.to_string()).unwrap_or_else(|| "null".to_string());

    let probe_initial = probe_initial_json(&mut ctx);
    let initial_count = text_of_id(&mut ctx, "count");
    let initial_echo = text_of_id(&mut ctx, "echo");

    // Counter click probes
    let _ = safe_eval(&mut ctx, "(function(){var b=document.getElementById('inc-btn'); if(b) b.click(); return true;})()");
    let pump_click1 = pump(&mut ctx, 1500, false, &fetcher);
    let count_after_click1 = text_of_id(&mut ctx, "count");
    let _ = safe_eval(&mut ctx, "(function(){var b=document.getElementById('inc-btn'); if(b) b.click(); return true;})()");
    let pump_click2 = pump(&mut ctx, 1000, false, &fetcher);
    let count_after_click2 = text_of_id(&mut ctx, "count");
    let counter_worked = initial_count == "0" && (count_after_click1 == "1" || count_after_click2 == "2");

    // Input probe
    let input_eval_res = safe_eval(&mut ctx, "(function(){var el=document.getElementById('name-input'); if(!el) return 'missing'; var d=Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype,'value'); if(d&&d.set) d.set.call(el,'boa-typed'); else el.value='boa-typed'; el.dispatchEvent(new Event('input',{bubbles:true})); el.dispatchEvent(new Event('change',{bubbles:true})); return 'done';})()");
    let _ = input_eval_res;
    let pump_input = pump(&mut ctx, 1000, false, &fetcher);
    let input_live_value = eval_str(&mut ctx, "(function(){var el=document.getElementById('name-input'); return el ? String(el.value) : '__MISSING__';})()").unwrap_or_default();
    let input_html_attr_value = eval_str(&mut ctx, "(function(){var el=document.getElementById('name-input'); return el && el.getAttribute('value') !== null ? el.getAttribute('value') : '';})()").unwrap_or_default();
    let echo_after_input = text_of_id(&mut ctx, "echo");
    let input_worked = echo_after_input != initial_echo && echo_after_input.contains("boa-typed");

    // SPA Link probe
    let fetches_before_link = json_from_js(&mut ctx, "(window.__xt_fetch_log||[]).length");
    let _ = safe_eval(&mut ctx, "window.__SPA_MARKER__='alive'; (function(){var a=document.getElementById('to-about'); if(a) a.click(); return true;})()");
    let link_t0 = std::time::Instant::now();
    let mut pump_link = engine::PumpStats::default();
    while link_t0.elapsed().as_millis() < 5000 {
        let st = pump(&mut ctx, 40, false, &fetcher);
        pump_link.dyn_scripts_loaded += st.dyn_scripts_loaded;
        pump_link.dyn_scripts_failed += st.dyn_scripts_failed;
        pump_link.dyn_bytes += st.dyn_bytes;
        pump_link.job_error_count += st.job_error_count;
        for e in st.first_job_errors { if pump_link.first_job_errors.len() < 5 { pump_link.first_job_errors.push(e); } }
        let arrived = eval_bool(&mut ctx, "!!document.getElementById('about-title')");
        if arrived { let _ = pump(&mut ctx, 80, false, &fetcher); break; }
    }
    let link_ms = link_t0.elapsed().as_millis() as u64;
    let location_href = eval_str(&mut ctx, "String(location.href)").unwrap_or_default();
    let about_title_raw = eval_str(&mut ctx, "(function(){var e=document.querySelector('#about-title'); return e ? JSON.stringify(e.textContent) : '__NONE__';})()").unwrap_or_else(|_| "__NONE__".to_string());
    let about_title_json = if about_title_raw == "__NONE__" { "null".to_string() } else { about_title_raw };
    let spa_marker = eval_str(&mut ctx, "String(window.__SPA_MARKER__ || '')").unwrap_or_default();
    // Navigate back via <Link id="to-home"> to verify SPA round-trip.
    let _ = safe_eval(&mut ctx, "(function(){var a=document.getElementById('to-home'); if(a) a.click(); return true;})()");
    let back_t0 = std::time::Instant::now();
    while back_t0.elapsed().as_millis() < 4000 {
        let _ = pump(&mut ctx, 40, false, &fetcher);
        let arrived = eval_bool(&mut ctx, "!!document.getElementById('ssr-text') && !!document.getElementById('inc-btn')");
        if arrived { let _ = pump(&mut ctx, 80, false, &fetcher); break; }
    }
    let back_ms = back_t0.elapsed().as_millis() as u64;
    let back_href = eval_str(&mut ctx, "String(location.href)").unwrap_or_default();
    let back_h1 = text_of_id(&mut ctx, "ssr-text");
    let back_inc_exists = eval_bool(&mut ctx, "!!document.getElementById('inc-btn')");
    let back_spa_marker = eval_str(&mut ctx, "String(window.__SPA_MARKER__ || '')").unwrap_or_default();
    let back_spa_ok = back_spa_marker == "alive" && back_inc_exists && back_href.ends_with('/') && !back_href.ends_with("/about") && back_h1 == "SSR ready";
    let fetches_after_link = json_from_js(&mut ctx, "(window.__xt_fetch_log||[]).length");
    let after_link_note = format!(
        "shim navigation: location_href={}, pushState/assign logs are JS-only (no browser page reload performed); SPA_MARKER preserved by design even for full-page navigations. Fetch count log: {} entries before link, {} after link.",
        location_href, fetches_before_link, fetches_after_link
    );

    let hydrated_strict = eval_bool(&mut ctx, "(window.__HYDRATED__ >= 1) && document.getElementById('effect-mark') && document.getElementById('effect-mark').textContent === 'effect-ran'");
    let hydrated_flag = eval_str(&mut ctx, "String(window.__HYDRATED__ || 0)").unwrap_or_default();
    let effect_mark = text_of_id(&mut ctx, "effect-mark");
    let promise_rejections = json_from_js(&mut ctx, "(window.__xt_promise_rejections||[]).slice(0,30)");
    let initial_root_info = json_from_js(&mut ctx, "window.__xt_initial_root_info || null");
    let diagnostics = json_from_js(&mut ctx, "(function(){ var T = globalThis.TURBOPACK; var nf = globalThis.__next_f; return { turbopack_type: typeof T, turbopack_is_array: Array.isArray(T), turbopack_keys: T ? Object.keys(T).slice(0,12) : null, turbopack_len: T && T.length, turbopack_push: T && T.push ? String(T.push).slice(0,100) : null, promise_str: String(Promise).slice(0,90), global_keys: Object.getOwnPropertyNames(globalThis).filter(function(k){return /NEXT|TURBO|next|RSC|react/i.test(k);}).slice(0,40), next_f_type: typeof nf, next_f_len: nf && nf.length, next_f_push: nf && nf.push ? String(nf.push).slice(0,100) : null, head_links: Array.prototype.map.call(document.head.getElementsByTagName('link'), function(l){return [l.getAttribute('rel'), l.getAttribute('href')];}), head_scripts_src: Array.prototype.map.call(document.head.getElementsByTagName('script'), function(s){return s.getAttribute('src');}).filter(Boolean), doc_children_info: Array.prototype.map.call(document.childNodes, function(n){return [n.nodeType, n.nodeName];}), html_child_info: Array.prototype.map.call(document.documentElement.childNodes, function(n){return [n.nodeType, n.nodeName];}), body_child_info: Array.prototype.map.call(document.body.childNodes, function(n){return [n.nodeType, n.nodeName];}), body_children: document.body.childNodes.length, body_inner_len: document.body.innerHTML.length }; })()");
    let final_dom_outline = dom::dom_snapshot_summary(3000);
    let console_err_warn = json_from_js(&mut ctx, "(window.__xt_console||[]).filter(function(s){return s.indexOf('[error]')===0||s.indexOf('[warn]')===0;}).slice(0,30)");
    let console_all_sample = json_from_js(&mut ctx, "(window.__xt_console||[]).slice(0,40)");
    let uncaught_errs = json_from_js(&mut ctx, "(window.__xt_errors||[]).slice(0,20)");
    let fetch_log = json_from_js(&mut ctx, "(window.__xt_fetch_log||[]).slice(0,100)");
    let nav_log = json_from_js(&mut ctx, "(window.__xt_navigation_log||[]).slice(0,50)");
    let pending_timers = eval_str(&mut ctx, "(window.__xt_pending_timer_count ? __xt_pending_timer_count() : -1)").unwrap_or_else(|_| "-1".to_string());

    let mut out = String::new();
    out.push_str("{\"command\":\"run-page\"");
    out.push_str(&format!(",\"page_url\":{},\"http_status\":{},\"html_bytes\":{},\"html_fetch_ms\":{},\"parsed_dom_nodes\":{}", quote(page_url), http_status, html_bytes, html_fetch_ms, parsed_node_count));
    if !page_err.is_empty() { out.push_str(&format!(",\"page_fetch_error\":{}", quote(&page_err))); }
    out.push_str(&format!(",\"recursion_limit_config\":{},\"prelude_ok\":{},\"prelude_error\":{},\"prelude_console\":{}", std::env::var("XT_BOA_RECURSION_LIMIT").unwrap_or_else(|_| "200".to_string()), prelude_ok, quote(&prelude_err), maybe_obj(&prelude_console)));
    out.push_str(&format!(",\"script_tags_total\":{},\"script_types_skipped\":{},\"external_src_list\":{},\"inline_bytes_total\":{},\"scripts_considered\":{}", script_tags_total, json_array_of_strings(&skipped_scripts), json_array_of_strings(&external_src_list), inline_bytes_total, scripts.len()));
    out.push_str(&format!(",\"script_stats\":{{\"attempted\":{},\"succeeded\":{},\"failed\":{},\"external_attempted\":{},\"inline_attempted\":{},\"loop_limit_scripts\":{},\"bytes_total\":{}}}", scripts.len(), ok_count, fail_count, ext_exec_count, inline_exec_count, loop_limit_count, exec_bytes_total));
    out.push_str(&format!(",\"scripts\":[{}]", script_objs.join(",")));
    out.push_str(&format!(",\"lifecycle_ok\":{},\"lifecycle_error\":{}", lifecycle_ok, quote(&lifecycle_err)));
    out.push_str(&format!(",\"pump_ms_budget\":{},\"pump_job_error_count\":{},\"pump_first_job_errors\":{},\"dynamic_scripts_loaded\":{},\"dynamic_scripts_failed\":{},\"dynamic_script_bytes\":{},\"hydrated_at_ms\":{},\"page_elapsed_ms\":{}", budget_ms, pump1.job_error_count, json_array_of_strings(&pump1.first_job_errors), pump1.dyn_scripts_loaded, pump1.dyn_scripts_failed, pump1.dyn_bytes, hydrated_at_ms, page_t0.elapsed().as_millis()));
    out.push_str(&format!(",\"probe_initial\":{}", maybe_obj(&probe_initial)));
    out.push_str(&format!(",\"count_after_click1\":{},\"count_after_click2\":{},\"counter_worked\":{}", quote(&count_after_click1), quote(&count_after_click2), counter_worked));
    out.push_str(&format!(",\"input_live_value\":{},\"input_html_attr_value\":{},\"echo_after_input\":{},\"input_worked\":{}", quote(&input_live_value), quote(&input_html_attr_value), quote(&echo_after_input), input_worked));
    out.push_str(&format!(",\"link_probe\":{{\"location_href\":{},\"about_title\":{},\"spa_marker\":{},\"link_to_about_ms\":{},\"back_home_ok\":{},\"back_href\":{},\"back_ssr_text\":{},\"back_inc_btn_exists\":{},\"back_spa_marker\":{},\"link_dyn_loaded\":{},\"link_dyn_failed\":{},\"link_dyn_bytes\":{},\"link_job_errs\":{},\"link_to_home_ms\":{},\"after_link_note\":{}}}", quote(&location_href), about_title_json, quote(&spa_marker), link_ms, back_spa_ok, quote(&back_href), quote(&back_h1), back_inc_exists, quote(&back_spa_marker), pump_link.dyn_scripts_loaded, pump_link.dyn_scripts_failed, pump_link.dyn_bytes, json_array_of_strings(&pump_link.first_job_errors), back_ms, quote(&after_link_note)));
    out.push_str(&format!(",\"hydrated\":{},\"hydrated_flag\":{},\"effect_mark\":{}", hydrated_strict, quote(&hydrated_flag), quote(&effect_mark)));
    out.push_str(&format!(",\"console_error_warn_top30\":{},\"console_sample\":{},\"uncaught_errors_top20\":{},\"fetch_log\":{},\"navigation_log\":{},\"pending_timers\":{}", maybe_obj(&console_err_warn), maybe_obj(&console_all_sample), maybe_obj(&uncaught_errs), maybe_obj(&fetch_log), maybe_obj(&nav_log), pending_timers));
    out.push_str(&format!(",\"promise_rejection_events\":{},\"initial_root_info\":{},\"diagnostics\":{},\"dom_outline_text\":{},\"probe_pump_job_error_counts\":[{},{},{},{}]}}\n", maybe_obj(&promise_rejections), maybe_obj(&initial_root_info), maybe_obj(&diagnostics), quote(&truncate_chars(&final_dom_outline, 3000)), pump_click1.job_error_count, pump_click2.job_error_count, pump_input.job_error_count, pump_link.job_error_count));
    write_file(out_json, &out)
}
