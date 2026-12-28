#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod flags;
mod parser;
mod storage;
mod sysproxy;

use core::CoreManager;
use eframe::egui;
use std::f32::consts::PI;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use storage::{AppConfig, Profile, ProxyMode, SubInfo};

// Clean Slate Dark Palette (Balanced, Easy on Eyes)
const BG_MAIN: egui::Color32 = egui::Color32::from_rgb(14, 16, 21);
const BG_SIDEBAR: egui::Color32 = egui::Color32::from_rgb(18, 21, 28);
const BG_CARD: egui::Color32 = egui::Color32::from_rgb(24, 28, 37);
const BG_CARD_HOVER: egui::Color32 = egui::Color32::from_rgb(31, 36, 48);
const BG_INPUT: egui::Color32 = egui::Color32::from_rgb(15, 18, 24);
const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(41, 47, 61);

const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(241, 245, 249);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(139, 149, 165);

const ACCENT_BLUE: egui::Color32 = egui::Color32::from_rgb(59, 130, 246);
const ACCENT_GREEN: egui::Color32 = egui::Color32::from_rgb(16, 185, 129);
const ACCENT_AMBER: egui::Color32 = egui::Color32::from_rgb(245, 158, 11);
const ACCENT_ROSE: egui::Color32 = egui::Color32::from_rgb(239, 68, 68);
const ACCENT_PURPLE: egui::Color32 = egui::Color32::from_rgb(139, 92, 246);
const ACCENT_TEAL: egui::Color32 = egui::Color32::from_rgb(20, 184, 166);

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Home,
    Servers,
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
    active_tab: Tab,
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
        apply_clean_theme(&cc.egui_ctx);
        let mut config = AppConfig::load();
        for p in &mut config.profiles {
            parser::enrich_profile(p);
        }
        let (import_tx, import_rx) = mpsc::channel();
        let (ping_tx, ping_rx) = mpsc::channel();
        Self {
            config,
            core: CoreManager::new(),
            active_tab: Tab::Home,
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

    fn start_ping_single(&mut self, idx: usize, ctx: &egui::Context) {
        if let Some(p) = self.config.profiles.get(idx) {
            let host = p.server.clone();
            let port = p.port;
            let tx = self.ping_tx.clone();
            let ctx_clone = ctx.clone();
            self.status_msg = format!("Pinging {}...", flags::clean_display_name(&p.name));
            thread::spawn(move || {
                let ms = tcp_ping(&host, port);
                let _ = tx.send(PingMsg::One(idx, ms));
                let _ = tx.send(PingMsg::Done);
                ctx_clone.request_repaint();
            });
        }
    }

    fn start_ping_all(&mut self, ctx: &egui::Context) {
        if self.config.profiles.is_empty() || self.is_pinging {
            return;
        }
        self.is_pinging = true;
        self.status_msg = "Testing latency...".into();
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

    fn select_best_ping(&mut self, reconnect_if_running: bool, is_running: bool) {
        let best = self
            .config
            .profiles
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.ping_ms.map(|ms| (i, ms)))
            .min_by_key(|&(_, ms)| ms);

        if let Some((idx, ms)) = best {
            self.config.selected_index = Some(idx);
            self.config.save();
            let name = flags::clean_display_name(&self.config.profiles[idx].name);
            self.status_msg = format!("Fastest node: {} ({} ms)", name, ms);
            if reconnect_if_running && is_running {
                self.connect_selected();
            }
        } else {
            self.status_msg = "Run 'Ping All' first.".into();
        }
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
            self.active_tab = Tab::Servers;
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
                            "Updated {} sub(s) • {} nodes",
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
                    self.status_msg = "Ping test complete.".into();
                    ping_changed = true;
                }
            }
        }
        if ping_changed {
            self.config.save();
        }
    }

    fn ui_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, is_running: bool) {
        let selected_idx = self.config.selected_index;
        let selected_profile = selected_idx
            .and_then(|i| self.config.profiles.get(i))
            .cloned();

        // Top Connection Hero Card
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if draw_power_button(ui, is_running).clicked() {
                    if is_running {
                        self.core.stop();
                        self.connected_at = None;
                        self.status_msg = "Disconnected".into();
                    } else {
                        self.connect_selected();
                    }
                }

                ui.add_space(14.0);

                ui.vertical(|ui| {
                    ui.add_space(12.0);
                    let (state_text, state_color) = if is_running {
                        ("Connected", ACCENT_GREEN)
                    } else {
                        ("Disconnected", TEXT_PRIMARY)
                    };
                    ui.label(
                        egui::RichText::new(state_text)
                            .size(19.0)
                            .strong()
                            .color(state_color),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new(&self.status_msg)
                            .size(12.5)
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(8.0);
                    let action_lbl = if is_running {
                        "Click power to stop tunnel"
                    } else {
                        "Click power to start tunnel"
                    };
                    ui.label(
                        egui::RichText::new(action_lbl)
                            .size(11.0)
                            .color(egui::Color32::from_rgb(95, 106, 125)),
                    );
                });
            });
        });

        ui.add_space(10.0);

        // 3 Clean Metric Cards
        let uptime_str = match (is_running, self.connected_at) {
            (true, Some(t)) => format_uptime(t.elapsed().as_secs()),
            _ => "00:00:00".into(),
        };
        let ping_str = selected_profile
            .as_ref()
            .and_then(|p| p.ping_ms)
            .map(|ms| format!("{} ms", ms))
            .unwrap_or_else(|| "--".into());
        let ping_col = selected_profile
            .as_ref()
            .and_then(|p| p.ping_ms)
            .map(ping_color)
            .unwrap_or(TEXT_MUTED);
        let route_str = match self.config.proxy_mode {
            ProxyMode::SystemProxy => format!("System :{}", self.config.local_port),
            ProxyMode::Tun => "TUN Interface".into(),
            ProxyMode::LocalOnly => format!("Local :{}", self.config.local_port),
        };

        ui.columns(3, |cols| {
            stat_card(
                &mut cols[0],
                "Session Time",
                &uptime_str,
                if is_running { ACCENT_GREEN } else { TEXT_PRIMARY },
            );
            stat_card(&mut cols[1], "Latency", &ping_str, ping_col);
            stat_card(&mut cols[2], "Route", &route_str, ACCENT_BLUE);
        });

        ui.add_space(10.0);

        // Active Server Card
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Selected Server")
                        .size(12.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Change").clicked() {
                        self.active_tab = Tab::Servers;
                    }
                    if ui.small_button("Best Ping").clicked() {
                        self.select_best_ping(true, is_running);
                    }
                    if let Some(idx) = selected_idx {
                        if ui.small_button("Ping").clicked() {
                            self.start_ping_single(idx, ctx);
                        }
                    }
                });
            });

            ui.separator();

            if let Some(p) = &selected_profile {
                ui.horizontal(|ui| {
                    flags::draw_flag(ui, &p.country, egui::vec2(32.0, 21.0));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(flags::clean_display_name(&p.name))
                                    .size(14.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                egui::RichText::new(flags::country_name(&p.country))
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                        ui.label(
                            egui::RichText::new(format!("{}:{}", p.server, p.port))
                                .size(11.5)
                                .monospace()
                                .color(TEXT_MUTED),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Copy URI").clicked() {
                            ctx.copy_text(p.uri.clone());
                            self.status_msg = "Copied link to clipboard.".into();
                        }
                    });
                });

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    draw_badge(ui, &p.protocol, protocol_color(&p.protocol));
                    if !p.security.is_empty() && p.security != "NONE" {
                        draw_badge(ui, &p.security, ACCENT_TEAL);
                    }
                    if !p.transport.is_empty() {
                        draw_badge(ui, &p.transport, TEXT_MUTED);
                    }
                    if !p.sni.is_empty() {
                        let sni_short = if p.sni.len() > 28 {
                            format!("SNI: {}...", &p.sni[..25])
                        } else {
                            format!("SNI: {}", p.sni)
                        };
                        draw_badge(ui, &sni_short, ACCENT_BLUE);
                    }
                });
            } else {
                ui.label(
                    egui::RichText::new("No server selected. Go to Servers tab to import.")
                        .color(TEXT_MUTED),
                );
            }
        });

        ui.add_space(10.0);

        // Routing Mode Card
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Routing Mode")
                        .size(12.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .checkbox(&mut self.config.bypass_iran, "Bypass .ir & Local IPs")
                        .changed()
                    {
                        self.config.save();
                        if is_running {
                            self.connect_selected();
                        }
                    }
                });
            });

            ui.add_space(6.0);

            let mut mode_changed = false;
            ui.horizontal(|ui| {
                let modes = [
                    (ProxyMode::SystemProxy, "System Proxy"),
                    (ProxyMode::Tun, "TUN Mode (VPN)"),
                    (ProxyMode::LocalOnly, "Local :10808"),
                ];
                let btn_w = (ui.available_width() - 16.0) / 3.0;
                for (mode, label) in modes {
                    let active = self.config.proxy_mode == mode;
                    let fill = if active {
                        egui::Color32::from_rgba_unmultiplied(59, 130, 246, 36)
                    } else {
                        BG_INPUT
                    };
                    let stroke = if active {
                        egui::Stroke::new(1.0, ACCENT_BLUE)
                    } else {
                        egui::Stroke::new(1.0, BORDER_SUBTLE)
                    };
                    let text_col = if active { TEXT_PRIMARY } else { TEXT_MUTED };

                    let btn = egui::Button::new(
                        egui::RichText::new(label).size(12.0).color(text_col),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .rounding(egui::Rounding::same(6.0))
                    .min_size(egui::vec2(btn_w, 30.0));

                    if ui.add(btn).clicked() && !active {
                        self.config.proxy_mode = mode;
                        mode_changed = true;
                    }
                }
            });

            if mode_changed {
                self.config.save();
                if is_running {
                    self.connect_selected();
                }
            }
        });

        // Compact Subscription Traffic Card
        if let Some(info) = self.config.sub_infos.first() {
            ui.add_space(10.0);
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let used = info.upload.saturating_add(info.download);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&info.title)
                            .size(12.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    if let Some(exp_txt) = format_expire(info.expire) {
                        draw_badge(ui, &exp_txt, ACCENT_AMBER);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let txt = if info.total > 0 {
                            format!("{} / {}", format_bytes(used), format_bytes(info.total))
                        } else {
                            format!("Used {}", format_bytes(used))
                        };
                        ui.label(egui::RichText::new(txt).size(11.5).color(TEXT_MUTED));
                    });
                });
                if info.total > 0 {
                    ui.add_space(6.0);
                    let frac = (used as f32 / info.total as f32).clamp(0.0, 1.0);
                    draw_progress_bar(ui, frac);
                }
            });
        }
    }

    fn ui_servers(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, is_running: bool) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Servers ({})", self.config.profiles.len()))
                    .size(16.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Clear").clicked() {
                    self.core.stop();
                    self.connected_at = None;
                    self.config.profiles.clear();
                    self.config.selected_index = None;
                    self.config.save();
                }
                if ui.button("Sort").clicked() {
                    self.config
                        .profiles
                        .sort_by_key(|p| p.ping_ms.unwrap_or(u32::MAX));
                    if !self.config.profiles.is_empty() {
                        self.config.selected_index = Some(0);
                    }
                    self.config.save();
                }
                if ui.button("Best").clicked() {
                    self.select_best_ping(true, is_running);
                }
                if ui
                    .add_enabled(!self.is_pinging, egui::Button::new("Ping All"))
                    .clicked()
                {
                    self.start_ping_all(ctx);
                }
            });
        });

        ui.separator();

        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.import_text)
                    .hint_text("Paste vless / vmess / trojan / ss / Sub URL...")
                    .desired_width(ui.available_width() - 84.0),
            );
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.start_import(ctx);
            }
            if ui
                .add_enabled(
                    !self.is_loading,
                    egui::Button::new(egui::RichText::new("Import").color(egui::Color32::WHITE))
                        .fill(ACCENT_BLUE),
                )
                .clicked()
            {
                self.start_import(ctx);
            }
        });

        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.search_text)
                .hint_text("Search by name, country, or protocol...")
                .desired_width(ui.available_width()),
        );

        ui.add_space(8.0);

        let query = self.search_text.to_lowercase();
        let mut select_idx = None;
        let mut connect_idx = None;
        let mut delete_idx = None;
        let mut copied_uri = None;

        egui::ScrollArea::vertical()
            .id_salt("servers_scroll")
            .show(ui, |ui| {
                if self.config.profiles.is_empty() {
                    ui.add_space(36.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("No servers added yet.").color(TEXT_MUTED),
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
                    let stroke = if selected {
                        egui::Stroke::new(1.2, ACCENT_BLUE)
                    } else {
                        egui::Stroke::new(1.0, BORDER_SUBTLE)
                    };
                    let fill = if selected { BG_CARD_HOVER } else { BG_CARD };

                    let frame_resp = egui::Frame::none()
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                flags::draw_flag(ui, &profile.country, egui::vec2(26.0, 17.0));
                                ui.add_space(6.0);

                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(flags::clean_display_name(&profile.name))
                                            .size(13.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.add_space(2.0);
                                    ui.horizontal(|ui| {
                                        draw_badge(
                                            ui,
                                            &profile.protocol,
                                            protocol_color(&profile.protocol),
                                        );
                                        if !profile.security.is_empty() && profile.security != "NONE" {
                                            draw_badge(ui, &profile.security, ACCENT_TEAL);
                                        }
                                        if !profile.transport.is_empty() {
                                            draw_badge(ui, &profile.transport, TEXT_MUTED);
                                        }
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{}:{}",
                                                profile.server, profile.port
                                            ))
                                            .size(11.0)
                                            .monospace()
                                            .color(TEXT_MUTED),
                                        );
                                    });
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("×")
                                                        .size(15.0)
                                                        .color(TEXT_MUTED),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Delete")
                                            .clicked()
                                        {
                                            delete_idx = Some(i);
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("Copy")
                                                        .size(11.0)
                                                        .color(TEXT_MUTED),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            copied_uri = Some(profile.uri.clone());
                                        }
                                        if let Some(ms) = profile.ping_ms {
                                            draw_badge(ui, &format!("{} ms", ms), ping_color(ms));
                                        }
                                    },
                                );
                            });
                        })
                        .response;

                    let interact = frame_resp.interact(egui::Sense::click());
                    if interact.clicked() {
                        select_idx = Some(i);
                    }
                    if interact.double_clicked() {
                        connect_idx = Some(i);
                    }
                    ui.add_space(6.0);
                }
            });

        if let Some(uri) = copied_uri {
            ctx.copy_text(uri);
            self.status_msg = "Copied link to clipboard.".into();
        }
        if let Some(idx) = select_idx {
            self.config.selected_index = Some(idx);
            self.config.save();
        }
        if let Some(idx) = connect_idx {
            self.config.selected_index = Some(idx);
            self.config.save();
            self.connect_selected();
            self.active_tab = Tab::Home;
        }
        if let Some(idx) = delete_idx {
            self.config.profiles.remove(idx);
            self.config.selected_index = None;
            self.config.save();
        }
    }

    fn ui_subs(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Subscriptions")
                    .size(16.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.is_loading,
                        egui::Button::new(
                            egui::RichText::new("Update All").color(egui::Color32::WHITE),
                        )
                        .fill(ACCENT_BLUE),
                    )
                    .clicked()
                {
                    self.start_refresh_subs(ctx);
                }
            });
        });

        ui.separator();

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.import_text)
                    .hint_text("https://... Subscription URL")
                    .desired_width(ui.available_width() - 84.0),
            );
            if ui
                .add_enabled(!self.is_loading, egui::Button::new("Add Sub"))
                .clicked()
            {
                self.start_import(ctx);
            }
        });

        ui.add_space(10.0);

        let mut remove_url: Option<String> = None;

        egui::ScrollArea::vertical()
            .id_salt("subs_scroll")
            .show(ui, |ui| {
                if self.config.subscriptions.is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("No subscriptions saved yet.").color(TEXT_MUTED),
                        );
                    });
                }

                for url in &self.config.subscriptions {
                    let info = self.config.sub_infos.iter().find(|s| &s.url == url);
                    let title = info.map(|i| i.title.as_str()).unwrap_or("Subscription");
                    let node_count = self
                        .config
                        .profiles
                        .iter()
                        .filter(|p| p.sub_url.as_deref() == Some(url.as_str()))
                        .count();

                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(title)
                                    .size(13.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            draw_badge(ui, &format!("{} nodes", node_count), ACCENT_BLUE);
                            if let Some(exp) = info.and_then(|i| format_expire(i.expire)) {
                                draw_badge(ui, &exp, ACCENT_AMBER);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Remove")
                                                    .size(11.0)
                                                    .color(ACCENT_ROSE),
                                            )
                                            .fill(egui::Color32::from_rgba_unmultiplied(
                                                239, 68, 68, 22,
                                            )),
                                        )
                                        .clicked()
                                    {
                                        remove_url = Some(url.clone());
                                    }
                                },
                            );
                        });

                        ui.label(egui::RichText::new(url).size(11.0).color(TEXT_MUTED));

                        if let Some(i) = info {
                            let used = i.upload.saturating_add(i.download);
                            ui.add_space(6.0);
                            if i.total > 0 {
                                let frac = (used as f32 / i.total as f32).clamp(0.0, 1.0);
                                draw_progress_bar(ui, frac);
                                ui.add_space(3.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} / {} ({:.0}%)  •  Up: {}  Down: {}",
                                        format_bytes(used),
                                        format_bytes(i.total),
                                        frac * 100.0,
                                        format_bytes(i.upload),
                                        format_bytes(i.download),
                                    ))
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                                );
                            } else if used > 0 {
                                ui.label(
                                    egui::RichText::new(format!("Used: {}", format_bytes(used)))
                                        .size(11.0)
                                        .color(TEXT_MUTED),
                                );
                            }
                        }
                    });
                    ui.add_space(8.0);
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
            ui.label(
                egui::RichText::new("Core Logs")
                    .size(16.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Clear").clicked() {
                    self.core.clear_logs();
                }
                if ui.button("Copy").clicked() {
                    ctx.copy_text(logs.join("\n"));
                    self.status_msg = "Logs copied.".into();
                }
            });
        });

        ui.separator();

        egui::Frame::none()
            .fill(BG_INPUT)
            .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE))
            .rounding(egui::Rounding::same(8.0))
            .inner_margin(egui::Margin::same(10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(ui.available_height());
                egui::ScrollArea::vertical()
                    .id_salt("logs_scroll")
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if logs.is_empty() {
                            ui.label(
                                egui::RichText::new("No logs yet.")
                                    .monospace()
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        }
                        for line in logs {
                            let col = if line.contains("ERROR") || line.contains("FATAL") {
                                ACCENT_ROSE
                            } else if line.contains("WARN") {
                                ACCENT_AMBER
                            } else {
                                TEXT_PRIMARY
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
        // Zero CPU when idle or on other tabs; only tick timer on Dashboard when connected
        if is_running && self.active_tab == Tab::Home {
            ctx.request_repaint_after(Duration::from_secs(1));
        } else if is_running && self.active_tab == Tab::Logs {
            ctx.request_repaint_after(Duration::from_millis(750));
        }

        // Clean Left Sidebar
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(146.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_SIDEBAR)
                    .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(12.0, 14.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("RustProxy")
                        .size(16.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    egui::RichText::new("v0.6.0 • Lite")
                        .size(11.0)
                        .color(TEXT_MUTED),
                );

                ui.add_space(16.0);

                let nav_items = [
                    (Tab::Home, "Dashboard"),
                    (Tab::Servers, "Servers"),
                    (Tab::Subs, "Subscriptions"),
                    (Tab::Logs, "Logs"),
                ];

                for (tab, label) in nav_items {
                    let active = self.active_tab == tab;
                    let fill = if active {
                        egui::Color32::from_rgba_unmultiplied(59, 130, 246, 30)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let stroke = if active {
                        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(59, 130, 246, 130))
                    } else {
                        egui::Stroke::NONE
                    };
                    let text_col = if active { TEXT_PRIMARY } else { TEXT_MUTED };

                    let btn = egui::Button::new(
                        egui::RichText::new(label).size(13.0).color(text_col),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .rounding(egui::Rounding::same(6.0))
                    .min_size(egui::vec2(ui.available_width(), 32.0));

                    if ui.add(btn).clicked() {
                        self.active_tab = tab;
                    }
                    ui.add_space(4.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let (dot_col, status_lbl) = if is_running {
                        (ACCENT_GREEN, "Online")
                    } else {
                        (TEXT_MUTED, "Offline")
                    };
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().circle_filled(rect.center(), 4.0, dot_col);
                        ui.label(
                            egui::RichText::new(status_lbl)
                                .size(12.0)
                                .strong()
                                .color(dot_col),
                        );
                    });
                    if let Some(p) = self
                        .config
                        .selected_index
                        .and_then(|i| self.config.profiles.get(i))
                    {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            flags::draw_flag(ui, &p.country, egui::vec2(18.0, 12.0));
                            ui.label(
                                egui::RichText::new(flags::country_name(&p.country))
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                    }
                });
            });

        // Main Panel
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_MAIN)
                    .inner_margin(egui::Margin::same(16.0)),
            )
            .show(ctx, |ui| match self.active_tab {
                Tab::Home => self.ui_home(ui, ctx, is_running),
                Tab::Servers => self.ui_servers(ui, ctx, is_running),
                Tab::Subs => self.ui_subs(ui, ctx),
                Tab::Logs => self.ui_logs(ui, ctx),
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

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::same(12.0))
}

fn stat_card(ui: &mut egui::Ui, label: &str, value: &str, val_color: egui::Color32) {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(label).size(11.0).color(TEXT_MUTED));
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(value)
                    .size(14.0)
                    .strong()
                    .monospace()
                    .color(val_color),
            );
        });
}

fn draw_badge(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    if text.is_empty() {
        return;
    }
    let bg = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26);
    egui::Frame::none()
        .fill(bg)
        .rounding(egui::Rounding::same(4.0))
        .inner_margin(egui::Margin::symmetric(5.0, 1.5))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(10.5).strong().color(color));
        });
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
        ACCENT_ROSE
    } else if fraction > 0.65 {
        ACCENT_AMBER
    } else {
        ACCENT_BLUE
    };
    painter.rect_filled(fill_rect, r, col);
}

fn draw_power_button(ui: &mut egui::Ui, is_running: bool) -> egui::Response {
    let size = egui::vec2(84.0, 84.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let center = rect.center();
    let painter = ui.painter();

    let accent = if is_running { ACCENT_GREEN } else { ACCENT_BLUE };
    let ring_col = if is_running {
        ACCENT_GREEN
    } else if resp.hovered() {
        ACCENT_BLUE
    } else {
        BORDER_SUBTLE
    };

    if is_running || resp.hovered() {
        painter.circle_filled(
            center,
            40.0,
            egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 24),
        );
    }

    let btn_fill = if resp.is_pointer_button_down_on() {
        BG_INPUT
    } else if resp.hovered() {
        BG_CARD_HOVER
    } else {
        BG_INPUT
    };
    painter.circle_filled(center, 34.0, btn_fill);
    painter.circle_stroke(center, 34.0, egui::Stroke::new(2.0, ring_col));

    let icon_col = if is_running {
        ACCENT_GREEN
    } else if resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    };

    let mut arc_pts = Vec::with_capacity(32);
    let start_angle = -PI / 2.0 + 0.55;
    let end_angle = 3.0 * PI / 2.0 - 0.55;
    let r = 12.0;
    for step in 0..=28 {
        let t = step as f32 / 28.0;
        let angle = start_angle + t * (end_angle - start_angle);
        arc_pts.push(egui::pos2(
            center.x + r * angle.cos(),
            center.y + r * angle.sin(),
        ));
    }
    painter.add(egui::Shape::line(
        arc_pts,
        egui::Stroke::new(2.8, icon_col),
    ));
    painter.line_segment(
        [
            egui::pos2(center.x, center.y - 15.0),
            egui::pos2(center.x, center.y - 3.0),
        ],
        egui::Stroke::new(2.8, icon_col),
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn protocol_color(proto: &str) -> egui::Color32 {
    match proto {
        "VLESS" => ACCENT_BLUE,
        "VMESS" => ACCENT_PURPLE,
        "TROJAN" => ACCENT_AMBER,
        "SS" => ACCENT_GREEN,
        _ => TEXT_MUTED,
    }
}

fn ping_color(ms: u32) -> egui::Color32 {
    if ms < 200 {
        ACCENT_GREEN
    } else if ms < 550 {
        ACCENT_AMBER
    } else {
        ACCENT_ROSE
    }
}

fn format_uptime(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    format!("{:02}:{:02}:{:02}", h, m, s)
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
        if days == 0 {
            Some("< 1 day".into())
        } else {
            Some(format!("{}d left", days))
        }
    }
}

fn apply_clean_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);

    let mut v = egui::Visuals::dark();
    v.window_fill = BG_MAIN;
    v.panel_fill = BG_MAIN;
    v.extreme_bg_color = BG_INPUT;
    v.faint_bg_color = BG_CARD;
    v.window_rounding = egui::Rounding::same(8.0);

    v.widgets.noninteractive.bg_fill = BG_CARD;
    v.widgets.noninteractive.weak_bg_fill = BG_CARD;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER_SUBTLE);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.noninteractive.rounding = egui::Rounding::same(6.0);

    v.widgets.inactive.bg_fill = BG_CARD;
    v.widgets.inactive.weak_bg_fill = BG_CARD;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER_SUBTLE);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.inactive.rounding = egui::Rounding::same(6.0);

    v.widgets.hovered.bg_fill = BG_CARD_HOVER;
    v.widgets.hovered.weak_bg_fill = BG_CARD_HOVER;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT_BLUE);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.widgets.hovered.rounding = egui::Rounding::same(6.0);

    v.widgets.active.bg_fill = egui::Color32::from_rgb(36, 44, 62);
    v.widgets.active.weak_bg_fill = egui::Color32::from_rgb(36, 44, 62);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT_BLUE);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.widgets.active.rounding = egui::Rounding::same(6.0);

    v.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(59, 130, 246, 45);
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT_BLUE);

    style.visuals = v;
    ctx.set_style(style);
}

fn generate_app_icon() -> egui::IconData {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    let c = (size as f32 - 1.0) / 2.0;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - c;
            let dy = y as f32 - c;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = (y * size + x) * 4;

            if dist <= 15.0 {
                let (r, g, b, a) = if (dist - 11.5).abs() <= 2.0 {
                    (59, 130, 246, 255)
                } else if dist <= 4.5 {
                    (16, 185, 129, 255)
                } else {
                    (18, 21, 28, 255)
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

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([680.0, 510.0])
            .with_min_inner_size([580.0, 440.0])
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
