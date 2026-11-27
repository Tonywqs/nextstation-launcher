/** 圆角刻度：与 index.css 的 --radius-* 一一对应，代码里只用这些常量。 */
export const radius = {
  xs: "rounded-xs",
  sm: "rounded-sm",
  md: "rounded-md",
  lg: "rounded-lg",
  xl: "rounded-xl",
  "2xl": "rounded-2xl",
} as const

export type Radius = keyof typeof radius

/** 语义色 → 具体色值。用于需要内联样式的地方（色条、背景 alpha）。 */
export const palette = {
  primary: "#e1876b",
  primaryDim: "#a9654f",
  onPrimary: "#1a0d08",
  secondary: "#6fc3b2",
  gold: "#c98a2e",
  info: "#6fa8c9",
  good: "#7fbf8e",
  bad: "#d97a7a",
  neutral: "#32443e",
} as const

export type Tone = "neutral" | "primary" | "info" | "good" | "gold" | "bad"

export const toneText: Record<Tone, string> = {
  neutral: "text-ink-dim",
  primary: "text-primary",
  info: "text-info",
  good: "text-good",
  gold: "text-gold",
  bad: "text-bad",
}

export const toneBar: Record<Tone, string> = {
  neutral: "transparent",
  primary: palette.primary,
  info: palette.info,
  good: palette.good,
  gold: palette.gold,
  bad: palette.bad,
}

/** 设计系统的宽度/间距节奏，避免页面各自写死。 */
export const layout = {
  pageMax: "max-w-[1160px]",
  pagePad: "px-7 pt-7 pb-36",
  rowH: "h-8",
} as const
