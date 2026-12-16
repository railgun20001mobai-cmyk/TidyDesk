param(
    [switch]$SkipBuild,
    [string]$Cargo = "",
    [string]$MakeNsis = ""
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $root) { $root = (Get-Location).Path }

# 版本唯一来源：Cargo.toml [package] version
$cargoToml = Join-Path $root 'Cargo.toml'
$version = $null
$inPackage = $false
foreach ($line in Get-Content $cargoToml) {
    if ($line -match '^\s*\[(.+)\]\s*$') {
        $inPackage = ($Matches[1] -eq 'package')
        continue
    }
    if ($inPackage -and $line -match '^\s*version\s*=\s*"([^"]+)"') {
        $version = $Matches[1]
        break
    }
}
if (-not $version) { throw '无法从 Cargo.toml 读取 version' }

if (-not $Cargo) {
    if (Test-Path 'F:\Develop\rust\cargo\bin\cargo.exe') {
        $Cargo = 'F:\Develop\rust\cargo\bin\cargo.exe'
    } else {
        $Cargo = 'cargo'
    }
}

if (-not $MakeNsis) {
    if ($env:TIDYDESK_MAKENSIS) { $MakeNsis = $env:TIDYDESK_MAKENSIS }
    elseif ($env:LOCALAPPDATA -and (Test-Path (Join-Path $env:LOCALAPPDATA 'tauri\NSIS\makensis.exe'))) {
        $MakeNsis = Join-Path $env:LOCALAPPDATA 'tauri\NSIS\makensis.exe'
    } else {
        $cmd = Get-Command makensis -ErrorAction SilentlyContinue
        if ($cmd) { $MakeNsis = $cmd.Source }
    }
}
if (-not $MakeNsis -or -not (Test-Path $MakeNsis)) {
    throw '未找到 makensis.exe，请安装 NSIS 3 或设置环境变量 TIDYDESK_MAKENSIS'
}

$env:CARGO_HOME = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { 'F:\Develop\rust\cargo' }
$env:RUSTUP_HOME = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { 'F:\Develop\rust\rustup' }

Push-Location $root
try {
    if (-not $SkipBuild) {
        & $Cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release 失败 ($LASTEXITCODE)" }
    }

    $exe = Join-Path $root 'target\release\tidydesk.exe'
    $icon = Join-Path $root 'assets\icon.ico'
    if (-not (Test-Path $exe)) { throw "未找到 $exe，请先构建 release" }
    if (-not (Test-Path $icon)) { throw "未找到 $icon" }

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $setup = Join-Path $dist "TidyDesk_${version}_x64-setup.exe"
    $uninstaller = Join-Path $dist "TidyDesk_${version}_x64-uninstaller.exe"

    & $MakeNsis /V2 "/DVERSION=$version" "/DAPP_EXE=$exe" "/DICON_FILE=$icon" "/DOUT_FILE=$setup" (Join-Path $root 'installer\TidyDesk.nsi')
    if ($LASTEXITCODE -ne 0) { throw "生成安装/更新包失败 ($LASTEXITCODE)" }

    & $MakeNsis /V2 "/DVERSION=$version" "/DICON_FILE=$icon" "/DOUT_FILE=$uninstaller" (Join-Path $root 'installer\TidyDeskUninstaller.nsi')
    if ($LASTEXITCODE -ne 0) { throw "生成独立卸载器失败 ($LASTEXITCODE)" }

    $hashLines = @()
    foreach ($f in @($setup, $uninstaller)) {
        $h = (Get-FileHash -Algorithm SHA256 -Path $f).Hash.ToLower()
        $hashLines += "$h  $(Split-Path -Leaf $f)"
        Write-Output ("{0}  ({1:N2} MB)  SHA256={2}" -f $f, ((Get-Item $f).Length / 1MB), $h)
    }
    $hashLines | Set-Content -Encoding ASCII (Join-Path $dist 'SHA256SUMS.txt')
} finally {
    Pop-Location
}
