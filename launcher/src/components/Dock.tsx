import type { ReactNode } from "react"
import { t } from "../i18n"
import { useTasks } from "../tasks"

export type TabId = "instances" | "new" | "tasks" | "accounts" | "settings" | "about"

export type Tab = { id: TabId; label: string; icon: ReactNode }

/**
 * 一级导航 Dock：底部居中的圆角矩形胶囊（不是椭圆）。
 * 选中项用铜色文字 + 淡铜底 + 内描边。
 */
export function Dock({
  tabs,
  value,
  onChange,
}: {
  tabs: Tab[]
  value: TabId
  onChange: (id: TabId) => void
}) {
  const activeCount = useTasks().filter(
    (task) => task.state === "running" || task.state === "queued",
  ).length
  return (
    <div className="pointer-events-none fixed inset-x-0 bottom-5 z-30 flex justify-center">
      <nav
        aria-label={t("nav.aria")}
        className="pointer-events-auto flex items-center gap-1 rounded-2xl border border-line bg-surface-solid p-1.5 shadow-[0_20px_44px_-16px_rgba(0,0,0,0.85),0_2px_6px_-2px_rgba(0,0,0,0.6)]"
      >
        {tabs.map((tab) => {
          const active = tab.id === value
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => onChange(tab.id)}
              aria-current={active ? "page" : undefined}
              className={[
                "group relative flex h-9 items-center gap-2 rounded-lg px-3.5 text-[13px] transition-colors duration-150",
                active
                  ? "bg-primary/[0.13] text-primary ring-1 ring-primary/25 ring-inset"
                  : "text-ink-dim hover:bg-white/5 hover:text-ink",
              ].join(" ")}
            >
              <span className="transition-transform duration-150 group-active:scale-92">{tab.icon}</span>
              <span className="font-medium">{tab.label}</span>
              {tab.id === "tasks" && activeCount > 0 ? (
                <span className="tnum min-w-4 rounded-sm bg-primary/20 px-1 text-center text-[10px] leading-4 text-primary">
                  {activeCount > 99 ? "99+" : activeCount}
                </span>
              ) : null}
            </button>
          )
        })}
      </nav>
    </div>
  )
}
