//! Checks the Rust port against the Python app. golden.json was produced by running
//! legacy/python-app/qr_core.py on the same inputs.

use qrmaker::core::{self, Style};
use qrmaker::updater;
use serde_json::Value;
use std::collections::HashMap;

fn golden() -> Value {
    serde_json::from_str(include_str!("golden.json")).unwrap()
}

fn check_payloads(cases: &Value) {
    for case in cases["payloads"].as_array().unwrap() {
        let kind = case["kind"].as_str().unwrap();
        let fields: HashMap<String, String> = case["fields"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
            .collect();
        let got = core::build_payload(kind, &fields);
        let note = case["note"].as_str().unwrap_or("");
        let want = match case["error"].as_str() {
            Some(e) => Err(e.to_string()),
            None => Ok(case["payload"].as_str().unwrap().to_string()),
        };
        assert_eq!(got, want, "{note}: kind {kind}, fields {fields:?}");
    }
}

#[test]
fn payloads_match_python() {
    check_payloads(&golden());
}

/// The same cases run in website/tests/payloads.test.js, so the two apps cannot drift apart.
#[test]
fn payloads_match_shared_vectors() {
    check_payloads(&serde_json::from_str(include_str!("../../tests/payload-vectors.json")).unwrap());
}

#[test]
fn contrast_matches_python() {
    for case in golden()["contrast"].as_array().unwrap() {
        let got = core::contrast_ratio(case["fg"].as_str().unwrap(), case["bg"].as_str().unwrap());
        let want = case["ratio"].as_f64().unwrap();
        assert!((got - want).abs() < 1e-9, "{got} vs {want}");
    }
}

#[test]
fn too_long_is_reported() {
    let huge = "x".repeat(8000);
    assert!(core::make_matrix(&huge, "H").is_err());
    let style = Style { fg: "#000000", bg: "#ffffff", ec: "H", size: 256, logo: None };
    assert!(core::make_png(&huge, &style).is_err());
    assert!(core::make_svg(&huge, &style).is_err());
}

#[test]
fn png_has_exact_size_and_quiet_zone() {
    for size in [256, 512, 1024, 2048, 560] {
        let style = Style { fg: "#112233", bg: "#ffeedd", ec: "M", size, logo: None };
        let img = core::make_png("https://example.com", &style).unwrap();
        assert_eq!(img.dimensions(), (size, size));
        assert_eq!(img.get_pixel(0, 0).0, [0xff, 0xee, 0xdd]); // quiet zone is background
        assert_eq!(img.get_pixel(size - 1, size - 1).0, [0xff, 0xee, 0xdd]);
    }
}

#[test]
fn version_and_ec() {
    let m = core::make_matrix("hello", "M").unwrap();
    assert_eq!(core::version_of(&m), 1);
    assert_eq!(m.size, 21);
}

#[test]
fn svg_shape() {
    let style = Style { fg: "#111111", bg: "#ffffff", ec: "M", size: 1024, logo: None };
    let svg = core::make_svg("hello", &style).unwrap();
    assert!(svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" width="1024" height="1024""#));
    assert!(svg.ends_with("</svg>"));
}

#[test]
fn trim_cuts_transparent_and_solid_margins() {
    let mut img = image::RgbaImage::from_pixel(50, 40, image::Rgba([255, 255, 255, 255]));
    for y in 10..20 {
        for x in 5..30 {
            img.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
        }
    }
    let t = core::trim_logo(&img);
    assert_eq!(t.dimensions(), (25, 10));
    let mut clear = image::RgbaImage::new(30, 30);
    clear.put_pixel(7, 9, image::Rgba([10, 200, 10, 255]));
    assert_eq!(core::trim_logo(&clear).dimensions(), (1, 1));
}

#[test]
fn colors() {
    assert_eq!(core::valid_color("#A1b2C3", "#000000"), "#A1b2C3");
    assert_eq!(core::valid_color("red", "#000000"), "#000000");
    assert_eq!(core::valid_color("#12345", "#000000"), "#000000");
    assert_eq!(core::rgb("#0a0b0c"), [10, 11, 12]);
}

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
fn signatures_bind_key_version_file_and_hash() {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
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
fn prefs_skip_and_snooze() {
    let dir = std::env::temp_dir().join(format!("qrmaker-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = updater::Prefs::new(&dir);
    assert!(!p.hidden("2.0.1"));
    p.skip("2.0.1");
    assert!(updater::Prefs::new(&dir).hidden("2.0.1"));
    assert!(!updater::Prefs::new(&dir).hidden("2.0.2"));
    p.snooze();
    assert!(updater::Prefs::new(&dir).hidden("2.0.2"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn prefs_survive_python_app_deleting_the_folder() {
    // Closing a 1.0.x copy deletes %LOCALAPPDATA%\QR code maker (pywebview private mode), even while 2.x runs.
    let dir = std::env::temp_dir().join(format!("qrmaker-test-gone-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = updater::Prefs::new(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    p.skip("2.0.1");
    assert!(updater::Prefs::new(&dir).hidden("2.0.1"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn prefs_read_python_written_file() {
    // json.dump output of legacy/python-app/updater.py: a float timestamp and Python's spacing.
    let dir = std::env::temp_dir().join(format!("qrmaker-test-py-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let far = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() + 3600.5;
    std::fs::write(dir.join("update.json"), format!("{{\"skip\": \"1.0.9\", \"snooze_until\": {far}}}")).unwrap();
    let p = updater::Prefs::new(&dir);
    assert!(p.hidden("2.0.0"), "snooze from the Python app is honoured");
    std::fs::write(dir.join("update.json"), "{\"skip\": \"2.0.0\", \"snooze_until\": 1.5}").unwrap();
    assert!(updater::Prefs::new(&dir).hidden("2.0.0"));
    assert!(!updater::Prefs::new(&dir).hidden("2.0.1"));
    std::fs::write(dir.join("update.json"), "not json").unwrap();
    assert!(!updater::Prefs::new(&dir).hidden("2.0.1"), "a broken file is ignored");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn vcard_line_breaks_cannot_add_fields() {
    let v = core::build_vcard("A\r\nB", "1\nEMAIL:x@evil", "", "", "");
    assert_eq!(v, "BEGIN:VCARD\nVERSION:3.0\nFN:A\\nB\nN:A\\nB;;;;\nTEL:1EMAIL:x@evil\nEND:VCARD");
}
