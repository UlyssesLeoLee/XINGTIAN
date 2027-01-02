//! Native Rust DOM tree mutation, attribute and HTML serialization extensions for
//! [`crate::html::HtmlDocument`]. Pure `std`, arena-stable `NodeId` (detach never renumbers).
//!
//! # Semantics and honesty boundary
//! - `NodeId` is an index into the arena `HtmlDocument::nodes`. DOM removal operations
//!   (`remove_child`, `replace_child`, `set_text_content`, `set_inner_html`) **detach only**:
//!   they unlink a child from `parent.children` and clear `parent`, never `Vec::remove` on
//!   `nodes`. Detached subtrees therefore remain addressable by their original `NodeId`
//!   (JS/React wrappers holding `NodeId`s stay valid), but their arena slots are **not**
//!   compacted or reclaimed ("tombstone" slots remain until document drop).
//! - Because detached nodes still occupy `nodes`, repeated create/detach cycles consume
//!   arena budget up to `MAX_DOM_NODES` (50,000). Creation and subtree-insertion methods
//!   pre-check the cap **before** mutating and fail atomically with `dom_node_cap_exceeded`.
//! - Invalid (out-of-range) `NodeId`s never panic in this module's getters/mutators: they
//!   return `None`, `false`, empty collections, or `Err` as documented per method. The
//!   pre-existing `HtmlDocument::node(id)` method is not bounds-checked and is not part
//!   of this guarantee.
//! - `Node.contains` semantics: `contains(ancestor, node)` is true when `ancestor == node`
//!   (both valid) or `node` is a descendant of `ancestor`. `is_connected(id)` walks the
//!   parent chain (bounded by arena length against cycles) and checks it reaches `root`.
//! - Dirty form values (`live_values`): `set_input_value` sets a dirty live value for an
//!   `Element` without modifying the HTML `value` attribute (React controlled-input
//!   requirement). Once dirty, later `set_attribute(id, "value", ...)` updates
//!   `default_value` (`defaultValue` reflection) only; `input_value` continues returning
//!   the dirty value until overwritten by `set_input_value`. Dirty values are cloned by
//!   `clone_node` and copied from parsed fragment input by `set_inner_html`. When a
//!   subtree detaches (`remove_child`, `replace_child`, `set_text_content`,
//!   `set_inner_html`), all `live_values` entries for that subtree are cleared so the
//!   map stays bounded by the live document; arena `NodeId`s are unchanged.
//! - Serialization (`outer_html`/`inner_html`) uses an explicit work stack (no recursive
//!   Rust call stack), escapes text (`&`, `<`, `>`) and attribute values (`&`, `"`, `<`),
//!   suppresses closing tags and child output for HTML void elements, and emits
//!   `script`/`style` text children unescaped. Comments with valid data round-trip as
//!   `<!--data-->`; illegal comment data is normalized on output so no `-->`/`--!>`
//!   breakout is possible. It is a deterministic DOM subset serializer, not the full
//!   WHATWG serializing algorithm.
//!
//! # Comment data safety boundary (ADV-09)
//! HTML comments do not decode character references, so comment payloads cannot be
//! entity-escaped. `create_comment`, `set_node_value`, `set_data` and
//! `set_text_content` (on Comment) reject data containing `--` (including `-->` and
//! `--!>`), starting with `>` or `->` (WHATWG abrupt-closing), or ending with `-`
//! with `Err("dom_invalid_comment_data")`. Legal SSR markers (`<!--$-->`,
//! `<!--$?-->`, `<!--$!-->`) and arbitrary text without `--` remain lossless.
//! Because `HtmlDocument::nodes` is public and parsed HTML can contain illegal
//! comment data (e.g. `<!-- a --! b -->`), `outer_html` adds a second, lossy
//! defense that splits `-` runs with a space and guards leading `>`/`->` and
//! trailing `-`, guaranteeing the emitted comment body contains no `--`.

use crate::html::{DomNode, ElementData, HtmlDocument, NodeId, NodeKind, MAX_DEPTH, MAX_DOM_NODES};
use std::collections::HashMap;

/// Maximum UTF-8 byte length accepted by [`HtmlDocument::set_input_value`] (64 KiB).
const MAX_LIVE_VALUE_BYTES: usize = 65_536;

/// Attribute names accepted by `set_attribute` (non-empty, no whitespace/control/`=`/`>`/`/`/NUL).
fn is_valid_attr_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| {
            !b.is_ascii_whitespace()
                && !b.is_ascii_control()
                && !matches!(b, b'=' | b'>' | b'/' | 0)
        })
}

/// Tag names accepted by `create_element` (ASCII alpha start, then ASCII alnum/`-`/`_`/`:`).
fn is_valid_created_tag(tag: &str) -> bool {
    let mut bytes = tag.bytes();
    matches!(bytes.next(), Some(b) if b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
}

fn is_container_kind(kind: &NodeKind) -> bool {
    matches!(
        kind,
        NodeKind::Element(_) | NodeKind::Document | NodeKind::DocumentFragment
    )
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Unlink `id` from its current parent's `children` and set its `parent` to `None`.
/// Never removes entries from the arena `nodes` slice itself.
fn detach_node(nodes: &mut [DomNode], id: NodeId) {
    let Some(old_parent) = nodes.get(id).and_then(|n| n.parent) else {
        return;
    };
    if let Some(p) = nodes.get_mut(old_parent) {
        if let Some(pos) = p.children.iter().position(|&c| c == id) {
            p.children.remove(pos);
        }
    }
    if let Some(n) = nodes.get_mut(id) {
        n.parent = None;
    }
}

fn push_escaped_text(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
}

fn push_escaped_attr(out: &mut String, value: &str) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            other => out.push(other),
        }
    }
}

/// Whether `data` can be serialized verbatim inside `<!--...-->` without
/// premature comment closure or markup breakout.
fn is_safe_comment_data(data: &str) -> bool {
    !data.contains("--")
        && !data.starts_with('>')
        && !data.starts_with("->")
        && !data.ends_with('-')
}

/// Second-line serialization defense for `NodeKind::Comment`. Emits safe data
/// verbatim; for illegal data (parsed HTML or a directly constructed node),
/// normalizes it so the body contains no `--` at all and cannot start with
/// `>` / `->` abrupt-closing sequences or end with `-`.
fn push_safe_comment(out: &mut String, data: &str) {
    out.push_str("<!--");
    if data.starts_with('>') || data.starts_with("->") {
        out.push(' ');
    }
    let mut prev_dash = false;
    for ch in data.chars() {
        if ch == '-' && prev_dash {
            out.push(' ');
        }
        out.push(ch);
        prev_dash = ch == '-';
    }
    if data.ends_with('-') {
        out.push(' ');
    }
    out.push_str("-->");
}

/// Clears all `live_values` entries for `root` and its descendants when a subtree
/// detaches. Iterative with an arena-length visit bound; never renumbers arena
/// `NodeId`s or calls `Vec::remove` on `nodes`.
fn clear_live_values_subtree(
    live_values: &mut HashMap<NodeId, String>,
    nodes: &[DomNode],
    root: NodeId,
) {
    let limit = nodes.len();
    let mut stack = vec![root];
    let mut visited = 0usize;
    while let Some(id) = stack.pop() {
        if id >= limit || visited >= limit {
            continue;
        }
        visited += 1;
        live_values.remove(&id);
        if let Some(node) = nodes.get(id) {
            stack.extend(node.children.iter().copied());
        }
    }
}

impl HtmlDocument {
    /// DOM `nodeType`: Element=1, Text=3, Comment=8, Document=9, DocumentFragment=11.
    /// Returns `None` for an invalid `NodeId`.
    pub fn node_type(&self, id: NodeId) -> Option<u8> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Element(_) => Some(1),
            NodeKind::Text(_) => Some(3),
            NodeKind::Comment(_) => Some(8),
            NodeKind::Document => Some(9),
            NodeKind::DocumentFragment => Some(11),
        }
    }

    /// DOM `nodeName`: uppercase tag name for elements, `#text`, `#comment`,
    /// `#document`, or `#document-fragment`. `None` for invalid `NodeId`.
    pub fn node_name(&self, id: NodeId) -> Option<String> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Element(data) => Some(data.tag.to_ascii_uppercase()),
            NodeKind::Text(_) => Some("#text".to_string()),
            NodeKind::Comment(_) => Some("#comment".to_string()),
            NodeKind::Document => Some("#document".to_string()),
            NodeKind::DocumentFragment => Some("#document-fragment".to_string()),
        }
    }

    /// DOM `nodeValue`: content for Text and Comment nodes, `None` for all other
    /// kinds (including Document/Element/Fragment and invalid `NodeId`).
    pub fn node_value(&self, id: NodeId) -> Option<String> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Text(text) | NodeKind::Comment(text) => Some(text.clone()),
            _ => None,
        }
    }

    /// DOM `nodeValue` setter for Text/Comment nodes. Invalid `NodeId` returns
    /// `Err("dom_invalid_node")`; other node kinds return `Err("dom_node_value_not_settable")`.
    /// Unsafe Comment data returns `Err("dom_invalid_comment_data")`.
    pub fn set_node_value(&mut self, id: NodeId, value: &str) -> Result<(), String> {
        self.set_character_data(id, value)
    }

    /// Character data for Text and Comment nodes (`CharacterData.data`), `None` otherwise.
    pub fn data(&self, id: NodeId) -> Option<&str> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Text(text) | NodeKind::Comment(text) => Some(text.as_str()),
            _ => None,
        }
    }

    /// Sets `CharacterData.data` on Text/Comment nodes. Same errors as `set_node_value`
    /// (including `Err("dom_invalid_comment_data")` for unsafe comment payloads).
    pub fn set_data(&mut self, id: NodeId, value: &str) -> Result<(), String> {
        self.set_character_data(id, value)
    }

    fn set_character_data(&mut self, id: NodeId, value: &str) -> Result<(), String> {
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| "dom_invalid_node".to_string())?;
        match &mut node.kind {
            NodeKind::Text(text) => {
                *text = value.to_string();
                Ok(())
            }
            NodeKind::Comment(text) => {
                if !is_safe_comment_data(value) {
                    return Err("dom_invalid_comment_data".to_string());
                }
                *text = value.to_string();
                Ok(())
            }
            _ => Err("dom_node_value_not_settable".to_string()),
        }
    }

    /// Creates a detached `Element` with a lowercased validated tag name.
    /// Invalid tag -> `Err("dom_invalid_tag_name")`; arena full -> `Err("dom_node_cap_exceeded")`
    /// (checked before pushing, so the arena is unchanged on error).
    pub fn create_element(&mut self, tag: &str) -> Result<NodeId, String> {
        if !is_valid_created_tag(tag) {
            return Err("dom_invalid_tag_name".to_string());
        }
        self.push_detached(NodeKind::Element(ElementData {
            tag: tag.to_ascii_lowercase(),
            attributes: Vec::new(),
        }))
    }

    /// Creates a detached Text node (`NodeKind::Text`, `parent: None`). Empty text allowed.
    pub fn create_text_node(&mut self, text: &str) -> Result<NodeId, String> {
        self.push_detached(NodeKind::Text(text.to_string()))
    }

    /// Creates a detached Comment node (`NodeKind::Comment`, `parent: None`).
    /// Rejects breakout-capable comment data with `Err("dom_invalid_comment_data")`
    /// (see module "Comment data safety boundary").
    pub fn create_comment(&mut self, data: &str) -> Result<NodeId, String> {
        if !is_safe_comment_data(data) {
            return Err("dom_invalid_comment_data".to_string());
        }
        self.push_detached(NodeKind::Comment(data.to_string()))
    }

    /// Creates a detached `DocumentFragment` (`NodeKind::DocumentFragment`).
    pub fn create_document_fragment(&mut self) -> Result<NodeId, String> {
        self.push_detached(NodeKind::DocumentFragment)
    }

    fn push_detached(&mut self, kind: NodeKind) -> Result<NodeId, String> {
        if self.nodes.len() >= MAX_DOM_NODES {
            return Err("dom_node_cap_exceeded".to_string());
        }
        let id = self.nodes.len();
        self.nodes.push(DomNode {
            id,
            parent: None,
            children: Vec::new(),
            kind,
        });
        Ok(id)
    }

    /// Appends `child` to `parent` (standard DOM rules including fragment expansion).
    /// Equivalent to `insert_before(parent, child, None)`.
    pub fn append_child(&mut self, parent: NodeId, child: NodeId) -> Result<NodeId, String> {
        self.insert_before(parent, child, None)
    }

    /// Inserts `child` into `parent` before `reference` (`None` = append at end).
    ///
    /// Rules:
    /// - `parent` must exist and be a container (`Element`, `Document`, `DocumentFragment`),
    ///   else `Err("dom_invalid_node")` / `Err("dom_parent_not_container")`; `child` must exist.
    /// - `Document` / root `0` cannot be inserted (`Err("dom_hierarchy_document_child")`);
    ///   self-insertion or inserting an ancestor under its descendant is rejected with
    ///   `Err("dom_hierarchy_cycle")`; chains deeper than `MAX_DEPTH` return
    ///   `Err("dom_depth_cap_exceeded")`.
    /// - `reference = Some(r)` must be a current direct child of `parent` (else
    ///   `Err("dom_reference_not_child")`); `r == child` is a no-op returning `Ok(child)`.
    /// - `DocumentFragment` child: its children are moved (in order) into `parent` at the
    ///   target position, the fragment is emptied and left detached (`parent == None`),
    ///   and the fragment's id is returned.
    /// - Other children are detached from any previous parent first; insertion index is
    ///   computed **after** detaching so moving forward/backward within the same parent
    ///   always lands immediately before `reference`.
    pub fn insert_before(
        &mut self,
        parent: NodeId,
        child: NodeId,
        reference: Option<NodeId>,
    ) -> Result<NodeId, String> {
        let parent_node = self
            .nodes
            .get(parent)
            .ok_or_else(|| "dom_invalid_node".to_string())?;
        if !is_container_kind(&parent_node.kind) {
            return Err("dom_parent_not_container".to_string());
        }
        let child_node = self
            .nodes
            .get(child)
            .ok_or_else(|| "dom_invalid_node".to_string())?;
        if child == self.root || matches!(child_node.kind, NodeKind::Document) {
            return Err("dom_hierarchy_document_child".to_string());
        }
        if parent == child {
            return Err("dom_hierarchy_cycle".to_string());
        }
        if let Some(r) = reference {
            self.nodes[parent]
                .children
                .iter()
                .position(|&c| c == r)
                .ok_or_else(|| "dom_reference_not_child".to_string())?;
            if r == child {
                return Ok(child);
            }
        }
        // Cycle guard: `child` must not appear on `parent`'s ancestor chain.
        if self.ancestor_chain_contains(parent, child) {
            return Err("dom_hierarchy_cycle".to_string());
        }
        let chain_len = self.parent_chain_len(parent);
        let height = self.subtree_height(child);
        if chain_len.saturating_add(height) > MAX_DEPTH {
            return Err("dom_depth_cap_exceeded".to_string());
        }

        if matches!(self.nodes[child].kind, NodeKind::DocumentFragment) {
            detach_node(&mut self.nodes, child);
            let insert_idx = match reference {
                Some(r) => self.nodes[parent]
                    .children
                    .iter()
                    .position(|&c| c == r)
                    .unwrap_or(self.nodes[parent].children.len()),
                None => self.nodes[parent].children.len(),
            };
            let frag_children = std::mem::take(&mut self.nodes[child].children);
            for &c in &frag_children {
                if let Some(n) = self.nodes.get_mut(c) {
                    n.parent = Some(parent);
                }
            }
            drop(
                self.nodes[parent]
                    .children
                    .splice(insert_idx..insert_idx, frag_children),
            );
            if let Some(n) = self.nodes.get_mut(child) {
                n.parent = None;
            }
            return Ok(child);
        }

        detach_node(&mut self.nodes, child);
        let insert_idx = match reference {
            Some(r) => self.nodes[parent]
                .children
                .iter()
                .position(|&c| c == r)
                .unwrap_or(self.nodes[parent].children.len()),
            None => self.nodes[parent].children.len(),
        };
        self.nodes[parent].children.insert(insert_idx, child);
        self.nodes[child].parent = Some(parent);
        Ok(child)
    }

    /// Removes `child` from `parent` (detach only). `child` must be a direct child of
    /// `parent`, else `Err("dom_not_a_child")` with no state change; invalid `NodeId`
    /// returns `Err("dom_invalid_node")`. Returns `Ok(child)` on success; the detached
    /// subtree stays in the arena with `parent == None` and its original `NodeId`.
    pub fn remove_child(&mut self, parent: NodeId, child: NodeId) -> Result<NodeId, String> {
        if self.nodes.get(parent).is_none() || self.nodes.get(child).is_none() {
            return Err("dom_invalid_node".to_string());
        }
        let pos = self.nodes[parent]
            .children
            .iter()
            .position(|&c| c == child)
            .ok_or_else(|| "dom_not_a_child".to_string())?;
        self.nodes[parent].children.remove(pos);
        self.nodes[child].parent = None;
        clear_live_values_subtree(&mut self.live_values, &self.nodes, child);
        Ok(child)
    }

    /// Replaces direct child `old_child` of `parent` with `new_child`, returning the
    /// now-detached `old_child` (`Ok(old_child)`, `old_child.parent() == None`) per DOM spec.
    /// `old_child` must be a direct child (`Err("dom_not_a_child")`); `new_child` is
    /// detached from any prior parent first and takes `old_child`'s former position.
    /// `new_child == old_child` is a no-op returning `Ok(old_child)`. Hierarchy/depth
    /// violations are checked before any mutation. `DocumentFragment` `new_child`
    /// inserts its children at `old_child`'s position and empties the fragment.
    pub fn replace_child(
        &mut self,
        parent: NodeId,
        new_child: NodeId,
        old_child: NodeId,
    ) -> Result<NodeId, String> {
        let parent_node = self
            .nodes
            .get(parent)
            .ok_or_else(|| "dom_invalid_node".to_string())?;
        if !is_container_kind(&parent_node.kind) {
            return Err("dom_parent_not_container".to_string());
        }
        if self.nodes.get(new_child).is_none() || self.nodes.get(old_child).is_none() {
            return Err("dom_invalid_node".to_string());
        }
        if !self.nodes[parent].children.contains(&old_child) {
            return Err("dom_not_a_child".to_string());
        }
        if new_child == old_child {
            return Ok(old_child);
        }
        if new_child == self.root || matches!(self.nodes[new_child].kind, NodeKind::Document) {
            return Err("dom_hierarchy_document_child".to_string());
        }
        if parent == new_child || self.ancestor_chain_contains(parent, new_child) {
            return Err("dom_hierarchy_cycle".to_string());
        }
        let chain_len = self.parent_chain_len(parent);
        let height = self.subtree_height(new_child);
        if chain_len.saturating_add(height) > MAX_DEPTH {
            return Err("dom_depth_cap_exceeded".to_string());
        }

        // Detach new_child first, then locate old_child so index shifts from removing
        // new_child (when it shared the same parent) are fully accounted for.
        detach_node(&mut self.nodes, new_child);
        let pos = self.nodes[parent]
            .children
            .iter()
            .position(|&c| c == old_child)
            .ok_or_else(|| "dom_not_a_child".to_string())?;
        self.nodes[parent].children.remove(pos);
        self.nodes[old_child].parent = None;
        clear_live_values_subtree(&mut self.live_values, &self.nodes, old_child);

        if matches!(self.nodes[new_child].kind, NodeKind::DocumentFragment) {
            let frag_children = std::mem::take(&mut self.nodes[new_child].children);
            for &c in &frag_children {
                self.nodes[c].parent = Some(parent);
            }
            drop(self.nodes[parent].children.splice(pos..pos, frag_children));
        } else {
            self.nodes[parent].children.insert(pos, new_child);
            self.nodes[new_child].parent = Some(parent);
        }
        Ok(old_child)
    }

    /// DOM `cloneNode(deep)`: returns a detached (`parent: None`) copy of `id` preserving
    /// `NodeKind` variant (including Comment and DocumentFragment), attribute order and
    /// dirty `live_values`. With `deep == false` no children are cloned; with `deep == true`
    /// the entire subtree is cloned in document order. All-or-nothing wrt `MAX_DOM_NODES`
    /// (needed node count pre-counted before pushing).
    pub fn clone_node(&mut self, id: NodeId, deep: bool) -> Result<NodeId, String> {
        if self.nodes.get(id).is_none() {
            return Err("dom_invalid_node".to_string());
        }
        let mut order = Vec::new();
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            if self.nodes.get(cur).is_none() {
                continue;
            }
            order.push(cur);
            if deep {
                if let Some(node) = self.nodes.get(cur) {
                    stack.extend(node.children.iter().rev().copied());
                }
            }
        }
        let needed = order.len();
        if self
            .nodes
            .len()
            .checked_add(needed)
            .is_none_or(|total| total > MAX_DOM_NODES)
        {
            return Err("dom_node_cap_exceeded".to_string());
        }

        let mut remap: HashMap<NodeId, NodeId> = HashMap::with_capacity(needed);
        for &old_id in &order {
            let new_id = self.nodes.len();
            let kind = self.nodes[old_id].kind.clone();
            self.nodes.push(DomNode {
                id: new_id,
                parent: None,
                children: Vec::new(),
                kind,
            });
            remap.insert(old_id, new_id);
            if let Some(value) = self.live_values.get(&old_id).cloned() {
                self.live_values.insert(new_id, value);
            }
        }
        for &old_id in &order {
            let new_id = remap[&old_id];
            let new_children: Vec<NodeId> = self.nodes[old_id]
                .children
                .iter()
                .filter_map(|old_child| remap.get(old_child).copied())
                .collect();
            for &new_child in &new_children {
                self.nodes[new_child].parent = Some(new_id);
            }
            self.nodes[new_id].children = new_children;
        }
        Ok(remap[&id])
    }

    /// DOM `Node.contains`: `true` iff both ids are valid and (`ancestor == node` or
    /// `node` is a descendant of `ancestor`). Parent-chain walk is bounded by arena length.
    pub fn contains(&self, ancestor: NodeId, node: NodeId) -> bool {
        if self.nodes.get(ancestor).is_none() || self.nodes.get(node).is_none() {
            return false;
        }
        if ancestor == node {
            return true;
        }
        self.ancestor_chain_contains(node, ancestor)
    }

    /// `true` iff `id` is valid and its parent chain reaches `self.root` (bounded walk).
    pub fn is_connected(&self, id: NodeId) -> bool {
        if self.nodes.get(id).is_none() || self.nodes.get(self.root).is_none() {
            return false;
        }
        let limit = self.nodes.len();
        let mut cur = Some(id);
        let mut steps = 0usize;
        while let Some(node_id) = cur {
            if node_id == self.root {
                return true;
            }
            if steps >= limit {
                return false;
            }
            steps += 1;
            cur = self.nodes.get(node_id).and_then(|n| n.parent);
        }
        false
    }

    /// Snapshot of current child `NodeId`s in order (empty Vec for invalid `NodeId`).
    pub fn child_nodes(&self, id: NodeId) -> Vec<NodeId> {
        self.nodes
            .get(id)
            .map(|n| n.children.clone())
            .unwrap_or_default()
    }

    /// Current child count (`0` for invalid `NodeId`).
    pub fn child_count(&self, id: NodeId) -> usize {
        self.nodes.get(id).map_or(0, |n| n.children.len())
    }

    /// Live child index lookup at call time (`None` if out of range or invalid `id`).
    pub fn child_at(&self, id: NodeId, index: usize) -> Option<NodeId> {
        self.nodes.get(id)?.children.get(index).copied()
    }

    /// Current first child or `None`.
    pub fn first_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(id)?.children.first().copied()
    }

    /// Current last child or `None`.
    pub fn last_child(&self, id: NodeId) -> Option<NodeId> {
        self.nodes.get(id)?.children.last().copied()
    }

    /// Current next sibling under the same parent, or `None` (also `None` when detached).
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let node = self.nodes.get(id)?;
        let parent = node.parent?;
        let siblings = &self.nodes.get(parent)?.children;
        let pos = siblings.iter().position(|&c| c == id)?;
        siblings.get(pos + 1).copied()
    }

    /// Current previous sibling under the same parent, or `None`.
    pub fn previous_sibling(&self, id: NodeId) -> Option<NodeId> {
        let node = self.nodes.get(id)?;
        let parent = node.parent?;
        let siblings = &self.nodes.get(parent)?.children;
        let pos = siblings.iter().position(|&c| c == id)?;
        pos.checked_sub(1).and_then(|i| siblings.get(i)).copied()
    }

    /// Sets an Element attribute (name lowercased; validated non-empty with no whitespace,
    /// control chars, `=`, `>`, `/` or NUL — else `Err("dom_invalid_attribute_name")`).
    /// Updating an existing attribute replaces its value **in place** (preserving original
    /// attribute order); a new attribute is appended at the end. Non-Element/invalid id
    /// returns `Err("dom_invalid_node")`.
    pub fn set_attribute(&mut self, id: NodeId, name: &str, value: &str) -> Result<(), String> {
        if !is_valid_attr_name(name) {
            return Err("dom_invalid_attribute_name".to_string());
        }
        let lower = name.to_ascii_lowercase();
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| "dom_invalid_node".to_string())?;
        match &mut node.kind {
            NodeKind::Element(data) => {
                if let Some((_, existing)) = data
                    .attributes
                    .iter_mut()
                    .find(|(k, _)| k.eq_ignore_ascii_case(&lower))
                {
                    *existing = value.to_string();
                } else {
                    data.attributes.push((lower, value.to_string()));
                }
                Ok(())
            }
            _ => Err("dom_invalid_node".to_string()),
        }
    }

    /// Case-insensitive attribute lookup on an Element (`None` if absent or non-Element).
    pub fn get_attribute(&self, id: NodeId, name: &str) -> Option<&str> {
        self.attr(id, name)
    }

    /// Whether an Element has the named attribute (case-insensitive).
    pub fn has_attribute(&self, id: NodeId, name: &str) -> bool {
        self.get_attribute(id, name).is_some()
    }

    /// Removes an Element attribute by name (case-insensitive). Returns `Ok(true)` when
    /// removed, `Ok(false)` when absent, and `Err` for invalid or non-Element `id`.
    pub fn remove_attribute(&mut self, id: NodeId, name: &str) -> Result<bool, String> {
        let node = self
            .nodes
            .get_mut(id)
            .ok_or_else(|| "dom_invalid_node".to_string())?;
        match &mut node.kind {
            NodeKind::Element(data) => {
                if let Some(pos) = data
                    .attributes
                    .iter()
                    .position(|(k, _)| k.eq_ignore_ascii_case(name))
                {
                    data.attributes.remove(pos);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
            _ => Err("dom_invalid_node".to_string()),
        }
    }

    /// Attribute names in current insertion order (`Vec::new()` for non-Element/invalid id).
    pub fn get_attribute_names(&self, id: NodeId) -> Vec<String> {
        match self.nodes.get(id).map(|n| &n.kind) {
            Some(NodeKind::Element(data)) => {
                data.attributes.iter().map(|(k, _)| k.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Number of attributes on an Element (`0` for non-Element or invalid `id`).
    pub fn attribute_count(&self, id: NodeId) -> usize {
        match self.nodes.get(id).map(|n| &n.kind) {
            Some(NodeKind::Element(data)) => data.attributes.len(),
            _ => 0,
        }
    }

    /// Live `NamedNodeMap` index lookup at call time: returns `(name, value)` clone at
    /// `index` reflecting removals/reorders immediately, or `None` if out of range.
    pub fn attribute_at(&self, id: NodeId, index: usize) -> Option<(String, String)> {
        match self.nodes.get(id).map(|n| &n.kind) {
            Some(NodeKind::Element(data)) => data.attributes.get(index).cloned(),
            _ => None,
        }
    }

    /// Live form value lookup:
    /// - Non-Element or invalid `id`: `None`.
    /// - Element with a dirty value in `live_values` (set via `set_input_value`): the dirty value.
    /// - Otherwise: the `value` attribute if present, else `None`.
    ///
    /// Scope note: unlike `BrowserSession::input_value` (which computes textarea initial
    /// text content and select option selection), this DOM-level accessor only consults
    /// `live_values` then the `value` attribute on any Element kind, and never mutates layout.
    pub fn input_value(&self, id: NodeId) -> Option<String> {
        match self.nodes.get(id).map(|n| &n.kind) {
            Some(NodeKind::Element(_)) => self
                .live_values
                .get(&id)
                .cloned()
                .or_else(|| self.attr(id, "value").map(str::to_string)),
            _ => None,
        }
    }

    /// Sets the dirty live input value on an Element (`Err("dom_invalid_node")` if
    /// non-Element or invalid id) without touching the HTML `value` attribute.
    /// Values longer than 65,536 UTF-8 bytes are rejected with `Err("dom_value_too_large")`
    /// and leave any previous dirty value unchanged.
    pub fn set_input_value(&mut self, id: NodeId, value: &str) -> Result<(), String> {
        if !matches!(
            self.nodes.get(id).map(|n| &n.kind),
            Some(NodeKind::Element(_))
        ) {
            return Err("dom_invalid_node".to_string());
        }
        if value.len() > MAX_LIVE_VALUE_BYTES {
            return Err("dom_value_too_large".to_string());
        }
        self.live_values.insert(id, value.to_string());
        Ok(())
    }

    /// `defaultValue` reflection: the HTML `value` attribute on an Element, or `None`.
    pub fn default_value(&self, id: NodeId) -> Option<String> {
        self.attr(id, "value").map(str::to_string)
    }

    /// DOM `textContent` setter:
    /// - Text/Comment: replaces its string content.
    /// - Element/DocumentFragment: detaches all current children (`parent = None`, arena
    ///   slots kept) and appends one fresh Text node when `text` is non-empty (no
    ///   coalescing with pre-existing nodes). Empty `text` leaves zero children.
    /// - Document: no-op returning `Ok(())` per DOM spec.
    /// - Invalid `id`: `Err("dom_invalid_node")`. Cap overflow: `Err("dom_node_cap_exceeded")`
    ///   with no state change.
    pub fn set_text_content(&mut self, id: NodeId, text: &str) -> Result<(), String> {
        let kind = &self
            .nodes
            .get(id)
            .ok_or_else(|| "dom_invalid_node".to_string())?
            .kind;
        match kind {
            NodeKind::Text(_) | NodeKind::Comment(_) => self.set_character_data(id, text),
            NodeKind::Document => Ok(()),
            NodeKind::Element(_) | NodeKind::DocumentFragment => {
                let needs_text = !text.is_empty();
                if needs_text && self.nodes.len() >= MAX_DOM_NODES {
                    return Err("dom_node_cap_exceeded".to_string());
                }
                let old_children = std::mem::take(&mut self.nodes[id].children);
                for old in old_children {
                    if let Some(n) = self.nodes.get_mut(old) {
                        n.parent = None;
                    }
                    clear_live_values_subtree(&mut self.live_values, &self.nodes, old);
                }
                if needs_text {
                    let text_id = self.nodes.len();
                    self.nodes.push(DomNode {
                        id: text_id,
                        parent: Some(id),
                        children: Vec::new(),
                        kind: NodeKind::Text(text.to_string()),
                    });
                    self.nodes[id].children.push(text_id);
                }
                Ok(())
            }
        }
    }

    /// Concatenated `outer_html` of current children in document order.
    pub fn inner_html(&self, id: NodeId) -> Result<String, String> {
        let children = &self
            .nodes
            .get(id)
            .ok_or_else(|| "dom_invalid_node".to_string())?
            .children;
        let mut out = String::new();
        for &child in children {
            if self.nodes.get(child).is_some() {
                out.push_str(&self.outer_html(child)?);
            }
        }
        Ok(out)
    }

    /// Serializes `id` as HTML (iterative explicit stack; safe for deep trees):
    /// - Element: `<tag attr="...">` with lowercased tag, attribute values escaping
    ///   `&`/`"`/`<`. Void tags (`area base br col embed hr img input link meta param
    ///   source track wbr`) emit no closing tag and ignore child content. `script` and
    ///   `style` serialize child Text unescaped (Comments inside still emit `<!--...-->`).
    ///   Other elements escape child Text and close with `</tag>`.
    /// - Text: escapes `&`, `<`, `>` (when reached in normal text context).
    /// - Comment: literal `<!--{data}-->` for safe data; illegal `--` / abrupt-close
    ///   sequences are normalized by `push_safe_comment` so no breakout is possible.
    /// - Document / DocumentFragment: concatenates serialized children.
    pub fn outer_html(&self, id: NodeId) -> Result<String, String> {
        if self.nodes.get(id).is_none() {
            return Err("dom_invalid_node".to_string());
        }
        enum SerTask {
            Visit(NodeId, bool),
            Close(String),
        }
        let mut out = String::new();
        let mut stack = vec![SerTask::Visit(id, false)];
        while let Some(task) = stack.pop() {
            match task {
                SerTask::Close(tag) => {
                    out.push_str("</");
                    out.push_str(&tag);
                    out.push('>');
                }
                SerTask::Visit(cur, raw_ctx) => {
                    let Some(node) = self.nodes.get(cur) else {
                        continue;
                    };
                    match &node.kind {
                        NodeKind::Text(text) => {
                            if raw_ctx {
                                out.push_str(text);
                            } else {
                                push_escaped_text(&mut out, text);
                            }
                        }
                        NodeKind::Comment(data) => push_safe_comment(&mut out, data),
                        NodeKind::Document | NodeKind::DocumentFragment => {
                            for &child in node.children.iter().rev() {
                                stack.push(SerTask::Visit(child, raw_ctx));
                            }
                        }
                        NodeKind::Element(data) => {
                            let tag = data.tag.as_str();
                            out.push('<');
                            out.push_str(tag);
                            for (name, value) in &data.attributes {
                                out.push(' ');
                                out.push_str(name);
                                out.push_str("=\"");
                                push_escaped_attr(&mut out, value);
                                out.push('"');
                            }
                            out.push('>');
                            if is_void_tag(tag) {
                                continue;
                            }
                            let child_raw = matches!(tag, "script" | "style");
                            stack.push(SerTask::Close(tag.to_string()));
                            for &child in node.children.iter().rev() {
                                stack.push(SerTask::Visit(child, child_raw));
                            }
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// Replaces children of an Element or `DocumentFragment` by parsing `html` directly
    /// via [`HtmlDocument::parse`] (no `<div>` wrapper element, so no wrapper artifact and
    /// top-level comments are preserved as `NodeKind::Comment`).
    ///
    /// The temporary document's root children subtrees are copied into fresh arena
    /// `NodeId`s with a complete old->new `NodeId` remap applied to `id`, `parent` and
    /// `children` (and dirty `live_values` copied via remap), then attached to `id` in
    /// order. Existing children of `id` are detached (`parent = None`, still in arena).
    /// If `self.nodes.len() + needed > MAX_DOM_NODES`, returns `Err("dom_node_cap_exceeded")`
    /// with **no** state change. Non-Element/Fragment or invalid `id` returns `Err`.
    pub fn set_inner_html(&mut self, id: NodeId, html: &str) -> Result<(), String> {
        match self.nodes.get(id).map(|n| &n.kind) {
            Some(NodeKind::Element(_) | NodeKind::DocumentFragment) => {}
            Some(_) => return Err("dom_parent_not_container".to_string()),
            None => return Err("dom_invalid_node".to_string()),
        }

        let parsed = HtmlDocument::parse(html);
        let parsed_len = parsed.nodes.len();
        let needed = parsed_len.saturating_sub(1);
        if self
            .nodes
            .len()
            .checked_add(needed)
            .is_none_or(|total| total > MAX_DOM_NODES)
        {
            return Err("dom_node_cap_exceeded".to_string());
        }

        // `remap[0]` maps the temporary document's root to `id` (used only for top-level
        // lookup filtering below); all non-root arena indices are remapped 1:1 in order.
        let mut remap = vec![id; parsed_len];
        for (old_id, slot) in remap.iter_mut().enumerate().skip(1) {
            let new_id = self.nodes.len();
            *slot = new_id;
            self.nodes.push(DomNode {
                id: new_id,
                parent: None,
                children: Vec::new(),
                kind: parsed.nodes[old_id].kind.clone(),
            });
            if let Some(value) = parsed.live_values.get(&old_id).cloned() {
                self.live_values.insert(new_id, value);
            }
        }

        for (old_id, remap_entry) in remap.iter().enumerate().skip(1) {
            let new_id = *remap_entry;
            let children: Vec<NodeId> = parsed.nodes[old_id]
                .children
                .iter()
                .filter(|&&c| c != 0 && c < parsed_len)
                .map(|&c| remap[c])
                .collect();
            for &new_child in &children {
                if let Some(n) = self.nodes.get_mut(new_child) {
                    n.parent = Some(new_id);
                }
            }
            self.nodes[new_id].children = children;
        }

        let old_children = std::mem::take(&mut self.nodes[id].children);
        for old in old_children {
            if let Some(n) = self.nodes.get_mut(old) {
                n.parent = None;
            }
            clear_live_values_subtree(&mut self.live_values, &self.nodes, old);
        }

        let top_level: Vec<NodeId> = parsed.nodes[0]
            .children
            .iter()
            .filter(|&&c| c != 0 && c < parsed_len)
            .map(|&c| remap[c])
            .collect();
        for &new_child in &top_level {
            if let Some(n) = self.nodes.get_mut(new_child) {
                n.parent = Some(id);
            }
        }
        self.nodes[id].children.extend(top_level);
        Ok(())
    }

    /// Bounded walk of `start`'s ancestor chain (excluding `start` itself) checking `needle`.
    fn ancestor_chain_contains(&self, start: NodeId, needle: NodeId) -> bool {
        let limit = self.nodes.len();
        let mut cur = self.nodes.get(start).and_then(|n| n.parent);
        let mut steps = 0usize;
        while let Some(id) = cur {
            if id == needle {
                return true;
            }
            if steps >= limit {
                return false;
            }
            steps += 1;
            cur = self.nodes.get(id).and_then(|n| n.parent);
        }
        false
    }

    /// Length of node chain from `start` (inclusive) to root (bounded by arena length).
    fn parent_chain_len(&self, start: NodeId) -> usize {
        let limit = self.nodes.len();
        let mut len = 0usize;
        let mut cur = Some(start);
        while let Some(id) = cur {
            if len >= limit {
                break;
            }
            let Some(node) = self.nodes.get(id) else {
                break;
            };
            len += 1;
            cur = node.parent;
        }
        len
    }

    /// Maximum depth of the subtree rooted at `root` (`root` itself counts as 1),
    /// computed iteratively without recursion.
    fn subtree_height(&self, root: NodeId) -> usize {
        if self.nodes.get(root).is_none() {
            return 0;
        }
        let mut max_h = 0usize;
        let mut stack = vec![(root, 1usize)];
        let mut visited = 0usize;
        let limit = self.nodes.len();
        while let Some((id, h)) = stack.pop() {
            if visited >= limit {
                break;
            }
            visited += 1;
            let Some(node) = self.nodes.get(id) else {
                continue;
            };
            max_h = max_h.max(h);
            for &c in &node.children {
                stack.push((c, h + 1));
            }
        }
        max_h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_values_cleared_on_subtree_detach_without_renumbering() {
        let big = "v".repeat(4096);
        let mut doc = HtmlDocument::parse(
            "<div id='host'><input id='a' value='def'><span><input id='b' value='def'></span></div>",
        );
        let host = doc.find_by_id("host").unwrap();
        let a = doc.find_by_id("a").unwrap();
        let b = doc.find_by_id("b").unwrap();
        let span = doc.elements_by_tag("span")[0];
        let arena_before = doc.nodes.len();
        doc.set_input_value(a, &big).unwrap();
        doc.set_input_value(b, &big).unwrap();
        assert_eq!(doc.live_values.len(), 2);

        // remove_child clears direct child's dirty value; arena stays uncompacted.
        doc.remove_child(host, a).unwrap();
        assert_eq!(doc.live_values.len(), 1);
        assert_eq!(doc.input_value(a).as_deref(), Some("def"));
        assert_eq!(doc.nodes.len(), arena_before);
        assert_eq!(doc.node(a).id, a);

        // Removing an ancestor clears dirty values of all descendants recursively.
        doc.remove_child(host, span).unwrap();
        assert_eq!(doc.live_values.len(), 0);
        assert_eq!(doc.input_value(b).as_deref(), Some("def"));
        assert_eq!(doc.node(b).id, b);
        assert_eq!(doc.parent(b), Some(span));

        // replace_child clears the detached old subtree.
        let old = doc.create_element("input").unwrap();
        doc.set_input_value(old, &big).unwrap();
        doc.append_child(host, old).unwrap();
        let fresh = doc.create_element("input").unwrap();
        doc.replace_child(host, fresh, old).unwrap();
        assert_eq!(doc.live_values.len(), 0);
        assert_eq!(doc.input_value(old), None);

        // set_inner_html clears dirty values of replaced children.
        doc.set_input_value(fresh, &big).unwrap();
        doc.set_inner_html(host, "<input id='c' value='def'>")
            .unwrap();
        assert_eq!(doc.live_values.len(), 0);
        let c = doc.find_by_id("c").unwrap();

        // set_text_content clears dirty values of detached children.
        doc.set_input_value(c, &big).unwrap();
        doc.set_text_content(host, "flat").unwrap();
        assert_eq!(doc.live_values.len(), 0);

        // Moving a node between parents preserves its dirty value.
        let moved = doc.create_element("input").unwrap();
        doc.set_input_value(moved, "moved").unwrap();
        doc.append_child(host, moved).unwrap();
        let other = doc.create_element("section").unwrap();
        doc.append_child(doc.root, other).unwrap();
        doc.append_child(other, moved).unwrap();
        assert_eq!(doc.live_values.len(), 1);
        assert_eq!(doc.input_value(moved).as_deref(), Some("moved"));
        doc.remove_child(other, moved).unwrap();
        assert_eq!(doc.live_values.len(), 0);

        // Repeated create/dirty/append/detach cycles never grow the map.
        for _ in 0..300 {
            let tmp = doc.create_element("input").unwrap();
            doc.set_input_value(tmp, &big).unwrap();
            doc.append_child(host, tmp).unwrap();
            assert_eq!(doc.live_values.len(), 1);
            doc.remove_child(host, tmp).unwrap();
            assert_eq!(doc.live_values.len(), 0);
        }
    }
}
