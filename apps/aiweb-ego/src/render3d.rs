//! 纯 std 软件真 3D 管线：透视投影 + 逐像素 z-buffer + 三角形光栅化 +
//! 美式卡通 2~3 段平涂光照 + 黑色粗描边（背面外扩 inverted hull + 边缘线）。
//!
//! 像素缓冲采用 32-bit BGRA 字节序以直接匹配 Win32 32bpp DIB；
//! 纯确定性计算，无时钟、随机、外部资源或浏览器渲染依赖。

#![allow(clippy::too_many_arguments)]

use crate::ego::{self, Control};

const CAMERA_DIST: f32 = 11.0;
const CAMERA_Y: f32 = 3.0;
const NEAR_PLANE: f32 = 0.35;
const FOCAL_SCALE: f32 = 0.95;
const HULL_SCALE: f32 = 1.14;
const HULL_DEPTH_BIAS: f32 = 0.05;
const EDGE_DEPTH_BIAS: f32 = -0.02;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

const OUTLINE: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 255,
};

/// 纯方向旋转（不含相机平移），用于法线等方向向量。
fn rotate_dir(v: Vec3, yaw: f32, pitch: f32) -> Vec3 {
    let (sy, cy) = (yaw.sin(), yaw.cos());
    let (sp, cp) = (pitch.sin(), pitch.cos());
    let x1 = v.x * cy + v.z * sy;
    let z1 = -v.x * sy + v.z * cy;
    let y2 = v.y * cp + z1 * sp;
    let z2 = -v.y * sp + z1 * cp;
    Vec3 {
        x: x1,
        y: y2,
        z: z2,
    }
}

fn rotate_view(p: Vec3, yaw: f32, pitch: f32) -> Vec3 {
    // 先让世界绕场景中心 (0,0,0) 轨道旋转，再平移到相机坐标系
    // （相机位于 (0, CAMERA_Y, -CAMERA_DIST) 朝 +z 观察）。
    // 这样任意 yaw 下四个 Space 立方体都保持在近平面之前，不会出现整屏空白。
    let rotated = rotate_dir(p, yaw, pitch);
    Vec3 {
        x: rotated.x,
        y: rotated.y - CAMERA_Y,
        z: rotated.z + CAMERA_DIST,
    }
}

/// 透视投影：返回屏幕坐标 `(x, y)` 与相机空间深度 `z`；近平面之后返回 `None`。
pub fn perspective_project(
    p: Vec3,
    yaw: f32,
    pitch: f32,
    width: usize,
    height: usize,
) -> Option<(f32, f32, f32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let view = rotate_view(p, yaw, pitch);
    // 透视除法 w = 1 / z，近平面裁剪。
    if view.z <= NEAR_PLANE || !view.z.is_finite() {
        return None;
    }
    let inv_z = 1.0 / view.z;
    let focal = (width.min(height) as f32) * FOCAL_SCALE;
    let sx = (width as f32) * 0.5 + view.x * inv_z * focal;
    let sy = (height as f32) * 0.5 - view.y * inv_z * focal;
    Some((sx, sy, view.z))
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 {
        x: a.x + b.x,
        y: a.y + b.y,
        z: a.z + b.z,
    }
}

fn scale(a: Vec3, k: f32) -> Vec3 {
    Vec3 {
        x: a.x * k,
        y: a.y * k,
        z: a.z * k,
    }
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn normalize(v: Vec3) -> Vec3 {
    let len = (dot(v, v)).sqrt();
    if len <= f32::EPSILON {
        Vec3 {
            x: 0.0,
            y: 1.0,
            z: 0.0,
        }
    } else {
        scale(v, 1.0 / len)
    }
}

fn toon_shade(base: Rgba, normal: Vec3) -> Rgba {
    let light = normalize(Vec3 {
        x: -0.35,
        y: 0.80,
        z: -0.50,
    });
    let intensity = dot(normalize(normal), light).max(0.0);
    // 美式卡通平涂：离散 3 段色阶（阴影 / 中间 / 高光）。
    let factor = if intensity > 0.70 {
        1.0
    } else if intensity > 0.34 {
        0.76
    } else {
        0.52
    };
    Rgba {
        r: (base.r as f32 * factor) as u8,
        g: (base.g as f32 * factor) as u8,
        b: (base.b as f32 * factor) as u8,
        a: 255,
    }
}

fn edge2(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

fn put_pixel(
    pixels: &mut [u8],
    zbuf: &mut [f32],
    width: usize,
    height: usize,
    x: usize,
    y: usize,
    z: f32,
    color: Rgba,
) {
    if x >= width || y >= height {
        return;
    }
    let idx = y * width + x;
    if z < zbuf[idx] {
        zbuf[idx] = z;
        let offset = idx * 4;
        pixels[offset] = color.b;
        pixels[offset + 1] = color.g;
        pixels[offset + 2] = color.r;
        pixels[offset + 3] = color.a;
    }
}

/// 透视正确深度（1/z 插值）的三角形逐像素光栅化 + z-buffer 深度测试。
fn rasterize_triangle(
    p0: (f32, f32, f32),
    p1: (f32, f32, f32),
    p2: (f32, f32, f32),
    color: Rgba,
    pixels: &mut [u8],
    zbuf: &mut [f32],
    width: usize,
    height: usize,
    depth_bias: f32,
) {
    let a = (p0.0, p0.1);
    let b = (p1.0, p1.1);
    let c = (p2.0, p2.1);
    let area = edge2(a, b, c);
    if area.abs() < 0.01 {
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
    if width == 0 || height == 0 || min_x > max_x || min_y > max_y {
        return;
    }
    let inv_z0 = 1.0 / p0.2;
    let inv_z1 = 1.0 / p1.2;
    let inv_z2 = 1.0 / p2.2;
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let point = (px, py);
            let w0 = edge2(b, c, point) / area;
            let w1 = edge2(c, a, point) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < -0.0001 || w1 < -0.0001 || w2 < -0.0001 {
                continue;
            }
            let inv_z = w0 * inv_z0 + w1 * inv_z1 + w2 * inv_z2;
            if inv_z <= f32::EPSILON {
                continue;
            }
            let z = 1.0 / inv_z + depth_bias;
            put_pixel(pixels, zbuf, width, height, x, y, z, color);
        }
    }
}

fn draw_thick_line(
    a: (f32, f32, f32),
    b: (f32, f32, f32),
    thickness: i32,
    pixels: &mut [u8],
    zbuf: &mut [f32],
    width: usize,
    height: usize,
    depth_bias: f32,
) {
    let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 2.0).ceil() as usize;
    let radius = thickness / 2;
    for step in 0..=steps {
        let t = if steps == 0 {
            0.0
        } else {
            step as f32 / steps as f32
        };
        let cx = (a.0 + (b.0 - a.0) * t).round() as i32;
        let cy = (a.1 + (b.1 - a.1) * t).round() as i32;
        let z = a.2 + (b.2 - a.2) * t + depth_bias;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let x = cx + dx;
                let y = cy + dy;
                if x >= 0 && y >= 0 {
                    put_pixel(
                        pixels, zbuf, width, height, x as usize, y as usize, z, OUTLINE,
                    );
                }
            }
        }
    }
}

// 6 个面、每面 4 个顶点索引，外法线按右手系朝外。
const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1], // front (-z)
    [4, 5, 6, 7], // back (+z)
    [0, 4, 7, 3], // left (-x)
    [1, 2, 6, 5], // right (+x)
    [0, 1, 5, 4], // bottom (-y)
    [3, 7, 6, 2], // top (+y)
];

fn cube_vertices(center: Vec3, half: f32) -> [Vec3; 8] {
    let h = half;
    [
        add(
            center,
            Vec3 {
                x: -h,
                y: -h,
                z: -h,
            },
        ),
        add(center, Vec3 { x: h, y: -h, z: -h }),
        add(center, Vec3 { x: h, y: h, z: -h }),
        add(center, Vec3 { x: -h, y: h, z: -h }),
        add(center, Vec3 { x: -h, y: -h, z: h }),
        add(center, Vec3 { x: h, y: -h, z: h }),
        add(center, Vec3 { x: h, y: h, z: h }),
        add(center, Vec3 { x: -h, y: h, z: h }),
    ]
}

fn face_normal(vertices: &[Vec3; 8], face: &[usize; 4]) -> Vec3 {
    let a = vertices[face[0]];
    let b = vertices[face[1]];
    let c = vertices[face[2]];
    normalize(cross(sub(b, a), sub(c, a)))
}

fn face_front_facing(vertices: &[Vec3; 8], face: &[usize; 4], yaw: f32, pitch: f32) -> bool {
    let normal = rotate_dir(face_normal(vertices, face), yaw, pitch);
    let centroid_world = scale(
        face.iter().fold(
            Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            |acc, idx| add(acc, vertices[*idx]),
        ),
        0.25,
    );
    let centroid_view = rotate_view(centroid_world, yaw, pitch);
    // 旋转后相机位于原点，朝向 +z。
    dot(normal, scale(centroid_view, -1.0)) > 0.0
}

fn expanded_vertices(vertices: &[Vec3; 8], factor: f32) -> [Vec3; 8] {
    let centroid = scale(
        vertices.iter().fold(
            Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            |acc, v| add(acc, *v),
        ),
        0.125,
    );
    let mut out = *vertices;
    for vertex in &mut out {
        *vertex = add(centroid, scale(sub(*vertex, centroid), factor));
    }
    out
}

fn draw_cube(
    vertices: &[Vec3; 8],
    base: Rgba,
    yaw: f32,
    pitch: f32,
    width: usize,
    height: usize,
    pixels: &mut [u8],
    zbuf: &mut [f32],
    outline: bool,
) {
    // 背面外扩（inverted hull）：先画放大壳的背面黑色描边，正面由后续彩色面覆盖。
    if outline {
        let hull = expanded_vertices(vertices, HULL_SCALE);
        for face in &FACES {
            if face_front_facing(&hull, face, yaw, pitch) {
                continue;
            }
            let p0 = perspective_project(hull[face[0]], yaw, pitch, width, height);
            let p1 = perspective_project(hull[face[1]], yaw, pitch, width, height);
            let p2 = perspective_project(hull[face[2]], yaw, pitch, width, height);
            let p3 = perspective_project(hull[face[3]], yaw, pitch, width, height);
            if let (Some(a), Some(b), Some(c), Some(d)) = (p0, p1, p2, p3) {
                rasterize_triangle(
                    a,
                    b,
                    c,
                    OUTLINE,
                    pixels,
                    zbuf,
                    width,
                    height,
                    HULL_DEPTH_BIAS,
                );
                rasterize_triangle(
                    a,
                    c,
                    d,
                    OUTLINE,
                    pixels,
                    zbuf,
                    width,
                    height,
                    HULL_DEPTH_BIAS,
                );
            }
        }
    }

    // 正面三角形：2~3 段卡通平涂色阶 + 逐像素深度测试。
    for face in &FACES {
        if !face_front_facing(vertices, face, yaw, pitch) {
            continue;
        }
        let color = toon_shade(base, face_normal(vertices, face));
        let p0 = perspective_project(vertices[face[0]], yaw, pitch, width, height);
        let p1 = perspective_project(vertices[face[1]], yaw, pitch, width, height);
        let p2 = perspective_project(vertices[face[2]], yaw, pitch, width, height);
        let p3 = perspective_project(vertices[face[3]], yaw, pitch, width, height);
        if let (Some(a), Some(b), Some(c), Some(d)) = (p0, p1, p2, p3) {
            rasterize_triangle(a, b, c, color, pixels, zbuf, width, height, 0.0);
            rasterize_triangle(a, c, d, color, pixels, zbuf, width, height, 0.0);
            if outline {
                for edge in [(a, b), (b, c), (c, d), (d, a)] {
                    draw_thick_line(
                        edge.0,
                        edge.1,
                        3,
                        pixels,
                        zbuf,
                        width,
                        height,
                        EDGE_DEPTH_BIAS,
                    );
                }
            }
        }
    }
}

fn fill_background(pixels: &mut [u8], width: usize, height: usize) {
    if width == 0 || height == 0 {
        return;
    }
    let horizon = (height * 62) / 100;
    for y in 0..height {
        for x in 0..width {
            let (r, g, b) = if y + 4 >= horizon && y < horizon {
                (0, 0, 0) // 粗黑地平线
            } else if y < horizon {
                if x % 8 == 3 && y % 8 == 3 {
                    (76, 168, 230) // 漫画网点
                } else {
                    (105, 195, 250) // 明亮天空蓝
                }
            } else if x % 8 == 3 && y % 8 == 3 {
                (216, 194, 158)
            } else {
                (250, 238, 210) // 纸张暖色地面
            };
            let offset = (y * width + x) * 4;
            pixels[offset] = b;
            pixels[offset + 1] = g;
            pixels[offset + 2] = r;
            pixels[offset + 3] = 255;
        }
    }
}

/// 渲染一帧美式卡通真 3D 图像；同输入逐字节相同。
pub fn render_frame(
    fixture: &ego::EgoFixture,
    yaw: f32,
    pitch: f32,
    width: usize,
    height: usize,
) -> Vec<u8> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let mut pixels = vec![0u8; width * height * 4];
    let mut zbuf = vec![f32::INFINITY; width * height];
    fill_background(&mut pixels, width, height);

    let active = fixture.space_index();
    for (idx, id) in ego::SPACE_IDS.iter().enumerate() {
        let space = fixture
            .spaces()
            .iter()
            .find(|space| space.id == *id)
            .expect("every SPACE_ID has state");
        let selected = idx == active;
        // 选中块抬高并略缩半边长，保证默认视口与任意 yaw 下 8 个角点及描边完整可见。
        let center = Vec3 {
            x: -4.8 + idx as f32 * 3.2,
            y: if selected { 2.4 } else { 0.0 },
            z: if selected { 0.2 } else { 1.6 },
        };
        let half = if selected { 0.85 } else { 0.72 };
        let base = if space.control == Control::User {
            Rgba {
                r: 232,
                g: 52,
                b: 48,
                a: 255,
            }
        } else if selected {
            Rgba {
                r: 255,
                g: 206,
                b: 36,
                a: 255,
            }
        } else {
            Rgba {
                r: 54,
                g: 132,
                b: 232,
                a: 255,
            }
        };
        draw_cube(
            &cube_vertices(center, half),
            base,
            yaw,
            pitch,
            width,
            height,
            &mut pixels,
            &mut zbuf,
            true,
        );
    }
    pixels
}

#[cfg(test)]
mod unit_render3d {
    use super::*;
    use crate::ego::EgoFixture;

    fn pixel(buf: &[u8], width: usize, x: usize, y: usize) -> Rgba {
        let o = (y * width + x) * 4;
        Rgba {
            r: buf[o + 2],
            g: buf[o + 1],
            b: buf[o],
            a: buf[o + 3],
        }
    }

    #[test]
    fn unit_render3d_buffer_size_and_projection_depth() {
        let fixture = EgoFixture::new(None).expect("default");
        let frame = render_frame(&fixture, 0.0, 0.0, 320, 200);
        assert_eq!(frame.len(), 320 * 200 * 4);
        assert_eq!(render_frame(&fixture, 0.0, 0.0, 0, 0), Vec::<u8>::new());
        let near = perspective_project(
            Vec3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            },
            0.0,
            0.0,
            320,
            200,
        )
        .expect("near visible");
        let far = perspective_project(
            Vec3 {
                x: 0.0,
                y: 0.0,
                z: 5.0,
            },
            0.0,
            0.0,
            320,
            200,
        )
        .expect("far visible");
        assert!(near.2 < far.2);
        assert_eq!(near.0, 160.0);
        assert!(near.1 > 100.0);
        assert!(perspective_project(
            Vec3 {
                x: 0.0,
                y: 0.0,
                z: -50.0,
            },
            0.0,
            0.0,
            320,
            200,
        )
        .is_none());
    }

    #[test]
    fn unit_render3d_z_buffer_near_covers_far() {
        let width = 16;
        let height = 16;
        let mut pixels = vec![0u8; width * height * 4];
        let mut zbuf = vec![f32::INFINITY; width * height];
        let near = Rgba {
            r: 255,
            g: 0,
            b: 0,
            a: 255,
        };
        let far = Rgba {
            r: 0,
            g: 0,
            b: 255,
            a: 255,
        };
        let tri = [(2.0, 2.0, 12.0), (14.0, 2.0, 12.0), (8.0, 14.0, 12.0)];
        rasterize_triangle(
            tri[0],
            tri[1],
            tri[2],
            far,
            &mut pixels,
            &mut zbuf,
            width,
            height,
            0.0,
        );
        assert_eq!(pixel(&pixels, width, 8, 6), far);
        let near_tri = [(2.0, 2.0, 6.0), (14.0, 2.0, 6.0), (8.0, 14.0, 6.0)];
        rasterize_triangle(
            near_tri[0],
            near_tri[1],
            near_tri[2],
            near,
            &mut pixels,
            &mut zbuf,
            width,
            height,
            0.0,
        );
        assert_eq!(pixel(&pixels, width, 8, 6), near);
    }

    #[test]
    fn unit_render3d_multiple_toon_shades() {
        let fixture = EgoFixture::new(None).expect("default");
        let frame = render_frame(&fixture, 0.22, 0.10, 320, 200);
        let mut shades = std::collections::BTreeSet::new();
        for chunk in frame.as_chunks::<4>().0 {
            let r = chunk[2];
            let g = chunk[1];
            let b = chunk[0];
            // 排除天空蓝、纸张色与黑色描边。
            if (r, g, b) != (105, 195, 250)
                && (r, g, b) != (250, 238, 210)
                && (r, g, b) != (76, 168, 230)
                && (r, g, b) != (216, 194, 158)
                && (r, g, b) != (0, 0, 0)
            {
                shades.insert((r, g, b));
            }
        }
        assert!(
            shades.len() >= 6,
            "expected distinct toon shade bands, got {}: {:?}",
            shades.len(),
            shades
        );
    }

    #[test]
    fn unit_render3d_black_outline_pixels_present() {
        let fixture = EgoFixture::new(None).expect("default");
        let frame = render_frame(&fixture, 0.0, 0.0, 320, 200);
        let black = frame
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|c| c[0] == 0 && c[1] == 0 && c[2] == 0 && c[3] == 255)
            .count();
        assert!(black > 200, "expected thick black outlines, got {black}");
    }

    #[test]
    fn unit_render3d_deterministic_byte_identical() {
        let fixture = EgoFixture::new(Some("space-gamma")).expect("gamma");
        let first = render_frame(&fixture, 0.31, -0.12, 240, 160);
        let second = render_frame(&fixture, 0.31, -0.12, 240, 160);
        assert_eq!(first, second);
    }

    #[test]
    fn unit_render3d_yaw_change_changes_output() {
        let fixture = EgoFixture::new(None).expect("default");
        let left = render_frame(&fixture, 0.0, 0.0, 240, 160);
        let rotated = render_frame(&fixture, 0.42, 0.0, 240, 160);
        assert_ne!(left, rotated);
    }

    #[test]
    fn unit_render3d_selected_cube_corners_fully_inside_default_viewport() {
        let width = 362;
        let height = 256;
        let pitch = 0.12;
        for active in 0..ego::SPACE_IDS.len() {
            let fixture = EgoFixture::new(Some(ego::SPACE_IDS[active])).expect("space");
            for step in 0..32 {
                let yaw = (step as f32) * std::f32::consts::TAU / 32.0;
                let center = Vec3 {
                    x: -4.8 + active as f32 * 3.2,
                    y: 2.4,
                    z: 0.2,
                };
                let vertices = cube_vertices(center, 0.85);
                for vertex in expanded_vertices(&vertices, HULL_SCALE) {
                    let (sx, sy, _) = perspective_project(vertex, yaw, pitch, width, height)
                        .expect("selected corner in front of near plane");
                    assert!(
                        sx >= 0.0 && sx < width as f32 && sy >= 0.0 && sy < height as f32,
                        "selected corner clipped at space={active} yaw={yaw:.2}: ({sx:.1},{sy:.1})"
                    );
                }
                let frame = render_frame(&fixture, yaw, pitch, width, height);
                assert_eq!(frame.len(), width * height * 4);
            }
        }
    }

    #[test]
    fn unit_render3d_all_yaws_keep_space_cubes_in_front() {
        let fixture = EgoFixture::new(None).expect("default");
        for step in 0..32 {
            let yaw = (step as f32) * std::f32::consts::TAU / 32.0;
            let frame = render_frame(&fixture, yaw, 0.0, 320, 200);
            let colored = frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|c| {
                    let (r, g, b) = (c[2], c[1], c[0]);
                    (r, g, b) != (105, 195, 250)
                        && (r, g, b) != (250, 238, 210)
                        && (r, g, b) != (76, 168, 230)
                        && (r, g, b) != (216, 194, 158)
                        && (r, g, b) != (0, 0, 0)
                })
                .count();
            assert!(
                colored > 500,
                "Space cubes disappeared at yaw={yaw:.2}: only {colored} colored pixels"
            );
        }
    }
}
