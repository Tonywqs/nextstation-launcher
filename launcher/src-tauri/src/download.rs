//! 下载：HTTP → 内容缓存 → 实例。
//!
//! 大文件走单文件分段 Range + 多线程；每段独立超时、重试、换源。
//! 小文件或服务端不支持 Range 时退回单流。

use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

use core_pack::{Env, ManifestEntry};

const MIN_SEGMENT_BYTES: u64 = 1024 * 1024;
const MAX_SEGMENTS: usize = 8;
/// 超大文件（整合包 zip / 客户端 jar）单独给更多段：它们下载时没有别的文件抢连接。
const MAX_SEGMENTS_LARGE: usize = 32;
const LARGE_FILE_BYTES: u64 = 128 * 1024 * 1024;
const SEGMENT_THRESHOLD: u64 = 2 * 1024 * 1024;
/// 全局连接预算。实测 ForgeCDN：16 连接 6.6 MB/s、32 连接 11.2 MB/s、
/// 64 连接反而掉到 3.3 MB/s（过载惩罚），所以钉在 32。
const MAX_CONNECTIONS: usize = 32;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

pub type Cancel = Arc<AtomicBool>;

/// 全局取消开关：用户点"取消安装"时置位，所有下载/解析循环都会在下一拍退出。
/// 安装任务最多 2 个并发，取消按"当前批次"整体中止。
static ABORT: AtomicBool = AtomicBool::new(false);

pub fn abort() {
    ABORT.store(true, Ordering::SeqCst);
}

pub fn reset_abort() {
    ABORT.store(false, Ordering::SeqCst);
}

pub fn aborted() -> bool {
    ABORT.load(Ordering::Relaxed)
}

#[derive(Debug, Clone)]
pub struct Downloaded {
    pub path: String,
    pub sha1: String,
    pub size: u64,
}

#[derive(Clone)]
struct Task {
    path: String,
    urls: Vec<String>,
    sha1: Option<String>,
    size: u64,
}

enum Msg {
    Progress {
        index: usize,
        delta: u64,
        file: String,
    },
    Done {
        index: usize,
        result: Result<Downloaded, String>,
    },
}

static ACTIVE_CONNECTIONS: Mutex<usize> = Mutex::new(0);
static CONNECTION_FREE: Condvar = Condvar::new();

struct ConnectionSlot;

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        let mut active = match ACTIVE_CONNECTIONS.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *active = active.saturating_sub(1);
        CONNECTION_FREE.notify_one();
    }
}

fn acquire_connection(cancel: Option<&Cancel>) -> Result<ConnectionSlot, String> {
    let mut active = match ACTIVE_CONNECTIONS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    loop {
        if cancel.map(|flag| flag.load(Ordering::Relaxed)).unwrap_or(false) {
            return Err("canceled".into());
        }
        if *active < MAX_CONNECTIONS {
            *active += 1;
            return Ok(ConnectionSlot);
        }
        active = match CONNECTION_FREE.wait_timeout(active, Duration::from_millis(200)) {
            Ok((guard, _)) => guard,
            Err(poisoned) => poisoned.into_inner().0,
        };
    }
}

fn is_canceled(cancel: Option<&Cancel>) -> bool {
    aborted()
        || cancel
        .map(|flag| flag.load(Ordering::Relaxed))
        .unwrap_or(false)
}

pub fn workers(configured: u8) -> usize {
    // 文件级并发：配置 16 → 24 个 worker。小文件主要受 CDN 延迟限制，
    // 多几个文件同时在飞比给单个文件切更多段更有效。
    ((configured as usize) * 3 / 2).clamp(8, 24)
}

fn client() -> Result<reqwest::blocking::Client, String> {
    crate::netproxy::apply(reqwest::blocking::Client::builder())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .http1_only()
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/124.0 Safari/537.36 NextStationLauncher",
        )
        .build()
        .map_err(|e| crate::log::err("downloadClient", e))
}

fn probe_client() -> Result<reqwest::blocking::Client, String> {
    crate::netproxy::apply(reqwest::blocking::Client::builder())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .http1_only()
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
             (KHTML, like Gecko) Chrome/124.0 Safari/537.36 NextStationLauncher",
        )
        .build()
        .map_err(|e| crate::log::err("downloadClient", e))
}

/// 批量下载清单条目：文件级并发，文件内部再按段并发。
pub fn fetch_entries(
    cache: &core_cache::Cache,
    dest: &Path,
    entries: &[ManifestEntry],
    concurrency: u8,
    cancel: Option<Cancel>,
    mut on_progress: impl FnMut(usize, usize, u64, u64, Option<String>),
) -> Result<Vec<Downloaded>, String> {
    let tasks: Vec<Task> = entries
        .iter()
        .filter(|entry| entry.env != Env::Server && !entry.downloads.is_empty())
        .map(|entry| Task {
            path: entry.path.clone(),
            urls: entry.downloads.clone(),
            sha1: entry.sha1.clone(),
            size: entry.size.unwrap_or(0),
        })
        .collect();
    let total = tasks.len();
    let total_bytes: u64 = tasks.iter().map(|task| task.size).sum();
    if total == 0 {
        return Ok(Vec::new());
    }
    crate::log::info(
        "下载",
        &format!("批量下载 {total} 个文件 / {total_bytes} 字节"),
        None,
    );

    let client = client()?;
    let tasks = Arc::new(tasks);
    let next = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<Msg>();

    let mut results: Vec<Option<Downloaded>> = vec![None; total];
    let mut first_error: Option<String> = None;
    let mut done = 0usize;
    let mut per_file = vec![0u64; total];
    let mut bytes_done = 0u64;
    let mut current: Option<String> = None;
    let mut current_index: Option<usize> = None;
    let mut stalls = 0usize;
    let mut last_emit = std::time::Instant::now();

    std::thread::scope(|scope| {
        for _ in 0..workers(concurrency) {
            let client = client.clone();
            let tasks = Arc::clone(&tasks);
            let next = Arc::clone(&next);
            let stop = Arc::clone(&stop);
            let cancel = cancel.clone();
            let tx = tx.clone();
            scope.spawn(move || loop {
                if stop.load(Ordering::Relaxed) || is_canceled(cancel.as_ref()) {
                    break;
                }
                let index = next.fetch_add(1, Ordering::SeqCst);
                if index >= tasks.len() {
                    break;
                }
                let task = &tasks[index];
                let tx_progress = tx.clone();
                let file = task.path.clone();
                let outcome = download_task(&client, cache, task, cancel.as_ref(), &|delta| {
                    let _ = tx_progress.send(Msg::Progress {
                        index,
                        delta,
                        file: file.clone(),
                    });
                })
                .and_then(|(sha1, size, _)| {
                    let target = dest.join(task.path.replace('/', std::path::MAIN_SEPARATOR_STR));
                    cache
                        .link_into(&sha1, &target)
                        .map_err(|e| e.to_string())
                        .map(|_| Downloaded {
                            path: task.path.clone(),
                            sha1,
                            size,
                        })
                });
                if outcome.is_err() {
                    stop.store(true, Ordering::SeqCst);
                }
                let _ = tx.send(Msg::Done {
                    index,
                    result: outcome,
                });
            });
        }
        drop(tx);

        // 带超时的 recv：正常时每 100ms 就有进度消息；5 秒一条都没有，
        // 就说明卡住了 —— 这时必须留日志，否则界面上什么都看不到。
        loop {
            match rx.recv_timeout(Duration::from_secs(5)) {
                Ok(Msg::Progress { index, delta, file }) => {
                    stalls = 0;
                    if index < per_file.len() {
                        per_file[index] = per_file[index].saturating_add(delta);
                        bytes_done = bytes_done.saturating_add(delta);
                    }
                    current_index = Some(index);
                    current = Some(file);
                    if last_emit.elapsed().as_millis() >= 100 {
                        last_emit = std::time::Instant::now();
                        on_progress(done, total, bytes_done, total_bytes, current.clone());
                    }
                }
                Ok(Msg::Done { index, result }) => match result {
                    Ok(downloaded) => {
                        stalls = 0;
                        if per_file[index] < downloaded.size {
                            bytes_done = bytes_done
                                .saturating_add(downloaded.size - per_file[index]);
                            per_file[index] = downloaded.size;
                        }
                        results[index] = Some(downloaded);
                        done += 1;
                        current = None;
                        current_index = None;
                        on_progress(done, total, bytes_done, total_bytes, current.clone());
                    }
                    Err(err) => {
                        if first_error.is_none() {
                            first_error = Some(err);
                        }
                    }
                },
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    stalls += 1;
                    let (file, file_bytes, file_size) = match current_index {
                        Some(index) if index < per_file.len() => (
                            current.clone().unwrap_or_else(|| "-".into()),
                            per_file[index],
                            tasks[index].size,
                        ),
                        _ => (current.clone().unwrap_or_else(|| "-".into()), 0, 0),
                    };
                    let line = format!(
                        "心跳 · 已完成 {done}/{total} · 当前 {file} · {file_bytes}/{file_size} 字节 · 已收 {bytes_done}/{total_bytes} · 已静默 {}s",
                        (stalls as u64) * 5
                    );
                    if stalls >= 2 {
                        crate::log::warn("下载", &line, None);
                    } else {
                        crate::log::info("下载", &line, None);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });

    if let Some(err) = first_error {
        return Err(err);
    }
    if is_canceled(cancel.as_ref()) {
        return Err("canceled".into());
    }
    Ok(results.into_iter().flatten().collect())
}

/// 单个文件：探测 Range → 分段 / 单流。
pub fn fetch_to_cache(
    cache: &core_cache::Cache,
    urls: &[String],
    expected_sha1: Option<&str>,
) -> Result<(String, u64, PathBuf), String> {
    fetch_to_cache_with(cache, urls, expected_sha1, &mut |_| {})
}

pub fn fetch_to_cache_with(
    cache: &core_cache::Cache,
    urls: &[String],
    expected_sha1: Option<&str>,
    on_bytes: &(dyn Fn(u64) + Send + Sync),
) -> Result<(String, u64, PathBuf), String> {
    let client = client()?;
    let task = Task {
        path: String::new(),
        urls: urls.to_vec(),
        sha1: expected_sha1.map(str::to_string),
        size: 0,
    };
    let total = std::sync::atomic::AtomicU64::new(0);
    download_task(&client, cache, &task, None, &|delta| {
        let value = total.fetch_add(delta, Ordering::Relaxed) + delta;
        on_bytes(value);
    })
}

fn download_task(
    client: &reqwest::blocking::Client,
    cache: &core_cache::Cache,
    task: &Task,
    cancel: Option<&Cancel>,
    on_bytes: &(dyn Fn(u64) + Send + Sync),
) -> Result<(String, u64, PathBuf), String> {
    // 已知是小文件就不探测，省一次请求。
    let (size, ranged) = if task.size > 0 && task.size < SEGMENT_THRESHOLD {
        (task.size, false)
    } else {
        probe(task)?
    };
    if size >= SEGMENT_THRESHOLD && ranged {
        segmented(client, cache, task, size, cancel, on_bytes)
    } else {
        single_stream(client, cache, task, cancel, on_bytes)
    }
}

/// 用 `Range: bytes=0-0` 探测总大小与是否支持分段。
fn probe(task: &Task) -> Result<(u64, bool), String> {
    let client = probe_client()?;
    let mut last = String::from("probe failed");
    for url in &task.urls {
        // 探测最长 30s，卡住时要能看出是哪个地址在等。
        crate::log::info("下载", &format!("探测开始 {url}"), None);
        match client
            .get(url)
            .header(reqwest::header::RANGE, "bytes=0-0")
            .header(reqwest::header::ACCEPT_ENCODING, "identity")
            .send()
        {
            Ok(response) => {
                if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
                    if let Some((_, total)) = parse_content_range(response.headers()) {
                        crate::log::info(
                            "下载",
                            &format!("探测 {url} → 206，总大小 {total}，支持分段"),
                            None,
                        );
                        return Ok((total, true));
                    }
                } else if response.status().is_success() {
                    let total = response.content_length().unwrap_or(task.size);
                    if total > 0 {
                        crate::log::info(
                            "下载",
                            &format!("探测 {url} → {}，总大小 {total}，单流", response.status()),
                            None,
                        );
                        return Ok((total, false));
                    }
                } else {
                    last = format!("HTTP {} · {url}", response.status());
                    crate::log::warn("下载", &format!("探测失败 {last}"), None);
                }
            }
            Err(err) => {
                last = format!("probe {err} · {url}");
                crate::log::warn("下载", &format!("探测失败 {last}"), None);
            }
        }
    }
    if task.size > 0 {
        return Ok((task.size, false));
    }
    Err(last)
}

fn parse_content_range(headers: &reqwest::header::HeaderMap) -> Option<(u64, u64)> {
    let value = headers.get(reqwest::header::CONTENT_RANGE)?.to_str().ok()?;
    let rest = value.strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, _end) = range.split_once('-')?;
    Some((start.parse().ok()?, total.parse().ok()?))
}

fn segmented(
    client: &reqwest::blocking::Client,
    cache: &core_cache::Cache,
    task: &Task,
    size: u64,
    cancel: Option<&Cancel>,
    on_bytes: &(dyn Fn(u64) + Send + Sync),
) -> Result<(String, u64, PathBuf), String> {
    let cap = if size >= LARGE_FILE_BYTES {
        MAX_SEGMENTS_LARGE
    } else {
        MAX_SEGMENTS
    };
    let count = size.div_ceil(MIN_SEGMENT_BYTES).clamp(1, cap as u64) as usize;
    let chunk = size.div_ceil(count as u64);
    crate::log::info(
        "下载",
        &format!(
            "分段 {} · {} 字节 · {} 段 · 每段 {} 字节",
            task.path, size, count, chunk
        ),
        None,
    );
    let temp = cache.create_temp().map_err(|e| e.to_string())?;
    {
        let file = OpenOptions::new()
            .write(true)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        file.set_len(size).map_err(|e| e.to_string())?;
    }

    let failure: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for index in 0..count {
            let start = index as u64 * chunk;
            let end = ((index as u64 + 1) * chunk).min(size) - 1;
            let temp = temp.clone();
            let failure = &failure;
            scope.spawn(move || {
                let result = download_segment(client, task, start, end, &temp, cancel, on_bytes);
                if let Err(err) = result {
                    let mut guard = match failure.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    if guard.is_none() {
                        *guard = Some(err);
                    }
                }
            });
        }
    });

    if let Some(err) = failure.into_inner().unwrap_or(None) {
        let _ = std::fs::remove_file(&temp);
        return Err(err);
    }
    if is_canceled(cancel) {
        let _ = std::fs::remove_file(&temp);
        return Err("canceled".into());
    }

    crate::metrics::add_disk_read(size);
    let sha1 = core_hash::sha1_file(&temp).map_err(|e| e.to_string())?;
    if let Some(expected) = &task.sha1 {
        if !sha1.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("hash mismatch · {}", task.path));
        }
    }
    let path = cache
        .commit_temp(&temp, &sha1)
        .map_err(|e| e.to_string())?;
    Ok((sha1, size, path))
}

fn download_segment(
    client: &reqwest::blocking::Client,
    task: &Task,
    start: u64,
    end: u64,
    temp: &Path,
    cancel: Option<&Cancel>,
    on_bytes: &(dyn Fn(u64) + Send + Sync),
) -> Result<(), String> {
    let _slot = acquire_connection(cancel)?;
    let expected = end - start + 1;
    let mut last = String::from("segment failed");
    crate::log::debug(
        "下载",
        &format!("段 {start}-{end} 开始 · {}", task.path),
        None,
    );

    for url in &task.urls {
        for _attempt in 0..2 {
            if is_canceled(cancel) {
                return Err("canceled".into());
            }
            let response = match client
                .get(url)
                .header(
                    reqwest::header::RANGE,
                    format!("bytes={start}-{end}"),
                )
                .header(reqwest::header::ACCEPT_ENCODING, "identity")
                .send()
            {
                Ok(response) => response,
                Err(err) => {
                    last = format!("segment connect {err} · {url}");
                    continue;
                }
            };
            if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                last = format!("segment HTTP {} · {url}", response.status());
                crate::log::warn("下载", &last, None);
                continue;
            }
            if parse_content_range(response.headers()).map(|(value, _)| value) != Some(start) {
                last = format!("segment content-range mismatch · {url}");
                crate::log::warn("下载", &last, None);
                continue;
            }
            let mut file = match OpenOptions::new().write(true).open(temp) {
                Ok(file) => file,
                Err(err) => return Err(format!("segment open temp {err}")),
            };
            if let Err(err) = file.seek(SeekFrom::Start(start)) {
                return Err(format!("segment seek {err}"));
            }
            let mut reader = response;
            let mut buf = [0u8; 64 * 1024];
            let mut written = 0u64;
            let mut last_log = std::time::Instant::now();
            loop {
                if is_canceled(cancel) {
                    return Err("canceled".into());
                }
                let read = match reader.read(&mut buf) {
                    Ok(read) => read,
                    Err(err) => {
                        crate::log::debug(
                            "下载",
                            &format!("segment read {err} · {url}"),
                            None,
                        );
                        break;
                    }
                };
                if read == 0 {
                    break;
                }
                if let Err(err) = file.write_all(&buf[..read]) {
                    return Err(format!("segment write {err}"));
                }
                written += read as u64;
                crate::metrics::add_net_bytes(read as u64);
                crate::metrics::add_disk_write(read as u64);
                on_bytes(read as u64);
                if last_log.elapsed().as_secs() >= 5 {
                    last_log = std::time::Instant::now();
                    crate::log::info(
                        "下载",
                        &format!(
                            "段 {start}-{end} · {written}/{expected} 字节 · {url}"
                        ),
                        None,
                    );
                }
            }
            if written == expected {
                crate::log::debug(
                    "下载",
                    &format!("段 {start}-{end} 完成 · {}", task.path),
                    None,
                );
                return Ok(());
            }
            last = format!("segment short {written}/{expected} · {url}");
            crate::log::warn("下载", &last, None);
        }
    }

    Err(crate::log::err(
        "downloadSegment",
        format!("{} · {last}", task.path),
    ))
}

fn single_stream(
    client: &reqwest::blocking::Client,
    cache: &core_cache::Cache,
    task: &Task,
    cancel: Option<&Cancel>,
    on_bytes: &(dyn Fn(u64) + Send + Sync),
) -> Result<(String, u64, PathBuf), String> {
    let mut last = String::from("download failed");
    for url in &task.urls {
        for _attempt in 0..2 {
            if is_canceled(cancel) {
                return Err("canceled".into());
            }
            let _slot = acquire_connection(cancel)?;
            crate::log::info(
                "下载",
                &format!("单流开始 {} · {url}", task.path),
                None,
            );
            let response = match client
                .get(url)
                .header(reqwest::header::ACCEPT_ENCODING, "identity")
                .send()
            {
                Ok(response) => response,
                Err(err) => {
                    last = format!("connect {err} · {url}");
                    crate::log::warn("下载", &last, None);
                    continue;
                }
            };
            if !response.status().is_success() {
                last = format!("HTTP {} · {url}", response.status());
                crate::log::warn("下载", &last, None);
                continue;
            }
            let mut reader = response;
            let started = std::time::Instant::now();
            let mut written = 0u64;
            let mut last_beat = started;
            let outcome = cache.put_reader_with(&mut reader, &mut |read| {
                crate::metrics::add_net_bytes(read);
                crate::metrics::add_disk_write(read);
                on_bytes(read);
                written += read as u64;
                if last_beat.elapsed().as_secs() >= 5 {
                    last_beat = std::time::Instant::now();
                    crate::log::info(
                        "下载",
                        &format!(
                            "单流心跳 {} · {written} 字节 · {:.0}s",
                            task.path,
                            started.elapsed().as_secs_f64()
                        ),
                        None,
                    );
                }
            });
            let (sha1, size, path) = match outcome {
                Ok(value) => value,
                Err(err) => {
                    last = format!("write {err} · {url}");
                    crate::log::warn("下载", &last, None);
                    continue;
                }
            };
            if let Some(expected) = &task.sha1 {
                if !sha1.eq_ignore_ascii_case(expected) {
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("hash mismatch · {}", task.path));
                }
            }
            crate::log::info(
                "下载",
                &format!("单流完成 {} · {size} 字节", task.path),
                None,
            );
            return Ok((sha1, size, path));
        }
    }
    Err(crate::log::err(
        "downloadFailed",
        format!("{} · {last}", task.path),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("download-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 同时支持 Range 与整文件的极小 HTTP 服务。
    fn spawn_http(body: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 4096];
                let read = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..read]).to_string();
                if !request.starts_with("GET ") {
                    continue;
                }
                let range = request
                    .lines()
                    .find(|line| line.to_ascii_lowercase().starts_with("range:"))
                    .and_then(|line| line.split_once('='))
                    .and_then(|(_, value)| {
                        let (start, end) = value.trim().split_once('-')?;
                        let start = start.parse::<usize>().ok()?;
                        let end = if end.trim().is_empty() {
                            body.len() - 1
                        } else {
                            end.trim().parse::<usize>().ok()?
                        };
                        Some((start, end.min(body.len() - 1)))
                    });
                match range {
                    Some((start, end)) => {
                        let slice = &body[start..=end];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                            slice.len(),
                            start,
                            end,
                            body.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(slice);
                    }
                    None => {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(header.as_bytes());
                        let _ = stream.write_all(&body);
                    }
                }
            }
        });
        (format!("http://{addr}/file"), handle)
    }

    #[test]
    fn tries_next_url_when_first_fails() {
        let root = temp_root("fallback");
        let cache = core_cache::Cache::new(&root);
        let body = b"fallback body".to_vec();
        let sha1 = core_hash::sha1_bytes(&body);
        let (good, server) = spawn_http(body.clone());
        let bad = "http://127.0.0.1:1/nope".to_string();

        let (got, size, path) =
            fetch_to_cache(&cache, &[bad, good], Some(&sha1)).expect("should fall back");
        assert_eq!(got, sha1);
        assert_eq!(size, body.len() as u64);
        assert_eq!(std::fs::read(path).unwrap(), body);

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn segmented_download_matches_body() {
        let root = temp_root("segments");
        let cache = core_cache::Cache::new(&root);
        let body: Vec<u8> = (0..3 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
        let sha1 = core_hash::sha1_bytes(&body);
        let (url, server) = spawn_http(body.clone());

        let (got, size, path) =
            fetch_to_cache(&cache, &[url], Some(&sha1)).expect("segmented download");
        assert_eq!(got, sha1);
        assert_eq!(size, body.len() as u64);
        assert_eq!(std::fs::read(path).unwrap(), body);

        std::fs::remove_dir_all(root).ok();
    }

    /// 上报的累计字节只能单调涨到文件大小，绝不能超过。
    /// 0.1.70 的 "已下载 1223.9 GB / 总 196.3 MB" 就是这里多累加了一次。
    #[test]
    fn reported_bytes_never_exceed_file_size() {
        let root = temp_root("progress-cap");
        let cache = core_cache::Cache::new(&root);
        let body: Vec<u8> = (0..3 * 1024 * 1024).map(|i| (i % 97) as u8).collect();
        let (url, _server) = spawn_http(body.clone());
        let peak = std::sync::atomic::AtomicU64::new(0);
        let last = std::sync::atomic::AtomicU64::new(0);

        let (_sha, size, _path) = fetch_to_cache_with(&cache, &[url], None, &|bytes| {
            peak.fetch_max(bytes, Ordering::Relaxed);
            last.store(bytes, Ordering::Relaxed);
        })
        .expect("download");

        assert_eq!(size, body.len() as u64);
        assert!(
            peak.load(Ordering::Relaxed) <= size,
            "peak {} > size {}",
            peak.load(Ordering::Relaxed),
            size
        );
        assert_eq!(
            last.load(Ordering::Relaxed),
            size,
            "最后一次上报应当等于文件大小"
        );

        std::fs::remove_dir_all(root).ok();
    }
}
