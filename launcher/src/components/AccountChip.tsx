import { IconChevron, IconUser } from "./Icons"
import type { Account } from "../data/account"
import { t } from "../i18n"

/**
 * 账号状态胶囊：实例页把它放在页头右侧。
 * 未登录时是一颗铜色按钮（引导登录），已登录时是账号卡（点击进账号页做切换/退出）。
 */
export function AccountChip({
  account,
  signingIn,
  onClick,
}: {
  account?: Account | null
  signingIn?: boolean
  onClick: () => void
}) {
  if (!account) {
    return (
      <button
        type="button"
        onClick={onClick}
      className="flex h-8 items-center gap-2 rounded-lg border border-primary/45 bg-primary/[0.10] px-3 text-[12.5px] font-medium text-primary transition-colors hover:bg-primary/[0.16]"
      >
        <IconUser size={14} />
        {signingIn ? t("accounts.waitingAuth") : t("accounts.login")}
      </button>
    )
  }
  return (
    <button
      type="button"
      onClick={onClick}
      title={t("accounts.chipTitle")}
      className="group flex h-8 items-center gap-2 rounded-lg border border-line bg-bg-elev/70 pl-1.5 pr-2.5 transition-colors hover:border-line-strong"
    >
      <span
        className="grid h-5 w-5 place-items-center rounded-[5px] text-[10px] font-medium text-white/90"
        style={{ background: account.color }}
      >
        {account.name.slice(0, 1).toUpperCase()}
      </span>
          <span className="text-[12.5px] text-ink group-hover:text-primary">{account.name}</span>
      <IconChevron size={12} className="rotate-90 text-ink-faint" />
    </button>
  )
}
