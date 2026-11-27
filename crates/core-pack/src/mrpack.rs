use std::collections::BTreeMap;

use serde::Deserialize;

use crate::model::{
    Env, Loader, LoaderKind, ManifestEntry, PackManifest, PackMeta, Provider,
};
use crate::path;
use crate::PackError;

const MAX_INDEX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    #[serde(default)]
    version_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    files: Vec<IndexFile>,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexFile {
    path: String,
    #[serde(default)]
    hashes: Hashes,
    #[serde(default)]
    env: Option<EnvSpec>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    file_size: Option<u64>,
}

#[derive(Deserialize, Default)]
struct Hashes {
    #[serde(default)]
    sha1: Option<String>,
    #[serde(default)]
    sha512: Option<String>,
}

#[derive(Deserialize)]
struct EnvSpec {
    #[serde(default)]
    client: Option<String>,
    #[serde(default)]
    server: Option<String>,
}

pub fn parse_index(bytes: &[u8]) -> Result<PackManifest, PackError> {
    if bytes.len() as u64 > MAX_INDEX_BYTES {
        return Err(PackError::TooLarge("modrinth.index.json".into()));
    }
    let index: Index =
        serde_json::from_slice(bytes).map_err(|e| PackError::BadJson(e.to_string()))?;

    let minecraft = index
        .dependencies
        .get("minecraft")
        .cloned()
        .ok_or_else(|| PackError::BadJson("dependencies.minecraft missing".into()))?;
    let (kind, version) = parse_loader(&index.dependencies);

    let mut entries = Vec::with_capacity(index.files.len());
    for file in &index.files {
        let (env, optional) = map_env(file.env.as_ref());
        entries.push(ManifestEntry {
            path: path::normalize(&file.path)?,
            sha1: file.hashes.sha1.clone(),
            sha512: file.hashes.sha512.clone(),
            size: file.file_size,
            env,
            optional,
            downloads: file.downloads.clone(),
            origin: None,
        });
    }

    Ok(PackManifest {
        pack: PackMeta {
            provider: Provider::Modrinth,
            project_id: None,
            version_id: index.version_id.clone(),
            name: index.name.unwrap_or_else(|| "Modrinth pack".into()),
            version_name: index.version_id.unwrap_or_default(),
            minecraft,
            loader: Loader { kind, version },
        },
        entries,
        pending: Vec::new(),
        // 客户端启动器只解这两层；server-overrides 留给将来的服务端部署。
        overrides: vec!["overrides".into(), "client-overrides".into()],
    })
}

fn parse_loader(deps: &BTreeMap<String, String>) -> (LoaderKind, String) {
    if let Some(v) = deps.get("forge") {
        return (LoaderKind::Forge, v.clone());
    }
    if let Some(v) = deps.get("neoforge") {
        return (LoaderKind::NeoForge, v.clone());
    }
    if let Some(v) = deps.get("fabric-loader") {
        return (LoaderKind::Fabric, v.clone());
    }
    if let Some(v) = deps.get("quilt-loader") {
        return (LoaderKind::Quilt, v.clone());
    }
    (LoaderKind::Vanilla, String::new())
}

/// required / optional / unsupported → (env, optional)。
fn map_env(spec: Option<&EnvSpec>) -> (Env, bool) {
    let Some(spec) = spec else {
        return (Env::Both, false);
    };
    let client = spec.client.as_deref().unwrap_or("required");
    let server = spec.server.as_deref().unwrap_or("required");
    let client_ok = client != "unsupported";
    let server_ok = server != "unsupported";
    let optional = client == "optional" || server == "optional";
    match (client_ok, server_ok) {
        (true, true) => (Env::Both, optional),
        (true, false) => (Env::Client, optional),
        (false, true) => (Env::Server, optional),
        // 两边都不装：仍然记一条，避免账本丢文件；env 给 client 最保守。
        (false, false) => (Env::Client, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal() -> serde_json::Value {
        serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": "1.2.3",
            "name": "Test Pack",
            "files": [
                {
                    "path": "mods\\a.jar",
                    "hashes": { "sha1": "aa", "sha512": "bb" },
                    "fileSize": 42,
                    "downloads": ["https://example.invalid/a.jar"]
                },
                {
                    "path": "mods/server-only.jar",
                    "env": { "client": "unsupported", "server": "required" }
                },
                {
                    "path": "mods/opt.jar",
                    "env": { "client": "optional", "server": "required" }
                }
            ],
            "dependencies": { "minecraft": "1.20.1", "forge": "47.4.20" }
        })
    }

    #[test]
    fn parses_index() {
        let manifest = parse_index(&serde_json::to_vec(&minimal()).unwrap()).unwrap();
        assert_eq!(manifest.pack.name, "Test Pack");
        assert_eq!(manifest.pack.minecraft, "1.20.1");
        assert_eq!(manifest.pack.loader.kind, LoaderKind::Forge);
        assert_eq!(manifest.pack.loader.version, "47.4.20");
        assert_eq!(manifest.entries.len(), 3);
        assert_eq!(manifest.entries[0].path, "mods/a.jar");
        assert_eq!(manifest.entries[0].env, Env::Both);
        assert_eq!(manifest.entries[1].env, Env::Server);
        assert!(manifest.entries[2].optional);
        assert_eq!(manifest.overrides, vec!["overrides", "client-overrides"]);
    }

    #[test]
    fn rejects_parent_escape() {
        let mut v = minimal();
        v["files"][0]["path"] = serde_json::json!("../evil.jar");
        assert!(matches!(
            parse_index(&serde_json::to_vec(&v).unwrap()),
            Err(PackError::UnsafePath(_))
        ));
    }

    #[test]
    fn requires_minecraft_version() {
        let mut v = minimal();
        v["dependencies"] = serde_json::json!({ "forge": "47.4.20" });
        assert!(matches!(
            parse_index(&serde_json::to_vec(&v).unwrap()),
            Err(PackError::BadJson(_))
        ));
    }
}

