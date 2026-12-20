//! Release signing key tool. The updater only installs a Setup .exe whose `.sig` file was made with
//! the private key that matches `updater::RELEASE_PUBLIC_KEY`, so a hijacked GitHub account or release
//! can't push its own installer to people's PCs.
//!
//!   cargo run --release --example release_key -- new             make the key pair (once, ever)
//!   cargo run --release --example release_key -- sign <exe> <ver>  write <exe>.sig  (build.ps1 does this)
//!   cargo run --release --example release_key -- verify <exe> <ver>  check it the way the app will
//!   cargo run --release --example release_key -- public          print the public key again
//!
//! The private key lives OUTSIDE the repo, in %USERPROFILE%\.qr-code-maker\release-signing.key (or the
//! file named by QRMAKER_SIGNING_KEY). Back it up offline. If it is lost, installed copies can no longer
//! update themselves and people must download the next version by hand. Never commit or upload it.

use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn key_path() -> PathBuf {
    if let Some(p) = std::env::var_os("QRMAKER_SIGNING_KEY") {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).expect("no home folder");
    PathBuf::from(home).join(".qr-code-maker").join("release-signing.key")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn load_key() -> SigningKey {
    let path = key_path();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| fail(&format!("No signing key at {}. Make one with: release_key new", path.display())));
    let seed: [u8; 32] = unhex(&text)
        .and_then(|v| v.try_into().ok())
        .unwrap_or_else(|| fail(&format!("{} is not a valid signing key.", path.display())));
    SigningKey::from_bytes(&seed)
}

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1);
}

fn print_public(key: &SigningKey) {
    let public = key.verifying_key().to_bytes();
    println!("Public key (put it in desktop/src/updater.rs RELEASE_PUBLIC_KEY):");
    println!("{}", hex(&public));
}

fn new_key() {
    let path = key_path();
    if path.exists() {
        fail(&format!("{} already exists. Refusing to overwrite a release key.", path.display()));
    }
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed).unwrap_or_else(|_| fail("The system random generator failed."));
    let key = SigningKey::from_bytes(&seed);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap_or_else(|e| fail(&e.to_string()));
    std::fs::write(&path, hex(&seed) + "\n").unwrap_or_else(|e| fail(&e.to_string()));
    seed.fill(0);
    println!("Private key written to {}  (back it up offline; never commit it)", path.display());
    print_public(&key);
}

fn sign(exe: &Path, version: &str) {
    let key = load_key();
    if unhex(qrmaker::updater::RELEASE_PUBLIC_KEY).as_deref() != Some(&key.verifying_key().to_bytes()[..]) {
        fail("This signing key doesn't match RELEASE_PUBLIC_KEY in updater.rs, so the app would reject the release.");
    }
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or_else(|| fail("bad installer path"));
    let data = std::fs::read(exe).unwrap_or_else(|e| fail(&format!("{}: {e}", exe.display())));
    let sha = hex(&Sha256::digest(&data[..]));
    let msg = qrmaker::updater::signed_message(version, name, &sha).unwrap_or_else(|e| fail(&e.0));
    let sig = key.sign(msg.as_bytes());
    let out = PathBuf::from(format!("{}.sig", exe.display()));
    std::fs::write(&out, hex(&sig.to_bytes()) + "\n").unwrap_or_else(|e| fail(&e.to_string()));
    println!("Signed {name} (version {version}, sha256 {sha}) -> {}", out.display());
}

/// Check a signed installer the way the app will (with the public key built into it).
fn verify(exe: &Path, version: &str) {
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or_else(|| fail("bad installer path"));
    let data = std::fs::read(exe).unwrap_or_else(|e| fail(&format!("{}: {e}", exe.display())));
    let sig = std::fs::read_to_string(format!("{}.sig", exe.display())).unwrap_or_else(|e| fail(&format!("no .sig: {e}")));
    let sha = hex(&Sha256::digest(&data[..]));
    if qrmaker::updater::verify_signature(version, name, &sha, &sig) {
        println!("OK: {name} version {version} is signed with the app's release key.");
    } else {
        fail(&format!("BAD: {name} version {version} does not verify. The app would refuse it."));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["new"] => new_key(),
        ["public"] => print_public(&load_key()),
        ["sign", exe, version] => sign(Path::new(exe), version),
        ["verify", exe, version] => verify(Path::new(exe), version),
        _ => fail("usage: release_key new | public | sign <installer.exe> <version> | verify <installer.exe> <version>"),
    }
}
