use std::time::Instant;

use rustblock::dsl::parse_recipe_toml;
use rustblock::export::{export_bbmodel, export_resource_pack};
use rustblock::gates::validate_weapon;
use rustblock::import::{import_bbmodel, import_java_item_json};
use rustblock::paint::pack_and_paint;
use rustblock::raster::{
    render_animated_gif, render_animation_and_stages_strip, render_blueprint_svg,
    render_contact_sheet,
};
use rustblock::solver::compile_geometry;

const HERO_TOML: &str = r#"
id = "solar_claymore"
namespace = "rustblock"
archetype = "greatsword"
resolution = 64
grip_anchor = [8.0, 2.0, 8.0]

[[parts]]
kind = "shaft"
name = "grip"
group = "hilt"
material = "obsidian_leather"
from_y = -2.5
to_y = 5.0
width = 1.1
depth = 1.1
wrap_stripes = 5

[[parts]]
kind = "bevel_diamond"
name = "pommel_star"
group = "hilt"
material = "aether_cyan"
center = [8.0, -3.2, 8.0]
size = [1.5, 1.5, 1.5]
emissive = true

[[parts]]
kind = "swept_horn"
name = "crossguard"
group = "guard"
material = "royal_gold"
origin_y = 5.2
span = 4.5
thickness = 1.15
height = 1.5
sweep_deg = 22.5
mirror_z = true

[[parts]]
kind = "tapered_blade"
name = "blade"
group = "blade"
material = "dark_forged_steel"
from_y = 5.5
to_y = 27.0
base_width = 3.6
tip_width = 0.7
thickness = 0.9
segments = 4
sharp_edge = true

[[parts]]
kind = "caged_core"
name = "magma_core"
group = "blade"
cage_material = "royal_gold"
core_anim_slot = "2"
from = [7.48, 7.0, 6.6]
to = [8.52, 20.0, 9.4]
clearance = 0.25

[[parts]]
kind = "cutout_sheet"
name = "flame_aura"
group = "aura"
anim_slot = "1"
x = 8.0
y_range = [6.0, 28.0]
z_range = [4.0, 12.0]

[[anim_layers]]
slot = "1"
kind = "flame"
palette = "solar_magma"
frames = 16
frametime = 1
emissive = true

[[anim_layers]]
slot = "2"
kind = "magma_flow"
palette = "solar_magma"
frames = 16
frametime = 1
emissive = true

[[stages]]
name = "awakened"
[[stages.transforms]]
group = "guard"
axis = "x"
rotate_deg = 0.0
translate = [0.0, 0.4, 0.0]
[[stages.transforms]]
group = "aura"
translate = [0.0, 0.8, 0.0]
"#;

#[test]
fn renders_6_panel_contact_sheet_with_in_hand_arm_and_emissive_fullbright() {
    let recipe = parse_recipe_toml(HERO_TOML).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    let t0 = Instant::now();
    let sheet = render_contact_sheet(&compiled, &painted, 256);
    let elapsed = t0.elapsed();

    assert_eq!(sheet.width(), 256 * 3);
    assert_eq!(sheet.height(), 256 * 2);
    assert!(
        elapsed.as_millis() < 500,
        "software contact sheet took too long: {:?}",
        elapsed
    );

    let bg = *sheet.get_pixel(4, 250);
    // Every panel of the 3x2 grid must contain rendered weapon/arm pixels differing from background
    for row in 0..2 {
        for col in 0..3 {
            let mut non_bg = 0usize;
            for y in (row * 256 + 28)..((row + 1) * 256 - 8) {
                for x in (col * 256 + 8)..((col + 1) * 256 - 8) {
                    if *sheet.get_pixel(x, y) != bg {
                        non_bg += 1;
                    }
                }
            }
            assert!(
                non_bg > 150,
                "panel ({col}, {row}) rendered nearly blank ({non_bg} non-bg pixels)!"
            );
        }
    }

    // Verify fullbright emissive pixels exist (bright cyan/solar glint with R or B >= 230)
    let has_fullbright = sheet
        .pixels()
        .any(|p| (p[0] >= 235 && p[1] >= 220) || (p[1] >= 235 && p[2] >= 245));
    assert!(has_fullbright, "emissive core/gem pixels must render fullbright");
}

#[test]
fn renders_animation_and_stages_strip_and_svg_blueprint() {
    let recipe = parse_recipe_toml(HERO_TOML).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    let strip = render_animation_and_stages_strip(&compiled, &painted, 192);
    assert!(strip.width() >= 192 * 4);
    assert_eq!(strip.height(), 192);

    // Frame panel 0 vs frame panel 1 must differ due to animated flame/magma flipbook
    let mut frame_diff = 0usize;
    for y in 24..188 {
        for x in 8..184 {
            if strip.get_pixel(x, y) != strip.get_pixel(x + 192, y) {
                frame_diff += 1;
            }
        }
    }
    assert!(frame_diff > 20, "animation strip panels must reflect flipbook motion");

    let gif_bytes = render_animated_gif(&compiled, &painted, 128);
    assert!(gif_bytes.starts_with(b"GIF89a") || gif_bytes.starts_with(b"GIF87a"));
    assert!(gif_bytes.len() > 500);

    let svg = render_blueprint_svg(&compiled);
    assert!(svg.contains("<svg"));
    assert!(svg.contains("solar_claymore"));
    assert!(svg.contains("<rect") || svg.contains("<polygon"));
}

#[test]
fn exports_and_reimports_bbmodel_and_minecraft_resource_pack_losslessly() {
    let recipe = parse_recipe_toml(HERO_TOML).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    let tmp_dir = std::env::temp_dir().join("rustblock_test_export");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let bb_path = tmp_dir.join("solar_claymore.bbmodel");
    export_bbmodel(&compiled, &painted, &bb_path).expect("export_bbmodel succeeds");
    assert!(bb_path.exists());

    let pack_dir = tmp_dir.join("resourcepack");
    let written = export_resource_pack(&compiled, &painted, &pack_dir).expect("export_resource_pack succeeds");
    assert!(written.len() >= 7);
    assert!(pack_dir.join("assets/rustblock/models/item/solar_claymore.json").exists());
    assert!(pack_dir.join("assets/rustblock/models/item/solar_claymore_awakened.json").exists());
    assert!(pack_dir.join("assets/rustblock/items/solar_claymore.json").exists());
    assert!(pack_dir.join("assets/rustblock/textures/item/solar_claymore.png").exists());
    assert!(pack_dir.join("assets/rustblock/textures/item/solar_claymore_e.png").exists());
    assert!(pack_dir.join("assets/rustblock/textures/item/solar_claymore_anim1.png").exists());
    assert!(pack_dir.join("assets/rustblock/textures/item/solar_claymore_anim1.png.mcmeta").exists());
    assert!(pack_dir.join("assets/minecraft/optifine/emissive.properties").exists());

    // Round-trip import .bbmodel and validate
    let (re_bb, re_bb_paint) = import_bbmodel(&bb_path).expect("re-import bbmodel");
    assert_eq!(re_bb.elements.len(), compiled.elements.len());
    let rep1 = validate_weapon(&re_bb, Some(&re_bb_paint));
    assert!(rep1.passed, "re-imported bbmodel must pass gates: {:?}", rep1.violations);

    // Round-trip import Java item JSON and validate
    let json_path = pack_dir.join("assets/rustblock/models/item/solar_claymore.json");
    let (re_java, re_java_paint) =
        import_java_item_json(&json_path, Some(&pack_dir)).expect("re-import java item json");
    assert_eq!(re_java.elements.len(), compiled.elements.len());
    let rep2 = validate_weapon(&re_java, Some(&re_java_paint));
    assert!(rep2.passed, "re-imported java item JSON must pass gates: {:?}", rep2.violations);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn imports_bbmodel_and_flags_out_of_bounds_uv_defect() {
    let tmp_fixture = std::env::temp_dir().join("rustblock_oob_uv_fixture.bbmodel");
    std::fs::write(
        &tmp_fixture,
        r#"{
            "meta": { "format_version": "4.10", "model_format": "java_block", "box_uv": false },
            "name": "oob_uv_fixture",
            "resolution": { "width": 16, "height": 16 },
            "elements": [{
                "name": "blade",
                "from": [7.5, 0.0, 6.0],
                "to": [8.5, 14.0, 10.0],
                "faces": {
                    "west": { "uv": [0, 0, 4, 22], "texture": 0 },
                    "east": { "uv": [0, 0, 4, 14], "texture": 0 }
                },
                "uuid": "00000000-0000-0000-0000-000000000001"
            }],
            "outliner": ["00000000-0000-0000-0000-000000000001"],
            "textures": []
        }"#,
    )
    .unwrap();
    let (fix_w, fix_p) = import_bbmodel(&tmp_fixture).expect("loads synthetic oob uv fixture");
    let fix_rep = validate_weapon(&fix_w, Some(&fix_p));
    let _ = std::fs::remove_file(&tmp_fixture);
    assert!(!fix_rep.passed, "UV=22 on 16x16 .bbmodel must fail validation");
    assert!(fix_rep.violations.iter().any(|v| v.gate == "uv_and_antislop"));
}

#[test]
fn imports_java_item_texture_nested_in_subfolder_automatically() {
    let tmp = std::env::temp_dir().join("rustblock_nested_tex_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let models_dir = tmp.join("assets/naz/models");
    let nested_tex_dir = tmp.join("assets/naz/textures/weapons/sub");
    std::fs::create_dir_all(&models_dir).unwrap();
    std::fs::create_dir_all(&nested_tex_dir).unwrap();

    // Save a vivid red 16x16 PNG inside a nested subfolder that doesn't match the flat "naz:great_sword" path
    let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([220, 30, 45, 255]));
    img.save(nested_tex_dir.join("great_sword.png")).unwrap();

    let json_path = models_dir.join("great_sword.json");
    std::fs::write(
        &json_path,
        r##"{
            "textures": { "0": "naz:great_sword" },
            "elements": [{
                "from": [7, 0, 7],
                "to": [9, 10, 9],
                "faces": { "west": { "uv": [0, 0, 4, 10], "texture": "#0" } }
            }]
        }"##,
    )
    .unwrap();

    let (_, painted) = import_java_item_json(&json_path, None).unwrap();
    assert_eq!(
        painted.base_png.get_pixel(0, 0).0,
        [220, 30, 45, 255],
        "must locate great_sword.png inside nested textures subfolder instead of grey fallback"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

