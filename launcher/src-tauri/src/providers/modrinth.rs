use serde::Deserialize;

use super::cache::{JsonCache, GAME_VERSIONS_TTL_MS, SEARCH_TTL_MS, VERSIONS_TTL_MS};
use super::{GameVersionInfo, PackCard, PackPage, PackVersion, ResolvedPack, VersionFile};

const BASE: &str = "https://api.modrinth.com/v2";

#[derive(Deserialize)]
struct SearchResponse {
    hits: Vec<Hit>,
    #[serde(default)]
    total_hits: u64,
}

#[derive(Deserialize)]
struct Hit {
    project_id: String,
    slug: Option<String>,
    title: String,
    description: String,
    author: Option<String>,
    downloads: u64,
    icon_url: Option<String>,
    date_modified: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    versions: Vec<String>,
}

#[derive(Deserialize)]
struct Version {
    id: String,
    name: String,
    version_number: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    date_published: Option<String>,
    downloads: u64,
    #[serde(default)]
    files: Vec<File>,
}

#[derive(Deserialize)]
struct TagVersion {
    version: String,
    #[serde(default)]
    version_type: String,
    #[serde(default)]
    date: String,
}

#[derive(Deserialize)]
struct File {
    url: String,
    filename: String,
    #[serde(default)]
    hashes: Hashes,
    size: u64,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize, Default)]
struct Hashes {
    sha1: Option<String>,
}

fn parse<T: for<'de> Deserialize<'de>>(value: serde_json::Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| crate::log::err("modrinthJson", e))
}

pub fn search(
    query: &str,
    limit: usize,
    offset: usize,
    game_version: Option<&str>,
    loader: Option<&str>,
    force: bool,
    cache: &JsonCache,
) -> Result<PackPage, String> {
    let mut url = reqwest::Url::parse(&format!("{BASE}/search"))
        .map_err(|e| crate::log::err("modrinthUrl", e))?;
    let mut facets = vec!["[\"project_type:modpack\"]".to_string()];
    if let Some(version) = game_version.filter(|v| !v.is_empty()) {
        facets.push(format!("[\"versions:{version}\"]"));
    }
    if let Some(loader) = loader.filter(|v| !v.is_empty()) {
        facets.push(format!("[\"categories:{}\"]", loader.to_ascii_lowercase()));
    }
    url.query_pairs_mut()
        .append_pair("query", query)
        .append_pair("limit", &limit.to_string())
        .append_pair("offset", &offset.to_string())
        .append_pair("facets", &format!("[{}]", facets.join(",")));
    let data: SearchResponse = parse(cache.get(url.as_str(), &[], SEARCH_TTL_MS, force)?)?;
    let items = data
        .hits
        .into_iter()
        .map(|hit| PackCard {
            provider: "modrinth".into(),
            id: hit.project_id,
            slug: hit.slug,
            name: hit.title,
            author: hit.author.unwrap_or_default(),
            description: hit.description,
            downloads: hit.downloads,
            icon_url: hit.icon_url.filter(|url| !url.trim().is_empty()),
            updated_at: hit.date_modified.unwrap_or_default(),
            game_versions: hit.versions,
            loaders: hit
                .categories
                .into_iter()
                .filter(|c| matches!(c.as_str(), "forge" | "fabric" | "quilt" | "neoforge"))
                .collect(),
            url: None,
        })
        .collect();
    Ok(PackPage {
        provider: "modrinth".into(),
        items,
        total: data.total_hits,
        offset: offset as u64,
    })
}

pub fn versions(
    project_id: &str,
    force: bool,
    cache: &JsonCache,
) -> Result<Vec<PackVersion>, String> {
    let url = reqwest::Url::parse(&format!("{BASE}/project/{project_id}/version"))
        .map_err(|e| crate::log::err("modrinthUrl", e))?;
    let list: Vec<Version> = parse(cache.get(url.as_str(), &[], VERSIONS_TTL_MS, force)?)?;
    Ok(list.into_iter().map(map_version).collect())
}

pub fn game_versions(cache: &JsonCache) -> Result<Vec<GameVersionInfo>, String> {
    let url = reqwest::Url::parse(&format!("{BASE}/tag/game_version"))
        .map_err(|e| crate::log::err("modrinthUrl", e))?;
    let value = cache.get(url.as_str(), &[], GAME_VERSIONS_TTL_MS, false)?;
    let mut list: Vec<TagVersion> = parse(value)?;
    list.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(list
        .into_iter()
        .map(|v| GameVersionInfo {
            version: v.version,
            kind: v.version_type,
            date: v.date,
        })
        .collect())
}

pub fn resolve_install(version_id: &str) -> Result<ResolvedPack, String> {
    let url = reqwest::Url::parse(&format!("{BASE}/version/{version_id}"))
        .map_err(|e| crate::log::err("modrinthUrl", e))?;
    let version: Version = parse(
        super::client()?
            .get(url)
            .header("Accept", "application/json")
            .send()
            .map_err(|e| crate::log::err("modrinthConnect", e))?
            .json::<serde_json::Value>()
            .map_err(|e| crate::log::err("modrinthJson", e))?,
    )?;
    let file = version
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| version.files.first())
        .ok_or_else(|| "modrinth version has no files".to_string())?;
    Ok(ResolvedPack {
        provider: "modrinth".into(),
        file_name: file.filename.clone(),
        urls: vec![file.url.clone()],
        sha1: file.hashes.sha1.clone(),
        size: file.size,
        version_name: version.version_number.clone(),
    })
}

fn map_version(v: Version) -> PackVersion {
    PackVersion {
        provider: "modrinth".into(),
        version_id: v.id,
        name: v.name,
        version_number: v.version_number,
        game_versions: v.game_versions,
        loaders: v.loaders,
        published_at: v.date_published.unwrap_or_default(),
        downloads: v.downloads,
        files: v
            .files
            .into_iter()
            .map(|f| VersionFile {
                name: f.filename,
                url: Some(f.url),
                sha1: f.hashes.sha1,
                size: f.size,
                primary: f.primary,
            })
            .collect(),
    }
}

