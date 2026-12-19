"""QR code maker - desktop app.

The window is an HTML page (ui/) shown with pywebview, which uses Microsoft Edge WebView2 on
Windows. All QR work happens in Python (qr_core.py); the page calls the Api methods below.
"""

from __future__ import annotations

import base64
import ctypes
import io
import math
import os
import sys
import threading
from ctypes import wintypes

import webview
from webview.window import FixPoint
from PIL import Image, ImageOps

import qr_core as core
import updater

APP_NAME = "QR code maker"
APP_VERSION = "1.0.8"
# When bundled by PyInstaller, data files (ui/) are unpacked under sys._MEIPASS.
HERE = getattr(sys, "_MEIPASS", os.path.dirname(os.path.abspath(__file__)))
WEBVIEW2_URL = "https://developer.microsoft.com/microsoft-edge/webview2/"
PREVIEW_PX = 560  # rendered at 2x the on-screen preview so it stays sharp on high-DPI screens
MIN_SIZE = (480, 560)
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


def webview2_installed() -> bool:
    """True if the Edge WebView2 runtime is installed for this machine or this user."""
    import winreg
    guid = r"{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
    places = [
        (winreg.HKEY_LOCAL_MACHINE, rf"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{guid}"),
        (winreg.HKEY_LOCAL_MACHINE, rf"SOFTWARE\Microsoft\EdgeUpdate\Clients\{guid}"),
        (winreg.HKEY_CURRENT_USER, rf"Software\Microsoft\EdgeUpdate\Clients\{guid}"),
    ]
    for root, path in places:
        try:
            with winreg.OpenKey(root, path) as key:
                version = winreg.QueryValueEx(key, "pv")[0]
                if version and version != "0.0.0.0":
                    return True
        except OSError:
            continue
    return False


def show_error(text: str, offer_link: str | None = None) -> None:
    """Native message box, usable before any window exists."""
    MB_ICONERROR, MB_YESNO, IDYES = 0x10, 0x04, 6
    flags = MB_ICONERROR | (MB_YESNO if offer_link else 0)
    answer = ctypes.windll.user32.MessageBoxW(None, text, APP_NAME, flags)
    if offer_link and answer == IDYES:
        os.startfile(offer_link)


CORNER_RADIUS = 12  # the card's corner radius; the curve below is Apple's "continuous" kind, not a circle


def squircle_points(w: int, h: int, radius: float) -> list[tuple[int, int]]:
    """Outline of a w x h rectangle whose corners are superellipses (n = 5) reaching 1.5 x radius along each
    edge: curvature eases in and out instead of jumping, which is what Apple's rounded windows look like.
    ui/app.js draws the same shape for the card inside."""
    k, n, steps = 1.5 * radius, 5, 16
    corner = []
    for i in range(steps + 1):
        t = i / steps * math.pi / 2
        corner.append((k * (1 - math.cos(t) ** (2 / n)), k * (1 - math.sin(t) ** (2 / n))))
    pts = ([(x, y) for x, y in corner] + [(w - x, y) for x, y in reversed(corner)]
           + [(w - x, h - y) for x, y in corner] + [(x, h - y) for x, y in reversed(corner)])
    return [(round(x), round(y)) for x, y in pts]


def round_corners(window) -> None:
    """Cut the borderless window to the squircle outline, so the corners show the desktop (no frame, no
    see-through tricks: those left a light edge). Windows 10 can't round windows by itself, so we cut it."""
    try:
        form = window.native
        u32, g32 = ctypes.windll.user32, ctypes.windll.gdi32
        scale = form.DeviceDpi / 96
        pts = squircle_points(form.Width, form.Height, CORNER_RADIUS * scale)
        arr = (wintypes.POINT * len(pts))(*[wintypes.POINT(x, y) for x, y in pts])
        g32.CreatePolygonRgn.restype = wintypes.HRGN
        rgn = g32.CreatePolygonRgn(arr, len(pts), 2)  # 2 = WINDING
        u32.SetWindowRgn(wintypes.HWND(form.Handle.ToInt64()), rgn, True)  # the system owns rgn now
    except Exception:
        pass  # corners stay square; nothing else depends on this


def storage_dir() -> str:
    """A writable folder for WebView2's data (the install folder may be read-only)."""
    base = os.environ.get("LOCALAPPDATA") or os.path.expanduser("~")
    path = os.path.join(base, APP_NAME)
    os.makedirs(path, exist_ok=True)
    return path


def is_installed_copy() -> bool:
    """True for the installed app (Setup puts an uninstaller beside it); false for run-from-source or the portable zip."""
    return getattr(sys, "frozen", False) and os.path.exists(
        os.path.join(os.path.dirname(sys.executable), "unins000.exe"))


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
        self._prefs = updater.Prefs(storage_dir())
        self._closing = False            # a second close while the first is finishing crashes pywebview
        self._found: dict | None = None  # the newer release, once check_update finds one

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

    def app_version(self) -> str:
        return APP_VERSION

    def check_update(self, manual: bool = False) -> dict:
        """Ask GitHub for a newer release. Automatic checks stay quiet on errors and honor Skip/Later."""
        try:
            latest = updater.fetch_latest()
        except updater.UpdateError as exc:
            return {"state": "error", "message": str(exc)} if manual else {"state": "none"}
        if not latest or latest["version"] <= updater.parse_version(APP_VERSION):
            return {"state": "current" if manual else "none"}
        if not manual and self._prefs.hidden(latest["text"]):
            return {"state": "none"}
        self._found = latest
        can_install = is_installed_copy() and bool(latest["installer"])
        return {"state": "available", "version": latest["text"], "canInstall": can_install}

    def install_update(self) -> dict:
        if not self._found or not self._found["installer"] or not is_installed_copy():
            return {"error": "Nothing to install."}
        try:
            updater.download_and_run(self._found["installer"])
        except updater.UpdateError as exc:
            return {"error": str(exc)}
        # The installer reopens the app when it's done. Quit without a window close: the installer also
        # asks the window to close, and two closes at once crash pywebview ('master' error dialog).
        self._closing = True
        threading.Timer(1.0, os._exit, args=(0,)).start()
        return {"ok": True}

    # --- window controls: the window has no Windows frame, the page draws its own buttons and edges ---
    def minimize(self):
        self._window.minimize()

    def close_window(self):
        if not self._closing:  # a double-click on X must not close twice (that gave a .NET error dialog)
            self._closing = True
            self._window.destroy()

    def resize_window(self, width: int, height: int, anchor_right: bool, anchor_bottom: bool):
        """Resize while the pointer drags an edge. The opposite edge stays put."""
        fix = FixPoint.NORTH | FixPoint.WEST
        if anchor_right:
            fix |= FixPoint.EAST
        if anchor_bottom:
            fix |= FixPoint.SOUTH
        self._window.resize(max(int(width), MIN_SIZE[0]), max(int(height), MIN_SIZE[1]), fix)

    def open_release_page(self):
        if self._found:
            os.startfile(self._found["page"])

    def skip_update(self):
        if self._found:
            self._prefs.skip(self._found["text"])

    def snooze_update(self):
        self._prefs.snooze()

    def choose_logo(self):
        paths = self._window.create_file_dialog(
            webview.FileDialog.OPEN,
            file_types=("Images (*.png;*.jpg;*.jpeg;*.gif;*.bmp;*.webp)", "All files (*.*)"))
        if not paths:
            return None
        path = paths[0]
        try:
            with Image.open(path) as im:
                # Apply the photo's rotation flag, as browsers (and the website) do.
                self._logo = ImageOps.exif_transpose(im).convert("RGBA")
        except (OSError, Image.DecompressionBombError):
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
    if sys.platform == "win32" and not webview2_installed():
        show_error("This app needs Microsoft Edge WebView2, which isn't installed on this PC.\n\n"
                   "Open Microsoft's download page now?", offer_link=WEBVIEW2_URL)
        return
    api = Api()
    window = webview.create_window(
        f"{APP_NAME} {APP_VERSION}", os.path.join(HERE, "ui", "index.html"), js_api=api,
        width=760, height=720, min_size=MIN_SIZE,
        # No Windows frame: the page draws the rounded card, its buttons and its resize edges.
        frameless=True, easy_drag=False,
        background_color="#262625" if system_prefers_dark() else "#ffffff",
    )
    api._window = window
    window.events.shown += lambda: round_corners(window)
    window.events.resized += lambda w, h: round_corners(window)
    try:
        webview.start(gui="edgechromium", debug="--debug" in sys.argv, storage_path=storage_dir())
    except Exception as exc:  # e.g. WebView2 broken or blocked by policy
        show_error(f"{APP_NAME} couldn't open its window.\n\n{exc}")


if __name__ == "__main__":
    main()
