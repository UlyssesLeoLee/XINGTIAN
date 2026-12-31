//! Pure keyboard, wheel, hit-test and scheme view-model rules shared by `browser_window`.
//!
//! Extracted without behavior changes so window/platform code and tests share
//! one pure implementation independent of the Win32 message loop.

use crate::browser_window::{FIND_EDIT_CONTROL_ID, VK_DOWN, VK_LEFT, VK_RIGHT, VK_UP};
use crate::toon_chrome::OmniboxSchemeHint;

/// EDIT 通知码 `EN_CHANGE`（跨平台纯逻辑与 Win32 `WM_COMMAND` 共用）。
pub const EN_CHANGE_MSG: u32 = 0x0300;

const HTLEFT: isize = 10;
const HTRIGHT: isize = 11;
const HTTOP: isize = 12;
const HTTOPLEFT: isize = 13;
const HTTOPRIGHT: isize = 14;
const HTBOTTOM: isize = 15;
const HTBOTTOMLEFT: isize = 16;
const HTBOTTOMRIGHT: isize = 17;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscLayer {
    ContextMenu,
    MainMenu,
    Suggestions,
    Find,
    Fullscreen,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EscLayerState {
    pub context_menu: bool,
    pub main_menu: bool,
    pub suggestions_or_omnibox: bool,
    pub find_open: bool,
    pub fullscreen: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusKind {
    MainWindow,
    Omnibox,
    FindEdit,
}

pub fn top_esc_layer(s: EscLayerState) -> EscLayer {
    if s.context_menu {
        EscLayer::ContextMenu
    } else if s.main_menu {
        EscLayer::MainMenu
    } else if s.suggestions_or_omnibox {
        EscLayer::Suggestions
    } else if s.find_open {
        EscLayer::Find
    } else if s.fullscreen {
        EscLayer::Fullscreen
    } else {
        EscLayer::None
    }
}

/// 在 `enabled` 标志序列中按方向循环移动，跳过分隔符/禁用项；全禁用时返回 `None`。
pub fn step_enabled_index(
    enabled: &[bool],
    current: Option<usize>,
    forward: bool,
) -> Option<usize> {
    if !enabled.iter().any(|&e| e) {
        return None;
    }
    let len = enabled.len();
    let mut idx = match current {
        Some(c) if c < len => c,
        _ if forward => len - 1,
        _ => 0,
    };
    for _ in 0..len {
        idx = if forward {
            (idx + 1) % len
        } else {
            (idx + len - 1) % len
        };
        if enabled[idx] {
            return Some(idx);
        }
    }
    None
}

/// 查找 EDIT 的 `EN_CHANGE` 通知（含右键剪切/粘贴/撤销）同步到查找模型；程序写文本时跳过。
pub fn is_find_edit_change(control_id: u16, notify_code: u16, syncing: bool) -> bool {
    !syncing && control_id == FIND_EDIT_CONTROL_ID && u32::from(notify_code) == EN_CHANGE_MSG
}

/// 裸方向键在 EDIT 焦点下是否交还原生 EDIT（移动光标/选区或 EDIT 默认行为），
/// 而不旋转 3D 相机或滚动底层网页。
/// - Shift 修饰不影响 Left/Right 交还（Shift+Left/Right 原生选中文本）。
/// - `ctrl`/`alt` 组合键（如 Ctrl+Left 词跳转、Alt+Left/Right 前进后退）不在此拦截。
/// - `menu_open` 为 true 时菜单导航优先，不交还。
/// - `key_handles_suggestion` 为 true 表示 Omnibox 可见建议已接管该 Up/Down，不交还。
pub fn arrow_key_returns_to_edit(
    focus_is_edit: bool,
    key: usize,
    ctrl: bool,
    alt: bool,
    menu_open: bool,
    key_handles_suggestion: bool,
) -> bool {
    if !focus_is_edit || ctrl || alt || menu_open {
        return false;
    }
    if key == VK_LEFT || key == VK_RIGHT {
        return true;
    }
    if key == VK_UP || key == VK_DOWN {
        return !key_handles_suggestion;
    }
    false
}

/// 提取 `WM_MOUSEWHEEL` `wparam` 高字的有符号滚轮增量（与 `GET_WHEEL_DELTA_WPARAM` 一致）。
pub fn wheel_delta_from_wparam(wparam: usize) -> i32 {
    i32::from((wparam >> 16) as u16 as i16)
}

/// 无边框窗口边缘缩放命中码：最大化（`zoomed`）或全屏（`fullscreen`）时不返回缩放边。
pub fn resize_border_hit_code(
    cx: i32,
    cy: i32,
    w: i32,
    h: i32,
    border: i32,
    zoomed: bool,
    fullscreen: bool,
) -> Option<isize> {
    if zoomed || fullscreen || w <= 0 || h <= 0 || border <= 0 {
        return None;
    }
    let (l, r, t, b) = (cx < border, cx >= w - border, cy < border, cy >= h - border);
    if t && l {
        Some(HTTOPLEFT)
    } else if t && r {
        Some(HTTOPRIGHT)
    } else if b && l {
        Some(HTBOTTOMLEFT)
    } else if b && r {
        Some(HTBOTTOMRIGHT)
    } else if l {
        Some(HTLEFT)
    } else if r {
        Some(HTRIGHT)
    } else if t {
        Some(HTTOP)
    } else if b {
        Some(HTBOTTOM)
    } else {
        None
    }
}

/// 由 URL/输入文本推断 Omnibox 协议徽标（绝不把 HTTPS 标成安全锁，HTTPS 由 `toon_chrome` 红色徽标拒绝显示）。
pub fn scheme_hint_for(text: &str) -> OmniboxSchemeHint {
    let lower = text.trim().to_ascii_lowercase();
    if lower.starts_with("about:search") {
        OmniboxSchemeHint::Search
    } else if lower.starts_with("https://") {
        OmniboxSchemeHint::Https
    } else if lower.starts_with("http://") {
        OmniboxSchemeHint::Http
    } else if lower.starts_with("file:") {
        OmniboxSchemeHint::File
    } else if lower.starts_with("about:") {
        OmniboxSchemeHint::About
    } else {
        OmniboxSchemeHint::Unknown
    }
}
