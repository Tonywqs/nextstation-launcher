import { useLayoutEffect, useState } from "react"
import type { ReactNode } from "react"
import { createPortal } from "react-dom"

/** 页面标题区：所有一级/二级页面共用一个头。 */
export function PageHeader({
  title,
  meta,
  actions,
  back,
}: {
  title: ReactNode
  meta?: ReactNode
  actions?: ReactNode
  back?: ReactNode
}) {
  return (
    <div className="mb-6 flex items-end justify-between gap-4">
      <div className="min-w-0">
        {back ? <div className="mb-2">{back}</div> : null}
        <div className="flex items-center gap-2.5">
          <h1 className="truncate text-[22px] leading-tight font-semibold tracking-[-0.015em] text-ink">
            {title}
          </h1>
        </div>
        {meta ? <div className="mt-1.5 text-[13px] text-ink-dim">{meta}</div> : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-2">{actions}</div> : null}
    </div>
  )
}

/**
 * 页头槽：把标题与二级页签渲染到滚动容器外面（App 里的 `#page-chrome`）。
 *
 * 为什么用 portal 而不是 sticky：sticky 的页头必须盖住滚动内容，就只能是实色底；
 * 而设计要的是透明页头（玻璃透上来）。把页头挪出滚动区之后，内容根本滚不到它下面，
 * 透明与「不透内容」才能同时成立。
 *
 * 使用 `useLayoutEffect` 取槽位，保证首帧绘制前就完成挂载，不会闪一下空白。
 */
export function PageChrome({ children }: { children: ReactNode }) {
  const [host, setHost] = useState<HTMLElement | null>(null)

  useLayoutEffect(() => {
    setHost(document.getElementById("page-chrome"))
  }, [])

  return host ? createPortal(children, host) : null
}

/** 工具条：搜索 + 过滤 + 右侧动作，横向节奏统一。 */
export function Toolbar({ left, right }: { left?: ReactNode; right?: ReactNode }) {
  return (
    <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
      <div className="flex flex-wrap items-center gap-2">{left}</div>
      <div className="flex items-center gap-2">{right}</div>
    </div>
  )
}

/** 空状态：所有列表在没数据时都用它，不各写一套。 */
export function EmptyState({
  title,
  desc,
  action,
}: {
  title: ReactNode
  desc?: ReactNode
  action?: ReactNode
}) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 rounded-xl border border-dashed border-line px-6 py-12 text-center">
      <p className="text-[13.5px] text-ink">{title}</p>
      {desc ? <p className="max-w-[380px] text-[12px] leading-relaxed text-ink-faint">{desc}</p> : null}
      {action ? <div className="mt-1.5">{action}</div> : null}
    </div>
  )
}

/** 指标条：等宽分格 + 竖分隔线，页面底部概览用。 */
export function StatStrip({
  items,
}: {
  items: { label: ReactNode; value: ReactNode; hint?: ReactNode }[]
}) {
  return (
    <div className="grid overflow-hidden rounded-xl border border-line bg-bg-elev" style={{ gridTemplateColumns: `repeat(${items.length}, minmax(0, 1fr))` }}>
      {items.map((it, i) => (
        <div
          key={i}
          className={`px-4 py-3 ${i > 0 ? "border-l border-line-soft" : ""}`}
        >
          <div className="text-[11px] text-ink-faint">{it.label}</div>
          <div className="mt-1 flex items-baseline gap-2">
            <span className="tnum text-[15px] text-ink">{it.value}</span>
            {it.hint ? <span className="text-[11px] text-ink-faint">{it.hint}</span> : null}
          </div>
        </div>
      ))}
    </div>
  )
}
