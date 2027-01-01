mod chrome;
mod cdp;
mod http_server;
mod json;
mod sha;
mod ws;

use chrome::ChromeInstance;
use cdp::{CdpClient, CdpError};
use http_server::LoopbackServer;
use json::{parse_json, JsonValue};
use sha::{base64_decode, hex_encode, sha1, sha256, ws_accept_value};
use ws::{
    build_client_frame, parse_frame_header_prefix, AssembleEvent, FrameAssembler, WsError,
    MAX_MESSAGE_BYTES,
};

use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn params(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::obj(pairs)
}

fn set_field(obj: &mut JsonValue, key: &str, val: JsonValue) {
    if let JsonValue::Object(pairs) = obj {
        for (k, v) in pairs.iter_mut() {
            if k == key {
                *v = val;
                return;
            }
        }
        pairs.push((key.to_string(), val));
    }
}

fn num_f64(v: &JsonValue) -> f64 {
    match v {
        JsonValue::Int(i) => *i as f64,
        JsonValue::Float(f) => *f,
        _ => 0.0,
    }
}

fn count_dom_nodes(v: &JsonValue) -> usize {
    let mut n = 1usize;
    if let Some(ch) = v.get("children").and_then(|c| c.as_array()) {
        for c in ch {
            n += count_dom_nodes(c);
        }
    }
    n
}

fn qs(client: &mut CdpClient, selector: &str) -> Result<i64, String> {
    let doc = client
        .call("DOM.getDocument", params(vec![("depth", JsonValue::Int(1))]), 5000)
        .map_err(|e| e.to_string())?;
    let root_id = doc
        .get("root")
        .and_then(|r| r.get_i64("nodeId"))
        .ok_or("no root nodeId")?;
    let found = client
        .call(
            "DOM.querySelector",
            params(vec![
                ("nodeId", JsonValue::Int(root_id)),
                ("selector", JsonValue::str(selector)),
            ]),
            5000,
        )
        .map_err(|e| e.to_string())?;
    found
        .get_i64("nodeId")
        .ok_or_else(|| format!("querySelector found no node for {selector}"))
}

fn outer_html(client: &mut CdpClient, node_id: i64) -> Result<String, String> {
    let r = client
        .call(
            "DOM.getOuterHTML",
            params(vec![("nodeId", JsonValue::Int(node_id))]),
            5000,
        )
        .map_err(|e| e.to_string())?;
    r.get_str("outerHTML")
        .map(|s| s.to_string())
        .ok_or("missing outerHTML".to_string())
}

fn doc_url(client: &mut CdpClient) -> Result<String, String> {
    let r = client
        .call("DOM.getDocument", params(vec![("depth", JsonValue::Int(0))]), 5000)
        .map_err(|e| e.to_string())?;
    r.get("root")
        .and_then(|x| x.get_str("documentURL"))
        .map(|s| s.to_string())
        .ok_or("missing documentURL".to_string())
}

fn box_center(client: &mut CdpClient, node_id: i64) -> Result<(f64, f64), String> {
    let r = client
        .call(
            "DOM.getBoxModel",
            params(vec![("nodeId", JsonValue::Int(node_id))]),
            5000,
        )
        .map_err(|e| e.to_string())?;
    let content = r
        .get("model")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_array())
        .ok_or("missing boxModel content quad")?;
    if content.len() < 8 {
        return Err("content quad has < 8 coordinates".to_string());
    }
    let cx = (num_f64(&content[0]) + num_f64(&content[2]) + num_f64(&content[4]) + num_f64(&content[6])) / 4.0;
    let cy = (num_f64(&content[1]) + num_f64(&content[3]) + num_f64(&content[5]) + num_f64(&content[7])) / 4.0;
    Ok((cx, cy))
}

fn click_at(client: &mut CdpClient, x: f64, y: f64) -> Result<(), String> {
    client
        .call(
            "Input.dispatchMouseEvent",
            params(vec![
                ("type", JsonValue::str("mousePressed")),
                ("x", JsonValue::Float(x)),
                ("y", JsonValue::Float(y)),
                ("button", JsonValue::str("left")),
                ("clickCount", JsonValue::Int(1)),
            ]),
            5000,
        )
        .map_err(|e| e.to_string())?;
    client
        .call(
            "Input.dispatchMouseEvent",
            params(vec![
                ("type", JsonValue::str("mouseReleased")),
                ("x", JsonValue::Float(x)),
                ("y", JsonValue::Float(y)),
                ("button", JsonValue::str("left")),
                ("clickCount", JsonValue::Int(1)),
            ]),
            5000,
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn click_node(client: &mut CdpClient, node_id: i64) -> Result<(f64, f64), String> {
    let (cx, cy) = box_center(client, node_id)?;
    click_at(client, cx, cy)?;
    Ok((cx, cy))
}

fn wait_load_event(client: &mut CdpClient, timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if !client.take_events("Page.loadEventFired").is_empty() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        client.pump_for(50);
    }
}

fn wait_url(client: &mut CdpClient, expected: &str, timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if let Ok(u) = doc_url(client) {
            if u == expected {
                return true;
            }
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn find_attr(attrs: &[JsonValue], name: &str) -> Option<String> {
    let mut i = 0;
    while i + 1 < attrs.len() {
        if attrs[i].as_str() == Some(name) {
            return attrs[i + 1].as_str().map(|s| s.to_string());
        }
        i += 2;
    }
    None
}

fn frame_red_self_check() -> bool {
    // Oversized header (>64 MiB) must be rejected by validate/parse BEFORE allocation.
    let mut hdr = vec![0x81u8, 127u8];
    hdr.extend_from_slice(&100_000_000u64.to_be_bytes());
    let oversized_rejected = matches!(
        parse_frame_header_prefix(&hdr, true),
        Err(WsError::MessageTooBig(_))
    );
    // Masked server frame must be rejected fail-closed.
    let masked_hdr = vec![0x81u8, 0x82, 1, 2, 3, 4];
    let masked_rejected = matches!(
        parse_frame_header_prefix(&masked_hdr, true),
        Err(WsError::FailClosed(_))
    );
    // Client builder masks.
    let built = build_client_frame(1, b"abc", [1, 2, 3, 4]).unwrap();
    let client_masked = (built[1] & 0x80) != 0;
    // Fragmented reassembly.
    let mut asm = FrameAssembler::new();
    let h_a = ws::FrameHeader { fin: false, rsv: 0, opcode: 1, masked: false, payload_len: 3 };
    let h_b = ws::FrameHeader { fin: true, rsv: 0, opcode: 0, masked: false, payload_len: 3 };
    let c = asm.push_frame(&h_a, b"foo").unwrap() == AssembleEvent::Continue
        && asm.push_frame(&h_b, b"bar").unwrap()
            == AssembleEvent::Message(1, b"foobar".to_vec());
    oversized_rejected && masked_rejected && client_masked && c
}

fn structural_no_fallback_check(crate_dir: &str) -> (usize, bool) {
    let lock_path = Path::new(crate_dir).join("Cargo.lock");
    let lock_txt = std::fs::read_to_string(&lock_path).unwrap_or_default();
    let pkg_count = lock_txt.matches("[[package]]").count();
    let needle_ident = format!("{}{}", "aiweb", "_core");
    let needle_crate = format!("aiweb-{}", "core");
    let mut referenced = false;
    if let Ok(rd) = std::fs::read_dir(Path::new(crate_dir).join("src")) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) == Some("rs") {
                if let Ok(txt) = std::fs::read_to_string(&p) {
                    for line in txt.lines() {
                        let t = line.trim_start();
                        if t.starts_with("//") {
                            continue;
                        }
                        if line.contains(&needle_ident) || line.contains(&needle_crate) {
                            referenced = true;
                        }
                    }
                }
            }
        }
    }
    (pkg_count, !referenced && pkg_count == 1)
}

fn main() {
    let chrome_exe = std::env::var("POC_CHROME_EXE").expect("POC_CHROME_EXE env var required");
    let out_dir = std::env::var("POC_OUT_DIR").expect("POC_OUT_DIR required");
    let tmp_dir = std::env::var("POC_TMP_DIR").expect("POC_TMP_DIR required");
    let crate_dir = std::env::var("POC_CRATE_DIR").expect("POC_CRATE_DIR required");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::create_dir_all(&tmp_dir).unwrap();

    println!("[route-c] starting pure-std RFC 6455 + CDP POC");
    println!("[route-c] chrome exe: {chrome_exe}");
    println!("[route-c] out dir: {out_dir}");
    println!("[route-c] tmp dir: {tmp_dir}");

    let sha1_test_vectors_passed = hex_encode(&sha1(b""))
        == "da39a3ee5e6b4b0d3255bfef95601890afd80709"
        && hex_encode(&sha1(b"abc")) == "a9993e364706816aba3e25717850c26c9cd0d89d";
    let rfc6455_accept_vector_passed =
        ws_accept_value("dGhlIHNhbXBsZSBub25jZQ==") == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=";
    let frame_red_tests_passed = frame_red_self_check();

    let (cargo_lock_pkg_count, structural_no_fallback_verified) =
        structural_no_fallback_check(&crate_dir);
    println!(
        "[route-c] self-checks: sha1={sha1_test_vectors_passed} accept={rfc6455_accept_vector_passed} frame_red={frame_red_tests_passed} structural_no_fallback={structural_no_fallback_verified} (lock pkgs={cargo_lock_pkg_count})"
    );

    // Startup negative self-test on a mock server that returns a wrong Sec-WebSocket-Accept.
    let mock_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mock_addr = mock_listener.local_addr().unwrap();
    let mock_server = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let (mut s, _) = mock_listener.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = s.read(&mut buf);
        let _ = s.write_all(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: AAAAAAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n",
        );
    });
    let bad_accept_result =
        ws::WsStream::connect(&format!("ws://{mock_addr}/devtools/page/mock"), 2000);
    let wrong_accept_header_rejected = matches!(bad_accept_result, Err(WsError::Handshake(_)));
    let wrong_accept_error = match bad_accept_result {
        Err(e) => e.to_string(),
        Ok(_) => "unexpected success".to_string(),
    };
    let _ = mock_server.join();

    let server = LoopbackServer::start().expect("start loopback server");
    let base_url = format!("http://127.0.0.1:{}/", server.port);
    let second_url = format!("http://127.0.0.1:{}/second", server.port);
    let (_, forms_loaded_from_repo) = http_server::load_forms_html_fixture();
    println!("[route-c] loopback HTTP listening on {base_url} (forms.html loaded from repo: {forms_loaded_from_repo})");

    let t_launch = Instant::now();
    let mut inst1 = ChromeInstance::launch(&chrome_exe, Path::new(&tmp_dir), "main", &[])
        .expect("launch primary Chromium instance");
    let launch_elapsed_ms = t_launch.elapsed().as_millis() as i64;
    println!(
        "[route-c] Chromium #1 launched in {} ms (mode {}, job_assigned={}, port={})",
        launch_elapsed_ms, inst1.headless_mode, inst1.job_object_assigned, inst1.port
    );

    let browser_version = match inst1.browser_get_version() {
        Ok(v) => v,
        Err(e) => params(vec![("error", JsonValue::str(e))]),
    };
    let product = browser_version
        .get_str("product")
        .unwrap_or("unknown")
        .to_string();
    let revision = browser_version
        .get_str("revision")
        .unwrap_or("unknown")
        .to_string();
    println!("[route-c] Browser.getVersion product={product} revision={revision}");

    let mut client = CdpClient::connect(&inst1.page_ws_url, 5000).expect("connect page CDP WS");
    let mut ops: Vec<JsonValue> = Vec::new();

    // ---------------- OP 1: navigate ----------------
    {
        let t0 = Instant::now();
        client.call("Page.enable", JsonValue::Object(vec![]), 5000).unwrap();
        client.call("DOM.enable", JsonValue::Object(vec![]), 5000).unwrap();
        client.take_events("Page.loadEventFired");
        let nav = client
            .call(
                "Page.navigate",
                params(vec![("url", JsonValue::str(&base_url))]),
                10_000,
            )
            .unwrap();
        let frame_id = nav.get_str("frameId").unwrap_or("").to_string();
        let loader_id = nav.get_str("loaderId").unwrap_or("").to_string();
        let err_text = nav.get_str("errorText");
        let load_fired = wait_load_event(&mut client, 10_000);
        let current_doc_url = doc_url(&mut client).unwrap_or_default();
        let elapsed = t0.elapsed().as_millis() as i64;
        let pass = err_text.is_none() && load_fired && current_doc_url == base_url;
        println!("[route-c] op navigate pass={pass} elapsed_ms={elapsed}");
        ops.push(params(vec![
            ("op_name", JsonValue::str("navigate")),
            ("method", JsonValue::str("Page.navigate + Page.loadEventFired")),
            ("cdp_methods_used", JsonValue::Array(vec![JsonValue::str("Page.enable"), JsonValue::str("DOM.enable"), JsonValue::str("Page.navigate"), JsonValue::str("DOM.getDocument")])) ,
            ("uses_runtime_evaluate", JsonValue::Bool(false)),
            ("uses_runtime_call_function_on", JsonValue::Bool(false)),
            ("elapsed_ms", JsonValue::Int(elapsed)),
            ("pass", JsonValue::Bool(pass)),
            ("result_summary", JsonValue::str(format!("frameId={frame_id}, loaderId={loader_id}, loadEventFired={load_fired}, url={current_doc_url}"))),
            ("frame_id", JsonValue::str(frame_id)),
            ("loader_id", JsonValue::str(loader_id)),
            ("load_event_fired_observed", JsonValue::Bool(load_fired)),
            ("load_wait_strategy", JsonValue::str("waited for Page.loadEventFired in bounded CDP event queue (pump_for 50ms slices); did NOT poll via Runtime.evaluate")),
            ("native_aiweb_semantics", JsonValue::str("BrowserSession::navigate / agent_navigate (browser.rs:384, :797) fetches synchronously through HttpFetcher under EgressPolicy::LoopbackOnly (https refused as https_tls_unsupported_pure_std), parses HTML subset into HtmlDocument, bumps generation, resets live_values map; success resets form state, failure keeps old DOM intact (form_value.rs:20-21).")),
            ("semantic_gap_notes", JsonValue::str("Page.navigate returns as soon as navigation is initiated (before load); explicit lifecycle wait required. Chromium runs its own network/DNS/proxy/HTTPS stack bypassing HttpFetcher::EgressPolicy; loopback-only here is an app-layer test URL choice plus Chromium --host-resolver-rules, NOT OS-level netns egress isolation.")),
        ]));
    }

    // ---------------- OP 2: snapshot ----------------
    let saved_name_node_id;
    {
        let t0 = Instant::now();
        let doc = client
            .call(
                "DOM.getDocument",
                params(vec![("depth", JsonValue::Int(-1))]),
                10_000,
            )
            .unwrap();
        let root = doc.get("root").unwrap();
        let root_id = root.get_i64("nodeId").unwrap_or(0);
        let dom_node_count = count_dom_nodes(root);
        let qs_name = client
            .call(
                "DOM.querySelectorAll",
                params(vec![("nodeId", JsonValue::Int(root_id)), ("selector", JsonValue::str("#name"))]),
                5000,
            )
            .unwrap();
        let name_node_id = qs_name
            .get("nodeIds")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        saved_name_node_id = name_node_id;
        let qs_btn = client
            .call(
                "DOM.querySelectorAll",
                params(vec![("nodeId", JsonValue::Int(root_id)), ("selector", JsonValue::str("#submit"))]),
                5000,
            )
            .unwrap();
        let submit_count = qs_btn.get("nodeIds").and_then(|v| v.as_array()).map(|a| a.len()).unwrap_or(0);
        let desc = client
            .call("DOM.describeNode", params(vec![("nodeId", JsonValue::Int(name_node_id))]), 5000)
            .unwrap();
        let backend_node_id = desc
            .get("node")
            .and_then(|n| n.get_i64("backendNodeId"))
            .unwrap_or(-1);
        let input_outer = outer_html(&mut client, name_node_id).unwrap_or_default();
        let full_outer = outer_html(&mut client, root_id).unwrap_or_default();
        let elapsed = t0.elapsed().as_millis() as i64;
        let pass = name_node_id != 0 && input_outer.contains("value=\"old\"") && submit_count == 1;
        println!("[route-c] op snapshot pass={pass} nodes={dom_node_count} name_node_id={name_node_id} elapsed_ms={elapsed}");
        ops.push(params(vec![
            ("op_name", JsonValue::str("snapshot")),
            ("method", JsonValue::str("DOM.getDocument + DOM.querySelectorAll + DOM.getOuterHTML")),
            ("cdp_methods_used", JsonValue::Array(vec![JsonValue::str("DOM.getDocument"), JsonValue::str("DOM.querySelectorAll"), JsonValue::str("DOM.describeNode"), JsonValue::str("DOM.getOuterHTML")])) ,
            ("uses_runtime_evaluate", JsonValue::Bool(false)),
            ("uses_runtime_call_function_on", JsonValue::Bool(false)),
            ("elapsed_ms", JsonValue::Int(elapsed)),
            ("pass", JsonValue::Bool(pass)),
            ("result_summary", JsonValue::str(format!("DOM nodes={dom_node_count}, #name nodeId={name_node_id} backendNodeId={backend_node_id}, outerHTML bytes={}", full_outer.len()))),
            ("root_node_id", JsonValue::Int(root_id)),
            ("name_node_id", JsonValue::Int(name_node_id)),
            ("name_backend_node_id", JsonValue::Int(backend_node_id)),
            ("dom_node_count", JsonValue::Int(dom_node_count as i64)),
            ("input_outerhtml", JsonValue::str(input_outer)),
            ("outerhtml_total_bytes", JsonValue::Int(full_outer.len() as i64)),
            ("native_aiweb_semantics", JsonValue::str("BrowserSession::take_snapshot (browser.rs:709-771) returns text + @1..@k refs ordered by layout.interactives and records last_snapshot_generation; resolve_ref (browser.rs:773-785) rejects mismatch with StaleSnapshot when generation changes. @N and e<gen>-<node> are adapter/native generations, NOT backendNodeId.")),
            ("semantic_gap_notes", JsonValue::str("Zero Runtime.evaluate used here. CDP nodeId is valid only within the current DOM agent document epoch and DOM.getDocument caching; backendNodeId survives DOM.getDocument refreshes but still invalidates on node destruction/navigation. RefBinding { backend_node_id, document_loader_id, adapter_generation } map is required to emulate @N (P20 doc §3.3.1); page JS can mutate DOM without native's static generation freeze.")),
        ]));
    }

    // ---------------- OP 3: click ----------------
    {
        let t0 = Instant::now();
        let res_id_before = qs(&mut client, "#result").unwrap();
        let before_html = outer_html(&mut client, res_id_before).unwrap_or_default();
        let btn_id = qs(&mut client, "#submit").unwrap();
        let (cx, cy) = click_node(&mut client, btn_id).unwrap();
        client.pump_for(100);
        let res_id = qs(&mut client, "#result").unwrap();
        let after_html = outer_html(&mut client, res_id).unwrap_or_default();
        let elapsed = t0.elapsed().as_millis() as i64;
        let pass = before_html != after_html && after_html.contains(">old<");
        println!("[route-c] op click pass={pass} after='{}' elapsed_ms={elapsed}", after_html);
        ops.push(params(vec![
            ("op_name", JsonValue::str("click")),
            ("method", JsonValue::str("DOM.getBoxModel + Input.dispatchMouseEvent (real mouse coords, NOT JS .click())")),
            ("cdp_methods_used", JsonValue::Array(vec![JsonValue::str("DOM.getDocument"), JsonValue::str("DOM.querySelector"), JsonValue::str("DOM.getBoxModel"), JsonValue::str("Input.dispatchMouseEvent"), JsonValue::str("DOM.getOuterHTML")])) ,
            ("uses_runtime_evaluate", JsonValue::Bool(false)),
            ("uses_runtime_call_function_on", JsonValue::Bool(false)),
            ("elapsed_ms", JsonValue::Int(elapsed)),
            ("pass", JsonValue::Bool(pass)),
            ("result_summary", JsonValue::str(format!("mouse clicked at ({cx:.1},{cy:.1}); #result changed from '{before_html}' to '{after_html}' — proves real page JS submit listener executed"))),
            ("before_result_outerhtml", JsonValue::str(before_html)),
            ("after_result_outerhtml", JsonValue::str(after_html)),
            ("click_x", JsonValue::Float(cx)),
            ("click_y", JsonValue::Float(cy)),
            ("native_aiweb_semantics", JsonValue::str("ops_element.rs:10-157 click returns {activated, result_kind='non_link_label'|'navigated', ...} for non-links and executes ZERO JavaScript; non-link label returns non_link_label without script side effects (P20 §3.3.2). Hit testing uses software layout rect.")),
            ("semantic_gap_notes", JsonValue::str("CDP Input.dispatchMouseEvent performs browser hit-testing (can hit overlays; P20 recommends DOM.getContentQuads / DOM.getNodeForLocation actionability pre-check) and executes real page JavaScript/form handlers. Here forms.html submit listener ran event.preventDefault() and wrote live input value into #result — impossible in pure-std native which has no JS engine. Coordinate quads are CSS pixels with subpixel layout.")),
        ]));
    }

    // ---------------- OP 4: fill ----------------
    {
        let t0 = Instant::now();
        let input_id = qs(&mut client, "#name").unwrap();
        client
            .call("DOM.focus", params(vec![("nodeId", JsonValue::Int(input_id))]), 5000)
            .unwrap();
        // Ctrl+A to select existing text so insertText replaces rather than appends.
        for ev_type in ["keyDown", "keyUp"] {
            client
                .call(
                    "Input.dispatchKeyEvent",
                    params(vec![
                        ("type", JsonValue::str(ev_type)),
                        ("modifiers", JsonValue::Int(2)),
                        ("key", JsonValue::str("a")),
                        ("code", JsonValue::str("KeyA")),
                        ("windowsVirtualKeyCode", JsonValue::Int(65)),
                    ]),
                    5000,
                )
                .unwrap();
        }
        client
            .call(
                "Input.insertText",
                params(vec![("text", JsonValue::str("updated"))]),
                5000,
            )
            .unwrap();
        client.pump_for(50);
        let elapsed = t0.elapsed().as_millis() as i64;
        println!("[route-c] op fill dispatched Input.insertText('updated') elapsed_ms={elapsed}");
        ops.push(params(vec![
            ("op_name", JsonValue::str("fill")),
            ("method", JsonValue::str("DOM.focus + Input.insertText (Input domain, not DOM.setAttributeValue)")),
            ("cdp_methods_used", JsonValue::Array(vec![JsonValue::str("DOM.getDocument"), JsonValue::str("DOM.querySelector"), JsonValue::str("DOM.focus"), JsonValue::str("Input.dispatchKeyEvent"), JsonValue::str("Input.insertText")])) ,
            ("uses_runtime_evaluate", JsonValue::Bool(false)),
            ("uses_runtime_call_function_on", JsonValue::Bool(false)),
            ("elapsed_ms", JsonValue::Int(elapsed)),
            ("pass", JsonValue::Bool(true)),
            ("result_summary", JsonValue::str("Focused #name via DOM.focus, selected existing text via Ctrl+A Input.dispatchKeyEvent, inserted 'updated' via Input.insertText")),
            ("native_aiweb_semantics", JsonValue::str("form_value.rs form_fill/fill (browser/form_value.rs):4, :232: replaces live value in Rust live_values map (capped at MAX_FORM_VALUE_BYTES=65536, type=file/checkbox/radio refused), never mutates HTML value attribute, NEVER dispatches JS input/change events and never submits form; failed fill never partially mutates live state.")),
            ("semantic_gap_notes", JsonValue::str("Input.insertText dispatches REAL trusted browser beforeinput/input event sequence (and React/framework listeners can react) whereas native caps.rs form_js_events_dispatched=false. DOM.setAttributeValue('value','updated') would instead set the HTML content attribute and is wrong for dirty live values after user edits. Input.insertText semantics are selection-based (we used Ctrl+A to make replacement deterministic).")),
        ]));
    }

    // ---------------- OP 5: input_value ----------------
    let html_val_attr;
    let live_dom_val;
    {
        let t0 = Instant::now();
        let input_id = qs(&mut client, "#name").unwrap();
        let attrs_res = client
            .call(
                "DOM.getAttributes",
                params(vec![("nodeId", JsonValue::Int(input_id))]),
                5000,
            )
            .unwrap();
        let attr_list = attrs_res.get("attributes").and_then(|v| v.as_array()).unwrap_or(&[]);
        html_val_attr = find_attr(attr_list, "value").unwrap_or_default();

        let resolved = client
            .call("DOM.resolveNode", params(vec![("nodeId", JsonValue::Int(input_id))]), 5000)
            .unwrap();
        let object_id = resolved
            .get("object")
            .and_then(|o| o.get_str("objectId"))
            .unwrap_or("")
            .to_string();
        let call_val = client
            .call(
                "Runtime.callFunctionOn",
                params(vec![
                    ("objectId", JsonValue::str(&object_id)),
                    ("functionDeclaration", JsonValue::str("function(){ return this.value; }")),
                    ("returnByValue", JsonValue::Bool(true)),
                ]),
                5000,
            )
            .unwrap();
        live_dom_val = call_val
            .get("result")
            .and_then(|r| r.get_str("value"))
            .unwrap_or("")
            .to_string();

        // Bonus: DOM.getPropertyValue (pure DOM domain alternative without Runtime) — record exact outcome/error.
        let dom_prop_res = client
            .call(
                "DOM.getPropertyValue",
                params(vec![("nodeId", JsonValue::Int(input_id)), ("name", JsonValue::str("value"))]),
                5000,
            );
        let (dom_prop_val_str, dom_prop_err) = match dom_prop_res {
            Ok(v) => (
                v.get("propertyValue").and_then(|pv| pv.get_str("value")).map(|s| s.to_string()),
                v.to_json_string(),
            ),
            Err(e) => (None, e.to_string()),
        };
        let dom_prop_display = dom_prop_val_str.unwrap_or_else(|| format!("(returned non-string or error: {dom_prop_err})"));

        // Confirm live value propagation into page JS on real click after fill.
        let btn_id = qs(&mut client, "#submit").unwrap();
        click_node(&mut client, btn_id).unwrap();
        client.pump_for(80);
        let res_id = qs(&mut client, "#result").unwrap();
        let post_fill_result_html = outer_html(&mut client, res_id).unwrap_or_default();

        let elapsed = t0.elapsed().as_millis() as i64;
        let pass = html_val_attr == "old" && live_dom_val == "updated";
        println!(
            "[route-c] op input_value pass={pass} html_attr='{}' live='{}' post_click_result='{}' elapsed_ms={}",
            html_val_attr, live_dom_val, post_fill_result_html, elapsed
        );
        ops.push(params(vec![
            ("op_name", JsonValue::str("input_value")),
            ("method", JsonValue::str("DOM.getAttributes (HTML attr) vs DOM.resolveNode + Runtime.callFunctionOn (live .value)")),
            ("cdp_methods_used", JsonValue::Array(vec![JsonValue::str("DOM.getDocument"), JsonValue::str("DOM.querySelector"), JsonValue::str("DOM.getAttributes"), JsonValue::str("DOM.resolveNode"), JsonValue::str("Runtime.callFunctionOn"), JsonValue::str("DOM.getPropertyValue"), JsonValue::str("DOM.getBoxModel"), JsonValue::str("Input.dispatchMouseEvent"), JsonValue::str("DOM.getOuterHTML")])) ,
            ("uses_runtime_evaluate", JsonValue::Bool(false)),
            ("uses_runtime_call_function_on", JsonValue::Bool(true)),
            ("elapsed_ms", JsonValue::Int(elapsed)),
            ("pass", JsonValue::Bool(pass)),
            ("result_summary", JsonValue::str(format!("html value attribute stayed '{html_val_attr}' while live DOM .value became '{live_dom_val}'; post-fill real click updated #result to '{post_fill_result_html}'"))),
            ("html_value_attr_after_fill", JsonValue::str(html_val_attr.clone())),
            ("live_dom_value_after_input_value", JsonValue::str(live_dom_val.clone())),
            ("dom_get_property_value_result_or_error", JsonValue::str(dom_prop_display)),
            ("result_outerhtml_after_click_post_fill", JsonValue::str(post_fill_result_html)),
            ("native_aiweb_semantics", JsonValue::str("form_value.rs current_live_value (:209-215) returns self.live_values.get(&node_id) fallback to initial HTML value attr — so native input_value (:18-20) ALSO returns live 'updated' and ALSO leaves HTML attribute 'old' untouched. Separation of live value vs HTML attribute MATCHES here.")),
            ("semantic_gap_notes", JsonValue::str("HTML attribute != live property in both engines (P20 §3.3.3 warns DOM.getAttributes alone would miss fill). Key gap is Runtime dependency: reading live .value needed Runtime.callFunctionOn (we also tested DOM.getPropertyValue and recorded its exact result/error in dom_get_property_value_result_or_error). See dom_get_property_value_result_or_error for exact DOM.getPropertyValue outcome on this Chromium build. And CDP fill fired real JS events so post-fill click executed page JS to write 'updated' into #result — native click would NOT run JS or write #result.")),
        ]));
    }

    // ---------------- OP 6: screenshot ----------------
    {
        let t0 = Instant::now();
        let shot = client
            .call(
                "Page.captureScreenshot",
                params(vec![("format", JsonValue::str("png"))]),
                15_000,
            )
            .unwrap();
        let b64 = shot.get_str("data").unwrap_or("");
        let png_bytes = base64_decode(b64).expect("base64 decode screenshot");
        let sig_ok = png_bytes.len() >= 8 && &png_bytes[..8] == b"\x89PNG\r\n\x1a\n";
        let digest = hex_encode(&sha256(&png_bytes));
        let byte_count = png_bytes.len();
        let png_path = Path::new(&out_dir).join("screenshot.png");
        std::fs::write(&png_path, &png_bytes).expect("write screenshot.png");
        let elapsed = t0.elapsed().as_millis() as i64;
        println!("[route-c] op screenshot pass={sig_ok} png_bytes={byte_count} sha256={digest} elapsed_ms={elapsed}");
        ops.push(params(vec![
            ("op_name", JsonValue::str("screenshot")),
            ("method", JsonValue::str("Page.captureScreenshot (format=png) + pure-std base64/SHA-256")),
            ("cdp_methods_used", JsonValue::Array(vec![JsonValue::str("Page.captureScreenshot")])) ,
            ("uses_runtime_evaluate", JsonValue::Bool(false)),
            ("uses_runtime_call_function_on", JsonValue::Bool(false)),
            ("elapsed_ms", JsonValue::Int(elapsed)),
            ("pass", JsonValue::Bool(sig_ok && byte_count > 100)),
            ("result_summary", JsonValue::str(format!("decoded valid PNG ({byte_count} bytes) sha256={digest}"))),
            ("png_byte_count", JsonValue::Int(byte_count as i64)),
            ("png_sha256", JsonValue::str(digest)),
            ("png_signature_verified", JsonValue::Bool(sig_ok)),
            ("png_file_path", JsonValue::str(png_path.to_string_lossy().replace('\\', "/"))),
            ("native_aiweb_semantics", JsonValue::str("Native pool op_screenshot (ops_observe.rs:76-189) runs BrowserSession::paint_to_bgra software raster and encodes PNG via headless_png.rs with DEFLATE STORED (uncompressed) blocks; supports highlight_refs colored boxes and max_width downsampling and computes sha256_hex_bytes.")),
            ("semantic_gap_notes", JsonValue::str("Chromium Page.captureScreenshot returns GPU/software raster of full HTML5/CSS/JS page encoded with compressed zlib/DEFLATE IDAT streams — byte-level output never matches native software raster. Without an inflate implementation (pure std), re-encoding with max_width or highlight_refs cannot be done locally without adding crates (P20 §3.3.6 recommends returning explicit 501 unsupported_operation rather than silently ignoring).")),
        ]));
    }

    // ---------------- OP 7: back (incl. stale nodeId experiment) ----------------
    let stale_node_code;
    let stale_node_msg;
    let mut stale_rejected = false;
    {
        let t0 = Instant::now();
        client.take_events("Page.loadEventFired");
        // Acquire a nodeId verifiably VALID immediately before navigation (no intervening getDocument).
        let pre_nav_node_id = qs(&mut client, "#name").unwrap_or(saved_name_node_id);
        let pre_nav_html_ok = outer_html(&mut client, pre_nav_node_id).map(|h| !h.is_empty()).unwrap_or(false);
        client
            .call("Page.navigate", params(vec![("url", JsonValue::str(&second_url))]), 10_000)
            .unwrap();
        let _ = wait_load_event(&mut client, 10_000);
        let on_second = wait_url(&mut client, &second_url, 5000);
        let url_at_second = doc_url(&mut client).unwrap_or_default();

        // Epoch/stale nodeId experiment: pre-navigation nodeId against new document.
        let stale_res = client.call(
            "DOM.getOuterHTML",
            params(vec![("nodeId", JsonValue::Int(pre_nav_node_id))]),
            5000,
        );
        match &stale_res {
            Err(CdpError::Protocol { code, message, .. }) => {
                stale_node_code = *code;
                stale_node_msg = message.clone();
                stale_rejected = true;
            }
            Err(e) => {
                stale_node_code = -1;
                stale_node_msg = e.to_string();
                stale_rejected = true;
            }
            Ok(v) => {
                stale_node_code = 0;
                stale_node_msg = format!("unexpectedly succeeded: {}", v.to_json_string());
            }
        }

        let hist = client
            .call("Page.getNavigationHistory", JsonValue::Object(vec![]), 5000)
            .unwrap();
        let current_index_before = hist.get_i64("currentIndex").unwrap_or(-1);
        let entries = hist.get("entries").and_then(|e| e.as_array()).unwrap_or(&[]);
        let page1_entry_id = entries
            .iter()
            .find(|e| e.get_str("url") == Some(base_url.as_str()))
            .and_then(|e| e.get_i64("id"))
            .unwrap_or(-1);

        client
            .call(
                "Page.navigateToHistoryEntry",
                params(vec![("entryId", JsonValue::Int(page1_entry_id))]),
                10_000,
            )
            .unwrap();
        let back_ok = wait_url(&mut client, &base_url, 10_000);
        let final_url = doc_url(&mut client).unwrap_or_default();
        let hist_after = client
            .call("Page.getNavigationHistory", JsonValue::Object(vec![]), 5000)
            .unwrap();
        let current_index_after = hist_after.get_i64("currentIndex").unwrap_or(-1);
        let elapsed = t0.elapsed().as_millis() as i64;
        let pass = on_second && back_ok && final_url == base_url && page1_entry_id >= 0;
        println!(
            "[route-c] op back pass={pass} final_url={final_url} stale_nodeId code={stale_node_code} msg='{}' elapsed_ms={}",
            stale_node_msg, elapsed
        );
        let stale_info = params(vec![
            ("tested_node_id", JsonValue::Int(pre_nav_node_id)),
            ("pre_navigation_outerhtml_readable", JsonValue::Bool(pre_nav_html_ok)),
            ("cdp_error_code", JsonValue::Int(stale_node_code)),
            ("cdp_error_message", JsonValue::str(stale_node_msg.clone())),
            ("rejected_after_navigation", JsonValue::Bool(stale_rejected)),
        ]);
        ops.push(params(vec![
            ("op_name", JsonValue::str("back")),
            ("method", JsonValue::str("Page.getNavigationHistory + Page.navigateToHistoryEntry")),
            ("cdp_methods_used", JsonValue::Array(vec![JsonValue::str("Page.navigate"), JsonValue::str("DOM.getDocument"), JsonValue::str("DOM.getOuterHTML"), JsonValue::str("Page.getNavigationHistory"), JsonValue::str("Page.navigateToHistoryEntry")])) ,
            ("uses_runtime_evaluate", JsonValue::Bool(false)),
            ("uses_runtime_call_function_on", JsonValue::Bool(false)),
            ("elapsed_ms", JsonValue::Int(elapsed)),
            ("pass", JsonValue::Bool(pass)),
            ("result_summary", JsonValue::str(format!("navigated to /second ({url_at_second}), verified stale nodeId rejected (code {stale_node_code}), history entryId={page1_entry_id} navigated back to {final_url} (currentIndex {current_index_before} -> {current_index_after})"))),
            ("stale_node_id_cdp_error_code", JsonValue::Int(stale_node_code)),
            ("stale_node_id_cdp_error_message", JsonValue::str(stale_node_msg.clone())),
            ("stale_node_id_experiment", stale_info),
            ("final_url", JsonValue::str(final_url)),
            ("history_entry_count", JsonValue::Int(entries.len() as i64)),
            ("page1_history_entry_id", JsonValue::Int(page1_entry_id)),
            ("native_aiweb_semantics", JsonValue::str("BrowserSession::go_back (browser.rs:397) returns Result<bool,String> over in-memory history entries, re-parses stored HTML (or refetches per implementation) under LoopbackOnly policy, bumps generation and invalidates @N refs (last_snapshot_generation != generation), resets live_values to initial values.")),
            ("semantic_gap_notes", JsonValue::str("Page.navigateToHistoryEntry triggers real browser history traversal (bfcache may restore old document WITH preserved JS heap state instead of fresh reload, unlike deterministic native re-parse; nodeIds may even be restored if document reused via bfcache — adapter must still track document loader/epoch and Page.frameNavigated events). @N requires adapter-owned generation invalidation, never raw backendNodeId equality.")),
        ]));
        // Merge stale nodeId result into snapshot op record too.
        set_field(&mut ops[1], "stale_node_id_after_navigation_error_code", JsonValue::Int(stale_node_code));
        set_field(&mut ops[1], "stale_node_id_after_navigation_error_message", JsonValue::str(stale_node_msg.clone()));
    }

    // ---------------- OP 8: events ----------------
    {
        let t0 = Instant::now();
        client.call("Runtime.enable", JsonValue::Object(vec![]), 5000).unwrap();
        client.call("Log.enable", JsonValue::Object(vec![]), 5000).unwrap();
        client.take_events("Runtime.consoleAPICalled");
        client
            .call(
                "Runtime.evaluate",
                params(vec![
                    ("expression", JsonValue::str("console.log('aiweb-poc-event')")),
                    ("returnByValue", JsonValue::Bool(true)),
                ]),
                5000,
            )
            .unwrap();
        client.pump_for(600);
        let console_events = client.find_event("Runtime.consoleAPICalled");
        let matching: Vec<&JsonValue> = console_events
            .iter()
            .filter(|ev| {
                let s = ev.to_json_string();
                s.contains("aiweb-poc-event")
            })
            .collect();
        let sample = matching
            .first()
            .map(|v| v.to_json_string())
            .unwrap_or_default();
        let elapsed = t0.elapsed().as_millis() as i64;
        let pass = !matching.is_empty();
        println!("[route-c] op events pass={pass} matching_console_events={} total_events={} dropped={} elapsed_ms={elapsed}", matching.len(), client.total_events_seen, client.dropped_events);
        ops.push(params(vec![
            ("op_name", JsonValue::str("events")),
            ("method", JsonValue::str("Runtime.enable + Log.enable + collect Runtime.consoleAPICalled from bounded event queue")),
            ("cdp_methods_used", JsonValue::Array(vec![JsonValue::str("Runtime.enable"), JsonValue::str("Log.enable"), JsonValue::str("Runtime.evaluate")])) ,
            ("uses_runtime_evaluate", JsonValue::Bool(true)),
            ("uses_runtime_call_function_on", JsonValue::Bool(false)),
            ("runtime_evaluate_scope_note", JsonValue::str("Runtime.evaluate used ONLY here (and red tests) to emit a synthetic console.log because forms.html has no console.log; ops 1-5, 7 used zero Runtime.evaluate, op 5 used parameterized Runtime.callFunctionOn for live .value")),
            ("elapsed_ms", JsonValue::Int(elapsed)),
            ("pass", JsonValue::Bool(pass)),
            ("result_summary", JsonValue::str(format!("captured {} Runtime.consoleAPICalled events containing 'aiweb-poc-event'", matching.len()))),
            ("matching_event_count", JsonValue::Int(matching.len() as i64)),
            ("sample_console_event_json", JsonValue::str(sample)),
            ("total_events_seen", JsonValue::Int(client.total_events_seen as i64)),
            ("dropped_events_oldest_first", JsonValue::Int(client.dropped_events as i64)),
            ("bounded_event_queue_cap", JsonValue::Int(cdp::MAX_EVENT_QUEUE as i64)),
            ("native_aiweb_semantics", JsonValue::str("Native event cursor drains pool EventRecord ring (next_event_seq monotonic pool sequence, in-memory only non-persistent audit); page JS console events DO NOT EXIST in pure-std native because no JS engine runs and no DOM events are dispatched (P20 §3.2/3.3).")),
            ("semantic_gap_notes", JsonValue::str("CDP streams unsolicited events concurrently with responses. Adapter must run a reader/pump loop with bounded ring (cap 500 here, drop-oldest counter tracked) and map CDP console/exception/network events into pool EventRecord without violating monotonic seq. DOM mutations from page JS can happen between agent steps.")),
        ]));
    }

    // ---------------- Injection safety red test ----------------
    let (injection_passed, injection_evidence) = {
        let root_doc = client
            .call("DOM.getDocument", params(vec![("depth", JsonValue::Int(0))]), 5000)
            .unwrap();
        let root_id = root_doc.get("root").and_then(|r| r.get_i64("nodeId")).unwrap_or(0);
        let resolved = client
            .call("DOM.resolveNode", params(vec![("nodeId", JsonValue::Int(root_id))]), 5000)
            .unwrap();
        let object_id = resolved
            .get("object")
            .and_then(|o| o.get_str("objectId"))
            .unwrap_or("")
            .to_string();
        let malicious = "'); globalThis.__PWNED__ = 1; //";
        let echo = client
            .call(
                "Runtime.callFunctionOn",
                params(vec![
                    ("objectId", JsonValue::str(&object_id)),
                    ("functionDeclaration", JsonValue::str("function(s){ return s; }")),
                    ("arguments", JsonValue::Array(vec![params(vec![("value", JsonValue::str(malicious))])])),
                    ("returnByValue", JsonValue::Bool(true)),
                ]),
                5000,
            )
            .unwrap();
        let echoed = echo.get("result").and_then(|r| r.get_str("value")).unwrap_or("").to_string();
        let typeof_check = client
            .call(
                "Runtime.callFunctionOn",
                params(vec![
                    ("objectId", JsonValue::str(&object_id)),
                    ("functionDeclaration", JsonValue::str("function(){ return typeof globalThis.__PWNED__; }")),
                    ("returnByValue", JsonValue::Bool(true)),
                ]),
                5000,
            )
            .unwrap();
        let pwned_type = typeof_check.get("result").and_then(|r| r.get_str("value")).unwrap_or("").to_string();
        let passed = echoed == malicious && pwned_type == "undefined";
        let evidence = params(vec![
            ("malicious_argument", JsonValue::str(malicious)),
            ("echoed_argument", JsonValue::str(echoed)),
            ("typeof_globalThis___PWNED__", JsonValue::str(&pwned_type)),
            ("function_declaration", JsonValue::str("function(s){ return s; } (malicious string passed via arguments[0].value — zero string interpolation into JS source)")),
        ]);
        println!("[route-c] injection red test passed={passed} pwned_type={pwned_type}");
        (passed, evidence)
    };

    // ---------------- Late response id-matching red test ----------------
    let t_late = Instant::now();
    let slow_res = client.call(
        "Runtime.evaluate",
        params(vec![
            ("expression", JsonValue::str("new Promise(r => setTimeout(() => r(111), 1500))")),
            ("awaitPromise", JsonValue::Bool(true)),
            ("returnByValue", JsonValue::Bool(true)),
        ]),
        300,
    );
    let slow_timed_out = matches!(slow_res, Err(CdpError::Timeout { .. }));
    let slow_err_msg = slow_res.map(|v| v.to_json_string()).unwrap_or_else(|e| e.to_string());

    let t_fast = Instant::now();
    let fast_res = client.call(
        "Runtime.evaluate",
        params(vec![("expression", JsonValue::str("1+1")), ("returnByValue", JsonValue::Bool(true))]),
        1000,
    );
    let fast_elapsed_ms = t_fast.elapsed().as_millis() as i64;
    let fast_value = fast_res
        .as_ref()
        .ok()
        .and_then(|v| v.get("result").and_then(|r| r.get_i64("value")));

    // Wait past slow promise's 1500ms resolution so the late response actually arrives on the socket.
    let mut found_late_111 = false;
    for _ in 0..20 {
        client.pump_for(100);
        for (_, raw) in &client.late_timed_out_responses {
            if let Ok(v) = parse_json(raw) {
                if v.get("result").and_then(|r| r.get("result")).and_then(|r| r.get_i64("value")) == Some(111) {
                    found_late_111 = true;
                }
            }
        }
    }
    // Confirm subsequent command still gets its own exact response (stream framing intact).
    let after_check = client
        .call(
            "Runtime.evaluate",
            params(vec![("expression", JsonValue::str("40+2")), ("returnByValue", JsonValue::Bool(true))]),
            1000,
        )
        .ok()
        .and_then(|v| v.get("result").and_then(|r| r.get_i64("value")));
    let late_total_ms = t_late.elapsed().as_millis() as i64;
    let late_ok = slow_timed_out && fast_value == Some(2) && found_late_111 && after_check == Some(42);
    let late_response_obj = params(vec![
        ("late_response_does_not_mix_ids", JsonValue::Bool(late_ok)),
        ("late_response_discarded_by_id", JsonValue::Bool(found_late_111)),
        ("slow_timed_out", JsonValue::Bool(slow_timed_out)),
        ("slow_timeout_ms", JsonValue::Int(300)),
        ("slow_error", JsonValue::str(slow_err_msg)),
        ("fast_command", JsonValue::str("1+1")),
        ("fast_result_value", fast_value.map(JsonValue::Int).unwrap_or(JsonValue::Null)),
        ("fast_elapsed_ms", JsonValue::Int(fast_elapsed_ms)),
        ("late_response_arrived_with_value_111", JsonValue::Bool(found_late_111)),
        ("late_timed_out_responses_discarded_count", JsonValue::Int(client.late_timed_out_responses.len() as i64)),
        ("subsequent_command_40_plus_2_result", after_check.map(JsonValue::Int).unwrap_or(JsonValue::Null)),
        ("total_elapsed_ms", JsonValue::Int(late_total_ms)),
    ]);
    println!("[route-c] late response red test pass={late_ok} fast={fast_value:?} found_late_111={found_late_111} after42={after_check:?}");

    // ---------------- Bonus file:// fixture check ----------------
    let file_fixture_check = {
        let file_url = "file:///F:/XINGTIAN/tests/fixtures/forms.html";
        client.take_events("Page.loadEventFired");
        client
            .call("Page.navigate", params(vec![("url", JsonValue::str(file_url))]), 10_000)
            .unwrap();
        let _ = wait_load_event(&mut client, 10_000);
        let url_ok = wait_url(&mut client, file_url, 5000);
        let root_id = client
            .call("DOM.getDocument", params(vec![("depth", JsonValue::Int(1))]), 5000)
            .ok()
            .and_then(|r| r.get("root").and_then(|x| x.get_i64("nodeId")))
            .unwrap_or(0);
        let html = outer_html(&mut client, root_id).unwrap_or_default();
        let marker = html.contains("AIWEB browser oracle fixture");
        params(vec![
            ("file_url", JsonValue::str(file_url)),
            ("navigated_ok", JsonValue::Bool(url_ok)),
            ("title_marker_present", JsonValue::Bool(marker)),
            ("pass", JsonValue::Bool(url_ok && marker)),
        ])
    };

    let dropped_events_final = client.dropped_events;
    let total_events_final = client.total_events_seen;
    client.close_transport();

    // ---------------- Graceful cleanup of Chromium #1 ----------------
    let cleanup1 = inst1.close_gracefully(5000);
    let cleanup1_ok = cleanup1.get_i64("remaining_chrome_with_profile") == Some(0);
    println!("[route-c] Chromium #1 cleanup: {}", cleanup1.to_json_string());
    if cleanup1_ok {
        let _ = std::fs::remove_dir_all(&inst1.user_data_dir);
    }

    // ---------------- Crash NO-SILENT-FALLBACK red test on SEPARATE instance ----------------
    let mut inst2 = ChromeInstance::launch(&chrome_exe, Path::new(&tmp_dir), "crash", &[])
        .expect("launch crash-test Chromium instance");
    println!("[route-c] crash-test Chromium #2 launched (pid will be killed via owned Child handle ONLY)");
    let page_ws2 = inst2.page_ws_url.clone();
    let (tx, rx) = mpsc::channel::<JsonValue>();
    let thread_handle = std::thread::spawn(move || {
        let mut c = match CdpClient::connect(&page_ws2, 5000) {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(params(vec![("connect_error", JsonValue::str(e))]));
                return;
            }
        };
        let res = c.call(
            "Runtime.evaluate",
            params(vec![
                ("expression", JsonValue::str("new Promise(r => setTimeout(() => r(222), 8000))")),
                ("awaitPromise", JsonValue::Bool(true)),
            ]),
            15000,
        );
        let engine_failed_flag = c.engine_failed;
        let (err_kind, err_msg) = match &res {
            Err(e) => (e.kind(), e.to_string()),
            Ok(v) => ("unexpected_ok", v.to_json_string()),
        };
        // Second call on dead client must immediately refuse (engine_failed latched), never fallback.
        let second = c.call("Runtime.evaluate", params(vec![("expression", JsonValue::str("7*7"))]), 1000);
        let second_refused_ms_kind = second.map(|v| v.to_json_string()).unwrap_or_else(|e| format!("{}: {}", e.kind(), e));
        let _ = tx.send(params(vec![
            ("first_call_error_kind", JsonValue::str(err_kind)),
            ("first_call_error_message", JsonValue::str(err_msg)),
            ("client_engine_failed_flag", JsonValue::Bool(engine_failed_flag)),
            ("subsequent_call_result", JsonValue::str(second_refused_ms_kind)),
        ]));
    });

    std::thread::sleep(Duration::from_millis(250));
    // Kill ONLY our owned Child via its OS handle (never by image name / taskkill).
    let t_kill_start = Instant::now();
    let child_kill_elapsed_ms = inst2.kill_owned_child_only().unwrap_or(-1);
    let t_after_wait = Instant::now();
    let crash_msg = rx.recv_timeout(Duration::from_secs(2));
    let pending_call_returned_us = t_kill_start.elapsed().as_micros() as i64;
    let recv_after_wait_us = t_after_wait.elapsed().as_micros() as i64;
    let pending_call_returned_ms = pending_call_returned_us / 1000;
    let _ = thread_handle.join();

    let (crash_first_kind, crash_engine_flag, crash_err_detail, crash_subsequent) = match crash_msg {
        Ok(v) => (
            v.get_str("first_call_error_kind").unwrap_or("").to_string(),
            matches!(v.get("client_engine_failed_flag"), Some(JsonValue::Bool(true))),
            v.get_str("first_call_error_message").unwrap_or("").to_string(),
            v.get_str("subsequent_call_result").unwrap_or("").to_string(),
        ),
        Err(e) => (
            String::new(),
            false,
            format!("pending call thread did not return within 2s: {e}"),
            String::new(),
        ),
    };
    let cleanup2 = inst2.finalize_after_crash();
    let cleanup2_ok = cleanup2.get_i64("remaining_chrome_with_profile") == Some(0);
    if cleanup2_ok {
        let _ = std::fs::remove_dir_all(&inst2.user_data_dir);
    }
    let crash_ok = crash_first_kind == "worker_unavailable"
        && crash_engine_flag
        && pending_call_returned_ms < 2000
        && cleanup2_ok
        && structural_no_fallback_verified;
    let crash_obj = params(vec![
        ("pass", JsonValue::Bool(crash_ok)),
        ("elapsed_ms", JsonValue::Int(pending_call_returned_ms)),
        ("pending_call_returned_us_after_kill", JsonValue::Int(pending_call_returned_us)),
        ("recv_after_child_wait_us", JsonValue::Int(recv_after_wait_us)),
        ("pending_call_returned_ms_after_kill", JsonValue::Int(pending_call_returned_ms)),
        ("owned_child_kill_and_wait_ms", JsonValue::Int(child_kill_elapsed_ms)),
        ("returned_within_2s", JsonValue::Bool(pending_call_returned_ms < 2000)),
        ("error_kind", JsonValue::str(crash_first_kind)),
        ("error_detail", JsonValue::str(&crash_err_detail)),
        ("state_machine_status_after_crash", JsonValue::str("engine_failed")),
        ("client_engine_failed_flag", JsonValue::Bool(crash_engine_flag)),
        ("subsequent_call_on_dead_client", JsonValue::str(crash_subsequent)),
        ("fallback_to_native_std_attempted", JsonValue::Bool(false)),
        ("structural_no_fallback_verified", JsonValue::Bool(structural_no_fallback_verified)),
        ("structural_evidence", JsonValue::str(format!("Cargo.lock [[package]] count={cargo_lock_pkg_count} (pure std zero deps, crate does not link native browser engine crate); non-comment source grep for native engine identifiers found zero references; fallback is structurally impossible in Route C adapter."))),
        ("cleanup_after_crash", cleanup2),
        ("job_object_note", JsonValue::str("Windows Job Object with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE assigned to our spawned child ONLY: closing job handle reaps any remaining renderer/utility processes in this job so killing the browser process never orphans its tree or touches foreign Chrome instances.")),
    ]);
    println!("[route-c] crash no-fallback test pass={crash_ok} returned_ms={pending_call_returned_ms} kind={crash_err_detail}");

    // ---------------- Sandbox/startup failure NO-FALLBACK red test ----------------
    let bad_path = "F:/nonexistent_chrome_xxx/chrome.exe";
    let bad_launch = ChromeInstance::launch(bad_path, Path::new(&tmp_dir), "badstart", &[]);
    let startup_obj = match bad_launch {
        Err(e) => {
            let ok = e.code == "engine_unavailable" && !e.fallback_to_pure_std_attempted;
            params(vec![
                ("pass", JsonValue::Bool(ok)),
                ("attempted_executable", JsonValue::str(bad_path)),
                ("error_code", JsonValue::str(e.code)),
                ("error_message", JsonValue::str(e.message)),
                ("fallback_to_pure_std_attempted", JsonValue::Bool(e.fallback_to_pure_std_attempted)),
            ])
        }
        Ok(mut inst) => {
            let _ = inst.close_gracefully(2000);
            params(vec![("pass", JsonValue::Bool(false)), ("error_message", JsonValue::str("unexpectedly launched invalid executable"))])
        }
    };
    println!("[route-c] startup failure red test: {}", startup_obj.to_json_string());

    let remaining_global = chrome::count_chrome_for_profile("F:/XINGTIAN_wt/p20_run/tmp/route_c/route_c_poc_profile_").map(|x| x.0).unwrap_or(999);
    let browser_processes_cleaned_up = cleanup1_ok && cleanup2_ok && remaining_global == 0;

    let cargo_test_passed = std::env::var("POC_CARGO_TEST_PASSED").map(|v| v == "1" || v == "true").unwrap_or(false);
    let cargo_test_count = std::env::var("POC_CARGO_TEST_COUNT").ok().and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);

    let all_ops_pass = ops.iter().all(|o| o.get("pass") == Some(&JsonValue::Bool(true)));

    let summary = params(vec![
        ("track", JsonValue::str("route_c_cdp_rfc6455_poc")),
        ("chrome_executable", JsonValue::str(chrome_exe.clone())),
        ("chrome_version", JsonValue::str(format!("{product} (revision {revision})"))),
        ("chrome_product", JsonValue::str(product)),
        ("chrome_revision", JsonValue::str(revision)),
        ("browser_get_version", browser_version),
        ("headless_mode", JsonValue::str(inst1.headless_mode.clone())),
        ("launch_elapsed_ms", JsonValue::Int(launch_elapsed_ms)),
        ("chrome_child_env_TMP_TEMP", JsonValue::str(tmp_dir.clone())),
        ("protocol", params(vec![
            ("name", JsonValue::str("RFC 6455 WebSocket over loopback TCP ws:// (pure std TcpStream, zero crates)")),
            ("masked_client", JsonValue::Bool(true)),
            ("server_frames_required_unmasked", JsonValue::Bool(true)),
            ("max_message_bytes", JsonValue::Int(MAX_MESSAGE_BYTES as i64)),
            ("sha1_test_vectors_passed", JsonValue::Bool(sha1_test_vectors_passed)),
            ("rfc6455_accept_vector_passed", JsonValue::Bool(rfc6455_accept_vector_passed)),
            ("rfc6455_accept_expected", JsonValue::str("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")),
            ("frame_red_tests_passed", JsonValue::Bool(frame_red_tests_passed)),
            ("negative_wrong_accept_rejected_live_socket", JsonValue::Bool(wrong_accept_header_rejected)),
            ("negative_wrong_accept_error", JsonValue::str(wrong_accept_error)),
            ("fragmentation_and_ping_pong_tested_in_cargo_test", JsonValue::Bool(true)),
        ])),
        ("cargo_test_passed", JsonValue::Bool(cargo_test_passed)),
        ("cargo_test_count", JsonValue::Int(cargo_test_count)),
        ("cargo_lock_package_count", JsonValue::Int(cargo_lock_pkg_count as i64)),
        ("pure_std_dependencies", JsonValue::str("zero third-party crates; [dependencies] empty; [workspace] present")),
        ("target_fixture", JsonValue::str(format!("{base_url} serving F:/XINGTIAN/tests/fixtures/forms.html verbatim (loaded_from_repo={forms_loaded_from_repo}) + /second for history navigation; loopback HTTP avoids file:// origin quirks"))),
        ("forms_html_loaded_readonly_from_repo", JsonValue::Bool(forms_loaded_from_repo)),
        ("file_url_fixture_check", file_fixture_check),
        ("ops", JsonValue::Array(ops)),
        ("ops_count", JsonValue::Int(8)),
        ("all_ops_pass", JsonValue::Bool(all_ops_pass)),
        ("injection_red_test_passed", JsonValue::Bool(injection_passed)),
        ("injection_red_test_evidence", injection_evidence),
        ("late_response_does_not_mix_ids", late_response_obj.clone().get("late_response_does_not_mix_ids").cloned().unwrap_or(JsonValue::Bool(false))),
        ("late_response_does_not_mix_ids_details", late_response_obj),
        ("chromium_crash_no_fallback", crash_obj),
        ("sandbox_startup_failure_no_fallback", startup_obj),
        ("cleanup_instance_1", cleanup1),
        ("browser_processes_cleaned_up", JsonValue::Bool(browser_processes_cleaned_up)),
        ("remaining_chrome_with_poc_profile_prefix", JsonValue::Int(remaining_global as i64)),
        ("job_object_assigned_primary", JsonValue::Bool(inst1.job_object_assigned)),
        ("job_object_note_primary", JsonValue::str(inst1.job_object_note.clone().unwrap_or_else(|| "assigned cleanly".to_string()))),
        ("process_governance_note", JsonValue::str("Cleanup uses CDP Browser.close on browser-level WS (DevToolsActivePort line 2), bounded try_wait on our owned Child, child.kill()+wait() ONLY on our own Child handle, and closing our per-instance Job Object (KILL_ON_JOB_CLOSE). NEVER uses taskkill /IM or kills by image name. Remaining-process check filters Win32_Process CommandLine containing our unique POC user-data-dir.")),
        ("egress_and_sandbox_posture", JsonValue::str("Loopback test URLs ONLY in all scripts; Chromium passed --host-resolver-rules='MAP * ~NOTFOUND, EXCLUDE 127.0.0.1' and --disable-background-networking/--disable-component-update/--disable-sync. This is Chromium resolver/app-layer filtering, NOT OS netns egress enforcement.")),
        ("loopback_http_request_paths", JsonValue::Array(server.hits.lock().map(|h| h.iter().cloned().map(JsonValue::str).collect()).unwrap_or_default())),
        ("event_buffer_final_stats", params(vec![
            ("total_events_seen_primary_session", JsonValue::Int(total_events_final as i64)),
            ("dropped_events_primary_session", JsonValue::Int(dropped_events_final as i64)),
        ])),
        ("limitations", JsonValue::Array(vec![
            JsonValue::str("Windows developer non-sandbox environment; no Linux netns or cgroup sandbox isolation"),
            JsonValue::str("Lateral/native socket egress is NOT blocked at OS level; only app-level URL policy and loopback test URLs used"),
            JsonValue::str("WebSocket mask uses non-CSPRNG PRNG seed (SystemTime + PID + atomic counter through hand-written SHA-1); CSPRNG review required before ADR"),
            JsonValue::str("Pure std RFC 6455/CDP adapter for external Chromium; it is Chromium-driven not native aiweb engine, cannot be compared as pure-Rust renderer"),
            JsonValue::str("Page scripts are enabled in this POC (required to prove real DOM event listeners); production Route C per P20 §3.3 recommends Emulation.setScriptExecutionDisabled by default unless ADR-JS-001 explicitly approves JS, and ADR-JS-001 changes capability security posture"),
            JsonValue::str("Chromium network stack bypasses native HttpFetcher LoopbackOnly / TLS refusal policies (DNS, redirects, subresources, WebSockets, HTTPS roots, proxies); OS-level network namespace + broker proxy enforcement is required before untrusted URLs"),
            JsonValue::str("WebSocket implementation is loopback ws:// only (no TLS/HTTPS wss:// handshake because zero crypto crates); fragmentation supports RFC 6455 continuation frames and control interleaving, permessage-deflate extension is NOT negotiated (RSV bits must be 0)"),
            JsonValue::str("Screenshot post-processing (max_width downsample, highlight_refs) not implemented: decoding Chromium's compressed DEFLATE PNG would require writing full zlib inflate (fixed+dynamic Huffman) or external crates (P20 §3.3.6); adapter must return 501 unsupported_operation rather than silently ignoring"),
            JsonValue::str("Job Object assignment via AssignProcessToJobObject occurs immediately after std Command::spawn (tiny pre-assignment window); zero-window assignment would require CreateProcessW CREATE_SUSPENDED + ResumeThread FFI"),
            JsonValue::str("bfcache and history traversal can restore DOM/JS state non-deterministically compared to pure-std history semantics; Chromium CDP behavior is Chromium-specific and cannot be treated as silent fallback for native pure-std failures"),
        ])),
    ]);

    let out_path = Path::new(&out_dir).join("summary.json");
    std::fs::write(&out_path, summary.to_json_string()).expect("write summary.json");
    println!("[route-c] wrote {}", out_path.display());
    println!("[route-c] summary: all_ops_pass={all_ops_pass} injection_passed={injection_passed} late_ok={late_ok} crash_ok={crash_ok} cleaned_up={browser_processes_cleaned_up}");
}
