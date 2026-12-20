//! Payload builders: the text that goes inside the QR code for each form type.
//!
//! Fixed cases live in two JSON files so the desktop app cannot drift from the others:
//! `golden.json` (made by the retired Python app) and `../../tests/payload-vectors.json` (shared with
//! website/tests/payloads.test.js). Add new edge cases to the shared file. The tests here cover what
//! JSON can't express: errors, the individual `build_*` functions, and property-style round trips.

mod common;

use common::{fields, Rng};
use qrmaker::core;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn golden() -> Value {
    serde_json::from_str(include_str!("golden.json")).unwrap()
}

fn shared_vectors() -> Value {
    serde_json::from_str(include_str!("../../tests/payload-vectors.json")).unwrap()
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

/// Same trim rule as `strip` in core.rs (private): Unicode whitespace plus U+FEFF at both ends.
fn trimmed(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

// ---------- fixed cases ----------

#[test]
fn payloads_match_python() {
    check_payloads(&golden());
}

/// The same cases run in website/tests/payloads.test.js, so the two apps cannot drift apart.
#[test]
fn payloads_match_shared_vectors() {
    check_payloads(&shared_vectors());
}

/// The website names each test after its note, so every case needs a unique one, and only known kinds.
#[test]
fn shared_vectors_are_well_formed() {
    let v = shared_vectors();
    let mut notes = HashSet::new();
    for case in v["payloads"].as_array().unwrap() {
        let note = case["note"].as_str().expect("every case has a note");
        assert!(notes.insert(note.to_string()), "duplicate note: {note}");
        assert!(case["payload"].is_string() != case["error"].is_string(), "{note}: needs a payload or an error, not both");
        assert!(case["fields"].as_object().unwrap().values().all(Value::is_string), "{note}: fields must be strings");
        let kind = case["kind"].as_str().unwrap();
        let unknown_type_case = case["error"].as_str().is_some_and(|e| e.starts_with("Unknown type"));
        assert!(unknown_type_case || core::build_payload(kind, &HashMap::new()).is_ok(), "{note}: unknown kind {kind}");
    }
    assert!(notes.len() >= 30, "expected the full shared set, got {}", notes.len());
}

#[test]
fn vcard_line_breaks_cannot_add_fields() {
    let v = core::build_vcard("A\r\nB", "1\nEMAIL:x@evil", "", "", "");
    assert_eq!(v, "BEGIN:VCARD\nVERSION:3.0\nFN:A\\nB\nN:A\\nB;;;;\nTEL:1EMAIL:x@evil\nEND:VCARD");
}

// ---------- build_payload rules ----------

#[test]
fn unknown_kind_is_an_error() {
    for kind in ["", "url", "vcard", "Wifi", "WIFI", "text ", "geo"] {
        assert_eq!(
            core::build_payload(kind, &fields(&[("v", "x")])),
            Err(format!("Unknown type: {kind}")),
            "kind {kind:?}"
        );
    }
}

#[test]
fn missing_fields_count_as_empty() {
    let none = HashMap::new();
    for k in qrmaker::payload::KINDS {
        assert_eq!(core::build_payload(k.id, &none).unwrap(), "", "{} with no fields", k.id);
    }
}

/// A field the type doesn't have is an error (a misspelling would otherwise vanish silently).
/// The first unknown name in sorted order is reported, so the message doesn't depend on map order.
#[test]
fn fields_of_other_kinds_are_an_error() {
    let f = fields(&[("ssid", "Home"), ("v", "text"), ("to", "a@b.c"), ("name", "N"), ("phone", "1")]);
    for (kind, first_unknown) in [("wifi", "name"), ("text", "name"), ("email", "name"), ("sms", "name"), ("contact", "ssid")] {
        assert_eq!(core::build_payload(kind, &f), Err(format!("Unknown field for {kind}: {first_unknown}")), "{kind}");
    }
}

/// Only v, pw, body and msg keep surrounding whitespace; every other field is trimmed.
#[test]
fn only_free_text_fields_keep_surrounding_whitespace() {
    let pad = |s: &str| format!(" \t{s}\u{feff}\n");
    let p = |kind: &str, pairs: &[(&str, String)]| {
        let f: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        core::build_payload(kind, &f).unwrap()
    };
    assert_eq!(p("text", &[("v", pad("t"))]), pad("t"));
    assert_eq!(
        p("wifi", &[("ssid", pad("S")), ("pw", pad("P")), ("sec", pad("WEP"))]),
        format!("WIFI:T:WEP;S:S;P:{};;", pad("P"))
    );
    assert_eq!(
        p("email", &[("to", pad("a@b.c")), ("subject", pad("s")), ("body", pad("b"))]),
        "mailto:a@b.c?subject=s&body=%20%09b%EF%BB%BF%0A"
    );
    assert_eq!(p("sms", &[("phone", pad("1")), ("msg", pad("m"))]), format!("SMSTO:1:{}", pad("m")));
    assert_eq!(
        p(
            "contact",
            &[("name", pad("N")), ("phone", pad("1")), ("email", pad("e")), ("org", pad("O")), ("url", pad("u"))]
        ),
        "BEGIN:VCARD\nVERSION:3.0\nFN:N\nN:N;;;;\nORG:O\nTEL:1\nEMAIL:e\nURL:u\nEND:VCARD"
    );
}

// ---------- individual builders ----------

#[test]
fn build_text_is_identity() {
    for s in ["", " ", "hello", "line\nbreak", "😀"] {
        assert_eq!(core::build_text(s), s);
    }
}

#[test]
fn build_wifi_variants() {
    assert_eq!(core::build_wifi("", "pw", "WPA", true), "", "no SSID, no code");
    assert_eq!(core::build_wifi("Net", "pw", "WPA", false), "WIFI:T:WPA;S:Net;P:pw;;");
    assert_eq!(core::build_wifi("Net", "pw", "WPA", true), "WIFI:T:WPA;S:Net;P:pw;H:true;;");
    assert_eq!(core::build_wifi("Net", "pw", "WEP", false), "WIFI:T:WEP;S:Net;P:pw;;");
    assert_eq!(core::build_wifi("Net", "pw", "None", false), "WIFI:T:nopass;S:Net;;");
    assert_eq!(core::build_wifi("Net", "pw", "None", true), "WIFI:T:nopass;S:Net;H:true;;");
    assert_eq!(core::build_wifi("Net", "pw", "nopass", false), "WIFI:T:nopass;S:Net;;");
    // The builder itself does not trim; build_payload does that before calling it.
    assert_eq!(core::build_wifi(" Net ", " pw ", "WPA", false), "WIFI:T:WPA;S: Net ;P: pw ;;");
}

#[test]
fn build_vcard_variants() {
    assert_eq!(core::build_vcard("", "", "", "", ""), "");
    assert_eq!(core::build_vcard("", "", "", "", "x"), "BEGIN:VCARD\nVERSION:3.0\nFN:\nN:;;;;\nURL:x\nEND:VCARD");
    assert_eq!(
        core::build_vcard("N", "1", "e@x", "O", "u"),
        "BEGIN:VCARD\nVERSION:3.0\nFN:N\nN:N;;;;\nORG:O\nTEL:1\nEMAIL:e@x\nURL:u\nEND:VCARD"
    );
    // Lone carriage returns are line breaks too.
    assert_eq!(core::build_vcard("a\rb", "", "", "", ""), "BEGIN:VCARD\nVERSION:3.0\nFN:a\\nb\nN:a\\nb;;;;\nEND:VCARD");
}

#[test]
fn build_email_variants() {
    assert_eq!(core::build_email("", "s", "b"), "");
    assert_eq!(core::build_email("a@b.c", "", ""), "mailto:a@b.c");
    assert_eq!(core::build_email("a@b.c", "s", ""), "mailto:a@b.c?subject=s");
    assert_eq!(core::build_email("a@b.c", "", "b"), "mailto:a@b.c?body=b");
    assert_eq!(core::build_email("a@b.c", "s", "b"), "mailto:a@b.c?subject=s&body=b");
}

#[test]
fn build_sms_variants() {
    assert_eq!(core::build_sms("", "hi"), "");
    assert_eq!(core::build_sms("555", ""), "SMSTO:555:");
    assert_eq!(core::build_sms("555", "a:b"), "SMSTO:555:a:b");
}

#[test]
fn quote_matches_python_urllib() {
    assert_eq!(core::quote(""), "");
    assert_eq!(core::quote("AZaz09_.-~/"), "AZaz09_.-~/");
    assert_eq!(core::quote(" +&=?#%"), "%20%2B%26%3D%3F%23%25");
    assert_eq!(core::quote("!'()*"), "%21%27%28%29%2A");
    assert_eq!(core::quote("é"), "%C3%A9");
    assert_eq!(core::quote("😀"), "%F0%9F%98%80");
    assert_eq!(core::quote("\0\x7f"), "%00%7F");
}

// ---------- property-style round trips (fixed seeds, so failures reproduce) ----------

/// Split a Wi-Fi payload back into its fields, undoing the backslash escapes.
fn parse_wifi(payload: &str) -> Vec<(String, String)> {
    let body = payload.strip_prefix("WIFI:").expect("WIFI: prefix");
    let body = body.strip_suffix(";;").expect(";; suffix");
    let (mut out, mut cur, mut esc) = (Vec::new(), String::new(), false);
    let mut push = |cur: &mut String| {
        let (k, v) = cur.split_once(':').expect("key:value");
        out.push((k.to_string(), v.to_string()));
        cur.clear();
    };
    for ch in body.chars() {
        if esc {
            assert!(matches!(ch, '\\' | ';' | ',' | ':' | '"'), "unexpected escape of {ch:?} in {payload:?}");
            cur.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == ';' {
            push(&mut cur);
        } else if matches!(ch, ',' | '"') || (ch == ':' && cur.contains(':')) {
            panic!("unescaped {ch:?} in a value of {payload:?}");
        } else {
            cur.push(ch);
        }
    }
    assert!(!esc, "dangling backslash in {payload:?}");
    push(&mut cur);
    out
}

#[test]
fn wifi_escaping_round_trips() {
    let mut rng = Rng::new(0x5EED_0001);
    for _ in 0..3000 {
        let (ssid, pw) = (rng.tricky_string(12), rng.tricky_string(12));
        let got = core::build_payload("wifi", &fields(&[("ssid", &ssid), ("pw", &pw)])).unwrap();
        let want_ssid = trimmed(&ssid);
        if want_ssid.is_empty() {
            assert_eq!(got, "", "blank SSID {ssid:?}");
            continue;
        }
        let parsed = parse_wifi(&got);
        let expect = vec![("T".into(), "WPA".into()), ("S".into(), want_ssid.to_string()), ("P".into(), pw.clone())];
        assert_eq!(parsed, expect, "ssid {ssid:?} pw {pw:?} -> {got:?}");
    }
}

fn unescape_vcard(v: &str) -> String {
    let (mut out, mut chars) = (String::new(), v.chars());
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some(c @ ('\\' | ',' | ';')) => out.push(c),
                other => panic!("bad escape {other:?} in {v:?}"),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn vcard_escaping_round_trips_and_keeps_one_field_per_line() {
    let mut rng = Rng::new(0x5EED_0002);
    for _ in 0..3000 {
        let raw: Vec<String> = (0..5).map(|_| rng.tricky_string(10)).collect();
        let f = fields(&[("name", &raw[0]), ("phone", &raw[1]), ("email", &raw[2]), ("org", &raw[3]), ("url", &raw[4])]);
        let got = core::build_payload("contact", &f).unwrap();
        let t: Vec<&str> = raw.iter().map(|s| trimmed(s)).collect();
        if t.iter().all(|s| s.is_empty()) {
            assert_eq!(got, "");
            continue;
        }
        let lines: Vec<&str> = got.split('\n').collect();
        assert!(!got.contains('\r'), "{got:?}");
        let optional = [t[3], t[1], t[2], t[4]].iter().filter(|s| !s.is_empty()).count();
        assert_eq!(lines.len(), 5 + optional, "one line per field: {got:?}");
        assert_eq!(&lines[..2], ["BEGIN:VCARD", "VERSION:3.0"]);
        assert_eq!(*lines.last().unwrap(), "END:VCARD");
        let name = t[0].replace("\r\n", "\n").replace('\r', "\n");
        assert_eq!(unescape_vcard(lines[2].strip_prefix("FN:").unwrap()), name, "{got:?}");
        let n = lines[3].strip_prefix("N:").unwrap().strip_suffix(";;;;").unwrap();
        assert_eq!(unescape_vcard(n), name);
        let one_line = |s: &str| s.replace(['\r', '\n'], "");
        let mut i = 4;
        for (prefix, value, escaped) in [("ORG:", t[3], true), ("TEL:", t[1], false), ("EMAIL:", t[2], false), ("URL:", t[4], false)] {
            if value.is_empty() {
                continue;
            }
            let line = lines[i].strip_prefix(prefix).unwrap_or_else(|| panic!("{prefix} expected in {got:?}"));
            if escaped {
                assert_eq!(unescape_vcard(line), value.replace("\r\n", "\n").replace('\r', "\n"));
            } else {
                assert_eq!(line, one_line(value));
            }
            i += 1;
        }
    }
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(&b[i + 1..i + 3]).unwrap();
            assert!(h.bytes().all(|c| c.is_ascii_digit() || (b'A'..=b'F').contains(&c)), "uppercase hex: {s}");
            out.push(u8::from_str_radix(h, 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

#[test]
fn quote_round_trips_and_uses_only_safe_characters() {
    let mut rng = Rng::new(0x5EED_0003);
    for _ in 0..3000 {
        let s = rng.tricky_string(16);
        let q = core::quote(&s);
        assert!(
            q.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-~/%".contains(&b)),
            "{s:?} -> {q:?}"
        );
        assert_eq!(percent_decode(&q), s.as_bytes(), "{s:?} -> {q:?}");
    }
}

#[test]
fn email_round_trips() {
    let mut rng = Rng::new(0x5EED_0004);
    for _ in 0..2000 {
        let (subject, body) = (rng.tricky_string(12), rng.tricky_string(12));
        let got = core::build_payload("email", &fields(&[("to", "a@b.c"), ("subject", &subject), ("body", &body)])).unwrap();
        let rest = got.strip_prefix("mailto:a@b.c").unwrap();
        let mut parsed = HashMap::new();
        if let Some(q) = rest.strip_prefix('?') {
            for pair in q.split('&') {
                let (k, v) = pair.split_once('=').expect("key=value");
                assert!(parsed.insert(k.to_string(), String::from_utf8(percent_decode(v)).unwrap()).is_none());
            }
        } else {
            assert_eq!(rest, "");
        }
        let want_subject = trimmed(&subject);
        assert_eq!(parsed.get("subject").map(String::as_str), (!want_subject.is_empty()).then_some(want_subject));
        assert_eq!(parsed.get("body").map(String::as_str), (!body.is_empty()).then_some(body.as_str()));
    }
}

#[test]
fn text_and_sms_message_are_never_changed() {
    let mut rng = Rng::new(0x5EED_0005);
    for _ in 0..2000 {
        let s = rng.tricky_string(20);
        assert_eq!(core::build_payload("text", &fields(&[("v", &s)])).unwrap(), s);
        assert_eq!(core::build_payload("sms", &fields(&[("phone", "1"), ("msg", &s)])).unwrap(), format!("SMSTO:1:{s}"));
    }
}
