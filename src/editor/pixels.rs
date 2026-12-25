use super::*;
use image::imageops as io;
fn segment(im: &mut RgbaImage, [x, y]: [i32; 2], [u, v]: [i32; 2], c: Rgba<u8>) {
    let n = (u - x).abs().max((v - y).abs()).max(1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        im.put_pixel(
            (x as f32 + (u - x) as f32 * t).round() as u32,
            (y as f32 + (v - y) as f32 * t).round() as u32,
            c,
        );
    }
}
fn polygon(im: &mut RgbaImage, points: &[[i32; 2]], c: Rgba<u8>) {
    let mut edges = points.iter().zip(points.iter().cycle().skip(1));
    for y in points.iter().map(|p| p[1]).min().unwrap()..=points.iter().map(|p| p[1]).max().unwrap()
    {
        let mut xs = vec![];
        for (&[x, a], &[u, b]) in edges.clone() {
            if (a > y) != (b > y) {
                xs.push(x as f32 + (u - x) as f32 * (y - a) as f32 / (b - a) as f32);
            }
        }
        xs.sort_by(f32::total_cmp);
        for pair in xs.chunks_exact(2) {
            for x in pair[0].ceil() as u32..=pair[1].floor() as u32 {
                im.put_pixel(x, y as u32, c);
            }
        }
    }
    for (&a, &b) in &mut edges {
        segment(im, a, b, c);
    }
}
pub(super) fn draw(s: &mut State, o: &Value, op: &str) -> Result<Value> {
    let em = match o["map"].as_str().unwrap_or("base") {
        "base" => false,
        "emissive" => true,
        _ => return Err("map must be base or emissive".into()),
    };
    let (w, h) = s.art.base_png.dimensions();
    let im = if em {
        s.art
            .emissive_png
            .get_or_insert_with(|| RgbaImage::new(w, h))
    } else {
        &mut s.art.base_png
    };
    match op {
        "texture" | "import_png" | "transform" => {
            let new = match op {
                "texture" => {
                    let [a, b]: [u32; 2] = field(o, "size")?;
                    if a.min(b) == 0 || a.max(b) > 4096 {
                        return Err("dimensions 1..4096".into());
                    }
                    RgbaImage::from_pixel(
                        a,
                        b,
                        Rgba(crate::paint::parse_hex_rgba(
                            o["color"].as_str().unwrap_or("00000000"),
                        )?),
                    )
                }
                "import_png" => image::open(string(o, "path")?)?.into_rgba8(),
                _ => match string(o, "kind")? {
                    "mirror_x" => io::flip_horizontal(im),
                    "mirror_y" => io::flip_vertical(im),
                    "90" => io::rotate90(im),
                    "180" => io::rotate180(im),
                    "270" => io::rotate270(im),
                    _ => return Err("transform: mirror_x, mirror_y, 90, 180, 270".into()),
                },
            };
            if new.width().max(new.height()) > 4096 {
                return Err("image exceeds 4096".into());
            }
            if em && new.dimensions() != (w, h) {
                return Err("emissive must match base dimensions".into());
            }
            let dims = new.dimensions();
            *im = new;
            if !em {
                if let Some(other) = &mut s.art.emissive_png {
                    if dims != (w, h) {
                        if op == "transform" {
                            *other = if o["kind"] == "90" {
                                io::rotate90(other)
                            } else {
                                io::rotate270(other)
                            };
                        } else {
                            return Err("existing emissive dimensions differ".into());
                        }
                    }
                }
                s.model.resolution = dims.0;
            }
        }
        "texture_preview" => {
            let scale: u32 = if o.get("scale").is_some() {
                field(o, "scale")?
            } else {
                1
            };
            if scale == 0 || scale > 8192 / w.max(h) {
                return Err("preview outside 1..8192".into());
            }
            let path = string(o, "path")?;
            io::resize(im, w * scale, h * scale, io::FilterType::Nearest).save(path)?;
            return Ok(json!(path));
        }
        _ => {
            let c = Rgba(crate::paint::parse_hex_rgba(string(o, "color")?)?);
            let pts: Vec<[i32; 2]> = if op == "pixel" {
                vec![field(o, "at")?]
            } else {
                field(o, "points")?
            };
            if pts
                .iter()
                .any(|&[x, y]| x < 0 || y < 0 || x >= w as i32 || y >= h as i32)
            {
                return Err("point outside texture".into());
            }
            match op {
                "pixel" => im.put_pixel(pts[0][0] as u32, pts[0][1] as u32, c),
                "line" if pts.len() >= 2 => {
                    for p in pts.windows(2) {
                        segment(im, p[0], p[1], c);
                    }
                }
                "polygon" if pts.len() >= 3 => polygon(im, &pts, c),
                _ => return Err("too few points".into()),
            }
        }
    }
    Ok(Value::Null)
}
/// Copy islands verbatim, preserving fractional boundaries, flips, shared UVs and emission.
pub(super) fn pack(s: &mut State, o: &Value) -> Result<()> {
    let n: u32 = field(o, "size")?;
    if !(1..=4096).contains(&n) {
        return Err("size must be 1..4096".into());
    }
    let mut out = RgbaImage::new(n, n);
    let mut em = s.art.emissive_png.as_ref().map(|_| RgbaImage::new(n, n));
    let (w, h) = s.art.base_png.dimensions();
    let mut seen = BTreeMap::new();
    let (mut x, mut y, mut row) = (1, 1, 0);
    for f in s
        .model
        .elements
        .iter_mut()
        .flat_map(|e| e.faces.values_mut())
        .filter(|f| f.texture == "#0")
    {
        if f.uv.iter().any(|c| !(0.0..=16.).contains(c)) {
            return Err("invalid UV".into());
        }
        let [a, b, c, d] = f.uv;
        let [a, b, c, d] = [
            a * w as f32 / 16.,
            b * h as f32 / 16.,
            c * w as f32 / 16.,
            d * h as f32 / 16.,
        ];
        let l = a.min(c).floor() as u32;
        let t = b.min(d).floor() as u32;
        let width = a.max(c).ceil() as u32 - l;
        let height = b.max(d).ceil() as u32 - t;
        if width == 0 || height == 0 {
            return Err("empty island".into());
        }
        let key = (l, t, width, height);
        let (u, v) = if let Some(&xy) = seen.get(&key) {
            xy
        } else {
            if x + width >= n {
                x = 1;
                y += row + 2;
                row = 0;
            }
            if x + width >= n || y + height >= n {
                return Err("atlas full, increase size".into());
            }
            let copy = |src: &RgbaImage, dst: &mut RgbaImage| {
                io::replace(
                    dst,
                    &io::crop_imm(src, l, t, width, height).to_image(),
                    x as i64,
                    y as i64,
                )
            };
            copy(&s.art.base_png, &mut out);
            if let (Some(src), Some(dst)) = (&s.art.emissive_png, &mut em) {
                copy(src, dst);
            }
            seen.insert(key, (x, y));
            let pos = (x, y);
            x += width + 2;
            row = row.max(height);
            pos
        };
        let dx = u as f32 - l as f32;
        let dy = v as f32 - t as f32;
        f.uv = [a + dx, b + dy, c + dx, d + dy].map(|p| p * 16. / n as f32);
        f.mirror_group = Some("manual".into());
    }
    s.art.base_png = out;
    s.art.emissive_png = em;
    s.model.resolution = n;
    Ok(())
}

/// Trace opaque pixel runs into editable cuboids, with matching front and back artwork.
pub(super) fn extrude(s: &mut State, o: &Value) -> Result<()> {
    let im = &s.art.base_png;
    let (w, h) = im.dimensions();
    let [l, t, r, b]: [u32; 4] = field(o, "rect")?;
    let [cx, top, left]: [f32; 3] = field(o, "origin")?;
    let step: f32 = field(o, "step")?;
    let depth: f32 = field(o, "depth")?;
    if r <= l || b <= t || r > w || b > h || step <= 0. || depth <= 0. {
        return Err("invalid extrusion".into());
    }
    let name = string(o, "name")?;
    group(&mut s.model, name);
    let mut runs = Vec::<[u32; 4]>::new();
    let mut prev = BTreeMap::<(u32, u32), usize>::new();
    for y in t..b {
        let mut x = l;
        let mut next = BTreeMap::new();
        while x < r {
            if im.get_pixel(x, y)[3] == 0 {
                x += 1;
                continue;
            }
            let a = x;
            while x < r && im.get_pixel(x, y)[3] != 0 {
                x += 1;
            }
            let index = if let Some(&i) = prev.get(&(a, x)) {
                runs[i][3] += 1;
                i
            } else {
                runs.push([a, y, x, y + 1]);
                runs.len() - 1
            };
            next.insert((a, x), index);
        }
        prev = next;
    }
    if runs.is_empty() || runs.len() > 8192 {
        return Err("need 1..8192 opaque runs".into());
    }
    for (i, [a, y, c, z]) in runs.into_iter().enumerate() {
        let pos = |x: f32, v: u32, u: u32| {
            [
                cx + x,
                top - (v - t) as f32 * step,
                left + (u - l) as f32 * step,
            ]
        };
        let mut e = cube(
            format!("{name}.{}", i + 1),
            pos(-depth / 2., z, a),
            pos(depth / 2., y, c),
            Some(name.into()),
        );
        use FaceDir::*;
        for (side, [p, q, j, k]) in [
            (West, [a, y, c, z]),
            (East, [c, y, a, z]),
            (North, [a, y, a + 1, z]),
            (South, [c - 1, y, c, z]),
            (Up, [a, y, c, y + 1]),
            (Down, [c, z - 1, a, z]),
        ] {
            let mut f = face([
                p as f32 * 16. / w as f32,
                q as f32 * 16. / h as f32,
                j as f32 * 16. / w as f32,
                k as f32 * 16. / h as f32,
            ]);
            if matches!(side, Up | Down) {
                f.rotation = 90;
            }
            e.faces.insert(side, f);
        }
        s.model.elements.push(e);
    }
    Ok(())
}
