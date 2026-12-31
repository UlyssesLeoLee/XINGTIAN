use super::util::parse_element_ref;
use super::*;
use crate::headless_json::JsonValue;
use aiweb_core::html::HtmlDocument;
use std::sync::Arc;

#[test]
fn css_subset_matches_combinators_and_order() {
    let doc = HtmlDocument::parse(
        r#"<html><body>
            <div id="top" class="box main" data-kind="outer">
              <p class="item">first</p>
              <div class="box inner"><p class="item" data-v="yes">second</p></div>
              <span id="s1" class="item">span one</span>
            </div>
            <p id="direct">outside</p>
            </body></html>"#,
    );
    assert_eq!(selector_query(&doc, "p", 10).unwrap().len(), 3);
    let element_count = (0..doc.nodes.len())
        .filter(|i| doc.tag_name(*i).is_some())
        .count();
    assert_eq!(selector_query(&doc, "*", 100).unwrap().len(), element_count);
    let child = selector_query(&doc, "div > p.item", 10).unwrap();
    assert_eq!(child.len(), 2, "direct child combinator excludes nested p");
    assert_eq!(selector_query(&doc, "#top > p.item", 10).unwrap().len(), 1);
    assert_eq!(selector_query(&doc, "#top p.item", 10).unwrap().len(), 2);
    assert_eq!(
        selector_query(&doc, "#top > span.item", 10).unwrap().len(),
        1
    );
    assert_eq!(
        selector_query(&doc, "div.box.main[data-kind='outer'] > #s1", 10)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        selector_query(&doc, "[data-v=yes]", 10).unwrap(),
        selector_query(&doc, "[data-v='yes']", 10).unwrap()
    );
    assert_eq!(selector_query(&doc, "[data-v='yes']", 10).unwrap().len(), 1);
    // Document order + dedup across comma groups, plus max_items truncation.
    let both = selector_query(&doc, "p, .item", 10).unwrap();
    let mut sorted = both.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(both, sorted, "comma group union deduplicated in pre-order");
    assert_eq!(selector_query(&doc, "p", 2).unwrap().len(), 2);
    assert!(selector_query(&doc, "p", 0).unwrap().is_empty());
}

#[test]
fn css_subset_rejects_pseudo_and_invalid_syntax() {
    let doc = HtmlDocument::parse("<html><body><p>a</p><div><p>b</p></div></body></html>");
    for bad in [
        "p:first-child",
        "p:last-child",
        "p:nth-child(2)",
        "a:hover",
        "div::before",
        ":root",
        "div >",
        "> div",
        "div + p",
        "div ~ p",
        "div,,p",
        "[unclosed",
        "p.foo-bar:has(div)",
    ] {
        assert!(
            selector_query(&doc, bad, 10).is_err(),
            "expected Err for '{bad}'"
        );
    }
}

#[test]
fn element_ref_parser_strict() {
    assert_eq!(parse_element_ref("e12-34").unwrap(), (12, 34));
    assert!(parse_element_ref("x1-2").is_err());
    assert!(parse_element_ref("e1").is_err());
    assert!(parse_element_ref("e-3").is_err());
    assert!(parse_element_ref("e1-a").is_err());
}

#[test]
fn poisoned_session_and_directory_mutexes_recover() {
    let pool = HeadlessPool::new();
    pool.execute(
        "session_create",
        &JsonValue::obj(vec![("session_id".to_string(), JsonValue::str("poison_s"))]),
    )
    .unwrap();
    let slot = pool.lookup_slot("poison_s").unwrap();
    // Poison the session mutex deliberately by panicking while holding its guard.
    let s = Arc::clone(&slot);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _guard = s.lock();
        panic!("deliberate poison inside session lock");
    }));
    assert!(r.is_err());
    assert!(slot.entry.is_poisoned());
    // Subsequent execute recovers via poison-tolerant lock helper.
    let info = pool
        .execute(
            "session_info",
            &JsonValue::obj(vec![("session_id".to_string(), JsonValue::str("poison_s"))]),
        )
        .unwrap();
    assert_eq!(
        info.get("session_id").and_then(JsonValue::as_str),
        Some("poison_s")
    );

    // Poison directory mutex too and verify directory operations still work.
    let p2 = pool.clone();
    let r2 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _guard = p2.inner.directory.lock().unwrap();
        panic!("deliberate poison inside directory lock");
    }));
    assert!(r2.is_err());
    let list = pool
        .execute("session_list", &JsonValue::Object(Vec::new()))
        .unwrap();
    assert_eq!(list.get("count").and_then(JsonValue::as_u64), Some(1));
}
