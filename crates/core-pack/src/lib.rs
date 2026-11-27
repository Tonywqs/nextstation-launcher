//! 整合包解析、账本、安全解压。
//!
//! 只做「怎么读」和「怎么记」，不负责下载、不负责合并。下载在 `providers`，
//! 合并在 `core-merge`，两者都还没建。

pub mod curseforge;
pub mod extract;
pub mod ledger;
pub mod model;
pub mod mrpack;
pub mod path;

pub use model::*;

use std::io::{Read, Seek};
use std::path::Path;

pub const MODRINTH_INDEX: &str = "modrinth.index.json";
pub const CF_MANIFEST: &str = "manifest.json";

#[derive(Debug)]
pub enum PackError {
    /// zip 能开，但既没有 `modrinth.index.json` 也没有 `manifest.json`。
    NotAPack,
    BadJson(String),
    UnsafePath(String),
    TooLarge(String),
    Unsupported(String),
    Io(std::io::Error),
    Zip(zip::result::ZipError),
}

impl PackError {
    /// 前端按这个码查文案，不要把 detail 直接展示给用户（`T1`）。
    pub fn code(&self) -> &'static str {
        match self {
            PackError::NotAPack => "not_a_pack",
            PackError::BadJson(_) => "bad_json",
            PackError::UnsafePath(_) => "unsafe_path",
            PackError::TooLarge(_) => "too_large",
            PackError::Unsupported(_) => "unsupported",
            PackError::Io(_) => "io",
            PackError::Zip(_) => "bad_zip",
        }
    }

    pub fn detail(&self) -> String {
        match self {
            PackError::NotAPack => "no modrinth.index.json / manifest.json".into(),
            PackError::BadJson(s) => s.clone(),
            PackError::UnsafePath(s) => s.clone(),
            PackError::TooLarge(s) => s.clone(),
            PackError::Unsupported(s) => s.clone(),
            PackError::Io(e) => e.to_string(),
            PackError::Zip(e) => e.to_string(),
        }
    }
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code(), self.detail())
    }
}

impl std::error::Error for PackError {}

impl From<std::io::Error> for PackError {
    fn from(value: std::io::Error) -> Self {
        PackError::Io(value)
    }
}

impl From<zip::result::ZipError> for PackError {
    fn from(value: zip::result::ZipError) -> Self {
        PackError::Zip(value)
    }
}

pub fn parse_file(path: &Path) -> Result<PackManifest, PackError> {
    let file = std::fs::File::open(path)?;
    parse_reader(file)
}

/// 从任意可寻址 reader 解析；单测直接喂 `Cursor<Vec<u8>>`，不落盘。
pub fn parse_reader<R: Read + Seek>(reader: R) -> Result<PackManifest, PackError> {
    let mut archive = zip::ZipArchive::new(reader)?;
    let has_modrinth = archive.file_names().any(|n| n == MODRINTH_INDEX);
    if has_modrinth {
        let mut f = archive.by_name(MODRINTH_INDEX)?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        return mrpack::parse_index(&buf);
    }
    let has_cf = archive.file_names().any(|n| n == CF_MANIFEST);
    if has_cf {
        let mut f = archive.by_name(CF_MANIFEST)?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        return curseforge::parse_manifest(&buf);
    }
    Err(PackError::NotAPack)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, data) in entries {
                w.start_file(*name, opts).unwrap();
                w.write_all(data).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    fn mrpack_bytes() -> Vec<u8> {
        let index = serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": "v1",
            "name": "Zip Pack",
            "files": [{ "path": "mods/a.jar", "hashes": { "sha1": "aa" }, "fileSize": 1 }],
            "dependencies": { "minecraft": "1.20.1" }
        });
        make_zip(&[
            (
                MODRINTH_INDEX,
                serde_json::to_string(&index).unwrap().as_bytes(),
            ),
            ("overrides/config/a.toml", b"x = 1"),
        ])
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("core-pack-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_mrpack_zip() {
        let bytes = mrpack_bytes();
        let m = parse_reader(Cursor::new(bytes)).unwrap();
        assert_eq!(m.pack.name, "Zip Pack");
        assert_eq!(m.pack.loader.kind, LoaderKind::Vanilla);
    }

    #[test]
    fn rejects_plain_zip() {
        let bytes = make_zip(&[("readme.txt", b"hi")]);
        assert!(matches!(
            parse_reader(Cursor::new(bytes)),
            Err(PackError::NotAPack)
        ));
    }

    #[test]
    fn rejects_broken_json() {
        let bytes = make_zip(&[(MODRINTH_INDEX, b"{not json")]);
        assert!(matches!(
            parse_reader(Cursor::new(bytes)),
            Err(PackError::BadJson(_))
        ));
    }

    #[test]
    fn extracts_only_overrides() {
        let bytes = mrpack_bytes();
        let dir = temp_dir("extract");
        let zip_path = dir.join("pack.mrpack");
        std::fs::write(&zip_path, &bytes).unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();

        let report = extract::extract_overrides(
            &zip_path,
            &["overrides".to_string()],
            &dest,
            &extract::Limits::default(),
            &mut |_, _| {},
        )
        .unwrap();
        assert_eq!(report.files, vec!["config/a.toml"]);
        assert!(dest.join("config").join("a.toml").exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn refuses_zip_slip_in_overrides() {
        let bytes = make_zip(&[
            (MODRINTH_INDEX, b"{}"),
            ("overrides/../../evil.txt", b"pwn"),
        ]);
        let dir = temp_dir("slip");
        let zip_path = dir.join("bad.mrpack");
        std::fs::write(&zip_path, &bytes).unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        let err = extract::extract_overrides(
            &zip_path,
            &["overrides".to_string()],
            &dest,
            &extract::Limits::default(),
            &mut |_, _| {},
        )
        .unwrap_err();
        assert!(matches!(err, PackError::UnsafePath(_)));
        assert!(!dest.join("evil.txt").exists());
        std::fs::remove_dir_all(dir).ok();
    }
}
