use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::dsl::{WeaponRecipe, parse_recipe_json, parse_recipe_toml};
use crate::export::{export_bbmodel, export_resource_pack};
use crate::gates::validate_weapon;
use crate::import::{import_bbmodel, import_java_item_json};
use crate::model::CompiledWeapon;
use crate::paint::{PaintedAssets, builtin_palettes, pack_and_paint};
use crate::raster::{
    render_animated_gif, render_animation_and_stages_strip, render_blueprint_svg,
    render_contact_sheet,
};
use crate::solver::compile_geometry;

pub struct BuildOutputs {
    pub id: String,
    pub bbmodel_path: PathBuf,
    pub pack_dir: PathBuf,
    pub contact_sheet_path: PathBuf,
    pub anim_strip_path: PathBuf,
    pub gif_path: PathBuf,
    pub svg_path: PathBuf,
    pub pack_files_count: usize,
    pub element_count: usize,
    pub stage_names: Vec<String>,
    pub anim_slots: Vec<String>,
    pub gate_report: crate::gates::GateReport,
}

pub fn execute_full_build(
    recipe: &WeaponRecipe,
    out_dir: &Path,
    strict: bool,
    panel_size: u32,
) -> Result<BuildOutputs, String> {
    let panel_size = panel_size.clamp(96, 1024);
    let mut compiled = compile_geometry(recipe).map_err(|e| e.to_string())?;
    let painted = pack_and_paint(&mut compiled, recipe).map_err(|e| e.to_string())?;
    let gate_report = validate_weapon(&compiled, Some(&painted));

    if strict && !gate_report.passed {
        return Err(format!(
            "Strict quality gate failed ({} errors): {}",
            gate_report.error_count,
            serde_json::to_string_pretty(&gate_report.violations).unwrap_or_default()
        ));
    }

    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let id = &compiled.id;

    let bbmodel_path = out_dir.join(format!("{id}.bbmodel"));
    export_bbmodel(&compiled, &painted, &bbmodel_path).map_err(|e| e.to_string())?;

    let pack_dir = out_dir.join("resourcepack");
    let pack_files =
        export_resource_pack(&compiled, &painted, &pack_dir).map_err(|e| e.to_string())?;

    let contact_sheet = render_contact_sheet(&compiled, &painted, panel_size);
    let contact_sheet_path = out_dir.join(format!("{id}_contact_sheet.png"));
    contact_sheet
        .save(&contact_sheet_path)
        .map_err(|e| e.to_string())?;

    let anim_strip = render_animation_and_stages_strip(&compiled, &painted, panel_size.min(224));
    let anim_strip_path = out_dir.join(format!("{id}_anim_strip.png"));
    anim_strip
        .save(&anim_strip_path)
        .map_err(|e| e.to_string())?;

    let gif_bytes = render_animated_gif(&compiled, &painted, 160);
    let gif_path = out_dir.join(format!("{id}_preview.gif"));
    std::fs::write(&gif_path, gif_bytes).map_err(|e| e.to_string())?;

    let svg_str = render_blueprint_svg(&compiled);
    let svg_path = out_dir.join(format!("{id}_blueprint.svg"));
    std::fs::write(&svg_path, svg_str).map_err(|e| e.to_string())?;

    Ok(BuildOutputs {
        id: compiled.id.clone(),
        bbmodel_path,
        pack_dir,
        contact_sheet_path,
        anim_strip_path,
        gif_path,
        svg_path,
        pack_files_count: pack_files.len(),
        element_count: compiled.elements.len(),
        stage_names: compiled.stages.iter().map(|s| s.name.clone()).collect(),
        anim_slots: painted
            .anim_layers
            .iter()
            .map(|a| a.slot_key.clone())
            .collect(),
        gate_report,
    })
}

pub fn load_any_model(
    path: &Path,
    pack_root: Option<&Path>,
) -> Result<(CompiledWeapon, PaintedAssets), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "bbmodel" => import_bbmodel(path).map_err(|e| e.to_string()),
        "json" => import_java_item_json(path, pack_root).map_err(|e| e.to_string()),
        "toml" => {
            let txt = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let rec = parse_recipe_toml(&txt).map_err(|e| e.to_string())?;
            let mut c = compile_geometry(&rec).map_err(|e| e.to_string())?;
            let p = pack_and_paint(&mut c, &rec).map_err(|e| e.to_string())?;
            Ok((c, p))
        }
        _ => Err(format!(
            "Unsupported file extension '{ext}'; expected .bbmodel, .json, or .toml"
        )),
    }
}

fn mcp_tools_manifest() -> Value {
    json!([
        {"name":"rustblock_edit","description":include_str!("../docs/editor.md"),"inputSchema":{"type":"object","required":["project","ops"],"properties":{"inline":{"type":"boolean","default":true},"project":{"type":"string"},"ops":{"type":"array","minItems":1,"items":{"type":"object","required":["op"],"properties":{"op":{"type":"string"}}}}}}},
        {
            "name": "rustblock_build",
            "description": "Compile a declarative Blockbench-style weapon/item recipe (TOML or JSON) into a zero-clipping .bbmodel, Minecraft Resource Pack (.json + discrete pixel-art .png + .mcmeta flipbooks + _e.png emissives + #2 pose stages), and <10ms 6-view/in-hand contact sheet + animation strip PNGs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "recipe_toml": { "type": "string", "description": "Inline TOML weapon recipe." },
                    "recipe_json": { "type": "string", "description": "Inline JSON weapon recipe." },
                    "recipe_path": { "type": "string", "description": "Path to a .toml or .json recipe file." },
                    "out_dir": { "type": "string", "description": "Output directory for .bbmodel, resourcepack/, and preview PNGs." },
                    "strict": { "type": "boolean", "default": true, "description": "Reject build if any Z-fight, bounds, or UV gate fails." },
                    "panel_size": { "type": "integer", "default": 256, "description": "Pixel size of each contact-sheet viewport." }
                },
                "required": ["out_dir"]
            }
        },
        {
            "name": "rustblock_validate",
            "description": "Run strict 3D coplanar Z-fighting, connectivity, Java [-16,32]/angle rules, and UV gates on any .bbmodel, Java Item .json, or recipe .toml.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "Path to .bbmodel, .json, or .toml." },
                    "pack_root": { "type": "string", "description": "Optional resource pack root for resolving Java item PNGs." }
                },
                "required": ["file"]
            }
        },
        {
            "name": "rustblock_render",
            "description": "Render a zero-GPU 6-panel contact sheet (Side, Front, 3/4 Hero, GUI Slot, 1st-Person Hand, 3rd-Person In-Hand), flipbook/stage strip PNG, GIF, and 2D SVG blueprint for any .bbmodel, Java .json, or .toml.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "Path to .bbmodel, .json, or .toml." },
                    "out_dir": { "type": "string", "description": "Directory to save rendered PNG/GIF/SVG previews." },
                    "pack_root": { "type": "string", "description": "Optional resource pack root for Java .json textures." },
                    "panel_size": { "type": "integer", "default": 256 }
                },
                "required": ["file", "out_dir"]
            }
        },
        {
            "name": "rustblock_export",
            "description": "Export any .bbmodel or .toml recipe into both an editable Blockbench .bbmodel and a complete Vanilla/ItemsAdder/Nexo Minecraft resource pack directory.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": { "type": "string", "description": "Input .bbmodel, .json, or .toml." },
                    "out_dir": { "type": "string", "description": "Destination directory." },
                    "pack_root": { "type": "string", "description": "Optional resource pack root when exporting from a Java Item .json." }
                },
                "required": ["file", "out_dir"]
            }
        },
        {
            "name": "rustblock_palettes",
            "description": "List built-in 5-stop hue-shifted pixel-art palettes, part primitives, and .mcmeta animation generators.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }
    ])
}

fn tool_ok(payload: Value) -> Value {
    json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
        }],
        "isError": false
    })
}

fn tool_err(msg: String) -> Value {
    json!({
        "content": [{
            "type": "text",
            "text": msg
        }],
        "isError": true
    })
}

fn call_tool(name: &str, args: &Value) -> Value {
    match name {
        "rustblock_edit" => match (args["project"].as_str(), args["ops"].as_array()) {
            (Some(path), Some(ops)) => match crate::editor::execute(Path::new(path), ops) {
                Ok(v) => {
                    let mut reply = tool_ok(v);
                    if args["inline"] != false {
                        use base64::Engine;
                        for op in ops
                            .iter()
                            .filter(|op| {
                                matches!(
                                    op["op"].as_str(),
                                    Some("render" | "texture_preview" | "review")
                                )
                            })
                            .take(6)
                        {
                            if let Some(path) = op["path"].as_str()
                                && let Ok(data) = std::fs::read(path)
                                && data.starts_with(b"\x89PNG")
                                && data.len() <= 4_194_304
                            {
                                reply["content"].as_array_mut().unwrap().push(json!({"type":"image","mimeType":"image/png","data":base64::engine::general_purpose::STANDARD.encode(data)}));
                            }
                        }
                    }
                    reply
                }
                Err(e) => tool_err(e.to_string()),
            },
            _ => tool_err("expected project path and ops array".into()),
        },
        "rustblock_palettes" => {
            let pals: Vec<Value> = builtin_palettes()
                .into_iter()
                .map(|p| {
                    let hexes: Vec<String> = p
                        .stops
                        .iter()
                        .map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
                        .collect();
                    json!({ "name": p.name, "stops": hexes })
                })
                .collect();
            tool_ok(json!({
                "palettes": pals,
                "parts": ["box", "shaft", "tapered_blade", "swept_horn", "bevel_diamond", "caged_core", "cutout_sheet", "surface_decal"],
                "anim_fx": ["flame", "lightning", "magma_flow", "edge_sheen", "swaying_leaves", "void_embers", "pulse_gem"]
            }))
        }

        "rustblock_build" => {
            let Some(out_dir_str) = args["out_dir"].as_str() else {
                return tool_err("Missing required string parameter 'out_dir'".to_string());
            };
            let recipe_res: Result<WeaponRecipe, String> =
                if let Some(t) = args["recipe_toml"].as_str() {
                    parse_recipe_toml(t).map_err(|e| e.to_string())
                } else if let Some(j) = args["recipe_json"].as_str() {
                    parse_recipe_json(j).map_err(|e| e.to_string())
                } else if let Some(p) = args["recipe_path"].as_str() {
                    match std::fs::read_to_string(p) {
                        Ok(txt) => {
                            if p.to_ascii_lowercase().ends_with(".json") {
                                parse_recipe_json(&txt).map_err(|e| e.to_string())
                            } else {
                                parse_recipe_toml(&txt).map_err(|e| e.to_string())
                            }
                        }
                        Err(e) => Err(format!("Failed reading recipe_path '{p}': {e}")),
                    }
                } else {
                    Err("Provide one of 'recipe_toml', 'recipe_json', or 'recipe_path'".to_string())
                };

            let recipe = match recipe_res {
                Ok(r) => r,
                Err(e) => return tool_err(e),
            };
            let strict = args["strict"].as_bool().unwrap_or(true);
            let panel_size = (args["panel_size"].as_u64().unwrap_or(256) as u32).clamp(96, 1024);

            match execute_full_build(&recipe, Path::new(out_dir_str), strict, panel_size) {
                Ok(res) => tool_ok(json!({
                    "id": res.id,
                    "elements": res.element_count,
                    "stages": res.stage_names,
                    "anim_slots": res.anim_slots,
                    "bbmodel": res.bbmodel_path,
                    "resourcepack": res.pack_dir,
                    "resourcepack_files": res.pack_files_count,
                    "contact_sheet_png": res.contact_sheet_path,
                    "anim_strip_png": res.anim_strip_path,
                    "preview_gif": res.gif_path,
                    "blueprint_svg": res.svg_path,
                    "validation": res.gate_report,
                })),
                Err(e) => tool_err(e),
            }
        }

        "rustblock_validate" => {
            let Some(file_str) = args["file"].as_str() else {
                return tool_err("Missing required parameter 'file'".to_string());
            };
            let pack_root = args["pack_root"].as_str().map(Path::new);
            match load_any_model(Path::new(file_str), pack_root) {
                Ok((compiled, painted)) => {
                    let rep = validate_weapon(&compiled, Some(&painted));
                    tool_ok(serde_json::to_value(rep).unwrap_or_default())
                }
                Err(e) => tool_err(e),
            }
        }

        "rustblock_render" => {
            let Some(file_str) = args["file"].as_str() else {
                return tool_err("Missing required parameter 'file'".to_string());
            };
            let Some(out_dir_str) = args["out_dir"].as_str() else {
                return tool_err("Missing required parameter 'out_dir'".to_string());
            };
            let pack_root = args["pack_root"].as_str().map(Path::new);
            let panel_size = (args["panel_size"].as_u64().unwrap_or(256) as u32).clamp(96, 1024);
            match load_any_model(Path::new(file_str), pack_root) {
                Ok((compiled, painted)) => {
                    let out_dir = Path::new(out_dir_str);
                    if let Err(e) = std::fs::create_dir_all(out_dir) {
                        return tool_err(e.to_string());
                    }
                    let id = &compiled.id;
                    let cs_path = out_dir.join(format!("{id}_contact_sheet.png"));
                    let st_path = out_dir.join(format!("{id}_anim_strip.png"));
                    let gif_path = out_dir.join(format!("{id}_preview.gif"));
                    let svg_path = out_dir.join(format!("{id}_blueprint.svg"));

                    if let Err(e) =
                        render_contact_sheet(&compiled, &painted, panel_size).save(&cs_path)
                    {
                        return tool_err(e.to_string());
                    }
                    if let Err(e) =
                        render_animation_and_stages_strip(&compiled, &painted, panel_size.min(224))
                            .save(&st_path)
                    {
                        return tool_err(e.to_string());
                    }
                    if let Err(e) =
                        std::fs::write(&gif_path, render_animated_gif(&compiled, &painted, 160))
                    {
                        return tool_err(e.to_string());
                    }
                    if let Err(e) = std::fs::write(&svg_path, render_blueprint_svg(&compiled)) {
                        return tool_err(e.to_string());
                    }
                    tool_ok(json!({
                        "id": id,
                        "contact_sheet_png": cs_path,
                        "anim_strip_png": st_path,
                        "preview_gif": gif_path,
                        "blueprint_svg": svg_path,
                    }))
                }
                Err(e) => tool_err(e),
            }
        }

        "rustblock_export" => {
            let Some(file_str) = args["file"].as_str() else {
                return tool_err("Missing required parameter 'file'".to_string());
            };
            let Some(out_dir_str) = args["out_dir"].as_str() else {
                return tool_err("Missing required parameter 'out_dir'".to_string());
            };
            let pack_root = args["pack_root"].as_str().map(Path::new);
            match load_any_model(Path::new(file_str), pack_root) {
                Ok((compiled, painted)) => {
                    let out_dir = Path::new(out_dir_str);
                    let bb_path = out_dir.join(format!("{}.bbmodel", compiled.id));
                    let pack_dir = out_dir.join("resourcepack");
                    if let Err(e) = export_bbmodel(&compiled, &painted, &bb_path) {
                        return tool_err(e.to_string());
                    }
                    match export_resource_pack(&compiled, &painted, &pack_dir) {
                        Ok(files) => tool_ok(json!({
                            "bbmodel": bb_path,
                            "resourcepack": pack_dir,
                            "files_written": files.len()
                        })),
                        Err(e) => tool_err(e.to_string()),
                    }
                }
                Err(e) => tool_err(e),
            }
        }

        other => tool_err(format!("Unknown tool '{other}'")),
    }
}

pub fn handle_rpc_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let req: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => {
            return Some(
                json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                })
                .to_string(),
            );
        }
    };

    if !req.is_object() {
        return Some(
            json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32600, "message": "Invalid Request: expected JSON object" }
            })
            .to_string(),
        );
    }

    let id = req.get("id").cloned();
    let Some(method) = req.get("method").and_then(|m| m.as_str()) else {
        return Some(
            json!({
                "jsonrpc": "2.0",
                "id": id.unwrap_or(Value::Null),
                "error": { "code": -32600, "message": "Invalid Request: missing string 'method'" }
            })
            .to_string(),
        );
    };

    // Notifications carry no `id` and expect no response
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let req_id = id.unwrap_or(Value::Null);

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": req["params"]["protocolVersion"].as_str().unwrap_or("2024-11-05"),
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "rustblock",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": mcp_tools_manifest()
        })),
        "tools/call" => {
            let tname = req["params"]["name"].as_str().unwrap_or("");
            let targs = &req["params"]["arguments"];
            Ok(call_tool(tname, targs))
        }
        _ => Err(json!({
            "code": -32601,
            "message": format!("Method not found: {method}")
        })),
    };

    let resp = match result {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": res
        }),
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": err
        }),
    };
    Some(resp.to_string())
}

pub const MAX_RPC_BYTES: usize = 16 * 1024 * 1024;

pub fn run_stdio_server() -> io::Result<()> {
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let stdout = io::stdout();
    let mut writer = stdout.lock();

    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        if line.to_ascii_lowercase().starts_with("content-length:") {
            let len_str = line.split_once(':').map(|(_, v)| v.trim()).unwrap_or("0");
            let content_len: usize = match len_str.parse() {
                Ok(v) => v,
                Err(_) => {
                    let err_resp = json!({
                        "jsonrpc": "2.0",
                        "id": null,
                        "error": { "code": -32600, "message": "Invalid Content-Length header" }
                    })
                    .to_string();
                    write!(
                        writer,
                        "Content-Length: {}\r\n\r\n{}",
                        err_resp.len(),
                        err_resp
                    )?;
                    writer.flush()?;
                    break;
                }
            };
            loop {
                let mut hdr = String::new();
                if reader.read_line(&mut hdr)? == 0 || hdr.trim().is_empty() {
                    break;
                }
            }
            if content_len > MAX_RPC_BYTES {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32600, "message": format!("Content-Length {content_len} exceeds {MAX_RPC_BYTES} byte limit") }
                })
                .to_string();
                write!(
                    writer,
                    "Content-Length: {}\r\n\r\n{}",
                    err_resp.len(),
                    err_resp
                )?;
                writer.flush()?;
                break;
            }
            let mut body = vec![0u8; content_len];
            io::Read::read_exact(&mut reader, &mut body)?;
            let body_str = String::from_utf8_lossy(&body);
            if let Some(resp) = handle_rpc_line(&body_str) {
                write!(writer, "Content-Length: {}\r\n\r\n{}", resp.len(), resp)?;
                writer.flush()?;
            }
        } else if let Some(resp) = handle_rpc_line(&line) {
            writeln!(writer, "{resp}")?;
            writer.flush()?;
        }
    }
    Ok(())
}
