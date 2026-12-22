# Version numbers

The app uses `MAJOR.MINOR.PATCH` (for example `1.0.7`). Each part is a whole number that only goes up.
When a part goes up, every part to its right goes back to 0 (`1.0.7` -> `1.1.0` -> `2.0.0`).

## MAJOR: `x.0.0`

Raise it for a big change that people will notice as a different app, or that breaks what they had:

- A redesign of the whole interface or a new way of working.
- Saved settings, files or codes from older versions stop working.
- Dropping support for something people relied on (for example Windows 10).

Example: `1.4.2` -> `2.0.0`.

## MINOR: `0.x.0`

Raise it when the app gains something new and everything old still works:

- A new feature (a new QR type, a new export format, dark mode, a logo option).
- A visible improvement to a part of the interface.
- A group of several small changes released together.

Example: `1.0.7` -> `1.1.0`.

## PATCH: `0.0.x`

Raise it for small fixes that add nothing new:

- Bug fixes (an error dialog, a wrong colour, a corner that looks off).
- Small visual touch-ups.
- A release made only to test the updater.

Example: `1.0.6` -> `1.0.7`.

## Rules of thumb

- Not sure which one? If it only fixes something, it is a patch. If it adds something, it is a minor.
- Every release the updater should offer must have a higher number than the one before it. The updater
  compares the numbers, so never reuse or lower one.
- Never change a version after publishing it. Fix forward with the next patch.

## Where to change it, every release

Since 2.0.0 the desktop app is the Rust one in `desktop/` (the 1.0.x Python app is retired, in `legacy/python-app/`).

1. `desktop/Cargo.toml`: `version = "x.y.z"` (the app reads it at build time; `build.ps1` passes it
   to the installer)
2. `desktop/packaging/installer.iss`: the fallback `#define AppVersion "x.y.z"`
3. `HANDOVER.md`: the version in the first paragraph
4. `CHANGELOG.md` (repo root): add a section for the new version at the top, and a short plain-language
   entry in the "What's new" list in `website/index.html` (the website tests fail if it is missing)
5. Build with `desktop\packaging\build.ps1` (it also signs the installer with the release key), then
   publish a GitHub release tagged `vx.y.z` with the installer, its `.sig` file and the portable zip
   attached. Without the `.sig`, installed copies won't install the update. The tag must match the Cargo.toml version.
