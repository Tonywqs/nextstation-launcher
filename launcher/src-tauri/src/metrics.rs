//! 任务速度采样：只统计任务自己产生的网络与磁盘 I/O。
//!
//! 不用 `GetProcessIoCounters`：那会把 WebView、日志、扫描都算进来，
//! 没有任务时也会一直跳。

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use serde::Serialize;

static NET_BYTES: AtomicU64 = AtomicU64::new(0);
static DISK_READ: AtomicU64 = AtomicU64::new(0);
static DISK_WRITE: AtomicU64 = AtomicU64::new(0);
static SAMPLER: Mutex<Option<Sample>> = Mutex::new(None);

struct Sample {
    at: Instant,
    net: u64,
    read: u64,
    write: u64,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub net_bps: u64,
    pub disk_read_bps: u64,
    pub disk_write_bps: u64,
}

pub fn add_net_bytes(count: u64) {
    NET_BYTES.fetch_add(count, Ordering::Relaxed);
}

pub fn add_disk_read(count: u64) {
    DISK_READ.fetch_add(count, Ordering::Relaxed);
}

pub fn add_disk_write(count: u64) {
    DISK_WRITE.fetch_add(count, Ordering::Relaxed);
}

/// 第一次调用只建立基线，返回全 0；之后由前端每秒调用。
pub fn sample() -> Metrics {
    let net = NET_BYTES.load(Ordering::Relaxed);
    let read = DISK_READ.load(Ordering::Relaxed);
    let write = DISK_WRITE.load(Ordering::Relaxed);
    let now = Instant::now();

    let mut guard = match SAMPLER.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let metrics = match guard.as_ref() {
        None => Metrics::default(),
        Some(prev) => {
            let secs = now.duration_since(prev.at).as_secs_f64().max(0.001);
            Metrics {
                net_bps: ((net.saturating_sub(prev.net)) as f64 / secs) as u64,
                disk_read_bps: ((read.saturating_sub(prev.read)) as f64 / secs) as u64,
                disk_write_bps: ((write.saturating_sub(prev.write)) as f64 / secs) as u64,
            }
        }
    };
    *guard = Some(Sample {
        at: now,
        net,
        read,
        write,
    });
    metrics
}

