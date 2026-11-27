import type { ReactNode } from "react"
import { Tag } from "../ui"
import type { Tone } from "../ui/tokens"

/** 有品牌色的来源。色值取自两家站点自己：Modrinth 首页主绿 #1cd96a，CurseForge 官方品牌橙 #f16436。 */
const BRANDS = {
  curseforge: { label: "CurseForge", color: "#f16436" },
  modrinth: { label: "Modrinth", color: "#1cd96a" },
} as const

export type SourceId = keyof typeof BRANDS

/** 把数据里的 provider 文本（CurseForge / Modrinth，大小写不定）换成 id。 */
export const sourceOf = (provider?: string | null): SourceId | null => {
  const k = (provider || "").trim().toLowerCase()
  if (k === "curseforge" || k === "modrinth") return k
  return null
}

/**
 * 信息胶囊：一行里并列展示若干个事实时用它（Minecraft 版本、加载器、模组数、体积、日期、来源…）。
 * 形状来自 Tag（h-5、圆角 sm、描边 + 极淡底），全站只有这一个胶囊组件，差别只在文本与颜色：
 * - 普通事实：直接放 children，颜色走 tone（中性 / good / primary …）；
 * - 来源：传 source，文本与品牌色由组件自己给，不写 children。
 */
export function InfoPill({
  children,
  tone = "neutral",
  color,
  source,
  dot = false,
  mono = false,
  className = "",
}: {
  children?: ReactNode
  tone?: Tone
  /** 自定义颜色（十六进制），传了就不再走语义 tone。 */
  color?: string
  /** 来源：文本与品牌色由组件决定，此时 children / color 不生效。 */
  source?: SourceId
  /** 文字前的 5px 方点，颜色跟随文字色。 */
  dot?: boolean
  /** 等宽字体，用于版本号、文件名、哈希。 */
  mono?: boolean
  className?: string
}) {
  const brand = source ? BRANDS[source] : null
  return (
    <Tag
      tone={tone}
      color={brand ? brand.color : color}
      className={["tnum", mono ? "font-mono" : "", className].filter(Boolean).join(" ")}
    >
      {dot ? <span className="mr-1 h-[5px] w-[5px] shrink-0 rounded-[1px] bg-current" /> : null}
      {brand ? brand.label : children}
    </Tag>
  )
}
