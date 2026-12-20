//! QR code building logic, kept free of any UI. A port of legacy/python-app/qr_core.py: the same payloads,
//! the same quiet zone, logo size and trim rules, so the codes match the Python app and the website.

use base64::Engine;
use image::{imageops, DynamicImage, ImageReader, Rgb, RgbImage, RgbaImage};
use qrcode::bits::Bits;
use qrcode::{EcLevel, QrCode, Version};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

pub const QUIET_ZONE: usize = 4; // modules of blank border required by the QR spec
pub const LOGO_RATIO: f64 = 0.22; // logo width as a share of the code width
pub const TRIM_TOLERANCE: i32 = 24; // how far (per channel) a pixel may differ from the corner and still count as margin
pub const EC_LEVELS: [&str; 4] = ["L", "M", "Q", "H"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadTooLong;

impl std::fmt::Display for PayloadTooLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Data too long")
    }
}
impl std::error::Error for PayloadTooLong {}

// ---------- payload builders ----------

fn esc_wifi(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(ch, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub fn build_text(text: &str) -> String {
    text.to_string()
}

pub fn build_wifi(ssid: &str, password: &str, security: &str, hidden: bool) -> String {
    if ssid.is_empty() {
        return String::new();
    }
    let sec = if security == "None" { "nopass" } else { security };
    let mut parts = vec![format!("WIFI:T:{sec}"), format!("S:{}", esc_wifi(ssid))];
    if sec != "nopass" {
        parts.push(format!("P:{}", esc_wifi(password)));
    }
    if hidden {
        parts.push("H:true".into());
    }
    parts.join(";") + ";;"
}

pub(crate) fn esc_vcard(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(',', "\\,")
        .replace(';', "\\;")
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\\n")
}

/// Phone, email and URL go into the card as they are: a pasted line break would start a new field.
fn one_line(value: &str) -> String {
    value.chars().filter(|c| !matches!(c, '\r' | '\n')).collect()
}

pub fn build_vcard(name: &str, phone: &str, email: &str, org: &str, url: &str) -> String {
    if [name, phone, email, org, url].iter().all(|s| s.is_empty()) {
        return String::new();
    }
    let mut lines = vec![
        "BEGIN:VCARD".to_string(),
        "VERSION:3.0".to_string(),
        format!("FN:{}", esc_vcard(name)),
        format!("N:{};;;;", esc_vcard(name)),
    ];
    if !org.is_empty() {
        lines.push(format!("ORG:{}", esc_vcard(org)));
    }
    if !phone.is_empty() {
        lines.push(format!("TEL:{}", one_line(phone)));
    }
    if !email.is_empty() {
        lines.push(format!("EMAIL:{}", one_line(email)));
    }
    if !url.is_empty() {
        lines.push(format!("URL:{}", one_line(url)));
    }
    lines.push("END:VCARD".into());
    lines.join("\n")
}

/// Percent-encode like Python's urllib.parse.quote (safe characters: letters, digits, `_.-~/`).
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~' | b'/') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

pub fn build_email(to: &str, subject: &str, body: &str) -> String {
    if to.is_empty() {
        return String::new();
    }
    let mut query = Vec::new();
    if !subject.is_empty() {
        query.push(format!("subject={}", quote(subject)));
    }
    if !body.is_empty() {
        query.push(format!("body={}", quote(body)));
    }
    let mut out = format!("mailto:{to}");
    if !query.is_empty() {
        out.push('?');
        out.push_str(&query.join("&"));
    }
    out
}

pub fn build_sms(phone: &str, message: &str) -> String {
    if phone.is_empty() {
        return String::new();
    }
    format!("SMSTO:{phone}:{message}")
}

/// Trims Unicode whitespace and U+FEFF (a byte-order mark left by some pastes) at both ends.
/// Must match `trimField` in website/qr.js; tests/payload-vectors.json checks both.
pub(crate) fn strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// Build the QR text for a form type (an id from `payload::KINDS`: 'text', 'wifi', 'contact', 'email',
/// 'sms', 'location', 'event'). Fields marked `raw` in the schema are kept as typed; the others are
/// trimmed. "" means the form isn't filled in enough yet; Err is a message for the user.
pub fn build_payload(kind: &str, f: &HashMap<String, String>) -> Result<String, String> {
    Ok(crate::payload::Payload::from_fields(kind, f)?.map(|p| p.encode()).unwrap_or_default())
}

// ---------- matrix ----------

pub fn ec_level(ec: &str) -> EcLevel {
    match ec {
        "L" => EcLevel::L,
        "Q" => EcLevel::Q,
        "H" => EcLevel::H,
        _ => EcLevel::M,
    }
}

/// The module grid (no quiet zone): `matrix[row][col]`, true = dark.
pub struct Matrix {
    pub size: usize,
    pub dark: Vec<bool>,
}

impl Matrix {
    #[inline]
    pub fn get(&self, r: usize, c: usize) -> bool {
        self.dark[r * self.size + c]
    }
}

pub fn make_matrix(payload: &str, ec: &str) -> Result<Matrix, PayloadTooLong> {
    let level = ec_level(ec);
    let code = if payload.is_ascii() {
        // Automatic segments: digits and A-Z go in the denser numeric/alphanumeric modes.
        QrCode::with_error_correction_level(payload.as_bytes(), level).map_err(|_| PayloadTooLong)?
    } else {
        // All UTF-8 bytes, like the website. The automatic split would store some UTF-8 byte pairs
        // (in Japanese text, e.g. "日本語") as Shift JIS kanji, which phones then show as other characters.
        utf8_byte_code(payload, level)?
    };
    if !matches!(code.version(), Version::Normal(_)) {
        return Err(PayloadTooLong);
    }
    let size = code.width();
    let dark = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    Ok(Matrix { size, dark })
}

/// The smallest code holding `payload` as one byte-mode segment.
fn utf8_byte_code(payload: &str, level: EcLevel) -> Result<QrCode, PayloadTooLong> {
    for v in 1..=40 {
        let mut bits = Bits::new(Version::Normal(v));
        if bits.push_byte_data(payload.as_bytes()).is_ok() && bits.push_terminator(level).is_ok() {
            return QrCode::with_bits(bits, level).map_err(|_| PayloadTooLong);
        }
    }
    Err(PayloadTooLong)
}

pub fn version_of(m: &Matrix) -> usize {
    (m.size - 17) / 4
}

// ---------- colors ----------

/// "#rrggbb" -> (r, g, b). The caller validates first (see `valid_color`).
pub fn rgb(hex: &str) -> [u8; 3] {
    let h = hex.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    [p(0), p(2), p(4)]
}

/// The value if it is exactly "#rrggbb", otherwise the default (legacy/python-app/app.py `_color`).
pub fn valid_color<'a>(value: &'a str, default: &'a str) -> &'a str {
    let ok = value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit());
    if ok {
        value
    } else {
        default
    }
}

pub fn contrast_ratio(fg: &str, bg: &str) -> f64 {
    fn lum(c: &str) -> f64 {
        let ch = |v: u8| {
            let v = v as f64 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let [r, g, b] = rgb(c);
        0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    }
    let (a, b) = (lum(fg), lum(bg));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

// ---------- logo ----------

/// Open an image file, applying the photo's rotation flag as browsers (and the website) do.
pub fn load_logo(path: &Path) -> Result<RgbaImage, String> {
    let open = || -> Result<RgbaImage, Box<dyn std::error::Error>> {
        // Cap the size so a huge or booby-trapped image can't eat all memory (a logo needs far less).
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(12_000);
        limits.max_image_height = Some(12_000);
        limits.max_alloc = Some(256 << 20);
        let mut reader = ImageReader::open(path)?.with_guessed_format()?;
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        let orientation = image::ImageDecoder::orientation(&mut decoder)?;
        let mut img = DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        Ok(img.into_rgba8())
    };
    open().map_err(|_| "Couldn't open that image. Try a PNG or JPG.".to_string())
}

/// Cut away empty margins so the visible artwork fills the logo box. Margin is anything (nearly)
/// transparent, or (nearly) the colour of the top-left corner when that corner is opaque.
pub fn trim_logo(logo: &RgbaImage) -> RgbaImage {
    let (w, h) = logo.dimensions();
    if w == 0 || h == 0 {
        return logo.clone();
    }
    let corner = logo.get_pixel(0, 0).0;
    let use_corner = corner[3] > 16;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0u32, 0u32);
    let mut any = false;
    for (x, y, p) in logo.enumerate_pixels() {
        let px = p.0;
        let mut keep = px[3] > 16;
        if keep && use_corner {
            keep = (0..3).any(|i| (px[i] as i32 - corner[i] as i32).abs() > TRIM_TOLERANCE);
        }
        if keep {
            any = true;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if !any {
        return logo.clone();
    }
    imageops::crop_imm(logo, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

fn resize_rgba(img: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    imageops::resize(img, w.max(1), h.max(1), imageops::FilterType::Lanczos3)
}

/// Draw `src` over an opaque pixel (straight alpha, like PIL's alpha_composite onto an opaque plate).
#[inline]
fn over(dst: [u8; 3], src: [u8; 4]) -> [u8; 3] {
    let a = src[3] as u32;
    let mut out = [0u8; 3];
    for i in 0..3 {
        out[i] = ((src[i] as u32 * a + dst[i] as u32 * (255 - a) + 127) / 255) as u8;
    }
    out
}

fn paste_logo(img: &mut RgbImage, logo: &RgbaImage, bg: [u8; 3]) {
    let size = img.width();
    let target = (size as f64 * LOGO_RATIO) as u32;
    let lg = trim_logo(logo);
    // Scale to the target box whether the logo is bigger or smaller, so the logo takes the same
    // share of the code at every size and matches the preview and the SVG.
    let scale = target as f64 / lg.width().max(lg.height()) as f64;
    let lw = ((lg.width() as f64 * scale).round() as u32).max(1);
    let lh = ((lg.height() as f64 * scale).round() as u32).max(1);
    let lg = resize_rgba(&lg, lw, lh);
    let pad = 2.max(target / 10);
    let (pw, ph) = (lw + 2 * pad, lh + 2 * pad);
    let ox = size.saturating_sub(pw) / 2;
    let oy = size.saturating_sub(ph) / 2;
    for y in 0..ph {
        for x in 0..pw {
            let (tx, ty) = (ox + x, oy + y);
            if tx >= size || ty >= img.height() {
                continue;
            }
            let mut px = bg;
            if x >= pad && y >= pad && x - pad < lw && y - pad < lh {
                px = over(bg, lg.get_pixel(x - pad, y - pad).0);
            }
            img.put_pixel(tx, ty, Rgb(px));
        }
    }
}

// ---------- rendering ----------

pub struct Style<'a> {
    pub fg: &'a str,
    pub bg: &'a str,
    pub ec: &'a str,
    pub size: u32,
    pub logo: Option<&'a RgbaImage>,
}

pub fn make_png(payload: &str, s: &Style) -> Result<RgbImage, PayloadTooLong> {
    let m = make_matrix(payload, s.ec)?;
    let n = m.size + 2 * QUIET_ZONE;
    let size = s.size.max(1) as usize;
    let boxpx = (size / n).max(1);
    let src = n * boxpx; // the Python app draws n*box pixels, then scales to `size` with NEAREST
    let (fg, bg) = (rgb(s.fg), rgb(s.bg));
    // For each output column/row, which module it falls in (PIL NEAREST samples the pixel centre).
    let index: Vec<Option<usize>> = (0..size)
        .map(|x| {
            let sp = (((x as f64 + 0.5) * src as f64 / size as f64) as usize).min(src - 1);
            let module = sp / boxpx;
            (QUIET_ZONE..QUIET_ZONE + m.size).contains(&module).then(|| module - QUIET_ZONE)
        })
        .collect();
    let mut img = RgbImage::from_pixel(size as u32, size as u32, Rgb(bg));
    for (y, row) in index.iter().enumerate() {
        let Some(r) = *row else { continue };
        for (x, col) in index.iter().enumerate() {
            if let Some(c) = *col {
                if m.get(r, c) {
                    img.put_pixel(x as u32, y as u32, Rgb(fg));
                }
            }
        }
    }
    if let Some(logo) = s.logo {
        paste_logo(&mut img, logo, bg);
    }
    Ok(img)
}

pub fn make_svg(payload: &str, s: &Style) -> Result<String, PayloadTooLong> {
    let m = make_matrix(payload, s.ec)?;
    let size = m.size;
    let n = size + 2 * QUIET_ZONE;
    let mut path = String::new();
    for r in 0..size {
        let mut c = 0;
        while c < size {
            if m.get(r, c) {
                let start = c;
                while c < size && m.get(r, c) {
                    c += 1;
                }
                let len = c - start;
                let _ = write!(path, "M{} {}h{len}v1h-{len}z", start + QUIET_ZONE, r + QUIET_ZONE);
            } else {
                c += 1;
            }
        }
    }
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n} {n}" width="{sz}" height="{sz}" shape-rendering="crispEdges"><rect width="{n}" height="{n}" fill="{bg}"/><path fill="{fg}" d="{path}"/>"#,
        sz = s.size,
        bg = s.bg,
        fg = s.fg
    );
    if let Some(logo) = s.logo {
        let target = n as f64 * LOGO_RATIO; // same share of the full image as the PNG
        let mut lg = trim_logo(logo);
        if lg.width() > 512 || lg.height() > 512 {
            let k = 512.0 / lg.width().max(lg.height()) as f64;
            let (w, h) = ((lg.width() as f64 * k).round() as u32, (lg.height() as f64 * k).round() as u32);
            lg = resize_rgba(&lg, w, h);
        }
        let mut w = target;
        let mut h = target * lg.height() as f64 / lg.width() as f64;
        if h > target {
            h = target;
            w = target * lg.width() as f64 / lg.height() as f64;
        }
        let pad = target / 10.0;
        let (x, y) = ((n as f64 - w) / 2.0, (n as f64 - h) / 2.0);
        let mut png = Vec::new();
        DynamicImage::ImageRgba8(lg)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("PNG encode into memory");
        let data = base64::engine::general_purpose::STANDARD.encode(png);
        let _ = write!(
            out,
            r#"<rect x="{:.3}" y="{:.3}" width="{:.3}" height="{:.3}" fill="{}"/><image x="{x:.3}" y="{y:.3}" width="{w:.3}" height="{h:.3}" href="data:image/png;base64,{data}"/>"#,
            x - pad,
            y - pad,
            w + 2.0 * pad,
            h + 2.0 * pad,
            s.bg
        );
    }
    out.push_str("</svg>");
    Ok(out)
}

/// Encode an RGB image as PNG bytes.
pub fn png_bytes(img: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .expect("PNG encode into memory");
    out
}
