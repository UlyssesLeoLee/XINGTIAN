//! Pure-`std` deterministic CSS subset parser and cascade engine.
//!
//! Honesty boundary: this module implements a small, deterministic CSS subset
//! (tag / `*` / `.class` / `#id` compound selectors, descendant combinator, selector
//! lists, simple inheritance and specificity cascade, inline `style` overrides).
//! It is **NOT** complete CSS2/CSS3, has no flexbox/grid layout engine (note:
//! `display: flex` and `display: grid` are mapped to `Display::Block` as a layout
//! fallback), ignores `!important` and `@media`/`@supports` etc. blocks as a whole,
//! runs **NO** JavaScript, and does **NOT** provide Chromium/browser compatibility
//! or security acceptance.

use crate::html::{HtmlDocument, NodeId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    Block,
    Inline,
    InlineBlock,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComputedStyle {
    pub display: Display,
    pub color: (u8, u8, u8),
    pub background_color: Option<(u8, u8, u8)>,
    pub font_size: f32, // px
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub margin: [f32; 4],  // [top, right, bottom, left] px
    pub padding: [f32; 4], // [top, right, bottom, left] px
    pub border_width: f32, // px, 0.0 = none
    pub border_color: (u8, u8, u8),
    pub text_align: TextAlign,
    pub width: Option<f32>, // px only
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            color: (0, 0, 0),
            background_color: None,
            font_size: 16.0,
            bold: false,
            italic: false,
            underline: false,
            margin: [0.0; 4],
            padding: [0.0; 4],
            border_width: 0.0,
            border_color: (0, 0, 0),
            text_align: TextAlign::Left,
            width: None,
        }
    }
}

#[derive(Clone, Debug)]
struct Compound {
    tag: Option<String>,
    ids: Vec<String>,
    classes: Vec<String>,
}

#[derive(Clone, Debug)]
struct ComplexSelector {
    compounds: Vec<Compound>, // left-to-right; last is rightmost
    ids: usize,
    classes: usize,
    tags: usize,
}

#[derive(Clone, Debug)]
struct Rule {
    selectors: Vec<ComplexSelector>,
    declarations: Vec<(String, String)>,
    order: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Stylesheet {
    rules: Vec<Rule>,
}

fn strip_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn split_top_level(input: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut start = 0;
    for (idx, ch) in input.char_indices() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if c == sep && depth == 0 => {
                parts.push(&input[start..idx]);
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&input[start..]);
    parts
}

// Starting at an opening '{', finds index just past its matching '}'.
fn skip_balanced_braces(s: &str, open_brace: usize) -> usize {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    for (rel_idx, ch) in s[open_brace..].char_indices() {
        let abs = open_brace + rel_idx;
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return abs + 1;
                }
            }
            _ => {}
        }
    }
    s.len()
}

fn parse_declaration_pairs(decls: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in split_top_level(decls, ';') {
        let Some(colon) = part.find(':') else {
            continue;
        };
        let prop = part[..colon].trim().to_ascii_lowercase();
        let value = part[colon + 1..].trim().to_string();
        if !prop.is_empty() && !value.is_empty() {
            out.push((prop, value));
        }
    }
    out
}

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

fn parse_compound(s: &str) -> Option<Compound> {
    if s.is_empty() {
        return None;
    }
    let mut rest = s;
    let tag = if let Some(r) = rest.strip_prefix('*') {
        rest = r;
        None
    } else if rest.starts_with('.') || rest.starts_with('#') {
        None
    } else {
        let end = rest.find(|c: char| !is_ident_char(c)).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        let t = rest[..end].to_ascii_lowercase();
        rest = &rest[end..];
        Some(t)
    };
    let mut ids = Vec::new();
    let mut classes = Vec::new();
    while !rest.is_empty() {
        let sigil = rest.chars().next()?;
        if sigil != '.' && sigil != '#' {
            return None;
        }
        let after = &rest[1..];
        let end = after
            .find(|c: char| !is_ident_char(c))
            .unwrap_or(after.len());
        if end == 0 {
            return None;
        }
        let ident = after[..end].to_string();
        if sigil == '.' {
            classes.push(ident);
        } else {
            ids.push(ident);
        }
        rest = &after[end..];
    }
    Some(Compound { tag, ids, classes })
}

fn parse_complex_selector(s: &str) -> Option<ComplexSelector> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Only descendant combinator and tag/*/class/id compounds are supported.
    // Pseudo-classes/elements (`:`), attribute selectors, child/sibling combinators,
    // and functional pseudo selectors are deliberately ignored rather than misapplied.
    if trimmed
        .chars()
        .any(|c| matches!(c, ':' | '[' | ']' | '>' | '+' | '~' | '(' | ')'))
    {
        return None;
    }
    let mut compounds = Vec::new();
    let mut ids = 0;
    let mut classes = 0;
    let mut tags = 0;
    for part in trimmed.split_whitespace() {
        let comp = parse_compound(part)?;
        ids += comp.ids.len();
        classes += comp.classes.len();
        if comp.tag.is_some() {
            tags += 1;
        }
        compounds.push(comp);
    }
    if compounds.is_empty() {
        return None;
    }
    Some(ComplexSelector {
        compounds,
        ids,
        classes,
        tags,
    })
}

fn matches_compound(doc: &HtmlDocument, node: NodeId, comp: &Compound) -> bool {
    let Some(tag) = doc.tag_name(node) else {
        return false;
    };
    if let Some(want) = &comp.tag {
        if tag != want.as_str() {
            return false;
        }
    }
    for id in &comp.ids {
        if doc.attr(node, "id") != Some(id.as_str()) {
            return false;
        }
    }
    if !comp.classes.is_empty() {
        let Some(class_attr) = doc.attr(node, "class") else {
            return false;
        };
        for cls in &comp.classes {
            if !class_attr.split_whitespace().any(|c| c == cls.as_str()) {
                return false;
            }
        }
    }
    true
}

fn matches_selector(doc: &HtmlDocument, node: NodeId, sel: &ComplexSelector) -> bool {
    let last = sel.compounds.len() - 1;
    if !matches_compound(doc, node, &sel.compounds[last]) {
        return false;
    }
    let mut current = node;
    for comp in sel.compounds[..last].iter().rev() {
        let mut anc = doc.parent(current);
        let mut found = None;
        while let Some(a) = anc {
            if matches_compound(doc, a, comp) {
                found = Some(a);
                break;
            }
            anc = doc.parent(a);
        }
        match found {
            Some(a) => current = a,
            None => return false,
        }
    }
    true
}

impl Stylesheet {
    pub fn parse(css_text: &str) -> Self {
        let cleaned = strip_comments(css_text);
        let len = cleaned.len();
        let mut pos = 0;
        let mut rules = Vec::new();
        let mut order_counter = 0usize;

        while pos < len {
            while pos < len {
                let ch = cleaned[pos..].chars().next().unwrap_or(' ');
                if ch.is_whitespace() || ch == ';' || ch == '}' {
                    pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            if pos >= len {
                break;
            }
            if cleaned[pos..].starts_with('@') {
                let tail = &cleaned[pos..];
                let semi = tail.find(';');
                let open = tail.find('{');
                match (semi, open) {
                    (Some(s), Some(b)) if s < b => pos = pos + s + 1,
                    (_, Some(b)) => pos += skip_balanced_braces(tail, b),
                    (Some(s), None) => pos = pos + s + 1,
                    (None, None) => break,
                }
                continue;
            }

            let Some(rel_open) = cleaned[pos..].find('{') else {
                break;
            };
            let brace_open = pos + rel_open;
            let prelude = &cleaned[pos..brace_open];
            let rule_end = skip_balanced_braces(&cleaned, brace_open);
            let inner_start = brace_open + 1;
            let inner_end = if rule_end >= brace_open + 2
                && rule_end <= len
                && cleaned[..rule_end].ends_with('}')
            {
                rule_end - 1
            } else {
                len
            };
            let decls_str = if inner_end >= inner_start {
                &cleaned[inner_start..inner_end]
            } else {
                ""
            };

            let order = order_counter;
            order_counter += 1;
            let declarations = parse_declaration_pairs(decls_str);
            let mut selectors = Vec::new();
            for part in split_top_level(prelude, ',') {
                if let Some(sel) = parse_complex_selector(part) {
                    selectors.push(sel);
                }
            }
            if !selectors.is_empty() && !declarations.is_empty() {
                rules.push(Rule {
                    selectors,
                    declarations,
                    order,
                });
            }
            pos = rule_end.max(pos + 1);
        }

        Self { rules }
    }

    pub fn from_html_styles(doc: &HtmlDocument) -> Self {
        let parts: Vec<String> = doc
            .elements_by_tag("style")
            .into_iter()
            .map(|id| doc.text_content(id))
            .collect();
        Self::from_ordered_css_parts(&parts)
    }

    /// Build one cascade from CSS text segments already ordered by document source
    /// position (external `<link>` sheets and inline `<style>` blocks interleaved).
    /// Joining before `parse` keeps `rule.order` globally monotonic across sheets;
    /// inline `style` attributes are still applied after all rules in `style_for`.
    pub fn from_ordered_css_parts(parts: &[String]) -> Self {
        Self::parse(&parts.join("\n"))
    }

    pub fn style_for(
        &self,
        doc: &HtmlDocument,
        node: NodeId,
        parent: &ComputedStyle,
    ) -> ComputedStyle {
        let mut style = ComputedStyle {
            color: parent.color,
            font_size: parent.font_size,
            bold: parent.bold,
            italic: parent.italic,
            text_align: parent.text_align,
            ..ComputedStyle::default()
        };

        if let Some(tag) = doc.tag_name(node) {
            apply_tag_defaults(&mut style, tag);
        }

        let mut matched: Vec<((usize, usize, usize, usize), usize)> = Vec::new();
        for (idx, rule) in self.rules.iter().enumerate() {
            let mut best: Option<(usize, usize, usize, usize)> = None;
            for sel in &rule.selectors {
                if matches_selector(doc, node, sel) {
                    let spec = (sel.ids, sel.classes, sel.tags, rule.order);
                    if best.is_none_or(|b| spec > b) {
                        best = Some(spec);
                    }
                }
            }
            if let Some(spec) = best {
                matched.push((spec, idx));
            }
        }
        matched.sort_by_key(|(spec, _)| *spec);
        for (_, idx) in matched {
            for (prop, value) in &self.rules[idx].declarations {
                apply_declaration(&mut style, prop, value, parent.font_size);
            }
        }

        if let Some(inline) = doc.attr(node, "style") {
            parse_declarations(&mut style, inline, parent.font_size);
        }

        style
    }
}

fn apply_tag_defaults(style: &mut ComputedStyle, tag: &str) {
    const BLOCK_TAGS: &[&str] = &[
        "html",
        "body",
        "div",
        "p",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "ul",
        "ol",
        "li",
        "section",
        "article",
        "header",
        "footer",
        "main",
        "nav",
        "aside",
        "pre",
        "blockquote",
        "table",
        "thead",
        "tbody",
        "tr",
        "form",
        "address",
        "hr",
        "dl",
        "dt",
        "dd",
        "figure",
    ];
    if BLOCK_TAGS.contains(&tag) {
        style.display = Display::Block;
    }
    match tag {
        "body" => {
            style.margin = [8.0, 8.0, 8.0, 8.0];
            style.font_size = 16.0;
        }
        "p" | "ul" | "ol" | "pre" | "blockquote" | "dl" => {
            style.margin = [10.0, 0.0, 10.0, 0.0];
        }
        "li" => style.margin = [0.0, 0.0, 0.0, 18.0],
        "h1" => {
            style.font_size = 32.0;
            style.bold = true;
            style.margin = [18.0, 0.0, 18.0, 0.0];
        }
        "h2" => {
            style.font_size = 24.0;
            style.bold = true;
            style.margin = [14.0, 0.0, 14.0, 0.0];
        }
        "h3" => {
            style.font_size = 20.0;
            style.bold = true;
            style.margin = [12.0, 0.0, 12.0, 0.0];
        }
        "h4" => {
            style.font_size = 18.0;
            style.bold = true;
        }
        "h5" => {
            style.font_size = 16.0;
            style.bold = true;
        }
        "h6" => {
            style.font_size = 14.0;
            style.bold = true;
        }
        "a" => {
            style.display = Display::Inline;
            style.color = (0, 72, 204);
            style.underline = true;
        }
        "strong" | "b" | "th" => style.bold = true,
        "em" | "i" => style.italic = true,
        "u" => style.underline = true,
        "button" | "input" | "select" | "textarea" => {
            style.display = Display::InlineBlock;
            style.border_width = 1.5;
            style.border_color = (40, 40, 40);
            style.padding = [4.0, 8.0, 4.0, 8.0];
            style.background_color = Some((238, 238, 232));
            style.margin = [2.0, 4.0, 2.0, 4.0];
            if tag == "input" {
                style.width = Some(160.0);
            }
            if tag == "button" {
                style.bold = false;
            }
        }
        _ => {}
    }
    if tag == "pre" {
        style.font_size = 14.0;
    }
    if tag == "hr" {
        style.display = Display::Block;
        style.background_color = Some((120, 120, 120));
        style.margin = [8.0, 0.0, 8.0, 0.0];
        style.border_width = 0.0;
    }
    const HIDDEN: &[&str] = &[
        "script", "style", "head", "meta", "title", "link", "noscript", "template",
    ];
    if HIDDEN.contains(&tag) {
        style.display = Display::None;
    }
}

fn hex_val(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|v| v as u8)
}

fn named_color(name: &str) -> Option<(u8, u8, u8)> {
    Some(match name {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "orange" => (255, 165, 0),
        "purple" => (128, 0, 128),
        "gray" | "grey" => (128, 128, 128),
        "silver" => (192, 192, 192),
        "navy" => (0, 0, 128),
        "teal" => (0, 128, 128),
        "maroon" => (128, 0, 0),
        "lime" => (0, 255, 0),
        "pink" => (255, 192, 203),
        "lightgray" => (211, 211, 211),
        "lightblue" => (173, 216, 230),
        "darkblue" => (0, 0, 139),
        "darkgreen" => (0, 100, 0),
        "gold" => (255, 215, 0),
        "beige" => (245, 245, 220),
        "coral" => (255, 127, 80),
        "tomato" => (255, 99, 71),
        "crimson" => (220, 20, 60),
        "royalblue" => (65, 105, 225),
        "slateblue" => (106, 90, 205),
        "whitesmoke" => (245, 245, 245),
        _ => return None,
    })
}

fn parse_color(raw: &str) -> Option<(u8, u8, u8)> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let bytes = hex.as_bytes();
        if bytes.iter().all(|b| b.is_ascii_hexdigit()) {
            match bytes.len() {
                3 | 4 => {
                    // 4-digit #rgba: ignore alpha.
                    let r = hex_val(bytes[0])? * 17;
                    let g = hex_val(bytes[1])? * 17;
                    let b = hex_val(bytes[2])? * 17;
                    return Some((r, g, b));
                }
                6 | 8 => {
                    // 8-digit #rrggbbaa: ignore alpha.
                    let r = hex_val(bytes[0])? * 16 + hex_val(bytes[1])?;
                    let g = hex_val(bytes[2])? * 16 + hex_val(bytes[3])?;
                    let b = hex_val(bytes[4])? * 16 + hex_val(bytes[5])?;
                    return Some((r, g, b));
                }
                _ => return None,
            }
        }
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() != 3 {
            return None;
        }
        let r = parts[0].trim().parse::<u8>().ok()?;
        let g = parts[1].trim().parse::<u8>().ok()?;
        let b = parts[2].trim().parse::<u8>().ok()?;
        return Some((r, g, b));
    }
    named_color(&lower)
}

fn parse_length_clamped(raw: &str, min: f32, max: f32, allow_auto: bool) -> Option<f32> {
    let s = raw.trim().to_ascii_lowercase();
    if allow_auto && s == "auto" {
        return Some(0.0);
    }
    let num_part = s.strip_suffix("px").unwrap_or(&s);
    if num_part.trim().is_empty() || num_part.trim().contains(char::is_whitespace) {
        return None;
    }
    let v = num_part.trim().parse::<f32>().ok()?;
    if !v.is_finite() {
        return None;
    }
    Some(v.clamp(min, max))
}

fn parse_font_size(raw: &str, parent_font_size: f32) -> Option<f32> {
    let s = raw.trim().to_ascii_lowercase();
    let base = match s.as_str() {
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(20.0),
        "x-large" => Some(24.0),
        _ => {
            if let Some(em) = s.strip_suffix("em") {
                let mult = em.trim().parse::<f32>().ok()?;
                if mult.is_finite() {
                    Some(mult * parent_font_size)
                } else {
                    None
                }
            } else {
                let px = s.strip_suffix("px").unwrap_or(&s);
                if px.trim().is_empty() || px.trim().contains(char::is_whitespace) {
                    None
                } else {
                    px.trim().parse::<f32>().ok().filter(|v| v.is_finite())
                }
            }
        }
    }?;
    Some(base.clamp(6.0, 96.0))
}

fn parse_box_shorthand(raw: &str) -> Option<[f32; 4]> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    let mut vals = Vec::new();
    for tok in &tokens {
        vals.push(parse_length_clamped(tok, 0.0, 300.0, true)?);
    }
    match vals.as_slice() {
        [a] => Some([*a, *a, *a, *a]),
        [a, b] => Some([*a, *b, *a, *b]),
        [a, b, c] => Some([*a, *b, *c, *b]),
        [a, b, c, d] => Some([*a, *b, *c, *d]),
        _ => None,
    }
}

fn apply_declaration(style: &mut ComputedStyle, prop: &str, value: &str, parent_font_size: f32) {
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    match prop {
        "display" => match lower.as_str() {
            "none" => style.display = Display::None,
            "block" | "flex" | "grid" => style.display = Display::Block,
            "inline" => style.display = Display::Inline,
            "inline-block" => style.display = Display::InlineBlock,
            _ => {}
        },
        "color" => {
            if let Some(c) = parse_color(v) {
                style.color = c;
            }
        }
        "background-color" => {
            if lower == "transparent" {
                style.background_color = None;
            } else if let Some(c) = parse_color(v) {
                style.background_color = Some(c);
            }
        }
        "background" => {
            let tokens: Vec<&str> = v.split_whitespace().collect();
            if tokens.len() == 1 {
                if tokens[0].eq_ignore_ascii_case("transparent") {
                    style.background_color = None;
                } else if let Some(c) = parse_color(tokens[0]) {
                    style.background_color = Some(c);
                }
            }
        }
        "font-size" => {
            if let Some(fs) = parse_font_size(v, parent_font_size) {
                style.font_size = fs;
            }
        }
        "font-weight" => match lower.as_str() {
            "bold" | "bolder" => style.bold = true,
            "normal" => style.bold = false,
            _ => {
                if let Ok(n) = lower.parse::<i32>() {
                    style.bold = n >= 600;
                }
            }
        },
        "font-style" => match lower.as_str() {
            "italic" | "oblique" => style.italic = true,
            "normal" => style.italic = false,
            _ => {}
        },
        "text-decoration" | "text-decoration-line" => {
            if lower.contains("underline") {
                style.underline = true;
            } else if lower.contains("none") {
                style.underline = false;
            }
        }
        "text-align" => match lower.as_str() {
            "left" => style.text_align = TextAlign::Left,
            "center" => style.text_align = TextAlign::Center,
            "right" => style.text_align = TextAlign::Right,
            _ => {}
        },
        "margin" => {
            if let Some(m) = parse_box_shorthand(v) {
                style.margin = m;
            }
        }
        "padding" => {
            if let Some(p) = parse_box_shorthand(v) {
                style.padding = p;
            }
        }
        "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => {
            if let Some(val) = single_box_value(v) {
                match prop {
                    "margin-top" => style.margin[0] = val,
                    "margin-right" => style.margin[1] = val,
                    "margin-bottom" => style.margin[2] = val,
                    _ => style.margin[3] = val,
                }
            }
        }
        "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => {
            if let Some(val) = single_box_value(v) {
                match prop {
                    "padding-top" => style.padding[0] = val,
                    "padding-right" => style.padding[1] = val,
                    "padding-bottom" => style.padding[2] = val,
                    _ => style.padding[3] = val,
                }
            }
        }
        "border" => {
            let tokens: Vec<&str> = v.split_whitespace().collect();
            if lower == "none" {
                style.border_width = 0.0;
            } else {
                for tok in &tokens {
                    if let Some(w) = parse_border_width(tok) {
                        style.border_width = w;
                        break;
                    }
                }
            }
            let mut color = None;
            for tok in &tokens {
                if let Some(c) = parse_color(tok) {
                    color = Some(c);
                }
            }
            if let Some(c) = color {
                style.border_color = c;
            }
        }
        "border-width" => {
            if let Some(w) = parse_border_width(v) {
                style.border_width = w;
            }
        }
        "border-color" => {
            let tokens: Vec<&str> = v.split_whitespace().collect();
            if tokens.len() == 1 {
                if let Some(c) = parse_color(tokens[0]) {
                    style.border_color = c;
                }
            }
        }
        "width" => {
            if let Some(w) = parse_length_clamped(v, 10.0, 4000.0, false) {
                style.width = Some(w);
            }
        }
        _ => {}
    }
}

fn single_box_value(v: &str) -> Option<f32> {
    let tokens: Vec<&str> = v.split_whitespace().collect();
    if tokens.len() == 1 {
        parse_length_clamped(tokens[0], 0.0, 300.0, true)
    } else {
        None
    }
}

fn parse_border_width(raw: &str) -> Option<f32> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.len() != 1 {
        return None;
    }
    let s = tokens[0].trim().to_ascii_lowercase();
    if s == "none" {
        return Some(0.0);
    }
    let num = s.strip_suffix("px").unwrap_or(&s);
    let v = num.parse::<f32>().ok()?;
    if !v.is_finite() || v < 0.0 {
        return None;
    }
    Some(v.min(300.0))
}

fn parse_declarations(style: &mut ComputedStyle, decls: &str, parent_font_size: f32) {
    for (prop, value) in parse_declaration_pairs(decls) {
        apply_declaration(style, &prop, &value, parent_font_size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_lengths() {
        assert_eq!(parse_color("#abc"), Some((170, 187, 204)));
        assert_eq!(parse_color("rgb(1, 2, 3)"), Some((1, 2, 3)));
        assert_eq!(parse_color("notacolor"), None);
        assert_eq!(
            parse_box_shorthand("10px 20px"),
            Some([10.0, 20.0, 10.0, 20.0])
        );
    }
}
