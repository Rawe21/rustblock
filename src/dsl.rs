use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model::{is_legal_java_angle, Axis, FaceDir};

#[derive(Debug, Error)]
pub enum DslError {
    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Recipe validation failed: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Archetype {
    Greatsword,
    Sword,
    Spear,
    Glaive,
    Scythe,
    Hammer,
    Mace,
    Dagger,
    Axe,
    Staff,
    Bow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CutoutShapeKind {
    #[default]
    FullSheet,
    BladeEdge,
    HalberdWing,
    DecalFiligree,
    RuneStrip,
    TwinFang,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimFxKind {
    Flame,
    Lightning,
    MagmaFlow,
    EdgeSheen,
    SwayingLeaves,
    VoidEmbers,
    PulseGem,
}

fn default_resolution() -> u32 {
    64
}
fn default_grip_anchor() -> [f32; 3] {
    [8.0, 2.0, 8.0]
}
fn default_axis_y() -> Axis {
    Axis::Y
}
fn default_axis_x() -> Axis {
    Axis::X
}
fn default_center_xz() -> [f32; 2] {
    [8.0, 8.0]
}
fn default_eight() -> f32 {
    8.0
}
fn default_true() -> bool {
    true
}
fn default_segments() -> u32 {
    4
}
fn default_clearance() -> f32 {
    0.25
}
fn default_window_bars() -> u32 {
    3
}
fn default_layer() -> u32 {
    1
}
fn default_frames() -> u32 {
    20
}
fn default_frametime() -> u32 {
    1
}
fn default_z_start_offset() -> f32 {
    0.55
}
fn default_angle_45() -> f32 {
    45.0
}
fn default_host_x() -> f32 {
    7.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomPaletteSpec {
    pub name: String,
    pub stops: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PartSpec {
    Box {
        name: String,
        #[serde(default)]
        group: Option<String>,
        material: String,
        from: [f32; 3],
        to: [f32; 3],
        #[serde(default)]
        rotation_axis: Option<Axis>,
        #[serde(default)]
        rotation_deg: f32,
        #[serde(default)]
        origin: Option<[f32; 3]>,
        #[serde(default = "default_true")]
        bevel: bool,
        #[serde(default)]
        emissive: bool,
        #[serde(default)]
        floating: bool,
    },
    Shaft {
        name: String,
        #[serde(default)]
        group: Option<String>,
        material: String,
        #[serde(default = "default_axis_y")]
        axis: Axis,
        from_y: f32,
        to_y: f32,
        #[serde(default = "default_center_xz")]
        center_xz: [f32; 2],
        width: f32,
        depth: f32,
        #[serde(default)]
        wrap_stripes: u32,
    },
    TaperedBlade {
        name: String,
        #[serde(default)]
        group: Option<String>,
        material: String,
        from_y: f32,
        to_y: f32,
        #[serde(default = "default_eight")]
        center_x: f32,
        #[serde(default = "default_eight")]
        center_z: f32,
        #[serde(default)]
        curve_z: f32,
        base_width: f32,
        tip_width: f32,
        thickness: f32,
        #[serde(default = "default_segments")]
        segments: u32,
        #[serde(default = "default_true")]
        sharp_edge: bool,
        #[serde(default)]
        split_gap: f32,
    },
    SweptHorn {
        name: String,
        #[serde(default)]
        group: Option<String>,
        material: String,
        origin_y: f32,
        #[serde(default = "default_eight")]
        center_x: f32,
        #[serde(default = "default_eight")]
        center_z: f32,
        #[serde(default = "default_z_start_offset")]
        z_start_offset: f32,
        span: f32,
        thickness: f32,
        height: f32,
        sweep_deg: f32,
        #[serde(default = "default_true")]
        mirror_z: bool,
    },
    BevelDiamond {
        name: String,
        #[serde(default)]
        group: Option<String>,
        material: String,
        center: [f32; 3],
        size: [f32; 3],
        #[serde(default = "default_angle_45")]
        angle_deg: f32,
        #[serde(default = "default_axis_x")]
        axis: Axis,
        #[serde(default)]
        emissive: bool,
        #[serde(default)]
        floating: bool,
    },
    CagedCore {
        name: String,
        #[serde(default)]
        group: Option<String>,
        cage_material: String,
        #[serde(default)]
        core_material: Option<String>,
        #[serde(default)]
        core_anim_slot: Option<String>,
        from: [f32; 3],
        to: [f32; 3],
        #[serde(default = "default_clearance")]
        clearance: f32,
        #[serde(default = "default_window_bars")]
        window_bars: u32,
    },
    CutoutSheet {
        name: String,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        material: Option<String>,
        #[serde(default)]
        anim_slot: Option<String>,
        #[serde(default)]
        shape: CutoutShapeKind,
        #[serde(default = "default_eight")]
        x: f32,
        y_range: [f32; 2],
        z_range: [f32; 2],
        #[serde(default)]
        rotation_axis: Option<Axis>,
        #[serde(default)]
        rotation_deg: f32,
        #[serde(default)]
        origin: Option<[f32; 3]>,
        #[serde(default)]
        emissive: bool,
        #[serde(default)]
        floating: bool,
    },
    SurfaceDecal {
        name: String,
        #[serde(default)]
        group: Option<String>,
        #[serde(default)]
        material: Option<String>,
        #[serde(default)]
        anim_slot: Option<String>,
        face: FaceDir,
        #[serde(default = "default_host_x")]
        host_x: f32,
        y_range: [f32; 2],
        z_range: [f32; 2],
        #[serde(default = "default_layer")]
        layer: u32,
        #[serde(default)]
        rotation_deg: f32,
        #[serde(default)]
        mirror_x: bool,
        #[serde(default)]
        emissive: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnimLayerSpec {
    pub slot: String,
    pub kind: AnimFxKind,
    pub palette: String,
    #[serde(default = "default_frames")]
    pub frames: u32,
    #[serde(default = "default_frametime")]
    pub frametime: u32,
    #[serde(default)]
    pub interpolate: bool,
    #[serde(default = "default_true")]
    pub emissive: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageTransform {
    pub group: String,
    #[serde(default)]
    pub axis: Option<Axis>,
    #[serde(default)]
    pub rotate_deg: f32,
    #[serde(default)]
    pub flare_deg: f32,
    #[serde(default)]
    pub pivot: Option<[f32; 3]>,
    #[serde(default)]
    pub translate: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StageSpec {
    pub name: String,
    pub transforms: Vec<StageTransform>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeaponRecipe {
    pub id: String,
    pub namespace: String,
    pub archetype: Archetype,
    #[serde(default = "default_resolution")]
    pub resolution: u32,
    #[serde(default = "default_grip_anchor")]
    pub grip_anchor: [f32; 3],
    #[serde(default)]
    pub custom_palettes: Vec<CustomPaletteSpec>,
    pub parts: Vec<PartSpec>,
    #[serde(default)]
    pub anim_layers: Vec<AnimLayerSpec>,
    #[serde(default)]
    pub stages: Vec<StageSpec>,
}

fn is_valid_ident(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub fn validate_recipe(recipe: &WeaponRecipe) -> Result<(), DslError> {
    if !is_valid_ident(&recipe.id) {
        return Err(DslError::Validation(format!(
            "recipe id '{}' must be lowercase snake_case [a-z0-9_]",
            recipe.id
        )));
    }
    if !is_valid_ident(&recipe.namespace) {
        return Err(DslError::Validation(format!(
            "recipe namespace '{}' must be lowercase snake_case [a-z0-9_]",
            recipe.namespace
        )));
    }
    if !matches!(recipe.resolution, 16 | 32 | 64 | 128) {
        return Err(DslError::Validation(format!(
            "resolution {} must be one of 16, 32, 64, 128",
            recipe.resolution
        )));
    }
    if recipe.grip_anchor.iter().any(|v| !v.is_finite()) {
        return Err(DslError::Validation(
            "grip_anchor coordinates must be finite numbers".to_string(),
        ));
    }
    if recipe.parts.is_empty() {
        return Err(DslError::Validation(
            "recipe must contain at least one part".to_string(),
        ));
    }

    let mut seen_part_names = std::collections::BTreeSet::new();
    let mut defined_groups = std::collections::BTreeSet::new();
    let mut referenced_anim_slots = Vec::<(String, String)>::new();

    let check_finite = |label: &str, vals: &[f32]| -> Result<(), DslError> {
        if vals.iter().any(|v| !v.is_finite()) {
            Err(DslError::Validation(format!(
                "part '{label}' contains non-finite (NaN/inf) coordinate or dimension"
            )))
        } else {
            Ok(())
        }
    };

    for part in &recipe.parts {
        let (pname, pgroup) = match part {
            PartSpec::Box { name, group, .. }
            | PartSpec::Shaft { name, group, .. }
            | PartSpec::TaperedBlade { name, group, .. }
            | PartSpec::SweptHorn { name, group, .. }
            | PartSpec::BevelDiamond { name, group, .. }
            | PartSpec::CagedCore { name, group, .. }
            | PartSpec::CutoutSheet { name, group, .. }
            | PartSpec::SurfaceDecal { name, group, .. } => (name.as_str(), group.as_ref()),
        };
        if !seen_part_names.insert(pname.to_string()) {
            return Err(DslError::Validation(format!(
                "duplicate part name '{pname}'"
            )));
        }
        if let Some(g) = pgroup {
            defined_groups.insert(g.clone());
        }

        match part {
            PartSpec::Box {
                name,
                from,
                to,
                rotation_deg,
                origin,
                ..
            } => {
                check_finite(name, from)?;
                check_finite(name, to)?;
                check_finite(name, &[*rotation_deg])?;
                if let Some(o) = origin {
                    check_finite(name, o)?;
                }
                if !is_legal_java_angle(*rotation_deg) {
                    return Err(DslError::Validation(format!(
                        "part '{name}' has illegal Java rotation angle {rotation_deg}; allowed: -45, -22.5, 0, 22.5, 45"
                    )));
                }
                for a in 0..3 {
                    if to[a] < from[a] {
                        return Err(DslError::Validation(format!(
                            "part '{name}' has inverted bounds on axis {a}"
                        )));
                    }
                }
            }
            PartSpec::Shaft {
                name,
                from_y,
                to_y,
                center_xz,
                width,
                depth,
                ..
            } => {
                check_finite(name, &[*from_y, *to_y, center_xz[0], center_xz[1], *width, *depth])?;
                if to_y <= from_y || *width <= 0.0 || *depth <= 0.0 {
                    return Err(DslError::Validation(format!(
                        "shaft '{name}' must have positive length, width, and depth"
                    )));
                }
            }
            PartSpec::TaperedBlade {
                name,
                from_y,
                to_y,
                center_x,
                center_z,
                curve_z,
                base_width,
                tip_width,
                thickness,
                split_gap,
                segments,
                ..
            } => {
                check_finite(
                    name,
                    &[
                        *from_y,
                        *to_y,
                        *center_x,
                        *center_z,
                        *curve_z,
                        *base_width,
                        *tip_width,
                        *thickness,
                        *split_gap,
                    ],
                )?;
                if to_y <= from_y
                    || *base_width <= 0.0
                    || *tip_width <= 0.0
                    || *thickness <= 0.0
                    || *segments == 0
                {
                    return Err(DslError::Validation(format!(
                        "tapered_blade '{name}' has invalid dimensions or 0 segments"
                    )));
                }
            }
            PartSpec::SweptHorn {
                name,
                origin_y,
                center_x,
                center_z,
                z_start_offset,
                span,
                thickness,
                height,
                sweep_deg,
                ..
            } => {
                check_finite(
                    name,
                    &[
                        *origin_y,
                        *center_x,
                        *center_z,
                        *z_start_offset,
                        *span,
                        *thickness,
                        *height,
                        *sweep_deg,
                    ],
                )?;
                if *span <= 0.0 || *thickness <= 0.0 || *height <= 0.0 {
                    return Err(DslError::Validation(format!(
                        "swept_horn '{name}' must have positive span, thickness, and height"
                    )));
                }
                if !is_legal_java_angle(*sweep_deg) {
                    return Err(DslError::Validation(format!(
                        "swept_horn '{name}' sweep_deg {sweep_deg} must be one of -45, -22.5, 0, 22.5, 45"
                    )));
                }
            }
            PartSpec::BevelDiamond {
                name,
                center,
                size,
                angle_deg,
                ..
            } => {
                check_finite(name, center)?;
                check_finite(name, size)?;
                check_finite(name, &[*angle_deg])?;
                if size.iter().any(|&v| v <= 0.0) || !is_legal_java_angle(*angle_deg) {
                    return Err(DslError::Validation(format!(
                        "bevel_diamond '{name}' must have positive size and legal Java angle"
                    )));
                }
            }
            PartSpec::CagedCore {
                name,
                from,
                to,
                clearance,
                core_material,
                core_anim_slot,
                ..
            } => {
                check_finite(name, from)?;
                check_finite(name, to)?;
                check_finite(name, &[*clearance])?;
                if *clearance <= 0.0 {
                    return Err(DslError::Validation(format!(
                        "caged_core '{name}' clearance must be > 0"
                    )));
                }
                for a in 0..3 {
                    if to[a] - from[a] <= clearance * 2.0 {
                        return Err(DslError::Validation(format!(
                            "caged_core '{name}' outer size on axis {a} is too small for clearance {clearance}"
                        )));
                    }
                }
                if core_material.is_none() && core_anim_slot.is_none() {
                    return Err(DslError::Validation(format!(
                        "caged_core '{name}' requires either core_material or core_anim_slot"
                    )));
                }
                if let Some(s) = core_anim_slot {
                    referenced_anim_slots.push((name.clone(), s.clone()));
                }
            }
            PartSpec::CutoutSheet {
                name,
                material,
                anim_slot,
                x,
                y_range,
                z_range,
                rotation_deg,
                origin,
                ..
            } => {
                check_finite(name, &[*x, y_range[0], y_range[1], z_range[0], z_range[1], *rotation_deg])?;
                if let Some(o) = origin {
                    check_finite(name, o)?;
                }
                if material.is_none() && anim_slot.is_none() {
                    return Err(DslError::Validation(format!(
                        "cutout_sheet '{name}' requires material or anim_slot"
                    )));
                }
                if let Some(s) = anim_slot {
                    referenced_anim_slots.push((name.clone(), s.clone()));
                }
                if y_range[1] <= y_range[0] || z_range[1] <= z_range[0] {
                    return Err(DslError::Validation(format!(
                        "cutout_sheet '{name}' has invalid y_range or z_range"
                    )));
                }
                if !is_legal_java_angle(*rotation_deg) {
                    return Err(DslError::Validation(format!(
                        "cutout_sheet '{name}' has illegal Java angle {rotation_deg}"
                    )));
                }
            }
            PartSpec::SurfaceDecal {
                name,
                material,
                anim_slot,
                host_x,
                y_range,
                z_range,
                layer,
                rotation_deg,
                ..
            } => {
                check_finite(name, &[*host_x, y_range[0], y_range[1], z_range[0], z_range[1], *rotation_deg])?;
                if material.is_none() && anim_slot.is_none() {
                    return Err(DslError::Validation(format!(
                        "surface_decal '{name}' requires material or anim_slot"
                    )));
                }
                if let Some(s) = anim_slot {
                    referenced_anim_slots.push((name.clone(), s.clone()));
                }
                if *layer == 0 || y_range[1] <= y_range[0] || z_range[1] <= z_range[0] {
                    return Err(DslError::Validation(format!(
                        "surface_decal '{name}' requires layer >= 1 and valid ranges"
                    )));
                }
                if !is_legal_java_angle(*rotation_deg) {
                    return Err(DslError::Validation(format!(
                        "surface_decal '{name}' has illegal Java angle {rotation_deg}"
                    )));
                }
            }
        }
    }

    let mut defined_anim_slots = std::collections::BTreeSet::new();
    for anim in &recipe.anim_layers {
        if anim.slot == "0" || anim.slot == "particle" || anim.slot.is_empty() {
            return Err(DslError::Validation(format!(
                "anim_layer slot '{}' cannot overwrite '0' or 'particle'",
                anim.slot
            )));
        }
        if !defined_anim_slots.insert(anim.slot.clone()) {
            return Err(DslError::Validation(format!(
                "duplicate anim_layer slot '{}'",
                anim.slot
            )));
        }
        if anim.frames < 2 || anim.frametime == 0 {
            return Err(DslError::Validation(format!(
                "anim_layer '{}' must have frames >= 2 and frametime >= 1",
                anim.slot
            )));
        }
    }

    for (part_name, slot) in referenced_anim_slots {
        if !defined_anim_slots.contains(&slot) {
            return Err(DslError::Validation(format!(
                "part '{part_name}' references undefined anim_slot '{slot}'"
            )));
        }
    }

    let mut seen_stages = std::collections::BTreeSet::new();
    for stage in &recipe.stages {
        if !is_valid_ident(&stage.name) || stage.name == "idle" {
            return Err(DslError::Validation(format!(
                "stage name '{}' must be snake_case and not 'idle'",
                stage.name
            )));
        }
        if !seen_stages.insert(stage.name.clone()) {
            return Err(DslError::Validation(format!(
                "duplicate stage name '{}'",
                stage.name
            )));
        }
        for tr in &stage.transforms {
            if !defined_groups.contains(&tr.group) {
                return Err(DslError::Validation(format!(
                    "stage '{}' references undefined group '{}'",
                    stage.name, tr.group
                )));
            }
            if tr.translate.iter().any(|v| !v.is_finite())
                || !tr.rotate_deg.is_finite()
                || !tr.flare_deg.is_finite()
                || tr.pivot.map(|p| p.iter().any(|v| !v.is_finite())).unwrap_or(false)
            {
                return Err(DslError::Validation(format!(
                    "stage '{}' group '{}' contains non-finite numbers",
                    stage.name, tr.group
                )));
            }
            if !is_legal_java_angle(tr.rotate_deg) || !is_legal_java_angle(tr.flare_deg) {
                return Err(DslError::Validation(format!(
                    "stage '{}' group '{}' rotate_deg/flare_deg must be legal Java angles",
                    stage.name, tr.group
                )));
            }
        }
    }

    Ok(())
}

pub fn parse_recipe_toml(input: &str) -> Result<WeaponRecipe, DslError> {
    let recipe: WeaponRecipe = toml::from_str(input)?;
    validate_recipe(&recipe)?;
    Ok(recipe)
}

pub fn parse_recipe_json(input: &str) -> Result<WeaponRecipe, DslError> {
    let recipe: WeaponRecipe = serde_json::from_str(input)?;
    validate_recipe(&recipe)?;
    Ok(recipe)
}
