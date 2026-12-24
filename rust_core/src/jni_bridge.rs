use crate::cache::CacheStore;
use crate::config_gen::{build_probe_config, build_sing_box_config, ConfigOptions};
use crate::fallback::pick_next_fallback;
use crate::health::{check_nodes_batch, probe_clash_api_delays, probe_through_proxy};
use crate::model::{DpiStrategy, Node, SourcesConfig};
use crate::parser::parse_uri;
use crate::sources::fetch_and_parse_all;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring, JNI_TRUE};
use jni::JNIEnv;
use once_cell::sync::Lazy;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::runtime::{Builder, Runtime};

static RUNTIME: Lazy<Runtime> = Lazy::new(|| {
    Builder::new_multi_thread()
        .worker_threads(3)
        .thread_name("natelefon-io")
        .enable_all()
        .build()
        .expect("Failed to create tokio runtime")
});

static DATA_DIR: Lazy<Mutex<Option<PathBuf>>> = Lazy::new(|| Mutex::new(None));

fn get_string(env: &mut JNIEnv, s: &JString) -> Result<String, String> {
    env.get_string(s)
        .map(|js| js.into())
        .map_err(|e| format!("JNI get_string failed: {e}"))
}

fn to_jstring(env: &mut JNIEnv, s: String) -> jstring {
    match env.new_string(s) {
        Ok(js) => js.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn ok_err_json(err: impl Into<String>) -> String {
    json!({ "error": err.into() }).to_string()
}

fn current_store() -> Option<CacheStore> {
    DATA_DIR
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .map(CacheStore::new)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    data_dir: JString,
) -> jstring {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("NatelefonCore"),
    );

    let result = match get_string(&mut env, &data_dir) {
        Ok(dir) => {
            let store = CacheStore::new(&dir);
            if let Err(e) = store.ensure_dir() {
                ok_err_json(e)
            } else {
                if let Ok(mut g) = DATA_DIR.lock() {
                    *g = Some(PathBuf::from(dir));
                }
                json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }).to_string()
            }
        }
        Err(e) => ok_err_json(e),
    };
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeVersion(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    to_jstring(&mut env, env!("CARGO_PKG_VERSION").to_string())
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeGetCachedNodes(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let json_str = match current_store() {
        Some(store) => {
            let nodes = store.load_nodes();
            serde_json::to_string(&nodes).unwrap_or_else(|_| "[]".to_string())
        }
        None => "[]".to_string(),
    };
    to_jstring(&mut env, json_str)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeSaveNodes(
    mut env: JNIEnv,
    _class: JClass,
    nodes_json: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let raw = get_string(&mut env, &nodes_json)?;
        let nodes: Vec<Node> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let store = current_store().ok_or_else(|| "Core not initialized".to_string())?;
        store.save_nodes(&nodes)?;
        Ok(json!({ "ok": true, "count": nodes.len() }).to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeGetSources(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let json_str = match current_store() {
        Some(store) => serde_json::to_string_pretty(&store.load_sources())
            .unwrap_or_else(|_| ok_err_json("serialize error")),
        None => serde_json::to_string_pretty(&SourcesConfig::default())
            .unwrap_or_else(|_| "{}".to_string()),
    };
    to_jstring(&mut env, json_str)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeSaveSources(
    mut env: JNIEnv,
    _class: JClass,
    sources_json: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let raw = get_string(&mut env, &sources_json)?;
        let cfg: SourcesConfig = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let store = current_store().ok_or_else(|| "Core not initialized".to_string())?;
        store.save_sources(&cfg)?;
        Ok(json!({ "ok": true }).to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeFetchAndParse(
    mut env: JNIEnv,
    _class: JClass,
    sources_json: JString,
    custom_input: JString,
    max_nodes: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let s_raw = get_string(&mut env, &sources_json)?;
        let custom = get_string(&mut env, &custom_input)?;
        let cfg: SourcesConfig = if s_raw.trim().is_empty() {
            current_store().map(|s| s.load_sources()).unwrap_or_default()
        } else {
            serde_json::from_str(&s_raw).map_err(|e| format!("sources JSON error: {e}"))?
        };
        let cap = if max_nodes <= 0 { 250 } else { max_nodes as usize };
        let report = RUNTIME.block_on(fetch_and_parse_all(&cfg, &custom, cap));
        serde_json::to_string(&report).map_err(|e| e.to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeCheckNodes(
    mut env: JNIEnv,
    _class: JClass,
    nodes_json: JString,
    concurrency: jint,
    timeout_ms: jint,
    prefer_anti_dpi: jboolean,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let raw = get_string(&mut env, &nodes_json)?;
        let nodes: Vec<Node> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let checked = RUNTIME.block_on(check_nodes_batch(
            nodes,
            concurrency.max(4) as usize,
            timeout_ms.max(600) as u64,
            prefer_anti_dpi == JNI_TRUE,
        ));
        if let Some(store) = current_store() {
            let _ = store.save_nodes(&checked);
        }
        serde_json::to_string(&checked).map_err(|e| e.to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeParseSingleUri(
    mut env: JNIEnv,
    _class: JClass,
    uri: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let raw = get_string(&mut env, &uri)?;
        let node = parse_uri(&raw, "custom", true)
            .ok_or_else(|| "Не удалось разобрать ссылку конфигурации".to_string())?;
        serde_json::to_string(&node).map_err(|e| e.to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeBuildSingBoxConfig(
    mut env: JNIEnv,
    _class: JClass,
    node_json: JString,
    strategy: JString,
    dns_mode: JString,
    custom_dns: JString,
    override_port: jint,
    socks_port: jint,
    http_port: jint,
    use_fake_ip: jboolean,
    strict_safe_mode: jboolean,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let n_raw = get_string(&mut env, &node_json)?;
        let strat_raw = get_string(&mut env, &strategy)?;
        let dns_raw = get_string(&mut env, &dns_mode)?;
        let custom_dns_raw = get_string(&mut env, &custom_dns)?;
        let node: Node = serde_json::from_str(&n_raw).map_err(|e| e.to_string())?;
        let opts = ConfigOptions {
            strategy: DpiStrategy::from_str_lossy(&strat_raw),
            dns_mode: dns_raw,
            custom_dns: custom_dns_raw,
            override_port: override_port.max(0) as u16,
            socks_port: if socks_port > 0 { socks_port as u16 } else { 10808 },
            http_port: if http_port > 0 { http_port as u16 } else { 10809 },
            use_fake_ip: use_fake_ip == JNI_TRUE,
            strict_safe_mode: strict_safe_mode == JNI_TRUE,
        };
        build_sing_box_config(&node, &opts)
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeProbeThroughProxy(
    mut env: JNIEnv,
    _class: JClass,
    proxy_url: JString,
    target_url: JString,
    timeout_ms: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let proxy = get_string(&mut env, &proxy_url)?;
        let target = get_string(&mut env, &target_url)?;
        let probe = RUNTIME.block_on(probe_through_proxy(
            &proxy,
            &target,
            timeout_ms.max(1000) as u64,
        ));
        serde_json::to_string(&probe).map_err(|e| e.to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativePickFallback(
    mut env: JNIEnv,
    _class: JClass,
    nodes_json: JString,
    current_node_id: JString,
    current_strategy: JString,
    tried_keys_json: JString,
    fallback_ports_json: JString,
    reason: JString,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let nodes: Vec<Node> =
            serde_json::from_str(&get_string(&mut env, &nodes_json)?).map_err(|e| e.to_string())?;
        let current_id = get_string(&mut env, &current_node_id)?;
        let current_strat = DpiStrategy::from_str_lossy(&get_string(&mut env, &current_strategy)?);
        let tried: HashSet<String> =
            serde_json::from_str(&get_string(&mut env, &tried_keys_json)?).unwrap_or_default();
        let ports: Vec<u16> = serde_json::from_str(&get_string(&mut env, &fallback_ports_json)?)
            .unwrap_or_else(|_| crate::model::default_fallback_ports());
        let reason_str = get_string(&mut env, &reason)?;
        let plan = pick_next_fallback(&nodes, &current_id, current_strat, &tried, &ports, &reason_str);
        serde_json::to_string(&plan).map_err(|e| e.to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeBuildProbeConfig(
    mut env: JNIEnv,
    _class: JClass,
    nodes_json: JString,
    api_port: jint,
    socks_port: jint,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let raw = get_string(&mut env, &nodes_json)?;
        let nodes: Vec<Node> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let ap = if api_port > 0 { api_port as u16 } else { 19090 };
        let sp = if socks_port > 0 { socks_port as u16 } else { 19808 };
        let (cfg_json, tag_map) = build_probe_config(&nodes, ap, sp);
        Ok(json!({
            "config": cfg_json,
            "tag_to_id": tag_map
        })
        .to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_app_natelefon_vpn_core_RustCore_nativeProbeClashApiDelays(
    mut env: JNIEnv,
    _class: JClass,
    api_base: JString,
    nodes_json: JString,
    tag_map_json: JString,
    probe_url: JString,
    timeout_ms: jint,
    concurrency: jint,
    prefer_anti_dpi: jboolean,
) -> jstring {
    let result = (|| -> Result<String, String> {
        let api = get_string(&mut env, &api_base)?;
        let nodes: Vec<Node> =
            serde_json::from_str(&get_string(&mut env, &nodes_json)?).map_err(|e| e.to_string())?;
        let tag_map: HashMap<String, String> =
            serde_json::from_str(&get_string(&mut env, &tag_map_json)?).map_err(|e| e.to_string())?;
        let url = get_string(&mut env, &probe_url)?;
        let verified = RUNTIME.block_on(probe_clash_api_delays(
            &api,
            nodes,
            &tag_map,
            &url,
            timeout_ms.max(2000) as u64,
            concurrency.max(8) as usize,
            prefer_anti_dpi == JNI_TRUE,
        ));
        if let Some(store) = current_store() {
            let _ = store.save_nodes(&verified);
        }
        serde_json::to_string(&verified).map_err(|e| e.to_string())
    })()
    .unwrap_or_else(ok_err_json);
    to_jstring(&mut env, result)
}
