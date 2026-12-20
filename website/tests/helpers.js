// Shared helpers for the website tests (not a test file itself). Zero dependencies: Node built-ins only.
//
// qr.js runs in the browser, so the tests load it into a vm sandbox with a bare `window`, like
// index.html does. Rendering needs <canvas>; FakeCanvas below is a tiny software stand-in that
// implements exactly what qr.js uses (fillRect, drawImage with source-over, getImageData, toDataURL,
// toBlob), so the tests can read back real pixels.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const site = path.join(__dirname, "..");
const repo = path.join(site, "..");

function parseColor(style) {
  const m = /^#([0-9a-f]{6})$/i.exec(style);
  if (!m) throw new Error("FakeCanvas only understands #rrggbb, got " + style);
  const n = parseInt(m[1], 16);
  return [n >> 16, (n >> 8) & 255, n & 255, 255];
}

class FakeContext {
  constructor(canvas) {
    this.canvas = canvas;
    this.fillStyle = "#000000";
    this.imageSmoothingEnabled = true;
    this.imageSmoothingQuality = "low";
  }

  fillRect(x, y, w, h) {
    const [r, g, b, a] = parseColor(this.fillStyle);
    const cv = this.canvas, d = cv.data;
    for (let yy = Math.max(0, y); yy < Math.min(cv.height, y + h); yy++) {
      for (let xx = Math.max(0, x); xx < Math.min(cv.width, x + w); xx++) {
        const i = (yy * cv.width + xx) * 4;
        d[i] = r; d[i + 1] = g; d[i + 2] = b; d[i + 3] = a;
      }
    }
  }

  // drawImage(src, dx, dy) | (src, dx, dy, dw, dh) | (src, sx, sy, sw, sh, dx, dy, dw, dh).
  // Scaling is nearest-neighbour; blending is source-over with straight alpha.
  drawImage(src, ...a) {
    let sx = 0, sy = 0, sw = src.width, sh = src.height, dx, dy, dw, dh;
    if (a.length === 2) [dx, dy, dw, dh] = [a[0], a[1], sw, sh];
    else if (a.length === 4) [dx, dy, dw, dh] = a;
    else if (a.length === 8) [sx, sy, sw, sh, dx, dy, dw, dh] = a;
    else throw new Error("drawImage: unexpected arguments " + a.length);
    const cv = this.canvas, d = cv.data, s = src.data;
    for (let y = 0; y < dh; y++) {
      const ty = dy + y;
      if (ty < 0 || ty >= cv.height) continue;
      const fy = sy + Math.floor(((y + 0.5) * sh) / dh);
      for (let x = 0; x < dw; x++) {
        const tx = dx + x;
        if (tx < 0 || tx >= cv.width) continue;
        const fx = sx + Math.floor(((x + 0.5) * sw) / dw);
        const si = (fy * src.width + fx) * 4, di = (ty * cv.width + tx) * 4;
        const sa = s[si + 3] / 255, da = d[di + 3] / 255;
        const oa = sa + da * (1 - sa);
        for (let c = 0; c < 3; c++) {
          d[di + c] = oa ? Math.round((s[si + c] * sa + d[di + c] * da * (1 - sa)) / oa) : 0;
        }
        d[di + 3] = Math.round(oa * 255);
      }
    }
  }

  getImageData(x, y, w, h) {
    const cv = this.canvas, out = new Uint8ClampedArray(w * h * 4);
    for (let yy = 0; yy < h; yy++) {
      const from = ((y + yy) * cv.width + x) * 4;
      out.set(cv.data.subarray(from, from + w * 4), yy * w * 4);
    }
    return { width: w, height: h, data: out };
  }
}

class FakeCanvas {
  constructor(width = 300, height = 150) {
    this.width = width;
    this.height = height;
  }
  // Pixel buffer (RGBA, transparent black), reallocated if the size changed, as with a real canvas.
  get data() {
    if (!this._data || this._w !== this.width || this._h !== this.height) {
      this._data = new Uint8ClampedArray(this.width * this.height * 4);
      this._w = this.width; this._h = this.height;
    }
    return this._data;
  }
  getContext() {
    return (this._ctx ||= new FakeContext(this));
  }
  pixel(x, y) {
    const i = (y * this.width + x) * 4;
    return Array.from(this.data.subarray(i, i + 4));
  }
  setPixel(x, y, rgba) {
    this.data.set(rgba, (y * this.width + x) * 4);
  }
  toDataURL(type = "image/png") {
    return `data:${type};base64,FAKE-${this.width}x${this.height}`;
  }
  toBlob(cb, type) {
    cb(FakeCanvas.failBlob ? null : { type, size: this.width * this.height, canvas: this });
  }
}
FakeCanvas.failBlob = false;

/** A FakeCanvas filled with one RGBA colour, standing in for a decoded image (ImageBitmap). */
function solidImage(w, h, rgba) {
  const cv = new FakeCanvas(w, h);
  for (let i = 0; i < w * h; i++) cv.data.set(rgba, i * 4);
  return cv;
}

const fakeDocument = {
  createElement(tag) {
    if (tag !== "canvas") throw new Error("only <canvas> is faked, not <" + tag + ">");
    return new FakeCanvas();
  },
};

// Load the vendored encoder and qr.js the way index.html does, with a bare "window".
function loadQRCore() {
  const sandbox = { TextEncoder, document: fakeDocument };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  for (const f of ["vendor/qrcode.js", "qr.js"]) {
    vm.runInContext(fs.readFileSync(path.join(site, f), "utf8"), sandbox, { filename: f });
  }
  return sandbox.QRCore;
}

const readJson = p => JSON.parse(fs.readFileSync(path.join(repo, p), "utf8"));

/** Deterministic PRNG (mulberry32) for property-style tests: same seed, same cases, every run. */
function rng(seed) {
  let a = seed >>> 0;
  const next = () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  // Characters payload escaping cares about: separators, backslashes, quotes, line breaks, several
  // kinds of whitespace, non-ASCII and emoji. Same pool as desktop/tests/common/mod.rs.
  const POOL = ["a", "Z", "0", "9", " ", "\\", ";", ",", ":", "\"", "'", "\n", "\r", "\t", "&", "?", "=", "#",
    "%", "+", "/", "~", "_", ".", "-", "!", "(", ")", "*", "\u00a0", "\u0085", "\ufeff", "\u200b", "\u3000",
    "é", "ß", "ส", "中", "😀", "🍵"];
  return {
    below: n => Math.floor(next() * n),
    trickyString(maxLen) {
      const len = Math.floor(next() * (maxLen + 1));
      let s = "";
      for (let i = 0; i < len; i++) s += POOL[Math.floor(next() * POOL.length)];
      return s;
    },
  };
}

module.exports = { FakeCanvas, solidImage, loadQRCore, readJson, rng, site, repo };
