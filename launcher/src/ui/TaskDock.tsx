import { useEffect, useState } from "react"
import { IconCheck, IconChevron, IconClose, IconFile } from "../components/Icons"
import { errorMessage } from "../components/InstallFromFile"
import { t } from "../i18n"
import { stepsOf, useTasks } from "../tasks"
import type { Task } from "../tasks"

/** 一秒内跑完也要看得见；完成后自动收起的等待时间。 */
const MIN_VISIBLE_MS = 800
const LINGER_MS = 2500

function isVisible(task: Task, now: number) {
  if (task.state === "running") return true
  if (task.state === "failed") return true
  if (now - task.startedAt < MIN_VISIBLE_MS) return true
  return !!task.finishedAt && now - task.finishedAt < LINGER_MS
}

type StepState = "done" | "running" | "failed" | "pending"

const dotClass: Record<StepState, string> = {
  done: "bg-good",
  running: "bg-primary animate-pulse",
  failed: "bg-bad",
  pending: "bg-ink-faint/40",
}

function TaskRow({ task }: { task: Task }) {
  const [expanded, setExpanded] = useState(task.state === "failed")
  const steps = stepsOf(task)
  const downloading = task.step === "download" && (task.filesTotal ?? 0) > 0
  const pct = downloading
    ? Math.round(((task.filesDone ?? 0) / (task.filesTotal ?? 1)) * 100)
    : task.total
      ? Math.round((task.done / task.total) * 100)
      : 0

  return (
    <div className="rounded-lg border border-line-soft bg-bg px-3 py-2">
      <button
        type="button"
        onClick={() => setExpanded((v) => !v)}
        aria-expanded={expanded}
        className="flex w-full items-center gap-2 text-left"
      >
        <span className="shrink-0 text-ink-faint">
          <IconFile size={13} />
        </span>
        <span className="min-w-0 flex-1 truncate text-[12px] text-ink">{task.title}</span>
        <span
          className={
            task.state === "failed"
              ? "text-[11px] text-bad"
              : task.state === "done"
                ? "text-[11px] text-good"
                : "font-mono text-[11px] text-ink-dim"
          }
        >
          {task.state === "failed"
            ? t("tasks.failed")
            : task.state === "done"
              ? t("tasks.done")
              : downloading
                ? `${task.filesDone}/${task.filesTotal}`
                : `${pct}%`}
        </span>
        <span className={`shrink-0 text-ink-faint transition-transform ${expanded ? "rotate-180" : ""}`}>
          <IconChevron size={12} />
        </span>
      </button>

      {expanded ? (
        <ol className="mt-2 flex flex-col gap-1.5 border-t border-line-soft pt-2">
          {steps.map((step) => {
            const state: StepState = step.state === "skipped" ? "pending" : step.state
            return (
              <li key={step.key} className="flex items-center gap-2">
                <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${dotClass[state]}`} />
                <span
                  className={
                    state === "pending" ? "text-[11.5px] text-ink-faint" : "text-[11.5px] text-ink-dim"
                  }
                >
                  {t(`tasks.step.${step.key}`)}
                </span>
              </li>
            )
          })}
        </ol>
      ) : null}

      {task.error ? (
        <p className="mt-1.5 text-[11.5px] leading-relaxed text-ink-dim">{errorMessage(task.error)}</p>
      ) : null}
    </div>
  )
}

/**
 * 右下角任务胶囊。导入 / 下载这类"一次性过程"不占一级页签（`U1`），
 * 完成或失败后自行收起，不抢焦点、不阻塞操作（`U9`）。
 */
export function TaskDock({ onOpenTasks }: { onOpenTasks?: () => void }) {
  const tasks = useTasks()
  const [open, setOpen] = useState(false)
  const [now, setNow] = useState(() => Date.now())

  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 300)
    return () => window.clearInterval(timer)
  }, [])

  // 收起只是"胶囊不显示了"，不能顺手把任务从共享列表里删掉 ——
  // 那样任务页里的"已完成"会在 2.5 秒后被清空（Tony 反馈过）。
  // 真要清空，走任务页的「清除已完成」按钮。
  const shown = tasks.filter((task) => isVisible(task, now))
  if (!shown.length) return null

  const running = shown.filter((task) => task.state === "running").length
  const failed = shown.some((task) => task.state === "failed")
  const doneSteps = shown.reduce(
    (sum, task) => sum + stepsOf(task).filter((step) => step.state === "done").length,
    0,
  )
  const totalSteps = shown.reduce((sum, task) => sum + stepsOf(task).length, 0)
  const pct = totalSteps ? Math.round((doneSteps / totalSteps) * 100) : 100
  const allDone = running === 0 && !failed

  return (
    <div className="fixed right-6 bottom-6 z-40 flex flex-col items-end gap-2">
      {open ? (
        <div className="w-[340px] rounded-xl border border-line-strong bg-surface-solid p-3 shadow-[0_24px_56px_-20px_rgba(0,0,0,0.9)]">
          <div className="mb-2 flex items-center justify-between">
            <span className="text-[12px] font-medium text-ink">{t("tasks.title")}</span>
            <div className="flex items-center gap-1">
              {onOpenTasks ? (
                <button
                  type="button"
                  onClick={() => {
                    setOpen(false)
                    onOpenTasks()
                  }}
                  className="rounded px-1.5 py-0.5 text-[10.5px] text-ink-faint hover:bg-white/5 hover:text-ink"
                >
                  {t("tasks.openPage")}
                </button>
              ) : null}
              <button
                type="button"
                onClick={() => setOpen(false)}
                aria-label={t("tasks.close")}
                className="rounded p-1 text-ink-faint hover:bg-white/5 hover:text-ink"
              >
                <IconClose size={12} />
              </button>
            </div>
          </div>
          <div className="flex max-h-[320px] flex-col gap-2 overflow-y-auto">
            {shown.map((task) => (
              <TaskRow key={task.id} task={task} />
            ))}
          </div>
        </div>
      ) : null}

      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-label={t("tasks.open")}
        className={[
          "flex h-10 items-center gap-2 rounded-xl border px-3.5 shadow-[0_16px_36px_-14px_rgba(0,0,0,0.9)]",
          "bg-surface-solid transition-colors",
          failed
            ? "border-bad/45 text-bad"
            : allDone
              ? "border-good/45 text-good"
              : "border-line-strong text-ink",
        ].join(" ")}
      >
        {allDone ? (
          <IconCheck size={14} />
        ) : (
          <span className="relative flex h-4 w-4 items-center justify-center">
            <svg viewBox="0 0 20 20" className="h-4 w-4 -rotate-90">
              <circle cx="10" cy="10" r="8" fill="none" stroke="currentColor" strokeWidth="2.4" opacity="0.22" />
              <circle
                cx="10"
                cy="10"
                r="8"
                fill="none"
                stroke="currentColor"
                strokeWidth="2.4"
                strokeLinecap="round"
                pathLength={100}
                strokeDasharray={`${pct} 100`}
              />
            </svg>
          </span>
        )}
        <span className="font-mono text-[11.5px]">
          {failed ? t("tasks.failed") : allDone ? t("tasks.done") : `${doneSteps}/${totalSteps}`}
        </span>
      </button>
    </div>
  )
}
