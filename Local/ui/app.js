// UI logic. QR building lives in Python (qr_core.py) and is reached through window.pywebview.api.
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];

const LOCK_NOTE = "(locked at 30% while a logo is on, so the code still scans)";
let kind = "text";
let hasLogo = false;
let ecBeforeLogo = "M";
let seq = 0;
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

function status(text, isErr = false) {
  const s = $("#status");
  s.textContent = text;
  s.classList.toggle("err", isErr);
}

// ---------- preview ----------
function schedule() { clearTimeout(timer); timer = setTimeout(render, 120); }

async function render() {
  const mine = ++seq;
  const r = await window.pywebview.api.render(state());
  if (mine !== seq) return;               // a newer render has started
  const img = $("#qr"), info = $("#info"), box = $("#preview");
  info.classList.toggle("err", !!(r.error || r.warn));
  if (!r.image) {
    img.hidden = true; box.classList.remove("has");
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

$("#logo").onclick = async () => {
  const r = await window.pywebview.api.choose_logo();
  if (!r) return;
  if (r.error) return status(r.error, true);
  if (!hasLogo) ecBeforeLogo = $("#ec").value;
  hasLogo = true;
  $("#ec").value = "H"; $("#ec").disabled = true;
  $("#ecnote").textContent = LOCK_NOTE;
  $("#logoname").textContent = r.name;
  $("#rmlogo").hidden = false;
  status("Logo added. Error correction locked at High (30%).");
  render();
};
$("#rmlogo").onclick = async () => {
  await window.pywebview.api.remove_logo();
  hasLogo = false;
  $("#ec").disabled = false; $("#ec").value = ecBeforeLogo;
  $("#ecnote").textContent = "";
  $("#logoname").textContent = "Choose logo image…";
  $("#rmlogo").hidden = true;
  status("Logo removed. Error correction unlocked.");
  render();
};

async function exportAs(method) {
  const r = await window.pywebview.api[method](state());
  if (r) status(r.message, !!r.error);
}
$("#png").onclick = () => exportAs("save_png");
$("#svg").onclick = () => exportAs("save_svg");
$("#copy").onclick = () => exportAs("copy");

window.addEventListener("pywebviewready", async () => {
  render();
  document.getElementById("ver").textContent = "v" + await window.pywebview.api.app_version();
});

// ---------- updates ----------
let canInstall = false;
function showUpdate(r) {
  canInstall = r.canInstall;
  $("#updmsg").textContent = `Version ${r.version} is available.`;
  $("#updnow").textContent = canInstall ? "Update now" : "Download";
  $("#updnow").disabled = false;
  $("#update").hidden = false;
}
async function checkUpdates(manual) {
  if (manual) status("Checking for updates…");
  const r = await window.pywebview.api.check_update(manual);
  if (r.state === "available") { showUpdate(r); if (manual) status(`Version ${r.version} is available.`); }
  else if (manual) status(r.state === "error" ? r.message : "You have the latest version.", r.state === "error");
}
$("#checkupd").onclick = () => checkUpdates(true);
$("#updlater").onclick = () => { $("#update").hidden = true; window.pywebview.api.snooze_update(); };
$("#updskip").onclick = () => { $("#update").hidden = true; window.pywebview.api.skip_update(); };
$("#updnow").onclick = async () => {
  if (!canInstall) return window.pywebview.api.open_release_page();
  $("#updnow").disabled = true;
  $("#updmsg").textContent = "Downloading the update… the app will restart by itself.";
  const r = await window.pywebview.api.install_update();
  if (r && r.error) { status(r.error, true); $("#updnow").disabled = false; $("#updmsg").textContent = "Update failed. You can try again."; }
};
window.addEventListener("pywebviewready", () => setTimeout(() => checkUpdates(false), 1500));

// ---------- frameless window: buttons and resize edges (desktop only) ----------
window.addEventListener("pywebviewready", () => {
  const api = window.pywebview.api;
  // Apple-style "continuous" corners: a superellipse (n = 5) over 1.5 x the radius, not a quarter circle.
  // app.py cuts the window itself with the same shape; here the card inside is clipped 1px smaller.
  const squircle = () => {
    const w = innerWidth - 2, h = innerHeight - 2, k = 1.5 * 11, n = 5, P = [];
    for (let i = 0; i <= 16; i++) {
      const t = (i / 16) * Math.PI / 2;
      P.push([k * (1 - Math.cos(t) ** (2 / n)), k * (1 - Math.sin(t) ** (2 / n))]);
    }
    const pts = [...P.map(([x, y]) => [x, y]), ...[...P].reverse().map(([x, y]) => [w - x, y]),
      ...P.map(([x, y]) => [w - x, h - y]), ...[...P].reverse().map(([x, y]) => [x, h - y])];
    $(".app").style.clipPath = "polygon(" + pts.map(p => p[0].toFixed(2) + "px " + p[1].toFixed(2) + "px").join(",") + ")";
  };
  document.documentElement.classList.add("frameless");
  squircle(); addEventListener("resize", squircle);
  $("#wmin").hidden = $("#wclose").hidden = $("#grips").hidden = false;
  $("#wmin").onclick = () => api.minimize();
  $("#wclose").onclick = () => api.close_window();
  let drag = null, busy = false;
  $$("#grips i").forEach(g => g.addEventListener("mousedown", ev => {
    ev.preventDefault();
    drag = { e: g.dataset.e, x: ev.screenX, y: ev.screenY, w: innerWidth, h: innerHeight };
  }));
  window.addEventListener("mousemove", ev => {
    if (!drag || busy) return;
    if (ev.buttons === 0) { drag = null; return; }
    const dx = ev.screenX - drag.x, dy = ev.screenY - drag.y, e = drag.e;
    const w = drag.w + (e.includes("e") ? dx : e.includes("w") ? -dx : 0);
    const h = drag.h + (e.includes("s") ? dy : e.includes("n") ? -dy : 0);
    busy = true;
    api.resize_window(w, h, e.includes("w"), e.includes("n")).finally(() => { busy = false; });
  });
  window.addEventListener("mouseup", () => { drag = null; });
});
