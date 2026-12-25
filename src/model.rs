use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::dsl::{Archetype, CutoutShapeKind};

pub const LEGAL_JAVA_ANGLES: [f32; 5] = [-45.0, -22.5, 0.0, 22.5, 45.0];

pub fn snap_legal_java_angle(deg: f32) -> Option<f32> {
    for candidate in LEGAL_JAVA_ANGLES {
        if (deg - candidate).abs() < 1e-3 {
            return Some(candidate);
        }
    }
    None
}

pub fn is_legal_java_angle(deg: f32) -> bool {
    snap_legal_java_angle(deg).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FaceDir {
    North,
    East,
    South,
    West,
    Up,
    Down,
}

impl FaceDir {
    pub const ALL: [FaceDir; 6] = [
        FaceDir::North,
        FaceDir::East,
        FaceDir::South,
        FaceDir::West,
        FaceDir::Up,
        FaceDir::Down,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            FaceDir::North => "north",
            FaceDir::East => "east",
            FaceDir::South => "south",
            FaceDir::West => "west",
            FaceDir::Up => "up",
            FaceDir::Down => "down",
        }
    }

    pub fn opposite(self) -> FaceDir {
        match self {
            FaceDir::North => FaceDir::South,
            FaceDir::South => FaceDir::North,
            FaceDir::East => FaceDir::West,
            FaceDir::West => FaceDir::East,
            FaceDir::Up => FaceDir::Down,
            FaceDir::Down => FaceDir::Up,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementRotation {
    pub angle: f32,
    pub axis: Axis,
    pub origin: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceUv {
    pub uv: [f32; 4],
    pub texture: String,
    #[serde(default)]
    pub rotation: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror_group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum SurfaceRole {
    SolidMetal {
        material: String,
        sharp_edge: bool,
        bevel: bool,
        emissive: bool,
    },
    GripWrap {
        material: String,
        stripes: u32,
    },
    OpenworkCage {
        material: String,
        window_bars: u32,
    },
    GemFacet {
        material: String,
        emissive: bool,
    },
    CutoutSilhouette {
        material: String,
        shape: CutoutShapeKind,
        emissive: bool,
    },
    AnimatedLayer {
        slot: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelElement {
    pub uuid: String,
    pub name: String,
    pub group: Option<String>,
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub rotation: Option<ElementRotation>,
    pub faces: BTreeMap<FaceDir, FaceUv>,
    pub role: SurfaceRole,
    #[serde(default)]
    pub floating: bool,
    #[serde(default)]
    pub cage_pair_id: Option<String>,
    #[serde(default)]
    pub illegal_multi_axis: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupNode {
    pub uuid: String,
    pub name: String,
    pub origin: [f32; 3],
    pub parent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DisplayTransform {
    #[serde(default)]
    pub rotation: [f32; 3],
    #[serde(default)]
    pub translation: [f32; 3],
    pub scale: [f32; 3],
}

pub type DisplayMap = BTreeMap<String, DisplayTransform>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StagePoseModel {
    pub name: String,
    pub elements: Vec<ModelElement>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledWeapon {
    pub id: String,
    pub namespace: String,
    pub archetype: Archetype,
    pub resolution: u32,
    pub grip_anchor: [f32; 3],
    pub gui_light: String,
    pub groups: Vec<GroupNode>,
    pub elements: Vec<ModelElement>,
    pub stages: Vec<StagePoseModel>,
    pub display: DisplayMap,
    pub textures: BTreeMap<String, String>,
}
