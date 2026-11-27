use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use storage::InstanceRow;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn mtime_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 目录体积只统计普通文件，且遇符号链接直接跳过，避免环。
fn dir_size(path: &Path, budget: &mut u64) -> u64 {
    if *budget == 0 {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            total += dir_size(&entry.path(), budget);
        } else if ft.is_file() {
            if let Ok(meta) = entry.metadata() {
                total += meta.len();
                *budget = budget.saturating_sub(meta.len().min(*budget));
            }
        }
    }
    total
}

fn count_jars(dir: &Path) -> i64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case("jar"))
                .unwrap_or(false)
        })
        .count() as i64
}

fn detect_loader(json: &Value) -> (Option<String>, Option<String>) {
    let Some(libs) = json.get("libraries").and_then(|v| v.as_array()) else {
        return (None, None);
    };
    for lib in libs {
        let Some(name) = lib.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let mut parts = name.split(':');
        let group = parts.next().unwrap_or("");
        let artifact = parts.next().unwrap_or("");
        let version = parts.next().unwrap_or("");
        match (group, artifact) {
            ("net.fabricmc", "fabric-loader") => {
                return (Some("Fabric".into()), Some(version.to_string()))
            }
            ("org.quiltmc", "quilt-loader") => {
                return (Some("Quilt".into()), Some(version.to_string()))
            }
            ("net.neoforged", "neoforge") => {
                return (Some("NeoForge".into()), Some(version.to_string()))
            }
            ("net.minecraftforge", "forge") => {
                // forge 的版本号形如 1.20.1-47.4.20，只留加载器自身的版本
                let v = version.rsplit('-').next().unwrap_or(version);
                return (Some("Forge".into()), Some(v.to_string()));
            }
            _ => {}
        }
    }
    (None, None)
}

fn mc_version(json: &Value, dir_name: &str) -> Option<String> {
    if let Some(parent) = json.get("inheritsFrom").and_then(|v| v.as_str()) {
        return Some(parent.to_string());
    }
    if let Some(id) = json.get("id").and_then(|v| v.as_str()) {
        if id.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            return Some(id.to_string());
        }
    }
    if dir_name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        return Some(dir_name.to_string());
    }
    None
}

fn scan_one(dir: &Path, dir_name: &str) -> Option<InstanceRow> {
    let json_path = dir.join(format!("{dir_name}.json"));
    let raw = std::fs::read(&json_path).ok()?;
    let json: Value = serde_json::from_slice(&raw).ok()?;

    let name = json
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or(dir_name)
        .to_string();
    let (loader, loader_version) = detect_loader(&json);

    let mut budget = 64 * 1024 * 1024 * 1024u64; // 单实例统计上限 64 GB
    let size_bytes = dir_size(dir, &mut budget) as i64;

    Some(InstanceRow {
        id: dir_name.to_string(),
        name,
        path: dir.to_string_lossy().to_string(),
        mc_version: mc_version(&json, dir_name),
        loader,
        loader_version,
        pack_version: None,
        mod_count: count_jars(&dir.join("mods")),
        size_bytes,
        last_modified_ms: mtime_ms(dir),
        json_sha1: core_hash::sha1_file(&json_path).ok(),
    })
}

/// 目录里没有版本 JSON、但有账本时，用账本合成一行。
///
/// `.mrpack` 里没有 Minecraft 本体，M3 装上之前实例只有账本；
/// 不收这一条，导入完的实例在列表里就是隐形的。
fn ledger_row(dir: &Path, dir_name: &str) -> Option<InstanceRow> {
    let ledger_path = dir
        .join(".nextstation")
        .join(core_pack::ledger::DETAILS_FILE);
    let details = core_pack::ledger::read(&ledger_path).ok()?;
    let mut budget = 64 * 1024 * 1024 * 1024u64;
    let size_bytes = dir_size(dir, &mut budget) as i64;
    Some(InstanceRow {
        id: dir_name.to_string(),
        name: details.pack.name.clone(),
        path: dir.to_string_lossy().to_string(),
        mc_version: non_empty(&details.pack.minecraft),
        loader: Some(details.pack.loader.kind.display().to_string()),
        loader_version: non_empty(&details.pack.loader.version),
        pack_version: non_empty(&details.pack.version_name),
        mod_count: count_jars(&dir.join("mods")),
        size_bytes,
        last_modified_ms: mtime_ms(dir),
        json_sha1: core_hash::sha1_file(&ledger_path).ok(),
    })
}

fn non_empty(value: &str) -> Option<String> {
    if value.trim().is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

/// 共享原版底座（`versions/1.21.1`）的标记文件。
/// 带这个标记的目录是"安装材料"，不是实例，扫描时跳过。
pub const BASE_MARKER: &str = ".nextstation-base";

pub fn scan_versions(versions_dir: &Path) -> Vec<InstanceRow> {
    let Ok(entries) = std::fs::read_dir(versions_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else {
            continue;
        };
        let dir = entry.path();
        // 共享的原版底座（versions/1.21.1）不是实例：它只是给安装器和合并用的图纸。
        if dir.join(BASE_MARKER).is_file() {
            continue;
        }
        let mut row = scan_one(&dir, &name);
        if let Some(from_ledger) = ledger_row(&dir, &name) {
            match row.as_mut() {
                // 版本 JSON 决定加载器真相，账本决定用户看到的名字与包版本。
                Some(existing) => {
                    existing.name = from_ledger.name;
                    existing.pack_version = from_ledger.pack_version;
                }
                None => row = Some(from_ledger),
            }
        }
        if let Some(row) = row {
            out.push(row);
        }
    }
    out.sort_by(|a, b| b.last_modified_ms.cmp(&a.last_modified_ms));
    out
}

/// 软件根目录下的 `.minecraft/versions`。根目录由启动时探针决定，不靠 exe 反推。
pub fn versions_dir(root: &Path) -> PathBuf {
    root.join(".minecraft").join("versions")
}

#[derive(Debug)]
pub enum DeleteError {
    UnsafeId,
    NotFound,
    NotAnInstance,
    Symlink,
    Unsupported,
    Io(std::io::Error),
}

impl DeleteError {
    pub fn code(&self) -> &'static str {
        match self {
            DeleteError::UnsafeId => "unsafe_id",
            DeleteError::NotFound => "not_found",
            DeleteError::NotAnInstance => "not_an_instance",
            DeleteError::Symlink => "symlink",
            DeleteError::Unsupported => "unsupported",
            DeleteError::Io(_) => "io",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            DeleteError::UnsafeId => "id must be a single path component".into(),
            DeleteError::NotFound => "instance directory not found".into(),
            DeleteError::NotAnInstance => "directory has neither version json nor ledger".into(),
            DeleteError::Symlink => "refusing to follow a symlink".into(),
            DeleteError::Unsupported => "recycle bin is only available on Windows".into(),
            DeleteError::Io(e) => e.to_string(),
        }
    }
}

/// 定位并校验实例目录：只允许 `versions/` 下的单层目录，且必须像实例
/// （有 `<id>.json` 或 `.nextstation/pack-details.json`），避免误删别的目录。
fn instance_dir(root: &Path, id: &str) -> Result<PathBuf, DeleteError> {
    let mut parts = Path::new(id).components();
    let single = matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(name)), None) if name == std::ffi::OsStr::new(id)
    );
    if !single {
        return Err(DeleteError::UnsafeId);
    }

    let dir = versions_dir(root).join(id);
    let meta = std::fs::symlink_metadata(&dir).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            DeleteError::NotFound
        } else {
            DeleteError::Io(e)
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(DeleteError::Symlink);
    }
    if !meta.is_dir() {
        return Err(DeleteError::NotAnInstance);
    }

    let has_version_json = dir.join(format!("{id}.json")).is_file();
    let has_ledger = dir
        .join(".nextstation")
        .join(core_pack::ledger::DETAILS_FILE)
        .is_file();
    if !has_version_json && !has_ledger {
        return Err(DeleteError::NotAnInstance);
    }
    Ok(dir)
}

fn dir_size_of(dir: &Path) -> u64 {
    let mut budget = 64 * 1024 * 1024 * 1024u64;
    dir_size(dir, &mut budget)
}

/// 彻底删除：直接移出文件系统，不可撤销。
pub fn delete_instance(root: &Path, id: &str) -> Result<(PathBuf, u64), DeleteError> {
    let dir = instance_dir(root, id)?;
    let freed = dir_size_of(&dir);
    std::fs::remove_dir_all(&dir).map_err(DeleteError::Io)?;
    Ok((dir, freed))
}

/// 移至系统回收站：可从 Explorer 恢复。
pub fn trash_instance(root: &Path, id: &str) -> Result<(PathBuf, u64), DeleteError> {
    let dir = instance_dir(root, id)?;
    let freed = dir_size_of(&dir);
    recycle::move_to_recycle_bin(&dir)?;
    Ok((dir, freed))
}

#[cfg(windows)]
mod recycle {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{
        SHFileOperationW, SHFILEOPSTRUCTW, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION,
        FOF_NOERRORUI, FOF_SILENT,
    };

    use super::DeleteError;

    pub fn move_to_recycle_bin(path: &Path) -> Result<(), DeleteError> {
        // SHFileOperationW 要双零结尾的宽字符串。
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        wide.push(0);
        wide.push(0);
        let flags = (FOF_ALLOWUNDO.0
            | FOF_NOCONFIRMATION.0
            | FOF_NOERRORUI.0
            | FOF_SILENT.0) as u16;
        let mut op = SHFILEOPSTRUCTW {
            wFunc: FO_DELETE,
            pFrom: PCWSTR(wide.as_ptr()),
            fFlags: flags,
            ..Default::default()
        };
        let rc = unsafe { SHFileOperationW(&mut op) };
        if rc != 0 || path.exists() {
            return Err(DeleteError::Io(std::io::Error::other(format!(
                "SHFileOperation rc=0x{rc:X}"
            ))));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod recycle {
    use std::path::Path;

    use super::DeleteError;

    pub fn move_to_recycle_bin(_path: &Path) -> Result<(), DeleteError> {
        Err(DeleteError::Unsupported)
    }
}

pub fn scan_and_store(db: &mut storage::Db, versions: &Path) -> Result<Vec<InstanceRow>, String> {
    let rows = scan_versions(versions);
    let at = now_ms();
    for row in &rows {
        db.upsert(row, at).map_err(|e| e.to_string())?;
    }
    let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
    db.retain_only(&ids).map_err(|e| e.to_string())?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("instances-{tag}-{nanos}"));
        std::fs::create_dir_all(versions_dir(&dir)).unwrap();
        dir
    }

    fn make_instance(root: &Path, id: &str) -> PathBuf {
        let dir = versions_dir(root).join(id);
        std::fs::create_dir_all(dir.join(".nextstation")).unwrap();
        std::fs::write(
            dir.join(".nextstation")
                .join(core_pack::ledger::DETAILS_FILE),
            b"{}",
        )
        .unwrap();
        std::fs::write(dir.join("blob.bin"), vec![0u8; 256]).unwrap();
        dir
    }

    #[test]
    fn deletes_instance_directory() {
        let root = temp_root("delete");
        let dir = make_instance(&root, "Sample-Pack-v1");
        let (removed, freed) = delete_instance(&root, "Sample-Pack-v1").unwrap();
        assert_eq!(removed, dir);
        assert!(!dir.exists());
        assert!(freed >= 256);
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn rejects_path_traversal_and_empty_ids() {
        let root = temp_root("unsafe");
        for id in ["../evil", "a/b", "a\\b", "..", ".", "", "C:tmp"] {
            assert!(
                matches!(delete_instance(&root, id), Err(DeleteError::UnsafeId)),
                "should reject {id:?}"
            );
        }
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn refuses_directory_that_is_not_an_instance() {
        let root = temp_root("plain");
        std::fs::create_dir_all(versions_dir(&root).join("random-folder")).unwrap();
        assert!(matches!(
            delete_instance(&root, "random-folder"),
            Err(DeleteError::NotAnInstance)
        ));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn missing_instance_reports_not_found() {
        let root = temp_root("missing");
        assert!(matches!(
            delete_instance(&root, "nope-v1"),
            Err(DeleteError::NotFound)
        ));
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn trash_rejects_path_traversal() {
        let root = temp_root("trash-unsafe");
        for id in ["../evil", "a/b", ".", ""] {
            assert!(
                matches!(trash_instance(&root, id), Err(DeleteError::UnsafeId)),
                "should reject {id:?}"
            );
        }
        std::fs::remove_dir_all(root).ok();
    }
}
