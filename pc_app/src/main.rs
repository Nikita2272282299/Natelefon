mod engine;
mod proxy;
mod ui;

use engine::AppController;
use std::env;

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("ui");

    match cmd {
        "proxy-off" => {
            proxy::force_disable_system_proxy();
            println!("Системный прокси Windows отключён.");
            return;
        }
        "check" => {
            let ctrl = AppController::new();
            let snap = ctrl.snapshot().await;
            println!("data_dir     : {}", snap.data_dir);
            println!("sing-box     : {}", if snap.sing_box_path.is_empty() { "NOT FOUND" } else { &snap.sing_box_path });
            println!("cached nodes : {} (E2E working: {})", snap.nodes_total, snap.nodes_working);
            return;
        }
        "scan" => {
            let ctrl = AppController::new();
            match ctrl.scan_nodes().await {
                Ok((ok, total)) => {
                    println!("E2E рабочих: {ok} из {total}");
                    for n in ctrl.get_nodes().await.into_iter().filter(|n| n.health.as_ref().map(|h| h.alive && h.tls_ms.is_some()).unwrap_or(false)).take(15) {
                        let h = n.health.unwrap();
                        println!("  {:4} ms | {:6} | {}:{} | {}", h.latency_ms, n.protocol.display_name(), n.host, n.port, n.name);
                    }
                }
                Err(e) => {
                    eprintln!("Ошибка: {e}");
                    std::process::exit(1);
                }
            }
            return;
        }
        "connect" => {
            let ctrl = AppController::new();
            let mut settings = ctrl.get_settings().await;
            if args.iter().any(|a| a == "--no-system-proxy") {
                settings.use_system_proxy = false;
            }
            if let Some(pos) = args.iter().position(|a| a == "--mode") {
                if let Some(m) = args.get(pos + 1) {
                    settings.bypass_mode = m.clone();
                }
            }
            ctrl.save_settings(settings).await;
            if let Err(e) = ctrl.connect(None).await {
                eprintln!("Не удалось подключиться: {e}");
                ctrl.emergency_cleanup_sync();
                std::process::exit(1);
            }
            let snap = ctrl.snapshot().await;
            println!("Подключено: {} ({}) · {:?} мс", snap.active_node_name, snap.active_protocol, snap.ping_ms);
            println!("SOCKS5: 127.0.0.1:{} | HTTP: 127.0.0.1:{} | Ctrl+C для выхода", engine::SOCKS_PORT, engine::HTTP_PORT);
            let _ = tokio::signal::ctrl_c().await;
            ctrl.disconnect().await;
            return;
        }
        "ui" | "--ui" => {
            let ctrl = AppController::new();
            let open = !args.iter().any(|a| a == "--no-browser");
            if let Err(e) = ui::run_dashboard(ctrl.clone(), open).await {
                eprintln!("Ошибка UI: {e}");
                ctrl.emergency_cleanup_sync();
                std::process::exit(1);
            }
        }
        _ => {
            println!("Natelefon PC v0.2.0");
            println!("Команды:");
            println!("  natelefon-pc.exe             — открыть тёмную панель управления (127.0.0.1)");
            println!("  natelefon-pc.exe scan        — найти и проверить рабочие ноды (HTTP 204)");
            println!("  natelefon-pc.exe connect     — подключиться к лучшей ноде [--mode auto|tls_fragment|...] [--no-system-proxy]");
            println!("  natelefon-pc.exe proxy-off   — экстренно выключить системный прокси Windows");
            println!("  natelefon-pc.exe check       — проверить sing-box и кэш");
        }
    }
}
