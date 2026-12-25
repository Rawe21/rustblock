//! Native animated texture editing (frames, timelines, onion-skin, previews) and #2 multi-stage pose editing.
use super::*;
use crate::dsl::{AnimFxKind, AnimLayerSpec};
use crate::paint::{AnimatedStrip, build_palette_map, generate_anim_strip};
use image::imageops as io;

fn find_anim_mut<'a>(s: &'a mut State, slot: &str) -> Result<&'a mut AnimatedStrip> {
    s.art
        .anim_layers
        .iter_mut()
        .find(|a| a.slot_key == slot)
        .ok_or_else(|| format!("unknown anim_layer slot '{slot}'").into())
}

fn find_stage_mut<'a>(m: &'a mut CompiledWeapon, name: &str) -> Result<&'a mut StagePoseModel> {
    m.stages
        .iter_mut()
        .find(|st| st.name == name)
        .ok_or_else(|| format!("unknown stage '{name}'").into())
}

pub(super) fn run(s: &mut State, o: &Value, op: &str) -> Result<Value> {
    match op {
        "anim_layer" => {
            let slot = string(o, "slot")?.to_string();
            if slot == "0" || slot == "particle" || !safe(&slot) {
                return Err("anim_layer slot must be safe lowercase/digits and not '0' or 'particle'".into());
            }
            let frames = o["frames"].as_u64().unwrap_or(8).clamp(2, 64) as u32;
            let dim = o["size"]
                .as_u64()
                .unwrap_or(s.model.resolution.clamp(16, 128) as u64)
                .clamp(4, 256) as u32;
            let frametime = o["frametime"].as_u64().unwrap_or(2).max(1) as u32;
            let interpolate = o["interpolate"].as_bool().unwrap_or(false);
            let emissive = o["emissive"].as_bool().unwrap_or(false);

            let strip = if let Some(preset_val) = o.get("preset") {
                let kind: AnimFxKind = serde_json::from_value(preset_val.clone())
                    .map_err(|e| format!("preset: {e}"))?;
                let pal_name = o["palette"].as_str().unwrap_or("solar_magma").to_string();
                let palettes = build_palette_map(&[])?;
                let spec = AnimLayerSpec {
                    slot: slot.clone(),
                    kind,
                    palette: pal_name,
                    frames,
                    frametime,
                    interpolate,
                    emissive,
                };
                generate_anim_strip(&spec, dim, &palettes)?
            } else {
                AnimatedStrip {
                    slot_key: slot.clone(),
                    name: format!("anim{slot}"),
                    png: RgbaImage::new(dim, dim * frames),
                    frame_count: frames,
                    frametime,
                    interpolate,
                    emissive_png: if emissive {
                        Some(RgbaImage::new(dim, dim * frames))
                    } else {
                        None
                    },
                }
            };

            s.art.anim_layers.retain(|a| a.slot_key != slot);
            s.art.anim_layers.push(strip);
            s.bind()?;
            Ok(json!({"slot": slot, "frames": frames, "size": dim}))
        }

        "paint_frame" => {
            let slot = string(o, "slot")?.to_string();
            let frame: u32 = field(o, "frame")?;
            let rows: Vec<String> = field(o, "rows")?;
            let ox = o["x"].as_u64().unwrap_or(0) as u32;
            let oy = o["y"].as_u64().unwrap_or(0) as u32;
            let palette = super::materials::palette(s, o)?;
            let is_em = o["emissive"] == true || o["map"].as_str() == Some("emissive");

            let strip = find_anim_mut(s, &slot)?;
            if frame >= strip.frame_count {
                return Err(format!("frame {frame} out of range 0..{}", strip.frame_count).into());
            }
            let fw = strip.png.width();
            let fh = strip.png.height() / strip.frame_count.max(1);
            let y_base = frame * fh;

            for (j, row) in rows.iter().enumerate() {
                for (i, ch) in row.chars().enumerate() {
                    if ch == ' ' {
                        continue;
                    }
                    let px = ox + i as u32;
                    let py = oy + j as u32;
                    if px >= fw || py >= fh {
                        return Err(format!("pixel ({px},{py}) outside frame {fw}x{fh}").into());
                    }
                    let col = if ch == '.' {
                        [0; 4]
                    } else {
                        crate::paint::parse_hex_rgba(
                            palette.get(&ch).ok_or_else(|| format!("unmapped {ch}"))?,
                        )?
                    };
                    if is_em {
                        let em = strip
                            .emissive_png
                            .get_or_insert_with(|| RgbaImage::new(fw, strip.png.height()));
                        em.put_pixel(px, y_base + py, Rgba(col));
                    } else {
                        strip.png.put_pixel(px, y_base + py, Rgba(col));
                        if let Some(em) = &mut strip.emissive_png {
                            em.put_pixel(px, y_base + py, Rgba(col));
                        }
                    }
                }
            }
            Ok(Value::Null)
        }

        "duplicate_frame" => {
            let slot = string(o, "slot")?.to_string();
            let from: u32 = field(o, "from")?;
            let to: u32 = field(o, "to")?;
            let strip = find_anim_mut(s, &slot)?;
            if from >= strip.frame_count || to >= strip.frame_count {
                return Err("frame index out of range".into());
            }
            let fw = strip.png.width();
            let fh = strip.png.height() / strip.frame_count.max(1);
            let patch = io::crop_imm(&strip.png, 0, from * fh, fw, fh).to_image();
            io::replace(&mut strip.png, &patch, 0, (to * fh) as i64);
            if let Some(em) = &mut strip.emissive_png {
                let em_patch = io::crop_imm(em, 0, from * fh, fw, fh).to_image();
                io::replace(em, &em_patch, 0, (to * fh) as i64);
            }
            Ok(Value::Null)
        }

        "timeline" => {
            let slot = string(o, "slot")?.to_string();
            let strip = find_anim_mut(s, &slot)?;
            if let Some(ft) = o["frametime"].as_u64() {
                if ft == 0 {
                    return Err("frametime must be >= 1".into());
                }
                strip.frametime = ft as u32;
            }
            if let Some(interp) = o["interpolate"].as_bool() {
                strip.interpolate = interp;
            }
            Ok(json!({
                "slot": strip.slot_key,
                "frames": strip.frame_count,
                "frametime": strip.frametime,
                "interpolate": strip.interpolate
            }))
        }

        "onion_skin" => {
            let slot = string(o, "slot")?;
            let frame: u32 = field(o, "frame")?;
            let path = string(o, "path")?;
            let scale = o["scale"].as_u64().unwrap_or(8).clamp(1, 64) as u32;
            let strip = s
                .art
                .anim_layers
                .iter()
                .find(|a| a.slot_key == slot)
                .ok_or_else(|| format!("unknown anim_layer slot '{slot}'"))?;
            if frame >= strip.frame_count {
                return Err("frame index out of range".into());
            }
            let fw = strip.png.width();
            let fh = strip.png.height() / strip.frame_count.max(1);
            let prev_f = (frame + strip.frame_count - 1) % strip.frame_count;
            let next_f = (frame + 1) % strip.frame_count;
            let mut canvas = RgbaImage::from_pixel(fw, fh, Rgba([22, 26, 36, 255]));
            for y in 0..fh {
                for x in 0..fw {
                    let cur = strip.png.get_pixel(x, frame * fh + y).0;
                    if cur[3] > 0 {
                        canvas.put_pixel(x, y, Rgba(cur));
                        continue;
                    }
                    let prv = strip.png.get_pixel(x, prev_f * fh + y).0;
                    let nxt = strip.png.get_pixel(x, next_f * fh + y).0;
                    if prv[3] > 0 && nxt[3] > 0 {
                        canvas.put_pixel(x, y, Rgba([160, 110, 175, 255]));
                    } else if prv[3] > 0 {
                        canvas.put_pixel(x, y, Rgba([170, 68, 76, 255]));
                    } else if nxt[3] > 0 {
                        canvas.put_pixel(x, y, Rgba([68, 165, 195, 255]));
                    }
                }
            }
            let out = if scale > 1 {
                io::resize(&canvas, fw * scale, fh * scale, io::FilterType::Nearest)
            } else {
                canvas
            };
            out.save(path)?;
            Ok(json!(path))
        }

        "preview_animation" => {
            let path = string(o, "path")?;
            let size = o["size"].as_u64().unwrap_or(224).clamp(96, 1024) as u32;
            if path.to_ascii_lowercase().ends_with(".gif") {
                let bytes = raster::render_animated_gif(&s.model, &s.art, size.min(512));
                fs::write(path, bytes)?;
            } else {
                let img = raster::render_animation_and_stages_strip(&s.model, &s.art, size);
                img.save(path)?;
            }
            Ok(json!(path))
        }

        "stage_new" => {
            let name = string(o, "name")?;
            if !safe(name) || name == "idle" {
                return Err("stage name must be lowercase/digits/_/- and not 'idle'".into());
            }
            if s.model.stages.iter().any(|st| st.name == name) {
                return Err(format!("stage '{name}' already exists").into());
            }
            let source_elems = if let Some(from_st) = o["from_stage"].as_str() {
                s.model
                    .stages
                    .iter()
                    .find(|st| st.name == from_st)
                    .ok_or_else(|| format!("unknown from_stage '{from_st}'"))?
                    .elements
                    .clone()
            } else {
                s.model.elements.clone()
            };
            s.model.stages.push(StagePoseModel {
                name: name.to_string(),
                elements: source_elems,
            });
            Ok(json!({"stage": name, "stages": s.model.stages.len()}))
        }

        "stage_transform" => {
            let stage_name = string(o, "stage")?.to_string();
            let target = &o["select"];
            let by: [f32; 3] = if o.get("by").is_some() {
                field(o, "by")?
            } else {
                [0.0; 3]
            };
            let flare_deg = o["flare_deg"].as_f64().unwrap_or(0.0) as f32;
            let angle_opt = o["angle"].as_f64().map(|v| v as f32);
            let axis = if o.get("axis").is_some() {
                field(o, "axis")?
            } else {
                Axis::X
            };
            let pivot_opt: Option<[f32; 3]> = if o.get("pivot").is_some() {
                Some(field(o, "pivot")?)
            } else {
                None
            };

            let st = find_stage_mut(&mut s.model, &stage_name)?;
            let mut touched = 0usize;
            for e in st.elements.iter_mut().filter(|e| selected(e, target)) {
                touched += 1;
                translate(e, by);
                if flare_deg.abs() > 1e-5 {
                    let sign = if e.name.ends_with("_north") {
                        1.0
                    } else if e.name.ends_with("_south") {
                        -1.0
                    } else {
                        0.0
                    };
                    if sign != 0.0 {
                        let cur = e.rotation.as_ref().map(|r| r.angle).unwrap_or(0.0);
                        let combined = cur + sign * flare_deg;
                        let snapped = snap_legal_java_angle(combined).ok_or_else(|| {
                            format!(
                                "stage '{stage_name}' element '{}' flared angle {combined} is not a legal Java angle",
                                e.name
                            )
                        })?;
                        let origin = e.rotation.as_ref().map(|r| r.origin).unwrap_or_else(|| {
                            [
                                (e.from[0] + e.to[0]) * 0.5,
                                (e.from[1] + e.to[1]) * 0.5,
                                if sign > 0.0 { e.to[2] } else { e.from[2] },
                            ]
                        });
                        e.rotation = Some(ElementRotation {
                            axis: Axis::X,
                            angle: snapped,
                            origin,
                        });
                    }
                }
                if let Some(ang) = angle_opt {
                    let snapped = snap_legal_java_angle(ang)
                        .ok_or_else(|| format!("illegal Java stage angle {ang}"))?;
                    let origin = pivot_opt
                        .or_else(|| e.rotation.as_ref().map(|r| r.origin))
                        .unwrap_or([
                            (e.from[0] + e.to[0]) * 0.5,
                            (e.from[1] + e.to[1]) * 0.5,
                            (e.from[2] + e.to[2]) * 0.5,
                        ]);
                    e.rotation = Some(ElementRotation {
                        axis,
                        angle: snapped,
                        origin,
                    });
                }
            }
            if touched == 0 {
                return Err(format!("empty selection in stage '{stage_name}'").into());
            }
            Ok(json!({"stage": stage_name, "transformed": touched}))
        }

        "stage_visibility" => {
            let stage_name = string(o, "stage")?.to_string();
            let target = &o["select"];
            let visible: bool = field(o, "visible")?;
            let idle_matches: Vec<ModelElement> = s
                .model
                .elements
                .iter()
                .filter(|e| selected(e, target))
                .cloned()
                .collect();
            let st = find_stage_mut(&mut s.model, &stage_name)?;
            if !visible {
                let before = st.elements.len();
                st.elements.retain(|e| !selected(e, target));
                let hidden = before - st.elements.len();
                Ok(json!({"stage": stage_name, "hidden": hidden}))
            } else {
                let mut restored = 0usize;
                for m_el in idle_matches {
                    if !st.elements.iter().any(|e| e.uuid == m_el.uuid) {
                        st.elements.push(m_el);
                        restored += 1;
                    }
                }
                Ok(json!({"stage": stage_name, "restored": restored}))
            }
        }

        "preview_stage" => {
            let stage_name = string(o, "stage")?;
            let path = string(o, "path")?;
            let mut view: raster::View = serde_json::from_value(o.clone())?;
            if view.size == 0 {
                view.size = 256;
            }
            if stage_name == "all" {
                let total = 1 + s.model.stages.len();
                let mut sheet = RgbaImage::new(view.size * total as u32, view.size);
                let idle_pic = raster::preview(&s.model, &s.art, &view)?;
                io::replace(&mut sheet, &idle_pic, 0, 0);
                for (i, st) in s.model.stages.iter().enumerate() {
                    let mut posed = s.model.clone();
                    posed.elements = st.elements.clone();
                    let pic = raster::preview(&posed, &s.art, &view)?;
                    io::replace(&mut sheet, &pic, ((i + 1) as i64) * (view.size as i64), 0);
                }
                sheet.save(path)?;
                return Ok(json!(path));
            }
            let mut posed = s.model.clone();
            if stage_name != "idle" {
                let st = s
                    .model
                    .stages
                    .iter()
                    .find(|st| st.name == stage_name)
                    .ok_or_else(|| format!("unknown stage '{stage_name}'"))?;
                posed.elements = st.elements.clone();
            }
            raster::preview(&posed, &s.art, &view)?.save(path)?;
            Ok(json!(path))
        }

        _ => Err(format!("unknown animation/stage op '{op}'").into()),
    }
}
