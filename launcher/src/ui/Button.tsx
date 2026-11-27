import type { ButtonHTMLAttributes, ReactNode } from "react"
import { Tooltip } from "./Tooltip"

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger" | "link"
export type ButtonSize = "xs" | "sm" | "md" | "icon" | "iconSm"

const sizes: Record<ButtonSize, string> = {
  xs: "h-7 gap-1.5 px-2.5 text-[11.5px]",
  sm: "h-8 gap-1.5 px-3 text-[12.5px]",
  md: "h-9 gap-2 px-4 text-[13px]",
  icon: "h-8 w-8 justify-center",
  iconSm: "h-7 w-7 justify-center",
}

const variants: Record<ButtonVariant, string> = {
  primary:
    "bg-primary text-on-primary font-medium hover:bg-primary/90 active:bg-primary-dim disabled:hover:bg-primary",
  secondary:
    "border border-line bg-bg-elev2 text-ink hover:border-line-strong hover:bg-bg-elev3 active:bg-bg-elev2",
  ghost: "text-ink-dim hover:bg-white/5 hover:text-ink",
  danger: "border border-bad/40 text-bad hover:bg-bad/10 hover:border-bad/60",
  link: "px-0 text-primary hover:text-primary/80 hover:underline underline-offset-2",
}

type Props = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: ButtonVariant
  size?: ButtonSize
  icon?: ReactNode
  iconRight?: ReactNode
  tooltip?: string
}

/** 全站唯一的按钮实现：所有需要按钮的地方都调用它，不要就地写 <button>。 */
export function Button({
  variant = "secondary",
  size = "sm",
  icon,
  iconRight,
  tooltip,
  className = "",
  children,
  ...rest
}: Props) {
  const el = (
    <button
      type="button"
      {...rest}
      className={[
        "inline-flex items-center rounded-md font-normal whitespace-nowrap transition-colors duration-150",
        "disabled:cursor-not-allowed disabled:opacity-45",
        sizes[size],
        variants[variant],
        className,
      ].join(" ")}
    >
      {icon ? <span className="shrink-0 opacity-90">{icon}</span> : null}
      {children}
      {iconRight ? <span className="shrink-0 opacity-90">{iconRight}</span> : null}
    </button>
  )
  return tooltip ? <Tooltip label={tooltip}>{el}</Tooltip> : el
}

/** 图标按钮 = Button 的紧凑形态，语义上与 Button 同一套样式。 */
export function IconButton({
  label,
  variant = "ghost",
  size = "icon",
  icon,
  ...rest
}: Omit<Props, "children" | "icon" | "size" | "variant"> & {
  label: string
  variant?: ButtonVariant
  size?: "icon" | "iconSm"
  icon: ReactNode
}) {
  return (
    <Button {...rest} variant={variant} size={size} icon={icon} tooltip={label} aria-label={label} />
  )
}

/** 分段控件：一组互斥选项，替代散落的 tab 样按钮。 */
export function Segmented<T extends string>({
  options,
  value,
  onChange,
  size = "sm",
}: {
  options: { value: T; label: ReactNode; count?: number }[]
  value: T
  onChange: (v: T) => void
  size?: "xs" | "sm"
}) {
  return (
    <div className="inline-flex items-center gap-0.5 rounded-md border border-line bg-bg-elev p-0.5">
      {options.map((o) => {
        const active = o.value === value
        return (
          <button
            key={o.value}
            type="button"
            onClick={() => onChange(o.value)}
            aria-pressed={active}
            className={[
              "inline-flex items-center gap-1.5 rounded-sm transition-colors duration-150",
              size === "xs" ? "h-6 px-2 text-[11.5px]" : "h-7 px-2.5 text-[12px]",
              active
                ? "bg-primary/[0.14] text-primary ring-1 ring-inset ring-primary/25"
                : "text-ink-dim hover:bg-white/5 hover:text-ink",
            ].join(" ")}
          >
            {o.label}
            {typeof o.count === "number" ? (
              <span className="tnum text-[10.5px] opacity-70">{o.count}</span>
            ) : null}
          </button>
        )
      })}
    </div>
  )
}
