//! P13 原生浏览器 3D 工作区：4 个相互隔离的真实 `aiweb_core::browser::BrowserSession`。
//!
//! 本模块只做会话管理、实时 DOM 快照 `@N` 引用同步、代际校验与交接状态透传；
//! 从不自动 handoff 或推进 epoch。诚实边界：纯 std HTML/CSS 子集、回环 HTTP、
//! 本地 file 与内置 about 页面，无 JS、无 TLS/HTTPS，非完整浏览器兼容或安全验收。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use aiweb_core::browser::{BrowserSession, PageSnapshotInfo, SnapshotRefEntry};

use super::contract;

pub const PAGE_TEX_W: usize = 640;
pub const PAGE_TEX_H: usize = 480;
pub const MAX_LOG_LINES: usize = 64;

pub struct BrowserWorkspace {
    sessions: Vec<BrowserSession>,
    active: usize,
    pins: Vec<SnapshotRefEntry>,
    pins_generation: u64,
    scope: String,
    last_error: Option<String>,
    log: VecDeque<String>,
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
        let target = if lower.contains("://") || lower.starts_with("about:") {
            trimmed.to_string()
        } else {
            let bytes = trimmed.as_bytes();
            let drive_like = bytes.len() >= 2 && bytes[1] == b':';
            if trimmed.starts_with('/')
                || trimmed.starts_with('\\')
                || drive_like
                || Path::new(trimmed).is_file()
            {
                local_path_to_file_url(trimmed)
            } else {
                trimmed.to_string()
            }
        };
        match self.active_session_mut().navigate(&target) {
            Ok(()) => {
                self.last_error = None;
                let url = self.active_session().current_url().to_string();
                self.push_log(format!("open -> {url}"));
                let scope = self.scope.clone();
                if let Err(err) = self.take_snapshot(&scope) {
                    self.last_error = Some(err);
                }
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
                self.refresh_pins();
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
                self.refresh_pins();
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
                self.refresh_pins();
                Ok(())
            }
            Err(err) => self.fail::<()>("reload", err),
        }
    }

    pub fn go_home(&mut self) -> Result<(), String> {
        self.open_target("about:home")
    }

    pub fn viewport_click(&mut self, vx: f32, vy: f32) -> Result<bool, String> {
        match self.active_session_mut().activate_at(vx, vy) {
            Ok(navigated) => {
                if navigated {
                    self.last_error = None;
                    let url = self.active_session().current_url().to_string();
                    self.push_log(format!("click navigate -> {url}"));
                    self.refresh_pins();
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
        match self.active_session_mut().activate_ref(&entry.reference) {
            Ok(result) => {
                self.last_error = None;
                self.push_log(format!("pin {reference} -> {result}"));
                self.refresh_pins();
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
