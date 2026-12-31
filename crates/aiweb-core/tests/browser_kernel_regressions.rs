//! P13-04 regressions: native layout engine, BGRA rasterizer and BrowserSession.
//!
//! Offline only: network fetches use in-memory `PageFetcher` closures or built-in
//! `about:` pages. Loopback `HttpFetcher` is only exercised against closed port
//! failure paths implicitly via policy checks (no public internet).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use aiweb_core::browser::{engine_error_code, BrowserSession};
use aiweb_core::html::HtmlDocument;
use aiweb_core::http_client::{FetchResponse, PageFetcher};
use aiweb_core::layout::{
    hit_test, layout_document, paint_to_bgra, InteractiveKind, LayoutResult, PaintItem, Rect,
};
use aiweb_core::url::Url;
use aiweb_core::EngineError;

fn html_resp(u: &Url, status: u16, reason: &str, body: &str) -> FetchResponse {
    FetchResponse {
        final_url: u.to_url_string(),
        status,
        reason: reason.to_string(),
        headers: vec![(
            "content-type".to_string(),
            "text/html; charset=utf-8".to_string(),
        )],
        body: body.as_bytes().to_vec(),
    }
}

fn text_runs(layout: &LayoutResult) -> Vec<&aiweb_core::layout::TextRun> {
    layout
        .paint_items
        .iter()
        .filter_map(|it| match it {
            PaintItem::Text(r) => Some(r),
            PaintItem::Box { .. } => None,
        })
        .collect()
}

fn box_rect_for(layout: &LayoutResult, node_id: usize) -> Rect {
    layout
        .node_rects
        .iter()
        .find(|(id, _)| *id == node_id)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("node_rects missing element {node_id}"))
}

#[test]
fn red_p13_layout_block_flow_text_links_and_hit_test() {
    // Fragment without <body>: layout must start from doc.root so all blocks lay out.
    let html = r##"<h1 id="h">Native Layout</h1>
<p id="p" style="background-color:#ffee88; padding: 10px; border: 3px solid #111111">Hello <a href="/alpha">Alpha Link</a> and <a href="https://example.test/beta">Beta Link</a></p>
<a id="block-a" style="display:block; background-color:#d0e8ff; border:1px solid #000" href="/block-link">Block Level Link</a>"##;
    let doc = HtmlDocument::parse(html);
    assert!(
        doc.tag_name(doc.body()) != Some("body"),
        "fixture is body-less"
    );
    let styles = aiweb_core::css::Stylesheet::from_html_styles(&doc);
    let layout = layout_document(&doc, &styles, 800.0);

    assert_eq!(layout.viewport_width, 800.0);
    assert!(layout.content_height > 60.0);

    let h_node = doc.find_by_id("h").expect("h1 id");
    let p_node = doc.find_by_id("p").expect("p id");
    let block_a_node = doc.find_by_id("block-a").expect("block a id");
    let h_rect = box_rect_for(&layout, h_node);
    let p_rect = box_rect_for(&layout, p_node);
    let block_rect = box_rect_for(&layout, block_a_node);
    assert!(h_rect.y >= 0.0);
    assert!(
        p_rect.y >= h_rect.y + h_rect.h,
        "blocks stack vertically without overlap: p.y={} h.bottom={}",
        p_rect.y,
        h_rect.y + h_rect.h
    );
    assert!(
        block_rect.y >= p_rect.y + p_rect.h - 0.5,
        "block anchor comes after p box"
    );
    assert!(
        block_rect.w > 600.0,
        "block anchor fills container width: {}",
        block_rect.w
    );

    // Parent Box paint item precedes its child Text runs so bg/border draws underneath.
    let p_box_idx = layout
        .paint_items
        .iter()
        .position(|it| matches!(it, PaintItem::Box { rect, background: Some((255, 238, 136)), .. } if *rect == p_rect))
        .expect("p background box emitted");
    let hello_idx = layout
        .paint_items
        .iter()
        .position(|it| matches!(it, PaintItem::Text(r) if r.text.starts_with("Hello")))
        .expect("Hello text run emitted");
    assert!(p_box_idx < hello_idx, "parent Box drawn before its text");

    let alpha = layout
        .interactives
        .iter()
        .find(|r| r.href.as_deref() == Some("/alpha"))
        .expect("alpha link interactive");
    assert_eq!(alpha.kind, InteractiveKind::Link);
    assert_eq!(alpha.label, "Alpha Link");
    assert_eq!(doc.tag_name(alpha.node_id), Some("a"));
    assert!(alpha.rect.w >= 4.0 && alpha.rect.h >= 4.0);
    assert!(alpha.rect.x >= p_rect.x - 0.1);

    let beta = layout
        .interactives
        .iter()
        .find(|r| r.href.as_deref() == Some("https://example.test/beta"))
        .expect("beta link interactive");
    assert_eq!(beta.label, "Beta Link");
    assert!(
        beta.rect.x >= alpha.rect.x + alpha.rect.w - 1.0,
        "links on same line ordered left-to-right"
    );

    let block_inter = layout
        .interactives
        .iter()
        .find(|r| r.node_id == block_a_node)
        .expect("block-level <a> gets InteractiveRegion");
    assert_eq!(block_inter.kind, InteractiveKind::Link);
    assert_eq!(block_inter.href.as_deref(), Some("/block-link"));
    assert_eq!(
        block_inter.rect, block_rect,
        "block interactive uses its box rect"
    );

    let cx = alpha.rect.x + alpha.rect.w * 0.5;
    let cy = alpha.rect.y + alpha.rect.h * 0.5;
    assert_eq!(
        hit_test(&layout, cx, cy).map(|r| r.node_id),
        Some(alpha.node_id)
    );
    assert!(hit_test(&layout, 799.0, layout.content_height + 300.0).is_none());

    // hit_test smallest-area-wins and tie-first determinism.
    let synth = LayoutResult {
        viewport_width: 100.0,
        content_height: 100.0,
        paint_items: Vec::new(),
        interactives: vec![
            aiweb_core::layout::InteractiveRegion {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 50.0,
                    h: 50.0,
                },
                node_id: 11,
                href: None,
                label: "big".into(),
                kind: InteractiveKind::Other,
            },
            aiweb_core::layout::InteractiveRegion {
                rect: Rect {
                    x: 10.0,
                    y: 10.0,
                    w: 10.0,
                    h: 10.0,
                },
                node_id: 12,
                href: None,
                label: "small".into(),
                kind: InteractiveKind::Other,
            },
        ],
        node_rects: Vec::new(),
    };
    assert_eq!(hit_test(&synth, 15.0, 15.0).map(|r| r.node_id), Some(12));

    // Rect half-open containment.
    let rr = Rect {
        x: 5.0,
        y: 5.0,
        w: 10.0,
        h: 10.0,
    };
    assert!(rr.contains(5.0, 5.0));
    assert!(rr.contains(14.99, 14.99));
    assert!(!rr.contains(15.0, 10.0));
    assert!(!rr.contains(10.0, 15.0));
    assert!(!Rect {
        x: 0.0,
        y: 0.0,
        w: -5.0,
        h: 10.0
    }
    .contains(-2.0, 5.0));

    // Determinism + BGRA rasterizer output contract.
    let layout_b = layout_document(&doc, &styles, 800.0);
    assert_eq!(layout.paint_items, layout_b.paint_items);
    let px_a = paint_to_bgra(&layout, 0.0, 320, 240);
    let px_b = paint_to_bgra(&layout_b, 0.0, 320, 240);
    assert_eq!(px_a.len(), 320 * 240 * 4);
    assert_eq!(
        px_a, px_b,
        "identical inputs yield byte-identical BGRA frames"
    );
    assert!(
        px_a.as_chunks::<4>().0.iter().all(|px| px[3] == 255),
        "all pixels opaque"
    );
    let non_white = px_a
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] != 255 || px[1] != 255 || px[2] != 255)
        .count();
    assert!(
        non_white > 100,
        "boxes and glyphs produce visible non-white pixels: {non_white}"
    );
    // Specific box color check at p box interior (away from border and glyphs).
    let sample_x = p_rect.x as usize + 4;
    let sample_y = p_rect.y as usize + 4;
    let o = (sample_y * 320 + sample_x) * 4;
    assert_eq!(
        &px_a[o..o + 4],
        &[0x88, 0xee, 0xff, 255],
        "BGRA byte order (B,G,R,A)"
    );

    // Extreme scroll and negative rects never panic.
    let _ = paint_to_bgra(&layout, 1e9, 40, 40);
    let _ = paint_to_bgra(&layout, -1e9, 40, 40);
    let weird = LayoutResult {
        paint_items: vec![PaintItem::Box {
            rect: Rect {
                x: -500.0,
                y: -500.0,
                w: 100000.0,
                h: 100000.0,
            },
            background: Some((1, 2, 3)),
            border_width: 2.0,
            border_color: (0, 0, 0),
        }],
        ..layout
    };
    let _ = paint_to_bgra(&weird, -250.0, 16, 16);
}

#[test]
fn red_p13_layout_display_none_and_overflow_wrapping() {
    let mut html = String::from(
        r##"<html><head><style>p { color: #222222; }</style><script>var secret_script_word = 123;</script></head><body>
<div id="hidden-box" style="display:none"><a id="hidden-link" href="/secret">SecretDecoyLink</a><p>HiddenParagraphContent</p></div>
<p>VisibleLeadText</p>"##,
    );
    html.push_str("<p id=\"wrap\">");
    for i in 0..40 {
        html.push_str(&format!("word{i} "));
    }
    html.push_str("SupercalifragilisticexpialidociousUnbreakableToken123456789</p>");
    html.push_str("<p>LineOneFirst<br>LineTwoSecond</p>");
    html.push_str("<p><button>Press Me</button><input type=\"text\" value=\"typed-val\"><input type=\"submit\" value=\"Go\"><input type=\"checkbox\"></p>");
    html.push_str("<p style=\"text-align:left\">AlignSampleText</p><p style=\"text-align:center\">AlignSampleText</p><p style=\"text-align:right\">AlignSampleText</p>");
    html.push_str("</body></html>");

    let doc = HtmlDocument::parse(&html);
    let styles = aiweb_core::css::Stylesheet::from_html_styles(&doc);
    let hidden_box = doc.find_by_id("hidden-box").unwrap();
    let hidden_link = doc.find_by_id("hidden-link").unwrap();

    let wide = layout_document(&doc, &styles, 800.0);
    let runs = text_runs(&wide);
    assert!(runs.iter().any(|r| r.text.contains("VisibleLeadText")));
    assert!(runs.iter().all(|r| !r.text.contains("SecretDecoyLink")
        && !r.text.contains("HiddenParagraphContent")
        && !r.text.contains("secret_script_word")));
    assert!(
        wide.node_rects
            .iter()
            .all(|(id, _)| *id != hidden_box && *id != hidden_link),
        "hidden subtree never gets node_rects"
    );
    assert!(wide
        .interactives
        .iter()
        .all(|r| r.href.as_deref() != Some("/secret") && !r.label.contains("SecretDecoyLink")));

    // Narrow viewport clamped to >= 120.0 and words wrap within content right edge.
    let narrow = layout_document(&doc, &styles, 50.0);
    assert_eq!(narrow.viewport_width, 120.0);
    for r in text_runs(&narrow) {
        assert!(
            r.rect.x.is_finite()
                && r.rect.y.is_finite()
                && r.rect.w.is_finite()
                && r.rect.h.is_finite()
        );
        assert!(
            r.rect.x >= -0.01,
            "run x stays at/inside left content edge: {r:?}"
        );
        assert!(r.rect.w >= 0.0, "non-negative run width");
        assert!(
            r.rect.x + r.rect.w <= narrow.viewport_width + 0.5,
            "run stays within viewport content width: {r:?}"
        );
    }
    let wrap_ys: std::collections::BTreeSet<i64> = text_runs(&narrow)
        .iter()
        .filter(|r| r.text.contains("word") || r.text.contains("Supercalifragilistic"))
        .map(|r| r.rect.y.round() as i64)
        .collect();
    assert!(
        wrap_ys.len() >= 5,
        "narrow viewport wraps text onto many lines, got {}",
        wrap_ys.len()
    );

    // <br> forces line break.
    let r_one = text_runs(&wide)
        .into_iter()
        .find(|r| r.text.contains("LineOneFirst"))
        .unwrap();
    let r_two = text_runs(&wide)
        .into_iter()
        .find(|r| r.text.contains("LineTwoSecond"))
        .unwrap();
    assert!(
        r_two.rect.y >= r_one.rect.y + r_one.rect.h - 0.5,
        "br advances to next line: {r_one:?} vs {r_two:?}"
    );

    // Controls and kinds.
    let button = wide
        .interactives
        .iter()
        .find(|r| r.label == "Press Me")
        .expect("button region");
    assert_eq!(button.kind, InteractiveKind::Button);
    let input_txt = wide
        .interactives
        .iter()
        .find(|r| r.label == "typed-val")
        .expect("input text region");
    assert_eq!(input_txt.kind, InteractiveKind::Input);
    let input_sub = wide
        .interactives
        .iter()
        .find(|r| r.label == "Go")
        .expect("submit region");
    assert_eq!(input_sub.kind, InteractiveKind::Button);
    let cb = wide
        .interactives
        .iter()
        .find(|r| r.kind == InteractiveKind::Other)
        .expect("checkbox Other kind");
    assert_eq!(cb.rect.w.max(cb.rect.h), cb.rect.w);
    assert!(cb.rect.w >= 16.0 && cb.rect.h >= 10.0);
    let bcx = button.rect.x + button.rect.w * 0.5;
    let bcy = button.rect.y + button.rect.h * 0.5;
    assert_eq!(
        hit_test(&wide, bcx, bcy).map(|r| r.node_id),
        Some(button.node_id)
    );

    // TextAlign shifts runs horizontally.
    let aligned: Vec<f32> = text_runs(&wide)
        .iter()
        .filter(|r| r.text.contains("AlignSampleText"))
        .map(|r| r.rect.x)
        .collect();
    assert_eq!(aligned.len(), 3, "three alignment sample runs");
    assert!(
        aligned[1] > aligned[0] + 20.0,
        "center aligned shifts right: {aligned:?}"
    );
    assert!(
        aligned[2] > aligned[1] + 20.0,
        "right aligned shifts further: {aligned:?}"
    );

    // Deeply nested DOM (bounded by parser depth cap) lays out without stack overflow.
    let mut deep = String::new();
    for _ in 0..300 {
        deep.push_str("<div>");
    }
    deep.push_str("<a href=\"/deep\">DeepLink</a>");
    for _ in 0..300 {
        deep.push_str("</div>");
    }
    let ddoc = HtmlDocument::parse(&deep);
    let dstyles = aiweb_core::css::Stylesheet::from_html_styles(&ddoc);
    let dlay = layout_document(&ddoc, &dstyles, 600.0);
    assert!(dlay
        .interactives
        .iter()
        .any(|r| r.href.as_deref() == Some("/deep")));
    assert!(dlay.paint_items.len() < 5000, "node cap respected");
}

fn tall_scroll_html(base_label: &str) -> String {
    let mut s = String::from("<html><head><title>Scroll</title></head><body>");
    for i in 0..40 {
        s.push_str(&format!("<p style=\"margin:10px 0px 10px 0px\">Row {i} {base_label} <a href=\"/link/{i}\">ScrollLink {i}</a></p>"));
    }
    s.push_str("</body></html>");
    s
}

#[test]
fn red_p13_browser_navigate_history_and_generation_ref_invalidation() {
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_in = Arc::clone(&calls);
    let fetcher = move |u: &Url| -> Result<FetchResponse, String> {
        calls_in.fetch_add(1, Ordering::SeqCst);
        let body = match u.path.as_str() {
            "/one" => "<html><head><title>One</title></head><body><h1>Page One</h1><a href=\"/two\">To Two</a></body></html>".to_string(),
            "/two" => "<html><head><title>Two</title></head><body><h1>Page Two</h1><a href=\"/three\">To Three</a></body></html>".to_string(),
            "/three" => "<html><head><title>Three</title></head><body><h1>Page Three</h1><a href=\"/one\">Back One</a></body></html>".to_string(),
            "/scroll" => tall_scroll_html("scroll-body"),
            other => return Err(format!("no_route:{other}")),
        };
        Ok(html_resp(u, 200, "OK", &body))
    };

    let mut s = BrowserSession::with_fetcher(
        "hist-space",
        800.0,
        Box::new(fetcher),
        "http://127.0.0.1:8080/one",
    )
    .unwrap();
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/one");
    assert_eq!(s.title(), "One");
    assert_eq!(s.status(), 200);
    assert!(s.generation() > 0);
    assert_eq!(s.back_count(), 0);
    assert_eq!(s.forward_count(), 0);
    assert_eq!(s.interactive_count(), s.layout().interactives.len());
    assert_eq!(s.link_count(), 1);

    // Before first snapshot, generation > last_snapshot_generation(0) -> StaleSnapshot.
    assert_eq!(s.resolve_ref("@1").unwrap_err(), "StaleSnapshot");

    let snap0 = s.take_snapshot("full").unwrap();
    assert_eq!(snap0.scope, "full");
    assert_eq!(snap0.generation, s.generation());
    assert_eq!(snap0.refs.len(), 1);
    assert_eq!(snap0.refs[0].reference, "@1");
    assert_eq!(
        s.resolve_ref("@1").unwrap().href.as_deref(),
        Some("http://127.0.0.1:8080/two")
    );

    // Invalid scope fails without touching existing refs.
    assert_eq!(s.take_snapshot("weird").unwrap_err(), "InvalidScope");
    assert!(s.resolve_ref("@1").is_ok());

    let gen0 = s.generation();
    s.navigate("/two").unwrap();
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/two");
    assert!(s.generation() > gen0);
    assert_eq!(s.back_count(), 1);
    assert_eq!(s.resolve_ref("@1").unwrap_err(), "StaleSnapshot");

    s.navigate("http://127.0.0.1:8080/three").unwrap();
    assert_eq!(s.back_count(), 2);
    assert!(s.go_back().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/two");
    assert_eq!(s.forward_count(), 1);
    assert!(s.go_forward().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/three");
    assert!(
        !s.go_forward().unwrap(),
        "empty forward stack returns Ok(false)"
    );
    assert!(s.go_back().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/two");

    // Navigate from back state clears forward stack.
    let mut s2 = BrowserSession::with_fetcher(
        "hist-space2",
        800.0,
        Box::new(|u: &Url| -> Result<FetchResponse, String> {
            Ok(html_resp(u, 200, "OK", "<title>T</title><p>body</p>"))
        }),
        "http://127.0.0.1:8080/a",
    )
    .unwrap();
    s2.navigate("http://127.0.0.1:8080/b").unwrap();
    assert!(s2.go_back().unwrap());
    assert_eq!(s2.forward_count(), 1);
    s2.navigate("http://127.0.0.1:8080/c").unwrap();
    assert_eq!(s2.forward_count(), 0);
    assert_eq!(s2.back_count(), 1);

    // Reload bumps generation and stales refs without changing history lengths.
    s2.take_snapshot("full").ok(); // page has no links; refs empty is fine
    s2.navigate("http://127.0.0.1:8080/b").unwrap();
    let snap_b = s2.take_snapshot("viewport").unwrap();
    assert_eq!(snap_b.refs.len(), 0);
    let (g_before, b_before, f_before) = (s2.generation(), s2.back_count(), s2.forward_count());
    s2.reload().unwrap();
    assert!(s2.generation() > g_before);
    assert_eq!((s2.back_count(), s2.forward_count()), (b_before, f_before));

    // Empty URL is rejected atomically.
    let cur_url = s.current_url().to_string();
    let cur_gen = s.generation();
    assert_eq!(s.navigate("   ").unwrap_err(), "empty_url");
    assert_eq!(s.current_url(), cur_url);
    assert_eq!(s.generation(), cur_gen);

    // Space id validation and initial load failure propagation.
    assert_eq!(
        BrowserSession::new("", 800.0).err().as_deref(),
        Some("empty_space_id")
    );
    assert_eq!(
        BrowserSession::new("  \t", 800.0).err().as_deref(),
        Some("empty_space_id")
    );
    let fail_init = BrowserSession::with_fetcher(
        "fail-init",
        800.0,
        Box::new(|_u: &Url| -> Result<FetchResponse, String> { Err("initial_down".into()) }),
        "http://127.0.0.1:1/",
    );
    assert_eq!(fail_init.err(), Some("initial_down".to_string()));

    // Default fetcher session loads about:home and relative about navigation.
    let mut def_s = BrowserSession::new("default-space", 900.0).unwrap();
    assert_eq!(def_s.current_url(), "about:home");
    assert_eq!(def_s.back_count(), 0);
    assert_eq!(def_s.status(), 200);
    def_s.navigate("guide").unwrap();
    assert_eq!(def_s.current_url(), "about:guide");
    assert!(def_s.go_back().unwrap());
    assert_eq!(def_s.current_url(), "about:home");

    // Viewport size changes and scrolling do NOT change generation, and viewport snapshot filters.
    s.navigate("http://127.0.0.1:8080/scroll").unwrap();
    s.set_viewport_size(800.0, 200.0);
    assert!(
        s.layout().content_height > 200.0 + 600.0,
        "tall fixture content_height={}",
        s.layout().content_height
    );
    let g_noscroll = s.generation();
    let snap_top = s.take_snapshot("viewport").unwrap();
    let snap_full = s.take_snapshot("full").unwrap();
    assert_eq!(s.generation(), g_noscroll);
    assert!(
        snap_top.refs.len() < snap_full.refs.len(),
        "viewport scope filters offscreen links: {} vs {}",
        snap_top.refs.len(),
        snap_full.refs.len()
    );
    for (i, r) in snap_top.refs.iter().enumerate() {
        assert_eq!(r.reference, format!("@{}", i + 1));
    }

    s.scroll_by(-500.0);
    assert_eq!(s.scroll_y(), 0.0);
    s.scroll_by(300.0);
    assert!(
        (s.scroll_y() - 300.0).abs() < 1e-3,
        "scroll_by moves scroll_y: {}",
        s.scroll_y()
    );
    let first_top_href = snap_top.refs[0].href.clone();
    let snap_scrolled = s.take_snapshot("viewport").unwrap();
    assert_ne!(
        snap_scrolled.refs[0].href, first_top_href,
        "scrolled viewport snapshot shows newly visible links"
    );
    s.scroll_by(1e9);
    assert!(
        s.scroll_y() < s.layout().content_height,
        "scroll clamped to max_scroll"
    );
    let clamped = s.scroll_y();
    s.scroll_by(10.0);
    assert_eq!(s.scroll_y(), clamped, "already at max scroll");
    assert_eq!(
        s.generation(),
        g_noscroll,
        "scrolling never bumps document generation"
    );

    // set_viewport_width recomputes layout without network or generation change.
    let calls_before = calls.load(Ordering::SeqCst);
    s.set_viewport_width(120.0);
    assert_eq!(s.layout().viewport_width, 120.0);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        calls_before,
        "viewport resize is offline"
    );
    assert_eq!(s.generation(), g_noscroll);

    // Unused PageFetcher import check avoided by explicit trait object helper test below.
    let _boxed_trait: Box<dyn PageFetcher> = Box::new(|u: &Url| Ok(html_resp(u, 200, "OK", "ok")));
}

#[test]
fn red_p13_browser_activate_ref_navigates_real_href_and_stale_fencing() {
    let html_home = r##"<html><head><title>Activate Home</title></head><body>
<h1>Home</h1>
<a href="/target">Go Target</a>
<button>Plain Action</button>
<input type="text" value="typed">
<div style="display:none"><a href="/decoy">Decoy Hidden</a></div>
<div style="margin:1200px 0px 0px 0px"><a href="/far">Far Down Link</a></div>
</body></html>"##;
    let fetcher = move |u: &Url| -> Result<FetchResponse, String> {
        match u.path.as_str() {
            "/" => Ok(html_resp(u, 200, "OK", html_home)),
            "/target" => Ok(html_resp(u, 200, "OK", "<html><head><title>Target Page</title></head><body><h1>Target Page</h1><a href=\"/\">Back</a></body></html>")),
            "/far" => Ok(html_resp(u, 200, "OK", "<title>Far Page</title><p>Landed on far</p>")),
            "/decoy" => Ok(html_resp(u, 200, "OK", "<title>DECOY</title>")),
            other => Ok(html_resp(u, 200, "OK", &format!("<title>Other {other}</title>"))),
        }
    };
    let mut s = BrowserSession::with_fetcher(
        "act-space",
        800.0,
        Box::new(fetcher),
        "http://127.0.0.1:8080/",
    )
    .unwrap();

    let snap = s.take_snapshot("full").unwrap();
    assert!(
        snap.refs.iter().all(|r| r.label != "Decoy Hidden"
            && r.href.as_deref() != Some("http://127.0.0.1:8080/decoy")),
        "display:none decoy excluded from @N refs"
    );
    assert!(
        s.doc().links().iter().any(|(_, href, _)| href == "/decoy"),
        "decoy really exists in DOM (guard non-vacuity)"
    );

    let target_ref = snap
        .refs
        .iter()
        .find(|r| r.href.as_deref() == Some("http://127.0.0.1:8080/target"))
        .expect("target link ref")
        .clone();
    assert_eq!(target_ref.role, "link");
    assert_eq!(target_ref.rect.map(|r| r.w > 0.0), Some(true));

    let button_ref = snap
        .refs
        .iter()
        .find(|r| r.role == "button")
        .expect("button ref")
        .clone();
    assert_eq!(button_ref.href, None);
    let input_ref = snap
        .refs
        .iter()
        .find(|r| r.role == "input")
        .expect("input ref")
        .clone();
    assert_eq!(input_ref.href, None);

    // Non-link control activation returns label without navigating or bumping generation.
    let url_before = s.current_url().to_string();
    let gen_before = s.generation();
    assert_eq!(
        s.activate_ref(&button_ref.reference).unwrap(),
        "Plain Action"
    );
    assert_eq!(s.current_url(), url_before);
    assert_eq!(s.generation(), gen_before);
    assert_eq!(s.activate_ref(&input_ref.reference).unwrap(), "typed");

    // Real href navigation via @N.
    let ret_url = s.activate_ref(&target_ref.reference).unwrap();
    assert_eq!(ret_url, "http://127.0.0.1:8080/target");
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/target");
    assert_eq!(s.title(), "Target Page");
    assert!(s.generation() > gen_before);

    // Old refs staled; bogus refs invalid.
    assert_eq!(
        s.activate_ref(&target_ref.reference).unwrap_err(),
        "StaleSnapshot"
    );
    assert_eq!(
        s.resolve_ref(&target_ref.reference).unwrap_err(),
        "StaleSnapshot"
    );
    s.take_snapshot("full").unwrap();
    assert_eq!(s.activate_ref("@999").unwrap_err(), "InvalidLocator");
    assert_eq!(s.activate_ref("1").unwrap_err(), "InvalidLocator");
    assert_eq!(s.resolve_ref("@0").unwrap_err(), "InvalidLocator");
    assert_eq!(s.resolve_ref("").unwrap_err(), "InvalidLocator");

    // User actions (activate_at / activate_ref) still work while USER owns control.
    s.user_takeover().unwrap();
    assert!(s.owner_is_user());
    assert_eq!(s.activate_ref("@999").unwrap_err(), "InvalidLocator");
    let fresh = s.take_snapshot("full").unwrap();
    let back_ref = fresh
        .refs
        .iter()
        .find(|r| r.href.as_deref() == Some("http://127.0.0.1:8080/"))
        .expect("back link")
        .clone();
    s.activate_ref(&back_ref.reference).unwrap();
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/");
    s.user_release().unwrap();

    // Click via activate_at in viewport coordinates (accounts for scroll_y).
    s.set_viewport_size(800.0, 250.0);
    let far_rect = s
        .layout()
        .interactives
        .iter()
        .find(|r| r.label == "Far Down Link")
        .expect("far link laid out")
        .rect;
    let desired_scroll = (far_rect.y - 80.0).max(0.0);
    s.scroll_by(desired_scroll - s.scroll_y());
    assert!(
        s.scroll_y() > 0.0,
        "page scrolled to bring far link into view"
    );
    let cx = far_rect.x + far_rect.w * 0.5;
    let vy = far_rect.y + far_rect.h * 0.5 - s.scroll_y();
    assert!(vy >= 0.0, "viewport_y computed relative to scroll");
    assert!(s.activate_at(cx, vy).unwrap(), "click on link consumed");
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/far");

    // Clicking empty canvas area returns Ok(false).
    s.navigate("http://127.0.0.1:8080/").unwrap();
    // At top-left (1,1) our fixture has h1 "Home" (non-interactive) -> miss.
    assert!(!s.activate_at(1.0, 1.0).unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/");

    // Clicking a non-link button via activate_at consumes click without navigation.
    let btn_rect = s
        .layout()
        .interactives
        .iter()
        .find(|r| r.kind == InteractiveKind::Button)
        .unwrap()
        .rect;
    assert!(s
        .activate_at(
            btn_rect.x + btn_rect.w * 0.5,
            btn_rect.y + btn_rect.h * 0.5 - s.scroll_y()
        )
        .unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/");

    // about:styles built-in decoy check through real BrowserSession.
    let mut st = BrowserSession::new("styles-session", 700.0).unwrap();
    st.navigate("about:styles").unwrap();
    let st_snap = st.take_snapshot("full").unwrap();
    assert!(st_snap
        .refs
        .iter()
        .all(|r| !r.label.contains("Hidden Decoy")));
    assert!(
        st.interactive_count() >= 4,
        "showcase has links and form controls"
    );
}

#[test]
fn red_p13_browser_failed_fetch_keeps_page_and_user_control_blocks_agent_epoch() {
    let fail_paths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec!["/fail".to_string()]));
    let fail_clone = Arc::clone(&fail_paths);
    let fetches = Arc::new(AtomicUsize::new(0));
    let fetches_in = Arc::clone(&fetches);
    let fetcher = move |u: &Url| -> Result<FetchResponse, String> {
        fetches_in.fetch_add(1, Ordering::SeqCst);
        if fail_clone.lock().unwrap().iter().any(|p| p == &u.path) {
            return Err(format!("mock_tcp_reset:{}", u.path));
        }
        match u.path.as_str() {
            "/ok" => {
                let mut b = String::from("<html><head><title>OK Page</title></head><body><a href=\"/other\">Link Other</a>");
                for i in 0..60 {
                    b.push_str(&format!("<p>Paragraph {i} with enough words to make content tall and scrollable.</p>"));
                }
                b.push_str("</body></html>");
                Ok(html_resp(u, 200, "OK", &b))
            }
            "/other" => Ok(html_resp(u, 200, "OK", "<title>Other Page</title><a href=\"/ok\">Back OK</a>")),
            "/missing" => Ok(html_resp(u, 404, "Not Found", "<html><head><title>Missing</title></head><body><h1>Missing Body 404</h1></body></html>")),
            "/plain" => Ok(FetchResponse {
                final_url: u.to_url_string(),
                status: 200,
                reason: "OK".into(),
                headers: vec![("content-type".into(), "text/plain; charset=utf-8".into())],
                body: b"<b>literal</b> & <script>bad()</script>".to_vec(),
            }),
            _ => Ok(html_resp(u, 200, "OK", "<title>Fallback</title>")),
        }
    };

    let mut s = BrowserSession::with_fetcher(
        "fail-space",
        800.0,
        Box::new(fetcher),
        "http://127.0.0.1:9090/ok",
    )
    .unwrap();
    s.set_viewport_size(800.0, 300.0);
    s.scroll_by(120.0);
    let snap0 = s.take_snapshot("full").unwrap();
    assert!(!snap0.refs.is_empty());
    let ref1_node = s.resolve_ref("@1").unwrap().node_id;

    let snapshot_state = |s: &BrowserSession| {
        (
            s.current_url().to_string(),
            s.title().to_string(),
            s.status(),
            s.generation(),
            s.back_count(),
            s.forward_count(),
            s.scroll_y(),
            s.layout().paint_items.len(),
            s.interactive_count(),
        )
    };
    let st_before = snapshot_state(&s);

    // Failed navigation is 100% atomic: URL, title, status, gen, history, scroll, layout, refs untouched.
    let err = s.navigate("http://127.0.0.1:9090/fail").unwrap_err();
    assert!(
        err.contains("mock_tcp_reset"),
        "fetch error propagated verbatim: {err}"
    );
    assert_eq!(snapshot_state(&s), st_before);
    assert_eq!(
        s.resolve_ref("@1").unwrap().node_id,
        ref1_node,
        "old snapshot refs remain valid after failed fetch"
    );

    // Failed reload also preserves page and refs.
    fail_paths.lock().unwrap().push("/ok".to_string());
    assert!(s.reload().is_err());
    assert_eq!(snapshot_state(&s), st_before);
    assert_eq!(s.resolve_ref("@1").unwrap().node_id, ref1_node);
    fail_paths.lock().unwrap().retain(|p| p != "/ok");

    // Failed go_back is atomic on both stacks and current page.
    s.navigate("http://127.0.0.1:9090/other").unwrap();
    assert_eq!(s.back_count(), 1);
    fail_paths.lock().unwrap().push("/ok".to_string());
    assert!(s.go_back().is_err());
    assert_eq!(s.current_url(), "http://127.0.0.1:9090/other");
    assert_eq!(s.back_count(), 1);
    assert_eq!(s.forward_count(), 0);
    fail_paths.lock().unwrap().retain(|p| p != "/ok");
    assert!(s.go_back().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:9090/ok");

    // Unknown about: URLs fail BEFORE calling fetcher, with exact error string and zero state change.
    s.take_snapshot("full").unwrap();
    let f_before = fetches.load(Ordering::SeqCst);
    let st_before_about = snapshot_state(&s);
    assert_eq!(
        s.navigate("about:bogus-page").unwrap_err(),
        "unknown_about_page"
    );
    assert_eq!(snapshot_state(&s), st_before_about);
    assert_eq!(
        fetches.load(Ordering::SeqCst),
        f_before,
        "unknown about never invokes fetcher"
    );
    assert!(s.resolve_ref("@1").is_ok());

    // Built-in about:guide loads without invoking fetcher.
    s.navigate("about:guide").unwrap();
    assert_eq!(s.current_url(), "about:guide");
    assert_eq!(
        fetches.load(Ordering::SeqCst),
        f_before,
        "built-in about page never invokes fetcher"
    );

    // Non-200 HTTP status still renders body and exposes status.
    s.navigate("http://127.0.0.1:9090/missing").unwrap();
    assert_eq!(s.status(), 404);
    assert!(s.doc().to_outline_text(1000).contains("Missing Body 404"));
    assert!(
        s.status_line().contains("404"),
        "status_line surfaces non-200 status: {}",
        s.status_line()
    );
    assert!(s.status_line().contains("http://127.0.0.1:9090/missing"));

    // text/plain escaped, not parsed as HTML.
    s.navigate("http://127.0.0.1:9090/plain").unwrap();
    assert!(s.doc().elements_by_tag("b").is_empty());
    assert!(s.doc().elements_by_tag("script").is_empty());
    assert!(s
        .doc()
        .text_content(s.doc().body())
        .contains("<b>literal</b> & <script>bad()</script>"));

    // ---- Control ownership and epoch fencing ----
    s.navigate("http://127.0.0.1:9090/ok").unwrap();
    assert_eq!(s.epoch(), 1);
    assert!(!s.owner_is_user());
    assert_eq!(s.control_label(), "AGENT");

    assert_eq!(s.hand_off("  ").unwrap_err(), "InvalidPrecondition");
    assert_eq!(s.epoch(), 1);

    // Agent can drive with current epoch 1.
    let snap_a = s.agent_snapshot(1, "full").unwrap();
    let link_a = snap_a
        .refs
        .iter()
        .find(|r| r.href.is_some())
        .expect("link ref")
        .clone();
    assert!(s.agent_activate_ref(1, &link_a.reference).is_ok());
    assert_eq!(s.current_url(), "http://127.0.0.1:9090/other");
    assert_eq!(s.epoch(), 1);

    // Handoff to user bumps epoch to 2.
    let new_ep = s.hand_off("human review needed").unwrap();
    assert_eq!(new_ep, 2);
    assert_eq!(s.epoch(), 2);
    assert!(s.owner_is_user());
    assert_eq!(s.control_label(), "USER");

    let url_guard = s.current_url().to_string();
    let gen_guard = s.generation();
    assert_eq!(
        s.agent_navigate(1, "http://127.0.0.1:9090/ok").unwrap_err(),
        "StaleLease"
    );
    assert_eq!(s.agent_snapshot(1, "full").unwrap_err(), "StaleLease");
    assert_eq!(s.agent_activate_ref(1, "@1").unwrap_err(), "StaleLease");

    assert_eq!(
        s.agent_navigate(2, "http://127.0.0.1:9090/ok").unwrap_err(),
        "Unauthorized"
    );
    assert_eq!(s.agent_snapshot(2, "full").unwrap_err(), "Unauthorized");
    assert_eq!(s.agent_activate_ref(2, "@1").unwrap_err(), "Unauthorized");
    assert_eq!(s.current_url(), url_guard);
    assert_eq!(s.generation(), gen_guard);

    assert_eq!(s.hand_off("second handoff").unwrap_err(), "Unauthorized");
    assert_eq!(s.user_takeover().unwrap_err(), "Conflict");
    assert_eq!(s.epoch(), 2);

    // User methods still work during user ownership.
    s.take_snapshot("full").unwrap();
    s.navigate("http://127.0.0.1:9090/ok").unwrap();
    assert_eq!(s.current_url(), "http://127.0.0.1:9090/ok");
    assert_eq!(s.epoch(), 2);

    // Release back to agent with fresh epoch 3; epoch 2 remains stale.
    assert_eq!(s.user_release().unwrap(), 3);
    assert!(!s.owner_is_user());
    assert_eq!(s.control_label(), "AGENT");
    assert_eq!(
        s.agent_navigate(2, "http://127.0.0.1:9090/other")
            .unwrap_err(),
        "StaleLease"
    );
    assert_eq!(
        s.agent_navigate(1, "http://127.0.0.1:9090/other")
            .unwrap_err(),
        "StaleLease"
    );
    assert_eq!(s.user_release().unwrap_err(), "InvalidTransition");

    assert!(s.agent_navigate(3, "http://127.0.0.1:9090/other").is_ok());
    assert_eq!(s.epoch(), 3);

    // user_takeover from agent bumps epoch to 4 and fences 3.
    assert_eq!(s.user_takeover().unwrap(), 4);
    assert!(s.owner_is_user());
    assert_eq!(
        s.agent_navigate(3, "http://127.0.0.1:9090/ok").unwrap_err(),
        "StaleLease"
    );

    // engine_error_code exact mappings.
    assert_eq!(engine_error_code(&EngineError::StaleLease), "StaleLease");
    assert_eq!(
        engine_error_code(&EngineError::Unauthorized),
        "Unauthorized"
    );
    assert_eq!(engine_error_code(&EngineError::Conflict), "Conflict");
    assert_eq!(
        engine_error_code(&EngineError::InvalidTransition),
        "InvalidTransition"
    );
    assert_eq!(
        engine_error_code(&EngineError::StaleSnapshot),
        "StaleSnapshot"
    );
    assert_eq!(
        engine_error_code(&EngineError::InvalidLocator),
        "InvalidLocator"
    );
    assert_eq!(
        engine_error_code(&EngineError::InvalidPrecondition),
        "InvalidPrecondition"
    );
    assert_eq!(
        engine_error_code(&EngineError::ResourceExhausted),
        "ResourceExhausted"
    );
    let all = [
        EngineError::InvalidDag,
        EngineError::ResourceExhausted,
        EngineError::Unauthorized,
        EngineError::Conflict,
        EngineError::StaleSnapshot,
        EngineError::InvalidPrecondition,
        EngineError::InvalidLocator,
        EngineError::ActionabilityFailed,
        EngineError::UnsupportedFeature,
        EngineError::IdempotencyKeyReuse,
        EngineError::StaleLease,
        EngineError::EffectUncertain,
        EngineError::EventGap,
        EngineError::Expired,
        EngineError::InvalidTransition,
    ];
    let codes: std::collections::BTreeSet<&str> = all.iter().map(engine_error_code).collect();
    assert_eq!(
        codes.len(),
        all.len(),
        "all 15 EngineError variants map to distinct non-empty codes"
    );
}

#[test]
fn red_p13_browser_per_space_isolation_and_context_from_real_dom() {
    let long_label = format!("LinkStart{}EndMarker", "中".repeat(120));
    let alpha_pages: BTreeMap<&str, String> = BTreeMap::from([
        (
            "/dir/page.html",
            format!(
                "<html><head><title>Alpha Real Title</title></head><body><h1>Alpha Heading</h1><h2>Sub Section</h2><a href=\"other.html\">{long_label}</a><a href=\"other.html\">Relative Alpha Link</a><a href=\"/abs\">Root Alpha Link</a><button>Buy Now</button><input type=\"text\" placeholder=\"Search here\"><input type=\"password\" value=\"pw123\"><input type=\"checkbox\"></body></html>"
            ),
        ),
        (
            "/dir/other.html",
            "<title>Alpha Other</title><p>Alpha arrived on other page</p>".to_string(),
        ),
        (
            "/redirect-src",
            "<title>Landed</title><p>redirected</p>".to_string(),
        ),
        (
            "/abs",
            "<title>Abs Page</title><p>abs</p>".to_string(),
        ),
    ]);
    let alpha_urls_seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let alpha_seen_in = Arc::clone(&alpha_urls_seen);
    let alpha_fetch = move |u: &Url| -> Result<FetchResponse, String> {
        alpha_seen_in.lock().unwrap().push(u.to_url_string());
        if let Some(body) = alpha_pages.get(u.path.as_str()) {
            let mut resp = html_resp(u, 200, "OK", body);
            if u.path == "/redirect-src" {
                resp.final_url = "http://127.0.0.1:1111/landed-real".to_string();
            }
            Ok(resp)
        } else {
            Err(format!("alpha_404_no_route:{}", u.path))
        }
    };
    let beta_fetch = move |u: &Url| -> Result<FetchResponse, String> {
        if u.path == "/" {
            Ok(html_resp(u, 200, "OK", "<title>Beta Different Title</title><h1>Beta Heading</h1><a href=\"http://127.0.0.1:2222/beta-only\">Beta Only Link</a>"))
        } else {
            Ok(html_resp(
                u,
                200,
                "OK",
                "<title>Beta Sub</title><p>beta sub</p>",
            ))
        }
    };

    let mut alpha = BrowserSession::with_fetcher(
        "space-alpha",
        900.0,
        Box::new(alpha_fetch),
        "http://127.0.0.1:1111/dir/page.html",
    )
    .unwrap();
    let mut beta = BrowserSession::with_fetcher(
        "space-beta",
        900.0,
        Box::new(beta_fetch),
        "http://127.0.0.1:2222/",
    )
    .unwrap();

    assert_ne!(alpha.current_url(), beta.current_url());
    assert_eq!(alpha.title(), "Alpha Real Title");
    assert_eq!(beta.title(), "Beta Different Title");
    let beta_gen0 = beta.generation();
    let beta_url0 = beta.current_url().to_string();

    let alpha_snap = alpha.take_snapshot("full").unwrap();
    let beta_snap = beta.take_snapshot("full").unwrap();
    assert!(!beta_snap.refs.is_empty());
    assert_eq!(alpha_snap.scope, "full");
    assert!(alpha_snap.refs.len() >= 7);

    // Contiguous @1..@N numbering.
    for (i, r) in alpha_snap.refs.iter().enumerate() {
        assert_eq!(r.reference, format!("@{}", i + 1));
    }

    // Cross-space @1 resolution is isolated per session.
    let a1 = alpha.resolve_ref("@1").unwrap();
    let b1 = beta.resolve_ref("@1").unwrap();
    assert_ne!(a1.href, b1.href);
    assert_eq!(alpha.resolve_ref("@1").unwrap().node_id, a1.node_id);

    // Context derived from real DOM + layout + URL resolution.
    let rel_link = alpha_snap
        .refs
        .iter()
        .find(|r| r.label == "Relative Alpha Link")
        .expect("relative link label from DOM");
    assert_eq!(rel_link.role, "link");
    assert_eq!(
        rel_link.href.as_deref(),
        Some("http://127.0.0.1:1111/dir/other.html")
    );
    assert_eq!(alpha.doc().tag_name(rel_link.node_id), Some("a"));
    let matching_region = alpha
        .layout()
        .interactives
        .iter()
        .find(|ir| ir.node_id == rel_link.node_id)
        .expect("ref maps to layout interactive");
    assert_eq!(rel_link.rect, Some(matching_region.rect));

    let abs_link = alpha_snap
        .refs
        .iter()
        .find(|r| r.label == "Root Alpha Link")
        .unwrap();
    assert_eq!(abs_link.href.as_deref(), Some("http://127.0.0.1:1111/abs"));

    let buy = alpha_snap
        .refs
        .iter()
        .find(|r| r.label == "Buy Now")
        .unwrap();
    assert_eq!(buy.role, "button");
    assert_eq!(buy.href, None);
    assert_eq!(alpha.doc().tag_name(buy.node_id), Some("button"));

    let search = alpha_snap
        .refs
        .iter()
        .find(|r| r.label == "Search here")
        .unwrap();
    assert_eq!(search.role, "input");
    // P17-02: password inputs are masked as fixed ******** in snapshot labels.
    let pw = alpha_snap
        .refs
        .iter()
        .find(|r| r.label == "********")
        .unwrap();
    assert_eq!(pw.role, "input");
    let cb = alpha_snap
        .refs
        .iter()
        .find(|r| r.role == "other")
        .expect("checkbox maps to other role");
    assert_eq!(cb.role, "other");

    // Long CJK label truncated to <= 80 chars without char-boundary panic.
    let long_ref = alpha_snap
        .refs
        .iter()
        .find(|r| r.label.starts_with("LinkStart"))
        .expect("long label link");
    assert_eq!(long_ref.label.chars().count(), 80);
    assert!(long_ref.label.chars().all(|c| c != '\n' && c != '\r'));

    // Summary reflects real DOM and layout/session state.
    assert!(alpha_snap
        .text_summary
        .contains("URL: http://127.0.0.1:1111/dir/page.html"));
    assert!(alpha_snap.text_summary.contains("Title: Alpha Real Title"));
    assert!(alpha_snap.text_summary.contains("HTTP: 200"));
    assert!(alpha_snap.text_summary.contains("Scope: full"));
    assert!(alpha_snap
        .text_summary
        .contains(&format!("Generation: {}", alpha_snap.generation)));
    assert!(alpha_snap.text_summary.contains("Control: AGENT epoch 1"));
    assert!(alpha_snap.text_summary.contains("--- Page outline ---"));
    assert!(alpha_snap.text_summary.contains("Alpha Heading"));
    assert!(alpha_snap.text_summary.contains("Sub Section"));
    assert!(!alpha_snap.text_summary.contains("Beta Heading"));

    // Activating alpha ref navigates alpha to resolved real href; beta is completely untouched.
    alpha.activate_ref(&rel_link.reference).unwrap();
    assert_eq!(alpha.current_url(), "http://127.0.0.1:1111/dir/other.html");
    assert_eq!(alpha.title(), "Alpha Other");
    assert_eq!(alpha.back_count(), 1);
    assert_eq!(alpha.resolve_ref("@1").unwrap_err(), "StaleSnapshot");

    assert_eq!(beta.current_url(), beta_url0);
    assert_eq!(beta.generation(), beta_gen0);
    assert_eq!(beta.back_count(), 0);
    assert_eq!(
        beta.resolve_ref("@1").unwrap().label,
        b1.label,
        "beta refs unaffected by alpha navigation"
    );

    // Control ownership epochs are per-session too.
    alpha.user_takeover().unwrap();
    assert!(alpha.owner_is_user());
    assert_eq!(alpha.epoch(), 2);
    assert!(!beta.owner_is_user());
    assert_eq!(beta.epoch(), 1);
    assert!(beta.agent_snapshot(1, "full").is_ok());

    // Relative URL in navigate input resolved against current page dir.
    alpha.user_release().unwrap();
    alpha.navigate("../abs").unwrap(); // normalizes /dir/../abs -> /abs
    assert_eq!(alpha.current_url(), "http://127.0.0.1:1111/abs");

    // fetcher final_url (redirect landing URL) reflected in session URL.
    alpha
        .navigate("http://127.0.0.1:1111/redirect-src")
        .unwrap();
    assert_eq!(alpha.current_url(), "http://127.0.0.1:1111/landed-real");
    assert_eq!(alpha.url().path, "/landed-real");

    // Two default sessions over PageRegistry keep distinct generations/refs/history.
    let mut d1 = BrowserSession::new("space-d1", 800.0).unwrap();
    let mut d2 = BrowserSession::new("space-d2", 800.0).unwrap();
    d1.take_snapshot("full").unwrap();
    let d2_snap = d2.take_snapshot("full").unwrap();
    d1.navigate("about:guide").unwrap();
    assert_eq!(d1.current_url(), "about:guide");
    assert_eq!(d2.current_url(), "about:home");
    assert_eq!(d2.back_count(), 0);
    assert_eq!(
        d2.resolve_ref("@1").unwrap().reference,
        d2_snap.refs[0].reference
    );
}
