//! 启动器配置：`data/config.toml`。
//!
//! 为什么用 TOML 而不是 JSON：这个文件是给人看、给人改的。
//! TOML 原生支持注释，配 `toml_edit` 写回时能保留注释、空行与字段顺序，
//! 用户手写的说明不会被程序冲掉。前端从不直接读它，只走 IPC。
//!
//! 三条规矩：
//! 1. 字段与分组的说明写在模板里，新增字段必须同时补模板与中文注释；
//! 2. 写回是原子的：先写 `.tmp`，再 rename 覆盖，避免半截文件；
//! 3. 解析失败不静默吞掉——旧文件备份成 `.bad`，再用默认值重建。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table};

/// 带中文注释的默认模板。首次启动、以及文件损坏重建时都用它。
pub const DEFAULT_TEMPLATE: &str = r##"# NextStation Launcher 配置文件
#
# 这个文件可以手改。程序写回时会保留你写的注释、空行与字段顺序。
# 改坏了也不要紧：删掉它，下次启动会按默认值重建。

# 主题：颜色只有两个种子，其余界面色由它们派生。
[theme]
# 模式：dark（深色）/ light（浅色）/ custom（自定义）
mode = "light"
# 底色种子，十六进制
ink = "#faedd1"
# 强调色种子，十六进制
accent = "#1387c0"
# 窗口模糊层透明度：0 最实，100 最透
transparency = 10
# 面板与卡片底色透明度：0 最实，100 最透
panelTransparency = 100

# 启动行为。每个实例的具体参数在实例详情页的「设置」里。
[launch]
# 窗口模式：window（窗口）/ fullscreen（全屏）/ borderless（无边框）
windowMode = "window"
# 启动游戏后是否最小化主窗口
minimizeAfterLaunch = false
# 启动游戏后是否关闭启动器
closeAfterLaunch = false
# 启动前是否检查实例更新
checkUpdateBeforeLaunch = true
# 是否弹出游戏日志窗口
showGameLog = false
# 额外 JVM 参数，原样拼到命令行
extraJvmArgs = ""
# 额外游戏参数，原样拼到命令行
extraGameArgs = ""

# Java。启动器会扫描本机所有 Java，并按实例需要的版本自动选择。
[java]
# 缺少所需 Java 时是否自动下载到 data/java/
autoDownload = true
# 选择策略：auto（按实例需求自动）/ bundle（只用下载的）/ system（只用系统的）
selection = "auto"
# 手动指定的 java.exe 路径；留空表示不指定
preferredPath = ""
# 内存模式：auto（自动）/ manual（手动）
memoryMode = "auto"
# 手动模式下的最小堆内存（MB），0 表示不设置
minMemoryMb = 0
# 手动模式下的最大堆内存（MB），0 表示自动
maxMemoryMb = 0
# JVM 预设：g1gc / zgc / custom（custom 时读 jvmArgs）
jvmPreset = "g1gc"
# 自定义 JVM 参数（jvmPreset = "custom" 时生效）
jvmArgs = ""

# 账号与登录。
[auth]
# Microsoft OAuth Client ID 覆盖；留空使用内置值
microsoftClientId = ""

# 下载与网络。
[download]
# 并发下载数，1–16
concurrency = 16
# 单个文件失败后的重试次数
retries = 3
# 连接超时（秒）
connectTimeoutS = 15
# 读取超时（秒）
readTimeoutS = 60
# 已废弃：下载源按资源类型自动选择（保留字段兼容旧配置）
source = "auto"
# 已废弃：哈希校验始终开启（保留字段兼容旧配置）
verifyHash = true
# 代理：system（跟随系统）/ none（直连）/ custom（手动）
proxyMode = "system"
# 手动代理地址，形如 http://127.0.0.1:7890
proxyUrl = ""
# 限速（KB/s），0 表示不限
speedLimitKbps = 0
# 下载缓存上限（GB），0 表示不限；原文仓库不受此限制
cacheLimitGb = 0

# 数据源。
[sources]
# 是否启用 Modrinth
modrinth = true
# 同一个整合包两边都有时的优先来源：curseforge / modrinth
prefer = "curseforge"
# 是否在列表里显示「作者禁止第三方分发」的文件
showUnavailable = true
# CurseForge Key 是否在本机所有副本之间共享（存到 %LOCALAPPDATA%）
shareCfKey = true

# 实例更新。
[update]
# 冲突时默认保留哪边：local（你的）/ target（新版）
conflictWinner = "local"
# 应用更新前是否自动做快照备份
backupBeforeUpdate = true
# 快照保留份数
backupKeep = 3
# 检查频率：everyLaunch / daily / manual
checkFrequency = "daily"
# 是否自动应用更新（默认永不自动）
autoUpdate = false
# 换主版本时的策略：clone（克隆成新实例）/ inplace（原地更新）/ ask（每次问）
majorUpdate = "clone"

# 启动器自身更新。
[appUpdate]
# 是否检查更新
check = true
# 通道：stable / preview
channel = "stable"
# 是否自动下载（安装永远需要手动确认）
autoDownload = false

# 界面。
[ui]
# 是否记住窗口大小与位置
rememberWindow = true
# 关闭窗口的行为：exit（退出）/ tray（最小化到托盘）
closeAction = "exit"
# 列表密度：compact / normal / relaxed
density = "normal"
# 是否开启动效
animations = true
# 界面缩放（百分比）
scale = 100
# 界面语言：Languages 目录下的文件名（不含 .json）
language = "zh-CN"

# 目录。留空表示默认位置。
[paths]
# 实例目录，留空 = EXE 同级的 .minecraft
instances = ""
# 下载缓存目录，留空 = data/cache
cache = ""

# 日志。
[log]
# 日志保留天数
keepDays = 7
# 日志级别：error / warn / info / debug（发布前默认 debug，正式版可改 info）
level = "debug"
"##;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ThemeSettings {
    /// dark | light | custom
    pub mode: String,
    /// 底色种子
    pub ink: String,
    /// 强调色种子
    pub accent: String,
    /// 窗口模糊层：0 = 最实，100 = 最透
    pub transparency: u8,
    /// 面板/卡片底色：0 = 最实，100 = 最透
    pub panel_transparency: u8,
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            mode: "light".to_string(),
            ink: "#faedd1".to_string(),
            accent: "#1387c0".to_string(),
            transparency: 10,
            panel_transparency: 100,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchSettings {
    pub window_mode: String,
    pub minimize_after_launch: bool,
    pub close_after_launch: bool,
    pub check_update_before_launch: bool,
    pub show_game_log: bool,
    pub extra_jvm_args: String,
    pub extra_game_args: String,
}

impl Default for LaunchSettings {
    fn default() -> Self {
        Self {
            window_mode: "window".to_string(),
            minimize_after_launch: false,
            close_after_launch: false,
            check_update_before_launch: true,
            show_game_log: false,
            extra_jvm_args: String::new(),
            extra_game_args: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct JavaSettings {
    pub auto_download: bool,
    pub selection: String,
    pub preferred_path: String,
    pub memory_mode: String,
    pub min_memory_mb: u32,
    pub max_memory_mb: u32,
    pub jvm_preset: String,
    pub jvm_args: String,
}

impl Default for JavaSettings {
    fn default() -> Self {
        Self {
            auto_download: true,
            selection: "auto".to_string(),
            preferred_path: String::new(),
            memory_mode: "auto".to_string(),
            min_memory_mb: 0,
            max_memory_mb: 0,
            jvm_preset: "g1gc".to_string(),
            jvm_args: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DownloadSettings {
    pub concurrency: u8,
    pub retries: u8,
    pub connect_timeout_s: u32,
    pub read_timeout_s: u32,
    pub source: String,
    pub verify_hash: bool,
    pub proxy_mode: String,
    pub proxy_url: String,
    pub speed_limit_kbps: u32,
    pub cache_limit_gb: u32,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            concurrency: 16,
            retries: 3,
            connect_timeout_s: 15,
            read_timeout_s: 60,
            source: "auto".to_string(),
            verify_hash: true,
            proxy_mode: "system".to_string(),
            proxy_url: String::new(),
            speed_limit_kbps: 0,
            cache_limit_gb: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceSettings {
    pub modrinth: bool,
    pub prefer: String,
    pub show_unavailable: bool,
    pub share_cf_key: bool,
}

impl Default for SourceSettings {
    fn default() -> Self {
        Self {
            modrinth: true,
            prefer: "curseforge".to_string(),
            show_unavailable: true,
            share_cf_key: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateSettings {
    pub conflict_winner: String,
    pub backup_before_update: bool,
    pub backup_keep: u32,
    pub check_frequency: String,
    pub auto_update: bool,
    pub major_update: String,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            conflict_winner: "local".to_string(),
            backup_before_update: true,
            backup_keep: 3,
            check_frequency: "daily".to_string(),
            auto_update: false,
            major_update: "clone".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppUpdateSettings {
    pub check: bool,
    pub channel: String,
    pub auto_download: bool,
}

impl Default for AppUpdateSettings {
    fn default() -> Self {
        Self {
            check: true,
            channel: "stable".to_string(),
            auto_download: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct UiSettings {
    pub remember_window: bool,
    pub close_action: String,
    pub density: String,
    pub animations: bool,
    pub scale: u16,
    pub language: String,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            remember_window: true,
            close_action: "exit".to_string(),
            density: "normal".to_string(),
            animations: true,
            scale: 100,
            language: "zh-CN".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PathSettings {
    pub instances: String,
    pub cache: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LogSettings {
    pub keep_days: u32,
    pub level: String,
}

impl Default for LogSettings {
    fn default() -> Self {
        Self {
            keep_days: 7,
            level: "debug".to_string(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AuthSettings {
    /// 覆盖内置 Microsoft Client ID；留空用内置值。
    pub microsoft_client_id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub theme: ThemeSettings,
    pub launch: LaunchSettings,
    pub java: JavaSettings,
    pub auth: AuthSettings,
    pub download: DownloadSettings,
    pub sources: SourceSettings,
    pub update: UpdateSettings,
    pub app_update: AppUpdateSettings,
    pub ui: UiSettings,
    pub paths: PathSettings,
    pub log: LogSettings,
}

pub fn path(root: &Path) -> PathBuf {
    root.join("data/config.toml")
}

/// 读配置。顺序：迁移旧 JSON → 读 TOML → 缺失则按模板重建。
pub fn load(root: &Path) -> AppConfig {
    migrate_legacy_json(root);

    let file = path(root);
    match std::fs::read_to_string(&file) {
        Ok(text) => match toml_edit::de::from_str::<AppConfig>(&text) {
            Ok(cfg) => cfg,
            Err(error) => {
                // 解析失败不静默：旧文件留证据，再按默认值重建，避免每次都启动失败。
                eprintln!("配置解析失败（{}）：{error}", file.display());
                let _ = std::fs::rename(&file, file.with_extension("toml.bad"));
                let cfg = AppConfig::default();
                let _ = save(root, &cfg);
                cfg
            }
        },
        Err(_) => {
            let cfg = AppConfig::default();
            let _ = save(root, &cfg);
            cfg
        }
    }
}

/// 写配置。保留文件里已有的注释、空行与顺序；新增字段追加到对应分组。
pub fn save(root: &Path, cfg: &AppConfig) -> Result<(), String> {
    let file = path(root);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| crate::log::err("configDir", e))?;
    }

    let text = std::fs::read_to_string(&file).unwrap_or_else(|_| DEFAULT_TEMPLATE.to_string());
    let mut doc = text
        .parse::<DocumentMut>()
        .unwrap_or_else(|_| DEFAULT_TEMPLATE.parse::<DocumentMut>().expect("模板必须是合法 TOML"));

    let source = toml_edit::ser::to_document(cfg).map_err(|e| crate::log::err("configSerialize", e))?;
    merge_table(doc.as_table_mut(), source.as_table());

    let tmp = file.with_extension("toml.tmp");
    std::fs::write(&tmp, doc.to_string()).map_err(|e| crate::log::err("configWrite", e))?;
    std::fs::rename(&tmp, &file).map_err(|e| crate::log::err("configReplace", e))?;
    Ok(())
}

/// 递归合并：只覆盖值，保留目标节点原有的注释装饰。
fn merge_table(dst: &mut Table, src: &Table) {
    for (key, value) in src.iter() {
        match dst.get_mut(key) {
            Some(slot) => merge_item(slot, value),
            None => {
                dst.insert(key, value.clone());
            }
        }
    }
}

fn merge_item(dst: &mut Item, src: &Item) {
    // 目标节点是表时，把源数据并进去，不要整体替换——表头注释挂在表节点的装饰上。
    if let Item::Table(dst_table) = dst {
        match src {
            Item::Table(src_table) => {
                merge_table(dst_table, src_table);
                return;
            }
            Item::Value(value) => {
                if let Some(inline) = value.as_inline_table() {
                    // serde 把结构体序列化成内联表；展开成普通表才能保留分组注释。
                    for (key, child) in inline.iter() {
                        let child_item = Item::Value(child.clone());
                        match dst_table.get_mut(key) {
                            Some(slot) => merge_item(slot, &child_item),
                            None => {
                                dst_table.insert(key, child_item);
                            }
                        }
                    }
                    return;
                }
            }
            _ => {}
        }
    }

    // 其余情况：只换值，保留原有的前缀注释与缩进。
    let decor = dst.as_value().map(|v| v.decor().clone());
    *dst = src.clone();
    if let (Some(decor), Some(new_value)) = (decor, dst.as_value_mut()) {
        *new_value.decor_mut() = decor;
    }
}

/// 0.1.4 及以前用 `data/config.json`，只存主题。改成 TOML 后迁移一次。
fn migrate_legacy_json(root: &Path) {
    let toml_file = path(root);
    let json_file = root.join("data/config.json");
    if toml_file.exists() || !json_file.exists() {
        return;
    }

    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase", default)]
    struct Legacy {
        theme: LegacyTheme,
    }

    #[derive(Deserialize, Default)]
    #[serde(rename_all = "camelCase", default)]
    struct LegacyTheme {
        mode: String,
        ink: String,
        accent: String,
        transparency: u8,
        panel_transparency: u8,
    }

    let mut cfg = AppConfig::default();
    if let Ok(text) = std::fs::read_to_string(&json_file) {
        if let Ok(legacy) = serde_json::from_str::<Legacy>(&text) {
            let t = legacy.theme;
            if !t.mode.is_empty() {
                cfg.theme.mode = t.mode;
            }
            if !t.ink.is_empty() {
                cfg.theme.ink = t.ink;
            }
            if !t.accent.is_empty() {
                cfg.theme.accent = t.accent;
            }
            cfg.theme.transparency = t.transparency.min(100);
            cfg.theme.panel_transparency = t.panel_transparency.min(100);
        }
    }

    if save(root, &cfg).is_ok() {
        let _ = std::fs::rename(&json_file, root.join("data/config.json.bak"));
    }
}

/// 窗口底材的透明度：系数越大，亚克力染色越淡。
pub fn backdrop_alpha(transparency: u8) -> u8 {
    let t = transparency.min(100) as f32;
    (255.0 - t * 1.2).clamp(90.0, 255.0) as u8
}

/// 模糊层的不透明度：0 = 完全不透明（100%），100 = 最透（70%），线性。
/// 注意：100% 是「模糊层不透明」，不是纯色填充。
pub fn blur_opacity(transparency: u8) -> f32 {
    let k = transparency.min(100) as f32 / 100.0;
    (1.0 - 0.30 * k).clamp(0.70, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("nextstation-config-{tag}-{unique}"));
        let _ = std::fs::create_dir_all(dir.join("data"));
        dir
    }

    #[test]
    fn creates_commented_file_on_first_load() {
        let root = temp_root("first");
        let cfg = load(&root);
        assert_eq!(cfg.theme.mode, "light");
        assert_eq!(cfg.theme.ink, "#faedd1");
        let text = std::fs::read_to_string(path(&root)).unwrap();
        assert!(text.contains("# 主题：颜色只有两个种子"));
        assert!(text.contains("panelTransparency = 100"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn keeps_user_comments_and_order() {
        let root = temp_root("comments");
        let file = path(&root);
        let seeded = DEFAULT_TEMPLATE.replace(
            "concurrency = 16",
            "# 我自己写的备注：家里网快，开 8 个\nconcurrency = 8",
        );
        std::fs::write(&file, seeded).unwrap();

        let mut cfg = load(&root);
        cfg.download.concurrency = 12;
        save(&root, &cfg).unwrap();

        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("# 我自己写的备注：家里网快，开 8 个"));
        assert!(text.contains("concurrency = 12"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migrates_legacy_json() {
        let root = temp_root("migrate");
        let json = root.join("data/config.json");
        std::fs::write(
            &json,
            r##"{"theme":{"mode":"light","ink":"#faedd1","accent":"#1387c0","transparency":30,"panelTransparency":80}}"##,
        )
        .unwrap();

        let cfg = load(&root);
        assert_eq!(cfg.theme.mode, "light");
        assert_eq!(cfg.theme.transparency, 30);
        assert!(path(&root).exists());
        assert!(!json.exists());
        assert!(root.join("data/config.json.bak").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
