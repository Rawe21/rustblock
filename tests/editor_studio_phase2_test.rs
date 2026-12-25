use rustblock::editor::execute;
use rustblock::gates::validate_weapon;
use rustblock::import::import_bbmodel;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

fn fresh_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rustblock_phase2_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn cutout_pair_attach_decal_and_paint_mask_with_anti_jag() {
    let dir = fresh_dir("cutouts");
    let proj = dir.join("halberd.rustblock");
    let out = execute(
        &proj,
        &[
            json!({"op": "new", "id": "cutout_halberd", "namespace": "studio", "archetype": "axe", "size": 64}),
            json!({"op": "cube", "name": "haft", "group": "shaft", "from": [7.5, -4.0, 7.5], "to": [8.5, 16.0, 8.5]}),
            json!({
                "op": "cutout_pair",
                "name": "crescent_wing",
                "group": "head",
                "x": 8.0,
                "y_range": [8.0, 14.0],
                "z_range": [4.0, 8.0],
                "separation": 0.05
            }),
            json!({
                "op": "attach_decal",
                "name": "socket_crest",
                "group": "head",
                "host_x": 7.5,
                "side": "west",
                "y_range": [10.0, 13.0],
                "z_range": [7.0, 9.0],
                "layer": 1,
                "mirror_x": true
            }),
            json!({"op": "unwrap", "density": 2.0}),
            json!({"op": "ramp", "name": "steel", "colors": ["1c2230", "485b75", "b8cce0", "f4fbff"]}),
            json!({
                "op": "paint_mask",
                "select": "crescent_wing_west",
                "ramp": "steel",
                "anti_jag": true,
                "rows": [
                    "........",
                    "..32....",
                    "..321...",
                    "..3210..",
                    "..3210..",
                    "..3210..",
                    "..3210..",
                    "..3210..",
                    "..3210..",
                    "..321...",
                    "..32....",
                    "........"
                ]
            }),
            json!({"op": "auto_display"}),
            json!({"op": "validate"}),
        ],
    )
    .expect("cutout_pair + attach_decal + paint_mask succeeds");

    let results = out["results"].as_array().unwrap();
    let val = results.last().unwrap();
    assert_eq!(
        val["passed"], true,
        "cutout weapon must pass strict validation: {val}"
    );
    assert_eq!(val["error_count"], 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn non_destructive_texture_layers_visibility_opacity_and_merge() {
    let dir = fresh_dir("layers");
    let proj = dir.join("layered.rustblock");
    let preview_vis = dir.join("with_patina.png");
    let preview_hidden = dir.join("without_patina.png");

    execute(
        &proj,
        &[
            json!({"op": "new", "id": "layered_blade", "size": 32}),
            json!({"op": "cube", "name": "plate", "from": [7.5, 0.0, 6.0], "to": [8.5, 4.0, 10.0]}),
            json!({"op": "unwrap", "density": 2.0}),
            json!({"op": "layer_new", "name": "base_metal"}),
            json!({"op": "layer_new", "name": "patina", "opacity": 1.0}),
            json!({"op": "layer_new", "name": "rune_glow", "map": "emissive"}),
            json!({
                "op": "layer_paint",
                "layer": "base_metal",
                "select": "plate",
                "side": "west",
                "palette": {"a": "404858"},
                "rows": vec!["aaaaaaaa"; 8]
            }),
            json!({
                "op": "layer_paint",
                "layer": "patina",
                "select": "plate",
                "side": "west",
                "palette": {"g": "28a088"},
                "rows": [
                    "........",
                    "..gggg..",
                    "..gggg..",
                    "..gggg..",
                    "..gggg..",
                    "..gggg..",
                    "..gggg..",
                    "........"
                ]
            }),
            json!({"op": "texture_preview", "path": preview_vis}),
        ],
    )
    .expect("create and paint layers");

    // Hide patina layer and confirm texture preview changes back to pure base_metal
    execute(
        &proj,
        &[
            json!({"op": "layer_set", "name": "patina", "visible": false}),
            json!({"op": "texture_preview", "path": preview_hidden}),
        ],
    )
    .expect("hide patina layer");

    let img_vis = image::open(&preview_vis).unwrap().to_rgba8();
    let img_hid = image::open(&preview_hidden).unwrap().to_rgba8();
    assert_ne!(
        img_vis.as_raw(),
        img_hid.as_raw(),
        "hiding patina layer must visibly remove its pixels without destroying base_metal"
    );

    // Re-enable patina at 50% opacity and merge all layers
    let merged = execute(
        &proj,
        &[
            json!({"op": "layer_set", "name": "patina", "visible": true, "opacity": 0.5}),
            json!({"op": "layer_merge"}),
            json!({"op": "layer_list"}),
        ],
    )
    .expect("merge layers");
    let layers_after = merged["results"].as_array().unwrap().last().unwrap();
    assert_eq!(layers_after.as_array().unwrap().len(), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn native_animated_layers_frame_painting_onion_skin_and_export() {
    let dir = fresh_dir("anim");
    let proj = dir.join("flame_sword.rustblock");
    let onion = dir.join("onion.png");
    let strip_png = dir.join("anim_strip.png");
    let anim_gif = dir.join("anim.gif");
    let exp_dir = dir.join("exported");

    execute(
        &proj,
        &[
            json!({"op": "new", "id": "ember_edge", "namespace": "studio", "size": 32}),
            json!({"op": "cube", "name": "blade", "from": [7.5, 0.0, 7.0], "to": [8.5, 14.0, 9.0]}),
            json!({"op": "unwrap", "density": 1.0}),
            json!({
                "op": "anim_layer",
                "slot": "1",
                "frames": 4,
                "size": 8,
                "frametime": 2,
                "emissive": true
            }),
            json!({
                "op": "paint_frame",
                "slot": "1",
                "frame": 0,
                "palette": {"f": "ff9e24", "c": "fff9c4"},
                "rows": [
                    "........",
                    "...cc...",
                    "..fccf..",
                    "..ffff..",
                    "...ff...",
                    "........",
                    "........",
                    "........"
                ]
            }),
            json!({"op": "duplicate_frame", "slot": "1", "from": 0, "to": 1}),
            json!({
                "op": "paint_frame",
                "slot": "1",
                "frame": 1,
                "x": 2,
                "y": 0,
                "palette": {"c": "fff9c4"},
                "rows": ["cc"]
            }),
            json!({"op": "timeline", "slot": "1", "frametime": 3, "interpolate": true}),
            json!({"op": "onion_skin", "slot": "1", "frame": 1, "path": onion, "scale": 4}),
            json!({
                "op": "cutout_pair",
                "name": "flame_aura",
                "x": 8.0,
                "y_range": [2.0, 14.0],
                "z_range": [5.5, 10.5],
                "texture": "#1"
            }),
            json!({"op": "auto_display"}),
            json!({"op": "preview_animation", "path": strip_png, "size": 128}),
            json!({"op": "preview_animation", "path": anim_gif, "size": 128}),
            json!({"op": "export", "dir": exp_dir}),
        ],
    )
    .expect("native animated layer workflow succeeds");

    assert!(onion.exists());
    assert!(strip_png.exists());
    assert!(anim_gif.exists());
    let mcmeta = exp_dir.join("resourcepack/assets/studio/textures/item/ember_edge_anim1.png.mcmeta");
    assert!(mcmeta.exists(), "must export .png.mcmeta for native animated layer");
    let mcmeta_json: Value = serde_json::from_str(&fs::read_to_string(&mcmeta).unwrap()).unwrap();
    assert_eq!(mcmeta_json["animation"]["frametime"], 3);
    assert_eq!(mcmeta_json["animation"]["interpolate"], true);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn native_multi_stage_editing_transform_visibility_and_export() {
    let dir = fresh_dir("stages");
    let proj = dir.join("morph_blade.rustblock");
    let stage_png = dir.join("awakened.png");
    let all_stages_png = dir.join("all_stages.png");
    let exp_dir = dir.join("exported");

    execute(
        &proj,
        &[
            json!({"op": "new", "id": "morph_blade", "namespace": "studio", "size": 64}),
            json!({"op": "cube", "name": "core", "group": "blade", "from": [7.5, 0.0, 7.0], "to": [8.5, 16.0, 9.0]}),
            json!({"op": "part", "name": "wing_north", "group": "wings", "pivot": [8.0, 4.0, 7.0], "anchor": [0.5, 0.5, 1.0], "size": [1.0, 1.2, 3.0], "angle": 22.5, "axis": "x"}),
            json!({"op": "part", "name": "wing_south", "group": "wings", "pivot": [8.0, 4.0, 9.0], "anchor": [0.5, 0.5, 0.0], "size": [1.0, 1.2, 3.0], "angle": -22.5, "axis": "x"}),
            json!({"op": "cutout_pair", "name": "burst", "group": "fx", "x": 8.0, "y_range": [4.0, 18.0], "z_range": [5.0, 11.0]}),
            json!({"op": "unwrap", "density": 2.0}),
            json!({"op": "fix_zfight"}),
            json!({"op": "auto_display"}),
            json!({"op": "stage_new", "name": "awakened"}),
            json!({"op": "stage_transform", "stage": "awakened", "select": "@wings", "flare_deg": 22.5, "by": [0.0, 0.5, 0.0]}),
            json!({"op": "stage_visibility", "stage": "awakened", "select": "@fx", "visible": false}),
            json!({"op": "preview_stage", "stage": "awakened", "path": stage_png, "size": 160}),
            json!({"op": "preview_stage", "stage": "all", "path": all_stages_png, "size": 160}),
            json!({"op": "export", "dir": exp_dir}),
        ],
    )
    .expect("native multi-stage workflow succeeds");

    assert!(stage_png.exists());
    assert!(all_stages_png.exists());
    let stage_json = exp_dir.join("resourcepack/assets/studio/models/item/morph_blade_awakened.json");
    assert!(stage_json.exists(), "awakened stage model JSON must be exported");
    let item_def = exp_dir.join("resourcepack/assets/studio/items/morph_blade.json");
    let item_val: Value = serde_json::from_str(&fs::read_to_string(&item_def).unwrap()).unwrap();
    assert_eq!(item_val["model"]["type"], "minecraft:range_dispatch");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn geometry_aware_fix_zfight_display_repair_and_artistic_review() {
    let dir = fresh_dir("repair");
    let proj = dir.join("zfight_proj.rustblock");

    // 1. Create two overlapping coplanar boxes (same X=[7.5, 8.5]) -> validate fails -> fix_zfight fixes it!
    let res = execute(
        &proj,
        &[
            json!({"op": "new", "id": "repair_test", "size": 64}),
            json!({"op": "cube", "name": "base_bar", "from": [7.5, 0.0, 6.5], "to": [8.5, 12.0, 9.5]}),
            json!({"op": "part", "name": "angled_bar", "pivot": [8.0, 10.0, 8.0], "size": [1.0, 8.0, 3.0], "angle": 22.5, "axis": "x"}),
            json!({"op": "unwrap", "density": 2.0}),
            json!({"op": "validate"}),
            json!({"op": "fix_zfight"}),
            json!({"op": "validate"}),
        ],
    )
    .expect("fix_zfight runs cleanly");

    let results = res["results"].as_array().unwrap();
    let val_before = &results[3];
    let repair_rep = &results[4];
    let val_after = &results[5];
    assert_eq!(val_before["passed"], false, "coplanar overlap must fail before fix_zfight");
    assert!(
        repair_rep["fixed_count"].as_u64().unwrap_or(0) >= 1,
        "fix_zfight must report moved elements: {repair_rep}"
    );
    assert_eq!(
        val_after["passed"], true,
        "validate must pass after fix_zfight: {val_after}"
    );

    // 2. Missing display transforms: custom gui preserved while fill_missing_display fills hand/ground/fixed!
    let disp_res = execute(
        &proj,
        &[
            json!({"op": "display", "slot": "gui", "transform": {"rotation": [90.0, 45.0, -90.0], "translation": [1.0, 2.0, 0.0], "scale": [0.77, 0.77, 0.77]}}),
            json!({"op": "validate"}),
            json!({"op": "fill_missing_display"}),
            json!({"op": "validate"}),
            json!({"op": "inspect"}),
        ],
    )
    .expect("fill_missing_display succeeds");
    let d_results = disp_res["results"].as_array().unwrap();
    let val_missing_disp = &d_results[0];
    let val_filled_disp = &d_results[2];
    let inspected = &d_results[3];
    assert!(
        val_missing_disp["violations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["message"].as_str().unwrap_or("").contains("thirdperson_righthand")),
        "missing hand display transforms must emit contextual warnings: {val_missing_disp}"
    );
    assert_eq!(
        val_filled_disp["warning_count"], 0,
        "fill_missing_display must clear missing display warnings: {val_filled_disp}"
    );
    assert!(
        (inspected["display"]["gui"]["scale"][0].as_f64().unwrap() - 0.77).abs() < 1e-4,
        "fill_missing_display must preserve artist's custom gui transform"
    );

    // 3. import_bbmodel must NOT fabricate fake identity display transforms when display is missing!
    let no_disp_bb = dir.join("no_display.bbmodel");
    fs::write(
        &no_disp_bb,
        r#"{
            "meta": {"format_version": "5.0", "model_format": "java_block", "box_uv": false},
            "name": "no_disp",
            "resolution": {"width": 16, "height": 16},
            "elements": [{
                "name": "rod", "uuid": "u-1", "from": [7.5, 0, 7.5], "to": [8.5, 12, 8.5],
                "faces": {"west": {"uv": [0, 0, 2, 12], "texture": 0}}
            }],
            "outliner": ["u-1"],
            "textures": []
        }"#,
    )
    .unwrap();
    let (imp_w, imp_p) = import_bbmodel(&no_disp_bb).unwrap();
    assert!(
        imp_w.display.is_empty(),
        "import_bbmodel must not fabricate fake identity display slots when absent"
    );
    let imp_val = validate_weapon(&imp_w, Some(&imp_p));
    assert!(
        imp_val
            .violations
            .iter()
            .any(|v| v.message.contains("gui") && v.message.contains("HIGH")),
        "missing gui display slot on imported model must emit HIGH warning: {:?}",
        imp_val.violations
    );

    // 4. artistic_review emits advisory warnings (e.g., flat surface) without failing technical validation
    let art_res = execute(
        &proj,
        &[
            json!({"op": "ramp", "name": "flat", "colors": ["556677"]}),
            json!({"op": "shade", "select": "base_bar", "ramp": "flat", "tone": 0, "strength": 0.0}),
            json!({"op": "artistic_review"}),
        ],
    )
    .expect("artistic_review succeeds");
    let review = art_res["results"].as_array().unwrap().last().unwrap();
    assert!(
        review["warnings"]
            .as_array()
            .map(|a| !a.is_empty())
            .unwrap_or(false),
        "artistic_review must flag flat single-color large face: {review}"
    );
    let _ = fs::remove_dir_all(&dir);
}
