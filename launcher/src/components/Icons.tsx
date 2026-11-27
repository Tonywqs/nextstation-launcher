type IconProps = { size?: number; className?: string }

const base = (size: number, className?: string) => ({
  width: size,
  height: size,
  viewBox: "0 0 24 24",
  fill: "none" as const,
  stroke: "currentColor" as const,
  strokeWidth: 1.6,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true as const,
  className,
})

/** 排序：三条由长到短的线 */
export function IconSort({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M4 6h16" />
      <path d="M4 12h10" />
      <path d="M4 18h5" />
    </svg>
  )
}

/** 复制：两个错开的方框 */
export function IconCopy({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <rect x="9" y="9" width="12" height="12" rx="2" />
      <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
    </svg>
  )
}

/** 升序（配合排序按钮） */
export function IconArrowUp({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M12 19V5" />
      <path d="m6 11 6-6 6 6" />
    </svg>
  )
}

/** 降序（配合排序按钮） */
export function IconArrowDown({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M12 5v14" />
      <path d="m6 13 6 6 6-6" />
    </svg>
  )
}

/** 实例 */
export function IconInstances({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M12 3 21 7.5 12 12 3 7.5 12 3Z" />
      <path d="M3 12.2 12 16.7 21 12.2" />
      <path d="M3 16.7 12 21.2 21 16.7" />
    </svg>
  )
}

/** 新建：与「实例」同一族的层叠方块，右下角多一个加号（读作「再摞一层新的」） */
export function IconNew({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M10.8 4 18.2 7.3 10.8 10.6 3.4 7.3Z" />
      <path d="M3.4 11.6 10.8 14.9 18.2 11.6" />
      <path d="M3.4 15.3 10.8 18.6 18.2 15.3" />
      <path d="M19.4 16.2v6.2" />
      <path d="M16.3 19.3h6.2" />
    </svg>
  )
}

/** 下载 */
export function IconBrowse({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M12 3.5v9.5" />
      <path d="m8 9.5 4 4 4-4" />
      <path d="M4 15.5v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3" />
    </svg>
  )
}

/** 设置 */
export function IconSettings({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M4 7h16M4 12h9M17.5 12H20M4 17h16" />
    </svg>
  )
}

/** 关于 */
export function IconInfo({ size = 18, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <rect x="3.5" y="3.5" width="17" height="17" rx="4" />
      <path d="M12 11v5.5" />
      <path d="M12 8.2v.1" />
    </svg>
  )
}

export function IconSearch({ size = 16, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <circle cx="11" cy="11" r="6.2" />
      <path d="m15.6 15.6 3.4 3.4" />
    </svg>
  )
}

export function IconPlay({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)} fill="currentColor" stroke="none">
      <path d="M7 4.6c0-.9 1-1.4 1.7-1l10 7.4c.6.4.6 1.3 0 1.7l-10 7.4c-.7.4-1.7-.1-1.7-1V4.6Z" />
    </svg>
  )
}

export function IconTasks({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M4 6h10M4 11h7M4 16h5" />
      <path d="M17 12v7m0 0-3-3m3 3 3-3" />
    </svg>
  )
}

export function IconChevron({ size = 14, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="m6 9 6 6 6-6" />
    </svg>
  )
}

export function IconBack({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M20 12H4" />
      <path d="m10 6-6 6 6 6" />
    </svg>
  )
}

export function IconArrowRight({ size = 14, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M4 12h16" />
      <path d="m14 6 6 6-6 6" />
    </svg>
  )
}

export function IconMore({ size = 16, className }: IconProps) {
  return (
    <svg {...base(size, className)} fill="currentColor" stroke="none">
      <rect x="4" y="10.5" width="3" height="3" rx="1" />
      <rect x="10.5" y="10.5" width="3" height="3" rx="1" />
      <rect x="17" y="10.5" width="3" height="3" rx="1" />
    </svg>
  )
}

export function IconCheck({ size = 14, className }: IconProps) {
  return (
    <svg {...base(size, className)} strokeWidth={2.2}>
      <path d="m4 12.5 5 5L20 6.5" />
    </svg>
  )
}

export function IconClose({ size = 14, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M5 5 19 19M19 5 5 19" />
    </svg>
  )
}

export function IconRefresh({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M20 12a8 8 0 1 1-2.6-5.9" />
      <path d="M20 4.5V10h-5.5" />
    </svg>
  )
}

export function IconFolder({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M3.5 7.5a2 2 0 0 1 2-2h3.2l1.8 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-10Z" />
    </svg>
  )
}

export function IconFile({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M6 3.5h7.5L19 9v11.5H6V3.5Z" />
      <path d="M13 3.5V9h6" />
    </svg>
  )
}

export function IconMods({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <rect x="3.5" y="3.5" width="7" height="7" rx="1.6" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="1.6" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="1.6" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="1.6" />
    </svg>
  )
}

export function IconLog({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M4 6h16M4 12h16M4 18h10" />
    </svg>
  )
}

export function IconTrash({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M4 7h16M9 7V4.5h6V7M6.5 7l.8 12.5h9.4L17.5 7" />
    </svg>
  )
}

export function IconExternal({ size = 14, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M14 4h6v6" />
      <path d="M20 4l-8.5 8.5" />
      <path d="M18 14.5V18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h3.5" />
    </svg>
  )
}

/** 账号 */
export function IconUser({ size = 16, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <circle cx="12" cy="8.2" r="3.6" />
      <path d="M4.8 20c0-3.5 3.2-5.6 7.2-5.6s7.2 2.1 7.2 5.6" />
    </svg>
  )
}

/** Microsoft 账号（四格方块，不复制官方 logo） */
export function IconMicrosoft({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <rect x="3.6" y="3.6" width="7" height="7" rx="1.2" />
      <rect x="13.4" y="3.6" width="7" height="7" rx="1.2" />
      <rect x="3.6" y="13.4" width="7" height="7" rx="1.2" />
      <rect x="13.4" y="13.4" width="7" height="7" rx="1.2" />
    </svg>
  )
}

/** 退出登录 */
export function IconSignOut({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M10 4.5H6.5A2 2 0 0 0 4.5 6.5v11a2 2 0 0 0 2 2H10" />
      <path d="M16 8.5l3.5 3.5L16 15.5" />
      <path d="M19.5 12H9.5" />
    </svg>
  )
}

export function IconPlus({ size = 15, className }: IconProps) {
  return (
    <svg {...base(size, className)}>
      <path d="M12 5v14M5 12h14" />
    </svg>
  )
}
