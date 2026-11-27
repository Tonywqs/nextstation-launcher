import { Card } from "./Surface"

/** 下载列表的骨架屏：尺寸对齐 `ListRow size="lg"`，避免加载完成时跳高度。 */
export function ListSkeleton({ rows = 5 }: { rows?: number }) {
  return (
    <Card className="overflow-hidden">
      {Array.from({ length: rows }).map((_, index) => (
        <div
          key={index}
          className={
            "flex items-center gap-3.5 px-4 py-3 " +
            (index > 0 ? "border-t border-line-soft" : "")
          }
        >
          <div className="h-12 w-12 shrink-0 animate-pulse rounded-lg bg-white/[0.06]" />
          <div className="min-w-0 flex-1">
            <div className="h-3.5 w-2/5 animate-pulse rounded bg-white/[0.08]" />
            <div className="mt-2.5 flex gap-2">
              <div className="h-4 w-24 animate-pulse rounded bg-white/[0.05]" />
              <div className="h-4 w-16 animate-pulse rounded bg-white/[0.05]" />
              <div className="h-4 w-24 animate-pulse rounded bg-white/[0.05]" />
            </div>
          </div>
        </div>
      ))}
    </Card>
  )
}

