# Changelog

Newest first. Desktop app versions are `x.y.z` (tag `vx.y.z`); website changes are listed under the
service-worker cache number (`web x.y.z`, tag `web-vx.y.z`). Rules for the numbers: `docs/VERSIONING.md`.

Folder names changed on 2026-12-20 (after 2.0.0): `Rust rewrite/` is now `desktop/`, `Local/` is now
`legacy/python-app/`, and the Thai guides are in `docs/`. Entries below use the names of their time.

## web 1.2.0 - 2026-12-22

- "What's new" bar under the card: click it to open a short, plain-language version of this file
  (`<details>` in `index.html`, no script). It links here for the full text.
- New test: every version in this file must be in that list, and the newest website version must match
  the service-worker cache. Cache is `qr-maker-web-1.2.0`.

## 2.1.0 - 2026-12-20

New QR types, a command-line tool and a full test suite.

- Two new types: **Location** (a map pin, `geo:` with an optional place name) and **Event** (a calendar
  entry, all-day or with times). Bad coordinates and dates get a clear message in the preview area.
- Tabs and forms are built from one list of types (`src/payload.rs`), so the window now has 7 tabs;
  at the default width they wrap onto two rows.
- Fix: Japanese text could scan as different characters. Some of it was stored in Shift JIS kanji mode;
  any non-ASCII text is now stored as plain UTF-8 bytes, like the website.
- Fix: a Wi-Fi name or other field pasted with an invisible byte-order mark (U+FEFF) kept it, so phones
  looked for the wrong network. Both apps now trim the same characters.
- A misspelled or unknown field, or an unknown Wi-Fi security value, is now an error instead of
  silently giving an empty field.
- New `qr-cli` command-line tool (not in the installer yet): single codes and CSV batches. See
  `desktop/README.md`.
- Tests: 137 desktop tests, split by area, including codes decoded again with an independent reader;
  the website has 131. Shared case files in `tests/` keep both apps' answers identical, and GitHub
  Actions runs both suites on every push. Explainer: `docs/test-suite.html`.

## web 1.1.0 - 2026-12-20

- Location and Event codes, the same as the desktop app, with the same error messages.
- Tabs and forms are built from the type list in `qr.js` instead of hand-written HTML.
- Same trimming fix as the desktop app (U+0085 is now trimmed too); unknown fields are an error.
- "Get the Windows app" downloads the 2.1.0 installer.

## 2.0.1 - 2026-12-20

Security release. The first version that checks update signatures; 2.0.0 updates to it the usual way.

- Updates are now signed. The app installs an update only if its `.sig` file verifies against the
  release key built into the app (Ed25519), covering the file, its SHA-256, its name and its version.
  Before, the checksum came from the same GitHub reply as the download, so anyone who took over the
  GitHub account or a release could ship their own installer. An old installer can't be relabelled
  as a newer version either.
- The installer download address must be exactly this repo's release file for the tagged version (no
  `..`, `%2e`, backslashes or queries); redirects to plain http are refused; downloads are size-capped.
- The downloaded installer is hashed from disk through a handle that stops other programs from
  changing or replacing it before it starts, in a new empty temp folder.
- The release page link from GitHub is only opened if it is this repo's release page (it goes to the
  Windows shell, so a crafted `file:` or program path could otherwise run something).
- Logo images are capped at 12000 px and 256 MB while decoding.
- vCard: line breaks pasted into phone, email or website no longer start extra card fields; `\r\n`
  in name and company is escaped like `\n`.

## web 1.0.9 - 2026-12-20

- Security headers via `_headers` (Content-Security-Policy allowing only the site's own files,
  nosniff, no referrer, no framing). `deploy.ps1` uploads it.
- Same vCard line-break fix as the desktop app.
- "Get the Windows app" now downloads the signed 2.0.1 installer.

## web 1.0.8 - 2026-12-20

- Phone-width fix: the top bar's links move under the title instead of squeezing "QR code maker" and
  "Get the Windows app" onto three lines each, and the Rust note sits below the card instead of over
  the status bar. Service-worker cache is `qr-maker-web-1.0.8`.

## web 1.0.7 - 2026-12-20

- New look: warm cream or charcoal page, deep teal top bar and selected states, and yellow as the one
  accent (the PNG button, which is now the main action). One type scale (13/14/16/24 px), typed text at
  16 px, and the cursor starts in the text box on desktop.
- A small "New: desktop app, rebuilt in Rust" note under the card. It downloads the installer and can
  be dragged anywhere on screen.
- Switching tabs slides the card to the new form's height instead of jumping.
- Shorter wording; the light/dark switch is an icon. Service-worker cache is `qr-maker-web-1.0.7`.

## web 1.0.6 - 2026-12-20

- "Get the Windows app" now downloads the 2.0.0 installer (`deploy.ps1` takes it from
  `Rust rewrite\dist\installer`); its tooltip says about 7 MB. Service-worker cache is `qr-maker-web-1.0.6`.

## 2.0.0 - 2026-12-20

The desktop app is rewritten in Rust with a native window (`Rust rewrite/`). Same features and look.

- **Opens in about 0.3 s instead of about 3.7 s, and uses about 7 MB of memory instead of about 231 MB.**
- **No WebView2 needed.** The app is one exe with no runtime to install, and it draws with software
  rendering, so it also runs on PCs with basic graphics drivers, virtual machines and Remote Desktop.
- **The installer shrinks from about 20 MB to 7.2 MB.** It upgrades 1.0.x in place and removes the old
  Python files.
- **Colors:** each color has a hex box beside its swatch. The swatch opens the Windows color dialog.
- **Window:** double-click the title bar to maximize or restore. A maximized window fills the screen
  above the taskbar, with square corners; dragging the bar restores it. At high display scaling (150%
  on a 1080p screen) the window shrinks at startup to fit the screen.
- Hex boxes accept `FF0000`, ` #ff0000 ` and capitals. With a logo, the "too much text" message says
  to remove the logo (error correction is locked then). Narrow windows keep Check for updates as an icon.
- **Upgrading from 1.0.x:** tested end to end with the 1.0.8 app's own updater code: it finds 2.0.0,
  checks the SHA-256, the installer closes the open Python app, removes `_internal` and the old WebView2
  cache, keeps the shortcuts and reopens the new app in about 1 s. Remembered "Skip"/"Later" choices
  start fresh: the Python app deleted its data folder (with `update.json`) whenever it closed (pywebview
  private mode), so 1.0.x never kept them past a restart. 2.0.0 keeps them, and recreates the folder if
  a closing 1.0.x copy removes it during the switch. After an all-users install the updater reopens the
  app as the normal user, not elevated.
- The payloads are identical to 1.0.8 (checked against the Python code), and all codes decode with OpenCV.

## web 1.0.5 - 2026-12-19

- **"Get the Windows app" now downloads the installer from the website itself** (`QRCodeMaker-Setup.exe`,
  hosted on Cloudflare Pages), not a GitHub page. A small "GitHub" link next to it is for people who want
  the portable zip or the source. `deploy.ps1` copies the newest installer into the upload; the service
  worker never caches `.exe` files. Service-worker cache is `qr-maker-web-1.0.5`.

## 1.0.8 / web 1.0.4 - 2026-12-19

Bug-fix release found by a full sweep of the desktop app and the website. Nothing new is added.

### Desktop app
- **Logo size now matches everywhere.** A small logo used to keep its own pixel size, so it took 18% of
  the preview, 10% of a 1024 px PNG and 5% of a 2048 px PNG, while the SVG used 22%. The logo is now
  scaled to the same 22% of the code at every size, in the preview, the PNG and the SVG.
- **Photos used as a logo keep their orientation.** A picture with a rotation flag (most phone photos)
  showed sideways; it now shows upright, as on the website.
- **Very large images as a logo** show "Couldn't open that image" instead of failing silently.

### Website
- **Long numbers and capital-letter text now fit.** The site only used byte encoding, so 2500 digits
  showed "Too much text" where the desktop app made a code. It now picks the densest encoding (numeric or
  alphanumeric) when the text allows it, and shows the same version number as the desktop app.
- **A broken paste no longer freezes the preview.** Text containing half an emoji (a lone surrogate) in
  the Email fields made the preview stop updating; it is now cleaned before encoding.
- Service-worker cache renamed to `qr-maker-web-1.0.4`, so returning visitors get the fixed files.

### Checked, no change needed
- The live website matches the files in the repo.
- The GitHub release feed the updater reads is valid (installer and checksum present).
- Text, Wi-Fi, Contact, Email and SMS produce identical text on the website and in the desktop app.
