import { currentLanguage, t } from "./i18n"

/**
 * 下载量这类大数字：中文按 亿 / 万 / 千，英文按 B / M / K。
 * 13453694 → 1345万；3200 → 3.2千；12345 → 1.2万。
 */
export function compactNumber(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0"
  const zh = currentLanguage().toLowerCase().startsWith("zh")
  const units: [number, string][] = zh
    ? [
        [1e8, t("number.unit1")],
        [1e4, t("number.unit2")],
        [1e3, t("number.unit3")],
      ]
    : [
        [1e9, t("number.unit1")],
        [1e6, t("number.unit2")],
        [1e3, t("number.unit3")],
      ]
  for (const [base, unit] of units) {
    if (value >= base) {
      const n = value / base
      const text = n >= 100 ? String(Math.round(n)) : n.toFixed(1).replace(/\.0$/, "")
      return `${text}${unit}`
    }
  }
  return String(Math.round(value))
}

