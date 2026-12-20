//! Colour parsing, validation and the WCAG contrast ratio behind the "too close to scan" warning.

use qrmaker::core;
use serde_json::Value;

#[test]
fn contrast_matches_python() {
    let golden: Value = serde_json::from_str(include_str!("golden.json")).unwrap();
    for case in golden["contrast"].as_array().unwrap() {
        let got = core::contrast_ratio(case["fg"].as_str().unwrap(), case["bg"].as_str().unwrap());
        let want = case["ratio"].as_f64().unwrap();
        assert!((got - want).abs() < 1e-9, "{got} vs {want}");
    }
}

#[test]
fn colors() {
    assert_eq!(core::valid_color("#A1b2C3", "#000000"), "#A1b2C3");
    assert_eq!(core::valid_color("red", "#000000"), "#000000");
    assert_eq!(core::valid_color("#12345", "#000000"), "#000000");
    assert_eq!(core::rgb("#0a0b0c"), [10, 11, 12]);
}

#[test]
fn rgb_parses_both_cases_and_an_optional_hash() {
    assert_eq!(core::rgb("#000000"), [0, 0, 0]);
    assert_eq!(core::rgb("#ffffff"), [255, 255, 255]);
    assert_eq!(core::rgb("#FFFFFF"), [255, 255, 255]);
    assert_eq!(core::rgb("#Ff8000"), [255, 128, 0]);
    assert_eq!(core::rgb("123456"), [0x12, 0x34, 0x56]);
}

/// rgb expects a validated colour; anything else must still not panic.
#[test]
fn rgb_never_panics_on_bad_input() {
    assert_eq!(core::rgb(""), [0, 0, 0]);
    assert_eq!(core::rgb("#"), [0, 0, 0]);
    assert_eq!(core::rgb("#abc"), [0xab, 0, 0], "short hex is not expanded");
    assert_eq!(core::rgb("#zz1234"), [0, 0x12, 0x34]);
    assert_eq!(core::rgb("#éé"), [0, 0, 0], "a cut through a multi-byte character reads as 00");
}

#[test]
fn valid_color_accepts_only_hash_and_six_hex_digits() {
    let d = "#123456";
    for ok in ["#000000", "#ffffff", "#FFFFFF", "#aBcDeF", "#0a0B0c"] {
        assert_eq!(core::valid_color(ok, d), ok);
    }
    for bad in [
        "", "#", "#fff", "#ffff", "#fffff", "#fffffff", "ffffff", "fffffff", "#gggggg", "#12345g", " #ffffff",
        "#ffffff ", "##fffff", "#-12345", "#+12345", "#ffé", "#ff\u{0}fff", "rgb(0,0,0)", "#fffféé"
    ] {
        assert_eq!(core::valid_color(bad, d), d, "{bad:?}");
    }
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn contrast_known_values() {
    assert!(close(core::contrast_ratio("#000000", "#ffffff"), 21.0, 1e-9));
    assert!(close(core::contrast_ratio("#ffffff", "#ffffff"), 1.0, 1e-12));
    assert!(close(core::contrast_ratio("#777777", "#ffffff"), 4.48, 0.005), "WCAG's classic grey-on-white");
    assert!(close(core::contrast_ratio("#0000ff", "#ffffff"), 8.59, 0.005));
    assert!(close(core::contrast_ratio("#ff0000", "#ffffff"), 4.0, 0.005));
}

#[test]
fn contrast_is_symmetric_and_between_1_and_21() {
    let colors = ["#000000", "#ffffff", "#123456", "#fedcba", "#808080", "#ff0000", "#00ff00", "#0000ff", "#777777"];
    for a in colors {
        assert!(close(core::contrast_ratio(a, a), 1.0, 1e-12), "{a} vs itself");
        for b in colors {
            let (x, y) = (core::contrast_ratio(a, b), core::contrast_ratio(b, a));
            assert_eq!(x, y, "{a} / {b}");
            assert!((1.0..=21.0 + 1e-9).contains(&x), "{a} / {b} = {x}");
        }
    }
}

#[test]
fn contrast_grows_as_colours_move_apart() {
    let mut last = 1.0;
    for v in (0..=255u8).rev().step_by(15) {
        let r = core::contrast_ratio(&format!("#{v:02x}{v:02x}{v:02x}"), "#ffffff");
        assert!(r >= last, "#{v:02x} grey: {r} < {last}");
        last = r;
    }
}

/// The app warns below 3:1 (main.rs). Check that line falls where expected for a few pairs.
#[test]
fn warning_threshold_examples() {
    assert!(core::contrast_ratio("#000000", "#ffffff") >= 3.0);
    assert!(core::contrast_ratio("#777777", "#888888") < 3.0);
    assert!(core::contrast_ratio("#ffff00", "#ffffff") < 3.0, "yellow on white is too faint");
    assert!(core::contrast_ratio("#ffffff", "#000000") >= 3.0, "inverted codes still pass the check");
}
