use std::io::Read;
use std::path::Path;

use crate::path;
use crate::PackError;

#[derive(Debug, Clone)]
pub struct Limits {
    pub max_entries: usize,
    pub max_total_bytes: u64,
    pub max_entry_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 20_000,
            // overrides 只放配置与脚本，4 GB 已经很宽。
            max_total_bytes: 4 * 1024 * 1024 * 1024,
            max_entry_bytes: 1024 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Default)]
pub struct ExtractReport {
    pub files: Vec<String>,
    pub bytes: u64,
}

/// 解出 overrides 前缀下的文件到 `dest`。
///
/// 所有条目都过一遍 `path::normalize`，所以 `../`、绝对路径、盘符、保留名
/// 一律拒绝；压缩炸弹靠总量与单文件上限挡住。
pub fn extract_overrides(
    zip_path: &Path,
    prefixes: &[String],
    dest: &Path,
    limits: &Limits,
    on_bytes: &mut dyn FnMut(u64, u64),
) -> Result<ExtractReport, PackError> {
    let file = std::fs::File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    if archive.len() > limits.max_entries {
        return Err(PackError::TooLarge(format!(
            "{} entries > {}",
            archive.len(),
            limits.max_entries
        )));
    }

    let mut report = ExtractReport::default();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        if let Some(mode) = entry.unix_mode() {
            if mode & 0o170000 == 0o120000 {
                return Err(PackError::UnsafePath(format!(
                    "symlink entry: {}",
                    entry.name()
                )));
            }
        }

        let raw = entry.name().to_string();
        let Some(stripped) = prefixes.iter().find_map(|p| path::strip_prefix(&raw, p)) else {
            continue;
        };
        let rel = path::normalize(stripped)?;
        if entry.size() > limits.max_entry_bytes {
            return Err(PackError::TooLarge(raw));
        }

        let target = dest.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = std::fs::File::create(&target)?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = entry.read(&mut buf)?;
            if n == 0 {
                break;
            }
            report.bytes += n as u64;
            if report.bytes > limits.max_total_bytes {
                return Err(PackError::TooLarge(format!(
                    "overrides exceed {} bytes",
                    limits.max_total_bytes
                )));
            }
            std::io::Write::write_all(&mut out, &buf[..n])?;
            on_bytes(n as u64, n as u64);
        }
        report.files.push(rel);
    }
    Ok(report)
}

/// 把 zip 里所有条目名读出来（诊断用，不解压）。
pub fn list_names(zip_path: &Path) -> Result<Vec<String>, PackError> {
    let file = std::fs::File::open(zip_path)?;
    let archive = zip::ZipArchive::new(file)?;
    Ok(archive.file_names().map(|s| s.to_string()).collect())
}

