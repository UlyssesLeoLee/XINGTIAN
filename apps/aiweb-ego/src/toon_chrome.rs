//! P14 全窗口美式卡通界面渲染器与命中测试（纯 Rust std，跨平台、零 Win32 依赖）。
//!
//! 本模块只接收纯数据快照 `ChromeViewState` 与已渲染的 3D 视口 BGRA 像素，
//! 返回完整窗口的 BGRA 帧（顶向下行优先，4 字节 `[B, G, R, 255]`）、需要在
//! Win32 层用 GDI `TextOutW` 绘制的文字列表 `TextDraw`（带严格裁剪框），以及
//! 按视觉优先级排序（首个命中生效）的 `ChromeOverlay.hot_regions`。
//!
//! 诚实边界：卡通外观与 Chrome 风格基础交互不表示 Chromium 兼容或功能对等；
//! 网络仍受 `LoopbackOnly` 约束，无 JS、无 TLS/HTTPS，不做安全验收声明。

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl RectI {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        self.w > 0
            && self.h > 0
            && px >= self.x
            && px < self.x + self.w
            && py >= self.y
            && py < self.y + self.h
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextDraw {
    pub x: i32,
    /// 文字顶部 y 坐标（调用方使用 `TextOutW` 顶部对齐绘制）。
    pub y: i32,
    pub text: String,
    pub size: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: (u8, u8, u8),
    pub clip: RectI,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabChip {
    pub title: String,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookmarkChip {
    pub id: usize,
    pub title: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceChip {
    pub label: String,
    pub control: String,
    pub active: bool,
    pub tabs: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestionItem {
    pub title: String,
    pub detail: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    pub shortcut: String,
    pub enabled: bool,
}

impl MenuItem {
    pub fn new(label: &str, shortcut: &str, enabled: bool) -> Self {
        Self {
            label: label.to_string(),
            shortcut: shortcut.to_string(),
            enabled,
        }
    }

    pub fn separator() -> Self {
        Self::new("-", "", false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextCommand {
    OpenLinkInNewTab,
    OpenLinkInNewSpace,
    CopyLinkUrl,
    BookmarkLink,
    GoBack,
    GoForward,
    Reload,
    BookmarkPage,
    FindInPage,
    ResetZoom,
    RemoveBookmark,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContextMenuView {
    pub x: i32,
    pub y: i32,
    pub items: Vec<(ContextCommand, MenuItem)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OmniboxSchemeHint {
    Http,
    File,
    About,
    Search,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChromeAction {
    MinimizeWindow,
    ToggleMaximizeWindow,
    CloseWindow,
    SelectTab(usize),
    CloseTab(usize),
    NewTab,
    Back,
    Forward,
    Reload,
    Home,
    FocusOmnibox,
    GoOmnibox,
    ToggleBookmark,
    OpenBookmark(usize),
    RemoveBookmark(usize),
    ZoomIndicator,
    OpenMainMenu,
    ToggleFindBar,
    FindNext,
    FindPrev,
    CloseFindBar,
    ToggleBookmarksBar,
    SelectSuggestion(usize),
    RunMainMenu(usize),
    ContextCommand(ContextCommand),
    SelectSpace(usize),
    ToggleDrawer,
    PinBadge(usize),
    ResetCamera,
}

#[derive(Clone, Debug)]
pub struct HotRegion {
    pub rect: RectI,
    pub action: ChromeAction,
    pub enabled: bool,
}

#[derive(Clone, Debug)]
pub struct ChromeOverlay {
    pub viewport: RectI,
    pub caption_drag: Vec<RectI>,
    /// 按视觉优先级排列（列表越靠前越优先），`hit_test_chrome` 返回首个 enabled 命中项。
    pub hot_regions: Vec<HotRegion>,
    pub omnibox_inner: RectI,
    pub find_edit_inner: RectI,
    pub tab_rects: Vec<RectI>,
}

impl Default for ChromeOverlay {
    fn default() -> Self {
        Self {
            viewport: RectI::new(0, 0, 0, 0),
            caption_drag: Vec::new(),
            hot_regions: Vec::new(),
            omnibox_inner: RectI::default(),
            find_edit_inner: RectI::default(),
            tab_rects: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChromeViewState {
    pub window_title: String,
    pub page_title: String,
    pub tabs: Vec<TabChip>,
    pub active_tab: usize,
    pub spaces: Vec<SpaceChip>,
    pub url_text: String,
    pub omnibox_focused: bool,
    pub scheme_hint: OmniboxSchemeHint,
    pub can_back: bool,
    pub can_forward: bool,
    pub bookmarked: bool,
    pub zoom_percent: u32,
    pub bookmarks_bar_visible: bool,
    pub bookmarks: Vec<BookmarkChip>,
    pub find_open: bool,
    pub find_total: usize,
    pub find_current: usize,
    pub suggestions: Vec<SuggestionItem>,
    pub selected_suggestion: Option<usize>,
    pub main_menu: Option<Vec<MenuItem>>,
    pub context_menu: Option<ContextMenuView>,
    pub hover_hint: Option<String>,
    pub toast: Option<String>,
    pub drawer_open: bool,
    pub drawer_log_lines: Vec<String>,
    pub pins: Vec<(String, String)>,
    pub status_line: String,
    pub owner_label: String,
    pub banner: String,
    /// 页内查找高亮框 `(x, y, w, h, is_current)`，使用视口（纹理）像素坐标。
    pub find_highlights_vp: Vec<(f32, f32, f32, f32, bool)>,
    pub hovered_action: Option<ChromeAction>,
    pub pressed_action: Option<ChromeAction>,
}

impl Default for ChromeViewState {
    fn default() -> Self {
        Self {
            window_title: "XINGTIAN 3D Browser".to_string(),
            page_title: "New Tab".to_string(),
            tabs: vec![TabChip {
                title: "New Tab".to_string(),
                active: true,
            }],
            active_tab: 0,
            spaces: Vec::new(),
            url_text: "about:home".to_string(),
            omnibox_focused: false,
            scheme_hint: OmniboxSchemeHint::About,
            can_back: false,
            can_forward: false,
            bookmarked: false,
            zoom_percent: 100,
            bookmarks_bar_visible: true,
            bookmarks: Vec::new(),
            find_open: false,
            find_total: 0,
            find_current: 0,
            suggestions: Vec::new(),
            selected_suggestion: None,
            main_menu: None,
            context_menu: None,
            hover_hint: None,
            toast: None,
            drawer_open: false,
            drawer_log_lines: Vec::new(),
            pins: Vec::new(),
            status_line: "HTTP 200".to_string(),
            owner_label: "AGENT epoch 1".to_string(),
            banner: "Native Rust HTML/CSS subset | Loopback-only HTTP / file / about | NO JS | NO TLS/HTTPS".to_string(),
            find_highlights_vp: Vec::new(),
            hovered_action: None,
            pressed_action: None,
        }
    }
}

/// 渲染整窗卡通界面并返回 `(top-down BGRA 像素, ChromeOverlay, 文字绘制列表)`。
///
/// `viewport_bgra` 为 `overlay.viewport.w * overlay.viewport.h * 4` 的顶向下 BGRA 像素；
/// 实现必须在切片过短时零填充而非 panic，且任何输入尺寸下都不得越界或 panic。
pub fn render_toon_chrome(
    _width: usize,
    _height: usize,
    _viewport_bgra: &[u8],
    _view: &ChromeViewState,
) -> (Vec<u8>, ChromeOverlay, Vec<TextDraw>) {
    // P14 scaffold placeholder; implemented by P14-02 agent.
    (Vec::new(), ChromeOverlay::default(), Vec::new())
}

/// 首个命中的 `enabled` 区域胜出；无命中（如 3D 视口内部）返回 `None`。
pub fn hit_test_chrome(_overlay: &ChromeOverlay, _x: i32, _y: i32) -> Option<ChromeAction> {
    // P14 scaffold placeholder; implemented by P14-02 agent.
    None
}
