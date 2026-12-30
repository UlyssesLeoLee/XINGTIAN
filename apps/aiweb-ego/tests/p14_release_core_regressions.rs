//! v0.14.0 release core regressions: global history deduplication by URL,
//! `about:history` freshness and capacity bounds.

#[path = "../src/main.rs"]
mod app;

#[allow(unused_imports)]
use app::contract;
#[allow(unused_imports)]
use app::ego;

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::workspace::{local_path_to_file_url, BrowserWorkspace, MAX_HISTORY_ENTRIES};

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempPages {
    root: PathBuf,
}

impl TempPages {
    fn new() -> Self {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("xingtian-p14-rel-core-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp dir");
        Self { root }
    }

    fn write(&self, name: &str, title: &str) -> String {
        let path = self.root.join(name);
        let html =
            format!("<html><head><title>{title}</title></head><body><p>{title}</p></body></html>");
        fs::write(&path, html).expect("write temp page");
        local_path_to_file_url(&path.to_string_lossy())
    }
}

impl Drop for TempPages {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn history_href_counts(ws: &BrowserWorkspace, url: &str) -> usize {
    ws.active_session()
        .doc()
        .links()
        .into_iter()
        .filter(|(_, href, _)| href == url)
        .count()
}

fn history_entry_links(ws: &BrowserWorkspace) -> Vec<String> {
    const BANNER_HREFS: [&str; 3] = ["about:clear-history", "about:home", "about:bookmarks"];
    ws.active_session()
        .doc()
        .links()
        .into_iter()
        .map(|(_, href, _)| href)
        .filter(|href| !BANNER_HREFS.contains(&href.as_str()))
        .collect()
}

#[test]
fn history_dedupes_non_adjacent_visits_globally_and_updates_history_page() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    let a = "about:guide".to_string();
    let b = "about:styles".to_string();

    // A -> B -> A -> B must leave exactly [B, A] with newest first.
    ws.open_target(&a).unwrap();
    ws.open_target(&b).unwrap();
    ws.open_target(&a).unwrap();
    ws.open_target(&b).unwrap();
    assert_eq!(
        ws.history().len(),
        2,
        "non-adjacent repeats must not duplicate"
    );
    assert_eq!(ws.history()[0].url, b);
    assert_eq!(ws.history()[1].url, a);
    assert!(ws.history()[0].visit_seq > ws.history()[1].visit_seq);

    // Open about:history once (cached in session generated_pages), navigate away,
    // revisit A and B non-adjacently, then return via back/forward and reopen.
    ws.open_target("about:history").unwrap();
    ws.open_target(&a).unwrap();
    ws.open_target(&b).unwrap();
    ws.open_target(&a).unwrap();
    assert_eq!(
        ws.history()
            .iter()
            .map(|e| e.url.as_str())
            .collect::<Vec<_>>(),
        vec![a.as_str(), b.as_str()]
    );

    // Current entry is A; history back stack holds about:history, B before current A.
    assert_eq!(ws.go_back(), Ok(true));
    assert_eq!(ws.go_back(), Ok(true));
    assert_eq!(ws.go_back(), Ok(true));
    assert_eq!(ws.active_session().current_url(), "about:history");
    assert_eq!(
        history_href_counts(&ws, &a),
        1,
        "A must appear once on history page"
    );
    assert_eq!(
        history_href_counts(&ws, &b),
        1,
        "B must appear once on history page"
    );
    assert_eq!(history_entry_links(&ws), vec![a.clone(), b.clone()]);

    assert_eq!(ws.go_forward(), Ok(true));
    assert_eq!(ws.active_session().current_url(), a);
    ws.reload().unwrap();
    assert_eq!(ws.active_session().current_url(), a);

    // Reopen history page explicitly and verify rendered link order matches model.
    ws.open_target("about:history").unwrap();
    assert_eq!(history_href_counts(&ws, &a), 1);
    assert_eq!(history_entry_links(&ws), vec![a, b]);
}

#[test]
fn history_non_adjacent_revisits_stay_capped_at_200_without_duplicates() {
    let pages = TempPages::new();
    let total = MAX_HISTORY_ENTRIES + 40;
    let urls: Vec<String> = (0..total)
        .map(|i| pages.write(&format!("p{i}.html"), &format!("Page {i}")))
        .collect();

    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    // Seed history beyond capacity, then revisit old URLs in non-adjacent order.
    for url in &urls {
        ws.open_target(url).unwrap();
    }
    let mut last_opened = String::new();
    for round in 0..3 {
        for step in 0..total {
            let idx = (step * 37 + round * 11) % total;
            ws.open_target(&urls[idx]).unwrap();
            last_opened = urls[idx].clone();
        }
    }

    assert_eq!(ws.history().len(), MAX_HISTORY_ENTRIES);
    let unique: HashSet<&str> = ws.history().iter().map(|e| e.url.as_str()).collect();
    assert_eq!(
        unique.len(),
        MAX_HISTORY_ENTRIES,
        "history URLs must be unique"
    );
    assert_eq!(ws.history()[0].url, last_opened);
    assert!(ws
        .history()
        .windows(2)
        .all(|w| w[0].visit_seq > w[1].visit_seq));

    ws.open_target("about:history").unwrap();
    let entry_links = history_entry_links(&ws);
    assert_eq!(entry_links.len(), MAX_HISTORY_ENTRIES);
    assert_eq!(
        entry_links,
        ws.history()
            .iter()
            .map(|e| e.url.clone())
            .collect::<Vec<_>>()
    );
}
