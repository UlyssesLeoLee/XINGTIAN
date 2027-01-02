//! P22-01 integration tests: native HTML Comment / DocumentFragment nodes,
//! arena-stable DOM tree/attribute/serialization/live-value APIs, layout invariance
//! and BrowserSession compatibility.

use aiweb_core::browser::BrowserSession;
use aiweb_core::css::Stylesheet;
use aiweb_core::html::{HtmlDocument, NodeId, NodeKind};
use aiweb_core::layout::{layout_document, InteractiveKind, LayoutResult, PaintItem, Rect};

type InteractiveSummary = (Rect, String, Option<String>, InteractiveKind);

fn layout_summary(l: &LayoutResult) -> (f32, Vec<PaintItem>, Vec<InteractiveSummary>) {
    let mut inter: Vec<InteractiveSummary> = l
        .interactives
        .iter()
        .map(|r| (r.rect, r.label.clone(), r.href.clone(), r.kind))
        .collect();
    inter.sort_by(|a, b| {
        a.0.x
            .partial_cmp(&b.0.x)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(
                a.0.y
                    .partial_cmp(&b.0.y)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
    });
    (l.content_height, l.paint_items.clone(), inter)
}

#[test]
fn ssr_comment_markers_parse_as_native_comment_nodes() {
    let doc = HtmlDocument::parse(
        r#"<!--top--><div><!--$--><span>SSR ready</span><!--/$--><!--$?--><!--$!--></div>"#,
    );
    let div = doc.elements_by_tag("div")[0];
    assert_eq!(doc.node_type(doc.root), Some(9));
    assert_eq!(doc.node_name(doc.root).as_deref(), Some("#document"));
    assert_eq!(doc.node_value(doc.root), None);

    let kids = doc.child_nodes(div);
    assert_eq!(kids.len(), 5, "expected 4 comments + span: {kids:?}");
    let expected_data = ["$", "/$", "$?", "$!"];
    let comments: Vec<NodeId> = kids
        .iter()
        .copied()
        .filter(|&k| doc.node_type(k) == Some(8))
        .collect();
    assert_eq!(comments.len(), 4);
    for (c, expected) in comments.iter().zip(expected_data) {
        assert_eq!(doc.node_name(*c).as_deref(), Some("#comment"));
        assert_eq!(doc.tag_name(*c), None);
        assert_eq!(doc.parent(*c), Some(div));
        assert_eq!(doc.data(*c), Some(expected));
        assert_eq!(doc.node_value(*c).as_deref(), Some(expected));
        assert_eq!(doc.text_content(*c), expected, "comment.textContent = data");
        assert!(matches!(doc.node(*c).kind, NodeKind::Comment(_)));
    }
    assert_eq!(doc.text_content(div), "SSR ready");
    assert_eq!(doc.text_content(doc.child_at(div, 1).unwrap()), "SSR ready");

    let root_comments: Vec<NodeId> = doc
        .child_nodes(doc.root)
        .into_iter()
        .filter(|&c| doc.node_type(c) == Some(8))
        .collect();
    assert_eq!(root_comments.len(), 1);
    assert_eq!(doc.data(root_comments[0]), Some("top"));
}

#[test]
fn comments_separate_adjacent_text_eof_unclosed_and_rawtext_safe() {
    let doc =
        HtmlDocument::parse("<p>a<!--sep-->b</p><script>var s='<!--not a comment-->';</script>");
    let p = doc.elements_by_tag("p")[0];
    let pk = doc.child_nodes(p);
    assert_eq!(pk.len(), 3);
    assert_eq!(doc.node_type(pk[0]), Some(3));
    assert_eq!(doc.node_type(pk[1]), Some(8));
    assert_eq!(doc.node_type(pk[2]), Some(3));
    assert_eq!(doc.text_content(p), "ab");

    let script = doc.elements_by_tag("script")[0];
    assert_eq!(doc.child_count(script), 1);
    assert_eq!(doc.node_type(doc.child_at(script, 0).unwrap()), Some(3));
    assert_eq!(doc.text_content(script), "var s='<!--not a comment-->';");
    assert_eq!(
        doc.outer_html(script).unwrap(),
        "<script>var s='<!--not a comment-->';</script>"
    );

    let unclosed = HtmlDocument::parse("<body>x<!--unclosed & <b>data");
    let comments: Vec<&str> = unclosed
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            NodeKind::Comment(d) => Some(d.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(comments, vec!["unclosed & <b>data"]);
    assert_eq!(unclosed.elements_by_tag("b").len(), 0);
}

#[test]
fn outline_and_title_exclude_comment_content() {
    let doc = HtmlDocument::parse(
        "<html><head><title>Doc</title></head><body><!--secret-body-comment--><p>Hello<!--hidden-word--> world</p><a href='https://example.invalid/'>Link<!--anchor-comment--></a></body></html>",
    );
    assert_eq!(doc.title, "Doc");
    // `<title>`/`<textarea>` escapable raw text remains unchanged: markup-like text inside is text.
    let raw_title = HtmlDocument::parse("<title>A<!--b--></title><textarea>X<!--y--></textarea>");
    assert_eq!(raw_title.title, "A<!--b-->");
    let ta = raw_title.elements_by_tag("textarea")[0];
    assert_eq!(raw_title.child_count(ta), 1);
    assert_eq!(
        raw_title.node_type(raw_title.first_child(ta).unwrap()),
        Some(3)
    );
    let outline = doc.to_outline_text(10_000);
    assert!(outline.contains("Hello world"), "{outline}");
    assert!(outline.contains("Link"), "{outline}");
    assert!(!outline.contains("hidden-word"), "{outline}");
    assert!(!outline.contains("anchor-comment"), "{outline}");
    assert!(!outline.contains("secret-title"), "{outline}");
}

#[test]
fn layout_ignores_comments_producing_identical_boxes_and_paint() {
    let with_comments = r#"<style>.box { display: block; padding: 4px; color: #112233; } a { display: inline; }</style>
        <div class="box"><!--$--><p>Alpha <b>beta</b><!--mid--> gamma</p><!--/$--><a href="https://example.invalid/x">Go</a></div>"#;
    let without_comments = r#"<style>.box { display: block; padding: 4px; color: #112233; } a { display: inline; }</style>
        <div class="box"><p>Alpha <b>beta</b> gamma</p><a href="https://example.invalid/x">Go</a></div>"#;
    let d1 = HtmlDocument::parse(with_comments);
    let d2 = HtmlDocument::parse(without_comments);
    assert!(d1
        .nodes
        .iter()
        .any(|n| matches!(n.kind, NodeKind::Comment(_))));
    let l1 = layout_document(&d1, &Stylesheet::from_html_styles(&d1), 800.0);
    let l2 = layout_document(&d2, &Stylesheet::from_html_styles(&d2), 800.0);
    assert_eq!(layout_summary(&l1), layout_summary(&l2));

    // DocumentFragment placed as a child node in layout walks its children.
    let mut manual = HtmlDocument::parse("<div><span>A</span><span>C</span></div>");
    let mdiv = manual.elements_by_tag("div")[0];
    let frag = manual.create_document_fragment().unwrap();
    let mid_span = manual.create_element("span").unwrap();
    let mid_txt = manual.create_text_node("B").unwrap();
    manual.append_child(mid_span, mid_txt).unwrap();
    // Place fragment manually into arena linkage to exercise layout's DocumentFragment arm.
    manual.nodes[mdiv].children.insert(1, frag);
    manual.nodes[frag].parent = Some(mdiv);
    manual.nodes[frag].children.push(mid_span);
    manual.nodes[mid_span].parent = Some(frag);
    let l_manual = layout_document(&manual, &Stylesheet::parse(""), 800.0);
    let l_flat = layout_document(
        &HtmlDocument::parse("<div><span>A</span><span>B</span><span>C</span></div>"),
        &Stylesheet::parse(""),
        800.0,
    );
    assert_eq!(l_manual.paint_items, l_flat.paint_items);
    assert_eq!(l_manual.content_height, l_flat.content_height);
}

#[test]
fn browser_session_loads_comments_snapshot_and_links_work() {
    let mut s = BrowserSession::new("p22-comments", 1024.0).expect("session");
    s.navigate_generated_html(
        "about:blank#x",
        "<html><body><!--$?--><p>Visible paragraph</p><!--/$--><a href=\"https://example.invalid/docs\">Docs<!--link-comment--></a><button>Click</button></body></html>",
    )
    .expect("navigate");
    let comment_count = s
        .doc()
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Comment(_)))
        .count();
    assert_eq!(comment_count, 3);
    assert_eq!(s.doc().links().len(), 1);
    assert_eq!(s.doc().links()[0].2, "Docs");
    let interactives_before = s.layout().interactives.len();
    assert!(interactives_before >= 2);
    let snap = s.take_snapshot("full").expect("snapshot");
    assert_eq!(snap.refs.len(), interactives_before);
    assert!(snap.text_summary.contains("Visible paragraph"));
    assert!(snap.text_summary.contains("Docs"));
    assert!(!snap.text_summary.contains("link-comment"));
}

#[test]
fn create_factories_detached_names_types_and_node_cap() {
    let mut doc = HtmlDocument::parse("<body></body>");
    let el = doc.create_element("My-Widget:x_y").unwrap();
    assert_eq!(doc.tag_name(el), Some("my-widget:x_y"));
    assert_eq!(doc.node_type(el), Some(1));
    assert_eq!(doc.node_name(el).as_deref(), Some("MY-WIDGET:X_Y"));
    assert_eq!(doc.parent(el), None);
    assert!(!doc.is_connected(el));
    assert_eq!(doc.node_value(el), None);

    let text = doc.create_text_node("hello").unwrap();
    assert_eq!(doc.node_type(text), Some(3));
    assert_eq!(doc.node_name(text).as_deref(), Some("#text"));
    assert_eq!(doc.node_value(text).as_deref(), Some("hello"));
    assert_eq!(doc.data(text), Some("hello"));
    assert_eq!(doc.parent(text), None);

    let comment = doc.create_comment("note").unwrap();
    assert_eq!(doc.node_type(comment), Some(8));
    assert_eq!(doc.node_name(comment).as_deref(), Some("#comment"));
    assert_eq!(doc.data(comment), Some("note"));

    let frag = doc.create_document_fragment().unwrap();
    assert_eq!(doc.node_type(frag), Some(11));
    assert_eq!(doc.node_name(frag).as_deref(), Some("#document-fragment"));
    assert_eq!(doc.parent(frag), None);
    assert!(!doc.is_connected(frag));

    for bad in ["", "1div", "-div", "div span", "div<", "é"] {
        assert_eq!(
            doc.create_element(bad).unwrap_err(),
            "dom_invalid_tag_name",
            "tag {bad:?} must be rejected"
        );
    }

    // Arena cap: fill remaining slots with detached comments; create must fail atomically.
    while doc.nodes.len() < 50_000 {
        doc.create_comment("").expect("fill below cap");
    }
    assert_eq!(doc.nodes.len(), 50_000);
    assert_eq!(
        doc.create_comment("overflow").unwrap_err(),
        "dom_node_cap_exceeded"
    );
    assert_eq!(
        doc.create_element("div").unwrap_err(),
        "dom_node_cap_exceeded"
    );
    assert_eq!(doc.nodes.len(), 50_000);
}

#[test]
fn append_insert_moves_forward_backward_and_cross_parent() {
    let mut doc = HtmlDocument::parse("<div><i id='a'>a</i><i id='b'>b</i><i id='c'>c</i><i id='d'>d</i></div><section></section>");
    let p = doc.elements_by_tag("div")[0];
    let q = doc.elements_by_tag("section")[0];
    let a = doc.find_by_id("a").unwrap();
    let b = doc.find_by_id("b").unwrap();
    let c = doc.find_by_id("c").unwrap();
    let d = doc.find_by_id("d").unwrap();

    // Forward move: `a` moves immediately before `d` -> [b, c, a, d].
    doc.insert_before(p, a, Some(d)).unwrap();
    assert_eq!(doc.child_nodes(p), vec![b, c, a, d]);
    // Backward move: `d` moves immediately before `b` -> [d, b, c, a].
    doc.insert_before(p, d, Some(b)).unwrap();
    assert_eq!(doc.child_nodes(p), vec![d, b, c, a]);
    // `r == child` is a no-op.
    doc.insert_before(p, c, Some(c)).unwrap();
    assert_eq!(doc.child_nodes(p), vec![d, b, c, a]);
    // append_child moves existing child to end -> [d, b, c, a] (already end) and then move d -> end.
    doc.append_child(p, d).unwrap();
    assert_eq!(doc.child_nodes(p), vec![b, c, a, d]);
    // Cross-parent move updates both parent.children and child.parent.
    doc.append_child(q, c).unwrap();
    assert_eq!(doc.child_nodes(p), vec![b, a, d]);
    assert_eq!(doc.child_nodes(q), vec![c]);
    assert_eq!(doc.parent(c), Some(q));
    assert_eq!(doc.parent(a), Some(p));
    assert!(doc.is_connected(c));
}

#[test]
fn remove_child_detaches_without_renumbering_and_rejects_wrong_parent() {
    let mut doc =
        HtmlDocument::parse("<div><span id='s1'><b>deep</b></span><span id='s2'>two</span></div>");
    let p = doc.elements_by_tag("div")[0];
    let s1 = doc.find_by_id("s1").unwrap();
    let s2 = doc.find_by_id("s2").unwrap();
    let b = doc.elements_by_tag("b")[0];
    let arena_len = doc.nodes.len();

    // Wrong parent rejected without state change.
    assert_eq!(doc.remove_child(s2, s1).unwrap_err(), "dom_not_a_child");
    assert_eq!(doc.child_nodes(p), vec![s1, s2]);
    assert_eq!(doc.parent(s1), Some(p));

    assert_eq!(doc.remove_child(p, s1).unwrap(), s1);
    assert_eq!(doc.nodes.len(), arena_len, "arena is never compacted");
    assert_eq!(doc.parent(s1), None);
    assert!(!doc.is_connected(s1));
    assert_eq!(doc.parent(s2), Some(p));
    assert_eq!(
        doc.parent(b),
        Some(s1),
        "subtree below detached root intact"
    );
    assert_eq!(doc.node(s2).id, s2, "other NodeIds stable");
    assert_eq!(doc.child_nodes(s1), doc.node(s1).children);
    assert!(doc.contains(s1, b));
    assert!(!doc.contains(p, s1));
    assert!(!doc.contains(p, b));
    assert_eq!(doc.next_sibling(s1), None);
    assert_eq!(doc.previous_sibling(s1), None);
    assert_eq!(
        doc.outer_html(s1).unwrap(),
        "<span id=\"s1\"><b>deep</b></span>"
    );
}

#[test]
fn fragment_expansion_append_and_insert_before() {
    let mut doc = HtmlDocument::parse("<div><u>first</u><u>last</u></div>");
    let p = doc.elements_by_tag("div")[0];
    let first = doc.elements_by_tag("u")[0];
    let last = doc.elements_by_tag("u")[1];
    let frag = doc.create_document_fragment().unwrap();
    let e1 = doc.create_element("em").unwrap();
    let c1 = doc.create_comment("in-frag").unwrap();
    let t1 = doc.create_text_node("tail").unwrap();
    doc.append_child(frag, e1).unwrap();
    doc.append_child(frag, c1).unwrap();
    doc.append_child(frag, t1).unwrap();
    assert_eq!(doc.child_count(frag), 3);

    // insert_before fragment before `last` -> [first, e1, c1, t1, last].
    assert_eq!(doc.insert_before(p, frag, Some(last)).unwrap(), frag);
    assert_eq!(doc.child_nodes(p), vec![first, e1, c1, t1, last]);
    assert!(
        doc.child_nodes(frag).is_empty(),
        "fragment children moved out"
    );
    assert_eq!(doc.parent(frag), None, "fragment itself stays detached");
    assert!(!doc.is_connected(frag));
    for child in [e1, c1, t1] {
        assert_eq!(doc.parent(child), Some(p));
        assert!(doc.is_connected(child));
    }
    assert_eq!(doc.node_type(c1), Some(8), "comment kind preserved");

    // append fragment at end.
    let frag2 = doc.create_document_fragment().unwrap();
    let e2 = doc.create_element("b").unwrap();
    doc.append_child(frag2, e2).unwrap();
    doc.append_child(p, frag2).unwrap();
    assert_eq!(doc.last_child(p), Some(e2));
    assert_eq!(doc.parent(frag2), None);
}

#[test]
fn hierarchy_cycle_document_noncontainer_and_depth_rejections() {
    let mut doc = HtmlDocument::parse("<div id='outer'><div id='inner'></div></div><p>text</p>");
    let outer = doc.find_by_id("outer").unwrap();
    let inner = doc.find_by_id("inner").unwrap();
    let p_text = doc.elements_by_tag("p")[0];
    let text_node = doc.first_child(p_text).unwrap();

    assert_eq!(
        doc.append_child(inner, outer).unwrap_err(),
        "dom_hierarchy_cycle"
    );
    assert_eq!(
        doc.append_child(outer, outer).unwrap_err(),
        "dom_hierarchy_cycle"
    );
    assert_eq!(
        doc.append_child(outer, doc.root).unwrap_err(),
        "dom_hierarchy_document_child"
    );
    assert_eq!(
        doc.append_child(outer, 0).unwrap_err(),
        "dom_hierarchy_document_child"
    );
    assert_eq!(
        doc.append_child(text_node, outer).unwrap_err(),
        "dom_parent_not_container"
    );
    assert_eq!(
        doc.insert_before(outer, inner, Some(p_text)).unwrap_err(),
        "dom_reference_not_child"
    );
    assert_eq!(
        doc.insert_before(outer, outer, None).unwrap_err(),
        "dom_hierarchy_cycle"
    );
    // All failed ops left tree untouched.
    assert!(doc.parent(outer).is_some());
    assert_eq!(doc.parent(inner), Some(outer));

    // Depth guard: build chain until MAX_DEPTH (512 chain nodes) and verify next rejected.
    let chain_root = doc.create_element("div").unwrap();
    let mut cur = chain_root;
    loop {
        let next = doc.create_element("div").unwrap();
        match doc.append_child(cur, next) {
            Ok(_) => cur = next,
            Err(e) => {
                assert_eq!(e, "dom_depth_cap_exceeded");
                break;
            }
        }
    }
    // Attaching the 512-node chain under root Document (chain len 1) also exceeds MAX_DEPTH.
    assert_eq!(
        doc.append_child(doc.root, chain_root).unwrap_err(),
        "dom_depth_cap_exceeded"
    );
    assert_eq!(doc.parent(chain_root), None);
    assert!(doc.is_connected(outer));
}

#[test]
fn replace_child_returns_detached_old_and_handles_same_parent_shifts() {
    let mut doc =
        HtmlDocument::parse("<div><b id='one'>1</b><b id='two'>2</b><b id='three'>3</b></div>");
    let p = doc.elements_by_tag("div")[0];
    let one = doc.find_by_id("one").unwrap();
    let two = doc.find_by_id("two").unwrap();
    let three = doc.find_by_id("three").unwrap();

    // new_child earlier sibling in same parent: [one, two, three] replace three with one -> [two, one].
    assert_eq!(doc.replace_child(p, one, three).unwrap(), three);
    assert_eq!(doc.child_nodes(p), vec![two, one]);
    assert_eq!(doc.parent(three), None);
    assert_eq!(doc.parent(one), Some(p));

    // Self replace no-op.
    assert_eq!(doc.replace_child(p, one, one).unwrap(), one);
    assert_eq!(doc.child_nodes(p), vec![two, one]);

    // Cross-parent new child.
    let fresh = doc.create_element("u").unwrap();
    doc.set_attribute(fresh, "id", "fresh").unwrap();
    assert_eq!(doc.replace_child(p, fresh, two).unwrap(), two);
    assert_eq!(doc.child_nodes(p), vec![fresh, one]);
    assert_eq!(doc.parent(two), None);
    assert_eq!(doc.parent(fresh), Some(p));
    assert_eq!(
        doc.replace_child(p, fresh, doc.root).unwrap_err(),
        "dom_not_a_child"
    );
}

#[test]
fn clone_node_deep_shallow_preserves_comments_attrs_and_dirty_values() {
    let mut doc = HtmlDocument::parse(
        r#"<div class="c" data-k="v"><span>hi</span><!--orig-comment--><input id="inp" value="init"></div>"#,
    );
    let src = doc.elements_by_tag("div")[0];
    let inp = doc.find_by_id("inp").unwrap();
    doc.set_input_value(inp, "user-typed").unwrap();

    let deep = doc.clone_node(src, true).unwrap();
    assert_ne!(deep, src);
    assert_eq!(doc.parent(deep), None);
    assert!(!doc.is_connected(deep));
    assert_eq!(doc.outer_html(deep).unwrap(), doc.outer_html(src).unwrap());
    let deep_comments: Vec<NodeId> = doc
        .child_nodes(deep)
        .into_iter()
        .filter(|&c| doc.node_type(c) == Some(8))
        .collect();
    assert_eq!(deep_comments.len(), 1);
    assert_eq!(doc.data(deep_comments[0]), Some("orig-comment"));

    let deep_inputs = collect_descendants_tag(&doc, deep, "input");
    assert_eq!(deep_inputs.len(), 1);
    let deep_inp = deep_inputs[0];
    assert_eq!(doc.input_value(deep_inp).as_deref(), Some("user-typed"));

    // Later mutations on source do not affect clone and vice versa.
    doc.set_input_value(inp, "changed-after-clone").unwrap();
    doc.set_attribute(src, "class", "mutated").unwrap();
    doc.set_text_content(doc.child_at(src, 0).unwrap(), "changed span")
        .unwrap();
    assert_eq!(doc.input_value(deep_inp).as_deref(), Some("user-typed"));
    assert_eq!(doc.get_attribute(deep, "class").unwrap(), "c");
    assert!(doc.outer_html(deep).unwrap().contains("<span>hi</span>"));

    let shallow = doc.clone_node(src, false).unwrap();
    assert_eq!(doc.parent(shallow), None);
    assert_eq!(doc.child_count(shallow), 0);
    assert_eq!(doc.attribute_count(shallow), doc.attribute_count(src));
    assert_eq!(
        doc.outer_html(shallow).unwrap(),
        r#"<div class="mutated" data-k="v"></div>"#
    );

    let frag = doc.create_document_fragment().unwrap();
    let fc = doc.create_comment("fc").unwrap();
    doc.append_child(frag, fc).unwrap();
    let frag_clone = doc.clone_node(frag, true).unwrap();
    assert_eq!(doc.node_type(frag_clone), Some(11));
    assert_eq!(doc.outer_html(frag_clone).unwrap(), "<!--fc-->");
}

fn collect_descendants_tag(doc: &HtmlDocument, root: NodeId, tag: &str) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if doc.tag_name(cur) == Some(tag) {
            out.push(cur);
        }
        if let Some(n) = doc.nodes.get(cur) {
            stack.extend(n.children.iter().rev().copied());
        }
    }
    out
}

#[test]
fn attributes_order_live_named_node_map_and_name_validation() {
    let mut doc = HtmlDocument::parse("<div></div><!--c-->");
    let el = doc.elements_by_tag("div")[0];
    let comment = doc
        .nodes
        .iter()
        .position(|n| matches!(n.kind, NodeKind::Comment(_)))
        .unwrap();

    doc.set_attribute(el, "B", "1").unwrap();
    doc.set_attribute(el, "A", "first").unwrap();
    doc.set_attribute(el, "c", "3").unwrap();
    assert_eq!(doc.get_attribute_names(el), vec!["b", "a", "c"]);
    assert_eq!(doc.attribute_count(el), 3);

    // Overwrite in place keeps original position.
    doc.set_attribute(el, "A", "second").unwrap();
    assert_eq!(doc.get_attribute_names(el), vec!["b", "a", "c"]);
    assert_eq!(
        doc.attribute_at(el, 1),
        Some(("a".to_string(), "second".to_string()))
    );

    // Live NamedNodeMap index shifts immediately after removal.
    assert!(doc.remove_attribute(el, "B").unwrap());
    assert_eq!(doc.get_attribute(el, "b"), None);
    assert!(!doc.has_attribute(el, "B"));
    assert_eq!(
        doc.attribute_at(el, 0),
        Some(("a".to_string(), "second".to_string()))
    );
    assert_eq!(
        doc.attribute_at(el, 1),
        Some(("c".to_string(), "3".to_string()))
    );
    assert_eq!(doc.attribute_at(el, 2), None);
    assert!(!doc.remove_attribute(el, "absent").unwrap());
    assert_eq!(doc.attribute_count(el), 2);

    for bad in [
        "", "a b", "a=b", "a>b", "a/b", "a\0b", "a\tb", "a\nb", "\u{1}bad",
    ] {
        assert_eq!(
            doc.set_attribute(el, bad, "x").unwrap_err(),
            "dom_invalid_attribute_name",
            "{bad:?} should be invalid"
        );
    }
    assert_eq!(
        doc.attribute_count(el),
        2,
        "invalid sets left attrs unchanged"
    );
    assert!(doc.set_attribute(comment, "k", "v").is_err());
    assert!(doc.remove_attribute(comment, "k").is_err());
    assert!(doc.set_attribute(usize::MAX, "k", "v").is_err());
}

#[test]
fn live_input_value_dirty_flag_vs_default_value_semantics() {
    let mut doc = HtmlDocument::parse(r#"<input id="t" value="init"><div id="d"></div>"#);
    let input = doc.find_by_id("t").unwrap();
    assert_eq!(doc.input_value(input).as_deref(), Some("init"));
    assert_eq!(doc.default_value(input).as_deref(), Some("init"));

    doc.set_input_value(input, "typed").unwrap();
    assert_eq!(doc.input_value(input).as_deref(), Some("typed"));
    assert_eq!(doc.get_attribute(input, "value"), Some("init"));
    assert_eq!(doc.default_value(input).as_deref(), Some("init"));

    // Changing HTML attribute updates defaultValue but NOT dirty live value.
    doc.set_attribute(input, "value", "new-default").unwrap();
    assert_eq!(doc.default_value(input).as_deref(), Some("new-default"));
    assert_eq!(doc.input_value(input).as_deref(), Some("typed"));

    let exact = "x".repeat(65_536);
    doc.set_input_value(input, &exact).unwrap();
    assert_eq!(doc.input_value(input).as_deref(), Some(exact.as_str()));
    let over = "x".repeat(65_537);
    assert_eq!(
        doc.set_input_value(input, &over).unwrap_err(),
        "dom_value_too_large"
    );
    assert_eq!(doc.input_value(input).as_deref(), Some(exact.as_str()));

    let div = doc.find_by_id("d").unwrap();
    assert_eq!(
        doc.input_value(div),
        None,
        "Element without dirty/value attr -> None"
    );
    assert_eq!(doc.default_value(div), None);
    assert_eq!(doc.input_value(doc.root), None, "non-Element -> None");
    assert!(doc.set_input_value(doc.root, "x").is_err());
    assert!(doc.set_input_value(usize::MAX, "x").is_err());
}

#[test]
fn serialization_escapes_void_rawtext_and_literal_comments() {
    let mut doc = HtmlDocument::parse(
        r#"<div title="a&quot;b&amp;c&lt;d">x&amp;y&lt;z&gt;<!--raw & <tag>--><br><input value="v"><script>if (a < b && c > d) x();</script><style>a > b { color: red; }</style></div>"#,
    );
    let div = doc.elements_by_tag("div")[0];
    let html = doc.outer_html(div).unwrap();
    assert!(
        html.starts_with(r#"<div title="a&quot;b&amp;c&lt;d">"#),
        "{html}"
    );
    assert!(html.contains("x&amp;y&lt;z&gt;"), "{html}");
    assert!(html.contains("<!--raw & <tag>-->"), "{html}");
    assert!(html.contains("<br><input value=\"v\"><script>"), "{html}");
    assert!(!html.contains("</br>"));
    assert!(!html.contains("</input>"));
    assert!(
        html.contains("<script>if (a < b && c > d) x();</script>"),
        "{html}"
    );
    assert!(
        html.contains("<style>a > b { color: red; }</style>"),
        "{html}"
    );
    assert!(html.ends_with("</div>"));

    // Void tags ignore manually attached children in serialization.
    let input = doc.elements_by_tag("input")[0];
    let extra = doc.create_text_node("SHOULD_NOT_RENDER").unwrap();
    doc.append_child(input, extra).unwrap();
    assert_eq!(doc.outer_html(input).unwrap(), r#"<input value="v">"#);

    // inner_html concatenates child outer_html in order without outer tag.
    let expected_inner: String = doc
        .child_nodes(div)
        .iter()
        .map(|&c| doc.outer_html(c).unwrap())
        .collect();
    assert_eq!(doc.inner_html(div).unwrap(), expected_inner);
    assert_eq!(
        doc.inner_html(div).unwrap(),
        r#"x&amp;y&lt;z&gt;<!--raw & <tag>--><br><input value="v"><script>if (a < b && c > d) x();</script><style>a > b { color: red; }</style>"#
    );
    assert_eq!(
        doc.inner_html(doc.root).unwrap(),
        doc.outer_html(doc.root).unwrap()
    );
    assert_eq!(
        doc.outer_html(usize::MAX),
        Err("dom_invalid_node".to_string())
    );
}

#[test]
fn set_inner_html_direct_parse_remap_and_old_children_detached() {
    let mut doc = HtmlDocument::parse(
        "<div id='host'><b id='old'>old<i>inner</i></b><!--old-comment--></div><section></section>",
    );
    let host = doc.find_by_id("host").unwrap();
    let old_b = doc.find_by_id("old").unwrap();
    let old_i = doc.elements_by_tag("i")[0];
    let arena_before = doc.nodes.len();

    doc.set_inner_html(host, "<i><!--x-->hi</i><!--top-->plain")
        .unwrap();
    let out = doc.outer_html(host).unwrap();
    assert_eq!(
        out,
        "<div id=\"host\"><i><!--x-->hi</i><!--top-->plain</div>"
    );
    assert!(!out.contains("<div><div"), "no wrapper artifact");
    assert_eq!(
        doc.child_count(host),
        3,
        "i, comment, text (no div wrapper)"
    );

    // Old children detached but still valid in arena with intact subtree.
    assert_eq!(doc.parent(old_b), None);
    assert_eq!(doc.tag_name(old_b), Some("b"));
    assert_eq!(doc.parent(old_i), Some(old_b));
    assert_eq!(doc.text_content(old_b), "oldinner");

    // All new descendants got fresh arena ids and consistent parent pointers.
    let new_children = doc.child_nodes(host);
    assert!(new_children.iter().all(|&c| c >= arena_before));
    assert_eq!(doc.parent(new_children[0]), Some(host));
    let new_i_comment = doc.first_child(new_children[0]).unwrap();
    assert_eq!(doc.node_type(new_i_comment), Some(8));
    assert_eq!(doc.data(new_i_comment), Some("x"));
    assert_eq!(doc.parent(new_i_comment), Some(new_children[0]));
    assert_eq!(doc.text_content(host), "hiplain");

    // Malformed HTML never panics and still parses comments deterministically.
    doc.set_inner_html(host, "<span><b>unclosed<!--tail")
        .unwrap();
    assert!(doc.outer_html(host).unwrap().contains("<!--tail-->"));
    // Non-Element/Fragment target rejected.
    assert!(
        doc.set_inner_html(old_i, "x").is_ok(),
        "old detached <i> is still Element"
    );
    assert!(doc.set_inner_html(doc.root, "x").is_err());
    assert!(doc.set_inner_html(usize::MAX, "x").is_err());
    // Empty inner_html clears children.
    doc.set_inner_html(host, "").unwrap();
    assert_eq!(doc.child_count(host), 0);
    assert!(doc.nodes.len() > arena_before);
}

#[test]
fn set_inner_html_cap_overflow_is_atomic() {
    let mut doc = HtmlDocument::parse("<div><p>keep</p></div>");
    let host = doc.elements_by_tag("div")[0];
    let keep = doc.first_child(host).unwrap();
    while doc.nodes.len() < 49_995 {
        doc.create_comment("").unwrap();
    }
    assert_eq!(doc.nodes.len(), 49_995);
    // `<p>a</p>` * 10 needs 20 nodes > 5 remaining slots.
    let big = "<p>a</p>".repeat(10);
    assert_eq!(
        doc.set_inner_html(host, &big).unwrap_err(),
        "dom_node_cap_exceeded"
    );
    assert_eq!(doc.nodes.len(), 49_995, "no partial insertion on cap error");
    assert_eq!(doc.child_nodes(host), vec![keep]);
    assert_eq!(doc.parent(keep), Some(host));
}

#[test]
fn set_text_content_coalesces_and_node_value_data_roundtrips() {
    let mut doc = HtmlDocument::parse("<div><span>a</span><!--c-->text</div>");
    let div = doc.elements_by_tag("div")[0];
    let span = doc.elements_by_tag("span")[0];
    let comment = doc.child_at(div, 1).unwrap();

    doc.set_text_content(div, "single").unwrap();
    assert_eq!(doc.child_count(div), 1);
    let only = doc.first_child(div).unwrap();
    assert_eq!(doc.node_type(only), Some(3));
    assert_eq!(doc.data(only), Some("single"));
    assert_eq!(doc.text_content(div), "single");
    assert_eq!(doc.parent(span), None);
    assert_eq!(doc.parent(comment), None);

    // Empty text leaves zero children.
    doc.set_text_content(div, "").unwrap();
    assert_eq!(doc.child_count(div), 0);

    // Comment character data updates via node_value/set_data/set_text_content.
    doc.set_text_content(comment, "c2").unwrap();
    assert_eq!(doc.data(comment), Some("c2"));
    doc.set_node_value(comment, "c3").unwrap();
    assert_eq!(doc.node_value(comment).as_deref(), Some("c3"));
    doc.set_data(comment, "c4").unwrap();
    assert_eq!(doc.data(comment), Some("c4"));
    assert_eq!(doc.text_content(comment), "c4");

    assert_eq!(
        doc.set_node_value(div, "x").unwrap_err(),
        "dom_node_value_not_settable"
    );
    assert_eq!(
        doc.set_data(div, "x").unwrap_err(),
        "dom_node_value_not_settable"
    );
    assert!(doc.set_text_content(usize::MAX, "x").is_err());
    // Document textContent is a no-op Ok per DOM spec.
    let before = doc.outer_html(doc.root).unwrap();
    assert_eq!(doc.set_text_content(doc.root, "ignored"), Ok(()));
    assert_eq!(doc.outer_html(doc.root).unwrap(), before);
}

#[test]
fn robustness_invalid_node_ids_never_panic_on_any_api() {
    let mut doc = HtmlDocument::parse("<div id='ok'><span>t</span><!--c--></div>");
    let valid = doc.find_by_id("ok").unwrap();
    let span = doc.elements_by_tag("span")[0];
    let before_html = doc.outer_html(doc.root).unwrap();
    let before_len = doc.nodes.len();

    for bad in [usize::MAX, usize::MAX - 1, doc.nodes.len() + 100] {
        assert_eq!(doc.node_type(bad), None);
        assert_eq!(doc.node_name(bad), None);
        assert_eq!(doc.node_value(bad), None);
        assert!(doc.set_node_value(bad, "v").is_err());
        assert_eq!(doc.data(bad), None);
        assert!(doc.set_data(bad, "v").is_err());
        assert_eq!(doc.parent(bad), None);
        assert_eq!(doc.attr(bad, "id"), None);
        assert_eq!(doc.text_content(bad), "");

        assert!(doc.append_child(bad, valid).is_err());
        assert!(doc.append_child(valid, bad).is_err());
        assert!(doc.insert_before(bad, bad, None).is_err());
        assert!(doc.insert_before(valid, valid, Some(bad)).is_err());
        assert!(doc.insert_before(bad, valid, Some(valid)).is_err());
        assert!(doc.remove_child(bad, valid).is_err());
        assert!(doc.remove_child(valid, bad).is_err());
        assert!(doc.remove_child(bad, bad).is_err());
        assert!(doc.replace_child(bad, valid, span).is_err());
        assert!(doc.replace_child(valid, bad, span).is_err());
        assert!(doc.replace_child(valid, span, bad).is_err());
        assert!(doc.clone_node(bad, true).is_err());
        assert!(doc.clone_node(bad, false).is_err());
        assert!(!doc.contains(bad, valid));
        assert!(!doc.contains(valid, bad));
        assert!(!doc.contains(bad, bad));
        assert!(!doc.is_connected(bad));

        assert!(doc.child_nodes(bad).is_empty());
        assert_eq!(doc.child_count(bad), 0);
        assert_eq!(doc.child_at(bad, 0), None);
        assert_eq!(doc.first_child(bad), None);
        assert_eq!(doc.last_child(bad), None);
        assert_eq!(doc.next_sibling(bad), None);
        assert_eq!(doc.previous_sibling(bad), None);

        assert!(doc.set_attribute(bad, "a", "b").is_err());
        assert_eq!(doc.get_attribute(bad, "a"), None);
        assert!(!doc.has_attribute(bad, "a"));
        assert!(doc.remove_attribute(bad, "a").is_err());
        assert!(doc.get_attribute_names(bad).is_empty());
        assert_eq!(doc.attribute_count(bad), 0);
        assert_eq!(doc.attribute_at(bad, 0), None);

        assert_eq!(doc.input_value(bad), None);
        assert!(doc.set_input_value(bad, "v").is_err());
        assert_eq!(doc.default_value(bad), None);
        assert!(doc.set_text_content(bad, "v").is_err());
        assert!(doc.inner_html(bad).is_err());
        assert!(doc.outer_html(bad).is_err());
        assert!(doc.set_inner_html(bad, "<p>x</p>").is_err());
    }
    assert_eq!(doc.outer_html(doc.root).unwrap(), before_html);
    assert_eq!(doc.nodes.len(), before_len);
}

#[test]
fn sibling_and_child_navigation_live_before_and_after_mutations() {
    let mut doc =
        HtmlDocument::parse("<ul><li id='a'>A</li><li id='b'>B</li><li id='c'>C</li></ul>");
    let ul = doc.elements_by_tag("ul")[0];
    let a = doc.find_by_id("a").unwrap();
    let b = doc.find_by_id("b").unwrap();
    let c = doc.find_by_id("c").unwrap();

    assert_eq!(doc.first_child(ul), Some(a));
    assert_eq!(doc.last_child(ul), Some(c));
    assert_eq!(doc.child_count(ul), 3);
    assert_eq!(doc.child_at(ul, 0), Some(a));
    assert_eq!(doc.child_at(ul, 1), Some(b));
    assert_eq!(doc.child_at(ul, 2), Some(c));
    assert_eq!(doc.child_at(ul, 3), None);
    assert_eq!(doc.previous_sibling(a), None);
    assert_eq!(doc.next_sibling(a), Some(b));
    assert_eq!(doc.previous_sibling(b), Some(a));
    assert_eq!(doc.next_sibling(b), Some(c));
    assert_eq!(doc.previous_sibling(c), Some(b));
    assert_eq!(doc.next_sibling(c), None);

    // Move C before A -> [C, A, B]; sibling views update immediately.
    doc.insert_before(ul, c, Some(a)).unwrap();
    assert_eq!(doc.first_child(ul), Some(c));
    assert_eq!(doc.last_child(ul), Some(b));
    assert_eq!(doc.next_sibling(c), Some(a));
    assert_eq!(doc.previous_sibling(a), Some(c));
    assert_eq!(doc.child_at(ul, 0), Some(c));

    // Detach A -> C.next_sibling becomes B, B.previous_sibling becomes C.
    doc.remove_child(ul, a).unwrap();
    assert_eq!(doc.next_sibling(c), Some(b));
    assert_eq!(doc.previous_sibling(b), Some(c));
    assert_eq!(doc.next_sibling(a), None);
    assert_eq!(doc.previous_sibling(a), None);
    assert_eq!(doc.child_count(ul), 2);

    doc.set_text_content(ul, "flat").unwrap();
    assert_eq!(doc.child_count(ul), 1);
    assert_eq!(doc.next_sibling(doc.first_child(ul).unwrap()), None);
    assert_eq!(doc.previous_sibling(doc.first_child(ul).unwrap()), None);
}

#[test]
fn contains_and_is_connected_track_tree_membership() {
    let mut doc = HtmlDocument::parse("<body><main id='m'><p id='p'>x</p></main></body>");
    let m = doc.find_by_id("m").unwrap();
    let p = doc.find_by_id("p").unwrap();
    let detached = doc.create_element("aside").unwrap();
    let detached_kid = doc.create_text_node("k").unwrap();
    doc.append_child(detached, detached_kid).unwrap();

    assert!(doc.contains(m, m), "Node.contains(self) is true");
    assert!(doc.contains(doc.root, m));
    assert!(doc.contains(m, p));
    assert!(doc.is_connected(doc.root));
    assert!(doc.is_connected(p));
    assert!(doc.is_connected(m));

    assert!(!doc.contains(m, detached));
    assert!(doc.contains(detached, detached_kid));
    assert!(!doc.is_connected(detached));
    assert!(
        !doc.is_connected(detached_kid),
        "subtree of detached node is not connected"
    );

    doc.append_child(m, detached).unwrap();
    assert!(doc.contains(doc.root, detached_kid));
    assert!(doc.is_connected(detached_kid));
    assert!(!doc.contains(detached, m));
}

fn comment_payloads(doc: &HtmlDocument) -> Vec<&str> {
    doc.nodes
        .iter()
        .filter_map(|n| match &n.kind {
            NodeKind::Comment(d) => Some(d.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn adv09_comment_closing_rules_and_rawtext_ssr_compat() {
    for (html, expected_data, expected_text) in [
        ("<!---><p>x</p>", "", "x"),
        ("<!--><p>y</p>", "", "y"),
        ("<!----><p>w</p>", "", "w"),
        ("<!-- c --!><p>z</p>", " c ", "z"),
        ("<!-- a ---><p>q</p>", " a -", "q"),
        ("<!-- a --! b --><p>r</p>", " a --! b ", "r"),
    ] {
        let doc = HtmlDocument::parse(html);
        let ps = doc.elements_by_tag("p");
        assert_eq!(ps.len(), 1, "following markup must survive for {html:?}");
        assert_eq!(doc.text_content(ps[0]), expected_text, "{html:?}");
        assert_eq!(comment_payloads(&doc), vec![expected_data], "{html:?}");
    }

    // Unclosed comment consumes the rest of the document as one Comment node.
    let unclosed = HtmlDocument::parse("<!--oops<p>k</p>");
    assert_eq!(unclosed.elements_by_tag("p").len(), 0);
    assert_eq!(comment_payloads(&unclosed), vec!["oops<p>k</p>"]);

    // script/style raw text and archived L0 React SSR markers stay unchanged.
    let raw = HtmlDocument::parse(
        "<script>var s='<!--not a comment-->';</script><style>a > b { color: red; }</style><!---><p>after</p>",
    );
    assert_eq!(
        raw.text_content(raw.elements_by_tag("script")[0]),
        "var s='<!--not a comment-->';"
    );
    assert_eq!(raw.elements_by_tag("p").len(), 1);
    let ssr = HtmlDocument::parse("<!--$--><b>1</b><!--/$--><!--$?--><!--$!-->");
    assert_eq!(comment_payloads(&ssr), vec!["$", "/$", "$?", "$!"]);
}

#[test]
fn adv09_comment_serialization_never_breakouts() {
    let payloads = [
        "x--><script>alert(1)</script><!--",
        "><script>alert(1)</script>",
        "-><script>alert(1)</script>",
        "x--!><script>alert(1)</script><!--",
        "trailing-",
        "-",
        "--",
    ];
    let mut doc = HtmlDocument::parse("<div id='host'></div>");
    let host = doc.find_by_id("host").unwrap();

    for payload in payloads {
        assert_eq!(
            doc.create_comment(payload),
            Err("dom_invalid_comment_data".to_string()),
            "create_comment must reject {payload:?}"
        );
    }

    let comment = doc.create_comment("raw & <tag> $").unwrap();
    doc.append_child(host, comment).unwrap();
    assert_eq!(doc.outer_html(comment).unwrap(), "<!--raw & <tag> $-->");
    assert_eq!(doc.inner_html(host).unwrap(), "<!--raw & <tag> $-->");
    for payload in payloads {
        assert_eq!(
            doc.set_node_value(comment, payload),
            Err("dom_invalid_comment_data".to_string())
        );
        assert_eq!(
            doc.set_data(comment, payload),
            Err("dom_invalid_comment_data".to_string())
        );
        assert_eq!(
            doc.set_text_content(comment, payload),
            Err("dom_invalid_comment_data".to_string())
        );
        assert_eq!(
            doc.data(comment),
            Some("raw & <tag> $"),
            "unchanged on error"
        );
    }

    // Second-line serialization defense for directly injected / parsed illegal data.
    for payload in payloads {
        let injected = doc.nodes.len();
        doc.nodes.push(aiweb_core::html::DomNode {
            id: injected,
            parent: Some(host),
            children: Vec::new(),
            kind: NodeKind::Comment(payload.to_string()),
        });
        doc.nodes[host].children.push(injected);
        let html = doc.outer_html(injected).unwrap();
        assert!(
            html.starts_with("<!--") && html.ends_with("-->"),
            "{html:?}"
        );
        let body = &html["<!--".len()..html.len() - "-->".len()];
        assert!(!body.contains("--"), "no terminator in body: {html:?}");
        let reparsed = HtmlDocument::parse(&html);
        assert_eq!(reparsed.elements_by_tag("script").len(), 0, "{html:?}");
        assert!(
            !reparsed.text_content(reparsed.root).contains("alert(1)"),
            "no live injected text: {html:?}"
        );
        assert_eq!(
            reparsed
                .nodes
                .iter()
                .filter(|n| matches!(n.kind, NodeKind::Comment(_)))
                .count(),
            1,
            "{html:?}"
        );
        doc.nodes[host].children.pop();
        doc.nodes.pop();
    }
}
