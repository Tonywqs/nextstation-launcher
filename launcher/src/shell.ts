/**
 * 宿主集成层：只在 Tauri 里生效；浏览器预览时所有调用都是空操作。
 * 这里不碰业务数据，只处理窗口、输入法行为与首帧显示。
 */

type TauriWindow = {
  show: () => Promise<void>
  setFocus: () => Promise<void>
  minimize: () => Promise<void>
  close: () => Promise<void>
}

export const isTauri = () => "__TAURI_INTERNALS__" in window

async function currentWindow(): Promise<TauriWindow | null> {
  if (!isTauri()) return null
  const { getCurrentWindow } = await import("@tauri-apps/api/window")
  return getCurrentWindow() as unknown as TauriWindow
}

const afterPaint = () =>
  new Promise<void>((resolve) => {
    let done = false
    const finish = () => {
      if (done) return
      done = true
      resolve()
    }
    requestAnimationFrame(() => requestAnimationFrame(finish))
    // 隐藏窗口可能被节流，rAF 不保证触发；给一个兜底，避免永不显示。
    window.setTimeout(finish, 150)
  })

const delay = (ms: number) => new Promise<void>((r) => window.setTimeout(r, ms))

export async function revealWindow() {
  if (!isTauri()) {
    document.documentElement.dataset.backdrop = "solid"
    delete document.documentElement.dataset.booting
    return
  }

  // 第一帧：窗口先以实色蒙版出现，内容还没显影。
  await afterPaint()
  const win = await currentWindow()
  await win?.show()
  await win?.setFocus()

  // 窗口可见之后再贴一次底材，DWM 才会真正接受 SYSTEMBACKDROP_TYPE。
  try {
    const { invoke } = await import("@tauri-apps/api/core")
    await invoke("refresh_backdrop")
  } catch (e) {
    console.error("refresh_backdrop failed", e)
  }

  // 留一帧给合成器：先切成透明底材，但内容仍然隐着；
  // 等亚克力真正上屏之后，再让内容淡入，避免"先看见桌面再被盖住"。
  await delay(120)
  document.documentElement.dataset.backdrop = "mica"
  await delay(90)
  delete document.documentElement.dataset.booting
  installInputShell()
}

export async function minimizeWindow() {
  const win = await currentWindow()
  await win?.minimize()
}

export async function closeWindow() {
  const win = await currentWindow()
  await win?.close()
}

let inputShellInstalled = false

function installInputShell() {
  if (inputShellInstalled) return
  inputShellInstalled = true

  window.addEventListener("contextmenu", (e) => {
    const target = e.target as HTMLElement | null
    if (!target?.closest("input,textarea,[contenteditable],.selectable")) e.preventDefault()
  })

  window.addEventListener("keydown", (e) => {
    if (!e.ctrlKey) return
    const key = e.key.toLowerCase()
    if (["f", "p", "s", "o", "u", "+", "-", "0"].includes(key)) e.preventDefault()
  })
}
