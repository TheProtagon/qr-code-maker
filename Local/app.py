"""QR code maker - desktop app.

The window is an HTML page (ui/) shown with pywebview, which uses Microsoft Edge WebView2 on
Windows. All QR work happens in Python (qr_core.py); the page calls the Api methods below.
"""

from __future__ import annotations

import base64
import ctypes
import io
import os
import sys
from ctypes import wintypes

import webview
from PIL import Image

import qr_core as core

HERE = os.path.dirname(os.path.abspath(__file__))
PREVIEW_PX = 560  # rendered at 2x the on-screen preview so it stays sharp on high-DPI screens
ALLOWED_SIZES = {256, 512, 1024, 2048}
EC_LEVELS = set(core.EC_LEVELS)


# ---------- Windows helpers ----------

def copy_image_to_clipboard(img: Image.Image) -> None:
    """Put a PIL image on the Windows clipboard as a DIB."""
    if sys.platform != "win32":
        raise OSError("Copy is only supported on Windows")
    buf = io.BytesIO()
    img.convert("RGB").save(buf, "BMP")
    data = buf.getvalue()[14:]  # strip the BMP file header -> DIB

    user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32
    kernel32.GlobalAlloc.argtypes = [wintypes.UINT, ctypes.c_size_t]
    kernel32.GlobalAlloc.restype = wintypes.HGLOBAL
    kernel32.GlobalLock.argtypes = [wintypes.HGLOBAL]
    kernel32.GlobalLock.restype = ctypes.c_void_p
    kernel32.GlobalUnlock.argtypes = [wintypes.HGLOBAL]
    user32.SetClipboardData.argtypes = [wintypes.UINT, wintypes.HANDLE]
    user32.SetClipboardData.restype = wintypes.HANDLE
    user32.OpenClipboard.argtypes = [wintypes.HWND]

    CF_DIB, GMEM_MOVEABLE = 8, 0x0002
    if not user32.OpenClipboard(None):
        raise OSError("The clipboard is busy. Try again.")
    try:
        user32.EmptyClipboard()
        handle = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(data))
        ptr = kernel32.GlobalLock(handle)
        ctypes.memmove(ptr, data, len(data))
        kernel32.GlobalUnlock(handle)
        if not user32.SetClipboardData(CF_DIB, handle):
            raise OSError("Couldn't write to the clipboard.")
    finally:
        user32.CloseClipboard()


def system_prefers_dark() -> bool:
    """Match the window's first paint to the Windows app theme, to avoid a white flash."""
    try:
        import winreg
        key = winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                             r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        return winreg.QueryValueEx(key, "AppsUseLightTheme")[0] == 0
    except OSError:
        return False


def _color(value, default: str) -> str:
    v = str(value or "")
    if len(v) == 7 and v.startswith("#") and all(c in "0123456789abcdefABCDEF" for c in v[1:]):
        return v
    return default


# ---------- bridge used by ui/app.js ----------

class Api:
    def __init__(self):
        self._window = None          # underscore: not exposed to the page
        self._logo: Image.Image | None = None

    def _opts(self, st: dict) -> tuple[str, dict]:
        """Validate what the page sends and turn it into qr_core arguments."""
        payload = core.build_payload(st.get("kind", "text"), st.get("fields") or {})
        ec = st.get("ec") if st.get("ec") in EC_LEVELS else "M"
        if self._logo is not None:
            ec = "H"  # a logo always needs the highest error correction
        size = st.get("size") if st.get("size") in ALLOWED_SIZES else 1024
        return payload, dict(fg=_color(st.get("fg"), "#111111"), bg=_color(st.get("bg"), "#ffffff"),
                             ec=ec, size=size, logo=self._logo)

    def render(self, st: dict) -> dict:
        payload, o = self._opts(st)
        if not payload:
            return {}
        try:
            img = core.make_png(payload, o["fg"], o["bg"], o["ec"], PREVIEW_PX, o["logo"])
            version = core.version_of(core.make_matrix(payload, o["ec"]))
        except core.PayloadTooLong:
            return {"error": "Too much text for one code. Shorten it, or lower error correction."}
        buf = io.BytesIO()
        img.save(buf, "PNG")
        result = {"image": "data:image/png;base64," + base64.b64encode(buf.getvalue()).decode(),
                  "version": version, "chars": len(payload)}
        if core.contrast_ratio(o["fg"], o["bg"]) < 3:
            result["warn"] = "Colors are too close. Some phones may not scan this."
        return result

    def choose_logo(self):
        paths = self._window.create_file_dialog(
            webview.FileDialog.OPEN,
            file_types=("Images (*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.webp)", "All files (*.*)"))
        if not paths:
            return None
        path = paths[0]
        try:
            with Image.open(path) as im:
                self._logo = im.convert("RGBA")
        except OSError:
            return {"error": "Couldn't open that image. Try a PNG or JPG."}
        return {"name": os.path.basename(path)}

    def remove_logo(self):
        self._logo = None
        return True

    def _save(self, st: dict, ext: str):
        payload, o = self._opts(st)
        if not payload:
            return {"message": "Nothing to export yet. Fill in the form first.", "error": True}
        label = "PNG image (*.png)" if ext == "png" else "SVG image (*.svg)"
        path = self._window.create_file_dialog(webview.FileDialog.SAVE,
                                               save_filename=f"qr-code.{ext}", file_types=(label,))
        if not path:
            return None
        path = path if isinstance(path, str) else path[0]
        if not path.lower().endswith("." + ext):
            path += "." + ext
        try:
            if ext == "png":
                core.make_png(payload, **o).save(path)
            else:
                with open(path, "w", encoding="utf-8") as fh:
                    fh.write(core.make_svg(payload, **o))
        except (OSError, core.PayloadTooLong) as exc:
            return {"message": f"Couldn't save: {exc}", "error": True}
        return {"message": f"Saved to {path}"}

    def save_png(self, st: dict):
        return self._save(st, "png")

    def save_svg(self, st: dict):
        return self._save(st, "svg")

    def copy(self, st: dict):
        payload, o = self._opts(st)
        if not payload:
            return {"message": "Nothing to copy yet. Fill in the form first.", "error": True}
        try:
            copy_image_to_clipboard(core.make_png(payload, **o))
        except (OSError, core.PayloadTooLong) as exc:
            return {"message": f"Couldn't copy: {exc}", "error": True}
        return {"message": "Copied. Paste it anywhere."}


def main():
    api = Api()
    window = webview.create_window(
        "QR code maker", os.path.join(HERE, "ui", "index.html"), js_api=api,
        width=760, height=720, min_size=(480, 560),
        background_color="#1e1e1d" if system_prefers_dark() else "#f3f3f2",
    )
    api._window = window
    webview.start(gui="edgechromium", debug="--debug" in sys.argv)


if __name__ == "__main__":
    main()
