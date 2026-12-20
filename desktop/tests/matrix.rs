//! The module grid: versions, error-correction levels, capacity limits and the fixed QR patterns.

use qrcode::bits::Bits;
use qrcode::types::Version;
use qrcode::QrCode;
use qrmaker::core::{self, Matrix, Style, EC_LEVELS};

fn version(payload: &str, ec: &str) -> usize {
    core::version_of(&core::make_matrix(payload, ec).unwrap())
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
fn too_long_error_reads_well() {
    let e = core::make_matrix(&"x".repeat(3000), "L").err().unwrap();
    assert_eq!(e, core::PayloadTooLong);
    assert_eq!(e.to_string(), "Data too long");
}

#[test]
fn version_and_ec() {
    let m = core::make_matrix("hello", "M").unwrap();
    assert_eq!(core::version_of(&m), 1);
    assert_eq!(m.size, 21);
}

#[test]
fn empty_payload_is_a_version_1_code() {
    for ec in EC_LEVELS {
        assert_eq!(version("", ec), 1, "ec {ec}");
    }
}

#[test]
fn size_is_17_plus_4_per_version() {
    for len in (0..=1200).step_by(97) {
        let m = core::make_matrix(&"x".repeat(len), "M").unwrap();
        let v = core::version_of(&m);
        assert!((1..=40).contains(&v));
        assert_eq!(m.size, 17 + 4 * v);
        assert_eq!(m.dark.len(), m.size * m.size);
    }
}

#[test]
fn version_grows_with_length_and_never_shrinks() {
    for ec in EC_LEVELS {
        let mut last = 1;
        for len in (0..=1200).step_by(75) {
            let v = version(&"x".repeat(len), ec);
            assert!(v >= last, "ec {ec}: len {len} gave v{v} after v{last}");
            last = v;
        }
        assert!(last > 20, "ec {ec}: 1200 bytes needs a large code, got v{last}");
    }
}

#[test]
fn stronger_error_correction_never_needs_a_smaller_code() {
    for len in (1..=1200).step_by(119) {
        let p = "x".repeat(len);
        let vs: Vec<usize> = EC_LEVELS.iter().map(|ec| version(&p, ec)).collect();
        assert!(vs.windows(2).all(|w| w[0] <= w[1]), "len {len}: L/M/Q/H versions {vs:?}");
    }
}

/// Largest payload of each kind that fits version 1 and version 40, per level (ISO 18004 table 7).
/// One more character must need version 2, or fail.
#[test]
fn capacity_boundaries_match_the_qr_spec() {
    // (character, [L, M, Q, H] at version 1, [L, M, Q, H] at version 40)
    let table: [(char, [usize; 4], [usize; 4]); 3] = [
        ('x', [17, 14, 11, 7], [2953, 2331, 1663, 1273]), // byte mode
        ('7', [41, 34, 27, 17], [7089, 5596, 3993, 3057]), // numeric mode
        ('Z', [25, 20, 16, 10], [4296, 3391, 2420, 1852]), // alphanumeric mode
    ];
    for (ch, v1, v40) in table {
        for (i, ec) in EC_LEVELS.iter().enumerate() {
            let s = |n: usize| ch.to_string().repeat(n);
            assert_eq!(version(&s(v1[i]), ec), 1, "{ch} x{} at {ec} fits version 1", v1[i]);
            assert_eq!(version(&s(v1[i] + 1), ec), 2, "{ch} x{} at {ec} needs version 2", v1[i] + 1);
            assert_eq!(version(&s(v40[i]), ec), 40, "{ch} x{} at {ec} fits version 40", v40[i]);
            assert!(core::make_matrix(&s(v40[i] + 1), ec).is_err(), "{ch} x{} at {ec} is too long", v40[i] + 1);
        }
    }
}

/// Multi-byte characters count by their UTF-8 bytes: 8 x "é" is 16 bytes (fits v1-L's 17), 9 is 18.
#[test]
fn capacity_counts_utf8_bytes() {
    assert_eq!(version(&"é".repeat(8), "L"), 1);
    assert_eq!(version(&"é".repeat(9), "L"), 2);
}

#[test]
fn unknown_error_correction_falls_back_to_m() {
    let p = "https://example.com/some/path";
    let m = core::make_matrix(p, "M").unwrap().dark;
    for ec in ["", "X", "m", "h", "medium"] {
        assert_eq!(core::make_matrix(p, ec).unwrap().dark, m, "ec {ec:?}");
    }
    assert!(matches!(core::ec_level("H"), qrcode::EcLevel::H));
    assert!(matches!(core::ec_level("l"), qrcode::EcLevel::M), "levels are case-sensitive");
}

#[test]
fn levels_give_different_codes() {
    let p = "https://example.com";
    let codes: Vec<Vec<bool>> = EC_LEVELS.iter().map(|ec| core::make_matrix(p, ec).unwrap().dark).collect();
    for i in 0..4 {
        for j in i + 1..4 {
            assert_ne!(codes[i], codes[j], "{} vs {}", EC_LEVELS[i], EC_LEVELS[j]);
        }
    }
}

#[test]
fn same_input_same_code() {
    let a = core::make_matrix("repeatable", "Q").unwrap();
    let b = core::make_matrix("repeatable", "Q").unwrap();
    assert_eq!(a.dark, b.dark);
    assert_ne!(a.dark, core::make_matrix("repeatablE", "Q").unwrap().dark);
}

fn assert_finder(m: &Matrix, top: usize, left: usize) {
    for r in 0..7 {
        for c in 0..7 {
            let ring = r.min(c).min(6 - r).min(6 - c); // 0 = outer ring, 1 = light ring, 2+ = core
            assert_eq!(m.get(top + r, left + c), ring != 1, "finder at ({top},{left}), cell ({r},{c})");
        }
    }
}

#[test]
fn finder_and_timing_patterns_are_in_place() {
    for payload in ["", "hello", &"x".repeat(500)] {
        for ec in EC_LEVELS {
            let m = core::make_matrix(payload, ec).unwrap();
            let n = m.size;
            assert_finder(&m, 0, 0);
            assert_finder(&m, 0, n - 7);
            assert_finder(&m, n - 7, 0);
            // Light separators around the top-left finder.
            for i in 0..8 {
                assert!(!m.get(7, i) && !m.get(i, 7));
            }
            // Timing patterns: alternate along row 6 and column 6 between the finders.
            for i in 8..n - 8 {
                assert_eq!(m.get(6, i), i % 2 == 0, "row 6, col {i}");
                assert_eq!(m.get(i, 6), i % 2 == 0, "col 6, row {i}");
            }
            // The always-dark module beside the bottom-left finder.
            assert!(m.get(n - 8, 8));
        }
    }
}

/// The matrix the same bytes give in plain byte mode, at the given version and level.
fn byte_mode_matrix(payload: &str, version: usize, ec: &str) -> Vec<bool> {
    let ec = core::ec_level(ec);
    let mut bits = Bits::new(Version::Normal(version as i16));
    bits.push_byte_data(payload.as_bytes()).unwrap();
    bits.push_terminator(ec).unwrap();
    let code = QrCode::with_bits(bits, ec).unwrap();
    code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect()
}

/// Text without any ASCII can only be stored as bytes (UTF-8). Any other mode would make a scanner
/// read different characters, so the matrix must equal the plain byte-mode one.
#[test]
fn non_ascii_text_is_stored_as_utf8_bytes() {
    for p in ["สวัสดีครับ", "สวัสดี ยินดีต้อนรับ", "中文测试", "こんにちは世界", "Привет", "😀🍵", "éàü"] {
        for ec in EC_LEVELS {
            let m = core::make_matrix(p, ec).unwrap();
            assert_eq!(m.dark, byte_mode_matrix(p, core::version_of(&m), ec), "{p} at {ec}");
        }
    }
}

/// Regression: the qrcode crate's automatic segmentation treats some UTF-8 byte pairs as Shift JIS and
/// stores them in Kanji mode. "日本語のテキスト" got a Kanji segment in the middle (the bytes of "テキスト"),
/// so a phone read Shift JIS kanji there instead of the katakana that was typed. make_matrix now stores
/// any non-ASCII text as plain bytes, like the website. Mixed ASCII and Japanese counts as non-ASCII.
#[test]
fn japanese_text_is_stored_as_utf8_bytes() {
    let long = "東京都千代田区丸の内一丁目テキスト".repeat(20);
    for p in ["日本語のテキスト", "テキスト", "カタカナとひらがな", "Tel 03-1234-5678 テキスト", "WIFI:T:WPA;S:カフェ;P:x;;", long.as_str()] {
        for ec in EC_LEVELS {
            let m = core::make_matrix(p, ec).unwrap();
            assert_eq!(m.dark, byte_mode_matrix(p, core::version_of(&m), ec), "{p} at {ec}");
        }
    }
}

/// Byte-mode codes still use the smallest version the text fits in.
#[test]
fn non_ascii_uses_the_smallest_version() {
    for p in ["é", "テキスト", &"日本".repeat(30), &"😀".repeat(100)] {
        for ec in EC_LEVELS {
            let v = core::version_of(&core::make_matrix(p, ec).unwrap());
            if v > 1 {
                let mut bits = Bits::new(Version::Normal(v as i16 - 1));
                let fits = bits.push_byte_data(p.as_bytes()).is_ok() && bits.push_terminator(core::ec_level(ec)).is_ok();
                assert!(!fits, "{p:?} at {ec}: version {v} chosen but {} would do", v - 1);
            }
        }
    }
}

/// The byte limit for non-ASCII text is the byte-mode capacity of version 40 (2953 bytes at L, 1273 at H).
#[test]
fn non_ascii_capacity_limit() {
    // "é" is 2 bytes in UTF-8; "x" pads to an exact byte count.
    let text = |bytes: usize| format!("{}{}", "é".repeat(bytes / 2), "x".repeat(bytes % 2));
    for (ec, cap) in [("L", 2953), ("H", 1273)] {
        let m = core::make_matrix(&text(cap), ec).unwrap();
        assert_eq!(core::version_of(&m), 40, "{ec}");
        assert!(core::make_matrix(&text(cap + 1), ec).is_err(), "{ec}: one byte over");
    }
}
