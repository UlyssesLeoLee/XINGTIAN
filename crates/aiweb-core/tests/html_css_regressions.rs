use aiweb_core::css::{ComputedStyle, Display, Stylesheet, TextAlign};
use aiweb_core::html::{HtmlDocument, NodeKind};

#[test]
fn red_p13_html_dom_entities_attributes_and_void() {
    let html = r#"<!DOCTYPE html><!-- a comment with <div> -->
<HTML><Head><TITLE>  My   Page  Title </TITLE></Head>
<BODY>
<DIV ID="Main" DATA-k=unquoted TITLE="a &amp; b" DISABLED title="ignored">Text&amp; &lt;b&gt; &quot;q&quot; &#65; &#x42; &nbsp; &bogus;</DIV><br><INPUT TYPE=text REQUIRED><p>After void</p>
<a HREF="  https://example.com/?a=1&amp;b=2  "> Click   here </a><a href="   ">empty href</a>
</BODY></HTML>"#;
    let doc = HtmlDocument::parse(html);

    assert_eq!(doc.root, 0);
    assert_eq!(doc.node(0).parent, None);
    assert_eq!(doc.node(0).kind, NodeKind::Document);
    assert_eq!(doc.title, "My Page Title");

    let div = doc.find_by_id("Main").expect("div by id");
    assert_eq!(doc.tag_name(div), Some("div"));
    assert_eq!(doc.attr(div, "id"), Some("Main"));
    assert_eq!(doc.attr(div, "DATA-K"), Some("unquoted"));
    assert_eq!(doc.attr(div, "title"), Some("a & b"));
    assert_eq!(doc.attr(div, "disabled"), Some(""));
    let text = doc.text_content(div);
    assert_eq!(text, "Text& <b> \"q\" A B   &bogus;");
    assert_eq!(doc.text_content(div), text);

    let ps = doc.elements_by_tag("P");
    assert_eq!(ps.len(), 1);
    assert_eq!(doc.text_content(ps[0]), "After void");
    assert!(!doc.text_content(div).contains("After void"));
    let body = doc.body();
    assert_eq!(doc.tag_name(body), Some("body"));
    assert_eq!(doc.parent(ps[0]), Some(body));

    let br = doc.elements_by_tag("br");
    assert_eq!(br.len(), 1);
    assert_eq!(doc.parent(br[0]), Some(body));
    let input = doc.elements_by_tag("INPUT");
    assert_eq!(input.len(), 1);
    assert_eq!(doc.parent(input[0]), Some(body));
    assert_eq!(doc.attr(input[0], "type"), Some("text"));
    assert_eq!(doc.attr(input[0], "required"), Some(""));

    let links = doc.links();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].1, "https://example.com/?a=1&b=2");
    assert_eq!(links[0].2, "Click here");
    assert_eq!(doc.tag_name(links[0].0), Some("a"));
}

#[test]
fn red_p13_html_rawtext_comments_and_deep_nesting_bounded() {
    let doc =
        HtmlDocument::parse("<script>if (a < b && c > d) {}</script><style>.x{color:red}</style>");
    let scripts = doc.elements_by_tag("script");
    assert_eq!(scripts.len(), 1);
    assert_eq!(doc.text_content(scripts[0]), "if (a < b && c > d) {}");
    assert!(doc
        .node(scripts[0])
        .children
        .iter()
        .all(|&c| matches!(doc.node(c).kind, NodeKind::Text(_))));
    let styles = doc.elements_by_tag("style");
    assert_eq!(styles.len(), 1);
    assert_eq!(doc.text_content(styles[0]), ".x{color:red}");

    let unclosed = HtmlDocument::parse("<div>ok</div><style>.unclosed { color: blue;");
    assert!(unclosed.text_content(unclosed.body()).contains("ok"));
    assert_eq!(unclosed.elements_by_tag("style").len(), 1);

    let mut deep = String::new();
    for _ in 0..5_000 {
        deep.push_str("<div>");
    }
    deep.push_str("deep bottom text");
    for _ in 0..5_000 {
        deep.push_str("</div>");
    }
    deep.push_str("<p>after deep</p>");
    let deep_doc = HtmlDocument::parse(&deep);
    assert!(deep_doc.nodes.len() <= 50_000);

    // Compute max depth iteratively via explicit (node, depth) stack.
    let mut max_depth = 0usize;
    let mut stack = vec![(deep_doc.root, 0usize)];
    while let Some((n, d)) = stack.pop() {
        max_depth = max_depth.max(d);
        for &c in &deep_doc.node(n).children {
            stack.push((c, d + 1));
        }
    }
    assert!(max_depth <= 513, "depth should be bounded, got {max_depth}");
    assert!(deep_doc
        .text_content(deep_doc.root)
        .contains("deep bottom text"));
    let outline = deep_doc.to_outline_text(100_000);
    assert!(outline.contains("deep bottom text"));
    assert!(outline.contains("after deep"));
}

#[test]
fn red_p13_html_links_and_visible_outline() {
    let html = r#"<html><head><title>UniqueSecretTitle</title>
<script>var scriptSecretMarker = 123;</script>
<style>.styleSecretMarker { color: red; }</style></head>
<body><h1>Main Heading</h1><h2>Sub Heading</h2><h3>Third Level</h3>
<p>Visible    paragraph   text</p>
<ul><li>First item</li><li>Second item</li></ul>
<a href="/path">Go   link</a>
<script>var bodyScriptMarker = 456;</script>
</body></html>"#;
    let doc = HtmlDocument::parse(html);
    let outline = doc.to_outline_text(100_000);

    assert!(outline.contains("# Main Heading"), "outline: {outline}");
    assert!(outline.contains("## Sub Heading"), "outline: {outline}");
    assert!(outline.contains("### Third Level"), "outline: {outline}");
    assert!(outline.contains("- First item"), "outline: {outline}");
    assert!(
        outline.contains("Visible paragraph text"),
        "outline: {outline}"
    );
    assert!(outline.contains("Go link (/path)"), "outline: {outline}");
    assert!(
        !outline.contains("scriptSecretMarker"),
        "outline: {outline}"
    );
    assert!(!outline.contains("bodyScriptMarker"), "outline: {outline}");
    assert!(!outline.contains("styleSecretMarker"), "outline: {outline}");
    assert!(!outline.contains("UniqueSecretTitle"), "outline: {outline}");

    let utf8_doc = HtmlDocument::parse("<body><p>ééééé</p></body>");
    let cut = utf8_doc.to_outline_text(3);
    assert!(cut.len() <= 3);
    assert_eq!(cut, "é");
    assert_eq!(utf8_doc.to_outline_text(0), "");
}

#[test]
fn red_p13_css_specificity_descendant_and_source_order() {
    let html = r#"<html><body>
<p id="intro" class="note">Intro</p>
<span id="s1" class="note">Span</span>
<div class="card"><a id="in1" class="nav" href="/1">One</a><div><a id="in2" class="nav" href="/2">Two</a></div><a id="other" href="/o">Other</a></div>
<a id="out1" class="nav" href="/3">Out</a>
<h1 id="h1">H1</h1><h2 id="h2">H2</h2><h3 id="h3">H3</h3>
</body></html>"#;
    let doc = HtmlDocument::parse(html);
    let css = r#"
p { color: black; }
.note { color: blue; }
#intro { color: red; }
#intro { background-color: yellow; }
#intro { background-color: green; }
span { color: black; }
a.nav { color: rgb(99, 99, 99); }
div.card a.nav { color: rgb(10, 20, 30); }
h1, h2 { text-align: center; }
a.nav:hover { color: rgb(200, 0, 0); }
p:first-child { display: none; }
a[href] { color: rgb(1, 1, 1); }
"#;
    let sheet = Stylesheet::parse(css);
    let base = ComputedStyle::default();

    let intro = doc.find_by_id("intro").unwrap();
    let intro_style = sheet.style_for(&doc, intro, &base);
    assert_eq!(intro_style.color, (255, 0, 0), "id beats class and tag");
    assert_eq!(
        intro_style.background_color,
        Some((0, 128, 0)),
        "later rule wins ties"
    );
    assert_eq!(
        intro_style.display,
        Display::Block,
        "pseudo-class rule ignored"
    );

    let s1 = doc.find_by_id("s1").unwrap();
    assert_eq!(
        sheet.style_for(&doc, s1, &base).color,
        (0, 0, 255),
        "class beats tag"
    );

    let in1 = sheet.style_for(&doc, doc.find_by_id("in1").unwrap(), &base);
    assert_eq!(
        in1.color,
        (10, 20, 30),
        "descendant selector matches and :hover ignored"
    );
    let in2 = sheet.style_for(&doc, doc.find_by_id("in2").unwrap(), &base);
    assert_eq!(in2.color, (10, 20, 30), "descendant matches deeper nesting");
    let other = sheet.style_for(&doc, doc.find_by_id("other").unwrap(), &base);
    assert_ne!(
        other.color,
        (10, 20, 30),
        "selector requires .nav on anchor"
    );

    let out1 = sheet.style_for(&doc, doc.find_by_id("out1").unwrap(), &base);
    assert_eq!(
        out1.color,
        (99, 99, 99),
        "unrelated .nav outside div.card unaffected"
    );

    assert_eq!(
        sheet
            .style_for(&doc, doc.find_by_id("h1").unwrap(), &base)
            .text_align,
        TextAlign::Center
    );
    assert_eq!(
        sheet
            .style_for(&doc, doc.find_by_id("h2").unwrap(), &base)
            .text_align,
        TextAlign::Center
    );
    assert_eq!(
        sheet
            .style_for(&doc, doc.find_by_id("h3").unwrap(), &base)
            .text_align,
        TextAlign::Left
    );
}

#[test]
fn red_p13_css_inheritance_inline_override_and_display_none() {
    let html = r#"<html><head><title>T</title><script>var a=1;</script>
<style>div { color: #112233; font-size: 20px; } div.hidden { display: none; }</style></head>
<body>
<div id="parent" style="font-weight: bold; background-color: #abcdef;"><span id="child">hi</span></div>
<div id="over" style="color:#ff0000">override</div>
<div class="hidden" id="hid">hidden</div>
</body></html>"#;
    let doc = HtmlDocument::parse(html);
    let sheet = Stylesheet::from_html_styles(&doc);
    let base = ComputedStyle::default();

    let parent_id = doc.find_by_id("parent").unwrap();
    let parent_style = sheet.style_for(&doc, parent_id, &base);
    assert!(parent_style.bold);
    assert_eq!(parent_style.color, (17, 34, 51));
    assert_eq!(parent_style.font_size, 20.0);
    assert_eq!(parent_style.background_color, Some((171, 205, 239)));

    let child_id = doc.find_by_id("child").unwrap();
    let child_style = sheet.style_for(&doc, child_id, &parent_style);
    assert_eq!(child_style.color, (17, 34, 51), "color inherited");
    assert_eq!(child_style.font_size, 20.0, "font-size inherited");
    assert!(child_style.bold, "font-weight inherited");
    assert_eq!(
        child_style.background_color, None,
        "background not inherited"
    );

    let over = sheet.style_for(&doc, doc.find_by_id("over").unwrap(), &base);
    assert_eq!(
        over.color,
        (255, 0, 0),
        "inline style overrides author rule"
    );

    for tag in ["script", "style", "head"] {
        let id = doc.elements_by_tag(tag)[0];
        assert_eq!(
            sheet.style_for(&doc, id, &base).display,
            Display::None,
            "{tag} hidden"
        );
    }
    let hid = doc.find_by_id("hid").unwrap();
    assert_eq!(sheet.style_for(&doc, hid, &base).display, Display::None);
}

#[test]
fn red_p13_css_values_shorthands_and_at_rule_skipping() {
    let html = r#"<html><body>
<div id="x" class="x">X</div>
<div id="y" class="y">Y</div>
<div id="only" class="onlymedia">Only media</div>
</body></html>"#;
    let doc = HtmlDocument::parse(html);
    let css = r#"
@media screen { .x { color: red } .onlymedia { color: red } .y { margin: 999px; } }
@import url("ignored.css");
/* comment with { unbalanced brace */
.x {
    margin: 10px 20px;
    padding: 1px 2px 3px;
    color: #abc;
    border: 2px solid #123456;
    background: lightblue;
}
.y {
    padding: 1px 2px 3px 4px;
    margin: 5px;
    color: #123456;
    color: notacolor;
    font-size: 20px;
    font-size: abcpx;
    border: 1px solid navy;
    background: rgb(1,2,3) url(http://example.com/x.png);
}
.z { font-size: 1.5em; }
"#;
    let sheet = Stylesheet::parse(css);
    let base = ComputedStyle::default();

    let xs = sheet.style_for(&doc, doc.find_by_id("x").unwrap(), &base);
    assert_eq!(xs.margin, [10.0, 20.0, 10.0, 20.0]);
    assert_eq!(xs.padding, [1.0, 2.0, 3.0, 2.0]);
    assert_eq!(xs.color, (170, 187, 204), "#abc parsed, @media red skipped");
    assert_eq!(xs.border_width, 2.0);
    assert_eq!(xs.border_color, (18, 52, 86));
    assert_eq!(
        xs.background_color,
        Some((173, 216, 230)),
        "background single color"
    );

    let ys = sheet.style_for(&doc, doc.find_by_id("y").unwrap(), &base);
    assert_eq!(ys.padding, [1.0, 2.0, 3.0, 4.0]);
    assert_eq!(
        ys.margin,
        [5.0, 5.0, 5.0, 5.0],
        "1-value margin shorthand and @media ignored"
    );
    assert_eq!(ys.color, (18, 52, 86), "invalid color left prior value");
    assert_eq!(ys.font_size, 20.0, "invalid font-size left prior value");
    assert_eq!(ys.border_width, 1.0);
    assert_eq!(ys.border_color, (0, 0, 128), "named color navy in border");
    assert_eq!(ys.background_color, None, "multi-token background ignored");

    // rgb(1,2,3) and em relative to parent font-size.
    let em_sheet = Stylesheet::parse(".em { font-size: 1.5em; color: rgb(1,2,3); }");
    let mut em_parent = base.clone();
    em_parent.font_size = 20.0;
    let em_style = em_sheet.style_for(&doc, doc.find_by_id("x").unwrap(), &em_parent);
    // No selector matched -> stays inherited, so check via inline class selector too.
    assert_eq!(em_style.font_size, 20.0);
    let em_sheet2 = Stylesheet::parse("#x { font-size: 1.5em; color: rgb(1,2,3); }");
    let em_style2 = em_sheet2.style_for(&doc, doc.find_by_id("x").unwrap(), &em_parent);
    assert_eq!(em_style2.font_size, 30.0);
    assert_eq!(em_style2.color, (1, 2, 3));

    let only = sheet.style_for(&doc, doc.find_by_id("only").unwrap(), &base);
    assert_ne!(only.color, (255, 0, 0));
}
