import type { ReactNode } from "react"
import { useState } from "react"
import {
  Button,
  Card,
  Dialog,
  Divider,
  Input,
  KeyValue,
  ListRow,
  Panel,
  RadioGroup,
  PageChrome,
  SearchInput,
  Section,
  SortMenu,
  Segmented,
  Select,
  Switch,
  Tag,
} from "../ui"
import { naturalDir } from "../ui/SortMenu"
import type { SortDir } from "../ui/SortMenu"
import {
  IconBack,
  IconBrowse,
  IconFile,
  IconFolder,
  IconMods,
  IconPlay,
  IconPlus,
  IconRefresh,
  IconTrash,
} from "../components/Icons"
import { PackArt } from "../components/PackArt"
import { InfoPill, sourceOf } from "../components/InfoPill"
import { instanceById } from "../data/instances"
import type { Instance } from "../data/instances"
import { t } from "../i18n"
import {
  backups,
  browseLists,
  datapacks,
  mods,
  resourcepacks,
  saves,
  shaders,
  shots,
  upstreamVersions,
} from "../data/instanceDetailMock"
import type { BrowseItem } from "../data/instanceDetailMock"

type SectionId = "overview" | "settings" | "content" | "sync" | "backup" | "export"
type ContentKind = "saves" | "mods" | "resourcepacks" | "shaders" | "datapacks" | "screenshots"

const sections: { value: SectionId; label: string; count?: number }[] = [
  { value: "overview", label: "detail.sections.overview" },
  { value: "settings", label: "detail.sections.settings" },
  { value: "content", label: "detail.sections.content" },
  { value: "sync", label: "detail.sections.sync" },
  { value: "backup", label: "detail.sections.backup" },
  { value: "export", label: "detail.sections.export" },
]

/**
 * 内容页五个三级页签。
 * 数量**不挂在页签上**（2026-11-19 决策 Q1）：页签只写分类名，数量放到页签下面单独一行。
 * 这样页签本身保持等高、读起来是一排"分类"，而不是一排"分类 + 数字"。
 */
const contentKinds: { value: ContentKind; label: string }[] = [
  { value: "saves", label: "detail.kinds.saves" },
  { value: "mods", label: "detail.kinds.mods" },
  { value: "resourcepacks", label: "detail.kinds.resourcepacks" },
  { value: "shaders", label: "detail.kinds.shaders" },
  { value: "datapacks", label: "detail.kinds.datapacks" },
  { value: "screenshots", label: "detail.kinds.screenshots" },
]

/** 体积字符串（"412 MB" / "6.9 GB"）换成分钟可比的大小，用于排序。 */
const sizeMB = (s: string) => {
  const n = parseFloat(s) || 0
  return /gb/i.test(s) ? n * 1024 : n
}

/** 排序口径：各分类能排的字段不一样，所以选项按分类给，第一项就是默认。 */
const sortOptionsOf: Record<ContentKind, { value: string; label: string }[]> = {
  saves: [
    { value: "recent", label: "detail.sort.recent" },
    { value: "name", label: "detail.sort.name" },
    { value: "size", label: "detail.sort.size" },
  ],
  mods: [
    { value: "added", label: "detail.sort.added" },
    { value: "name", label: "detail.sort.name" },
    { value: "file", label: "detail.sort.file" },
  ],
  resourcepacks: [
    { value: "name", label: "detail.sort.name" },
    { value: "size", label: "detail.sort.size" },
  ],
  shaders: [
    { value: "name", label: "detail.sort.name" },
    { value: "size", label: "detail.sort.size" },
  ],
  datapacks: [
    { value: "name", label: "detail.sort.name" },
    { value: "size", label: "detail.sort.size" },
  ],
  screenshots: [
    { value: "recent", label: "detail.sort.latest" },
    { value: "name", label: "detail.sort.file" },
  ],
}

/**
 * 「浏览并下载」里的候选。
 * 真实实现走 CurseForge / Modrinth 搜索接口，并且必须带上当前实例的 Minecraft 版本与加载器过滤 ——
 * 这就是为什么这类下载不能放在一级「下载」页：那里没有"装进哪个实例"这个前提。
 */
/** 备份和克隆的两个三级页签。 */
type BackupTab = "backup" | "clone"
const backupTabs: { value: BackupTab; label: string }[] = [
  { value: "backup", label: "detail.backupTabs.backup" },
  { value: "clone", label: "detail.backupTabs.clone" },
]

/** 设置页的一行：左边文字，右边控件。 */
function Row({
  label,
  hint,
  children,
}: {
  label: string
  hint?: string
  children: ReactNode
}) {
  return (
    <div className="flex items-start justify-between gap-6 border-b border-line-soft px-4 py-3 last:border-0">
      <div className="min-w-0">
        <div className="text-[12.5px] text-ink">{label}</div>
        {hint ? <div className="mt-0.5 text-[11px] leading-relaxed text-ink-faint">{hint}</div> : null}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  )
}

const kindIcon: Record<ContentKind, ReactNode> = {
  saves: <IconFolder size={14} />,
  mods: <IconMods size={14} />,
  resourcepacks: <IconFile size={14} />,
  shaders: <IconFile size={14} />,
  datapacks: <IconFile size={14} />,
  screenshots: <IconFile size={14} />,
}

/**
 * 克隆面板：把当前实例复制成一个新实例。
 * 唯一会同时存在两个实例的场景就是它 —— 大版本跳跃（1.20.1 → 1.21）先克隆、在新实例上换版本，
 * 旧实例原样留着当回退点，所以这里不提供"删掉旧实例"的任何入口。
 */
function ClonePanel({
  instName,
  onToast,
}: {
  instName: string
  onToast?: (text: string, tone?: "neutral" | "good" | "bad") => void
}) {
  const [cloneName, setCloneName] = useState(t("detail.clone.defaultName", { name: instName }))
  const [target, setTarget] = useState("E:" + String.fromCharCode(92) + "MineCraft" + String.fromCharCode(92) + "instances")
  const [withSaves, setWithSaves] = useState(true)
  const [withShots, setWithShots] = useState(false)
  const [withLogs, setWithLogs] = useState(false)
  const [cloned, setCloned] = useState<string | null>(null)

  const est = (6.8 + (withSaves ? 0.55 : 0) + (withShots ? 0.04 : 0) + (withLogs ? 0.01 : 0)).toFixed(2)

  return (
    <div className="flex flex-col gap-3">
      <Card className="overflow-hidden">
        <Row label={t("detail.clone.nameLabel")} hint={t("detail.clone.nameHint")}>
          <Input value={cloneName} onChange={(e) => setCloneName(e.target.value)} className="w-64" />
        </Row>
        <Row label={t("detail.clone.targetLabel")} hint={t("detail.clone.targetHint")}>
          <Input value={target} onChange={(e) => setTarget(e.target.value)} className="w-[320px]" />
        </Row>
      </Card>

      <Card className="overflow-hidden">
        <Row label={t("detail.clone.savesLabel")} hint={t("detail.clone.savesHint")}>
          <Switch checked={withSaves} onChange={setWithSaves} label={t("detail.clone.savesSwitch")} />
        </Row>
        <Row label={t("detail.clone.shotsLabel")} hint={t("detail.clone.shotsHint")}>
          <Switch checked={withShots} onChange={setWithShots} label={t("detail.clone.shotsSwitch")} />
        </Row>
        <Row label={t("detail.clone.logsLabel")} hint={t("detail.clone.logsHint")}>
          <Switch checked={withLogs} onChange={setWithLogs} label={t("detail.clone.logsSwitch")} />
        </Row>
      </Card>

      <Card padded>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="text-[11.5px] text-ink-faint">
            {t("detail.clone.estimate", { size: est })}
          </div>
          <div className="flex items-center gap-2">
            <Button size="sm" variant="ghost">
              {t("detail.clone.openTarget")}
            </Button>
            <Button
              size="sm"
              variant="primary"
              icon={<IconPlus size={14} />}
              onClick={() => {
                const next =
                  cloneName.trim() || t("detail.clone.fallbackName", { name: instName })
                setCloned(next)
                onToast?.(t("detail.clone.toastCreated", { name: next }), "good")
              }}
            >
              {t("detail.clone.start")}
            </Button>
          </div>
        </div>
      </Card>

      {cloned ? (
        <Card padded>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-0 text-[12px] text-ink">
              {t("detail.clone.created", { name: cloned })}
              <span className="ml-2 text-[11.5px] text-ink-faint">
                {t("detail.clone.createdDesc")}
              </span>
            </div>
            <Button size="sm" variant="ghost" icon={<IconFile size={14} />}>
              {t("detail.clone.viewNew")}
            </Button>
          </div>
        </Card>
      ) : null}

    </div>
  )
}

/** 删除失败只展示码对应文案，原始 detail 在日志里（`T1`）。 */
function deleteErrorText(code: string) {
  const key = `detail.overview.deleteError.${code}`
  const text = t(key)
  return text === key ? t("detail.overview.deleteError.unknown") : text
}

export function InstanceDetail({
  id,
  instance,
  onBack,
  onDeleted,
  onToast,
}: {
  id: string
  instance?: Instance
  onBack: () => void
  onDeleted?: () => void
  onToast?: (text: string, tone?: "neutral" | "good" | "bad") => void
}) {
  const inst = instance ?? instanceById(id)!
  const [section, setSection] = useState<SectionId>("overview")
  const [kind, setKind] = useState<ContentKind>("saves")
  const [query, setQuery] = useState("")
  const [syncTab, setSyncTab] = useState<"pack" | "keys">("pack")
  const [keyMode, setKeyMode] = useState("keep")
  const [optMode, setOptMode] = useState("keep")
  const [srvMode, setSrvMode] = useState("keep")
  const [name, setName] = useState(inst.name)
  const [mem, setMem] = useState("8192")
  const [deleteOpen, setDeleteOpen] = useState(false)
  const [deleteBusy, setDeleteBusy] = useState<"trash" | "hard" | null>(null)

  const removeInstance = async (mode: "trash" | "hard") => {
    setDeleteBusy(mode)
    try {
      const { invoke } = await import("@tauri-apps/api/core")
      await invoke(mode === "trash" ? "trash_instance" : "delete_instance", { id })
      onToast?.(
        mode === "trash"
          ? t("detail.overview.trashed", { name: inst.name })
          : t("detail.overview.deleted", { name: inst.name }),
        "good",
      )
      setDeleteOpen(false)
      onDeleted?.()
    } catch (e) {
      const code =
        e && typeof e === "object" && "code" in e
          ? (e as { code: string }).code
          : "unknown"
      onToast?.(deleteErrorText(code), "bad")
    } finally {
      setDeleteBusy(null)
    }
  }
  const [jvm, setJvm] = useState("-XX:+UseG1GC -XX:MaxGCPauseMillis=50")
  const [java, setJava] = useState("auto")
  const [minOnLaunch, setMinOnLaunch] = useState(true)
  const [keep, setKeep] = useState("3")
  const [backupTab, setBackupTab] = useState<BackupTab>("backup")
  const [backupLog, setBackupLog] = useState(backups)
  const [modList, setModList] = useState(mods)
  const [rpList, setRpList] = useState(resourcepacks)
  const [shList, setShList] = useState(shaders)
  const [dpList, setDpList] = useState(datapacks)
  const [browsing, setBrowsing] = useState(false)
  /** 当前分类的排序口径；换分类时回落到该分类的第一项（各分类可排的字段不同）。 */
  const [ckSort, setCkSort] = useState<string>(sortOptionsOf.saves[0].value)
  /** 升序/降序。切字段时回到该字段的天然方向：时间类从新到旧，名称与体积从小到大。 */
  const [ckDir, setCkDir] = useState<SortDir>(naturalDir(sortOptionsOf.saves[0].value))
  const [browseQuery, setBrowseQuery] = useState("")

  /** 整包备份 / 存档备份都只是往历史里插一条 —— mock 阶段让按钮真的点得动，接后端后换成真实的备份任务。 */
  const doPackBackup = () => {
    setBackupLog((prev) => [
      {
        time: t("time.justNow"),
        kind: t("detail.backup.manualKind"),
        scope: "pack",
        size: "321 MB",
        note: t("detail.backup.manualNote"),
      },
      ...prev,
    ])
    onToast?.(t("detail.backup.toastPackStarted"), "good")
  }
  const doSaveBackup = (s: { name: string; size: string }) => {
    setBackupLog((prev) => [
      {
        time: t("time.justNow"),
        kind: t("detail.backup.manualKind"),
        scope: "save",
        size: s.size,
        note: s.name,
      },
      ...prev,
    ])
    onToast?.(t("detail.backup.toastSaveDone", { name: s.name }), "good")
  }

  /** 存档备份归「内容 → 存档」右栏，整包备份归「备份和克隆 → 备份」，两条线各看各的。 */
  const saveBackups = backupLog.filter((b) => b.scope === "save")
  const packBackups = backupLog.filter((b) => b.scope === "pack")
  /** 删掉一份存档备份：顺手撤掉左边的「已备份」标记，免得那边还说打过、这边已经没了。 */
  const removeSaveBackup = (b: { time: string; note: string }) => {
    setBackupLog((prev) => prev.filter((x) => !(x.time === b.time && x.note === b.note)))
    onToast?.(t("detail.backup.toastSaveDeleted", { name: b.note }))
  }

  /** 搜索 + 排序后的可见行。排序只换顺序不动数据，`slice()` 保证不改原数组。 */
  const applySort = <T,>(rows: T[], cmp: Record<string, (a: T, b: T) => number>): T[] => {
    const f = cmp[ckSort]
    if (!f) return rows
    const sign = ckDir === "asc" ? 1 : -1
    return rows.slice().sort((a, b) => sign * f(a, b))
  }
  const q = query.trim().toLowerCase()
  const shownSaves = applySort(saves.filter((s) => s.name.toLowerCase().includes(q)), {
    recent: (a, b) => a.seen - b.seen,
    name: (a, b) => a.name.localeCompare(b.name, "zh"),
    size: (a, b) => sizeMB(a.size) - sizeMB(b.size),
  })
  const shownMods = applySort(modList.filter((m) => m.name.toLowerCase().includes(q)), {
    added: (a, b) => a.added - b.added,
    name: (a, b) => a.name.localeCompare(b.name, "zh"),
    file: (a, b) => a.file.localeCompare(b.file),
  })
  const shownPacks = applySort(
    (kind === "resourcepacks" ? rpList : kind === "shaders" ? shList : dpList).filter((r) =>
      r.name.toLowerCase().includes(q),
    ),
    {
      name: (a, b) => a.name.localeCompare(b.name, "zh"),
      size: (a, b) => sizeMB(a.size) - sizeMB(b.size),
    },
  )
  const shownShots = applySort(
    shots.filter((s) => s.toLowerCase().includes(q)),
    { name: (a, b) => a.localeCompare(b) },
  )

  /** 各分类在实例目录里的真实文件夹名：给「打开文件夹」的提示用真实名字，别写「模组文件夹」这种翻译过的词。 */
  const folderOf: Record<ContentKind, string> = {
    saves: "saves",
    mods: "mods",
    resourcepacks: "resourcepacks",
    shaders: "shaderpacks",
    datapacks: "datapacks",
    screenshots: "screenshots",
  }

  const openContentFolder = () =>
    onToast?.(t("detail.content.toastFolderOpened", { folder: folderOf[kind] }))

  /** 内容页各分类的条目数：装上新的就长，不再写死在一张常量表里。 */
  const countOf = (k: ContentKind) =>
    k === "saves"
      ? saves.length
      : k === "mods"
        ? modList.length
        : k === "resourcepacks"
          ? rpList.length
          : k === "shaders"
            ? shList.length
            : k === "datapacks"
              ? dpList.length
              : shots.length

  /** 只有这四类能在线装进来；存档与截图不存在"从网上装一个"这回事。 */
  const downloadable =
    kind === "mods" || kind === "resourcepacks" || kind === "shaders" || kind === "datapacks"
  const browseList: BrowseItem[] = downloadable ? browseLists[kind] : []

  /** 装进来只动这个实例的列表；真实实现里由后端下载到内容缓存再硬链接进实例。 */
  const addFromBrowse = (it: BrowseItem) => {
    if (kind === "mods") {
      setModList((prev) => [
        {
          name: it.name,
          ver: it.ver,
          file: it.name.toLowerCase().replace(/[^a-z0-9]+/g, "-") + "-" + it.ver + ".jar",
          updatable: false,
          needs: "",
          // 新装进来的排在「加入时间」最新一头
          added: Date.now(),
        },
        ...prev,
      ])
    } else if (kind === "resourcepacks") {
      setRpList((prev) => [{ name: it.name, ver: it.ver, size: it.size, active: false }, ...prev])
    } else if (kind === "shaders") {
      setShList((prev) => [{ name: it.name, ver: it.ver, size: it.size, active: false }, ...prev])
    } else {
      setDpList((prev) => [{ name: it.name, ver: it.ver, size: it.size, active: false }, ...prev])
    }
    onToast?.(t("detail.content.toastAdded", { name: it.name }), "good")
  }
  const [exportFormat, setExportFormat] = useState<"curseforge" | "modrinth" | "raw">("curseforge")
  const [expPath, setExpPath] = useState("E:" + String.fromCharCode(92) + "MineCraft" + String.fromCharCode(92) + "export" + String.fromCharCode(92) + "BMC4-v60.zip")
  const [exp, setExp] = useState({ cfgs: true, packs: true, keys: false, saves: false, shots: false, logs: false })
  const expSize = (() => {
    let mb = 412 * 12 + 180
    if (exp.cfgs) mb += 42
    if (exp.packs) mb += 64
    if (exp.keys) mb += 1
    if (exp.saves) mb += 546
    if (exp.shots) mb += 38
    if (exp.logs) mb += 6
    return (mb / 1024).toFixed(2) + " GB"
  })()

  return (
    <>
      <PageChrome>
        <div className="mb-3">
          <Button size="sm" variant="ghost" icon={<IconBack size={14} />} onClick={onBack}>
            {t("detail.back")}
          </Button>
        </div>

        <div className="mb-4 flex items-center gap-3">
          <PackArt color={inst.cover} name={inst.name} size={44} />
          <h1 className="min-w-0 truncate text-[19px] font-medium text-ink">{inst.name}</h1>
          <Button className="ml-auto shrink-0" variant="primary" icon={<IconPlay size={15} />}>
            {t("detail.launch")}
          </Button>
        </div>

        <div className="mb-1">
          <Segmented
            options={sections.map((s) => ({ ...s, label: t(s.label) }))}
            value={section}
            onChange={setSection}
          />
        </div>
      </PageChrome>

      {section === "overview" ? (
        <div className="flex flex-col gap-3">
          <Card padded>
            <div className="flex flex-wrap items-center gap-2">
              <span className="mr-1 text-[12px] text-ink-dim">{t("detail.overview.actions")}</span>
              <Button size="sm" icon={<IconFolder size={14} />}>
                {t("detail.overview.openInstance")}
              </Button>
              <Button size="sm" icon={<IconFolder size={14} />}>
                {t("detail.overview.openMods")}
              </Button>
              <Button size="sm" icon={<IconFolder size={14} />}>
                {t("detail.overview.openSaves")}
              </Button>
              <Button
                size="sm"
                variant="danger"
                icon={<IconTrash size={14} />}
                className="ml-auto"
                onClick={() => setDeleteOpen(true)}
              >
                {t("detail.overview.delete")}
              </Button>
            </div>
          </Card>

          <Dialog
            open={deleteOpen}
            title={t("detail.overview.deleteTitle")}
            desc={t("detail.overview.deleteDesc")}
            confirmLabel={deleteBusy ? t("detail.overview.deleting") : t("detail.overview.deleteConfirm")}
            confirmVariant="danger"
            cancelLabel={t("common.cancel")}
            confirmDisabled={deleteBusy !== null}
            extraLabel={t("detail.overview.trash")}
            extraVariant="primary"
            extraDisabled={deleteBusy !== null}
            onExtra={() => void removeInstance("trash")}
            onCancel={() => setDeleteOpen(false)}
            onConfirm={() => void removeInstance("hard")}
          >
            <div className="rounded-lg border border-line-soft bg-bg px-3 py-2.5">
              <div className="text-[12px] text-ink">{inst.name}</div>
              <div className="mt-1 break-all font-mono text-[11px] text-ink-faint">{inst.path}</div>
              <div className="mt-1 text-[11px] text-ink-dim">
                {t("detail.overview.deleteSize", { size: inst.size })}
              </div>
            </div>
          </Dialog>
          <Card padded>
            <Panel className="px-4 py-2">
              <div className="grid gap-x-10 md:grid-cols-2">
              <div>
              <KeyValue
                k={t("detail.overview.source")}
                v={
                  <span className="flex items-center gap-1.5">
                    {sourceOf(inst.source?.provider) ? (
                      <InfoPill source={sourceOf(inst.source?.provider)!} />
                    ) : (
                      <span>{inst.source?.provider}</span>
                    )}
                    <span className="font-mono text-[11.5px] text-ink-faint">#{inst.source?.projectId}</span>
                  </span>
                }
              />
              <KeyValue
                k={t("detail.overview.packVersion")}
                v={
                  inst.updateTo ? (
                    <InfoPill tone="good" dot mono>
                      {inst.version} → {inst.updateTo}
                    </InfoPill>
                  ) : (
                    <InfoPill mono>{inst.version}</InfoPill>
                  )
                }
              />
                <KeyValue k={t("detail.overview.mcVersion")} v={<InfoPill mono>{inst.mc}</InfoPill>} />
                <KeyValue k={t("detail.overview.loader")} v={<InfoPill>{inst.loader}</InfoPill>} />
              </div>
              <div>
                <KeyValue
                  k={t("detail.overview.dir")}
                  v={<span className="font-mono text-[11.5px]">{inst.path}</span>}
                />
                <KeyValue k={t("detail.overview.size")} v={inst.size} />
                <KeyValue k={t("detail.overview.playTime")} v={inst.playTime} />
                <KeyValue k={t("detail.overview.lastPlayed")} v={inst.lastPlayed} />
                <KeyValue k={t("detail.overview.lastBackup")} v={inst.lastBackup} />
              </div>
              </div>
            </Panel>
          </Card>

          <div className="grid gap-3 md:grid-cols-3">
            {inst.updateTo ? (
              <Card padded>
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0">
                    <div className="text-[13px] text-ink">
                      {t("detail.overview.canSync", { version: inst.updateTo })}
                    </div>
                    <p className="mt-2 text-[11px] text-ink-faint">
                      {t("detail.overview.lastCheck", { time: "12" })}
                    </p>
                  </div>
                  <Button size="sm" className="shrink-0" onClick={() => setSection("sync")}>
                    {t("detail.overview.goSync")}
                  </Button>
                </div>
              </Card>
            ) : (
              <Card padded>
                <div className="text-[13px] text-ink">{t("detail.overview.upToDate")}</div>
                <p className="mt-1 text-[11.5px] leading-relaxed text-ink-faint">
                  {t("detail.overview.upToDateDesc", { version: inst.version })}
                </p>
              </Card>
            )}
            <Card padded>
              <div className="text-[12px] text-ink-dim">{t("detail.overview.latestBackup")}</div>
              <div className="mt-1 flex items-baseline gap-2">
                <span className="tnum text-[15px] text-ink">{inst.lastBackup}</span>
                <span className="text-[11px] text-ink-faint">
                  {t("detail.overview.backupPolicy", { count: keep })}
                </span>
              </div>
              <div className="mt-1 text-[11px] text-ink-faint">
                {t("detail.overview.backupTotals", { count: 3, size: "934 MB" })}
              </div>
              <Divider className="my-3" />
              <div className="flex gap-2">
                <Button size="sm" icon={<IconFolder size={14} />}>
                  {t("detail.backup.openDir")}
                </Button>
                <Button
                  size="sm"
                  icon={<IconRefresh size={14} />}
                  onClick={() => {
                    setBackupTab("backup")
                    setSection("backup")
                  }}
                >
                  {t("detail.backup.backupNow")}
                </Button>
              </div>
            </Card>
            <Card padded>
              <div className="text-[12px] text-ink-dim">{t("detail.health.title")}</div>
              <div className="mt-2 flex flex-col gap-1.5">
                {[
                  { k: t("detail.health.mods"), v: t("detail.health.items", { count: inst.mods }) },
                  { k: t("detail.health.packs"), v: "3 / 2" },
                  { k: t("detail.health.saves"), v: t("detail.health.saveCount", { count: 3 }) },
                  { k: t("detail.health.verify"), v: t("detail.health.allPassed") },
                ].map((r) => (
                  <div key={r.k} className="flex items-baseline justify-between">
                    <span className="text-[11px] text-ink-faint">{r.k}</span>
                    <span className="text-[11.5px] text-ink-dim">{r.v}</span>
                  </div>
                ))}
              </div>
              <Divider className="my-3" />
              <div className="flex items-center justify-between">
                <span className="text-[11px] text-ink-faint">{t("detail.health.missing")}</span>
                <span className="text-[11.5px] text-good">{t("detail.health.none")}</span>
              </div>
            </Card>
          </div>

        </div>
      ) : null}

      {section === "settings" ? (
        <div className="flex flex-col gap-5">
          <Section title={t("detail.settings.basic")}>
            <Card className="overflow-hidden">
              <Row label={t("detail.settings.name")} hint={t("detail.settings.nameHint")}>
                <Input value={name} onChange={(e) => setName(e.target.value)} className="w-52" />
              </Row>
              <Row label={t("detail.settings.source")}>
                <span className="flex items-center gap-1.5">
                  {sourceOf(inst.source?.provider) ? (
                    <InfoPill source={sourceOf(inst.source?.provider)!} />
                  ) : null}
                  <span className="font-mono text-[11.5px] text-ink-dim">#{inst.source?.projectId}</span>
                </span>
              </Row>

            </Card>
          </Section>

          <Section title={t("detail.settings.runtime")}>
            <Card className="overflow-hidden">
              <Row label={t("detail.settings.memory")} hint={t("detail.settings.memoryHint")}>
                <Input value={mem} onChange={(e) => setMem(e.target.value)} className="w-24" />
              </Row>
              <Row label={t("detail.settings.java")}>
                <Select
                  value={java}
                  onChange={setJava}
                  options={[
                    { value: "auto", label: t("detail.settings.javaAuto") },
                    { value: "j21", label: "Java 21" },
                    { value: "j17", label: "Java 17" },
                  ]}
                />
              </Row>
              <Row label={t("detail.settings.jvmArgs")}>
                <Input value={jvm} onChange={(e) => setJvm(e.target.value)} className="w-[300px]" />
              </Row>
              <Row label={t("detail.settings.minimize")}>
                <Switch
                  checked={minOnLaunch}
                  onChange={setMinOnLaunch}
                  label={t("detail.settings.minimize")}
                />
              </Row>
            </Card>
          </Section>

          <Section title={t("detail.settings.other")}>
            <Card className="overflow-hidden">
              <Row label={t("detail.settings.verify")}>
                <Button size="sm" icon={<IconRefresh size={14} />}>
                  {t("detail.settings.verifyStart")}
                </Button>
              </Row>

            </Card>
          </Section>
        </div>
      ) : null}

      {section === "sync" ? (
        <div className="flex flex-col gap-4">
          <div className="w-fit">
            <Segmented
              options={[
                { value: "pack", label: t("detail.sync.tabPack") },
                { value: "keys", label: t("detail.sync.tabKeys") },
              ]}
              value={syncTab}
              onChange={setSyncTab}
            />
          </div>

          {syncTab === "pack" ? (
            <div className="flex flex-col gap-3">
              <Card className="overflow-hidden">
                <div className="flex items-center justify-between border-b border-line-soft px-4 py-2.5">
                  <span className="text-[12px] text-ink-dim">
                    {t("detail.sync.upstreamTitle", { count: upstreamVersions.length })}
                  </span>
                  <Button size="sm" variant="ghost" icon={<IconRefresh size={14} />}>
                    {t("detail.sync.recheck")}
                  </Button>
                </div>
                <div>
                  {upstreamVersions.map((v, i) => (
                    <ListRow
                      key={v.id}
                      separated={i > 0}
                      title={v.version}
                      meta={
                        <>
                  {v.current ? <Tag tone="primary">{t("detail.sync.currentTag")}</Tag> : null}
                          {v.latest ? <Tag tone="good">{t("detail.sync.latestTag")}</Tag> : null}
                        </>
                      }
                      subtitle={
                        <span className="flex flex-wrap items-center gap-1.5">
                          <InfoPill>{v.released}</InfoPill>
                          <InfoPill mono>{v.size}</InfoPill>
                          <InfoPill>Minecraft {v.mc}</InfoPill>
                          <InfoPill>{v.loader}</InfoPill>
                        </span>
                      }
                      trailing={
                        <Button size="sm" variant={v.current ? "ghost" : "primary"} disabled={v.current}>
                          {v.current ? t("detail.sync.installed") : t("detail.sync.updateTo")}
                        </Button>
                      }
                    />
                  ))}
                </div>
              </Card>
            </div>
          ) : (
            <div className="flex flex-col gap-3">
              <Card className="overflow-hidden">
                <Row label={t("detail.instanceSettings.keysLabel")} hint={t("detail.instanceSettings.keysHint")}>
                  <Select
                    value={keyMode}
                    onChange={setKeyMode}
                    options={[
                      { value: "keep", label: t("detail.instanceSettings.keep") },
                      { value: "follow", label: t("detail.instanceSettings.follow") },
                    ]}
                  />
                </Row>
                <Row
                  label={t("detail.instanceSettings.optionsLabel")}
                  hint={t("detail.instanceSettings.optionsHint")}
                >
                  <Select
                    value={optMode}
                    onChange={setOptMode}
                    options={[
                      { value: "keep", label: t("detail.instanceSettings.keep") },
                      { value: "follow", label: t("detail.instanceSettings.follow") },
                    ]}
                  />
                </Row>
                <Row
                  label={t("detail.instanceSettings.serversLabel")}
                  hint={t("detail.instanceSettings.serversHint")}
                >
                  <Select
                    value={srvMode}
                    onChange={setSrvMode}
                    options={[
                      { value: "keep", label: t("detail.instanceSettings.keep") },
                      { value: "follow", label: t("detail.instanceSettings.follow") },
                    ]}
                  />
                </Row>
              </Card>
            </div>
          )}
        </div>
      ) : null}

      {section === "backup" ? (
        <div className="flex flex-col gap-4">
          <div className="w-fit">
            <Segmented
              options={backupTabs.map((b) => ({ ...b, label: t(b.label) }))}
              value={backupTab}
              onChange={setBackupTab}
            />
          </div>

          {backupTab === "clone" ? (
            <ClonePanel instName={inst.name} onToast={onToast} />
          ) : (
        <div className="flex flex-col gap-3">
          <Card className="overflow-hidden">
            <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
              <div>
                <div className="text-[12.5px] text-ink">
                  {t("detail.backup.packTitle", { count: keep })}
                </div>
              </div>
              <div className="flex items-center gap-2">
                <Select
                  value={keep}
                  onChange={setKeep}
                  className="w-[112px]"
                  options={[
                    { value: "3", label: t("detail.backup.keepThree") },
                    { value: "5", label: t("detail.backup.keepFive") },
                    { value: "10", label: t("detail.backup.keepTen") },
                  ]}
                />
                <Button
                  size="sm"
                  variant="primary"
                  icon={<IconRefresh size={14} />}
                  onClick={doPackBackup}
                >
                  {t("detail.backup.backupNow")}
                </Button>
              </div>
            </div>
          </Card>

          <Card className="overflow-hidden">
            <div className="border-b border-line-soft px-4 py-2.5">
              <span className="text-[12px] text-ink-dim">
                {t("detail.backup.historyTitle", { count: packBackups.length })}
              </span>
            </div>
            <div>
            {packBackups.map((b, i) => (
              <ListRow
                key={b.time + i}
                separated={i > 0}
                leading={
                  <span className="flex h-7 w-7 items-center justify-center rounded-sm bg-bg-elev3 text-ink-faint">
                    <IconRefresh size={14} />
                  </span>
                }
                title={b.time}
                meta={
                  <>
                    <Tag>{b.kind}</Tag>
                    <InfoPill mono>{b.size}</InfoPill>
                  </>
                }
                subtitle={b.note}
                trailing={
                  <>
                    <Button size="sm" variant="ghost">
                      {t("detail.backup.rollback")}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      icon={<IconTrash size={13} />}
                      aria-label={t("detail.backup.deleteAria")}
                    />
                  </>
                }
              />
            ))}
            </div>
          </Card>
        </div>
          )}
        </div>
      ) : null}

      {section === "content" ? (
        <>
          <div className="mb-2">
            <Segmented
          options={contentKinds.map((k) => ({ ...k, label: t(k.label) }))}
              value={kind}
              onChange={(v) => {
                setKind(v)
                setBrowsing(false)
                setCkSort(sortOptionsOf[v][0].value)
                setCkDir(naturalDir(sortOptionsOf[v][0].value))
              }}
            />
          </div>

          {/* 搜索行：整行搜索框 + 右侧动作。下载只在这四类出现，存档与截图只有前两个（2026-11-19 修订） */}
          <div className="mb-2 flex flex-wrap items-center gap-2">
            <SortMenu
              size="sm"
              value={ckSort}
            options={sortOptionsOf[kind].map((o) => ({ ...o, label: t(o.label) }))}
              onChange={(k) => {
                setCkSort(k)
                setCkDir(naturalDir(k))
              }}
              dir={ckDir}
              onDirChange={setCkDir}
            />
            <SearchInput
              placeholder={t("detail.content.searchPlaceholder")}
              value={query}
              onChange={setQuery}
              className="min-w-[180px] flex-1"
            />
            <Button
              size="sm"
              variant="secondary"
              icon={<IconFolder size={14} />}
              onClick={openContentFolder}
            >
              {t("detail.content.openFolder")}
            </Button>
            {kind === "screenshots" ? null : (
              <Button size="sm" variant="secondary" icon={<IconPlus size={14} />}>
                {t("detail.content.importFile")}
              </Button>
            )}
            {downloadable ? (
              <Button
                size="sm"
                variant={browsing ? "primary" : "secondary"}
                icon={<IconBrowse size={14} />}
                onClick={() => setBrowsing((v) => !v)}
              >
                {t("detail.content.download")}
              </Button>
            ) : null}
          </div>

          {/* 数量行（Q1）：只显示当前分类的那一个数字，不堆一排 */}
          <div className="mb-3 flex items-center gap-1.5 text-[11.5px] text-ink-faint">
            <span className="shrink-0 text-ink-faint">{kindIcon[kind]}</span>
            <span className="tnum">
              {t(contentKinds.find((k) => k.value === kind)?.label ?? "")} ·{" "}
              {t("detail.itemsCount", { count: countOf(kind) })}
            </span>
          </div>

          {/* 在线装进来只在这四类出现：它必须知道"装进哪个实例"，所以只存在于详情页 */}
          {downloadable && browsing ? (
            <div className="mb-3">
              <Panel tone="sunken">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-line-soft px-3 py-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="flex items-center gap-1.5 text-[12px] text-ink">
                      <IconBrowse size={14} />
                      {t("detail.content.browseTitle")}
              {t(contentKinds.find((k) => k.value === kind)?.label ?? "")}
                    </span>
                    <Tag tone="neutral">1.20.1</Tag>
                    <Tag tone="neutral">Forge</Tag>
                  </div>
                  <SearchInput
                    placeholder={t("detail.content.browseSearch")}
                    value={browseQuery}
                    onChange={setBrowseQuery}
                    className="w-40"
                  />
                </div>
                <div>
                  {browseList
                    .filter((it) => (it.name + it.author).toLowerCase().includes(browseQuery.toLowerCase()))
                    .map((it) => (
                      <div
                        key={it.name}
                        className="flex items-center justify-between gap-3 border-t border-line-soft px-3 py-2 first:border-t-0"
                      >
                        <div className="min-w-0">
                          <div className="flex items-center gap-1.5">
                            <span className="truncate text-[12.5px] text-ink">{it.name}</span>
                            <InfoPill mono>{it.ver}</InfoPill>
                            <InfoPill>{it.size}</InfoPill>
                          </div>
                          <div className="truncate text-[11px] text-ink-faint">
                            {it.author} · {it.desc}
                          </div>
                        </div>
                        <Button size="sm" onClick={() => addFromBrowse(it)}>
                          {t("detail.content.install")}
                        </Button>
                      </div>
                    ))}
                </div>
              </Panel>
            </div>
          ) : null}

          {kind === "screenshots" ? (
            <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3 lg:grid-cols-4">
              {shownShots.map((s) => (
                  <div key={s} className="overflow-hidden rounded-md border border-line bg-bg-elev">
                    <div
                      className="aspect-video"
                      style={{ background: "linear-gradient(135deg,#2c4536,#182620)" }}
                    />
                    <div className="truncate px-2 py-1.5 font-mono text-[10.5px] text-ink-faint">{s}</div>
                  </div>
                ))}
            </div>
          ) : kind === "saves" ? (
            <div className="grid items-start gap-4 lg:grid-cols-[minmax(0,1fr)_360px]">
              <Card className="overflow-hidden">
                <div className="border-b border-line-soft px-4 py-2.5">
                  <span className="text-[12px] text-ink-dim">
                    {t("detail.content.savesTitle", { count: shownSaves.length })}
                  </span>
                </div>
                {shownSaves.map((s, i) => (
                    <div
                      key={s.name}
                      className={"group" + (i > 0 ? " border-t border-line-soft" : "")}
                    >
                      <ListRow
                        leading={
                          <span className="flex h-7 w-7 items-center justify-center rounded-sm bg-bg-elev3 text-ink-faint">
                            <IconFolder size={14} />
                          </span>
                        }
                        title={s.name}
                        meta={
                          <>
                            <InfoPill>{s.size}</InfoPill>
                          </>
                        }
                        subtitle={t("detail.content.lastPlayed", { time: s.last })}
                        trailing={
                          <div className="flex items-center gap-2 opacity-0 transition-opacity duration-150 focus-within:opacity-100 group-hover:opacity-100">
                            <Button size="sm" variant="ghost">
                              {t("detail.content.openDir")}
                            </Button>
                            <Button size="sm" onClick={() => doSaveBackup(s)}>
                              {t("detail.content.backupSave")}
                            </Button>
                          </div>
                        }
                      />
                    </div>
                  ))}
              </Card>

              <Card className="overflow-hidden">
                <div className="border-b border-line-soft px-4 py-2.5">
                  <span className="text-[12px] text-ink-dim">
                    {t("detail.content.saveBackupsTitle", { count: saveBackups.length })}
                  </span>
                </div>
                {saveBackups.length === 0 ? (
                  <p className="px-4 py-8 text-center text-[11.5px] leading-relaxed text-ink-faint">
                    {t("detail.content.saveBackupsEmpty")}
                  </p>
                ) : (
                  <div>
                    {saveBackups.map((b, i) => (
                      <ListRow
                        key={b.time + b.note + i}
                        separated={i > 0}
                        leading={
                          <span className="flex h-7 w-7 items-center justify-center rounded-sm bg-bg-elev3 text-ink-faint">
                            <IconRefresh size={14} />
                          </span>
                        }
                        title={b.note}
                        meta={
                          <>
                            <Tag>{b.kind}</Tag>
                            <InfoPill mono>{b.size}</InfoPill>
                          </>
                        }
                        subtitle={t("detail.content.backedUpAt", { time: b.time })}
                        trailing={
                          <>
                            <Button size="sm" variant="ghost">
                              {t("detail.content.rollback")}
                            </Button>
                            <Button
                              size="sm"
                              variant="ghost"
                              icon={<IconTrash size={13} />}
                              aria-label={t("detail.content.deleteSaveBackupAria")}
                              onClick={() => removeSaveBackup(b)}
                            />
                          </>
                        }
                      />
                    ))}
                  </div>
                )}
              </Card>
            </div>
          ) : kind === "mods" ? (
            <Card className="overflow-hidden">
              {shownMods.map((m, i) => (
                  <ListRow
                    key={m.name}
                    separated={i > 0}
                    leading={
                      <span className="flex h-7 w-7 items-center justify-center rounded-sm bg-bg-elev3 text-ink-faint">
                        <IconMods size={14} />
                      </span>
                    }
                    title={m.name}
                    meta={
                      <>
                        <InfoPill mono>{m.ver}</InfoPill>
                        {m.updatable ? <Tag tone="info">{t("detail.content.hasUpdate")}</Tag> : null}
                      </>
                    }
                    subtitle={m.needs ? m.file + " · " + m.needs : m.file}
                    trailing={
                      <>
                        <Button
                          size="sm"
                          variant="ghost"
                          icon={<IconTrash size={13} />}
                          aria-label={t("detail.content.remove")}
                        />
                        <Button size="sm" disabled={!m.updatable}>
                          {t("detail.content.update")}
                        </Button>
                      </>
                    }
                  />
                ))}
            </Card>
          ) : (
            <Card className="overflow-hidden">
              {shownPacks.map((r, i) => (
                  <ListRow
                    key={r.name}
                    separated={i > 0}
                    leading={
                      <span className="flex h-7 w-7 items-center justify-center rounded-sm bg-bg-elev3 text-ink-faint">
                        <IconFile size={14} />
                      </span>
                    }
                    title={r.name}
                    meta={
                      <>
                        <InfoPill mono>{r.ver}</InfoPill>
                        <InfoPill>{r.size}</InfoPill>
                        {r.active ? (
                          <Tag tone="good">{t("detail.content.enabled")}</Tag>
                        ) : (
                          <Tag>{t("detail.content.disabled")}</Tag>
                        )}
                      </>
                    }
                    trailing={
                      <Button
                        size="sm"
                        variant="ghost"
                        icon={<IconTrash size={13} />}
                        aria-label={t("detail.content.remove")}
                      />
                    }
                  />
                ))}
            </Card>
          )}
        </>
      ) : null}

      {section === "export" ? (
        <div className="flex flex-col gap-5">
          <Section title={t("detail.export.formatsTitle")}>
            <Card className="overflow-hidden">
              <div className="px-4 py-3">
                <RadioGroup
                  value={exportFormat}
                  onChange={setExportFormat}
                  options={[
                    {
                      value: "curseforge",
                      label: t("detail.export.cfLabel"),
                      desc: t("detail.export.cfDesc"),
                    },
                    {
                      value: "modrinth",
                      label: t("detail.export.mrLabel"),
                      desc: t("detail.export.mrDesc"),
                    },
                    {
                      value: "raw",
                      label: t("detail.export.rawLabel"),
                      desc: t("detail.export.rawDesc"),
                    },
                  ]}
                />
              </div>
                <div className="border-t border-line-soft bg-primary/[0.05] px-4 py-2.5">
                  <p className="text-[11.5px] leading-relaxed text-primary">
                  {t("detail.export.formatNote")}
                </p>
              </div>
            </Card>
          </Section>

          <Section title={t("detail.export.includesTitle")}>
            <Card className="overflow-hidden">
              <Row label={t("detail.export.modsLabel")} hint={t("detail.export.modsHint")}>
                <Tag tone="good">{t("detail.export.required")}</Tag>
              </Row>
              <Row label={t("detail.export.configsLabel")} hint={t("detail.export.configsHint")}>
                <Switch
                  checked={exp.cfgs}
                  onChange={(v) => setExp({ ...exp, cfgs: v })}
                  label={t("detail.export.configsSwitch")}
                />
              </Row>
              <Row label={t("detail.export.packsLabel")} hint={t("detail.export.packsHint")}>
                <Switch
                  checked={exp.packs}
                  onChange={(v) => setExp({ ...exp, packs: v })}
                  label={t("detail.export.packsSwitch")}
                />
              </Row>
              <Row label={t("detail.export.keysLabel")} hint={t("detail.export.keysHint")}>
                <Switch
                  checked={exp.keys}
                  onChange={(v) => setExp({ ...exp, keys: v })}
                  label={t("detail.export.keysSwitch")}
                />
              </Row>
              <Row label={t("detail.export.savesLabel")} hint={t("detail.export.savesHint")}>
                <Switch
                  checked={exp.saves}
                  onChange={(v) => setExp({ ...exp, saves: v })}
                  label={t("detail.export.savesSwitch")}
                />
              </Row>
              <Row label={t("detail.export.shotsLabel")} hint={t("detail.export.shotsHint")}>
                <Switch
                  checked={exp.shots}
                  onChange={(v) => setExp({ ...exp, shots: v })}
                  label={t("detail.export.shotsSwitch")}
                />
              </Row>
              <Row label={t("detail.export.logsLabel")} hint={t("detail.export.logsHint")}>
                <Switch
                  checked={exp.logs}
                  onChange={(v) => setExp({ ...exp, logs: v })}
                  label={t("detail.export.logsSwitch")}
                />
              </Row>
            </Card>
          </Section>

          <Section title={t("detail.export.targetTitle")}>
            <Card className="overflow-hidden">
              <Row label={t("detail.export.targetLabel")}>
                <div className="flex items-center gap-2">
                  <Input value={expPath} onChange={(e) => setExpPath(e.target.value)} className="w-[300px]" />
                  <Button size="sm" icon={<IconFolder size={14} />}>
                    {t("detail.export.browse")}
                  </Button>
                </div>
              </Row>
              <Row label={t("detail.export.sizeLabel")} hint={t("detail.export.sizeHint")}>
                <span className="tnum text-[12.5px] text-ink-dim">{expSize}</span>
              </Row>
            </Card>
            <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
              <Button variant="primary" icon={<IconFile size={15} />}>
                {t("detail.export.start")}
              </Button>
            </div>
          </Section>
        </div>
      ) : null}
    </>
  )
}
