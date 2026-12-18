// UI logic for the website. QR building lives in qr.js (window.QRCore); nothing leaves the browser.
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const core = window.QRCore;

const LOCK_NOTE = "(locked at 30% while a logo is on, so the code still scans)";
const PREVIEW_PX = 560;  // 2x the on-screen preview so it stays sharp on high-DPI screens
const ALLOWED_SIZES = [256, 512, 1024, 2048];
const EC_LEVELS = ["L", "M", "Q", "H"];
let kind = "text";
let logo = null;          // prepared logo from QRCore.prepareLogo, or null
let ecBeforeLogo = "M";
let timer = null;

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
  const payload = core.buildPayload(st.kind, st.fields);
  let ec = EC_LEVELS.includes(st.ec) ? st.ec : "M";
  if (logo) ec = "H";  // a logo always needs the highest error correction
  const size = ALLOWED_SIZES.includes(st.size) ? st.size : 1024;
  return { payload, o: { fg: color(st.fg, "#111111"), bg: color(st.bg, "#ffffff"), ec, size, logo } };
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
  const { payload, o } = opts(state());
  const img = $("#qr"), info = $("#info"), box = $("#preview");
  let r = {};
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
    info.textContent = r.error || "Type something to make a code";
    return;
  }
  img.src = r.image; img.hidden = false; box.classList.add("has");
  info.textContent = r.warn || `Version ${r.version} · ${r.chars} characters`;
}

// ---------- events ----------
$$(".tab").forEach(t => t.onclick = () => {
  $$(".tab").forEach(x => x.classList.toggle("on", x === t));
  kind = t.dataset.t;
  $$(".form").forEach(f => f.classList.toggle("on", f.dataset.t === kind));
  render();
});
$$(".form").forEach(f => {
  f.addEventListener("input", schedule);
  f.addEventListener("change", schedule);
  f.addEventListener("submit", e => e.preventDefault());
});
["fg", "bg"].forEach(id => $("#" + id).addEventListener("input", schedule));
$("#ec").onchange = render;

$("#pwshow").onclick = () => {
  const pw = $('input[name="pw"]');
  const show = pw.type === "password";
  pw.type = show ? "text" : "password";
  $("#pwshow").textContent = show ? "Hide" : "Show";
};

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
  status("Logo added. Error correction locked at High (30%).");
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
  $("#logoname").textContent = "Choose logo image…";
  $("#rmlogo").hidden = true;
  status("Logo removed. Error correction unlocked.");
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
  const { payload, o } = opts(state());
  if (!payload) return status("Nothing to export yet. Fill in the form first.", true);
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
  const { payload, o } = opts(state());
  if (!payload) return status("Nothing to copy yet. Fill in the form first.", true);
  if (!navigator.clipboard || !window.ClipboardItem) {
    return status("This browser can't copy images. Use PNG to save it instead.", true);
  }
  try {
    // Pass the promise straight to ClipboardItem so Safari keeps the click's permission.
    await navigator.clipboard.write([new ClipboardItem({ "image/png": core.makePngBlob(payload, o) })]);
    status("Copied. Paste it anywhere.");
  } catch (e) {
    status(e instanceof core.PayloadTooLong ? TOO_LONG : "Couldn't copy. Your browser blocked it; use PNG instead.", true);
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
