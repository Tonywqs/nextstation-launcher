import { useEffect, useReducer, useRef, useState } from "react"
import { TitleBar } from "./components/TitleBar"
import { Dock } from "./components/Dock"
import type { Tab, TabId } from "./components/Dock"
import { IconInfo, IconInstances, IconNew, IconSettings, IconTasks, IconUser } from "./components/Icons"
import { UpdatePrompt } from "./components/UpdatePrompt"
import { DropOverlay, InstallPackDialog, errorMessage } from "./components/InstallFromFile"
import type { ImportErrorInfo, ImportResult, PackPreview } from "./components/InstallFromFile"
import { TaskDock, Toast, useEscape, useModalOpen } from "./ui"
import type { ToastToneInput } from "./ui"
import { subscribeLanguage } from "./i18n"
import { t } from "./i18n"
import { logPage } from "./log"
import { InstancesPage } from "./pages/InstancesPage"
import { InstanceDetail } from "./pages/InstanceDetail"
import { NewPage } from "./pages/NewPage"
import { AccountsPage } from "./pages/AccountsPage"
import { SettingsPage } from "./pages/SettingsPage"
import { AboutPage } from "./pages/AboutPage"
import { TasksPage } from "./pages/TasksPage"
import { instances as mockInstances, loadInstances, setInstanceRegistry } from "./data/instances"
import type { Instance } from "./data/instances"
import {
  addOfflineAccount,
  emptyAccounts,
  loadAccounts,
  msDeviceCancel,
  msDevicePoll,
  msDeviceStart,
  removeAccount,
  selectAccount,
  setAccountSkin,
} from "./data/account"
import type { Account, AccountKind, AccountStore, DeviceCodeInfo } from "./data/account"
import type { UpdateChannel, UpdateCheckMode } from "./data/update"
import { IMPORT_STEPS, newTaskId, upsertTask } from "./tasks"

type ToastItem = { id: number; text: string; tone?: ToastToneInput }

export default function App() {
  const [tab, setTab] = useState<TabId>("instances")
  const [detailId, setDetailId] = useState<string | null>(() => {
    const q = new URLSearchParams(window.location.search).get("instance")
    return q ? q : null
  })
  const [instances, setInstances] = useState<Instance[]>(mockInstances)
  // 只保留 setter：导入完成后用它把列表选中项切到新实例。
  const [, setSelectedId] = useState(mockInstances[0]?.id ?? "")

  useEffect(() => {
    void loadInstances()
      .then((next) => {
        if (!next) return
        setInstances(next)
        setInstanceRegistry(next)
        setSelectedId((prev) =>
          next.some((i) => i.id === prev) ? prev : (next[0]?.id ?? ""),
        )
      })
      .catch((e) => console.error("scan_instances failed", e))
  }, [])

  const [checkMode, setCheckMode] = useState<UpdateCheckMode>("toast")
  const [channel, setChannel] = useState<UpdateChannel>("stable")
  const [promptOpen, setPromptOpen] = useState(true)
  const [ignoredVersion, setIgnoredVersion] = useState(false)
  const hasUpdate = !ignoredVersion

  const [accounts, setAccounts] = useState<Account[]>(emptyAccounts.accounts)
  const [accountId, setAccountId] = useState<string | null>(emptyAccounts.selected)
  const [signingIn, setSigningIn] = useState(false)
  const [device, setDevice] = useState<DeviceCodeInfo | null>(null)
  /** 设备码流程的错误码（i18n 键后缀），null 表示没有错误。 */
  const [deviceError, setDeviceError] = useState<string | null>(null)
  const currentAccount = accounts.find((a) => a.id === accountId) ?? null

  const [toasts, setToasts] = useState<ToastItem[]>([])
  // 语言变化时强制整棵树重渲染：文案都是渲染期通过 t() 取的，重渲染即生效。
  const [, bumpLanguage] = useReducer((x: number) => x + 1, 0)
  useEffect(() => subscribeLanguage(bumpLanguage), [])
  // 模态期间非模态浮件让位（更新提示、任务胶囊）；层级本身由实色与 z 序保证。
  const modalOpen = useModalOpen()

  const lastToast = useRef({ text: "", at: 0 })
  const pushToast = (text: string, tone: ToastItem["tone"] = "neutral") => {
    const now = Date.now()
    if (lastToast.current.text === text && now - lastToast.current.at < 1500) return
    lastToast.current = { text, at: now }
    setToasts((t) => [...t, { id: now + Math.random(), text, tone }])
  }

  // 上次是不是异常退出（只有「会话开始」没有「会话结束」）。
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return
    void (async () => {
      const { invoke } = await import("@tauri-apps/api/core")
      try {
        const abnormal = await invoke<boolean>("take_last_exit")
        if (abnormal) pushToast(t("toasts.abnormalExit"), "warning")
      } catch {
        // 读不到就算了，不影响启动
      }
    })()
    // 只在启动时检查一次
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  // 任务进度：后端推事件，前端只负责渲染与收起。
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return
    let unlisten: (() => void) | undefined
    void (async () => {
      const { listen } = await import("@tauri-apps/api/event")
      unlisten = await listen<import("./tasks").TaskEvent>("task://progress", (event) => {
        upsertTask(event.payload)
      })
    })()
    return () => unlisten?.()
  }, [])

  // 页面切换记一行，日志里能还原用户去过哪里。
  useEffect(() => {
    logPage(tab, detailId)
  }, [tab, detailId])

  // 账号从后端 `data/accounts.json` 读；浏览器预览没有后端，保持空列表。
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return
    let alive = true
    loadAccounts()
      .then((store) => {
        if (!alive) return
        setAccounts(store.accounts)
        setAccountId(store.selected ?? store.accounts[0]?.id ?? null)
      })
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [])

  const applyAccounts = (store: AccountStore) => {
    setAccounts(store.accounts)
    setAccountId(store.selected ?? store.accounts[0]?.id ?? null)
  }

  // —— 微软设备码登录：申请 → 按 interval 轮询 → 成功后刷新账号列表 ——
  // gen 用来作废旧流程：用户重复点击或关掉对话框时，之前挂起的 setTimeout 一律失效。
  const msGen = useRef(0)
  const msTimer = useRef<number | null>(null)

  const stopMsTimer = () => {
    if (msTimer.current !== null) {
      window.clearTimeout(msTimer.current)
      msTimer.current = null
    }
  }

  const pollDevice = (interval: number) => {
    const gen = msGen.current
    stopMsTimer()
    msTimer.current = window.setTimeout(() => {
      void (async () => {
        if (msGen.current !== gen) return
        try {
          const result = await msDevicePoll()
          if (msGen.current !== gen) return
          if (result.state === "pending") {
            pollDevice(interval)
            return
          }
          if (result.state === "slow_down") {
            pollDevice(interval + 5)
            return
          }
          if (result.state === "done") {
            const store = await loadAccounts()
            if (msGen.current !== gen) return
            applyAccounts(store)
            stopMsTimer()
            setSigningIn(false)
            setDevice(null)
            setDeviceError(null)
            pushToast(t("toasts.loggedIn", { name: result.account?.name ?? "" }), "good")
            return
          }
          finishDevice(result.code ?? "device")
        } catch {
          if (msGen.current !== gen) return
          finishDevice("network")
        }
      })()
    }, Math.max(2, interval) * 1000)
  }

  const finishDevice = (code: string | null) => {
    stopMsTimer()
    setSigningIn(false)
    setDevice(null)
    setDeviceError(code)
  }

  const signIn = async (kind: AccountKind) => {
    if (kind !== "microsoft") return
    msGen.current += 1
    const gen = msGen.current
    stopMsTimer()
    setDeviceError(null)
    setDevice(null)
    setSigningIn(true)
    try {
      const info = await msDeviceStart()
      if (msGen.current !== gen) return
      setDevice(info)
      pollDevice(info.interval)
    } catch (error) {
      if (msGen.current !== gen) return
      finishDevice(String(error) === "noClientId" ? "noClientId" : "start")
    }
  }

  const cancelSignIn = () => {
    msGen.current += 1
    stopMsTimer()
    setSigningIn(false)
    setDevice(null)
    setDeviceError(null)
    void msDeviceCancel().catch(() => {})
  }

  const addOffline = async (name: string) => {
    try {
      const store = await addOfflineAccount(name)
      applyAccounts(store)
      const added = store.accounts.find((account) => account.id === store.selected)
      pushToast(t("toasts.loggedIn", { name: added?.name ?? name }), "good")
    } catch {
      pushToast(t("accounts.actionFailed"), "bad")
    }
  }

  const signOut = async (id: string) => {
    try {
      applyAccounts(await removeAccount(id))
      pushToast(t("toasts.signedOut"))
    } catch {
      pushToast(t("accounts.actionFailed"), "bad")
    }
  }

  const switchAccount = async (id: string) => {
    try {
      applyAccounts(await selectAccount(id))
    } catch {
      pushToast(t("accounts.actionFailed"), "bad")
    }
  }

  const updateAccount = async (id: string, patch: Partial<Account>) => {
    if (patch.skin?.kind !== "upload") return
    try {
      applyAccounts(await setAccountSkin(id, patch.skin.dataUrl))
    } catch {
      pushToast(t("accounts.actionFailed"), "bad")
    }
  }

  const fileRef = useRef<HTMLInputElement>(null)
  const [dragging, setDragging] = useState(false)
  const [installPath, setInstallPath] = useState<string | null>(null)
  const [preview, setPreview] = useState<PackPreview | null>(null)
  const [importError, setImportError] = useState<ImportErrorInfo | null>(null)
  const [importing, setImporting] = useState(false)

  const refreshInstances = async (selectId?: string) => {
    const next = await loadInstances()
    if (!next) return
    setInstances(next)
    setInstanceRegistry(next)
    setSelectedId((prev) =>
      selectId ?? (next.some((i) => i.id === prev) ? prev : (next[0]?.id ?? "")),
    )
  }

  const toImportError = (e: unknown): ImportErrorInfo => {
    if (e && typeof e === "object" && "code" in e) {
      const o = e as { code: string; detail?: string }
      return { code: o.code, detail: o.detail ?? "" }
    }
    return { code: "unknown", detail: String(e) }
  }

  const handlePath = (path: string) => {
    const base = path.split(/[\\/]/).pop() ?? path
    if (base.toLowerCase().endsWith(".jar")) {
      pushToast(t("install.modNotYet"), "warning")
      return
    }
    setInstallPath(path)
    setPreview(null)
    setImportError(null)
    void (async () => {
      const { invoke } = await import("@tauri-apps/api/core")
      try {
        setPreview(await invoke<PackPreview>("import_pack_preview", { path }))
      } catch (e) {
        setImportError(toImportError(e))
      }
    })()
  }

  // 拖拽与选择都只拿到路径；解析、解压、写账本全在 Rust 里做。
  const handlePathRef = useRef(handlePath)
  handlePathRef.current = handlePath

  useEffect(() => {
    if ("__TAURI_INTERNALS__" in window) {
      let unlisten: (() => void) | undefined
      void (async () => {
        const { getCurrentWebview } = await import("@tauri-apps/api/webview")
        unlisten = await getCurrentWebview().onDragDropEvent((event) => {
          const payload = event.payload
          if (payload.type === "enter" || payload.type === "over") setDragging(true)
          else if (payload.type === "leave") setDragging(false)
          else if (payload.type === "drop") {
            setDragging(false)
            const first = payload.paths[0]
            if (first) handlePathRef.current(first)
          }
        })
      })()
      return () => unlisten?.()
    }
    // 浏览器预览的 drop 事件没有真实路径，只能提示去用 EXE。
    const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes("Files")
    const onEnter = (e: DragEvent) => {
      if (hasFiles(e)) setDragging(true)
    }
    const onOver = (e: DragEvent) => {
      if (hasFiles(e)) e.preventDefault()
    }
    const onLeave = () => setDragging(false)
    const onDrop = (e: DragEvent) => {
      e.preventDefault()
      setDragging(false)
      pushToast(t("install.browserNoPath"), "warning")
    }
    window.addEventListener("dragenter", onEnter)
    window.addEventListener("dragover", onOver)
    window.addEventListener("dragleave", onLeave)
    window.addEventListener("drop", onDrop)
    return () => {
      window.removeEventListener("dragenter", onEnter)
      window.removeEventListener("dragover", onOver)
      window.removeEventListener("dragleave", onLeave)
      window.removeEventListener("drop", onDrop)
    }
    // pushToast 用的是稳定 ref，不需要进依赖
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [])

  const openPackPicker = async () => {
    if (!("__TAURI_INTERNALS__" in window)) {
      fileRef.current?.click()
      return
    }
    const { open } = await import("@tauri-apps/plugin-dialog")
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: t("install.filterName"), extensions: ["mrpack", "zip"] }],
    })
    if (typeof picked === "string") handlePath(picked)
  }

  const runImport = async (instanceName: string) => {
    if (!installPath || !preview) return
    const path = installPath
    setImporting(true)
    setImportError(null)
    const taskId = newTaskId("import")
    // 先占位，避免第一帧没有任务可显示；后端事件随后覆盖同一 id。
    upsertTask({
      id: taskId,
      kind: "import",
      title: instanceName,
      step: "read",
      steps: IMPORT_STEPS,
      done: 0,
      total: IMPORT_STEPS.length,
      state: "running",
      error: null,
    })
    // 确认框立刻关闭，进度交给右下角任务胶囊。
    setInstallPath(null)
    setPreview(null)
    const { invoke } = await import("@tauri-apps/api/core")
    try {
      const result = await invoke<ImportResult>("import_pack_run", {
        path,
        name: instanceName,
        task: taskId,
      })
      await refreshInstances(result.instanceId)
      pushToast(t("install.done", { name: instanceName }), "good")
      if (result.pending > 0) {
        pushToast(t("install.pendingNote", { count: result.pending }), "warning")
      }
    } catch (e) {
      const info = toImportError(e)
      upsertTask({
        id: taskId,
        kind: "import",
        title: instanceName,
        step: "read",
        steps: IMPORT_STEPS,
        done: 0,
        total: IMPORT_STEPS.length,
        state: "failed",
        error: info.code,
      })
      pushToast(errorMessage(info.code), "bad")
    } finally {
      setImporting(false)
    }
  }

  const goTab = (id: TabId) => {
    setDetailId(null)
    setTab(id)
  }

  // 全站唯一的快捷键：Esc = 返回上一级。优先级与分发在 ui/useEscape 里统一处理，
  // 对话框与下拉面板会先吃掉这次按键，这里只管「详情页 → 列表页」这一层。
  useEscape(() => {
    if (!detailId) return false
    setDetailId(null)
    return true
  })

  // 每次渲染现算，语言切换后一级导航也跟着变。
  const tabs: Tab[] = [
    { id: "accounts", label: t("nav.accounts"), icon: <IconUser size={18} /> },
    { id: "instances", label: t("nav.instances"), icon: <IconInstances size={18} /> },
    { id: "new", label: t("nav.new"), icon: <IconNew size={18} /> },
    { id: "tasks", label: t("nav.tasks"), icon: <IconTasks size={18} /> },
    { id: "settings", label: t("nav.settings"), icon: <IconSettings size={18} /> },
    { id: "about", label: t("nav.about"), icon: <IconInfo size={18} /> },
  ]

  return (
      <div className="flex h-full flex-col bg-transparent text-ink">
      <TitleBar />
      {/* 页头槽：标题与二级页签渲染在这里，位于滚动容器之外，所以内容不会滚到它下面。
          PageChrome 用 portal 把内容挂进来，页面代码不用改结构。 */}
      <div className="mx-auto w-full max-w-[1160px] shrink-0 px-7 pt-7 pb-1">
        <div id="page-chrome" />
      </div>
      <main className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[1160px] px-7 pb-36">
          <div key={tab + (detailId ?? "")} className="animate-[ml-fade_.18s_ease-out]">
            {tab === "instances" && !detailId ? (
              <InstancesPage
                instances={instances}
                onOpen={(id) => {
                  setSelectedId(id)
                  setDetailId(id)
                }}
                onLaunch={(name) => pushToast(t("toasts.launching", { name }))}
                account={currentAccount}
                signingIn={signingIn}
                onOpenAccounts={() => goTab("accounts")}
                onCreate={() => goTab("new")}
              />
            ) : null}
            {tab === "instances" && detailId ? (
              <InstanceDetail
                id={detailId}
                instance={instances.find((i) => i.id === detailId)}
                onBack={() => setDetailId(null)}
                onDeleted={() => {
                  setDetailId(null)
                  void refreshInstances()
                }}
                onToast={pushToast}
              />
            ) : null}
            {tab === "new" ? (
              <NewPage
                onInstallFromFile={() => void openPackPicker()}
                onToast={pushToast}
                onInstalled={() => void refreshInstances()}
              />
            ) : null}
            {tab === "tasks" ? <TasksPage /> : null}
            {tab === "accounts" ? (
              <AccountsPage
                accounts={accounts}
                currentId={accountId}
                signingIn={signingIn}
                device={device}
                deviceError={deviceError}
                onSignIn={signIn}
                onCancelSignIn={cancelSignIn}
                onAddOffline={addOffline}
                onSignOut={signOut}
                onSwitch={switchAccount}
                onUpdateAccount={updateAccount}
              />
            ) : null}
            {tab === "settings" ? (
              <SettingsPage
                checkMode={checkMode}
                onCheckModeChange={setCheckMode}
                channel={channel}
                onChannelChange={setChannel}
                onCheckNow={() => setPromptOpen(true)}
                hasUpdate={hasUpdate}
                onToast={pushToast}
              />
            ) : null}
            {tab === "about" ? <AboutPage /> : null}
          </div>
        </div>
      </main>

      <input
        ref={fileRef}
        type="file"
        accept=".mrpack,.zip,.jar"
        className="hidden"
        onChange={(e) => {
          if (e.target.files?.[0]) pushToast(t("install.browserNoPath"), "warning")
          e.target.value = ""
        }}
      />

      <UpdatePrompt
        open={
          checkMode === "toast" &&
          hasUpdate &&
          promptOpen &&
          !modalOpen &&
          tab !== "settings" &&
          !new URLSearchParams(window.location.search).has("noupd")
        }
        onDismiss={() => setPromptOpen(false)}
        onUpdate={() => setPromptOpen(false)}
        onIgnore={() => {
          setIgnoredVersion(true)
          setPromptOpen(false)
        }}
      />

      <InstallPackDialog
        filePath={installPath}
        preview={preview}
        error={importError}
        busy={importing}
        onCancel={() => {
          // 导入已经在后台跑，关掉窗口不会中断；结束时用 Toast 报结果。
          setInstallPath(null)
          setPreview(null)
          setImportError(null)
        }}
        onConfirm={(name) => void runImport(name)}
      />

      <DropOverlay active={dragging} />
      <Toast items={toasts} onDismiss={(id) => setToasts((t) => t.filter((x) => x.id !== id))} />
      {modalOpen ? null : <TaskDock onOpenTasks={() => goTab("tasks")} />}

      <Dock tabs={tabs} value={tab} onChange={goTab} />
    </div>
  )
}
