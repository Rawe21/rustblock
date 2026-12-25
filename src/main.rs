use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rustblock::connect::{ClientTarget, connect_mcp_config, render_snippet};
use rustblock::dsl::{parse_recipe_json, parse_recipe_toml};
use rustblock::export::{export_bbmodel, export_resource_pack};
use rustblock::gates::validate_weapon;
use rustblock::mcp::{execute_full_build, load_any_model, run_stdio_server};
use rustblock::paint::builtin_palettes;
use rustblock::raster::{
    render_animated_gif, render_animation_and_stages_strip, render_blueprint_svg,
    render_contact_sheet,
};

#[derive(Parser)]
#[command(
    name = "rustblock",
    version,
    about = "Pure-Rust Blockbench-style 3D weapon/item compiler, discrete pixel-art painter, validator, <10ms previewer, and MCP server"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Edit a persistent project with JSON operations (inline, @file or - for stdin)
    Edit { project: PathBuf, ops: String },
    /// Compile a TOML/JSON weapon recipe into .bbmodel, Minecraft resource pack, and preview PNGs/GIF/SVG
    Build {
        /// Path to .toml or .json recipe
        recipe: PathBuf,
        /// Output directory
        #[arg(long, default_value = "./out")]
        out_dir: PathBuf,
        /// Allow build even if quality gates report errors
        #[arg(long, default_value_t = false)]
        no_strict: bool,
        /// Viewport size per panel in contact sheet
        #[arg(long, default_value_t = 256)]
        panel_size: u32,
    },
    /// Run strict 3D coplanar Z-fight, connectivity, Java bounds, and UV gates
    Validate {
        /// Path to .bbmodel, Java Item .json, or recipe .toml
        file: PathBuf,
        /// Optional resource pack root when validating a Java Item .json
        #[arg(long)]
        pack_root: Option<PathBuf>,
    },
    /// Render 6-view + in-hand contact sheet, flipbook/stage strip, GIF, and 2D SVG blueprint
    Render {
        /// Path to .bbmodel, Java Item .json, or recipe .toml
        file: PathBuf,
        /// Output directory for previews
        #[arg(long, default_value = "./previews")]
        out_dir: PathBuf,
        /// Optional resource pack root when rendering a Java Item .json
        #[arg(long)]
        pack_root: Option<PathBuf>,
        /// Viewport size per panel
        #[arg(long, default_value_t = 256)]
        panel_size: u32,
    },
    /// Export any .bbmodel or .toml into both .bbmodel and a Minecraft resource pack directory
    Export {
        file: PathBuf,
        #[arg(long, default_value = "./export")]
        out_dir: PathBuf,
    },
    /// List built-in discrete 5-stop pixel-art palettes
    Palettes,
    /// Run the JSON-RPC 2.0 stdio Model Context Protocol (MCP) server
    Mcp,
    /// Register rustblock MCP server into Antigravity, Claude, or print snippet for Codex/Cursor/other AI clients
    Connect {
        #[arg(value_enum)]
        target: ClientTarget,
        /// Optional explicit config file path override
        #[arg(long)]
        config: Option<PathBuf>,
    },
}

fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Commands::Edit { project, ops } => {
            let result = (|| -> Result<_, Box<dyn std::error::Error>> {
                let raw = if ops == "-" {
                    std::io::read_to_string(std::io::stdin())?
                } else if let Some(file) = ops.strip_prefix('@') {
                    std::fs::read_to_string(file)?
                } else {
                    ops
                };
                let value: serde_json::Value = serde_json::from_str(&raw)?;
                let batch = value
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(std::slice::from_ref(&value));
                rustblock::editor::execute(&project, batch)
            })();
            match result {
                Ok(v) => {
                    println!("{v}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Commands::Build {
            recipe,
            out_dir,
            no_strict,
            panel_size,
        } => {
            let text = match std::fs::read_to_string(&recipe) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("Error reading {}: {e}", recipe.display());
                    return ExitCode::FAILURE;
                }
            };
            let is_json = recipe
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("json"))
                == Some(true);
            let parsed = if is_json {
                parse_recipe_json(&text)
            } else {
                parse_recipe_toml(&text)
            };
            let rec = match parsed {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            };
            match execute_full_build(&rec, &out_dir, !no_strict, panel_size) {
                Ok(res) => {
                    println!(
                        "Built '{}' ({} elements, {} stages, {} anim layers) -> {}",
                        res.id,
                        res.element_count,
                        res.stage_names.len(),
                        res.anim_slots.len(),
                        out_dir.display()
                    );
                    println!("  .bbmodel:       {}", res.bbmodel_path.display());
                    println!(
                        "  resourcepack:   {} ({} files)",
                        res.pack_dir.display(),
                        res.pack_files_count
                    );
                    println!("  contact sheet:  {}", res.contact_sheet_path.display());
                    println!("  anim/stages:    {}", res.anim_strip_path.display());
                    println!("  preview GIF:    {}", res.gif_path.display());
                    println!("  blueprint SVG:  {}", res.svg_path.display());
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("Build failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }

        Commands::Validate { file, pack_root } => {
            match load_any_model(&file, pack_root.as_deref()) {
                Ok((compiled, painted)) => {
                    let report = validate_weapon(&compiled, Some(&painted));
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&report).unwrap_or_default()
                    );
                    if report.passed {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                Err(e) => {
                    eprintln!("Validation load error: {e}");
                    ExitCode::FAILURE
                }
            }
        }

        Commands::Render {
            file,
            out_dir,
            pack_root,
            panel_size,
        } => match load_any_model(&file, pack_root.as_deref()) {
            Ok((compiled, painted)) => {
                if let Err(e) = std::fs::create_dir_all(&out_dir) {
                    eprintln!("Failed creating {}: {e}", out_dir.display());
                    return ExitCode::FAILURE;
                }
                let panel_size = panel_size.clamp(96, 1024);
                let id = &compiled.id;
                let cs = out_dir.join(format!("{id}_contact_sheet.png"));
                let st = out_dir.join(format!("{id}_anim_strip.png"));
                let gf = out_dir.join(format!("{id}_preview.gif"));
                let sv = out_dir.join(format!("{id}_blueprint.svg"));

                if let Err(e) = render_contact_sheet(&compiled, &painted, panel_size).save(&cs) {
                    eprintln!("Save error: {e}");
                    return ExitCode::FAILURE;
                }
                if let Err(e) =
                    render_animation_and_stages_strip(&compiled, &painted, panel_size.min(224))
                        .save(&st)
                {
                    eprintln!("Save error: {e}");
                    return ExitCode::FAILURE;
                }
                if let Err(e) = std::fs::write(&gf, render_animated_gif(&compiled, &painted, 160)) {
                    eprintln!("Save GIF error: {e}");
                    return ExitCode::FAILURE;
                }
                if let Err(e) = std::fs::write(&sv, render_blueprint_svg(&compiled)) {
                    eprintln!("Save SVG error: {e}");
                    return ExitCode::FAILURE;
                }
                println!("Rendered '{}' previews -> {}", id, out_dir.display());
                println!("  {}", cs.display());
                println!("  {}", st.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("Render error: {e}");
                ExitCode::FAILURE
            }
        },

        Commands::Export { file, out_dir } => match load_any_model(&file, None) {
            Ok((compiled, painted)) => {
                let bb = out_dir.join(format!("{}.bbmodel", compiled.id));
                let rp = out_dir.join("resourcepack");
                if let Err(e) = export_bbmodel(&compiled, &painted, &bb) {
                    eprintln!("Export bbmodel failed: {e}");
                    return ExitCode::FAILURE;
                }
                match export_resource_pack(&compiled, &painted, &rp) {
                    Ok(files) => {
                        println!(
                            "Exported {} and {} resourcepack files to {}",
                            bb.display(),
                            files.len(),
                            out_dir.display()
                        );
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("Export resourcepack failed: {e}");
                        ExitCode::FAILURE
                    }
                }
            }
            Err(e) => {
                eprintln!("Load error: {e}");
                ExitCode::FAILURE
            }
        },

        Commands::Palettes => {
            for p in builtin_palettes() {
                let stops: Vec<String> = p
                    .stops
                    .iter()
                    .map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
                    .collect();
                println!("{:<20} {}", p.name, stops.join(" -> "));
            }
            ExitCode::SUCCESS
        }

        Commands::Mcp => match run_stdio_server() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("MCP server I/O error: {e}");
                ExitCode::FAILURE
            }
        },

        Commands::Connect { target, config } => {
            let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("rustblock"));
            match target {
                ClientTarget::Antigravity => {
                    let cfg =
                        config.unwrap_or_else(|| home_dir().join(".gemini/config/mcp_config.json"));
                    match connect_mcp_config(&cfg, &exe) {
                        Ok(bak) => {
                            println!(
                                "Connected rustblock ({}) to Antigravity config {} (backup: {})",
                                exe.display(),
                                cfg.display(),
                                bak.display()
                            );
                            ExitCode::SUCCESS
                        }
                        Err(e) => {
                            eprintln!("Connect failed: {e}");
                            ExitCode::FAILURE
                        }
                    }
                }
                ClientTarget::Claude => {
                    let cfg = config.unwrap_or_else(|| home_dir().join(".claude.json"));
                    match connect_mcp_config(&cfg, &exe) {
                        Ok(bak) => {
                            println!(
                                "Connected rustblock ({}) to Claude config {} (backup: {})",
                                exe.display(),
                                cfg.display(),
                                bak.display()
                            );
                            ExitCode::SUCCESS
                        }
                        Err(e) => {
                            eprintln!("Connect failed: {e}");
                            ExitCode::FAILURE
                        }
                    }
                }
                ClientTarget::Cursor => {
                    if let Some(cfg) = config {
                        match connect_mcp_config(&cfg, &exe) {
                            Ok(bak) => {
                                println!(
                                    "Connected rustblock to {} (backup: {})",
                                    cfg.display(),
                                    bak.display()
                                );
                                ExitCode::SUCCESS
                            }
                            Err(e) => {
                                eprintln!("Connect failed: {e}");
                                ExitCode::FAILURE
                            }
                        }
                    } else {
                        println!("{}", render_snippet(ClientTarget::Cursor, Path::new(&exe)));
                        ExitCode::SUCCESS
                    }
                }
                ClientTarget::Codex | ClientTarget::PrintJson => {
                    println!("{}", render_snippet(target, Path::new(&exe)));
                    ExitCode::SUCCESS
                }
            }
        }
    }
}
