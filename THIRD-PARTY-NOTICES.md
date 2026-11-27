# 第三方代码与许可

本文件记录本项目阅读、借鉴或改写的第三方实现。没有登记的内容，视为未使用。

## 记录规则

- **读了就记，不等发布**：每次阅读别人的实现，当天在本文件追加一条，写清楚读了哪个文件、拿到了什么结论、我们落地成了什么。
- **只记结论，不抄表达**：记录的是"思路 / 协议 / 参数取值"，不是代码。凡是直接复用代码片段，必须连同许可证头与版权声明一起保留，并在该条目下单独标注。
- **发布前统一定稿**：正式版发布时，把本文件中标记为「记录区」的条目整理成对外展示的致谢页；在此之前只在仓库内部累计，不对外承诺。

---

## 记录区（未定稿 · 发布前统一整理）

### PCL2 / Plain Craft Launcher（Meloong-Git/PCL）

- 仓库：https://github.com/Meloong-Git/PCL
- 许可：`LICENCE` = 《PCL 分发有限许可》+《PCL 存储库合理使用指南》（作者自述"不是法律文件或协议"）
- 首次登记：2026-11-24
- 阅读内容：
  - `Plain Craft Launcher 2/Modules/Net/ModNet.vb`（下载线程模型：线程数 = 设置值 + 1、最小分段 256 KB、从剩余量最大的段切 40% 动态再分、每段独立超时、失败换源）
  - `TaskManager` 相关（任务页布局：左栏总进度/速度/剩余文件/线程数，右栏每任务卡片展开子任务）
- 得到的结论（用于指导我们自己的实现）：
  1. 单文件分段 Range + 多线程，比"多文件并发、单文件单流"更快，尤其是小文件多、单文件大的整合包。
  2. 段失败必须能换源重试，不能整包失败。
  3. 任务页要能展开到"当前在传哪个文件、这个文件传了多少"。
- 我们的落地（独立实现，不是移植）：
  - `launcher/src-tauri/src/download.rs`：8 段/文件、1 MB 最小段、16 个全局连接信号量、文件级 + 段级两层并发；**未实现**其 40% 动态切分。
  - `launcher/src/pages/TasksPage.tsx`：步骤树 + 双折线，布局与其不同。
- 补充阅读（2026-11-25，PCL-Living-Fork，MPL-2.0，仓库 `DDZmumo/PCL-Living-Fork`）：
  - `PCLCS/Network/LegacyNetManager.cs`（按 `LocalPath` 去重的全局文件表、两条 starter 线程、速度低水位）
  - `PCLCS/Network/LegacyNetworkRuntime.cs`（线程上限 = 设置值 + 1）
  - `PCLCS/Minecraft/MinecraftDownloadClient.cs`（组合任务 `Combo` + `ProgressWeight`、库与资源并行）
  - `PCLCS/Loaders/LegacyLoaderTaskEngine.cs`（每个 Loader 一条线程的状态机）
  - 借鉴的**只是思路**：全局连接预算、按路径去重、低速才追加分段、步骤权重；
    Rust 侧将独立实现为 `DownloadPool` / `FileRegistry`，不复制类结构、字段名与注释。
- 补充阅读（2026-11-27，登录/账号）：
  - `PCLCS/Launch/LegacyLaunchOAuth.cs`（设备码、Live refresh、XBL/XSTS、entitlement/profile、错误码对应动作）
  - `PCLCS/Application/AccountApplicationService.cs`（Microsoft / Offline / Auth / Nide 四类 Provider）
  - `PCLCS/Settings/LegacySettingsAccounts.cs`（设备派生密钥加密账号字段；令牌与密文不入日志）
  - `PCLCS/Application/LocalYggdrasilServer.cs`（离线皮肤：回环 HTTP + 签名 profile）
  - `presentation/Accounts/LegacyLoginPages.cs`（离线名字校验、Auth/Nide 端点）
  - 借鉴思路：会话字段、刷新提前量、错误分类、离线 UUID 与名字规则；实现为自研 Rust `accounts` 模块。
- 使用状态：**未复制任何代码**。PCL2 是 VB.NET，本项目是 Rust + TypeScript，无逐行翻译。
- 边界：不使用其名称、图标、内置资源、界面文案；不发布任何 PCL 修改版。

### HMCL（huanghongxun/HMCL）

- 仓库：https://github.com/huanghongxun/HMCL
- 许可：GPL-3.0（**强传染**：抄一行就得整仓 GPL）
- 首次登记：2026-11-24
- 阅读内容：`FetchTask` 系列（候选 URL 顺序重试、Range 续传、`Content-Range` 校验、连接/读取超时）；
  账号/登录：`auth/OAuth.java`、`auth/microsoft/MicrosoftAccount.java`、`MicrosoftService.java`、
  `auth/authlibinjector/AuthlibInjectorAccount.java`、`auth/AuthInfo.java`。
- 得到的结论：候选地址按顺序重试 + 校验 `Content-Range` 起点，比"只看状态码 206"稳；
  会话只需五字段（name/uuid/token/userType/properties），第三方账号自己提供 `-javaagent` 启动参数。
- 我们的落地：`download.rs` 的 `download_segment()` 已按此校验 `Content-Range`。
- 使用状态：**未复制任何代码**，仅采用公开的 HTTP 语义。

### Prism Launcher（PrismLauncher/PrismLauncher）

- 许可：GPL-3.0（**强传染**，只读不抄）。
- 阅读内容：`launcher/minecraft/auth/AccountData.h`、`MinecraftAccount.cpp`、`AccountList.cpp`。
- 得到的结论：令牌记 `issueInstant/notAfter/refresh_token` + 账号状态机；距过期 12 小时内刷新；
  **游戏运行中绝不刷新**；官方只支持微软与离线，不做第三方。
- 使用状态：**未复制任何代码**，只借鉴刷新时机与状态分层。

### 计划接入的联机组件（尚未引入代码）

- **EasyTier**（LGPL-3.0）：计划运行时下载官方 CLI，作为独立进程运行；
  不静态链接其库、不修改其源码。若随包分发二进制，按 LGPL-3.0 附许可证与源码获取方式。
- **frp / frpc**（Apache-2.0）：计划用于 SakuraFrp 兼容隧道；保留 NOTICE 与许可证文本。
- **SakuraFrp**：只调用其公开 API，自写 UI；**不复制** `natfrp/launcher-windows`（AGPL-3.0）
  的代码。接入前确认服务条款与品牌使用许可。

---

## 正式展示区（发布前定稿）

## PCL Living Fork（DDZmumo/PCL-Living-Fork）

- 仓库：https://github.com/DDZmumo/PCL-Living-Fork
- 许可证：`LICENSE` = Mozilla Public License 2.0；原作 PCL 另有《PCL 分发有限许可》，见仓库 `LICENCE`。
- 授权：2026-11-23 经 Tony 口头授权，允许阅读其公开源码用于理解与独立实现。
- 阅读文件：
  - `PCLLF.WPF.Core/Glass/GlassCompositionHost.cs`
  - `PCLLF.WPF.Core/Glass/GlassDesktopComposition.cs`

### 得到的结论（用于指导我们自己的实现）

1. 伴生窗口样式：`WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP`。
2. DWM：`DWMWA_USE_HOSTBACKDROPBRUSH(17)` + `DwmExtendFrameIntoClientArea(-1)`
   + `SetWindowCompositionAttribute(ACCENT_ENABLE_HOSTBACKDROP=5)`。
3. Composition：`CreateHostBackdropBrush()` 外面再套一层
   `GaussianBlurEffect(deviation=28, BALANCED, HARD)` 与 `ColorMatrixEffect`
   （用 alpha 斜坡把“采样失败时的纯黑”放掉）。
4. **不要在 `WS_EX_NOREDIRECTIONBITMAP` 的 backdrop 窗口上调用 `SetWindowRgn`**：
   GDI region 会让 DWM 退出 backdrop 采样；圆角改用 Composition 几何裁剪。
5. 每次同步校验 `GetWindow(owner, GW_HWNDNEXT) == companion`，确保 z-order 始终在主窗口正下方。

### 代码使用状态

- 截至 2026-11-23：**未复制任何代码**，仅阅读并据此调整我们自己的实现方向。
- 若后续直接复用其代码片段，该文件将保留 MPL-2.0 头与版权声明，并在此补充具体文件与修改说明。
