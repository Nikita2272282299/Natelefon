use crate::engine::AppController;
use natelefon_core::model::SourcesConfig;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const DASHBOARD_HTML: &str = r#"<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Natelefon PC</title>
<style>
:root{--bg:#0B0E14;--card:#131822;--elev:#1B2332;--brd:#263044;--txt:#F1F5FB;--sub:#9AA7BD;--mut:#6B7890;--acc:#4CA8FF;--ok:#2ED573;--warn:#FFB020;--err:#FF5B5B}
*{box-sizing:border-box;margin:0;padding:0;font-family:Inter,Segoe UI,system-ui,sans-serif}
body{background:var(--bg);color:var(--txt);min-height:100vh;padding:20px;max-width:980px;margin:0 auto}
header{display:flex;justify-content:space-between;align-items:center;margin-bottom:20px}
h1{font-size:22px;font-weight:700;letter-spacing:-.02em}
.sub{font-size:12px;color:var(--mut)}
.grid{display:grid;grid-template-columns:1.1fr 1fr;gap:14px}
@media(max-width:780px){.grid{grid-template-columns:1fr}}
.card{background:var(--card);border:1px solid var(--brd);border-radius:18px;padding:16px}
.center{display:flex;flex-direction:column;align-items:center;gap:12px;padding:14px 0}
.power{width:170px;height:170px;border-radius:50%;border:2px solid var(--acc);background:linear-gradient(#1B2332,#131822);color:var(--txt);cursor:pointer;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:6px;font-size:16px;font-weight:600;transition:transform .15s,border-color .25s}
.power:active{transform:scale(.96)}
.power.connected{border-color:var(--ok);box-shadow:0 0 0 8px rgba(46,213,115,.1)}
.power.reconnecting,.power.connecting{border-color:var(--warn)}
.power.error{border-color:var(--err)}
.pill{font-size:12px;padding:4px 10px;border-radius:9px;background:var(--elev);color:var(--sub);font-variant-numeric:tabular-nums}
.pill.ok{background:rgba(46,213,115,.14);color:var(--ok)}
.pill.warn{background:rgba(255,176,32,.14);color:var(--warn)}
.modes{display:flex;flex-wrap:wrap;gap:6px;margin-top:8px}
.btn{background:var(--elev);color:var(--txt);border:1px solid var(--brd);border-radius:10px;padding:8px 12px;cursor:pointer;font-size:12px;font-weight:600}
.btn:hover{border-color:var(--acc)}
.btn.primary{background:var(--acc);color:#061321;border-color:var(--acc)}
.btn.active{background:rgba(76,168,255,.16);color:var(--acc);border-color:var(--acc)}
.row{display:flex;justify-content:space-between;align-items:center;gap:8px;margin-bottom:8px}
input,textarea,select{width:100%;background:var(--bg);border:1px solid var(--brd);border-radius:10px;color:var(--txt);padding:8px 10px;font-size:12px}
.nodes{max-height:280px;overflow:auto;display:flex;flex-direction:column;gap:6px;margin-top:8px}
.node{background:var(--bg);border:1px solid var(--brd);border-radius:12px;padding:10px;display:flex;justify-content:space-between;align-items:center;cursor:pointer}
.node:hover{border-color:var(--acc)}
.node.active{border-color:var(--ok)}
.tag{font-size:10px;font-weight:700;padding:2px 6px;border-radius:5px;background:rgba(76,168,255,.14);color:var(--acc);margin-right:4px}
.tag.ok{background:rgba(46,213,115,.14);color:var(--ok)}
.tag.warn{background:rgba(255,176,32,.14);color:var(--warn)}
.log{background:var(--bg);border:1px solid var(--brd);border-radius:10px;padding:10px;max-height:190px;overflow:auto;font:11px/1.45 Consolas,monospace;font-variant-numeric:tabular-nums}
.l-ok{color:var(--ok)}.l-warn{color:var(--warn)}.l-error{color:var(--err)}.l-info{color:var(--sub)}
</style>
</head>
<body>
<header>
  <div><h1>Natelefon PC</h1><div class="sub">Anti-DPI · Общее Rust-ядро + sing-box · Локальный доступ 127.0.0.1</div></div>
  <div style="display:flex;gap:8px;align-items:center">
    <span class="pill" id="sysProxyPill">Прокси выкл</span>
    <button class="btn" onclick="scan()">Обновить ноды</button>
  </div>
</header>
<div class="grid">
  <div class="card">
    <div class="center">
      <button id="pwrBtn" class="power" onclick="toggleConnect()">
        <span id="pwrLabel">Подключить</span>
        <span id="pwrSub" class="sub">Найти лучший</span>
      </button>
      <div style="display:flex;gap:8px;flex-wrap:wrap;justify-content:center">
        <span id="pingPill" class="pill">— мс</span>
        <span id="stratPill" class="pill">Авто</span>
        <span id="cntPill" class="pill">0 / 0</span>
      </div>
      <div id="statusMsg" class="sub">Готово</div>
      <div style="display:flex;gap:8px">
        <button class="btn" onclick="nextNode()">Другая нода</button>
        <button class="btn" onclick="saveToggle('strict_safe_mode')">Защита от утечек: <span id="safeTxt">ВКЛ</span></button>
      </div>
    </div>
    <div style="margin-top:10px">
      <div class="sub">Режим обхода DPI</div>
      <div class="modes" id="modeBar"></div>
    </div>
    <div style="margin-top:12px" class="sub">
      Безопасность: локальные файлы недоступны VPN. Включён блок SMB/FTP/Telnet/RDP/ADB/BitTorrent и исключение LAN (`10.*`, `192.168.*`, `172.16–31.*`).
      Локальный прокси: <code>127.0.0.1:10808</code> (SOCKS5), <code>127.0.0.1:10809</code> (HTTP).
    </div>
  </div>
  <div class="card">
    <div class="row"><strong>Рабочие и найденные ноды</strong><label class="sub" style="display:flex;gap:4px;align-items:center"><input type="checkbox" id="onlyOk" checked onchange="renderNodes()"> только E2E OK</label></div>
    <input id="q" placeholder="Поиск по имени, IP или протоколу..." oninput="renderNodes()">
    <div class="nodes" id="nodesList"></div>
    <div style="margin-top:10px" class="row">
      <input id="customUri" placeholder="Добавить ссылку vless:// / hy2:// / ss:// / trojan://">
      <button class="btn primary" onclick="addUri()">Добавить</button>
    </div>
  </div>
</div>
<div class="card" style="margin-top:14px">
  <div class="row"><strong>Лог подключений</strong><button class="btn" onclick="clearLogs()">Очистить</button></div>
  <div class="log" id="logBox"></div>
</div>
<script>
const TOKEN = "__TOKEN__";
const MODES = [["auto","Авто"],["standard","Обычный"],["tls_fragment","Фрагментация"],["reality_or_quic","Reality/QUIC"],["max_bypass","Макс. обход"]];
let state={}, settings={}, nodes=[];
async function api(path, method="GET", body=null){
  const opt={method,headers:{"X-Natelefon-Token":TOKEN,"Content-Type":"application/json"}};
  if(body!==null) opt.body=JSON.stringify(body);
  const r=await fetch(path,opt);
  return await r.json();
}
function renderModes(){
  document.getElementById("modeBar").innerHTML=MODES.map(([id,lbl])=>
    `<button class="btn ${settings.bypass_mode===id?"active":""}" onclick="setMode('${id}')">${lbl}</button>`
  ).join("");
}
function renderNodes(){
  const q=(document.getElementById("q").value||"").toLowerCase();
  const onlyOk=document.getElementById("onlyOk").checked;
  const arr=nodes.filter(n=>{
    const ok=n.health&&n.health.alive&&n.health.tls_ms!=null;
    if(onlyOk&&!ok) return false;
    return !q || (n.name||"").toLowerCase().includes(q) || (n.host||"").toLowerCase().includes(q) || (n.protocol||"").toLowerCase().includes(q);
  }).slice(0,120);
  document.getElementById("nodesList").innerHTML=arr.length?arr.map(n=>{
    const h=n.health||{};
    const ok=h.alive&&h.tls_ms!=null;
    const act=n.id===state.active_node_id;
    return `<div class="node ${act?"active":""}" onclick="connectNode('${n.id}')">
      <div style="min-width:0;flex:1">
        <div><span class="tag">${n.protocol.toUpperCase()}</span>${(n.tags||[]).slice(0,2).map(t=>`<span class="tag ${t==='INSECURE'?'warn':'ok'}">${t}</span>`).join("")}</div>
        <div style="font-size:13px;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">${n.name}</div>
        <div class="sub">${n.host}:${n.port}</div>
      </div>
      <span class="pill ${ok?"ok":""}">${ok?h.latency_ms+" мс":"—"}</span>
    </div>`;
  }).join(""):`<div class="sub" style="padding:12px">Нет подходящих нод. Нажмите «Обновить ноды».</div>`;
}
async function refresh(){
  const [st,se,ns,lg]=await Promise.all([api("/api/status"),api("/api/settings"),api("/api/nodes"),api("/api/logs")]);
  state=st; settings=se; nodes=ns;
  const b=document.getElementById("pwrBtn");
  b.className="power "+st.status;
  document.getElementById("pwrLabel").textContent=st.status==="connected"?"Подключено":st.status==="connecting"?"Подключение":st.status==="reconnecting"?"Обход DPI...":"Подключить";
  document.getElementById("pwrSub").textContent=st.status==="connected"?"Нажмите для отключения":st.scanning?"Проверка нод...":"Найти лучший";
  const pp=document.getElementById("pingPill");
  pp.textContent=st.ping_ms?st.ping_ms+" мс":"— мс";
  pp.className="pill "+(st.ping_ms?"ok":"");
  document.getElementById("stratPill").textContent=st.active_strategy||"Авто";
  document.getElementById("cntPill").textContent=`${st.nodes_working} E2E / ${st.nodes_total}`;
  document.getElementById("statusMsg").textContent=st.status_message||"";
  const sp=document.getElementById("sysProxyPill");
  sp.textContent=st.system_proxy_enabled?"Прокси Windows ВКЛ":"Прокси выкл";
  sp.className="pill "+(st.system_proxy_enabled?"ok":"");
  document.getElementById("safeTxt").textContent=se.strict_safe_mode?"ВКЛ":"ВЫКЛ";
  renderModes(); renderNodes();
  document.getElementById("logBox").innerHTML=lg.slice().reverse().map(l=>`<div class="l-${l.level}">${l.ts}  ${l.msg}</div>`).join("")||"<div class='sub'>Лог пуст</div>";
}
async function toggleConnect(){ if(state.status==="connected"||state.status==="connecting"||state.status==="reconnecting"){await api("/api/disconnect","POST");}else{await api("/api/connect","POST",{node_id:""});} refresh(); }
async function connectNode(id){ await api("/api/connect","POST",{node_id:id}); refresh(); }
async function nextNode(){ await api("/api/next","POST"); refresh(); }
async function scan(){ api("/api/scan","POST"); setTimeout(refresh,400); }
async function setMode(id){ settings.bypass_mode=id; await api("/api/settings","POST",settings); refresh(); }
async function saveToggle(k){ settings[k]=!settings[k]; await api("/api/settings","POST",settings); refresh(); }
async function addUri(){ const v=document.getElementById("customUri").value.trim(); if(!v) return; await api("/api/add-uri","POST",{uri:v}); document.getElementById("customUri").value=""; refresh(); }
async function clearLogs(){ await api("/api/logs/clear","POST"); refresh(); }
refresh(); setInterval(refresh,2500);
</script>
</body>
</html>"#;

fn make_random_token() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1);
    let pid = std::process::id() as u128;
    let mixed = nanos ^ (pid.wrapping_mul(0x9e3779b97f4a7c15));
    format!("{mixed:032x}")
}

fn parse_query(path_and_query: &str) -> (&str, HashMap<String, String>) {
    let (path, q) = match path_and_query.split_once('?') {
        Some((p, q)) => (p, q),
        None => (path_and_query, ""),
    };
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    (path, map)
}

async fn write_http(stream: &mut TcpStream, status: &str, content_type: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
}

async fn handle_conn(mut stream: TcpStream, ctrl: Arc<AppController>, token: String) {
    let mut buf = vec![0u8; 65536];
    let n = match stream.read(&mut buf).await {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req.split("\r\n");
    let first = match lines.next() {
        Some(l) => l,
        None => return,
    };
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let full_path = parts.next().unwrap_or("/");
    let (path, query) = parse_query(full_path);

    let mut header_token = String::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("x-natelefon-token") {
                header_token = v.trim().to_string();
            }
        }
    }

    let body = req.split_once("\r\n\r\n").map(|x| x.1).unwrap_or("");

    if path == "/" {
        if query.get("token").map(|s| s.as_str()) != Some(token.as_str()) {
            write_http(&mut stream, "403 Forbidden", "text/plain; charset=utf-8", "Forbidden: open the URL printed by natelefon-pc").await;
            return;
        }
        let html = DASHBOARD_HTML.replace("__TOKEN__", &token);
        write_http(&mut stream, "200 OK", "text/html; charset=utf-8", &html).await;
        return;
    }

    if path.starts_with("/api/") {
        if header_token != token {
            write_http(&mut stream, "403 Forbidden", "application/json", r#"{"error":"invalid token"}"#).await;
            return;
        }
        let out = match (method, path) {
            ("GET", "/api/status") => serde_json::to_string(&ctrl.snapshot().await).unwrap_or_default(),
            ("GET", "/api/nodes") => serde_json::to_string(&ctrl.get_nodes().await).unwrap_or_default(),
            ("GET", "/api/logs") => serde_json::to_string(&ctrl.get_logs().await).unwrap_or_default(),
            ("POST", "/api/logs/clear") => {
                ctrl.clear_logs().await;
                r#"{"ok":true}"#.to_string()
            }
            ("GET", "/api/settings") => serde_json::to_string(&ctrl.get_settings().await).unwrap_or_default(),
            ("POST", "/api/settings") => {
                match serde_json::from_str(body) {
                    Ok(s) => {
                        ctrl.save_settings(s).await;
                        r#"{"ok":true}"#.to_string()
                    }
                    Err(e) => json!({ "error": e.to_string() }).to_string(),
                }
            }
            ("GET", "/api/sources") => serde_json::to_string(&ctrl.get_sources().await).unwrap_or_default(),
            ("POST", "/api/sources") => match serde_json::from_str::<SourcesConfig>(body) {
                Ok(c) => match ctrl.save_sources(c).await {
                    Ok(()) => r#"{"ok":true}"#.to_string(),
                    Err(e) => json!({ "error": e }).to_string(),
                },
                Err(e) => json!({ "error": e.to_string() }).to_string(),
            },
            ("POST", "/api/scan") => {
                let c = ctrl.clone();
                tokio::spawn(async move {
                    let _ = c.scan_nodes().await;
                });
                r#"{"started":true}"#.to_string()
            }
            ("POST", "/api/connect") => {
                let node_id = serde_json::from_str::<serde_json::Value>(body)
                    .ok()
                    .and_then(|v| v.get("node_id").and_then(|s| s.as_str()).map(String::from))
                    .unwrap_or_default();
                let c = ctrl.clone();
                tokio::spawn(async move {
                    let _ = c.connect(Some(&node_id)).await;
                });
                r#"{"started":true}"#.to_string()
            }
            ("POST", "/api/disconnect") => {
                ctrl.disconnect().await;
                r#"{"ok":true}"#.to_string()
            }
            ("POST", "/api/next") => {
                let c = ctrl.clone();
                tokio::spawn(async move {
                    let _ = c.next_node().await;
                });
                r#"{"started":true}"#.to_string()
            }
            ("POST", "/api/add-uri") => {
                let uri = serde_json::from_str::<serde_json::Value>(body)
                    .ok()
                    .and_then(|v| v.get("uri").and_then(|s| s.as_str()).map(String::from))
                    .unwrap_or_default();
                match ctrl.add_custom_uri(&uri).await {
                    Ok(n) => serde_json::to_string(&n).unwrap_or_default(),
                    Err(e) => json!({ "error": e }).to_string(),
                }
            }
            _ => r#"{"error":"not found"}"#.to_string(),
        };
        write_http(&mut stream, "200 OK", "application/json; charset=utf-8", &out).await;
        return;
    }

    write_http(&mut stream, "404 Not Found", "text/plain", "Not Found").await;
}

pub async fn run_dashboard(ctrl: Arc<AppController>, open_browser_flag: bool) -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind 127.0.0.1 failed: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let token = make_random_token();
    let url = format!("http://127.0.0.1:{port}/?token={token}");
    println!("Natelefon PC dashboard: {url}");
    println!("Нажмите Ctrl+C для остановки и автоматического сброса прокси Windows.");
    if open_browser_flag {
        crate::proxy::open_browser(&url);
    }

    loop {
        tokio::select! {
            res = listener.accept() => {
                match res {
                    Ok((stream, _)) => {
                        let c = ctrl.clone();
                        let t = token.clone();
                        tokio::spawn(async move {
                            handle_conn(stream, c, t).await;
                        });
                    }
                    Err(e) => eprintln!("accept error: {e}"),
                }
            }
            _ = tokio::signal::ctrl_c() => {
                println!("\nЗавершение работы и сброс прокси...");
                ctrl.disconnect().await;
                break;
            }
        }
    }
    Ok(())
}
