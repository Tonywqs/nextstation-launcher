/** 极简折线图：固定采样点、自适应高度，不引图表库（U10）。 */
export function Sparkline({
  values,
  height = 56,
  className = "text-primary",
}: {
  values: number[]
  height?: number
  className?: string
}) {
  const width = 200
  const max = Math.max(1, ...values)
  const points = values.length
    ? values
        .map((value, index) => {
          const x = (index / Math.max(1, values.length - 1)) * width
          const y = height - 4 - (value / max) * (height - 8)
          return `${x.toFixed(1)},${y.toFixed(1)}`
        })
        .join(" ")
    : ""
  const area = points ? `0,${height} ${points} ${width},${height}` : ""

  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      className={`h-full w-full ${className}`}
      aria-hidden="true"
    >
      {area ? <polygon points={area} fill="currentColor" opacity="0.12" /> : null}
      {points ? (
        <polyline
          points={points}
          fill="none"
          stroke="currentColor"
          strokeWidth="1.6"
          strokeLinejoin="round"
          strokeLinecap="round"
        />
      ) : null}
    </svg>
  )
}

