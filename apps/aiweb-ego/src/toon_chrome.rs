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
            && px < self.right()
            && py >= self.y
            && py < self.bottom()
    }

    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.w)
    }

    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.h)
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
    Https,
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
    /// 菜单/建议卡片自身的非条目区域：消费鼠标交互，不透传给下层热区。
    MenuSurface,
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

// ---------------------------------------------------------------------------
// 卡通渲染实现（仅依赖 std；不引用 crate / Win32 / workspace 类型）
// ---------------------------------------------------------------------------

type Rgb = (u8, u8, u8);

const INK: Rgb = (20, 20, 26);
const PAPER: Rgb = (255, 247, 224);
const EDIT_CREAM: Rgb = (255, 253, 244);
const YELLOW: Rgb = (255, 212, 40);
const ORANGE: Rgb = (255, 146, 28);
const CYAN: Rgb = (72, 205, 255);
const PINK: Rgb = (255, 118, 174);
const MINT: Rgb = (118, 232, 170);
const RED: Rgb = (226, 50, 40);
const MUTED: Rgb = (196, 190, 176);
const PEACH: Rgb = (255, 220, 176);
const PURPLE: Rgb = (208, 134, 255);
const MUTED_INK: Rgb = (104, 98, 96);
const MAX_DIM: usize = 8192;

fn shade(c: Rgb, num: u32, den: u32) -> Rgb {
    let f = |v: u8| -> u8 { ((u32::from(v) * num) / den).min(255) as u8 };
    (f(c.0), f(c.1), f(c.2))
}

fn intersect(a: RectI, b: RectI) -> RectI {
    let x0 = a.x.max(b.x).min(b.right());
    let y0 = a.y.max(b.y).min(b.bottom());
    let x1 = a.right().min(b.right()).max(x0);
    let y1 = a.bottom().min(b.bottom()).max(y0);
    RectI::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
}

fn inside_window(r: RectI, win: RectI) -> RectI {
    intersect(r, win)
}

fn char_w(c: char, size: i32) -> f32 {
    let s = size.max(1) as f32;
    if c.is_ascii() {
        s * 0.55
    } else {
        s * 1.0
    }
}

fn text_w(s: &str, size: i32) -> i32 {
    s.chars().map(|c| char_w(c, size)).sum::<f32>().ceil() as i32
}

/// 按字符边界安全截断，保证估算宽度不超过 `max_w`。
fn fit_text(text: &str, max_w: i32, size: i32) -> String {
    if max_w <= 0 {
        return String::new();
    }
    if text_w(text, size) <= max_w {
        return text.to_string();
    }
    let dots_w = (3.0 * char_w('a', size)).ceil() as i32;
    if max_w < dots_w {
        let mut out = String::new();
        let mut used = 0;
        for c in text.chars() {
            let cw = char_w(c, size).ceil() as i32;
            if used + cw > max_w {
                break;
            }
            out.push(c);
            used += cw;
        }
        return out;
    }
    let budget = max_w - dots_w;
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let cw = char_w(c, size).ceil() as i32;
        if used + cw > budget {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.push_str("...");
    out
}

#[derive(Clone, Copy)]
struct TextStyle {
    size: i32,
    bold: bool,
    italic: bool,
    underline: bool,
    color: Rgb,
}

impl TextStyle {
    fn new(size: i32, color: Rgb) -> Self {
        Self {
            size,
            bold: false,
            italic: false,
            underline: false,
            color,
        }
    }
    fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
}

fn emit_text(
    out: &mut Vec<TextDraw>,
    win: RectI,
    clip: RectI,
    text: &str,
    x: i32,
    y: i32,
    style: TextStyle,
) {
    let clip = inside_window(clip, win);
    if clip.w <= 0 || clip.h <= 0 {
        return;
    }
    let tx = x.max(clip.x);
    let ty = y.max(clip.y);
    if tx >= clip.right() || ty >= clip.bottom() {
        return;
    }
    let fitted = fit_text(text, clip.right() - tx, style.size);
    if fitted.is_empty() {
        return;
    }
    out.push(TextDraw {
        x: tx,
        y: ty,
        text: fitted,
        size: style.size.max(8),
        bold: style.bold,
        italic: style.italic,
        underline: style.underline,
        color: style.color,
        clip,
    });
}

struct Canvas {
    w: i32,
    h: i32,
    buf: Vec<u8>,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Self {
        let len = (w.max(0) as usize)
            .saturating_mul(h.max(0) as usize)
            .saturating_mul(4);
        Self {
            w,
            h,
            buf: vec![0; len],
        }
    }

    fn px(&mut self, x: i32, y: i32, c: Rgb) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let idx = ((y as usize) * (self.w as usize) + (x as usize)) * 4;
        self.buf[idx] = c.2;
        self.buf[idx + 1] = c.1;
        self.buf[idx + 2] = c.0;
        self.buf[idx + 3] = 255;
    }

    fn get(&self, x: i32, y: i32) -> Rgb {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return INK;
        }
        let idx = ((y as usize) * (self.w as usize) + (x as usize)) * 4;
        (self.buf[idx + 2], self.buf[idx + 1], self.buf[idx])
    }

    fn fill(&mut self, r: RectI, c: Rgb) {
        let r = intersect(r, RectI::new(0, 0, self.w, self.h));
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let bgr = [c.2, c.1, c.0, 255];
        for y in r.y..r.bottom() {
            let row_start = (y as usize * self.w as usize + r.x as usize) * 4;
            for px in self.buf[row_start..row_start + r.w as usize * 4]
                .as_chunks_mut::<4>()
                .0
            {
                px.copy_from_slice(&bgr);
            }
        }
    }

    fn stroke(&mut self, r: RectI, t: i32, c: Rgb) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let t = t.max(1).min((r.w.min(r.h) + 1) / 2);
        self.fill(RectI::new(r.x, r.y, r.w, t), c);
        self.fill(RectI::new(r.x, r.bottom() - t, r.w, t), c);
        self.fill(RectI::new(r.x, r.y, t, r.h), c);
        self.fill(RectI::new(r.right() - t, r.y, t, r.h), c);
    }

    fn line(&mut self, a: (i32, i32), b: (i32, i32), t: i32, c: Rgb) {
        let (mut x0, mut y0) = a;
        let (x1, y1) = b;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let r = (t.max(1) - 1) / 2;
        loop {
            self.fill(RectI::new(x0 - r, y0 - r, t.max(1), t.max(1)), c);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    fn circle(&mut self, cx: i32, cy: i32, radius: i32, c: Rgb) {
        let r2 = radius * radius;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy <= r2 {
                    self.px(cx + dx, cy + dy, c);
                }
            }
        }
    }

    fn ring(&mut self, cx: i32, cy: i32, radius: i32, thick: i32, c: Rgb) {
        let outer = radius * radius;
        let inner_r = (radius - thick).max(0);
        let inner = inner_r * inner_r;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let d = dx * dx + dy * dy;
                if d <= outer && d >= inner {
                    self.px(cx + dx, cy + dy, c);
                }
            }
        }
    }

    fn polygon(&mut self, pts: &[(f32, f32)], c: Rgb) {
        if pts.len() < 3 {
            return;
        }
        let min_y = pts
            .iter()
            .map(|p| p.1)
            .fold(f32::INFINITY, f32::min)
            .floor() as i32;
        let max_y = pts
            .iter()
            .map(|p| p.1)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil() as i32;
        for y in min_y.max(0)..=max_y.min(self.h - 1) {
            let py = y as f32 + 0.5;
            let mut xs: Vec<f32> = Vec::new();
            for i in 0..pts.len() {
                let (x0, y0) = pts[i];
                let (x1, y1) = pts[(i + 1) % pts.len()];
                if (y0 <= py && y1 > py) || (y1 <= py && y0 > py) {
                    xs.push(x0 + (py - y0) * (x1 - x0) / (y1 - y0));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.as_chunks::<2>().0 {
                let x_start = pair[0].ceil() as i32;
                let x_end = pair[1].floor() as i32;
                for x in x_start.max(0)..=x_end.min(self.w - 1) {
                    self.px(x, y, c);
                }
            }
        }
    }

    fn star(&mut self, cx: i32, cy: i32, radius: i32, fill: Option<Rgb>) {
        let mut pts = Vec::with_capacity(10);
        for i in 0..10usize {
            let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let r = if i.is_multiple_of(2) {
                radius as f32
            } else {
                radius as f32 * 0.44
            };
            pts.push((cx as f32 + ang.cos() * r, cy as f32 + ang.sin() * r));
        }
        self.polygon(&pts, fill.unwrap_or(PAPER));
        for i in 0..pts.len() {
            let a = (pts[i].0.round() as i32, pts[i].1.round() as i32);
            let b = (
                pts[(i + 1) % pts.len()].0.round() as i32,
                pts[(i + 1) % pts.len()].1.round() as i32,
            );
            self.line(a, b, 2, INK);
        }
    }

    fn halftone(&mut self, r: RectI, base: Rgb, dot: Rgb) {
        self.fill(r, base);
        let r = intersect(r, RectI::new(0, 0, self.w, self.h));
        for y in (r.y..r.bottom()).step_by(12) {
            for x in (0..self.w).step_by(12) {
                if x >= r.x && x + 3 < r.right() && y + 3 < r.bottom() {
                    self.fill(RectI::new(x + 2, y + 2, 3, 3), dot);
                }
            }
        }
    }

    fn panel(&mut self, r: RectI, body: Rgb, border: i32, shadow: i32) {
        if shadow > 0 {
            self.fill(RectI::new(r.x + shadow, r.y + shadow, r.w, r.h), INK);
        }
        self.fill(r, INK);
        self.fill(
            RectI::new(
                r.x + border,
                r.y + border,
                r.w - 2 * border,
                r.h - 2 * border,
            ),
            body,
        );
    }

    fn button(
        &mut self,
        r: RectI,
        action: &ChromeAction,
        view: &ChromeViewState,
        base: Rgb,
        enabled: bool,
        border: i32,
    ) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        let pressed = enabled && view.pressed_action.as_ref() == Some(action);
        let hovered = enabled && view.hovered_action.as_ref() == Some(action);
        let body = if enabled { base } else { MUTED };
        let shift = if pressed { 2 } else { 0 };
        let dr = RectI::new(r.x + shift, r.y + shift, r.w, r.h);
        let sh = if pressed { 1 } else { 3 };
        self.panel(dr, body, border, sh);
        let inner = RectI::new(
            dr.x + border,
            dr.y + border,
            (dr.w - 2 * border).max(0),
            (dr.h - 2 * border).max(0),
        );
        if inner.w > 0 && inner.h > 0 {
            let band_h = (inner.h / 5).clamp(2, 6);
            self.fill(
                RectI::new(inner.x, inner.bottom() - band_h, inner.w, band_h),
                shade(body, 4, 5),
            );
            if hovered {
                self.fill(RectI::new(inner.x, inner.y, inner.w, 3), (255, 255, 240));
                self.stroke(dr, 1, CYAN);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum IconKind {
    Back,
    Forward,
    Reload,
    Home,
    Close,
    Minus,
    Maximize,
    Plus,
    Menu,
    Magnifier,
    Drawer,
}

fn draw_icon(c: &mut Canvas, r: RectI, kind: IconKind) {
    let cx = r.x + r.w / 2;
    let cy = r.y + r.h / 2;
    match kind {
        IconKind::Back | IconKind::Forward => {
            let s = if matches!(kind, IconKind::Back) {
                -1
            } else {
                1
            };
            c.line((cx + 4 * s, cy - 8), (cx - 4 * s, cy), 3, INK);
            c.line((cx - 4 * s, cy), (cx + 4 * s, cy + 8), 3, INK);
            c.line((cx - 5 * s, cy), (cx + 7 * s, cy), 3, INK);
        }
        IconKind::Reload => {
            c.ring(cx, cy, 9, 3, INK);
            // 右上角实心箭头头部叠在圆环上，形成清晰的环形刷新箭头。
            c.polygon(
                &[
                    ((cx + 1) as f32, (cy - 13) as f32),
                    ((cx + 13) as f32, (cy - 7) as f32),
                    ((cx + 3) as f32, (cy - 1) as f32),
                ],
                INK,
            );
        }
        IconKind::Home => {
            c.polygon(
                &[
                    ((cx - 11) as f32, (cy - 1) as f32),
                    (cx as f32, (cy - 11) as f32),
                    ((cx + 11) as f32, (cy - 1) as f32),
                ],
                INK,
            );
            c.fill(RectI::new(cx - 8, cy - 2, 16, 11), INK);
            c.fill(RectI::new(cx - 6, cy, 12, 8), PAPER);
            c.fill(RectI::new(cx - 2, cy + 3, 4, 5), INK);
        }
        IconKind::Close => {
            c.line((cx - 6, cy - 6), (cx + 6, cy + 6), 3, INK);
            c.line((cx + 6, cy - 6), (cx - 6, cy + 6), 3, INK);
        }
        IconKind::Minus => {
            c.fill(RectI::new(cx - 7, cy - 1, 14, 3), INK);
        }
        IconKind::Maximize => {
            c.stroke(RectI::new(cx - 7, cy - 7, 14, 14), 2, INK);
            c.fill(RectI::new(cx - 7, cy - 7, 14, 3), INK);
        }
        IconKind::Plus => {
            c.fill(RectI::new(cx - 7, cy - 1, 15, 3), INK);
            c.fill(RectI::new(cx - 1, cy - 7, 3, 15), INK);
        }
        IconKind::Menu => {
            for dy in [-6, 0, 6] {
                c.fill(RectI::new(cx - 8, cy + dy - 1, 16, 3), INK);
            }
        }
        IconKind::Magnifier => {
            c.ring(cx - 2, cy - 2, 7, 2, INK);
            c.line((cx + 3, cy + 3), (cx + 9, cy + 9), 3, INK);
        }
        IconKind::Drawer => {
            c.stroke(RectI::new(cx - 9, cy - 8, 18, 16), 2, INK);
            for dy in [-4, 0, 4] {
                c.fill(RectI::new(cx - 6, cy + dy, 12, 2), INK);
            }
        }
    }
}

fn add_hot(v: &mut Vec<HotRegion>, r: RectI, action: ChromeAction, enabled: bool, win: RectI) {
    let r = inside_window(r, win);
    if r.w > 0 && r.h > 0 {
        v.push(HotRegion {
            rect: r,
            action,
            enabled,
        });
    }
}

fn scheme_chip_style(view: &ChromeViewState) -> (&'static str, Rgb) {
    if view
        .url_text
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("https://")
    {
        return ("HTTPS", RED);
    }
    match view.scheme_hint {
        OmniboxSchemeHint::Http => ("HTTP", CYAN),
        // HTTPS 在本内核无 TLS，绝不画成绿色安全锁：统一红色拒绝徽标（文字为 PAPER 浅色非绿色）。
        OmniboxSchemeHint::Https => ("HTTPS", RED),
        OmniboxSchemeHint::File => ("FILE", MINT),
        OmniboxSchemeHint::About => ("ABOUT", YELLOW),
        OmniboxSchemeHint::Search => ("FIND", PURPLE),
        OmniboxSchemeHint::Unknown => ("Q", PINK),
    }
}

fn suggestion_kind(kind: &str) -> (&'static str, Rgb) {
    match kind.trim().to_ascii_lowercase().as_str() {
        "bookmark" => ("BMK", ORANGE),
        "history" => ("HIS", MINT),
        "tab" => ("TAB", CYAN),
        "search" => ("SRCH", PINK),
        _ => ("URL", CYAN),
    }
}

struct Layout {
    win: RectI,
    caption: RectI,
    cap_min: RectI,
    cap_max: RectI,
    cap_close: RectI,
    tab_strip: RectI,
    toolbar: RectI,
    toolbar_bottom: i32,
    nav: [RectI; 4],
    omnibox: RectI,
    omnibox_inner: RectI,
    scheme_chip: RectI,
    star_btn: RectI,
    zoom_btn: RectI,
    go_btn: RectI,
    find_toggle_btn: Option<RectI>,
    menu_btn: RectI,
    drawer_btn: RectI,
    bookmarks: Option<RectI>,
    find_bar: Option<RectI>,
    stack_bottom: i32,
    banner_strip: RectI,
    status_bar: RectI,
    bottom_top: i32,
    drawer: Option<RectI>,
    vp_frame: RectI,
    vp: RectI,
}

fn build_layout(width: i32, height: i32) -> Layout {
    let win = RectI::new(0, 0, width, height);
    // 正常窗口使用标准高度；极小窗口按比例压缩，避免越界。
    let scale = (height as f32 / 460.0).clamp(0.0, 1.0);
    let vh = |base: i32| -> i32 { ((base as f32 * scale).round() as i32).max(0) };
    let cap_h = vh(34);
    let tab_h = vh(38);
    let tool_h = vh(46);
    let banner_h = vh(20);
    let status_h = vh(30);

    let caption = RectI::new(0, 0, width, cap_h);
    let tab_strip = RectI::new(0, cap_h, width, tab_h);
    let toolbar = RectI::new(0, cap_h + tab_h, width, tool_h);
    let toolbar_bottom = toolbar.bottom();

    // 标题栏右侧三枚按钮。
    let cb_w = if width >= 200 {
        30
    } else {
        ((width - 8).max(0) / 4).max(0)
    };
    let cb_h = (cap_h - 8).clamp(0, 26);
    let cb_gap = if width >= 200 { 5 } else { 1 };
    let cb_right = (width - width.min(6)).max(0);
    let close_x = (cb_right - cb_w).max(0);
    let max_x = (close_x - cb_gap - cb_w).max(0);
    let min_x = (max_x - cb_gap - cb_w).max(0);
    let cap_y = ((cap_h - cb_h) / 2).max(0);
    let cap_close = inside_window(RectI::new(close_x, cap_y, cb_w, cb_h), win);
    let cap_max = inside_window(RectI::new(max_x, cap_y, cb_w, cb_h), win);
    let cap_min = inside_window(RectI::new(min_x, cap_y, cb_w, cb_h), win);

    // 工具栏横向排布：左 4 图标按钮，右 Go / Find / Menu / Drawer，中间 Omnibox。
    let narrow = width < 560;
    let nb: i32 = if narrow { 22 } else { 32 };
    let ng: i32 = if narrow { 2 } else { 5 };
    let nx0: i32 = if narrow { 3 } else { 8 };
    let mut nav = [RectI::new(0, 0, 0, 0); 4];
    for (i, slot) in nav.iter_mut().enumerate() {
        *slot = inside_window(
            RectI::new(
                nx0 + (i as i32) * (nb + ng),
                toolbar.y + (tool_h - nb).max(0) / 2,
                nb,
                nb,
            ),
            toolbar,
        );
    }
    let nav_end = nav.iter().map(|r| r.right()).max().unwrap_or(nx0);

    let rmargin = if narrow { 3 } else { 7 };
    let btn_h = (tool_h - 12).clamp(0, 32);
    let by = toolbar.y + (tool_h - btn_h).max(0) / 2;
    let (go_w, ft_w, menu_w, dr_w, rgap) = if narrow {
        (28, 0, 24, 32, 2)
    } else {
        (38, 30, 34, 46, 5)
    };
    let drawer_right = (width - rmargin).max(0);
    let drawer_btn = inside_window(RectI::new(drawer_right - dr_w, by, dr_w, btn_h), win);
    let menu_btn = inside_window(
        RectI::new(drawer_btn.x - rgap - menu_w, by, menu_w, btn_h),
        win,
    );
    let find_toggle_btn = if ft_w > 0 {
        let r = inside_window(RectI::new(menu_btn.x - rgap - ft_w, by, ft_w, btn_h), win);
        Some(r)
    } else {
        None
    };
    let left_of_menu_group = find_toggle_btn.map(|r| r.x).unwrap_or(menu_btn.x);
    let go_btn = inside_window(
        RectI::new(left_of_menu_group - rgap - go_w, by, go_w, btn_h),
        win,
    );

    let ob_x = nav_end + if narrow { 4 } else { 8 };
    let ob_right = (go_btn.x - if narrow { 3 } else { 8 }).max(ob_x);
    let ob_h = (tool_h - 12).clamp(0, 34);
    let ob_y = toolbar.y + (tool_h - ob_h).max(0) / 2;
    let omnibox = inside_window(RectI::new(ob_x, ob_y, (ob_right - ob_x).max(0), ob_h), win);

    let star_w = if narrow { 20 } else { 26 };
    let zoom_w = if narrow { 34 } else { 50 };
    let star_btn = inside_window(
        RectI::new(
            omnibox.right() - star_w - 5,
            omnibox.y + 4,
            star_w,
            (ob_h - 8).max(0),
        ),
        omnibox,
    );
    let zoom_btn = inside_window(
        RectI::new(
            star_btn.x - zoom_w - 3,
            omnibox.y + 4,
            zoom_w,
            (ob_h - 8).max(0),
        ),
        omnibox,
    );
    let chip_w = if narrow { 34 } else { 50 };
    let scheme_chip = inside_window(
        RectI::new(omnibox.x + 5, omnibox.y + 4, chip_w, (ob_h - 8).max(0)),
        omnibox,
    );
    let inner_x = scheme_chip.right() + 5;
    let inner_right = (zoom_btn.x - 5).max(inner_x);
    let omnibox_inner = inside_window(
        RectI::new(
            inner_x,
            omnibox.y + 5,
            inner_right - inner_x,
            (ob_h - 10).max(0),
        ),
        omnibox,
    );

    // 底部 banner 细条 + 状态栏。
    let status_y = (height - status_h).max(0);
    let banner_y = (status_y - banner_h).max(0);
    let status_bar = RectI::new(0, status_y, width, status_h.min(height));
    let banner_strip = RectI::new(0, banner_y, width, (status_y - banner_y).max(0));
    let bottom_top = banner_y;

    Layout {
        win,
        caption,
        cap_min,
        cap_max,
        cap_close,
        tab_strip,
        toolbar,
        toolbar_bottom,
        nav,
        omnibox,
        omnibox_inner,
        scheme_chip,
        star_btn,
        zoom_btn,
        go_btn,
        find_toggle_btn,
        menu_btn,
        drawer_btn,
        bookmarks: None,
        find_bar: None,
        stack_bottom: toolbar_bottom,
        banner_strip,
        status_bar,
        bottom_top,
        drawer: None,
        vp_frame: RectI::default(),
        vp: RectI::default(),
    }
    // cursor / 动态 bars 在 build_full_layout 中计算。
}

fn build_full_layout(width: i32, height: i32, view: &ChromeViewState) -> Layout {
    let mut l = build_layout(width, height);
    let scale = (height as f32 / 460.0).clamp(0.0, 1.0);
    let vh = |base: i32| -> i32 { ((base as f32 * scale).round() as i32).max(0) };
    let mut cursor = l.toolbar_bottom;
    l.bookmarks = if view.bookmarks_bar_visible {
        let r = inside_window(RectI::new(0, cursor, width, vh(32)), l.win);
        cursor = cursor.saturating_add(r.h);
        Some(r)
    } else {
        None
    };
    l.find_bar = if view.find_open {
        let r = inside_window(RectI::new(0, cursor, width, vh(36)), l.win);
        cursor = cursor.saturating_add(r.h);
        Some(r)
    } else {
        None
    };
    l.stack_bottom = cursor.min(l.bottom_top.max(cursor).min(height));

    l.drawer = if view.drawer_open {
        let dw = if width >= 700 {
            300
        } else {
            ((width as f32 * 0.32) as i32).clamp(48, 280)
        };
        let dx = (width - dw - 6).max(0);
        let dy = (l.stack_bottom + 2).min(l.bottom_top.max(l.stack_bottom));
        let db = (l.bottom_top - 4).max(dy);
        Some(inside_window(
            RectI::new(dx, dy, (width - dx).min(dw).max(0), db - dy),
            l.win,
        ))
    } else {
        None
    };

    let left = if width >= 40 { 8 } else { 0 };
    let right_limit = l.drawer.map(|d| d.x - 6).unwrap_or(width - left).max(left);
    let top = (l.stack_bottom + 5).min(l.bottom_top);
    let bottom = (l.bottom_top - 4).max(top);
    let frame = inside_window(
        RectI::new(left, top, (right_limit - left).max(0), bottom - top),
        l.win,
    );
    let vp = inside_window(
        RectI::new(
            frame.x + 3,
            frame.y + 3,
            (frame.w - 6).max(0),
            (frame.h - 6).max(0),
        ),
        frame,
    );
    l.vp_frame = frame;
    l.vp = vp;
    l
}

/// 渲染整窗美式卡通界面并返回 `(top-down BGRA 像素, ChromeOverlay, 文字绘制列表)`。
///
/// # 尺寸与像素契约
/// - 返回 BGRA 缓冲长度恒为 `clamp(width, 0, 8192) * clamp(height, 0, 8192) * 4`
///   （正常尺寸如 1360x860 完全精确；极端尺寸限制在 8192 边长内防止分配溢出）。
///   所有像素 alpha 均为 255。
/// - `overlay.viewport` 是 **纯视口内部矩形**（不含 3px 黑色边框），其外黑框与落影绘制在
///   `viewport` 外部。调用方提供的 `viewport_bgra` 按
///   `viewport.w * viewport.h` 顶向下行优先 BGRA 解释；切片过短时已覆盖字节照常拷贝，
///   缺失像素用卡通深色兜底填充，绝不 panic。
///
/// # 原生无边框 EDIT 子窗口对接
/// - `overlay.omnibox_inner` 与 `overlay.find_edit_inner` 内部仅填充纯色
///   `(255,253,244)`，且不产生任何与之相交的 `TextDraw`：URL 与查找词文本完全交由
///   覆盖在该矩形上的原生无边框 EDIT 子 HWND 自行绘制（EDIT 未聚焦时也照常显示文本）。
/// - `omnibox_inner` 左侧 `HTTP`/`FILE`/`ABOUT`/`FIND` 徽标区域额外提供 `FocusOmnibox`
///   热区，覆盖外框左侧留白；不在 `omnibox_inner` 上放 `FocusOmnibox` 热区，避免与 EDIT 抢点击。
///
/// # 命中优先级（`hot_regions` 从索引 0 起由高到低）
/// 右键菜单 → 主菜单 → Omnibox 建议下拉（仅 `omnibox_focused && !suggestions.is_empty()`）→
/// 查找栏 → 书签栏 → 右侧抽屉 → 工具栏（含 omnibox 外框按钮）→ 标签栏（每个标签先
/// `CloseTab` 后 `SelectTab`）→ 标题栏三按钮 → 底部状态栏按钮。
///
/// # 窗口拖动（`WM_NCHITTEST`）
/// `caption_drag` 为标题栏内扣除最小化/最大化/关闭三按钮后的非重叠矩形集合；仅当命中点
/// 不在任何 `hot_regions` 中且位于 `caption_drag` 内时，宿主应返回 `HTCAPTION`。
pub fn render_toon_chrome(
    width: usize,
    height: usize,
    viewport_bgra: &[u8],
    view: &ChromeViewState,
) -> (Vec<u8>, ChromeOverlay, Vec<TextDraw>) {
    let w = width.min(MAX_DIM) as i32;
    let h = height.min(MAX_DIM) as i32;
    let l = build_full_layout(w, h, view);
    let win = l.win;
    let mut c = Canvas::new(w, h);
    let mut texts: Vec<TextDraw> = Vec::new();
    let mut overlay = ChromeOverlay {
        viewport: l.vp,
        omnibox_inner: l.omnibox_inner,
        find_edit_inner: RectI::default(),
        ..ChromeOverlay::default()
    };

    // 分层热区：越靠前优先级越高。
    let mut t_context: Vec<HotRegion> = Vec::new();
    let mut t_menu: Vec<HotRegion> = Vec::new();
    let mut t_sugg: Vec<HotRegion> = Vec::new();
    let mut t_find: Vec<HotRegion> = Vec::new();
    let mut t_bm: Vec<HotRegion> = Vec::new();
    let mut t_drawer: Vec<HotRegion> = Vec::new();
    let mut t_toolbar: Vec<HotRegion> = Vec::new();
    let mut t_tabs: Vec<HotRegion> = Vec::new();
    let mut t_cap: Vec<HotRegion> = Vec::new();
    let mut t_status: Vec<HotRegion> = Vec::new();

    // 0. 全窗漫画纸底 + 半调网点（规则 12px 网格、3px 圆点色块）。
    c.halftone(win, PAPER, (236, 188, 128));

    // 1. 自定义卡通标题栏。
    c.fill(l.caption, CYAN);
    // 底部黄色斜纹装饰带与 3px 黑色底边。
    let stripe_band = RectI::new(0, (l.caption.bottom() - 7).max(0), w, 4);
    c.fill(stripe_band, YELLOW);
    for x in (0..w).step_by(14) {
        c.line((x, stripe_band.y + 4), (x + 5, stripe_band.y), 2, ORANGE);
    }
    c.fill(RectI::new(0, (l.caption.bottom() - 3).max(0), w, 3), INK);
    c.fill(RectI::new(0, 0, w, 2), (176, 238, 255));
    // 左侧星形徽标。
    let logo_cx = if w >= 60 { 20 } else { w / 2 };
    let logo_cy = (l.caption.h / 2).max(0);
    if w >= 40 && l.caption.h >= 18 {
        c.star(logo_cx, logo_cy - 1, 10, Some(YELLOW));
    }
    let title_x = if w >= 60 { 38 } else { 2 };
    let cap_btn_left = [l.cap_min.x, l.cap_max.x, l.cap_close.x]
        .into_iter()
        .filter(|x| *x > 0 || w < 20)
        .min()
        .unwrap_or(w);
    emit_text(
        &mut texts,
        win,
        RectI::new(
            title_x,
            3,
            (cap_btn_left - title_x - 8).max(0),
            (l.caption.h - 8).max(1),
        ),
        &view.window_title,
        title_x,
        7.min((l.caption.bottom() - 12).max(3)),
        TextStyle::new(13, INK).bold(),
    );

    c.button(
        l.cap_min,
        &ChromeAction::MinimizeWindow,
        view,
        CYAN,
        true,
        2,
    );
    draw_icon(&mut c, l.cap_min, IconKind::Minus);
    add_hot(
        &mut t_cap,
        l.cap_min,
        ChromeAction::MinimizeWindow,
        true,
        win,
    );

    c.button(
        l.cap_max,
        &ChromeAction::ToggleMaximizeWindow,
        view,
        YELLOW,
        true,
        2,
    );
    draw_icon(&mut c, l.cap_max, IconKind::Maximize);
    add_hot(
        &mut t_cap,
        l.cap_max,
        ChromeAction::ToggleMaximizeWindow,
        true,
        win,
    );

    c.button(l.cap_close, &ChromeAction::CloseWindow, view, PINK, true, 2);
    draw_icon(&mut c, l.cap_close, IconKind::Close);
    add_hot(
        &mut t_cap,
        l.cap_close,
        ChromeAction::CloseWindow,
        true,
        win,
    );

    let drag_right = [l.cap_min.x, l.cap_max.x, l.cap_close.x]
        .into_iter()
        .filter(|x| *x > 0)
        .min()
        .unwrap_or(w)
        .saturating_sub(2)
        .max(0);
    let drag_rect = inside_window(RectI::new(0, 0, drag_right, (l.caption.h - 3).max(0)), win);
    if drag_rect.w > 0 && drag_rect.h > 0 {
        overlay.caption_drag.push(drag_rect);
    }

    // 2. 标签栏背景与工具栏底。
    c.halftone(l.tab_strip, (255, 228, 190), (238, 176, 132));
    c.halftone(l.toolbar, PAPER, (236, 196, 140));
    c.fill(RectI::new(0, l.toolbar.bottom() - 3, w, 3), INK);
    c.fill(RectI::new(0, l.tab_strip.bottom() - 2, w, 2), INK);

    let n_tabs = view.tabs.len();
    let inner_x = if w >= 40 { 7 } else { 0 };
    let inner_right = (w - if w >= 40 { 7 } else { 0 }).max(inner_x);
    let inner_w = inner_right - inner_x;
    let any_active_flag = view.tabs.iter().any(|t| t.active);

    // 右侧 Space chips 预留空间（窄窗口压缩并裁剪标签文本）。
    let space_zone_w = if view.spaces.is_empty() {
        0
    } else {
        let cap = inner_w * if w >= 700 { 38 } else { 32 } / 100;
        let per_space = if w >= 700 { 104 } else { 66 };
        let want = (view.spaces.len() as i64 * per_space).min(i64::from(cap)) as i32;
        cap.min(want).max(0)
    };
    let space_zone_x = (inner_right - space_zone_w).max(inner_x);
    let nt_w = if w >= 560 { 32 } else { 22 };
    let right_margin_for_spaces = if space_zone_w > 0 { 4 } else { 0 };
    let tabs_zone_right = (space_zone_x - nt_w - 6 - right_margin_for_spaces).max(inner_x);
    let tabs_zone_w = (tabs_zone_right - inner_x).max(0);

    let tab_h = l.tab_strip.h;
    let mut last_slot_end = inner_x;
    for i in 0..n_tabs {
        let sx0 = if n_tabs > 0 {
            inner_x.saturating_add((i64::from(tabs_zone_w) * i as i64 / n_tabs as i64) as i32)
        } else {
            inner_x
        };
        let sx1 = if n_tabs > 0 {
            inner_x.saturating_add((i64::from(tabs_zone_w) * (i as i64 + 1) / n_tabs as i64) as i32)
        } else {
            inner_x
        };
        last_slot_end = sx1;
        let is_active = view.tabs[i].active || (!any_active_flag && i == view.active_tab);
        let gap = 2;
        let body_w = (sx1 - sx0 - gap).max(0);
        let top_off = if is_active {
            1
        } else {
            6.min((tab_h / 4).max(0))
        };
        let body_h = (tab_h - top_off - if is_active { 0 } else { 4.min(tab_h / 5) }).max(0);
        let tr = inside_window(
            RectI::new(sx0, l.tab_strip.y + top_off, body_w, body_h),
            win,
        );
        overlay.tab_rects.push(tr);
        if tr.w > 0 && tr.h > 0 {
            let fill_col = if is_active {
                YELLOW
            } else if i.is_multiple_of(2) {
                PEACH
            } else {
                (196, 238, 248)
            };
            if is_active {
                // 活动标签向下延伸覆盖标签栏底线，与工具栏视觉融合。
                let draw_r = RectI::new(tr.x, tr.y, tr.w, (tr.bottom() + 4 - tr.y).min(h - tr.y));
                c.fill(
                    RectI::new(draw_r.x + 3, draw_r.y + 3, draw_r.w, draw_r.h),
                    INK,
                );
                c.fill(draw_r, INK);
                c.fill(
                    RectI::new(draw_r.x + 3, draw_r.y + 3, draw_r.w - 6, draw_r.h - 3),
                    fill_col,
                );
                c.fill(
                    RectI::new(draw_r.x + 4, draw_r.y + 4, draw_r.w - 8, 3),
                    (255, 244, 150),
                );
            } else {
                c.panel(tr, fill_col, 2, 2);
                // 未激活标签底部不封死黑边，画出上边框圆润感。
                c.fill(
                    RectI::new(tr.x + 2, tr.bottom() - 2, (tr.w - 4).max(0), 2),
                    shade(fill_col, 4, 5),
                );
            }

            let close_w = 18;
            let has_close = tr.w >= 48 && tr.h >= 20;
            let text_clip_w = if has_close {
                tr.w - close_w - 14
            } else {
                tr.w - 10
            };
            emit_text(
                &mut texts,
                win,
                RectI::new(tr.x + 7, tr.y + 3, text_clip_w.max(0), (tr.h - 6).max(1)),
                &view.tabs[i].title,
                tr.x + 7,
                tr.y + (tr.h / 2 - 7).max(3),
                TextStyle::new(12, INK).bold().italic(),
            );
            if has_close {
                let cr = inside_window(
                    RectI::new(tr.right() - close_w - 3, tr.y + (tr.h - 16) / 2, 16, 16),
                    win,
                );
                if cr.w > 0 && cr.h > 0 {
                    c.fill(cr, if is_active { PINK } else { MUTED });
                    c.stroke(cr, 1, INK);
                    draw_icon(&mut c, cr, IconKind::Close);
                    add_hot(&mut t_tabs, cr, ChromeAction::CloseTab(i), true, win);
                }
            }
        }
        add_hot(&mut t_tabs, tr, ChromeAction::SelectTab(i), true, win);
    }

    let nt_x = if n_tabs > 0 {
        (last_slot_end - 1).max(inner_x)
    } else {
        inner_x
    };
    let nt_max_right = (space_zone_x - if space_zone_w > 0 { 4 } else { 0 }).max(nt_x);
    let new_tab_rect = inside_window(
        inside_window(
            RectI::new(
                nt_x,
                l.tab_strip.y + 6.min((tab_h / 4).max(0)),
                nt_w,
                (tab_h - 12).max(0),
            ),
            RectI::new(
                inner_x,
                l.tab_strip.y,
                (nt_max_right - inner_x).max(0),
                tab_h,
            ),
        ),
        win,
    );
    if new_tab_rect.w > 0 && new_tab_rect.h > 0 {
        c.button(new_tab_rect, &ChromeAction::NewTab, view, MINT, true, 2);
        draw_icon(&mut c, new_tab_rect, IconKind::Plus);
        add_hot(&mut t_tabs, new_tab_rect, ChromeAction::NewTab, true, win);
    }

    if space_zone_w > 0 {
        let ns = view.spaces.len();
        for (idx, sp) in view.spaces.iter().enumerate() {
            let sx0 = space_zone_x
                .saturating_add((i64::from(space_zone_w) * idx as i64 / ns.max(1) as i64) as i32);
            let sx1 = space_zone_x.saturating_add(
                (i64::from(space_zone_w) * (idx as i64 + 1) / ns.max(1) as i64) as i32,
            );
            let r = inside_window(
                RectI::new(
                    sx0 + 1,
                    l.tab_strip.y + 5.min((tab_h / 5).max(0)),
                    (sx1 - sx0 - 3).max(0),
                    (tab_h - 11).max(0),
                ),
                win,
            );
            if r.w > 0 && r.h > 0 {
                let col = if sp.active { MINT } else { MUTED };
                c.panel(r, col, 2, 2);
                if r.h >= 24 && r.w >= 44 {
                    emit_text(
                        &mut texts,
                        win,
                        RectI::new(r.x + 5, r.y + 2, r.w - 9, 13),
                        &sp.label,
                        r.x + 5,
                        r.y + 3,
                        TextStyle::new(10, INK).bold(),
                    );
                    let ctrl = if sp.control.trim().is_empty() {
                        "*".to_string()
                    } else {
                        sp.control.clone()
                    };
                    emit_text(
                        &mut texts,
                        win,
                        RectI::new(r.x + 5, r.y + 14, r.w - 9, 11),
                        &format!("{} ({})", ctrl, sp.tabs),
                        r.x + 5,
                        r.y + 14,
                        TextStyle::new(9, INK),
                    );
                } else {
                    emit_text(
                        &mut texts,
                        win,
                        RectI::new(r.x + 3, r.y + 2, (r.w - 6).max(0), (r.h - 4).max(1)),
                        &sp.label,
                        r.x + 3,
                        r.y + 3,
                        TextStyle::new(10, INK).bold(),
                    );
                }
                add_hot(&mut t_tabs, r, ChromeAction::SelectSpace(idx), true, win);
            }
        }
    }

    // 3. 导航工具栏按钮与 Omnibox。
    let nav_specs = [
        (ChromeAction::Back, view.can_back, IconKind::Back, CYAN),
        (
            ChromeAction::Forward,
            view.can_forward,
            IconKind::Forward,
            CYAN,
        ),
        (ChromeAction::Reload, true, IconKind::Reload, MINT),
        (ChromeAction::Home, true, IconKind::Home, YELLOW),
    ];
    for (i, (act, enabled, icon, col)) in nav_specs.into_iter().enumerate() {
        let r = l.nav[i];
        c.button(r, &act, view, col, enabled, 3.min((r.w / 4).max(1)));
        draw_icon(&mut c, r, icon);
        add_hot(&mut t_toolbar, r, act, enabled, win);
    }

    // Omnibox 外发光（聚焦时亮黄光圈）、胶囊外框。
    if view.omnibox_focused {
        let glow = RectI::new(
            l.omnibox.x - 3,
            l.omnibox.y - 3,
            l.omnibox.w + 6,
            l.omnibox.h + 6,
        );
        c.fill(glow, YELLOW);
        c.stroke(glow, 2, INK);
    }
    c.panel(l.omnibox, EDIT_CREAM, 3, 3);

    // 左侧协议徽标（HTTP 青蓝、FILE 薄荷、ABOUT 黄、FIND/Q 粉紫、HTTPS 拒绝红）。
    let (chip_label, chip_col) = scheme_chip_style(view);
    c.fill(l.scheme_chip, chip_col);
    c.stroke(l.scheme_chip, 2, INK);
    let chip_size = if chip_label.len() > 4 { 9 } else { 10 };
    emit_text(
        &mut texts,
        win,
        RectI::new(
            l.scheme_chip.x + 3,
            l.scheme_chip.y + 2,
            (l.scheme_chip.w - 6).max(0),
            (l.scheme_chip.h - 4).max(1),
        ),
        chip_label,
        l.scheme_chip.x + (l.scheme_chip.w - text_w(chip_label, chip_size)).max(6) / 2 - 1,
        l.scheme_chip.y + (l.scheme_chip.h - chip_size - 4) / 2 + 1,
        TextStyle::new(chip_size, if chip_label == "HTTPS" { PAPER } else { INK }).bold(),
    );
    add_hot(
        &mut t_toolbar,
        l.scheme_chip,
        ChromeAction::FocusOmnibox,
        true,
        win,
    );

    // `omnibox_inner` 内部只填干净浅色，不输出 URL TextDraw（交给原生 EDIT 子窗口）。
    c.fill(l.omnibox_inner, EDIT_CREAM);

    // 收藏星按钮（实心黄星或描边星）。
    c.button(
        l.star_btn,
        &ChromeAction::ToggleBookmark,
        view,
        PAPER,
        true,
        2,
    );
    c.star(
        l.star_btn.x + l.star_btn.w / 2,
        l.star_btn.y + l.star_btn.h / 2,
        (l.star_btn.w.min(l.star_btn.h) / 2 - 3).max(3),
        if view.bookmarked { Some(YELLOW) } else { None },
    );
    add_hot(
        &mut t_toolbar,
        l.star_btn,
        ChromeAction::ToggleBookmark,
        true,
        win,
    );

    // 缩放百分比胶囊。
    c.button(
        l.zoom_btn,
        &ChromeAction::ZoomIndicator,
        view,
        (232, 244, 250),
        true,
        2,
    );
    let zoom_txt = format!("{}%", view.zoom_percent);
    emit_text(
        &mut texts,
        win,
        RectI::new(
            l.zoom_btn.x + 2,
            l.zoom_btn.y + 2,
            (l.zoom_btn.w - 4).max(0),
            (l.zoom_btn.h - 4).max(1),
        ),
        &zoom_txt,
        l.zoom_btn.x + 4,
        l.zoom_btn.y + (l.zoom_btn.h - 14) / 2 + 1,
        TextStyle::new(11, INK).bold(),
    );
    add_hot(
        &mut t_toolbar,
        l.zoom_btn,
        ChromeAction::ZoomIndicator,
        true,
        win,
    );

    c.button(l.go_btn, &ChromeAction::GoOmnibox, view, ORANGE, true, 2);
    emit_text(
        &mut texts,
        win,
        RectI::new(
            l.go_btn.x + 3,
            l.go_btn.y + 2,
            (l.go_btn.w - 6).max(0),
            (l.go_btn.h - 4).max(1),
        ),
        "Go",
        l.go_btn.x + (l.go_btn.w - text_w("Go", 12)).max(6) / 2,
        l.go_btn.y + (l.go_btn.h - 16) / 2 + 1,
        TextStyle::new(12, INK).bold(),
    );
    add_hot(&mut t_toolbar, l.go_btn, ChromeAction::GoOmnibox, true, win);

    if let Some(ft) = l.find_toggle_btn {
        c.button(ft, &ChromeAction::ToggleFindBar, view, PINK, true, 2);
        draw_icon(&mut c, ft, IconKind::Magnifier);
        add_hot(&mut t_toolbar, ft, ChromeAction::ToggleFindBar, true, win);
    }

    c.button(
        l.menu_btn,
        &ChromeAction::OpenMainMenu,
        view,
        YELLOW,
        true,
        2,
    );
    draw_icon(&mut c, l.menu_btn, IconKind::Menu);
    add_hot(
        &mut t_toolbar,
        l.menu_btn,
        ChromeAction::OpenMainMenu,
        true,
        win,
    );

    c.button(
        l.drawer_btn,
        &ChromeAction::ToggleDrawer,
        view,
        CYAN,
        true,
        2,
    );
    if l.drawer_btn.w >= 38 {
        emit_text(
            &mut texts,
            win,
            RectI::new(
                l.drawer_btn.x + 3,
                l.drawer_btn.y + 2,
                (l.drawer_btn.w - 6).max(0),
                (l.drawer_btn.h - 4).max(1),
            ),
            "LOG",
            l.drawer_btn.x + 6,
            l.drawer_btn.y + (l.drawer_btn.h - 14) / 2 + 1,
            TextStyle::new(11, INK).bold(),
        );
    } else {
        draw_icon(&mut c, l.drawer_btn, IconKind::Drawer);
    }
    add_hot(
        &mut t_toolbar,
        l.drawer_btn,
        ChromeAction::ToggleDrawer,
        true,
        win,
    );

    // 4. 书签栏（仅 visible 时；所有区域在该分支内产生）。
    if let Some(bmr) = l.bookmarks {
        c.halftone(bmr, (255, 240, 200), (242, 198, 138));
        c.fill(RectI::new(0, bmr.bottom() - 2, w, 2), INK);
        let bar_btn_w = if w >= 560 { 78 } else { 44 };
        let bar_btn = inside_window(
            RectI::new(w - bar_btn_w - 6, bmr.y + 4, bar_btn_w, (bmr.h - 8).max(0)),
            bmr,
        );
        c.button(
            bar_btn,
            &ChromeAction::ToggleBookmarksBar,
            view,
            YELLOW,
            true,
            2,
        );
        emit_text(
            &mut texts,
            win,
            RectI::new(
                bar_btn.x + 4,
                bar_btn.y + 2,
                (bar_btn.w - 8).max(0),
                (bar_btn.h - 4).max(1),
            ),
            if bar_btn.w >= 60 { "Bar *" } else { "Bar" },
            bar_btn.x + 7,
            bar_btn.y + (bar_btn.h - 14) / 2 + 1,
            TextStyle::new(11, INK).bold(),
        );
        add_hot(
            &mut t_bm,
            bar_btn,
            ChromeAction::ToggleBookmarksBar,
            true,
            win,
        );

        let mut cursor = bmr.x + 10;
        let limit_right = (bar_btn.x - 8).max(cursor);
        let mut placed = 0usize;
        for b in &view.bookmarks {
            let want = (text_w(&b.title, 11) + 40).clamp(76, 196);
            if cursor + want + 6 > limit_right {
                break;
            }
            let pr = inside_window(RectI::new(cursor, bmr.y + 4, want, (bmr.h - 8).max(0)), bmr);
            if pr.w < 20 || pr.h < 12 {
                break;
            }
            let tint = if placed.is_multiple_of(2) {
                PAPER
            } else {
                (224, 248, 232)
            };
            let open_action = ChromeAction::OpenBookmark(b.id);
            c.button(pr, &open_action, view, tint, true, 2);
            c.star(pr.x + 11, pr.y + pr.h / 2, 5, Some(YELLOW));
            let has_x = pr.w >= 56;
            let text_max = if has_x { pr.w - 38 } else { pr.w - 24 };
            emit_text(
                &mut texts,
                win,
                RectI::new(pr.x + 21, pr.y + 2, text_max.max(0), (pr.h - 4).max(1)),
                &b.title,
                pr.x + 21,
                pr.y + (pr.h - 14) / 2 + 1,
                TextStyle::new(11, INK),
            );
            if has_x {
                let xr = inside_window(
                    RectI::new(pr.right() - 21, pr.y + (pr.h - 15) / 2, 15, 15),
                    win,
                );
                if xr.w > 0 && xr.h > 0 {
                    c.fill(xr, (255, 214, 220));
                    draw_icon(&mut c, xr, IconKind::Close);
                    add_hot(&mut t_bm, xr, ChromeAction::RemoveBookmark(b.id), true, win);
                }
            }
            add_hot(&mut t_bm, pr, ChromeAction::OpenBookmark(b.id), true, win);
            cursor = pr.right() + 6;
            placed += 1;
        }
        let overflow = view.bookmarks.len().saturating_sub(placed);
        if overflow > 0 && bar_btn.x - cursor >= 28 {
            emit_text(
                &mut texts,
                win,
                RectI::new(
                    cursor,
                    bmr.y + 3,
                    (bar_btn.x - cursor - 3).max(0),
                    (bmr.h - 6).max(1),
                ),
                &format!("+{overflow}"),
                cursor + 2,
                bmr.y + (bmr.h - 14) / 2 + 1,
                TextStyle::new(11, INK).bold(),
            );
        }
    }

    // 5. 查找栏。
    if let Some(fr) = l.find_bar {
        overlay.find_edit_inner = RectI::default();
        c.halftone(fr, (226, 248, 240), (170, 222, 204));
        c.fill(RectI::new(0, fr.bottom() - 2, w, 2), INK);
        let chip = inside_window(RectI::new(8, fr.y + 5, 52, (fr.h - 10).max(0)), fr);
        c.fill(chip, MINT);
        c.stroke(chip, 2, INK);
        emit_text(
            &mut texts,
            win,
            chip,
            "Find",
            chip.x + 8,
            chip.y + 3,
            TextStyle::new(11, INK).bold(),
        );

        let close_w = 28;
        let next_w = 48;
        let prev_w = 46;
        let count_w = 52;
        let right_edge = (w - 8).max(8);
        let close_r = inside_window(
            RectI::new(right_edge - close_w, fr.y + 5, close_w, (fr.h - 10).max(0)),
            win,
        );
        let next_r = inside_window(
            RectI::new(close_r.x - next_w - 4, fr.y + 5, next_w, (fr.h - 10).max(0)),
            win,
        );
        let prev_r = inside_window(
            RectI::new(next_r.x - prev_w - 4, fr.y + 5, prev_w, (fr.h - 10).max(0)),
            win,
        );
        let count_clip = inside_window(
            RectI::new(prev_r.x - count_w - 6, fr.y + 4, count_w, (fr.h - 8).max(1)),
            win,
        );
        let edit_x = chip.right() + 8;
        let edit_right = (count_clip.x - 6).max(edit_x);
        let edit_inner = inside_window(
            RectI::new(edit_x, fr.y + 5, edit_right - edit_x, (fr.h - 10).max(0)),
            win,
        );
        c.fill(
            RectI::new(
                edit_inner.x - 2,
                edit_inner.y - 2,
                edit_inner.w + 4,
                edit_inner.h + 4,
            ),
            INK,
        );
        c.fill(edit_inner, EDIT_CREAM);
        overlay.find_edit_inner = edit_inner;

        let cnt = format!("{}/{}", view.find_current, view.find_total);
        emit_text(
            &mut texts,
            win,
            count_clip,
            &cnt,
            count_clip.x + 4,
            count_clip.y + (count_clip.h - 15) / 2 + 1,
            TextStyle::new(11, INK).bold(),
        );

        let can_find = view.find_total > 0;
        c.button(prev_r, &ChromeAction::FindPrev, view, CYAN, can_find, 2);
        emit_text(
            &mut texts,
            win,
            RectI::new(
                prev_r.x + 3,
                prev_r.y + 2,
                (prev_r.w - 6).max(0),
                (prev_r.h - 4).max(1),
            ),
            "Prev",
            prev_r.x + 5,
            prev_r.y + (prev_r.h - 14) / 2 + 1,
            TextStyle::new(11, INK).bold(),
        );
        add_hot(&mut t_find, prev_r, ChromeAction::FindPrev, can_find, win);

        c.button(next_r, &ChromeAction::FindNext, view, CYAN, can_find, 2);
        emit_text(
            &mut texts,
            win,
            RectI::new(
                next_r.x + 3,
                next_r.y + 2,
                (next_r.w - 6).max(0),
                (next_r.h - 4).max(1),
            ),
            "Next",
            next_r.x + 5,
            next_r.y + (next_r.h - 14) / 2 + 1,
            TextStyle::new(11, INK).bold(),
        );
        add_hot(&mut t_find, next_r, ChromeAction::FindNext, can_find, win);

        c.button(close_r, &ChromeAction::CloseFindBar, view, PINK, true, 2);
        draw_icon(&mut c, close_r, IconKind::Close);
        add_hot(&mut t_find, close_r, ChromeAction::CloseFindBar, true, win);
    }

    // 6. 右侧抽屉（先于 viewport 几何，绝不与 viewport 重叠）。
    if let Some(dr) = l.drawer {
        c.panel(dr, PAPER, 3, 4);
        let header_h = 25.min(dr.h);
        let head = RectI::new(dr.x + 3, dr.y + 3, (dr.w - 6).max(0), header_h);
        c.fill(head, YELLOW);
        c.fill(RectI::new(head.x, head.bottom() - 2, head.w, 2), INK);
        let close_r = inside_window(
            RectI::new(head.right() - 25, head.y + 3, 20, (head.h - 6).max(0)),
            head,
        );
        emit_text(
            &mut texts,
            win,
            RectI::new(
                head.x + 7,
                head.y + 3,
                (close_r.x - head.x - 11).max(0),
                (head.h - 5).max(1),
            ),
            &format!("SNAPSHOT @{} / LOG", view.pins.len()),
            head.x + 8,
            head.y + 5,
            TextStyle::new(11, INK).bold(),
        );
        if close_r.w > 0 && close_r.h > 0 {
            c.fill(close_r, PINK);
            c.stroke(close_r, 1, INK);
            draw_icon(&mut c, close_r, IconKind::Close);
            add_hot(
                &mut t_drawer,
                close_r,
                ChromeAction::ToggleDrawer,
                true,
                win,
            );
        }

        let body_top = head.bottom() + 4;
        let body_h = (dr.bottom() - 6 - body_top).max(0);
        let pins_h = body_h * 42 / 100;
        let row_h = 22;
        let max_pin_rows = ((pins_h - 4).max(0) / row_h).min(12) as usize;
        for (idx, (reference, label)) in view.pins.iter().take(max_pin_rows).enumerate() {
            let ry = body_top + idx as i32 * row_h;
            let rr = inside_window(
                RectI::new(dr.x + 8, ry, (dr.w - 22).max(0), (row_h - 3).max(1)),
                dr,
            );
            if rr.w <= 0 || rr.h <= 0 {
                continue;
            }
            c.fill(
                rr,
                if idx.is_multiple_of(2) {
                    (255, 244, 190)
                } else {
                    (220, 244, 252)
                },
            );
            c.stroke(rr, 1, INK);
            let reftxt = if reference.starts_with('@') {
                reference.clone()
            } else {
                format!("@{reference}")
            };
            emit_text(
                &mut texts,
                win,
                rr,
                &format!("{reftxt}  {label}"),
                rr.x + 6,
                rr.y + 3,
                TextStyle::new(11, INK).bold(),
            );
            add_hot(&mut t_drawer, rr, ChromeAction::PinBadge(idx), true, win);
        }

        let div_y = (body_top + pins_h).min(dr.bottom() - 6);
        c.fill(RectI::new(dr.x + 5, div_y, (dr.w - 10).max(0), 3), INK);
        let accent = RectI::new(
            dr.x + 6,
            div_y + 3,
            (dr.w - 12).max(0),
            6.min((dr.bottom() - div_y - 6).max(0)),
        );
        c.halftone(accent, ORANGE, INK);

        let log_top = accent.bottom() + 4;
        let log_h = (dr.bottom() - 6 - log_top).max(0);
        let max_log = ((log_h / 19).max(0) as usize).min(20);
        let skip = view.drawer_log_lines.len().saturating_sub(max_log);
        for (j, line_txt) in view.drawer_log_lines.iter().skip(skip).enumerate() {
            let ry = log_top + j as i32 * 19;
            let rr = inside_window(RectI::new(dr.x + 8, ry, (dr.w - 20).max(0), 17), dr);
            if rr.w > 0 && rr.h > 0 {
                if j.is_multiple_of(2) {
                    c.fill(rr, (255, 250, 232));
                }
                emit_text(
                    &mut texts,
                    win,
                    rr,
                    line_txt,
                    rr.x + 4,
                    rr.y + 2,
                    TextStyle::new(10, INK),
                );
            }
        }
    }

    // 7. 3D 视口：3px 黑框 + 落影在外，`overlay.viewport` 内部仅放视口像素与高亮。
    c.fill(
        RectI::new(
            l.vp_frame.x + 4,
            l.vp_frame.y + 4,
            l.vp_frame.w,
            l.vp_frame.h,
        ),
        INK,
    );
    c.fill(l.vp_frame, INK);
    let vp = overlay.viewport;
    if vp.w > 0 && vp.h > 0 {
        let fallback = [44, 52, 68, 255];
        let stride = vp.w as usize * 4;
        let total_src = viewport_bgra
            .len()
            .min(stride.saturating_mul(vp.h as usize));
        for row in 0..vp.h as usize {
            let src_begin = row * stride;
            let dst_begin = ((vp.y as usize + row) * w as usize + vp.x as usize) * 4;
            if src_begin < total_src {
                let avail = (total_src - src_begin).min(stride);
                let full = avail / 4 * 4;
                c.buf[dst_begin..dst_begin + full]
                    .copy_from_slice(&viewport_bgra[src_begin..src_begin + full]);
                if full < stride {
                    let mut off = dst_begin + full;
                    while off < dst_begin + stride {
                        c.buf[off..off + 4].copy_from_slice(&fallback);
                        off += 4;
                    }
                }
            } else {
                for px in c.buf[dst_begin..dst_begin + stride].as_chunks_mut::<4>().0 {
                    px.copy_from_slice(&fallback);
                }
            }
        }

        // 查找高亮（视口局部坐标）：非当前琥珀橙 2px 边+淡染，当前亮黄粗边。
        for &(hx, hy, hw, hh, current) in &view.find_highlights_vp {
            if !hx.is_finite() || !hy.is_finite() || !hw.is_finite() || !hh.is_finite() {
                continue;
            }
            // 先在 f64 中做偏移与裁剪，避免极大有限浮点转 i32 后坐标相加溢出。
            let lx = f64::from(hx.round());
            let ly = f64::from(hy.round());
            let lw = f64::from(hw.round().max(1.0));
            let lh = f64::from(hh.round().max(1.0));
            let vx0 = f64::from(vp.x);
            let vy0 = f64::from(vp.y);
            let vx1 = vx0 + f64::from(vp.w);
            let vy1 = vy0 + f64::from(vp.h);
            let x0 = (vx0 + lx).max(vx0).min(vx1);
            let y0 = (vy0 + ly).max(vy0).min(vy1);
            let x1 = (vx0 + lx + lw).max(x0).min(vx1);
            let y1 = (vy0 + ly + lh).max(y0).min(vy1);
            let box_r = RectI::new(x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32);
            if box_r.w <= 0 || box_r.h <= 0 {
                continue;
            }
            if current {
                c.stroke(box_r, 3, YELLOW);
                c.stroke(
                    RectI::new(
                        box_r.x + 3,
                        box_r.y + 3,
                        (box_r.w - 6).max(0),
                        (box_r.h - 6).max(0),
                    ),
                    1,
                    ORANGE,
                );
            } else {
                // 25% 琥珀色淡染 + 2px 实色边。
                let inner = intersect(
                    RectI::new(
                        box_r.x + 2,
                        box_r.y + 2,
                        (box_r.w - 4).max(0),
                        (box_r.h - 4).max(0),
                    ),
                    vp,
                );
                for py in inner.y..inner.bottom() {
                    for px in inner.x..inner.right() {
                        let old = c.get(px, py);
                        let mixed = (
                            (u32::from(old.0) * 3 / 4 + 255 / 4) as u8,
                            (u32::from(old.1) * 3 / 4 + 190 / 4) as u8,
                            (u32::from(old.2) * 3 / 4 + 40 / 4) as u8,
                        );
                        c.px(px, py, mixed);
                    }
                }
                c.stroke(box_r, 2, (255, 190, 40));
            }
        }
    }

    // 8. 底部 banner 细条（NO JS / NO TLS 诚实提示常驻）+ 状态栏。
    c.fill(l.banner_strip, (28, 28, 38));
    c.fill(RectI::new(0, l.banner_strip.y, w, 2), INK);
    for x in (0..34).step_by(10) {
        c.line(
            (x, l.banner_strip.bottom()),
            (x + 8, l.banner_strip.y),
            3,
            YELLOW,
        );
    }
    let owner_clip_w = if w >= 800 { 210 } else { 120 };
    let banner_text_w = (w - 44 - owner_clip_w - 12).max(0);
    emit_text(
        &mut texts,
        win,
        RectI::new(
            40.min(w),
            l.banner_strip.y + 3,
            banner_text_w,
            (l.banner_strip.h - 4).max(1),
        ),
        &view.banner,
        40,
        l.banner_strip.y + (l.banner_strip.h - 14) / 2 + 1,
        TextStyle::new(11, YELLOW),
    );
    emit_text(
        &mut texts,
        win,
        RectI::new(
            (w - owner_clip_w - 10).max(0),
            l.banner_strip.y + 3,
            owner_clip_w.min(w),
            (l.banner_strip.h - 4).max(1),
        ),
        &view.owner_label,
        (w - owner_clip_w - 6).max(0),
        l.banner_strip.y + (l.banner_strip.h - 14) / 2 + 1,
        TextStyle::new(10, CYAN).bold(),
    );

    c.fill(l.status_bar, YELLOW);
    c.fill(RectI::new(0, l.status_bar.y, w, 3), INK);
    c.fill(
        RectI::new(0, l.status_bar.bottom() - 3, w, 3),
        (232, 176, 20),
    );
    let st_btn_w = if w >= 560 { 88 } else { 40 };
    let st_btn = inside_window(
        RectI::new(
            w - st_btn_w - 6,
            l.status_bar.y + 5,
            st_btn_w,
            (l.status_bar.h - 10).max(0),
        ),
        l.status_bar,
    );
    c.button(
        st_btn,
        &ChromeAction::ToggleBookmarksBar,
        view,
        PAPER,
        true,
        2,
    );
    emit_text(
        &mut texts,
        win,
        st_btn,
        if st_btn.w >= 60 {
            if view.bookmarks_bar_visible {
                "BAR ON"
            } else {
                "BAR OFF"
            }
        } else {
            "BAR"
        },
        st_btn.x + 6,
        st_btn.y + (st_btn.h - 14) / 2 + 1,
        TextStyle::new(10, INK).bold(),
    );
    add_hot(
        &mut t_status,
        st_btn,
        ChromeAction::ToggleBookmarksBar,
        true,
        win,
    );
    emit_text(
        &mut texts,
        win,
        RectI::new(
            10,
            l.status_bar.y + 4,
            (st_btn.x - 18).clamp(0, (w * 46 / 100).max(0)),
            (l.status_bar.h - 6).max(1),
        ),
        &view.status_line,
        10,
        l.status_bar.y + (l.status_bar.h - 16) / 2 + 1,
        TextStyle::new(12, INK).bold(),
    );

    // 9. Omnibox 建议下拉：仅在 omnibox_focused 且非空时显示，优先级高于书签/查找栏。
    if view.omnibox_focused && !view.suggestions.is_empty() {
        let card_x = l.omnibox.x.max(0);
        let card_w = (l.omnibox.w.max(40)).min((w - card_x - 4).max(0)).max(0);
        let n_rows = view.suggestions.len().min(7) as i32;
        let row_h = 30;
        let card_h = (n_rows * row_h).min((h - l.toolbar_bottom - 4).max(0));
        let card = inside_window(RectI::new(card_x, l.toolbar_bottom, card_w, card_h), win);
        c.panel(card, PAPER, 3, 4);
        for i in 0..(n_rows as usize) {
            let ry = card.y + 3 + i as i32 * row_h;
            let rr = inside_window(
                RectI::new(card.x + 3, ry, (card.w - 6).max(0), (row_h - 1).max(0)),
                card,
            );
            if rr.w <= 0 || rr.h <= 0 {
                continue;
            }
            let selected = view.selected_suggestion == Some(i);
            let bg = if selected {
                (255, 224, 96)
            } else if i.is_multiple_of(2) {
                EDIT_CREAM
            } else {
                (255, 246, 226)
            };
            c.fill(rr, bg);
            if selected {
                c.fill(RectI::new(rr.x, rr.y, 4, rr.h), PINK);
            }
            c.fill(RectI::new(rr.x, rr.bottom() - 1, rr.w, 1), (210, 196, 172));
            let (tag, tag_col) = suggestion_kind(&view.suggestions[i].kind);
            let tag_r = RectI::new(rr.x + 7, rr.y + 5, 40, (rr.h - 10).clamp(12, 20));
            c.fill(tag_r, tag_col);
            c.stroke(tag_r, 1, INK);
            emit_text(
                &mut texts,
                win,
                tag_r,
                tag,
                tag_r.x + 5,
                tag_r.y + 2,
                TextStyle::new(10, INK).bold(),
            );
            let avail = (rr.right() - tag_r.right() - 16).max(0);
            let title_clip_w = if view.suggestions[i].detail.is_empty() {
                avail
            } else {
                avail * 46 / 100
            };
            emit_text(
                &mut texts,
                win,
                RectI::new(tag_r.right() + 8, rr.y + 2, title_clip_w, (rr.h - 4).max(1)),
                &view.suggestions[i].title,
                tag_r.right() + 9,
                rr.y + (rr.h - 16) / 2 + 1,
                TextStyle::new(12, INK).bold(),
            );
            if !view.suggestions[i].detail.is_empty() {
                let dx = (tag_r.right() + 12 + title_clip_w).min(rr.right() - 2);
                emit_text(
                    &mut texts,
                    win,
                    RectI::new(
                        dx,
                        rr.y + 3,
                        (rr.right() - dx - 8).max(0),
                        (rr.h - 6).max(1),
                    ),
                    &view.suggestions[i].detail,
                    dx + 1,
                    rr.y + (rr.h - 14) / 2 + 1,
                    TextStyle::new(10, MUTED_INK).italic(),
                );
            }
            add_hot(
                &mut t_sugg,
                rr,
                ChromeAction::SelectSuggestion(i),
                true,
                win,
            );
        }
        add_hot(&mut t_sugg, card, ChromeAction::MenuSurface, true, win);
    }

    // 10. Toast 漫画卡（非交互、无热区），位于工具栏下方右端并夹在窗口内。
    if let Some(msg) = view.toast.as_deref().filter(|s| !s.is_empty()) {
        let tw = (text_w(msg, 13) + 30).clamp(120, 420).min((w - 8).max(1));
        let right_anchor = l.drawer.map(|d| d.x - 10).unwrap_or(w - 12);
        let tx = (right_anchor - tw).max(4).min((w - tw - 4).max(0)).max(0);
        let ty = (l.toolbar_bottom + 7).min((h - 36).max(0)).max(0);
        let tr = inside_window(RectI::new(tx, ty, tw.min(w), 36), win);
        c.panel(tr, MINT, 3, 4);
        c.fill(
            RectI::new(tr.x, tr.y, (tr.w / 4).max(8).min(tr.w), 4),
            YELLOW,
        );
        emit_text(
            &mut texts,
            win,
            RectI::new(tr.x + 10, tr.y + 5, (tr.w - 18).max(0), (tr.h - 10).max(1)),
            msg,
            tr.x + 11,
            tr.y + 9,
            TextStyle::new(13, INK).bold(),
        );
    }

    // 11. 主菜单下拉卡片。
    if let Some(items) = view.main_menu.as_ref() {
        let card_w = 260.min((w - 8).max(1));
        let cx = (l.menu_btn.right() - card_w)
            .min((w - card_w - 4).max(0))
            .max(0);
        let mut total_h: i32 = 33;
        for it in items {
            total_h = total_h.saturating_add(if it.label == "-" { 10 } else { 28 });
        }
        let cy = l.toolbar_bottom.min((h - total_h.min(h) - 4).max(0)).max(0);
        draw_main_menu_card(
            &mut c,
            &mut texts,
            win,
            RectI::new(cx, cy, card_w, total_h.min(h)),
            items,
            view,
            &mut t_menu,
        );
    }

    // 12. 右键上下文菜单（最高优先级热区，位置夹在窗口内）。
    if let Some(cm) = view.context_menu.as_ref() {
        let card_w = 272.min((w - 8).max(1));
        let mut total_h: i32 = 16;
        for (_, it) in &cm.items {
            total_h = total_h.saturating_add(if it.label == "-" { 10 } else { 26 });
        }
        total_h = total_h.min(h);
        let cx =
            cm.x.min(w - card_w - 4)
                .max(4)
                .min((w - card_w).max(0))
                .max(0);
        let cy =
            cm.y.min(h - total_h - 4)
                .max(4)
                .min((h - total_h).max(0))
                .max(0);
        let card = inside_window(RectI::new(cx, cy, card_w, total_h), win);
        c.panel(card, PAPER, 3, 4);
        c.fill(
            RectI::new(card.x + 3, card.y + 3, (card.w - 6).max(0), 5),
            YELLOW,
        );
        c.halftone(
            RectI::new(card.x + 3, card.y + 3, (card.w - 6).max(0), 5),
            YELLOW,
            ORANGE,
        );
        let mut ry = card.y + 10;
        for (idx, (cmd, it)) in cm.items.iter().enumerate() {
            let rh = if it.label == "-" { 10 } else { 26 };
            if ry.saturating_add(rh) > card.bottom() {
                break;
            }
            let rr = inside_window(RectI::new(card.x + 3, ry, (card.w - 6).max(0), rh), card);
            if rr.w > 0 && rr.h > 0 {
                if it.label == "-" {
                    for dx in (rr.x + 8..rr.right() - 8).step_by(8) {
                        c.fill(RectI::new(dx, rr.y + rr.h / 2, 5, 2), INK);
                    }
                } else {
                    let hovered = view.hovered_action == Some(ChromeAction::ContextCommand(*cmd));
                    let bg = if hovered && it.enabled {
                        YELLOW
                    } else if !it.enabled {
                        (232, 226, 214)
                    } else if idx.is_multiple_of(2) {
                        EDIT_CREAM
                    } else {
                        PAPER
                    };
                    c.fill(rr, bg);
                    let label_col = if it.enabled { INK } else { MUTED_INK };
                    emit_menu_row_text(
                        &mut texts,
                        win,
                        rr,
                        &it.label,
                        &it.shortcut,
                        label_col,
                        it.enabled,
                    );
                    if it.enabled {
                        add_hot(
                            &mut t_context,
                            rr,
                            ChromeAction::ContextCommand(*cmd),
                            true,
                            win,
                        );
                    }
                }
            }
            ry = ry.saturating_add(rh);
            if ry >= card.bottom() {
                break;
            }
        }
        add_hot(&mut t_context, card, ChromeAction::MenuSurface, true, win);
    }

    // 13. Chrome 风格左下角悬停链接气泡（非交互、无热区），位于状态条上方。
    if let Some(hint) = view.hover_hint.as_deref().filter(|s| !s.is_empty()) {
        let max_bw = (w * 60 / 100).max(40);
        let bw = (text_w(hint, 13) + 22)
            .clamp(80.min(max_bw), max_bw)
            .min((w - 8).max(1));
        let bh = 26.min(h);
        let bx = overlay.viewport.x.max(4).min((w - bw - 4).max(0)).max(0);
        let by = (l.bottom_top - bh - 4).max(0);
        let br = inside_window(RectI::new(bx, by, bw, bh), win);
        c.panel(br, EDIT_CREAM, 3, 3);
        emit_text(
            &mut texts,
            win,
            RectI::new(br.x + 9, br.y + 4, (br.w - 16).max(0), (br.h - 8).max(1)),
            hint,
            br.x + 10,
            br.y + 5,
            TextStyle::new(13, INK),
        );
    }

    overlay.hot_regions = t_context;
    overlay.hot_regions.extend(t_menu);
    overlay.hot_regions.extend(t_sugg);
    overlay.hot_regions.extend(t_find);
    overlay.hot_regions.extend(t_bm);
    overlay.hot_regions.extend(t_drawer);
    overlay.hot_regions.extend(t_toolbar);
    overlay.hot_regions.extend(t_tabs);
    overlay.hot_regions.extend(t_cap);
    overlay.hot_regions.extend(t_status);

    // 全局保证 alpha=255（包括外部输入 alpha 非 255 的视口像素）。
    for px in c.buf.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    (c.buf, overlay, texts)
}

fn emit_menu_row_text(
    texts: &mut Vec<TextDraw>,
    win: RectI,
    row: RectI,
    label: &str,
    shortcut: &str,
    color: Rgb,
    enabled: bool,
) {
    let sc_w = if shortcut.is_empty() {
        0
    } else {
        (text_w(shortcut, 11) + 14).min(row.w * 45 / 100)
    };
    let label_w = (row.w - 20 - sc_w).max(0);
    emit_text(
        texts,
        win,
        RectI::new(row.x + 9, row.y + 3, label_w, (row.h - 6).max(1)),
        label,
        row.x + 10,
        row.y + (row.h - 15) / 2 + 1,
        TextStyle {
            size: 12,
            bold: enabled,
            italic: false,
            underline: false,
            color,
        },
    );
    if sc_w > 0 {
        let sx = (row.right() - sc_w - 8).max(row.x + 4);
        emit_text(
            texts,
            win,
            RectI::new(
                sx,
                row.y + 4,
                (row.right() - sx - 8).max(0),
                (row.h - 8).max(1),
            ),
            shortcut,
            sx,
            row.y + (row.h - 14) / 2 + 1,
            TextStyle::new(10, MUTED_INK),
        );
    }
}

fn draw_main_menu_card(
    c: &mut Canvas,
    texts: &mut Vec<TextDraw>,
    win: RectI,
    card: RectI,
    items: &[MenuItem],
    view: &ChromeViewState,
    hot: &mut Vec<HotRegion>,
) {
    let card = inside_window(card, win);
    c.panel(card, PAPER, 3, 4);
    let hh = 23.min(card.h);
    let head = RectI::new(card.x + 3, card.y + 3, (card.w - 6).max(0), hh);
    c.halftone(head, YELLOW, ORANGE);
    c.fill(RectI::new(head.x, head.bottom() - 2, head.w, 2), INK);
    emit_text(
        texts,
        win,
        head,
        "MENU",
        head.x + 11,
        head.y + 4,
        TextStyle::new(11, INK).bold(),
    );
    let mut ry = card.y + 28;
    for (i, it) in items.iter().enumerate() {
        let rh = if it.label == "-" { 10 } else { 28 };
        if ry.saturating_add(rh) > card.bottom() {
            break;
        }
        let rr = inside_window(RectI::new(card.x + 3, ry, (card.w - 6).max(0), rh), card);
        if rr.w > 0 && rr.h > 0 {
            if it.label == "-" {
                for dx in (rr.x + 8..rr.right() - 8).step_by(8) {
                    c.fill(RectI::new(dx, rr.y + rr.h / 2, 5, 2), INK);
                }
            } else {
                let hovered = view.hovered_action == Some(ChromeAction::RunMainMenu(i));
                let bg = if hovered && it.enabled {
                    YELLOW
                } else if !it.enabled {
                    (232, 226, 214)
                } else if i.is_multiple_of(2) {
                    EDIT_CREAM
                } else {
                    PAPER
                };
                c.fill(rr, bg);
                let col = if it.enabled { INK } else { MUTED_INK };
                emit_menu_row_text(texts, win, rr, &it.label, &it.shortcut, col, it.enabled);
                if it.enabled {
                    add_hot(hot, rr, ChromeAction::RunMainMenu(i), true, win);
                }
            }
        }
        ry = ry.saturating_add(rh);
        if ry >= card.bottom() {
            break;
        }
    }
    add_hot(hot, card, ChromeAction::MenuSurface, true, win);
}

/// 纯布局测量：直接返回与 `render_toon_chrome` 完全一致的视口内部矩形，不做像素绘制。
/// 供宿主先测得 3D 视口尺寸再渲染场景，避免每帧多做一遍完整软件界面绘制。
pub fn viewport_rect_for_size(width: usize, height: usize, view: &ChromeViewState) -> RectI {
    let w = width.min(MAX_DIM) as i32;
    let h = height.min(MAX_DIM) as i32;
    build_full_layout(w, h, view).vp
}

/// 首个命中的 `enabled` 区域胜出；无命中（如 3D 视口内部）返回 `None`。
///
/// 精确语义：`overlay.hot_regions.iter().find(|r| r.enabled && r.rect.contains(x, y))`
/// 并克隆其 `action`。
pub fn hit_test_chrome(overlay: &ChromeOverlay, x: i32, y: i32) -> Option<ChromeAction> {
    overlay
        .hot_regions
        .iter()
        .find(|r| r.enabled && r.rect.contains(x, y))
        .map(|r| r.action.clone())
}
