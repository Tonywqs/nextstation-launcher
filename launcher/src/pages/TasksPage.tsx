import { useEffect, useRef, useState } from "react"
import type { ReactNode } from "react"
import { Button, Card, PageChrome, PageHeader, Sparkline, Tag } from "../ui"
import { PackIcon } from "../components/PackIcon"
import { errorMessage, formatSize } from "../components/InstallFromFile"
import { resolveIcons } from "../data/providers"
import { dismissTask, failTask, overallProgress, stepsOf, useTasks } from "../tasks"
import { invoke } from "@tauri-apps/api/core"
import type { StepInfo, Task } from "../tasks"
import { t } from "../i18n"

const speed = (bps: number) => (bps > 0 ? `${formatSize(bps)}/s` : "0 B/s")

type Rate = {
  net: number
  disk: number
  netHist: number[]
  diskHist: number[]
  /** 距上一条事件过了多少秒；超过阈值就说明后端没在推进。 */
  stale: number
}

/** 每个任务单独算速度：比较每秒 bytesDone / diskDone 的增量。 */
function useTaskRates(tasks: Task[]) {
  const [rates, setRates] = useState<Record<string, Rate>>({})
  const previous = useRef<Record<string, { bytes: number; disk: number }>>({})

  useEffect(() => {
    const timer = window.setInterval(() => {
      setRates((old) => {
        const next: Record<string, Rate> = { ...old }
        for (const task of tasks) {
          const bytes = task.bytesDone ?? 0
          const disk = task.diskDone ?? 0
          const before = previous.current[task.id] ?? { bytes, disk }
          const net = Math.max(0, bytes - before.bytes)
          const diskRate = Math.max(0, disk - before.disk)
          previous.current[task.id] = { bytes, disk }
          const history = next[task.id] ?? {
            net: 0,
            disk: 0,
            netHist: [],
            diskHist: [],
            stale: 0,
          }
          const stale = Math.max(0, Math.floor((Date.now() - (task.updatedAt || task.startedAt)) / 1000))
          next[task.id] = {
            net,
            disk: diskRate,
            netHist: [...history.netHist, net].slice(-60),
            diskHist: [...history.diskHist, diskRate].slice(-60),
            stale,
          }
        }
        return next
      })
    }, 1000)
    return () => window.clearInterval(timer)
  }, [tasks])

  return rates
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <div className="text-[10.5px] text-ink-faint">{label}</div>
      <div className="mt-0.5 truncate font-mono text-[13px] text-ink">{value}</div>
    </div>
  )
}

function Section({
  title,
  count,
  action,
  children,
}: {
  title: string
  count: number
  action?: ReactNode
  children: ReactNode
}) {
  return (
    <section className="flex flex-col gap-2">
      <div className="flex items-center gap-2">
        <h2 className="text-[13.5px] text-ink">
          {title} <span className="tnum text-ink-faint">({count})</span>
        </h2>
        {action ? <div className="ml-auto">{action}</div> : null}
      </div>
      {count === 0 ? (
        <Card className="px-4 py-3 text-[11.5px] text-ink-faint">{t("tasks.none")}</Card>
      ) : (
        children
      )}
    </section>
  )
}

function StepDot({ state }: { state: "done" | "running" | "failed" | "pending" }) {
  const color =
    state === "done"
      ? "bg-good"
      : state === "running"
        ? "bg-primary animate-pulse"
        : state === "failed"
          ? "bg-bad"
          : "bg-ink-faint/35"
  return <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${color}`} />
}

/**
 * 步骤竖排，一行一步。
 *
 * 子项信息（正在解析 / 正在下载哪个文件）挂在当前步骤下面，**始终占一行高度**：
 * 前面那一版把它单独放一行，出现和消失会让整张卡上下跳，`U2` 之后不再这么干。
 */
function StepList({ task }: { task: Task }) {
  // 每步状态与百分比直读后端（`stepsOf`），不再按下标回推。
  const steps = stepsOf(task)
  const currentFile = task.currentFile ? task.currentFile.split(/[\\/]/).pop() : null
  const counting = (task.filesTotal ?? 0) > 0
  const activeIndex = steps.findIndex((step) => step.state === "running")

  const detailOf = (step: StepInfo, index: number) => {
    if (index !== activeIndex || task.state !== "running") return ""
    if ((step.key === "resolve" || step.key === "download") && counting) {
      const head = `${task.filesDone ?? 0} / ${task.filesTotal ?? 0}`
      return currentFile ? `${head} · ${currentFile}` : head
    }
    if (step.key === "read" && (task.bytesTotal ?? 0) > 0) {
      const head = `${formatSize(task.bytesDone ?? 0)} / ${formatSize(task.bytesTotal ?? 0)}`
      return currentFile ? `${head} · ${currentFile}` : head
    }
    return currentFile ?? ""
  }

  return (
    <ol className="mt-2 flex flex-col">
      {steps.map((step, index) => {
        const state = step.state === "skipped" ? "pending" : step.state
        const percent = step.percent
        const detail = detailOf(step, index)
        return (
          <li key={step.key}>
            <div className="flex h-[18px] items-center gap-2">
              <span
                className={
                  "w-8 shrink-0 text-right font-mono text-[10.5px] tnum " +
                  (state === "done"
                    ? "text-good/80"
                    : state === "failed"
                      ? "text-bad"
                      : state === "running"
                        ? "text-ink"
                        : "text-ink-faint")
                }
              >
                {state === "failed" ? "✕" : `${percent}%`}
              </span>
              <StepDot state={state} />
              <span
                className={
                  state === "done"
                    ? "text-[11px] text-ink-dim"
                    : state === "running"
                      ? "text-[11px] text-ink"
                      : state === "failed"
                        ? "text-[11px] text-bad"
                        : "text-[11px] text-ink-faint"
                }
              >
                {t(`tasks.step.${step.key}`)}
              </span>
              {detail ? (
                <span className="min-w-0 flex-1 truncate font-mono text-[10px] text-ink-faint">
                  {detail}
                </span>
              ) : null}
            </div>
          </li>
        )
      })}
    </ol>
  )
}

function TaskCard({
  task,
  icon,
  rate,
}: {
  task: Task
  icon: string | null
  rate?: Rate
}) {
  const [copied, setCopied] = useState(false)
  const percent = Math.round(overallProgress(task) * 100)
  const running = task.state === "running"
  const steps = stepsOf(task)
  // 并行时会有多条车道同时在跑；用步骤表算剩余，游标只做兜底。
  const current = steps.find((step) => step.state === "running")
  const stepsLeft = steps.filter((step) => step.state !== "done" && step.state !== "skipped").length

  const copyError = async () => {
    try {
      await navigator.clipboard.writeText(`${task.error ?? ""}\n${task.errorDetail ?? ""}`)
      setCopied(true)
      window.setTimeout(() => setCopied(false), 1500)
    } catch {
      // 忽略复制失败
    }
  }

  return (
    <Card className="p-4">
      <div className="flex items-center gap-3">
        <PackIcon src={icon} remote={task.icon ?? null} name={task.title} size={48} />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="truncate text-[14px] text-ink">{task.title}</span>
            <Tag tone="primary">{t(`tasks.kind.${task.kind}`)}</Tag>
            {task.state === "failed" ? <Tag tone="bad">{t("tasks.failed")}</Tag> : null}
          </div>
          <div className="mt-1 flex items-center gap-3 text-[11px] text-ink-faint">
            <span>{t(`tasks.step.${current?.key ?? task.step}`)}</span>
            {running ? <span>{t("tasks.stepsLeft", { count: stepsLeft })}</span> : null}
            {running && (rate?.stale ?? 0) >= 8 ? (
              <span className="text-warning">
                {t("tasks.waiting", { seconds: rate?.stale ?? 0 })}
              </span>
            ) : null}
            {task.bytesTotal ? (
              <span className="tnum">
                {formatSize(task.bytesDone ?? 0)} / {formatSize(task.bytesTotal)}
              </span>
            ) : null}
          </div>
        </div>
        <span className="tnum shrink-0 font-mono text-[13px] text-ink-dim">{percent}%</span>
      </div>

      <div className="mt-2.5 flex items-center gap-2">
        <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-white/[0.06]">
          <div
            className={
              "h-full rounded-full transition-[width] duration-300 " +
              (task.state === "failed"
                ? "bg-bad"
                : task.state === "done"
                  ? "bg-good"
                  : "bg-primary")
            }
            style={{ width: `${percent}%` }}
          />
        </div>
        {running && task.kind === "install" ? (
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              void invoke("cancel_install").then(() => failTask(task.id, "canceled"))
            }}
          >
            {t("tasks.cancel")}
          </Button>
        ) : null}
      </div>

      {running ? (
        <div className="mt-3 grid gap-4 lg:grid-cols-[minmax(0,1fr)_200px]">
          <div className="min-w-0">
            <div className="grid grid-cols-3 gap-3">
              <Stat label={t("tasks.network")} value={speed(rate?.net ?? 0)} />
              <Stat label={t("tasks.disk")} value={speed(rate?.disk ?? 0)} />
              <Stat label={t("tasks.stepsLeftLabel")} value={String(stepsLeft)} />
            </div>

            <StepList task={task} />
          </div>

          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between text-[10px] text-ink-faint">
              <span>{t("tasks.network")}</span>
              <span className="tnum">{speed(rate?.net ?? 0)}</span>
            </div>
            <div className="h-9">
              <Sparkline values={rate?.netHist ?? []} height={36} />
            </div>
            <div className="flex items-center justify-between text-[10px] text-ink-faint">
              <span>{t("tasks.disk")}</span>
              <span className="tnum">{speed(rate?.disk ?? 0)}</span>
            </div>
            <div className="h-9">
              <Sparkline values={rate?.diskHist ?? []} height={36} className="text-good" />
            </div>
          </div>
        </div>
      ) : (
        <div className="mt-3">
          <StepList task={task} />
        </div>
      )}

      {task.error ? (
        <div className="mt-2 rounded-md border border-bad/30 bg-bad/5 px-2.5 py-2">
          <div className="flex items-start gap-2">
            <div className="min-w-0 flex-1">
              <p className="text-[11.5px] leading-relaxed text-ink-dim">
                {errorMessage(task.error)}
              </p>
              {task.errorDetail ? (
                <p className="mt-1 break-all font-mono text-[10px] text-ink-faint">
                  {task.errorDetail}
                </p>
              ) : null}
            </div>
            <Button size="sm" variant="ghost" onClick={() => void copyError()}>
              {copied ? t("tasks.copied") : t("tasks.copyError")}
            </Button>
          </div>
        </div>
      ) : null}

    </Card>
  )
}

export function TasksPage() {
  const tasks = useTasks()
  const rates = useTaskRates(tasks)
  const [icons, setIcons] = useState<Record<string, string | null>>({})

  const running = tasks.filter((task) => task.state === "running" || task.state === "queued")
  const failed = tasks.filter((task) => task.state === "failed")
  const done = tasks.filter((task) => task.state === "done")

  useEffect(() => {
    const urls = [...new Set(tasks.map((task) => task.icon).filter((url): url is string => !!url))]
    const missing = urls.filter((url) => !(url in icons))
    if (missing.length === 0) return
    let cancelled = false
    void resolveIcons(missing).then((list) => {
      if (cancelled) return
      setIcons((prev) => {
        const next = { ...prev }
        missing.forEach((url, index) => {
          next[url] = list[index] ?? null
        })
        return next
      })
    })
    return () => {
      cancelled = true
    }
    // icons 不进依赖，避免解析后重复请求
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tasks])

  const iconOf = (task: Task) => (task.icon ? (icons[task.icon] ?? null) : null)

  return (
    <>
      <PageChrome>
        <PageHeader title={t("nav.tasks")} meta={t("tasks.pageMeta")} />
      </PageChrome>

      <div className="flex flex-col gap-4">
        <Section title={t("tasks.inProgress")} count={running.length}>
          <div className="flex flex-col gap-2">
            {running.map((task) => (
              <TaskCard key={task.id} task={task} icon={iconOf(task)} rate={rates[task.id]} />
            ))}
          </div>
        </Section>

        <Section title={t("tasks.failed")} count={failed.length}>
          <div className="flex flex-col gap-2">
            {failed.map((task) => (
              <TaskCard key={task.id} task={task} icon={iconOf(task)} />
            ))}
          </div>
        </Section>

        <Section
          title={t("tasks.done")}
          count={done.length}
          action={
            done.length ? (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => done.forEach((task) => dismissTask(task.id))}
              >
                {t("tasks.clearDone")}
              </Button>
            ) : null
          }
        >
          <div className="flex flex-col gap-2">
            {done.map((task) => (
              <TaskCard key={task.id} task={task} icon={iconOf(task)} />
            ))}
          </div>
        </Section>
      </div>
    </>
  )
}

