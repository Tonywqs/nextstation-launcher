use serde::Deserialize;

use crate::model::{
    Loader, LoaderKind, PackManifest, PackMeta, PendingFile, Provider,
};
use crate::path;
use crate::PackError;

const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    #[serde(default)]
    manifest_type: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    minecraft: Option<Minecraft>,
    #[serde(default)]
    files: Vec<FileRef>,
    #[serde(default)]
    overrides: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Minecraft {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    mod_loaders: Vec<ModLoader>,
}

#[derive(Deserialize)]
struct ModLoader {
    #[serde(default)]
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize)]
struct FileRef {
    // CurseForge 用的是全大写 ID，不是 projectId。
    #[serde(default, rename = "projectID")]
    project_id: i64,
    #[serde(default, rename = "fileID")]
    file_id: i64,
    #[serde(default)]
    required: bool,
}

pub fn parse_manifest(bytes: &[u8]) -> Result<PackManifest, PackError> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(PackError::TooLarge("manifest.json".into()));
    }
    let m: Manifest =
        serde_json::from_slice(bytes).map_err(|e| PackError::BadJson(e.to_string()))?;
    if let Some(kind) = m.manifest_type.as_deref() {
        if kind != "minecraftModpack" {
            return Err(PackError::Unsupported(format!("manifestType={kind}")));
        }
    }
    let mc = m.minecraft.ok_or_else(|| PackError::BadJson("minecraft missing".into()))?;
    let minecraft = mc
        .version
        .ok_or_else(|| PackError::BadJson("minecraft.version missing".into()))?;

    let primary = mc
        .mod_loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| mc.mod_loaders.first());
    let (kind, version) = match primary {
        Some(l) => parse_loader_id(&l.id),
        None => (LoaderKind::Vanilla, String::new()),
    };

    let pending = m
        .files
        .iter()
        .filter(|f| f.project_id > 0 && f.file_id > 0)
        .map(|f| PendingFile {
            project_id: f.project_id,
            file_id: f.file_id,
            required: f.required,
        })
        .collect();

    let overrides = m.overrides.unwrap_or_else(|| "overrides".into());
    let overrides = vec![path::normalize(&overrides)?];

    Ok(PackManifest {
        pack: PackMeta {
            provider: Provider::Curseforge,
            project_id: None,
            version_id: None,
            name: m.name.unwrap_or_else(|| "CurseForge pack".into()),
            version_name: m.version.unwrap_or_default(),
            minecraft,
            loader: Loader { kind, version },
        },
        // CF 清单不给文件名与哈希，模组只能等联网解析。
        entries: Vec::new(),
        pending,
        overrides,
    })
}

/// `forge-47.4.20` / `neoforge-21.1.0` / `fabric-0.15.11`。
fn parse_loader_id(id: &str) -> (LoaderKind, String) {
    let (name, version) = match id.split_once('-') {
        Some((n, v)) => (n, v.to_string()),
        None => (id, String::new()),
    };
    let kind = match name.to_ascii_lowercase().as_str() {
        "forge" => LoaderKind::Forge,
        "neoforge" => LoaderKind::NeoForge,
        "fabric" => LoaderKind::Fabric,
        "quilt" => LoaderKind::Quilt,
        _ => LoaderKind::Vanilla,
    };
    (kind, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> serde_json::Value {
        serde_json::json!({
            "manifestType": "minecraftModpack",
            "manifestVersion": 1,
            "name": "Better MC",
            "version": "v60",
            "minecraft": {
                "version": "1.20.1",
                "modLoaders": [{ "id": "forge-47.4.20", "primary": true }]
            },
            "files": [
                { "projectID": 238222, "fileID": 4567, "required": true },
                { "projectID": 0, "fileID": 0, "required": false }
            ]
        })
    }

    #[test]
    fn parses_manifest_into_pending() {
        let m = parse_manifest(&serde_json::to_vec(&sample()).unwrap()).unwrap();
        assert_eq!(m.pack.name, "Better MC");
        assert_eq!(m.pack.version_name, "v60");
        assert_eq!(m.pack.loader.kind, LoaderKind::Forge);
        assert_eq!(m.pack.loader.version, "47.4.20");
        assert!(m.entries.is_empty());
        assert_eq!(m.pending.len(), 1);
        assert_eq!(m.pending[0].project_id, 238222);
        assert_eq!(m.overrides, vec!["overrides"]);
    }

    #[test]
    fn rejects_other_manifest_types() {
        let mut v = sample();
        v["manifestType"] = serde_json::json!("somethingElse");
        assert!(matches!(
            parse_manifest(&serde_json::to_vec(&v).unwrap()),
            Err(PackError::Unsupported(_))
        ));
    }
}

