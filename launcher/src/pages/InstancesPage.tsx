import { useState } from "react"
import { Button, Card, EmptyState, PageChrome, PageHeader, SearchInput, SortMenu, useEscape } from "../ui"
import { naturalDir } from "../ui/SortMenu"
import type { SortDir } from "../ui/SortMenu"
import { IconArrowRight, IconChevron, IconFolder, IconPlay, IconPlus, IconRefresh } from "../components/Icons"
import { PackArt } from "../components/PackArt"
import { InfoPill } from "../components/InfoPill"
import { AccountChip } from "../components/AccountChip"
import type { Account } from "../data/account"
import type { Instance } from "../data/instances"
import { t } from "../i18n"

type SortKey = "recent" | "name" | "size" | "mods"

const SORT_LABEL: Record<SortKey, string> = {
  recent: "instances.sort.recent",
  name: "instances.sort.name",
  size: "instances.sort.size",
  mods: "instances.sort.mods",
}

function Metric({ k, v, w }: { k: string; v: string; w: string }) {
  return (
    <div className={w}>
      <div className="text-[11px] text-ink-faint">{k}</div>
      <div className="tnum mt-1 truncate text-[12.5px] text-ink">{v}</div>
    </div>
  )
}

export function InstancesPage({
  instances,
  onOpen,
  onLaunch,
  account,
  signingIn,
  onOpenAccounts,
  onCreate,
}: {
  instances: Instance[]
  onOpen: (id: string) => void
  onLaunch: (name: string) => void
  account?: Account | null
  signingIn?: boolean
  onOpenAccounts: () => void
  /** 「新建实例」= 去下载页选一个整合包装进来，不在实例页弹表单。 */
  onCreate: () => void
}) {
  const [query, setQuery] = useState("")
  const [openId, setOpenId] = useState<string | null>(null)
  const [sort, setSort] = useState<SortKey>("recent")
  const [dir, setDir] = useState<SortDir>(naturalDir("recent"))
  const updatable = instances.filter((i) => i.updateTo).length
  // Esc 在这一层能退的东西就是「展开着的那张胶囊」。收起它既是「退一层」，
  // 也顺手把那张卡片上的铜色描边走掉 —— 用户按 Esc 的本意常常就是「取消选中」。
  useEscape(() => {
    if (!openId) return false
    setOpenId(null)
    return true
  })
  /** 「最近游玩」用数据里的原始次序当排序键（mock 数据就是按最近玩过排的）。 */
  const rank = new Map(instances.map((i, idx) => [i.id, idx]))
  const list = instances
    .filter((i) => i.name.toLowerCase().includes(query.trim().toLowerCase()))
    .slice()
    .sort((a, b) => {
      const raw =
        sort === "name"
          ? a.name.localeCompare(b.name, "zh")
          : sort === "size"
            ? parseFloat(a.size) - parseFloat(b.size)
            : sort === "mods"
              ? a.mods - b.mods
              : (rank.get(a.id) ?? 0) - (rank.get(b.id) ?? 0)
      return dir === "asc" ? raw : -raw
    })

  return (
    <>
      <PageChrome>
        <PageHeader
          title={t("instances.title")}
          meta={t("instances.meta", { count: instances.length, updates: updatable })}
          actions={<AccountChip account={account} signingIn={signingIn} onClick={onOpenAccounts} />}
        />
      </PageChrome>

      <div className="mb-5 flex items-center gap-2.5">
        <SortMenu
          value={sort}
          options={(Object.keys(SORT_LABEL) as SortKey[]).map((k) => ({
            value: k,
            label: t(SORT_LABEL[k]),
          }))}
          onChange={(k) => {
            setSort(k)
            setDir(naturalDir(k))
          }}
          dir={dir}
          onDirChange={setDir}
        />
        <SearchInput
          placeholder={t("instances.searchPlaceholder")}
          value={query}
          onChange={setQuery}
          className="min-w-0 flex-1"
        />
        <Button variant="ghost" icon={<IconRefresh size={14} />}>
          {t("instances.checkUpdates")}
        </Button>
        <Button icon={<IconPlus size={14} />} onClick={onCreate}>
          {t("instances.create")}
        </Button>
      </div>

      <div className="flex flex-col gap-3">
        {list.map((inst) => (
          <Card
            key={inst.id}
            className={`cursor-pointer rounded-[18px] transition-colors hover:border-line-strong ${
              openId === inst.id
            ? "border-primary/45 shadow-[0_0_0_1px_rgba(225,135,107,0.25),0_16px_36px_-24px_rgba(225,135,107,0.5)]"
                : ""
            }`}
          >
            <div
              role="button"
              tabIndex={0}
              onClick={() => setOpenId(openId === inst.id ? null : inst.id)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault()
                  setOpenId(openId === inst.id ? null : inst.id)
                }
              }}
              className="flex items-center gap-4 px-5 py-4"
            >
              <PackArt color={inst.cover} name={inst.name} size={56} />

              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="truncate text-[15px] font-medium text-ink">
                    {inst.name}
                  </span>
                </div>
                <div className="mt-2 flex flex-wrap items-center gap-1.5">
                  <InfoPill>Minecraft {inst.mc}</InfoPill>
                  <InfoPill>{inst.loader}</InfoPill>
                  <InfoPill>{t("instances.modsCount", { count: inst.mods })}</InfoPill>
                  {inst.updateTo ? (
                    <InfoPill tone="good" dot mono>
                      {inst.version} → {inst.updateTo}
                    </InfoPill>
                  ) : (
                    <InfoPill mono>{inst.version}</InfoPill>
                  )}
                </div>
              </div>

              <div className="ml-auto hidden shrink-0 items-center gap-7 pl-7 md:flex">
                <Metric k={t("instances.playTime")} v={inst.playTime} w="w-[78px]" />
                <Metric k={t("instances.size")} v={inst.size} w="w-[62px]" />
                <Metric k={t("instances.lastBackup")} v={inst.lastBackup} w="w-[92px]" />
              </div>

              <IconChevron
                size={14}
                className={`shrink-0 text-ink-faint transition-transform duration-200 ${
                  openId === inst.id ? "rotate-180" : ""
                }`}
              />
            </div>

            {openId === inst.id ? (
              <div className="flex flex-wrap items-center gap-2.5 border-t border-line-soft px-5 pb-4 pt-3.5">
                <Button
                  size="sm"
                  variant="primary"
                  icon={<IconPlay size={13} />}
                  onClick={() => onLaunch(inst.name)}
                >
                  {t("instances.launch")}
                </Button>
                <Button size="sm" variant="secondary" icon={<IconFolder size={13} />}>
                  {t("instances.openInstance")}
                </Button>
                <Button size="sm" variant="secondary" icon={<IconFolder size={13} />}>
                  {t("instances.openMods")}
                </Button>
                <Button size="sm" variant="secondary" icon={<IconFolder size={13} />}>
                  {t("instances.openSaves")}
                </Button>
                <Button
                  size="sm"
                  variant="link"
                  iconRight={<IconArrowRight size={13} />}
                  className="ml-auto"
                  onClick={() => onOpen(inst.id)}
                >
                  {t("instances.detail")}
                </Button>
              </div>
            ) : null}
          </Card>
        ))}
      </div>

      {list.length === 0 ? (
        <EmptyState
          title={t("instances.emptyTitle")}
          action={
            <Button size="sm" onClick={() => setQuery("")}>
              {t("instances.clearSearch")}
            </Button>
          }
        />
      ) : null}
    </>
  )
}
