import { useEffect, useState } from "react"

export type TaskState = "queued" | "running" | "done" | "failed"

/** 单步运行态，镜像 Rust `StepInfo`。0.1.90 起随事件下发。 */
export type StepPhase = "pending" | "running" | "done" | "failed" | "skipped"

export type StepInfo = {
  /** 与 `tasks.step.<key>` 对应。 */
  key: string
  state: StepPhase
  /** 0-100，后端算好，前端不再二次换算。 */
  percent: number
  /** 总进度的相对权重；缺省按 1 算（老事件兼容）。 */
  weight?: number
  /** 当前文件名 / 子阶段说明。 */
  detail?: string | null
}

/** Rust `TaskEvent` 的镜像，字段名与 `import.rs` 一一对应。 */
export type TaskEvent = {
  id: string
  kind: string
  title: string
  /** 当前在做哪一步 */
  step: string
  steps: string[]
  /** 每步独立状态。P1 起前端直读；旧字段保留一版做兜底。 */
  stepInfo?: StepInfo[]
  done: number
  total: number
  /** 下载阶段：已完成 / 总文件数；其它阶段缺省。 */
  filesDone?: number
  filesTotal?: number
  bytesDone?: number
  bytesTotal?: number
  diskDone?: number
  currentFile?: string | null
  state: TaskState
  error: string | null
  errorDetail?: string | null
  /** 任务图标（远程 URL），下载 / 更新整合包用整合包图标。 */
  icon?: string | null
}

/** `updatedAt` 用来判断"是不是真的还活着"：事件停了就该显示等待，而不是假装在动。 */
export type Task = TaskEvent & { startedAt: number; updatedAt: number; finishedAt?: number }

/** 与 `import::IMPORT_STEPS` 保持一致；本地先占位，后端事件到达后覆盖。 */
export const IMPORT_STEPS = ["read", "extract", "base", "loader", "verify", "ledger", "register"]

let items: Task[] = []
const listeners = new Set<() => void>()
const notify = () => listeners.forEach((fn) => fn())

export function upsertTask(event: TaskEvent) {
  const now = Date.now()
  const existing = items.find((task) => task.id === event.id)
  if (existing) {
    // 已经失败/取消的任务，不允许被后面迟到的 running 事件"复活"。
    if (existing.state === "failed" && event.state === "running") return
    Object.assign(existing, event)
    existing.updatedAt = now
    if (event.state !== "running" && !existing.finishedAt) existing.finishedAt = now
  } else {
    items = [
      ...items,
      {
        ...event,
        startedAt: now,
        updatedAt: now,
        finishedAt: event.state === "running" ? undefined : now,
      },
    ]
  }
  notify()
}

export function dismissTask(id: string) {
  items = items.filter((task) => task.id !== id)
  notify()
}

/**
 * 只补一个"失败"标记，**不动已有的步骤进度**。
 * 前端 catch 之前会整条覆盖（done 归零、step 打回第一步），
 * 结果失败卡片永远指着"解析清单"。
 */
export function failTask(id: string, code: string) {
  const task = items.find((item) => item.id === id)
  if (!task || task.state === "failed") return
  const now = Date.now()
  task.state = "failed"
  task.error = code
  task.updatedAt = now
  task.finishedAt = now
  notify()
}

/** 旧事件（0.1.90 之前没有 `stepInfo`）按游标还原一份，保证不会白屏。 */
function legacySteps(task: Task): StepInfo[] {
  const current = Math.min(Math.max(task.done, 0), Math.max(task.steps.length - 1, 0))
  const ratio = (done: number, total: number) =>
    total > 0 ? Math.min(100, Math.round((done / total) * 100)) : 0
  return task.steps.map((key, index) => {
    const state: StepPhase =
      task.state === "failed" && index === current
        ? "failed"
        : index < task.done
          ? "done"
          : task.state === "running" && index === task.done
            ? "running"
            : "pending"
    let percent = 0
    if (task.state === "done" || index < task.done) {
      percent = 100
    } else if (index === task.done) {
      if (key === "read" && (task.bytesTotal ?? 0) > 0) {
        percent = ratio(task.bytesDone ?? 0, task.bytesTotal ?? 0)
      } else if ((task.filesTotal ?? 0) > 0) {
        percent = ratio(task.filesDone ?? 0, task.filesTotal ?? 0)
      } else if ((task.bytesTotal ?? 0) > 0) {
        percent = ratio(task.bytesDone ?? 0, task.bytesTotal ?? 0)
      }
    }
    return {
      key,
      state,
      percent,
      weight: 1,
      detail: index === task.done ? (task.currentFile ?? null) : null,
    }
  })
}

/**
 * 任务的全部步骤，页面与任务胶囊共用这一份（`U11`）。
 * 后端从 0.1.90 起直发 `stepInfo`；老事件走游标兜底。
 */
export function stepsOf(task: Task): StepInfo[] {
  return task.stepInfo && task.stepInfo.length ? task.stepInfo : legacySteps(task)
}

/**
 * 总进度：按步骤权重加权（`PCL` 的 `ProgressWeight` 同款思路）。
 * 下 1.8 GB 资源和写一行账本不能同权，否则进度条早早就冲到 80%。
 */
export function overallProgress(task: Task): number {
  if (task.state === "done") return 1
  const steps = stepsOf(task)
  if (!steps.length) return 0
  let weighted = 0
  let total = 0
  for (const step of steps) {
    const weight = step.weight && step.weight > 0 ? step.weight : 1
    weighted += Math.min(100, Math.max(0, step.percent)) * weight
    total += weight
  }
  return total > 0 ? Math.min(1, weighted / (total * 100)) : 0
}

export function newTaskId(prefix: string) {
  return `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`
}

/**
 * 任务列表订阅。任务数量很小（并发上限就是导入锁的 1 + 未来的下载池），
 * 整表重渲染足够，不引状态库（`U10`）。
 */
export function useTasks(): Task[] {
  const [, force] = useState(0)
  useEffect(() => {
    const listener = () => force((x) => x + 1)
    listeners.add(listener)
    return () => {
      listeners.delete(listener)
    }
  }, [])
  return items
}


