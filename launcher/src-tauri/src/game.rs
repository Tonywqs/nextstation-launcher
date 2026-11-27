//! 原版底座、加载器、版本清单合并。
//!
//! 整合包只带 mods / config / overrides；要能启动，还得把这三样补齐：
//! `versions/<mc>/<mc>.json + .jar`、`libraries/`、`assets/`。
//! 加载器（Forge / NeoForge）跑官方 installer，装完把它的 json 与原版合并成
//! 本实例独占的 `<实例名>.json`（无 `inheritsFrom`），与 PCL 的做法一致。

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value};

const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RESOURCES: &str = "https://resources.download.minecraft.net";
const FABRIC_META: &str = "https://meta.fabricmc.net/v2/versions/loader";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net";
/// 国内可达的镜像（PCL 同款）。官方域名经常连不上或极慢。
const BMCLAPI: &str = "https://bmclapi2.bangbang93.com";
/// 阿里云 Maven 镜像：实测比 BMCLAPI 快一个数量级，且覆盖 Maven Central。
/// NeoForge 自有构件（Aliyun 404）会自动落到 BMCLAPI 与官方源。
const ALIYUN_MAVEN: &str = "https://maven.aliyun.com/repository/public";

/// 库的候选源：阿里云优先；按原始地址域名决定第二、第三顺位。
fn lib_urls(path: &str, original: &str) -> Vec<String> {
    let aliyun = format!("{ALIYUN_MAVEN}/{path}");
    let bmcl = format!("{BMCLAPI}/maven/{path}");
    // Mojang 官方库站实测比 BMCLAPI 快 3–14 倍；NeoForge/Forge 自有 Maven 在国内连不上，
    // 所以两种原始地址要排在不同位置。
    if original.contains("libraries.minecraft.net") {
        vec![aliyun, original.to_string(), bmcl]
    } else {
        vec![aliyun, bmcl, original.to_string()]
    }
}

/// 资源对象的候选源：**官方优先**。实测 BMCLAPI 限速严重，
/// 镜像优先等于把 3913 个文件一个个往慢源上撞。
fn asset_urls(hash: &str) -> Vec<String> {
    let head: String = hash.chars().take(2).collect();
    vec![
        format!("{RESOURCES}/{head}/{hash}"),
        format!("{BMCLAPI}/assets/{head}/{hash}"),
    ]
}

/// 安装过程中的进度出口。`import.rs` 把它接到任务事件上。
pub trait Reporter {
    fn step(&mut self, step: &str);
    fn stage(&mut self, done: usize, total: usize, current: Option<String>);
    /// 字节进度：任务级网速与单文件百分比都靠它，默认不关心。
    fn bytes(&mut self, _done: u64, _total: u64) {}
}

/// 正在跑的安装器进程号；取消时用它把子进程真的杀掉（它不看我们的取消标记）。
static INSTALLER_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn kill_installer() {
    use std::sync::atomic::Ordering;
    let pid = INSTALLER_PID.swap(0, Ordering::SeqCst);
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F", "/T"])
            .creation_flags(0x0800_0000)
            .output();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output();
    }
    crate::log::warn("加载器", &format!("已强制结束安装器 PID {pid}"), Some("loader"));
}

pub struct Base {
    pub json: Value,
    pub jar: PathBuf,
}

pub enum Loader<'a> {
    #[allow(dead_code)]
    Vanilla,
    NeoForge(&'a str),
    Forge(&'a str),
    Fabric(&'a str),
    Quilt(&'a str),
}

fn client() -> Result<reqwest::blocking::Client, String> {
    crate::netproxy::apply(reqwest::blocking::Client::builder())
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .http1_only()
        .user_agent("NextStationLauncher/0.1")
        .build()
        .map_err(|e| crate::log::err("gameClient", e))
}

fn get_json(client: &reqwest::blocking::Client, url: &str) -> Result<Value, String> {
    let response = client
        .get(url)
        .send()
        .map_err(|e| crate::log::err("gameConnect", format!("{url} · {e}")))?;
    if !response.status().is_success() {
        return Err(format!("HTTP {} · {url}", response.status()));
    }
    response
        .json()
        .map_err(|e| crate::log::err("gameJson", format!("{url} · {e}")))
}

/// 下载到目标路径：先写 `.part`，校验 sha1 后改名。已存在且大小对得上就跳过。
fn fetch(
    client: &reqwest::blocking::Client,
    url: &str,
    sha1: Option<&str>,
    size: Option<u64>,
    dest: &Path,
) -> Result<(), String> {
    fetch_reported(client, url, sha1, size, dest, |_, _| {})
}

/// 下载到目标路径，边下边回报累计字节。
/// 单文件步骤（客户端 jar、安装器）没有文件数可数，只能靠这个出百分比。
fn fetch_reported(
    client: &reqwest::blocking::Client,
    url: &str,
    sha1: Option<&str>,
    size: Option<u64>,
    dest: &Path,
    mut on_bytes: impl FnMut(u64, u64),
) -> Result<(), String> {
    use std::io::{Read, Write};
    if let Ok(meta) = std::fs::metadata(dest) {
        let ok = match size {
            Some(size) => meta.len() == size,
            None => meta.len() > 0,
        };
        if ok {
            return Ok(());
        }
    }
    let Some(parent) = dest.parent() else {
        return Err(format!("no parent for {}", dest.display()));
    };
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(60))
        .send()
        .map_err(|e| format!("{url} · {e}"))?;
    if !response.status().is_success() {
        return Err(format!("HTTP {} · {url}", response.status()));
    }
    let tmp = dest.with_extension("part");
    let total = size.unwrap_or(0);
    let mut written = 0u64;
    // 失败（含连接中断、超时）要清掉半截 `.part`，别把垃圾留在 libraries 里。
    let copied = (|| -> Result<(), String> {
        let mut file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let read = response.read(&mut buf).map_err(|e| e.to_string())?;
            if read == 0 {
                break;
            }
            file.write_all(&buf[..read]).map_err(|e| e.to_string())?;
            written += read as u64;
            // 底座下载也要计入网速/磁盘，否则任务页永远是 0 B/s。
            crate::metrics::add_net_bytes(read as u64);
            crate::metrics::add_disk_write(read as u64);
            on_bytes(written, total);
        }
        Ok(())
    })();
    if let Err(err) = copied {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    if let Some(expected) = sha1 {
        let got = core_hash::sha1_file(&tmp).map_err(|e| e.to_string())?;
        if !got.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("hash mismatch · {url}"));
        }
    }
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

/// 只放行 Windows 的库；`rules` 缺失视为全平台通用。
fn allowed(lib: &Value) -> bool {
    let Some(rules) = lib.get("rules").and_then(Value::as_array) else {
        return true;
    };
    let mut allowed = false;
    for rule in rules {
        let action = rule.get("action").and_then(Value::as_str).unwrap_or("");
        let matched = match rule.get("os").and_then(Value::as_object) {
            None => true,
            Some(os) => os.get("name").and_then(Value::as_str) == Some("windows"),
        };
        if matched {
            allowed = action == "allow";
        }
    }
    allowed
}

/// 并发下载一批文件。返回失败数；进度回主线程统一上报（`Reporter` 不要求线程安全）。
fn parallel_fetch(
    client: &reqwest::blocking::Client,
    items: &[(PathBuf, Vec<String>, Option<String>, Option<u64>, String)],
    threads: usize,
    rep: &mut dyn Reporter,
    label: &str,
    step: &str,
    // 同一阶段里前几批已经下完的字节；任务级速度要的是累计值，不是本批。
    offset: u64,
) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let total = items.len();
    if total == 0 {
        return 0;
    }
    let started = std::time::Instant::now();
    // 官方资源 CDN 单连接只有几十 KB/s，并发是主要手段；上限 128 防手滑。
    let threads = threads.clamp(1, 128).min(total);
    let next = AtomicUsize::new(0);
    let total_bytes: u64 = offset + items.iter().filter_map(|item| item.3).sum::<u64>();
    let (tx, rx) = std::sync::mpsc::channel::<(String, bool, Option<String>, u64)>();
    let mut fails = 0usize;
    let mut done = 0usize;
    let mut bytes_done = 0u64;

    crate::log::info(
        "底座",
        &format!("{label} · {total} 个 · {threads} 线程 · 镜像优先"),
        Some(step),
    );

    std::thread::scope(|scope| {
        for _ in 0..threads {
            let tx = tx.clone();
            let next = &next;
            scope.spawn(move || loop {
                if crate::download::aborted() {
                    break;
                }
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= items.len() {
                    break;
                }
                let (dest, urls, sha1, size, display) = &items[index];
                let mut error = None;
                let mut ok = false;
                for url in urls {
                    match fetch(client, url, sha1.as_deref(), *size, dest) {
                        Ok(()) => {
                            ok = true;
                            break;
                        }
                        Err(err) => error = Some(err),
                    }
                }
                let name = display.clone();
                let _ = tx.send((name, ok, error, size.unwrap_or(0)));
            });
        }
        drop(tx);
        for (name, ok, error, bytes) in rx {
            done += 1;
            bytes_done += bytes;
            if !ok {
                fails += 1;
                if fails <= 5 {
                    crate::log::warn(
                        "底座",
                        &format!("{label}失败 {name} · {}", error.unwrap_or_default()),
                        Some(step),
                    );
                }
            }
            // 每 4 个就报一次：5000 个资源、16 线程时大约 1-2 秒一次，
            // 不会长时间没有事件被判成"等待响应"。
            if done % 4 == 0 || done == total {
                rep.stage(done, total, Some(name));
                rep.bytes(offset + bytes_done, total_bytes);
            }
        }
    });
    // 资源慢到底是“镜像慢”还是“并发不够”，看这一行就够，别再猜。
    let secs = started.elapsed().as_secs_f64().max(0.001);
    crate::log::info(
        "底座",
        &format!(
            "{label}完成 · {done}/{total} · {:.1}s · {:.1} MB/s · 失败 {fails}",
            secs,
            bytes_done as f64 / secs / (1024.0 * 1024.0)
        ),
        Some(step),
    );
    fails
}

/// 一个待下载对象：`(path 相对根, url, sha1, size)`。
fn library_targets(json: &Value) -> Vec<(String, String, Option<String>, Option<u64>)> {
    let mut out = Vec::new();
    let Some(list) = json.get("libraries").and_then(Value::as_array) else {
        return out;
    };
    for lib in list {
        if !allowed(lib) {
            continue;
        }
        let downloads = lib.get("downloads");
        if let Some(artifact) = downloads.and_then(|d| d.get("artifact")) {
            if let (Some(path), Some(url)) = (
                artifact.get("path").and_then(Value::as_str),
                artifact.get("url").and_then(Value::as_str),
            ) {
                out.push((
                    path.to_string(),
                    url.to_string(),
                    artifact.get("sha1").and_then(Value::as_str).map(str::to_string),
                    artifact.get("size").and_then(Value::as_u64),
                ));
            }
        }
        let native = lib
            .get("natives")
            .and_then(|n| n.get("windows"))
            .and_then(Value::as_str)
            .map(|v| v.replace("${arch}", "64"));
        if let Some(native) = native {
            if let Some(entry) = downloads
                .and_then(|d| d.get("classifiers"))
                .and_then(|c| c.get(&native))
            {
                if let (Some(path), Some(url)) = (
                    entry.get("path").and_then(Value::as_str),
                    entry.get("url").and_then(Value::as_str),
                ) {
                    out.push((
                        path.to_string(),
                        url.to_string(),
                        entry.get("sha1").and_then(Value::as_str).map(str::to_string),
                        entry.get("size").and_then(Value::as_u64),
                    ));
                }
            }
        }
    }
    out
}

/// 底座第一段：版本清单 + 客户端 jar。
/// 只依赖网络；加载器只要这段的 json 就绪就能开始跑 installer。
pub fn install_base_shell(root: &Path, mc: &str, rep: &mut dyn Reporter) -> Result<Base, String> {
    let client = client()?;
    rep.step("baseJson");
    crate::log::info("底座", &format!("开始 · Minecraft {mc}"), Some("base"));

    // 版本清单也优先走镜像：piston-meta 在国内经常几十秒不响应。
    let manifest = match get_json(
        &client,
        &format!("{BMCLAPI}/mc/game/version_manifest_v2.json"),
    ) {
        Ok(value) => value,
        Err(err) => {
            crate::log::warn("底座", &format!("镜像清单失败，回退官方 · {err}"), Some("base"));
            get_json(&client, MANIFEST)?
        }
    };
    let entry = manifest
        .get("versions")
        .and_then(Value::as_array)
        .and_then(|list| {
            list.iter()
                .find(|v| v.get("id").and_then(Value::as_str) == Some(mc))
        })
        .cloned()
        .ok_or_else(|| format!("version not found: {mc}"))?;
    let url = entry
        .get("url")
        .and_then(Value::as_str)
        .ok_or("version url missing")?;
    let json = get_json(&client, url)?;

    let version_dir = root.join("versions").join(mc);
    std::fs::create_dir_all(&version_dir).map_err(|e| e.to_string())?;
    // 打标记：这不是实例，是共享底座，扫描实例列表时要跳过。
    let _ = std::fs::write(version_dir.join(crate::instances::BASE_MARKER), b"base");
    std::fs::write(
        version_dir.join(format!("{mc}.json")),
        serde_json::to_vec_pretty(&json).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    rep.step("baseJar");

    let client_dl = json
        .get("downloads")
        .and_then(|d| d.get("client"))
        .ok_or("client download missing")?;
    let jar = version_dir.join(format!("{mc}.jar"));
    fetch_reported(
        &client,
        client_dl.get("url").and_then(Value::as_str).unwrap_or(""),
        client_dl.get("sha1").and_then(Value::as_str),
        client_dl.get("size").and_then(Value::as_u64),
        &jar,
        |done, total| rep.bytes(done, total),
    )?;
    crate::log::info("底座", &format!("客户端 jar 就绪 · {}", jar.display()), Some("base"));
    Ok(Base { json, jar })
}

/// 底座第二段：libraries。返回累计字节（含 offset），供任务级网速汇总。
pub fn install_base_libs(
    root: &Path,
    json: &Value,
    rep: &mut dyn Reporter,
    offset: u64,
) -> Result<u64, String> {
    rep.step("baseLibs");
    let libs = library_targets(json);
    let total_libs = libs.len();
    let items: Vec<(PathBuf, Vec<String>, Option<String>, Option<u64>, String)> = libs
        .iter()
        .map(|(path, url, sha1, size)| {
            (
                root.join("libraries")
                    .join(path.replace('/', std::path::MAIN_SEPARATOR_STR)),
                lib_urls(path, url),
                sha1.clone(),
                *size,
                path.clone(),
            )
        })
        .collect();
    rep.stage(0, total_libs, Some("libraries".into()));
    // 资源/库统一走 HTTP/1.1 + 多连接：实测 64 并发比 HTTP/2 多路复用快一倍以上。
    let fast = crate::game::client()?;
    let libs_bytes: u64 = items.iter().filter_map(|item| item.3).sum();
    let lib_fails = parallel_fetch(&fast, &items, 16, rep, "库", "base", offset);
    crate::log::info(
        "底座",
        &format!("库完成 · {total_libs} 个 · 失败 {lib_fails}"),
        Some("base"),
    );
    Ok(offset + libs_bytes)
}

/// 底座第三段：assets。只读写 `assets/`，可以和加载器安装并行。
pub fn install_base_assets(
    root: &Path,
    json: &Value,
    rep: &mut dyn Reporter,
    offset: u64,
) -> Result<u64, String> {
    let client = client()?;
    let fast = crate::game::client()?;
    rep.step("baseAssets");
    let index = json.get("assetIndex").cloned().unwrap_or(Value::Null);
    let index_id = index.get("id").and_then(Value::as_str).unwrap_or("");
    let mut assets_done = 0usize;
    let mut assets_total = 0usize;
    let mut assets_bytes = 0u64;
    if !index_id.is_empty() {
        let index_path = root
            .join("assets")
            .join("indexes")
            .join(format!("{index_id}.json"));
        fetch(
            &client,
            index.get("url").and_then(Value::as_str).unwrap_or(""),
            index.get("sha1").and_then(Value::as_str),
            index.get("size").and_then(Value::as_u64),
            &index_path,
        )?;
        if let Ok(bytes) = std::fs::read(&index_path) {
            if let Ok(parsed) = serde_json::from_slice::<Value>(&bytes) {
                let objects = parsed
                    .get("objects")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                assets_total = objects.len();
                rep.stage(0, assets_total, Some("assets".into()));
                let items: Vec<(PathBuf, Vec<String>, Option<String>, Option<u64>, String)> = objects
                    .iter()
                    .filter_map(|(name, meta)| {
                        let hash = meta.get("hash").and_then(Value::as_str)?;
                        let head: String = hash.chars().take(2).collect();
                        let dest = root
                            .join("assets")
                            .join("objects")
                            .join(&head)
                            .join(hash);
                        Some((
                            dest,
                            asset_urls(hash),
                            Some(hash.to_string()),
                            meta.get("size").and_then(Value::as_u64),
                            name.clone(),
                        ))
                    })
                    .collect();
                assets_bytes = items.iter().filter_map(|item| item.3).sum();
                // 96 并发实测优于 64 与 128（128 反而因为连接开销掉速）。
                let fails = parallel_fetch(&fast, &items, 96, rep, "资源", "base", offset);
                assets_done = items.len().saturating_sub(fails);
                crate::log::info(
                    "底座",
                    &format!("资源完成 · {assets_done}/{assets_total} · 失败 {fails}"),
                    Some("base"),
                );
            }
        }
    }
    crate::log::info(
        "底座",
        &format!("资源段完成 · {assets_done}/{assets_total}"),
        Some("base"),
    );
    Ok(offset + assets_bytes)
}

/// 加载器安装计划：下载阶段产出，安装阶段消费。
pub enum LoaderPlan {
    /// 原版 / Fabric / Quilt：没有 installer，清单直接可用。
    Ready {
        json: Option<Value>,
        install_step: &'static str,
    },
    /// NeoForge / Forge：安装器已下到缓存，等底座库就绪后再跑。
    Installer {
        installer: PathBuf,
        id: String,
        install_step: &'static str,
    },
}

/// 第一段：只下载加载器本体。零依赖，可以跟模组、底座同时起跑。
pub fn download_loader(
    root: &Path,
    mc: &str,
    loader: &Loader<'_>,
    rep: &mut dyn Reporter,
) -> Result<LoaderPlan, String> {
    let client = client()?;
    let (download_step, install_step) = step_keys(loader);
    match loader {
        Loader::Vanilla => Ok(LoaderPlan::Ready {
            json: None,
            install_step,
        }),
        Loader::Fabric(version) | Loader::Quilt(version) => {
            let kind = if matches!(loader, Loader::Quilt(_)) { "quilt" } else { "fabric" };
            rep.step(download_step);
            let url = if kind == "quilt" {
                format!("https://meta.quiltmc.org/v3/versions/loader/{mc}/{version}/profile/json")
            } else {
                format!("{FABRIC_META}/{mc}/{version}/profile/json")
            };
            crate::log::info("加载器", &format!("{kind} {version} · {url}"), Some("loader"));
            let json = get_json(&client, &url)?;
            Ok(LoaderPlan::Ready {
                json: Some(json),
                install_step,
            })
        }
        Loader::NeoForge(version) => {
            rep.step(download_step);
            let primary = format!(
                "{BMCLAPI}/maven/net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar"
            );
            let fallback = format!(
                "{NEOFORGE_MAVEN}/net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar"
            );
            let id = format!("neoforge-{version}");
            let installer = fetch_installer(root, &[primary, fallback], &id, rep)?;
            Ok(LoaderPlan::Installer {
                installer,
                id,
                install_step,
            })
        }
        Loader::Forge(version) => {
            rep.step(download_step);
            let primary = format!(
                "{BMCLAPI}/maven/net/minecraftforge/forge/{mc}-{version}/forge-{mc}-{version}-installer.jar"
            );
            let fallback = format!(
                "{FORGE_MAVEN}/net/minecraftforge/forge/{mc}-{version}/forge-{mc}-{version}-installer.jar"
            );
            let id = format!("{mc}-{version}");
            let installer = fetch_installer(root, &[primary, fallback], &id, rep)?;
            Ok(LoaderPlan::Installer {
                installer,
                id,
                install_step,
            })
        }
    }
}

/// 第二段：预置依赖 + 跑安装器；Fabric / Quilt 直接交回清单。
pub fn install_loader(
    root: &Path,
    mc: &str,
    plan: LoaderPlan,
    java: &Path,
    rep: &mut dyn Reporter,
) -> Result<Option<Value>, String> {
    match plan {
        LoaderPlan::Ready { json, install_step } => {
            rep.step(install_step);
            Ok(json)
        }
        LoaderPlan::Installer {
            installer,
            id,
            install_step,
        } => run_installer(root, mc, &installer, &id, java, rep, install_step),
    }
}

/// 把安装器下到 `data/runtime/cache`，失败换源。返回本地路径。
fn fetch_installer(
    root: &Path,
    urls: &[String],
    loader_id: &str,
    rep: &mut dyn Reporter,
) -> Result<PathBuf, String> {
    let client = client()?;
    // 安装器缓存属于启动器自己的 data/，不是 Minecraft 的；root 是 .minecraft。
    let app_root = root.parent().unwrap_or(root);
    let installer = app_root
        .join("data")
        .join("runtime")
        .join("cache")
        .join(format!("{loader_id}-installer.jar"));
    rep.stage(0, 3, Some("下载安装器".into()));
    let mut last = String::new();
    for url in urls {
        crate::log::info("加载器", &format!("下载 installer · {url}"), Some("loader"));
        match fetch_reported(&client, url, None, None, &installer, |done, _| {
            rep.bytes(done, 0)
        }) {
            Ok(()) => return Ok(installer),
            Err(err) => {
                last = err;
                crate::log::warn("加载器", &format!("换源重试 · {last}"), Some("loader"));
            }
        }
    }
    Err(format!("安装器下载失败（官方与镜像都不可用）· {last}"))
}

fn step_keys(loader: &Loader<'_>) -> (&'static str, &'static str) {
    match loader {
        Loader::NeoForge(_) => ("loaderDownloadNeoForge", "loaderRunNeoForge"),
        Loader::Forge(_) => ("loaderDownloadForge", "loaderRunForge"),
        Loader::Fabric(_) => ("loaderDownloadFabric", "loaderRunFabric"),
        Loader::Quilt(_) => ("loaderDownloadQuilt", "loaderRunQuilt"),
        Loader::Vanilla => ("loader", "loader"),
    }
}

/// 把安装器自己要下的库先用镜像下好。安装器发现文件已存在就不再联网，
/// 这是它卡在"写入库与清单"几十秒的根本原因。
fn preseed_libs(
    client: &reqwest::blocking::Client,
    root: &Path,
    installer: &Path,
    rep: &mut dyn Reporter,
) -> usize {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(installer) else {
        return 0;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return 0;
    };
    let mut items: Vec<(PathBuf, Vec<String>, Option<String>, Option<u64>, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for index in 0..archive.len() {
        let Ok(entry) = archive.by_index(index) else { continue };
        let name = entry.name().to_string();
        if name != "version.json" && name != "install_profile.json" {
            continue;
        }
        drop(entry);
        let Ok(mut entry) = archive.by_name(&name) else { continue };
        let mut text = String::new();
        if entry.read_to_string(&mut text).is_err() {
            continue;
        }
        drop(entry);
        let Ok(json) = serde_json::from_str::<Value>(&text) else { continue };
        for list in [
            json.get("libraries"),
            json.get("versionInfo").and_then(|v| v.get("libraries")),
        ]
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
        {
            for lib in list {
                let Some(artifact) = lib.get("downloads").and_then(|d| d.get("artifact")) else {
                    continue;
                };
                let (Some(path), Some(url)) = (
                    artifact.get("path").and_then(Value::as_str),
                    artifact.get("url").and_then(Value::as_str),
                ) else {
                    continue;
                };
                if !seen.insert(path.to_string()) {
                    continue;
                }
                items.push((
                    root.join("libraries")
                        .join(path.replace('/', std::path::MAIN_SEPARATOR_STR)),
                    lib_urls(path, url),
                    artifact.get("sha1").and_then(Value::as_str).map(str::to_string),
                    artifact.get("size").and_then(Value::as_u64),
                    path.to_string(),
                ));
            }
        }
    }
    if items.is_empty() {
        return 0;
    }
    let total = items.len();
    let fails = parallel_fetch(client, &items, 16, rep, "加载器库", "loaderDownload", 0);
    crate::log::info(
        "加载器",
        &format!("预置库 · {total} 个 · 失败 {fails}"),
        Some("loader"),
    );
    total.saturating_sub(fails)
}

fn run_installer(
    root: &Path,
    mc: &str,
    installer: &Path,
    loader_id: &str,
    java: &Path,
    rep: &mut dyn Reporter,
    install_step: &str,
) -> Result<Option<Value>, String> {
    let client = client()?;
    // 先把安装器依赖用镜像铺好，再启动它；否则它会串行去官方源撞超时。
    let seeded = preseed_libs(&client, root, installer, rep);
    crate::log::info("加载器", &format!("依赖预置完成 · {seeded} 个"), Some("loader"));
    rep.stage(1, 3, Some("启动安装器".into()));

    // installer 需要一个像 .minecraft 的目录；原版 json 必须在。
    let profiles = root.join("launcher_profiles.json");
    if !profiles.exists() {
        let _ = std::fs::write(&profiles, b"{\"profiles\":{}}");
    }
    let vanilla = root.join("versions").join(mc).join(format!("{mc}.json"));
    if !vanilla.exists() {
        return Err(format!("原版清单缺失：{}", vanilla.display()));
    }

    rep.step(install_step);
    crate::log::info("加载器", &format!("运行 installer · {loader_id}"), Some("loader"));
    rep.stage(2, 3, Some("写入库与清单".into()));
    let mut command = std::process::Command::new(java);
    command
        .arg("-Djava.awt.headless=true")
        .arg("-Dsun.net.client.defaultConnectTimeout=5000")
        .arg("-Dsun.net.client.defaultReadTimeout=30000")
        .arg("-jar")
        .arg(installer)
        .arg("--installClient")
        .arg(root)
        .current_dir(root)
        // 关键：GUI 进程启动控制台子进程时，不接管标准输入、不创建控制台窗口。
        // 否则 JVM 会从无效句柄读 stdin，退出码 0xC000013A（-1073741510），
        // 也就是"被 Ctrl+C 结束"，看起来像安装失败；还会闪一个黑框抢焦点。
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    // 边跑边读：`output()` 要等进程结束才吐输出，installer 跑几百分支时
    // 界面和日志都是空的，看起来就是卡死。
    let mut child = command
        .spawn()
        .map_err(|e| format!("安装器启动失败 {e}"))?;
    INSTALLER_PID.store(child.id(), std::sync::atomic::Ordering::SeqCst);
    let collected = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        readers.push(read_stream(out, std::sync::Arc::clone(&collected)));
    }
    if let Some(err) = child.stderr.take() {
        readers.push(read_stream(err, std::sync::Arc::clone(&collected)));
    }
    let status = child.wait().map_err(|e| format!("安装器等待失败 {e}"))?;
    INSTALLER_PID.store(0, std::sync::atomic::Ordering::SeqCst);
    for handle in readers {
        let _ = handle.join();
    }
    let tail = collected
        .lock()
        .map(|buf| buf.last().cloned().unwrap_or_default())
        .unwrap_or_default();
    if !status.success() {
        return Err(format!(
            "安装器退出码 {} · {}",
            status.code().unwrap_or(-1),
            tail
        ));
    }
    // 安装器会在工作目录留一份 installer.log，装完就删。
    let _ = std::fs::remove_file(root.join("installer.log"));

    let json_path = root
        .join("versions")
        .join(loader_id)
        .join(format!("{loader_id}.json"));
    let bytes = std::fs::read(&json_path)
        .map_err(|e| format!("加载器清单未生成 {} · {e}", json_path.display()))?;
    let json: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    rep.stage(3, 3, Some(loader_id.to_string()));
    crate::log::info("加载器", &format!("完成 · {loader_id}"), Some("loader"));
    Ok(Some(json))
}

fn read_stream<R: std::io::Read + Send + 'static>(
    stream: R,
    collected: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::BufReader::new(stream).lines().map_while(Result::ok) {
            if line.trim().is_empty() {
                continue;
            }
            crate::log::info("加载器", &line, Some("loader"));
            if let Ok(mut buf) = collected.lock() {
                buf.push(line);
                if buf.len() > 200 {
                    buf.remove(0);
                }
            }
        }
    })
}

/// 原版 + 加载器 → 实例独占的版本 json（无 `inheritsFrom`）。
pub fn write_instance_version(
    inst: &Path,
    inst_id: &str,
    mc: &str,
    base: &Base,
    loader: Option<&Value>,
) -> Result<PathBuf, String> {
    let mut out = base.json.clone();
    if let Some(obj) = out.as_object_mut() {
        obj.insert("id".into(), Value::String(inst_id.to_string()));
        obj.insert("clientVersion".into(), Value::String(mc.to_string()));
        obj.remove("inheritsFrom");
    }
    if let Some(lib) = loader {
        if let Some(main) = lib.get("mainClass") {
            out["mainClass"] = main.clone();
        }
        let mut merged: Vec<Value> = out
            .get("libraries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let known: std::collections::HashSet<String> = merged
            .iter()
            .filter_map(|v| v.get("name").and_then(Value::as_str).map(str::to_string))
            .collect();
        for lib in lib.get("libraries").and_then(Value::as_array).into_iter().flatten() {
            let name = lib.get("name").and_then(Value::as_str).unwrap_or("");
            if known.contains(name) {
                continue;
            }
            merged.push(lib.clone());
        }
        out["libraries"] = Value::Array(merged);

        if let Some(args) = lib.get("arguments").and_then(Value::as_object) {
            for key in ["game", "jvm"] {
                let extra = args.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
                if extra.is_empty() {
                    continue;
                }
                let slot = out
                    .as_object_mut()
                    .unwrap()
                    .entry("arguments")
                    .or_insert_with(|| Value::Object(Map::new()));
                let list = slot
                    .as_object_mut()
                    .unwrap()
                    .entry(key)
                    .or_insert_with(|| Value::Array(Vec::new()));
                if let Some(arr) = list.as_array_mut() {
                    arr.extend(extra);
                }
            }
        }
    }

    std::fs::create_dir_all(inst).map_err(|e| e.to_string())?;
    let json_path = inst.join(format!("{inst_id}.json"));
    std::fs::write(
        &json_path,
        serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let jar = inst.join(format!("{inst_id}.jar"));
    std::fs::copy(&base.jar, &jar).map_err(|e| format!("复制客户端 jar 失败 {e}"))?;
    Ok(json_path)
}

pub struct Verified {
    pub libraries: usize,
    pub libraries_missing: usize,
}

/// 四样齐全才算装好：版本 json、客户端 jar、库、资源索引。
pub fn verify(root: &Path, inst: &Path, inst_id: &str) -> Result<Verified, String> {
    let json_path = inst.join(format!("{inst_id}.json"));
    let bytes = std::fs::read(&json_path).map_err(|_| "verify · 版本 json 缺失".to_string())?;
    let json: Value = serde_json::from_slice(&bytes).map_err(|e| format!("verify · {e}"))?;
    if json.get("id").and_then(Value::as_str) != Some(inst_id) {
        return Err("verify · 版本 id 不匹配".into());
    }
    let jar = inst.join(format!("{inst_id}.jar"));
    let ok = std::fs::metadata(&jar).map(|m| m.len() > 1024).unwrap_or(false);
    if !ok {
        return Err("verify · 客户端 jar 缺失".into());
    }
    let libs = library_targets(&json);
    let total = libs.len();
    let missing = libs
        .iter()
        .filter(|(path, _, _, _)| {
            !root
                .join("libraries")
                .join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
                .exists()
        })
        .count();
    let index = json
        .get("assetIndex")
        .and_then(|i| i.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if !index.is_empty()
        && !root.join("assets").join("indexes").join(format!("{index}.json")).exists()
    {
        return Err("verify · 资源索引缺失".into());
    }
    crate::log::info(
        "校验",
        &format!("库 {}/{total} · 缺 {missing}", total - missing),
        Some("verify"),
    );
    Ok(Verified {
        libraries: total - missing,
        libraries_missing: missing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 资源必须官方优先：BMCLAPI 现在限速严重，镜像优先等于逐个撞慢源。
    #[test]
    fn asset_source_prefers_official() {
        let urls = asset_urls("abcdef0123456789");
        assert!(urls[0].starts_with(RESOURCES), "{}", urls[0]);
        assert!(urls[1].contains("bmclapi"), "{}", urls[1]);
    }

    /// 库必须阿里云优先；原始地址永远兜底，NeoForge 自有构件靠它。
    #[test]
    fn lib_source_prefers_aliyun_and_keeps_original() {
        let original = "https://maven.neoforged.net/releases/org/openjdk/nashorn/nashorn-core/15.4/nashorn-core-15.4.jar";
        let urls = lib_urls("org/openjdk/nashorn/nashorn-core/15.4/nashorn-core-15.4.jar", original);
        assert!(urls[0].starts_with(ALIYUN_MAVEN), "{}", urls[0]);
        assert!(urls[1].contains("bmclapi"), "{}", urls[1]);
        assert_eq!(urls.last().map(String::as_str), Some(original));
    }

    /// `com.mojang` 这类库：官方库站比 BMCLAPI 快一个量级，必须排第二。
    #[test]
    fn mojang_libraries_prefer_official_before_bmclapi() {
        let original = "https://libraries.minecraft.net/com/mojang/brigadier/1.3.10/brigadier-1.3.10.jar";
        let urls = lib_urls("com/mojang/brigadier/1.3.10/brigadier-1.3.10.jar", original);
        assert!(urls[0].starts_with(ALIYUN_MAVEN), "{}", urls[0]);
        assert_eq!(urls[1], original);
        assert!(urls[2].contains("bmclapi"), "{}", urls[2]);
    }
}
