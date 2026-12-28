#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod country;
mod parser;
mod storage;
mod sysproxy;

use core::CoreManager;
use serde::Serialize;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use storage::{AppConfig, ProxyMode, ThemeMode};
use tauri::{Manager, RunEvent, State};

struct InnerState {
    config: AppConfig,
    core: CoreManager,
    status: String,
    connected_at: Option<Instant>,
}

struct SharedState(Arc<Mutex<InnerState>>);

#[derive(Serialize)]
struct BackendSnapshot {
    config: AppConfig,
    running: bool,
    status: String,
    connected_secs: Option<u64>,
    logs: Vec<String>,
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

fn snapshot(inner: &mut InnerState) -> BackendSnapshot {
    let running = inner.core.is_running();
    if !running && inner.connected_at.is_some() {
        inner.connected_at = None;
        inner.status = "Connection stopped — check Core Logs.".into();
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
        logs: inner.core.get_logs(),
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

#[tauri::command]
fn get_state(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    Ok(snapshot(&mut inner))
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
    if inner.config.selected_index.is_none() && !inner.config.profiles.is_empty() {
        inner.config.selected_index = Some(0);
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
    if !inner.config.profiles.is_empty() {
        inner.config.selected_index = Some(0);
    }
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
    let targets: Vec<(usize, String, u16)> = {
        let inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
        inner
            .config
            .profiles
            .iter()
            .enumerate()
            .map(|(i, p)| (i, p.server.clone(), p.port))
            .collect()
    };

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
    {
        let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
        let profile = inner
            .config
            .profiles
            .get(index)
            .cloned()
            .ok_or("Server not found.")?;
        inner.config.selected_index = Some(index);
        inner.config.save();

        let mode = inner.config.proxy_mode;
        let port = inner.config.local_port;
        let bypass = inner.config.bypass_iran;

        inner.core.start(&profile.uri, mode, port, bypass)?;
        inner.connected_at = Some(Instant::now());
        inner.status = format!("Connected: {}", profile.name);
    }

    // Brief check to catch immediate fatal sing-box exits
    tauri::async_runtime::spawn_blocking(|| thread::sleep(Duration::from_millis(300)))
        .await
        .ok();

    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn disconnect(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.core.stop();
    inner.connected_at = None;
    inner.status = "Disconnected".into();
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
            inner.config.selected_index = None;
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
    inner.config.selected_index = if inner.config.profiles.is_empty() {
        None
    } else {
        Some(0)
    };
    inner.config.save();
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn sort_by_ping(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner
        .config
        .profiles
        .sort_by_key(|p| p.ping_ms.unwrap_or(u32::MAX));
    inner.config.selected_index = if inner.config.profiles.is_empty() {
        None
    } else {
        Some(0)
    };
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
    if inner.core.is_running() {
        if let Some(idx) = inner.config.selected_index {
            if let Some(p) = inner.config.profiles.get(idx).cloned() {
                let port = inner.config.local_port;
                let bypass = inner.config.bypass_iran;
                inner.core.start(&p.uri, mode, port, bypass)?;
            }
        }
    }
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
    if inner.core.is_running() {
        if let Some(idx) = inner.config.selected_index {
            if let Some(p) = inner.config.profiles.get(idx).cloned() {
                let mode = inner.config.proxy_mode;
                let port = inner.config.local_port;
                inner.core.start(&p.uri, mode, port, bypass)?;
            }
        }
    }
    Ok(snapshot(&mut inner))
}

#[tauri::command]
fn clear_logs(state: State<'_, SharedState>) -> Result<BackendSnapshot, String> {
    let mut inner = state.0.lock().map_err(|_| "Lock error".to_string())?;
    inner.core.clear_logs();
    Ok(snapshot(&mut inner))
}

fn main() {
    let mut config = AppConfig::load();
    for p in &mut config.profiles {
        parser::enrich_profile(p);
    }

    let shared = Arc::new(Mutex::new(InnerState {
        config,
        core: CoreManager::new(),
        status: "Ready".into(),
        connected_at: None,
    }));

    let shared_for_exit = Arc::clone(&shared);

    let app = tauri::Builder::default()
        .manage(SharedState(shared))
        .invoke_handler(tauri::generate_handler![
            get_state,
            import_link,
            update_subs,
            ping_all,
            connect,
            disconnect,
            select_server,
            delete_server,
            clear_servers,
            remove_sub,
            sort_by_ping,
            set_theme,
            set_proxy_mode,
            set_bypass_iran,
            clear_logs,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(move |_app_handle, event| {
        if matches!(event, RunEvent::Exit) {
            if let Ok(mut inner) = shared_for_exit.lock() {
                inner.core.stop();
            }
        }
    });
}
