use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Profile {
    pub name: String,
    pub uri: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub ping_ms: Option<u32>,
    #[serde(default)]
    pub sub_url: Option<String>,
    #[serde(default)]
    pub country: String,
    #[serde(default)]
    pub security: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub sni: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct SubInfo {
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub expire: u64,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ProxyMode {
    #[default]
    SystemProxy,
    Tun,
    LocalOnly,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum ThemeMode {
    #[default]
    PitchBlack,
    Dark,
    Light,
}

fn default_port() -> u16 {
    10808
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AppConfig {
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub subscriptions: Vec<String>,
    #[serde(default)]
    pub sub_infos: Vec<SubInfo>,
    #[serde(default)]
    pub selected_index: Option<usize>,
    #[serde(default)]
    pub proxy_mode: ProxyMode,
    #[serde(default = "default_port")]
    pub local_port: u16,
    #[serde(default)]
    pub bypass_iran: bool,
    #[serde(default)]
    pub bypass_rules: Vec<String>,
    #[serde(default)]
    pub theme: ThemeMode,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            profiles: Vec::new(),
            subscriptions: Vec::new(),
            sub_infos: Vec::new(),
            selected_index: None,
            proxy_mode: ProxyMode::SystemProxy,
            local_port: 10808,
            bypass_iran: true,
            bypass_rules: Vec::new(),
            theme: ThemeMode::PitchBlack,
        }
    }
}

impl AppConfig {
    fn config_path() -> PathBuf {
        if let Some(proj_dirs) = ProjectDirs::from("com", "bemahyar", "RustProxy") {
            let dir = proj_dirs.config_dir();
            let _ = fs::create_dir_all(dir);
            return dir.join("config.json");
        }
        PathBuf::from("config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        fs::read_to_string(path)
            .ok()
            .and_then(|data| serde_json::from_str(&data).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
