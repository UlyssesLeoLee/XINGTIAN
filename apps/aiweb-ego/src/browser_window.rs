//! 原生内核浏览器的统一美式卡通 Win32 桌面窗口与跨平台菜单/点击分发逻辑。
//!
//! 窗口标题栏、标签栏、工具栏、书签栏、查找栏、右键菜单、主菜单、Omnibox 建议
//! 下拉、悬停链接气泡、Toast 与日志抽屉全部由 `toon_chrome` 卡通渲染；原生
//! 子 HWND 仅剩两个无边框 `EDIT`（Omnibox 与页内查找），没有原生灰按钮、列表框
//! 或原生灰标题栏。键盘快捷键与鼠标交互对接 `BrowserWorkspace`。
//!
//! 诚实边界：`BROWSER_BANNER` 明示本窗口驱动的是纯 Rust HTML/CSS 子集内核，
//! 仅支持回环 HTTP、本地 `file://` 与内置 `about:`；无 JavaScript、无 TLS/HTTPS，
//! 不绘制锁形图标，不宣称 Chromium 兼容或功能对等、OS 沙箱或安全验收。
//! 非 Windows 平台 `run` 返回 `PLATFORM_UNSUPPORTED`（主程序映射为退出码 3）。

use super::scene3d::{DockAction, SceneClickTarget, SceneOverlay};
use super::toon_chrome::{ChromeAction, ContextCommand, MenuItem};
use super::workspace::{BrowserWorkspace, PAGE_TEX_H, PAGE_TEX_W};

/// 跨平台虚拟键码（与 Win32 VK_* 一致），供纯逻辑与 `platform` 共用。
pub const VK_LEFT: usize = 0x25;
pub const VK_UP: usize = 0x26;
pub const VK_RIGHT: usize = 0x27;
pub const VK_DOWN: usize = 0x28;
pub const VK_RETURN: usize = 0x0D;

/// EDIT 通知码 `EN_CHANGE`（跨平台纯逻辑与 Win32 `WM_COMMAND` 共用）。
const EN_CHANGE_MSG: u32 = 0x0300;

const HTLEFT: isize = 10;
const HTRIGHT: isize = 11;
const HTTOP: isize = 12;
const HTTOPLEFT: isize = 13;
const HTTOPRIGHT: isize = 14;
const HTBOTTOM: isize = 15;
const HTBOTTOMLEFT: isize = 16;
const HTBOTTOMRIGHT: isize = 17;

pub const BROWSER_WINDOW_TITLE: &str =
    "XINGTIAN Native Core Browser | Cartoon True 3D (aiweb-core)";
pub const BROWSER_BANNER: &str = "XINGTIAN NATIVE RUST BROWSER | HTML/CSS-subset (loopback/file/about) | NO JS | NO TLS/HTTPS | Cartoon True 3D | NOT full browser compat / sandbox / security acceptance";

/// 将一次 3D 场景命中分发到真实工作区/会话动作；窗口鼠标处理与纯逻辑测试共用。
pub fn dispatch_scene_click(
    workspace: &mut BrowserWorkspace,
    overlay: &SceneOverlay,
    target: SceneClickTarget,
) {
    match target {
        SceneClickTarget::Pin(i) => {
            if let Some((reference, _)) = overlay.pin_badges.get(i) {
                let _ = workspace.activate_pin(reference);
            }
        }
        SceneClickTarget::Dock(action) => match action {
            DockAction::Back => {
                let _ = workspace.go_back();
            }
            DockAction::Forward => {
                let _ = workspace.go_forward();
            }
            DockAction::Reload => {
                let _ = workspace.reload();
            }
            DockAction::Home => {
                let _ = workspace.go_home();
            }
        },
        SceneClickTarget::Space(idx) => {
            workspace.select_space(idx);
        }
        SceneClickTarget::PageUv(u, v) => {
            let px = u * PAGE_TEX_W as f32;
            let py = v * PAGE_TEX_H as f32;
            let _ = workspace.viewport_click(px, py);
        }
    }
}

pub fn local_demo_url() -> String {
    super::workspace::local_path_to_file_url(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/browser_site/index.html"
    ))
}

/// 执行当前页收藏切换并返回诚实的反馈文案。
///
/// `toggle_bookmark_current` 在“移除已收藏”和“添加失败（如书签达到上限）”时都返回
/// `false`，直接据此弹 `Bookmark removed` 会在书签满员时谎报已删除。这里以操作前后的
/// 真实收藏状态判定三种结果，纯逻辑可在无窗口环境测试。
pub fn bookmark_toggle_feedback(workspace: &mut BrowserWorkspace) -> &'static str {
    let was_bookmarked = workspace.is_bookmarked_current();
    workspace.toggle_bookmark_current();
    if was_bookmarked {
        "Bookmark removed"
    } else if workspace.is_bookmarked_current() {
        "Bookmark added"
    } else {
        "Bookmark not added (limit reached)"
    }
}

// ---------------------------------------------------------------------------
// 跨平台主菜单：单一有序表驱动构建与执行，索引绝不漂移。
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuCommand {
    NewTab,
    CloseTab,
    History,
    Bookmarks,
    ToggleBookmarksBar,
    FindInPage,
    ZoomIn,
    ZoomOut,
    ResetZoom,
    HandOff,
    TakeOver,
    Release,
    LocalDemo,
}

/// 唯一菜单顺序表：`None` 为分隔符，`Some(cmd)` 为可点击项（共 17 行，远小于 19 行上限）。
const MAIN_MENU_ORDER: &[Option<MenuCommand>] = &[
    Some(MenuCommand::NewTab),
    Some(MenuCommand::CloseTab),
    None,
    Some(MenuCommand::History),
    Some(MenuCommand::Bookmarks),
    Some(MenuCommand::ToggleBookmarksBar),
    Some(MenuCommand::FindInPage),
    None,
    Some(MenuCommand::ZoomIn),
    Some(MenuCommand::ZoomOut),
    Some(MenuCommand::ResetZoom),
    None,
    Some(MenuCommand::HandOff),
    Some(MenuCommand::TakeOver),
    Some(MenuCommand::Release),
    None,
    Some(MenuCommand::LocalDemo),
];

fn main_menu_entry(
    cmd: MenuCommand,
    ws: &BrowserWorkspace,
    bookmarks_bar_visible: bool,
) -> MenuItem {
    match cmd {
        MenuCommand::NewTab => MenuItem::new("New Tab", "Ctrl+T", true),
        MenuCommand::CloseTab => MenuItem::new("Close Tab", "Ctrl+W", true),
        MenuCommand::History => MenuItem::new("History", "Ctrl+H", true),
        MenuCommand::Bookmarks => MenuItem::new("Bookmarks", "Ctrl+Shift+O", true),
        MenuCommand::ToggleBookmarksBar => MenuItem::new(
            if bookmarks_bar_visible {
                "Hide Bookmarks Bar"
            } else {
                "Show Bookmarks Bar"
            },
            "Ctrl+Shift+B",
            true,
        ),
        MenuCommand::FindInPage => MenuItem::new("Find in Page", "Ctrl+F", true),
        MenuCommand::ZoomIn => MenuItem::new("Zoom In", "Ctrl++", true),
        MenuCommand::ZoomOut => MenuItem::new("Zoom Out", "Ctrl+-", true),
        MenuCommand::ResetZoom => MenuItem::new("Reset Zoom", "Ctrl+0", ws.zoom_percent() != 100),
        MenuCommand::HandOff => MenuItem::new("Hand off to User", "", !ws.owner_is_user()),
        MenuCommand::TakeOver => MenuItem::new("Take over (User)", "", true),
        MenuCommand::Release => MenuItem::new("Release to Agent", "", ws.owner_is_user()),
        MenuCommand::LocalDemo => MenuItem::new("Local Demo", "", true),
    }
}

/// 构建主菜单行（与 `run_main_menu_index` 共享 `MAIN_MENU_ORDER`）。
pub fn build_main_menu_items(ws: &BrowserWorkspace, bookmarks_bar_visible: bool) -> Vec<MenuItem> {
    MAIN_MENU_ORDER
        .iter()
        .map(|slot| match slot {
            None => MenuItem::separator(),
            Some(cmd) => main_menu_entry(*cmd, ws, bookmarks_bar_visible),
        })
        .collect()
}

/// 执行指定主菜单索引：越界、分隔符或当前禁用项一律返回 `false` 且不执行任何动作；
/// 其余合法项执行对应工作区动作并返回 `true`（书签栏开关同时翻转 `bookmarks_bar_visible`）。
pub fn run_main_menu_index(
    ws: &mut BrowserWorkspace,
    index: usize,
    bookmarks_bar_visible: &mut bool,
) -> bool {
    let Some(Some(cmd)) = MAIN_MENU_ORDER.get(index).copied() else {
        return false;
    };
    // 先检查 enabled，禁用项绝不执行。
    if !main_menu_entry(cmd, ws, *bookmarks_bar_visible).enabled {
        return false;
    }
    match cmd {
        MenuCommand::NewTab => {
            let _ = ws.new_tab(None);
        }
        MenuCommand::CloseTab => {
            let i = ws.active_tab_index();
            ws.close_tab(i);
        }
        MenuCommand::History => {
            let _ = ws.open_in_new_tab("about:history", false);
        }
        MenuCommand::Bookmarks => {
            let _ = ws.open_in_new_tab("about:bookmarks", false);
        }
        MenuCommand::ToggleBookmarksBar => {
            *bookmarks_bar_visible = !*bookmarks_bar_visible;
        }
        MenuCommand::FindInPage => ws.set_find_open(true),
        MenuCommand::ZoomIn => {
            ws.zoom_in();
        }
        MenuCommand::ZoomOut => {
            ws.zoom_out();
        }
        MenuCommand::ResetZoom => {
            ws.reset_zoom();
        }
        MenuCommand::HandOff => {
            let _ = ws.hand_off("main menu handoff");
        }
        MenuCommand::TakeOver => {
            let _ = ws.user_takeover();
        }
        MenuCommand::Release => {
            let _ = ws.user_release();
        }
        MenuCommand::LocalDemo => {
            let url = local_demo_url();
            let _ = ws.open_target(&url);
        }
    }
    true
}

// ---------------------------------------------------------------------------
// 跨平台右键菜单：纯数据构建与命令分发（剪贴板由 Win32 宿主接管）。
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextTarget {
    pub link_url: Option<String>,
    pub link_label: Option<String>,
    pub bookmark_index: Option<usize>,
    pub next_space_index: usize,
}

/// 按上下文目标构建右键菜单 `(命令, 显示项)`；分隔符项 `label == "-"` 且 `enabled == false`。
pub fn build_context_menu_items(
    ws: &BrowserWorkspace,
    ctx: &ContextTarget,
) -> Vec<(ContextCommand, MenuItem)> {
    if ctx.bookmark_index.is_some() {
        return vec![(
            ContextCommand::RemoveBookmark,
            MenuItem::new("Remove Bookmark", "", true),
        )];
    }
    if ctx.link_url.is_some() {
        return vec![
            (
                ContextCommand::OpenLinkInNewTab,
                MenuItem::new("Open Link in New Tab", "", true),
            ),
            (
                ContextCommand::OpenLinkInNewSpace,
                MenuItem::new("Open Link in New Space", "", true),
            ),
            (
                ContextCommand::CopyLinkUrl,
                MenuItem::new("Copy Link URL", "", true),
            ),
            (
                ContextCommand::BookmarkLink,
                MenuItem::new("Bookmark Link", "", true),
            ),
            // 分隔符仅占位一个本组未出现的命令；`toon_chrome` 对 `label == "-"` 不生成热区。
            (ContextCommand::BookmarkPage, MenuItem::separator()),
            (
                ContextCommand::GoBack,
                MenuItem::new("Back", "Alt+Left", ws.active_session().can_go_back()),
            ),
            (
                ContextCommand::GoForward,
                MenuItem::new("Forward", "Alt+Right", ws.active_session().can_go_forward()),
            ),
            (
                ContextCommand::Reload,
                MenuItem::new("Reload", "Ctrl+R", true),
            ),
        ];
    }
    vec![
        (
            ContextCommand::GoBack,
            MenuItem::new("Back", "Alt+Left", ws.active_session().can_go_back()),
        ),
        (
            ContextCommand::GoForward,
            MenuItem::new("Forward", "Alt+Right", ws.active_session().can_go_forward()),
        ),
        (
            ContextCommand::Reload,
            MenuItem::new("Reload", "Ctrl+R", true),
        ),
        // 分隔符占位命令同样在本组唯一，确保每组 `ContextCommand` 不重复。
        (ContextCommand::RemoveBookmark, MenuItem::separator()),
        (
            ContextCommand::BookmarkPage,
            MenuItem::new("Bookmark Page", "Ctrl+D", true),
        ),
        (
            ContextCommand::FindInPage,
            MenuItem::new("Find in Page", "Ctrl+F", true),
        ),
        (
            ContextCommand::ResetZoom,
            MenuItem::new("Reset Zoom", "Ctrl+0", ws.zoom_percent() != 100),
        ),
    ]
}

/// 执行右键菜单命令并返回是否执行成功；`CopyLinkUrl` 把链接写入 `copied_link_out`，
/// 由 Win32 层写入系统剪贴板并弹出 Toast。`ResetZoom` 无条件重置缩放并返回 `true`。
pub fn dispatch_context_command(
    ws: &mut BrowserWorkspace,
    cmd: ContextCommand,
    ctx: &ContextTarget,
    copied_link_out: &mut Option<String>,
) -> bool {
    match cmd {
        ContextCommand::OpenLinkInNewTab => ctx
            .link_url
            .as_deref()
            .map(|url| ws.open_in_new_tab(url, false).is_ok())
            .unwrap_or(false),
        ContextCommand::OpenLinkInNewSpace => ctx
            .link_url
            .as_deref()
            .map(|url| ws.open_in_space_new_tab(ctx.next_space_index, url).is_ok())
            .unwrap_or(false),
        ContextCommand::CopyLinkUrl => {
            if let Some(url) = &ctx.link_url {
                *copied_link_out = Some(url.clone());
                true
            } else {
                false
            }
        }
        ContextCommand::BookmarkLink => ctx
            .link_url
            .as_deref()
            .map(|url| ws.add_bookmark(url, ctx.link_label.as_deref().unwrap_or(url)))
            .unwrap_or(false),
        ContextCommand::GoBack => ws.go_back().unwrap_or(false),
        ContextCommand::GoForward => ws.go_forward().unwrap_or(false),
        ContextCommand::Reload => ws.reload().is_ok(),
        ContextCommand::BookmarkPage => {
            let _ = ws.toggle_bookmark_current();
            true
        }
        ContextCommand::FindInPage => {
            ws.set_find_open(true);
            true
        }
        ContextCommand::ResetZoom => {
            ws.reset_zoom();
            true
        }
        ContextCommand::RemoveBookmark => ctx
            .bookmark_index
            .map(|i| ws.remove_bookmark(i))
            .unwrap_or(false),
    }
}

// ---------------------------------------------------------------------------
// 跨平台键盘/浮层状态机纯逻辑（主窗口、Omnibox EDIT 与查找 EDIT 共享同一顺序）。
// ---------------------------------------------------------------------------

/// Omnibox 下拉在屏幕上最多渲染的建议行数（键盘环绕选择不得越出可见行）。
pub const OMNIBOX_VISIBLE_SUGGESTIONS: usize = 7;
/// 查找框原生 EDIT 子窗口 ID。
pub const FIND_EDIT_CONTROL_ID: u16 = 4102;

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

/// 外部 SEC/对抗测试与红绿门禁契约固定签名与实现，禁止删除或改签名。
pub fn esc_layer_for_focus(_kind: FocusKind, s: EscLayerState) -> EscLayer {
    // 无论键盘焦点在主窗口、Omnibox EDIT 还是查找 EDIT，Esc 都关闭同一最上层浮层。
    top_esc_layer(s)
}

/// 键盘上下移动 Omnibox 建议选中项（环绕），仅允许落在可见行内。
pub fn step_suggestion_selection(
    current: Option<usize>,
    total: usize,
    forward: bool,
) -> Option<usize> {
    let n = total.min(OMNIBOX_VISIBLE_SUGGESTIONS);
    if n == 0 {
        return None;
    }
    Some(match current {
        None if forward => 0,
        None => n - 1,
        Some(i) if i >= n => {
            if forward {
                0
            } else {
                n - 1
            }
        }
        Some(i) if forward => (i + 1) % n,
        Some(i) => (i + n - 1) % n,
    })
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

/// 中键关闭标签的目标索引：菜单打开时绝不穿透关闭底层标签。
pub fn middle_click_close_tab_target(
    menu_open: bool,
    action: Option<&ChromeAction>,
) -> Option<usize> {
    if menu_open {
        None
    } else {
        match action {
            Some(ChromeAction::SelectTab(i)) | Some(ChromeAction::CloseTab(i)) => Some(*i),
            _ => None,
        }
    }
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
pub fn scheme_hint_for(text: &str) -> super::toon_chrome::OmniboxSchemeHint {
    let lower = text.trim().to_ascii_lowercase();
    if lower.starts_with("about:search") {
        super::toon_chrome::OmniboxSchemeHint::Search
    } else if lower.starts_with("https://") {
        super::toon_chrome::OmniboxSchemeHint::Https
    } else if lower.starts_with("http://") {
        super::toon_chrome::OmniboxSchemeHint::Http
    } else if lower.starts_with("file:") {
        super::toon_chrome::OmniboxSchemeHint::File
    } else if lower.starts_with("about:") {
        super::toon_chrome::OmniboxSchemeHint::About
    } else {
        super::toon_chrome::OmniboxSchemeHint::Unknown
    }
}

#[cfg(not(windows))]
pub fn run(_workspace: &mut BrowserWorkspace) -> Result<(), &'static str> {
    Err(super::contract::PLATFORM_UNSUPPORTED)
}

#[cfg(windows)]
pub fn run(workspace: &mut BrowserWorkspace) -> Result<(), &'static str> {
    platform::run(workspace)
}

#[cfg(windows)]
mod platform {
    use super::super::scene3d;
    use super::super::toon_chrome::{
        self, hit_test_chrome, BookmarkChip, ChromeAction, ChromeOverlay, ChromeViewState,
        ContextMenuView, SpaceChip, SuggestionItem, TabChip,
    };
    use super::super::win32;
    use super::super::workspace::OmniboxSuggestion;
    use super::super::workspace::MAX_LOG_LINES;
    use super::*;
    use aiweb_core::browser::BrowserSession;
    use aiweb_core::layout::PaintItem;
    use std::cell::{Cell, RefCell};
    use std::collections::{btree_map::Entry, BTreeMap};
    use std::ffi::c_void;
    use std::mem::{size_of, transmute, zeroed};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::ptr::{copy_nonoverlapping, null, null_mut};
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

    const CLASS_NAME: &str = "AIWEB_P14_TOON_BROWSER_CLASS";
    const INITIAL_W: i32 = 1440;
    const INITIAL_H: i32 = 920;
    const OMNIBOX_CONTROL_ID: u16 = 4101;
    const FIND_CONTROL_ID: u16 = super::FIND_EDIT_CONTROL_ID;
    const WM_SYSCHAR: u32 = 0x0106;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_KEYMENU_MASK: usize = 0xFFF0;
    const SC_KEYMENU: usize = 0xF100;
    const TOAST_TIMER_ID: usize = 1;
    const CREAM_RGB: (u8, u8, u8) = (255, 253, 244);

    // 非用户区与窗口消息常量（值来自 Win32 SDK）。
    const WM_NCCALCSIZE: u32 = 0x0083;
    const WM_NCPAINT: u32 = 0x0085;
    const WM_NCHITTEST: u32 = 0x0084;
    const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_ACTIVATE: u32 = 0x0006;
    const WM_SYSKEYDOWN: u32 = 0x0104;
    const WM_SETFOCUS: u32 = 0x0007;
    const WM_KILLFOCUS: u32 = 0x0008;
    const WM_CTLCOLOREDIT: u32 = 0x0133;
    const WM_CTLCOLORSTATIC: u32 = 0x0138;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_MBUTTONDOWN: u32 = 0x0207;
    const WM_RBUTTONDOWN: u32 = 0x0204;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const ES_AUTOHSCROLL: u32 = 0x0080;

    const HTCLIENT: isize = 1;
    const HTCAPTION: isize = 2;

    const VK_SHIFT: i32 = 0x10;
    const VK_CONTROL: i32 = 0x11;
    const VK_MENU: i32 = 0x12;
    const VK_ESCAPE: usize = 0x1B;
    const VK_F3: usize = 0x72;
    const VK_F5: usize = 0x74;
    const VK_F11: usize = 0x7A;
    const VK_F12: usize = 0x7B;
    const VK_OEM_PLUS: usize = 0xBB;
    const VK_OEM_MINUS: usize = 0xBD;
    const VK_ADD: usize = 0x6B;
    const VK_SUBTRACT: usize = 0x6D;
    const VK_NUMPAD0: usize = 0x60;

    const SW_HIDE: i32 = 0;
    const SW_MAXIMIZE: i32 = 3;
    const SW_SHOW: i32 = 5;
    const SW_MINIMIZE: i32 = 6;
    const SW_RESTORE: i32 = 9;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const GWL_STYLE: i32 = -16;
    const WS_POPUP: u32 = 0x8000_0000;
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const ETO_CLIPPED: u32 = 0x0004;
    const GMEM_MOVEABLE: u32 = 0x2000;
    const CF_UNICODETEXT: u32 = 13;

    static OWNED_WORKSPACE: AtomicIsize = AtomicIsize::new(0);
    static EDIT_FONT: AtomicIsize = AtomicIsize::new(0);
    static CREAM_BRUSH: AtomicIsize = AtomicIsize::new(0);
    static OMNIBOX_PREV_PROC: AtomicIsize = AtomicIsize::new(0);
    static FIND_PREV_PROC: AtomicIsize = AtomicIsize::new(0);
    static YAW_BITS: AtomicU32 = AtomicU32::new(0);
    static PITCH_BITS: AtomicU32 = AtomicU32::new(0);

    #[derive(Clone, Debug)]
    struct UiState {
        bookmarks_bar_visible: bool,
        drawer_open: bool,
        main_menu: Option<Vec<MenuItem>>,
        context_menu: Option<ContextMenuView>,
        context_target: ContextTarget,
        suggestions: Vec<OmniboxSuggestion>,
        selected_suggestion: Option<usize>,
        omnibox_active: bool,
        hover_action: Option<ChromeAction>,
        pressed: Option<ChromeAction>,
        hover_url: Option<String>,
        toast: Option<String>,
        mouse_tracking: bool,
        fullscreen: bool,
        saved_rect: (i32, i32, i32, i32),
    }

    impl Default for UiState {
        fn default() -> Self {
            Self {
                bookmarks_bar_visible: true,
                drawer_open: false,
                main_menu: None,
                context_menu: None,
                context_target: ContextTarget::default(),
                suggestions: Vec::new(),
                selected_suggestion: None,
                omnibox_active: false,
                hover_action: None,
                pressed: None,
                hover_url: None,
                toast: None,
                mouse_tracking: false,
                fullscreen: false,
                saved_rect: (0, 0, INITIAL_W, INITIAL_H),
            }
        }
    }

    impl UiState {
        /// 清空建议列表与键盘选中项；不改变 `omnibox_active`（由各调用点显式决定）。
        fn clear_suggestions(&mut self) {
            self.suggestions.clear();
            self.selected_suggestion = None;
        }
    }

    thread_local! {
        /// `[0]` = Omnibox EDIT，`[1]` = Find EDIT。
        static EDITS: RefCell<[isize; 2]> = const { RefCell::new([0, 0]) };
        static UI_STATE: RefCell<UiState> = RefCell::new(UiState::default());
        static SYNCING_OMNIBOX: Cell<bool> = const { Cell::new(false) };
        static LAST_CHROME_OVERLAY: RefCell<Option<ChromeOverlay>> = const { RefCell::new(None) };
        static LAST_SCENE_OVERLAY: RefCell<Option<scene3d::SceneOverlay>> = const { RefCell::new(None) };
        static LAST_WINDOW_TITLE: RefCell<String> = const { RefCell::new(String::new()) };
    }

    fn camera() -> (f32, f32) {
        (
            f32::from_bits(YAW_BITS.load(Ordering::SeqCst)),
            f32::from_bits(PITCH_BITS.load(Ordering::SeqCst)),
        )
    }

    fn set_camera(yaw: f32, pitch: f32) {
        YAW_BITS.store(yaw.clamp(-0.55, 0.55).to_bits(), Ordering::SeqCst);
        PITCH_BITS.store(pitch.clamp(-0.25, 0.35).to_bits(), Ordering::SeqCst);
    }

    fn edit_hwnd(slot: usize) -> win32::HWND {
        EDITS.with(|e| e.borrow()[slot]) as win32::HWND
    }

    pub fn run(workspace: &mut BrowserWorkspace) -> Result<(), &'static str> {
        let replacement =
            BrowserWorkspace::new(None, None).map_err(|_| "browser_workspace_init_failed")?;
        let owned = Box::new(std::mem::replace(workspace, replacement));
        let raw = Box::into_raw(owned);
        OWNED_WORKSPACE.store(raw as isize, Ordering::SeqCst);
        set_camera(0.10, 0.08);
        UI_STATE.with(|u| *u.borrow_mut() = UiState::default());

        unsafe {
            let instance = win32::GetModuleHandleW(null());
            let class_name = win32::to_wide(CLASS_NAME);
            let wc = win32::WNDCLASSW {
                style: 0x0002, // CS_HREDRAW：尺寸变化时整窗重绘
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: null_mut(),
                hCursor: win32::LoadCursorW(null_mut(), win32::IDC_ARROW as win32::LPCWSTR),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class_name.as_ptr(),
            };
            // 类已存在（ERROR_CLASS_ALREADY_EXISTS = 1410）时允许复用，避免同进程二次打开失败。
            if win32::RegisterClassW(&wc) == 0 && win32::GetLastError() != 1410 {
                reclaim_owned();
                return Err("browser_3d_class_registration_failed");
            }
            let title = win32::to_wide(BROWSER_WINDOW_TITLE);
            let hwnd = win32::CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                win32::WS_OVERLAPPEDWINDOW | win32::WS_VISIBLE,
                win32::CW_USEDEFAULT,
                win32::CW_USEDEFAULT,
                INITIAL_W,
                INITIAL_H,
                null_mut(),
                null_mut(),
                instance,
                null_mut(),
            );
            if hwnd.is_null() {
                reclaim_owned();
                return Err("browser_3d_window_creation_failed");
            }
            win32::ShowWindow(hwnd, win32::SW_SHOWNORMAL);
            win32::UpdateWindow(hwnd);

            let mut msg: win32::MSG = zeroed();
            loop {
                let status = win32::GetMessageW(&mut msg, null_mut(), 0, 0);
                if status <= 0 {
                    break;
                }
                win32::TranslateMessage(&msg);
                win32::DispatchMessageW(&msg);
            }
            reclaim_owned();
        }
        Ok(())
    }

    unsafe fn delete_cached_gdi() {
        let font = EDIT_FONT.swap(0, Ordering::SeqCst);
        if font != 0 {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
        let brush = CREAM_BRUSH.swap(0, Ordering::SeqCst);
        if brush != 0 {
            win32::DeleteObject(brush as win32::HGDIOBJ);
        }
    }

    unsafe fn clear_thread_state() {
        EDITS.with(|e| *e.borrow_mut() = [0, 0]);
        LAST_CHROME_OVERLAY.with(|o| *o.borrow_mut() = None);
        LAST_SCENE_OVERLAY.with(|o| *o.borrow_mut() = None);
        LAST_WINDOW_TITLE.with(|t| t.borrow_mut().clear());
        UI_STATE.with(|u| *u.borrow_mut() = UiState::default());
        SYNCING_OMNIBOX.with(|s| s.set(false));
    }

    unsafe fn reclaim_owned() {
        let stored = OWNED_WORKSPACE.swap(0, Ordering::SeqCst);
        if stored != 0 {
            drop(Box::from_raw(stored as *mut BrowserWorkspace));
        }
        delete_cached_gdi();
        clear_thread_state();
    }

    unsafe fn workspace_ptr(hwnd: win32::HWND) -> Option<&'static mut BrowserWorkspace> {
        let stored = win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA);
        if stored == 0 {
            None
        } else {
            Some(&mut *(stored as *mut BrowserWorkspace))
        }
    }

    unsafe fn release_workspace(hwnd: win32::HWND) {
        // 销毁前先恢复两个 EDIT 子类的原窗口过程。
        let edits = EDITS.with(|e| *e.borrow());
        let om_prev = OMNIBOX_PREV_PROC.swap(0, Ordering::SeqCst);
        if om_prev != 0 && edits[0] != 0 {
            win32::SetWindowLongPtrW(edits[0] as win32::HWND, win32::GWLP_WNDPROC, om_prev);
        }
        let find_prev = FIND_PREV_PROC.swap(0, Ordering::SeqCst);
        if find_prev != 0 && edits[1] != 0 {
            win32::SetWindowLongPtrW(edits[1] as win32::HWND, win32::GWLP_WNDPROC, find_prev);
        }
        win32::KillTimer(hwnd, TOAST_TIMER_ID);
        let stored = win32::GetWindowLongPtrW(hwnd, win32::GWLP_USERDATA);
        if stored != 0 {
            win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, 0);
            let current = OWNED_WORKSPACE.load(Ordering::SeqCst);
            if current == stored
                && OWNED_WORKSPACE
                    .compare_exchange(current, 0, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
            {
                drop(Box::from_raw(stored as *mut BrowserWorkspace));
            }
        }
        delete_cached_gdi();
        clear_thread_state();
    }

    fn colorref(rgb: (u8, u8, u8)) -> u32 {
        u32::from(rgb.0) | (u32::from(rgb.1) << 8) | (u32::from(rgb.2) << 16)
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: win32::HWND,
        msg: win32::UINT,
        wparam: win32::WPARAM,
        lparam: win32::LPARAM,
    ) -> win32::LRESULT {
        match catch_unwind(AssertUnwindSafe(|| dispatch(hwnd, msg, wparam, lparam))) {
            Ok(result) => result,
            Err(_) => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn key_down(vk: i32) -> bool {
        win32::GetKeyState(vk) < 0
    }

    fn lparam_xy(lparam: win32::LPARAM) -> (i32, i32) {
        (
            (lparam as u16 as i16) as i32,
            ((lparam >> 16) as u16 as i16) as i32,
        )
    }

    fn request_redraw(hwnd: win32::HWND) {
        unsafe {
            win32::InvalidateRect(hwnd, null(), 0);
            win32::UpdateWindow(hwnd);
        }
    }

    fn request_lazy_redraw(hwnd: win32::HWND) {
        unsafe {
            win32::InvalidateRect(hwnd, null(), 0);
        }
    }

    unsafe fn dispatch(
        hwnd: win32::HWND,
        msg: win32::UINT,
        wparam: win32::WPARAM,
        lparam: win32::LPARAM,
    ) -> win32::LRESULT {
        match msg {
            win32::WM_CREATE => {
                let ptr = OWNED_WORKSPACE.load(Ordering::SeqCst);
                if ptr != 0 {
                    win32::SetWindowLongPtrW(hwnd, win32::GWLP_USERDATA, ptr);
                }
                create_edit_controls(hwnd);
                request_redraw(hwnd);
                0
            }
            WM_NCCALCSIZE => {
                if wparam != 0 {
                    // 客户区 = 完整窗口矩形，原生灰标题栏与边框完全消失。
                    0
                } else {
                    win32::DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
            WM_NCPAINT => 0,
            WM_NCHITTEST => {
                let (sx, sy) = lparam_xy(lparam);
                let mut pt = win32::POINT { x: sx, y: sy };
                win32::ScreenToClient(hwnd, &mut pt);
                let (cx, cy) = (pt.x, pt.y);
                let mut rc: win32::RECT = zeroed();
                win32::GetClientRect(hwnd, &mut rc);
                let is_fullscreen = UI_STATE.with(|u| u.borrow().fullscreen);
                if let Some(code) = resize_border_hit_code(
                    cx,
                    cy,
                    rc.right,
                    rc.bottom,
                    6,
                    win32::IsZoomed(hwnd) != 0,
                    is_fullscreen,
                ) {
                    return code;
                }
                let in_chrome = LAST_CHROME_OVERLAY.with(|o| {
                    let o = o.borrow();
                    o.as_ref().map(|ov| {
                        if hit_test_chrome(ov, cx, cy).is_some() {
                            Some(HTCLIENT)
                        } else if ov.caption_drag.iter().any(|r| r.contains(cx, cy)) {
                            Some(HTCAPTION)
                        } else {
                            None
                        }
                    })
                });
                match in_chrome.flatten() {
                    Some(code) => code,
                    None => HTCLIENT,
                }
            }
            WM_NCLBUTTONDBLCLK => {
                if wparam == HTCAPTION as usize {
                    if win32::IsZoomed(hwnd) != 0 {
                        win32::ShowWindow(hwnd, SW_RESTORE);
                    } else {
                        win32::ShowWindow(hwnd, SW_MAXIMIZE);
                    }
                    0
                } else {
                    win32::DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
            WM_ERASEBKGND => 1,
            WM_ACTIVATE => {
                if wparam == 0 {
                    // 窗口失活时清除未完成的按下态，避免 Alt+Tab 后按钮卡在按下视觉。
                    UI_STATE.with(|u| u.borrow_mut().pressed = None);
                }
                request_lazy_redraw(hwnd);
                win32::DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            win32::WM_SIZE => {
                request_redraw(hwnd);
                0
            }
            WM_SETFOCUS => {
                UI_STATE.with(|u| u.borrow_mut().omnibox_active = false);
                request_lazy_redraw(hwnd);
                0
            }
            WM_KILLFOCUS => {
                UI_STATE.with(|u| u.borrow_mut().pressed = None);
                request_lazy_redraw(hwnd);
                0
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                let hdc = wparam as win32::HDC;
                win32::SetBkColor(hdc, colorref(CREAM_RGB));
                win32::SetBkMode(hdc, 2); // OPAQUE
                let brush = cream_brush();
                if !brush.is_null() {
                    brush as win32::LRESULT
                } else {
                    win32::DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
            win32::WM_COMMAND => {
                let control_id = (wparam & 0xFFFF) as u16;
                let notify = ((wparam >> 16) & 0xFFFF) as u16;
                if control_id == OMNIBOX_CONTROL_ID && u32::from(notify) == EN_CHANGE_MSG {
                    handle_omnibox_change(hwnd);
                }
                if is_find_edit_change(control_id, notify, SYNCING_OMNIBOX.with(|s| s.get())) {
                    live_update_find(edit_hwnd(1), hwnd);
                }
                0
            }
            WM_SYSCHAR => {
                // 无边框窗口没有系统菜单：吞掉 Alt+字母/数字 产生的菜单字符消息，避免蜂鸣或卡住菜单态。
                0
            }
            WM_SYSCOMMAND => {
                if (wparam & SC_KEYMENU_MASK) == SC_KEYMENU {
                    0
                } else {
                    win32::DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
            win32::WM_TIMER => {
                if wparam == TOAST_TIMER_ID {
                    win32::KillTimer(hwnd, TOAST_TIMER_ID);
                    UI_STATE.with(|u| u.borrow_mut().toast = None);
                    request_redraw(hwnd);
                }
                0
            }
            WM_MOUSEMOVE => {
                on_mouse_move(hwnd, lparam);
                0
            }
            WM_MOUSELEAVE => {
                let changed = UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    let had = ui.hover_action.is_some() || ui.hover_url.is_some();
                    ui.mouse_tracking = false;
                    ui.hover_action = None;
                    ui.hover_url = None;
                    had
                });
                if changed {
                    request_lazy_redraw(hwnd);
                }
                0
            }
            win32::WM_LBUTTONDOWN => {
                let (x, y) = lparam_xy(lparam);
                let menu_open = UI_STATE.with(|u| {
                    let ui = u.borrow();
                    ui.context_menu.is_some() || ui.main_menu.is_some()
                });
                let hit = if menu_open { None } else { chrome_hit(x, y) };
                UI_STATE.with(|u| u.borrow_mut().pressed = hit);
                request_lazy_redraw(hwnd);
                0
            }
            WM_LBUTTONUP => {
                on_lbutton_up(hwnd, lparam);
                0
            }
            WM_MBUTTONDOWN => {
                on_mbutton_down(hwnd, lparam);
                0
            }
            WM_RBUTTONDOWN => {
                on_rbutton_down(hwnd, lparam);
                0
            }
            win32::WM_MOUSEWHEEL => {
                handle_mousewheel(hwnd, wparam, key_down(VK_CONTROL));
                0
            }
            win32::WM_KEYDOWN | WM_SYSKEYDOWN => {
                if handle_accel(hwnd, wparam, FocusKind::MainWindow) {
                    0
                } else {
                    win32::DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
            win32::WM_PAINT => {
                let mut ps: win32::PAINTSTRUCT = zeroed();
                let hdc = win32::BeginPaint(hwnd, &mut ps);
                if !hdc.is_null() {
                    render_frame(hwnd, hdc);
                    win32::EndPaint(hwnd, &ps);
                }
                0
            }
            win32::WM_CLOSE => {
                win32::DestroyWindow(hwnd);
                0
            }
            win32::WM_DESTROY => {
                release_workspace(hwnd);
                win32::PostQuitMessage(0);
                0
            }
            _ => win32::DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn cream_brush() -> win32::HBRUSH {
        let existing = CREAM_BRUSH.load(Ordering::SeqCst);
        if existing != 0 {
            return existing as win32::HBRUSH;
        }
        let brush = win32::CreateSolidBrush(colorref(CREAM_RGB));
        if !brush.is_null() {
            CREAM_BRUSH.store(brush as isize, Ordering::SeqCst);
        }
        brush
    }

    unsafe fn create_edit_controls(hwnd: win32::HWND) {
        let face = win32::to_wide("Microsoft YaHei");
        let font = win32::CreateFontW(
            -14,
            0,
            0,
            0,
            win32::FW_NORMAL,
            0,
            0,
            0,
            win32::DEFAULT_CHARSET,
            win32::OUT_DEFAULT_PRECIS,
            win32::CLIP_DEFAULT_PRECIS,
            win32::DEFAULT_QUALITY,
            win32::DEFAULT_PITCH,
            face.as_ptr(),
        );
        // 仅创建两个无边框 EDIT 子窗口；没有任何 BUTTON / LISTBOX / STATIC 子控件。
        let style = win32::WS_CHILD | win32::WS_TABSTOP | ES_AUTOHSCROLL;
        let edit_class = win32::to_wide("EDIT");
        let omnibox = win32::CreateWindowExW(
            0,
            edit_class.as_ptr(),
            null(),
            style | win32::WS_VISIBLE,
            0,
            0,
            10,
            20,
            hwnd,
            OMNIBOX_CONTROL_ID as usize as win32::HMENU,
            win32::GetModuleHandleW(null()),
            null_mut(),
        );
        let find_edit = win32::CreateWindowExW(
            0,
            edit_class.as_ptr(),
            null(),
            style, // 查找框初始隐藏
            0,
            0,
            10,
            20,
            hwnd,
            FIND_CONTROL_ID as usize as win32::HMENU,
            win32::GetModuleHandleW(null()),
            null_mut(),
        );
        if !find_edit.is_null() {
            win32::ShowWindow(find_edit, SW_HIDE);
        }
        EDITS.with(|e| {
            *e.borrow_mut() = [omnibox as isize, find_edit as isize];
        });
        for (idx, edit) in [omnibox, find_edit].into_iter().enumerate() {
            if edit.is_null() {
                continue;
            }
            if !font.is_null() {
                win32::SendMessageW(edit, win32::WM_SETFONT, font as usize, 1);
            }
            let prev = win32::SetWindowLongPtrW(
                edit,
                win32::GWLP_WNDPROC,
                edit_proc as *const () as usize as isize,
            );
            if idx == 0 {
                OMNIBOX_PREV_PROC.store(prev, Ordering::SeqCst);
            } else {
                FIND_PREV_PROC.store(prev, Ordering::SeqCst);
            }
        }
        if !font.is_null() {
            let prev_font = EDIT_FONT.swap(font as isize, Ordering::SeqCst);
            if prev_font != 0 {
                win32::DeleteObject(prev_font as win32::HGDIOBJ);
            }
        }
    }

    unsafe fn window_text(hwnd: win32::HWND) -> String {
        if hwnd.is_null() {
            return String::new();
        }
        let len = win32::GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buf = vec![0u16; len + 2];
        let copied =
            win32::GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&buf[..copied.min(len)])
    }

    unsafe fn set_edit_text_guarded(edit: win32::HWND, text: &str) {
        if edit.is_null() {
            return;
        }
        SYNCING_OMNIBOX.with(|s| s.set(true));
        let wide = win32::to_wide(text);
        win32::SetWindowTextW(edit, wide.as_ptr());
        SYNCING_OMNIBOX.with(|s| s.set(false));
    }

    unsafe fn sync_omnibox_url(ws: &BrowserWorkspace) {
        set_edit_text_guarded(edit_hwnd(0), ws.active_session().current_url());
    }

    unsafe fn focus_omnibox(select_all: bool) {
        let om = edit_hwnd(0);
        if om.is_null() {
            return;
        }
        win32::SetFocus(om);
        if select_all {
            win32::SendMessageW(om, win32::EM_SETSEL, 0, -1);
        }
        UI_STATE.with(|u| u.borrow_mut().omnibox_active = true);
    }

    unsafe fn focus_find_select_all(ws: &BrowserWorkspace) {
        let fe = edit_hwnd(1);
        if fe.is_null() {
            return;
        }
        let query = ws.find_query().to_string();
        let overlay = LAST_CHROME_OVERLAY.with(|o| o.borrow().clone());
        if let Some(ov) = overlay {
            let r = ov.find_edit_inner;
            if r.w > 0 && r.h > 0 {
                win32::MoveWindow(fe, r.x, r.y, r.w, r.h, 0);
            }
        }
        win32::ShowWindow(fe, SW_SHOW);
        set_edit_text_guarded(fe, &query);
        UI_STATE.with(|u| {
            let mut ui = u.borrow_mut();
            ui.omnibox_active = false;
            ui.clear_suggestions();
        });
        win32::SetFocus(fe);
        win32::SendMessageW(fe, win32::EM_SETSEL, 0, -1);
    }

    unsafe fn arm_toast_timer(hwnd: win32::HWND) {
        win32::SetTimer(hwnd, TOAST_TIMER_ID, 2000, null_mut());
    }

    unsafe fn set_toast(hwnd: win32::HWND, msg: &str) {
        UI_STATE.with(|u| u.borrow_mut().toast = Some(msg.to_string()));
        arm_toast_timer(hwnd);
    }

    unsafe fn write_clipboard_text(hwnd: win32::HWND, text: &str) -> bool {
        if win32::OpenClipboard(hwnd) == 0 {
            return false;
        }
        win32::EmptyClipboard();
        let wide = win32::to_wide(text);
        let bytes = wide.len().saturating_mul(size_of::<u16>());
        let hmem = win32::GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            win32::CloseClipboard();
            return false;
        }
        let dst = win32::GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            win32::GlobalFree(hmem);
            win32::CloseClipboard();
            return false;
        }
        copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        win32::GlobalUnlock(hmem);
        let ok = !win32::SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        if !ok {
            // 失败时系统未接管句柄，必须自行释放；成功则由系统负责释放。
            win32::GlobalFree(hmem);
        }
        win32::CloseClipboard();
        ok
    }

    unsafe fn set_fullscreen(hwnd: win32::HWND, enter: bool) {
        if enter {
            let mut rc: win32::RECT = zeroed();
            win32::GetWindowRect(hwnd, &mut rc);
            UI_STATE.with(|u| {
                let mut ui = u.borrow_mut();
                ui.saved_rect = (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top);
                ui.fullscreen = true;
            });
            win32::SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_POPUP | win32::WS_VISIBLE) as isize);
            win32::SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                win32::GetSystemMetrics(SM_CXSCREEN),
                win32::GetSystemMetrics(SM_CYSCREEN),
                SWP_FRAMECHANGED | SWP_NOZORDER,
            );
        } else {
            let saved = UI_STATE.with(|u| {
                let mut ui = u.borrow_mut();
                ui.fullscreen = false;
                ui.saved_rect
            });
            win32::SetWindowLongPtrW(
                hwnd,
                GWL_STYLE,
                (win32::WS_OVERLAPPEDWINDOW | win32::WS_VISIBLE) as isize,
            );
            let (x, y, w, h) = saved;
            win32::SetWindowPos(
                hwnd,
                null_mut(),
                x,
                y,
                w.max(200),
                h.max(160),
                SWP_FRAMECHANGED | SWP_NOZORDER,
            );
        }
        request_redraw(hwnd);
    }

    fn toggle_fullscreen(hwnd: win32::HWND) {
        unsafe {
            let now = UI_STATE.with(|u| !u.borrow().fullscreen);
            set_fullscreen(hwnd, now);
        }
    }

    /// 主窗口或两个 EDIT 共用的滚轮处理：`ctrl` 为 true 时缩放，否则按原逻辑滚动页面。
    unsafe fn handle_mousewheel(hwnd: win32::HWND, wparam: usize, ctrl: bool) {
        if let Some(ws) = workspace_ptr(hwnd) {
            let delta = wheel_delta_from_wparam(wparam);
            if ctrl {
                if delta > 0 {
                    ws.zoom_in();
                } else {
                    ws.zoom_out();
                }
            } else {
                ws.scroll(-(delta as f32) * 1.5);
            }
            request_redraw(hwnd);
        }
    }

    /// 全局快捷键：主窗口、Omnibox 与查找框共享。返回 `true` 时已执行动作并完成刷新；
    /// 绝不拦截 `Ctrl+A/C/V/X/Z`（保留原生 EDIT 编辑能力），`Alt+F4` 交给默认过程关闭窗口。
    unsafe fn handle_accel(parent: win32::HWND, key: usize, focus: FocusKind) -> bool {
        // 菜单打开时方向键与 Enter 优先导航菜单，绝不旋转 3D 相机或滚动底层页面。
        if handle_menu_keyboard(parent, key) {
            return true;
        }
        let ctrl = key_down(VK_CONTROL);
        let shift = key_down(VK_SHIFT);
        let alt = key_down(VK_MENU);
        let Some(ws) = workspace_ptr(parent) else {
            return false;
        };
        // 全局快捷键触发前先关闭打开的菜单，避免快捷键改变书签/标签状态后留下过期菜单目标。
        let had_menu = if key == VK_ESCAPE {
            false
        } else {
            UI_STATE.with(|u| {
                let mut ui = u.borrow_mut();
                let had = ui.context_menu.is_some() || ui.main_menu.is_some();
                if had {
                    ui.context_menu = None;
                    ui.main_menu = None;
                    ui.hover_action = None;
                }
                had
            })
        };
        if had_menu {
            request_lazy_redraw(parent);
        }
        let mut sync_url = false;
        let mut focus_om: Option<bool> = None; // Some(select_all)
        let mut focus_find = false;

        if ctrl {
            match key {
                0x54 => {
                    // T：新标签页并聚焦 Omnibox 全选（Chrome NTP 行为）。
                    let _ = ws.new_tab(None);
                    sync_url = true;
                    focus_om = Some(true);
                }
                0x57 => {
                    // W：关闭当前标签。
                    let i = ws.active_tab_index();
                    ws.close_tab(i);
                    sync_url = true;
                }
                0x4C => {
                    // L：聚焦 Omnibox、全选并弹出建议。
                    focus_om = Some(true);
                }
                0x44 => {
                    // D：收藏当前页 + 真实结果 Toast（满员失败绝不谎报 removed）。
                    let msg = bookmark_toggle_feedback(ws);
                    set_toast(parent, msg);
                    request_redraw(parent);
                    return true;
                }
                0x46 => {
                    // F：打开查找栏并聚焦（保留已有查找词）。
                    ws.set_find_open(true);
                    focus_find = true;
                }
                0x52 => {
                    let _ = ws.reload();
                    sync_url = true;
                }
                0x48 => {
                    let _ = ws.open_in_new_tab("about:history", false);
                    sync_url = true;
                }
                0x42 => {
                    // B / Ctrl+Shift+B：切换书签栏。
                    UI_STATE.with(|u| {
                        let mut ui = u.borrow_mut();
                        ui.bookmarks_bar_visible = !ui.bookmarks_bar_visible;
                    });
                    request_redraw(parent);
                    return true;
                }
                0x4F if shift => {
                    // Ctrl+Shift+O：新标签页打开书签管理页，保留当前页标签。
                    let _ = ws.open_in_new_tab("about:bookmarks", false);
                    sync_url = true;
                }
                0x09 => {
                    if shift {
                        ws.prev_tab();
                    } else {
                        ws.next_tab();
                    }
                    sync_url = true;
                }
                VK_OEM_PLUS | VK_ADD => {
                    ws.zoom_in();
                }
                VK_OEM_MINUS | VK_SUBTRACT => {
                    ws.zoom_out();
                }
                0x30 | VK_NUMPAD0 => {
                    ws.reset_zoom();
                }
                0x31..=0x39 => {
                    ws.select_tab(key - 0x31);
                    sync_url = true;
                }
                _ => return false,
            }
        } else if alt {
            match key {
                VK_LEFT => {
                    let _ = ws.go_back();
                    sync_url = true;
                }
                VK_RIGHT => {
                    let _ = ws.go_forward();
                    sync_url = true;
                }
                0x31..=0x34 => {
                    ws.select_space(key - 0x31);
                    sync_url = true;
                }
                _ => return false, // 含 Alt+F4 交给 DefWindowProcW 正常关闭。
            }
        } else {
            // EDIT 焦点下未被建议导航接管的裸方向键交还原生 EDIT，绝不旋转相机或滚动网页。
            let focus_is_edit = matches!(focus, FocusKind::Omnibox | FocusKind::FindEdit);
            let key_handles_suggestion = matches!(focus, FocusKind::Omnibox)
                && matches!(key, VK_UP | VK_DOWN)
                && UI_STATE.with(|u| !u.borrow().suggestions.is_empty());
            if arrow_key_returns_to_edit(
                focus_is_edit,
                key,
                ctrl,
                alt,
                false,
                key_handles_suggestion,
            ) {
                return false;
            }
            match key {
                VK_F5 => {
                    // F5：刷新当前页。
                    let _ = ws.reload();
                    sync_url = true;
                }
                VK_F3 => {
                    // F3 / Shift+F3：仅在查找栏或已有匹配时前进/后退匹配。
                    if ws.find_open() || ws.find_matches_count() > 0 {
                        if shift {
                            ws.find_prev();
                        } else {
                            ws.find_next();
                        }
                    }
                }
                VK_F11 => {
                    toggle_fullscreen(parent);
                    return true;
                }
                VK_F12 => {
                    UI_STATE.with(|u| {
                        let mut ui = u.borrow_mut();
                        ui.drawer_open = !ui.drawer_open;
                    });
                    request_redraw(parent);
                    return true;
                }
                VK_ESCAPE => {
                    return dismiss_top_esc_layer(parent);
                }
                VK_LEFT => {
                    let (yaw, pitch) = camera();
                    set_camera(yaw - 0.08, pitch);
                    request_redraw(parent);
                    return true;
                }
                VK_RIGHT => {
                    let (yaw, pitch) = camera();
                    set_camera(yaw + 0.08, pitch);
                    request_redraw(parent);
                    return true;
                }
                VK_UP => {
                    ws.scroll(-40.0);
                    request_redraw(parent);
                    return true;
                }
                VK_DOWN => {
                    ws.scroll(40.0);
                    request_redraw(parent);
                    return true;
                }
                _ => return false,
            }
        }

        if sync_url {
            UI_STATE.with(|u| {
                let mut ui = u.borrow_mut();
                ui.clear_suggestions();
                ui.omnibox_active = false;
            });
            // 标签/导航已切换且 omnibox_active 已清空：同步移出焦点，确保地址栏显示新 URL。
            win32::SetFocus(parent);
        }
        post_action_refresh(parent, sync_url);
        if let Some(sel_all) = focus_om {
            if sel_all {
                let current = window_text(edit_hwnd(0));
                let sugs = ws.omnibox_suggestions(&current);
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.suggestions = sugs;
                    ui.selected_suggestion = None;
                });
            }
            focus_omnibox(sel_all);
            request_redraw(parent);
        }
        if focus_find {
            focus_find_select_all(ws);
            request_redraw(parent);
        }
        true
    }

    unsafe fn dismiss_top_esc_layer(parent: win32::HWND) -> bool {
        let Some(ws) = workspace_ptr(parent) else {
            return false;
        };
        let state = UI_STATE.with(|u| {
            let ui = u.borrow();
            EscLayerState {
                context_menu: ui.context_menu.is_some(),
                main_menu: ui.main_menu.is_some(),
                suggestions_or_omnibox: !ui.suggestions.is_empty() || ui.omnibox_active,
                find_open: ws.find_open(),
                fullscreen: ui.fullscreen,
            }
        });
        let focused = win32::GetFocus();
        let focus_kind = if !edit_hwnd(0).is_null() && focused == edit_hwnd(0) {
            FocusKind::Omnibox
        } else if !edit_hwnd(1).is_null() && focused == edit_hwnd(1) {
            FocusKind::FindEdit
        } else {
            FocusKind::MainWindow
        };
        match esc_layer_for_focus(focus_kind, state) {
            EscLayer::ContextMenu => {
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.context_menu = None;
                    ui.hover_action = None;
                });
                request_redraw(parent);
                true
            }
            EscLayer::MainMenu => {
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.main_menu = None;
                    ui.hover_action = None;
                });
                request_redraw(parent);
                true
            }
            EscLayer::Suggestions => {
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.clear_suggestions();
                    ui.omnibox_active = false;
                });
                sync_omnibox_url(ws);
                if !edit_hwnd(0).is_null() && win32::GetFocus() == edit_hwnd(0) {
                    win32::SetFocus(parent);
                }
                request_redraw(parent);
                true
            }
            EscLayer::Find => {
                ws.set_find_open(false);
                let fe = edit_hwnd(1);
                if !fe.is_null() {
                    win32::ShowWindow(fe, SW_HIDE);
                }
                win32::SetFocus(parent);
                request_redraw(parent);
                true
            }
            EscLayer::Fullscreen => {
                set_fullscreen(parent, false);
                true
            }
            EscLayer::None => false,
        }
    }

    /// 菜单打开时处理 Up/Down/Enter（含主窗口与两个 EDIT 子窗口），返回 true 表示已消费。
    unsafe fn handle_menu_keyboard(parent: win32::HWND, key: usize) -> bool {
        if !matches!(key, VK_UP | VK_DOWN | VK_RETURN) || key_down(VK_CONTROL) || key_down(VK_MENU)
        {
            return false;
        }
        let menu_state = UI_STATE.with(|u| {
            let ui = u.borrow();
            if let Some(cm) = ui.context_menu.as_ref() {
                let flags: Vec<bool> = cm
                    .items
                    .iter()
                    .map(|(_, it)| it.enabled && it.label != "-")
                    .collect();
                let cur = ui.hover_action.as_ref().and_then(|a| match a {
                    ChromeAction::ContextCommand(c) => {
                        cm.items.iter().position(|(cmd, _)| cmd == c)
                    }
                    _ => None,
                });
                return Some((true, flags, cur));
            }
            if let Some(items) = ui.main_menu.as_ref() {
                let flags: Vec<bool> = items
                    .iter()
                    .map(|it| it.enabled && it.label != "-")
                    .collect();
                let cur = ui.hover_action.as_ref().and_then(|a| match a {
                    ChromeAction::RunMainMenu(i) => Some(*i).filter(|i| *i < items.len()),
                    _ => None,
                });
                return Some((false, flags, cur));
            }
            None
        });
        let Some((is_context, flags, cur)) = menu_state else {
            return false;
        };
        if key == VK_RETURN {
            let action = UI_STATE.with(|u| {
                let ui = u.borrow();
                match (&ui.hover_action, ui.context_menu.as_ref()) {
                    (Some(a @ ChromeAction::ContextCommand(cmd)), Some(cm)) if is_context => {
                        let pos = cm.items.iter().position(|(c, _)| c == cmd);
                        if pos.and_then(|p| flags.get(p)).copied().unwrap_or(false) {
                            Some(a.clone())
                        } else {
                            None
                        }
                    }
                    (Some(a @ ChromeAction::RunMainMenu(i)), _) if !is_context => {
                        if flags.get(*i).copied().unwrap_or(false) {
                            Some(a.clone())
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            });
            UI_STATE.with(|u| {
                let mut ui = u.borrow_mut();
                ui.context_menu = None;
                ui.main_menu = None;
                ui.hover_action = None;
            });
            if let Some(ws) = workspace_ptr(parent) {
                if let Some(act) = action {
                    if !execute_chrome_action(parent, ws, &act) {
                        return true;
                    }
                }
            }
            post_action_refresh(parent, true);
            return true;
        }
        let next = step_enabled_index(&flags, cur, key == VK_DOWN);
        UI_STATE.with(|u| {
            let mut ui = u.borrow_mut();
            let next_action = match (is_context, next) {
                (true, Some(i)) => ui
                    .context_menu
                    .as_ref()
                    .and_then(|cm| cm.items.get(i))
                    .map(|(cmd, _)| ChromeAction::ContextCommand(*cmd)),
                (false, Some(i)) => Some(ChromeAction::RunMainMenu(i)),
                _ => None,
            };
            ui.hover_action = next_action;
        });
        request_redraw(parent);
        true
    }

    unsafe fn post_action_refresh(hwnd: win32::HWND, sync_url: bool) {
        if sync_url {
            let om = edit_hwnd(0);
            // 聚焦态 Omnibox 不覆盖用户输入与选区（由未聚焦帧同步统一处理 URL 文本）。
            if om.is_null() || win32::GetFocus() != om {
                if let Some(ws) = workspace_ptr(hwnd) {
                    sync_omnibox_url(ws);
                }
            }
        }
        request_redraw(hwnd);
    }

    unsafe fn handle_omnibox_change(hwnd: win32::HWND) {
        if SYNCING_OMNIBOX.with(|s| s.get()) {
            return;
        }
        let om = edit_hwnd(0);
        let text = window_text(om);
        let sugs = match workspace_ptr(hwnd) {
            Some(ws) => ws.omnibox_suggestions(&text),
            None => Vec::new(),
        };
        UI_STATE.with(|u| {
            let mut ui = u.borrow_mut();
            ui.suggestions = sugs;
            ui.selected_suggestion = None;
            ui.omnibox_active = true;
        });
        request_redraw(hwnd);
    }

    /// 提交 Omnibox 文本或所选建议：统一调用 `ws.open_omnibox` —— 建议项 `s.detail`
    /// 可能是 URL，也可能是搜索词；`open_omnibox` 内部按 `classify_omnibox_input` 分类
    /// （含 `.` 或 scheme 的走导航，无 `.` 的单词查询走本地搜索 `about:search`），
    /// 因此 URL 与搜索词建议都可安全传 `s.detail`。
    unsafe fn submit_omnibox(
        hwnd: win32::HWND,
        ws: &mut BrowserWorkspace,
        input: &str,
        suggestion_idx: Option<usize>,
    ) {
        let chosen = suggestion_idx
            .and_then(|i| UI_STATE.with(|u| u.borrow().suggestions.get(i).cloned()))
            .map(|s| s.detail);
        let target = chosen.unwrap_or_else(|| input.to_string());
        match ws.open_omnibox(&target) {
            Ok(()) => {
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.clear_suggestions();
                    ui.omnibox_active = false;
                    ui.context_menu = None;
                    ui.main_menu = None;
                });
                win32::SetFocus(hwnd);
                sync_omnibox_url(ws);
                request_redraw(hwnd);
            }
            Err(err) => {
                let short: String = err.chars().take(40).collect();
                set_toast(hwnd, &format!("Open failed: {short}"));
                request_redraw(hwnd);
            }
        }
    }

    unsafe fn call_prev_edit(
        prev: isize,
        hwnd: win32::HWND,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        if prev != 0 {
            let proc_fn: win32::WNDPROC = transmute(prev);
            win32::CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam)
        } else {
            win32::DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }

    unsafe extern "system" fn edit_proc(
        hwnd: win32::HWND,
        msg: win32::UINT,
        wparam: win32::WPARAM,
        lparam: win32::LPARAM,
    ) -> win32::LRESULT {
        let om_raw = EDITS.with(|e| e.borrow()[0]);
        let is_omnibox = hwnd as isize == om_raw && om_raw != 0;
        let prev = if is_omnibox {
            OMNIBOX_PREV_PROC.load(Ordering::SeqCst)
        } else {
            FIND_PREV_PROC.load(Ordering::SeqCst)
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            if msg == win32::WM_MOUSEWHEEL {
                // Ctrl+滚轮在 EDIT 上悬停时也执行缩放并消费；非 Ctrl 滚轮交还原生 EDIT。
                if key_down(VK_CONTROL) {
                    let parent = win32::GetParent(hwnd);
                    if !parent.is_null() {
                        handle_mousewheel(parent, wparam, true);
                    }
                    return Some(0);
                }
                return None;
            }
            if is_omnibox {
                omnibox_edit_msg(hwnd, msg, wparam, lparam, prev)
            } else {
                find_edit_msg(hwnd, msg, wparam, lparam, prev)
            }
        }));
        match result {
            Ok(Some(code)) => code,
            _ => call_prev_edit(prev, hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn omnibox_edit_msg(
        hwnd: win32::HWND,
        msg: u32,
        wparam: usize,
        lparam: isize,
        prev: isize,
    ) -> Option<isize> {
        match msg {
            win32::WM_KEYDOWN => {
                let parent = win32::GetParent(hwnd);
                if !parent.is_null() && handle_menu_keyboard(parent, wparam) {
                    return Some(0);
                }
                if wparam == VK_RETURN {
                    if !parent.is_null() {
                        if let Some(ws) = workspace_ptr(parent) {
                            let text = window_text(hwnd);
                            let selected = UI_STATE.with(|u| u.borrow().selected_suggestion);
                            submit_omnibox(parent, ws, &text, selected);
                        }
                    }
                    return Some(0);
                }
                if wparam == VK_UP || wparam == VK_DOWN {
                    let moved = UI_STATE.with(|u| {
                        let mut ui = u.borrow_mut();
                        let next = step_suggestion_selection(
                            ui.selected_suggestion,
                            ui.suggestions.len(),
                            wparam == VK_DOWN,
                        );
                        if next.is_some() {
                            ui.selected_suggestion = next;
                            ui.omnibox_active = true;
                            true
                        } else {
                            false
                        }
                    });
                    if moved {
                        if !parent.is_null() {
                            request_redraw(parent);
                        }
                        return Some(0);
                    }
                }
                if wparam == VK_ESCAPE {
                    if !parent.is_null() && !dismiss_top_esc_layer(parent) {
                        UI_STATE.with(|u| {
                            let mut ui = u.borrow_mut();
                            ui.clear_suggestions();
                            ui.omnibox_active = false;
                        });
                        if let Some(ws) = workspace_ptr(parent) {
                            sync_omnibox_url(ws);
                        }
                        win32::SetFocus(parent);
                        request_redraw(parent);
                    }
                    return Some(0);
                }
                if wparam == 0x4C && key_down(VK_CONTROL) {
                    // Omnibox 内 Ctrl+L：全选当前文本并确保建议下拉打开。
                    win32::SendMessageW(hwnd, win32::EM_SETSEL, 0, -1);
                    if !parent.is_null() {
                        if let Some(ws) = workspace_ptr(parent) {
                            let text = window_text(hwnd);
                            let sugs = ws.omnibox_suggestions(&text);
                            UI_STATE.with(|u| {
                                let mut ui = u.borrow_mut();
                                ui.suggestions = sugs;
                                ui.selected_suggestion = None;
                                ui.omnibox_active = true;
                            });
                        }
                        request_redraw(parent);
                    }
                    return Some(0);
                }
                // 未被菜单或建议接管的裸方向键（含 Shift+方向键选区）直接返回 None，
                // 由 `edit_proc` 调 `call_prev_edit` 交还原生 EDIT，不进入 `handle_accel`。
                let menu_open = UI_STATE.with(|u| {
                    let ui = u.borrow();
                    ui.context_menu.is_some() || ui.main_menu.is_some()
                });
                let suggestions_visible = UI_STATE.with(|u| !u.borrow().suggestions.is_empty());
                let key_handles_suggestion =
                    suggestions_visible && matches!(wparam, VK_UP | VK_DOWN);
                if arrow_key_returns_to_edit(
                    true,
                    wparam,
                    key_down(VK_CONTROL),
                    key_down(VK_MENU),
                    menu_open,
                    key_handles_suggestion,
                ) {
                    return None;
                }
                if !parent.is_null() && handle_accel(parent, wparam, FocusKind::Omnibox) {
                    return Some(0);
                }
                None
            }
            WM_SYSKEYDOWN => {
                let parent = win32::GetParent(hwnd);
                if !parent.is_null() && handle_accel(parent, wparam, FocusKind::Omnibox) {
                    Some(0)
                } else {
                    None
                }
            }
            WM_SETFOCUS => {
                let ret = call_prev_edit(prev, hwnd, msg, wparam, lparam);
                UI_STATE.with(|u| u.borrow_mut().omnibox_active = true);
                let parent = win32::GetParent(hwnd);
                if !parent.is_null() {
                    request_redraw(parent);
                }
                Some(ret)
            }
            WM_KILLFOCUS => {
                // 点击建议行发生在 KILLFOCUS 之后：此处绝不能清空建议或 omnibox_active。
                let ret = call_prev_edit(prev, hwnd, msg, wparam, lparam);
                let parent = win32::GetParent(hwnd);
                if !parent.is_null() {
                    request_redraw(parent);
                }
                Some(ret)
            }
            _ => None,
        }
    }

    unsafe fn find_edit_msg(
        hwnd: win32::HWND,
        msg: u32,
        wparam: usize,
        lparam: isize,
        prev: isize,
    ) -> Option<isize> {
        let parent = win32::GetParent(hwnd);
        match msg {
            win32::WM_KEYDOWN => {
                if !parent.is_null() && handle_menu_keyboard(parent, wparam) {
                    return Some(0);
                }
                if wparam == VK_RETURN {
                    if let Some(ws) = workspace_ptr(parent) {
                        if key_down(VK_SHIFT) {
                            ws.find_prev();
                        } else {
                            ws.find_next();
                        }
                    }
                    if !parent.is_null() {
                        request_redraw(parent);
                    }
                    return Some(0); // 保持焦点在查找框。
                }
                if wparam == VK_ESCAPE {
                    if !parent.is_null() && !dismiss_top_esc_layer(parent) {
                        if let Some(ws) = workspace_ptr(parent) {
                            ws.set_find_open(false);
                        }
                        win32::ShowWindow(hwnd, SW_HIDE);
                        win32::SetFocus(parent);
                        request_redraw(parent);
                    }
                    return Some(0);
                }
                let menu_open = UI_STATE.with(|u| {
                    let ui = u.borrow();
                    ui.context_menu.is_some() || ui.main_menu.is_some()
                });
                if arrow_key_returns_to_edit(
                    true,
                    wparam,
                    key_down(VK_CONTROL),
                    key_down(VK_MENU),
                    menu_open,
                    false,
                ) {
                    // 裸方向键交还原生查找 EDIT（移动光标/选区），不滚网页、不旋转相机。
                    return None;
                }
                if !parent.is_null() && handle_accel(parent, wparam, FocusKind::FindEdit) {
                    return Some(0);
                }
                // 文本变更统一由原生 EDIT 发出的 EN_CHANGE（WM_COMMAND）驱动实时查找，
                // 同时覆盖剪切/粘贴/撤销/退格/Delete/IME 上屏，且不重复重算。
                None
            }
            WM_SETFOCUS => {
                let ret = call_prev_edit(prev, hwnd, msg, wparam, lparam);
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.omnibox_active = false;
                    ui.clear_suggestions();
                });
                if !parent.is_null() {
                    request_lazy_redraw(parent);
                }
                Some(ret)
            }
            WM_SYSKEYDOWN => {
                if !parent.is_null() && handle_accel(parent, wparam, FocusKind::FindEdit) {
                    Some(0)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    unsafe fn live_update_find(edit: win32::HWND, parent: win32::HWND) {
        if parent.is_null() {
            return;
        }
        let text = window_text(edit);
        if let Some(ws) = workspace_ptr(parent) {
            ws.set_find_query(&text);
        }
        request_redraw(parent);
    }

    fn chrome_hit(x: i32, y: i32) -> Option<ChromeAction> {
        LAST_CHROME_OVERLAY.with(|o| o.borrow().as_ref().and_then(|ov| hit_test_chrome(ov, x, y)))
    }

    unsafe fn link_url_at_client(hwnd: win32::HWND, x: i32, y: i32) -> Option<String> {
        let vp = LAST_CHROME_OVERLAY.with(|o| o.borrow().as_ref().map(|ov| ov.viewport));
        let scene_ov = LAST_SCENE_OVERLAY.with(|s| s.borrow().clone());
        let (Some(vp), Some(scene_ov)) = (vp, scene_ov) else {
            return None;
        };
        if !vp.contains(x, y) {
            return None;
        }
        let (u, v) = scene3d::map_quad_point(
            ((x - vp.x) as f32, (y - vp.y) as f32),
            scene_ov.page_quad_screen,
        )?;
        workspace_ptr(hwnd)?.link_at_texture(u * PAGE_TEX_W as f32, v * PAGE_TEX_H as f32)
    }

    unsafe fn on_mouse_move(hwnd: win32::HWND, lparam: win32::LPARAM) {
        let (x, y) = lparam_xy(lparam);
        let need_track = UI_STATE.with(|u| !u.borrow().mouse_tracking);
        if need_track {
            let mut tme = win32::TRACKMOUSEEVENT {
                cbSize: size_of::<win32::TRACKMOUSEEVENT>() as u32,
                dwFlags: 1, // TME_LEAVE
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            win32::TrackMouseEvent(&mut tme);
            UI_STATE.with(|u| u.borrow_mut().mouse_tracking = true);
        }
        let action = chrome_hit(x, y);
        let hover_url = if action.is_some() {
            None
        } else {
            let vp = LAST_CHROME_OVERLAY.with(|o| o.borrow().as_ref().map(|ov| ov.viewport));
            let scene_ov = LAST_SCENE_OVERLAY.with(|s| s.borrow().clone());
            match (vp, scene_ov, workspace_ptr(hwnd)) {
                (Some(vp), Some(so), Some(ws)) if vp.contains(x, y) => scene3d::map_quad_point(
                    ((x - vp.x) as f32, (y - vp.y) as f32),
                    so.page_quad_screen,
                )
                .and_then(|(u, v)| {
                    ws.link_at_texture(u * PAGE_TEX_W as f32, v * PAGE_TEX_H as f32)
                }),
                _ => None,
            }
        };
        let changed = UI_STATE.with(|u| {
            let mut ui = u.borrow_mut();
            let changed = ui.hover_action != action || ui.hover_url != hover_url;
            ui.hover_action = action;
            ui.hover_url = hover_url;
            changed
        });
        if changed {
            request_lazy_redraw(hwnd);
        }
    }

    unsafe fn on_lbutton_up(hwnd: win32::HWND, lparam: win32::LPARAM) {
        let (x, y) = lparam_xy(lparam);
        let action = chrome_hit(x, y);
        UI_STATE.with(|u| u.borrow_mut().pressed = None);

        // 1. 菜单打开时优先处理菜单关闭逻辑。
        let menu_open = UI_STATE.with(|u| {
            let ui = u.borrow();
            ui.context_menu.is_some() || ui.main_menu.is_some()
        });
        if menu_open {
            let is_menu_action = matches!(
                action,
                Some(ChromeAction::ContextCommand(_)) | Some(ChromeAction::RunMainMenu(_))
            );
            UI_STATE.with(|u| {
                let mut ui = u.borrow_mut();
                ui.context_menu = None;
                ui.main_menu = None;
            });
            if !is_menu_action {
                // 纯关闭菜单点击，不触发下方按钮或页面。
                request_redraw(hwnd);
                return;
            }
        }

        // 2. 建议下拉打开时：选中项直接执行；点其他位置关闭下拉并继续分发。
        let sugg_open = UI_STATE.with(|u| {
            let ui = u.borrow();
            ui.omnibox_active && !ui.suggestions.is_empty()
        });
        if sugg_open {
            if let Some(ChromeAction::SelectSuggestion(i)) = action {
                // 必须在清空前克隆建议详情。
                let detail =
                    UI_STATE.with(|u| u.borrow().suggestions.get(i).map(|s| s.detail.clone()));
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.clear_suggestions();
                    ui.omnibox_active = false;
                });
                if let (Some(d), Some(ws)) = (detail, workspace_ptr(hwnd)) {
                    if ws.open_omnibox(&d).is_ok() {
                        sync_omnibox_url(ws);
                    }
                }
                win32::SetFocus(hwnd);
                request_redraw(hwnd);
                return;
            } else {
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.clear_suggestions();
                    ui.omnibox_active = false;
                });
            }
        }

        match action {
            Some(a) => {
                if let Some(ws) = workspace_ptr(hwnd) {
                    if !execute_chrome_action(hwnd, ws, &a) {
                        return;
                    }
                }
                post_action_refresh(hwnd, true);
            }
            None => viewport_primary_click(hwnd, x, y, key_down(VK_CONTROL)),
        }
    }

    unsafe fn viewport_primary_click(hwnd: win32::HWND, x: i32, y: i32, ctrl: bool) {
        let vp = LAST_CHROME_OVERLAY.with(|o| o.borrow().as_ref().map(|ov| ov.viewport));
        let scene_ov = LAST_SCENE_OVERLAY.with(|s| s.borrow().clone());
        if let (Some(vp), Some(so)) = (vp, scene_ov) {
            if vp.contains(x, y) {
                let (fx, fy) = ((x - vp.x) as f32, (y - vp.y) as f32);
                if let Some(target) = scene3d::scene_click_target(&so, fx, fy) {
                    let mut handled_ctrl = false;
                    if ctrl {
                        if let SceneClickTarget::PageUv(u, v) = target {
                            let link = workspace_ptr(hwnd).and_then(|ws| {
                                ws.link_at_texture(u * PAGE_TEX_W as f32, v * PAGE_TEX_H as f32)
                            });
                            if let Some(url) = link {
                                if let Some(ws) = workspace_ptr(hwnd) {
                                    let _ = ws.open_in_new_tab(&url, true); // 后台标签打开
                                }
                                handled_ctrl = true;
                            }
                        }
                    }
                    if !handled_ctrl {
                        if let Some(ws) = workspace_ptr(hwnd) {
                            dispatch_scene_click(ws, &so, target);
                        }
                    }
                }
            }
        }
        UI_STATE.with(|u| u.borrow_mut().omnibox_active = false);
        if let Some(ws) = workspace_ptr(hwnd) {
            sync_omnibox_url(ws);
        }
        win32::SetFocus(hwnd);
        request_redraw(hwnd);
    }

    unsafe fn on_mbutton_down(hwnd: win32::HWND, lparam: win32::LPARAM) {
        let (x, y) = lparam_xy(lparam);
        let menu_open = UI_STATE.with(|u| {
            let ui = u.borrow();
            ui.context_menu.is_some() || ui.main_menu.is_some()
        });
        if menu_open {
            UI_STATE.with(|u| {
                let mut ui = u.borrow_mut();
                ui.context_menu = None;
                ui.main_menu = None;
                ui.hover_action = None;
            });
            request_redraw(hwnd);
            return;
        }
        let hit = chrome_hit(x, y);
        if let Some(i) = middle_click_close_tab_target(menu_open, hit.as_ref()) {
            if let Some(ws) = workspace_ptr(hwnd) {
                ws.close_tab(i);
                clear_overlays_for_nav(hwnd);
                sync_omnibox_url(ws);
            }
            request_redraw(hwnd);
        } else if matches!(hit, Some(ChromeAction::MenuSurface)) {
            // 建议卡片空白处的中键只消费事件，不透传到底层页面链接。
        } else {
            let mut opened = false;
            if let Some(url) = link_url_at_client(hwnd, x, y) {
                if let Some(ws) = workspace_ptr(hwnd) {
                    opened = ws.open_in_new_tab(&url, true).is_ok();
                }
            }
            if opened {
                request_redraw(hwnd);
            }
        }
    }

    unsafe fn on_rbutton_down(hwnd: win32::HWND, lparam: win32::LPARAM) {
        let (x, y) = lparam_xy(lparam);
        let mut target = ContextTarget::default();
        if let Some(ws) = workspace_ptr(hwnd) {
            target.next_space_index = if ws.space_count() > 0 {
                (ws.active_index() + 1) % ws.space_count()
            } else {
                0
            };
            match chrome_hit(x, y) {
                Some(ChromeAction::OpenBookmark(id)) | Some(ChromeAction::RemoveBookmark(id)) => {
                    target.bookmark_index = Some(id);
                }
                _ => {
                    target.link_url = link_url_at_client(hwnd, x, y);
                    if let Some(url) = &target.link_url {
                        target.link_label = Some(url.clone());
                    }
                }
            }
            let items = build_context_menu_items(ws, &target);
            UI_STATE.with(|u| {
                let mut ui = u.borrow_mut();
                ui.context_target = target;
                ui.context_menu = Some(ContextMenuView { x, y, items });
                ui.main_menu = None;
                ui.suggestions.clear();
                ui.omnibox_active = false;
            });
        }
        request_redraw(hwnd);
    }

    /// 返回 `false` 表示窗口已被销毁（调用方不得再刷新或触碰 `hwnd`）。
    unsafe fn execute_chrome_action(
        hwnd: win32::HWND,
        ws: &mut BrowserWorkspace,
        action: &ChromeAction,
    ) -> bool {
        match action {
            ChromeAction::MinimizeWindow => {
                win32::ShowWindow(hwnd, SW_MINIMIZE);
            }
            ChromeAction::ToggleMaximizeWindow => {
                if win32::IsZoomed(hwnd) != 0 {
                    win32::ShowWindow(hwnd, SW_RESTORE);
                } else {
                    win32::ShowWindow(hwnd, SW_MAXIMIZE);
                }
            }
            ChromeAction::CloseWindow => {
                win32::DestroyWindow(hwnd);
                return false;
            }
            ChromeAction::SelectTab(i) => {
                ws.select_tab(*i);
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::CloseTab(i) => {
                ws.close_tab(*i);
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::NewTab => {
                let _ = ws.new_tab(None);
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::Back => {
                let _ = ws.go_back();
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::Forward => {
                let _ = ws.go_forward();
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::Reload => {
                let _ = ws.reload();
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::Home => {
                let _ = ws.go_home();
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::FocusOmnibox => {
                let text = window_text(edit_hwnd(0));
                let sugs = ws.omnibox_suggestions(&text);
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.suggestions = sugs;
                    ui.selected_suggestion = None;
                    ui.omnibox_active = true;
                    ui.main_menu = None;
                    ui.context_menu = None;
                });
                focus_omnibox(true);
            }
            ChromeAction::GoOmnibox => {
                let text = window_text(edit_hwnd(0));
                let selected = UI_STATE.with(|u| u.borrow().selected_suggestion);
                submit_omnibox(hwnd, ws, &text, selected);
            }
            ChromeAction::ToggleBookmark => {
                let msg = bookmark_toggle_feedback(ws);
                set_toast(hwnd, msg);
            }
            ChromeAction::OpenBookmark(id) => {
                let _ = ws.open_bookmark(*id);
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::RemoveBookmark(id) => {
                ws.remove_bookmark(*id);
            }
            ChromeAction::ZoomIndicator | ChromeAction::OpenMainMenu => {
                let (was_open, vis) = UI_STATE.with(|u| {
                    let ui = u.borrow();
                    (ui.main_menu.is_some(), ui.bookmarks_bar_visible)
                });
                let new_menu = if was_open {
                    None
                } else {
                    Some(build_main_menu_items(ws, vis))
                };
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.main_menu = new_menu;
                    ui.context_menu = None;
                    ui.clear_suggestions();
                    ui.omnibox_active = false;
                });
            }
            ChromeAction::ToggleFindBar => {
                let open = !ws.find_open();
                ws.set_find_open(open);
                if open {
                    focus_find_select_all(ws);
                } else {
                    win32::SetFocus(hwnd);
                }
            }
            ChromeAction::FindNext => {
                ws.find_next();
            }
            ChromeAction::FindPrev => {
                ws.find_prev();
            }
            ChromeAction::CloseFindBar => {
                ws.set_find_open(false);
                win32::SetFocus(hwnd);
            }
            ChromeAction::ToggleBookmarksBar => {
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.bookmarks_bar_visible = !ui.bookmarks_bar_visible;
                });
            }
            ChromeAction::SelectSuggestion(i) => {
                let target = UI_STATE.with(|u| u.borrow().suggestions.get(*i).cloned());
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.clear_suggestions();
                    ui.omnibox_active = false;
                });
                if let Some(s) = target {
                    // 与 Omnibox Enter 一致：detail 为 URL 或搜索词，open_omnibox 负责分类。
                    if ws.open_omnibox(&s.detail).is_ok() {
                        win32::SetFocus(hwnd);
                    }
                }
            }
            ChromeAction::RunMainMenu(i) => {
                let was_find_open = ws.find_open();
                let (is_find_item, is_new_tab) = menu_index_flags(*i);
                // 先关闭菜单并释放 RefCell 借用，再执行菜单命令。
                let mut vis = UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    let v = ui.bookmarks_bar_visible;
                    ui.main_menu = None;
                    ui.context_menu = None;
                    v
                });
                let toggled = run_main_menu_index(ws, *i, &mut vis);
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.bookmarks_bar_visible = vis;
                    if toggled {
                        ui.suggestions.clear();
                    }
                });
                if is_find_item || (!was_find_open && ws.find_open()) {
                    focus_find_select_all(ws);
                } else if is_new_tab {
                    focus_omnibox(true);
                }
            }
            ChromeAction::ContextCommand(cmd) => {
                let ctx = UI_STATE.with(|u| u.borrow().context_target.clone());
                UI_STATE.with(|u| {
                    u.borrow_mut().context_menu = None;
                });
                let mut copied: Option<String> = None;
                dispatch_context_command(ws, *cmd, &ctx, &mut copied);
                if let Some(url) = copied {
                    if write_clipboard_text(hwnd, &url) {
                        set_toast(hwnd, "Link URL copied");
                    } else {
                        set_toast(hwnd, "Clipboard copy failed");
                    }
                }
                if *cmd == ContextCommand::FindInPage {
                    focus_find_select_all(ws);
                }
            }
            ChromeAction::SelectSpace(i) => {
                ws.select_space(*i);
                clear_overlays_for_nav(hwnd);
            }
            ChromeAction::ToggleDrawer => {
                UI_STATE.with(|u| {
                    let mut ui = u.borrow_mut();
                    ui.drawer_open = !ui.drawer_open;
                });
            }
            ChromeAction::PinBadge(i) => {
                let _ = ws.activate_pin_at(*i);
            }
            ChromeAction::ResetCamera => {
                set_camera(0.10, 0.08);
            }
            ChromeAction::MenuSurface => {
                win32::SetFocus(hwnd);
            }
        }
        // NewTab 在 action 后聚焦 Omnibox 并全选 URL 文本（需 URL 同步后再选）。
        if matches!(action, ChromeAction::NewTab) {
            sync_omnibox_url(ws);
            focus_omnibox(true);
        }
        true
    }

    unsafe fn clear_overlays_for_nav(hwnd: win32::HWND) {
        UI_STATE.with(|u| {
            let mut ui = u.borrow_mut();
            ui.context_menu = None;
            ui.main_menu = None;
            ui.clear_suggestions();
            ui.omnibox_active = false;
        });
        win32::SetFocus(hwnd);
    }

    fn menu_index_flags(index: usize) -> (bool, bool) {
        match MAIN_MENU_ORDER.get(index).copied().flatten() {
            Some(MenuCommand::FindInPage) => (true, false),
            Some(MenuCommand::NewTab) => (false, true),
            _ => (false, false),
        }
    }

    fn blend_find_highlights(page: &mut [u8], rects: &[(f32, f32, f32, f32, bool)]) {
        if page.len() < PAGE_TEX_W * PAGE_TEX_H * 4 {
            return;
        }
        let tw = PAGE_TEX_W as i32;
        let th = PAGE_TEX_H as i32;
        for &(rx, ry, rw, rh, current) in rects {
            if !rx.is_finite() || !ry.is_finite() || !rw.is_finite() || !rh.is_finite() {
                continue;
            }
            let x0 = (rx.floor().max(0.0).min(tw as f32)) as i32;
            let y0 = (ry.floor().max(0.0).min(th as f32)) as i32;
            let x1 = ((rx + rw).ceil().max(0.0).min(tw as f32)) as i32;
            let y1 = ((ry + rh).ceil().max(0.0).min(th as f32)) as i32;
            if x1 - x0 < 2 || y1 - y0 < 2 {
                continue;
            }
            let thick = if current { 3 } else { 2 };
            let bcol = if current {
                (230u32, 80u32, 10u32)
            } else {
                (210u32, 140u32, 0u32)
            };
            // 非当前混合 25% 琥珀，当前混合 40% 亮黄。
            let (fill_col, fnum, fden) = if current {
                ((255u32, 230u32, 40u32), 4u32, 10u32)
            } else {
                ((255u32, 196u32, 40u32), 1u32, 4u32)
            };
            for py in y0..y1 {
                for px in x0..x1 {
                    let border = px - x0 < thick
                        || x1 - 1 - px < thick
                        || py - y0 < thick
                        || y1 - 1 - py < thick;
                    let off = ((py as usize) * PAGE_TEX_W + px as usize) * 4;
                    if border {
                        page[off] = bcol.2 as u8;
                        page[off + 1] = bcol.1 as u8;
                        page[off + 2] = bcol.0 as u8;
                    } else {
                        for (k, fc) in [fill_col.2, fill_col.1, fill_col.0].iter().enumerate() {
                            let old = u32::from(page[off + k]);
                            page[off + k] = (old * (fden - fnum) / fden + fc * fnum / fden) as u8;
                        }
                    }
                    page[off + 3] = 255;
                }
            }
        }
    }

    unsafe fn render_frame(hwnd: win32::HWND, hdc: win32::HDC) {
        let mut rc: win32::RECT = zeroed();
        win32::GetClientRect(hwnd, &mut rc);
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        if w <= 0 || h <= 0 || w > 8192 || h > 8192 {
            return;
        }
        let Some(ws) = workspace_ptr(hwnd) else {
            return;
        };
        let ui = UI_STATE.with(|u| u.borrow().clone());

        let mut page_bgra = render_page_texture_gdi(ws.active_session(), PAGE_TEX_W, PAGE_TEX_H)
            .unwrap_or_else(|| ws.render_active_page_bgra(PAGE_TEX_W, PAGE_TEX_H));
        let highlights = ws.find_texture_rects();
        blend_find_highlights(&mut page_bgra, &highlights);

        let current_url = ws.active_session().current_url().to_string();
        let tab_info = ws.tabs_info(ws.active_index());
        let mut tabs: Vec<TabChip> = tab_info
            .iter()
            .enumerate()
            .map(|(idx, info)| TabChip {
                title: if info.title.trim().is_empty() {
                    "New Tab".to_string()
                } else {
                    info.title.clone()
                },
                active: idx == ws.active_tab_index(),
            })
            .collect();
        if tabs.is_empty() {
            tabs.push(TabChip {
                title: "New Tab".to_string(),
                active: true,
            });
        }
        let spaces: Vec<SpaceChip> = ws
            .sessions()
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let id = super::super::contract::SPACE_IDS
                    .get(i)
                    .copied()
                    .unwrap_or("space-?");
                SpaceChip {
                    label: format!("S{} {}", i + 1, id.trim_start_matches("space-")),
                    control: s.control_label().to_string(),
                    active: i == ws.active_index(),
                    tabs: ws.tab_count(i),
                }
            })
            .collect();
        let bookmarks: Vec<BookmarkChip> = ws
            .bookmarks()
            .iter()
            .enumerate()
            .map(|(idx, b)| BookmarkChip {
                id: idx,
                title: b.title.clone(),
                url: b.url.clone(),
            })
            .collect();
        let suggestions = if ui.omnibox_active {
            ui.suggestions
                .iter()
                .map(|s| SuggestionItem {
                    title: s.title.clone(),
                    detail: s.detail.clone(),
                    kind: s.kind.clone(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let om = edit_hwnd(0);
        let hint_source = if ui.omnibox_active && !om.is_null() {
            window_text(om)
        } else {
            current_url.clone()
        };
        let scheme_hint = scheme_hint_for(&hint_source);
        let status_line = match ws.last_error() {
            Some(err) if !err.is_empty() => format!(
                "HTTP {} | links {} | interactive {} | err: {}",
                ws.active_session().status(),
                ws.active_session().link_count(),
                ws.active_session().interactive_count(),
                err
            ),
            _ => format!(
                "HTTP {} | links {} | interactive {} | gen {}",
                ws.active_session().status(),
                ws.active_session().link_count(),
                ws.active_session().interactive_count(),
                ws.active_session().generation()
            ),
        };
        let page_title = ws.active_session().title().to_string();
        let main_menu = if ui.main_menu.is_some() {
            Some(build_main_menu_items(ws, ui.bookmarks_bar_visible))
        } else {
            None
        };
        let context_menu = ui.context_menu.as_ref().map(|cm| ContextMenuView {
            x: cm.x,
            y: cm.y,
            items: build_context_menu_items(ws, &ui.context_target),
        });

        let view = ChromeViewState {
            window_title: format!("XINGTIAN — {}", page_title),
            page_title,
            tabs,
            active_tab: ws.active_tab_index(),
            spaces,
            url_text: current_url,
            omnibox_focused: ui.omnibox_active,
            scheme_hint,
            can_back: ws.active_session().can_go_back(),
            can_forward: ws.active_session().can_go_forward(),
            bookmarked: ws.is_bookmarked_current(),
            zoom_percent: ws.zoom_percent(),
            bookmarks_bar_visible: ui.bookmarks_bar_visible,
            bookmarks,
            find_open: ws.find_open(),
            find_total: ws.find_matches_count(),
            find_current: ws.find_current_ordinal(),
            suggestions,
            selected_suggestion: if ui.omnibox_active {
                ui.selected_suggestion
            } else {
                None
            },
            main_menu,
            context_menu,
            hover_hint: ui.hover_url.clone(),
            toast: ui.toast.clone(),
            drawer_open: ui.drawer_open,
            drawer_log_lines: ws.log_lines().into_iter().take(MAX_LOG_LINES).collect(),
            pins: ws
                .pins()
                .iter()
                .map(|p| (p.reference.clone(), p.label.clone()))
                .collect(),
            status_line,
            owner_label: format!(
                "{} epoch {}",
                ws.active_session().control_label(),
                ws.epoch()
            ),
            banner: BROWSER_BANNER.to_string(),
            find_highlights_vp: Vec::new(),
            hovered_action: ui.hover_action.clone(),
            pressed_action: ui.pressed.clone(),
        };
        // 先纯几何测出精确 viewport 尺寸（省去一整遍软件界面像素绘制），再渲染 3D 并合成整窗帧。
        let wu = w as usize;
        let hu = h as usize;
        let vp0 = toon_chrome::viewport_rect_for_size(wu, hu, &view);
        let vw = vp0.w.max(1);
        let vh = vp0.h.max(1);
        let (yaw, pitch) = camera();
        let (scene_bgra, scene_overlay) = scene3d::render_browser_scene(
            ws,
            &page_bgra,
            PAGE_TEX_W,
            PAGE_TEX_H,
            yaw,
            pitch,
            vw as usize,
            vh as usize,
        );
        LAST_SCENE_OVERLAY.with(|s| *s.borrow_mut() = Some(scene_overlay));
        let (frame_bgra, chrome_overlay, texts) =
            toon_chrome::render_toon_chrome(wu, hu, &scene_bgra, &view);
        LAST_CHROME_OVERLAY.with(|o| *o.borrow_mut() = Some(chrome_overlay.clone()));

        position_and_sync_edits(hwnd, ws, &view, &chrome_overlay);

        let mut bmi: win32::BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<win32::BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = win32::BI_RGB;

        let mem_dc = win32::CreateCompatibleDC(hdc);
        if mem_dc.is_null() {
            return;
        }
        let mut bits: *mut c_void = null_mut();
        let bitmap = win32::CreateDIBSection(
            mem_dc,
            &bmi,
            win32::DIB_RGB_COLORS,
            &mut bits,
            null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                win32::DeleteObject(bitmap as win32::HGDIOBJ);
            }
            win32::DeleteDC(mem_dc);
            return;
        }
        let old_bitmap = win32::SelectObject(mem_dc, bitmap as win32::HGDIOBJ);
        let expected = (w as usize) * (h as usize) * 4;
        if frame_bgra.len() >= expected {
            copy_nonoverlapping(frame_bgra.as_ptr(), bits as *mut u8, expected);
        }

        let face = win32::to_wide("Microsoft YaHei");
        let mut fonts: BTreeMap<(i32, bool, bool, bool), win32::HFONT> = BTreeMap::new();
        let mut original_font: win32::HFONT = null_mut();
        for t in &texts {
            if t.clip.w <= 0 || t.clip.h <= 0 {
                continue;
            }
            let key = (t.size, t.bold, t.italic, t.underline);
            if let Entry::Vacant(vacant) = fonts.entry(key) {
                let font = win32::CreateFontW(
                    -t.size,
                    0,
                    0,
                    0,
                    if t.bold {
                        win32::FW_BOLD
                    } else {
                        win32::FW_NORMAL
                    },
                    if t.italic { 1 } else { 0 },
                    if t.underline { 1 } else { 0 },
                    0,
                    win32::DEFAULT_CHARSET,
                    win32::OUT_DEFAULT_PRECIS,
                    win32::CLIP_DEFAULT_PRECIS,
                    win32::DEFAULT_QUALITY,
                    win32::DEFAULT_PITCH,
                    face.as_ptr(),
                );
                if !font.is_null() {
                    vacant.insert(font);
                }
            }
            if let Some(font) = fonts.get(&key) {
                let prev = win32::SelectObject(mem_dc, *font as win32::HGDIOBJ);
                if original_font.is_null() && !prev.is_null() {
                    original_font = prev as win32::HFONT;
                }
                win32::SetTextColor(mem_dc, colorref(t.color));
                win32::SetBkMode(mem_dc, win32::TRANSPARENT);
                let clip = win32::RECT {
                    left: t.clip.x,
                    top: t.clip.y,
                    right: t.clip.right(),
                    bottom: t.clip.bottom(),
                };
                let wide = win32::to_wide(&t.text);
                win32::ExtTextOutW(
                    mem_dc,
                    t.x,
                    t.y,
                    ETO_CLIPPED,
                    &clip,
                    wide.as_ptr(),
                    wide.len().saturating_sub(1) as u32,
                    null(),
                );
            }
        }
        win32::BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, win32::SRCCOPY);

        if !original_font.is_null() {
            win32::SelectObject(mem_dc, original_font as win32::HGDIOBJ);
        }
        for font in fonts.into_values() {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
        if !old_bitmap.is_null() {
            win32::SelectObject(mem_dc, old_bitmap);
        }
        win32::DeleteObject(bitmap as win32::HGDIOBJ);
        win32::DeleteDC(mem_dc);
    }

    unsafe fn position_and_sync_edits(
        hwnd: win32::HWND,
        ws: &BrowserWorkspace,
        view: &ChromeViewState,
        overlay: &ChromeOverlay,
    ) {
        let om = edit_hwnd(0);
        if !om.is_null() && overlay.omnibox_inner.w > 0 && overlay.omnibox_inner.h > 0 {
            let r = overlay.omnibox_inner;
            win32::MoveWindow(om, r.x, r.y, r.w, r.h, 1);
        }
        let fe = edit_hwnd(1);
        if !fe.is_null() {
            let r = overlay.find_edit_inner;
            if view.find_open && r.w > 0 && r.h > 0 {
                win32::MoveWindow(fe, r.x, r.y, r.w, r.h, 1);
                win32::ShowWindow(fe, SW_SHOW);
                if window_text(fe) != ws.find_query() {
                    set_edit_text_guarded(fe, ws.find_query());
                }
            } else {
                win32::ShowWindow(fe, SW_HIDE);
            }
        }
        // Omnibox 未聚焦时同步当前 URL；用户正在输入（聚焦态）绝不覆盖其文本。
        if !om.is_null() && win32::GetFocus() != om {
            sync_omnibox_url(ws);
        }
        let win_title = format!("{BROWSER_WINDOW_TITLE} — {}", view.page_title);
        let changed = LAST_WINDOW_TITLE.with(|t| {
            let mut cur = t.borrow_mut();
            if *cur != win_title {
                *cur = win_title.clone();
                true
            } else {
                false
            }
        });
        if changed {
            let wide = win32::to_wide(&win_title);
            win32::SetWindowTextW(hwnd, wide.as_ptr());
        }
    }

    unsafe fn gdi_fill_color(dc: win32::HDC, r: win32::RECT, color: (u8, u8, u8)) {
        let brush = win32::CreateSolidBrush(colorref(color));
        if !brush.is_null() {
            win32::FillRect(dc, &r, brush);
            win32::DeleteObject(brush as win32::HGDIOBJ);
        }
    }

    unsafe fn render_page_texture_gdi(
        session: &BrowserSession,
        tex_w: usize,
        tex_h: usize,
    ) -> Option<Vec<u8>> {
        if tex_w == 0 || tex_h == 0 {
            return None;
        }
        let mem_dc = win32::CreateCompatibleDC(null_mut());
        if mem_dc.is_null() {
            return None;
        }
        let mut bmi: win32::BITMAPINFO = zeroed();
        bmi.bmiHeader.biSize = size_of::<win32::BITMAPINFOHEADER>() as win32::DWORD;
        bmi.bmiHeader.biWidth = tex_w as i32;
        bmi.bmiHeader.biHeight = -(tex_h as i32);
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = win32::BI_RGB;

        let mut bits: *mut c_void = null_mut();
        let bitmap = win32::CreateDIBSection(
            mem_dc,
            &bmi,
            win32::DIB_RGB_COLORS,
            &mut bits,
            null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                win32::DeleteObject(bitmap as win32::HGDIOBJ);
            }
            win32::DeleteDC(mem_dc);
            return None;
        }
        let old_bitmap = win32::SelectObject(mem_dc, bitmap as win32::HGDIOBJ);

        let white = win32::GetStockObject(win32::WHITE_BRUSH) as win32::HBRUSH;
        let full = win32::RECT {
            left: 0,
            top: 0,
            right: tex_w as i32,
            bottom: tex_h as i32,
        };
        if !white.is_null() {
            win32::FillRect(mem_dc, &full, white);
        }

        let scroll_y = session.scroll_y();
        let tw = tex_w as f32;
        let th = tex_h as f32;
        let to_gdi = |x: f32, y: f32, w: f32, h: f32| -> Option<win32::RECT> {
            let x0 = x.max(0.0).min(tw);
            let y0 = y.max(0.0).min(th);
            let x1 = (x + w).max(0.0).min(tw);
            let y1 = (y + h).max(0.0).min(th);
            if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
                None
            } else {
                Some(win32::RECT {
                    left: x0.round() as i32,
                    top: y0.round() as i32,
                    right: x1.round() as i32,
                    bottom: y1.round() as i32,
                })
            }
        };

        for item in &session.layout().paint_items {
            if let PaintItem::Box {
                rect,
                background,
                border_width,
                border_color,
            } = item
            {
                let sy = rect.y - scroll_y;
                if sy + rect.h < 0.0 || sy > th {
                    continue;
                }
                if let Some(rgb) = background {
                    if let Some(gr) = to_gdi(rect.x, sy, rect.w, rect.h) {
                        gdi_fill_color(mem_dc, gr, *rgb);
                    }
                }
                if *border_width > 0.0 {
                    let t = border_width.max(1.0);
                    let strips = [
                        (rect.x, sy, rect.w, t),
                        (rect.x, sy + (rect.h - t).max(0.0), rect.w, t),
                        (rect.x, sy + t, t, (rect.h - 2.0 * t).max(0.0)),
                        (
                            rect.x + (rect.w - t).max(0.0),
                            sy + t,
                            t,
                            (rect.h - 2.0 * t).max(0.0),
                        ),
                    ];
                    for (bx, by, bw, bh) in strips {
                        if let Some(gr) = to_gdi(bx, by, bw, bh) {
                            gdi_fill_color(mem_dc, gr, *border_color);
                        }
                    }
                }
            }
        }

        let mut fonts: BTreeMap<(i32, bool, bool, bool), win32::HFONT> = BTreeMap::new();
        let mut original_font: win32::HFONT = null_mut();
        for item in &session.layout().paint_items {
            if let PaintItem::Text(run) = item {
                let y = (run.rect.y - scroll_y).round() as i32;
                if y < -80 || y > tex_h as i32 + 40 {
                    continue;
                }
                let size = (run.font_size.round() as i32).clamp(8, 72);
                let key = (size, run.bold, run.italic, run.underline);
                if let Entry::Vacant(vacant) = fonts.entry(key) {
                    let face = win32::to_wide("Segoe UI");
                    let font = win32::CreateFontW(
                        -size,
                        0,
                        0,
                        0,
                        if run.bold {
                            win32::FW_BOLD
                        } else {
                            win32::FW_NORMAL
                        },
                        if run.italic { 1 } else { 0 },
                        if run.underline { 1 } else { 0 },
                        0,
                        win32::DEFAULT_CHARSET,
                        win32::OUT_DEFAULT_PRECIS,
                        win32::CLIP_DEFAULT_PRECIS,
                        win32::DEFAULT_QUALITY,
                        win32::DEFAULT_PITCH,
                        face.as_ptr(),
                    );
                    if !font.is_null() {
                        vacant.insert(font);
                    }
                }
                if let Some(font) = fonts.get(&key) {
                    let prev = win32::SelectObject(mem_dc, *font as win32::HGDIOBJ);
                    if original_font.is_null() && !prev.is_null() {
                        original_font = prev as win32::HFONT;
                    }
                    win32::SetTextColor(mem_dc, colorref(run.color));
                    win32::SetBkMode(mem_dc, win32::TRANSPARENT);
                    let wide = win32::to_wide(&run.text);
                    win32::TextOutW(
                        mem_dc,
                        run.rect.x.round() as i32,
                        y,
                        wide.as_ptr(),
                        wide.len().saturating_sub(1) as i32,
                    );
                }
            }
        }

        let mut pixels = vec![0u8; tex_w * tex_h * 4];
        copy_nonoverlapping(bits as *const u8, pixels.as_mut_ptr(), pixels.len());

        if !original_font.is_null() {
            win32::SelectObject(mem_dc, original_font as win32::HGDIOBJ);
        }
        for font in fonts.into_values() {
            win32::DeleteObject(font as win32::HGDIOBJ);
        }
        if !old_bitmap.is_null() {
            win32::SelectObject(mem_dc, old_bitmap);
        }
        win32::DeleteObject(bitmap as win32::HGDIOBJ);
        win32::DeleteDC(mem_dc);
        Some(pixels)
    }
}

#[cfg(test)]
mod unit_browser_window_layout {
    use super::super::contract;
    use super::*;

    fn test_overlay() -> SceneOverlay {
        SceneOverlay {
            page_quad_screen: [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)],
            pin_badges: Vec::new(),
            space_cards: Vec::new(),
            dock_buttons: Vec::new(),
        }
    }

    fn find_shortcut_index(items: &[MenuItem], shortcut: &str) -> usize {
        items
            .iter()
            .position(|it| it.shortcut == shortcut)
            .expect("shortcut present in main menu")
    }

    #[test]
    fn unit_browser_banner_title_and_constants_honest() {
        assert_ne!(
            BROWSER_WINDOW_TITLE,
            "Ego-style Cartoon 3D (fixture) | NOT headless kernel"
        );
        assert!(BROWSER_BANNER.contains("NO JS"));
        assert!(BROWSER_BANNER.contains("NO TLS/HTTPS"));
        assert_ne!(BROWSER_BANNER, contract::MODE_BANNER);
        assert!(local_demo_url().starts_with("file:"));
    }

    #[test]
    fn unit_main_menu_shared_table_alignment_and_bounds() {
        let ws = BrowserWorkspace::new(None, None).expect("ws");
        let items = build_main_menu_items(&ws, true);
        assert!(
            items.len() <= 19,
            "menu rows must fit window: {}",
            items.len()
        );
        let seps = items.iter().filter(|i| i.label == "-").count();
        assert!(seps >= 3);
        let card_h = 33 + (items.len() - seps) * 28 + seps * 10;
        assert!(card_h <= 860, "menu card too tall: {card_h}");

        let mut ws_mut = BrowserWorkspace::new(None, None).expect("ws mut");
        let mut vis = true;
        for (idx, item) in items.iter().enumerate() {
            let label_before = ws_mut.active_session().current_url().to_string();
            if item.label == "-" || !item.enabled {
                assert!(!item.enabled || item.label == "-");
                assert!(
                    !run_main_menu_index(&mut ws_mut, idx, &mut vis),
                    "separator/disabled row {idx} must not run"
                );
                if item.label == "-" {
                    assert_eq!(ws_mut.active_session().current_url(), label_before);
                }
            }
        }
        assert!(!run_main_menu_index(&mut ws_mut, items.len(), &mut vis));
        assert!(!run_main_menu_index(&mut ws_mut, usize::MAX, &mut vis));
        assert!(!run_main_menu_index(&mut ws_mut, usize::MAX - 1, &mut vis));
    }

    #[test]
    fn unit_main_menu_bookmarks_bar_toggle_and_label_sync() {
        let mut ws = BrowserWorkspace::new(None, None).expect("ws");
        let items = build_main_menu_items(&ws, true);
        let idx = find_shortcut_index(&items, "Ctrl+Shift+B");
        assert_eq!(items[idx].label, "Hide Bookmarks Bar");
        let mut vis = true;
        assert!(run_main_menu_index(&mut ws, idx, &mut vis));
        assert!(!vis);
        let hidden_items = build_main_menu_items(&ws, vis);
        assert_eq!(hidden_items.len(), items.len());
        assert_eq!(hidden_items[idx].label, "Show Bookmarks Bar");
        assert!(run_main_menu_index(&mut ws, idx, &mut vis));
        assert!(vis);
    }

    #[test]
    fn unit_main_menu_zoom_reset_disabled_and_enabled_behavior() {
        let mut ws = BrowserWorkspace::new(None, None).expect("ws");
        ws.reset_zoom();
        assert_eq!(ws.zoom_percent(), 100);
        let items = build_main_menu_items(&ws, true);
        let reset_idx = find_shortcut_index(&items, "Ctrl+0");
        assert!(!items[reset_idx].enabled);
        let mut vis = true;
        assert!(!run_main_menu_index(&mut ws, reset_idx, &mut vis));
        assert_eq!(ws.zoom_percent(), 100);

        ws.zoom_in();
        assert_ne!(ws.zoom_percent(), 100);
        let items_zoomed = build_main_menu_items(&ws, true);
        assert!(items_zoomed[reset_idx].enabled);
        assert!(run_main_menu_index(&mut ws, reset_idx, &mut vis));
        assert_eq!(ws.zoom_percent(), 100);
    }

    #[test]
    fn unit_main_menu_find_handoff_and_demo_do_not_panic() {
        let mut ws = BrowserWorkspace::new(None, None).expect("ws");
        let items = build_main_menu_items(&ws, true);
        let find_idx = find_shortcut_index(&items, "Ctrl+F");
        let mut vis = true;
        assert!(run_main_menu_index(&mut ws, find_idx, &mut vis));
        assert!(run_main_menu_index(
            &mut ws,
            find_shortcut_index(&items, "Ctrl+H"),
            &mut vis
        ));

        let handoff_idx = items
            .iter()
            .position(|it| it.label == "Hand off to User")
            .expect("handoff row");
        let release_idx = items
            .iter()
            .position(|it| it.label == "Release to Agent")
            .expect("release row");
        assert!(items[handoff_idx].enabled);
        assert!(!items[release_idx].enabled);
        assert!(run_main_menu_index(&mut ws, handoff_idx, &mut vis));
        assert!(ws.owner_is_user());
        let after_handoff = build_main_menu_items(&ws, true);
        assert!(!after_handoff[handoff_idx].enabled);
        assert!(after_handoff[release_idx].enabled);
        assert!(!run_main_menu_index(&mut ws, handoff_idx, &mut vis));
        assert!(run_main_menu_index(&mut ws, release_idx, &mut vis));
        assert!(!ws.owner_is_user());
    }

    #[test]
    fn unit_context_menu_variants_and_disabled_navigation() {
        let ws = BrowserWorkspace::new(None, None).expect("ws");
        let default_items = build_context_menu_items(&ws, &ContextTarget::default());
        assert!(default_items.iter().any(|(_, it)| it.label == "-"));
        assert!(default_items
            .iter()
            .any(|(c, _)| *c == ContextCommand::BookmarkPage));
        for (cmd, item) in &default_items {
            if *cmd == ContextCommand::GoBack {
                assert_eq!(item.enabled, ws.active_session().can_go_back());
            }
            if *cmd == ContextCommand::GoForward {
                assert_eq!(item.enabled, ws.active_session().can_go_forward());
            }
            if item.label == "-" {
                assert!(!item.enabled);
            }
        }

        let link_ctx = ContextTarget {
            link_url: Some("http://127.0.0.1:9/link".to_string()),
            link_label: Some("Link".to_string()),
            bookmark_index: None,
            next_space_index: 1,
        };
        let link_items = build_context_menu_items(&ws, &link_ctx);
        assert_eq!(link_items[0].0, ContextCommand::OpenLinkInNewTab);
        assert!(link_items
            .iter()
            .any(|(c, _)| *c == ContextCommand::CopyLinkUrl));

        let bm_ctx = ContextTarget {
            bookmark_index: Some(0),
            ..link_ctx.clone()
        };
        let bm_items = build_context_menu_items(&ws, &bm_ctx);
        assert_eq!(bm_items.len(), 1);
        assert_eq!(bm_items[0].0, ContextCommand::RemoveBookmark);
    }

    #[test]
    fn unit_context_dispatch_guards_and_clipboard_output() {
        let mut ws = BrowserWorkspace::new(None, None).expect("ws");
        let mut copied: Option<String> = None;
        let empty_ctx = ContextTarget::default();
        assert!(!dispatch_context_command(
            &mut ws,
            ContextCommand::CopyLinkUrl,
            &empty_ctx,
            &mut copied
        ));
        assert!(copied.is_none());
        assert!(!dispatch_context_command(
            &mut ws,
            ContextCommand::OpenLinkInNewTab,
            &empty_ctx,
            &mut copied
        ));
        assert!(!dispatch_context_command(
            &mut ws,
            ContextCommand::OpenLinkInNewSpace,
            &empty_ctx,
            &mut copied
        ));
        assert!(!dispatch_context_command(
            &mut ws,
            ContextCommand::BookmarkLink,
            &empty_ctx,
            &mut copied
        ));
        assert!(!dispatch_context_command(
            &mut ws,
            ContextCommand::RemoveBookmark,
            &empty_ctx,
            &mut copied
        ));

        let link_ctx = ContextTarget {
            link_url: Some("http://127.0.0.1:9/a?x=1".to_string()),
            link_label: None,
            bookmark_index: None,
            next_space_index: 1,
        };
        let url_before = ws.active_session().current_url().to_string();
        assert!(dispatch_context_command(
            &mut ws,
            ContextCommand::CopyLinkUrl,
            &link_ctx,
            &mut copied
        ));
        assert_eq!(copied.as_deref(), Some("http://127.0.0.1:9/a?x=1"));
        assert_eq!(ws.active_session().current_url(), url_before);

        assert!(dispatch_context_command(
            &mut ws,
            ContextCommand::BookmarkPage,
            &empty_ctx,
            &mut copied
        ));
        assert!(dispatch_context_command(
            &mut ws,
            ContextCommand::ResetZoom,
            &empty_ctx,
            &mut copied
        ));
        assert_eq!(ws.zoom_percent(), 100);
        assert!(dispatch_context_command(
            &mut ws,
            ContextCommand::FindInPage,
            &empty_ctx,
            &mut copied
        ));
    }

    #[test]
    fn unit_dispatch_scene_click_dock_and_space_preserved() {
        let mut ws = BrowserWorkspace::new(None, None).expect("ws");
        let demo = local_demo_url();
        ws.open_target(&demo).expect("open local demo fixture");
        let after_demo = ws.active_session().current_url().to_string();
        let ov = test_overlay();
        dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Dock(DockAction::Back));
        assert_ne!(
            ws.active_session().current_url(),
            after_demo,
            "Dock Back must go back rather than no-op when history exists"
        );
        dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Dock(DockAction::Forward));
        assert_eq!(ws.active_session().current_url(), after_demo);
        dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Dock(DockAction::Reload));
        dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Dock(DockAction::Home));
        assert!(ws.active_session().current_url().starts_with("about:"));
        dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Space(1));
        assert_eq!(ws.active_index(), 1);
        dispatch_scene_click(&mut ws, &ov, SceneClickTarget::Pin(0));
    }

    #[cfg(not(windows))]
    #[test]
    fn unit_non_windows_run_unsupported() {
        let mut ws = BrowserWorkspace::new(None, None).expect("ws");
        assert_eq!(run(&mut ws), Err(contract::PLATFORM_UNSUPPORTED));
    }
}
