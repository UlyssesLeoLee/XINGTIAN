//! Native browser session (`BrowserSession`) over the pure-`std` URL, HTTP, HTML,
//! CSS and layout modules, plus built-in `about:` pages and control-epoch fencing.
//!
//! Honesty boundary: this is a native in-process browser session model driving a
//! pure-std block/inline layout and software rasterization pipeline. It executes
//! **NO JavaScript**, performs **NO** CSS Grid/Flexbox spec layout, does **NO**
//! HTTPS/TLS (`HttpFetcher` refuses `https://`), defaults to **loopback-only**
//! outbound HTTP policy (`egress_blocked_public_internet_disabled` for public
//! internet hosts), is **NOT** full WHATWG HTML5 tree construction, **NOT**
//! Chromium/WebKit compatible, and provides **NO** OS sandbox or security
//! acceptance. `HandoffSession` control/epoch checks are an in-process semantic
//! model, not a real OS privilege boundary. Non-link controls activated via
//! `activate_ref` return their label and do not synthesize form submission/JS
//! actions; `activate_ref` returns the new URL when it navigates and the control
//! label for non-link controls.

use crate::css::Stylesheet;
use crate::handoff::{ControlOwner, HandoffSession};
use crate::html::{collapse_whitespace, HtmlDocument, NodeId};
use crate::http_client::{HttpFetcher, PageFetcher};
use crate::layout::{hit_test, layout_document, InteractiveKind, LayoutResult, Rect};
use crate::page::{PageHandle, PageRegistry};
use crate::url::Url;
use crate::EngineError;

#[derive(Clone, Debug)]
pub struct SnapshotRefEntry {
    pub reference: String, // "@1", "@2", ...
    pub node_id: NodeId,
    pub label: String,
    pub role: String,         // "link" | "button" | "input" | "other"
    pub href: Option<String>, // resolved absolute URL for links when resolvable
    pub rect: Option<Rect>,   // page-space rect from layout
}

#[derive(Clone, Debug)]
pub struct PageSnapshotInfo {
    pub generation: u64,
    pub scope: String, // "viewport" or "full"
    pub refs: Vec<SnapshotRefEntry>,
    pub text_summary: String,
}

pub struct BrowserSession {
    tenant: String,
    registry: PageRegistry,
    handle: PageHandle,
    fetcher: Box<dyn PageFetcher>,
    handoff: HandoffSession,
    url: Url,
    url_text: String,
    title: String,
    status: u16,
    doc: HtmlDocument,
    styles: Stylesheet,
    layout: LayoutResult,
    viewport_width: f32,
    viewport_height: f32,
    scroll_y: f32,
    generation: u64,
    refs: Vec<SnapshotRefEntry>,
    last_snapshot_generation: u64,
    back_stack: Vec<String>,
    forward_stack: Vec<String>,
}

fn clamp_vw(w: f32) -> f32 {
    if w.is_finite() {
        w.clamp(120.0, 4000.0)
    } else {
        1024.0
    }
}

fn push_history(stack: &mut Vec<String>, entry: String) {
    stack.push(entry);
    while stack.len() > 64 {
        stack.remove(0);
    }
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn role_of(kind: InteractiveKind) -> &'static str {
    match kind {
        InteractiveKind::Link => "link",
        InteractiveKind::Button => "button",
        InteractiveKind::Input => "input",
        InteractiveKind::Other => "other",
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

impl BrowserSession {
    fn create_blank(
        space_id: &str,
        viewport_width: f32,
        fetcher: Box<dyn PageFetcher>,
    ) -> Result<Self, String> {
        if space_id.trim().is_empty() {
            return Err("empty_space_id".to_string());
        }
        let mut registry = PageRegistry::new();
        let handle = registry
            .create_page(space_id)
            .map_err(|e| engine_error_code(&e).to_string())?;
        let handoff = HandoffSession::new(&format!("browser-session-{space_id}"))
            .map_err(|e| engine_error_code(&e).to_string())?;
        let url = Url::parse("about:blank")?;
        let vw = clamp_vw(viewport_width);
        let doc = HtmlDocument::parse("");
        let styles = Stylesheet::default();
        let layout = layout_document(&doc, &styles, vw);
        Ok(Self {
            tenant: space_id.to_string(),
            registry,
            handle,
            fetcher,
            handoff,
            url,
            url_text: "about:blank".to_string(),
            title: String::new(),
            status: 0,
            doc,
            styles,
            layout,
            viewport_width: vw,
            viewport_height: 900.0,
            scroll_y: 0.0,
            generation: 0,
            refs: Vec::new(),
            last_snapshot_generation: 0,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
        })
    }

    pub fn new(space_id: &str, viewport_width: f32) -> Result<Self, String> {
        let mut s = Self::create_blank(space_id, viewport_width, Box::new(HttpFetcher::default()))?;
        let home = Url::parse("about:home")?;
        s.load_target(&home)?;
        Ok(s)
    }

    pub fn with_fetcher(
        space_id: &str,
        viewport_width: f32,
        fetcher: Box<dyn PageFetcher>,
        initial_url: &str,
    ) -> Result<Self, String> {
        let base = Url::parse("about:home")?;
        let target = Url::parse(initial_url).or_else(|_| base.resolve(initial_url))?;
        let mut s = Self::create_blank(space_id, viewport_width, fetcher)?;
        s.load_target(&target)?;
        Ok(s)
    }

    fn load_target(&mut self, target: &Url) -> Result<(), String> {
        let (html_text, final_url_text, status) = if target.scheme == "about" {
            let name = target.path.trim_start_matches('/');
            let html = builtin_about_html(name).ok_or_else(|| "unknown_about_page".to_string())?;
            (html, target.to_url_string(), 200u16)
        } else {
            let resp = self.fetcher.fetch(target)?;
            let body_text = resp.body_text();
            let is_plain = resp.header("content-type").is_some_and(|ct| {
                ct.trim_start()
                    .to_ascii_lowercase()
                    .starts_with("text/plain")
            });
            let html = if is_plain {
                let escaped = escape_html(&body_text);
                format!(
                    "<html><head><title>Plain Text</title></head><body><pre>{escaped}</pre></body></html>"
                )
            } else {
                body_text
            };
            let final_url = if resp.final_url.trim().is_empty() {
                target.to_url_string()
            } else {
                resp.final_url.clone()
            };
            (html, final_url, resp.status)
        };

        let doc = HtmlDocument::parse(&html_text);
        let styles = Stylesheet::from_html_styles(&doc);
        let layout = layout_document(&doc, &styles, self.viewport_width);

        let new_handle = self
            .registry
            .navigate(&self.tenant, &self.handle)
            .map_err(|e| engine_error_code(&e).to_string())?;
        let next_gen = self
            .generation
            .saturating_add(1)
            .max(new_handle.page_generation.get());
        let next_url = Url::parse(&final_url_text).unwrap_or_else(|_| target.clone());
        let title = if doc.title.trim().is_empty() {
            final_url_text.clone()
        } else {
            doc.title.clone()
        };

        self.handle = new_handle;
        self.url = next_url;
        self.url_text = final_url_text;
        self.title = title;
        self.status = status;
        self.doc = doc;
        self.styles = styles;
        self.layout = layout;
        self.generation = next_gen;
        self.scroll_y = 0.0;
        self.refs.clear();
        Ok(())
    }

    pub fn navigate(&mut self, input: &str) -> Result<(), String> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err("empty_url".to_string());
        }
        let target = Url::parse(trimmed).or_else(|_| self.url.resolve(trimmed))?;
        let old_url_text = self.url_text.clone();
        self.load_target(&target)?;
        push_history(&mut self.back_stack, old_url_text);
        self.forward_stack.clear();
        Ok(())
    }

    pub fn go_back(&mut self) -> Result<bool, String> {
        let Some(target_str) = self.back_stack.last().cloned() else {
            return Ok(false);
        };
        let target = Url::parse(&target_str)?;
        let current = self.url_text.clone();
        self.load_target(&target)?;
        self.back_stack.pop();
        push_history(&mut self.forward_stack, current);
        Ok(true)
    }

    pub fn go_forward(&mut self) -> Result<bool, String> {
        let Some(target_str) = self.forward_stack.last().cloned() else {
            return Ok(false);
        };
        let target = Url::parse(&target_str)?;
        let current = self.url_text.clone();
        self.load_target(&target)?;
        self.forward_stack.pop();
        push_history(&mut self.back_stack, current);
        Ok(true)
    }

    pub fn reload(&mut self) -> Result<(), String> {
        let target = self.url.clone();
        self.load_target(&target)
    }

    pub fn set_viewport_size(&mut self, width: f32, height: f32) {
        self.viewport_width = clamp_vw(width);
        if height.is_finite() {
            self.viewport_height = height.clamp(100.0, 4000.0);
        }
        self.layout = layout_document(&self.doc, &self.styles, self.viewport_width);
        self.scroll_by(0.0);
    }

    pub fn set_viewport_width(&mut self, width: f32) {
        self.set_viewport_size(width, self.viewport_height);
    }

    pub fn scroll_by(&mut self, delta: f32) {
        let max_scroll = (self.layout.content_height - self.viewport_height).max(0.0);
        let d = if delta.is_finite() { delta } else { 0.0 };
        self.scroll_y = (self.scroll_y + d).clamp(0.0, max_scroll);
    }

    pub fn scroll_y(&self) -> f32 {
        self.scroll_y
    }

    pub fn activate_at(&mut self, x: f32, viewport_y: f32) -> Result<bool, String> {
        let page_y = viewport_y + self.scroll_y;
        let hit_href = hit_test(&self.layout, x, page_y).map(|r| r.href.clone());
        let Some(href_opt) = hit_href else {
            return Ok(false);
        };
        if let Some(raw_href) = href_opt {
            let target = self.url.resolve(&raw_href)?;
            self.navigate(&target.to_url_string())?;
        }
        Ok(true)
    }

    pub fn take_snapshot(&mut self, scope: &str) -> Result<PageSnapshotInfo, String> {
        if scope != "viewport" && scope != "full" {
            return Err("InvalidScope".to_string());
        }
        let min_y = self.scroll_y;
        let max_y = self.scroll_y + self.viewport_height;
        let mut entries: Vec<SnapshotRefEntry> = Vec::new();
        for region in &self.layout.interactives {
            if scope == "viewport"
                && (region.rect.y + region.rect.h < min_y || region.rect.y > max_y)
            {
                continue;
            }
            let href = region.href.as_ref().map(|raw| {
                self.url
                    .resolve(raw)
                    .map(|u| u.to_url_string())
                    .unwrap_or_else(|_| raw.clone())
            });
            let label = truncate_chars(&collapse_whitespace(&region.label), 80);
            let reference = format!("@{}", entries.len() + 1);
            entries.push(SnapshotRefEntry {
                reference,
                node_id: region.node_id,
                label,
                role: role_of(region.kind).to_string(),
                href,
                rect: Some(region.rect),
            });
        }

        let mut lines = vec![
            format!("URL: {}", self.url_text),
            format!("Title: {}", self.title),
            format!("HTTP: {}", self.status),
            format!("Scope: {scope}"),
            format!("Generation: {}", self.generation),
            format!("Control: {} epoch {}", self.control_label(), self.epoch()),
            String::new(),
        ];
        for e in &entries {
            match &e.href {
                Some(href) => lines.push(format!(
                    "{} [{}] {} -> {}",
                    e.reference, e.role, e.label, href
                )),
                None => lines.push(format!("{} [{}] {}", e.reference, e.role, e.label)),
            }
        }
        lines.push(String::new());
        lines.push("--- Page outline ---".to_string());
        lines.push(self.doc.to_outline_text(1200));
        let text_summary = lines.join("\n");

        self.refs = entries.clone();
        self.last_snapshot_generation = self.generation;
        Ok(PageSnapshotInfo {
            generation: self.generation,
            scope: scope.to_string(),
            refs: entries,
            text_summary,
        })
    }

    pub fn resolve_ref(&self, reference: &str) -> Result<SnapshotRefEntry, String> {
        if self.last_snapshot_generation != self.generation {
            return Err("StaleSnapshot".to_string());
        }
        if !reference.starts_with('@') {
            return Err("InvalidLocator".to_string());
        }
        self.refs
            .iter()
            .find(|e| e.reference == reference)
            .cloned()
            .ok_or_else(|| "InvalidLocator".to_string())
    }

    pub fn activate_ref(&mut self, reference: &str) -> Result<String, String> {
        let entry = self.resolve_ref(reference)?;
        if let Some(href) = entry.href {
            self.navigate(&href)?;
            Ok(self.current_url().to_string())
        } else {
            Ok(entry.label)
        }
    }

    pub fn agent_navigate(&mut self, epoch: u64, url: &str) -> Result<(), String> {
        self.handoff
            .agent_step(epoch, "navigate")
            .map_err(|e| engine_error_code(&e).to_string())?;
        self.navigate(url)
    }

    pub fn agent_activate_ref(&mut self, epoch: u64, reference: &str) -> Result<String, String> {
        self.handoff
            .agent_step(epoch, "activate_ref")
            .map_err(|e| engine_error_code(&e).to_string())?;
        self.activate_ref(reference)
    }

    pub fn agent_snapshot(&mut self, epoch: u64, scope: &str) -> Result<PageSnapshotInfo, String> {
        self.handoff
            .agent_step(epoch, "snapshot")
            .map_err(|e| engine_error_code(&e).to_string())?;
        self.take_snapshot(scope)
    }

    pub fn hand_off(&mut self, reason: &str) -> Result<u64, String> {
        let epoch = self.handoff.epoch();
        self.handoff
            .handoff_to_user(epoch, reason)
            .map_err(|e| engine_error_code(&e).to_string())
    }

    pub fn user_takeover(&mut self) -> Result<u64, String> {
        self.handoff
            .user_takeover()
            .map_err(|e| engine_error_code(&e).to_string())
    }

    pub fn user_release(&mut self) -> Result<u64, String> {
        self.handoff
            .user_release()
            .map_err(|e| engine_error_code(&e).to_string())
    }

    pub fn epoch(&self) -> u64 {
        self.handoff.epoch()
    }

    pub fn owner_is_user(&self) -> bool {
        self.handoff.owner() == ControlOwner::User
    }

    pub fn control_label(&self) -> &'static str {
        if self.owner_is_user() {
            "USER"
        } else {
            "AGENT"
        }
    }

    pub fn current_url(&self) -> &str {
        &self.url_text
    }

    pub fn url(&self) -> &Url {
        &self.url
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn status(&self) -> u16 {
        self.status
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn layout(&self) -> &LayoutResult {
        &self.layout
    }

    pub fn doc(&self) -> &HtmlDocument {
        &self.doc
    }

    pub fn back_count(&self) -> usize {
        self.back_stack.len()
    }

    pub fn forward_count(&self) -> usize {
        self.forward_stack.len()
    }

    pub fn link_count(&self) -> usize {
        self.layout
            .interactives
            .iter()
            .filter(|r| r.kind == InteractiveKind::Link)
            .count()
    }

    pub fn interactive_count(&self) -> usize {
        self.layout.interactives.len()
    }

    pub fn status_line(&self) -> String {
        format!(
            "HTTP {} | {} | {} | {} epoch {} | gen {} | links {} | interactive {}",
            self.status,
            self.title,
            self.url_text,
            self.control_label(),
            self.epoch(),
            self.generation,
            self.link_count(),
            self.interactive_count()
        )
    }
}

pub fn engine_error_code(err: &EngineError) -> &'static str {
    match err {
        EngineError::InvalidDag => "InvalidDag",
        EngineError::ResourceExhausted => "ResourceExhausted",
        EngineError::Unauthorized => "Unauthorized",
        EngineError::Conflict => "Conflict",
        EngineError::StaleSnapshot => "StaleSnapshot",
        EngineError::InvalidPrecondition => "InvalidPrecondition",
        EngineError::InvalidLocator => "InvalidLocator",
        EngineError::ActionabilityFailed => "ActionabilityFailed",
        EngineError::UnsupportedFeature => "UnsupportedFeature",
        EngineError::IdempotencyKeyReuse => "IdempotencyKeyReuse",
        EngineError::StaleLease => "StaleLease",
        EngineError::EffectUncertain => "EffectUncertain",
        EngineError::EventGap => "EventGap",
        EngineError::Expired => "Expired",
        EngineError::InvalidTransition => "InvalidTransition",
    }
}

fn builtin_about_html(name: &str) -> Option<String> {
    match name {
        "home" => Some(
            r##"<html><head><title>XINGTIAN 3D Browser — Native Core Home</title>
<style>
body { background-color: #FFF6DC; color: #141414; font-size: 16px; }
.banner { background-color: #FFD428; border: 3px solid #111111; padding: 16px 20px 16px 20px; margin: 12px 14px 12px 14px; }
.card { background-color: #FFFFFF; border: 2px solid #1b1b1b; padding: 10px 14px 10px 14px; margin: 12px 14px 12px 14px; }
.accent { background-color: #E6F4FF; }
.note { color: #8b1e1e; font-size: 14px; }
a { color: #0048cc; text-decoration: underline; }
</style></head><body>
<div class="banner">
<h1>XINGTIAN Native Browser</h1>
<p>Pure-Rust native core: html parser, css cascade, block/inline layout engine, software BGRA rasterizer and native browser session.</p>
</div>
<div class="card">
<h2>Explore Built-in Pages</h2>
<ul>
<li><a href="about:guide">User Guide &amp; Controls</a> — navigation, 3D viewport clicks, snapshots and handoff.</li>
<li><a href="about:styles">Layout &amp; CSS Showcase</a> — colored boxes, inline styles, alignment and wrapping.</li>
<li><a href="about:blank">Blank Page</a> — an empty white canvas.</li>
</ul>
<p><a href="guide">Relative link to guide</a> (resolves from about:home)</p>
</div>
<div class="card accent">
<h2>Real Browsing &amp; Network Policy</h2>
<p>Type a URL or click links to fetch real resources. Examples: http://127.0.0.1:8765/index.html or file:///C:/path/page.html.</p>
<p class="note">Policy honesty: default HTTP policy is loopback-only; public internet egress is disabled. HTTPS/TLS is not supported in pure std and https:// URLs are refused without downgrade. JavaScript is never executed.</p>
</div>
<div class="card">
<h2>Loopback Demo</h2>
<p><a href="http://127.0.0.1:8765/index.html">Open Loopback Demo Site (port 8765)</a> — if no local server is listening, the fetch fails cleanly and keeps this page.</p>
<p><a href="about:home">Reload Home</a></p>
</div>
</body></html>"##.to_string(),
        ),
        "guide" => Some(
            r##"<html><head><title>Browser Guide &amp; 3D Controls</title>
<style>
body { background-color: #F4F8FF; color: #101820; font-size: 16px; }
header { background-color: #3B82F6; color: #FFFFFF; border: 3px solid #102A56; padding: 12px 18px 12px 18px; margin: 10px; }
.box { background-color: #FFFFFF; border: 2px solid #25457A; padding: 10px 14px 10px 14px; margin: 10px 14px 10px 14px; }
</style></head><body>
<header><h1>Browser Guide &amp; 3D Controls</h1></header>
<div class="box">
<h2>Navigation</h2>
<ul>
<li>Use the URL bar to open http://127.0.0.1:PORT/ pages, file:// pages, or about: pages.</li>
<li>Back / Forward / Reload walk real history stacks. Navigating a new URL clears forward history.</li>
<li>Click links directly on the 3D viewport plane, or use 3D Snapshot pins labelled @1, @2, ...</li>
</ul>
<h2>Snapshots and Refs</h2>
<p>Each snapshot numbers visible interactive elements @1..@N. Any navigation invalidates old refs with StaleSnapshot; unknown refs return InvalidLocator.</p>
<h2>Spaces, Carousel and Handoff</h2>
<p>Switch spaces with the Space carousel. Each BrowserSession has isolated history, refs and control epoch.</p>
<p>Use handOff to give the human USER control, takeOver to take it back, and release to hand control back to the AGENT with a fresh epoch.</p>
<p><a href="about:home">Back to Home</a> | <a href="about:styles">Styles Showcase</a> | <a href="home">Relative home</a></p>
</div>
</body></html>"##.to_string(),
        ),
        "styles" => Some(
            r##"<html><head><title>Native CSS &amp; Layout Showcase</title>
<style>
body { background-color: #FFFFFF; color: #111111; }
.swatches { background-color: #E8F5E9; border: 3px solid #1B5E20; padding: 10px 14px 10px 14px; margin: 12px; }
.warm { background-color: #FFE0B2; border: 2px solid #E65100; padding: 8px 12px 8px 12px; margin: 10px 20px 10px 20px; width: 420px; }
a { color: #0037b8; }
</style></head><body>
<h1>Native CSS &amp; Layout Showcase</h1>
<div class="swatches">
<h2>Block Boxes, Margins, Padding and Borders</h2>
<p class="warm">Fixed width 420px box with warm orange background and border. Text wraps deterministically inside content width.</p>
<p style="background-color:#E1BEE7; padding:6px; border:1px solid #4A148C">Purple inline-block-style swatch (block paragraph).</p>
</div>
<div class="warm">
<h3>Typography and Inline Styles</h3>
<p><b>Bold</b>, <i>italic</i>, <u>underline</u>, and <span style="color:#c81e1e;background-color:#fff3b0">red text on pale yellow background</span>.</p>
<p style="text-align:center">This paragraph is center aligned.</p>
<p style="text-align:right">This paragraph is right aligned.</p>
</div>
<hr>
<h3>Wrapping Demonstration</h3>
<p>When the viewport becomes narrow, this long paragraph of ordinary prose wraps word by word onto successive lines without overflowing the right content edge. Resize the 3D panel or narrow the viewport to observe line breaks, line heights, and underline drawing.</p>
<p><button>Sample Button</button> <input type="text" value="editable text"> <input type="submit" value="Submit"></p>
<div style="display:none"><a href="about:guide">Hidden Decoy Link Must Not Be Snapshotted</a></div>
<p><a href="about:home">Home</a> | <a href="guide">Guide (relative)</a></p>
</body></html>"##.to_string(),
        ),
        "blank" => Some("<html><head><title>Blank</title></head><body></body></html>".to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http_client::FetchResponse;

    #[test]
    fn builtin_pages_load_without_fetcher_calls() {
        let mut s = BrowserSession::new("unit-home", 900.0).expect("home loads");
        assert_eq!(s.current_url(), "about:home");
        assert_eq!(s.back_count(), 0);
        assert_eq!(s.status(), 200);
        assert_eq!(s.epoch(), 1);
        assert!(!s.owner_is_user());
        assert!(s.link_count() >= 5);
        s.navigate("guide").unwrap();
        assert_eq!(s.current_url(), "about:guide");
        assert_eq!(s.back_count(), 1);
        assert_eq!(s.title(), "Browser Guide & 3D Controls");
        s.navigate("about:does-not-exist").unwrap_err();
        assert_eq!(s.current_url(), "about:guide");
        assert_eq!(s.back_count(), 1);
    }

    #[test]
    fn text_plain_is_escaped() {
        let fetcher = |u: &Url| -> Result<FetchResponse, String> {
            Ok(FetchResponse {
                final_url: u.to_url_string(),
                status: 200,
                reason: "OK".into(),
                headers: vec![("content-type".into(), "text/plain".into())],
                body: b"<b>hi</b> & bye".to_vec(),
            })
        };
        let s = BrowserSession::with_fetcher(
            "plain-space",
            800.0,
            Box::new(fetcher),
            "http://127.0.0.1:1/a.txt",
        )
        .unwrap();
        assert!(s.doc().elements_by_tag("b").is_empty());
        assert!(s
            .doc()
            .text_content(s.doc().body())
            .contains("<b>hi</b> & bye"));
    }
}
