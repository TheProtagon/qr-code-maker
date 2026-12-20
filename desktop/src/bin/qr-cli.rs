//! qr-cli: make QR codes from the command line, one at a time or from a CSV file.
//! The payload types and their fields come from the same schema as the app (src/payload.rs).
//! Run `qr-cli help` for usage.

use qrmaker::batch::{parse_csv, safe_file_name};
use qrmaker::core::{self, Style};
use qrmaker::payload::{self, KINDS};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
qr-cli: make QR codes from the command line.

  qr-cli <type> [--<field> <value>]... [options]
      One code. Example:  qr-cli wifi --ssid Home --pw secret --out wifi.png
  qr-cli batch <file.csv> [--out-dir <folder>] [--kind <type>] [options]
      One code per CSV row. The first row names the columns: a column per field, plus
      optional 'kind' (the type, if rows differ) and 'file' (the output name; else row-<n>).
  qr-cli kinds
      List the types and their fields.

Options:
  --out <file>        output file, .png or .svg (default qr.png); '-' prints the QR text instead
  --format png|svg    file type for batch output (default png)
  --ec L|M|Q|H        error correction (default M; H when a logo is used)
  --size <px>         PNG size, 64 to 4096 (default 1024)
  --fg <#rrggbb>      code colour (default #111111)
  --bg <#rrggbb>      background colour (default #ffffff)
  --logo <image>      put a logo in the middle
  --force             overwrite existing files
";

/// A usage or input problem: message to stderr, exit code 2.
struct Fail(String);

impl<T: Into<String>> From<T> for Fail {
    fn from(s: T) -> Self {
        Fail(s.into())
    }
}

struct Options {
    out: Option<String>,
    out_dir: PathBuf,
    format: String,
    kind: Option<String>,
    ec: String,
    size: u32,
    fg: String,
    bg: String,
    logo: Option<image::RgbaImage>,
    force: bool,
    fields: HashMap<String, String>,
    positional: Vec<String>,
}

fn parse_args(args: &[String]) -> Result<Options, Fail> {
    let mut o = Options {
        out: None,
        out_dir: PathBuf::from("."),
        format: "png".into(),
        kind: None,
        ec: String::new(),
        size: 1024,
        fg: "#111111".into(),
        bg: "#ffffff".into(),
        logo: None,
        force: false,
        fields: HashMap::new(),
        positional: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let Some(name) = a.strip_prefix("--") else {
            o.positional.push(a.clone());
            continue;
        };
        if name == "force" {
            o.force = true;
            continue;
        }
        let value = it.next().ok_or_else(|| format!("--{name} needs a value"))?.clone();
        match name {
            "out" => o.out = Some(value),
            "out-dir" => o.out_dir = PathBuf::from(value),
            "format" => o.format = value.to_ascii_lowercase(),
            "kind" => o.kind = Some(value),
            "ec" => o.ec = value.to_ascii_uppercase(),
            "size" => o.size = value.parse().map_err(|_| format!("--size: '{value}' is not a number"))?,
            "fg" => o.fg = value,
            "bg" => o.bg = value,
            "logo" => o.logo = Some(core::load_logo(Path::new(&value)).map_err(|e| format!("--logo: {e}"))?),
            // Anything else is a payload field; the schema checks the name.
            field => {
                o.fields.insert(field.to_string(), value);
            }
        }
    }
    if !(64..=4096).contains(&o.size) {
        return Err("--size must be from 64 to 4096".into());
    }
    if !o.ec.is_empty() && !core::EC_LEVELS.contains(&o.ec.as_str()) {
        return Err("--ec must be L, M, Q or H".into());
    }
    if !matches!(o.format.as_str(), "png" | "svg") {
        return Err("--format must be png or svg".into());
    }
    for (name, c) in [("--fg", &o.fg), ("--bg", &o.bg)] {
        if core::valid_color(c, "") != c.as_str() {
            return Err(format!("{name} must look like #1a2b3c").into());
        }
    }
    if o.ec.is_empty() {
        o.ec = if o.logo.is_some() { "H" } else { "M" }.into();
    }
    Ok(o)
}

fn payload_for(kind: &str, fields: &HashMap<String, String>) -> Result<String, Fail> {
    let text = core::build_payload(kind, fields)?;
    if text.is_empty() {
        let spec = payload::kind(kind).expect("build_payload checked the type");
        let keys: Vec<&str> = spec.fields.iter().map(|f| f.key).collect();
        return Err(format!("not enough to make a {kind} code; fields: {}", keys.join(", ")).into());
    }
    Ok(text)
}

/// Write one code; the file type comes from the extension.
fn write_code(text: &str, path: &Path, o: &Options) -> Result<(), Fail> {
    if path.exists() && !o.force {
        return Err(format!("{} already exists (use --force to overwrite)", path.display()).into());
    }
    let style = Style { fg: &o.fg, bg: &o.bg, ec: &o.ec, size: o.size, logo: o.logo.as_ref() };
    let too_long = |_| Fail(format!("too much text for one code at level {}", o.ec));
    let bytes = match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("svg") => core::make_svg(text, &style).map_err(too_long)?.into_bytes(),
        Some("png") => core::png_bytes(&core::make_png(text, &style).map_err(too_long)?),
        _ => return Err(format!("{}: use a .png or .svg file name", path.display()).into()),
    };
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}

fn list_kinds() {
    for k in KINDS {
        println!("{}  ({})", k.id, k.label);
        for f in k.fields {
            let mut notes = Vec::new();
            if !f.choices.is_empty() {
                notes.push(format!("one of {}", f.choices.iter().map(|c| c.0).collect::<Vec<_>>().join(", ")));
            }
            if !f.placeholder.is_empty() {
                notes.push(format!("e.g. {}", f.placeholder));
            }
            let notes = if notes.is_empty() { String::new() } else { format!("  [{}]", notes.join("; ")) };
            println!("    --{:<8} {}{}", f.key, f.label, notes);
        }
    }
}

fn single(kind: &str, o: &Options) -> Result<(), Fail> {
    let text = payload_for(kind, &o.fields)?;
    match o.out.as_deref() {
        Some("-") => println!("{text}"),
        out => {
            let path = PathBuf::from(out.unwrap_or("qr.png"));
            write_code(&text, &path, o)?;
            println!("wrote {}", path.display());
        }
    }
    Ok(())
}

fn batch(csv_path: &str, o: &Options) -> Result<(), Fail> {
    if !o.fields.is_empty() {
        let mut keys: Vec<_> = o.fields.keys().collect();
        keys.sort();
        return Err(format!("unknown option --{} (batch reads fields from the CSV)", keys[0]).into());
    }
    let text = std::fs::read_to_string(csv_path).map_err(|e| format!("{csv_path}: {e}"))?;
    let rows = parse_csv(&text).map_err(|e| format!("{csv_path}: {e}"))?;
    let Some((header, rows)) = rows.split_first() else {
        return Err(format!("{csv_path} is empty").into());
    };
    let header: Vec<String> = header.iter().map(|h| h.trim().to_string()).collect();
    if !header.iter().any(|h| h == "kind") && o.kind.is_none() {
        return Err("add a 'kind' column or pass --kind".into());
    }
    std::fs::create_dir_all(&o.out_dir).map_err(|e| format!("{}: {e}", o.out_dir.display()))?;

    // Check every row before writing anything, so a mistake on row 90 doesn't leave 89 files behind.
    let mut jobs = Vec::new();
    let mut names = std::collections::HashSet::new();
    for (i, row) in rows.iter().enumerate() {
        let n = i + 2; // line number in the file, counting the header
        if row.len() != header.len() {
            return Err(format!("row {n}: {} cells, but the header has {}", row.len(), header.len()).into());
        }
        let mut fields = HashMap::new();
        let (mut kind, mut file) = (o.kind.clone(), None);
        for (h, v) in header.iter().zip(row) {
            match h.as_str() {
                "kind" if !v.trim().is_empty() => kind = Some(v.trim().to_string()),
                "kind" => {}
                "file" => file = safe_file_name(v),
                // Mixed-type files have columns only some rows use: skip empty cells, so only a
                // filled-in cell in a column the row's type doesn't have is an error.
                _ if v.is_empty() => {}
                _ => {
                    fields.insert(h.clone(), v.clone());
                }
            }
        }
        let kind = kind.ok_or_else(|| format!("row {n}: no kind"))?;
        let text = payload_for(&kind, &fields).map_err(|Fail(e)| format!("row {n}: {e}"))?;
        let mut name = file.unwrap_or_else(|| format!("row-{n}"));
        if !name.to_ascii_lowercase().ends_with(&format!(".{}", o.format)) {
            name = format!("{name}.{}", o.format);
        }
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(format!("row {n}: the file name {name} is used twice").into());
        }
        jobs.push((text, o.out_dir.join(name)));
    }
    for (text, path) in &jobs {
        write_code(text, path, o)?;
    }
    let s = if jobs.len() == 1 { "" } else { "s" };
    println!("wrote {} code{s} to {}", jobs.len(), o.out_dir.display());
    Ok(())
}

fn run(args: &[String]) -> Result<(), Fail> {
    let o = parse_args(args)?;
    let mut pos = o.positional.iter().map(String::as_str);
    match (pos.next(), pos.next(), pos.next()) {
        (None | Some("help"), None, None) => print!("{USAGE}"),
        (Some("kinds"), None, None) => list_kinds(),
        (Some("batch"), Some(csv), None) => batch(csv, &o)?,
        (Some("batch"), None, _) => return Err("batch needs a CSV file".into()),
        (Some(kind), None, None) => single(kind, &o)?,
        _ => return Err(format!("unexpected argument '{}'; see qr-cli help", o.positional.last().unwrap()).into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Fail(msg)) => {
            eprintln!("qr-cli: {msg}");
            ExitCode::from(2)
        }
    }
}
