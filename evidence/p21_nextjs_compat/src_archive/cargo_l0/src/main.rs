use aiweb_core::browser::BrowserSession;
use aiweb_core::html::{HtmlDocument, NodeId, NodeKind};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Instant;

fn json_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}
fn js(s: &str) -> String {
    format!("\"{}\"", json_esc(s))
}
fn find_by_id(doc: &HtmlDocument, id: &str) -> Option<NodeId> {
    doc.find_by_id(id)
}
fn text_of(doc: &HtmlDocument, id: &str) -> Option<String> {
    find_by_id(doc, id).map(|n| doc.text_content(n))
}
fn h1_text(doc: &HtmlDocument) -> Option<String> {
    doc.elements_by_tag("h1").first().map(|&n| doc.text_content(n))
}

fn rsc_probe(port: u16, path: &str) -> String {
    let out: String;
    match TcpStream::connect(("127.0.0.1", port)) {
        Ok(mut s) => {
            let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(5000)));
            let req = format!(
                "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nRSC: 1\r\nAccept: */*\r\nConnection: close\r\n\r\n",
                path, port
            );
            if s.write_all(req.as_bytes()).is_err() {
                return "{\"ok\":false,\"error\":\"write_failed\"}".to_string();
            }
            let mut buf = Vec::new();
            let mut tmp = [0u8; 8192];
            loop {
                match s.read(&mut tmp) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&tmp[..n]);
                        if buf.len() > 2 * 1024 * 1024 {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let raw = String::from_utf8_lossy(&buf);
            let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw[..], ""));
            let status_line = head.lines().next().unwrap_or("").to_string();
            let ctype = head
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("content-type:"))
                .map(|l| l.split_once(':').map(|x| x.1.trim()).unwrap_or("").to_string())
                .unwrap_or_default();
            let preview: String = body.chars().take(400).collect();
            out = format!(
                "{{\"ok\":true,\"request_header\":\"RSC: 1\",\"status_line\":{},\"content_type\":{},\"total_raw_bytes\":{},\"body_bytes_approx\":{},\"body_preview\":{}}}",
                js(&status_line),
                js(&ctype),
                buf.len(),
                body.len(),
                js(&preview)
            );
        }
        Err(e) => out = format!("{{\"ok\":false,\"error\":{}}}", js(&e.to_string())),
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let base = args.get(1).cloned().unwrap_or_else(|| "http://127.0.0.1:3123/".to_string());
    let out_path = args.get(2).cloned().unwrap_or_else(|| "F:/XINGTIAN_next_poc/out/l0_ssr.json".to_string());
    let port: u16 = base
        .split("127.0.0.1:")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .and_then(|p| p.parse().ok())
        .unwrap_or(3123);

    let mut sess = BrowserSession::new("next-l0", 1280.0).expect("BrowserSession::new");
    let t0 = Instant::now();
    let nav_res = sess.navigate(&base);
    let nav_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let doc = sess.doc();
    let scripts = doc.elements_by_tag("script");
    let mut external_scripts = Vec::new();
    let mut inline_script_count = 0usize;
    let mut inline_script_bytes = 0usize;
    let mut next_f_push_count = 0usize;
    let mut next_f_bytes = 0usize;
    let mut stylesheet_links = Vec::new();
    for &sid in &scripts {
        if let Some(src) = doc.attr(sid, "src") {
            if !src.is_empty() {
                external_scripts.push(src.to_string());
            }
        } else {
            let txt = doc.text_content(sid);
            inline_script_count += 1;
            inline_script_bytes += txt.len();
            if txt.contains("__next_f") {
                next_f_push_count += 1;
                next_f_bytes += txt.len();
            }
        }
    }
    for &lid in &doc.elements_by_tag("link") {
        if doc.attr(lid, "rel").unwrap_or("") == "stylesheet" {
            stylesheet_links.push(doc.attr(lid, "href").unwrap_or("").to_string());
        }
    }
    let input_attrs: Vec<String> = doc
        .elements_by_tag("input")
        .iter()
        .map(|&n| {
            format!(
                "id={} value={} type={}",
                doc.attr(n, "id").unwrap_or(""),
                doc.attr(n, "value").unwrap_or(""),
                doc.attr(n, "type").unwrap_or("")
            )
        })
        .collect();
    let script_srcs_json: Vec<String> = external_scripts.iter().map(|s| js(s)).collect();
    let css_json: Vec<String> = stylesheet_links.iter().map(|s| js(s)).collect();
    let input_json: Vec<String> = input_attrs.iter().map(|s| js(s)).collect();

    let snapshot = sess.take_snapshot("full");
    let (snap_refs_json, snap_text_summary, snap_ref_count, button_ref, link_ref) = match &snapshot {
        Ok(s) => {
            let items: Vec<String> = s
                .refs
                .iter()
                .map(|r| {
                    format!(
                        "{{\"reference\":{},\"role\":{},\"label\":{},\"href\":{}}}",
                        js(&r.reference),
                        js(&r.role),
                        js(&r.label),
                        r.href.as_deref().map(js).unwrap_or_else(|| "null".to_string())
                    )
                })
                .collect();
            let btn = s
                .refs
                .iter()
                .find(|r| r.role == "button")
                .map(|r| r.reference.clone());
            let lnk = s
                .refs
                .iter()
                .find(|r| r.label.contains("Go About") || r.href.as_deref().unwrap_or("").ends_with("/about"))
                .map(|r| r.reference.clone());
            (format!("[{}]", items.join(",")), s.text_summary.clone(), s.refs.len(), btn, lnk)
        }
        Err(e) => ("[]".to_string(), format!("snapshot_error:{}", e), 0, None, None),
    };

    let count_before = text_of(sess.doc(), "count");
    let effect_before = text_of(sess.doc(), "effect-mark");
    let mut btn_activate_err = None::<String>;
    let mut btn_activate_result = None::<String>;
    if let Some(bref) = &button_ref {
        match sess.activate_ref(bref) {
            Ok(s) => btn_activate_result = Some(s),
            Err(e) => btn_activate_err = Some(e),
        }
    }
    let count_after_btn_ref = text_of(sess.doc(), "count");
    let btn_ref_navigated = btn_activate_err.is_none()
        && btn_activate_result.is_some()
        && count_after_btn_ref != count_before;

    let mut activate_at_return = None;
    if let Some(region) = sess
        .layout()
        .interactives
        .iter()
        .find(|r| r.label == "inc")
    {
        let x = region.rect.x + region.rect.w * 0.5;
        let y = region.rect.y + region.rect.h * 0.5 - sess.scroll_y();
        activate_at_return = Some(sess.activate_at(x, y).map(|b| b.to_string()).unwrap_or_else(|e| format!("err:{}", e)));
    }
    let count_after_activate_at = text_of(sess.doc(), "count");

    let mut link_nav_ok = false;
    let mut link_nav_ms = 0.0;
    let mut about_title = None::<String>;
    let mut about_url = None::<String>;
    let mut link_nav_err = None::<String>;
    if let Some(lref) = &link_ref {
        let t = Instant::now();
        match sess.activate_ref(lref) {
            Ok(u) => {
                link_nav_ok = true;
                about_url = Some(u);
            }
            Err(e) => link_nav_err = Some(e),
        }
        link_nav_ms = t.elapsed().as_secs_f64() * 1000.0;
        about_title = text_of(sess.doc(), "about-title");
    }
    let about_url_final = about_url.unwrap_or_else(|| sess.current_url().to_string());
    let can_go_back = sess.can_go_back();
    let mut back_ok = false;
    let mut back_url = String::new();
    if can_go_back {
        back_ok = sess.go_back().unwrap_or(false);
        back_url = sess.current_url().to_string();
    }

    let rsc_json = rsc_probe(port, "/about");
    let node_count = sess.doc().nodes.len();
    let outline = sess.doc().to_outline_text(2000);
    let status_line = sess.status_line();
    let json = format!(
        concat!(
            "{{\n",
            "  \"layer\": \"L0_delivery_pure_std_BrowserSession\",\n",
            "  \"base_url\": {},\n",
            "  \"nav_ok\": {},\n",
            "  \"nav_error\": {},\n",
            "  \"nav_ms\": {:.3},\n",
            "  \"http_status\": {},\n",
            "  \"title\": {},\n",
            "  \"h1_text\": {},\n",
            "  \"ssr_text\": {},\n",
            "  \"initial_count_text\": {},\n",
            "  \"initial_effect_mark\": {},\n",
            "  \"input_dom_attrs\": [{}],\n",
            "  \"external_script_count\": {},\n",
            "  \"external_script_srcs\": [{}],\n",
            "  \"inline_script_count\": {},\n",
            "  \"inline_script_bytes\": {},\n",
            "  \"next_f_push_count\": {},\n",
            "  \"next_f_inline_bytes\": {},\n",
            "  \"external_stylesheet_count\": {},\n",
            "  \"external_stylesheets\": [{}],\n",
            "  \"external_css_warnings\": {},\n",
            "  \"dom_node_count\": {},\n",
            "  \"layout_paint_items\": {},\n",
            "  \"layout_interactives\": {},\n",
            "  \"layout_link_count\": {},\n",
            "  \"snapshot_ok\": {},\n",
            "  \"snapshot_ref_count\": {},\n",
            "  \"snapshot_refs\": {},\n",
            "  \"snapshot_text_summary\": {},\n",
            "  \"button_ref\": {},\n",
            "  \"button_activate_ref_result\": {},\n",
            "  \"button_activate_ref_err\": {},\n",
            "  \"count_before_click\": {},\n",
            "  \"count_after_btn_activate_ref\": {},\n",
            "  \"count_after_activate_at\": {},\n",
            "  \"activate_at_return\": {},\n",
            "  \"button_click_changed_state\": {},\n",
            "  \"link_ref\": {},\n",
            "  \"link_nav_ok\": {},\n",
            "  \"link_nav_err\": {},\n",
            "  \"link_nav_ms\": {:.3},\n",
            "  \"about_url\": {},\n",
            "  \"about_title\": {},\n",
            "  \"can_go_back\": {},\n",
            "  \"back_ok\": {},\n",
            "  \"back_url\": {},\n",
            "  \"rsc_request\": {},\n",
            "  \"outline_text\": {},\n",
            "  \"status_line_after_back\": {}\n",
            "}}\n"
        ),
        js(&base),
        nav_res.is_ok(),
        nav_res.as_ref().err().map(|e| js(e)).unwrap_or_else(|| "null".into()),
        nav_ms,
        sess.status(),
        js(sess.title()),
        h1_text(sess.doc()).as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        text_of(sess.doc(), "ssr-text").as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        count_before.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        effect_before.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        input_json.join(","),
        external_scripts.len(),
        script_srcs_json.join(","),
        inline_script_count,
        inline_script_bytes,
        next_f_push_count,
        next_f_bytes,
        stylesheet_links.len(),
        css_json.join(","),
        sess.external_css_warnings().len(),
        node_count,
        sess.layout().paint_items.len(),
        sess.layout().interactives.len(),
        sess.link_count(),
        snapshot.is_ok(),
        snap_ref_count,
        snap_refs_json,
        js(&snap_text_summary),
        button_ref.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        btn_activate_result.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        btn_activate_err.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        count_before.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        count_after_btn_ref.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        count_after_activate_at.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        activate_at_return.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        count_after_btn_ref != count_before || count_after_activate_at != count_before,
        link_ref.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        link_nav_ok,
        link_nav_err.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        link_nav_ms,
        js(&about_url_final),
        about_title.as_ref().map(|s| js(s)).unwrap_or_else(|| "null".into()),
        can_go_back,
        back_ok,
        js(&back_url),
        rsc_json,
        js(&outline),
        js(&status_line)
    );
    if let Some(parent) = std::path::Path::new(&out_path).parent() {
        std::fs::create_dir_all(parent).ok();
    }
    std::fs::write(&out_path, json).expect("write l0 json");
    // silence unused warning for NodeKind import if unused
    let _ = NodeKind::Document;
    println!("L0 wrote {}", out_path);
}
