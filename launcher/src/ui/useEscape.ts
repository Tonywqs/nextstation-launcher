import { useEffect, useRef } from "react"

/**
 * 全站唯一的键盘快捷键：Esc = 返回上一级。
 *
 * 各层只登记自己的处理函数，由这里按优先级从高到低分发，先吃到事件的那一层停止向下传递：
 *   100 对话框（关了就是「取消这个动作」）
 *    90 下拉面板 / 动作菜单（收起浮层）
 *    10 页面级返回（详情页 → 列表页）
 * 没有登记任何处理器时 Esc 什么也不做（一级页签没有上一级）。
 */
type Entry = { id: number; priority: number; run: () => boolean }

const entries: Entry[] = []
let seq = 0
let installed = false

function install() {
  if (installed) return
  installed = true
  window.addEventListener("keydown", (e: KeyboardEvent) => {
    if (e.key !== "Escape" || e.metaKey || e.ctrlKey || e.altKey) return
    // 不管这一层退不退得动，先把焦点撤掉。
    // 原因是浏览器的规则：任意键盘事件都会把「刚被鼠标点过的元素」重新判成 focus-visible，
    // 于是按一下 Esc，刚才点过的一级页签 / 二级页签 / 实例胶囊就挂上一圈铜色描边，
    // 看起来像「它当前被选中」，而 Esc 明明最常用的场景就是「什么都不做，我只想退出」。
    // 没有上一层可退时更没有理由留着焦点，所以这里无条件执行。
    const focused = document.activeElement
    if (focused instanceof HTMLElement && focused !== document.body) focused.blur()
    const queue = entries.slice().sort((a, b) => b.priority - a.priority || b.id - a.id)
    for (const entry of queue) {
      if (entry.run()) {
        e.preventDefault()
        e.stopPropagation()
        return
      }
    }
  })
}

/** 登记一个 Esc 处理器：返回 true 表示这一层已经处理掉（下层不再触发）。 */
export function useEscape(run: () => boolean, opts?: { priority?: number; enabled?: boolean }) {
  const priority = opts?.priority ?? 10
  const enabled = opts?.enabled ?? true
  const ref = useRef(run)
  ref.current = run
  useEffect(() => {
    if (!enabled) return
    install()
    const entry: Entry = { id: seq++, priority, run: () => ref.current() }
    entries.push(entry)
    return () => {
      const i = entries.indexOf(entry)
      if (i >= 0) entries.splice(i, 1)
    }
  }, [enabled, priority])
}