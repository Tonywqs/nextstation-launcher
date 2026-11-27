import type { ReactNode } from "react"

/**
 * 悬浮提示：把任意控件包一层即可获得统一的气泡。
 * 纯 CSS 驱动（group-hover），不阻塞指针，不参与布局。
 */
export function Tooltip({
  label,
  side = "top",
  children,
}: {
  label: ReactNode
  side?: "top" | "bottom"
  children: ReactNode
}) {
  return (
    <span data-tip className="group/tt relative inline-flex">
      {children}
      <span
        role="tooltip"
        className={[
          "pointer-events-none absolute left-1/2 z-50 -translate-x-1/2 whitespace-nowrap",
          "rounded-sm border border-line-strong bg-surface-solid px-2 py-1 text-[11px] leading-none text-ink",
          "opacity-0 shadow-[0_8px_20px_-8px_rgba(0,0,0,0.9)] transition-opacity duration-150",
          // 键盘焦点由 index.css 的 `[data-tip]:has(:focus-visible)` 打开；
          // 不用 :focus-within——鼠标点完按钮会保留焦点，气泡会卡住不消失。
          "group-hover/tt:opacity-100",
          side === "top" ? "bottom-[calc(100%+6px)]" : "top-[calc(100%+6px)]",
        ].join(" ")}
      >
        {label}
      </span>
    </span>
  )
}
