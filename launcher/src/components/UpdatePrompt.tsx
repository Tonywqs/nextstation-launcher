import { useState } from "react"
import { Button, Divider, Tag } from "../ui"
import { IconClose, IconRefresh } from "../components/Icons"
import { availableUpdate } from "../data/update"
import { t } from "../i18n"

/**
 * 启动器自身的更新提示（悬浮窗形态）。
 * 只负责显示与回调，检查策略由设置里的三项决定。
 */
export function UpdatePrompt({
  open,
  onDismiss,
  onUpdate,
  onIgnore,
}: {
  open: boolean
  onDismiss: () => void
  onUpdate: () => void
  onIgnore: () => void
}) {
  const [expanded, setExpanded] = useState(false)
  if (!open) return null
  const u = availableUpdate

  return (
    <div className="pointer-events-none fixed right-5 bottom-24 z-40 w-[352px]">
      <div className="pointer-events-auto animate-[ml-pop_.18s_ease-out] rounded-xl border border-line-strong bg-surface-solid shadow-[0_24px_54px_-18px_rgba(0,0,0,0.92)]">
        <div className="flex items-start justify-between gap-3 px-4 pt-3.5">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className="text-[13.5px] text-ink">{t("appUpdate.promptTitle")}</span>
                  <Tag tone="primary">{u.version}</Tag>
            </div>
            <p className="mt-1 text-[11.5px] text-ink-faint">
              {t("appUpdate.promptMeta", { size: u.size, date: u.publishedAt })}
            </p>
          </div>
          <button
            type="button"
            onClick={onDismiss}
            aria-label={t("common.close")}
            className="mt-0.5 shrink-0 rounded-sm p-1 text-ink-faint transition-colors hover:bg-white/5 hover:text-ink"
          >
            <IconClose size={13} />
          </button>
        </div>

        <div className="px-4 pt-2.5">
          <ul className="space-y-1">
            {(expanded ? u.notes : u.notes.slice(0, 2)).map((n) => (
              <li key={n} className="flex gap-1.5 text-[11.5px] leading-relaxed text-ink-dim">
                      <span className="mt-[6px] h-[3px] w-[3px] shrink-0 rounded-xs bg-primary/70" />
                {n}
              </li>
            ))}
          </ul>
          {u.notes.length > 2 && !expanded ? (
            <button
              type="button"
              onClick={() => setExpanded(true)}
              className="mt-1 text-[11px] text-ink-faint transition-colors hover:text-ink-dim"
            >
              {t("appUpdate.expandAll", { count: u.notes.length })}
            </button>
          ) : null}
        </div>

        <Divider className="my-3" />

        <div className="flex items-center gap-2 px-4 pb-3.5">
          <Button variant="primary" size="sm" icon={<IconRefresh size={13} />} onClick={onUpdate}>
            {t("appUpdate.updateRestart")}
          </Button>
          <Button size="sm" onClick={onDismiss}>
            {t("appUpdate.later")}
          </Button>
          <Button variant="link" size="sm" className="ml-auto" onClick={onIgnore}>
            {t("appUpdate.ignore")}
          </Button>
        </div>
      </div>
    </div>
  )
}
