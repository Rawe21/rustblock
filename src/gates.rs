use std::collections::BTreeSet;

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::model::{CompiledWeapon, ModelElement, SurfaceRole, is_legal_java_angle};
use crate::paint::PaintedAssets;
use crate::solver::element_world_quads;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateViolation {
    pub gate: String,
    pub severity: Severity,
    pub stage: String,
    pub message: String,
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GateReport {
    pub passed: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub violations: Vec<GateViolation>,
}

fn poly_area_2d(poly: &[Vec2]) -> f32 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a.x * b.y - b.x * a.y;
    }
    0.5 * sum.abs()
}

pub fn clip_quads_overlap_area_2d(a: [[f32; 2]; 4], b: [[f32; 2]; 4]) -> f32 {
    let qa = [
        Vec2::from(a[0]),
        Vec2::from(a[1]),
        Vec2::from(a[2]),
        Vec2::from(a[3]),
    ];
    let qb = [
        Vec2::from(b[0]),
        Vec2::from(b[1]),
        Vec2::from(b[2]),
        Vec2::from(b[3]),
    ];
    let clipped = clip_polygon_against_convex_quad(&qa, &qb);
    poly_area_2d(&clipped)
}

fn clip_polygon_against_convex_quad(subject: &[Vec2], clip_quad: &[Vec2; 4]) -> Vec<Vec2> {
    // Ensure clip_quad winding sign is handled regardless of CW/CCW projection
    let mut signed = 0.0f32;
    for i in 0..4 {
        let a = clip_quad[i];
        let b = clip_quad[(i + 1) % 4];
        signed += a.x * b.y - b.x * a.y;
    }
    let sign = if signed >= 0.0 { 1.0 } else { -1.0 };

    let mut output = subject.to_vec();
    for i in 0..4 {
        if output.is_empty() {
            break;
        }
        let edge_a = clip_quad[i];
        let edge_b = clip_quad[(i + 1) % 4];
        let edge_dir = edge_b - edge_a;
        let inside = |p: Vec2| -> bool {
            let rel = p - edge_a;
            sign * (edge_dir.x * rel.y - edge_dir.y * rel.x) >= -1e-5
        };
        let intersect = |p1: Vec2, p2: Vec2| -> Vec2 {
            let d = p2 - p1;
            // Solve p1 + t*d = edge_a + u*edge_dir -> t*(d x edge_dir) = (edge_a - p1) x edge_dir
            let denom = d.x * edge_dir.y - d.y * edge_dir.x;
            if denom.abs() < 1e-7 {
                p1
            } else {
                let rel = edge_a - p1;
                let t = (rel.x * edge_dir.y - rel.y * edge_dir.x) / denom;
                p1 + d * t.clamp(0.0, 1.0)
            }
        };

        let input = output;
        output = Vec::with_capacity(input.len() + 2);
        for j in 0..input.len() {
            let cur = input[j];
            let prev = input[(j + input.len() - 1) % input.len()];
            let cur_in = inside(cur);
            let prev_in = inside(prev);
            if cur_in {
                if !prev_in {
                    output.push(intersect(prev, cur));
                }
                output.push(cur);
            } else if prev_in {
                output.push(intersect(prev, cur));
            }
        }
    }
    output
}

struct WorldQuadEntry {
    elem_idx: usize,
    elem_name: String,
    normal: Vec3,
    pts: [Vec3; 4],
}

fn check_coplanar_z_fight_stage(
    stage_name: &str,
    elements: &[ModelElement],
    violations: &mut Vec<GateViolation>,
) {
    let mut quads = Vec::new();
    for (idx, elem) in elements.iter().enumerate() {
        for (_, pts) in element_world_quads(elem) {
            let e1 = pts[1] - pts[0];
            let e2 = pts[3] - pts[0];
            let cross = e1.cross(e2);
            let len = cross.length();
            if len > 1e-5 {
                quads.push(WorldQuadEntry {
                    elem_idx: idx,
                    elem_name: elem.name.clone(),
                    normal: cross / len,
                    pts,
                });
            }
        }
    }

    let mut reported_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for i in 0..quads.len() {
        for j in (i + 1)..quads.len() {
            let a = &quads[i];
            let b = &quads[j];
            if a.elem_idx == b.elem_idx {
                continue;
            }
            let pair_key = (a.elem_idx.min(b.elem_idx), a.elem_idx.max(b.elem_idx));
            if reported_pairs.contains(&pair_key) {
                continue;
            }

            // Same-facing coplanar quads compete in the GPU depth buffer from the same camera side
            if a.normal.dot(b.normal) < 0.998 {
                continue;
            }
            let plane_dist = (b.pts[0] - a.pts[0]).dot(a.normal).abs();
            if plane_dist >= 0.01 {
                continue;
            }

            // Orthonormal 2D basis on the shared plane
            let ref_axis = if a.normal.x.abs() < 0.9 {
                Vec3::X
            } else {
                Vec3::Y
            };
            let u_axis = a.normal.cross(ref_axis).normalize();
            let v_axis = a.normal.cross(u_axis).normalize();
            let origin = a.pts[0];
            let proj = |p: Vec3| -> Vec2 {
                let d = p - origin;
                Vec2::new(d.dot(u_axis), d.dot(v_axis))
            };

            let qa = [
                proj(a.pts[0]),
                proj(a.pts[1]),
                proj(a.pts[2]),
                proj(a.pts[3]),
            ];
            let qb = [
                proj(b.pts[0]),
                proj(b.pts[1]),
                proj(b.pts[2]),
                proj(b.pts[3]),
            ];
            let clipped = clip_polygon_against_convex_quad(&qa, &qb);
            let area = poly_area_2d(&clipped);

            if area > 0.002 {
                reported_pairs.insert(pair_key);
                violations.push(GateViolation {
                    gate: "coplanar_z_fight".to_string(),
                    severity: Severity::Error,
                    stage: stage_name.to_string(),
                    message: format!(
                        "Coplanar Z-fighting between '{}' and '{}' (plane distance {:.4} < 0.01, overlap area {:.3} sq units)",
                        a.elem_name, b.elem_name, plane_dist, area
                    ),
                    targets: vec![a.elem_name.clone(), b.elem_name.clone()],
                });
            }
        }
    }
}

struct Obb3 {
    center: Vec3,
    axes: [Vec3; 3],
    half: Vec3,
}

fn element_obb(elem: &ModelElement) -> Obb3 {
    let min_v = Vec3::from(elem.from);
    let max_v = Vec3::from(elem.to);
    let local_center = (min_v + max_v) * 0.5;
    let half = ((max_v - min_v) * 0.5).max(Vec3::splat(0.0));
    if let Some(rot) = &elem.rotation {
        if rot.angle.abs() > 1e-5 {
            let origin = Vec3::from(rot.origin);
            let q = glam::Quat::from_axis_angle(
                crate::solver::axis_unit_vec(rot.axis),
                rot.angle.to_radians(),
            );
            return Obb3 {
                center: origin + q * (local_center - origin),
                axes: [q * Vec3::X, q * Vec3::Y, q * Vec3::Z],
                half,
            };
        }
    }
    Obb3 {
        center: local_center,
        axes: [Vec3::X, Vec3::Y, Vec3::Z],
        half,
    }
}

/// 15-axis 3D OBB Separating Axis Theorem minimum penetration depth (`0.0` if separated).
fn obb_penetration_depth(a: &Obb3, b: &Obb3) -> f32 {
    let mut min_overlap = f32::INFINITY;
    let mut test_axes = Vec::with_capacity(15);
    test_axes.extend_from_slice(&a.axes);
    test_axes.extend_from_slice(&b.axes);
    for ax in &a.axes {
        for bx in &b.axes {
            let c = ax.cross(*bx);
            if c.length_squared() > 1e-6 {
                test_axes.push(c.normalize());
            }
        }
    }
    let delta = b.center - a.center;
    for axis in test_axes {
        let ra = a.axes[0].dot(axis).abs() * a.half.x
            + a.axes[1].dot(axis).abs() * a.half.y
            + a.axes[2].dot(axis).abs() * a.half.z;
        let rb = b.axes[0].dot(axis).abs() * b.half.x
            + b.axes[1].dot(axis).abs() * b.half.y
            + b.axes[2].dot(axis).abs() * b.half.z;
        let dist = delta.dot(axis).abs();
        let overlap = (ra + rb) - dist;
        if overlap <= 0.0 {
            return 0.0;
        }
        min_overlap = min_overlap.min(overlap);
    }
    min_overlap
}

fn element_world_aabb(elem: &ModelElement) -> (Vec3, Vec3) {
    let mut min_p = Vec3::splat(f32::INFINITY);
    let mut max_p = Vec3::splat(f32::NEG_INFINITY);
    for (_, pts) in element_world_quads(elem) {
        for p in pts {
            min_p = min_p.min(p);
            max_p = max_p.max(p);
        }
    }
    if !min_p.is_finite() {
        min_p = Vec3::from(elem.from);
        max_p = Vec3::from(elem.to);
    }
    (min_p, max_p)
}

fn check_connectivity_stage(
    stage_name: &str,
    elements: &[ModelElement],
    violations: &mut Vec<GateViolation>,
) {
    let candidates: Vec<(usize, &ModelElement, (Vec3, Vec3))> = elements
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.floating && !matches!(e.role, SurfaceRole::AnimatedLayer { .. }))
        .map(|(i, e)| (i, e, element_world_aabb(e)))
        .collect();

    if candidates.len() < 2 {
        return;
    }

    let n = candidates.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], x: usize) -> usize {
        if parent[x] == x {
            x
        } else {
            let r = find(parent, parent[x]);
            parent[x] = r;
            r
        }
    }

    let tol = 0.35f32;
    for i in 0..n {
        for j in (i + 1)..n {
            let (min_a, max_a) = candidates[i].2;
            let (min_b, max_b) = candidates[j].2;
            let touch_x = min_a.x <= max_b.x + tol && max_a.x >= min_b.x - tol;
            let touch_y = min_a.y <= max_b.y + tol && max_a.y >= min_b.y - tol;
            let touch_z = min_a.z <= max_b.z + tol && max_a.z >= min_b.z - tol;
            if touch_x && touch_y && touch_z {
                let ri = find(&mut parent, i);
                let rj = find(&mut parent, j);
                parent[ri] = rj;
            }
        }
    }

    let mut comp_counts = std::collections::BTreeMap::<usize, Vec<String>>::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        comp_counts
            .entry(r)
            .or_default()
            .push(candidates[i].1.name.clone());
    }
    if comp_counts.len() > 1 {
        let mut groups: Vec<Vec<String>> = comp_counts.into_values().collect();
        groups.sort_by(|a, b| b.len().cmp(&a.len()));
        for detached in groups.into_iter().skip(1) {
            violations.push(GateViolation {
                gate: "clipping_and_floating".to_string(),
                severity: Severity::Warning,
                stage: stage_name.to_string(),
                message: format!(
                    "Detached non-floating component {:?} does not touch the main weapon body",
                    detached
                ),
                targets: detached,
            });
        }
    }

    // 15-axis OBB SAT deep-interpenetration check across distinct groups (exempting cutouts, OpenworkCage frames, and brief socket joints)
    let solids: Vec<(&ModelElement, Obb3)> = elements
        .iter()
        .filter(|e| {
            e.faces.len() > 1
                && !matches!(
                    e.role,
                    SurfaceRole::AnimatedLayer { .. } | SurfaceRole::OpenworkCage { .. }
                )
        })
        .map(|e| (e, element_obb(e)))
        .collect();
    for i in 0..solids.len() {
        for j in (i + 1)..solids.len() {
            let (ea, oa) = &solids[i];
            let (eb, ob) = &solids[j];
            if ea.group.is_some() && ea.group == eb.group {
                continue;
            }
            if ea.cage_pair_id.is_some() && ea.cage_pair_id == eb.cage_pair_id {
                continue;
            }
            // Intentional hilt/collar ring wrap around a shaft/grip is standard joinery when X-strata are distinct
            let is_collar_or_grip_join = ea.name.ends_with("_collar")
                || eb.name.ends_with("_collar")
                || matches!(ea.role, SurfaceRole::GripWrap { .. })
                || matches!(eb.role, SurfaceRole::GripWrap { .. });
            if is_collar_or_grip_join {
                continue;
            }
            let depth = obb_penetration_depth(oa, ob);
            if depth <= 0.0 {
                continue;
            }
            let (min_a, max_a) = element_world_aabb(ea);
            let (min_b, max_b) = element_world_aabb(eb);
            let ov_y = (max_a.y.min(max_b.y) - min_a.y.max(min_b.y)).max(0.0);
            let ov_z = (max_a.z.min(max_b.z) - min_a.z.max(min_b.z)).max(0.0);
            let min_h = (max_a.y - min_a.y).min(max_b.y - min_b.y).max(0.01);
            let min_d = (max_a.z - min_a.z).min(max_b.z - min_b.z).max(0.01);
            // Flag either thick 3D body collision (> 1.65u across all 15 SAT axes) or > 80% Y+Z body engulfment (beyond normal ~1u socket joints)
            if depth > 1.65 || (depth > 0.85 && ov_y / min_h > 0.80 && ov_z / min_d > 0.80) {
                violations.push(GateViolation {
                    gate: "clipping_and_floating".to_string(),
                    severity: Severity::Warning,
                    stage: stage_name.to_string(),
                    message: format!(
                        "Deep 3D OBB interpenetration ({depth:.2} units) between '{}' and '{}'",
                        ea.name, eb.name
                    ),
                    targets: vec![ea.name.clone(), eb.name.clone()],
                });
            }
        }
    }
}

fn check_java_format(compiled: &CompiledWeapon, violations: &mut Vec<GateViolation>) {
    if !matches!(compiled.gui_light.as_str(), "front" | "side") {
        violations.push(GateViolation {
            gate: "java_item_format".to_string(),
            severity: Severity::Error,
            stage: "idle".to_string(),
            message: "gui_light must be front or side".to_string(),
            targets: vec![],
        });
    }
    if !compiled.textures.contains_key("particle") {
        violations.push(GateViolation {
            gate: "java_item_format".to_string(),
            severity: Severity::Error,
            stage: "idle".to_string(),
            message: "textures map is missing required 'particle' key".to_string(),
            targets: vec![],
        });
    }
    for (slot, priority) in [
        ("gui", "[HIGH]"),
        ("firstperson_righthand", "[HIGH]"),
        ("thirdperson_righthand", "[HIGH]"),
        ("thirdperson_lefthand", "[warn]"),
        ("firstperson_lefthand", "[warn]"),
        ("ground", "[warn]"),
        ("fixed", "[warn]"),
    ] {
        if !compiled.display.contains_key(slot) {
            violations.push(GateViolation {
                gate: "java_item_format".into(),
                severity: Severity::Warning,
                stage: "idle".into(),
                message: format!("{priority} Missing display transform slot '{slot}'"),
                targets: vec![],
            });
        }
    }
    for (slot, dt) in &compiled.display {
        if dt
            .translation
            .iter()
            .any(|v| !v.is_finite() || v.abs() > 80.)
            || dt.scale.iter().any(|v| !v.is_finite() || v.abs() > 4.)
            || dt.rotation.iter().any(|v| !v.is_finite())
        {
            violations.push(GateViolation {
                gate: "java_item_format".into(),
                severity: Severity::Error,
                stage: "idle".into(),
                message: format!("display transform out of range: {slot}"),
                targets: vec![],
            });
        }
    }
    let mut all_stages: Vec<(&str, &[ModelElement])> = vec![("idle", &compiled.elements)];
    for s in &compiled.stages {
        all_stages.push((s.name.as_str(), &s.elements));
    }

    for (sname, elems) in all_stages {
        for elem in elems {
            for f in elem.faces.values() {
                if !compiled
                    .textures
                    .contains_key(f.texture.trim_start_matches('#'))
                {
                    violations.push(GateViolation {
                        gate: "java_item_format".into(),
                        severity: Severity::Error,
                        stage: sname.into(),
                        message: format!("missing texture {}", f.texture),
                        targets: vec![elem.name.clone()],
                    });
                }
            }
            if elem.illegal_multi_axis {
                violations.push(GateViolation {
                    gate: "java_item_format".to_string(),
                    severity: Severity::Error,
                    stage: sname.to_string(),
                    message: format!(
                        "Element '{}' rotates on multiple axes simultaneously (Java item JSON allows single-axis only)",
                        elem.name
                    ),
                    targets: vec![elem.name.clone()],
                });
            }
            for axis in 0..3 {
                if !elem.from[axis].is_finite() || !elem.to[axis].is_finite() {
                    violations.push(GateViolation {
                        gate: "java_item_format".to_string(),
                        severity: Severity::Error,
                        stage: sname.to_string(),
                        message: format!(
                            "Element '{}' has non-finite NaN/inf coordinates",
                            elem.name
                        ),
                        targets: vec![elem.name.clone()],
                    });
                    continue;
                }
                if elem.from[axis] > elem.to[axis] + 1e-5 {
                    violations.push(GateViolation {
                        gate: "java_item_format".to_string(),
                        severity: Severity::Error,
                        stage: sname.to_string(),
                        message: format!(
                            "Element '{}' has inverted from/to on axis {axis}: {:?}..{:?}",
                            elem.name, elem.from, elem.to
                        ),
                        targets: vec![elem.name.clone()],
                    });
                }
                if elem.from[axis] < -16.0 - 1e-4 || elem.to[axis] > 32.0 + 1e-4 {
                    violations.push(GateViolation {
                        gate: "java_item_format".to_string(),
                        severity: Severity::Error,
                        stage: sname.to_string(),
                        message: format!(
                            "Element '{}' exceeds Java [-16, 32] coordinate limit: {:?}..{:?}",
                            elem.name, elem.from, elem.to
                        ),
                        targets: vec![elem.name.clone()],
                    });
                }
            }
            if let Some(rot) = &elem.rotation {
                if !rot.angle.is_finite()
                    || rot.origin.iter().any(|v| !v.is_finite())
                    || !is_legal_java_angle(rot.angle)
                {
                    violations.push(GateViolation {
                        gate: "java_item_format".to_string(),
                        severity: Severity::Error,
                        stage: sname.to_string(),
                        message: format!(
                            "Element '{}' has illegal Java rotation angle {} (must be in -45, -22.5, 0, 22.5, 45)",
                            elem.name, rot.angle
                        ),
                        targets: vec![elem.name.clone()],
                    });
                }
            }
        }
    }
}

fn check_uv_and_antislop(
    compiled: &CompiledWeapon,
    painted: Option<&PaintedAssets>,
    violations: &mut Vec<GateViolation>,
) {
    let mut static_uv_rects: Vec<(String, [f32; 4], Option<String>)> = Vec::new();

    for elem in &compiled.elements {
        let dx = (elem.to[0] - elem.from[0]).abs();
        let dy = (elem.to[1] - elem.from[1]).abs();
        let dz = (elem.to[2] - elem.from[2]).abs();

        for (dir, fuv) in &elem.faces {
            if !matches!(fuv.rotation, 0 | 90 | 180 | 270)
                || fuv
                    .uv
                    .iter()
                    .any(|&c| !c.is_finite() || c < -1e-4 || c > 16.0 + 1e-4)
            {
                violations.push(GateViolation {
                    gate: "uv_and_antislop".to_string(),
                    severity: Severity::Error,
                    stage: "idle".to_string(),
                    message: format!(
                        "Element '{}' face '{}' UV {:?} outside [0,16] or invalid quarter-turn rotation",
                        elem.name,
                        dir.as_str(),
                        fuv.uv
                    ),
                    targets: vec![elem.name.clone()],
                });
                continue;
            }

            if fuv.texture == "#0" {
                let u_min = fuv.uv[0].min(fuv.uv[2]);
                let v_min = fuv.uv[1].min(fuv.uv[3]);
                let u_max = fuv.uv[0].max(fuv.uv[2]);
                let v_max = fuv.uv[1].max(fuv.uv[3]);
                let uv_w = (u_max - u_min)
                    * painted.map_or(1., |p| {
                        p.base_png.width() as f32 / p.base_png.height().max(1) as f32
                    });
                let uv_h = v_max - v_min;

                // Texel stretch check on faces >= 1.0 unit on both dimensions (for rustblock-generated models where mirror_group or groups exist)
                let (gw, gh) = match dir {
                    crate::model::FaceDir::North | crate::model::FaceDir::South => (dx, dy),
                    crate::model::FaceDir::East | crate::model::FaceDir::West => (dz, dy),
                    crate::model::FaceDir::Up | crate::model::FaceDir::Down => (dx, dz),
                };
                if gw >= 1.0 && gh >= 1.0 && uv_w > 1e-4 && uv_h > 1e-4 {
                    let geom_aspect = gw / gh;
                    let uv_aspect = if fuv.rotation % 180 == 90 {
                        uv_h / uv_w
                    } else {
                        uv_w / uv_h
                    };
                    let rel_err = ((uv_aspect - geom_aspect) / geom_aspect).abs();
                    if rel_err > 0.15 {
                        violations.push(GateViolation {
                            gate: "uv_and_antislop".to_string(),
                            severity: if compiled.namespace=="imported" || fuv.mirror_group.as_deref()==Some("manual"){Severity::Warning}else{Severity::Error},
                            stage: "idle".to_string(),
                            message: format!(
                                "UV texel stretch on '{}' face '{}': UV aspect {:.2} vs geometry aspect {:.2} ({:.0}% distortion)",
                                elem.name,
                                dir.as_str(),
                                uv_aspect,
                                geom_aspect,
                                rel_err * 100.0
                            ),
                            targets: vec![elem.name.clone()],
                        });
                    }
                }

                // Non-mirrored UV overlap check for native builds
                if compiled.namespace != "imported"
                    && fuv.mirror_group.as_deref() != Some("manual")
                    && uv_w > 1e-4
                    && uv_h > 1e-4
                {
                    let mtag = fuv.mirror_group.as_ref().map(|g| {
                        if elem.faces.len() == 1
                            && (*dir == crate::model::FaceDir::East
                                || *dir == crate::model::FaceDir::West)
                        {
                            format!("{g}:planar_ew")
                        } else {
                            format!("{g}:{}", dir.as_str())
                        }
                    });
                    let cur_label = format!("{}.{}", elem.name, dir.as_str());
                    for (prev_label, prect, pmtag) in &static_uv_rects {
                        if mtag.is_some() && &mtag == pmtag {
                            continue;
                        }
                        let overlap_u = u_max.min(prect[2]) - u_min.max(prect[0]);
                        let overlap_v = v_max.min(prect[3]) - v_min.max(prect[1]);
                        if overlap_u > 1e-3 && overlap_v > 1e-3 {
                            violations.push(GateViolation {
                                gate: "uv_and_antislop".to_string(),
                                severity: Severity::Error,
                                stage: "idle".to_string(),
                                message: format!(
                                    "Non-mirrored UV overlap between '{}' and '{}'",
                                    cur_label, prev_label
                                ),
                                targets: vec![elem.name.clone()],
                            });
                            break;
                        }
                    }
                    static_uv_rects.push((cur_label, [u_min, v_min, u_max, v_max], mtag));
                }
            }
        }
    }

    let Some(assets) = painted else {
        return;
    };

    for strip in &assets.anim_layers {
        let w = strip.png.width();
        let h = strip.png.height();
        if w == 0
            || h == 0
            || strip.frame_count == 0
            || (strip.frame_count > 1 && h.checked_div(w) != Some(strip.frame_count))
            || (strip.frame_count > 1 && h % w != 0)
        {
            violations.push(GateViolation {
                gate: "uv_and_antislop".to_string(),
                severity: Severity::Error,
                stage: "idle".to_string(),
                message: format!(
                    "Animated strip '{}' dimensions {}x{} violate height = width * frames (frames >= 2)",
                    strip.name, w, h
                ),
                targets: vec![strip.name.clone()],
            });
        }
    }
}

pub fn validate_weapon(compiled: &CompiledWeapon, painted: Option<&PaintedAssets>) -> GateReport {
    let mut violations = Vec::new();

    check_java_format(compiled, &mut violations);
    check_coplanar_z_fight_stage("idle", &compiled.elements, &mut violations);
    check_connectivity_stage("idle", &compiled.elements, &mut violations);

    for stage in &compiled.stages {
        check_coplanar_z_fight_stage(&stage.name, &stage.elements, &mut violations);
        check_connectivity_stage(&stage.name, &stage.elements, &mut violations);
    }

    check_uv_and_antislop(compiled, painted, &mut violations);

    let error_count = violations
        .iter()
        .filter(|v| v.severity == Severity::Error)
        .count();
    let warning_count = violations
        .iter()
        .filter(|v| v.severity == Severity::Warning)
        .count();

    GateReport {
        passed: error_count == 0,
        error_count,
        warning_count,
        violations,
    }
}
