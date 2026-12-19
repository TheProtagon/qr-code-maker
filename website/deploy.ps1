# Publish the website to Cloudflare Pages (https://qrcodemaker-lab.pages.dev).
# Run from anywhere:  powershell -ExecutionPolicy Bypass -File website\deploy.ps1
# Copies only the site's files (no README or this script) to a temp folder, then uploads that.
$ErrorActionPreference = "Stop"
$site = $PSScriptRoot
$out = Join-Path ([IO.Path]::GetTempPath()) "qrcodemaker-pages"
if (Test-Path $out) { Remove-Item -Recurse -Force -LiteralPath $out }
New-Item -ItemType Directory -Force (Join-Path $out "vendor") | Out-Null
foreach ($f in "index.html", "style.css", "app.js", "qr.js", "sw.js", "icon.svg", "vendor\qrcode.js") {
    Copy-Item -LiteralPath (Join-Path $site $f) -Destination (Join-Path $out $f)
}
# The installer the site's button downloads: newest Setup .exe in Local\dist\installer, served as QRCodeMaker-Setup.exe.
# Pages allows files up to 25 MiB, so only the installer goes up (the portable zip is ~24.6 MiB, too close; it stays on GitHub).
$installers = Join-Path $site "..\Local\dist\installer"
$setup = Get-ChildItem -LiteralPath $installers -Filter "QRCodeMaker-Setup-*.exe" |
    Sort-Object { [version]($_.BaseName -replace '^QRCodeMaker-Setup-', '') } | Select-Object -Last 1
if (-not $setup) { throw "No QRCodeMaker-Setup-*.exe in $installers. Build the installer first." }
if ($setup.Length -ge 25MB) { throw "$($setup.Name) is over Cloudflare Pages' 25 MiB file limit." }
Copy-Item -LiteralPath $setup.FullName -Destination (Join-Path $out "QRCodeMaker-Setup.exe")
Write-Host "Including $($setup.Name) as QRCodeMaker-Setup.exe"
$commit = git -C $site rev-parse --short HEAD
npx --yes wrangler@4 pages deploy $out --project-name qrcodemaker-lab --branch main --commit-hash $commit --commit-dirty=true
