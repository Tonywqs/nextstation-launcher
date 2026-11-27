//! 内容寻址缓存：`data/runtime/cache/objects/<sha1>`。
//!
//! 只负责"按哈希存取文件"和"硬链接进实例"，不判断什么该缓存
//! （那是 `core-pack` 的 `is_blob_candidate` 与上层策略）。

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use core_hash::Sha1Hasher;

/// 只有 256 KB 以下的文本才进缓存（`docs/02 §1.2`）。
pub const MAX_BLOB_BYTES: u64 = 256 * 1024;

const TEXT_EXT: &[&str] = &[
    "toml", "json", "jsonc", "json5", "cfg", "conf", "properties", "yaml", "yml", "txt", "zs",
    "js", "mcmeta", "snbt", "ini", "csv",
];

/// 文本原文才值得缓存做三向合并；jar 只记哈希，不进这里。
pub fn is_blob_candidate(rel: &str, size: u64) -> bool {
    if size == 0 || size > MAX_BLOB_BYTES {
        return false;
    }
    let top = rel.split('/').next().unwrap_or("");
    if !matches!(top, "config" | "kubejs" | "scripts" | "defaultconfigs") {
        return false;
    }
    let ext = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    TEXT_EXT.contains(&ext.as_str())
}

#[derive(Debug, Clone)]
pub struct Cache {
    objects: PathBuf,
}

impl Cache {
    /// `root` 是软件根目录（EXE 所在目录）。
    pub fn new(root: &Path) -> Self {
        Self {
            objects: root
                .join("data")
                .join("runtime")
                .join("cache")
                .join("objects"),
        }
    }

    pub fn objects_dir(&self) -> &Path {
        &self.objects
    }

    pub fn object_path(&self, sha1: &str) -> PathBuf {
        self.objects.join(sha1)
    }

    /// 在 objects 目录里创建一个空的临时文件，供分段下载预分配。
    pub fn create_temp(&self) -> std::io::Result<PathBuf> {
        fs::create_dir_all(&self.objects)?;
        let path = self.tmp_path();
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok(path)
    }

    /// 把已校验的临时文件提交成 `<sha1>` 对象。
    pub fn commit_temp(&self, temp: &Path, sha1: &str) -> std::io::Result<PathBuf> {
        let dest = self.object_path(sha1);
        self.commit(temp.to_path_buf(), &dest)?;
        Ok(dest)
    }

    pub fn has(&self, sha1: &str) -> bool {
        self.object_path(sha1).is_file()
    }

    pub fn put_bytes(&self, bytes: &[u8]) -> std::io::Result<(String, PathBuf)> {
        let sha1 = core_hash::sha1_bytes(bytes);
        let dest = self.object_path(&sha1);
        if dest.is_file() {
            return Ok((sha1, dest));
        }
        fs::create_dir_all(&self.objects)?;
        let tmp = self.tmp_path();
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        self.commit(tmp, &dest)?;
        Ok((sha1, dest))
    }

    /// 复制进缓存并返回 sha1 —— 边读边算，只读一遍源文件。
    pub fn put_file(&self, src: &Path) -> std::io::Result<(String, u64, PathBuf)> {
        fs::create_dir_all(&self.objects)?;
        let tmp = self.tmp_path();
        let mut source = fs::File::open(src)?;
        let mut target = fs::File::create(&tmp)?;
        let mut hasher = Sha1Hasher::new();
        let mut buf = [0u8; 64 * 1024];
        let mut size = 0u64;
        loop {
            let read = source.read(&mut buf)?;
            if read == 0 {
                break;
            }
            hasher.update(&buf[..read]);
            target.write_all(&buf[..read])?;
            size += read as u64;
        }
        target.sync_all()?;
        drop(target);
        let sha1 = hasher.finish();
        let dest = self.object_path(&sha1);
        self.commit(tmp, &dest)?;
        Ok((sha1, size, dest))
    }

    /// 从任意 reader 流式写入缓存（下载用），边写边算 sha1。
    pub fn put_reader<R: Read>(&self, reader: &mut R) -> std::io::Result<(String, u64, PathBuf)> {
        self.put_reader_with(reader, &mut |_| {})
    }

    /// 同上，额外回报每次读到的字节数（给下载进度用）。
    pub fn put_reader_with<R: Read>(
        &self,
        reader: &mut R,
        on_read: &mut dyn FnMut(u64),
    ) -> std::io::Result<(String, u64, PathBuf)> {
        let tmp = self.tmp_path();
        match self.stream_into(reader, &tmp, on_read) {
            Ok((sha1, size)) => {
                let dest = self.object_path(&sha1);
                self.commit(tmp, &dest)?;
                Ok((sha1, size, dest))
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp);
                Err(err)
            }
        }
    }

    fn stream_into<R: Read>(
        &self,
        reader: &mut R,
        tmp: &Path,
        on_read: &mut dyn FnMut(u64),
    ) -> std::io::Result<(String, u64)> {
        fs::create_dir_all(&self.objects)?;
        let mut target = fs::File::create(tmp)?;
        let mut hasher = Sha1Hasher::new();
        let mut buf = [0u8; 64 * 1024];
        let mut size = 0u64;
        loop {
            let read = reader.read(&mut buf)?;
            if read == 0 {
                break;
            }
            on_read(read as u64);
            hasher.update(&buf[..read]);
            target.write_all(&buf[..read])?;
            size += read as u64;
        }
        target.sync_all()?;
        drop(target);
        let sha1 = hasher.finish();
        Ok((sha1, size))
    }

    /// 硬链接进实例；跨卷或文件系统不支持时退回复制。
    pub fn link_into(&self, sha1: &str, dest: &Path) -> std::io::Result<()> {
        let object = self.object_path(sha1);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        if dest.exists() {
            return Ok(());
        }
        match fs::hard_link(&object, dest) {
            Ok(()) => Ok(()),
            Err(_) => fs::copy(&object, dest).map(|_| ()),
        }
    }

    fn tmp_path(&self) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        self.objects.join(format!(".tmp-{nanos}"))
    }

    fn commit(&self, tmp: PathBuf, dest: &Path) -> std::io::Result<()> {
        if dest.exists() {
            let _ = fs::remove_file(&tmp);
            return Ok(());
        }
        match fs::rename(&tmp, dest) {
            Ok(()) => Ok(()),
            // 并发写入同一个对象时，另一个线程可能已经先落盘。
            Err(_) if dest.exists() => {
                let _ = fs::remove_file(&tmp);
                Ok(())
            }
            Err(err) => {
                let _ = fs::remove_file(&tmp);
                Err(err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("core-cache-{tag}-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn put_bytes_is_content_addressed_and_idempotent() {
        let root = temp_root("bytes");
        let cache = Cache::new(&root);
        let (sha1, path) = cache.put_bytes(b"hello").unwrap();
        assert_eq!(sha1, core_hash::sha1_bytes(b"hello"));
        assert!(path.is_file());
        assert_eq!(fs::read(&path).unwrap(), b"hello");
        // 重复写入不报错、不产生第二份。
        let (again, _) = cache.put_bytes(b"hello").unwrap();
        assert_eq!(again, sha1);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn put_file_matches_sha1_and_size() {
        let root = temp_root("file");
        let cache = Cache::new(&root);
        let src = root.join("src.toml");
        let body = b"a = 1\nb = 2\n";
        fs::write(&src, body).unwrap();
        let (sha1, size, path) = cache.put_file(&src).unwrap();
        assert_eq!(sha1, core_hash::sha1_bytes(body));
        assert_eq!(size, body.len() as u64);
        assert_eq!(fs::read(path).unwrap(), body);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn link_into_creates_shared_file() {
        let root = temp_root("link");
        let cache = Cache::new(&root);
        let (sha1, _) = cache.put_bytes(b"shared").unwrap();
        let dest = root.join("instance").join("config").join("x.toml");
        cache.link_into(&sha1, &dest).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"shared");
        // 缓存本体还在；删实例不会杀掉缓存。
        assert!(cache.has(&sha1));
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn blob_candidates_follow_docs() {
        assert!(is_blob_candidate("config/a.toml", 100));
        assert!(is_blob_candidate("kubejs/server_scripts/x.js", 100));
        assert!(!is_blob_candidate("mods/a.jar", 100));
        assert!(!is_blob_candidate("resourcepacks/a.zip", 100));
        assert!(!is_blob_candidate("config/big.toml", MAX_BLOB_BYTES + 1));
        assert!(!is_blob_candidate("config/image.png", 100));
    }

    #[test]
    fn put_reader_streams_into_cache() {
        let root = temp_root("reader");
        let cache = Cache::new(&root);
        let mut body: &[u8] = b"streamed body";
        let (sha1, size, path) = cache.put_reader(&mut body).unwrap();
        assert_eq!(sha1, core_hash::sha1_bytes(b"streamed body"));
        assert_eq!(size, 13);
        assert_eq!(fs::read(path).unwrap(), b"streamed body");
        fs::remove_dir_all(root).ok();
    }
}
