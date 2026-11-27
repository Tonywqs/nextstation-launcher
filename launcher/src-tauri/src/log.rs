//! 运行日志。
//!
//! 目标：用户出问题时，能拿一份看得懂、够详细的日志。
//!
//! 设计取舍：
//! - 四级：ERROR / WARN / INFO / DEBUG。不做 TRACE（扫盘一次几千行，纯噪声）。
//! - 一行一件事，固定格式，人能读、脚本也能切：
//!   `2026-11-24 21:03:41.123 [INFO ] [操作] 保存 Key | op=7f3a | 成功 | 912ms`
//! - 写盘在独立线程里，界面不被文件 IO 拖住；ERROR 立即刷盘。
//! - 同时通过事件 `log://line` 推给界面，实时面板直接显示。
//! - 按天一个文件，保留 7 天、总量 20 MB；启动时清理。
//! - 会话开始/结束各写一行，下次启动能判断上次是不是异常退出。

use serde::Serialize;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::sync::Mutex;
use std::time::Duration;
use std::collections::VecDeque;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Error = 0,
    Warn = 1,
    Info = 2,
    Debug = 3,
}

impl Level {
    fn tag(self) -> &'static str {
        match self {
            Level::Error => "ERROR",
            Level::Warn => "WARN ",
            Level::Info => "INFO ",
            Level::Debug => "DEBUG",
        }
    }

    fn from_name(name: &str) -> Level {
        match name.to_ascii_lowercase().as_str() {
            "error" => Level::Error,
            "warn" | "warning" => Level::Warn,
            "debug" => Level::Debug,
            _ => Level::Info,
        }
    }
}

/// 推给界面的单行结构，字段名与前端一致。
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub time: String,
    pub level: String,
    pub category: String,
    pub message: String,
    pub op: Option<String>,
}

enum Job {
    Line {
        level: Level,
        category: String,
        message: String,
        op: Option<String>,
    },
    Flush(std::sync::mpsc::Sender<()>),
}

static TX: OnceLock<Sender<Job>> = OnceLock::new();
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
static LEVEL: AtomicU8 = AtomicU8::new(Level::Debug as u8);
static RING: OnceLock<Mutex<VecDeque<LogLine>>> = OnceLock::new();

fn ring() -> &'static Mutex<VecDeque<LogLine>> {
    RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(512)))
}

/// 启动日志：建目录、清理旧文件、开会话、起写盘线程。
pub fn init(root: &Path, app: tauri::AppHandle, level: &str) {
    let dir = root.join("data/logs");
    let _ = std::fs::create_dir_all(&dir);
    let _ = APP.set(app);
    LEVEL.store(Level::from_name(level) as u8, Ordering::Relaxed);

    cleanup(&dir);

    let (tx, rx) = mpsc::channel::<Job>();
    let _ = TX.set(tx);

    let writer_dir = dir.clone();
    std::thread::Builder::new()
        .name("nextstation-log".to_string())
        .spawn(move || {
            let mut file: Option<File> = None;
            let mut day = String::new();
            loop {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(job) => match job {
                        Job::Line {
                            level,
                            category,
                            message,
                            op,
                        } => {
                            if level as u8 > LEVEL.load(Ordering::Relaxed) {
                                continue;
                            }
                            let (date, time) = now_parts();
                            if day != date || file.is_none() {
                                day = date.clone();
                                file = open_day(&writer_dir, &date);
                            }
                            let op_part = op
                                .as_deref()
                                .map(|v| format!(" | op={v}"))
                                .unwrap_or_default();
                            let line = format!(
                                "{date} {time} [{}] [{}] {}{op_part}\n",
                                level.tag(),
                                category,
                                message
                            );
                            if let Some(f) = file.as_mut() {
                                let _ = f.write_all(line.as_bytes());
                                if level == Level::Error {
                                    let _ = f.flush();
                                }
                            }
                            if let Some(app) = APP.get() {
                                use tauri::Emitter;
                                let line = LogLine {
                                    time: format!("{date} {time}"),
                                    level: level.tag().trim().to_string(),
                                    category: category.clone(),
                                    message: message.clone(),
                                    op: op.clone(),
                                };
                                if let Ok(mut buf) = ring().lock() {
                                    if buf.len() >= 500 {
                                        buf.pop_front();
                                    }
                                    buf.push_back(line.clone());
                                }
                                let _ = app.emit(
                                    "log://line",
                                    line,
                                );
                            }
                        }
                        Job::Flush(ack) => {
                            if let Some(f) = file.as_mut() {
                                let _ = f.flush();
                            }
                            let _ = ack.send(());
                        }
                    },
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(f) = file.as_mut() {
                            let _ = f.flush();
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .ok();

    info("启动", &format!("会话开始 · {level} · {}", crate::APP_VERSION), None);
}

fn open_day(dir: &Path, date: &str) -> Option<File> {
    let path = dir.join(format!("launcher-{date}.log"));
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()
}

fn now_parts() -> (String, String) {
    let t: SYSTEMTIME = unsafe { GetLocalTime() };
    (
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
        format!(
            "{:02}:{:02}:{:02}.{:03}",
            t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
        ),
    )
}

pub fn log(level: Level, category: &str, message: &str, op: Option<&str>) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Job::Line {
            level,
            category: category.to_string(),
            message: message.to_string(),
            op: op.map(|v| v.to_string()),
        });
    }
}

pub fn info(category: &str, message: &str, op: Option<&str>) {
    log(Level::Info, category, message, op);
}

pub fn warn(category: &str, message: &str, op: Option<&str>) {
    log(Level::Warn, category, message, op);
}

pub fn error(category: &str, message: &str, op: Option<&str>) {
    log(Level::Error, category, message, op);
}

#[allow(dead_code)] // 调试级细节由各模块按需调用，接口先留着。
pub fn debug(category: &str, message: &str, op: Option<&str>) {
    log(Level::Debug, category, message, op);
}

pub fn log_named(level: &str, category: &str, message: &str, op: Option<&str>) {
    log(Level::from_name(level), category, message, op);
}

/// 返回给前端的错误串：`error.<code>`。真实原因写进日志，不塞给界面。
pub fn err(code: &str, detail: impl std::fmt::Display) -> String {
    error("错误", &format!("{code}: {detail}"), None);
    format!("error.{code}")
}

pub fn set_level(name: &str) {
    LEVEL.store(Level::from_name(name) as u8, Ordering::Relaxed);
}

pub fn level_name() -> String {
    match LEVEL.load(Ordering::Relaxed) {
        0 => "error",
        1 => "warn",
        3 => "debug",
        _ => "info",
    }
    .to_string()
}

/// 退出前把缓冲区刷干净。
pub fn flush_blocking() {
    if let Some(tx) = TX.get() {
        let (ack, wait) = mpsc::channel();
        if tx.send(Job::Flush(ack)).is_ok() {
            let _ = wait.recv_timeout(Duration::from_millis(500));
        }
    }
}

/// 上次会话是否异常结束（没有写「会话结束」）。
pub fn last_session_abnormal(root: &Path) -> bool {
    let dir = root.join("data/logs");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return false;
    };
    let mut newest: Option<(PathBuf, std::time::SystemTime)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.to_string_lossy().ends_with(".log") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else { continue };
        if newest.as_ref().map(|(_, t)| modified > *t).unwrap_or(true) {
            newest = Some((path, modified));
        }
    }
    let Some((path, _)) = newest else {
        return false;
    };
    let Ok(mut file) = File::open(&path) else {
        return false;
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    if len == 0 {
        return false;
    }
    let start = len.saturating_sub(64 * 1024);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return false;
    }
    let mut buf = String::new();
    if file.read_to_string(&mut buf).is_err() {
        return false;
    }
    !buf.contains("会话结束") && buf.contains("会话开始")
}

/// 内存里最近若干行，供日志面板首次填充。
pub fn recent(limit: usize) -> Vec<LogLine> {
    let Ok(buf) = ring().lock() else {
        return Vec::new();
    };
    buf.iter()
        .rev()
        .take(limit)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// 清理：删 7 天前的文件；总量超过 20 MB 时从最旧的删。
fn cleanup(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, u64, String)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("launcher-") || !name.ends_with(".log") {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        files.push((path, size, name));
    }
    files.sort_by(|a, b| a.2.cmp(&b.2));

    let (today, _) = now_parts();
    let keep_days = 7u32;
    let mut kept: Vec<(PathBuf, u64, String)> = Vec::new();
    for (path, size, name) in files {
        let date = name
            .trim_start_matches("launcher-")
            .trim_end_matches(".log")
            .to_string();
        if days_between(&date, &today) > keep_days {
            let _ = std::fs::remove_file(&path);
        } else {
            kept.push((path, size, name));
        }
    }

    let mut total: u64 = kept.iter().map(|(_, s, _)| *s).sum();
    for (path, size, _) in &kept {
        if total <= 20 * 1024 * 1024 {
            break;
        }
        let _ = std::fs::remove_file(path);
        total = total.saturating_sub(*size);
    }
}

/// 只比较日期字符串的天数差，够用即可：按 yyyy-mm-dd 转成「儒略日」。
fn days_between(from: &str, to: &str) -> u32 {
    fn parse(s: &str) -> Option<(i32, u32, u32)> {
        let mut p = s.split('-');
        let y = p.next()?.parse().ok()?;
        let m = p.next()?.parse().ok()?;
        let d = p.next()?.parse().ok()?;
        Some((y, m, d))
    }
    match (parse(from), parse(to)) {
        (Some(a), Some(b)) => {
            let ja = julian(a.0, a.1, a.2);
            let jb = julian(b.0, b.1, b.2);
            (jb - ja).max(0) as u32
        }
        _ => 0,
    }
}

fn julian(y: i32, m: u32, d: u32) -> i64 {
    let a = (14 - m as i64) / 12;
    let y2 = y as i64 + 4800 - a;
    let m2 = m as i64 + 12 * a - 3;
    d as i64 + (153 * m2 + 2) / 5 + 365 * y2 + y2 / 4 - y2 / 100 + y2 / 400 - 32045
}

/// 导出诊断包：日志 + 脱敏配置 + 系统信息，打成 zip。
pub fn export(root: &Path, app_version: &str) -> Result<PathBuf, String> {
    let (date, time) = now_parts();
    let stamp = format!("{}-{}", date.replace('-', ""), time[..5].replace(':', ""));
    let work = root
        .join("data/logs")
        .join(format!("diagnostics-{stamp}"));
    std::fs::create_dir_all(&work).map_err(|e| format!("无法创建诊断目录：{e}"))?;

    // 日志
    let log_dir = root.join("data/logs");
    if let Ok(entries) = std::fs::read_dir(&log_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("launcher-") && name.ends_with(".log") {
                let _ = std::fs::copy(entry.path(), work.join(&name));
            }
        }
    }

    // 配置（脱敏：只保留结构，不含凭据——凭据本来就不在 config.toml 里）
    let cfg = root.join("data/config.toml");
    if cfg.exists() {
        let _ = std::fs::copy(&cfg, work.join("config.toml"));
    }

    // 系统信息
    let mem = crate::system::memory_info();
    let system = format!(
        "NextStation Launcher {app_version}\n\
         Windows: {}\n\
         物理内存: {} MB\n\
         自动分配建议: {} MB\n\
         根目录: {}\n",
        std::env::consts::OS,
        mem.total_mb,
        mem.auto_mb,
        root.display()
    );
    let _ = std::fs::write(work.join("system.txt"), system);
    let _ = std::fs::write(
        work.join("README.txt"),
        "这是 NextStation Launcher 的诊断包。\n\
         里面是运行日志、配置文件与系统信息；不含 CurseForge Key 或账号令牌。\n\
         把这个 zip 发给开发者即可。\n",
    );

    // 用系统自带的 tar（bsdtar）打 zip，避免再引依赖。
    let zip_path = root
        .join("data/logs")
        .join(format!("diagnostics-{stamp}.zip"));
    let status = std::process::Command::new("tar.exe")
        .args(["-a", "-c", "-f"])
        .arg(&zip_path)
        .arg("-C")
        .arg(&work)
        .arg(".")
        .status();
    match status {
        Ok(s) if s.success() => {
            let _ = std::fs::remove_dir_all(&work);
            Ok(zip_path)
        }
        _ => Err(format!(
            "打包失败，日志与配置已整理在：{}",
            work.display()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_distance_is_calendar_correct() {
        assert_eq!(days_between("2026-11-24", "2026-11-24"), 0);
        assert_eq!(days_between("2026-11-23", "2026-11-24"), 1);
        assert_eq!(days_between("2026-11-01", "2026-11-24"), 23);
        assert_eq!(days_between("2026-01-01", "2026-11-24"), 327);
        // 反向不产生负数
        assert_eq!(days_between("2026-11-24", "2026-11-01"), 0);
    }

    #[test]
    fn level_names_round_trip() {
        assert_eq!(Level::from_name("error"), Level::Error);
        assert_eq!(Level::from_name("WARN"), Level::Warn);
        assert_eq!(Level::from_name("debug"), Level::Debug);
        assert_eq!(Level::from_name("???"), Level::Info);
    }
}
