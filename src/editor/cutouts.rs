//! Paired alpha-cutout planes, surface decals, and silhouette masking with optional anti-jag cleanup.
use super::*;
use crate::paint::clean_cutout_jaggies;

pub(super) fn cutout_pair(m: &mut CompiledWeapon, o: &Value) -> Result<Value> {
    let name = string(o, "name")?;
    let x: f32 = field(o, "x")?;
    let y_range: [f32; 2] = field(o, "y_range")?;
    let z_range: [f32; 2] = field(o, "z_range")?;
    if y_range[1] <= y_range[0] || z_range[1] <= z_range[0] {
        return Err("cutout_pair requires y_range[1] > y_range[0] and z_range[1] > z_range[0]".into());
    }
    let sep = o["separation"].as_f64().unwrap_or(0.05) as f32;
    if !(0.02..=2.0).contains(&sep) {
        return Err("separation must be within 0.02..=2.0".into());
    }
    let group_name = o["group"].as_str().map(str::to_owned);
    if let Some(g) = &group_name {
        group(m, g);
    }
    let angle = o["angle"].as_f64().unwrap_or(0.0) as f32;
    let axis = if o.get("axis").is_some() {
        field(o, "axis")?
    } else {
        Axis::X
    };
    if !is_legal_java_angle(angle) {
        return Err(format!("illegal Java rotation angle {angle}").into());
    }
    let tex = o["texture"].as_str().unwrap_or("#0").to_string();
    let pivot = if o.get("pivot").is_some() {
        field(o, "pivot")?
    } else {
        [
            x,
            (y_range[0] + y_range[1]) * 0.5,
            (z_range[0] + z_range[1]) * 0.5,
        ]
    };
    let rot = if angle.abs() > 1e-5 {
        Some(ElementRotation {
            axis,
            angle,
            origin: pivot,
        })
    } else {
        None
    };

    let half_sep = sep * 0.5;
    let x_west = x - half_sep;
    let x_east = x + half_sep;
    let pair_tag = Some(format!("cutout:{name}"));

    let mk_plane = |suffix: &str, px: f32, dir: FaceDir, uv: [f32; 4]| {
        let mut faces = BTreeMap::new();
        faces.insert(
            dir,
            FaceUv {
                uv,
                texture: tex.clone(),
                rotation: 0,
                mirror_group: Some("manual".into()),
            },
        );
        ModelElement {
            uuid: uuid(),
            name: format!("{name}_{suffix}"),
            group: group_name.clone(),
            from: [px, y_range[0], z_range[0]],
            to: [px, y_range[1], z_range[1]],
            rotation: rot.clone(),
            faces,
            role: if tex == "#0" {
                SurfaceRole::CutoutSilhouette {
                    material: "silver_steel".into(),
                    shape: crate::dsl::CutoutShapeKind::FullSheet,
                    emissive: false,
                }
            } else {
                SurfaceRole::AnimatedLayer {
                    slot: tex.trim_start_matches('#').to_string(),
                }
            },
            floating: o["floating"] == true,
            cage_pair_id: pair_tag.clone(),
            illegal_multi_axis: false,
        }
    };

    let west = mk_plane("west", x_west, FaceDir::West, [0.0, 0.0, 16.0, 16.0]);
    let east = mk_plane("east", x_east, FaceDir::East, [16.0, 0.0, 0.0, 16.0]);
    let uuids = [west.uuid.clone(), east.uuid.clone()];
    m.elements.push(west);
    m.elements.push(east);

    Ok(json!({
        "uuids": uuids,
        "west_x": x_west,
        "east_x": x_east
    }))
}

pub(super) fn attach_decal(m: &mut CompiledWeapon, o: &Value) -> Result<Value> {
    let name = string(o, "name")?;
    let host_x: f32 = field(o, "host_x")?;
    let side: FaceDir = field(o, "side")?;
    if !matches!(side, FaceDir::West | FaceDir::East) {
        return Err("attach_decal side must be 'west' or 'east'".into());
    }
    let y_range: [f32; 2] = field(o, "y_range")?;
    let z_range: [f32; 2] = field(o, "z_range")?;
    if y_range[1] <= y_range[0] || z_range[1] <= z_range[0] {
        return Err("attach_decal requires y_range[1] > y_range[0] and z_range[1] > z_range[0]".into());
    }
    let layer = o["layer"].as_u64().unwrap_or(1).max(1) as f32;
    let offset = layer * 0.025;
    let x_plane = match side {
        FaceDir::West => host_x - offset,
        FaceDir::East => host_x + offset,
        _ => host_x,
    };
    let group_name = o["group"].as_str().map(str::to_owned);
    if let Some(g) = &group_name {
        group(m, g);
    }
    let tex = o["texture"].as_str().unwrap_or("#0").to_string();
    let angle = o["angle"].as_f64().unwrap_or(0.0) as f32;
    if !is_legal_java_angle(angle) {
        return Err(format!("illegal Java rotation angle {angle}").into());
    }
    let mirror_x = o["mirror_x"] == true;
    let pair_tag = if mirror_x {
        Some(format!("decal:{name}"))
    } else {
        None
    };

    let make_decal = |ename: String, px: f32, dir: FaceDir, flip_u: bool| {
        let mut faces = BTreeMap::new();
        faces.insert(
            dir,
            FaceUv {
                uv: if flip_u {
                    [16.0, 0.0, 0.0, 16.0]
                } else {
                    [0.0, 0.0, 16.0, 16.0]
                },
                texture: tex.clone(),
                rotation: 0,
                mirror_group: Some("manual".into()),
            },
        );
        let rot = if angle.abs() > 1e-5 {
            Some(ElementRotation {
                axis: Axis::X,
                angle,
                origin: [
                    px,
                    (y_range[0] + y_range[1]) * 0.5,
                    (z_range[0] + z_range[1]) * 0.5,
                ],
            })
        } else {
            None
        };
        ModelElement {
            uuid: uuid(),
            name: ename,
            group: group_name.clone(),
            from: [px, y_range[0], z_range[0]],
            to: [px, y_range[1], z_range[1]],
            rotation: rot,
            faces,
            role: SurfaceRole::CutoutSilhouette {
                material: "royal_gold".into(),
                shape: crate::dsl::CutoutShapeKind::DecalFiligree,
                emissive: false,
            },
            floating: false,
            cage_pair_id: pair_tag.clone(),
            illegal_multi_axis: false,
        }
    };

    let first = make_decal(name.to_string(), x_plane, side, false);
    let mut uuids = vec![first.uuid.clone()];
    m.elements.push(first);

    if mirror_x {
        let opp_x = 16.0 - x_plane;
        let second = make_decal(format!("{name}_mirror"), opp_x, side.opposite(), true);
        uuids.push(second.uuid.clone());
        m.elements.push(second);
    }

    Ok(json!({"uuids": uuids, "x_plane": x_plane}))
}

pub(super) fn paint_mask(s: &mut State, o: &Value) -> Result<Value> {
    let side = if o.get("side").is_some() {
        field::<FaceDir>(o, "side")?
    } else {
        // Infer single-face side from first selected element
        let first = s
            .model
            .elements
            .iter()
            .find(|e| selected(e, &o["select"]))
            .ok_or("empty selection")?;
        if first.faces.len() == 1 {
            *first.faces.keys().next().unwrap()
        } else {
            FaceDir::West
        }
    };

    let mut paint_obj = o.clone();
    if let Some(map) = paint_obj.as_object_mut() {
        map.insert("side".into(), json!(side));
    }
    super::studio::paint_face(s, &paint_obj)?;

    let mut cleaned_islands = 0usize;
    if o["anti_jag"] == true {
        let (w, h) = s.art.base_png.dimensions();
        let is_em = o["map"].as_str() == Some("emissive");
        let im = if is_em {
            s.art
                .emissive_png
                .get_or_insert_with(|| RgbaImage::new(w, h))
        } else {
            &mut s.art.base_png
        };
        for e in s
            .model
            .elements
            .iter()
            .filter(|e| selected(e, &o["select"]))
        {
            if let Some(f) = e.faces.get(&side) {
                let [l, t, r, b] = f.uv;
                let x0 = (l.min(r) * w as f32 / 16.0).round() as u32;
                let y0 = (t.min(b) * h as f32 / 16.0).round() as u32;
                let x1 = (l.max(r) * w as f32 / 16.0).round() as u32;
                let y1 = (t.max(b) * h as f32 / 16.0).round() as u32;
                if x1 > x0 && y1 > y0 {
                    clean_cutout_jaggies(im, x0, y0, x1 - x0, y1 - y0);
                    cleaned_islands += 1;
                }
            }
        }
    }

    Ok(json!({"side": side, "anti_jag_applied": cleaned_islands}))
}
