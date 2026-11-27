/*
 * DiffTable —— 三向差异表（base / local / target）的界面原型。
 *
 * 为什么留着：按 docs/07 的结论实现——单一滚动容器、一行内三栏、行高固定 32px、
 * 不做三个并排滚动容器。等 P3 接上真实 plan_update 输出的 DiffRow[] 后启用。
 * 当前全项目没有任何地方引用它（2026-11-19 已用 grep 确认），刻意保留，不是垃圾文件。
 */
import { Button } from "../ui"
import { palette } from "../ui/tokens"
import { t } from "../i18n"

type Kind = "same" | "pack" | "user" | "conflict" | "added" | "removed"

type Row =
  | { type: "group"; label: string }
  | { type: "fold"; label: string; count: number }
  | { type: "field"; key: string; base: string; local: string; target: string; kind: Kind; note?: string }

const rows: Row[] = [
  { type: "group", label: "[general]" },
  { type: "field", key: "enabled", base: "true", local: "true", target: "true", kind: "same" },
  {
    type: "field",
    key: "show_hud",
    base: "true",
    local: "false",
    target: "true",
    kind: "user",
    note: "diff.noteUser",
  },
  {
    type: "field",
    key: "hud_scale",
    base: "1.0",
    local: "1.25",
    target: "1.1",
    kind: "conflict",
    note: "diff.noteConflict",
  },
  { type: "field", key: "particle_quality", base: '"high"', local: '"high"', target: '"medium"', kind: "pack" },
  {
    type: "field",
    key: "debug_overlay",
    base: "false",
    local: "true",
    target: "false",
    kind: "user",
    note: "diff.noteRemoved",
  },
  { type: "fold", label: "diff.foldSame", count: 12 },
  { type: "group", label: "[combat]" },
  { type: "field", key: "attack_indicator", base: '"crosshair"', local: '"crosshair"', target: '"ring"', kind: "pack" },
  { type: "field", key: "combo_window_ms", base: "250", local: "250", target: "300", kind: "pack" },
  { type: "field", key: "reach_check", base: "true", local: "true", target: "true", kind: "same" },
  {
    type: "field",
    key: "auto_block",
    base: "false",
    local: "false",
    target: "true",
    kind: "added",
    note: "diff.noteAdded",
  },
  { type: "fold", label: "diff.foldSame", count: 31 },
]

const tone: Record<Kind, { bar: string; bg: string; strong: string }> = {
  same: { bar: "transparent", bg: "transparent", strong: "text-ink-faint" },
  pack: { bar: palette.info, bg: "rgba(111,168,201,0.07)", strong: "text-ink" },
  user: { bar: palette.good, bg: "rgba(127,191,142,0.07)", strong: "text-ink" },
  conflict: { bar: palette.primary, bg: "rgba(225,135,107,0.1)", strong: "text-ink" },
  added: { bar: palette.info, bg: "rgba(111,168,201,0.07)", strong: "text-ink" },
  removed: { bar: palette.bad, bg: "rgba(217,122,122,0.07)", strong: "text-ink-dim" },
}

const legend = [
  { c: palette.info, text: "diff.legendPack" },
  { c: palette.good, text: "diff.legendUser" },
  { c: palette.primary, text: "diff.legendConflict" },
] as const

const grid = "grid grid-cols-[minmax(180px,240px)_1fr_1fr_1fr_92px]"

/** 三向差异表：键 / 标准旧版 / 我的当前 / 目标版。整表共用一个滚动容器。 */
export function DiffTable({ onBack }: { onBack: () => void }) {
  return (
    <>
      <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <Button size="sm" variant="ghost" onClick={onBack}>
            ← {t("common.back")}
          </Button>
          <span className="font-mono text-[12.5px] text-ink">config/bettercombat-client.json</span>
          <span className="text-[11px] text-ink-faint">
            {t("diff.keyCount", { count: 47 })}
          </span>
        </div>
        <div className="flex items-center gap-3.5">
          {legend.map((l) => (
            <span key={l.text} className="flex items-center gap-1.5 text-[11px] text-ink-dim">
              <span className="h-3.5 w-[3px] rounded-xs" style={{ backgroundColor: l.c }} />
              {t(l.text)}
            </span>
          ))}
        </div>
      </div>

      <div className="overflow-hidden rounded-xl border border-line bg-bg-elev">
        <div
          className={`${grid} border-b border-l-2 border-line border-l-transparent bg-bg px-3 py-2 text-[11px] text-ink-faint`}
        >
          <span>{t("diff.colKey")}</span>
          <span>{t("diff.colBase", { version: "v60" })}</span>
          <span>{t("diff.colLocal")}</span>
          <span>{t("diff.colTarget", { version: "v61" })}</span>
          <span />
        </div>

        {rows.map((r, i) => {
          if (r.type === "group") {
            return (
              <div key={i} className="border-l-2 border-l-transparent bg-bg/50 px-3 py-1.5">
                <span className="font-mono text-[11.5px] text-ink-dim">{r.label}</span>
              </div>
            )
          }

          if (r.type === "fold") {
            return (
              <div key={i} className="border-l-2 border-l-transparent px-3 py-1.5 pl-[26px]">
                <button
                  type="button"
                  className="text-[11.5px] text-ink-faint transition-colors hover:text-ink-dim"
                >
                  ⋯ {t(r.label, { count: r.count })}
                </button>
              </div>
            )
          }

          const tk = tone[r.kind]
          return (
            <div key={i}>
              <div
                className={`${grid} h-8 items-center px-3 transition-colors hover:bg-white/[0.02]`}
                style={{ backgroundColor: tk.bg, borderLeft: `2px solid ${tk.bar}` }}
              >
                <span className="truncate font-mono text-[12px] text-ink-dim">{r.key}</span>
                <span className={`truncate font-mono text-[12px] ${tk.strong}`}>{r.base}</span>
                <span className={`truncate font-mono text-[12px] ${tk.strong}`}>{r.local}</span>
                <span className={`truncate font-mono text-[12px] ${tk.strong}`}>{r.target}</span>
                <span className="flex justify-end gap-1">
                  {r.kind === "conflict" ? (
                    <>
                      <Button
                        size="xs"
                        className="border-primary/45 px-1.5 text-[10.5px] text-primary hover:bg-primary/15"
                      >
                        {t("diff.pickMine")}
                      </Button>
                      <Button size="xs" className="px-1.5 text-[10.5px]">
                        {t("diff.pickTarget")}
                      </Button>
                    </>
                  ) : null}
                </span>
              </div>

              {r.note ? (
                <div
                  className="border-l-2 border-l-transparent py-[3px] pr-3 pl-[26px]"
                  style={{ backgroundColor: tk.bg }}
                >
                  <p className="text-[11px] leading-relaxed text-ink-dim">{t(r.note)}</p>
                </div>
              ) : null}
            </div>
          )
        })}
      </div>

      <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
        <p className="text-[11.5px] text-ink-faint">
          {t("diff.summary", { conflicts: 1, mine: 2 })}
        </p>
        <div className="flex gap-2">
          <Button size="sm">{t("diff.keepMineAll")}</Button>
          <Button size="sm" variant="primary">
            {t("diff.applyContinue")}
          </Button>
        </div>
      </div>
    </>
  )
}
