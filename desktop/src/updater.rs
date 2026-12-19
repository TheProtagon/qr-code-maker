//! Update check and installer download, using GitHub Releases. No UI code here. A port of legacy/python-app/updater.py.
//!
//! The app asks GitHub for the latest release of REPO, compares its tag (v1.2.3) with the app version and,
//! if the user agrees, downloads the Setup .exe, checks its SHA-256 against the value GitHub reports for
//! the file, and runs it silently. Only files from this repository's release downloads are accepted.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const REPO: &str = "TheProtagon/qr-code-maker";
const SNOOZE_SECONDS: f64 = 24.0 * 3600.0;
const TIMEOUT: Duration = Duration::from_secs(8);

fn api_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}
fn download_prefix() -> String {
    format!("https://github.com/{REPO}/releases/download/")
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

#[derive(Debug, Clone)]
pub struct Installer {
    pub url: String,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: Vec<u32>,
    pub text: String,
    pub page: String,
    pub installer: Option<Installer>,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(TIMEOUT).user_agent("QR-code-maker-updater").build()
}

fn is_setup_name(name: &str) -> bool {
    // QRCodeMaker-Setup-[\d.]+\.exe
    name.strip_prefix("QRCodeMaker-Setup-")
        .and_then(|r| r.strip_suffix(".exe"))
        .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
}

/// Read a release JSON as GitHub returns it.
pub fn parse_release(data: &Value) -> Result<Release, UpdateError> {
    let Some(version) = parse_version(data["tag_name"].as_str().unwrap_or("")) else {
        return err("The latest release has no version number.");
    };
    let prefix = download_prefix();
    let mut installer = None;
    for asset in data["assets"].as_array().into_iter().flatten() {
        let name = asset["name"].as_str().unwrap_or("");
        let url = asset["browser_download_url"].as_str().unwrap_or("");
        let digest = asset["digest"].as_str().unwrap_or("");
        if is_setup_name(name) && url.starts_with(&prefix) {
            installer = Some(Installer {
                url: url.to_string(),
                sha256: digest.strip_prefix("sha256:").map(str::to_lowercase).unwrap_or_default(),
            });
        }
    }
    let page = data["html_url"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://github.com/{REPO}/releases/latest"));
    Ok(Release { text: version_text(&version), version, page, installer })
}

/// The latest release.
pub fn fetch_latest() -> Result<Release, UpdateError> {
    let fetched = agent()
        .get(&api_url())
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|_| ())
        .and_then(|r| r.into_json::<Value>().map_err(|_| ()));
    match fetched {
        Ok(data) => parse_release(&data),
        Err(()) => err("Couldn't reach the update server. Check the internet connection."),
    }
}

/// Download the installer, verify it, start it silently. The caller must then quit the app.
pub fn download_and_run(installer: &Installer) -> Result<(), UpdateError> {
    if !installer.url.starts_with(&download_prefix()) {
        return err("The download address isn't trusted.");
    }
    if installer.sha256.is_empty() {
        return err("The release has no checksum, so it can't be verified. Download it from the web page instead.");
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let folder = std::env::temp_dir().join(format!("qrmaker-update-{}-{stamp}", std::process::id()));
    let name = installer.url.rsplit('/').next().unwrap_or("QRCodeMaker-Setup.exe");
    let path = folder.join(name);
    let download = || -> Result<String, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(&folder)?;
        let resp = agent().get(&installer.url).timeout(Duration::from_secs(600)).call()?;
        let mut reader = resp.into_reader();
        let mut out = std::fs::File::create(&path)?;
        let mut sha = Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
            out.write_all(&buf[..n])?;
        }
        out.flush()?;
        Ok(sha.finalize().iter().map(|b| format!("{b:02x}")).collect())
    };
    let Ok(got) = download() else {
        return err("The download failed. Try again later.");
    };
    if got != installer.sha256 {
        let _ = std::fs::remove_file(&path);
        return err("The download didn't match its checksum, so it was not installed.");
    }
    run_detached(&path).map_err(|_| UpdateError("Couldn't start the installer.".into()))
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
