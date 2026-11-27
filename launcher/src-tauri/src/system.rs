//! 本机硬件信息（目前只用到物理内存）。

use serde::Serialize;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInfo {
    /// 物理内存总量（MB）
    pub total_mb: u64,
    /// 自动分配会给出的值（MB）
    pub auto_mb: u64,
}

pub fn memory_info() -> MemoryInfo {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let total_mb = if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
        status.ullTotalPhys / (1024 * 1024)
    } else {
        0
    };
    MemoryInfo {
        total_mb,
        auto_mb: auto_memory_mb(total_mb),
    }
}

/// 自动分配规则：物理内存的一半，下限 2 GB，上限 8 GB，向下取 512 MB 的整数倍。
/// 比 PCL 的“若干档位”更好解释，也留得下系统余量。
pub fn auto_memory_mb(total_mb: u64) -> u64 {
    if total_mb == 0 {
        return 4096;
    }
    let half = total_mb / 2;
    let clamped = half.clamp(2048, 8192);
    (clamped / 512) * 512
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_memory_follows_half_with_floor_and_cap() {
        assert_eq!(auto_memory_mb(0), 4096);
        assert_eq!(auto_memory_mb(2048), 2048);
        assert_eq!(auto_memory_mb(8192), 4096);
        assert_eq!(auto_memory_mb(16384), 8192);
        assert_eq!(auto_memory_mb(32768), 8192);
        assert_eq!(auto_memory_mb(10240), 5120);
    }
}
