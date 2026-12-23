use anyhow::{Context, Result};
use mcp_core::ServerMode;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{Array, DocumentMut, Item, Table, Value as TomlValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientFormat {
    JsonMcpServers,
    JsonServers,
    TomlMcpServers,
}

#[derive(Debug, Clone)]
pub struct ClientSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub config_path: Option<PathBuf>,
    pub format: ClientFormat,
}

#[derive(Debug, Clone)]
pub struct ClientStatus {
    pub spec: ClientSpec,
    pub detected: bool,
    pub configured: bool,
}

pub fn all_clients() -> Vec<ClientSpec> {
    let home = dirs::home_dir();
    let appdata = dirs::config_dir();

    vec![
        ClientSpec {
            id: "antigravity",
            display_name: "Antigravity / IDE",
            config_path: home.as_ref().map(|h| h.join(".gemini").join("config").join("mcp_config.json")),
            format: ClientFormat::JsonMcpServers,
        },
        ClientSpec {
            id: "claude-code",
            display_name: "Claude Code",
            config_path: home.as_ref().map(|h| h.join(".claude.json")),
            format: ClientFormat::JsonMcpServers,
        },
        ClientSpec {
            id: "claude-desktop",
            display_name: "Claude Desktop",
            config_path: appdata.as_ref().map(|a| a.join("Claude").join("claude_desktop_config.json")),
            format: ClientFormat::JsonMcpServers,
        },
        ClientSpec {
            id: "codex",
            display_name: "OpenAI Codex CLI",
            config_path: home.as_ref().map(|h| h.join(".codex").join("config.toml")),
            format: ClientFormat::TomlMcpServers,
        },
        ClientSpec {
            id: "cursor",
            display_name: "Cursor",
            config_path: home.as_ref().map(|h| h.join(".cursor").join("mcp.json")),
            format: ClientFormat::JsonMcpServers,
        },
        ClientSpec {
            id: "windsurf",
            display_name: "Windsurf",
            config_path: home.as_ref().map(|h| h.join(".codeium").join("windsurf").join("mcp_config.json")),
            format: ClientFormat::JsonMcpServers,
        },
        ClientSpec {
            id: "vscode",
            display_name: "VS Code (Copilot)",
            config_path: appdata.as_ref().map(|a| a.join("Code").join("User").join("mcp.json")),
            format: ClientFormat::JsonServers,
        },
        ClientSpec {
            id: "cline",
            display_name: "Cline (VS Code)",
            config_path: appdata.as_ref().map(|a| {
                a.join("Code")
                    .join("User")
                    .join("globalStorage")
                    .join("saoudrizwan.claude-dev")
                    .join("settings")
                    .join("cline_mcp_settings.json")
            }),
            format: ClientFormat::JsonMcpServers,
        },
    ]
}

fn json_key(format: ClientFormat) -> &'static str {
    match format {
        ClientFormat::JsonServers => "servers",
        _ => "mcpServers",
    }
}

pub fn check_status(server_name: &str) -> Vec<ClientStatus> {
    all_clients()
        .into_iter()
        .map(|spec| {
            let detected = spec
                .config_path
                .as_ref()
                .map(|p| p.exists() || p.parent().is_some_and(|par| par.exists()))
                .unwrap_or(false);
            let configured = spec
                .config_path
                .as_ref()
                .map(|p| is_configured(p, spec.format, server_name))
                .unwrap_or(false);
            ClientStatus {
                spec,
                detected,
                configured,
            }
        })
        .collect()
}

fn is_configured(path: &Path, format: ClientFormat, server_name: &str) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    match format {
        ClientFormat::JsonMcpServers | ClientFormat::JsonServers => {
            serde_json::from_str::<Value>(&raw)
                .ok()
                .and_then(|v| v.get(json_key(format)).and_then(|m| m.get(server_name)).cloned())
                .is_some()
        }
        ClientFormat::TomlMcpServers => raw
            .parse::<DocumentMut>()
            .ok()
            .and_then(|doc| doc.get("mcp_servers").and_then(|m| m.get(server_name)).map(|_| ()))
            .is_some(),
    }
}

fn backup_file(path: &Path) {
    if path.exists() {
        let bak = path.with_extension("bak");
        let _ = fs::copy(path, bak);
    }
}

pub fn register_client(
    spec: &ClientSpec,
    server_name: &str,
    exe_path: &Path,
    mode: ServerMode,
    extra_args: &[String],
) -> Result<PathBuf> {
    let path = spec
        .config_path
        .as_ref()
        .context("config path unavailable for this client")?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    backup_file(path);

    let cmd = exe_path.to_string_lossy().to_string();
    let mut args = vec![mode.as_flag().to_string()];
    args.extend(extra_args.iter().cloned());

    match spec.format {
        ClientFormat::JsonMcpServers | ClientFormat::JsonServers => {
            let mut root: Value = if path.exists() {
                let raw = fs::read_to_string(path)?;
                serde_json::from_str(&raw).unwrap_or_else(|_| json!({}))
            } else {
                json!({})
            };
            if !root.is_object() {
                root = json!({});
            }
            let key = json_key(spec.format);
            let obj = root.as_object_mut().unwrap();
            let entry = obj
                .entry(key.to_string())
                .or_insert_with(|| json!({}));
            if !entry.is_object() {
                *entry = json!({});
            }
            entry.as_object_mut().unwrap().insert(
                server_name.to_string(),
                json!({
                    "command": cmd,
                    "args": args,
                }),
            );
            fs::write(path, serde_json::to_string_pretty(&root)?)?;
        }
        ClientFormat::TomlMcpServers => {
            let mut doc: DocumentMut = if path.exists() {
                let raw = fs::read_to_string(path)?;
                raw.parse::<DocumentMut>().unwrap_or_default()
            } else {
                DocumentMut::new()
            };
            if !doc.contains_key("mcp_servers") {
                doc["mcp_servers"] = Item::Table(Table::new());
            }
            let mut t = Table::new();
            t["command"] = Item::Value(TomlValue::from(cmd));
            let mut arr = Array::new();
            for a in args {
                arr.push(a);
            }
            t["args"] = Item::Value(TomlValue::Array(arr));
            doc["mcp_servers"][server_name] = Item::Table(t);
            fs::write(path, doc.to_string())?;
        }
    }
    Ok(path.clone())
}

pub fn unregister_client(spec: &ClientSpec, server_name: &str) -> Result<bool> {
    let Some(path) = spec.config_path.as_ref() else {
        return Ok(false);
    };
    if !path.exists() {
        return Ok(false);
    }
    backup_file(path);
    match spec.format {
        ClientFormat::JsonMcpServers | ClientFormat::JsonServers => {
            let raw = fs::read_to_string(path)?;
            let Ok(mut root) = serde_json::from_str::<Value>(&raw) else {
                return Ok(false);
            };
            let removed = root
                .get_mut(json_key(spec.format))
                .and_then(|v| v.as_object_mut())
                .and_then(|m| m.remove(server_name))
                .is_some();
            if removed {
                fs::write(path, serde_json::to_string_pretty(&root)?)?;
            }
            Ok(removed)
        }
        ClientFormat::TomlMcpServers => {
            let raw = fs::read_to_string(path)?;
            let Ok(mut doc) = raw.parse::<DocumentMut>() else {
                return Ok(false);
            };
            let removed = doc
                .get_mut("mcp_servers")
                .and_then(|v| v.as_table_mut())
                .and_then(|t| t.remove(server_name))
                .is_some();
            if removed {
                fs::write(path, doc.to_string())?;
            }
            Ok(removed)
        }
    }
}

pub fn snippet_json(server_name: &str, exe_path: &Path, mode: ServerMode) -> String {
    let val = json!({
        "mcpServers": {
            server_name: {
                "command": exe_path.to_string_lossy(),
                "args": [mode.as_flag()]
            }
        }
    });
    serde_json::to_string_pretty(&val).unwrap_or_default()
}

pub fn snippet_toml(server_name: &str, exe_path: &Path, mode: ServerMode) -> String {
    let escaped = exe_path.to_string_lossy().replace('\\', "\\\\");
    format!(
        "[mcp_servers.{server_name}]\ncommand = \"{escaped}\"\nargs = [\"{}\"]\n",
        mode.as_flag()
    )
}
