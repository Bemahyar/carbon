#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod parser;
mod storage;

use core::CoreManager;
use eframe::egui;
use storage::AppConfig;

struct ProxyApp {
    config: AppConfig,
    core: CoreManager,
    import_text: String,
    status_msg: String,
}

impl ProxyApp {
    fn new() -> Self {
        Self {
            config: AppConfig::load(),
            core: CoreManager::new(),
            import_text: String::new(),
            status_msg: "Ready".into(),
        }
    }

    fn handle_import(&mut self) {
        match parser::import_input(&self.import_text) {
            Ok((new_profiles, sub_url)) => {
                let count = new_profiles.len();
                self.config.profiles.extend(new_profiles);
                if let Some(url) = sub_url {
                    if !self.config.subscriptions.contains(&url) {
                        self.config.subscriptions.push(url);
                    }
                }
                if self.config.selected_index.is_none() && !self.config.profiles.is_empty() {
                    self.config.selected_index = Some(0);
                }
                self.config.save();
                self.import_text.clear();
                self.status_msg = format!("Imported & saved {} server(s).", count);
            }
            Err(err) => self.status_msg = err,
        }
    }

    fn refresh_subscriptions(&mut self) {
        if self.config.subscriptions.is_empty() {
            self.status_msg = "No saved subscriptions.".into();
            return;
        }
        let mut updated = Vec::new();
        for url in &self.config.subscriptions {
            if let Ok((profiles, _)) = parser::import_input(url) {
                updated.extend(profiles);
            }
        }
        if !updated.is_empty() {
            self.config.profiles = updated;
            self.config.selected_index = Some(0);
            self.config.save();
            self.status_msg = "Subscriptions updated.".into();
        } else {
            self.status_msg = "Failed to update subscriptions.".into();
        }
    }
}

impl eframe::App for ProxyApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let is_running = self.core.is_running();

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("RustProxy");
            ui.separator();

            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_text)
                        .hint_text("vless://... or Subscription URL")
                        .desired_width(250.0),
                );
                if ui.button("Import").clicked() {
                    self.handle_import();
                }
                if ui.button("Update Subs").clicked() {
                    self.refresh_subscriptions();
                }
            });

            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if ui
                    .checkbox(&mut self.config.tun_enabled, "TUN Mode (Admin)")
                    .changed()
                {
                    self.config.save();
                }

                ui.add_space(16.0);

                let btn_label = if is_running { "Disconnect" } else { "Connect" };
                if ui.button(btn_label).clicked() {
                    if is_running {
                        self.core.stop();
                        self.status_msg = "Disconnected.".into();
                    } else if let Some(idx) = self.config.selected_index {
                        if let Some(profile) = self.config.profiles.get(idx) {
                            match self.core.start(&profile.uri, self.config.tun_enabled) {
                                Ok(_) => self.status_msg = format!("Connected: {}", profile.name),
                                Err(e) => self.status_msg = e,
                            }
                        }
                    } else {
                        self.status_msg = "Select a server first.".into();
                    }
                }
            });

            ui.add_space(6.0);
            ui.label(&self.status_msg);
            ui.separator();

            egui::ScrollArea::vertical().show(ui, |ui| {
                let mut select_idx = None;
                let mut delete_idx = None;

                for (i, profile) in self.config.profiles.iter().enumerate() {
                    let selected = self.config.selected_index == Some(i);
                    ui.horizontal(|ui| {
                        if ui.selectable_label(selected, &profile.name).clicked() {
                            select_idx = Some(i);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("X").clicked() {
                                delete_idx = Some(i);
                            }
                        });
                    });
                }

                if let Some(idx) = select_idx {
                    self.config.selected_index = Some(idx);
                    self.config.save();
                }

                if let Some(idx) = delete_idx {
                    self.config.profiles.remove(idx);
                    self.config.selected_index = None;
                    self.config.save();
                }
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([440.0, 500.0])
            .with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "RustProxy",
        options,
        Box::new(|_cc| Ok(Box::new(ProxyApp::new()))),
    )
}
