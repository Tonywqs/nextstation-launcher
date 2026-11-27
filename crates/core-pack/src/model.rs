use serde::{Deserialize, Serialize};

/// 整合包来源。`local` 用于"只有 zip、没有出处"的情况。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Curseforge,
    Modrinth,
    Local,
    Url,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoaderKind {
    Vanilla,
    Forge,
    NeoForge,
    Fabric,
    Quilt,
}

impl LoaderKind {
    pub fn display(self) -> &'static str {
        match self {
            LoaderKind::Vanilla => "Vanilla",
            LoaderKind::Forge => "Forge",
            LoaderKind::NeoForge => "NeoForge",
            LoaderKind::Fabric => "Fabric",
            LoaderKind::Quilt => "Quilt",
        }
    }
}

/// 账本里写 `"loader": { "type": "forge", "version": "47.4.20" }`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loader {
    #[serde(rename = "type")]
    pub kind: LoaderKind,
    pub version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Env {
    Client,
    Server,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Pack,
    User,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OnDiskState {
    Clean,
    UserModified,
    UserDeleted,
    Conflicted,
    Kept,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackMeta {
    pub provider: Provider,
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub name: String,
    pub version_name: String,
    pub minecraft: String,
    pub loader: Loader,
}

/// 可追溯的模组来源。CurseForge 只有 project/file 两个数字 ID。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    pub provider: Provider,
    pub project_id: Option<i64>,
    pub file_id: Option<i64>,
}

/// 包里声明的一个文件（尚未落盘）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    /// 相对路径，正斜杠，已归一化。
    pub path: String,
    pub sha1: Option<String>,
    pub sha512: Option<String>,
    pub size: Option<u64>,
    pub env: Env,
    pub optional: bool,
    pub downloads: Vec<String>,
    pub origin: Option<Origin>,
}

/// CurseForge 清单只给数字 ID，文件名和哈希要联网才拿得到。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingFile {
    pub project_id: i64,
    pub file_id: i64,
    pub required: bool,
}

/// 两种包里解析出来的统一结构。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackManifest {
    pub pack: PackMeta,
    pub entries: Vec<ManifestEntry>,
    pub pending: Vec<PendingFile>,
    /// 需要解出来的 overrides 前缀，例如 `["overrides", "client-overrides"]`。
    pub overrides: Vec<String>,
}

/// 内容寻址缓存里的原文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobRef {
    pub sha1: String,
    pub size: u64,
    /// 只有 256 KB 以下的文本才进缓存。
    pub blob: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnDiskRef {
    pub sha1: String,
    pub size: u64,
    pub mtime: i64,
    pub state: OnDiskState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub path: String,
    pub role: Role,
    pub env: Env,
    pub optional: bool,
    pub origin: Option<Origin>,
    pub base: Option<BlobRef>,
    /// 导入时还没落盘，所以是 `null`；扫描后才有值。
    pub on_disk: Option<OnDiskRef>,
}

/// `<实例>/.nextstation/pack-details.json`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackDetails {
    pub lock_version: u32,
    pub pack: PackMeta,
    pub entries: Vec<LedgerEntry>,
    #[serde(default)]
    pub pending: Vec<PendingFile>,
    #[serde(default)]
    pub orphans: Vec<String>,
    #[serde(default)]
    pub ignored_versions: Vec<String>,
    #[serde(default)]
    pub last_checked_at: i64,
}

impl PackDetails {
    pub fn from_manifest(manifest: &PackManifest, now_ms: i64) -> Self {
        let entries = manifest
            .entries
            .iter()
            .map(|e| LedgerEntry {
                path: e.path.clone(),
                role: Role::Pack,
                env: e.env,
                optional: e.optional,
                origin: e.origin.clone(),
                base: e.sha1.as_ref().map(|sha1| BlobRef {
                    sha1: sha1.clone(),
                    size: e.size.unwrap_or(0),
                    blob: false,
                }),
                on_disk: None,
            })
            .collect();
        Self {
            lock_version: crate::ledger::LOCK_VERSION,
            pack: manifest.pack.clone(),
            entries,
            pending: manifest.pending.clone(),
            orphans: Vec::new(),
            ignored_versions: Vec::new(),
            last_checked_at: now_ms,
        }
    }
}

/// 人读的摘要，和账本放在同一个目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackSummary {
    pub name: String,
    pub version_name: String,
    pub minecraft: String,
    pub loader: String,
    pub loader_version: String,
    pub entries: usize,
    pub pending: usize,
    pub imported_at_ms: i64,
}

