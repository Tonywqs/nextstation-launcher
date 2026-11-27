import type { ReactNode } from "react"
import { t } from "../i18n"

/**
 * 二级导航：贴在页面顶部、滚动吸顶的水平分段条。
 * 与一级 Dock 同族（圆角矩形、铜色点缀），但更轻：无阴影、更矮、字号更小，
 * 激活态只用 2px 铜色短线而不是整块铜底 —— 层级上必须比一级弱。
 */
export function SubDock<T extends string>({
  items,
  value,
  onChange,
  right,
}: {
  items: { value: T; label: ReactNode; count?: ReactNode }[]
  value: T
  onChange: (v: T) => void
  right?: ReactNode
}) {
  return (
    <div className="-mx-1 mb-5 flex flex-wrap items-center justify-between gap-3 px-1 py-2">
      <nav
        aria-label={t("nav.subDock")}
        className="flex items-center gap-0.5 rounded-xl border border-line bg-bg-elev p-1"
      >
        {items.map((it) => {
          const active = it.value === value
          return (
            <button
              key={it.value}
              type="button"
              onClick={() => onChange(it.value)}
              aria-current={active ? "page" : undefined}
              className={[
                "relative flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[12.5px] transition-colors duration-150",
                active ? "text-ink" : "text-ink-dim hover:bg-white/[0.04] hover:text-ink",
              ].join(" ")}
            >
              <span className={active ? "font-medium" : undefined}>{it.label}</span>
              {it.count !== undefined ? (
                <span className="tnum text-[10.5px] text-ink-faint">{it.count}</span>
              ) : null}
              {active ? (
            <span className="absolute inset-x-2.5 -bottom-[5px] h-[2px] rounded-xs bg-primary" />
              ) : null}
            </button>
          )
        })}
      </nav>
      {right ? <div className="flex items-center gap-2">{right}</div> : null}
    </div>
  )
}
