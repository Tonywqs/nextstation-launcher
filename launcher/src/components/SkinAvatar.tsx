/**
 * 皮肤头像：Minecraft 官方的 8×8 头像区域 —— 底层画「头」，上面只叠帽子的四条边框。
 *
 * 为什么帽子要拆成四条边而不是整块 8×8 叠上去：帽子贴图里 (3,5)(4,5) 这两个像素是
 * 不透明的，位置正好压在「嘴」上。整块叠会把嘴糊掉，脸就成了一块没有嘴的黑板。
 * 只取四条 1 格宽的边框，既能保住帽子那圈外框（这就是「第二层」看得见的部分），
 * 又不会盖住脸上的任何像素。
 *
 * 为什么不做 3D 立方体：做过一版真的 9×9×9 外壳套 8×8×8 内核的 CSS 3D 立方体。
 * 正交投影下只要给一点仰角露出底面，那颗「帽子底面」就会被看成脖子；仰角归零，
 * 立体感全部消失。原版物品栏里的头像本来就是两层平面叠出来的，这里跟官方一致。
 *
 * UV 用 Minecraft 1.8+ 的 64×64 布局：头正面起点 (8, 8)，帽子正面起点 (40, 8)，
 * 各取 8×8 格（帽子的下边框在 (40, 15)，右边框在 (47, 8)）。
 */

export function SkinAvatar({
  skinUrl,
  size = 135,
  className,
}: {
  skinUrl: string
  /** 头像边长（正方形）。传 8 的倍数能让每个皮肤像素都落在整数像素上，避免发糊。 */
  size?: number
  className?: string
}) {
  const u = size / 8
  const sheet = u * 64

  // 从皮肤贴图上切一块出来：posU/posV 是这块在贴图里的格子坐标，w/h 是格数。
  const strip = (posU: number, posV: number, w: number, h: number, left: number, top: number) => (
    <div
      style={{
        position: "absolute",
        left: left + "px",
        top: top + "px",
        width: w * u,
        height: h * u,
        backgroundImage: 'url("' + skinUrl + '")',
        backgroundSize: sheet + "px " + sheet + "px",
        backgroundPosition: -posU * u + "px " + -posV * u + "px",
        backgroundRepeat: "no-repeat",
        imageRendering: "pixelated",
      }}
    />
  )

  return (
    <div
      className={"relative shrink-0 " + (className ?? "")}
      style={{ width: size, height: size }}
    >
      {/* 头：整块 8×8，脸、眼睛、嘴都在这一层 */}
      {strip(8, 8, 8, 8, 0, 0)}
      {/* 帽子：只取四条 1 格宽的边框，压在最外圈 */}
      {strip(40, 8, 8, 1, 0, 0)}
      {strip(40, 15, 8, 1, 0, 7 * u)}
      {strip(40, 9, 1, 6, 0, u)}
      {strip(47, 9, 1, 6, 7 * u, u)}
    </div>
  )
}