//! What a QR code says, as data and as types.
//!
//! - `KINDS` is the form schema: every payload type, its fields, and how each is edited. The desktop
//!   UI builds its tabs and forms from it. The website has the same schema in qr.js (`QRCore.KINDS`);
//!   tests/payload-kinds.json pins both so they can't drift.
//! - `Payload` is the typed form of one code. `Payload::from_fields` turns form text into it (trimming,
//!   validating, rejecting unknown field names); `Payload::encode` turns it into the QR text.
//!
//! Adding a type: add a `KindSpec` here and in qr.js, a `Payload` variant, its cases in
//! tests/payload-vectors.json, and update tests/payload-kinds.json. Both UIs pick it up.

use crate::core::{build_email, build_sms, build_vcard, build_wifi, esc_vcard as esc_text, quote, strip};
use std::collections::HashMap;
use std::fmt::Write as _;

// ---------- schema ----------

/// How a form field is edited.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Line,
    Multiline,
    Password,
    Choice,
}

impl Input {
    pub fn as_str(self) -> &'static str {
        match self {
            Input::Line => "line",
            Input::Multiline => "multiline",
            Input::Password => "password",
            Input::Choice => "choice",
        }
    }
}

#[derive(Debug)]
pub struct FieldSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub input: Input,
    pub placeholder: &'static str,
    /// Kept exactly as typed; every other field is trimmed (see `core::strip`).
    pub raw: bool,
    /// Shares a row with the next field.
    pub pair: bool,
    /// Text rows for `Input::Multiline`, else 0.
    pub rows: u8,
    /// (value, label) pairs for `Input::Choice`; the first is the default.
    pub choices: &'static [(&'static str, &'static str)],
    /// Keyboard hint: "", "email", "tel", "url", "decimal" or "datetime".
    pub hint: &'static str,
}

#[derive(Debug)]
pub struct KindSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub fields: &'static [FieldSpec],
}

impl KindSpec {
    pub fn field(&self, key: &str) -> Option<&FieldSpec> {
        self.fields.iter().find(|f| f.key == key)
    }
}

const fn line(key: &'static str, label: &'static str, placeholder: &'static str, hint: &'static str) -> FieldSpec {
    FieldSpec { key, label, input: Input::Line, placeholder, raw: false, pair: false, rows: 0, choices: &[], hint }
}
const fn multiline(key: &'static str, label: &'static str, placeholder: &'static str, rows: u8) -> FieldSpec {
    FieldSpec { key, label, input: Input::Multiline, placeholder, raw: true, pair: false, rows, choices: &[], hint: "" }
}
const fn paired(mut f: FieldSpec) -> FieldSpec {
    f.pair = true;
    f
}

pub const KINDS: &[KindSpec] = &[
    KindSpec { id: "text", label: "Text / URL", fields: &[multiline("v", "Text or link", "https://example.com", 3)] },
    KindSpec {
        id: "wifi",
        label: "Wi-Fi",
        fields: &[
            line("ssid", "Network name", "HomeWiFi", ""),
            FieldSpec { key: "pw", label: "Password", input: Input::Password, placeholder: "", raw: true, pair: false, rows: 0, choices: &[], hint: "" },
            FieldSpec {
                key: "sec",
                label: "Security",
                input: Input::Choice,
                placeholder: "",
                raw: false,
                pair: false,
                rows: 0,
                choices: &[("WPA", "WPA"), ("WEP", "WEP"), ("None", "None (open)")],
                hint: "",
            },
        ],
    },
    KindSpec {
        id: "contact",
        label: "Contact",
        fields: &[
            paired(line("name", "Name", "Alex Kim", "")),
            line("org", "Company", "Acme", ""),
            paired(line("phone", "Phone", "+1 555 0100", "tel")),
            line("email", "Email", "alex@example.com", "email"),
            line("url", "Website", "https://example.com", "url"),
        ],
    },
    KindSpec {
        id: "email",
        label: "Email",
        fields: &[
            line("to", "To", "hello@example.com", "email"),
            line("subject", "Subject", "Hi", ""),
            multiline("body", "Message", "", 2),
        ],
    },
    KindSpec {
        id: "sms",
        label: "SMS",
        fields: &[line("phone", "Phone", "+1 555 0100", "tel"), multiline("msg", "Message", "On my way", 2)],
    },
    KindSpec {
        id: "location",
        label: "Location",
        fields: &[
            paired(line("lat", "Latitude", "52.3731", "decimal")),
            line("lon", "Longitude", "4.8922", "decimal"),
            line("name", "Place name (optional)", "Dam Square", ""),
        ],
    },
    KindSpec {
        id: "event",
        label: "Event",
        fields: &[
            line("title", "Title", "Team dinner", ""),
            paired(line("start", "Starts", "2026-12-24 18:00", "datetime")),
            line("end", "Ends (optional)", "2026-12-24 21:00", "datetime"),
            line("place", "Location (optional)", "Café Central", ""),
        ],
    },
];

pub fn kind(id: &str) -> Option<&'static KindSpec> {
    KINDS.iter().find(|k| k.id == id)
}

// ---------- typed payloads ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Wpa,
    Wep,
    Open,
}

impl Security {
    fn as_str(self) -> &'static str {
        match self {
            Security::Wpa => "WPA",
            Security::Wep => "WEP",
            Security::Open => "None",
        }
    }
}

/// A calendar date, optionally with a time of day (local, "floating" time: no time zone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Date { y: u16, m: u8, d: u8 },
    DateTime { y: u16, m: u8, d: u8, h: u8, min: u8, s: u8 },
}

impl When {
    /// Parse "YYYY-MM-DD", "YYYY-MM-DD HH:MM" or "YYYY-MM-DDTHH:MM", each optionally with ":SS".
    pub fn parse(text: &str) -> Option<When> {
        let b = text.as_bytes();
        let num = |from: usize, len: usize| -> Option<u32> {
            let s = text.get(from..from + len)?;
            s.bytes().all(|c| c.is_ascii_digit()).then(|| s.parse().ok())?
        };
        if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let (y, m, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
        if !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) {
            return None;
        }
        let (y, m, d) = (y as u16, m as u8, d as u8);
        if b.len() == 10 {
            return Some(When::Date { y, m, d });
        }
        if !matches!(b[10], b' ' | b'T') || !(b.len() == 16 || b.len() == 19) || b[13] != b':' {
            return None;
        }
        let (h, min) = (num(11, 2)?, num(14, 2)?);
        let s = if b.len() == 19 {
            if b[16] != b':' {
                return None;
            }
            num(17, 2)?
        } else {
            0
        };
        if h > 23 || min > 59 || s > 59 {
            return None;
        }
        Some(When::DateTime { y, m, d, h: h as u8, min: min as u8, s: s as u8 })
    }

    fn key(self) -> (u16, u8, u8, u8, u8, u8) {
        match self {
            When::Date { y, m, d } => (y, m, d, 0, 0, 0),
            When::DateTime { y, m, d, h, min, s } => (y, m, d, h, min, s),
        }
    }

    /// The iCalendar property suffix: ";VALUE=DATE:20261224" or ":20261224T180000".
    fn ical(self) -> String {
        match self {
            When::Date { y, m, d } => format!(";VALUE=DATE:{y:04}{m:02}{d:02}"),
            When::DateTime { y, m, d, h, min, s } => format!(":{y:04}{m:02}{d:02}T{h:02}{min:02}{s:02}"),
        }
    }
}

fn days_in_month(y: u32, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A coordinate as typed ("-33.8688"), checked to be a plain decimal within ±`limit`.
fn coordinate(text: &str, limit: f64) -> Option<String> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (int, frac) = digits.split_once('.').unwrap_or((digits, "0"));
    let plain = !int.is_empty()
        && int.len() <= 3
        && !frac.is_empty()
        && int.bytes().chain(frac.bytes()).all(|c| c.is_ascii_digit());
    let value: f64 = text.parse().ok()?;
    (plain && value.abs() <= limit).then(|| text.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Payload {
    Text(String),
    Wifi { ssid: String, password: String, security: Security, hidden: bool },
    Contact { name: String, org: String, phone: String, email: String, url: String },
    Email { to: String, subject: String, body: String },
    Sms { phone: String, message: String },
    /// `lat` and `lon` are validated decimals, kept as typed.
    Location { lat: String, lon: String, name: String },
    Event { title: String, start: When, end: Option<When>, place: String },
}

pub const ERR_LAT: &str = "Latitude must be a number from -90 to 90.";
pub const ERR_LON: &str = "Longitude must be a number from -180 to 180.";
pub const ERR_START: &str = "Start: use YYYY-MM-DD or YYYY-MM-DD HH:MM.";
pub const ERR_END: &str = "End: use YYYY-MM-DD or YYYY-MM-DD HH:MM.";
pub const ERR_MIXED: &str = "Start and end must both have a time, or both be dates only.";
pub const ERR_ORDER: &str = "The event ends before it starts.";

impl Payload {
    /// Read form text for a type. `Ok(None)` means the form isn't filled in enough to make a code yet.
    /// Errors are messages for the user, the same words the website shows.
    pub fn from_fields(kind_id: &str, fields: &HashMap<String, String>) -> Result<Option<Payload>, String> {
        let spec = kind(kind_id).ok_or_else(|| format!("Unknown type: {kind_id}"))?;
        // Sorted so the message is the same whatever the map's order.
        let mut unknown: Vec<&str> = fields.keys().map(String::as_str).filter(|k| spec.field(k).is_none()).collect();
        unknown.sort_unstable();
        if let Some(k) = unknown.first() {
            return Err(format!("Unknown field for {kind_id}: {k}"));
        }
        let g = |key: &str| -> String {
            let f = spec.field(key).expect("schema has the field");
            let v = fields.get(key).map(String::as_str).unwrap_or("");
            if f.raw { v.to_string() } else { strip(v).to_string() }
        };
        Ok(Some(match kind_id {
            "text" => Payload::Text(g("v")),
            "wifi" => {
                let security = match g("sec").as_str() {
                    "" | "WPA" => Security::Wpa,
                    "WEP" => Security::Wep,
                    "None" => Security::Open,
                    other => return Err(format!("Unknown Wi-Fi security: {other}")),
                };
                Payload::Wifi { ssid: g("ssid"), password: g("pw"), security, hidden: false }
            }
            "contact" => Payload::Contact { name: g("name"), org: g("org"), phone: g("phone"), email: g("email"), url: g("url") },
            "email" => Payload::Email { to: g("to"), subject: g("subject"), body: g("body") },
            "sms" => Payload::Sms { phone: g("phone"), message: g("msg") },
            "location" => {
                let (lat, lon) = (g("lat"), g("lon"));
                if lat.is_empty() || lon.is_empty() {
                    return Ok(None);
                }
                let lat = coordinate(&lat, 90.0).ok_or(ERR_LAT)?;
                let lon = coordinate(&lon, 180.0).ok_or(ERR_LON)?;
                Payload::Location { lat, lon, name: g("name") }
            }
            "event" => {
                let (start, end) = (g("start"), g("end"));
                if start.is_empty() {
                    return Ok(None);
                }
                let start = When::parse(&start).ok_or(ERR_START)?;
                let end = if end.is_empty() { None } else { Some(When::parse(&end).ok_or(ERR_END)?) };
                if let Some(end) = end {
                    if std::mem::discriminant(&start) != std::mem::discriminant(&end) {
                        return Err(ERR_MIXED.into());
                    }
                    if end.key() < start.key() {
                        return Err(ERR_ORDER.into());
                    }
                }
                Payload::Event { title: g("title"), start, end, place: g("place") }
            }
            _ => unreachable!("every KINDS entry has a Payload variant"),
        }))
    }

    /// The text the QR code holds. Empty when a required field (SSID, address, phone…) is empty.
    pub fn encode(&self) -> String {
        match self {
            Payload::Text(t) => t.clone(),
            Payload::Wifi { ssid, password, security, hidden } => build_wifi(ssid, password, security.as_str(), *hidden),
            Payload::Contact { name, org, phone, email, url } => build_vcard(name, phone, email, org, url),
            Payload::Email { to, subject, body } => build_email(to, subject, body),
            Payload::Sms { phone, message } => build_sms(phone, message),
            Payload::Location { lat, lon, name } => {
                if name.is_empty() {
                    format!("geo:{lat},{lon}")
                } else {
                    // The ?q= form makes map apps show the name as the pin's label.
                    format!("geo:{lat},{lon}?q={lat},{lon}({})", quote(name))
                }
            }
            Payload::Event { title, start, end, place } => {
                let mut out = String::from("BEGIN:VEVENT\n");
                if !title.is_empty() {
                    let _ = writeln!(out, "SUMMARY:{}", esc_text(title));
                }
                let _ = writeln!(out, "DTSTART{}", start.ical());
                if let Some(end) = end {
                    let _ = writeln!(out, "DTEND{}", end.ical());
                }
                if !place.is_empty() {
                    let _ = writeln!(out, "LOCATION:{}", esc_text(place));
                }
                out.push_str("END:VEVENT");
                out
            }
        }
    }
}
