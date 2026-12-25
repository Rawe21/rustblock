use std::collections::BTreeSet;

use image::{Rgba, RgbaImage};
use rustblock::dsl::parse_recipe_toml;
use rustblock::paint::{builtin_palettes, clean_cutout_jaggies, pack_and_paint};
use rustblock::solver::compile_geometry;

#[test]
fn packs_non_overlapping_uv_islands_with_2px_padding_and_4px_density() {
    let toml = r#"
        id = "uv_sword"
        namespace = "rustblock"
        archetype = "greatsword"
        resolution = 64

        [[parts]]
        kind = "shaft"
        name = "grip"
        material = "obsidian_leather"
        from_y = -2.0
        to_y = 5.0
        width = 1.0
        depth = 1.0
        wrap_stripes = 4

        [[parts]]
        kind = "swept_horn"
        name = "guard"
        material = "royal_gold"
        origin_y = 5.2
        span = 4.0
        thickness = 1.1
        height = 1.4
        sweep_deg = 22.5
        mirror_z = true

        [[parts]]
        kind = "tapered_blade"
        name = "blade"
        material = "dark_forged_steel"
        from_y = 5.5
        to_y = 24.0
        base_width = 3.2
        tip_width = 0.6
        thickness = 0.8
        segments = 3
        sharp_edge = true
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).expect("pack_and_paint succeeds");

    let tex_w = painted.base_png.width() as f32;
    let mut seen_rects: Vec<(String, [i32; 4], Option<String>)> = Vec::new();

    for elem in &compiled.elements {
        for (dir, fuv) in &elem.faces {
            if fuv.texture != "#0" {
                continue;
            }
            for &c in &fuv.uv {
                assert!(
                    (0.0..=16.0).contains(&c),
                    "UV {:?} out of [0, 16] on {}.{}",
                    fuv.uv,
                    elem.name,
                    dir.as_str()
                );
            }
            let x0 = (fuv.uv[0].min(fuv.uv[2]) * tex_w / 16.0).round() as i32;
            let y0 = (fuv.uv[1].min(fuv.uv[3]) * tex_w / 16.0).round() as i32;
            let x1 = (fuv.uv[0].max(fuv.uv[2]) * tex_w / 16.0).round() as i32;
            let y1 = (fuv.uv[1].max(fuv.uv[3]) * tex_w / 16.0).round() as i32;
            assert!(x1 > x0 && y1 > y0, "zero-area UV island on {}", elem.name);

            let key = format!("{}.{}", elem.name, dir.as_str());
            let mirror_tag = fuv.mirror_group.as_ref().map(|g| {
                if elem.faces.len() == 1
                    && (*dir == rustblock::model::FaceDir::East
                        || *dir == rustblock::model::FaceDir::West)
                {
                    format!("{g}:planar_ew")
                } else {
                    format!("{g}:{}", dir.as_str())
                }
            });

            for (other_key, orect, omirror) in &seen_rects {
                if mirror_tag.is_some() && &mirror_tag == omirror {
                    continue; // Intentionally shared mirrored island
                }
                // Enforce >= 2px padding between distinct islands
                let separated =
                    x1 + 2 <= orect[0] || orect[2] + 2 <= x0 || y1 + 2 <= orect[1] || orect[3] + 2 <= y0;
                assert!(
                    separated,
                    "UV island {key} {:?} overlaps or has <2px padding against {other_key} {:?}",
                    [x0, y0, x1, y1],
                    orect
                );
            }
            seen_rects.push((key, [x0, y0, x1, y1], mirror_tag));
        }
    }
}

#[test]
fn discrete_material_painter_uses_strict_palette_stops_never_smooth_gradients() {
    let toml = r#"
        id = "palette_test"
        namespace = "rustblock"
        archetype = "sword"

        [[parts]]
        kind = "shaft"
        name = "grip"
        material = "obsidian_leather"
        from_y = 0.0
        to_y = 5.0
        width = 1.0
        depth = 1.0
        wrap_stripes = 4

        [[parts]]
        kind = "box"
        name = "guard"
        material = "royal_gold"
        from = [7.2, 5.0, 5.0]
        to = [8.8, 6.5, 11.0]

        [[parts]]
        kind = "tapered_blade"
        name = "blade"
        material = "dark_forged_steel"
        from_y = 6.5
        to_y = 22.0
        base_width = 2.6
        tip_width = 0.6
        thickness = 0.8
        segments = 2
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    let palettes = builtin_palettes();
    let allowed: BTreeSet<[u8; 4]> = palettes
        .iter()
        .filter(|p| {
            matches!(
                p.name.as_str(),
                "obsidian_leather" | "royal_gold" | "dark_forged_steel"
            )
        })
        .flat_map(|p| p.stops.iter().copied())
        .collect();

    let mut opaque_count = 0usize;
    for px in painted.base_png.pixels() {
        if px[3] > 0 {
            opaque_count += 1;
            assert!(
                allowed.contains(&px.0),
                "found non-palette gradient pixel {:?} in base texture!",
                px.0
            );
        }
    }
    assert!(opaque_count > 100, "base texture should have painted opaque pixels");
}

#[test]
fn anti_jag_cleanup_removes_single_pixel_sawtooth_notches_on_cutouts() {
    let mut img = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
    let solid = Rgba([180, 200, 230, 255]);
    // Solid left half x = 0..8, plus single-pixel isolated sawtooth spikes at (8, 4) and (8, 6)
    for y in 2..14 {
        for x in 2..8 {
            img.put_pixel(x, y, solid);
        }
    }
    img.put_pixel(8, 4, solid);
    img.put_pixel(8, 6, solid);

    clean_cutout_jaggies(&mut img, 0, 0, 16, 16);

    assert_eq!(img.get_pixel(8, 4)[3], 0, "isolated 1px sawtooth tooth at (8,4) must be cleaned");
    assert_eq!(img.get_pixel(8, 6)[3], 0, "isolated 1px sawtooth tooth at (8,6) must be cleaned");
    assert_eq!(img.get_pixel(7, 5)[3], 255, "main blade body must remain intact");
}

#[test]
fn generates_valid_multi_frame_mcmeta_strips_and_emissive_masks() {
    let toml = r#"
        id = "anim_sword"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "box"
        name = "grip"
        material = "dark_forged_steel"
        from = [7.5, 0.0, 7.5]
        to = [8.5, 6.0, 8.5]

        [[parts]]
        kind = "bevel_diamond"
        name = "pommel_gem"
        material = "aether_cyan"
        center = [8.0, -0.5, 8.0]
        size = [1.2, 1.2, 1.2]
        emissive = true

        [[parts]]
        kind = "caged_core"
        name = "core"
        cage_material = "dark_forged_steel"
        core_anim_slot = "2"
        from = [7.5, 6.0, 6.5]
        to = [8.5, 20.0, 9.5]
        clearance = 0.25

        [[parts]]
        kind = "cutout_sheet"
        name = "lightning_aura"
        anim_slot = "1"
        x = 8.0
        y_range = [6.0, 24.0]
        z_range = [4.0, 12.0]

        [[anim_layers]]
        slot = "1"
        kind = "lightning"
        palette = "aether_cyan"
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
    "#;

    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    assert_eq!(painted.anim_layers.len(), 2);
    for strip in &painted.anim_layers {
        assert_eq!(strip.frame_count, 20);
        assert_eq!(strip.png.height(), strip.png.width() * 20);
        let fw = strip.png.width();
        // Compare frame 0 vs frame 5 to prove real frame-by-frame motion
        let mut diff_px = 0usize;
        for y in 0..fw {
            for x in 0..fw {
                if strip.png.get_pixel(x, y) != strip.png.get_pixel(x, y + 5 * fw) {
                    diff_px += 1;
                }
            }
        }
        assert!(diff_px > 20, "anim slot {} must actually move across frames", strip.slot_key);
        assert!(strip.emissive_png.is_some(), "emissive strip expected");
    }

    // Base emissive mask must have alpha=0 on non-emissive grip and alpha=255 on emissive pommel_gem
    let base_e = painted.emissive_png.as_ref().expect("base emissive mask");
    let tex_w = painted.base_png.width() as f32;
    let grip_uv = compiled
        .elements
        .iter()
        .find(|e| e.name == "grip")
        .unwrap()
        .faces[&rustblock::model::FaceDir::West]
        .uv;
    let gx = ((grip_uv[0] + grip_uv[2]) * 0.5 * tex_w / 16.0) as u32;
    let gy = ((grip_uv[1] + grip_uv[3]) * 0.5 * tex_w / 16.0) as u32;
    assert_eq!(base_e.get_pixel(gx, gy)[3], 0, "non-emissive steel grip must be transparent in _e.png");

    let gem_uv = compiled
        .elements
        .iter()
        .find(|e| e.name == "pommel_gem")
        .unwrap()
        .faces[&rustblock::model::FaceDir::West]
        .uv;
    let mx = ((gem_uv[0] + gem_uv[2]) * 0.5 * tex_w / 16.0) as u32;
    let my = ((gem_uv[1] + gem_uv[3]) * 0.5 * tex_w / 16.0) as u32;
    assert_eq!(base_e.get_pixel(mx, my)[3], 255, "emissive gem must glow in _e.png");
}

#[test]
fn flame_aura_leaves_transparent_border_and_full_uv_span_so_no_rectangular_cutoff() {
    let toml = r#"
        id = "flame_border_check"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "shaft"
        name = "grip"
        material = "obsidian_leather"
        from_y = 0.0
        to_y = 6.0
        width = 1.0
        depth = 1.0

        [[parts]]
        kind = "cutout_sheet"
        name = "flame_mantle"
        anim_slot = "1"
        x = 8.0
        y_range = [6.0, 28.0]
        z_range = [3.5, 12.5]

        [[anim_layers]]
        slot = "1"
        kind = "flame"
        palette = "solar_magma"
        frames = 16
        frametime = 1
        emissive = true
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    // Cutout sheet animated layer must map full [0, 16] width so lateral edges aren't cropped into a box
    let west = compiled
        .elements
        .iter()
        .find(|e| e.name == "flame_mantle_west")
        .unwrap();
    let uv = west.faces[&rustblock::model::FaceDir::West].uv;
    assert!((uv[0] - 0.0).abs() < 1e-4 && (uv[2] - 16.0).abs() < 1e-4, "expected full [0..16] U span, got {:?}", uv);

    // Every frame of Flame must have transparent outer borders (x=0, x=dim-1, y=0, y=dim-1)
    let strip = &painted.anim_layers[0];
    let dim = strip.png.width();
    for f in 0..strip.frame_count {
        let y_off = f * dim;
        for i in 0..dim {
            assert_eq!(strip.png.get_pixel(i, y_off)[3], 0, "top border pixel ({i},0) on frame {f} must be transparent");
            assert_eq!(strip.png.get_pixel(i, y_off + dim - 1)[3], 0, "bottom border pixel ({i},{}) on frame {f} must be transparent", dim - 1);
            assert_eq!(strip.png.get_pixel(0, y_off + i)[3], 0, "left border pixel (0,{i}) on frame {f} must be transparent");
            assert_eq!(strip.png.get_pixel(dim - 1, y_off + i)[3], 0, "right border pixel ({},{i}) on frame {f} must be transparent", dim - 1);
        }
    }
}

#[test]
fn blade_edge_and_twin_fang_cutouts_taper_narrower_at_top_tip_than_base() {
    let toml = r#"
        id = "tip_orientation_check"
        namespace = "rustblock"
        archetype = "greatsword"

        [[parts]]
        kind = "cutout_sheet"
        name = "edge"
        material = "dark_forged_steel"
        shape = "blade_edge"
        x = 8.0
        y_range = [6.0, 28.0]
        z_range = [4.5, 11.5]
    "#;
    let recipe = parse_recipe_toml(toml).unwrap();
    let mut compiled = compile_geometry(&recipe).unwrap();
    let painted = pack_and_paint(&mut compiled, &recipe).unwrap();

    let west = compiled
        .elements
        .iter()
        .find(|e| e.name == "edge_west")
        .unwrap();
    let uv = west.faces[&rustblock::model::FaceDir::West].uv;
    let tex_w = painted.base_png.width() as f32;
    let x0 = (uv[0].min(uv[2]) * tex_w / 16.0).round() as u32;
    let y0 = (uv[1].min(uv[3]) * tex_w / 16.0).round() as u32;
    let x1 = (uv[0].max(uv[2]) * tex_w / 16.0).round() as u32;
    let y1 = (uv[1].max(uv[3]) * tex_w / 16.0).round() as u32;

    // Top row near v0 (y0 + 2 = weapon tip!) must have FAR fewer opaque pixels than lower row near v1 (y1 - 3 = blade base!)
    let top_tip_opaque = (x0..x1)
        .filter(|&x| painted.base_png.get_pixel(x, y0 + 2)[3] > 0)
        .count();
    let lower_base_opaque = (x0..x1)
        .filter(|&x| painted.base_png.get_pixel(x, y1 - 3)[3] > 0)
        .count();
    assert!(
        top_tip_opaque < lower_base_opaque / 2,
        "blade_edge cutout was upside-down! top_tip_opaque={top_tip_opaque} must be < half of lower_base_opaque={lower_base_opaque}"
    );
}


