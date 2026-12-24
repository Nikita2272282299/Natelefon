use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Vless,
    Vmess,
    Trojan,
    Shadowsocks,
    Hysteria2,
    Wireguard,
}

impl Protocol {
    pub fn as_str(&self) -> &'static str {
        match self {
            Protocol::Vless => "vless",
            Protocol::Vmess => "vmess",
            Protocol::Trojan => "trojan",
            Protocol::Shadowsocks => "shadowsocks",
            Protocol::Hysteria2 => "hysteria2",
            Protocol::Wireguard => "wireguard",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Protocol::Vless => "VLESS",
            Protocol::Vmess => "VMess",
            Protocol::Trojan => "Trojan",
            Protocol::Shadowsocks => "SS",
            Protocol::Hysteria2 => "HY2",
            Protocol::Wireguard => "WG",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RealityParams {
    pub public_key: String,
    #[serde(default)]
    pub short_id: String,
    #[serde(default)]
    pub spider_x: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AmneziaParams {
    pub jc: Option<u32>,
    pub jmin: Option<u32>,
    pub jmax: Option<u32>,
    pub s1: Option<u32>,
    pub s2: Option<u32>,
    pub h1: Option<u32>,
    pub h2: Option<u32>,
    pub h3: Option<u32>,
    pub h4: Option<u32>,
}

impl AmneziaParams {
    pub fn is_active(&self) -> bool {
        self.jc.is_some()
            || self.jmin.is_some()
            || self.jmax.is_some()
            || self.s1.is_some()
            || self.s2.is_some()
            || self.h1.is_some()
            || self.h2.is_some()
            || self.h3.is_some()
            || self.h4.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub credential: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub security: String,
    #[serde(default)]
    pub sni: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub host_header: String,
    #[serde(default)]
    pub service_name: String,
    #[serde(default)]
    pub flow: String,
    #[serde(default)]
    pub alpn: Vec<String>,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default)]
    pub allow_insecure: bool,
    #[serde(default)]
    pub reality: Option<RealityParams>,
    #[serde(default)]
    pub obfs: String,
    #[serde(default)]
    pub obfs_password: String,
    #[serde(default)]
    pub mport: String,
    #[serde(default)]
    pub alter_id: u32,
    #[serde(default)]
    pub wg_address: Vec<String>,
    #[serde(default)]
    pub wg_peer_public_key: String,
    #[serde(default)]
    pub wg_preshared_key: String,
    #[serde(default)]
    pub wg_reserved: Vec<u8>,
    #[serde(default)]
    pub wg_mtu: Option<u16>,
    #[serde(default)]
    pub amnezia: Option<AmneziaParams>,
    #[serde(default)]
    pub plugin: String,
    #[serde(default)]
    pub plugin_opts: String,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
    pub raw_uri: String,
    #[serde(default)]
    pub source_id: String,
    #[serde(default)]
    pub is_custom: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub health: Option<NodeHealth>,
}

impl Node {
    pub fn is_reality(&self) -> bool {
        self.security.eq_ignore_ascii_case("reality")
            && self
                .reality
                .as_ref()
                .map(|r| !r.public_key.is_empty())
                .unwrap_or(false)
    }

    pub fn is_ss2022(&self) -> bool {
        self.protocol == Protocol::Shadowsocks && self.method.starts_with("2022-")
    }

    pub fn is_quic(&self) -> bool {
        self.protocol == Protocol::Hysteria2
    }

    pub fn is_anti_dpi_preferred(&self) -> bool {
        self.is_reality() || self.is_quic() || self.is_ss2022()
    }

    pub fn has_amnezia(&self) -> bool {
        self.amnezia.as_ref().map(|a| a.is_active()).unwrap_or(false)
    }

    pub fn refresh_tags(&mut self) {
        let mut tags = Vec::new();
        if self.is_reality() {
            tags.push("REALITY".to_string());
        } else if self.security.eq_ignore_ascii_case("tls") {
            tags.push("TLS".to_string());
        }
        if self.is_quic() {
            tags.push("QUIC".to_string());
        }
        if self.is_ss2022() {
            tags.push("SS-2022".to_string());
        }
        if self.has_amnezia() {
            tags.push("AWG".to_string());
        }
        if !self.transport.is_empty() && self.transport != "tcp" && self.transport != "raw" {
            tags.push(self.transport.to_uppercase());
        }
        if !self.flow.is_empty() {
            tags.push("VISION".to_string());
        }
        if self.allow_insecure && !self.is_reality() {
            tags.push("INSECURE".to_string());
        }
        if self.is_custom {
            tags.push("CUSTOM".to_string());
        }
        self.tags = tags;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NodeHealth {
    pub alive: bool,
    pub latency_ms: u32,
    pub tcp_ms: Option<u32>,
    pub tls_ms: Option<u32>,
    pub jitter_ms: u32,
    pub packet_loss_pct: u8,
    pub stability_score: f32,
    pub rank_score: f32,
    pub last_checked_epoch: u64,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub dpi_suspected: bool,
    #[serde(default)]
    pub success_count: u32,
    #[serde(default)]
    pub fail_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default)]
    pub note: String,
}

fn default_true() -> bool {
    true
}

fn default_kind() -> String {
    "subscription".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcesConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub sources: Vec<SourceEntry>,
    #[serde(default = "default_probe_urls")]
    pub probe_urls: Vec<String>,
    #[serde(default = "default_fallback_ports")]
    pub fallback_ports: Vec<u16>,
}

fn default_version() -> u32 {
    1
}

pub fn default_probe_urls() -> Vec<String> {
    vec![
        "https://cp.cloudflare.com/generate_204".to_string(),
        "https://www.gstatic.com/generate_204".to_string(),
    ]
}

pub fn default_fallback_ports() -> Vec<u16> {
    vec![443, 8443, 2053, 2083, 2087, 2096]
}

impl Default for SourcesConfig {
    fn default() -> Self {
        Self {
            version: 1,
            sources: vec![SourceEntry {
                id: "au1rxx-v2ray-b64".to_string(),
                name: "Au1rxx Free VPN (Base64)".to_string(),
                url: "https://raw.githubusercontent.com/Au1rxx/free-vpn-subscriptions/main/output/v2ray-base64.txt"
                    .to_string(),
                enabled: true,
                kind: "subscription".to_string(),
                note: "VLESS / VMess / Trojan / Shadowsocks / Hysteria2".to_string(),
            }],
            probe_urls: default_probe_urls(),
            fallback_ports: default_fallback_ports(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FetchReport {
    pub total_raw: usize,
    pub parsed_ok: usize,
    pub rejected: usize,
    pub duplicates_removed: usize,
    pub source_results: Vec<SourceFetchResult>,
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceFetchResult {
    pub source_id: String,
    pub name: String,
    pub url: String,
    pub resolved_url: String,
    pub ok: bool,
    pub found: usize,
    pub error: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DpiStrategy {
    Standard,
    TlsFragment,
    AltDns,
    AltPort,
    RealityOrQuic,
    MaxBypass,
}

impl DpiStrategy {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "standard" | "normal" => DpiStrategy::Standard,
            "tls_fragment" | "fragment" => DpiStrategy::TlsFragment,
            "alt_dns" | "dns" => DpiStrategy::AltDns,
            "alt_port" | "port" => DpiStrategy::AltPort,
            "reality_or_quic" | "reality" | "quic" => DpiStrategy::RealityOrQuic,
            "max_bypass" | "max" | "auto" => DpiStrategy::MaxBypass,
            _ => DpiStrategy::TlsFragment,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            DpiStrategy::Standard => "standard",
            DpiStrategy::TlsFragment => "tls_fragment",
            DpiStrategy::AltDns => "alt_dns",
            DpiStrategy::AltPort => "alt_port",
            DpiStrategy::RealityOrQuic => "reality_or_quic",
            DpiStrategy::MaxBypass => "max_bypass",
        }
    }

    pub fn label_ru(&self) -> &'static str {
        match self {
            DpiStrategy::Standard => "Обычный",
            DpiStrategy::TlsFragment => "Фрагментация TLS",
            DpiStrategy::AltDns => "Альтернативный DoH/DoT",
            DpiStrategy::AltPort => "Резервный порт",
            DpiStrategy::RealityOrQuic => "Reality / QUIC",
            DpiStrategy::MaxBypass => "Макс. обход DPI",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FallbackPlan {
    pub found: bool,
    pub node_id: String,
    pub node_name: String,
    pub strategy: DpiStrategy,
    pub strategy_label: String,
    pub override_port: u16,
    pub dns_mode: String,
    pub key: String,
    pub reason_ru: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyProbeResult {
    pub ok: bool,
    pub latency_ms: u32,
    pub status_code: u16,
    pub tls_ok: bool,
    pub dpi_suspected: bool,
    pub error: String,
}
