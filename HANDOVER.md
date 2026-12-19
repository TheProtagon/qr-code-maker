# QR code maker: handover

Updated 2026-12-20. The desktop app is at **v2.0.0**, rewritten in Rust + Slint in `Rust rewrite/` (see `Rust rewrite/README.md`). It checks GitHub Releases for updates (`Rust rewrite/src/updater.rs`; banner with Update now / Later / Skip, plus a Check for updates button; the portable copy gets a Download button instead). The website in `website/` runs fully in the browser; web 1.0.6 (service-worker cache `qr-maker-web-1.0.6`) is deployed at https://qrcodemaker-lab.pages.dev and serves the 2.0.0 installer. See `CHANGELOG.md` for what changed in each release.

**`Local/` is the retired Python app (1.0.x).** Keep it for reference until 2.0.0 has been out a while; its
`qr_core.py` is still the reference the Rust tests and the website follow. New desktop work goes in `Rust rewrite/`.
`website/deploy.ps1` takes the installer from `Rust rewrite\dist\installer`. Thai guides: `install-guide.html`
and `update-guide.html` (render to the PNGs beside them at 1600 px wide).

## Where things are

| Path | What it is |
|---|---|
| `Rust rewrite/` | **The desktop app (2.0.0+).** `src/core.rs` (QR logic), `src/updater.rs`, `src/win.rs` (window, clipboard), `ui/app.slint`, `packaging/build.ps1` + `installer.iss`. Output in `dist/installer/`. The `Local/` rows below are the retired Python app. |
| `Local/qr_core.py` | All QR logic (no UI): payload builders, PNG/SVG rendering, logo, contrast check. The website should follow the same rules. |
| `Local/app.py` | Desktop entry point. Opens the pywebview window and answers the page's calls (preview, logo, save, copy). `APP_VERSION` lives here. |
| `Local/ui/` | The interface: `index.html`, `style.css`, `app.js`. Starting point for the website. |
| `Local/packaging/` | `build.ps1` (one-command build), `qr_maker.spec` (PyInstaller), `installer.iss` (Inno Setup), icon files. |
| `Local/dist/installer/` | Build output (not in git): `QRCodeMaker-Setup-1.0.1.exe` (20 MB), `QRCodeMaker-1.0.1-portable.zip` (25 MB). |
| `Local/README.md` | How to run, build and ship. |
| `website/` | The browser version: same UI, QR logic ported to JavaScript (`qr.js`), offline via a service worker. See `website/README.md`. |

## Done

**App (v1.0.1)**
- Types: Text/URL, Wi-Fi (with Show password), Contact (vCard, fields in pairs), Email, SMS. The preview updates as you type.
- Code and background colors, with a warning when they're too close to scan.
- Logo in the center. Error correction locks at High (30%) while a logo is on, with a short note beside the label explaining why.
- Logos are trimmed to their visible artwork first (transparent edges, or a solid background matching the top-left corner), so a padded logo file still fills its spot. Added in 1.0.1; the website does the same.
- The version shows in the window title and beside the app name, and in the installer's title bar.
- Sizes in plain words with px as a small note: Small (256), Medium (512), Large (1024), Print (2048).
- Save PNG, save SVG, copy the image to the clipboard.
- Light/dark mode follows Windows and can be switched. Window is 760×720, and the columns stack below about 620 px wide.
- Large, readable text (16 px base), matching the approved mockup.

**Framework:** pywebview (Edge WebView2) replaced CustomTkinter, which lagged on resize (147 ms vs about 6 ms per step).

**Shipping**
- PyInstaller bundles Python and every library. Inno Setup builds a per-user installer that needs no admin rights.
- The installer downloads WebView2 from Microsoft if it's missing. If WebView2 is still missing, the app shows a message with Microsoft's download link.
- Targets 64-bit Windows 10 (1809+) and Windows 11. .NET Framework 4.x is built into both.
- Uninstall removes the app, its shortcuts, the Apps entry, and the cache in `%LOCALAPPDATA%\QR code maker`.

**Verified on this PC**
- All five QR types decode correctly, with and without a logo (OpenCV).
- The packaged exe runs without system Python, and its preview decodes correctly.
- Silent install, launch, uninstall and cleanup all work.

**Version control:** local git repo, branch `main`, no remote. Tags:
- `v0.1-customtkinter`: the first version
- `v0.2-pywebview`: the pywebview rebuild
- `v1.0.0`: the packaged installer
- `web-v1.0.0`: the website
- `web-v1.0.1`: the website as deployed to Cloudflare
- `web-v1.0.2`: the website on Cloudflare Pages
- `v1.0.1`: logo margin trim, version shown in app and installer

## Waiting / open

1. **Code signing (decision needed).** The installer is unsigned, so SmartScreen shows "Windows protected your PC" until people click More info, then Run anyway. Options:
   - **Microsoft Store via MSIX:** free individual account (ID check). Microsoft signs the package and there's no warning for Store installs. Needs MSIX packaging work, and the app ships through the Store only.
   - **SignPath Foundation:** free, but only if the project becomes public open source with CI builds.
   - **Azure Artifact Signing:** about $9.99/month, signs the existing exe. Individuals must be in the US or Canada.
2. **Not tested yet**
   - The WebView2-missing path: the installer download and the app's message. Needs a clean Windows 10 PC or VM without WebView2.
   - The real Windows save/open dialogs and the color picker, clicked by hand. The code paths behind them are tested.
   - Other machines: high-DPI screens, Windows on ARM (the installer is x64 only), and antivirus reactions to the unsigned exe.
3. **Git remote:** `origin` is https://github.com/TheProtagon/qr-code-maker (public, so release downloads work without sign-in). Installers are published as GitHub Releases tagged `vX.Y.Z`; the app's updater reads the latest one and verifies its SHA-256.
4. **Website: live** at https://qrcodemaker-lab.pages.dev (Cloudflare Pages, work account; publish with `website\deploy.ps1`). A first copy on Workers (qr-code-maker.qrcodemaker.workers.dev) was deleted; the account keeps the `qrcodemaker` workers.dev subdomain. See `website/README.md` for deploying. Still to test by hand: the browser Save dialog, Safari and Firefox.

## Rebuilding

Build tools on this PC: PyInstaller 6.22.3, and Inno Setup 6 (per-user, in `%LOCALAPPDATA%\Programs\Inno Setup 6`).

1. Bump `APP_VERSION` in `Local/app.py`.
2. From `Local/`, run:

   ```powershell
   powershell -ExecutionPolicy Bypass -File packaging\build.ps1
   ```

3. Output goes to `Local/dist/installer/`.
4. Commit, tag `vX.Y.Z`, push, then `gh release create vX.Y.Z Local/dist/installer/QRCodeMaker-Setup-X.Y.Z.exe Local/dist/installer/QRCodeMaker-X.Y.Z-portable.zip`. Installed copies offer the update on next launch.

## Notes

- **pycparser warnings:** PyInstaller warns that the hidden imports `pycparser.lextab`/`yacctab` weren't found. These are harmless.
- **Bundle size:** the PyInstaller spec leaves out `cv2`/`numpy` on purpose. They were only installed here for testing.
- **Test-only package:** `websocket-client` is installed only for testing the packaged app.
