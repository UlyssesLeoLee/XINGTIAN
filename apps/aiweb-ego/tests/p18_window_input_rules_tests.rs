//! Integration tests for `window_input_rules` and its `browser_window` re-exports.

use aiweb_ego::browser_window::{
    self, arrow_key_returns_to_edit, is_find_edit_change, resize_border_hit_code, scheme_hint_for,
    step_enabled_index, wheel_delta_from_wparam, EscLayer, EscLayerState, FocusKind, VK_DOWN,
    VK_LEFT, VK_RIGHT, VK_UP,
};
use aiweb_ego::toon_chrome::{ChromeAction, OmniboxSchemeHint};
use aiweb_ego::window_input_rules as rules;

#[test]
fn p18_browser_window_reexports_call_extracted_rules() {
    let s = EscLayerState {
        context_menu: false,
        main_menu: true,
        suggestions_or_omnibox: true,
        find_open: true,
        fullscreen: false,
    };
    assert_eq!(rules::top_esc_layer(s), EscLayer::MainMenu);
    assert_eq!(browser_window::top_esc_layer(s), rules::top_esc_layer(s));
    assert_eq!(
        browser_window::esc_layer_for_focus(FocusKind::FindEdit, s),
        EscLayer::MainMenu
    );
    assert_eq!(
        step_enabled_index(&[false, true, false, true], None, true),
        rules::step_enabled_index(&[false, true, false, true], None, true)
    );
}

#[test]
fn p18_wheel_delta_signed_high_word_and_boundaries() {
    assert_eq!(wheel_delta_from_wparam(0), 0);
    assert_eq!(wheel_delta_from_wparam(120 << 16), 120);
    assert_eq!(
        wheel_delta_from_wparam(((-120_i32 as u32) as usize) << 16),
        -120
    );
    assert_eq!(
        wheel_delta_from_wparam((0xFFFF_0000_u32) as usize | 0x0000_1234),
        -1
    );
    assert_eq!(
        rules::wheel_delta_from_wparam(0x8000 << 16),
        i32::from(i16::MIN)
    );
    assert_eq!(
        rules::wheel_delta_from_wparam(0x7FFF << 16),
        i32::from(i16::MAX)
    );
}

#[test]
fn p18_resize_border_hit_code_corners_edges_and_guards() {
    assert_eq!(
        resize_border_hit_code(0, 0, 100, 100, 5, false, false),
        Some(13)
    );
    assert_eq!(
        resize_border_hit_code(99, 0, 100, 100, 5, false, false),
        Some(14)
    );
    assert_eq!(
        resize_border_hit_code(0, 99, 100, 100, 5, false, false),
        Some(16)
    );
    assert_eq!(
        resize_border_hit_code(99, 99, 100, 100, 5, false, false),
        Some(17)
    );
    assert_eq!(
        resize_border_hit_code(2, 50, 100, 100, 5, false, false),
        Some(10)
    );
    assert_eq!(
        resize_border_hit_code(50, 2, 100, 100, 5, false, false),
        Some(12)
    );
    assert_eq!(
        resize_border_hit_code(50, 50, 100, 100, 5, false, false),
        None
    );
    for (w, h, b, zoomed, fs) in [
        (100, 100, 5, true, false),
        (100, 100, 5, false, true),
        (0, 100, 5, false, false),
        (100, -1, 5, false, false),
        (100, 100, 0, false, false),
    ] {
        assert_eq!(
            rules::resize_border_hit_code(0, 0, w, h, b, zoomed, fs),
            None
        );
    }
}

#[test]
fn p18_keyboard_find_and_scheme_rules_match_expected_branches() {
    assert!(is_find_edit_change(4102, 0x0300, false));
    assert!(!rules::is_find_edit_change(4102, 0x0300, true));
    assert!(!is_find_edit_change(4101, 0x0300, false));

    assert!(arrow_key_returns_to_edit(
        true, VK_LEFT, false, false, false, false
    ));
    assert!(arrow_key_returns_to_edit(
        true, VK_RIGHT, false, false, false, true
    ));
    assert!(arrow_key_returns_to_edit(
        true, VK_UP, false, false, false, false
    ));
    assert!(!arrow_key_returns_to_edit(
        true, VK_DOWN, false, false, false, true
    ));
    assert!(!arrow_key_returns_to_edit(
        true, VK_LEFT, true, false, false, false
    ));
    assert!(!arrow_key_returns_to_edit(
        false, VK_LEFT, false, false, false, false
    ));
    assert!(!arrow_key_returns_to_edit(
        true, VK_LEFT, false, false, true, false
    ));

    assert_eq!(
        scheme_hint_for("  HTTPS://example.test"),
        OmniboxSchemeHint::Https
    );
    assert_eq!(
        rules::scheme_hint_for("about:search?q=1"),
        OmniboxSchemeHint::Search
    );
    assert_eq!(
        rules::scheme_hint_for("custom:1"),
        OmniboxSchemeHint::Unknown
    );

    // Pinned middle-click helper still uses extracted ChromeAction-independent state.
    assert_eq!(
        browser_window::middle_click_close_tab_target(false, Some(&ChromeAction::SelectTab(3))),
        Some(3)
    );
    assert_eq!(
        browser_window::middle_click_close_tab_target(true, Some(&ChromeAction::SelectTab(3))),
        None
    );
}
