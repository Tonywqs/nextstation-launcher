//! 代理设置：把 `config.download.proxyMode/proxyUrl` 应用到所有 reqwest 客户端。
//!
//! 全局只存一份（配置在启动与保存时写入），各客户端构建时读取。
//! 支持 `system`（Windows 系统代理 → 环境变量）、`none`（强制直连）、
//! `custom`（显式地址）。地址非法时退回直连并记日志，不让整个任务失败。

use std::sync::RwLock;

static SETTING: RwLock<Option<(String, String)>> = RwLock::new(None);

/// 启动与保存配置时调用。
pub fn set(mode: &str, url: &str) {
    let mode = mode.trim().to_lowercase();
    let url = url.trim().to_string();
    if let Ok(mut guard) = SETTING.write() {
        *guard = Some((mode.clone(), url.clone()));
    }
    match mode.as_str() {
        "custom" if url.is_empty() => {
            crate::log::warn("网络", "代理模式为 custom 但地址为空，按直连处理", None);
        }
        "custom" => match reqwest::Proxy::all(&url) {
            Ok(_) => crate::log::info("网络", &format!("代理已启用 · {url}"), None),
            Err(err) => crate::log::warn(
                "网络",
                &format!("代理地址无法解析：{url}（{err}），按直连处理"),
                None,
            ),
        },
        "system" => match system_proxy() {
            Some(proxy) => crate::log::info("网络", &format!("跟随系统代理 · {proxy}"), None),
            None => crate::log::info("网络", "未检测到系统代理，按直连处理", None),
        },
        _ => {}
    }
}

fn system_env() -> Option<String> {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ]
    .iter()
    .find_map(|key| std::env::var(key).ok())
    .filter(|value| !value.trim().is_empty())
}

/// 优先读 Windows「Internet 选项」里的代理；没有再退回环境变量。
fn system_proxy() -> Option<String> {
    #[cfg(windows)]
    if let Some(proxy) = windows_system_proxy() {
        return Some(proxy);
    }
    system_env().and_then(|proxy| normalize_proxy(&proxy))
}

/// `ProxyServer` 可能是 `127.0.0.1:7890`，也可能是 `http=...;https=...`。
/// 只接受 HTTP/HTTPS 代理；只有 socks 时返回 None（reqwest 未开 socks feature）。
fn normalize_proxy(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let mut http = None;
    let mut first = None;
    let mut only_socks = true;
    for part in raw.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        match part.split_once('=') {
            Some((key, value)) => {
                let key = key.trim();
                let value = value.trim();
                if key.eq_ignore_ascii_case("http") || key.eq_ignore_ascii_case("https") {
                    http = Some(value);
                    only_socks = false;
                    break;
                }
                if !key.eq_ignore_ascii_case("socks") {
                    only_socks = false;
                }
                if first.is_none() {
                    first = Some(value);
                }
            }
            None => {
                first = Some(part);
                only_socks = false;
                break;
            }
        }
    }
    if only_socks {
        return None;
    }
    let value = http.or(first)?;
    Some(if value.contains("://") {
        value.to_string()
    } else {
        format!("http://{value}")
    })
}

#[cfg(windows)]
fn windows_system_proxy() -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
        REG_NONE, REG_SZ,
    };

    unsafe {
        let sub = HSTRING::from("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings");
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &sub, None, KEY_READ, &mut key).0 != 0 {
            return None;
        }

        let mut enable: u32 = 0;
        let mut kind = REG_NONE;
        let mut size = std::mem::size_of::<u32>() as u32;
        let name = HSTRING::from("ProxyEnable");
        let enabled = RegQueryValueExW(
            key,
            &name,
            None,
            Some(&mut kind),
            Some(&mut enable as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .0 == 0
            && kind == REG_DWORD
            && enable != 0;

        let mut server = String::new();
        if enabled {
            let name = HSTRING::from("ProxyServer");
            let mut buf = [0u16; 1024];
            let mut size = (buf.len() * 2) as u32;
            let mut kind = REG_NONE;
            if RegQueryValueExW(
                key,
                &name,
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut size),
            )
            .0 == 0
                && kind == REG_SZ
            {
                let len = (size as usize / 2).saturating_sub(1).min(buf.len());
                server = String::from_utf16_lossy(&buf[..len]);
            }
        }
        let _ = RegCloseKey(key);
        normalize_proxy(&server)
    }
}

/// 所有 reqwest 客户端构建时统一走这里。
pub fn apply(builder: reqwest::blocking::ClientBuilder) -> reqwest::blocking::ClientBuilder {
    let (mode, url) = SETTING
        .read()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_else(|| ("system".to_string(), String::new()));
    match mode.as_str() {
        "none" => builder.no_proxy(),
        "custom" => match reqwest::Proxy::all(&url) {
            Ok(proxy) => builder.proxy(proxy),
            Err(_) => builder.no_proxy(),
        },
        _ => match system_proxy().and_then(|proxy| reqwest::Proxy::all(&proxy).ok()) {
            Some(proxy) => builder.proxy(proxy),
            None => builder.no_proxy(),
        },
    }
}

#[cfg(test)]
mod tests {
    /// 三种模式都必须能构建出客户端；地址非法时退回直连而不是 panic。
    #[test]
    fn builds_client_for_every_mode() {
        for (mode, url) in [
            ("system", ""),
            ("none", ""),
            ("custom", "http://127.0.0.1:7890"),
            ("custom", "not a url"),
        ] {
            super::set(mode, url);
            let built = super::apply(reqwest::blocking::Client::builder()).build();
            assert!(built.is_ok(), "{mode} / {url}");
        }
    }

    #[test]
    fn normalizes_proxy_server_values() {
        assert_eq!(
            super::normalize_proxy("127.0.0.1:7890").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            super::normalize_proxy("http=127.0.0.1:7890;https=127.0.0.1:7890").as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(
            super::normalize_proxy("https=10.0.0.2:8080").as_deref(),
            Some("http://10.0.0.2:8080")
        );
        assert_eq!(super::normalize_proxy("socks=127.0.0.1:1080"), None);
        assert_eq!(super::normalize_proxy(""), None);
    }
}
