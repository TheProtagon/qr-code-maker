//! The form schema (payload::KINDS) must match tests/payload-kinds.json, which the website's
//! tests check too, and every kind must be wired to a typed Payload.

use qrmaker::payload::{self, Input, Payload, KINDS};
use serde_json::{json, Value};
use std::collections::HashMap;

fn schema_as_json() -> Value {
    let kinds: Vec<Value> = KINDS
        .iter()
        .map(|k| {
            let fields: Vec<Value> = k
                .fields
                .iter()
                .map(|f| {
                    json!({
                        "key": f.key, "label": f.label, "input": f.input.as_str(),
                        "placeholder": f.placeholder, "raw": f.raw, "pair": f.pair, "rows": f.rows,
                        "choices": f.choices.iter().map(|(v, l)| json!([v, l])).collect::<Vec<_>>(),
                        "hint": f.hint,
                    })
                })
                .collect();
            json!({ "id": k.id, "label": k.label, "fields": fields })
        })
        .collect();
    Value::Array(kinds)
}

#[test]
fn schema_matches_shared_file() {
    let want: Value = serde_json::from_str(include_str!("../../tests/payload-kinds.json")).unwrap();
    let got = schema_as_json();
    let want = &want["kinds"];
    // Compare kind by kind for a readable failure.
    assert_eq!(got.as_array().unwrap().len(), want.as_array().unwrap().len(), "number of kinds");
    for (g, w) in got.as_array().unwrap().iter().zip(want.as_array().unwrap()) {
        assert_eq!(g, w, "kind {}", w["id"]);
    }
}

#[test]
fn schema_is_consistent() {
    let mut ids = std::collections::HashSet::new();
    for k in KINDS {
        assert!(ids.insert(k.id), "duplicate kind {}", k.id);
        let mut keys = std::collections::HashSet::new();
        for (i, f) in k.fields.iter().enumerate() {
            assert!(keys.insert(f.key), "{}: duplicate field {}", k.id, f.key);
            assert_eq!(f.input == Input::Choice, !f.choices.is_empty(), "{}.{}: choices only on choice fields", k.id, f.key);
            assert_eq!(f.input == Input::Multiline, f.rows > 0, "{}.{}: rows only on multiline fields", k.id, f.key);
            if f.pair {
                let next = k.fields.get(i + 1).unwrap_or_else(|| panic!("{}.{}: pair needs a next field", k.id, f.key));
                assert!(!next.pair, "{}.{}: pairs are two fields, not three", k.id, next.key);
            }
        }
    }
}

/// Every kind accepts an empty form (Ok, nothing to make or a value) and all of its own fields.
#[test]
fn every_kind_accepts_its_fields() {
    for k in KINDS {
        assert!(Payload::from_fields(k.id, &HashMap::new()).is_ok(), "{} with no fields", k.id);
        let all: HashMap<String, String> = k
            .fields
            .iter()
            .map(|f| (f.key.to_string(), f.choices.first().map(|c| c.0).unwrap_or("").to_string()))
            .collect();
        assert!(Payload::from_fields(k.id, &all).is_ok(), "{} with every field", k.id);
        assert_eq!(payload::kind(k.id).unwrap().id, k.id);
    }
}

#[test]
fn typed_payloads_encode() {
    let p = Payload::Wifi { ssid: "Lab".into(), password: "x".into(), security: payload::Security::Wep, hidden: true };
    assert_eq!(p.encode(), "WIFI:T:WEP;S:Lab;P:x;H:true;;");
    let e = Payload::Event {
        title: String::new(),
        start: payload::When::parse("2026-01-02 03:04").unwrap(),
        end: None,
        place: String::new(),
    };
    assert_eq!(e.encode(), "BEGIN:VEVENT\nDTSTART:20260102T030400\nEND:VEVENT");
}

#[test]
fn when_parsing() {
    use payload::When;
    assert_eq!(When::parse("2024-02-29"), Some(When::Date { y: 2024, m: 2, d: 29 }));
    assert_eq!(When::parse("2000-02-29"), Some(When::Date { y: 2000, m: 2, d: 29 }));
    for bad in ["", "2026-1-01", "2026-04-31", "2026-00-10", "2026-12-24 7:00", "2026-12-24 18:60", "2026-12-24 18:00:", "2026-12-24x18:00", "2026-12-24 18:00:00Z", "２０２６-12-24"] {
        assert_eq!(When::parse(bad), None, "{bad:?}");
    }
}
