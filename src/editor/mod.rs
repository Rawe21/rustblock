//! Persistent, headless edits. One successful request is one undo step.
mod animate;
mod cutouts;
mod layers;
mod materials;
mod pixels;
mod repair;
mod studio;
use crate::{export, gates, model::*, paint::PaintedAssets, raster};
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Serialize, Deserialize)]
struct State {
    model: CompiledWeapon,
    art: PaintedAssets,
    #[serde(default)]
    ramps: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    layers: Vec<layers::TextureLayer>,
}
#[derive(Serialize, Deserialize)]
struct Project {
    current: State,
    undo: Vec<State>,
    snapshots: BTreeMap<String, State>,
}
fn uuid() -> String {
    Uuid::new_v4().to_string()
}
fn field<T: serde::de::DeserializeOwned>(v: &Value, k: &str) -> Result<T> {
    serde_json::from_value(v[k].clone()).map_err(|e| format!("{k}: {e}").into())
}
fn string<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("expected string '{k}'").into())
}
fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c))
}
fn selected(e: &ModelElement, v: &Value) -> bool {
    match v {
        Value::String(s) => {
            s == "*"
                || e.uuid == *s
                || e.name == *s
                || s.strip_prefix('@')
                    .is_some_and(|g| Some(g) == e.group.as_deref())
        }
        Value::Array(a) => a.iter().any(|s| selected(e, s)),
        _ => false,
    }
}
fn face(uv: [f32; 4]) -> FaceUv {
    FaceUv {
        uv,
        texture: "#0".into(),
        rotation: 0,
        mirror_group: Some("manual".into()),
    }
}
fn cube(name: String, from: [f32; 3], to: [f32; 3], group: Option<String>) -> ModelElement {
    ModelElement {
        uuid: uuid(),
        name,
        group,
        from,
        to,
        rotation: None,
        faces: FaceDir::ALL
            .into_iter()
            .map(|d| (d, face([0., 0., 16., 16.])))
            .collect(),
        role: SurfaceRole::SolidMetal {
            material: "silver_steel".into(),
            sharp_edge: false,
            bevel: false,
            emissive: false,
        },
        floating: false,
        cage_pair_id: None,
        illegal_multi_axis: false,
    }
}
fn group(m: &mut CompiledWeapon, name: &str) {
    if !m.groups.iter().any(|g| g.name == name) {
        m.groups.push(GroupNode {
            name: name.into(),
            uuid: uuid(),
            origin: [8.; 3],
            parent: None,
        });
    }
}
fn translate(e: &mut ModelElement, by: [f32; 3]) {
    for (i, b) in by.into_iter().enumerate() {
        e.from[i] += b;
        e.to[i] += b;
        if let Some(r) = &mut e.rotation {
            r.origin[i] += b;
        }
    }
}
fn mirror(e: &mut ModelElement, axis: Axis, at: f32) {
    let (i, a, b) = match axis {
        Axis::X => (0, FaceDir::West, FaceDir::East),
        Axis::Y => (1, FaceDir::Up, FaceDir::Down),
        Axis::Z => (2, FaceDir::North, FaceDir::South),
    };
    (e.from[i], e.to[i]) = (2. * at - e.to[i], 2. * at - e.from[i]);
    if let Some(r) = &mut e.rotation {
        r.origin[i] = 2. * at - r.origin[i];
        if r.axis != axis {
            r.angle = -r.angle
        }
    }
    let left = e.faces.remove(&a);
    if let Some(f) = e.faces.remove(&b) {
        e.faces.insert(a, f);
    }
    if let Some(f) = left {
        e.faces.insert(b, f);
    }
    for (d, f) in &mut e.faces {
        let cap = matches!(d, FaceDir::Up | FaceDir::Down);
        let vertical = if cap {
            axis == Axis::Z
        } else {
            axis == Axis::Y
        };
        if !(cap && axis == Axis::Y) {
            let k = usize::from(vertical ^ (f.rotation % 180 == 90));
            f.uv.swap(k, k + 2);
        }
    }
}
fn edit(m: &mut CompiledWeapon, o: &Value, op: &str) -> Result<()> {
    let target = &o["select"];
    let mut found = 0;
    let mut copies = vec![];
    if op == "group" {
        group(m, string(o, "name")?);
    }
    for e in m.elements.iter_mut().filter(|e| selected(e, target)) {
        found += 1;
        match op {
            "move" => translate(e, field(o, "by")?),
            "resize" => {
                e.from = field(o, "from")?;
                e.to = field(o, "to")?;
            }
            "rotate" => {
                e.rotation = Some(ElementRotation {
                    axis: field(o, "axis")?,
                    angle: field(o, "angle")?,
                    origin: field(o, "pivot")?,
                });
                e.illegal_multi_axis = false;
            }
            "rename" => e.name = field(o, "name")?,
            "group" => e.group = Some(field(o, "name")?),
            "delete" => (),
            "duplicate" | "mirror" => {
                let mut c = e.clone();
                c.uuid = uuid();
                c.name = o["name"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{} copy", e.name));
                if op == "mirror" {
                    mirror(&mut c, field(o, "axis")?, field(o, "at")?);
                }
                if o.get("by").is_some() {
                    translate(&mut c, field(o, "by")?);
                }
                copies.push(c);
            }
            "face" => {
                let dirs = if o["side"] == "*" {
                    FaceDir::ALL.to_vec()
                } else {
                    vec![field(o, "side")?]
                };
                for d in dirs {
                    if o["remove"] == true {
                        e.faces.remove(&d);
                        continue;
                    }
                    let f = e.faces.entry(d).or_insert_with(|| face([0., 0., 16., 16.]));
                    if o.get("uv").is_some() {
                        f.uv = field(o, "uv")?;
                    }
                    if o.get("rotation").is_some() {
                        f.rotation = field(o, "rotation")?;
                    }
                    if o.get("texture").is_some() {
                        f.texture = field(o, "texture")?;
                    }
                    f.mirror_group = Some("manual".into());
                }
            }
            _ => return Err(format!("unknown operation: {op}").into()),
        }
    }
    if found == 0 {
        return Err(format!("empty selection: {target}").into());
    }
    if op == "delete" {
        m.elements.retain(|e| !selected(e, target));
    }
    m.elements.extend(copies);
    Ok(())
}
impl State {
    fn start(o: &Value) -> Result<Self> {
        let (mut model, art) = if o["op"] == "open" {
            crate::mcp::load_any_model(
                Path::new(string(o, "file")?),
                o["pack_root"].as_str().map(Path::new),
            )?
        } else {
            let n = o
                .get("size")
                .map(|_| field(o, "size"))
                .transpose()?
                .unwrap_or(64u32);
            if !(1..=4096).contains(&n) {
                return Err("size outside 1..4096".into());
            }
            (
                CompiledWeapon {
                    id: field(o, "id")?,
                    namespace: "rustblock".into(),
                    archetype: crate::dsl::Archetype::Sword,
                    resolution: n,
                    grip_anchor: [8., 2., 8.],
                    gui_light: "front".into(),
                    groups: vec![],
                    elements: vec![],
                    stages: vec![],
                    display: BTreeMap::new(),
                    textures: BTreeMap::new(),
                },
                PaintedAssets {
                    base_png: RgbaImage::new(n, n),
                    emissive_png: None,
                    anim_layers: vec![],
                },
            )
        };
        if o.get("archetype").is_some() {
            model.archetype = field(o, "archetype")?;
        }
        if let Some(id) = o["id"].as_str() {
            model.id = id.into();
        }
        if let Some(ns) = o["namespace"].as_str() {
            model.namespace = ns.into();
        }
        for e in &mut model.elements {
            for f in e.faces.values_mut() {
                f.mirror_group = Some("manual".into());
            }
        }
        let mut s = Self {
            model,
            art,
            ramps: BTreeMap::new(),
            layers: vec![],
        };
        s.bind()?;
        Ok(s)
    }
    fn bind(&mut self) -> Result<()> {
        let m = &mut self.model;
        if !safe(&m.id) || !safe(&m.namespace) {
            return Err("use lowercase id and namespace with digits, _ or -".into());
        }
        let stem = format!("{}:item/{}", m.namespace, m.id);
        m.textures = BTreeMap::from([
            ("0".into(), stem.clone()),
            ("particle".into(), stem.clone()),
        ]);
        for a in &self.art.anim_layers {
            if !safe(&a.slot_key) {
                return Err("invalid slot key".into());
            }
            m.textures
                .insert(a.slot_key.clone(), format!("{stem}_anim{}", a.slot_key));
        }
        Ok(())
    }
    fn run(&mut self, o: &Value, op: &str) -> Result<Value> {
        let m = &mut self.model;
        match op {
            "review" => return studio::review(self, o),
            "artistic_review" => return repair::artistic_review(self),
            "fix_zfight" => return repair::fix_zfight(self, o),
            "fill_missing_display" => return repair::fill_missing_display(m),
            "cutout_pair" => return cutouts::cutout_pair(m, o),
            "attach_decal" => return cutouts::attach_decal(m, o),
            "paint_mask" => return cutouts::paint_mask(self, o),
            "layer_new" | "layer_list" | "layer_set" | "layer_delete" | "layer_merge"
            | "layer_paint" => return layers::run(self, o, op),
            "anim_layer" | "paint_frame" | "duplicate_frame" | "timeline" | "onion_skin"
            | "preview_animation" | "stage_new" | "stage_transform" | "stage_visibility"
            | "preview_stage" => return animate::run(self, o, op),
            "ramp" => materials::define(self, o)?,
            "ramps" => return Ok(json!(self.ramps)),
            "shade" | "stamp" => return materials::paint(self, o, op == "stamp"),
            "part" => return studio::part(m, o),
            "unwrap" => return studio::unwrap(self, o),
            "paint_face" => studio::paint_face(self, o)?,
            "cube" => {
                let mut e = cube(
                    field(o, "name")?,
                    field(o, "from")?,
                    field(o, "to")?,
                    o["group"].as_str().map(String::from),
                );
                if let Some(name) = &e.group {
                    group(m, name)
                }
                if o.get("uv").is_some() {
                    let uv = field(o, "uv")?;
                    for f in e.faces.values_mut() {
                        f.uv = uv;
                    }
                }
                if let Some(mat) = o["material"].as_str() {
                    if let SurfaceRole::SolidMetal { material, .. } = &mut e.role {
                        *material = mat.into();
                    }
                }
                let id = e.uuid.clone();
                m.elements.push(e);
                return Ok(json!(id));
            }
            "auto_display" => {
                if m.elements.is_empty() {
                    return Err("empty model".into());
                }
                m.display =
                    crate::solver::compute_auto_display(m.archetype, m.grip_anchor, &m.elements);
            }
            "display" => {
                m.display.insert(field(o, "slot")?, field(o, "transform")?);
            }
            "archetype" => m.archetype = field(o, "kind")?,
            "grip" => m.grip_anchor = field(o, "at")?,
            "inspect" | "render" => {
                let mut visible = m.clone();
                if let Some(sel) = o.get("select") {
                    visible.elements.retain(|e| selected(e, sel));
                    if visible.elements.is_empty() {
                        return Err("empty selection".into());
                    }
                }
                if op == "inspect" {
                    return Ok(json!(visible));
                }
                let view = serde_json::from_value(o.clone())?;
                let path = string(o, "path")?;
                raster::preview(&visible, &self.art, &view)?.save(path)?;
                return Ok(json!(path));
            }
            "validate" => return Ok(json!(gates::validate_weapon(m, Some(&self.art)))),
            "export" => {
                self.bind()?;
                let m = &self.model;
                let report = gates::validate_weapon(m, Some(&self.art));
                if !report.passed {
                    return Err(serde_json::to_string(&report)?.into());
                }
                if m.elements.is_empty() {
                    return Err("empty project".into());
                }
                let dir = PathBuf::from(string(o, "dir")?);
                let bb = dir.join(format!("{}.bbmodel", m.id));
                let pack = dir.join("resourcepack");
                export::export_bbmodel(m, &self.art, &bb)?;
                let files = export::export_resource_pack(m, &self.art, &pack)?;
                let meta = pack.join("pack.mcmeta");
                if !meta.exists() {
                    fs::write(
                        meta,
                        json!({"pack":{"pack_format":46,"description":m.id}}).to_string(),
                    )?;
                }
                return Ok(
                    json!({"bbmodel":bb,"pack":files,"warnings":report.warning_count,"study":studio::review(self,&Value::Null)?}),
                );
            }
            "auto_paint" => {
                let recipe = crate::dsl::WeaponRecipe {
                    id: m.id.clone(),
                    namespace: m.namespace.clone(),
                    archetype: m.archetype,
                    resolution: m.resolution,
                    grip_anchor: m.grip_anchor,
                    custom_palettes: vec![],
                    parts: vec![],
                    anim_layers: vec![],
                    stages: vec![],
                };
                if !self.art.anim_layers.is_empty() {
                    return Err("auto_paint requires a single base atlas".into());
                }
                self.art = crate::paint::pack_and_paint(m, &recipe)?;
            }
            "pack" => pixels::pack(self, o)?,
            "extrude" => {
                pixels::extrude(self, o)?;
                return studio::review(self, &Value::Null);
            }
            "texture" | "import_png" | "pixel" | "line" | "polygon" | "transform"
            | "texture_preview" => return pixels::draw(self, o, op),
            _ => edit(m, o, op)?,
        }
        Ok(Value::Null)
    }
}

pub fn execute(path: &Path, ops: &[Value]) -> Result<Value> {
    if ops.is_empty() {
        return Err("empty operation list".into());
    }
    let new = matches!(ops[0]["op"].as_str(), Some("new" | "open"));
    let mut p: Project = if new {
        if path.exists() {
            return Err("project exists, choose a new path or edit it directly".into());
        }
        Project {
            current: State::start(&ops[0])?,
            undo: vec![],
            snapshots: BTreeMap::new(),
        }
    } else {
        serde_json::from_slice(&fs::read(path)?)?
    };
    let mut dirty = new;
    let mut changed = false;
    let mut results = vec![];
    for o in ops.iter().skip(usize::from(new)) {
        let op = string(o, "op")?;
        match op {
            "undo" => {
                if ops.len() != 1 {
                    return Err("undo must run alone".into());
                }
                p.current = p.undo.pop().ok_or("no undo history")?;
                dirty = true;
            }
            "snapshot" => {
                p.snapshots.insert(field(o, "name")?, p.current.clone());
                dirty = true;
            }
            "history" => results.push(
                json!({"undo":p.undo.len(),"snapshots":p.snapshots.keys().collect::<Vec<_>>()}),
            ),
            _ => {
                if !changed
                    && !matches!(
                        op,
                        "ramps"
                            | "review"
                            | "artistic_review"
                            | "render"
                            | "inspect"
                            | "validate"
                            | "export"
                            | "texture_preview"
                            | "layer_list"
                            | "onion_skin"
                            | "preview_animation"
                            | "preview_stage"
                    )
                {
                    if !new {
                        p.undo.push(p.current.clone());
                        if p.undo.len() > 24 {
                            p.undo.remove(0);
                        }
                    }
                    dirty = true;
                    changed = true;
                }
                if op == "restore" {
                    p.current = p
                        .snapshots
                        .get(string(o, "name")?)
                        .ok_or("unknown snapshot")?
                        .clone();
                } else {
                    let r = p.current.run(o, op).map_err(|e| format!("{op}: {e}"))?;
                    if !r.is_null() {
                        results.push(r);
                    }
                }
            }
        }
    }
    if dirty {
        let tmp = path.with_extension(format!("{}.tmp", uuid()));
        fs::write(&tmp, serde_json::to_vec(&p)?)?;
        fs::rename(tmp, path)?;
    }
    Ok(json!({"project":path,"elements":p.current.model.elements.len(),"results":results}))
}
