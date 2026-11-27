<#
  NextStation Launcher · 出包脚本

  做三件事：
    1) 前端门禁：npm run build
    2) Tauri 真实构建（套 vcvars64 + cargo PATH）
    3) 把产物 EXE 复制到 Release/NextStation Launcher/

  用法：
    pwsh -File tools\build-release.ps1              # 全量
    pwsh -File tools\build-release.ps1 -SkipBuild   # 只复制已有产物

  注意：
    - 交付目录里只放 EXE；data/ 与 .minecraft/ 是运行期生成的，脚本不会删。
    - 构建需要能写 node_modules 与 target，沙箱内通常要提权。
#>
[CmdletBinding()]
param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'

$root      = Split-Path -Parent $PSScriptRoot
$launcher  = Join-Path $root 'launcher'
$relRoot   = Join-Path $launcher 'src-tauri\target\release'
$outDir    = Join-Path $root 'Release\NextStation Launcher'
$vcvars    = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
$cargoBin  = Join-Path $env:USERPROFILE '.cargo\bin'

# 只结束「正跑在交付路径上的那个进程」。按完整路径精确匹配，
# 不按进程名模糊杀，避免误伤别的程序。
function Stop-DeliveryInstance([string]$exePath) {
    $targetName = [IO.Path]::GetFileNameWithoutExtension($exePath)
    $candidates = @()
    try { $candidates = @(Get-Process -ErrorAction SilentlyContinue) } catch { return }
    foreach ($p in $candidates) {
        $path = $null
        try { $path = $p.Path } catch { continue }
        $isTarget = if ($path) { $path -ieq $exePath } else { $p.ProcessName -ieq $targetName }
        if (-not $isTarget) { continue }

        Write-Output "stop   : PID $($p.Id) is running from the delivery path, closing it"
        $null = $p.CloseMainWindow()
        if (-not $p.WaitForExit(4000)) {
            Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
            $null = $p.WaitForExit(4000)
        }
    }
}

if (-not $SkipBuild) {
    if (-not (Test-Path -LiteralPath $launcher)) { throw "launcher/ not found: $launcher" }
    if (-not (Test-Path -LiteralPath $vcvars))  { throw "vcvars64.bat not found: $vcvars" }

    Write-Output '[1/3] frontend build'
    Push-Location -LiteralPath $launcher
    try {
        npm run build
        if ($LASTEXITCODE -ne 0) { throw "npm run build failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }

    Write-Output '[2/3] tauri build'
    $bat = Join-Path $root 'tools\.build-release.bat'
    $lines = @(
        '@echo off',
        "call `"$vcvars`" >nul",
        "set `"PATH=$cargoBin;%PATH%`"",
        "cd /d `"$launcher`"",
        'npx tauri build'
    )
    Set-Content -LiteralPath $bat -Value $lines -Encoding ASCII
    try {
        & cmd.exe /c $bat
        if ($LASTEXITCODE -ne 0) { throw "tauri build failed ($LASTEXITCODE)" }
    } finally {
        Remove-Item -LiteralPath $bat -Force -ErrorAction SilentlyContinue
    }
}

if (-not (Test-Path -LiteralPath $relRoot)) {
    throw "build output not found: $relRoot"
}

$exe = Get-ChildItem -LiteralPath $relRoot -Filter '*.exe' -File |
    Where-Object { $_.Name -notlike 'build-script*' } |
    Sort-Object LastWriteTime -Descending |
    Select-Object -First 1

if ($null -eq $exe) { throw "no .exe in $relRoot" }

New-Item -ItemType Directory -Path $outDir -Force | Out-Null

$runtimeDirs = @('data', '.minecraft') | ForEach-Object { Join-Path $outDir $_ } | Where-Object { Test-Path -LiteralPath $_ }
if ($runtimeDirs.Count -gt 0) {
    Write-Output '[warn] runtime dirs exist next to the EXE (left untouched):'
    $runtimeDirs | ForEach-Object { Write-Output "       $_" }
}

$target = Join-Path $outDir $exe.Name
if (Test-Path -LiteralPath $target) {
    Stop-DeliveryInstance $target
}
Copy-Item -LiteralPath $exe.FullName -Destination $target -Force

$info = (Get-Item -LiteralPath $target).VersionInfo
$hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $target).Hash.ToLower()
$size = [math]::Round((Get-Item -LiteralPath $target).Length / 1MB, 2)

Write-Output '[3/3] deliver'
Write-Output "exe    : $target"
Write-Output "size   : $size MB"
Write-Output "sha256 : $hash"
Write-Output "product: $($info.ProductName) $($info.FileVersion)"

if ($exe.Name -ne 'NextStation Launcher.exe') {
    Write-Output "[warn] exe name is '$($exe.Name)', expected 'NextStation Launcher.exe' (check mainBinaryName)."
}
if ($info.ProductName -notmatch 'NextStation') {
    Write-Output "[warn] ProductName is '$($info.ProductName)', expected NextStation Launcher."
}
