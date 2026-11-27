//! 本机 Java 扫描。
//!
//! 思路与 PCL 一致：不迷信注册表，列一批常见安装目录 + 环境变量，
//! 找到 `bin\java.exe` 后亲自跑一次 `-XshowSettings:properties -version` 问版本。
//! 只有跑得通、能解析出版本号的才算数——这比读注册表可靠，也顺带验证了可执行性。
//!
//! 为什么不用 `javaw.exe`：它没有标准输出句柄，探测和日志都拿不到。见 AGENTS §4。

use serde::Serialize;
use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JavaInfo {
    /// java.exe 的完整路径
    pub path: String,
    /// 完整版本号，如 21.0.5
    pub version: String,
    /// 主版本号，用于按整合包需求匹配
    pub major: u32,
    /// 厂商，如 Microsoft / Oracle / Eclipse Adoptium
    pub vendor: String,
    /// amd64 / x86 / aarch64
    pub arch: String,
    /// 来源标签：mojang / hmcl / prism / program-files / env / data …
    pub source: String,
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);

/// 扫描入口。同步执行，调用方放到后台线程里跑。
pub fn scan() -> Vec<JavaInfo> {
    let mut found: BTreeMap<String, JavaInfo> = BTreeMap::new();
    for (root, source) in candidates() {
        for exe in find_java_exe(&root, 3) {
            // 先解析软链接/联接点再比：`...\Java\latest\jdk-25` 和 `...\Java\jdk-25`
            // 是同一份 Java，不能列两遍。
            let resolved = std::fs::canonicalize(&exe).unwrap_or_else(|_| exe.clone());
            let key = resolved.to_string_lossy().replace('/', "\\").to_lowercase();
            if found.contains_key(&key) {
                continue;
            }
            if let Some(mut info) = probe(&exe, &source) {
                // 展示真实路径，避免列表里出现 `latest\jdk-25` 这种联接点写法；
                // 同时去掉 canonicalize 带出来的 `\\?\` 扩展前缀。
                info.path = display_path(&resolved);
                found.insert(key, info);
            }
        }
    }
    let mut list: Vec<JavaInfo> = found.into_values().collect();
    // 主版本高的排前面；同版本按路径排，保证顺序稳定。
    list.sort_by(|a, b| b.major.cmp(&a.major).then_with(|| a.path.cmp(&b.path)));
    list
}

/// 这批 Java 里挑一个能跑某个 MC 版本的：主版本精确匹配优先，其次更高一个版本。
#[allow(dead_code)] // P4 启动时才会用到，先随扫描模块落地并保持有测试。
pub fn pick_for(list: &[JavaInfo], required_major: u32) -> Option<&JavaInfo> {
    list.iter()
        .find(|j| j.major == required_major)
        .or_else(|| {
            list.iter()
                .filter(|j| j.major > required_major && j.major <= required_major + 4)
                .min_by_key(|j| j.major)
        })
}

/// Minecraft 版本 → 需要的主版本。1.20.5 起统一 21。
#[allow(dead_code)] // 同上：启动链路接入后启用。
pub fn required_major(mc_version: &str) -> u32 {
    let mut parts = mc_version.split('.');
    let major: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1);
    let minor: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let patch: u32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    if major != 1 {
        return 21;
    }
    match minor {
        0..=16 => 8,
        17 => 16,
        18 | 19 => 17,
        // 1.20.5 是分水岭：之前 17，之后 21。
        20 => {
            if patch >= 5 {
                21
            } else {
                17
            }
        }
        _ => 21,
    }
}

fn candidates() -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let mut push = |path: PathBuf, tag: &str| {
        if path.is_dir() {
            out.push((path, tag.to_string()));
        }
    };

    if let Ok(v) = std::env::var("JAVA_HOME") {
        push(PathBuf::from(v), "env");
    }
    if let Ok(v) = std::env::var("JDK_HOME") {
        push(PathBuf::from(v), "env");
    }

    let appdata = std::env::var("APPDATA").ok().map(PathBuf::from);
    let local = std::env::var("LOCALAPPDATA").ok().map(PathBuf::from);
    let home = std::env::var("USERPROFILE").ok().map(PathBuf::from);

    if let Some(base) = &appdata {
        push(base.join(".minecraft/runtime"), "mojang");
        push(base.join(".hmcl/java"), "hmcl");
        push(base.join("PrismLauncher/java"), "prism");
        push(base.join("ModrinthApp/meta/java_versions"), "modrinth");
        push(base.join("ATLauncher/runtimes/minecraft"), "atlauncher");
    }
    if let Some(base) = &local {
        push(base.join("Programs/Eclipse Adoptium"), "adoptium");
        push(base.join(".ftba/bin/runtime"), "ftb");
    }
    if let Some(base) = &home {
        push(base.join(".jdks"), "jdks");
        push(base.join("curseforge/minecraft/Install/runtime"), "curseforge");
    }

    // 各家 JDK 默认装在 Program Files；用户可能装在 D 盘，所以逐盘找。
    for letter in b'C'..=b'Z' {
        let drive = PathBuf::from(format!("{}:\\", letter as char));
        if !drive.is_dir() {
            continue;
        }
        for folder in [
            "Program Files/Java",
            "Program Files/Microsoft",
            "Program Files/Eclipse Adoptium",
            "Program Files/Zulu",
            "Program Files/Amazon Corretto",
            "Program Files/BellSoft",
            "Program Files (x86)/Minecraft Launcher/runtime",
        ] {
            push(drive.join(folder), "program-files");
        }
    }

    // 我们自己下载的运行时
    if let Ok(exe) = std::env::current_exe() {
        if let Some(root) = exe.parent() {
            push(root.join("data/java"), "data");
        }
    }

    out
}

/// 在 root 下找 `java.exe`，只认 `bin` 目录或根本身，避免把整棵树翻一遍。
fn find_java_exe(root: &Path, depth: u32) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let direct = root.join("bin/java.exe");
    if direct.is_file() {
        out.push(direct);
    }
    let shallow = root.join("java.exe");
    if shallow.is_file() {
        out.push(shallow);
    }
    if depth == 0 {
        return out;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        // 跳过明显不是 JDK 的目录，减少扫盘量。
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name == "jre"
            || name == "jdk"
            || name == "latest"
            || name.contains("java")
            || name.contains("jdk")
        {
            out.extend(find_java_exe(&path, depth - 1));
        } else if path.join("bin/java.exe").is_file() {
            out.push(path.join("bin/java.exe"));
        }
    }
    out
}

fn probe(exe: &Path, source: &str) -> Option<JavaInfo> {
    let started = Instant::now();
    let mut child = Command::new(exe)
        // 不让 JVM 在 TEMP 下建 hsperfdata_<用户> 目录。
        .arg("-XX:-UsePerfData")
        .arg("-XshowSettings:properties")
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;

    // 坏掉的 java.exe 可能挂住，给个硬上限，绝不阻塞界面。
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if started.elapsed() > PROBE_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return None,
        }
    }

    let output = child.wait_with_output().ok()?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let version = property(&text, "java.version").or_else(|| quoted_version(&text))?;
    let major = major_of(&version)?;
    let vendor = property(&text, "java.vendor").unwrap_or_else(|| "未知".to_string());
    let arch = property(&text, "os.arch").unwrap_or_else(|| "unknown".to_string());

    Some(JavaInfo {
        path: exe.to_string_lossy().to_string(),
        version,
        major,
        vendor,
        arch,
        source: source.to_string(),
    })
}

fn property(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix(&format!("{key} = ")))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// `canonicalize` 会返回 `\\?\C:\...` 这种扩展长度路径，给界面看时要去掉前缀。
fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.to_string()
    }
}

fn quoted_version(text: &str) -> Option<String> {
    for line in text.lines() {
        if !line.contains("version \"") {
            continue;
        }
        let start = line.find("\"")? + 1;
        let rest = &line[start..];
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    None
}

fn major_of(version: &str) -> Option<u32> {
    let cleaned = version.replace('_', ".");
    let mut parts = cleaned.split('.');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_minecraft_versions_to_java_majors() {
        assert_eq!(required_major("1.16.5"), 8);
        assert_eq!(required_major("1.17.1"), 16);
        assert_eq!(required_major("1.18.2"), 17);
        assert_eq!(required_major("1.20.4"), 17);
        assert_eq!(required_major("1.20.5"), 21);
        assert_eq!(required_major("1.21.1"), 21);
    }

    #[test]
    fn parses_versions() {
        assert_eq!(major_of("21.0.5"), Some(21));
        assert_eq!(major_of("1.8.0_402"), Some(8));
        assert_eq!(major_of("17"), Some(17));
    }

    #[test]
    fn picks_closest_supported_major() {
        let mk = |major: u32| JavaInfo {
            path: format!("j{major}"),
            version: major.to_string(),
            major,
            vendor: "t".into(),
            arch: "amd64".into(),
            source: "test".into(),
        };
        let list = vec![mk(25), mk(21), mk(17), mk(8)];
        assert_eq!(pick_for(&list, 21).map(|j| j.major), Some(21));
        assert_eq!(pick_for(&list, 17).map(|j| j.major), Some(17));
        assert_eq!(pick_for(&list, 16).map(|j| j.major), Some(17));
        assert_eq!(pick_for(&list, 11), None);
    }

    /// 真机扫描，默认不跑（依赖本机装了 Java）。
    /// 手动执行：`cargo test --lib scan_finds_java -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn scan_finds_java() {
        let list = scan();
        for java in &list {
            println!(
                "Java {} ({}) {} {} <- {}",
                java.major, java.version, java.vendor, java.arch, java.path
            );
        }
        assert!(!list.is_empty(), "本机一个 Java 都没扫到");
    }
}
