#!/usr/bin/env node
/**
 * i18n 门禁：
 * 1. 检查外部语言文件相对 zh-CN 缺哪些键、多哪些键；
 * 2. 扫描 src 下除 i18n 之外的 ts/tsx，找出仍写在代码里的中文。
 *
 * 用法：
 *   node scripts/i18n-check.mjs
 *   node scripts/i18n-check.mjs "D:\path\to\Languages"
 */
import { readFileSync, readdirSync, statSync, existsSync } from "node:fs"
import { join, dirname, relative, extname, sep } from "node:path"
import { fileURLToPath } from "node:url"

const here = dirname(fileURLToPath(import.meta.url))
const root = join(here, "..")
const zh = JSON.parse(readFileSync(join(root, "src/i18n/zh-CN.json"), "utf8"))

function flatten(obj, prefix = "", out = []) {
  for (const [key, value] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${key}` : key
    if (value && typeof value === "object" && !Array.isArray(value)) flatten(value, path, out)
    else out.push(path)
  }
  return out
}

const baseKeys = new Set(flatten(zh))
let failed = false

// 通过变量动态取键的家族（静态分析看不到具体键名）。
// 新增这类用法时，把前缀补到这里，否则会被误报成「未使用」。
const DYNAMIC_PREFIXES = [
  "instances.sort.",
  "about.changelog.",
  "error.",
  "install.kind",
  "install.errors.",
  "install.warn.",
  "tasks.step.",
  "tasks.kind.",
  "detail.overview.deleteError.",
  "detail.sections.",
  "detail.kinds.",
  "detail.sort.",
  "detail.backupTabs.",
  "new.tabs.",
  "new.source.",
  "new.loader.",
  "new.group",
  "new.latestVersion",
  "new.allVersions",
  "new.tag.",
  "diff.",
]
// 不是界面文案、但会出现在 JSON 里的元数据键。
const RESERVED = new Set(["languageName"])

const languagesDir = process.argv[2] ?? join(root, "..", "Release", "NextStation Launcher", "data", "Languages")
if (existsSync(languagesDir)) {
  for (const name of readdirSync(languagesDir)) {
    if (extname(name) !== ".json" || name === "zh-CN.json") continue
    const file = join(languagesDir, name)
    let dict
    try {
      dict = JSON.parse(readFileSync(file, "utf8"))
    } catch (error) {
      console.error(`✗ ${name} 不是合法 JSON：${error.message}`)
      failed = true
      continue
    }
    const keys = new Set(flatten(dict))
    const missing = [...baseKeys].filter((k) => !keys.has(k))
    const extra = [...keys].filter((k) => !baseKeys.has(k))
    if (missing.length || extra.length) {
      // 外部语言包落后于中文是常态（翻译总在追），只提示不判失败；
      // 真正会导致界面出问题的是「多出来的键」——它可能是拼错，仍然要修。
      if (extra.length) failed = true
      console.log(`△ ${name}`)
      if (missing.length) console.log(`  缺 ${missing.length} 个键：${missing.slice(0, 8).join(", ")}${missing.length > 8 ? " …" : ""}`)
      if (extra.length) console.log(`  多 ${extra.length} 个键：${extra.slice(0, 8).join(", ")}${extra.length > 8 ? " …" : ""}`)
    } else {
      console.log(`✓ ${name}`)
    }
  }
} else {
  console.log(`（跳过语言文件检查：找不到 ${languagesDir}）`)
}

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) {
      // i18n 是文案源；data 是数据（实例名、账号名、更新日志），不是界面文案。
      if (name !== "i18n" && name !== "data") walk(path, out)
    } else if ([".ts", ".tsx"].includes(extname(name))) {
      out.push(path)
    }
  }
  return out
}

const han = /[\u4e00-\u9fa5]/
const literal = /"([^"\\]|\\.)*"|'([^'\\]|\\.)*'|`([^`\\]|\\.)*`/g
const leftovers = []
const used = new Set()
let dynamicCalls = 0

for (const file of walk(join(root, "src"))) {
  // 日志模块里的中文是给排查用的，按约定不翻译。
  if (file.endsWith(`${sep}log.ts`)) continue
  const text = readFileSync(file, "utf8")
  for (const match of text.matchAll(/\bt\(\s*["']([^"']+)["']/g)) {
    used.add(match[1])
  }
  for (const match of text.matchAll(/\bt\(\s*/g)) {
    const rest = text.slice(match.index + match[0].length, match.index + match[0].length + 1)
    if (rest !== '"' && rest !== "'") dynamicCalls += 1
  }

  const lines = text.split(/\r?\n/)
  lines.forEach((line, index) => {
    const trimmed = line.trim()
    if (
      trimmed.startsWith("//") ||
      trimmed.startsWith("*") ||
      trimmed.startsWith("/*") ||
      trimmed.startsWith("{/*")
    )
      return
    const code = line.replace(/\/\/.*$/, "")
    for (const match of code.matchAll(literal)) {
      if (han.test(match[0])) {
        leftovers.push(`${relative(root, file)}:${index + 1}: ${match[0].slice(0, 60)}`)
        break
      }
    }
  })
}

if (leftovers.length) {
  failed = true
  console.log(`\n✗ 仍有 ${leftovers.length} 处中文写死在代码里：`)
  for (const item of leftovers.slice(0, 40)) console.log("  " + item)
  if (leftovers.length > 40) console.log(`  …另有 ${leftovers.length - 40} 处`)
} else {
  console.log("\n✓ 代码里没有写死的中文")
}

const missing = [...used].filter((key) => !baseKeys.has(key))
if (missing.length) {
  failed = true
  console.log(`\n✗ 代码里用了但 JSON 里没有的键（${missing.length}）：`)
  for (const key of missing) console.log("  " + key)
} else {
  console.log("✓ 代码里引用的键都在 JSON 里")
}

const unused = [...baseKeys].filter(
  (key) =>
    !used.has(key) &&
    !RESERVED.has(key) &&
    !DYNAMIC_PREFIXES.some((prefix) => key.startsWith(prefix)),
)
if (unused.length) {
  console.log(`\n△ 暂时没被引用的键（${unused.length}，可以清理）：`)
  for (const key of unused.slice(0, 30)) console.log("  " + key)
  if (unused.length > 30) console.log(`  …另有 ${unused.length - 30} 个`)
  if (dynamicCalls > 0) {
    console.log(
      `  注：有 ${dynamicCalls} 处通过变量取键，已按前缀白名单跳过；新增动态用法请补 DYNAMIC_PREFIXES。`,
    )
  }
} else {
  console.log("✓ 没有孤儿键")
}

process.exit(failed ? 1 : 0)
