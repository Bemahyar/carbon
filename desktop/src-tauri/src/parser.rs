use crate::country::detect_country;
use crate::storage::{Profile, SubInfo};
use base64::{engine::general_purpose, Engine as _};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;
use url::Url;

pub fn decode_b64(input: &str) -> Option<Vec<u8>> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    general_purpose::STANDARD
        .decode(&cleaned)
        .or_else(|_| general_purpose::STANDARD_NO_PAD.decode(&cleaned))
        .or_else(|_| general_purpose::URL_SAFE.decode(&cleaned))
        .or_else(|_| general_purpose::URL_SAFE_NO_PAD.decode(&cleaned))
        .ok()
}

pub fn decode_b64_string(input: &str) -> Option<String> {
    decode_b64(input).and_then(|b| String::from_utf8(b).ok())
}

pub fn enrich_profile(p: &mut Profile) {
    if p.country.is_empty() || p.security.is_empty() || p.protocol.is_empty() {
        if let Some(parsed) = parse_single_profile(&p.uri, p.sub_url.as_deref()) {
            if p.protocol.is_empty() {
                p.protocol = parsed.protocol;
            }
            if p.server.is_empty() {
                p.server = parsed.server;
            }
            if p.port == 0 {
                p.port = parsed.port;
            }
            if p.country.is_empty() {
                p.country = parsed.country;
            }
            if p.security.is_empty() {
                p.security = parsed.security;
            }
            if p.transport.is_empty() {
                p.transport = parsed.transport;
            }
            if p.sni.is_empty() {
                p.sni = parsed.sni;
            }
        } else if p.country.is_empty() {
            p.country = detect_country(&p.name);
        }
    }
}

pub fn import_input(input: &str) -> Result<(Vec<Profile>, Option<SubInfo>), String> {
    let trimmed = input.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let resp = ureq::get(trimmed)
            .set("User-Agent", "v2rayN/6.45")
            .set("Accept", "*/*")
            .timeout(Duration::from_secs(15))
            .call()
            .map_err(|e| format!("Subscription fetch failed: {}", e))?;

        let userinfo_hdr = resp.header("subscription-userinfo").map(|s| s.to_string());
        let title_hdr = resp.header("profile-title").map(|s| s.to_string());

        let body = resp
            .into_string()
            .map_err(|e| format!("Failed reading subscription body: {}", e))?;

        let mut profiles = extract_profiles(&body, Some(trimmed));
        if profiles.is_empty() {
            if let Some(decoded) = decode_b64_string(&body) {
                profiles = extract_profiles(&decoded, Some(trimmed));
            }
        }

        if profiles.is_empty() {
            return Err("No valid configs (vless/vmess/trojan/ss) found in subscription.".into());
        }

        let mut info = SubInfo {
            url: trimmed.to_string(),
            title: parse_sub_title(title_hdr.as_deref(), trimmed),
            ..Default::default()
        };
        if let Some(hdr) = userinfo_hdr {
            parse_userinfo_header(&hdr, &mut info);
        }

        Ok((profiles, Some(info)))
    } else {
        let mut profiles = extract_profiles(trimmed, None);
        if profiles.is_empty() {
            if let Some(decoded) = decode_b64_string(trimmed) {
                profiles = extract_profiles(&decoded, None);
            }
        }
        if profiles.is_empty() {
            return Err("Invalid link. Supported: vless://, vmess://, trojan://, ss://, or Sub URL.".into());
        }
        Ok((profiles, None))
    }
}

fn parse_sub_title(hdr: Option<&str>, url: &str) -> String {
    if let Some(raw) = hdr {
        if let Some(b64) = raw.strip_prefix("base64:") {
            if let Some(decoded) = decode_b64_string(b64) {
                if !decoded.trim().is_empty() {
                    return decoded.trim().to_string();
                }
            }
        } else if !raw.trim().is_empty() {
            return raw.trim().to_string();
        }
    }
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "Subscription".into())
}

fn parse_userinfo_header(hdr: &str, info: &mut SubInfo) {
    for part in hdr.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let val = v.trim().parse::<u64>().unwrap_or(0);
            match k.trim().to_lowercase().as_str() {
                "upload" => info.upload = val,
                "download" => info.download = val,
                "total" => info.total = val,
                "expire" => info.expire = val,
                _ => {}
            }
        }
    }
}

fn extract_profiles(text: &str, sub_url: Option<&str>) -> Vec<Profile> {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .filter_map(|uri| parse_single_profile(uri, sub_url))
        .collect()
}

fn query_params_lower(url: &Url) -> HashMap<String, String> {
    url.query_pairs()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.into_owned()))
        .collect()
}

pub fn parse_single_profile(uri: &str, sub_url: Option<&str>) -> Option<Profile> {
    let sub = sub_url.map(|s| s.to_string());
    if uri.starts_with("vless://") {
        let parsed = Url::parse(uri).ok()?;
        let server = parsed.host_str()?.trim_matches(&['[', ']'][..]).to_string();
        let port = parsed.port().unwrap_or(443);
        let params = query_params_lower(&parsed);
        let name = parsed
            .fragment()
            .map(percent_decode)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}:{}", server, port));
        let security = params
            .get("security")
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_else(|| "NONE".into());
        let transport = params
            .get("type")
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_else(|| "TCP".into());
        let sni = params
            .get("sni")
            .or_else(|| params.get("host"))
            .cloned()
            .unwrap_or_default();
        let country = detect_country(&name);

        Some(Profile {
            name,
            uri: uri.to_string(),
            protocol: "VLESS".into(),
            server,
            port,
            ping_ms: None,
            sub_url: sub,
            country,
            security,
            transport,
            sni,
        })
    } else if uri.starts_with("trojan://") {
        let parsed = Url::parse(uri).ok()?;
        let server = parsed.host_str()?.trim_matches(&['[', ']'][..]).to_string();
        let port = parsed.port().unwrap_or(443);
        let params = query_params_lower(&parsed);
        let name = parsed
            .fragment()
            .map(percent_decode)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}:{}", server, port));
        let security = params
            .get("security")
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_else(|| "TLS".into());
        let transport = params
            .get("type")
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_else(|| "TCP".into());
        let sni = params
            .get("sni")
            .or_else(|| params.get("host"))
            .cloned()
            .unwrap_or_default();
        let country = detect_country(&name);

        Some(Profile {
            name,
            uri: uri.to_string(),
            protocol: "TROJAN".into(),
            server,
            port,
            ping_ms: None,
            sub_url: sub,
            country,
            security,
            transport,
            sni,
        })
    } else if let Some(rest) = uri.strip_prefix("vmess://") {
        let json_str = decode_b64_string(rest)?;
        let v: Value = serde_json::from_str(&json_str).ok()?;
        let server = json_str_val(&v, "add")?;
        let port = json_u16_val(&v, "port").unwrap_or(443);
        let name = json_str_val(&v, "ps")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("{}:{}", server, port));
        let tls_flag = json_str_val(&v, "tls").unwrap_or_default();
        let security = if tls_flag.eq_ignore_ascii_case("tls") {
            "TLS".into()
        } else {
            "AUTO".into()
        };
        let transport = json_str_val(&v, "net")
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_else(|| "TCP".into());
        let sni = json_str_val(&v, "sni")
            .filter(|s| !s.is_empty())
            .or_else(|| json_str_val(&v, "host"))
            .unwrap_or_default();
        let country = detect_country(&name);

        Some(Profile {
            name,
            uri: uri.to_string(),
            protocol: "VMESS".into(),
            server,
            port,
            ping_ms: None,
            sub_url: sub,
            country,
            security,
            transport,
            sni,
        })
    } else if uri.starts_with("ss://") {
        let (name, server, port, method, _) = parse_ss_parts(uri).ok()?;
        let country = detect_country(&name);
        Some(Profile {
            name,
            uri: uri.to_string(),
            protocol: "SS".into(),
            server,
            port,
            ping_ms: None,
            sub_url: sub,
            country,
            security: method.to_ascii_uppercase(),
            transport: "TCP".into(),
            sni: String::new(),
        })
    } else {
        None
    }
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
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn json_str_val(v: &Value, key: &str) -> Option<String> {
    match v.get(key)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn json_u16_val(v: &Value, key: &str) -> Option<u16> {
    match v.get(key)? {
        Value::Number(n) => n.as_u64().map(|x| x as u16),
        Value::String(s) => s.trim().parse::<u16>().ok(),
        _ => None,
    }
}

fn json_u64_val(v: &Value, key: &str) -> Option<u64> {
    match v.get(key)? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

pub fn uri_to_outbound(uri: &str) -> Result<Value, String> {
    let trimmed = uri.trim();
    if trimmed.starts_with("vless://") {
        vless_to_outbound(trimmed)
    } else if trimmed.starts_with("vmess://") {
        vmess_to_outbound(trimmed)
    } else if trimmed.starts_with("trojan://") {
        trojan_to_outbound(trimmed)
    } else if trimmed.starts_with("ss://") {
        ss_to_outbound(trimmed)
    } else {
        Err("Unsupported protocol.".into())
    }
}

fn apply_transport(outbound: &mut Value, net_type: &str, params: &HashMap<String, String>) -> Result<(), String> {
    let lower = net_type.to_ascii_lowercase();
    if lower == "xhttp" || lower == "splithttp" {
        return Err("Transport 'xhttp/splithttp' is not supported by sing-box v1.11. Select another node.".into());
    }
    if (lower == "tcp" || lower == "raw")
        && params
            .get("headertype")
            .map(|h| h.eq_ignore_ascii_case("http"))
            .unwrap_or(false)
    {
        let mut http = json!({
            "type": "http",
            "path": params.get("path").cloned().unwrap_or_else(|| "/".to_string())
        });
        if let Some(host) = params.get("host").filter(|h| !h.is_empty()) {
            let hosts: Vec<String> = host.split(',').map(|s| s.trim().to_string()).collect();
            http["host"] = json!(hosts);
        }
        outbound["transport"] = http;
        return Ok(());
    }
    match lower.as_str() {
        "ws" => {
            let mut ws = json!({
                "type": "ws",
                "path": params.get("path").cloned().unwrap_or_else(|| "/".to_string())
            });
            if let Some(host) = params.get("host").filter(|h| !h.is_empty()) {
                ws["headers"] = json!({ "Host": host.trim() });
            }
            outbound["transport"] = ws;
        }
        "grpc" => {
            outbound["transport"] = json!({
                "type": "grpc",
                "service_name": params.get("servicename").cloned().unwrap_or_default()
            });
        }
        "httpupgrade" => {
            let mut hu = json!({
                "type": "httpupgrade",
                "path": params.get("path").cloned().unwrap_or_else(|| "/".to_string())
            });
            if let Some(host) = params.get("host").filter(|h| !h.is_empty()) {
                hu["host"] = json!(host.trim());
            }
            outbound["transport"] = hu;
        }
        "http" | "h2" => {
            let mut http = json!({
                "type": "http",
                "path": params.get("path").cloned().unwrap_or_else(|| "/".to_string())
            });
            if let Some(host) = params.get("host").filter(|h| !h.is_empty()) {
                let hosts: Vec<String> = host.split(',').map(|s| s.trim().to_string()).collect();
                http["host"] = json!(hosts);
            }
            outbound["transport"] = http;
        }
        _ => {}
    }
    Ok(())
}

fn normalize_reality_pbk(raw: &str) -> String {
    // sing-box requires RawURLEncoding (base64url without '=').
    // query_pairs() turns '+' into ' ', so restore it first then convert to URL-safe.
    raw.trim()
        .replace(' ', "+")
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_string()
}

fn build_tls_from_params(
    server: &str,
    security: &str,
    params: &HashMap<String, String>,
) -> Option<Value> {
    let sec = security.to_ascii_lowercase();
    if sec != "tls" && sec != "reality" {
        return None;
    }

    let sni = params
        .get("sni")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| params.get("host").map(|s| s.trim()).filter(|s| !s.is_empty()))
        .unwrap_or(server)
        .to_string();

    let fp = params
        .get("fp")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        .unwrap_or("chrome")
        .to_string();

    let mut tls = json!({
        "enabled": true,
        "server_name": sni,
        "utls": {
            "enabled": true,
            "fingerprint": fp
        }
    });

    if sec == "reality" {
        let pbk = params
            .get("pbk")
            .map(|s| normalize_reality_pbk(s))
            .unwrap_or_default();
        let sid = params
            .get("sid")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();

        tls["reality"] = json!({
            "enabled": true,
            "public_key": pbk,
            "short_id": sid
        });
    } else {
        if let Some(insec) = params
            .get("allowinsecure")
            .or_else(|| params.get("insecure"))
        {
            if insec == "1" || insec.eq_ignore_ascii_case("true") {
                tls["insecure"] = json!(true);
            }
        }

        if let Some(alpn) = params.get("alpn").filter(|s| !s.trim().is_empty()) {
            let list: Vec<String> = alpn
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !list.is_empty() {
                tls["alpn"] = json!(list);
            }
        }
    }

    Some(tls)
}

fn vless_to_outbound(uri: &str) -> Result<Value, String> {
    let url = Url::parse(uri).map_err(|_| "Invalid VLESS URI".to_string())?;
    let uuid = percent_decode(url.username()).trim().to_string();
    let server = url
        .host_str()
        .ok_or("Missing server host")?
        .trim_matches(&['[', ']'][..]);
    let port = url.port().unwrap_or(443);

    let params = query_params_lower(&url);
    let security = params.get("security").map(|s| s.as_str()).unwrap_or("none");
    let net_type = params.get("type").map(|s| s.as_str()).unwrap_or("tcp");

    let mut outbound = json!({
        "type": "vless",
        "tag": "proxy",
        "server": server,
        "server_port": port,
        "uuid": uuid,
    });

    if net_type.eq_ignore_ascii_case("tcp") || net_type.eq_ignore_ascii_case("raw") {
        if let Some(flow) = params.get("flow").map(|s| s.trim()).filter(|f| !f.is_empty()) {
            let normalized_flow = if flow.eq_ignore_ascii_case("xtls-rprx-vision-udp443") {
                "xtls-rprx-vision"
            } else {
                flow
            };
            outbound["flow"] = json!(normalized_flow);
        }
    }

    if let Some(tls) = build_tls_from_params(server, security, &params) {
        outbound["tls"] = tls;
    }

    apply_transport(&mut outbound, net_type, &params)?;
    Ok(outbound)
}

fn trojan_to_outbound(uri: &str) -> Result<Value, String> {
    let url = Url::parse(uri).map_err(|_| "Invalid Trojan URI".to_string())?;
    let password = percent_decode(url.username());
    let server = url
        .host_str()
        .ok_or("Missing server host")?
        .trim_matches(&['[', ']'][..]);
    let port = url.port().unwrap_or(443);

    let params = query_params_lower(&url);
    let security = params.get("security").map(|s| s.as_str()).unwrap_or("tls");
    let net_type = params.get("type").map(|s| s.as_str()).unwrap_or("tcp");

    let mut outbound = json!({
        "type": "trojan",
        "tag": "proxy",
        "server": server,
        "server_port": port,
        "password": password,
    });

    if let Some(tls) = build_tls_from_params(server, security, &params) {
        outbound["tls"] = tls;
    }

    apply_transport(&mut outbound, net_type, &params)?;
    Ok(outbound)
}

fn vmess_to_outbound(uri: &str) -> Result<Value, String> {
    let rest = uri.strip_prefix("vmess://").ok_or("Invalid VMess URI")?;
    let json_str = decode_b64_string(rest).ok_or("Invalid VMess Base64")?;
    let v: Value = serde_json::from_str(&json_str).map_err(|_| "Invalid VMess JSON")?;

    let server = json_str_val(&v, "add").ok_or("Missing VMess server")?;
    let port = json_u16_val(&v, "port").unwrap_or(443);
    let uuid = json_str_val(&v, "id").ok_or("Missing VMess UUID")?;
    let alter_id = json_u64_val(&v, "aid").unwrap_or(0);
    let security = json_str_val(&v, "scy")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".into());
    let net = json_str_val(&v, "net").unwrap_or_else(|| "tcp".into());
    let header_type = json_str_val(&v, "type").unwrap_or_default();
    let host = json_str_val(&v, "host").unwrap_or_default();
    let path = json_str_val(&v, "path").unwrap_or_default();
    let tls_flag = json_str_val(&v, "tls").unwrap_or_default();
    let sni = json_str_val(&v, "sni").unwrap_or_default();
    let fp = json_str_val(&v, "fp").unwrap_or_default();

    let mut outbound = json!({
        "type": "vmess",
        "tag": "proxy",
        "server": server,
        "server_port": port,
        "uuid": uuid,
        "security": security,
        "alter_id": alter_id
    });

    if tls_flag.eq_ignore_ascii_case("tls") {
        let server_name = if !sni.is_empty() {
            sni
        } else if !host.is_empty() {
            host.clone()
        } else {
            server.clone()
        };
        outbound["tls"] = json!({
            "enabled": true,
            "server_name": server_name,
            "utls": {
                "enabled": true,
                "fingerprint": if fp.is_empty() { "chrome".to_string() } else { fp }
            }
        });
    }

    let mut params = HashMap::new();
    if !host.is_empty() {
        params.insert("host".into(), host);
    }
    if !path.is_empty() {
        params.insert("path".into(), path.clone());
        params.insert("servicename".into(), path);
    }

    if net == "tcp" && header_type == "http" {
        apply_transport(&mut outbound, "http", &params)?;
    } else {
        apply_transport(&mut outbound, &net, &params)?;
    }

    Ok(outbound)
}

fn parse_ss_parts(uri: &str) -> Result<(String, String, u16, String, String), String> {
    let rest = uri.strip_prefix("ss://").ok_or("Invalid SS URI")?;
    let (main_part, frag) = match rest.split_once('#') {
        Some((m, f)) => (m, Some(percent_decode(f))),
        None => (rest, None),
    };
    let main_no_query = main_part.split_once('?').map(|(m, _)| m).unwrap_or(main_part);

    let (creds, host_port) = if let Some((left, right)) = main_no_query.rsplit_once('@') {
        let decoded_creds = if left.contains(':') {
            percent_decode(left)
        } else {
            decode_b64_string(left).unwrap_or_else(|| percent_decode(left))
        };
        (decoded_creds, right.to_string())
    } else {
        let full = decode_b64_string(main_no_query).ok_or("Invalid SS Base64")?;
        let (left, right) = full.rsplit_once('@').ok_or("Invalid SS format")?;
        (left.to_string(), right.to_string())
    };

    let (method, password) = creds
        .split_once(':')
        .ok_or("Invalid SS method:password")?;
    let (host_raw, port_str) = host_port
        .rsplit_once(':')
        .ok_or("Invalid SS host:port")?;
    let server = host_raw.trim_matches(&['[', ']'][..]).to_string();
    let port = port_str.parse::<u16>().map_err(|_| "Invalid SS port")?;
    let name = frag
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("{}:{}", server, port));

    Ok((name, server, port, method.to_string(), password.to_string()))
}

fn ss_to_outbound(uri: &str) -> Result<Value, String> {
    let (_, server, port, method, password) = parse_ss_parts(uri)?;
    Ok(json!({
        "type": "shadowsocks",
        "tag": "proxy",
        "server": server,
        "server_port": port,
        "method": method,
        "password": password
    }))
}
