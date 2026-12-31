//! P18-04 S3：`chrome_layout_rules` 纯几何、热区与安全槽位规则直接集成测试。

use aiweb_ego::chrome_layout_rules::{
    build_full_layout, build_layout, find_highlight_rect, first_enabled_hit, inside_window,
    intersect, push_hot_region, tab_slot_end_x, tab_slot_start_x, tab_strip_zones, Layout, RectI,
};
use aiweb_ego::toon_chrome::{ChromeAction, ChromeViewState, HotRegion, RectI as ChromeRectI};

fn assert_inside(child: RectI, parent: RectI) {
    assert!(child.w >= 0 && child.h >= 0, "negative size: {child:?}");
    assert!(
        child.x >= parent.x && child.y >= parent.y,
        "outside origin: {child:?} vs {parent:?}"
    );
    assert!(
        i64::from(child.right()) <= i64::from(parent.right())
            && i64::from(child.bottom()) <= i64::from(parent.bottom()),
        "outside extent: {child:?} vs {parent:?}"
    );
}

fn assert_layout_in_window(l: &Layout) {
    let win = l.win;
    for r in [
        l.caption,
        l.cap_min,
        l.cap_max,
        l.cap_close,
        l.tab_strip,
        l.toolbar,
        l.omnibox,
        l.omnibox_inner,
        l.scheme_chip,
        l.star_btn,
        l.zoom_btn,
        l.go_btn,
        l.menu_btn,
        l.drawer_btn,
        l.banner_strip,
        l.status_bar,
        l.vp_frame,
        l.vp,
    ] {
        assert_inside(r, win);
    }
    for r in l
        .nav
        .into_iter()
        .chain(l.find_toggle_btn)
        .chain(l.bookmarks)
        .chain(l.find_bar)
        .chain(l.drawer)
    {
        assert_inside(r, win);
    }
}

#[test]
fn recti_contains_boundaries_and_saturating_right_bottom() {
    let r = RectI::new(10, 20, 5, 4);
    assert!(r.contains(10, 20));
    assert!(r.contains(14, 23));
    assert!(!r.contains(15, 23), "right edge must be exclusive");
    assert!(!r.contains(14, 24), "bottom edge must be exclusive");
    assert!(!r.contains(9, 20), "left edge before origin excluded");
    assert!(!r.contains(10, 19), "top edge before origin excluded");
}

#[test]
fn recti_type_shared_with_toon_chrome_and_saturation() {
    let same: ChromeRectI = RectI::new(1, 2, 3, 4);
    assert_eq!(
        same,
        ChromeRectI {
            x: 1,
            y: 2,
            w: 3,
            h: 4
        }
    );
    let extreme = RectI::new(i32::MAX - 3, i32::MAX - 2, 100, 100);
    assert_eq!(extreme.right(), i32::MAX);
    assert_eq!(extreme.bottom(), i32::MAX);
    assert!(extreme.contains(i32::MAX - 1, i32::MAX - 1));
    assert!(!extreme.contains(i32::MAX, i32::MAX));
    assert!(!RectI::new(0, 0, 0, 5).contains(0, 1));
    assert!(!RectI::new(0, 0, 5, -1).contains(0, 0));
}

#[test]
fn intersect_and_inside_window_clamp_to_bounds() {
    let a = RectI::new(0, 0, 100, 100);
    let b = RectI::new(80, 90, 50, 50);
    let c = intersect(a, b);
    assert_eq!(c, RectI::new(80, 90, 20, 10));
    let outside = inside_window(RectI::new(-50, 120, 30, 10), a);
    assert_eq!(outside.w, 0);
    assert!(outside.h >= 0);
    let empty = intersect(RectI::new(200, 200, 10, 10), a);
    assert!(empty.w == 0 && empty.h == 0);
    assert_inside(inside_window(RectI::new(-500, -500, 2000, 2000), a), a);
}

#[test]
fn build_layout_height_scale_and_narrow_toolbar_boundaries() {
    for (w, h) in [
        (1360, 860),
        (800, 600),
        (1280, 720),
        (800, 460),
        (800, 230),
        (559, 459),
        (560, 460),
        (200, 400),
        (199, 400),
        (40, 40),
        (10, 5),
        (0, 0),
    ] {
        let l = build_layout(w, h);
        assert_layout_in_window(&l);
        assert_eq!(l.caption.x, 0);
        assert_eq!(l.tab_strip.y, l.caption.bottom());
        assert_eq!(l.toolbar.y, l.tab_strip.bottom());
        assert_eq!(l.toolbar_bottom, l.toolbar.bottom());
        assert_eq!(l.status_bar.bottom(), h);
    }
    let full = build_layout(1000, 460);
    assert_eq!(full.caption.h, 34);
    assert_eq!(full.tab_strip.h, 38);
    assert_eq!(full.toolbar.h, 46);
    let half = build_layout(1000, 230);
    assert_eq!(half.caption.h, 17);
    assert_eq!(half.tab_strip.h, 19);
    assert_eq!(half.toolbar.h, 23);
}

#[test]
fn full_layout_optional_bars_drawer_and_extreme_sizes_never_panic() {
    for &(w, h) in &[
        (0, 0),
        (39, 50),
        (500, 300),
        (699, 460),
        (700, 460),
        (1920, 1080),
        (i32::MAX, i32::MAX),
        (i32::MIN, i32::MIN),
    ] {
        for bm in [false, true] {
            for find in [false, true] {
                for drawer in [false, true] {
                    let mut view = ChromeViewState {
                        bookmarks_bar_visible: bm,
                        find_open: find,
                        drawer_open: drawer,
                        ..ChromeViewState::default()
                    };
                    let l = build_full_layout(w.max(0), h.max(0), &view);
                    assert_layout_in_window(&l);
                    assert!(l.bookmarks.is_some() == bm || (bm && l.toolbar_bottom >= l.win.h));
                    if let (Some(dr), vp) = (l.drawer, l.vp) {
                        assert!(
                            vp.right() <= dr.x || vp.w == 0 || dr.w == 0,
                            "viewport overlaps drawer"
                        );
                    }
                    view.drawer_open = false;
                    let _ = build_full_layout(w, h, &view);
                }
            }
        }
    }
}

#[test]
fn tab_strip_zones_thresholds_and_space_cap() {
    let empty = tab_strip_zones(1280, 0);
    assert_eq!(empty.space_zone_w, 0);
    assert_eq!(empty.inner_x, 7);
    assert_eq!(empty.nt_w, 32);
    let with_spaces = tab_strip_zones(1280, 20);
    assert!(with_spaces.space_zone_w > 0);
    assert!(with_spaces.space_zone_w <= with_spaces.inner_right - with_spaces.inner_x);
    assert_eq!(
        with_spaces.space_zone_x + with_spaces.space_zone_w,
        with_spaces.inner_right
    );
    assert!(with_spaces.tabs_zone_w >= 0);

    for w in [0, 1, 39, 40, 559, 560, 699, 700, 8192, i32::MAX] {
        for ns in [0usize, 1, 3, 1000, usize::MAX] {
            let z = tab_strip_zones(w, ns);
            assert!(z.inner_x >= 0 && z.inner_right >= z.inner_x);
            assert!(z.space_zone_w >= 0 && z.space_zone_x >= z.inner_x);
            assert!(z.space_zone_x.saturating_sub(z.space_zone_w) <= z.inner_right);
            assert!(z.tabs_zone_w >= 0);
        }
    }
}

#[test]
fn tab_slot_safe_math_exact_boundaries_and_huge_counts() {
    assert_eq!(tab_slot_start_x(7, 100, 0, 4), 7);
    assert_eq!(tab_slot_start_x(7, 100, 1, 4), 32);
    assert_eq!(tab_slot_start_x(7, 100, 2, 4), 57);
    assert_eq!(tab_slot_start_x(7, 100, 3, 4), 82);
    assert_eq!(tab_slot_end_x(7, 100, 3, 4), 107);
    assert_eq!(tab_slot_start_x(7, 100, 4, 4), 107);
    assert_eq!(tab_slot_start_x(7, 100, 0, 0), 7);

    let (ix, zw, n) = (100i32, i32::MAX, 1_000_000_007usize);
    for i in [0usize, 1, 2, n / 2, n - 2, n - 1, n, usize::MAX] {
        let a = tab_slot_start_x(ix, zw, i, n);
        let b = tab_slot_end_x(ix, zw, i, n);
        assert!(
            (a >= ix && b >= a) || b == i32::MAX,
            "slot order broken: {a} -> {b}"
        );
    }
    for n_tabs in [1usize, 7, 12345, usize::MAX] {
        let mut prev = tab_slot_start_x(0, i32::MAX, 0, n_tabs);
        for k in 1..64usize {
            let cur = tab_slot_start_x(0, i32::MAX, k.saturating_mul(n_tabs / 65), n_tabs);
            assert!(cur >= prev);
            prev = cur;
        }
    }
}

#[test]
fn push_hot_region_clips_and_rejects_non_positive() {
    let win = RectI::new(0, 0, 100, 100);
    let mut v = Vec::new();
    push_hot_region(
        &mut v,
        RectI::new(-10, 10, 30, 20),
        ChromeAction::Back,
        false,
        win,
    );
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].rect, RectI::new(0, 10, 20, 20));
    assert!(!v[0].enabled);

    push_hot_region(
        &mut v,
        RectI::new(0, 0, 0, 10),
        ChromeAction::NewTab,
        true,
        win,
    );
    push_hot_region(
        &mut v,
        RectI::new(0, 0, 10, -1),
        ChromeAction::NewTab,
        true,
        win,
    );
    push_hot_region(
        &mut v,
        RectI::new(200, 200, 10, 10),
        ChromeAction::NewTab,
        true,
        win,
    );
    assert_eq!(
        v.len(),
        1,
        "zero/negative/fully outside rects must not push"
    );
}

#[test]
fn first_enabled_hit_priority_and_right_bottom_exclusivity() {
    let regions = vec![
        HotRegion {
            rect: RectI::new(0, 0, 10, 10),
            action: ChromeAction::CloseWindow,
            enabled: false,
        },
        HotRegion {
            rect: RectI::new(0, 0, 10, 10),
            action: ChromeAction::Back,
            enabled: true,
        },
        HotRegion {
            rect: RectI::new(5, 5, 20, 20),
            action: ChromeAction::Home,
            enabled: true,
        },
    ];
    assert_eq!(first_enabled_hit(&regions, 0, 0), Some(ChromeAction::Back));
    assert_eq!(first_enabled_hit(&regions, 9, 9), Some(ChromeAction::Back));
    assert_eq!(
        first_enabled_hit(&regions, 10, 9),
        Some(ChromeAction::Home),
        "x==10 is outside first region and inside second"
    );
    assert_eq!(
        first_enabled_hit(&regions, 10, 10),
        Some(ChromeAction::Home)
    );
    assert_eq!(first_enabled_hit(&regions, 25, 25), None);
    assert_eq!(first_enabled_hit(&regions, -1, 0), None);
}

#[test]
fn find_highlight_rect_clips_extreme_floats_and_rejects_invalid() {
    let vp = RectI::new(50, 100, 200, 120);
    assert_eq!(
        find_highlight_rect(vp, 10.0, 20.0, 30.0, 15.0),
        Some(RectI::new(60, 120, 30, 15))
    );
    assert_eq!(
        find_highlight_rect(vp, -100.0, -100.0, 400.0, 400.0),
        Some(RectI::new(50, 100, 200, 120))
    );
    assert_eq!(find_highlight_rect(vp, -500.0, 10.0, 10.0, 10.0), None);
    assert_eq!(
        find_highlight_rect(vp, 0.0, 0.0, 0.0, 0.0),
        Some(RectI::new(50, 100, 1, 1))
    );
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(find_highlight_rect(vp, bad, 0.0, 10.0, 10.0), None);
        assert_eq!(find_highlight_rect(vp, 0.0, bad, 10.0, 10.0), None);
    }
    assert_eq!(find_highlight_rect(vp, 3e38, -3e38, 3e38, 3e38), None);
    let huge = find_highlight_rect(vp, -10.0, 10.0, 3e38, 3e38).expect("huge finite rect clipped");
    assert_inside(huge, vp);
    assert_eq!(
        find_highlight_rect(RectI::new(0, 0, 0, 100), 0.0, 0.0, 10.0, 10.0),
        None
    );
}

#[test]
fn narrow_window_sweep_all_toolbar_and_caption_rects_stay_bounded() {
    for w in 0..600i32 {
        let l = build_layout(w, 460);
        assert_layout_in_window(&l);
        for pair in l.nav.windows(2) {
            // 按钮允许在极窄宽度下压扁，但均不得反向或越界。
            assert!(pair[0].right() <= pair[1].right() || pair[0].w == 0);
        }
        let zones = tab_strip_zones(w, 5);
        let mut last = zones.inner_x;
        for i in 0..37usize {
            let sx0 = tab_slot_start_x(zones.inner_x, zones.tabs_zone_w, i, 37);
            let sx1 = tab_slot_end_x(zones.inner_x, zones.tabs_zone_w, i, 37);
            assert!(sx0 >= last && sx1 >= sx0);
            last = sx1;
        }
    }
}
