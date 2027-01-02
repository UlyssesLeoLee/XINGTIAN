//! In-process `--self-test`: spins an internal `127.0.0.1:0` HTTP server and verifies
//! native DOM (comments, serialization, fragment expansion, attribute order, live input
//! value descriptor), `currentScript` (external initial and dynamic), events (delegation,
//! remove, preventDefault, `on*`), timers/microtask ordering, UTF-8 TextEncoder/Decoder,
//! location/history, custom headers + 307 redirect + progressive multi-chunk fetch reader,
//! and real Promise rejection tracking (with one explicitly labeled injected rejection).

use aiweb_core::json::{field, JsonValue};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::{engine, host, page::PageRuntime};

struct ServerState {
    stop: AtomicBool,
    hop1_rsc_ok: AtomicBool,
    hop2_rsc_ok: AtomicBool,
    rsc_requests: AtomicU64Counter,
}

type AtomicU64Counter = std::sync::atomic::AtomicU64;

fn write_simple_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle_conn(mut stream: TcpStream, state: &ServerState) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut reader = match stream.try_clone() {
        Ok(s) => BufReader::new(s),
        Err(_) => return,
    };
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    let mut rsc_header_val = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        if line == "\r\n" || line == "\n" || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("rsc") {
                rsc_header_val = v.trim().to_string();
            }
        }
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    let target = parts.get(1).copied().unwrap_or("/");
    let path_only = target.split('?').next().unwrap_or("/");

    match path_only {
        "/" | "/page" => {
            let html = r#"<!doctype html><html><head><title>selftest fixture</title><script src="/ext.js"></script></head>
<body><!--$--><div id="c">0</div><!--/$--><input id="inp" value="initial"><button id="btn">go</button><div id="parent"><button id="child">c</button></div><script>window.__INLINE_RAN__ = 7;</script></body></html>"#;
            write_simple_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            );
        }
        "/ext.js" => {
            let js = b"(function(){ window.__EXT_CS_OK__ = !!(document.currentScript && String(document.currentScript.src).indexOf('/ext.js') >= 0); window.__EXT_EXEC__ = 1; })();";
            write_simple_response(&mut stream, "200 OK", "application/javascript", js);
        }
        "/dyn.js" => {
            let js = b"window.__DYN_CS_OK__ = !!(document.currentScript && String(document.currentScript.src).indexOf('/dyn.js') >= 0);";
            write_simple_response(&mut stream, "200 OK", "application/javascript", js);
        }
        "/rsc" => {
            let is_second_hop = target.contains("_rsc=1");
            if !is_second_hop {
                if rsc_header_val == "1" {
                    state.hop1_rsc_ok.store(true, Ordering::SeqCst);
                }
                let head = "HTTP/1.1 307 Temporary Redirect\r\nLocation: /rsc?_rsc=1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.flush();
            } else {
                if rsc_header_val == "1" {
                    state.hop2_rsc_ok.store(true, Ordering::SeqCst);
                }
                state.rsc_requests.fetch_add(1, Ordering::SeqCst);
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                if stream.write_all(head.as_bytes()).is_err() {
                    return;
                }
                for piece in ["alpha-", "beta-", "gamma"] {
                    let frame = format!("{:x}\r\n{piece}\r\n", piece.len());
                    if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
                        return;
                    }
                    thread::sleep(Duration::from_millis(60));
                }
                let _ = stream.write_all(b"0\r\n\r\n");
                let _ = stream.flush();
            }
        }
        "/ack" => {
            write_simple_response(&mut stream, "200 OK", "text/plain", b"ack-ok");
        }
        _ => {
            write_simple_response(&mut stream, "404 Not Found", "text/plain", b"not found");
        }
    }
}

fn start_server() -> Result<(u16, Arc<ServerState>, thread::JoinHandle<()>), String> {
    let listener =
        TcpListener::bind("127.0.0.1:0").map_err(|e| format!("selftest bind failed: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("selftest local_addr failed: {e}"))?
        .port();
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("selftest nonblocking failed: {e}"))?;
    let state = Arc::new(ServerState {
        stop: AtomicBool::new(false),
        hop1_rsc_ok: AtomicBool::new(false),
        hop2_rsc_ok: AtomicBool::new(false),
        rsc_requests: AtomicU64Counter::new(0),
    });
    let st_thread = Arc::clone(&state);
    let handle = thread::spawn(move || {
        while !st_thread.stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    let s2 = Arc::clone(&st_thread);
                    thread::spawn(move || handle_conn(stream, &s2));
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
    });
    Ok((port, state, handle))
}

fn count_lines(src: &str) -> usize {
    src.lines().count()
}

/// Deterministic bounded wait (ADV-15): runs pump + microtask drain on every
/// slice, requires the condition to hold for `settle_polls` consecutive slices,
/// and performs a short final bounded retry pass before giving up.
fn wait_settled<F>(timeout: Duration, settle_polls: usize, mut tick: F) -> bool
where
    F: FnMut() -> bool,
{
    let start = Instant::now();
    let mut stable = 0usize;
    while start.elapsed() < timeout {
        if tick() {
            stable += 1;
            if stable >= settle_polls {
                return true;
            }
        } else {
            stable = 0;
        }
        thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..3 {
        if tick() {
            return true;
        }
    }
    false
}

fn pump_and_run_jobs(rt: &mut PageRuntime, ms: u64) {
    if let Some(ctx) = rt.ctx.as_mut() {
        engine::pump(ctx, ms, false, None);
        let _ = engine::safe_run_jobs(ctx);
    }
}

pub fn run_self_test(out_path: &str) -> i32 {
    let mut checks: Vec<(String, JsonValue)> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let mut detail_notes: Vec<String> = Vec::new();

    let mut record = |name: &str, ok: bool, note: &str| {
        if !ok {
            failures.push(format!("{name}: {note}"));
        }
        checks.push((name.to_string(), JsonValue::Bool(ok)));
    };

    let server = start_server();
    let (port, state, server_join) = match server {
        Ok(s) => s,
        Err(e) => {
            let j = JsonValue::obj(vec![
                field("passed", JsonValue::Bool(false)),
                field("fatal", JsonValue::str(e)),
            ]);
            let _ = std::fs::write(out_path, j.to_json_string());
            return 1;
        }
    };
    let base = format!("http://127.0.0.1:{port}");

    let mut rt = PageRuntime::new();
    let init_res = rt.init_page(&format!("{base}/start?x=1"));
    record("init_page_ok", init_res.is_ok(), &format!("{init_res:?}"));
    record(
        "location_initial_href_pathname",
        rt.eval_js_bool(&format!(
            "location.href === '{base}/start?x=1' && location.pathname === '/start'"
        )),
        "location href/pathname mismatch after init_page",
    );

    // history.pushState updates pathname and logs pushState:<url> without reload.
    let _ = rt.eval_rpc("history.pushState({page:1}, '', '/pushed?p=2');");
    let nav_has_push = host::NAV_LOG.with(|v| {
        v.borrow()
            .iter()
            .any(|s| s.starts_with("pushState:") && s.ends_with("/pushed?p=2"))
    });
    record(
        "location_history_pushstate",
        rt.eval_js_bool("location.pathname === '/pushed' && location.search === '?p=2'")
            && nav_has_push,
        &format!("pathname/nav log mismatch; nav_has_push={nav_has_push}"),
    );

    // Full navigate to fixture page with external and inline scripts and RSC comments.
    let nav = rt.navigate(&format!("{base}/page"), 3000);
    let nav_ok = nav.get("ok").and_then(JsonValue::as_bool) == Some(true);
    record(
        "navigate_fixture_ok",
        nav_ok,
        &format!("nav result: {}", nav.to_json_string()),
    );

    record(
        "comment_parse_preserved_and_node_type_8",
        rt.eval_js_bool(
            "(function(){ const html = document.documentElement.outerHTML; const c = document.createElement('div'); c.innerHTML = '<!--$--><span>x</span><!--/$-->'; const f = c.firstChild; return html.indexOf('<!--$-->') >= 0 && html.indexOf('<!--/$-->') >= 0 && f && f.nodeType === 8 && f.nodeName === '#comment' && document.body.textContent.indexOf('$') === -1; })()",
        ),
        "comment node/outerHTML check failed",
    );
    record(
        "comment_excluded_from_text_content",
        rt.eval_js_bool("document.body.textContent.indexOf('$') === -1"),
        "body textContent included comment",
    );
    record(
        "inner_outer_html_roundtrip",
        rt.eval_js_bool(
            "(function(){ const a = document.createElement('div'); a.innerHTML = '<p class=\"k\">hi</p><!--tail-->'; const outer = a.outerHTML; const b = document.createElement('div'); b.innerHTML = a.innerHTML; return b.innerHTML === a.innerHTML && outer.indexOf('<p') >= 0 && outer.indexOf('tail') >= 0; })()",
        ),
        "innerHTML/outerHTML roundtrip mismatch",
    );
    record(
        "fragment_append_expands_and_empties",
        rt.eval_js_bool(
            "(function(){ const f = document.createDocumentFragment(); const s1 = document.createElement('span'); s1.textContent = 'A'; const s2 = document.createElement('span'); s2.textContent = 'B'; f.appendChild(s1); f.appendChild(s2); const box = document.createElement('div'); box.appendChild(f); return box.childNodes.length === 2 && box.firstChild === s1 && box.lastChild === s2 && f.childNodes.length === 0 && f.textContent === ''; })()",
        ),
        "fragment append did not expand/empty",
    );
    record(
        "attribute_at_live_order",
        rt.eval_js_bool(
            "(function(){ const el = document.createElement('div'); el.setAttribute('data-z', '9'); el.setAttribute('data-a', '1'); const names = el.getAttributeNames(); return names.length === 2 && names[0] === 'data-z' && names[1] === 'data-a' && el.attributes.length === 2 && el.attributes.item(0).value === '9'; })()",
        ),
        "attribute order/item mismatch",
    );
    record(
        "html_input_native_value_descriptor",
        rt.eval_js_bool(
            "(function(){ const d = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value'); if (!d || typeof d.get !== 'function' || typeof d.set !== 'function') return false; const el = document.createElement('input'); el.setAttribute('value', 'attr-default'); d.set.call(el, 'live-dirty'); return el.value === 'live-dirty' && el.getAttribute('value') === 'attr-default' && Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set !== undefined; })()",
        ),
        "HTMLInputElement.prototype native value descriptor missing or wrong live semantics",
    );
    record(
        "oninput_property_and_input_instanceof",
        rt.eval_js_bool("'oninput' in document.createElement('div') && document.createElement('input') instanceof HTMLInputElement && document.createElement('textarea') instanceof HTMLTextAreaElement && document.createElement('iframe') instanceof HTMLIFrameElement"),
        "'oninput' in el or instanceof failed",
    );
    record(
        "wrapper_identity_stable",
        rt.eval_js_bool("document.getElementById('c') === document.getElementById('c') && document.querySelector('#c') === document.getElementById('c')"),
        "wrapper cache identity failed",
    );
    record(
        "current_script_initial_external",
        rt.eval_js_bool("window.__EXT_CS_OK__ === true && window.__EXT_EXEC__ === 1 && window.__INLINE_RAN__ === 7 && document.currentScript === null"),
        "__EXT_CS_OK__ not true",
    );

    // Dynamic external script insertion via appendChild -> currentScript stack during eval.
    let _ = rt.eval_rpc("var ds = document.createElement('script'); ds.src = '/dyn.js'; document.body.appendChild(ds);");
    let _ = engine::pump(rt.ctx.as_mut().unwrap(), 800, false, None);
    record(
        "current_script_dynamic_external",
        rt.eval_js_bool("window.__DYN_CS_OK__ === true"),
        "dynamic script currentScript mismatch",
    );
    record(
        "dynamic_script_counters",
        host::DYN_LOADED.with(|c| c.get()) >= 1 && host::DYN_FAILED.with(|c| c.get()) == 0,
        "dyn loaded/failed counters unexpected",
    );

    // Events: bubbling order, capture order, removeEventListener, preventDefault, on* property.
    record(
        "event_capture_bubble_delegation_order",
        rt.eval_js_bool(
            "(function(){ const log = []; window.__evLog = log; const p = document.getElementById('parent'); const c = document.getElementById('child'); p.addEventListener('click', function(){ log.push('cap'); }, true); c.addEventListener('click', function(){ log.push('target'); }); p.addEventListener('click', function(ev){ log.push('bubble:' + (ev.target === c)); }); c.click(); return log.join(',') === 'cap,target,bubble:true'; })()",
        ),
        "capture/target/bubble delegation order mismatch",
    );
    record(
        "event_remove_listener",
        rt.eval_js_bool(
            "(function(){ const b = document.getElementById('btn'); let n = 0; function fn(){ n += 1; } b.addEventListener('click', fn); b.click(); b.removeEventListener('click', fn); b.click(); return n === 1; })()",
        ),
        "removeEventListener did not stop callback",
    );
    record(
        "event_prevent_default_and_on_property",
        rt.eval_js_bool(
            "(function(){ const el = document.createElement('button'); document.body.appendChild(el); let onCount = 0; el.onclick = function(){ onCount += 1; }; el.click(); const ev = new Event('cancelable-x', { bubbles: true, cancelable: true }); el.addEventListener('cancelable-x', function(e){ e.preventDefault(); }); const dispatched = el.dispatchEvent(ev); const nonCancel = new Event('nc', { cancelable: false }); nonCancel.preventDefault(); return onCount === 1 && dispatched === false && ev.defaultPrevented === true && nonCancel.defaultPrevented === false; })()",
        ),
        "preventDefault or on* property handler failed",
    );

    // Timers & microtasks FIFO: Promise.then before queueMicrotask, both before setTimeout(0).
    let _ = rt.eval_rpc(
        "window.__order = []; Promise.resolve().then(function(){ window.__order.push('promise'); }); queueMicrotask(function(){ window.__order.push('micro'); }); setTimeout(function(){ window.__order.push('timer'); }, 0);",
    );
    let _ = engine::safe_run_jobs(rt.ctx.as_mut().unwrap());
    let pre_timer_order = rt
        .eval_rpc("window.__order.join(',')")
        .get("value_string")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();
    let _ = engine::pump(rt.ctx.as_mut().unwrap(), 80, false, None);
    let post_timer_order = rt
        .eval_rpc("window.__order.join(',')")
        .get("value_string")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();
    record(
        "timers_and_microtask_fifo_order",
        pre_timer_order == "promise,micro" && post_timer_order == "promise,micro,timer",
        &format!("order pre='{pre_timer_order}' post='{post_timer_order}'"),
    );

    // UTF-8 TextEncoder/TextDecoder including Chinese and supplementary-plane emoji.
    record(
        "text_encoder_decoder_utf8_roundtrip",
        rt.eval_js_bool("(function(){ const s = '中文测试🙂ASCII-123'; return new TextDecoder().decode(new TextEncoder().encode(s)) === s; })()"),
        "UTF-8 encode/decode mismatch",
    );

    // Fetch custom headers + 307 redirect + progressive multi-chunk ReadableStream reads.
    let fetch_js = format!(
        r#"(function(){{
  window.__SELF_FETCH__ = {{ chunks: 0, texts: [], doneCalls: 0, finished: false, status: 0, okFlag: false, bodyText: '', readerDone: false }};
  fetch({url}, {{ method: 'GET', headers: {{ RSC: '1' }} }}).then(function(r) {{
    var st = window.__SELF_FETCH__;
    st.status = r.status; st.okFlag = r.ok;
    var reader = r.body.getReader(); var dec = new TextDecoder();
    function loopRead() {{
      return reader.read().then(function(res) {{
        st.doneCalls += 1;
        if (res.done) {{ st.readerDone = true; st.finished = true; st.bodyText = st.texts.join(''); window.__SELF_FETCH_OK__ = (st.bodyText === 'alpha-beta-gamma' && st.status === 200 && st.chunks >= 3); return; }}
        st.chunks += 1; st.texts.push(dec.decode(res.value)); return loopRead();
      }});
    }}
    return loopRead();
  }}).catch(function(err) {{ window.__SELF_FETCH__.error = String(err && err.stack ? err.stack : err); window.__SELF_FETCH__.finished = true; }});
  return 'started';
}})()"#,
        url = aiweb_core::json::quote_str(&format!("{base}/rsc"))
    );
    let _ = rt.eval_rpc(&fetch_js);
    let _ = wait_settled(Duration::from_secs(6), 2, || {
        pump_and_run_jobs(&mut rt, 40);
        rt.eval_js_bool("!!(window.__SELF_FETCH__ && window.__SELF_FETCH__.finished)")
    });
    record(
        "fetch_custom_headers_307_both_hops",
        state.hop1_rsc_ok.load(Ordering::SeqCst) && state.hop2_rsc_ok.load(Ordering::SeqCst),
        &format!(
            "hop1={} hop2={}",
            state.hop1_rsc_ok.load(Ordering::SeqCst),
            state.hop2_rsc_ok.load(Ordering::SeqCst)
        ),
    );
    let fetch_snap = rt.eval_rpc("window.__SELF_FETCH__");
    let fetch_json = fetch_snap
        .get("value_json")
        .and_then(JsonValue::as_str)
        .unwrap_or("{}");
    let parsed_fetch = aiweb_core::json::parse_json(fetch_json).unwrap_or(JsonValue::Null);
    let got_chunks = parsed_fetch
        .get("chunks")
        .and_then(JsonValue::as_u64)
        .unwrap_or(0);
    let got_text = parsed_fetch
        .get("bodyText")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    let reader_done = parsed_fetch
        .get("readerDone")
        .and_then(JsonValue::as_bool)
        .unwrap_or(false);
    let st_status = parsed_fetch
        .get("status")
        .and_then(JsonValue::as_u64)
        .unwrap_or(0);
    record(
        "fetch_progressive_multi_chunk_reader_done",
        reader_done
            && got_chunks >= 3
            && got_text == "alpha-beta-gamma"
            && st_status == 200
            && rt.eval_js_bool("window.__SELF_FETCH_OK__ === true"),
        &format!("parsed={fetch_json}"),
    );

    // Also verify `response.text()` convenience method resolves complete body bytes.
    let _ = rt.eval_rpc(&format!(
        "window.__TEXT_METHOD_OK__ = false; fetch({}).then(function(r){{ return r.text(); }}).then(function(t){{ window.__TEXT_METHOD_OK__ = (t === 'alpha-beta-gamma'); }});",
        aiweb_core::json::quote_str(&format!("{base}/rsc?_rsc=1"))
    ));
    let _ = wait_settled(Duration::from_secs(6), 2, || {
        pump_and_run_jobs(&mut rt, 40);
        rt.eval_js_bool("window.__TEXT_METHOD_OK__ === true")
    });
    record(
        "response_text_method_resolves",
        rt.eval_js_bool("window.__TEXT_METHOD_OK__ === true"),
        "r.text() did not resolve expected text",
    );

    let snap_pre_err = rt.snapshot();
    let fetch_log_len = snap_pre_err
        .get("fetch_log")
        .and_then(JsonValue::as_array)
        .map(|a| a.len())
        .unwrap_or(0);
    let pre_rej = host::PROMISE_REJECTIONS.with(|v| v.borrow().len());
    let pre_uncaught = host::UNCAUGHT_ERRORS.with(|v| v.borrow().len()) as u64
        + host::JOB_ERRORS.with(|c| c.get());
    let pre_console_err = host::CONSOLE_ERRORS.with(|c| c.get());
    record(
        "fetch_log_has_real_requests",
        fetch_log_len >= 2,
        &format!("fetch_log len {fetch_log_len}"),
    );
    record(
        "zero_promise_rejections",
        pre_rej == 0,
        &format!("count={pre_rej}"),
    );
    record(
        "zero_uncaught_errors",
        pre_uncaught == 0,
        &format!("count={pre_uncaught}"),
    );
    record(
        "zero_console_errors",
        pre_console_err == 0,
        &format!("count={pre_console_err}"),
    );

    // Explicitly verify pure-Rust rejection tracker catches a real rejection.
    let rej_before = host::PROMISE_REJECTIONS.with(|v| v.borrow().len());
    let _ = rt.eval_rpc("Promise.reject(new Error('intentional-selftest-rejection-probe'));");
    let _ = wait_settled(Duration::from_secs(2), 2, || {
        pump_and_run_jobs(&mut rt, 30);
        host::PROMISE_REJECTIONS.with(|v| v.borrow().len()) > rej_before
    });
    let rej_after = host::PROMISE_REJECTIONS.with(|v| v.borrow().len());
    detail_notes.push(format!(
        "rejection_tracker_delta={}",
        rej_after.saturating_sub(rej_before)
    ));
    record(
        "rejection_tracker_catches_injected_rejection",
        rej_after > rej_before,
        &format!("before={rej_before} after={rej_after}"),
    );
    // Reset the one injected probe rejection so self-test final state is clean (documented).
    host::PROMISE_REJECTIONS.with(|v| v.borrow_mut().clear());
    host::REJECTED_PROMISES.with(|v| v.borrow_mut().clear());

    let all_passed = failures.is_empty() && checks.iter().all(|(_, v)| v.as_bool() == Some(true));

    state.stop.store(true, Ordering::SeqCst);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
    let _ = server_join.join();

    // Release all thread-local GC handles before dropping the Boa Context so process
    // exit TLS destructors never touch a torn-down Boa GC heap.
    host::clear_context_locals();
    rt.ctx.take();
    drop(rt);

    let bjs_lines = count_lines(engine::BOOTSTRAP_JS);
    let bjs_bytes = engine::BOOTSTRAP_JS.len();
    let streams_lines = count_lines(engine::STREAMS_JS);
    let streams_bytes = engine::STREAMS_JS.len();

    let check_count = checks.len();
    let mut root_fields = vec![
        field("command", JsonValue::str("xt-js-runtime-selftest")),
        field("passed", JsonValue::Bool(all_passed)),
        field("checks", JsonValue::obj(checks)),
        field(
            "failures",
            JsonValue::arr(failures.iter().map(JsonValue::str).collect()),
        ),
        field("bootstrap_js_lines", JsonValue::num_u64(bjs_lines as u64)),
        field("bootstrap_js_bytes", JsonValue::num_u64(bjs_bytes as u64)),
        field("streams_js_lines", JsonValue::num_u64(streams_lines as u64)),
        field("streams_js_bytes", JsonValue::num_u64(streams_bytes as u64)),
        field(
            "js_glue_total_lines",
            JsonValue::num_u64((bjs_lines + streams_lines) as u64),
        ),
        field(
            "js_glue_total_bytes",
            JsonValue::num_u64((bjs_bytes + streams_bytes) as u64),
        ),
        field("js_glue_sha256", JsonValue::str(engine::js_glue_sha256())),
        field(
            "sitecustomize_sha256",
            JsonValue::str(aiweb_core::js_runtime::bootstrap_sha256()),
        ),
        field(
            "notes",
            JsonValue::arr(detail_notes.iter().map(JsonValue::str).collect()),
        ),
    ];
    if !all_passed {
        // Keep detailed notes for failed assertions.
        root_fields.push(field(
            "failure_count",
            JsonValue::num_u64(failures.len() as u64),
        ));
    }

    let json_text = JsonValue::obj(root_fields).to_json_string();
    let write_ok = if let Some(parent) = std::path::Path::new(out_path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(out_path, &json_text).is_ok()
    } else {
        std::fs::write(out_path, &json_text).is_ok()
    };
    if !write_ok {
        eprintln!("self-test failed to write output JSON to {out_path}");
        return 1;
    }
    println!(
        "self-test passed={} checks={} failures={} js_glue_lines={} js_glue_bytes={} out={}",
        all_passed,
        check_count,
        failures.len(),
        bjs_lines + streams_lines,
        bjs_bytes + streams_bytes,
        out_path
    );
    if !all_passed {
        for f in &failures {
            eprintln!("self-test FAIL {f}");
        }
    }
    if all_passed {
        0
    } else {
        1
    }
}
