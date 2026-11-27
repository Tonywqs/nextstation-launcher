import { closeWindow, minimizeWindow } from "../shell"
import { BrandMark } from "./BrandMark"

const windowActions: Record<string, () => Promise<void>> = {
  minimize: minimizeWindow,
  close: closeWindow,
}

export function TitleBar() {
  return (
    <header
      data-tauri-drag-region
      className="drag-region flex h-14 shrink-0 items-center justify-between bg-transparent px-5 select-none"
    >
      <div className="flex items-center gap-3 text-[14px] text-ink-faint">
        <BrandMark size={32} className="text-ink-dim" />
        <span className="text-ink-dim">NextStation Launcher</span>
      </div>

      <div className="no-drag flex items-center gap-1.5" data-tauri-drag-region="false">
        {["minimize", "close"].map((k) => (
          <button
            key={k}
            type="button"
            onClick={() => void windowActions[k]()}
            aria-label={k}
            className="grid h-9 w-12 place-items-center rounded-md text-ink-faint transition-colors hover:bg-bg-elev2 hover:text-ink"
          >
            <svg width="12" height="12" viewBox="0 0 10 10" aria-hidden="true">
              {k === "minimize" && <path d="M2 5h6" stroke="currentColor" strokeWidth="1.8" />}
              {k === "close" && (
                <path d="m2.5 2.5 5 5m0-5-5 5" stroke="currentColor" strokeWidth="1.8" />
              )}
            </svg>
          </button>
        ))}
      </div>
    </header>
  )
}
