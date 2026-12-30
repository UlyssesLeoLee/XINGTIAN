//! P14 adversarial workspace regressions: tab/pin consistency on error paths,
//! find state across agent navigation, `about:` dispatch boundaries, bookmark
//! canonicalization and search query isolation/encoding.

#[path = "../src/main.rs"]
mod app;

#[allow(unused_imports)]
use app::contract;
#[allow(unused_imports)]
use app::ego;

use aiweb_core::url::Url;
use app::workspace::{classify_omnibox_input, BrowserWorkspace, OmniboxResolution};

#[test]
fn failed_new_tab_target_keeps_workspace_pins_consistent_with_session() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    assert!(!ws.pins().is_empty(), "initial home snapshot has pins");
    assert!(ws.resolve_pin("@1").is_ok());

    // Failing target (https refused pre-socket) leaves a fresh session in the new tab;
    // pins must be re-snapshotted from that session instead of leaking stale refs.
    assert!(ws.new_tab(Some("https://example.com/")).is_err());
    assert_eq!(ws.pins_generation(), ws.active_session().generation());
    for pin in ws.pins() {
        let resolved_ws = ws.resolve_pin(&pin.reference);
        let resolved_session = ws.active_session().resolve_ref(&pin.reference);
        assert_eq!(
            resolved_ws.is_ok(),
            resolved_session.is_ok(),
            "pin {} workspace/session validity mismatch",
            pin.reference
        );
    }
    let ws_entry = ws.resolve_pin("@1").unwrap();
    let session_entry = ws.active_session().resolve_ref("@1").unwrap();
    assert_eq!(ws_entry.href, session_entry.href);
}

#[test]
fn agent_open_url_recomputes_open_find_matches_and_history() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.active_session_mut()
        .load_generated_html(
            "about:needle-source",
            "<html><head><title>Needle Source</title></head><body><p>ZQXWUniqueNeedle123</p></body></html>",
        )
        .unwrap();
    ws.take_snapshot("full").unwrap();
    ws.set_find_query("ZQXWUniqueNeedle123");
    assert_eq!(ws.find_matches_count(), 1);
    assert_eq!(ws.find_current_ordinal(), 1);

    let epoch = ws.epoch();
    ws.agent_open_url(epoch, "about:guide").unwrap();
    assert_eq!(ws.active_session().current_url(), "about:guide");
    assert_eq!(
        ws.find_matches_count(),
        ws.active_session().find_in_page(ws.find_query()).len(),
        "find matches must belong to the post-navigation document"
    );
    assert!(ws.find_texture_rects().is_empty());
}

#[test]
fn agent_activate_pin_recomputes_open_find_matches() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.active_session_mut()
        .load_generated_html(
            "about:pin-source",
            "<html><head><title>Pin Source</title></head><body><p>UniquePinNeedle987</p><a href=\"about:styles\">Styles Link</a></body></html>",
        )
        .unwrap();
    ws.take_snapshot("full").unwrap();
    let pin_ref = ws
        .pins()
        .iter()
        .find(|p| p.href.as_deref() == Some("about:styles"))
        .map(|p| p.reference.clone())
        .expect("styles link pin");
    ws.set_find_query("UniquePinNeedle987");
    assert_eq!(ws.find_matches_count(), 1);

    let epoch = ws.epoch();
    ws.agent_activate_pin(epoch, &pin_ref).unwrap();
    assert_eq!(ws.active_session().current_url(), "about:styles");
    assert_eq!(
        ws.find_matches_count(),
        ws.active_session().find_in_page(ws.find_query()).len()
    );
}

#[test]
fn about_search_and_remove_prefix_lookalikes_rejected_cleanly() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    assert_eq!(
        ws.open_target("about:searchjunk"),
        Err("unknown_about_page".to_string())
    );
    assert_eq!(ws.active_session().current_url(), "about:home");
    assert_eq!(
        ws.open_target("about:remove-bookmarkjunk"),
        Err("unknown_about_page".to_string())
    );
    assert_eq!(ws.active_session().current_url(), "about:home");
    assert_eq!(
        ws.open_omnibox("about:searchjunk"),
        Err("unknown_about_page".to_string())
    );
}

#[test]
fn bookmark_urls_canonicalized_for_dedup_and_current_toggle() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_target("about:guide").unwrap();

    assert!(ws.add_bookmark("ABOUT:guide", "Upper Scheme"));
    assert!(ws.is_bookmarked_url("about:guide"));
    assert!(ws.is_bookmarked_current());
    assert!(!ws.add_bookmark("about:guide", "Duplicate"));

    // Toggling current page must remove the canonicalized bookmark, not add a second one.
    assert!(!ws.toggle_bookmark_current());
    assert!(ws.bookmarks().is_empty());

    assert!(ws.add_bookmark("HTTP://LOCALHOST:8080/a/../b", "Http"));
    assert!(ws.is_bookmarked_url("http://localhost:8080/b"));
    assert_eq!(ws.bookmarks().len(), 1);
}

#[test]
fn omnibox_search_reserved_chars_roundtrip_and_no_cross_space_leak() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_omnibox("a%&+ =中文").unwrap();
    let url = ws.active_session().current_url().to_string();
    assert_eq!(
        url, "about:search?q=a%25%26%2B%20%3D%E4%B8%AD%E6%96%87",
        "encoded search url"
    );
    let parsed = Url::parse(&url).unwrap();
    assert_eq!(parsed.path, "search");
    let title = ws.active_session().title().to_string();
    assert_eq!(title, "Search: a%&+ =中文");

    // A bare `about:search` in another Space must not inherit Space 0's last query.
    ws.select_space(1);
    ws.open_target("about:search").unwrap();
    assert_eq!(ws.active_session().title(), "Search:");
}

#[test]
fn omnibox_classification_and_open_omnibox_agree_for_scheme_like_inputs() {
    // Explicit URL/about inputs classified as Navigate are opened via open_target
    // (never silently turned into local search queries).
    for input in ["about:search?q=x%26y", "https://example.com/"] {
        assert_eq!(
            classify_omnibox_input(input),
            OmniboxResolution::Navigate(input.to_string())
        );
    }
    assert_eq!(
        ws_open_omnibox_err("https://example.com/"),
        Err("https_tls_unsupported_pure_std".to_string())
    );

    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_omnibox("about:search?q=x%26y").unwrap();
    assert_eq!(ws.active_session().title(), "Search: x&y");
    assert!(matches!(
        classify_omnibox_input("about:searchjunk"),
        OmniboxResolution::Navigate(_)
    ));
}

fn ws_open_omnibox_err(input: &str) -> Result<(), String> {
    let mut ws = BrowserWorkspace::new(None, None)?;
    ws.open_omnibox(input)
}

#[test]
fn random_tab_and_space_sequences_preserve_active_session_invariants() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    let mut state = 0x9E37_79B9_u64;
    for step in 0..300u32 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let choice = (state >> 32) % 7;
        match choice {
            0 => {
                let _ = ws.new_tab(None);
            }
            1 => {
                let idx = ((state >> 16) as usize) % 6;
                let _ = ws.select_tab(idx);
            }
            2 => {
                let idx = ((state >> 16) as usize) % 6;
                let _ = ws.close_tab(idx);
            }
            3 => {
                let _ = ws.select_space(((state >> 8) as usize) % 4);
            }
            4 => ws.next_tab(),
            5 => ws.prev_tab(),
            _ => {
                let target = if step % 2 == 0 {
                    "about:guide"
                } else {
                    "https://example.invalid/blocked"
                };
                let _ = ws.open_target(target);
            }
        }
        assert_eq!(ws.space_count(), 4);
        assert_eq!(ws.sessions().len(), 4);
        for s in 0..4 {
            assert_eq!(ws.tabs_info(s).len(), ws.tab_count(s));
            assert!(ws.tab_count(s) >= 1);
            for tab in ws.tabs_info(s) {
                assert!(!tab.url.is_empty(), "tab url must never be missing");
            }
        }
        let active_space = ws.active_index();
        let cur_tab = ws.active_tab_index();
        assert!(cur_tab < ws.tab_count(active_space));
        assert_eq!(
            ws.tabs_info(active_space)[cur_tab].url,
            ws.active_session().current_url()
        );
    }
}
