use aiweb_core::html::{HtmlDocument, NodeId};

pub(crate) fn collect_matching_preorder<F>(
    doc: &HtmlDocument,
    predicate: &F,
    out: &mut Vec<NodeId>,
    max_items: usize,
) where
    F: Fn(NodeId) -> bool,
{
    if max_items == 0 {
        return;
    }
    let mut stack = vec![doc.root];
    while let Some(cur) = stack.pop() {
        if predicate(cur) {
            out.push(cur);
            if out.len() >= max_items {
                return;
            }
        }
        if let Some(node) = doc.nodes.get(cur) {
            stack.extend(node.children.iter().rev().copied());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
}

struct CompoundSelector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, Option<String>)>,
}

struct SelectorChain {
    parts: Vec<(Option<Combinator>, CompoundSelector)>,
}

enum RawToken {
    Compound(String),
    Child,
    Space,
}

fn tokenize_group(group: &str) -> Result<Vec<RawToken>, String> {
    let mut tokens = Vec::new();
    let mut buf = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let flush = |buf: &mut String, tokens: &mut Vec<RawToken>| {
        if !buf.is_empty() {
            tokens.push(RawToken::Compound(std::mem::take(buf)));
        }
    };
    for ch in group.chars() {
        if let Some(q) = quote {
            buf.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '[' => {
                depth += 1;
                buf.push(ch);
            }
            ']' => {
                if depth == 0 {
                    return Err("unmatched ']' in selector".to_string());
                }
                depth -= 1;
                buf.push(ch);
            }
            '\'' | '"' if depth > 0 => {
                quote = Some(ch);
                buf.push(ch);
            }
            ' ' | '\t' | '\n' | '\r' if depth == 0 => {
                flush(&mut buf, &mut tokens);
                if !matches!(tokens.last(), Some(RawToken::Space) | None) {
                    tokens.push(RawToken::Space);
                }
            }
            '>' if depth == 0 => {
                flush(&mut buf, &mut tokens);
                tokens.push(RawToken::Child);
            }
            ':' if depth == 0 => {
                return Err(
                    "unsupported pseudo-class/pseudo-element ':': selector subset supports tag, *, #id, .class, [attr], [attr='v'], descendant, child '>', comma"
                        .to_string(),
                );
            }
            other => buf.push(other),
        }
    }
    if depth != 0 || quote.is_some() {
        return Err("unbalanced brackets or quotes in selector".to_string());
    }
    flush(&mut buf, &mut tokens);
    Ok(tokens)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn parse_compound(s: &str) -> Result<CompoundSelector, String> {
    if s.is_empty() {
        return Err("empty compound selector".to_string());
    }
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut tag: Option<String> = None;
    if i < bytes.len() && bytes[i] == b'*' {
        i += 1;
    } else {
        let start = i;
        while i < bytes.len() && is_ident_byte(bytes[i]) {
            i += 1;
        }
        if i > start {
            tag = Some(s[start..i].to_ascii_lowercase());
        }
    }
    let mut id = None;
    let mut classes = Vec::new();
    let mut attrs = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'.' => {
                i += 1;
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                if start == i {
                    return Err(format!("empty class name in compound selector '{s}'"));
                }
                classes.push(s[start..i].to_string());
            }
            b'#' => {
                i += 1;
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                if start == i {
                    return Err(format!("empty id in compound selector '{s}'"));
                }
                id = Some(s[start..i].to_string());
            }
            b'[' => {
                let Some(close_rel) = s[i + 1..].find(']') else {
                    return Err("unclosed '[' in compound selector".to_string());
                };
                let inner = &s[i + 1..i + 1 + close_rel];
                i = i + 1 + close_rel + 1;
                let trimmed = inner.trim();
                if trimmed.is_empty() {
                    return Err("empty [] attribute selector".to_string());
                }
                if let Some(eq) = trimmed.find('=') {
                    let name = trimmed[..eq].trim();
                    let val_raw = trimmed[eq + 1..].trim();
                    if name.is_empty() || !name.bytes().all(is_ident_byte) || val_raw.is_empty() {
                        return Err(format!("invalid attribute selector '[{trimmed}]'"));
                    }
                    let first = val_raw.as_bytes()[0];
                    let value = if first == b'"' || first == b'\'' {
                        if val_raw.len() < 2 || !val_raw.ends_with(first as char) {
                            return Err(format!(
                                "unclosed quote in attribute selector '[{trimmed}]'"
                            ));
                        }
                        val_raw[1..val_raw.len() - 1].to_string()
                    } else {
                        if val_raw.chars().any(char::is_whitespace) {
                            return Err(format!("unquoted value with whitespace in '[{trimmed}]'"));
                        }
                        val_raw.to_string()
                    };
                    attrs.push((name.to_ascii_lowercase(), Some(value)));
                } else {
                    if !trimmed.bytes().all(is_ident_byte) {
                        return Err(format!("invalid attribute name '{trimmed}'"));
                    }
                    attrs.push((trimmed.to_ascii_lowercase(), None));
                }
            }
            _ => {
                let ch = s[i..].chars().next().unwrap_or('?');
                return Err(format!(
                    "unsupported selector token '{ch}' in compound '{s}' (pseudo-selectors, sibling '+'/'~' and unsupported syntax are rejected)"
                ));
            }
        }
    }
    Ok(CompoundSelector {
        tag,
        id,
        classes,
        attrs,
    })
}

fn parse_selector_group(group: &str) -> Result<SelectorChain, String> {
    let trimmed = group.trim();
    if trimmed.is_empty() {
        return Err("empty selector group".to_string());
    }
    let tokens = tokenize_group(trimmed)?;
    let mut i = 0usize;
    while i < tokens.len() && matches!(tokens[i], RawToken::Space) {
        i += 1;
    }
    let mut parts: Vec<(Option<Combinator>, CompoundSelector)> = Vec::new();
    let mut pending_comb: Option<Combinator> = None;
    while i < tokens.len() {
        let RawToken::Compound(text) = &tokens[i] else {
            return Err("expected compound selector, found combinator".to_string());
        };
        let compound = parse_compound(text.trim())?;
        parts.push((pending_comb, compound));
        i += 1;
        if i >= tokens.len() {
            break;
        }
        let mut saw_space = false;
        while i < tokens.len() && matches!(tokens[i], RawToken::Space) {
            saw_space = true;
            i += 1;
        }
        if i >= tokens.len() {
            break;
        }
        match &tokens[i] {
            RawToken::Child => {
                i += 1;
                while i < tokens.len() && matches!(tokens[i], RawToken::Space) {
                    i += 1;
                }
                if i >= tokens.len() || !matches!(tokens[i], RawToken::Compound(_)) {
                    return Err(
                        "child combinator '>' must be followed by a compound selector".to_string(),
                    );
                }
                pending_comb = Some(Combinator::Child);
            }
            RawToken::Compound(_) if saw_space => {
                pending_comb = Some(Combinator::Descendant);
            }
            _ => return Err("unexpected combinator sequence in selector".to_string()),
        }
    }
    if parts.is_empty() {
        return Err("selector group contains no compounds".to_string());
    }
    Ok(SelectorChain { parts })
}

fn matches_compound(doc: &HtmlDocument, node_id: NodeId, comp: &CompoundSelector) -> bool {
    let Some(tag) = doc.tag_name(node_id) else {
        return false; // Document and Text nodes never match element selectors.
    };
    if let Some(want_tag) = &comp.tag {
        if !tag.eq_ignore_ascii_case(want_tag) {
            return false;
        }
    }
    if let Some(want_id) = &comp.id {
        if doc.attr(node_id, "id") != Some(want_id.as_str()) {
            return false;
        }
    }
    if !comp.classes.is_empty() {
        let class_attr = doc.attr(node_id, "class").unwrap_or("");
        for want_class in &comp.classes {
            if !class_attr.split_whitespace().any(|have| have == want_class) {
                return false;
            }
        }
    }
    for (attr_name, want_val) in &comp.attrs {
        let Some(actual) = doc.attr(node_id, attr_name) else {
            return false;
        };
        if let Some(expected) = want_val {
            if actual != expected {
                return false;
            }
        }
    }
    true
}

fn matches_chain(doc: &HtmlDocument, node_id: NodeId, chain: &SelectorChain, pos: usize) -> bool {
    if !matches_compound(doc, node_id, &chain.parts[pos].1) {
        return false;
    }
    if pos == 0 {
        return true;
    }
    match chain.parts[pos].0 {
        Some(Combinator::Child) => doc
            .parent(node_id)
            .is_some_and(|parent| matches_chain(doc, parent, chain, pos - 1)),
        Some(Combinator::Descendant) => {
            let mut cur_parent = doc.parent(node_id);
            while let Some(anc) = cur_parent {
                if matches_chain(doc, anc, chain, pos - 1) {
                    return true;
                }
                cur_parent = doc.parent(anc);
            }
            false
        }
        None => true,
    }
}

/// Deterministic CSS-subset selector query over `HtmlDocument`.
/// Supported: tag, `*`, `#id`, `.class` (multiple), `[attr]`, `[attr="v"]`,
/// compound selectors, descendant whitespace, child `>`, comma groups.
/// Explicitly rejects unsupported pseudo-classes/pseudo-elements with `Err`.
pub fn selector_query(
    doc: &HtmlDocument,
    selector: &str,
    max_items: usize,
) -> Result<Vec<NodeId>, String> {
    if max_items == 0 {
        return Ok(Vec::new());
    }
    if selector.trim().is_empty() {
        return Err("empty selector".to_string());
    }
    if selector.len() > 2048 {
        return Err("selector too long (max 2048 bytes)".to_string());
    }
    // Split top-level comma groups outside brackets/quotes.
    let mut groups = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    for ch in selector.chars() {
        if let Some(q) = quote {
            current.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '[' => {
                depth += 1;
                current.push(ch);
            }
            ']' => {
                depth -= 1;
                current.push(ch);
            }
            '\'' | '"' if depth > 0 => {
                quote = Some(ch);
                current.push(ch);
            }
            ',' if depth == 0 => {
                groups.push(std::mem::take(&mut current));
            }
            other => current.push(other),
        }
    }
    groups.push(current);
    let mut chains = Vec::with_capacity(groups.len());
    for g in &groups {
        chains.push(parse_selector_group(g)?);
    }
    let mut out = Vec::new();
    collect_matching_preorder(
        doc,
        &|nid| {
            chains
                .iter()
                .any(|chain| matches_chain(doc, nid, chain, chain.parts.len() - 1))
        },
        &mut out,
        max_items,
    );
    Ok(out)
}
