import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import "@fontsource-variable/jetbrains-mono"
import "./index.css"
import App from "./App"
import { revealWindow } from "./shell"
import { initTheme } from "./theme"
import { initI18n } from "./i18n"

if ("__TAURI_INTERNALS__" in window) {
  document.documentElement.dataset.booting = "1"
  document.documentElement.dataset.backdrop = "boot"
}

// 先把主题与语言准备好，再渲染、再让窗口露面；
// 否则首帧会按默认语言/默认色画一遍再被改掉。
void (async () => {
  await initTheme()
  await initI18n()
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  )
  await revealWindow()
})()
