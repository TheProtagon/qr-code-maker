# QR code maker (desktop) — retired Python version 1.0.x

> **Retired.** Since 2.0.0 the desktop app is the Rust one in `../../desktop/`. This folder (formerly
> `Local/`) is kept for reference: `qr_core.py` is the reference the Rust tests and the website follow, and
> `dist/installer/` (not in git) holds the old 1.0.x installers used to test upgrades. Last release: v1.0.8.

A small Windows app that makes QR codes for links, text, Wi-Fi, contacts, email, and SMS.

The window is an HTML page (`ui/`) shown with [pywebview](https://pywebview.flowrl.com/), which uses
Microsoft Edge WebView2. WebView2 comes with Windows 11 and up-to-date Windows 10. On a PC without it,
install the free "Evergreen" runtime from Microsoft.

## Set up (once)

```powershell
pip install -r requirements.txt
```

## Run

Double-click `run.bat`, or:

```powershell
python app.py
```

Add `--debug` to open the browser developer tools inside the window.

## Using it

- Pick a type tab on the left and fill in the form. The preview updates as you type.
- Change the code and background colors. A warning appears if they're too close to scan.
- Add a logo to put it in the center. Error correction locks at High (30%) while a logo is on, so the code still scans. Empty margins around the logo (transparent edges or a plain background) are cut off first, so the artwork fills its spot.
- Choose a size: Small (256 px), Medium (512 px), Large (1024 px), or Print (2048 px).
- Save as PNG or SVG, or copy the image to paste anywhere.
- Light / dark follows Windows at start; the button in the top right switches it.

## Files

- `qr_core.py` – QR building and export logic, no UI.
- `app.py` – opens the window and answers the page's calls (preview, logo, save, copy).
- `ui/index.html`, `ui/style.css`, `ui/app.js` – the interface.

## Versions

The project uses git. The earlier CustomTkinter version is tagged `v0.1-customtkinter`.

## Shipping it (build the installer)

One command builds everything:

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build.ps1
```

It needs, on the build PC only: the packages in `requirements.txt`, `pip install pyinstaller`, and
Inno Setup 6 (`winget install JRSoftware.InnoSetup`). Output goes to `dist\installer\`:

- `QRCodeMaker-Setup-<version>.exe` – the installer to give people.
- `QRCodeMaker-<version>-portable.zip` – unzip and run `QR code maker.exe`, no install.

What the installer covers:

- Python, pywebview, Pillow, qrcode, and the HTML interface are all bundled. Nothing else to install.
- Installs for the current user without admin rights (or for all users, if they choose), with a
  Start menu shortcut, an optional desktop shortcut, and an entry in Apps for uninstalling.
- If Microsoft Edge WebView2 is missing, setup downloads and installs it from Microsoft.
  The portable zip can't do that; the app shows a message with Microsoft's download link instead.
- Runs on 64-bit Windows 10 (version 1809 or newer) and Windows 11. It also uses .NET Framework 4.x,
  which is built into those versions.
- Uninstalling removes the app and its cache in `%LOCALAPPDATA%\QR code maker`.

To release a new version, change `APP_VERSION` in `app.py` and run the build again. Installing a newer
version over an older one upgrades it in place.

The installer isn't code-signed, so Windows SmartScreen shows "Windows protected your PC" the first time.
People click "More info", then "Run anyway". Signing with a code-signing certificate removes that warning.

## License

GNU General Public License v3.0 or later. See the `LICENSE` file at the repository root.
Bundled and required libraries use permissive licenses (MIT, BSD) that are compatible with the GPL.
