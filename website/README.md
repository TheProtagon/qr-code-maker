# QR code maker: website

The browser version of the desktop app in `../desktop/`. Same look, same features, no Python and no server code:
everything runs in the visitor's browser and nothing is uploaded.

## Files

| File | What it is |
|---|---|
| `index.html`, `style.css` | The interface, copied from the 1.0.x app's `legacy/python-app/ui/`. The window became a centered card, 780 px wide. |
| `qr.js` | All QR logic (`window.QRCore`): a port of `legacy/python-app/qr_core.py`. Payload rules, PNG via canvas, SVG from the module matrix, logo, contrast check. |
| `app.js` | UI logic. Same as the desktop `app.js`, but calls `QRCore` instead of `window.pywebview.api`. |
| `sw.js` | Service worker: caches the files so the site works offline after the first visit. |
| `vendor/qrcode.js` | [qrcode-generator](https://github.com/kazuhikoarase/qrcode-generator) 1.4.4 by Kazuhiko Arase, MIT licence. Builds the module matrix. |
| `icon.svg` | Tab icon. |

## Running it

- **Open `index.html` directly.** Everything works except offline caching (service workers need http/https).
- **Local test server:** from this folder, `python -m http.server 8000`, then open http://localhost:8000.
- **Live:** https://qrcodemaker-lab.pages.dev (Cloudflare Pages, work account).
  To publish a change: `powershell -ExecutionPolicy Bypass -File website\deploy.ps1`
  (sign in once with `npx wrangler@4 login`). The script uploads only the site's files, not this README.

## Tests

From the repo root: `node --test "website/tests/*.test.js"` (no npm packages needed). It loads `qr.js` in a
`vm` sandbox, like `index.html` does:

- `payloads.test.js` runs the same payload cases as the desktop app (`tests/payload-vectors.json` and
  `desktop/tests/golden.json`), so the two can't drift apart, plus errors, defaults and property-style round trips.
- `render.test.js` checks the module matrix (versions, capacity limits, QR patterns), the SVG, and the canvas
  drawing and logo trim through a small software canvas (`FakeCanvas` in `helpers.js`).

When you change how a payload is built, add a case to `tests/payload-vectors.json` and run both this and
`cargo test` in `desktop/`.

The tabs and forms are built by `app.js` from the schema in `qr.js` (`QRCore.KINDS`), which must match
`tests/payload-kinds.json` and the desktop app's `src/payload.rs`; `payloads.test.js` checks that too.

The "What's new" list in `index.html` is a short version of `CHANGELOG.md`. Add an entry for every release of the
website or the desktop app; `changelog.test.js` fails if a version is missing or the summary bar is out of date.

When you change any file, bump `CACHE` in `sw.js` (e.g. `qr-maker-web-1.0.1`) so returning visitors get the new copy. Don't list `index.html` there: Cloudflare redirects it to `/`.
The Pages project is `qrcodemaker-lab`; `deploy.ps1` doesn't need a `wrangler.jsonc`.

## Differences from the desktop app

- **Save PNG / Save SVG** open the browser's Save dialog where it has one (Chrome, Edge). Other browsers download `qr-code.png` / `qr-code.svg` to the downloads folder.
- **Copy** uses the Clipboard API. If a browser blocks it, the status bar says so and suggests saving instead.
- **Logo** is chosen with the browser's file picker. A small logo is scaled *up* to 22 % of the code in PNGs too (the desktop app only shrinks large logos), so PNG and SVG match. Empty margins (transparent edges, or a plain background matching the top-left corner) are trimmed first, with the same rule as the desktop app.
- **Version numbers** can differ by one from the desktop app for the same text: the web library always uses byte mode, while Python's `qrcode` sometimes packs digits or capitals more tightly. Both decode to the same text.

## Verified (2026-12-18)

- Payloads for all five types match `qr_core.build_payload` exactly, including escaping (`;` `,` `:` `"` `\`), non-ASCII text and emoji.
- All five types decode correctly with OpenCV as PNG (256 and 1024 px), as SVG, and with a logo: 43 images, 0 failures.
- In headless Edge: Copy puts a PNG on the clipboard that decodes; Save falls back to downloads (2048 px PNG decodes); after one visit the page reloads and makes codes with the network off.
- Not tested by hand: the real Save dialog (`showSaveFilePicker`), Safari and Firefox.

## License

GNU General Public License v3.0 or later. See the `LICENSE` file at the repository root.
Bundled and required libraries use permissive licenses (MIT, BSD) that are compatible with the GPL.
