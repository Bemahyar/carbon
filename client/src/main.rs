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
use storage::{AppConfig, Profile, ProxyMode, SubInfo, ThemeMode};

#[derive(Clone, Copy)]
struct Palette {
    bg_main: egui::Color32,
    bg_surface: egui::Color32,
    bg_hover: egui::Color32,
    bg_input: egui::Color32,
    border: egui::Color32,
    text_main: egui::Color32,
    text_muted: egui::Color32,
    accent: egui::Color32,
    accent_text: egui::Color32,
    selected_bg: egui::Color32,
    green: egui::Color32,
    amber: egui::Color32,
    red: egui::Color32,
    is_dark: bool,
}

fn palette_for(mode: ThemeMode) -> Palette {
    match mode {
        ThemeMode::PitchBlack => Palette {
            bg_main: egui::Color32::from_rgb(7, 7, 9),
            bg_surface: egui::Color32::from_rgb(15, 15, 18),
            bg_hover: egui::Color32::from_rgb(24, 24, 29),
            bg_input: egui::Color32::from_rgb(11, 11, 14),
            border: egui::Color32::from_rgb(34, 34, 40),
            text_main: egui::Color32::from_rgb(244, 244, 246),
            text_muted: egui::Color32::from_rgb(138, 138, 148),
            accent: egui::Color32::from_rgb(244, 244, 246),
            accent_text: egui::Color32::from_rgb(10, 10, 12),
            selected_bg: egui::Color32::from_rgb(28, 28, 34),
            green: egui::Color32::from_rgb(22, 185, 129),
            amber: egui::Color32::from_rgb(245, 158, 11),
            red: egui::Color32::from_rgb(239, 68, 68),
            is_dark: true,
        },
        ThemeMode::Dark => Palette {
            bg_main: egui::Color32::from_rgb(22, 23, 27),
            bg_surface: egui::Color32::from_rgb(30, 32, 38),
            bg_hover: egui::Color32::from_rgb(40, 42, 50),
            bg_input: egui::Color32::from_rgb(18, 19, 23),
            border: egui::Color32::from_rgb(50, 53, 62),
            text_main: egui::Color32::from_rgb(238, 240, 244),
            text_muted: egui::Color32::from_rgb(148, 152, 164),
            accent: egui::Color32::from_rgb(238, 240, 244),
            accent_text: egui::Color32::from_rgb(20, 21, 25),
            selected_bg: egui::Color32::from_rgb(44, 47, 56),
            green: egui::Color32::from_rgb(22, 185, 129),
            amber: egui::Color32::from_rgb(245, 158, 11),
            red: egui::Color32::from_rgb(239, 68, 68),
            is_dark: true,
        },
        ThemeMode::Light => Palette {
            bg_main: egui::Color32::from_rgb(245, 246, 248),
            bg_surface: egui::Color32::from_rgb(255, 255, 255),
            bg_hover: egui::Color32::from_rgb(236, 238, 242),
            bg_input: egui::Color32::from_rgb(248, 249, 251),
            border: egui::Color32::from_rgb(224, 226, 232),
            text_main: egui::Color32::from_rgb(20, 22, 26),
            text_muted: egui::Color32::from_rgb(112, 118, 128),
            accent: egui::Color32::from_rgb(24, 24, 28),
            accent_text: egui::Color32::from_rgb(255, 255, 255),
            selected_bg: egui::Color32::from_rgb(235, 237, 242),
            green: egui::Color32::from_rgb(16, 158, 110),
            amber: egui::Color32::from_rgb(217, 119, 6),
            red: egui::Color32::from_rgb(220, 38, 38),
            is_dark: false,
        },
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum View {
    Home,
    Settings,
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
    was_running: bool,
    connected_at: Option<Instant>,
    import_text: String,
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
        let mut config = AppConfig::load();
        for p in &mut config.profiles {
            parser::enrich_profile(p);
        }
        apply_theme(&cc.egui_ctx, config.theme);

        let (import_tx, import_rx) = mpsc::channel();
        let (ping_tx, ping_rx) = mpsc::channel();
        Self {
            config,
            core: CoreManager::new(),
            view: View::Home,
            was_running: false,
            connected_at: None,
            import_text: String::new(),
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
                        self.was_running = true;
                        self.connected_at = Some(Instant::now());
                        self.status_msg =
                            format!("Connected: {}", flags::clean_display_name(&profile.name));
                    }
                    Err(e) => {
                        self.was_running = false;
                        self.connected_at = None;
                        self.status_msg = e;
                    }
                }
            }
        } else {
            self.status_msg = "Select a server first.".into();
        }
    }

    fn disconnect(&mut self) {
        self.was_running = false;
        self.connected_at = None;
        self.core.stop();
        self.status_msg = "Disconnected".into();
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
                    self.status_msg = "Ping test complete.".into();
                    ping_changed = true;
                }
            }
        }
        if ping_changed {
            self.config.save();
        }
    }

    fn ui_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: Palette, is_running: bool) {
        let selected_profile = self
            .config
            .selected_index
            .and_then(|i| self.config.profiles.get(i))
            .cloned();

        let mode_tag = match self.config.proxy_mode {
            ProxyMode::SystemProxy => "System",
            ProxyMode::Tun => "TUN",
            ProxyMode::LocalOnly => "Local",
        };

        // 1. Clean Connection Card
        card_frame(pal).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if let Some(p) = &selected_profile {
                    flags::draw_flag(ui, &p.country, egui::vec2(28.0, 18.0));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(flags::clean_display_name(&p.name))
                                .size(14.0)
                                .strong()
                                .color(pal.text_main),
                        );
                        let meta = match (is_running, self.connected_at) {
                            (true, Some(t)) => {
                                format!("{} • {} • {}", mode_tag, p.protocol, format_uptime(t.elapsed().as_secs()))
                            }
                            _ => format!("{} • {}", mode_tag, p.protocol),
                        };
                        ui.label(egui::RichText::new(meta).size(11.5).color(pal.text_muted));
                    });
                } else {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("No server selected")
                                .size(14.0)
                                .strong()
                                .color(pal.text_main),
                        );
                        ui.label(
                            egui::RichText::new("Paste a link below to get started")
                                .size(11.5)
                                .color(pal.text_muted),
                        );
                    });
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (btn_txt, btn_fill) = if is_running {
                        ("Disconnect", pal.red)
                    } else {
                        ("Connect", pal.green)
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(btn_txt)
                            .size(13.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    )
                    .fill(btn_fill)
                    .stroke(egui::Stroke::NONE)
                    .rounding(egui::Rounding::same(7.0))
                    .min_size(egui::vec2(104.0, 34.0));

                    if ui.add(btn).clicked() {
                        if is_running {
                            self.disconnect();
                        } else {
                            self.connect_selected();
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);

        // 2. Clean Import Row
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.import_text)
                    .hint_text("Paste config or subscription link...")
                    .desired_width(ui.available_width() - 78.0),
            );
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.start_import(ctx);
            }
            let import_btn = egui::Button::new(
                egui::RichText::new("Import")
                    .size(12.5)
                    .strong()
                    .color(pal.accent_text),
            )
            .fill(pal.accent)
            .stroke(egui::Stroke::NONE)
            .rounding(egui::Rounding::same(6.0))
            .min_size(egui::vec2(70.0, 26.0));

            if ui.add_enabled(!self.is_loading, import_btn).clicked() {
                self.start_import(ctx);
            }
        });

        ui.add_space(10.0);

        // 3. Minimal Server List Header
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Servers ({})", self.config.profiles.len()))
                    .size(12.0)
                    .strong()
                    .color(pal.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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

        // 4. Clean Server List
        let mut select_idx = None;
        let mut connect_idx = None;
        let mut delete_idx = None;

        egui::Frame::none()
            .fill(pal.bg_surface)
            .stroke(egui::Stroke::new(1.0, pal.border))
            .rounding(egui::Rounding::same(8.0))
            .inner_margin(egui::Margin::same(6.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height((ui.available_height() - 24.0).max(180.0));

                egui::ScrollArea::vertical()
                    .id_salt("home_servers")
                    .show(ui, |ui| {
                        if self.config.profiles.is_empty() {
                            ui.add_space(50.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new("No servers yet.")
                                        .size(12.5)
                                        .color(pal.text_muted),
                                );
                            });
                        }

                        for (i, profile) in self.config.profiles.iter().enumerate() {
                            let selected = self.config.selected_index == Some(i);
                            let row_fill = if selected {
                                pal.selected_bg
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            let row_stroke = if selected {
                                egui::Stroke::new(1.0, pal.border)
                            } else {
                                egui::Stroke::NONE
                            };

                            let resp = egui::Frame::none()
                                .fill(row_fill)
                                .stroke(row_stroke)
                                .rounding(egui::Rounding::same(6.0))
                                .inner_margin(egui::Margin::symmetric(10.0, 7.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        flags::draw_flag(ui, &profile.country, egui::vec2(22.0, 15.0));
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(flags::clean_display_name(&profile.name))
                                                .size(13.0)
                                                .color(pal.text_main),
                                        );

                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            egui::RichText::new("×")
                                                                .size(14.0)
                                                                .color(pal.text_muted),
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
                                                            .size(11.5)
                                                            .monospace()
                                                            .color(ping_color(ms, pal)),
                                                    );
                                                }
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

        // Quiet Footer
        ui.add_space(4.0);
        ui.label(egui::RichText::new(&self.status_msg).size(11.5).color(pal.text_muted));
    }

    fn ui_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: Palette, is_running: bool) {
        egui::ScrollArea::vertical().id_salt("settings_scroll").show(ui, |ui| {
            // 1. Theme Section
            card_frame(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Theme")
                        .size(13.0)
                        .strong()
                        .color(pal.text_main),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    let themes = [
                        (ThemeMode::PitchBlack, "Black"),
                        (ThemeMode::Dark, "Dark"),
                        (ThemeMode::Light, "Light"),
                    ];
                    let btn_w = (ui.available_width() - 12.0) / 3.0;
                    for (t, label) in themes {
                        let active = self.config.theme == t;
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .size(12.5)
                                .color(if active { pal.accent_text } else { pal.text_main }),
                        )
                        .fill(if active { pal.accent } else { pal.bg_input })
                        .stroke(egui::Stroke::new(1.0, if active { pal.accent } else { pal.border }))
                        .rounding(egui::Rounding::same(6.0))
                        .min_size(egui::vec2(btn_w, 28.0));

                        if ui.add(btn).clicked() && !active {
                            self.config.theme = t;
                            self.config.save();
                            apply_theme(ctx, t);
                        }
                    }
                });
            });

            ui.add_space(10.0);

            // 2. Connection & Routing Section
            card_frame(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("Routing Mode")
                        .size(13.0)
                        .strong()
                        .color(pal.text_main),
                );
                ui.add_space(6.0);

                let mut mode_changed = false;
                ui.horizontal(|ui| {
                    let modes = [
                        (ProxyMode::SystemProxy, "System Proxy"),
                        (ProxyMode::Tun, "TUN (VPN)"),
                        (ProxyMode::LocalOnly, "Local :10808"),
                    ];
                    let btn_w = (ui.available_width() - 12.0) / 3.0;
                    for (m, label) in modes {
                        let active = self.config.proxy_mode == m;
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .size(12.0)
                                .color(if active { pal.accent_text } else { pal.text_main }),
                        )
                        .fill(if active { pal.accent } else { pal.bg_input })
                        .stroke(egui::Stroke::new(1.0, if active { pal.accent } else { pal.border }))
                        .rounding(egui::Rounding::same(6.0))
                        .min_size(egui::vec2(btn_w, 28.0));

                        if ui.add(btn).clicked() && !active {
                            self.config.proxy_mode = m;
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

                ui.add_space(8.0);
                if ui
                    .checkbox(&mut self.config.bypass_iran, "Direct .ir domains & local network")
                    .changed()
                {
                    self.config.save();
                    if is_running {
                        self.connect_selected();
                    }
                }
            });

            ui.add_space(10.0);

            // 3. Subscriptions & Tools Section
            card_frame(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Subscriptions ({})", self.config.subscriptions.len()))
                            .size(13.0)
                            .strong()
                            .color(pal.text_main),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Clear Servers").clicked() {
                            self.disconnect();
                            self.config.profiles.clear();
                            self.config.selected_index = None;
                            self.config.save();
                        }
                        if ui.small_button("Sort Ping").clicked() {
                            self.config
                                .profiles
                                .sort_by_key(|p| p.ping_ms.unwrap_or(u32::MAX));
                            if !self.config.profiles.is_empty() {
                                self.config.selected_index = Some(0);
                            }
                            self.config.save();
                        }
                    });
                });

                if self.config.subscriptions.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("No subscriptions saved.")
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                } else {
                    let mut remove_url: Option<String> = None;
                    for url in &self.config.subscriptions {
                        ui.add_space(6.0);
                        let info = self.config.sub_infos.iter().find(|s| &s.url == url);
                        let title = info.map(|i| i.title.as_str()).unwrap_or("Subscription");
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(title).size(12.5).color(pal.text_main));
                            if let Some(exp) = info.and_then(|i| format_expire(i.expire)) {
                                ui.label(egui::RichText::new(exp).size(11.0).color(pal.amber));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Remove").size(11.5).color(pal.red),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    remove_url = Some(url.clone());
                                }
                            });
                        });
                        if let Some(i) = info {
                            let used = i.upload.saturating_add(i.download);
                            if i.total > 0 {
                                let frac = (used as f32 / i.total as f32).clamp(0.0, 1.0);
                                draw_progress_bar(ui, frac, pal);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} / {} ({:.0}%)",
                                        format_bytes(used),
                                        format_bytes(i.total),
                                        frac * 100.0
                                    ))
                                    .size(11.0)
                                    .color(pal.text_muted),
                                );
                            }
                        }
                    }

                    if let Some(url) = remove_url {
                        self.config.subscriptions.retain(|u| u != &url);
                        self.config.sub_infos.retain(|s| s.url != url);
                        self.config
                            .profiles
                            .retain(|p| p.sub_url.as_deref() != Some(url.as_str()));
                        self.config.selected_index = None;
                        self.config.save();
                    }
                }
            });

            ui.add_space(10.0);

            // 4. Core Logs Section
            let logs = self.core.get_logs();
            card_frame(pal).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Core Logs")
                            .size(13.0)
                            .strong()
                            .color(pal.text_main),
                    );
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
                    .fill(pal.bg_input)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .rounding(egui::Rounding::same(6.0))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .id_salt("settings_logs")
                            .max_height(150.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if logs.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No logs yet.")
                                            .monospace()
                                            .size(11.0)
                                            .color(pal.text_muted),
                                    );
                                }
                                for line in logs {
                                    let col = if line.contains("ERROR") || line.contains("FATAL") {
                                        pal.red
                                    } else if line.contains("WARN") {
                                        pal.amber
                                    } else {
                                        pal.text_main
                                    };
                                    ui.label(
                                        egui::RichText::new(line)
                                            .monospace()
                                            .size(11.0)
                                            .color(col),
                                    );
                                }
                            });
                    });
            });
        });
    }
}

impl eframe::App for ProxyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background();
        let is_running = self.core.is_running();
        if self.was_running && !is_running {
            self.was_running = false;
            self.connected_at = None;
            self.status_msg = "Connection stopped — check Logs in Settings.".into();
        }
        if is_running && self.view == View::Home {
            ctx.request_repaint_after(Duration::from_secs(1));
        } else if is_running && self.view == View::Settings {
            ctx.request_repaint_after(Duration::from_millis(800));
        }

        let pal = palette_for(self.config.theme);

        // Minimal Neutral Top Bar (Only Home & Settings)
        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_surface)
                    .stroke(egui::Stroke::new(1.0, pal.border))
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let dot_col = if is_running { pal.green } else { pal.text_muted };
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 4.0, dot_col);
                    ui.label(
                        egui::RichText::new("RustProxy")
                            .size(15.0)
                            .strong()
                            .color(pal.text_main),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for (v, lbl) in [(View::Settings, "Settings"), (View::Home, "Home")] {
                            let active = self.view == v;
                            let btn = egui::Button::new(
                                egui::RichText::new(lbl)
                                    .size(12.5)
                                    .color(if active { pal.text_main } else { pal.text_muted }),
                            )
                            .fill(if active {
                                pal.bg_hover
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .stroke(egui::Stroke::NONE)
                            .rounding(egui::Rounding::same(6.0));

                            if ui.add(btn).clicked() {
                                self.view = v;
                            }
                        }
                    });
                });
            });

        // Centered Responsive Content Container (Never Stretches Awkwardly When Maximized)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_main)
                    .inner_margin(egui::Margin::same(16.0)),
            )
            .show(ctx, |ui| {
                let max_w = 560.0_f32.min(ui.available_width());
                let side_pad = ((ui.available_width() - max_w) * 0.5).max(0.0);

                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(side_pad, 0.0))
                    .show(ui, |ui| match self.view {
                        View::Home => self.ui_home(ui, ctx, pal, is_running),
                        View::Settings => self.ui_settings(ui, ctx, pal, is_running),
                    });
            });
    }
}

fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // Clean native Windows UI font + Persian fallback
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
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\tahoma.ttf") {
        fonts
            .font_data
            .insert("tahoma".to_owned(), egui::FontData::from_owned(bytes));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push("tahoma".to_owned());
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

fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let pal = palette_for(mode);
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(7.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);

    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(16.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(12.5));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(11.5));

    let mut v = if pal.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    v.window_fill = pal.bg_main;
    v.panel_fill = pal.bg_main;
    v.extreme_bg_color = pal.bg_input;
    v.faint_bg_color = pal.bg_surface;
    v.window_rounding = egui::Rounding::same(8.0);

    v.widgets.noninteractive.bg_fill = pal.bg_surface;
    v.widgets.noninteractive.weak_bg_fill = pal.bg_surface;
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, pal.border);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, pal.text_main);
    v.widgets.noninteractive.rounding = egui::Rounding::same(6.0);

    v.widgets.inactive.bg_fill = pal.bg_surface;
    v.widgets.inactive.weak_bg_fill = pal.bg_surface;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, pal.border);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, pal.text_main);
    v.widgets.inactive.rounding = egui::Rounding::same(6.0);

    v.widgets.hovered.bg_fill = pal.bg_hover;
    v.widgets.hovered.weak_bg_fill = pal.bg_hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, pal.text_muted);
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, pal.text_main);
    v.widgets.hovered.rounding = egui::Rounding::same(6.0);

    v.widgets.active.bg_fill = pal.bg_hover;
    v.widgets.active.weak_bg_fill = pal.bg_hover;
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, pal.accent);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, pal.text_main);
    v.widgets.active.rounding = egui::Rounding::same(6.0);

    v.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(128, 128, 140, 60);
    v.selection.stroke = egui::Stroke::new(1.0, pal.accent);

    style.visuals = v;
    ctx.set_style(style);
}

fn card_frame(pal: Palette) -> egui::Frame {
    egui::Frame::none()
        .fill(pal.bg_surface)
        .stroke(egui::Stroke::new(1.0, pal.border))
        .rounding(egui::Rounding::same(8.0))
        .inner_margin(egui::Margin::same(12.0))
}

fn draw_progress_bar(ui: &mut egui::Ui, fraction: f32, pal: Palette) {
    let desired = egui::vec2(ui.available_width(), 5.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    let painter = ui.painter();
    let r = egui::Rounding::same(3.0);
    painter.rect_filled(rect, r, pal.bg_input);
    let fill_w = (rect.width() * fraction).max(5.0);
    let fill_rect = egui::Rect::from_min_size(rect.min, egui::vec2(fill_w, rect.height()));
    let col = if fraction > 0.85 {
        pal.red
    } else if fraction > 0.65 {
        pal.amber
    } else {
        pal.accent
    };
    painter.rect_filled(fill_rect, r, col);
}

fn ping_color(ms: u32, pal: Palette) -> egui::Color32 {
    if ms < 200 {
        pal.green
    } else if ms < 550 {
        pal.amber
    } else {
        pal.red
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
                let (r, g, b, a) = if (dist - 11.5).abs() <= 1.8 {
                    (240, 240, 244, 255)
                } else if dist <= 4.5 {
                    (22, 185, 129, 255)
                } else {
                    (15, 15, 18, 255)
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
            .with_inner_size([460.0, 560.0])
            .with_min_inner_size([400.0, 440.0])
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
