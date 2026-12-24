use crate::model::{AmneziaParams, Node, Protocol, RealityParams};
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use percent_encoding::percent_decode_str;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::net::IpAddr;
use url::Url;

const SUPPORTED_SCHEMES: &[&str] = &[
    "vless://",
    "vmess://",
    "trojan://",
    "ss://",
    "hysteria2://",
    "hy2://",
    "wireguard://",
    "wg://",
];

fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn decode_base64_flexible(input: &str) -> Option<String> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return None;
    }
    let bytes = STANDARD
        .decode(&cleaned)
        .or_else(|_| STANDARD_NO_PAD.decode(&cleaned))
        .or_else(|_| URL_SAFE.decode(&cleaned))
        .or_else(|_| URL_SAFE_NO_PAD.decode(&cleaned))
        .ok()?;
    String::from_utf8(bytes).ok()
}

fn pct_decode(s: &str) -> String {
    percent_decode_str(s).decode_utf8_lossy().into_owned()
}

fn is_valid_host(host: &str) -> bool {
    let h = host.trim().trim_matches(|c| c == '[' || c == ']');
    if h.is_empty() || h.len() > 253 {
        return false;
    }
    let lower = h.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "localhost" | "0.0.0.0" | "::" | "127.0.0.1" | "::1" | "example.com" | "example.org"
    ) {
        return false;
    }
    if let Ok(ip) = h.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                !v4.is_unspecified() && !v4.is_loopback() && !v4.is_multicast() && !v4.is_broadcast()
            }
            IpAddr::V6(v6) => !v6.is_unspecified() && !v6.is_loopback() && !v6.is_multicast(),
        };
    }
    if !h.contains('.') || h.starts_with('.') || h.ends_with('.') || h.contains("..") {
        return false;
    }
    h.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
}

fn sanitize_host(host: &str) -> String {
    host.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase()
}

pub fn sanitize_sni(raw: &str, fallback: &str) -> String {
    let s = pct_decode(raw).trim().to_string();
    let first = s.split(',').next().unwrap_or("").trim();
    let lower = first.to_ascii_lowercase();
    let invalid = first.is_empty()
        || lower == "off"
        || lower == "none"
        || lower == "null"
        || first.contains('%')
        || first.contains(' ')
        || !first
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_' || b == b':');
    if invalid {
        fallback.trim().to_string()
    } else {
        first.to_string()
    }
}

fn sanitize_name(name: String, protocol: Protocol, host: &str, port: u16) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        format!("{} {}:{}", protocol.display_name(), host, port)
    } else {
        trimmed.chars().take(80).collect()
    }
}

fn canonical_key(node: &Node) -> String {
    let cred_hash = fnv1a_hex(&node.credential);
    let raw = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}",
        node.protocol.as_str(),
        node.host.to_ascii_lowercase(),
        node.port,
        cred_hash,
        node.transport.to_ascii_lowercase(),
        node.security.to_ascii_lowercase(),
        node.sni.to_ascii_lowercase(),
        node.path,
        node.method.to_ascii_lowercase(),
    );
    fnv1a_hex(&raw)
}

fn parse_query_map(url: &Url) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (k, v) in url.query_pairs() {
        map.insert(k.to_ascii_lowercase(), v.into_owned());
    }
    map
}

fn split_alpn(s: &str) -> Vec<String> {
    s.split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

fn parse_bool(s: &str) -> bool {
    matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

fn json_string(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn json_u32(v: &Value, key: &str) -> u32 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
        Some(Value::String(s)) => s.trim().parse::<u32>().unwrap_or(0),
        _ => 0,
    }
}

fn json_u16(v: &Value, key: &str) -> Option<u16> {
    match v.get(key) {
        Some(Value::Number(n)) => u16::try_from(n.as_u64()?).ok(),
        Some(Value::String(s)) => s.trim().parse::<u16>().ok(),
        _ => None,
    }
}

pub fn extract_raw_uris(payload: &str) -> Vec<String> {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();
    let collect_lines = |text: &str, acc: &mut Vec<String>| {
        for line in text.lines() {
            let l = line.trim().trim_matches(|c| c == '"' || c == '\'' || c == ',');
            if l.is_empty() || l.starts_with('#') || l.starts_with("//") {
                continue;
            }
            let lower = l.to_ascii_lowercase();
            if SUPPORTED_SCHEMES.iter().any(|s| lower.starts_with(s)) {
                acc.push(l.to_string());
                continue;
            }
            // Handle lines containing embedded URIs (e.g., markdown or HTML list exports)
            for token in l.split_whitespace() {
                let t = token.trim_matches(|c| {
                    matches!(c, '"' | '\'' | ',' | ';' | '(' | ')' | '<' | '>' | '[' | ']')
                });
                let tl = t.to_ascii_lowercase();
                if SUPPORTED_SCHEMES.iter().any(|s| tl.starts_with(s)) {
                    acc.push(t.to_string());
                }
            }
        }
    };

    collect_lines(trimmed, &mut out);

    // If no direct URIs found, attempt base64 decoding (common subscription format)
    if out.is_empty() {
        if let Some(decoded) = decode_base64_flexible(trimmed) {
            collect_lines(&decoded, &mut out);
        }
    } else if out.len() <= 2 {
        // Sometimes a text mixes a comment + a base64 blob
        for line in trimmed.lines() {
            let l = line.trim();
            if l.len() > 40 && !l.contains("://") && !l.contains(' ') {
                if let Some(decoded) = decode_base64_flexible(l) {
                    collect_lines(&decoded, &mut out);
                }
            }
        }
    }

    out
}

pub fn parse_uri(raw: &str, source_id: &str, is_custom: bool) -> Option<Node> {
    let uri = raw.trim();
    let lower = uri.to_ascii_lowercase();
    let mut node = if lower.starts_with("vless://") {
        parse_vless(uri)?
    } else if lower.starts_with("vmess://") {
        parse_vmess(uri)?
    } else if lower.starts_with("trojan://") {
        parse_trojan(uri)?
    } else if lower.starts_with("ss://") {
        parse_shadowsocks(uri)?
    } else if lower.starts_with("hysteria2://") || lower.starts_with("hy2://") {
        parse_hysteria2(uri)?
    } else if lower.starts_with("wireguard://") || lower.starts_with("wg://") {
        parse_wireguard(uri)?
    } else {
        return None;
    };

    if node.port == 0 || !is_valid_host(&node.host) {
        return None;
    }

    node.host = sanitize_host(&node.host);
    if !node.sni.is_empty() {
        node.sni = sanitize_sni(&node.sni, &node.host);
    }
    node.name = sanitize_name(node.name, node.protocol, &node.host, node.port);
    node.raw_uri = uri.to_string();
    node.source_id = source_id.to_string();
    node.is_custom = is_custom;
    node.id = canonical_key(&node);
    node.refresh_tags();
    Some(node)
}

fn parse_vless(uri: &str) -> Option<Node> {
    let url = Url::parse(uri).ok()?;
    let host = url.host_str()?;
    let port = url.port().unwrap_or(443);
    let uuid = pct_decode(url.username()).trim().to_string();
    if uuid.is_empty() {
        return None;
    }
    let q = parse_query_map(&url);
    let name = url.fragment().map(pct_decode).unwrap_or_default();

    let mut transport = q
        .get("type")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".to_string());
    if transport == "raw" {
        transport = "tcp".to_string();
    }
    if transport == "splithttp" {
        transport = "xhttp".to_string();
    }

    let security = q
        .get("security")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "none".to_string());

    let sni = q
        .get("sni")
        .or_else(|| q.get("peer"))
        .cloned()
        .unwrap_or_default();
    let host_header = q.get("host").cloned().unwrap_or_default();
    let path = q.get("path").cloned().unwrap_or_default();
    let service_name = q
        .get("servicename")
        .or_else(|| q.get("service_name"))
        .cloned()
        .unwrap_or_default();
    let flow = q.get("flow").cloned().unwrap_or_default();
    let alpn = q.get("alpn").map(|s| split_alpn(s)).unwrap_or_default();
    let fingerprint = q.get("fp").cloned().unwrap_or_default();
    let allow_insecure = q
        .get("allowinsecure")
        .or_else(|| q.get("insecure"))
        .map(|v| parse_bool(v))
        .unwrap_or(false);

    let reality = if security == "reality" {
        let pbk = q.get("pbk").cloned().unwrap_or_default();
        if pbk.is_empty() {
            return None;
        }
        Some(RealityParams {
            public_key: pbk,
            short_id: q.get("sid").cloned().unwrap_or_default(),
            spider_x: q.get("spx").cloned().unwrap_or_default(),
        })
    } else {
        None
    };

    Some(Node {
        id: String::new(),
        name,
        protocol: Protocol::Vless,
        host: host.to_string(),
        port,
        credential: uuid,
        method: q.get("encryption").cloned().unwrap_or_else(|| "none".to_string()),
        transport,
        security,
        sni,
        path,
        host_header,
        service_name,
        flow,
        alpn,
        fingerprint,
        allow_insecure,
        reality,
        obfs: String::new(),
        obfs_password: String::new(),
        mport: String::new(),
        alter_id: 0,
        wg_address: Vec::new(),
        wg_peer_public_key: String::new(),
        wg_preshared_key: String::new(),
        wg_reserved: Vec::new(),
        wg_mtu: None,
        amnezia: None,
        plugin: String::new(),
        plugin_opts: String::new(),
        extra: q,
        raw_uri: String::new(),
        source_id: String::new(),
        is_custom: false,
        tags: Vec::new(),
        health: None,
    })
}

fn parse_vmess(uri: &str) -> Option<Node> {
    let encoded = uri.get(8..)?.split('#').next()?.trim();
    let json_str = decode_base64_flexible(encoded)?;
    let v: Value = serde_json::from_str(&json_str).ok()?;

    let host = json_string(&v, "add");
    let port = json_u16(&v, "port")?;
    let id = json_string(&v, "id");
    if host.is_empty() || id.is_empty() || port == 0 {
        return None;
    }

    let name = json_string(&v, "ps");
    let mut transport = json_string(&v, "net").to_ascii_lowercase();
    if transport.is_empty() || transport == "raw" {
        transport = "tcp".to_string();
    }
    let security = match json_string(&v, "tls").to_ascii_lowercase().as_str() {
        "tls" | "1" | "true" => "tls".to_string(),
        _ => "none".to_string(),
    };
    let sni = json_string(&v, "sni");
    let host_header = json_string(&v, "host");
    let path = json_string(&v, "path");
    let service_name = if transport == "grpc" {
        path.clone()
    } else {
        String::new()
    };
    let method = {
        let m = json_string(&v, "scy");
        if m.is_empty() {
            "auto".to_string()
        } else {
            m
        }
    };
    let alpn = split_alpn(&json_string(&v, "alpn"));
    let fingerprint = json_string(&v, "fp");
    let alter_id = json_u32(&v, "aid");
    let allow_insecure = parse_bool(&json_string(&v, "allowInsecure"));

    Some(Node {
        id: String::new(),
        name,
        protocol: Protocol::Vmess,
        host,
        port,
        credential: id,
        method,
        transport,
        security,
        sni: if sni.is_empty() { host_header.clone() } else { sni },
        path,
        host_header,
        service_name,
        flow: String::new(),
        alpn,
        fingerprint,
        allow_insecure,
        reality: None,
        obfs: String::new(),
        obfs_password: String::new(),
        mport: String::new(),
        alter_id,
        wg_address: Vec::new(),
        wg_peer_public_key: String::new(),
        wg_preshared_key: String::new(),
        wg_reserved: Vec::new(),
        wg_mtu: None,
        amnezia: None,
        plugin: String::new(),
        plugin_opts: String::new(),
        extra: BTreeMap::new(),
        raw_uri: String::new(),
        source_id: String::new(),
        is_custom: false,
        tags: Vec::new(),
        health: None,
    })
}

fn parse_trojan(uri: &str) -> Option<Node> {
    let url = Url::parse(uri).ok()?;
    let host = url.host_str()?;
    let port = url.port().unwrap_or(443);
    let password = pct_decode(url.username()).trim().to_string();
    if password.is_empty() {
        return None;
    }
    let q = parse_query_map(&url);
    let name = url.fragment().map(pct_decode).unwrap_or_default();

    let transport = q
        .get("type")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".to_string());
    let security = q
        .get("security")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "tls".to_string());
    let sni = q
        .get("sni")
        .or_else(|| q.get("peer"))
        .cloned()
        .unwrap_or_else(|| sanitize_host(host));
    let alpn = q.get("alpn").map(|s| split_alpn(s)).unwrap_or_default();
    let fingerprint = q.get("fp").cloned().unwrap_or_default();
    let allow_insecure = q
        .get("allowinsecure")
        .or_else(|| q.get("insecure"))
        .map(|v| parse_bool(v))
        .unwrap_or(false);

    let reality = if security == "reality" {
        let pbk = q.get("pbk").cloned().unwrap_or_default();
        if pbk.is_empty() {
            None
        } else {
            Some(RealityParams {
                public_key: pbk,
                short_id: q.get("sid").cloned().unwrap_or_default(),
                spider_x: q.get("spx").cloned().unwrap_or_default(),
            })
        }
    } else {
        None
    };

    Some(Node {
        id: String::new(),
        name,
        protocol: Protocol::Trojan,
        host: host.to_string(),
        port,
        credential: password,
        method: String::new(),
        transport,
        security,
        sni,
        path: q.get("path").cloned().unwrap_or_default(),
        host_header: q.get("host").cloned().unwrap_or_default(),
        service_name: q
            .get("servicename")
            .or_else(|| q.get("service_name"))
            .cloned()
            .unwrap_or_default(),
        flow: q.get("flow").cloned().unwrap_or_default(),
        alpn,
        fingerprint,
        allow_insecure,
        reality,
        obfs: String::new(),
        obfs_password: String::new(),
        mport: String::new(),
        alter_id: 0,
        wg_address: Vec::new(),
        wg_peer_public_key: String::new(),
        wg_preshared_key: String::new(),
        wg_reserved: Vec::new(),
        wg_mtu: None,
        amnezia: None,
        plugin: String::new(),
        plugin_opts: String::new(),
        extra: q,
        raw_uri: String::new(),
        source_id: String::new(),
        is_custom: false,
        tags: Vec::new(),
        health: None,
    })
}

fn split_host_port(addr: &str) -> Option<(String, u16)> {
    let s = addr.trim();
    if s.starts_with('[') {
        let end = s.find(']')?;
        let host = s[1..end].to_string();
        let rest = s[end + 1..].strip_prefix(':')?;
        let port = rest.parse::<u16>().ok()?;
        Some((host, port))
    } else {
        let idx = s.rfind(':')?;
        let host = s[..idx].to_string();
        let port = s[idx + 1..].parse::<u16>().ok()?;
        Some((host, port))
    }
}

fn parse_shadowsocks(uri: &str) -> Option<Node> {
    let without_scheme = uri.get(5..)?;
    let (before_frag, frag) = match without_scheme.split_once('#') {
        Some((a, b)) => (a, pct_decode(b)),
        None => (without_scheme, String::new()),
    };
    let (main_part, query_part) = match before_frag.split_once('?') {
        Some((a, b)) => (a, b),
        None => (before_frag, ""),
    };

    let mut q = BTreeMap::new();
    for pair in query_part.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            q.insert(k.to_ascii_lowercase(), pct_decode(v));
        }
    }

    let (method, password, host, port) = if let Some((userinfo, hostport)) = main_part.rsplit_once('@') {
        let (h, p) = split_host_port(hostport)?;
        let decoded_ui = if userinfo.contains(':') {
            pct_decode(userinfo)
        } else {
            decode_base64_flexible(&pct_decode(userinfo))?
        };
        let (m, pw) = decoded_ui.split_once(':')?;
        (m.trim().to_string(), pw.to_string(), h, p)
    } else {
        let decoded = decode_base64_flexible(main_part.trim_end_matches('/'))?;
        let (userinfo, hostport) = decoded.rsplit_once('@')?;
        let (m, pw) = userinfo.split_once(':')?;
        let (h, p) = split_host_port(hostport)?;
        (m.trim().to_string(), pw.to_string(), h, p)
    };

    if method.is_empty() || password.is_empty() {
        return None;
    }

    let (plugin, plugin_opts) = match q.get("plugin") {
        Some(p) => match p.split_once(';') {
            Some((name, opts)) => (name.trim().to_string(), opts.trim().to_string()),
            None => (p.trim().to_string(), String::new()),
        },
        None => (String::new(), String::new()),
    };

    Some(Node {
        id: String::new(),
        name: frag,
        protocol: Protocol::Shadowsocks,
        host,
        port,
        credential: password,
        method,
        transport: "tcp".to_string(),
        security: "none".to_string(),
        sni: String::new(),
        path: String::new(),
        host_header: String::new(),
        service_name: String::new(),
        flow: String::new(),
        alpn: Vec::new(),
        fingerprint: String::new(),
        allow_insecure: false,
        reality: None,
        obfs: String::new(),
        obfs_password: String::new(),
        mport: String::new(),
        alter_id: 0,
        wg_address: Vec::new(),
        wg_peer_public_key: String::new(),
        wg_preshared_key: String::new(),
        wg_reserved: Vec::new(),
        wg_mtu: None,
        amnezia: None,
        plugin,
        plugin_opts,
        extra: q,
        raw_uri: String::new(),
        source_id: String::new(),
        is_custom: false,
        tags: Vec::new(),
        health: None,
    })
}

fn parse_hysteria2(uri: &str) -> Option<Node> {
    let normalized = if uri.to_ascii_lowercase().starts_with("hy2://") {
        format!("https://{}", &uri[6..])
    } else {
        format!("https://{}", &uri[12..])
    };
    let url = Url::parse(&normalized).ok()?;
    let host = url.host_str()?;
    let port = url.port().unwrap_or(443);
    let auth = match url.password() {
        Some(pw) => format!("{}:{}", pct_decode(url.username()), pct_decode(pw)),
        None => pct_decode(url.username()),
    };
    if auth.trim().is_empty() {
        return None;
    }

    let q = parse_query_map(&url);
    let name = url.fragment().map(pct_decode).unwrap_or_default();
    let sni = q
        .get("sni")
        .or_else(|| q.get("peer"))
        .cloned()
        .unwrap_or_else(|| sanitize_host(host));
    let allow_insecure = q
        .get("insecure")
        .or_else(|| q.get("allowinsecure"))
        .map(|v| parse_bool(v))
        .unwrap_or(false);
    let obfs = q.get("obfs").cloned().unwrap_or_default();
    let obfs_password = q
        .get("obfs-password")
        .or_else(|| q.get("obfs_password"))
        .cloned()
        .unwrap_or_default();
    let mport = q.get("mport").cloned().unwrap_or_default();
    let alpn = q
        .get("alpn")
        .map(|s| split_alpn(s))
        .unwrap_or_else(|| vec!["h3".to_string()]);

    Some(Node {
        id: String::new(),
        name,
        protocol: Protocol::Hysteria2,
        host: host.to_string(),
        port,
        credential: auth,
        method: String::new(),
        transport: "quic".to_string(),
        security: "tls".to_string(),
        sni,
        path: String::new(),
        host_header: String::new(),
        service_name: String::new(),
        flow: String::new(),
        alpn,
        fingerprint: String::new(),
        allow_insecure,
        reality: None,
        obfs,
        obfs_password,
        mport,
        alter_id: 0,
        wg_address: Vec::new(),
        wg_peer_public_key: String::new(),
        wg_preshared_key: String::new(),
        wg_reserved: Vec::new(),
        wg_mtu: None,
        amnezia: None,
        plugin: String::new(),
        plugin_opts: String::new(),
        extra: q,
        raw_uri: String::new(),
        source_id: String::new(),
        is_custom: false,
        tags: Vec::new(),
        health: None,
    })
}

fn parse_wireguard(uri: &str) -> Option<Node> {
    let prefix_len = if uri.to_ascii_lowercase().starts_with("wireguard://") {
        12
    } else {
        5
    };
    let normalized = format!("https://{}", &uri[prefix_len..]);
    let url = Url::parse(&normalized).ok()?;
    let host = url.host_str()?;
    let port = url.port().unwrap_or(51820);
    let private_key = pct_decode(url.username()).trim().to_string();
    let q = parse_query_map(&url);
    let peer_pub = q
        .get("publickey")
        .or_else(|| q.get("public_key"))
        .cloned()
        .unwrap_or_default();
    if private_key.is_empty() || peer_pub.is_empty() {
        return None;
    }

    let wg_address: Vec<String> = q
        .get("address")
        .or_else(|| q.get("ip"))
        .map(|s| {
            s.split(',')
                .map(|a| a.trim().to_string())
                .filter(|a| !a.is_empty())
                .collect()
        })
        .unwrap_or_else(|| vec!["10.0.0.2/32".to_string()]);

    let wg_reserved: Vec<u8> = q
        .get("reserved")
        .map(|s| {
            s.split(',')
                .filter_map(|n| n.trim().parse::<u8>().ok())
                .collect()
        })
        .unwrap_or_default();

    let wg_mtu = q.get("mtu").and_then(|s| s.parse::<u16>().ok());
    let parse_opt_u32 = |k: &str| q.get(k).and_then(|v| v.parse::<u32>().ok());
    let awg = AmneziaParams {
        jc: parse_opt_u32("jc"),
        jmin: parse_opt_u32("jmin"),
        jmax: parse_opt_u32("jmax"),
        s1: parse_opt_u32("s1"),
        s2: parse_opt_u32("s2"),
        h1: parse_opt_u32("h1"),
        h2: parse_opt_u32("h2"),
        h3: parse_opt_u32("h3"),
        h4: parse_opt_u32("h4"),
    };
    let amnezia = if awg.is_active() { Some(awg) } else { None };
    let name = url.fragment().map(pct_decode).unwrap_or_default();

    Some(Node {
        id: String::new(),
        name,
        protocol: Protocol::Wireguard,
        host: host.to_string(),
        port,
        credential: private_key,
        method: String::new(),
        transport: "udp".to_string(),
        security: if amnezia.is_some() {
            "amneziawg".to_string()
        } else {
            "noise".to_string()
        },
        sni: String::new(),
        path: String::new(),
        host_header: String::new(),
        service_name: String::new(),
        flow: String::new(),
        alpn: Vec::new(),
        fingerprint: String::new(),
        allow_insecure: false,
        reality: None,
        obfs: String::new(),
        obfs_password: String::new(),
        mport: String::new(),
        alter_id: 0,
        wg_address,
        wg_peer_public_key: peer_pub,
        wg_preshared_key: q
            .get("presharedkey")
            .or_else(|| q.get("preshared_key"))
            .or_else(|| q.get("psk"))
            .cloned()
            .unwrap_or_default(),
        wg_reserved,
        wg_mtu,
        amnezia,
        plugin: String::new(),
        plugin_opts: String::new(),
        extra: q,
        raw_uri: String::new(),
        source_id: String::new(),
        is_custom: false,
        tags: Vec::new(),
        health: None,
    })
}

fn metadata_richness(n: &Node) -> usize {
    let mut score = 0;
    if n.is_custom {
        score += 1000;
    }
    if n.health.as_ref().map(|h| h.alive).unwrap_or(false) {
        score += 100;
    }
    if !n.sni.is_empty() {
        score += 2;
    }
    if !n.fingerprint.is_empty() {
        score += 2;
    }
    if !n.alpn.is_empty() {
        score += 1;
    }
    if !n.name.starts_with(n.protocol.display_name()) {
        score += 3;
    }
    score
}

/// Deduplicates nodes by canonical fingerprint, keeping the richest entry and preserving prior health data if any.
pub fn deduplicate_nodes(nodes: Vec<Node>) -> (Vec<Node>, usize) {
    let mut map: HashMap<String, Node> = HashMap::with_capacity(nodes.len());
    let mut order: Vec<String> = Vec::with_capacity(nodes.len());
    let mut removed = 0usize;

    for node in nodes {
        let key = if node.id.is_empty() {
            canonical_key(&node)
        } else {
            node.id.clone()
        };
        if let Some(existing) = map.get_mut(&key) {
            removed += 1;
            let keep_new = metadata_richness(&node) > metadata_richness(existing);
            if keep_new {
                let prev_health = existing.health.clone();
                let mut replacement = node;
                if replacement.health.is_none() {
                    replacement.health = prev_health;
                }
                *existing = replacement;
            } else if existing.health.is_none() && node.health.is_some() {
                existing.health = node.health;
            }
        } else {
            order.push(key.clone());
            map.insert(key, node);
        }
    }

    let result = order.into_iter().filter_map(|k| map.remove(&k)).collect();
    (result, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vless_reality() {
        let uri = "vless://11111111-2222-3333-4444-555555555555@185.10.20.30:443?encryption=none&flow=xtls-rprx-vision&security=reality&sni=www.microsoft.com&fp=chrome&pbk=abcDEF123456&sid=01ab&type=tcp#DE-Reality";
        let n = parse_uri(uri, "test", false).expect("vless reality should parse");
        assert_eq!(n.protocol, Protocol::Vless);
        assert_eq!(n.host, "185.10.20.30");
        assert_eq!(n.port, 443);
        assert!(n.is_reality());
        assert_eq!(n.flow, "xtls-rprx-vision");
        assert_eq!(n.sni, "www.microsoft.com");
        assert_eq!(n.name, "DE-Reality");
        assert!(n.tags.contains(&"REALITY".to_string()));
    }

    #[test]
    fn parses_vmess_base64() {
        let raw_json = r#"{"v":"2","ps":"NL-WS","add":"91.108.4.1","port":"8443","id":"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee","aid":"0","scy":"auto","net":"ws","type":"none","host":"cdn.test.net","path":"/ws","tls":"tls","sni":"cdn.test.net","fp":"firefox"}"#;
        let uri = format!("vmess://{}", STANDARD.encode(raw_json));
        let n = parse_uri(&uri, "test", false).expect("vmess should parse");
        assert_eq!(n.protocol, Protocol::Vmess);
        assert_eq!(n.port, 8443);
        assert_eq!(n.transport, "ws");
        assert_eq!(n.security, "tls");
        assert_eq!(n.path, "/ws");
        assert_eq!(n.name, "NL-WS");
    }

    #[test]
    fn parses_trojan_and_hy2() {
        let trojan = "trojan://secretPass@proxy.valid.org:443?security=tls&sni=proxy.valid.org&type=grpc&serviceName=tun#FI-Trojan";
        let t = parse_uri(trojan, "s1", false).expect("trojan should parse");
        assert_eq!(t.protocol, Protocol::Trojan);
        assert_eq!(t.transport, "grpc");
        assert_eq!(t.service_name, "tun");

        let hy2 = "hy2://auth123@203.0.113.5:8443?sni=hy.valid.org&insecure=1&obfs=salamander&obfs-password=obfpass#US-HY2";
        let h = parse_uri(hy2, "s1", false).expect("hy2 should parse");
        assert_eq!(h.protocol, Protocol::Hysteria2);
        assert_eq!(h.obfs, "salamander");
        assert_eq!(h.obfs_password, "obfpass");
        assert!(h.allow_insecure);
        assert!(h.is_quic());
    }

    #[test]
    fn parses_ss2022_and_deduplicates() {
        let ui = STANDARD_NO_PAD.encode("2022-blake3-aes-128-gcm:kEyBase64==");
        let ss1 = format!("ss://{}@198.51.100.10:2053#SS1", ui);
        let ss2 = format!("ss://{}@198.51.100.10:2053#CustomSS", ui);
        let n1 = parse_uri(&ss1, "sub", false).expect("ss1 should parse");
        let n2 = parse_uri(&ss2, "custom", true).expect("ss2 should parse");
        assert!(n1.is_ss2022());
        let (deduped, removed) = deduplicate_nodes(vec![n1, n2]);
        assert_eq!(deduped.len(), 1);
        assert_eq!(removed, 1);
        assert!(deduped[0].is_custom);
        assert_eq!(deduped[0].name, "CustomSS");
    }

    #[test]
    fn parses_wireguard_amnezia_and_rejects_broken() {
        let wg = "wireguard://PRIVKEY=@198.51.100.77:51820?publickey=PUBKEY=&address=10.8.0.2/32&jc=5&jmin=40&jmax=70#AWG-Node";
        let n = parse_uri(wg, "s1", false).expect("wg should parse");
        assert_eq!(n.protocol, Protocol::Wireguard);
        assert!(n.has_amnezia());
        assert!(n.tags.contains(&"AWG".to_string()));

        assert!(parse_uri("vless://abc@127.0.0.1:443#local", "s1", false).is_none());
        assert!(parse_uri("vless://@185.10.20.30:443#nouuid", "s1", false).is_none());
        assert!(parse_uri("http://example.com", "s1", false).is_none());
    }
}
