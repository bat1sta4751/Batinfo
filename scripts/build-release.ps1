param(
    [string]$Version = "1.1.0"
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Cargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
if (-not (Test-Path $Cargo)) {
    $Cargo = (Get-Command cargo -ErrorAction Stop).Source
}

Write-Host "==> Running Batinfo unit tests..." -ForegroundColor Cyan
& $Cargo test --manifest-path (Join-Path $Root "Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "Unit tests failed." }

Write-Host "==> Running Batinfo-Setup installer unit tests..." -ForegroundColor Cyan
& $Cargo test --manifest-path (Join-Path $Root "installer\Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "Installer unit tests failed." }

Write-Host "==> Building Batinfo v$Version (release)..." -ForegroundColor Cyan
& $Cargo build --release --manifest-path (Join-Path $Root "Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "Batinfo release build failed." }

Write-Host "==> Building Batinfo-Setup v$Version installer (release)..." -ForegroundColor Cyan
& $Cargo build --release --manifest-path (Join-Path $Root "installer\Cargo.toml")
if ($LASTEXITCODE -ne 0) { throw "Installer build failed." }

$ReleaseRoot = Join-Path $Root "release\v$Version"
$InstallerOut = Join-Path $ReleaseRoot "Installer"
$PortableOut = Join-Path $ReleaseRoot "Portable"

if (Test-Path $ReleaseRoot) {
    Remove-Item $ReleaseRoot -Recurse -Force
}
New-Item -ItemType Directory -Force -Path $InstallerOut, $PortableOut | Out-Null

# 1. Installer artifact
$SetupDest = Join-Path $InstallerOut "Batinfo-$Version-Setup.exe"
Copy-Item (Join-Path $Root "installer\target\release\Batinfo-Setup.exe") $SetupDest -Force

# 2. Standalone portable folder
Copy-Item (Join-Path $Root "target\release\Batinfo.exe") (Join-Path $PortableOut "Batinfo.exe") -Force
Set-Content -Path (Join-Path $PortableOut "portable.txt") -Value "Batinfo portable mode marker: settings.json is stored in this folder alongside Batinfo.exe." -Encoding UTF8
@"
Batinfo v$Version (Standalone Portable)
=======================================

Run Batinfo.exe to start monitoring your wireless peripherals in the Windows system tray.

Portable Mode:
- Because portable.txt is present in this folder, Batinfo stores its settings.json
  right here instead of %LocalAppData%\Batinfo.
- Delete portable.txt if you prefer storing settings in %LocalAppData%\Batinfo.

Controls:
- Left-click any Batinfo tray icon to open the battery popup.
- Click "Pin %" on one or more devices to show crisp percentages directly on the taskbar.
- Open the device list button (☰) to select/hide devices, set per-device low-battery alerts,
  or remove disconnected devices.
- Open Settings (⚙) to adjust the refresh interval, toggle Start with Windows, or copy
  HID diagnostics.
"@ | Set-Content -Path (Join-Path $PortableOut "README.txt") -Encoding UTF8

# 3. Portable ZIP archive
$ZipDest = Join-Path $ReleaseRoot "Batinfo-$Version-Portable.zip"
Compress-Archive -Path (Join-Path $PortableOut "*") -DestinationPath $ZipDest -Force

# 4. SHA-256 Checksums
$Checksums = @(
    $SetupDest,
    (Join-Path $PortableOut "Batinfo.exe"),
    $ZipDest
) | ForEach-Object {
    $h = Get-FileHash -Path $_ -Algorithm SHA256
    $rel = $_.Substring($ReleaseRoot.Length + 1).Replace('\', '/')
    "$($h.Hash.ToLowerInvariant())  $rel"
}
$Checksums | Set-Content -Path (Join-Path $ReleaseRoot "SHA256SUMS.txt") -Encoding UTF8

Write-Host ""
Write-Host "==> Release v$Version built successfully at: $ReleaseRoot" -ForegroundColor Green
Get-ChildItem $ReleaseRoot -Recurse -File | Select-Object FullName, Length | Format-Table -AutoSize
