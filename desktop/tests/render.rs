//! PNG and SVG output: exact size, quiet zone, colours, every module in the right place, and the logo
//! (centred, 22% of the width, on a background plate, clear of the quiet zone).

use base64::Engine;
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use qrmaker::core::{self, Matrix, Style, LOGO_RATIO, QUIET_ZONE};

const FG: &str = "#112233";
const BG: &str = "#ffeedd";
const FG_RGB: [u8; 3] = [0x11, 0x22, 0x33];
const BG_RGB: [u8; 3] = [0xff, 0xee, 0xdd];

fn style<'a>(ec: &'a str, size: u32, logo: Option<&'a RgbaImage>) -> Style<'a> {
    Style { fg: FG, bg: BG, ec, size, logo }
}

/// True if the module at (row, col) of the full grid (quiet zone included) is dark.
fn dark_with_quiet_zone(m: &Matrix, r: usize, c: usize) -> bool {
    let q = QUIET_ZONE;
    (q..q + m.size).contains(&r) && (q..q + m.size).contains(&c) && m.get(r - q, c - q)
}

/// The output pixel at the centre of module `i` of an `n`-module grid drawn `size` pixels wide.
fn centre(i: usize, n: usize, size: u32) -> u32 {
    ((i as f64 + 0.5) * size as f64 / n as f64) as u32
}

/// Width in pixels of the quiet-zone border that is guaranteed to be background, at any size.
fn quiet_px(n: usize, size: u32) -> u32 {
    (QUIET_ZONE as u32 * size / n as u32).saturating_sub(1)
}

// ---------- PNG ----------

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
fn png_is_exactly_the_requested_size_for_any_size() {
    for size in [1, 2, 10, 28, 29, 30, 99, 100, 101, 255, 256, 257, 333, 777, 1000, 1023, 1025] {
        let img = core::make_png("size check", &style("M", size, None)).unwrap();
        assert_eq!(img.dimensions(), (size, size), "size {size}");
    }
    // A size of 0 is treated as 1 rather than failing.
    assert_eq!(core::make_png("x", &style("M", 0, None)).unwrap().dimensions(), (1, 1));
}

#[test]
fn png_modules_match_the_matrix() {
    for (payload, ec) in [("hello", "M"), ("https://example.com/a/longer/path?q=1", "L"), (&*"x".repeat(300), "H")] {
        let m = core::make_matrix(payload, ec).unwrap();
        let n = m.size + 2 * QUIET_ZONE;
        for size in [n as u32 + 1, 256, 333, 512, 1000, 2048] {
            if (size as usize) < n {
                continue;
            }
            let img = core::make_png(payload, &style(ec, size, None)).unwrap();
            for r in 0..n {
                for c in 0..n {
                    let want = if dark_with_quiet_zone(&m, r, c) { FG_RGB } else { BG_RGB };
                    let px = img.get_pixel(centre(c, n, size), centre(r, n, size)).0;
                    assert_eq!(px, want, "{payload:.20} {ec} size {size}: module ({r},{c})");
                }
            }
        }
    }
}

#[test]
fn png_is_a_pixel_exact_upscale_when_size_is_a_multiple_of_the_grid() {
    let m = core::make_matrix("hello", "M").unwrap();
    let n = m.size + 2 * QUIET_ZONE; // 29
    for k in [1usize, 3, 10, 35] {
        let size = (n * k) as u32;
        let img = core::make_png("hello", &style("M", size, None)).unwrap();
        for (x, y, p) in img.enumerate_pixels() {
            let dark = dark_with_quiet_zone(&m, y as usize / k, x as usize / k);
            assert_eq!(p.0, if dark { FG_RGB } else { BG_RGB }, "k {k} at ({x},{y})");
        }
    }
}

#[test]
fn png_uses_only_the_two_colours_without_a_logo() {
    for size in [100, 333, 1024] {
        let img = core::make_png("two colours only", &style("Q", size, None)).unwrap();
        assert!(img.pixels().all(|p| p.0 == FG_RGB || p.0 == BG_RGB), "size {size}");
        assert!(img.pixels().any(|p| p.0 == FG_RGB));
    }
}

#[test]
fn png_quiet_zone_is_background_on_all_four_sides() {
    for payload in ["a", "https://example.com", &"y".repeat(1000)] {
        let n = core::make_matrix(payload, "M").unwrap().size + 2 * QUIET_ZONE;
        for size in [256u32, 300, 1024, 2048] {
            let img = core::make_png(payload, &style("M", size, None)).unwrap();
            let q = quiet_px(n, size);
            assert!(q >= 1 || size < 2 * n as u32);
            for a in 0..size {
                for b in 0..q {
                    for (x, y) in [(a, b), (b, a), (a, size - 1 - b), (size - 1 - b, a)] {
                        assert_eq!(img.get_pixel(x, y).0, BG_RGB, "size {size}: ({x},{y}) is in the quiet zone");
                    }
                }
            }
            // Just inside the quiet zone sits the dark outer ring of the top-left finder.
            let edge = centre(QUIET_ZONE, n, size);
            assert_eq!(img.get_pixel(edge, edge).0, FG_RGB);
        }
    }
}

#[test]
fn png_respects_any_colour_pair() {
    for (fg, bg) in [("#000000", "#ffffff"), ("#ffffff", "#000000"), ("#FF0000", "#00ff00"), ("#010203", "#fefdfc")] {
        let s = Style { fg, bg, ec: "M", size: 290, logo: None };
        let img = core::make_png("hello", &s).unwrap();
        let (f, b) = (core::rgb(fg), core::rgb(bg));
        assert_eq!(img.get_pixel(0, 0).0, b);
        assert_eq!(img.get_pixel(centre(4, 29, 290), centre(4, 29, 290)).0, f, "finder corner is foreground");
        assert!(img.pixels().all(|p| p.0 == f || p.0 == b));
    }
}

#[test]
fn png_bytes_are_a_png_that_decodes_to_the_same_image() {
    let img = core::make_png("round trip", &style("M", 300, None)).unwrap();
    let bytes = core::png_bytes(&img);
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let back = image::load_from_memory(&bytes).unwrap().into_rgb8();
    assert_eq!(back, img);
    // An empty and a 1x1 image encode too.
    assert!(image::load_from_memory(&core::png_bytes(&RgbImage::new(1, 1))).is_ok());
}

// ---------- logo in the PNG ----------

fn solid(w: u32, h: u32, px: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba(px))
}

fn is_red(p: &Rgb<u8>) -> bool {
    p.0[0] > 200 && p.0[1] < 60 && p.0[2] < 60
}

/// Bounding box (x0, y0, x1, y1), inclusive, of pixels matching `f`.
fn bbox(img: &RgbImage, f: impl Fn(&Rgb<u8>) -> bool) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for (x, y, p) in img.enumerate_pixels() {
        if f(p) {
            b = Some(match b {
                None => (x, y, x, y),
                Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
            });
        }
    }
    b
}

/// Expected logo box (width, height) and plate padding for a logo of `w` x `h` at `size` pixels.
fn expected_logo(w: u32, h: u32, size: u32) -> (u32, u32, u32) {
    let target = (size as f64 * LOGO_RATIO) as u32;
    let scale = target as f64 / w.max(h) as f64;
    let lw = ((w as f64 * scale).round() as u32).max(1);
    let lh = ((h as f64 * scale).round() as u32).max(1);
    (lw, lh, 2.max(target / 10))
}

#[test]
fn logo_is_centred_at_22_percent_on_a_background_plate() {
    let red = solid(64, 64, [255, 0, 0, 255]);
    for size in [256u32, 300, 512, 1000, 1024, 2048] {
        let img = core::make_png("https://example.com", &style("H", size, Some(&red))).unwrap();
        let (lw, lh, pad) = expected_logo(64, 64, size);
        let (x0, y0, x1, y1) = bbox(&img, is_red).expect("logo drawn");
        assert_eq!((x1 - x0 + 1, y1 - y0 + 1), (lw, lh), "size {size}: logo box");
        assert_eq!(lw, (size as f64 * LOGO_RATIO) as u32);
        // Centred: the margins left/right and top/bottom differ by at most one pixel.
        assert!((x0 as i64 - (size - 1 - x1) as i64).abs() <= 1, "size {size}: x {x0}..{x1}");
        assert!((y0 as i64 - (size - 1 - y1) as i64).abs() <= 1, "size {size}: y {y0}..{y1}");
        // The plate around the logo is pure background, `pad` pixels wide on each side.
        for i in 0..pad {
            for t in x0 - pad..=x1 + pad {
                assert_eq!(img.get_pixel(t, y0 - 1 - i).0, BG_RGB);
                assert_eq!(img.get_pixel(t, y1 + 1 + i).0, BG_RGB);
            }
            for t in y0 - pad..=y1 + pad {
                assert_eq!(img.get_pixel(x0 - 1 - i, t).0, BG_RGB);
                assert_eq!(img.get_pixel(x1 + 1 + i, t).0, BG_RGB);
            }
        }
        // The plate stays well clear of the quiet zone.
        let n = core::make_matrix("https://example.com", "H").unwrap().size + 2 * QUIET_ZONE;
        let q = quiet_px(n, size) + 1;
        assert!(x0 - pad > q && x1 + pad < size - q, "size {size}: plate inside the code area");
    }
}

#[test]
fn logo_changes_only_the_plate() {
    let red = solid(40, 40, [255, 0, 0, 255]);
    let size = 512;
    let plain = core::make_png("https://example.com", &style("H", size, None)).unwrap();
    let with = core::make_png("https://example.com", &style("H", size, Some(&red))).unwrap();
    let (x0, y0, x1, y1) = bbox(&with, is_red).unwrap();
    let pad = expected_logo(40, 40, size).2;
    for (x, y, p) in with.enumerate_pixels() {
        let in_plate = (x0 - pad..=x1 + pad).contains(&x) && (y0 - pad..=y1 + pad).contains(&y);
        if !in_plate {
            assert_eq!(p, plain.get_pixel(x, y), "({x},{y}) outside the plate changed");
        }
    }
}

#[test]
fn logo_keeps_its_aspect_ratio() {
    for (w, h) in [(200u32, 50u32), (50, 200), (3, 1), (1, 3), (1000, 999)] {
        let logo = solid(w, h, [255, 0, 0, 255]);
        let size = 1024;
        let img = core::make_png("aspect", &style("H", size, Some(&logo))).unwrap();
        let (x0, y0, x1, y1) = bbox(&img, is_red).unwrap();
        let (lw, lh, _) = expected_logo(w, h, size);
        assert_eq!((x1 - x0 + 1, y1 - y0 + 1), (lw, lh), "{w}x{h}");
    }
}

#[test]
fn logo_is_trimmed_before_scaling() {
    // A 20x10 red mark in a big transparent canvas fills the logo box as if it were the whole file.
    let mut logo = RgbaImage::new(300, 300);
    for y in 5..15 {
        for x in 250..270 {
            logo.put_pixel(x, y, Rgba([255, 0, 0, 255]));
        }
    }
    let size = 1024;
    let img = core::make_png("trimmed", &style("H", size, Some(&logo))).unwrap();
    let (x0, y0, x1, y1) = bbox(&img, is_red).unwrap();
    let (lw, lh, _) = expected_logo(20, 10, size);
    assert_eq!((x1 - x0 + 1, y1 - y0 + 1), (lw, lh));
    assert!((x0 as i64 - (size - 1 - x1) as i64).abs() <= 1, "trimmed mark is centred");
}

#[test]
fn transparent_logo_pixels_show_the_background() {
    // A red frame with a transparent centre: the middle of the logo shows the background colour.
    let mut logo = solid(64, 64, [255, 0, 0, 255]);
    for y in 16..48 {
        for x in 16..48 {
            logo.put_pixel(x, y, Rgba([0, 0, 0, 0]));
        }
    }
    let img = core::make_png("hole", &style("H", 1024, Some(&logo))).unwrap();
    assert_eq!(img.get_pixel(512, 512).0, BG_RGB);
    // A fully transparent logo leaves an empty plate in the middle.
    let clear = RgbaImage::new(50, 50);
    let img = core::make_png("hole", &style("H", 1024, Some(&clear))).unwrap();
    let (lw, _, pad) = expected_logo(50, 50, 1024);
    let half = (lw / 2 + pad - 1) as i64;
    for d in -half..=half {
        assert_eq!(img.get_pixel((512 + d) as u32, 512).0, BG_RGB);
        assert_eq!(img.get_pixel(512, (512 + d) as u32).0, BG_RGB);
    }
}

#[test]
fn half_transparent_logo_blends_with_the_background() {
    let logo = solid(32, 32, [0, 0, 0, 128]);
    let s = Style { fg: "#000000", bg: "#ffffff", ec: "H", size: 512, logo: Some(&logo) };
    let img = core::make_png("blend", &s).unwrap();
    let p = img.get_pixel(256, 256).0;
    for ch in p {
        assert!((125..=130).contains(&ch), "50% black over white is mid grey, got {p:?}");
    }
}

#[test]
fn logo_at_tiny_sizes_does_not_panic() {
    let red = solid(64, 64, [255, 0, 0, 255]);
    for size in [0u32, 1, 2, 5, 9, 20, 40] {
        let img = core::make_png("tiny", &style("H", size, Some(&red))).unwrap();
        assert_eq!(img.width(), size.max(1));
    }
    // A 1x1 logo and a huge logo both scale to the same box.
    for logo in [solid(1, 1, [255, 0, 0, 255]), solid(3000, 3000, [255, 0, 0, 255])] {
        let img = core::make_png("scale", &style("H", 512, Some(&logo))).unwrap();
        let (x0, _, x1, _) = bbox(&img, is_red).unwrap();
        assert_eq!(x1 - x0 + 1, expected_logo(1, 1, 512).0);
    }
}

// ---------- SVG ----------

#[test]
fn svg_shape() {
    let style = Style { fg: "#111111", bg: "#ffffff", ec: "M", size: 1024, logo: None };
    let svg = core::make_svg("hello", &style).unwrap();
    assert!(svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" width="1024" height="1024""#));
    assert!(svg.ends_with("</svg>"));
}

/// The value of attribute `name` in the first `<tag` element of `svg`.
fn attr<'a>(svg: &'a str, tag: &str, name: &str) -> Option<&'a str> {
    let start = svg.find(&format!("<{tag} "))?;
    let el = &svg[start..start + svg[start..].find('>')?];
    let key = format!(" {name}=\"");
    let i = el.find(&key)? + key.len();
    Some(&el[i..i + el[i..].find('"')?])
}

fn num(svg: &str, tag: &str, name: &str) -> f64 {
    attr(svg, tag, name).unwrap().parse().unwrap()
}

/// Turn the path's `M{x} {y}h{len}v1h-{len}z` runs back into a grid of dark modules.
fn grid_from_path(d: &str, n: usize) -> Vec<bool> {
    let mut grid = vec![false; n * n];
    for run in d.split('z').filter(|s| !s.is_empty()) {
        let rest = run.strip_prefix('M').unwrap();
        let (xy, tail) = rest.split_once('h').unwrap();
        let (x, y) = xy.split_once(' ').unwrap();
        let (len, back) = tail.split_once("v1h-").unwrap();
        assert_eq!(len, back, "each run closes on itself: {run}");
        let (x, y, len): (usize, usize, usize) = (x.parse().unwrap(), y.parse().unwrap(), len.parse().unwrap());
        assert!(len >= 1 && x + len <= n && y < n, "run inside the grid: {run}");
        for c in x..x + len {
            assert!(!grid[y * n + c], "runs don't overlap: {run}");
            grid[y * n + c] = true;
        }
    }
    grid
}

#[test]
fn svg_path_draws_exactly_the_matrix() {
    for (payload, ec) in [("", "L"), ("hello", "M"), ("https://example.com", "Q"), (&*"z".repeat(700), "H")] {
        let m = core::make_matrix(payload, ec).unwrap();
        let n = m.size + 2 * QUIET_ZONE;
        let svg = core::make_svg(payload, &style(ec, 512, None)).unwrap();
        let grid = grid_from_path(attr(&svg, "path", "d").unwrap(), n);
        for r in 0..n {
            for c in 0..n {
                assert_eq!(grid[r * n + c], dark_with_quiet_zone(&m, r, c), "{ec} module ({r},{c})");
            }
        }
        // One run per horizontal stretch: no two runs touch end to start on the same row.
        let runs = attr(&svg, "path", "d").unwrap().matches('M').count();
        let stretches: usize = (0..n)
            .map(|r| (0..n).filter(|&c| grid[r * n + c] && (c == 0 || !grid[r * n + c - 1])).count())
            .sum();
        assert_eq!(runs, stretches);
    }
}

#[test]
fn svg_attributes_and_colours() {
    let s = Style { fg: "#ABCDEF", bg: "#012345", ec: "M", size: 777, logo: None };
    let svg = core::make_svg("attributes", &s).unwrap();
    let n = core::make_matrix("attributes", "M").unwrap().size + 2 * QUIET_ZONE;
    assert_eq!(attr(&svg, "svg", "viewBox").unwrap(), format!("0 0 {n} {n}"));
    assert_eq!(attr(&svg, "svg", "width"), Some("777"));
    assert_eq!(attr(&svg, "svg", "height"), Some("777"));
    assert_eq!(attr(&svg, "svg", "shape-rendering"), Some("crispEdges"));
    assert_eq!(attr(&svg, "rect", "fill"), Some("#012345"), "background rect comes first");
    assert_eq!(attr(&svg, "rect", "width").unwrap(), n.to_string());
    assert_eq!(attr(&svg, "path", "fill"), Some("#ABCDEF"));
    assert_eq!(svg.matches("<rect").count(), 1);
    assert!(!svg.contains("<image"));
    assert!(svg.find("<rect").unwrap() < svg.find("<path").unwrap(), "background drawn below the modules");
}

#[test]
fn svg_too_long_is_an_error() {
    assert!(core::make_svg(&"x".repeat(1274), &style("H", 512, None)).is_err());
    assert!(core::make_svg(&"x".repeat(1273), &style("H", 512, None)).is_ok());
}

fn embedded_logo(svg: &str) -> RgbaImage {
    let href = attr(svg, "image", "href").unwrap();
    let b64 = href.strip_prefix("data:image/png;base64,").expect("embedded PNG");
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).unwrap().into_rgba8()
}

#[test]
fn svg_logo_is_centred_at_22_percent_with_a_plate() {
    for (w, h) in [(64u32, 64u32), (200, 50), (50, 200)] {
        let logo = solid(w, h, [255, 0, 0, 255]);
        let svg = core::make_svg("https://example.com", &style("H", 512, Some(&logo))).unwrap();
        let n = (core::make_matrix("https://example.com", "H").unwrap().size + 2 * QUIET_ZONE) as f64;
        let target = n * LOGO_RATIO;
        let (x, y, iw, ih) = (num(&svg, "image", "x"), num(&svg, "image", "y"), num(&svg, "image", "width"), num(&svg, "image", "height"));
        let close = |a: f64, b: f64| (a - b).abs() < 0.002;
        assert!(close(iw.max(ih), target), "{w}x{h}: longest side is 22% of the code");
        assert!(close(iw / ih, w as f64 / h as f64) || (iw / ih - w as f64 / h as f64).abs() < 0.01, "{w}x{h}: aspect kept");
        assert!(close(x + iw / 2.0, n / 2.0) && close(y + ih / 2.0, n / 2.0), "{w}x{h}: centred");
        // The plate is the second rect: background colour, pad = target / 10 on every side.
        let plate = &svg[svg.find("<path").unwrap()..];
        let pad = target / 10.0;
        assert_eq!(attr(plate, "rect", "fill"), Some(BG));
        assert!(close(num(plate, "rect", "x"), x - pad) && close(num(plate, "rect", "y"), y - pad));
        assert!(close(num(plate, "rect", "width"), iw + 2.0 * pad) && close(num(plate, "rect", "height"), ih + 2.0 * pad));
        assert!(num(plate, "rect", "x") > QUIET_ZONE as f64, "plate clear of the quiet zone");
        assert!(svg.find("<image").unwrap() > svg.find("<path").unwrap(), "logo drawn over the modules");
        assert_eq!(embedded_logo(&svg).dimensions(), (w, h));
    }
}

/// Same numbers as "SVG logo markup matches the desktop app" in website/tests/render.test.js.
#[test]
fn svg_logo_markup_is_exact_for_a_known_case() {
    // Version 1 (29 modules with the quiet zone), square logo: 22% = 6.38 modules, pad 0.638.
    let logo = solid(64, 64, [255, 0, 0, 255]);
    let s = Style { fg: "#000000", bg: "#ffffff", ec: "M", size: 1024, logo: Some(&logo) };
    let svg = core::make_svg("hello", &s).unwrap();
    let tail = &svg[svg.find("\"/><rect x=").expect("plate after the path") + 3..];
    assert!(
        tail.starts_with(concat!(
            r##"<rect x="10.672" y="10.672" width="7.656" height="7.656" fill="#ffffff"/>"##,
            r##"<image x="11.310" y="11.310" width="6.380" height="6.380" href="data:image/png;base64,"##
        )),
        "{}",
        &tail[..tail.len().min(200)]
    );
    assert!(tail.ends_with("\"/></svg>"));
}

#[test]
fn svg_logo_is_trimmed_and_capped_at_512_pixels() {
    let mut logo = RgbaImage::new(100, 100);
    for y in 40..50 {
        for x in 10..40 {
            logo.put_pixel(x, y, Rgba([0, 128, 255, 255]));
        }
    }
    let svg = core::make_svg("trim", &style("H", 512, Some(&logo))).unwrap();
    let emb = embedded_logo(&svg);
    assert_eq!(emb.dimensions(), (30, 10));
    assert_eq!(emb.get_pixel(0, 0).0, [0, 128, 255, 255]);
    for (w, h, want) in [(1200u32, 600u32, (512, 256)), (600, 1200, (256, 512)), (512, 512, (512, 512)), (513, 100, (512, 100))] {
        let svg = core::make_svg("cap", &style("H", 512, Some(&solid(w, h, [9, 9, 9, 255])))).unwrap();
        assert_eq!(embedded_logo(&svg).dimensions(), want, "{w}x{h}");
    }
}

#[test]
fn svg_and_png_agree_on_the_logo_box() {
    // Both put the logo at 22% of the full image (quiet zone included), so a PNG rendered at the
    // SVG's width shows the logo where the SVG does, within a pixel or so.
    let logo = solid(64, 64, [255, 0, 0, 255]);
    let size = 1024;
    let svg = core::make_svg("agree", &style("H", size, Some(&logo))).unwrap();
    let png = core::make_png("agree", &style("H", size, Some(&logo))).unwrap();
    let n: f64 = attr(&svg, "svg", "viewBox").unwrap().rsplit(' ').next().unwrap().parse().unwrap();
    let k = size as f64 / n;
    let (x0, y0, x1, _) = bbox(&png, is_red).unwrap();
    assert!((num(&svg, "image", "x") * k - x0 as f64).abs() <= 2.0);
    assert!((num(&svg, "image", "y") * k - y0 as f64).abs() <= 2.0);
    assert!((num(&svg, "image", "width") * k - (x1 - x0 + 1) as f64).abs() <= 2.0);
}
