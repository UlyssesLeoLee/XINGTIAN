#![allow(dead_code)]
//! 全窗口卡通渲染器独立回归测试（直接编译 `src/toon_chrome.rs`，不依赖 Win32 / main.rs）。

#[path = "../src/toon_chrome.rs"]
mod toon_chrome;

use std::collections::BTreeSet;
use toon_chrome::*;

fn overlaps(a: RectI, b: RectI) -> bool {
    let w = a.right().min(b.right()) - a.x.max(b.x);
    let h = a.bottom().min(b.bottom()) - a.y.max(b.y);
    a.w > 0 && a.h > 0 && b.w > 0 && b.h > 0 && w > 0 && h > 0
}

fn in_bounds(r: RectI, w: i32, h: i32) -> bool {
    r.w >= 0 && r.h >= 0 && r.x >= 0 && r.y >= 0 && r.right() <= w && r.bottom() <= h
}

fn center(r: RectI) -> (i32, i32) {
    (r.x + r.w / 2, r.y + r.h / 2)
}

fn find_region(overlay: &ChromeOverlay, pred: impl Fn(&ChromeAction) -> bool) -> RectI {
    overlay
        .hot_regions
        .iter()
        .find(|r| pred(&r.action))
        .unwrap_or_else(|| panic!("missing hot region"))
        .rect
}

fn rich_view() -> ChromeViewState {
    ChromeViewState {
        window_title: "XINGTIAN 3D Browser - Cartoon".to_string(),
        page_title: "Guide".to_string(),
        tabs: (0..5)
            .map(|i| TabChip {
                title: format!("Tab {i} - XINGTIAN Page Title"),
                active: i == 1,
            })
            .collect(),
        active_tab: 1,
        spaces: vec![
            SpaceChip {
                label: "S1 alpha".into(),
                control: "control".into(),
                active: true,
                tabs: 3,
            },
            SpaceChip {
                label: "S2 beta".into(),
                control: "agent".into(),
                active: false,
                tabs: 2,
            },
            SpaceChip {
                label: "S3 gamma".into(),
                control: "*".into(),
                active: false,
                tabs: 1,
            },
            SpaceChip {
                label: "S4".into(),
                control: "".into(),
                active: false,
                tabs: 1,
            },
        ],
        url_text: "http://127.0.0.1:8080/index.html".to_string(),
        scheme_hint: OmniboxSchemeHint::Http,
        can_back: true,
        can_forward: true,
        bookmarked: true,
        bookmarks_bar_visible: true,
        bookmarks: (0..8)
            .map(|i| BookmarkChip {
                id: 100 + i,
                title: format!("Bookmark {i}"),
                url: format!("http://127.0.0.1/{i}"),
            })
            .collect(),
        find_open: true,
        find_total: 12,
        find_current: 3,
        drawer_open: true,
        drawer_log_lines: (0..30).map(|i| format!("log line {i}: HTTP 200")).collect(),
        pins: (0..4)
            .map(|i| (format!("@{}", i + 1), format!("Pin {i}")))
            .collect(),
        find_highlights_vp: vec![
            (20.0, 20.0, 80.0, 22.0, true),
            (140.0, 70.0, 90.0, 20.0, false),
        ],
        ..ChromeViewState::default()
    }
}

#[test]
fn full_window_layout_resolutions_and_non_overlap() {
    for (w, h) in [(1360usize, 860usize), (1280, 800), (1600, 900), (1024, 640)] {
        for (bm, find, drawer) in [
            (true, true, true),
            (false, false, false),
            (true, false, false),
        ] {
            let mut v = rich_view();
            v.bookmarks_bar_visible = bm;
            v.find_open = find;
            v.drawer_open = drawer;
            // 3D 像素长度按预计内部尺寸给足（此处多给一些验证严格按 viewport 尺寸读取）。
            let vp_in = vec![90u8; 1400 * 1000 * 4];
            let (buf, ov, texts) = render_toon_chrome(w, h, &vp_in, &v);
            assert_eq!(buf.len(), w * h * 4);
            assert!(buf.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            assert!(ov.viewport.w > 0 && ov.viewport.h > 0);
            assert!(in_bounds(ov.viewport, w as i32, h as i32));
            assert!(ov.viewport.x >= 6);
            assert!(ov.viewport.right() <= w as i32 - 6);
            assert!(ov.tab_rects.len() == v.tabs.len());
            for (i, &tr) in ov.tab_rects.iter().enumerate() {
                assert!(in_bounds(tr, w as i32, h as i32));
                for &other in &ov.tab_rects[i + 1..] {
                    assert!(!overlaps(tr, other), "tabs overlap at {w}x{h}");
                }
            }
            for (i, &dr) in ov.caption_drag.iter().enumerate() {
                assert!(in_bounds(dr, w as i32, h as i32));
                for &other in &ov.caption_drag[i + 1..] {
                    assert!(!overlaps(dr, other));
                }
                for hr in &ov.hot_regions {
                    assert!(!overlaps(dr, hr.rect), "caption_drag overlaps hot region");
                }
                for &tr in &ov.tab_rects {
                    assert!(!overlaps(dr, tr), "caption_drag overlaps tab");
                }
            }
            for td in &texts {
                assert!(
                    in_bounds(td.clip, w as i32, h as i32),
                    "bad clip {:?}",
                    td.clip
                );
                assert!(td.clip.w > 0 && td.clip.h > 0);
                assert!(
                    !overlaps(td.clip, ov.omnibox_inner),
                    "text overlaps omnibox_inner"
                );
                if find {
                    assert!(
                        !overlaps(td.clip, ov.find_edit_inner),
                        "text overlaps find_edit_inner"
                    );
                }
            }
            assert!(ov.omnibox_inner.w >= 80);
            for action_pat in ["star", "zoom", "go"] {
                let r = match action_pat {
                    "star" => find_region(&ov, |a| matches!(a, ChromeAction::ToggleBookmark)),
                    "zoom" => find_region(&ov, |a| matches!(a, ChromeAction::ZoomIndicator)),
                    _ => find_region(&ov, |a| matches!(a, ChromeAction::GoOmnibox)),
                };
                assert!(!overlaps(ov.omnibox_inner, r));
            }
            if find {
                assert!(ov.find_edit_inner.w > 0 && ov.find_edit_inner.h > 0);
                for r in [
                    find_region(&ov, |a| matches!(a, ChromeAction::FindNext)),
                    find_region(&ov, |a| matches!(a, ChromeAction::FindPrev)),
                    find_region(&ov, |a| matches!(a, ChromeAction::CloseFindBar)),
                ] {
                    assert!(!overlaps(ov.find_edit_inner, r));
                }
            } else {
                assert_eq!(ov.find_edit_inner, RectI::default());
            }
        }
    }
}

#[test]
fn cartoon_pixel_evidence_and_halftone_background() {
    let v = rich_view();
    let (buf, _, _) = render_toon_chrome(1360, 860, &[], &v);
    let mut ink = 0usize;
    let mut has_yellow = false;
    let mut has_orange = false;
    let mut has_cyan = false;
    for p in buf.as_chunks::<4>().0 {
        let rgb = (p[2], p[1], p[0]);
        if rgb == (20, 20, 26) {
            ink += 1;
        }
        if rgb == (255, 212, 40) {
            has_yellow = true;
        }
        if rgb == (255, 146, 28) {
            has_orange = true;
        }
        if rgb == (72, 205, 255) {
            has_cyan = true;
        }
    }
    assert!(ink > 5000, "ink pixels = {ink}");
    assert!(has_yellow && has_orange && has_cyan);

    // 左侧 5px 外边缘是纯背景/漫画纸边（不进标签页内部），应包含半调网点与纸底多色。
    let mut colors = BTreeSet::new();
    for y in 36..66 {
        for x in 0..5 {
            let idx = (y * 1360 + x) * 4;
            colors.insert((buf[idx], buf[idx + 1], buf[idx + 2]));
        }
    }
    assert!(colors.len() >= 2, "background strip looks flat: {colors:?}");
    // 绝非 Windows 默认灰 #f0f0f0 / #d4d0c8 大面积独占。
    let grey_like = buf
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] == p[1] && p[1] == p[2] && p[1] > 200)
        .count();
    assert!(grey_like < 1360 * 860 / 20);
}

#[test]
fn viewport_pixels_pasted_and_find_highlights_drawn() {
    let mut v = rich_view();
    v.find_highlights_vp.clear();
    v.drawer_open = false;
    let (_, probe, _) = render_toon_chrome(1280, 800, &[], &v);
    let vp = probe.viewport;
    let mut green_src = vec![0u8; vp.w as usize * vp.h as usize * 4];
    for px in green_src.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&[0, 197, 34, 255]);
    }
    let (base, ov, _) = render_toon_chrome(1280, 800, &green_src, &v);
    assert_eq!(ov.viewport, vp);
    let cx = vp.x + vp.w / 2;
    let cy = vp.y + vp.h / 2;
    let ci = ((cy as usize) * 1280 + cx as usize) * 4;
    assert_eq!(&base[ci..ci + 4], &[0, 197, 34, 255]);

    let mut hv = v.clone();
    hv.find_highlights_vp = vec![
        (40.0, 40.0, 120.0, 30.0, true),
        (40.0, 110.0, 120.0, 24.0, false),
    ];
    let (hl, _, _) = render_toon_chrome(1280, 800, &green_src, &hv);
    // 当前高亮左上边界 (vp.x+40, vp.y+40) 应为亮黄而非绿色。
    let bx = vp.x + 41;
    let by = vp.y + 41;
    let bi = (by as usize * 1280 + bx as usize) * 4;
    assert_ne!(&hl[bi..bi + 4], &base[bi..bi + 4]);
    assert_eq!(&hl[bi..bi + 3], &[40, 212, 255]); // BGR of YELLOW
                                                  // 非当前高亮边框也应改变绿色底。
    let ni = ((vp.y + 111) as usize * 1280 + (vp.x + 45) as usize) * 4;
    assert_ne!(&hl[ni..ni + 4], &base[ni..ni + 4]);
}

#[test]
fn disabled_back_forward_are_not_clickable() {
    let mut v = rich_view();
    v.can_back = false;
    v.can_forward = false;
    let (_, ov, _) = render_toon_chrome(1360, 860, &[], &v);
    let br = find_region(&ov, |a| matches!(a, ChromeAction::Back));
    let fr = find_region(&ov, |a| matches!(a, ChromeAction::Forward));
    assert_eq!(hit_test_chrome(&ov, br.x + br.w / 2, br.y + br.h / 2), None);
    assert_eq!(hit_test_chrome(&ov, fr.x + fr.w / 2, fr.y + fr.h / 2), None);

    v.can_back = true;
    v.can_forward = true;
    let (_, ov2, _) = render_toon_chrome(1360, 860, &[], &v);
    assert_eq!(
        hit_test_chrome(&ov2, br.x + br.w / 2, br.y + br.h / 2),
        Some(ChromeAction::Back)
    );
    assert_eq!(
        hit_test_chrome(&ov2, fr.x + fr.w / 2, fr.y + fr.h / 2),
        Some(ChromeAction::Forward)
    );
}

#[test]
fn priority_tab_close_context_menu_main_menu_and_suggestions() {
    let mut v = rich_view();
    v.omnibox_focused = true;
    v.suggestions = (0..7usize)
        .map(|i| SuggestionItem {
            title: format!("Suggestion {i}"),
            detail: format!("detail {i}"),
            kind: if i.is_multiple_of(2) {
                "url".into()
            } else {
                "bookmark".into()
            },
        })
        .collect();
    v.selected_suggestion = Some(2);
    let (_, ov, _) = render_toon_chrome(1360, 860, &[], &v);

    // 标签 x 关闭区优先于 SelectTab。
    let close_r = find_region(&ov, |a| matches!(a, ChromeAction::CloseTab(2)));
    assert_eq!(
        hit_test_chrome(&ov, close_r.x + close_r.w / 2, close_r.y + close_r.h / 2),
        Some(ChromeAction::CloseTab(2))
    );
    let tr = ov.tab_rects[2];
    assert_eq!(
        hit_test_chrome(&ov, tr.x + 8, tr.y + tr.h / 2),
        Some(ChromeAction::SelectTab(2))
    );

    // 建议下拉优先于书签栏/工具栏下部：第 3 行（index=3）落在标签/书签重叠区域上方。
    let sr = find_region(&ov, |a| matches!(a, ChromeAction::SelectSuggestion(3)));
    let sugg_idx = ov
        .hot_regions
        .iter()
        .position(|r| matches!(r.action, ChromeAction::SelectSuggestion(3)))
        .unwrap();
    let bm_idx = ov
        .hot_regions
        .iter()
        .position(|r| matches!(r.action, ChromeAction::OpenBookmark(_)))
        .unwrap();
    assert!(
        sugg_idx < bm_idx,
        "suggestions must precede bookmarks in priority"
    );
    assert_eq!(
        hit_test_chrome(&ov, sr.x + sr.w / 2, sr.y + sr.h / 2),
        Some(ChromeAction::SelectSuggestion(3))
    );

    // 主菜单项优先于底层建议/工具栏。
    v.main_menu = Some(vec![
        MenuItem::new("New Tab", "Ctrl+T", true),
        MenuItem::separator(),
        MenuItem::new("Disabled", "", false),
        MenuItem::new("Reload", "F5", true),
    ]);
    let (_, ovm, _) = render_toon_chrome(1360, 860, &[], &v);
    let run_regions: Vec<_> = ovm
        .hot_regions
        .iter()
        .filter(|r| matches!(r.action, ChromeAction::RunMainMenu(_)))
        .collect();
    assert_eq!(
        run_regions.len(),
        2,
        "only enabled non-separator menu items emit regions"
    );
    let mr = find_region(&ovm, |a| matches!(a, ChromeAction::RunMainMenu(3)));
    assert_eq!(
        hit_test_chrome(&ovm, mr.x + 20, mr.y + mr.h / 2),
        Some(ChromeAction::RunMainMenu(3))
    );

    // 右键菜单压在标题栏/工具栏之上仍返回 ContextCommand（最高优先级）。
    v.context_menu = Some(ContextMenuView {
        x: 18,
        y: 12,
        items: vec![
            (ContextCommand::Reload, MenuItem::new("Reload", "F5", true)),
            (ContextCommand::GoBack, MenuItem::new("Back", "", false)),
        ],
    });
    let (_, ovc, _) = render_toon_chrome(1360, 860, &[], &v);
    assert_eq!(
        hit_test_chrome(
            &ovc,
            ovc.hot_regions[0].rect.x + 10,
            ovc.hot_regions[0].rect.y + 5
        ),
        Some(ChromeAction::ContextCommand(ContextCommand::Reload))
    );
    assert!(
        ovc.hot_regions[0].rect.y < 40,
        "context menu drawn at top should beat caption buttons"
    );
    let cr = find_region(&ovc, |a| {
        matches!(a, ChromeAction::ContextCommand(ContextCommand::Reload))
    });
    assert_eq!(
        hit_test_chrome(&ovc, cr.x + 10, cr.y + cr.h / 2),
        Some(ChromeAction::ContextCommand(ContextCommand::Reload))
    );
}

#[test]
fn omnibox_layout_scheme_badges_and_buttons() {
    let (_, base_ov, _) = render_toon_chrome(1360, 860, &[], &rich_view());
    assert!(base_ov.omnibox_inner.w >= 80);
    let star = find_region(&base_ov, |a| matches!(a, ChromeAction::ToggleBookmark));
    let zoom = find_region(&base_ov, |a| matches!(a, ChromeAction::ZoomIndicator));
    let go = find_region(&base_ov, |a| matches!(a, ChromeAction::GoOmnibox));
    let menu = find_region(&base_ov, |a| matches!(a, ChromeAction::OpenMainMenu));
    assert_eq!(
        hit_test_chrome(&base_ov, center(star).0, center(star).1),
        Some(ChromeAction::ToggleBookmark)
    );
    assert_eq!(
        hit_test_chrome(&base_ov, center(zoom).0, center(zoom).1),
        Some(ChromeAction::ZoomIndicator)
    );
    assert_eq!(
        hit_test_chrome(&base_ov, center(go).0, center(go).1),
        Some(ChromeAction::GoOmnibox)
    );
    assert_eq!(
        hit_test_chrome(&base_ov, center(menu).0, center(menu).1),
        Some(ChromeAction::OpenMainMenu)
    );

    let chip_center = (
        base_ov.omnibox_inner.x - 24,
        base_ov.omnibox_inner.y + base_ov.omnibox_inner.h / 2,
    );
    assert_eq!(
        hit_test_chrome(&base_ov, chip_center.0, chip_center.1),
        Some(ChromeAction::FocusOmnibox)
    );

    let mut frames = Vec::new();
    for (scheme, label) in [
        (OmniboxSchemeHint::Http, "HTTP"),
        (OmniboxSchemeHint::File, "FILE"),
        (OmniboxSchemeHint::About, "ABOUT"),
        (OmniboxSchemeHint::Search, "FIND"),
    ] {
        let mut v = rich_view();
        v.scheme_hint = scheme;
        v.url_text = "http://127.0.0.1:8080/".into();
        let (buf, _, texts) = render_toon_chrome(1360, 860, &[], &v);
        assert!(texts.iter().any(|t| t.text == label));
        frames.push(buf);
    }
    // 四枚徽标区域像素两两不同。
    for i in 0..frames.len() {
        for j in (i + 1)..frames.len() {
            assert_ne!(frames[i], frames[j], "scheme badge pixel diff {i} vs {j}");
        }
    }

    // 追加：Https hint 徽标必须显示醒目拒绝色 "HTTPS"，绝不画成绿色安全锁；旧 url_text 不影响。
    for url in ["https://127.0.0.1:8443/", "about:home"] {
        let mut hv = rich_view();
        hv.scheme_hint = OmniboxSchemeHint::Https;
        hv.url_text = url.to_string();
        hv.zoom_percent = 125;
        hv.omnibox_focused = true;
        let (hbuf, hov, htexts) = render_toon_chrome(1360, 860, &[], &hv);
        let badge = htexts
            .iter()
            .find(|t| t.text == "HTTPS")
            .expect("Https hint must emit HTTPS badge text");
        assert!(
            badge.color != (118, 232, 170),
            "HTTPS must not use mint/green safe color"
        );
        assert_eq!(
            badge.color,
            (255, 247, 224),
            "HTTPS uses light paper text on red badge"
        );
        assert!(!badge.text.contains('🔒') && !badge.text.contains('锁'));
        // 徽标底色填充为拒绝红 RED=(226,50,40)（缓冲为 BGRA）。
        let x0 = (hov.omnibox_inner.x - 60).max(0) as usize;
        let x1 = (hov.omnibox_inner.x - 6).max(0) as usize;
        let y0 = hov.omnibox_inner.y.max(0) as usize;
        let y1 = hov.omnibox_inner.bottom().max(0) as usize;
        let red_px = (y0..y1).any(|y| {
            (x0..x1).any(|x| {
                let idx = (y * 1360 + x) * 4;
                hbuf[idx..idx + 4] == [40, 50, 226, 255]
            })
        });
        assert!(red_px, "HTTPS chip must be filled with red rejection color");
        let want_zoom = format!("{}%", hv.zoom_percent);
        assert!(
            htexts.iter().any(|t| t.text == want_zoom),
            "zoom percent text {want_zoom} must be drawn"
        );
    }
    // 非 https 输入且 hint=Http 时不应出现 HTTPS 徽标；默认 100% 缩放文本已绘制。
    let mut iv = rich_view();
    iv.scheme_hint = OmniboxSchemeHint::Http;
    iv.url_text = "http://127.0.0.1:8080/".into();
    let (_, _, itexts) = render_toon_chrome(1360, 860, &[], &iv);
    assert!(itexts.iter().all(|t| t.text != "HTTPS"));
    assert!(itexts.iter().any(|t| t.text == "HTTP"));
    assert!(itexts
        .iter()
        .any(|t| t.text == format!("{}%", iv.zoom_percent)));
}

#[test]
fn bookmarks_bar_visibility_and_item_actions() {
    let mut hidden = rich_view();
    hidden.bookmarks_bar_visible = false;
    let (_, ov_h, _) = render_toon_chrome(1360, 860, &[], &hidden);
    assert!(ov_h.viewport.h > 0);
    assert!(ov_h
        .hot_regions
        .iter()
        .all(|r| !matches!(r.action, ChromeAction::OpenBookmark(_))));
    assert!(ov_h
        .hot_regions
        .iter()
        .any(|r| matches!(r.action, ChromeAction::ToggleBookmarksBar)));

    let mut shown = hidden.clone();
    shown.bookmarks_bar_visible = true;
    let (_, ov_s, _) = render_toon_chrome(1360, 860, &[], &shown);
    assert!(
        ov_h.viewport.h > ov_s.viewport.h,
        "hidden bookmarks bar must enlarge viewport"
    );
    assert!(!overlaps(ov_s.viewport, RectI::new(0, 0, 0, 0)));
    let open_r = find_region(&ov_s, |a| matches!(a, ChromeAction::OpenBookmark(100)));
    assert_eq!(
        hit_test_chrome(&ov_s, open_r.x + 10, open_r.y + open_r.h / 2),
        Some(ChromeAction::OpenBookmark(100))
    );
    let rm_r = find_region(&ov_s, |a| matches!(a, ChromeAction::RemoveBookmark(100)));
    assert_eq!(
        hit_test_chrome(&ov_s, center(rm_r).0, center(rm_r).1),
        Some(ChromeAction::RemoveBookmark(100))
    );
}

#[test]
fn find_bar_closed_empty_and_populated_states() {
    let mut v = rich_view();
    v.find_open = false;
    let (_, ov, _) = render_toon_chrome(1360, 860, &[], &v);
    assert_eq!(ov.find_edit_inner, RectI::default());
    assert!(ov.hot_regions.iter().all(|r| !matches!(
        r.action,
        ChromeAction::FindNext | ChromeAction::FindPrev | ChromeAction::CloseFindBar
    )));

    v.find_open = true;
    v.find_total = 0;
    let (_, ov0, _) = render_toon_chrome(1360, 860, &[], &v);
    let nr = find_region(&ov0, |a| matches!(a, ChromeAction::FindNext));
    let pr = find_region(&ov0, |a| matches!(a, ChromeAction::FindPrev));
    assert_eq!(hit_test_chrome(&ov0, center(nr).0, center(nr).1), None);
    assert_eq!(hit_test_chrome(&ov0, center(pr).0, center(pr).1), None);

    v.find_total = 5;
    let (_, ov5, _) = render_toon_chrome(1360, 860, &[], &v);
    assert_eq!(
        hit_test_chrome(&ov5, center(nr).0, center(nr).1),
        Some(ChromeAction::FindNext)
    );
    assert_eq!(
        hit_test_chrome(&ov5, center(pr).0, center(pr).1),
        Some(ChromeAction::FindPrev)
    );
    let cr = find_region(&ov5, |a| matches!(a, ChromeAction::CloseFindBar));
    assert_eq!(
        hit_test_chrome(&ov5, center(cr).0, center(cr).1),
        Some(ChromeAction::CloseFindBar)
    );
}

#[test]
fn suggestions_visibility_rule_and_selection() {
    let mut v = rich_view();
    v.suggestions = (0..10)
        .map(|i| SuggestionItem {
            title: format!("T{i}"),
            detail: String::new(),
            kind: "tab".into(),
        })
        .collect();
    v.omnibox_focused = false;
    let (_, off, _) = render_toon_chrome(1360, 860, &[], &v);
    assert!(off
        .hot_regions
        .iter()
        .all(|r| !matches!(r.action, ChromeAction::SelectSuggestion(_))));

    v.omnibox_focused = true;
    v.selected_suggestion = Some(5);
    let (_, on, _) = render_toon_chrome(1360, 860, &[], &v);
    let count = on
        .hot_regions
        .iter()
        .filter(|r| matches!(r.action, ChromeAction::SelectSuggestion(_)))
        .count();
    assert_eq!(count, 7, "at most 7 suggestion rows rendered");
    let sr = find_region(&on, |a| matches!(a, ChromeAction::SelectSuggestion(5)));
    assert_eq!(
        hit_test_chrome(&on, center(sr).0, center(sr).1),
        Some(ChromeAction::SelectSuggestion(5))
    );
}

#[test]
fn menu_and_context_bounds_clamped_near_bottom_right() {
    for (w, h) in [(1360i32, 860i32), (1024, 640)] {
        let mut v = rich_view();
        v.context_menu = Some(ContextMenuView {
            x: w - 2,
            y: h - 2,
            items: vec![
                (ContextCommand::Reload, MenuItem::new("Reload", "F5", true)),
                (ContextCommand::GoBack, MenuItem::separator()),
                (
                    ContextCommand::CopyLinkUrl,
                    MenuItem::new("Copy Link", "Ctrl+C", true),
                ),
            ],
        });
        v.main_menu = Some(vec![
            MenuItem::new("Item", "", true),
            MenuItem::separator(),
            MenuItem::new("Off", "", false),
        ]);
        let (_, ov, _) = render_toon_chrome(w as usize, h as usize, &[], &v);
        for hr in &ov.hot_regions {
            assert!(
                in_bounds(hr.rect, w, h),
                "hot region out of window: {:?}",
                hr.rect
            );
        }
        let ctx: Vec<_> = ov
            .hot_regions
            .iter()
            .filter(|r| matches!(r.action, ChromeAction::ContextCommand(_)))
            .collect();
        assert_eq!(ctx.len(), 2);
        for r in ctx {
            let hit = hit_test_chrome(&ov, r.rect.x + 6, r.rect.y + r.rect.h / 2);
            assert!(
                matches!(hit, Some(ChromeAction::ContextCommand(_))),
                "context must win even over main menu"
            );
        }
        assert!(ov
            .hot_regions
            .iter()
            .all(|r| !matches!(r.action, ChromeAction::RunMainMenu(1))));
    }
}

#[test]
fn hover_link_bubble_and_toast_texts_and_banner() {
    let mut v = rich_view();
    v.hover_hint = Some("http://127.0.0.1:8080/page".into());
    v.toast = Some("Bookmark added".into());
    let (_, _, texts) = render_toon_chrome(1360, 860, &[], &v);
    for needle in [
        "http://127.0.0.1:8080/page",
        "Bookmark added",
        "NO JS",
        "NO TLS",
    ] {
        assert!(
            texts.iter().any(|t| t.text.contains(needle)
                && t.clip.w > 0
                && t.clip.h > 0
                && in_bounds(t.clip, 1360, 860)),
            "missing TextDraw for {needle}"
        );
    }
    // 气泡与 toast 均不拦截鼠标（不要求热区，hover/toast 文本区域不强制返回专属 action）。

    let plain = ChromeViewState {
        banner: "custom banner".into(),
        ..ChromeViewState::default()
    };
    let (_, _, texts2) = render_toon_chrome(1360, 860, &[], &plain);
    assert!(texts2
        .iter()
        .all(|t| !t.text.contains("http://127.0.0.1:8080/page")));
    assert!(texts2.iter().all(|t| !t.text.contains("Bookmark added")));
    assert!(texts2.iter().any(|t| t.text.contains("custom banner")));

    // 追加：悬停链接气泡位于视口左下区域（左半屏且下半屏，不横跨右侧）。
    let bubble = texts
        .iter()
        .find(|t| t.text == "http://127.0.0.1:8080/page")
        .expect("hover link bubble text");
    assert!(
        bubble.x < 1360 / 2,
        "bubble x {} not in left half",
        bubble.x
    );
    assert!(
        bubble.y > 860 / 2,
        "bubble y {} not in bottom half",
        bubble.y
    );
    assert!(bubble.clip.x < 1360 / 2 && bubble.clip.right() < 1360);
}

#[test]
fn stress_tiny_short_buffers_and_unicode_safety() {
    for (w, h) in [(320usize, 200usize), (1, 1), (0, 0), (37, 23), (2, 400)] {
        let mut v = rich_view();
        let cjk: String = "界".repeat(100);
        v.tabs = vec![
            TabChip {
                title: format!("{cjk}🚀🎨é中 tab1"),
                active: true,
            },
            TabChip {
                title: format!("{cjk} second"),
                active: false,
            },
        ];
        v.bookmarks = vec![BookmarkChip {
            id: 7,
            title: format!("书签{cjk}🎉"),
            url: "about:blank".into(),
        }];
        v.window_title = format!("标题{cjk}🚀");
        v.pins = vec![("1".into(), format!("标签{cjk}"))];
        for vp_input in [&[][..], &[0u8; 7][..], &[255u8; 4097][..]] {
            let (buf, ov, texts) = render_toon_chrome(w, h, vp_input, &v);
            assert_eq!(buf.len(), w * h * 4);
            assert!(buf.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            assert_eq!(ov.tab_rects.len(), v.tabs.len());
            for &tr in &ov.tab_rects {
                assert!(
                    in_bounds(tr, w as i32, h as i32),
                    "bad tab_rect {tr:?} at {w}x{h}"
                );
            }
            for td in &texts {
                assert!(
                    in_bounds(td.clip, w as i32, h as i32),
                    "clip out of bounds at {w}x{h}: {:?}",
                    td.clip
                );
                assert!(td.clip.w > 0 && td.clip.h > 0);
                assert!(td.x >= td.clip.x && td.x < td.clip.right());
                assert!(std::str::from_utf8(td.text.as_bytes()).is_ok());
            }
            for y in -3..=(h as i32 + 3).min(30) {
                for x in [-3, -1, 0, 1, 5, 100, w as i32, w as i32 + 5] {
                    let _ = hit_test_chrome(&ov, x, y);
                }
            }
        }
    }
}

#[test]
fn drawer_pins_never_overlap_viewport_and_pin_clickable() {
    let mut v = rich_view();
    v.drawer_open = false;
    let (_, closed, _) = render_toon_chrome(1360, 860, &[], &v);
    v.drawer_open = true;
    let (_, open, _) = render_toon_chrome(1360, 860, &[], &v);
    assert!(
        open.viewport.w < closed.viewport.w,
        "drawer must reduce viewport width"
    );
    let pin_r = find_region(&open, |a| matches!(a, ChromeAction::PinBadge(1)));
    assert!(!overlaps(pin_r, open.viewport));
    assert_eq!(
        hit_test_chrome(&open, center(pin_r).0, center(pin_r).1),
        Some(ChromeAction::PinBadge(1))
    );
}
