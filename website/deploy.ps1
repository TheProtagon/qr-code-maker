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
$commit = git -C $site rev-parse --short HEAD
npx --yes wrangler@4 pages deploy $out --project-name qrcodemaker-lab --branch main --commit-hash $commit --commit-dirty=true
