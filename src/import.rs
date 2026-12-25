use std::collections::BTreeMap;
use std::path::Path;

use base64::Engine;
use image::{Rgba, RgbaImage};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

use crate::dsl::Archetype;
use crate::model::{
    Axis, CompiledWeapon, DisplayMap, DisplayTransform, ElementRotation, FaceDir, FaceUv,
    GroupNode, ModelElement, SurfaceRole,
};
use crate::paint::{AnimatedStrip, PaintedAssets};

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Image decode error: {0}")]
    Image(#[from] image::ImageError),
    #[error("Base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("Malformed model file: {0}")]
    Malformed(String),
}

fn parse_face_dir(s: &str) -> Option<FaceDir> {
    match s {
        "north" => Some(FaceDir::North),
        "east" => Some(FaceDir::East),
        "south" => Some(FaceDir::South),
        "west" => Some(FaceDir::West),
        "up" => Some(FaceDir::Up),
        "down" => Some(FaceDir::Down),
        _ => None,
    }
}

fn parse_vec3(v: &Value, default: [f32; 3]) -> [f32; 3] {
    if let Some(arr) = v.as_array() {
        if arr.len() >= 3 {
            return [
                arr[0].as_f64().unwrap_or(default[0] as f64) as f32,
                arr[1].as_f64().unwrap_or(default[1] as f64) as f32,
                arr[2].as_f64().unwrap_or(default[2] as f64) as f32,
            ];
        }
    }
    default
}

fn parse_vec4(v: &Value, default: [f32; 4]) -> [f32; 4] {
    if let Some(arr) = v.as_array() {
        if arr.len() >= 4 {
            return [
                arr[0].as_f64().unwrap_or(default[0] as f64) as f32,
                arr[1].as_f64().unwrap_or(default[1] as f64) as f32,
                arr[2].as_f64().unwrap_or(default[2] as f64) as f32,
                arr[3].as_f64().unwrap_or(default[3] as f64) as f32,
            ];
        }
    }
    default
}

fn parse_display_map(v: Option<&Value>) -> DisplayMap {
    let mut map = DisplayMap::new();
    if let Some(obj) = v.and_then(|x| x.as_object()) {
        for (slot, dv) in obj {
            map.insert(
                slot.clone(),
                DisplayTransform {
                    rotation: parse_vec3(&dv["rotation"], [0.0, 0.0, 0.0]),
                    translation: parse_vec3(&dv["translation"], [0.0, 0.0, 0.0]),
                    scale: parse_vec3(&dv["scale"], [1.0, 1.0, 1.0]),
                },
            );
        }
    }
    map
}

fn collect_outliner_groups(
    nodes: &[Value],
    parent: Option<String>,
    groups: &mut Vec<GroupNode>,
    elem_to_group: &mut BTreeMap<String, String>,
) {
    for node in nodes {
        if let Some(obj) = node.as_object() {
            let gname = obj
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("group")
                .to_string();
            let guuid = obj
                .get("uuid")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| Uuid::new_v4().to_string());
            let origin = obj
                .get("origin")
                .map(|v| parse_vec3(v, [8.0, 8.0, 8.0]))
                .unwrap_or([8.0, 8.0, 8.0]);
            groups.push(GroupNode {
                uuid: guuid,
                name: gname.clone(),
                origin,
                parent: parent.clone(),
            });
            if let Some(children) = obj.get("children").and_then(|c| c.as_array()) {
                for ch in children {
                    if let Some(eu) = ch.as_str() {
                        elem_to_group.insert(eu.to_string(), gname.clone());
                    }
                }
                collect_outliner_groups(children, Some(gname), groups, elem_to_group);
            }
        }
    }
}

pub(crate) fn decode_data_url_png(src: &str) -> Result<RgbaImage, ImportError> {
    let b64 = src
        .split_once("base64,")
        .map(|(_, b)| b)
        .ok_or_else(|| ImportError::Malformed("texture source missing base64,".to_string()))?;
    let raw = base64::engine::general_purpose::STANDARD.decode(b64.trim())?;
    let img = image::load_from_memory(&raw)?.to_rgba8();
    Ok(img)
}

pub fn import_bbmodel(path: &Path) -> Result<(CompiledWeapon, PaintedAssets), ImportError> {
    let text = std::fs::read_to_string(path)?;
    let doc: Value = serde_json::from_str(&text)?;

    let raw_name = doc["name"]
        .as_str()
        .or_else(|| path.file_stem().and_then(|s| s.to_str()))
        .unwrap_or("imported_model");
    let id: String = raw_name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();

    let res_w = doc["resolution"]["width"].as_u64().unwrap_or(16) as u32;
    let res_h = doc["resolution"]["height"].as_u64().unwrap_or(res_w as u64) as u32;
    let uv_scale_u = 16.0 / (res_w.max(1) as f32);
    let uv_scale_v = 16.0 / (res_h.max(1) as f32);

    // Parse embedded textures
    let mut base_png: Option<RgbaImage> = None;
    let mut anim_layers: Vec<AnimatedStrip> = Vec::new();
    let mut idx_to_slot: BTreeMap<usize, String> = BTreeMap::new();
    let mut uuid_to_slot: BTreeMap<String, String> = BTreeMap::new();

    if let Some(tex_arr) = doc["textures"].as_array() {
        for (i, tv) in tex_arr.iter().enumerate() {
            let img_opt = tv["source"]
                .as_str()
                .and_then(|s| decode_data_url_png(s).ok());
            let slot = if i == 0 {
                if let Some(img) = img_opt {
                    base_png = Some(img);
                }
                "0".to_string()
            } else if let Some(img) = img_opt {
                let raw_key = tv["id"]
                    .as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| i.to_string());
                let s_key = if raw_key == "0" {
                    i.to_string()
                } else {
                    raw_key
                };
                let frames = if tv.get("frame_time").is_some()
                    && img.width() > 0
                    && img.height() >= img.width()
                    && img.height() % img.width() == 0
                {
                    img.height() / img.width()
                } else {
                    1
                };
                anim_layers.push(AnimatedStrip {
                    slot_key: s_key.clone(),
                    name: format!("anim{s_key}"),
                    png: img,
                    frame_count: frames.max(1),
                    frametime: tv["frame_time"].as_u64().unwrap_or(1) as u32,
                    interpolate: tv["frame_interpolate"].as_bool().unwrap_or(false),
                    emissive_png: None,
                });
                s_key
            } else {
                "0".to_string()
            };

            idx_to_slot.insert(i, slot.clone());
            if let Some(u) = tv["uuid"].as_str() {
                uuid_to_slot.insert(u.to_string(), slot);
            }
        }
    }

    let base_img = base_png.unwrap_or_else(|| {
        RgbaImage::from_pixel(res_w.max(16), res_h.max(16), Rgba([160, 170, 190, 255]))
    });

    // Map outliner groups (including nested sub-groups) -> child element UUIDs
    let mut groups = Vec::new();
    let mut elem_to_group: BTreeMap<String, String> = BTreeMap::new();
    if let Some(out_arr) = doc["outliner"].as_array() {
        collect_outliner_groups(out_arr, None, &mut groups, &mut elem_to_group);
    }

    let mut elements = Vec::new();
    if let Some(el_arr) = doc["elements"].as_array() {
        for (idx, ev) in el_arr.iter().enumerate() {
            let uuid = ev["uuid"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("elem-{idx}"));
            let name = ev["name"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("cube_{idx}"));
            let from = parse_vec3(&ev["from"], [0.0, 0.0, 0.0]);
            let to = parse_vec3(&ev["to"], [1.0, 1.0, 1.0]);
            let origin = parse_vec3(
                &ev["origin"],
                [
                    (from[0] + to[0]) * 0.5,
                    (from[1] + to[1]) * 0.5,
                    (from[2] + to[2]) * 0.5,
                ],
            );
            let rot_v = parse_vec3(&ev["rotation"], [0.0, 0.0, 0.0]);
            let active_axes = (rot_v[0].abs() > 1e-5) as u8
                + (rot_v[1].abs() > 1e-5) as u8
                + (rot_v[2].abs() > 1e-5) as u8;
            let illegal_multi_axis = active_axes >= 2;
            let rotation = if rot_v[0].abs() > 1e-5 {
                Some(ElementRotation {
                    angle: rot_v[0],
                    axis: Axis::X,
                    origin,
                })
            } else if rot_v[1].abs() > 1e-5 {
                Some(ElementRotation {
                    angle: rot_v[1],
                    axis: Axis::Y,
                    origin,
                })
            } else if rot_v[2].abs() > 1e-5 {
                Some(ElementRotation {
                    angle: rot_v[2],
                    axis: Axis::Z,
                    origin,
                })
            } else {
                None
            };

            let mut faces = BTreeMap::new();
            if let Some(fobj) = ev["faces"].as_object() {
                for (fname, fv) in fobj {
                    if fv["texture"].is_null() {
                        continue;
                    }
                    let Some(dir) = parse_face_dir(fname) else {
                        continue;
                    };
                    let slot = if let Some(ti) = fv["texture"].as_u64() {
                        idx_to_slot
                            .get(&(ti as usize))
                            .cloned()
                            .unwrap_or_else(|| "0".to_string())
                    } else if let Some(ts) = fv["texture"].as_str() {
                        let clean = ts.trim_start_matches('#');
                        uuid_to_slot
                            .get(clean)
                            .cloned()
                            .unwrap_or_else(|| "0".to_string())
                    } else {
                        "0".to_string()
                    };

                    let raw_uv = parse_vec4(&fv["uv"], [0.0, 0.0, 16.0, 16.0]);
                    let norm_uv = [
                        raw_uv[0] * uv_scale_u,
                        raw_uv[1] * uv_scale_v,
                        raw_uv[2] * uv_scale_u,
                        raw_uv[3] * uv_scale_v,
                    ];
                    faces.insert(
                        dir,
                        FaceUv {
                            uv: norm_uv,
                            texture: format!("#{slot}"),
                            rotation: fv["rotation"].as_u64().unwrap_or(0) as u16,
                            mirror_group: None,
                        },
                    );
                }
            }

            let is_anim = faces.values().any(|f| f.texture != "#0");
            elements.push(ModelElement {
                group: elem_to_group.get(&uuid).cloned(),
                uuid,
                name,
                from,
                to,
                rotation,
                faces,
                role: if is_anim {
                    SurfaceRole::AnimatedLayer {
                        slot: "1".to_string(),
                    }
                } else {
                    SurfaceRole::SolidMetal {
                        material: "dark_forged_steel".to_string(),
                        sharp_edge: false,
                        bevel: true,
                        emissive: false,
                    }
                },
                floating: false,
                cage_pair_id: None,
                illegal_multi_axis,
            });
        }
    }

    let gui_light = if doc.get("front_gui_light").and_then(|v| v.as_bool()) == Some(false) {
        "side".to_string()
    } else {
        "front".to_string()
    };

    let mut textures = BTreeMap::new();
    textures.insert("0".to_string(), format!("imported:item/{id}"));
    textures.insert("particle".to_string(), format!("imported:item/{id}"));
    for strip in &anim_layers {
        textures.insert(
            strip.slot_key.clone(),
            format!("imported:item/{id}_anim{}", strip.slot_key),
        );
    }

    let weapon = CompiledWeapon {
        id,
        namespace: "imported".to_string(),
        archetype: serde_json::from_value(doc["rustblock_meta"]["archetype"].clone())
            .unwrap_or(Archetype::Sword),
        resolution: res_w.max(16),
        grip_anchor: parse_vec3(&doc["rustblock_meta"]["grip_anchor"], [8.0, 2.0, 8.0]),
        gui_light,
        groups,
        elements,
        stages: vec![],
        display: parse_display_map(doc.get("display")),
        textures,
    };

    let painted = PaintedAssets {
        base_png: base_img,
        emissive_png: doc["rustblock_meta"]["emissive"]
            .as_str()
            .map(decode_data_url_png)
            .transpose()?,
        anim_layers,
    };

    Ok((weapon, painted))
}

fn find_png_recursive(
    dir: &Path,
    target_filename: &str,
    max_depth: u32,
) -> Option<std::path::PathBuf> {
    if max_depth == 0 || !dir.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if p.file_name().and_then(|n| n.to_str()) == Some(target_filename) {
                return Some(p);
            }
        } else if p.is_dir() {
            if let Some(found) = find_png_recursive(&p, target_filename, max_depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn resolve_texture_file(
    tex_ref: &str,
    json_path: &Path,
    pack_root: Option<&Path>,
) -> Option<std::path::PathBuf> {
    if tex_ref.contains("..") || tex_ref.contains('\\') {
        return None;
    }
    let (ns, rel) = tex_ref.split_once(':').unwrap_or(("minecraft", tex_ref));
    let target_filename = format!("{}.png", rel.rsplit('/').next().unwrap_or(rel));

    if let Some(root) = pack_root {
        let candidate = root.join(format!("assets/{ns}/textures/{rel}.png"));
        if candidate.exists() {
            return Some(candidate);
        }
        if let Some(found) = find_png_recursive(
            &root.join(format!("assets/{ns}/textures")),
            &target_filename,
            5,
        ) {
            return Some(found);
        }
    }
    // Walk upward from json_path looking for an `assets/` root
    let mut cur = json_path.parent();
    while let Some(dir) = cur {
        if dir.file_name().and_then(|n| n.to_str()) == Some("assets") {
            let candidate = dir.join(format!("{ns}/textures/{rel}.png"));
            if candidate.exists() {
                return Some(candidate);
            }
            if let Some(found) =
                find_png_recursive(&dir.join(format!("{ns}/textures")), &target_filename, 5)
            {
                return Some(found);
            }
            if let Some(found) = find_png_recursive(dir, &target_filename, 5) {
                return Some(found);
            }
        }
        let sibling = dir.join(&target_filename);
        if sibling.exists() {
            return Some(sibling);
        }
        cur = dir.parent();
    }
    None
}

pub fn import_java_item_json(
    json_path: &Path,
    pack_root: Option<&Path>,
) -> Result<(CompiledWeapon, PaintedAssets), ImportError> {
    let text = std::fs::read_to_string(json_path)?;
    let doc: Value = serde_json::from_str(&text)?;

    let id = json_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("imported_item")
        .to_ascii_lowercase();
    let res = doc["texture_size"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|v| v.as_u64())
        .unwrap_or(64) as u32;

    let mut textures = BTreeMap::new();
    let mut base_png: Option<RgbaImage> = None;
    let mut emissive_png: Option<RgbaImage> = None;
    let mut anim_layers: Vec<AnimatedStrip> = Vec::new();

    if let Some(tobj) = doc["textures"].as_object() {
        for (k, tv) in tobj {
            let Some(tstr) = tv.as_str() else {
                continue;
            };
            textures.insert(k.clone(), tstr.to_string());
            if k == "particle" {
                continue;
            }
            if let Some(png_path) = resolve_texture_file(tstr, json_path, pack_root) {
                if let Ok(img) = image::open(&png_path) {
                    let rgba = img.to_rgba8();
                    let em_candidate = png_path.with_file_name(format!(
                        "{}_e.png",
                        png_path.file_stem().unwrap().to_string_lossy()
                    ));
                    let em_rgba = if em_candidate.exists() {
                        image::open(&em_candidate).ok().map(|i| i.to_rgba8())
                    } else {
                        None
                    };

                    let metadata = std::fs::read(png_path.with_extension("png.mcmeta"))
                        .ok()
                        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
                    let frames = if metadata.is_some() && rgba.height() % rgba.width() == 0 {
                        rgba.height() / rgba.width()
                    } else {
                        1
                    };
                    if base_png.is_none() && frames == 1 && (k == "0" || !tobj.contains_key("0")) {
                        base_png = Some(rgba);
                        emissive_png = em_rgba;
                        continue;
                    }
                    {
                        anim_layers.push(AnimatedStrip {
                            slot_key: if k == "0" {
                                "base_strip".into()
                            } else {
                                k.clone()
                            },
                            name: format!("anim{k}"),
                            png: rgba,
                            frame_count: frames,
                            frametime: metadata
                                .as_ref()
                                .and_then(|m| m["animation"]["frametime"].as_u64())
                                .unwrap_or(1) as u32,
                            interpolate: metadata
                                .as_ref()
                                .is_some_and(|m| m["animation"]["interpolate"] == true),
                            emissive_png: em_rgba,
                        });
                    }
                }
            }
        }
    }
    if !textures.contains_key("particle") {
        let fallback_particle = textures.values().next().cloned().unwrap_or_default();
        textures.insert("particle".to_string(), fallback_particle);
    }

    let first_tex_key = textures
        .keys()
        .find(|k| k.as_str() != "particle")
        .cloned()
        .unwrap_or_else(|| "0".to_string());

    if let Some(first) = textures.get(&first_tex_key).cloned() {
        textures.entry("0".into()).or_insert(first);
    }
    let base_strip = anim_layers.iter().any(|a| a.slot_key == "base_strip");
    if base_strip {
        textures.insert("base_strip".into(), textures["0"].clone());
    }
    let mut elements = Vec::new();
    if let Some(el_arr) = doc["elements"].as_array() {
        for (idx, ev) in el_arr.iter().enumerate() {
            let name = ev["name"]
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("elem_{idx}"));
            let from = parse_vec3(&ev["from"], [0.0, 0.0, 0.0]);
            let to = parse_vec3(&ev["to"], [1.0, 1.0, 1.0]);
            let rotation = ev.get("rotation").and_then(|rv| {
                let angle = rv["angle"].as_f64()? as f32;
                if angle.abs() <= 1e-5 {
                    return None;
                }
                let axis = match rv["axis"].as_str().unwrap_or("x") {
                    "y" => Axis::Y,
                    "z" => Axis::Z,
                    _ => Axis::X,
                };
                let origin = parse_vec3(&rv["origin"], [8.0, 8.0, 8.0]);
                Some(ElementRotation {
                    angle,
                    axis,
                    origin,
                })
            });

            let mut faces = BTreeMap::new();
            if let Some(fobj) = ev["faces"].as_object() {
                for (fname, fv) in fobj {
                    let Some(dir) = parse_face_dir(fname) else {
                        continue;
                    };
                    let raw_tex = fv["texture"].as_str().unwrap_or("#0");
                    let clean_key = raw_tex.trim_start_matches('#');
                    let mapped_tex = if base_strip && clean_key == "0" {
                        "#base_strip".into()
                    } else if clean_key == first_tex_key
                        && !anim_layers.iter().any(|a| a.slot_key == clean_key)
                    {
                        "#0".to_string()
                    } else {
                        format!("#{clean_key}")
                    };
                    faces.insert(
                        dir,
                        FaceUv {
                            uv: parse_vec4(&fv["uv"], [0.0, 0.0, 16.0, 16.0]),
                            texture: mapped_tex,
                            rotation: fv["rotation"].as_u64().unwrap_or(0) as u16,
                            mirror_group: None,
                        },
                    );
                }
            }

            let is_anim = faces.values().any(|f| f.texture != "#0");
            elements.push(ModelElement {
                uuid: format!("java-elem-{idx}"),
                name,
                group: None,
                from,
                to,
                rotation,
                faces,
                role: if is_anim {
                    SurfaceRole::AnimatedLayer {
                        slot: "1".to_string(),
                    }
                } else {
                    SurfaceRole::SolidMetal {
                        material: "dark_forged_steel".to_string(),
                        sharp_edge: false,
                        bevel: true,
                        emissive: false,
                    }
                },
                floating: false,
                cage_pair_id: None,
                illegal_multi_axis: false,
            });
        }
    }

    let gui_light = doc["gui_light"].as_str().unwrap_or("front").to_string();
    let weapon = CompiledWeapon {
        id,
        namespace: "imported".to_string(),
        archetype: Archetype::Sword,
        resolution: res,
        grip_anchor: [8.0, 2.0, 8.0],
        gui_light,
        groups: vec![],
        elements,
        stages: vec![],
        display: parse_display_map(doc.get("display")),
        textures,
    };

    let painted = PaintedAssets {
        base_png: base_png.unwrap_or_else(|| {
            RgbaImage::from_pixel(res.max(16), res.max(16), Rgba([150, 160, 180, 255]))
        }),
        emissive_png,
        anim_layers,
    };

    Ok((weapon, painted))
}
