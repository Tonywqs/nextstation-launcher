/** 皮肤来源。正版走 Mojang，第三方皮肤站走站点，离线账号可上传本地皮肤，兜底是默认 Steve。 */
/** 模型体型：classic 是标准 4 格手臂（Steve），slim 是细 3 格手臂（Alex）。 */
export type SkinModelType = "classic" | "slim"

export type SkinRef =
  | { kind: "mojang"; model?: SkinModelType }
  | { kind: "site"; site: string; model?: SkinModelType }
  | { kind: "upload"; dataUrl: string; model?: SkinModelType }
  | { kind: "asset"; url: string; model?: SkinModelType; note?: string }
  | { kind: "default" }

export function skinLabel(skin: SkinRef): string {
  if (skin.kind === "asset") return skin.note || "内置皮肤"
  if (skin.kind === "mojang") return "Mojang"
  if (skin.kind === "site") return skin.site
  if (skin.kind === "upload") return "本地文件"
  return "默认 Steve"
}

/** 这颗皮肤用哪种体型。默认 classic。 */
export function skinModelOf(skin: SkinRef): SkinModelType {
  return skin.kind === "default" ? "classic" : skin.model || "classic"
}

/** 一个皮肤面在 64×64 贴图里的位置与格数。 */
export type Uv = { x: number; y: number; w: number; h: number }
export type FaceUvs = { front: Uv; back: Uv; left: Uv; right: Uv; top: Uv; bottom: Uv }

const uv = (x: number, y: number, w: number, h: number): Uv => ({ x, y, w, h })

/** 标准 64×64 皮肤布局（classic 4 格手臂）。 */
export const SKIN_UV = {
  head: {
    top: uv(8, 0, 8, 8),
    bottom: uv(16, 0, 8, 8),
    right: uv(0, 8, 8, 8),
    front: uv(8, 8, 8, 8),
    left: uv(16, 8, 8, 8),
    back: uv(24, 8, 8, 8),
  },
  body: {
    top: uv(20, 16, 8, 4),
    bottom: uv(28, 16, 8, 4),
    right: uv(16, 20, 4, 12),
    front: uv(20, 20, 8, 12),
    left: uv(28, 20, 4, 12),
    back: uv(32, 20, 8, 12),
  },
  rightArm: {
    top: uv(44, 16, 4, 4),
    bottom: uv(48, 16, 4, 4),
    right: uv(40, 20, 4, 12),
    front: uv(44, 20, 4, 12),
    left: uv(48, 20, 4, 12),
    back: uv(52, 20, 4, 12),
  },
  leftArm: {
    top: uv(36, 48, 4, 4),
    bottom: uv(40, 48, 4, 4),
    right: uv(32, 52, 4, 12),
    front: uv(36, 52, 4, 12),
    left: uv(40, 52, 4, 12),
    back: uv(44, 52, 4, 12),
  },
  rightLeg: {
    top: uv(4, 16, 4, 4),
    bottom: uv(8, 16, 4, 4),
    right: uv(0, 20, 4, 12),
    front: uv(4, 20, 4, 12),
    left: uv(8, 20, 4, 12),
    back: uv(12, 20, 4, 12),
  },
  leftLeg: {
    top: uv(20, 48, 4, 4),
    bottom: uv(24, 48, 4, 4),
    right: uv(16, 52, 4, 12),
    front: uv(20, 52, 4, 12),
    left: uv(24, 52, 4, 12),
    back: uv(28, 52, 4, 12),
  },
} as const

/** 细手臂（slim / Alex）的手臂 UV：手臂只有 3 格宽。 */
export const SKIN_UV_SLIM: SkinModuleUvs = {
  head: SKIN_UV.head,
  body: SKIN_UV.body,
  rightArm: {
    top: uv(44, 16, 3, 4),
    bottom: uv(47, 16, 3, 4),
    right: uv(40, 20, 4, 12),
    front: uv(44, 20, 3, 12),
    left: uv(47, 20, 4, 12),
    back: uv(51, 20, 3, 12),
  },
  leftArm: {
    top: uv(36, 48, 3, 4),
    bottom: uv(39, 48, 3, 4),
    right: uv(32, 52, 4, 12),
    front: uv(36, 52, 3, 12),
    left: uv(39, 52, 4, 12),
    back: uv(43, 52, 3, 12),
  },
  rightLeg: SKIN_UV.rightLeg,
  leftLeg: SKIN_UV.leftLeg,
}

export type SkinModuleUvs = {
  head: FaceUvs
  body: FaceUvs
  rightArm: FaceUvs
  leftArm: FaceUvs
  rightLeg: FaceUvs
  leftLeg: FaceUvs
}
/* ─────────────────────── 第二层（overlay）─────────────────────── */

/**
 * 1.8+ 皮肤的「第二层」：帽子 / 外套 / 袖子 / 裤腿，各是同一套六面结构，整块在贴图上
 * 各占一段。overlay 在模型里是比 base 每边大 0.5 格的盒子，所以显示时天然有 8/9 的
 * 拉伸 —— 和原版一致，不用额外算。
 */
export const SKIN_UV_OVERLAY: SkinModuleUvs = {
  head: {
    top: uv(40, 0, 8, 8),
    bottom: uv(48, 0, 8, 8),
    right: uv(32, 8, 8, 8),
    front: uv(40, 8, 8, 8),
    left: uv(48, 8, 8, 8),
    back: uv(56, 8, 8, 8),
  },
  body: {
    top: uv(20, 32, 8, 4),
    bottom: uv(28, 32, 8, 4),
    right: uv(16, 36, 4, 12),
    front: uv(20, 36, 8, 12),
    left: uv(28, 36, 4, 12),
    back: uv(32, 36, 8, 12),
  },
  rightArm: {
    top: uv(44, 32, 4, 4),
    bottom: uv(48, 32, 4, 4),
    right: uv(40, 36, 4, 12),
    front: uv(44, 36, 4, 12),
    left: uv(48, 36, 4, 12),
    back: uv(52, 36, 4, 12),
  },
  leftArm: {
    top: uv(52, 48, 4, 4),
    bottom: uv(56, 48, 4, 4),
    right: uv(48, 52, 4, 12),
    front: uv(52, 52, 4, 12),
    left: uv(56, 52, 4, 12),
    back: uv(60, 52, 4, 12),
  },
  rightLeg: {
    top: uv(4, 32, 4, 4),
    bottom: uv(8, 32, 4, 4),
    right: uv(0, 36, 4, 12),
    front: uv(4, 36, 4, 12),
    left: uv(8, 36, 4, 12),
    back: uv(12, 36, 4, 12),
  },
  leftLeg: {
    top: uv(4, 48, 4, 4),
    bottom: uv(8, 48, 4, 4),
    right: uv(0, 52, 4, 12),
    front: uv(4, 52, 4, 12),
    left: uv(8, 52, 4, 12),
    back: uv(12, 52, 4, 12),
  },
}

/** 细手臂（slim）的第二层：袖子同样只有 3 格宽。 */
export const SKIN_UV_OVERLAY_SLIM: SkinModuleUvs = {
  head: SKIN_UV_OVERLAY.head,
  body: SKIN_UV_OVERLAY.body,
  rightArm: {
    top: uv(44, 32, 3, 4),
    bottom: uv(47, 32, 3, 4),
    right: uv(40, 36, 4, 12),
    front: uv(44, 36, 3, 12),
    left: uv(47, 36, 4, 12),
    back: uv(51, 36, 3, 12),
  },
  leftArm: {
    top: uv(36, 48, 3, 4),
    bottom: uv(39, 48, 3, 4),
    right: uv(32, 52, 4, 12),
    front: uv(36, 52, 3, 12),
    left: uv(39, 52, 4, 12),
    back: uv(43, 52, 3, 12),
  },
  rightLeg: SKIN_UV_OVERLAY.rightLeg,
  leftLeg: SKIN_UV_OVERLAY.leftLeg,
}

let cachedDefault: string | null = null

/** 拿不到真皮肤时的兜底：按 Steve 配色程序生成一张 64×64 皮肤，和真皮肤走同一套 UV 管线。 */
export function defaultSkinDataUrl(): string {
  if (cachedDefault) return cachedDefault
  if (typeof document === "undefined") return ""
  const cv = document.createElement("canvas")
  cv.width = 64
  cv.height = 64
  const g = cv.getContext("2d")
  if (!g) return ""
  const put = (x: number, y: number, w: number, h: number, fill: string) => {
    g.fillStyle = fill
    g.fillRect(x, y, w, h)
  }
  const SKIN = "#d7a184"
  const HAIR = "#2f2016"
  const SHIRT = "#2f7f9e"
  const PANTS = "#3d3d6b"
  const SHOE = "#4c4c55"

  // 头
  put(8, 0, 8, 8, SKIN)
  put(16, 0, 8, 8, SKIN)
  put(0, 8, 8, 8, SKIN)
  put(8, 8, 8, 8, SKIN)
  put(16, 8, 8, 8, SKIN)
  put(24, 8, 8, 8, SKIN)
  // 头发
  put(8, 0, 8, 8, HAIR)
  put(0, 8, 8, 3, HAIR)
  put(16, 8, 8, 3, HAIR)
  put(24, 8, 8, 4, HAIR)
  put(8, 8, 8, 2, HAIR)
  put(8, 8, 1, 8, HAIR)
  put(15, 8, 1, 8, HAIR)
  // 五官
  put(9, 11, 2, 1, "#f4f7f5")
  put(13, 11, 2, 1, "#f4f7f5")
  put(9, 11, 1, 1, "#2b2b2b")
  put(14, 11, 1, 1, "#2b2b2b")
  put(11, 14, 2, 1, "#8f5b45")
  // 身体
  put(20, 16, 8, 4, SHIRT)
  put(28, 16, 8, 4, SHIRT)
  put(16, 20, 4, 12, SHIRT)
  put(20, 20, 8, 12, SHIRT)
  put(28, 20, 4, 12, SHIRT)
  put(32, 20, 8, 12, SHIRT)
  // 右臂
  put(44, 16, 4, 4, SHIRT)
  put(48, 16, 4, 4, SKIN)
  put(40, 20, 4, 12, SHIRT)
  put(44, 20, 4, 8, SHIRT)
  put(44, 28, 4, 4, SKIN)
  put(48, 20, 4, 8, SHIRT)
  put(48, 28, 4, 4, SKIN)
  put(52, 20, 4, 12, SHIRT)
  // 左臂
  put(36, 48, 4, 4, SHIRT)
  put(40, 48, 4, 4, SKIN)
  put(32, 52, 4, 12, SHIRT)
  put(36, 52, 4, 8, SHIRT)
  put(36, 60, 4, 4, SKIN)
  put(40, 52, 4, 8, SHIRT)
  put(40, 60, 4, 4, SKIN)
  put(44, 52, 4, 12, SHIRT)
  // 右腿
  put(4, 16, 4, 4, PANTS)
  put(8, 16, 4, 4, SHOE)
  put(0, 20, 4, 12, PANTS)
  put(4, 20, 4, 10, PANTS)
  put(4, 30, 4, 2, SHOE)
  put(8, 20, 4, 10, PANTS)
  put(8, 30, 4, 2, SHOE)
  put(12, 20, 4, 12, PANTS)
  // 左腿
  put(20, 48, 4, 4, PANTS)
  put(24, 48, 4, 4, SHOE)
  put(16, 52, 4, 12, PANTS)
  put(20, 52, 4, 10, PANTS)
  put(20, 62, 4, 2, SHOE)
  put(24, 52, 4, 10, PANTS)
  put(24, 62, 4, 2, SHOE)
  put(28, 52, 4, 12, PANTS)

  cachedDefault = cv.toDataURL("image/png")
  return cachedDefault
}

/** 解析出可以贴到模型上的皮肤图 URL。拿不到就是默认 Steve。 */
export function resolveSkin(skin: SkinRef): string {
  if (skin.kind === "asset" && skin.url) return skin.url
  if (skin.kind === "upload" && skin.dataUrl) return skin.dataUrl
  return defaultSkinDataUrl()
}


/* ─────────────────────────── 披风 ─────────────────────────── */

/**
 * 披风从哪来。正版账号的披风由 Mojang 下发，没有就是没有；离线账号可以自己传一张；
 * 兜底用内置生成的一张（保证任何情况下都有一块能看的布料）。
 */
export type CapeRef =
  | { kind: "asset"; url: string; note?: string }
  | { kind: "upload"; dataUrl: string }
  | { kind: "builtin" }

/**
 * 披风贴图的 UV（标准 64×32 披风图）。
 * 关键点：披风和皮肤是两张图，尺寸也不同（皮肤 64×64、披风 64×32），
 * 所以贴图换算不能复用皮肤那一套，见 SkinModel 里的 CAPE_TEX。
 */
export const CAPE_UV: FaceUvs = {
  top: uv(1, 0, 10, 1),
  bottom: uv(11, 0, 10, 1),
  right: uv(0, 1, 1, 16),
  front: uv(1, 1, 10, 16),
  left: uv(11, 1, 1, 16),
  back: uv(12, 1, 10, 16),
}

export function capeLabel(cape: CapeRef | undefined): string {
  if (!cape) return "无披风"
  if (cape.kind === "asset") return cape.note || "站点披风"
  if (cape.kind === "upload") return "本地文件"
  return "内置披风"
}

/** 解析出可以贴到模型上的披风图；没有披风返回 null（界面据此决定要不要渲染）。 */
export function resolveCape(cape: CapeRef | undefined): string | null {
  if (!cape) return null
  if (cape.kind === "asset") return cape.url || null
  if (cape.kind === "upload") return cape.dataUrl || null
  return defaultCapeDataUrl()
}

let cachedCape: string | null = null

/** 内置披风：按 64×32 披风图布局程序生成，和真披风走同一套 UV 管线。 */
export function defaultCapeDataUrl(): string {
  if (cachedCape) return cachedCape
  if (typeof document === "undefined") return ""
  const cv = document.createElement("canvas")
  cv.width = 64
  cv.height = 32
  const g = cv.getContext("2d")
  if (!g) return ""
  // 底色：铜色斜向渐变，和系统的"需要你决策"铜色系同一家族（披风只是装饰，不代表状态）
  const grad = g.createLinearGradient(0, 0, 64, 32)
  grad.addColorStop(0, "#8c5a2e")
  grad.addColorStop(0.55, "#c07a3a")
  grad.addColorStop(1, "#6d3f1f")
  g.fillStyle = grad
  g.fillRect(0, 0, 64, 32)
  // 正面 (1,1)-(11,17)：中间一条深色竖带 + 底部一条浅色横条
  g.fillStyle = "rgba(28,16,8,0.55)"
  g.fillRect(4, 1, 3, 16)
  g.fillStyle = "rgba(255,226,180,0.5)"
  g.fillRect(1, 13, 10, 2)
  // 背面 (12,1)-(22,17)：同样的构图，省得背面是一块纯色
  g.fillStyle = "rgba(28,16,8,0.35)"
  g.fillRect(15, 1, 3, 16)
  g.fillStyle = "rgba(255,226,180,0.3)"
  g.fillRect(12, 13, 10, 2)
  cachedCape = cv.toDataURL("image/png")
  return cachedCape
}

