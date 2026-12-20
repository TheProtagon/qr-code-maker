// UI logic for the website. QR building lives in qr.js (window.QRCore); nothing leaves the browser.
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const core = window.QRCore;

const LOCK_NOTE = "(locked while a logo is on)";
const PREVIEW_PX = 560;  // 2x the on-screen preview so it stays sharp on high-DPI screens
const ALLOWED_SIZES = [256, 512, 1024, 2048];
const EC_LEVELS = ["L", "M", "Q", "H"];
let kind = "text";
let logo = null;          // prepared logo from QRCore.prepareLogo, or null
let ecBeforeLogo = "M";
let timer = null;

// ---------- tabs and forms, built from the schema (QRCore.KINDS) ----------
// Same markup the page used to hard-code, so style.css applies unchanged. A new payload type
// added to the schema shows up here with no HTML or JS changes.
const INPUT_MODES = { tel: "tel", email: "email", url: "url", decimal: "decimal" };

function el(tag, attrs = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) if (v !== "" && v != null) e.setAttribute(k, v);
  e.append(...children);
  return e;
}

function fieldLabel(f) {
  let control;
  if (f.input === "multiline") {
    control = el("textarea", { name: f.key, rows: f.rows, placeholder: f.placeholder });
  } else if (f.input === "choice") {
    control = el("select", { name: f.key }, ...f.choices.map(([value, label]) => el("option", { value }, label)));
  } else if (f.input === "password") {
    control = el("span", { class: "pw" },
      el("input", { name: f.key, type: "password", autocomplete: "off" }),
      el("button", { type: "button", class: "ghost sm pwshow" }, "Show"));
  } else {
    control = el("input", { name: f.key, placeholder: f.placeholder, inputmode: INPUT_MODES[f.hint] });
  }
  return el("label", {}, f.label, control);
}

function buildForms() {
  const tabs = $(".tabs"), forms = $(".forms");
  core.KINDS.forEach((k, i) => {
    tabs.append(el("button", { class: i ? "tab" : "tab on", "data-t": k.id, role: "tab" }, k.label));
    const form = el("form", { class: i ? "form" : "form on", "data-t": k.id });
    for (let j = 0; j < k.fields.length; j++) {
      const f = k.fields[j];
      if (f.pair) form.append(el("div", { class: "pair" }, fieldLabel(f), fieldLabel(k.fields[++j])));
      else form.append(fieldLabel(f));
    }
    forms.append(form);
  });
}
buildForms();

// ---------- theme ----------
const prefersDark = window.matchMedia("(prefers-color-scheme: dark)");
function setTheme(t) { document.documentElement.dataset.theme = t; }
setTheme(prefersDark.matches ? "dark" : "light");
$("#theme").onclick = () =>
  setTheme(document.documentElement.dataset.theme === "dark" ? "light" : "dark");

// ---------- state ----------
function state() {
  const form = $(`.form[data-t="${kind}"]`);
  const fields = {};
  $$("input, select, textarea", form).forEach(el => { fields[el.name] = el.value; });
  return {
    kind, fields,
    fg: $("#fg").value, bg: $("#bg").value, ec: $("#ec").value,
    size: Number($(".sz.on").dataset.px),
  };
}

const color = (v, d) => (/^#[0-9a-f]{6}$/i.test(v || "") ? v : d);

/** Validate the state and turn it into QRCore arguments (same rules as the desktop app). */
function opts(st) {
  let payload = "", error = null;
  try {
    payload = core.buildPayload(st.kind, st.fields);
  } catch (e) {
    if (!(e instanceof core.InvalidInput)) throw e;
    error = e.message;  // e.g. a date the event can't use; shown instead of a code
  }
  let ec = EC_LEVELS.includes(st.ec) ? st.ec : "M";
  if (logo) ec = "H";  // a logo always needs the highest error correction
  const size = ALLOWED_SIZES.includes(st.size) ? st.size : 1024;
  return { payload, error, o: { fg: color(st.fg, "#111111"), bg: color(st.bg, "#ffffff"), ec, size, logo } };
}

function status(text, isErr = false) {
  const s = $("#status");
  s.textContent = text;
  s.classList.toggle("err", isErr);
}

const TOO_LONG = "Too much text for one code. Shorten it, or lower error correction.";

// ---------- preview ----------
function schedule() { clearTimeout(timer); timer = setTimeout(render, 120); }

function render() {
  const { payload, error, o } = opts(state());
  const img = $("#qr"), info = $("#info"), box = $("#preview");
  let r = error ? { error } : {};
  if (payload) {
    try {
      const { canvas, version } = core.makeCanvas(payload, { ...o, size: PREVIEW_PX });
      r = { image: canvas.toDataURL("image/png"), version, chars: [...payload].length };
      if (core.contrastRatio(o.fg, o.bg) < 3) r.warn = "Colors are too close. Some phones may not scan this.";
    } catch (e) {
      if (!(e instanceof core.PayloadTooLong)) throw e;
      r = { error: TOO_LONG };
    }
  }
  info.classList.toggle("err", !!(r.error || r.warn));
  if (!r.image) {
    img.hidden = true; box.classList.remove("has");
    img.removeAttribute("src");
    info.textContent = r.error || "Type to make a code";
    return;
  }
  img.src = r.image; img.hidden = false; box.classList.add("has");
  info.textContent = r.warn || `Version ${r.version} · ${r.chars} characters`;
}

// ---------- events ----------
// Grow or shrink the form area smoothly when the new tab's form is a different height.
// A size change, not a fade: the new form shows at once and the card slides to fit it.
const reduceMotion = matchMedia("(prefers-reduced-motion: reduce)");
let formsAnim = null;
function resizeForms(swap) {
  const box = $(".forms");
  const from = box.getBoundingClientRect().height;   // mid-animation this is the current height
  if (formsAnim) formsAnim.cancel();
  swap();
  const to = box.getBoundingClientRect().height;
  if (reduceMotion.matches || Math.abs(to - from) < 1) return;
  box.style.overflow = "hidden";
  formsAnim = box.animate([{ height: from + "px" }, { height: to + "px" }],
                          { duration: 200, easing: "cubic-bezier(.25,.8,.25,1)" });
  formsAnim.onfinish = formsAnim.oncancel = () => { box.style.overflow = ""; formsAnim = null; };
}

$$(".tab").forEach(t => t.onclick = () => {
  $$(".tab").forEach(x => x.classList.toggle("on", x === t));
  kind = t.dataset.t;
  resizeForms(() => $$(".form").forEach(f => f.classList.toggle("on", f.dataset.t === kind)));
  render();
});
$$(".form").forEach(f => {
  f.addEventListener("input", schedule);
  f.addEventListener("change", schedule);
  f.addEventListener("submit", e => e.preventDefault());
});
["fg", "bg"].forEach(id => $("#" + id).addEventListener("input", schedule));
$("#ec").onchange = render;

$$(".pwshow").forEach(b => b.onclick = () => {
  const pw = b.parentElement.querySelector("input");
  const show = pw.type === "password";
  pw.type = show ? "text" : "password";
  b.textContent = show ? "Hide" : "Show";
});

$$(".sz").forEach(b => b.onclick = () => {
  $$(".sz").forEach(x => x.classList.toggle("on", x === b));
  status(`Export size: ${b.firstChild.textContent.trim()} ${b.querySelector("small").textContent}`);
});

// ---------- logo ----------
function loadImage(file) {
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(file);
    const im = new Image();
    im.onload = () => resolve(im);  // keep the object URL: the image is redrawn on every render
    im.onerror = () => { URL.revokeObjectURL(url); reject(new Error("bad image")); };
    im.src = url;
  });
}

async function setLogo(file) {
  let prepared;
  try {
    prepared = core.prepareLogo(await loadImage(file), file.name);
  } catch {
    return status("Couldn't open that image. Try a PNG or JPG.", true);
  }
  if (logo) URL.revokeObjectURL(logo.source.src);
  if (!logo) ecBeforeLogo = $("#ec").value;
  logo = prepared;
  $("#ec").value = "H"; $("#ec").disabled = true;
  $("#ecnote").textContent = LOCK_NOTE;
  $("#logoname").textContent = file.name;
  $("#rmlogo").hidden = false;
  status("Logo added. Error correction set to High.");
  render();
}

$("#logo").onclick = () => $("#logofile").click();
$("#logofile").onchange = e => {
  const file = e.target.files[0];
  e.target.value = "";  // so choosing the same file again still fires
  if (file) setLogo(file);
};
$("#rmlogo").onclick = () => {
  if (logo) URL.revokeObjectURL(logo.source.src);
  logo = null;
  $("#ec").disabled = false; $("#ec").value = ecBeforeLogo;
  $("#ecnote").textContent = "";
  $("#logoname").textContent = "Add logo…";
  $("#rmlogo").hidden = true;
  status("Logo removed.");
  render();
};

// ---------- save / copy ----------
function sizeLabel(px) {
  const b = $(`.sz[data-px="${px}"]`);
  return `${b.firstChild.textContent.trim()}, ${px} px`;
}

/** Save with the browser's Save dialog where there is one, otherwise as a download. */
async function saveBlob(blob, name, mime, ext) {
  if (window.showSaveFilePicker) {
    let handle;
    try {
      handle = await window.showSaveFilePicker({
        suggestedName: name,
        types: [{ description: `${ext.toUpperCase()} image`, accept: { [mime]: ["." + ext] } }],
      });
    } catch (e) {
      if (e.name === "AbortError") return null;  // the user cancelled
      handle = null;                             // picker blocked: fall back to a download
    }
    if (handle) {
      const w = await handle.createWritable();
      await w.write(blob);
      await w.close();
      return `Saved ${handle.name}`;
    }
  }
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 10000);
  return `Downloaded ${name}`;
}

async function save(ext) {
  const { payload, error, o } = opts(state());
  if (error) return status(error, true);
  if (!payload) return status("Nothing to save yet.", true);
  try {
    const blob = ext === "png"
      ? await core.makePngBlob(payload, o)
      : new Blob([core.makeSvg(payload, o)], { type: "image/svg+xml" });
    const msg = await saveBlob(blob, `qr-code.${ext}`, blob.type, ext);
    if (msg) status(`${msg} (${sizeLabel(o.size)}).`);
  } catch (e) {
    status(e instanceof core.PayloadTooLong ? TOO_LONG : `Couldn't save: ${e.message || e}`, true);
  }
}

async function copy() {
  const { payload, error, o } = opts(state());
  if (error) return status(error, true);
  if (!payload) return status("Nothing to copy yet.", true);
  if (!navigator.clipboard || !window.ClipboardItem) {
    return status("This browser can't copy images. Use PNG.", true);
  }
  try {
    // Pass the promise straight to ClipboardItem so Safari keeps the click's permission.
    await navigator.clipboard.write([new ClipboardItem({ "image/png": core.makePngBlob(payload, o) })]);
    status("Copied.");
  } catch (e) {
    status(e instanceof core.PayloadTooLong ? TOO_LONG : "Copy was blocked. Use PNG.", true);
  }
}

$("#png").onclick = () => save("png");
$("#svg").onclick = () => save("svg");
$("#copy").onclick = copy;

render();

// Work offline after the first visit (service workers need http/https, not file://).
if ("serviceWorker" in navigator && location.protocol.startsWith("http")) {
  navigator.serviceWorker.register("sw.js").catch(() => {});
}

// Start where the task starts: put the cursor in the text box on mouse-and-keyboard devices
// (not on phones, where it would pop the keyboard up over the page).
if (matchMedia("(pointer: fine)").matches) $(".form.on textarea, .form.on input")?.focus({ preventScroll: true });

// ---------- draggable "now in Rust" note ----------
// Drag it anywhere on the screen. A short press without moving still counts as a click (download).
(() => {
  const note = $(".promo");
  if (!note) return;
  let x = 0, y = 0, start = null, moved = false;
  note.addEventListener("pointerdown", e => {
    if (e.button !== 0) return;
    const r = note.getBoundingClientRect();
    start = { px: e.clientX, py: e.clientY, x, y, r };
    moved = false;
    note.setPointerCapture(e.pointerId);
  });
  note.addEventListener("pointermove", e => {
    if (!start) return;
    let dx = e.clientX - start.px, dy = e.clientY - start.py;
    if (!moved && Math.hypot(dx, dy) < 5) return;       // small wobble = still a click
    moved = true;
    note.classList.add("dragging");
    // Keep the whole note on screen.
    const { r } = start, vw = document.documentElement.clientWidth, vh = innerHeight;
    dx = Math.min(Math.max(dx, -r.left), vw - r.right);
    dy = Math.min(Math.max(dy, -r.top), vh - r.bottom);
    x = start.x + dx; y = start.y + dy;
    note.style.translate = `${x}px ${y}px`;
  });
  const end = () => { start = null; note.classList.remove("dragging"); };
  note.addEventListener("pointerup", end);
  note.addEventListener("pointercancel", end);
  note.addEventListener("click", e => { if (moved) { e.preventDefault(); moved = false; } });
})();
