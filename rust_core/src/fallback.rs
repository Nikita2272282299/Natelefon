use crate::model::{DpiStrategy, FallbackPlan, Node};
use std::collections::HashSet;

fn strategy_dns(s: DpiStrategy) -> &'static str {
    match s {
        DpiStrategy::Standard => "doh_cloudflare",
        DpiStrategy::TlsFragment => "doh_cloudflare",
        DpiStrategy::AltDns => "doh_quad9",
        DpiStrategy::AltPort => "dot_google",
        DpiStrategy::RealityOrQuic => "doh_cloudflare",
        DpiStrategy::MaxBypass => "doh_quad9",
    }
}

fn attempt_key(node_id: &str, strategy: DpiStrategy, port: u16) -> String {
    format!("{node_id}|{}|{port}", strategy.as_str())
}

/// Selects the next fallback when a connection degrades or fails E2E verification.
/// Order:
/// 1) Try one strategy adjustment on the current node (e.g., standard <-> tls_fragment / max_bypass).
/// 2) Immediately prefer other E2E-verified healthy nodes (prioritizing Reality / QUIC / SS-2022).
/// 3) Only if no alternative nodes remain, try alternate resilient ports (443, 8443, 2053, ...) on current node.
pub fn pick_next_fallback(
    nodes: &[Node],
    current_node_id: &str,
    current_strategy: DpiStrategy,
    tried_keys: &HashSet<String>,
    fallback_ports: &[u16],
    reason: &str,
) -> FallbackPlan {
    let reason_clean = if reason.trim().is_empty() {
        "Обнаружена деградация или блокировка трафика".to_string()
    } else {
        reason.trim().to_string()
    };

    // 1. One smart strategy tweak on the current node (if it actually passed E2E check earlier)
    if let Some(current) = nodes.iter().find(|n| n.id == current_node_id) {
        let was_e2e_ok = current
            .health
            .as_ref()
            .map(|h| h.alive && h.tls_ms.is_some())
            .unwrap_or(false);

        if was_e2e_ok {
            let tweaks: &[DpiStrategy] = match current_strategy {
                DpiStrategy::Standard => &[DpiStrategy::TlsFragment, DpiStrategy::AltDns],
                DpiStrategy::TlsFragment => &[DpiStrategy::Standard, DpiStrategy::AltDns],
                DpiStrategy::AltDns => &[DpiStrategy::MaxBypass, DpiStrategy::Standard],
                DpiStrategy::RealityOrQuic => &[DpiStrategy::AltDns, DpiStrategy::Standard],
                DpiStrategy::MaxBypass => &[DpiStrategy::Standard],
                DpiStrategy::AltPort => &[DpiStrategy::TlsFragment],
            };
            for &strat in tweaks {
                let key = attempt_key(&current.id, strat, current.port);
                if !tried_keys.contains(&key) {
                    return FallbackPlan {
                        found: true,
                        node_id: current.id.clone(),
                        node_name: current.name.clone(),
                        strategy: strat,
                        strategy_label: strat.label_ru().to_string(),
                        override_port: 0,
                        dns_mode: strategy_dns(strat).to_string(),
                        key,
                        reason_ru: format!("{reason_clean} → стратегия «{}»", strat.label_ru()),
                    };
                }
            }
        }
    }

    // 2. Switch to the best untried alternative node (E2E-verified first, then anti-DPI, then lowest rank_score)
    let mut candidates: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.id != current_node_id)
        .filter(|n| n.health.as_ref().map(|h| h.alive).unwrap_or(true))
        .collect();

    candidates.sort_by(|a, b| {
        let a_e2e = a.health.as_ref().map(|h| h.tls_ms.is_some()).unwrap_or(false);
        let b_e2e = b.health.as_ref().map(|h| h.tls_ms.is_some()).unwrap_or(false);
        match (a_e2e, b_e2e) {
            (true, false) => return std::cmp::Ordering::Less,
            (false, true) => return std::cmp::Ordering::Greater,
            _ => {}
        }
        let sa = a.health.as_ref().map(|h| h.rank_score).unwrap_or(9999.0);
        let sb = b.health.as_ref().map(|h| h.rank_score).unwrap_or(9999.0);
        sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
    });

    for cand in candidates {
        let target_strat = if cand.is_anti_dpi_preferred() {
            DpiStrategy::RealityOrQuic
        } else {
            DpiStrategy::Standard
        };
        let key = attempt_key(&cand.id, target_strat, cand.port);
        if !tried_keys.contains(&key) {
            return FallbackPlan {
                found: true,
                node_id: cand.id.clone(),
                node_name: cand.name.clone(),
                strategy: target_strat,
                strategy_label: target_strat.label_ru().to_string(),
                override_port: 0,
                dns_mode: strategy_dns(target_strat).to_string(),
                key,
                reason_ru: format!(
                    "{reason_clean} → переход на «{}» ({})",
                    cand.name,
                    cand.protocol.display_name()
                ),
            };
        }
    }

    // 3. Last resort: alternate resilient ports on the current node
    if let Some(current) = nodes.iter().find(|n| n.id == current_node_id) {
        if current.protocol != crate::model::Protocol::Wireguard {
            for &port in fallback_ports {
                if port == current.port {
                    continue;
                }
                let key = attempt_key(&current.id, DpiStrategy::AltPort, port);
                if !tried_keys.contains(&key) {
                    return FallbackPlan {
                        found: true,
                        node_id: current.id.clone(),
                        node_name: current.name.clone(),
                        strategy: DpiStrategy::AltPort,
                        strategy_label: format!("Порт {port}"),
                        override_port: port,
                        dns_mode: "doh_quad9".to_string(),
                        key,
                        reason_ru: format!("{reason_clean} → резервный порт {port}"),
                    };
                }
            }
        }
    }

    FallbackPlan {
        found: false,
        node_id: String::new(),
        node_name: String::new(),
        strategy: DpiStrategy::MaxBypass,
        strategy_label: DpiStrategy::MaxBypass.label_ru().to_string(),
        override_port: 0,
        dns_mode: "doh_quad9".to_string(),
        key: String::new(),
        reason_ru: "Все доступные ноды и методы обхода уже испробованы".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NodeHealth;
    use crate::parser::parse_uri;

    #[test]
    fn switches_strategy_then_best_node_then_alt_port() {
        let mut n1 = parse_uri(
            "trojan://pw@185.10.20.30:443?sni=a.example.org#NormalTrojan",
            "s1",
            false,
        )
        .unwrap();
        n1.health = Some(NodeHealth {
            alive: true,
            latency_ms: 80,
            tls_ms: Some(80),
            rank_score: 80.0,
            ..Default::default()
        });
        let mut n2 = parse_uri(
            "vless://11111111-2222-3333-4444-555555555555@198.51.100.9:443?security=reality&sni=www.microsoft.com&pbk=KEY123&type=tcp#RealityNode",
            "s1",
            false,
        )
        .unwrap();
        n2.health = Some(NodeHealth {
            alive: true,
            latency_ms: 110,
            tls_ms: Some(110),
            rank_score: 95.0,
            ..Default::default()
        });

        let nodes = vec![n1.clone(), n2.clone()];
        let mut tried = HashSet::new();
        tried.insert(attempt_key(&n1.id, DpiStrategy::Standard, n1.port));

        let p1 = pick_next_fallback(&nodes, &n1.id, DpiStrategy::Standard, &tried, &[443, 8443], "TLS timeout");
        assert!(p1.found);
        assert_eq!(p1.node_id, n1.id);
        assert_eq!(p1.strategy, DpiStrategy::TlsFragment);
        tried.insert(p1.key);

        let p2 = pick_next_fallback(&nodes, &n1.id, p1.strategy, &tried, &[443, 8443], "TLS timeout");
        assert_eq!(p2.strategy, DpiStrategy::AltDns);
        tried.insert(p2.key);

        let p3 = pick_next_fallback(&nodes, &n1.id, p2.strategy, &tried, &[443, 8443], "TLS timeout");
        assert_eq!(p3.strategy, DpiStrategy::MaxBypass);
        tried.insert(p3.key);

        let p4 = pick_next_fallback(&nodes, &n1.id, p3.strategy, &tried, &[443, 8443], "TLS timeout");
        assert_eq!(p4.node_id, n2.id);
        assert_eq!(p4.strategy, DpiStrategy::RealityOrQuic);
        tried.insert(p4.key);

        let p5 = pick_next_fallback(&nodes, &n1.id, p3.strategy, &tried, &[443, 8443], "TLS timeout");
        assert_eq!(p5.strategy, DpiStrategy::AltPort);
        assert_eq!(p5.override_port, 8443);
    }
}
