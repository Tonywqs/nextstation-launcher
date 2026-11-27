import { useEffect, useState } from "react"

/**
 * 模态登记：只用来回答"现在有没有模态打开"，给非模态浮件（更新提示、任务胶囊）
 * 在模态期间让位。视觉层级由 `surface-solid` 与 z 序保证，和这个计数无关。
 */
let openCount = 0
const listeners = new Set<() => void>()
const notify = () => listeners.forEach((fn) => fn())

export function useModalOpen(): boolean {
  const [, force] = useState(0)
  useEffect(() => {
    const listener = () => force((x) => x + 1)
    listeners.add(listener)
    return () => {
      listeners.delete(listener)
    }
  }, [])
  return openCount > 0
}

export function useRegisterModal(open: boolean) {
  useEffect(() => {
    if (!open) return
    openCount += 1
    notify()
    return () => {
      openCount = Math.max(0, openCount - 1)
      notify()
    }
  }, [open])
}

