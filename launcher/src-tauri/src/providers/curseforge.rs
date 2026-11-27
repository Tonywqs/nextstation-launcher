use serde::Deserialize;

use super::cache::{
    Hit, JsonCache, FILE_TTL_MS, GAME_VERSIONS_TTL_MS, SEARCH_TTL_MS, VERSIONS_TTL_MS,
};
use super::{client, PackCard, PackPage, PackVersion, ResolvedPack, VersionFile};

const BASE: &str = "https://api.curseforge.com/v1";
const GAME_MINECRAFT: u32 = 432;
const CLASS_MODPACKS: u32 = 4471;

#[derive(Deserialize)]
struct Envelope<T> {
    data: T,
    #[serde(default)]
    pagination: Option<Pagination>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    total_count: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Mod {
    id: i64,
    name: String,
    slug: Option<String>,
    summary: String,
    #[serde(default)]
    download_count: f64,
    logo: Option<Logo>,
    date_modified: Option<String>,
    links: Option<Links>,
    #[serde(default)]
    authors: Vec<Author>,
    #[serde(default)]
    latest_files_indexes: Vec<FileIndex>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Logo {
    thumbnail_url: Option<String>,
    url: Option<String>,
}

#[derive(Deserialize)]
struct Links {
    website_url: Option<String>,
}

#[derive(Deserialize)]
struct Author {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileIndex {
    game_version: String,
    mod_loader: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModFile {
    id: i64,
    display_name: String,
    file_name: String,
    file_date: Option<String>,
    file_length: u64,
    #[serde(default)]
    download_count: f64,
    #[serde(default)]
    game_versions: Vec<String>,
    download_url: Option<String>,
    #[serde(default)]
    hashes: Vec<Hash>,
}

#[derive(Deserialize)]
struct Hash {
    value: String,
    algo: u32,
}

fn key_header(req: reqwest::blocking::RequestBuilder, key: Option<&str>) -> Result<reqwest::blocking::RequestBuilder, String> {
    let key = key.ok_or_else(|| "curseforge key missing".to_string())?;
    Ok(req
        .header("x-api-key", key)
        .header("Accept", "application/json"))
}

fn auth_headers(key: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let key = key.ok_or_else(|| "curseforge key missing".to_string())?;
    Ok(vec![("x-api-key".to_string(), key.to_string())])
}

fn get_json<T: for<'de> Deserialize<'de>>(url: reqwest::Url, key: Option<&str>) -> Result<T, String> {
    let req = client()?
        .get(url)
        .header("Accept", "application/json");
    let resp = key_header(req, key)?
        .send()
        .map_err(|e| crate::log::err("cfConnect", e))?;
    if !resp.status().is_success() {
        return Err(format!("curseforge HTTP {}", resp.status()));
    }
    resp.json::<T>().map_err(|e| crate::log::err("cfJson", e))
}

fn sha1_of(hashes: &[Hash]) -> Option<String> {
    // algo 1 = sha1；2 = md5（CurseForge 文档）。
    hashes
        .iter()
        .find(|h| h.algo == 1)
        .map(|h| h.value.to_lowercase())
}

fn loader_name(id: u32) -> Option<&'static str> {
    match id {
        1 => Some("forge"),
        4 => Some("fabric"),
        5 => Some("quilt"),
        6 => Some("neoforge"),
        _ => None,
    }
}

fn loaders_from_versions(versions: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for v in versions {
        let lower = v.to_ascii_lowercase();
        let name = match lower.as_str() {
            "forge" => "forge",
            "fabric" => "fabric",
            "quilt" => "quilt",
            "neoforge" => "neoforge",
            _ => continue,
        };
        if !out.iter().any(|x| x == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// CurseForge 有时给空字符串而不是 null，`Option::or` 会选中空串。
fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.trim().is_empty())
}

pub fn search(
    query: &str,
    limit: usize,
    offset: usize,
    game_version: Option<&str>,
    loader: Option<&str>,
    force: bool,
    cache: &JsonCache,
    key: Option<&str>,
) -> Result<PackPage, String> {
    let mut url = reqwest::Url::parse(&format!("{BASE}/mods/search"))
        .map_err(|e| crate::log::err("cfUrl", e))?;
    url.query_pairs_mut()
        .append_pair("gameId", &GAME_MINECRAFT.to_string())
        .append_pair("classId", &CLASS_MODPACKS.to_string())
        .append_pair("searchFilter", query)
        .append_pair("sortField", "2")
        .append_pair("sortOrder", "desc")
        .append_pair("pageSize", &limit.to_string())
        .append_pair("index", &offset.to_string());
    if let Some(version) = game_version.filter(|v| !v.is_empty()) {
        url.query_pairs_mut().append_pair("gameVersion", version);
    }
    if let Some(loader) = loader.filter(|v| !v.is_empty()) {
        if let Some(kind) = loader_type(loader) {
            url.query_pairs_mut()
                .append_pair("modLoaderType", &kind.to_string());
        }
    }
    let headers = auth_headers(key)?;
    let value: serde_json::Value =
        cache.get(url.as_str(), &headers, SEARCH_TTL_MS, force)?;
    let resp: Envelope<Vec<Mod>> =
        serde_json::from_value(value).map_err(|e| crate::log::err("cfJson", e))?;
    let total = resp.pagination.map(|p| p.total_count).unwrap_or(0);
    let items = resp
        .data
        .into_iter()
        .map(|m| {
            let mut loaders: Vec<String> = Vec::new();
            let mut game_versions: Vec<String> = Vec::new();
            for idx in &m.latest_files_indexes {
                if let Some(name) = idx.mod_loader.and_then(loader_name) {
                    if !loaders.iter().any(|x| x == name) {
                        loaders.push(name.to_string());
                    }
                }
                if !game_versions.iter().any(|x| x == &idx.game_version) {
                    game_versions.push(idx.game_version.clone());
                }
            }
            PackCard {
                provider: "curseforge".into(),
                id: m.id.to_string(),
                slug: m.slug,
                name: m.name,
                author: m
                    .authors
                    .first()
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
                description: m.summary,
                downloads: m.download_count.max(0.0) as u64,
                icon_url: m
                    .logo
                    .and_then(|l| non_empty(l.thumbnail_url).or_else(|| non_empty(l.url))),
                updated_at: m.date_modified.unwrap_or_default(),
                game_versions,
                loaders,
                url: m.links.and_then(|l| l.website_url),
            }
        })
        .collect();
    Ok(PackPage {
        provider: "curseforge".into(),
        items,
        total,
        offset: offset as u64,
    })
}

pub fn versions(
    project_id: &str,
    force: bool,
    cache: &JsonCache,
    key: Option<&str>,
) -> Result<Vec<PackVersion>, String> {
    let mut url = reqwest::Url::parse(&format!("{BASE}/mods/{project_id}/files"))
        .map_err(|e| crate::log::err("cfUrl", e))?;
    url.query_pairs_mut()
        .append_pair("pageSize", "50")
        .append_pair("index", "0");
    let headers = auth_headers(key)?;
    let value: serde_json::Value =
        cache.get(url.as_str(), &headers, VERSIONS_TTL_MS, force)?;
    let resp: Envelope<Vec<ModFile>> =
        serde_json::from_value(value).map_err(|e| crate::log::err("cfJson", e))?;
    Ok(resp.data.into_iter().map(map_file).collect())
}

fn loader_type(name: &str) -> Option<u32> {
    match name.to_ascii_lowercase().as_str() {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

/// CurseForge 的版本清单只用来补 Modrinth 没有的条目；没有 Key 就跳过。
pub fn game_versions(
    cache: &JsonCache,
    key: Option<&str>,
) -> Result<Vec<String>, String> {
    if key.is_none() {
        return Ok(Vec::new());
    }
    let url = reqwest::Url::parse(&format!("{BASE}/games/{GAME_MINECRAFT}/versions"))
        .map_err(|e| crate::log::err("cfUrl", e))?;
    let headers = auth_headers(key)?;
    let value = cache.get(url.as_str(), &headers, GAME_VERSIONS_TTL_MS, false)?;
    let resp: Envelope<Vec<serde_json::Value>> =
        serde_json::from_value(value).map_err(|e| crate::log::err("cfJson", e))?;
    Ok(resp
        .data
        .into_iter()
        .filter_map(|item| {
            item.get("name")
                .and_then(|name| name.as_str())
                .map(str::to_string)
                .or_else(|| item.as_str().map(str::to_string))
        })
        .collect())
}

pub fn resolve_install(
    project_id: &str,
    file_id: &str,
    key: Option<&str>,
) -> Result<ResolvedPack, String> {
    let url = file_url(project_id, file_id)?;
    let resp: Envelope<ModFile> = get_json(url, key)?;
    pack_from_file(resp.data)
}

fn file_url(project_id: &str, file_id: &str) -> Result<reqwest::Url, String> {
    reqwest::Url::parse(&format!("{BASE}/mods/{project_id}/files/{file_id}"))
        .map_err(|e| crate::log::err("cfUrl", e))
}

/// 把 CF 的文件对象变成"可下载条目"：API 直链优先，再补三个 CDN 变体。
fn pack_from_file(file: ModFile) -> Result<ResolvedPack, String> {
    let mut urls: Vec<String> = Vec::new();
    if let Some(url) = file.download_url.clone().filter(|url| !url.trim().is_empty()) {
        urls.push(url);
    }
    urls.extend(cdn_urls(file.id, &file.file_name));
    urls.dedup();
    if urls.is_empty() {
        return Err(format!("cf_download_blocked:{}", file.file_name));
    }
    Ok(ResolvedPack {
        provider: "curseforge".into(),
        file_name: file.file_name.clone(),
        urls,
        sha1: sha1_of(&file.hashes),
        size: file.file_length,
        version_name: file.display_name,
    })
}

/// CF 清单里的 `projectID/fileID` → 一个可下载条目（用于补 `pending`）。
pub fn resolve_mod_file(
    project_id: i64,
    file_id: i64,
    key: Option<&str>,
) -> Result<ResolvedPack, String> {
    resolve_install(&project_id.to_string(), &file_id.to_string(), key)
}

/// 批量解析 CF 清单里的 `projectID/fileID`。
///
/// CF 整合包清单只有 ID，一个 400 个模组的包就是 400 次请求。串行做要几分钟，
/// 且中间没有任何进度，界面看起来就是卡死。这里改成：
/// - 固定线程池并发（默认 8，独立于下载连接池）；
/// - 结果走 `JsonCache`（TTL 7 天），重装同一个包几乎零请求；
/// - 每完成一个回调一次，调用方拿去推进度条；
/// - 单个失败重试 3 次，仍失败只标记该文件，不拖垮整包。
pub struct BatchOutcome {
    /// 与入参同序。
    pub resolutions: Vec<(i64, i64, Result<ResolvedPack, String>)>,
    pub hits: usize,
    pub fetches: usize,
    pub elapsed_ms: u128,
}

pub fn resolve_files(
    ids: &[(i64, i64)],
    key: Option<&str>,
    cache: &JsonCache,
    threads: usize,
    on_done: &(dyn Fn(usize, usize, &Result<ResolvedPack, String>) + Send + Sync),
) -> BatchOutcome {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    let started = std::time::Instant::now();
    let total = ids.len();
    if total == 0 {
        return BatchOutcome {
            resolutions: Vec::new(),
            hits: 0,
            fetches: 0,
            elapsed_ms: 0,
        };
    }

    // 498 个文件、每个 1–2 个请求；16 线程要 21 s，48 线程接近 API 允许的并发。
    let threads = threads.clamp(1, 48).min(total);
    let headers = match auth_headers(key) {
        Ok(headers) => headers,
        Err(err) => {
            return BatchOutcome {
                resolutions: ids
                    .iter()
                    .map(|(project, file)| (*project, *file, Err(err.clone())))
                    .collect(),
                hits: 0,
                fetches: 0,
                elapsed_ms: started.elapsed().as_millis(),
            };
        }
    };

    let next = AtomicUsize::new(0);
    let hits = AtomicUsize::new(0);
    let fetches = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let slots: Mutex<Vec<Option<Result<ResolvedPack, String>>>> =
        Mutex::new((0..total).map(|_| None).collect());

    crate::log::info(
        "解析",
        &format!("开始 · {total} 个文件 · {threads} 线程 · 缓存 TTL 7 天"),
        Some("resolve"),
    );

    std::thread::scope(|scope| {
        for _ in 0..threads {
            let next = &next;
            let hits = &hits;
            let fetches = &fetches;
            let done = &done;
            let slots = &slots;
            let headers = &headers;
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= ids.len() {
                    break;
                }
                let (project, file) = ids[index];
                let result = resolve_one(project, file, headers, cache, hits, fetches);
                let elapsed = started.elapsed().as_millis();
                match &result {
                    Ok(pack) => crate::log::debug(
                        "解析",
                        &format!(
                            "{}/{total} · {project}/{file} · {} 字节 · {elapsed}ms · {}",
                            done.load(Ordering::Relaxed) + 1,
                            pack.size,
                            pack.file_name
                        ),
                        Some("resolve"),
                    ),
                    Err(err) => crate::log::warn(
                        "解析",
                        &format!("{project}/{file} · {elapsed}ms · 失败：{err}"),
                        Some("resolve"),
                    ),
                }
                if let Ok(mut slots) = slots.lock() {
                    slots[index] = Some(result.clone());
                }
                let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                on_done(finished, total, &result);
                if finished % 25 == 0 || finished == total {
                    let elapsed_ms = started.elapsed().as_millis().max(1);
                    let eta = elapsed_ms as u64 * (total - finished) as u64 / finished as u64;
                    crate::log::info(
                        "解析",
                        &format!(
                            "已完成 {finished}/{total} · 缓存命中 {} · 回源 {} · 用时 {}s · 预计剩余 {}s",
                            hits.load(Ordering::Relaxed),
                            fetches.load(Ordering::Relaxed),
                            elapsed_ms / 1000,
                            eta / 1000
                        ),
                        Some("resolve"),
                    );
                }
            });
        }
    });

    let filled = match slots.into_inner() {
        Ok(slots) => slots,
        Err(poisoned) => poisoned.into_inner(),
    };
    let resolutions = filled
        .into_iter()
        .zip(ids.iter())
        .map(|(slot, (project, file))| {
            (
                *project,
                *file,
                slot.unwrap_or_else(|| Err("resolve skipped".to_string())),
            )
        })
        .collect();

    BatchOutcome {
        resolutions,
        hits: hits.into_inner(),
        fetches: fetches.into_inner(),
        elapsed_ms: started.elapsed().as_millis(),
    }
}

fn resolve_one(
    project: i64,
    file: i64,
    headers: &[(String, String)],
    cache: &JsonCache,
    hits: &std::sync::atomic::AtomicUsize,
    fetches: &std::sync::atomic::AtomicUsize,
) -> Result<ResolvedPack, String> {
    use std::sync::atomic::Ordering;
    let url = file_url(&project.to_string(), &file.to_string())?;
    let mut last = String::new();
    for attempt in 0..3 {
        match cache.get_tagged(url.as_str(), headers, FILE_TTL_MS, false) {
            Ok((value, hit)) => {
                match hit {
                    Hit::Fresh | Hit::Stale => {
                        hits.fetch_add(1, Ordering::Relaxed);
                    }
                    Hit::Miss => {
                        fetches.fetch_add(1, Ordering::Relaxed);
                    }
                }
                let resp: Envelope<ModFile> = serde_json::from_value(value)
                    .map_err(|e| crate::log::err("cfJson", e))?;
                return pack_from_file(resp.data);
            }
            Err(err) => {
                last = err;
                if attempt < 2 {
                    let backoff = 300 * (1 << attempt);
                    crate::log::debug(
                        "解析",
                        &format!("{project}/{file} 第 {} 次失败，{backoff}ms 后重试：{last}", attempt + 1),
                        Some("resolve"),
                    );
                    std::thread::sleep(std::time::Duration::from_millis(backoff));
                }
            }
        }
    }
    Err(last)
}

fn map_file(file: ModFile) -> PackVersion {
    let loaders = loaders_from_versions(&file.game_versions);
    PackVersion {
        provider: "curseforge".into(),
        version_id: file.id.to_string(),
        name: file.display_name.clone(),
        version_number: file.file_name.clone(),
        game_versions: file
            .game_versions
            .iter()
            .filter(|v| v.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
            .cloned()
            .collect(),
        loaders,
        published_at: file.file_date.unwrap_or_default(),
        downloads: file.download_count.max(0.0) as u64,
        files: vec![VersionFile {
            name: file.file_name,
            url: file.download_url,
            sha1: sha1_of(&file.hashes),
            size: file.file_length,
            primary: true,
        }],
    }
}

/// CurseForge 的公共 CDN 地址可以直接用 fileId + 文件名拼出来。
/// 作者关闭第三方分发时 API 会给 `downloadUrl = null`，但文件仍在 CDN 上。
fn cdn_urls(file_id: i64, file_name: &str) -> Vec<String> {
    let id = file_id.to_string();
    let (head, tail) = if id.len() > 4 {
        (&id[..4], &id[4..])
    } else {
        ("0", id.as_str())
    };
    let head = head.parse::<u32>().unwrap_or(0);
    let tail = tail.parse::<u32>().unwrap_or(0);
    let name = encode_segment(file_name);
    ["mediafilez", "edge", "media"]
        .iter()
        .map(|host| format!("https://{host}.forgecdn.net/files/{head}/{tail}/{name}"))
        .collect()
}

fn encode_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_curseforge_cdn_urls() {
        let urls = cdn_urls(8227705, "tombstone-forge 1.21.10.jar");
        assert_eq!(
            urls[0],
            "https://mediafilez.forgecdn.net/files/8227/705/tombstone-forge%201.21.10.jar"
        );
        assert_eq!(urls.len(), 3);
    }

    /// 空清单不该起线程、不该发请求，也不该回调。
    #[test]
    fn empty_batch_resolves_nothing() {
        let dir = std::env::temp_dir().join(format!("cf-batch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cache = crate::providers::cache::JsonCache::new(&dir);
        let calls = std::sync::atomic::AtomicUsize::new(0);

        let outcome = resolve_files(&[], Some("key"), &cache, 4, &|_, _, _| {
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        });

        assert!(outcome.resolutions.is_empty());
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 0);
        assert_eq!(outcome.hits, 0);
        std::fs::remove_dir_all(dir).ok();
    }
}

