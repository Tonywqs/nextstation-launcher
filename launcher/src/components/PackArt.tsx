/** 整合包封面占位：纯色底 + 8×8 方块纹理 + 首字母。所有圆角来自令牌。 */
export function PackArt({
  color,
  name,
  size = 56,
  className = "",
}: {
  color: string
  name: string
  size?: number
  className?: string
}) {
  const cells: string[] = []
  for (let r = 0; r < 8; r++) {
    for (let c = 0; c < 8; c++) {
      if ((r * 7 + c * 3) % 5 === 0) cells.push(`${c},${r}`)
    }
  }
  return (
    <div
      className={`relative flex shrink-0 items-center justify-center overflow-hidden rounded-lg ring-1 ring-inset ring-white/10 ${className}`}
      style={{ width: size, height: size, backgroundColor: color }}
      aria-hidden="true"
    >
      <svg
        className="absolute inset-0 h-full w-full opacity-[0.16]"
        viewBox="0 0 8 8"
        preserveAspectRatio="none"
      >
        {cells.map((k) => {
          const [x, y] = k.split(",").map(Number)
          return <rect key={k} x={x} y={y} width={1} height={1} fill="#07100c" />
        })}
      </svg>
      <span
        className="relative font-semibold text-white/90"
        style={{ fontSize: Math.round(size * 0.34) }}
      >
        {name.trim().charAt(0).toUpperCase()}
      </span>
    </div>
  )
}
