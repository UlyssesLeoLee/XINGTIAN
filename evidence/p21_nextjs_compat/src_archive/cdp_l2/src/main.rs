mod chrome;
mod cdp;
mod json;
mod sha;
mod ws;

use chrome::{count_chrome_for_profile, ChromeInstance};
use cdp::CdpClient;
use json::{parse_json, JsonValue};
use sha::{base64_decode, hex_encode, sha256};
use std::path::Path;
use std::time::{Duration, Instant};

const CHROME_EXE: &str =
    "C:/Users/leo19/AppData/Local/ms-playwright/chromium-1254/chrome-win64/chrome.exe";

fn params(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::obj(pairs)
}

fn num_f64(v: &JsonValue) -> f64 {
    match v {
        JsonValue::Int(i) => *i as f64,
        JsonValue::Float(f) => *f,
        _ => 0.0,
    }
}

fn write_out(path: &str, value: &JsonValue) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, value.to_json_string()).map_err(|e| e.to_string())
}

/// `cdp.call` already unwraps the outer CDP response `result`, so for
/// Runtime.evaluate the RemoteObject lives at `ret["result"]` and its
/// by-value payload at `ret["result"]["value"]`.
fn eval_value(client: &mut CdpClient, expression: &str) -> Result<JsonValue, String> {
    let r = client
        .call(
            "Runtime.evaluate",
            params(vec![
                ("expression", JsonValue::str(expression)),
                ("returnByValue", JsonValue::Bool(true)),
            ]),
            10_000,
        )
        .map_err(|e| e.to_string())?;
    if let Some(exc) = r.get("exceptionDetails") {
        return Err(format!("Runtime.evaluate exception: {}", exc.to_json_string()));
    }
    if let Some(ro) = r.get("result") {
        if ro.get("type").is_some() || ro.get("value").is_some() {
            return Ok(ro.get("value").cloned().unwrap_or(JsonValue::Null));
        }
        if let Some(inner_ro) = ro.get("result") {
            return Ok(inner_ro.get("value").cloned().unwrap_or(JsonValue::Null));
        }
    }
    Err(format!("unexpected Runtime.evaluate result shape: {}", r.to_json_string()))
}

fn eval_string(client: &mut CdpClient, expression: &str) -> Result<String, String> {
    let v = eval_value(client, expression)?;
    v.as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("expected string from eval, got {}", v.to_json_string()))
}

fn eval_json(client: &mut CdpClient, expression: &str) -> Result<JsonValue, String> {
    let s = eval_string(client, expression)?;
    parse_json(&s).map_err(|e| format!("inner JSON parse failed: {e}; raw={s}"))
}

fn eval_bool(client: &mut CdpClient, expression: &str) -> bool {
    matches!(eval_value(client, expression), Ok(JsonValue::Bool(true)))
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

fn element_center(client: &mut CdpClient, selector: &str) -> Result<(f64, f64), String> {
    let expr = format!(
        "JSON.stringify(document.querySelector({}).getBoundingClientRect())",
        json_string_literal(selector)
    );
    let rect = eval_json(client, &expr)?;
    let left = rect.get("left").map(num_f64).unwrap_or(0.0);
    let top = rect.get("top").map(num_f64).unwrap_or(0.0);
    let w = rect.get("width").map(num_f64).unwrap_or(0.0);
    let h = rect.get("height").map(num_f64).unwrap_or(0.0);
    Ok((left + w / 2.0, top + h / 2.0))
}

fn json_string_literal(s: &str) -> String {
    JsonValue::str(s).to_json_string()
}

fn click_at(client: &mut CdpClient, x: f64, y: f64) -> Result<(), String> {
    client
        .call(
            "Input.dispatchMouseEvent",
            params(vec![
                ("type", JsonValue::str("mouseMoved")),
                ("x", JsonValue::Float(x)),
                ("y", JsonValue::Float(y)),
            ]),
            5000,
        )
        .map_err(|e| e.to_string())?;
    client
        .call(
            "Input.dispatchMouseEvent",
            params(vec![
                ("type", JsonValue::str("mousePressed")),
                ("x", JsonValue::Float(x)),
                ("y", JsonValue::Float(y)),
                ("button", JsonValue::str("left")),
                ("clickCount", JsonValue::Int(1)),
                ("buttons", JsonValue::Int(1)),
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
                ("buttons", JsonValue::Int(0)),
            ]),
            5000,
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn click_selector(client: &mut CdpClient, selector: &str) -> Result<(f64, f64), String> {
    let (x, y) = element_center(client, selector)?;
    click_at(client, x, y)?;
    Ok((x, y))
}

fn str_field<'a>(v: &'a JsonValue, key: &str) -> &'a str {
    v.get_str(key).unwrap_or("")
}

fn measure_site(client: &mut CdpClient, base_url: &str, screenshot_path: &str) -> Result<JsonValue, String> {
    let browser_version = client
        .call("Browser.getVersion", JsonValue::Object(vec![]), 5000)
        .ok();
    let browser_product = browser_version
        .as_ref()
        .and_then(|v| v.get_str("product"))
        .unwrap_or("unknown")
        .to_string();

    client
        .call("Page.enable", JsonValue::Object(vec![]), 5000)
        .map_err(|e| e.to_string())?;
    client
        .call("Runtime.enable", JsonValue::Object(vec![]), 5000)
        .map_err(|e| e.to_string())?;
    client
        .call("DOM.enable", JsonValue::Object(vec![]), 5000)
        .map_err(|e| e.to_string())?;

    let selftest_val = eval_value(client, "1+1")?;
    let eval_selftest_ok = selftest_val.as_i64() == Some(2);

    client.take_events("Page.loadEventFired");
    let t_nav = Instant::now();
    let nav = client
        .call(
            "Page.navigate",
            params(vec![("url", JsonValue::str(base_url))]),
            15_000,
        )
        .map_err(|e| e.to_string())?;
    let nav_error_text = nav.get_str("errorText").map(|s| s.to_string());
    let load_event_fired = wait_load_event(client, 15_000);
    let load_wait_ms = t_nav.elapsed().as_millis() as i64;

    let hydration_deadline = Instant::now() + Duration::from_secs(15);
    let hydration_expr = "window.__HYDRATED__ >= 1 && !!document.getElementById('effect-mark') && document.getElementById('effect-mark').textContent === 'effect-ran'";
    let mut hydration_completed = false;
    loop {
        client.pump_for(50);
        if eval_bool(client, hydration_expr) {
            hydration_completed = true;
            break;
        }
        if Instant::now() >= hydration_deadline {
            break;
        }
    }
    let hydration_ms = t_nav.elapsed().as_millis() as i64;

    let timing = eval_json(
        client,
        "(() => { const n = performance.getEntriesByType('navigation')[0] || {}; return JSON.stringify({domContentLoadedEventEnd: n.domContentLoadedEventEnd || 0, loadEventEnd: n.loadEventEnd || 0, responseEnd: n.responseEnd || 0}); })()",
    )?;

    let initial = eval_json(
        client,
        "JSON.stringify({title: document.title, ssr_text: document.getElementById('ssr-text')?.textContent ?? null, count: document.getElementById('count')?.textContent ?? null, effect_mark: document.getElementById('effect-mark')?.textContent ?? null, echo: document.getElementById('echo')?.textContent ?? null, name_input_value: document.getElementById('name-input')?.value ?? null})",
    )?;

    let btn_pos1 = click_selector(client, "#inc-btn")?;
    client.pump_for(300);
    let click1_count = eval_string(
        client,
        "document.getElementById('count')?.textContent ?? ''",
    )?;
    let btn_pos2 = click_selector(client, "#inc-btn")?;
    client.pump_for(300);
    let click2_count = eval_string(
        client,
        "document.getElementById('count')?.textContent ?? ''",
    )?;
    let counter_worked = click1_count == "1" && click2_count == "2";

    // Focus #name-input with a real coordinate click, then replace existing value
    // with Ctrl+A + Backspace and trusted Input.insertText.
    let input_pos = click_selector(client, "#name-input")?;
    let _ = eval_value(
        client,
        "(() => { const el = document.getElementById('name-input'); el.focus(); return document.activeElement === el; })()",
    )?;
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
            .map_err(|e| e.to_string())?;
    }
    for ev_type in ["keyDown", "keyUp"] {
        client
            .call(
                "Input.dispatchKeyEvent",
                params(vec![
                    ("type", JsonValue::str(ev_type)),
                    ("key", JsonValue::str("Backspace")),
                    ("code", JsonValue::str("Backspace")),
                    ("windowsVirtualKeyCode", JsonValue::Int(8)),
                ]),
                5000,
            )
            .map_err(|e| e.to_string())?;
    }
    client
        .call(
            "Input.insertText",
            params(vec![("text", JsonValue::str("rust-next"))]),
            5000,
        )
        .map_err(|e| e.to_string())?;
    client.pump_for(500);
    let input_state = eval_json(
        client,
        "JSON.stringify((() => { const el = document.getElementById('name-input'); return {live_value: el?.value ?? null, html_value_attribute: el?.getAttribute('value') ?? null, echo: document.getElementById('echo')?.textContent ?? null}; })())",
    )?;
    let live_value = input_state.get_str("live_value").unwrap_or("").to_string();
    let html_value_attribute = input_state
        .get("html_value_attribute")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let input_echo = input_state.get_str("echo").unwrap_or("").to_string();
    let input_worked = input_echo == "echo:rust-next"
        || input_echo.contains("rust-next")
        || (live_value.contains("rust-next") && input_echo == format!("echo:{live_value}"));

    // Client-side SPA navigation proof.
    let marker_before = eval_string(
        client,
        "window.__SPA_MARKER__ = 'alive-' + Math.random()",
    )?;
    click_selector(client, "a#to-about")?;
    let spa_deadline = Instant::now() + Duration::from_secs(8);
    let mut reached_about = false;
    loop {
        client.pump_for(50);
        if eval_bool(
            client,
            "location.pathname === '/about' && !!document.getElementById('about-title')",
        ) {
            reached_about = true;
            break;
        }
        if Instant::now() >= spa_deadline {
            break;
        }
    }
    let about_state = eval_json(
        client,
        "JSON.stringify({pathname: location.pathname, href: location.href, about_title: document.getElementById('about-title')?.textContent ?? null, spa_marker_after: window.__SPA_MARKER__ ?? null})",
    )?;
    let about_pathname = str_field(&about_state, "pathname").to_string();
    let about_href = str_field(&about_state, "href").to_string();
    let about_title = str_field(&about_state, "about_title").to_string();
    let spa_marker_after = str_field(&about_state, "spa_marker_after").to_string();
    let spa_client_routing_worked = about_pathname == "/about"
        && about_title == "About Page"
        && spa_marker_after == marker_before;

    let _ = eval_value(
        client,
        "document.getElementById('to-home').click()",
    );
    let home_deadline = Instant::now() + Duration::from_secs(8);
    loop {
        client.pump_for(50);
        if eval_bool(client, "location.pathname === '/'") {
            break;
        }
        if Instant::now() >= home_deadline {
            break;
        }
    }
    client.pump_for(300);
    let back_home_path = eval_string(client, "location.pathname")?;
    let back_home_inc_btn_visible = eval_bool(
        client,
        "(() => { const b = document.getElementById('inc-btn'); if (!b) return false; const r = b.getBoundingClientRect(); return r.width > 0 && r.height > 0; })()",
    );
    let count_after_back_home = eval_string(
        client,
        "document.getElementById('count')?.textContent ?? ''",
    )?;

    // Resource statistics on the SPA session before the final full reload.
    let resources_list = eval_json(
        client,
        "JSON.stringify(performance.getEntriesByType('resource').map(e=>({name:e.name, initiatorType:e.initiatorType, decodedBodySize:e.decodedBodySize||0, transferSize:e.transferSize||0, duration:e.duration})))",
    )?;
    let mut script_count = 0i64;
    let mut script_decoded_bytes = 0i64;
    let mut script_transfer_bytes = 0i64;
    let mut non_script_decoded_bytes = 0i64;
    let mut non_script_transfer_bytes = 0i64;
    let mut css_decoded_bytes = 0i64;
    let mut total_decoded_bytes = 0i64;
    let mut total_transfer_bytes = 0i64;
    let total_resource_requests = resources_list.as_array().map(|a| a.len()).unwrap_or(0) as i64;
    if let Some(items) = resources_list.as_array() {
        for it in items {
            let dec = it.get("decodedBodySize").map(num_f64).unwrap_or(0.0) as i64;
            let tr = it.get("transferSize").map(num_f64).unwrap_or(0.0) as i64;
            let init = it.get_str("initiatorType").unwrap_or("");
            total_decoded_bytes += dec;
            total_transfer_bytes += tr;
            if init == "script" {
                script_count += 1;
                script_decoded_bytes += dec;
                script_transfer_bytes += tr;
            } else {
                non_script_decoded_bytes += dec;
                non_script_transfer_bytes += tr;
                if init == "link" || init == "css" {
                    css_decoded_bytes += dec;
                }
            }
        }
    }
    let resources = params(vec![
        ("script_count", JsonValue::Int(script_count)),
        ("script_decoded_body_bytes", JsonValue::Int(script_decoded_bytes)),
        ("script_transfer_bytes", JsonValue::Int(script_transfer_bytes)),
        ("total_resource_requests", JsonValue::Int(total_resource_requests)),
        ("non_script_decoded_bytes", JsonValue::Int(non_script_decoded_bytes)),
        ("non_script_transfer_bytes", JsonValue::Int(non_script_transfer_bytes)),
        ("css_decoded_bytes", JsonValue::Int(css_decoded_bytes)),
        ("all_decoded_body_bytes", JsonValue::Int(total_decoded_bytes)),
        ("all_transfer_bytes", JsonValue::Int(total_transfer_bytes)),
        ("raw_entries", resources_list),
    ]);

    // Full reload of home and screenshot.
    client.take_events("Page.loadEventFired");
    client
        .call(
            "Page.navigate",
            params(vec![("url", JsonValue::str(base_url))]),
            15_000,
        )
        .map_err(|e| e.to_string())?;
    let screenshot_load_fired = wait_load_event(client, 15_000);
    client.pump_for(300);
    let shot = client
        .call(
            "Page.captureScreenshot",
            params(vec![("format", JsonValue::str("png"))]),
            15_000,
        )
        .map_err(|e| e.to_string())?;
    let b64 = shot.get_str("data").unwrap_or("");
    let png_bytes = base64_decode(b64)?;
    if let Some(parent) = Path::new(screenshot_path).parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(screenshot_path, &png_bytes).map_err(|e| e.to_string())?;
    let sig_ok = png_bytes.len() >= 8 && &png_bytes[..8] == b"\x89PNG\r\n\x1a\n";
    let png_sha = hex_encode(&sha256(&png_bytes));

    let title = initial.get_str("title").unwrap_or("").to_string();
    let ssr_text = initial.get_str("ssr_text").unwrap_or("").to_string();
    let initial_count = initial.get_str("count").unwrap_or("").to_string();
    let effect_mark = initial.get_str("effect_mark").unwrap_or("").to_string();
    let initial_echo = initial.get_str("echo").unwrap_or("").to_string();
    let initial_input = initial.get_str("name_input_value").unwrap_or("").to_string();

    Ok(params(vec![
        ("site_unreachable", JsonValue::Bool(false)),
        ("browser_product", JsonValue::str(browser_product)),
        ("eval_selftest_ok", JsonValue::Bool(eval_selftest_ok)),
        ("eval_selftest_value", selftest_val),
        ("navigation_error_text", nav_error_text.map(JsonValue::str).unwrap_or(JsonValue::Null)),
        ("load_event_fired", JsonValue::Bool(load_event_fired)),
        ("load_event_wait_ms", JsonValue::Int(load_wait_ms)),
        ("hydration_completed", JsonValue::Bool(hydration_completed)),
        ("hydration_ms", JsonValue::Int(hydration_ms)),
        ("navigation_timing", timing),
        ("title", JsonValue::str(title)),
        ("ssr_text", JsonValue::str(ssr_text)),
        ("initial_count", JsonValue::str(initial_count)),
        ("initial_effect_mark", JsonValue::str(effect_mark)),
        ("initial_echo", JsonValue::str(initial_echo)),
        ("initial_name_input_value", JsonValue::str(initial_input)),
        ("initial_state", initial),
        ("click1_count", JsonValue::str(click1_count)),
        ("click2_count", JsonValue::str(click2_count)),
        ("counter_worked", JsonValue::Bool(counter_worked)),
        ("inc_btn_click1_xy", JsonValue::Array(vec![JsonValue::Float(btn_pos1.0), JsonValue::Float(btn_pos1.1)])),
        ("inc_btn_click2_xy", JsonValue::Array(vec![JsonValue::Float(btn_pos2.0), JsonValue::Float(btn_pos2.1)])),
        ("input_live_value", JsonValue::str(live_value)),
        ("input_html_value_attribute", JsonValue::str(html_value_attribute)),
        ("input_echo_after", JsonValue::str(input_echo)),
        ("input_worked", JsonValue::Bool(input_worked)),
        ("name_input_click_xy", JsonValue::Array(vec![JsonValue::Float(input_pos.0), JsonValue::Float(input_pos.1)])),
        ("spa_reached_about", JsonValue::Bool(reached_about)),
        ("marker_before", JsonValue::str(marker_before)),
        ("spa_marker_after", JsonValue::str(spa_marker_after)),
        ("about_pathname", JsonValue::str(about_pathname)),
        ("about_href", JsonValue::str(about_href)),
        ("about_title", JsonValue::str(about_title)),
        ("spa_client_routing_worked", JsonValue::Bool(spa_client_routing_worked)),
        ("back_home_path", JsonValue::str(back_home_path)),
        ("back_home_inc_btn_visible", JsonValue::Bool(back_home_inc_btn_visible)),
        ("count_after_back_home", JsonValue::str(count_after_back_home)),
        ("resources", resources),
        ("screenshot_load_event_fired", JsonValue::Bool(screenshot_load_fired)),
        ("screenshot_path", JsonValue::str(screenshot_path.replace('\\', "/"))),
        ("screenshot_png_bytes", JsonValue::Int(png_bytes.len() as i64)),
        ("screenshot_sha256", JsonValue::str(png_sha)),
        ("screenshot_signature_ok", JsonValue::Bool(sig_ok)),
    ]))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("usage: cdp_l2 <base_url> <out_json> <screenshot_png>");
        std::process::exit(2);
    }
    let base_url = args[1].clone();
    let out_json = args[2].clone();
    let screenshot_png = args[3].clone();

    // Parse loopback port and path from base_url (default 3123 and "/").
    let stripped = base_url.strip_prefix("http://").unwrap_or(&base_url);
    let (authority, path_part) = stripped.split_once('/').unwrap_or((stripped, ""));
    let port: u16 = authority
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse::<u16>().ok())
        .unwrap_or(3123);
    let path = format!("/{}", path_part);

    // Wait up to 900s for site readiness, probing every 5s.
    let wait_start = Instant::now();
    let mut reachable = false;
    let mut last_http_err = String::new();
    loop {
        match chrome::http_get_loopback(port, &path, 2000) {
            Ok(_) => {
                reachable = true;
                break;
            }
            Err(e) => last_http_err = e,
        }
        if wait_start.elapsed().as_secs() >= 900 {
            break;
        }
        std::thread::sleep(Duration::from_secs(5));
    }
    if !reachable {
        let out = params(vec![
            ("site_unreachable", JsonValue::Bool(true)),
            ("base_url", JsonValue::str(&base_url)),
            ("site_wait_ms", JsonValue::Int(wait_start.elapsed().as_millis() as i64)),
            ("last_http_error", JsonValue::str(last_http_err)),
        ]);
        let _ = write_out(&out_json, &out);
        eprintln!("site unreachable after 900s; wrote {}", out_json);
        std::process::exit(0);
    }
    let site_wait_ms = wait_start.elapsed().as_millis() as i64;

    let tmp_root = Path::new("F:/XINGTIAN_next_poc/chrome_tmp");
    let _ = std::fs::create_dir_all(tmp_root);
    let extra_args = [
        "--headless=new",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-networking",
        "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
        "--window-size=1280,900",
    ];

    let mut inst = match ChromeInstance::launch(CHROME_EXE, tmp_root, "next_l2", &extra_args) {
        Ok(i) => i,
        Err(e) => {
            let out = params(vec![
                ("site_unreachable", JsonValue::Bool(false)),
                ("launch_failed", JsonValue::Bool(true)),
                ("error", JsonValue::str(e.to_string())),
                ("site_wait_ms", JsonValue::Int(site_wait_ms)),
            ]);
            let _ = write_out(&out_json, &out);
            std::process::exit(1);
        }
    };
    let user_data_dir_fwd = inst.user_data_dir_fwd.clone();
    let (during_live, during_rows) = count_chrome_for_profile(&user_data_dir_fwd).unwrap_or((0, 0));

    let mut client = match CdpClient::connect(&inst.page_ws_url, 10_000) {
        Ok(c) => c,
        Err(e) => {
            let close_res = inst.close_gracefully(5000);
            let (rem, _) = count_chrome_for_profile(&user_data_dir_fwd).unwrap_or((u32::MAX, u32::MAX));
            let out = params(vec![
                ("site_unreachable", JsonValue::Bool(false)),
                ("connect_failed", JsonValue::Bool(true)),
                ("error", JsonValue::str(e)),
                ("close_result", close_res),
                ("remaining_chrome_processes", JsonValue::Int(rem as i64)),
            ]);
            let _ = write_out(&out_json, &out);
            std::process::exit(1);
        }
    };

    let measured = measure_site(&mut client, &base_url, &screenshot_png);
    let close_result = inst.close_gracefully(5000);
    client.close_transport();
    let (rem_live, rem_rows) =
        count_chrome_for_profile(&user_data_dir_fwd).unwrap_or((u32::MAX, u32::MAX));

    let mut final_obj = match measured {
        Ok(v) => v,
        Err(e) => params(vec![
            ("site_unreachable", JsonValue::Bool(false)),
            ("measurement_failed", JsonValue::Bool(true)),
            ("error", JsonValue::str(e)),
        ]),
    };
    if let JsonValue::Object(pairs) = &mut final_obj {
        pairs.push(("base_url".to_string(), JsonValue::str(&base_url)));
        pairs.push(("site_wait_ms".to_string(), JsonValue::Int(site_wait_ms)));
        pairs.push(("user_data_dir".to_string(), JsonValue::str(&user_data_dir_fwd)));
        pairs.push(("chrome_processes_during_session_live".to_string(), JsonValue::Int(during_live as i64)));
        pairs.push(("chrome_processes_during_session_cim_rows".to_string(), JsonValue::Int(during_rows as i64)));
        pairs.push(("close_result".to_string(), close_result));
        pairs.push(("remaining_chrome_processes".to_string(), JsonValue::Int(rem_live as i64)));
        pairs.push(("remaining_chrome_cim_rows".to_string(), JsonValue::Int(rem_rows as i64)));
    }

    if let Err(e) = write_out(&out_json, &final_obj) {
        eprintln!("failed writing {out_json}: {e}");
        std::process::exit(1);
    }
    println!("wrote {} (remaining chrome processes: {})", out_json, rem_live);
}
