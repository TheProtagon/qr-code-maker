# PyInstaller recipe. Build with packaging\build.ps1 (or: pyinstaller packaging\qr_maker.spec).
# Produces dist\QR code maker\ : a folder with QR code maker.exe, Python, and every library it needs.
import os
import re

from PyInstaller.utils.win32.versioninfo import (
    FixedFileInfo, StringFileInfo, StringStruct, StringTable, VarFileInfo, VarStruct, VSVersionInfo)

ROOT = os.path.abspath(os.path.join(SPECPATH, ".."))
APP = "QR code maker"
with open(os.path.join(ROOT, "app.py"), encoding="utf-8") as fh:
    VERSION = re.search(r'APP_VERSION = "([\d.]+)"', fh.read()).group(1)
nums = tuple(int(n) for n in (VERSION.split(".") + ["0"] * 4)[:4])

version_info = VSVersionInfo(
    ffi=FixedFileInfo(filevers=nums, prodvers=nums),
    kids=[
        StringFileInfo([StringTable("040904B0", [
            StringStruct("FileDescription", APP),
            StringStruct("ProductName", APP),
            StringStruct("FileVersion", VERSION),
            StringStruct("ProductVersion", VERSION),
            StringStruct("OriginalFilename", f"{APP}.exe"),
        ])]),
        VarFileInfo([VarStruct("Translation", [1033, 1200])]),
    ],
)

a = Analysis(
    [os.path.join(ROOT, "app.py")],
    pathex=[ROOT],
    datas=[(os.path.join(ROOT, "ui"), "ui")],
    hiddenimports=["webview.platforms.edgechromium", "webview.platforms.winforms", "clr"],
    # Other pywebview back ends and libraries the app never uses.
    excludes=["tkinter", "customtkinter", "PyQt5", "PyQt6", "PySide2", "PySide6", "qtpy",
              "gi", "cefpython3", "webview.platforms.qt", "webview.platforms.gtk",
              "webview.platforms.cef", "webview.platforms.cocoa", "webview.platforms.android",
              "cv2", "numpy", "matplotlib", "IPython", "pytest"],
    noarchive=False,
)
pyz = PYZ(a.pure)
exe = EXE(
    pyz, a.scripts, [],
    exclude_binaries=True,
    name=APP,
    icon=os.path.join(SPECPATH, "icon.ico"),
    version=version_info,
    console=False,          # no black console window
    upx=False,              # UPX-packed exes trip antivirus more often
)
coll = COLLECT(exe, a.binaries, a.datas, name=APP, upx=False)
