import { useEffect, useMemo, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { Button, Card, Dialog, Input, PageChrome, PageHeader, Tag } from "../ui"
import { IconChevron, IconFile, IconMicrosoft, IconPlus, IconSignOut, IconUser } from "../components/Icons"
import { SkinAvatar } from "../components/SkinAvatar"
import { resolveSkin } from "../data/skin"
import type { Account, AccountKind, DeviceCodeInfo } from "../data/account"
import { t } from "../i18n"

/** 设备码流程的机器错误码 → 文案键。后端只给码，文案全在前端。 */
const DEVICE_ERROR_KEYS: Record<string, string> = {
  expired: "accounts.msErrExpired",
  declined: "accounts.msErrDeclined",
  xboxNoAccount: "accounts.msErrNoXbox",
  xboxChild: "accounts.msErrChild",
  xboxRegion: "accounts.msErrRegion",
  xboxBanned: "accounts.msErrBanned",
  appNotApproved: "accounts.msErrNotApproved",
  noProfile: "accounts.msErrNoProfile",
  noClientId: "accounts.msErrNoClient",
  network: "accounts.msErrNetwork",
  start: "accounts.msErrNetwork",
}

export function AccountsPage({
  accounts,
  currentId,
  signingIn,
  device,
  deviceError,
  onSignIn,
  onCancelSignIn,
  onAddOffline,
  onSignOut,
  onSwitch,
  onUpdateAccount,
}: {
  accounts: Account[]
  currentId: string | null
  signingIn: boolean
  device: DeviceCodeInfo | null
  /** null = 没出错；否则是后端给的错误码，映射不到就落到通用文案。 */
  deviceError: string | null
  onSignIn: (kind: AccountKind) => void
  onCancelSignIn: () => void
  onAddOffline: (name: string) => Promise<void>
  onSignOut: (id: string) => void
  onSwitch: (id: string) => void
  onUpdateAccount: (id: string, patch: Partial<Account>) => void
}) {
  const [focusId, setFocusId] = useState<string | null>(currentId)
  const [confirmId, setConfirmId] = useState<string | null>(null)
  const [offlineOpen, setOfflineOpen] = useState(false)
  const [offlineName, setOfflineName] = useState("")
  const [offlineError, setOfflineError] = useState<string | null>(null)
  const [offlineBusy, setOfflineBusy] = useState(false)
  const fileRef = useRef<HTMLInputElement>(null)

  const openLink = (url: string) => {
    if (!("__TAURI_INTERNALS__" in window)) return
    void invoke("open_external", { url }).catch(() => {})
  }

  const openOffline = () => {
    setOfflineName("")
    setOfflineError(null)
    setOfflineOpen(true)
  }

  const submitOffline = async () => {
    const name = offlineName.trim()
    if (!name || name.length > 16 || name.includes('"')) {
      setOfflineError(t("accounts.nameInvalid"))
      return
    }
    setOfflineBusy(true)
    try {
      await onAddOffline(name)
      setOfflineOpen(false)
    } finally {
      setOfflineBusy(false)
    }
  }

  const index = useMemo(() => {
    const i = accounts.findIndex((a) => a.id === focusId)
    return i >= 0 ? i : 0
  }, [accounts, focusId])

  useEffect(() => {
    if (accounts.length && !accounts.some((a) => a.id === focusId)) setFocusId(accounts[0].id)
  }, [accounts, focusId])

  const focus = accounts[index] ?? null
  const target = accounts.find((a) => a.id === confirmId) ?? null
  const isCurrent = !!focus && focus.id === currentId
  const usable = !!focus && focus.status === "ok"

  const step = (d: number) => {
    if (accounts.length < 2) return
    const next = (index + d + accounts.length) % accounts.length
    setFocusId(accounts[next].id)
  }

  // 方向键切账号已移除（2026-11-19 决策 Q2）：账号切换只认左右箭头按钮。
  // 理由：账号页里有皮肤上传与输入框，全局劫持 ←/→ 会和光标移动、列表滚动打架。

  const pickSkinFile = (file: File | null) => {
    if (!file || !focus) return
    const reader = new FileReader()
    reader.onload = () => {
      const url = String(reader.result || "")
      if (url) onUpdateAccount(focus.id, { skin: { kind: "upload", dataUrl: url } })
    }
    reader.readAsDataURL(file)
  }

  return (
    <>
      <PageChrome>
        <PageHeader
          title={t("accounts.title")}
          meta={
            accounts.length > 1
              ? t("accounts.metaMany", { count: accounts.length })
              : t("accounts.metaSingle")
          }
          actions={
            <div className="flex items-center gap-2">
              <Button
                icon={<IconMicrosoft size={14} />}
                onClick={() => onSignIn("microsoft")}
                disabled={signingIn}
              >
                {signingIn ? t("accounts.waitingAuth") : t("accounts.addMicrosoft")}
              </Button>
              <Button icon={<IconPlus size={14} />} onClick={openOffline} disabled={signingIn}>
                {t("accounts.addOffline")}
              </Button>
            </div>
          }
        />
      </PageChrome>

      {!focus ? (
        <Card className="flex flex-col items-center px-6 py-14 text-center">
          <div className="grid h-14 w-14 place-items-center rounded-xl border border-line bg-bg-elev2 text-ink-dim">
            <IconUser size={26} />
          </div>
          <p className="mt-4 text-[15px] text-ink">{t("accounts.empty")}</p>
          <div className="mt-5 flex items-center gap-2">
            <Button variant="primary" icon={<IconMicrosoft size={14} />} onClick={() => onSignIn("microsoft")}>
              {t("accounts.addMicrosoft")}
            </Button>
            <Button icon={<IconPlus size={14} />} onClick={openOffline}>
              {t("accounts.addOffline")}
            </Button>
          </div>
        </Card>
      ) : (
        <div className="flex min-h-[calc(100vh-300px)] flex-col items-center justify-center">
          <div className="relative flex w-full items-center justify-center">
            <div className="absolute left-[calc(50%-250px)] top-1/2 -translate-y-1/2">
              <Button
                size="icon"
                variant="secondary"
                disabled={accounts.length < 2}
                onClick={() => step(-1)}
                aria-label={t("accounts.prev")}
              >
                <IconChevron size={16} className="rotate-90" />
              </Button>
            </div>

            <div className="relative flex flex-col items-center">
              {/* 当前账号：身后的铜色柔光 */}
              <div
                className="pointer-events-none absolute left-1/2 top-1/2 h-[190px] w-[210px] -translate-x-1/2 -translate-y-1/2 rounded-[28px] blur-[36px] transition-opacity"
                style={{ background: isCurrent ? "rgba(226,161,90,0.17)" : "transparent" }}
              />
              {/* 状态决定是否灰度：就绪才正常渲染皮肤 */}
              <div style={{ filter: usable ? undefined : "grayscale(1) brightness(0.86)" }}>
                <SkinAvatar skinUrl={resolveSkin(focus.skin)} size={135} />
              </div>

              {/* 站线：当前账号铜色，其余中性 */}
              <div
                className="pointer-events-none mt-3 h-[2px] w-[176px] rounded-xs"
                style={{
                  background: isCurrent
                    ? "linear-gradient(to right, transparent, #e2a15a 18%, #e2a15a 82%, transparent)"
                    : "linear-gradient(to right, transparent, rgba(255,255,255,0.12), transparent)",
                }}
              />
            </div>

            <div className="absolute right-[calc(50%-250px)] top-1/2 -translate-y-1/2">
              <Button
                size="icon"
                variant="secondary"
                disabled={accounts.length < 2}
                onClick={() => step(1)}
                aria-label={t("accounts.next")}
              >
                <IconChevron size={16} className="-rotate-90" />
              </Button>
            </div>
          </div>

          <div className="mt-5 flex flex-col items-center">
            <div className="flex items-center gap-2">
                            {isCurrent ? <span className="h-1.5 w-1.5 rounded-[1px] bg-primary" /> : null}
              <span className={"text-[17px] leading-none " + (isCurrent ? "text-ink" : "text-ink-dim")}>
                {focus.name}
              </span>
                            {isCurrent ? <Tag tone="primary">{t("accounts.current")}</Tag> : null}
            </div>

            <div className="mt-2.5 flex items-center gap-1.5">
              <Tag
                tone="neutral"
                className={focus.kind === "microsoft" ? "ml-glow ml-rgb" : ""}
              >
                {focus.kind === "offline" ? t("accounts.kindOffline") : "Microsoft"}
              </Tag>
              {usable ? (
                <Tag tone="good">{t("accounts.ready")}</Tag>
              ) : (
                <Tag tone="bad">{t("accounts.needRelogin")}</Tag>
              )}
            </div>


            <div className="mt-4 flex items-center gap-2">
              {isCurrent ? null : (
                <Button variant="primary" onClick={() => onSwitch(focus.id)}>
                  {t("accounts.setCurrent")}
                </Button>
              )}
              {focus.kind === "offline" ? (
                <Button icon={<IconFile size={13} />} onClick={() => fileRef.current?.click()}>
                  {t("accounts.uploadSkin")}
                </Button>
              ) : null}
              {usable ? null : (
                <Button onClick={() => onSignIn(focus.kind)} disabled={signingIn}>
                  {signingIn ? t("accounts.waitingAuthShort") : t("accounts.relogin")}
                </Button>
              )}
              <Button variant="ghost" icon={<IconSignOut size={13} />} onClick={() => setConfirmId(focus.id)}>
                {t("accounts.signOut")}
              </Button>
            </div>

            <div className="mt-5 flex items-center gap-2">
              {accounts.map((a, i) => (
                <span
                  key={a.id}
                  className={
                    "h-[3px] rounded-xs transition-all " +
                          (i === index ? "w-5 bg-primary" : "w-2.5 bg-line-strong")
                  }
                />
              ))}
            </div>

          </div>

          <input
            ref={fileRef}
            type="file"
            accept="image/png,image/*"
            className="hidden"
            onChange={(e) => {
              pickSkinFile(e.target.files?.[0] ?? null)
              e.target.value = ""
            }}
          />
        </div>
      )}

      <Dialog
        open={confirmId !== null}
        title={t("accounts.signOutTitle")}
        desc={
          target
            ? t("accounts.signOutDesc", { name: target.name })
            : ""
        }
        confirmLabel={t("accounts.signOut")}
        cancelLabel={t("common.cancel")}
        onCancel={() => setConfirmId(null)}
        onConfirm={() => {
          if (confirmId) onSignOut(confirmId)
          setConfirmId(null)
        }}
      />

      <Dialog
        open={offlineOpen}
        title={t("accounts.addOfflineTitle")}
        desc={t("accounts.addOfflineDesc")}
        confirmLabel={t("accounts.addOffline")}
        cancelLabel={t("common.cancel")}
        confirmDisabled={offlineBusy}
        onCancel={() => setOfflineOpen(false)}
        onConfirm={() => {
          void submitOffline()
        }}
      >
        <div className="mt-1">
          <Input
            value={offlineName}
            onChange={(event) => {
              setOfflineName(event.target.value)
              setOfflineError(null)
            }}
            placeholder={t("accounts.nameHint")}
            maxLength={16}
            autoFocus
            spellCheck={false}
          />
          {offlineError ? <p className="mt-2 text-[11.5px] text-bad">{offlineError}</p> : null}
        </div>
      </Dialog>

      <Dialog
        open={device !== null || deviceError !== null}
        title={deviceError ? t("accounts.msFailedTitle") : t("accounts.msTitle")}
        desc={
          deviceError
            ? t(DEVICE_ERROR_KEYS[deviceError] ?? "accounts.msErrGeneric")
            : t("accounts.msDesc")
        }
        confirmLabel={
          deviceError ? t("accounts.msRetry") : t("accounts.msOpenBrowser")
        }
        cancelLabel={deviceError ? t("common.close") : t("common.cancel")}
        onCancel={onCancelSignIn}
        onConfirm={() => {
          if (deviceError) {
            onSignIn("microsoft")
          } else if (device) {
            openLink(device.verificationUri)
          }
        }}
      >
        {device ? (
          <div className="mt-1 flex flex-col items-center gap-3">
            <div className="select-all rounded-lg border border-line bg-bg-elev2 px-5 py-3 text-[26px] font-semibold tracking-[0.18em] text-ink">
              {device.userCode}
            </div>
            <p className="text-[12px] text-ink-dim">{t("accounts.msCodeHint")}</p>
            <p className="select-all break-all text-[11.5px] text-ink-dim">
              {device.verificationUri}
            </p>
            <p className="text-[11.5px] text-ink-faint">{t("accounts.msWaiting")}</p>
          </div>
        ) : null}
      </Dialog>
    </>
  )
}
