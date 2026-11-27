import type { ButtonSize } from "./Button"
import { Button, IconButton } from "./Button"
import { Menu } from "./Overlay"
import { IconArrowDown, IconArrowUp, IconChevron, IconSort } from "../components/Icons"
import { t } from "../i18n"

export type SortDir = "asc" | "desc"

/** 各字段的天然方向：时间类默认从新到旧，名称/体积默认从小到大。 */
export function naturalDir(key: string): SortDir {
  return key === "recent" || key === "added" ? "desc" : "asc"
}

/**
 * 排序控件：实例列表、内容页各分类共用同一个。
 * 只负责「选哪个口径 + 升序还是降序」，排序本身由调用方做（各页可排字段不一样）。
 */
export function SortMenu<T extends string>({
  value,
  options,
  onChange,
  dir,
  onDirChange,
  size = "md",
  align = "left",
}: {
  value: T
  options: { value: T; label: string }[]
  onChange: (v: T) => void
  dir: SortDir
  onDirChange: (d: SortDir) => void
  size?: ButtonSize
  align?: "left" | "right"
}) {
  const current = options.find((o) => o.value === value)?.label ?? options[0]?.label ?? ""
  const desc = dir === "desc"
  return (
    <div className="flex items-center gap-1">
      <Menu
        align={align}
        trigger={
          <Button
            size={size}
            variant="secondary"
            icon={<IconSort size={14} />}
            iconRight={<IconChevron size={12} className="-rotate-90" />}
          >
            {current}
          </Button>
        }
        items={options.map((o) => ({ label: o.label, onSelect: () => onChange(o.value) }))}
      />
      <IconButton
        label={desc ? t("sort.descToggle") : t("sort.ascToggle")}
        variant="secondary"
        size="icon"
        icon={desc ? <IconArrowDown size={14} /> : <IconArrowUp size={14} />}
        onClick={() => onDirChange(desc ? "asc" : "desc")}
      />
    </div>
  )
}
