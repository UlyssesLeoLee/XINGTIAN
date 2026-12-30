//! P14-01 regressions: Chrome-like basic browsing primitives on `BrowserSession`.
//!
//! Bounded pure-std HTML/CSS subset primitives only — NOT Chromium compatibility
//! or security acceptance. Offline tests use in-memory `PageFetcher` closures or
//! built-in `about:` pages; no public network is touched.

use aiweb_core::browser::{BrowserSession, FindMatch, MAX_FIND_MATCHES, ZOOM_STEPS};
use aiweb_core::http_client::FetchResponse;
use aiweb_core::layout::{PaintItem, Rect};
use aiweb_core::url::Url;

fn html_resp(u: &Url, body: &str) -> FetchResponse {
    FetchResponse {
        final_url: u.to_url_string(),
        status: 200,
        reason: "OK".to_string(),
        headers: vec![(
            "content-type".to_string(),
            "text/html; charset=utf-8".to_string(),
        )],
        body: body.as_bytes().to_vec(),
    }
}

fn fixture_session(space: &str, initial_url: &str) -> BrowserSession {
    BrowserSession::with_fetcher(
        space,
        800.0,
        Box::new(|u: &Url| -> Result<FetchResponse, String> {
            let body = match u.path.as_str() {
                "/" | "/a" => {
                    "<html><head><title>Alpha</title></head><body><h1>Alpha Page</h1><a href=\"/b\">Go B</a><p>Alpha body text</p></body></html>".to_string()
                }
                "/b" => {
                    "<html><head><title>Beta</title></head><body><h1>Beta Page</h1><a href=\"/a\">Go A</a><p>Beta body text</p></body></html>".to_string()
                }
                "/c" => {
                    "<html><head><title>Gamma</title></head><body><h1>Gamma Page</h1></body></html>".to_string()
                }
                _ => format!("<title>Other {}</title><p>other</p>", u.path),
            };
            Ok(html_resp(u, &body))
        }),
        initial_url,
    )
    .unwrap()
}

fn assert_rect_near(actual: Rect, expected: Rect, tol: f32) {
    for (a, e) in [
        (actual.x, expected.x),
        (actual.y, expected.y),
        (actual.w, expected.w),
        (actual.h, expected.h),
    ] {
        assert!(
            (a - e).abs() <= tol,
            "rect mismatch: got {actual:?}, expected ~{expected:?} (tol {tol})"
        );
    }
}

#[test]
fn history_flags_track_navigate_back_forward_and_reload() {
    let mut s = fixture_session("hist-flags", "http://127.0.0.1:8080/a");
    assert!(!s.can_go_back());
    assert!(!s.can_go_forward());

    s.navigate("/b").unwrap();
    assert!(s.can_go_back());
    assert!(!s.can_go_forward());
    assert_eq!(s.back_count(), 1);
    assert_eq!(s.forward_count(), 0);

    s.navigate("/c").unwrap();
    assert!(s.can_go_back());
    assert!(!s.can_go_forward());

    assert!(s.go_back().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/b");
    assert!(s.can_go_back());
    assert!(s.can_go_forward());

    // Reload must not clobber forward stack or back stack, and flags are pure reads.
    let (g0, b0, f0) = (s.generation(), s.back_count(), s.forward_count());
    s.reload().unwrap();
    assert_eq!(s.generation(), g0 + 1);
    assert_eq!((s.back_count(), s.forward_count()), (b0, f0));
    assert!(s.can_go_back());
    assert!(s.can_go_forward());

    // Repeated flag checks do not mutate stacks.
    for _ in 0..5 {
        assert!(s.can_go_back());
        assert!(s.can_go_forward());
    }
    assert_eq!((s.back_count(), s.forward_count()), (b0, f0));

    assert!(s.go_forward().unwrap());
    assert!(s.can_go_back());
    assert!(!s.can_go_forward());
    assert!(!s.go_forward().unwrap());
    assert!(s.go_back().unwrap());
    assert!(s.go_back().unwrap());
    assert!(!s.can_go_back());
    assert!(s.can_go_forward());
}

#[test]
fn set_zoom_scales_layout_geometry_and_fonts_and_sanitizes_inputs() {
    let mut s = BrowserSession::with_fetcher(
        "zoom-geom",
        800.0,
        Box::new(|u: &Url| {
            Ok(html_resp(
                u,
                "<html><head><title>Z</title></head><body><div id=\"fixed\" style=\"width: 300px; background-color:#ff0000; border: 4px solid #000000; font-size: 20px\"><span style=\"font-size: 20px\">Hi</span></div><a href=\"/next\">Next Link</a></body></html>",
            ))
        }),
        "http://127.0.0.1:9000/start",
    )
    .unwrap();

    assert_eq!(s.zoom(), 1.0);
    let base = s.layout().clone();
    let gen0 = s.generation();

    let z2 = s.set_zoom(2.0);
    assert_eq!(z2, 2.0);
    assert_eq!(s.zoom(), 2.0);
    let scaled = s.layout();
    // viewport_width is laid out at (vw / zoom) and scaled back to screen pixels (vw).
    assert!((scaled.viewport_width - 800.0).abs() < 1e-3);
    assert!((scaled.content_height - base.content_height * 2.0).abs() < 1e-2);
    assert_eq!(s.generation(), gen0, "zoom must not bump generation");
    assert_eq!(s.back_count(), 0);

    // Fixed-width box geometry and border/font sizes scale by exactly 2x.
    let find_box = |l: &aiweb_core::layout::LayoutResult| {
        l.paint_items
            .iter()
            .find_map(|it| match it {
                PaintItem::Box {
                    rect,
                    border_width,
                    background: Some((255, 0, 0)),
                    ..
                } if *border_width > 0.0 => Some((*rect, *border_width)),
                _ => None,
            })
            .expect("styled red box")
    };
    let (b1, bw1) = find_box(&base);
    let (b2, bw2) = find_box(scaled);
    assert!((b2.w - b1.w * 2.0).abs() < 1e-2, "{b2:?} vs {b1:?}");
    assert!((b2.x - b1.x * 2.0).abs() < 1e-2);
    assert!((bw2 - bw1 * 2.0).abs() < 1e-3);

    let fs1: Vec<f32> = base
        .paint_items
        .iter()
        .filter_map(|it| match it {
            PaintItem::Text(r) if r.text.contains("Hi") => Some(r.font_size),
            _ => None,
        })
        .collect();
    let fs2: Vec<f32> = scaled
        .paint_items
        .iter()
        .filter_map(|it| match it {
            PaintItem::Text(r) if r.text.contains("Hi") => Some(r.font_size),
            _ => None,
        })
        .collect();
    assert!(!fs1.is_empty() && fs1.len() == fs2.len());
    for (a, b) in fs1.iter().zip(fs2.iter()) {
        assert!((b - a * 2.0).abs() < 1e-3, "font scaled: {b} vs {a}");
    }

    // Interactives and node_rects scale too.
    for (r1, r2) in base.interactives.iter().zip(scaled.interactives.iter()) {
        assert_rect_near(
            r2.rect,
            aiweb_core::layout::Rect {
                x: r1.rect.x * 2.0,
                y: r1.rect.y * 2.0,
                w: r1.rect.w * 2.0,
                h: r1.rect.h * 2.0,
            },
            1e-2,
        );
    }
    assert_eq!(base.node_rects.len(), scaled.node_rects.len());
    for ((id1, r1), (id2, r2)) in base.node_rects.iter().zip(scaled.node_rects.iter()) {
        assert_eq!(id1, id2);
        assert!(r2.w.is_finite() && r2.h.is_finite() && r2.w >= 0.0);
        let _ = r1;
    }
    // Fixed-width div node rect scales 2x (fluid root/body boxes stay viewport-wide).
    let fixed_id = s.doc().find_by_id("fixed").unwrap();
    let find_node = |l: &aiweb_core::layout::LayoutResult| {
        l.node_rects
            .iter()
            .find(|(id, _)| *id == fixed_id)
            .map(|(_, r)| *r)
            .unwrap()
    };
    let nr1 = find_node(&base);
    let nr2 = find_node(scaled);
    assert_rect_near(
        nr2,
        aiweb_core::layout::Rect {
            x: nr1.x * 2.0,
            y: nr1.y * 2.0,
            w: nr1.w * 2.0,
            h: nr1.h * 2.0,
        },
        1e-2,
    );

    // Sanitization of NaN, infinities and out-of-range values.
    assert_eq!(s.set_zoom(f32::NAN), 1.0);
    assert_eq!(s.set_zoom(f32::INFINITY), 1.0);
    assert_eq!(s.set_zoom(f32::NEG_INFINITY), 1.0);
    assert_eq!(s.set_zoom(0.05), 0.25);
    assert_eq!(s.set_zoom(99.0), 5.0);
    assert_eq!(s.set_zoom(-2.0), 0.25);
    assert_eq!(s.set_zoom(1.0), 1.0);
}

#[test]
fn zoom_survives_navigation_reload_history_and_viewport_resize() {
    let mut s = fixture_session("zoom-persist", "http://127.0.0.1:8080/a");
    s.set_zoom(1.5);
    assert_eq!(s.zoom(), 1.5);

    s.navigate("/b").unwrap();
    assert_eq!(s.zoom(), 1.5);
    assert!((s.layout().viewport_width - 800.0).abs() < 1e-3);

    s.reload().unwrap();
    assert_eq!(s.zoom(), 1.5);

    assert!(s.go_back().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/a");
    assert_eq!(s.zoom(), 1.5);

    assert!(s.go_forward().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/b");
    assert_eq!(s.zoom(), 1.5);

    s.set_viewport_size(1200.0, 700.0);
    assert_eq!(s.zoom(), 1.5);
    assert!((s.layout().viewport_width - 1200.0).abs() < 1e-3);

    s.set_viewport_width(1000.0);
    assert_eq!(s.zoom(), 1.5);
    assert!((s.layout().viewport_width - 1000.0).abs() < 1e-3);

    // Generated pages also preserve current zoom.
    s.load_generated_html("about:custom", "<title>Custom</title><p>Hi</p>")
        .unwrap();
    assert_eq!(s.zoom(), 1.5);
    s.navigate_generated_html("about:custom2", "<title>Custom2</title><p>Yo</p>")
        .unwrap();
    assert_eq!(s.zoom(), 1.5);
}

#[test]
fn zoom_steps_walk_presets_and_clamp_at_min_and_max() {
    let mut s = BrowserSession::new("zoom-steps", 800.0).unwrap();
    assert_eq!(s.zoom(), 1.0);

    assert_eq!(s.zoom_in(), 1.1);
    assert_eq!(s.zoom_in(), 1.25);
    assert_eq!(s.zoom_out(), 1.1);
    assert_eq!(s.zoom_out(), 1.0);

    // Walk all the way to top preset and verify repeated zoom_in stays at 5.0.
    let mut last = s.zoom();
    for _ in 0..64 {
        let z = s.zoom_in();
        assert!(z >= last);
        last = z;
    }
    assert_eq!(last, 5.0);
    assert_eq!(s.zoom_in(), 5.0);
    assert_eq!(*ZOOM_STEPS.last().unwrap(), 5.0);

    // Walk all the way down to min preset and verify repeated zoom_out stays at 0.25.
    for _ in 0..64 {
        last = s.zoom_out();
    }
    assert_eq!(last, 0.25);
    assert_eq!(s.zoom_out(), 0.25);
    assert_eq!(ZOOM_STEPS[0], 0.25);

    assert_eq!(s.reset_zoom(), 1.0);
    assert_eq!(s.zoom(), 1.0);

    // Works on about:blank too.
    s.navigate("about:blank").unwrap();
    assert_eq!(s.reset_zoom(), 1.0);
    s.zoom_in();
    assert_ne!(s.zoom(), 1.0);
    assert_eq!(s.reset_zoom(), 1.0);
}

#[test]
fn set_zoom_clamps_scroll_and_scroll_to_y_is_bounded() {
    let mut html = String::from("<html><body>");
    for i in 0..60 {
        html.push_str(&format!("<p>Scrollable row {i}</p>"));
    }
    html.push_str("</body></html>");
    let mut s = BrowserSession::with_fetcher(
        "zoom-scroll",
        800.0,
        Box::new(move |u: &Url| Ok(html_resp(u, &html))),
        "http://127.0.0.1:8080/tall",
    )
    .unwrap();
    const VH: f32 = 300.0;
    s.set_viewport_size(800.0, VH);
    s.scroll_to_y(100000.0);
    let max1 = s.layout().content_height - VH;
    assert!((s.scroll_y() - max1).abs() < 1e-3, "clamped to max scroll");

    s.scroll_to_y(-50.0);
    assert_eq!(s.scroll_y(), 0.0);
    s.scroll_to_y(200.0);
    assert_eq!(s.scroll_y(), 200.0);
    s.scroll_to_y(f32::NAN);
    assert_eq!(s.scroll_y(), 200.0, "NaN target leaves scroll unchanged");
    s.scroll_to_y(f32::INFINITY);
    assert_eq!(s.scroll_y(), 200.0);

    // Shrinking zoom shrinks content height -> scroll_y clamped without gen/history change.
    s.scroll_to_y(1e6);
    let high_scroll = s.scroll_y();
    assert!(high_scroll > 0.0);
    let gen0 = s.generation();
    let b0 = s.back_count();
    s.set_zoom(0.25);
    let max_after = (s.layout().content_height - VH).max(0.0);
    assert!(s.scroll_y() <= max_after + 1e-3);
    assert!(s.scroll_y() >= 0.0);
    assert_eq!(s.generation(), gen0);
    assert_eq!(s.back_count(), b0);
}

#[test]
fn link_at_resolves_links_and_skips_controls_text_and_empty_area() {
    let html = r##"<html><body style="margin:0">
<div style="height:30px">Plain text paragraph</div>
<a href="../rel/target?x=1">Relative Link Here</a>
<div style="margin-top:20px"><button type="button">Click Button</button></div>
<div style="margin-top:20px"><input type="text" value="input value"></div>
<div style="margin-top:900px"><a href="/far">Far Link</a></div>
</body></html>"##;
    let mut s = BrowserSession::with_fetcher(
        "link-at",
        800.0,
        Box::new(move |u: &Url| {
            if u.path == "/dir/page.html" {
                Ok(html_resp(u, html))
            } else {
                Ok(html_resp(u, "<title>Target</title><p>arrived</p>"))
            }
        }),
        "http://127.0.0.1:8080/dir/page.html",
    )
    .unwrap();
    s.set_viewport_size(800.0, 300.0);

    for &z in &[1.0, 1.5, 2.0] {
        s.set_zoom(z);
        let link_region = s
            .layout()
            .interactives
            .iter()
            .find(|r| r.label.contains("Relative Link Here"))
            .unwrap()
            .rect;
        let lx = link_region.x + link_region.w * 0.5;
        let ly = link_region.y + link_region.h * 0.5;
        let href = s.link_at(lx, ly - s.scroll_y());
        assert_eq!(
            href.as_deref(),
            Some("http://127.0.0.1:8080/rel/target?x=1"),
            "zoom {z} resolves link href"
        );

        let btn = s
            .layout()
            .interactives
            .iter()
            .find(|r| r.label == "Click Button")
            .unwrap()
            .rect;
        assert_eq!(
            s.link_at(btn.x + btn.w * 0.5, btn.y + btn.h * 0.5 - s.scroll_y()),
            None,
            "button returns None at zoom {z}"
        );

        let input = s
            .layout()
            .interactives
            .iter()
            .find(|r| r.label == "input value")
            .unwrap()
            .rect;
        assert_eq!(
            s.link_at(
                input.x + input.w * 0.5,
                input.y + input.h * 0.5 - s.scroll_y()
            ),
            None
        );

        // Far bottom-right of layout is empty space (no interactives there).
        let page_empty_y = s.layout().content_height - 5.0;
        if !s
            .layout()
            .interactives
            .iter()
            .any(|r| r.rect.contains(790.0, page_empty_y))
        {
            assert_eq!(s.link_at(790.0, page_empty_y - s.scroll_y()), None);
        }
        assert_eq!(s.link_at(-10.0, -10.0), None);
    }

    // Non-mutating check + consistency with activate_at when scrolled.
    s.set_zoom(1.5);
    let far = s
        .layout()
        .interactives
        .iter()
        .find(|r| r.label == "Far Link")
        .unwrap()
        .rect;
    let target_scroll = far.y - 50.0;
    s.scroll_to_y(target_scroll);
    let (u0, g0, b0) = (s.current_url().to_string(), s.generation(), s.back_count());
    let fx = far.x + far.w * 0.5;
    let fvy = far.y + far.h * 0.5 - s.scroll_y();
    let predicted = s.link_at(fx, fvy);
    assert_eq!(predicted.as_deref(), Some("http://127.0.0.1:8080/far"));
    assert_eq!(s.current_url(), u0);
    assert_eq!(s.generation(), g0);
    assert_eq!(s.back_count(), b0);

    assert!(s.activate_at(fx, fvy).unwrap());
    assert_eq!(s.current_url(), predicted.unwrap());
}

#[test]
fn find_in_page_is_case_insensitive_ordered_and_read_only() {
    let html = "<html><body><p>Rust and rust and RUST</p><p>Another RUSTy line with rust</p></body></html>";
    let mut s = BrowserSession::with_fetcher(
        "find-basic",
        800.0,
        Box::new(move |u: &Url| Ok(html_resp(u, html))),
        "http://127.0.0.1:8080/find",
    )
    .unwrap();
    s.set_viewport_size(800.0, 200.0);
    s.scroll_by(10.0);
    s.set_zoom(1.25);
    let (g0, sc0, u0) = (s.generation(), s.scroll_y(), s.current_url().to_string());
    let layout0 = s.layout().paint_items.clone();

    let matches = s.find_in_page("  rUsT  ");
    let texts: Vec<&str> = matches.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(
        texts,
        vec!["Rust", "rust", "RUST", "RUST", "rust"],
        "substring rust matches in paint order: {matches:?}"
    );

    // Ordered by paint position: non-decreasing y, increasing x within same line.
    assert!(matches[0].rect.y <= matches[1].rect.y + 1e-3);
    if (matches[0].rect.y - matches[1].rect.y).abs() < 1e-3 {
        assert!(matches[0].rect.x + matches[0].rect.w <= matches[1].rect.x + 1e-2);
    }
    for m in &matches {
        assert!(m.rect.w >= 4.0);
        assert!(m.rect.h > 0.0);
        assert!(m.rect.x >= 0.0);
        // Sub-rect contained within some text run rect on its line.
        let contained = s.layout().paint_items.iter().any(|it| match it {
            PaintItem::Text(r) => {
                m.rect.x >= r.rect.x - 0.5
                    && m.rect.x + m.rect.w <= r.rect.x + r.rect.w + 1.0
                    && (m.rect.y - r.rect.y).abs() < 0.5
                    && (m.rect.h - r.rect.h).abs() < 1e-3
            }
            PaintItem::Box { .. } => false,
        });
        assert!(contained, "match rect inside run rect: {m:?}");
    }

    // Read-only: layout, scroll and generation unchanged.
    assert_eq!(s.generation(), g0);
    assert_eq!(s.scroll_y(), sc0);
    assert_eq!(s.current_url(), u0);
    assert_eq!(s.layout().paint_items, layout0);

    assert!(s.find_in_page("").is_empty());
    assert!(s.find_in_page("   \t\n ").is_empty());
    assert!(s.find_in_page("no-such-token-xyz").is_empty());

    // Display:none text must NOT be searchable.
    let s_hidden = BrowserSession::with_fetcher(
        "find-hidden",
        800.0,
        Box::new(|u: &Url| {
            Ok(html_resp(
                u,
                "<p>VisibleToken</p><div style=\"display:none\">HiddenSecretToken</div>",
            ))
        }),
        "http://127.0.0.1:8080/h",
    )
    .unwrap();
    assert_eq!(s_hidden.find_in_page("VisibleToken").len(), 1);
    assert!(s_hidden.find_in_page("HiddenSecretToken").is_empty());
}

#[test]
fn find_in_page_handles_cjk_and_expanding_lowercase_characters_safely() {
    let html = "<html><body><p>中文测试中文测试</p><p>İstanbul ßETA ßeta 中文</p></body></html>";
    let mut s = BrowserSession::with_fetcher(
        "find-utf8",
        800.0,
        Box::new(move |u: &Url| Ok(html_resp(u, html))),
        "http://127.0.0.1:8080/utf8",
    )
    .unwrap();

    let zh = s.find_in_page("中文");
    assert_eq!(zh.len(), 3, "three CJK occurrences across two runs: {zh:?}");
    assert!(zh.iter().all(|m| m.text == "中文" && m.rect.w >= 4.0));
    assert_ne!(
        zh[0].rect.x, zh[1].rect.x,
        "two CJK matches in same run separated"
    );
    assert!(zh[0].rect.x + zh[0].rect.w <= zh[1].rect.x + 1e-2);

    // 'ß' lowercases to 'ß' (1 char); mixed case ASCII/CJK query is safe and non-panicking.
    let beta = s.find_in_page("ßETA");
    assert_eq!(beta.len(), 2, "case-insensitive ßeta matches: {beta:?}");
    assert_eq!(beta[0].text, "ßETA");
    assert_eq!(beta[1].text, "ßeta");

    // 'İ' lowercases to two chars ('i' + combining dot); matching logic must not slice by wrong byte idx.
    let dotted = s.find_in_page("İ");
    assert_eq!(dotted.len(), 1);
    assert_eq!(dotted[0].text, "İ");

    // Emoji and multi-codepoint query roundtrip without boundary panic.
    let emoji_html = "<p>🚀火箭🚀发射🚀</p>";
    s.load_generated_html("about:emoji", emoji_html).unwrap();
    let m = s.find_in_page("🚀火");
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].text, "🚀火");

    // Zoom-scaled find rects track scaled text runs.
    s.load_generated_html(
        "about:zh",
        "<p style=\"font-size:20px\">中文测试中文测试</p>",
    )
    .unwrap();
    s.set_zoom(2.0);
    let zh2 = s.find_in_page("中文");
    assert_eq!(zh2.len(), 2);
    assert!(zh2.iter().all(|m| m.rect.h > 20.0 && m.rect.w >= 4.0));
}

#[test]
fn find_in_page_respects_max_matches_cap_and_scroll_to_y_can_jump() {
    let body = format!("<html><body><p>{}</p></body></html>", "needle ".repeat(650));
    let mut s = BrowserSession::with_fetcher(
        "find-cap",
        800.0,
        Box::new(move |u: &Url| Ok(html_resp(u, &body))),
        "http://127.0.0.1:8080/many",
    )
    .unwrap();
    s.set_viewport_size(800.0, 200.0);
    let found: Vec<FindMatch> = s.find_in_page("NEEDLE");
    assert_eq!(found.len(), MAX_FIND_MATCHES);
    assert!(s.scroll_y() >= 0.0, "find_in_page does not scroll");

    // Jump to last returned match and verify link-free hit_test consistency not needed;
    // find rect coordinates are page-space (not scroll-adjusted).
    let last_y = found[found.len() - 1].rect.y;
    s.scroll_to_y(last_y);
    assert!(
        (s.scroll_y() - last_y).abs() < 1.0
            || (last_y - (s.layout().content_height - 200.0)).abs() < 1.0
    );
}

#[test]
fn load_generated_html_requires_about_scheme_and_does_not_touch_history() {
    let mut s = fixture_session("gen-inplace", "http://127.0.0.1:8080/a");
    s.navigate("/b").unwrap();
    s.go_back().unwrap(); // back=0, forward=1
    s.navigate("/b").unwrap(); // back=1, forward=0
    s.go_back().unwrap(); // back=0, forward=1 at /a
    s.navigate("/b").unwrap();
    s.navigate("/a").unwrap(); // back=2, forward=0 at /a
    s.go_back().unwrap(); // back=1, forward=1 at /b
    s.set_viewport_size(800.0, 120.0);
    s.scroll_by(50.0);

    let snap = s.take_snapshot("full").unwrap();
    assert!(!snap.refs.is_empty());

    let url0 = s.current_url().to_string();
    let title0 = s.title().to_string();
    let gen0 = s.generation();
    let (b0, f0) = (s.back_count(), s.forward_count());
    let sc0 = s.scroll_y();

    // Rejects non-about URLs atomically with exact error string.
    assert_eq!(
        s.load_generated_html("http://evil.test/page", "<title>Evil</title>")
            .unwrap_err(),
        "generated_page_requires_about_url"
    );
    assert_eq!(
        s.load_generated_html("https://evil.test", "<p>no</p>")
            .unwrap_err(),
        "generated_page_requires_about_url"
    );
    assert_eq!(s.current_url(), url0);
    assert_eq!(s.title(), title0);
    assert_eq!(s.generation(), gen0);
    assert_eq!((s.back_count(), s.forward_count()), (b0, f0));
    assert_eq!(s.scroll_y(), sc0);

    // In-place about: refresh keeps history lengths and forward stack intact.
    s.load_generated_html(
        "about:history",
        "<html><head><title>History View</title></head><body><p>Entries listed here</p><a href=\"http://127.0.0.1:8080/c\">Item C</a></body></html>",
    )
    .unwrap();
    assert_eq!(s.current_url(), "about:history");
    assert_eq!(s.url().scheme, "about");
    assert_eq!(s.title(), "History View");
    assert_eq!(s.status(), 200);
    assert!(s.generation() > gen0);
    assert_eq!(s.back_count(), b0, "back stack untouched by in-place load");
    assert_eq!(
        s.forward_count(),
        f0,
        "forward stack untouched by in-place load"
    );
    assert_eq!(s.scroll_y(), 0.0, "scroll reset to top");
    assert_eq!(s.resolve_ref("@1").unwrap_err(), "StaleSnapshot");

    // Title fallback uses display URL when <title> absent.
    s.load_generated_html("about:notitle", "<p>body only</p>")
        .unwrap();
    assert_eq!(s.title(), "about:notitle");
}

#[test]
fn navigate_generated_html_pushes_history_and_clears_forward_stack() {
    let mut s = fixture_session("gen-nav", "http://127.0.0.1:8080/a");
    s.navigate("/b").unwrap();
    s.go_back().unwrap(); // at /a, back=0, forward=1
    assert!(s.can_go_forward());

    s.navigate_generated_html("about:bookmarks", "<title>Bookmarks</title><p>Saved</p>")
        .unwrap();
    assert_eq!(s.current_url(), "about:bookmarks");
    assert_eq!(s.title(), "Bookmarks");
    assert_eq!(s.status(), 200);
    assert_eq!(s.back_count(), 1);
    assert_eq!(s.forward_count(), 0, "forward stack cleared");
    assert!(s.can_go_back());
    assert!(!s.can_go_forward());

    assert!(s.go_back().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/a");
    assert!(s.can_go_forward());

    // Failed navigate_generated_html is atomic: no history mutation.
    let (u0, g0, b0, f0) = (
        s.current_url().to_string(),
        s.generation(),
        s.back_count(),
        s.forward_count(),
    );
    assert_eq!(
        s.navigate_generated_html("http://127.0.0.1:8080/nope", "<p>x</p>")
            .unwrap_err(),
        "generated_page_requires_about_url"
    );
    assert_eq!(
        (
            s.current_url(),
            s.generation(),
            s.back_count(),
            s.forward_count()
        ),
        (u0.as_str(), g0, b0, f0)
    );

    // Forward stack count survives failed attempt unchanged.
    assert_eq!(s.forward_count(), f0);

    // Rebuild a forward entry with a normal URL and confirm a real generated navigation clears it.
    s.navigate("/b").unwrap();
    s.go_back().unwrap();
    assert!(s.can_go_forward());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/a");
    s.navigate_generated_html("about:history", "<p>H</p>")
        .unwrap();
    assert!(!s.can_go_forward());
    assert_eq!(s.back_count(), 1);
    assert!(s.go_back().unwrap());
    assert_eq!(s.current_url(), "http://127.0.0.1:8080/a");
}

#[test]
fn https_and_public_http_refused_pre_socket_and_about_home_counts_stable() {
    let mut s = BrowserSession::new("policy-guard", 800.0).unwrap();
    let home_links = s.link_count();
    assert_eq!(home_links, 6, "about:home link count unchanged");
    assert!(home_links >= 5);

    // Zoom does not change interactive/link counts on builtin pages.
    s.set_zoom(2.0);
    assert_eq!(s.link_count(), home_links);
    s.set_zoom(0.5);
    assert_eq!(s.link_count(), home_links);
    s.reset_zoom();

    let (u0, g0, b0) = (s.current_url().to_string(), s.generation(), s.back_count());
    let err_https = s.navigate("https://example.com/").unwrap_err();
    assert_eq!(err_https, "https_tls_unsupported_pure_std");
    let err_pub = s.navigate("http://example.com/").unwrap_err();
    assert!(
        err_pub.starts_with("egress_blocked_public_internet_disabled"),
        "public egress refused: {err_pub}"
    );
    assert_eq!(s.current_url(), u0);
    assert_eq!(s.generation(), g0);
    assert_eq!(s.back_count(), b0);
}
