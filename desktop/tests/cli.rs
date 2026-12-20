//! The command-line tool, run as a real process. Output codes are decoded with rqrr to prove they scan.

use qrmaker::batch::{parse_csv, safe_file_name};
use qrmaker::payload::KINDS;
use std::path::{Path, PathBuf};
use std::process::Command;

const CLI: &str = env!("CARGO_BIN_EXE_qr-cli");
const OPTIONS: [&str; 10] = ["out", "out-dir", "format", "kind", "ec", "size", "fg", "bg", "logo", "force"];

/// A fresh empty folder under the target dir, removed when dropped.
struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("qr-cli-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(CLI).args(args).current_dir(dir).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into(), String::from_utf8_lossy(&out.stderr).into())
}

fn decode_png(path: &Path) -> String {
    let img = image::open(path).unwrap().to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(img.width() as usize, img.height() as usize, |x, y| {
        img.get_pixel(x as u32, y as u32).0[0]
    });
    let grids = prepared.detect_grids();
    assert_eq!(grids.len(), 1, "{}: expected one code", path.display());
    grids[0].decode().unwrap().1
}

#[test]
fn options_never_shadow_a_field() {
    for k in KINDS {
        for f in k.fields {
            assert!(!OPTIONS.contains(&f.key), "{}.{} would be read as a CLI option", k.id, f.key);
        }
    }
}

#[test]
fn single_code_png_scans() {
    let t = TempDir::new("single");
    let (code, out, err) = run(&t.0, &["wifi", "--ssid", "Home;Net", "--pw", "secret", "--out", "wifi.png", "--size", "512"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("wifi.png"));
    assert_eq!(decode_png(&t.0.join("wifi.png")), "WIFI:T:WPA;S:Home\\;Net;P:secret;;");
}

#[test]
fn svg_and_print() {
    let t = TempDir::new("svg");
    let (code, _, err) = run(&t.0, &["text", "--v", "hello", "--out", "a.svg"]);
    assert_eq!(code, 0, "{err}");
    assert!(std::fs::read_to_string(t.0.join("a.svg")).unwrap().starts_with("<svg"));
    let (code, out, _) = run(&t.0, &["location", "--lat", "52.37", "--lon", "4.89", "--out", "-"]);
    assert_eq!(code, 0);
    assert_eq!(out.trim_end(), "geo:52.37,4.89");
}

#[test]
fn refuses_to_overwrite_without_force() {
    let t = TempDir::new("force");
    assert_eq!(run(&t.0, &["text", "--v", "one", "--out", "x.png"]).0, 0);
    let (code, _, err) = run(&t.0, &["text", "--v", "two", "--out", "x.png"]);
    assert_eq!(code, 2);
    assert!(err.contains("already exists"), "{err}");
    assert_eq!(decode_png(&t.0.join("x.png")), "one");
    assert_eq!(run(&t.0, &["text", "--v", "two", "--out", "x.png", "--force"]).0, 0);
    assert_eq!(decode_png(&t.0.join("x.png")), "two");
}

#[test]
fn bad_input_is_reported_with_exit_code_2() {
    let t = TempDir::new("bad");
    for (args, want) in [
        (vec!["fax"], "Unknown type: fax"),
        (vec!["wifi", "--ssdi", "Home"], "Unknown field for wifi: ssdi"),
        (vec!["wifi"], "not enough to make a wifi code"),
        (vec!["event", "--start", "2026-02-30"], "Start: use YYYY-MM-DD"),
        (vec!["text", "--v", "x", "--size", "10"], "--size must be from 64 to 4096"),
        (vec!["text", "--v", "x", "--ec", "Z"], "--ec must be L, M, Q or H"),
        (vec!["text", "--v", "x", "--fg", "red"], "--fg must look like"),
        (vec!["text", "--v", "x", "--out", "a.jpg"], "use a .png or .svg"),
        (vec!["text", "--v"], "--v needs a value"),
        (vec!["batch"], "batch needs a CSV file"),
    ] {
        let (code, _, err) = run(&t.0, &args);
        assert_eq!(code, 2, "{args:?}");
        assert!(err.contains(want), "{args:?}: {err}");
    }
    assert!(std::fs::read_dir(&t.0).unwrap().next().is_none(), "no files written on errors");
}

#[test]
fn kinds_lists_the_schema() {
    let (code, out, _) = run(Path::new("."), &["kinds"]);
    assert_eq!(code, 0);
    for k in KINDS {
        assert!(out.contains(k.id), "{}", k.id);
        for f in k.fields {
            assert!(out.contains(&format!("--{}", f.key)), "{}.{}", k.id, f.key);
        }
    }
}

#[test]
fn batch_writes_every_row() {
    let t = TempDir::new("batch");
    std::fs::write(
        t.0.join("codes.csv"),
        "\u{feff}kind,file,v,ssid,pw,lat,lon\r\n\
         text,hello,\"Hello, \"\"world\"\"\",,,,\r\n\
         wifi,../escape,,Lab,pass,,\r\n\
         location,,,,,-33.8568,151.2153\r\n\
         \r\n",
    )
    .unwrap();
    let (code, out, err) = run(&t.0, &["batch", "codes.csv", "--out-dir", "out", "--size", "400"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("wrote 3 codes"), "{out}");
    let dir = t.0.join("out");
    assert_eq!(decode_png(&dir.join("hello.png")), "Hello, \"world\"");
    assert_eq!(decode_png(&dir.join("_escape.png")), "WIFI:T:WPA;S:Lab;P:pass;;"); // "../escape" stayed in the folder
    assert_eq!(decode_png(&dir.join("row-4.png")), "geo:-33.8568,151.2153");
    assert!(!t.0.join("escape.png").exists());
}

#[test]
fn batch_checks_every_row_before_writing() {
    let t = TempDir::new("batch-bad");
    std::fs::write(t.0.join("c.csv"), "v,start\nok,\n,2026-13-01\n").unwrap();
    let (code, _, err) = run(&t.0, &["batch", "c.csv", "--kind", "text", "--out-dir", "out"]);
    assert_eq!(code, 2);
    // Row 2 is fine (its 'start' cell is empty); row 3 fills in a column text codes don't have.
    assert!(err.contains("row 3") && err.contains("Unknown field for text: start"), "{err}");
    let written = std::fs::read_dir(t.0.join("out")).map(|d| d.count()).unwrap_or(0);
    assert_eq!(written, 0, "nothing written when a row is bad");

    std::fs::write(t.0.join("d.csv"), "kind,file,v\ntext,same,a\ntext,SAME,b\n").unwrap();
    let (code, _, err) = run(&t.0, &["batch", "d.csv", "--out-dir", "out"]);
    assert_eq!(code, 2);
    assert!(err.contains("used twice"), "{err}");
}

#[test]
fn csv_parsing() {
    assert_eq!(parse_csv("a,b\n1,2").unwrap(), vec![vec!["a", "b"], vec!["1", "2"]]);
    assert_eq!(parse_csv("a\n\"line\nbreak\"\n").unwrap(), vec![vec!["a"], vec!["line\nbreak"]]);
    assert_eq!(parse_csv("a,\n,\n").unwrap(), vec![vec!["a", ""], vec!["", ""]]);
    assert_eq!(parse_csv("\r\n\r\nx\r\n").unwrap(), vec![vec!["x"]]);
    assert!(parse_csv("a,\"open").is_err());
    assert!(parse_csv("a,b\"c").is_err());
}

#[test]
fn file_names_are_made_safe() {
    assert_eq!(safe_file_name(" menu card ").as_deref(), Some("menu card"));
    assert_eq!(safe_file_name("../../etc/passwd").as_deref(), Some("_.._etc_passwd"));
    assert_eq!(safe_file_name("C:\\Windows\\x").as_deref(), Some("C__Windows_x"));
    assert_eq!(safe_file_name("con.png").as_deref(), Some("_con.png"));
    assert_eq!(safe_file_name("COM1").as_deref(), Some("_COM1"));
    assert_eq!(safe_file_name("...").as_deref(), None);
    assert_eq!(safe_file_name("").as_deref(), None);
    assert_eq!(safe_file_name(&"é".repeat(200)).unwrap().chars().count(), 120);
}
