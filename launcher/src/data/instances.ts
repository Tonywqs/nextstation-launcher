export type Instance = {
  id: string
  name: string
  version: string
  loader: string
  mc: string
  cover: string
  lastPlayed: string
  playTime: string
  lastBackup: string
  updateTo?: string
  mods: number
  size: string
  path: string
  source?: { provider: string; projectId: number; versionId: number }
}

export const instances: Instance[] = [
  {
    id: "bmc4",
    name: "Better MC [FORGE] BMC4",
    version: "v60",
    loader: "Forge 47.4.20",
    mc: "1.20.1",
    cover: "#3f6b52",
    lastPlayed: "昨天 · 2 小时 14 分",
    playTime: "42 小时",
    lastBackup: "今天 09:12",
    updateTo: "v61",
    mods: 412,
    size: "6.8 GB",
    path: "E:\\\\MineCraft\\\\instances\\\\BMC4",
    source: { provider: "CurseForge", projectId: 876781, versionId: 8504272 },
  },
  {
    id: "fabulously",
    name: "Fabulously Optimized",
    version: "6.3.0",
    loader: "Fabric 0.16.9",
    mc: "1.21.4",
    cover: "#3a5670",
    lastPlayed: "3 天前 · 41 分钟",
    playTime: "8 小时 20 分",
    lastBackup: "3 天前 21:40",
    mods: 68,
    size: "1.1 GB",
    path: "E:\\\\MineCraft\\\\instances\\\\FO6",
    source: { provider: "Modrinth", projectId: 1, versionId: 4471 },
  },
  {
    id: "atm9",
    name: "All the Mods 9",
    version: "0.3.4",
    loader: "NeoForge 21.1.72",
    mc: "1.20.1",
    cover: "#6f4a3a",
    lastPlayed: "上周 · 5 小时",
    playTime: "63 小时",
    lastBackup: "上周 18:05",
    mods: 398,
    size: "8.2 GB",
    path: "E:\\\\MineCraft\\\\instances\\\\ATM9",
    source: { provider: "CurseForge", projectId: 715572, versionId: 5120990 },
  },
]

let registry: Instance[] = instances

export const setInstanceRegistry = (next: Instance[]) => {
  registry = next
}

export const instanceById = (id: string) => registry.find((i) => i.id === id)

type ScannedRow = {
  id: string
  name: string
  path: string
  mcVersion: string | null
  loader: string | null
  loaderVersion: string | null
  packVersion: string | null
  modCount: number
  sizeBytes: number
  lastModifiedMs: number
  jsonSha1: string | null
}

const covers = ["#3f6b52", "#3a5670", "#6f4a3a", "#4a3f6b", "#3f6b6a", "#6b4a55"]

function fmtSize(bytes: number) {
  if (bytes >= 1024 ** 3) return (bytes / 1024 ** 3).toFixed(1) + " GB"
  if (bytes >= 1024 ** 2) return Math.round(bytes / 1024 ** 2) + " MB"
  return Math.max(1, Math.round(bytes / 1024)) + " KB"
}

function fmtLast(ms: number) {
  if (!ms) return "—"
  const days = Math.floor((Date.now() - ms) / 86_400_000)
  if (days <= 0) return "今天"
  if (days === 1) return "昨天"
  if (days < 7) return days + " 天前"
  return new Date(ms).toLocaleDateString("zh-CN")
}

function mapRow(row: ScannedRow, index: number): Instance {
  const loader = row.loader
    ? [row.loader, row.loaderVersion].filter(Boolean).join(" ")
    : "原版"
  return {
    id: row.id,
    name: row.name,
    // 整合包版本优先；没有账本的老实例才退回加载器 / MC 版本。
    version: row.packVersion || row.loaderVersion || row.mcVersion || "—",
    loader,
    mc: row.mcVersion || "—",
    cover: covers[index % covers.length],
    lastPlayed: fmtLast(row.lastModifiedMs),
    playTime: "—",
    lastBackup: "—",
    mods: row.modCount,
    size: fmtSize(row.sizeBytes),
    path: row.path,
  }
}

/**
 * 真扫盘。浏览器预览返回 null，由调用方继续用 mock。
 * 扫描失败向上抛，调用方决定是提示还是退回 mock。
 */
export async function loadInstances(): Promise<Instance[] | null> {
  if (!("__TAURI_INTERNALS__" in window)) return null
  const { invoke } = await import("@tauri-apps/api/core")
  const rows = await invoke<ScannedRow[]>("scan_instances")
  return rows.map(mapRow)
}
