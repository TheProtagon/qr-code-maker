"""QR code maker - desktop app (CustomTkinter)."""

from __future__ import annotations

import ctypes
import io
import os
import sys
import tkinter as tk
from ctypes import wintypes
from tkinter import colorchooser, filedialog

import customtkinter as ctk
from PIL import Image

import qr_core as core

# Everything 25% larger than CustomTkinter defaults, for readability.
ctk.set_widget_scaling(1.25)
ctk.set_appearance_mode("light")
ctk.set_default_color_theme("blue")

PREVIEW = 272            # logical px; shows as 340 px with the 1.25 scaling
SIZES = {                # label shown -> export pixels
    "Small\n(256 px)": 256,
    "Medium\n(512 px)": 512,
    "Large\n(1024 px)": 1024,
    "Print\n(2048 px)": 2048,
}
EC_OPTIONS = {
    "Low (7%)": "L",
    "Medium (15%)": "M",
    "Quartile (25%)": "Q",
    "High (30%)": "H",
}
EC_LOCK_NOTE = "(locked at 30% while a logo is on, so the code still scans)"
LEFT_W = 380            # logical px; fixed width of the input column
TABS = ["Text / URL", "Wi-Fi", "Contact", "Email", "SMS"]
MUTED = ("gray40", "gray65")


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
        raise OSError("Clipboard is busy")
    try:
        user32.EmptyClipboard()
        handle = kernel32.GlobalAlloc(GMEM_MOVEABLE, len(data))
        ptr = kernel32.GlobalLock(handle)
        ctypes.memmove(ptr, data, len(data))
        kernel32.GlobalUnlock(handle)
        if not user32.SetClipboardData(CF_DIB, handle):
            raise OSError("Couldn't write to the clipboard")
    finally:
        user32.CloseClipboard()


class Field:
    """A labeled input inside a form."""

    def __init__(self, parent, label, on_change, kind="entry", values=None, placeholder=""):
        ctk.CTkLabel(parent, text=label, text_color=MUTED, font=ctk.CTkFont(size=12), anchor="w").pack(
            fill="x", pady=(8, 2))
        self.var = tk.StringVar(value=values[0] if values else "")
        if kind == "entry":
            self.widget = ctk.CTkEntry(parent, textvariable=self.var, height=34, placeholder_text=placeholder)
        elif kind == "password":
            self.widget = ctk.CTkEntry(parent, textvariable=self.var, height=34, show="•")
        elif kind == "menu":
            self.widget = ctk.CTkOptionMenu(parent, variable=self.var, values=values, height=34,
                                            command=lambda _v: on_change())
        elif kind == "text":
            self.widget = ctk.CTkTextbox(parent, height=90)
            self.widget.bind("<<Modified>>", self._text_modified)
            self._on_change = on_change
        self.kind = kind
        self.widget.pack(fill="x")
        if kind != "text":
            self.var.trace_add("write", lambda *_: on_change())

    def _text_modified(self, _event):
        tb = self.widget._textbox
        if tb.edit_modified():
            tb.edit_modified(False)
            self._on_change()

    def get(self) -> str:
        if self.kind == "text":
            return self.widget.get("1.0", "end-1c")
        return self.var.get()


class App(ctk.CTk):
    def __init__(self):
        super().__init__()
        self.title("QR code maker")

        self.fg = "#111111"
        self.bg = "#ffffff"
        self.logo: Image.Image | None = None
        self.logo_name = ""
        self.ec_before_logo = "Medium (15%)"
        self.current_tab = TABS[0]
        self._pending = None
        self._preview_img = None

        self._build_header()
        body = ctk.CTkFrame(self, fg_color="transparent")
        body.pack(fill="both", expand=True, padx=12, pady=(0, 4))
        # Left column keeps a fixed width so its widgets don't redraw while the window is resized;
        # only the right column stretches.
        body.grid_columnconfigure(0, weight=0)
        body.grid_columnconfigure(1, weight=1)
        body.grid_rowconfigure(0, weight=1)
        self._build_left(body)
        self._build_right(body)
        self._build_status()
        self.render()
        self._fit_window()

    # ---------- layout ----------

    def _build_header(self):
        bar = ctk.CTkFrame(self, fg_color="transparent")
        bar.pack(fill="x", padx=16, pady=(10, 6))
        ctk.CTkLabel(bar, text="QR code maker", font=ctk.CTkFont(size=17, weight="bold")).pack(side="left")
        self.dark_var = tk.BooleanVar(value=False)
        ctk.CTkSwitch(bar, text="Dark mode", variable=self.dark_var,
                      command=lambda: ctk.set_appearance_mode("dark" if self.dark_var.get() else "light")
                      ).pack(side="right")

    def _build_left(self, parent):
        outer = ctk.CTkFrame(parent, width=LEFT_W)
        outer.grid(row=0, column=0, sticky="ns", padx=(0, 6))
        outer.pack_propagate(False)
        left = ctk.CTkFrame(outer, fg_color="transparent")
        left.pack(fill="x", padx=10, pady=8)
        self.left_inner = left

        self.tab_bar = ctk.CTkSegmentedButton(left, values=TABS, command=self._switch_tab, height=34)
        self.tab_bar.set(self.current_tab)
        self.tab_bar.pack(fill="x", pady=(4, 0))

        self.form_host = ctk.CTkFrame(left, fg_color="transparent")
        self.form_host.pack(fill="x")
        self.forms: dict[str, tuple[ctk.CTkFrame, dict[str, Field]]] = {}
        ch = self.schedule_render
        specs = {
            "Text / URL": [("v", "Text or link", "text", None, "")],
            "Wi-Fi": [("ssid", "Network name", "entry", None, "HomeWiFi"),
                      ("pw", "Password", "password", None, ""),
                      ("sec", "Security", "menu", ["WPA", "WEP", "None"], "")],
            # Contact shows its fields in pairs to stay as short as the other tabs.
            "Contact": [[("name", "Name", "entry", None, "Alex Kim"),
                         ("org", "Company", "entry", None, "")],
                        [("phone", "Phone", "entry", None, "+1 555 0100"),
                         ("email", "Email", "entry", None, "alex@example.com")],
                        ("url", "Website", "entry", None, "")],
            "Email": [("to", "To", "entry", None, "hello@example.com"),
                      ("subject", "Subject", "entry", None, ""),
                      ("body", "Message", "text", None, "")],
            "SMS": [("phone", "Phone", "entry", None, "+1 555 0100"),
                    ("msg", "Message", "text", None, "")],
        }
        for tab, rows in specs.items():
            frame = ctk.CTkFrame(self.form_host, fg_color="transparent")
            fields: dict[str, Field] = {}
            for row in rows:
                if isinstance(row, list):  # several fields side by side
                    line = ctk.CTkFrame(frame, fg_color="transparent")
                    line.pack(fill="x")
                    for i, (key, label, kind, values, ph) in enumerate(row):
                        cell = ctk.CTkFrame(line, fg_color="transparent")
                        cell.pack(side="left", fill="x", expand=True, padx=(0 if i == 0 else 8, 0))
                        fields[key] = Field(cell, label, ch, kind, values, ph)
                else:
                    key, label, kind, values, ph = row
                    fields[key] = Field(frame, label, ch, kind, values, ph)
            self.forms[tab] = (frame, fields)
        self.forms[self.current_tab][0].pack(fill="x")

        ctk.CTkFrame(left, height=1, fg_color=("gray80", "gray30")).pack(fill="x", pady=(14, 4))

        # Colors
        ctk.CTkLabel(left, text="Colors", text_color=MUTED, font=ctk.CTkFont(size=12), anchor="w").pack(
            fill="x", pady=(6, 2))
        row = ctk.CTkFrame(left, fg_color="transparent")
        row.pack(fill="x")
        ctk.CTkLabel(row, text="Code").pack(side="left")
        self.fg_btn = ctk.CTkButton(row, text="", width=40, height=28, border_width=1,
                                    border_color="gray60", command=lambda: self._pick_color("fg"))
        self.fg_btn.pack(side="left", padx=(6, 16))
        ctk.CTkLabel(row, text="Background").pack(side="left")
        self.bg_btn = ctk.CTkButton(row, text="", width=40, height=28, border_width=1,
                                    border_color="gray60", command=lambda: self._pick_color("bg"))
        self.bg_btn.pack(side="left", padx=6)
        ctk.CTkButton(row, text="Reset", width=60, height=28, fg_color="transparent", border_width=1,
                      text_color=("gray10", "gray90"), command=self._reset_colors).pack(side="right")
        self._paint_swatches()

        # Error correction
        ec_row = ctk.CTkFrame(left, fg_color="transparent")
        ec_row.pack(fill="x", pady=(10, 2))
        ctk.CTkLabel(ec_row, text="Error correction", text_color=MUTED, font=ctk.CTkFont(size=12)).pack(
            side="left")
        self.ec_note = ctk.CTkLabel(ec_row, text="", text_color=MUTED, font=ctk.CTkFont(size=11),
                                    wraplength=200, justify="left")
        self.ec_note.pack(side="left", padx=(8, 0))
        self.ec_var = tk.StringVar(value="Medium (15%)")
        self.ec_menu = ctk.CTkOptionMenu(left, variable=self.ec_var, values=list(EC_OPTIONS), height=34,
                                         command=lambda _v: self.render())
        self.ec_menu.pack(fill="x")

        # Logo
        ctk.CTkLabel(left, text="Logo", text_color=MUTED, font=ctk.CTkFont(size=12), anchor="w").pack(
            fill="x", pady=(10, 2))
        lrow = ctk.CTkFrame(left, fg_color="transparent")
        lrow.pack(fill="x", pady=(0, 6))
        self.logo_btn = ctk.CTkButton(lrow, text="Choose logo image…", height=34, command=self._choose_logo,
                                      fg_color="transparent", border_width=1, text_color=("gray10", "gray90"))
        self.logo_btn.pack(side="left", fill="x", expand=True)
        self.logo_rm = ctk.CTkButton(lrow, text="✕", width=34, height=34, command=self._remove_logo,
                                     fg_color="transparent", border_width=1, text_color=("gray10", "gray90"))

    def _build_right(self, parent):
        outer = ctk.CTkFrame(parent)
        outer.grid(row=0, column=1, sticky="nsew", padx=(6, 0))
        # Content keeps its natural size and stays centered, so resizing only redraws the outer panel.
        right = ctk.CTkFrame(outer, fg_color="transparent")
        right.place(relx=0.5, y=0, anchor="n")
        self.right_inner = right

        # One CTkImage, updated in place (swapping images on a CTkLabel is unreliable).
        self._blank = Image.new("RGB", (PREVIEW * 2, PREVIEW * 2), (238, 238, 238))
        self._blank_dark = Image.new("RGB", (PREVIEW * 2, PREVIEW * 2), (52, 52, 52))
        self._preview_img = ctk.CTkImage(light_image=self._blank, dark_image=self._blank_dark,
                                         size=(PREVIEW, PREVIEW))
        self.preview = ctk.CTkLabel(right, text="", image=self._preview_img)
        self.preview.pack(pady=(16, 6))
        self.info = ctk.CTkLabel(right, text="", text_color=MUTED, font=ctk.CTkFont(size=12),
                                 wraplength=300)
        self.info.pack(pady=(0, 8))

        ctk.CTkLabel(right, text="Size", text_color=MUTED, font=ctk.CTkFont(size=12), anchor="w").pack(
            fill="x", padx=16)
        self.size_bar = ctk.CTkSegmentedButton(right, values=list(SIZES), height=44,
                                               font=ctk.CTkFont(size=12))
        self.size_bar.set("Large\n(1024 px)")
        self.size_bar.pack(fill="x", padx=16, pady=(2, 10))

        btns = ctk.CTkFrame(right, fg_color="transparent")
        btns.pack(fill="x", padx=16, pady=(0, 16))
        for i, (label, cmd) in enumerate((("Save PNG", self.save_png), ("Save SVG", self.save_svg),
                                          ("Copy", self.copy))):
            btns.grid_columnconfigure(i, weight=1)
            ctk.CTkButton(btns, text=label, height=36, command=cmd).grid(row=0, column=i, sticky="ew",
                                                                         padx=3)

    def _build_status(self):
        self.status = ctk.CTkLabel(self, text="Ready", anchor="w", text_color=MUTED,
                                   font=ctk.CTkFont(size=12))
        self.status.pack(anchor="w", padx=18, pady=(0, 8))

    def _fit_window(self):
        """Size the window so the tallest tab fits without scrolling."""
        shown = self.current_tab
        tallest = 0
        for tab in TABS:
            self._switch_tab(tab, redraw=False)
            self.update_idletasks()
            tallest = max(tallest, self.left_inner.winfo_reqheight())
        self._switch_tab(shown, redraw=False)
        self.update_idletasks()
        chrome = self.winfo_reqheight() - self.left_inner.master.winfo_reqheight()
        width = self.left_inner.master.winfo_reqwidth() + self.right_inner.winfo_reqwidth() + 120
        height = tallest + 24 + chrome + 8
        self.minsize(width, height)
        self.geometry(f"{max(width, 1000)}x{height}")

    # ---------- state ----------

    def _switch_tab(self, tab, redraw=True):
        self.forms[self.current_tab][0].pack_forget()
        self.current_tab = tab
        self.forms[tab][0].pack(fill="x")
        if redraw:
            self.render()

    def payload(self) -> str:
        f = {k: v.get() for k, v in self.forms[self.current_tab][1].items()}
        t = self.current_tab
        if t == "Text / URL":
            return core.build_text(f["v"])
        if t == "Wi-Fi":
            return core.build_wifi(f["ssid"], f["pw"], f["sec"])
        if t == "Contact":
            return core.build_vcard(f["name"], f["phone"], f["email"], f["org"], f["url"])
        if t == "Email":
            return core.build_email(f["to"], f["subject"], f["body"])
        return core.build_sms(f["phone"], f["msg"])

    def ec(self) -> str:
        return EC_OPTIONS[self.ec_var.get()]

    def export_size(self) -> int:
        return SIZES[self.size_bar.get()]

    def set_status(self, text):
        self.status.configure(text=text)

    # ---------- rendering ----------

    def schedule_render(self):
        if self._pending:
            self.after_cancel(self._pending)
        self._pending = self.after(150, self.render)

    def _show(self, img, dark_img=None):
        self._preview_img.configure(light_image=img, dark_image=dark_img or img)

    def render(self):
        self._pending = None
        payload = self.payload()
        if not payload:
            self._show(self._blank, self._blank_dark)
            self.info.configure(text="Type something to make a code", text_color=MUTED)
            return
        try:
            img = core.make_png(payload, self.fg, self.bg, self.ec(), size=PREVIEW * 2, logo=self.logo)
            version = core.version_of(core.make_matrix(payload, self.ec()))
        except core.PayloadTooLong:
            self._show(self._blank, self._blank_dark)
            self.info.configure(text="Too much text for one code. Shorten it, or lower error correction.",
                                text_color=("#b3261e", "#f2b8b5"))
            return
        self._show(img)
        info = f"Version {version} · {len(payload)} characters"
        color = MUTED
        if core.contrast_ratio(self.fg, self.bg) < 3:
            info += "\nColors are too close. Some phones may not scan this."
            color = ("#b3261e", "#f2b8b5")
        self.info.configure(text=info, text_color=color)

    # ---------- colors ----------

    def _paint_swatches(self):
        for btn, c in ((self.fg_btn, self.fg), (self.bg_btn, self.bg)):
            btn.configure(fg_color=c, hover_color=c)

    def _pick_color(self, which):
        current = self.fg if which == "fg" else self.bg
        _rgb, hex_color = colorchooser.askcolor(color=current, parent=self,
                                                title="Code color" if which == "fg" else "Background color")
        if not hex_color:
            return
        setattr(self, which, hex_color)
        self._paint_swatches()
        self.render()

    def _reset_colors(self):
        self.fg, self.bg = "#111111", "#ffffff"
        self._paint_swatches()
        self.render()

    # ---------- logo ----------

    def _choose_logo(self):
        path = filedialog.askopenfilename(parent=self, title="Choose logo image",
                                          filetypes=[("Images", "*.png *.jpg *.jpeg *.gif *.bmp *.webp"),
                                                     ("All files", "*.*")])
        if not path:
            return
        try:
            with Image.open(path) as im:
                self.logo = im.convert("RGBA")
        except OSError:
            self.set_status("Couldn't open that image. Try a PNG or JPG.")
            return
        if self.logo_name == "":
            self.ec_before_logo = self.ec_var.get()
        self.logo_name = os.path.basename(path)
        self.ec_var.set("High (30%)")
        self.ec_menu.configure(state="disabled")
        self.ec_note.configure(text=EC_LOCK_NOTE)
        self.logo_btn.configure(text=self.logo_name)
        self.logo_rm.pack(side="left", padx=(6, 0))
        self.set_status("Logo added. Error correction locked at High (30%).")
        self.render()

    def _remove_logo(self):
        self.logo = None
        self.logo_name = ""
        self.ec_menu.configure(state="normal")
        self.ec_var.set(self.ec_before_logo)
        self.ec_note.configure(text="")
        self.logo_btn.configure(text="Choose logo image…")
        self.logo_rm.pack_forget()
        self.set_status("Logo removed. Error correction unlocked.")
        self.render()

    # ---------- export ----------

    def _ready(self) -> str | None:
        payload = self.payload()
        if not payload:
            self.set_status("Nothing to export yet. Fill in the form first.")
            return None
        return payload

    def save_png(self):
        payload = self._ready()
        if not payload:
            return
        path = filedialog.asksaveasfilename(parent=self, defaultextension=".png", initialfile="qr-code.png",
                                            filetypes=[("PNG image", "*.png")])
        if not path:
            return
        try:
            core.make_png(payload, self.fg, self.bg, self.ec(), self.export_size(), self.logo).save(path)
            self.set_status(f"Saved to {path}")
        except (OSError, core.PayloadTooLong) as exc:
            self.set_status(f"Couldn't save: {exc}")

    def save_svg(self):
        payload = self._ready()
        if not payload:
            return
        path = filedialog.asksaveasfilename(parent=self, defaultextension=".svg", initialfile="qr-code.svg",
                                            filetypes=[("SVG image", "*.svg")])
        if not path:
            return
        try:
            svg = core.make_svg(payload, self.fg, self.bg, self.ec(), self.export_size(), self.logo)
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(svg)
            self.set_status(f"Saved to {path}")
        except (OSError, core.PayloadTooLong) as exc:
            self.set_status(f"Couldn't save: {exc}")

    def copy(self):
        payload = self._ready()
        if not payload:
            return
        try:
            copy_image_to_clipboard(
                core.make_png(payload, self.fg, self.bg, self.ec(), self.export_size(), self.logo))
            self.set_status("Copied. Paste it anywhere.")
        except (OSError, core.PayloadTooLong) as exc:
            self.set_status(f"Couldn't copy: {exc}")


if __name__ == "__main__":
    App().mainloop()
