"""QR code building logic, kept free of any UI so it can be reused."""

from __future__ import annotations

import base64
import io
from urllib.parse import quote

import qrcode
from qrcode.constants import ERROR_CORRECT_H, ERROR_CORRECT_L, ERROR_CORRECT_M, ERROR_CORRECT_Q
from PIL import Image

EC_LEVELS = {"L": ERROR_CORRECT_L, "M": ERROR_CORRECT_M, "Q": ERROR_CORRECT_Q, "H": ERROR_CORRECT_H}
QUIET_ZONE = 4          # modules of blank border required by the QR spec
LOGO_RATIO = 0.22       # logo width as a share of the code width


class PayloadTooLong(ValueError):
    """Raised when the data does not fit in the largest QR code."""


# ---------- payload builders ----------

def _esc_wifi(value: str) -> str:
    for ch in ("\\", ";", ",", ":", '"'):
        value = value.replace(ch, "\\" + ch)
    return value


def build_text(text: str) -> str:
    return text


def build_wifi(ssid: str, password: str, security: str = "WPA", hidden: bool = False) -> str:
    if not ssid:
        return ""
    sec = "nopass" if security == "None" else security
    parts = [f"WIFI:T:{sec}", f"S:{_esc_wifi(ssid)}"]
    if sec != "nopass":
        parts.append(f"P:{_esc_wifi(password)}")
    if hidden:
        parts.append("H:true")
    return ";".join(parts) + ";;"


def _esc_vcard(value: str) -> str:
    return value.replace("\\", "\\\\").replace(",", "\\,").replace(";", "\\;").replace("\n", "\\n")


def build_vcard(name: str, phone: str = "", email: str = "", org: str = "", url: str = "") -> str:
    if not any((name, phone, email, org, url)):
        return ""
    lines = ["BEGIN:VCARD", "VERSION:3.0", f"FN:{_esc_vcard(name)}", f"N:{_esc_vcard(name)};;;;"]
    if org:
        lines.append(f"ORG:{_esc_vcard(org)}")
    if phone:
        lines.append(f"TEL:{phone}")
    if email:
        lines.append(f"EMAIL:{email}")
    if url:
        lines.append(f"URL:{url}")
    lines.append("END:VCARD")
    return "\n".join(lines)


def build_email(to: str, subject: str = "", body: str = "") -> str:
    if not to:
        return ""
    query = []
    if subject:
        query.append("subject=" + quote(subject))
    if body:
        query.append("body=" + quote(body))
    return f"mailto:{to}" + ("?" + "&".join(query) if query else "")


def build_sms(phone: str, message: str = "") -> str:
    if not phone:
        return ""
    return f"SMSTO:{phone}:{message}"


def build_payload(kind: str, f: dict) -> str:
    """Build the QR text for a form type ('text', 'wifi', 'contact', 'email', 'sms')."""
    g = lambda k: (f.get(k) or "").strip() if k not in ("v", "body", "msg", "pw") else (f.get(k) or "")
    if kind == "text":
        return build_text(g("v"))
    if kind == "wifi":
        return build_wifi(g("ssid"), g("pw"), g("sec") or "WPA")
    if kind == "contact":
        return build_vcard(g("name"), g("phone"), g("email"), g("org"), g("url"))
    if kind == "email":
        return build_email(g("to"), g("subject"), g("body"))
    if kind == "sms":
        return build_sms(g("phone"), g("msg"))
    raise ValueError(f"Unknown type: {kind}")


# ---------- matrix ----------

def make_matrix(payload: str, ec: str = "M") -> list[list[bool]]:
    """Return the module grid (no quiet zone). Raises PayloadTooLong."""
    qr = qrcode.QRCode(error_correction=EC_LEVELS[ec], border=0)
    qr.add_data(payload)
    try:
        qr.make(fit=True)
    except (qrcode.exceptions.DataOverflowError, ValueError) as exc:
        raise PayloadTooLong(str(exc)) from exc
    if qr.version > 40:
        raise PayloadTooLong("Data too long")
    return qr.get_matrix()


def version_of(matrix: list[list[bool]]) -> int:
    return (len(matrix) - 17) // 4


# ---------- colors ----------

def _rgb(hex_color: str) -> tuple[int, int, int]:
    h = hex_color.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def contrast_ratio(fg: str, bg: str) -> float:
    def lum(c):
        def ch(v):
            v /= 255
            return v / 12.92 if v <= 0.03928 else ((v + 0.055) / 1.055) ** 2.4
        r, g, b = _rgb(c)
        return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    a, b = lum(fg), lum(bg)
    return (max(a, b) + 0.05) / (min(a, b) + 0.05)


# ---------- rendering ----------

def make_png(payload: str, fg: str = "#000000", bg: str = "#ffffff", ec: str = "M",
             size: int = 1024, logo: Image.Image | None = None) -> Image.Image:
    matrix = make_matrix(payload, ec)
    n = len(matrix) + 2 * QUIET_ZONE
    box = max(1, size // n)
    img = Image.new("RGB", (n * box, n * box), _rgb(bg))
    dark = Image.new("RGB", (box, box), _rgb(fg))
    for r, row in enumerate(matrix):
        for c, on in enumerate(row):
            if on:
                img.paste(dark, ((c + QUIET_ZONE) * box, (r + QUIET_ZONE) * box))
    img = img.resize((size, size), Image.NEAREST)
    if logo is not None:
        _paste_logo(img, logo, bg)
    return img


TRIM_TOLERANCE = 24  # how far (per channel) a pixel may differ from the corner colour and still count as margin


def trim_logo(logo: Image.Image) -> Image.Image:
    """Cut away empty margins so the visible artwork fills the logo box.

    Margin is anything (nearly) transparent, or (nearly) the colour of the
    top-left corner when that corner is opaque, e.g. a white JPG background.
    """
    lg = logo.convert("RGBA")
    alpha = lg.getchannel("A")
    keep = alpha.point(lambda a: 255 if a > 16 else 0)
    corner = lg.getpixel((0, 0))
    if corner[3] > 16:
        bands = [b.point(lambda v, c=c: 255 if abs(v - c) > TRIM_TOLERANCE else 0)
                 for b, c in zip(lg.convert("RGB").split(), corner[:3])]
        differs = Image.merge("RGB", bands).convert("L").point(lambda v: 255 if v else 0)
        keep = Image.composite(differs, keep, keep)  # opaque pixels must also differ from the corner
    box = keep.getbbox()
    return lg.crop(box) if box else lg


def _paste_logo(img: Image.Image, logo: Image.Image, bg: str) -> None:
    size = img.width
    target = int(size * LOGO_RATIO)
    lg = trim_logo(logo)
    # Scale to the target box whether the logo is bigger or smaller (thumbnail() only shrinks), so the
    # logo takes the same share of the code at every size and matches the preview and the SVG.
    scale = target / max(lg.width, lg.height)
    lg = lg.resize((max(1, round(lg.width * scale)), max(1, round(lg.height * scale))), Image.LANCZOS)
    pad = max(2, target // 10)
    plate = Image.new("RGBA", (lg.width + 2 * pad, lg.height + 2 * pad), _rgb(bg) + (255,))
    plate.alpha_composite(lg, (pad, pad))
    img.paste(plate, ((size - plate.width) // 2, (size - plate.height) // 2), plate)


def make_svg(payload: str, fg: str = "#000000", bg: str = "#ffffff", ec: str = "M",
             size: int = 1024, logo: Image.Image | None = None) -> str:
    matrix = make_matrix(payload, ec)
    m = len(matrix)
    n = m + 2 * QUIET_ZONE
    path = []
    for r, row in enumerate(matrix):
        c = 0
        while c < m:
            if row[c]:
                start = c
                while c < m and row[c]:
                    c += 1
                path.append(f"M{start + QUIET_ZONE} {r + QUIET_ZONE}h{c - start}v1h-{c - start}z")
            else:
                c += 1
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n} {n}" width="{size}" height="{size}" shape-rendering="crispEdges">',
        f'<rect width="{n}" height="{n}" fill="{bg}"/>',
        f'<path fill="{fg}" d="{"".join(path)}"/>',
    ]
    if logo is not None:
        target = n * LOGO_RATIO  # same share of the full image as the PNG
        lg = trim_logo(logo)
        lg.thumbnail((512, 512), Image.LANCZOS)
        w = target
        h = target * lg.height / lg.width
        if h > target:
            h, w = target, target * lg.width / lg.height
        pad = target / 10
        x, y = (n - w) / 2, (n - h) / 2
        buf = io.BytesIO()
        lg.save(buf, "PNG")
        data = base64.b64encode(buf.getvalue()).decode()
        parts.append(f'<rect x="{x - pad:.3f}" y="{y - pad:.3f}" width="{w + 2 * pad:.3f}" height="{h + 2 * pad:.3f}" fill="{bg}"/>')
        parts.append(f'<image x="{x:.3f}" y="{y:.3f}" width="{w:.3f}" height="{h:.3f}" href="data:image/png;base64,{data}"/>')
    parts.append("</svg>")
    return "".join(parts)
