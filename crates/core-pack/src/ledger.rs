use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::{PackDetails, PackManifest, PackSummary};
use crate::PackError;

pub const LOCK_VERSION: u32 = 3;
pub const DETAILS_FILE: &str = "pack-details.json";
pub const SUMMARY_FILE: &str = "pack-summary.json";

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn read(path: &Path) -> Result<PackDetails, PackError> {
    let bytes = std::fs::read(path)?;
    let details: PackDetails =
        serde_json::from_slice(&bytes).map_err(|e| PackError::BadJson(e.to_string()))?;
    if details.lock_version > LOCK_VERSION {
        return Err(PackError::Unsupported(format!(
            "lockVersion {} > {}",
            details.lock_version, LOCK_VERSION
        )));
    }
    Ok(details)
}

/// 先写临时文件再改名。Windows 上 `rename` 不能覆盖已存在的文件，
/// 所以先删旧文件——中间有一个极短的空窗，导入阶段没有并发写账本，可以接受。
pub fn write(details: &PackDetails, path: &Path) -> Result<(), PackError> {
    let parent = path.parent().ok_or_else(|| {
        PackError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "no parent",
        ))
    })?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!("{DETAILS_FILE}.tmp"));
    let bytes =
        serde_json::to_vec_pretty(details).map_err(|e| PackError::BadJson(e.to_string()))?;
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn write_summary(
    manifest: &PackManifest,
    imported_at_ms: i64,
    path: &Path,
) -> Result<(), PackError> {
    let summary = PackSummary {
        name: manifest.pack.name.clone(),
        version_name: manifest.pack.version_name.clone(),
        minecraft: manifest.pack.minecraft.clone(),
        loader: manifest.pack.loader.kind.display().to_string(),
        loader_version: manifest.pack.loader.version.clone(),
        entries: manifest.entries.len(),
        pending: manifest.pending.len(),
        imported_at_ms,
    };
    let bytes =
        serde_json::to_vec_pretty(&summary).map_err(|e| PackError::BadJson(e.to_string()))?;
    std::fs::write(path, bytes)?;
    Ok(())
}

pub fn details_from_manifest(manifest: &PackManifest) -> PackDetails {
    PackDetails::from_manifest(manifest, now_ms())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Loader, LoaderKind, PackMeta, Provider};

    fn manifest() -> PackManifest {
        PackManifest {
            pack: PackMeta {
                provider: Provider::Modrinth,
                project_id: None,
                version_id: Some("v1".into()),
                name: "Test Pack".into(),
                version_name: "v1".into(),
                minecraft: "1.20.1".into(),
                loader: Loader {
                    kind: LoaderKind::Forge,
                    version: "47.4.20".into(),
                },
            },
            entries: Vec::new(),
            pending: Vec::new(),
            overrides: vec!["overrides".into()],
        }
    }

    fn temp_dir() -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("core-pack-test-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_then_reads_roundtrip() {
        let dir = temp_dir();
        let path = dir.join(DETAILS_FILE);
        let details = details_from_manifest(&manifest());
        write(&details, &path).unwrap();
        let back = read(&path).unwrap();
        assert_eq!(back, details);
        assert_eq!(back.lock_version, LOCK_VERSION);
        // 覆盖写一遍也必须成功（Windows rename 覆盖问题）。
        write(&details, &path).unwrap();
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn summary_is_human_readable() {
        let dir = temp_dir();
        let path = dir.join(SUMMARY_FILE);
        write_summary(&manifest(), 123, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"name\": \"Test Pack\""));
        assert!(text.contains("\"loader\": \"Forge\""));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rejects_newer_lock_version() {
        let dir = temp_dir();
        let path = dir.join(DETAILS_FILE);
        let mut details = details_from_manifest(&manifest());
        details.lock_version = LOCK_VERSION + 1;
        let bytes = serde_json::to_vec(&details).unwrap();
        std::fs::write(&path, bytes).unwrap();
        assert!(matches!(read(&path), Err(PackError::Unsupported(_))));
        std::fs::remove_dir_all(dir).ok();
    }
}

