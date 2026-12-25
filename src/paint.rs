use std::collections::BTreeMap;

use image::{Rgba, RgbaImage};
use thiserror::Error;

use crate::dsl::{AnimFxKind, AnimLayerSpec, CustomPaletteSpec, CutoutShapeKind, WeaponRecipe};
use crate::model::{CompiledWeapon, FaceDir, ModelElement, SurfaceRole};

#[derive(Debug, Error)]
pub enum PaintError {
    #[error("Unknown material palette '{0}'")]
    UnknownPalette(String),
    #[error("Invalid hex color '{0}'")]
    InvalidHexColor(String),
    #[error("UV atlas overflow even at 256x256")]
    AtlasOverflow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteRamp {
    pub name: String,
    /// 5 discrete hue-shifted stops: [0: outline/deep shadow, 1: crevice, 2: mid body, 3: lit bevel, 4: specular glint]
    pub stops: [[u8; 4]; 5],
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AnimatedStrip {
    pub slot_key: String,
    pub name: String,
    #[serde(with = "embedded")]
    pub png: RgbaImage,
    pub frame_count: u32,
    pub frametime: u32,
    pub interpolate: bool,
    #[serde(with = "optional_image")]
    pub emissive_png: Option<RgbaImage>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PaintedAssets {
    #[serde(with = "embedded")]
    pub base_png: RgbaImage,
    #[serde(with = "optional_image")]
    pub emissive_png: Option<RgbaImage>,
    pub anim_layers: Vec<AnimatedStrip>,
}

pub fn parse_hex_rgba(hex: &str) -> Result<[u8; 4], PaintError> {
    let s = hex.trim().trim_start_matches('#');
    if !s.is_ascii() {
        return Err(PaintError::InvalidHexColor(hex.into()));
    }
    match s.len() {
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16)
                .map_err(|_| PaintError::InvalidHexColor(hex.to_string()))?;
            let g = u8::from_str_radix(&s[2..4], 16)
                .map_err(|_| PaintError::InvalidHexColor(hex.to_string()))?;
            let b = u8::from_str_radix(&s[4..6], 16)
                .map_err(|_| PaintError::InvalidHexColor(hex.to_string()))?;
            Ok([r, g, b, 255])
        }
        8 => {
            let r = u8::from_str_radix(&s[0..2], 16)
                .map_err(|_| PaintError::InvalidHexColor(hex.to_string()))?;
            let g = u8::from_str_radix(&s[2..4], 16)
                .map_err(|_| PaintError::InvalidHexColor(hex.to_string()))?;
            let b = u8::from_str_radix(&s[4..6], 16)
                .map_err(|_| PaintError::InvalidHexColor(hex.to_string()))?;
            let a = u8::from_str_radix(&s[6..8], 16)
                .map_err(|_| PaintError::InvalidHexColor(hex.to_string()))?;
            Ok([r, g, b, a])
        }
        _ => Err(PaintError::InvalidHexColor(hex.to_string())),
    }
}

pub fn builtin_palettes() -> Vec<PaletteRamp> {
    let mk = |name: &str, hexes: [&str; 5]| PaletteRamp {
        name: name.to_string(),
        stops: [
            parse_hex_rgba(hexes[0]).unwrap(),
            parse_hex_rgba(hexes[1]).unwrap(),
            parse_hex_rgba(hexes[2]).unwrap(),
            parse_hex_rgba(hexes[3]).unwrap(),
            parse_hex_rgba(hexes[4]).unwrap(),
        ],
    };

    vec![
        mk(
            "dark_forged_steel",
            ["#121622", "#242f42", "#485b75", "#7e99b8", "#d6eeff"],
        ),
        mk(
            "silver_steel",
            ["#1b2230", "#3e4d63", "#798da8", "#b8cce0", "#f4fbff"],
        ),
        mk(
            "royal_gold",
            ["#3a1c0a", "#784116", "#c47f24", "#f2c14e", "#fff6b8"],
        ),
        mk(
            "obsidian_leather",
            ["#140b0e", "#2b171b", "#4e2a29", "#754238", "#a36450"],
        ),
        mk(
            "aether_cyan",
            ["#091e2b", "#0e4d68", "#1aa3c4", "#6ef4ff", "#ebffff"],
        ),
        mk(
            "void_amethyst",
            ["#170829", "#3d1466", "#7d2ec4", "#c96eff", "#fbe8ff"],
        ),
        mk(
            "solar_magma",
            ["#2e0a0c", "#781c14", "#d44d16", "#ff9e24", "#fff9c4"],
        ),
        mk(
            "crimson_blood",
            ["#1f070d", "#59111e", "#a61c2e", "#f04858", "#ffdbe0"],
        ),
        mk(
            "emerald_jade",
            ["#08211b", "#114f3d", "#1f996e", "#5ce6a8", "#e6fff4"],
        ),
        mk(
            "ash_wood",
            ["#1c1411", "#382820", "#5c4334", "#85634d", "#b59177"],
        ),
        mk(
            "ivory_marble",
            ["#2c2a38", "#57556b", "#9492a6", "#d2d0de", "#fbfaff"],
        ),
    ]
}

pub(crate) fn build_palette_map(
    custom: &[CustomPaletteSpec],
) -> Result<BTreeMap<String, PaletteRamp>, PaintError> {
    let mut map = BTreeMap::new();
    for p in builtin_palettes() {
        map.insert(p.name.clone(), p);
    }
    for c in custom {
        if c.stops.len() < 3 {
            return Err(PaintError::InvalidHexColor(format!(
                "custom palette '{}' needs at least 3 hex stops",
                c.name
            )));
        }
        let mut parsed = Vec::with_capacity(c.stops.len());
        for h in &c.stops {
            parsed.push(parse_hex_rgba(h)?);
        }
        let stops = [
            parsed[0],
            parsed[1.min(parsed.len() - 1)],
            parsed[parsed.len() / 2],
            parsed[(parsed.len() - 2).max(1)],
            *parsed.last().unwrap(),
        ];
        map.insert(
            c.name.clone(),
            PaletteRamp {
                name: c.name.clone(),
                stops,
            },
        );
    }
    Ok(map)
}

fn face_unit_dims(elem: &ModelElement, dir: FaceDir) -> (f32, f32) {
    let dx = (elem.to[0] - elem.from[0]).abs();
    let dy = (elem.to[1] - elem.from[1]).abs();
    let dz = (elem.to[2] - elem.from[2]).abs();
    match dir {
        FaceDir::North | FaceDir::South => (dx.max(0.25), dy.max(0.25)),
        FaceDir::East | FaceDir::West => (dz.max(0.25), dy.max(0.25)),
        FaceDir::Up | FaceDir::Down => (dx.max(0.25), dz.max(0.25)),
    }
}

#[derive(Debug, Clone)]
struct PackedIsland {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    role: SurfaceRole,
    dir: FaceDir,
}

fn try_pack_islands(
    compiled: &CompiledWeapon,
    atlas_dim: u32,
    px_per_unit: f32,
) -> Option<(Vec<(usize, FaceDir, [u32; 4], bool)>, Vec<PackedIsland>)> {
    let pad = 2u32;
    let mut cur_x = 1u32;
    let mut cur_y = 1u32;
    let mut row_h = 0u32;

    let mut mirror_cache: BTreeMap<String, [u32; 4]> = BTreeMap::new();
    let mut assignments = Vec::new();
    let mut islands = Vec::new();

    for (e_idx, elem) in compiled.elements.iter().enumerate() {
        for (&dir, fuv) in &elem.faces {
            if fuv.texture != "#0" {
                continue;
            }
            let (uw, uh) = face_unit_dims(elem, dir);
            let pw = ((uw * px_per_unit).round() as u32).clamp(2, atlas_dim.saturating_sub(4));
            let ph = ((uh * px_per_unit).round() as u32).clamp(2, atlas_dim.saturating_sub(4));

            // Pair East/West single-face cutouts & decals on the same mirror_group by flipping U on East
            let flip_u =
                fuv.mirror_group.is_some() && dir == FaceDir::East && elem.faces.len() == 1;
            let cache_key = fuv.mirror_group.as_ref().map(|g| {
                if elem.faces.len() == 1 && (dir == FaceDir::East || dir == FaceDir::West) {
                    format!("{g}:planar_ew")
                } else {
                    format!("{g}:{}", dir.as_str())
                }
            });

            if let Some(ref key) = cache_key {
                if let Some(&rect) = mirror_cache.get(key) {
                    assignments.push((e_idx, dir, rect, flip_u));
                    continue;
                }
            }

            if cur_x + pw + pad > atlas_dim {
                cur_x = 1;
                cur_y += row_h + pad;
                row_h = 0;
            }
            if cur_y + ph + 1 > atlas_dim {
                return None;
            }

            let rect = [cur_x, cur_y, cur_x + pw, cur_y + ph];
            if let Some(key) = cache_key {
                mirror_cache.insert(key, rect);
            }
            assignments.push((e_idx, dir, rect, flip_u));
            islands.push(PackedIsland {
                x: cur_x,
                y: cur_y,
                w: pw,
                h: ph,
                role: elem.role.clone(),
                dir,
            });

            cur_x += pw + pad;
            row_h = row_h.max(ph);
        }
    }
    Some((assignments, islands))
}

/// Removes isolated 1px sawtooth pimples protruding from straight cutout edges.
pub fn clean_cutout_jaggies(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32) {
    let x1 = (x0 + w).min(img.width());
    let y1 = (y0 + h).min(img.height());
    let mut total_opaque = 0u32;
    for y in y0..y1 {
        for x in x0..x1 {
            if img.get_pixel(x, y)[3] > 0 {
                total_opaque += 1;
            }
        }
    }
    if total_opaque <= 6 {
        return;
    }

    let mut to_clear = Vec::new();
    for y in y0..y1 {
        for x in x0..x1 {
            if img.get_pixel(x, y)[3] == 0 {
                continue;
            }
            let up = y > y0 && img.get_pixel(x, y - 1)[3] > 0;
            let down = y + 1 < y1 && img.get_pixel(x, y + 1)[3] > 0;
            let left = x > x0 && img.get_pixel(x - 1, y)[3] > 0;
            let right = x + 1 < x1 && img.get_pixel(x + 1, y)[3] > 0;
            let n4 = (up as u8) + (down as u8) + (left as u8) + (right as u8);

            if n4 == 0 {
                to_clear.push((x, y));
            } else if n4 == 1 {
                // Keep true tip apexes at the extreme top/bottom of a silhouette, remove lateral sawtooth pimples
                let is_side_tooth = (left && !right && y > y0 + 1 && y + 2 < y1)
                    || (right && !left && y > y0 + 1 && y + 2 < y1);
                if is_side_tooth {
                    let parent_x = if left { x - 1 } else { x + 1 };
                    let wall_continues = img.get_pixel(parent_x, y - 1)[3] > 0
                        && img.get_pixel(parent_x, y + 1)[3] > 0;
                    if wall_continues {
                        to_clear.push((x, y));
                    }
                }
            }
        }
    }
    for (x, y) in to_clear {
        img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
    }
}

fn paint_island(
    base: &mut RgbaImage,
    emissive: &mut RgbaImage,
    has_emissive: &mut bool,
    island: &PackedIsland,
    palettes: &BTreeMap<String, PaletteRamp>,
) -> Result<(), PaintError> {
    let get_pal = |name: &str| -> Result<&PaletteRamp, PaintError> {
        palettes
            .get(name)
            .ok_or_else(|| PaintError::UnknownPalette(name.to_string()))
    };

    let put = |img: &mut RgbaImage, dx: u32, dy: u32, c: [u8; 4]| {
        img.put_pixel(island.x + dx, island.y + dy, Rgba(c));
    };

    match &island.role {
        SurfaceRole::SolidMetal {
            material,
            sharp_edge,
            bevel,
            emissive: is_em,
        } => {
            let p = get_pal(material)?;
            let w = island.w;
            let h = island.h;
            for dy in 0..h {
                for dx in 0..w {
                    let on_left = dx == 0;
                    let on_right = dx + 1 == w;
                    let on_top = dy == 0;
                    let on_bot = dy + 1 == h;

                    let col = if *sharp_edge
                        && matches!(island.dir, FaceDir::East | FaceDir::West)
                        && w >= 4
                    {
                        // Sword/spear flat side: razor specular cutting edges + dark fuller groove + cel facet
                        if on_left || on_right {
                            p.stops[4]
                        } else if on_top {
                            p.stops[3]
                        } else if on_bot {
                            p.stops[0]
                        } else if dx == 1 || dx + 2 == w {
                            p.stops[1]
                        } else if dx == w / 2 && h >= 6 && dy > 1 && dy + 2 < h {
                            p.stops[0]
                        } else if (dx + dy / 3) % 5 == 0 {
                            p.stops[3]
                        } else {
                            p.stops[2]
                        }
                    } else if *bevel && w >= 3 && h >= 3 {
                        if on_bot || on_right {
                            p.stops[0]
                        } else if on_top || on_left {
                            p.stops[3]
                        } else if dx == 1 && dy == 1 {
                            p.stops[4]
                        } else if dy > (h * 2) / 3 || dx > (w * 2) / 3 {
                            p.stops[1]
                        } else {
                            p.stops[2]
                        }
                    } else if on_top || on_left {
                        p.stops[3]
                    } else if on_bot || on_right {
                        p.stops[1]
                    } else {
                        p.stops[2]
                    };

                    put(base, dx, dy, col);
                    if *is_em {
                        put(emissive, dx, dy, col);
                        *has_emissive = true;
                    }
                }
            }
        }

        SurfaceRole::GripWrap { material, stripes } => {
            let p = get_pal(material)?;
            let period = (island.h / (*stripes).max(2)).max(3);
            for dy in 0..island.h {
                let band = dy % period;
                for dx in 0..island.w {
                    let col = if dx == 0 || dy + 1 == island.h {
                        p.stops[0]
                    } else if band == 0 {
                        p.stops[0]
                    } else if band == 1 {
                        p.stops[3]
                    } else if dx + 1 == island.w {
                        p.stops[1]
                    } else if (dx + dy) % 4 == 0 {
                        p.stops[3]
                    } else {
                        p.stops[2]
                    };
                    put(base, dx, dy, col);
                }
            }
        }

        SurfaceRole::OpenworkCage {
            material,
            window_bars,
        } => {
            let p = get_pal(material)?;
            let w = island.w;
            let h = island.h;
            let bar_period = (h / ((*window_bars).max(1) + 1)).max(4);
            for dy in 0..h {
                for dx in 0..w {
                    let border_x = if w >= 6 { 2 } else { 1 };
                    let border_y = if h >= 8 { 2 } else { 1 };
                    let in_window = matches!(island.dir, FaceDir::East | FaceDir::West)
                        && dx >= border_x
                        && dx + border_x < w
                        && dy >= border_y
                        && dy + border_y < h;

                    let is_crossbar = in_window && (dy % bar_period == 0);
                    if in_window && !is_crossbar {
                        // Transparent openwork window revealing recessed animated core!
                        continue;
                    }

                    let col = if dx == 0 || dy + 1 == h {
                        p.stops[0]
                    } else if dy == 0 || dx + 1 == w {
                        p.stops[3]
                    } else if is_crossbar {
                        if dx == border_x {
                            p.stops[3]
                        } else {
                            p.stops[1]
                        }
                    } else if dx == border_x || dx + border_x + 1 == w {
                        p.stops[0]
                    } else {
                        p.stops[2]
                    };
                    put(base, dx, dy, col);
                }
            }
        }

        SurfaceRole::GemFacet {
            material,
            emissive: is_em,
        } => {
            let p = get_pal(material)?;
            let cx = (island.w as f32 - 1.0) * 0.5;
            let cy = (island.h as f32 - 1.0) * 0.5;
            let max_r = (cx.max(1.0) + cy.max(1.0)).max(1.0);
            for dy in 0..island.h {
                for dx in 0..island.w {
                    let manhattan = (dx as f32 - cx).abs() + (dy as f32 - cy).abs();
                    let norm = manhattan / max_r;
                    let col = if dx == 0 || dy == 0 || dx + 1 == island.w || dy + 1 == island.h {
                        p.stops[0]
                    } else if norm < 0.24 {
                        p.stops[4]
                    } else if norm < 0.52 {
                        p.stops[3]
                    } else if (dx as f32) <= cx && (dy as f32) <= cy {
                        p.stops[3]
                    } else {
                        p.stops[2]
                    };
                    put(base, dx, dy, col);
                    if *is_em && norm < 0.78 {
                        put(emissive, dx, dy, col);
                        *has_emissive = true;
                    }
                }
            }
        }

        SurfaceRole::CutoutSilhouette {
            material,
            shape,
            emissive: is_em,
        } => {
            let p = get_pal(material)?;
            let w = island.w;
            let h = island.h;
            let mut mask = vec![false; (w * h) as usize];

            for dy in 0..h {
                let yf = if h > 1 {
                    dy as f32 / (h - 1) as f32
                } else {
                    0.5
                };
                for dx in 0..w {
                    let xf = if w > 1 {
                        dx as f32 / (w - 1) as f32
                    } else {
                        0.5
                    };
                    let center_dist = (xf - 0.5).abs() * 2.0;

                    let from_base = 1.0 - yf;
                    let inside = match shape {
                        CutoutShapeKind::FullSheet => true,
                        CutoutShapeKind::BladeEdge => {
                            // Wide near crossguard base (from_base=0), tapering sharply to needle point at top (from_base=1)
                            let profile = (1.0 - from_base.powf(1.35)) * 0.90 + 0.05;
                            let notch = (from_base > 0.20 && from_base < 0.26)
                                || (from_base > 0.50 && from_base < 0.55);
                            let eff = if notch { profile * 0.74 } else { profile };
                            center_dist <= eff && yf >= 0.02
                        }
                        CutoutShapeKind::HalberdWing => {
                            // Swept crescent halberd wing with inner cutout crescent
                            let outer = (1.0 - (from_base - 0.45).abs() * 1.55).clamp(0.15, 0.98);
                            let inner_void =
                                center_dist < 0.26 && from_base > 0.25 && from_base < 0.68;
                            center_dist <= outer && !inner_void
                        }
                        CutoutShapeKind::TwinFang => {
                            // Split twin-fang silhouette widest at guard base, tapering cleanly to twin points at top
                            let outer =
                                ((1.0 - from_base.powf(1.30)) * 0.88 + 0.08).clamp(0.08, 0.96);
                            let channel = center_dist < 0.24 && from_base < 0.84;
                            center_dist <= outer && !channel && yf >= 0.02
                        }
                        CutoutShapeKind::DecalFiligree => {
                            // Crisp diamond-and-chevron filigree trim
                            let d = (xf - 0.5).abs() + (yf - 0.5).abs();
                            (d <= 0.72 && d >= 0.28) || (d < 0.18)
                        }
                        CutoutShapeKind::RuneStrip => {
                            // Vertical column of discrete pixel runes
                            let cell_y = dy % 5;
                            center_dist <= 0.55 && cell_y != 4 && !(cell_y == 2 && dx == w / 2)
                        }
                    };
                    mask[(dy * w + dx) as usize] = inside;
                }
            }

            // Paint initial mask, run anti-jag cleanup, then shade discrete outline + specular edge
            for dy in 0..h {
                for dx in 0..w {
                    if mask[(dy * w + dx) as usize] {
                        put(base, dx, dy, p.stops[2]);
                    }
                }
            }
            clean_cutout_jaggies(base, island.x, island.y, w, h);

            let mut cleaned = vec![false; (w * h) as usize];
            for dy in 0..h {
                for dx in 0..w {
                    cleaned[(dy * w + dx) as usize] =
                        base.get_pixel(island.x + dx, island.y + dy)[3] > 0;
                }
            }
            let is_on = |x: i32, y: i32| -> bool {
                if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                    false
                } else {
                    cleaned[(y as u32 * w + x as u32) as usize]
                }
            };

            for dy in 0..h {
                for dx in 0..w {
                    let ix = dx as i32;
                    let iy = dy as i32;
                    if !is_on(ix, iy) {
                        continue;
                    }
                    let boundary = !is_on(ix - 1, iy)
                        || !is_on(ix + 1, iy)
                        || !is_on(ix, iy - 1)
                        || !is_on(ix, iy + 1);
                    let outer_lat = !is_on(ix - 1, iy) || !is_on(ix + 1, iy);
                    let col = if outer_lat
                        && matches!(
                            shape,
                            CutoutShapeKind::BladeEdge
                                | CutoutShapeKind::HalberdWing
                                | CutoutShapeKind::TwinFang
                        ) {
                        p.stops[4]
                    } else if boundary {
                        if !is_on(ix, iy - 1) {
                            p.stops[3]
                        } else {
                            p.stops[0]
                        }
                    } else if !is_on(ix - 2, iy) || !is_on(ix + 2, iy) {
                        p.stops[3]
                    } else if (dx + dy) % 4 == 0 {
                        p.stops[1]
                    } else {
                        p.stops[2]
                    };
                    put(base, dx, dy, col);
                    if *is_em {
                        put(emissive, dx, dy, col);
                        *has_emissive = true;
                    }
                }
            }
        }

        SurfaceRole::AnimatedLayer { .. } => {}
    }

    Ok(())
}

fn int_hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

pub(crate) fn generate_anim_strip(
    spec: &AnimLayerSpec,
    dim: u32,
    palettes: &BTreeMap<String, PaletteRamp>,
) -> Result<AnimatedStrip, PaintError> {
    let pal = palettes
        .get(&spec.palette)
        .ok_or_else(|| PaintError::UnknownPalette(spec.palette.clone()))?;
    let frames = spec.frames.max(2);
    let total_h = dim * frames;
    let mut strip = RgbaImage::from_pixel(dim, total_h, Rgba([0, 0, 0, 0]));
    let mut em_strip = if spec.emissive {
        Some(RgbaImage::from_pixel(dim, total_h, Rgba([0, 0, 0, 0])))
    } else {
        None
    };

    let tau = std::f32::consts::TAU;
    for f in 0..frames {
        let phase = (f as f32 / frames as f32) * tau;
        let y_off = f * dim;

        for y in 0..dim {
            let yf = y as f32 / dim as f32;
            for x in 0..dim {
                let xf = x as f32 / dim as f32;
                let center_d = (xf - 0.5).abs() * 2.0;

                let px_opt: Option<[u8; 4]> = match spec.kind {
                    AnimFxKind::MagmaFlow => {
                        // Seamless upward-scrolling molten lava veins & dark basalt plates
                        let v_scroll = (yf + f as f32 / frames as f32).fract();
                        let w1 = (xf * tau * 2.0 + (v_scroll * tau * 2.0).sin() * 1.1).sin();
                        let w2 = (v_scroll * tau * 3.0 + (xf * tau).cos() * 1.3).cos();
                        let val = (w1 + w2) * 0.5;
                        let col = if val > 0.58 {
                            pal.stops[4]
                        } else if val > 0.25 {
                            pal.stops[3]
                        } else if val > -0.15 {
                            pal.stops[2]
                        } else if val > -0.52 {
                            pal.stops[1]
                        } else {
                            pal.stops[0]
                        };
                        Some(col)
                    }

                    AnimFxKind::Flame => {
                        // Licking outer pixel flames tapering cleanly to sharp point at top (yf -> 0),
                        // flaring wide enough laterally to dance clearly outside steel blades while staying inside a 2px transparent border.
                        if x < 2 || x + 2 >= dim || y < 2 || y + 2 >= dim {
                            None
                        } else {
                            let sway = (yf * 10.0 + phase * 2.0).sin() * 0.11
                                + (yf * 17.0 + phase * 3.0).cos() * 0.06;
                            let d = (xf - (0.5 + sway)).abs() * 2.0;
                            // Zero at top (yf <= 0.06), widest around lower-mid (yf ~ 0.68), pinched at base (yf >= 0.95)
                            let top_taper = ((yf - 0.05) / 0.85).clamp(0.0, 1.0).powf(0.70);
                            let base_pinch = ((0.95 - yf) / 0.14).clamp(0.0, 1.0);
                            let tongues = 0.80 + 0.20 * (yf * 14.0 + phase * 2.0).cos();
                            let envelope = (top_taper * base_pinch * tongues * 0.84).min(0.88);

                            // Rising detached 2px ember sparks inside safe outer aura lanes
                            let spark_t = (yf + f as f32 / frames as f32).fract();
                            let spark_id = (spark_t * 7.0) as u32;
                            let spark_x =
                                0.14 + ((int_hash(spark_id * 41 + 3) % 72) as f32) / 100.0;
                            let is_spark = yf > 0.08
                                && yf < 0.86
                                && (xf - spark_x).abs() < 0.032
                                && (spark_t * 7.0).fract() < 0.18;

                            if is_spark {
                                Some(pal.stops[4])
                            } else if envelope > 0.04 && d < envelope * 0.28 {
                                Some(pal.stops[4])
                            } else if envelope > 0.04 && d < envelope * 0.54 {
                                Some(pal.stops[3])
                            } else if envelope > 0.04 && d < envelope * 0.80 {
                                Some(pal.stops[2])
                            } else if envelope > 0.04 && d < envelope * 0.97 {
                                Some(pal.stops[1])
                            } else {
                                None
                            }
                        }
                    }

                    AnimFxKind::Lightning => {
                        // Crisp crackling electric arcs snapping across outer twin branches with seamless loop wrap
                        if x < 2 || x + 2 >= dim || y < 2 || y + 2 >= dim {
                            None
                        } else {
                            let cycle = (frames / 2).max(1);
                            let step_f = (f / 2) % cycle;
                            let seg = (y * 10) / dim;
                            let taper = (1.0 - (yf - 0.5).abs() * 0.85).clamp(0.25, 1.0);
                            let jitter_a =
                                ((int_hash(step_f * 131 + seg * 17) % 100) as f32 / 100.0 - 0.5)
                                    * 0.34;
                            let jitter_b =
                                ((int_hash(step_f * 97 + seg * 29 + 7) % 100) as f32 / 100.0 - 0.5)
                                    * 0.36;
                            // Place twin outer lightning branches at xf ~ 0.27 and xf ~ 0.73 so arcs visibly crackle outside central spearheads/blades
                            let bolt_a = (xf - (0.28 + jitter_a * taper)).abs();
                            let bolt_b = (xf - (0.72 + jitter_b * taper)).abs();
                            let px_size = 1.0 / dim as f32;

                            if bolt_a < px_size * 1.05 || (f % 3 != 0 && bolt_b < px_size * 0.95) {
                                Some(pal.stops[4])
                            } else if bolt_a < px_size * 2.2
                                || (f % 3 != 0 && bolt_b < px_size * 1.9)
                            {
                                Some(pal.stops[3])
                            } else if bolt_a < px_size * 3.2
                                || (f % 3 != 0 && bolt_b < px_size * 2.8)
                            {
                                Some(pal.stops[1])
                            } else {
                                None
                            }
                        }
                    }

                    AnimFxKind::EdgeSheen => {
                        // Traveling diagonal metallic specular sheen band sweeping hilt -> tip
                        let sweep_pos = -0.35 + (f as f32 / frames as f32) * 1.7;
                        let diag = (1.0 - yf) + (xf - 0.5) * 0.45;
                        let dist = (diag - sweep_pos).abs();
                        if center_d <= 0.82 && dist < 0.045 {
                            Some(pal.stops[4])
                        } else if center_d <= 0.82 && dist < 0.095 {
                            Some(pal.stops[3])
                        } else {
                            None
                        }
                    }

                    AnimFxKind::SwayingLeaves => {
                        // Wind-swaying hanging leaf/ribbon clusters
                        let sway = (phase + yf * 2.2).sin() * 0.14;
                        let lx = xf - (0.5 + sway);
                        let leaf_w = (1.0 - (yf - 0.45).abs() * 1.8).clamp(0.0, 0.36);
                        if lx.abs() < leaf_w * 0.35 {
                            Some(pal.stops[3])
                        } else if lx.abs() < leaf_w * 0.8 {
                            Some(pal.stops[2])
                        } else if lx.abs() < leaf_w {
                            Some(pal.stops[0])
                        } else {
                            None
                        }
                    }

                    AnimFxKind::VoidEmbers => {
                        // Rising discrete 2x2 / 3x3 pixel void crystals & runes
                        let mut hit = None;
                        for idx in 0..9u32 {
                            let base_x = 0.22 + ((int_hash(idx * 53) % 56) as f32) / 100.0;
                            let base_y = (1.0
                                - ((f as f32 / frames as f32) + (idx as f32 * 0.11)).fract())
                            .clamp(0.05, 0.95);
                            let dx = (xf - base_x).abs() * dim as f32;
                            let dy = (yf - base_y).abs() * dim as f32;
                            if dx + dy < 1.2 {
                                hit = Some(pal.stops[4]);
                                break;
                            } else if dx + dy < 2.4 {
                                hit = Some(pal.stops[3]);
                            } else if dx + dy < 3.3 && hit.is_none() {
                                hit = Some(pal.stops[1]);
                            }
                        }
                        hit
                    }

                    AnimFxKind::PulseGem => {
                        // Breathing diamond energy core with concentric facet rings
                        let pulse = 0.55 + 0.28 * phase.sin();
                        let manhattan = (xf - 0.5).abs() + (yf - 0.5).abs();
                        if manhattan < 0.18 * pulse {
                            Some(pal.stops[4])
                        } else if manhattan < 0.38 * pulse {
                            Some(pal.stops[3])
                        } else if manhattan < 0.58 * pulse {
                            Some(pal.stops[2])
                        } else if manhattan < 0.72 * pulse {
                            Some(pal.stops[1])
                        } else {
                            None
                        }
                    }
                };

                if let Some(col) = px_opt {
                    strip.put_pixel(x, y_off + y, Rgba(col));
                    if let Some(em) = &mut em_strip {
                        em.put_pixel(x, y_off + y, Rgba(col));
                    }
                }
            }
        }
    }

    Ok(AnimatedStrip {
        slot_key: spec.slot.clone(),
        name: format!("anim{}", spec.slot),
        png: strip,
        frame_count: frames,
        frametime: spec.frametime,
        interpolate: spec.interpolate,
        emissive_png: em_strip,
    })
}

pub fn pack_and_paint(
    compiled: &mut CompiledWeapon,
    recipe: &WeaponRecipe,
) -> Result<PaintedAssets, PaintError> {
    let palettes = build_palette_map(&recipe.custom_palettes)?;
    let px_per_unit = 4.0f32;

    let mut atlas_dim = compiled.resolution.max(16);
    let (assignments, islands) = loop {
        if let Some(res) = try_pack_islands(compiled, atlas_dim, px_per_unit) {
            break res;
        }
        atlas_dim *= 2;
        if atlas_dim > 256 {
            return Err(PaintError::AtlasOverflow);
        }
    };
    compiled.resolution = atlas_dim;

    let scale = 16.0 / atlas_dim as f32;
    for (e_idx, dir, rect, flip_u) in assignments {
        let u0 = rect[0] as f32 * scale;
        let v0 = rect[1] as f32 * scale;
        let u1 = rect[2] as f32 * scale;
        let v1 = rect[3] as f32 * scale;
        if let Some(fuv) = compiled.elements[e_idx].faces.get_mut(&dir) {
            fuv.uv = if flip_u {
                [u1, v0, u0, v1]
            } else {
                [u0, v0, u1, v1]
            };
        }
    }

    // Assign proportional [0, 16] UVs for animated-slot elements
    for elem in &mut compiled.elements {
        let is_single_plane = elem.faces.len() == 1;
        let (dx, dy, dz) = (
            (elem.to[0] - elem.from[0]).abs(),
            (elem.to[1] - elem.from[1]).abs(),
            (elem.to[2] - elem.from[2]).abs(),
        );
        for (&dir, fuv) in &mut elem.faces {
            if fuv.texture != "#0" {
                if is_single_plane {
                    // Full [0..16] UV span on transparent aura planes so lateral flame/lightning margins never crop
                    fuv.uv = if dir == FaceDir::East {
                        [16.0, 0.0, 0.0, 16.0]
                    } else {
                        [0.0, 0.0, 16.0, 16.0]
                    };
                } else {
                    let (uw, uh) = match dir {
                        FaceDir::North | FaceDir::South => (dx.max(0.5), dy.max(0.5)),
                        FaceDir::East | FaceDir::West => (dz.max(0.5), dy.max(0.5)),
                        FaceDir::Up | FaceDir::Down => (dx.max(0.5), dz.max(0.5)),
                    };
                    let max_d = uw.max(uh).max(1.0);
                    let half_u = (uw / max_d) * 8.0;
                    let half_v = (uh / max_d) * 8.0;
                    fuv.uv = [8.0 - half_u, 8.0 - half_v, 8.0 + half_u, 8.0 + half_v];
                }
            }
        }
    }

    // Propagate identical packed face UVs onto all #2 pose stage elements
    let uv_lookup: BTreeMap<String, BTreeMap<FaceDir, crate::model::FaceUv>> = compiled
        .elements
        .iter()
        .map(|e| (e.uuid.clone(), e.faces.clone()))
        .collect();
    for stage in &mut compiled.stages {
        for elem in &mut stage.elements {
            if let Some(faces) = uv_lookup.get(&elem.uuid) {
                elem.faces = faces.clone();
            }
        }
    }

    let mut base_png = RgbaImage::from_pixel(atlas_dim, atlas_dim, Rgba([0, 0, 0, 0]));
    let mut emissive_png = RgbaImage::from_pixel(atlas_dim, atlas_dim, Rgba([0, 0, 0, 0]));
    let mut has_emissive = false;

    for island in &islands {
        paint_island(
            &mut base_png,
            &mut emissive_png,
            &mut has_emissive,
            island,
            &palettes,
        )?;
    }

    let mut anim_layers = Vec::with_capacity(recipe.anim_layers.len());
    let anim_dim = recipe.resolution.max(16);
    for anim_spec in &recipe.anim_layers {
        anim_layers.push(generate_anim_strip(anim_spec, anim_dim, &palettes)?);
    }

    Ok(PaintedAssets {
        base_png,
        emissive_png: if has_emissive {
            Some(emissive_png)
        } else {
            None
        },
        anim_layers,
    })
}

pub(crate) mod embedded {
    use super::*;
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(image: &RgbaImage, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&crate::export::png_data_url(image).map_err(serde::ser::Error::custom)?)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<RgbaImage, D::Error> {
        crate::import::decode_data_url_png(&String::deserialize(d)?)
            .map_err(serde::de::Error::custom)
    }
}
mod optional_image {
    use super::*;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    pub fn serialize<S: Serializer>(image: &Option<RgbaImage>, s: S) -> Result<S::Ok, S::Error> {
        image
            .as_ref()
            .map(crate::export::png_data_url)
            .transpose()
            .map_err(serde::ser::Error::custom)?
            .serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<RgbaImage>, D::Error> {
        Option::<String>::deserialize(d)?
            .as_deref()
            .map(crate::import::decode_data_url_png)
            .transpose()
            .map_err(serde::de::Error::custom)
    }
}
