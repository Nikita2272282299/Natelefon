use crate::model::{Node, NodeHealth, Protocol, ProxyProbeResult};
use futures::stream::{self, StreamExt};
use once_cell::sync::Lazy;
use serde_json::Value;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::{lookup_host, TcpStream, UdpSocket};
use tokio::sync::Semaphore;

/// Pooled HTTP clients keyed by (proxy_url, timeout_bucket_ms) to avoid rebuilding
/// rustls root cert stores and connection pools on every watchdog probe.
static PROXY_CLIENTS: Lazy<Mutex<HashMap<(String, u64), reqwest::Client>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

static DIRECT_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .pool_max_idle_per_host(16)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

fn get_or_build_proxy_client(proxy_url: &str, timeout_ms: u64) -> Result<reqwest::Client, String> {
    let clamped = timeout_ms.clamp(1000, 15000);
    let key = (proxy_url.to_string(), clamped);
    if let Ok(map) = PROXY_CLIENTS.lock() {
        if let Some(existing) = map.get(&key) {
            return Ok(existing.clone());
        }
    }
    let proxy = reqwest::Proxy::all(proxy_url)
        .map_err(|e| format!("Неверный proxy URL: {e}"))?;
    let timeout = Duration::from_millis(clamped);
    let client = reqwest::Client::builder()
        .proxy(proxy)
        .timeout(timeout)
        .connect_timeout(timeout.min(Duration::from_secs(5)))
        .pool_max_idle_per_host(2)
        .pool_idle_timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    if let Ok(mut map) = PROXY_CLIENTS.lock() {
        if map.len() > 8 {
            map.clear();
        }
        map.insert(key, client.clone());
    }
    Ok(client)
}

fn now_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

async fn resolve_first_addr(host: &str, port: u16, timeout: Duration) -> Result<SocketAddr, String> {
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    let addrs = tokio::time::timeout(timeout, lookup_host((host, port)))
        .await
        .map_err(|_| "DNS таймаут".to_string())?
        .map_err(|e| format!("DNS ошибка: {e}"))?;
    let mut fallback_v6 = None;
    for addr in addrs {
        if addr.is_ipv4() {
            return Ok(addr);
        }
        if fallback_v6.is_none() {
            fallback_v6 = Some(addr);
        }
    }
    fallback_v6.ok_or_else(|| "IP-адрес не найден".to_string())
}

async fn tcp_connect_timed(addr: SocketAddr, timeout: Duration) -> Result<(TcpStream, u32), String> {
    let start = Instant::now();
    let stream = tokio::time::timeout(timeout, TcpStream::connect(addr))
        .await
        .map_err(|_| "TCP таймаут".to_string())?
        .map_err(|e| format!("TCP ошибка: {e}"))?;
    let _ = stream.set_nodelay(true);
    let ms = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
    Ok((stream, ms.max(1)))
}

fn compute_rank_score(
    node: &Node,
    latency_ms: u32,
    jitter_ms: u32,
    packet_loss_pct: u8,
    prefer_anti_dpi: bool,
) -> f32 {
    let mut score = latency_ms as f32 + (jitter_ms as f32 * 0.5) + (packet_loss_pct as f32 * 8.0);
    if prefer_anti_dpi {
        if node.is_reality() {
            score *= 0.80;
        } else if node.is_quic() {
            score *= 0.84;
        } else if node.is_ss2022() {
            score *= 0.88;
        }
    }
    if matches!(node.port, 443 | 8443 | 2053 | 2083 | 2087 | 2096) {
        score *= 0.96;
    }
    score
}

fn compute_stability(jitter_ms: u32, packet_loss_pct: u8, e2e_ok: bool) -> f32 {
    let mut s = 100.0f32;
    s -= (jitter_ms as f32 * 0.25).min(35.0);
    s -= packet_loss_pct as f32 * 0.7;
    if !e2e_ok {
        s -= 30.0;
    }
    s.clamp(0.0, 100.0)
}

/// Fast Stage-1 reachability check (TCP connect / UDP socket check).
/// Deliberately avoids synthetic/malformed ClientHello probes that cause false TLS timeouts on Reality/CDN servers.
/// Real protocol auth & TLS/Reality/QUIC verification is done in Stage 2 via sing-box clash_api (/delay).
pub async fn check_single_node(node: &Node, timeout: Duration, prefer_anti_dpi: bool) -> NodeHealth {
    let checked_at = now_epoch();
    let prev = node.health.as_ref();
    let prev_ok = prev.map(|h| h.success_count).unwrap_or(0);
    let prev_fail = prev.map(|h| h.fail_count).unwrap_or(0);

    let addr = match resolve_first_addr(&node.host, node.port, timeout).await {
        Ok(a) => a,
        Err(err) => {
            return NodeHealth {
                alive: false,
                latency_ms: 0,
                tcp_ms: None,
                tls_ms: None,
                jitter_ms: 0,
                packet_loss_pct: 100,
                stability_score: 0.0,
                rank_score: 99999.0,
                last_checked_epoch: checked_at,
                error: err,
                dpi_suspected: false,
                success_count: prev_ok,
                fail_count: prev_fail + 1,
            };
        }
    };

    // UDP protocols (Hysteria2 QUIC & WireGuard) silently drop unauthenticated probes by design,
    // so verify DNS + UDP socket connect and let Stage-2 sing-box verify actual tunnel traffic.
    if matches!(node.protocol, Protocol::Hysteria2 | Protocol::Wireguard) {
        let bind_addr = if addr.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        let ok = match UdpSocket::bind(bind_addr).await {
            Ok(sock) => sock.connect(addr).await.is_ok(),
            Err(_) => false,
        };
        return NodeHealth {
            alive: ok,
            latency_ms: 0,
            tcp_ms: None,
            tls_ms: None,
            jitter_ms: 0,
            packet_loss_pct: if ok { 0 } else { 100 },
            stability_score: if ok { 60.0 } else { 0.0 },
            rank_score: if ok {
                if node.is_quic() { 650.0 } else { 900.0 }
            } else {
                99999.0
            },
            last_checked_epoch: checked_at,
            error: if ok {
                "UDP готов к E2E-проверке".to_string()
            } else {
                "UDP недоступен".to_string()
            },
            dpi_suspected: false,
            success_count: prev_ok,
            fail_count: prev_fail + u32::from(!ok),
        };
    }

    // Fast TCP connect check
    let (stream, ms1) = match tcp_connect_timed(addr, timeout).await {
        Ok(res) => res,
        Err(err) => {
            return NodeHealth {
                alive: false,
                latency_ms: 0,
                tcp_ms: None,
                tls_ms: None,
                jitter_ms: 0,
                packet_loss_pct: 100,
                stability_score: 0.0,
                rank_score: 99999.0,
                last_checked_epoch: checked_at,
                error: err,
                dpi_suspected: false,
                success_count: prev_ok,
                fail_count: prev_fail + 1,
            };
        }
    };
    drop(stream);

    // Quick second sample for jitter/stability on responsive nodes
    let mut loss_pct = 0u8;
    let mut avg_tcp = ms1;
    let jitter_ms;
    match tcp_connect_timed(addr, timeout.min(Duration::from_millis(1400))).await {
        Ok((s2, ms2)) => {
            drop(s2);
            avg_tcp = (ms1 + ms2) / 2;
            jitter_ms = ms1.abs_diff(ms2);
        }
        Err(_) => {
            loss_pct = 50;
            jitter_ms = ms1 / 2;
        }
    }

    let rank_score = compute_rank_score(node, avg_tcp, jitter_ms, loss_pct, prefer_anti_dpi);
    NodeHealth {
        alive: true,
        latency_ms: avg_tcp,
        tcp_ms: Some(avg_tcp),
        tls_ms: None,
        jitter_ms,
        packet_loss_pct: loss_pct,
        stability_score: compute_stability(jitter_ms, loss_pct, false),
        rank_score,
        last_checked_epoch: checked_at,
        error: "TCP OK (нужна E2E)".to_string(),
        dpi_suspected: false,
        success_count: prev_ok + 1,
        fail_count: prev_fail,
    }
}

pub async fn check_nodes_batch(
    mut nodes: Vec<Node>,
    concurrency: usize,
    timeout_ms: u64,
    prefer_anti_dpi: bool,
) -> Vec<Node> {
    let sem = Arc::new(Semaphore::new(concurrency.clamp(4, 96)));
    let timeout = Duration::from_millis(timeout_ms.clamp(600, 6000));

    let mut checked: Vec<Node> = stream::iter(nodes.drain(..).map(|mut node| {
        let sem = sem.clone();
        async move {
            let _permit = sem.acquire().await.ok();
            node.health = Some(check_single_node(&node, timeout, prefer_anti_dpi).await);
            node
        }
    }))
    .buffer_unordered(concurrency.clamp(4, 96))
    .collect()
    .await;

    checked.sort_by(|a, b| {
        let ha = a.health.as_ref();
        let hb = b.health.as_ref();
        let a_alive = ha.map(|h| h.alive).unwrap_or(false);
        let b_alive = hb.map(|h| h.alive).unwrap_or(false);
        match (a_alive, b_alive) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => {
                let sa = ha.map(|h| h.rank_score).unwrap_or(99999.0);
                let sb = hb.map(|h| h.rank_score).unwrap_or(99999.0);
                sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
            }
        }
    });
    checked
}

/// Stage-2 REAL end-to-end verification using a running sing-box instance with experimental.clash_api.
/// Queries `/proxies/{tag}/delay` concurrently for every node tag and updates `NodeHealth` strictly
/// from real HTTP 204 proxy responses.
pub async fn probe_clash_api_delays(
    api_base: &str,
    mut nodes: Vec<Node>,
    tag_to_id: &HashMap<String, String>,
    probe_url: &str,
    timeout_ms: u64,
    concurrency: usize,
    prefer_anti_dpi: bool,
) -> Vec<Node> {
    let encoded_url = percent_encoding::utf8_percent_encode(
        probe_url,
        percent_encoding::NON_ALPHANUMERIC,
    )
    .to_string();
    let per_req_timeout = Duration::from_millis(timeout_ms.clamp(2000, 10000) + 1500);
    let client = DIRECT_CLIENT.clone();

    let sem = Arc::new(Semaphore::new(concurrency.clamp(8, 64)));
    let base = api_base.trim_end_matches('/').to_string();
    let delay_ms_param = timeout_ms.clamp(2000, 8000);
    let checked_at = now_epoch();

    let pairs: Vec<(String, String)> = tag_to_id
        .iter()
        .map(|(tag, id)| (tag.clone(), id.clone()))
        .collect();

    let results: Vec<(String, Result<u32, String>)> = stream::iter(pairs.into_iter().map(|(tag, id)| {
        let sem = sem.clone();
        let client = client.clone();
        let url = format!("{base}/proxies/{tag}/delay?url={encoded_url}&timeout={delay_ms_param}");
        async move {
            let _permit = sem.acquire().await.ok();
            let outcome = match client.get(&url).timeout(per_req_timeout).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        match serde_json::from_str::<Value>(&body) {
                            Ok(v) => v
                                .get("delay")
                                .and_then(|d| d.as_u64())
                                .filter(|&d| d > 0)
                                .map(|d| d.min(u32::MAX as u64) as u32)
                                .ok_or_else(|| "Пустой ответ delay".to_string()),
                            Err(_) => Err("Неверный ответ API".to_string()),
                        }
                    } else {
                        let msg = serde_json::from_str::<Value>(&body)
                            .ok()
                            .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from))
                            .unwrap_or_else(|| format!("HTTP {}", status.as_u16()));
                        Err(msg.chars().take(60).collect())
                    }
                }
                Err(e) => Err(format!("API: {e}").chars().take(60).collect()),
            };
            (id, outcome)
        }
    }))
    .buffer_unordered(concurrency.clamp(8, 64))
    .collect()
    .await;

    let mut by_id: HashMap<String, Result<u32, String>> = results.into_iter().collect();

    for node in &mut nodes {
        let prev = node.health.clone().unwrap_or_default();
        if let Some(res) = by_id.remove(&node.id) {
            match res {
                Ok(delay_ms) => {
                    let rank = compute_rank_score(node, delay_ms, prev.jitter_ms, 0, prefer_anti_dpi);
                    node.health = Some(NodeHealth {
                        alive: true,
                        latency_ms: delay_ms,
                        tcp_ms: prev.tcp_ms,
                        tls_ms: Some(delay_ms),
                        jitter_ms: prev.jitter_ms,
                        packet_loss_pct: 0,
                        stability_score: compute_stability(prev.jitter_ms, 0, true),
                        rank_score: rank,
                        last_checked_epoch: checked_at,
                        error: String::new(),
                        dpi_suspected: false,
                        success_count: prev.success_count + 1,
                        fail_count: prev.fail_count,
                    });
                }
                Err(err) => {
                    let lower = err.to_ascii_lowercase();
                    let dpi = lower.contains("timeout")
                        || lower.contains("reset")
                        || lower.contains("eof")
                        || lower.contains("tls")
                        || lower.contains("handshake");
                    node.health = Some(NodeHealth {
                        alive: false,
                        latency_ms: 0,
                        tcp_ms: prev.tcp_ms,
                        tls_ms: None,
                        jitter_ms: 0,
                        packet_loss_pct: 100,
                        stability_score: 0.0,
                        rank_score: 99999.0,
                        last_checked_epoch: checked_at,
                        error: err,
                        dpi_suspected: dpi,
                        success_count: prev.success_count,
                        fail_count: prev.fail_count + 1,
                    });
                }
            }
        }
    }

    nodes.sort_by(|a, b| {
        let ha = a.health.as_ref();
        let hb = b.health.as_ref();
        let a_ok = ha.map(|h| h.alive && h.tls_ms.is_some()).unwrap_or(false);
        let b_ok = hb.map(|h| h.alive && h.tls_ms.is_some()).unwrap_or(false);
        match (a_ok, b_ok) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => {
                let sa = ha.map(|h| h.rank_score).unwrap_or(99999.0);
                let sb = hb.map(|h| h.rank_score).unwrap_or(99999.0);
                sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
            }
        }
    });
    nodes
}

/// Probes a real HTTP/HTTPS control endpoint (e.g., https://www.gstatic.com/generate_204)
/// through the local SOCKS5/HTTP tunnel to detect DPI throttling, TLS resets, or dead nodes.
pub async fn probe_through_proxy(
    proxy_url: &str,
    target_url: &str,
    timeout_ms: u64,
) -> ProxyProbeResult {
    let client = match get_or_build_proxy_client(proxy_url, timeout_ms) {
        Ok(c) => c,
        Err(e) => {
            return ProxyProbeResult {
                ok: false,
                latency_ms: 0,
                status_code: 0,
                tls_ok: false,
                dpi_suspected: false,
                error: e,
            };
        }
    };

    let start = Instant::now();
    match client.get(target_url).send().await {
        Ok(resp) => {
            let ms = start.elapsed().as_millis().min(u32::MAX as u128).max(1) as u32;
            let code = resp.status().as_u16();
            let ok = code == 204 || (200..400).contains(&code);
            ProxyProbeResult {
                ok,
                latency_ms: ms,
                status_code: code,
                tls_ok: true,
                dpi_suspected: !ok && (code == 403 || code == 451),
                error: if ok {
                    String::new()
                } else {
                    format!("HTTP {code}")
                },
            }
        }
        Err(e) => {
            let msg = e.to_string();
            let lower = msg.to_ascii_lowercase();
            let dpi = e.is_timeout()
                || lower.contains("reset")
                || lower.contains("tls")
                || lower.contains("handshake")
                || lower.contains("eof")
                || lower.contains("connection closed");
            ProxyProbeResult {
                ok: false,
                latency_ms: start.elapsed().as_millis().min(u32::MAX as u128) as u32,
                status_code: 0,
                tls_ok: !dpi,
                dpi_suspected: dpi,
                error: msg,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_uri;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn probes_local_tcp_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((_s, _)) = listener.accept().await {}
            }
        });

        let mut node = parse_uri(
            &format!("ss://{}@185.10.20.30:{port}#local", "YWVzLTEyOC1nY206cGFzcw"),
            "t",
            false,
        )
        .unwrap();
        node.host = "127.0.0.1".to_string();

        let h = check_single_node(&node, Duration::from_secs(2), true).await;
        assert!(h.alive);
        assert!(h.tcp_ms.is_some());
        assert_eq!(h.packet_loss_pct, 0);
        let _ = server.await;
    }
}
