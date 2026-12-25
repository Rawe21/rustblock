use image::Rgba;
use rustblock::dsl::parse_recipe_toml;
use rustblock::gates::{validate_weapon, Severity};
use rustblock::model::{Axis, ElementRotation, FaceDir};
use rustblock::paint::pack_and_paint;
use rustblock::solver::compile_geometry;

#[test]
fn catches_intra_group_rotated_coplanar_z_fighting() {
    let toml = r#"
        id = "zfight_test"
        namespace = "rustblock"
        archetype = "sword"

        [[parts]]
        kind = "box"
        name = "blade_base"
        group = "blade"
        material = "dark_forged_steel"
        from = [7.5, 4.0, 6.5]
        to = [8.5, 14.0, 9.5]

        [[parts]]
        kind = "box"
        name = "blade_rotated_same_x"
        group = "blade"
        material = "dark_forged_steel"
        from = [7.5, 11.0, 6.5]
        to = [8.5, 18.0, 9.5]
        rotation_axis = "x"
        rotation_deg = 22.5
        origin = [8.0, 12.5, 8.0]
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    let report = validate_weapon(&compiled, Some(&painted));
    assert!(!report.passed, "intra-group rotated coplanar Z-fight must fail");
    let zf: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.gate == "coplanar_z_fight" && v.severity == Severity::Error)
        .collect();
    assert!(!zf.is_empty(), "expected coplanar_z_fight error, got {:?}", report.violations);
    assert!(
        zf[0].targets.contains(&"blade_base".to_string())
            && zf[0].targets.contains(&"blade_rotated_same_x".to_string())
    );
}

#[test]
fn catches_java_bounds_and_illegal_angle_violations_in_any_stage() {
    let toml = r#"
        id = "bounds_test"
        namespace = "rustblock"
        archetype = "sword"

        [[parts]]
        kind = "shaft"
        name = "grip"
        group = "blade"
        material = "dark_forged_steel"
        from_y = 0.0
        to_y = 10.0
        width = 1.0
        depth = 1.0

        [[stages]]
        name = "awakened"
        [[stages.transforms]]
        group = "blade"
        translate = [0.0, 1.0, 0.0]
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    // Mutate stage element out of bounds and give base element an illegal 15-degree angle
    compiled.stages[0].elements[0].to[1] = 33.5;
    compiled.elements[0].rotation = Some(ElementRotation {
        angle: 15.0,
        axis: Axis::X,
        origin: [8.0, 5.0, 8.0],
    });

    let report = validate_weapon(&compiled, None);
    assert!(!report.passed);
    let fmt_errs: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.gate == "java_item_format" && v.severity == Severity::Error)
        .collect();
    assert!(
        fmt_errs.len() >= 2,
        "expected both illegal angle and stage >32 bounds errors, got {:?}",
        fmt_errs
    );
}

#[test]
fn catches_uv_out_of_bounds_overlap_but_allows_gradients() {
    let toml = r#"
        id = "slop_test"
        namespace = "rustblock"
        archetype = "sword"

        [[parts]]
        kind = "box"
        name = "plate"
        material = "dark_forged_steel"
        from = [7.0, 0.0, 4.0]
        to = [9.0, 12.0, 12.0]

        [[parts]]
        kind = "box"
        name = "plate_other"
        material = "royal_gold"
        from = [7.0, 12.0, 5.0]
        to = [9.0, 18.0, 11.0]
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let mut painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    // Plant non-mirrored UV island overlap between plate.West and plate_other.West
    let plate_west_uv = compiled.elements[0].faces[&FaceDir::West].uv;
    compiled.elements[1]
        .faces
        .get_mut(&FaceDir::West)
        .unwrap()
        .uv = plate_west_uv;

    // Paint 24 distinct smooth-gradient grey shades inside the East face's UV island
    let east_uv = compiled.elements[0].faces[&FaceDir::East].uv;
    let tex_w = painted.base_png.width() as f32;
    let x0 = (east_uv[0] * tex_w / 16.0).round() as u32;
    let y0 = (east_uv[1] * tex_w / 16.0).round() as u32;
    let x1 = (east_uv[2] * tex_w / 16.0).round() as u32;
    let y1 = (east_uv[3] * tex_w / 16.0).round() as u32;
    let mut shade_idx = 0u8;
    for y in y0..y1 {
        for x in x0..x1 {
            let v = 20u8.saturating_add(shade_idx.wrapping_mul(9));
            painted.base_png.put_pixel(x, y, Rgba([v, v, v.saturating_add(3), 255]));
            shade_idx = shade_idx.wrapping_add(1);
        }
    }

    // Also plant an out-of-bounds UV (22.0 > 16.0)
    compiled.elements[0]
        .faces
        .get_mut(&FaceDir::North)
        .unwrap()
        .uv = [0.0, 0.0, 4.0, 22.0];

    let report = validate_weapon(&compiled, Some(&painted));
    assert!(!report.passed);
    let uv_errs: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.gate == "uv_and_antislop" && v.severity == Severity::Error)
        .collect();
    assert!(
        uv_errs.len() >= 2 && !uv_errs.iter().any(|e| e.message.contains("unique colors")),
        "expected out-of-bounds UV, UV overlap errors, got {:?}",
        uv_errs
    );
}

#[test]
fn clean_solver_and_painter_output_passes_all_gates_with_zero_violations() {
    let toml = r#"
        id = "clean_mythic"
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
        to_y = 5.2
        width = 1.1
        depth = 1.1
        wrap_stripes = 5

        [[parts]]
        kind = "swept_horn"
        name = "guard_wings"
        group = "guard"
        material = "royal_gold"
        origin_y = 5.3
        span = 4.2
        thickness = 1.15
        height = 1.5
        sweep_deg = 22.5
        mirror_z = true

        [[parts]]
        kind = "tapered_blade"
        name = "twin_fangs"
        group = "blade"
        material = "dark_forged_steel"
        from_y = 5.5
        to_y = 27.0
        base_width = 3.8
        tip_width = 0.8
        thickness = 0.9
        segments = 4
        sharp_edge = true
        split_gap = 1.2

        [[parts]]
        kind = "caged_core"
        name = "magma_heart"
        group = "hilt"
        cage_material = "royal_gold"
        core_anim_slot = "2"
        from = [7.4, 4.4, 7.1]
        to = [8.6, 6.4, 8.9]
        clearance = 0.25

        [[parts]]
        kind = "cutout_sheet"
        name = "flame_shroud"
        group = "aura"
        anim_slot = "1"
        x = 8.0
        y_range = [6.0, 28.0]
        z_range = [4.0, 12.0]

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
        name = "awakened"
        [[stages.transforms]]
        group = "guard"
        axis = "x"
        rotate_deg = 0.0
        translate = [0.0, 0.2, 0.0]
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    let report = validate_weapon(&compiled, Some(&painted));
    assert!(
        report.passed && report.error_count == 0 && report.warning_count == 0,
        "clean solver + painter weapon must pass all gates with 0 violations, got: {:?}",
        report.violations
    );
}
