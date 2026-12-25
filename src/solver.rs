use std::collections::{BTreeMap, BTreeSet};

use glam::{Quat, Vec3};
use thiserror::Error;
use uuid::Uuid;

use crate::dsl::{Archetype, CutoutShapeKind, PartSpec, WeaponRecipe};
use crate::model::{
    Axis, CompiledWeapon, DisplayMap, DisplayTransform, ElementRotation, FaceDir, FaceUv,
    GroupNode, ModelElement, StagePoseModel, SurfaceRole, snap_legal_java_angle,
};

#[derive(Debug, Error)]
pub enum SolverError {
    #[error("Illegal stage rotation: {0}")]
    IllegalStageRotation(String),
    #[error("Geometry out of Java [-16, 32] bounds: {0}")]
    OutOfBounds(String),
}

fn det_uuid(seed: &str) -> String {
    Uuid::new_v5(&Uuid::NAMESPACE_OID, seed.as_bytes()).to_string()
}

fn default_face_uv(tex: &str, mirror_group: Option<String>) -> FaceUv {
    FaceUv {
        uv: [0.0, 0.0, 4.0, 4.0],
        texture: format!("#{tex}"),
        rotation: 0,
        mirror_group,
    }
}

fn all_six_faces(tex: &str, mirror_group: Option<String>) -> BTreeMap<FaceDir, FaceUv> {
    let mut map = BTreeMap::new();
    for dir in FaceDir::ALL {
        map.insert(dir, default_face_uv(tex, mirror_group.clone()));
    }
    map
}

fn single_face(dir: FaceDir, tex: &str, mirror_group: Option<String>) -> BTreeMap<FaceDir, FaceUv> {
    let mut map = BTreeMap::new();
    map.insert(dir, default_face_uv(tex, mirror_group));
    map
}

pub fn axis_unit_vec(axis: Axis) -> Vec3 {
    match axis {
        Axis::X => Vec3::X,
        Axis::Y => Vec3::Y,
        Axis::Z => Vec3::Z,
    }
}

/// Returns the world-space 3D quad vertices (counter-clockwise outward) for every enabled face of `elem`.
pub fn element_world_quads(elem: &ModelElement) -> Vec<(FaceDir, [Vec3; 4])> {
    let [x0, y0, z0] = elem.from;
    let [x1, y1, z1] = elem.to;

    let raw_face = |dir: FaceDir| -> [Vec3; 4] {
        match dir {
            FaceDir::North => [
                Vec3::new(x1, y1, z0),
                Vec3::new(x1, y0, z0),
                Vec3::new(x0, y0, z0),
                Vec3::new(x0, y1, z0),
            ],
            FaceDir::South => [
                Vec3::new(x0, y1, z1),
                Vec3::new(x0, y0, z1),
                Vec3::new(x1, y0, z1),
                Vec3::new(x1, y1, z1),
            ],
            FaceDir::East => [
                Vec3::new(x1, y1, z1),
                Vec3::new(x1, y0, z1),
                Vec3::new(x1, y0, z0),
                Vec3::new(x1, y1, z0),
            ],
            FaceDir::West => [
                Vec3::new(x0, y1, z0),
                Vec3::new(x0, y0, z0),
                Vec3::new(x0, y0, z1),
                Vec3::new(x0, y1, z1),
            ],
            FaceDir::Up => [
                Vec3::new(x0, y1, z0),
                Vec3::new(x0, y1, z1),
                Vec3::new(x1, y1, z1),
                Vec3::new(x1, y1, z0),
            ],
            FaceDir::Down => [
                Vec3::new(x0, y0, z1),
                Vec3::new(x0, y0, z0),
                Vec3::new(x1, y0, z0),
                Vec3::new(x1, y0, z1),
            ],
        }
    };

    let mut out = Vec::with_capacity(elem.faces.len());
    for (&dir, _) in &elem.faces {
        let mut pts = raw_face(dir);
        if let Some(rot) = &elem.rotation {
            if rot.angle.abs() > 1e-5 {
                let origin = Vec3::from(rot.origin);
                let q = Quat::from_axis_angle(axis_unit_vec(rot.axis), rot.angle.to_radians());
                for p in &mut pts {
                    *p = origin + q * (*p - origin);
                }
            }
        }
        out.push((dir, pts));
    }
    out
}

fn check_java_element_bounds(stage_name: &str, elem: &ModelElement) -> Result<(), SolverError> {
    for axis in 0..3 {
        if elem.from[axis] < -16.0 - 1e-4 || elem.to[axis] > 32.0 + 1e-4 {
            return Err(SolverError::OutOfBounds(format!(
                "stage '{stage_name}' element '{}' bounds {:?}..{:?} exceed Java [-16, 32]",
                elem.name, elem.from, elem.to
            )));
        }
    }
    Ok(())
}

pub fn compile_geometry(recipe: &WeaponRecipe) -> Result<CompiledWeapon, SolverError> {
    let mut elements: Vec<ModelElement> = Vec::new();
    let mut group_names: BTreeSet<String> = BTreeSet::new();
    let mut group_pivots: BTreeMap<String, [f32; 3]> = BTreeMap::new();

    for part in &recipe.parts {
        match part {
            PartSpec::Box {
                name,
                group,
                material,
                from,
                to,
                rotation_axis,
                rotation_deg,
                origin,
                bevel,
                emissive,
                floating,
            } => {
                if let Some(g) = group {
                    group_names.insert(g.clone());
                }
                let rotation = if rotation_deg.abs() > 1e-5 {
                    let ax = rotation_axis.unwrap_or(Axis::X);
                    let piv = origin.unwrap_or([
                        (from[0] + to[0]) * 0.5,
                        (from[1] + to[1]) * 0.5,
                        (from[2] + to[2]) * 0.5,
                    ]);
                    Some(ElementRotation {
                        angle: *rotation_deg,
                        axis: ax,
                        origin: piv,
                    })
                } else {
                    None
                };
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{name}", recipe.id)),
                    name: name.clone(),
                    group: group.clone(),
                    from: *from,
                    to: *to,
                    rotation,
                    faces: all_six_faces("0", None),
                    role: SurfaceRole::SolidMetal {
                        material: material.clone(),
                        sharp_edge: false,
                        bevel: *bevel,
                        emissive: *emissive,
                    },
                    floating: *floating,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });
            }

            PartSpec::Shaft {
                name,
                group,
                material,
                axis,
                from_y,
                to_y,
                center_xz,
                width,
                depth,
                wrap_stripes,
            } => {
                if let Some(g) = group {
                    group_names.insert(g.clone());
                    group_pivots
                        .entry(g.clone())
                        .or_insert([center_xz[0], *from_y, center_xz[1]]);
                }
                let hw = width * 0.5;
                let hd = depth * 0.5;
                let (from, to) = match axis {
                    Axis::Y => (
                        [center_xz[0] - hw, *from_y, center_xz[1] - hd],
                        [center_xz[0] + hw, *to_y, center_xz[1] + hd],
                    ),
                    Axis::Z => (
                        [center_xz[0] - hw, center_xz[1] - hd, *from_y],
                        [center_xz[0] + hw, center_xz[1] + hd, *to_y],
                    ),
                    Axis::X => (
                        [*from_y, center_xz[0] - hw, center_xz[1] - hd],
                        [*to_y, center_xz[0] + hw, center_xz[1] + hd],
                    ),
                };
                let role = if *wrap_stripes > 0 {
                    SurfaceRole::GripWrap {
                        material: material.clone(),
                        stripes: *wrap_stripes,
                    }
                } else {
                    SurfaceRole::SolidMetal {
                        material: material.clone(),
                        sharp_edge: false,
                        bevel: true,
                        emissive: false,
                    }
                };
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{name}", recipe.id)),
                    name: name.clone(),
                    group: group.clone(),
                    from,
                    to,
                    rotation: None,
                    faces: all_six_faces("0", None),
                    role,
                    floating: false,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });
            }

            PartSpec::TaperedBlade {
                name,
                group,
                material,
                from_y,
                to_y,
                center_x,
                center_z,
                curve_z,
                base_width,
                tip_width,
                thickness,
                segments,
                sharp_edge,
                split_gap,
            } => {
                if let Some(g) = group {
                    group_names.insert(g.clone());
                    group_pivots
                        .entry(g.clone())
                        .or_insert([*center_x, *from_y, *center_z]);
                }
                let total_h = to_y - from_y;
                let tip_cap_h = (tip_width * 1.15).clamp(0.8, (total_h * 0.16).max(0.85));
                let body_top_y = (to_y - tip_cap_h * 0.55).max(from_y + 1.0);
                let segs = (*segments).max(1);
                let step_x = (thickness * 0.30 / (segs + 1) as f32).clamp(0.011, 0.016);

                for i in 0..segs {
                    let t0 = i as f32 / segs as f32;
                    let t1 = (i + 1) as f32 / segs as f32;
                    let t_mid = (t0 + t1) * 0.5;
                    let seat = if i > 0 { 0.08 } else { 0.0 };
                    let y0 = from_y + (body_top_y - from_y) * t0 - seat;
                    let y1 = from_y + (body_top_y - from_y) * t1;

                    let w_seg = base_width + (tip_width - base_width) * t_mid;
                    let z_off = curve_z * t_mid * t_mid;
                    // Micro-step X strata per segment on each side so adjacent segments never share coplanar X faces
                    let half_x = (thickness * 0.5 - (i as f32) * step_x).max(0.065);

                    let rot = if curve_z.abs() > 1.8 && i + 1 == segs {
                        let ang = if *curve_z > 0.0 { 22.5 } else { -22.5 };
                        Some(ElementRotation {
                            angle: ang,
                            axis: Axis::X,
                            origin: [*center_x, y0 + seat, *center_z + z_off],
                        })
                    } else {
                        None
                    };

                    if *split_gap > 0.02 {
                        let cur_gap = split_gap * (1.0 - t_mid * 0.45);
                        let rail_w = ((w_seg - cur_gap) * 0.5).max(0.35);
                        let z_c = *center_z + z_off;
                        let mirror_key = Some(format!("{}:{name}:seg_{i}", recipe.id));

                        for (side, z_from, z_to) in [
                            ("north", z_c - cur_gap * 0.5 - rail_w, z_c - cur_gap * 0.5),
                            ("south", z_c + cur_gap * 0.5, z_c + cur_gap * 0.5 + rail_w),
                        ] {
                            let seg_name = format!("{name}_seg{i}_{side}");
                            elements.push(ModelElement {
                                uuid: det_uuid(&format!("{}:{seg_name}", recipe.id)),
                                name: seg_name,
                                group: group.clone(),
                                from: [*center_x - half_x, y0, z_from],
                                to: [*center_x + half_x, y1, z_to],
                                rotation: rot.clone(),
                                faces: all_six_faces("0", mirror_key.clone()),
                                role: SurfaceRole::SolidMetal {
                                    material: material.clone(),
                                    sharp_edge: *sharp_edge,
                                    bevel: true,
                                    emissive: false,
                                },
                                floating: false,
                                cage_pair_id: None,
                                illegal_multi_axis: false,
                            });
                        }
                    } else {
                        let seg_name = format!("{name}_seg{i}");
                        let z_c = *center_z + z_off;
                        elements.push(ModelElement {
                            uuid: det_uuid(&format!("{}:{seg_name}", recipe.id)),
                            name: seg_name,
                            group: group.clone(),
                            from: [*center_x - half_x, y0, z_c - w_seg * 0.5],
                            to: [*center_x + half_x, y1, z_c + w_seg * 0.5],
                            rotation: rot,
                            faces: all_six_faces("0", None),
                            role: SurfaceRole::SolidMetal {
                                material: material.clone(),
                                sharp_edge: *sharp_edge,
                                bevel: true,
                                emissive: false,
                            },
                            floating: false,
                            cage_pair_id: None,
                            illegal_multi_axis: false,
                        });
                    }
                }

                // Add sleek 45-degree forged diamond point stepped inward one additional X-stratum
                let tip_half_x = (thickness * 0.5 - (segs as f32) * step_x).max(0.055);
                let diag_side =
                    (tip_width.max(0.75) * std::f32::consts::FRAC_1_SQRT_2).clamp(0.45, 2.2);
                // Derive tip center from the actual world-space Up face centroid of the final segment
                let (tip_center_y, tip_center_z) = elements
                    .last()
                    .and_then(|last_el| {
                        element_world_quads(last_el)
                            .into_iter()
                            .find(|(d, _)| *d == FaceDir::Up)
                            .map(|(_, pts)| {
                                let c = (pts[0] + pts[1] + pts[2] + pts[3]) * 0.25;
                                (
                                    c.y,
                                    if *split_gap > 0.02 {
                                        *center_z + *curve_z
                                    } else {
                                        c.z
                                    },
                                )
                            })
                    })
                    .unwrap_or((body_top_y, *center_z + *curve_z));
                let tip_name = format!("{name}_tip_point");
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{tip_name}", recipe.id)),
                    name: tip_name,
                    group: group.clone(),
                    from: [
                        *center_x - tip_half_x,
                        tip_center_y - diag_side * 0.5,
                        tip_center_z - diag_side * 0.5,
                    ],
                    to: [
                        *center_x + tip_half_x,
                        tip_center_y + diag_side * 0.5,
                        tip_center_z + diag_side * 0.5,
                    ],
                    rotation: Some(ElementRotation {
                        angle: 45.0,
                        axis: Axis::X,
                        origin: [*center_x, tip_center_y, tip_center_z],
                    }),
                    faces: all_six_faces("0", None),
                    role: SurfaceRole::SolidMetal {
                        material: material.clone(),
                        sharp_edge: true,
                        bevel: true,
                        emissive: false,
                    },
                    floating: false,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });
            }

            PartSpec::SweptHorn {
                name,
                group,
                material,
                origin_y,
                center_x,
                center_z,
                z_start_offset,
                span,
                thickness,
                height,
                sweep_deg,
                mirror_z,
            } => {
                if let Some(g) = group {
                    group_names.insert(g.clone());
                    group_pivots
                        .entry(g.clone())
                        .or_insert([*center_x, *origin_y, *center_z]);
                }
                // Central collar block anchoring the horns cleanly
                let collar_half_x = thickness * 0.5 + 0.02;
                let collar_half_z = (z_start_offset + 0.25).max(0.65);
                let collar_name = format!("{name}_collar");
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{collar_name}", recipe.id)),
                    name: collar_name,
                    group: group.clone(),
                    from: [
                        *center_x - collar_half_x,
                        *origin_y - height * 0.5,
                        *center_z - collar_half_z,
                    ],
                    to: [
                        *center_x + collar_half_x,
                        *origin_y + height * 0.5,
                        *center_z + collar_half_z,
                    ],
                    rotation: None,
                    faces: all_six_faces("0", None),
                    role: SurfaceRole::SolidMetal {
                        material: material.clone(),
                        sharp_edge: false,
                        bevel: true,
                        emissive: false,
                    },
                    floating: false,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });

                // Step horn X thickness inward by 0.015 per side relative to nominal thickness so rotated hinge never Z-fights collar
                let horn_half_x = (thickness * 0.5 - 0.015).max(0.10);
                let mirror_key = if *mirror_z {
                    Some(format!("{}:{name}:horn", recipe.id))
                } else {
                    None
                };

                // South (+Z) horn hinged flush at z = center_z + z_start_offset
                let z_hinge_s = *center_z + *z_start_offset;
                let south_name = format!("{name}_south");
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{south_name}", recipe.id)),
                    name: south_name,
                    group: group.clone(),
                    from: [
                        *center_x - horn_half_x,
                        *origin_y - height * 0.45,
                        z_hinge_s - 0.15,
                    ],
                    to: [
                        *center_x + horn_half_x,
                        *origin_y + height * 0.45,
                        z_hinge_s + *span,
                    ],
                    rotation: if sweep_deg.abs() > 1e-5 {
                        Some(ElementRotation {
                            angle: -*sweep_deg,
                            axis: Axis::X,
                            origin: [*center_x, *origin_y, z_hinge_s],
                        })
                    } else {
                        None
                    },
                    faces: all_six_faces("0", mirror_key.clone()),
                    role: SurfaceRole::SolidMetal {
                        material: material.clone(),
                        sharp_edge: true,
                        bevel: true,
                        emissive: false,
                    },
                    floating: false,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });

                if *mirror_z {
                    let north_half_x = (horn_half_x - 0.015).max(0.085);
                    let z_hinge_n = *center_z - *z_start_offset;
                    let north_name = format!("{name}_north");
                    elements.push(ModelElement {
                        uuid: det_uuid(&format!("{}:{north_name}", recipe.id)),
                        name: north_name,
                        group: group.clone(),
                        from: [
                            *center_x - north_half_x,
                            *origin_y - height * 0.45,
                            z_hinge_n - *span,
                        ],
                        to: [
                            *center_x + north_half_x,
                            *origin_y + height * 0.45,
                            z_hinge_n + 0.15,
                        ],
                        rotation: if sweep_deg.abs() > 1e-5 {
                            Some(ElementRotation {
                                angle: *sweep_deg,
                                axis: Axis::X,
                                origin: [*center_x, *origin_y, z_hinge_n],
                            })
                        } else {
                            None
                        },
                        faces: all_six_faces("0", mirror_key),
                        role: SurfaceRole::SolidMetal {
                            material: material.clone(),
                            sharp_edge: true,
                            bevel: true,
                            emissive: false,
                        },
                        floating: false,
                        cage_pair_id: None,
                        illegal_multi_axis: false,
                    });
                }
            }

            PartSpec::BevelDiamond {
                name,
                group,
                material,
                center,
                size,
                angle_deg,
                axis,
                emissive,
                floating,
            } => {
                if let Some(g) = group {
                    group_names.insert(g.clone());
                }
                let hx = size[0] * 0.5;
                let hy = size[1] * 0.5;
                let hz = size[2] * 0.5;
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{name}", recipe.id)),
                    name: name.clone(),
                    group: group.clone(),
                    from: [center[0] - hx, center[1] - hy, center[2] - hz],
                    to: [center[0] + hx, center[1] + hy, center[2] + hz],
                    rotation: if angle_deg.abs() > 1e-5 {
                        Some(ElementRotation {
                            angle: *angle_deg,
                            axis: *axis,
                            origin: *center,
                        })
                    } else {
                        None
                    },
                    faces: all_six_faces("0", None),
                    role: SurfaceRole::GemFacet {
                        material: material.clone(),
                        emissive: *emissive,
                    },
                    floating: *floating,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });
            }

            PartSpec::CagedCore {
                name,
                group,
                cage_material,
                core_material,
                core_anim_slot,
                from,
                to,
                clearance,
                window_bars,
            } => {
                if let Some(g) = group {
                    group_names.insert(g.clone());
                }
                let pair_id = Some(format!("cage:{name}"));
                let cage_name = format!("{name}_cage");
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{cage_name}", recipe.id)),
                    name: cage_name,
                    group: group.clone(),
                    from: *from,
                    to: *to,
                    rotation: None,
                    faces: all_six_faces("0", None),
                    role: SurfaceRole::OpenworkCage {
                        material: cage_material.clone(),
                        window_bars: *window_bars,
                    },
                    floating: false,
                    cage_pair_id: pair_id.clone(),
                    illegal_multi_axis: false,
                });

                let core_name = format!("{name}_core");
                let (core_tex, core_role) = if let Some(slot) = core_anim_slot {
                    (
                        slot.as_str(),
                        SurfaceRole::AnimatedLayer { slot: slot.clone() },
                    )
                } else {
                    (
                        "0",
                        SurfaceRole::GemFacet {
                            material: core_material
                                .clone()
                                .unwrap_or_else(|| "solar_magma".to_string()),
                            emissive: true,
                        },
                    )
                };

                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{core_name}", recipe.id)),
                    name: core_name,
                    group: group.clone(),
                    from: [
                        from[0] + clearance,
                        from[1] + clearance,
                        from[2] + clearance,
                    ],
                    to: [to[0] - clearance, to[1] - clearance, to[2] - clearance],
                    rotation: None,
                    faces: all_six_faces(core_tex, None),
                    role: core_role,
                    floating: false,
                    cage_pair_id: pair_id,
                    illegal_multi_axis: false,
                });
            }

            PartSpec::CutoutSheet {
                name,
                group,
                material,
                anim_slot,
                shape,
                x,
                y_range,
                z_range,
                rotation_axis,
                rotation_deg,
                origin,
                emissive,
                floating,
            } => {
                if let Some(g) = group {
                    group_names.insert(g.clone());
                }
                let (tex_slot, role) = if let Some(slot) = anim_slot {
                    (
                        slot.as_str(),
                        SurfaceRole::AnimatedLayer { slot: slot.clone() },
                    )
                } else {
                    (
                        "0",
                        SurfaceRole::CutoutSilhouette {
                            material: material
                                .clone()
                                .unwrap_or_else(|| "dark_forged_steel".to_string()),
                            shape: if *shape == CutoutShapeKind::FullSheet {
                                CutoutShapeKind::BladeEdge
                            } else {
                                *shape
                            },
                            emissive: *emissive,
                        },
                    )
                };
                let mirror_key = Some(format!("{}:{name}:sheet", recipe.id));
                let piv = origin.unwrap_or([
                    *x,
                    (y_range[0] + y_range[1]) * 0.5,
                    (z_range[0] + z_range[1]) * 0.5,
                ]);
                let rot = if rotation_deg.abs() > 1e-5 {
                    Some(ElementRotation {
                        angle: *rotation_deg,
                        axis: rotation_axis.unwrap_or(Axis::X),
                        origin: piv,
                    })
                } else {
                    None
                };

                let x_west = x - 0.025;
                let west_name = format!("{name}_west");
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{west_name}", recipe.id)),
                    name: west_name,
                    group: group.clone(),
                    from: [x_west, y_range[0], z_range[0]],
                    to: [x_west, y_range[1], z_range[1]],
                    rotation: rot.clone(),
                    faces: single_face(FaceDir::West, tex_slot, mirror_key.clone()),
                    role: role.clone(),
                    floating: *floating,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });

                let x_east = x + 0.025;
                let east_name = format!("{name}_east");
                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{east_name}", recipe.id)),
                    name: east_name,
                    group: group.clone(),
                    from: [x_east, y_range[0], z_range[0]],
                    to: [x_east, y_range[1], z_range[1]],
                    rotation: rot,
                    faces: single_face(FaceDir::East, tex_slot, mirror_key),
                    role,
                    floating: *floating,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });
            }

            PartSpec::SurfaceDecal {
                name,
                group,
                material,
                anim_slot,
                face,
                host_x,
                y_range,
                z_range,
                layer,
                rotation_deg,
                mirror_x,
                emissive,
            } => {
                if let Some(g) = group {
                    group_names.insert(g.clone());
                }
                let (tex_slot, role) = if let Some(slot) = anim_slot {
                    (
                        slot.as_str(),
                        SurfaceRole::AnimatedLayer { slot: slot.clone() },
                    )
                } else {
                    (
                        "0",
                        SurfaceRole::CutoutSilhouette {
                            material: material.clone().unwrap_or_else(|| "royal_gold".to_string()),
                            shape: CutoutShapeKind::DecalFiligree,
                            emissive: *emissive,
                        },
                    )
                };
                let step = (*layer as f32) * 0.025;
                let dir_sign = match face {
                    FaceDir::West => -1.0,
                    FaceDir::East => 1.0,
                    _ => -1.0,
                };
                let x_plane = host_x + dir_sign * step;
                let piv = [
                    x_plane,
                    (y_range[0] + y_range[1]) * 0.5,
                    (z_range[0] + z_range[1]) * 0.5,
                ];
                let rot = if rotation_deg.abs() > 1e-5 {
                    Some(ElementRotation {
                        angle: *rotation_deg,
                        axis: Axis::X,
                        origin: piv,
                    })
                } else {
                    None
                };
                let mirror_key = if *mirror_x {
                    Some(format!("{}:{name}:decal", recipe.id))
                } else {
                    None
                };

                elements.push(ModelElement {
                    uuid: det_uuid(&format!("{}:{name}", recipe.id)),
                    name: name.clone(),
                    group: group.clone(),
                    from: [x_plane, y_range[0], z_range[0]],
                    to: [x_plane, y_range[1], z_range[1]],
                    rotation: rot.clone(),
                    faces: single_face(*face, tex_slot, mirror_key.clone()),
                    role: role.clone(),
                    floating: false,
                    cage_pair_id: None,
                    illegal_multi_axis: false,
                });

                if *mirror_x {
                    let opp_face = face.opposite();
                    let mirrored_x = 16.0 - x_plane;
                    let mirror_name = format!("{name}_mirror");
                    let m_rot = rot.map(|mut r| {
                        r.origin[0] = mirrored_x;
                        r
                    });
                    elements.push(ModelElement {
                        uuid: det_uuid(&format!("{}:{mirror_name}", recipe.id)),
                        name: mirror_name,
                        group: group.clone(),
                        from: [mirrored_x, y_range[0], z_range[0]],
                        to: [mirrored_x, y_range[1], z_range[1]],
                        rotation: m_rot,
                        faces: single_face(opp_face, tex_slot, mirror_key),
                        role,
                        floating: false,
                        cage_pair_id: None,
                        illegal_multi_axis: false,
                    });
                }
            }
        }
    }

    // Global anti-Z-fighting strata pass across high-level semantic primitives
    // (Raw `PartSpec::Box` elements keep exact literal coordinates so explicit box tests remain exact.)
    let raw_box_uuids: BTreeSet<String> = recipe
        .parts
        .iter()
        .filter_map(|p| match p {
            PartSpec::Box { name, .. } => Some(det_uuid(&format!("{}:{name}", recipe.id))),
            _ => None,
        })
        .collect();

    for pass in 0..8 {
        let mut changed = false;
        let len = elements.len();
        for i in 0..len {
            for j in (i + 1)..len {
                if raw_box_uuids.contains(&elements[i].uuid)
                    && raw_box_uuids.contains(&elements[j].uuid)
                {
                    continue;
                }
                let y_overlap = elements[i].from[1].max(elements[j].from[1])
                    < elements[i].to[1].min(elements[j].to[1]) + 0.5;
                let z_overlap = elements[i].from[2].max(elements[j].from[2])
                    < elements[i].to[2].min(elements[j].to[2]) + 0.5;
                if !y_overlap || !z_overlap {
                    continue;
                }

                // Coplanar single-face sheets (CutoutSheet / SurfaceDecal) sharing the same FaceDir
                if elements[i].faces.len() == 1 && elements[j].faces.len() == 1 {
                    let dir_i = *elements[i].faces.keys().next().unwrap();
                    let dir_j = *elements[j].faces.keys().next().unwrap();
                    if dir_i == dir_j && (elements[i].from[0] - elements[j].from[0]).abs() < 0.015 {
                        let sign = if dir_j == FaceDir::West { -1.0 } else { 1.0 };
                        elements[j].from[0] += sign * 0.025;
                        elements[j].to[0] += sign * 0.025;
                        let new_x = elements[j].from[0];
                        if let Some(rot) = &mut elements[j].rotation {
                            rot.origin[0] = new_x;
                        }
                        changed = true;
                    }
                    continue;
                }

                if elements[i].faces.len() == 1 || elements[j].faces.len() == 1 {
                    continue;
                }

                let west_close = (elements[i].from[0] - elements[j].from[0]).abs() < 0.014;
                let east_close = (elements[i].to[0] - elements[j].to[0]).abs() < 0.014;
                if west_close || east_close {
                    let target = if !raw_box_uuids.contains(&elements[j].uuid) {
                        j
                    } else {
                        i
                    };
                    let step = 0.016f32;
                    if matches!(elements[target].role, SurfaceRole::OpenworkCage { .. }) {
                        elements[target].from[0] -= step;
                        elements[target].to[0] += step;
                    } else if elements[target].to[0] - elements[target].from[0] > 0.25 {
                        elements[target].from[0] += step;
                        elements[target].to[0] -= step;
                    } else {
                        elements[target].from[0] -= step;
                        elements[target].to[0] += step;
                    }
                    changed = true;
                }
            }
        }
        if !changed || pass == 7 {
            break;
        }
    }

    // Re-validate Java [-16, 32] bounds AFTER strata stepping
    for elem in &elements {
        check_java_element_bounds("idle", elem)?;
    }

    for tr in recipe.stages.iter().flat_map(|s| &s.transforms) {
        if let Some(pivot) = tr.pivot {
            group_pivots.insert(tr.group.clone(), pivot);
        }
    }
    let mut groups: Vec<GroupNode> = group_names
        .into_iter()
        .map(|gname| GroupNode {
            uuid: det_uuid(&format!("{}:group:{gname}", recipe.id)),
            origin: group_pivots
                .get(&gname)
                .copied()
                .unwrap_or(recipe.grip_anchor),
            name: gname,
            parent: None,
        })
        .collect();

    // Compile #2 multi-stage poses
    let mut stages = Vec::with_capacity(recipe.stages.len());
    for stage in &recipe.stages {
        let mut stage_elems = elements.clone();
        for tr in &stage.transforms {
            let default_piv = group_pivots
                .get(&tr.group)
                .copied()
                .unwrap_or(recipe.grip_anchor);
            let piv = tr.pivot.unwrap_or(default_piv);

            for elem in &mut stage_elems {
                if elem.group.as_deref() != Some(tr.group.as_str()) {
                    continue;
                }
                for a in 0..3 {
                    elem.from[a] += tr.translate[a];
                    elem.to[a] += tr.translate[a];
                }
                if let Some(rot) = &mut elem.rotation {
                    for a in 0..3 {
                        rot.origin[a] += tr.translate[a];
                    }
                }

                // Symmetric wing flare (`flare_deg`) rotates *_north by +flare_deg and *_south by -flare_deg around each horn's own hinge
                if tr.flare_deg.abs() > 1e-5 {
                    let sign = if elem.name.ends_with("_north") {
                        1.0
                    } else if elem.name.ends_with("_south") {
                        -1.0
                    } else {
                        0.0
                    };
                    if sign != 0.0 {
                        let delta = sign * tr.flare_deg;
                        match &mut elem.rotation {
                            None => {
                                let snapped = snap_legal_java_angle(delta).ok_or_else(|| {
                                    SolverError::IllegalStageRotation(format!(
                                        "stage '{}' element '{}' flare angle {} illegal",
                                        stage.name, elem.name, delta
                                    ))
                                })?;
                                let own_piv = [
                                    (elem.from[0] + elem.to[0]) * 0.5,
                                    (elem.from[1] + elem.to[1]) * 0.5,
                                    if sign > 0.0 { elem.to[2] } else { elem.from[2] },
                                ];
                                elem.rotation = Some(ElementRotation {
                                    angle: snapped,
                                    axis: Axis::X,
                                    origin: own_piv,
                                });
                            }
                            Some(existing) => {
                                if existing.axis != Axis::X && existing.angle.abs() > 1e-5 {
                                    return Err(SolverError::IllegalStageRotation(format!(
                                        "stage '{}' element '{}' flare_deg requires X-axis wing",
                                        stage.name, elem.name
                                    )));
                                }
                                let combined = existing.angle + delta;
                                let snapped = snap_legal_java_angle(combined).ok_or_else(|| {
                                    SolverError::IllegalStageRotation(format!(
                                        "stage '{}' element '{}' combined flare {combined} exceeds Java legal angle set",
                                        stage.name, elem.name
                                    ))
                                })?;
                                existing.angle = snapped;
                                existing.axis = Axis::X;
                            }
                        }
                    }
                }

                if tr.rotate_deg.abs() > 1e-5 {
                    let tr_axis = tr.axis.unwrap_or(Axis::X);
                    let adj_piv = [
                        piv[0] + tr.translate[0],
                        piv[1] + tr.translate[1],
                        piv[2] + tr.translate[2],
                    ];
                    match &mut elem.rotation {
                        None => {
                            let snapped =
                                snap_legal_java_angle(tr.rotate_deg).ok_or_else(|| {
                                    SolverError::IllegalStageRotation(format!(
                                        "stage '{}' group '{}' angle {} is not a legal Java angle",
                                        stage.name, tr.group, tr.rotate_deg
                                    ))
                                })?;
                            elem.rotation = Some(ElementRotation {
                                angle: snapped,
                                axis: tr_axis,
                                origin: adj_piv,
                            });
                        }
                        Some(existing) => {
                            if existing.axis != tr_axis && existing.angle.abs() > 1e-5 {
                                return Err(SolverError::IllegalStageRotation(format!(
                                    "stage '{}' element '{}' conflicts: base axis {:?} vs stage axis {:?}",
                                    stage.name, elem.name, existing.axis, tr_axis
                                )));
                            }
                            let piv_delta =
                                (Vec3::from(existing.origin) - Vec3::from(adj_piv)).length();
                            if existing.angle.abs() > 1e-5 && piv_delta > 1e-2 {
                                return Err(SolverError::IllegalStageRotation(format!(
                                    "stage '{}' element '{}' already rotates around {:?}, which mismatches group pivot {:?} (use flare_deg for symmetric swept_horn wings)",
                                    stage.name, elem.name, existing.origin, adj_piv
                                )));
                            }
                            let combined = existing.angle + tr.rotate_deg;
                            let snapped = snap_legal_java_angle(combined).ok_or_else(|| {
                                SolverError::IllegalStageRotation(format!(
                                    "stage '{}' element '{}' combined angle {combined} exceeds Java legal angle set",
                                    stage.name, elem.name
                                ))
                            })?;
                            existing.angle = snapped;
                            existing.axis = tr_axis;
                            existing.origin = adj_piv;
                        }
                    }
                }
                check_java_element_bounds(&stage.name, elem)?;
            }
        }
        stages.push(StagePoseModel {
            name: stage.name.clone(),
            elements: stage_elems,
        });
    }

    // A Blockbench bone cannot turn in two directions at once.
    for e in &mut elements {
        let Some(parent) = e.group.clone() else {
            continue;
        };
        if !(e.name.ends_with("_north") || e.name.ends_with("_south"))
            || !recipe
                .stages
                .iter()
                .flat_map(|s| &s.transforms)
                .any(|tr| tr.group == parent && tr.flare_deg.abs() > 1e-5)
        {
            continue;
        }
        let name = format!("{}_hinge", e.name);
        let origin = e
            .rotation
            .as_ref()
            .or_else(|| {
                stages
                    .iter()
                    .flat_map(|s| &s.elements)
                    .filter(|se| se.uuid == e.uuid)
                    .find_map(|se| se.rotation.as_ref())
            })
            .map_or(recipe.grip_anchor, |r| r.origin);
        groups.push(GroupNode {
            uuid: det_uuid(&format!("{}:group:{name}", recipe.id)),
            origin,
            name: name.clone(),
            parent: Some(parent),
        });
        e.group = Some(name.clone());
        for se in stages
            .iter_mut()
            .flat_map(|s| &mut s.elements)
            .filter(|se| se.uuid == e.uuid)
        {
            se.group = Some(name.clone());
        }
    }
    let display = compute_auto_display(recipe.archetype, recipe.grip_anchor, &elements);

    let mut textures = BTreeMap::new();
    let base_tex_path = format!("{}:item/{}", recipe.namespace, recipe.id);
    textures.insert("0".to_string(), base_tex_path.clone());
    textures.insert("particle".to_string(), base_tex_path);
    for anim in &recipe.anim_layers {
        textures.insert(
            anim.slot.clone(),
            format!("{}:item/{}_anim{}", recipe.namespace, recipe.id, anim.slot),
        );
    }

    Ok(CompiledWeapon {
        id: recipe.id.clone(),
        namespace: recipe.namespace.clone(),
        archetype: recipe.archetype,
        resolution: recipe.resolution,
        grip_anchor: recipe.grip_anchor,
        gui_light: "front".to_string(),
        groups,
        elements,
        stages,
        display,
        textures,
    })
}

pub fn compute_auto_display(
    archetype: Archetype,
    grip_anchor: [f32; 3],
    elements: &[ModelElement],
) -> DisplayMap {
    // Fit the actual projected corners. An asymmetric axe can extend well outside
    // a diagonal derived from its unrotated bounding box.
    let mut lo = glam::Vec2::splat(f32::INFINITY);
    let mut hi = -lo;
    let mut bottom = f32::INFINITY;
    for e in elements {
        for (_, pts) in element_world_quads(e) {
            for p in pts {
                let q =
                    glam::Vec2::new(p.y + p.z - 16., p.y - p.z) * std::f32::consts::FRAC_1_SQRT_2;
                lo = lo.min(q);
                hi = hi.max(q);
                bottom = bottom.min(p.y);
            }
        }
    }
    if !lo.is_finite() {
        lo = glam::Vec2::splat(-8.);
        hi = -lo;
        bottom = 0.;
    }
    let gui_scale = (14.6 / (hi - lo).max_element().max(1.)).min(1.15);
    let [gui_tx, gui_ty] = (-(lo + hi) * 0.5 * gui_scale).to_array();

    let tp_scale = match archetype {
        Archetype::Greatsword | Archetype::Scythe | Archetype::Axe => 1.55,
        Archetype::Spear | Archetype::Glaive | Archetype::Staff => 1.45,
        Archetype::Hammer | Archetype::Mace => 1.25,
        Archetype::Dagger => 0.95,
        Archetype::Sword | Archetype::Bow => 1.20,
    };

    let grip_dy = (8.0 - grip_anchor[1]) * tp_scale + 1.25;
    let mut map = DisplayMap::new();
    map.insert(
        "thirdperson_righthand".to_string(),
        DisplayTransform {
            rotation: [0.0, 0.0, 0.0],
            translation: [0.0, grip_dy, 1.25],
            scale: [tp_scale, tp_scale, tp_scale],
        },
    );
    map.insert(
        "thirdperson_lefthand".to_string(),
        DisplayTransform {
            rotation: [0.0, 0.0, 0.0],
            translation: [0.0, grip_dy, 1.25],
            scale: [tp_scale, tp_scale, tp_scale],
        },
    );
    let fp_scale = (tp_scale * 0.72).clamp(0.75, 1.15);
    map.insert(
        "firstperson_righthand".to_string(),
        DisplayTransform {
            rotation: [-10.0, 8.0, 0.0],
            translation: [3.5, (6.0 - grip_anchor[1]) * fp_scale, -3.0],
            scale: [fp_scale, fp_scale, fp_scale],
        },
    );
    map.insert(
        "firstperson_lefthand".to_string(),
        DisplayTransform {
            rotation: [-10.0, 8.0, 0.0],
            translation: [3.5, (6.0 - grip_anchor[1]) * fp_scale, -3.0],
            scale: [fp_scale, fp_scale, fp_scale],
        },
    );
    map.insert(
        "ground".to_string(),
        DisplayTransform {
            rotation: [45.0, 0.0, 0.0],
            translation: [0.0, 3.5, 0.0],
            scale: [
                gui_scale.clamp(0.45, 0.8),
                gui_scale.clamp(0.45, 0.8),
                gui_scale.clamp(0.45, 0.8),
            ],
        },
    );
    map.insert(
        "gui".to_string(),
        DisplayTransform {
            rotation: [90.0, 45.0, -90.0],
            translation: [gui_tx, gui_ty, 0.0],
            scale: [gui_scale, gui_scale, gui_scale],
        },
    );
    map.insert(
        "fixed".to_string(),
        DisplayTransform {
            rotation: [-90.0, -45.0, -90.0],
            translation: [-gui_tx, gui_ty, -0.5],
            scale: [gui_scale * 1.15, gui_scale * 1.15, gui_scale * 1.15],
        },
    );
    map.insert(
        "head".to_string(),
        DisplayTransform {
            rotation: [0.0, 0.0, 0.0],
            translation: [0.0, 14.0 - bottom, 0.0],
            scale: [1.0, 1.0, 1.0],
        },
    );
    map
}
