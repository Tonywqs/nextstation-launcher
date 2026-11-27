import { useEffect, useRef, useState } from "react"
import {
  Button,
  Card,
  Dialog,
  Divider,
  FieldRow,
  IconButton,
  KeyValue,
  ListRow,
  Panel,
  Input,
  PageChrome,
  PageHeader,
  RadioGroup,
  Section,
  Select,
  Slider,
  SubDock,
  Switch,
  Tag,
  Tooltip,
} from "../ui"
import { IconChevron, IconFolder, IconPlus, IconRefresh, IconTrash } from "../components/Icons"
import { availableUpdate, currentVersion } from "../data/update"
import type { UpdateChannel, UpdateCheckMode } from "../data/update"
import {
  DEFAULT_PANEL_TRANSPARENCY,
  DEFAULT_WINDOW_TRANSPARENCY,
  FACTORY_THEMES,
  getTheme,
  setPanelTransparency,
  setTheme,
  setWindowTransparency,
} from "../theme"
import type { ThemeMode } from "../theme"
import type { ToastToneInput } from "../ui"
import { loadConfig, saveConfig } from "../data/config"
import type { AppConfig } from "../data/config"
import { errorText, listLanguages, setLanguage, t } from "../i18n"

type Props = {
  checkMode: UpdateCheckMode
  onCheckModeChange: (v: UpdateCheckMode) => void
  channel: UpdateChannel
  onChannelChange: (v: UpdateChannel) => void
  onCheckNow: () => void
  hasUpdate: boolean
  onToast?: (text: string, tone?: ToastToneInput) => void
}

type View =
  | "launch"
  | "java"
  | "network"
  | "sources"
  | "packUpdate"
  | "appUpdate"
  | "theme"
  | "ui"
  | "dirs"
  | "logs"
  | "debug"

type JavaInfo = {
  path: string
  version: string
  major: number
  vendor: string
  arch: string
  source: string
}

type LogLine = {
  time: string
  level: string
  category: string
  message: string
  op: string | null
}

const LOG_ORDER: Record<string, number> = { ERROR: 0, WARN: 1, INFO: 2, DEBUG: 3 }

const fmtGb = (mb: number) => `${Math.round((mb / 1024) * 10) / 10} GB`

export function SettingsPage({
  checkMode,
  onCheckModeChange,
  channel,
  onChannelChange,
  onCheckNow,
  hasUpdate,
  onToast,
}: Props) {
  const [view, setView] = useState<View>("launch")

  // 启动
  const [minimize, setMinimize] = useState(false)
  const [closeAction, setCloseAction] = useState("exit")
  const [memoryMode, setMemoryMode] = useState("auto")
  const [minMem, setMinMem] = useState("")
  const [maxMem, setMaxMem] = useState("")
  const [memInfo, setMemInfo] = useState<{ totalMb: number; autoMb: number } | null>(null)
  const [jvmArgs, setJvmArgs] = useState("")
  const [autoJava, setAutoJava] = useState(true)
  // 下载与网络
  const [threads, setThreads] = useState("16")
  const [proxy, setProxy] = useState("system")
  const [proxyUrl, setProxyUrl] = useState("")
  // 整合包更新
  const [keepMine, setKeepMine] = useState(true)
  const [autoBackup, setAutoBackup] = useState("3")
  const [checkOnStart, setCheckOnStart] = useState(true)
  const [majorUpdate, setMajorUpdate] = useState("clone")
  // 界面
  const [density, setDensity] = useState("normal")
  // 主题与配色
  const [windowT, setWindowT] = useState(DEFAULT_WINDOW_TRANSPARENCY)
  const [panelT, setPanelT] = useState(DEFAULT_PANEL_TRANSPARENCY)
  const [mode, setModeValue] = useState<ThemeMode>("light")
  const [ink, setInk] = useState(FACTORY_THEMES.light.ink)
  const [accent, setAccent] = useState(FACTORY_THEMES.light.accent)
  // 数据源与凭据
  const [cfKey, setCfKey] = useState("")
  const [cfSecret, setCfSecret] = useState<{ tail: string; verified: boolean } | null>(null)
  const [cfError, setCfError] = useState<string | null>(null)
  const [cfTesting, setCfTesting] = useState(false)
  const [cfShare, setCfShare] = useState(true)
  const [clearOpen, setClearOpen] = useState(false)
  const [javas, setJavas] = useState<JavaInfo[] | null>(null)
  const [javaScanning, setJavaScanning] = useState(false)
  const [javaError, setJavaError] = useState<string | null>(null)
  const [javaOpen, setJavaOpen] = useState(false)
  const [scale, setScale] = useState(100)
  const [rootPath, setRootPath] = useState("")
  const [loaded, setLoaded] = useState(false)
  const baseRef = useRef<AppConfig | null>(null)
  const [logLines, setLogLines] = useState<LogLine[]>([])
  const [logPaused, setLogPaused] = useState(false)
  const [logLevel, setLogLevel] = useState("debug")
  const [exporting, setExporting] = useState(false)
  const [languages, setLanguages] = useState<{ code: string; name: string }[]>([])
  const logPausedRef = useRef(false)
  logPausedRef.current = logPaused

  type CfStatus = { configured: boolean; tail: string; shared: boolean }

  const cfInvoke = async <T,>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
    if (!("__TAURI_INTERNALS__" in window)) throw new Error(t("settings.sources.browserOnly"))
    const { invoke } = await import("@tauri-apps/api/core")
    return invoke<T>(cmd, args)
  }

  const applyCfStatus = (s: CfStatus) => {
    setCfSecret(s.configured ? { tail: s.tail, verified: false } : null)
  }

  const saveCfKey = () => {
    const key = cfKey.trim()
    if (!key) return
    setCfError(null)
    setCfTesting(true)
    void (async () => {
      try {
        const s = await cfInvoke<CfStatus>("cf_key_save", { key, share: cfShare })
        applyCfStatus(s)
        setCfKey("")
        onToast?.(t("settings.sources.toastSaved", { tail: s.tail }), "good")
      } catch (e) {
        setCfError(errorText(e))
      } finally {
        setCfTesting(false)
      }
    })()
  }

  const testCfKey = () => {
    setCfTesting(true)
    setCfError(null)
    void (async () => {
      try {
        const ok = await cfInvoke<boolean>("cf_key_test")
        if (!ok) {
          setCfError(t("settings.sources.toastBadKey"))
          return
        }
        setCfSecret((prev) => (prev ? { ...prev, verified: true } : prev))
        onToast?.(t("settings.sources.toastOk"), "good")
      } catch (e) {
        setCfError(errorText(e))
      } finally {
        setCfTesting(false)
      }
    })()
  }

  const clearCfKey = () => {
    void (async () => {
      try {
        const s = await cfInvoke<CfStatus>("cf_key_clear")
        applyCfStatus(s)
        setCfKey("")
        setCfError(null)
        setClearOpen(false)
        onToast?.(t("settings.sources.toastCleared"))
      } catch (e) {
        setCfError(errorText(e))
      }
    })()
  }

  const exportLogs = () => {
    setExporting(true)
    void (async () => {
      try {
        const { invoke } = await import("@tauri-apps/api/core")
        const path = await invoke<string>("export_diagnostics")
        onToast?.(t("logs.toastExported", { path }), "success")
      } catch (e) {
        onToast?.(errorText(e), "danger")
      } finally {
        setExporting(false)
      }
    })()
  }

  /** 切语言：即时生效（订阅层重渲染全树），同时写进配置。 */
  const changeLanguage = (code: string) => {
    const base = baseRef.current
    void (async () => {
      try {
        // 先把配置里的语言改掉，再切文案：这样重渲染时下拉显示的是新值。
        if (base) {
          baseRef.current = { ...base, ui: { ...base.ui, language: code } }
        }
        await setLanguage(code)
        if (baseRef.current) await saveConfig(baseRef.current)
      } catch (e) {
        baseRef.current = base
        onToast?.(errorText(e), "danger")
      }
    })()
  }

  const refreshLanguages = () => {
    void (async () => {
      try {
        const list = await listLanguages()
        setLanguages(list.length > 0 ? list : [{ code: "zh-CN", name: t("language.nameZh") }])
      } catch {
        // 扫描失败就保持现状
      }
    })()
  }

  // 进入「界面」页签时重扫一次，用户刚放进来的语言文件不用重启就能看到。
  useEffect(() => {
    if (view === "ui") refreshLanguages()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view])

  useEffect(() => {
    void (async () => {
      const cfg = await loadConfig()
      if (cfg) {
        baseRef.current = cfg
        setMinimize(cfg.launch.minimizeAfterLaunch)
        setCheckOnStart(cfg.launch.checkUpdateBeforeLaunch)
        setCloseAction(cfg.ui.closeAction)
        setMemoryMode(cfg.java.memoryMode)
        setMinMem(cfg.java.minMemoryMb ? String(cfg.java.minMemoryMb) : "")
        setMaxMem(cfg.java.maxMemoryMb ? String(cfg.java.maxMemoryMb) : "")
        setJvmArgs(cfg.java.jvmArgs)
        setAutoJava(cfg.java.autoDownload)
        setThreads(String(cfg.download.concurrency))
        setProxy(cfg.download.proxyMode)
        setProxyUrl(cfg.download.proxyUrl)
        setKeepMine(cfg.update.conflictWinner !== "target")
        setAutoBackup(String(cfg.update.backupKeep))
        setMajorUpdate(cfg.update.majorUpdate)
        setDensity(cfg.ui.density)
        setScale(cfg.ui.scale)
        setCfShare(cfg.sources.shareCfKey)
        const themeMode = (["dark", "light", "custom"] as const).includes(
          cfg.theme.mode as ThemeMode,
        )
          ? (cfg.theme.mode as ThemeMode)
          : "light"
        setModeValue(themeMode)
        setInk(cfg.theme.ink)
        setAccent(cfg.theme.accent)
        setWindowT(cfg.theme.transparency)
        setPanelT(cfg.theme.panelTransparency)
        setLoaded(true)
        return
      }
      // 浏览器预览没有后端，退回本地主题默认值
      const t = await getTheme()
      setWindowT(t.windowTransparency)
      setPanelT(t.panelTransparency)
      setModeValue(t.mode)
      setInk(t.ink)
      setAccent(t.accent)
    })()
    if ("__TAURI_INTERNALS__" in window) {
      void (async () => {
        const { invoke } = await import("@tauri-apps/api/core")
        try {
          setRootPath(await invoke<string>("get_root_path"))
        } catch {
          // 读不到就留空，不影响其它设置
        }
        try {
          setMemInfo(await invoke<{ totalMb: number; autoMb: number }>("get_memory_info"))
        } catch {
          // 拿不到就只显示“自动分配”
        }
        try {
          const s = await invoke<{ configured: boolean; tail: string; shared: boolean }>("cf_key_status")
          setCfSecret(s.configured ? { tail: s.tail, verified: false } : null)
        } catch {
          // 读不到凭据就当未设置
        }
        try {
          setLanguages(await invoke<{ code: string; name: string }[]>("list_languages"))
        } catch {
          // 没有语言目录就只显示当前语言
        }
      })()
    }
  }, [])

  // 设置项统一在这里落盘：改哪一项都走同一份结构，300 ms 防抖。
  useEffect(() => {
    if (!loaded) return
    const base = baseRef.current
    if (!base) return
    const timer = window.setTimeout(() => {
      const next: AppConfig = {
        ...base,
        theme: {
          ...base.theme,
          mode,
          ink,
          accent,
          transparency: windowT,
          panelTransparency: panelT,
        },
        launch: {
          ...base.launch,
          minimizeAfterLaunch: minimize,
          checkUpdateBeforeLaunch: checkOnStart,
        },
        java: {
          ...base.java,
          autoDownload: autoJava,
          jvmArgs,
          memoryMode,
          minMemoryMb: Number.parseInt(minMem, 10) || 0,
          maxMemoryMb: Number.parseInt(maxMem, 10) || 0,
        },
        download: {
          ...base.download,
          concurrency: Number.parseInt(threads, 10) || 16,
          proxyMode: proxy,
          proxyUrl,
        },
        update: {
          ...base.update,
          conflictWinner: keepMine ? "local" : "target",
          backupKeep: Number.parseInt(autoBackup, 10) || 0,
          majorUpdate,
        },
        sources: { ...base.sources, shareCfKey: cfShare },
        ui: { ...base.ui, closeAction, density, scale },
      }
      baseRef.current = next
      void saveConfig(next).catch((e) => console.error("save config failed", e))
    }, 300)
    return () => window.clearTimeout(timer)
  }, [
    loaded,
    mode,
    ink,
    accent,
    windowT,
    panelT,
    minimize,
    checkOnStart,
    closeAction,
    memoryMode,
    minMem,
    maxMem,
    jvmArgs,
    autoJava,
    threads,
    proxy,
    proxyUrl,
    keepMine,
    autoBackup,
    majorUpdate,
    cfShare,
    density,
    scale,
  ])

  const scanJava = () => {
    if (!("__TAURI_INTERNALS__" in window)) return
    setJavaScanning(true)
    setJavaError(null)
    void (async () => {
      try {
        const { invoke } = await import("@tauri-apps/api/core")
        const list = await invoke<JavaInfo[]>("scan_java")
        setJavas(list)
      } catch (e) {
        setJavaError(errorText(e))
      } finally {
        setJavaScanning(false)
      }
    })()
  }

  useEffect(() => {
    scanJava()
  }, [])

  // 实时日志：首次拉一段，之后订阅事件；面板没打开时也在收，但只有 500 行内存开销。
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return
    let unlisten: (() => void) | undefined
    let disposed = false
    void (async () => {
      const { invoke } = await import("@tauri-apps/api/core")
      const { listen } = await import("@tauri-apps/api/event")
      try {
        const initial = await invoke<LogLine[]>("recent_logs", { limit: 200 })
        if (!disposed) setLogLines(initial)
      } catch {
        // 还没有日志就先空着
      }
      const off = await listen<LogLine>("log://line", (event) => {
        if (logPausedRef.current) return
        setLogLines((prev) => [...prev.slice(-499), event.payload])
      })
      if (disposed) off()
      else unlisten = off
    })()
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [])

  const changeMode = (m: ThemeMode) => {
    const seeds = FACTORY_THEMES[m]
    setModeValue(m)
    setInk(seeds.ink)
    setAccent(seeds.accent)
    setTheme(m, seeds.ink, seeds.accent)
  }

  const changeInk = (v: string) => {
    setInk(v)
    setTheme("custom", v, accent)
  }

  const changeAccent = (v: string) => {
    setAccent(v)
    setTheme("custom", ink, v)
  }

  const changeWindowTransparency = (v: number) => {
    setWindowT(v)
    setWindowTransparency(v)
  }

  const changePanelTransparency = (v: number) => {
    setPanelT(v)
    setPanelTransparency(v)
  }

  // 内存步进 1024 MB；下限 1 GB，上限不超过物理内存。
  const memStep = 1024
  const memFloor = 1024
  const memCeil = memInfo ? Math.max(2048, memInfo.totalMb) : 32768
  const roundMem = (v: number) =>
    Math.min(memCeil, Math.max(memFloor, Math.round(v / memStep) * memStep))
  const minVal = () => Number.parseInt(minMem, 10) || (memInfo ? memInfo.autoMb : 2048)
  const maxVal = () => Number.parseInt(maxMem, 10) || minVal()
  const bumpMin = (delta: number) => {
    const next = roundMem(minVal() + delta)
    setMinMem(String(next))
    if (maxVal() < next) setMaxMem(String(next))
  }
  const bumpMax = (delta: number) => {
    const floor = Math.max(memFloor, Number.parseInt(minMem, 10) || memFloor)
    const next = roundMem(Math.max(maxVal(), floor) + delta)
    setMaxMem(String(Math.max(floor, next)))
  }
  const commitMin = () => {
    const next = roundMem(Number.parseInt(minMem, 10) || memFloor)
    setMinMem(String(next))
    if ((Number.parseInt(maxMem, 10) || 0) < next) setMaxMem(String(next))
  }
  const commitMax = () => {
    const floor = Math.max(memFloor, Number.parseInt(minMem, 10) || memFloor)
    setMaxMem(String(Math.max(floor, roundMem(Number.parseInt(maxMem, 10) || floor))))
  }

  const logFilterIndex = LOG_ORDER[logLevel.toUpperCase()] ?? 3
  const visibleLogs = logLines.filter((l) => (LOG_ORDER[l.level] ?? 2) <= logFilterIndex)

  return (
    <>
      <PageChrome>
        <PageHeader title={t("settings.title")} meta={t("settings.meta")} />

        <SubDock
          value={view}
          onChange={setView}
          items={[
            { value: "launch", label: t("settings.tabs.launch") },
            { value: "java", label: t("settings.tabs.java") },
            { value: "network", label: t("settings.tabs.network") },
            { value: "sources", label: t("settings.tabs.sources") },
            { value: "packUpdate", label: t("settings.tabs.packUpdate") },
            { value: "appUpdate", label: t("settings.tabs.appUpdate") },
            { value: "theme", label: t("settings.tabs.theme") },
            { value: "ui", label: t("settings.tabs.ui") },
            { value: "dirs", label: t("settings.tabs.dirs") },
            { value: "logs", label: t("settings.tabs.logs") },
            { value: "debug", label: t("settings.tabs.debug") },
          ]}
        />
      </PageChrome>

      {view === "launch" ? (
        <Section title={t("settings.launch.title")}>
          <Card className="divide-y divide-line-soft overflow-hidden">
            <FieldRow
              label={t("settings.launch.minimize")}
              desc={t("settings.launch.minimizeDesc")}
              control={
                <Switch
                  checked={minimize}
                  onChange={setMinimize}
                  label={t("settings.launch.minimize")}
                />
              }
            />
            <FieldRow
              label={t("settings.launch.closeAction")}
              desc={t("settings.launch.closeActionDesc")}
              control={
                <Select
                  value={closeAction}
                  onChange={setCloseAction}
                  options={[
                    { value: "exit", label: t("settings.launch.exit") },
                    { value: "tray", label: t("settings.launch.tray") },
                  ]}
                />
              }
            />
          </Card>
        </Section>
      ) : null}

      {view === "java" ? (
        <Section title={t("settings.java.title")}>
          <Card className="divide-y divide-line-soft">
            <FieldRow
              label={t("settings.java.memory")}
              desc={
                memoryMode === "auto"
                  ? t("settings.java.memAutoDesc", {
                      total: memInfo ? fmtGb(memInfo.totalMb) : "—",
                      auto: memInfo ? fmtGb(memInfo.autoMb) : "—",
                    })
                  : t("settings.java.memManualDesc")
              }
              control={
                <Select
                  value={memoryMode}
                  onChange={setMemoryMode}
                  options={[
                    { value: "auto", label: t("settings.java.memAuto") },
                    { value: "manual", label: t("settings.java.memManual") },
                  ]}
                />
              }
            />
            {memoryMode === "manual" ? (
              <>
                <FieldRow
                  label={t("settings.java.minMem")}
                  desc={t("settings.java.minMemDesc")}
                  control={
                    <div className="flex items-center gap-1.5">
                      <Input
                        value={minMem}
                        onChange={(e) => setMinMem(e.target.value.replace(/[^\d]/g, ""))}
                        onBlur={commitMin}
                        placeholder={t("settings.java.min")}
                        className="w-24"
                      />
                      <IconButton
                        label={t("settings.java.minDec")}
                        size="iconSm"
                        onClick={() => bumpMin(-memStep)}
                        icon={<span className="text-[14px] leading-none">−</span>}
                      />
                      <IconButton
                        label={t("settings.java.minInc")}
                        size="iconSm"
                        onClick={() => bumpMin(memStep)}
                        icon={<IconPlus size={11} />}
                      />
                    </div>
                  }
                />
                <FieldRow
                  label={t("settings.java.maxMem")}
                  desc={t("settings.java.maxMemDesc")}
                  control={
                    <div className="flex items-center gap-1.5">
                      <Input
                        value={maxMem}
                        onChange={(e) => setMaxMem(e.target.value.replace(/[^\d]/g, ""))}
                        onBlur={commitMax}
                        placeholder={t("settings.java.max")}
                        className="w-24"
                      />
                      <IconButton
                        label={t("settings.java.maxDec")}
                        size="iconSm"
                        onClick={() => bumpMax(-memStep)}
                        icon={<span className="text-[14px] leading-none">−</span>}
                      />
                      <IconButton
                        label={t("settings.java.maxInc")}
                        size="iconSm"
                        onClick={() => bumpMax(memStep)}
                        icon={<IconPlus size={11} />}
                      />
                    </div>
                  }
                />
              </>
            ) : null}
            <FieldRow
              label={t("settings.java.pick")}
              desc={t("settings.java.pickDesc")}
              control={
                <Tooltip label={t("settings.java.pickHint")}>
                  <span className="cursor-default text-[12.5px] text-ink-dim">
                    {t("settings.java.pickValue")}
                  </span>
                </Tooltip>
              }
            />
            <div className="px-4 py-3">
              <div
                role="button"
                tabIndex={0}
                aria-expanded={javaOpen}
                onClick={() => setJavaOpen((v) => !v)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault()
                    setJavaOpen((v) => !v)
                  }
                }}
                className="flex cursor-pointer select-none items-center justify-between gap-3"
              >
                <span className="text-[12.5px] text-ink">
                  {javas === null
                    ? t("settings.java.scanning")
                    : t("settings.java.detected", { count: javas.length })}
                </span>
                <div className="flex items-center gap-2">
                  <Button
                    variant="ghost"
                    size="xs"
                    disabled={javaScanning}
                    onClick={(e) => {
                      e.stopPropagation()
                      scanJava()
                    }}
                  >
                    {javaScanning ? t("settings.java.scanningShort") : t("settings.java.rescan")}
                  </Button>
                  <IconChevron
                    size={12}
                    className={javaOpen ? "rotate-180 transition-transform" : "transition-transform"}
                  />
                </div>
              </div>
              {javaOpen ? (
                <>
                  <Panel className="mt-2 px-3 py-2">
                    {javaError ? (
                      <div className="py-1 text-[11.5px] text-bad">
                        {t("settings.java.scanFailed", { message: javaError })}
                      </div>
                    ) : javas && javas.length > 0 ? (
                      javas.map((j) => (
                        <KeyValue
                          key={j.path}
                          k={`Java ${j.version} · ${j.vendor}`}
                          v={<span className="font-mono text-[11px]">{j.path}</span>}
                        />
                      ))
                    ) : (
                      <div className="py-1 text-[11.5px] text-ink-faint">
                        {javas === null
                          ? t("settings.java.scanningDots")
                          : t("settings.java.noJava")}
                      </div>
                    )}
                  </Panel>
                  <p className="mt-2 text-[11px] leading-relaxed text-ink-faint">
                    {t("settings.java.rule")}
                  </p>
                </>
              ) : null}
            </div>
            <FieldRow
              label={t("settings.java.autoDownload")}
              desc={t("settings.java.autoDownloadDesc")}
              control={
                <Switch
                  checked={autoJava}
                  onChange={setAutoJava}
                  label={t("settings.java.autoDownload")}
                />
              }
            />
            <div className="px-4 py-3">
              <div className="text-[13px] text-ink">{t("settings.java.jvmArgs")}</div>
              <div className="mt-0.5 text-[11.5px] leading-relaxed text-ink-faint">
                {t("settings.java.jvmArgsDesc")}
              </div>
              <textarea
                value={jvmArgs}
                onChange={(e) => setJvmArgs(e.target.value)}
                rows={4}
                spellCheck={false}
                placeholder="-XX:+UseG1GC -XX:MaxGCPauseMillis=50"
                className="mt-2 w-full resize-y rounded-md border border-line bg-bg px-3 py-2 font-mono text-[12px] leading-relaxed text-ink outline-none focus:border-primary/60"
              />
            </div>
          </Card>
        </Section>
      ) : null}

      {view === "network" ? (
        <Section title={t("settings.network.title")}>
          <Card className="divide-y divide-line-soft overflow-hidden">
            <FieldRow
              label={t("settings.network.threads")}
              desc={t("settings.network.threadsDesc")}
              control={
                <Select
                  value={threads}
                  onChange={setThreads}
                  options={["4", "8", "12", "16"].map((v) => ({ value: v, label: v }))}
                />
              }
            />
            <FieldRow
              label={t("settings.network.proxy")}
              desc={t("settings.network.proxyDesc")}
              control={
                <Select
                  value={proxy}
                  onChange={setProxy}
                  options={[
                    { value: "system", label: t("settings.network.proxySystem") },
                    { value: "none", label: t("settings.network.proxyNone") },
                    { value: "custom", label: t("settings.network.proxyCustom") },
                  ]}
                />
              }
            />
            {proxy === "custom" ? (
              <FieldRow
                label={t("settings.network.proxyUrl")}
                desc={t("settings.network.proxyUrlDesc")}
                control={
                  <Input
                    value={proxyUrl}
                    onChange={(event) => setProxyUrl(event.target.value)}
                    placeholder={t("settings.network.proxyUrlHint")}
                    spellCheck={false}
                    className="w-[280px]"
                  />
                }
              />
            ) : null}
          </Card>
        </Section>
      ) : null}

      {view === "packUpdate" ? (
        <Section title={t("settings.packUpdate.title")}>
          <Card className="divide-y divide-line-soft overflow-hidden">
            <FieldRow
              label={t("settings.packUpdate.keepMine")}
              desc={t("settings.packUpdate.keepMineDesc")}
              control={
                <Switch
                  checked={keepMine}
                  onChange={setKeepMine}
                  label={t("settings.packUpdate.keepMine")}
                />
              }
            />
            <FieldRow
              label={t("settings.packUpdate.backup")}
              desc={t("settings.packUpdate.backupDesc")}
              control={
                <Select
                  value={autoBackup}
                  onChange={setAutoBackup}
                  options={[
                    { value: "1", label: t("settings.packUpdate.keep1") },
                    { value: "3", label: t("settings.packUpdate.keep3") },
                    { value: "5", label: t("settings.packUpdate.keep5") },
                    { value: "0", label: t("settings.packUpdate.keepNone") },
                  ]}
                />
              }
            />
            <FieldRow
              label={t("settings.packUpdate.checkOnStart")}
              desc={t("settings.packUpdate.checkOnStartDesc")}
              control={
                <Switch
                  checked={checkOnStart}
                  onChange={setCheckOnStart}
                  label={t("settings.packUpdate.checkOnStart")}
                />
              }
            />
            <FieldRow
              label={t("settings.packUpdate.major")}
              desc={t("settings.packUpdate.majorDesc")}
              control={
                <Select
                  value={majorUpdate}
                  onChange={setMajorUpdate}
                  options={[
                    { value: "clone", label: t("settings.packUpdate.majorClone") },
                    { value: "inplace", label: t("settings.packUpdate.majorInplace") },
                    { value: "ask", label: t("settings.packUpdate.majorAsk") },
                  ]}
                />
              }
            />
          </Card>
        </Section>
      ) : null}

      {view === "appUpdate" ? (
        <Section title={t("settings.appUpdate.title")}>
          <Card className="overflow-hidden">
            <div className="px-4 py-2.5">
              <div className="text-[13px] text-ink">{t("settings.appUpdate.checkTitle")}</div>
              <div className="mt-0.5 text-[11.5px] leading-relaxed text-ink-faint">
                {t("settings.appUpdate.checkDesc")}
              </div>
              <div className="mt-2.5">
                <RadioGroup
                  value={checkMode}
                  onChange={onCheckModeChange}
                  options={[
                    { value: "toast", label: t("settings.appUpdate.modeToast") },
                    {
                      value: "silent",
                      label: t("settings.appUpdate.modeSilent"),
                      desc: t("settings.appUpdate.modeSilentDesc"),
                    },
                    {
                      value: "manual",
                      label: t("settings.appUpdate.modeManual"),
                      desc: t("settings.appUpdate.modeManualDesc"),
                    },
                  ]}
                />
              </div>
            </div>
            <Divider />
            <FieldRow
              label={t("settings.appUpdate.channel")}
              desc={t("settings.appUpdate.channelDesc")}
              control={
                <Select
                  value={channel}
                  onChange={(v) => onChannelChange(v as UpdateChannel)}
                  options={[
                    { value: "stable", label: t("settings.appUpdate.stable") },
                    { value: "beta", label: t("settings.appUpdate.beta") },
                  ]}
                />
              }
            />
            <FieldRow
              label={t("settings.appUpdate.current")}
              desc={
                checkMode === "silent" && hasUpdate ? (
                  <span className="flex items-center gap-2">
                    <span className="font-mono">{currentVersion}</span>
                    <Tag tone="primary">
                      {t("settings.appUpdate.released", { version: availableUpdate.version })}
                    </Tag>
                  </span>
                ) : (
                  <span className="font-mono">{currentVersion}</span>
                )
              }
              control={
                <Button size="sm" icon={<IconRefresh size={13} />} onClick={onCheckNow}>
                  {t("settings.appUpdate.checkNow")}
                </Button>
              }
            />
          </Card>
        </Section>
      ) : null}

      {view === "theme" ? (
        <Section title={t("settings.theme.title")}>
          <Card className="divide-y divide-line-soft overflow-hidden">
            <FieldRow
              label={t("settings.theme.mode")}
              desc={t("settings.theme.modeDesc")}
              control={
                <Select
                  value={mode}
                  onChange={(v) => changeMode(v as ThemeMode)}
                  options={[
                    { value: "dark", label: t("settings.theme.dark") },
                    { value: "light", label: t("settings.theme.light") },
                    { value: "custom", label: t("settings.theme.custom") },
                  ]}
                />
              }
            />
            {mode === "custom" ? (
              <>
                <FieldRow
                  label={t("settings.theme.ink")}
                  desc={t("settings.theme.inkDesc")}
                  control={
                    <input
                      type="color"
                      value={ink}
                      onChange={(e) => changeInk(e.target.value)}
                      className="h-8 w-12 cursor-pointer rounded-sm border border-line bg-transparent p-0"
                    />
                  }
                />
                <FieldRow
                  label={t("settings.theme.accent")}
                  desc={t("settings.theme.accentDesc")}
                  control={
                    <input
                      type="color"
                      value={accent}
                      onChange={(e) => changeAccent(e.target.value)}
                      className="h-8 w-12 cursor-pointer rounded-sm border border-line bg-transparent p-0"
                    />
                  }
                />
              </>
            ) : null}
            <FieldRow
              label={t("settings.theme.windowT")}
              desc={t("settings.theme.windowTDesc")}
              control={
                <Slider
                  value={windowT}
                  onChange={changeWindowTransparency}
                  label={t("settings.theme.windowT")}
                />
              }
            />
            <FieldRow
              label={t("settings.theme.panelT")}
              desc={t("settings.theme.panelTDesc")}
              control={
                <Slider
                  value={panelT}
                  onChange={changePanelTransparency}
                  label={t("settings.theme.panelT")}
                />
              }
            />
          </Card>
        </Section>
      ) : null}

      {view === "ui" ? (
        <Section title={t("settings.ui.title")}>
          <Card className="divide-y divide-line-soft overflow-hidden">
            <FieldRow
              label={t("settings.ui.density")}
              desc={t("settings.ui.densityDesc")}
              control={
                <Select
                  value={density}
                  onChange={setDensity}
                  options={[
                    { value: "compact", label: t("settings.ui.compact") },
                    { value: "normal", label: t("settings.ui.normal") },
                    { value: "relaxed", label: t("settings.ui.relaxed") },
                  ]}
                />
              }
            />
            <FieldRow
              label={t("settings.ui.scale")}
              desc={t("settings.ui.scaleDesc")}
              control={
                <Select
                  value={String(scale)}
                  onChange={(v) => setScale(Number(v))}
                  options={[
                    { value: "100", label: "100%" },
                    { value: "110", label: "110%" },
                    { value: "125", label: "125%" },
                  ]}
                />
              }
            />
            <FieldRow
              label={t("language.label")}
              desc={t("language.desc")}
              control={
                <div className="flex items-center gap-1.5">
                  <IconButton
                    label={t("settings.ui.rescanLanguages")}
                    size="iconSm"
                    onClick={refreshLanguages}
                    icon={<IconRefresh size={12} />}
                  />
                  <Select
                    value={baseRef.current?.ui.language ?? "zh-CN"}
                    onChange={changeLanguage}
                    options={
                      languages.length > 0
                        ? languages.map((l) => ({
                            value: l.code,
                            label: `${l.name} · ${l.code}`,
                          }))
                        : [{ value: "zh-CN", label: t("language.labelZh") }]
                    }
                  />
                </div>
              }
            />
          </Card>
        </Section>
      ) : null}

      {view === "dirs" ? (
        <Section title={t("settings.dirs.title")}>
          <Card className="divide-y divide-line-soft overflow-hidden">
            <FieldRow
              label={t("settings.dirs.root")}
              desc={t("settings.dirs.rootDesc")}
              control={
                <div className="flex items-center gap-2">
                  <Input value={rootPath} readOnly className="w-56" />
                  <Button size="sm" icon={<IconFolder size={13} />}>
                    {t("settings.dirs.browse")}
                  </Button>
                </div>
              }
            />
            <FieldRow
              label={t("settings.dirs.cache")}
              desc={t("settings.dirs.cacheDesc")}
              control={
                <div className="flex items-center gap-2">
                  <span className="tnum text-[12px] text-ink-dim">1.2 GB</span>
                  <Button size="sm" variant="ghost" icon={<IconTrash size={13} />}>
                    {t("settings.dirs.clear")}
                  </Button>
                </div>
              }
            />
            <FieldRow
              label={t("settings.dirs.retention")}
              desc={t("settings.dirs.retentionDesc")}
              control={<Tag tone="good">{t("settings.dirs.portableTag")}</Tag>}
            />
          </Card>
        </Section>
      ) : null}

      {view === "logs" ? (
        <Section title={t("logs.title")}>
          <Card padded>
            <div className="mb-3 flex flex-wrap items-center gap-2">
              <Select
                value={logLevel}
                onChange={setLogLevel}
                options={[
                  { value: "debug", label: <span className="text-ink-faint">Debug</span> },
                  { value: "info", label: <span className="text-primary">Info</span> },
                  { value: "warn", label: <span className="text-warning">Warn</span> },
                  { value: "error", label: <span className="text-bad">Error</span> },
                ]}
              />
              <Button size="sm" onClick={() => setLogPaused((v) => !v)}>
                {logPaused ? t("logs.resume") : t("logs.pause")}
              </Button>
              <Button
                size="sm"
                onClick={() => {
                  void (async () => {
                    const { invoke } = await import("@tauri-apps/api/core")
                    try {
                      await invoke("open_logs_folder")
                    } catch (e) {
                      onToast?.(errorText(e), "danger")
                    }
                  })()
                }}
              >
                {t("logs.openFolder")}
              </Button>
              <Button size="sm" variant="primary" onClick={exportLogs} disabled={exporting}>
                {exporting ? t("logs.exporting") : t("logs.export")}
              </Button>
              <span className="ml-auto text-[11px] text-ink-faint">
                {t("logs.lines", { shown: visibleLogs.length, total: logLines.length })}
              </span>
            </div>
            <div className="selectable max-h-[420px] cursor-text overflow-auto rounded-md border border-line-soft bg-bg px-3 py-2 font-mono text-[11px] leading-relaxed">
              {visibleLogs.length === 0 ? (
                <div className="text-ink-faint">{t("logs.empty")}</div>
              ) : (
                visibleLogs.map((line, index) => (
                  <div key={`${line.time}-${index}`} className="whitespace-pre-wrap break-all">
                    <span className="text-ink-faint">{line.time}</span>{" "}
                    <span
                      className={
                        line.level === "ERROR"
                          ? "text-bad"
                          : line.level === "WARN"
                            ? "text-warning"
                            : line.level === "DEBUG"
                              ? "text-ink-faint"
                              : "text-primary"
                      }
                    >
                      {line.level}
                    </span>{" "}
                    <span className="text-ink-faint">[{line.category}]</span>{" "}
                    <span className="text-ink">{line.message}</span>
                    {line.op ? <span className="text-ink-faint"> op={line.op}</span> : null}
                  </div>
                ))
              )}
            </div>
            <p className="mt-2 text-[11px] leading-relaxed text-ink-faint">
              {t("logs.hint")}
            </p>
          </Card>
        </Section>
      ) : null}

      {view === "debug" ? (
        <Section title={t("debug.title")}>
          <Card padded>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                size="sm"
                variant="secondary"
                style={{
                  color: "var(--color-good)",
                  borderColor: "color-mix(in srgb, var(--color-good) 45%, transparent)",
                }}
                onClick={() => onToast?.(t("debug.sampleSuccess"), "success")}
              >
                {t("debug.success")}
              </Button>
              <Button size="sm" onClick={() => onToast?.(t("debug.sampleNeutral"), "neutral")}>
                {t("debug.neutral")}
              </Button>
              <Button
                size="sm"
                variant="secondary"
                style={{
                  color: "var(--color-warning)",
                  borderColor: "color-mix(in srgb, var(--color-warning) 45%, transparent)",
                }}
                onClick={() => onToast?.(t("debug.sampleWarning"), "warning")}
              >
                {t("debug.warning")}
              </Button>
              <Button
                size="sm"
                variant="danger"
                onClick={() => onToast?.(t("debug.sampleDanger"), "danger")}
              >
                {t("debug.danger")}
              </Button>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => {
                  const pool = [
                    { tone: "success", label: t("debug.success") },
                    { tone: "warning", label: t("debug.warning") },
                    { tone: "danger", label: t("debug.danger") },
                    { tone: "neutral", label: t("debug.neutral") },
                  ] as const
                  const count = 2 + Math.floor(Math.random() * 4)
                  for (let i = 0; i < count; i += 1) {
                    const pick = pool[Math.floor(Math.random() * pool.length)]
                    onToast?.(
                      t("debug.concurrentLine", { index: i + 1, count, label: pick.label }),
                      pick.tone,
                    )
                  }
                }}
              >
                {t("debug.concurrent")}
              </Button>
            </div>
            <p className="mt-3 text-[11.5px] leading-relaxed text-ink-faint">
              {t("debug.hint")}
            </p>
          </Card>
        </Section>
      ) : null}

      {view === "sources" ? (
        <div className="flex flex-col gap-5">
          <Section
            title={t("settings.sources.cfTitle")}
            hint={t("settings.sources.cfHint")}
          >
            <Card className="divide-y divide-line-soft overflow-hidden">
              <FieldRow
                label={t("settings.sources.apiKey")}
                desc={t("settings.sources.apiKeyDesc")}
                control={
                  <div className="flex items-center gap-2">
                    <Input
                      type="password"
                      value={cfKey}
                      onChange={(e) => {
                        setCfKey(e.target.value)
                        setCfError(null)
                      }}
                      placeholder={
                        cfSecret
                          ? t("settings.sources.pasteNew")
                          : t("settings.sources.pasteKey")
                      }
                      autoComplete="off"
                      spellCheck={false}
                      className="w-56"
                    />
                    <Button size="sm" variant="primary" onClick={saveCfKey} disabled={!cfKey.trim()}>
                      {t("common.save")}
                    </Button>
                    {cfSecret ? (
                      <Button size="sm" variant="ghost" onClick={() => setClearOpen(true)}>
                        {t("settings.sources.clear")}
                      </Button>
                    ) : null}
                  </div>
                }
              />
              <FieldRow
                label={t("settings.sources.status")}
                desc={
                  cfError ? (
                    cfError
                  ) : cfSecret ? (
                    <>
                      {cfSecret.verified
                        ? t("settings.sources.statusVerified")
                        : t("settings.sources.statusJustSaved")}
                      {t("settings.sources.tailNote")}
                    </>
                  ) : (
                    t("settings.sources.statusNone")
                  )
                }
                control={
                  <div className="flex items-center gap-2">
                    {cfError ? (
                      <Tag tone="bad">{t("settings.sources.tagBad")}</Tag>
                    ) : cfSecret ? (
                      <Tag tone="good">
                        {t("settings.sources.tagSaved", { tail: cfSecret.tail })}
                      </Tag>
                    ) : (
                      <Tag tone="neutral">{t("settings.sources.tagUnset")}</Tag>
                    )}
                    <Button
                      size="sm"
                      icon={<IconRefresh size={13} />}
                      onClick={testCfKey}
                      disabled={!cfSecret || cfTesting}
                    >
                      {cfTesting
                        ? t("settings.sources.verifying")
                        : t("settings.sources.testConn")}
                    </Button>
                  </div>
                }
              />
              <FieldRow
                label={t("settings.sources.share")}
                desc={t("settings.sources.shareDesc")}
                control={
                  <Switch
                    checked={cfShare}
                    onChange={setCfShare}
                    label={t("settings.sources.share")}
                  />
                }
              />
              <div className="px-4 py-3">
                <div className="space-y-1.5 text-[11.5px] leading-relaxed text-ink-faint">
                  <p>{t("settings.sources.helpApply")}</p>
                  <p>{t("settings.sources.helpStore")}</p>
                  <p>{t("settings.sources.helpPrivacy")}</p>
                </div>
              </div>
            </Card>
          </Section>

          <Section title={t("settings.sources.providers")}>
            <Card className="divide-y divide-line-soft overflow-hidden">
              <ListRow
                title="CurseForge"
                subtitle={t("settings.sources.cfSub")}
                trailing={
                  cfSecret ? (
                    <Tag tone="good">{t("settings.sources.cfReady")}</Tag>
                  ) : (
                    <Tag tone="primary">{t("settings.sources.cfWaiting")}</Tag>
                  )
                }
              />
              <ListRow
                title="Modrinth"
                subtitle={t("settings.sources.modrinthSub")}
                trailing={<Tag tone="good">{t("settings.sources.available")}</Tag>}
              />
              <ListRow
                title={t("settings.sources.mirror")}
                subtitle={t("settings.sources.mirrorSub")}
                trailing={<Tag tone="neutral">{t("settings.sources.mirrorTag")}</Tag>}
              />
            </Card>
            <p className="mt-2 text-[11px] leading-relaxed text-ink-faint">
              {t("settings.sources.mirrorNote")}
            </p>
          </Section>

          <Dialog
            open={clearOpen}
            title={t("settings.sources.delTitle")}
            desc={t("settings.sources.delDesc")}
            confirmLabel={t("settings.sources.delConfirm")}
            onConfirm={clearCfKey}
            onCancel={() => setClearOpen(false)}
          />
        </div>
      ) : null}
    </>
  )
}
