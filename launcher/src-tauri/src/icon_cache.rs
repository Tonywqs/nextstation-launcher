//! 整合包图标缓存：URL → 本地文件，通过自定义协议提供给 WebView。
//!
//! 图标很少变，TTL 7 天；命中就秒开，也支持离线。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

const TTL_MS: u64 = 7 * 24 * 3600 * 1000;
// 有些整合包用几 MB 的动态 GIF 当图标。
const MAX_ICON_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone)]
pub struct IconCache {
    dir: PathBuf,
}

impl IconCache {
    pub fn new(root: &Path) -> Self {
        Self {
            dir: root.join("data").join("runtime").join("cache").join("icons"),
        }
    }

    /// 确保图标在本地；返回给 WebView 的 URL。失败返回 None，由前端回退色块。
    pub fn ensure(&self, url: &str) -> Option<String> {
        let hash = core_hash::sha1_bytes(url.as_bytes());
        let image = self.dir.join(format!("{hash}.img"));
        if image.is_file() {
            if is_stale(&image) {
                spawn_refresh(self.clone(), url.to_string(), hash.clone());
            }
            return Some(public_url(&hash));
        }
        match download(url) {
            Ok((bytes, mime)) => {
                self.write(&hash, &bytes, &mime);
                Some(public_url(&hash))
            }
            Err(err) => {
                crate::log::warn("图标", &format!("{err} · {url}"), None);
                None
            }
        }
    }

    /// 自定义协议读取；只接受 40 位十六进制，防目录穿越。
    pub fn read(&self, hash: &str) -> Option<(Vec<u8>, String)> {
        if hash.len() != 40 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let bytes = std::fs::read(self.dir.join(format!("{hash}.img"))).ok()?;
        let mime = std::fs::read_to_string(self.dir.join(format!("{hash}.mime")))
            .unwrap_or_else(|_| "image/png".to_string());
        Some((bytes, mime.trim().to_string()))
    }

    fn write(&self, hash: &str, bytes: &[u8], mime: &str) {
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let image = self.dir.join(format!("{hash}.img"));
        let tmp = self.dir.join(format!("{hash}.img.tmp"));
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &image);
        }
        let _ = std::fs::write(self.dir.join(format!("{hash}.mime")), mime);
    }

    /// 批量解析（最多 4 并发）；相同 URL 只下一次。
    pub fn ensure_many(&self, urls: &[String], workers: usize) -> Vec<Option<String>> {
        if urls.is_empty() {
            return Vec::new();
        }
        let mut unique: Vec<String> = Vec::new();
        let mut lookup: HashMap<String, usize> = HashMap::new();
        let mut mapping: Vec<usize> = Vec::with_capacity(urls.len());
        for url in urls {
            let index = *lookup.entry(url.clone()).or_insert_with(|| {
                unique.push(url.clone());
                unique.len() - 1
            });
            mapping.push(index);
        }

        let results: Mutex<Vec<Option<String>>> = Mutex::new(vec![None; unique.len()]);
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..workers.clamp(1, 8).min(unique.len()) {
                let next = &next;
                let results = &results;
                let unique = &unique;
                scope.spawn(move || loop {
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    if index >= unique.len() {
                        break;
                    }
                    let value = self.ensure(&unique[index]);
                    if let Ok(mut list) = results.lock() {
                        list[index] = value;
                    }
                });
            }
        });

        let list = results.into_inner().unwrap_or_default();
        mapping.into_iter().map(|index| list[index].clone()).collect()
    }
}

fn public_url(hash: &str) -> String {
    // Windows 上自定义协议走 `http://<scheme>.localhost/<path>`。
    format!("http://nsl-icon.localhost/{hash}")
}

fn is_stale(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return true;
    };
    let Ok(modified) = meta.modified() else {
        return true;
    };
    let Ok(age) = SystemTime::now().duration_since(modified) else {
        return true;
    };
    age.as_millis() as u64 > TTL_MS
}

fn download(url: &str) -> Result<(Vec<u8>, String), String> {
    let client = crate::netproxy::apply(reqwest::blocking::Client::builder())
        .timeout(Duration::from_secs(15))
        .user_agent("NextStation Launcher (local build)")
        .build()
        .map_err(|e| e.to_string())?;
    let mut response = client.get(url).send().map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    if response.content_length().unwrap_or(0) > MAX_ICON_BYTES {
        return Err("icon too large".into());
    }
    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/png")
        .to_string();
    if !mime.starts_with("image/") {
        return Err(format!("not an image: {mime}"));
    }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut response, &mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_ICON_BYTES {
        return Err("icon too large".into());
    }
    Ok((bytes, mime))
}

fn spawn_refresh(cache: IconCache, url: String, hash: String) {
    std::thread::spawn(move || {
        if let Ok((bytes, mime)) = download(&url) {
            cache.write(&hash, &bytes, &mime);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("icon-cache-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_bad_hash() {
        let root = temp_root("bad");
        let cache = IconCache::new(&root);
        assert!(cache.read("../../etc/passwd").is_none());
        assert!(cache.read("abc").is_none());
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn reads_written_icon() {
        let root = temp_root("read");
        let cache = IconCache::new(&root);
        let hash = core_hash::sha1_bytes(b"https://example.invalid/icon.png");
        std::fs::create_dir_all(cache.dir.clone()).unwrap();
        std::fs::write(cache.dir.join(format!("{hash}.img")), b"png-bytes").unwrap();
        std::fs::write(cache.dir.join(format!("{hash}.mime")), "image/png").unwrap();
        let (bytes, mime) = cache.read(&hash).unwrap();
        assert_eq!(bytes, b"png-bytes");
        assert_eq!(mime, "image/png");
        std::fs::remove_dir_all(root).ok();
    }
}

