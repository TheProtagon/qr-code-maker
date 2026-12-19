//! Writes sample PNGs and SVGs for a decode check: `cargo run --example render_samples -- <out dir> [logo]`.
//! Each file is named <case>-<ec>-<logo|plain>.<ext>; <case>.txt holds the payload it must decode to.

use qrmaker::core::{self, Style};
use std::collections::HashMap;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().expect("output folder"));
    let logo = args.next().map(|p| core::load_logo(std::path::Path::new(&p)).expect("logo"));
    std::fs::create_dir_all(&out).unwrap();
    let f = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>();
    let cases = [
        ("text", f(&[("v", "https://example.com/some/path?x=1")])),
        ("wifi", f(&[("ssid", "Home;Net"), ("pw", "p@ss:word"), ("sec", "WPA")])),
        ("contact", f(&[("name", "Alex Kim"), ("org", "Acme"), ("phone", "+1 555 0100"), ("email", "alex@example.com"), ("url", "https://example.com")])),
        ("email", f(&[("to", "hello@example.com"), ("subject", "Hi there"), ("body", "Line 1\nLine 2")])),
        ("sms", f(&[("phone", "+15550100"), ("msg", "On my way")])),
        ("unicode", f(&[("v", "héllo, 世界 ✓")])),
    ];
    for (name, fields) in &cases {
        let kind = if *name == "unicode" { "text" } else { name };
        let payload = core::build_payload(kind, fields).unwrap();
        std::fs::write(out.join(format!("{name}.txt")), &payload).unwrap();
        for ec in core::EC_LEVELS {
            for with_logo in [false, true] {
                if with_logo && (logo.is_none() || ec != "H") {
                    continue; // the app always uses H with a logo
                }
                let style = Style { fg: "#111111", bg: "#ffffff", ec, size: 512, logo: if with_logo { logo.as_ref() } else { None } };
                let tag = if with_logo { "logo" } else { "plain" };
                let png = core::make_png(&payload, &style).unwrap();
                std::fs::write(out.join(format!("{name}-{ec}-{tag}.png")), core::png_bytes(&png)).unwrap();
                std::fs::write(out.join(format!("{name}-{ec}-{tag}.svg")), core::make_svg(&payload, &style).unwrap()).unwrap();
            }
        }
    }
    println!("wrote samples to {}", out.display());
}
