//! Non-destructive texture layers with visibility, opacity, per-layer painting, and compositing.
use super::*;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct TextureLayer {
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub map: String, // "base" | "emissive"
    #[serde(with = "crate::paint::embedded")]
    pub pixels: RgbaImage,
}

fn alpha_over(dst: &mut RgbaImage, src: &RgbaImage, opacity: f32) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 0.0 {
        return;
    }
    let w = dst.width().min(src.width());
    let h = dst.height().min(src.height());
    for y in 0..h {
        for x in 0..w {
            let sp = src.get_pixel(x, y).0;
            if sp[3] == 0 {
                continue;
            }
            let sa = (sp[3] as f32 / 255.0) * op;
            let dp = dst.get_pixel(x, y).0;
            let da = dp[3] as f32 / 255.0;
            let out_a = sa + da * (1.0 - sa);
            if out_a <= 1e-5 {
                continue;
            }
            let blend = |sc: u8, dc: u8| -> u8 {
                (((sc as f32 * sa) + (dc as f32 * da * (1.0 - sa))) / out_a)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            dst.put_pixel(
                x,
                y,
                Rgba([
                    blend(sp[0], dp[0]),
                    blend(sp[1], dp[1]),
                    blend(sp[2], dp[2]),
                    (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
                ]),
            );
        }
    }
}

pub(super) fn composite(s: &mut State) {
    if s.layers.is_empty() {
        return;
    }
    let (w, h) = s.art.base_png.dimensions();
    let has_base_layers = s.layers.iter().any(|l| l.map == "base");
    let has_em_layers = s.layers.iter().any(|l| l.map == "emissive");

    if has_base_layers {
        let mut out_base = RgbaImage::new(w, h);
        for layer in s.layers.iter().filter(|l| l.map == "base" && l.visible) {
            alpha_over(&mut out_base, &layer.pixels, layer.opacity);
        }
        s.art.base_png = out_base;
    }
    if has_em_layers {
        let mut out_em = RgbaImage::new(w, h);
        let mut any_em = false;
        for layer in s.layers.iter().filter(|l| l.map == "emissive" && l.visible) {
            alpha_over(&mut out_em, &layer.pixels, layer.opacity);
        }
        if out_em.pixels().any(|p| p[3] > 0) {
            any_em = true;
        }
        s.art.emissive_png = if any_em { Some(out_em) } else { None };
    }
}

pub(super) fn run(s: &mut State, o: &Value, op: &str) -> Result<Value> {
    match op {
        "layer_new" => {
            let name = string(o, "name")?.to_string();
            if s.layers.iter().any(|l| l.name == name) {
                return Err(format!("layer '{name}' already exists").into());
            }
            let map = o["map"].as_str().unwrap_or("base").to_string();
            if map != "base" && map != "emissive" {
                return Err("layer map must be 'base' or 'emissive'".into());
            }
            let (w, h) = s.art.base_png.dimensions();
            let pixels = if o["from_current"] == true {
                if map == "emissive" {
                    s.art
                        .emissive_png
                        .clone()
                        .unwrap_or_else(|| RgbaImage::new(w, h))
                } else {
                    s.art.base_png.clone()
                }
            } else {
                RgbaImage::new(w, h)
            };
            let opacity = o["opacity"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0) as f32;
            let visible = o["visible"].as_bool().unwrap_or(true);
            s.layers.push(TextureLayer {
                name: name.clone(),
                visible,
                opacity,
                map,
                pixels,
            });
            composite(s);
            Ok(json!({"layer": name, "count": s.layers.len()}))
        }
        "layer_list" => {
            let list: Vec<Value> = s
                .layers
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    json!({
                        "index": i,
                        "name": l.name,
                        "visible": l.visible,
                        "opacity": l.opacity,
                        "map": l.map,
                    })
                })
                .collect();
            Ok(json!(list))
        }
        "layer_set" => {
            let name = string(o, "name")?;
            let layer = s
                .layers
                .iter_mut()
                .find(|l| l.name == name)
                .ok_or_else(|| format!("unknown layer '{name}'"))?;
            if let Some(vis) = o["visible"].as_bool() {
                layer.visible = vis;
            }
            if let Some(op_val) = o["opacity"].as_f64() {
                layer.opacity = op_val.clamp(0.0, 1.0) as f32;
            }
            composite(s);
            Ok(Value::Null)
        }
        "layer_delete" => {
            let name = string(o, "name")?;
            let before = s.layers.len();
            s.layers.retain(|l| l.name != name);
            if s.layers.len() == before {
                return Err(format!("unknown layer '{name}'").into());
            }
            composite(s);
            Ok(Value::Null)
        }
        "layer_merge" => {
            if let Some(src_name) = o["name"].as_str() {
                let target_name = string(o, "target")?;
                if src_name == target_name {
                    return Err("cannot merge layer into itself".into());
                }
                let src_idx = s
                    .layers
                    .iter()
                    .position(|l| l.name == src_name)
                    .ok_or_else(|| format!("unknown layer '{src_name}'"))?;
                let src = s.layers.remove(src_idx);
                let dst = s
                    .layers
                    .iter_mut()
                    .find(|l| l.name == target_name)
                    .ok_or_else(|| format!("unknown target layer '{target_name}'"))?;
                if src.visible {
                    alpha_over(&mut dst.pixels, &src.pixels, src.opacity);
                }
                composite(s);
            } else {
                // Flatten all visible layers into base_png / emissive_png and clear stack
                composite(s);
                s.layers.clear();
            }
            Ok(Value::Null)
        }
        "layer_paint" => {
            let layer_name = string(o, "layer")?;
            let idx = s
                .layers
                .iter()
                .position(|l| l.name == layer_name)
                .ok_or_else(|| format!("unknown layer '{layer_name}'"))?;
            let palette = super::materials::palette(s, o)?;
            let rows: Vec<String> = field(o, "rows")?;
            let d: FaceDir = field(o, "side")?;
            let (w, h) = s.layers[idx].pixels.dimensions();

            let mut targets = Vec::new();
            for e in s
                .model
                .elements
                .iter()
                .filter(|e| selected(e, &o["select"]))
            {
                let f = e.faces.get(&d).ok_or("missing face")?;
                if f.texture != "#0" || f.rotation != 0 {
                    return Err("layer_paint needs unrotated base UVs".into());
                }
                targets.push((e.name.clone(), f.uv));
            }
            if targets.is_empty() {
                return Err("empty selection".into());
            }

            let im = &mut s.layers[idx].pixels;
            for (ename, [l, t, r, b]) in targets {
                let [l, r] = [l, r].map(|v| (v * w as f32 / 16.0).round() as u32);
                let [t, b] = [t, b].map(|v| (v * h as f32 / 16.0).round() as u32);
                let (a, n) = (l.abs_diff(r), t.abs_diff(b));
                if r.max(l) > w
                    || t.max(b) > h
                    || a == 0
                    || n == 0
                    || rows.len() != n as usize
                    || rows.iter().any(|row| row.chars().count() != a as usize)
                {
                    return Err(format!("{ename} {d:?} expects {a}x{n} in-bounds pixels").into());
                }
                for (j, row) in rows.iter().enumerate() {
                    for (i, k) in row.chars().enumerate() {
                        if k == ' ' {
                            continue;
                        }
                        let color = if k == '.' {
                            [0; 4]
                        } else {
                            crate::paint::parse_hex_rgba(
                                palette.get(&k).ok_or_else(|| format!("unmapped {k}"))?,
                            )?
                        };
                        im.put_pixel(
                            if r > l { l + i as u32 } else { l - 1 - i as u32 },
                            if b > t { t + j as u32 } else { t - 1 - j as u32 },
                            Rgba(color),
                        );
                    }
                }
            }
            composite(s);
            Ok(Value::Null)
        }
        _ => Err(format!("unknown layer op '{op}'").into()),
    }
}
