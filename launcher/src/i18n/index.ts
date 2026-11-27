/**
 * 极简 i18n：不加依赖，靠 JSON + 点路径查找 + `{name}` 插值。
 *
 * 规则：
 * 1. `zh-CN.json` 打进 EXE，是兜底与键的真相；
 * 2. `data/Languages/*.json` 是外部翻译，按键覆盖内置值；
 * 3. 缺键逐级回退：当前语言 → 中文 → 返回键名并告警；
 * 4. 句子永远整句存，不在代码里拼；数量等变量用 `{count}` 传入。
 */
import zhCN from "./zh-CN.json"

type Dict = { [key: string]: unknown }

let current: Dict = zhCN as unknown as Dict
let currentCode = "zh-CN"
let version = 0
const listeners = new Set<() => void>()

const isTauri = () => "__TAURI_INTERNALS__" in window

function lookup(dict: Dict, path: string): unknown {
  let node: unknown = dict
  for (const part of path.split(".")) {
    if (!node || typeof node !== "object") return undefined
    node = (node as Dict)[part]
  }
  return node
}

function merge(base: Dict, override: Dict): Dict {
  const out: Dict = { ...base }
  for (const [key, value] of Object.entries(override)) {
    const old = out[key]
    if (
      value &&
      typeof value === "object" &&
      !Array.isArray(value) &&
      old &&
      typeof old === "object" &&
      !Array.isArray(old)
    ) {
      out[key] = merge(old as Dict, value as Dict)
    } else {
      out[key] = value
    }
  }
  return out
}

/** 取一条文案并替换 `{name}` 占位。 */
export function t(key: string, params?: Record<string, string | number>): string {
  const raw = lookup(current, key) ?? lookup(zhCN as unknown as Dict, key)
  if (typeof raw !== "string") {
    console.warn(`[i18n] 缺少文案：${key}`)
    return key
  }
  if (!params) return raw
  return raw.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  )
}

export const currentLanguage = () => currentCode

/** 把后端返回的 `error.<code>` 翻成人话；不是错误码就原样返回。 */
export function errorText(error: unknown): string {
  const raw = error instanceof Error ? error.message : String(error)
  const key = raw.split("|")[0].trim()
  if (!key.startsWith("error.")) return raw
  const text = t(key)
  return text === key ? raw : text
}

/** 订阅语言变化；返回退订函数，直接给 useEffect 当 cleanup 用。 */
export function subscribeLanguage(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** 切换语言：读文件、合并、通知订阅者。不负责落盘。 */
export async function setLanguage(code: string) {
  if (code === currentCode) return
  if (!isTauri()) return
  const { invoke } = await import("@tauri-apps/api/core")

  if (code === "zh-CN") {
    current = zhCN as unknown as Dict
  } else {
    const text = await invoke<string | null>("read_language", { code })
    if (!text) throw new Error(`找不到语言文件：${code}.json`)
    current = merge(zhCN as unknown as Dict, JSON.parse(text) as Dict)
  }
  currentCode = code
  version += 1
  listeners.forEach((fn) => fn())
}

/** 扫描 `data/Languages/`，返回可用语言。 */
export async function listLanguages(): Promise<{ code: string; name: string }[]> {
  if (!isTauri()) return []
  const { invoke } = await import("@tauri-apps/api/core")
  return invoke<{ code: string; name: string }[]>("list_languages")
}

/** 启动时调用：确保模板存在、按配置加载语言。失败一律退回中文，不阻塞界面。 */
export async function initI18n() {
  if (!isTauri()) return
  try {
    const { invoke } = await import("@tauri-apps/api/core")
    await invoke("ensure_languages_template")

    const cfg = await invoke<{ ui?: { language?: string } }>("get_config")
    const code = cfg.ui?.language || "zh-CN"
    currentCode = code
    if (code === "zh-CN") return

    const text = await invoke<string | null>("read_language", { code })
    if (!text) return
    current = merge(zhCN as unknown as Dict, JSON.parse(text) as Dict)
  } catch (error) {
    console.warn("[i18n] 初始化失败，使用内置中文", error)
  }
}
