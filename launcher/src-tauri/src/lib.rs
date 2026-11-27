use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[cfg(target_os = "windows")]
fn enable_dpi_awareness() {
    use windows::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

mod accounts;
mod auth;
mod config;
mod download;
mod game;
pub mod import;
pub mod icon_cache;
pub mod instances;
mod java;
mod log;
mod metrics;
mod net;
mod netproxy;
pub mod providers;
mod secrets;
mod system;
#[cfg(target_os = "windows")]
mod glass;

/// 版本号统一从 Cargo.toml 取，日志与关于页都读它。
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 调试 CLI / 供应商调用用；正常命令走 `secrets::load_cf_key`。
pub fn load_cf_key(root: &std::path::Path) -> Option<String> {
    secrets::load_cf_key(root).map(|(key, _)| key)
}

struct AppState {
    db: std::sync::Mutex<storage::Db>,
    config: std::sync::Mutex<config::AppConfig>,
    root: PathBuf,
    last_exit_abnormal: std::sync::Mutex<bool>,
    /// 当前挂起的微软设备码流程；同一时刻只允许一个。
    auth: std::sync::Mutex<Option<auth::PendingDevice>>,
}

static SAVE_GEN: AtomicU64 = AtomicU64::new(0);

/// 拖动时只让最后一次在 300 ms 后落盘，避免同步写文件拖慢手感。
fn schedule_save(root: PathBuf, cfg: config::AppConfig) {
    let generation = SAVE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        if SAVE_GEN.load(Ordering::SeqCst) == generation {
            let _ = config::save(&root, &cfg);
        }
    });
}

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
fn fatal_message(msg: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    let text: Vec<u16> = OsStr::new(msg).encode_wide().chain(Some(0)).collect();
    let title: Vec<u16> = OsStr::new("NextStation Launcher").encode_wide().chain(Some(0)).collect();

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            hwnd: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            utype: u32,
        ) -> i32;
    }

    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            0x10 | 0x0,
        );
    }
}

/// EXE 所在目录即软件根目录。所有持久化路径都从这里推导，绝不落到 C 盘。
fn app_root() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn prepare_layout(root: &PathBuf) -> Result<(), String> {
    migrate_layout(root);

    let dirs = [
        root.join("data"),
        root.join("data/runtime"),
        root.join("data/runtime/webview"),
        root.join("data/runtime/tmp"),
        root.join("data/logs"),
        root.join(".minecraft"),
    ];
    for dir in dirs {
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("无法创建目录：{}\n{}", dir.display(), e))?;
    }

    let probe = root.join("data/.write-probe");
    std::fs::write(&probe, b"ok")
        .map_err(|e| format!("EXE 所在目录不可写：{}\n{}", root.display(), e))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// 0.1.28 及以前的运行期文件散在 `data/` 顶层，这里整体挪进 `data/runtime/`。
/// 只在目标不存在时移动，重复执行是安全的。
fn migrate_layout(root: &PathBuf) {
    let data = root.join("data");
    let runtime = data.join("runtime");
    if !runtime.exists() {
        let _ = std::fs::create_dir_all(&runtime);
    }

    // 目录：整体搬迁
    for (from, to) in [
        (data.join("webui"), runtime.join("webview")),
        (data.join("cache"), runtime.join("cache")),
        (data.join("tmp"), runtime.join("tmp")),
    ] {
        if from.exists() && !to.exists() {
            let _ = std::fs::rename(&from, &to);
        }
    }

    // 单文件：索引（含 wal/shm）、凭据、玻璃自检
    for (from, to) in [
        (data.join("index.db"), runtime.join("index.db")),
        (data.join("index.db-wal"), runtime.join("index.db-wal")),
        (data.join("index.db-shm"), runtime.join("index.db-shm")),
        (data.join("secrets.bin"), runtime.join("secrets.bin")),
        (data.join("glass-result.txt"), runtime.join("glass-result.txt")),
    ] {
        if from.exists() && !to.exists() {
            let _ = std::fs::rename(&from, &to);
        }
    }
}

#[tauri::command]
fn scan_instances(state: tauri::State<'_, AppState>) -> Result<Vec<storage::InstanceRow>, String> {
    let started = std::time::Instant::now();
    let mut db = state
        .db
        .lock()
        .map_err(|_| log::err("dbBusy", "sqlite mutex poisoned"))?;
    let rows = instances::scan_and_store(&mut db, &instances::versions_dir(&state.root))?;
    log::info(
        "命令",
        &format!(
            "scan_instances 完成 · {} 个实例 · {}ms",
            rows.len(),
            started.elapsed().as_millis()
        ),
        None,
    );
    Ok(rows)
}

/// 只读：解析整合包，返回给确认框看的摘要，不落一个字节。
#[tauri::command]
async fn import_pack_preview(path: String) -> Result<import::ImportPreview, import::ImportError> {
    tauri::async_runtime::spawn_blocking(move || import::preview(&path))
        .await
        .map_err(|e| import::ImportError::new("internal", e))?
}

/// 真正导入：解 overrides、写账本、一次性改名。失败不留半成品。
#[tauri::command]
async fn import_pack_run(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    path: String,
    name: Option<String>,
    // 单字段名，避免 camelCase / snake_case 转换带来的歧义。
    task: Option<String>,
) -> Result<import::ImportResult, import::ImportError> {
    use tauri::Emitter;
    // 每次开始安装先把取消开关复位，否则上一次取消会把这一次也带走。
    download::reset_abort();
    let root = state.root.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let emit = |event: import::TaskEvent| {
            let _ = app.emit("task://progress", &event);
        };
        import::run_with(
            &root,
            &path,
            name.as_deref(),
            task.as_deref(),
            Some(&emit),
            true,
        )
    })
        .await
        .map_err(|e| import::ImportError::new("internal", e))?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DeletedInstance {
    id: String,
    path: String,
    freed_bytes: u64,
}

/// 删除整个实例目录（含存档与配置），不可撤销；删完顺手清索引。
#[tauri::command]
fn delete_instance(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DeletedInstance, import::ImportError> {
    let started = std::time::Instant::now();
    let (path, freed) = instances::delete_instance(&state.root, &id)
        .map_err(|e| import::ImportError::new(e.code(), e.detail()))?;
    {
        let mut db = state
            .db
            .lock()
            .map_err(|_| import::ImportError::new("busy", "db mutex poisoned"))?;
        if let Err(e) = db.remove(&id) {
            log::warn(
                "命令",
                &format!("删除实例后清理索引失败：{e}"),
                Some(&id),
            );
        }
    }
    log::info(
        "命令",
        &format!(
            "delete_instance 完成 · {id} · {freed} 字节 · {}ms",
            started.elapsed().as_millis()
        ),
        Some(&id),
    );
    Ok(DeletedInstance {
        id,
        path: path.to_string_lossy().to_string(),
        freed_bytes: freed,
    })
}

/// 移至系统回收站（可从 Explorer 恢复），同样清索引。
#[tauri::command]
fn trash_instance(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<DeletedInstance, import::ImportError> {
    let started = std::time::Instant::now();
    let (path, freed) = instances::trash_instance(&state.root, &id)
        .map_err(|e| import::ImportError::new(e.code(), e.detail()))?;
    {
        let mut db = state
            .db
            .lock()
            .map_err(|_| import::ImportError::new("busy", "db mutex poisoned"))?;
        if let Err(e) = db.remove(&id) {
            log::warn(
                "命令",
                &format!("移至回收站后清理索引失败：{e}"),
                Some(&id),
            );
        }
    }
    log::info(
        "命令",
        &format!(
            "trash_instance 完成 · {id} · {freed} 字节 · {}ms",
            started.elapsed().as_millis()
        ),
        Some(&id),
    );
    Ok(DeletedInstance {
        id,
        path: path.to_string_lossy().to_string(),
        freed_bytes: freed,
    })
}

fn provider_err(op: &str, detail: String) -> import::ImportError {
    log::error("供应商", &format!("{op} · {detail}"), Some(op));
    import::ImportError::new("provider", detail)
}

#[tauri::command]
fn metrics_get() -> metrics::Metrics {
    metrics::sample()
}

/// 取消当前安装：中止下载循环，并清空下载缓存（不做断点续传）。
#[tauri::command]
fn cancel_install() -> bool {
    download::abort();
    game::kill_installer();
    log::warn("安装", "用户取消安装，正在中止下载", Some("install"));
    true
}

/// 用系统默认浏览器打开 http(s) 链接；只允许这两种协议。
#[tauri::command]
fn open_external(url: String) -> Result<(), import::ImportError> {
    let url = url.trim().to_string();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(import::ImportError::new("unsafe_url", url));
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let wide = |value: &str| -> Vec<u16> {
            std::ffi::OsStr::new(value)
                .encode_wide()
                .chain(Some(0))
                .collect()
        };
        let operation = wide("open");
        let file = wide(&url);
        let result = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(operation.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            return Err(import::ImportError::new(
                "open_failed",
                format!("ShellExecute {}", result.0 as isize),
            ));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err(import::ImportError::new("unsupported", "windows only"))
    }
}

#[tauri::command]
async fn search_packs(
    state: tauri::State<'_, AppState>,
    provider: String,
    query: String,
    limit: Option<usize>,
    offset: Option<usize>,
    game: Option<String>,
    loader: Option<String>,
    force: Option<bool>,
) -> Result<providers::PackPage, import::ImportError> {
    let root = state.root.clone();
    let key = secrets::load_cf_key(&root).map(|(key, _)| key);
    tauri::async_runtime::spawn_blocking(move || {
        let started = std::time::Instant::now();
        let cache = providers::cache::JsonCache::new(&root);
        let page = providers::search(
            &provider,
            &query,
            limit.unwrap_or(20).clamp(1, 50),
            offset.unwrap_or(0),
            game.as_deref(),
            loader.as_deref(),
            force.unwrap_or(false),
            &cache,
            key.as_deref(),
        )
        .map_err(|e| provider_err("search", e))?;
        log::info(
            "命令",
            &format!(
                "search_packs · {provider} · {query:?} · {} 条 / 共 {} · {}ms",
                page.items.len(),
                page.total,
                started.elapsed().as_millis()
            ),
            None,
        );
        Ok(page)
    })
    .await
    .map_err(|e| import::ImportError::new("internal", e))?
}

#[tauri::command]
async fn list_pack_versions(
    state: tauri::State<'_, AppState>,
    provider: String,
    project: String,
    force: Option<bool>,
) -> Result<Vec<providers::PackVersion>, import::ImportError> {
    let root = state.root.clone();
    let key = secrets::load_cf_key(&root).map(|(key, _)| key);
    tauri::async_runtime::spawn_blocking(move || {
        let started = std::time::Instant::now();
        let cache = providers::cache::JsonCache::new(&root);
        let list = providers::versions(
            &provider,
            &project,
            force.unwrap_or(false),
            &cache,
            key.as_deref(),
        )
        .map_err(|e| provider_err("versions", e))?;
        log::info(
            "命令",
            &format!(
                "list_pack_versions · {provider}/{project} · {} 个 · {}ms",
                list.len(),
                started.elapsed().as_millis()
            ),
            None,
        );
        Ok(list)
    })
    .await
    .map_err(|e| import::ImportError::new("internal", e))?
}

#[tauri::command]
async fn list_game_versions(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<providers::GameVersionInfo>, import::ImportError> {
    let root = state.root.clone();
    let key = secrets::load_cf_key(&root).map(|(key, _)| key);
    tauri::async_runtime::spawn_blocking(move || {
        let started = std::time::Instant::now();
        let cache = providers::cache::JsonCache::new(&root);
        let list = providers::game_versions(&cache, key.as_deref())
            .map_err(|e| provider_err("gameVersions", e))?;
        log::info(
            "命令",
            &format!(
                "list_game_versions · {} 个 · {}ms",
                list.len(),
                started.elapsed().as_millis()
            ),
            None,
        );
        Ok(list)
    })
    .await
    .map_err(|e| import::ImportError::new("internal", e))?
}

/// 批量解析图标；失败的位置返回 null，前端回退色块。
#[tauri::command]
async fn pack_icons(
    state: tauri::State<'_, AppState>,
    urls: Vec<String>,
) -> Result<Vec<Option<String>>, String> {
    let icons = icon_cache::IconCache::new(&state.root);
    let started = std::time::Instant::now();
    let count = urls.len();
    let list = tauri::async_runtime::spawn_blocking(move || {
        icons.ensure_many(&urls, 4)
    })
    .await
    .unwrap_or_default();
    if started.elapsed().as_millis() > 500 {
        log::info(
            "命令",
            &format!(
                "pack_icons · {count} 个 · {}ms",
                started.elapsed().as_millis()
            ),
            None,
        );
    }
    Ok(list)
}

/// 网络安装：解析版本 → 下载整合包 →（CF）补齐 pending → 下载全部文件并落盘。
#[tauri::command]
async fn install_pack(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    provider: String,
    project: String,
    version: String,
    name: Option<String>,
    task: Option<String>,
) -> Result<import::ImportResult, import::ImportError> {
    use tauri::Emitter;
    // 进门先落一行：任务到底有没有到后端，一查日志就知道，不再靠猜。
    log::info(
        "安装",
        &format!(
            "进入命令 · {provider}/{project}/{version} · task={} · name={}",
            task.as_deref().unwrap_or("-"),
            name.as_deref().unwrap_or("-")
        ),
        Some("install"),
    );
    let root = state.root.clone();
    let concurrency = state
        .config
        .lock()
        .map(|cfg| cfg.download.concurrency)
        .unwrap_or(4);
    let key = secrets::load_cf_key(&root).map(|(key, _)| key);

    tauri::async_runtime::spawn_blocking(move || {
        let emit = |event: import::TaskEvent| {
            let _ = app.emit("task://progress", &event);
        };
        // 此时还没解析清单，不知道加载器类型；先用 Forge 形状占位，
        // 解析完清单后会用真实步骤表重新发事件。
        let steps: Vec<String> =
            import::network_steps(&core_pack::LoaderKind::NeoForge);
        let task_title = name.clone().unwrap_or_else(|| project.clone());
        let task_owned = task.clone();
        let read_index = steps.iter().position(|step| step == "read").unwrap_or(0);

        let resolved =
            providers::resolve_install(&provider, &project, &version, key.as_deref())
                .map_err(|e| provider_err("resolve", e))?;
        log::info(
            "安装",
            &format!(
                "resolve · {} · {} · {} 字节 · 候选地址 {} 个",
                provider,
                resolved.file_name,
                resolved.size,
                resolved.urls.len()
            ),
            Some("install"),
        );

        let last = std::sync::Mutex::new(std::time::Instant::now());
        let report_pack = |bytes: u64| {
            let Some(id) = task_owned.as_deref() else {
                return;
            };
            let mut guard = match last.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if bytes != 0 && guard.elapsed().as_millis() < 100 {
                return;
            }
            *guard = std::time::Instant::now();
            let percent = if resolved.size > 0 {
                ((bytes.min(resolved.size) * 100 / resolved.size).min(100)) as u8
            } else {
                0
            };
            emit(import::TaskEvent {
                id: id.to_string(),
                kind: "install".into(),
                title: task_title.clone(),
                step: "read".into(),
                steps: steps.clone(),
                step_info: import::step_snapshot(
                    &steps,
                    read_index,
                    Some(percent),
                    Some(resolved.file_name.clone()),
                ),
                done: read_index,
                total: steps.len(),
                files_done: 0,
                files_total: 0,
                bytes_done: bytes,
                bytes_total: resolved.size,
                disk_done: bytes,
                current_file: Some(resolved.file_name.clone()),
                state: "running".into(),
                error: None,
                error_detail: None,
            });
        };
        report_pack(0);
        log::info(
            "安装",
            &format!("开始下载整合包 {}", resolved.file_name),
            Some("install"),
        );

        let cache = core_cache::Cache::new(&root);
        let (_zip_sha1, zip_size, zip_path) = download::fetch_to_cache_with(
            &cache,
            &resolved.urls,
            resolved.sha1.as_deref(),
            &report_pack,
        )
        .map_err(|e| import::ImportError::new("download", e))?;
        log::info(
            "安装",
            &format!("整合包下载完成 {} · {} 字节", resolved.file_name, zip_size),
            Some("install"),
        );

        let mut manifest = core_pack::parse_file(&zip_path)
            .map_err(|e| import::ImportError::from(e))?;
        log::info(
            "安装",
            &format!(
                "清单解析完成 · {} · {} {} · files {} · pending {}",
                manifest.pack.name,
                manifest.pack.loader.kind.display(),
                manifest.pack.minecraft,
                manifest.entries.len(),
                manifest.pending.len()
            ),
            Some("install"),
        );

        // CurseForge 清单只有 project/file 两个 ID，装机前要换成下载地址。
        // 一个 400 模组的包就是 400 次请求：必须并发 + 缓存 + 有进度 + 有日志，
        // 否则界面会停在“读取”上好几分钟，日志里一句话都没有。
        let live_steps = import::network_steps(&manifest.pack.loader.kind);
        let resolve_index = live_steps
            .iter()
            .position(|step| step == "resolve")
            .unwrap_or(1);
        if manifest.pack.provider == core_pack::Provider::Curseforge
            && !manifest.pending.is_empty()
        {
            let ids: Vec<(i64, i64)> = manifest
                .pending
                .iter()
                .map(|pending| (pending.project_id, pending.file_id))
                .collect();
            let cache = providers::cache::JsonCache::new(&root);
            // 498 个 CF 文件，12 线程要 20 秒；PCL 那边是按 64 线程打的。
            let threads = (concurrency as usize * 4).clamp(8, 48);
            let gate = std::sync::Mutex::new(std::time::Instant::now());
            let report_resolve = |done: usize, total: usize, item: &Result<providers::ResolvedPack, String>| {
                let Some(id) = task_owned.as_deref() else {
                    return;
                };
                // 400 次请求 × 每次一条事件会把 WebView 打满，150ms 节流一次；
                // 但最后一个一定要发，不能停在 399/400。
                if done != total {
                    let mut guard = match gate.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    if guard.elapsed().as_millis() < 150 {
                        return;
                    }
                    *guard = std::time::Instant::now();
                }
                let current = match item {
                    Ok(pack) => pack.file_name.clone(),
                    Err(_) => format!("{done}/{total}"),
                };
                let percent = if total > 0 {
                    ((done as u64 * 100 / total as u64).min(100)) as u8
                } else {
                    0
                };
                emit(import::TaskEvent {
                    id: id.to_string(),
                    kind: "install".into(),
                    title: task_title.clone(),
                    step: "resolve".into(),
                    steps: live_steps.clone(),
                    step_info: import::step_snapshot(
                        &live_steps,
                        resolve_index,
                        Some(percent),
                        Some(current.clone()),
                    ),
                    done: resolve_index,
                    total: live_steps.len(),
                    files_done: done,
                    files_total: total,
                    bytes_done: 0,
                    bytes_total: 0,
                    disk_done: 0,
                    current_file: Some(current),
                    state: "running".into(),
                    error: None,
                    error_detail: None,
                });
            };

            let outcome = providers::curseforge::resolve_files(
                &ids,
                key.as_deref(),
                &cache,
                threads,
                &report_resolve,
            );

            let pending = std::mem::take(&mut manifest.pending);
            let mut entries = Vec::with_capacity(pending.len());
            let mut kept = Vec::new();
            let mut ok = 0usize;
            let mut failed = 0usize;
            for (item, (_project, _file, result)) in pending.into_iter().zip(outcome.resolutions) {
                match result {
                    Ok(file) => {
                        ok += 1;
                        let path = core_pack::path::normalize(&format!("mods/{}", file.file_name))
                            .map_err(|e| import::ImportError::from(e))?;
                        entries.push(core_pack::ManifestEntry {
                            path,
                            sha1: file.sha1.clone(),
                            sha512: None,
                            size: Some(file.size),
                            env: core_pack::Env::Both,
                            optional: !item.required,
                            downloads: file.urls.clone(),
                            origin: Some(core_pack::Origin {
                                provider: core_pack::Provider::Curseforge,
                                project_id: Some(item.project_id),
                                file_id: Some(item.file_id),
                            }),
                        });
                    }
                    Err(err) => {
                        failed += 1;
                        log::warn(
                            "安装",
                            &format!(
                                "文件解析失败 · {}/{} · {err}",
                                item.project_id, item.file_id
                            ),
                            Some("install"),
                        );
                        kept.push(item);
                    }
                }
            }
            manifest.entries.extend(entries);
            manifest.pending = kept;
            log::info(
                "安装",
                &format!(
                    "CurseForge 文件解析完成 · 成功 {} · 失败 {} · 缓存命中 {} · 回源 {} · {}ms · 条目共 {}",
                    ok,
                    failed,
                    outcome.hits,
                    outcome.fetches,
                    outcome.elapsed_ms,
                    manifest.entries.len()
                ),
                Some("install"),
            );
            if ok == 0 && failed > 0 {
                return Err(import::ImportError::new(
                    "provider",
                    format!("全部 {failed} 个文件解析失败"),
                ));
            }
        }

        log::info(
            "安装",
            &format!("开始安装实例 · {} · 并发 {}", task_title, concurrency),
            Some("install"),
        );
        import::install_from_zip(
            &root,
            &zip_path,
            &manifest,
            name.as_deref(),
            concurrency,
            task.as_deref(),
            Some(&emit),
            true,
            true,
        )
        .map_err(|err| {
            if err.code == "canceled" {
                // 按约定：取消 = 不保留任何已下载内容，下次从头再来。
                let _ = std::fs::remove_dir_all(root.join("data").join("runtime").join("cache"));
                let mc = root.join(".minecraft");
                // 安装器写到 .minecraft 的半成品：缓存目录与临时实例。
                let _ = std::fs::remove_dir_all(mc.join("data"));
                if let Ok(entries) = std::fs::read_dir(mc.join("versions")) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with(".import-") {
                            let _ = std::fs::remove_dir_all(entry.path());
                        } else if name.starts_with("neoforge-") || name.starts_with("forge-") {
                            // 安装器写了一半的加载器版本目录，属于半成品。
                            let _ = std::fs::remove_dir_all(entry.path());
                        }
                    }
                }
                log::warn("安装", "已取消，下载缓存已清空", Some("install"));
            }
            err
        })
    })
    .await
    .map_err(|e| import::ImportError::new("internal", e))?
}

/// 扫描本机 Java。跑在后台线程里，绝不阻塞界面。
#[tauri::command]
async fn scan_java() -> Result<Vec<java::JavaInfo>, String> {
    let started = std::time::Instant::now();
    let result = tauri::async_runtime::spawn_blocking(java::scan)
        .await
        .map_err(|e| log::err("javaScanFailed", e))?;
    log::info(
        "命令",
        &format!(
            "scan_java 完成 · {} 个 Java · {}ms",
            result.len(),
            started.elapsed().as_millis()
        ),
        None,
    );
    Ok(result)
}

/// 软件根目录（EXE 所在目录）。设置页的「目录与数据」用它显示真实位置。
#[tauri::command]
fn get_root_path(state: tauri::State<'_, AppState>) -> String {
    state.root.to_string_lossy().to_string()
}

/// 本机物理内存与自动分配建议值。设置页「内存分配」用。
#[tauri::command]
fn get_memory_info() -> system::MemoryInfo {
    system::memory_info()
}

/// CurseForge Key 的当前状态（是否已存、末四位、是否本机共享）。
#[tauri::command]
fn cf_key_status(state: tauri::State<'_, AppState>) -> secrets::CfKeyStatus {
    secrets::status(&state.root)
}

/// 保存 Key：先联网确认，再 DPAPI 加密落盘。
#[tauri::command]
async fn cf_key_save(
    key: String,
    share: bool,
    state: tauri::State<'_, AppState>,
) -> Result<secrets::CfKeyStatus, String> {
    let key = key.trim().to_string();
    log::info("操作", "保存 CurseForge Key 开始", None);
    if key.is_empty() {
        log::error("操作", "保存 CurseForge Key 失败：内容为空", None);
        return Err("error.cfKeyEmpty".to_string());
    }
    if key.chars().any(|c| c.is_whitespace()) {
        log::error("操作", "保存 CurseForge Key 失败：内容含空格", None);
        return Err("error.cfKeySpace".to_string());
    }

    let probe = key.clone();
    let joined = tauri::async_runtime::spawn_blocking(move || net::validate_cf_key(&probe))
        .await
        .map_err(|e| log::err("verifyFailed", e))?;
    if !joined? {
        log::error("操作", "保存 CurseForge Key 失败：CurseForge 拒绝", None);
        return Err("error.cfKeyRejected".to_string());
    }

    secrets::store_cf_key(&state.root, &key, share)?;
    log::info(
        "操作",
        &format!(
            "保存 CurseForge Key 成功 ····{} · 本机共享={share}",
            secrets::tail_of(&key)
        ),
        None,
    );
    Ok(secrets::status(&state.root))
}

/// 用已保存的 Key 再验证一次。
#[tauri::command]
async fn cf_key_test(state: tauri::State<'_, AppState>) -> Result<bool, String> {
    let (key, _) = secrets::load_cf_key(&state.root)
        .ok_or_else(|| "error.cfKeyMissing".to_string())?;
    let joined = tauri::async_runtime::spawn_blocking(move || net::validate_cf_key(&key))
        .await
        .map_err(|e| log::err("verifyFailed", e))?;
    joined
}

#[tauri::command]
fn cf_key_clear(state: tauri::State<'_, AppState>) -> Result<secrets::CfKeyStatus, String> {
    secrets::clear_cf_key(&state.root)?;
    log::info("操作", "已清除 CurseForge Key", None);
    Ok(secrets::status(&state.root))
}

#[tauri::command]
fn get_theme(state: tauri::State<'_, AppState>) -> config::ThemeSettings {
    state
        .config
        .lock()
        .map(|c| c.theme.clone())
        .unwrap_or_default()
}

/// 一次性取全部设置。前端设置页只读这一个接口。
#[tauri::command]
fn get_config(state: tauri::State<'_, AppState>) -> config::AppConfig {
    state
        .config
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default()
}

/// 整份写回设置。数值在这里统一收口，避免前端传越界值把界面搞坏。
#[tauri::command]
fn set_config(
    mut next: config::AppConfig,
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    use tauri::Manager;

    next.theme.transparency = next.theme.transparency.min(100);
    next.theme.panel_transparency = next.theme.panel_transparency.min(100);
    next.download.concurrency = next.download.concurrency.clamp(1, 16);
    next.download.retries = next.download.retries.min(10);
    next.download.connect_timeout_s = next.download.connect_timeout_s.clamp(5, 300);
    next.download.read_timeout_s = next.download.read_timeout_s.clamp(5, 600);
    next.ui.scale = next.ui.scale.clamp(75, 150);
    next.update.backup_keep = next.update.backup_keep.min(50);
    next.log.keep_days = next.log.keep_days.min(365);
    netproxy::set(&next.download.proxy_mode, &next.download.proxy_url);

    let transparency = next.theme.transparency;
    {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| log::err("configBusy", "config mutex poisoned"))?;
        *cfg = next.clone();
    }
    if let Some(win) = app.get_webview_window("main") {
        apply_backdrop(&win, config::backdrop_alpha(transparency));
    }
    #[cfg(target_os = "windows")]
    glass::set_blur_opacity(config::blur_opacity(transparency));
    schedule_save(state.root.clone(), next);
    Ok(())
}

#[tauri::command]
fn accounts_load(state: tauri::State<'_, AppState>) -> accounts::AccountStore {
    accounts::load(&state.root)
}

#[tauri::command]
fn account_add_offline(
    name: String,
    state: tauri::State<'_, AppState>,
) -> Result<accounts::AccountStore, String> {
    accounts::add_offline(&state.root, &name)
}

#[tauri::command]
fn account_remove(
    id: String,
    state: tauri::State<'_, AppState>,
) -> Result<accounts::AccountStore, String> {
    // 微软账号退出时连令牌一起删，避免留下能刷新出新会话的孤儿 refresh token。
    auth::forget_token(&state.root, &id);
    accounts::remove(&state.root, &id)
}

#[tauri::command]
fn account_select(
    id: String,
    state: tauri::State<'_, AppState>,
) -> Result<accounts::AccountStore, String> {
    accounts::select(&state.root, &id)
}

#[tauri::command]
fn account_set_skin(
    id: String,
    data_url: String,
    state: tauri::State<'_, AppState>,
) -> Result<accounts::AccountStore, String> {
    accounts::set_skin(&state.root, &id, &data_url)
}

/// 申请微软设备码：返回用户要输入的代码与链接，后端记住待轮询的 device_code。
#[tauri::command]
fn ms_device_start(state: tauri::State<'_, AppState>) -> Result<auth::DeviceCodeInfo, String> {
    let (info, pending) = auth::device_start(&state.root)?;
    {
        let mut slot = state.auth.lock().map_err(|_| "authBusy".to_string())?;
        *slot = Some(pending);
    }
    log::info("账号", "已申请微软设备码，等待浏览器授权", None);
    Ok(info)
}

/// 轮询一次设备码结果。前端按 `interval` 自行节拍调用，后端不阻塞。
#[tauri::command]
fn ms_device_poll(state: tauri::State<'_, AppState>) -> Result<auth::PollResult, String> {
    let pending = {
        let slot = state.auth.lock().map_err(|_| "authBusy".to_string())?;
        slot.clone().ok_or_else(|| "noPending".to_string())?
    };
    let result = auth::device_poll(&state.root, &pending)?;
    if result.state == "done" || result.state == "error" {
        if let Ok(mut slot) = state.auth.lock() {
            *slot = None;
        }
    }
    match result.state.as_str() {
        "done" => log::info(
            "账号",
            &format!(
                "微软登录成功：{}",
                result
                    .account
                    .as_ref()
                    .map(|account| account.name.as_str())
                    .unwrap_or("?")
            ),
            None,
        ),
        "error" => log::warn(
            "账号",
            &format!(
                "微软登录失败：{}",
                result.code.as_deref().unwrap_or("unknown")
            ),
            None,
        ),
        _ => {}
    }
    Ok(result)
}

/// 用户关掉登录框时清掉待轮询状态，避免后台继续拿着过期 device_code。
#[tauri::command]
fn ms_device_cancel(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let mut slot = state.auth.lock().map_err(|_| "authBusy".to_string())?;
    *slot = None;
    Ok(())
}

#[tauri::command]
fn set_theme_transparency(
    value: u8,
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    use tauri::Manager;
    let value = value.min(100);
    let snapshot = {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| log::err("configBusy", "config mutex poisoned"))?;
        cfg.theme.transparency = value;
        cfg.clone()
    };
    if let Some(win) = app.get_webview_window("main") {
        apply_backdrop(&win, config::backdrop_alpha(value));
    }
    #[cfg(target_os = "windows")]
    glass::set_blur_opacity(config::blur_opacity(value));
    schedule_save(state.root.clone(), snapshot);
    Ok(())
}

#[tauri::command]
fn refresh_backdrop(state: tauri::State<'_, AppState>, app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    let alpha = state
        .config
        .lock()
        .map(|c| config::backdrop_alpha(c.theme.transparency))
        .unwrap_or(170);
    if let Some(win) = app.get_webview_window("main") {
        apply_backdrop(&win, alpha);
    }
    Ok(())
}

#[tauri::command]
fn set_panel_transparency(value: u8, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let snapshot = {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| log::err("configBusy", "config mutex poisoned"))?;
        cfg.theme.panel_transparency = value.min(100);
        cfg.clone()
    };
    schedule_save(state.root.clone(), snapshot);
    Ok(())
}

#[tauri::command]
fn set_theme_palette(
    mode: String,
    ink: String,
    accent: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    let snapshot = {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| log::err("configBusy", "config mutex poisoned"))?;
        cfg.theme.mode = mode;
        cfg.theme.ink = ink;
        cfg.theme.accent = accent;
        cfg.clone()
    };
    schedule_save(state.root.clone(), snapshot);
    Ok(())
}

#[tauri::command]
fn log_front(level: String, category: String, message: String, op: Option<String>) {
    log::log_named(&level, &category, &message, op.as_deref());
}

#[tauri::command]
fn get_log_level() -> String {
    log::level_name()
}

#[tauri::command]
fn set_log_level(level: String, state: tauri::State<'_, AppState>) -> Result<(), String> {
    log::set_level(&level);
    let snapshot = {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| log::err("configBusy", "config mutex poisoned"))?;
        cfg.log.level = log::level_name();
        cfg.clone()
    };
    schedule_save(state.root.clone(), snapshot);
    Ok(())
}

#[tauri::command]
fn recent_logs(limit: Option<usize>) -> Vec<log::LogLine> {
    log::recent(limit.unwrap_or(300).min(2000))
}

#[tauri::command]
fn open_logs_folder(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let dir = state.root.join("data/logs");
    let _ = std::fs::create_dir_all(&dir);
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| log::err("openFolderFailed", e))?;
    Ok(())
}

#[tauri::command]
fn export_diagnostics(state: tauri::State<'_, AppState>) -> Result<String, String> {
    log::info("日志", "开始导出诊断包", None);
    match log::export(&state.root, APP_VERSION) {
        Ok(path) => {
            log::info("日志", &format!("诊断包已生成：{}", path.display()), None);
            Ok(path.to_string_lossy().to_string())
        }
        Err(e) => {
            log::error("日志", &format!("导出失败：{e}"), None);
            Err(e)
        }
    }
}

#[tauri::command]
fn take_last_exit(state: tauri::State<'_, AppState>) -> bool {
    match state.last_exit_abnormal.lock() {
        Ok(mut flag) => {
            let value = *flag;
            *flag = false;
            value
        }
        Err(_) => false,
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LanguageEntry {
    code: String,
    name: String,
}

/// 打进 EXE 的中文模板：首启时写到 `data/Languages/zh-CN.json`。
const ZH_CN_TEMPLATE: &str = include_str!("../../src/i18n/zh-CN.json");

#[tauri::command]
fn ensure_languages_template(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let dir = state.root.join("data/Languages");
    std::fs::create_dir_all(&dir).map_err(|e| log::err("createDir", e))?;
    let path = dir.join("zh-CN.json");
    if !path.exists() {
        std::fs::write(&path, ZH_CN_TEMPLATE).map_err(|e| log::err("writeTemplate", e))?;
        log::info("语言", "已生成 zh-CN.json 模板", None);
    }
    Ok(())
}

fn safe_language_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 32
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[tauri::command]
fn list_languages(state: tauri::State<'_, AppState>) -> Vec<LanguageEntry> {
    let dir = state.root.join("data/Languages");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|v| v.to_str()) != Some("json") {
                continue;
            }
            let Some(code) = path.file_stem().and_then(|v| v.to_str()) else {
                continue;
            };
            if !safe_language_code(code) {
                log::warn(
                    "语言",
                    &format!("忽略非法语言文件名：{}", entry.file_name().to_string_lossy()),
                    None,
                );
                continue;
            }
            let name = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|value| {
                    value
                        .get("languageName")
                        .and_then(|n| n.as_str())
                        .map(|s| s.to_string())
                })
                .unwrap_or_else(|| code.to_string());
            out.push(LanguageEntry {
                code: code.to_string(),
                name,
            });
        }
    }
    out.sort_by(|a, b| a.code.cmp(&b.code));
    out
}

#[tauri::command]
fn read_language(code: String, state: tauri::State<'_, AppState>) -> Result<Option<String>, String> {
    if !safe_language_code(&code) {
        return Err("error.invalidLanguageCode".to_string());
    }
    let path = state
        .root
        .join("data/Languages")
        .join(format!("{code}.json"));
    if !path.exists() {
        return Ok(None);
    }
    std::fs::read_to_string(path)
        .map(Some)
        .map_err(|e| log::err("readLanguage", e))
}

fn apply_backdrop(win: &tauri::WebviewWindow, alpha: u8) {
    #[cfg(target_os = "windows")]
    {
            if let Ok(hwnd) = win.hwnd() {
            let h = hwnd.0 as isize;
                let _ = alpha;
            unsafe {
                let round: u32 = 2; // DWMWCP_ROUND
                let dark: u32 = 1;
                let _ = DwmSetWindowAttribute(
                    h,
                    33,
                    &round as *const u32 as *const core::ffi::c_void,
                    4,
                );
                let _ = DwmSetWindowAttribute(
                    h,
                    20,
                    &dark as *const u32 as *const core::ffi::c_void,
                    4,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (win, alpha);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    enable_dpi_awareness();

    let root = app_root();
    if let Err(msg) = prepare_layout(&root) {
        #[cfg(windows)]
        fatal_message(&msg);
        #[cfg(not(windows))]
        eprintln!("{msg}");
        std::process::exit(1);
    }

            // WebView2 的用户数据、临时解压全部留在软件根目录内，统一收进 data/runtime。
            std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", root.join("data/runtime/webview"));
            std::env::set_var("TMP", root.join("data/runtime/tmp"));
            std::env::set_var("TEMP", root.join("data/runtime/tmp"));

    let icons = icon_cache::IconCache::new(&root);
    tauri::Builder::default()
        .register_uri_scheme_protocol("nsl-icon", move |_ctx, request| {
            let hash = request.uri().path().trim_start_matches('/').to_string();
            match icons.read(&hash) {
                Some((bytes, mime)) => tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Cache-Control", "max-age=604800")
                    .body(bytes)
                    .unwrap(),
                None => tauri::http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .unwrap(),
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            use tauri::Manager;
            let last_exit_abnormal = log::last_session_abnormal(&root);
            let db = match storage::Db::open(&root.join("data/runtime/index.db")) {
                Ok(db) => db,
                Err(e) => {
                    #[cfg(windows)]
                    fatal_message(&format!("无法打开本地索引：{e}"));
                    std::process::exit(1);
                }
            };
            let cfg = config::load(&root);
            netproxy::set(&cfg.download.proxy_mode, &cfg.download.proxy_url);
            let transparency = cfg.theme.transparency;

            log::init(&root, app.handle().clone(), &cfg.log.level);
            std::panic::set_hook(Box::new(|info| {
                log::error("崩溃", &format!("{info}"), None);
                log::flush_blocking();
            }));
            log::info(
                "启动",
                &format!("主窗口就绪 · 根目录 {} · 上次异常退出：{last_exit_abnormal}", root.display()),
                None,
            );

            app.manage(AppState {
                db: std::sync::Mutex::new(db),
                config: std::sync::Mutex::new(cfg),
                root: root.clone(),
                last_exit_abnormal: std::sync::Mutex::new(last_exit_abnormal),
                auth: std::sync::Mutex::new(None),
            });

            let win = app
                .get_webview_window("main")
                .ok_or_else(|| tauri::Error::WindowNotFound)?;

            apply_backdrop(&win, config::backdrop_alpha(transparency));

            // 玻璃材质只有一种：伴生窗口 + host backdrop。失败时 glass::apply 内部回退 Acrylic。
            #[cfg(target_os = "windows")]
            {
                let outcome = if let Ok(hwnd) = win.hwnd() {
                    glass::apply(&win, hwnd.0 as isize, transparency)
                } else {
                    Err("无法取得主窗口 HWND".to_string())
                };
                let result = match &outcome {
                    Ok(()) => "ok".to_string(),
                    Err(e) => format!("error: {e}"),
                };
                let _ = std::fs::write(
                    root.join("data/runtime/glass-result.txt"),
                    format!("mode=host\nresult={result}\n"),
                );
                glass::set_blur_opacity(config::blur_opacity(transparency));
                if let Err(e) = outcome {
                    log::warn("玻璃", &format!("伴生窗口失败，已回退 Acrylic：{e}"), None);
                } else {
                    log::info("玻璃", "伴生窗口就绪", None);
                }
            }

            // 窗口保持 hidden，等前端首帧画完再 show（前端 shell.ts 负责）。
            let _ = &win;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            scan_instances,
            import_pack_preview,
            import_pack_run,
            delete_instance,
            trash_instance,
            search_packs,
            list_pack_versions,
            list_game_versions,
            open_external,
            pack_icons,
            metrics_get,
            cancel_install,
            install_pack,
            scan_java,
            get_root_path,
            get_memory_info,
            cf_key_status,
            cf_key_save,
            cf_key_test,
            cf_key_clear,
            log_front,
            get_log_level,
            set_log_level,
            recent_logs,
            open_logs_folder,
            export_diagnostics,
            take_last_exit,
            ensure_languages_template,
            list_languages,
            read_language,
            get_theme,
            get_config,
            set_config,
            accounts_load,
            account_add_offline,
            account_remove,
            account_select,
            account_set_skin,
            ms_device_start,
            ms_device_poll,
            ms_device_cancel,
            set_theme_transparency,
            set_panel_transparency,
            set_theme_palette,
            refresh_backdrop
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                log::info("启动", "会话结束", None);
                log::flush_blocking();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("nextstation-{tag}-{unique}"));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        dir
    }

    #[test]
    fn migrates_old_data_layout() {
        let root = temp_root("layout");
        std::fs::create_dir_all(root.join("data/webui/EBWebView")).unwrap();
        std::fs::create_dir_all(root.join("data/cache/icon")).unwrap();
        std::fs::write(root.join("data/index.db"), b"db").unwrap();
        std::fs::write(root.join("data/secrets.bin"), b"key").unwrap();

        migrate_layout(&root);

        assert!(root.join("data/runtime/webview/EBWebView").exists());
        assert!(root.join("data/runtime/cache/icon").exists());
        assert!(root.join("data/runtime/index.db").exists());
        assert!(root.join("data/runtime/secrets.bin").exists());
        assert!(!root.join("data/webui").exists());
        assert!(!root.join("data/index.db").exists());

        // 再跑一次不应出错、也不应把东西挪回去
        migrate_layout(&root);
        assert!(root.join("data/runtime/index.db").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn language_codes_are_restricted() {
        assert!(safe_language_code("zh-CN"));
        assert!(safe_language_code("en_US"));
        assert!(!safe_language_code(""));
        assert!(!safe_language_code("../evil"));
        assert!(!safe_language_code("en US"));
        assert!(!safe_language_code("en/../../x"));
    }
}
