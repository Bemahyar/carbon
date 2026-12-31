#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod country;
mod parser;
mod storage;
mod sysproxy;

use core::{
    explain_error, normalize_bypass_entry, test_proxy_connectivity, wait_for_local_port,
    CoreManager,
};
use serde::Serialize;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use storage::{AppConfig, ProxyMode, ThemeMode};
use sysinfo::Networks;
use tauri::menu::{MenuBuilder, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

struct InnerState {
    config: AppConfig,
    core: CoreManager,
    status: String,
    connected_at: Option<Instant>,
    last_error: Option<String>,
    error_hint: Option<String>,
    real_ping_ms: Option<u32>,
    networks: Networks,
    last_traffic_at: Option<Instant>,
    last_tun_seen: bool,
    down_bps: u64,
    up_bps: u64,
    session_down: u64,
    session_up: u64,
}

struct SharedState(Arc<Mutex<InnerState>>);

#[derive(Serialize)]
struct BackendSnapshot {
    config: AppConfig,
    running: bool,
    status: String,
    connected_secs: Option<u64>,
    real_ping_ms: Option<u32>,
    last_error: Option<String>,
    error_hint: Option<String>,
    logs: Vec<String>,
}

#[derive(Serialize)]
struct TrafficSnapshot {
    down_bps: u64,
    up_bps: u64,
    session_down: u64,
    session_up: u64,
}

#[derive(Serialize)]
struct ImportResponse {
    state: BackendSnapshot,
    count: usize,
}

#[derive(Serialize)]
struct UpdateResponse {
    state: BackendSnapshot,
    updated: usize,
}

fn clean_display_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|&c| !(('\u{1F1E6}'..='\u{1F1FF}').contains(&c) || c == '\u{FE0F}'))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        name.to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_info_node(name: &str, server: &str) -> bool {
    let host = server.trim().to_lowercase();
    if host == "127.0.0.1" || host == "0.0.0.0" || host == "localhost" {
        return true;
    }
    let lower = name.to_lowercase();
    if name.contains('⏳') || name.contains('📅') || name.contains('📊') {
        return true;
    }
    if lower.contains("∞ d")
        || lower.contains("expire")
        || lower.contains("remaining")
        || lower.contains("traffic")
        || name.contains("انقضا")
        || name.contains("حجم")
        || name.contains("باقی")
    {
        return true;
    }
    let bytes = lower.as_bytes();
    for unit in [" gb", " mb", " tb"] {
        if let Some(pos) = lower.find(unit) {
            if pos > 0 && bytes[pos - 1].is_ascii_digit() {
                return true;
            }
        }
    }
    false
}

fn first_real_server_index(config: &AppConfig) -> Option<usize> {
    config
        .profiles
        .iter()
        .position(|p| !is_info_node(&p.name, &p.server))
        .or_else(|| if config.profiles.is_empty() { None } else { Some(0) })
}

fn reset_traffic(inner: &mut InnerState, clear_totals: bool) {
    inner.down_bps = 0;
    inner.up_bps = 0;
    inner.last_traffic_at = None;
    inner.last_tun_seen = false;
    if clear_totals {
        inner.session_down = 0;
        inner.session_up = 0;
    }
    inner.networks.refresh_list();
}

fn open_or_focus_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    if let Ok(win) = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Carbon")
        .inner_size(520.0, 680.0)
        .min_inner_size(360.0, 520.0)
        .resizable(true)
        .center()
        .build()
    {
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn snapshot(inner: &mut InnerState) -> BackendSnapshot {
    let running = inner.core.is_running();
    if let Some(core_err) = inner.core.get_last_error() {
        if inner.last_error.as_deref() != Some(core_err.as_str()) {
            inner.error_hint = Some(explain_error(&core_err));
            inner.last_error = Some(core_err);
        }
    }
    if !running && inner.connected_at.is_some() {
        inner.connected_at = None;
        inner.real_ping_ms = None;
        reset_traffic(inner, false);
        if inner.last_error.is_none() {
            let fallback = inner
                .core
                .get_logs()
                .into_iter()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or_else(|| "sing-box process terminated unexpectedly.".into());
            inner.error_hint = Some(explain_error(&fallback));
            inner.last_error = Some(fallback);
        }
        inner.status = "Connection failed".into();
    }
    BackendSnapshot {
        config: inner.config.clone(),
        running,
        status: inner.status.clone(),
        connected_secs: if running {
            inner.connected_at.map(|t| t.elapsed().as_secs())
        } else {
            None
        },
        real_ping_ms: if running { inner.real_ping_ms } else { None },
        last_error: inner.last_error.clone(),
        error_hint: inner.error_hint.clone(),
        logs: inner.core.get_logs(),
    }
}

fn restart_if_running(inner: &mut InnerState) -> Result<(), String> {
    if inner.core.is_running() {
        if let Some(idx) = inner.config.selected_index {
            if let Some(p) = inner.config.profiles.get(idx).cloned() {
                let mode = inner.config.proxy_mode;
                let port = inner.config.local_port;
                let bypass = inner.config.bypass_iran;
                let rules = inner.config.bypass_rules.clone();
                inner.core.start(&p.uri, mode, port, bypass, &rules)?;
                reset_traffic(inner, false);
            }
        }
    }
    Ok(())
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

#[tauri::command]
fn get_state(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn get_traffic(state: State<'_, SharedState>) -> Result<TrafficSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    if !inner.core.is_running() {
        inner.down_bps = 0;
        inner.up_bps = 0;
        inner.last_traffic_at = None;
        inner.last_tun_seen = false;
        return Ok(TrafficSnapshot {
            down_bps: 0,
            up_bps: 0,
            session_down: inner.session_down,
            session_up: inner.session_up,
        });
    }

    inner.networks.refresh_list();
    let now = Instant::now();

    let mut tun_found = false;
    let mut tun_rx: u64 = 0;
    let mut tun_tx: u64 = 0;
    let mut nic_rx: u64 = 0;
    let mut nic_tx: u64 = 0;

    for (name, data) in &inner.networks {
        let lower = name.to_lowercase();
        if lower.contains("carbontun") || lower.contains("wintun") {
            tun_found = true;
            tun_rx = tun_rx.saturating_add(data.received());
            tun_tx = tun_tx.saturating_add(data.transmitted());
        } else if !lower.contains("loopback")
            && !lower.contains("pseudo")
            && !lower.contains("teredo")
            && !lower.contains("isatap")
            && !lower.contains("vethernet")
        {
            nic_rx = nic_rx.saturating_add(data.received());
            nic_tx = nic_tx.saturating_add(data.transmitted());
        }
    }

    if tun_found && !inner.last_tun_seen {
        inner.last_tun_seen = true;
        inner.last_traffic_at = Some(now);
        return Ok(TrafficSnapshot {
            down_bps: 0,
            up_bps: 0,
            session_down: inner.session_down,
            session_up: inner.session_up,
        });
    }

    let (rx, tx) = if tun_found {
        (tun_rx, tun_tx)
    } else {
        (nic_rx, nic_tx)
    };

    if let Some(prev) = inner.last_traffic_at {
        let dt = now.duration_since(prev).as_secs_f64().max(0.25);
        inner.down_bps = (rx as f64 / dt) as u64;
        inner.up_bps = (tx as f64 / dt) as u64;
        inner.session_down = inner.session_down.saturating_add(rx);
        inner.session_up = inner.session_up.saturating_add(tx);
    }
    inner.last_traffic_at = Some(now);

    Ok(TrafficSnapshot {
        down_bps: inner.down_bps,
        up_bps: inner.up_bps,
        session_down: inner.session_down,
        session_up: inner.session_up,
    })
}

#[tauri::command]
async fn import_link(
    input: String,
    state: State<'_, SharedState>,
) -> Result<ImportResponse, String> {
    let (new_profiles, sub_info) =
        tauri::async_runtime::spawn_blocking(move || parser::import_input(&input))
            .await
            .map_err(|e| e.to_string())??;

    let count = new_profiles.len();
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    if let Some(info) = sub_info {
        inner
            .config
            .profiles
            .retain(|p| p.sub_url.as_deref() != Some(info.url.as_str()));
        if !inner.config.subscriptions.contains(&info.url) {
            inner.config.subscriptions.push(info.url.clone());
        }
        inner.config.sub_infos.retain(|s| s.url != info.url);
        inner.config.sub_infos.push(info);
    }
    inner.config.profiles.extend(new_profiles);
    if inner.config.selected_index.is_none() {
        inner.config.selected_index = first_real_server_index(&inner.config);
    }
    inner.config.save();
    inner.status = format!("Imported {} server(s).", count);
    Ok(ImportResponse {
        state: snapshot(&mut inner),
        count,
    })
}

#[tauri::command]
async fn update_subs(state: State<'_, SharedState>) -> Result<UpdateResponse, String> {
    let urls = {
        let inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
        inner.config.subscriptions.clone()
    };
    if urls.is_empty() {
        return Err("No saved subscriptions.".into());
    }

    let (all_profiles, all_infos, ok_count) = tauri::async_runtime::spawn_blocking(move || {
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
        (all_profiles, all_infos, ok_count)
    })
    .await
    .map_err(|e| e.to_string())?;

    if ok_count == 0 {
        return Err("Failed to update subscriptions.".into());
    }

    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.config.profiles.retain(|p| p.sub_url.is_none());
    inner.config.profiles.extend(all_profiles);
    inner.config.sub_infos = all_infos;
    inner.config.selected_index = first_real_server_index(&inner.config);
    inner.config.save();
    inner.status = format!(
        "Updated {} sub(s) • {} servers",
        ok_count,
        inner.config.profiles.len()
    );
    Ok(UpdateResponse {
        state: snapshot(&mut inner),
        updated: ok_count,
    })
}

#[tauri::command]
async fn ping_all(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let (is_tun_running, local_port, sel_idx, targets) = {
        let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
        let is_tun_running =
            inner.core.is_running() && inner.config.proxy_mode == ProxyMode::Tun;
        let targets: Vec<(usize, String, u16)> = inner
            .config
            .profiles
            .iter()
            .enumerate()
            .filter(|(_, p)| !is_info_node(&p.name, &p.server))
            .map(|(i, p)| (i, p.server.clone(), p.port))
            .collect();
        (
            is_tun_running,
            inner.config.local_port,
            inner.config.selected_index,
            targets,
        )
    };

    // Prevent TUN's gVisor local handshake from overwriting all servers with bogus ~2 ms pings
    if is_tun_running {
        let probe =
            tauri::async_runtime::spawn_blocking(move || test_proxy_connectivity(local_port))
                .await
                .map_err(|e| e.to_string())?;
        let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
        if let Ok(ms) = probe {
            inner.real_ping_ms = Some(ms);
            if let Some(idx) = sel_idx {
                if let Some(p) = inner.config.profiles.get_mut(idx) {
                    p.ping_ms = Some(ms);
                }
            }
            inner.config.save();
        }
        return Err(
            "TUN Mode intercepts direct TCP pings as ~2 ms. Active server ping refreshed; disconnect TUN to ping all."
                .into(),
        );
    }

    let results = tauri::async_runtime::spawn_blocking(move || {
        let handles: Vec<_> = targets
            .into_iter()
            .map(|(idx, host, port)| thread::spawn(move || (idx, tcp_ping(&host, port))))
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect::<Vec<(usize, Option<u32>)>>()
    })
    .await
    .map_err(|e| e.to_string())?;

    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    for p in &mut inner.config.profiles {
        if is_info_node(&p.name, &p.server) {
            p.ping_ms = None;
        }
    }
    for (idx, ms) in results {
        if let Some(p) = inner.config.profiles.get_mut(idx) {
            p.ping_ms = ms;
        }
    }
    inner.config.save();
    inner.status = "Ping test complete.".into();
    Ok(snapshot(&mut inner))
}

#[tauri::command]
async fn connect(index: usize, state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let (local_port, profile_name) = {
        let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
        let profile = inner
            .config
            .profiles
            .get(index)
            .cloned()
            .ok_or("Server not found.")?;
        inner.config.selected_index = Some(index);
        inner.config.save();
        inner.last_error = None;
        inner.error_hint = None;
        inner.real_ping_ms = None;
        reset_traffic(&mut inner, true);

        let mode = inner.config.proxy_mode;
        let port = inner.config.local_port;
        let bypass = inner.config.bypass_iran;
        let rules = inner.config.bypass_rules.clone();

        if let Err(err) = inner.core.start(&profile.uri, mode, port, bypass, &rules) {
            inner.connected_at = None;
            inner.last_error = Some(err.clone());
            inner.error_hint = Some(explain_error(&err));
            inner.status = "Connection failed".into();
            return Ok(snapshot(&mut inner));
        }

        inner.connected_at = Some(Instant::now());
        inner.status = "Verifying tunnel...".into();
        (port, clean_display_name(&profile.name))
    };

    let probe_res = tauri::async_runtime::spawn_blocking(move || {
        if !wait_for_local_port(local_port, 2500) {
            thread::sleep(Duration::from_millis(200));
            return Err(format!(
                "Local proxy port 127.0.0.1:{} did not open.",
                local_port
            ));
        }
        let res = test_proxy_connectivity(local_port);
        if res.is_err() {
            thread::sleep(Duration::from_millis(250));
        }
        res
    })
    .await
    .map_err(|e| e.to_string())?;

    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    let still_running = inner.core.is_running();

    if !still_running {
        let raw_err = inner
            .core
            .get_last_error()
            .or_else(|| {
                inner
                    .core
                    .get_logs()
                    .into_iter()
                    .rev()
                    .find(|l| l.contains("FATAL") || l.contains("ERROR"))
            })
            .unwrap_or_else(|| "sing-box exited immediately after startup.".into());
        inner.connected_at = None;
        inner.real_ping_ms = None;
        inner.last_error = Some(raw_err.clone());
        inner.error_hint = Some(explain_error(&raw_err));
        inner.status = "Connection failed".into();
        return Ok(snapshot(&mut inner));
    }

    match probe_res {
        Ok(ms) => {
            inner.last_error = None;
            inner.error_hint = None;
            inner.core.clear_last_error();
            inner.real_ping_ms = Some(ms);
            if let Some(p) = inner.config.profiles.get_mut(index) {
                p.ping_ms = Some(ms);
            }
            inner.config.save();
            inner.status = format!("Connected: {} ({} ms)", profile_name, ms);
        }
        Err(probe_err) => {
            inner.core.push_log(format!("Probe error: {}", probe_err));
            let core_err = inner.core.get_last_error();
            let raw_err = match core_err {
                Some(ce) => format!("{}\n({})", ce, probe_err),
                None => {
                    let recent: Vec<String> = inner
                        .core
                        .get_logs()
                        .into_iter()
                        .rev()
                        .take(3)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    if recent.is_empty() {
                        format!("Tunnel check failed: {}", probe_err)
                    } else {
                        recent.join("\n")
                    }
                }
            };
            inner.core.stop();
            inner.connected_at = None;
            inner.real_ping_ms = None;
            reset_traffic(&mut inner, false);
            inner.last_error = Some(raw_err.clone());
            inner.error_hint = Some(explain_error(&raw_err));
            inner.status = "Connection failed".into();
        }
    }

    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn disconnect(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.core.stop();
    inner.core.clear_last_error();
    inner.connected_at = None;
    inner.real_ping_ms = None;
    reset_traffic(&mut inner, false);
    inner.last_error = None;
    inner.error_hint = None;
    inner.status = "Disconnected".into();
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn clear_error(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.core.clear_last_error();
    inner.last_error = None;
    inner.error_hint = None;
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn select_server(index: usize, state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    if index < inner.config.profiles.len() {
        inner.config.selected_index = Some(index);
        inner.config.save();
    }
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn delete_server(index: usize, state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    if index < inner.config.profiles.len() {
        inner.config.profiles.remove(index);
        if inner.config.selected_index == Some(index) {
            inner.config.selected_index = first_real_server_index(&inner.config);
        } else if let Some(sel) = inner.config.selected_index {
            if sel > index {
                inner.config.selected_index = Some(sel - 1);
            }
        }
        inner.config.save();
    }
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn clear_servers(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.core.stop();
    inner.connected_at = None;
    inner.real_ping_ms = None;
    reset_traffic(&mut inner, true);
    inner.config.profiles.clear();
    inner.config.selected_index = None;
    inner.config.save();
    inner.status = "Cleared server list.".into();
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn remove_sub(url: String, state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.config.subscriptions.retain(|u| u != &url);
    inner.config.sub_infos.retain(|s| s.url != url);
    inner
        .config
        .profiles
        .retain(|p| p.sub_url.as_deref() != Some(url.as_str()));
    inner.config.selected_index = first_real_server_index(&inner.config);
    inner.config.save();
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn sort_by_ping(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.config.profiles.sort_by_key(|p| {
        if is_info_node(&p.name, &p.server) {
            (1u8, u32::MAX)
        } else {
            (0u8, p.ping_ms.unwrap_or(u32::MAX))
        }
    });
    inner.config.selected_index = first_real_server_index(&inner.config);
    inner.config.save();
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn set_theme(theme: ThemeMode, state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.config.theme = theme;
    inner.config.save();
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn set_proxy_mode(
    mode: ProxyMode,
    state: State<'_, SharedState>,
) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.config.proxy_mode = mode;
    inner.config.save();
    restart_if_running(&mut inner)?;
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn set_bypass_iran(
    bypass: bool,
    state: State<'_, SharedState>,
) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.config.bypass_iran = bypass;
    inner.config.save();
    restart_if_running(&mut inner)?;
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn add_bypass_rule(
    rule: String,
    state: State<'_, SharedState>,
) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    let mut added = 0usize;
    for part in rule.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
        if let Some(clean) = normalize_bypass_entry(part) {
            if !inner.config.bypass_rules.iter().any(|r| r == &clean) {
                inner.config.bypass_rules.push(clean);
                added += 1;
            }
        }
    }
    if added == 0 {
        return Err("Enter a valid domain, IP, or CIDR (e.g. example.com or 1.2.3.4).".into());
    }
    inner.config.save();
    restart_if_running(&mut inner)?;
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn remove_bypass_rule(
    rule: String,
    state: State<'_, SharedState>,
) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.config.bypass_rules.retain(|r| r != &rule);
    inner.config.save();
    restart_if_running(&mut inner)?;
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn clear_logs(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.core.clear_logs();
    Ok(snapshot(&mut inner))
}

fn main() {
    #[cfg(target_os = "windows")]
    {
        if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGS").is_none() {
            let args = "--js-flags=--max-old-space-size=48 --renderer-process-limit=1 --disable-webgl --disable-3d-apis --disable-gpu-shader-disk-cache --disable-background-networking --disable-sync --disable-extensions --disable-default-apps --disable-component-update --no-first-run --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,OptimizationHints";
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGS", args);
        }
    }

    let mut config = AppConfig::load();
    for p in &mut config.profiles {
        parser::enrich_profile(p);
    }

    let shared = Arc::new(Mutex::new(InnerState {
        config,
        core: CoreManager::new(),
        status: "Ready".into(),
        connected_at: None,
        last_error: None,
        error_hint: None,
        real_ping_ms: None,
        networks: Networks::new_with_refreshed_list(),
        last_traffic_at: None,
        last_tun_seen: false,
        down_bps: 0,
        up_bps: 0,
        session_down: 0,
        session_up: 0,
    }));

    let quitting = Arc::new(AtomicBool::new(false));
    let shared_for_menu = Arc::clone(&shared);
    let quitting_for_menu = Arc::clone(&quitting);
    let shared_for_exit = Arc::clone(&shared);
    let quitting_for_run = Arc::clone(&quitting);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_or_focus_main_window(app);
        }))
        .manage(SharedState(shared))
        .setup(move |app| {
            let open_i = MenuItem::with_id(app, "open", "Open Carbon", true, None::<&str>)?;
            let disc_i = MenuItem::with_id(app, "disconnect", "Disconnect", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Carbon", true, None::<&str>)?;
            let menu = MenuBuilder::new(app)
                .item(&open_i)
                .item(&disc_i)
                .separator()
                .item(&quit_i)
                .build()?;
            let tray_icon = app.default_window_icon().map(|i| {
                tauri::image::Image::new_owned(i.rgba().to_vec(), i.width(), i.height())
            });

            let mut tray = TrayIconBuilder::with_id("carbon-tray")
                .tooltip("Carbon")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "open" => open_or_focus_main_window(app),
                    "disconnect" => {
                        if let Ok(mut inner) = shared_for_menu.lock() {
                            inner.core.stop();
                            inner.core.clear_last_error();
                            inner.connected_at = None;
                            inner.real_ping_ms = None;
                            reset_traffic(&mut inner, false);
                            inner.status = "Disconnected".into();
                        }
                    }
                    "quit" => {
                        quitting_for_menu.store(true, Ordering::SeqCst);
                        if let Ok(mut inner) = shared_for_menu.lock() {
                            inner.core.stop();
                        }
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_or_focus_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = tray_icon {
                tray = tray.icon(icon);
            }
            tray.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_traffic,
            import_link,
            update_subs,
            ping_all,
            connect,
            disconnect,
            clear_error,
            select_server,
            delete_server,
            clear_servers,
            remove_sub,
            sort_by_ping,
            set_theme,
            set_proxy_mode,
            set_bypass_iran,
            add_bypass_rule,
            remove_bypass_rule,
            clear_logs,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(move |_app_handle, event| match event {
        RunEvent::ExitRequested { api, .. } => {
            if !quitting_for_run.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
        RunEvent::Exit => {
            if let Ok(mut inner) = shared_for_exit.lock() {
                inner.core.stop();
            }
        }
        _ => {}
    });
}
