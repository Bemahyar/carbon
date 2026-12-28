use crate::parser::uri_to_outbound;
use crate::storage::ProxyMode;
use crate::sysproxy;
use serde_json::json;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
fn flush_windows_dns() {
    let mut cmd = Command::new("ipconfig");
    cmd.arg("/flushdns")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x08000000);
    let _ = cmd.status();
}

#[cfg(not(target_os = "windows"))]
fn flush_windows_dns() {}

pub struct CoreManager {
    child: Option<Child>,
    logs: Arc<Mutex<Vec<String>>>,
    last_error: Arc<Mutex<Option<String>>>,
}

pub fn normalize_bypass_entry(raw: &str) -> Option<String> {
    let mut s = raw.trim().to_string();
    if s.is_empty() || s.starts_with('#') {
        return None;
    }
    for prefix in ["https://", "http://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    if let Some((before_slash, after_slash)) = s.split_once('/') {
        let is_cidr = before_slash.parse::<IpAddr>().is_ok()
            && after_slash.trim().parse::<u8>().is_ok();
        if !is_cidr {
            s = before_slash.to_string();
        }
    }
    if s.starts_with("*.") {
        s = s[2..].to_string();
    }
    let trimmed = s.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.matches(':').count() == 1 && !trimmed.contains('/') {
        if let Some((host, port)) = trimmed.split_once(':') {
            if port.parse::<u16>().is_ok() && !host.is_empty() {
                return Some(host.to_ascii_lowercase());
            }
        }
    }
    Some(trimmed.to_ascii_lowercase())
}

fn split_bypass_rules(rules: &[String], bypass_iran: bool) -> (Vec<String>, Vec<String>) {
    let mut domains = Vec::new();
    let mut ip_cidrs = Vec::new();

    if bypass_iran {
        domains.push(".ir".to_string());
    }

    for raw in rules {
        let Some(item) = normalize_bypass_entry(raw) else {
            continue;
        };
        if let Some((ip_part, prefix_part)) = item.split_once('/') {
            if let (Ok(addr), Ok(prefix)) = (ip_part.parse::<IpAddr>(), prefix_part.parse::<u8>()) {
                let max_prefix = if addr.is_ipv4() { 32 } else { 128 };
                if prefix <= max_prefix {
                    ip_cidrs.push(format!("{}/{}", addr, prefix));
                    continue;
                }
            }
        }
        if let Ok(addr) = item.parse::<IpAddr>() {
            let cidr = match addr {
                IpAddr::V4(v4) => format!("{}/32", v4),
                IpAddr::V6(v6) => format!("{}/128", v6),
            };
            ip_cidrs.push(cidr);
        } else {
            let dom = item.trim_start_matches('.').to_string();
            if !dom.is_empty() && !domains.contains(&dom) {
                domains.push(dom);
            }
        }
    }

    (domains, ip_cidrs)
}

fn detect_singbox_version(singbox_path: &Path) -> (String, bool) {
    let mut cmd = Command::new(singbox_path);
    cmd.arg("version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let Ok(out) = cmd.output() else {
        return ("unknown".into(), false);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let first_line = text.lines().next().unwrap_or("").trim().to_string();

    // Parse "sing-box version 1.12.x"
    let mut is_v12_plus = false;
    for token in first_line.split_whitespace() {
        let clean = token.trim_start_matches('v');
        let parts: Vec<&str> = clean.split('.').collect();
        if parts.len() >= 2 {
            if let (Ok(maj), Ok(min)) = (
                parts[0].parse::<u32>(),
                parts[1]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u32>(),
            ) {
                is_v12_plus = maj > 1 || (maj == 1 && min >= 12);
                break;
            }
        }
    }

    (
        if first_line.is_empty() {
            "unknown".into()
        } else {
            first_line
        },
        is_v12_plus,
    )
}

pub fn wait_for_local_port(local_port: u16, max_wait_ms: u64) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], local_port));
    let deadline = Instant::now() + Duration::from_millis(max_wait_ms);
    while Instant::now() < deadline {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(80));
    }
    false
}

pub fn test_proxy_connectivity(local_port: u16) -> Result<u32, String> {
    let proxy = ureq::Proxy::new(format!("http://127.0.0.1:{}", local_port))
        .map_err(|e| format!("Local proxy init error: {}", e))?;
    let agent = ureq::AgentBuilder::new()
        .proxy(proxy)
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(5))
        .timeout(Duration::from_secs(6))
        .build();

    let urls = [
        "http://cp.cloudflare.com/generate_204",
        "http://www.gstatic.com/generate_204",
        "https://cp.cloudflare.com/generate_204",
    ];
    let mut last_err = String::new();
    for url in urls {
        let start = Instant::now();
        match agent.get(url).call() {
            Ok(_) => return Ok(start.elapsed().as_millis() as u32),
            Err(ureq::Error::Status(code, _)) if (200..400).contains(&code) => {
                return Ok(start.elapsed().as_millis() as u32);
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }
    Err(last_err)
}

pub fn explain_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("reality verification failed") {
        "احراز هویت Reality ناموفق بود: ساعت ویندوز را Sync کنید، یا سرور/کلید pbk این نود نامعتبر یا مسدود است.".into()
    } else if lower.contains("xhttp") || lower.contains("splithttp") {
        "این سرور از پروتکل xhttp/splithttp استفاده می‌کند که توسط هسته فعلی پشتیبانی نمی‌شود. سرور دیگری انتخاب کنید.".into()
    } else if lower.contains("wintun") || lower.contains("access is denied") || lower.contains("tun") {
        "ساخت کارت شبکه TUN با خطای دسترسی یا آنتی‌ویروس مواجه شد. حالت Routing را روی System بگذارید یا برنامه را Run as administrator کنید.".into()
    } else if lower.contains("timeout") || lower.contains("timed out") {
        "سرور پاسخ نداد (Timeout): احتمالاً IP یا پورت سرور روی اینترنت فعلی فیلتر یا خاموش است. سرور دیگری تست کنید.".into()
    } else if lower.contains("connection refused") || lower.contains("reset by peer") || lower.contains("eof") {
        "اتصال توسط سرور یا شبکه بسته شد (EOF / Refused). احتمال اختلال در مسیر سرور یا فیلتر بودن پورت وجود دارد.".into()
    } else if lower.contains("no such host") || lower.contains("dns") {
        "دامنه سرور پیدا نشد (خطای DNS). اتصال اینترنت سیستم یا DNS ویندوز را بررسی کنید.".into()
    } else if lower.contains("tls") || lower.contains("certificate") || lower.contains("handshake") {
        "خطای TLS Handshake: گواهی، SNI یا پورت این سرور با تنظیمات لینک همخوانی ندارد.".into()
    } else if lower.contains("sing-box.exe") {
        "فایل sing-box.exe اجرا نشد. ممکن است Windows Defender آن را قرنطینه کرده باشد.".into()
    } else {
        "اتصال از طریق این سرور برقرار نشد. جزئیات دقیق خطا در کادر زیر نمایش داده شده است.".into()
    }
}

impl CoreManager {
    pub fn new() -> Self {
        Self {
            child: None,
            logs: Arc::new(Mutex::new(Vec::new())),
            last_error: Arc::new(Mutex::new(None)),
        }
    }

    pub fn get_logs(&self) -> Vec<String> {
        self.logs.lock().map(|l| l.clone()).unwrap_or_default()
    }

    pub fn get_last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|e| e.clone())
    }

    pub fn clear_last_error(&self) {
        if let Ok(mut e) = self.last_error.lock() {
            *e = None;
        }
    }

    pub fn clear_logs(&self) {
        if let Ok(mut l) = self.logs.lock() {
            l.clear();
        }
    }

    pub fn push_log(&self, line: String) {
        if let Ok(mut l) = self.logs.lock() {
            l.push(line);
            if l.len() > 120 {
                let excess = l.len() - 120;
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
        bypass_rules: &[String],
    ) -> Result<(), String> {
        self.stop();
        self.clear_logs();
        self.clear_last_error();

        let proxy_outbound = uri_to_outbound(uri)?;
        let (direct_domains, direct_ips) = split_bypass_rules(bypass_rules, bypass_iran);

        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));

        let singbox_path = exe_dir.join("sing-box.exe");
        let (ver_str, is_v12_plus) = detect_singbox_version(&singbox_path);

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
                "stack": "mixed"
            }));
        }

        let mut route_rules = vec![
            json!({ "action": "sniff" }),
            json!({ "protocol": "dns", "action": "hijack-dns" }),
            json!({ "ip_cidr": ["10.10.34.34/31", "10.10.34.36/32"], "action": "reject" }),
            json!({ "ip_is_private": true, "outbound": "direct" }),
        ];

        if !direct_domains.is_empty() {
            route_rules.push(json!({
                "domain_suffix": direct_domains.clone(),
                "outbound": "direct"
            }));
        }
        if !direct_ips.is_empty() {
            route_rules.push(json!({
                "ip_cidr": direct_ips,
                "outbound": "direct"
            }));
        }

        let (dns_cfg, route_cfg) = if is_v12_plus {
            let mut dns_rules = Vec::new();
            if !direct_domains.is_empty() {
                dns_rules.push(json!({
                    "domain_suffix": direct_domains,
                    "server": "local"
                }));
            }
            (
                json!({
                    "servers": [
                        {
                            "type": "https",
                            "tag": "remote",
                            "server": "1.1.1.1",
                            "server_port": 443,
                            "path": "/dns-query",
                            "detour": "proxy"
                        },
                        {
                            "type": "local",
                            "tag": "local"
                        }
                    ],
                    "rules": dns_rules,
                    "final": "remote",
                    "strategy": "prefer_ipv4"
                }),
                json!({
                    "auto_detect_interface": true,
                    "default_domain_resolver": "local",
                    "rules": route_rules,
                    "final": "proxy"
                }),
            )
        } else {
            let mut dns_rules = vec![json!({ "outbound": "any", "server": "local" })];
            if !direct_domains.is_empty() {
                dns_rules.push(json!({
                    "domain_suffix": direct_domains,
                    "server": "local"
                }));
            }
            (
                json!({
                    "servers": [
                        { "tag": "remote", "address": "https://1.1.1.1/dns-query", "detour": "proxy" },
                        { "tag": "local", "address": "local", "detour": "direct" }
                    ],
                    "rules": dns_rules,
                    "final": "remote",
                    "strategy": "prefer_ipv4"
                }),
                json!({
                    "auto_detect_interface": true,
                    "rules": route_rules,
                    "final": "proxy"
                }),
            )
        };

        let full_config = json!({
            "log": {
                "level": "info",
                "timestamp": false
            },
            "dns": dns_cfg,
            "inbounds": inbounds,
            "outbounds": [
                proxy_outbound,
                { "type": "direct", "tag": "direct" }
            ],
            "route": route_cfg
        });

        let config_path = std::env::temp_dir().join("rust_proxy_runtime.json");
        fs::write(&config_path, serde_json::to_string_pretty(&full_config).unwrap())
            .map_err(|e| format!("Failed writing runtime config: {}", e))?;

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
            spawn_reader(stdout, Arc::clone(&self.logs), Arc::clone(&self.last_error));
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_reader(stderr, Arc::clone(&self.logs), Arc::clone(&self.last_error));
        }

        if mode == ProxyMode::Tun {
            flush_windows_dns();
        }

        if mode == ProxyMode::SystemProxy {
            if let Err(e) = sysproxy::set_system_proxy(local_port) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        }

        self.push_log(format!(
            "Core started: {} (schema: {}, mode: {:?}, port: {}, custom bypass: {})",
            ver_str,
            if is_v12_plus { "v1.12+" } else { "v1.11" },
            mode,
            local_port,
            bypass_rules.len()
        ));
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

fn spawn_reader<R: Read + Send + 'static>(
    reader: R,
    logs: Arc<Mutex<Vec<String>>>,
    last_error: Arc<Mutex<Option<String>>>,
) {
    thread::spawn(move || {
        let buf = BufReader::new(reader);
        for line in buf.lines().flatten() {
            let clean = strip_ansi(&line);
            if clean.contains("FATAL") || clean.contains("ERROR") || clean.contains("fatal") {
                if let Ok(mut err) = last_error.lock() {
                    *err = Some(clean.clone());
                }
            }
            if let Ok(mut l) = logs.lock() {
                l.push(clean);
                if l.len() > 120 {
                    let excess = l.len() - 120;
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
