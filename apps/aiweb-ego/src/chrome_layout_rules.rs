//! P18-04 S3：从 `toon_chrome` 抽出的纯布局几何、安全槽位与热区命中规则。
//!
//! 本模块只做纯数据计算（不依赖 Canvas、Win32 或外部 crate）：窗口/标题栏/标签栏/
//! 工具栏高度与边界矩形、可选条与抽屉堆叠、标签槽位防溢出坐标、查找高亮裁剪框、
//! 热区裁剪构造与按优先级首个启用热区命中。渲染器 `toon_chrome` 复用这些纯函数。

use crate::toon_chrome::{ChromeAction, ChromeViewState, HotRegion};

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

pub fn intersect(a: RectI, b: RectI) -> RectI {
    let x0 = a.x.max(b.x).min(b.right());
    let y0 = a.y.max(b.y).min(b.bottom());
    let x1 = a.right().min(b.right()).max(x0);
    let y1 = a.bottom().min(b.bottom()).max(y0);
    RectI::new(
        x0,
        y0,
        x1.saturating_sub(x0).max(0),
        y1.saturating_sub(y0).max(0),
    )
}

pub fn inside_window(r: RectI, win: RectI) -> RectI {
    intersect(r, win)
}

pub fn push_hot_region(
    v: &mut Vec<HotRegion>,
    r: RectI,
    action: ChromeAction,
    enabled: bool,
    win: RectI,
) {
    let r = inside_window(r, win);
    if r.w > 0 && r.h > 0 {
        v.push(HotRegion {
            rect: r,
            action,
            enabled,
        });
    }
}

/// 纯命中规则：按切片顺序返回首个 `enabled` 且包含 `(x, y)` 的热区动作。
pub fn first_enabled_hit(regions: &[HotRegion], x: i32, y: i32) -> Option<ChromeAction> {
    regions
        .iter()
        .find(|r| r.enabled && r.rect.contains(x, y))
        .map(|r| r.action.clone())
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub win: RectI,
    pub caption: RectI,
    pub cap_min: RectI,
    pub cap_max: RectI,
    pub cap_close: RectI,
    pub tab_strip: RectI,
    pub toolbar: RectI,
    pub toolbar_bottom: i32,
    pub nav: [RectI; 4],
    pub omnibox: RectI,
    pub omnibox_inner: RectI,
    pub scheme_chip: RectI,
    pub star_btn: RectI,
    pub zoom_btn: RectI,
    pub go_btn: RectI,
    pub find_toggle_btn: Option<RectI>,
    pub menu_btn: RectI,
    pub drawer_btn: RectI,
    pub bookmarks: Option<RectI>,
    pub find_bar: Option<RectI>,
    pub stack_bottom: i32,
    pub banner_strip: RectI,
    pub status_bar: RectI,
    pub bottom_top: i32,
    pub drawer: Option<RectI>,
    pub vp_frame: RectI,
    pub vp: RectI,
}

pub fn build_layout(width: i32, height: i32) -> Layout {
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
    let toolbar = RectI::new(0, cap_h.saturating_add(tab_h), width, tool_h);
    let toolbar_bottom = toolbar.bottom();

    // 标题栏右侧三枚按钮。
    let cb_w = if width >= 200 {
        30
    } else {
        (width.saturating_sub(8).max(0) / 4).max(0)
    };
    let cb_h = (cap_h - 8).clamp(0, 26);
    let cb_gap = if width >= 200 { 5 } else { 1 };
    let cb_right = width.saturating_sub(width.min(6)).max(0);
    let close_x = cb_right.saturating_sub(cb_w).max(0);
    let max_x = close_x.saturating_sub(cb_gap).saturating_sub(cb_w).max(0);
    let min_x = max_x.saturating_sub(cb_gap).saturating_sub(cb_w).max(0);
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
                nx0.saturating_add((i as i32).saturating_mul(nb.saturating_add(ng))),
                toolbar.y.saturating_add((tool_h - nb).max(0) / 2),
                nb,
                nb,
            ),
            toolbar,
        );
    }
    let nav_end = nav.iter().map(|r| r.right()).max().unwrap_or(nx0);

    let rmargin = if narrow { 3 } else { 7 };
    let btn_h = (tool_h - 12).clamp(0, 32);
    let by = toolbar.y.saturating_add((tool_h - btn_h).max(0) / 2);
    let (go_w, ft_w, menu_w, dr_w, rgap) = if narrow {
        (28, 0, 24, 32, 2)
    } else {
        (38, 30, 34, 46, 5)
    };
    let drawer_right = width.saturating_sub(rmargin).max(0);
    let drawer_btn = inside_window(
        RectI::new(drawer_right.saturating_sub(dr_w), by, dr_w, btn_h),
        win,
    );
    let menu_btn = inside_window(
        RectI::new(
            drawer_btn.x.saturating_sub(rgap).saturating_sub(menu_w),
            by,
            menu_w,
            btn_h,
        ),
        win,
    );
    let find_toggle_btn = if ft_w > 0 {
        let r = inside_window(
            RectI::new(
                menu_btn.x.saturating_sub(rgap).saturating_sub(ft_w),
                by,
                ft_w,
                btn_h,
            ),
            win,
        );
        Some(r)
    } else {
        None
    };
    let left_of_menu_group = find_toggle_btn.map(|r| r.x).unwrap_or(menu_btn.x);
    let go_btn = inside_window(
        RectI::new(
            left_of_menu_group.saturating_sub(rgap).saturating_sub(go_w),
            by,
            go_w,
            btn_h,
        ),
        win,
    );

    let ob_x = nav_end.saturating_add(if narrow { 4 } else { 8 });
    let ob_right = go_btn
        .x
        .saturating_sub(if narrow { 3 } else { 8 })
        .max(ob_x);
    let ob_h = (tool_h - 12).clamp(0, 34);
    let ob_y = toolbar.y.saturating_add((tool_h - ob_h).max(0) / 2);
    let omnibox = inside_window(
        RectI::new(ob_x, ob_y, ob_right.saturating_sub(ob_x).max(0), ob_h),
        win,
    );

    let star_w = if narrow { 20 } else { 26 };
    let zoom_w = if narrow { 34 } else { 50 };
    let star_btn = inside_window(
        RectI::new(
            omnibox.right().saturating_sub(star_w).saturating_sub(5),
            omnibox.y.saturating_add(4),
            star_w,
            (ob_h - 8).max(0),
        ),
        omnibox,
    );
    let zoom_btn = inside_window(
        RectI::new(
            star_btn.x.saturating_sub(zoom_w).saturating_sub(3),
            omnibox.y + 4,
            zoom_w,
            (ob_h - 8).max(0),
        ),
        omnibox,
    );
    let chip_w = if narrow { 34 } else { 50 };
    let scheme_chip = inside_window(
        RectI::new(
            omnibox.x.saturating_add(5),
            omnibox.y.saturating_add(4),
            chip_w,
            (ob_h - 8).max(0),
        ),
        omnibox,
    );
    let inner_x = scheme_chip.right().saturating_add(5);
    let inner_right = zoom_btn.x.saturating_sub(5).max(inner_x);
    let omnibox_inner = inside_window(
        RectI::new(
            inner_x,
            omnibox.y.saturating_add(5),
            inner_right.saturating_sub(inner_x).max(0),
            (ob_h - 10).max(0),
        ),
        omnibox,
    );

    // 底部 banner 细条 + 状态栏。
    let status_y = height.saturating_sub(status_h).max(0);
    let banner_y = status_y.saturating_sub(banner_h).max(0);
    let status_bar = RectI::new(0, status_y, width, status_h.min(height));
    let banner_strip = RectI::new(0, banner_y, width, status_y.saturating_sub(banner_y).max(0));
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

pub fn build_full_layout(width: i32, height: i32, view: &ChromeViewState) -> Layout {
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
        let dx = width.saturating_sub(dw).saturating_sub(6).max(0);
        let dy = l
            .stack_bottom
            .saturating_add(2)
            .min(l.bottom_top.max(l.stack_bottom));
        let db = l.bottom_top.saturating_sub(4).max(dy);
        Some(inside_window(
            RectI::new(
                dx,
                dy,
                width.saturating_sub(dx).min(dw).max(0),
                db.saturating_sub(dy),
            ),
            l.win,
        ))
    } else {
        None
    };

    let left = if width >= 40 { 8 } else { 0 };
    let right_limit = l
        .drawer
        .map(|d| d.x.saturating_sub(6))
        .unwrap_or_else(|| width.saturating_sub(left))
        .max(left);
    let top = l.stack_bottom.saturating_add(5).min(l.bottom_top);
    let bottom = l.bottom_top.saturating_sub(4).max(top);
    let frame = inside_window(
        RectI::new(
            left,
            top,
            right_limit.saturating_sub(left).max(0),
            bottom.saturating_sub(top),
        ),
        l.win,
    );
    let vp = inside_window(
        RectI::new(
            frame.x.saturating_add(3),
            frame.y.saturating_add(3),
            frame.w.saturating_sub(6).max(0),
            frame.h.saturating_sub(6).max(0),
        ),
        frame,
    );
    l.vp_frame = frame;
    l.vp = vp;
    l
}

/// 标签栏横向分区（内部留白、Space chips 预留区、NewTab 按钮宽度与标签区宽度）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabStripZones {
    pub inner_x: i32,
    pub inner_right: i32,
    pub space_zone_w: i32,
    pub space_zone_x: i32,
    pub nt_w: i32,
    pub tabs_zone_w: i32,
}

/// 纯标签栏分区计算；使用 i64 中间量与饱和运算保证极端宽度不溢出。
pub fn tab_strip_zones(width: i32, spaces_count: usize) -> TabStripZones {
    let w = width;
    let inner_x = if w >= 40 { 7 } else { 0 };
    let inner_right = w.saturating_sub(if w >= 40 { 7 } else { 0 }).max(inner_x);
    let inner_w = inner_right.saturating_sub(inner_x);
    let space_zone_w = if spaces_count == 0 {
        0
    } else {
        let cap = (i64::from(inner_w) * if w >= 700 { 38 } else { 32 } / 100).max(0);
        let per_space: u64 = if w >= 700 { 104 } else { 66 };
        let want = (spaces_count as u64)
            .saturating_mul(per_space)
            .min(cap as u64) as i64;
        cap.min(want) as i32
    };
    let space_zone_x = inner_right.saturating_sub(space_zone_w).max(inner_x);
    let nt_w = if w >= 560 { 32 } else { 22 };
    let right_margin_for_spaces = if space_zone_w > 0 { 4 } else { 0 };
    let tabs_zone_right = space_zone_x
        .saturating_sub(nt_w)
        .saturating_sub(6)
        .saturating_sub(right_margin_for_spaces)
        .max(inner_x);
    let tabs_zone_w = tabs_zone_right.saturating_sub(inner_x).max(0);
    TabStripZones {
        inner_x,
        inner_right,
        space_zone_w,
        space_zone_x,
        nt_w,
        tabs_zone_w,
    }
}

/// 安全槽位起点 x：在 `i < n_tabs` 时按 `tabs_zone_w * i / n_tabs` 以 i64 计算并饱和相加；
/// `i >= n_tabs` 返回区右端，`n_tabs == 0` 返回 `inner_x`，绝不溢出。
pub fn tab_slot_start_x(inner_x: i32, tabs_zone_w: i32, i: usize, n_tabs: usize) -> i32 {
    let abs_w = u128::from(i64::from(tabs_zone_w).unsigned_abs());
    let fits_i64_product =
        (i as u128) <= (i64::MAX as u128) / abs_w.max(1) && (n_tabs as u128) <= i64::MAX as u128;
    if !fits_i64_product {
        if n_tabs == 0 {
            return inner_x;
        }
        if i >= n_tabs {
            return inner_x.saturating_add(tabs_zone_w);
        }
        let wide = (i128::from(tabs_zone_w) * i as i128 / n_tabs as i128)
            .clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32;
        return inner_x.saturating_add(wide);
    }
    if n_tabs > 0 {
        if i < n_tabs {
            inner_x.saturating_add((i64::from(tabs_zone_w) * i as i64 / n_tabs as i64) as i32)
        } else {
            inner_x.saturating_add(tabs_zone_w)
        }
    } else {
        inner_x
    }
}

/// 安全槽位终点 x，等价于第 `i` 个槽位的右边界（即下一槽位起点）。
pub fn tab_slot_end_x(inner_x: i32, tabs_zone_w: i32, i: usize, n_tabs: usize) -> i32 {
    tab_slot_start_x(inner_x, tabs_zone_w, i.saturating_add(1), n_tabs)
}

/// 纯查找高亮框裁剪：视口尺寸非正、任一输入非有限或裁剪后面积为空时返回 `None`。
/// 全程在 f64 中做偏移与边界夹紧，避免极大有限浮点转 i32 后坐标相加溢出。
pub fn find_highlight_rect(vp: RectI, hx: f32, hy: f32, hw: f32, hh: f32) -> Option<RectI> {
    let viewport = if vp.w > 0 && vp.h > 0 { Some(vp) } else { None };
    match viewport {
        None => None,
        Some(vp) if hx.is_finite() && hy.is_finite() && hw.is_finite() && hh.is_finite() => {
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
            if box_r.w > 0 && box_r.h > 0 {
                Some(box_r)
            } else {
                None
            }
        }
        Some(_) => None,
    }
}
