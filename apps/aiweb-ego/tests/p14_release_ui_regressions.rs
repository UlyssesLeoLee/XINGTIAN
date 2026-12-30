//! v0.14.0 发布前 UI 审核修复回归测试（纯逻辑与纯软件渲染，绝不弹 GUI 窗口）。
#![allow(dead_code)]

#[path = "../src/main.rs"]
mod app;

use app::browser_window::{
    arrow_key_returns_to_edit, resize_border_hit_code, scheme_hint_for, wheel_delta_from_wparam,
    VK_DOWN, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use app::toon_chrome::*;
#[allow(unused_imports)]
use app::{contract, ego};

#[test]
fn release_https_scheme_hint_and_red_rejection_badge() {
    assert_eq!(
        scheme_hint_for("https://127.0.0.1/"),
        OmniboxSchemeHint::Https
    );
    assert_eq!(
        scheme_hint_for("  HTTPS://127.0.0.1:8443/path "),
        OmniboxSchemeHint::Https
    );
    assert_eq!(
        scheme_hint_for("http://127.0.0.1/"),
        OmniboxSchemeHint::Http
    );
    assert_eq!(
        scheme_hint_for("about:search?q=https"),
        OmniboxSchemeHint::Search
    );

    // 输入框正输入 https 而 view.url_text 仍是旧 about:home 时，徽标也必须按 Https 提示渲染。
    for stale_url in ["about:home", "https://127.0.0.1/"] {
        let view = ChromeViewState {
            scheme_hint: OmniboxSchemeHint::Https,
            url_text: stale_url.to_string(),
            zoom_percent: 137,
            ..ChromeViewState::default()
        };
        let (_, _, texts) = render_toon_chrome(1360, 860, &[], &view);
        assert!(texts.iter().any(|t| t.text == "HTTPS"));
        assert!(texts.iter().any(|t| t.text == "137%"));
        assert!(texts.iter().all(|t| !t.text.contains("🔒")));
    }
}

#[test]
fn release_edit_arrow_keys_return_to_native_edit() {
    // EDIT 焦点：裸 Left/Right（含 Shift+Left/Right，本函数不吞 Shift 语义）交还 EDIT。
    for key in [VK_LEFT, VK_RIGHT] {
        assert!(arrow_key_returns_to_edit(
            true, key, false, false, false, false
        ));
        assert!(arrow_key_returns_to_edit(
            true, key, false, false, false, true
        ));
        // Ctrl/Alt 组合不拦截（保留 Ctrl+Left 词跳转与 Alt+Left/Right 前进后退）。
        assert!(!arrow_key_returns_to_edit(
            true, key, true, false, false, false
        ));
        assert!(!arrow_key_returns_to_edit(
            true, key, false, true, false, false
        ));
        // 菜单打开时菜单优先。
        assert!(!arrow_key_returns_to_edit(
            true, key, false, false, true, false
        ));
    }
    // EDIT 焦点：Up/Down 仅当建议导航未接管时交还 EDIT（无建议不穿透滚网页）。
    for key in [VK_UP, VK_DOWN] {
        assert!(arrow_key_returns_to_edit(
            true, key, false, false, false, false
        ));
        assert!(!arrow_key_returns_to_edit(
            true, key, false, false, false, true
        ));
        assert!(!arrow_key_returns_to_edit(
            true, key, false, false, true, false
        ));
    }
    // 非 EDIT 焦点（主窗口/3D 视口）不交还，保持相机旋转与滚动；Enter/Esc 不在本函数管辖。
    for key in [VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN] {
        assert!(!arrow_key_returns_to_edit(
            false, key, false, false, false, false
        ));
    }
    assert!(!arrow_key_returns_to_edit(
        true, VK_RETURN, false, false, false, false
    ));
}

#[test]
fn release_resize_border_hit_respects_fullscreen_and_maximized() {
    // 普通窗口 1440x920，6px 边缘：顶部 4px 为 HTTOP(12)，左上角为 HTTOPLEFT(13)。
    assert_eq!(
        resize_border_hit_code(100, 4, 1440, 920, 6, false, false),
        Some(12)
    );
    assert_eq!(
        resize_border_hit_code(4, 4, 1440, 920, 6, false, false),
        Some(13)
    );
    assert_eq!(
        resize_border_hit_code(1438, 4, 1440, 920, 6, false, false),
        Some(14)
    );
    assert_eq!(
        resize_border_hit_code(100, 918, 1440, 920, 6, false, false),
        Some(15)
    );
    assert_eq!(
        resize_border_hit_code(700, 400, 1440, 920, 6, false, false),
        None
    );
    // 全屏时边缘不返回缩放码。
    for (cx, cy) in [(100, 4), (4, 4), (1438, 4), (4, 400), (100, 918)] {
        assert_eq!(
            resize_border_hit_code(cx, cy, 1440, 920, 6, false, true),
            None
        );
    }
    // 最大化时同样不返回缩放码。
    assert_eq!(
        resize_border_hit_code(100, 4, 1440, 920, 6, true, false),
        None
    );
}

#[test]
fn release_wheel_delta_signed_extraction() {
    assert_eq!(wheel_delta_from_wparam(0), 0);
    assert_eq!(wheel_delta_from_wparam((120usize) << 16), 120);
    assert_eq!(
        wheel_delta_from_wparam(((-120i32 as u32) as usize) << 16),
        -120
    );
}

#[test]
fn release_bookmarks_bar_toggle_button_text_tracks_state() {
    let mut view = ChromeViewState::default();
    for (visible, expected, other) in [(true, "BAR ON", "BAR OFF"), (false, "BAR OFF", "BAR ON")] {
        view.bookmarks_bar_visible = visible;
        let (_, ov, texts) = render_toon_chrome(1360, 860, &[], &view);
        assert!(
            texts.iter().any(|t| t.text == expected),
            "missing {expected}"
        );
        assert!(!texts.iter().any(|t| t.text == other), "unexpected {other}");
        let btn = ov
            .hot_regions
            .iter()
            .find(|r| r.action == ChromeAction::ToggleBookmarksBar)
            .expect("bookmarks bar toggle hot region");
        assert!(btn.rect.x >= 0 && btn.rect.right() <= 1360);
    }
}

#[test]
fn release_suggestion_kind_exact_match_only() {
    let tag_for = |kind: &str| {
        let view = ChromeViewState {
            omnibox_focused: true,
            suggestions: vec![SuggestionItem {
                title: "unique suggestion title".to_string(),
                detail: "about:blank".to_string(),
                kind: kind.to_string(),
            }],
            ..ChromeViewState::default()
        };
        let (_, _, texts) = render_toon_chrome(1360, 860, &[], &view);
        ["BMK", "HIS", "TAB", "SRCH", "URL"]
            .into_iter()
            .find(|tag| texts.iter().any(|t| t.text == *tag))
            .map(str::to_string)
    };
    assert_eq!(tag_for("url").as_deref(), Some("URL"));
    assert_eq!(tag_for("bookmark").as_deref(), Some("BMK"));
    assert_eq!(tag_for("history").as_deref(), Some("HIS"));
    assert_eq!(tag_for("tab").as_deref(), Some("TAB"));
    assert_eq!(tag_for("search").as_deref(), Some("SRCH"));
    // 模糊子串与旧臆测别名一律回落为 URL，不再误标。
    for alias in [
        "bm",
        "bmk",
        "his",
        "q",
        "srch",
        "my-bookmark-tab",
        "history_tab",
    ] {
        assert_eq!(tag_for(alias).as_deref(), Some("URL"), "kind {alias}");
    }
}
