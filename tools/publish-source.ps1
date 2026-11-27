# 把本地 main 的源码快照发布到公开仓库。
# 只发布源码相关路径；不包含 Release、docs、design、archive、个人皮肤。
#
# 用法：
#   pwsh -File tools\publish-source.ps1 -Message "Release 0.1.104"

param(
    [Parameter(Mandatory = $true)][string]$Message,
    [string]$Remote = "https://github.com/Tonywqs/nextstation-launcher"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$paths = @(
    "launcher",
    "crates",
    "tools",
    "assets",
    ".gitignore",
    "README.md",
    "LICENSE",
    "THIRD-PARTY-NOTICES.md"
)

$dirty = git -C $root status --porcelain -- $paths
if ($dirty) {
    throw "源码目录有未提交改动，先提交再发布：`n$($dirty -join "`n")"
}

$tmp = Join-Path $env:TEMP ("ns-public-" + (Get-Date -Format 'yyyyMMddHHmmss'))
$zip = $null
try {
    git clone $Remote $tmp

    $zip = Join-Path $env:TEMP ("ns-src-" + [guid]::NewGuid().ToString('N') + ".zip")
    git -C $root archive --format=zip -o $zip main @paths
    Expand-Archive -LiteralPath $zip -DestinationPath $tmp -Force

    # 个人皮肤资产不进公开仓库
    Remove-Item -LiteralPath (Join-Path $tmp "launcher/public/skins/tonywqs.png") -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath (Join-Path $tmp "launcher/public/skins/tonywqs-cape.png") -Force -ErrorAction SilentlyContinue

    git -C $tmp add -A
    git -C $tmp commit -m $Message
    git -C $tmp push
    git -C $tmp log --oneline -1
} finally {
    if ($zip -and (Test-Path -LiteralPath $zip)) {
        Remove-Item -LiteralPath $zip -Force
    }
    if ($tmp -like (Join-Path $env:TEMP "ns-public-*") -and (Test-Path -LiteralPath $tmp)) {
        Remove-Item -LiteralPath $tmp -Recurse -Force
    }
}
