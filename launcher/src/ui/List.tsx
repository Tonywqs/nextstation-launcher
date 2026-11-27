import type { KeyboardEvent, ReactNode } from "react"

/** 列表行：内容页、日志页、版本行共用。 */
export function ListRow({
  leading,
  title,
  subtitle,
  meta,
  trailing,
  active = false,
  /** 行上沿画一条分隔线。列表行要在运行时重排（排序、筛选）时必须用这个，
   *  不要用父容器的 divide-y —— 兄弟选择器在节点换位的一瞬间可能先用 currentColor 画一帧，
   *  屏幕上就是一条近白色的亮线，一直留到下次重绘。 */
  separated = false,
  size = "md",
  onClick,
  onRowClick,
}: {
  leading?: ReactNode
  title: ReactNode
  subtitle?: ReactNode
  meta?: ReactNode
  trailing?: ReactNode
  active?: boolean
  separated?: boolean
  /** `lg` 给下载列表这类带图标的行加高、加字号。 */
  size?: "md" | "lg"
  onClick?: () => void
  /** 整行可点的另一种写法：行本身是 div + role="button"，行里还能放按钮。
   *  行里有按钮时必须用它，不能用 onClick —— button 里再套 button 是无效 HTML。 */
  onRowClick?: () => void
}) {
  const Wrapper = onClick ? "button" : "div"
  const sizing =
    size === "lg"
      ? {
          row: "gap-3.5 px-4 py-3",
          title: "text-[14.5px]",
          subtitle: "mt-1 text-[12.5px]",
        }
      : {
          row: "gap-3 px-3 py-2",
          title: "text-[13px]",
          subtitle: "mt-0.5 text-[11.5px]",
        }
  const rowProps = onClick
    ? { type: "button" as const, onClick }
    : onRowClick
      ? {
          role: "button" as const,
          tabIndex: 0,
          onClick: onRowClick,
          onKeyDown: (e: KeyboardEvent) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault()
              onRowClick()
            }
          },
        }
      : {}
  return (
    <Wrapper
      {...rowProps}
      className={[
        "flex w-full items-center text-left transition-colors duration-150",
        sizing.row,
        separated ? "border-t border-line-soft" : "",
        onClick || onRowClick ? "cursor-pointer hover:bg-white/[0.03]" : "",
        active ? "bg-white/[0.03]" : "",
      ].join(" ")}
    >
      {leading ? <div className="shrink-0">{leading}</div> : null}
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className={`truncate text-ink ${sizing.title}`}>{title}</span>
          {meta}
        </div>
        {subtitle ? (
          <div className={`truncate text-ink-faint ${sizing.subtitle}`}>{subtitle}</div>
        ) : null}
      </div>
      {trailing ? <div className="flex shrink-0 items-center gap-2">{trailing}</div> : null}
    </Wrapper>
  )
}

/**
 * 键值对：详情页与关于页的通用信息呈现。
 * 默认单行截断；值是多个胶囊这类会换行的内容时传 wrap，允许换行并保持右对齐。
 */
export function KeyValue({ k, v, wrap }: { k: ReactNode; v: ReactNode; wrap?: boolean }) {
  return (
    <div
      className={
        "flex justify-between gap-6 py-1.5 " + (wrap ? "items-start" : "items-baseline")
      }
    >
      <span className="shrink-0 text-[12px] text-ink-faint">{k}</span>
      <span
        className={
          "text-right text-[12.5px] text-ink " +
          (wrap ? "flex min-w-0 flex-1 flex-wrap items-center justify-end gap-1" : "truncate")
        }
      >
        {v}
      </span>
    </div>
  )
}
