// Payload tests for the website. Run from the repo root:  node --test website/tests/
// Uses the same cases as the desktop app (tests/payload-vectors.json and desktop/tests/golden.json),
// so the two apps cannot drift apart. Not part of the deployed site (deploy.ps1 copies a fixed file list).
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const site = path.join(__dirname, "..");
const repo = path.join(site, "..");

// Load the vendored encoder and qr.js the way index.html does, with a bare "window".
function loadQRCore() {
  const sandbox = { TextEncoder };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  for (const f of ["vendor/qrcode.js", "qr.js"]) {
    vm.runInContext(fs.readFileSync(path.join(site, f), "utf8"), sandbox, { filename: f });
  }
  return sandbox.QRCore;
}

const QR = loadQRCore();
const readJson = p => JSON.parse(fs.readFileSync(path.join(repo, p), "utf8"));

function checkPayloads(file) {
  for (const c of readJson(file).payloads) {
    test(`${file}: ${c.note || c.kind + " " + JSON.stringify(c.fields)}`, () => {
      assert.equal(QR.buildPayload(c.kind, c.fields), c.payload);
    });
  }
}

checkPayloads("tests/payload-vectors.json");
checkPayloads("desktop/tests/golden.json");

// Only the website can receive half an emoji (a lone surrogate from a broken paste):
// Rust strings cannot hold one. It must become U+FFFD instead of throwing.
test("a lone surrogate in an email subject becomes U+FFFD", () => {
  assert.equal(
    QR.buildPayload("email", { to: "a@b.c", subject: "lone \uD83D surrogate" }),
    "mailto:a@b.c?subject=lone%20%EF%BF%BD%20surrogate"
  );
});
