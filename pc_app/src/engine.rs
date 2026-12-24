use crate::proxy::{self, SavedProxyState};
use natelefon_core::cache::CacheStore;
use natelefon_core::config_gen::{build_probe_config, build_sing_box_config, ConfigOptions};
use natelefon_core::fallback::pick_next_fallback;
use natelefon_core::health::{check_nodes_batch, probe_clash_api_delays, probe_through_proxy};
use natelefon_core::model::{DpiStrategy, Node, SourcesConfig};
use natelefon_core::parser::parse_uri;
use natelefon_core::sources::fetch_and_parse_all;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const SOCKS_PORT: u16 = 10808;
pub const HTTP_PORT: u16 = 10809;
const PROBE_API_PORT: u16 = 19094;
const PROBE_SOCKS_PORT: u16 = 19894;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcSettings {
    pub bypass_mode: String,
    pub dns_mode: String,
    pub custom_dns: String,
    pub auto_reconnect: bool,
    pub strict_safe_mode: bool,
    pub hide_insecure_nodes: bool,
    pub use_system_proxy: bool,
    pub custom_links: String,
    pub max_nodes: usize,
    pub concurrency: usize,
}

impl Default for PcSettings {
    fn default() -> Self {
        Self {
            bypass_mode: "auto".to_string(),
            dns_mode: "doh_cloudflare".to_string(),
            custom_dns: String::new(),
            auto_reconnect: true,
            strict_safe_mode: true,
            hide_insecure_nodes: false,
            use_system_proxy: true,
            custom_links: String::new(),
            max_nodes: 600,
            concurrency: 64,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogLine {
    pub ts: String,
    pub level: String,
    pub msg: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeSnapshot {
    pub status: String,
    pub status_message: String,
    pub active_node_id: String,
    pub active_node_name: String,
    pub active_protocol: String,
    pub active_endpoint: String,
    pub active_strategy: String,
    pub ping_ms: Option<u32>,
    pub failover_count: u32,
    pub system_proxy_enabled: bool,
    pub scanning: bool,
    pub sing_box_path: String,
    pub data_dir: String,
    pub nodes_total: usize,
    pub nodes_working: usize,
}

struct InnerState {
    settings: PcSettings,
    sources: SourcesConfig,
    nodes: Vec<Node>,
    logs: Vec<LogLine>,
    status: String,
    status_message: String,
    active_node: Option<Node>,
    active_strategy: DpiStrategy,
    active_port: u16,
    ping_ms: Option<u32>,
    failover_count: u32,
    scanning: bool,
    sing_box: Option<Child>,
    saved_proxy: SavedProxyState,
    tried_keys: HashSet<String>,
    watchdog_stop: Option<tokio::sync::watch::Sender<bool>>,
}

pub struct AppController {
    pub data_dir: PathBuf,
    pub store: CacheStore,
    pub sing_box_path: Option<PathBuf>,
    inner: Mutex<InnerState>,
}

fn timestamp_hms() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let s = secs % 86400;
    format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

pub fn find_sing_box() -> Option<PathBuf> {
    let bin_name = if cfg!(target_os = "windows") {
        "sing-box.exe"
    } else {
        "sing-box"
    };
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(bin_name));
            candidates.push(dir.join("bin").join(bin_name));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(bin_name));
        candidates.push(cwd.join("third_party").join("_sb_win").join("sing-box-1.14.11-windows-amd64").join(bin_name));
        candidates.push(cwd.join("dist").join("pc").join(bin_name));
    }
    candidates.push(PathBuf::from(r"d:\my-project\Natelefon\third_party\_sb_win\sing-box-1.14.11-windows-amd64\sing-box.exe"));

    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    None
}

pub fn resolve_data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let local = dir.join("data");
            if local.exists() {
                return local;
            }
        }
    }
    #[cfg(target_os = "windows")]
    if let Ok(app) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(app).join("Natelefon");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".natelefon");
    }
    PathBuf::from("./data")
}

fn load_initial_sources(store: &CacheStore) -> SourcesConfig {
    let existing = store.dir.join("sources.json");
    if existing.is_file() {
        if let Ok(s) = std::fs::read_to_string(&existing) {
            if let Ok(cfg) = serde_json::from_str::<SourcesConfig>(&s) {
                return cfg;
            }
        }
    }
    // Check bundled sources.json next to exe or repo root
    let mut cands = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("sources.json"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        cands.push(cwd.join("sources.json"));
    }
    for c in cands {
        if let Ok(s) = std::fs::read_to_string(&c) {
            if let Ok(cfg) = serde_json::from_str::<SourcesConfig>(&s) {
                let _ = store.save_sources(&cfg);
                return cfg;
            }
        }
    }
    let def = SourcesConfig::default();
    let _ = store.save_sources(&def);
    def
}

fn spawn_sing_box(bin: &Path, cfg_path: &Path, work_dir: &Path) -> Result<Child, String> {
    let mut cmd = Command::new(bin);
    cmd.args(["run", "-c", &cfg_path.to_string_lossy()])
        .current_dir(work_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.spawn().map_err(|e| format!("Ошибка запуска sing-box: {e}"))
}

async fn wait_local_port(port: u16, timeout_ms: u64) -> bool {
    let addr = format!("127.0.0.1:{port}");
    let deadline = tokio::time::Instant::now() + Duration::from_millis(timeout_ms);
    while tokio::time::Instant::now() < deadline {
        if TcpStream::connect_timeout(&addr.parse().unwrap(), Duration::from_millis(180)).is_ok() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

fn push_log(inner: &mut InnerState, level: &str, msg: impl Into<String>) {
    let m = msg.into();
    inner.logs.push(LogLine {
        ts: timestamp_hms(),
        level: level.to_string(),
        msg: m,
    });
    if inner.logs.len() > 250 {
        let excess = inner.logs.len() - 250;
        inner.logs.drain(0..excess);
    }
}

impl AppController {
    pub fn new() -> Arc<Self> {
        let data_dir = resolve_data_dir();
        let store = CacheStore::new(&data_dir);
        let _ = store.ensure_dir();
        let sources = load_initial_sources(&store);
        let nodes = store.load_nodes();
        let settings = std::fs::read_to_string(data_dir.join("pc_settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<PcSettings>(&s).ok())
            .unwrap_or_default();
        let sing_box_path = find_sing_box();

        let mut inner = InnerState {
            settings,
            sources,
            nodes,
            logs: Vec::new(),
            status: "disconnected".to_string(),
            status_message: "Готово к поиску и подключению".to_string(),
            active_node: None,
            active_strategy: DpiStrategy::TlsFragment,
            active_port: 0,
            ping_ms: None,
            failover_count: 0,
            scanning: false,
            sing_box: None,
            saved_proxy: SavedProxyState::default(),
            tried_keys: HashSet::new(),
            watchdog_stop: None,
        };
        if let Some(ref p) = sing_box_path {
            push_log(&mut inner, "ok", format!("sing-box найден: {}", p.display()));
        } else {
            push_log(&mut inner, "error", "sing-box не найден — положите sing-box.exe рядом с программой");
        }
        if !inner.nodes.is_empty() {
            let total = inner.nodes.len();
            let w = inner.nodes.iter().filter(|n| n.health.as_ref().map(|h| h.alive && h.tls_ms.is_some()).unwrap_or(false)).count();
            let msg = format!("Кэш загружен: {total} нод (E2E рабочих: {w})");
            push_log(&mut inner, "info", msg);
        }

        Arc::new(Self {
            data_dir,
            store,
            sing_box_path,
            inner: Mutex::new(inner),
        })
    }

    pub async fn snapshot(&self) -> RuntimeSnapshot {
        let g = self.inner.lock().await;
        let working = g
            .nodes
            .iter()
            .filter(|n| n.health.as_ref().map(|h| h.alive && h.tls_ms.is_some()).unwrap_or(false))
            .count();
        RuntimeSnapshot {
            status: g.status.clone(),
            status_message: g.status_message.clone(),
            active_node_id: g.active_node.as_ref().map(|n| n.id.clone()).unwrap_or_default(),
            active_node_name: g.active_node.as_ref().map(|n| n.name.clone()).unwrap_or_default(),
            active_protocol: g.active_node.as_ref().map(|n| n.protocol.display_name().to_string()).unwrap_or_default(),
            active_endpoint: g.active_node.as_ref().map(|n| format!("{}:{}", n.host, if g.active_port > 0 { g.active_port } else { n.port })).unwrap_or_default(),
            active_strategy: g.active_strategy.label_ru().to_string(),
            ping_ms: g.ping_ms,
            failover_count: g.failover_count,
            system_proxy_enabled: g.saved_proxy.active,
            scanning: g.scanning,
            sing_box_path: self.sing_box_path.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            data_dir: self.data_dir.display().to_string(),
            nodes_total: g.nodes.len(),
            nodes_working: working,
        }
    }

    pub async fn get_nodes(&self) -> Vec<Node> {
        self.inner.lock().await.nodes.clone()
    }

    pub async fn get_logs(&self) -> Vec<LogLine> {
        self.inner.lock().await.logs.clone()
    }

    pub async fn clear_logs(&self) {
        self.inner.lock().await.logs.clear();
    }

    pub async fn get_settings(&self) -> PcSettings {
        self.inner.lock().await.settings.clone()
    }

    pub async fn save_settings(&self, s: PcSettings) {
        let mut g = self.inner.lock().await;
        g.settings = s.clone();
        if let Ok(json) = serde_json::to_string_pretty(&s) {
            let _ = std::fs::write(self.data_dir.join("pc_settings.json"), json);
        }
        push_log(&mut g, "info", "Настройки сохранены");
    }

    pub async fn get_sources(&self) -> SourcesConfig {
        self.inner.lock().await.sources.clone()
    }

    pub async fn save_sources(&self, cfg: SourcesConfig) -> Result<(), String> {
        self.store.save_sources(&cfg)?;
        let mut g = self.inner.lock().await;
        g.sources = cfg;
        push_log(&mut g, "ok", "sources.json сохранён");
        Ok(())
    }

    pub async fn add_custom_uri(&self, uri: &str) -> Result<Node, String> {
        let node = parse_uri(uri, "custom", true).ok_or_else(|| "Не удалось разобрать ссылку".to_string())?;
        let mut g = self.inner.lock().await;
        if !g.nodes.iter().any(|n| n.id == node.id) {
            g.nodes.insert(0, node.clone());
            let _ = self.store.save_nodes(&g.nodes);
        }
        push_log(&mut g, "ok", format!("Добавлена своя нода: «{}» ({})", node.name, node.protocol.display_name()));
        Ok(node)
    }

    pub async fn scan_nodes(&self) -> Result<(usize, usize), String> {
        let sb_bin = self.sing_box_path.clone().ok_or_else(|| "sing-box.exe не найден".to_string())?;
        let (sources, settings, prev_custom) = {
            let mut g = self.inner.lock().await;
            if g.scanning {
                return Err("Сканирование уже выполняется".to_string());
            }
            g.scanning = true;
            g.status_message = "Загрузка подписок...".to_string();
            push_log(&mut g, "info", "Запуск поиска и 2-этапной проверки нод...");
            let custom: Vec<Node> = g.nodes.iter().filter(|n| n.is_custom).cloned().collect();
            (g.sources.clone(), g.settings.clone(), custom)
        };

        let report = fetch_and_parse_all(&sources, &settings.custom_links, settings.max_nodes).await;
        {
            let mut g = self.inner.lock().await;
            push_log(&mut g, "info", format!("Подписки: всего {}, валидных {}, дублей удалено {}", report.total_raw, report.parsed_ok, report.duplicates_removed));
            g.status_message = format!("Этап 1/2: TCP/UDP проверка {} нод...", report.nodes.len());
        }

        let mut merged = prev_custom;
        for n in report.nodes {
            if !merged.iter().any(|x| x.id == n.id) {
                merged.push(n);
            }
        }
        if settings.hide_insecure_nodes {
            merged.retain(|n| !(n.allow_insecure && !n.is_reality()));
        }

        let stage1 = check_nodes_batch(merged, settings.concurrency.clamp(8, 96), 1600, settings.bypass_mode != "standard").await;
        let reachable: Vec<Node> = stage1.iter().filter(|n| n.health.as_ref().map(|h| h.alive).unwrap_or(false)).take(360).cloned().collect();
        let rest: Vec<Node> = stage1.into_iter().filter(|n| !reachable.iter().any(|r| r.id == n.id)).collect();

        {
            let mut g = self.inner.lock().await;
            push_log(&mut g, "info", format!("Этап 1 (TCP/UDP): доступно {}", reachable.len()));
            g.status_message = format!("Этап 2/2: HTTP 204 тест {} нод через sing-box...", reachable.len());
        }

        let (probe_json, tag_map) = build_probe_config(&reachable, PROBE_API_PORT, PROBE_SOCKS_PORT);
        let probe_path = self.data_dir.join("sing-box-probe.json");
        std::fs::write(&probe_path, &probe_json).map_err(|e| e.to_string())?;

        let verified = if !tag_map.is_empty() {
            let mut proc = spawn_sing_box(&sb_bin, &probe_path, &self.data_dir)?;
            let ready = wait_local_port(PROBE_API_PORT, 5000).await;
            let res = if ready {
                let probe_url = sources
                    .probe_urls
                    .first()
                    .map(|s| s.as_str())
                    .unwrap_or("https://www.gstatic.com/generate_204");
                probe_clash_api_delays(
                    &format!("http://127.0.0.1:{PROBE_API_PORT}"),
                    reachable,
                    &tag_map,
                    probe_url,
                    4000,
                    48,
                    settings.bypass_mode != "standard",
                )
                .await
            } else {
                reachable
            };
            let _ = proc.kill();
            let _ = proc.wait();
            res
        } else {
            reachable
        };

        let working_count = verified.iter().filter(|n| n.health.as_ref().map(|h| h.alive && h.tls_ms.is_some()).unwrap_or(false)).count();
        let mut final_list = verified;
        final_list.extend(rest);
        let total = final_list.len();
        let _ = self.store.save_nodes(&final_list);

        {
            let mut g = self.inner.lock().await;
            g.nodes = final_list;
            g.scanning = false;
            let msg = format!("E2E проверено: {working_count} рабочих из {total}");
            g.status_message = msg.clone();
            push_log(&mut g, if working_count > 0 { "ok" } else { "warn" }, msg);
        }

        Ok((working_count, total))
    }

    async fn verify_active_proxy(&self) -> Option<u32> {
        let urls = {
            let g = self.inner.lock().await;
            if g.sources.probe_urls.is_empty() {
                vec![
                    "https://www.gstatic.com/generate_204".to_string(),
                    "https://cp.cloudflare.com/generate_204".to_string(),
                ]
            } else {
                g.sources.probe_urls.clone()
            }
        };
        let proxy_url = format!("socks5://127.0.0.1:{SOCKS_PORT}");
        for url in urls.iter().take(2) {
            let res = probe_through_proxy(&proxy_url, url, 4500).await;
            if res.ok {
                return Some(res.latency_ms);
            }
        }
        None
    }

    async fn launch_sing_box_for(&self, node: &Node, strategy: DpiStrategy, override_port: u16) -> Result<(), String> {
        let sb_bin = self.sing_box_path.clone().ok_or_else(|| "sing-box.exe не найден".to_string())?;
        let settings = self.inner.lock().await.settings.clone();

        // Stop existing sing-box first
        {
            let mut g = self.inner.lock().await;
            if let Some(mut c) = g.sing_box.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }

        let opts = ConfigOptions {
            strategy,
            dns_mode: settings.dns_mode,
            custom_dns: settings.custom_dns,
            override_port,
            socks_port: SOCKS_PORT,
            http_port: HTTP_PORT,
            use_fake_ip: false,
            strict_safe_mode: settings.strict_safe_mode,
        };
        let cfg_json = build_sing_box_config(node, &opts)?;
        let cfg_path = self.data_dir.join("sing-box-active.json");
        std::fs::write(&cfg_path, &cfg_json).map_err(|e| e.to_string())?;

        let child = spawn_sing_box(&sb_bin, &cfg_path, &self.data_dir)?;
        {
            let mut g = self.inner.lock().await;
            g.sing_box = Some(child);
        }

        if !wait_local_port(SOCKS_PORT, 4500).await {
            let mut g = self.inner.lock().await;
            if let Some(mut c) = g.sing_box.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            return Err(format!("sing-box не открыл порт {SOCKS_PORT}"));
        }
        Ok(())
    }

    pub async fn connect(self: &Arc<Self>, requested_node_id: Option<&str>) -> Result<(), String> {
        let first_node = {
            let g = self.inner.lock().await;
            let pool: Vec<&Node> = g
                .nodes
                .iter()
                .filter(|n| !g.settings.hide_insecure_nodes || !(n.allow_insecure && !n.is_reality()))
                .collect();
            if let Some(id) = requested_node_id.filter(|s| !s.is_empty()) {
                pool.iter().copied().find(|n| n.id == id).cloned()
            } else {
                pool.iter()
                    .copied()
                    .find(|n| n.health.as_ref().map(|h| h.alive && h.tls_ms.is_some()).unwrap_or(false))
                    .or_else(|| pool.iter().copied().find(|n| n.health.as_ref().map(|h| h.alive).unwrap_or(false)))
                    .cloned()
            }
        };

        let node = match first_node {
            Some(n) => n,
            None => {
                let (working, _) = self.scan_nodes().await?;
                if working == 0 {
                    return Err("Рабочие ноды не найдены. Добавьте свои ссылки или обновите позже.".to_string());
                }
                let g = self.inner.lock().await;
                g.nodes
                    .iter()
                    .find(|n| n.health.as_ref().map(|h| h.alive && h.tls_ms.is_some()).unwrap_or(false))
                    .cloned()
                    .ok_or_else(|| "Рабочая нода не найдена".to_string())?
            }
        };

        let strat = {
            let mut g = self.inner.lock().await;
            g.status = "connecting".to_string();
            g.failover_count = 0;
            g.tried_keys.clear();
            let s = if g.settings.bypass_mode == "auto" {
                if node.is_anti_dpi_preferred() {
                    DpiStrategy::RealityOrQuic
                } else {
                    DpiStrategy::Standard
                }
            } else {
                DpiStrategy::from_str_lossy(&g.settings.bypass_mode)
            };
            g.tried_keys.insert(format!("{}|{}|{}", node.id, s.as_str(), node.port));
            g.status_message = format!("Подключение к «{}»...", node.name);
            s
        };

        let mut connected_node = node.clone();
        let mut connected_strat = strat;
        let mut connected_port = node.port;
        let ping = if self.launch_sing_box_for(&node, strat, 0).await.is_ok() {
            self.verify_active_proxy().await
        } else {
            None
        };

        let final_ping = match ping {
            Some(p) => p,
            None => match self.try_fallback("Нет HTTP 204 ответа").await {
                Some((n, s, port, p)) => {
                    connected_node = n;
                    connected_strat = s;
                    connected_port = port;
                    p
                }
                None => {
                    self.disconnect().await;
                    let mut g = self.inner.lock().await;
                    g.status = "error".to_string();
                    g.status_message = "Не удалось найти рабочую ноду".to_string();
                    return Err(g.status_message.clone());
                }
            },
        };

        let use_sys = self.inner.lock().await.settings.use_system_proxy;
        {
            let mut g = self.inner.lock().await;
            if use_sys {
                match proxy::enable_system_proxy(HTTP_PORT) {
                    Ok(saved) => {
                        g.saved_proxy = saved;
                        push_log(&mut g, "ok", format!("Системный прокси Windows включён: 127.0.0.1:{HTTP_PORT} (LAN в обходе)"));
                    }
                    Err(e) => push_log(&mut g, "warn", e),
                }
            }
            g.active_node = Some(connected_node.clone());
            g.active_strategy = connected_strat;
            g.active_port = connected_port;
            g.ping_ms = Some(final_ping);
            g.status = "connected".to_string();
            g.status_message = format!("Подключено · {final_ping} мс · {}", connected_strat.label_ru());
            push_log(
                &mut g,
                "ok",
                format!("HTTP 204 OK: «{}» ({}) · {} мс · {}", connected_node.name, connected_node.protocol.display_name(), final_ping, connected_strat.label_ru()),
            );
        }

        self.start_watchdog();
        Ok(())
    }

    async fn try_fallback(&self, reason: &str) -> Option<(Node, DpiStrategy, u16, u32)> {
        for _ in 0..6 {
            let (nodes, cur_id, cur_strat, tried, ports) = {
                let mut g = self.inner.lock().await;
                let id = g.active_node.as_ref().map(|n| n.id.clone()).unwrap_or_default();
                g.status = "reconnecting".to_string();
                g.status_message = "Обход глушилок: подбор резерва...".to_string();
                (g.nodes.clone(), id, g.active_strategy, g.tried_keys.clone(), g.sources.fallback_ports.clone())
            };

            let plan = pick_next_fallback(&nodes, &cur_id, cur_strat, &tried, &ports, reason);
            if !plan.found {
                let mut g = self.inner.lock().await;
                push_log(&mut g, "warn", plan.reason_ru);
                return None;
            }
            let next_node = nodes.iter().find(|n| n.id == plan.node_id)?.clone();
            {
                let mut g = self.inner.lock().await;
                g.tried_keys.insert(plan.key.clone());
                g.failover_count += 1;
                let msg = format!("Fallback #{}: {}", g.failover_count, plan.reason_ru);
                push_log(&mut g, "warn", msg);
            }
            if self.launch_sing_box_for(&next_node, plan.strategy, plan.override_port).await.is_ok() {
                if let Some(p) = self.verify_active_proxy().await {
                    let eff_port = if plan.override_port > 0 { plan.override_port } else { next_node.port };
                    let mut g = self.inner.lock().await;
                    g.active_node = Some(next_node.clone());
                    g.active_strategy = plan.strategy;
                    g.active_port = eff_port;
                    g.ping_ms = Some(p);
                    g.status = "connected".to_string();
                    g.status_message = format!("Переключено: {} · {p} мс", plan.strategy_label);
                    push_log(&mut g, "ok", format!("Сработал обход: «{}» · {p} мс", next_node.name));
                    return Some((next_node, plan.strategy, eff_port, p));
                }
            }
        }
        None
    }

    pub async fn next_node(self: &Arc<Self>) -> Result<(), String> {
        self.try_fallback("Переключение вручную")
            .await
            .map(|_| ())
            .ok_or_else(|| "Не найдена другая рабочая нода".to_string())
    }

    fn start_watchdog(self: &Arc<Self>) {
        let ctrl = self.clone();
        tokio::spawn(async move {
            let (tx, mut rx) = tokio::sync::watch::channel(false);
            {
                let mut g = ctrl.inner.lock().await;
                if let Some(old) = g.watchdog_stop.replace(tx) {
                    let _ = old.send(true);
                }
            }
            let mut fails = 0u32;
            let mut healthy = 0u32;
            loop {
                let wait = if healthy >= 3 { 25 } else { 12 };
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(wait)) => {},
                    _ = rx.changed() => { break; }
                }
                if *rx.borrow() {
                    break;
                }
                let (connected, auto_rec) = {
                    let g = ctrl.inner.lock().await;
                    (g.status == "connected", g.settings.auto_reconnect)
                };
                if !connected {
                    break;
                }
                match ctrl.verify_active_proxy().await {
                    Some(ms) => {
                        fails = 0;
                        healthy += 1;
                        let mut g = ctrl.inner.lock().await;
                        g.ping_ms = Some(ms);
                        g.status_message = format!("Подключено · {ms} мс · {}", g.active_strategy.label_ru());
                    }
                    None => {
                        healthy = 0;
                        fails += 1;
                        let mut g = ctrl.inner.lock().await;
                        g.ping_ms = None;
                        push_log(&mut g, "warn", format!("Watchdog [{fails}/2]: нет HTTP 204 через прокси"));
                        drop(g);
                        if fails >= 2 && auto_rec {
                            fails = 0;
                            let _ = ctrl.try_fallback("Сбой соединения / DPI").await;
                        }
                    }
                }
            }
        });
    }

    pub async fn disconnect(&self) {
        let mut g = self.inner.lock().await;
        if let Some(tx) = g.watchdog_stop.take() {
            let _ = tx.send(true);
        }
        if let Some(mut c) = g.sing_box.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        proxy::restore_system_proxy(&mut g.saved_proxy);
        g.active_node = None;
        g.ping_ms = None;
        g.status = "disconnected".to_string();
        g.status_message = "Отключено (прокси сброшен)".to_string();
        push_log(&mut g, "info", "Отключено; настройки прокси восстановлены");
    }

    pub fn emergency_cleanup_sync(&self) {
        if let Ok(mut g) = self.inner.try_lock() {
            if let Some(mut c) = g.sing_box.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            proxy::restore_system_proxy(&mut g.saved_proxy);
        } else {
            proxy::force_disable_system_proxy();
        }
    }
}

impl Drop for AppController {
    fn drop(&mut self) {
        if let Ok(mut g) = self.inner.try_lock() {
            if let Some(mut c) = g.sing_box.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            proxy::restore_system_proxy(&mut g.saved_proxy);
        }
    }
}
