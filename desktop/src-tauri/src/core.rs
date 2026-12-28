use crate::parser::uri_to_outbound;
use crate::storage::ProxyMode;
use crate::sysproxy;
use serde_json::json;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

pub struct CoreManager {
    child: Option<Child>,
    logs: Arc<Mutex<Vec<String>>>,
}

impl CoreManager {
    pub fn new() -> Self {
        Self {
            child: None,
            logs: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn get_logs(&self) -> Vec<String> {
        self.logs.lock().map(|l| l.clone()).unwrap_or_default()
    }

    pub fn clear_logs(&self) {
        if let Ok(mut l) = self.logs.lock() {
            l.clear();
        }
    }

    fn push_log(&self, line: String) {
        if let Ok(mut l) = self.logs.lock() {
            l.push(line);
            if l.len() > 80 {
                let excess = l.len() - 80;
                l.drain(0..excess);
            }
        }
    }

    pub fn is_running(&mut self) -> bool {
        if let Some(child) = &mut self.child {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    self.child = None;
                    sysproxy::clear_system_proxy();
                    return false;
                }
            }
        }
        false
    }

    pub fn start(
        &mut self,
        uri: &str,
        mode: ProxyMode,
        local_port: u16,
        bypass_iran: bool,
    ) -> Result<(), String> {
        self.stop();
        self.clear_logs();

        let proxy_outbound = uri_to_outbound(uri)?;

        let mut inbounds = vec![json!({
            "type": "mixed",
            "tag": "mixed-in",
            "listen": "127.0.0.1",
            "listen_port": local_port
        })];

        if mode == ProxyMode::Tun {
            inbounds.push(json!({
                "type": "tun",
                "tag": "tun-in",
                "interface_name": "RustProxyTun",
                "address": ["172.19.0.1/30"],
                "auto_route": true,
                "strict_route": true,
                "stack": "system"
            }));
        }

        let mut route_rules = vec![
            json!({ "action": "sniff" }),
            json!({ "protocol": "dns", "action": "hijack-dns" }),
            json!({ "ip_is_private": true, "outbound": "direct" }),
        ];

        if bypass_iran {
            route_rules.push(json!({
                "domain_suffix": [".ir"],
                "outbound": "direct"
            }));
        }

        let full_config = json!({
            "log": {
                "level": "info",
                "timestamp": false
            },
            "dns": {
                "servers": [
                    { "tag": "remote", "address": "https://1.1.1.1/dns-query", "detour": "proxy" },
                    { "tag": "local", "address": "local", "detour": "direct" }
                ],
                "rules": [
                    { "outbound": "any", "server": "local" }
                ],
                "final": "remote",
                "strategy": "prefer_ipv4"
            },
            "inbounds": inbounds,
            "outbounds": [
                proxy_outbound,
                { "type": "direct", "tag": "direct" }
            ],
            "route": {
                "auto_detect_interface": true,
                "rules": route_rules,
                "final": "proxy"
            }
        });

        let config_path = std::env::temp_dir().join("rust_proxy_runtime.json");
        fs::write(&config_path, serde_json::to_string_pretty(&full_config).unwrap())
            .map_err(|e| format!("Failed writing runtime config: {}", e))?;

        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));

        let singbox_path = exe_dir.join("sing-box.exe");

        let mut cmd = Command::new(&singbox_path);
        cmd.current_dir(&exe_dir)
            .env("GOGC", "30")
            .env("GOMEMLIMIT", "32MiB")
            .arg("run")
            .arg("-c")
            .arg(&config_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to start sing-box.exe: {}", e))?;

        if let Some(stdout) = child.stdout.take() {
            spawn_reader(stdout, Arc::clone(&self.logs));
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_reader(stderr, Arc::clone(&self.logs));
        }

        if mode == ProxyMode::SystemProxy {
            if let Err(e) = sysproxy::set_system_proxy(local_port) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        }

        self.push_log(format!("Core started ({:?}, port {})", mode, local_port));
        self.child = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        sysproxy::clear_system_proxy();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
            self.push_log("Core stopped.".into());
        }
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for nc in chars.by_ref() {
                    if nc.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn spawn_reader<R: Read + Send + 'static>(reader: R, logs: Arc<Mutex<Vec<String>>>) {
    thread::spawn(move || {
        let buf = BufReader::new(reader);
        for line in buf.lines().flatten() {
            let clean = strip_ansi(&line);
            if let Ok(mut l) = logs.lock() {
                l.push(clean);
                if l.len() > 80 {
                    let excess = l.len() - 80;
                    l.drain(0..excess);
                }
            }
        }
    });
}

impl Drop for CoreManager {
    fn drop(&mut self) {
        self.stop();
    }
}
