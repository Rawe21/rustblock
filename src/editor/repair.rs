//! Geometry-aware Z-fighting repair, missing display transform filler, and non-blocking artistic review.
use super::*;
use crate::gates::{Severity, validate_weapon};
use crate::solver::element_world_quads;
use std::collections::BTreeSet;

fn element_volume(e: &ModelElement) -> f32 {
    let dx = (e.to[0] - e.from[0]).abs();
    let dy = (e.to[1] - e.from[1]).abs();
    let dz = (e.to[2] - e.from[2]).abs();
    (dx * dy * dz).max(dx * dy + dy * dz + dx * dz)
}

/// Geometry-aware Z-fighting repair: inspects exact coplanar_z_fight violations and nudges only the
/// smaller/secondary conflicting element along its thin axis (preserving pivots & [-16, 32] bounds).
pub(super) fn fix_zfight(s: &mut State, o: &Value) -> Result<Value> {
    let step = o["step"].as_f64().unwrap_or(0.015).clamp(0.011, 0.05) as f32;
    let mut actions = Vec::new();
    let mut fixed_count = 0usize;

    for _pass in 0..10 {
        let rep = validate_weapon(&s.model, Some(&s.art));
        let zf_pairs: Vec<(String, String)> = rep
            .violations
            .into_iter()
            .filter(|v| {
                v.gate == "coplanar_z_fight"
                    && v.severity == Severity::Error
                    && v.stage == "idle"
                    && v.targets.len() >= 2
            })
            .map(|v| (v.targets[0].clone(), v.targets[1].clone()))
            .collect();

        if zf_pairs.is_empty() {
            break;
        }

        let mut moved_this_pass = false;
        let mut touched_in_pass = BTreeSet::new();
        for (a_name, b_name) in zf_pairs {
            let Some(idx_a) = s.model.elements.iter().position(|e| e.name == a_name) else {
                continue;
            };
            let Some(idx_b) = s.model.elements.iter().position(|e| e.name == b_name) else {
                continue;
            };
            // Prefer adjusting the smaller/secondary element so the structural anchor stays put
            let target_idx = if element_volume(&s.model.elements[idx_b])
                <= element_volume(&s.model.elements[idx_a])
            {
                idx_b
            } else {
                idx_a
            };
            if touched_in_pass.contains(&target_idx) {
                continue;
            }
            touched_in_pass.insert(target_idx);

            let el = &mut s.model.elements[target_idx];
            let is_single_plane = el.faces.len() == 1;
            if is_single_plane {
                let dir = *el.faces.keys().next().unwrap();
                let (axis_i, sign) = match dir {
                    FaceDir::West => (0, -1.0),
                    FaceDir::East => (0, 1.0),
                    FaceDir::Down => (1, -1.0),
                    FaceDir::Up => (1, 1.0),
                    FaceDir::North => (2, -1.0),
                    FaceDir::South => (2, 1.0),
                };
                let delta = sign * step;
                if el.from[axis_i] + delta >= -16.0 && el.to[axis_i] + delta <= 32.0 {
                    el.from[axis_i] += delta;
                    el.to[axis_i] += delta;
                    if let Some(r) = &mut el.rotation {
                        r.origin[axis_i] += delta;
                    }
                    actions.push(json!({
                        "element": el.name,
                        "against": if target_idx == idx_b { a_name } else { b_name },
                        "action": "offset_plane",
                        "axis": axis_i,
                        "delta": delta
                    }));
                    fixed_count += 1;
                    moved_this_pass = true;
                }
            } else {
                // Inset along X by `step` on each side (or outset if very thin), preserving rotation pivot
                let dx = el.to[0] - el.from[0];
                let (d_from, d_to) = if dx > 0.25 {
                    (step, -step)
                } else {
                    (-step, step)
                };
                if el.from[0] + d_from >= -16.0 && el.to[0] + d_to <= 32.0 {
                    el.from[0] += d_from;
                    el.to[0] += d_to;
                    actions.push(json!({
                        "element": el.name,
                        "against": if target_idx == idx_b { a_name } else { b_name },
                        "action": if dx > 0.25 { "inset_x" } else { "outset_x" },
                        "step": step
                    }));
                    fixed_count += 1;
                    moved_this_pass = true;
                }
            }
        }
        if !moved_this_pass {
            break;
        }
    }

    let after = validate_weapon(&s.model, Some(&s.art));
    let remaining = after
        .violations
        .iter()
        .filter(|v| v.gate == "coplanar_z_fight" && v.severity == Severity::Error)
        .count();

    Ok(json!({
        "fixed_count": fixed_count,
        "remaining_zfight_errors": remaining,
        "actions": actions
    }))
}

pub(super) fn fill_missing_display(m: &mut CompiledWeapon) -> Result<Value> {
    if m.elements.is_empty() {
        return Err("empty model".into());
    }
    let auto = crate::solver::compute_auto_display(m.archetype, m.grip_anchor, &m.elements);
    let mut added = Vec::new();
    for (slot, dt) in auto {
        if !m.display.contains_key(&slot) {
            m.display.insert(slot.clone(), dt);
            added.push(slot);
        }
    }
    Ok(json!({"added_slots": added}))
}

/// Separate, advisory-only artistic review (never blocks export).
pub(super) fn artistic_review(s: &State) -> Result<Value> {
    let mut warnings = Vec::new();
    let (tw, th) = s.art.base_png.dimensions();
    let mut densities = Vec::new();

    for e in &s.model.elements {
        let dx = (e.to[0] - e.from[0]).abs();
        let dy = (e.to[1] - e.from[1]).abs();
        let dz = (e.to[2] - e.from[2]).abs();

        for (dir, fuv) in &e.faces {
            if fuv.texture != "#0" {
                continue;
            }
            if fuv.uv.iter().any(|c| !c.is_finite() || *c < 0.0 || *c > 16.0) {
                continue;
            }
            let x0 = ((fuv.uv[0].min(fuv.uv[2]) * tw as f32 / 16.0).round() as u32).min(tw);
            let y0 = ((fuv.uv[1].min(fuv.uv[3]) * th as f32 / 16.0).round() as u32).min(th);
            let x1 = ((fuv.uv[0].max(fuv.uv[2]) * tw as f32 / 16.0).round() as u32).min(tw);
            let y1 = ((fuv.uv[1].max(fuv.uv[3]) * th as f32 / 16.0).round() as u32).min(th);
            let iw = x1.saturating_sub(x0);
            let ih = y1.saturating_sub(y0);
            if iw == 0 || ih == 0 {
                continue;
            }

            let (gw, gh) = match dir {
                FaceDir::West | FaceDir::East => (dz, dy),
                FaceDir::North | FaceDir::South => (dx, dy),
                FaceDir::Up | FaceDir::Down => (dx, dz),
            };
            if gw * gh > 0.05 {
                densities.push(((iw * ih) as f32 / (gw * gh)).sqrt());
            }

            let mut opaque = 0u32;
            let mut unique_rgb = BTreeSet::<[u8; 3]>::new();
            let mut smooth_steps = 0u32;
            let mut total_pairs = 0u32;
            let mut isolated_noise = 0u32;

            for y in y0..y1 {
                for x in x0..x1 {
                    let p = s.art.base_png.get_pixel(x, y).0;
                    if p[3] == 0 {
                        continue;
                    }
                    opaque += 1;
                    unique_rgb.insert([p[0], p[1], p[2]]);
                    let mut same_neighbors = 0u8;
                    let mut opaque_neighbors = 0u8;
                    for (nx, ny) in [
                        (x.wrapping_sub(1), y),
                        (x + 1, y),
                        (x, y.wrapping_sub(1)),
                        (x, y + 1),
                    ] {
                        if nx >= x0 && nx < x1 && ny >= y0 && ny < y1 {
                            let np = s.art.base_png.get_pixel(nx, ny).0;
                            if np[3] > 0 {
                                opaque_neighbors += 1;
                                if np[0] == p[0] && np[1] == p[1] && np[2] == p[2] {
                                    same_neighbors += 1;
                                } else {
                                    let diff = (p[0] as i32 - np[0] as i32).abs()
                                        + (p[1] as i32 - np[1] as i32).abs()
                                        + (p[2] as i32 - np[2] as i32).abs();
                                    total_pairs += 1;
                                    if (1..=14).contains(&diff) {
                                        smooth_steps += 1;
                                    }
                                }
                            }
                        }
                    }
                    if opaque_neighbors >= 3 && same_neighbors == 0 {
                        isolated_noise += 1;
                    }
                }
            }

            if opaque >= 16 && unique_rgb.len() <= 1 {
                warnings.push(json!({
                    "kind": "flat_surface",
                    "target": format!("{}.{}", e.name, dir.as_str()),
                    "message": format!("Large face ({opaque}px) uses only 1 flat color; add plane value change or subtle wear.")
                }));
            }
            if opaque >= 24 && unique_rgb.len() > 14 && total_pairs > 0 && (smooth_steps as f32 / total_pairs as f32) > 0.55 {
                warnings.push(json!({
                    "kind": "smooth_gradient",
                    "target": format!("{}.{}", e.name, dir.as_str()),
                    "message": format!("Possible blurry RGB gradient ({} unique colors, {:.0}% tiny steps); prefer crisp pixel clusters.", unique_rgb.len(), 100.0 * smooth_steps as f32 / total_pairs as f32)
                }));
            }
            if opaque >= 20 && (isolated_noise as f32 / opaque as f32) > 0.45 && unique_rgb.len() >= 6 {
                warnings.push(json!({
                    "kind": "pixel_noise",
                    "target": format!("{}.{}", e.name, dir.as_str()),
                    "message": format!("High isolated pixel-noise ratio ({:.0}%); group shades into readable clusters.", 100.0 * isolated_noise as f32 / opaque as f32)
                }));
            }
        }
    }

    if densities.len() >= 2 {
        densities.sort_by(f32::total_cmp);
        let lo = densities[0].max(0.01);
        let hi = *densities.last().unwrap();
        if hi / lo > 2.5 {
            warnings.push(json!({
                "kind": "inconsistent_density",
                "target": s.model.id,
                "message": format!("Texel density varies {:.1}x across faces ({lo:.2}..{hi:.2} px/u); check scale harmony.", hi / lo)
            }));
        }
    }

    // Include studio geometry metrics if non-empty
    let geometry_review = if !s.model.elements.is_empty() {
        let mut planes = 0usize;
        for e in &s.model.elements {
            let v = glam::Vec3::from(e.to) - glam::Vec3::from(e.from);
            if v.min_element() == 0.0 {
                planes += 1;
            }
        }
        let _ = element_world_quads(&s.model.elements[0]);
        json!({
            "elements": s.model.elements.len(),
            "detail_planes": planes,
            "stages": s.model.stages.len(),
            "anim_layers": s.art.anim_layers.len()
        })
    } else {
        json!({})
    };

    Ok(json!({
        "advisory_only": true,
        "warning_count": warnings.len(),
        "warnings": warnings,
        "summary": geometry_review
    }))
}
