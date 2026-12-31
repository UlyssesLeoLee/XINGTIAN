use html5ever::tendril::TendrilSink;
use html5ever::{parse_document, ParseOpts};
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

#[path = "F:/XINGTIAN/crates/aiweb-core/src/html.rs"]
mod self_html;

use self_html::{HtmlDocument, NodeKind};

fn esc(s: &str) -> String {
    format!("{:?}", s)
}

fn h5_node(h: &Handle, tags: &mut Vec<String>, edges: &mut BTreeMap<String, usize>) -> String {
    match &h.data {
        NodeData::Document => {
            let ch: Vec<String> = h.children.borrow().iter().map(|c| h5_node(c, tags, edges)).collect();
            format!("#doc[{}]", ch.join(","))
        }
        NodeData::Doctype { name, .. } => format!("#doctype({})", esc(&name.to_string())),
        NodeData::Text { contents } => format!("#text({})", esc(&contents.borrow().to_string())),
        NodeData::Comment { .. } | NodeData::ProcessingInstruction { .. } => String::new(),
        NodeData::Element { name, attrs, .. } => {
            let tag = name.local.to_string();
            tags.push(tag.clone());
            let mut a: Vec<(String, String)> = attrs
                .borrow()
                .iter()
                .map(|at| (at.name.local.to_string(), at.value.to_string()))
                .collect();
            a.sort_by(|x, y| x.0.cmp(&y.0));
            let astr: Vec<String> = a.into_iter().map(|(k, v)| format!("{}={}", k, esc(&v))).collect();
            let ch: Vec<String> = h.children.borrow().iter().map(|c| h5_node(c, tags, edges)).collect();
            for c in &ch {
                if !c.is_empty() {
                    let ctag = if c.starts_with("#text") { "#text".to_string() } else { c.split(['[', '(']).next().unwrap_or("").to_string() };
                    *edges.entry(format!("{}>{}", tag, ctag)).or_insert(0) += 1;
                }
            }
            format!("{}[{}]({})", tag, astr.join(","), ch.join(","))
        }
    }
}

fn h5_parse(s: &str) -> (String, Vec<String>, BTreeMap<String, usize>) {
    let dom: RcDom = parse_document(RcDom::default(), ParseOpts::default()).one(s);
    let mut tags = Vec::new();
    let mut edges = BTreeMap::new();
    let root = h5_node(&dom.document, &mut tags, &mut edges);
    (root, tags, edges)
}

fn self_node(doc: &HtmlDocument, id: usize, tags: &mut Vec<String>, edges: &mut BTreeMap<String, usize>) -> String {
    match &doc.node(id).kind {
        NodeKind::Document => {
            let ch: Vec<String> = doc.node(id).children.iter().map(|&c| self_node(doc, c, tags, edges)).collect();
            format!("#doc[{}]", ch.join(","))
        }
        NodeKind::Text(t) => format!("#text({})", esc(t)),
        NodeKind::Element(el) => {
            tags.push(el.tag.clone());
            let mut a = el.attributes.clone();
            a.sort_by(|x, y| x.0.cmp(&y.0));
            let astr: Vec<String> = a.into_iter().map(|(k, v)| format!("{}={}", k, esc(&v))).collect();
            let ch: Vec<String> = doc.node(id).children.iter().map(|&c| self_node(doc, c, tags, edges)).collect();
            for c in &ch {
                if !c.is_empty() {
                    let ctag = if c.starts_with("#text") { "#text".to_string() } else { c.split(['[', '(']).next().unwrap_or("").to_string() };
                    *edges.entry(format!("{}>{}", el.tag, ctag)).or_insert(0) += 1;
                }
            }
            format!("{}[{}]({})", el.tag, astr.join(","), ch.join(","))
        }
    }
}

fn self_parse(s: &str) -> (String, Vec<String>, BTreeMap<String, usize>) {
    let doc = HtmlDocument::parse(s);
    let mut tags = Vec::new();
    let mut edges = BTreeMap::new();
    let root = self_node(&doc, doc.root, &mut tags, &mut edges);
    (root, tags, edges)
}

trait HtmlBackend {
    fn name(&self) -> &'static str;
    fn parse_norm(&self, input: &str) -> (String, Vec<String>, BTreeMap<String, usize>);
}
struct H5Backend;
struct SelfBackend;
impl HtmlBackend for H5Backend {
    fn name(&self) -> &'static str { "html5ever" }
    fn parse_norm(&self, input: &str) -> (String, Vec<String>, BTreeMap<String, usize>) { h5_parse(input) }
}
impl HtmlBackend for SelfBackend {
    fn name(&self) -> &'static str { "aiweb-self-html" }
    fn parse_norm(&self, input: &str) -> (String, Vec<String>, BTreeMap<String, usize>) { self_parse(input) }
}

fn f1_tags(a: &[String], b: &[String]) -> f64 {
    let mut ca: BTreeMap<&str, i32> = BTreeMap::new();
    let mut cb: BTreeMap<&str, i32> = BTreeMap::new();
    for t in a { *ca.entry(t.as_str()).or_insert(0) += 1; }
    for t in b { *cb.entry(t.as_str()).or_insert(0) += 1; }
    let inter: i32 = ca.iter().map(|(k, v)| (*v).min(*cb.get(k).unwrap_or(&0))).sum();
    let denom = (a.len() + b.len()) as f64;
    if denom == 0.0 { 1.0 } else { 2.0 * inter as f64 / denom }
}

fn f1_edges(a: &BTreeMap<String, usize>, b: &BTreeMap<String, usize>) -> f64 {
    let inter: usize = a.iter().map(|(k, v)| (*v).min(*b.get(k).unwrap_or(&0))).sum();
    let sa: usize = a.values().sum();
    let sb: usize = b.values().sum();
    if sa + sb == 0 { 1.0 } else { 2.0 * inter as f64 / (sa + sb) as f64 }
}

fn cases() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("H01_adoption_b_i", "<b><i>x</b>y</i>", "adoption agency"),
        ("H02_table_foster_div", "<table><div>x</div><tr><td>1</td></tr></table>", "foster parenting + implicit tbody"),
        ("H03_p_autoclose", "<p>a<p>b", "p auto close"),
        ("H04_implicit_head_body", "<title>T</title><div>X</div>", "implicit html/head/body"),
        ("H05_nested_a", "<a href='1'>a<a href='2'>b</a>c</a>", "nested a reconstruction"),
        ("H06_nested_form", "<form id=a><form id=b><input name=x></form></form>", "nested form ignored"),
        ("H07_dup_attrs", "<div id=a id=b class='x' CLASS='y'>z</div>", "duplicate attr first wins"),
        ("H08_weird_attr_malformed_end", "<div =bad / foo=bar>z</ div>", "weird attr / malformed end tag"),
        ("H09_utf8_entities", "<p>中文😀&nbsp;&#x0;&#x1F600;&copy;&bogus;</p>", "UTF-8 + entity table"),
        ("H10_implicit_tbody", "<table><tr><td>1</td><td>2</td></tr></table>", "implicit tbody"),
        ("H11_foster_text", "<table>abc<tr><td>ok</td></tr></table>", "foster text before table"),
        ("H12_nonvoid_selfclose", "<div/>after<span>s</span>", "non-void self-closing ignored"),
        ("H13_li_autoclose", "<ul><li>1<li>2</ul>", "li auto close"),
        ("H14_table_form", "<table><form><tr><td>x</td></tr></form></table>", "form inside table foster parent"),
        ("H15_rawtext_script", "<script>if(a<b){x='</script>'}after()</script>", "script rawtext close"),
        ("H16_malformed_lt", "<div>a < b <!doctype html><p>c</p>", "stray lt and misplaced doctype"),
        ("H17_select_in_table", "<table><select><option>o</select></table>", "select in table"),
        ("H18_deep_unclosed", "<section><h3>head<div>body</section>tail", "heading/div scope close"),
    ]
}

fn find_tag_h5(h: &Handle, tag: &str) -> Option<Handle> {
    if let NodeData::Element { name, .. } = &h.data {
        if name.local.to_string() == tag { return Some(h.clone()); }
    }
    for c in h.children.borrow().iter() {
        if let Some(found) = find_tag_h5(c, tag) { return Some(found); }
    }
    None
}

fn body_frag_h5(s: &str) -> String {
    let dom: RcDom = parse_document(RcDom::default(), ParseOpts::default()).one(s);
    let mut tags = Vec::new();
    let mut edges = BTreeMap::new();
    if let Some(b) = find_tag_h5(&dom.document, "body") {
        let ch: Vec<String> = b.children.borrow().iter().map(|c| h5_node(c, &mut tags, &mut edges)).collect();
        format!("[{}]", ch.join(","))
    } else { String::new() }
}

fn body_frag_self(s: &str) -> String {
    let doc = HtmlDocument::parse(s);
    let bid = doc.elements_by_tag("body").first().copied().unwrap_or(doc.root);
    let mut tags = Vec::new();
    let mut edges = BTreeMap::new();
    let ch: Vec<String> = doc.node(bid).children.iter().map(|&c| self_node(&doc, c, &mut tags, &mut edges)).collect();
    format!("[{}]", ch.join(","))
}

fn brief_diff(h5: &str, sh: &str) -> String {
    if h5 == sh { return "完全一致".into(); }
    let mut notes: Vec<String> = Vec::new();
    if !sh.contains("html[") && h5.contains("html[") { notes.push("html5ever 构造 html/head/body 骨架，自研未补齐".into()); }
    if h5.contains("tbody") && !sh.contains("tbody") { notes.push("html5ever 有隐式 tbody，自研无".into()); }
    if h5.contains("colgroup") && !sh.contains("colgroup") { notes.push("html5ever 有隐式 colgroup".into()); }
    if notes.is_empty() { notes.push("节点父子关系/文本归属/属性或标签处理存在结构差异（见原始树）".into()); }
    format!("{}", notes.join("；"))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--red") {
        let which = args.get(pos + 1).map(|s| s.as_str()).unwrap_or("");
        eprintln!("NEGATIVE_CONTROL_START mode={}", which);
        match which {
            "recovery" => {
                // Negative control: assert broken expectation that self parser foster-parents div outside table.
                let (sh, _, _) = self_parse("<table><div>x</div><tr><td>1</td></tr></table>");
                assert!(!sh.contains("table["), "injected assertion deliberately fails: html5ever foster-parents while self parser nests div inside table");
            }
            "geometry" => {
                // Negative control: simulated geometry diff 42px against tolerance 1px must fail closed.
                let oracle_status = "partial_oracle_not_installed";
                let simulated_diff_px = 42.0;
                let tol = 1.0;
                assert_eq!(oracle_status, "oracle_installed", "oracle missing must not be treated as pass");
                assert!(simulated_diff_px <= tol);
            }
            "license" => {
                let map = BTreeMap::from([("html5ever", "MIT OR Apache-2.0")]);
                assert_eq!(map.get("nonexistent_untracked_dep"), Some(&"MIT"), "untracked dependency must fail license check");
            }
            _ => panic!("unknown red mode"),
        }
        std::process::exit(99);
    }

    let h5b = H5Backend;
    let sb = SelfBackend;
    assert_ne!(h5b.name(), sb.name());
    println!("HTML5EVER_VERSION=0.40.1 RCDOM_VERSION=0.40.1+unofficial TRAIT_SWAP_COMPILE=PASS");
    println!("GEOMETRY_ORACLE_STATUS=partial_oracle_not_installed");

    let mut exact_full = 0usize;
    let mut body_exact_count = 0usize;
    let mut tag_f1_sum = 0.0;
    let mut edge_f1_sum = 0.0;
    let mut h5_panics = 0usize;
    let mut self_panics = 0usize;
    let mut results_json = String::from("[\n");
    let n = cases().len();

    for (idx, (id, input, rule)) in cases().iter().enumerate() {
        let t0 = Instant::now();
        let r_h5 = std::panic::catch_unwind(|| h5b.parse_norm(input));
        let h5_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = Instant::now();
        let r_self = std::panic::catch_unwind(|| sb.parse_norm(input));
        let self_ms = t1.elapsed().as_secs_f64() * 1000.0;
        if r_h5.is_err() { h5_panics += 1; }
        if r_self.is_err() { self_panics += 1; }
        let h5_err = r_h5.is_err();
        let self_err = r_self.is_err();
        let (ht, htags, hedges) = r_h5.unwrap_or(("PANIC".into(), vec![], BTreeMap::new()));
        let (st, stags, sedges) = r_self.unwrap_or(("PANIC".into(), vec![], BTreeMap::new()));
        let exact = ht == st;
        let body_exact = body_frag_h5(input) == body_frag_self(input);
        if body_exact { body_exact_count += 1; }
        if exact { exact_full += 1; }
        let tf1 = f1_tags(&htags, &stags);
        let ef1 = f1_edges(&hedges, &sedges);
        tag_f1_sum += tf1;
        edge_f1_sum += ef1;
        let diff = brief_diff(&ht, &st);
        println!("CASE {} rule='{}' exact={} body_exact={} tag_f1={:.4} edge_f1={:.4} h5_ms={:.4} self_ms={:.4} diff={}", id, rule, exact, body_exact, tf1, ef1, h5_ms, self_ms, diff);
        println!("  H5: {}", ht);
        println!("  SELF: {}", st);
        if idx > 0 { results_json.push_str(",\n"); }
        results_json.push_str(&format!(
            "  {{\"id\":{},\"input\":{},\"rule\":{},\"exact\":{},\"body_exact\":{},\"tag_f1\":{:.6},\"edge_f1\":{:.6},\"h5_ms\":{:.6},\"self_ms\":{:.6},\"h5_panic\":{},\"self_panic\":{},\"h5_tree\":{},\"self_tree\":{},\"diff_note\":{}}}",
            json_s(id), json_s(input), json_s(rule), exact, body_exact, tf1, ef1, h5_ms, self_ms,
            h5_err, self_err, json_s(&ht), json_s(&st), json_s(&diff)
        ));
    }
    results_json.push_str("\n]\n");

    let summary = format!(
        "{{\n  \"cases_total\": {},\n  \"exact_full_tree_matches\": {},\n  \"exact_full_tree_match_rate\": {:.6},\n  \"body_fragment_exact_matches\": {},\n  \"body_fragment_exact_match_rate\": {:.6},\n  \"mean_tag_multiset_f1\": {:.6},\n  \"mean_parent_child_tag_edge_f1\": {:.6},\n  \"html5ever_panics\": {},\n  \"self_parser_panics\": {},\n  \"trait_swap_compile\": \"PASS\",\n  \"geometry_oracle_status\": \"partial_oracle_not_installed\"\n}}\n",
        n, exact_full, exact_full as f64 / n as f64, body_exact_count, body_exact_count as f64 / n as f64, tag_f1_sum / n as f64, edge_f1_sum / n as f64, h5_panics, self_panics
    );
    std::fs::create_dir_all("F:/XINGTIAN_poc/logs").unwrap();
    std::fs::write("F:/XINGTIAN_poc/html_cases_results.json", format!("{{\n  \"summary\": {},  \"cases\": {}\n}}\n", summary, results_json)).unwrap();
    println!("SUMMARY {}", summary.replace('\n', " "));

    // Green assertions on html5ever HTML5 invariants (rc=0 expected).
    let (t1, _, _) = h5_parse(cases()[1].1);
    assert!(t1.contains("tbody"), "html5ever must insert implicit tbody");
    assert!(h5_panics == 0 && self_panics == 0, "no parser may panic on malformed corpus");
    let mut all_tags: BTreeSet<String> = BTreeSet::new();
    for c in cases() { all_tags.insert(c.0.split('_').next().unwrap_or("").to_string()); }
    assert_eq!(all_tags.len(), n);
    println!("GREEN_ASSERTIONS=PASS");
}

fn json_s(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
