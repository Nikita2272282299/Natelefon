#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
use std::process::Command;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(target_os = "windows")]
const REG_PATH: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
#[cfg(target_os = "windows")]
const LAN_BYPASS: &str = "localhost;127.*;10.*;172.16.*;172.17.*;172.18.*;172.19.*;172.20.*;172.21.*;172.22.*;172.23.*;172.24.*;172.25.*;172.26.*;172.27.*;172.28.*;172.29.*;172.30.*;172.31.*;192.168.*;<local>";

#[cfg(target_os = "windows")]
#[link(name = "wininet")]
extern "system" {
    fn InternetSetOptionW(
        h_internet: *mut core::ffi::c_void,
        dw_option: u32,
        lp_buffer: *mut core::ffi::c_void,
        dw_buffer_length: u32,
    ) -> i32;
}

#[derive(Debug, Clone, Default)]
pub struct SavedProxyState {
    pub active: bool,
    pub prev_enabled: u32,
    pub prev_server: Option<String>,
    pub prev_override: Option<String>,
}

#[cfg(target_os = "windows")]
fn refresh_wininet() {
    const INTERNET_OPTION_SETTINGS_CHANGED: u32 = 39;
    const INTERNET_OPTION_REFRESH: u32 = 37;
    unsafe {
        let _ = InternetSetOptionW(core::ptr::null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, core::ptr::null_mut(), 0);
        let _ = InternetSetOptionW(core::ptr::null_mut(), INTERNET_OPTION_REFRESH, core::ptr::null_mut(), 0);
    }
}

#[cfg(target_os = "windows")]
fn reg_query_value(name: &str) -> Option<String> {
    let out = Command::new("reg")
        .args(["query", REG_PATH, "/v", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(name) {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() >= 3 {
                return Some(parts[2..].join(" "));
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn reg_set_dword(name: &str, value: u32) -> Result<(), String> {
    let status = Command::new("reg")
        .args(["add", REG_PATH, "/v", name, "/t", "REG_DWORD", "/d", &value.to_string(), "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("reg.exe: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("reg add {name} завершился с кодом {status}"))
    }
}

#[cfg(target_os = "windows")]
fn reg_set_sz(name: &str, value: &str) -> Result<(), String> {
    let status = Command::new("reg")
        .args(["add", REG_PATH, "/v", name, "/t", "REG_SZ", "/d", value, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("reg.exe: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("reg add {name} завершился с кодом {status}"))
    }
}

#[cfg(target_os = "windows")]
fn reg_delete_value(name: &str) {
    let _ = Command::new("reg")
        .args(["delete", REG_PATH, "/v", name, "/f"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

pub fn enable_system_proxy(http_port: u16) -> Result<SavedProxyState, String> {
    #[cfg(target_os = "windows")]
    {
        let prev_enabled = reg_query_value("ProxyEnable")
            .and_then(|v| v.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()).or_else(|| v.parse::<u32>().ok()))
            .unwrap_or(0);
        let prev_server = reg_query_value("ProxyServer");
        let prev_override = reg_query_value("ProxyOverride");

        reg_set_sz("ProxyServer", &format!("127.0.0.1:{http_port}"))?;
        reg_set_sz("ProxyOverride", LAN_BYPASS)?;
        reg_set_dword("ProxyEnable", 1)?;
        refresh_wininet();

        Ok(SavedProxyState {
            active: true,
            prev_enabled,
            prev_server,
            prev_override,
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = http_port;
        Err("Автонастройка системного прокси сейчас реализована для Windows. Используйте 127.0.0.1:10808 (SOCKS5) / 10809 (HTTP).".to_string())
    }
}

pub fn restore_system_proxy(saved: &mut SavedProxyState) {
    if !saved.active {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = reg_set_dword("ProxyEnable", saved.prev_enabled);
        match &saved.prev_server {
            Some(s) => {
                let _ = reg_set_sz("ProxyServer", s);
            }
            None => reg_delete_value("ProxyServer"),
        }
        match &saved.prev_override {
            Some(s) => {
                let _ = reg_set_sz("ProxyOverride", s);
            }
            None => reg_delete_value("ProxyOverride"),
        }
        refresh_wininet();
    }
    saved.active = false;
}

pub fn force_disable_system_proxy() {
    #[cfg(target_os = "windows")]
    {
        let _ = reg_set_dword("ProxyEnable", 0);
        refresh_wininet();
    }
}

pub fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}
