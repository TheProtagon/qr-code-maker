// QR building logic for the website: a port of legacy/python-app/qr_core.py, kept free of any UI.
// Uses qrcode-generator (vendor/qrcode.js) for the module matrix; everything runs in the browser.
(function (root) {
  "use strict";

  const QUIET_ZONE = 4;     // modules of blank border required by the QR spec
  const LOGO_RATIO = 0.22;  // logo width as a share of the code width
  const LOGO_SVG_MAX = 512; // logo pixels embedded in SVG files

  // Text is encoded as UTF-8 bytes, like the Python app.
  qrcode.stringToBytes = qrcode.stringToBytesFuncs["UTF-8"];

  class PayloadTooLong extends Error {}

  // ---------- payload builders ----------

  const escWifi = v => v.replace(/[\\;,:"]/g, c => "\\" + c);
  const escVcard = v => v.replace(/\r\n?/g, "\n").replace(/[\\,;\n]/g, c => (c === "\n" ? "\\n" : "\\" + c));
  // Phone, email and URL go in as typed: a pasted line break would start a new vCard field.
  const oneLine = v => v.replace(/[\r\n]/g, "");
  // Same output as Python's urllib.parse.quote (keeps "/", encodes !'()*).
  const quote = v => encodeURIComponent(v)
    .replace(/[!'()*]/g, c => "%" + c.charCodeAt(0).toString(16).toUpperCase())
    .replace(/%2F/g, "/");

  function buildWifi(ssid, password, security = "WPA", hidden = false) {
    if (!ssid) return "";
    const sec = security === "None" ? "nopass" : security;
    const parts = [`WIFI:T:${sec}`, `S:${escWifi(ssid)}`];
    if (sec !== "nopass") parts.push(`P:${escWifi(password)}`);
    if (hidden) parts.push("H:true");
    return parts.join(";") + ";;";
  }

  function buildVcard(name, phone = "", email = "", org = "", url = "") {
    if (![name, phone, email, org, url].some(Boolean)) return "";
    const lines = ["BEGIN:VCARD", "VERSION:3.0", `FN:${escVcard(name)}`, `N:${escVcard(name)};;;;`];
    if (org) lines.push(`ORG:${escVcard(org)}`);
    if (phone) lines.push(`TEL:${oneLine(phone)}`);
    if (email) lines.push(`EMAIL:${oneLine(email)}`);
    if (url) lines.push(`URL:${oneLine(url)}`);
    lines.push("END:VCARD");
    return lines.join("\n");
  }

  function buildEmail(to, subject = "", body = "") {
    if (!to) return "";
    const query = [];
    if (subject) query.push("subject=" + quote(subject));
    if (body) query.push("body=" + quote(body));
    return `mailto:${to}` + (query.length ? "?" + query.join("&") : "");
  }

  function buildSms(phone, message = "") {
    return phone ? `SMSTO:${phone}:${message}` : "";
  }

  function buildLocation(lat, lon, name = "") {
    // The ?q= form makes map apps show the name as the pin's label.
    return name ? `geo:${lat},${lon}?q=${lat},${lon}(${quote(name)})` : `geo:${lat},${lon}`;
  }

  /** start/end: results of parseWhen; end may be null. */
  function buildEvent(title, start, end = null, place = "") {
    const lines = ["BEGIN:VEVENT"];
    if (title) lines.push(`SUMMARY:${escVcard(title)}`);
    lines.push("DTSTART" + start.ical);
    if (end) lines.push("DTEND" + end.ical);
    if (place) lines.push(`LOCATION:${escVcard(place)}`);
    lines.push("END:VEVENT");
    return lines.join("\n");
  }

  const pad = (n, w = 2) => String(n).padStart(w, "0");
  const daysIn = (y, m) => (m === 2 ? ((y % 4 === 0 && y % 100 !== 0) || y % 400 === 0 ? 29 : 28)
                                    : [4, 6, 9, 11].includes(m) ? 30 : 31);

  /** "YYYY-MM-DD", "YYYY-MM-DD HH:MM" or with "T", optionally ":SS" -> { time, key, ical } or null. */
  function parseWhen(text) {
    const m = /^(\d{4})-(\d{2})-(\d{2})(?:[ T](\d{2}):(\d{2})(?::(\d{2}))?)?$/.exec(text);
    if (!m) return null;
    const [y, mo, d] = [+m[1], +m[2], +m[3]];
    if (mo < 1 || mo > 12 || d < 1 || d > daysIn(y, mo)) return null;
    const date = `${pad(y, 4)}${pad(mo)}${pad(d)}`;
    if (m[4] === undefined) return { time: false, key: date + "000000", ical: `;VALUE=DATE:${date}` };
    const [h, mi, s] = [+m[4], +m[5], +(m[6] || 0)];
    if (h > 23 || mi > 59 || s > 59) return null;
    const t = `${pad(h)}${pad(mi)}${pad(s)}`;
    return { time: true, key: date + t, ical: `:${date}T${t}` };
  }

  /** A plain decimal ("-33.8688") within ±limit, returned as typed; else null. */
  const coordinate = (text, limit) =>
    (/^-?\d{1,3}(\.\d+)?$/.test(text) && Math.abs(Number(text)) <= limit ? text : null);

  // ---------- the form schema ----------
  // Both UIs build their tabs and forms from this. desktop/src/payload.rs has the same schema;
  // tests/payload-kinds.json pins both. Field: key, label, input (line, multiline, password, choice),
  // placeholder, raw (kept as typed), pair (shares a row with the next), rows, choices [value, label], hint.
  const field = (key, label, placeholder = "", hint = "", more = {}) =>
    ({ key, label, input: "line", placeholder, raw: false, pair: false, rows: 0, choices: [], hint, ...more });
  const multiline = (key, label, placeholder, rows) => field(key, label, placeholder, "", { input: "multiline", raw: true, rows });
  const paired = f => ({ ...f, pair: true });

  const KINDS = [
    { id: "text", label: "Text / URL", fields: [multiline("v", "Text or link", "https://example.com", 3)] },
    { id: "wifi", label: "Wi-Fi", fields: [
      field("ssid", "Network name", "HomeWiFi"),
      field("pw", "Password", "", "", { input: "password", raw: true }),
      field("sec", "Security", "", "", { input: "choice", choices: [["WPA", "WPA"], ["WEP", "WEP"], ["None", "None (open)"]] }),
    ] },
    { id: "contact", label: "Contact", fields: [
      paired(field("name", "Name", "Alex Kim")), field("org", "Company", "Acme"),
      paired(field("phone", "Phone", "+1 555 0100", "tel")), field("email", "Email", "alex@example.com", "email"),
      field("url", "Website", "https://example.com", "url"),
    ] },
    { id: "email", label: "Email", fields: [
      field("to", "To", "hello@example.com", "email"), field("subject", "Subject", "Hi"), multiline("body", "Message", "", 2),
    ] },
    { id: "sms", label: "SMS", fields: [field("phone", "Phone", "+1 555 0100", "tel"), multiline("msg", "Message", "On my way", 2)] },
    { id: "location", label: "Location", fields: [
      paired(field("lat", "Latitude", "52.3731", "decimal")), field("lon", "Longitude", "4.8922", "decimal"),
      field("name", "Place name (optional)", "Dam Square"),
    ] },
    { id: "event", label: "Event", fields: [
      field("title", "Title", "Team dinner"),
      paired(field("start", "Starts", "2026-12-24 18:00", "datetime")), field("end", "Ends (optional)", "2026-12-24 21:00", "datetime"),
      field("place", "Location (optional)", "Café Central"),
    ] },
  ];

  /** Bad form input; the message is for the user and matches the desktop app's word for word. */
  class InvalidInput extends Error {}

  const ERR = {
    lat: "Latitude must be a number from -90 to 90.",
    lon: "Longitude must be a number from -180 to 180.",
    start: "Start: use YYYY-MM-DD or YYYY-MM-DD HH:MM.",
    end: "End: use YYYY-MM-DD or YYYY-MM-DD HH:MM.",
    mixed: "Start and end must both have a time, or both be dates only.",
    order: "The event ends before it starts.",
  };

  // String.trim() plus U+0085 (next line), which Rust counts as whitespace and JS does not.
  // Must match strip() in desktop/src/core.rs; tests/payload-vectors.json checks both.
  const trimField = v => v.replace(/^[\s\u0085]+|[\s\u0085]+$/g, "");

  /**
   * Build the QR text for a form type (a KINDS id). Fields marked raw are kept as typed, the others
   * trimmed. "" means the form isn't filled in enough yet; bad input throws InvalidInput.
   */
  function buildPayload(kind, f = {}) {
    const spec = KINDS.find(k => k.id === kind);
    if (!spec) throw new InvalidInput("Unknown type: " + kind);
    const unknown = Object.keys(f).filter(k => !spec.fields.some(x => x.key === k)).sort();
    if (unknown.length) throw new InvalidInput(`Unknown field for ${kind}: ${unknown[0]}`);
    // toWellFormed: a lone surrogate (broken paste) would make encodeURIComponent throw and freeze the preview.
    const wf = s => (s.toWellFormed ? s.toWellFormed() : s);
    const g = k => {
      const v = Object.hasOwn(f, k) ? String(f[k]) : "";
      return wf(spec.fields.find(x => x.key === k).raw ? v : trimField(v));
    };
    switch (kind) {
      case "text": return g("v");
      case "wifi": {
        const sec = g("sec") || "WPA";
        if (!["WPA", "WEP", "None"].includes(sec)) throw new InvalidInput("Unknown Wi-Fi security: " + sec);
        return buildWifi(g("ssid"), g("pw"), sec);
      }
      case "contact": return buildVcard(g("name"), g("phone"), g("email"), g("org"), g("url"));
      case "email": return buildEmail(g("to"), g("subject"), g("body"));
      case "sms": return buildSms(g("phone"), g("msg"));
      case "location": {
        if (!g("lat") || !g("lon")) return "";
        const lat = coordinate(g("lat"), 90), lon = coordinate(g("lon"), 180);
        if (lat === null) throw new InvalidInput(ERR.lat);
        if (lon === null) throw new InvalidInput(ERR.lon);
        return buildLocation(lat, lon, g("name"));
      }
      case "event": {
        if (!g("start")) return "";
        const start = parseWhen(g("start"));
        if (!start) throw new InvalidInput(ERR.start);
        let end = null;
        if (g("end")) {
          end = parseWhen(g("end"));
          if (!end) throw new InvalidInput(ERR.end);
          if (end.time !== start.time) throw new InvalidInput(ERR.mixed);
          if (end.key < start.key) throw new InvalidInput(ERR.order);
        }
        return buildEvent(g("title"), start, end, g("place"));
      }
    }
    throw new Error("KINDS entry without a builder: " + kind);
  }

  // ---------- matrix ----------

  /** Return the module grid (no quiet zone) as rows of booleans. Throws PayloadTooLong. */
  function makeMatrix(payload, ec = "M") {
    const qr = qrcode(0, ec);  // 0 = smallest version that fits
    // Densest mode that fits, like the Python app's qrcode library: long digit or capital-letter
    // text needs a smaller code (and fits where Byte mode would say "too long").
    const mode = /^\d+$/.test(payload) ? "Numeric"
      : /^[0-9A-Z $%*+\-./:]+$/.test(payload) ? "Alphanumeric" : "Byte";
    try {
      qr.addData(payload, mode);
      qr.make();
    } catch (e) {
      throw new PayloadTooLong(String(e));
    }
    const n = qr.getModuleCount();
    const rows = [];
    for (let r = 0; r < n; r++) {
      const row = [];
      for (let c = 0; c < n; c++) row.push(qr.isDark(r, c));
      rows.push(row);
    }
    return rows;
  }

  const versionOf = matrix => (matrix.length - 17) / 4;

  // ---------- colors ----------

  function rgb(hex) {
    const h = hex.replace("#", "");
    return [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16));
  }

  function contrastRatio(fg, bg) {
    const lum = c => {
      const ch = v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
      const [r, g, b] = rgb(c);
      return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
    };
    const a = lum(fg), b = lum(bg);
    return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  }

  // ---------- logo ----------

  /** Scale (w, h) to fit inside a square of side t, keeping the shape. */
  function fit(w, h, t) {
    const s = Math.min(t / w, t / h);
    return [Math.max(1, Math.round(w * s)), Math.max(1, Math.round(h * s))];
  }

  /**
   * Turn a decoded image (ImageBitmap or <img>) into the logo object the renderers use.
   * pngUrl is a copy of at most 512 px, embedded in SVG files.
   */
  function prepareLogo(source, name) {
    if (!source.width || !source.height) throw new Error("empty image");
    const art = trimLogo(source);  // empty margins cut away, so the artwork fills the logo box
    const w = art.width, h = art.height;
    const [sw, sh] = Math.max(w, h) > LOGO_SVG_MAX ? fit(w, h, LOGO_SVG_MAX) : [w, h];
    const cv = document.createElement("canvas");
    cv.width = sw; cv.height = sh;
    const ctx = cv.getContext("2d");
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(art, 0, 0, sw, sh);
    return { source, art, name, width: w, height: h, pngUrl: cv.toDataURL("image/png") };
  }

  const TRIM_TOLERANCE = 24;  // per-channel distance from the corner colour that still counts as margin

  /**
   * Copy the image onto a canvas cropped to its visible artwork. Margin is anything
   * (nearly) transparent, or (nearly) the colour of the top-left corner when that
   * corner is opaque, e.g. a white JPG background. Same rule as the Python app.
   */
  function trimLogo(source) {
    const w = source.width, h = source.height;
    const cv = document.createElement("canvas");
    cv.width = w; cv.height = h;
    const ctx = cv.getContext("2d", { willReadFrequently: true });
    ctx.drawImage(source, 0, 0);
    const d = ctx.getImageData(0, 0, w, h).data;
    const [cr, cg, cb, ca] = [d[0], d[1], d[2], d[3]];
    let x0 = w, y0 = h, x1 = -1, y1 = -1;
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const i = (y * w + x) * 4;
        if (d[i + 3] <= 16) continue;
        if (ca > 16 && Math.abs(d[i] - cr) <= TRIM_TOLERANCE && Math.abs(d[i + 1] - cg) <= TRIM_TOLERANCE
            && Math.abs(d[i + 2] - cb) <= TRIM_TOLERANCE) continue;
        if (x < x0) x0 = x; if (x > x1) x1 = x;
        if (y < y0) y0 = y; if (y > y1) y1 = y;
      }
    }
    if (x1 < 0 || (x0 === 0 && y0 === 0 && x1 === w - 1 && y1 === h - 1)) return cv;
    const out = document.createElement("canvas");
    out.width = x1 - x0 + 1; out.height = y1 - y0 + 1;
    out.getContext("2d").drawImage(cv, x0, y0, out.width, out.height, 0, 0, out.width, out.height);
    return out;
  }

  // ---------- rendering ----------

  /** Draw the code onto a new square canvas of `size` pixels. */
  function makeCanvas(payload, { fg = "#000000", bg = "#ffffff", ec = "M", size = 1024, logo = null } = {}) {
    const matrix = makeMatrix(payload, ec);
    const m = matrix.length, n = m + 2 * QUIET_ZONE;
    const cv = document.createElement("canvas");
    cv.width = cv.height = size;
    const ctx = cv.getContext("2d");
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, size, size);
    ctx.fillStyle = fg;
    // Whole-pixel cell edges keep modules crisp (like a nearest-neighbour resize).
    const edge = i => Math.round((i * size) / n);
    for (let r = 0; r < m; r++) {
      const y0 = edge(r + QUIET_ZONE), y1 = edge(r + QUIET_ZONE + 1);
      let c = 0;
      while (c < m) {
        if (!matrix[r][c]) { c++; continue; }
        const start = c;
        while (c < m && matrix[r][c]) c++;
        const x0 = edge(start + QUIET_ZONE), x1 = edge(c + QUIET_ZONE);
        ctx.fillRect(x0, y0, x1 - x0, y1 - y0);
      }
    }
    if (logo) pasteLogo(ctx, size, logo, bg);
    return { canvas: cv, version: versionOf(matrix) };
  }

  function pasteLogo(ctx, size, logo, bg) {
    const target = Math.floor(size * LOGO_RATIO);
    const [w, h] = fit(logo.width, logo.height, target);
    const pad = Math.max(2, Math.floor(target / 10));
    const pw = w + 2 * pad, ph = h + 2 * pad;
    const px = Math.floor((size - pw) / 2), py = Math.floor((size - ph) / 2);
    ctx.fillStyle = bg;  // background plate so the logo stands clear of the modules
    ctx.fillRect(px, py, pw, ph);
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(logo.art, px + pad, py + pad, w, h);
  }

  function makePngBlob(payload, opts) {
    const { canvas } = makeCanvas(payload, opts);
    return new Promise((resolve, reject) =>
      canvas.toBlob(b => (b ? resolve(b) : reject(new Error("Couldn't make the image."))), "image/png"));
  }

  const f3 = v => v.toFixed(3);

  function makeSvg(payload, { fg = "#000000", bg = "#ffffff", ec = "M", size = 1024, logo = null } = {}) {
    const matrix = makeMatrix(payload, ec);
    const m = matrix.length, n = m + 2 * QUIET_ZONE;
    const path = [];
    matrix.forEach((row, r) => {
      let c = 0;
      while (c < m) {
        if (!row[c]) { c++; continue; }
        const start = c;
        while (c < m && row[c]) c++;
        path.push(`M${start + QUIET_ZONE} ${r + QUIET_ZONE}h${c - start}v1h-${c - start}z`);
      }
    });
    const parts = [
      `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${n} ${n}" width="${size}" height="${size}" shape-rendering="crispEdges">`,
      `<rect width="${n}" height="${n}" fill="${bg}"/>`,
      `<path fill="${fg}" d="${path.join("")}"/>`,
    ];
    if (logo) {
      const target = n * LOGO_RATIO;  // same share of the full image as the PNG
      let w = target, h = (target * logo.height) / logo.width;
      if (h > target) { h = target; w = (target * logo.width) / logo.height; }
      const pad = target / 10, x = (n - w) / 2, y = (n - h) / 2;
      parts.push(`<rect x="${f3(x - pad)}" y="${f3(y - pad)}" width="${f3(w + 2 * pad)}" height="${f3(h + 2 * pad)}" fill="${bg}"/>`);
      parts.push(`<image x="${f3(x)}" y="${f3(y)}" width="${f3(w)}" height="${f3(h)}" href="${logo.pngUrl}"/>`);
    }
    parts.push("</svg>");
    return parts.join("");
  }

  root.QRCore = {
    QUIET_ZONE, LOGO_RATIO, PayloadTooLong, InvalidInput, KINDS,
    buildWifi, buildVcard, buildEmail, buildSms, buildLocation, buildEvent, parseWhen, buildPayload,
    makeMatrix, versionOf, contrastRatio, prepareLogo,
    makeCanvas, makePngBlob, makeSvg,
  };
})(window);
