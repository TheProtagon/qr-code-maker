//! Logo files: `load_logo` (formats, broken files, size limits, photo rotation) and `trim_logo`
//! (cutting transparent or solid-colour margins).

mod common;

use common::TempDir;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use qrmaker::core::{self, TRIM_TOLERANCE};

const OPEN_ERROR: &str = "Couldn't open that image. Try a PNG or JPG.";

// ---------- trim_logo ----------

#[test]
fn trim_cuts_transparent_and_solid_margins() {
    let mut img = RgbaImage::from_pixel(50, 40, Rgba([255, 255, 255, 255]));
    for y in 10..20 {
        for x in 5..30 {
            img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
        }
    }
    let t = core::trim_logo(&img);
    assert_eq!(t.dimensions(), (25, 10));
    let mut clear = RgbaImage::new(30, 30);
    clear.put_pixel(7, 9, Rgba([10, 200, 10, 255]));
    assert_eq!(core::trim_logo(&clear).dimensions(), (1, 1));
}

#[test]
fn trim_keeps_the_pixels_it_crops_to() {
    let mut img = RgbaImage::new(40, 30);
    for y in 7..19 {
        for x in 11..23 {
            img.put_pixel(x, y, Rgba([x as u8, y as u8, 99, 255]));
        }
    }
    let t = core::trim_logo(&img);
    assert_eq!(t.dimensions(), (12, 12));
    for (x, y, p) in t.enumerate_pixels() {
        assert_eq!(*p, *img.get_pixel(x + 11, y + 7));
    }
}

#[test]
fn trim_leaves_images_without_artwork_alone() {
    // Fully transparent, a single pixel, one flat colour and an empty image come back unchanged.
    for img in [
        RgbaImage::new(20, 10),
        RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 255])),
        RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 0])),
        RgbaImage::from_pixel(17, 5, Rgba([200, 30, 30, 255])),
        RgbaImage::new(0, 0),
        RgbaImage::new(0, 7),
    ] {
        assert_eq!(core::trim_logo(&img), img, "{:?}", img.dimensions());
    }
}

#[test]
fn trim_leaves_artwork_that_touches_every_edge_alone() {
    // Checkerboard: the corner is black, white squares sit on every edge, so nothing is margin.
    let img = RgbaImage::from_fn(8, 8, |x, y| if (x + y) % 2 == 0 { Rgba([0, 0, 0, 255]) } else { Rgba([255; 4]) });
    assert_eq!(core::trim_logo(&img), img);
}

#[test]
fn trim_tolerance_boundary() {
    // Background (200,200,200); a pixel 24 away on one channel is still margin, 25 away is artwork.
    let bg = Rgba([200, 200, 200, 255]);
    let tol = TRIM_TOLERANCE as u8;
    let mut img = RgbaImage::from_pixel(30, 30, bg);
    img.put_pixel(3, 4, Rgba([200 + tol, 200 - tol, 200, 255]));
    assert_eq!(core::trim_logo(&img), img, "within tolerance: all margin, nothing cut");
    img.put_pixel(20, 25, Rgba([200, 200, 200 + tol + 1, 255]));
    let t = core::trim_logo(&img);
    assert_eq!(t.dimensions(), (1, 1));
    assert_eq!(t.get_pixel(0, 0).0, [200, 200, 225, 255]);
}

#[test]
fn trim_alpha_boundary() {
    // With a transparent corner, alpha 16 counts as empty and alpha 17 as artwork.
    let mut img = RgbaImage::new(30, 30);
    img.put_pixel(2, 2, Rgba([255, 0, 0, 16]));
    img.put_pixel(10, 12, Rgba([255, 0, 0, 17]));
    img.put_pixel(14, 15, Rgba([255, 0, 0, 255]));
    assert_eq!(core::trim_logo(&img).dimensions(), (5, 4));
}

#[test]
fn trim_ignores_a_nearly_transparent_corner_colour() {
    // A corner with alpha <= 16 is not a background colour: every visible pixel is kept,
    // white ones included.
    let mut img = RgbaImage::from_pixel(20, 20, Rgba([255, 255, 255, 255]));
    img.put_pixel(0, 0, Rgba([255, 255, 255, 16]));
    assert_eq!(core::trim_logo(&img).dimensions(), (20, 20));
    // ...whereas an opaque white corner makes white the margin colour.
    img.put_pixel(0, 0, Rgba([255; 4]));
    img.put_pixel(5, 6, Rgba([0, 0, 0, 255]));
    assert_eq!(core::trim_logo(&img).dimensions(), (1, 1));
}

#[test]
fn trim_drops_transparent_pixels_even_when_a_colour_is_the_margin() {
    // White corner, transparent strip on the right, artwork in the middle: both margins are cut.
    let mut img = RgbaImage::from_pixel(40, 20, Rgba([255; 4]));
    for y in 0..20 {
        for x in 30..40 {
            img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
        }
    }
    for y in 5..10 {
        for x in 10..20 {
            img.put_pixel(x, y, Rgba([0, 0, 255, 255]));
        }
    }
    assert_eq!(core::trim_logo(&img).dimensions(), (10, 5));
}

#[test]
fn trim_on_a_jpeg_like_noisy_white_background() {
    // JPEG noise around white (+-10) is margin; the dark mark is kept.
    let mut img = RgbaImage::from_fn(60, 60, |x, y| {
        let v = 255 - ((x * 7 + y * 13) % 11) as u8;
        Rgba([v, v, 255 - ((x + y) % 9) as u8, 255])
    });
    img.put_pixel(0, 0, Rgba([255; 4]));
    for y in 20..31 {
        for x in 25..40 {
            img.put_pixel(x, y, Rgba([30, 30, 30, 255]));
        }
    }
    assert_eq!(core::trim_logo(&img).dimensions(), (15, 11));
}

// ---------- load_logo ----------

fn save(dir: &TempDir, name: &str, img: &DynamicImage, fmt: ImageFormat) -> std::path::PathBuf {
    let path = dir.join(name);
    img.save_with_format(&path, fmt).unwrap();
    path
}

fn sample_rgba() -> RgbaImage {
    RgbaImage::from_fn(13, 7, |x, y| Rgba([x as u8 * 19, y as u8 * 36, 7, if x == 0 { 0 } else { 255 }]))
}

#[test]
fn load_png_keeps_size_and_alpha() {
    let dir = TempDir::new("logo-png");
    let img = sample_rgba();
    let path = save(&dir, "logo.png", &DynamicImage::ImageRgba8(img.clone()), ImageFormat::Png);
    assert_eq!(core::load_logo(&path).unwrap(), img);
}

#[test]
fn load_other_formats() {
    let dir = TempDir::new("logo-formats");
    let rgb = RgbImage::from_fn(16, 9, |x, _| if x < 8 { Rgb([250, 10, 10]) } else { Rgb([10, 10, 250]) });
    for (name, fmt) in [
        ("a.jpg", ImageFormat::Jpeg),
        ("a.bmp", ImageFormat::Bmp),
        ("a.gif", ImageFormat::Gif),
        ("a.webp", ImageFormat::WebP),
        ("gray.png", ImageFormat::Png),
    ] {
        let src = if name == "gray.png" {
            DynamicImage::ImageLuma8(image::GrayImage::from_pixel(16, 9, image::Luma([77])))
        } else {
            DynamicImage::ImageRgb8(rgb.clone())
        };
        let path = save(&dir, name, &src, fmt);
        let got = core::load_logo(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(got.dimensions(), (16, 9), "{name}");
        assert!(got.pixels().all(|p| p.0[3] == 255), "{name}: opaque formats load opaque");
        if name == "gray.png" {
            assert_eq!(got.get_pixel(3, 3).0, [77, 77, 77, 255]);
        } else {
            let (l, r) = (got.get_pixel(2, 4).0, got.get_pixel(13, 4).0);
            assert!(l[0] > 200 && l[2] < 60 && r[2] > 200 && r[0] < 60, "{name}: colours kept, {l:?} {r:?}");
        }
    }
}

#[test]
fn load_goes_by_content_not_extension() {
    let dir = TempDir::new("logo-ext");
    let img = sample_rgba();
    let png = save(&dir, "logo.png", &DynamicImage::ImageRgba8(img.clone()), ImageFormat::Png);
    for name in ["really-a-png.jpg", "no-extension", "LOGO.PNG.txt"] {
        let p = dir.join(name);
        std::fs::copy(&png, &p).unwrap();
        assert_eq!(core::load_logo(&p).unwrap(), img, "{name}");
    }
}

#[test]
fn load_rejects_missing_empty_and_corrupt_files() {
    let dir = TempDir::new("logo-bad");
    let png = {
        let mut v = Vec::new();
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(64, 64, Rgba([1, 2, 3, 255])))
            .write_to(&mut std::io::Cursor::new(&mut v), ImageFormat::Png)
            .unwrap();
        v
    };
    let mut flipped = png.clone();
    let mid = flipped.len() / 2;
    flipped[mid] ^= 0xff; // breaks the image data's checksum
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty.png", vec![]),
        ("text.png", b"this is not an image".to_vec()),
        ("noise.png", (0..4096u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect()),
        ("signature-only.png", png[..8].to_vec()),
        ("truncated.png", png[..png.len() / 2].to_vec()),
        ("corrupt.png", flipped),
        ("fake.jpg", b"\xff\xd8\xff\xe0 not really a jpeg".to_vec()),
        ("script.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec()),
    ];
    for (name, bytes) in cases {
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        assert_eq!(core::load_logo(&p), Err(OPEN_ERROR.to_string()), "{name}");
    }
    assert_eq!(core::load_logo(&dir.join("missing.png")), Err(OPEN_ERROR.to_string()));
    assert_eq!(core::load_logo(dir.path()), Err(OPEN_ERROR.to_string()), "a folder is not an image");
}

#[test]
fn load_rejects_images_over_12000_pixels_wide_or_high() {
    let dir = TempDir::new("logo-limit");
    let pixel = image::Luma([0u8]);
    for (w, h, ok) in [(12_000, 1, true), (1, 12_000, true), (12_001, 1, false), (1, 12_001, false)] {
        let img = DynamicImage::ImageLuma8(image::GrayImage::from_pixel(w, h, pixel));
        let path = save(&dir, &format!("{w}x{h}.png"), &img, ImageFormat::Png);
        assert_eq!(core::load_logo(&path).is_ok(), ok, "{w}x{h}");
    }
}

/// A JPEG with an EXIF APP1 segment saying "rotate 90° clockwise" (orientation 6) inserted after SOI.
fn jpeg_with_orientation(img: &RgbImage, orientation: u8) -> Vec<u8> {
    let mut jpg = Vec::new();
    DynamicImage::ImageRgb8(img.clone())
        .write_to(&mut std::io::Cursor::new(&mut jpg), ImageFormat::Jpeg)
        .unwrap();
    assert_eq!(&jpg[..2], [0xff, 0xd8]);
    let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08".to_vec(); // big-endian TIFF header, IFD at offset 8
    exif.extend_from_slice(&[0, 1]); // one entry
    exif.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0]); // Orientation, SHORT
    exif.extend_from_slice(&[0, 0, 0, 0]); // no next IFD
    let mut out = jpg[..2].to_vec();
    out.extend_from_slice(&[0xff, 0xe1]);
    out.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&jpg[2..]);
    out
}

#[test]
fn load_applies_the_photo_rotation_flag() {
    let dir = TempDir::new("logo-exif");
    // Left half red, right half blue, 32 x 16.
    let img = RgbImage::from_fn(32, 16, |x, _| if x < 16 { Rgb([255, 0, 0]) } else { Rgb([0, 0, 255]) });
    let red = |p: [u8; 4]| p[0] > 180 && p[2] < 90;
    let blue = |p: [u8; 4]| p[2] > 180 && p[0] < 90;

    let path = dir.join("upright.jpg");
    std::fs::write(&path, jpeg_with_orientation(&img, 1)).unwrap();
    let got = core::load_logo(&path).unwrap();
    assert_eq!(got.dimensions(), (32, 16), "orientation 1: as stored");

    // Orientation 6: turn 90° clockwise, so the left (red) half ends up on top.
    let path = dir.join("rotated.jpg");
    std::fs::write(&path, jpeg_with_orientation(&img, 6)).unwrap();
    let got = core::load_logo(&path).unwrap();
    assert_eq!(got.dimensions(), (16, 32));
    assert!(red(got.get_pixel(8, 4).0) && blue(got.get_pixel(8, 27).0), "{:?} {:?}", got.get_pixel(8, 4), got.get_pixel(8, 27));

    // Orientation 3: upside down, so red moves to the right.
    let path = dir.join("flipped.jpg");
    std::fs::write(&path, jpeg_with_orientation(&img, 3)).unwrap();
    let got = core::load_logo(&path).unwrap();
    assert_eq!(got.dimensions(), (32, 16));
    assert!(blue(got.get_pixel(4, 8).0) && red(got.get_pixel(27, 8).0));
}
