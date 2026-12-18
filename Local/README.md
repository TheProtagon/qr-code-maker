# QR code maker (desktop)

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
- Add a logo to put it in the center. Error correction locks at High (30%) while a logo is on, so the code still scans.
- Choose a size: Small (256 px), Medium (512 px), Large (1024 px), or Print (2048 px).
- Save as PNG or SVG, or copy the image to paste anywhere.
- Light / dark follows Windows at start; the button in the top right switches it.

## Files

- `qr_core.py` – QR building and export logic, no UI.
- `app.py` – opens the window and answers the page's calls (preview, logo, save, copy).
- `ui/index.html`, `ui/style.css`, `ui/app.js` – the interface.

## Versions

The project uses git. The earlier CustomTkinter version is tagged `v0.1-customtkinter`.
