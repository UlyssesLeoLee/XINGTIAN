//! P15 D1 integration tests for the headless session pool, pure-std PNG/base64,
//! HTTP/1.1 parsing + Origin guards, `/api/v1` REST router and `aiweb-browserd`.
//!
//! These tests exercise the native pure-`std` HTML/CSS subset engine against a
//! local loopback fixture server and built-in `about:` pages. They do NOT claim
//! Chromium/WebKit compatibility, JS, TLS or OS-sandbox/security acceptance.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use aiweb_console::headless_api::handle_request;
use aiweb_console::headless_http::{
    origin_is_allowed, read_http_request, HttpRequest, HttpResponse, MAX_BODY_BYTES,
    MAX_HEADER_BLOCK_BYTES,
};
use aiweb_console::headless_json::{parse_json, JsonValue};
use aiweb_console::headless_png::{base64_encode, encode_bgra_png, sha256_hex_bytes};
use aiweb_console::headless_pool::{
    selector_query, HeadlessPool, MAX_SESSIONS, MAX_TABS_PER_SESSION,
};
use aiweb_core::html::HtmlDocument;

fn s(v: &str) -> JsonValue {
    JsonValue::str(v)
}
fn n(v: u64) -> JsonValue {
    JsonValue::num_u64(v)
}
fn f(v: f64) -> JsonValue {
    JsonValue::num_f64(v)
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
        .unwrap_or_else(|| panic!("missing string key '{key}' in {v}"))
        .as_str()
        .unwrap_or_else(|| panic!("key '{key}' is not a string in {v}"))
}

fn ju64(v: &JsonValue, key: &str) -> u64 {
    v.get(key)
        .unwrap_or_else(|| panic!("missing u64 key '{key}' in {v}"))
        .as_u64()
        .unwrap_or_else(|| panic!("key '{key}' is not u64 in {v}"))
}

fn jf64(v: &JsonValue, key: &str) -> f64 {
    v.get(key)
        .unwrap_or_else(|| panic!("missing f64 key '{key}' in {v}"))
        .as_f64()
        .unwrap_or_else(|| panic!("key '{key}' is not f64 in {v}"))
}

fn jbool(v: &JsonValue, key: &str) -> bool {
    v.get(key)
        .unwrap_or_else(|| panic!("missing bool key '{key}' in {v}"))
        .as_bool()
        .unwrap_or_else(|| panic!("key '{key}' is not bool in {v}"))
}

/// Independent test-side RFC 4648 base64 decoder (no dependency on production decoder).
fn test_b64_decode(input: &str) -> Vec<u8> {
    fn val(c: u8) -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            other => panic!("unexpected base64 byte {other}"),
        }
    }
    let clean: Vec<u8> = input.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    assert_eq!(clean.len() % 4, 0);
    let mut out = Vec::new();
    for chunk in clean.as_chunks::<4>().0 {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        let mut n = 0u32;
        for &c in chunk.iter() {
            n = (n << 6) | if c == b'=' { 0 } else { val(c) };
        }
        out.push(((n >> 16) & 0xFF) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if pad < 1 {
            out.push((n & 0xFF) as u8);
        }
    }
    out
}

struct TestSite {
    base_url: String,
    hits: Arc<AtomicUsize>,
}

fn home_html() -> String {
    let mut filler = String::new();
    for i in 0..45 {
        filler.push_str(&format!(
            "<p class=\"filler\">Filler paragraph {i} alpha repeated token</p>"
        ));
    }
    format!(
        "<html><head><title>Alpha Home</title></head><body>\
         <h1>Alpha Heading</h1><h2>Details Section</h2>\
         <p id=\"intro\" class=\"intro note\">Welcome alpha marker</p>\
         <div id=\"wrap\" class=\"card box\">\
         <a id=\"lnk2\" class=\"nav-link\" href=\"/page2\">Go to page two</a>\
         <span>Middle text</span>\
         <a id=\"rel\" href=\"page2?x=1\">Relative second</a></div>\
         <ul><li class=\"item\">First item</li><li class=\"item\">Second item</li><li class=\"other\">Third item</li></ul>\
         <button type=\"button\">Non link button</button>{filler}</body></html>"
    )
}

fn start_site() -> TestSite {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_srv = Arc::clone(&hits);
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut stream) = incoming else { break };
            let hits_c = Arc::clone(&hits_srv);
            thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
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
                hits_c.fetch_add(1, Ordering::SeqCst);
                let (status_line, body) = match path.as_str() {
                    "/" | "/index.html" => ("HTTP/1.1 200 OK\r\n", home_html()),
                    "/page2" => (
                        "HTTP/1.1 200 OK\r\n",
                        "<html><head><title>Beta Two</title></head><body><h1>Beta Two Heading</h1><a id=\"home-link\" href=\"/\">Back home</a><p>Beta page unique body marker</p></body></html>".to_string(),
                    ),
                    _ => ("HTTP/1.1 404 Not Found\r\n", "<html><head><title>Missing</title></head><body>not found</body></html>".to_string()),
                };
                let resp = format!(
                    "{status_line}Content-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            });
        }
    });
    TestSite {
        base_url: format!("http://127.0.0.1:{}", addr.port()),
        hits,
    }
}

// ---------------------------------------------------------------------------
// Session pool tests
// ---------------------------------------------------------------------------

#[test]
fn session_crud_capacity_and_default_lifecycle() {
    let pool = HeadlessPool::new();
    let created = pool
        .execute(
            "session_create",
            &o(&[("session_id", s("alpha")), ("label", s("Alpha session"))]),
        )
        .unwrap();
    assert_eq!(jstr(&created, "session_id"), "alpha");
    assert!(jbool(&created, "in_memory_only"));

    let dup = pool
        .execute("session_create", &o(&[("session_id", s("alpha"))]))
        .unwrap_err();
    assert_eq!(dup.code, "session_already_exists");
    assert_eq!(dup.http_status, 409);

    let info = pool
        .execute("session_info", &o(&[("session_id", s("alpha"))]))
        .unwrap();
    assert_eq!(ju64(&info, "tab_count"), 1);

    let missing = pool
        .execute("session_info", &o(&[("session_id", s("missing"))]))
        .unwrap_err();
    assert_eq!(missing.code, "session_not_found");
    assert_eq!(missing.http_status, 404);

    let t2 = pool
        .execute("tab_new", &o(&[("session_id", s("alpha"))]))
        .unwrap();
    let t2_id = ju64(&t2, "tab_id");
    let first_tab_id = info
        .get("active_tab_id")
        .and_then(JsonValue::as_u64)
        .unwrap();
    assert_ne!(t2_id, first_tab_id);
    assert!(jbool(&t2, "active"));

    let tabs = pool
        .execute("tab_list", &o(&[("session_id", s("alpha"))]))
        .unwrap();
    assert_eq!(ju64(&tabs, "count"), 2);
    assert_eq!(ju64(&tabs, "active_tab_id"), t2_id);

    let selected = pool
        .execute(
            "tab_select",
            &o(&[
                ("session_id", s("alpha")),
                ("tab_id", s(&t2_id.to_string())),
            ]),
        )
        .unwrap();
    assert_eq!(ju64(&selected, "tab_id"), t2_id);

    let closed = pool
        .execute(
            "tab_close",
            &o(&[("session_id", s("alpha")), ("tab_id", n(t2_id))]),
        )
        .unwrap();
    assert_eq!(ju64(&closed, "closed_tab_id"), t2_id);
    assert_eq!(ju64(&closed, "remaining_tabs"), 1);

    // Closing the last tab auto-opens a fresh about:home tab (never reusing tab_id).
    let last_closed = pool
        .execute("tab_close", &o(&[("session_id", s("alpha"))]))
        .unwrap();
    assert_eq!(ju64(&last_closed, "remaining_tabs"), 1);
    let replacement_id = ju64(&last_closed, "active_tab_id");
    assert_ne!(replacement_id, first_tab_id);
    assert_ne!(replacement_id, t2_id);

    // Unknown tab error.
    let bad_tab = pool
        .execute(
            "tab_select",
            &o(&[("session_id", s("alpha")), ("tab_id", n(999_999))]),
        )
        .unwrap_err();
    assert_eq!(bad_tab.code, "tab_not_found");
    assert_eq!(bad_tab.http_status, 404);

    let closed_sess = pool
        .execute("session_close", &o(&[("session_id", s("alpha"))]))
        .unwrap();
    assert_eq!(jstr(&closed_sess, "closed"), "alpha");
    assert!(pool
        .execute("session_info", &o(&[("session_id", s("alpha"))]))
        .is_err());

    // Omitted session_id auto-creates and later re-creates "default".
    let default_tabs = pool.execute("tab_list", &o(&[])).unwrap();
    assert_eq!(jstr(&default_tabs, "session_id"), "default");
    pool.execute("session_close", &o(&[("session_id", s("default"))]))
        .unwrap();
    let default_again = pool.execute("session_info", &o(&[])).unwrap();
    assert_eq!(jstr(&default_again, "session_id"), "default");

    // Session capacity limit (fresh isolated pool).
    let cap_pool = HeadlessPool::new();
    let mut minted_ids = Vec::new();
    for _ in 0..MAX_SESSIONS {
        let s_j = cap_pool.execute("session_create", &o(&[])).unwrap();
        minted_ids.push(jstr(&s_j, "session_id").to_string());
    }
    assert_eq!(minted_ids[0], "s1");
    assert_eq!(minted_ids[1], "s2");
    let over = cap_pool.execute("session_create", &o(&[])).unwrap_err();
    assert_eq!(over.code, "capacity_exceeded");
    assert_eq!(over.http_status, 429);

    // Per-session tab capacity limit.
    let tab_pool = HeadlessPool::new();
    for _ in 1..MAX_TABS_PER_SESSION {
        tab_pool.execute("tab_new", &o(&[])).unwrap();
    }
    let tab_over = tab_pool.execute("tab_new", &o(&[])).unwrap_err();
    assert_eq!(tab_over.code, "capacity_exceeded");
}

#[test]
fn navigate_snapshot_click_stale_and_history() {
    let site = start_site();
    let home = format!("{}/", site.base_url);
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &o(&[
            ("session_id", s("nav1")),
            ("viewport_width", f(900.0)),
            ("viewport_height", f(400.0)),
        ]),
    )
    .unwrap();

    let nav = pool
        .execute(
            "navigate",
            &o(&[("session_id", s("nav1")), ("url", s(&home))]),
        )
        .unwrap();
    assert_eq!(jstr(&nav, "url"), home);
    assert_eq!(jstr(&nav, "title"), "Alpha Home");
    assert_eq!(jstr(&nav, "owner"), "AGENT");

    let snap = pool
        .execute("snapshot", &o(&[("session_id", s("nav1"))]))
        .unwrap();
    assert_eq!(jstr(&snap, "scope"), "viewport");
    assert!(!jbool(&snap, "text_truncated"));
    let refs = snap.get("refs").and_then(JsonValue::as_array).unwrap();
    assert!(!refs.is_empty());
    let link_entry = refs
        .iter()
        .find(|r| jstr(r, "label").contains("Go to page two"))
        .expect("link ref present in snapshot");
    let link_ref = jstr(link_entry, "ref").to_string();
    assert!(link_ref.starts_with('@'));

    let clicked = pool
        .execute(
            "click",
            &o(&[("session_id", s("nav1")), ("ref", s(&link_ref))]),
        )
        .unwrap();
    assert_eq!(jstr(&clicked, "result_kind"), "navigated");
    assert_eq!(jstr(&clicked, "url"), format!("{}/page2", site.base_url));
    assert_eq!(jstr(&clicked, "target"), format!("{}/page2", site.base_url));

    // Old @N ref without fresh snapshot is rejected as stale_snapshot (409).
    let stale_ref = pool
        .execute(
            "click",
            &o(&[("session_id", s("nav1")), ("ref", s(&link_ref))]),
        )
        .unwrap_err();
    assert_eq!(stale_ref.code, "stale_snapshot");
    assert_eq!(stale_ref.http_status, 409);

    // Back / forward / reload and navigate action alias.
    let back = pool
        .execute("back", &o(&[("session_id", s("nav1"))]))
        .unwrap();
    assert!(jbool(&back, "changed"));
    assert_eq!(jstr(&back, "url"), home);
    let fwd = pool
        .execute("forward", &o(&[("session_id", s("nav1"))]))
        .unwrap();
    assert_eq!(jstr(&fwd, "url"), format!("{}/page2", site.base_url));
    let reload = pool
        .execute("reload", &o(&[("session_id", s("nav1"))]))
        .unwrap();
    assert_eq!(jstr(&reload, "title"), "Beta Two");
    // Drain back history (which includes initial about:home in core BrowserSession);
    // once exhausted, back returns Ok with changed=false.
    let mut steps = 0;
    loop {
        let r = pool
            .execute("back", &o(&[("session_id", s("nav1"))]))
            .unwrap();
        steps += 1;
        if !jbool(&r, "changed") {
            assert!(steps <= 6, "back stack drained without unbounded loop");
            break;
        }
        assert!(steps <= 6, "history must terminate");
    }
    // Navigate fresh home and exercise action='back' alias from page2.
    pool.execute(
        "navigate",
        &o(&[("session_id", s("nav1")), ("url", s(&home))]),
    )
    .unwrap();
    pool.execute(
        "navigate",
        &o(&[
            ("session_id", s("nav1")),
            ("url", s(&format!("{}/page2", site.base_url))),
        ]),
    )
    .unwrap();
    let via_action = pool
        .execute(
            "navigate",
            &o(&[("session_id", s("nav1")), ("action", s("back"))]),
        )
        .unwrap();
    assert_eq!(jstr(&via_action, "url"), home);
    assert!(site.hits.load(Ordering::SeqCst) >= 3);

    // Non-link element_ref click returns label without navigation.
    let btns = pool
        .execute(
            "find_elements",
            &o(&[("session_id", s("nav1")), ("selector", s("button"))]),
        )
        .unwrap();
    assert_eq!(ju64(&btns, "count"), 1);
    let btn_ref = jstr(
        &btns.get("elements").and_then(JsonValue::as_array).unwrap()[0],
        "element_ref",
    )
    .to_string();
    let btn_click = pool
        .execute(
            "click",
            &o(&[("session_id", s("nav1")), ("element_ref", s(&btn_ref))]),
        )
        .unwrap();
    assert_eq!(jstr(&btn_click, "result_kind"), "non_link_label");
    assert!(jstr(&btn_click, "label").contains("Non link button"));

    // element_info works, and stale generation is rejected on both element_info and click.
    let btn_info = pool
        .execute(
            "element_info",
            &o(&[
                ("session_id", s("nav1")),
                ("element_ref", s(&btn_ref)),
                ("attr", s("type")),
            ]),
        )
        .unwrap();
    assert_eq!(jstr(&btn_info, "tag"), "button");
    assert_eq!(
        btn_info.get("attr_value").and_then(JsonValue::as_str),
        Some("button")
    );
    assert!(btn_info
        .get("viewport_rect")
        .and_then(|r| r.get("x"))
        .is_some());

    pool.execute(
        "navigate",
        &o(&[
            ("session_id", s("nav1")),
            ("url", s(&format!("{}/page2", site.base_url))),
        ]),
    )
    .unwrap();
    let stale_info = pool
        .execute(
            "element_info",
            &o(&[("session_id", s("nav1")), ("element_ref", s(&btn_ref))]),
        )
        .unwrap_err();
    assert_eq!(stale_info.code, "stale_element_reference");
    assert_eq!(stale_info.http_status, 409);
    let stale_el_click = pool
        .execute(
            "click",
            &o(&[("session_id", s("nav1")), ("element_ref", s(&btn_ref))]),
        )
        .unwrap_err();
    assert_eq!(stale_el_click.code, "stale_element_reference");

    // element_ref link activation + coordinate click on fresh home page.
    pool.execute(
        "navigate",
        &o(&[("session_id", s("nav1")), ("url", s(&home))]),
    )
    .unwrap();
    let links = pool
        .execute(
            "find_elements",
            &o(&[("session_id", s("nav1")), ("selector", s("a#lnk2"))]),
        )
        .unwrap();
    let el_ref = jstr(
        &links.get("elements").and_then(JsonValue::as_array).unwrap()[0],
        "element_ref",
    )
    .to_string();
    let el_info = pool
        .execute(
            "element_info",
            &o(&[("session_id", s("nav1")), ("element_ref", s(&el_ref))]),
        )
        .unwrap();
    assert!(el_info.get("attr_value").unwrap().is_null());
    let vp_rect = el_info
        .get("viewport_rect")
        .filter(|r| !r.is_null())
        .expect("link viewport rect");
    let vx = jf64(vp_rect, "x") + 3.0;
    let vy = jf64(vp_rect, "y") + 3.0;
    let coord_click = pool
        .execute(
            "click",
            &o(&[("session_id", s("nav1")), ("x", f(vx)), ("y", f(vy))]),
        )
        .unwrap();
    assert!(jbool(&coord_click, "clicked"));
    assert!(jbool(&coord_click, "navigated"));
    assert_eq!(
        jstr(&coord_click, "url"),
        format!("{}/page2", site.base_url)
    );

    // Malformed click locators rejected.
    assert_eq!(
        pool.execute("click", &o(&[("session_id", s("nav1"))]))
            .unwrap_err()
            .code,
        "invalid_argument"
    );
    assert_eq!(
        pool.execute(
            "snapshot",
            &o(&[("session_id", s("nav1")), ("scope", s("bogus"))])
        )
        .unwrap_err()
        .code,
        "invalid_argument"
    );
}

#[test]
fn read_ops_extract_viewport_and_wait() {
    let site = start_site();
    let home = format!("{}/", site.base_url);
    let pool = HeadlessPool::new();
    pool.execute("navigate", &o(&[("url", s(&home))])).unwrap();

    let vp = pool
        .execute("viewport", &o(&[("width", f(800.0)), ("height", f(300.0))]))
        .unwrap();
    assert_eq!(jf64(&vp, "width"), 800.0);
    assert_eq!(jf64(&vp, "height"), 300.0);
    let vp_same = pool.execute("viewport", &o(&[])).unwrap();
    assert_eq!(jf64(&vp_same, "width"), 800.0);
    assert_eq!(jf64(&vp_same, "height"), 300.0);
    assert!(!jbool(&vp_same, "changed"));

    let links = pool.execute("links", &o(&[])).unwrap();
    assert!(ju64(&links, "count") >= 2);
    let link_arr = links.get("links").and_then(JsonValue::as_array).unwrap();
    assert!(link_arr
        .iter()
        .all(|l| jstr(l, "href").starts_with("http://127.0.0.1:")));
    let filtered = pool
        .execute("links", &o(&[("filter", s("PAGE2"))]))
        .unwrap();
    assert!(ju64(&filtered, "count") >= 1 && ju64(&filtered, "count") <= ju64(&links, "count"));

    let found = pool.execute("find", &o(&[("query", s("alpha"))])).unwrap();
    assert!(ju64(&found, "count") > 0);
    assert!(
        found.get("matches").and_then(JsonValue::as_array).unwrap()[0]
            .get("viewport_rect")
            .is_some()
    );
    assert_eq!(
        pool.execute("find", &o(&[("query", s("  "))]))
            .unwrap_err()
            .code,
        "invalid_argument"
    );

    let scrolled = pool.execute("scroll", &o(&[("to_y", f(120.0))])).unwrap();
    assert_eq!(jf64(&scrolled, "scroll_y"), 120.0);
    let scrolled_down = pool
        .execute("scroll", &o(&[("delta_y", f(-50.0))]))
        .unwrap();
    assert_eq!(jf64(&scrolled_down, "scroll_y"), 70.0);

    let z1 = pool.execute("zoom", &o(&[("action", s("in"))])).unwrap();
    assert!(jf64(&z1, "zoom") > 1.0);
    let z2 = pool.execute("zoom", &o(&[("value", f(1.5))])).unwrap();
    assert_eq!(jf64(&z2, "zoom"), 1.5);
    let z3 = pool.execute("zoom", &o(&[("action", s("reset"))])).unwrap();
    assert_eq!(jf64(&z3, "zoom"), 1.0);

    let li = pool
        .execute("find_elements", &o(&[("selector", s("ul > li.item"))]))
        .unwrap();
    assert_eq!(ju64(&li, "count"), 2);
    let group = pool
        .execute("find_elements", &o(&[("selector", s("#intro, h1"))]))
        .unwrap();
    assert_eq!(ju64(&group, "count"), 2);

    let e_sel = pool
        .execute(
            "extract",
            &o(&[("mode", s("selector")), ("selector", s("p.intro"))]),
        )
        .unwrap();
    assert_eq!(jstr(&e_sel, "mode"), "selector");
    let items = e_sel.get("items").and_then(JsonValue::as_array).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(jstr(items[0].get("attrs").unwrap(), "id"), "intro");
    assert!(items[0].get("href").unwrap().is_null());

    let e_links = pool
        .execute("extract", &o(&[("mode", s("links"))]))
        .unwrap();
    assert_eq!(jstr(&e_links, "mode"), "links");
    assert!(!e_links
        .get("items")
        .and_then(JsonValue::as_array)
        .unwrap()
        .is_empty());

    let e_head = pool
        .execute("extract", &o(&[("mode", s("headings"))]))
        .unwrap();
    let heads = e_head
        .get("headings")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(jstr(&heads[0], "tag"), "h1");
    assert_eq!(ju64(&heads[0], "level"), 1);
    assert_eq!(jstr(&heads[1], "tag"), "h2");

    let e_out = pool
        .execute("extract", &o(&[("mode", s("outline"))]))
        .unwrap();
    assert!(jstr(&e_out, "text").contains("Alpha Heading"));

    let e_txt = pool
        .execute("extract", &o(&[("mode", s("text")), ("max_chars", n(60))]))
        .unwrap();
    assert!(jbool(&e_txt, "truncated"));
    assert_eq!(jstr(&e_txt, "text").chars().count(), 60);

    assert_eq!(
        pool.execute("extract", &o(&[("mode", s("unknown_mode"))]))
            .unwrap_err()
            .code,
        "invalid_argument"
    );

    // Snapshot truncation flag and max_chars bound.
    let snap_small = pool
        .execute("snapshot", &o(&[("max_chars", n(40))]))
        .unwrap();
    assert!(jbool(&snap_small, "text_truncated"));
    assert_eq!(jstr(&snap_small, "text").chars().count(), 40);

    let w1 = pool.execute("wait", &o(&[("time_ms", n(120))])).unwrap();
    assert!(jbool(&w1, "satisfied"));
    assert!(ju64(&w1, "waited_ms") >= 100);
    let w2 = pool
        .execute(
            "wait",
            &o(&[("text", s("Alpha Heading")), ("time_ms", n(1500))]),
        )
        .unwrap();
    assert!(jbool(&w2, "satisfied"));
    assert!(ju64(&w2, "waited_ms") < 1500);
    let w3 = pool
        .execute(
            "wait",
            &o(&[("text", s("ZZZ_never_on_page")), ("time_ms", n(220))]),
        )
        .unwrap();
    assert!(!jbool(&w3, "satisfied")); // timeout returns Ok with satisfied=false
}

#[test]
fn batch_limits_nesting_stop_on_error_and_events_cursor() {
    let site = start_site();
    let home = format!("{}/", site.base_url);
    let p2 = format!("{}/page2", site.base_url);
    let pool = HeadlessPool::new();
    pool.execute("session_create", &o(&[("session_id", s("b1"))]))
        .unwrap();

    let ok_batch = pool
        .execute(
            "batch",
            &o(&[
                ("session_id", s("b1")),
                (
                    "steps",
                    JsonValue::arr(vec![
                        o(&[("op", s("navigate")), ("args", o(&[("url", s(&home))]))]),
                        o(&[
                            ("op", s("snapshot")),
                            ("args", o(&[("scope", s("viewport"))])),
                        ]),
                        o(&[("op", s("links"))]),
                    ]),
                ),
            ]),
        )
        .unwrap();
    assert_eq!(ju64(&ok_batch, "completed"), 3);
    assert_eq!(ju64(&ok_batch, "total"), 3);
    assert!(!jbool(&ok_batch, "stopped_on_error"));
    let info_b1 = pool
        .execute("session_info", &o(&[("session_id", s("b1"))]))
        .unwrap();
    assert_eq!(
        jstr(
            info_b1
                .get("tabs")
                .and_then(JsonValue::as_array)
                .unwrap()
                .first()
                .unwrap(),
            "url"
        ),
        home
    );

    // Outer tab_id inheritance into steps lacking tab_id.
    let t2 = pool
        .execute("tab_new", &o(&[("session_id", s("b1"))]))
        .unwrap();
    let t2_id = ju64(&t2, "tab_id");
    let inherit_batch = pool
        .execute(
            "batch",
            &o(&[
                ("session_id", s("b1")),
                ("tab_id", n(t2_id)),
                (
                    "steps",
                    JsonValue::arr(vec![o(&[
                        ("op", s("navigate")),
                        ("args", o(&[("url", s(&p2))])),
                    ])]),
                ),
            ]),
        )
        .unwrap();
    let step_res = &inherit_batch
        .get("results")
        .and_then(JsonValue::as_array)
        .unwrap()[0];
    assert_eq!(ju64(step_res.get("result").unwrap(), "tab_id"), t2_id);

    // Limits: empty, >MAX, nested batch rejected atomically before executing step 1.
    assert_eq!(
        pool.execute("batch", &o(&[("steps", JsonValue::arr(vec![]))]))
            .unwrap_err()
            .code,
        "invalid_argument"
    );
    let big_steps: Vec<JsonValue> = (0..33).map(|_| o(&[("op", s("snapshot"))])).collect();
    let big_err = pool
        .execute("batch", &o(&[("steps", JsonValue::arr(big_steps))]))
        .unwrap_err();
    assert_eq!(big_err.code, "batch_limit_exceeded");

    let nested_err = pool
        .execute(
            "batch",
            &o(&[
                ("session_id", s("b1")),
                (
                    "steps",
                    JsonValue::arr(vec![
                        o(&[("op", s("navigate")), ("args", o(&[("url", s(&home))]))]),
                        o(&[
                            ("op", s("batch")),
                            ("args", o(&[("steps", JsonValue::arr(vec![]))])),
                        ]),
                    ]),
                ),
            ]),
        )
        .unwrap_err();
    assert_eq!(nested_err.code, "invalid_argument");
    let tabs_after_nested = pool
        .execute("session_info", &o(&[("session_id", s("b1"))]))
        .unwrap();
    let t2_state = tabs_after_nested
        .get("tabs")
        .and_then(JsonValue::as_array)
        .unwrap()
        .iter()
        .find(|t| ju64(t, "tab_id") == t2_id)
        .unwrap()
        .clone();
    assert_eq!(
        jstr(&t2_state, "url"),
        p2,
        "nested batch rejected without executing earlier steps"
    );

    // stop_on_error = true stops mid-way and returns partial Ok batch summary.
    let fail_steps = vec![
        o(&[("op", s("navigate")), ("args", o(&[("url", s(&home))]))]),
        o(&[("op", s("click")), ("args", o(&[]))]), // invalid_argument inside batch
        o(&[("op", s("navigate")), ("args", o(&[("url", s(&p2))]))]),
    ];
    let stopped = pool
        .execute(
            "batch",
            &o(&[
                ("session_id", s("b1")),
                ("steps", JsonValue::arr(fail_steps.clone())),
            ]),
        )
        .unwrap();
    assert!(jbool(&stopped, "stopped_on_error"));
    assert_eq!(ju64(&stopped, "completed"), 1);
    let res_arr = stopped
        .get("results")
        .and_then(JsonValue::as_array)
        .unwrap();
    assert_eq!(res_arr.len(), 2);
    assert!(jbool(&res_arr[0], "ok"));
    assert!(!jbool(&res_arr[1], "ok"));
    assert_eq!(
        jstr(res_arr[1].get("error").unwrap(), "code"),
        "invalid_argument"
    );
    assert_eq!(
        jstr(
            &pool
                .execute("session_info", &o(&[("session_id", s("b1"))]))
                .unwrap()
                .get("tabs")
                .and_then(JsonValue::as_array)
                .unwrap()[0],
            "url"
        ),
        home,
        "third step skipped after stop_on_error"
    );

    // stop_on_error = false runs all steps.
    let cont = pool
        .execute(
            "batch",
            &o(&[
                ("session_id", s("b1")),
                ("stop_on_error", b(false)),
                ("steps", JsonValue::arr(fail_steps)),
            ]),
        )
        .unwrap();
    assert!(!jbool(&cont, "stopped_on_error"));
    assert_eq!(ju64(&cont, "completed"), 2);
    assert_eq!(
        cont.get("results")
            .and_then(JsonValue::as_array)
            .unwrap()
            .len(),
        3
    );

    // Events cursor pagination and monotonic seq.
    let ev1 = pool
        .execute(
            "events",
            &o(&[
                ("session_id", s("b1")),
                ("since_seq", n(0)),
                ("limit", n(100)),
            ]),
        )
        .unwrap();
    assert!(ju64(&ev1, "count") >= 3);
    assert!(jbool(&ev1, "in_memory_only"));
    let next_seq = ju64(&ev1, "next_seq");
    pool.execute("navigate", &o(&[("session_id", s("b1")), ("url", s(&p2))]))
        .unwrap();
    let ev2 = pool
        .execute(
            "events",
            &o(&[
                ("session_id", s("b1")),
                // Inclusive cursor: events with seq >= next_seq (the new navigate event).
                ("since_seq", n(next_seq)),
                ("limit", n(10)),
            ]),
        )
        .unwrap();
    assert_eq!(ju64(&ev2, "count"), 1);
    assert!(
        ev2.get("events").and_then(JsonValue::as_array).unwrap()[0]
            .get("seq")
            .and_then(JsonValue::as_u64)
            .unwrap()
            >= next_seq
    );
}

#[test]
fn screenshot_png_bytes_and_highlight_sha_diff() {
    let site = start_site();
    let home = format!("{}/", site.base_url);
    let pool = HeadlessPool::new();
    pool.execute("navigate", &o(&[("url", s(&home))])).unwrap();

    let plain = pool.execute("screenshot", &o(&[])).unwrap();
    assert_eq!(jstr(&plain, "mime_type"), "image/png");
    let png = test_b64_decode(jstr(&plain, "data_base64"));
    assert_eq!(png.len(), ju64(&plain, "bytes") as usize);
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]) as u64;
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]) as u64;
    assert_eq!(w, ju64(&plain, "width"));
    assert_eq!(h, ju64(&plain, "height"));
    assert_eq!(sha256_hex_bytes(&png), jstr(&plain, "sha256"));

    let hl = pool
        .execute("screenshot", &o(&[("highlight_refs", b(true))]))
        .unwrap();
    assert!(ju64(&hl, "ref_count") > 0);
    let hl_png = test_b64_decode(jstr(&hl, "data_base64"));
    assert_eq!(&hl_png[0..8], b"\x89PNG\r\n\x1a\n");
    assert_ne!(
        jstr(&hl, "sha256"),
        jstr(&plain, "sha256"),
        "highlighted screenshot SHA-256 differs"
    );
    assert_ne!(hl_png, png, "highlighted PNG pixels differ");

    let full = pool
        .execute(
            "screenshot",
            &o(&[("full_page", b(true)), ("max_width", n(800))]),
        )
        .unwrap();
    assert_eq!(ju64(&full, "width"), 800);
    assert!(
        ju64(&full, "height") > 400,
        "full_page height exceeds small default region or content"
    );
    let full_png = test_b64_decode(jstr(&full, "data_base64"));
    assert_eq!(
        u32::from_be_bytes([full_png[16], full_png[17], full_png[18], full_png[19]]) as u64,
        800
    );
}

#[test]
fn handoff_owner_conflict_fencing_and_readonly_during_handoff() {
    let site = start_site();
    let home = format!("{}/", site.base_url);
    let p2 = format!("{}/page2", site.base_url);
    let pool = HeadlessPool::new();
    pool.execute("navigate", &o(&[("url", s(&home))])).unwrap();

    let info0 = pool.execute("session_info", &o(&[])).unwrap();
    let epoch0 = ju64(&info0, "epoch");

    // handoff -> USER; blank reason replaced by default non-blank reason.
    let h1 = pool
        .execute(
            "handoff",
            &o(&[("action", s("handoff")), ("reason", s("   "))]),
        )
        .unwrap();
    assert_eq!(jstr(&h1, "owner"), "USER");
    assert!(jbool(&h1, "changed"));
    assert!(ju64(&h1, "epoch") > epoch0);

    // Write ops fenced with control_owner_conflict (409); read ops still allowed.
    for op in ["navigate", "click", "back", "forward", "reload"] {
        let args = if op == "navigate" {
            o(&[("url", s(&p2))])
        } else if op == "click" {
            o(&[("ref", s("@1"))])
        } else {
            o(&[])
        };
        let err = pool.execute(op, &args).unwrap_err();
        assert_eq!(
            err.code, "control_owner_conflict",
            "op {op} blocked during user control"
        );
        assert_eq!(err.http_status, 409);
    }
    assert!(pool.execute("snapshot", &o(&[])).is_ok());
    assert!(pool.execute("screenshot", &o(&[])).is_ok());
    assert!(pool.execute("links", &o(&[])).is_ok());

    // Idempotent repeated handoff/takeover while USER does not bump epoch.
    let h_again = pool
        .execute("handoff", &o(&[("action", s("handoff"))]))
        .unwrap();
    assert!(!jbool(&h_again, "changed"));
    assert_eq!(ju64(&h_again, "epoch"), ju64(&h1, "epoch"));
    let t_idem = pool
        .execute("handoff", &o(&[("action", s("takeover"))]))
        .unwrap();
    assert!(!jbool(&t_idem, "changed"));
    assert_eq!(ju64(&t_idem, "epoch"), ju64(&h1, "epoch"));

    // Release -> AGENT with new epoch; old epoch fenced, new agent navigate succeeds.
    let rel = pool
        .execute("handoff", &o(&[("action", s("release"))]))
        .unwrap();
    assert_eq!(jstr(&rel, "owner"), "AGENT");
    assert!(jbool(&rel, "changed"));
    assert!(ju64(&rel, "epoch") > ju64(&h1, "epoch"));
    let rel_idem = pool
        .execute("handoff", &o(&[("action", s("release"))]))
        .unwrap();
    assert!(!jbool(&rel_idem, "changed"));

    let nav_after = pool.execute("navigate", &o(&[("url", s(&p2))])).unwrap();
    assert_eq!(jstr(&nav_after, "title"), "Beta Two");

    // Explicit user takeover from AGENT, then release back.
    let t2 = pool
        .execute("handoff", &o(&[("action", s("takeover"))]))
        .unwrap();
    assert_eq!(jstr(&t2, "owner"), "USER");
    assert!(jbool(&t2, "changed"));
    let invalid = pool
        .execute("handoff", &o(&[("action", s("bogus"))]))
        .unwrap_err();
    assert_eq!(invalid.code, "invalid_argument");
}

#[test]
fn public_egress_blocked_and_https_refused_without_half_session() {
    let pool = HeadlessPool::new();
    let pub_err = pool
        .execute("navigate", &o(&[("url", s("http://example.com/"))]))
        .unwrap_err();
    assert!(
        matches!(
            pub_err.code.as_str(),
            "egress_blocked" | "navigation_failed"
        ),
        "unexpected code {}",
        pub_err.code
    );
    assert_ne!(pub_err.http_status, 200);
    assert!(
        pub_err.message.to_ascii_lowercase().contains("egress")
            || pub_err.hint.to_ascii_lowercase().contains("egress")
    );

    let tls_err = pool
        .execute("navigate", &o(&[("url", s("https://127.0.0.1:443/"))]))
        .unwrap_err();
    assert!(
        tls_err.message.contains("https_tls_unsupported"),
        "message: {}",
        tls_err.message
    );
    assert_eq!(tls_err.code, "https_unsupported");
    assert_eq!(tls_err.http_status, 400);

    // Failed initial_url on session_create leaves no half-created session in map.
    let list_before = pool.execute("session_list", &o(&[])).unwrap();
    let before_count = ju64(&list_before, "count");
    let init_err = pool
        .execute(
            "session_create",
            &o(&[
                ("session_id", s("badinit")),
                ("initial_url", s("http://example.com/")),
            ]),
        )
        .unwrap_err();
    assert!(init_err.code == "egress_blocked" || init_err.code == "navigation_failed");
    let tls_init = pool
        .execute(
            "session_create",
            &o(&[
                ("session_id", s("badtls")),
                ("initial_url", s("https://example.com/")),
            ]),
        )
        .unwrap_err();
    assert!(tls_init.message.contains("https_tls_unsupported"));
    let list_after = pool.execute("session_list", &o(&[])).unwrap();
    assert_eq!(ju64(&list_after, "count"), before_count);
    assert_eq!(
        pool.execute("session_info", &o(&[("session_id", s("badinit"))]))
            .unwrap_err()
            .code,
        "session_not_found"
    );

    // Loopback + file:// + about: policy: about:home works.
    assert!(pool
        .execute("navigate", &o(&[("url", s("about:home"))]))
        .is_ok());
}

#[test]
fn selector_query_combinators_attributes_and_pseudo_rejection() {
    let doc = HtmlDocument::parse(
        r#"<html><body>
            <div id="a" class="card main" data-x="1">
              <p class="lead text">P1</p>
              <section><p class="text">P2</p></section>
              <a href="/one" title="T">Link1</a>
            </div>
            <p id="outside">P3</p>
        </body></html>"#,
    );
    assert_eq!(
        selector_query(&doc, "#a > p.lead.text", 10).unwrap().len(),
        1
    );
    assert_eq!(selector_query(&doc, "div p.text", 10).unwrap().len(), 2);
    assert_eq!(
        selector_query(&doc, "[data-x=\"1\"] > a[href='/one'][title]", 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(selector_query(&doc, "section > p", 10).unwrap().len(), 1);
    assert_eq!(selector_query(&doc, "#a p.text", 10).unwrap().len(), 2);
    assert_eq!(selector_query(&doc, "#a > p.text", 10).unwrap().len(), 1);
    assert_eq!(
        selector_query(&doc, "h1, #outside, p.lead", 10)
            .unwrap()
            .len(),
        2
    );
    assert_eq!(selector_query(&doc, "p, .text", 1).unwrap().len(), 1);
    for bad in [
        "p:nth-child(1)",
        "p:first-of-type",
        "a:not(.x)",
        "div >",
        "div,,p",
        "div + p",
        "[x=",
    ] {
        assert!(
            selector_query(&doc, bad, 10).is_err(),
            "expected Err for {bad}"
        );
    }
}

// ---------------------------------------------------------------------------
// HTTP reader + Origin guards over real sockets
// ---------------------------------------------------------------------------

fn run_http_reader<F>(client: F) -> Result<HttpRequest, aiweb_console::headless_pool::PoolError>
where
    F: FnOnce(TcpStream) + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let _ = tx.send(read_http_request(&mut s));
    });
    let s = TcpStream::connect(addr).unwrap();
    let h = thread::spawn(move || client(s));
    let res = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    h.join().unwrap();
    res
}

#[test]
fn http_reader_framing_percent_and_limits() {
    let origin_ok = [
        "http://127.0.0.1:8790",
        "http://localhost:8788",
        "http://[::1]:8080",
    ];
    assert!(origin_ok.iter().all(|o| origin_is_allowed(o, Some(8790))));
    let origin_bad = [
        "http://evil.com",
        "http://127.0.0.1.evil.com",
        "http://127.0.0.1@evil.com",
        "http://evil.com@127.0.0.1",
        "http://192.168.1.5",
        "https://127.0.0.1/",
    ];
    assert!(origin_bad.iter().all(|o| !origin_is_allowed(o, None)));

    let big_len = MAX_BODY_BYTES + 1;
    let err = run_http_reader(move |mut s| {
        let _ = s.write_all(
            format!("POST /api/v1/x HTTP/1.1\r\nContent-Length: {big_len}\r\n\r\n").as_bytes(),
        );
    })
    .unwrap_err();
    assert_eq!(err.http_status, 413);

    for raw in [
        "POST / HTTP/1.1\r\nContent-Length: 3\r\nTransfer-Encoding: chunked\r\n\r\nabc",
        "POST / HTTP/1.1\r\nTransfer-Encoding: gzip\r\n\r\n",
        "POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\na",
        "GET /%FF HTTP/1.1\r\n\r\n",
        "GET / HTTP/2.0\r\n\r\n",
    ] {
        let e = run_http_reader(move |mut s| {
            s.write_all(raw.as_bytes()).unwrap();
        })
        .unwrap_err();
        assert_eq!(e.http_status, 400, "expected 400 for {raw:?}, got {e:?}");
        assert_eq!(e.code, "invalid_argument");
    }

    let pad_len = MAX_HEADER_BLOCK_BYTES + 2048;
    let e_hdr = run_http_reader(move |mut s| {
        let _ =
            s.write_all(format!("GET / HTTP/1.1\r\nX-Big: {}\r\n", "a".repeat(pad_len)).as_bytes());
    })
    .unwrap_err();
    assert_eq!(e_hdr.http_status, 413);

    // Body beyond Content-Length (pipelined tail) is not included in body.
    let req = run_http_reader(|mut s| {
        s.write_all(b"POST /api/v1/echo HTTP/1.1\r\nContent-Length: 4\r\n\r\nabcdEXTRA")
            .unwrap();
    })
    .unwrap();
    assert_eq!(req.body, b"abcd".to_vec());
}

// ---------------------------------------------------------------------------
// REST router (direct + full HTTP socket roundtrip)
// ---------------------------------------------------------------------------

fn make_req(method: &str, path: &str, body: Option<&str>) -> HttpRequest {
    let query = path
        .split_once('?')
        .map(|(_, q)| {
            q.split('&')
                .filter(|s| !s.is_empty())
                .map(|kv| {
                    let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
                    (k.to_string(), v.to_string())
                })
                .collect()
        })
        .unwrap_or_default();
    HttpRequest {
        method: method.to_string(),
        path: path.split('?').next().unwrap_or(path).to_string(),
        query,
        headers: Vec::new(),
        body: body.unwrap_or("").as_bytes().to_vec(),
    }
}

fn parse_resp_json(resp: &HttpResponse) -> JsonValue {
    let text = std::str::from_utf8(&resp.body).expect("utf8 response body");
    parse_json(text).expect("valid JSON response")
}

#[test]
fn rest_router_direct_status_envelopes_and_webdriver_delegation() {
    let pool = HeadlessPool::new();

    let hz = handle_request(&pool, &make_req("GET", "/healthz", None));
    assert_eq!(hz.status, 200);
    assert!(jbool(&parse_resp_json(&hz), "ok"));

    let caps = handle_request(&pool, &make_req("GET", "/api/v1/capabilities", None));
    assert_eq!(caps.status, 200);
    let cap_body = parse_resp_json(&caps);
    assert!(jbool(&cap_body, "ok"));
    assert_eq!(
        cap_body
            .get("javascript_supported")
            .and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        cap_body
            .get("https_tls_supported")
            .and_then(JsonValue::as_bool),
        Some(false)
    );

    let create = handle_request(
        &pool,
        &make_req("POST", "/api/v1/sessions", Some(r#"{"session_id":"r1"}"#)),
    );
    assert_eq!(create.status, 200);
    assert_eq!(jstr(&parse_resp_json(&create), "session_id"), "r1");

    let m405 = handle_request(&pool, &make_req("PUT", "/api/v1/sessions", Some("{}")));
    assert_eq!(m405.status, 405);
    assert_eq!(
        jstr(parse_resp_json(&m405).get("error").unwrap(), "code"),
        "method_not_allowed"
    );

    let nf = handle_request(&pool, &make_req("GET", "/api/v1/does_not_exist", None));
    assert_eq!(nf.status, 404);
    assert_eq!(
        jstr(parse_resp_json(&nf).get("error").unwrap(), "code"),
        "not_found"
    );

    let sess_404 = handle_request(&pool, &make_req("GET", "/api/v1/sessions/missing", None));
    assert_eq!(sess_404.status, 404);
    let s404_body = parse_resp_json(&sess_404);
    assert_eq!(
        s404_body.get("ok").and_then(JsonValue::as_bool),
        Some(false)
    );
    assert_eq!(
        jstr(s404_body.get("error").unwrap(), "code"),
        "session_not_found"
    );

    // Delegation to real webdriver_compat implementation.
    let wd = handle_request(&pool, &make_req("GET", "/status", None));
    assert_eq!(wd.status, 200);
    let wd_json = parse_resp_json(&wd);
    assert_eq!(
        wd_json
            .get("value")
            .and_then(|v| v.get("ready"))
            .and_then(JsonValue::as_bool),
        Some(true)
    );
    let wd2 = handle_request(&pool, &make_req("POST", "/session", Some("{}")));
    assert_eq!(wd2.status, 200);
    assert!(String::from_utf8_lossy(&wd2.body).contains("sessionId"));
}

#[test]
fn rest_router_full_socket_url_encoding_query_origin_and_png_accept() {
    let site = start_site();
    let home = format!("{}/", site.base_url);
    let pool = HeadlessPool::new();
    pool.execute("session_create", &o(&[("session_id", s("r 1"))]))
        .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server_pool = pool.clone();
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut stream) = incoming else { break };
            let p = server_pool.clone();
            thread::spawn(move || {
                let resp = match read_http_request(&mut stream) {
                    Ok(req) => handle_request(&p, &req),
                    Err(err) => HttpResponse::error(&err),
                };
                let _ = stream.write_all(&resp.to_http_bytes());
                let _ = stream.flush();
            });
        }
    });

    let roundtrip = |raw: String| -> (u16, Vec<u8>) {
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut buf = Vec::new();
        let _ = s.read_to_end(&mut buf);
        let text_end = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let header = String::from_utf8_lossy(&buf[..text_end]).to_string();
        let status: u16 = header
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        (status, buf[text_end + 4..].to_vec())
    };

    // Percent-encoded session_id in path + POST navigate via /sessions/{sid}/navigate.
    let body_json = format!("{{\"url\":\"{home}\"}}");
    let (st1, b1) = roundtrip(format!(
        "POST /api/v1/sessions/r%201/navigate HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://127.0.0.1:8790\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_json}",
        body_json.len()
    ));
    assert_eq!(st1, 200);
    let nav_j = parse_json(std::str::from_utf8(&b1).unwrap()).unwrap();
    assert_eq!(jstr(&nav_j, "url"), home);

    // GET snapshot with query parameters.
    let (st2, b2) = roundtrip(
        "GET /api/v1/sessions/r%201/snapshot?scope=full&max_chars=300 HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n".to_string(),
    );
    assert_eq!(st2, 200);
    let snap_j = parse_json(std::str::from_utf8(&b2).unwrap()).unwrap();
    assert_eq!(jstr(&snap_j, "scope"), "full");
    assert_eq!(jstr(&snap_j, "session_id"), "r 1");

    // Raw PNG via Accept header and via format=png.
    let (st3, b3) = roundtrip(
        "GET /api/v1/screenshot?format=png HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n".to_string(),
    );
    assert_eq!(st3, 200);
    assert_eq!(&b3[0..8], b"\x89PNG\r\n\x1a\n");
    let (st4, b4) = roundtrip(
        "POST /api/v1/screenshot HTTP/1.1\r\nHost: 127.0.0.1\r\nAccept: image/png\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
    );
    assert_eq!(st4, 200);
    assert_eq!(&b4[0..8], b"\x89PNG\r\n\x1a\n");

    // Evil Origin rejected with 403.
    let (st5, b5) = roundtrip(
        "GET /api/v1/capabilities HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://evil.com\r\nConnection: close\r\n\r\n".to_string(),
    );
    assert_eq!(st5, 403);
    assert!(String::from_utf8_lossy(&b5).contains("origin_forbidden"));

    // 405 and 404 statuses through HTTP wire.
    let (st6, _) = roundtrip("PUT /api/v1/sessions HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string());
    assert_eq!(st6, 405);
    let (st7, _) = roundtrip(
        "GET /api/v1/nope HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n".to_string(),
    );
    assert_eq!(st7, 404);
}

#[test]
fn daemon_binary_cli_guards_and_serves_healthz() {
    let bin = env!("CARGO_BIN_EXE_aiweb-browserd");

    let help = Command::new(bin).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("127.0.0.1"));

    for bad_host in ["0.0.0.0", "192.168.1.20", "::"] {
        let out = Command::new(bin)
            .args(["--host", bad_host, "--port", "0"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "non-loopback host {bad_host} must exit 2"
        );
    }

    // Spawn on ephemeral loopback port and query over real TCP.
    let mut child = Command::new(bin)
        .args(["--port", "0"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (port_tx, port_rx) = mpsc::channel();
    thread::spawn(move || {
        let reader = std::io::BufReader::new(stderr);
        use std::io::BufRead;
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if let Some(pos) = line.find("http://127.0.0.1:") {
                let after = &line[pos + "http://127.0.0.1:".len()..];
                let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                let _ = port_tx.send(digits.parse::<u16>().unwrap_or(0));
            }
        }
    });
    let port = port_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(port > 0);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut connected = None;
    while Instant::now() < deadline {
        if let Ok(s) = TcpStream::connect(("127.0.0.1", port)) {
            connected = Some(s);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut stream = connected.expect("daemon reachable on 127.0.0.1");
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).unwrap();
    let text = String::from_utf8_lossy(&buf);
    assert!(
        text.starts_with("HTTP/1.1 200"),
        "daemon healthz response: {text}"
    );
    assert!(text.contains("aiweb-browserd"));

    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn png_helper_direct_encode_and_base64_sanity() {
    let png = encode_bgra_png(&[10, 20, 30, 255, 40, 50, 60, 255], 2, 1).unwrap();
    assert_eq!(base64_encode(&png).len() % 4, 0);
    assert_eq!(sha256_hex_bytes(b"").len(), 64);
}
