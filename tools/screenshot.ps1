<#
  NextStation Launcher · 截图预算工具

  用途：
    1) -Path <file>  把一张截图裁短边、压成 JPEG，并打印压缩后字节与 base64 估算。
    2) -Dir  <dir>   统计目录里图片的张数 / 总字节 / base64 估算，按 AGENTS.md §0 的三档判定。

  规则（AGENTS.md §0）：
    单线程 ≤ 4 张、累计 ≤ 1.5 MB、单张 ≤ 400 KB。判定为 RED 时必须停手换线程。

  退出码：
    0 = 绿；1 = 黄；2 = 红；3 = 参数/文件错误
#>
[CmdletBinding(DefaultParameterSetName = 'File')]
param(
    [Parameter(Mandatory = $true, ParameterSetName = 'File', Position = 0)]
    [string]$Path,

    [Parameter(Mandatory = $true, ParameterSetName = 'Dir', Position = 0)]
    [string]$Dir,

    [int]$MaxWidth = 1280,
    [int]$Quality = 75,
    [long]$MaxBytes = 409600
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function Get-Base64Bytes([long]$Raw) {
    return [long][math]::Ceiling($Raw * 4.0 / 3.0)
}

function Format-Bytes([long]$Bytes) {
    if ($Bytes -ge 1MB) { return ('{0:N2} MB' -f ($Bytes / 1MB)) }
    if ($Bytes -ge 1KB) { return ('{0:N0} KB' -f ($Bytes / 1KB)) }
    return "$Bytes B"
}

function Get-BudgetState([int]$Count, [long]$Bytes) {
    if ($Count -gt 4 -or $Bytes -gt 1572864) { return @{ Name = 'RED'; Label = 'STOP: open a new thread'; Exit = 2 } }
    if ($Count -ge 3 -or $Bytes -gt 819200)   { return @{ Name = 'YELLOW'; Label = 'text-only from here'; Exit = 1 } }
    return @{ Name = 'GREEN'; Label = 'ok'; Exit = 0 }
}

if ($PSCmdlet.ParameterSetName -eq 'File') {
    $src = (Resolve-Path -LiteralPath $Path).Path
    if (-not (Test-Path -LiteralPath $src -PathType Leaf)) {
        Write-Output "error  : not a file: $src"
        exit 3
    }

    $original = (Get-Item -LiteralPath $src).Length
    $bytes = [IO.File]::ReadAllBytes($src)
    $stream = New-Object System.IO.MemoryStream -ArgumentList (,$bytes)
    $image = [System.Drawing.Image]::FromStream($stream)

    $oldW = $image.Width
    $oldH = $image.Height
    $scale = [math]::Min(1.0, [double]$MaxWidth / [double]$oldW)
    $newW = [int][math]::Max(1, [math]::Round($oldW * $scale))
    $newH = [int][math]::Max(1, [math]::Round($oldH * $scale))

    $ext = [IO.Path]::GetExtension($src).ToLowerInvariant()
    $isJpeg = ($ext -eq '.jpg' -or $ext -eq '.jpeg')

    if ($isJpeg -and $scale -ge 1.0 -and $original -le $MaxBytes) {
        $image.Dispose()
        $stream.Dispose()
        Write-Output "out    : (unchanged) $src"
        Write-Output "size   : $(Format-Bytes $original)  (base64 ~$(Format-Bytes (Get-Base64Bytes $original)))"
        Write-Output "canvas : ${oldW}x${oldH}"
        Write-Output "status : OK (<= $(Format-Bytes $MaxBytes))"
        exit 0
    }

    $bitmap = New-Object System.Drawing.Bitmap -ArgumentList $newW, $newH
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $graphics.Clear([System.Drawing.Color]::White)
    $graphics.DrawImage($image, 0, 0, $newW, $newH)
    $graphics.Dispose()

    $outPath = [IO.Path]::Combine(
        [IO.Path]::GetDirectoryName($src),
        ([IO.Path]::GetFileNameWithoutExtension($src) + '.min.jpg')
    )

    $codec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() |
        Where-Object { $_.MimeType -eq 'image/jpeg' } |
        Select-Object -First 1
    if ($null -eq $codec) {
        $image.Dispose(); $stream.Dispose(); $bitmap.Dispose()
        Write-Output "error  : no JPEG encoder available"
        exit 3
    }

    $encoderParams = New-Object System.Drawing.Imaging.EncoderParameters -ArgumentList 1
    $encoderParams.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter -ArgumentList (
        [System.Drawing.Imaging.Encoder]::Quality, [long]$Quality
    )
    $bitmap.Save($outPath, $codec, $encoderParams)

    $image.Dispose()
    $stream.Dispose()
    $bitmap.Dispose()

    $compressed = (Get-Item -LiteralPath $outPath).Length
    $base64 = Get-Base64Bytes $compressed
    $verdict = if ($compressed -le $MaxBytes) { 'OK (<= ' + (Format-Bytes $MaxBytes) + ')' } else { 'TOO BIG: lower -Quality or -MaxWidth' }

    Write-Output "out    : $outPath"
    Write-Output "size   : $(Format-Bytes $original) -> $(Format-Bytes $compressed)  (base64 ~$(Format-Bytes $base64))"
    Write-Output "canvas : ${oldW}x${oldH} -> ${newW}x${newH}"
    Write-Output "status : $verdict"
    if ($compressed -gt $MaxBytes) { exit 2 }
    exit 0
}

$root = (Resolve-Path -LiteralPath $Dir).Path
$items = @(Get-ChildItem -LiteralPath $root -File -ErrorAction Stop |
    Where-Object { $_.Extension -in '.png', '.jpg', '.jpeg', '.webp' })

$total = [long]0
foreach ($item in $items) { $total += $item.Length }

$table = $items |
    Sort-Object Length -Descending |
    ForEach-Object {
        [pscustomobject]@{
            File = $_.Name
            Size = Format-Bytes $_.Length
            KB   = [math]::Round($_.Length / 1KB, 1)
            Over = ($_.Length -gt $MaxBytes)
        }
    }

if ($table.Count -gt 0) { $table | Format-Table -AutoSize | Out-String -Width 120 | Write-Output }

$state = Get-BudgetState -Count $items.Count -Bytes $total
Write-Output "count  : $($items.Count)"
Write-Output "total  : $(Format-Bytes $total)  (base64 ~$(Format-Bytes (Get-Base64Bytes $total)))"
Write-Output "verdict: $($state.Name) - $($state.Label)"
if ($state.Name -eq 'RED') {
    Write-Output "action : write JOURNAL.md, then start a new thread; do not attach more images"
}
exit $state.Exit
