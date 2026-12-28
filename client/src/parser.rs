use crate::storage::Profile;
use base64::{engine::general_purpose, Engine as _};
use serde_json::{json, Value};
use std::collections::HashMap;
use url::Url;

pub fn import_input(input: &str) -> Result<(Vec<Profile>, Option<String>), String> {
    let trimmed = input.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let body = ureq::get(trimmed)
            .call()
            .map_err(|e| format!("Subscription fetch error: {}", e))?
            .into_string()
            .map_err(|e| format!("Read error: {}", e))?;

        let decoded_bytes = general_purpose::STANDARD
            .decode(body.trim())
            .or_else(|_| general_purpose::STANDARD_NO_PAD.decode(body.trim()))
            .ok();

        let decoded = decoded_bytes
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or(body);

        let profiles = extract_profiles(&decoded);
        if profiles.is_empty() {
            return Err("No valid VLESS configs found in subscription.".into());
        }
        Ok((profiles, Some(trimmed.to_string())))
    } else {
        let profiles = extract_profiles(trimmed);
        if profiles.is_empty() {
            return Err("Invalid config link (currently supports vless://).".into());
        }
        Ok((profiles, None))
    }
}

fn extract_profiles(text: &str) -> Vec<Profile> {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| l.starts_with("vless://"))
        .filter_map(|uri| {
            let parsed = Url::parse(uri).ok()?;
            let name = parsed
                .fragment()
                .map(percent_decode)
                .unwrap_or_else(|| parsed.host_str().unwrap_or("VLESS Node").to_string());
            Some(Profile {
                name,
                uri: uri.to_string(),
            })
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn vless_to_outbound(uri: &str) -> Result<Value, String> {
    let url = Url::parse(uri).map_err(|_| "Invalid VLESS URI".to_string())?;
    let uuid = url.username();
    let server = url.host_str().ok_or("Missing server host")?;
    let port = url.port().unwrap_or(443);

    let params: HashMap<String, String> = url.query_pairs().into_owned().collect();
    let security = params.get("security").map(|s| s.as_str()).unwrap_or("none");
    let net_type = params.get("type").map(|s| s.as_str()).unwrap_or("tcp");

    let mut outbound = json!({
        "type": "vless",
        "tag": "proxy",
        "server": server,
        "server_port": port,
        "uuid": uuid,
    });

    if let Some(flow) = params.get("flow") {
        if !flow.is_empty() {
            outbound["flow"] = json!(flow);
        }
    }

    if security == "tls" || security == "reality" {
        let mut tls = json!({
            "enabled": true,
            "server_name": params.get("sni").cloned().unwrap_or_else(|| server.to_string()),
            "utls": {
                "enabled": true,
                "fingerprint": params.get("fp").cloned().unwrap_or_else(|| "chrome".to_string())
            }
        });

        if security == "reality" {
            tls["reality"] = json!({
                "enabled": true,
                "public_key": params.get("pbk").cloned().unwrap_or_default(),
                "short_id": params.get("sid").cloned().unwrap_or_default()
            });
        }
        outbound["tls"] = tls;
    }

    if net_type == "ws" {
        let mut ws = json!({
            "type": "ws",
            "path": params.get("path").cloned().unwrap_or_else(|| "/".to_string())
        });
        if let Some(host) = params.get("host") {
            ws["headers"] = json!({ "Host": host });
        }
        outbound["transport"] = ws;
    } else if net_type == "grpc" {
        outbound["transport"] = json!({
            "type": "grpc",
            "service_name": params.get("serviceName").cloned().unwrap_or_default()
        });
    }

    Ok(outbound)
}
