//! 整合包来源：Modrinth 与 CurseForge。
//!
//! 只做"查列表 / 查版本 / 解析下载地址"，不碰磁盘；下载与落盘在 `download.rs`。

pub mod cache;
pub mod curseforge;
pub mod modrinth;

use std::time::Duration;

use serde::Serialize;

const USER_AGENT: &str = "NextStation Launcher (local build)";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackCard {
    /// `modrinth` | `curseforge`
    pub provider: String,
    pub id: String,
    pub slug: Option<String>,
    pub name: String,
    pub author: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub updated_at: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackVersion {
    pub provider: String,
    pub version_id: String,
    pub name: String,
    pub version_number: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub published_at: String,
    pub downloads: u64,
    pub files: Vec<VersionFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionFile {
    pub name: String,
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: u64,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackPage {
    pub provider: String,
    pub items: Vec<PackCard>,
    pub total: u64,
    pub offset: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameVersionInfo {
    pub version: String,
    /// release | snapshot | alpha | beta
    pub kind: String,
    /// ISO 日期；CurseForge 补的条目没有日期，留空。
    pub date: String,
}

/// 选好要装的版本后，包里那个 zip 的位置。
#[derive(Debug, Clone)]
pub struct ResolvedPack {
    pub provider: String,
    pub file_name: String,
    /// 按优先级排列：API 给的地址（若有）+ CDN 直链变体。
    pub urls: Vec<String>,
    pub sha1: Option<String>,
    pub size: u64,
    pub version_name: String,
}

pub fn client() -> Result<reqwest::blocking::Client, String> {
    crate::netproxy::apply(reqwest::blocking::Client::builder())
        .timeout(Duration::from_secs(60))
        .user_agent(USER_AGENT)
        .build()
        .map_err(|e| crate::log::err("providerClient", e))
}

pub fn search(
    provider: &str,
    query: &str,
    limit: usize,
    offset: usize,
    game_version: Option<&str>,
    loader: Option<&str>,
    force: bool,
    cache: &cache::JsonCache,
    cf_key: Option<&str>,
) -> Result<PackPage, String> {
    match provider {
        "modrinth" => modrinth::search(query, limit, offset, game_version, loader, force, cache),
        "curseforge" => curseforge::search(
            query,
            limit,
            offset,
            game_version,
            loader,
            force,
            cache,
            cf_key,
        ),
        other => Err(format!("unknown provider: {other}")),
    }
}

pub fn versions(
    provider: &str,
    project_id: &str,
    force: bool,
    cache: &cache::JsonCache,
    cf_key: Option<&str>,
) -> Result<Vec<PackVersion>, String> {
    match provider {
        "modrinth" => modrinth::versions(project_id, force, cache),
        "curseforge" => curseforge::versions(project_id, force, cache, cf_key),
        other => Err(format!("unknown provider: {other}")),
    }
}

pub fn resolve_install(
    provider: &str,
    project_id: &str,
    version_id: &str,
    cf_key: Option<&str>,
) -> Result<ResolvedPack, String> {
    match provider {
        "modrinth" => modrinth::resolve_install(version_id),
        "curseforge" => curseforge::resolve_install(project_id, version_id, cf_key),
        other => Err(format!("unknown provider: {other}")),
    }
}

/// Minecraft 版本清单：Modrinth 为主，CurseForge 补缺（CF 没有日期，排后面）。
pub fn game_versions(
    cache: &cache::JsonCache,
    cf_key: Option<&str>,
) -> Result<Vec<GameVersionInfo>, String> {
    let mut list = modrinth::game_versions(cache)?;
    let mut known: std::collections::HashSet<String> =
        list.iter().map(|v| v.version.clone()).collect();
    if let Ok(extra) = curseforge::game_versions(cache, cf_key) {
        for version in extra {
            if known.insert(version.clone()) {
                list.push(GameVersionInfo {
                    version,
                    kind: "release".into(),
                    date: String::new(),
                });
            }
        }
    }
    Ok(list)
}

