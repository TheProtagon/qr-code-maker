# QR code maker (desktop)

A small Windows app that makes QR codes for links, text, Wi-Fi, contacts, email, and SMS.

## Set up (once)

```powershell
pip install -r requirements.txt
```

## Run

Double-click `run.bat`, or:

```powershell
python app.py
```

## Using it

- Pick a type tab on the left and fill in the form. The preview updates as you type.
- Change the code and background colors. A warning appears if they're too close to scan.
- Add a logo to put it in the center. Error correction locks at High (30%) while a logo is on, so the code still scans.
- Choose a size: Small (256 px), Medium (512 px), Large (1024 px), or Print (2048 px).
- Save as PNG or SVG, or copy the image to paste anywhere.

## Files

- `qr_core.py` – QR building and export logic, no UI.
- `app.py` – the window.
