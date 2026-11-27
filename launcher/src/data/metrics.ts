import { useEffect, useState } from "react"

export type Metrics = {
  netBps: number
  diskReadBps: number
  diskWriteBps: number
}

const EMPTY: Metrics = { netBps: 0, diskReadBps: 0, diskWriteBps: 0 }
const MAX_SAMPLES = 60

/** 任务页专用：每秒采样一次；离开页面就停。 */
export function useMetrics(active: boolean) {
  const [latest, setLatest] = useState<Metrics>(EMPTY)
  const [netHistory, setNetHistory] = useState<number[]>([])
  const [diskHistory, setDiskHistory] = useState<number[]>([])
  const [peak, setPeak] = useState(0)

  useEffect(() => {
    if (!active) return
    let cancelled = false

    const tick = async () => {
      if (!("__TAURI_INTERNALS__" in window)) return
      const { invoke } = await import("@tauri-apps/api/core")
      try {
        const metrics = await invoke<Metrics>("metrics_get")
        if (cancelled) return
        setLatest(metrics)
        setNetHistory((prev) => [...prev, metrics.netBps].slice(-MAX_SAMPLES))
        setDiskHistory((prev) =>
          [...prev, metrics.diskReadBps + metrics.diskWriteBps].slice(-MAX_SAMPLES),
        )
        setPeak((prev) => Math.max(prev, metrics.netBps))
      } catch {
        // 采样失败不影响页面
      }
    }

    void tick()
    const timer = window.setInterval(() => void tick(), 1000)
    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [active])

  return { latest, netHistory, diskHistory, peak }
}

