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

// Midnight Pro Palette
const BG_MAIN: egui::Color32 = egui::Color32::from_rgb(10, 14, 24);
const BG_SIDEBAR: egui::Color32 = egui::Color32::from_rgb(14, 19, 32);
const BG_CARD: egui::Color32 = egui::Color32::from_rgb(19, 26, 44);
const BG_CARD_HOVER: egui::Color32 = egui::Color32::from_rgb(26, 35, 58);
const BG_INPUT: egui::Color32 = egui::Color32::from_rgb(12, 17, 29);
const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(36, 48, 76);

const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(238, 243, 252);
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(138, 154, 184);

const ACCENT_CYAN: egui::Color32 = egui::Color32::from_rgb(56, 189, 248);
const ACCENT_GREEN: egui::Color32 = egui::Color32::from_rgb(34, 211, 138);
const ACCENT_AMBER: egui::Color32 = egui::Color32::from_rgb(251, 191, 36);
const ACCENT_ROSE: egui::Color32 = egui::Color32::from_rgb(244, 63, 94);
const ACCENT_PURPLE: egui::Color32 = egui::Color32::from_rgb(167, 139, 250);
const ACCENT_INDIGO: egui::Color32 = egui::Color32::from_rgb(129, 140, 248);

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
        apply_modern_theme(&cc.egui_ctx);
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
            status_msg: "Ready to connect".into(),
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
        self.status_msg = "Fetching & importing...".into();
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
        self.status_msg = "Testing TCP latency...".into();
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
            self.status_msg = format!("Best node selected: {} ({} ms)", name, ms);
            if reconnect_if_running && is_running {
                self.connect_selected();
            }
        } else {
            self.status_msg = "Run 'Ping All' first to find the fastest node.".into();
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
                            format!("Connected to {}", flags::clean_display_name(&profile.name));
                    }
                    Err(e) => {
                        self.connected_at = None;
                        self.status_msg = e;
                    }
                }
            }
        } else {
            self.status_msg = "Select a server from Servers tab first.".into();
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
                            "Updated {} sub(s) - {} servers total.",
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
                    self.status_msg = "Latency test complete.".into();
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

        // Top Hero: Power Button + Live Status
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            if draw_power_button(ui, is_running).clicked() {
                if is_running {
                    self.core.stop();
                    self.connected_at = None;
                    self.status_msg = "Disconnected".into();
                } else {
                    self.connect_selected();
                }
            }
            ui.add_space(8.0);
            let (state_text, state_color) = if is_running {
                ("PROTECTED", ACCENT_GREEN)
            } else {
                ("DISCONNECTED", TEXT_MUTED)
            };
            ui.label(
                egui::RichText::new(state_text)
                    .size(15.5)
                    .strong()
                    .color(state_color),
            );
            ui.label(
                egui::RichText::new(&self.status_msg)
                    .size(11.5)
                    .color(TEXT_MUTED),
            );
        });

        ui.add_space(12.0);

        // 3 Live Detail Stat Cards
        let uptime_str = match (is_running, self.connected_at) {
            (true, Some(t)) => format_uptime(t.elapsed().as_secs()),
            _ => "--:--:--".into(),
        };
        let ping_str = selected_profile
            .as_ref()
            .and_then(|p| p.ping_ms)
            .map(|ms| format!("{} ms", ms))
            .unwrap_or_else(|| "Unchecked".into());
        let ping_col = selected_profile
            .as_ref()
            .and_then(|p| p.ping_ms)
            .map(ping_color)
            .unwrap_or(TEXT_MUTED);
        let mode_label = match self.config.proxy_mode {
            ProxyMode::SystemProxy => format!("SYS :{}", self.config.local_port),
            ProxyMode::Tun => "TUN • RustProxyTun".into(),
            ProxyMode::LocalOnly => format!("LOCAL :{}", self.config.local_port),
        };

        ui.columns(3, |cols| {
            stat_mini_card(
                &mut cols[0],
                "SESSION TIME",
                &uptime_str,
                if is_running { ACCENT_GREEN } else { TEXT_PRIMARY },
            );
            stat_mini_card(&mut cols[1], "NODE LATENCY", &ping_str, ping_col);
            stat_mini_card(&mut cols[2], "ACTIVE ROUTE", &mode_label, ACCENT_CYAN);
        });

        ui.add_space(10.0);

        // Active Server Detailed Card with Vector Flag
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("ACTIVE SERVER DETAILS")
                        .size(10.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Switch >").clicked() {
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
            ui.add_space(6.0);

            if let Some(p) = &selected_profile {
                ui.horizontal(|ui| {
                    flags::draw_flag(ui, &p.country, egui::vec2(34.0, 22.0));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(flags::clean_display_name(&p.name))
                                    .size(14.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                egui::RichText::new(format!("• {}", flags::country_name(&p.country)))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                        ui.label(
                            egui::RichText::new(format!("Host: {}:{}", p.server, p.port))
                                .size(11.0)
                                .monospace()
                                .color(TEXT_MUTED),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Copy URI").clicked() {
                            ctx.copy_text(p.uri.clone());
                            self.status_msg = "Server link copied to clipboard.".into();
                        }
                    });
                });

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    draw_badge(ui, &p.protocol, protocol_color(&p.protocol));
                    if !p.security.is_empty() && p.security != "NONE" {
                        draw_badge(ui, &p.security, ACCENT_INDIGO);
                    }
                    if !p.transport.is_empty() {
                        draw_badge(ui, &p.transport, TEXT_MUTED);
                    }
                    if !p.sni.is_empty() {
                        let sni_short = if p.sni.len() > 26 {
                            format!("SNI: {}...", &p.sni[..23])
                        } else {
                            format!("SNI: {}", p.sni)
                        };
                        draw_badge(ui, &sni_short, ACCENT_CYAN);
                    }
                });
            } else {
                ui.label(
                    egui::RichText::new("No server selected. Import a config or subscription in Servers tab.")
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
                    egui::RichText::new("ROUTING MODE")
                        .size(10.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .checkbox(&mut self.config.bypass_iran, "Direct .ir & LAN")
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
                    (ProxyMode::Tun, "TUN (VPN)"),
                    (ProxyMode::LocalOnly, "Local :10808"),
                ];
                let btn_w = (ui.available_width() - 16.0) / 3.0;
                for (mode, label) in modes {
                    let active = self.config.proxy_mode == mode;
                    let fill = if active {
                        egui::Color32::from_rgba_unmultiplied(56, 189, 248, 34)
                    } else {
                        BG_INPUT
                    };
                    let stroke = if active {
                        egui::Stroke::new(1.2, ACCENT_CYAN)
                    } else {
                        egui::Stroke::new(1.0, BORDER_SUBTLE)
                    };
                    let text_col = if active { ACCENT_CYAN } else { TEXT_MUTED };

                    let btn = egui::Button::new(
                        egui::RichText::new(label).size(12.0).strong().color(text_col),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .rounding(egui::Rounding::same(8.0))
                    .min_size(egui::vec2(btn_w, 29.0));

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

        // Subscription Summary Card
        if let Some(info) = self.config.sub_infos.first() {
            ui.add_space(10.0);
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let used = info.upload.saturating_add(info.download);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("SUB • {}", info.title))
                            .size(10.5)
                            .strong()
                            .color(TEXT_MUTED),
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
                        ui.label(egui::RichText::new(txt).size(11.5).color(ACCENT_CYAN));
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
                    .size(17.0)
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

        ui.add_space(8.0);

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
                    egui::Button::new(egui::RichText::new("+ Import").color(BG_MAIN).strong())
                        .fill(ACCENT_CYAN),
                )
                .clicked()
            {
                self.start_import(ctx);
            }
        });

        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.search_text)
                .hint_text("Search by name, country (DE, NL...), or protocol...")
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
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("No servers yet. Paste a config or subscription above.")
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
                    let stroke = if selected {
                        egui::Stroke::new(1.5, ACCENT_CYAN)
                    } else {
                        egui::Stroke::new(1.0, BORDER_SUBTLE)
                    };
                    let fill = if selected { BG_CARD_HOVER } else { BG_CARD };

                    let frame_resp = egui::Frame::none()
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(egui::Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                // Crisp Vector Country Flag
                                flags::draw_flag(ui, &profile.country, egui::vec2(26.0, 17.0));
                                ui.add_space(4.0);

                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(flags::clean_display_name(&profile.name))
                                                .size(13.0)
                                                .strong()
                                                .color(TEXT_PRIMARY),
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        draw_badge(
                                            ui,
                                            &profile.protocol,
                                            protocol_color(&profile.protocol),
                                        );
                                        if !profile.security.is_empty() && profile.security != "NONE" {
                                            draw_badge(ui, &profile.security, ACCENT_INDIGO);
                                        }
                                        if !profile.transport.is_empty() {
                                            draw_badge(ui, &profile.transport, TEXT_MUTED);
                                        }
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{}:{}",
                                                profile.server, profile.port
                                            ))
                                            .size(10.5)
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
                                            .on_hover_text("Delete server")
                                            .clicked()
                                        {
                                            delete_idx = Some(i);
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("Copy")
                                                        .size(10.5)
                                                        .color(TEXT_MUTED),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Copy config URI")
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
            self.status_msg = "Copied config link to clipboard.".into();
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
                    .size(17.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.is_loading,
                        egui::Button::new(egui::RichText::new("Update All").color(BG_MAIN).strong())
                            .fill(ACCENT_CYAN),
                    )
                    .clicked()
                {
                    self.start_refresh_subs(ctx);
                }
            });
        });

        ui.add_space(10.0);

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

        ui.add_space(12.0);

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
                                    .size(14.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            draw_badge(ui, &format!("{} nodes", node_count), ACCENT_CYAN);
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
                                                244, 63, 94, 25,
                                            )),
                                        )
                                        .clicked()
                                    {
                                        remove_url = Some(url.clone());
                                    }
                                },
                            );
                        });

                        ui.label(egui::RichText::new(url).size(10.5).color(TEXT_MUTED));

                        if let Some(i) = info {
                            let used = i.upload.saturating_add(i.download);
                            ui.add_space(6.0);
                            if i.total > 0 {
                                let frac = (used as f32 / i.total as f32).clamp(0.0, 1.0);
                                draw_progress_bar(ui, frac);
                                ui.add_space(3.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} used of {} ({:.0}%)  •  Up: {}  Down: {}",
                                        format_bytes(used),
                                        format_bytes(i.total),
                                        frac * 100.0,
                                        format_bytes(i.upload),
                                        format_bytes(i.download),
                                    ))
                                    .size(11.0)
                                    .color(ACCENT_CYAN),
                                );
                            } else if used > 0 {
                                ui.label(
                                    egui::RichText::new(format!("Used: {}", format_bytes(used)))
                                        .size(11.0)
                                        .color(ACCENT_CYAN),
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
                    .size(17.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Clear Logs").clicked() {
                    self.core.clear_logs();
                }
                if ui.button("Copy Logs").clicked() {
                    ctx.copy_text(logs.join("\n"));
                    self.status_msg = "Logs copied to clipboard.".into();
                }
            });
        });

        ui.add_space(8.0);

        egui::Frame::none()
            .fill(BG_INPUT)
            .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE))
            .rounding(egui::Rounding::same(10.0))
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
                                egui::RichText::new("No core logs yet.")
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
        if is_running {
            // Tick session timer smoothly once per second (ultra-low CPU)
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        // Left Navigation Sidebar
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(148.0)
            .frame(
                egui::Frame::none()
                    .fill(BG_SIDEBAR)
                    .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(12.0, 16.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("RUSTPROXY")
                        .size(15.5)
                        .strong()
                        .color(ACCENT_CYAN),
                );
                ui.label(
                    egui::RichText::new("v0.5.0 • sing-box")
                        .size(10.0)
                        .color(TEXT_MUTED),
                );

                ui.add_space(20.0);

                let nav_items = [
                    (Tab::Home, "Dashboard"),
                    (Tab::Servers, "Servers"),
                    (Tab::Subs, "Subscriptions"),
                    (Tab::Logs, "Core Logs"),
                ];

                for (tab, label) in nav_items {
                    let active = self.active_tab == tab;
                    let fill = if active {
                        egui::Color32::from_rgba_unmultiplied(56, 189, 248, 28)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let stroke = if active {
                        egui::Stroke::new(
                            1.0,
                            egui::Color32::from_rgba_unmultiplied(56, 189, 248, 125),
                        )
                    } else {
                        egui::Stroke::NONE
                    };
                    let text_col = if active { TEXT_PRIMARY } else { TEXT_MUTED };

                    let btn = egui::Button::new(
                        egui::RichText::new(label).size(13.0).color(text_col),
                    )
                    .fill(fill)
                    .stroke(stroke)
                    .rounding(egui::Rounding::same(8.0))
                    .min_size(egui::vec2(ui.available_width(), 34.0));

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
                        ui.painter().circle_filled(rect.center(), 4.5, dot_col);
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

        // Main Content Panel
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_MAIN)
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| match self.active_tab {
                Tab::Home => self.ui_home(ui, ctx, is_running),
                Tab::Servers => self.ui_servers(ui, ctx, is_running),
                Tab::Subs => self.ui_subs(ui, ctx),
                Tab::Logs => self.ui_logs(ui, ctx),
            });
    }
}

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(egui::Rounding::same(12.0))
        .inner_margin(egui::Margin::same(12.0))
}

fn stat_mini_card(ui: &mut egui::Ui, label: &str, value: &str, val_color: egui::Color32) {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(egui::Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(label)
                    .size(9.5)
                    .strong()
                    .color(TEXT_MUTED),
            );
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(value)
                    .size(13.0)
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
    let bg = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 30);
    egui::Frame::none()
        .fill(bg)
        .rounding(egui::Rounding::same(5.0))
        .inner_margin(egui::Margin::symmetric(5.5, 1.5))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(10.0).strong().color(color));
        });
}

fn draw_progress_bar(ui: &mut egui::Ui, fraction: f32) {
    let desired = egui::vec2(ui.available_width(), 7.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter();
    let r = egui::Rounding::same(4.0);
    painter.rect_filled(rect, r, BG_INPUT);

    let fill_w = (rect.width() * fraction).max(6.0);
    let fill_rect = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
    let col = if fraction > 0.85 {
        ACCENT_ROSE
    } else if fraction > 0.65 {
        ACCENT_AMBER
    } else {
        ACCENT_CYAN
    };
    painter.rect_filled(fill_rect, r, col);
}

fn draw_power_button(ui: &mut egui::Ui, is_running: bool) -> egui::Response {
    let size = egui::vec2(132.0, 132.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let center = rect.center();
    let painter = ui.painter();

    let accent = if is_running { ACCENT_GREEN } else { ACCENT_CYAN };
    let ring_col = if is_running {
        ACCENT_GREEN
    } else if resp.hovered() {
        ACCENT_CYAN
    } else {
        BORDER_SUBTLE
    };

    if is_running || resp.hovered() {
        let a1 = if is_running { 18 } else { 10 };
        let a2 = if is_running { 38 } else { 22 };
        painter.circle_filled(
            center,
            64.0,
            egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a1),
        );
        painter.circle_filled(
            center,
            54.0,
            egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), a2),
        );
    }

    let btn_fill = if resp.is_pointer_button_down_on() {
        BG_INPUT
    } else if resp.hovered() {
        BG_CARD_HOVER
    } else {
        BG_CARD
    };
    painter.circle_filled(center, 45.0, btn_fill);
    painter.circle_stroke(center, 45.0, egui::Stroke::new(2.5, ring_col));

    let icon_col = if is_running {
        ACCENT_GREEN
    } else if resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_MUTED
    };

    let mut arc_pts = Vec::with_capacity(40);
    let start_angle = -PI / 2.0 + 0.55;
    let end_angle = 3.0 * PI / 2.0 - 0.55;
    let r = 16.0;
    for step in 0..=36 {
        let t = step as f32 / 36.0;
        let angle = start_angle + t * (end_angle - start_angle);
        arc_pts.push(egui::pos2(
            center.x + r * angle.cos(),
            center.y + r * angle.sin(),
        ));
    }
    painter.add(egui::Shape::line(
        arc_pts,
        egui::Stroke::new(3.6, icon_col),
    ));
    painter.line_segment(
        [
            egui::pos2(center.x, center.y - 20.0),
            egui::pos2(center.x, center.y - 4.0),
        ],
        egui::Stroke::new(3.6, icon_col),
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn protocol_color(proto: &str) -> egui::Color32 {
    match proto {
        "VLESS" => ACCENT_CYAN,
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
            Some("< 1 day left".into())
        } else {
            Some(format!("{} days left", days))
        }
    }
}

fn apply_modern_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);

    let mut v = egui::Visuals::dark();
    v.window_fill = BG_MAIN;
    v.panel_fill = BG_MAIN;
    v.extreme_bg_color = BG_INPUT;
    v.faint_bg_color = BG_CARD;
    v.window_rounding = egui::Rounding::same(12.0);

    v.widgets.noninteractive.bg_fill = BG_CARD;
    v.widgets.noninteractive.weak_bg_fill = BG_CARD;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER_SUBTLE);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.noninteractive.rounding = egui::Rounding::same(8.0);

    v.widgets.inactive.bg_fill = BG_CARD;
    v.widgets.inactive.weak_bg_fill = BG_CARD;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER_SUBTLE);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    v.widgets.inactive.rounding = egui::Rounding::same(8.0);

    v.widgets.hovered.bg_fill = BG_CARD_HOVER;
    v.widgets.hovered.weak_bg_fill = BG_CARD_HOVER;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT_CYAN);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.widgets.hovered.rounding = egui::Rounding::same(8.0);

    v.widgets.active.bg_fill = egui::Color32::from_rgb(34, 46, 72);
    v.widgets.active.weak_bg_fill = egui::Color32::from_rgb(34, 46, 72);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.2, ACCENT_CYAN);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    v.widgets.active.rounding = egui::Rounding::same(8.0);

    v.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(56, 189, 248, 45);
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT_CYAN);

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
                    (56, 189, 248, 255)
                } else if dist <= 4.5 {
                    (34, 211, 138, 255)
                } else {
                    (15, 20, 34, 255)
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
            .with_inner_size([720.0, 560.0])
            .with_min_inner_size([620.0, 480.0])
            .with_icon(generate_app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "RustProxy",
        options,
        Box::new(|cc| Ok(Box::new(ProxyApp::new(cc)))),
    )
}
