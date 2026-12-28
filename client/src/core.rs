use crate::parser::vless_to_outbound;
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

pub struct CoreManager {
    child: Option<Child>,
}

impl CoreManager {
    pub fn new() -> Self {
        Self { child: None }
    }

    pub fn is_running(&mut self) -> bool {
        if let Some(child) = &mut self.child {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    self.child = None;
                    return false;
                }
            }
        }
        false
    }

    pub fn start(&mut self, vless_uri: &str, tun_enabled: bool) -> Result<(), String> {
        self.stop();

        let proxy_outbound = vless_to_outbound(vless_uri)?;

        let mut inbounds = vec![json!({
            "type": "mixed",
            "tag": "mixed-in",
            "listen": "127.0.0.1",
            "listen_port": 10808
        })];

        if tun_enabled {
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

        let full_config = json!({
            "log": { "level": "error" },
            "dns": {
                "servers": [
                    { "tag": "remote", "address": "https://1.1.1.1/dns-query", "detour": "proxy" },
                    { "tag": "local", "address": "223.5.5.5", "detour": "direct" }
                ],
                "rules": [
                    { "outbound": "any", "server": "local" }
                ]
            },
            "inbounds": inbounds,
            "outbounds": [
                proxy_outbound,
                { "type": "direct", "tag": "direct" }
            ],
            "route": {
                "auto_detect_interface": true,
                "rules": [
                    { "action": "sniff" },
                    { "protocol": "dns", "action": "hijack-dns" },
                    { "ip_is_private": true, "outbound": "direct" }
                ],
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
            .arg("run")
            .arg("-c")
            .arg(&config_path);

        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000);

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to start sing-box.exe at {:?}: {}", singbox_path, e))?;

        self.child = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for CoreManager {
    fn drop(&mut self) {
        self.stop();
    }
}
