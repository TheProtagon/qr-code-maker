// Rendering tests for the website: the module matrix, SVG output, the canvas drawing (with a software
// FakeCanvas, see helpers.js) and logo preparation. Run from the repo root:  node --test "website/tests/*.test.js"
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { FakeCanvas, solidImage, loadQRCore } = require("./helpers.js");

const QR = loadQRCore();
const EC = ["L", "M", "Q", "H"];
const Q = QR.QUIET_ZONE;

// Matrices come from the vm sandbox; copy them into this realm so deepEqual compares plain arrays.
const matrix = (p, ec) => QR.makeMatrix(p, ec).map(r => Array.from(r));
const version = (p, ec) => QR.versionOf(QR.makeMatrix(p, ec));
const darkWithQuietZone = (m, r, c) =>
  r >= Q && c >= Q && r < Q + m.length && c < Q + m.length && m[r - Q][c - Q];

// ---------- matrix ----------

test("size is 17 + 4 per version, and the empty payload is version 1", () => {
  for (const ec of EC) assert.equal(version("", ec), 1);
  for (let len = 0; len <= 1200; len += 97) {
    const m = QR.makeMatrix("x".repeat(len), "M");
    const v = QR.versionOf(m);
    assert.ok(Number.isInteger(v) && v >= 1 && v <= 40);
    assert.equal(m.length, 17 + 4 * v);
    assert.ok(m.every(row => row.length === m.length));
  }
});

test("capacity boundaries match the QR spec", () => {
  // [character, [L, M, Q, H] at version 1, [L, M, Q, H] at version 40]
  const table = [
    ["x", [17, 14, 11, 7], [2953, 2331, 1663, 1273]], // byte mode
    ["7", [41, 34, 27, 17], [7089, 5596, 3993, 3057]], // numeric mode
    ["Z", [25, 20, 16, 10], [4296, 3391, 2420, 1852]], // alphanumeric mode
  ];
  for (const [ch, v1, v40] of table) {
    EC.forEach((ec, i) => {
      assert.equal(version(ch.repeat(v1[i]), ec), 1, `${ch} x${v1[i]} at ${ec}`);
      assert.equal(version(ch.repeat(v1[i] + 1), ec), 2, `${ch} x${v1[i] + 1} at ${ec}`);
      assert.equal(version(ch.repeat(v40[i]), ec), 40, `${ch} x${v40[i]} at ${ec}`);
      assert.throws(() => QR.makeMatrix(ch.repeat(v40[i] + 1), ec), QR.PayloadTooLong, `${ch} x${v40[i] + 1} at ${ec}`);
    });
  }
});

test("capacity counts UTF-8 bytes", () => {
  assert.equal(version("é".repeat(8), "L"), 1);
  assert.equal(version("é".repeat(9), "L"), 2);
  assert.equal(version("😀".repeat(4), "L"), 1);
  assert.equal(version("😀".repeat(5), "L"), 2);
});

test("versions grow with length, and stronger correction never needs a smaller code", () => {
  for (const ec of EC) {
    let last = 1;
    for (let len = 0; len <= 1200; len += 75) {
      const v = version("x".repeat(len), ec);
      assert.ok(v >= last, `${ec} len ${len}`);
      last = v;
    }
  }
  for (let len = 1; len <= 1200; len += 119) {
    const vs = EC.map(ec => version("x".repeat(len), ec));
    assert.ok(vs.every((v, i) => i === 0 || vs[i - 1] <= v), `len ${len}: ${vs}`);
  }
});

test("same input gives the same matrix; levels give different ones", () => {
  assert.deepEqual(matrix("repeatable", "Q"), matrix("repeatable", "Q"));
  const codes = EC.map(ec => JSON.stringify(matrix("https://example.com", ec)));
  assert.equal(new Set(codes).size, 4);
});

test("finder and timing patterns are in place", () => {
  for (const p of ["", "hello", "x".repeat(500), "0123456789", "HELLO WORLD"]) {
    for (const ec of EC) {
      const m = matrix(p, ec), n = m.length;
      for (const [top, left] of [[0, 0], [0, n - 7], [n - 7, 0]]) {
        for (let r = 0; r < 7; r++) {
          for (let c = 0; c < 7; c++) {
            const ring = Math.min(r, c, 6 - r, 6 - c);
            assert.equal(m[top + r][left + c], ring !== 1, `${p.slice(0, 10)} ${ec}: finder (${top},${left}) cell (${r},${c})`);
          }
        }
      }
      for (let i = 8; i < n - 8; i++) {
        assert.equal(m[6][i], i % 2 === 0);
        assert.equal(m[i][6], i % 2 === 0);
      }
      assert.equal(m[n - 8][8], true, "dark module");
    }
  }
});

// ---------- SVG ----------

const attr = (svg, tag, name) => {
  const start = svg.indexOf(`<${tag} `);
  if (start < 0) return undefined;
  const el = svg.slice(start, svg.indexOf(">", start));
  const m = new RegExp(` ${name}="([^"]*)"`).exec(el);
  return m ? m[1] : undefined;
};

function gridFromPath(d, n) {
  const grid = Array.from({ length: n }, () => Array(n).fill(false));
  for (const run of d.split("z").filter(Boolean)) {
    const m = /^M(\d+) (\d+)h(\d+)v1h-(\d+)$/.exec(run);
    assert.ok(m, run);
    const [x, y, len, back] = m.slice(1).map(Number);
    assert.equal(len, back);
    assert.ok(len >= 1 && x + len <= n && y < n, run);
    for (let c = x; c < x + len; c++) {
      assert.ok(!grid[y][c], "runs don't overlap");
      grid[y][c] = true;
    }
  }
  return grid;
}

test("SVG has the same header as the desktop app's", () => {
  const svg = QR.makeSvg("hello", { fg: "#111111", bg: "#ffffff", ec: "M", size: 1024 });
  assert.ok(svg.startsWith(
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" width="1024" height="1024" shape-rendering="crispEdges">' +
    '<rect width="29" height="29" fill="#ffffff"/><path fill="#111111" d="'
  ), svg.slice(0, 200));
  assert.ok(svg.endsWith('"/></svg>'));
});

test("SVG defaults: black on white, level M, 1024 px", () => {
  const svg = QR.makeSvg("defaults");
  assert.equal(attr(svg, "svg", "width"), "1024");
  assert.equal(attr(svg, "rect", "fill"), "#ffffff");
  assert.equal(attr(svg, "path", "fill"), "#000000");
  assert.equal(attr(svg, "svg", "viewBox"), `0 0 ${matrix("defaults", "M").length + 8} ${matrix("defaults", "M").length + 8}`);
});

test("SVG path draws exactly the matrix, one run per stretch", () => {
  for (const [p, ec] of [["", "L"], ["hello", "M"], ["https://example.com", "Q"], ["z".repeat(700), "H"]]) {
    const m = matrix(p, ec), n = m.length + 2 * Q;
    const svg = QR.makeSvg(p, { ec, size: 512 });
    const grid = gridFromPath(attr(svg, "path", "d"), n);
    let stretches = 0;
    for (let r = 0; r < n; r++) {
      for (let c = 0; c < n; c++) {
        assert.equal(grid[r][c], darkWithQuietZone(m, r, c), `${ec} (${r},${c})`);
        if (grid[r][c] && (c === 0 || !grid[r][c - 1])) stretches++;
      }
    }
    assert.equal(attr(svg, "path", "d").split("M").length - 1, stretches);
  }
});

test("SVG colours and size are passed through, with no logo markup", () => {
  const svg = QR.makeSvg("attributes", { fg: "#ABCDEF", bg: "#012345", size: 777 });
  assert.equal(attr(svg, "svg", "width"), "777");
  assert.equal(attr(svg, "svg", "height"), "777");
  assert.equal(attr(svg, "rect", "fill"), "#012345");
  assert.equal(attr(svg, "path", "fill"), "#ABCDEF");
  assert.equal(svg.split("<rect").length - 1, 1);
  assert.ok(!svg.includes("<image"));
});

test("SVG too long throws PayloadTooLong", () => {
  assert.throws(() => QR.makeSvg("x".repeat(1274), { ec: "H" }), QR.PayloadTooLong);
  assert.doesNotThrow(() => QR.makeSvg("x".repeat(1273), { ec: "H" }));
});

test("SVG logo markup matches the desktop app for a known case", () => {
  // Version 1 (29 modules with the quiet zone), square logo: 22% = 6.38 modules, pad 0.638.
  const svg = QR.makeSvg("hello", { ec: "M", logo: { width: 64, height: 64, pngUrl: "data:image/png;base64,AAAA" } });
  assert.ok(svg.endsWith(
    '<rect x="10.672" y="10.672" width="7.656" height="7.656" fill="#ffffff"/>' +
    '<image x="11.310" y="11.310" width="6.380" height="6.380" href="data:image/png;base64,AAAA"/></svg>'
  ), svg.slice(-250));
});

test("SVG logo is centred at 22% with a background plate", () => {
  for (const [w, h] of [[64, 64], [200, 50], [50, 200], [1, 3]]) {
    const svg = QR.makeSvg("https://example.com", { ec: "H", bg: "#ffeedd", logo: { width: w, height: h, pngUrl: "u" } });
    const n = matrix("https://example.com", "H").length + 2 * Q, target = n * QR.LOGO_RATIO;
    const num = (s, tag, a) => Number(attr(s, tag, a));
    const [x, y, iw, ih] = ["x", "y", "width", "height"].map(a => num(svg, "image", a));
    const close = (a, b) => Math.abs(a - b) < 0.002;
    assert.ok(close(Math.max(iw, ih), target), `${w}x${h}: longest side`);
    assert.ok(Math.abs(iw / ih - w / h) < 0.01, `${w}x${h}: aspect`);
    assert.ok(close(x + iw / 2, n / 2) && close(y + ih / 2, n / 2), `${w}x${h}: centred`);
    const plate = svg.slice(svg.indexOf("<path"));
    const pad = target / 10;
    assert.equal(attr(plate, "rect", "fill"), "#ffeedd");
    assert.ok(close(num(plate, "rect", "x"), x - pad) && close(num(plate, "rect", "width"), iw + 2 * pad));
    assert.ok(num(plate, "rect", "x") > Q, "clear of the quiet zone");
    assert.equal(attr(svg, "image", "href"), "u");
  }
});

// ---------- canvas ----------

const FG = "#112233", BG = "#ffeedd";
const FG_PX = [0x11, 0x22, 0x33, 255], BG_PX = [0xff, 0xee, 0xdd, 255];
const edge = (i, n, size) => Math.round((i * size) / n);
const centre = (i, n, size) => Math.floor(((i + 0.5) * size) / n);

test("canvas is the requested size and reports the version", () => {
  for (const size of [1, 29, 100, 256, 333, 1024]) {
    const { canvas, version: v } = QR.makeCanvas("hello", { size });
    assert.equal(canvas.width, size);
    assert.equal(canvas.height, size);
    assert.equal(v, 1);
  }
  assert.equal(QR.makeCanvas("x".repeat(300), { ec: "H" }).version, version("x".repeat(300), "H"));
});

test("canvas modules match the matrix, and the quiet zone is background", () => {
  for (const [p, ec] of [["hello", "M"], ["https://example.com/a/longer/path?q=1", "L"], ["x".repeat(300), "H"]]) {
    const m = matrix(p, ec), n = m.length + 2 * Q;
    for (const size of [n + 1, 256, 333, 512, 1000]) {
      const { canvas } = QR.makeCanvas(p, { fg: FG, bg: BG, ec, size });
      for (let r = 0; r < n; r++) {
        for (let c = 0; c < n; c++) {
          const want = darkWithQuietZone(m, r, c) ? FG_PX : BG_PX;
          assert.deepEqual(canvas.pixel(centre(c, n, size), centre(r, n, size)), want, `size ${size} (${r},${c})`);
        }
      }
      // Whole-pixel cell edges: everything outside [edge(4), edge(n-4)) is background.
      const lo = edge(Q, n, size), hi = edge(n - Q, n, size);
      for (let a = 0; a < size; a++) {
        for (const b of [0, lo - 1, hi, size - 1]) {
          assert.deepEqual(canvas.pixel(a, b), BG_PX);
          assert.deepEqual(canvas.pixel(b, a), BG_PX);
        }
      }
    }
  }
});

test("canvas is a pixel-exact upscale when the size is a multiple of the grid", () => {
  const m = matrix("hello", "M"), n = m.length + 2 * Q;
  for (const k of [1, 3, 10]) {
    const { canvas } = QR.makeCanvas("hello", { fg: FG, bg: BG, size: n * k });
    for (let y = 0; y < n * k; y++) {
      for (let x = 0; x < n * k; x++) {
        const want = darkWithQuietZone(m, Math.floor(y / k), Math.floor(x / k)) ? FG_PX : BG_PX;
        assert.deepEqual(canvas.pixel(x, y), want);
      }
    }
  }
});

test("canvas too long throws PayloadTooLong", () => {
  assert.throws(() => QR.makeCanvas("x".repeat(3000), { ec: "L" }), QR.PayloadTooLong);
});

function bbox(canvas, f) {
  let x0 = Infinity, y0 = Infinity, x1 = -1, y1 = -1;
  for (let y = 0; y < canvas.height; y++) {
    for (let x = 0; x < canvas.width; x++) {
      if (f(canvas.pixel(x, y))) { x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y); }
    }
  }
  return x1 < 0 ? null : [x0, y0, x1, y1];
}
const isRed = p => p[0] > 200 && p[1] < 60 && p[2] < 60;

test("canvas logo is centred at 22% on a background plate", () => {
  for (const [w, h] of [[64, 64], [200, 50], [50, 200]]) {
    const logo = QR.prepareLogo(solidImage(w, h, [255, 0, 0, 255]), "red.png");
    for (const size of [256, 300, 512, 1024]) {
      const { canvas } = QR.makeCanvas("https://example.com", { fg: FG, bg: BG, ec: "H", size, logo });
      const target = Math.floor(size * QR.LOGO_RATIO);
      const s = Math.min(target / w, target / h);
      const lw = Math.max(1, Math.round(w * s)), lh = Math.max(1, Math.round(h * s));
      const pad = Math.max(2, Math.floor(target / 10));
      const [x0, y0, x1, y1] = bbox(canvas, isRed);
      assert.deepEqual([x1 - x0 + 1, y1 - y0 + 1], [lw, lh], `${w}x${h} at ${size}`);
      assert.equal(x0, Math.floor((size - lw - 2 * pad) / 2) + pad);
      assert.ok(Math.abs(x0 - (size - 1 - x1)) <= 1 && Math.abs(y0 - (size - 1 - y1)) <= 1, "centred");
      for (let i = 1; i <= pad; i++) {
        for (let t = x0 - pad; t <= x1 + pad; t++) {
          assert.deepEqual(canvas.pixel(t, y0 - i), BG_PX);
          assert.deepEqual(canvas.pixel(t, y1 + i), BG_PX);
        }
      }
      const n = matrix("https://example.com", "H").length + 2 * Q;
      assert.ok(x0 - pad > edge(Q, n, size), "plate clear of the quiet zone");
    }
  }
});

test("canvas logo's transparent pixels show the background", () => {
  const img = solidImage(64, 64, [255, 0, 0, 255]);
  for (let y = 16; y < 48; y++) for (let x = 16; x < 48; x++) img.setPixel(x, y, [0, 0, 0, 0]);
  const logo = QR.prepareLogo(img, "frame.png");
  const { canvas } = QR.makeCanvas("hole", { fg: FG, bg: BG, ec: "H", size: 1024, logo });
  assert.deepEqual(canvas.pixel(512, 512), BG_PX);
});

test("makePngBlob resolves with a PNG blob, or rejects when the browser gives none", async () => {
  const blob = await QR.makePngBlob("blob", { size: 256 });
  assert.equal(blob.type, "image/png");
  assert.equal(blob.canvas.width, 256);
  FakeCanvas.failBlob = true;
  try {
    await assert.rejects(QR.makePngBlob("blob", { size: 256 }), { message: "Couldn't make the image." });
  } finally {
    FakeCanvas.failBlob = false;
  }
  // Too much data throws at once rather than rejecting; app.js calls it inside try either way.
  assert.throws(() => QR.makePngBlob("x".repeat(3000), { ec: "L" }), QR.PayloadTooLong);
});

// ---------- logo preparation (trim, SVG copy) ----------

const art = logo => [logo.art.width, logo.art.height];

test("prepareLogo rejects an empty image", () => {
  assert.throws(() => QR.prepareLogo(new FakeCanvas(0, 10), "e.png"), { message: "empty image" });
  assert.throws(() => QR.prepareLogo(new FakeCanvas(10, 0), "e.png"), { message: "empty image" });
});

test("prepareLogo trims transparent and solid margins", () => {
  const white = solidImage(50, 40, [255, 255, 255, 255]);
  for (let y = 10; y < 20; y++) for (let x = 5; x < 30; x++) white.setPixel(x, y, [0, 0, 0, 255]);
  const a = QR.prepareLogo(white, "a.png");
  assert.deepEqual(art(a), [25, 10]);
  assert.deepEqual([a.width, a.height], [25, 10]);
  assert.equal(a.name, "a.png");
  const clear = new FakeCanvas(30, 30);
  clear.setPixel(7, 9, [10, 200, 10, 255]);
  const b = QR.prepareLogo(clear, "b.png");
  assert.deepEqual(art(b), [1, 1]);
  assert.deepEqual(b.art.pixel(0, 0), [10, 200, 10, 255]);
});

test("prepareLogo leaves images without margins or artwork alone", () => {
  const checker = new FakeCanvas(8, 8);
  for (let y = 0; y < 8; y++) for (let x = 0; x < 8; x++) checker.setPixel(x, y, (x + y) % 2 ? [255, 255, 255, 255] : [0, 0, 0, 255]);
  for (const img of [new FakeCanvas(20, 10), solidImage(1, 1, [1, 2, 3, 255]), solidImage(17, 5, [200, 30, 30, 255]), checker]) {
    assert.deepEqual(art(QR.prepareLogo(img, "x")), [img.width, img.height]);
  }
});

test("prepareLogo trim tolerance (24) and alpha (16) boundaries match the desktop app", () => {
  const grey = solidImage(30, 30, [200, 200, 200, 255]);
  grey.setPixel(3, 4, [224, 176, 200, 255]);
  assert.deepEqual(art(QR.prepareLogo(grey, "g")), [30, 30], "within tolerance: nothing cut");
  grey.setPixel(20, 25, [200, 200, 225, 255]);
  assert.deepEqual(art(QR.prepareLogo(grey, "g")), [1, 1]);

  const clear = new FakeCanvas(30, 30);
  clear.setPixel(2, 2, [255, 0, 0, 16]);
  clear.setPixel(10, 12, [255, 0, 0, 17]);
  clear.setPixel(14, 15, [255, 0, 0, 255]);
  assert.deepEqual(art(QR.prepareLogo(clear, "c")), [5, 4]);
});

test("prepareLogo keeps an SVG copy of at most 512 px", () => {
  for (const [w, h, want] of [[1200, 600, "512x256"], [600, 1200, "256x512"], [512, 512, "512x512"], [100, 40, "100x40"]]) {
    const logo = QR.prepareLogo(solidImage(w, h, [9, 9, 9, 255]), "big");
    assert.equal(logo.pngUrl, `data:image/png;base64,FAKE-${want}`, `${w}x${h}`);
    assert.deepEqual([logo.width, logo.height], [w, h], "full-size artwork kept for the PNG");
  }
});
