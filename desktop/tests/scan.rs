//! Scan tests: render codes the way the app does, then read them back with an independent QR
//! decoder (rqrr). Catches a code that looks right but doesn't scan: logo too big, colours too
//! close, wrong quiet zone, rounding at odd sizes. Replaces checking render_samples by hand.

use image::{Rgba, RgbaImage, RgbImage};
use qrmaker::core::{self, Style};
use std::collections::HashMap;

/// Decode every QR code in an RGB image; returns the decoded texts.
fn decode(img: &RgbImage) -> Vec<String> {
    let (w, h) = img.dimensions();
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w as usize, h as usize, |x, y| {
        let p = img.get_pixel(x as u32, y as u32).0;
        // Rec. 601 luma, like a camera's greyscale.
        ((299 * p[0] as u32 + 587 * p[1] as u32 + 114 * p[2] as u32) / 1000) as u8
    });
    prepared
        .detect_grids()
        .into_iter()
        .filter_map(|g| g.decode().ok().map(|(_, text)| text))
        .collect()
}

fn assert_scans(payload: &str, style: &Style, what: &str) {
    let img = core::make_png(payload, style).unwrap();
    let got = decode(&img);
    assert_eq!(got, vec![payload.to_string()], "{what}: ec {}, size {}, {} on {}", style.ec, style.size, style.fg, style.bg);
}

fn fields(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// One payload of every kind, plus unicode and a long one.
fn payloads() -> Vec<(String, String)> {
    let cases: Vec<(&str, &str, HashMap<String, String>)> = vec![
        ("text", "url", fields(&[("v", "https://example.com/some/path?x=1&y=two")])),
        ("text", "unicode", fields(&[("v", "héllo, 世界 ✓ 😀")])),
        ("text", "long", fields(&[("v", &"The quick brown fox jumps over the lazy dog. ".repeat(6))])),
        ("wifi", "wifi", fields(&[("ssid", "Home;Net"), ("pw", "p@ss:w,o\"rd\\"), ("sec", "WPA")])),
        ("contact", "contact", fields(&[("name", "Alex, Kim"), ("org", "Acme; Inc"), ("phone", "+1 555 0100"), ("email", "alex@example.com"), ("url", "https://example.com")])),
        ("email", "email", fields(&[("to", "hello@example.com"), ("subject", "Hi there!"), ("body", "Line 1\nLine 2 é")])),
        ("sms", "sms", fields(&[("phone", "+15550100"), ("msg", "On my way")])),
        ("location", "location", fields(&[("lat", "-33.8568"), ("lon", "151.2153"), ("name", "Opera House")])),
        ("event", "event", fields(&[("title", "Team dinner"), ("start", "2026-12-24 18:00"), ("end", "2026-12-24 21:00"), ("place", "Café Central")])),
    ];
    cases
        .into_iter()
        .map(|(kind, name, f)| (name.to_string(), core::build_payload(kind, &f).unwrap()))
        .collect()
}

#[test]
fn every_kind_scans_at_every_ec_level() {
    for (name, payload) in payloads() {
        for ec in core::EC_LEVELS {
            let style = Style { fg: "#000000", bg: "#ffffff", ec, size: 512, logo: None };
            assert_scans(&payload, &style, &name);
        }
    }
}

/// Export sizes from the app, plus odd ones where module edges fall between pixels.
#[test]
fn scans_at_every_export_size() {
    let payload = "https://example.com/some/path?x=1";
    for size in [256, 512, 1024, 2048, 333, 401, 777] {
        let style = Style { fg: "#000000", bg: "#ffffff", ec: "M", size, logo: None };
        assert_scans(payload, &style, "size");
    }
}

/// The largest payload each level holds must still scan (version 40 is the densest grid).
#[test]
fn near_capacity_scans() {
    for (ec, len) in [("L", 2900), ("H", 1200)] {
        let payload = "x".repeat(len);
        let m = core::make_matrix(&payload, ec).unwrap();
        assert!(core::version_of(&m) >= 30, "{ec}: expected a dense code, got version {}", core::version_of(&m));
        let style = Style { fg: "#000000", bg: "#ffffff", ec, size: 2048, logo: None };
        assert_scans(&payload, &style, "near capacity");
    }
}

/// Colour pairs at or above the app's warning threshold (contrast 3:1) must scan.
#[test]
fn colour_pairs_the_app_allows_scan() {
    let pairs = [
        ("#111111", "#ffffff"),
        ("#1a237e", "#fff8e1"), // dark blue on cream
        ("#b71c1c", "#ffffff"), // red on white
        ("#2e7d32", "#f1f8e9"), // green on pale green
        ("#5e35b1", "#ede7f6"), // purple on lavender
        ("#767676", "#ffffff"), // grey right around 4.5:1
        ("#949494", "#ffffff"), // grey just above the 3:1 warning
    ];
    let payload = core::build_payload("text", &fields(&[("v", "https://example.com/colours")])).unwrap();
    for (fg, bg) in pairs {
        let ratio = core::contrast_ratio(fg, bg);
        assert!(ratio >= 3.0, "{fg} on {bg} is {ratio:.2}, below the app's warning; fix the test pair");
        let style = Style { fg, bg, ec: "M", size: 512, logo: None };
        assert_scans(&payload, &style, "colours");
    }
}

/// A solid square logo: the worst case, since it hides every module under it.
fn solid_logo(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba([220, 40, 40, 255]))
}

/// A busy logo with a transparent margin (trimmed away before placing) and stripes.
fn busy_logo() -> RgbaImage {
    let mut img = RgbaImage::from_pixel(300, 200, Rgba([0, 0, 0, 0]));
    for y in 30..170 {
        for x in 40..260 {
            let c = if (x / 7 + y / 7) % 2 == 0 { [10, 10, 10, 255] } else { [30, 144, 255, 255] };
            img.put_pixel(x, y, Rgba(c));
        }
    }
    img
}

/// With a logo the app always uses level H; every kind must still scan with the logo on top.
#[test]
fn every_kind_scans_with_a_logo() {
    let logos = [("square", solid_logo(64, 64)), ("wide", solid_logo(400, 100)), ("tall", solid_logo(90, 300)), ("busy", busy_logo())];
    for (name, payload) in payloads() {
        for (logo_name, logo) in &logos {
            for size in [512, 1024] {
                let style = Style { fg: "#111111", bg: "#ffffff", ec: "H", size, logo: Some(logo) };
                assert_scans(&payload, &style, &format!("{name} with {logo_name} logo"));
            }
        }
    }
}

// Note: rqrr can't catch the Japanese kanji-mode bug (matrix.rs, japanese_text_is_stored_as_utf8_bytes):
// it turns kanji segments back into raw bytes and reads the whole result as UTF-8, so it recovers the
// typed text where ZXing-based phone scanners show other characters.

/// The densest code the app allows with a logo still scans with one.
#[test]
fn long_payload_with_logo_scans() {
    let payload = "y".repeat(1000);
    let logo = solid_logo(64, 64);
    let style = Style { fg: "#000000", bg: "#ffffff", ec: "H", size: 2048, logo: Some(&logo) };
    assert_scans(&payload, &style, "long with logo");
}

/// Why the app forces level H with a logo: at level L the same logo hides too much to recover.
/// Also proves these tests can fail, i.e. the decoder really checks the modules under the logo.
#[test]
fn logo_at_level_l_does_not_scan() {
    let payload = "https://example.com/some/longer/path?with=query&and=more";
    let logo = solid_logo(64, 64);
    let style = Style { fg: "#000000", bg: "#ffffff", ec: "L", size: 512, logo: Some(&logo) };
    let got = decode(&core::make_png(payload, &style).unwrap());
    assert!(!got.contains(&payload.to_string()), "a solid logo at level L unexpectedly scanned");
}

/// Sanity check that the decoder isn't just agreeing with anything: a blank image has no code.
#[test]
fn blank_image_has_no_code() {
    let img = RgbImage::from_pixel(256, 256, image::Rgb([255, 255, 255]));
    assert!(decode(&img).is_empty());
}
