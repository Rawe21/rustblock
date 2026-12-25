use std::path::Path;
use std::process::Command;

use rustblock::connect::{connect_mcp_config, render_snippet, ClientTarget};
use rustblock::mcp::handle_rpc_line;
use serde_json::{json, Value};

const MINI_RECIPE: &str = r#"
id = "mini_dagger"
namespace = "rustblock"
archetype = "dagger"
resolution = 64

[[parts]]
kind = "shaft"
name = "grip"
material = "obsidian_leather"
from_y = -1.0
to_y = 4.0
width = 1.0
depth = 1.0
wrap_stripes = 3

[[parts]]
kind = "tapered_blade"
name = "blade"
material = "dark_forged_steel"
from_y = 4.0
to_y = 16.0
base_width = 2.2
tip_width = 0.5
thickness = 0.7
segments = 3
sharp_edge = true
"#;

#[test]
fn mcp_handles_initialize_tools_list_and_end_to_end_build_with_strict_gate() {
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1.0" }
        }
    });
    let init_resp: Value =
        serde_json::from_str(&handle_rpc_line(&init_req.to_string()).expect("init response"))
            .unwrap();
    assert_eq!(init_resp["result"]["serverInfo"]["name"], "rustblock");

    let notif = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    assert!(handle_rpc_line(&notif.to_string()).is_none());

    let list_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list"
    });
    let list_resp: Value =
        serde_json::from_str(&handle_rpc_line(&list_req.to_string()).unwrap()).unwrap();
    let tools = list_resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 6);
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for expected in [
        "rustblock_build",
        "rustblock_validate",
        "rustblock_render",
        "rustblock_export",
        "rustblock_palettes",
        "rustblock_edit",
    ] {
        assert!(names.contains(&expected), "missing MCP tool {expected}");
    }

    let tmp_dir = std::env::temp_dir().join("rustblock_mcp_test");
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let call_req = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "rustblock_build",
            "arguments": {
                "recipe_toml": MINI_RECIPE,
                "out_dir": tmp_dir.to_string_lossy(),
                "strict": true
            }
        }
    });
    let call_resp: Value =
        serde_json::from_str(&handle_rpc_line(&call_req.to_string()).unwrap()).unwrap();
    assert_ne!(call_resp["result"]["isError"], json!(true), "build error: {call_resp}");
    assert!(tmp_dir.join("mini_dagger.bbmodel").exists());
    assert!(tmp_dir.join("mini_dagger_contact_sheet.png").exists());
    assert!(tmp_dir.join("resourcepack/assets/rustblock/models/item/mini_dagger.json").exists());

    // Malformed tool call returns isError: true without panicking
    let bad_call = json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "rustblock_build",
            "arguments": {
                "recipe_toml": "id = 'INVALID CAPS!'",
                "out_dir": tmp_dir.to_string_lossy()
            }
        }
    });
    let bad_resp: Value =
        serde_json::from_str(&handle_rpc_line(&bad_call.to_string()).unwrap()).unwrap();
    assert_eq!(bad_resp["result"]["isError"], json!(true));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn connect_merges_into_existing_mcp_json_preserving_other_servers_and_writing_backup() {
    let tmp_dir = std::env::temp_dir().join("rustblock_connect_test");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let cfg_path = tmp_dir.join("mcp_config.json");
    std::fs::write(
        &cfg_path,
        r#"{
  "mcpServers": {
    "blender": { "command": "blender-mcp", "args": [] },
    "bbmodel": { "command": "node", "args": ["headless.mjs"] }
  }
}"#,
    )
    .unwrap();

    let fake_bin = Path::new("/usr/local/bin/rustblock");
    let bak = connect_mcp_config(&cfg_path, fake_bin).expect("connect_mcp_config succeeds");
    assert!(bak.exists(), "backup .bak file must be created");

    let updated: Value = serde_json::from_str(&std::fs::read_to_string(&cfg_path).unwrap()).unwrap();
    assert_eq!(updated["mcpServers"]["blender"]["command"], "blender-mcp");
    assert_eq!(updated["mcpServers"]["bbmodel"]["command"], "node");
    assert_eq!(updated["mcpServers"]["rustblock"]["command"], "/usr/local/bin/rustblock");
    assert_eq!(updated["mcpServers"]["rustblock"]["args"], json!(["mcp"]));

    let codex_snip = render_snippet(ClientTarget::Codex, fake_bin);
    assert!(codex_snip.contains("rustblock") && codex_snip.contains("mcp"));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn cli_binary_builds_renders_and_validates_from_toml_file() {
    let tmp_dir = std::env::temp_dir().join("rustblock_cli_test");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let recipe_path = tmp_dir.join("mini_dagger.toml");
    std::fs::write(&recipe_path, MINI_RECIPE).unwrap();

    let bin = env!("CARGO_BIN_EXE_rustblock");
    let out_dir = tmp_dir.join("out");

    let status = Command::new(bin)
        .args([
            "build",
            recipe_path.to_str().unwrap(),
            "--out-dir",
            out_dir.to_str().unwrap(),
        ])
        .status()
        .expect("run rustblock build");
    assert!(status.success(), "rustblock build CLI must exit 0");
    assert!(out_dir.join("mini_dagger.bbmodel").exists());
    assert!(out_dir.join("mini_dagger_contact_sheet.png").exists());

    let val_status = Command::new(bin)
        .args(["validate", out_dir.join("mini_dagger.bbmodel").to_str().unwrap()])
        .status()
        .expect("run rustblock validate");
    assert!(val_status.success(), "rustblock validate CLI must exit 0");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}
