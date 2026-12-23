#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::Result;
use eframe::egui::{self, Color32, RichText};
use mcp_clients::{all_clients, register_client, unregister_client};
use mcp_core::{serve_guarded_proxy, serve_stdio, ChildMcpBackend, ServerMode};
use mcp_ui::{run_manager, EngineMeta, EnginePanel, LogBuffer};
use std::fs;
use std::path::PathBuf;

const SERVER_NAME: &str = "roblox_studio";

fn find_latest_studio_mcp() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let versions_dir = PathBuf::from(local).join("Roblox").join("Versions");
    let entries = fs::read_dir(versions_dir).ok()?;
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let exe = e.path().join("StudioMCP.exe");
            if exe.exists() {
                let mtime = exe.metadata().ok()?.modified().ok()?;
                Some((mtime, exe))
            } else {
                None
            }
        })
        .collect();
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

struct RobloxPanel {
    studio_mcp: Option<PathBuf>,
}

impl RobloxPanel {
    fn new() -> Self {
        Self {
            studio_mcp: find_latest_studio_mcp(),
        }
    }
}

impl EnginePanel for RobloxPanel {
    fn meta(&self) -> EngineMeta {
        EngineMeta {
            title: "Roblox Studio MCP Manager",
            subtitle: "Universal Rust Proxy · Init-Order Guard + Rhai Code Mode · StudioMCP.exe",
            server_name: SERVER_NAME,
            version: env!("CARGO_PKG_VERSION"),
            accent: Color32::from_rgb(56, 189, 248),
            default_mode: ServerMode::Standard,
        }
    }

    fn status_badge(&mut self) -> (String, bool) {
        if self.studio_mcp.as_ref().is_some_and(|p| p.exists()) {
            ("STUDIOMCP FOUND".to_string(), true)
        } else {
            ("STUDIOMCP MISSING".to_string(), false)
        }
    }

    fn render_engine_controls(&mut self, ui: &mut egui::Ui, logs: &mut LogBuffer) {
        let text = self
            .studio_mcp
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "StudioMCP.exe not found in %LOCALAPPDATA%\\Roblox\\Versions".to_string());
        ui.label(RichText::new(format!("StudioMCP Binary: {text}")).size(12.5));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Re-scan Roblox Versions").clicked() {
                self.studio_mcp = find_latest_studio_mcp();
                match &self.studio_mcp {
                    Some(p) => logs.ok(format!("Found {}", p.display())),
                    None => logs.warn("No StudioMCP.exe found"),
                }
            }
            if ui.button("Browse StudioMCP.exe...").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("exe", &["exe"]).pick_file() {
                    logs.info(format!("Selected {}", p.display()));
                    self.studio_mcp = Some(p);
                }
            }
        });
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if let Some(mode) = ServerMode::from_args(&args) {
        let studio = find_latest_studio_mcp()
            .ok_or_else(|| anyhow::anyhow!("StudioMCP.exe not found in %LOCALAPPDATA%\\Roblox\\Versions"))?;
        let studio_str = studio.to_string_lossy().to_string();
        return match mode {
            ServerMode::Standard => serve_guarded_proxy(&studio_str, &[], &[]),
            ServerMode::CodeMode | ServerMode::Hybrid => {
                let backend = ChildMcpBackend::spawn(&studio_str, &[], &[])?;
                serve_stdio("roblox-studio-mcp", env!("CARGO_PKG_VERSION"), mode, backend)
            }
        };
    }

    if args.iter().any(|a| a == "--activate") {
        let exe = std::env::current_exe()?;
        for c in all_clients() {
            if c.config_path.as_ref().is_some_and(|p| p.exists() || p.parent().is_some_and(|par| par.exists())) {
                let _ = register_client(&c, SERVER_NAME, &exe, ServerMode::Standard, &[]);
                eprintln!("[roblox-mcp] Registered {}", c.display_name);
            }
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--deactivate") {
        for c in all_clients() {
            let _ = unregister_client(&c, SERVER_NAME);
        }
        return Ok(());
    }

    run_manager(RobloxPanel::new()).map_err(|e| anyhow::anyhow!("{e}"))
}
