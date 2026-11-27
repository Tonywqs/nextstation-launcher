/**
 * 实例详情页的模拟数据。
 *
 * 放在 data/ 而不是页面里：这些是「数据」（模组名、存档名、简介），不是界面文案，
 * 不该进翻译文件；`i18n-check` 会跳过整个 data 目录。接真数据时整份替换即可。
 */

export type BrowseItem = { name: string; author: string; ver: string; size: string; desc: string }

export const browseLists: Record<
  "mods" | "resourcepacks" | "shaders" | "datapacks",
  BrowseItem[]
> = {
  mods: [
    { name: "Iris Shaders", author: "coderbot", ver: "1.6.11", size: "2.1 MB", desc: "让光影跑在 Sodium 上" },
    { name: "Jade", author: "Snownee", ver: "11.6.1", size: "1.2 MB", desc: "看向方块时显示它是什么、属于谁" },
    { name: "Mouse Tweaks", author: "YaLTeR", ver: "2.25", size: "0.1 MB", desc: "用鼠标拖拽整理背包" },
    { name: "Sound Physics Remastered", author: "henkelmax", ver: "1.3.3", size: "0.6 MB", desc: "给声音加混响与遮挡，洞穴里有回声" },
  ],
  resourcepacks: [
    { name: "Faithful 32x", author: "Faithful Team", ver: "32x", size: "12 MB", desc: "原版画风的 32 倍清版本" },
    { name: "Better Leaves", author: "Motschen", ver: "1.0", size: "1.8 MB", desc: "树叶不再是一块块平面" },
    { name: "Fresh Animations", author: "FreshLX", ver: "1.9", size: "18 MB", desc: "给原版生物加自定义动画" },
  ],
  shaders: [
    { name: "Photon Shader", author: "SixthSurge", ver: "1.1", size: "4.2 MB", desc: "体积光与软阴影，性能取中" },
    { name: "Solas Shader", author: "septonious", ver: "2.4", size: "3.6 MB", desc: "偏写实的天空与水面" },
    { name: "Complementary Reimagined", author: "EminGT", ver: "r5.3", size: "12.4 MB", desc: "兼顾画面与性能，预设多" },
  ],
  datapacks: [
    { name: "Terralith", author: "Starmute", ver: "2.4.11", size: "6.2 MB", desc: "重做地形生成，不动模组" },
    { name: "Incendium", author: "Starmute", ver: "5.1.5", size: "4.8 MB", desc: "把下界改造成一整套冒险结构" },
    { name: "Vanilla Tweaks 实用合集", author: "Vanilla Tweaks", ver: "1.20", size: "0.4 MB", desc: "坐标显示、更好配方书等一堆小改动" },
  ],
}

export const mods = [
  // added：加入这个实例的时间戳（mock 用相对毫秒），排序「加入时间」按它比
  { name: "Sodium", ver: "0.5.8", file: "sodium-forge-0.5.8.jar", updatable: true, needs: "", added: 1 },
  { name: "JEI", ver: "15.2.0.27", file: "jei-1.20.1-forge-15.2.0.27.jar", updatable: true, needs: "", added: 2 },
  { name: "Create", ver: "0.5.1f", file: "create-1.20.1-0.5.1.f.jar", updatable: true, needs: "需要前置 Flywheel 0.6.10", added: 3 },
  { name: "Flywheel", ver: "0.6.8", file: "flywheel-forge-1.20.1-0.6.8.jar", updatable: true, needs: "", added: 4 },
  { name: "AppleSkin", ver: "2.5.1", file: "appleskin-forge-mc1.20.1-2.5.1.jar", updatable: false, needs: "", added: 5 },
]

export const upstreamVersions: {
  id: string
  version: string
  released: string
  size: string
  mc: string
  loader: string
  current?: boolean
  latest?: boolean
}[] = [
  { id: "v61", version: "v61", released: "2026-11-18", size: "6.9 GB", mc: "1.20.1", loader: "Forge 47.4.20", latest: true },
  { id: "v60", version: "v60", released: "2026-10-29", size: "6.8 GB", mc: "1.20.1", loader: "Forge 47.4.20", current: true },
  { id: "v59", version: "v59", released: "2026-09-30", size: "6.7 GB", mc: "1.20.1", loader: "Forge 47.4.20" },
  { id: "v58", version: "v58", released: "2026-08-31", size: "6.6 GB", mc: "1.20.1", loader: "Forge 47.4.20" },
]

export const saves = [
  // seen：上次游玩的先后（数字越大越近），排序「最近游玩」按它比
  { name: "BMC4 主世界", size: "412 MB", last: "今天 09:12", note: "已通关末地 · 3 个玩家", seen: 3 },
  { name: "创造测试", size: "38 MB", last: "昨天 21:40", note: "空世界，用来试模组", seen: 2 },
  { name: "服务器镜像", size: "96 MB", last: "11-17 20:15", note: "从服务器下载的存档", seen: 1 },
]

export const resourcepacks = [
  { name: "Stay True", ver: "1.20.1", size: "24 MB", active: true },
  { name: "Fresh Animations", ver: "1.9", size: "18 MB", active: true },
  { name: "低火焰", ver: "1.0", size: "0.2 MB", active: false },
]

export const shaders = [
  { name: "Complementary Reimagined", ver: "r5.3", size: "12.4 MB", active: true },
  { name: "BSL Shaders", ver: "8.2.04", size: "9.8 MB", active: false },
]

export const datapacks = [
  { name: "Terralith", ver: "2.4.11", size: "6.2 MB", active: true },
  { name: "Incendium", ver: "5.1.5", size: "4.8 MB", active: false },
]

export const shots = [
  "2026-11-19_09.12.33.png",
  "2026-11-19_08.55.02.png",
  "2026-11-18_22.41.07.png",
  "2026-11-17_20.03.51.png",
  "2026-11-16_21.18.44.png",
  "2026-11-15_19.32.10.png",
  "2026-11-14_23.07.26.png",
  "2026-11-12_18.45.09.png",
]

/** 备份历史。scope 区分整包备份与单个存档备份 —— 两者存在同一张列表里，靠 Tag 分辨。 */
export const backups: {
  time: string
  kind: string
  scope: "pack" | "save"
  size: string
  note: string
}[] = [
  { time: "今天 09:12", kind: "更新前自动", scope: "pack", size: "320 MB", note: "v60 → v61 之前" },
  { time: "今天 08:40", kind: "手动", scope: "save", size: "412 MB", note: "BMC4 主世界" },
  { time: "昨天 21:03", kind: "手动", scope: "pack", size: "316 MB", note: "装完 Create 之后" },
  { time: "11-16 18:40", kind: "更新前自动", scope: "pack", size: "298 MB", note: "v59 → v60 之前" },
]
