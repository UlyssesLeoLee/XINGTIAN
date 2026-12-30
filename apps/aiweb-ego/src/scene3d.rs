//! 美式卡通真 3D 原生浏览辅助场景（纯 std 软件管线，确定性、无 GPU 依赖）。
//!
//! 场景包含：带 3D 挤出黄/橙边框与黑色粗描边的中央透视网页显示器（页面像素
//! 透视正确纹理采样 + 逐像素 z-buffer），绑定实时 DOM `@N` 位置的三维菱形标记
//! 与无重叠标签列，左侧 4 个 3D Space 门户显示器，以及下方 4 个 3D 挤出导航按钮。

use super::workspace::BrowserWorkspace;

pub const MAX_3D_PINS: usize = 24;

const CAMERA_DIST: f32 = 11.0;
const FOCAL_SCALE: f32 = 1.45;
const PAGE_W: f32 = 7.4;
const PAGE_H: f32 = 4.8;
const PAGE_CY: f32 = 0.30;
const PAGE_Z: f32 = -0.12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl ScreenRect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockAction {
    Back,
    Forward,
    Reload,
    Home,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SceneClickTarget {
    Pin(usize),
    Space(usize),
    Dock(DockAction),
    PageUv(f32, f32),
}

#[derive(Clone, Debug)]
pub struct SceneOverlay {
    pub page_quad_screen: [(f32, f32); 4],
    pub pin_badges: Vec<(String, ScreenRect)>,
    pub space_cards: Vec<(usize, ScreenRect)>,
    pub dock_buttons: Vec<(DockAction, ScreenRect)>,
}

#[derive(Clone, Copy, Debug)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

#[derive(Clone, Copy, Debug)]
struct Rgb(u8, u8, u8);

const BLACK: Rgb = Rgb(0, 0, 0);
const BEZEL_YELLOW: Rgb = Rgb(255, 208, 36);
const BEZEL_ORANGE: Rgb = Rgb(255, 150, 32);
const PIN_RED: Rgb = Rgb(244, 68, 48);
const PIN_ORANGE: Rgb = Rgb(255, 142, 28);

#[derive(Clone, Copy)]
struct Projected {
    x: f32,
    y: f32,
    z: f32,
}

/// 逆双线性映射：在凸四边形 `[TL, TR, BR, BL]` 上求屏幕点 `p` 对应的 `(u, v)`。
pub fn map_quad_point(p: (f32, f32), quad: [(f32, f32); 4]) -> Option<(f32, f32)> {
    let [tl, tr, br, bl] = quad;
    let mut u = 0.5f32;
    let mut v = 0.5f32;
    for _ in 0..8 {
        let px = (1.0 - u) * (1.0 - v) * tl.0
            + u * (1.0 - v) * tr.0
            + u * v * br.0
            + (1.0 - u) * v * bl.0;
        let py = (1.0 - u) * (1.0 - v) * tl.1
            + u * (1.0 - v) * tr.1
            + u * v * br.1
            + (1.0 - u) * v * bl.1;
        let rx = px - p.0;
        let ry = py - p.1;
        let dudx = (1.0 - v) * (tr.0 - tl.0) + v * (br.0 - bl.0);
        let dudy = (1.0 - v) * (tr.1 - tl.1) + v * (br.1 - bl.1);
        let dvdx = (1.0 - u) * (bl.0 - tl.0) + u * (br.0 - tr.0);
        let dvdy = (1.0 - u) * (bl.1 - tl.1) + u * (br.1 - tr.1);
        let det = dudx * dvdy - dvdx * dudy;
        if det.abs() < 1e-9 {
            return None;
        }
        let du = (rx * dvdy - dvdx * ry) / det;
        let dv = (dudx * ry - rx * dudy) / det;
        u -= du;
        v -= dv;
    }
    let px =
        (1.0 - u) * (1.0 - v) * tl.0 + u * (1.0 - v) * tr.0 + u * v * br.0 + (1.0 - u) * v * bl.0;
    let py =
        (1.0 - u) * (1.0 - v) * tl.1 + u * (1.0 - v) * tr.1 + u * v * br.1 + (1.0 - u) * v * bl.1;
    let residual = ((px - p.0).powi(2) + (py - p.1).powi(2)).sqrt();
    if residual > 2.0 || !(-0.002..=1.002).contains(&u) || !(-0.002..=1.002).contains(&v) {
        return None;
    }
    Some((u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)))
}

pub fn scene_click_target(overlay: &SceneOverlay, x: f32, y: f32) -> Option<SceneClickTarget> {
    for (i, (_, rect)) in overlay.pin_badges.iter().enumerate() {
        if rect.contains(x, y) {
            return Some(SceneClickTarget::Pin(i));
        }
    }
    for (action, rect) in &overlay.dock_buttons {
        if rect.contains(x, y) {
            return Some(SceneClickTarget::Dock(*action));
        }
    }
    for (idx, rect) in &overlay.space_cards {
        if rect.contains(x, y) {
            return Some(SceneClickTarget::Space(*idx));
        }
    }
    map_quad_point((x, y), overlay.page_quad_screen).map(|(u, v)| SceneClickTarget::PageUv(u, v))
}

#[allow(clippy::too_many_arguments)]
pub fn render_browser_scene(
    workspace: &BrowserWorkspace,
    page_bgra: &[u8],
    tex_w: usize,
    tex_h: usize,
    yaw: f32,
    pitch: f32,
    width: usize,
    height: usize,
) -> (Vec<u8>, SceneOverlay) {
    if width == 0 || height == 0 {
        return (
            Vec::new(),
            SceneOverlay {
                page_quad_screen: [(0.0, 0.0); 4],
                pin_badges: Vec::new(),
                space_cards: Vec::new(),
                dock_buttons: Vec::new(),
            },
        );
    }
    let yaw = if yaw.is_finite() { yaw } else { 0.0 };
    let pitch = if pitch.is_finite() { pitch } else { 0.0 };
    let mut out = vec![0u8; width * height * 4];
    let mut zbuf = vec![f32::INFINITY; width * height];
    draw_background(&mut out, width, height);

    let project = |p: Vec3| project_point(p, yaw, pitch, width, height);
    let projected_quad = page_corners_3d().map(&project);
    let mut page_quad_screen = [(0.0, 0.0); 4];
    if projected_quad.iter().all(Option::is_some) {
        for (i, p) in projected_quad.iter().flatten().enumerate() {
            page_quad_screen[i] = (p.x, p.y);
        }
    }

    // 中央显示器：后方黑色外扩描边壳体 + 黄/橙 3D 挤出边框条。
    draw_box(
        &mut out,
        &mut zbuf,
        width,
        height,
        yaw,
        pitch,
        (0.0, PAGE_CY, 0.22),
        (PAGE_W + 0.86, PAGE_H + 0.86, 0.28),
        BLACK,
    );
    draw_box(
        &mut out,
        &mut zbuf,
        width,
        height,
        yaw,
        pitch,
        (0.0, PAGE_CY + PAGE_H * 0.5 + 0.18, 0.10),
        (PAGE_W + 0.72, 0.36, 0.40),
        BEZEL_YELLOW,
    );
    draw_box(
        &mut out,
        &mut zbuf,
        width,
        height,
        yaw,
        pitch,
        (0.0, PAGE_CY - PAGE_H * 0.5 - 0.18, 0.10),
        (PAGE_W + 0.72, 0.36, 0.40),
        BEZEL_ORANGE,
    );
    draw_box(
        &mut out,
        &mut zbuf,
        width,
        height,
        yaw,
        pitch,
        (-(PAGE_W * 0.5 + 0.18), PAGE_CY, 0.10),
        (0.36, PAGE_H, 0.40),
        BEZEL_ORANGE,
    );
    draw_box(
        &mut out,
        &mut zbuf,
        width,
        height,
        yaw,
        pitch,
        (PAGE_W * 0.5 + 0.18, PAGE_CY, 0.10),
        (0.36, PAGE_H, 0.40),
        BEZEL_YELLOW,
    );
    // 4 条内屏黑色描边严格位于 page UV 四边形外侧，绝不遮挡页面内部像素。
    for (cx, cy, sx, sy) in [
        (0.0, PAGE_CY + PAGE_H * 0.5 + 0.03, PAGE_W + 0.12, 0.06),
        (0.0, PAGE_CY - PAGE_H * 0.5 - 0.03, PAGE_W + 0.12, 0.06),
        (-PAGE_W * 0.5 - 0.03, PAGE_CY, 0.06, PAGE_H),
        (PAGE_W * 0.5 + 0.03, PAGE_CY, 0.06, PAGE_H),
    ] {
        draw_box(
            &mut out,
            &mut zbuf,
            width,
            height,
            yaw,
            pitch,
            (cx, cy, -0.15),
            (sx, sy, 0.02),
            BLACK,
        );
    }

    // 4 个 3D Space 门户显示器（z-buffer 遮挡 + 卡通 3 段光照 + 黑色外扩壳体）。
    let mut space_cards = Vec::with_capacity(4);
    let active_idx = workspace.active_index();
    for i in 0..4 {
        let cy = [2.25, 0.75, -0.75, -2.25][i];
        let color = if workspace.sessions()[i].owner_is_user() {
            Rgb(242, 74, 62)
        } else if i == active_idx {
            BEZEL_YELLOW
        } else {
            Rgb(58, 142, 245)
        };
        draw_box(
            &mut out,
            &mut zbuf,
            width,
            height,
            yaw,
            pitch,
            (-5.55, cy, 0.49),
            (1.70, 1.24, 0.30),
            BLACK,
        );
        draw_box(
            &mut out,
            &mut zbuf,
            width,
            height,
            yaw,
            pitch,
            (-5.55, cy, 0.45),
            (1.56, 1.10, 0.28),
            color,
        );
        let corners = box_corners((-5.55, cy, 0.45), (1.56, 1.10, 0.28));
        if let Some(rect) = projected_aabb(&corners, &project, width, height) {
            space_cards.push((i, rect));
        }
    }
    // 极端相机角度下若某个 slab 完全在近平面后，仍保持 4 项稳定结构。
    while space_cards.len() < 4 {
        let i = space_cards.len();
        space_cards.push((
            i,
            ScreenRect {
                x: 4.0,
                y: 4.0,
                w: 8.0,
                h: 8.0,
            },
        ));
    }

    // 下方 4 个 3D 挤出导航按钮（顺序固定 Back / Forward / Reload / Home）。
    let dock_defs = [
        (DockAction::Back, -2.7, Rgb(46, 204, 113)),
        (DockAction::Forward, -0.9, Rgb(45, 196, 214)),
        (DockAction::Reload, 0.9, Rgb(255, 166, 40)),
        (DockAction::Home, 2.7, Rgb(176, 112, 240)),
    ];
    let mut dock_buttons = Vec::with_capacity(4);
    for (action, cx, color) in dock_defs {
        draw_box(
            &mut out,
            &mut zbuf,
            width,
            height,
            yaw,
            pitch,
            (cx, -3.12, -0.01),
            (1.50, 0.70, 0.32),
            BLACK,
        );
        draw_box(
            &mut out,
            &mut zbuf,
            width,
            height,
            yaw,
            pitch,
            (cx, -3.12, -0.05),
            (1.36, 0.56, 0.30),
            color,
        );
        let corners = box_corners((cx, -3.12, -0.05), (1.36, 0.56, 0.30));
        if let Some(rect) = projected_aabb(&corners, &project, width, height) {
            dock_buttons.push((action, rect));
        }
    }
    while dock_buttons.len() < 4 {
        let action = match dock_buttons.len() {
            0 => DockAction::Back,
            1 => DockAction::Forward,
            2 => DockAction::Reload,
            _ => DockAction::Home,
        };
        dock_buttons.push((
            action,
            ScreenRect {
                x: 4.0 + dock_buttons.len() as f32 * 12.0,
                y: 4.0,
                w: 8.0,
                h: 8.0,
            },
        ));
    }

    // 中央页面纹理四边形（透视正确 UV + 1/z 插值 + 逐像素 z-buffer）。
    if projected_quad.iter().all(Option::is_some) {
        let q: [Projected; 4] = [
            projected_quad[0].unwrap_or(Projected {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            }),
            projected_quad[1].unwrap_or(Projected {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            }),
            projected_quad[2].unwrap_or(Projected {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            }),
            projected_quad[3].unwrap_or(Projected {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            }),
        ];
        rasterize_textured_tri(
            &mut out,
            &mut zbuf,
            width,
            height,
            (q[0], (0.0, 0.0)),
            (q[1], (1.0, 0.0)),
            (q[2], (1.0, 1.0)),
            page_bgra,
            tex_w,
            tex_h,
        );
        rasterize_textured_tri(
            &mut out,
            &mut zbuf,
            width,
            height,
            (q[0], (0.0, 0.0)),
            (q[2], (1.0, 1.0)),
            (q[3], (0.0, 1.0)),
            page_bgra,
            tex_w,
            tex_h,
        );
    }

    // 实时 `@N` 快照标签：仅当代际与当前会话一致时才绘制。
    let pins_live = workspace.pins_generation() == workspace.active_session().generation();
    let entries: Vec<_> = if pins_live {
        workspace.pins().iter().take(MAX_3D_PINS).collect()
    } else {
        Vec::new()
    };
    let scroll_y = workspace.active_session().scroll_y();
    let count = entries.len();
    let q_max_x = page_quad_screen.iter().map(|p| p.0).fold(0.0f32, f32::max);
    let dock_top = dock_buttons
        .iter()
        .map(|(_, r)| r.y)
        .fold(height as f32 - 12.0, f32::min);
    let col_w = ((width as f32) * 0.10).clamp(64.0, 104.0);
    let bx = (q_max_x + 16.0)
        .min((width as f32 - 10.0 - col_w).max(4.0))
        .max(4.0);
    let bw = (width as f32 - 10.0 - bx).min(col_w).max(40.0);
    let band_top = 12.0f32.min(height as f32 * 0.1);
    let band_bottom = (dock_top - 10.0)
        .min(height as f32 - 10.0)
        .max(band_top + 24.0)
        .min(height as f32 - 4.0);
    let band_h = (band_bottom - band_top).max(1.0);
    let pitch_slot = if count > 0 {
        band_h / count as f32
    } else {
        band_h
    };

    let quad3d = page_corners_3d();
    let mut highlights: Vec<[(f32, f32); 4]> = Vec::new();
    let mut anchors = Vec::with_capacity(count);
    for (i, entry) in entries.iter().enumerate() {
        let mut on_page = false;
        let (u_edge, v_mid) = match &entry.rect {
            Some(r) => {
                let tw = tex_w.max(1) as f32;
                let th = tex_h.max(1) as f32;
                let u0 = (r.x / tw).clamp(0.0, 1.0);
                let u1 = ((r.x + r.w) / tw).clamp(0.0, 1.0);
                let v0_raw = (r.y - scroll_y) / th;
                let v1_raw = (r.y + r.h - scroll_y) / th;
                let v0 = v0_raw.clamp(0.0, 1.0);
                let v1 = v1_raw.clamp(0.0, 1.0);
                let v_mid_raw = (v0_raw + v1_raw) * 0.5;
                if u1 > u0 && v1 > v0 && (0.0..=1.0).contains(&v_mid_raw) {
                    on_page = true;
                    let corners_uv = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)];
                    let mut sq = [(0.0, 0.0); 4];
                    let mut ok = true;
                    for (ci, (cu, cv)) in corners_uv.iter().enumerate() {
                        let cp3 = bilinear3(&quad3d, *cu, *cv);
                        match project(Vec3 {
                            x: cp3.x,
                            y: cp3.y,
                            z: cp3.z - 0.03,
                        }) {
                            Some(pp) => sq[ci] = (pp.x, pp.y),
                            None => ok = false,
                        }
                    }
                    if ok {
                        highlights.push(sq);
                    }
                }
                (u1, v_mid_raw.clamp(0.0, 1.0))
            }
            None => (0.05, (0.05 + i as f32 * 0.03).clamp(0.0, 1.0)),
        };
        // 标记与引线起点放在链接右边缘，避免压住链接文字本体；视口外链接不堆叠菱形与引线。
        let badge_rect = ScreenRect {
            x: bx,
            y: band_top + i as f32 * pitch_slot,
            w: bw,
            h: (pitch_slot - 3.0).clamp(4.0, 26.0).min(pitch_slot.max(1.0)),
        };
        let (ax, ay) = if on_page {
            let marker_uv = ((u_edge + 0.012).min(1.0), v_mid);
            let p3 = bilinear3(&quad3d, marker_uv.0, marker_uv.1);
            let p3 = Vec3 {
                x: p3.x,
                y: p3.y,
                z: p3.z - 0.07,
            };
            draw_diamond(&mut out, &mut zbuf, width, height, yaw, pitch, p3);
            let edge_p3 = bilinear3(&quad3d, u_edge, v_mid);
            let anchor_screen = project(Vec3 {
                x: edge_p3.x,
                y: edge_p3.y,
                z: edge_p3.z - 0.03,
            });
            (
                anchor_screen.map(|p| p.x).unwrap_or(bx - 6.0),
                anchor_screen
                    .map(|p| p.y)
                    .unwrap_or(badge_rect.y + badge_rect.h * 0.5),
            )
        } else {
            (bx - 6.0, badge_rect.y + badge_rect.h * 0.5)
        };
        anchors.push((ax, ay, badge_rect, entry.reference.clone(), on_page));
    }

    // 先给每个对应链接画红色高亮框（不遮挡内部像素），再画 1px 细引线到标签列。
    for sq in &highlights {
        for e in 0..4 {
            let (x0, y0) = sq[e];
            let (x1, y1) = sq[(e + 1) % 4];
            draw_line_px(&mut out, width, height, x0, y0, x1, y1, 1, Rgb(220, 36, 28));
        }
    }
    for (ax, ay, rect, _, on_page) in &anchors {
        let line_end_x = if *on_page { rect.x } else { rect.x - 1.0 };
        draw_line_px(
            &mut out,
            width,
            height,
            *ax,
            *ay,
            line_end_x,
            rect.y + rect.h * 0.5,
            0,
            BLACK,
        );
    }
    for (_, _, rect, reference, _) in &anchors {
        draw_pill(&mut out, width, height, *rect, Rgb(255, 214, 40), reference);
    }

    // 标签文字（像素字体）叠加到 3D 卡片与按钮正面矩形中心。
    for (idx, rect) in &space_cards {
        draw_centered_text(
            &mut out,
            width,
            height,
            *rect,
            &format!("S{}", idx + 1),
            BLACK,
        );
    }
    for (action, rect) in &dock_buttons {
        let label = match action {
            DockAction::Back => "<",
            DockAction::Forward => ">",
            DockAction::Reload => "R",
            DockAction::Home => "H",
        };
        draw_centered_text(&mut out, width, height, *rect, label, BLACK);
    }

    (
        out,
        SceneOverlay {
            page_quad_screen,
            pin_badges: anchors
                .into_iter()
                .map(|(_, _, rect, reference, _)| (reference, rect))
                .collect(),
            space_cards,
            dock_buttons,
        },
    )
}

fn rotate_view(p: Vec3, yaw: f32, pitch: f32) -> Vec3 {
    let (sy, cy) = (yaw.sin(), yaw.cos());
    let (sp, cp) = (pitch.sin(), pitch.cos());
    let x1 = p.x * cy + p.z * sy;
    let z1 = -p.x * sy + p.z * cy;
    let y2 = p.y * cp + z1 * sp;
    let z2 = -p.y * sp + z1 * cp;
    Vec3 {
        x: x1,
        y: y2,
        z: z2 + CAMERA_DIST,
    }
}

fn project_point(p: Vec3, yaw: f32, pitch: f32, width: usize, height: usize) -> Option<Projected> {
    let v = rotate_view(p, yaw, pitch);
    if v.z <= 0.4 || !v.z.is_finite() {
        return None;
    }
    let focal = width.min(height) as f32 * FOCAL_SCALE;
    Some(Projected {
        x: width as f32 * 0.5 + v.x / v.z * focal,
        y: height as f32 * 0.5 - v.y / v.z * focal,
        z: v.z,
    })
}

fn page_corners_3d() -> [Vec3; 4] {
    let hw = PAGE_W * 0.5;
    let hh = PAGE_H * 0.5;
    [
        Vec3 {
            x: -hw,
            y: PAGE_CY + hh,
            z: PAGE_Z,
        },
        Vec3 {
            x: hw,
            y: PAGE_CY + hh,
            z: PAGE_Z,
        },
        Vec3 {
            x: hw,
            y: PAGE_CY - hh,
            z: PAGE_Z,
        },
        Vec3 {
            x: -hw,
            y: PAGE_CY - hh,
            z: PAGE_Z,
        },
    ]
}

fn bilinear3(q: &[Vec3; 4], u: f32, v: f32) -> Vec3 {
    let lerp = |a: Vec3, b: Vec3, t: f32| Vec3 {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
        z: a.z + (b.z - a.z) * t,
    };
    lerp(lerp(q[0], q[1], u), lerp(q[3], q[2], u), v)
}

fn box_corners(center: (f32, f32, f32), size: (f32, f32, f32)) -> [Vec3; 8] {
    let mut out = [Vec3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    }; 8];
    let mut i = 0;
    for dz in [-0.5, 0.5] {
        for dy in [-0.5, 0.5] {
            for dx in [-0.5, 0.5] {
                out[i] = Vec3 {
                    x: center.0 + dx * size.0,
                    y: center.1 + dy * size.1,
                    z: center.2 + dz * size.2,
                };
                i += 1;
            }
        }
    }
    out
}

fn projected_aabb(
    corners: &[Vec3; 8],
    project: &impl Fn(Vec3) -> Option<Projected>,
    width: usize,
    height: usize,
) -> Option<ScreenRect> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in corners {
        let p = project(*p)?;
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    let x = min_x.max(0.0);
    let y = min_y.max(0.0);
    let right = max_x.min(width.saturating_sub(1) as f32).max(x + 1.0);
    let bottom = max_y.min(height.saturating_sub(1) as f32).max(y + 1.0);
    Some(ScreenRect {
        x,
        y,
        w: (right - x).max(1.0),
        h: (bottom - y).max(1.0),
    })
}

#[allow(clippy::too_many_arguments)]
fn draw_box(
    out: &mut [u8],
    zbuf: &mut [f32],
    width: usize,
    height: usize,
    yaw: f32,
    pitch: f32,
    center: (f32, f32, f32),
    size: (f32, f32, f32),
    color: Rgb,
) {
    let world = box_corners(center, size);
    let screen: Vec<Option<Projected>> = world
        .iter()
        .map(|p| project_point(*p, yaw, pitch, width, height))
        .collect();
    // box_corners 索引：dz(0/1), dy(0/1), dx(0/1)
    let faces: [(usize, usize, usize, usize); 6] = [
        (0, 1, 3, 2), // back (+z)
        (5, 4, 6, 7), // front (-z, closer to camera)
        (4, 5, 1, 0), // left (-x)
        (2, 3, 7, 6), // right (+x)
        (1, 3, 7, 5), // top (+y)
        (4, 0, 2, 6), // bottom (-y)
    ];
    for (a, b, c, d) in faces {
        let normal = face_normal_world(world[a], world[b], world[c]);
        let shade = toon_shade(color, normal);
        let base = if color.0 == 0 && color.1 == 0 && color.2 == 0 {
            BLACK
        } else {
            shade
        };
        if let (Some(p0), Some(p1), Some(p2), Some(p3)) =
            (screen[a], screen[b], screen[c], screen[d])
        {
            rasterize_color_tri(out, zbuf, width, height, p0, p1, p2, base);
            rasterize_color_tri(out, zbuf, width, height, p0, p2, p3, base);
        }
    }
}

fn draw_diamond(
    out: &mut [u8],
    zbuf: &mut [f32],
    width: usize,
    height: usize,
    yaw: f32,
    pitch: f32,
    center: Vec3,
) {
    for (scale, dz) in [(1.45f32, 0.035f32), (1.0, 0.0)] {
        let r = 0.12 * scale;
        let top = Vec3 {
            x: center.x,
            y: center.y + r,
            z: center.z + dz,
        };
        let bottom = Vec3 {
            x: center.x,
            y: center.y - r,
            z: center.z + dz,
        };
        let left = Vec3 {
            x: center.x - r,
            y: center.y,
            z: center.z + dz,
        };
        let right = Vec3 {
            x: center.x + r,
            y: center.y,
            z: center.z + dz,
        };
        let front = Vec3 {
            x: center.x,
            y: center.y,
            z: center.z - r * 0.7 + dz,
        };
        let back = Vec3 {
            x: center.x,
            y: center.y,
            z: center.z + r * 0.7 + dz,
        };
        let tris = [
            (top, left, front, PIN_ORANGE),
            (top, front, right, PIN_RED),
            (bottom, front, left, PIN_RED),
            (bottom, right, front, PIN_ORANGE),
            (top, back, left, PIN_ORANGE),
            (top, right, back, PIN_RED),
            (bottom, left, back, PIN_RED),
            (bottom, back, right, PIN_ORANGE),
        ];
        for (a, b, c, tint) in tris {
            let normal = face_normal_world(a, b, c);
            let face_color = if scale > 1.1 {
                BLACK
            } else {
                toon_shade(tint, normal)
            };
            if let (Some(sa), Some(sb), Some(sc)) = (
                project_point(a, yaw, pitch, width, height),
                project_point(b, yaw, pitch, width, height),
                project_point(c, yaw, pitch, width, height),
            ) {
                rasterize_color_tri(out, zbuf, width, height, sa, sb, sc, face_color);
            }
        }
    }
}

fn face_normal_world(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let u = Vec3 {
        x: b.x - a.x,
        y: b.y - a.y,
        z: b.z - a.z,
    };
    let v = Vec3 {
        x: c.x - a.x,
        y: c.y - a.y,
        z: c.z - a.z,
    };
    Vec3 {
        x: u.y * v.z - u.z * v.y,
        y: u.z * v.x - u.x * v.z,
        z: u.x * v.y - u.y * v.x,
    }
}

fn toon_shade(base: Rgb, normal: Vec3) -> Rgb {
    let len = (normal.x * normal.x + normal.y * normal.y + normal.z * normal.z).sqrt();
    if len <= 1e-6 {
        return base;
    }
    let n = Vec3 {
        x: normal.x / len,
        y: normal.y / len,
        z: normal.z / len,
    };
    // 光方向从观察者侧上方打来；背面法线同样给出可读亮度。
    let light = Vec3 {
        x: -0.35,
        y: 0.8,
        z: -0.48,
    };
    let llen = (light.x * light.x + light.y * light.y + light.z * light.z).sqrt();
    let mut intensity = (n.x * light.x + n.y * light.y + n.z * light.z) / llen;
    if intensity < 0.0 {
        intensity = -intensity * 0.75;
    }
    let factor = if intensity > 0.62 {
        1.0
    } else if intensity > 0.28 {
        0.80
    } else {
        0.58
    };
    Rgb(
        (base.0 as f32 * factor).min(255.0) as u8,
        (base.1 as f32 * factor).min(255.0) as u8,
        (base.2 as f32 * factor).min(255.0) as u8,
    )
}

fn edge2(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

#[allow(clippy::too_many_arguments)]
fn rasterize_color_tri(
    out: &mut [u8],
    zbuf: &mut [f32],
    width: usize,
    height: usize,
    p0: Projected,
    p1: Projected,
    p2: Projected,
    color: Rgb,
) {
    if width == 0 || height == 0 {
        return;
    }
    let a = (p0.x, p0.y);
    let b = (p1.x, p1.y);
    let c = (p2.x, p2.y);
    let area = edge2(a, b, c);
    if area.abs() < 1e-4 {
        return;
    }
    let min_x = a.0.min(b.0).min(c.0).floor().max(0.0) as usize;
    let max_x =
        a.0.max(b.0)
            .max(c.0)
            .ceil()
            .min(width.saturating_sub(1) as f32) as usize;
    let min_y = a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
    let max_y =
        a.1.max(b.1)
            .max(c.1)
            .ceil()
            .min(height.saturating_sub(1) as f32) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let w0 = edge2(b, c, (px, py)) / area;
            let w1 = edge2(c, a, (px, py)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= -1e-5 && w1 >= -1e-5 && w2 >= -1e-5 {
                let inv_z = w0 / p0.z + w1 / p1.z + w2 / p2.z;
                if inv_z <= 0.0 {
                    continue;
                }
                let z = 1.0 / inv_z;
                let idx = y * width + x;
                if z < zbuf[idx] {
                    zbuf[idx] = z;
                    put_bgra(out, idx, color.2, color.1, color.0);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn rasterize_textured_tri(
    out: &mut [u8],
    zbuf: &mut [f32],
    width: usize,
    height: usize,
    v0: (Projected, (f32, f32)),
    v1: (Projected, (f32, f32)),
    v2: (Projected, (f32, f32)),
    tex: &[u8],
    tex_w: usize,
    tex_h: usize,
) {
    if width == 0 || height == 0 || tex_w == 0 || tex_h == 0 {
        return;
    }
    let a = (v0.0.x, v0.0.y);
    let b = (v1.0.x, v1.0.y);
    let c = (v2.0.x, v2.0.y);
    let area = edge2(a, b, c);
    if area.abs() < 1e-4 {
        return;
    }
    let tex_valid = tex.len() >= tex_w.saturating_mul(tex_h).saturating_mul(4);
    let iz0 = 1.0 / v0.0.z;
    let iz1 = 1.0 / v1.0.z;
    let iz2 = 1.0 / v2.0.z;
    let uiz = [v0.1 .0 * iz0, v1.1 .0 * iz1, v2.1 .0 * iz2];
    let viz = [v0.1 .1 * iz0, v1.1 .1 * iz1, v2.1 .1 * iz2];
    let min_x = a.0.min(b.0).min(c.0).floor().max(0.0) as usize;
    let max_x =
        a.0.max(b.0)
            .max(c.0)
            .ceil()
            .min(width.saturating_sub(1) as f32) as usize;
    let min_y = a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
    let max_y =
        a.1.max(b.1)
            .max(c.1)
            .ceil()
            .min(height.saturating_sub(1) as f32) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let w0 = edge2(b, c, (px, py)) / area;
            let w1 = edge2(c, a, (px, py)) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= -1e-5 && w1 >= -1e-5 && w2 >= -1e-5 {
                let inv_z = w0 * iz0 + w1 * iz1 + w2 * iz2;
                if inv_z <= 0.0 {
                    continue;
                }
                let z = 1.0 / inv_z;
                let idx = y * width + x;
                if z < zbuf[idx] {
                    let u =
                        ((w0 * uiz[0] + w1 * uiz[1] + w2 * uiz[2]) / inv_z).clamp(0.0, 0.999999);
                    let v =
                        ((w0 * viz[0] + w1 * viz[1] + w2 * viz[2]) / inv_z).clamp(0.0, 0.999999);
                    zbuf[idx] = z;
                    if tex_valid {
                        let tx = ((u * tex_w as f32) as usize).min(tex_w - 1);
                        let ty = ((v * tex_h as f32) as usize).min(tex_h - 1);
                        let src = (ty * tex_w + tx) * 4;
                        let o = idx * 4;
                        out[o] = tex[src];
                        out[o + 1] = tex[src + 1];
                        out[o + 2] = tex[src + 2];
                        out[o + 3] = 255;
                    } else {
                        put_bgra(out, idx, 255, 255, 255);
                    }
                }
            }
        }
    }
}

fn put_bgra(out: &mut [u8], idx: usize, b: u8, g: u8, r: u8) {
    let o = idx * 4;
    out[o] = b;
    out[o + 1] = g;
    out[o + 2] = r;
    out[o + 3] = 255;
}

fn draw_background(out: &mut [u8], width: usize, height: usize) {
    let horizon = (height as f32 * 0.74) as usize;
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            if y < horizon {
                // 美式漫画亮蓝天空 + 上半部深色半调圆点。
                let dot = x % 16 >= 2 && x % 16 <= 5 && y % 16 >= 2 && y % 16 <= 5;
                if dot {
                    put_bgra(out, idx, 216, 158, 38);
                } else {
                    put_bgra(out, idx, 248, 186, 64);
                }
            } else if y < horizon + 4 {
                put_bgra(out, idx, 0, 0, 0);
            } else {
                // 暖奶油色地板 + 淡格线。
                let grid = x.is_multiple_of(48) || (y - horizon).is_multiple_of(32);
                if grid {
                    put_bgra(out, idx, 196, 232, 248);
                } else {
                    put_bgra(out, idx, 220, 246, 255);
                }
            }
        }
    }
}

#[allow(dead_code)]
fn draw_thick_line(
    out: &mut [u8],
    width: usize,
    height: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
) {
    draw_line_px(out, width, height, x0, y0, x1, y1, 1, BLACK);
}

#[allow(clippy::too_many_arguments)]
fn draw_line_px(
    out: &mut [u8],
    width: usize,
    height: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: i32,
    color: Rgb,
) {
    let dist = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
    let steps = dist.ceil().max(1.0) as usize;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let px = x0 + (x1 - x0) * t;
        let py = y0 + (y1 - y0) * t;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let ix = px.round() as i32 + dx;
                let iy = py.round() as i32 + dy;
                if ix >= 0 && iy >= 0 && (ix as usize) < width && (iy as usize) < height {
                    put_bgra(
                        out,
                        iy as usize * width + ix as usize,
                        color.2,
                        color.1,
                        color.0,
                    );
                }
            }
        }
    }
}

fn draw_pill(
    out: &mut [u8],
    width: usize,
    height: usize,
    rect: ScreenRect,
    color: Rgb,
    label: &str,
) {
    fill_rect(out, width, height, rect, BLACK);
    fill_rect(
        out,
        width,
        height,
        ScreenRect {
            x: rect.x + 2.0,
            y: rect.y + 2.0,
            w: (rect.w - 4.0).max(1.0),
            h: (rect.h - 4.0).max(1.0),
        },
        color,
    );
    draw_centered_text(out, width, height, rect, label, BLACK);
}

fn fill_rect(out: &mut [u8], width: usize, height: usize, rect: ScreenRect, color: Rgb) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let x0 = rect.x.round().max(0.0) as usize;
    let y0 = rect.y.round().max(0.0) as usize;
    let x1 = (rect.x + rect.w).round().min(width as f32).max(0.0) as usize;
    let y1 = (rect.y + rect.h).round().min(height as f32).max(0.0) as usize;
    for y in y0..y1 {
        for x in x0..x1 {
            put_bgra(out, y * width + x, color.2, color.1, color.0);
        }
    }
}

fn draw_centered_text(
    out: &mut [u8],
    width: usize,
    height: usize,
    rect: ScreenRect,
    text: &str,
    color: Rgb,
) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return;
    }
    let scale2_w = (chars.len() * 6) as f32 * 2.0 - 2.0;
    let scale: usize = if rect.h >= 16.0 && rect.w >= scale2_w + 4.0 {
        2
    } else {
        1
    };
    let text_w = (chars.len() * 6) as f32 * scale as f32 - scale as f32;
    let text_h = 7.0 * scale as f32;
    let start_x = (rect.x + (rect.w - text_w) * 0.5).round() as i32;
    let start_y = (rect.y + (rect.h - text_h) * 0.5).round() as i32;
    for (ci, ch) in chars.iter().enumerate() {
        let glyph = glyph(*ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = start_x + (ci * 6 + col) as i32 * scale as i32 + sx as i32;
                            let py = start_y + row as i32 * scale as i32 + sy as i32;
                            if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height
                            {
                                put_bgra(
                                    out,
                                    py as usize * width + px as usize,
                                    color.2,
                                    color.1,
                                    color.0,
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

fn glyph(ch: char) -> [u8; 7] {
    match ch {
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        _ => [0x00; 7],
    }
}
