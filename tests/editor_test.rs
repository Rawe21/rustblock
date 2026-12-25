use rustblock::{editor::execute, import::import_bbmodel, mcp::handle_rpc_line};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn edits_survive_rpc_and_failed_batches_do_not_commit() {
    let dir = Scratch::new();
    let p = dir.0.join("a.rb");
    let ops = json!([{"op":"new","id":"trial"},{"op":"cube","name":"a","from":[5,4,5],"to":[6,7,6]},{"op":"group","select":"a","name":"left"},{"op":"rotate","select":"@left","axis":"x","angle":22.5,"pivot":[5,5,5]},{"op":"snapshot","name":"pivot"}]);
    let req = json!({"jsonrpc":"2.0","id":22,"method":"tools/call","params":{"name":"rustblock_edit","arguments":{"project":p,"ops":ops}}});
    let result: Value = serde_json::from_str(&handle_rpc_line(&req.to_string()).unwrap()).unwrap();
    assert_eq!(result["result"]["isError"], false);
    let out = execute(
        &p,
        &[
            json!({"op":"duplicate","select":"a","name":"b","by":[0,4,0]}),
            json!({"op":"mirror","select":"b","axis":"z","at":8,"name":"c"}),
            json!({"op":"rename","select":"a","name":"first"}),
            json!({"op":"resize","select":"first","from":[4,4,4],"to":[5,6,6]}),
            json!({"op":"inspect","select":"c"}),
        ],
    )
    .unwrap();
    let e = &out["results"][0]["elements"][0];
    assert_eq!(e["rotation"]["angle"], -22.5);
    assert_eq!(e["rotation"]["origin"], json!([5.0, 9.0, 11.0]));
    assert_eq!(out["elements"], 3);
    let before = fs::read(&p).unwrap();
    assert!(
        execute(
            &p,
            &[
                json!({"op":"move","select":"*","by":[1,1,1]}),
                json!({"op":"delete","select":"missing"})
            ]
        )
        .is_err()
    );
    assert_eq!(before, fs::read(&p).unwrap());
    assert_eq!(execute(&p, &[json!({"op":"undo"})]).unwrap()["elements"], 1);
    assert_eq!(
        execute(
            &p,
            &[
                json!({"op":"delete","select":"a"}),
                json!({"op":"restore","name":"pivot"})
            ]
        )
        .unwrap()["elements"],
        1
    );
}
#[test]
fn preserve_png_alpha_uv_emission_and_perspective() {
    let dir = Scratch::new();
    let p = dir.0.join("a.rb");
    let a = dir.0.join("a.png");
    let b = dir.0.join("b.png");
    let mut png = image::RgbaImage::new(32, 16);
    for x in 1..15 {
        for y in 1..15 {
            png.put_pixel(x, y, image::Rgba([x as u8 * 16, y as u8 * 16, 155, 255]));
        }
    }
    png.save(&a).unwrap();
    let view = json!({"op":"render","angles":[70,12,0],"projection":"perspective","size":128,"transparent":true,"path":b});
    execute(
        &p,
        &[
            json!({"op":"new","id":"ink"}),
            json!({"op":"import_png","path":a}),
            json!({"op":"transform","kind":"mirror_y"}),
            json!({"op":"transform","kind":"180"}),
            json!({"op":"transform","kind":"mirror_x"}),
            json!({"op":"polygon","points":[[2,2],[5,5],[2,8]],"color":"ffaa00"}),
            json!({"op":"line","points":[[1,1],[9,3]],"color":"cc0011"}),
            json!({"op":"pixel","at":[4,4],"color":"ffff33","map":"emissive"}),
            json!({"op":"cube","name":"block","from":[7,4,4],"to":[9,12,12],"uv":[0,0,8,16]}),
            json!({"op":"face","select":"block","side":"west","uv":[8,0,0,16],"rotation":90}),
            view.clone(),
        ],
    )
    .unwrap();
    let before = image::open(&b).unwrap().to_rgba8();
    assert_eq!(before.get_pixel(0, 0)[3], 0);
    assert!(before.pixels().any(|p| p[3] > 0));
    execute(
        &p,
        &[
            json!({"op":"pack","size":64}),
            view,
            json!({"op":"export","dir":dir.0}),
        ],
    )
    .unwrap();
    assert!(
        before
            .pixels()
            .zip(image::open(b).unwrap().to_rgba8().pixels())
            .filter(|(a, b)| a != b)
            .count()
            < 20
    );
    let (m, art) = import_bbmodel(&dir.0.join("ink.bbmodel")).unwrap();
    assert_eq!(
        m.elements[0].faces[&rustblock::model::FaceDir::West].rotation,
        90
    );
    assert_eq!(
        art.emissive_png.unwrap().get_pixel(5, 5).0,
        [255, 255, 51, 255]
    );
    assert!(
        dir.0
            .join("resourcepack/assets/rustblock/textures/item/ink_e.png")
            .exists()
    );
}

#[test]
fn asymmetric_fit_preserves_margins_and_mcp_returns_images() {
    let dir = Scratch::new();
    let p = dir.0.join("m.rb");
    let pic = dir.0.join("preview.png");
    let ops = json!([{"op":"new","id":"study","size":32,"archetype":"axe"},
 {"op":"polygon","points":[[1,1],[25,1],[25,30],[20,30],[20,9],[1,9]],"color":"ffa500"},
 {"op":"extrude","name":"mass","rect":[0,0,32,32],"origin":[8,30,-4],"step":1,"depth":2},
 {"op":"auto_display"},{"op":"render","size":128,"display":"gui","transparent":true,"path":pic}]);
    let req = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"rustblock_edit","arguments":{"project":p,"ops":ops}}});
    let response: Value =
        serde_json::from_str(&handle_rpc_line(&req.to_string()).unwrap()).unwrap();
    assert_eq!(response["result"]["content"][1]["type"], "image");
    let img = image::open(pic).unwrap().to_rgba8();
    let mut count = 0;
    for (x, y, c) in img.enumerate_pixels() {
        if c[3] > 0 {
            count += 1;
            assert!((4..124).contains(&x) && (4..124).contains(&y));
        }
    }
    assert!(count > 500);
}

#[test]
fn local_paint_preserves_density_and_review_is_read_only() {
    let dir = Scratch::new();
    let p = dir.0.join("angled.rb");
    let answer=execute(&p,&[
 json!({"op":"new","id":"joint","size":32}),
 json!({"op":"part","name":"pin","size":[1,2,1],"pivot":[8,4,8],"anchor":[0.5,0,0.5],"angle":45}),
 json!({"op":"unwrap","density":2}),
 json!({"op":"paint_face","select":"pin","side":"west","palette":{"a":"abcd12","b":"123456"},"rows":["aa","ab","ba",".."]}),
 json!({"op":"export","dir":dir.0})]).unwrap();
    assert!((answer["results"][0]["opposite_anchor"][2].as_f64().unwrap() - 9.4142).abs() < 0.001);
    let before = fs::read(&p).unwrap();
    let sheet = dir.0.join("comparison.png");
    let report=execute(&p,&[json!({"op":"review","references":[dir.0.join("joint.bbmodel")],"path":sheet,"size":128,"units":6})]).unwrap();
    let r = &report["results"][0];
    assert_eq!(r["model"]["tilted"], 1);
    assert_eq!(r["model"]["median_px_per_unit"], 2.0);
    let img = image::open(sheet).unwrap().to_rgba8();
    assert!(img.pixels().any(|p| p.0 == [171, 205, 18, 255]));
    for y in 0..128 {
        for x in 0..128 {
            assert_eq!(img.get_pixel(x, y), img.get_pixel(x + 128, y));
        }
    }
    assert!(execute(&p, &[json!({"op":"unwrap","density":1})]).is_err());
    assert_eq!(before, fs::read(p).unwrap());
}

#[test]
fn detects_sprite_slices_without_forbidding_voxel_work() {
    let dir = Scratch::new();
    let p = dir.0.join("slices.rb");
    let mut ops = vec![json!({"op":"new","id":"slices","size":16})];
    for i in 0..12 {
        ops.push(json!({"op":"line","points":[[0,i],[10+i%2,i]],"color":"ff00ff"}));
    }
    ops.push(json!({"op":"extrude","name":"rows","rect":[0,0,16,12],"origin":[8,14,6],"step":0.25,"depth":1}));
    let res = execute(&p, &ops).unwrap();
    assert_eq!(res["results"][0]["model"]["thin_rows"], 12);
    assert!(!res["results"][0]["advice"].as_array().unwrap().is_empty());
}

#[test]
fn artist_ramps_stamp_across_a_join_and_survive_undo() {
    let dir = Scratch::new();
    let p = dir.0.join("study.rb");
    let pic = dir.0.join("value.png");
    let setup = json!([
    {"op":"new","id":"study","size":32},
    {"op":"part","name":"a","pivot":[8,8,7],"size":[1,2,2]},
    {"op":"part","name":"b","pivot":[8,8,9],"size":[1,2,2]},
    {"op":"unwrap","density":2},
    {"op":"ramp","name":"brass","colors":["331122","804020","ffbb33"]},
    {"op":"shade","select":"*","ramp":"brass","tone":1,"strength":0}
    ]);
    execute(&p, setup.as_array().unwrap()).unwrap();
    let res=execute(&p,&[
 json!({"op":"stamp","select":"*","sides":["west","east"],"origin":[6,9],"density":2,"ramp":"brass","rows":["  -++-  ","   ..   "]}),
 json!({"op":"shade","select":"*","ramp":"brass","tone":0,"strength":0}),
 json!({"op":"render","mode":"values","transparent":true,"path":pic,"size":64}),
 json!({"op":"export","dir":dir.0})
 ]).unwrap();
    assert_eq!(res["results"][0]["painted_texels"], 6);
    assert_eq!(res["results"][1]["painted_texels"], 2);
    let img = image::open(pic).unwrap().into_rgba8();
    assert!(img.pixels().all(|p| p[0] == p[1] && p[1] == p[2]));
    let (_, art) = import_bbmodel(&dir.0.join("study.bbmodel")).unwrap();
    assert_eq!(
        art.base_png
            .pixels()
            .filter(|p| p.0 == [255, 187, 51, 255])
            .count(),
        2
    );
    execute(&p, &[json!({"op":"undo"})]).unwrap();
    assert_eq!(
        execute(&p, &[json!({"op":"ramps"})]).unwrap()["results"][0]["brass"][1],
        "804020"
    );
}

#[test]
fn socket_casts_local_shadow_and_stamp_follows_uv_rotation() {
    let dir = Scratch::new();
    let p = dir.0.join("m.rb");
    let ops = json!([
    {"op":"new","id":"socket","size":32},
    {"op":"part","name":"plate","pivot":[8,8,8],"size":[1,2,2]},
    {"op":"part","name":"lip","pivot":[8,8,9.5],"size":[2,2,1]},
    {"op":"unwrap","density":2},
    {"op":"face","select":"plate","side":"west","rotation":90},
    {"op":"ramp","name":"iron","colors":["101010","404040","707070","aaaaaa"]},
    {"op":"shade","select":"plate","ramp":"iron","tone":2,"strength":0,"contact":0.3,"sides":["west"]},
    {"op":"stamp","select":"plate","ramp":"iron","sides":["west"],"origin":[7,9],"density":2,"rows":["3"]},
    {"op":"export","dir":dir.0}
    ]);
    execute(&p, ops.as_array().unwrap()).unwrap();
    let (model, art) = import_bbmodel(&dir.0.join("socket.bbmodel")).unwrap();
    let [l, t, r, b] = model.elements[0].faces[&rustblock::model::FaceDir::West]
        .uv
        .map(|x| (x * 2.) as u32);
    assert_eq!(art.base_png.get_pixel(r - 1, t)[0], 170);
    for x in l..r {
        assert_eq!(art.base_png.get_pixel(x, b - 1)[0], 64);
    }
    assert_eq!(art.base_png.get_pixel(l, t)[0], 112);
}
