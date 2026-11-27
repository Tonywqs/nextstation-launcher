//! 元数据磁盘缓存：按 URL 存 JSON，带 TTL 与 stale-while-revalidate。
//!
//! 只缓存"列表 / 版本"这类小 JSON；文件与图标各有自己的缓存。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const SEARCH_TTL_MS: u64 = 30 * 60 * 1000;
pub const VERSIONS_TTL_MS: u64 = 10 * 60 * 1000;
pub const GAME_VERSIONS_TTL_MS: u64 = 24 * 60 * 60 * 1000;
/// 单个文件条目（`projectID/fileID` → 下载地址与哈希）几乎不变，缓存久一点。
/// 重装同一个整合包时这些请求应当一次都不发。
pub const FILE_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// 字段语义变化时 +1，让旧缓存自然失效（例如图标空串修复）。
const CACHE_VERSION: u32 = 2;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn inflight() -> &'static Mutex<HashSet<String>> {
    static SET: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

#[derive(Clone)]
pub struct JsonCache {
    dir: PathBuf,
}

/// 这次读到的值是新请求的、还是命中缓存。
/// 只用于日志与统计，不影响返回值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// 缓存新鲜，直接用。
    Fresh,
    /// 缓存过期，先返回旧值，后台刷新。
    Stale,
    /// 没有缓存，这次真的发了请求。
    Miss,
}

impl JsonCache {
    pub fn new(root: &Path) -> Self {
        Self {
            dir: root.join("data").join("runtime").join("cache").join("meta"),
        }
    }

    /// 命中新鲜缓存直接返回；命中过期缓存先返回旧值，同时后台刷新。
    pub fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        ttl_ms: u64,
        force: bool,
    ) -> Result<serde_json::Value, String> {
        self.get_tagged(url, headers, ttl_ms, force)
            .map(|(value, _)| value)
    }

    /// 与 `get` 相同，但把"命中还是回源"一并回传，供调用方写日志。
    pub fn get_tagged(
        &self,
        url: &str,
        headers: &[(String, String)],
        ttl_ms: u64,
        force: bool,
    ) -> Result<(serde_json::Value, Hit), String> {
        let key = cache_key(url);
        let path = self.dir.join(format!("{key}.json"));

        if !force {
            if let Some((value, at)) = read_entry(&path) {
                if now_ms().saturating_sub(at) <= ttl_ms {
                    return Ok((value, Hit::Fresh));
                }
                spawn_refresh(url.to_string(), headers.to_vec(), path);
                return Ok((value, Hit::Stale));
            }
        }

        let value = fetch_json(url, headers)?;
        write_entry(&path, &value);
        Ok((value, Hit::Miss))
    }
}

fn read_entry(path: &Path) -> Option<(serde_json::Value, u64)> {
    let bytes = std::fs::read(path).ok()?;
    let envelope: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let at = envelope.get("at")?.as_u64()?;
    let body = envelope.get("body")?.clone();
    Some((body, at))
}

fn cache_key(url: &str) -> String {
    core_hash::sha1_bytes(format!("v{CACHE_VERSION}|{url}").as_bytes())
}

fn write_entry(path: &Path, body: &serde_json::Value) {
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let envelope = serde_json::json!({ "at": now_ms(), "body": body });
    let Ok(bytes) = serde_json::to_vec(&envelope) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

fn fetch_json(url: &str, headers: &[(String, String)]) -> Result<serde_json::Value, String> {
    let mut request = crate::providers::client()?
        .get(url)
        .header("Accept", "application/json");
    for (name, value) in headers {
        request = request.header(name.as_str(), value.as_str());
    }
    let response = request
        .send()
        .map_err(|e| crate::log::err("providerConnect", e))?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    response
        .json::<serde_json::Value>()
        .map_err(|e| crate::log::err("providerJson", e))
}

/// 后台刷新同一个 URL 只跑一份，避免连续切页把请求打爆。
fn spawn_refresh(url: String, headers: Vec<(String, String)>, path: PathBuf) {
    {
        let mut set = match inflight().lock() {
            Ok(set) => set,
            Err(_) => return,
        };
        if !set.insert(url.clone()) {
            return;
        }
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        if let Ok(value) = fetch_json(&url, &headers) {
            write_entry(&path, &value);
        }
        if let Ok(mut set) = inflight().lock() {
            set.remove(&url);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("provider-cache-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn fresh_entry_is_returned_without_network() {
        let root = temp_root("fresh");
        let cache = JsonCache::new(&root);
        let url = "https://example.invalid/api";
        let key = cache_key(url);
        let path = root
            .join("data/runtime/cache/meta")
            .join(format!("{key}.json"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            serde_json::to_vec(&serde_json::json!({
                "at": now_ms(),
                "body": { "ok": true }
            }))
            .unwrap(),
        )
        .unwrap();

        let value = cache.get(url, &[], 60_000, false).unwrap();
        assert_eq!(value["ok"], true);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn stale_entry_returns_immediately() {
        let root = temp_root("stale");
        let cache = JsonCache::new(&root);
        let url = "https://example.invalid/stale";
        let key = cache_key(url);
        let path = root
            .join("data/runtime/cache/meta")
            .join(format!("{key}.json"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            serde_json::to_vec(&serde_json::json!({
                "at": 0,
                "body": { "stale": true }
            }))
            .unwrap(),
        )
        .unwrap();

        let started = std::time::Instant::now();
        let value = cache.get(url, &[], 1, false).unwrap();
        assert_eq!(value["stale"], true);
        // 旧值直接返回，不等待后台刷新。
        assert!(started.elapsed().as_millis() < 500);
        std::fs::remove_dir_all(root).ok();
    }
}

