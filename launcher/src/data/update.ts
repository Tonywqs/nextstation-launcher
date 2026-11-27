export type UpdateChannel = "stable" | "beta"
export type UpdateCheckMode = "toast" | "silent" | "manual"

export const currentVersion = "v0.1.103"

/** 待确认的新版本（真实实现里来自 GitHub Releases API）。 */
export const availableUpdate = {
  version: "v0.2.0",
  channel: "stable" as UpdateChannel,
  size: "5.1 MB",
  publishedAt: "2026-11-18",
  notes: [
    "整合包更新：三向合并支持 TOML 与 YAML 配置",
    "模组更新：识别前置模组并一并升级",
    "启动速度提高约 30%",
  ],
}

export const checkModeLabels: Record<UpdateCheckMode, string> = {
  toast: "启动时检查，有新版本用悬浮窗提示",
  silent: "启动时检查，只在设置页提示",
  manual: "不自动检查，只能手动检查",
}
