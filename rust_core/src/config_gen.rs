use crate::model::{DpiStrategy, Node, Protocol};
use crate::parser::sanitize_sni;
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct ConfigOptions {
    pub strategy: DpiStrategy,
    pub dns_mode: String,
    pub custom_dns: String,
    pub override_port: u16,
    pub socks_port: u16,
    pub http_port: u16,
    pub use_fake_ip: bool,
    pub strict_safe_mode: bool,
}

impl Default for ConfigOptions {
    fn default() -> Self {
        Self {
            strategy: DpiStrategy::TlsFragment,
            dns_mode: "doh_cloudflare".to_string(),
            custom_dns: String::new(),
            override_port: 0,
            socks_port: 10808,
            http_port: 10809,
            use_fake_ip: false,
            strict_safe_mode: true,
        }
    }
}

fn build_remote_dns_server(opts: &ConfigOptions) -> Value {
    let mode = opts.dns_mode.trim().to_ascii_lowercase();
    match mode.as_str() {
        "doh_quad9" => json!({
            "tag": "dns-remote",
            "type": "https",
            "server": "9.9.9.9",
            "server_port": 443,
            "path": "/dns-query",
            "detour": "proxy"
        }),
        "doh_google" => json!({
            "tag": "dns-remote",
            "type": "https",
            "server": "8.8.8.8",
            "server_port": 443,
            "path": "/dns-query",
            "detour": "proxy"
        }),
        "dot_google" => json!({
            "tag": "dns-remote",
            "type": "tls",
            "server": "8.8.8.8",
            "server_port": 853,
            "detour": "proxy"
        }),
        "dot_cloudflare" => json!({
            "tag": "dns-remote",
            "type": "tls",
            "server": "1.1.1.1",
            "server_port": 853,
            "detour": "proxy"
        }),
        "custom" if !opts.custom_dns.trim().is_empty() => {
            let raw = opts.custom_dns.trim();
            if let Ok(parsed) = url::Url::parse(raw) {
                let host = parsed.host_str().unwrap_or("1.1.1.1").to_string();
                let scheme = parsed.scheme();
                let path = if parsed.path().is_empty() || parsed.path() == "/" {
                    "/dns-query".to_string()
                } else {
                    parsed.path().to_string()
                };
                if scheme == "https" {
                    return json!({
                        "tag": "dns-remote",
                        "type": "https",
                        "server": host,
                        "server_port": parsed.port().unwrap_or(443),
                        "path": path,
                        "domain_resolver": "dns-local",
                        "detour": "proxy"
                    });
                } else if scheme == "tls" {
                    return json!({
                        "tag": "dns-remote",
                        "type": "tls",
                        "server": host,
                        "server_port": parsed.port().unwrap_or(853),
                        "domain_resolver": "dns-local",
                        "detour": "proxy"
                    });
                }
            }
            json!({
                "tag": "dns-remote",
                "type": "https",
                "server": "1.1.1.1",
                "server_port": 443,
                "path": "/dns-query",
                "detour": "proxy"
            })
        }
        "system" => json!({
            "tag": "dns-remote",
            "type": "udp",
            "server": "1.1.1.1",
            "server_port": 53,
            "detour": "proxy"
        }),
        _ => json!({
            "tag": "dns-remote",
            "type": "https",
            "server": "1.1.1.1",
            "server_port": 443,
            "path": "/dns-query",
            "detour": "proxy"
        }),
    }
}

fn build_tls_object(node: &Node, strategy: DpiStrategy, force_tls: bool) -> Option<Value> {
    let is_reality = node.is_reality();
    let is_tls = force_tls
        || is_reality
        || node.security.eq_ignore_ascii_case("tls")
        || node.protocol == Protocol::Trojan
        || node.protocol == Protocol::Hysteria2;

    if !is_tls {
        return None;
    }

    let raw_sni = if !node.sni.is_empty() {
        node.sni.as_str()
    } else if !node.host_header.is_empty() {
        node.host_header.as_str()
    } else {
        node.host.as_str()
    };
    let sni = sanitize_sni(raw_sni, &node.host);

    let mut tls = json!({
        "enabled": true,
        "server_name": sni,
    });

    if node.allow_insecure && !is_reality {
        tls["insecure"] = json!(true);
    }

    if !node.alpn.is_empty() {
        tls["alpn"] = json!(node.alpn);
    }

    if node.protocol != Protocol::Hysteria2 {
        let fp = if !node.fingerprint.is_empty() {
            node.fingerprint.clone()
        } else if is_reality || matches!(strategy, DpiStrategy::MaxBypass | DpiStrategy::TlsFragment)
        {
            "chrome".to_string()
        } else {
            String::new()
        };
        if !fp.is_empty() {
            tls["utls"] = json!({
                "enabled": true,
                "fingerprint": fp
            });
        }
    }

    if is_reality {
        if let Some(ref r) = node.reality {
            tls["reality"] = json!({
                "enabled": true,
                "public_key": r.public_key,
                "short_id": r.short_id
            });
        }
    } else if node.protocol != Protocol::Hysteria2
        && matches!(strategy, DpiStrategy::TlsFragment | DpiStrategy::MaxBypass)
    {
        tls["fragment"] = json!(true);
        tls["fragment_fallback_delay"] = json!("500ms");
    }

    Some(tls)
}

fn build_transport_object(node: &Node) -> Result<Option<Value>, String> {
    match node.transport.as_str() {
        "" | "tcp" | "raw" | "quic" | "udp" => Ok(None),
        "ws" => {
            let mut ws = json!({
                "type": "ws",
                "path": if node.path.is_empty() { "/" } else { &node.path }
            });
            if !node.host_header.is_empty() {
                ws["headers"] = json!({ "Host": node.host_header });
            }
            Ok(Some(ws))
        }
        "grpc" => Ok(Some(json!({
            "type": "grpc",
            "service_name": if node.service_name.is_empty() { &node.path } else { &node.service_name }
        }))),
        "httpupgrade" => {
            let mut obj = json!({
                "type": "httpupgrade",
                "path": if node.path.is_empty() { "/" } else { &node.path }
            });
            if !node.host_header.is_empty() {
                obj["host"] = json!(node.host_header);
            }
            Ok(Some(obj))
        }
        "http" | "h2" => {
            let mut obj = json!({
                "type": "http",
                "path": if node.path.is_empty() { "/" } else { &node.path }
            });
            if !node.host_header.is_empty() {
                obj["host"] = json!([node.host_header]);
            }
            Ok(Some(obj))
        }
        other => Err(format!("Транспорт '{other}' не поддерживается sing-box")),
    }
}

fn build_single_outbound_or_endpoint(
    node: &Node,
    tag: &str,
    strategy: DpiStrategy,
    override_port: u16,
) -> Result<(Option<Value>, Option<Value>), String> {
    let port = if override_port > 0 {
        override_port
    } else {
        node.port
    };

    match node.protocol {
        Protocol::Vless => {
            let mut ob = json!({
                "type": "vless",
                "tag": tag,
                "server": node.host,
                "server_port": port,
                "uuid": node.credential,
                "packet_encoding": "xudp"
            });
            if !node.flow.is_empty() && (node.transport == "tcp" || node.transport.is_empty()) {
                ob["flow"] = json!(node.flow);
            }
            if let Some(tls) = build_tls_object(node, strategy, false) {
                ob["tls"] = tls;
            }
            if let Some(tr) = build_transport_object(node)? {
                ob["transport"] = tr;
            }
            Ok((Some(ob), None))
        }
        Protocol::Vmess => {
            let mut ob = json!({
                "type": "vmess",
                "tag": tag,
                "server": node.host,
                "server_port": port,
                "uuid": node.credential,
                "security": if node.method.is_empty() { "auto" } else { &node.method },
                "alter_id": node.alter_id,
                "packet_encoding": "xudp"
            });
            if let Some(tls) = build_tls_object(node, strategy, false) {
                ob["tls"] = tls;
            }
            if let Some(tr) = build_transport_object(node)? {
                ob["transport"] = tr;
            }
            Ok((Some(ob), None))
        }
        Protocol::Trojan => {
            let mut ob = json!({
                "type": "trojan",
                "tag": tag,
                "server": node.host,
                "server_port": port,
                "password": node.credential
            });
            if let Some(tls) = build_tls_object(node, strategy, true) {
                ob["tls"] = tls;
            }
            if let Some(tr) = build_transport_object(node)? {
                ob["transport"] = tr;
            }
            Ok((Some(ob), None))
        }
        Protocol::Shadowsocks => {
            let mut ob = json!({
                "type": "shadowsocks",
                "tag": tag,
                "server": node.host,
                "server_port": port,
                "method": node.method,
                "password": node.credential
            });
            if !node.plugin.is_empty() {
                ob["plugin"] = json!(node.plugin);
                if !node.plugin_opts.is_empty() {
                    ob["plugin_opts"] = json!(node.plugin_opts);
                }
            }
            Ok((Some(ob), None))
        }
        Protocol::Hysteria2 => {
            let mut ob = json!({
                "type": "hysteria2",
                "tag": tag,
                "server": node.host,
                "server_port": port,
                "password": node.credential
            });
            if !node.mport.is_empty() {
                let normalized_ports = node.mport.replace('-', ":");
                ob["server_ports"] = json!([normalized_ports]);
            }
            if !node.obfs.is_empty() && !node.obfs_password.is_empty() {
                ob["obfs"] = json!({
                    "type": node.obfs,
                    "password": node.obfs_password
                });
            }
            if let Some(tls) = build_tls_object(node, strategy, true) {
                ob["tls"] = tls;
            }
            Ok((Some(ob), None))
        }
        Protocol::Wireguard => {
            let mut peer = json!({
                "address": node.host,
                "port": port,
                "public_key": node.wg_peer_public_key,
                "allowed_ips": ["0.0.0.0/0", "::/0"]
            });
            if !node.wg_preshared_key.is_empty() {
                peer["pre_shared_key"] = json!(node.wg_preshared_key);
            }
            if node.wg_reserved.len() == 3 {
                peer["reserved"] = json!(node.wg_reserved);
            }
            let ep = json!({
                "type": "wireguard",
                "tag": tag,
                "mtu": node.wg_mtu.unwrap_or(1360),
                "address": if node.wg_address.is_empty() {
                    vec!["10.0.0.2/32".to_string()]
                } else {
                    node.wg_address.clone()
                },
                "private_key": node.credential,
                "peers": [peer]
            });
            Ok((None, Some(ep)))
        }
    }
}

/// Generates a modern sing-box v1.14.x compatible JSON configuration for a single active node.
pub fn build_sing_box_config(node: &Node, opts: &ConfigOptions) -> Result<String, String> {
    let mut outbounds: Vec<Value> = Vec::new();
    let mut endpoints: Vec<Value> = Vec::new();

    let (ob_opt, ep_opt) =
        build_single_outbound_or_endpoint(node, "proxy", opts.strategy, opts.override_port)?;
    if let Some(ob) = ob_opt {
        outbounds.push(ob);
    }
    if let Some(ep) = ep_opt {
        endpoints.push(ep);
    }

    outbounds.push(json!({
        "type": "direct",
        "tag": "direct"
    }));

    let mut dns_servers = vec![
        build_remote_dns_server(opts),
        json!({
            "tag": "dns-local",
            "type": "udp",
            "server": "77.88.8.8",
            "server_port": 53
        }),
    ];

    let mut dns_rules: Vec<Value> = Vec::new();

    if opts.use_fake_ip {
        dns_servers.push(json!({
            "tag": "dns-fakeip",
            "type": "fakeip",
            "inet4_range": "198.18.0.0/15"
        }));
        dns_rules.push(json!({
            "query_type": ["A", "AAAA"],
            "action": "route",
            "server": "dns-fakeip"
        }));
    }

    let mut route_rules = vec![
        json!({
            "action": "sniff"
        }),
        json!({
            "protocol": "dns",
            "action": "hijack-dns"
        }),
        json!({
            "ip_is_private": true,
            "outbound": "direct"
        }),
    ];

    if opts.strict_safe_mode {
        // Prevent file-sharing, remote-admin, LAN-discovery, and plaintext credential/mail leaks
        // from ever traversing untrusted free VPN/proxy exit nodes.
        route_rules.push(json!({
            "port": [
                21, 23, 25, 110, 135, 137, 138, 139, 143, 445, 548, 2049, 3389, 5555, 5900
            ],
            "action": "reject"
        }));
        route_rules.push(json!({
            "protocol": ["bittorrent"],
            "action": "reject"
        }));
    }

    let mut config = json!({
        "log": {
            "level": "warn",
            "timestamp": true
        },
        "dns": {
            "servers": dns_servers,
            "rules": dns_rules,
            "final": "dns-remote",
            "strategy": "ipv4_only"
        },
        "inbounds": [
            {
                "type": "socks",
                "tag": "socks-in",
                "listen": "127.0.0.1",
                "listen_port": opts.socks_port
            },
            {
                "type": "http",
                "tag": "http-in",
                "listen": "127.0.0.1",
                "listen_port": opts.http_port
            }
        ],
        "outbounds": outbounds,
        "route": {
            "default_domain_resolver": "dns-local",
            "rules": route_rules,
            "final": "proxy"
        }
    });

    if !endpoints.is_empty() {
        config["endpoints"] = Value::Array(endpoints);
    }

    serde_json::to_string_pretty(&config).map_err(|e| format!("JSON serialize error: {e}"))
}

/// Builds a multi-outbound sing-box config with clash_api so hundreds of candidate nodes
/// can be verified end-to-end (real HTTP 204!) concurrently in one process within seconds.
pub fn build_probe_config(
    nodes: &[Node],
    api_port: u16,
    socks_port: u16,
) -> (String, HashMap<String, String>) {
    let mut outbounds: Vec<Value> = Vec::new();
    let mut tag_to_id: HashMap<String, String> = HashMap::new();

    for (i, n) in nodes.iter().enumerate() {
        if n.protocol == Protocol::Wireguard {
            continue;
        }
        let tag = format!("n{i}");
        if let Ok((Some(ob), None)) =
            build_single_outbound_or_endpoint(n, &tag, DpiStrategy::Standard, 0)
        {
            tag_to_id.insert(tag, n.id.clone());
            outbounds.push(ob);
        }
    }

    outbounds.push(json!({
        "type": "direct",
        "tag": "direct"
    }));

    let cfg = json!({
        "log": {
            "level": "error"
        },
        "dns": {
            "servers": [
                {
                    "tag": "dns-local",
                    "type": "udp",
                    "server": "77.88.8.8",
                    "server_port": 53
                }
            ],
            "final": "dns-local",
            "strategy": "ipv4_only"
        },
        "inbounds": [
            {
                "type": "socks",
                "tag": "socks-in",
                "listen": "127.0.0.1",
                "listen_port": socks_port
            }
        ],
        "outbounds": outbounds,
        "route": {
            "default_domain_resolver": "dns-local",
            "final": "direct"
        },
        "experimental": {
            "clash_api": {
                "external_controller": format!("127.0.0.1:{api_port}")
            }
        }
    });

    (cfg.to_string(), tag_to_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_uri;

    #[test]
    fn generates_v114_vless_reality_config() {
        let node = parse_uri(
            "vless://11111111-2222-3333-4444-555555555555@185.10.20.30:443?security=reality&sni=www.microsoft.com&pbk=PUBKEY&sid=ab&flow=xtls-rprx-vision&fp=chrome#R",
            "s",
            false,
        )
        .unwrap();
        let raw = build_sing_box_config(&node, &ConfigOptions::default()).unwrap();
        let v: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["route"]["default_domain_resolver"], "dns-local");
        assert_eq!(v["dns"]["servers"][0]["type"], "https");
        assert_eq!(v["outbounds"][0]["tls"]["reality"]["enabled"], true);
        assert!(v["outbounds"][0]["tls"].get("fragment").is_none());
    }

    #[test]
    fn generates_tls_fragment_for_trojan() {
        let node = parse_uri(
            "trojan://secret@proxy.example.net:443?security=tls&sni=proxy.example.net#T",
            "s",
            false,
        )
        .unwrap();
        let raw = build_sing_box_config(&node, &ConfigOptions::default()).unwrap();
        let v: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["outbounds"][0]["tls"]["fragment"], true);
        assert_eq!(v["outbounds"][0]["tls"]["utls"]["enabled"], true);
    }

    #[test]
    fn generates_modern_wireguard_endpoint() {
        let node = parse_uri(
            "wireguard://PRIV@198.51.100.2:51820?publickey=PUB&address=10.8.0.2/32&reserved=1,2,3#WG",
            "s",
            false,
        )
        .unwrap();
        let raw = build_sing_box_config(&node, &ConfigOptions::default()).unwrap();
        let v: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(v["endpoints"][0]["type"], "wireguard");
        assert_eq!(v["endpoints"][0]["peers"][0]["port"], 51820);
        assert_eq!(v["outbounds"][0]["type"], "direct");
    }

    #[test]
    fn sanitizes_garbage_sni_and_builds_probe_config() {
        let node = parse_uri(
            "hy2://pass@198.51.100.9:8443?insecure=1&sni=off%2Cjp%2Cjp#H",
            "s",
            false,
        )
        .unwrap();
        assert_eq!(node.sni, "198.51.100.9");
        assert!(node.tags.contains(&"INSECURE".to_string()));
        let (probe_json, map) = build_probe_config(&[node.clone()], 19090, 19808);
        assert_eq!(map.len(), 1);
        let v: Value = serde_json::from_str(&probe_json).unwrap();
        assert_eq!(v["experimental"]["clash_api"]["external_controller"], "127.0.0.1:19090");

        let safe_raw = build_sing_box_config(&node, &ConfigOptions::default()).unwrap();
        let sv: Value = serde_json::from_str(&safe_raw).unwrap();
        let rules = sv["route"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|r| r.get("action").and_then(|a| a.as_str()) == Some("reject") && r.get("port").is_some()));
        assert!(rules.iter().any(|r| r["protocol"] == json!(["bittorrent"]) && r["action"] == "reject"));
    }
}
