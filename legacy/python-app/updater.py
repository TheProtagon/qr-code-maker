"""Update check and installer download, using GitHub Releases. No UI code here.

The app asks GitHub for the latest release of REPO, compares its tag (v1.2.3) with APP_VERSION and,
if the user agrees, downloads the Setup .exe, checks its SHA-256 against the value GitHub reports for
the file, and runs it silently. Only files from this repository's release downloads are accepted.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
import tempfile
import time
import urllib.request

REPO = "TheProtagon/qr-code-maker"
API_URL = f"https://api.github.com/repos/{REPO}/releases/latest"
DOWNLOAD_PREFIX = f"https://github.com/{REPO}/releases/download/"
SNOOZE_SECONDS = 24 * 3600
TIMEOUT = 8


class UpdateError(Exception):
    pass


def parse_version(text: str) -> tuple[int, ...] | None:
    m = re.fullmatch(r"v?(\d+(?:\.\d+){1,3})", (text or "").strip())
    return tuple(int(p) for p in m.group(1).split(".")) if m else None


def _get(url: str, accept: str | None = None):
    headers = {"User-Agent": "QR-code-maker-updater"}
    if accept:
        headers["Accept"] = accept
    return urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=TIMEOUT)


def fetch_latest() -> dict | None:
    """The latest release as {version, page, installer: {url, sha256}} or None if it has no installer."""
    try:
        with _get(API_URL, "application/vnd.github+json") as resp:
            data = json.load(resp)
    except Exception as exc:  # no internet, rate limit, repo not public...
        raise UpdateError("Couldn't reach the update server. Check the internet connection.") from exc
    version = parse_version(data.get("tag_name", ""))
    if not version:
        raise UpdateError("The latest release has no version number.")
    installer = None
    for asset in data.get("assets", []):
        name, url = asset.get("name", ""), asset.get("browser_download_url", "")
        digest = str(asset.get("digest") or "")
        if re.fullmatch(r"QRCodeMaker-Setup-[\d.]+\.exe", name) and url.startswith(DOWNLOAD_PREFIX):
            installer = {"url": url, "sha256": digest[7:].lower() if digest.startswith("sha256:") else ""}
    return {"version": version, "text": ".".join(map(str, version)),
            "page": data.get("html_url") or f"https://github.com/{REPO}/releases/latest",
            "installer": installer}


def download_and_run(installer: dict) -> None:
    """Download the installer, verify it, start it silently. The caller must then quit the app."""
    url, expected = installer["url"], installer["sha256"]
    if not url.startswith(DOWNLOAD_PREFIX):
        raise UpdateError("The download address isn't trusted.")
    if not expected:
        raise UpdateError("The release has no checksum, so it can't be verified. Download it from the web page instead.")
    folder = tempfile.mkdtemp(prefix="qrmaker-update-")
    path = os.path.join(folder, os.path.basename(url))
    sha = hashlib.sha256()
    try:
        with _get(url) as resp, open(path, "wb") as out:
            while chunk := resp.read(1 << 16):
                sha.update(chunk)
                out.write(chunk)
    except Exception as exc:
        raise UpdateError("The download failed. Try again later.") from exc
    if sha.hexdigest() != expected:
        os.remove(path)
        raise UpdateError("The download didn't match its checksum, so it was not installed.")
    flags = 0x00000008 | 0x00000200  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: outlive the app
    subprocess.Popen([path, "/SILENT", "/NOCANCEL", "/relaunch=1"], creationflags=flags, close_fds=True)


# ---------- remembered choices (Skip this version, Later) ----------

class Prefs:
    def __init__(self, folder: str):
        self._path = os.path.join(folder, "update.json")
        try:
            with open(self._path, encoding="utf-8") as fh:
                self._d = json.load(fh)
        except (OSError, ValueError):
            self._d = {}

    def _save(self) -> None:
        try:
            with open(self._path, "w", encoding="utf-8") as fh:
                json.dump(self._d, fh)
        except OSError:
            pass

    def hidden(self, version_text: str) -> bool:
        return self._d.get("skip") == version_text or time.time() < self._d.get("snooze_until", 0)

    def skip(self, version_text: str) -> None:
        self._d["skip"] = version_text
        self._save()

    def snooze(self) -> None:
        self._d["snooze_until"] = time.time() + SNOOZE_SECONDS
        self._save()
