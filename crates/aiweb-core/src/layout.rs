//! Pure-`std` deterministic CSS-subset block/inline layout and software BGRA rasterizer.
//!
//! Honesty boundary: this module is a small, deterministic block/inline CSS-subset
//! layout engine plus a deterministic software BGRA pixel rasterizer with a built-in
//! 5x7 bitmap font. It is **NOT** a full CSS2/CSS3 layout engine: there is **no**
//! CSS Grid or Flexbox spec layout (`display: flex` / `display: grid` fall back to
//! block in `css.rs`), no float positioning, no table layout, no JavaScript
//! execution, no WHATWG HTML5 tree-construction guarantee, no Chromium/WebKit
//! compatibility, and no OS sandbox or security acceptance. Text advance widths
//! use a fixed deterministic estimate (ASCII `0.56*font_size`, space `0.32*font_size`,
//! non-ASCII `1.0*font_size`) rather than OS font metrics.

use crate::css::{ComputedStyle, Display, Stylesheet, TextAlign};
use crate::html::{collapse_whitespace, HtmlDocument, NodeId, NodeKind};
use std::collections::HashMap;

/// Fixed password mask (8 asterisks) that never leaks password content or length.
pub const PASSWORD_MASK: &str = "********";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        let w = self.w.max(0.0);
        let h = self.h.max(0.0);
        self.x <= px && px < self.x + w && self.y <= py && py < self.y + h
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub rect: Rect, // page-space coordinates (NOT scroll-adjusted)
    pub text: String,
    pub color: (u8, u8, u8),
    pub font_size: f32,
    pub bold: bool,
    pub underline: bool,
    pub italic: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PaintItem {
    Box {
        rect: Rect,
        background: Option<(u8, u8, u8)>,
        border_width: f32,
        border_color: (u8, u8, u8),
    },
    Text(TextRun),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InteractiveKind {
    Link,
    Button,
    Input,
    Other,
}

#[derive(Clone, Debug)]
pub struct InteractiveRegion {
    pub rect: Rect, // page-space rect
    pub node_id: NodeId,
    pub href: Option<String>, // raw href attr for <a href>
    pub label: String,        // collapsed visible text, or input value/placeholder
    pub kind: InteractiveKind,
}

#[derive(Clone, Debug)]
pub struct LayoutResult {
    pub viewport_width: f32,
    pub content_height: f32,
    pub paint_items: Vec<PaintItem>,
    pub interactives: Vec<InteractiveRegion>,
    pub node_rects: Vec<(NodeId, Rect)>,
}

const ALWAYS_HIDDEN_TAGS: &[&str] = &[
    "script", "style", "head", "noscript", "template", "meta", "link", "title",
];

fn is_always_hidden(tag: &str) -> bool {
    ALWAYS_HIDDEN_TAGS.contains(&tag)
}

fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn nonneg(v: f32) -> f32 {
    finite_or(v, 0.0).max(0.0)
}

fn char_width(ch: char, font_size: f32) -> f32 {
    if ch == ' ' {
        font_size * 0.32
    } else if ch.is_ascii() {
        font_size * 0.56
    } else {
        font_size * 1.0
    }
}

fn text_w(text: &str, font_size: f32) -> f32 {
    let fs = finite_or(font_size, 16.0).max(1.0);
    text.chars().map(|c| char_width(c, fs)).sum()
}

fn kind_for_tag(doc: &HtmlDocument, node: NodeId, tag: &str) -> InteractiveKind {
    match tag {
        "a" if doc.attr(node, "href").is_some() => InteractiveKind::Link,
        "button" => InteractiveKind::Button,
        "input" => {
            let t = doc
                .attr(node, "type")
                .unwrap_or("text")
                .trim()
                .to_ascii_lowercase();
            match t.as_str() {
                "submit" | "button" => InteractiveKind::Button,
                "text" | "" | "search" | "password" => InteractiveKind::Input,
                _ => InteractiveKind::Other,
            }
        }
        "textarea" | "select" => InteractiveKind::Input,
        _ => InteractiveKind::Other,
    }
}

fn is_interactive_tag(doc: &HtmlDocument, node: NodeId, tag: &str) -> bool {
    match tag {
        "a" => doc.attr(node, "href").is_some_and(|h| !h.trim().is_empty()),
        "button" | "input" | "select" | "textarea" => true,
        _ => false,
    }
}

fn label_for(
    doc: &HtmlDocument,
    values: Option<&HashMap<NodeId, String>>,
    node: NodeId,
    tag: &str,
) -> String {
    if tag == "input" {
        let ty = doc
            .attr(node, "type")
            .unwrap_or("text")
            .trim()
            .to_ascii_lowercase();
        // Passwords are masked in layout text runs and interactive labels; the
        // fixed mask never leaks secret characters or length.
        if ty == "password" {
            return PASSWORD_MASK.to_string();
        }
        if let Some(live) = values.and_then(|map| map.get(&node)) {
            if !live.is_empty() {
                return collapse_whitespace(live);
            }
            // Empty live value shows placeholder (never falls back to stale HTML value).
            return collapse_whitespace(doc.attr(node, "placeholder").unwrap_or(""));
        }
        if let Some(v) = doc.attr(node, "value").filter(|s| !s.is_empty()) {
            return collapse_whitespace(v);
        }
        return collapse_whitespace(doc.attr(node, "placeholder").unwrap_or(""));
    }
    if tag == "textarea" || tag == "select" {
        if let Some(live) = values.and_then(|map| map.get(&node)) {
            return collapse_whitespace(live);
        }
    }
    let text = collapse_whitespace(&doc.text_content(node));
    if tag == "a" && text.is_empty() {
        doc.attr(node, "href").unwrap_or("").to_string()
    } else {
        text
    }
}

fn link_href(doc: &HtmlDocument, node: NodeId, tag: &str) -> Option<String> {
    if tag != "a" {
        return None;
    }
    doc.attr(node, "href")
        .filter(|h| !h.trim().is_empty())
        .map(str::to_string)
}

fn union_rects(rects: &[Rect]) -> Option<Rect> {
    let mut iter = rects.iter();
    let first = *iter.next()?;
    let (mut min_x, mut min_y, mut max_x, mut max_y) =
        (first.x, first.y, first.x + first.w, first.y + first.h);
    for r in iter {
        min_x = min_x.min(r.x);
        min_y = min_y.min(r.y);
        max_x = max_x.max(r.x + r.w);
        max_y = max_y.max(r.y + r.h);
    }
    Some(Rect {
        x: min_x,
        y: min_y,
        w: (max_x - min_x).max(0.0),
        h: (max_y - min_y).max(0.0),
    })
}

#[derive(Default)]
struct LayoutAccum {
    items: Vec<PaintItem>,
    interactives: Vec<InteractiveRegion>,
    node_rects: Vec<(NodeId, Rect)>,
}

impl LayoutAccum {
    fn append(&mut self, mut other: LayoutAccum) {
        self.items.append(&mut other.items);
        self.interactives.append(&mut other.interactives);
        self.node_rects.append(&mut other.node_rects);
    }
}

struct InlineFrame {
    node_id: NodeId,
    label: String,
    href: Option<String>,
    flushed_rects: Vec<Rect>,
    cur_line_start: usize,
}

fn run_matches(run: &TextRun, style: &ComputedStyle) -> bool {
    run.color == style.color
        && run.font_size == style.font_size
        && run.bold == style.bold
        && run.underline == style.underline
        && run.italic == style.italic
}

fn wrap_label(label: &str, font_size: f32, max_w: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in label.split_whitespace() {
        let cand = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if !cur.is_empty() && text_w(&cand, font_size) > max_w {
            lines.push(std::mem::take(&mut cur));
            cur.push_str(word);
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

struct LineFlow {
    inner_x: f32,
    inner_w: f32,
    align: TextAlign,
    base_lh: f32,
    cursor_y: f32,
    line_top: f32,
    line_h: f32,
    cur_w: f32,
    has_words: bool,
    has_content: bool,
    space_before_next: bool,
    merge_open: bool,
    items: Vec<PaintItem>,
    interactives: Vec<InteractiveRegion>,
    node_rects: Vec<(NodeId, Rect)>,
}

impl LineFlow {
    fn new(inner_x: f32, inner_w: f32, style: &ComputedStyle, start_y: f32) -> Self {
        let base_lh = style.font_size * 1.35;
        Self {
            inner_x,
            inner_w,
            align: style.text_align,
            base_lh,
            cursor_y: start_y,
            line_top: start_y,
            line_h: base_lh,
            cur_w: 0.0,
            has_words: false,
            has_content: false,
            space_before_next: false,
            merge_open: false,
            items: Vec::new(),
            interactives: Vec::new(),
            node_rects: Vec::new(),
        }
    }

    fn content_right(&self) -> f32 {
        self.inner_x + self.inner_w
    }

    fn shift_x(&self) -> f32 {
        let offset = match self.align {
            TextAlign::Left => 0.0,
            TextAlign::Center => ((self.inner_w - self.cur_w) / 2.0).max(0.0),
            TextAlign::Right => (self.inner_w - self.cur_w).max(0.0),
        };
        self.inner_x + offset
    }

    fn place_item(inner_x: f32, content_right: f32, item: &PaintItem, shift: f32) -> PaintItem {
        match item {
            PaintItem::Box {
                rect,
                background,
                border_width,
                border_color,
            } => PaintItem::Box {
                rect: Rect {
                    x: rect.x + shift,
                    y: rect.y,
                    w: nonneg(rect.w),
                    h: nonneg(rect.h),
                },
                background: *background,
                border_width: *border_width,
                border_color: *border_color,
            },
            PaintItem::Text(run) => {
                let mut r = run.clone();
                r.rect.x += shift;
                if r.rect.x < inner_x {
                    r.rect.w = (r.rect.w - (inner_x - r.rect.x)).max(0.0);
                    r.rect.x = inner_x;
                }
                let avail = (content_right - r.rect.x).max(0.0);
                if r.rect.w > avail {
                    r.rect.w = avail;
                }
                r.rect.w = nonneg(r.rect.w);
                PaintItem::Text(r)
            }
        }
    }

    fn reset_after_line(&mut self, frames: &mut [InlineFrame]) {
        self.items.clear();
        self.interactives.clear();
        self.node_rects.clear();
        self.cur_w = 0.0;
        self.has_words = false;
        self.has_content = false;
        self.space_before_next = false;
        self.merge_open = false;
        self.line_h = self.base_lh;
        self.line_top = self.cursor_y;
        for f in frames.iter_mut() {
            f.cur_line_start = 0;
        }
    }

    fn flush_line(&mut self, frames: &mut [InlineFrame], out: &mut LayoutAccum) {
        if !self.has_content {
            self.reset_after_line(frames);
            return;
        }
        let shift = self.shift_x();
        let ix = self.inner_x;
        let cr = self.content_right();
        let shifted: Vec<PaintItem> = self
            .items
            .iter()
            .map(|it| Self::place_item(ix, cr, it, shift))
            .collect();

        for f in frames.iter_mut() {
            for (idx, item) in shifted.iter().enumerate() {
                if idx >= f.cur_line_start {
                    if let PaintItem::Text(run) = item {
                        f.flushed_rects.push(run.rect);
                    }
                }
            }
        }

        out.items.extend(shifted);
        for r in self.interactives.drain(..) {
            out.interactives.push(InteractiveRegion {
                rect: Rect {
                    x: r.rect.x + shift,
                    y: r.rect.y,
                    w: r.rect.w,
                    h: r.rect.h,
                },
                node_id: r.node_id,
                href: r.href,
                label: r.label,
                kind: r.kind,
            });
        }
        for (id, r) in self.node_rects.drain(..) {
            out.node_rects.push((
                id,
                Rect {
                    x: r.x + shift,
                    y: r.y,
                    w: r.w,
                    h: r.h,
                },
            ));
        }

        self.cursor_y = self.line_top + self.line_h;
        self.reset_after_line(frames);
    }

    fn force_break(&mut self, frames: &mut [InlineFrame], out: &mut LayoutAccum) {
        if self.has_content {
            self.flush_line(frames, out);
        } else {
            self.cursor_y = self.line_top + self.line_h;
            self.reset_after_line(frames);
        }
    }

    fn add_text(
        &mut self,
        text: &str,
        style: &ComputedStyle,
        frames: &mut [InlineFrame],
        out: &mut LayoutAccum,
    ) {
        if text.is_empty() {
            return;
        }
        let starts_ws = text.starts_with(char::is_whitespace);
        let ends_ws = text.ends_with(char::is_whitespace);
        for (wi, word) in text.split_whitespace().enumerate() {
            let mut sep = if self.has_words
                && if wi == 0 {
                    self.space_before_next || starts_ws
                } else {
                    true
                } {
                " "
            } else {
                ""
            };
            let mut piece_w = text_w(sep, style.font_size) + text_w(word, style.font_size);
            if self.cur_w + piece_w > self.inner_w && self.cur_w > 0.0 && self.has_content {
                self.flush_line(frames, out);
                sep = "";
                piece_w = text_w(word, style.font_size);
            }
            self.line_h = self.line_h.max(style.font_size * 1.35);

            let can_merge = self.merge_open
                && matches!(self.items.last(), Some(PaintItem::Text(r)) if run_matches(r, style));
            if can_merge {
                if let Some(PaintItem::Text(run)) = self.items.last_mut() {
                    run.text.push_str(sep);
                    run.text.push_str(word);
                    run.rect.w = text_w(&run.text, style.font_size);
                }
            } else {
                self.items.push(PaintItem::Text(TextRun {
                    rect: Rect {
                        x: self.cur_w,
                        y: self.line_top,
                        w: piece_w,
                        h: style.font_size * 1.35,
                    },
                    text: format!("{sep}{word}"),
                    color: style.color,
                    font_size: style.font_size,
                    bold: style.bold,
                    underline: style.underline,
                    italic: style.italic,
                }));
                self.merge_open = true;
            }
            self.cur_w += piece_w;
            self.has_words = true;
            self.has_content = true;
            self.space_before_next = true;
        }
        self.space_before_next = text.trim().is_empty() || ends_ws;
    }

    fn add_inline_block(
        &mut self,
        engine: &Engine,
        node: NodeId,
        tag: &str,
        style: &ComputedStyle,
        frames: &mut [InlineFrame],
        out: &mut LayoutAccum,
    ) {
        let doc = engine.doc;
        let label = label_for(doc, engine.values, node, tag);
        let pad_l = nonneg(style.padding[3]) + nonneg(style.border_width);
        let pad_r = nonneg(style.padding[1]) + nonneg(style.border_width);
        let pad_top = nonneg(style.padding[0]) + nonneg(style.border_width);
        let pad_bot = nonneg(style.padding[2]) + nonneg(style.border_width);
        let est_w = text_w(&label, style.font_size) + pad_l + pad_r;
        let box_w = match style.width {
            Some(w) if w.is_finite() => w.max(16.0),
            _ => est_w.max(16.0),
        };
        let ib_inner_w = (box_w - pad_l - pad_r).max(1.0);
        let lines = wrap_label(&label, style.font_size, ib_inner_w);
        let inner_h = lines.len().max(1) as f32 * style.font_size * 1.35;
        let box_h = inner_h + pad_top + pad_bot;
        let m = style.margin.map(nonneg);
        let footprint = m[3] + box_w + m[1];

        if self.cur_w + footprint > self.inner_w && self.cur_w > 0.0 {
            self.flush_line(frames, out);
        }

        let box_rect_rel = Rect {
            x: self.cur_w + m[3],
            y: self.line_top + m[0],
            w: box_w,
            h: box_h,
        };
        self.merge_open = false;
        if style.background_color.is_some() || style.border_width > 0.0 {
            self.items.push(PaintItem::Box {
                rect: box_rect_rel,
                background: style.background_color,
                border_width: nonneg(style.border_width),
                border_color: style.border_color,
            });
        }
        let lh = style.font_size * 1.35;
        for (i, line) in lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let w = text_w(line, style.font_size).min(ib_inner_w).max(0.0);
            self.items.push(PaintItem::Text(TextRun {
                rect: Rect {
                    x: box_rect_rel.x + pad_l,
                    y: box_rect_rel.y + pad_top + i as f32 * lh,
                    w,
                    h: lh,
                },
                text: line.clone(),
                color: style.color,
                font_size: style.font_size,
                bold: style.bold,
                underline: style.underline,
                italic: style.italic,
            }));
        }
        self.node_rects.push((node, box_rect_rel));
        if is_interactive_tag(doc, node, tag) {
            self.interactives.push(InteractiveRegion {
                rect: box_rect_rel,
                node_id: node,
                href: link_href(doc, node, tag),
                label,
                kind: kind_for_tag(doc, node, tag),
            });
        }

        self.cur_w += footprint;
        self.line_h = self.line_h.max(m[0] + box_h + m[2]);
        self.has_content = true;
        self.space_before_next = true;
        self.merge_open = false;
    }

    fn close_frame(&self, frame: InlineFrame, out: &mut LayoutAccum) {
        let shift = self.shift_x();
        let ix = self.inner_x;
        let cr = self.content_right();
        let start = frame.cur_line_start.min(self.items.len());
        let mut rects = frame.flushed_rects.clone();
        for item in &self.items[start..] {
            if let PaintItem::Text(run) = Self::place_item(ix, cr, item, shift) {
                rects.push(run.rect);
            }
        }
        let union = union_rects(&rects);
        if let Some(raw_href) = frame.href {
            let mut rect = union.unwrap_or(Rect {
                x: (self.inner_x + self.cur_w).min((cr - 8.0).max(self.inner_x)),
                y: self.line_top,
                w: 8.0,
                h: self.base_lh,
            });
            rect.w = nonneg(rect.w).max(4.0);
            rect.h = nonneg(rect.h).max(4.0);
            let label = if frame.label.is_empty() {
                raw_href.clone()
            } else {
                frame.label.clone()
            };
            out.interactives.push(InteractiveRegion {
                rect,
                node_id: frame.node_id,
                href: Some(raw_href),
                label,
                kind: InteractiveKind::Link,
            });
            out.node_rects.push((frame.node_id, rect));
        } else if let Some(rect) = union {
            out.node_rects.push((frame.node_id, rect));
        }
    }

    fn process_children(
        &mut self,
        engine: &Engine,
        node: NodeId,
        style: &ComputedStyle,
        frames: &mut Vec<InlineFrame>,
        out: &mut LayoutAccum,
    ) {
        for &child in &engine.doc.node(node).children {
            match &engine.doc.node(child).kind {
                NodeKind::Text(text) => {
                    self.add_text(text, style, frames, out);
                }
                NodeKind::Document => {}
                NodeKind::DocumentFragment => {
                    self.process_children(engine, child, style, frames, out);
                }
                NodeKind::Comment(_) => {}
                NodeKind::Element(_) => {
                    let tag = engine.doc.tag_name(child).unwrap_or("");
                    if is_always_hidden(tag) {
                        continue;
                    }
                    if tag == "br" {
                        self.force_break(frames, out);
                        continue;
                    }
                    let cs = engine.styles.style_for(engine.doc, child, style);
                    match cs.display {
                        Display::None => {}
                        Display::Block => {
                            self.flush_line(frames, out);
                            let next_y = engine.layout_element_block(
                                child,
                                &cs,
                                self.inner_x,
                                self.inner_w,
                                self.cursor_y,
                                out,
                            );
                            self.cursor_y = next_y;
                            self.line_top = next_y;
                            self.line_h = self.base_lh;
                            self.space_before_next = false;
                            self.merge_open = false;
                        }
                        Display::Inline => {
                            self.merge_open = false;
                            let frame = InlineFrame {
                                node_id: child,
                                label: label_for(engine.doc, engine.values, child, tag),
                                href: link_href(engine.doc, child, tag),
                                flushed_rects: Vec::new(),
                                cur_line_start: self.items.len(),
                            };
                            frames.push(frame);
                            self.process_children(engine, child, &cs, frames, out);
                            if let Some(done) = frames.pop() {
                                self.close_frame(done, out);
                            }
                            self.merge_open = false;
                        }
                        Display::InlineBlock => {
                            self.add_inline_block(engine, child, tag, &cs, frames, out);
                        }
                    }
                }
            }
        }
    }
}

struct Engine<'a> {
    doc: &'a HtmlDocument,
    styles: &'a Stylesheet,
    values: Option<&'a HashMap<NodeId, String>>,
}

impl Engine<'_> {
    fn layout_element_block(
        &self,
        node: NodeId,
        style: &ComputedStyle,
        parent_x: f32,
        parent_w: f32,
        cursor_y: f32,
        out: &mut LayoutAccum,
    ) -> f32 {
        let tag = self.doc.tag_name(node).unwrap_or("");
        if tag.is_empty() || is_always_hidden(tag) || style.display == Display::None {
            return cursor_y;
        }
        let m = style.margin.map(nonneg);
        let pad_t = nonneg(style.padding[0]);
        let pad_b = nonneg(style.padding[2]);
        let pad_l = nonneg(style.padding[3]);
        let pad_r = nonneg(style.padding[1]);
        let bw = nonneg(style.border_width);

        let box_x = parent_x + m[3];
        let box_w = match style.width {
            Some(w) if w.is_finite() => w.max(16.0),
            _ => (parent_w - m[3] - m[1]).max(16.0),
        };
        let box_y = cursor_y + m[0];
        let inner_x = box_x + pad_l + bw;
        let inner_w = (box_w - pad_l - pad_r - 2.0 * bw).max(1.0);
        let content_top = box_y + pad_t + bw;

        let mut child_acc = LayoutAccum::default();
        let mut lf = LineFlow::new(inner_x, inner_w, style, content_top);
        let mut frames = Vec::new();
        lf.process_children(self, node, style, &mut frames, &mut child_acc);
        lf.flush_line(&mut frames, &mut child_acc);
        let child_bottom = lf.cursor_y;

        let min_h = if tag == "hr" { 3.0 } else { 0.0 };
        let content_h = (child_bottom - content_top).max(min_h).max(0.0);
        let box_h = content_h + pad_t + pad_b + 2.0 * bw;
        let box_rect = Rect {
            x: box_x,
            y: box_y,
            w: box_w,
            h: box_h,
        };

        if style.background_color.is_some() || bw > 0.0 {
            out.items.push(PaintItem::Box {
                rect: box_rect,
                background: style.background_color,
                border_width: bw,
                border_color: style.border_color,
            });
        }
        out.node_rects.push((node, box_rect));
        out.append(child_acc);
        if is_interactive_tag(self.doc, node, tag) {
            out.interactives.push(InteractiveRegion {
                rect: box_rect,
                node_id: node,
                href: link_href(self.doc, node, tag),
                label: label_for(self.doc, self.values, node, tag),
                kind: kind_for_tag(self.doc, node, tag),
            });
        }

        box_y + box_h + m[2]
    }

    fn layout_root_container(
        &self,
        start: NodeId,
        style: &ComputedStyle,
        vw: f32,
    ) -> (f32, LayoutAccum) {
        let mut acc = LayoutAccum::default();
        let mut lf = LineFlow::new(0.0, vw, style, 0.0);
        let mut frames = Vec::new();
        lf.process_children(self, start, style, &mut frames, &mut acc);
        lf.flush_line(&mut frames, &mut acc);
        (lf.cursor_y.max(0.0), acc)
    }
}

pub fn layout_document(
    doc: &HtmlDocument,
    styles: &Stylesheet,
    viewport_width: f32,
) -> LayoutResult {
    layout_document_with_values(doc, styles, viewport_width, None)
}

/// Same pure-std layout as [`layout_document`], with live DOM form values used
/// for text input/textarea/select display labels (and fixed password mask for
/// `<input type="password">`). Bounded native subset only; not Chromium layout.
pub fn layout_document_with_values(
    doc: &HtmlDocument,
    styles: &Stylesheet,
    viewport_width: f32,
    values: Option<&HashMap<NodeId, String>>,
) -> LayoutResult {
    let vw = if viewport_width.is_finite() {
        viewport_width.clamp(120.0, 4000.0)
    } else {
        1024.0
    };
    let start = if doc.tag_name(doc.body()) == Some("body") {
        doc.body()
    } else {
        doc.root
    };
    let engine = Engine {
        doc,
        styles,
        values,
    };
    let root_parent_style = ComputedStyle::default();
    let root_style = match doc.tag_name(start) {
        Some(_) => styles.style_for(doc, start, &root_parent_style),
        None => ComputedStyle::default(),
    };

    if root_style.display == Display::None || doc.tag_name(start).is_some_and(is_always_hidden) {
        return LayoutResult {
            viewport_width: vw,
            content_height: 0.0,
            paint_items: Vec::new(),
            interactives: Vec::new(),
            node_rects: Vec::new(),
        };
    }

    let (content_height, mut acc) = engine.layout_root_container(start, &root_style, vw);
    if doc.tag_name(start) == Some("body") {
        if root_style.background_color.is_some() {
            acc.items.insert(
                0,
                PaintItem::Box {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w: vw,
                        h: content_height,
                    },
                    background: root_style.background_color,
                    border_width: 0.0,
                    border_color: root_style.border_color,
                },
            );
        }
        acc.node_rects.push((
            start,
            Rect {
                x: 0.0,
                y: 0.0,
                w: vw,
                h: content_height,
            },
        ));
    }

    LayoutResult {
        viewport_width: vw,
        content_height: content_height.max(0.0),
        paint_items: acc.items,
        interactives: acc.interactives,
        node_rects: acc.node_rects,
    }
}

pub fn hit_test(layout: &LayoutResult, x: f32, y_page: f32) -> Option<&InteractiveRegion> {
    let mut best: Option<&InteractiveRegion> = None;
    let mut best_area = f32::INFINITY;
    for region in &layout.interactives {
        if region.rect.contains(x, y_page) {
            let area = region.rect.w.max(0.0) * region.rect.h.max(0.0);
            if best.is_none() || area < best_area {
                best = Some(region);
                best_area = area;
            }
        }
    }
    best
}

pub fn paint_to_bgra(layout: &LayoutResult, scroll_y: f32, width: usize, height: usize) -> Vec<u8> {
    let scroll = finite_or(scroll_y, 0.0);
    let len = width.saturating_mul(height).saturating_mul(4);
    let mut out = vec![255u8; len];
    for px in out.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    for item in &layout.paint_items {
        match item {
            PaintItem::Box {
                rect,
                background,
                border_width,
                border_color,
            } => {
                let sy = rect.y - scroll;
                if let Some(rgb) = background {
                    let r = Rect {
                        x: rect.x,
                        y: sy,
                        w: rect.w,
                        h: rect.h,
                    };
                    fill_screen_rect(&mut out, width, height, r, *rgb);
                }
                if *border_width > 0.0 {
                    let t = border_width.max(1.0);
                    let w = rect.w.max(0.0);
                    let h = rect.h.max(0.0);
                    fill_screen_rect(
                        &mut out,
                        width,
                        height,
                        Rect {
                            x: rect.x,
                            y: sy,
                            w,
                            h: t,
                        },
                        *border_color,
                    );
                    fill_screen_rect(
                        &mut out,
                        width,
                        height,
                        Rect {
                            x: rect.x,
                            y: sy + (h - t).max(0.0),
                            w,
                            h: t,
                        },
                        *border_color,
                    );
                    let mid_y = sy + t;
                    let mid_h = (h - 2.0 * t).max(0.0);
                    if mid_h > 0.0 {
                        fill_screen_rect(
                            &mut out,
                            width,
                            height,
                            Rect {
                                x: rect.x,
                                y: mid_y,
                                w: t,
                                h: mid_h,
                            },
                            *border_color,
                        );
                        fill_screen_rect(
                            &mut out,
                            width,
                            height,
                            Rect {
                                x: rect.x + (w - t).max(0.0),
                                y: mid_y,
                                w: t,
                                h: mid_h,
                            },
                            *border_color,
                        );
                    }
                }
            }
            PaintItem::Text(run) => {
                draw_text_run(&mut out, width, height, run, scroll);
            }
        }
    }
    out
}

fn fill_screen_rect(out: &mut [u8], width: usize, height: usize, r: Rect, rgb: (u8, u8, u8)) {
    let rx = r.x;
    let ry = r.y;
    let rw = r.w;
    let rh = r.h;
    let x0 = finite_or(rx, 0.0).floor().max(0.0).min(width as f32) as usize;
    let y0 = finite_or(ry, 0.0).floor().max(0.0).min(height as f32) as usize;
    let x1 = finite_or(rx + rw, 0.0).ceil().max(0.0).min(width as f32) as usize;
    let y1 = finite_or(ry + rh, 0.0).ceil().max(0.0).min(height as f32) as usize;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    for y in y0..y1 {
        let row_start = (y * width + x0) * 4;
        for px in out[row_start..row_start + (x1 - x0) * 4]
            .as_chunks_mut::<4>()
            .0
        {
            px[0] = rgb.2;
            px[1] = rgb.1;
            px[2] = rgb.0;
            px[3] = 255;
        }
    }
}

fn draw_text_run(out: &mut [u8], width: usize, height: usize, run: &TextRun, scroll: f32) {
    if run.text.is_empty() {
        return;
    }
    let fs = finite_or(run.font_size, 16.0).max(4.0);
    let scale = (fs / 8.0).max(1.0) as usize;
    let glyph_h = (7 * scale).max(1) as i32;
    let run_h = run.rect.h.max(4.0);
    let top_f = run.rect.y - scroll + ((run_h - glyph_h as f32) * 0.5).max(0.0);
    let top_y = finite_or(top_f, 0.0).round() as i64;
    let run_left = finite_or(run.rect.x, 0.0);
    let run_right_limit = run_left + nonneg(run.rect.w);
    let mut pen_x = run_left;
    let rgb = run.color;

    for ch in run.text.chars() {
        if ch == ' ' {
            pen_x += char_width(' ', fs);
            continue;
        }
        if ch.is_control() {
            continue;
        }
        let cell_w = char_width(ch, fs).max(1.0);
        let cell_px_w = (cell_w.round() as i64).max(1);
        let left_px = finite_or(pen_x, 0.0).round() as i64;
        let right_px = (left_px + cell_px_w).min(run_right_limit.round() as i64);
        let glyph = if ch.is_ascii() {
            glyph_5x7(ch)
        } else {
            [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F]
        };
        for dy in 0..glyph_h {
            let y = top_y + dy as i64;
            if y < 0 || y >= height as i64 {
                continue;
            }
            let row = ((dy * 7) / glyph_h.max(1)).clamp(0, 6) as usize;
            let bits = glyph[row];
            for x in left_px..right_px {
                if x < 0 || x >= width as i64 {
                    continue;
                }
                let col = (((x - left_px) * 5) / cell_px_w.max(1)).clamp(0, 4) as u32;
                let mut on = (bits & (0x10 >> col)) != 0;
                if !on && run.bold && col > 0 {
                    on = (bits & (0x10 >> (col - 1))) != 0;
                }
                if on {
                    let o = ((y as usize * width) + x as usize) * 4;
                    out[o] = rgb.2;
                    out[o + 1] = rgb.1;
                    out[o + 2] = rgb.0;
                    out[o + 3] = 255;
                }
            }
        }
        pen_x += cell_w;
    }

    if run.underline {
        let uy = run.rect.y - scroll + run_h - 3.0;
        fill_screen_rect(
            out,
            width,
            height,
            Rect {
                x: run.rect.x,
                y: uy,
                w: run.rect.w,
                h: scale.clamp(1, 2) as f32,
            },
            rgb,
        );
    }
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '"' => [0x0A, 0x0A, 0x0A, 0x00, 0x00, 0x00, 0x00],
        '#' => [0x0A, 0x0A, 0x1F, 0x0A, 0x1F, 0x0A, 0x0A],
        '$' => [0x04, 0x0F, 0x14, 0x0E, 0x05, 0x1E, 0x04],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '&' => [0x0C, 0x12, 0x14, 0x08, 0x15, 0x12, 0x0D],
        '\'' => [0x0C, 0x04, 0x08, 0x00, 0x00, 0x00, 0x00],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '*' => [0x00, 0x04, 0x15, 0x0E, 0x15, 0x04, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0C, 0x04, 0x08],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '/' => [0x00, 0x01, 0x02, 0x04, 0x08, 0x10, 0x00],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        ';' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x04, 0x08],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '?' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        '@' => [0x0E, 0x11, 0x01, 0x0D, 0x15, 0x15, 0x0E],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        '\\' => [0x00, 0x10, 0x08, 0x04, 0x02, 0x01, 0x00],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        '^' => [0x04, 0x0A, 0x11, 0x00, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '`' => [0x08, 0x04, 0x02, 0x00, 0x00, 0x00, 0x00],
        'a' => [0x00, 0x00, 0x0E, 0x01, 0x0F, 0x11, 0x0F],
        'b' => [0x10, 0x10, 0x16, 0x19, 0x11, 0x11, 0x1E],
        'c' => [0x00, 0x00, 0x0E, 0x11, 0x10, 0x11, 0x0E],
        'd' => [0x01, 0x01, 0x0D, 0x13, 0x11, 0x11, 0x0F],
        'e' => [0x00, 0x00, 0x0E, 0x11, 0x1F, 0x10, 0x0E],
        'f' => [0x06, 0x09, 0x08, 0x1C, 0x08, 0x08, 0x08],
        'g' => [0x00, 0x00, 0x0F, 0x11, 0x0F, 0x01, 0x0E],
        'h' => [0x10, 0x10, 0x16, 0x19, 0x11, 0x11, 0x11],
        'i' => [0x04, 0x00, 0x0C, 0x04, 0x04, 0x04, 0x0E],
        'j' => [0x02, 0x00, 0x06, 0x02, 0x02, 0x12, 0x0C],
        'k' => [0x10, 0x10, 0x12, 0x14, 0x18, 0x14, 0x12],
        'l' => [0x0C, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'm' => [0x00, 0x00, 0x1A, 0x15, 0x15, 0x11, 0x11],
        'n' => [0x00, 0x00, 0x16, 0x19, 0x11, 0x11, 0x11],
        'o' => [0x00, 0x00, 0x0E, 0x11, 0x11, 0x11, 0x0E],
        'p' => [0x00, 0x00, 0x1E, 0x11, 0x1E, 0x10, 0x10],
        'q' => [0x00, 0x00, 0x0D, 0x13, 0x0D, 0x01, 0x01],
        'r' => [0x00, 0x00, 0x16, 0x19, 0x10, 0x10, 0x10],
        's' => [0x00, 0x00, 0x0F, 0x10, 0x0E, 0x01, 0x1E],
        't' => [0x08, 0x08, 0x1C, 0x08, 0x08, 0x09, 0x06],
        'u' => [0x00, 0x00, 0x11, 0x11, 0x11, 0x13, 0x0D],
        'v' => [0x00, 0x00, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'w' => [0x00, 0x00, 0x11, 0x11, 0x15, 0x15, 0x0A],
        'x' => [0x00, 0x00, 0x11, 0x0A, 0x04, 0x0A, 0x11],
        'y' => [0x00, 0x00, 0x11, 0x11, 0x0F, 0x01, 0x0E],
        'z' => [0x00, 0x00, 0x1F, 0x02, 0x04, 0x08, 0x1F],
        '{' => [0x02, 0x04, 0x04, 0x08, 0x04, 0x04, 0x02],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '}' => [0x08, 0x04, 0x04, 0x02, 0x04, 0x04, 0x08],
        '~' => [0x00, 0x08, 0x15, 0x02, 0x00, 0x00, 0x00],
        _ => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_contains_edges() {
        let r = Rect {
            x: 10.0,
            y: 20.0,
            w: 30.0,
            h: 40.0,
        };
        assert!(r.contains(10.0, 20.0));
        assert!(r.contains(39.999, 59.999));
        assert!(!r.contains(40.0, 30.0));
        assert!(!r.contains(20.0, 60.0));
        assert!(!r.contains(9.9, 30.0));
    }

    #[test]
    fn hit_test_prefers_smallest_area() {
        let mut layout = LayoutResult {
            viewport_width: 800.0,
            content_height: 600.0,
            paint_items: Vec::new(),
            interactives: vec![
                InteractiveRegion {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w: 100.0,
                        h: 100.0,
                    },
                    node_id: 1,
                    href: Some("outer".into()),
                    label: "outer".into(),
                    kind: InteractiveKind::Link,
                },
                InteractiveRegion {
                    rect: Rect {
                        x: 10.0,
                        y: 10.0,
                        w: 20.0,
                        h: 20.0,
                    },
                    node_id: 2,
                    href: Some("inner".into()),
                    label: "inner".into(),
                    kind: InteractiveKind::Link,
                },
            ],
            node_rects: Vec::new(),
        };
        assert_eq!(hit_test(&layout, 15.0, 15.0).map(|r| r.node_id), Some(2));
        assert_eq!(hit_test(&layout, 80.0, 80.0).map(|r| r.node_id), Some(1));
        assert!(hit_test(&layout, 200.0, 200.0).is_none());
        layout.interactives[1].rect = layout.interactives[0].rect;
        assert_eq!(hit_test(&layout, 15.0, 15.0).map(|r| r.node_id), Some(1));
    }

    #[test]
    fn rasterizer_bgra_order_and_determinism() {
        let doc = HtmlDocument::parse(
            "<html><body><div style=\"background-color:#112233;color:#ff0000\">Hello 世界</div></body></html>",
        );
        let styles = Stylesheet::from_html_styles(&doc);
        let l1 = layout_document(&doc, &styles, 400.0);
        let l2 = layout_document(&doc, &styles, 400.0);
        assert_eq!(l1.paint_items, l2.paint_items);
        let b1 = paint_to_bgra(&l1, 0.0, 200, 120);
        let b2 = paint_to_bgra(&l2, 0.0, 200, 120);
        assert_eq!(b1, b2);
        assert_eq!(b1.len(), 200 * 120 * 4);
        let o = (5 * 200 + 5) * 4;
        assert_eq!(&b1[o..o + 4], &[0x33, 0x22, 0x11, 255]);
        // Clipping must never panic.
        let _ = paint_to_bgra(&l1, -5000.0, 37, 19);
        let _ = paint_to_bgra(&l1, 999999.0, 10, 10);
    }
}
