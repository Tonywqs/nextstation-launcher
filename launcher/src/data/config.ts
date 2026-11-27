/**
 * 与 Rust 侧 `config.rs` 一一对应的设置结构。
 * 字段名必须保持 camelCase，否则 TOML 与 IPC 都会对不上。
 */
export type AppConfig = {
  theme: {
    mode: string
    ink: string
    accent: string
    transparency: number
    panelTransparency: number
  }
  launch: {
    windowMode: string
    minimizeAfterLaunch: boolean
    closeAfterLaunch: boolean
    checkUpdateBeforeLaunch: boolean
    showGameLog: boolean
    extraJvmArgs: string
    extraGameArgs: string
  }
  java: {
    autoDownload: boolean
    selection: string
    preferredPath: string
    memoryMode: string
    minMemoryMb: number
    maxMemoryMb: number
    jvmPreset: string
    jvmArgs: string
  }
  download: {
    concurrency: number
    retries: number
    connectTimeoutS: number
    readTimeoutS: number
    source: string
    verifyHash: boolean
    proxyMode: string
    proxyUrl: string
    speedLimitKbps: number
    cacheLimitGb: number
  }
  sources: {
    modrinth: boolean
    prefer: string
    showUnavailable: boolean
    shareCfKey: boolean
  }
  update: {
    conflictWinner: string
    backupBeforeUpdate: boolean
    backupKeep: number
    checkFrequency: string
    autoUpdate: boolean
    majorUpdate: string
  }
  appUpdate: {
    check: boolean
    channel: string
    autoDownload: boolean
  }
  ui: {
    rememberWindow: boolean
    closeAction: string
    density: string
    animations: boolean
    scale: number
    language: string
  }
  paths: {
    instances: string
    cache: string
  }
  log: {
    keepDays: number
  }
}

export const isTauri = () => "__TAURI_INTERNALS__" in window

export async function loadConfig(): Promise<AppConfig | null> {
  if (!isTauri()) return null
  const { invoke } = await import("@tauri-apps/api/core")
  return invoke<AppConfig>("get_config")
}

export async function saveConfig(config: AppConfig): Promise<void> {
  if (!isTauri()) return
  const { invoke } = await import("@tauri-apps/api/core")
  await invoke("set_config", { next: config })
}
