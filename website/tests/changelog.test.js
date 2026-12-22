// The "What's new" list in index.html is a hand-written short version of CHANGELOG.md.
// These tests catch a release that was added to one but not the other.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const site = path.join(__dirname, "..");
const read = (...p) => fs.readFileSync(path.join(site, ...p), "utf8");
const html = read("index.html");

// Headings look like "## 2.1.0 - date", "## web 1.1.0 - date" or "## 1.0.8 / web 1.0.4 - date".
const released = [...read("..", "CHANGELOG.md").matchAll(/^## (.+?) - \d{4}-\d\d-\d\d\s*$/gm)]
  .flatMap(m => m[1].split(" / "))
  .map(v => (v.startsWith("web ") ? { app: "web", version: v.slice(4) } : { app: "desktop", version: v }));

const listed = [...html.matchAll(/data-app="(\w+)" data-versions="([^"]+)"/g)]
  .flatMap(m => m[2].split(" ").map(version => ({ app: m[1], version })));

const byVersion = (a, b) => a.localeCompare(b, "en", { numeric: true });
const newest = (list, app) => list.filter(x => x.app === app).map(x => x.version).sort(byVersion).at(-1);

test("every version in CHANGELOG.md is in the What's new list", () => {
  assert.ok(released.length > 10, "CHANGELOG.md headings were not recognised");
  const have = new Set(listed.map(x => `${x.app} ${x.version}`));
  assert.deepEqual(released.map(x => `${x.app} ${x.version}`).filter(v => !have.has(v)), []);
});

test("no version is listed twice", () => {
  const all = listed.map(x => `${x.app} ${x.version}`);
  assert.equal(new Set(all).size, all.length);
});

test("the What's new bar shows the newest versions", () => {
  const bar = /<span class="chnow">([^<]+)<\/span>/.exec(html)[1];
  assert.equal(bar, `Website ${newest(released, "web")} · Windows app ${newest(released, "desktop")}`);
});

test("the service-worker cache matches the newest website version", () => {
  assert.equal(/const CACHE = "qr-maker-web-([^"]+)"/.exec(read("sw.js"))[1], newest(released, "web"));
});
