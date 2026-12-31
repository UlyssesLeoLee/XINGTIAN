//! P19-03 integration tests for bounded session state export/restore
//! (`export_session_state` / `import_session_state`).
//!
//! Exercises pool + REST exposure, non-exposure on MCP (31 tools unchanged),
//! selector stability across the pool's own selector engine, egress/TLS refusal
//! atomicity, honest partial field counts, handoff 409 fencing, forged epoch
//! rejection (live epoch used), payload/version/tab-count bounds and cookie/password
//! exclusion. Loopback fixture HTTP only; no Chromium/JS/TLS claim is made.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use aiweb_console::headless_api::handle_request;
use aiweb_console::headless_http::HttpRequest;
use aiweb_console::headless_json::{field, parse_json, JsonValue};
use aiweb_console::headless_pool::{HeadlessPool, CANONICAL_OPS};
use aiweb_console::mcp_protocol::{handle_json_rpc_message, McpSessionContext};
use aiweb_console::mcp_tools::{call_tool_via_pool, tool_name_to_op, PoolMcpExecutor};

const PASSWORD_PLAINTEXT: &str = "s3cr3t-pass";
const COOKIE_MARKER: &str = "cookie-secret-marker-98765";

fn s(v: &str) -> JsonValue {
    JsonValue::str(v)
}
fn u(v: u64) -> JsonValue {
    JsonValue::num_u64(v)
}
fn b(v: bool) -> JsonValue {
    JsonValue::Bool(v)
}
fn o(pairs: &[(&str, JsonValue)]) -> JsonValue {
    JsonValue::Object(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), v.clone()))
            .collect(),
    )
}

fn jstr<'a>(v: &'a JsonValue, key: &str) -> &'a str {
    v.get(key)
        .and_then(JsonValue::as_str)
        .unwrap_or_else(|| panic!("missing string key '{key}' in {v}"))
}

fn ju64(v: &JsonValue, key: &str) -> u64 {
    v.get(key)
        .and_then(JsonValue::as_u64)
        .unwrap_or_else(|| panic!("missing u64 key '{key}' in {v}"))
}

fn jf64(v: &JsonValue, key: &str) -> f64 {
    v.get(key)
        .and_then(JsonValue::as_f64)
        .unwrap_or_else(|| panic!("missing number key '{key}' in {v}"))
}

struct FixtureSite {
    base_url: String,
    port: u16,
    pages: Arc<Mutex<HashMap<String, String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl FixtureSite {
    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base_url, path)
    }

    fn set_page(&self, path: &str, html: &str) {
        self.pages
            .lock()
            .unwrap()
            .insert(path.to_string(), html.to_string());
    }
}

impl Drop for FixtureSite {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn filler_html(n: usize) -> String {
    let mut out = String::new();
    for i in 0..n {
        out.push_str(&format!(
            "<p>Filler row {i} for scroll height testing with enough words to wrap across lines in the layout engine.</p>"
        ));
    }
    out
}

fn page1_html() -> String {
    format!(
        "<html><head><title>Form One</title></head><body>\
         <h1>Form One Heading</h1>\
         <form id=\"f1\">\
         <input type=\"text\" id=\"user\" name=\"user\" value=\"init-user\">\
         <input type=\"text\" name=\"city\" value=\"init-city\">\
         <textarea id=\"bio\" name=\"bio\">init-bio</textarea>\
         <select id=\"color\" name=\"color\"><option value=\"red\">Red</option><option value=\"blue\">Blue</option></select>\
         <input type=\"password\" id=\"pw\" name=\"pw\" value=\"\">\
         <input type=\"file\" id=\"upload\" name=\"upload\">\
         <input type=\"checkbox\" id=\"agree\" name=\"agree\">\
         <input type=\"hidden\" id=\"hid\" name=\"hid\" value=\"hidden-csrf-like-secret-value\">\
         </form>{}</body></html>",
        filler_html(90)
    )
}

fn page2_html() -> String {
    format!(
        "<html><head><title>Form Two</title></head><body>\
         <h1>Form Two Heading</h1><form><input type=\"text\" id=\"title\" name=\"title\" value=\"t0\"></form>\
         {}</body></html>",
        filler_html(40)
    )
}

fn start_fixture_site() -> FixtureSite {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();

    let mut initial = HashMap::new();
    initial.insert("/page1".to_string(), page1_html());
    initial.insert("/page2".to_string(), page2_html());
    initial.insert(
        "/cookie".to_string(),
        format!(
            "<html><body><form><input id=\"c\" name=\"c\" type=\"text\" value=\"cv\"></form>{}</body></html>",
            filler_html(20)
        ),
    );
    initial.insert(
        "/plain".to_string(),
        "<html><body><p>plain</p></body></html>".to_string(),
    );
    let pages = Arc::new(Mutex::new(initial));
    let pages_srv = Arc::clone(&pages);
    let stop = Arc::new(AtomicBool::new(false));
    let stop_srv = Arc::clone(&stop);

    let handle = thread::spawn(move || {
        while !stop_srv.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let pages_c = Arc::clone(&pages_srv);
                    thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut buf = Vec::new();
                        let mut byte = [0u8; 1];
                        while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16_384 {
                            match stream.read(&mut byte) {
                                Ok(1) => buf.push(byte[0]),
                                _ => break,
                            }
                        }
                        let text = String::from_utf8_lossy(&buf).to_string();
                        let path = text
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/")
                            .split('?')
                            .next()
                            .unwrap_or("/")
                            .to_string();
                        let html_opt = pages_c.lock().unwrap().get(&path).cloned();
                        let cookie_hdr = if path == "/cookie" {
                            format!("Set-Cookie: fixture_sid={COOKIE_MARKER}; Path=/\r\n")
                        } else {
                            String::new()
                        };
                        let (status, body) = match html_opt {
                            Some(h) => ("HTTP/1.1 200 OK\r\n", h),
                            None => (
                                "HTTP/1.1 404 Not Found\r\n",
                                "<html><body>missing</body></html>".to_string(),
                            ),
                        };
                        let resp = format!(
                            "{status}Content-Type: text/html; charset=utf-8\r\n{cookie_hdr}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                        let _ = stream.flush();
                    });
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    FixtureSite {
        base_url: format!("http://127.0.0.1:{port}"),
        port,
        pages,
        stop,
        handle: Some(handle),
    }
}

fn create_session(pool: &HeadlessPool, sid: &str, url: &str) {
    pool.execute(
        "session_create",
        &o(&[("session_id", s(sid)), ("initial_url", s(url))]),
    )
    .unwrap_or_else(|e| panic!("session_create {sid} failed: {e:?}"));
}

fn fill_sel(pool: &HeadlessPool, sid: &str, selector: &str, value: &str) {
    pool.execute(
        "fill",
        &o(&[
            ("session_id", s(sid)),
            ("selector", s(selector)),
            ("value", s(value)),
        ]),
    )
    .unwrap_or_else(|e| panic!("fill {selector}={value} failed: {e:?}"));
}

fn read_input_sel(pool: &HeadlessPool, sid: &str, tab_id: Option<u64>, selector: &str) -> String {
    let mut pairs = vec![
        ("session_id".to_string(), s(sid)),
        ("selector".to_string(), s(selector)),
    ];
    if let Some(tid) = tab_id {
        pairs.push(("tab_id".to_string(), u(tid)));
    }
    let args = JsonValue::Object(pairs.into_iter().collect());
    let res = pool
        .execute("input_value", &args)
        .unwrap_or_else(|e| panic!("input_value {selector} failed: {e:?}"));
    jstr(&res, "value").to_string()
}

fn current_url(pool: &HeadlessPool, sid: &str, tab_id: Option<u64>) -> String {
    let info = pool
        .execute("session_info", &o(&[("session_id", s(sid))]))
        .unwrap();
    let tabs = info.get("tabs").and_then(JsonValue::as_array).unwrap();
    let tab = match tab_id {
        Some(tid) => tabs
            .iter()
            .find(|t| t.get("tab_id").and_then(JsonValue::as_u64) == Some(tid))
            .unwrap(),
        None => &tabs[0],
    };
    jstr(tab, "url").to_string()
}

fn jbool(v: &JsonValue, key: &str) -> bool {
    v.get(key).and_then(JsonValue::as_bool).unwrap()
}

fn export_state(pool: &HeadlessPool, sid: &str) -> JsonValue {
    pool.execute("export_session_state", &o(&[("session_id", s(sid))]))
        .expect("export_session_state ok")
}

fn import_state(
    pool: &HeadlessPool,
    sid: &str,
    state: &JsonValue,
) -> Result<JsonValue, aiweb_console::headless_pool::PoolError> {
    pool.execute(
        "import_session_state",
        &o(&[("session_id", s(sid)), ("state", state.clone())]),
    )
}

// ---------------------------------------------------------------------------

#[test]
fn canonical_ops_33_and_mcp_catalog_31_separate() {
    assert_eq!(CANONICAL_OPS.len(), 33);
    assert!(CANONICAL_OPS.contains(&"export_session_state"));
    assert!(CANONICAL_OPS.contains(&"import_session_state"));
    assert_eq!(aiweb_console::mcp_catalog::tool_definitions().len(), 31);
    for name in [
        "browser_export_session_state",
        "browser_import_session_state",
        "export_session_state",
        "import_session_state",
    ] {
        assert_eq!(
            tool_name_to_op(name),
            None,
            "{name} must not map to an MCP op"
        );
    }
}

#[test]
fn export_import_restores_url_and_live_form_values_via_selector_engine() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "src", &site.url("/page1"));
    fill_sel(&pool, "src", "#user", "alice-live");
    fill_sel(&pool, "src", "input[name='city']", "Shanghai");
    fill_sel(&pool, "src", "#bio", "live bio text");
    fill_sel(&pool, "src", "#color", "blue");
    fill_sel(&pool, "src", "#pw", PASSWORD_PLAINTEXT);

    let exported = export_state(&pool, "src");
    assert_eq!(ju64(&exported, "format_version"), 1);
    assert_eq!(jstr(&exported, "source"), "aiweb-headless-pool");
    assert_eq!(ju64(&exported, "active_tab_index"), 0);
    assert_eq!(ju64(&exported, "skipped_password_fields"), 1);
    let tabs = exported.get("tabs").and_then(JsonValue::as_array).unwrap();
    assert_eq!(tabs.len(), 1);
    assert_eq!(jstr(&tabs[0], "url"), site.url("/page1"));
    let form_values = tabs[0].get("form_values").unwrap().as_object().unwrap();
    assert!(!form_values.iter().any(|(k, _)| k.contains("pw")));
    assert!(
        form_values.len() >= 4,
        "expected 4 text fields: {form_values:?}"
    );

    // Every exported selector must parse and match uniquely via the pool's own
    // selector engine (`find_elements` uses the same `selector_query`).
    for (sel, _) in form_values {
        assert!(!sel.starts_with('@') && !sel.contains(':'));
        let found = pool
            .execute(
                "find_elements",
                &o(&[("session_id", s("src")), ("selector", s(sel))]),
            )
            .unwrap();
        let count = found
            .get("count")
            .and_then(JsonValue::as_u64)
            .or_else(|| {
                found
                    .get("elements")
                    .and_then(JsonValue::as_array)
                    .map(|a| a.len() as u64)
            })
            .unwrap_or(0);
        assert_eq!(count, 1, "selector {sel} must uniquely match: {found}");
    }

    // Mutate original tab values, then import into a fresh session by object.
    fill_sel(&pool, "src", "#user", "mutated-value");
    create_session(&pool, "dst", "about:home");
    let imported = import_state(&pool, "dst", &exported).expect("import into fresh session ok");
    assert_eq!(ju64(&imported, "restored_tabs"), 1);
    assert_eq!(ju64(&imported, "skipped_fields"), 0);
    assert_eq!(ju64(&imported, "restored_fields"), form_values.len() as u64);
    assert_eq!(
        imported
            .get("warnings")
            .and_then(JsonValue::as_array)
            .map(|a| a.len()),
        Some(0)
    );
    assert_eq!(current_url(&pool, "dst", None), site.url("/page1"));
    assert_eq!(read_input_sel(&pool, "dst", None, "#user"), "alice-live");
    assert_eq!(read_input_sel(&pool, "dst", None, "#color"), "blue");
    assert_eq!(
        read_input_sel(&pool, "dst", None, "textarea#bio"),
        "live bio text"
    );
    // City selector without spaces: find via attribute selector.
    assert_eq!(
        read_input_sel(&pool, "dst", None, "input[name='city']"),
        "Shanghai"
    );
    // Password was not exported, so target tab's password remains its default "".
    assert_eq!(read_input_sel(&pool, "dst", None, "#pw"), "");

    // Also accept `state` passed as a JSON-encoded string (overwrite original session).
    let imported_str = pool
        .execute(
            "import_session_state",
            &o(&[
                ("session_id", s("src")),
                ("state", s(&exported.to_json_string())),
            ]),
        )
        .expect("string state import ok");
    assert_eq!(ju64(&imported_str, "skipped_fields"), 0);
    assert_eq!(read_input_sel(&pool, "src", None, "#user"), "alice-live");
}

#[test]
fn scroll_position_roundtrips_on_export_and_import() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "sc", &site.url("/page1"));
    pool.execute(
        "viewport",
        &o(&[
            ("session_id", s("sc")),
            ("width", u(800)),
            ("height", u(400)),
        ]),
    )
    .unwrap();
    let scrolled = pool
        .execute("scroll", &o(&[("session_id", s("sc")), ("to_y", u(240))]))
        .unwrap();
    assert!(jf64(&scrolled, "content_height") > jf64(&scrolled, "viewport_height"));
    assert!((jf64(&scrolled, "scroll_y") - 240.0).abs() < 0.5);

    let exported = export_state(&pool, "sc");
    assert!(
        (jf64(
            &exported.get("tabs").and_then(JsonValue::as_array).unwrap()[0],
            "scroll_y"
        ) - 240.0)
            .abs()
            < 0.5
    );

    pool.execute("scroll", &o(&[("session_id", s("sc")), ("to_y", u(0))]))
        .unwrap();
    let imp = import_state(&pool, "sc", &exported).expect("import ok");
    let tab_after = &imp.get("tabs").and_then(JsonValue::as_array).unwrap()[0];
    assert!(jbool(tab_after, "scroll_restored"));
    assert!(
        (jf64(tab_after, "scroll_y") - 240.0).abs() < 1.0,
        "scroll_y after import: {tab_after}"
    );
}

#[test]
fn egress_blocked_url_keeps_original_tab_page_and_continues_other_tabs() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "eg", &site.url("/page1"));
    fill_sel(&pool, "eg", "#user", "must-survive");
    let original_url = current_url(&pool, "eg", None);

    // Two exported tabs: tab 0 points to public non-loopback IP (egress blocked),
    // tab 1 points to valid loopback page 2. Import into session that has 1 tab.
    let base_state = export_state(&pool, "eg");
    let tab0 = replace_field(
        base_state.get("tabs").unwrap().as_array().unwrap()[0].clone(),
        "url",
        s("http://203.0.113.9/egress-test"),
    );

    create_session(&pool, "src2", &site.url("/page2"));
    fill_sel(&pool, "src2", "#title", "second-tab-restored");
    let exp2 = export_state(&pool, "src2");
    let tab1 = exp2.get("tabs").and_then(JsonValue::as_array).unwrap()[0].clone();
    let mut state = replace_field(base_state, "tabs", JsonValue::arr(vec![tab0, tab1]));
    state = replace_field(state, "active_tab_index", u(0));

    let imp = import_state(&pool, "eg", &state).expect("partial failure still returns 200/Ok");
    assert_eq!(ju64(&imp, "restored_tabs"), 1);
    assert_eq!(ju64(&imp, "failed_tabs"), 1);
    let warnings = imp.get("warnings").and_then(JsonValue::as_array).unwrap();
    assert!(!warnings.is_empty());
    assert!(
        warnings.iter().any(|w| jstr(w, "stage") == "navigate"
            && jstr(w, "reason").contains("egress_blocked")),
        "warnings must record egress_blocked: {warnings:?}"
    );
    // Original tab 0 page URL and form live value untouched.
    let info = pool
        .execute("session_info", &o(&[("session_id", s("eg"))]))
        .unwrap();
    let tabs = info.get("tabs").and_then(JsonValue::as_array).unwrap();
    assert_eq!(tabs.len(), 2);
    let tid0 = ju64(&tabs[0], "tab_id");
    let tid1 = ju64(&tabs[1], "tab_id");
    assert_eq!(current_url(&pool, "eg", Some(tid0)), original_url);
    assert_eq!(
        read_input_sel(&pool, "eg", Some(tid0), "#user"),
        "must-survive"
    );
    // Second tab was appended and restored normally.
    assert_eq!(jstr(&tabs[1], "url"), site.url("/page2"));
    assert_eq!(
        read_input_sel(&pool, "eg", Some(tid1), "#title"),
        "second-tab-restored"
    );
}

#[test]
fn https_url_rejected_with_tls_reason_and_preserves_original_page() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "tls", &site.url("/page1"));
    fill_sel(&pool, "tls", "#user", "keep-tls");
    let before_url = current_url(&pool, "tls", None);

    let mut state = export_state(&pool, "tls");
    let tab0 = replace_field(
        state.get("tabs").unwrap().as_array().unwrap()[0].clone(),
        "url",
        s("https://127.0.0.1/secure"),
    );
    state = replace_field(state, "tabs", JsonValue::arr(vec![tab0]));

    let imp = import_state(&pool, "tls", &state).expect("https refusal recorded as warning");
    assert_eq!(ju64(&imp, "restored_tabs"), 0);
    let warnings = imp.get("warnings").and_then(JsonValue::as_array).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| jstr(w, "reason").contains("https_tls_unsupported_pure_std")),
        "https warnings: {warnings:?}"
    );
    assert_eq!(current_url(&pool, "tls", None), before_url);
    assert_eq!(read_input_sel(&pool, "tls", None, "#user"), "keep-tls");
}

fn replace_field(obj: JsonValue, key: &str, value: JsonValue) -> JsonValue {
    let mut entries = obj.as_object().unwrap().to_vec();
    if let Some(slot) = entries.iter_mut().find(|(k, _)| k == key) {
        slot.1 = value;
    } else {
        entries.push((key.to_string(), value));
    }
    JsonValue::Object(entries)
}

#[test]
fn missing_selector_after_dom_drift_counts_only_actual_restored_fields() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    let full_form = "<html><body><form>\
        <input id=\"keep\" name=\"keep\" type=\"text\">\
        <input id=\"gone\" name=\"gone\" type=\"text\">\
        <input id=\"also\" name=\"also\" type=\"text\">\
        </form></body></html>";
    site.set_page("/mutable", full_form);
    create_session(&pool, "drift", &site.url("/mutable"));
    fill_sel(&pool, "drift", "#keep", "K-live");
    fill_sel(&pool, "drift", "#gone", "G-live");
    fill_sel(&pool, "drift", "#also", "A-live");

    let exported = export_state(&pool, "drift");
    // Drift the server DOM so `#gone` no longer exists on the re-fetched page.
    site.set_page(
        "/mutable",
        "<html><body><form>\
         <input id=\"keep\" name=\"keep\" type=\"text\">\
         <p>gone field removed</p>\
         <input id=\"also\" name=\"also\" type=\"text\">\
         </form></body></html>",
    );

    let imp = import_state(&pool, "drift", &exported).expect("import with partial DOM match ok");
    assert_eq!(
        ju64(&imp, "restored_fields"),
        2,
        "only 2 selectors exist now: {imp}"
    );
    assert_eq!(ju64(&imp, "skipped_fields"), 1);
    let tab0 = &imp.get("tabs").and_then(JsonValue::as_array).unwrap()[0];
    assert_eq!(ju64(tab0, "requested_fields"), 3);
    assert_eq!(ju64(tab0, "restored_fields"), 2);
    assert_eq!(ju64(tab0, "skipped_fields"), 1);
    assert_eq!(
        tab0.get("missing_selectors")
            .and_then(JsonValue::as_array)
            .unwrap()
            .len(),
        1
    );
    let warnings = imp.get("warnings").and_then(JsonValue::as_array).unwrap();
    assert!(warnings.iter().any(|w| jstr(w, "stage") == "fill"));
    assert_eq!(read_input_sel(&pool, "drift", None, "#keep"), "K-live");
    assert_eq!(read_input_sel(&pool, "drift", None, "#also"), "A-live");
}

#[test]
fn human_handoff_owner_returns_409_and_leaves_page_and_values_unchanged() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "ho", &site.url("/page1"));
    fill_sel(&pool, "ho", "#user", "before-handoff");

    // Build target state pointing to a different URL with different field value.
    create_session(&pool, "other", &site.url("/page2"));
    fill_sel(&pool, "other", "#title", "should-not-apply");
    let target_state = export_state(&pool, "other");

    // Human takeover on a NON-active tab also fences the whole session import.
    let t1 = pool
        .execute(
            "tab_new",
            &o(&[
                ("session_id", s("ho")),
                ("url", s("about:home")),
                ("activate", b(false)),
            ]),
        )
        .unwrap();
    let tid1 = ju64(&t1, "tab_id");
    pool.execute(
        "handoff",
        &o(&[
            ("session_id", s("ho")),
            ("tab_id", u(tid1)),
            ("action", s("takeover")),
        ]),
    )
    .unwrap();
    let before_url = current_url(&pool, "ho", None);
    let err =
        import_state(&pool, "ho", &target_state).expect_err("human owner must return Err 409");
    assert_eq!(err.code, "control_owner_conflict");
    assert_eq!(err.http_status, 409);
    assert_eq!(current_url(&pool, "ho", None), before_url);
    assert_eq!(read_input_sel(&pool, "ho", None, "#user"), "before-handoff");

    // After release back to agent, same import succeeds.
    pool.execute(
        "handoff",
        &o(&[("session_id", s("ho")), ("action", s("release"))]),
    )
    .unwrap();
    let ok = import_state(&pool, "ho", &target_state).expect("import after release ok");
    assert_eq!(ju64(&ok, "restored_fields"), 1);
    assert_eq!(current_url(&pool, "ho", None), site.url("/page2"));
    assert_eq!(
        read_input_sel(&pool, "ho", None, "#title"),
        "should-not-apply"
    );
}

#[test]
fn include_cookies_rejected_and_export_omits_cookie_password_and_epoch_fields() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "sec", &site.url("/cookie"));
    pool.execute(
        "navigate",
        &o(&[("session_id", s("sec")), ("url", s(&site.url("/page1")))]),
    )
    .unwrap();
    fill_sel(&pool, "sec", "#pw", PASSWORD_PLAINTEXT);
    fill_sel(&pool, "sec", "#hid", "hidden-csrf-like-secret-value");

    let err = pool
        .execute(
            "export_session_state",
            &o(&[("session_id", s("sec")), ("include_cookies", b(true))]),
        )
        .expect_err("include_cookies=true must be refused");
    assert_eq!(err.code, "invalid_argument");
    assert_eq!(err.http_status, 400);

    // Non-boolean invalid values also fail 400.
    let err2 = pool
        .execute(
            "export_session_state",
            &o(&[("session_id", s("sec")), ("include_cookies", s("yes"))]),
        )
        .expect_err("invalid include_cookies type refused");
    assert_eq!(err2.code, "invalid_argument");

    let exported = pool
        .execute("export_session_state", &o(&[("session_id", s("sec"))]))
        .unwrap();
    let serialized = exported.to_json_string();
    let lower = serialized.to_ascii_lowercase();
    assert!(
        !serialized.contains(PASSWORD_PLAINTEXT),
        "password plaintext leaked: {serialized}"
    );
    assert!(
        !lower.contains("cookie"),
        "word cookie must not appear in export JSON"
    );
    assert!(
        !serialized.contains(COOKIE_MARKER),
        "cookie jar value leaked"
    );
    assert!(
        !serialized.contains("hidden-csrf-like-secret-value"),
        "hidden input secret leaked"
    );
    assert!(!serialized.contains("\"epoch\""));
    assert!(!serialized.contains("data_base64"));
    assert!(!serialized.contains("handoff"));
    assert_eq!(ju64(&exported, "skipped_password_fields"), 1);
}

#[test]
fn forged_epoch_fields_in_import_json_are_ignored_in_favor_of_live_epoch() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "ep", &site.url("/page1"));
    // Advance the real handoff epoch via takeover + release so live epoch != 0.
    pool.execute(
        "handoff",
        &o(&[("session_id", s("ep")), ("action", s("takeover"))]),
    )
    .unwrap();
    pool.execute(
        "handoff",
        &o(&[("session_id", s("ep")), ("action", s("release"))]),
    )
    .unwrap();
    fill_sel(&pool, "ep", "#user", "epoch-safe-value");
    let base_export = export_state(&pool, "ep");

    let epoch_before = ju64(
        &pool
            .execute("session_info", &o(&[("session_id", s("ep"))]))
            .unwrap(),
        "epoch",
    );

    for forged in [0u64, 999_999u64] {
        let mut forged_state = replace_field(base_export.clone(), "epoch", u(forged));
        let tabs: Vec<JsonValue> = forged_state
            .get("tabs")
            .and_then(JsonValue::as_array)
            .unwrap()
            .iter()
            .map(|t| replace_field(t.clone(), "epoch", u(forged)))
            .collect();
        forged_state = replace_field(forged_state, "tabs", JsonValue::arr(tabs));
        forged_state = replace_field(forged_state, "ref", s("@999"));

        fill_sel(&pool, "ep", "#user", "temporary-other-value");
        let imp = import_state(&pool, "ep", &forged_state)
            .unwrap_or_else(|e| panic!("forged epoch {forged} must be ignored: {e:?}"));
        assert!(ju64(&imp, "restored_fields") >= 1, "{imp}");
        assert_eq!(
            read_input_sel(&pool, "ep", None, "#user"),
            "epoch-safe-value"
        );
        let epoch_after = ju64(
            &pool
                .execute("session_info", &o(&[("session_id", s("ep"))]))
                .unwrap(),
            "epoch",
        );
        assert_eq!(
            epoch_after, epoch_before,
            "import must not alter handoff epoch"
        );
    }
}

#[test]
fn format_version_tab_count_and_1mib_payload_bounds_enforced() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "val", &site.url("/page1"));
    fill_sel(&pool, "val", "#user", "stay-put");

    for bad_version in [Some(u(0)), Some(u(2)), Some(s("1")), Some(b(true)), None] {
        let mut st = JsonValue::obj(vec![field("tabs", JsonValue::arr(vec![]))]);
        if let Some(v) = &bad_version {
            st = JsonValue::obj(vec![
                field("tabs", JsonValue::arr(vec![])),
                field("format_version", v.clone()),
            ]);
        }
        let err = import_state(&pool, "val", &st).expect_err("bad format_version rejected");
        assert_eq!(err.code, "invalid_argument", "version {bad_version:?}");
        assert_eq!(err.http_status, 400);
    }

    // Non-array tabs and tabs.len() == 17 rejected.
    let not_arr = JsonValue::obj(vec![field("format_version", u(1)), field("tabs", s("bad"))]);
    let e_na = import_state(&pool, "val", &not_arr).unwrap_err();
    assert_eq!(e_na.code, "invalid_argument");
    assert_eq!(e_na.http_status, 400);

    let tab_stub = o(&[("url", s("about:home"))]);
    let tabs17 = JsonValue::arr(vec![tab_stub; 17]);
    let too_many = o(&[("format_version", u(1)), ("tabs", tabs17)]);
    let e17 = import_state(&pool, "val", &too_many).unwrap_err();
    assert_eq!(e17.code, "invalid_argument");
    assert_eq!(e17.http_status, 400);

    // > 1 MiB payload (both object and string form) rejected.
    let big = o(&[
        ("format_version", u(1)),
        ("tabs", JsonValue::arr(vec![])),
        ("pad", s(&"x".repeat(1_100_000))),
    ]);
    assert!(big.to_json_string().len() > 1_048_576);
    let eb1 = import_state(&pool, "val", &big).unwrap_err();
    assert_eq!(eb1.code, "invalid_argument");
    assert_eq!(eb1.http_status, 400);
    let eb2 = pool
        .execute(
            "import_session_state",
            &o(&[
                ("session_id", s("val")),
                ("state", s(&big.to_json_string())),
            ]),
        )
        .unwrap_err();
    assert_eq!(eb2.code, "invalid_argument");
    assert_eq!(eb2.http_status, 400);

    // Malformed JSON string state and non-object/non-string state rejected 400.
    for bad_state in [s("{not-json"), JsonValue::arr(vec![]), u(7)] {
        let e = import_state(&pool, "val", &bad_state).unwrap_err();
        assert_eq!(e.code, "invalid_argument");
        assert_eq!(e.http_status, 400);
    }

    assert_eq!(current_url(&pool, "val", None), site.url("/page1"));
    assert_eq!(read_input_sel(&pool, "val", None, "#user"), "stay-put");
}

#[test]
fn multi_tab_export_close_and_new_session_import_restores_active_tab() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "mt", &site.url("/page1"));
    fill_sel(&pool, "mt", "#user", "tab-zero-user");

    let t1 = pool
        .execute(
            "tab_new",
            &o(&[
                ("session_id", s("mt")),
                ("initial_url", s(&site.url("/page2"))),
            ]),
        )
        .unwrap();
    let tid1 = ju64(&t1, "tab_id");
    let tab1_id = ju64(
        &pool
            .execute("session_info", &o(&[("session_id", s("mt"))]))
            .unwrap(),
        "active_tab_id",
    );
    assert_eq!(tid1, tab1_id);
    fill_sel(&pool, "mt", "#title", "tab-one-title");

    pool.execute(
        "tab_new",
        &o(&[("session_id", s("mt")), ("url", s("about:home"))]),
    )
    .unwrap();
    pool.execute(
        "tab_select",
        &o(&[("session_id", s("mt")), ("tab_id", u(tid1))]),
    )
    .unwrap();

    let exported = export_state(&pool, "mt");
    assert_eq!(ju64(&exported, "active_tab_index"), 1);
    let ex_tabs = exported.get("tabs").and_then(JsonValue::as_array).unwrap();
    assert_eq!(ex_tabs.len(), 3);
    assert_eq!(jstr(&ex_tabs[2], "url"), "about:home");

    // Close tabs 2 and 1 in original session so only tab 0 remains, then re-import.
    for _ in 0..2 {
        pool.execute("tab_close", &o(&[("session_id", s("mt"))]))
            .unwrap();
    }
    assert_eq!(
        pool.execute("session_info", &o(&[("session_id", s("mt"))]))
            .unwrap()
            .get("tab_count")
            .and_then(JsonValue::as_u64),
        Some(1)
    );
    let imp_same = import_state(&pool, "mt", &exported).expect("re-import recreates closed tabs");
    assert_eq!(ju64(&imp_same, "restored_tabs"), 3);
    assert_eq!(ju64(&imp_same, "active_tab_index"), 1);
    let info_mt = pool
        .execute("session_info", &o(&[("session_id", s("mt"))]))
        .unwrap();
    let mt_tabs = info_mt.get("tabs").and_then(JsonValue::as_array).unwrap();
    let mt_tid0 = ju64(&mt_tabs[0], "tab_id");
    let mt_tid1 = ju64(&mt_tabs[1], "tab_id");
    assert_eq!(
        read_input_sel(&pool, "mt", Some(mt_tid1), "#title"),
        "tab-one-title"
    );
    assert_eq!(
        read_input_sel(&pool, "mt", Some(mt_tid0), "#user"),
        "tab-zero-user"
    );

    // Import into a completely separate new session too.
    create_session(&pool, "mt-fresh", "about:home");
    import_state(&pool, "mt-fresh", &exported).unwrap();
    let info = pool
        .execute("session_info", &o(&[("session_id", s("mt-fresh"))]))
        .unwrap();
    assert_eq!(info.get("tab_count").and_then(JsonValue::as_u64), Some(3));
    let fresh_tabs = info.get("tabs").and_then(JsonValue::as_array).unwrap();
    assert_eq!(ju64(&info, "active_tab_id"), ju64(&fresh_tabs[1], "tab_id"));
    assert_eq!(
        read_input_sel(
            &pool,
            "mt-fresh",
            Some(ju64(&fresh_tabs[1], "tab_id")),
            "#title"
        ),
        "tab-one-title"
    );
    let tabs = info.get("tabs").and_then(JsonValue::as_array).unwrap();
    assert_eq!(jstr(&tabs[2], "url"), "about:home");
}

#[test]
fn rest_endpoints_end_to_end_over_real_browserd_tcp_server() {
    let site = start_fixture_site();
    let bin = env!("CARGO_BIN_EXE_aiweb-browserd");
    let mut child = Command::new(bin)
        .args(["--port", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            if let Some(pos) = line.find("http://127.0.0.1:") {
                let digits: String = line[pos + "http://127.0.0.1:".len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                let _ = tx.send(digits.parse::<u16>().unwrap_or(0));
            }
        }
    });
    let port = rx.recv_timeout(Duration::from_secs(15)).unwrap();
    assert!(port > 0);
    let addr = format!("127.0.0.1:{port}");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if TcpStream::connect(&addr).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (st, created) = http_post(
            &addr,
            "/api/v1/sessions",
            &format!(
                "{{\"session_id\":\"rest1\",\"initial_url\":\"{}\"}}",
                site.url("/page1")
            ),
        );
        assert_eq!(st, 200, "create session: {created}");

        // Fill via REST flat route so REST export captures live value.
        let (st_fill, _) = http_post(
            &addr,
            "/api/v1/sessions/rest1/fill",
            r##"{"selector":"#user","value":"rest-live-value"}"##,
        );
        assert_eq!(st_fill, 200);

        // Export via session-scoped path and `/api/v1/sessions/state/export` alias.
        let (st_exp, exported) =
            http_post(&addr, "/api/v1/sessions/rest1/export_session_state", "{}");
        assert_eq!(st_exp, 200, "export REST: {exported}");
        assert!(jbool(&exported, "ok"));
        assert_eq!(ju64(&exported, "format_version"), 1);
        assert_eq!(ju64(&exported, "tab_count"), 1);

        let (st_exp2, exp2) = http_post(
            &addr,
            "/api/v1/sessions/state/export",
            "{\"session_id\":\"rest1\"}",
        );
        assert_eq!(st_exp2, 200);
        assert_eq!(ju64(&exp2, "tab_count"), 1);

        // Mutate and restore via import endpoint.
        http_post(
            &addr,
            "/api/v1/sessions/rest1/fill",
            r##"{"selector":"#user","value":"dirty"}"##,
        );
        let pure_state: JsonValue = JsonValue::Object(
            exported
                .as_object()
                .unwrap()
                .iter()
                .filter(|(k, _)| k != "ok")
                .cloned()
                .collect(),
        );
        let imp_args = o(&[("session_id", s("rest1")), ("state", pure_state)]);
        let (st_imp, imp_resp) = http_post(
            &addr,
            "/api/v1/sessions/state/import",
            &imp_args.to_json_string(),
        );
        assert_eq!(st_imp, 200, "import REST: {imp_resp}");
        assert!(jbool(&imp_resp, "ok"));
        assert!(ju64(&imp_resp, "restored_fields") >= 1);

        let (st_iv, iv) = http_post(
            &addr,
            "/api/v1/sessions/rest1/input_value",
            r##"{"selector":"#user"}"##,
        );
        assert_eq!(st_iv, 200);
        assert_eq!(jstr(&iv, "value"), "rest-live-value");

        // Parameter errors via REST return HTTP 400 with invalid_argument code.
        let (st_bad, bad) = http_post(
            &addr,
            "/api/v1/sessions/rest1/import_session_state",
            r#"{"state":{"format_version":"1","tabs":[]}}"#,
        );
        assert_eq!(st_bad, 400, "bad version must be 400: {bad}");
        assert_eq!(jstr(bad.get("error").unwrap(), "code"), "invalid_argument");

        let (st_ck, ck) = http_post(
            &addr,
            "/api/v1/sessions/state/export",
            "{\"session_id\":\"rest1\",\"include_cookies\":true}",
        );
        assert_eq!(st_ck, 400);
        assert_eq!(jstr(ck.get("error").unwrap(), "code"), "invalid_argument");

        let (st_raw, raw_body) =
            http_post(&addr, "/api/v1/sessions/state/import", "{not valid json");
        assert_eq!(st_raw, 400, "raw malformed JSON body: {raw_body}");
    }));

    let _ = child.kill();
    let _ = child.wait();
    if let Err(p) = result {
        std::panic::resume_unwind(p);
    }
}

fn http_post(addr: &str, path: &str, body: &str) -> (u16, JsonValue) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status: u16 = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let raw_body = text.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
    let parsed = parse_json(raw_body).unwrap_or_else(|e| panic!("response not JSON ({e}): {text}"));
    (status, parsed)
}

#[test]
fn mcp_tools_list_and_tools_call_do_not_expose_state_io() {
    let pool = HeadlessPool::new();
    let executor = PoolMcpExecutor(pool.clone());
    let mut ctx = McpSessionContext::default();
    let init = JsonValue::obj(vec![
        field("jsonrpc", JsonValue::str("2.0")),
        field("id", u(1)),
        field("method", JsonValue::str("initialize")),
        field(
            "params",
            o(&[
                ("protocolVersion", s("2025-11-25")),
                ("capabilities", JsonValue::obj(vec![])),
                (
                    "clientInfo",
                    o(&[("name", s("p19-state-io-test")), ("version", s("1"))]),
                ),
            ]),
        ),
    ]);
    let _ = handle_json_rpc_message(&executor, &init, &mut ctx).unwrap();

    let list_resp = handle_json_rpc_message(
        &executor,
        &JsonValue::obj(vec![
            field("jsonrpc", JsonValue::str("2.0")),
            field("id", u(2)),
            field("method", JsonValue::str("tools/list")),
        ]),
        &mut ctx,
    )
    .unwrap();
    let tools = list_resp
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(tools.len(), 31);
    for t in tools {
        let name = jstr(t, "name");
        assert!(
            !name.contains("session_state"),
            "unexpected MCP tool {name}"
        );
    }

    for bad_name in [
        "browser_export_session_state",
        "browser_import_session_state",
        "export_session_state",
        "import_session_state",
    ] {
        let call_resp = handle_json_rpc_message(
            &executor,
            &JsonValue::obj(vec![
                field("jsonrpc", JsonValue::str("2.0")),
                field("id", u(3)),
                field("method", JsonValue::str("tools/call")),
                field(
                    "params",
                    o(&[("name", s(bad_name)), ("arguments", JsonValue::obj(vec![]))]),
                ),
            ]),
            &mut ctx,
        )
        .unwrap();
        let result = call_resp
            .get("result")
            .expect("tools/call returns result object");
        assert!(jbool(result, "isError"), "{bad_name} must be isError:true");
        let code = result
            .get("structuredContent")
            .and_then(|sc| sc.get("error"))
            .and_then(|e| e.get("code"))
            .and_then(JsonValue::as_str);
        assert_eq!(code, Some("tool_not_found"), "{bad_name}: {call_resp}");

        // Also check REST-style bare pool op name is rejected by MCP bridge directly.
        let direct = call_tool_via_pool(&pool, bad_name, &JsonValue::obj(vec![]));
        assert!(jbool(&direct, "isError"));
    }

    // Pool `execute` itself DOES support both canonical ops (proving pool 33).
    create_session(&pool, "mcp_pool", "about:home");
    let exp = pool
        .execute("export_session_state", &o(&[("session_id", s("mcp_pool"))]))
        .unwrap();
    assert_eq!(ju64(&exp, "format_version"), 1);
}

#[test]
fn rest_in_process_handle_request_and_method_guards() {
    let site = start_fixture_site();
    let pool = HeadlessPool::new();
    create_session(&pool, "rp", &site.url("/page1"));
    fill_sel(&pool, "rp", "#user", "inproc");

    let req = HttpRequest {
        method: "POST".to_string(),
        path: "/api/v1/export_session_state".to_string(),
        query: Vec::new(),
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: b"{\"session_id\":\"rp\"}".to_vec(),
    };
    let resp = handle_request(&pool, &req);
    assert_eq!(resp.status, 200);
    let body = parse_json(std::str::from_utf8(&resp.body).unwrap()).unwrap();
    assert_eq!(ju64(&body, "format_version"), 1);

    // GET on POST-only state endpoints -> 405.
    let get_req = HttpRequest {
        method: "GET".to_string(),
        path: "/api/v1/export_session_state".to_string(),
        query: Vec::new(),
        headers: Vec::new(),
        body: Vec::new(),
    };
    assert_eq!(handle_request(&pool, &get_req).status, 405);

    // Unknown MCP-style REST path absent -> 404.
    let bad_path = HttpRequest {
        method: "POST".to_string(),
        path: "/api/v1/browser_export_session_state".to_string(),
        query: Vec::new(),
        headers: Vec::new(),
        body: b"{}".to_vec(),
    };
    assert_eq!(handle_request(&pool, &bad_path).status, 404);
}
