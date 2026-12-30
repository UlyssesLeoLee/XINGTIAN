//! P14-04 统一卡通窗口与 Chrome 交互分发的纯逻辑守卫（跨平台，绝不打开 GUI 窗口）。
//!
//! 本套件只测试 `browser_window` 的跨平台菜单/右键分发、`dispatch_scene_click` 与
//! `toon_chrome` 纯软件渲染/命中测试，断言在 P14 契约 stub 与 P14-03 真实实现下
//! 同时成立的不变量（不对 stub `new_tab`/`add_bookmark`/`set_find_open` 计数变化做强断言）。
//! 边界声明：本内核无 JS、无 TLS/HTTPS，不宣称 Chromium 兼容、OS 沙箱或安全验收。

#[path = "../src/main.rs"]
mod app;

#[allow(unused_imports)]
use app::ego;

use std::collections::BTreeSet;

use app::browser_window::{
    build_context_menu_items, build_main_menu_items, dispatch_context_command,
    dispatch_scene_click, local_demo_url, run_main_menu_index, ContextTarget, BROWSER_BANNER,
    BROWSER_WINDOW_TITLE,
};
#[allow(unused_imports)]
use app::contract;
use app::scene3d::{DockAction, SceneClickTarget, SceneOverlay};
use app::toon_chrome::{ChromeAction, ChromeViewState, ContextMenuView, MenuItem, RectI};
use app::workspace::BrowserWorkspace;

fn make_scene_overlay() -> SceneOverlay {
    SceneOverlay {
        page_quad_screen: [(0.0, 0.0), (200.0, 0.0), (200.0, 200.0), (0.0, 200.0)],
        pin_badges: Vec::new(),
        space_cards: Vec::new(),
        dock_buttons: Vec::new(),
    }
}

fn menu_index_with_shortcut(items: &[MenuItem], shortcut: &str) -> usize {
    items
        .iter()
        .position(|it| it.shortcut == shortcut)
        .unwrap_or_else(|| panic!("main menu missing shortcut {shortcut}"))
}

#[test]
fn red_p14_04_banner_title_and_demo_url_keep_honest_boundary() {
    assert!(BROWSER_BANNER.contains("NO JS"));
    assert!(BROWSER_BANNER.contains("NO TLS/HTTPS"));
    assert!(BROWSER_BANNER.contains("loopback/file/about"));
    assert_ne!(BROWSER_BANNER, app::contract::MODE_BANNER);
    assert!(!BROWSER_WINDOW_TITLE.trim().is_empty());
    assert_ne!(
        BROWSER_WINDOW_TITLE,
        "Ego-style Cartoon 3D (fixture) | NOT headless kernel"
    );
    assert!(local_demo_url().starts_with("file://"));

    // 源码中 DockAction::Back  verbatim 守卫块唯一存在（红绿变异 #71）。
    let src = include_str!("../src/browser_window.rs").replace("\r\n", "\n");
    let exact_block = "            DockAction::Back => {\n                let _ = workspace.go_back();\n            }";
    assert_eq!(src.matches(exact_block).count(), 1);
}

#[test]
fn red_p14_04_main_menu_order_bounds_and_separators_never_execute() {
    let ws = BrowserWorkspace::new(None, None).expect("workspace");
    let items = build_main_menu_items(&ws, true);
    assert!(
        items.len() <= 19,
        "menu must have <= 19 rows: {}",
        items.len()
    );
    let seps = items.iter().filter(|it| it.label == "-").count();
    assert!(seps >= 3);
    let card_h = 33 + (items.len() - seps) * 28 + seps * 10;
    assert!(
        card_h <= 860,
        "menu card height {card_h} exceeds 860px window"
    );

    let mut ws_mut = BrowserWorkspace::new(None, None).expect("workspace");
    let mut vis = true;
    for (idx, item) in items.iter().enumerate() {
        if item.label == "-" || !item.enabled {
            let url_before = ws_mut.active_session().current_url().to_string();
            assert!(
                !run_main_menu_index(&mut ws_mut, idx, &mut vis),
                "separator/disabled row {idx} must return false"
            );
            if item.label == "-" {
                assert_eq!(ws_mut.active_session().current_url(), url_before);
            }
        } else {
            assert!(!item.label.trim().is_empty());
        }
    }
    assert!(!run_main_menu_index(&mut ws_mut, items.len(), &mut vis));
    assert!(!run_main_menu_index(&mut ws_mut, usize::MAX, &mut vis));
    assert_eq!(
        build_main_menu_items(&ws, true),
        items,
        "builder is deterministic for identical state"
    );

    // 追加：非分隔行 (label, shortcut) 完整固定序列，顺序或快捷键标注被改即失败。
    let ws_seq = BrowserWorkspace::new(None, None).expect("workspace");
    let non_sep_pairs = |bar_visible: bool| {
        build_main_menu_items(&ws_seq, bar_visible)
            .into_iter()
            .filter(|it| it.label != "-")
            .map(|it| (it.label, it.shortcut))
            .collect::<Vec<_>>()
    };
    let expected_on: Vec<(String, String)> = [
        ("New Tab", "Ctrl+T"),
        ("Close Tab", "Ctrl+W"),
        ("History", "Ctrl+H"),
        ("Bookmarks", "Ctrl+Shift+O"),
        ("Hide Bookmarks Bar", "Ctrl+Shift+B"),
        ("Find in Page", "Ctrl+F"),
        ("Zoom In", "Ctrl++"),
        ("Zoom Out", "Ctrl+-"),
        ("Reset Zoom", "Ctrl+0"),
        ("Hand off to User", ""),
        ("Take over (User)", ""),
        ("Release to Agent", ""),
        ("Local Demo", ""),
    ]
    .into_iter()
    .map(|(l, s)| (l.to_string(), s.to_string()))
    .collect();
    assert_eq!(non_sep_pairs(true), expected_on);
    let expected_off: Vec<(String, String)> = expected_on
        .iter()
        .map(|(l, s)| {
            if l == "Hide Bookmarks Bar" {
                ("Show Bookmarks Bar".to_string(), s.clone())
            } else {
                (l.clone(), s.clone())
            }
        })
        .collect();
    assert_eq!(non_sep_pairs(false), expected_off);
}

#[test]
fn red_p14_04_main_menu_indices_map_to_expected_shortcut_order() {
    let ws = BrowserWorkspace::new(None, None).expect("workspace");
    let items = build_main_menu_items(&ws, true);
    assert_eq!(items[0].shortcut, "Ctrl+T");
    assert_eq!(items[1].shortcut, "Ctrl+W");
    assert_eq!(items[2].label, "-");
    assert_eq!(items[3].shortcut, "Ctrl+H");
    assert_eq!(items[4].shortcut, "Ctrl+Shift+O");
    assert_eq!(items[5].shortcut, "Ctrl+Shift+B");
    assert_eq!(items[6].shortcut, "Ctrl+F");
    assert_eq!(items[7].label, "-");
    assert_eq!(items[8].shortcut, "Ctrl++");
    assert_eq!(items[9].shortcut, "Ctrl+-");
    assert_eq!(items[10].shortcut, "Ctrl+0");
    assert_eq!(items[11].label, "-");
    assert_eq!(items[12].label, "Hand off to User");
    assert_eq!(items[13].label, "Take over (User)");
    assert_eq!(items[14].label, "Release to Agent");
    assert_eq!(items[15].label, "-");
    assert_eq!(items[16].label, "Local Demo");
}

#[test]
fn red_p14_04_main_menu_bookmarks_bar_toggle_and_new_tab_invariants() {
    let mut ws = BrowserWorkspace::new(None, None).expect("workspace");
    let items = build_main_menu_items(&ws, true);
    let bm_idx = menu_index_with_shortcut(&items, "Ctrl+Shift+B");
    assert_eq!(items[bm_idx].label, "Hide Bookmarks Bar");
    let mut vis = true;
    assert!(run_main_menu_index(&mut ws, bm_idx, &mut vis));
    assert!(!vis);
    let rebuilt = build_main_menu_items(&ws, vis);
    assert_eq!(rebuilt[bm_idx].label, "Show Bookmarks Bar");
    assert!(run_main_menu_index(&mut ws, bm_idx, &mut vis));
    assert!(vis);
    assert_eq!(
        build_main_menu_items(&ws, vis)[bm_idx].label,
        items[bm_idx].label
    );

    // Ctrl+T 与 Ctrl+F 菜单命令在 stub 与真实实现下都返回 true。
    let new_tab_idx = menu_index_with_shortcut(&items, "Ctrl+T");
    assert!(run_main_menu_index(&mut ws, new_tab_idx, &mut vis));
    assert!(ws.tab_count(ws.active_index()) >= 1);
    assert!(!ws.tabs_info(ws.active_index()).is_empty());
    let find_idx = menu_index_with_shortcut(&items, "Ctrl+F");
    assert!(run_main_menu_index(&mut ws, find_idx, &mut vis));
}

#[test]
fn red_p14_04_main_menu_zoom_reset_respects_enabled_flag() {
    let mut ws = BrowserWorkspace::new(None, None).expect("workspace");
    ws.reset_zoom();
    assert_eq!(ws.zoom_percent(), 100);
    let items = build_main_menu_items(&ws, true);
    let reset_idx = menu_index_with_shortcut(&items, "Ctrl+0");
    assert!(!items[reset_idx].enabled, "Ctrl+0 disabled at 100% zoom");
    let mut vis = true;
    assert!(!run_main_menu_index(&mut ws, reset_idx, &mut vis));
    assert_eq!(ws.zoom_percent(), 100);

    ws.zoom_in();
    if ws.zoom_percent() != 100 {
        let zoomed_items = build_main_menu_items(&ws, true);
        assert!(zoomed_items[reset_idx].enabled);
        assert!(run_main_menu_index(&mut ws, reset_idx, &mut vis));
        assert_eq!(ws.zoom_percent(), 100);
    }
}

#[test]
fn red_p14_04_rendered_main_menu_hot_regions_match_enabled_rows() {
    let ws = BrowserWorkspace::new(None, None).expect("workspace");
    let items = build_main_menu_items(&ws, true);
    let view = ChromeViewState {
        main_menu: Some(items.clone()),
        ..ChromeViewState::default()
    };
    let (bgra, overlay, _) = app::toon_chrome::render_toon_chrome(1280, 860, &[], &view);
    assert_eq!(bgra.len(), 1280 * 860 * 4);

    let mut hit_indices = BTreeSet::new();
    for hr in &overlay.hot_regions {
        if let ChromeAction::RunMainMenu(i) = hr.action {
            assert!(hr.enabled);
            assert!(hr.rect.w > 0 && hr.rect.h > 0);
            assert_ne!(items[i].label, "-");
            assert!(items[i].enabled);
            hit_indices.insert(i);
        }
    }
    let expected: BTreeSet<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.enabled && it.label != "-")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(hit_indices, expected);

    // 对每个 enabled 菜单项的中心点做 hit_test_chrome，索引必须原样返回（索引零漂移）。
    for &i in &hit_indices {
        let hr = overlay
            .hot_regions
            .iter()
            .find(|r| r.action == ChromeAction::RunMainMenu(i))
            .expect("hot region for enabled menu item");
        let cx = hr.rect.x + hr.rect.w / 2;
        let cy = hr.rect.y + hr.rect.h / 2;
        assert_eq!(
            app::toon_chrome::hit_test_chrome(&overlay, cx, cy),
            Some(ChromeAction::RunMainMenu(i))
        );
    }
}

#[test]
fn red_p14_04_context_menu_variants_commands_unique_and_no_sep_hotspots() {
    let ws = BrowserWorkspace::new(None, None).expect("workspace");
    let variants = [
        ContextTarget::default(),
        ContextTarget {
            link_url: Some("http://127.0.0.1:9/doc".to_string()),
            link_label: Some("Doc".to_string()),
            bookmark_index: None,
            next_space_index: 1,
        },
        ContextTarget {
            link_url: Some("http://127.0.0.1:9/doc".to_string()),
            bookmark_index: Some(0),
            ..ContextTarget::default()
        },
    ];
    for ctx in &variants {
        let items = build_context_menu_items(&ws, ctx);
        assert!(!items.is_empty());
        let mut seen_cmds = BTreeSet::new();
        let mut non_sep_items = Vec::new();
        for (cmd, it) in &items {
            assert!(
                seen_cmds.insert(format!("{cmd:?}")),
                "commands in one context menu must be unique: {cmd:?}"
            );
            if it.label == "-" {
                assert!(!it.enabled, "separator must be disabled");
            }
            non_sep_items.push((*cmd, it.clone()));
        }
        let view = ChromeViewState {
            context_menu: Some(ContextMenuView {
                x: 420,
                y: 180,
                items: non_sep_items,
            }),
            ..ChromeViewState::default()
        };
        let (_, overlay, _) = app::toon_chrome::render_toon_chrome(1280, 860, &[], &view);
        let expected_cmds: BTreeSet<String> = items
            .iter()
            .filter(|(_, it)| it.enabled && it.label != "-")
            .map(|(cmd, _)| format!("{cmd:?}"))
            .collect();
        let mut found = BTreeSet::new();
        for hr in &overlay.hot_regions {
            if let ChromeAction::ContextCommand(c) = hr.action {
                assert!(hr.enabled);
                assert!(found.insert(format!("{c:?}")));
            }
        }
        assert_eq!(found, expected_cmds);
    }
}

#[test]
fn red_p14_04_context_dispatch_none_guards_and_copy_link_side_effect() {
    let mut ws = BrowserWorkspace::new(None, None).expect("workspace");
    let url_before = ws.active_session().current_url().to_string();
    let tabs_before = ws.tab_count(ws.active_index());
    let empty = ContextTarget::default();
    let mut copied: Option<String> = None;

    for cmd in [
        app::toon_chrome::ContextCommand::CopyLinkUrl,
        app::toon_chrome::ContextCommand::OpenLinkInNewTab,
        app::toon_chrome::ContextCommand::OpenLinkInNewSpace,
        app::toon_chrome::ContextCommand::BookmarkLink,
        app::toon_chrome::ContextCommand::RemoveBookmark,
    ] {
        assert!(
            !dispatch_context_command(&mut ws, cmd, &empty, &mut copied),
            "{cmd:?} without target must return false"
        );
    }
    assert!(copied.is_none());
    assert_eq!(ws.active_session().current_url(), url_before);
    assert_eq!(ws.tab_count(ws.active_index()), tabs_before);

    let link_ctx = ContextTarget {
        link_url: Some("http://127.0.0.1:8080/path?q=1".to_string()),
        link_label: Some("Label".to_string()),
        bookmark_index: None,
        next_space_index: 1,
    };
    assert!(dispatch_context_command(
        &mut ws,
        app::toon_chrome::ContextCommand::CopyLinkUrl,
        &link_ctx,
        &mut copied
    ));
    assert_eq!(
        copied.as_deref(),
        Some("http://127.0.0.1:8080/path?q=1"),
        "CopyLinkUrl fills clipboard output buffer"
    );
    assert_eq!(
        ws.active_session().current_url(),
        url_before,
        "CopyLinkUrl must not navigate"
    );

    // 越界书签索引在 stub 与真实实现下都返回 false。
    let bad_bm = ContextTarget {
        bookmark_index: Some(usize::MAX),
        ..ContextTarget::default()
    };
    assert!(!dispatch_context_command(
        &mut ws,
        app::toon_chrome::ContextCommand::RemoveBookmark,
        &bad_bm,
        &mut copied
    ));
}

#[test]
fn red_p14_04_context_dispatch_zoom_find_and_back_flags() {
    let mut ws = BrowserWorkspace::new(None, None).expect("workspace");
    let mut copied = None;
    let ctx = ContextTarget::default();
    let cmd = app::toon_chrome::ContextCommand::ResetZoom;

    assert!(dispatch_context_command(&mut ws, cmd, &ctx, &mut copied));
    assert_eq!(ws.zoom_percent(), 100);

    assert!(dispatch_context_command(
        &mut ws,
        app::toon_chrome::ContextCommand::BookmarkPage,
        &ctx,
        &mut copied
    ));
    assert!(dispatch_context_command(
        &mut ws,
        app::toon_chrome::ContextCommand::FindInPage,
        &ctx,
        &mut copied
    ));

    // 初始会话无后退历史：GoBack 返回 false，且 Back 菜单项 disabled。
    if !ws.active_session().can_go_back() {
        let items = build_context_menu_items(&ws, &ctx);
        let (_, back_item) = items
            .iter()
            .find(|(c, _)| *c == app::toon_chrome::ContextCommand::GoBack)
            .expect("Back item in default context menu");
        assert!(!back_item.enabled);
        assert!(!dispatch_context_command(
            &mut ws,
            app::toon_chrome::ContextCommand::GoBack,
            &ctx,
            &mut copied
        ));
    }
}

#[test]
fn red_p14_04_scene_click_dispatch_dock_space_and_uv() {
    let mut ws = BrowserWorkspace::new(None, None).expect("workspace");
    let initial_url = ws.active_session().current_url().to_string();
    ws.open_target(&local_demo_url())
        .expect("open local demo fixture");
    let demo_url = ws.active_session().current_url().to_string();
    assert_ne!(demo_url, initial_url);

    let ov = make_scene_overlay();
    dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Dock(DockAction::Back));
    assert_eq!(
        ws.active_session().current_url(),
        initial_url,
        "Dock Back must call workspace.go_back()"
    );
    dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Dock(DockAction::Forward));
    assert_eq!(ws.active_session().current_url(), demo_url);
    dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Dock(DockAction::Reload));
    assert_eq!(ws.active_session().current_url(), demo_url);
    dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Dock(DockAction::Home));
    assert!(ws.active_session().current_url().starts_with("about:"));

    dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Space(2));
    assert_eq!(ws.active_index(), 2);
    dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Space(0));
    assert_eq!(ws.active_index(), 0);
    dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Pin(999));
    dispatch_scene_click(&mut ws, &ov, SceneClickTarget::PageUv(0.5, 0.5));
}

#[test]
fn red_p14_04_chrome_overlay_geometry_supports_chrome_like_hits() {
    let view = ChromeViewState {
        tabs: vec![
            app::toon_chrome::TabChip {
                title: "Tab A".to_string(),
                active: true,
            },
            app::toon_chrome::TabChip {
                title: "Tab B".to_string(),
                active: false,
            },
        ],
        active_tab: 0,
        can_back: true,
        can_forward: true,
        omnibox_focused: false,
        ..ChromeViewState::default()
    };
    let (_, overlay, _) = app::toon_chrome::render_toon_chrome(1440, 920, &[], &view);
    for expected in [
        ChromeAction::Back,
        ChromeAction::Forward,
        ChromeAction::Reload,
        ChromeAction::Home,
        ChromeAction::NewTab,
        ChromeAction::ToggleBookmark,
        ChromeAction::OpenMainMenu,
        ChromeAction::ToggleFindBar,
        ChromeAction::ToggleDrawer,
        ChromeAction::MinimizeWindow,
        ChromeAction::ToggleMaximizeWindow,
        ChromeAction::CloseWindow,
        ChromeAction::SelectTab(0),
        ChromeAction::SelectTab(1),
        ChromeAction::CloseTab(0),
    ] {
        assert!(
            overlay
                .hot_regions
                .iter()
                .any(|r| r.action == expected && r.enabled),
            "missing hot region for {expected:?}"
        );
    }
    assert!(overlay.viewport.w > 100 && overlay.viewport.h > 100);
    // 视口中心点不应被任何 chrome 热区截获（点击透传给 3D 场景）。
    let vx = overlay.viewport.x + overlay.viewport.w / 2;
    let vy = overlay.viewport.y + overlay.viewport.h / 2;
    assert_eq!(app::toon_chrome::hit_test_chrome(&overlay, vx, vy), None);

    // `omnibox_inner` 中心点不能生成 FocusOmnibox 热区（该矩形属于原生无边框 EDIT）。
    let ox = overlay.omnibox_inner.x + overlay.omnibox_inner.w / 2;
    let oy = overlay.omnibox_inner.y + overlay.omnibox_inner.h / 2;
    assert_ne!(
        app::toon_chrome::hit_test_chrome(&overlay, ox, oy),
        Some(ChromeAction::FocusOmnibox)
    );

    // `caption_drag` 区域中 `WM_NCHITTEST` 会得到 HTCAPTION 语义（矩形内部不含按钮热区）。
    assert!(!overlay.caption_drag.is_empty());
    let drag = overlay.caption_drag[0];
    assert!(drag.w > 0 && drag.h > 0);
    let mut overlap = 0;
    for hr in &overlay.hot_regions {
        if matches!(
            hr.action,
            ChromeAction::MinimizeWindow
                | ChromeAction::ToggleMaximizeWindow
                | ChromeAction::CloseWindow
        ) && rects_intersect(drag, hr.rect)
        {
            overlap += 1;
        }
    }
    assert_eq!(overlap, 0, "caption_drag must exclude caption buttons");
}

fn rects_intersect(a: RectI, b: RectI) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

#[cfg(not(windows))]
#[test]
fn red_p14_04_non_windows_run_returns_platform_unsupported() {
    let mut ws = BrowserWorkspace::new(None, None).expect("workspace");
    assert_eq!(
        app::browser_window::run(&mut ws),
        Err(app::contract::PLATFORM_UNSUPPORTED)
    );
}
