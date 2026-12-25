//! Build in model space, then unwrap and paint in face-local pixels.
use super::*;
use crate::solver::element_world_quads;
use glam::Vec3;

pub(super) fn part(m: &mut CompiledWeapon, o: &Value) -> Result<Value> {
    let pivot = Vec3::from(field::<[f32; 3]>(o, "pivot")?);
    let size = Vec3::from(field::<[f32; 3]>(o, "size")?);
    let anchor = Vec3::from(if o.get("anchor").is_some() {
        field::<[f32; 3]>(o, "anchor")?
    } else {
        [0.5; 3]
    });
    let angle = if o.get("angle").is_some() {
        field(o, "angle")?
    } else {
        0.
    };
    let axis = if o.get("axis").is_some() {
        field(o, "axis")?
    } else {
        Axis::X
    };
    if !is_legal_java_angle(angle) || size.min_element() < 0. || size.y == 0. || size.z == 0. {
        return Err("invalid part size or Java rotation".into());
    }
    let from = pivot - size * anchor;
    let mut e = cube(
        field(o, "name")?,
        from.to_array(),
        (from + size).to_array(),
        o["group"].as_str().map(str::to_owned),
    );
    if let Some(g) = &e.group {
        group(m, g);
    }
    if size.x == 0. {
        e.faces
            .retain(|d, _| matches!(d, FaceDir::West | FaceDir::East));
    }
    e.rotation = Some(ElementRotation {
        axis,
        angle,
        origin: pivot.to_array(),
    });
    let id = e.uuid.clone();
    let tip = pivot
        + glam::Quat::from_axis_angle(crate::solver::axis_unit_vec(axis), angle.to_radians())
            * (size * (Vec3::ONE - 2. * anchor));
    m.elements.push(e);
    Ok(json!({"uuid":id,"opposite_anchor":tip.to_array()}))
}

fn dims(e: &ModelElement, d: FaceDir) -> [f32; 2] {
    let v = Vec3::from(e.to) - Vec3::from(e.from);
    match d {
        FaceDir::West | FaceDir::East => [v.z, v.y],
        FaceDir::North | FaceDir::South => [v.x, v.y],
        _ => [v.x, v.z],
    }
}
pub(super) fn unwrap(s: &mut State, o: &Value) -> Result<Value> {
    let density: f32 = field(o, "density")?;
    let (w, h) = s.art.base_png.dimensions();
    if !(0.01..=128.).contains(&density) {
        return Err("density outside 0.01..128".into());
    }
    if s.art.base_png.pixels().any(|p| p[3] != 0) || s.art.emissive_png.is_some() {
        return Err("unwrap needs a blank texture. Use pack to preserve existing artwork".into());
    }
    let mut islands = Vec::new();
    let mirror = o["mirror"] != false;
    // Track paired single-face cutouts/decals so East mirrors West's island automatically
    let mut pair_west_idx: BTreeMap<String, usize> = BTreeMap::new();
    for (i, e) in s.model.elements.iter().enumerate() {
        if let Some(pid) = &e.cage_pair_id {
            if e.faces.len() == 1 && e.faces.contains_key(&FaceDir::West) {
                pair_west_idx.insert(pid.clone(), i);
            }
        }
    }
    let mut mirrored_pair_east: Vec<(usize, usize)> = Vec::new();
    for (i, e) in s.model.elements.iter().enumerate() {
        for (&d, fuv) in &e.faces {
            if fuv.texture != "#0" {
                continue;
            }
            if mirror && d == FaceDir::East && e.faces.contains_key(&FaceDir::West) {
                continue;
            }
            if mirror && d == FaceDir::East && e.faces.len() == 1 {
                if let Some(pid) = &e.cage_pair_id {
                    if let Some(&west_i) = pair_west_idx.get(pid) {
                        mirrored_pair_east.push((i, west_i));
                        continue;
                    }
                }
            }
            let [a, b] = dims(e, d).map(|x| (x * density).round().clamp(1., 65536.) as u32);
            islands.push((i, d, a, b));
        }
    }
    islands.sort_by_key(|&(_, _, _, b)| std::cmp::Reverse(b));
    let (mut x, mut y, mut row) = (0, 0, 0);
    let mut layout = vec![];
    for (i, d, a, b) in islands {
        if x + a > w {
            x = 0;
            y += row;
            row = 0;
        }
        if a > w || y + b > h {
            return Err("UV atlas full. Increase texture size or reduce density".into());
        }
        let e = &mut s.model.elements[i];
        let uv = [
            16. * x as f32 / w as f32,
            16. * y as f32 / h as f32,
            16. * (x + a) as f32 / w as f32,
            16. * (y + b) as f32 / h as f32,
        ];
        e.faces.insert(d, face(uv));
        if mirror && d == FaceDir::West && e.faces.contains_key(&FaceDir::East) {
            e.faces
                .insert(FaceDir::East, face([uv[2], uv[1], uv[0], uv[3]]));
        }
        layout.push(json!({"name":e.name,"side":d,"at":[x,y],"size":[a,b]}));
        x += a;
        row = row.max(b);
    }
    for (east_i, west_i) in mirrored_pair_east {
        if let Some(w_uv) = s.model.elements[west_i].faces.get(&FaceDir::West).map(|f| f.uv) {
            s.model.elements[east_i]
                .faces
                .insert(FaceDir::East, face([w_uv[2], w_uv[1], w_uv[0], w_uv[3]]));
        }
    }
    Ok(json!(layout))
}
pub(super) fn paint_face(s: &mut State, o: &Value) -> Result<()> {
    let palette = super::materials::palette(s, o)?;
    let rows: Vec<String> = field(o, "rows")?;
    let d: FaceDir = field(o, "side")?;
    let (w, h) = s.art.base_png.dimensions();
    let im = match o["map"].as_str().unwrap_or("base") {
        "base" => &mut s.art.base_png,
        "emissive" => s
            .art
            .emissive_png
            .get_or_insert_with(|| RgbaImage::new(w, h)),
        _ => return Err("unknown map".into()),
    };
    let mut count = 0;
    for e in s
        .model
        .elements
        .iter()
        .filter(|e| selected(e, &o["select"]))
    {
        let f = e.faces.get(&d).ok_or("missing face")?;
        if f.texture != "#0" || f.rotation != 0 {
            return Err("paint_face needs unrotated base UVs".into());
        }
        let [l, t, r, b] = f.uv;
        let [l, r] = [l, r].map(|v| (v * w as f32 / 16.).round() as u32);
        let [t, b] = [t, b].map(|v| (v * h as f32 / 16.).round() as u32);
        let (a, n) = (l.abs_diff(r), t.abs_diff(b));
        if r.max(l) > w
            || t.max(b) > h
            || a == 0
            || n == 0
            || rows.len() != n as usize
            || rows.iter().any(|row| row.chars().count() != a as usize)
        {
            return Err(format!("{} {d:?} expects {a}x{n} in-bounds pixels", e.name).into());
        }
        for (j, row) in rows.iter().enumerate() {
            for (i, k) in row.chars().enumerate() {
                if k == ' ' {
                    continue;
                }
                let color = if k == '.' {
                    [0; 4]
                } else {
                    crate::paint::parse_hex_rgba(
                        palette.get(&k).ok_or_else(|| format!("unmapped {k}"))?,
                    )?
                };
                im.put_pixel(
                    if r > l {
                        l + i as u32
                    } else {
                        l - 1 - i as u32
                    },
                    if b > t {
                        t + j as u32
                    } else {
                        t - 1 - j as u32
                    },
                    Rgba(color),
                );
            }
        }
        count += 1;
    }
    if count == 0 {
        return Err("empty selection".into());
    }
    Ok(())
}
#[derive(Serialize)]
struct Study {
    id: String,
    elements: usize,
    tilted: usize,
    planes: usize,
    thin_rows: usize,
    span_xyz: [f32; 3],
    median_px_per_unit: f32,
}
fn study(m: &CompiledWeapon, art: &PaintedAssets) -> Result<Study> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let (mut tilted, mut planes, mut thin_rows) = (0, 0, 0);
    let mut density = vec![];
    for e in &m.elements {
        let v = Vec3::from(e.to) - Vec3::from(e.from);
        let angled = e.rotation.as_ref().is_some_and(|r| r.angle.abs() > 0.01);
        tilted += usize::from(angled);
        planes += usize::from(v.min_element() == 0.);
        thin_rows += usize::from(!angled && v.y <= 0.51 && v.z > v.y * 2. && v.x > 0.);
        for (d, points) in element_world_quads(e) {
            for p in points {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            let f = &e.faces[&d];
            let [a, b] = dims(e, d);
            if f.texture == "#0" && a * b > 0.01 {
                let [l, t, r, u] = f.uv;
                let area = (l - r).abs()
                    * (t - u).abs()
                    * art.base_png.width() as f32
                    * art.base_png.height() as f32
                    / 256.;
                density.push((area / (a * b)).sqrt());
            }
        }
    }
    if !lo.is_finite() {
        return Err("empty model".into());
    }
    if !art.base_png.pixels().any(|p| p[3] != 0) {
        density.clear();
    }
    density.sort_by(f32::total_cmp);
    Ok(Study {
        id: m.id.clone(),
        elements: m.elements.len(),
        tilted,
        planes,
        thin_rows,
        span_xyz: (hi - lo).to_array(),
        median_px_per_unit: density.get(density.len() / 2).copied().unwrap_or_default(),
    })
}
pub(super) fn review(s: &State, o: &Value) -> Result<Value> {
    let own = study(&s.model, &s.art)?;
    let mut notes = vec![];
    if own.thin_rows > 8 && own.thin_rows * 3 > own.elements {
        notes.push("Many shallow horizontal slices. Check the clay view for a traced sprite and rebuild large contours with pivoted solids.");
    }
    if own.elements >= 12 && own.tilted == 0 && own.span_xyz[0] < 0.2 * own.span_xyz[2] {
        notes.push("Thin axis-aligned construction. Inspect a turned clay view for uniform depth and consider an angled load-bearing joint.");
    }
    let paths: Vec<PathBuf> = if o.get("references").is_some() {
        field(o, "references")?
    } else {
        vec![]
    };
    if paths.len() > 8 {
        return Err("up to eight references per sheet".into());
    }
    let mut studies = vec![];
    let mut models = vec![];
    for path in paths {
        let (m, p) = crate::mcp::load_any_model(&path, o["pack_root"].as_str().map(Path::new))?;
        studies.push(study(&m, &p)?);
        models.push((m, p));
    }
    if !studies.is_empty() {
        let max = |f: fn(&Study) -> f32| studies.iter().map(f).fold(0., f32::max);
        if own.span_xyz[1] > max(|x| x.span_xyz[1]) * 1.1 {
            notes.push("Taller than the comparison set. Check hand scale.");
        }
        if own.span_xyz[2] > max(|x| x.span_xyz[2]) * 1.1 {
            notes.push("Wider than the comparison set. Check head mass.");
        }
        if own.elements as f32 > max(|x| x.elements as f32) * 1.5 {
            notes.push(
                "High element count. Check whether small pieces change the outline or depth.",
            );
        }
        let ref_density = max(|x| x.median_px_per_unit);
        if ref_density > 0. && own.median_px_per_unit > ref_density * 1.35 {
            notes.push("Finer texels than references. Compare at inventory size.");
        }
    }
    if let Some(path) = o["path"].as_str() {
        let mut view: raster::View = serde_json::from_value(o.clone())?;
        view.units = Some(view.units.unwrap_or(42.));
        view.size = view.size.min(1024);
        if view.projection != "orthographic" || view.display.is_some() {
            return Err("comparison requires orthographic world coordinates".into());
        }
        let mut sheet = RgbaImage::new(view.size * (models.len() + 1) as u32, view.size);
        for (i, (m, p)) in models
            .iter()
            .map(|(m, p)| (m, p))
            .chain(std::iter::once((&s.model, &s.art)))
            .enumerate()
        {
            let pic = raster::preview(m, p, &view)?;
            image::imageops::replace(&mut sheet, &pic, i as i64 * view.size as i64, 0);
        }
        sheet.save(path)?;
    }
    Ok(json!({"model":own,"references":studies,"advice":notes}))
}
