use chrono::Local;
use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, Vec2};
use mcp_clients::{
    check_status, register_client, snippet_json, snippet_toml, unregister_client, ClientStatus,
};
use mcp_core::ServerMode;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy)]
pub enum LogLevel {
    Info,
    Success,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub time: String,
    pub level: LogLevel,
    pub msg: String,
}

pub struct LogBuffer {
    pub entries: Vec<LogEntry>,
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self { entries: Vec::new() }
    }
}

impl LogBuffer {
    pub fn push(&mut self, level: LogLevel, msg: impl Into<String>) {
        let time = Local::now().format("%H:%M:%S").to_string();
        self.entries.push(LogEntry {
            time,
            level,
            msg: msg.into(),
        });
        if self.entries.len() > 500 {
            self.entries.remove(0);
        }
    }

    pub fn info(&mut self, msg: impl Into<String>) {
        self.push(LogLevel::Info, msg);
    }
    pub fn ok(&mut self, msg: impl Into<String>) {
        self.push(LogLevel::Success, msg);
    }
    pub fn warn(&mut self, msg: impl Into<String>) {
        self.push(LogLevel::Warn, msg);
    }
    pub fn err(&mut self, msg: impl Into<String>) {
        self.push(LogLevel::Error, msg);
    }
}

pub struct EngineMeta {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub server_name: &'static str,
    pub version: &'static str,
    pub accent: Color32,
    pub default_mode: ServerMode,
}

pub trait EnginePanel {
    fn meta(&self) -> EngineMeta;
    fn status_badge(&mut self) -> (String, bool);
    fn extra_server_args(&self) -> Vec<String> {
        Vec::new()
    }
    fn on_before_activate(&mut self, _logs: &mut LogBuffer) {}
    fn render_engine_controls(&mut self, ui: &mut egui::Ui, logs: &mut LogBuffer);
}

pub struct ManagerApp<E: EnginePanel> {
    engine: E,
    mode: ServerMode,
    exe_path: PathBuf,
    clients: Vec<ClientStatus>,
    logs: LogBuffer,
    last_refresh: std::time::Instant,
    clipboard: Option<arboard::Clipboard>,
}

impl<E: EnginePanel> ManagerApp<E> {
    pub fn new(engine: E) -> Self {
        let meta = engine.meta();
        let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from(format!("{}.exe", meta.server_name)));
        let clients = check_status(meta.server_name);
        let mut logs = LogBuffer::default();
        logs.info(format!("{} v{} initialized (Rust / egui)", meta.title, meta.version));
        logs.info(format!("Executable: {}", exe_path.display()));
        Self {
            engine,
            mode: meta.default_mode,
            exe_path,
            clients,
            logs,
            last_refresh: std::time::Instant::now(),
            clipboard: arboard::Clipboard::new().ok(),
        }
    }

    fn refresh_clients(&mut self) {
        let name = self.engine.meta().server_name;
        self.clients = check_status(name);
    }

    fn apply_dark_theme(ctx: &egui::Context, accent: Color32) {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(11, 14, 20);
        visuals.window_fill = Color32::from_rgb(15, 20, 29);
        visuals.extreme_bg_color = Color32::from_rgb(8, 10, 15);
        visuals.faint_bg_color = Color32::from_rgb(19, 24, 35);
        visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(19, 24, 35);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(35, 44, 60));
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(27, 34, 48);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(45, 56, 76));
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 48, 68);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, accent);
        visuals.widgets.active.bg_fill = accent;
        visuals.selection.bg_fill = accent.linear_multiply(0.35);
        visuals.selection.stroke = Stroke::new(1.0, accent);
        ctx.set_visuals(visuals);
    }
}

pub fn run_manager<E: EnginePanel + 'static>(engine: E) -> eframe::Result {
    let meta = engine.meta();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{} v{}", meta.title, meta.version))
            .with_inner_size([920.0, 680.0])
            .with_min_inner_size([760.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        meta.title,
        options,
        Box::new(move |cc| {
            ManagerApp::<E>::apply_dark_theme(&cc.egui_ctx, meta.accent);
            Ok(Box::new(ManagerApp::new(engine)))
        }),
    )
}

fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_rgb(17, 22, 32))
        .stroke(Stroke::new(1.0, Color32::from_rgb(36, 45, 62)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
}

impl<E: EnginePanel> eframe::App for ManagerApp<E> {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last_refresh.elapsed().as_secs() >= 4 {
            self.last_refresh = std::time::Instant::now();
            self.refresh_clients();
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(800));

        let meta = self.engine.meta();
        let (status_text, online) = self.engine.status_badge();
        let accent = meta.accent;

        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(15, 19, 28))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(33, 42, 58)))
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(meta.title)
                                .size(20.0)
                                .strong()
                                .color(Color32::from_rgb(240, 244, 250)),
                        );
                        ui.label(
                            RichText::new(meta.subtitle)
                                .size(12.0)
                                .color(Color32::from_rgb(148, 163, 184)),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dot_color = if online {
                            Color32::from_rgb(34, 197, 94)
                        } else {
                            Color32::from_rgb(248, 113, 113)
                        };
                        egui::Frame::new()
                            .fill(dot_color.linear_multiply(0.14))
                            .stroke(Stroke::new(1.0, dot_color.linear_multiply(0.55)))
                            .corner_radius(CornerRadius::same(16))
                            .inner_margin(egui::Margin::symmetric(12, 5))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("●  {status_text}"))
                                        .size(12.0)
                                        .strong()
                                        .color(dot_color),
                                );
                            });
                    });
                });
            });

        egui::TopBottomPanel::bottom("terminal")
            .resizable(true)
            .default_height(155.0)
            .min_height(100.0)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(8, 10, 15))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(33, 42, 58)))
                    .inner_margin(egui::Margin::same(10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("TERMINAL LOG")
                            .size(11.0)
                            .strong()
                            .color(Color32::from_rgb(148, 163, 184)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.logs.entries.clear();
                        }
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for entry in &self.logs.entries {
                            let color = match entry.level {
                                LogLevel::Info => Color32::from_rgb(148, 163, 184),
                                LogLevel::Success => Color32::from_rgb(74, 222, 128),
                                LogLevel::Warn => Color32::from_rgb(251, 191, 36),
                                LogLevel::Error => Color32::from_rgb(248, 113, 113),
                            };
                            ui.label(
                                RichText::new(format!("[{}] {}", entry.time, entry.msg))
                                    .font(FontId::monospace(11.5))
                                    .color(color),
                            );
                        }
                    });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(11, 14, 20)).inner_margin(egui::Margin::same(14)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // Server Mode Card
                    card_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("PROTOCOL MODE")
                                    .size(11.5)
                                    .strong()
                                    .color(accent),
                            );
                            ui.add_space(12.0);
                            for m in [ServerMode::Hybrid, ServerMode::CodeMode, ServerMode::Standard] {
                                let selected = self.mode == m;
                                let btn = egui::Button::new(
                                    RichText::new(m.label())
                                        .size(12.0)
                                        .color(if selected { Color32::BLACK } else { Color32::from_rgb(226, 232, 240) }),
                                )
                                .fill(if selected { accent } else { Color32::from_rgb(27, 34, 48) })
                                .corner_radius(CornerRadius::same(6));
                                if ui.add(btn).clicked() {
                                    self.mode = m;
                                    self.logs.info(format!("Switched mode to {} ({})", m.label(), m.as_flag()));
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Copy TOML").clicked() {
                                    let s = snippet_toml(meta.server_name, &self.exe_path, self.mode);
                                    if let Some(cb) = &mut self.clipboard {
                                        let _ = cb.set_text(s);
                                    }
                                    self.logs.ok("Copied TOML snippet for Codex CLI");
                                }
                                if ui.small_button("Copy JSON").clicked() {
                                    let s = snippet_json(meta.server_name, &self.exe_path, self.mode);
                                    if let Some(cb) = &mut self.clipboard {
                                        let _ = cb.set_text(s);
                                    }
                                    self.logs.ok("Copied JSON snippet for MCP clients");
                                }
                            });
                        });
                    });

                    ui.add_space(10.0);

                    // Engine-Specific Controls Card
                    card_frame().show(ui, |ui| {
                        ui.label(
                            RichText::new("ENGINE BRIDGE")
                                .size(11.5)
                                .strong()
                                .color(accent),
                        );
                        ui.add_space(6.0);
                        self.engine.render_engine_controls(ui, &mut self.logs);
                    });

                    ui.add_space(10.0);

                    // Universal AI Clients Card
                    card_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("UNIVERSAL AI CLIENTS")
                                    .size(11.5)
                                    .strong()
                                    .color(accent),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Refresh").clicked() {
                                    self.refresh_clients();
                                    self.logs.info("Refreshed AI client configs");
                                }
                                if ui.small_button("Remove All").clicked() {
                                    for c in &self.clients {
                                        if c.configured {
                                            match unregister_client(&c.spec, meta.server_name) {
                                                Ok(true) => self.logs.warn(format!("Removed from {}", c.spec.display_name)),
                                                Ok(false) => {}
                                                Err(e) => self.logs.err(format!("{}: {e}", c.spec.display_name)),
                                            }
                                        }
                                    }
                                    self.refresh_clients();
                                }
                                if ui.small_button("Enable All Detected").clicked() {
                                    self.engine.on_before_activate(&mut self.logs);
                                    let extra = self.engine.extra_server_args();
                                    for c in &self.clients {
                                        if c.detected {
                                            match register_client(&c.spec, meta.server_name, &self.exe_path, self.mode, &extra) {
                                                Ok(p) => self.logs.ok(format!("Registered {} -> {}", c.spec.display_name, p.display())),
                                                Err(e) => self.logs.err(format!("{}: {e}", c.spec.display_name)),
                                            }
                                        }
                                    }
                                    self.refresh_clients();
                                }
                            });
                        });
                        ui.add_space(8.0);

                        egui::Grid::new("clients_grid")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                let extra = self.engine.extra_server_args();
                                let mut pending_action: Option<(usize, bool)> = None;
                                for (idx, c) in self.clients.iter().enumerate() {
                                    egui::Frame::new()
                                        .fill(Color32::from_rgb(22, 28, 40))
                                        .stroke(Stroke::new(
                                            1.0,
                                            if c.configured {
                                                Color32::from_rgb(34, 197, 94).linear_multiply(0.55)
                                            } else {
                                                Color32::from_rgb(40, 50, 68)
                                            },
                                        ))
                                        .corner_radius(CornerRadius::same(8))
                                        .inner_margin(egui::Margin::symmetric(10, 8))
                                        .show(ui, |ui| {
                                            ui.set_min_width(390.0);
                                            ui.horizontal(|ui| {
                                                let (badge, bcol) = if c.configured {
                                                    ("● ACTIVE", Color32::from_rgb(74, 222, 128))
                                                } else if c.detected {
                                                    ("○ READY", Color32::from_rgb(148, 163, 184))
                                                } else {
                                                    ("· NOT FOUND", Color32::from_rgb(100, 116, 139))
                                                };
                                                ui.vertical(|ui| {
                                                    ui.label(RichText::new(c.spec.display_name).strong().size(13.0));
                                                    ui.label(RichText::new(badge).size(10.5).color(bcol));
                                                });
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    let btn_label = if c.configured { "Remove" } else { "Activate" };
                                                    if ui.add_sized(Vec2::new(76.0, 26.0), egui::Button::new(btn_label)).clicked() {
                                                        pending_action = Some((idx, !c.configured));
                                                    }
                                                });
                                            });
                                        });
                                    if idx % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                                if let Some((idx, enable)) = pending_action {
                                    let spec = self.clients[idx].spec.clone();
                                    if enable {
                                        self.engine.on_before_activate(&mut self.logs);
                                        match register_client(&spec, meta.server_name, &self.exe_path, self.mode, &extra) {
                                            Ok(p) => self.logs.ok(format!("Activated {} -> {}", spec.display_name, p.display())),
                                            Err(e) => self.logs.err(format!("Failed {}: {e}", spec.display_name)),
                                        }
                                    } else {
                                        match unregister_client(&spec, meta.server_name) {
                                            Ok(_) => self.logs.warn(format!("Removed from {}", spec.display_name)),
                                            Err(e) => self.logs.err(format!("Failed {}: {e}", spec.display_name)),
                                        }
                                    }
                                    self.refresh_clients();
                                }
                            });
                    });
                });
            });
    }
}
