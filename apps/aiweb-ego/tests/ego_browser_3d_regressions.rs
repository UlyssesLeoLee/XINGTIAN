//! P13 `aiweb-ego` 3D 浏览辅助守卫（SEC v1.10 模块 04）。
//!
//! 诚实边界：本套件验证的是原生纯 Rust 网页内核子集（HTML/CSS 子集解析与布局、
//! 回环 HTTP / 本地 file / 内置 about 资源加载、软件 BGRA 光栅化与 3D 投影）与
//! `BrowserSession` 绑定的 3D 交互；**无 JavaScript、无 TLS/HTTPS**，默认公网出站关闭。
//! 不证明 Chromium/完整浏览器兼容性，不构成安全验收、OS 沙箱证明、持久审计证据或
//! ego(lite) 功能对等；3D 窗口本体在测试中以纯逻辑/离屏方式验证，绝不打开阻塞 GUI。

#[path = "../src/main.rs"]
mod app;

#[allow(unused_imports)]
use app::ego; // legacy render3d.rs refers to crate::ego when included via #[path]

use std::fs;
use std::path::PathBuf;

use app::browser_window::dispatch_scene_click;
use app::contract;
use app::scene3d::{
    map_quad_point, render_browser_scene, scene_click_target, DockAction, SceneClickTarget,
    ScreenRect, MAX_3D_PINS,
};
use app::workspace::{
    local_path_to_file_url, BrowserWorkspace, MAX_LOG_LINES, PAGE_TEX_H, PAGE_TEX_W,
};

struct TempSite {
    root: PathBuf,
    dir: PathBuf,
    index: PathBuf,
}

impl TempSite {
    fn new(tag: &str, extra_links: usize) -> Self {
        let root = std::env::temp_dir().join(format!("aiweb-ego-p13-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("目录 space");
        fs::create_dir_all(&dir).expect("create temp site dir");
        let mut fillers = String::new();
        for i in 0..32 {
            fillers.push_str(&format!(
                "<p>Filler paragraph {i} to extend page height beyond viewport.</p>"
            ));
        }
        let mut extra = String::new();
        for i in 0..extra_links {
            extra.push_str(&format!(
                "<p><a href=\"second.html#k{i}\">Extra Link {i}</a></p>"
            ));
        }
        let index_html = format!(
            r##"<html><head><title>Space One Local Page</title>
<style>
body {{ background-color: #F4FAFF; color: #101820; font-size: 15px; }}
.swatch {{ background-color: #22C55E; width: 360px; height: 90px; padding: 6px; margin: 8px; }}
</style></head><body>
<h1>Local Index</h1>
<div class="swatch">Green accent block</div>
<p><a href="second.html">Next Local Page</a></p>
<p><a href="http://example.com/public">Public Egress Link</a></p>
<p><button>Plain Button</button> <input type="text" value="sample"></p>
{extra}{fillers}
</body></html>"##
        );
        let second_html = r##"<html><head><title>Second Local Page</title></head><body>
<h1>Second Page</h1>
<p><a href="index.html">Return Index Link</a></p>
<p><a href="about:styles">Styles Link</a></p>
</body></html>"##;
        let index = dir.join("index.html");
        let second = dir.join("second.html");
        fs::write(&index, index_html).expect("write index");
        fs::write(&second, second_html).expect("write second");
        Self { root, dir, index }
    }

    fn index_path_str(&self) -> String {
        self.index.to_string_lossy().into_owned()
    }
}

impl Drop for TempSite {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn center_of(rect: ScreenRect) -> (f32, f32) {
    (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5)
}

fn overlaps(a: ScreenRect, b: ScreenRect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn bilinear_quad(quad: [(f32, f32); 4], u: f32, v: f32) -> (f32, f32) {
    let [tl, tr, br, bl] = quad;
    (
        (1.0 - u) * (1.0 - v) * tl.0 + u * (1.0 - v) * tr.0 + u * v * br.0 + (1.0 - u) * v * bl.0,
        (1.0 - u) * (1.0 - v) * tl.1 + u * (1.0 - v) * tr.1 + u * v * br.1 + (1.0 - u) * v * bl.1,
    )
}

fn screen_for_pin_entry(
    ws: &BrowserWorkspace,
    overlay_quad: [(f32, f32); 4],
    entry_rect: aiweb_core::layout::Rect,
) -> (f32, f32, f32, f32) {
    let u = ((entry_rect.x + entry_rect.w * 0.5) / PAGE_TEX_W as f32).clamp(0.0, 1.0);
    let v = ((entry_rect.y + entry_rect.h * 0.5 - ws.active_session().scroll_y())
        / PAGE_TEX_H as f32)
        .clamp(0.0, 1.0);
    let (sx, sy) = bilinear_quad(overlay_quad, u, v);
    (sx, sy, u, v)
}

#[test]
fn red_p13_ego_workspace_drives_real_browser_sessions_per_space() {
    use aiweb_core::browser::BrowserSession;

    // 链接真实 aiweb-core 依赖并使用真实 BrowserSession 类型（功能断言为主）。
    let toml = include_str!("../Cargo.toml");
    assert!(toml.contains("dependencies") && toml.contains("iweb-core"));
    assert!(include_str!("../../../Cargo.lock").contains("\"aiweb-core\""));
    assert!(include_str!("../src/workspace.rs").contains("BrowserSession::new"));

    assert_eq!(
        BrowserWorkspace::new(Some("bad"), None).err(),
        Some(contract::UNKNOWN_SPACE.to_string())
    );
    assert_eq!(
        BrowserWorkspace::new(Some("space-omega"), None).err(),
        Some(contract::UNKNOWN_SPACE.to_string())
    );

    let mut ws = BrowserWorkspace::new(Some("space-alpha"), None).expect("workspace");
    let _: &BrowserSession = ws.active_session();
    assert_eq!(ws.space_count(), 4);
    assert_eq!(ws.active_index(), 0);
    assert_eq!(ws.scope(), "full");
    assert_eq!(ws.active_session().current_url(), "about:home");
    assert!(ws.pins_generation() == ws.active_session().generation() && !ws.pins().is_empty());

    assert!(!ws.select_space(4));
    assert!(!ws.select_space(usize::MAX));
    assert_eq!(ws.active_index(), 0);
    assert_eq!(
        ws.select_space_by_id("not-a-space"),
        Err(contract::UNKNOWN_SPACE)
    );
    assert_eq!(ws.select_space_by_id("space-beta"), Ok(()));
    assert_eq!(ws.active_index(), 1);
    assert_eq!(ws.select_space_by_id("space-alpha"), Ok(()), "alpha exists");

    let site = TempSite::new("spaces", 0);
    ws.open_target(&site.index_path_str())
        .expect("alpha local file");
    let alpha_url = ws.active_session().current_url().to_string();
    let alpha_title = ws.active_session().title().to_string();
    assert_eq!(alpha_title, "Space One Local Page");
    assert!(alpha_url.starts_with("file://") && alpha_url.contains("%20"));
    let alpha_pins = ws.pins().len();
    assert!(ws
        .pins()
        .iter()
        .any(|p| p.label.contains("Next Local Page")));

    assert!(ws.select_space(2)); // space-gamma
    assert_eq!(ws.active_session().current_url(), "about:home");
    ws.open_target("about:guide").expect("gamma guide");
    assert_eq!(ws.active_session().title(), "Browser Guide & 3D Controls");
    assert_eq!(ws.active_session().current_url(), "about:guide");
    assert_eq!(
        ws.active_session().back_count(),
        1,
        "independent history (home -> guide)"
    );
    // 切换 Space 后 pins 立即刷新属于当前 active session 的实时 DOM。
    assert!(ws
        .pins()
        .iter()
        .any(|p| p.href.as_deref() == Some("about:styles")));
    assert!(!ws
        .pins()
        .iter()
        .any(|p| p.label.contains("Next Local Page")));

    ws.open_target("about:styles").expect("gamma styles");
    assert_eq!(ws.active_session().back_count(), 2);
    assert!(ws.select_space(0));
    assert_eq!(ws.active_session().current_url(), alpha_url);
    assert_eq!(ws.active_session().title(), alpha_title);
    assert_eq!(ws.pins().len(), alpha_pins);
    assert!(ws
        .pins()
        .iter()
        .any(|p| p.label.contains("Next Local Page")));
    assert_eq!(ws.sessions()[2].current_url(), "about:styles");
    assert_eq!(ws.sessions()[2].back_count(), 2);

    // scope viewport / full 过滤与非法 scope 保持 pins/scope 不变。
    let full_info = ws.take_snapshot("full").expect("full snapshot");
    ws.set_scope("viewport").expect("viewport scope");
    assert_eq!(ws.scope(), "viewport");
    assert!(ws.pins().len() <= full_info.refs.len());
    let saved_scope = ws.scope().to_string();
    let saved_pins_len = ws.pins().len();
    let saved_gen = ws.pins_generation();
    assert_eq!(ws.set_scope("everything"), Err("InvalidScope".to_string()));
    assert_eq!(ws.scope(), saved_scope);
    assert_eq!(ws.pins().len(), saved_pins_len);
    assert_eq!(ws.pins_generation(), saved_gen);

    // 长页面底部链接在 full 下出现、viewport 下被过滤（视口高 480）。
    let long_html_dir = &site.dir;
    let long_path = long_html_dir.join("long.html");
    let mut long_html = String::from("<html><body><p>top</p>");
    for i in 0..60 {
        long_html.push_str(&format!("<p>Spacer text line {i}</p>"));
    }
    long_html.push_str("<p><a href=\"second.html\">Bottom Far Link</a></p></body></html>");
    fs::write(&long_path, long_html).unwrap();
    ws.open_target(&long_path.to_string_lossy())
        .expect("long page");
    ws.set_scope("viewport").unwrap();
    assert!(!ws
        .pins()
        .iter()
        .any(|p| p.label.contains("Bottom Far Link")));
    ws.set_scope("full").unwrap();
    assert!(ws
        .pins()
        .iter()
        .any(|p| p.label.contains("Bottom Far Link")));
}

#[test]
fn red_p13_ego_3d_viewport_maps_click_to_page_hit_test_and_navigation() {
    let site = TempSite::new("raycast", 0);
    let mut ws = BrowserWorkspace::new(None, Some(&site.index_path_str())).expect("open local");
    let home_url = ws.active_session().current_url().to_string();

    // 倾斜透视 3D 视口：屏幕点 -> scene_click_target(PageUv) -> viewport_click -> 真实导航。
    let page_bgra = ws.render_active_page_bgra(PAGE_TEX_W, PAGE_TEX_H);
    let (_, overlay) = render_browser_scene(
        &ws, &page_bgra, PAGE_TEX_W, PAGE_TEX_H, 0.16, 0.11, 1100, 700,
    );
    let link_entry = ws
        .pins()
        .iter()
        .find(|p| p.label.contains("Next Local Page"))
        .expect("link pin")
        .clone();
    let rect = link_entry.rect.expect("rect");
    let (sx, sy, u, v) = screen_for_pin_entry(&ws, overlay.page_quad_screen, rect);
    let target = scene_click_target(&overlay, sx, sy).expect("hit page quad");
    let SceneClickTarget::PageUv(uu, vv) = target else {
        panic!("expected PageUv, got {target:?}");
    };
    assert!((uu - u).abs() < 0.01 && (vv - v).abs() < 0.01);
    assert_eq!(
        map_quad_point((sx, sy), overlay.page_quad_screen)
            .unwrap()
            .0,
        uu
    );

    // 经由共享点击分发入口驱动真实视口命中测试。
    dispatch_scene_click(&mut ws, &overlay, SceneClickTarget::PageUv(uu, vv));
    assert!(ws.active_session().current_url().ends_with("second.html"));
    assert_eq!(ws.active_session().title(), "Second Local Page");

    ws.go_back()
        .expect("back")
        .then_some(())
        .expect("went back");
    assert_eq!(ws.active_session().current_url(), home_url);

    // 空白非交互区域点击返回 Ok(false) 且不改变 URL。
    let mut blank_uv = None;
    for iy in 1..20 {
        for ix in 1..20 {
            let bu = ix as f32 / 20.0;
            let bv = iy as f32 / 20.0;
            let px = bu * PAGE_TEX_W as f32;
            let py_page = bv * PAGE_TEX_H as f32 + ws.active_session().scroll_y();
            if aiweb_core::layout::hit_test(ws.active_session().layout(), px, py_page).is_none() {
                blank_uv = Some((bu, bv));
                break;
            }
        }
        if blank_uv.is_some() {
            break;
        }
    }
    let (bu, bv) = blank_uv.expect("found blank region");
    let (bsx, bsy) = bilinear_quad(overlay.page_quad_screen, bu, bv);
    let Some(SceneClickTarget::PageUv(click_u, click_v)) = scene_click_target(&overlay, bsx, bsy)
    else {
        panic!("expected blank page UV");
    };
    assert_eq!(
        ws.viewport_click(click_u * PAGE_TEX_W as f32, click_v * PAGE_TEX_H as f32),
        Ok(false)
    );
    assert_eq!(ws.active_session().current_url(), home_url);

    // 公网 href 经真实 3D 点击也受默认 EgressPolicy::LoopbackOnly 拒绝，URL 与代际不变。
    let public_entry = ws
        .pins()
        .iter()
        .find(|p| p.label.contains("Public Egress Link"))
        .expect("public pin")
        .clone();
    let (psx, psy, _, _) =
        screen_for_pin_entry(&ws, overlay.page_quad_screen, public_entry.rect.unwrap());
    let Some(SceneClickTarget::PageUv(pu, pv)) = scene_click_target(&overlay, psx, psy) else {
        panic!("expected public link UV");
    };
    let gen_before = ws.active_session().generation();
    let err = ws
        .viewport_click(pu * PAGE_TEX_W as f32, pv * PAGE_TEX_H as f32)
        .expect_err("public egress blocked");
    assert!(err.contains("egress_blocked"), "unexpected error {err}");
    assert_eq!(ws.active_session().current_url(), home_url);
    assert_eq!(ws.active_session().generation(), gen_before);
    assert!(ws
        .last_error()
        .is_some_and(|e| e.contains("egress_blocked")));
}

#[test]
fn red_p13_ego_3d_snapshot_pins_come_from_live_dom_and_activate_links() {
    let site = TempSite::new("pins", 2);
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_target(&site.index_path_str()).unwrap();

    assert!(!ws.pins().is_empty());
    for (i, pin) in ws.pins().iter().enumerate() {
        assert_eq!(pin.reference, format!("@{}", i + 1));
        assert!(pin.rect.is_some(), "live DOM rect for {pin:?}");
        assert!(ws
            .active_session()
            .layout()
            .interactives
            .iter()
            .any(|r| { r.node_id == pin.node_id && r.label == pin.label }));
    }

    let (_, overlay) = render_browser_scene(
        &ws,
        &ws.render_active_page_bgra(PAGE_TEX_W, PAGE_TEX_H),
        PAGE_TEX_W,
        PAGE_TEX_H,
        0.05,
        0.04,
        1000,
        650,
    );
    assert_eq!(overlay.pin_badges.len(), ws.pins().len().min(MAX_3D_PINS));
    assert_eq!(overlay.pin_badges[0].0, ws.pins()[0].reference);
    let badge_center = center_of(overlay.pin_badges[0].1);
    assert_eq!(
        scene_click_target(&overlay, badge_center.0, badge_center.1),
        Some(SceneClickTarget::Pin(0))
    );

    // 点击 3D badge 对应的共享 Pin 分发，导航真实 DOM href。
    let link_idx = ws
        .pins()
        .iter()
        .position(|p| p.label.contains("Next Local Page"))
        .expect("link pin index");
    let link_ref = ws.pins()[link_idx].reference.clone();
    let result = ws.activate_pin(&link_ref).expect("activate pin");
    assert!(result.ends_with("second.html"));
    assert_eq!(ws.active_session().current_url(), result);
    assert_eq!(ws.pins_generation(), ws.active_session().generation());

    // 非链接控件激活返回标签且不导航。
    ws.go_home().unwrap();
    ws.open_target(&site.index_path_str()).unwrap();
    let btn_ref = ws
        .pins()
        .iter()
        .find(|p| p.role == "button")
        .expect("button ref")
        .reference
        .clone();
    let url_before_btn = ws.active_session().current_url().to_string();
    let label = ws.activate_pin(&btn_ref).expect("button label");
    assert_eq!(label, "Plain Button");
    assert_eq!(ws.active_session().current_url(), url_before_btn);

    // 直接推进会话 generation（绕过 workspace 刷新）使 pins 过期。
    ws.active_session_mut().reload().expect("manual reload");
    assert_ne!(ws.pins_generation(), ws.active_session().generation());
    assert_eq!(ws.resolve_pin("@1").unwrap_err(), "StaleSnapshot");
    assert_eq!(ws.activate_pin("@1").unwrap_err(), "StaleSnapshot");
    assert_eq!(ws.resolve_pin("not-a-ref").unwrap_err(), "StaleSnapshot");
    let (_, stale_overlay) = render_browser_scene(
        &ws,
        &ws.render_active_page_bgra(PAGE_TEX_W, PAGE_TEX_H),
        PAGE_TEX_W,
        PAGE_TEX_H,
        0.0,
        0.05,
        1000,
        650,
    );
    assert!(
        stale_overlay.pin_badges.is_empty(),
        "stale pins not drawn live"
    );
    assert!(ws.last_error().is_none());

    // 重新快照后恢复有效，非法引用返回 InvalidLocator。
    ws.take_snapshot("full").unwrap();
    assert_eq!(ws.resolve_pin("@1").unwrap().reference, "@1");
    assert_eq!(ws.resolve_pin("@9999").unwrap_err(), "InvalidLocator");
    assert_eq!(ws.resolve_pin("1").unwrap_err(), "InvalidLocator");
}

#[test]
fn red_p13_ego_3d_scene_renders_page_texture_and_zbuffer_toon_frame() {
    let site = TempSite::new("frame", 40);
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    ws.open_target(&site.index_path_str()).unwrap();

    let page_bgra = ws.render_active_page_bgra(PAGE_TEX_W, PAGE_TEX_H);
    assert_eq!(page_bgra.len(), PAGE_TEX_W * PAGE_TEX_H * 4);
    assert!(page_bgra.as_chunks::<4>().0.iter().any(|px| px[3] == 255));
    assert!(page_bgra
        .as_chunks::<4>()
        .0
        .iter()
        .any(|px| px[..3] != [255, 255, 255]));

    let (frame_a, overlay) = render_browser_scene(
        &ws, &page_bgra, PAGE_TEX_W, PAGE_TEX_H, 0.10, 0.08, 1200, 760,
    );
    let (frame_b, overlay_b) = render_browser_scene(
        &ws, &page_bgra, PAGE_TEX_W, PAGE_TEX_H, 0.10, 0.08, 1200, 760,
    );
    assert_eq!(frame_a, frame_b, "software 3D frame deterministic");
    assert_eq!(frame_a.len(), 1200 * 760 * 4);
    assert_eq!(overlay.page_quad_screen, overlay_b.page_quad_screen);
    assert_eq!(overlay.pin_badges, overlay_b.pin_badges);
    assert_eq!(overlay.space_cards, overlay_b.space_cards);
    assert_eq!(overlay.dock_buttons, overlay_b.dock_buttons);

    assert_eq!(overlay.space_cards.len(), 4);
    assert_eq!(overlay.pin_badges.len(), MAX_3D_PINS);
    let expected_docks = [
        DockAction::Back,
        DockAction::Forward,
        DockAction::Reload,
        DockAction::Home,
    ];
    assert_eq!(overlay.dock_buttons.len(), 4);
    for (i, (action, rect)) in overlay.dock_buttons.iter().enumerate() {
        assert_eq!(*action, expected_docks[i]);
        let (cx, cy) = center_of(*rect);
        assert_eq!(
            scene_click_target(&overlay, cx, cy),
            Some(SceneClickTarget::Dock(*action))
        );
        assert!((0.0..1200.0).contains(&cx) && (0.0..760.0).contains(&cy));
    }
    for (i, (reference, rect)) in overlay.pin_badges.iter().enumerate() {
        let (cx, cy) = center_of(*rect);
        assert_eq!(
            scene_click_target(&overlay, cx, cy),
            Some(SceneClickTarget::Pin(i)),
            "pin {reference} center"
        );
        assert!(rect.x >= 0.0 && rect.y >= 0.0);
        assert!(rect.x + rect.w <= 1200.0 && rect.y + rect.h <= 760.0);
        for (_, other) in overlay.pin_badges.iter().skip(i + 1) {
            assert!(!overlaps(*rect, *other), "badges must not overlap");
        }
    }
    for (i, (space_idx, rect)) in overlay.space_cards.iter().enumerate() {
        assert_eq!(*space_idx, i);
        let (cx, cy) = center_of(*rect);
        assert_eq!(
            scene_click_target(&overlay, cx, cy),
            Some(SceneClickTarget::Space(i))
        );
    }
    let q_center = bilinear_quad(overlay.page_quad_screen, 0.5, 0.5);
    assert!(matches!(
        scene_click_target(&overlay, q_center.0, q_center.1),
        Some(SceneClickTarget::PageUv(u, v)) if u > 0.4 && u < 0.6 && v > 0.4 && v < 0.6
    ));
    // 默认 yaw/pitch 下 dock 与页面、Space 卡片、pin 标签互不重叠。
    let q_rect = {
        let min_x = overlay
            .page_quad_screen
            .iter()
            .map(|p| p.0)
            .fold(f32::MAX, f32::min);
        let min_y = overlay
            .page_quad_screen
            .iter()
            .map(|p| p.1)
            .fold(f32::MAX, f32::min);
        let max_x = overlay
            .page_quad_screen
            .iter()
            .map(|p| p.0)
            .fold(f32::MIN, f32::max);
        let max_y = overlay
            .page_quad_screen
            .iter()
            .map(|p| p.1)
            .fold(f32::MIN, f32::max);
        ScreenRect {
            x: min_x,
            y: min_y,
            w: max_x - min_x,
            h: max_y - min_y,
        }
    };
    for (_, dock) in &overlay.dock_buttons {
        assert!(!overlaps(*dock, q_rect));
        for (_, card) in &overlay.space_cards {
            assert!(!overlaps(*dock, *card));
        }
        for (_, badge) in &overlay.pin_badges {
            assert!(!overlaps(*dock, *badge));
        }
    }
    for (_, card) in &overlay.space_cards {
        assert!(!overlaps(*card, q_rect));
    }

    // 真实页面像素纹理被采样到 3D 屏幕：绿色色块颜色出现在场景帧中。
    let green = (34u8, 197u8, 94u8);
    let green_bgra = [green.2, green.1, green.0, 255u8];
    assert!(page_bgra.as_chunks::<4>().0.contains(&green_bgra));
    assert!(frame_a.as_chunks::<4>().0.contains(&green_bgra));

    // 黑色描边与卡通分段色阶（黄/橙 bezel 上至少存在两种不同亮度色阶）。
    let black_count = frame_a
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] == 0 && px[1] == 0 && px[2] == 0)
        .count();
    assert!(black_count > 500, "cartoon black outline pixels");
    let mut yellow_shades = std::collections::BTreeSet::new();
    for px in frame_a.as_chunks::<4>().0 {
        if px[2] > 130 && px[0] < 90 && px[1] > 70 {
            yellow_shades.insert([px[0], px[1], px[2]]);
        }
    }
    assert!(
        yellow_shades.len() >= 2,
        "toon band shades present: {yellow_shades:?}"
    );
    assert!(include_str!("../src/scene3d.rs").contains("if z < zbuf[idx]"));

    // z-buffer 前后遮挡验证：页面中心的实时 3D pin 菱形覆盖在页面上方产生像素变化，
    // 而过期 pins 不绘制时对应位置保持纯页面纹理。
    let before_manual_stale = frame_a.clone();
    ws.active_session_mut().reload().unwrap();
    let (_, stale_overlay) = render_browser_scene(
        &ws, &page_bgra, PAGE_TEX_W, PAGE_TEX_H, 0.10, 0.08, 1200, 760,
    );
    let (frame_no_pins, _) = render_browser_scene(
        &ws, &page_bgra, PAGE_TEX_W, PAGE_TEX_H, 0.10, 0.08, 1200, 760,
    );
    assert!(stale_overlay.pin_badges.is_empty());
    assert_ne!(
        before_manual_stale, frame_no_pins,
        "3D pin markers occlude background/page in z-buffer"
    );

    // 短纹理切片、0 宽高均安全不 panic。
    let (short_tex_frame, _) = render_browser_scene(
        &ws,
        &page_bgra[..16],
        PAGE_TEX_W,
        PAGE_TEX_H,
        0.0,
        0.05,
        320,
        240,
    );
    assert_eq!(short_tex_frame.len(), 320 * 240 * 4);
    let (empty_frame, empty_overlay) =
        render_browser_scene(&ws, &page_bgra, PAGE_TEX_W, PAGE_TEX_H, 0.0, 0.0, 0, 400);
    assert!(empty_frame.is_empty());
    assert!(empty_overlay.pin_badges.is_empty());
    assert!(empty_overlay.space_cards.is_empty());
    let (empty_frame_h, _) =
        render_browser_scene(&ws, &page_bgra, PAGE_TEX_W, PAGE_TEX_H, 0.0, 0.0, 400, 0);
    assert!(empty_frame_h.is_empty());

    // 小尺寸下 pin_badges 仍全部在屏幕内且互不重叠。
    for (w, h) in [(640usize, 400usize), (800, 500)] {
        let ws_live = BrowserWorkspace::new(None, Some(&site.index_path_str())).unwrap();
        let tex = ws_live.render_active_page_bgra(PAGE_TEX_W, PAGE_TEX_H);
        let (_, ov) = render_browser_scene(&ws_live, &tex, PAGE_TEX_W, PAGE_TEX_H, 0.0, 0.05, w, h);
        assert_eq!(ov.pin_badges.len(), MAX_3D_PINS);
        for (i, (_, r)) in ov.pin_badges.iter().enumerate() {
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w as f32 && r.y + r.h <= h as f32);
            for (_, r2) in ov.pin_badges.iter().skip(i + 1) {
                assert!(!overlaps(*r, *r2));
            }
        }
    }
}

#[test]
fn red_p13_ego_control_actions_nav_back_forward_reload_url_and_policy() {
    let site = TempSite::new("controls", 0);
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    assert_eq!(ws.go_back(), Ok(false));
    assert_eq!(ws.active_session().current_url(), "about:home");

    ws.open_target("about:guide").unwrap();
    ws.open_target(&site.index_path_str()).unwrap();
    let local_url = ws.active_session().current_url().to_string();
    assert!(ws.active_session().back_count() >= 2);
    assert_eq!(ws.go_back(), Ok(true));
    assert_eq!(ws.active_session().current_url(), "about:guide");
    assert_eq!(ws.go_forward(), Ok(true));
    assert_eq!(ws.active_session().current_url(), local_url);
    assert_eq!(ws.pins_generation(), ws.active_session().generation());

    ws.go_home().unwrap();
    assert_eq!(ws.active_session().current_url(), "about:home");
    assert_eq!(ws.go_forward(), Ok(false));
    assert_eq!(ws.go_back(), Ok(true));
    assert_eq!(ws.active_session().current_url(), local_url);

    // 3D 场景 dock 命中目标经共享分发函数驱动真实历史与导航。
    let tex = ws.render_active_page_bgra(PAGE_TEX_W, PAGE_TEX_H);
    let (_, overlay) =
        render_browser_scene(&ws, &tex, PAGE_TEX_W, PAGE_TEX_H, 0.0, 0.05, 1000, 640);
    let find_dock = |action: DockAction| {
        overlay
            .dock_buttons
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, r)| center_of(*r))
            .unwrap()
    };
    let (dx, dy) = find_dock(DockAction::Back);
    let back_target = scene_click_target(&overlay, dx, dy).expect("dock target");
    assert_eq!(back_target, SceneClickTarget::Dock(DockAction::Back));
    dispatch_scene_click(&mut ws, &overlay, back_target);
    assert_eq!(ws.active_session().current_url(), "about:guide");

    let fwd_target = scene_click_target(
        &overlay,
        find_dock(DockAction::Forward).0,
        find_dock(DockAction::Forward).1,
    )
    .unwrap();
    dispatch_scene_click(&mut ws, &overlay, fwd_target);
    assert_eq!(ws.active_session().current_url(), local_url);

    let reload_target = scene_click_target(
        &overlay,
        find_dock(DockAction::Reload).0,
        find_dock(DockAction::Reload).1,
    )
    .unwrap();
    let gen_before_reload = ws.active_session().generation();
    dispatch_scene_click(&mut ws, &overlay, reload_target);
    assert!(ws.active_session().generation() > gen_before_reload);
    assert_eq!(ws.pins_generation(), ws.active_session().generation());

    let home_target = scene_click_target(
        &overlay,
        find_dock(DockAction::Home).0,
        find_dock(DockAction::Home).1,
    )
    .unwrap();
    dispatch_scene_click(&mut ws, &overlay, home_target);
    assert_eq!(ws.active_session().current_url(), "about:home");

    // 公网出站与 HTTPS 策略阻断保持页面、代际、pins 不变。
    ws.open_target("about:guide").unwrap();
    let url_before = ws.active_session().current_url().to_string();
    let gen_before = ws.active_session().generation();
    let pins_before = ws.pins().len();
    let pins_gen_before = ws.pins_generation();
    let egress_err = ws.open_target("http://example.com/").unwrap_err();
    assert!(egress_err.contains("egress_blocked"), "{egress_err}");
    assert_eq!(ws.active_session().current_url(), url_before);
    assert_eq!(ws.active_session().generation(), gen_before);
    assert_eq!(ws.pins().len(), pins_before);
    assert_eq!(ws.pins_generation(), pins_gen_before);
    assert_eq!(ws.last_error(), Some(egress_err.as_str()));

    let tls_err = ws.open_target("https://example.com/").unwrap_err();
    assert!(tls_err.contains("https_tls_unsupported"), "{tls_err}");
    assert_eq!(ws.active_session().current_url(), url_before);
    assert_eq!(ws.active_session().generation(), gen_before);
    assert_eq!(ws.open_target("   "), Err("empty_url".to_string()));

    // 本地带空格路径与相对链接打开。
    let direct_file_url = local_path_to_file_url(&site.index_path_str());
    assert!(direct_file_url.starts_with("file:///") && direct_file_url.contains("%20"));
    ws.open_target(&site.index_path_str()).unwrap();
    ws.open_target("second.html").unwrap();
    assert_eq!(ws.active_session().title(), "Second Local Page");
    assert!(ws.active_session().current_url().starts_with("file://"));

    // 有界日志（最多 64 行、按时间顺序）。
    for _ in 0..90 {
        let _ = ws.open_target("");
    }
    let logs = ws.log_lines();
    assert_eq!(logs.len(), MAX_LOG_LINES);
    assert_eq!(
        logs.last().map(String::as_str),
        Some("open failed: empty_url")
    );
}

#[test]
fn red_p13_ego_user_control_state_blocks_agent_actions_in_3d_console() {
    let mut ws = BrowserWorkspace::new(None, None).unwrap();
    let e0 = ws.epoch();
    assert!(!ws.owner_is_user());
    ws.agent_open_url(e0, "about:guide")
        .expect("agent navigate e0");
    assert_eq!(ws.active_session().current_url(), "about:guide");

    let styles_ref = ws
        .pins()
        .iter()
        .find(|p| p.href.as_deref() == Some("about:styles"))
        .expect("guide styles link")
        .reference
        .clone();
    ws.agent_activate_pin(e0, &styles_ref)
        .expect("agent pin e0");
    assert_eq!(ws.active_session().current_url(), "about:styles");
    ws.agent_open_url(e0, "about:guide").unwrap();

    // hand_off 进入用户控制态并提升 epoch。
    let e1 = ws.hand_off("user control test").expect("handoff");
    assert!(e1 > e0);
    assert!(ws.owner_is_user());
    assert_eq!(ws.active_session().epoch(), e1);

    // 旧 epoch 优先报 StaleLease，当前 epoch 在用户控制态报 Unauthorized，页面/代际不变。
    let url_now = ws.active_session().current_url().to_string();
    let gen_now = ws.active_session().generation();
    assert_eq!(
        ws.agent_open_url(e0, "about:home"),
        Err("StaleLease".to_string())
    );
    assert_eq!(
        ws.agent_open_url(ws.epoch(), "about:home"),
        Err("Unauthorized".to_string())
    );
    assert_eq!(
        ws.agent_open_url(e0, "about:home"),
        Err("StaleLease".to_string())
    );
    assert_eq!(
        ws.agent_activate_pin(e0, "@1"),
        Err("StaleLease".to_string())
    );
    assert_eq!(
        ws.agent_activate_pin(ws.epoch(), "@1"),
        Err("Unauthorized".to_string())
    );
    assert_eq!(ws.active_session().current_url(), url_now);
    assert_eq!(ws.active_session().generation(), gen_now);

    // 用户来源动作在用户控制态下仍可正常工作。
    ws.open_target("about:styles")
        .expect("user open under user control");
    assert_eq!(ws.active_session().current_url(), "about:styles");
    ws.go_home().expect("user home");
    assert_eq!(ws.active_session().current_url(), "about:home");

    // 重复 user_takeover 幂等保护返回 Conflict；显式 user_release 铸造新 epoch 并封住旧 epoch。
    assert_eq!(ws.user_takeover(), Err("Conflict".to_string()));
    assert!(ws.owner_is_user());
    let release_epoch = ws.user_release().expect("release to agent");
    assert!(release_epoch > e1);
    assert!(!ws.owner_is_user());
    assert_eq!(
        ws.agent_open_url(e1, "about:guide"),
        Err("StaleLease".to_string())
    );
    assert_eq!(
        ws.agent_open_url(e0, "about:guide"),
        Err("StaleLease".to_string())
    );
    ws.agent_open_url(release_epoch, "about:guide")
        .expect("fresh epoch works");
    assert_eq!(ws.active_session().current_url(), "about:guide");

    // 另一个 Space 从未接管时 user_takeover 直接生效并阻断 Agent。
    let mut ws2 = BrowserWorkspace::new(Some("space-beta"), None).unwrap();
    let old = ws2.epoch();
    let taken = ws2.user_takeover().expect("takeover from agent");
    assert!(taken > old && ws2.owner_is_user());
    assert_eq!(
        ws2.agent_open_url(old, "about:home"),
        Err("StaleLease".to_string())
    );
    assert_eq!(
        ws2.agent_open_url(taken, "about:home"),
        Err("Unauthorized".to_string())
    );
}
