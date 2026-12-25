use std::path::{Path, PathBuf};

use clap::ValueEnum;
use serde_json::{json, Value};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConnectError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error in config: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Config root must be a JSON object")]
    NotAnObject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ClientTarget {
    Antigravity,
    Claude,
    Codex,
    Cursor,
    PrintJson,
}

/// Safely merges `rustblock` into a JSON MCP configuration file (`mcpServers.rustblock`),
/// writing a `.rustblock.bak` backup first and preserving all existing keys/permissions.
pub fn connect_mcp_config(config_path: &Path, binary_path: &Path) -> Result<PathBuf, ConnectError> {
    if let Some(parent) = config_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let backup_path = config_path.with_extension("json.rustblock.bak");
    let mut root: Value = if config_path.exists() {
        if !backup_path.exists() {
            std::fs::copy(config_path, &backup_path)?;
        }
        let content = std::fs::read_to_string(config_path)?;
        if content.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&content)?
        }
    } else {
        if !backup_path.exists() {
            std::fs::write(&backup_path, "{}\n")?;
        }
        json!({})
    };

    let obj = root.as_object_mut().ok_or(ConnectError::NotAnObject)?;
    let servers = obj
        .entry("mcpServers".to_string())
        .or_insert_with(|| json!({}));
    let servers_obj = servers.as_object_mut().ok_or(ConnectError::NotAnObject)?;

    servers_obj.insert(
        "rustblock".to_string(),
        json!({
            "command": binary_path.to_string_lossy(),
            "args": ["mcp"]
        }),
    );

    std::fs::write(config_path, format!("{}\n", serde_json::to_string_pretty(&root)?))?;
    Ok(backup_path)
}

pub fn render_snippet(target: ClientTarget, binary_path: &Path) -> String {
    let bin = binary_path.to_string_lossy();
    match target {
        ClientTarget::Codex => format!(
            "# Add to ~/.codex/config.toml:\n[mcp_servers.rustblock]\ncommand = \"{bin}\"\nargs = [\"mcp\"]\n"
        ),
        ClientTarget::Claude => format!(
            "# Or run via Claude CLI:\nclaude mcp add rustblock -- \"{bin}\" mcp\n"
        ),
        ClientTarget::Antigravity | ClientTarget::Cursor | ClientTarget::PrintJson => {
            serde_json::to_string_pretty(&json!({
                "mcpServers": {
                    "rustblock": {
                        "command": bin,
                        "args": ["mcp"]
                    }
                }
            }))
            .unwrap_or_default()
        }
    }
}
