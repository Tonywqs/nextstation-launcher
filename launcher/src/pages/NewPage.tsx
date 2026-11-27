import { useEffect, useRef, useState } from "react"
import { useEscape } from "../ui"
import { t } from "../i18n"
import {
  Button,
  Card,
  Dialog,
  EmptyState,
  Input,
  KeyValue,
  ListSkeleton,
  ListRow,
  PageChrome,
  PageHeader,
  SearchInput,
  Select,
  SubDock,
  Tag,
} from "../ui"
import {
  IconBack,
  IconCheck,
  IconChevron,
  IconCopy,
  IconExternal,
  IconFile,
  IconPlay,
  IconSearch,
} from "../components/Icons"
import { PackIcon } from "../components/PackIcon"
import { InfoPill } from "../components/InfoPill"
import { errorMessage, formatSize } from "../components/InstallFromFile"
import {
  INSTALL_STEPS,
  installPack,
  listGameVersions,
  listVersions,
  resolveIcons,
  searchPage,
} from "../data/providers"
import type { GameVersionInfo, PackCard, PackVersion, Provider } from "../data/providers"
import { failTask, newTaskId, upsertTask } from "../tasks"
import { compactNumber } from "../format"

/**
 * 一级「新建」页只做一件事：把整合包装成新实例（决策 Q15）。
 * 三个二级页签回答「整合包从哪来」：
 *   自定义   —— 先选游戏版本（最新版 / 正式版 / 预览版），再进二级界面选加载器（对标 PCL 的「下载 → 原版游戏」）
 *   本地导入 —— 已经下好的 .mrpack / 整合包 zip
 *   下载     —— CurseForge 与 Modrinth 上的整合包
 * 单个模组 / 资源包 / 光影包 / 数据包**不在这里**：它们必须落进某个具体实例，
 * 入口在 实例详情 → 内容 → 对应分类 → 「下载」。
 */

type Tab = "custom" | "local" | "remote"

const tabs: { value: Tab; label: string }[] = [
  { value: "custom", label: "new.tabs.custom" },
  { value: "local", label: "new.tabs.local" },
  { value: "remote", label: "new.tabs.remote" },
]

type Source = "all" | "curseforge" | "modrinth"

/** 「下载」页的筛选条件。上线后这三组选项由 CurseForge / Modrinth 的接口给，这里先写死。 */
const sourceOptions: { value: string; label: string }[] = [
  { value: "all", label: "new.source.all" },
  { value: "curseforge", label: "CurseForge" },
  { value: "modrinth", label: "Modrinth" },
]

const loaderOptions: { value: string; label: string }[] = [
  { value: "all", label: "new.loader.all" },
  { value: "Forge", label: "Forge" },
  { value: "NeoForge", label: "NeoForge" },
  { value: "Fabric", label: "Fabric" },
  { value: "Quilt", label: "Quilt" },
]

type VersionTag = "mostMods" | "oldPacks" | "latestRelease" | "latestSnapshot"

type VersionItem = { v: string; date: string; tag?: VersionTag; kind?: "release" | "snapshot" }
type VersionGroup = { key: string; label: string; items: VersionItem[] }

type LoaderId = "vanilla" | "fabric" | "forge" | "neoforge"

/** 二级界面的加载器行，顺序照 PCL：Forge / NeoForge / Fabric / OptiFine。 */
const loaderRows: { id: LoaderId; label: string }[] = [
  { id: "forge", label: "Forge" },
  { id: "neoforge", label: "NeoForge" },
  { id: "fabric", label: "Fabric" },
]

/** 按「加载器 + 游戏版本」查可用的加载器版本；查不到就是这一版还没出安装器。 */
const loaderVersions: Record<LoaderId, Record<string, string[]>> = {
  vanilla: {},
  fabric: {
    "1.21.4": ["0.16.9", "0.16.5"],
    "1.21.1": ["0.16.4"],
    "1.20.1": ["0.15.11", "0.14.25"],
  },
  forge: {
    "1.20.1": ["47.4.20", "47.2.0"],
    "1.20.6": ["50.1.0"],
    "1.16.5": ["36.2.39"],
    "1.12.2": ["14.23.5.2860"],
  },
  neoforge: { "1.21.4": ["21.4.80"], "1.21.1": ["21.1.72"] },
}

/** 把 ISO 时间说成「多久以前」：不足 24 小时说小时，不足 30 天说天，不足 1 年说月，再往上说年。 */
const relTime = (iso: string) => {
  const h = (Date.now() - new Date(iso).getTime()) / 3600_000
  if (!Number.isFinite(h) || h < 1) return t("time.justNow")
  if (h < 24) return t("time.hoursAgo", { n: Math.floor(h) })
  const d = h / 24
  if (d < 30) return t("time.daysAgo", { n: Math.floor(d) })
  if (d < 365) return t("time.monthsAgo", { n: Math.floor(d / 30) })
  return t("time.yearsAgo", { n: Math.floor(d / 365) })
}

/** ISO 时间取日期部分，概览与文件行都按 YYYY-MM-DD 显示。 */
const dateOf = (iso: string) => {
  if (!iso) return "—"
  const date = new Date(iso)
  return Number.isNaN(date.getTime()) ? "—" : date.toISOString().slice(0, 10)
}

type VersionRowData = {
  id: string
  label: string
  date: string
  size: string
  mc: string
  version: PackVersion
}

/** 版本按 Minecraft 分组；接口没给 gameVersions 的落「—」。 */
function groupVersions(list: PackVersion[]): { mc: string; items: VersionRowData[] }[] {
  const map = new Map<string, VersionRowData[]>()
  for (const version of list) {
    const mc = version.gameVersions[0] || "—"
    const file = version.files.find((f) => f.primary) ?? version.files[0]
    const row: VersionRowData = {
      id: version.versionId,
      label: version.name || version.versionNumber,
      date: version.publishedAt,
      size: file ? formatSize(file.size) : "—",
      mc,
      version,
    }
    const bucket = map.get(mc)
    if (bucket) bucket.push(row)
    else map.set(mc, [row])
  }
  return [...map.entries()].map(([mc, items]) => ({ mc, items }))
}

type AppliedSearch = { source: Source; query: string; game: string; loader: string }

/** 切走再回来时恢复上次结果：NewPage 会被卸载，状态放模块级。 */
let lastApplied: AppliedSearch | null = null
let lastCards: PackCard[] = []
let lastTotal = 0
let lastOffsets: Record<string, number> = {}
let lastTotals: Record<string, number> = {}

const packLoaderText = (loaders: string[]) => {
  if (loaders.length === 0) return "—"
  const names: Record<string, string> = {
    forge: "Forge",
    neoforge: "NeoForge",
    fabric: "Fabric",
    quilt: "Quilt",
  }
  return loaders.map((loader) => names[loader.toLowerCase()] ?? loader).join(" / ")
}

const sourceName = (provider: Provider) => (provider === "curseforge" ? "CurseForge" : "Modrinth")

/** 加载器版本的格子：只有版本号，没有日期。 */
function LoaderChip({ v, active, onPick }: { v: string; active: boolean; onPick: () => void }) {
  return (
    <button
      type="button"
      onClick={onPick}
      aria-pressed={active}
      className={[
        "flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 font-mono text-[11.5px] transition-colors duration-150",
        active
                    ? "border-primary/55 bg-primary/[0.12] text-primary"
          : "border-line-soft bg-bg-elev2 text-ink-dim hover:border-line-strong hover:text-ink",
      ].join(" ")}
    >
      {v}
      {active ? <IconCheck size={11} /> : null}
    </button>
  )
}

/** 版本列表里的一整行：图标 + 版本号 + 发布日期 + 标签 + 右箭头。 */
function VersionIcon({ kind }: { kind?: "release" | "snapshot" }) {
  const snapshot = kind === "snapshot"
  return (
    <span
      className={[
        "grid h-7 w-7 shrink-0 place-items-center rounded-sm border",
        snapshot
          ? "border-warning/40 bg-warning/10 text-warning"
          : "border-primary/35 bg-primary/10 text-primary",
      ].join(" ")}
    >
      {snapshot ? (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
          <path d="M9.2 2.6h5.6a.9.9 0 1 1 0 1.8h-.5v5.2l4.5 7.4a2.5 2.5 0 0 1-2.1 3.9H7.3a2.5 2.5 0 0 1-2.1-3.9l4.5-7.4V4.4h-.5a.9.9 0 1 1 0-1.8Z" />
          <path
            d="M7.6 15.6h8.8l.8 1.3a1.2 1.2 0 0 1-1 1.9H7.8a1.2 1.2 0 0 1-1-1.9l.8-1.3Z"
            fill="var(--color-bg-elev)"
          />
        </svg>
      ) : (
        <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
          <path d="M12 2.4 3.4 7.2v9.6L12 21.6l8.6-4.8V7.2L12 2.4Z" opacity="0.35" />
          <path d="M12 12 3.4 7.2 12 2.4l8.6 4.8L12 12Z" />
          <path d="M12 12v9.6l8.6-4.8V7.2L12 12Z" opacity="0.7" />
        </svg>
      )}
    </span>
  )
}

function VersionRow({
  v,
  date,
  tag,
  kind,
  onClick,
}: {
  v: string
  date: string
  tag?: VersionTag
  kind?: "release" | "snapshot"
  onClick: () => void
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex w-full items-center gap-3 px-4 py-2.5 text-left transition-colors duration-150 hover:bg-white/[0.03]"
    >
      <VersionIcon kind={kind} />
      <span className="font-mono text-[13px] text-ink">{v}</span>
      {tag ? (
        <Tag tone={tag === "latestSnapshot" ? "info" : "good"}>{t(`new.tag.${tag}`)}</Tag>
      ) : null}
      <span className="tnum text-[11px] text-ink-faint">{date}</span>
      <IconChevron size={14} className="ml-auto shrink-0 -rotate-90 text-ink-faint" />
    </button>
  )
}

export function NewPage({
  onInstallFromFile,
  onToast,
  onInstalled,
}: {
  onInstallFromFile: () => void
  onToast?: (text: string, tone?: "neutral" | "good" | "bad") => void
  /** 安装完成后让实例列表刷新。 */
  onInstalled?: () => void
}) {
  const [tab, setTab] = useState<Tab>("custom")

  const [source, setSource] = useState<Source>(() => lastApplied?.source ?? "all")
  const [mcFilter, setMcFilter] = useState(() => lastApplied?.game ?? "all")
  const [loaderFilter, setLoaderFilter] = useState(() => lastApplied?.loader ?? "all")
  const [query, setQuery] = useState(() => lastApplied?.query ?? "")
  /** 非 null 时弹「安装这个上游版本」的确认框。 */
  const [picked, setPicked] = useState<PackVersion | null>(null)
  const [instName, setInstName] = useState("")
  const [installing, setInstalling] = useState(false)
  /** 非 null 时，「下载」那一页从列表换成这个项目的详情页。 */
  const [netPack, setNetPack] = useState<PackCard | null>(null)
  const [filesOpen, setFilesOpen] = useState<Record<string, boolean>>({})
  const [cards, setCards] = useState<PackCard[]>(() => lastCards)
  const [total, setTotal] = useState(() => lastTotal)
  const [loading, setLoading] = useState(false)
  const [loadingMore, setLoadingMore] = useState(false)
  const [loadError, setLoadError] = useState(false)
  const [failedSources, setFailedSources] = useState<Provider[]>([])
  const [applied, setApplied] = useState<AppliedSearch | null>(() => lastApplied)
  const [icons, setIcons] = useState<Record<string, string | null>>({})
  const reqId = useRef(0)
  const offsets = useRef<Record<string, number>>({ ...lastOffsets })
  const totals = useRef<Record<string, number>>({ ...lastTotals })
  const [versions, setVersions] = useState<PackVersion[]>([])
  const [versionsLoading, setVersionsLoading] = useState(false)
  const [gameVersions, setGameVersions] = useState<GameVersionInfo[]>([])
  const [gameVersionsLoading, setGameVersionsLoading] = useState(false)
  const [gameVersionsError, setGameVersionsError] = useState(false)

  // 自定义页：null = 版本列表，非 null = 已经点了某个版本，进二级界面
  const [target, setTarget] = useState<{ v: string; group: string } | null>(null)
  const [groupsOpen, setGroupsOpen] = useState<Record<string, boolean>>({ latest: true })
  const [mc, setMc] = useState("")
  const [mcGroup, setMcGroup] = useState("release")
  const [loader, setLoader] = useState<LoaderId>("vanilla")
  const [loaderVer, setLoaderVer] = useState("")
  const [openLoader, setOpenLoader] = useState<LoaderId | null>(null)
  const [customName, setCustomName] = useState("")
  const [snapshotLimit, setSnapshotLimit] = useState(20)

  // 版本清单：进页面就异步拉一次；失败可重试，不因为切页签卡在 loading。
  function loadGameVersions() {
    if (gameVersionsLoading) return
    setGameVersionsLoading(true)
    setGameVersionsError(false)
    void listGameVersions()
      .then((list) => setGameVersions(list))
      .catch(() => setGameVersionsError(true))
      .finally(() => setGameVersionsLoading(false))
  }

  useEffect(() => {
    if (gameVersions.length === 0) loadGameVersions()
    // 只跑一次；重试走按钮
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // 回到下载页且没有结果时，用上次条件恢复（命中会话缓存，不发请求）。
  useEffect(() => {
    if (tab !== "remote" || netPack !== null) return
    if (cards.length > 0) return
    const params: AppliedSearch = applied ?? {
      source: "all",
      query: "",
      game: "all",
      loader: "all",
    }
    if (!applied) {
      lastApplied = params
      setApplied(params)
    }
    void loadPage(true, params)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, netPack])

  // 打开项目详情时拉版本列表。
  useEffect(() => {
    if (!netPack) return
    let cancelled = false
    setVersions([])
    setVersionsLoading(true)
    void (async () => {
      try {
        const list = await listVersions(netPack.provider, netPack.id)
        if (!cancelled) setVersions(list)
      } catch {
        if (!cancelled) onToast?.(t("new.loadVersionsFailed"), "bad")
      } finally {
        if (!cancelled) setVersionsLoading(false)
      }
    })()
    return () => {
      cancelled = true
    }
    // onToast 每次渲染都是新函数，不进依赖避免重复请求
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [netPack])

  // 批量把远程图标换成本地协议地址；失败的回退色块。
  useEffect(() => {
    const urls = [...cards.map((card) => card.iconUrl), netPack?.iconUrl ?? null].filter(
      (url): url is string => !!url && !icons[url],
    )
    if (urls.length === 0) return
    let cancelled = false
    void resolveIcons(urls).then((list) => {
      if (cancelled) return
      setIcons((prev) => {
        const next = { ...prev }
        urls.forEach((url, index) => {
          next[url] = list[index] ?? null
        })
        return next
      })
    })
    return () => {
      cancelled = true
    }
    // icons 不进依赖：解析完成后不应再次触发
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cards, netPack])

  // Esc 逐层返回：网络实例详情 → 「下载」列表；自定义页的安装屏 → 版本清单。
  // 安装确认框与下拉面板优先级更高，会先吃掉这次按键（见 ui/useEscape）。
  useEscape(() => {
    if (netPack !== null) {
      setNetPack(null)
      return true
    }
    if (target !== null) {
      setTarget(null)
      return true
    }
    return false
  })

  const releaseOnly = mcGroup === "release"
  const versionsOf = (l: LoaderId) => (releaseOnly ? loaderVersions[l][mc] || [] : [])
const loaderLabel = (l: LoaderId) =>
  loaderRows.find((r) => r.id === l)?.label || t("new.vanilla")
const loaderText =
  loader === "vanilla" ? t("new.vanilla") : loaderLabel(loader) + (loaderVer ? " " + loaderVer : "")

  const enterCustom = (v: string, group: string) => {
    setTarget({ v, group })
    setMc(v)
    setMcGroup(group)
    setLoader("vanilla")
    setLoaderVer("")
    setOpenLoader(null)
    setCustomName(v)
  }

  const backToList = () => {
    setTarget(null)
    setOpenLoader(null)
  }

  const pickLoaderVersion = (l: LoaderId, ver: string) => {
    setLoader(l)
    setLoaderVer(ver)
    setOpenLoader(null)
  }

  const clearLoader = () => {
    setLoader("vanilla")
    setLoaderVer("")
    setOpenLoader(null)
  }

  const PAGE_SIZE = 20

  async function loadPage(reset: boolean, params: AppliedSearch, force = false) {
    const requestId = ++reqId.current
    const targets: Provider[] =
      params.source === "all" ? ["curseforge", "modrinth"] : [params.source]
    if (reset) {
      offsets.current = {}
      totals.current = {}
      lastOffsets = {}
      lastTotals = {}
      setLoading(true)
    } else {
      setLoadingMore(true)
    }
    setLoadError(false)
    try {
      // 组件重挂载后 ref 可能丢过；用已加载条数兜底，避免又从 0 拉一遍。
      const requested: Record<string, number> = {}
      for (const provider of targets) {
        requested[provider] = reset
          ? 0
          : Math.max(
              offsets.current[provider] ?? 0,
              cards.filter((card) => card.provider === provider).length,
            )
      }
      const results = await Promise.allSettled(
        targets.map((provider) =>
          searchPage({
            provider,
            query: params.query,
            gameVersion: params.game === "all" ? null : params.game,
            loader: params.loader === "all" ? null : params.loader,
            limit: PAGE_SIZE,
            offset: requested[provider],
            force,
          }),
        ),
      )
      if (requestId !== reqId.current) return
      const failed = targets.filter((_, index) => results[index].status === "rejected")
      const pages = results.flatMap((r) => (r.status === "fulfilled" ? [r.value] : []))
      setFailedSources(failed)
      if (pages.length === 0) {
        if (reset) {
          setLoadError(true)
          setTotal(0)
        }
        return
      }
      setLoadError(false)

      const base = reset ? [] : cards
      const seen = new Set(base.map((card) => `${card.provider}:${card.id}`))
      const next = [...base]
      let added = 0
      for (const page of pages) {
        offsets.current[page.provider] = requested[page.provider] + page.items.length
        totals.current[page.provider] = page.total
        for (const card of page.items) {
          const key = `${card.provider}:${card.id}`
          if (seen.has(key)) continue
          seen.add(key)
          next.push(card)
          added += 1
        }
      }

      lastCards = next
      lastOffsets = { ...offsets.current }
      lastTotals = { ...totals.current }
      setCards(next)
      const sum = Object.values(totals.current).reduce((a, b) => a + b, 0)
      const value = !reset && added === 0 ? next.length : sum
      lastTotal = value
      setTotal(value)
    } catch {
      if (requestId === reqId.current && reset) setLoadError(true)
    } finally {
      if (requestId === reqId.current) {
        setLoading(false)
        setLoadingMore(false)
      }
    }
  }

  const runSearch = (force = false) => {
    const params: AppliedSearch = {
      source,
      query,
      game: mcFilter,
      loader: loaderFilter,
    }
    lastApplied = params
    setApplied(params)
    void loadPage(true, params, force)
  }

  // 语言切换要实时生效，这里不缓存（几百项，重算可忽略）。
  const mcOptions = (() => {
    const fallback = ["1.21.8", "1.21.4", "1.20.1", "1.16.5", "1.12.2"]
    const source = gameVersions.length
      ? [
          ...gameVersions.filter((v) => v.kind === "snapshot").slice(0, 5),
          ...gameVersions.filter((v) => v.kind !== "snapshot"),
        ]
      : fallback.map((version) => ({ version, kind: "release" }))
    const options = [{ value: "all", label: t("new.allVersions") }]
    const seen = new Set<string>()
    for (const item of source) {
      if (seen.has(item.version)) continue
      seen.add(item.version)
      options.push({
        value: item.version,
        label:
          item.kind === "snapshot"
            ? `${item.version}${t("new.snapshotSuffix")}`
            : item.version,
      })
    }
    return options
  })()

  const shown = cards

  const startCustom = () => {
    const name = customName.trim() || mc
    onToast?.(t("new.downloadStarted", { name, loader: loaderText }), "good")
  }

  // 版本清单来自来源站点；最新版 / 正式版 / 预览版都按真实顺序生成。
  const listGroups: VersionGroup[] = (() => {
    const releases = gameVersions.filter((v) => v.kind === "release")
    const snapshots = gameVersions.filter((v) => v.kind === "snapshot")
    const item = (v: GameVersionInfo, kind: "release" | "snapshot"): VersionItem => ({
      v: v.version,
      date: dateOf(v.date),
      kind,
    })
    const latest: VersionItem[] = []
    if (releases[0]) latest.push({ ...item(releases[0], "release"), tag: "latestRelease" })
    if (snapshots[0]) latest.push({ ...item(snapshots[0], "snapshot"), tag: "latestSnapshot" })
    return [
      { key: "latest", label: "new.latestVersion", items: latest },
      {
        key: "release",
        label: "new.groupRelease",
        items: releases.map((v) => item(v, "release")),
      },
      {
        key: "snapshot",
        label: "new.groupSnapshot",
        items: snapshots.slice(0, snapshotLimit).map((v) => item(v, "snapshot")),
      },
    ]
  })()
  const snapshotTotal = gameVersions.filter((v) => v.kind === "snapshot").length

  const customList = (
    <div className="flex flex-col gap-3">
      <Card className="overflow-hidden">
        {gameVersionsLoading && gameVersions.length === 0 ? (
          <div className="px-4 py-6 text-[12px] text-ink-faint">{t("new.loadingVersions")}</div>
        ) : gameVersionsError && gameVersions.length === 0 ? (
          <div className="flex items-center gap-3 px-4 py-6">
            <span className="text-[12px] text-ink-faint">{t("new.loadVersionsFailed")}</span>
            <Button size="sm" className="ml-auto" onClick={loadGameVersions}>
              {t("new.retry")}
            </Button>
          </div>
        ) : null}
        {listGroups.map((g, gi) => {
          const open = !!groupsOpen[g.key]
          return (
            <div key={g.key} className={gi > 0 ? "border-t border-line-soft" : ""}>
              <button
                type="button"
                aria-expanded={open}
                onClick={() => setGroupsOpen((prev) => ({ ...prev, [g.key]: !prev[g.key] }))}
                className="flex w-full items-center gap-2.5 px-4 py-3 text-left transition-colors duration-150 hover:bg-white/[0.02]"
              >
                <span className="text-[13px] text-ink">{t(g.label)}</span>
                <IconChevron
                  size={14}
                  className={
                    "ml-auto shrink-0 text-ink-faint transition-transform duration-150 " +
                    (open ? "rotate-180" : "")
                  }
                />
              </button>
              {open ? (
                <div className="pb-1.5">
                  {g.items.map((it) => (
                    <VersionRow
                      key={it.v}
                      v={it.v}
                      date={it.date}
                      tag={it.tag}
                      kind={it.kind}
                      onClick={() =>
                        enterCustom(it.v, it.kind === "snapshot" ? "snapshot" : "release")
                      }
                    />
                  ))}
                  {g.key === "snapshot" && snapshotTotal > snapshotLimit ? (
                    <div className="px-4 pt-1 pb-2">
                      <Button size="sm" onClick={() => setSnapshotLimit((value) => value + 50)}>
                        {t("new.loadMore")}
                      </Button>
                    </div>
                  ) : null}
                </div>
              ) : null}
            </div>
          )
        })}
      </Card>
    </div>
  )

  const customInstall = (
    <div className="flex flex-col gap-3">
      <Card className="overflow-hidden">
        <div className="flex items-center gap-3 px-4 py-3">
          <button
            type="button"
            aria-label={t("new.backToVersions")}
            onClick={backToList}
            className="grid h-7 w-7 shrink-0 place-items-center rounded-md border border-line-soft text-ink-dim transition-colors duration-150 hover:bg-white/[0.05] hover:text-ink"
          >
            <IconBack size={14} />
          </button>
          <span className="grid h-7 w-7 shrink-0 place-items-center rounded-sm border border-line-soft bg-[linear-gradient(180deg,#74b356_42%,#6b4a30_42%)]" />
          <Input
            value={customName}
            onChange={(e) => setCustomName(e.target.value)}
            placeholder={mc}
            className="flex-1"
          />
          <Tag tone="neutral">Minecraft {mc}</Tag>
        </div>
      </Card>

      <Card className="overflow-hidden">
        <button
          type="button"
          onClick={clearLoader}
          className="flex w-full items-center gap-3 px-4 py-3 text-left transition-colors duration-150 hover:bg-white/[0.03]"
        >
          <span className="text-[13px] text-ink">{t("new.vanilla")}</span>
                    <span className={"text-[11.5px] " + (loader === "vanilla" ? "text-primary" : "text-ink-faint")}>
            {loader === "vanilla" ? t("new.noLoader") : t("new.canAdd")}
          </span>
                    {loader === "vanilla" ? <IconCheck size={13} className="text-primary" /> : null}
        </button>

        {loaderRows.map((row) => {
          const vs = versionsOf(row.id)
          const available = vs.length > 0
          const active = loader === row.id
          const open = openLoader === row.id
          const status = !available
            ? t("new.none")
            : active
              ? t("new.selected", { ver: loaderVer })
              : t("new.canAdd")
          return (
            <div key={row.id} className="border-t border-line-soft">
              <button
                type="button"
                disabled={!available}
                onClick={() => setOpenLoader(open ? null : row.id)}
                className={
                  "flex w-full items-center gap-3 px-4 py-3 text-left transition-colors duration-150 " +
                  (available ? "hover:bg-white/[0.03]" : "cursor-default")
                }
              >
                <span className={"text-[13px] " + (available ? "text-ink" : "text-ink-faint/70")}>{row.label}</span>
                <span
                  className={
                      "text-[11.5px] " + (active ? "text-primary" : available ? "text-ink-faint" : "text-ink-faint/60")
                  }
                >
                  {status}
                </span>
                    {active ? <IconCheck size={13} className="text-primary" /> : null}
                <IconChevron
                  size={14}
                  className={
                    "ml-auto shrink-0 text-ink-faint/70 transition-transform duration-150 " +
                    (open ? "rotate-180" : "-rotate-90")
                  }
                />
              </button>
              {open ? (
                <div className="flex flex-wrap gap-2 px-4 pb-3.5">
                  {vs.map((v) => (
                    <LoaderChip
                      key={v}
                      v={v}
                      active={loader === row.id && loaderVer === v}
                      onPick={() => pickLoaderVersion(row.id, v)}
                    />
                  ))}
                </div>
              ) : null}
            </div>
          )
        })}

        <div className="flex items-center gap-3 border-t border-line-soft px-4 py-3">
          <span className="text-[13px] text-ink-faint/70">OptiFine</span>
          <span className="text-[11.5px] text-ink-faint/60">{t("new.none")}</span>
          <span className="ml-auto text-[11px] text-ink-faint/60">{t("new.optifineNote")}</span>
        </div>
      </Card>

      <div className="flex flex-col items-center gap-2.5 pt-2 pb-4">
        <Button
          variant="primary"
          size="md"
          icon={<IconPlay size={14} />}
          onClick={startCustom}
          className="min-w-[176px] justify-center"
        >
          {t("new.startDownload")}
        </Button>
      </div>
    </div>
  )

  const versionGroups = groupVersions(versions)
  const pickedSize = picked
    ? formatSize((picked.files.find((f) => f.primary) ?? picked.files[0])?.size ?? 0)
    : "—"
  const pickedMc = picked?.gameVersions[0] ?? "—"

  const pickVersion = (version: PackVersion) => {
    setInstName(netPack ? netPack.name : version.name)
    setPicked(version)
  }

  const runInstall = async () => {
    if (!netPack || !picked) return
    const provider = netPack.provider
    const projectId = netPack.id
    const versionId = picked.versionId
    const name = instName.trim() || netPack.name
    const taskId = newTaskId("install")
    upsertTask({
      id: taskId,
      kind: "install",
      title: name,
      step: "resolve",
      steps: INSTALL_STEPS,
      done: 0,
      total: INSTALL_STEPS.length,
      state: "running",
      error: null,
      icon: netPack.iconUrl,
    })
    setInstalling(true)
    // 确认框立刻关闭，进度交给右下角任务胶囊。
    setPicked(null)
    try {
      await installPack(provider, projectId, versionId, name, taskId)
      onInstalled?.()
      onToast?.(t("install.done", { name }), "good")
    } catch (e) {
      const code =
        e && typeof e === "object" && "code" in e ? (e as { code: string }).code : "unknown"
      // 后端已经发过 failed 事件就不要再覆盖：覆盖会把 done/步骤打回起点。
      failTask(taskId, code)
      onToast?.(errorMessage(code), "bad")
    } finally {
      setInstalling(false)
    }
  }

  /** 来源网站上的项目地址，复制链接与「转到」按钮共用。 */
  const projectUrl =
    netPack === null
      ? ""
      : (netPack.url ??
        (netPack.provider === "curseforge"
          ? "https://www.curseforge.com/minecraft/modpacks/"
          : "https://modrinth.com/modpack/") + (netPack.slug ?? netPack.id))

  const copyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text)
      onToast?.(t("new.copyOk", { label }), "good")
    } catch {
      onToast?.(t("new.copyFail", { text }), "bad")
    }
  }

  const netDetail = netPack === null ? null : (
    <>
      <div className="mb-3">
        <Button size="sm" variant="ghost" icon={<IconBack size={14} />} onClick={() => setNetPack(null)}>
          {t("new.backToDownload")}
        </Button>
      </div>

      <div className="mb-4 flex items-center gap-3">
        <PackIcon
          src={netPack.iconUrl ? (icons[netPack.iconUrl] ?? null) : null}
          remote={netPack.iconUrl}
          name={netPack.name}
          size={44}
        />
        <div className="min-w-0">
          <div className="flex min-w-0 items-center gap-2">
            <h1 className="min-w-0 truncate text-[19px] font-medium text-ink">{netPack.name}</h1>
            <InfoPill source={netPack.provider} />
          </div>
          <div className="mt-2 flex items-center gap-2">
            <Button
              size="sm"
              variant="secondary"
              icon={<IconExternal size={14} />}
              onClick={() => {
                void (async () => {
                  try {
                    const { invoke } = await import("@tauri-apps/api/core")
                    await invoke("open_external", { url: projectUrl })
                  } catch {
                    onToast?.(t("new.openFailed"), "bad")
                  }
                })()
              }}
            >
              {t("new.goTo", {
                source: netPack.provider === "curseforge" ? "CurseForge" : "Modrinth",
              })}
            </Button>
            <Button
              size="sm"
              variant="secondary"
              icon={<IconCopy size={14} />}
              onClick={() => copyText(projectUrl, t("new.copyProjectUrl"))}
            >
              {t("new.copyProjectUrl")}
            </Button>
            <Button
              size="sm"
              variant="secondary"
              icon={<IconCopy size={14} />}
              onClick={() => copyText(netPack.name, t("new.copyName"))}
            >
              {t("new.copyName")}
            </Button>
          </div>
        </div>
      </div>

      <Card className="mb-4 px-4 py-2.5">
        <div className="grid gap-x-10 md:grid-cols-2">
          <div className="min-w-0">
            <KeyValue
              k={t("new.updatedAt")}
              v={
                <span className="tnum">
                  {netPack.updatedAt ? `${dateOf(netPack.updatedAt)} · ${relTime(netPack.updatedAt)}` : "—"}
                </span>
              }
            />
            <KeyValue k={t("new.projectId")} v={<span className="tnum">{netPack.id}</span>} />
          </div>
          <div className="min-w-0">
            <KeyValue
              k={t("new.loaderLabel")}
              v={<InfoPill>{netPack.loaders[0] ?? "—"}</InfoPill>}
            />
          </div>
        </div>
      </Card>

      <Card className="overflow-hidden">
        {versionsLoading ? (
          <div className="px-4 py-6 text-[12px] text-ink-faint">{t("new.loadingVersions")}</div>
        ) : versionGroups.length === 0 ? (
          <div className="px-4 py-6 text-[12px] text-ink-faint">{t("new.noVersions")}</div>
        ) : null}
        {versionGroups.map((g, gi) => {
          const open = filesOpen[g.mc] ?? gi === 0
          return (
            <div key={g.mc} className={gi > 0 ? "border-t border-line-soft" : ""}>
              <button
                type="button"
                aria-expanded={open}
                onClick={() => setFilesOpen((prev) => ({ ...prev, [g.mc]: !open }))}
                className="flex w-full items-center gap-2.5 px-4 py-3 text-left transition-colors duration-150 hover:bg-white/[0.02]"
              >
                <span className="text-[13px] text-ink">Minecraft {g.mc}</span>
                <IconChevron
                  size={14}
                  className={"ml-auto shrink-0 text-ink-faint transition-transform duration-150 " + (open ? "rotate-180" : "")}
                />
              </button>
              {open ? (
                <div className="pb-1.5">
                  {g.items.map((f) => (
                    <ListRow
                      key={f.id}
                      leading={<span className="grid h-8 w-8 place-items-center rounded-md border border-line-soft bg-bg-elev2 text-ink-faint"><IconFile size={14} /></span>}
                      title={<span className="font-mono">{f.label}</span>}
                      subtitle={
                        <span className="flex items-center gap-1.5">
                          <InfoPill mono>{dateOf(f.date)}</InfoPill>
                          <InfoPill mono>{f.size}</InfoPill>
                        </span>
                      }
                      onRowClick={() => pickVersion(f.version)}
                    />
                  ))}
                </div>
              ) : null}
            </div>
          )
        })}
      </Card>

      <Dialog
        open={picked !== null}
        title={
          picked
            ? t("new.installPicked", {
                name: netPack.name,
                ver: picked.name || picked.versionNumber,
              })
            : t("new.installTitle")
        }
        confirmLabel={installing ? t("install.importing") : t("new.startInstall")}
        confirmDisabled={installing}
        onCancel={() => setPicked(null)}
        onConfirm={() => void runInstall()}
      >
        {picked ? (
          <div className="flex flex-col gap-3">
            <label className="flex flex-col gap-1.5">
              <span className="text-[12px] text-ink-dim">{t("new.instanceNameLabel")}</span>
              <Input
                value={instName}
                onChange={(e) => setInstName(e.target.value)}
                placeholder={t("new.instanceNamePlaceholder")}
              />
            </label>
            <div className="rounded-md border border-line-soft bg-bg/40 px-3 py-2.5">
              <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-[11.5px] text-ink-faint">
                <span>
                  Minecraft <span className="font-mono text-ink-dim">{pickedMc}</span>
                </span>
                <span>
                  {t("new.versionLabel")}{" "}
                  <span className="font-mono text-ink-dim">{picked.name || picked.versionNumber}</span>
                </span>
                <span className="tnum">{t("new.sizeApprox", { size: pickedSize })}</span>
              </div>
            </div>
          </div>
        ) : null}
      </Dialog>
    </>
  )

  /** 网络实例详情是整页（下载页的页头与二级页签都不出现），返回按钮在左上角。 */
  if (netPack !== null) return <>{netDetail}</>

  return (
    <>
      <PageChrome>
        <PageHeader
          title={t("new.title")}
          meta={t("new.meta")}
        />

        <SubDock
          value={tab}
          onChange={setTab}
          items={tabs.map((item) => ({ ...item, label: t(item.label) }))}
        />
      </PageChrome>

      {tab === "custom" ? <>{target === null ? customList : customInstall}</> : null}

      {tab === "local" ? (
        <Card className="border-dashed">
          <div className="flex flex-col items-center justify-center px-6 py-20 text-center">
            <span className="grid h-11 w-11 place-items-center rounded-lg border border-line-soft bg-bg-elev2 text-ink-dim">
              <IconFile size={20} />
            </span>
            <div className="mt-3 text-[13px] text-ink">{t("new.dropTitle")}</div>
            <div className="my-3 text-[11.5px] text-ink-faint">{t("new.or")}</div>
            <Button icon={<IconFile size={14} />} onClick={onInstallFromFile}>
              {t("new.chooseFile")}
            </Button>
          </div>
        </Card>
      ) : null}

      {tab === "remote" ? (
        netPack === null ? (
          <>
            <div className="mb-3 flex flex-col gap-2">
              <div className="flex items-center gap-2">
                <SearchInput
                  placeholder={t("new.searchPlaceholder")}
                  value={query}
                  onChange={setQuery}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") runSearch()
                  }}
                  className="flex-1"
                />
                <Button
                  variant="primary"
                  icon={<IconSearch size={14} />}
                  onClick={() => runSearch()}
                >
                  {t("new.searchBtn")}
                </Button>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <Select
                  value={mcFilter}
                  onChange={setMcFilter}
                  options={mcOptions.map((o) => ({ ...o, label: t(o.label) }))}
                />
                <Select
                  value={loaderFilter}
                  onChange={setLoaderFilter}
                  options={loaderOptions.map((o) => ({ ...o, label: t(o.label) }))}
                />
                <Select
                  value={source}
                  onChange={(v) => setSource(v as Source)}
                  options={sourceOptions.map((o) => ({ ...o, label: t(o.label) }))}
                />
                {total > 0 ? (
                  <span className="tnum text-[11.5px] text-ink-faint">
                    {t("new.resultCount", { count: total })}
                  </span>
                ) : null}
                {gameVersionsLoading ? (
                  <span className="text-[11.5px] text-ink-faint">{t("new.loadingVersions")}</span>
                ) : null}
              </div>
            </div>

            {loading && shown.length === 0 ? (
              <ListSkeleton />
            ) : loadError && shown.length === 0 ? (
              <Card className="px-6 py-12 text-center">
                <p className="text-[13px] text-ink">{t("new.loadFailed")}</p>
                <Button className="mt-3" onClick={() => runSearch(true)}>
                  {t("new.retry")}
                </Button>
              </Card>
            ) : shown.length === 0 ? (
              <EmptyState title={t("new.emptyTitle")} />
            ) : (
              <>
                {loading ? (
                  <div className="mb-2 h-0.5 w-full overflow-hidden rounded bg-primary/15">
                    <div className="h-full w-1/3 animate-pulse rounded bg-primary" />
                  </div>
                ) : null}
                {failedSources.length > 0 ? (
                  <div className="mb-2 flex items-center gap-3 rounded-xl border border-warning/40 bg-bg-elev px-4 py-2.5">
                    <span className="text-[11.5px] text-ink-dim">
                      {t("new.partialError", {
                        sources: failedSources.map(sourceName).join(" / "),
                      })}
                    </span>
                    <Button size="sm" className="ml-auto" onClick={() => runSearch(true)}>
                      {t("new.retry")}
                    </Button>
                  </div>
                ) : null}
                <Card className="overflow-hidden">
                  {shown.map((p, i) => (
                    <ListRow
                    key={p.id}
                    size="lg"
                    separated={i > 0}
                    leading={
                      <PackIcon
                        src={p.iconUrl ? (icons[p.iconUrl] ?? null) : null}
                        remote={p.iconUrl}
                        name={p.name}
                        size={48}
                      />
                    }
                    title={p.name}
                    subtitle={
                      <span className="grid w-fit grid-cols-[110px_96px_130px_100px] items-center gap-x-4">
                        <Tag tone="neutral" className="tnum justify-self-start">
                          {t("new.downloads", { count: compactNumber(p.downloads) })}
                        </Tag>
                        <Tag tone="neutral" className="justify-self-start">
                          {packLoaderText(p.loaders)}
                        </Tag>
                        <Tag tone="neutral" className="tnum justify-self-start">
                          {t("new.updated", { time: relTime(p.updatedAt) })}
                        </Tag>
                        <InfoPill source={p.provider} className="justify-self-start" />
                      </span>
                    }
                    onRowClick={() => setNetPack(p)}

                    />
                  ))}
                </Card>
              </>
            )}

            {!loading && shown.length > 0 && shown.length < total ? (
              <div className="mt-3 flex justify-center">
                <Button
                  onClick={() => applied && void loadPage(false, applied)}
                  disabled={loadingMore}
                >
                  {loadingMore ? t("new.loadingMore") : t("new.loadMore")}
                </Button>
              </div>
            ) : null}
          </>
        ) : (
          netDetail
        )
      ) : null}

    </>
  )
}
