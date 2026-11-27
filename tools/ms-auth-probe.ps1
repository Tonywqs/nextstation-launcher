# Microsoft 登录链路自检（设备码 → XBL → XSTS → Minecraft）
#
# 用法：
#   pwsh -File tools\ms-auth-probe.ps1 -ClientId "<你的 Application (client) ID>"
# 或先设环境变量：
#   $env:NEXTSTATION_MS_CLIENT_ID = "<id>"; pwsh -File tools\ms-auth-probe.ps1
#
# 只打印每一步的状态码与错误体，不打印任何 token。

param(
    [string]$ClientId = $env:NEXTSTATION_MS_CLIENT_ID
)

$ErrorActionPreference = "Stop"
$scope = "XboxLive.signin offline_access"

if ([string]::IsNullOrWhiteSpace($ClientId)) {
    Write-Host "缺少 Client ID：传 -ClientId 或设置 NEXTSTATION_MS_CLIENT_ID" -ForegroundColor Red
    exit 2
}

function Show-ErrorBody($err) {
    if ($err.ErrorDetails -and $err.ErrorDetails.Message) {
        return $err.ErrorDetails.Message
    }
    return $err.Exception.Message
}

Write-Host "[1/6] 申请设备码 ..."
try {
    $device = Invoke-RestMethod -Method Post `
        -Uri "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode" `
        -Body @{ client_id = $ClientId; scope = $scope }
} catch {
    Write-Host "  失败：$(Show-ErrorBody $_)" -ForegroundColor Red
    Write-Host "  常见原因：账户类型不是 consumers / Client ID 不对" -ForegroundColor Yellow
    exit 1
}

Write-Host "  200 · 打开 $($device.verification_uri) 输入代码 $($device.user_code)" -ForegroundColor Cyan
Write-Host "  有效期 $($device.expires_in) 秒，轮询间隔 $($device.interval) 秒"
Start-Process $device.verification_uri | Out-Null

Write-Host "[2/6] 等待用户授权 ..."
$token = $null
$deadline = (Get-Date).AddSeconds($device.expires_in)
while ((Get-Date) -lt $deadline -and -not $token) {
    Start-Sleep -Seconds ([Math]::Max(1, [int]$device.interval))
    try {
        $token = Invoke-RestMethod -Method Post `
            -Uri "https://login.microsoftonline.com/consumers/oauth2/v2.0/token" `
            -Body @{
                grant_type = "urn:ietf:params:oauth:grant-type:device_code"
                client_id = $ClientId
                device_code = $device.device_code
            }
    } catch {
        $body = Show-ErrorBody $_
        if ($body -match "authorization_pending") { continue }
        if ($body -match "slow_down") { Start-Sleep -Seconds 5; continue }
        Write-Host "  失败：$body" -ForegroundColor Red
        exit 1
    }
}
if (-not $token) {
    Write-Host "  超时：用户没有在有效期内完成授权" -ForegroundColor Red
    exit 1
}
Write-Host "  200 · 已取得 Microsoft token（不打印内容）" -ForegroundColor Green

Write-Host "[3/6] Xbox Live 认证 ..."
try {
    $xbl = Invoke-RestMethod -Method Post `
        -Uri "https://user.auth.xboxlive.com/user/authenticate" `
        -ContentType "application/json" `
        -Body (@{
            Properties = @{
                AuthMethod = "RPS"
                SiteName = "user.auth.xboxlive.com"
                RpsTicket = "d=$($token.access_token)"
            }
            RelyingParty = "http://auth.xboxlive.com"
            TokenType = "JWT"
        } | ConvertTo-Json -Depth 6)
} catch {
    Write-Host "  失败：$(Show-ErrorBody $_)" -ForegroundColor Red
    exit 1
}
Write-Host "  200 · XBL token 已取得" -ForegroundColor Green

Write-Host "[4/6] XSTS 授权 ..."
try {
    $xsts = Invoke-RestMethod -Method Post `
        -Uri "https://xsts.auth.xboxlive.com/xsts/authorize" `
        -ContentType "application/json" `
        -Body (@{
            Properties = @{
                SandboxId = "RETAIL"
                UserTokens = @($xbl.Token)
            }
            RelyingParty = "rp://api.minecraftservices.com/"
            TokenType = "JWT"
        } | ConvertTo-Json -Depth 6)
} catch {
    $body = Show-ErrorBody $_
    Write-Host "  失败：$body" -ForegroundColor Red
    Write-Host "  XErr=2148916233 无 Xbox 账号；2148916238 儿童账号；2148916235 地区不可用" -ForegroundColor Yellow
    exit 1
}
$uhs = $xsts.DisplayClaims.xui[0].uhs
Write-Host "  200 · XSTS 已取得（uhs=$uhs）" -ForegroundColor Green

Write-Host "[5/6] Minecraft 登录（关键一步）..."
try {
    $mc = Invoke-RestMethod -Method Post `
        -Uri "https://api.minecraftservices.com/authentication/login_with_xbox" `
        -ContentType "application/json" `
        -Body (@{ identityToken = "XBL3.0 x=$uhs;$($xsts.Token)" } | ConvertTo-Json)
} catch {
    $status = $_.Exception.Response.StatusCode.value__
    Write-Host "  失败：HTTP $status" -ForegroundColor Red
    Write-Host "  $(Show-ErrorBody $_)" -ForegroundColor Red
    if ($status -eq 403) {
        Write-Host "  → 应用未获 Minecraft API 权限：去 https://aka.ms/mce-reviewappid 提交" -ForegroundColor Yellow
    }
    exit 1
}
Write-Host "  200 · Minecraft access token 已取得" -ForegroundColor Green

Write-Host "[6/6] 读取游戏档案 ..."
try {
    $profile = Invoke-RestMethod -Uri "https://api.minecraftservices.com/minecraft/profile" `
        -Headers @{ Authorization = "Bearer $($mc.access_token)" }
    Write-Host "  200 · $($profile.name) · $($profile.id)" -ForegroundColor Green
    Write-Host "`n全部通过：Client ID 可用于登录。" -ForegroundColor Green
} catch {
    $status = $_.Exception.Response.StatusCode.value__
    Write-Host "  失败：HTTP $status（应用已授权，但账号没有游戏档案或未购买）" -ForegroundColor Yellow
    Write-Host "  $(Show-ErrorBody $_)"
    exit 1
}
