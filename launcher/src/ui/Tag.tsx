import type { ReactNode } from "react"
import { palette, type Tone } from "./tokens"

const tones: Record<Tone, string> = {
  neutral: "border-line text-ink-dim",
  primary: "border-primary/35 text-primary bg-primary/[0.07]",
  info: "border-info/35 text-info bg-info/[0.07]",
  good: "border-good/35 text-good bg-good/[0.07]",
  gold: "border-gold/35 text-gold bg-gold/[0.07]",
  bad: "border-bad/35 text-bad bg-bad/[0.07]",
}

/** 标签 / 徽章：全站共用一个实现，圆角统一取 sm。 */
export function Tag({
  children,
  tone = "neutral",
  color,
  className = "",
}: {
  children: ReactNode
  tone?: Tone
  /** 指定品牌色（十六进制）时用内联色，边界与底色按同一色的 35% / 7% 生成，语义 tone 失效。 */
  color?: string
  className?: string
}) {
  return (
    <span
      style={color ? { color, borderColor: color + "59", backgroundColor: color + "12" } : undefined}
      className={[
        "inline-flex h-5 shrink-0 items-center rounded-sm border px-1.5 text-[10.5px] leading-none",
        color ? "" : tones[tone],
        className,
      ].join(" ")}
    >
      {children}
    </span>
  )
}

/** 状态色条：代替圆形状态点（设计系统内不出现椭圆）。 */
export function Bar({ tone = "neutral", height = 12 }: { tone?: Tone; height?: number }) {
  const color =
    tone === "good"
      ? palette.good
      : tone === "primary"
        ? palette.primary
        : tone === "gold"
          ? palette.gold
          : tone === "info"
            ? palette.info
            : tone === "bad"
              ? palette.bad
              : palette.neutral
  return <span className="inline-block w-[3px] rounded-xs" style={{ height, backgroundColor: color }} />
}

/** 数量角标：用于页签、折叠标题右侧。 */
export function Counter({ children, tone = "neutral" }: { children: ReactNode; tone?: "neutral" | "primary" }) {
  return (
    <span
      className={[
        "tnum inline-flex h-[18px] min-w-[18px] items-center justify-center rounded-xs px-1 text-[10.5px]",
        tone === "primary" ? "bg-primary/15 text-primary" : "bg-white/6 text-ink-faint",
      ].join(" ")}
    >
      {children}
    </span>
  )
}
