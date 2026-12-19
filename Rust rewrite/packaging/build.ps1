# Builds the Windows installer: powershell -ExecutionPolicy Bypass -File packaging\build.ps1
# Output: dist\installer\QRCodeMaker-Setup-<version>.exe  (plus a portable zip)
# Needs: Rust (rustup, MSVC toolchain) and Inno Setup 6.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

$version = (Select-String -Path Cargo.toml -Pattern '^version = "([\d.]+)"').Matches[0].Groups[1].Value
Write-Host "Building QR code maker $version" -ForegroundColor Cyan

# 1. Tests, then the optimized exe (static C runtime: see .cargo\config.toml)
cargo test --release --quiet
if ($LASTEXITCODE -ne 0) { throw "Tests failed" }
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

# 2. App folder: just the exe, under the name the installer and shortcuts use
$app = "dist\QR code maker"
if (Test-Path $app) { Remove-Item -Recurse -Force $app }
New-Item -ItemType Directory -Force $app | Out-Null
Copy-Item "target\release\qr-code-maker.exe" "$app\QR code maker.exe"

# 3. Portable zip (for people who can't run installers)
$zip = "dist\installer\QRCodeMaker-$version-portable.zip"
New-Item -ItemType Directory -Force dist\installer | Out-Null
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path $app -DestinationPath $zip

# 4. Installer
$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 not found. Install it: winget install JRSoftware.InnoSetup" }
& $iscc "/DAppVersion=$version" packaging\installer.iss
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed" }

Get-ChildItem dist\installer | ForEach-Object { "{0}  {1:N1} MB" -f $_.Name, ($_.Length / 1MB) }
