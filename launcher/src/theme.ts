export type ThemeMode = "dark" | "light" | "custom"

export const FACTORY_THEMES: Record<ThemeMode, { ink: string; accent: string }> = {
  dark: { ink: "#081e36", accent: "#1387c0" },
  light: { ink: "#faedd1", accent: "#1387c0" },
  custom: { ink: "#0e1a16", accent: "#e1876b" },
}

/** 语义色固定：红 / 绿 / 黄，不参与主题派生。
 *  浅色底上绿色需要压暗一档，否则对比不足（#30a46c 在米白上发灰）。 */
export const SEMANTIC = {
  danger: "#e5484d",
  success: "#30a46c",
  successOnLight: "#1e7a46",
  warning: "#c98a2e",
} as const

export const DEFAULT_WINDOW_TRANSPARENCY = 10
export const DEFAULT_PANEL_TRANSPARENCY = 100

const isTauri = () => "__TAURI_INTERNALS__" in window
const clamp = (t: number) => Math.max(0, Math.min(100, Math.round(t)))
const clamp01 = (x: number) => Math.max(0, Math.min(1, x))

type RGB = [number, number, number]
type LCH = { l: number; c: number; h: number }

const hexToRgb = (hex: string): RGB => {
  const h = hex.replace("#", "")
  const v = h.length === 3 ? h.split("").map((c) => c + c).join("") : h
  const n = parseInt(v, 16)
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255]
}

const srgbToLinear = (c: number) => {
  const x = c / 255
  return x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4)
}

const linearToSrgb = (c: number) => {
  const x = clamp01(c)
  return x <= 0.0031308 ? x * 12.92 : 1.055 * Math.pow(x, 1 / 2.4) - 0.055
}

const rgbToOklab = ([r, g, b]: RGB): [number, number, number] => {
  const R = srgbToLinear(r)
  const G = srgbToLinear(g)
  const B = srgbToLinear(b)
  const l = Math.cbrt(0.4122214708 * R + 0.5363325363 * G + 0.0514459929 * B)
  const m = Math.cbrt(0.2119034982 * R + 0.6806995451 * G + 0.1073969566 * B)
  const s = Math.cbrt(0.0883024619 * R + 0.2817188376 * G + 0.6299787005 * B)
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ]
}

const oklabToRgb = ([L, a, b]: [number, number, number]): RGB => {
  const l_ = L + 0.3963377774 * a + 0.2158037573 * b
  const m_ = L - 0.1055613458 * a - 0.0638541728 * b
  const s_ = L - 0.0894841775 * a - 1.291485548 * b
  const l = l_ ** 3
  const m = m_ ** 3
  const s = s_ ** 3
  const R = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s
  const G = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s
  const B = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s
  return [
    Math.round(linearToSrgb(R) * 255),
    Math.round(linearToSrgb(G) * 255),
    Math.round(linearToSrgb(B) * 255),
  ]
}

const rgbToHex = ([r, g, b]: RGB) =>
  "#" + [r, g, b].map((x) => x.toString(16).padStart(2, "0")).join("")

const hexToLch = (hex: string): LCH => {
  const [L, a, b] = rgbToOklab(hexToRgb(hex))
  return {
    l: L,
    c: Math.hypot(a, b),
    h: ((Math.atan2(b, a) * 180) / Math.PI + 360) % 360,
  }
}

const lchToHex = (l: number, c: number, h: number) =>
  rgbToHex(
    oklabToRgb([
      clamp01(l),
      Math.max(0, c) * Math.cos((h * Math.PI) / 180),
      Math.max(0, c) * Math.sin((h * Math.PI) / 180),
    ]),
  )

export type Palette = {
  layout: "dark" | "light"
  bg: string
  surface1: string
  surface2: string
  surface3: string
  lineSoft: string
  line: string
  lineStrong: string
  text1: string
  text2: string
  text3: string
  primary: string
  primaryDim: string
  onPrimary: string
  secondary: string
  info: string
  warning: string
  success: string
  danger: string
}

const layoutOf = (ink: string): "dark" | "light" => (hexToLch(ink).l > 0.6 ? "light" : "dark")

export function buildPalette(mode: ThemeMode, inkHex: string, accentHex: string): Palette {
  const layout = mode === "light" ? "light" : mode === "dark" ? "dark" : layoutOf(inkHex)
  const ink = hexToLch(inkHex)
  const acc = hexToLch(accentHex)
  const dir = layout === "dark" ? 1 : -1
  const surfaceSteps = layout === "dark" ? [0.04, 0.07, 0.105] : [0.05, 0.085, 0.125]
  const lineSteps = layout === "dark" ? [0.1, 0.135, 0.19] : [0.11, 0.145, 0.2]
  const step = (dl: number) => lchToHex(ink.l + dir * dl, ink.c, ink.h)
  const text = (l: number) => lchToHex(l, Math.min(ink.c, 0.02), ink.h)
  const accentAt = (dl: number, hueShift = 0) =>
    lchToHex(acc.l + dl, acc.c, (acc.h + hueShift + 360) % 360)

  return {
    layout,
    bg: inkHex,
    surface1: step(surfaceSteps[0]),
    surface2: step(surfaceSteps[1]),
    surface3: step(surfaceSteps[2]),
    lineSoft: step(lineSteps[0]),
    line: step(lineSteps[1]),
    lineStrong: step(lineSteps[2]),
    text1: layout === "dark" ? text(0.93) : text(0.2),
    text2: layout === "dark" ? text(0.78) : text(0.32),
    text3: layout === "dark" ? text(0.66) : text(0.4),
    primary: accentHex,
    primaryDim: accentAt(-0.1),
    onPrimary: acc.l < 0.7 ? "#ffffff" : text(0.16),
    secondary: accentAt(0.12, 18),
    info: accentAt(-0.02, -8),
    warning: SEMANTIC.warning,
    success: layout === "light" ? SEMANTIC.successOnLight : SEMANTIC.success,
    danger: SEMANTIC.danger,
  }
}

let currentPalette = buildPalette("light", FACTORY_THEMES.light.ink, FACTORY_THEMES.light.accent)
let panelTransparency = DEFAULT_PANEL_TRANSPARENCY
let windowTransparency = DEFAULT_WINDOW_TRANSPARENCY

const rgba = (hex: string, a: number) => {
  const [r, g, b] = hexToRgb(hex)
  return `rgba(${r}, ${g}, ${b}, ${(a / 255).toFixed(3)})`
}

const alpha = (base: number, k: number, t: number) =>
  Math.round(Math.max(70, Math.min(255, base - t * k)))

function applyPanelAlpha() {
  const s = document.documentElement.style
  const t = panelTransparency
  s.setProperty("--color-bg", rgba(currentPalette.bg, alpha(255, 1.0, t)))
  s.setProperty("--color-bg-elev", rgba(currentPalette.surface1, alpha(252, 1.35, t)))
  s.setProperty("--color-bg-elev2", rgba(currentPalette.surface2, alpha(252, 1.35, t)))
  s.setProperty("--color-bg-elev3", rgba(currentPalette.surface3, alpha(252, 1.2, t)))
  // 浮层（下拉 / 菜单 / 提示）用实色，避免透出底层文字。
  s.setProperty("--color-surface-solid", currentPalette.surface3)
}

/** 0 档叠 60% 底色实色，30 及以上不叠；0–30 之间线性。 */
function applyWindowTint() {
  const a = windowTransparency >= 30 ? 0 : ((30 - windowTransparency) / 30) * 0.6
  const [r, g, b] = hexToRgb(currentPalette.bg)
  document.documentElement.style.setProperty(
    "--glass-tint",
    `rgba(${r}, ${g}, ${b}, ${a.toFixed(3)})`,
  )
}

function applyPalette(p: Palette) {
  currentPalette = p
  const s = document.documentElement.style
  s.setProperty("--color-line", p.line)
  s.setProperty("--color-line-soft", p.lineSoft)
  s.setProperty("--color-line-strong", p.lineStrong)
  s.setProperty("--color-ink", p.text1)
  s.setProperty("--color-ink-dim", p.text2)
  s.setProperty("--color-ink-faint", p.text3)
  s.setProperty("--color-primary", p.primary)
  s.setProperty("--color-primary-dim", p.primaryDim)
  s.setProperty("--color-on-primary", p.onPrimary)
  s.setProperty("--color-secondary", p.secondary)
  s.setProperty("--color-gold", p.warning)
  s.setProperty("--color-warning", p.warning)
  s.setProperty("--color-info", p.info)
  s.setProperty("--color-good", p.success)
  s.setProperty("--color-bad", p.danger)
  document.documentElement.dataset.theme = p.layout
  applyPanelAlpha()
  applyWindowTint()
}

/** 组件透明度：只改面板 / 卡片底色。 */
export function applyPanelTransparency(t: number) {
  panelTransparency = clamp(t)
  applyPanelAlpha()
}

/** 窗口透明度：模糊层由 Rust 控制，低端再叠一层当前底色的半透明实色。 */
export function applyWindowTransparency(t: number) {
  windowTransparency = clamp(t)
  applyWindowTint()
}

let themeTimer: number | undefined
let windowFrame = 0
let windowPending: number | null = null
let panelTimer: number | undefined

export function applyTheme(mode: ThemeMode, ink: string, accent: string) {
  applyPalette(buildPalette(mode, ink, accent))
}

export function setTheme(mode: ThemeMode, ink: string, accent: string) {
  applyTheme(mode, ink, accent)
  if (!isTauri()) return
  window.clearTimeout(themeTimer)
  themeTimer = window.setTimeout(() => {
    void import("@tauri-apps/api/core")
      .then(({ invoke }) => invoke("set_theme_palette", { mode, ink, accent }))
      .catch((e) => console.error("set_theme_palette failed", e))
  }, 200)
}

export function setWindowTransparency(t: number) {
  const v = clamp(t)
  applyWindowTransparency(v)
  if (!isTauri()) return
  windowPending = v
  if (windowFrame) return
  windowFrame = window.requestAnimationFrame(() => {
    windowFrame = 0
    const value = windowPending ?? v
    windowPending = null
    void import("@tauri-apps/api/core")
      .then(({ invoke }) => invoke("set_theme_transparency", { value }))
      .catch((e) => console.error("set_theme_transparency failed", e))
  })
}

export function setPanelTransparency(t: number) {
  const v = clamp(t)
  applyPanelTransparency(v)
  if (!isTauri()) return
  window.clearTimeout(panelTimer)
  panelTimer = window.setTimeout(() => {
    void import("@tauri-apps/api/core")
      .then(({ invoke }) => invoke("set_panel_transparency", { value: v }))
      .catch((e) => console.error("set_panel_transparency failed", e))
  }, 220)
}

export type StoredTheme = {
  mode: ThemeMode
  ink: string
  accent: string
  windowTransparency: number
  panelTransparency: number
}

export async function getTheme(): Promise<StoredTheme> {
  const fallback: StoredTheme = {
    mode: "light",
    ink: FACTORY_THEMES.light.ink,
    accent: FACTORY_THEMES.light.accent,
    windowTransparency: DEFAULT_WINDOW_TRANSPARENCY,
    panelTransparency: DEFAULT_PANEL_TRANSPARENCY,
  }
  if (!isTauri()) return fallback
  try {
    const { invoke } = await import("@tauri-apps/api/core")
    const t = await invoke<{
      mode: string
      ink: string
      accent: string
      transparency: number
      panelTransparency: number
    }>("get_theme")
    const mode = (["dark", "light", "custom"] as const).includes(t.mode as ThemeMode)
      ? (t.mode as ThemeMode)
      : "light"
    return {
      mode,
      ink: t.ink || fallback.ink,
      accent: t.accent || fallback.accent,
      windowTransparency: t.transparency,
      panelTransparency: t.panelTransparency,
    }
  } catch (e) {
    console.error("get_theme failed", e)
    return fallback
  }
}

export async function initTheme() {
  const t = await getTheme()
  applyPalette(buildPalette(t.mode, t.ink, t.accent))
  applyWindowTransparency(t.windowTransparency)
  panelTransparency = t.panelTransparency
  applyPanelAlpha()
}
