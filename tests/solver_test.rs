use rustblock::dsl::parse_recipe_toml;
use rustblock::model::{is_legal_java_angle, FaceDir};
use rustblock::solver::{compile_geometry, element_world_quads, SolverError};

#[test]
fn tapered_blade_and_swept_horn_use_legal_angles_and_micro_step_x_strata() {
    let toml = r#"
        id = "test_greatsword"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "shaft"
        name = "grip"
        group = "hilt"
        material = "obsidian_leather"
        from_y = -2.0
        to_y = 5.5
        width = 1.1
        depth = 1.1

        [[parts]]
        kind = "swept_horn"
        name = "guard_horn"
        group = "guard"
        material = "royal_gold"
        origin_y = 5.5
        span = 4.5
        thickness = 1.1
        height = 1.4
        sweep_deg = 22.5
        mirror_z = true

        [[parts]]
        kind = "tapered_blade"
        name = "main_blade"
        group = "blade"
        material = "dark_forged_steel"
        from_y = 5.5
        to_y = 27.5
        curve_z = 1.2
        base_width = 3.6
        tip_width = 0.4
        thickness = 0.9
        segments = 4
        sharp_edge = true
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let compiled = compile_geometry(&recipe).expect("geometry should compile");

    let blade_elems: Vec<_> = compiled
        .elements
        .iter()
        .filter(|e| e.name.starts_with("main_blade"))
        .collect();
    assert!(blade_elems.len() >= 4, "should generate at least 4 blade segments + tip");

    for elem in &compiled.elements {
        if let Some(rot) = &elem.rotation {
            assert!(
                is_legal_java_angle(rot.angle),
                "element {} has illegal angle {}",
                elem.name,
                rot.angle
            );
        }
    }

    // Check consecutive blade segments have distinct X widths (micro-stepped strata) so rotated joints cannot z-fight
    for pair in blade_elems.windows(2) {
        let w0 = pair[0].to[0] - pair[0].from[0];
        let w1 = pair[1].to[0] - pair[1].from[0];
        assert!(
            (w0 - w1).abs() >= 0.019,
            "adjacent blade segments {} ({w0}) and {} ({w1}) must micro-step X thickness by >= 0.02 total",
            pair[0].name,
            pair[1].name
        );

        // Verify consecutive segments touch/overlap cleanly in world Y (no broken floating gaps)
        let q0 = element_world_quads(pair[0]);
        let q1 = element_world_quads(pair[1]);
        let max_y0 = q0
            .iter()
            .flat_map(|(_, pts)| pts.iter().map(|p| p.y))
            .fold(f32::NEG_INFINITY, f32::max);
        let min_y1 = q1
            .iter()
            .flat_map(|(_, pts)| pts.iter().map(|p| p.y))
            .fold(f32::INFINITY, f32::min);
        assert!(
            min_y1 <= max_y0 + 0.05,
            "blade segments {} (max_y={max_y0}) and {} (min_y={min_y1}) left a floating gap!",
            pair[0].name,
            pair[1].name
        );
    }
}

#[test]
fn cutout_sheet_and_surface_decal_emit_paired_single_faces_only() {
    let toml = r#"
        id = "test_cutouts"
        namespace = "rustblock"
        archetype = "spear"

        [[parts]]
        kind = "shaft"
        name = "pole"
        material = "ash_wood"
        from_y = -12.0
        to_y = 14.0
        width = 1.0
        depth = 1.0

        [[parts]]
        kind = "cutout_sheet"
        name = "halberd_wing"
        material = "dark_forged_steel"
        shape = "halberd_wing"
        x = 8.0
        y_range = [13.0, 29.0]
        z_range = [3.5, 12.5]

        [[parts]]
        kind = "surface_decal"
        name = "collar_rune"
        material = "royal_gold"
        face = "west"
        host_x = 7.5
        y_range = [12.0, 14.0]
        z_range = [7.5, 8.5]
        layer = 2
        mirror_x = true
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let compiled = compile_geometry(&recipe).unwrap();

    let west_sheet = compiled
        .elements
        .iter()
        .find(|e| e.name == "halberd_wing_west")
        .expect("west cutout plane");
    let east_sheet = compiled
        .elements
        .iter()
        .find(|e| e.name == "halberd_wing_east")
        .expect("east cutout plane");

    assert!((west_sheet.from[0] - 7.975).abs() < 1e-4);
    assert!((west_sheet.to[0] - 7.975).abs() < 1e-4);
    assert_eq!(west_sheet.faces.len(), 1);
    assert!(west_sheet.faces.contains_key(&FaceDir::West));

    assert!((east_sheet.from[0] - 8.025).abs() < 1e-4);
    assert!((east_sheet.to[0] - 8.025).abs() < 1e-4);
    assert_eq!(east_sheet.faces.len(), 1);
    assert!(east_sheet.faces.contains_key(&FaceDir::East));

    let decal_w = compiled
        .elements
        .iter()
        .find(|e| e.name == "collar_rune")
        .expect("west decal");
    let decal_e = compiled
        .elements
        .iter()
        .find(|e| e.name == "collar_rune_mirror")
        .expect("mirrored east decal");
    assert!((decal_w.from[0] - 7.45).abs() < 1e-4, "layer 2 = 2 * 0.025 outside 7.5");
    assert_eq!(decal_w.faces.len(), 1);
    assert!(decal_w.faces.contains_key(&FaceDir::West));
    assert!((decal_e.from[0] - 8.55).abs() < 1e-4);
    assert_eq!(decal_e.faces.len(), 1);
    assert!(decal_e.faces.contains_key(&FaceDir::East));
}

#[test]
fn caged_core_recesses_inner_core_by_clearance() {
    let toml = r#"
        id = "test_cage"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "caged_core"
        name = "magma_window"
        cage_material = "dark_forged_steel"
        core_anim_slot = "2"
        from = [7.5, 6.0, 6.0]
        to = [8.5, 20.0, 10.0]
        clearance = 0.25
        window_bars = 3

        [[anim_layers]]
        slot = "2"
        kind = "magma_flow"
        palette = "solar_magma"
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let compiled = compile_geometry(&recipe).unwrap();

    let cage = compiled
        .elements
        .iter()
        .find(|e| e.name == "magma_window_cage")
        .unwrap();
    let core = compiled
        .elements
        .iter()
        .find(|e| e.name == "magma_window_core")
        .unwrap();

    assert_eq!(cage.from, [7.5, 6.0, 6.0]);
    assert_eq!(cage.to, [8.5, 20.0, 10.0]);
    assert_eq!(core.from, [7.75, 6.25, 6.25]);
    assert_eq!(core.to, [8.25, 19.75, 9.75]);
    assert_eq!(cage.cage_pair_id, core.cage_pair_id);
    assert!(cage.cage_pair_id.is_some());
}

#[test]
fn multi_stage_poses_transform_groups_legally_and_reject_multi_axis_conflict() {
    let valid_toml = r#"
        id = "morph_sword"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "shaft"
        name = "grip"
        group = "hilt"
        material = "obsidian_leather"
        from_y = -2.0
        to_y = 5.0
        width = 1.0
        depth = 1.0

        [[parts]]
        kind = "box"
        name = "wing_north"
        group = "wing_n"
        material = "royal_gold"
        from = [7.4, 5.0, 4.0]
        to = [8.6, 6.5, 7.5]

        [[parts]]
        kind = "box"
        name = "rail_north"
        group = "rail_n"
        material = "dark_forged_steel"
        from = [7.55, 6.5, 6.2]
        to = [8.45, 24.0, 7.6]

        [[stages]]
        name = "charging"
        [[stages.transforms]]
        group = "wing_n"
        axis = "x"
        rotate_deg = -22.5
        pivot = [8.0, 5.5, 7.5]

        [[stages]]
        name = "awakened"
        [[stages.transforms]]
        group = "wing_n"
        axis = "x"
        rotate_deg = -45.0
        pivot = [8.0, 5.5, 7.5]
        [[stages.transforms]]
        group = "rail_n"
        translate = [0.0, 0.5, -0.6]
    "#;

    let recipe = parse_recipe_toml(valid_toml).unwrap();
    let compiled = compile_geometry(&recipe).unwrap();
    assert_eq!(compiled.stages.len(), 2);
    assert_eq!(compiled.stages[0].name, "charging");
    assert_eq!(compiled.stages[1].name, "awakened");

    let awakened_wing = compiled.stages[1]
        .elements
        .iter()
        .find(|e| e.name == "wing_north")
        .unwrap();
    assert_eq!(awakened_wing.rotation.as_ref().unwrap().angle, -45.0);

    let awakened_rail = compiled.stages[1]
        .elements
        .iter()
        .find(|e| e.name == "rail_north")
        .unwrap();
    assert!((awakened_rail.from[2] - 5.6).abs() < 1e-4);

    // Conflicting multi-axis rotation (element rotated on Z, stage rotates group on X) must error cleanly
    let conflict_toml = r#"
        id = "bad_morph"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "box"
        name = "tilted"
        group = "wing"
        material = "royal_gold"
        from = [7.0, 5.0, 7.0]
        to = [9.0, 7.0, 9.0]
        rotation_axis = "z"
        rotation_deg = 22.5
        origin = [8.0, 6.0, 8.0]

        [[stages]]
        name = "broken"
        [[stages.transforms]]
        group = "wing"
        axis = "x"
        rotate_deg = 22.5
        pivot = [8.0, 6.0, 8.0]
    "#;
    let conflict_recipe = parse_recipe_toml(conflict_toml).unwrap();
    let err = compile_geometry(&conflict_recipe).expect_err("multi-axis Java conflict must fail");
    assert!(matches!(err, SolverError::IllegalStageRotation(_)));
}

#[test]
fn auto_display_transforms_populate_all_eight_slots_from_grip_anchor() {
    let long_spear = parse_recipe_toml(
        r#"
        id = "long_spear"
        namespace = "rustblock"
        archetype = "spear"
        [[parts]]
        kind = "shaft"
        name = "pole"
        material = "ash_wood"
        from_y = -15.0
        to_y = 29.0
        width = 1.0
        depth = 1.0
    "#,
    )
    .unwrap();
    let short_dagger = parse_recipe_toml(
        r#"
        id = "short_dagger"
        namespace = "rustblock"
        archetype = "dagger"
        [[parts]]
        kind = "shaft"
        name = "blade"
        material = "dark_forged_steel"
        from_y = 0.0
        to_y = 14.0
        width = 1.0
        depth = 1.0
    "#,
    )
    .unwrap();

    let spear_c = compile_geometry(&long_spear).unwrap();
    let dagger_c = compile_geometry(&short_dagger).unwrap();

    for slot in [
        "thirdperson_righthand",
        "thirdperson_lefthand",
        "firstperson_righthand",
        "firstperson_lefthand",
        "ground",
        "gui",
        "fixed",
        "head",
    ] {
        assert!(spear_c.display.contains_key(slot), "missing display slot {slot}");
        assert!(dagger_c.display.contains_key(slot), "missing display slot {slot}");
    }

    assert!(
        spear_c.display["gui"].scale[0] < dagger_c.display["gui"].scale[0],
        "44-unit spear GUI scale ({}) must be smaller than 14-unit dagger GUI scale ({})",
        spear_c.display["gui"].scale[0],
        dagger_c.display["gui"].scale[0]
    );
}
