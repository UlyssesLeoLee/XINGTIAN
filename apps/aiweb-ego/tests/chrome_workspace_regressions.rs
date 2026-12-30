//! P14-03 Chrome-style workspace regressions (pure logic / offscreen, no GUI).
//!
//! Honest boundary: in-memory tab/bookmark/history model only (`NOT durable audit
//! evidence`), pure-std HTML/CSS subset, LoopbackOnly HTTP default, no JS, no TLS.

#[path = "../src/main.rs"]
mod app;

#[allow(unused_imports)]
use app::ego;

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use aiweb_core::browser::BrowserSession;
use app::contract;
use app::workspace::{
    classify_omnibox_input, local_path_to_file_url, BrowserWorkspace, OmniboxResolution,
    MAX_BOOKMARKS, MAX_HISTORY_ENTRIES, PAGE_TEX_H, PAGE_TEX_W,
};

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempPages {
    root: PathBuf,
}

impl TempPages {
    fn new() -> Self {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "xingtian-p14-03-workspace-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp dir");
        Self { root }
    }

    fn write(&self, name: &str, html: &str) -> String {
        let path = self.root.join(name);
        fs::write(&path, html).expect("write temp page");
        local_path_to_file_url(&path.to_string_lossy())
    }
}

impl Drop for TempPages {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn tiny_page(title: &str, body: &str) -> String {
    format!("<html><head><title>{title}</title></head><body>{body}</body></html>")
}

#[test]
fn workspace_initializes_four_isolated_spaces_with_one_tab_each() {
    let ws = BrowserWorkspace::new(None, None).expect("workspace");
    assert_eq!(ws.space_count(), 4);
    assert_eq!(ws.sessions().len(), 4);
    for s in 0..4 {
        assert_eq!(ws.tab_count(s), 1);
        assert_eq!(ws.sessions()[s].current_url(), "about:home");
        assert_eq!(ws.tabs_info(s).len(), 1);
        assert_eq!(ws.tabs_info(s)[0].id, (s + 1) as u64);
    }
    assert_eq!(ws.active_tab_index(), 0);
    assert_eq!(ws.tab_count(99), 0);
    assert!(ws.tabs_info(99).is_empty());
    assert!(ws.pins_generation() > 0 || ws.pins().is_empty());
    assert!(ws.log_lines().iter().any(|l| l.contains("workspace ready")));
}

#[test]
fn per_space_tabs_keep_independent_sessions_and_back_history() {
    let pages = TempPages::new();
    let a = pages.write("a.html", &tiny_page("Alpha A", "<p>A body</p>"));
    let b = pages.write("b.html", &tiny_page("Beta B", "<p>B body</p>"));
    let c = pages.write("c.html", &tiny_page("Gamma C", "<p>C body</p>"));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();

    ws.open_target(&a).unwrap();
    let first_id = ws.tabs_info(0)[0].id;
    ws.new_tab(Some(&b)).unwrap();
    assert_eq!(ws.tab_count(0), 2);
    assert_eq!(ws.active_tab_index(), 1);
    assert_eq!(ws.active_session().current_url(), b);

    assert!(ws.select_space(1));
    ws.open_target(&c).unwrap();
    assert!(ws.select_space(0));
    assert_eq!(ws.tab_count(0), 2);
    assert_eq!(ws.active_session().current_url(), b);
    assert_eq!(ws.tabs_info(0).len(), 2);
    assert_eq!(ws.tabs_info(0)[0].url, a);

    assert!(ws.select_tab(0));
    assert_eq!(ws.active_session().current_url(), a);
    assert_eq!(ws.active_session().title(), "Alpha A");
    assert!(ws.active_session().back_count() >= 1);
    assert_eq!(ws.tabs_info(0)[0].id, first_id);
    assert_eq!(ws.sessions()[1].current_url(), c);
    assert!(ws.select_tab(1));
    assert_eq!(ws.active_session().current_url(), b);
    assert_eq!(ws.tabs_info(2)[0].url, "about:home");
}

#[test]
fn close_tab_handles_active_inactive_middle_and_last_tab() {
    let pages = TempPages::new();
    let u = [
        pages.write("t0.html", &tiny_page("T0", "<p>0</p>")),
        pages.write("t1.html", &tiny_page("T1", "<p>1</p>")),
        pages.write("t2.html", &tiny_page("T2", "<p>2</p>")),
    ];
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_target(&u[0]).unwrap();
    ws.new_tab(Some(&u[1])).unwrap();
    ws.new_tab(Some(&u[2])).unwrap();
    assert_eq!(ws.tab_count(0), 3);

    assert!(!ws.close_tab(99));
    assert!(!ws.select_tab(99));
    assert!(ws.close_tab(1)); // inactive middle tab
    assert_eq!(ws.tab_count(0), 2);
    assert_eq!(ws.active_tab_index(), 1);
    assert_eq!(ws.active_session().current_url(), u[2]);

    assert!(ws.close_tab(1)); // active tab -> neighbor becomes active
    assert_eq!(ws.tab_count(0), 1);
    assert_eq!(ws.active_session().current_url(), u[0]);

    assert!(ws.close_tab(0)); // last remaining tab -> fresh NTP tab
    assert_eq!(ws.tab_count(0), 1);
    assert_eq!(ws.active_session().current_url(), "about:newtab");
    assert_eq!(ws.active_session().back_count(), 0);

    ws.next_tab();
    ws.prev_tab();
    assert_eq!(ws.tab_count(0), 1);
}

#[test]
fn next_prev_tab_wrap_around_and_open_in_new_tab_modes() {
    let pages = TempPages::new();
    let a = pages.write("fg.html", &tiny_page("Foreground", "<p>fg</p>"));
    let b = pages.write("bg.html", &tiny_page("Background", "<p>bg</p>"));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();

    ws.open_in_new_tab(&a, false).unwrap();
    assert_eq!(ws.tab_count(0), 2);
    assert_eq!(ws.active_tab_index(), 1);
    assert_eq!(ws.active_session().current_url(), a);

    ws.open_in_new_tab(&b, true).unwrap();
    assert_eq!(ws.tab_count(0), 3);
    assert_eq!(ws.active_tab_index(), 1);
    assert_eq!(ws.active_session().current_url(), a);

    ws.next_tab();
    assert_eq!(ws.active_tab_index(), 2);
    ws.next_tab();
    assert_eq!(ws.active_tab_index(), 0);
    ws.prev_tab();
    assert_eq!(ws.active_tab_index(), 2);
}

#[test]
fn open_in_space_new_tab_validates_space_and_preserves_other_spaces() {
    let pages = TempPages::new();
    let a = pages.write("space2.html", &tiny_page("Space Two Page", "<p>s2</p>"));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_in_space_new_tab(2, &a).unwrap();
    assert_eq!(ws.active_index(), 2);
    assert_eq!(ws.tab_count(2), 2);
    assert_eq!(ws.active_session().current_url(), a);
    assert_eq!(ws.sessions()[0].current_url(), "about:home");

    assert_eq!(
        ws.open_in_space_new_tab(99, &a),
        Err(contract::UNKNOWN_SPACE.to_string())
    );
    assert_eq!(ws.active_index(), 2);
    assert_eq!(ws.last_error(), Some(contract::UNKNOWN_SPACE));
}

#[test]
fn bookmarks_api_enforces_dedup_bounds_and_cap() {
    let pages = TempPages::new();
    let a = pages.write("bm.html", &tiny_page("Bookmark Target", "<p>bm</p>"));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    assert!(!ws.add_bookmark("   ", "empty"));
    assert!(ws.add_bookmark(&a, ""));
    assert_eq!(ws.bookmarks()[0].title, a);
    assert!(!ws.add_bookmark(&a, "duplicate"));
    assert!(ws.is_bookmarked_url(&a));
    assert!(!ws.is_bookmarked_current());
    ws.open_target(&a).unwrap();
    assert!(ws.is_bookmarked_current());
    assert!(!ws.toggle_bookmark_current());
    assert!(!ws.is_bookmarked_current());
    assert!(ws.toggle_bookmark_current());
    assert!(ws.is_bookmarked_current());

    assert!(!ws.remove_bookmark(99));
    assert_eq!(
        ws.open_bookmark(999),
        Err("invalid_bookmark_index".to_string())
    );
    assert!(ws.remove_bookmark(0));
    assert!(ws.bookmarks().is_empty());

    for i in 0..MAX_BOOKMARKS {
        assert!(ws.add_bookmark(&format!("https://example.com/{i}"), "title"));
    }
    assert_eq!(ws.bookmarks().len(), MAX_BOOKMARKS);
    assert!(!ws.add_bookmark("https://example.com/overflow", "overflow"));
}

#[test]
fn open_bookmark_navigates_and_about_bookmarks_remove_click_refreshes_in_place() {
    let pages = TempPages::new();
    let a = pages.write("bookmarked.html", &tiny_page("Saved Page", "<p>saved</p>"));
    let b = pages.write("keep.html", &tiny_page("Keep Page", "<p>keep</p>"));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    assert!(ws.add_bookmark(&a, "Alpha Saved"));
    assert!(ws.add_bookmark(&b, "Beta Keep"));

    ws.open_bookmark(0).unwrap();
    assert_eq!(ws.active_session().current_url(), a);

    ws.open_target("about:bookmarks").unwrap();
    assert_eq!(ws.active_session().current_url(), "about:bookmarks");
    assert_eq!(ws.active_session().status(), 200);
    assert!(ws.active_session().link_count() >= 4);

    let remove_matches = ws.active_session().find_in_page("Remove");
    assert_eq!(remove_matches.len(), 2);
    let r = remove_matches[0].rect;
    let back_before = ws.active_session().back_count();
    ws.viewport_click(
        r.x + r.w * 0.5,
        r.y + r.h * 0.5 - ws.active_session().scroll_y(),
    )
    .expect("click remove");
    assert_eq!(ws.bookmarks().len(), 1);
    assert_eq!(ws.bookmarks()[0].url, b);
    assert_eq!(ws.active_session().current_url(), "about:bookmarks");
    assert_eq!(ws.active_session().back_count(), back_before);
    assert_eq!(ws.active_session().find_in_page("Remove").len(), 1);
}

#[test]
fn history_is_newest_first_deduped_capped_and_clearable_from_page() {
    let pages = TempPages::new();
    let mut urls = Vec::new();
    for i in 0..(MAX_HISTORY_ENTRIES + 12) {
        urls.push(pages.write(
            &format!("h{i}.html"),
            &tiny_page(&format!("History Page {i}"), "<p>history</p>"),
        ));
    }
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    for url in &urls {
        ws.open_target(url).unwrap();
    }
    assert_eq!(ws.history().len(), MAX_HISTORY_ENTRIES);
    assert_eq!(ws.history()[0].url, urls[urls.len() - 1]);
    assert!(ws.history()[0].visit_seq > ws.history()[1].visit_seq);

    ws.select_space(1);
    let last_url = urls[urls.len() - 1].clone();
    ws.open_target(&last_url).unwrap();
    assert_eq!(ws.history().len(), MAX_HISTORY_ENTRIES); // consecutive dedupe
    assert_eq!(ws.history()[0].space_index, 1);
    assert_eq!(ws.history()[0].url, last_url);

    ws.open_target("about:history").unwrap();
    assert_eq!(ws.active_session().current_url(), "about:history");
    assert_eq!(ws.active_session().status(), 200);
    assert_eq!(ws.active_session().title(), "History — XINGTIAN Browser");
    assert!(ws.active_session().link_count() > MAX_HISTORY_ENTRIES);

    let clear = ws.active_session().find_in_page("Clear history");
    assert!(!clear.is_empty());
    let r = clear[0].rect;
    ws.viewport_click(
        r.x + r.w * 0.5,
        r.y + r.h * 0.5 - ws.active_session().scroll_y(),
    )
    .expect("click clear history");
    assert!(ws.history().is_empty());
    assert_eq!(ws.active_session().current_url(), "about:history");
    assert!(ws.log_lines().iter().any(|l| l == "history cleared"));

    let url_a = urls[0].clone();
    let url_b = urls[1].clone();
    for target in [&url_a, &url_b, &url_a, &url_b] {
        ws.open_target(target).unwrap();
    }
    assert_eq!(ws.history().len(), 2);
    assert_eq!(ws.history()[0].url, url_b);
    assert_eq!(ws.history()[1].url, url_a);
    assert!(ws.history()[0].visit_seq > ws.history()[1].visit_seq);

    for step in 0..urls.len() {
        let pick = &urls[(step * 37 + 17) % urls.len()];
        ws.open_target(pick).unwrap();
    }
    assert_eq!(ws.history().len(), MAX_HISTORY_ENTRIES);
    let unique_urls: std::collections::HashSet<&str> =
        ws.history().iter().map(|e| e.url.as_str()).collect();
    assert_eq!(unique_urls.len(), MAX_HISTORY_ENTRIES);

    ws.open_target(&url_a).unwrap();
    ws.open_target(&url_b).unwrap();
    ws.open_target(&url_a).unwrap();
    ws.open_target("about:history").unwrap();
    let links = ws.active_session().doc().links();
    assert_eq!(
        links.iter().filter(|(_, href, _)| href == &url_a).count(),
        1,
        "history page must list non-adjacently revisited A exactly once"
    );
    let entry_hrefs: Vec<&str> = links
        .iter()
        .map(|(_, href, _)| href.as_str())
        .filter(|href| {
            !matches!(
                *href,
                "about:clear-history" | "about:home" | "about:bookmarks"
            )
        })
        .collect();
    assert_eq!(entry_hrefs.len(), MAX_HISTORY_ENTRIES);
    assert_eq!(entry_hrefs[0], url_a);
    assert_eq!(entry_hrefs[1], url_b);
}

#[test]
fn generated_about_pages_survive_workspace_back_forward_and_reload() {
    let pages = TempPages::new();
    let a = pages.write("start.html", &tiny_page("Start Page", "<p>start</p>"));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_target(&a).unwrap();
    assert!(ws.add_bookmark(&a, "In History"));
    ws.open_target("about:history").unwrap();

    assert_eq!(ws.go_back(), Ok(true));
    assert_eq!(ws.active_session().current_url(), a);
    assert_eq!(ws.go_forward(), Ok(true));
    assert_eq!(ws.active_session().current_url(), "about:history");
    assert_eq!(ws.active_session().status(), 200);
    assert!(ws.active_session().title().contains("History"));
    ws.reload().unwrap();
    assert_eq!(ws.active_session().current_url(), "about:history");
    assert_eq!(ws.active_session().status(), 200);
}

#[test]
fn omnibox_classifies_urls_paths_loopback_and_queries() {
    assert_eq!(
        classify_omnibox_input("http://127.0.0.1:8080/x"),
        OmniboxResolution::Navigate("http://127.0.0.1:8080/x".to_string())
    );
    assert_eq!(
        classify_omnibox_input("localhost:8080/index.html"),
        OmniboxResolution::Navigate("http://localhost:8080/index.html".to_string())
    );
    assert_eq!(
        classify_omnibox_input("127.0.0.1:9000"),
        OmniboxResolution::Navigate("http://127.0.0.1:9000".to_string())
    );
    assert_eq!(
        classify_omnibox_input("rust browser"),
        OmniboxResolution::LocalSearch("rust browser".to_string())
    );
    assert_eq!(classify_omnibox_input("  \t "), OmniboxResolution::Empty);

    let pages = TempPages::new();
    let html_path = pages.root.join("local page.html");
    fs::write(&html_path, tiny_page("Local Path", "<p>local</p>")).unwrap();
    let classified = classify_omnibox_input(&html_path.to_string_lossy());
    match classified {
        OmniboxResolution::Navigate(u) => assert!(u.starts_with("file:///")),
        other => panic!("expected file Navigate, got {other:?}"),
    }

    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    assert_eq!(
        ws.open_omnibox("https://example.com"),
        Err("https_tls_unsupported_pure_std".to_string())
    );
    assert_eq!(ws.active_session().current_url(), "about:home");
    assert_eq!(ws.open_omnibox("  "), Err("empty_url".to_string()));
    assert_eq!(ws.last_error(), Some("empty_url"));
}

#[test]
fn omnibox_local_search_renders_grouped_links_and_supports_back_forward() {
    let pages = TempPages::new();
    let a = pages.write("guide-bookmark.html", &tiny_page("Guide Home", "<p>g</p>"));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    assert!(ws.add_bookmark(&a, "Guide Bookmark"));
    ws.open_target("about:guide").unwrap();

    ws.open_omnibox("guide").unwrap();
    assert!(ws
        .active_session()
        .current_url()
        .starts_with("about:search"));
    assert_eq!(ws.active_session().status(), 200);
    assert!(ws.active_session().link_count() >= 3);
    let text = ws
        .active_session()
        .doc()
        .text_content(ws.active_session().doc().body());
    assert!(text.contains("LoopbackOnly"), "text: {text}");
    assert!(text.contains("HTTPS"), "text: {text}");
    assert!(text.contains("Guide Bookmark"), "text: {text}");

    assert_eq!(ws.go_back(), Ok(true));
    assert_eq!(ws.active_session().current_url(), "about:guide");
    assert_eq!(ws.go_forward(), Ok(true));
    assert!(ws
        .active_session()
        .current_url()
        .starts_with("about:search"));
    assert_eq!(ws.active_session().status(), 200);

    let search_url = ws.active_session().current_url().to_string();
    assert_eq!(
        aiweb_core::url::Url::parse(&search_url)
            .unwrap()
            .to_url_string(),
        search_url
    );
}

#[test]
fn omnibox_suggestions_are_bounded_deduplicated_and_unicode_safe() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.add_bookmark("about:guide", "Guide Bookmark");
    ws.open_target("about:styles").unwrap();

    let suggestions = ws.omnibox_suggestions("guide");
    assert!(!suggestions.is_empty() && suggestions.len() <= 7);
    assert!(suggestions.iter().any(|s| s.kind == "search" && !s.is_url));
    assert!(suggestions.iter().any(|s| s.kind == "bookmark" && s.is_url));
    for (i, a) in suggestions.iter().enumerate() {
        assert!(!suggestions[i + 1..]
            .iter()
            .any(|b| a.is_url == b.is_url && a.detail == b.detail));
    }

    ws.omnibox_suggestions("中文 查询");
    assert!(!ws.omnibox_suggestions("中文").is_empty());
    let empty = ws.omnibox_suggestions("   ");
    assert!(empty.len() <= 7 && !empty.is_empty());
}

#[test]
fn find_in_page_wraps_scrolls_and_reports_texture_rects() {
    let pages = TempPages::new();
    let mut body = String::new();
    for i in 0..60 {
        body.push_str(&format!(
            "<p>Filler line {i} to push content below fold.</p>"
        ));
    }
    body.push_str("<p>Guide 链接 one</p><p>guide 链接 two</p><p>GUIDE three</p>");
    let url = pages.write("find.html", &tiny_page("Find Page", &body));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_target(&url).unwrap();

    ws.set_find_open(true);
    ws.set_find_query("guide");
    assert!(ws.find_open());
    assert_eq!(ws.find_matches_count(), 3);
    assert_eq!(ws.find_current_ordinal(), 1);
    assert!(ws.active_session().scroll_y() > 0.0);

    let rects = ws.find_texture_rects();
    assert_eq!(rects.iter().filter(|r| r.4).count(), 1);
    for (x, y, w, h, _) in &rects {
        assert!(*x >= 0.0 && *y >= 0.0);
        assert!(*x + *w <= PAGE_TEX_W as f32 + 0.01);
        assert!(*y + *h <= PAGE_TEX_H as f32 + 0.01);
    }

    ws.find_next();
    assert_eq!(ws.find_current_ordinal(), 2);
    ws.find_next();
    assert_eq!(ws.find_current_ordinal(), 3);
    ws.find_next();
    assert_eq!(ws.find_current_ordinal(), 1);
    ws.find_prev();
    assert_eq!(ws.find_current_ordinal(), 3);

    ws.set_find_query("链接");
    assert_eq!(ws.find_matches_count(), 2);

    ws.set_find_open(false);
    assert!(!ws.find_open());
    assert_eq!(ws.find_matches_count(), 0);
    assert_eq!(ws.find_current_ordinal(), 0);
    assert!(ws.find_texture_rects().is_empty());
    assert_eq!(ws.find_query(), "链接");

    ws.find_next();
    assert!(ws.find_open());
    assert_eq!(ws.find_matches_count(), 2);
}

#[test]
fn zoom_delegation_preserves_history_and_recomputes_find_rects() {
    let pages = TempPages::new();
    let body = (0..40)
        .map(|i| format!("<p>Zoom Guide paragraph {i}</p>"))
        .collect::<Vec<_>>()
        .join("");
    let url = pages.write("zoom.html", &tiny_page("Zoom Page", &body));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_target(&url).unwrap();
    ws.open_target("about:guide").unwrap();
    assert_eq!(ws.go_back(), Ok(true));
    assert_eq!(ws.active_session().current_url(), url);

    ws.set_find_query("Zoom Guide");
    let before = ws.find_texture_rects();
    assert!(!before.is_empty());
    let back_count = ws.active_session().back_count();
    assert_eq!(ws.zoom_in(), 110);
    assert_eq!(ws.zoom_percent(), 110);
    assert_eq!(ws.active_session().back_count(), back_count);
    assert!(ws.find_texture_rects().iter().any(|r| r.4));
    assert_eq!(ws.zoom_out(), 100);
    assert_eq!(ws.reset_zoom(), 100);
    assert_eq!(ws.active_session().back_count(), back_count);
}

#[test]
fn link_at_texture_and_activate_pin_at_work_and_validate_bounds() {
    let pages = TempPages::new();
    let a = pages.write(
        "links.html",
        &tiny_page(
            "Links Page",
            "<h1>Plain Heading</h1><p style=\"margin: 80px\">Spacer</p><p><a href=\"target.html\">Destination Link</a></p>",
        ),
    );
    let target = pages.write("target.html", &tiny_page("Target Page", "<p>arrived</p>"));
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_target(&a).unwrap();

    let link_rect = ws.active_session().find_in_page("Destination Link")[0].rect;
    let href = ws.link_at_texture(
        link_rect.x + link_rect.w * 0.5,
        link_rect.y + link_rect.h * 0.5 - ws.active_session().scroll_y(),
    );
    assert_eq!(href.as_deref(), Some(target.as_str()));

    let heading_rect = ws.active_session().find_in_page("Plain Heading")[0].rect;
    assert_eq!(
        ws.link_at_texture(
            heading_rect.x + heading_rect.w * 0.5,
            heading_rect.y + heading_rect.h * 0.5
        ),
        None
    );

    assert_eq!(ws.activate_pin_at(9999), Err("InvalidLocator".to_string()));
    let pin_idx = ws
        .pins()
        .iter()
        .position(|p| p.href.as_deref() == Some(target.as_str()))
        .expect("link pin present");
    ws.activate_pin_at(pin_idx).expect("activate link pin");
    assert_eq!(ws.active_session().current_url(), target);
}

#[test]
fn browser_session_caches_generated_pages_for_back_forward_reload() {
    let mut s = BrowserSession::new("gen-cache", PAGE_TEX_W as f32).unwrap();
    s.navigate_generated_html(
        "about:bookmarks",
        "<html><head><title>T</title></head><body>cached one</body></html>",
    )
    .unwrap();
    s.navigate("about:guide").unwrap();
    assert_eq!(s.go_back(), Ok(true));
    assert_eq!(s.current_url(), "about:bookmarks");
    assert_eq!(s.status(), 200);
    assert!(s.doc().text_content(s.doc().body()).contains("cached one"));
    s.load_generated_html(
        "about:bookmarks",
        "<html><head><title>T</title></head><body>cached two</body></html>",
    )
    .unwrap();
    s.reload().unwrap();
    assert!(s.doc().text_content(s.doc().body()).contains("cached two"));
    assert_eq!(s.go_forward(), Ok(true));
    assert_eq!(s.current_url(), "about:guide");

    let before_url = s.current_url().to_string();
    let before_back = s.back_count();
    assert_eq!(
        s.navigate("about:never-existed-xyz"),
        Err("unknown_about_page".to_string())
    );
    assert_eq!(s.current_url(), before_url);
    assert_eq!(s.back_count(), before_back);
}
