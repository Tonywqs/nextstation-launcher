# launcher · 界面壳（纯前端，全部 mock）

这是启动器的**界面原型**。没有任何后端：实例、账号、更新信息全部写死在 `src/data/` 里，Tauri 命令一个都不存在。

## 跑起来

```bash
cd launcher
npm install        # 首次
npm run dev        # 端口 5186（vite.config.ts 里写死 + strictPort）
npm run build      # tsc -b && vite build，改完必须过
```

预览地址：

- 列表页 `http://127.0.0.1:5186/`
- 详情页 `http://127.0.0.1:5186/?instance=bmc4`
- 加 `&noupd=1` 隐藏右下角更新浮窗

端口被占：`netstat -ano | grep ":5186" | grep LISTENING` 取行末 PID → `taskkill /F /T /PID <pid>`。

## 代码分布

| 路径 | 是什么 |
|---|---|
| `src/data/instances.ts` | 三个 mock 实例（bmc4 / fabulously / atm9） |
| `src/data/account.ts` | 三个 mock 账号（正常 / 失效 / 离线） |
| `src/data/update.ts` | 程序更新：当前版本、可用版本、三档检查策略 |
| `src/data/skin.ts` | 皮肤贴图 → 3D 玩家模型的 UV 拼装 |
| `src/ui/` | 组件库；令牌在 `src/index.css` 的 `@theme` 与 `src/ui/tokens.ts`，统一从 `src/ui/index.ts` 导出 |
| `src/pages/` | 五个一级页；`InstanceDetail.tsx` 里塞着详情六个页签的全部内容 |
| `src/components/DiffTable.tsx` | 三向差异表原型，**当前无引用**，等更新引擎接入（文件头有说明） |

## 改完必须做的三件事

1. `npm run build` 要过。注意：`tsc --noEmit` 干净**不代表** vite 能编译，曾出现过 tsc 通过但 vite PARSE_ERROR。
2. 界面有变化就重新截图到 `../release/ui/`，命名沿用现有编号；覆盖前先 `rm -f`。
3. HMR 在这个项目里经常不推送，改完刷新页面再确认。

## 不在这个文件夹里的事

更新引擎、下载器、真实登录、Tauri 集成都还没开始。规划见 `../docs/`，当前状态与下一步见 `../docs/00-交接.md`，决策记录见 `../docs/13-决策记录-2026-11-19.md`。
