import { useEffect, useRef, useState } from "react"
import type { InputHTMLAttributes, KeyboardEventHandler, ReactNode } from "react"
import { createPortal } from "react-dom"
import { IconChevron } from "../components/Icons"
import { useEscape } from "./useEscape"

const shell =
    "flex items-center gap-2 rounded-md border border-line bg-bg px-2.5 transition-colors duration-150 focus-within:border-primary/55"

/** 单行输入框。 */
export function Input({
  className = "",
  ...rest
}: InputHTMLAttributes<HTMLInputElement>) {
  return (
    <div className={`${shell} h-8 ${className}`}>
      <input
        {...rest}
        className="w-full bg-transparent text-[13px] text-ink placeholder:text-ink-faint focus:outline-none"
      />
    </div>
  )
}

/** 搜索框：输入框的可复用变体。 */
export function SearchInput({
  placeholder,
  value,
  onChange,
  onKeyDown,
  className = "",
}: {
  placeholder: string
  value?: string
  onChange?: (v: string) => void
  onKeyDown?: KeyboardEventHandler<HTMLInputElement>
  className?: string
}) {
  return (
    <div className={`${shell} h-8 ${className}`}>
      <svg
        width="14"
        height="14"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        aria-hidden="true"
        className="shrink-0 text-ink-faint"
      >
        <circle cx="11" cy="11" r="6.2" />
        <path d="m15.6 15.6 3.4 3.4" />
      </svg>
      <input
        value={value}
        onChange={(e) => onChange?.(e.target.value)}
        onKeyDown={onKeyDown}
        className="w-full bg-transparent text-[13px] text-ink placeholder:text-ink-faint focus:outline-none"
        placeholder={placeholder}
      />
    </div>
  )
}

/** 下拉选择：自绘 listbox，面板样式与 Menu 一致（全站下拉只有这一种形态）。
 *  不用原生 select：系统弹出层会脱离设计系统（白底、系统蓝高亮、行高与字号不可控）。
 *  面板走 portal + fixed 定位，父容器的 overflow-hidden 裁不到它。 */
export function Select({
  value,
  onChange,
  options,
  className = "",
}: {
  value: string
  onChange: (v: string) => void
  options: { value: string; label: ReactNode }[]
  className?: string
}) {
  const [open, setOpen] = useState(false)
  const [pos, setPos] = useState<{ left: number; top: number; width: number }>({ left: 0, top: 0, width: 0 })
  const rootRef = useRef<HTMLDivElement>(null)
  const panelRef = useRef<HTMLDivElement>(null)
  const current = options.find((o) => o.value === value) ?? options[0]
  /** 自绘滚动条：Windows 上的 Chromium 用覆盖式滚动条，静止时不显示、也不好抓，
   *  所以面板里的滚动条由我们自己画（原生条隐藏），高度与位置跟着 scrollTop 算。 */
  const [bar, setBar] = useState<{ h: number; y: number } | null>(null)
  const measure = () => {
    const el = panelRef.current
    if (!el) return
    const { scrollTop, clientHeight, scrollHeight } = el
    if (scrollHeight <= clientHeight + 1) {
      setBar(null)
      return
    }
    const h = Math.max(28, Math.round((clientHeight / scrollHeight) * clientHeight))
    const track = clientHeight - h - 8
    const y = Math.round((scrollTop / (scrollHeight - clientHeight)) * track)
    setBar({ h, y })
  }
  useEffect(() => {
    if (!open) {
      setBar(null)
      return
    }
    const id = requestAnimationFrame(measure)
    return () => cancelAnimationFrame(id)
  }, [open, options.length])

  useEffect(() => {
    if (!open) return
    const el = rootRef.current
    if (el) {
      const r = el.getBoundingClientRect()
      const width = Math.max(r.width, 168)
      setPos({
        left: Math.max(8, Math.min(r.left, window.innerWidth - width - 8)),
        top: r.bottom + 6,
        width: r.width,
      })
    }
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node
      if (rootRef.current?.contains(t) || panelRef.current?.contains(t)) return
      setOpen(false)
    }
    const close = () => setOpen(false)
    // 面板自己是滚动容器：在面板内部滚轮 / 拖滚动条时，scroll 事件会以 capture 阶段经过 window。
    // 早期写法直接关面板，表现为「一滚列表就消失、滚动条根本抓不住」。这里放过面板内部的滚动。
    const onScroll = (e: Event) => {
      const t = e.target as Node | null
      if (t && panelRef.current?.contains(t)) return
      setOpen(false)
    }
    document.addEventListener("mousedown", onDown)
    window.addEventListener("resize", close)
    window.addEventListener("scroll", onScroll, true)
    return () => {
      document.removeEventListener("mousedown", onDown)
      window.removeEventListener("resize", close)
      window.removeEventListener("scroll", onScroll, true)
    }
  }, [open])

  const idx = Math.max(0, options.findIndex((o) => o.value === value))
  const step = (delta: number) => {
    const next = options[(idx + delta + options.length) % options.length]
    if (next) onChange(next.value)
  }

  useEscape(
    () => {
      setOpen(false)
      return true
    },
    { priority: 90, enabled: open },
  )

  return (
    <div ref={rootRef} className={"relative inline-flex " + className}>
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault()
            if (!open) setOpen(true)
            else step(e.key === "ArrowDown" ? 1 : -1)
          }
        }}
        className="inline-flex h-8 w-[132px] items-center rounded-md border border-line bg-bg-elev2 pl-2.5 pr-2 text-left text-[12.5px] text-ink transition-colors duration-150 hover:border-line-strong"
      >
        <span className="truncate">{current?.label ?? ""}</span>
        <IconChevron
          size={13}
          className={
            "ml-auto shrink-0 text-ink-faint transition-transform duration-150 " +
            (open ? "rotate-180" : "")
          }
        />
      </button>
      {open
        ? createPortal(
            <div
              className="z-[60] animate-[ml-pop_.14s_ease-out] rounded-lg border border-line-strong bg-surface-solid shadow-[0_18px_40px_-14px_rgba(0,0,0,0.9)]"
              style={{ position: "fixed", left: pos.left, top: pos.top, minWidth: Math.max(pos.width, 168) }}
            >
              <div
                ref={panelRef}
                role="listbox"
                onScroll={measure}
                className="ml-scroll-none max-h-[320px] overflow-y-auto overscroll-contain rounded-lg"
              >
                <div className="py-1">
                  {options.map((o) => (
                    <button
                      key={o.value}
                      type="button"
                      role="option"
                      aria-selected={o.value === value}
                      onClick={() => {
                        onChange(o.value)
                        setOpen(false)
                      }}
                      className={[
                        "block w-full px-3 py-1.5 text-left text-[12.5px] transition-colors duration-100 hover:bg-white/6",
                        o.value === value ? "text-ink" : "text-ink-dim hover:text-ink",
                      ].join(" ")}
                    >
                      {o.label}
                    </button>
                  ))}
                </div>
              </div>
              {bar ? (
                <div
                  className="pointer-events-none absolute right-[3px] w-1.5 rounded-[3px] bg-line-strong"
                  style={{ top: bar.y + 4, height: bar.h }}
                />
              ) : null}
            </div>,
            document.body,
          )
        : null}
    </div>
  )
}

/** 开关：轨道与滑块都是圆角矩形，滑块圆角比轨道小 2px。 */
export function Switch({
  checked,
  onChange,
  label,
  disabled,
}: {
  checked: boolean
  onChange: (v: boolean) => void
  label: string
  disabled?: boolean
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={[
        "relative inline-flex h-5 w-9 shrink-0 items-center rounded-sm p-[2px] transition-colors duration-150",
        "disabled:cursor-not-allowed disabled:opacity-45",
          checked ? "bg-primary" : "bg-line hover:bg-line-strong",
      ].join(" ")}
    >
      <span
        className={[
          "h-4 w-4 rounded-xs bg-bg transition-transform duration-150 ease-[var(--ease-ui)]",
          checked ? "translate-x-4" : "translate-x-0",
        ].join(" ")}
      />
    </button>
  )
}

/** 复选框：方形，与开关同族的视觉语言。 */
export function Checkbox({
  checked,
  onChange,
  label,
}: {
  checked: boolean
  onChange: (v: boolean) => void
  label: string
}) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={[
        "inline-flex h-[17px] w-[17px] shrink-0 items-center justify-center rounded-xs border transition-colors duration-150",
        checked ? "border-primary bg-primary text-on-primary" : "border-line-strong bg-transparent hover:border-ink-faint/50",
      ].join(" ")}
    >
      {checked ? (
        <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <path d="m4 12.5 5 5L20 6.5" />
        </svg>
      ) : null}
    </button>
  )
}

/** 单选组：圆角方形选框，选中态用内嵌小方块（设计系统内不出现椭圆）。 */
export function RadioGroup<T extends string>({
  value,
  onChange,
  options,
  columns = 1,
}: {
  value: T
  onChange: (v: T) => void
  options: { value: T; label: ReactNode; desc?: ReactNode }[]
  columns?: 1 | 2
}) {
  return (
    <div role="radiogroup" className={columns === 2 ? "grid grid-cols-2 gap-1.5" : "space-y-1"}>
      {options.map((o) => {
        const active = o.value === value
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(o.value)}
            className={[
              "flex w-full items-start gap-2.5 rounded-md border px-2.5 py-2 text-left transition-colors duration-150",
        active ? "border-primary/40 bg-primary/[0.06]" : "border-transparent hover:bg-white/[0.03]",
            ].join(" ")}
          >
            <span
              className={[
                "mt-[1px] flex h-[15px] w-[15px] shrink-0 items-center justify-center rounded-xs border transition-colors duration-150",
          active ? "border-primary" : "border-line-strong",
              ].join(" ")}
            >
            {active ? <span className="h-[7px] w-[7px] rounded-xs bg-primary" /> : null}
            </span>
            <span className="block min-w-0 flex-1">
              <span
                className={[
                  "block text-[12.5px] leading-snug",
                  active ? "text-ink" : "text-ink-dim",
                ].join(" ")}
              >
                {o.label}
              </span>
              {o.desc ? <span className="mt-1 block text-[11px] leading-relaxed text-ink-faint">{o.desc}</span> : null}
            </span>
          </button>
        )
      })}
    </div>
  )
}

/** 设置行：左标题 + 说明，右控件。设置页、详情页统一用它。 */
export function FieldRow({
  label,
  desc,
  control,
}: {
  label: ReactNode
  desc?: ReactNode
  control: ReactNode
}) {
  return (
    <div className="flex items-center justify-between gap-6 px-4 py-2.5">
      <div className="min-w-0">
        <div className="text-[13px] text-ink">{label}</div>
        {desc ? <div className="mt-0.5 text-[11.5px] leading-relaxed text-ink-faint">{desc}</div> : null}
      </div>
      <div className="shrink-0">{control}</div>
    </div>
  )
}

/** 滑杆：用于连续量（透明度、缩放等），轨道与滑块都走令牌。 */
export function Slider({
  value,
  onChange,
  min = 0,
  max = 100,
  step = 1,
  label,
}: {
  value: number
  onChange: (v: number) => void
  min?: number
  max?: number
  step?: number
  label: string
}) {
  return (
    <div className="flex items-center gap-2.5">
      <input
        type="range"
        aria-label={label}
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="h-6 w-44 appearance-none bg-transparent [&::-webkit-slider-runnable-track]:h-1.5 [&::-webkit-slider-runnable-track]:rounded-xs [&::-webkit-slider-runnable-track]:bg-line-strong [&::-webkit-slider-thumb]:-mt-[3px] [&::-webkit-slider-thumb]:h-3 [&::-webkit-slider-thumb]:w-3 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-[2px] [&::-webkit-slider-thumb]:bg-primary"
      />
      <span className="tnum w-9 text-right text-[12px] text-ink-dim">{value}%</span>
    </div>
  )
}
