# Construit l'installateur Windows FanCtl avec Inno Setup.
# Usage : pwsh -NoProfile -ExecutionPolicy Bypass -File scripts\build-installer.ps1 [-SkipCargo]
param([switch]$SkipCargo)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if (-not $version) { throw "Version introuvable dans Cargo.toml" }
Write-Host "FanCtl $version"

if (-not $SkipCargo) {
    $msys = "C:\msys64\mingw64\bin"
    $rust = "C:\Users\$env:USERNAME\.cargo\bin"
    $toolchain = Get-ChildItem "C:\Users\$env:USERNAME\.rustup\toolchains\*\bin" -Directory -ErrorAction SilentlyContinue | Select-Object -First 1
    $parts = @()
    if ($toolchain) { $parts += $toolchain.FullName }
    if (Test-Path $msys) { $parts += $msys }
    if (Test-Path $rust) { $parts += $rust }
    $env:PATH = (($parts + $env:PATH) -join ";")
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release a echoue" }
}

$exe = Join-Path $root "target\release\fanctl.exe"
$dll = Join-Path $root "target\release\fanbridge.dll"
if (-not (Test-Path $exe) -or -not (Test-Path $dll)) { throw "Binaires release absents : lancez cargo build --release" }
if ((Get-Item $exe).VersionInfo.FileVersion -ne $version) { throw "Version de fanctl.exe incorrecte : recompilez avant de creer le setup." }

$iscc = @(
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "$env:USERPROFILE\AppData\Local\Programs\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 7\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe",
    "$env:USERPROFILE\AppData\Local\Programs\Inno Setup 7\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) {
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { $iscc = $cmd.Source }
}
if (-not $iscc) { throw "Inno Setup (ISCC.exe) introuvable. Installez-le : winget install JRSoftware.InnoSetup" }

& $iscc "/DMyAppVersion=$version" (Join-Path $root "installer\fanctl.iss")
if ($LASTEXITCODE -ne 0) { throw "ISCC a echoue (code $LASTEXITCODE)" }

$setup = Join-Path $root "dist\FanCtl-Setup-$version.exe"
if (-not (Test-Path $setup)) { throw "Installateur introuvable : $setup" }
$hash = (Get-FileHash $setup -Algorithm SHA256).Hash.ToLowerInvariant()
$size = [math]::Round((Get-Item $setup).Length / 1MB, 2)
Write-Host "OK  dist\FanCtl-Setup-$version.exe  ($size Mo)  SHA256 $hash"

# Archive portable avec les memes binaires que l'installateur.
$zip = Join-Path $root "dist\FanCtl-$version-portable.zip"
$portableFiles = @($exe, $dll, (Join-Path $root 'README.md'), (Join-Path $root 'LICENSE'), (Join-Path $root 'THIRD_PARTY_NOTICES.md'))
Compress-Archive -LiteralPath $portableFiles -DestinationPath $zip -Force
$setup, $zip | ForEach-Object {
    $hash = (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $_)"
} | Set-Content (Join-Path $root "dist\SHA256SUMS-$version.txt") -Encoding ascii
Write-Host "OK  $zip"
