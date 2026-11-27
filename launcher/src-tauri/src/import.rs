//! 本地导入：`.mrpack` / CurseForge zip → 实例目录 + 账本。
//!
//! 顺序固定：解析 → 解 overrides 到临时目录 → 写账本 → 一次性改名。
//! 任何一步失败都删临时目录，`versions/` 里不留半成品（AGENTS P5）。

use std::path::Path;
use std::sync::{mpsc, Condvar, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use core_pack::{
    ledger, BlobRef, Env, LedgerEntry, OnDiskRef, OnDiskState, PackError, PackManifest, Provider,
    Role,
};
use serde::Serialize;

use crate::log;

const MAX_CONCURRENT_IMPORTS: usize = 2;
static ACTIVE_IMPORTS: Mutex<usize> = Mutex::new(0);
static IMPORT_GATE: Condvar = Condvar::new();

/// 允许多个任务同时下载 / 安装，但最多 2 个，避免连接与磁盘被打满。
fn acquire_import_slot() -> ImportSlot {
    let mut active = match ACTIVE_IMPORTS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    while *active >= MAX_CONCURRENT_IMPORTS {
        active = match IMPORT_GATE.wait(active) {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
    }
    *active += 1;
    ImportSlot
}

struct ImportSlot;

impl Drop for ImportSlot {
    fn drop(&mut self) {
        let mut active = match ACTIVE_IMPORTS.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *active = active.saturating_sub(1);
        IMPORT_GATE.notify_one();
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportError {
    /// 前端按码查文案，不直接展示 detail（AGENTS T1）。
    pub code: String,
    pub detail: String,
}

impl ImportError {
    pub fn new(code: &str, detail: impl std::fmt::Display) -> Self {
        Self {
            code: code.to_string(),
            detail: detail.to_string(),
        }
    }

    fn logged(self, op: &str) -> Self {
        log::error(
            "导入",
            &format!("{op} 失败 · {} · {}", self.code, self.detail),
            Some(op),
        );
        self
    }
}

impl From<PackError> for ImportError {
    fn from(value: PackError) -> Self {
        Self::new(value.code(), value.detail())
    }
}

impl From<std::io::Error> for ImportError {
    fn from(value: std::io::Error) -> Self {
        Self::new("io", value)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub kind: String,
    pub name: String,
    pub version_name: String,
    pub minecraft: String,
    pub loader: String,
    pub loader_version: String,
    /// 包里声明的文件数（`.mrpack` 才有）。
    pub files: usize,
    /// 需要联网解析的模组数（CurseForge 清单）。
    pub pending: usize,
    pub overrides: Vec<String>,
    pub size_bytes: u64,
    /// 警告码，前端查 `import.warn.<code>`。
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub instance_id: String,
    pub path: String,
    pub name: String,
    pub minecraft: String,
    pub loader: String,
    pub loader_version: String,
    pub entries: usize,
    pub pending: usize,
    pub override_files: usize,
    pub bytes: u64,
    pub elapsed_ms: u128,
}

fn provider_label(provider: Provider) -> &'static str {
    match provider {
        Provider::Curseforge => "curseforge",
        Provider::Modrinth => "modrinth",
        Provider::Local => "local",
        Provider::Url => "url",
    }
}

fn warnings_for(manifest: &PackManifest) -> Vec<String> {
    let mut out = Vec::new();
    if manifest.pack.provider == Provider::Curseforge && !manifest.pending.is_empty() {
        out.push("curseforgeNeedsNetwork".to_string());
    }
    if manifest.entries.iter().any(|e| e.sha1.is_none()) {
        out.push("missingHashes".to_string());
    }
    out
}

fn preview_from(manifest: &PackManifest, size_bytes: u64) -> ImportPreview {
    ImportPreview {
        kind: provider_label(manifest.pack.provider).to_string(),
        name: manifest.pack.name.clone(),
        version_name: manifest.pack.version_name.clone(),
        minecraft: manifest.pack.minecraft.clone(),
        loader: manifest.pack.loader.kind.display().to_string(),
        loader_version: manifest.pack.loader.version.clone(),
        files: manifest.entries.len(),
        pending: manifest.pending.len(),
        overrides: manifest.overrides.clone(),
        size_bytes,
        warnings: warnings_for(manifest),
    }
}

pub fn preview(path: &str) -> Result<ImportPreview, ImportError> {
    let p = Path::new(path);
    let meta = std::fs::metadata(p).map_err(|e| ImportError::from(e).logged("preview"))?;
    if !meta.is_file() {
        return Err(ImportError::new("not_a_file", path).logged("preview"));
    }
    let manifest = core_pack::parse_file(p).map_err(|e| ImportError::from(e).logged("preview"))?;
    log::info(
        "导入",
        &format!(
            "preview · {} · {} {} · files {} · pending {}",
            manifest.pack.name,
            manifest.pack.loader.kind.display(),
            manifest.pack.minecraft,
            manifest.entries.len(),
            manifest.pending.len()
        ),
        Some("preview"),
    );
    Ok(preview_from(&manifest, meta.len()))
}

pub const IMPORT_STEPS: &[&str] = &[
    "read", "extract", "base", "loader", "verify", "ledger", "register",
];
/// 网络安装：多一步"解析清单"（CF 包要把 project/file 换成下载地址），
/// 以及"下载"（整合包本体已单独下载，这一步是模组文件）。
/// 顺序与执行一致：**先下整合包，再解析清单**（没有 zip 就没有清单）。
/// 加载器按类型拆成子步骤，用户能看到卡在哪一段。
pub fn network_steps(kind: &core_pack::LoaderKind) -> Vec<String> {
    // 动态步骤：没有加载器的包（原版）根本没有"下载模组"和"下载/安装加载器"。
    let mut steps: Vec<String> = vec!["read".into(), "resolve".into()];
    if !matches!(kind, core_pack::LoaderKind::Vanilla) {
        steps.push("download".into());
    }
    steps.push("extract".into());
    steps.extend(
        ["baseJson", "baseJar", "baseLibs", "baseAssets"]
            .iter()
            .map(|s| s.to_string()),
    );
    if let Some((download, install)) = loader_step_keys(kind) {
        steps.push(download.to_string());
        steps.push(install.to_string());
    }
    steps.extend(["verify", "ledger", "register"].map(str::to_string));
    steps
}

/// 加载器两步的 i18n 键。前端直接 `t("tasks.step." + key)`，名称按加载器区分。
pub fn loader_step_keys(
    kind: &core_pack::LoaderKind,
) -> Option<(&'static str, &'static str)> {
    match kind {
        core_pack::LoaderKind::Vanilla => None,
        core_pack::LoaderKind::NeoForge => {
            Some(("loaderDownloadNeoForge", "loaderRunNeoForge"))
        }
        core_pack::LoaderKind::Forge => Some(("loaderDownloadForge", "loaderRunForge")),
        core_pack::LoaderKind::Fabric => Some(("loaderDownloadFabric", "loaderRunFabric")),
        core_pack::LoaderKind::Quilt => Some(("loaderDownloadQuilt", "loaderRunQuilt")),
    }
}

/// 单步运行态。`steps[]` 从"只有名字"升级成"自带状态"，
/// 一个步骤跑到哪、卡在哪，前端不用再靠 `done` 下标回推。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepInfo {
    /// 与 `tasks.step.<key>` 对应。
    pub key: String,
    /// pending | running | done | failed | skipped
    pub state: String,
    /// 0-100，由后端算好，前端不再二次换算。
    pub percent: u8,
    /// 总进度的相对权重：下载 1.8 GB 和写一行账本不该同权。
    pub weight: u16,
    /// 当前文件名 / 子阶段说明。
    pub detail: Option<String>,
}

/// 步骤权重（`PCL` 的 `ProgressWeight` 同款思路）：按实测耗时量级给，不按步骤数平分。
fn step_weight(key: &str) -> u16 {
    match key {
        "read" => 3,
        "resolve" => 3,
        "download" => 20,
        "extract" => 3,
        "base" => 20,
        "baseJson" => 1,
        "baseJar" => 5,
        "baseLibs" => 8,
        "baseAssets" => 25,
        "loader" => 8,
        "loaderDownloadNeoForge" | "loaderDownloadForge" | "loaderDownloadFabric"
        | "loaderDownloadQuilt" => 4,
        "loaderRunNeoForge" | "loaderRunForge" | "loaderRunFabric" | "loaderRunQuilt" => 8,
        "verify" => 5,
        "ledger" => 2,
        "register" => 1,
        _ => 2,
    }
}

/// 由步骤表 + 当前游标推一份步骤快照。
/// 给 `lib.rs` 里手工发事件的地方复用，避免"位置语义"写两遍。
pub fn step_snapshot(
    steps: &[String],
    done: usize,
    current_percent: Option<u8>,
    detail: Option<String>,
) -> Vec<StepInfo> {
    steps
        .iter()
        .enumerate()
        .map(|(index, key)| StepInfo {
            key: key.clone(),
            state: if index < done {
                "done".into()
            } else if index == done {
                "running".into()
            } else {
                "pending".into()
            },
            percent: if index < done {
                100
            } else if index == done {
                current_percent.unwrap_or(0)
            } else {
                0
            },
            weight: step_weight(key),
            detail: if index == done {
                detail.clone()
            } else {
                None
            },
        })
        .collect()
}

/// 并行车道的进度消息。车道只发消息，界面更新统一在主线程做（`Progress` 不跨线程）。
enum LaneMsg {
    Step(String),
    /// 某一步真正结束；前端据此把 100% 和 done 同时点亮。
    Done(String),
    Stage {
        step: String,
        done: usize,
        total: usize,
        current: Option<String>,
    },
    Files {
        done: usize,
        total: usize,
        bytes_done: u64,
        bytes_total: u64,
        current: Option<String>,
    },
    /// 车道累计字节；任务级网速靠它汇总，不能只看模组那一条。
    Bytes {
        lane: &'static str,
        done: u64,
        total: u64,
    },
    /// 车道当前步骤失败；主线程据此把红叉落在正确的那一步上。
    Fail(String),
}

/// 给 `crate::game` 的下载函数用的 `Reporter`：只投递消息，不碰界面。
struct LaneReporter<'a> {
    tx: &'a mpsc::Sender<LaneMsg>,
    lane: &'static str,
    step: String,
}

impl<'a> LaneReporter<'a> {
    fn new(tx: &'a mpsc::Sender<LaneMsg>, lane: &'static str) -> Self {
        Self {
            tx,
            lane,
            step: String::new(),
        }
    }

    /// 车道正常结束：最后一步也要闭环，否则会永远停在 100% 转圈。
    fn finish(&mut self) {
        if self.step.is_empty() {
            return;
        }
        let step = std::mem::take(&mut self.step);
        let _ = self.tx.send(LaneMsg::Done(step));
    }

    fn fail(&self) {
        let _ = self.tx.send(LaneMsg::Fail(self.step.clone()));
    }

    /// 点亮新步骤；同一条车道换步时先把上一步闭环。
    fn begin(&mut self, step: &str) {
        if !self.step.is_empty() && self.step != step {
            let prev = std::mem::take(&mut self.step);
            let _ = self.tx.send(LaneMsg::Done(prev));
        }
        self.step = step.to_string();
        let _ = self.tx.send(LaneMsg::Step(step.to_string()));
    }
}

impl crate::game::Reporter for LaneReporter<'_> {
    fn step(&mut self, step: &str) {
        self.begin(step);
    }

    fn stage(&mut self, done: usize, total: usize, current: Option<String>) {
        let _ = self.tx.send(LaneMsg::Stage {
            step: self.step.clone(),
            done,
            total,
            current,
        });
    }

    fn bytes(&mut self, done: u64, total: u64) {
        let _ = self.tx.send(LaneMsg::Bytes {
            lane: self.lane,
            done,
            total,
        });
    }
}

/// 发给前端的任务进度。字段与 `src/tasks.ts` 的 `TaskEvent` 一一对应。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskEvent {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub step: String,
    pub steps: Vec<String>,
    /// 每步独立状态。0.1.90 起双写，旧字段保留一版做兜底。
    pub step_info: Vec<StepInfo>,
    pub done: usize,
    pub total: usize,
    /// 下载阶段：已完成 / 总文件数；其它阶段是 0。
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub disk_done: u64,
    pub current_file: Option<String>,
    /// running | done | failed
    pub state: String,
    pub error: Option<String>,
    pub error_detail: Option<String>,
}

struct Progress<'a> {
    id: Option<String>,
    emit: Option<&'a dyn Fn(TaskEvent)>,
    kind: &'static str,
    title: String,
    done: usize,
    steps: Vec<String>,
    /// 与 `steps` 同长：每步自己的状态 / 百分比 / 明细。
    /// 旧字段仍按 `done` + 计数器算，0.1.90 行为与 0.1.89 完全一致。
    states: Vec<StepInfo>,
    /// 车道报上来的失败步骤下标；并行时不能用 `done` 猜。
    failed: Option<usize>,
    /// 各车道累计字节 `(done, total)`；任务级网速与总字节都从这里汇总。
    lane_bytes: std::collections::BTreeMap<&'static str, (u64, u64)>,
    /// 最近一次上报的文件名；单游标字段之外，界面也用它显示明细。
    current_file: Option<String>,
    files_done: usize,
    files_total: usize,
}

impl Progress<'_> {
    /// 步骤表 → 一份全 pending 的初始状态。
    fn initial_states(steps: &[String]) -> Vec<StepInfo> {
        steps
            .iter()
            .map(|key| StepInfo {
                key: key.clone(),
                state: "pending".into(),
                percent: 0,
                weight: step_weight(key),
                detail: None,
            })
            .collect()
    }

    /// 把步骤表对齐到某个下标：之前的算完成，这个按下发状态，之后的待办。
    /// `index >= steps.len()` 表示整表完成。
    fn align(&mut self, index: usize, state: &str) {
        let len = self.states.len();
        for (i, item) in self.states.iter_mut().enumerate() {
            if i < index {
                item.state = "done".into();
                item.percent = 100;
            } else if i == index && i < len {
                item.state = state.to_string();
            } else {
                item.state = "pending".into();
                item.percent = 0;
                item.detail = None;
            }
        }
    }

    fn snapshot(&self) -> Vec<StepInfo> {
        self.states.clone()
    }

    /// 所有车道的字节汇总；任务级速度只认这一个数。
    fn total_bytes(&self) -> (u64, u64) {
        self.lane_bytes
            .values()
            .fold((0u64, 0u64), |(done, total), (lane_done, lane_total)| {
                (done + lane_done, total + lane_total)
            })
    }

    /// 原样发一条事件，不动步骤游标。并行车道用它，顺序推进走 `send`。
    fn emit(&self, step: &str, state: &str, error: Option<String>) {
        // 用户取消之后，任何"还在跑"的事件都不许再发；否则界面会从失败跳回进行中。
        if state == "running" && crate::download::aborted() {
            return;
        }
        let (Some(id), Some(emit)) = (self.id.as_ref(), self.emit) else {
            return;
        };
        let (bytes_done, bytes_total) = self.total_bytes();
        emit(TaskEvent {
            id: id.clone(),
            kind: self.kind.to_string(),
            title: self.title.clone(),
            step: step.to_string(),
            steps: self.steps.iter().map(|s| s.to_string()).collect(),
            step_info: self.snapshot(),
            done: self.done,
            total: self.steps.len(),
            files_done: self.files_done,
            files_total: self.files_total,
            bytes_done,
            bytes_total,
            disk_done: bytes_done,
            current_file: self.current_file.clone(),
            state: state.to_string(),
            error,
            error_detail: None,
        });
    }

    /// 顺序推进：把游标对齐到某一步再发事件。
    fn send(&mut self, step: &str, state: &str, error: Option<String>) {
        // 用户取消之后，任何"还在跑"的事件都不许再发。
        if state == "running" && crate::download::aborted() {
            return;
        }
        // 状态与游标对齐：done 表示整表完成，其余按 key 定位。
        if state == "done" {
            let len = self.states.len();
            self.align(len, "done");
        } else if let Some(index) = self.states.iter().position(|item| item.key == step) {
            self.align(index, state);
        }
        self.emit(step, state, error);
    }

    fn step(&mut self, step: &str) {
        self.send(step, "running", None);
    }

    /// 把"已完成数"对齐到某一步的下标，并广播。步骤表增减时不用再手工数数字。
    fn at(&mut self, step: &str) {
        self.done = self.steps.iter().position(|item| *item == step).unwrap_or(0);
        self.send(step, "running", None);
    }

    /// 并行车道：某一步开始。只点亮这一步，不动其它步。
    fn begin(&mut self, key: &str) {
        if let Some(index) = self.states.iter().position(|item| item.key == key) {
            self.done = self.done.max(index);
            if let Some(item) = self.states.get_mut(index) {
                if item.state == "pending" {
                    item.state = "running".into();
                }
            }
        }
        self.emit(key, "running", None);
    }

    /// 并行车道：某一步的细粒度进度（库/资源）。按 key 归属，不依赖游标。
    fn detail_for(&mut self, key: &str, done: usize, total: usize, current: Option<String>) {
        let percent = if total > 0 {
            ((done as u64 * 100 / total as u64).min(100)) as u8
        } else {
            0
        };
        if let Some(item) = self.states.iter_mut().find(|item| item.key == key) {
            if item.state == "pending" {
                item.state = "running".into();
            }
            item.percent = percent;
            item.detail = current.clone();
        }
        self.current_file = current;
        self.emit(key, "running", None);
    }

    /// 车道报失败：记下具体哪一步，收尾时把红叉落在那一步。
    fn mark_failed(&mut self, key: &str) {
        if let Some(index) = self.states.iter().position(|item| item.key == key) {
            if let Some(item) = self.states.get_mut(index) {
                item.state = "failed".into();
            }
            self.failed = Some(index);
            self.done = self.done.max(index);
        }
    }

    /// 车道宣告某一步结束：100% 与 done 一起落下。
    fn done_step(&mut self, key: &str) {
        if let Some(item) = self.states.iter_mut().find(|item| item.key == key) {
            item.state = "done".into();
            item.percent = 100;
        }
        self.emit(key, "running", None);
    }

    /// 车道消息入口。
    fn apply(&mut self, msg: LaneMsg) {
        match msg {
            LaneMsg::Step(key) => self.begin(&key),
            LaneMsg::Done(key) => self.done_step(&key),
            LaneMsg::Stage {
                step,
                done,
                total,
                current,
            } => self.detail_for(&step, done, total, current),
            LaneMsg::Files {
                done,
                total,
                bytes_done,
                bytes_total,
                current,
            } => {
                self.lane_bytes.insert("mods", (bytes_done, bytes_total));
                self.files_ex(done, total, current);
            }
            LaneMsg::Bytes { lane, done, total } => {
                self.lane_bytes.insert(lane, (done, total));
                let key = self.steps.get(self.done).cloned().unwrap_or_default();
                self.emit(&key, "running", None);
            }
            LaneMsg::Fail(key) => self.mark_failed(&key),
        }
    }

    /// 下载过程中的文件级进度，不推进步骤计数。
    fn files_ex(&mut self, done: usize, total: usize, current: Option<String>) {
        let percent = if total > 0 {
            ((done as u64 * 100 / total as u64).min(100)) as u8
        } else {
            0
        };
        self.files_done = done;
        self.files_total = total;
        self.current_file = current.clone();
        if let Some(item) = self.states.iter_mut().find(|item| item.key == "download") {
            item.state = "running".into();
            item.percent = percent;
            item.detail = current;
        }
        self.emit("download", "running", None);
    }

    fn fail(&mut self, err: &ImportError) {
        // 车道报过失败就用那一步；顺序路径没报过，落在当前这一步。
        let index = self
            .failed
            .unwrap_or_else(|| self.done.min(self.states.len().saturating_sub(1)));
        if let Some(item) = self.states.get_mut(index) {
            item.state = "failed".into();
        }
        let step = self
            .states
            .get(index)
            .map(|item| item.key.clone())
            .unwrap_or_else(|| "register".to_string());
        let (bytes_done, bytes_total) = self.total_bytes();
        let (Some(id), Some(emit)) = (self.id.as_ref(), self.emit) else {
            return;
        };
        emit(TaskEvent {
            id: id.clone(),
            kind: self.kind.to_string(),
            title: self.title.clone(),
            step,
            steps: self.steps.iter().map(|s| s.to_string()).collect(),
            step_info: self.snapshot(),
            done: self.done,
            total: self.steps.len(),
            files_done: self.files_done,
            files_total: self.files_total,
            bytes_done,
            bytes_total,
            disk_done: bytes_done,
            current_file: None,
            state: "failed".into(),
            error: Some(err.code.clone()),
            error_detail: Some(err.detail.clone()),
        });
    }
}

/// 测试与纯函数调用用；正式路径走 `run_with`（要带任务事件）。
#[cfg(test)]
pub fn run(root: &Path, path: &str, name: Option<&str>) -> Result<ImportResult, ImportError> {
    run_with(root, path, name, None, None, false)
}

/// `task_id` + `emit` 都给的时候，按四个步骤推事件；给 `None` 就是纯函数式调用（测试 / 导入）。
pub fn run_with(
    root: &Path,
    path: &str,
    name: Option<&str>,
    task_id: Option<&str>,
    emit: Option<&dyn Fn(TaskEvent)>,
    online: bool,
) -> Result<ImportResult, ImportError> {
    let fallback = name
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| "import".to_string());
    let steps: Vec<String> = IMPORT_STEPS.iter().map(|s| s.to_string()).collect();
    let mut progress = Progress {
        id: task_id.map(str::to_string),
        emit,
        kind: "import",
        title: fallback,
        done: 0,
        states: Progress::initial_states(&steps),
        failed: None,
        lane_bytes: Default::default(),
        current_file: None,
        steps,
        files_done: 0,
        files_total: 0,
    };
    progress.step("read");

    let _slot = acquire_import_slot();
    let outcome = run_inner(root, path, name, None, false, 1, &mut progress, online);

    match outcome {
        Ok(result) => {
            progress.done = progress.steps.len();
            progress.send("register", "done", None);
            Ok(result)
        }
        Err(err) => {
            progress.fail(&err);
            Err(err)
        }
    }
}

/// 网络安装：清单已在内存里（含下载地址），先把所有条目下完再落盘。
///
/// `zip_path` 是刚下载到缓存的整合包本体（用于解 overrides 与读清单）。
pub fn install_from_zip(
    root: &Path,
    zip_path: &Path,
    manifest: &PackManifest,
    name: Option<&str>,
    concurrency: u8,
    task_id: Option<&str>,
    emit: Option<&dyn Fn(TaskEvent)>,
    // 网络安装已经在外部下完 zip 并上报过 read，这一步不再重置。
    read_already: bool,
    online: bool,
) -> Result<ImportResult, ImportError> {
    let title = name
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(&manifest.pack.name)
        .to_string();
    let steps = network_steps(&manifest.pack.loader.kind);
    let mut progress = Progress {
        id: task_id.map(str::to_string),
        emit,
        kind: "install",
        title,
        done: 0,
        states: Progress::initial_states(&steps),
        failed: None,
        lane_bytes: Default::default(),
        current_file: None,
        steps,
        files_done: 0,
        files_total: 0,
    };
    if !read_already {
        progress.step("read");
    }

    let _slot = acquire_import_slot();
    let path = zip_path.to_string_lossy().to_string();
    let outcome = run_inner(
        root,
        &path,
        name,
        Some(manifest),
        true,
        concurrency,
        &mut progress,
        online,
    );

    match outcome {
        Ok(result) => {
            progress.done = progress.steps.len();
            progress.send("register", "done", None);
            Ok(result)
        }
        Err(err) => {
            progress.fail(&err);
            Err(err)
        }
    }
}

fn run_inner(
    root: &Path,
    path: &str,
    name: Option<&str>,
    preset: Option<&PackManifest>,
    download: bool,
    concurrency: u8,
    progress: &mut Progress,
    online: bool,
) -> Result<ImportResult, ImportError> {
    let started = Instant::now();
    let source = Path::new(path);
    let manifest = match preset {
        Some(manifest) => manifest.clone(),
        None => core_pack::parse_file(source).map_err(|e| ImportError::from(e).logged("import"))?,
    };
    let display_name = name
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(&manifest.pack.name)
        .to_string();
    progress.title = display_name.clone();
    progress.at(if download { "download" } else { "extract" });

    let versions = crate::instances::versions_dir(root);
    std::fs::create_dir_all(&versions)?;
    let dir_name = unique_dir_name(
        &versions,
        &core_pack::path::instance_dir_name(&display_name, &manifest.pack.version_name),
    );
    let tmp = versions.join(format!(".import-{}", nanos()));
    std::fs::create_dir_all(&tmp)?;

    let result = stage_and_commit(
        root,
        &tmp,
        &versions,
        &dir_name,
        source,
        &manifest,
        &core_cache::Cache::new(root),
        concurrency,
        download,
        online,
        progress,
    );
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    let (override_files, bytes) = result?;

    let final_dir = versions.join(&dir_name);
    log::info(
        "导入",
        &format!(
            "完成 · {} · {} 个 overrides · {} 字节 · {}ms · {}",
            display_name,
            override_files,
            bytes,
            started.elapsed().as_millis(),
            final_dir.display()
        ),
        Some("import"),
    );

    Ok(ImportResult {
        instance_id: dir_name,
        path: final_dir.to_string_lossy().to_string(),
        name: manifest.pack.name.clone(),
        minecraft: manifest.pack.minecraft.clone(),
        loader: manifest.pack.loader.kind.display().to_string(),
        loader_version: manifest.pack.loader.version.clone(),
        entries: manifest.entries.len(),
        pending: manifest.pending.len(),
        override_files,
        bytes,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

/// 在临时目录里把一切写好，最后一次改名成正式实例。
fn stage_and_commit(
    root: &Path,
    tmp: &Path,
    versions: &Path,
    dir_name: &str,
    source: &Path,
    manifest: &PackManifest,
    cache: &core_cache::Cache,
    concurrency: u8,
    download: bool,
    online: bool,
    progress: &mut Progress,
) -> Result<(usize, u64), ImportError> {
    let mc_root = root.join(".minecraft");
    let mc = manifest.pack.minecraft.trim().to_string();
    let mut downloaded: Vec<crate::download::Downloaded> = Vec::new();
    let mut base: Option<crate::game::Base> = None;
    let mut loader_json: Option<serde_json::Value> = None;

    // ── 第一段：模组下载 ∥ 原版底座 ∥ 解压（模组一下完就开工）────────────
    // 三条车道各写各的目录：实例 tmp（模组与 overrides）和 .minecraft（底座）。
    // 解压只等模组，不等 1.8 GB 的底座——它跟底座没有共享文件。
    if online && mc.is_empty() {
        return Err(ImportError::new("base", "整合包没有声明 Minecraft 版本"));
    }
    if download {
        log::info(
            "导入",
            &format!(
                "开始下载 {} 个条目（并发 {}）",
                manifest.entries.len(),
                concurrency
            ),
            Some("import"),
        );
    }
    let report = {
        let (tx, rx) = mpsc::channel::<LaneMsg>();
        let (mods_ready_tx, mods_ready_rx) = mpsc::channel::<bool>();
        // 底座 → 加载器的两条信号：清单就绪（用来选 Java）、库就绪（可写 libraries）。
        let (major_tx, major_rx) = mpsc::channel::<u32>();
        let (libs_tx, libs_rx) = mpsc::channel::<()>();
        let (mods, base_lane, loader_lane, extract_result) = std::thread::scope(|scope| {
            let mods = if download {
                let tx = tx.clone();
                let ready = mods_ready_tx.clone();
                Some(scope.spawn(
                    move || -> Result<Vec<crate::download::Downloaded>, ImportError> {
                        let mut rep = LaneReporter::new(&tx, "mods");
                        rep.begin("download");
                        let started = Instant::now();
                        let outcome = crate::download::fetch_entries(
                            cache,
                            tmp,
                            &manifest.entries,
                            concurrency,
                            None,
                            |done, total, bytes_done, bytes_total, current| {
                                let _ = tx.send(LaneMsg::Files {
                                    done,
                                    total,
                                    bytes_done,
                                    bytes_total,
                                    current,
                                });
                            },
                        );
                        match outcome {
                            Ok(files) => {
                                rep.finish();
                                let _ = ready.send(true);
                                log::info(
                                    "导入",
                                    &format!(
                                        "模组下载完成 · {} 个 · {}ms",
                                        files.len(),
                                        started.elapsed().as_millis()
                                    ),
                                    Some("download"),
                                );
                                Ok(files)
                            }
                            Err(err) => {
                                rep.fail();
                                let _ = ready.send(false);
                                Err(ImportError::new("download", err).logged("download"))
                            }
                        }
                    },
                ))
            } else {
                let _ = mods_ready_tx.send(true);
                None
            };
            drop(mods_ready_tx);

            let extract = {
                let tx = tx.clone();
                let ready = mods_ready_rx;
                scope.spawn(
                    move || -> Result<core_pack::extract::ExtractReport, ImportError> {
                        // 模组失败时不做解压：结果会被主线程丢弃，但别白跑。
                        if !matches!(ready.recv(), Ok(true)) {
                            return Err(ImportError::new("canceled", "模组未下载完成，跳过解压"));
                        }
                        let mut rep = LaneReporter::new(&tx, "extract");
                        rep.begin("extract");
                        log::info("导入", "开始解压 overrides", Some("extract"));
                        let started = Instant::now();
                        let outcome = core_pack::extract::extract_overrides(
                            source,
                            &manifest.overrides,
                            tmp,
                            &core_pack::extract::Limits::default(),
                            &mut |read, write| {
                                crate::metrics::add_disk_read(read);
                                crate::metrics::add_disk_write(write);
                            },
                        )
                        .map_err(|e| ImportError::from(e).logged("extract"));
                        match &outcome {
                            Ok(report) => {
                                log::info(
                                    "导入",
                                    &format!(
                                        "解压完成 · {} 个文件 · {} 字节 · {}ms",
                                        report.files.len(),
                                        report.bytes,
                                        started.elapsed().as_millis()
                                    ),
                                    Some("extract"),
                                );
                                rep.finish();
                            }
                            Err(_) => rep.fail(),
                        }
                        outcome
                    },
                )
            };

            let base_lane = if online {
                let tx = tx.clone();
                let major_tx = major_tx.clone();
                let libs_tx = libs_tx.clone();
                let mc_root = mc_root.clone();
                let mc = mc.clone();
                Some(scope.spawn(
                    move || -> Result<crate::game::Base, ImportError> {
                        let mut rep = LaneReporter::new(&tx, "base");
                        let started = Instant::now();
                        let outcome = (|| -> Result<crate::game::Base, String> {
                            // 第一段：清单 + 客户端 jar；加载器只要清单就能选 Java。
                            let base =
                                crate::game::install_base_shell(&mc_root, &mc, &mut rep)?;
                            let major = base
                                .json
                                .get("javaVersion")
                                .and_then(|value| value.get("majorVersion"))
                                .and_then(serde_json::Value::as_u64)
                                .unwrap_or(21) as u32;
                            let _ = major_tx.send(major);
                            // 第二段：库（写完再放加载器进 libraries/）。
                            let bytes =
                                std::fs::metadata(&base.jar).map(|meta| meta.len()).unwrap_or(0);
                            let bytes = crate::game::install_base_libs(
                                &mc_root,
                                &base.json,
                                &mut rep,
                                bytes,
                            )?;
                            let _ = libs_tx.send(());
                            // 第三段：资源，与加载器安装并行。
                            crate::game::install_base_assets(
                                &mc_root,
                                &base.json,
                                &mut rep,
                                bytes,
                            )?;
                            Ok(base)
                        })();
                        match outcome {
                            Ok(base) => {
                                rep.finish();
                                log::info(
                                    "底座",
                                    &format!("底座完成 · {}ms", started.elapsed().as_millis()),
                                    Some("base"),
                                );
                                Ok(base)
                            }
                            Err(err) => {
                                rep.fail();
                                Err(ImportError::new("base", err).logged("base"))
                            }
                        }
                    },
                ))
            } else {
                None
            };
            drop(major_tx);
            drop(libs_tx);

            // 第三车道：加载器。下载零依赖先跑；安装器等库就绪后再动 libraries/。
            let loader_lane = if online {
                let spec = &manifest.pack.loader;
                let lane_loader = match spec.kind {
                    core_pack::LoaderKind::Vanilla => None,
                    core_pack::LoaderKind::NeoForge => {
                        Some(crate::game::Loader::NeoForge(&spec.version))
                    }
                    core_pack::LoaderKind::Forge => {
                        Some(crate::game::Loader::Forge(&spec.version))
                    }
                    core_pack::LoaderKind::Fabric => {
                        Some(crate::game::Loader::Fabric(&spec.version))
                    }
                    core_pack::LoaderKind::Quilt => {
                        Some(crate::game::Loader::Quilt(&spec.version))
                    }
                };
                lane_loader.map(|loader| {
                    let tx = tx.clone();
                    let mc_root = mc_root.clone();
                    let mc = mc.clone();
                    let major_rx = major_rx;
                    let libs_rx = libs_rx;
                    scope.spawn(
                        move || -> Result<Option<serde_json::Value>, ImportError> {
                            let mut rep = LaneReporter::new(&tx, "loader");
                            let started = Instant::now();
                            // 1. 下载加载器本体（零依赖，和模组/底座同时跑）。
                            let plan = match crate::game::download_loader(
                                &mc_root,
                                &mc,
                                &loader,
                                &mut rep,
                            ) {
                                Ok(plan) => plan,
                                Err(err) => {
                                    rep.fail();
                                    return Err(ImportError::new("loader", err).logged("loader"));
                                }
                            };
                            // 2. 等底座清单，按它选 Java。
                            let major = match major_rx.recv() {
                                Ok(major) => major,
                                Err(_) => {
                                    rep.fail();
                                    return Err(ImportError::new("loader", "底座清单未就绪"));
                                }
                            };
                            let java = match pick_java(major) {
                                Ok(java) => java,
                                Err(err) => {
                                    rep.fail();
                                    return Err(err);
                                }
                            };
                            // 3. 等底座库写完，再预置/安装（两边都动 libraries/）。
                            if libs_rx.recv().is_err() {
                                rep.fail();
                                return Err(ImportError::new("loader", "底座库未就绪"));
                            }
                            match crate::game::install_loader(
                                &mc_root, &mc, plan, &java, &mut rep,
                            ) {
                                Ok(json) => {
                                    rep.finish();
                                    log::info(
                                        "加载器",
                                        &format!(
                                            "加载器完成 · {}ms",
                                            started.elapsed().as_millis()
                                        ),
                                        Some("loader"),
                                    );
                                    Ok(json)
                                }
                                Err(err) => {
                                    rep.fail();
                                    Err(ImportError::new("loader", err).logged("loader"))
                                }
                            }
                        },
                    )
                })
            } else {
                None
            };

            // 主线程只做收口：车道发什么就更新什么，界面永远只有一个写入者。
            drop(tx);
            while let Ok(msg) = rx.recv() {
                progress.apply(msg);
            }

            let mods = mods.map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err(ImportError::new("download", "下载线程异常退出")))
            });
            let base_lane = base_lane.map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err(ImportError::new("base", "底座线程异常退出")))
            });
            let loader_lane = loader_lane.map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err(ImportError::new("loader", "加载器线程异常退出")))
            });
            let extract_result = extract
                .join()
                .unwrap_or_else(|_| Err(ImportError::new("extract", "解压线程异常退出")));
            (mods, base_lane, loader_lane, extract_result)
        });

        if let Some(result) = mods {
            downloaded = result?;
        }
        if let Some(result) = base_lane {
            base = Some(result?);
        }
        if let Some(result) = loader_lane {
            loader_json = result?;
        }
        if crate::download::aborted() {
            return Err(ImportError::new("canceled", "用户取消安装"));
        }
        let report = extract_result?;
        // 解压结果后续写账本要用。
        report
    };

    // 加载器已经在第一段的第三条车道里跑完，这里只剩收尾。
    if crate::download::aborted() {
        return Err(ImportError::new("canceled", "用户取消安装"));
    }
    if online {
        let base = base
            .as_ref()
            .ok_or_else(|| ImportError::new("base", "底座未就绪"))?;
        progress.at("verify");
        crate::game::write_instance_version(tmp, dir_name, &mc, base, loader_json.as_ref())
            .map_err(|e| ImportError::new("verify", e).logged("verify"))?;
        let checked = crate::game::verify(&mc_root, tmp, dir_name)
            .map_err(|e| ImportError::new("verify", e).logged("verify"))?;
        // 合并完成后，安装器生成的加载器版本目录就是冗余的：
        // 实例 json 已经自包含，留着只会在实例列表里多出一个假实例。
        let loader_dir = match manifest.pack.loader.kind {
            core_pack::LoaderKind::NeoForge => {
                Some(format!("neoforge-{}", manifest.pack.loader.version))
            }
            core_pack::LoaderKind::Forge => Some(format!("{mc}-{}", manifest.pack.loader.version)),
            _ => None,
        };
        if let Some(loader) = loader_dir {
            let _ = std::fs::remove_dir_all(mc_root.join("versions").join(loader));
        }
        if checked.libraries_missing > 0 {
            log::warn(
                "校验",
                &format!(
                    "{} 个库缺失（共 {}），实例已登记但可能启动失败",
                    checked.libraries_missing, checked.libraries
                ),
                Some("verify"),
            );
        }
    }
    progress.at("ledger");

    let meta_dir = tmp.join(".nextstation");
    std::fs::create_dir_all(&meta_dir)?;
    let mut details = ledger::details_from_manifest(manifest);
    // overrides 解出来的文件也要进账本：更新时要拿它跟 base 比对。
    let overrides = index_overrides(tmp, &report.files, cache);
    let cached = overrides
        .iter()
        .filter(|e| e.base.as_ref().map(|b| b.blob).unwrap_or(false))
        .count();
    let override_paths: std::collections::HashSet<&str> =
        overrides.iter().map(|e| e.path.as_str()).collect();
    details
        .entries
        .retain(|e| !override_paths.contains(e.path.as_str()));
    details.entries.extend(overrides);
    // 下载成功的文件补上 onDisk，账本才跟磁盘一致。
    if !downloaded.is_empty() {
        let on_disk: std::collections::HashMap<&str, (&str, u64)> = downloaded
            .iter()
            .map(|d| (d.path.as_str(), (d.sha1.as_str(), d.size)))
            .collect();
        for entry in details.entries.iter_mut() {
            let Some((sha1, size)) = on_disk.get(entry.path.as_str()) else {
                continue;
            };
            let path = tmp.join(entry.path.replace('/', std::path::MAIN_SEPARATOR_STR));
            entry.on_disk = Some(OnDiskRef {
                sha1: (*sha1).to_string(),
                size: *size,
                mtime: mtime_ms(&path),
                state: OnDiskState::Clean,
            });
        }
    }
    log::debug(
        "导入",
        &format!("账本写入 {} 条，其中 {cached} 份文本进缓存", details.entries.len()),
        Some("import"),
    );
    ledger::write(&details, &meta_dir.join(ledger::DETAILS_FILE))
        .map_err(|e| ImportError::from(e).logged("ledger"))?;
    ledger::write_summary(
        manifest,
        details.last_checked_at,
        &meta_dir.join(ledger::SUMMARY_FILE),
    )
    .map_err(|e| ImportError::from(e).logged("ledger"))?;
    log::info(
        "导入",
        &format!("账本写入完成 · {} 条", details.entries.len()),
        Some("ledger"),
    );
    progress.at("register");

    let final_dir = versions.join(dir_name);
    if final_dir.exists() {
        return Err(ImportError::new("exists", dir_name));
    }
    // Windows 上目录改名会被"目录内有文件正被占用"挡住（杀毒扫描、索引、未释放句柄）。
    // 这类错误通常是瞬时的：最多重试 20 次（5 秒），仍失败才判死。
    let mut last_err: Option<std::io::Error> = None;
    for attempt in 0..20 {
        match std::fs::rename(tmp, &final_dir) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(err) => {
                last_err = Some(err);
                if attempt < 19 {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            }
        }
    }
    if let Some(err) = last_err {
        log::warn(
            "导入",
            &format!(
                "登记失败 · 重命名 {} → {} 出错：{err}",
                tmp.display(),
                final_dir.display()
            ),
            Some("register"),
        );
        return Err(ImportError::new(
            "register",
            format!("重命名实例目录失败：{err}"),
        ));
    }
    let downloaded_bytes: u64 = downloaded.iter().map(|d| d.size).sum();
    Ok((report.files.len(), report.bytes + downloaded_bytes))
}

/// 按整合包声明的主版本挑一个本机 Java；没有就明确报错，不猜。
fn pick_java(major: u32) -> Result<std::path::PathBuf, ImportError> {
    let found = crate::java::scan();
    found
        .iter()
        .filter(|info| info.major >= major)
        .min_by_key(|info| info.major)
        .map(|info| std::path::PathBuf::from(&info.path))
        .ok_or_else(|| {
            ImportError::new(
                "javaMissing",
                format!("需要 Java {major} 或更高版本，本机没扫到"),
            )
        })
}

/// 解出来的 overrides 逐个记账：sha1 落账本；256 KB 以下的文本再进内容缓存。
fn index_overrides(
    tmp: &Path,
    files: &[String],
    cache: &core_cache::Cache,
) -> Vec<LedgerEntry> {
    if files.is_empty() {
        return Vec::new();
    }
    // 3886 个文件、238 MB，单线程哈希要 8 秒；这里按 CPU 并行，顺序用下标还原。
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(files.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel::<(usize, LedgerEntry)>();
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let next = &next;
            let tx = tx.clone();
            scope.spawn(move || loop {
                let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if index >= files.len() {
                    break;
                }
                if let Some(entry) = index_override(tmp, &files[index], cache) {
                    let _ = tx.send((index, entry));
                }
            });
        }
        drop(tx);
    });
    let mut pairs: Vec<(usize, LedgerEntry)> = rx.into_iter().collect();
    pairs.sort_by_key(|(index, _)| *index);
    pairs.into_iter().map(|(_, entry)| entry).collect()
}

fn index_override(tmp: &Path, rel: &str, cache: &core_cache::Cache) -> Option<LedgerEntry> {
    let path = tmp.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let size = meta.len();
    let mut blob = false;
    let sha1 = if core_cache::is_blob_candidate(rel, size) {
        match cache.put_file(&path) {
            Ok((sha1, _, _)) => {
                blob = true;
                crate::metrics::add_disk_read(size);
                crate::metrics::add_disk_write(size);
                sha1
            }
            Err(err) => {
                log::warn(
                    "导入",
                    &format!("缓存 {rel} 失败：{err}；只记哈希"),
                    Some("import"),
                );
                let sha1 = core_hash::sha1_file(&path).ok()?;
                crate::metrics::add_disk_read(size);
                sha1
            }
        }
    } else {
        let sha1 = core_hash::sha1_file(&path).ok()?;
        crate::metrics::add_disk_read(size);
        sha1
    };

    Some(LedgerEntry {
        path: rel.to_string(),
        role: Role::Pack,
        env: Env::Both,
        optional: false,
        origin: None,
        base: Some(BlobRef {
            sha1: sha1.clone(),
            size,
            blob,
        }),
        on_disk: Some(OnDiskRef {
            sha1,
            size,
            mtime: mtime_ms(&path),
            state: OnDiskState::Clean,
        }),
    })
}

fn mtime_ms(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn unique_dir_name(versions: &Path, base: &str) -> String {
    if !versions.join(base).exists() {
        return base.to_string();
    }
    for n in 2..100 {
        let candidate = format!("{base}-{n}");
        if !versions.join(&candidate).exists() {
            return candidate;
        }
    }
    format!("{base}-{}", nanos())
}

fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read, Write};
    use zip::write::SimpleFileOptions;

    /// 0.1.90 双写的 `step_info` 必须与旧前端"按 `done` 下标回推"的结果一致；
    /// 对不上就说明这一版改了行为，不是纯模型升级。
    #[test]
    fn step_info_matches_cursor() {
        let steps = network_steps(&core_pack::LoaderKind::NeoForge);
        let mut progress = Progress {
            id: None,
            emit: None,
            kind: "install",
            title: "t".into(),
            done: 0,
            states: Progress::initial_states(&steps),
            failed: None,
            lane_bytes: Default::default(),
            current_file: None,
            steps: steps.clone(),
            files_done: 0,
            files_total: 0,
        };

        progress.step("read");
        assert_eq!(progress.states[0].state, "running");
        assert_eq!(progress.states[0].percent, 0);
        assert!(progress.states[1..].iter().all(|s| s.state == "pending"));

        progress.at("baseLibs");
        let libs = steps.iter().position(|s| s == "baseLibs").unwrap();
        assert_eq!(progress.done, libs);
        assert!(progress.states[..libs]
            .iter()
            .all(|s| s.state == "done" && s.percent == 100));
        assert_eq!(progress.states[libs].state, "running");
        assert!(progress.states[libs + 1..]
            .iter()
            .all(|s| s.state == "pending" && s.percent == 0));

        progress.detail_for("baseLibs", 50, 200, Some("lib.jar".into()));
        assert_eq!(progress.states[libs].percent, 25);
        assert_eq!(progress.states[libs].detail.as_deref(), Some("lib.jar"));

        progress.at("download");
        progress.files_ex(3, 4, Some("mod.jar".into()));
        let download = steps.iter().position(|s| s == "download").unwrap();
        assert_eq!(progress.states[download].percent, 75);
        assert_eq!(
            progress.states[download].detail.as_deref(),
            Some("mod.jar")
        );

        progress.at("verify");
        progress.fail(&ImportError::new("verify", "boom"));
        let verify = steps.iter().position(|s| s == "verify").unwrap();
        assert_eq!(progress.states[verify].state, "failed");
        assert!(progress.states[..verify].iter().all(|s| s.state == "done"));
    }

    /// 并行车道：两条车道各自推进，互不覆盖；失败落在报错的那一步。
    #[test]
    fn parallel_lanes_keep_their_own_state() {
        let steps = network_steps(&core_pack::LoaderKind::NeoForge);
        let mut progress = Progress {
            id: None,
            emit: None,
            kind: "install",
            title: "t".into(),
            done: 0,
            states: Progress::initial_states(&steps),
            failed: None,
            lane_bytes: Default::default(),
            current_file: None,
            steps: steps.clone(),
            files_done: 0,
            files_total: 0,
        };
        let download = steps.iter().position(|s| s == "download").unwrap();
        let base_json = steps.iter().position(|s| s == "baseJson").unwrap();

        progress.at("download");
        progress.begin("baseJson");
        let running: Vec<&str> = progress
            .states
            .iter()
            .filter(|s| s.state == "running")
            .map(|s| s.key.as_str())
            .collect();
        assert!(running.contains(&"download"), "下载步应在跑");
        assert!(running.contains(&"baseJson"), "底座应同时在跑");

        progress.detail_for("baseJson", 3, 4, Some("x".into()));
        assert_eq!(progress.states[base_json].percent, 75);
        assert_eq!(progress.states[download].percent, 0, "底座进度不许动下载步");

        // 车道宣告结束后，100% 与 done 必须一起落下，不能停在“100% 还在转”。
        progress.apply(LaneMsg::Done("baseJson".into()));
        assert_eq!(progress.states[base_json].state, "done");
        assert_eq!(progress.states[base_json].percent, 100);

        // 多车道字节汇总：任务级网速不能只认一条车道。
        progress.apply(LaneMsg::Bytes {
            lane: "mods",
            done: 10,
            total: 100,
        });
        progress.apply(LaneMsg::Bytes {
            lane: "base",
            done: 5,
            total: 50,
        });
        assert_eq!(progress.total_bytes(), (15, 150));

        progress.mark_failed("baseJson");
        progress.fail(&ImportError::new("base", "boom"));
        assert_eq!(progress.states[base_json].state, "failed");
        assert_eq!(progress.failed, Some(base_json));
        assert_eq!(progress.states[download].state, "running", "别把另一条车道也判死");
    }

    #[test]
    fn unique_name_avoids_collision() {
        let dir = std::env::temp_dir().join(format!("import-test-{}", nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(dir.join("Pack-v1")).unwrap();
        let got = unique_dir_name(&dir, "Pack-v1");
        assert_eq!(got, "Pack-v1-2");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn preview_rejects_missing_file() {
        let err = preview("Z:\\definitely\\missing.mrpack").unwrap_err();
        assert_eq!(err.code, "io");
    }

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("import-{tag}-{}", nanos()));
        std::fs::create_dir_all(dir.join(".minecraft").join("versions")).unwrap();
        dir
    }

    fn write_mrpack(path: &Path, extra: &[(&str, &[u8])]) {
        let index = serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": "v1",
            "name": "Test Pack",
            "files": [{ "path": "mods/a.jar", "hashes": { "sha1": "aa" }, "fileSize": 1 }],
            "dependencies": { "minecraft": "1.20.1", "forge": "47.4.20" }
        });
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            w.start_file("modrinth.index.json", opts).unwrap();
            w.write_all(&serde_json::to_vec(&index).unwrap()).unwrap();
            for (name, data) in extra {
                w.start_file(*name, opts).unwrap();
                w.write_all(data).unwrap();
            }
            w.finish().unwrap();
        }
        std::fs::write(path, buf.into_inner()).unwrap();
    }

    fn write_net_mrpack(path: &Path, url: &str, sha1: &str, size: u64) {
        let index = serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": "v1",
            "name": "Net Pack",
            "files": [{
                "path": "mods/net.jar",
                "hashes": { "sha1": sha1 },
                "fileSize": size,
                "downloads": [url]
            }],
            "dependencies": { "minecraft": "1.20.1", "forge": "47.4.20" }
        });
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            w.start_file("modrinth.index.json", opts).unwrap();
            w.write_all(&serde_json::to_vec(&index).unwrap()).unwrap();
            w.start_file("overrides/config/net.toml", opts).unwrap();
            w.write_all(b"net = true").unwrap();
            w.finish().unwrap();
        }
        std::fs::write(path, buf.into_inner()).unwrap();
    }

    /// 只服务一个请求的极小 HTTP 服务，给下载链路做确定性测试。
    fn spawn_http(route: &'static str, body: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let request = String::from_utf8_lossy(&buf);
                let served = request.starts_with("GET ") && request.contains(route);
                let (status, payload): (&str, &[u8]) = if served {
                    ("200 OK", &body)
                } else {
                    ("404 Not Found", b"")
                };
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(payload);
                if served {
                    break;
                }
            }
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn imports_then_scanner_sees_the_instance() {
        let root = temp_root("ok");
        let pack = root.join("fixture.mrpack");
        write_mrpack(&pack, &[("overrides/config/a.toml", b"x = 1")]);

        let result = run(&root, &pack.to_string_lossy(), Some("My Pack")).unwrap();
        assert_eq!(result.instance_id, "My-Pack-v1");
        assert_eq!(result.override_files, 1);

        let dir = root.join(".minecraft").join("versions").join("My-Pack-v1");
        let ledger = dir.join(".nextstation").join(core_pack::ledger::DETAILS_FILE);
        assert!(ledger.exists());
        assert!(dir.join("config").join("a.toml").exists());

        // 账本里不能出现绝对路径。
        let text = std::fs::read_to_string(&ledger).unwrap();
        assert!(!text.contains(&root.to_string_lossy().to_string()));

        // overrides 要进账本，小文本要进内容缓存。
        let details = core_pack::ledger::read(&ledger).unwrap();
        let entry = details
            .entries
            .iter()
            .find(|e| e.path == "config/a.toml")
            .expect("overrides 应写进账本");
        let base = entry.base.as_ref().unwrap();
        assert_eq!(base.sha1, core_hash::sha1_bytes(b"x = 1"));
        assert!(base.blob, "小文本应进缓存");
        assert_eq!(
            entry.on_disk.as_ref().unwrap().state,
            core_pack::OnDiskState::Clean
        );
        let object = core_cache::Cache::new(&root).object_path(&base.sha1);
        assert!(object.is_file());
        assert_eq!(std::fs::read(&object).unwrap(), b"x = 1");

        // G2：只有账本、没有版本 JSON，扫描器也必须看见这一行。
        let rows = crate::instances::scan_versions(&crate::instances::versions_dir(&root));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Test Pack");
        assert_eq!(rows[0].loader.as_deref(), Some("Forge"));
        assert_eq!(rows[0].mc_version.as_deref(), Some("1.20.1"));
        // 包版本必须来自账本，不能被加载器版本顶掉。
        assert_eq!(rows[0].pack_version.as_deref(), Some("v1"));

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn emits_four_ordered_steps() {
        let root = temp_root("steps");
        let pack = root.join("fixture.mrpack");
        write_mrpack(&pack, &[("overrides/a.txt", b"x")]);

        let seen = std::sync::Mutex::new(Vec::new());
        let emit = |event: TaskEvent| seen.lock().unwrap().push(event);
        run_with(
            &root,
            &pack.to_string_lossy(),
            Some("Steps"),
            Some("task-1"),
            Some(&emit),
            false,
        )
        .unwrap();

        let events = seen.lock().unwrap().clone();
        assert_eq!(events[0].state, "running");
        assert_eq!(events[0].done, 0);
        assert!(events.iter().any(|e| e.step == "extract" && e.done == 1));
        assert!(events.iter().any(|e| e.step == "ledger" && e.done == 5));
        assert!(events.iter().any(|e| e.step == "register" && e.done == 6));
        let last = events.last().unwrap();
        assert_eq!(last.state, "done");
        assert_eq!(last.done, 7);
        assert!(events.iter().all(|e| e.id == "task-1" && e.steps.len() == 7));
        // 0.1.90：每步状态随事件下发。首条只有第 0 步在跑，最后一条全 done。
        assert!(events.iter().all(|e| e.step_info.len() == 7));
        assert_eq!(events[0].step_info[0].state, "running");
        assert!(events[0].step_info[1..]
            .iter()
            .all(|s| s.state == "pending"));
        assert!(last
            .step_info
            .iter()
            .all(|s| s.state == "done" && s.percent == 100));
        assert_eq!(last.step_info[0].key, "read");

        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn installs_network_pack_through_cache_and_ledger() {
        let mod_bytes = b"net mod body".to_vec();
        let sha1 = core_hash::sha1_bytes(&mod_bytes);
        let (base, server) = spawn_http("/mod.jar", mod_bytes.clone());

        let root = temp_root("net");
        let pack = root.join("net.mrpack");
        write_net_mrpack(&pack, &format!("{base}/mod.jar"), &sha1, mod_bytes.len() as u64);
        let manifest = core_pack::parse_file(&pack).unwrap();

        let result =
            install_from_zip(&root, &pack, &manifest, Some("Net Pack"), 2, None, None, true, false)
                .unwrap();
        assert_eq!(result.instance_id, "Net-Pack-v1");

        let dir = root.join(".minecraft").join("versions").join("Net-Pack-v1");
        assert_eq!(std::fs::read(dir.join("mods").join("net.jar")).unwrap(), mod_bytes);
        assert!(dir.join("config").join("net.toml").exists());
        assert!(core_cache::Cache::new(&root).has(&sha1));

        let details = core_pack::ledger::read(
            &dir.join(".nextstation")
                .join(core_pack::ledger::DETAILS_FILE),
        )
        .unwrap();
        let entry = details
            .entries
            .iter()
            .find(|e| e.path == "mods/net.jar")
            .expect("下载的模组应进账本");
        assert_eq!(entry.on_disk.as_ref().unwrap().sha1, sha1);

        server.join().ok();
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn rejects_network_file_with_wrong_hash() {
        let mod_bytes = b"tampered body".to_vec();
        let (base, server) = spawn_http("/mod.jar", mod_bytes);
        let root = temp_root("net-bad");
        let pack = root.join("bad.mrpack");
        write_net_mrpack(&pack, &format!("{base}/mod.jar"), &"0".repeat(40), 13);
        let manifest = core_pack::parse_file(&pack).unwrap();

        let err =
            install_from_zip(&root, &pack, &manifest, Some("Bad Pack"), 2, None, None, true, false)
                .unwrap_err();
        assert_eq!(err.code, "download");
        assert!(!root
            .join(".minecraft")
            .join("versions")
            .join("Bad-Pack-v1")
            .exists());

        server.join().ok();
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn failed_import_leaves_no_temp_dir() {
        let root = temp_root("slip");
        let pack = root.join("bad.mrpack");
        write_mrpack(&pack, &[("overrides/../../evil.txt", b"pwn")]);

        let err = run(&root, &pack.to_string_lossy(), None).unwrap_err();
        assert_eq!(err.code, "unsafe_path");

        let versions = crate::instances::versions_dir(&root);
        let leftovers: Vec<_> = std::fs::read_dir(&versions)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(".import-"))
            .collect();
        assert!(leftovers.is_empty(), "临时目录没删干净：{leftovers:?}");
        std::fs::remove_dir_all(root).ok();
    }

    /// 真拿 `tools/fixtures/` 里那份给 Tony 手动验收的包跑一遍；
    /// 文件不在就跳过，不拦别的测试。
    #[test]
    fn shipped_fixture_imports() {
        let src = Path::new("../../tools/fixtures/Sample Pack-v1.mrpack");
        if !src.exists() {
            return;
        }
        let root = temp_root("fixture");
        let result = run(&root, &src.to_string_lossy(), None).unwrap();
        assert_eq!(result.instance_id, "Sample-Pack-v1");
        assert_eq!(result.loader, "Forge");
        assert_eq!(result.minecraft, "1.20.1");
        assert_eq!(result.entries, 1);
        assert_eq!(result.override_files, 1);

        let dir = root
            .join(".minecraft")
            .join("versions")
            .join("Sample-Pack-v1");
        assert!(dir.join("config").join("nextstation-test.toml").exists());
        std::fs::remove_dir_all(root).ok();
    }
}

