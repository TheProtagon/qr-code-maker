# Builds the Windows installer: packaging\build.ps1
# Output: dist\installer\QRCodeMaker-Setup-<version>.exe  (plus a portable zip of the app folder)
# Needs: Python with requirements.txt, PyInstaller (pip install pyinstaller), Inno Setup 6.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path app.py -Pattern 'APP_VERSION = "([\d.]+)"').Matches[0].Groups[1].Value
Write-Host "Building QR code maker $version" -ForegroundColor Cyan

# 1. App folder with Python and every library bundled
pyinstaller packaging\qr_maker.spec --noconfirm --clean --distpath dist --workpath build
if ($LASTEXITCODE -ne 0) { throw "PyInstaller failed" }

# 2. Portable zip (for people who can't run installers)
$zip = "dist\installer\QRCodeMaker-$version-portable.zip"
New-Item -ItemType Directory -Force dist\installer | Out-Null
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path "dist\QR code maker" -DestinationPath $zip

# 3. Installer
$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 not found. Install it: winget install JRSoftware.InnoSetup" }
& $iscc "/DAppVersion=$version" packaging\installer.iss
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed" }

Get-ChildItem dist\installer | ForEach-Object { "{0}  {1:N1} MB" -f $_.Name, ($_.Length / 1MB) }
