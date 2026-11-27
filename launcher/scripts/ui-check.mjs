#!/usr/bin/env node
/**
 * 浮层材质门禁（AGENTS W12）：
 * 1. 浮层里不许出现 backdrop-blur —— 模糊只属于主窗口；
 * 2. 浮层卡片不许用带 alpha 的 bg-bg-elev（含 /xx），必须用 surface-solid；
 *    `bg-bg-elev3` 只允许出现在非浮层的装饰块（如文件图标底）。
 */
import { readFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

const root = join(dirname(fileURLToPath(import.meta.url)), "..")

const FLOATING_FILES = [
  "src/ui/Overlay.tsx",
  "src/ui/TaskDock.tsx",
  "src/ui/Tooltip.tsx",
  "src/components/Dock.tsx",
  "src/components/UpdatePrompt.tsx",
  "src/components/InstallFromFile.tsx",
]

const rules = [
  { name: "backdrop-blur", pattern: /backdrop-blur/g },
  { name: "bg-bg-elev", pattern: /bg-bg-elev(?!-?\d)/g },
]

let failed = false

for (const file of FLOATING_FILES) {
  const text = readFileSync(join(root, file), "utf8")
  const lines = text.split(/\r?\n/)
  for (const rule of rules) {
    lines.forEach((line, index) => {
      if (line.trim().startsWith("//") || line.trim().startsWith("*")) return
      if (!rule.pattern.test(line)) return
      rule.pattern.lastIndex = 0
      failed = true
      console.log(`✗ ${file}:${index + 1} 出现 ${rule.name}（浮层必须用 surface-solid）`)
    })
    rule.pattern.lastIndex = 0
  }
}

if (!failed) {
  console.log("✓ 浮层全部使用实色，且没有 backdrop-filter")
}
process.exit(failed ? 1 : 0)
