import { useEffect, useState } from "react"
import { PackArt } from "./PackArt"

const covers = ["#3f6b52", "#3a5670", "#6f4a3a", "#4a3f6b", "#3f6b6a", "#6b4a55"]

export function packColor(seed: string) {
  let sum = 0
  for (const ch of seed) sum = (sum + ch.charCodeAt(0)) % covers.length
  return covers[sum]
}

/**
 * 有图标就显示图标，失败/未就绪回退到同尺寸色块，避免布局跳动。
 * `src` 必须是已经解析过的本地协议地址；远程 URL 由页面批量解析。
 */
export function PackIcon({
  src,
  remote,
  name,
  size = 40,
}: {
  src: string | null
  /** 本地缓存失败时直接试远程地址（PCL 的 fallback 思路）。 */
  remote?: string | null
  name: string
  size?: number
}) {
  const candidates = [src, remote].filter((value): value is string => !!value)
  const [index, setIndex] = useState(0)
  useEffect(() => {
    setIndex(0)
  }, [src, remote])

  const current = candidates[index]
  if (!current) {
    return <PackArt color={packColor(name)} name={name} size={size} />
  }
  return (
    <img
      src={current}
      alt=""
      width={size}
      height={size}
      loading="lazy"
      referrerPolicy="no-referrer"
      onError={() => setIndex((value) => value + 1)}
      className="shrink-0 rounded-lg border border-line-soft object-cover"
      style={{ width: size, height: size }}
    />
  )
}

