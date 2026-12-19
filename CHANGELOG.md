# Changelog

Newest first. Desktop app versions are `x.y.z` (tag `vx.y.z`); website changes are listed under the
service-worker cache number (`web x.y.z`, tag `web-vx.y.z`). Rules for the numbers: `Local/VERSIONING.md`.

## web 1.0.5 - 2026-12-19

- **"Get the Windows app" now downloads the installer from the website itself** (`QRCodeMaker-Setup.exe`,
  hosted on Cloudflare Pages), not a GitHub page. A small "GitHub" link next to it is for people who want
  the portable zip or the source. `deploy.ps1` copies the newest installer into the upload; the service
  worker never caches `.exe` files. Service-worker cache is `qr-maker-web-1.0.5`.

## 1.0.8 / web 1.0.4 - 2026-12-19

Bug-fix release found by a full sweep of the desktop app and the website. Nothing new is added.

### Desktop app
- **Logo size now matches everywhere.** A small logo used to keep its own pixel size, so it took 18% of
  the preview, 10% of a 1024 px PNG and 5% of a 2048 px PNG, while the SVG used 22%. The logo is now
  scaled to the same 22% of the code at every size, in the preview, the PNG and the SVG.
- **Photos used as a logo keep their orientation.** A picture with a rotation flag (most phone photos)
  showed sideways; it now shows upright, as on the website.
- **Very large images as a logo** show "Couldn't open that image" instead of failing silently.

### Website
- **Long numbers and capital-letter text now fit.** The site only used byte encoding, so 2500 digits
  showed "Too much text" where the desktop app made a code. It now picks the densest encoding (numeric or
  alphanumeric) when the text allows it, and shows the same version number as the desktop app.
- **A broken paste no longer freezes the preview.** Text containing half an emoji (a lone surrogate) in
  the Email fields made the preview stop updating; it is now cleaned before encoding.
- Service-worker cache renamed to `qr-maker-web-1.0.4`, so returning visitors get the fixed files.

### Checked, no change needed
- The live website matches the files in the repo.
- The GitHub release feed the updater reads is valid (installer and checksum present).
- Text, Wi-Fi, Contact, Email and SMS produce identical text on the website and in the desktop app.
