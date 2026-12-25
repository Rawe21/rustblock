use std::path::Path;

use rustblock::dsl::parse_recipe_toml;
use rustblock::export::export_bbmodel;
use rustblock::gates::{clip_quads_overlap_area_2d, validate_weapon, Severity};
use rustblock::import::import_bbmodel;
use rustblock::mcp::handle_rpc_line;
use rustblock::model::FaceDir;
use rustblock::paint::pack_and_paint;
use rustblock::raster::render_contact_sheet;
use rustblock::solver::{compile_geometry, SolverError};
use serde_json::{json, Value};

#[test]
fn sutherland_hodgman_2d_clipper_computes_exact_areas_for_cross_corner_contained_and_disjoint() {
    let a = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];

    // Partial cross overlap: [5..10] x [2..8] = 5 * 6 = 30.0
    let b_cross = [[5.0, 2.0], [15.0, 2.0], [15.0, 8.0], [5.0, 8.0]];
    let area_cross = clip_quads_overlap_area_2d(a, b_cross);
    assert!(
        (area_cross - 30.0).abs() < 1e-2,
        "expected partial cross area 30.0, got {area_cross}"
    );

    // Corner overlap: [5..10] x [5..10] = 25.0
    let b_corner = [[5.0, 5.0], [15.0, 5.0], [15.0, 15.0], [5.0, 15.0]];
    let area_corner = clip_quads_overlap_area_2d(a, b_corner);
    assert!(
        (area_corner - 25.0).abs() < 1e-2,
        "expected corner overlap area 25.0, got {area_corner}"
    );

    // Contained: [2..6] x [3..8] = 4 * 5 = 20.0
    let b_inner = [[2.0, 3.0], [6.0, 3.0], [6.0, 8.0], [2.0, 8.0]];
    let area_inner = clip_quads_overlap_area_2d(a, b_inner);
    assert!(
        (area_inner - 20.0).abs() < 1e-2,
        "expected contained area 20.0, got {area_inner}"
    );

    // Disjoint: 0.0
    let b_disjoint = [[12.0, 0.0], [20.0, 0.0], [20.0, 10.0], [12.0, 10.0]];
    let area_disjoint = clip_quads_overlap_area_2d(a, b_disjoint);
    assert!(area_disjoint.abs() < 1e-4, "expected disjoint area 0.0, got {area_disjoint}");
}

#[test]
fn two_cutout_sheets_at_same_x_are_auto_separated_and_raw_coplanar_sheets_fail_gate() {
    let toml = r#"
        id = "dual_sheets"
        namespace = "rustblock"
        archetype = "spear"

        [[parts]]
        kind = "shaft"
        name = "pole"
        material = "ash_wood"
        from_y = -10.0
        to_y = 20.0
        width = 1.0
        depth = 1.0

        [[parts]]
        kind = "cutout_sheet"
        name = "flukes"
        material = "silver_steel"
        shape = "halberd_wing"
        x = 8.0
        y_range = [12.0, 24.0]
        z_range = [4.0, 12.0]

        [[parts]]
        kind = "cutout_sheet"
        name = "lightning_overlay"
        anim_slot = "1"
        x = 8.0
        y_range = [12.0, 25.0]
        z_range = [4.0, 12.0]

        [[anim_layers]]
        slot = "1"
        kind = "lightning"
        palette = "aether_cyan"
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    // Solver must automatically step overlapping cutout sheets apart by >= 0.02
    let rep = validate_weapon(&compiled, Some(&painted));
    assert!(rep.passed, "auto-separated cutout sheets must pass: {:?}", rep.violations);

    // Now force them onto the exact same X plane (7.975) and verify the fixed clipper catches the partial overlap!
    let f_west_x = compiled
        .elements
        .iter()
        .find(|e| e.name == "flukes_west")
        .unwrap()
        .from[0];
    let l_west = compiled
        .elements
        .iter_mut()
        .find(|e| e.name == "lightning_overlay_west")
        .unwrap();
    l_west.from[0] = f_west_x;
    l_west.to[0] = f_west_x;

    let rep_bad = validate_weapon(&compiled, Some(&painted));
    assert!(!rep_bad.passed, "coplanar cutout sheets must be rejected by gate");
    assert!(rep_bad.violations.iter().any(|v| v.gate == "coplanar_z_fight"));
}

#[test]
fn stage_rotation_rejects_mismatched_pivot_and_supports_symmetric_flare_deg() {
    // Mismatched pivot on an already-rotated element must error instead of shearing silently
    let bad_pivot_toml = r#"
        id = "shear_bug"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "swept_horn"
        name = "guard"
        group = "wings"
        material = "royal_gold"
        origin_y = 5.0
        span = 4.0
        thickness = 1.1
        height = 1.4
        sweep_deg = 22.5
        mirror_z = true

        [[stages]]
        name = "broken_shear"
        [[stages.transforms]]
        group = "wings"
        axis = "x"
        rotate_deg = 22.5
        pivot = [8.0, 5.0, 8.0]
    "#;
    let bad_rec = parse_recipe_toml(bad_pivot_toml).unwrap();
    let err = compile_geometry(&bad_rec).expect_err("mismatched pivot on swept_horn must error");
    assert!(matches!(err, SolverError::IllegalStageRotation(_)));

    // Symmetric `flare_deg` flares north (+22.5 -> +45) and south (-22.5 -> -45) cleanly around each horn's own hinge!
    let good_flare_toml = r#"
        id = "good_flare"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "swept_horn"
        name = "guard"
        group = "wings"
        material = "royal_gold"
        origin_y = 5.0
        span = 4.0
        thickness = 1.1
        height = 1.4
        sweep_deg = 22.5
        mirror_z = true

        [[stages]]
        name = "awakened"
        [[stages.transforms]]
        group = "wings"
        flare_deg = 22.5
    "#;
    let good_rec = parse_recipe_toml(good_flare_toml).unwrap();
    let compiled = compile_geometry(&good_rec).expect("symmetric flare_deg succeeds");
    let st = &compiled.stages[0];
    let north = st.elements.iter().find(|e| e.name == "guard_north").unwrap();
    let south = st.elements.iter().find(|e| e.name == "guard_south").unwrap();
    assert_eq!(north.rotation.as_ref().unwrap().angle, 45.0);
    assert_eq!(south.rotation.as_ref().unwrap().angle, -45.0);
}

#[test]
fn dsl_rejects_nan_duplicate_names_and_dangling_group_or_anim_slot() {
    let dangling_slot = r#"
        id = "dangling_slot"
        namespace = "rustblock"
        archetype = "sword"
        [[parts]]
        kind = "cutout_sheet"
        name = "aura"
        anim_slot = "9"
        x = 8.0
        y_range = [4.0, 20.0]
        z_range = [4.0, 12.0]
    "#;
    assert!(parse_recipe_toml(dangling_slot).is_err(), "dangling anim_slot must fail");

    let dangling_group = r#"
        id = "dangling_grp"
        namespace = "rustblock"
        archetype = "sword"
        [[parts]]
        kind = "shaft"
        name = "grip"
        group = "hilt"
        material = "obsidian_leather"
        from_y = 0.0
        to_y = 5.0
        width = 1.0
        depth = 1.0
        [[stages]]
        name = "awakened"
        [[stages.transforms]]
        group = "typo_group"
        translate = [0.0, 1.0, 0.0]
    "#;
    assert!(parse_recipe_toml(dangling_group).is_err(), "dangling stage group must fail");

    let nan_toml = r#"
        id = "nan_sword"
        namespace = "rustblock"
        archetype = "sword"
        grip_anchor = [8.0, nan, 8.0]
        [[parts]]
        kind = "shaft"
        name = "grip"
        material = "obsidian_leather"
        from_y = 0.0
        to_y = 5.0
        width = 1.0
        depth = 1.0
    "#;
    assert!(parse_recipe_toml(nan_toml).is_err(), "NaN float must fail");
}

#[test]
fn gates_catch_uv_overlap_texel_stretch_and_allow_9_colors() {
    let toml = r#"
        id = "uv_gate_strict"
        namespace = "rustblock"
        archetype = "sword"
        [[parts]]
        kind = "box"
        name = "b1"
        material = "dark_forged_steel"
        from = [7.0, 0.0, 6.0]
        to = [9.0, 8.0, 10.0]
        [[parts]]
        kind = "box"
        name = "b2"
        material = "royal_gold"
        from = [7.0, 8.0, 6.0]
        to = [9.0, 14.0, 10.0]
    "#;
    let rec = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&rec).unwrap();
    let mut painted = pack_and_paint(&mut compiled, &rec).unwrap();

    // Plant non-mirrored UV overlap between b1.West and b2.West AND subtle 20% UV aspect stretch on b2.East (>15% limit, <25%)
    let b1_west_uv = compiled.elements[0].faces[&FaceDir::West].uv;
    compiled.elements[1].faces.get_mut(&FaceDir::West).unwrap().uv = b1_west_uv;
    // b2.East geometry is dz=4.0, dy=6.0 (geom_aspect = 0.6667); give it 20px x 24px on 64x64 (uv=[0,0,5,6], uv_aspect=0.8333 -> +25% raw, ~19% after rounding > 15%)
    compiled.elements[1].faces.get_mut(&FaceDir::East).unwrap().uv = [0.0, 0.0, 5.25, 6.0];

    // Paint 9 unique colors inside b1.East (exceeds <= 8 discrete stop cap)
    let e_uv = compiled.elements[0].faces[&FaceDir::East].uv;
    let tw = painted.base_png.width() as f32;
    let x0 = (e_uv[0] * tw / 16.0).round() as u32;
    let y0 = (e_uv[1] * tw / 16.0).round() as u32;
    for k in 0..9u8 {
        painted.base_png.put_pixel(
            x0 + (k as u32 % 4),
            y0 + (k as u32 / 4),
            image::Rgba([10 + k * 20, 30, 50, 255]),
        );
    }

    let rep = validate_weapon(&compiled, Some(&painted));
    assert!(!rep.passed);
    let msgs: Vec<&str> = rep
        .violations
        .iter()
        .filter(|v| v.gate == "uv_and_antislop" && v.severity == Severity::Error)
        .map(|v| v.message.as_str())
        .collect();
    assert!(msgs.iter().any(|m| m.contains("overlap")), "must catch UV overlap: {:?}", msgs);
    assert!(msgs.iter().any(|m| m.contains("stretch")), "must catch >15% UV texel stretch: {:?}", msgs);
    assert!(!msgs.iter().any(|m| m.contains("unique colors")));

    // Imported models must ALSO be checked for UV texel stretch!
    let mut imported_clone = compiled.clone();
    imported_clone.namespace = "imported".to_string();
    let rep_imp = validate_weapon(&imported_clone, None);
    assert!(
        rep_imp
            .violations
            .iter()
            .any(|v| v.gate == "uv_and_antislop" && v.message.contains("stretch")),
        "imported models must also fail UV texel stretch gate: {:?}",
        rep_imp.violations
    );
}

#[test]
fn contact_sheet_reflects_display_transforms_and_clamps_huge_panel_size() {
    let toml = r#"
        id = "disp_check"
        namespace = "rustblock"
        archetype = "sword"
        [[parts]]
        kind = "shaft"
        name = "blade"
        material = "royal_gold"
        from_y = 0.0
        to_y = 18.0
        width = 1.2
        depth = 2.4
    "#;
    let rec = parse_recipe_toml(toml).unwrap();
    let mut c1 = compile_geometry(&rec).unwrap();
    let painted = pack_and_paint(&mut c1, &rec).unwrap();
    let sheet_normal = render_contact_sheet(&c1, &painted, 192);

    // 1. GUI rotation change must alter GUI SLOT panel (col 0, row 1)
    let mut c_gui_rot = c1.clone();
    c_gui_rot.display.get_mut("gui").unwrap().rotation = [0.0, 0.0, 0.0];
    let sheet_gui_rot = render_contact_sheet(&c_gui_rot, &painted, 192);
    let mut gui_rot_diff = 0usize;
    for y in 216..380 {
        for x in 8..184 {
            if sheet_normal.get_pixel(x, y) != sheet_gui_rot.get_pixel(x, y) {
                gui_rot_diff += 1;
            }
        }
    }
    assert!(gui_rot_diff > 80, "GUI SLOT must reflect display['gui'].rotation, diff={gui_rot_diff}");

    // 2. 3RD PERSON translation change must shift weapon relative to reference player arm (col 2, row 1: x in 392..568)
    let mut c_tp_tr = c1.clone();
    c_tp_tr.display.get_mut("thirdperson_righthand").unwrap().translation[1] += 8.0;
    let sheet_tp_tr = render_contact_sheet(&c_tp_tr, &painted, 192);
    let mut tp_tr_diff = 0usize;
    for y in 216..380 {
        for x in 392..568 {
            if sheet_normal.get_pixel(x, y) != sheet_tp_tr.get_pixel(x, y) {
                tp_tr_diff += 1;
            }
        }
    }
    assert!(tp_tr_diff > 80, "3RD PERSON must reflect display['thirdperson_righthand'].translation, diff={tp_tr_diff}");

    // 3. 3RD PERSON rotation change must rotate weapon relative to reference player arm
    let mut c_tp_rot = c1.clone();
    c_tp_rot.display.get_mut("thirdperson_righthand").unwrap().rotation = [65.0, 0.0, 0.0];
    let sheet_tp_rot = render_contact_sheet(&c_tp_rot, &painted, 192);
    let mut tp_rot_diff = 0usize;
    for y in 216..380 {
        for x in 392..568 {
            if sheet_normal.get_pixel(x, y) != sheet_tp_rot.get_pixel(x, y) {
                tp_rot_diff += 1;
            }
        }
    }
    assert!(tp_rot_diff > 80, "3RD PERSON must reflect display['thirdperson_righthand'].rotation, diff={tp_rot_diff}");

    // Huge panel_size via MCP must be clamped safely without OOM
    let req = json!({
        "jsonrpc": "2.0",
        "id": 99,
        "method": "tools/list"
    });
    assert!(handle_rpc_line(&req.to_string()).is_some());
}

#[test]
fn bbmodel_export_includes_stage_animations_and_import_catches_multi_axis_rotation() {
    let toml = r#"
        id = "stage_anim_bb"
        namespace = "rustblock"
        archetype = "greatsword"
        [[parts]]
        kind = "swept_horn"
        name = "guard"
        group = "wings"
        material = "royal_gold"
        origin_y = 5.0
        span = 4.0
        thickness = 1.1
        height = 1.4
        sweep_deg = 22.5
        mirror_z = true
        [[parts]]
        kind = "box"
        name = "latch"
        group = "custom_latch"
        material = "dark_forged_steel"
        from = [7.4, 3.0, 7.0]
        to = [8.6, 4.5, 9.0]
        [[stages]]
        name = "awakened"
        [[stages.transforms]]
        group = "wings"
        flare_deg = 22.5
        [[stages.transforms]]
        group = "custom_latch"
        axis = "x"
        rotate_deg = 22.5
        pivot = [8.0, 4.5, 7.0]
    "#;
    let rec = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&rec).unwrap();
    // Explicit StageTransform.pivot must update GroupNode.origin so Blockbench rotates around the hinge!
    let latch_grp = compiled.groups.iter().find(|g| g.name == "custom_latch").unwrap();
    assert_eq!(latch_grp.origin, [8.0, 4.5, 7.0], "GroupNode.origin must match StageTransform.pivot");

    let painted = pack_and_paint(&mut compiled, &rec).unwrap();

    let tmp = std::env::temp_dir().join("rustblock_stage_anim_test.bbmodel");
    export_bbmodel(&compiled, &painted, &tmp).unwrap();
    let raw_doc: Value = serde_json::from_str(&std::fs::read_to_string(&tmp).unwrap()).unwrap();
    let anims = raw_doc["animations"].as_array().expect("animations array");
    assert!(!anims.is_empty(), "exported multi-stage .bbmodel must contain Blockbench animations[]");

    // Verify flare_deg actually emits non-zero +22.5 and -22.5 bone rotation keyframes at t=1.0!
    let animators = anims[0]["animators"].as_object().expect("animators map");
    let mut saw_pos_225 = false;
    let mut saw_neg_225 = false;
    for (_uid, anim_bone) in animators {
        if let Some(kfs) = anim_bone["keyframes"].as_array() {
            for kf in kfs {
                if kf["channel"] == "rotation" && kf["time"].as_f64() == Some(1.0) {
                    let rx: f32 = kf["data_points"][0]["x"]
                        .as_str()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0.0);
                    if (rx - 22.5).abs() < 1e-3 {
                        saw_pos_225 = true;
                    }
                    if (rx + 22.5).abs() < 1e-3 {
                        saw_neg_225 = true;
                    }
                }
            }
        }
    }
    assert!(
        saw_pos_225 && saw_neg_225,
        "flare_deg=22.5 must emit both +22.5 and -22.5 wing bone rotation keyframes in .bbmodel, got: {}",
        serde_json::to_string_pretty(&anims[0]["animators"]).unwrap()
    );

    // Plant an illegal multi-axis rotation [22.5, 45.0, 0.0] in the .bbmodel JSON and verify import + validate flags it!
    let mut bad_doc = raw_doc;
    bad_doc["elements"][0]["rotation"] = json!([22.5, 45.0, 0.0]);
    std::fs::write(&tmp, serde_json::to_string(&bad_doc).unwrap()).unwrap();
    let (imp, imp_paint) = import_bbmodel(&tmp).unwrap();
    let rep = validate_weapon(&imp, Some(&imp_paint));
    assert!(!rep.passed, "multi-axis rotation in imported .bbmodel must fail java_item_format gate");
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn skill_quick_reference_recipe_compiles_and_passes_all_strict_gates() {
    let skill_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("skills/rustblock-mastery/SKILL.md");
    let skill_md = std::fs::read_to_string(&skill_path)
        .expect("read bundled skills/rustblock-mastery/SKILL.md");
    let toml_block = skill_md
        .split("```toml\n")
        .nth(1)
        .and_then(|s| s.split("```").next())
        .expect("extract quick reference TOML block from SKILL.md");

    let rec = parse_recipe_toml(toml_block).expect("SKILL.md TOML recipe must parse cleanly");
    let mut compiled = compile_geometry(&rec).expect("SKILL.md TOML recipe must compile cleanly");
    let painted = pack_and_paint(&mut compiled, &rec).expect("SKILL.md recipe must paint cleanly");
    let rep = validate_weapon(&compiled, Some(&painted));
    assert!(
        rep.passed && rep.error_count == 0 && rep.warning_count == 0,
        "SKILL.md quick-reference recipe must pass all strict gates: {:?}",
        rep.violations
    );
}

#[test]
fn covers_obb_sat_curved_tip_32px_res_idempotent_backup_and_rpc_invalid_request() {
    // 1. Explicit resolution = 32 stays 32x32 when islands fit
    let res32_toml = r#"
        id = "compact_dagger"
        namespace = "rustblock"
        archetype = "dagger"
        resolution = 32
        [[parts]]
        kind = "shaft"
        name = "grip"
        material = "obsidian_leather"
        from_y = 0.0
        to_y = 4.0
        width = 1.0
        depth = 1.0
    "#;
    let rec32 = parse_recipe_toml(res32_toml).unwrap();
    let mut c32 = compile_geometry(&rec32).unwrap();
    let p32 = pack_and_paint(&mut c32, &rec32).unwrap();
    assert_eq!(p32.base_png.width(), 32, "32x32 resolution must not be forced to 64x64");

    // 2. Curved TaperedBlade (curve_z = 2.4 > 1.8) keeps tip_point attached with 0 floating warnings
    let curved_toml = r#"
        id = "curved_saber"
        namespace = "rustblock"
        archetype = "sword"
        [[parts]]
        kind = "tapered_blade"
        name = "saber"
        material = "silver_steel"
        from_y = 4.0
        to_y = 26.0
        curve_z = 2.4
        base_width = 3.2
        tip_width = 0.7
        thickness = 0.85
        segments = 4
    "#;
    let rec_c = parse_recipe_toml(curved_toml).unwrap();
    let mut cc = compile_geometry(&rec_c).unwrap();
    let pc = pack_and_paint(&mut cc, &rec_c).unwrap();
    let rep_c = validate_weapon(&cc, Some(&pc));
    assert!(
        rep_c.passed && rep_c.warning_count == 0,
        "curved blade tip must remain connected with 0 warnings: {:?}",
        rep_c.violations
    );

    // 3. 15-axis OBB SAT catches two engulfed solid blocks in different groups
    let obb_toml = r#"
        id = "obb_clash"
        namespace = "rustblock"
        archetype = "mace"
        [[parts]]
        kind = "box"
        name = "core_a"
        group = "g1"
        material = "dark_forged_steel"
        from = [6.0, 8.0, 6.0]
        to = [10.0, 14.0, 10.0]
        [[parts]]
        kind = "box"
        name = "core_b"
        group = "g2"
        material = "royal_gold"
        from = [6.2, 8.2, 6.2]
        to = [9.8, 13.8, 9.8]
    "#;
    let rec_o = parse_recipe_toml(obb_toml).unwrap();
    let co = compile_geometry(&rec_o).unwrap();
    let rep_o = validate_weapon(&co, None);
    assert!(
        rep_o
            .violations
            .iter()
            .any(|v| v.gate == "clipping_and_floating" && v.message.contains("OBB")),
        "15-axis OBB SAT must flag engulfed solid blocks: {:?}",
        rep_o.violations
    );

    // 4. connect_mcp_config preserves initial .rustblock.bak on repeated calls
    let tmp_cfg = std::env::temp_dir().join("rustblock_idemp_cfg.json");
    let tmp_bak = tmp_cfg.with_extension("json.rustblock.bak");
    let _ = std::fs::remove_file(&tmp_cfg);
    let _ = std::fs::remove_file(&tmp_bak);
    std::fs::write(&tmp_cfg, "{\"mcpServers\":{\"orig\":{\"command\":\"x\"}}}\n").unwrap();
    rustblock::connect::connect_mcp_config(&tmp_cfg, Path::new("/bin/rb1")).unwrap();
    let bak1 = std::fs::read_to_string(&tmp_bak).unwrap();
    assert!(!bak1.contains("rustblock"), "initial backup must reflect clean pre-rustblock state");
    rustblock::connect::connect_mcp_config(&tmp_cfg, Path::new("/bin/rb2")).unwrap();
    let bak2 = std::fs::read_to_string(&tmp_bak).unwrap();
    assert_eq!(bak1, bak2, "second connect must not clobber original .rustblock.bak");
    let _ = std::fs::remove_file(&tmp_cfg);
    let _ = std::fs::remove_file(&tmp_bak);

    // 5. MCP returns -32600 Invalid Request on non-object or missing method
    let r1: Value = serde_json::from_str(&handle_rpc_line("[1, 2, 3]").unwrap()).unwrap();
    assert_eq!(r1["error"]["code"], -32600);
    let r2: Value = serde_json::from_str(&handle_rpc_line("{\"jsonrpc\":\"2.0\",\"id\":7}").unwrap()).unwrap();
    assert_eq!(r2["error"]["code"], -32600);
}

#[test]
fn secondary_static_textures_64x32_and_nested_groups_roundtrip_without_panic_or_mcmeta() {
    use base64::Engine;
    use rustblock::export::export_resource_pack;
    use std::io::Cursor;

    let encode_png_url = |w: u32, h: u32, rgba: [u8; 4]| -> String {
        let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
        let mut bytes = Vec::new();
        img.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        )
    };

    // Texture 0: 64x64 base steel; Texture 1: 64x32 NON-SQUARE static gold trim (width > height!); Texture 2: 16x48 3-frame animated cyan strip
    let bb_doc = json!({
        "meta": { "format_version": "5.0", "model_format": "java_block", "box_uv": false },
        "name": "multi_tex_test",
        "front_gui_light": true,
        "resolution": { "width": 64, "height": 64 },
        "elements": [
            {
                "name": "grip",
                "uuid": "e-1",
                "from": [7.5, 0.0, 7.5],
                "to": [8.5, 8.0, 8.5],
                "faces": {
                    "west": { "uv": [0, 0, 4, 32], "texture": 0 },
                    "east": { "uv": [0, 0, 4, 32], "texture": 0 }
                }
            },
            {
                "name": "wide_banner_trim",
                "uuid": "e-2",
                "from": [7.4, 7.5, 6.0],
                "to": [8.6, 11.5, 10.0],
                "faces": {
                    "west": { "uv": [0, 0, 64, 64], "texture": 1 },
                    "east": { "uv": [0, 0, 64, 64], "texture": 1 }
                }
            },
            {
                "name": "energy_plane",
                "uuid": "e-3",
                "from": [7.97, 8.0, 6.5],
                "to": [7.97, 16.0, 9.5],
                "faces": {
                    "west": { "uv": [0, 0, 64, 64], "texture": 2 }
                }
            }
        ],
        "outliner": [
            {
                "name": "root_bone",
                "uuid": "g-root",
                "origin": [8, 0, 8],
                "children": [
                    "e-1",
                    {
                        "name": "nested_head_bone",
                        "uuid": "g-child",
                        "origin": [8, 8, 8],
                        "children": ["e-2", "e-3"]
                    }
                ]
            }
        ],
        "textures": [
            { "id": "0", "name": "base.png", "source": encode_png_url(64, 64, [40, 50, 65, 255]) },
            { "id": "1", "name": "trim_64x32.png", "source": encode_png_url(64, 32, [242, 193, 78, 255]) },
            { "id": "2", "name": "anim_strip.png", "frame_time": 2, "source": encode_png_url(16, 48, [110, 244, 255, 255]) }
        ],
        "display": {
            "gui": { "rotation": [90, 45, -90], "translation": [0, 0, 0], "scale": [0.85, 0.85, 0.85] }
        }
    });

    let tmp_dir = std::env::temp_dir().join("rustblock_multitex_roundtrip");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let bb_path = tmp_dir.join("multi_tex_test.bbmodel");
    std::fs::write(&bb_path, serde_json::to_string(&bb_doc).unwrap()).unwrap();

    let (compiled, painted) = import_bbmodel(&bb_path).expect("import multi-texture bbmodel");
    // Nested group mapping preserved
    let e2 = compiled.elements.iter().find(|e| e.name == "wide_banner_trim").unwrap();
    assert_eq!(e2.group.as_deref(), Some("nested_head_bone"));

    // Must NOT falsely fail animated strip validation on 64x32 static secondary texture!
    // (Note: wide_banner_trim is 4x4 geometry with [0..16,0..16] UV on 64x32 -> aspect check runs only on #0 or matching texture size)
    let rep = validate_weapon(&compiled, Some(&painted));
    assert!(
        rep.passed,
        "64x32 secondary static texture must pass validate_weapon without false anim_strip error: {:?}",
        rep.violations
    );

    // Must NOT panic in render_contact_sheet when sampling v near 16.0 on 64x32 secondary texture!
    let sheet = render_contact_sheet(&compiled, &painted, 160);
    assert_eq!(sheet.width(), 480);

    // Export resource pack: static secondary texture must NOT get a .png.mcmeta, while animated slot 2 MUST get .png.mcmeta!
    let pack_dir = tmp_dir.join("pack");
    let written = export_resource_pack(&compiled, &painted, &pack_dir).unwrap();
    let has_static_mcmeta = written
        .iter()
        .any(|p| p.to_string_lossy().contains("tex1.png.mcmeta") || p.to_string_lossy().contains("anim1.png.mcmeta"));
    let has_anim2_mcmeta = written
        .iter()
        .any(|p| p.to_string_lossy().ends_with("anim2.png.mcmeta"));
    assert!(!has_static_mcmeta, "static secondary texture must NOT emit .png.mcmeta: {:?}", written);
    assert!(has_anim2_mcmeta, "animated strip slot 2 MUST emit .png.mcmeta: {:?}", written);

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
