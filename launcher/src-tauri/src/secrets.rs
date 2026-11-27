//! 凭据存储：目前只有 CurseForge Key。
//!
//! 用 Windows DPAPI（当前用户作用域）加密。密文放两处：
//! 1. `<软件根>/data/secrets.bin` —— 跟着这份副本走；
//! 2. `%LOCALAPPDATA%/NextStation Launcher/cf-key.bin` —— 本机所有副本共享。
//!
//! 第二处是全仓唯一允许落在 C 盘的文件，见 AGENTS §1。

use serde::Serialize;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CfKeyStatus {
    /// 是否已保存
    pub configured: bool,
    /// 末四位，只用于界面回显
    pub tail: String,
    /// 是否来自本机共享位置
    pub shared: bool,
}

impl CfKeyStatus {
    pub fn missing() -> Self {
        Self {
            configured: false,
            tail: String::new(),
            shared: false,
        }
    }
}

fn local_path(root: &Path) -> PathBuf {
    root.join("data/runtime/secrets.bin")
}

fn shared_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("NextStation Launcher").join("cf-key.bin"))
}

/// 读 Key：先看本机共享，再看本副本。返回 (key, 是否共享)。
pub fn load_cf_key(root: &Path) -> Option<(String, bool)> {
    let mut candidates: Vec<(PathBuf, bool)> = Vec::new();
    if let Some(p) = shared_path() {
        candidates.push((p, true));
    }
    candidates.push((local_path(root), false));

    for (path, shared) in candidates {
        let Ok(encrypted) = std::fs::read(&path) else {
            continue;
        };
        let Ok(plain) = unprotect(&encrypted) else {
            continue;
        };
        let Ok(key) = String::from_utf8(plain) else {
            continue;
        };
        let key = key.trim().to_string();
        if !key.is_empty() {
            return Some((key, shared));
        }
    }
    None
}

pub fn status(root: &Path) -> CfKeyStatus {
    match load_cf_key(root) {
        Some((key, shared)) => CfKeyStatus {
            configured: true,
            tail: tail_of(&key),
            shared,
        },
        None => CfKeyStatus::missing(),
    }
}

pub fn store_cf_key(root: &Path, key: &str, share: bool) -> Result<(), String> {
    let encrypted = protect(key.as_bytes())?;
    write_atomic(&local_path(root), &encrypted)?;

    if let Some(shared) = shared_path() {
        if share {
            write_atomic(&shared, &encrypted)?;
        } else {
            let _ = std::fs::remove_file(&shared);
        }
    }
    Ok(())
}

pub fn clear_cf_key(root: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(local_path(root));
    if let Some(shared) = shared_path() {
        let _ = std::fs::remove_file(shared);
    }
    Ok(())
}

pub fn tail_of(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let start = chars.len().saturating_sub(4);
    chars[start..].iter().collect()
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| crate::log::err("secretsDir", e))?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| crate::log::err("secretsWrite", e))?;
    std::fs::rename(&tmp, path).map_err(|e| crate::log::err("secretsReplace", e))?;
    Ok(())
}

pub(crate) fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| crate::log::err("dpapiEncrypt", e))?;
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut c_void)));
        Ok(bytes)
    }
}

pub(crate) fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| crate::log::err("dpapiDecrypt", e))?;
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut c_void)));
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_last_four() {
        assert_eq!(tail_of("abcdef"), "cdef");
        assert_eq!(tail_of("ab"), "ab");
        assert_eq!(tail_of(""), "");
    }

    #[test]
    fn dpapi_roundtrip() {
        let plain = b"curseforge-test-key";
        let encrypted = protect(plain).unwrap();
        assert_ne!(encrypted.as_slice(), plain);
        assert_eq!(unprotect(&encrypted).unwrap(), plain);
    }
}
