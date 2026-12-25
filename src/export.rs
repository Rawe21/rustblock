use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use base64::Engine;
use image::{ImageFormat, RgbaImage};
use serde_json::{Value, json};
use thiserror::Error;
use uuid::Uuid;

use crate::model::{Axis, CompiledWeapon, ModelElement};
use crate::paint::PaintedAssets;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Image encode error: {0}")]
    Image(#[from] image::ImageError),
    #[error("JSON serialize error: {0}")]
    Json(#[from] serde_json::Error),
}

pub(crate) fn png_data_url(img: &RgbaImage) -> Result<String, ExportError> {
    let mut bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:image/png;base64,{b64}"))
}

fn axis_str(axis: Axis) -> &'static str {
    match axis {
        Axis::X => "x",
        Axis::Y => "y",
        Axis::Z => "z",
    }
}

pub fn export_bbmodel(
    compiled: &CompiledWeapon,
    painted: &PaintedAssets,
    out_path: &Path,
) -> Result<(), ExportError> {
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let (res, res_h) = painted.base_png.dimensions();
    let uv_scale = res as f32 / 16.0;
    let v_scale = res_h as f32 / 16.;

    // Build texture table: index 0 = base_png, followed by anim_layers
    let mut slot_to_tex_idx: BTreeMap<String, usize> = BTreeMap::new();
    let mut bb_textures: Vec<Value> = Vec::new();

    slot_to_tex_idx.insert("0".to_string(), 0);
    slot_to_tex_idx.insert("particle".to_string(), 0);
    bb_textures.push(json!({
        "name": format!("{}.png", compiled.id),
        "id": "0",
        "uuid": Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("tex0:{}", compiled.id).as_bytes()).to_string(),
        "width": painted.base_png.width(),
        "height": painted.base_png.height(),
        "uv_width": res,
        "uv_height": res_h,
        "particle": true,
        "source": png_data_url(&painted.base_png)?,
    }));

    for (i, strip) in painted.anim_layers.iter().enumerate() {
        let idx = i + 1;
        slot_to_tex_idx.insert(strip.slot_key.clone(), idx);
        bb_textures.push(json!({
            "name": format!("{}_anim{}.png", compiled.id, strip.slot_key),
            "id": strip.slot_key,
            "uuid": Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("tex{}:{}", strip.slot_key, compiled.id).as_bytes()).to_string(),
            "width": strip.png.width(),
            "height": strip.png.height(),
            "uv_width": res,
            "uv_height": res_h,
            "frame_time": strip.frametime,
            "frame_interpolate": strip.interpolate,
            "source": png_data_url(&strip.png)?,
        }));
    }

    let mut bb_elements: Vec<Value> = Vec::with_capacity(compiled.elements.len());
    for elem in &compiled.elements {
        let mut faces_obj = serde_json::Map::new();
        for (&dir, fuv) in &elem.faces {
            let slot = fuv.texture.trim_start_matches('#');
            let tex_idx = *slot_to_tex_idx.get(slot).unwrap_or(&0);
            let scaled_uv = [
                fuv.uv[0] * uv_scale,
                fuv.uv[1] * v_scale,
                fuv.uv[2] * uv_scale,
                fuv.uv[3] * v_scale,
            ];
            faces_obj.insert(
                dir.as_str().to_string(),
                json!({
                    "uv": scaled_uv,
                    "texture": tex_idx,
                    "rotation": fuv.rotation,
                }),
            );
        }

        let (origin, rot_vec) = if let Some(rot) = &elem.rotation {
            let rv = match rot.axis {
                Axis::X => [rot.angle, 0.0, 0.0],
                Axis::Y => [0.0, rot.angle, 0.0],
                Axis::Z => [0.0, 0.0, rot.angle],
            };
            (rot.origin, rv)
        } else {
            (
                [
                    (elem.from[0] + elem.to[0]) * 0.5,
                    (elem.from[1] + elem.to[1]) * 0.5,
                    (elem.from[2] + elem.to[2]) * 0.5,
                ],
                [0.0, 0.0, 0.0],
            )
        };

        bb_elements.push(json!({
            "name": elem.name,
            "type": "cube",
            "box_uv": false,
            "rescale": false,
            "locked": false,
            "from": elem.from,
            "to": elem.to,
            "origin": origin,
            "rotation": rot_vec,
            "faces": faces_obj,
            "uuid": elem.uuid,
            "visibility": true,
        }));
    }

    // Build Blockbench outliner tree
    let mut outliner: Vec<Value> = Vec::new();
    let mut placed_uuids = std::collections::BTreeSet::new();
    // Emit nested outliner nodes bottom-up, keeping each cube UUID exactly once.
    let mut nodes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for g in &compiled.groups {
        for e in compiled
            .elements
            .iter()
            .filter(|e| e.group.as_ref() == Some(&g.name))
        {
            if placed_uuids.insert(e.uuid.clone()) {
                nodes.entry(g.name.clone()).or_default().push(json!(e.uuid));
            }
        }
    }
    let mut pending: Vec<_> = compiled.groups.iter().collect();
    while !pending.is_empty() {
        let idx = pending.iter().position(|g| {
            !pending
                .iter()
                .any(|child| child.parent.as_ref() == Some(&g.name))
        });
        let g = pending.remove(idx.unwrap_or(0));
        let node = json!({"name":g.name,"origin":g.origin,"uuid":g.uuid,"export":true,"isOpen":false,"visibility":true,"autouv":0,"children":nodes.remove(&g.name).unwrap_or_default()});
        if let Some(parent) = &g.parent
            && pending.iter().any(|p| &p.name == parent)
        {
            nodes.entry(parent.clone()).or_default().push(node);
        } else {
            outliner.push(node);
        }
    }
    for elem in &compiled.elements {
        if !placed_uuids.contains(&elem.uuid) {
            outliner.push(Value::String(elem.uuid.clone()));
        }
    }

    let mut display_obj = serde_json::Map::new();
    for (slot, dt) in &compiled.display {
        display_obj.insert(
            slot.clone(),
            json!({
                "rotation": dt.rotation,
                "translation": dt.translation,
                "scale": dt.scale,
            }),
        );
    }

    // Build Blockbench animations array for #2 multi-stage poses so opening in Blockbench shows stage keyframes
    let mut bb_animations = Vec::new();
    if !compiled.stages.is_empty() {
        let mut animators_obj = serde_json::Map::new();
        for g in &compiled.groups {
            let mut keyframes = Vec::new();
            keyframes.push(json!({
                "channel": "position",
                "data_points": [{ "x": "0", "y": "0", "z": "0" }],
                "uuid": Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("kf:pos:0:{}:{}", compiled.id, g.name).as_bytes()).to_string(),
                "time": 0.0,
                "color": -1,
                "interpolation": "linear"
            }));
            keyframes.push(json!({
                "channel": "rotation",
                "data_points": [{ "x": "0", "y": "0", "z": "0" }],
                "uuid": Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("kf:rot:0:{}:{}", compiled.id, g.name).as_bytes()).to_string(),
                "time": 0.0,
                "color": -1,
                "interpolation": "linear"
            }));

            let base_member = compiled
                .elements
                .iter()
                .find(|e| e.group.as_deref() == Some(g.name.as_str()));

            for (s_idx, stage) in compiled.stages.iter().enumerate() {
                let t = (s_idx + 1) as f32;
                let (mut dx, mut dy, mut dz) = (0.0f32, 0.0f32, 0.0f32);
                let (mut rx, mut ry, mut rz) = (0.0f32, 0.0f32, 0.0f32);
                if let Some(bm) = base_member {
                    if let Some(sm) = stage.elements.iter().find(|e| e.uuid == bm.uuid) {
                        dx = sm.from[0] - bm.from[0];
                        dy = sm.from[1] - bm.from[1];
                        dz = sm.from[2] - bm.from[2];
                        let b_ang = bm.rotation.as_ref().map(|r| (r.axis, r.angle));
                        let s_ang = sm.rotation.as_ref().map(|r| (r.axis, r.angle));
                        if let Some((axis, sa)) = s_ang {
                            let ba = b_ang
                                .filter(|(ax, _)| *ax == axis)
                                .map(|(_, a)| a)
                                .unwrap_or(0.0);
                            let delta = sa - ba;
                            match axis {
                                Axis::X => rx = delta,
                                Axis::Y => ry = delta,
                                Axis::Z => rz = delta,
                            }
                        }
                    }
                }
                keyframes.push(json!({
                    "channel": "position",
                    "data_points": [{ "x": dx.to_string(), "y": dy.to_string(), "z": dz.to_string() }],
                    "uuid": Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("kf:pos:{}:{}:{}", stage.name, compiled.id, g.name).as_bytes()).to_string(),
                    "time": t,
                    "color": -1,
                    "interpolation": "linear"
                }));
                keyframes.push(json!({
                    "channel": "rotation",
                    "data_points": [{ "x": rx.to_string(), "y": ry.to_string(), "z": rz.to_string() }],
                    "uuid": Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("kf:rot:{}:{}:{}", stage.name, compiled.id, g.name).as_bytes()).to_string(),
                    "time": t,
                    "color": -1,
                    "interpolation": "linear"
                }));
            }

            animators_obj.insert(
                g.uuid.clone(),
                json!({
                    "name": g.name,
                    "type": "bone",
                    "keyframes": keyframes
                }),
            );
        }

        bb_animations.push(json!({
            "uuid": Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("anim:stages:{}", compiled.id).as_bytes()).to_string(),
            "name": format!("animation.{}.stages", compiled.id),
            "loop": "loop",
            "override": false,
            "length": (compiled.stages.len() + 1) as f32,
            "snapping": 20,
            "animators": animators_obj
        }));
    }

    let doc = json!({
        "meta": {
            "format_version": "4.10",
            "model_format": "java_block",
            "box_uv": false
        },
        "name": compiled.id,
        "model_identifier": compiled.id,
        "front_gui_light": compiled.gui_light == "front",
        "visible_box": [1, 1, 0],
        "resolution": {
            "width": res,
            "height": res_h
        },
        "elements": bb_elements,
        "outliner": outliner,
        "textures": bb_textures,
        "animations": bb_animations,
        "display": display_obj,
        "rustblock_meta": {
            "namespace": compiled.namespace,
            "emissive": painted.emissive_png.as_ref().map(png_data_url).transpose()?,
            "archetype": compiled.archetype,
            "grip_anchor": compiled.grip_anchor,
            "stages": compiled.stages.iter().map(|s| &s.name).collect::<Vec<_>>(),
        }
    });

    std::fs::write(out_path, serde_json::to_string_pretty(&doc)?)?;
    Ok(())
}

fn build_java_item_json(compiled: &CompiledWeapon, elements: &[ModelElement]) -> Value {
    let res = compiled.resolution.max(16);
    let mut elems_json: Vec<Value> = Vec::with_capacity(elements.len());
    for elem in elements {
        let mut faces_obj = serde_json::Map::new();
        for (&dir, fuv) in &elem.faces {
            let mut face_val = json!({
                "uv": fuv.uv,
                "texture": fuv.texture,
            });
            if fuv.rotation != 0 {
                face_val["rotation"] = json!(fuv.rotation);
            }
            faces_obj.insert(dir.as_str().to_string(), face_val);
        }

        let mut el = json!({
            "name": elem.name,
            "from": elem.from,
            "to": elem.to,
            "faces": faces_obj,
        });
        if let Some(rot) = &elem.rotation {
            if rot.angle.abs() > 1e-5 {
                el["rotation"] = json!({
                    "angle": rot.angle,
                    "axis": axis_str(rot.axis),
                    "origin": rot.origin,
                });
            }
        }
        elems_json.push(el);
    }

    let mut display_obj = serde_json::Map::new();
    for (slot, dt) in &compiled.display {
        display_obj.insert(
            slot.clone(),
            json!({
                "rotation": dt.rotation,
                "translation": dt.translation,
                "scale": dt.scale,
            }),
        );
    }

    json!({
        "credit": "Generated with rustblock",
        "texture_size": [res, res],
        "gui_light": compiled.gui_light,
        "textures": compiled.textures,
        "elements": elems_json,
        "display": display_obj,
    })
}

pub fn export_resource_pack(
    compiled: &CompiledWeapon,
    painted: &PaintedAssets,
    pack_root: &Path,
) -> Result<Vec<PathBuf>, ExportError> {
    let ns = &compiled.namespace;
    let id = &compiled.id;
    let models_dir = pack_root.join(format!("assets/{ns}/models/item"));
    let items_dir = pack_root.join(format!("assets/{ns}/items"));
    let tex_dir = pack_root.join(format!("assets/{ns}/textures/item"));
    std::fs::create_dir_all(&models_dir)?;
    std::fs::create_dir_all(&items_dir)?;
    std::fs::create_dir_all(&tex_dir)?;

    let mut written = Vec::new();

    // 1. Base Java Item JSON
    let base_model_path = models_dir.join(format!("{id}.json"));
    std::fs::write(
        &base_model_path,
        serde_json::to_string_pretty(&build_java_item_json(compiled, &compiled.elements))?,
    )?;
    written.push(base_model_path);

    // 2. #2 Morph/Charge stage Java Item JSONs
    for stage in &compiled.stages {
        let stage_path = models_dir.join(format!("{id}_{}.json", stage.name));
        std::fs::write(
            &stage_path,
            serde_json::to_string_pretty(&build_java_item_json(compiled, &stage.elements))?,
        )?;
        written.push(stage_path);
    }

    // 3. Minecraft 1.21.4+ client item definition (supports both static and #2 multi-stage switching)
    let item_def = if compiled.stages.is_empty() {
        json!({
            "model": {
                "type": "minecraft:model",
                "model": format!("{ns}:item/{id}")
            }
        })
    } else {
        let mut entries = Vec::new();
        for (idx, stage) in compiled.stages.iter().enumerate() {
            entries.push(json!({
                "threshold": (idx + 1) as f32,
                "model": {
                    "type": "minecraft:model",
                    "model": format!("{ns}:item/{id}_{}", stage.name)
                }
            }));
        }
        json!({
            "model": {
                "type": "minecraft:range_dispatch",
                "property": "minecraft:custom_model_data",
                "fallback": {
                    "type": "minecraft:model",
                    "model": format!("{ns}:item/{id}")
                },
                "entries": entries
            }
        })
    };
    let item_def_path = items_dir.join(format!("{id}.json"));
    std::fs::write(&item_def_path, serde_json::to_string_pretty(&item_def)?)?;
    written.push(item_def_path);

    // 4. Base texture + optional _e.png
    let base_png_path = tex_dir.join(format!("{id}.png"));
    painted.base_png.save(&base_png_path)?;
    written.push(base_png_path);

    let mut any_emissive = false;
    if let Some(em) = &painted.emissive_png {
        let em_path = tex_dir.join(format!("{id}_e.png"));
        em.save(&em_path)?;
        written.push(em_path);
        any_emissive = true;
    }

    // 5. Animated .mcmeta strips + emissive strips
    for strip in &painted.anim_layers {
        let anim_stem = format!("{id}_anim{}", strip.slot_key);
        let png_path = tex_dir.join(format!("{anim_stem}.png"));
        strip.png.save(&png_path)?;
        written.push(png_path);

        if strip.frame_count == 1 {
            continue;
        }
        let mcmeta = json!({
            "animation": {
                "frametime": strip.frametime,
                "interpolate": strip.interpolate,
            }
        });
        let mcmeta_path = tex_dir.join(format!("{anim_stem}.png.mcmeta"));
        std::fs::write(&mcmeta_path, serde_json::to_string_pretty(&mcmeta)?)?;
        written.push(mcmeta_path);

        if let Some(em_strip) = &strip.emissive_png {
            let em_png_path = tex_dir.join(format!("{anim_stem}_e.png"));
            em_strip.save(&em_png_path)?;
            written.push(em_png_path);

            let em_mcmeta_path = tex_dir.join(format!("{anim_stem}_e.png.mcmeta"));
            std::fs::write(&em_mcmeta_path, serde_json::to_string_pretty(&mcmeta)?)?;
            written.push(em_mcmeta_path);
            any_emissive = true;
        }
    }

    // 6. OptiFine / Iris / Continuity emissive.properties
    if any_emissive {
        let optifine_dir = pack_root.join("assets/minecraft/optifine");
        std::fs::create_dir_all(&optifine_dir)?;
        let prop_path = optifine_dir.join("emissive.properties");
        if !prop_path.exists() {
            std::fs::write(&prop_path, "suffix.emissive=_e\n")?;
        }
        written.push(prop_path);
    }

    Ok(written)
}
