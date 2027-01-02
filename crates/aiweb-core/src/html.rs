//! Pure-`std` deterministic HTML DOM parser.
//!
//! Honesty boundary: this module is a small, deterministic, pure-`std` HTML parser
//! for controlled fixtures and native layout input preparation. It is **NOT** the
//! HTML5 WHATWG tree-construction specification (no insertion modes, no adoption
//! agency algorithm, no foster parenting, no encoding sniffing), runs **NO**
//! JavaScript, and is **NOT** Chromium/browser compatibility or security acceptance.
//!
//! Entity policy: `&nbsp;` decodes to a plain ASCII space (`' '`) so whitespace
//! collapsing handles it uniformly. Numeric entities (`&#123;`, `&#x1F600;`,
//! `&#X...;`) require a terminating `;` and map invalid codepoints, surrogates, or
//! `0` to `U+FFFD`. Unknown named entities such as `&bogus;` are left literal.

use std::collections::HashMap;

pub type NodeId = usize;

pub(crate) const MAX_DOM_NODES: usize = 50_000;
pub(crate) const MAX_DEPTH: usize = 512;
const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;

const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

const P_CLOSE_BOUNDARIES: &[&str] = &[
    "div", "section", "article", "ul", "ol", "li", "table", "body",
];

const P_CLOSING_TAGS: &[&str] = &[
    "div", "section", "article", "ul", "ol", "h1", "h2", "h3", "h4", "h5", "h6", "p", "table",
    "form", "header", "footer",
];

const OUTLINE_SKIP_TAGS: &[&str] = &["head", "script", "style", "noscript", "template", "title"];

const OUTLINE_BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "caption",
    "dd",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "html",
    "legend",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElementData {
    pub tag: String,                       // lowercased
    pub attributes: Vec<(String, String)>, // attr name lowercased, value entity-decoded; boolean attr -> ""
}

impl ElementData {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Document,
    DocumentFragment,
    Element(ElementData),
    Text(String),
    Comment(String),
}

#[derive(Clone, Debug)]
pub struct DomNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub kind: NodeKind,
}

#[derive(Clone, Debug)]
pub struct HtmlDocument {
    pub nodes: Vec<DomNode>,
    pub root: NodeId,  // always 0, NodeKind::Document, parent None
    pub title: String, // text of first <title> collapsed whitespace, or ""
    /// Dirty live form values (`HTMLInputElement.value` after JS/user edits),
    /// distinct from the HTML `value` attribute (which reflects `defaultValue`).
    /// Keyed by arena `NodeId`; entries for detached subtrees are cleared by DOM
    /// tree mutations so repeated create/detach cycles cannot grow this map without
    /// bound (arena `NodeId`s themselves remain stable).
    pub(crate) live_values: HashMap<NodeId, String>,
}

pub fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn decode_entities(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'&' {
                i += 1;
            }
            out.push_str(&input[start..i]);
            continue;
        }
        // We are at an ASCII '&' (char boundary).
        let window_end = (i + 34).min(bytes.len());
        let semi_rel = bytes[i + 1..window_end].iter().position(|&b| b == b';');
        let Some(rel) = semi_rel else {
            out.push('&');
            i += 1;
            continue;
        };
        let semi = i + 1 + rel;
        let body = &input[i + 1..semi];
        let decoded = if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X"))
        {
            if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                u32::from_str_radix(hex, 16).ok().and_then(decode_codepoint)
            } else {
                None
            }
        } else if let Some(dec) = body.strip_prefix('#') {
            if !dec.is_empty() && dec.bytes().all(|b| b.is_ascii_digit()) {
                dec.parse::<u32>().ok().and_then(decode_codepoint)
            } else {
                None
            }
        } else {
            match body {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => None,
            }
        };
        match decoded {
            Some(ch) => out.push(ch),
            None => out.push_str(&input[i..=semi]),
        }
        i = semi + 1;
    }
    out
}

fn decode_codepoint(code: u32) -> Option<char> {
    if code == 0 {
        return Some('\u{FFFD}');
    }
    Some(char::from_u32(code).unwrap_or('\u{FFFD}'))
}

fn is_void(tag: &str) -> bool {
    VOID_TAGS.contains(&tag)
}

fn is_tag_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn is_attr_name_byte(b: u8) -> bool {
    !b.is_ascii_whitespace() && b != b'=' && b != b'>' && b != b'/'
}

fn skip_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    pos
}

/// Locates the close of an HTML comment starting at `start` (immediately after `<!--`),
/// following the WHATWG comment-end rules: `-->`, `--!>`, and extra trailing `-`
/// characters absorbed into comment data (`<!-- a --->` -> `" a -"`). Returns
/// `(data_end, after_comment)` so `data` is `src[start..data_end]`; on EOF
/// (unclosed comment) both are `src.len()` and the comment runs to EOF.
fn find_comment_end(bytes: &[u8], start: usize) -> (usize, usize) {
    let len = bytes.len();
    let mut i = start;
    while i + 2 < len {
        if bytes[i] == b'-' && bytes[i + 1] == b'-' {
            if bytes[i + 2] == b'>' {
                return (i, i + 3);
            }
            if i + 3 < len && bytes[i + 2] == b'!' && bytes[i + 3] == b'>' {
                return (i, i + 4);
            }
        }
        i += 1;
    }
    (len, len)
}

fn find_raw_close(src: &str, from: usize, tag: &str) -> Option<usize> {
    let bytes = src.as_bytes();
    let tbytes = tag.as_bytes();
    let mut i = from;
    while i + 2 + tbytes.len() <= bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'/' {
            let name_end = i + 2 + tbytes.len();
            if bytes[i + 2..name_end].eq_ignore_ascii_case(tbytes)
                && name_end < bytes.len()
                && (bytes[name_end].is_ascii_whitespace() || bytes[name_end] == b'>')
            {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn append_text(nodes: &mut Vec<DomNode>, parent: NodeId, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(&last) = nodes[parent].children.last() {
        if let NodeKind::Text(existing) = &mut nodes[last].kind {
            existing.push_str(text);
            return;
        }
    }
    if nodes.len() >= MAX_DOM_NODES {
        return;
    }
    let id = nodes.len();
    nodes.push(DomNode {
        id,
        parent: Some(parent),
        children: Vec::new(),
        kind: NodeKind::Text(text.to_string()),
    });
    nodes[parent].children.push(id);
}

fn node_tag(nodes: &[DomNode], id: NodeId) -> Option<&str> {
    match &nodes[id].kind {
        NodeKind::Element(data) => Some(data.tag.as_str()),
        _ => None,
    }
}

fn close_open_p(nodes: &[DomNode], open: &mut Vec<NodeId>) {
    for idx in (1..open.len()).rev() {
        match node_tag(nodes, open[idx]) {
            Some("p") => {
                open.truncate(idx);
                break;
            }
            Some(tag) if P_CLOSE_BOUNDARIES.contains(&tag) => break,
            _ => {}
        }
    }
}

fn close_open_li(nodes: &[DomNode], open: &mut Vec<NodeId>) {
    for idx in (1..open.len()).rev() {
        match node_tag(nodes, open[idx]) {
            Some("li") => {
                open.truncate(idx);
                break;
            }
            Some("ul" | "ol" | "body") => break,
            _ => {}
        }
    }
}

// Parses a start tag beginning at `<` with ASCII letter at `pos + 1`.
// Returns (tag, attributes, self_closing, byte_offset_after_tag).
fn parse_start_tag(src: &str, pos: usize) -> (String, Vec<(String, String)>, bool, usize) {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut p = pos + 1;
    let name_start = p;
    while p < len && is_tag_name_byte(bytes[p]) {
        p += 1;
    }
    let tag = src[name_start..p].to_ascii_lowercase();
    let mut attributes: Vec<(String, String)> = Vec::new();
    loop {
        p = skip_ws(bytes, p);
        if p >= len {
            return (tag, attributes, false, len);
        }
        if bytes[p] == b'>' {
            return (tag, attributes, false, p + 1);
        }
        if bytes[p] == b'/' && p + 1 < len && bytes[p + 1] == b'>' {
            return (tag, attributes, true, p + 2);
        }
        let astart = p;
        while p < len && is_attr_name_byte(bytes[p]) {
            p += 1;
        }
        if p == astart {
            // Stray '/', '=', or non-name byte: consume one char safely.
            p += 1;
            continue;
        }
        let attr_name = src[astart..p].to_ascii_lowercase();
        let after_name = skip_ws(bytes, p);
        let mut value = String::new();
        if after_name < len && bytes[after_name] == b'=' {
            p = skip_ws(bytes, after_name + 1);
            if p < len && (bytes[p] == b'"' || bytes[p] == b'\'') {
                let quote = bytes[p];
                p += 1;
                let vstart = p;
                while p < len && bytes[p] != quote {
                    p += 1;
                }
                value = decode_entities(&src[vstart..p]);
                if p < len {
                    p += 1;
                }
            } else {
                let vstart = p;
                while p < len && !bytes[p].is_ascii_whitespace() && bytes[p] != b'>' {
                    p += 1;
                }
                value = decode_entities(&src[vstart..p]);
            }
        } else {
            p = after_name;
        }
        if !attributes.iter().any(|(k, _)| *k == attr_name) {
            attributes.push((attr_name, value));
        }
    }
}

impl HtmlDocument {
    pub fn parse(source: &str) -> Self {
        let mut byte_len = source.len().min(MAX_INPUT_BYTES);
        while !source.is_char_boundary(byte_len) {
            byte_len -= 1;
        }
        let src = &source[..byte_len];
        let bytes = src.as_bytes();
        let len = bytes.len();

        let mut nodes = vec![DomNode {
            id: 0,
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Document,
        }];
        let mut open: Vec<NodeId> = vec![0];
        let mut pos = 0;

        while pos < len {
            if bytes[pos] != b'<' {
                let start = pos;
                while pos < len && bytes[pos] != b'<' {
                    pos += 1;
                }
                let decoded = decode_entities(&src[start..pos]);
                let parent = *open.last().unwrap_or(&0);
                append_text(&mut nodes, parent, &decoded);
                continue;
            }

            let rest = &src[pos..];
            if rest.starts_with("<!--") {
                let data_start = pos + 4;
                // WHATWG abrupt-closing-of-empty-comment: `<!-->` and `<!--->`
                // close an empty comment immediately; otherwise scan for `-->`,
                // `--!>` or EOF.
                let (data_end, next_pos) = if rest.starts_with("<!-->") {
                    (data_start, pos + 5)
                } else if rest.starts_with("<!--->") {
                    (data_start, pos + 6)
                } else {
                    find_comment_end(bytes, data_start)
                };
                let data = &src[data_start..data_end];
                if nodes.len() < MAX_DOM_NODES {
                    let parent = *open.last().unwrap_or(&0);
                    let id = nodes.len();
                    nodes.push(DomNode {
                        id,
                        parent: Some(parent),
                        children: Vec::new(),
                        kind: NodeKind::Comment(data.to_string()),
                    });
                    nodes[parent].children.push(id);
                }
                pos = next_pos;
                continue;
            }
            if pos + 1 < len && (bytes[pos + 1] == b'!' || bytes[pos + 1] == b'?') {
                match bytes[pos + 2..].iter().position(|&b| b == b'>') {
                    Some(end) => pos = pos + 2 + end + 1,
                    None => pos = len,
                }
                continue;
            }
            if pos + 1 < len && bytes[pos + 1] == b'/' {
                let name_start = pos + 2;
                if name_start < len && bytes[name_start].is_ascii_alphabetic() {
                    let mut p = name_start;
                    while p < len && is_tag_name_byte(bytes[p]) {
                        p += 1;
                    }
                    let tag = src[name_start..p].to_ascii_lowercase();
                    let next_pos = match bytes[p..].iter().position(|&b| b == b'>') {
                        Some(end) => p + end + 1,
                        None => len,
                    };
                    if !is_void(&tag) {
                        let found = open
                            .iter()
                            .enumerate()
                            .rev()
                            .find(|(idx, &id)| {
                                *idx > 0 && node_tag(&nodes, id) == Some(tag.as_str())
                            })
                            .map(|(idx, _)| idx);
                        if let Some(idx) = found {
                            open.truncate(idx);
                        }
                    }
                    pos = next_pos;
                    continue;
                }
                // Malformed end tag such as `</ foo>`: treat `<` as literal text.
                let parent = *open.last().unwrap_or(&0);
                append_text(&mut nodes, parent, "<");
                pos += 1;
                continue;
            }
            if pos + 1 < len && bytes[pos + 1].is_ascii_alphabetic() {
                let (tag, attributes, self_closing, mut after) = parse_start_tag(src, pos);
                let parent = *open.last().unwrap_or(&0);

                if tag == "li" {
                    close_open_li(&nodes, &mut open);
                } else if P_CLOSING_TAGS.contains(&tag.as_str()) {
                    close_open_p(&nodes, &mut open);
                }
                let parent = *open.last().unwrap_or(&parent);

                if nodes.len() < MAX_DOM_NODES {
                    let id = nodes.len();
                    nodes.push(DomNode {
                        id,
                        parent: Some(parent),
                        children: Vec::new(),
                        kind: NodeKind::Element(ElementData {
                            tag: tag.clone(),
                            attributes,
                        }),
                    });
                    nodes[parent].children.push(id);

                    let is_rawtext = matches!(tag.as_str(), "script" | "style");
                    let is_escapable_raw = matches!(tag.as_str(), "title" | "textarea");
                    if is_rawtext || is_escapable_raw {
                        let content_start = after;
                        match find_raw_close(src, content_start, &tag) {
                            Some(close_start) => {
                                let raw = &src[content_start..close_start];
                                let text = if is_escapable_raw {
                                    decode_entities(raw)
                                } else {
                                    raw.to_string()
                                };
                                append_text(&mut nodes, id, &text);
                                let search_from = close_start + 2 + tag.len();
                                after = match bytes[search_from..].iter().position(|&b| b == b'>') {
                                    Some(end) => search_from + end + 1,
                                    None => len,
                                };
                            }
                            None => {
                                let raw = &src[content_start..];
                                let text = if is_escapable_raw {
                                    decode_entities(raw)
                                } else {
                                    raw.to_string()
                                };
                                append_text(&mut nodes, id, &text);
                                after = len;
                            }
                        }
                    } else if !is_void(&tag) && !self_closing && open.len() < MAX_DEPTH {
                        open.push(id);
                    }
                }
                pos = after;
                continue;
            }

            // Malformed '<' that starts nothing valid: keep it as literal text.
            let parent = *open.last().unwrap_or(&0);
            append_text(&mut nodes, parent, "<");
            pos += 1;
        }

        let mut doc = Self {
            nodes,
            root: 0,
            title: String::new(),
            live_values: HashMap::new(),
        };
        if let Some(first_title) = doc.elements_by_tag("title").first() {
            doc.title = collapse_whitespace(&doc.text_content(*first_title));
        }
        doc
    }

    pub fn node(&self, id: NodeId) -> &DomNode {
        &self.nodes[id]
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(id).and_then(|n| n.parent)
    }

    pub fn tag_name(&self, id: NodeId) -> Option<&str> {
        self.nodes.get(id).and_then(|n| match &n.kind {
            NodeKind::Element(data) => Some(data.tag.as_str()),
            _ => None,
        })
    }

    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        match self.nodes.get(id).map(|n| &n.kind) {
            Some(NodeKind::Element(data)) => data.attr(name),
            _ => None,
        }
    }

    pub fn text_content(&self, id: NodeId) -> String {
        let mut out = String::new();
        if id >= self.nodes.len() {
            return out;
        }
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            match &self.nodes[cur].kind {
                NodeKind::Text(text) => out.push_str(text),
                NodeKind::Comment(text) => {
                    if cur == id {
                        out.push_str(text);
                    }
                }
                NodeKind::Element(_) | NodeKind::Document | NodeKind::DocumentFragment => {
                    stack.extend(self.nodes[cur].children.iter().rev().copied());
                }
            }
        }
        out
    }

    pub fn body(&self) -> NodeId {
        self.elements_by_tag("body")
            .into_iter()
            .next()
            .unwrap_or(self.root)
    }

    pub fn elements_by_tag(&self, tag: &str) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![self.root];
        while let Some(cur) = stack.pop() {
            if self
                .tag_name(cur)
                .is_some_and(|t| t.eq_ignore_ascii_case(tag))
            {
                out.push(cur);
            }
            stack.extend(self.nodes[cur].children.iter().rev().copied());
        }
        out
    }

    pub fn find_by_id(&self, id_value: &str) -> Option<NodeId> {
        let mut stack = vec![self.root];
        while let Some(cur) = stack.pop() {
            if self.attr(cur, "id") == Some(id_value) {
                return Some(cur);
            }
            stack.extend(self.nodes[cur].children.iter().rev().copied());
        }
        None
    }

    pub fn links(&self) -> Vec<(NodeId, String, String)> {
        let mut out = Vec::new();
        for id in self.elements_by_tag("a") {
            if let Some(href) = self.attr(id, "href") {
                let trimmed = href.trim();
                if !trimmed.is_empty() {
                    let label = collapse_whitespace(&self.text_content(id));
                    out.push((id, trimmed.to_string(), label));
                }
            }
        }
        out
    }

    pub fn to_outline_text(&self, max_chars: usize) -> String {
        enum Walk {
            Enter(NodeId),
            Close,
        }

        fn append_inline(raw: &mut String, text: &str) {
            if text.is_empty() {
                return;
            }
            let need_space = raw
                .chars()
                .next_back()
                .is_some_and(|c| c != '\n' && c != ' ' && c != '\t');
            if need_space {
                raw.push(' ');
            }
            raw.push_str(text);
        }

        fn ensure_newline(raw: &mut String) {
            if !raw.is_empty() && !raw.ends_with('\n') {
                raw.push('\n');
            }
        }

        let body = self.body();
        let mut raw = String::new();
        let mut stack = vec![Walk::Enter(body)];
        while let Some(task) = stack.pop() {
            match task {
                Walk::Close => raw.push('\n'),
                Walk::Enter(id) => match &self.nodes[id].kind {
                    NodeKind::Text(text) => {
                        let collapsed = collapse_whitespace(text);
                        append_inline(&mut raw, &collapsed);
                    }
                    NodeKind::Comment(_) => {}
                    NodeKind::Document | NodeKind::DocumentFragment => {
                        for &child in self.nodes[id].children.iter().rev() {
                            stack.push(Walk::Enter(child));
                        }
                    }
                    NodeKind::Element(data) => {
                        let tag = data.tag.as_str();
                        if OUTLINE_SKIP_TAGS.contains(&tag) {
                            continue;
                        }
                        if tag == "a" {
                            if let Some(href) = data.attr("href") {
                                let href = href.trim();
                                if !href.is_empty() {
                                    let label = collapse_whitespace(&self.text_content(id));
                                    let text = if label.is_empty() {
                                        href.to_string()
                                    } else {
                                        format!("{label} ({href})")
                                    };
                                    append_inline(&mut raw, &text);
                                    continue;
                                }
                            }
                        }
                        if tag == "br" {
                            ensure_newline(&mut raw);
                            continue;
                        }
                        let heading_level = match tag {
                            "h1" => Some(1),
                            "h2" => Some(2),
                            "h3" => Some(3),
                            "h4" => Some(4),
                            "h5" => Some(5),
                            "h6" => Some(6),
                            _ => None,
                        };
                        let is_block = OUTLINE_BLOCK_TAGS.contains(&tag);
                        if is_block {
                            ensure_newline(&mut raw);
                            if let Some(level) = heading_level {
                                for _ in 0..level {
                                    raw.push('#');
                                }
                                raw.push(' ');
                            } else if tag == "li" {
                                raw.push_str("- ");
                            }
                            stack.push(Walk::Close);
                        }
                        for &child in self.nodes[id].children.iter().rev() {
                            stack.push(Walk::Enter(child));
                        }
                    }
                },
            }
        }

        let cleaned = raw
            .split('\n')
            .map(collapse_whitespace)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let mut end = cleaned.len().min(max_chars);
        while !cleaned.is_char_boundary(end) {
            end -= 1;
        }
        cleaned[..end].to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_edge_cases() {
        assert_eq!(
            decode_entities("&amp;&lt;&gt;&quot;&apos;&nbsp;"),
            "&<>\"' "
        );
        assert_eq!(
            decode_entities("&#0;&#xD800;&#x110000;"),
            "\u{FFFD}\u{FFFD}\u{FFFD}"
        );
        assert_eq!(decode_entities("&bogus; &#65 &amp"), "&bogus; &#65 &amp");
    }

    #[test]
    fn node_cap_bounded() {
        let mut html = String::new();
        for i in 0..60_000 {
            html.push_str(&format!("<p id=\"p{i}\">x</p>"));
        }
        let doc = HtmlDocument::parse(&html);
        assert!(doc.nodes.len() <= 50_000);
        assert_eq!(doc.nodes[0].kind, NodeKind::Document);
    }
}
