//! Pure-Rust CSS selector subset matcher over `HtmlDocument`.
//! Supports tag, `*`, `#id`, `.class`, `[attr]`, `[attr op val]` (`=`, `~=`, `*=`, `^=`, `$=`),
//! compound selectors, descendant (` `) and child (`>`) combinators, comma lists,
//! and common pseudo selectors (`:first-child`, `:last-child`, `:root`, `:not(...)`).

use aiweb_core::html::HtmlDocument;

fn is_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '\\'
}

fn unescape_ident(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Splits `s` on top-level `sep` characters (ignoring brackets, parens, quotes).
pub fn split_top_level(s: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut prev_escape = false;
    for ch in s.chars() {
        if let Some(q) = quote {
            buf.push(ch);
            if ch == q && !prev_escape {
                quote = None;
            }
            prev_escape = ch == '\\' && !prev_escape;
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            buf.push(ch);
            continue;
        }
        if ch == '[' || ch == '(' {
            depth += 1;
        } else if ch == ']' || ch == ')' {
            depth -= 1;
        }
        if ch == sep && depth == 0 {
            let t = buf.trim();
            if !t.is_empty() {
                out.push(t.to_string());
            }
            buf.clear();
        } else {
            buf.push(ch);
        }
        prev_escape = false;
    }
    let t = buf.trim();
    if !t.is_empty() {
        out.push(t.to_string());
    }
    out
}

/// Tokenizes one complex selector into compound tokens and combinators (`combs.len() == tokens.len()-1`).
fn tokenize_complex(sel: &str) -> (Vec<String>, Vec<char>) {
    let chars: Vec<char> = sel.chars().collect();
    let n = chars.len();
    let mut i = 0;
    let mut tokens = Vec::new();
    let mut combs = Vec::new();
    let mut pending_comb: Option<char> = None;
    while i < n {
        while i < n && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= n {
            break;
        }
        let mut comb = pending_comb.take();
        if chars[i] == '>' {
            i += 1;
            while i < n && chars[i].is_whitespace() {
                i += 1;
            }
            comb = Some('>');
        } else if !tokens.is_empty() {
            comb = Some(' ');
        }
        let start = i;
        let mut depth = 0i32;
        let mut quote: Option<char> = None;
        while i < n {
            let ch = chars[i];
            if let Some(q) = quote {
                if ch == q && (i == 0 || chars[i - 1] != '\\') {
                    quote = None;
                }
                i += 1;
                continue;
            }
            if ch == '"' || ch == '\'' {
                quote = Some(ch);
                i += 1;
                continue;
            }
            if ch == '[' || ch == '(' {
                depth += 1;
            } else if ch == ']' || ch == ')' {
                depth -= 1;
            }
            if depth == 0 && (ch.is_whitespace() || ch == '>') {
                break;
            }
            i += 1;
        }
        if start < i {
            if !tokens.is_empty() {
                combs.push(comb.unwrap_or(' '));
            }
            tokens.push(chars[start..i].iter().collect());
        }
    }
    (tokens, combs)
}

fn element_children(doc: &HtmlDocument, parent: usize) -> Vec<usize> {
    doc.child_nodes(parent)
        .into_iter()
        .filter(|&c| doc.node_type(c) == Some(1))
        .collect()
}

fn matches_attr_expr(attr_val: Option<&str>, op: Option<&str>, val: &str) -> bool {
    match (attr_val, op) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(av), Some(op)) => match op {
            "=" => av == val,
            "~=" => av.split_whitespace().any(|w| w == val),
            "*=" => av.contains(val),
            "^=" => av.starts_with(val),
            "$=" => av.ends_with(val),
            _ => false,
        },
    }
}

fn eval_attr_clause(doc: &HtmlDocument, id: usize, body: &str) -> Option<bool> {
    let b = body.trim();
    let mut name_end = 0;
    for ch in b.chars() {
        if ch.is_whitespace() || matches!(ch, '=' | '~' | '|' | '^' | '$' | '*') {
            break;
        }
        name_end += ch.len_utf8();
    }
    if name_end == 0 {
        return Some(true);
    }
    let attr_name = b[..name_end].trim().to_ascii_lowercase();
    let rest = b[name_end..].trim();
    let av = doc.attr(id, &attr_name);
    if rest.is_empty() {
        return Some(av.is_some());
    }
    let mut chars = rest.chars();
    let first = chars.next()?;
    let (op, val_raw) = if matches!(first, '~' | '|' | '^' | '$' | '*') {
        let second = chars.next()?;
        if second != '=' {
            return Some(false);
        }
        (first.to_string() + "=", chars.as_str().trim().to_string())
    } else if first == '=' {
        ("=".to_string(), chars.as_str().trim().to_string())
    } else {
        return Some(true);
    };
    let mut val = val_raw.as_str();
    if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
        || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
    {
        val = &val[1..val.len() - 1];
    }
    Some(matches_attr_expr(av, Some(&op), val))
}

fn strip_pseudos(doc: &HtmlDocument, id: usize, comp: &str) -> Option<String> {
    let mut out = String::new();
    let bytes = comp.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            let start = i;
            while i < bytes.len() && bytes[i] == b':' {
                i += 1;
            }
            while i < bytes.len() && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'-') {
                i += 1;
            }
            let name: String = comp[start..i]
                .to_ascii_lowercase()
                .chars()
                .filter(|&c| c != ':')
                .collect();
            if i < bytes.len() && bytes[i] == b'(' {
                let open = i;
                let mut depth = 1;
                i += 1;
                while i < bytes.len() && depth > 0 {
                    match bytes[i] {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
                let inner = &comp[open + 1..i.saturating_sub(1)];
                if name == "not" && matches_selector(doc, id, inner) {
                    return None;
                }
            } else {
                match name.as_str() {
                    "first-child" => {
                        let par = doc.parent(id)?;
                        let cs = element_children(doc, par);
                        if cs.first() != Some(&id) {
                            return None;
                        }
                    }
                    "last-child" => {
                        let par = doc.parent(id)?;
                        let cs = element_children(doc, par);
                        if cs.last() != Some(&id) {
                            return None;
                        }
                    }
                    "root" if doc.parent(id) != Some(doc.root) => return None,
                    "root" => {}
                    _ => {}
                }
            }
            continue;
        }
        let ch = comp[i..].chars().next()?;
        out.push(ch);
        i += ch.len_utf8();
    }
    Some(out)
}

pub fn matches_compound(doc: &HtmlDocument, id: usize, raw_comp: &str) -> bool {
    if id >= doc.nodes.len() || doc.node_type(id) != Some(1) {
        return false;
    }
    if raw_comp.contains(',') {
        return matches_selector(doc, id, raw_comp);
    }
    let Some(comp) = strip_pseudos(doc, id, raw_comp.trim()) else {
        return false;
    };
    let comp = comp.trim();
    if comp.is_empty() {
        return true;
    }
    let tag_name = doc.tag_name(id).unwrap_or("");
    let mut pos = 0usize;
    let mut has_tag = false;
    if comp.starts_with('*') {
        pos = 1;
    } else {
        for ch in comp.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                pos += ch.len_utf8();
                has_tag = true;
            } else {
                break;
            }
        }
        if has_tag && !comp[..pos].eq_ignore_ascii_case(tag_name) {
            return false;
        }
    }
    let rest = &comp[pos..];
    let rb = rest.as_bytes();
    let mut i = 0;
    while i < rb.len() {
        let c = rb[i] as char;
        if c == '#' || c == '.' {
            i += 1;
            let start = i;
            while i < rb.len() {
                if is_ident_char(rb[i] as char) {
                    if rb[i] == b'\\' && i + 1 < rb.len() {
                        i += 2;
                    } else {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if start == i {
                return false;
            }
            let ident = unescape_ident(&rest[start..i]);
            if c == '#' {
                if doc.attr(id, "id").unwrap_or("") != ident {
                    return false;
                }
            } else {
                let classes = doc.attr(id, "class").unwrap_or("");
                if !classes.split_whitespace().any(|w| w == ident) {
                    return false;
                }
            }
        } else if c == '[' {
            let Some(end_rel) = rest[i + 1..].find(']') else {
                return false;
            };
            let end = i + 1 + end_rel;
            let ok = eval_attr_clause(doc, id, &rest[i + 1..end]).unwrap_or(false);
            if !ok {
                return false;
            }
            i = end + 1;
        } else if (c as u8).is_ascii_whitespace() {
            i += 1;
        } else {
            return false;
        }
    }
    true
}

fn matches_complex(doc: &HtmlDocument, id: usize, sel: &str) -> bool {
    if id >= doc.nodes.len() || doc.node_type(id) != Some(1) {
        return false;
    }
    let (tokens, combs) = tokenize_complex(sel);
    if tokens.is_empty() {
        return false;
    }
    if !matches_compound(doc, id, &tokens[tokens.len() - 1]) {
        return false;
    }
    let mut cur = id;
    for i in (0..tokens.len() - 1).rev() {
        let comb = combs.get(i).copied().unwrap_or(' ');
        if comb == '>' {
            let Some(par) = doc.parent(cur) else {
                return false;
            };
            if doc.node_type(par) != Some(1) || !matches_compound(doc, par, &tokens[i]) {
                return false;
            }
            cur = par;
        } else {
            let mut anc = doc.parent(cur);
            let mut found = None;
            while let Some(a) = anc {
                if doc.node_type(a) == Some(1) && matches_compound(doc, a, &tokens[i]) {
                    found = Some(a);
                    break;
                }
                anc = doc.parent(a);
            }
            let Some(f) = found else {
                return false;
            };
            cur = f;
        }
    }
    true
}

pub fn matches_selector(doc: &HtmlDocument, id: usize, sel: &str) -> bool {
    if id >= doc.nodes.len() || doc.node_type(id) != Some(1) {
        return false;
    }
    for part in split_top_level(sel, ',') {
        if matches_complex(doc, id, &part) {
            return true;
        }
    }
    false
}

/// Collects descendant element IDs (or all elements including `root` if `root` is Document/Fragment)
/// in document order matching `sel`.
pub fn query_all(doc: &HtmlDocument, root: usize, sel: &str, all: bool) -> Vec<usize> {
    let mut out = Vec::new();
    if root >= doc.nodes.len() || sel.trim().is_empty() {
        return out;
    }
    let mut stack: Vec<usize> = doc.child_nodes(root).into_iter().rev().collect();
    while let Some(cur) = stack.pop() {
        if doc.node_type(cur) == Some(1) && matches_selector(doc, cur, sel) {
            out.push(cur);
            if !all {
                return out;
            }
        }
        for &ch in doc.child_nodes(cur).iter().rev() {
            stack.push(ch);
        }
    }
    out
}
