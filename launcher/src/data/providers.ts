/**
 * 在线来源的前端包装：结果缓存、请求去重、图标解析。
 * 字段与 `src-tauri/src/providers` 一一对应。
 */

export type Provider = "modrinth" | "curseforge"

export type PackCard = {
  provider: Provider
  id: string
  slug: string | null
  name: string
  author: string
  description: string
  downloads: number
  iconUrl: string | null
  updatedAt: string
  gameVersions: string[]
  loaders: string[]
  url: string | null
}

export type PackPage = {
  provider: Provider
  items: PackCard[]
  total: number
  offset: number
}

export type VersionFile = {
  name: string
  url: string | null
  sha1: string | null
  size: number
  primary: boolean
}

export type PackVersion = {
  provider: Provider
  versionId: string
  name: string
  versionNumber: string
  gameVersions: string[]
  loaders: string[]
  publishedAt: string
  downloads: number
  files: VersionFile[]
}

export type InstallResult = {
  instanceId: string
  name: string
  pending: number
}

export type GameVersionInfo = { version: string; kind: string; date: string }

export type SearchParams = {
  provider: Provider
  query: string
  gameVersion?: string | null
  loader?: string | null
  limit: number
  offset: number
  force?: boolean
}

/** 与 `import::NETWORK_STEPS` 保持一致。 */
export const INSTALL_STEPS = [
  "read",
  "resolve",
  "download",
  "extract",
  "baseJson",
  "baseJar",
  "baseLibs",
  "baseAssets",
  "loaderDownloadNeoForge",
  "loaderRunNeoForge",
  "verify",
  "ledger",
  "register",
]

/** 会话级缓存 TTL：10 分钟；切页/换条件在窗口内不重复请求。 */
const TTL_MS = 10 * 60 * 1000
const MAX_ENTRIES = 50

type PageEntry = { at: number; page: PackPage }
const pageCache = new Map<string, PageEntry>()
const pageInflight = new Map<string, Promise<PackPage>>()

const versionCache = new Map<string, { at: number; list: PackVersion[] }>()
const versionInflight = new Map<string, Promise<PackVersion[]>>()
let gameVersions: { at: number; list: GameVersionInfo[] } | null = null
let gameVersionsInflight: Promise<GameVersionInfo[]> | null = null

const isTauri = () => "__TAURI_INTERNALS__" in window

function remember<K, V>(map: Map<K, V>, key: K, value: V) {
  map.set(key, value)
  while (map.size > MAX_ENTRIES) {
    const oldest = map.keys().next().value
    if (oldest === undefined) break
    map.delete(oldest)
  }
}

const pageKey = (p: SearchParams) =>
  [p.provider, p.query, p.gameVersion ?? "", p.loader ?? "", p.limit, p.offset].join("|")

export async function searchPage(params: SearchParams): Promise<PackPage> {
  if (!isTauri()) return { provider: params.provider, items: [], total: 0, offset: params.offset }
  const key = pageKey(params)
  if (!params.force) {
    const hit = pageCache.get(key)
    if (hit && Date.now() - hit.at < TTL_MS) return hit.page
  }
  const running = pageInflight.get(key)
  if (running) return running

  const { invoke } = await import("@tauri-apps/api/core")
  const request = invoke<PackPage>("search_packs", {
    provider: params.provider,
    query: params.query,
    limit: params.limit,
    offset: params.offset,
    game: params.gameVersion ?? null,
    loader: params.loader ?? null,
    force: params.force ?? false,
  })
    .then((page) => {
      remember(pageCache, key, { at: Date.now(), page })
      return page
    })
    .finally(() => pageInflight.delete(key))
  pageInflight.set(key, request)
  return request
}

export async function listVersions(
  provider: Provider,
  projectId: string,
  force = false,
): Promise<PackVersion[]> {
  if (!isTauri()) return []
  const key = `${provider}|${projectId}`
  if (!force) {
    const hit = versionCache.get(key)
    if (hit && Date.now() - hit.at < TTL_MS) return hit.list
  }
  const running = versionInflight.get(key)
  if (running) return running

  const { invoke } = await import("@tauri-apps/api/core")
  const request = invoke<PackVersion[]>("list_pack_versions", {
    provider,
    project: projectId,
    force,
  })
    .then((list) => {
      remember(versionCache, key, { at: Date.now(), list })
      return list
    })
    .finally(() => versionInflight.delete(key))
  versionInflight.set(key, request)
  return request
}

/** 批量把远程图标换成本地协议地址；失败位置是 null。 */
export async function resolveIcons(urls: string[]): Promise<(string | null)[]> {
  if (!isTauri() || urls.length === 0) return urls.map(() => null)
  const { invoke } = await import("@tauri-apps/api/core")
  return invoke<(string | null)[]>("pack_icons", { urls })
}

/** Minecraft 版本清单（Modrinth 为主、CurseForge 补缺），缓存 24 小时。 */
export async function listGameVersions(): Promise<GameVersionInfo[]> {
  if (!isTauri()) return []
  if (gameVersions && Date.now() - gameVersions.at < 24 * 60 * 60 * 1000) {
    return gameVersions.list
  }
  if (gameVersionsInflight) return gameVersionsInflight
  const { invoke } = await import("@tauri-apps/api/core")
  const request = invoke<GameVersionInfo[]>("list_game_versions")
    .then((list) => {
      gameVersions = { at: Date.now(), list }
      return list
    })
    .finally(() => {
      gameVersionsInflight = null
    })
  gameVersionsInflight = request
  return request
}

export async function installPack(
  provider: Provider,
  projectId: string,
  versionId: string,
  name: string,
  taskId: string,
): Promise<InstallResult> {
  const { invoke } = await import("@tauri-apps/api/core")
  return invoke<InstallResult>("install_pack", {
    provider,
    project: projectId,
    version: versionId,
    name,
    task: taskId,
  })
}

