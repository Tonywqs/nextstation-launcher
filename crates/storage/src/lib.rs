use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceRow {
    pub id: String,
    pub name: String,
    pub path: String,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    /// 整合包自己的版本（`pack-details.json` 的 `versionName`），不是加载器版本。
    pub pack_version: Option<String>,
    pub mod_count: i64,
    pub size_bytes: i64,
    pub last_modified_ms: i64,
    pub json_sha1: Option<String>,
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS instances (
                id              TEXT PRIMARY KEY,
                name            TEXT NOT NULL,
                path            TEXT NOT NULL,
                mc_version      TEXT,
                loader          TEXT,
                loader_version  TEXT,
                pack_version    TEXT,
                mod_count       INTEGER NOT NULL DEFAULT 0,
                size_bytes      INTEGER NOT NULL DEFAULT 0,
                last_modified_ms INTEGER NOT NULL DEFAULT 0,
                json_sha1       TEXT,
                scanned_at_ms   INTEGER NOT NULL DEFAULT 0
            );",
        )?;
        // 旧库补列：`CREATE TABLE IF NOT EXISTS` 不会改已存在的表。
        let has_pack_version = {
            let mut stmt = conn.prepare("PRAGMA table_info(instances)")?;
            let names = stmt.query_map([], |r| r.get::<_, String>(1))?;
            let found = names.filter_map(Result::ok).any(|name| name == "pack_version");
            found
        };
        if !has_pack_version {
            conn.execute("ALTER TABLE instances ADD COLUMN pack_version TEXT", [])?;
        }
        Ok(Self { conn })
    }

    pub fn upsert(&mut self, row: &InstanceRow, scanned_at_ms: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO instances
                (id, name, path, mc_version, loader, loader_version,
                 mod_count, size_bytes, last_modified_ms, json_sha1, scanned_at_ms, pack_version)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
             ON CONFLICT(id) DO UPDATE SET
                name=excluded.name,
                path=excluded.path,
                mc_version=excluded.mc_version,
                loader=excluded.loader,
                loader_version=excluded.loader_version,
                mod_count=excluded.mod_count,
                size_bytes=excluded.size_bytes,
                last_modified_ms=excluded.last_modified_ms,
                json_sha1=excluded.json_sha1,
                scanned_at_ms=excluded.scanned_at_ms,
                pack_version=excluded.pack_version",
            params![
                row.id,
                row.name,
                row.path,
                row.mc_version,
                row.loader,
                row.loader_version,
                row.mod_count,
                row.size_bytes,
                row.last_modified_ms,
                row.json_sha1,
                scanned_at_ms,
                row.pack_version,
            ],
        )?;
        Ok(())
    }

    pub fn list(&self) -> rusqlite::Result<Vec<InstanceRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, path, mc_version, loader, loader_version,
                    mod_count, size_bytes, last_modified_ms, json_sha1, pack_version
             FROM instances ORDER BY last_modified_ms DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(InstanceRow {
                id: r.get(0)?,
                name: r.get(1)?,
                path: r.get(2)?,
                mc_version: r.get(3)?,
                loader: r.get(4)?,
                loader_version: r.get(5)?,
                mod_count: r.get(6)?,
                size_bytes: r.get(7)?,
                last_modified_ms: r.get(8)?,
                json_sha1: r.get(9)?,
                pack_version: r.get(10)?,
            })
        })?;
        rows.collect()
    }

    pub fn remove(&mut self, id: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM instances WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// 只在扫描结果里不存在的实例会被清掉，避免把用户手动挪走的目录误判成删除。
    pub fn retain_only(&mut self, ids: &[String]) -> rusqlite::Result<()> {
        if ids.is_empty() {
            self.conn.execute("DELETE FROM instances", [])?;
            return Ok(());
        }
        let list = ids
            .iter()
            .map(|id| format!("'{}'", id.replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(",");
        self.conn
            .execute(&format!("DELETE FROM instances WHERE id NOT IN ({list})"), [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_db(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("storage-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("index.db")
    }

    fn row() -> InstanceRow {
        InstanceRow {
            id: "sample".into(),
            name: "Sample Pack".into(),
            path: "versions/sample".into(),
            mc_version: Some("1.20.1".into()),
            loader: Some("Forge".into()),
            loader_version: Some("47.4.20".into()),
            pack_version: Some("v1".into()),
            mod_count: 0,
            size_bytes: 0,
            last_modified_ms: 1,
            json_sha1: None,
        }
    }

    #[test]
    fn adds_pack_version_column_to_old_table() {
        let path = temp_db("migrate");
        {
            // 0.1.51 之前的表结构，没有 pack_version。
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE instances (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL,
                    mc_version TEXT, loader TEXT, loader_version TEXT,
                    mod_count INTEGER NOT NULL DEFAULT 0,
                    size_bytes INTEGER NOT NULL DEFAULT 0,
                    last_modified_ms INTEGER NOT NULL DEFAULT 0,
                    json_sha1 TEXT, scanned_at_ms INTEGER NOT NULL DEFAULT 0
                );",
            )
            .unwrap();
        }

        let mut db = Db::open(&path).unwrap();
        db.upsert(&row(), 1).unwrap();
        let rows = db.list().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pack_version.as_deref(), Some("v1"));

        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
