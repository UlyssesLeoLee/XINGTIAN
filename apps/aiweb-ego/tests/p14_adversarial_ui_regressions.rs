//! P14 对抗式卡通渲染与窗口交互回归测试（纯软件渲染 + 纯逻辑状态机，绝不弹 GUI 窗口）。
#![allow(dead_code)]

#[path = "../src/main.rs"]
mod app;

use app::browser_window::{
    build_main_menu_items, dispatch_context_command, esc_layer_for_focus, is_find_edit_change,
    middle_click_close_tab_target, run_main_menu_index, step_enabled_index,
    step_suggestion_selection, top_esc_layer, ContextTarget, EscLayer, EscLayerState, FocusKind,
};
use app::toon_chrome::*;
use app::workspace::BrowserWorkspace;
#[allow(unused_imports)]
use app::{contract, ego};
use std::time::Instant;

fn overlaps(a: RectI, b: RectI) -> bool {
    let w = a.right().min(b.right()) - a.x.max(b.x);
    let h = a.bottom().min(b.bottom()) - a.y.max(b.y);
    a.w > 0 && a.h > 0 && b.w > 0 && b.h > 0 && w > 0 && h > 0
}

fn center(r: RectI) -> (i32, i32) {
    (r.x + r.w / 2, r.y + r.h / 2)
}

fn rich_hostile_view() -> ChromeViewState {
    ChromeViewState {
        window_title: "极端标题 🚀 多字节字符边界测试".to_string(),
        page_title: "页面".to_string(),
        tabs: (0..6)
            .map(|i| TabChip {
                title: format!("标签{i} 🚀🚀🚀 标题很长很长"),
                active: i == 0,
            })
            .collect(),
        spaces: (0..4)
            .map(|i| SpaceChip {
                label: format!("空间{i}"),
                control: "agent".into(),
                active: i == 0,
                tabs: 2,
            })
            .collect(),
        bookmarks: (0..8)
            .map(|i| BookmarkChip {
                id: i,
                title: format!("书签{i}"),
                url: format!("http://127.0.0.1/{i}"),
            })
            .collect(),
        find_open: true,
        find_total: 0,
        find_current: 0,
        drawer_open: true,
        drawer_log_lines: (0..25).map(|i| format!("日志 {i} 中文")).collect(),
        pins: (0..6)
            .map(|i| (format!("@{i}"), format!("标签 {i}")))
            .collect(),
        suggestions: (0..10)
            .map(|i| SuggestionItem {
                title: format!("建议 {i}"),
                detail: format!("http://127.0.0.1/{i}"),
                kind: "url".into(),
            })
            .collect(),
        omnibox_focused: true,
        selected_suggestion: Some(2),
        ..ChromeViewState::default()
    }
}

#[test]
fn adversarial_rect_i_extreme_coordinates_never_overflow() {
    let near_max = RectI::new(i32::MAX - 4, i32::MAX - 4, 10, 10);
    assert_eq!(near_max.right(), i32::MAX);
    assert_eq!(near_max.bottom(), i32::MAX);
    assert!(!near_max.contains(i32::MAX, 0));
    assert!(near_max.contains(i32::MAX - 1, i32::MAX - 1));

    let near_min = RectI::new(i32::MIN, i32::MIN, i32::MIN, i32::MIN);
    assert_eq!(near_min.right(), i32::MIN);
    assert_eq!(near_min.bottom(), i32::MIN);
    assert!(!near_min.contains(i32::MIN, i32::MIN));

    let mut ov = ChromeOverlay::default();
    ov.hot_regions.push(HotRegion {
        rect: near_max,
        action: ChromeAction::NewTab,
        enabled: true,
    });
    assert_eq!(
        hit_test_chrome(&ov, i32::MAX - 1, i32::MAX - 1),
        Some(ChromeAction::NewTab)
    );
    assert_eq!(hit_test_chrome(&ov, i32::MAX, i32::MAX - 1), None);
}

#[test]
fn adversarial_find_highlight_extreme_floats_never_panic() {
    for (hx, hy, hw, hh) in [
        (f32::MAX, f32::MAX, f32::MAX, f32::MAX),
        (-f32::MAX, -f32::MAX, f32::MAX, f32::MAX),
        (1e30, -1e30, 1e30, -1e30),
        (0.0, 0.0, f32::MAX, f32::MAX),
        (f32::INFINITY, f32::NEG_INFINITY, f32::NAN, 4.0),
    ] {
        for current in [false, true] {
            let mut v = rich_hostile_view();
            v.find_highlights_vp = vec![(hx, hy, hw, hh, current)];
            let (buf, ov, texts) = render_toon_chrome(320, 240, &[], &v);
            assert_eq!(buf.len(), 320 * 240 * 4);
            assert!(ov.viewport.right() <= 320 && ov.viewport.bottom() <= 240);
            for t in texts {
                assert!(t.clip.right() <= 320 && t.clip.bottom() <= 240);
            }
        }
    }
}

#[test]
fn adversarial_menu_card_surfaces_do_not_leak_underlying_hits() {
    // 右键菜单压在标签关闭按钮上：菜单分隔符/禁用行/卡片边框绝不透出底层 CloseTab。
    let base = ChromeViewState {
        tabs: (0..3)
            .map(|i| TabChip {
                title: format!("Tab {i}"),
                active: i == 0,
            })
            .collect(),
        ..ChromeViewState::default()
    };
    let (_, base_ov, _) = render_toon_chrome(1000, 700, &[], &base);
    let close_rect = base_ov
        .hot_regions
        .iter()
        .find(|r| matches!(r.action, ChromeAction::CloseTab(0)))
        .expect("tab 0 close region")
        .rect;

    for cm_x in [close_rect.x - 30, close_rect.x, (close_rect.x - 200).max(0)] {
        let items = vec![
            (ContextCommand::Reload, MenuItem::new("Reload", "", true)),
            (ContextCommand::GoBack, MenuItem::new("Back", "", false)),
            (ContextCommand::BookmarkPage, MenuItem::separator()),
        ];
        let mut v = base.clone();
        v.context_menu = Some(ContextMenuView {
            x: cm_x,
            y: close_rect.y - 40,
            items: items.clone(),
        });
        let (_, ov, _) = render_toon_chrome(1000, 700, &[], &v);
        // 用 Reload 热区反推卡片真实位置，确保只检查卡片内部区域。
        let reload_rect = ov
            .hot_regions
            .iter()
            .find(|r| r.action == ChromeAction::ContextCommand(ContextCommand::Reload))
            .expect("reload item hot region")
            .rect;
        let card_x = reload_rect.x - 3;
        let card_y = reload_rect.y - 10;
        let card_right = card_x + 272;
        let total_h: i32 = 16
            + items
                .iter()
                .map(|(_, it)| if it.label == "-" { 10 } else { 26 })
                .sum::<i32>();
        let card_bottom = (card_y + total_h).min(700);
        for y in card_y + 2..card_bottom - 2 {
            for x in (card_x + 2..card_right - 2).step_by(7) {
                let hit = hit_test_chrome(&ov, x, y);
                if !overlaps(RectI::new(x, y, 1, 1), reload_rect) {
                    assert_eq!(
                        hit,
                        Some(ChromeAction::MenuSurface),
                        "context card non-item point ({x}, {y}) must be consumed by MenuSurface"
                    );
                }
            }
        }
        assert_eq!(
            hit_test_chrome(&ov, center(reload_rect).0, center(reload_rect).1),
            Some(ChromeAction::ContextCommand(ContextCommand::Reload))
        );
        // 禁用行本身也不应成为 ContextCommand 执行热区。
        assert!(ov.hot_regions.iter().all(|hr| {
            !matches!(&hr.action, ChromeAction::ContextCommand(c) if *c == ContextCommand::GoBack)
        }));
    }

    // 主菜单卡片非菜单项区域（标题栏/边框/分隔符）也不透出底层热区。
    let mut mv = rich_hostile_view();
    mv.main_menu = Some(vec![
        MenuItem::new("New Tab", "Ctrl+T", true),
        MenuItem::separator(),
        MenuItem::new("Disabled", "", false),
    ]);
    mv.omnibox_focused = false;
    mv.suggestions.clear();
    let (_, m_ov, _) = render_toon_chrome(900, 640, &[], &mv);
    let run_rects: Vec<RectI> = m_ov
        .hot_regions
        .iter()
        .filter(|r| matches!(r.action, ChromeAction::RunMainMenu(_)))
        .map(|r| r.rect)
        .collect();
    assert_eq!(run_rects.len(), 1);
    // 主菜单下方紧贴 RunMainMenu 的分隔符位置不应命中底层书签/工具栏按钮。
    let sep_probe_y = run_rects[0].bottom() + 4;
    let sep_hit = hit_test_chrome(&m_ov, run_rects[0].x + 40, sep_probe_y);
    assert_eq!(
        sep_hit,
        Some(ChromeAction::MenuSurface),
        "main menu card separator must be consumed by MenuSurface"
    );
}

#[test]
fn adversarial_huge_tab_and_space_counts_use_safe_slot_math() {
    // 8192 宽度下 50 万标签 / 80 万 Space：槽位乘法远超 i32::MAX，绝不允许 i32 乘法溢出 panic。
    let mut v = ChromeViewState {
        tabs: (0..500_000)
            .map(|i| TabChip {
                title: format!("t{i}"),
                active: i == 0,
            })
            .collect(),
        spaces: (0..800_000)
            .map(|i| SpaceChip {
                label: format!("s{i}"),
                control: String::new(),
                active: i == 0,
                tabs: 1,
            })
            .collect(),
        ..ChromeViewState::default()
    };
    let (buf, ov, _) = render_toon_chrome(8192, 120, &[], &v);
    assert_eq!(buf.len(), 8192 * 120 * 4);
    assert_eq!(ov.tab_rects.len(), 500_000);
    for r in &ov.tab_rects {
        assert!(r.x >= 0 && r.right() <= 8192);
    }
    v.tabs.clear();
}

#[test]
fn adversarial_lcg_small_and_degenerate_sizes_full_pipeline() {
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_u64 = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed
    };
    let dims = [
        0usize, 1, 2, 3, 5, 8, 16, 24, 39, 40, 59, 100, 160, 240, 320, 480, 560, 640, 920,
    ];
    let heights = [0usize, 1, 2, 10, 30, 60, 120, 200, 320, 460, 640];
    for iter in 0..320 {
        let w = if iter < dims.len() * heights.len() {
            dims[iter % dims.len()]
        } else {
            dims[(next_u64() % dims.len() as u64) as usize]
        };
        let h = heights[(next_u64() % heights.len() as u64) as usize];
        let mut v = rich_hostile_view();
        v.bookmarks_bar_visible = next_u64() % 2 == 0;
        v.find_open = next_u64() % 2 == 0;
        v.drawer_open = next_u64() % 2 == 0;
        v.omnibox_focused = next_u64() % 2 == 0;
        v.can_back = next_u64() % 2 == 0;
        v.can_forward = next_u64() % 2 == 0;
        v.zoom_percent = (next_u64() % 500) as u32;
        v.main_menu = if next_u64() % 3 == 0 {
            Some(vec![
                MenuItem::new("Item 🚀", "Ctrl+🚀", true),
                MenuItem::separator(),
                MenuItem::new("Off", "", false),
            ])
        } else {
            None
        };
        v.context_menu = if next_u64() % 3 == 0 {
            Some(ContextMenuView {
                x: (next_u64() % 400) as i32 - 100,
                y: (next_u64() % 400) as i32 - 100,
                items: vec![
                    (ContextCommand::Reload, MenuItem::new("刷新 🚀", "", true)),
                    (ContextCommand::GoBack, MenuItem::separator()),
                    (ContextCommand::GoForward, MenuItem::new("禁用", "", false)),
                ],
            })
        } else {
            None
        };
        v.toast = Some("Toast 中文 🚀 多字节截断".to_string());
        v.hover_hint = Some("http://127.0.0.1/路径🚀".to_string());
        v.find_highlights_vp = vec![
            (-500.0, -30.0, 800.0, 20.0, true),
            ((next_u64() % 500) as f32, 5.0, 10.0, 10.0, false),
        ];
        let vp_in = vec![37u8; (w * h * 4 + 13).min(4096)];
        let (buf, ov, texts) = render_toon_chrome(w, h, &vp_in, &v);
        let expected_w = w.min(8192) as i32;
        let expected_h = h.min(8192) as i32;
        assert_eq!(buf.len(), (w.min(8192)) * (h.min(8192)) * 4, "iter {iter}");
        assert!(buf.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
        assert!(ov.viewport.w >= 0 && ov.viewport.h >= 0);
        assert!(ov.viewport.x >= 0 && ov.viewport.y >= 0);
        assert!(ov.viewport.right() <= expected_w && ov.viewport.bottom() <= expected_h);
        if !v.find_open {
            assert_eq!(ov.find_edit_inner, RectI::default());
        }
        if v.context_menu.is_none() && v.main_menu.is_none() {
            for dr in &ov.caption_drag {
                for hr in &ov.hot_regions {
                    assert!(!overlaps(*dr, hr.rect), "caption_drag overlaps hot region");
                }
            }
        }
        for hr in &ov.hot_regions {
            assert!(hr.rect.w > 0 && hr.rect.h > 0);
            assert!(hr.rect.x >= 0 && hr.rect.y >= 0);
            assert!(hr.rect.right() <= expected_w && hr.rect.bottom() <= expected_h);
        }
        for t in &texts {
            assert!(t.x >= t.clip.x && t.y >= t.clip.y);
            assert!(t.clip.right() <= expected_w && t.clip.bottom() <= expected_h);
            // 确认 fit_text 输出是合法 UTF-8 且位于 char 边界（String 本身保证）。
            assert!(!t.text.contains('\0'));
        }
        // 遍历若干屏幕内/外坐标 hit_test 不 panic。
        for _ in 0..8 {
            let px = (next_u64() % 500) as i32 - 60;
            let py = (next_u64() % 500) as i32 - 60;
            let _ = hit_test_chrome(&ov, px, py);
        }
    }
}

#[test]
fn adversarial_utf8_menu_and_context_commands_safety() {
    let mut ws = BrowserWorkspace::new(None, None).expect("workspace");
    let mut vis = true;
    let items = build_main_menu_items(&ws, true);
    for (i, item) in items.iter().enumerate() {
        if !item.enabled || item.label == "-" {
            assert!(!run_main_menu_index(&mut ws, i, &mut vis));
        }
    }
    let mut copied = None;
    assert!(!dispatch_context_command(
        &mut ws,
        ContextCommand::OpenLinkInNewSpace,
        &ContextTarget {
            link_url: Some("about:newtab".into()),
            next_space_index: usize::MAX,
            ..ContextTarget::default()
        },
        &mut copied
    ));
}

#[test]
fn adversarial_esc_layer_priority_is_identical_across_focus_targets() {
    // 右键菜单 + 主菜单 + 建议下拉 + 查找栏 + 全屏同时存在：每层 Esc 只关最顶层。
    let all_open = EscLayerState {
        context_menu: true,
        main_menu: true,
        suggestions_or_omnibox: true,
        find_open: true,
        fullscreen: true,
    };
    for kind in [
        FocusKind::MainWindow,
        FocusKind::Omnibox,
        FocusKind::FindEdit,
    ] {
        assert_eq!(esc_layer_for_focus(kind, all_open), EscLayer::ContextMenu);
    }
    let no_ctx = EscLayerState {
        context_menu: false,
        ..all_open
    };
    for kind in [
        FocusKind::MainWindow,
        FocusKind::Omnibox,
        FocusKind::FindEdit,
    ] {
        assert_eq!(esc_layer_for_focus(kind, no_ctx), EscLayer::MainMenu);
    }
    // 查找框聚焦时若主菜单/右键菜单打开，Esc 不能先关掉下层的查找栏。
    let menu_over_find = EscLayerState {
        context_menu: false,
        main_menu: true,
        suggestions_or_omnibox: false,
        find_open: true,
        fullscreen: true,
    };
    assert_eq!(
        esc_layer_for_focus(FocusKind::FindEdit, menu_over_find),
        EscLayer::MainMenu
    );
    assert_eq!(
        esc_layer_for_focus(FocusKind::Omnibox, menu_over_find),
        EscLayer::MainMenu
    );
    let find_only = EscLayerState {
        context_menu: false,
        main_menu: false,
        suggestions_or_omnibox: false,
        find_open: true,
        fullscreen: true,
    };
    assert_eq!(top_esc_layer(find_only), EscLayer::Find);
    assert_eq!(
        top_esc_layer(EscLayerState {
            find_open: false,
            ..find_only
        }),
        EscLayer::Fullscreen
    );
    assert_eq!(top_esc_layer(EscLayerState::default()), EscLayer::None);
}

#[test]
fn adversarial_suggestion_keyboard_selection_stays_on_visible_rows() {
    // 模型有 10 条建议但界面只画前 7 行：Down 环绕不能超过第 7 行（index 6）。
    assert_eq!(step_suggestion_selection(None, 10, true), Some(0));
    assert_eq!(step_suggestion_selection(None, 10, false), Some(6));
    assert_eq!(step_suggestion_selection(Some(6), 10, true), Some(0));
    assert_eq!(step_suggestion_selection(Some(0), 10, false), Some(6));
    assert_eq!(step_suggestion_selection(Some(5), 10, true), Some(6));
    assert_eq!(
        step_suggestion_selection(Some(usize::MAX), 10, true),
        Some(0)
    );
    assert_eq!(
        step_suggestion_selection(Some(usize::MAX), 10, false),
        Some(6)
    );
    assert_eq!(step_suggestion_selection(None, 0, true), None);
    assert_eq!(step_suggestion_selection(Some(3), 0, false), None);
    assert_eq!(step_suggestion_selection(None, 3, true), Some(0));
    assert_eq!(step_suggestion_selection(Some(2), 3, true), Some(0));
}

#[test]
fn adversarial_menu_enabled_navigation_and_middle_click_guard() {
    // 跳过禁用项与分隔符，首尾环绕。
    let flags = [true, false, false, true, true, false, true];
    assert_eq!(step_enabled_index(&flags, None, true), Some(0));
    assert_eq!(step_enabled_index(&flags, None, false), Some(6));
    assert_eq!(step_enabled_index(&flags, Some(0), true), Some(3));
    assert_eq!(step_enabled_index(&flags, Some(4), true), Some(6));
    assert_eq!(step_enabled_index(&flags, Some(6), true), Some(0));
    assert_eq!(step_enabled_index(&flags, Some(0), false), Some(6));
    assert_eq!(step_enabled_index(&flags, Some(usize::MAX), true), Some(0));
    assert_eq!(step_enabled_index(&flags, Some(usize::MAX), false), Some(6));
    assert_eq!(step_enabled_index(&[false, false], Some(1), true), None);
    assert_eq!(step_enabled_index(&[], None, true), None);

    // 菜单打开时中键绝不关闭底层标签；菜单关闭时中键标签/关闭按钮可关闭对应标签。
    assert_eq!(
        middle_click_close_tab_target(true, Some(&ChromeAction::SelectTab(2))),
        None
    );
    assert_eq!(
        middle_click_close_tab_target(true, Some(&ChromeAction::CloseTab(0))),
        None
    );
    assert_eq!(
        middle_click_close_tab_target(false, Some(&ChromeAction::SelectTab(2))),
        Some(2)
    );
    assert_eq!(
        middle_click_close_tab_target(false, Some(&ChromeAction::CloseTab(1))),
        Some(1)
    );
    assert_eq!(
        middle_click_close_tab_target(false, Some(&ChromeAction::NewTab)),
        None
    );

    // 查找 EDIT EN_CHANGE 同步判定。
    assert!(is_find_edit_change(4102, 0x0300, false));
    assert!(!is_find_edit_change(4102, 0x0300, true));
    assert!(!is_find_edit_change(4101, 0x0300, false));
    assert!(!is_find_edit_change(4102, 0x0400, false));
}

#[test]
fn viewport_measure_matches_full_render_and_avoids_double_raster() {
    for (w, h) in [
        (0usize, 0usize),
        (1, 1),
        (240, 120),
        (560, 300),
        (1440, 920),
    ] {
        for bm in [false, true] {
            for find in [false, true] {
                for drawer in [false, true] {
                    let mut v = rich_hostile_view();
                    v.bookmarks_bar_visible = bm;
                    v.find_open = find;
                    v.drawer_open = drawer;
                    let measured = app::toon_chrome::viewport_rect_for_size(w, h, &v);
                    let (_, ov, _) = render_toon_chrome(w, h, &[], &v);
                    assert_eq!(measured, ov.viewport);
                }
            }
        }
    }
    let huge_vp =
        app::toon_chrome::viewport_rect_for_size(usize::MAX, usize::MAX, &rich_hostile_view());
    assert!(huge_vp.right() <= 8192 && huge_vp.bottom() <= 8192);
}

#[test]
fn adversarial_suggestion_gaps_disabled_rows_and_bookmark_x_priority() {
    // 建议卡片 1px 行间隙与边框属于 MenuSurface，不穿透到下层书签/工具栏。
    let v = rich_hostile_view();
    let (_, ov, _) = render_toon_chrome(1280, 800, &[], &v);
    let s0 = ov
        .hot_regions
        .iter()
        .find(|r| r.action == ChromeAction::SelectSuggestion(0))
        .expect("suggestion 0")
        .rect;
    assert_eq!(
        hit_test_chrome(&ov, s0.x + 8, s0.y - 2),
        Some(ChromeAction::MenuSurface)
    );
    assert_eq!(
        hit_test_chrome(&ov, s0.x + 30, s0.bottom()),
        Some(ChromeAction::MenuSurface)
    );
    assert_eq!(
        hit_test_chrome(&ov, center(s0).0, center(s0).1),
        Some(ChromeAction::SelectSuggestion(0))
    );

    // 不同窗口宽度与中文长标题下：书签 × 严格优先于打开书签，且不超胶囊。
    for (w, h) in [(1440usize, 900usize), (900, 640), (480, 360)] {
        let mut bv = rich_hostile_view();
        bv.omnibox_focused = false;
        bv.suggestions.clear();
        bv.bookmarks_bar_visible = true;
        bv.find_open = false;
        let (_, b_ov, texts) = render_toon_chrome(w, h, &[], &bv);
        let removes: Vec<RectI> = b_ov
            .hot_regions
            .iter()
            .filter(|r| matches!(r.action, ChromeAction::RemoveBookmark(_)))
            .map(|r| r.rect)
            .collect();
        for rm in removes {
            assert_eq!(
                hit_test_chrome(&b_ov, center(rm).0, center(rm).1),
                b_ov.hot_regions
                    .iter()
                    .find(|r| r.rect == rm)
                    .map(|r| r.action.clone())
            );
            assert!(matches!(
                hit_test_chrome(&b_ov, center(rm).0, center(rm).1),
                Some(ChromeAction::RemoveBookmark(_))
            ));
            assert!(rm.right() <= w as i32 && rm.bottom() <= h as i32);
        }
        for t in &texts {
            assert!(t.text.is_char_boundary(t.text.len()));
            assert!(t.clip.right() <= w as i32 && t.clip.bottom() <= h as i32);
        }
    }

    // 禁用 ResetZoom 在主菜单与右键菜单均无执行热区。
    let mut zm = ChromeViewState {
        zoom_percent: 100,
        ..ChromeViewState::default()
    };
    zm.main_menu = Some(vec![MenuItem::new("Reset Zoom", "Ctrl+0", false)]);
    zm.context_menu = Some(ContextMenuView {
        x: 500,
        y: 400,
        items: vec![(
            ContextCommand::ResetZoom,
            MenuItem::new("Reset Zoom", "Ctrl+0", false),
        )],
    });
    let (_, zov, _) = render_toon_chrome(1000, 700, &[], &zm);
    assert!(!zov.hot_regions.iter().any(|r| matches!(
        r.action,
        ChromeAction::RunMainMenu(_) | ChromeAction::ContextCommand(_)
    )));
}

#[test]
fn perf_measure_render_toon_chrome_1440x920() {
    let v = rich_hostile_view();
    let vp = vec![80u8; 1100 * 600 * 4];
    let start = Instant::now();
    for _ in 0..5 {
        let (buf, _, _) = render_toon_chrome(1440, 920, &vp, &v);
        std::hint::black_box(buf);
    }
    let elapsed = start.elapsed() / 5;
    let t2 = Instant::now();
    for _ in 0..10_000 {
        std::hint::black_box(app::toon_chrome::viewport_rect_for_size(1440, 920, &v));
    }
    let measure_avg = t2.elapsed() / 10_000;
    let old_chrome_cost_per_frame = elapsed.saturating_mul(2);
    let new_chrome_cost_per_frame = elapsed.saturating_add(measure_avg);
    eprintln!(
        "render_toon_chrome 1440x920 avg: {:?}, viewport_rect_for_size avg: {:?}, chrome raster per frame old={:?} -> new={:?}",
        elapsed, measure_avg, old_chrome_cost_per_frame, new_chrome_cost_per_frame
    );
    assert_eq!(
        app::toon_chrome::viewport_rect_for_size(1440, 920, &v),
        render_toon_chrome(1440, 920, &[], &v).1.viewport
    );
    assert!(elapsed.as_millis() < 2000);
}

#[test]
fn adversarial_bookmark_full_limit_never_reports_false_removal() {
    use app::browser_window::bookmark_toggle_feedback;
    use app::workspace::MAX_BOOKMARKS;

    let mut ws = BrowserWorkspace::new(None, None).expect("workspace");
    assert_eq!(bookmark_toggle_feedback(&mut ws), "Bookmark added");
    assert!(ws.is_bookmarked_current());
    assert_eq!(bookmark_toggle_feedback(&mut ws), "Bookmark removed");
    assert!(!ws.is_bookmarked_current());

    for i in 0..MAX_BOOKMARKS {
        assert!(ws.add_bookmark(&format!("http://127.0.0.1:8080/bm/{i}"), "bm"));
    }
    assert!(!ws.is_bookmarked_current());
    let msg = bookmark_toggle_feedback(&mut ws);
    assert_eq!(
        msg, "Bookmark not added (limit reached)",
        "full bookmark list must not claim a removal that never happened"
    );
    assert!(!ws.is_bookmarked_current());
}
