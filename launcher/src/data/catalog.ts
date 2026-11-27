/**
 * 目录页的占位数据。
 *
 * 这些整合包条目是接 CurseForge / Modrinth 接口之前的样例，
 * 名字与简介来自真实项目，但下载量、体积等字段是编的。
 * 接上接口后整个 `packs` 换成接口结果，这里的中文随数据一起走，不进语言文件。
 */

const hoursAgo = (h: number) => new Date(Date.now() - h * 3600_000).toISOString()

export type Pack = {
  id: string
  name: string
  author: string
  desc: string
  mc: string
  loader: string
  files: string
  size: string
  downloads: string
  /** 最新版本的发布时间（ISO）。列表第二行的小胶囊把它显示成「多久以前」。 */
  updatedAt: string
  source: "curseforge" | "modrinth"
  color: string
  /** 项目在来源网站上的创建日期（YYYY-MM-DD）。概览页显示。 */
  created: string
  /** 项目在来源网站上的 ID。概览页显示，也用来给文件造稳定 ID。 */
  projectId: number
  /** 这个项目发布过版本的 Minecraft 版本，从新到旧；「文件」页按它分组。 */
  mcList: string[]
}

export const packs: Pack[] = [
  {
    id: "bmc4",
    name: "Better MC [FORGE] BMC4",
    author: "Lupin",
    desc: "以冒险与探索为核心的整合包，412 个模组",
    mc: "1.20.1",
    loader: "Forge 47.4.20",
    files: "412",
    size: "6.9 GB",
    downloads: "6.1M",
    created: "2021-11-02",
    projectId: 876781,
    mcList: [
      "1.20.1", "1.20.4", "1.20.2", "1.19.4", "1.19.2",
      "1.18.2", "1.17.1", "1.16.5", "1.12.2", "1.7.10",
    ],
    updatedAt: hoursAgo(5),
    source: "curseforge",
    color: "#2f8f4e",
  },
  {
    id: "atm9",
    name: "All the Mods 9",
    author: "ATMTeam",
    desc: "420 个模组的技术整合，任务书与多方块结构齐全",
    mc: "1.20.1",
    loader: "NeoForge 47.1.106",
    files: "421",
    size: "7.4 GB",
    downloads: "12.8M",
    created: "2023-05-18",
    projectId: 715572,
    mcList: ["1.20.1", "1.19.2"],
    updatedAt: hoursAgo(72),
    source: "curseforge",
    color: "#3b6ea5",
  },
  {
    id: "dawn",
    name: "DawnCraft",
    author: "bunsan",
    desc: "硬核生存 + RPG 成长，节奏偏慢，适合长线玩",
    mc: "1.18.2",
    loader: "Forge 40.2.17",
    files: "358",
    size: "5.2 GB",
    downloads: "3.4M",
    created: "2022-03-11",
    projectId: 526028,
    mcList: ["1.18.2", "1.16.5"],
    updatedAt: hoursAgo(10320),
    source: "curseforge",
    color: "#7a5c3e",
  },
  {
    id: "ftb-skies",
    name: "FTB Skies",
    author: "FTB",
    desc: "空岛起家，靠任务线一路把科技树爬出来",
    mc: "1.19.2",
    loader: "Forge 43.2.14",
    files: "286",
    size: "3.1 GB",
    downloads: "1.9M",
    created: "2022-08-25",
    projectId: 446108,
    mcList: ["1.19.2", "1.18.2"],
    updatedAt: hoursAgo(624),
    source: "curseforge",
    color: "#4c7fa8",
  },
  {
    id: "fabulously",
    name: "Fabulously Optimized",
    author: "robotkoer",
    desc: "只做性能与体验优化，几乎不改原版玩法",
    mc: "1.20.1",
    loader: "Fabric 0.15.11",
    files: "78",
    size: "412 MB",
    downloads: "8.7M",
    created: "2020-09-01",
    projectId: 5001,
    mcList: ["1.20.1", "1.20.4", "1.19.4", "1.18.2"],
    updatedAt: hoursAgo(60),
    source: "modrinth",
    color: "#2b7a78",
  },
  {
    id: "adrenas",
    name: "Adrenaline",
    author: "AdrenalineTeam",
    desc: "轻量优化包，低配机器也能稳定 60 帧",
    mc: "1.20.1",
    loader: "Fabric 0.15.11",
    files: "54",
    size: "268 MB",
    downloads: "2.2M",
    created: "2023-11-20",
    projectId: 5002,
    mcList: ["1.20.1", "1.20.4"],
    updatedAt: hoursAgo(3600),
    source: "modrinth",
    color: "#3f7a4f",
  },
]
