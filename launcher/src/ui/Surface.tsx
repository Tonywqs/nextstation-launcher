import type { ReactNode } from "react"

/** 卡片：页面里的主要容器，圆角 xl。 */
export function Card({
  children,
  className = "",
  padded = false,
}: {
  children: ReactNode
  className?: string
  padded?: boolean
}) {
  return (
    <div className={`rounded-xl border border-line bg-bg-elev ${padded ? "p-4" : ""} ${className}`}>
      {children}
    </div>
  )
}

/** 面板：卡片内部的次级容器，圆角比卡片小 4px。 */
export function Panel({
  children,
  className = "",
  tone = "plain",
}: {
  children: ReactNode
  className?: string
  tone?: "plain" | "sunken"
}) {
  return (
    <div
      className={[
        "rounded-lg border border-line-soft",
        tone === "sunken" ? "bg-bg" : "bg-bg-elev2",
        className,
      ].join(" ")}
    >
      {children}
    </div>
  )
}

/** 小节标题：全站统一的 eyebrow 替代品（不画小标签，只做字重的层级）。 */
export function Section({
  title,
  hint,
  action,
  children,
  className = "",
}: {
  title: ReactNode
  hint?: ReactNode
  action?: ReactNode
  children?: ReactNode
  className?: string
}) {
  return (
    <section className={className}>
      <div className="mb-2.5 flex items-baseline justify-between gap-4">
        <h2 className="text-[12px] font-medium tracking-[0.02em] text-ink-dim">{title}</h2>
        {hint ? <span className="text-[11px] text-ink-faint">{hint}</span> : null}
        {action ? <span className="ml-auto">{action}</span> : null}
      </div>
      {children}
    </section>
  )
}

/** 分隔线。 */
export function Divider({ className = "" }: { className?: string }) {
  return <div className={`h-px w-full bg-line-soft ${className}`} />
}
