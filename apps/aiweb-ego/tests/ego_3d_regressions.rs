//! P11-01 美式卡通真 3D 管线与窗口布局红测（纯 std 软件光栅化）。
//!
//! 边界声明：验证透视投影、z-buffer、卡通平涂与黑色粗描边的确定性像素输出；
//! 不代表浏览器渲染引擎、DOM 布局或安全验收。

#[path = "../src/main.rs"]
mod app;

use app::{contract, ego, render3d, window};

fn pixel(buf: &[u8], width: usize, x: usize, y: usize) -> (u8, u8, u8, u8) {
    let o = (y * width + x) * 4;
    (buf[o + 2], buf[o + 1], buf[o], buf[o + 3])
}

fn overlaps(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn rects(layout: window::UiLayout) -> [(i32, i32, i32, i32); 10] {
    [
        layout.banner,
        layout.space_list,
        layout.viewport,
        layout.log_list,
        layout.btn_space_next,
        layout.btn_space_prev,
        layout.btn_snapshot,
        layout.btn_handoff,
        layout.btn_takeover,
        layout.btn_exit,
    ]
}

#[test]
fn red_p11_01_3d_perspective_projection_depth() {
    let near = render3d::perspective_project(
        render3d::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 1.0,
        },
        0.0,
        0.0,
        320,
        200,
    )
    .expect("near");
    let far = render3d::perspective_project(
        render3d::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 7.0,
        },
        0.0,
        0.0,
        320,
        200,
    )
    .expect("far");
    assert_eq!(near.0, 160.0);
    assert!(near.1 > 100.0);
    assert!(near.2 < far.2);
    assert!(far.0 >= near.0);
    let shifted = render3d::perspective_project(
        render3d::Vec3 {
            x: 2.0,
            y: 0.0,
            z: 1.0,
        },
        0.0,
        0.0,
        320,
        200,
    )
    .expect("shifted");
    assert!(shifted.0 > near.0);
}

#[test]
fn red_p11_01_3d_near_plane_clipping() {
    assert!(render3d::perspective_project(
        render3d::Vec3 {
            x: 0.0,
            y: 0.0,
            z: -50.0
        },
        0.0,
        0.0,
        320,
        200,
    )
    .is_none());
    assert!(render3d::perspective_project(
        render3d::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0
        },
        0.0,
        0.0,
        0,
        0,
    )
    .is_none());
    assert!(render3d::perspective_project(
        render3d::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 2.0
        },
        0.0,
        0.0,
        320,
        200,
    )
    .is_some());
}

#[test]
fn red_p11_01_3d_z_buffer_occlusion() {
    let src = include_str!("../src/render3d.rs");
    assert!(src.contains("let mut zbuf = vec![f32::INFINITY; width * height]"));
    assert!(src.contains("if z < zbuf[idx]"));
    assert!(src.contains("let inv_z = w0 * inv_z0 + w1 * inv_z1 + w2 * inv_z2"));
    let fixture = ego::EgoFixture::new(None).expect("default");
    let width = 320;
    // 选中块抬高以避免底部裁切；取其与远景蓝色块在屏幕上重叠且更近的 yaw/pitch 视角。
    let frame = render3d::render_frame(&fixture, 4.71, 0.12, width, 200);
    // 选中 Space 更靠近相机且更大：其中心应为黄色卡通色，不被远景蓝色方块覆盖。
    let (r, g, b, a) = pixel(&frame, width, 154, 138);
    assert_eq!(a, 255);
    assert!(
        r > 150 && g > 100 && b < 100,
        "selected cube center: {r},{g},{b}"
    );
    for y in 132..=140 {
        for x in 142..=147 {
            let (r, g, b, _) = pixel(&frame, width, x, y);
            assert!(
                !(b > 150 && r < 100),
                "far blue cube leaked through near cube at ({x},{y}): {r},{g},{b}"
            );
        }
    }
}

#[test]
fn red_p11_01_3d_toon_color_bands() {
    let fixture = ego::EgoFixture::new(None).expect("default");
    let frame = render3d::render_frame(&fixture, 0.18, 0.08, 320, 200);
    let mut cartoon_colors = std::collections::BTreeSet::new();
    for p in frame.as_chunks::<4>().0 {
        let (r, g, b) = (p[2], p[1], p[0]);
        if b > 150 && g > 100 && r < 150 {
            continue; // 天空蓝 / 网点
        }
        if r > 230 && g > 220 && b > 190 {
            continue; // 纸张色
        }
        cartoon_colors.insert((r, g, b));
    }
    assert!(
        cartoon_colors.len() >= 6,
        "expected multiple discrete toon shades, got {}",
        cartoon_colors.len()
    );
    assert!(include_str!("../src/render3d.rs").contains("离散 3 段色阶"));
}

#[test]
fn red_p11_01_3d_black_thick_outline() {
    let fixture = ego::EgoFixture::new(None).expect("default");
    let frame = render3d::render_frame(&fixture, 0.0, 0.0, 320, 200);
    let black = frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] == 0 && p[1] == 0 && p[2] == 0 && p[3] == 255)
        .count();
    assert!(black > 200, "expected thick black outlines, got {black}");
    let src = include_str!("../src/render3d.rs");
    assert!(src.contains("inverted hull"));
    assert!(src.contains("HULL_DEPTH_BIAS"));
    assert!(src.contains("draw_thick_line"));
}

#[test]
fn red_p11_01_3d_yaw_rotation_changes_frame() {
    let fixture = ego::EgoFixture::new(None).expect("default");
    let a = render3d::render_frame(&fixture, 0.0, 0.0, 240, 160);
    let b = render3d::render_frame(&fixture, 0.45, 0.0, 240, 160);
    let c = render3d::render_frame(&fixture, 0.0, 0.30, 240, 160);
    assert_ne!(a, b);
    assert_ne!(a, c);
}

#[test]
fn red_p11_01_3d_layout_non_overlapping() {
    let mut sorted = window::CONTROL_IDS;
    sorted.sort_unstable();
    for pair in sorted.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
    for (w, h) in [(240, 200), (640, 480), (1024, 720), (1920, 1080)] {
        let all = rects(window::ui_layout(w, h));
        for (i, a) in all.iter().enumerate() {
            assert!(a.0 >= 12 && a.1 >= 12);
            assert!(a.2 > 0 && a.3 > 0);
            assert!(a.0 + a.2 <= w.max(240));
            assert!(a.1 + a.3 <= h.max(260));
            for (j, b) in all.iter().enumerate() {
                if i != j {
                    assert!(!overlaps(*a, *b), "overlap {i}/{j} at {w}x{h}");
                }
            }
        }
    }
}

#[test]
fn red_p11_01_3d_banner_declares_fixture_boundary() {
    assert_eq!(window::CONTROL_LABELS[0], contract::MODE_BANNER);
    assert!(contract::MODE_BANNER.contains("NOT headless kernel"));
    assert!(contract::MODE_BANNER.contains("NOT browser/DOM/JS/sandbox"));
    assert_eq!(contract::STYLE_ID, "american_cartoon_true_3d");
    assert!(contract::BOUNDARY.contains("EGO_SEMANTIC_REFERENCE_FIXTURE_ONLY"));
    let fixture = ego::EgoFixture::new(None).expect("default");
    assert_eq!(fixture.viewport_lines()[0], contract::MODE_BANNER);
    let window_src = include_str!("../src/window.rs");
    assert!(window_src.contains("Ego-style Cartoon 3D (fixture) | NOT headless kernel"));
}

#[test]
fn red_p11_01_3d_control_labels_complete() {
    for label in [
        "Space +",
        "Space -",
        "Snapshot",
        "Hand off",
        "Take over",
        "Exit",
    ] {
        assert!(window::CONTROL_LABELS.contains(&label), "missing {label}");
    }
    assert_eq!(window::CONTROL_IDS.len(), 10);
    assert_eq!(window::CONTROL_LABELS.len(), 10);
    let window_src = include_str!("../src/window.rs");
    for needle in [
        "WM_TIMER",
        "WM_KEYDOWN",
        "WM_PAINT",
        "WM_COMMAND",
        "WM_DESTROY",
    ] {
        assert!(window_src.contains(needle), "missing {needle}");
    }
}

#[test]
fn red_p11_01_3d_deterministic_and_control_colors() {
    let mut fixture = ego::EgoFixture::new(Some("space-alpha")).expect("alpha");
    let first = render3d::render_frame(&fixture, 0.20, 0.10, 240, 160);
    assert_eq!(
        first,
        render3d::render_frame(&fixture, 0.20, 0.10, 240, 160)
    );
    let yellow = first
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[2] > 150 && p[1] > 110 && p[0] < 100)
        .count();
    assert!(yellow > 100, "agent-state yellow expected: {yellow}");

    let epoch = fixture.hand_off("user takes over").expect("handoff");
    assert_eq!(fixture.take_over(epoch + 1), Err(ego::ERR_STALE_LEASE));
    let user_frame = render3d::render_frame(&fixture, 0.20, 0.10, 240, 160);
    let red = user_frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[2] > 140 && p[1] < 90 && p[0] < 90)
        .count();
    assert!(red > 100, "user-state red expected: {red}");
}
