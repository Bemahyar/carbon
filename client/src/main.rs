#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod flags;
mod parser;
mod storage;
mod sysproxy;

use core::CoreManager;
use eframe::egui;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use storage::{AppConfig, Profile, ProxyMode, SubInfo};

// Clean Minimal Dark Palette
const BG_MAIN: egui::Color32 = egui::Color32::from_rgb(16, 18, 23);
const BG_SURFACE: egui::Color32 = egui::Color32::from_rgb(23, 26, 34);
const BG_HOVER: egui::Color32 = egui::Color32::from_rgb(31, 35, 46);
const BG_INPUT: egui::Color32 = egui::Color32::from_rgb(13, 15, 20);
const BORDER: egui::Color32 = egui::Color32::from_rgb(40, 45, 58);

const TEXT_MAIN: egui::Color32 = egui::Color32::from_rgb(240, 244, 248);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(138, 148, 166);

const ACCENT: egui::Color32 = egui::Color32::from_rgb(59, 130, 246);
const GREEN: egui::Color32 = egui::Color32::from_rgb(16, 185, 129);
const AMBER: egui::Color32 = egui::Color32::from_rgb(245, 158, 11);
const RED: egui::Color32 = egui::Color32::from_rgb(239, 68, 68);

#[derive(PartialEq, Eq, Clone, Copy)]
enum View {
    Main,
    Subs,
    Logs,
}

enum ImportMsg {
    Single(Result<(Vec<Profile>, Option<SubInfo>), String>),
    Refreshed(Vec<Profile>, Vec<SubInfo>, usize),
}

enum PingMsg {
    One(usize, Option<u32>),
    Done,
}

struct ProxyApp {
    config: AppConfig,
    core: CoreManager,
    view: View,
    connected_at: Option<Instant>,
    import_text: String,
    search_text: String,
    status_msg: String,
    is_loading: bool,
    is_pinging: bool,
    import_tx: Sender<ImportMsg>,
    import_rx: Receiver<ImportMsg>,
    ping_tx: Sender<PingMsg>,
    ping_rx: Receiver<PingMsg>,
}

impl ProxyApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        load_system_fonts(&cc.egui_ctx);
        apply_minimal_theme(&cc.egui_ctx);
        let mut config = AppConfig::load();
        for p in &mut config.profiles {
            parser::enrich_profile(p);
        }
        let (import_tx, import_rx) = mpsc::channel();
        let (ping_tx, ping_rx) = mpsc::channel();
        Self {
            config,
            core: CoreManager::new(),
            view: View::Main,
            connected_at: None,
            import_text: String::new(),
            search_text: String::new(),
            status_msg: "Ready".into(),
            is_loading: false,
            is_pinging: false,
            import_tx,
            import_rx,
            ping_tx,
            ping_rx,
        }
    }

    fn start_import(&mut self, ctx: &egui::Context) {
        let input = self.import_text.trim().to_string();
        if input.is_empty() || self.is_loading {
            return;
        }
        self.is_loading = true;
        self.status_msg = "Importing...".into();
        let tx = self.import_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let res = parser::import_input(&input);
            let _ = tx.send(ImportMsg::Single(res));
            ctx_clone.request_repaint();
        });
    }

    fn start_refresh_subs(&mut self, ctx: &egui::Context) {
        if self.config.subscriptions.is_empty() {
            self.status_msg = "No saved subscriptions.".into();
            return;
        }
        if self.is_loading {
            return;
        }
        self.is_loading = true;
        self.status_msg = "Updating subscriptions...".into();
        let urls = self.config.subscriptions.clone();
        let tx = self.import_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let mut all_profiles = Vec::new();
            let mut all_infos = Vec::new();
            let mut ok_count = 0usize;

            for url in urls {
                if let Ok((profiles, info_opt)) = parser::import_input(&url) {
                    ok_count += 1;
                    all_profiles.extend(profiles);
                    if let Some(info) = info_opt {
                        all_infos.push(info);
                    }
                }
            }
            let _ = tx.send(ImportMsg::Refreshed(all_profiles, all_infos, ok_count));
            ctx_clone.request_repaint();
        });
    }

    fn start_ping_all(&mut self, ctx: &egui::Context) {
        if self.config.profiles.is_empty() || self.is_pinging {
            return;
        }
        self.is_pinging = true;
        self.status_msg = "Testing ping...".into();
        let targets: Vec<(usize, String, u16)> = self
            .config
            .profiles
            .iter()
            .enumerate()
            .map(|(i, p)| (i, p.server.clone(), p.port))
            .collect();

        let tx = self.ping_tx.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let mut handles = Vec::new();
            for (idx, host, port) in targets {
                let tx_i = tx.clone();
                let ctx_i = ctx_clone.clone();
                handles.push(thread::spawn(move || {
                    let ms = tcp_ping(&host, port);
                    let _ = tx_i.send(PingMsg::One(idx, ms));
                    ctx_i.request_repaint();
                }));
            }
            for h in handles {
                let _ = h.join();
            }
            let _ = tx.send(PingMsg::Done);
            ctx_clone.request_repaint();
        });
    }

    fn connect_selected(&mut self) {
        if let Some(idx) = self.config.selected_index {
            if let Some(profile) = self.config.profiles.get(idx).cloned() {
                match self.core.start(
                    &profile.uri,
                    self.config.proxy_mode,
                    self.config.local_port,
                    self.config.bypass_iran,
                ) {
                    Ok(_) => {
                        self.connected_at = Some(Instant::now());
                        self.status_msg =
                            format!("Connected: {}", flags::clean_display_name(&profile.name));
                    }
                    Err(e) => {
                        self.connected_at = None;
                        self.status_msg = e;
                    }
                }
            }
        } else {
            self.status_msg = "Select a server first.".into();
        }
    }

    fn poll_background(&mut self) {
        while let Ok(msg) = self.import_rx.try_recv() {
            self.is_loading = false;
            match msg {
                ImportMsg::Single(Ok((new_profiles, sub_info))) => {
                    let count = new_profiles.len();
                    if let Some(info) = sub_info {
                        self.config
                            .profiles
                            .retain(|p| p.sub_url.as_deref() != Some(info.url.as_str()));
                        if !self.config.subscriptions.contains(&info.url) {
                            self.config.subscriptions.push(info.url.clone());
                        }
                        self.config.sub_infos.retain(|s| s.url != info.url);
                        self.config.sub_infos.push(info);
                    }
                    self.config.profiles.extend(new_profiles);
                    if self.config.selected_index.is_none() && !self.config.profiles.is_empty() {
                        self.config.selected_index = Some(0);
                    }
                    self.config.save();
                    self.import_text.clear();
                    self.status_msg = format!("Imported {} server(s).", count);
                }
                ImportMsg::Single(Err(err)) => {
                    self.status_msg = err;
                }
                ImportMsg::Refreshed(sub_profiles, sub_infos, ok_count) => {
                    if ok_count > 0 {
                        self.config.profiles.retain(|p| p.sub_url.is_none());
                        self.config.profiles.extend(sub_profiles);
                        self.config.sub_infos = sub_infos;
                        if !self.config.profiles.is_empty() {
                            self.config.selected_index = Some(0);
                        }
                        self.config.save();
                        self.status_msg = format!(
                            "Updated {} sub(s) • {} servers",
                            ok_count,
                            self.config.profiles.len()
                        );
                    } else {
                        self.status_msg = "Failed to update subscriptions.".into();
                    }
                }
            }
        }

        let mut ping_changed = false;
        while let Ok(msg) = self.ping_rx.try_recv() {
            match msg {
                PingMsg::One(idx, ms) => {
                    if let Some(p) = self.config.profiles.get_mut(idx) {
                        p.ping_ms = ms;
                        ping_changed = true;
                    }
                }
                PingMsg::Done => {
                    self.is_pinging = false;
                    self.status_msg = "Ping finished.".into();
                    ping_changed = true;
                }
            }
        }
        if ping_changed {
            self.config.save();
        }
    }

    fn ui_main(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, is_running: bool) {
        let selected_profile = self
            .config
            .selected_index
            .and_then(|i| self.config.profiles.get(i))
            .cloned();

        // Compact Connection Card
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                // Selected Server Summary
                if let Some(p) = &selected_profile {
                    flags::draw_flag(ui, &p.country, egui::vec2(28.0, 18.0));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(flags::clean_display_name(&p.name))
                                .size(13.5)
                                .strong()
                                .color(TEXT_MAIN),
                        );
                        let sub_line = match (is_running, self.connected_at) {
                            (true, Some(t)) => format!(
                                "{} • {} • {}",
                                p.protocol,
                                format_uptime(t.elapsed().as_secs()),
                                p.ping_ms
                                    .map(|ms| format!("{} ms", ms))
                                    .unwrap_or_else(|| "--".into())
                            ),
                            _ => format!(
                                "{} • {}:{}",
                                p.protocol, p.server, p.port
                            ),
                        };
                        ui.label(egui::RichText::new(sub_line).size(11.0).color(TEXT_MUTED));
                    });
                } else {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("No server selected")
                                .size(13.5)
                                .strong()
                                .color(TEXT_MAIN),
                        );
                        ui.label(
                            egui::RichText::new("Paste a config or subscription below")
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    });
                }

                // Connect / Disconnect Pill Button
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (btn_txt, btn_fill) = if is_running {
                        ("Disconnect", RED)
                    } else {
                        ("Connect", GREEN)
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(btn_txt)
                            .size(13.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(btn_fill)
                    .stroke(egui::Stroke::NONE)
                    .rounding(egui::Rounding::same(6.0))
                    .min_size(egui::vec2(96.0, 32.0));

                    if ui.add(btn).clicked() {
                        if is_running {
                            self.core.stop();
                            self.connected_at = None;
                            self.status_msg = "Disconnected".into();
                        } else {
                            self.connect_selected();
                        }
                    }
                });
            });

            ui.add_space(10.0);

            // Clean Mode Selector + Bypass .ir
            ui.horizontal(|ui| {
                let mut mode_changed = false;
                let modes = [
                    (ProxyMode::SystemProxy, "System"),
                    (ProxyMode::Tun, "TUN"),
                    (ProxyMode::LocalOnly, "Local"),
                ];
                for (mode, label) in modes {
                    let active = self.config.proxy_mode == mode;
                    let fill = if active {
                        egui::Color32::from_rgba_unmultiplied(59, 130, 246, 36)
                    } else {
                        BG_INPUT
                    };
                    let stroke = if active {
                        egui::Stroke::new(1.0, ACCENT)
                    } else {
                        egui::Stroke::new(1.0, BORDER)
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(label)
                            .size(11.5)
                            .color(if active { TEXT_MAIN } else { TEXT_MUTED }),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .rounding(egui::Rounding::same(5.0))
                    .min_size(egui::vec2(64.0, 24.0));

                    if ui.add(btn).clicked() && !active {
                        self.config.proxy_mode = mode;
                        mode_changed = true;
                    }
                }

                if mode_changed {
                    self.config.save();
                    if is_running {
                        self.connect_selected();
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .checkbox(&mut self.config.bypass_iran, "Bypass .ir")
                        .changed()
                    {
                        self.config.save();
                        if is_running {
                            self.connect_selected();
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);

        // Import Bar
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.import_text)
                    .hint_text("vless / vmess / trojan / ss / Sub URL...")
                    .desired_width(ui.available_width() - 72.0),
            );
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.start_import(ctx);
            }
            if ui
                .add_enabled(
                    !self.is_loading,
                    egui::Button::new(egui::RichText::new("Import").color(egui::Color32::WHITE))
                        .fill(ACCENT)
                        .stroke(egui::Stroke::NONE),
                )
                .clicked()
            {
                self.start_import(ctx);
            }
        });

        ui.add_space(6.0);

        // Search + Compact Action Bar
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.search_text)
                    .hint_text("Search servers...")
                    .desired_width(155.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Clear").clicked() {
                    self.core.stop();
                    self.connected_at = None;
                    self.config.profiles.clear();
                    self.config.selected_index = None;
                    self.config.save();
                }
                if ui.small_button("Sort").clicked() {
                    self.config
                        .profiles
                        .sort_by_key(|p| p.ping_ms.unwrap_or(u32::MAX));
                    if !self.config.profiles.is_empty() {
                        self.config.selected_index = Some(0);
                    }
                    self.config.save();
                }
                if ui
                    .add_enabled(!self.is_pinging, egui::Button::new("Ping").small())
                    .clicked()
                {
                    self.start_ping_all(ctx);
                }
                if !self.config.subscriptions.is_empty()
                    && ui
                        .add_enabled(!self.is_loading, egui::Button::new("Update").small())
                        .clicked()
                {
                    self.start_refresh_subs(ctx);
                }
            });
        });

        ui.add_space(6.0);

        // Clean Single-Row Server List
        let query = self.search_text.to_lowercase();
        let mut select_idx = None;
        let mut connect_idx = None;
        let mut delete_idx = None;

        egui::Frame::none()
            .fill(BG_SURFACE)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .rounding(egui::Rounding::same(8.0))
            .inner_margin(egui::Margin::same(6.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((ui.available_height() - 22.0).max(160.0));

                egui::ScrollArea::vertical()
                    .id_salt("main_servers")
                    .show(ui, |ui| {
                        if self.config.profiles.is_empty() {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new("No servers yet. Paste a link above and click Import.")
                                        .size(12.0)
                                        .color(TEXT_MUTED),
                                );
                            });
                        }

                        for (i, profile) in self.config.profiles.iter().enumerate() {
                            let country_full = flags::country_name(&profile.country).to_lowercase();
                            if !query.is_empty()
                                && !profile.name.to_lowercase().contains(&query)
                                && !profile.protocol.to_lowercase().contains(&query)
                                && !profile.country.to_lowercase().contains(&query)
                                && !country_full.contains(&query)
                            {
                                continue;
                            }

                            let selected = self.config.selected_index == Some(i);
                            let row_fill = if selected {
                                egui::Color32::from_rgba_unmultiplied(59, 130, 246, 30)
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            let row_stroke = if selected {
                                egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(59, 130, 246, 120))
                            } else {
                                egui::Stroke::NONE
                            };

                            let resp = egui::Frame::none()
                                .fill(row_fill)
                                .stroke(row_stroke)
                                .rounding(egui::Rounding::same(6.0))
                                .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        flags::draw_flag(ui, &profile.country, egui::vec2(22.0, 15.0));
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(flags::clean_display_name(&profile.name))
                                                .size(12.5)
                                                .color(if selected { TEXT_MAIN } else { egui::Color32::from_rgb(215, 222, 232) }),
                                        );

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("×")
                                                                .size(13.0)
                                                                .color(TEXT_MUTED),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    delete_idx = Some(i);
                                                }
                                                if let Some(ms) = profile.ping_ms {
                                                    ui.label(
                                                        egui::RichText::new(format!("{} ms", ms))
                                                            .size(11.0)
                                                            .monospace()
                                                            .color(ping_color(ms)),
                                                    );
                                                }
                                                ui.label(
                                                    egui::RichText::new(&profile.protocol)
                                                        .size(10.0)
                                                        .color(TEXT_MUTED),
                                                );
                                            },
                                        );
                                    });
                                })
                                .response;

                            let click = resp.interact(egui::Sense::click());
                            if click.clicked() {
                                select_idx = Some(i);
                            }
                            if click.double_clicked() {
                                connect_idx = Some(i);
                            }
                        }
                    });
            });

        if let Some(idx) = select_idx {
            self.config.selected_index = Some(idx);
            self.config.save();
        }
        if let Some(idx) = connect_idx {
            self.config.selected_index = Some(idx);
            self.config.save();
            self.connect_selected();
        }
        if let Some(idx) = delete_idx {
            self.config.profiles.remove(idx);
            self.config.selected_index = None;
            self.config.save();
        }

        // Subtle Footer Status
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&self.status_msg).size(11.0).color(TEXT_MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{} servers", self.config.profiles.len()))
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            });
        });
    }

    fn ui_subs(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Subscriptions").size(15.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.is_loading,
                        egui::Button::new(egui::RichText::new("Update All").color(egui::Color32::WHITE))
                            .fill(ACCENT)
                            .stroke(egui::Stroke::NONE),
                    )
                    .clicked()
                {
                    self.start_refresh_subs(ctx);
                }
            });
        });
        ui.add_space(8.0);

        let mut remove_url: Option<String> = None;

        egui::ScrollArea::vertical().id_salt("subs_scroll").show(ui, |ui| {
            if self.config.subscriptions.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new("No subscriptions saved.").color(TEXT_MUTED));
                });
            }

            for url in &self.config.subscriptions {
                let info = self.config.sub_infos.iter().find(|s| &s.url == url);
                let title = info.map(|i| i.title.as_str()).unwrap_or("Subscription");
                let count = self
                    .config
                    .profiles
                    .iter()
                    .filter(|p| p.sub_url.as_deref() == Some(url.as_str()))
                    .count();

                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title).size(13.0).strong());
                        ui.label(
                            egui::RichText::new(format!("({} nodes)", count))
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                        if let Some(exp) = info.and_then(|i| format_expire(i.expire)) {
                            ui.label(egui::RichText::new(exp).size(11.0).color(AMBER));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(egui::RichText::new("Remove").size(11.0).color(RED)).frame(false))
                                .clicked()
                            {
                                remove_url = Some(url.clone());
                            }
                        });
                    });

                    if let Some(i) = info {
                        let used = i.upload.saturating_add(i.download);
                        if i.total > 0 {
                            ui.add_space(6.0);
                            let frac = (used as f32 / i.total as f32).clamp(0.0, 1.0);
                            draw_progress_bar(ui, frac);
                            ui.add_space(3.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} / {} ({:.0}%)",
                                    format_bytes(used),
                                    format_bytes(i.total),
                                    frac * 100.0
                                ))
                                .size(11.0)
                                .color(TEXT_MUTED),
                            );
                        }
                    }
                });
                ui.add_space(6.0);
            }
        });

        if let Some(url) = remove_url {
            self.config.subscriptions.retain(|u| u != &url);
            self.config.sub_infos.retain(|s| s.url != url);
            self.config
                .profiles
                .retain(|p| p.sub_url.as_deref() != Some(url.as_str()));
            self.config.selected_index = None;
            self.config.save();
            self.status_msg = "Subscription removed.".into();
        }
    }

    fn ui_logs(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let logs = self.core.get_logs();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Core Logs").size(15.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Clear").clicked() {
                    self.core.clear_logs();
                }
                if ui.small_button("Copy").clicked() {
                    ctx.copy_text(logs.join("\n"));
                    self.status_msg = "Logs copied.".into();
                }
            });
        });
        ui.add_space(6.0);

        egui::Frame::none()
            .fill(BG_INPUT)
            .stroke(egui::Stroke::new(1.0, BORDER))
            .rounding(egui::Rounding::same(8.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(ui.available_height());
                egui::ScrollArea::vertical()
                    .id_salt("logs_scroll")
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in logs {
                            let col = if line.contains("ERROR") || line.contains("FATAL") {
                                RED
                            } else if line.contains("WARN") {
                                AMBER
                            } else {
                                TEXT_MAIN
                            };
                            ui.label(egui::RichText::new(line).monospace().size(11.0).color(col));
                        }
                    });
            });
    }
}

impl eframe::App for ProxyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();
        let is_running = self.core.is_running();
        if !is_running && self.connected_at.is_some() {
            self.connected_at = None;
        }
        if is_running && self.view == View::Main {
            ctx.request_repaint_after(Duration::from_secs(1));
        } else if is_running && self.view == View::Logs {
            ctx.request_repaint_after(Duration::from_millis(750));
        }

        // Minimal Top Header Bar
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::none()
                    .fill(BG_SURFACE)
                    .stroke(egui::Stroke::new(1.0, BORDER))
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let dot_col = if is_running { GREEN } else { TEXT_MUTED };
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 4.0, dot_col);
                    ui.label(
                        egui::RichText::new("RustProxy")
                            .size(14.5)
                            .strong()
                            .color(TEXT_MAIN),
                    );
                    ui.label(egui::RichText::new("0.6.1").size(10.5).color(TEXT_MUTED));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (v, lbl) in [
                            (View::Logs, "Logs"),
                            (View::Subs, "Subs"),
                            (View::Main, "Home"),
                        ] {
                            let active = self.view == v;
                            let btn = egui::Button::new(
                                egui::RichText::new(lbl)
                                    .size(12.0)
                                    .color(if active { TEXT_MAIN } else { TEXT_MUTED }),
                            )
                            .fill(if active { BG_HOVER } else { egui::Color32::TRANSPARENT })
                            .stroke(egui::Stroke::NONE)
                            .rounding(egui::Rounding::same(5.0));

                            if ui.add(btn).clicked() {
                                self.view = v;
                            }
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_MAIN)
                    .inner_margin(egui::Margin::same(14.0)),
            )
            .show(ctx, |ui| match self.view {
                View::Main => self.ui_main(ui, ctx, is_running),
                View::Subs => self.ui_subs(ui, ctx),
                View::Logs => self.ui_logs(ui, ctx),
            });
    }
}

fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), egui::FontData::from_owned(bytes));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_ui".to_owned());
    }
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), egui::FontData::from_owned(bytes));
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .insert(0, "consolas".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn apply_minimal_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(9.0, 4.0);

    let mut v = egui::Visuals::dark();
    v.window_fill = BG_MAIN;
    v.panel_fill = BG_MAIN;
    v.extreme_bg_color = BG_INPUT;
    v.faint_bg_color = BG_SURFACE;
    v.window_rounding = egui::Rounding::same(8.0);

    v.widgets.noninteractive.bg_fill = BG_SURFACE;
    v.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_MAIN);
    v.widgets.noninteractive.rounding = egui::Rounding::same(6.0);

    v.widgets.inactive.bg_fill = BG_SURFACE;
    v.widgets.inactive.weak_bg_fill = BG_SURFACE;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT_MAIN);
    v.widgets.inactive.rounding = egui::Rounding::same(6.0);

    v.widgets.hovered.bg_fill = BG_HOVER;
    v.widgets.hovered.weak_bg_fill = BG_HOVER;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.widgets.hovered.rounding = egui::Rounding::same(6.0);

    v.widgets.active.bg_fill = BG_HOVER;
    v.widgets.active.weak_bg_fill = BG_HOVER;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.widgets.active.rounding = egui::Rounding::same(6.0);

    style.visuals = v;
    ctx.set_style(style);
}

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_SURFACE)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::same(12.0))
}

fn draw_progress_bar(ui: &mut egui::Ui, fraction: f32) {
    let desired = egui::vec2(ui.available_width(), 6.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter();
    let r = egui::Rounding::same(3.0);
    painter.rect_filled(rect, r, BG_INPUT);
    let fill_w = (rect.width() * fraction).max(6.0);
    let fill_rect = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
    let col = if fraction > 0.85 {
        RED
    } else if fraction > 0.65 {
        AMBER
    } else {
        ACCENT
    };
    painter.rect_filled(fill_rect, r, col);
}

fn ping_color(ms: u32) -> egui::Color32 {
    if ms < 200 {
        GREEN
    } else if ms < 550 {
        AMBER
    } else {
        RED
    }
}

fn format_uptime(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

fn format_expire(expire: u64) -> Option<String> {
    if expire == 0 {
        return None;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    if expire <= now {
        Some("Expired".into())
    } else {
        let days = (expire - now) / 86400;
        Some(if days == 0 { "< 1d".into() } else { format!("{}d left", days) })
    }
}

fn format_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else {
        format!("{:.1} MB", b / MB)
    }
}

fn generate_app_icon() -> egui::IconData {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let c = (size as f32 - 1.0) / 2.0;
    for y in 0..size {
        for x in 0..size {
            let dist = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            let idx = (y * size + x) * 4;
            if dist <= 15.0 {
                let (r, g, b, a) = if (dist - 11.5).abs() <= 2.0 {
                    (59, 130, 246, 255)
                } else if dist <= 4.5 {
                    (16, 185, 129, 255)
                } else {
                    (23, 26, 34, 255)
                };
                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = a;
            }
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn tcp_ping(host: &str, port: u16) -> Option<u32> {
    if host.is_empty() || port == 0 {
        return None;
    }
    let target = if host.contains(':') {
        format!("[{}]:{}", host, port)
    } else {
        format!("{}:{}", host, port)
    };
    let addr = target.to_socket_addrs().ok()?.next()?;
    let start = Instant::now();
    TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok()?;
    Some(start.elapsed().as_millis() as u32)
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([470.0, 560.0])
            .with_min_inner_size([420.0, 460.0])
            .with_icon(generate_app_icon()),
        hardware_acceleration: eframe::HardwareAcceleration::Preferred,
        vsync: true,
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        ..Default::default()
    };
    eframe::run_native(
        "RustProxy",
        options,
        Box::new(|cc| Ok(Box::new(ProxyApp::new(cc)))),
    )
}
