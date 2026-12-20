//! The updater without the network: version parsing, release JSON checks, the signed message, Ed25519
//! verification with throwaway test keys (never the real release key), the address check that runs
//! before any download, and the remembered Skip / Later choices.
//!
//! Not covered here because they need GitHub: `fetch_latest` and the download, hashing and launch part
//! of `download_and_run`. Their pure pieces (`parse_release`, `verify_with_key`, `signed_message`) are.

mod common;

use common::{hex, TempDir};
use ed25519_dalek::{Signer, SigningKey};
use qrmaker::updater::{self, Installer};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const DL: &str = "https://github.com/TheProtagon/qr-code-maker/releases/download/";
const NAME: &str = "QRCodeMaker-Setup-2.0.1.exe";

// ---------- versions ----------

#[test]
fn versions_parse_like_python() {
    assert_eq!(updater::parse_version("v1.0.8"), Some(vec![1, 0, 8]));
    assert_eq!(updater::parse_version("2.0"), Some(vec![2, 0]));
    assert_eq!(updater::parse_version("1"), None);
    assert_eq!(updater::parse_version("v1.0.x"), None);
    assert!(updater::parse_version("1.0.8").unwrap() < updater::parse_version("2.0.0").unwrap());
    assert!(updater::parse_version("1.0.10").unwrap() > updater::parse_version("1.0.9").unwrap());
}

#[test]
fn version_parsing_edge_cases() {
    let ok = [
        (" v1.2.3 \n", vec![1, 2, 3]),
        ("1.2.3.4", vec![1, 2, 3, 4]),
        ("01.002", vec![1, 2]),
        ("0.0", vec![0, 0]),
        ("4294967295.0", vec![u32::MAX, 0]),
    ];
    for (text, want) in ok {
        assert_eq!(updater::parse_version(text), Some(want), "{text:?}");
    }
    for bad in [
        "", "v", "V1.2", "vv1.2", "1.2.3.4.5", "1..2", "1.2.", ".1.2", "1.-2", "1.+2", "1. 2", "1.2-beta",
        "1.2.3+build", "4294967296.0", "\u{ff11}.\u{ff12}", "v1,2", "latest",
    ] {
        assert_eq!(updater::parse_version(bad), None, "{bad:?}");
    }
}

#[test]
fn version_text_round_trips() {
    for v in [vec![1, 2], vec![2, 0, 1], vec![10, 0, 0, 7], vec![0, 0]] {
        let t = updater::version_text(&v);
        assert_eq!(updater::parse_version(&t), Some(v.clone()));
        assert_eq!(updater::parse_version(&format!("v{t}")), Some(v));
    }
    assert_eq!(updater::version_text(&[2, 0, 1]), "2.0.1");
}

#[test]
fn versions_compare_numerically() {
    let ordered = ["0.9", "1.0", "1.0.1", "1.0.9", "1.0.10", "1.2", "1.10", "2.0.0", "2.0.1", "10.0"];
    let parsed: Vec<Vec<u32>> = ordered.iter().map(|t| updater::parse_version(t).unwrap()).collect();
    assert!(parsed.windows(2).all(|w| w[0] < w[1]), "{ordered:?}");
    // Comparison is element by element, so a shorter version sorts before a longer one with the same
    // start: "2.0" < "2.0.0". Release tags always use three parts, which keeps this from mattering.
    assert!(updater::parse_version("2.0").unwrap() < updater::parse_version("2.0.0").unwrap());
}

// ---------- release JSON ----------

fn pair(exe_url: &str, sig_url: &str) -> Value {
    json!([
        {"name": NAME, "browser_download_url": exe_url},
        {"name": format!("{NAME}.sig"), "browser_download_url": sig_url},
    ])
}

fn good_pair() -> Value {
    pair(&format!("{DL}v2.0.1/{NAME}"), &format!("{DL}v2.0.1/{NAME}.sig"))
}

#[test]
fn release_parsing_accepts_only_this_repo() {
    let data = serde_json::json!({
        "tag_name": "v2.0.1",
        "html_url": "https://github.com/TheProtagon/qr-code-maker/releases/tag/v2.0.1",
        "assets": [
            {"name": "QRCodeMaker-Setup-2.0.1.exe",
             "browser_download_url": "https://evil.example/QRCodeMaker-Setup-2.0.1.exe", "digest": "sha256:AA"},
            {"name": "QRCodeMaker-2.0.1-portable.zip",
             "browser_download_url": "https://github.com/TheProtagon/qr-code-maker/releases/download/v2.0.1/QRCodeMaker-2.0.1-portable.zip"},
        ]
    });
    let r = updater::parse_release(&data).unwrap();
    assert_eq!(r.text, "2.0.1");
    assert!(r.installer.is_none());

    let dl = "https://github.com/TheProtagon/qr-code-maker/releases/download/v2.0.1/";
    let digest = "AB".repeat(32);
    let data = serde_json::json!({
        "tag_name": "v2.0.1",
        "html_url": "file:///C:/Windows/System32/calc.exe",
        "assets": [{"name": "QRCodeMaker-Setup-2.0.1.exe",
                    "browser_download_url": format!("{dl}QRCodeMaker-Setup-2.0.1.exe"),
                    "digest": format!("sha256:{digest}")},
                   {"name": "QRCodeMaker-Setup-2.0.1.exe.sig",
                    "browser_download_url": format!("{dl}QRCodeMaker-Setup-2.0.1.exe.sig")}]
    });
    let r = updater::parse_release(&data).unwrap();
    let i = r.installer.unwrap();
    assert_eq!(i.sha256, digest.to_lowercase());
    assert!(i.sig_url.ends_with(".exe.sig"));
    // html_url goes to the shell, so anything but this repo's release pages is replaced.
    assert_eq!(r.page, "https://github.com/TheProtagon/qr-code-maker/releases/latest");
}

#[test]
fn release_parsing_rejects_hijack_tricks() {
    let dl = "https://github.com/TheProtagon/qr-code-maker/releases/download/";
    let release = |tag: &str, assets: serde_json::Value| {
        updater::parse_release(&serde_json::json!({"tag_name": tag, "assets": assets})).unwrap()
    };
    let pair = |exe_url: String, sig_url: String| {
        serde_json::json!([
            {"name": "QRCodeMaker-Setup-2.0.1.exe", "browser_download_url": exe_url},
            {"name": "QRCodeMaker-Setup-2.0.1.exe.sig", "browser_download_url": sig_url},
        ])
    };
    let ok = |t: &str| format!("{dl}v2.0.1/{t}");
    // No signature file: nothing to install.
    let r = release("v2.0.1", serde_json::json!([{"name": "QRCodeMaker-Setup-2.0.1.exe",
        "browser_download_url": ok("QRCodeMaker-Setup-2.0.1.exe")}]));
    assert!(r.installer.is_none());
    // Path walking out of this repo, or a backslash, or a query.
    for bad in [
        format!("{dl}../../../evil/repo/releases/download/v2.0.1/QRCodeMaker-Setup-2.0.1.exe"),
        format!("{dl}v2.0.1/..\\QRCodeMaker-Setup-2.0.1.exe"),
        format!("{dl}v2.0.1/QRCodeMaker-Setup-2.0.1.exe?x=1"),
        format!("{dl}%2e%2e/QRCodeMaker-Setup-2.0.1.exe"),
    ] {
        let r = release("v2.0.1", pair(bad.clone(), ok("QRCodeMaker-Setup-2.0.1.exe.sig")));
        assert!(r.installer.is_none(), "{bad}");
    }
    // An older installer relabelled under a newer tag is ignored.
    let r = release("v9.9.9", pair(ok("QRCodeMaker-Setup-2.0.1.exe"), ok("QRCodeMaker-Setup-2.0.1.exe.sig")));
    assert!(r.installer.is_none());
    // A good pair.
    let r = release("v2.0.1", pair(ok("QRCodeMaker-Setup-2.0.1.exe"), ok("QRCodeMaker-Setup-2.0.1.exe.sig")));
    assert!(r.installer.is_some());
}

#[test]
fn release_without_a_version_is_an_error() {
    for data in [
        json!({}),
        json!({"tag_name": null}),
        json!({"tag_name": 201}),
        json!({"tag_name": "latest"}),
        json!({"tag_name": "v2"}),
        json!([]),
        json!("v2.0.1"),
    ] {
        let e = updater::parse_release(&data).err().unwrap_or_else(|| panic!("{data} should fail"));
        assert_eq!(e.0, "The latest release has no version number.");
    }
}

#[test]
fn release_with_missing_or_odd_assets_has_no_installer() {
    for assets in [Value::Null, json!({}), json!("x"), json!([]), json!([1, null, "x", {"name": NAME}])] {
        let mut data = json!({"tag_name": "v2.0.1"});
        if !assets.is_null() {
            data["assets"] = assets.clone();
        }
        let r = updater::parse_release(&data).unwrap();
        assert!(r.installer.is_none(), "assets {assets}");
        assert_eq!(r.version, vec![2, 0, 1]);
    }
}

#[test]
fn release_installer_fields() {
    let r = updater::parse_release(&json!({"tag_name": "v2.0.1", "assets": good_pair()})).unwrap();
    let i = r.installer.unwrap();
    assert_eq!(i.name, NAME);
    assert_eq!(i.url, format!("{DL}v2.0.1/{NAME}"));
    assert_eq!(i.sig_url, format!("{DL}v2.0.1/{NAME}.sig"));
    assert_eq!(i.sha256, "", "no digest reported: empty, the signature still decides");
    // A tag without "v", and a two-part tag, name the installer after the parsed version.
    let r = updater::parse_release(&json!({"tag_name": "2.0.1", "assets": good_pair()})).unwrap();
    assert!(r.installer.is_some());
    let two = "QRCodeMaker-Setup-3.1.exe";
    let assets = json!([
        {"name": two, "browser_download_url": format!("{DL}v3.1/{two}")},
        {"name": format!("{two}.sig"), "browser_download_url": format!("{DL}v3.1/{two}.sig")},
    ]);
    let r = updater::parse_release(&json!({"tag_name": "v3.1", "assets": assets})).unwrap();
    assert_eq!(r.text, "3.1");
    assert_eq!(r.installer.unwrap().name, two);
}

#[test]
fn release_digest_is_used_only_when_well_formed() {
    let hex64 = "0123456789abcdef".repeat(4);
    for (digest, want) in [
        (json!(format!("sha256:{hex64}")), hex64.clone()),
        (json!(format!("sha256:{}", hex64.to_uppercase())), hex64.clone()),
        (json!(format!("sha256:{}", &hex64[1..])), String::new()),
        (json!(format!("sha256:{hex64}0")), String::new()),
        (json!(format!("sha256:{}g", &hex64[1..])), String::new()),
        (json!(format!("sha512:{hex64}")), String::new()),
        (json!(hex64.clone()), String::new()),
        (json!(42), String::new()),
    ] {
        let mut assets = good_pair();
        assets[0]["digest"] = digest.clone();
        let r = updater::parse_release(&json!({"tag_name": "v2.0.1", "assets": assets})).unwrap();
        assert_eq!(r.installer.unwrap().sha256, want, "digest {digest}");
    }
}

#[test]
fn release_download_addresses_must_be_this_repo_exactly() {
    let sig = format!("{DL}v2.0.1/{NAME}.sig");
    for bad in [
        format!("http://github.com/TheProtagon/qr-code-maker/releases/download/v2.0.1/{NAME}"),
        format!("https://github.com.evil.example/TheProtagon/qr-code-maker/releases/download/v2.0.1/{NAME}"),
        format!("https://github.com/TheProtagon/qr-code-maker-evil/releases/download/v2.0.1/{NAME}"),
        format!("https://github.com/Other/qr-code-maker/releases/download/v2.0.1/{NAME}"),
        format!("{DL}v2.0.1/sub/{NAME}"),
        format!("{DL}/{NAME}"),
        format!("{DL}./{NAME}"),
        format!("{DL}../{NAME}"),
        format!("{DL}v2.0.1%2F{NAME}"),
        format!("{DL}v2.0.1/{NAME}#x"),
        format!("{DL}v2.0.1/{NAME}.sig"),
        format!("{DL}v2.0.1/{NAME} "),
        format!("{DL}v 2/{NAME}"),
        format!(" {DL}v2.0.1/{NAME}"),
        NAME.to_string(),
    ] {
        let r = updater::parse_release(&json!({"tag_name": "v2.0.1", "assets": pair(&bad, &sig)})).unwrap();
        assert!(r.installer.is_none(), "{bad}");
    }
    // The signature must be this file's .sig, not the installer itself or another file.
    let exe = format!("{DL}v2.0.1/{NAME}");
    for bad_sig in [exe.clone(), format!("{DL}v2.0.1/{NAME}.sig?x"), format!("{DL}v2.0.1/other.sig")] {
        let r = updater::parse_release(&json!({"tag_name": "v2.0.1", "assets": pair(&exe, &bad_sig)})).unwrap();
        assert!(r.installer.is_none(), "{bad_sig}");
    }
}

#[test]
fn release_skips_a_bad_duplicate_asset_and_uses_the_good_one() {
    let assets = json!([
        {"name": NAME, "browser_download_url": format!("https://evil.example/{NAME}")},
        {"name": NAME, "browser_download_url": format!("{DL}v2.0.1/{NAME}")},
        {"name": format!("{NAME}.sig"), "browser_download_url": format!("{DL}v2.0.1/{NAME}.sig")},
    ]);
    let r = updater::parse_release(&json!({"tag_name": "v2.0.1", "assets": assets})).unwrap();
    assert_eq!(r.installer.unwrap().url, format!("{DL}v2.0.1/{NAME}"));
}

#[test]
fn release_page_must_be_one_of_this_repos_release_pages() {
    let latest = "https://github.com/TheProtagon/qr-code-maker/releases/latest";
    let good = "https://github.com/TheProtagon/qr-code-maker/releases/tag/v2.0.1";
    let r = updater::parse_release(&json!({"tag_name": "v2.0.1", "html_url": good})).unwrap();
    assert_eq!(r.page, good);
    for bad in [
        json!("https://github.com/TheProtagon/qr-code-maker/releases/../../evil"),
        json!("https://github.com/TheProtagon/qr-code-maker/releases/tag/v2.0.1?x=1"),
        json!("https://github.com/TheProtagon/qr-code-maker/releases/tag/v2.0.1#x"),
        json!("https://github.com/TheProtagon/qr-code-maker/releases/tag/v2.0.1 & calc"),
        json!("https://github.com/TheProtagon/qr-code-maker/issues"),
        json!("http://github.com/TheProtagon/qr-code-maker/releases/tag/v2.0.1"),
        json!("https://evil.example/TheProtagon/qr-code-maker/releases/tag/v2.0.1"),
        json!("javascript:alert(1)"),
        json!("C:\\Windows\\System32\\calc.exe"),
        json!(5),
        Value::Null,
    ] {
        let r = updater::parse_release(&json!({"tag_name": "v2.0.1", "html_url": bad})).unwrap();
        assert_eq!(r.page, latest, "{bad}");
    }
}

// ---------- signatures ----------

#[test]
fn signatures_bind_key_version_file_and_hash() {
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let public = hex(&key.verifying_key().to_bytes());
    let sha = "ab".repeat(32);
    let name = "QRCodeMaker-Setup-2.0.1.exe";
    let msg = updater::signed_message("2.0.1", name, &sha).unwrap();
    let sig = hex(&key.sign(msg.as_bytes()).to_bytes());
    assert!(updater::verify_with_key(&public, "2.0.1", name, &sha, &sig));
    assert!(updater::verify_with_key(&public, "2.0.1", name, &sha.to_uppercase(), &format!("{sig}\n")));
    assert!(!updater::verify_with_key(&public, "2.0.2", name, &sha, &sig), "other version");
    assert!(!updater::verify_with_key(&public, "2.0.1", "QRCodeMaker-Setup-2.0.2.exe", &sha, &sig), "other file");
    assert!(!updater::verify_with_key(&public, "2.0.1", name, &"cd".repeat(32), &sig), "other content");
    let other = hex(&SigningKey::from_bytes(&[8u8; 32]).verifying_key().to_bytes());
    assert!(!updater::verify_with_key(&other, "2.0.1", name, &sha, &sig), "other key");
    // The real key built into the app is not this test key.
    assert!(!updater::verify_signature("2.0.1", name, &sha, &sig));
    // Newlines can't smuggle a second field into the signed text.
    assert!(updater::signed_message("2.0.1\nfile=x", name, &sha).is_err());
}

#[test]
fn signed_message_format() {
    let sha = "AbCd".repeat(16);
    assert_eq!(
        updater::signed_message("2.0.1", NAME, &sha).unwrap(),
        format!("qr-code-maker release v1\nversion=2.0.1\nfile={NAME}\nsha256={}\n", sha.to_lowercase())
    );
}

#[test]
fn signed_message_rejects_bad_fields() {
    let sha = "ab".repeat(32);
    let bad = [
        ("", NAME, sha.clone()),
        ("2.0.1", "", sha.clone()),
        ("2.0 .1", NAME, sha.clone()),
        ("2.0.1\t", NAME, sha.clone()),
        ("2.0.1\r", NAME, sha.clone()),
        ("2.0.1", "Setup 2.exe", sha.clone()),
        ("2.0.1", "Setup\n2.exe", sha.clone()),
        ("2.0.1", "Setupé.exe", sha.clone()),
        ("2.0.1", NAME, "ab".repeat(31)),
        ("2.0.1", NAME, format!("{sha}0")),
        ("2.0.1", NAME, format!("{}zz", "ab".repeat(31))),
        ("2.0.1", NAME, String::new()),
        ("2.0.1", NAME, format!(" {}", &sha[1..])),
    ];
    for (v, f, s) in bad {
        let e = updater::signed_message(v, f, &s).err().unwrap_or_else(|| panic!("{v:?} {f:?} {s:?} accepted"));
        assert_eq!(e.0, "Bad release details.");
    }
}

fn random_key() -> SigningKey {
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed).unwrap();
    SigningKey::from_bytes(&seed)
}

fn sign(key: &SigningKey, version: &str, file: &str, sha: &str) -> String {
    hex(&key.sign(updater::signed_message(version, file, sha).unwrap().as_bytes()).to_bytes())
}

#[test]
fn signature_text_format_is_forgiving_only_about_whitespace_and_case() {
    let key = random_key();
    let public = hex(&key.verifying_key().to_bytes());
    let sha = "ef".repeat(32);
    let sig = sign(&key, "2.0.1", NAME, &sha);
    let v = |s: &str| updater::verify_with_key(&public, "2.0.1", NAME, &sha, s);
    assert!(v(&sig));
    assert!(v(&format!("{sig}\r\n")), "a .sig saved on Windows");
    assert!(v(&format!("  {sig}\n")));
    assert!(v(&sig.to_uppercase()));
    assert!(updater::verify_with_key(&public.to_uppercase(), "2.0.1", NAME, &sha, &sig));
    for bad in [
        String::new(),
        sig[..126].to_string(),
        format!("{sig}00"),
        format!("0x{sig}"),
        format!("{} {}", &sig[..64], &sig[64..]),
        "zz".repeat(64),
        "é".repeat(64),
        "0".repeat(128),
    ] {
        assert!(!v(&bad), "{bad:?}");
    }
}

#[test]
fn any_flipped_bit_in_the_signature_is_rejected() {
    let key = SigningKey::from_bytes(&[42u8; 32]);
    let public = hex(&key.verifying_key().to_bytes());
    let sha = "01".repeat(32);
    let msg = updater::signed_message("2.0.1", NAME, &sha).unwrap();
    let sig = key.sign(msg.as_bytes()).to_bytes();
    for byte in 0..64 {
        for bit in [0, 3, 7] {
            let mut s = sig;
            s[byte] ^= 1 << bit;
            assert!(!updater::verify_with_key(&public, "2.0.1", NAME, &sha, &hex(&s)), "byte {byte} bit {bit}");
        }
    }
}

#[test]
fn bad_public_keys_never_verify() {
    let key = SigningKey::from_bytes(&[3u8; 32]);
    let sha = "ab".repeat(32);
    let sig = sign(&key, "2.0.1", NAME, &sha);
    let good = hex(&key.verifying_key().to_bytes());
    for bad in [String::new(), good[..63].to_string(), good[..62].to_string(), format!("{good}00"), "g".repeat(64), "é".repeat(32)] {
        assert!(!updater::verify_with_key(&bad, "2.0.1", NAME, &sha, &sig), "{bad:?}");
    }
}

/// The identity point as a public key with an all-zero signature verifies under plain Ed25519 for any
/// message; `verify_strict` must reject it (weak key).
#[test]
fn small_order_key_with_trivial_signature_is_rejected() {
    let identity = format!("01{}", "00".repeat(31));
    let trivial_sig = format!("01{}{}", "00".repeat(31), "00".repeat(32));
    assert!(!updater::verify_with_key(&identity, "2.0.1", NAME, &"ab".repeat(32), &trivial_sig));
}

#[test]
fn the_built_in_release_key_is_a_valid_ed25519_public_key() {
    let bytes: Vec<u8> = (0..64).step_by(2).map(|i| u8::from_str_radix(&updater::RELEASE_PUBLIC_KEY[i..i + 2], 16).unwrap()).collect();
    assert_eq!(updater::RELEASE_PUBLIC_KEY.len(), 64);
    let key = ed25519_dalek::VerifyingKey::from_bytes(&bytes.try_into().unwrap()).expect("decodes to a curve point");
    assert!(!key.is_weak());
}

/// What download_and_run does once the file is on disk: hash it, check GitHub's digest, verify the
/// signature over version + name + hash. Simulated here with a temp file, a test key and sha2.
#[test]
fn tampered_installer_fails_the_signature_check() {
    let dir = TempDir::new("installer");
    let path = dir.join(NAME);
    let original: Vec<u8> = (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect();
    std::fs::write(&path, &original).unwrap();
    let sha_of = |p: &std::path::Path| hex(&Sha256::digest(std::fs::read(p).unwrap()));
    let key = random_key();
    let public = hex(&key.verifying_key().to_bytes());
    let signed_sha = sha_of(&path);
    let sig = sign(&key, "2.0.1", NAME, &signed_sha);
    assert!(updater::verify_with_key(&public, "2.0.1", NAME, &sha_of(&path), &sig));

    // One byte changed, one byte appended, truncated, emptied: all fail.
    let mut changed = original.clone();
    changed[123_456] ^= 1;
    let mut longer = original.clone();
    longer.push(0);
    for (what, bytes) in [("changed", changed), ("appended", longer), ("truncated", original[..1000].to_vec()), ("empty", vec![])] {
        std::fs::write(&path, &bytes).unwrap();
        assert!(!updater::verify_with_key(&public, "2.0.1", NAME, &sha_of(&path), &sig), "{what}");
    }
    // A missing .sig reaches the check as empty text and fails too.
    std::fs::write(&path, &original).unwrap();
    assert!(!updater::verify_with_key(&public, "2.0.1", NAME, &sha_of(&path), ""));
}

// ---------- download_and_run: the address check before any network access ----------

#[test]
fn download_refuses_untrusted_addresses_before_downloading() {
    let good = Installer {
        name: NAME.into(),
        url: format!("{DL}v2.0.1/{NAME}"),
        sha256: String::new(),
        sig_url: format!("{DL}v2.0.1/{NAME}.sig"),
    };
    let with = |f: &dyn Fn(&mut Installer)| {
        let mut i = good.clone();
        f(&mut i);
        i
    };
    let cases: Vec<(&str, Installer, &str)> = vec![
        ("version mismatch", good.clone(), "2.0.2"),
        ("not a setup name", with(&|i| i.name = "evil.exe".into()), "2.0.1"),
        ("setup name with a path", with(&|i| i.name = format!("..\\{NAME}")), "2.0.1"),
        ("other host", with(&|i| i.url = format!("https://evil.example/{NAME}")), "2.0.1"),
        ("plain http", with(&|i| i.url = i.url.replace("https://", "http://")), "2.0.1"),
        ("url for another file", with(&|i| i.url = format!("{DL}v2.0.1/QRCodeMaker-Setup-2.0.0.exe")), "2.0.1"),
        ("sig from elsewhere", with(&|i| i.sig_url = format!("https://evil.example/{NAME}.sig")), "2.0.1"),
        ("sig is the exe", with(&|i| i.sig_url = i.url.clone()), "2.0.1"),
        ("query on the exe", with(&|i| i.url.push_str("?x=1")), "2.0.1"),
    ];
    for (what, installer, version) in cases {
        let e = updater::download_and_run(&installer, version).err().unwrap_or_else(|| panic!("{what}: accepted"));
        assert_eq!(e.0, "The download address isn't trusted.", "{what}");
    }
}

// ---------- remembered choices ----------

#[test]
fn prefs_skip_and_snooze() {
    let dir = TempDir::new("prefs");
    let mut p = updater::Prefs::new(dir.path());
    assert!(!p.hidden("2.0.1"));
    p.skip("2.0.1");
    assert!(updater::Prefs::new(dir.path()).hidden("2.0.1"));
    assert!(!updater::Prefs::new(dir.path()).hidden("2.0.2"));
    p.snooze();
    assert!(updater::Prefs::new(dir.path()).hidden("2.0.2"));
}

#[test]
fn prefs_survive_python_app_deleting_the_folder() {
    // Closing a 1.0.x copy deletes %LOCALAPPDATA%\QR code maker (pywebview private mode), even while 2.x runs.
    let dir = TempDir::new("prefs-gone");
    let mut p = updater::Prefs::new(dir.path());
    std::fs::remove_dir_all(dir.path()).unwrap();
    p.skip("2.0.1");
    assert!(updater::Prefs::new(dir.path()).hidden("2.0.1"));
}

#[test]
fn prefs_read_python_written_file() {
    // json.dump output of legacy/python-app/updater.py: a float timestamp and Python's spacing.
    let dir = TempDir::new("prefs-py");
    let far = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() + 3600.5;
    std::fs::write(dir.join("update.json"), format!("{{\"skip\": \"1.0.9\", \"snooze_until\": {far}}}")).unwrap();
    let p = updater::Prefs::new(dir.path());
    assert!(p.hidden("2.0.0"), "snooze from the Python app is honoured");
    std::fs::write(dir.join("update.json"), "{\"skip\": \"2.0.0\", \"snooze_until\": 1.5}").unwrap();
    assert!(updater::Prefs::new(dir.path()).hidden("2.0.0"));
    assert!(!updater::Prefs::new(dir.path()).hidden("2.0.1"));
    std::fs::write(dir.join("update.json"), "not json").unwrap();
    assert!(!updater::Prefs::new(dir.path()).hidden("2.0.1"), "a broken file is ignored");
}

#[test]
fn prefs_in_a_folder_that_does_not_exist_yet() {
    let dir = TempDir::new("prefs-new");
    let folder = dir.join("not/yet/here");
    let mut p = updater::Prefs::new(&folder);
    assert!(!p.hidden("2.0.1"));
    assert!(!folder.exists(), "reading creates nothing");
    p.skip("2.0.1");
    assert!(folder.join("update.json").exists());
}

#[test]
fn prefs_ignore_wrongly_typed_or_shaped_data() {
    let dir = TempDir::new("prefs-types");
    for text in [
        "[]",
        "null",
        "\"2.0.1\"",
        "{\"skip\": 201}",
        "{\"skip\": [\"2.0.1\"]}",
        "{\"snooze_until\": \"99999999999\"}",
        "{\"snooze_until\": null}",
        "{\"snooze_until\": 1.0}",
        "",
    ] {
        std::fs::write(dir.join("update.json"), text).unwrap();
        assert!(!updater::Prefs::new(dir.path()).hidden("2.0.1"), "{text:?}");
    }
    // A non-object file is replaced by a proper one on the next choice.
    std::fs::write(dir.join("update.json"), "[1, 2]").unwrap();
    updater::Prefs::new(dir.path()).skip("2.0.1");
    assert!(updater::Prefs::new(dir.path()).hidden("2.0.1"));
}

#[test]
fn prefs_file_format_matches_the_python_app() {
    let dir = TempDir::new("prefs-format");
    std::fs::write(dir.join("update.json"), "{\"other\": true}").unwrap();
    let mut p = updater::Prefs::new(dir.path());
    p.skip("2.0.1");
    p.skip("2.0.2");
    let before = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    p.snooze();
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("update.json")).unwrap()).unwrap();
    assert_eq!(saved["skip"], "2.0.2", "a new skip replaces the old one");
    assert_eq!(saved["other"], true, "unknown keys are kept");
    let until = saved["snooze_until"].as_f64().expect("a float timestamp, as Python writes");
    assert!((until - before - 86_400.0).abs() < 60.0, "snoozed for a day: {until} vs {before}");
    let p = updater::Prefs::new(dir.path());
    assert!(p.hidden("2.0.1") && p.hidden("9.9.9"), "snoozed hides every version");
}

#[test]
fn prefs_snooze_in_the_past_has_expired() {
    let dir = TempDir::new("prefs-past");
    let past = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() - 5.0;
    std::fs::write(dir.join("update.json"), format!("{{\"snooze_until\": {past}}}")).unwrap();
    assert!(!updater::Prefs::new(dir.path()).hidden("2.0.1"));
}
