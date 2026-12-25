use std::io::Cursor;

use glam::{Mat3, Vec2, Vec3};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, Rgba, RgbaImage};

use crate::model::{CompiledWeapon, FaceDir, ModelElement};
use crate::paint::PaintedAssets;
use crate::solver::element_world_quads;

const BG_COLOR: [u8; 4] = [19, 23, 34, 255];
const BORDER_COLOR: [u8; 4] = [44, 54, 78, 255];
const HEADER_BG: [u8; 4] = [27, 33, 48, 255];
const LABEL_COLOR: [u8; 4] = [226, 236, 255, 255];

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '_' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
        ],
        _ => [0; 7],
    }
}

fn draw_label(img: &mut RgbaImage, ox: u32, oy: u32, text: &str, color: [u8; 4]) {
    let mut cx = ox;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits >> (4 - rx)) & 1 == 1 {
                    let px = cx + rx;
                    let py = oy + ry as u32;
                    if px < img.width() && py < img.height() {
                        img.put_pixel(px, py, Rgba(color));
                    }
                }
            }
        }
        cx += 6;
    }
}

fn face_shade(dir: FaceDir, front_lit: bool) -> f32 {
    if front_lit {
        1.0
    } else {
        match dir {
            FaceDir::Up => 1.0,
            FaceDir::North | FaceDir::South => 0.88,
            FaceDir::East | FaceDir::West => 0.78,
            FaceDir::Down => 0.60,
        }
    }
}

fn sample_material_texel(
    tex_key: &str,
    u: f32,
    v: f32,
    painted: &PaintedAssets,
    anim_frame: u32,
) -> ([u8; 4], bool) {
    let slot = tex_key.trim_start_matches('#');
    let u_clamped = u.clamp(0.0, 15.999) / 16.0;
    let v_clamped = v.clamp(0.0, 15.999) / 16.0;

    if slot != "0" && slot != "particle" {
        if let Some(strip) = painted.anim_layers.iter().find(|s| s.slot_key == slot) {
            let fw = strip.png.width().max(1);
            let fh = strip.png.height() / strip.frame_count.max(1);
            let f = anim_frame % strip.frame_count.max(1);
            let px = ((u_clamped * fw as f32).floor() as u32).min(fw - 1);
            let py = ((v_clamped * fh as f32).floor() as u32).min(fh - 1);
            let col = strip.png.get_pixel(px, f * fh + py).0;
            let is_em = strip
                .emissive_png
                .as_ref()
                .and_then(|em| em.get_pixel_checked(px, f * fh + py))
                .map(|p| p[3] > 0)
                .unwrap_or(false)
                || col[3] == 252;
            return (col, is_em);
        }
    }

    let bw = painted.base_png.width().max(1);
    let bh = painted.base_png.height().max(1);
    let px = ((u_clamped * bw as f32).floor() as u32).min(bw - 1);
    let py = ((v_clamped * bh as f32).floor() as u32).min(bh - 1);
    let col = painted.base_png.get_pixel(px, py).0;
    let is_em = painted
        .emissive_png
        .as_ref()
        .and_then(|em| em.get_pixel_checked(px, py))
        .map(|p| p[3] > 0)
        .unwrap_or(false)
        || col[3] == 252;
    (col, is_em)
}

#[derive(Clone, Copy)]
struct CameraView {
    rot: Mat3,
    front_lit: bool,
    draw_arm: bool,
    gui_slot_box: bool,
}

fn make_camera(
    yaw_deg: f32,
    pitch_deg: f32,
    roll_deg: f32,
    front_lit: bool,
    draw_arm: bool,
    gui_slot_box: bool,
) -> CameraView {
    let ry = Mat3::from_rotation_y(yaw_deg.to_radians());
    let rx = Mat3::from_rotation_x(pitch_deg.to_radians());
    let rz = Mat3::from_rotation_z(roll_deg.to_radians());
    CameraView {
        rot: rz * rx * ry,
        front_lit,
        draw_arm,
        gui_slot_box,
    }
}

struct RenderQuad {
    pts: [Vec3; 4],
    uvs: [Vec2; 4],
    tex_key: String,
    shade: f32,
    solid_fallback: Option<[u8; 4]>,
    mask: bool,
}

fn collect_render_quads(elements: &[ModelElement], front_lit: bool) -> Vec<RenderQuad> {
    let mut out = Vec::new();
    for elem in elements {
        for (dir, pts) in element_world_quads(elem) {
            let Some(fuv) = elem.faces.get(&dir) else {
                continue;
            };
            let [u1, v1, u2, v2] = fuv.uv;
            let raw_uvs = [
                Vec2::new(u1, v1),
                Vec2::new(u1, v2),
                Vec2::new(u2, v2),
                Vec2::new(u2, v1),
            ];
            let shift = ((fuv.rotation / 90) % 4) as usize;
            let uvs = [
                raw_uvs[(4 - shift) % 4],
                raw_uvs[(5 - shift) % 4],
                raw_uvs[(6 - shift) % 4],
                raw_uvs[(7 - shift) % 4],
            ];
            out.push(RenderQuad {
                pts,
                uvs,
                tex_key: fuv.texture.clone(),
                shade: face_shade(dir, front_lit),
                solid_fallback: None,
                mask: false,
            });
        }
    }
    out
}

fn append_reference_arm_quads(quads: &mut Vec<RenderQuad>, grip_anchor: [f32; 3]) {
    // Stylized 3.6 x 11 x 3.6 player sleeve + skin hand right behind grip_anchor
    let gx = grip_anchor[0];
    let gy = grip_anchor[1];
    let gz = grip_anchor[2];
    let boxes = [
        // Hand fist gripping the handle
        (
            [gx - 1.9, gy - 1.6, gz + 0.4],
            [gx + 1.9, gy + 2.2, gz + 3.8],
            [212, 163, 128, 255],
        ),
        // Forearm sleeve trailing back
        (
            [gx - 2.1, gy - 1.9, gz + 3.8],
            [gx + 2.1, gy + 2.5, gz + 11.5],
            [48, 68, 108, 255],
        ),
    ];

    for (from, to, color) in boxes {
        let dummy = ModelElement {
            uuid: String::new(),
            name: String::new(),
            group: None,
            from,
            to,
            rotation: None,
            faces: crate::model::FaceDir::ALL
                .into_iter()
                .map(|d| {
                    (
                        d,
                        crate::model::FaceUv {
                            uv: [0.0, 0.0, 4.0, 4.0],
                            texture: "#arm".to_string(),
                            rotation: 0,
                            mirror_group: None,
                        },
                    )
                })
                .collect(),
            role: crate::model::SurfaceRole::SolidMetal {
                material: String::new(),
                sharp_edge: false,
                bevel: false,
                emissive: false,
            },
            floating: false,
            cage_pair_id: None,
            illegal_multi_axis: false,
        };
        for (dir, pts) in element_world_quads(&dummy) {
            quads.push(RenderQuad {
                pts,
                uvs: [Vec2::ZERO; 4],
                tex_key: "#arm".to_string(),
                shade: face_shade(dir, false),
                solid_fallback: Some(color),
                mask: false,
            });
        }
    }
}

fn edge_fn(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)
}

fn render_panel_into(
    canvas: &mut RgbaImage,
    ox: u32,
    oy: u32,
    panel_size: u32,
    title: &str,
    elements: &[ModelElement],
    grip_anchor: [f32; 3],
    painted: &PaintedAssets,
    cam: CameraView,
    anim_frame: u32,
) {
    let header_h = 20u32.min(panel_size / 4);
    for y in 0..panel_size {
        for x in 0..panel_size {
            let border = x == 0 || y == 0 || x + 1 == panel_size || y + 1 == panel_size;
            let col = if border {
                BORDER_COLOR
            } else if y < header_h {
                HEADER_BG
            } else {
                BG_COLOR
            };
            canvas.put_pixel(ox + x, oy + y, Rgba(col));
        }
    }
    draw_label(canvas, ox + 7, oy + 6, title, LABEL_COLOR);

    let view_y0 = oy + header_h + 2;
    let view_h = panel_size.saturating_sub(header_h + 4);
    let view_w = panel_size.saturating_sub(4);
    let view_x0 = ox + 2;
    if view_w < 8 || view_h < 8 {
        return;
    }

    if cam.gui_slot_box {
        // Draw classic Minecraft inventory slot square inside the panel
        let slot_margin = (view_w.min(view_h) / 8).max(6);
        let sx0 = view_x0 + slot_margin;
        let sy0 = view_y0 + slot_margin;
        let sx1 = view_x0 + view_w - slot_margin;
        let sy1 = view_y0 + view_h - slot_margin;
        for y in sy0..sy1 {
            for x in sx0..sx1 {
                let c = if x == sx0 || y == sy0 {
                    [55, 55, 55, 255]
                } else if x + 1 == sx1 || y + 1 == sy1 {
                    [225, 225, 225, 255]
                } else {
                    [139, 139, 139, 255]
                };
                canvas.put_pixel(x, y, Rgba(c));
            }
        }
    }

    let mut quads = collect_render_quads(elements, cam.front_lit);
    if cam.draw_arm {
        append_reference_arm_quads(&mut quads, grip_anchor);
    }
    if quads.is_empty() {
        return;
    }

    // Compute camera-space bounds to fit cleanly inside viewport
    let mut min_c = Vec3::splat(f32::INFINITY);
    let mut max_c = Vec3::splat(f32::NEG_INFINITY);
    for q in &quads {
        for &p in &q.pts {
            let cp = cam.rot * (p - Vec3::splat(8.0));
            min_c = min_c.min(cp);
            max_c = max_c.max(cp);
        }
    }
    let span_x = (max_c.x - min_c.x).max(2.0);
    let span_y = (max_c.y - min_c.y).max(2.0);
    let pad_factor = if cam.gui_slot_box { 0.72 } else { 0.86 };
    let scale = ((view_w as f32 * pad_factor) / span_x)
        .min((view_h as f32 * pad_factor) / span_y)
        .max(0.5);
    let center_c = (min_c + max_c) * 0.5;
    let cx_px = view_x0 as f32 + view_w as f32 * 0.5;
    let cy_px = view_y0 as f32 + view_h as f32 * 0.5;

    draw_quads(
        canvas,
        quads,
        painted,
        cam,
        anim_frame,
        [view_x0, view_y0, view_w, view_h],
        center_c,
        scale,
        cx_px,
        cy_px,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_quads(
    canvas: &mut RgbaImage,
    quads: Vec<RenderQuad>,
    painted: &PaintedAssets,
    cam: CameraView,
    anim_frame: u32,
    viewport: [u32; 4],
    center_c: Vec3,
    scale: f32,
    cx_px: f32,
    cy_px: f32,
    distance: Option<f32>,
) {
    let [view_x0, view_y0, view_w, view_h] = viewport;
    let mut zbuf = vec![f32::NEG_INFINITY; (view_w * view_h) as usize];

    let mut translucent = Vec::new();
    for q in &quads {
        let mut s_pts = [Vec2::ZERO; 4];
        let mut z_vals = [0.0f32; 4];
        let mut inv = [1.0; 4];
        for k in 0..4 {
            let cp = cam.rot * (q.pts[k] - Vec3::splat(8.0)) - center_c;
            if let Some(d) = distance {
                inv[k] = d / (d - cp.z);
            }
            s_pts[k] = Vec2::new(cx_px + cp.x * scale * inv[k], cy_px - cp.y * scale * inv[k]);
            z_vals[k] = cp.z;
        }

        // Raster edge tolerance can otherwise fetch a texel in a neighboring island.
        let uv_min = q.uvs[0].min(q.uvs[2]);
        let uv_max = q.uvs[0].max(q.uvs[2]);
        let inset = ((uv_max - uv_min) * 0.25).min(Vec2::splat(0.00001));
        // Split quad [0,1,2,3] into two triangles: (0,1,2) and (0,2,3)
        for &(i0, i1, i2) in &[(0usize, 1usize, 2usize), (0usize, 2usize, 3usize)] {
            let a = s_pts[i0];
            let b = s_pts[i1];
            let c = s_pts[i2];
            let area = edge_fn(a, b, c);
            if area.abs() < 1e-3 {
                continue;
            }
            let inv_area = 1.0 / area;

            let min_x = (a.x.min(b.x).min(c.x).floor() as i32).max(view_x0 as i32);
            let max_x = (a.x.max(b.x).max(c.x).ceil() as i32).min((view_x0 + view_w - 1) as i32);
            let min_y = (a.y.min(b.y).min(c.y).floor() as i32).max(view_y0 as i32);
            let max_y = (a.y.max(b.y).max(c.y).ceil() as i32).min((view_y0 + view_h - 1) as i32);

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let p = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
                    let w0 = edge_fn(b, c, p) * inv_area;
                    let w1 = edge_fn(c, a, p) * inv_area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }

                    let denom = w0 * inv[i0] + w1 * inv[i1] + w2 * inv[i2];
                    let (w0, w1, w2) = (
                        w0 * inv[i0] / denom,
                        w1 * inv[i1] / denom,
                        w2 * inv[i2] / denom,
                    );
                    let z = w0 * z_vals[i0] + w1 * z_vals[i1] + w2 * z_vals[i2];
                    let z_idx = ((py as u32 - view_y0) * view_w + (px as u32 - view_x0)) as usize;
                    if z < zbuf[z_idx] {
                        continue;
                    }

                    let (raw_rgba, is_em) = if let Some(solid) = q.solid_fallback {
                        let mut fill = solid;
                        if q.mask {
                            let uv = (q.uvs[i0] * w0 + q.uvs[i1] * w1 + q.uvs[i2] * w2)
                                .clamp(uv_min + inset, uv_max - inset);
                            fill[3] =
                                sample_material_texel(&q.tex_key, uv.x, uv.y, painted, anim_frame)
                                    .0[3];
                        }
                        (fill, false)
                    } else {
                        let uv = (q.uvs[i0] * w0 + q.uvs[i1] * w1 + q.uvs[i2] * w2)
                            .clamp(uv_min + inset, uv_max - inset);
                        sample_material_texel(&q.tex_key, uv.x, uv.y, painted, anim_frame)
                    };

                    if raw_rgba[3] == 0 {
                        continue;
                    }

                    let mult = if is_em { 1.0 } else { q.shade };
                    let out = [
                        ((raw_rgba[0] as f32 * mult).round() as u32).min(255) as u8,
                        ((raw_rgba[1] as f32 * mult).round() as u32).min(255) as u8,
                        ((raw_rgba[2] as f32 * mult).round() as u32).min(255) as u8,
                        if raw_rgba[3] == 252 { 255 } else { raw_rgba[3] },
                    ];
                    if out[3] == 255 {
                        zbuf[z_idx] = z;
                        canvas.put_pixel(px as u32, py as u32, Rgba(out));
                    } else if i1 != 2 || w2.abs() > 1e-4 {
                        translucent.push((z_idx, z, Rgba(out)));
                    }
                }
            }
        }
    }
    // Defer translucent fragments until opaque visibility is known.
    use image::Pixel;
    translucent.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
    for (idx, z, color) in translucent {
        if z >= zbuf[idx] {
            canvas
                .get_pixel_mut(view_x0 + idx as u32 % view_w, view_y0 + idx as u32 / view_w)
                .blend(&color);
        }
    }
}

pub fn render_contact_sheet(
    compiled: &CompiledWeapon,
    painted: &PaintedAssets,
    panel_size: u32,
) -> RgbaImage {
    let ps = panel_size.clamp(96, 1024);
    let mut sheet = RgbaImage::from_pixel(ps * 3, ps * 2, Rgba(BG_COLOR));

    let gui_cam = make_camera(90., 0., -45., true, false, true);
    let fp_cam = make_camera(115., 14., -10., false, true, false);
    let tp_cam = make_camera(55., 20., -12., false, true, false);
    let views = [
        (
            0,
            0,
            "SIDE VIEW",
            make_camera(90.0, 0.0, 0.0, false, false, false),
        ),
        (
            1,
            0,
            "FRONT EDGE",
            make_camera(0.0, 0.0, 0.0, false, false, false),
        ),
        (
            2,
            0,
            "3/4 HERO",
            make_camera(58.0, 18.0, 0.0, false, false, false),
        ),
        (0, 1, "GUI SLOT", gui_cam),
        (1, 1, "1ST PERSON", fp_cam),
        (2, 1, "3RD PERSON", tp_cam),
    ];

    for (col, row, title, cam) in views {
        if row == 1 {
            let slot = ["gui", "firstperson_righthand", "thirdperson_righthand"][col as usize];
            let n = if col == 0 { (ps - 24) * 3 / 4 } else { ps - 24 };
            let v = View {
                size: n,
                angles: [[90., 0., -45.], [115., 14., -10.], [55., 20., -12.]][col as usize],
                arm: col != 0,
                transparent: true,
                display: compiled.display.contains_key(slot).then(|| slot.to_owned()),
                ..View::default()
            };
            let mut blank = cam;
            blank.draw_arm = false;
            render_panel_into(
                &mut sheet,
                col * ps,
                row * ps,
                ps,
                title,
                &[],
                compiled.grip_anchor,
                painted,
                blank,
                0,
            );
            if let Ok(img) = preview(compiled, painted, &v) {
                image::imageops::overlay(
                    &mut sheet,
                    &img,
                    (col * ps + (ps - n) / 2) as i64,
                    (row * ps + 10 + (ps - n) / 2) as i64,
                );
            }
        } else {
            render_panel_into(
                &mut sheet,
                col * ps,
                row * ps,
                ps,
                title,
                &compiled.elements,
                compiled.grip_anchor,
                painted,
                cam,
                0,
            );
        }
    }

    sheet
}

pub fn render_animation_and_stages_strip(
    compiled: &CompiledWeapon,
    painted: &PaintedAssets,
    panel_size: u32,
) -> RgbaImage {
    let ps = panel_size.clamp(96, 1024);
    let max_frames = painted
        .anim_layers
        .iter()
        .map(|s| s.frame_count)
        .max()
        .unwrap_or(4)
        .max(4);
    let frame_samples = [0, max_frames / 4, max_frames / 2, (max_frames * 3) / 4];
    let total_panels = 4 + compiled.stages.len() as u32;
    let mut strip = RgbaImage::from_pixel(ps * total_panels, ps, Rgba(BG_COLOR));
    let hero_cam = make_camera(62.0, 16.0, 0.0, false, false, false);

    for (i, &f) in frame_samples.iter().enumerate() {
        let label = format!("ANIM F{f}");
        render_panel_into(
            &mut strip,
            (i as u32) * ps,
            0,
            ps,
            &label,
            &compiled.elements,
            compiled.grip_anchor,
            painted,
            hero_cam,
            f,
        );
    }

    for (s_idx, stage) in compiled.stages.iter().enumerate() {
        let label = format!("STAGE:{}", stage.name);
        render_panel_into(
            &mut strip,
            (4 + s_idx as u32) * ps,
            0,
            ps,
            &label,
            &stage.elements,
            compiled.grip_anchor,
            painted,
            hero_cam,
            frame_samples[2],
        );
    }

    strip
}

pub fn render_animated_gif(
    compiled: &CompiledWeapon,
    painted: &PaintedAssets,
    size: u32,
) -> Vec<u8> {
    let ps = size.clamp(96, 512);
    let total_frames = painted
        .anim_layers
        .iter()
        .map(|s| s.frame_count)
        .max()
        .unwrap_or(8)
        .clamp(6, 20);

    let mut buf = Vec::new();
    {
        let cursor = Cursor::new(&mut buf);
        let mut encoder = GifEncoder::new_with_speed(cursor, 10);
        let _ = encoder.set_repeat(Repeat::Infinite);

        for f in 0..total_frames {
            let yaw =
                54.0 + ((f as f32 / total_frames as f32) * std::f32::consts::TAU).sin() * 14.0;
            let cam = make_camera(yaw, 16.0, 0.0, false, false, false);
            let mut img = RgbaImage::from_pixel(ps, ps, Rgba(BG_COLOR));
            render_panel_into(
                &mut img,
                0,
                0,
                ps,
                &compiled.id,
                &compiled.elements,
                compiled.grip_anchor,
                painted,
                cam,
                f,
            );
            let frame = Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(60, 1));
            let _ = encoder.encode_frame(frame);
        }
    }
    buf
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn render_blueprint_svg(compiled: &CompiledWeapon) -> String {
    let mut min_p = Vec3::splat(f32::INFINITY);
    let mut max_p = Vec3::splat(f32::NEG_INFINITY);
    let mut all_quads = Vec::new();

    for elem in &compiled.elements {
        for (_, pts) in element_world_quads(elem) {
            for &p in &pts {
                min_p = min_p.min(p);
                max_p = max_p.max(p);
            }
            all_quads.push(pts);
        }
    }
    if !min_p.is_finite() {
        min_p = Vec3::ZERO;
        max_p = Vec3::splat(16.0);
    }
    let dims = max_p - min_p;
    let center = (min_p + max_p) * 0.5;
    let span = dims.x.max(dims.y).max(dims.z).max(16.0);
    let scale = 280.0 / span;

    let mut side_polys = String::new();
    let mut front_polys = String::new();
    for pts in &all_quads {
        let side_pts: Vec<String> = pts
            .iter()
            .map(|p| {
                format!(
                    "{:.1},{:.1}",
                    190.0 + (p.z - center.z) * scale,
                    225.0 - (p.y - center.y) * scale
                )
            })
            .collect();
        side_polys.push_str(&format!(
            "<polygon points=\"{}\" fill=\"#485b75\" fill-opacity=\"0.35\" stroke=\"#6ef4ff\" stroke-width=\"1\"/>\n",
            side_pts.join(" ")
        ));

        let front_pts: Vec<String> = pts
            .iter()
            .map(|p| {
                format!(
                    "{:.1},{:.1}",
                    530.0 + (p.x - center.x) * scale,
                    225.0 - (p.y - center.y) * scale
                )
            })
            .collect();
        front_polys.push_str(&format!(
            "<polygon points=\"{}\" fill=\"#c47f24\" fill-opacity=\"0.35\" stroke=\"#f2c14e\" stroke-width=\"1\"/>\n",
            front_pts.join(" ")
        ));
    }

    let safe_id = xml_escape(&compiled.id);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 720 400" width="720" height="400">
  <rect width="720" height="400" fill="#131722"/>
  <text x="20" y="28" fill="#e2ecff" font-family="monospace" font-size="15">rustblock blueprint :: {id} ({elems} elements | {w:.2} x {h:.2} x {d:.2} units)</text>
  <text x="60" y="54" fill="#6ef4ff" font-family="monospace" font-size="12">SIDE (Z-Y)</text>
  <text x="390" y="54" fill="#f2c14e" font-family="monospace" font-size="12">FRONT (X-Y)</text>
  {side_polys}
  {front_polys}
</svg>"##,
        id = safe_id,
        elems = compiled.elements.len(),
        w = dims.x,
        h = dims.y,
        d = dims.z,
    )
}

/// Exact output pixels, independent of the contact sheet's auto-fit and labels.
#[derive(serde::Deserialize)]
#[serde(default)]
pub struct View {
    pub size: u32,
    pub angles: [f32; 3],
    pub zoom: f32,
    pub frame: u32,
    pub projection: String,
    pub distance: Option<f32>,
    pub units: Option<f32>,
    pub center: Option<[f32; 3]>,
    pub display: Option<String>,
    pub arm: bool,
    pub transparent: bool,
    pub mode: String,
    pub shaded: bool,
}
impl Default for View {
    fn default() -> Self {
        Self {
            size: 1024,
            angles: [90., 0., 0.],
            zoom: 1.,
            frame: 0,
            projection: "orthographic".into(),
            distance: None,
            units: None,
            center: None,
            display: None,
            arm: false,
            transparent: false,
            shaded: false,
            mode: "textured".into(),
        }
    }
}
pub fn preview(
    model: &CompiledWeapon,
    painted: &PaintedAssets,
    v: &View,
) -> Result<RgbaImage, String> {
    if !(8..=4096).contains(&v.size) || v.zoom <= 0. || v.units.is_some_and(|n| n <= 0.) {
        return Err("size 8..4096, zoom and units must be positive".into());
    }
    let [yaw, pitch, roll] = v.angles;
    let gui = v.display.as_deref() == Some("gui");
    let cam = if gui {
        make_camera(0., 0., 0., true, false, false)
    } else {
        make_camera(
            yaw,
            pitch,
            roll,
            matches!(v.mode.as_str(), "textured" | "values") && !v.shaded,
            false,
            false,
        )
    };
    let mut qs = collect_render_quads(&model.elements, cam.front_lit);
    if qs.is_empty() {
        return Err("nothing visible in selection".into());
    }
    let painted_base = !matches!(v.mode.as_str(), "textured" | "values")
        && painted.base_png.pixels().any(|p| p[3] != 0);
    for q in &mut qs {
        q.mask = painted_base || q.tex_key != "#0";
        match v.mode.as_str() {
            "textured" | "values" => (),
            "clay" => {
                let [a, b, _, d] = q.pts;
                let normal = (b - a).cross(d - a).normalize_or_zero();
                q.shade = 0.64 + 0.35 * normal.dot(Vec3::new(-0.36, 0.81, -0.46));
                q.solid_fallback = Some([207, 217, 233, 255]);
            }
            "silhouette" => {
                q.solid_fallback = Some([255; 4]);
                q.shade = 1.;
            }
            _ => return Err("mode must be textured, values, clay or silhouette".into()),
        }
    }
    let origin = Vec3::splat(8.);
    if let Some(slot) = &v.display {
        let dt = model
            .display
            .get(slot)
            .ok_or_else(|| format!("no {slot} transform"))?;
        let [x, y, z] = dt.rotation.map(f32::to_radians);
        let rot = Mat3::from_rotation_x(x) * Mat3::from_rotation_y(y) * Mat3::from_rotation_z(z);
        for p in qs.iter_mut().flat_map(|q| &mut q.pts) {
            *p = origin + Vec3::from(dt.translation) + rot * ((*p - origin) * Vec3::from(dt.scale));
        }
    }
    if v.arm {
        append_reference_arm_quads(
            &mut qs,
            if v.display.is_some() {
                [8.; 3]
            } else {
                model.grip_anchor
            },
        );
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for p in qs.iter().flat_map(|q| q.pts) {
        let c = cam.rot * (p - origin);
        lo = lo.min(c);
        hi = hi.max(c);
    }
    let center = if let Some(p) = v.center {
        cam.rot * (Vec3::from(p) - origin)
    } else if gui {
        Vec3::ZERO
    } else {
        (lo + hi) * 0.5
    };
    let span = hi - lo;
    let distance = match v.projection.as_str() {
        "orthographic" => None,
        "perspective" => {
            let d = v.distance.unwrap_or(span.max_element().max(1.) * 2.5);
            if d <= 0. || d <= (hi - center).z {
                return Err("camera intersects model, increase distance".into());
            }
            Some(d)
        }
        _ => return Err("unknown projection".into()),
    };
    let units = v.units.unwrap_or_else(|| {
        if gui {
            16.
        } else {
            let mut extent = 0.01f32;
            for p in qs.iter().flat_map(|q| q.pts) {
                let c = cam.rot * (p - origin) - center;
                extent =
                    extent.max(c.x.abs().max(c.y.abs()) * distance.map_or(1., |d| d / (d - c.z)));
            }
            extent * 2.25
        }
    });
    let n = v.size;
    let mut out = RgbaImage::from_pixel(n, n, Rgba(if v.transparent { [0; 4] } else { BG_COLOR }));
    draw_quads(
        &mut out,
        qs,
        painted,
        cam,
        v.frame,
        [0, 0, n, n],
        center,
        n as f32 * v.zoom / units,
        n as f32 / 2.,
        n as f32 / 2.,
        distance,
    );
    if v.mode == "values" {
        for px in out.pixels_mut() {
            let [r, g, b, a] = px.0;
            let gray = ((54 * r as u32 + 183 * g as u32 + 19 * b as u32 + 128) >> 8) as u8;
            *px = Rgba([gray, gray, gray, a]);
        }
    }
    Ok(out)
}
