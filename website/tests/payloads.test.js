// Payload tests for the website. Run from the repo root:  node --test "website/tests/*.test.js"
// Uses the same cases as the desktop app (tests/payload-vectors.json and desktop/tests/golden.json),
// so the two apps cannot drift apart. Not part of the deployed site (deploy.ps1 copies a fixed file list).
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { loadQRCore, readJson, rng } = require("./helpers.js");

const QR = loadQRCore();

function checkPayloads(file) {
  for (const c of readJson(file).payloads) {
    test(`${file}: ${c.note || c.kind + " " + JSON.stringify(c.fields)}`, () => {
      if (c.error !== undefined) {
        assert.throws(() => QR.buildPayload(c.kind, c.fields),
                      e => e instanceof QR.InvalidInput && e.message === c.error);
      } else {
        assert.equal(QR.buildPayload(c.kind, c.fields), c.payload);
      }
    });
  }
}

checkPayloads("tests/payload-vectors.json");
checkPayloads("desktop/tests/golden.json");

// The form schema must match the desktop app's (both are compared with this file).
test("schema matches tests/payload-kinds.json", () => {
  // Round-trip through JSON: the sandbox's arrays come from another realm.
  const got = JSON.parse(JSON.stringify(QR.KINDS));
  const want = readJson("tests/payload-kinds.json").kinds;
  assert.equal(got.length, want.length, "number of kinds");
  want.forEach((w, i) => assert.deepEqual(got[i], w, `kind ${w.id}`));
});

// Only the website can receive half an emoji (a lone surrogate from a broken paste):
// Rust strings cannot hold one. It must become U+FFFD instead of throwing.
test("a lone surrogate in an email subject becomes U+FFFD", () => {
  assert.equal(
    QR.buildPayload("email", { to: "a@b.c", subject: "lone \uD83D surrogate" }),
    "mailto:a@b.c?subject=lone%20%EF%BF%BD%20surrogate"
  );
});

test("a lone surrogate in any field becomes U+FFFD", () => {
  assert.equal(QR.buildPayload("email", { to: "a@b.c", body: "\uDE00x" }), "mailto:a@b.c?body=%EF%BF%BDx");
  assert.equal(QR.buildPayload("wifi", { ssid: "A\uD800", pw: "\uDC00" }), "WIFI:T:WPA;S:A\uFFFD;P:\uFFFD;;");
  assert.equal(QR.buildPayload("text", { v: "\uD83D" }), "\uFFFD");
  assert.equal(QR.buildPayload("contact", { name: "\uDBFF" }), "BEGIN:VCARD\nVERSION:3.0\nFN:\uFFFD\nN:\uFFFD;;;;\nEND:VCARD");
  // A whole emoji is not touched.
  assert.equal(QR.buildPayload("text", { v: "\uD83D\uDE00" }), "\uD83D\uDE00");
});

test("an unknown type throws", () => {
  for (const kind of ["", "url", "vcard", "Wifi", "WIFI", "text ", "geo", undefined]) {
    assert.throws(() => QR.buildPayload(kind, { v: "x" }), { message: "Unknown type: " + kind }, String(kind));
  }
});

test("missing fields count as empty", () => {
  for (const { id: kind } of QR.KINDS) {
    assert.equal(QR.buildPayload(kind, {}), "", kind);
    assert.equal(QR.buildPayload(kind), "", kind + " without a fields object");
  }
});

// A field the type doesn't have is an error (a misspelling would otherwise vanish silently);
// the first unknown name in sorted order is reported, the same as the desktop app.
test("fields of other types are an error", () => {
  const f = { ssid: "Home", v: "text", to: "a@b.c", name: "N", phone: "1" };
  for (const [kind, first] of [["wifi", "name"], ["text", "name"], ["email", "name"], ["sms", "name"], ["contact", "ssid"]]) {
    assert.throws(() => QR.buildPayload(kind, f),
                  e => e instanceof QR.InvalidInput && e.message === `Unknown field for ${kind}: ${first}`, kind);
  }
});

test("only v, pw, body and msg keep surrounding whitespace", () => {
  const pad = s => ` \t${s}\uFEFF\n`;
  assert.equal(QR.buildPayload("text", { v: pad("t") }), pad("t"));
  assert.equal(QR.buildPayload("wifi", { ssid: pad("S"), pw: pad("P"), sec: pad("WEP") }), `WIFI:T:WEP;S:S;P:${pad("P")};;`);
  assert.equal(
    QR.buildPayload("email", { to: pad("a@b.c"), subject: pad("s"), body: pad("b") }),
    "mailto:a@b.c?subject=s&body=%20%09b%EF%BB%BF%0A"
  );
  assert.equal(QR.buildPayload("sms", { phone: pad("1"), msg: pad("m") }), `SMSTO:1:${pad("m")}`);
  assert.equal(
    QR.buildPayload("contact", { name: pad("N"), phone: pad("1"), email: pad("e"), org: pad("O"), url: pad("u") }),
    "BEGIN:VCARD\nVERSION:3.0\nFN:N\nN:N;;;;\nORG:O\nTEL:1\nEMAIL:e\nURL:u\nEND:VCARD"
  );
});

test("individual builders and their defaults", () => {
  assert.equal(QR.buildWifi("", "pw"), "");
  assert.equal(QR.buildWifi("Net", "pw"), "WIFI:T:WPA;S:Net;P:pw;;", "security defaults to WPA");
  assert.equal(QR.buildWifi("Net", "pw", "WPA", true), "WIFI:T:WPA;S:Net;P:pw;H:true;;");
  assert.equal(QR.buildWifi("Net", "pw", "None", true), "WIFI:T:nopass;S:Net;H:true;;");
  assert.equal(QR.buildWifi(" Net ", " pw "), "WIFI:T:WPA;S: Net ;P: pw ;;", "the builder itself does not trim");
  assert.equal(QR.buildVcard(""), "");
  assert.equal(QR.buildVcard("", "", "", "", "x"), "BEGIN:VCARD\nVERSION:3.0\nFN:\nN:;;;;\nURL:x\nEND:VCARD");
  assert.equal(QR.buildVcard("a\rb"), "BEGIN:VCARD\nVERSION:3.0\nFN:a\\nb\nN:a\\nb;;;;\nEND:VCARD");
  assert.equal(QR.buildEmail("a@b.c"), "mailto:a@b.c");
  assert.equal(QR.buildEmail("", "s", "b"), "");
  assert.equal(QR.buildEmail("a@b.c", "", "b"), "mailto:a@b.c?body=b");
  assert.equal(QR.buildSms("555"), "SMSTO:555:");
  assert.equal(QR.buildSms("", "hi"), "");
});

test("quote matches Python's urllib.parse.quote", () => {
  const q = s => QR.buildEmail("a@b.c", "", s).slice("mailto:a@b.c?body=".length);
  assert.equal(q("AZaz09_.-~/"), "AZaz09_.-~/");
  assert.equal(q(" +&=?#%"), "%20%2B%26%3D%3F%23%25");
  assert.equal(q("!'()*"), "%21%27%28%29%2A");
  assert.equal(q("é"), "%C3%A9");
  assert.equal(q("\0\x7f"), "%00%7F");
});

// The contrast ratio behind the "too close to scan" warning must match the desktop app and Python.
test("contrast matches Python (golden.json)", () => {
  for (const c of readJson("desktop/tests/golden.json").contrast) {
    assert.ok(Math.abs(QR.contrastRatio(c.fg, c.bg) - c.ratio) < 1e-9, `${c.fg} on ${c.bg}`);
  }
});

test("contrast known values, symmetry and range", () => {
  const close = (a, b, tol) => Math.abs(a - b) <= tol;
  assert.ok(close(QR.contrastRatio("#000000", "#ffffff"), 21, 1e-9));
  assert.ok(close(QR.contrastRatio("#777777", "#FFFFFF"), 4.48, 0.005));
  assert.ok(close(QR.contrastRatio("#0000ff", "#ffffff"), 8.59, 0.005));
  const colors = ["#000000", "#ffffff", "#123456", "#FEDCBA", "#808080", "#ff0000", "#00ff00", "#0000ff"];
  for (const a of colors) {
    assert.ok(close(QR.contrastRatio(a, a), 1, 1e-12));
    for (const b of colors) {
      const x = QR.contrastRatio(a, b);
      assert.equal(x, QR.contrastRatio(b, a));
      assert.ok(x >= 1 && x <= 21 + 1e-9);
    }
  }
});

// ---------- property-style round trips (fixed seeds, so failures reproduce) ----------

// Same rule as trimField in qr.js and strip() in desktop/src/core.rs.
const trimmed = s => s.replace(/^[\s\u0085]+|[\s\u0085]+$/g, "");

function parseWifi(payload) {
  assert.ok(payload.startsWith("WIFI:") && payload.endsWith(";;"), payload);
  const body = payload.slice(5, -2);
  const out = [];
  let cur = "", esc = false;
  for (const ch of body) {
    if (esc) {
      assert.ok("\\;,:\"".includes(ch), `unexpected escape of ${JSON.stringify(ch)}`);
      cur += ch; esc = false;
    } else if (ch === "\\") esc = true;
    else if (ch === ";") { out.push(cur); cur = ""; }
    else if (ch === "," || ch === "\"" || (ch === ":" && cur.includes(":"))) assert.fail(`unescaped ${ch} in ${payload}`);
    else cur += ch;
  }
  assert.ok(!esc, "dangling backslash");
  out.push(cur);
  return out.map(f => [f.slice(0, f.indexOf(":")), f.slice(f.indexOf(":") + 1)]);
}

test("Wi-Fi escaping round-trips for random strings", () => {
  const r = rng(1);
  for (let i = 0; i < 3000; i++) {
    const ssid = r.trickyString(12), pw = r.trickyString(12);
    const got = QR.buildPayload("wifi", { ssid, pw });
    if (!trimmed(ssid)) { assert.equal(got, ""); continue; }
    assert.deepEqual(parseWifi(got), [["T", "WPA"], ["S", trimmed(ssid)], ["P", pw]], JSON.stringify({ ssid, pw }));
  }
});

function unescapeVcard(v) {
  return v.replace(/\\(.)/g, (_, c) => {
    if (c === "n") return "\n";
    assert.ok("\\,;".includes(c), `bad escape \\${c}`);
    return c;
  });
}

test("vCard escaping round-trips and keeps one field per line", () => {
  const r = rng(2);
  const nl = s => s.replace(/\r\n?/g, "\n");
  for (let i = 0; i < 3000; i++) {
    const [name, phone, email, org, url] = Array.from({ length: 5 }, () => r.trickyString(10));
    const got = QR.buildPayload("contact", { name, phone, email, org, url });
    const t = [name, phone, email, org, url].map(trimmed);
    if (t.every(s => !s)) { assert.equal(got, ""); continue; }
    assert.ok(!got.includes("\r"));
    const lines = got.split("\n");
    const optional = [t[3], t[1], t[2], t[4]].filter(Boolean).length;
    assert.equal(lines.length, 5 + optional, JSON.stringify(got));
    assert.equal(unescapeVcard(lines[2].slice(3)), nl(t[0]));
    assert.equal(unescapeVcard(lines[3].slice(2, -4)), nl(t[0]));
    let k = 4;
    for (const [prefix, value, escaped] of [["ORG:", t[3], true], ["TEL:", t[1], false], ["EMAIL:", t[2], false], ["URL:", t[4], false]]) {
      if (!value) continue;
      assert.ok(lines[k].startsWith(prefix), `${prefix} in ${JSON.stringify(got)}`);
      const v = lines[k].slice(prefix.length);
      assert.equal(escaped ? unescapeVcard(v) : v, escaped ? nl(value) : value.replace(/[\r\n]/g, ""));
      k++;
    }
  }
});

test("email round-trips and uses only safe characters", () => {
  const r = rng(3);
  for (let i = 0; i < 2000; i++) {
    const subject = r.trickyString(12), body = r.trickyString(12);
    const got = QR.buildPayload("email", { to: "a@b.c", subject, body });
    const rest = got.slice("mailto:a@b.c".length);
    const parsed = {};
    if (rest) {
      assert.equal(rest[0], "?");
      for (const pair of rest.slice(1).split("&")) {
        const [k, v, extra] = pair.split("=");
        assert.equal(extra, undefined, "no raw = in a value");
        assert.match(v, /^[A-Za-z0-9_.\-~/%]*$/);
        for (const [, h] of v.matchAll(/%(..)/g)) assert.match(h, /^[0-9A-F]{2}$/, "uppercase hex");
        parsed[k] = decodeURIComponent(v);
      }
    }
    assert.equal(parsed.subject, trimmed(subject) || undefined);
    assert.equal(parsed.body, body || undefined);
  }
});

test("text and SMS message are never changed", () => {
  const r = rng(4);
  for (let i = 0; i < 2000; i++) {
    const s = r.trickyString(20);
    assert.equal(QR.buildPayload("text", { v: s }), s);
    assert.equal(QR.buildPayload("sms", { phone: "1", msg: s }), "SMSTO:1:" + s);
  }
});
