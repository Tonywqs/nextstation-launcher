import { useEffect, useRef, useState } from "react"
import type { ReactNode } from "react"
import { Button } from "./Button"
import { useRegisterModal } from "./modal"
import { useEscape } from "./useEscape"
import { t } from "../i18n"

/**
 * 对话框：遮罩 + 居中卡片。Esc 关闭。
 *
 * 阅读层用实色（`surface-solid`），不做 backdrop-filter，也不跟透明度滑杆
 * （`AGENTS W12`）；打开时登记模态，非模态浮件让位（`U12`）。
 */
export function Dialog({
  open,
  title,
  desc,
  children,
  confirmLabel = t("common.confirm"),
  cancelLabel = t("common.cancel"),
  confirmVariant = "primary",
  confirmDisabled = false,
  extraLabel,
  extraVariant = "primary",
  extraDisabled = false,
  onExtra,
  onConfirm,
  onCancel,
}: {
  open: boolean
  title: ReactNode
  desc?: ReactNode
  children?: ReactNode
  confirmLabel?: string
  cancelLabel?: string
  /** 确认键的颜色：危险操作传 `danger`。 */
  confirmVariant?: "primary" | "secondary" | "ghost" | "danger"
  /** 置灰并保留在位上；置灰原因写在 desc / children 里，不做"点了没反应"。 */
  confirmDisabled?: boolean
  /** 可选的第三个动作，排在取消与确认之间（如"移至回收站"）。 */
  extraLabel?: string
  extraVariant?: "primary" | "secondary" | "ghost" | "danger"
  extraDisabled?: boolean
  onExtra?: () => void
  onConfirm?: () => void
  onCancel: () => void
}) {
  useRegisterModal(open)
  const panelRef = useRef<HTMLDivElement>(null)

  useEscape(
    () => {
      onCancel()
      return true
    },
    { priority: 100, enabled: open },
  )

  // 焦点锁在对话框内，Tab 不会跑到后面的更新提示或任务胶囊上。
  useEffect(() => {
    if (!open) return
    const panel = panelRef.current
    if (!panel) return
    const previous = document.activeElement as HTMLElement | null
    panel.focus()
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Tab") return
      const items = Array.from(
        panel.querySelectorAll<HTMLElement>(
          'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
        ),
      )
      if (!items.length) return
      const first = items[0]
      const last = items[items.length - 1]
      if (event.shiftKey && (document.activeElement === first || document.activeElement === panel)) {
        event.preventDefault()
        last.focus()
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault()
        first.focus()
      }
    }
    document.addEventListener("keydown", onKeyDown, true)
    return () => {
      document.removeEventListener("keydown", onKeyDown, true)
      previous?.focus?.()
    }
  }, [open])

  if (!open) return null
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 px-4">
      <div
        ref={panelRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={typeof title === "string" ? title : undefined}
        className="w-full max-w-[420px] animate-[ml-pop_.16s_ease-out] rounded-xl border border-line-strong bg-surface-solid shadow-[0_28px_60px_-20px_rgba(0,0,0,0.9)] outline-none"
      >
        <div className="px-5 pt-4 pb-3">
          <h2 className="text-[14.5px] font-medium text-ink">{title}</h2>
          {desc ? <p className="mt-1.5 text-[12px] leading-relaxed text-ink-dim">{desc}</p> : null}
          {children ? <div className="mt-3">{children}</div> : null}
        </div>
        <div className="flex justify-end gap-2 border-t border-line-soft px-5 py-3">
          <Button onClick={onCancel}>{cancelLabel}</Button>
          {extraLabel ? (
            <Button variant={extraVariant} onClick={onExtra} disabled={extraDisabled}>
              {extraLabel}
            </Button>
          ) : null}
          <Button variant={confirmVariant} onClick={onConfirm} disabled={confirmDisabled}>
            {confirmLabel}
          </Button>
        </div>
      </div>
    </div>
  )
}

/** 悬浮菜单：点击外部关闭，用于「更多操作」。 */
export function Menu({
  trigger,
  items,
  align = "right",
}: {
  trigger: ReactNode
  items: { label: string; onSelect?: () => void; danger?: boolean }[]
  align?: "left" | "right"
}) {
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)

  useEscape(
    () => {
      setOpen(false)
      return true
    },
    { priority: 90, enabled: open },
  )

  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false)
    }
    document.addEventListener("mousedown", onDown)
    return () => document.removeEventListener("mousedown", onDown)
  }, [open])

  return (
    <div ref={ref} className="relative">
      <div onClick={() => setOpen((v) => !v)}>{trigger}</div>
      {open ? (
          <div className={`absolute ${align === "left" ? "left-0" : "right-0"} top-[calc(100%+6px)] z-40 min-w-[168px] animate-[ml-pop_.14s_ease-out] overflow-hidden rounded-lg border border-line-strong bg-surface-solid py-1 shadow-[0_18px_40px_-14px_rgba(0,0,0,0.9)]`}>
          {items.map((it, i) => (
            <button
              key={i}
              type="button"
              onClick={() => {
                setOpen(false)
                it.onSelect?.()
              }}
              className={[
                "block w-full px-3 py-1.5 text-left text-[12.5px] transition-colors duration-100 hover:bg-white/6",
            it.danger ? "text-bad" : "text-ink-dim hover:text-ink",
              ].join(" ")}
            >
              {it.label}
            </button>
          ))}
        </div>
      ) : null}
    </div>
  )
}

/** 提示气泡的类型。`good` / `bad` 是旧调用，保留别名。 */
export type ToastTone = "success" | "warning" | "danger" | "neutral"
export type ToastToneInput = ToastTone | "good" | "bad"

const TOAST_STYLE: Record<ToastTone, { color: string; duration: number }> = {
  success: { color: "var(--color-good)", duration: 3000 },
  neutral: { color: "var(--color-line-strong)", duration: 3200 },
  warning: { color: "var(--color-warning)", duration: 4500 },
  danger: { color: "var(--color-bad)", duration: 6000 },
}

const normalizeTone = (tone?: ToastToneInput): ToastTone =>
  tone === "success" || tone === "good"
    ? "success"
    : tone === "danger" || tone === "bad"
      ? "danger"
      : tone === "warning"
        ? "warning"
        : "neutral"

export type ToastItemData = { id: number; text: string; tone?: ToastToneInput }

/**
 * 单条气泡：底部一条进度条代表剩余时间，鼠标悬浮暂停、移开继续。
 * 用 rAF 自己算剩余毫秒，不靠 CSS 动画，这样暂停与自动消失能严格同步。
 */
function ToastRow({ item, onDismiss }: { item: ToastItemData; onDismiss: (id: number) => void }) {
  const tone = normalizeTone(item.tone)
  const { color, duration } = TOAST_STYLE[tone]
  const [left, setLeft] = useState(duration)
  const leftRef = useRef(duration)
  const paused = useRef(false)
  const [leaving, setLeaving] = useState(false)
  const leavingRef = useRef(false)
  const dismissRef = useRef(onDismiss)
  dismissRef.current = onDismiss

  /** 先播退场动画，再从队列里移除；重复调用只生效一次。 */
  const finish = () => {
    if (leavingRef.current) return
    leavingRef.current = true
    setLeaving(true)
    window.setTimeout(() => dismissRef.current(item.id), 180)
  }

  useEffect(() => {
    let raf = 0
    let last = 0
    const tick = (now: number) => {
      if (!last) last = now
      const dt = now - last
      last = now
      if (!paused.current) {
        const next = leftRef.current - dt
        if (next <= 0) {
          leftRef.current = 0
          setLeft(0)
          finish()
          return
        }
        leftRef.current = next
        setLeft(next)
      }
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  }, [item.id])

  const percent = Math.max(0, Math.min(100, (left / duration) * 100))
  // 整个气泡都被语义色染上，倒计时是同一层色块从左往右退去。
  const tint = `color-mix(in srgb, ${color} 20%, var(--color-surface-solid))`
  const wash = `color-mix(in srgb, ${color} 34%, transparent)`
  const border = `color-mix(in srgb, ${color} 55%, var(--color-line-strong))`

  return (
    <div
      role="status"
      onMouseEnter={() => {
        paused.current = true
      }}
      onMouseLeave={() => {
        paused.current = false
      }}
      className={[
        "ml-toast pointer-events-auto relative overflow-hidden rounded-md border px-3 py-2 text-[12px] text-ink shadow-[0_16px_36px_-14px_rgba(0,0,0,0.9)]",
        leaving
          ? "animate-[ml-toast-out_.18s_ease-in_forwards]"
          : "animate-[ml-toast-in_.18s_ease-out]",
      ].join(" ")}
      style={{ backgroundColor: tint, borderColor: border }}
    >
      <span
        aria-hidden="true"
        className="absolute inset-y-0 left-0"
        style={{ width: `${percent}%`, backgroundColor: wash }}
      />
      <div className="relative flex items-center gap-2.5">
        <span className="max-w-[420px]">{item.text}</span>
        <button
          type="button"
          onClick={finish}
          className="ml-1 text-ink-faint transition-colors hover:text-ink"
          aria-label={t("toast.dismiss")}
        >
          ×
        </button>
      </div>
    </div>
  )
}

/** 轻提示：左下角堆栈。类型决定语义色与停留时长，进度条即倒计时。 */
export function Toast({
  items,
  onDismiss,
}: {
  items: ToastItemData[]
  onDismiss: (id: number) => void
}) {
  if (items.length === 0) return null
  return (
    <div className="pointer-events-none fixed left-5 bottom-24 z-40 flex flex-col items-start gap-2">
      {items.slice(0, 5).map((t) => (
        <ToastRow key={t.id} item={t} onDismiss={onDismiss} />
      ))}
    </div>
  )
}
