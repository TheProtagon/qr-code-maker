# QR code maker: desktop app (2.0.1)

The desktop app, written in Rust with a native [Slint](https://slint.dev) window. Since 2.0.0 it replaces the
Python + pywebview app (now in `../legacy/python-app`). Same features, same look, same installer identity.

| | Python 1.0.8 | Rust 2.0.0 |
|---|---|---|
| Window visible after launch | about 3.7 s | about 0.1–0.3 s |
| Memory | about 231 MB, 7 processes (WebView2) | about 7 MB, 1 process |
| Installer | about 20 MB | 7.2 MB |
| Needs | WebView2 | nothing: one exe, static C runtime, software rendering (no GPU driver needed) |

Measured on the development PC, 2026-12-20.

## Layout

| Path | What it is |
|---|---|
| `src/core.rs` | All QR logic, a port of `legacy/python-app/qr_core.py`: payloads, PNG/SVG, logo trim, contrast. |
| `src/updater.rs` | GitHub Releases update check and verified installer download, a port of `legacy/python-app/updater.py`. |
| `src/main.rs` | Window setup and everything the buttons do. `APP_VERSION` comes from `Cargo.toml`. |
| `src/win.rs` | Windows helpers: clipboard, theme, squircle corners, frame guard, color dialog. |
| `ui/app.slint` | The whole interface (light/dark, stacks below 620 px). |
| `tests/` | `cargo test` integration tests, one file per area: `payloads.rs` (compared with the Python app's `golden.json` and the shared cases in `../tests/payload-vectors.json`, which the website runs too, plus property-style round trips), `matrix.rs` (versions, capacity limits, QR patterns), `colors.rs`, `render.rs` (PNG/SVG pixels, quiet zone, logo placement), `logo.rs` (`load_logo`, `trim_logo`), `updater.rs` (release checks, signatures with throwaway test keys, Skip/Later). `common/` holds shared helpers. |
| `examples/render_samples.rs` | Writes sample PNG/SVG files for a decode check with a phone or OpenCV. |
| `packaging/` | `build.ps1` (one-command build), `installer.iss` (Inno Setup), icons. |

## Run and test

```powershell
cargo run
```

```powershell
cargo test
```

Runs every test file in `tests/` plus the unit test in `src/updater.rs`; `cargo test --test render` runs one
file. Tests marked `#[ignore = "BUG: ..."]` show a known bug; run them with `cargo test -- --ignored`.
New payload edge cases go in `../tests/payload-vectors.json`, so the website checks them too.

## Build the installer

Needs Rust (`winget install Rustlang.Rustup`, plus Visual Studio Build Tools with the C++ workload) and
Inno Setup 6.

```powershell
powershell -ExecutionPolicy Bypass -File packaging\build.ps1
```

Output in `dist\installer\`: `QRCodeMaker-Setup-X.Y.Z.exe` and `QRCodeMaker-X.Y.Z-portable.zip`.

## Notes

- **Same AppId as the Python app**, so Setup upgrades an installed 1.0.x in place and removes its
  `_internal` folder. The updater in 1.0.x finds `QRCodeMaker-Setup-2.0.0.exe` by the same name pattern.
- **Frameless window:** the corners are cut with `SetWindowRgn`. That turns off DWM's frame drawing, so
  `win::guard_frame` stops Windows from painting a classic title bar over the app (after dialogs, while
  dragging). The native window exists only once the event loop runs, so `main.rs` waits for its handle.
- **Colors:** the swatch opens the Windows color dialog; the hex box takes `#rrggbb`.
- **Fonts:** icons use Segoe MDL2 Assets, which ships with Windows 10 and 11.
