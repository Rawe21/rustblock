use rustblock::dsl::{
    parse_recipe_json, parse_recipe_toml, AnimFxKind, Archetype, DslError, PartSpec,
};
use rustblock::model::Axis;

const SAMPLE_RECIPE_TOML: &str = r#"
id = "magma_greatsword"
namespace = "rustblock"
archetype = "greatsword"
resolution = 64
grip_anchor = [8.0, 2.0, 8.0]

[[parts]]
kind = "shaft"
name = "grip"
group = "hilt"
material = "obsidian_leather"
axis = "y"
from_y = -2.5
to_y = 5.0
width = 1.1
depth = 1.1
wrap_stripes = 5

[[parts]]
kind = "swept_horn"
name = "guard_wing"
group = "guard_wings"
material = "royal_gold"
origin_y = 5.5
span = 5.0
thickness = 1.1
height = 1.6
sweep_deg = 22.5
mirror_z = true

[[parts]]
kind = "tapered_blade"
name = "outer_blade"
group = "blade"
material = "dark_forged_steel"
from_y = 6.0
to_y = 27.5
base_width = 3.8
tip_width = 0.5
thickness = 0.9
segments = 4
sharp_edge = true

[[parts]]
kind = "caged_core"
name = "lava_cage"
group = "blade"
cage_material = "dark_forged_steel"
core_anim_slot = "2"
from = [7.5, 7.0, 6.4]
to = [8.5, 21.0, 9.6]
clearance = 0.25
window_bars = 3

[[parts]]
kind = "cutout_sheet"
name = "flame_aura"
group = "aura"
anim_slot = "1"
x = 8.0
y_range = [6.0, 28.5]
z_range = [4.0, 12.0]

[[parts]]
kind = "surface_decal"
name = "guard_gem_filigree"
group = "hilt"
material = "royal_gold"
face = "west"
host_x = 7.45
y_range = [4.8, 6.4]
z_range = [6.8, 9.2]
layer = 1
mirror_x = true

[[anim_layers]]
slot = "1"
kind = "flame"
palette = "solar_magma"
frames = 20
frametime = 1
emissive = true

[[anim_layers]]
slot = "2"
kind = "magma_flow"
palette = "solar_magma"
frames = 20
frametime = 1
emissive = true

[[stages]]
name = "charging"
[[stages.transforms]]
group = "guard_wings"
axis = "x"
rotate_deg = 22.5
pivot = [8.0, 5.5, 8.0]

[[stages]]
name = "awakened"
[[stages.transforms]]
group = "guard_wings"
axis = "x"
rotate_deg = 45.0
pivot = [8.0, 5.5, 8.0]
[[stages.transforms]]
group = "aura"
translate = [0.0, 1.0, 0.0]
"#;

#[test]
fn parses_complete_toml_weapon_recipe_with_parts_anim_and_stages() {
    let recipe = parse_recipe_toml(SAMPLE_RECIPE_TOML).expect("valid TOML recipe should parse");
    assert_eq!(recipe.id, "magma_greatsword");
    assert_eq!(recipe.namespace, "rustblock");
    assert_eq!(recipe.archetype, Archetype::Greatsword);
    assert_eq!(recipe.resolution, 64);
    assert_eq!(recipe.grip_anchor, [8.0, 2.0, 8.0]);
    assert_eq!(recipe.parts.len(), 6);
    assert!(matches!(recipe.parts[0], PartSpec::Shaft { wrap_stripes: 5, .. }));
    assert!(matches!(recipe.parts[2], PartSpec::TaperedBlade { segments: 4, sharp_edge: true, .. }));
    assert_eq!(recipe.anim_layers.len(), 2);
    assert_eq!(recipe.anim_layers[0].kind, AnimFxKind::Flame);
    assert_eq!(recipe.anim_layers[1].kind, AnimFxKind::MagmaFlow);
    assert_eq!(recipe.stages.len(), 2);
    assert_eq!(recipe.stages[0].name, "charging");
    assert_eq!(recipe.stages[0].transforms[0].axis, Some(Axis::X));
}

#[test]
fn rejects_unknown_java_illegal_custom_angle_or_empty_parts() {
    let empty_toml = r#"
        id = "bad_sword"
        namespace = "rustblock"
        archetype = "greatsword"
        parts = []
    "#;
    let err = parse_recipe_toml(empty_toml).expect_err("empty parts must fail");
    assert!(matches!(err, DslError::Validation(_)));

    let bad_angle_toml = r#"
        id = "bad_angle"
        namespace = "rustblock"
        archetype = "dagger"
        [[parts]]
        kind = "box"
        name = "crooked"
        material = "dark_forged_steel"
        from = [7.5, 0.0, 7.5]
        to = [8.5, 6.0, 8.5]
        rotation_axis = "x"
        rotation_deg = 33.0
        origin = [8.0, 0.0, 8.0]
    "#;
    let err2 = parse_recipe_toml(bad_angle_toml).expect_err("33 deg Java item rotation must fail");
    assert!(matches!(err2, DslError::Validation(_)));

    let bad_id_toml = r#"
        id = "Bad Uppercase!"
        namespace = "rustblock"
        archetype = "dagger"
        [[parts]]
        kind = "box"
        name = "core"
        material = "dark_forged_steel"
        from = [7.5, 0.0, 7.5]
        to = [8.5, 6.0, 8.5]
    "#;
    let err3 = parse_recipe_toml(bad_id_toml).expect_err("invalid id must fail");
    assert!(matches!(err3, DslError::Validation(_)));
}

#[test]
fn parses_equivalent_json_recipe() {
    let from_toml = parse_recipe_toml(SAMPLE_RECIPE_TOML).unwrap();
    let as_json = serde_json::to_string(&from_toml).unwrap();
    let from_json = parse_recipe_json(&as_json).expect("JSON recipe must parse identically");
    assert_eq!(from_toml, from_json);
}
