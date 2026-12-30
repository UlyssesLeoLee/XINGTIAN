//! P13 原生浏览器 3D 工作区：4 个相互隔离的真实 `aiweb_core::browser::BrowserSession`。
//!
//! 本模块只做会话管理、实时 DOM 快照 `@N` 引用同步、代际校验与交接状态透传；
//! 从不自动 handoff 或推进 epoch。诚实边界：纯 std HTML/CSS 子集、回环 HTTP、
//! 本地 file 与内置 about 页面，无 JS、无 TLS/HTTPS，非完整浏览器兼容或安全验收。

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use aiweb_core::browser::{BrowserSession, FindMatch, PageSnapshotInfo, SnapshotRefEntry};
use aiweb_core::layout::InteractiveKind;
use aiweb_core::url::Url;

use super::contract;

pub const PAGE_TEX_W: usize = 640;
pub const PAGE_TEX_H: usize = 480;
pub const MAX_LOG_LINES: usize = 64;

/// Chrome-like multi-space, multi-tab browsing workspace.
///
/// Bookmarks, history and tab metadata live in process memory only (`NOT durable
/// audit evidence`). Outbound HTTP stays subject to the session's default
/// `EgressPolicy::LoopbackOnly`, `https://` is refused without downgrade, and no
/// JavaScript is ever executed.
pub struct BrowserWorkspace {
    sessions: Vec<BrowserSession>,
    active: usize,
    pins: Vec<SnapshotRefEntry>,
    pins_generation: u64,
    scope: String,
    last_error: Option<String>,
    log: VecDeque<String>,
    tab_ids: Vec<Vec<u64>>,
    active_tab: Vec<usize>,
    parked: HashMap<(usize, u64), BrowserSession>,
    next_tab_id: u64,
    bookmarks: Vec<BookmarkEntry>,
    history: Vec<HistoryEntry>,
    next_visit_seq: u64,
    find_open: bool,
    find_query: String,
    find_matches: Vec<FindMatch>,
    find_index: usize,
}

impl BrowserWorkspace {
    pub fn new(initial_space: Option<&str>, initial_url: Option<&str>) -> Result<Self, String> {
        let active = match initial_space {
            None => 0,
            Some(id) => contract::SPACE_IDS
                .iter()
                .position(|candidate| *candidate == id)
                .ok_or_else(|| contract::UNKNOWN_SPACE.to_string())?,
        };
        let mut sessions = Vec::with_capacity(contract::SPACE_IDS.len());
        for id in contract::SPACE_IDS {
            let mut session = BrowserSession::new(id, PAGE_TEX_W as f32)?;
            session.set_viewport_size(PAGE_TEX_W as f32, PAGE_TEX_H as f32);
            sessions.push(session);
        }
        let mut ws = Self {
            sessions,
            active,
            pins: Vec::new(),
            pins_generation: 0,
            scope: "full".to_string(),
            last_error: None,
            log: VecDeque::new(),
            tab_ids: vec![vec![1], vec![2], vec![3], vec![4]],
            active_tab: vec![0; contract::SPACE_IDS.len()],
            parked: HashMap::new(),
            next_tab_id: 5,
            bookmarks: Vec::new(),
            history: Vec::new(),
            next_visit_seq: 1,
            find_open: false,
            find_query: String::new(),
            find_matches: Vec::new(),
            find_index: 0,
        };
        ws.take_snapshot("full")?;
        ws.push_log(format!(
            "workspace ready | space={} | epoch={}",
            contract::SPACE_IDS[ws.active],
            ws.active_session().epoch()
        ));
        if let Some(url) = initial_url {
            ws.open_target(url)?;
        }
        Ok(ws)
    }

    pub fn space_count(&self) -> usize {
        self.sessions.len()
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn select_space(&mut self, idx: usize) -> bool {
        if idx >= self.sessions.len() {
            return false;
        }
        self.active = idx;
        self.sync_dynamic_current();
        self.sync_find_for_tab(true);
        let scope = self.scope.clone();
        if let Err(err) = self.take_snapshot(&scope) {
            self.last_error = Some(err.clone());
            self.push_log(format!("snapshot failed on space switch: {err}"));
        }
        self.push_log(format!(
            "space -> {} ({})",
            contract::SPACE_IDS[idx],
            self.active_session().current_url()
        ));
        true
    }

    pub fn select_space_by_id(&mut self, id: &str) -> Result<(), &'static str> {
        let idx = contract::SPACE_IDS
            .iter()
            .position(|candidate| *candidate == id)
            .ok_or(contract::UNKNOWN_SPACE)?;
        self.select_space(idx);
        Ok(())
    }

    pub fn sessions(&self) -> &[BrowserSession] {
        &self.sessions
    }

    pub fn active_session(&self) -> &BrowserSession {
        &self.sessions[self.active]
    }

    pub fn active_session_mut(&mut self) -> &mut BrowserSession {
        &mut self.sessions[self.active]
    }

    pub fn open_target(&mut self, input: &str) -> Result<(), String> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            let err = "empty_url".to_string();
            self.last_error = Some(err.clone());
            self.push_log("open failed: empty_url".to_string());
            return Err(err);
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower == "about:history" {
            let html = render_history_page(self);
            return self.open_generated_page("about:history", &html, true);
        }
        if lower == "about:bookmarks" {
            let html = render_bookmarks_page(self);
            return self.open_generated_page("about:bookmarks", &html, true);
        }
        if lower == "about:clear-history" {
            self.clear_history();
            let html = render_history_page(self);
            return self.open_generated_page("about:history", &html, false);
        }
        if lower.starts_with(REMOVE_BOOKMARK_PREFIX) {
            let idx = match parse_remove_bookmark_index(&lower) {
                Ok(idx) => idx,
                Err(err) => return self.fail("open", err),
            };
            let _ = self.remove_bookmark(idx);
            let html = render_bookmarks_page(self);
            return self.open_generated_page("about:bookmarks", &html, false);
        }
        if lower == "about:newtab" {
            let html = render_ntp_page(self);
            return self.open_generated_page("about:newtab", &html, true);
        }
        if is_about_search_target(trimmed) {
            let query = search_query_from_url(trimmed).unwrap_or_default();
            let search_url = search_url_for_query(&query);
            let html = render_search_page(self, &query);
            return self.open_generated_page(&search_url, &html, true);
        }
        let target = if lower.contains("://") || lower.starts_with("about:") {
            trimmed.to_string()
        } else if is_rooted_or_existing_local_path(trimmed) || has_drive_colon_prefix(trimmed) {
            local_path_to_file_url(trimmed)
        } else {
            trimmed.to_string()
        };
        match self.active_session_mut().navigate(&target) {
            Ok(()) => {
                self.last_error = None;
                let url = self.active_session().current_url().to_string();
                self.record_history_visit();
                self.push_log(format!("open -> {url}"));
                let scope = self.scope.clone();
                if let Err(err) = self.take_snapshot(&scope) {
                    self.last_error = Some(err);
                }
                self.sync_find_for_tab(true);
                Ok(())
            }
            Err(err) => {
                self.last_error = Some(err.clone());
                self.push_log(format!("open failed: {err}"));
                Err(err)
            }
        }
    }

    pub fn go_back(&mut self) -> Result<bool, String> {
        match self.active_session_mut().go_back() {
            Ok(true) => {
                self.last_error = None;
                let url = self.active_session().current_url().to_string();
                self.push_log(format!("back -> {url}"));
                self.sync_dynamic_current();
                self.refresh_pins();
                self.sync_find_for_tab(true);
                Ok(true)
            }
            Ok(false) => Ok(false),
            Err(err) => self.fail("back", err),
        }
    }

    pub fn go_forward(&mut self) -> Result<bool, String> {
        match self.active_session_mut().go_forward() {
            Ok(true) => {
                self.last_error = None;
                let url = self.active_session().current_url().to_string();
                self.push_log(format!("forward -> {url}"));
                self.sync_dynamic_current();
                self.refresh_pins();
                self.sync_find_for_tab(true);
                Ok(true)
            }
            Ok(false) => Ok(false),
            Err(err) => self.fail("forward", err),
        }
    }

    pub fn reload(&mut self) -> Result<(), String> {
        match self.active_session_mut().reload() {
            Ok(()) => {
                self.last_error = None;
                let url = self.active_session().current_url().to_string();
                self.push_log(format!("reload -> {url}"));
                self.sync_dynamic_current();
                self.refresh_pins();
                self.sync_find_for_tab(true);
                Ok(())
            }
            Err(err) => self.fail::<()>("reload", err),
        }
    }

    pub fn go_home(&mut self) -> Result<(), String> {
        self.open_target("about:home")
    }

    pub fn viewport_click(&mut self, vx: f32, vy: f32) -> Result<bool, String> {
        if let Some(href) = self.active_session().link_at(vx, vy) {
            if is_dynamic_chrome_target(&href) {
                self.open_target(&href)?;
                return Ok(true);
            }
        }
        match self.active_session_mut().activate_at(vx, vy) {
            Ok(navigated) => {
                if navigated {
                    self.last_error = None;
                    let url = self.active_session().current_url().to_string();
                    self.record_history_visit();
                    self.push_log(format!("click navigate -> {url}"));
                    self.sync_dynamic_current();
                    self.refresh_pins();
                    self.sync_find_for_tab(true);
                }
                Ok(navigated)
            }
            Err(err) => self.fail("click", err),
        }
    }

    pub fn scroll(&mut self, delta: f32) {
        self.active_session_mut().scroll_by(delta);
    }

    pub fn take_snapshot(&mut self, scope: &str) -> Result<PageSnapshotInfo, String> {
        match self.active_session_mut().take_snapshot(scope) {
            Ok(info) => {
                self.pins = info.refs.clone();
                self.pins_generation = info.generation;
                self.scope = scope.to_string();
                Ok(info)
            }
            Err(err) => {
                self.last_error = Some(err.clone());
                Err(err)
            }
        }
    }

    pub fn pins(&self) -> &[SnapshotRefEntry] {
        &self.pins
    }

    pub fn pins_generation(&self) -> u64 {
        self.pins_generation
    }

    pub fn scope(&self) -> &str {
        &self.scope
    }

    pub fn set_scope(&mut self, scope: &str) -> Result<(), String> {
        if scope != "viewport" && scope != "full" {
            return Err("InvalidScope".to_string());
        }
        self.take_snapshot(scope).map(|_| ())
    }

    pub fn resolve_pin(&self, reference: &str) -> Result<SnapshotRefEntry, String> {
        if self.pins_generation != self.active_session().generation() {
            return Err("StaleSnapshot".to_string());
        }
        if !reference.starts_with('@') {
            return Err("InvalidLocator".to_string());
        }
        self.pins
            .iter()
            .find(|entry| entry.reference == reference)
            .cloned()
            .ok_or_else(|| "InvalidLocator".to_string())
    }

    pub fn activate_pin(&mut self, reference: &str) -> Result<String, String> {
        let entry = self.resolve_pin(reference)?;
        if let Some(href) = entry.href.as_deref() {
            if is_dynamic_chrome_target(href) {
                self.open_target(href)?;
                return Ok(self.active_session().current_url().to_string());
            }
        }
        let is_link = entry.href.is_some();
        match self.active_session_mut().activate_ref(&entry.reference) {
            Ok(result) => {
                self.last_error = None;
                if is_link {
                    self.record_history_visit();
                }
                self.push_log(format!("pin {reference} -> {result}"));
                self.sync_dynamic_current();
                self.refresh_pins();
                self.sync_find_for_tab(true);
                Ok(result)
            }
            Err(err) => self.fail("pin", err),
        }
    }

    pub fn agent_open_url(&mut self, epoch: u64, url: &str) -> Result<(), String> {
        match self.active_session_mut().agent_navigate(epoch, url) {
            Ok(()) => {
                self.last_error = None;
                let current = self.active_session().current_url().to_string();
                self.push_log(format!("agent open -> {current}"));
                self.refresh_pins();
                self.record_history_visit();
                self.sync_find_for_tab(true);
                Ok(())
            }
            Err(err) => self.fail("agent open", err),
        }
    }

    pub fn agent_activate_pin(&mut self, epoch: u64, reference: &str) -> Result<String, String> {
        match self
            .active_session_mut()
            .agent_activate_ref(epoch, reference)
        {
            Ok(result) => {
                self.last_error = None;
                self.push_log(format!("agent pin {reference} -> {result}"));
                self.refresh_pins();
                self.sync_find_for_tab(true);
                Ok(result)
            }
            Err(err) => self.fail("agent pin", err),
        }
    }

    pub fn hand_off(&mut self, reason: &str) -> Result<u64, String> {
        match self.active_session_mut().hand_off(reason) {
            Ok(epoch) => {
                self.last_error = None;
                self.push_log(format!("hand_off -> USER epoch {epoch}"));
                Ok(epoch)
            }
            Err(err) => self.fail("hand_off", err),
        }
    }

    pub fn user_takeover(&mut self) -> Result<u64, String> {
        match self.active_session_mut().user_takeover() {
            Ok(epoch) => {
                self.last_error = None;
                self.push_log(format!("user_takeover -> USER epoch {epoch}"));
                Ok(epoch)
            }
            Err(err) => self.fail("user_takeover", err),
        }
    }

    pub fn user_release(&mut self) -> Result<u64, String> {
        match self.active_session_mut().user_release() {
            Ok(epoch) => {
                self.last_error = None;
                self.push_log(format!("user_release -> AGENT epoch {epoch}"));
                Ok(epoch)
            }
            Err(err) => self.fail("user_release", err),
        }
    }

    pub fn epoch(&self) -> u64 {
        self.active_session().epoch()
    }

    pub fn owner_is_user(&self) -> bool {
        self.active_session().owner_is_user()
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn log_lines(&self) -> Vec<String> {
        self.log.iter().cloned().collect()
    }

    pub fn render_active_page_bgra(&self, tex_w: usize, tex_h: usize) -> Vec<u8> {
        aiweb_core::layout::paint_to_bgra(
            self.active_session().layout(),
            self.active_session().scroll_y(),
            tex_w,
            tex_h,
        )
    }

    fn refresh_pins(&mut self) {
        let scope = self.scope.clone();
        let _ = self.take_snapshot(&scope);
    }

    fn fail<T>(&mut self, action: &str, err: String) -> Result<T, String> {
        self.last_error = Some(err.clone());
        self.push_log(format!("{action} failed: {err}"));
        Err(err)
    }

    fn push_log(&mut self, line: String) {
        self.log.push_back(line);
        while self.log.len() > MAX_LOG_LINES {
            self.log.pop_front();
        }
    }
}

// ---------------------------------------------------------------------------
// P14 Chrome-style workspace contract (stubs below are filled by P14-03 agent;
// signatures MUST stay unchanged so P14-04 window layer compiles in parallel).
// ---------------------------------------------------------------------------

pub const MAX_BOOKMARKS: usize = 100;
pub const MAX_HISTORY_ENTRIES: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabInfo {
    pub id: u64,
    pub title: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkEntry {
    pub url: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub space_index: usize,
    pub visit_seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OmniboxResolution {
    Navigate(String),
    LocalSearch(String),
    Empty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OmniboxSuggestion {
    pub title: String,
    pub detail: String,
    pub kind: String, // "url" | "bookmark" | "history" | "tab" | "search"
    pub is_url: bool, // true -> detail opened via open_target; false -> local search on detail
}

/// Chrome-like omnibox classification adapted to pure-std loopback HTTP policy:
/// explicit schemes pass through; local paths become `file://`; bare loopback
/// hosts (`localhost[:port]/...`, `127.0.0.1...`, `[::1]...`) get `http://`;
/// non-space domain-like tokens (`example.com/x`) become `http://...` (public
/// egress still refused by policy); other text becomes a local search query.
pub fn classify_omnibox_input(input: &str) -> OmniboxResolution {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return OmniboxResolution::Empty;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("about:")
        || lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("file://")
    {
        return OmniboxResolution::Navigate(trimmed.to_string());
    }
    if is_rooted_or_existing_local_path(trimmed)
        || (has_drive_colon_prefix(trimmed) && trimmed.as_bytes()[0].is_ascii_alphabetic())
    {
        return OmniboxResolution::Navigate(local_path_to_file_url(trimmed));
    }
    let loopback_shorthand = lower == "localhost"
        || lower.starts_with("localhost:")
        || lower.starts_with("localhost/")
        || lower.starts_with("127.0.0.1:")
        || lower.starts_with("127.0.0.1/")
        || lower == "127.0.0.1"
        || lower.starts_with("[::1]")
            && (lower.len() == 5
                || lower
                    .as_bytes()
                    .get(5)
                    .is_some_and(|b| *b == b':' || *b == b'/'));
    if loopback_shorthand {
        return OmniboxResolution::Navigate(format!("http://{trimmed}"));
    }
    if !trimmed.chars().any(char::is_whitespace) && trimmed.contains('.') && !trimmed.contains("..")
    {
        return OmniboxResolution::Navigate(format!("http://{trimmed}"));
    }
    OmniboxResolution::LocalSearch(trimmed.to_string())
}

impl BrowserWorkspace {
    pub fn tabs_info(&self, space_idx: usize) -> Vec<TabInfo> {
        let Some(ids) = self.tab_ids.get(space_idx) else {
            return Vec::new();
        };
        let active_idx = self.active_tab.get(space_idx).copied().unwrap_or(0);
        ids.iter()
            .enumerate()
            .map(|(i, id)| {
                let session = if i == active_idx {
                    Some(&self.sessions[space_idx])
                } else {
                    self.parked.get(&(space_idx, *id))
                };
                let (title, url) = match session {
                    Some(s) => {
                        let raw_title = s.title().trim();
                        let url = s.current_url().to_string();
                        let title = if raw_title.is_empty() {
                            if url.is_empty() {
                                "New Tab".to_string()
                            } else {
                                url.clone()
                            }
                        } else {
                            raw_title.to_string()
                        };
                        (title, url)
                    }
                    None => ("New Tab".to_string(), String::new()),
                };
                TabInfo {
                    id: *id,
                    title,
                    url,
                }
            })
            .collect()
    }

    pub fn active_tab_index(&self) -> usize {
        self.active_tab.get(self.active).copied().unwrap_or(0)
    }

    pub fn tab_count(&self, space_idx: usize) -> usize {
        self.tab_ids.get(space_idx).map_or(0, Vec::len)
    }

    pub fn new_tab(&mut self, target: Option<&str>) -> Result<usize, String> {
        let space = self.active;
        let mut session = BrowserSession::new(contract::SPACE_IDS[space], PAGE_TEX_W as f32)?;
        session.set_viewport_size(PAGE_TEX_W as f32, PAGE_TEX_H as f32);
        if target.is_none() {
            let html = render_ntp_page(self);
            session.load_generated_html("about:newtab", &html)?;
        }
        let old_id = self.tab_ids[space][self.active_tab[space]];
        let old_session = std::mem::replace(&mut self.sessions[space], session);
        self.parked.insert((space, old_id), old_session);
        let new_id = self.next_tab_id;
        self.next_tab_id = self.next_tab_id.saturating_add(1);
        self.tab_ids[space].push(new_id);
        let new_idx = self.tab_ids[space].len() - 1;
        self.active_tab[space] = new_idx;
        self.sync_find_for_tab(true);
        if let Some(url) = target {
            if let Err(err) = self.open_target(url) {
                self.refresh_pins();
                self.sync_find_for_tab(true);
                return Err(err);
            }
            return Ok(self.active_tab_index());
        }
        self.refresh_pins();
        self.push_log(format!(
            "tab new -> {}",
            self.active_session().current_url()
        ));
        Ok(new_idx)
    }

    pub fn select_tab(&mut self, idx: usize) -> bool {
        let space = self.active;
        if idx >= self.tab_count(space) {
            return false;
        }
        self.switch_active_tab(space, idx);
        self.sync_dynamic_current();
        self.refresh_pins();
        self.sync_find_for_tab(true);
        self.push_log(format!(
            "tab select -> {}",
            self.active_session().current_url()
        ));
        true
    }

    pub fn close_tab(&mut self, idx: usize) -> bool {
        let space = self.active;
        let len = self.tab_ids[space].len();
        if idx >= len {
            return false;
        }
        let cur = self.active_tab[space];
        if len == 1 {
            let Ok(fresh) = self.make_ntp_session(space) else {
                self.last_error = Some("new_tab_session_failed".to_string());
                return false;
            };
            let fresh_id = self.next_tab_id;
            self.next_tab_id = self.next_tab_id.saturating_add(1);
            self.sessions[space] = fresh;
            self.tab_ids[space] = vec![fresh_id];
            self.active_tab[space] = 0;
            self.parked.retain(|(s, _), _| *s != space);
        } else if idx != cur {
            let closed_id = self.tab_ids[space][idx];
            self.tab_ids[space].remove(idx);
            self.parked.remove(&(space, closed_id));
            if idx < cur {
                self.active_tab[space] = cur - 1;
            }
        } else {
            let new_len = len - 1;
            let new_idx = if idx < new_len { idx } else { new_len - 1 };
            let neighbor_old_idx = if new_idx >= idx { new_idx + 1 } else { new_idx };
            let neighbor_id = self.tab_ids[space][neighbor_old_idx];
            if let Some(neighbor_session) = self.parked.remove(&(space, neighbor_id)) {
                self.tab_ids[space].remove(idx);
                self.sessions[space] = neighbor_session;
                self.active_tab[space] = new_idx;
            } else if let Ok(fresh) = self.make_ntp_session(space) {
                self.tab_ids[space].remove(idx);
                self.sessions[space] = fresh;
                self.active_tab[space] = new_idx.min(self.tab_ids[space].len() - 1);
            } else {
                return false;
            }
        }
        self.sync_dynamic_current();
        self.refresh_pins();
        self.sync_find_for_tab(true);
        self.push_log(format!(
            "tab close -> {}",
            self.active_session().current_url()
        ));
        true
    }

    pub fn next_tab(&mut self) {
        let len = self.tab_count(self.active);
        if len > 1 {
            let next = (self.active_tab_index() + 1) % len;
            self.select_tab(next);
        }
    }

    pub fn prev_tab(&mut self) {
        let len = self.tab_count(self.active);
        if len > 1 {
            let prev = (self.active_tab_index() + len - 1) % len;
            self.select_tab(prev);
        }
    }

    pub fn open_in_new_tab(&mut self, target: &str, background: bool) -> Result<(), String> {
        let orig = self.active_tab_index();
        self.new_tab(Some(target))?;
        if background && orig < self.tab_count(self.active) {
            self.select_tab(orig);
        }
        Ok(())
    }

    pub fn open_in_space_new_tab(&mut self, space_idx: usize, url: &str) -> Result<(), String> {
        if space_idx >= self.space_count() {
            let err = contract::UNKNOWN_SPACE.to_string();
            self.last_error = Some(err.clone());
            self.push_log(format!("open in space failed: {err}"));
            return Err(err);
        }
        self.select_space(space_idx);
        self.new_tab(Some(url))?;
        Ok(())
    }

    pub fn bookmarks(&self) -> &[BookmarkEntry] {
        &self.bookmarks
    }

    pub fn is_bookmarked_url(&self, url: &str) -> bool {
        let canonical = canonical_bookmark_url(url.trim());
        self.bookmarks.iter().any(|b| b.url == canonical)
    }

    pub fn is_bookmarked_current(&self) -> bool {
        self.is_bookmarked_url(self.active_session().current_url())
    }

    pub fn toggle_bookmark_current(&mut self) -> bool {
        let url = self.active_session().current_url().to_string();
        let canonical = canonical_bookmark_url(&url);
        if let Some(pos) = self.bookmarks.iter().position(|b| b.url == canonical) {
            self.remove_bookmark(pos);
            false
        } else {
            let title = self.active_session().title().to_string();
            self.add_bookmark(&canonical, &title)
        }
    }

    pub fn add_bookmark(&mut self, url: &str, title: &str) -> bool {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return false;
        }
        let canonical = canonical_bookmark_url(trimmed);
        if self.is_bookmarked_url(&canonical) {
            return false;
        }
        if self.bookmarks.len() >= MAX_BOOKMARKS {
            self.push_log("bookmark failed: max_bookmarks_reached".to_string());
            return false;
        }
        let clean_title = if title.trim().is_empty() {
            canonical.clone()
        } else {
            title.trim().chars().take(80).collect()
        };
        self.bookmarks.push(BookmarkEntry {
            url: canonical.clone(),
            title: clean_title,
        });
        self.push_log(format!("bookmark added: {canonical}"));
        true
    }

    pub fn remove_bookmark(&mut self, idx: usize) -> bool {
        if idx >= self.bookmarks.len() {
            return false;
        }
        let removed = self.bookmarks.remove(idx);
        self.push_log(format!("bookmark removed: {}", removed.url));
        true
    }

    pub fn open_bookmark(&mut self, idx: usize) -> Result<(), String> {
        let Some(entry) = self.bookmarks.get(idx) else {
            return Err("invalid_bookmark_index".to_string());
        };
        let url = entry.url.clone();
        self.open_target(&url)
    }

    pub fn history(&self) -> &[HistoryEntry] {
        &self.history
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.push_log("history cleared".to_string());
    }

    pub fn open_omnibox(&mut self, input: &str) -> Result<(), String> {
        match classify_omnibox_input(input) {
            OmniboxResolution::Empty => {
                self.last_error = Some("empty_url".to_string());
                self.push_log("open failed: empty_url".to_string());
                Err("empty_url".to_string())
            }
            OmniboxResolution::Navigate(target) => self.open_target(&target),
            OmniboxResolution::LocalSearch(query) => {
                let search_url = search_url_for_query(&query);
                let html = render_search_page(self, &query);
                self.open_generated_page(&search_url, &html, true)
            }
        }
    }

    pub fn omnibox_suggestions(&self, input: &str) -> Vec<OmniboxSuggestion> {
        let q = input.trim();
        let ql = q.to_lowercase();
        let mut out: Vec<OmniboxSuggestion> = Vec::new();
        let push_unique = |out: &mut Vec<OmniboxSuggestion>, item: OmniboxSuggestion| {
            if out.len() < 7
                && !out
                    .iter()
                    .any(|s| s.is_url == item.is_url && s.detail == item.detail)
            {
                out.push(item);
            }
        };
        if q.is_empty() {
            for entry in self.history.iter().take(3) {
                push_unique(
                    &mut out,
                    OmniboxSuggestion {
                        title: entry.title.clone(),
                        detail: entry.url.clone(),
                        kind: "history".to_string(),
                        is_url: true,
                    },
                );
            }
            for b in self.bookmarks.iter().take(4) {
                push_unique(
                    &mut out,
                    OmniboxSuggestion {
                        title: b.title.clone(),
                        detail: b.url.clone(),
                        kind: "bookmark".to_string(),
                        is_url: true,
                    },
                );
            }
            return out;
        }

        let is_search = matches!(classify_omnibox_input(q), OmniboxResolution::LocalSearch(_));
        if is_search {
            push_unique(
                &mut out,
                OmniboxSuggestion {
                    title: format!("Search locally for \"{q}\""),
                    detail: q.to_string(),
                    kind: "search".to_string(),
                    is_url: false,
                },
            );
        }
        let mut count = 0usize;
        for b in &self.bookmarks {
            if count >= 2 {
                break;
            }
            if text_matches(&b.title, &ql) || text_matches(&b.url, &ql) {
                let before = out.len();
                push_unique(
                    &mut out,
                    OmniboxSuggestion {
                        title: b.title.clone(),
                        detail: b.url.clone(),
                        kind: "bookmark".to_string(),
                        is_url: true,
                    },
                );
                if out.len() > before {
                    count += 1;
                }
            }
        }
        count = 0;
        for h in &self.history {
            if count >= 3 {
                break;
            }
            if text_matches(&h.title, &ql) || text_matches(&h.url, &ql) {
                let before = out.len();
                push_unique(
                    &mut out,
                    OmniboxSuggestion {
                        title: h.title.clone(),
                        detail: h.url.clone(),
                        kind: "history".to_string(),
                        is_url: true,
                    },
                );
                if out.len() > before {
                    count += 1;
                }
            }
        }
        count = 0;
        'tabs: for s in 0..self.space_count() {
            for tab in self.tabs_info(s) {
                if count >= 2 {
                    break 'tabs;
                }
                if text_matches(&tab.title, &ql) || text_matches(&tab.url, &ql) {
                    let before = out.len();
                    push_unique(
                        &mut out,
                        OmniboxSuggestion {
                            title: tab.title.clone(),
                            detail: tab.url.clone(),
                            kind: "tab".to_string(),
                            is_url: true,
                        },
                    );
                    if out.len() > before {
                        count += 1;
                    }
                }
            }
        }
        out
    }

    pub fn find_open(&self) -> bool {
        self.find_open
    }

    pub fn set_find_open(&mut self, open: bool) {
        self.find_open = open;
        if open {
            self.recompute_find(true);
            self.scroll_to_current_match();
        } else {
            self.find_matches.clear();
            self.find_index = 0;
        }
    }

    pub fn find_query(&self) -> &str {
        &self.find_query
    }

    pub fn set_find_query(&mut self, query: &str) {
        self.find_query = query.to_string();
        if self.find_open || !query.trim().is_empty() {
            self.find_open = true;
            self.recompute_find(true);
            self.scroll_to_current_match();
        }
    }

    pub fn find_matches_count(&self) -> usize {
        self.find_matches.len()
    }

    pub fn find_current_ordinal(&self) -> usize {
        if self.find_matches.is_empty() {
            0
        } else {
            self.find_index + 1
        }
    }

    pub fn find_next(&mut self) {
        if !self.find_open {
            if self.find_query.trim().is_empty() {
                return;
            }
            self.set_find_open(true);
        }
        if self.find_matches.is_empty() {
            return;
        }
        self.find_index = (self.find_index + 1) % self.find_matches.len();
        self.scroll_to_current_match();
    }

    pub fn find_prev(&mut self) {
        if !self.find_open {
            if self.find_query.trim().is_empty() {
                return;
            }
            self.set_find_open(true);
        }
        let len = self.find_matches.len();
        if len == 0 {
            return;
        }
        self.find_index = (self.find_index + len - 1) % len;
        self.scroll_to_current_match();
    }

    /// Match rectangles in `(PAGE_TEX_W, PAGE_TEX_H)` page texture coordinates
    /// (already scroll-adjusted and clamped to the texture) with `is_current`.
    pub fn find_texture_rects(&self) -> Vec<(f32, f32, f32, f32, bool)> {
        if !self.find_open || self.find_matches.is_empty() {
            return Vec::new();
        }
        let scroll_y = self.active_session().scroll_y();
        let tex_w = PAGE_TEX_W as f32;
        let tex_h = PAGE_TEX_H as f32;
        let mut out = Vec::new();
        for (i, m) in self.find_matches.iter().enumerate() {
            let x = m.rect.x;
            let y = m.rect.y - scroll_y;
            let w = m.rect.w;
            let h = m.rect.h;
            if y + h <= 0.0 || y >= tex_h || x + w <= 0.0 || x >= tex_w {
                continue;
            }
            let x0 = x.max(0.0);
            let x1 = (x + w).min(tex_w);
            let y0 = y.max(0.0);
            let y1 = (y + h).min(tex_h);
            if x1 - x0 > 0.5 && y1 - y0 > 0.5 {
                out.push((x0, y0, x1 - x0, y1 - y0, i == self.find_index));
            }
        }
        out
    }

    pub fn zoom_percent(&self) -> u32 {
        (self.active_session().zoom() * 100.0).round() as u32
    }

    pub fn zoom_in(&mut self) -> u32 {
        self.active_session_mut().zoom_in();
        self.refresh_pins();
        self.recompute_find(false);
        self.zoom_percent()
    }

    pub fn zoom_out(&mut self) -> u32 {
        self.active_session_mut().zoom_out();
        self.refresh_pins();
        self.recompute_find(false);
        self.zoom_percent()
    }

    pub fn reset_zoom(&mut self) -> u32 {
        self.active_session_mut().reset_zoom();
        self.refresh_pins();
        self.recompute_find(false);
        self.zoom_percent()
    }

    pub fn link_at_texture(&self, tx: f32, ty: f32) -> Option<String> {
        self.active_session().link_at(tx, ty)
    }

    pub fn activate_pin_at(&mut self, index: usize) -> Result<String, String> {
        let reference = self
            .pins()
            .get(index)
            .map(|entry| entry.reference.clone())
            .ok_or_else(|| "InvalidLocator".to_string())?;
        self.activate_pin(&reference)
    }

    fn switch_active_tab(&mut self, space: usize, new_idx: usize) {
        let cur = self.active_tab[space];
        if new_idx == cur {
            return;
        }
        let old_id = self.tab_ids[space][cur];
        let new_id = self.tab_ids[space][new_idx];
        if let Some(target_session) = self.parked.remove(&(space, new_id)) {
            let old_session = std::mem::replace(&mut self.sessions[space], target_session);
            self.parked.insert((space, old_id), old_session);
            self.active_tab[space] = new_idx;
        }
    }

    fn make_ntp_session(&self, space: usize) -> Result<BrowserSession, String> {
        let mut session = BrowserSession::new(contract::SPACE_IDS[space], PAGE_TEX_W as f32)?;
        session.set_viewport_size(PAGE_TEX_W as f32, PAGE_TEX_H as f32);
        let html = render_ntp_page(self);
        session.load_generated_html("about:newtab", &html)?;
        Ok(session)
    }

    fn open_generated_page(&mut self, url: &str, html: &str, push: bool) -> Result<(), String> {
        let result = if push {
            self.active_session_mut().navigate_generated_html(url, html)
        } else {
            self.active_session_mut().load_generated_html(url, html)
        };
        match result {
            Ok(()) => {
                self.last_error = None;
                self.refresh_pins();
                self.sync_find_for_tab(true);
                let shown = self.active_session().current_url().to_string();
                self.push_log(format!("open -> {shown}"));
                Ok(())
            }
            Err(err) => self.fail("open", err),
        }
    }

    fn sync_dynamic_current(&mut self) {
        let current = self.active_session().current_url().to_string();
        let rendered: Option<(String, String)> = if current == "about:history" {
            Some(("about:history".to_string(), render_history_page(self)))
        } else if current == "about:bookmarks" {
            Some(("about:bookmarks".to_string(), render_bookmarks_page(self)))
        } else if current == "about:newtab" {
            Some(("about:newtab".to_string(), render_ntp_page(self)))
        } else if is_about_search_target(&current) {
            let query = search_query_from_url(&current).unwrap_or_default();
            Some((current.clone(), render_search_page(self, &query)))
        } else {
            None
        };
        if let Some((url, html)) = rendered {
            let _ = self.active_session_mut().load_generated_html(&url, &html);
        }
    }

    fn record_history_visit(&mut self) {
        let url = self.active_session().current_url().to_string();
        if !should_record_in_history(&url) {
            return;
        }
        let title = self.active_session().title().to_string();
        let visit_seq = self.next_visit_seq;
        self.next_visit_seq = self.next_visit_seq.saturating_add(1);
        if let Some(pos) = self.history.iter().position(|entry| entry.url == url) {
            self.history.remove(pos);
        }
        self.history.insert(
            0,
            HistoryEntry {
                url,
                title,
                space_index: self.active,
                visit_seq,
            },
        );
        self.history.truncate(MAX_HISTORY_ENTRIES);
    }

    fn recompute_find(&mut self, reset_index: bool) {
        if !self.find_open {
            self.find_matches.clear();
            self.find_index = 0;
            return;
        }
        self.find_matches = self.active_session().find_in_page(&self.find_query);
        if reset_index || self.find_index >= self.find_matches.len() {
            self.find_index = 0;
        }
    }

    /// Tab/space-switch entry point for find recomputation. Kept as a named
    /// alias of [`Self::recompute_find`] so navigation call sites read by intent
    /// while sharing a single implementation.
    fn sync_find_for_tab(&mut self, reset_index: bool) {
        self.recompute_find(reset_index);
    }

    fn scroll_to_current_match(&mut self) {
        if let Some(m) = self.find_matches.get(self.find_index) {
            let target = (m.rect.y - (PAGE_TEX_H as f32 * 0.35)).max(0.0);
            self.active_session_mut().scroll_to_y(target);
        }
    }
}

const REMOVE_BOOKMARK_PREFIX: &str = "about:remove-bookmark/";

fn parse_remove_bookmark_index(url: &str) -> Result<usize, String> {
    let lower = url.to_ascii_lowercase();
    let suffix = lower
        .strip_prefix(REMOVE_BOOKMARK_PREFIX)
        .ok_or_else(|| "invalid_bookmark_index".to_string())?;
    if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid_bookmark_index".to_string());
    }
    suffix
        .parse::<usize>()
        .map_err(|_| "invalid_bookmark_index".to_string())
}

fn is_about_search_target(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("about:") else {
        return false;
    };
    rest == "search" || rest.starts_with("search?") || rest.starts_with("search#")
}

fn has_drive_colon_prefix(input: &str) -> bool {
    let bytes = input.as_bytes();
    bytes.len() >= 2 && bytes[1] == b':'
}

/// Shared local-path check for rooted (`/`, `\`) or existing file paths; callers
/// combine this with their own drive-colon policy to keep distinct semantics.
fn is_rooted_or_existing_local_path(input: &str) -> bool {
    input.starts_with('/') || input.starts_with('\\') || Path::new(input).is_file()
}

fn canonical_bookmark_url(url: &str) -> String {
    Url::parse(url)
        .map(|u| u.to_url_string())
        .unwrap_or_else(|_| url.to_string())
}

fn is_dynamic_chrome_target(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "about:history" | "about:bookmarks" | "about:newtab" | "about:clear-history"
    ) || is_about_search_target(&lower)
        || lower.starts_with(REMOVE_BOOKMARK_PREFIX)
}

fn should_record_in_history(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    !matches!(
        lower.as_str(),
        "about:blank"
            | "about:history"
            | "about:bookmarks"
            | "about:newtab"
            | "about:clear-history"
    ) && !lower.starts_with(REMOVE_BOOKMARK_PREFIX)
        && !is_about_search_target(&lower)
}

fn text_matches(text: &str, query_lower: &str) -> bool {
    text.to_lowercase().contains(query_lower)
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn percent_encode_segment(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::new();
    for &b in text.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

fn percent_decode_segment(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let hex_val = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn search_url_for_query(query: &str) -> String {
    format!("about:search?q={}", percent_encode_segment(query.trim()))
}

fn search_query_from_url(url_text: &str) -> Option<String> {
    let url = Url::parse(url_text).ok()?;
    let query = url.query?;
    for pair in query.split('&') {
        if let Some(value) = pair.strip_prefix("q=") {
            return Some(percent_decode_segment(value));
        }
    }
    None
}

fn page_shell(title: &str, body: &str) -> String {
    format!(
        "<html><head><title>{}</title><style>\
body {{ background-color: #F7F8FC; color: #151922; font-size: 15px; margin: 8px; }}\
.banner {{ background-color: #FFD428; border: 3px solid #141414; padding: 10px 14px 10px 14px; margin: 8px 0px 10px 0px; }}\
.card {{ background-color: #FFFFFF; border: 2px solid #23272F; padding: 8px 12px 8px 12px; margin: 8px 0px 8px 0px; }}\
.note {{ color: #7A1C1C; font-size: 13px; }}\
a {{ color: #0048CC; text-decoration: underline; }}\
</style></head><body>{body}</body></html>",
        escape_html(title)
    )
}

fn render_history_page(ws: &BrowserWorkspace) -> String {
    let mut body = String::from(
        "<div class=\"banner\"><h1>History — XINGTIAN Browser</h1>\
<p><a href=\"about:clear-history\">Clear history</a> | <a href=\"about:home\">Home</a> | \
<a href=\"about:bookmarks\">Bookmarks</a></p></div>",
    );
    if ws.history().is_empty() {
        body.push_str("<div class=\"card\"><p>No local browsing history entries yet.</p></div>");
    }
    for entry in ws.history() {
        body.push_str(&format!(
            "<div class=\"card\"><p><a href=\"{}\">{}</a></p><p>{} | space {} | visit #{}</p></div>",
            escape_html(&entry.url),
            escape_html(if entry.title.trim().is_empty() {
                &entry.url
            } else {
                &entry.title
            }),
            escape_html(&entry.url),
            entry.space_index,
            entry.visit_seq
        ));
    }
    page_shell("History — XINGTIAN Browser", &body)
}

fn render_bookmarks_page(ws: &BrowserWorkspace) -> String {
    let mut body = String::from(
        "<div class=\"banner\"><h1>Bookmarks — XINGTIAN Browser</h1>\
<p><a href=\"about:home\">Home</a> | <a href=\"about:history\">History</a></p></div>",
    );
    if ws.bookmarks().is_empty() {
        body.push_str("<div class=\"card\"><p>No bookmarks saved yet.</p></div>");
    }
    for (i, b) in ws.bookmarks().iter().enumerate() {
        body.push_str(&format!(
            "<div class=\"card\"><p><a href=\"{url}\">{title}</a> — <a href=\"{prefix}{i}\">Remove</a></p><p>{url_text}</p></div>",
            url = escape_html(&b.url),
            title = escape_html(&b.title),
            prefix = REMOVE_BOOKMARK_PREFIX,
            i = i,
            url_text = escape_html(&b.url),
        ));
    }
    page_shell("Bookmarks — XINGTIAN Browser", &body)
}

fn render_ntp_page(ws: &BrowserWorkspace) -> String {
    let mut tiles = String::new();
    for b in ws.bookmarks() {
        tiles.push_str(&format!(
            "<p class=\"card\"><a href=\"{}\">{}</a><br>{}</p>",
            escape_html(&b.url),
            escape_html(&b.title),
            escape_html(&b.url)
        ));
    }
    if ws.bookmarks().is_empty() {
        tiles.push_str("<p class=\"card\">Bookmark pages to pin tiles here.</p>");
    }
    let body = format!(
        "<div class=\"banner\"><h1>New Tab</h1>\
<p><a href=\"about:history\">History</a> | <a href=\"about:bookmarks\">Bookmarks</a> | \
<a href=\"about:home\">Home</a> | <a href=\"about:guide\">Guide</a></p></div>\
<h2>Bookmarks</h2>{tiles}\
<p class=\"note\">Policy honesty: LoopbackOnly HTTP egress by default; public internet is blocked; \
HTTPS/TLS is unsupported and refused without downgrade; no JavaScript is executed.</p>"
    );
    page_shell("New Tab", &body)
}

fn render_search_page(ws: &BrowserWorkspace, query: &str) -> String {
    let q = query.trim();
    let ql = q.to_lowercase();
    let mut sections: Vec<(&str, Vec<(String, String)>)> = Vec::new();

    let history_items: Vec<(String, String)> = ws
        .history()
        .iter()
        .filter(|h| text_matches(&h.title, &ql) || text_matches(&h.url, &ql))
        .map(|h| {
            (
                if h.title.trim().is_empty() {
                    h.url.clone()
                } else {
                    h.title.clone()
                },
                h.url.clone(),
            )
        })
        .collect();
    sections.push(("History", history_items));

    let bookmark_items: Vec<(String, String)> = ws
        .bookmarks()
        .iter()
        .filter(|b| text_matches(&b.title, &ql) || text_matches(&b.url, &ql))
        .map(|b| (b.title.clone(), b.url.clone()))
        .collect();
    sections.push(("Bookmarks", bookmark_items));

    let mut tab_items = Vec::new();
    for s in 0..ws.space_count() {
        for tab in ws.tabs_info(s) {
            if text_matches(&tab.title, &ql) || text_matches(&tab.url, &ql) {
                tab_items.push((
                    format!("[{}] {}", contract::SPACE_IDS[s], tab.title),
                    tab.url,
                ));
            }
        }
    }
    sections.push(("Open tabs", tab_items));

    let mut link_items = Vec::new();
    for region in &ws.active_session().layout().interactives {
        if region.kind != InteractiveKind::Link {
            continue;
        }
        let Some(raw) = region.href.as_deref() else {
            continue;
        };
        if let Ok(resolved) = ws.active_session().url().resolve(raw) {
            let url = resolved.to_url_string();
            let title = if region.label.trim().is_empty() {
                url.clone()
            } else {
                region.label.clone()
            };
            if text_matches(&title, &ql) || text_matches(&url, &ql) {
                link_items.push((title, url));
            }
        }
    }
    sections.push(("Links on current page", link_items));

    let mut body = format!(
        "<div class=\"banner\"><h1>Local search: {}</h1>\
<p><a href=\"about:history\">History</a> | <a href=\"about:bookmarks\">Bookmarks</a> | \
<a href=\"about:home\">Home</a></p></div>\
<p class=\"note\">Public web search is unavailable under the default LoopbackOnly policy and \
HTTPS/TLS is unsupported. Results below come only from local browsing history, bookmarks, open tabs \
and links on the current page.</p>",
        escape_html(q)
    );
    let mut seen: HashSet<String> = HashSet::new();
    let mut rendered_links = 0usize;
    for (label, items) in sections {
        if items.is_empty() || rendered_links >= 40 {
            continue;
        }
        let mut section_html = String::new();
        for (title, url) in items {
            if rendered_links >= 40 {
                break;
            }
            if seen.insert(url.clone()) {
                section_html.push_str(&format!(
                    "<p><a href=\"{}\">{}</a><br>{}</p>",
                    escape_html(&url),
                    escape_html(&title),
                    escape_html(&url)
                ));
                rendered_links += 1;
            }
        }
        if !section_html.is_empty() {
            body.push_str(&format!(
                "<div class=\"card\"><h2>{label}</h2>{section_html}</div>"
            ));
        }
    }
    if rendered_links == 0 {
        body.push_str("<div class=\"card\"><p>No matching local results found.</p></div>");
    }
    page_shell(&format!("Search: {q}"), &body)
}

pub fn local_path_to_file_url(path: &str) -> String {
    let raw = Path::new(path);
    let absolute: PathBuf = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(raw)
    };
    let mut normalized = absolute.to_string_lossy().replace('\\', "/");
    // Windows drive path may arrive as `/D:/...`; strip leading slash before drive letter.
    let drive_at_root = {
        let bytes = normalized.as_bytes();
        bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':'
    };
    if drive_at_root {
        normalized.remove(0);
    }
    let prefix = if normalized.starts_with('/') {
        "file://"
    } else {
        "file:///"
    };
    format!("{prefix}{}", percent_encode_path(&normalized))
}

fn percent_encode_path(path: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(path.len());
    for byte in path.as_bytes() {
        let b = *byte;
        if b == b'%' || b == b' ' || b == b'#' || b == b'?' || !(0x21..=0x7e).contains(&b) {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        } else {
            out.push(b as char);
        }
    }
    out
}

#[cfg(test)]
mod unit_workspace {
    use super::*;

    #[test]
    fn unit_workspace_file_url_percent_encodes_spaces_percent_and_cjk() {
        let url = local_path_to_file_url("tests/fixtures/browser_site/index page%.html");
        assert!(url.starts_with("file:///"));
        assert!(url.contains("%20"));
        assert!(url.contains("%25"));
        assert!(!url.contains(' '));
        let cjk = local_path_to_file_url("tests/中文 目录/页面.html");
        assert!(!cjk.contains(' ') && !cjk.contains('中'));
        assert!(cjk.contains("%E4%B8%AD"));
    }
}
