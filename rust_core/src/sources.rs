use crate::model::{FetchReport, SourceEntry, SourceFetchResult, SourcesConfig};
use crate::parser::{deduplicate_nodes, extract_raw_uris, parse_uri};
use futures::stream::{self, StreamExt};
use std::collections::VecDeque;
use std::time::Duration;

const MAX_BODY_BYTES: usize = 8 * 1024 * 1024; // 8 MB safety cap per subscription

/// Converts GitHub blob / tree / repo URLs to raw downloadable subscription URLs when possible.
pub fn normalize_source_url(raw: &str) -> String {
    let u = raw.trim();
    if let Some(rest) = u.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.split('/').collect();
        // https://github.com/{owner}/{repo}/blob/{branch}/{path...}
        if parts.len() >= 5 && parts[2] == "blob" {
            let owner = parts[0];
            let repo = parts[1];
            let branch = parts[3];
            let file_path = parts[4..].join("/");
            return format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{file_path}");
        }
        // https://github.com/{owner}/{repo}/raw/{branch}/{path...}
        if parts.len() >= 5 && parts[2] == "raw" {
            let owner = parts[0];
            let repo = parts[1];
            let branch = parts[3];
            let file_path = parts[4..].join("/");
            return format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{file_path}");
        }
    }
    u.to_string()
}

pub fn looks_like_url(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    l.starts_with("https://") || l.starts_with("http://")
}

async fn fetch_url_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let resp = client
        .get(url)
        .header("User-Agent", "Natelefon/0.1 (Android; SingBox-Compatible)")
        .send()
        .await
        .map_err(|e| format!("Ошибка сети: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }

    if let Some(len) = resp.content_length() {
        if len as usize > MAX_BODY_BYTES {
            return Err("Подписка превышает лимит 8 МБ".to_string());
        }
    }

    let bytes = resp.bytes().await.map_err(|e| format!("Ошибка чтения: {e}"))?;
    if bytes.len() > MAX_BODY_BYTES {
        return Err("Подписка превышает лимит 8 МБ".to_string());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub async fn fetch_and_parse_all(
    config: &SourcesConfig,
    custom_input: &str,
    max_nodes: usize,
) -> FetchReport {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .connect_timeout(Duration::from_secs(6))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let mut targets: Vec<(SourceEntry, bool)> = config
        .sources
        .iter()
        .filter(|s| s.enabled && !s.url.trim().is_empty())
        .cloned()
        .map(|s| (s, false))
        .collect();

    let mut total_raw = 0usize;
    let mut parsed_ok = 0usize;
    let mut rejected = 0usize;
    let mut all_nodes = Vec::new();
    let mut source_results = Vec::new();

    // Separate custom pasted URIs vs custom subscription URLs
    let mut inline_custom_uris = Vec::new();
    for (idx, line) in custom_input.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if looks_like_url(trimmed) {
            targets.push((
                SourceEntry {
                    id: format!("custom-url-{idx}"),
                    name: "Пользовательская подписка".to_string(),
                    url: trimmed.to_string(),
                    enabled: true,
                    kind: "custom".to_string(),
                    note: String::new(),
                },
                true,
            ));
        } else {
            inline_custom_uris.push(trimmed.to_string());
        }
    }

    if !inline_custom_uris.is_empty() {
        let extracted = extract_raw_uris(&inline_custom_uris.join("\n"));
        total_raw += extracted.len();
        let mut custom_ok = 0usize;
        for raw in extracted {
            if let Some(node) = parse_uri(&raw, "custom", true) {
                parsed_ok += 1;
                custom_ok += 1;
                all_nodes.push(node);
            } else {
                rejected += 1;
            }
        }
        source_results.push(SourceFetchResult {
            source_id: "custom-inline".to_string(),
            name: "Свои ссылки".to_string(),
            url: "inline".to_string(),
            resolved_url: "inline".to_string(),
            ok: custom_ok > 0,
            found: custom_ok,
            error: if custom_ok == 0 {
                "Не удалось распознать ссылки".to_string()
            } else {
                String::new()
            },
        });
    }

    let fetched: Vec<(SourceFetchResult, Vec<crate::model::Node>, usize, usize)> =
        stream::iter(targets.into_iter().map(|(src, is_custom)| {
            let client = client.clone();
            async move {
                let resolved = normalize_source_url(&src.url);
                match fetch_url_text(&client, &resolved).await {
                    Ok(body) => {
                        let raw_uris = extract_raw_uris(&body);
                        let raw_count = raw_uris.len();
                        let mut nodes = Vec::with_capacity(raw_count);
                        let mut bad = 0usize;
                        for raw in raw_uris {
                            if let Some(node) = parse_uri(&raw, &src.id, is_custom) {
                                nodes.push(node);
                            } else {
                                bad += 1;
                            }
                        }
                        let ok_count = nodes.len();
                        (
                            SourceFetchResult {
                                source_id: src.id,
                                name: src.name,
                                url: src.url,
                                resolved_url: resolved,
                                ok: ok_count > 0,
                                found: ok_count,
                                error: if ok_count == 0 {
                                    "Подходящие конфиги не найдены".to_string()
                                } else {
                                    String::new()
                                },
                            },
                            nodes,
                            raw_count,
                            bad,
                        )
                    }
                    Err(err) => (
                        SourceFetchResult {
                            source_id: src.id,
                            name: src.name,
                            url: src.url,
                            resolved_url: resolved,
                            ok: false,
                            found: 0,
                            error: err,
                        },
                        Vec::new(),
                        0,
                        0,
                    ),
                }
            }
        }))
        .buffer_unordered(6)
        .collect()
        .await;

    for (res, nodes, raw_cnt, bad_cnt) in fetched {
        total_raw += raw_cnt;
        parsed_ok += nodes.len();
        rejected += bad_cnt;
        all_nodes.extend(nodes);
        source_results.push(res);
    }

    let (mut deduped, duplicates_removed) = deduplicate_nodes(all_nodes);

    // Filter out transports that standard sing-box cannot dial (xhttp/splithttp) so probe slots go to working nodes
    deduped.retain(|n| {
        n.is_custom || !matches!(n.transport.as_str(), "xhttp" | "splithttp")
    });

    // Stratified cap across protocols so HY2/Reality never evict all VMess/SS/Trojan candidates
    if max_nodes > 0 && deduped.len() > max_nodes {
        let mut custom: Vec<crate::model::Node> = Vec::new();
        let mut vless_reality: Vec<crate::model::Node> = Vec::new();
        let mut vless_other: Vec<crate::model::Node> = Vec::new();
        let mut hy2: Vec<crate::model::Node> = Vec::new();
        let mut ss: Vec<crate::model::Node> = Vec::new();
        let mut trojan: Vec<crate::model::Node> = Vec::new();
        let mut vmess: Vec<crate::model::Node> = Vec::new();
        let mut wg: Vec<crate::model::Node> = Vec::new();

        for n in deduped {
            if n.is_custom {
                custom.push(n);
            } else {
                match n.protocol {
                    crate::model::Protocol::Vless if n.is_reality() => vless_reality.push(n),
                    crate::model::Protocol::Vless => vless_other.push(n),
                    crate::model::Protocol::Hysteria2 => hy2.push(n),
                    crate::model::Protocol::Shadowsocks => ss.push(n),
                    crate::model::Protocol::Trojan => trojan.push(n),
                    crate::model::Protocol::Vmess => vmess.push(n),
                    crate::model::Protocol::Wireguard => wg.push(n),
                }
            }
        }

        // Prioritize resilient ports inside each bucket
        let sort_ports = |bucket: &mut Vec<crate::model::Node>| {
            bucket.sort_by_key(|n| {
                (
                    !n.is_ss2022(),
                    !matches!(n.port, 443 | 8443 | 2053 | 2083 | 2087 | 2096),
                )
            });
        };
        sort_ports(&mut vless_reality);
        sort_ports(&mut vless_other);
        sort_ports(&mut hy2);
        sort_ports(&mut ss);
        sort_ports(&mut trojan);
        sort_ports(&mut vmess);

        let mut picked = Vec::with_capacity(max_nodes);
        picked.extend(custom);

        // Round-robin pick from every protocol bucket without unnecessary cloning
        let mut buckets: Vec<VecDeque<crate::model::Node>> = vec![
            vless_reality.into(),
            ss.into(),
            trojan.into(),
            vmess.into(),
            vless_other.into(),
            hy2.into(),
            wg.into(),
        ];
        while picked.len() < max_nodes {
            let mut progressed = false;
            for b in &mut buckets {
                if picked.len() >= max_nodes {
                    break;
                }
                if let Some(node) = b.pop_front() {
                    picked.push(node);
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
        deduped = picked;
    }

    FetchReport {
        total_raw,
        parsed_ok,
        rejected,
        duplicates_removed,
        source_results,
        nodes: deduped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_github_blob_url() {
        assert_eq!(
            normalize_source_url("https://github.com/user/repo/blob/main/dir/sub.txt"),
            "https://raw.githubusercontent.com/user/repo/main/dir/sub.txt"
        );
        assert_eq!(
            normalize_source_url("https://raw.githubusercontent.com/a/b/main/x.txt"),
            "https://raw.githubusercontent.com/a/b/main/x.txt"
        );
    }
}
