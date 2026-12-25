//! Artist-defined tone ramps and world-space painting on an existing UV layout.
use super::*;
use crate::solver::{axis_unit_vec, element_world_quads};
use glam::{Quat, Vec3};
use std::collections::HashSet;

pub(super) fn define(s: &mut State, o: &Value) -> Result<()> {
    let colors: Vec<String> = field(o, "colors")?;
    if colors.is_empty() || colors.len() > 36 {
        return Err("ramp requires 1..36 keys (0-9,a-z)".into());
    }
    for c in &colors {
        crate::paint::parse_hex_rgba(c)?;
    }
    s.ramps.insert(string(o, "name")?.into(), colors);
    Ok(())
}
pub(super) fn palette(s: &State, o: &Value) -> Result<BTreeMap<char, String>> {
    let mut p = BTreeMap::new();
    if let Some(name) = o.get("ramp") {
        for (index, c) in s
            .ramps
            .get(name.as_str().ok_or("expected ramp name")?)
            .ok_or("unknown ramp")?
            .iter()
            .enumerate()
        {
            p.insert(
                char::from_digit(index as u32, 36).ok_or("invalid ramp index")?,
                c.clone(),
            );
        }
    }
    if o.get("palette").is_some() {
        p.extend(field::<BTreeMap<char, String>>(o, "palette")?);
    }
    Ok(p)
}

// Test for a nearby projecting solid in the part's own coordinate frame.
// Caps are tested in the same space as side faces. Detail planes cast no shadows.
struct Solid {
    index: usize,
    center: Vec3,
    half: Vec3,
    inverse: Quat,
}
impl Solid {
    fn new(index: usize, e: &ModelElement) -> Option<Self> {
        let half = (Vec3::from(e.to) - Vec3::from(e.from)) * 0.5;
        if half.min_element() <= 0. {
            return None;
        }
        let mut center = Vec3::from(e.from) + half;
        let mut inverse = Quat::IDENTITY;
        if let Some(rot) = &e.rotation {
            let origin = Vec3::from(rot.origin);
            let q = Quat::from_axis_angle(axis_unit_vec(rot.axis), rot.angle.to_radians());
            center = origin + q * (center - origin);
            inverse = q.conjugate();
        }
        Some(Self {
            index,
            half,
            center,
            inverse,
        })
    }
    fn near(&self, p: Vec3, normal: Vec3, radius: f32) -> bool {
        let local = self.inverse * (p - self.center);
        let n = self.inverse * normal;
        let delta = local.clamp(-self.half, self.half) - local;
        let projects = self.half.dot(n.abs()) - local.dot(n);
        projects > 0.015 && delta.length_squared() <= radius * radius
    }
}

struct Stamp {
    rows: Vec<Vec<char>>,
    colors: BTreeMap<char, [u8; 4]>,
    origin: [f32; 2],
    density: f32,
    axes: [usize; 2],
}
impl Stamp {
    fn parse(s: &State, o: &Value) -> Result<Self> {
        let rows: Vec<Vec<char>> = field::<Vec<String>>(o, "rows")?
            .into_iter()
            .map(|r| r.chars().collect())
            .collect();
        let density: f32 = field(o, "density")?;
        if density <= 0. || rows.is_empty() {
            return Err("stamp needs rows and a positive density".into());
        }
        let mut colors = BTreeMap::new();
        for (k, v) in palette(s, o)? {
            colors.insert(k, crate::paint::parse_hex_rgba(&v)?);
        }
        colors.insert('.', [0; 4]);
        for c in rows.iter().flatten() {
            if !matches!(c, ' ' | '+' | '-') && !colors.contains_key(c) {
                return Err(format!("unmapped {c}").into());
            }
        }
        if o.get("ramp").is_none() && rows.iter().flatten().any(|c| matches!(c, '+' | '-')) {
            return Err("relative strokes require a named ramp".into());
        }
        let axes = match o["plane"].as_str().unwrap_or("zy") {
            "zy" => [2, 1],
            "xy" => [0, 1],
            "xz" => [0, 2],
            _ => return Err("plane must be zy, xy or xz".into()),
        };
        Ok(Self {
            rows,
            colors,
            density,
            axes,
            origin: field(o, "origin")?,
        })
    }
    fn sample(&self, p: Vec3, old: [u8; 4], ramp: &[[u8; 4]]) -> Option<[u8; 4]> {
        let x = (p[self.axes[0]] - self.origin[0]) * self.density;
        let y = (self.origin[1] - p[self.axes[1]]) * self.density;
        if x < 0. || y < 0. {
            return None;
        }
        let key = self.rows.get(y as usize)?.get(x as usize)?;
        match key {
            ' ' => None,
            '+' | '-' => {
                let i = ramp.iter().position(|color| *color == old)?;
                Some(
                    ramp[if *key == '+' {
                        (i + 1).min(ramp.len() - 1)
                    } else {
                        i.saturating_sub(1)
                    }],
                )
            }
            _ => self.colors.get(key).copied(),
        }
    }
}
pub(super) fn paint(s: &mut State, o: &Value, stamp: bool) -> Result<Value> {
    let brush = if stamp {
        Some(Stamp::parse(s, o)?)
    } else {
        None
    };
    let mut ramp = vec![];
    if !stamp || o.get("ramp").is_some() {
        for color in s.ramps.get(string(o, "ramp")?).ok_or("unknown ramp")? {
            ramp.push(crate::paint::parse_hex_rgba(color)?);
        }
        if ramp.is_empty() {
            return Err("empty ramp".into());
        }
    }
    let light = if o.get("light").is_some() {
        Vec3::from(field::<[f32; 3]>(o, "light")?).normalize_or_zero()
    } else {
        Vec3::new(-0.35, 0.8, -0.48)
    };
    let tone = o["tone"].as_f64().unwrap_or((ramp.len() / 2) as f64) as f32;
    let strength = o["strength"].as_f64().unwrap_or(1.5) as f32;
    let contact = o["contact"].as_f64().unwrap_or(0.) as f32;
    let darken = o["darken"].as_f64().unwrap_or(1.) as f32;
    let occluders: Vec<_> = if contact > 0. {
        s.model
            .elements
            .iter()
            .enumerate()
            .filter_map(|(i, e)| Solid::new(i, e))
            .collect()
    } else {
        vec![]
    };
    let sides: Vec<FaceDir> = if o.get("sides").is_some() {
        field(o, "sides")?
    } else {
        FaceDir::ALL.to_vec()
    };
    let (w, h) = s.art.base_png.dimensions();
    let img = match o["map"].as_str().unwrap_or("base") {
        "base" => &mut s.art.base_png,
        "emissive" => s
            .art
            .emissive_png
            .get_or_insert_with(|| RgbaImage::new(w, h)),
        _ => return Err("unknown map".into()),
    };
    let mut touched = HashSet::new();
    let mut found = false;
    for (idx, e) in s
        .model
        .elements
        .iter()
        .enumerate()
        .filter(|(_, e)| selected(e, &o["select"]))
    {
        found = true;
        let mut quads = element_world_quads(e);
        // Prefer west on shared mirrored islands. Each texel gets just one sample.
        quads.sort_by_key(|(d, _)| *d != FaceDir::West);
        for (d, [a, b, _, c]) in quads {
            if !sides.contains(&d) {
                continue;
            }
            let f = &e.faces[&d];
            if f.texture != "#0"
                || !matches!(f.rotation, 0 | 90 | 180 | 270)
                || f.uv.iter().any(|v| !(0.0..=16.).contains(v))
            {
                return Err("use base atlas islands with valid UVs".into());
            }
            let [l, t, r, bottom] = f.uv;
            let [l, r] = [l, r].map(|v| v * w as f32 / 16.);
            let [t, bottom] = [t, bottom].map(|v| v * h as f32 / 16.);
            let n = (b - a).cross(c - a).normalize_or_zero();
            let lit = tone + strength * n.dot(light);
            for y in t.min(bottom).round() as u32..t.max(bottom).round() as u32 {
                for x in l.min(r).round() as u32..l.max(r).round() as u32 {
                    if touched.contains(&(x, y)) {
                        continue;
                    }
                    let old = img.get_pixel(x, y).0;
                    if !stamp && old[3] != 0 && o["overwrite"] != true {
                        continue;
                    }
                    let u = (x as f32 + 0.5 - l) / (r - l);
                    let v = (y as f32 + 0.5 - t) / (bottom - t);
                    let (u, v) = match f.rotation {
                        90 => (v, 1. - u),
                        180 => (1. - u, 1. - v),
                        270 => (1. - v, u),
                        _ => (u, v),
                    };
                    let p = a + (c - a) * u + (b - a) * v;
                    let color = if let Some(mask) = &brush {
                        let Some(col) = mask.sample(p, old, &ramp) else {
                            continue;
                        };
                        col
                    } else {
                        let shadow = occluders
                            .iter()
                            .any(|other| other.index != idx && other.near(p, n, contact));
                        let value = if shadow { lit - darken } else { lit };
                        ramp[(value.round() as usize).min(ramp.len() - 1)]
                    };
                    img.put_pixel(x, y, Rgba(color));
                    touched.insert((x, y));
                }
            }
        }
    }
    if !found {
        return Err("empty selection".into());
    }
    Ok(json!({"painted_texels":touched.len()}))
}
