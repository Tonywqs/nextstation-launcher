import { invoke } from "@tauri-apps/api/core"
import type { CapeRef, SkinRef } from "./skin"

export type AccountKind = "microsoft" | "offline"

/** 账号当前能不能直接用 —— 只做这一件事的判断，不暴露令牌细节。 */
export type AccountStatus = "ok" | "expired"

export type Account = {
  id: string
  name: string
  kind: AccountKind
  status: AccountStatus
  uuid: string
  email: string
  color: string
  /** 上次校验/登录的时间戳（毫秒）。展示文案由前端格式化。 */
  lastCheckedAt: number
  /** 皮肤从哪来。正版走 Mojang，第三方皮肤站走站点，离线可上传，兜底 Steve。 */
  skin: SkinRef
  /** 披风从哪来。正版账号没披风就是 undefined，界面不渲染披风。 */
  cape?: CapeRef
}

/** `data/accounts.json` 的结构，与 Rust `AccountStore` 一一对应。 */
export type AccountStore = {
  version: number
  selected: string | null
  accounts: Account[]
}

export const emptyAccounts: AccountStore = { version: 1, selected: null, accounts: [] }

export async function loadAccounts(): Promise<AccountStore> {
  return invoke("accounts_load")
}

export async function addOfflineAccount(name: string): Promise<AccountStore> {
  return invoke("account_add_offline", { name })
}

export async function removeAccount(id: string): Promise<AccountStore> {
  return invoke("account_remove", { id })
}

export async function selectAccount(id: string): Promise<AccountStore> {
  return invoke("account_select", { id })
}

export async function setAccountSkin(id: string, dataUrl: string): Promise<AccountStore> {
  return invoke("account_set_skin", { id, dataUrl })
}

/** 设备码登录第一步：后端申请代码，用户在浏览器里输入。 */
export type DeviceCodeInfo = {
  userCode: string
  verificationUri: string
  expiresIn: number
  interval: number
  message: string
}

/**
 * 设备码轮询结果。`state` 只表达流程，`code` 是给界面映射文案的错误码：
 * expired / declined / xboxNoAccount / xboxChild / xboxRegion / xboxBanned /
 * appNotApproved / noProfile / xbl / xsts / mcLogin / profile / device。
 */
export type MsPollResult = {
  state: "pending" | "slow_down" | "done" | "error"
  account: Account | null
  code: string | null
  detail: string | null
}

export async function msDeviceStart(): Promise<DeviceCodeInfo> {
  return invoke("ms_device_start")
}

export async function msDevicePoll(): Promise<MsPollResult> {
  return invoke("ms_device_poll")
}

export async function msDeviceCancel(): Promise<void> {
  return invoke("ms_device_cancel")
}
