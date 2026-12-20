//! Update check and installer download, using GitHub Releases. No UI code here.
//!
//! The app asks GitHub for the latest release of REPO, compares its tag (v1.2.3) with the app version and,
//! if the user agrees, downloads the Setup .exe and its `.sig` file, and runs the installer silently only
//! if the signature checks out against RELEASE_PUBLIC_KEY, built into the app.
//!
//! Why a signature and not just GitHub's SHA-256: the checksum comes from the same GitHub reply as the
//! download, so whoever controls the GitHub account or the release (a stolen token, say) controls both.
//! The signing key never leaves the developer's PC (see examples/release_key.rs), so a hijacked release
//! can't produce a valid `.sig`. The signature also covers the version and file name, so an old signed
//! installer can't be replayed as a newer version.

use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const REPO: &str = "TheProtagon/qr-code-maker";
/// Ed25519 public key of the release signing key (hex). Made with `release_key new`.
pub const RELEASE_PUBLIC_KEY: &str = "2179f3502cef36e615fcee86beb5955b87c8ae87101cd95f26e556079a7fa027";
const SNOOZE_SECONDS: f64 = 24.0 * 3600.0;
const TIMEOUT: Duration = Duration::from_secs(8);
const MAX_JSON: u64 = 1 << 20; // the release JSON is a few KB
const MAX_SIG: u64 = 1024; // 128 hex characters and a newline
const MAX_INSTALLER: u64 = 200 << 20; // the installer is about 7 MB

fn api_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}
fn download_prefix() -> String {
    format!("https://github.com/{REPO}/releases/download/")
}
fn releases_page_prefix() -> String {
    format!("https://github.com/{REPO}/releases/")
}

#[derive(Debug, Clone)]
pub struct UpdateError(pub String);
impl std::fmt::Display for UpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
fn err<T>(msg: &str) -> Result<T, UpdateError> {
    Err(UpdateError(msg.to_string()))
}

/// "v1.2.3" or "1.2" -> [1, 2, 3]; 2 to 4 numeric parts, like the Python regex.
pub fn parse_version(text: &str) -> Option<Vec<u32>> {
    let t = text.trim();
    let t = t.strip_prefix('v').unwrap_or(t);
    let parts: Vec<&str> = t.split('.').collect();
    if !(2..=4).contains(&parts.len()) {
        return None;
    }
    parts
        .iter()
        .map(|p| {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                None
            } else {
                p.parse().ok()
            }
        })
        .collect()
}

pub fn version_text(v: &[u32]) -> String {
    v.iter().map(u32::to_string).collect::<Vec<_>>().join(".")
}

/// The exact text the release signature covers. One line per field, so no field can spill into another.
pub fn signed_message(version: &str, file_name: &str, sha256_hex: &str) -> Result<String, UpdateError> {
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic());
    if !ok(version) || !ok(file_name) || sha256_hex.len() != 64 || !sha256_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return err("Bad release details.");
    }
    Ok(format!(
        "qr-code-maker release v1\nversion={version}\nfile={file_name}\nsha256={}\n",
        sha256_hex.to_ascii_lowercase()
    ))
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// True if `sig_hex` is a valid signature by RELEASE_PUBLIC_KEY over this version, file and hash.
pub fn verify_signature(version: &str, file_name: &str, sha256_hex: &str, sig_hex: &str) -> bool {
    verify_with_key(RELEASE_PUBLIC_KEY, version, file_name, sha256_hex, sig_hex)
}

pub fn verify_with_key(key_hex: &str, version: &str, file_name: &str, sha256_hex: &str, sig_hex: &str) -> bool {
    let Some(key) = unhex(key_hex).and_then(|v| <[u8; 32]>::try_from(v).ok()) else { return false };
    let Ok(key) = VerifyingKey::from_bytes(&key) else { return false };
    let Some(sig) = unhex(sig_hex).and_then(|v| <[u8; 64]>::try_from(v).ok()) else { return false };
    let Ok(msg) = signed_message(version, file_name, sha256_hex) else { return false };
    key.verify_strict(msg.as_bytes(), &Signature::from_bytes(&sig)).is_ok()
}

#[derive(Debug, Clone)]
pub struct Installer {
    pub name: String,
    pub url: String,
    /// GitHub's own SHA-256 of the file, if it reports one. Checked too, but the signature is what counts.
    pub sha256: String,
    pub sig_url: String,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: Vec<u32>,
    pub text: String,
    pub page: String,
    pub installer: Option<Installer>,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(TIMEOUT)
        .https_only(true) // never follow a redirect to plain http
        .redirects(5)
        .user_agent("QR-code-maker-updater")
        .build()
}

fn is_setup_name(name: &str) -> bool {
    // QRCodeMaker-Setup-[\d.]+\.exe
    name.strip_prefix("QRCodeMaker-Setup-")
        .and_then(|r| r.strip_suffix(".exe"))
        .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
}

/// A release download address of this repository for exactly this file name: prefix + one plain tag
/// segment + "/" + name. Rejects anything that could walk out of the repo (`..`, `%2e`, `\`) or carry
/// a query.
fn is_release_download(url: &str, name: &str) -> bool {
    let Some(rest) = url.strip_prefix(&download_prefix()) else { return false };
    let Some((tag, file)) = rest.split_once('/') else { return false };
    let plain = |s: &str| {
        !s.is_empty() && s != "." && s != ".." && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
    };
    plain(tag) && file == name && plain(file)
}

/// Read a release JSON as GitHub returns it.
pub fn parse_release(data: &Value) -> Result<Release, UpdateError> {
    let Some(version) = parse_version(data["tag_name"].as_str().unwrap_or("")) else {
        return err("The latest release has no version number.");
    };
    let text = version_text(&version);
    let assets: Vec<&Value> = data["assets"].as_array().into_iter().flatten().collect();
    let url_of = |name: &str| {
        assets
            .iter()
            .filter(|a| a["name"].as_str() == Some(name))
            .filter_map(|a| a["browser_download_url"].as_str())
            .find(|u| is_release_download(u, name))
            .map(str::to_string)
    };
    // The installer must be for the tagged version, so a release can't relabel an older installer.
    let name = format!("QRCodeMaker-Setup-{text}.exe");
    let installer = match (is_setup_name(&name), url_of(&name), url_of(&format!("{name}.sig"))) {
        (true, Some(url), Some(sig_url)) => {
            let digest = assets
                .iter()
                .find(|a| a["name"].as_str() == Some(name.as_str()))
                .and_then(|a| a["digest"].as_str())
                .and_then(|d| d.strip_prefix("sha256:"))
                .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            Some(Installer { name, url, sha256: digest, sig_url })
        }
        _ => None,
    };
    // Only ever open this repository's release pages: this address goes to the shell.
    let page = data["html_url"]
        .as_str()
        .filter(|s| is_safe_page(s))
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://github.com/{REPO}/releases/latest"));
    Ok(Release { text, version, page, installer })
}

fn is_safe_page(url: &str) -> bool {
    url.strip_prefix(&releases_page_prefix()).is_some_and(|rest| {
        !rest.contains("..") && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+/".contains(&b))
    })
}

fn read_capped(resp: ureq::Response, cap: u64) -> Result<Vec<u8>, UpdateError> {
    let mut buf = Vec::new();
    resp.into_reader()
        .take(cap + 1)
        .read_to_end(&mut buf)
        .map_err(|_| UpdateError("The download failed. Try again later.".into()))?;
    if buf.len() as u64 > cap {
        return err("The update server sent too much data.");
    }
    Ok(buf)
}

/// The latest release.
pub fn fetch_latest() -> Result<Release, UpdateError> {
    let fetched = agent()
        .get(&api_url())
        .set("Accept", "application/vnd.github+json")
        .call()
        .ok()
        .and_then(|r| read_capped(r, MAX_JSON).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    match fetched {
        Some(data) => parse_release(&data),
        None => err("Couldn't reach the update server. Check the internet connection."),
    }
}

fn sha256_hex(mut reader: impl Read) -> std::io::Result<String> {
    let mut sha = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(sha.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Open a file so no other program can change, replace or delete it while we hold it (Windows share
/// mode: read only). The installer can still be started from it.
#[cfg(windows)]
fn open_locked(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 0x1;
    std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(path)
}
#[cfg(not(windows))]
fn open_locked(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// Download the installer, verify its signature, start it silently. The caller must then quit the app.
pub fn download_and_run(installer: &Installer, version_text: &str) -> Result<(), UpdateError> {
    let name = installer.name.as_str();
    if !is_setup_name(name)
        || name != format!("QRCodeMaker-Setup-{version_text}.exe")
        || !is_release_download(&installer.url, name)
        || !is_release_download(&installer.sig_url, &format!("{name}.sig"))
    {
        return err("The download address isn't trusted.");
    }
    let sig_hex = agent()
        .get(&installer.sig_url)
        .call()
        .ok()
        .and_then(|r| read_capped(r, MAX_SIG).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or_else(|| UpdateError("The update's signature couldn't be downloaded. Try again later.".into()))?;

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let folder = std::env::temp_dir().join(format!("qrmaker-update-{}-{stamp}", std::process::id()));
    let path = folder.join(name);
    let download = || -> Result<(), Box<dyn std::error::Error>> {
        std::fs::create_dir(&folder)?; // a new, empty folder: fails if something is already there
        let resp = agent().get(&installer.url).timeout(Duration::from_secs(600)).call()?;
        let mut reader = resp.into_reader().take(MAX_INSTALLER + 1);
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
        let copied = std::io::copy(&mut reader, &mut out)?;
        if copied > MAX_INSTALLER {
            return Err("too big".into());
        }
        out.sync_all()?;
        Ok(())
    };
    let cleanup = || {
        let _ = std::fs::remove_dir_all(&folder);
    };
    if download().is_err() {
        cleanup();
        return err("The download failed. Try again later.");
    }
    // Hash the file as it sits on disk, through a handle that keeps it from being swapped until we exit.
    let checked = open_locked(&path).and_then(|mut f| {
        let got = sha256_hex(&mut f)?;
        f.rewind()?;
        Ok((f, got))
    });
    let Ok((locked, got)) = checked else {
        cleanup();
        return err("The download failed. Try again later.");
    };
    let digest_ok = installer.sha256.is_empty() || installer.sha256 == got;
    if !digest_ok || !verify_signature(version_text, name, &got, &sig_hex) {
        drop(locked);
        cleanup();
        return err("The update isn't signed by the app's developer, so it was not installed.");
    }
    let started = run_detached(&path);
    // Keep the handle until the app quits, so nothing can replace the installer while it starts.
    std::mem::forget(locked);
    started.map_err(|_| UpdateError("Couldn't start the installer.".into()))
}

#[cfg(windows)]
fn run_detached(path: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    std::process::Command::new(path)
        .args(["/SILENT", "/NOCANCEL", "/relaunch=1"])
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(|_| ())
}

#[cfg(not(windows))]
fn run_detached(_path: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("only on Windows"))
}

// ---------- remembered choices (Skip this version, Later) ----------

/// Stored in the same update.json as the Python app, so earlier choices carry over.
pub struct Prefs {
    path: PathBuf,
    d: Value,
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

impl Prefs {
    pub fn new(folder: &Path) -> Self {
        let path = folder.join("update.json");
        let d = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        Prefs { path, d }
    }

    fn save(&self) {
        // The folder may be gone: closing a 1.0.x (Python) copy deletes it, also during the update to 2.x.
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&self.path, self.d.to_string());
    }

    pub fn hidden(&self, version_text: &str) -> bool {
        self.d["skip"].as_str() == Some(version_text) || now() < self.d["snooze_until"].as_f64().unwrap_or(0.0)
    }

    pub fn skip(&mut self, version_text: &str) {
        self.d["skip"] = json!(version_text);
        self.save();
    }

    pub fn snooze(&mut self) {
        self.d["snooze_until"] = json!(now() + SNOOZE_SECONDS);
        self.save();
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// The downloaded installer is held so it can't be rewritten or deleted, yet it can still be started.
    #[test]
    fn locked_installer_can_run_but_not_be_swapped() {
        let dir = std::env::temp_dir().join(format!("qrmaker-lock-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        let exe = dir.join("whoami.exe");
        std::fs::copy(r"C:\Windows\System32\whoami.exe", &exe).unwrap();
        let locked = open_locked(&exe).unwrap();
        assert!(std::fs::OpenOptions::new().write(true).open(&exe).is_err(), "write must fail");
        assert!(std::fs::remove_file(&exe).is_err(), "delete must fail");
        assert!(std::fs::rename(&exe, dir.join("x.exe")).is_err(), "rename must fail");
        let out = std::process::Command::new(&exe).output().unwrap();
        assert!(out.status.success(), "the locked exe still runs");
        drop(locked);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
