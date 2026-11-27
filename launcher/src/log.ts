/**
 * 前端写日志的出口。
 *
 * 日志是给排查用的，按约定不翻译（见 AGENTS），所以这里的句子保持中文；
 * `i18n-check` 会跳过本文件，避免把日志算成「待抽文案」。
 */
const isTauri = () => "__TAURI_INTERNALS__" in window

async function send(level: string, category: string, message: string) {
  if (!isTauri()) return
  try {
    const { invoke } = await import("@tauri-apps/api/core")
    await invoke("log_front", { level, category, message, op: null })
  } catch {
    // 日志失败不影响界面
  }
}

/** 页面切换：记一行「打开页面 xxx」或「打开实例详情 xxx」。 */
export function logPage(tab: string, detailId: string | null) {
  void send("info", "界面", detailId ? `打开实例详情 ${detailId}` : `打开页面 ${tab}`)
}
