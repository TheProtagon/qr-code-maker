//! QR code maker: desktop app. A native Slint window (software rendering, so no WebView2 and no
//! GPU driver needed). QR logic lives in core.rs, update checks in updater.rs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod win;

use image::RgbaImage;
use qrmaker::core::{self, Style};
use qrmaker::payload::KINDS;
use qrmaker::updater::{self, Prefs, Release};
use slint::{ComponentHandle, ModelRc, Rgb8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

slint::include_modules!();

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const PREVIEW_PX: u32 = 560; // 2x the on-screen preview, so it stays sharp on high-DPI screens
const SIZES: [u32; 4] = [256, 512, 1024, 2048];
/// What was typed in every kind's form: `values[kind][field]`, in schema order (payload::KINDS).
/// Kept per kind so switching tabs and back keeps the text.
struct Forms {
    values: Vec<Vec<String>>,
}

impl Forms {
    fn new() -> Self {
        let values = KINDS
            .iter()
            .map(|k| k.fields.iter().map(|f| f.choices.first().map(|c| c.0).unwrap_or("").to_string()).collect())
            .collect();
        Forms { values }
    }

    /// The UI rows for one kind: each field alone, or two side by side when the schema pairs them.
    fn rows(&self, kind: usize) -> ModelRc<RowUi> {
        let mut rows = Vec::new();
        let mut row = Vec::new();
        for (i, f) in KINDS[kind].fields.iter().enumerate() {
            let value = &self.values[kind][i];
            let choices: Vec<SharedString> = f.choices.iter().map(|c| c.1.into()).collect();
            row.push(FieldUi {
                index: i as i32,
                label: f.label.into(),
                input: f.input.as_str().into(),
                placeholder: f.placeholder.into(),
                value: value.as_str().into(),
                rows: f.rows as i32,
                choices: ModelRc::new(VecModel::from(choices)),
                choice_index: f.choices.iter().position(|c| c.0 == value).unwrap_or(0) as i32,
            });
            if !f.pair {
                rows.push(RowUi { fields: ModelRc::new(VecModel::from(std::mem::take(&mut row))) });
            }
        }
        ModelRc::new(VecModel::from(rows))
    }
}

fn kind_index(ui: &AppWindow) -> usize {
    (ui.global::<AppState>().get_kind().max(0) as usize).min(KINDS.len() - 1)
}

/// What the form holds, read on the UI thread and sent to a worker.
#[derive(Clone)]
struct Snapshot {
    kind: &'static str,
    fields: HashMap<String, String>,
    fg: String,
    bg: String,
    ec: &'static str,
    size: u32,
}

impl Snapshot {
    fn read(ui: &AppWindow, forms: &Forms, has_logo: bool) -> Self {
        let s = ui.global::<AppState>();
        let k = kind_index(ui);
        let fields = KINDS[k].fields.iter().zip(&forms.values[k]).map(|(f, v)| (f.key.to_string(), v.clone())).collect();
        // A logo always needs the highest error correction.
        let ec = if has_logo { "H" } else { core::EC_LEVELS[s.get_ec_index().clamp(0, 3) as usize] };
        Snapshot {
            kind: KINDS[k].id,
            fields,
            fg: color_or(&s.get_fg_hex(), "#111111"),
            bg: color_or(&s.get_bg_hex(), "#ffffff"),
            ec,
            size: SIZES[s.get_size_index().clamp(0, 3) as usize],
        }
    }

    /// The QR text; "" while the form isn't filled in enough; Err is a message for the user.
    fn payload(&self) -> Result<String, String> {
        core::build_payload(self.kind, &self.fields)
    }

    fn style<'a>(&'a self, logo: Option<&'a RgbaImage>, size: u32) -> Style<'a> {
        Style { fg: &self.fg, bg: &self.bg, ec: self.ec, size, logo }
    }
}

struct App {
    logo: Option<Arc<RgbaImage>>,
    ec_before_logo: i32,
    prefs: Prefs,
    found: Option<Release>,
}

/// The typed hex colour as "#rrggbb", forgiving spaces, a missing '#' and capitals; else the default.
fn color_or(typed: &str, default: &str) -> String {
    let t = typed.trim();
    let t = format!("#{}", t.strip_prefix('#').unwrap_or(t)).to_ascii_lowercase();
    core::valid_color(&t, default).to_string()
}

fn hwnd_of(ui: &AppWindow) -> windows_sys::Win32::Foundation::HWND {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = ui.window().window_handle();
    match handle.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as _,
        _ => std::ptr::null_mut(),
    }
}

fn status(ui: &AppWindow, text: &str, err: bool) {
    let s = ui.global::<AppState>();
    s.set_status(text.into());
    s.set_status_err(err);
}

fn main() {
    if let Err(e) = run() {
        win::show_error(&format!("{} couldn't open its window.\n\n{e}", win::APP_NAME), None);
    }
}

fn run() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    ui.global::<Theme>().set_dark(win::system_prefers_dark());
    let state = ui.global::<AppState>();
    state.set_version(APP_VERSION.into());

    let app = Arc::new(Mutex::new(App {
        logo: None,
        ec_before_logo: 1,
        prefs: Prefs::new(&win::storage_dir()),
        found: None,
    }));
    let seq = Arc::new(AtomicU64::new(0));

    // ---------- form (tabs and fields from the schema) ----------
    let forms = Rc::new(RefCell::new(Forms::new()));
    {
        let labels = |r: std::ops::Range<usize>| -> ModelRc<SharedString> {
            ModelRc::new(VecModel::from(KINDS[r].iter().map(|k| SharedString::from(k.label)).collect::<Vec<_>>()))
        };
        let split = KINDS.len().div_ceil(2); // first of two rows gets the extra tab
        state.set_kinds(labels(0..KINDS.len()));
        state.set_kinds_row1(labels(0..split));
        state.set_kinds_row2(labels(split..KINDS.len()));
        state.set_form(forms.borrow().rows(0));
    }

    // ---------- preview ----------
    let render: Rc<dyn Fn()> = {
        let (ui_weak, app, seq, forms) = (ui.as_weak(), app.clone(), seq.clone(), forms.clone());
        Rc::new(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let logo = app.lock().unwrap().logo.clone();
            let snap = Snapshot::read(&ui, &forms.borrow(), logo.is_some());
            let mine = seq.fetch_add(1, Ordering::SeqCst) + 1;
            let (seq, weak) = (seq.clone(), ui.as_weak());
            std::thread::spawn(move || {
                // (pixels, version, chars, warning) or an error text
                let result: Result<Option<(SharedPixelBuffer<Rgb8Pixel>, usize, usize, bool)>, String> = match snap.payload() {
                    Err(msg) => Err(msg),
                    Ok(payload) if payload.is_empty() => Ok(None),
                    Ok(payload) => {
                        let style = snap.style(logo.as_deref(), PREVIEW_PX);
                        match (core::make_png(&payload, &style), core::make_matrix(&payload, snap.ec)) {
                            (Ok(img), Ok(m)) => {
                                let buf = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
                                    img.as_raw(),
                                    img.width(),
                                    img.height(),
                                );
                                let warn = core::contrast_ratio(&snap.fg, &snap.bg) < 3.0;
                                Ok(Some((buf, core::version_of(&m), payload.chars().count(), warn)))
                            }
                            _ if logo.is_some() => {
                                Err("Too much text for one code with a logo. Shorten it, or remove the logo.".into())
                            }
                            _ => Err("Too much text for one code. Shorten it, or lower error correction.".into()),
                        }
                    }
                };
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    if seq.load(Ordering::SeqCst) != mine {
                        return; // a newer render has started
                    }
                    let s = ui.global::<AppState>();
                    match result {
                        Ok(Some((buf, version, chars, warn))) => {
                            s.set_preview(slint::Image::from_rgb8(buf));
                            s.set_has_image(true);
                            s.set_info_err(warn);
                            s.set_info(if warn {
                                "Colors are too close. Some phones may not scan this.".into()
                            } else {
                                format!("Version {version} · {chars} characters").into()
                            });
                        }
                        Ok(None) => {
                            s.set_has_image(false);
                            s.set_info_err(false);
                            s.set_info("Type something to make a code".into());
                        }
                        Err(msg) => {
                            s.set_has_image(false);
                            s.set_info_err(true);
                            s.set_info(msg.into());
                        }
                    }
                });
            });
        })
    };

    let debounce = Rc::new(Timer::default());
    {
        let (render, debounce) = (render.clone(), debounce.clone());
        state.on_changed(move || {
            let render = render.clone();
            debounce.start(TimerMode::SingleShot, Duration::from_millis(120), move || render());
        });
    }
    {
        let render = render.clone();
        state.on_render_now(move || render());
    }
    {
        let (ui_weak, render, forms) = (ui.as_weak(), render.clone(), forms.clone());
        state.on_kind_picked(move |_| {
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.global::<AppState>().set_form(forms.borrow().rows(kind_index(&ui)));
            render();
        });
    }
    {
        let (ui_weak, render, debounce, forms) = (ui.as_weak(), render.clone(), debounce.clone(), forms.clone());
        state.on_field_edited(move |field, text| {
            let Some(ui) = ui_weak.upgrade() else { return };
            if let Some(v) = forms.borrow_mut().values[kind_index(&ui)].get_mut(field as usize) {
                *v = text.to_string();
            }
            let render = render.clone();
            debounce.start(TimerMode::SingleShot, Duration::from_millis(120), move || render());
        });
    }
    {
        let (ui_weak, render, forms) = (ui.as_weak(), render.clone(), forms.clone());
        state.on_field_chosen(move |field, choice| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let k = kind_index(&ui);
            let Some(spec) = KINDS[k].fields.get(field as usize) else { return };
            let Some((value, _)) = spec.choices.get(choice.max(0) as usize) else { return };
            forms.borrow_mut().values[k][field as usize] = value.to_string();
            render();
        });
    }

    // ---------- colors ----------
    let sync_swatches = {
        let ui_weak = ui.as_weak();
        move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let s = ui.global::<AppState>();
            let to_color = |hex: &str, default: &str| {
                let [r, g, b] = core::rgb(&color_or(hex, default));
                slint::Color::from_rgb_u8(r, g, b)
            };
            s.set_fg_color(to_color(&s.get_fg_hex(), "#111111"));
            s.set_bg_color(to_color(&s.get_bg_hex(), "#ffffff"));
        }
    };
    {
        let (ui_weak, render, sync) = (ui.as_weak(), render.clone(), sync_swatches.clone());
        state.on_pick_color(move |which| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let s = ui.global::<AppState>();
            let current = if which == 0 { s.get_fg_hex() } else { s.get_bg_hex() };
            if let Some(hex) = win::choose_color(hwnd_of(&ui), &current) {
                if which == 0 { s.set_fg_hex(hex.into()) } else { s.set_bg_hex(hex.into()) }
                sync();
                render();
            }
        });
    }
    {
        let (sync, render, debounce) = (sync_swatches.clone(), render.clone(), debounce.clone());
        state.on_color_edited(move |_| {
            sync();
            let render = render.clone();
            debounce.start(TimerMode::SingleShot, Duration::from_millis(120), move || render());
        });
    }

    // ---------- logo ----------
    {
        let (ui_weak, app, render) = (ui.as_weak(), app.clone(), render.clone());
        state.on_choose_logo(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let Some(path) = rfd::FileDialog::new()
                .set_parent(&ui.window().window_handle())
                .add_filter("Images", &["png", "jpg", "jpeg", "gif", "bmp", "webp"])
                .add_filter("All files", &["*"])
                .pick_file()
            else {
                return;
            };
            let logo = match core::load_logo(&path) {
                Ok(img) => img,
                Err(msg) => return status(&ui, &msg, true),
            };
            let s = ui.global::<AppState>();
            {
                let mut a = app.lock().unwrap();
                if a.logo.is_none() {
                    a.ec_before_logo = s.get_ec_index();
                }
                a.logo = Some(Arc::new(logo));
            }
            s.set_ec_index(3);
            s.set_has_logo(true);
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            s.set_logo_name(name.into());
            status(&ui, "Logo added. Error correction locked at High (30%).", false);
            render();
        });
    }
    {
        let (ui_weak, app, render) = (ui.as_weak(), app.clone(), render.clone());
        state.on_remove_logo(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let s = ui.global::<AppState>();
            let before = {
                let mut a = app.lock().unwrap();
                a.logo = None;
                a.ec_before_logo
            };
            s.set_has_logo(false);
            s.set_ec_index(before);
            s.set_logo_name("Choose logo image…".into());
            status(&ui, "Logo removed. Error correction unlocked.", false);
            render();
        });
    }

    // ---------- export ----------
    let export = {
        let (ui_weak, app, forms) = (ui.as_weak(), app.clone(), forms.clone());
        Rc::new(move |what: &str| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let logo = app.lock().unwrap().logo.clone();
            let snap = Snapshot::read(&ui, &forms.borrow(), logo.is_some());
            let payload = match snap.payload() {
                Ok(p) => p,
                Err(msg) => return status(&ui, &msg, true),
            };
            let style = snap.style(logo.as_deref(), snap.size);
            if what == "copy" {
                if payload.is_empty() {
                    return status(&ui, "Nothing to copy yet. Fill in the form first.", true);
                }
                let done = core::make_png(&payload, &style)
                    .map_err(|e| e.to_string())
                    .and_then(|img| win::copy_image_to_clipboard(&img));
                return match done {
                    Ok(()) => status(&ui, "Copied. Paste it anywhere.", false),
                    Err(e) => status(&ui, &format!("Couldn't copy: {e}"), true),
                };
            }
            if payload.is_empty() {
                return status(&ui, "Nothing to export yet. Fill in the form first.", true);
            }
            let (label, ext) = if what == "png" { ("PNG image", "png") } else { ("SVG image", "svg") };
            let Some(mut path) = rfd::FileDialog::new()
                .set_parent(&ui.window().window_handle())
                .set_file_name(format!("qr-code.{ext}"))
                .add_filter(label, &[ext])
                .save_file()
            else {
                return;
            };
            let has_ext = path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
            if !has_ext {
                let mut s = path.into_os_string();
                s.push(format!(".{ext}"));
                path = PathBuf::from(s);
            }
            let saved: Result<(), String> = if ext == "png" {
                core::make_png(&payload, &style)
                    .map_err(|e| e.to_string())
                    .and_then(|img| std::fs::write(&path, core::png_bytes(&img)).map_err(|e| e.to_string()))
            } else {
                core::make_svg(&payload, &style)
                    .map_err(|e| e.to_string())
                    .and_then(|svg| std::fs::write(&path, svg).map_err(|e| e.to_string()))
            };
            match saved {
                Ok(()) => status(&ui, &format!("Saved to {}", path.display()), false),
                Err(e) => status(&ui, &format!("Couldn't save: {e}"), true),
            }
        })
    };
    {
        let e = export.clone();
        state.on_save_png(move || e("png"));
    }
    {
        let e = export.clone();
        state.on_save_svg(move || e("svg"));
    }
    {
        let e = export.clone();
        state.on_copy(move || e("copy"));
    }

    // ---------- updates ----------
    let check = {
        let (ui_weak, app) = (ui.as_weak(), app.clone());
        Rc::new(move |manual: bool| {
            let Some(ui) = ui_weak.upgrade() else { return };
            if manual {
                status(&ui, "Checking for updates…", false);
            }
            let (weak, app) = (ui.as_weak(), app.clone());
            std::thread::spawn(move || {
                let result = updater::fetch_latest();
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    let current = updater::parse_version(APP_VERSION).unwrap_or_default();
                    let latest = match result {
                        Err(e) => {
                            if manual {
                                status(&ui, &e.0, true);
                            }
                            return;
                        }
                        Ok(r) => r,
                    };
                    if latest.version <= current {
                        if manual {
                            status(&ui, "You have the latest version.", false);
                        }
                        return;
                    }
                    let mut a = app.lock().unwrap();
                    if !manual && a.prefs.hidden(&latest.text) {
                        return;
                    }
                    let can_install = win::is_installed_copy() && latest.installer.is_some();
                    let s = ui.global::<AppState>();
                    s.set_update_msg(format!("Version {} is available.", latest.text).into());
                    s.set_update_now_text(if can_install { "Update now" } else { "Download" }.into());
                    s.set_update_busy(false);
                    s.set_update_visible(true);
                    if manual {
                        status(&ui, &format!("Version {} is available.", latest.text), false);
                    }
                    a.found = Some(latest);
                });
            });
        })
    };
    {
        let c = check.clone();
        state.on_check_updates(move || c(true));
    }
    {
        let (ui_weak, app) = (ui.as_weak(), app.clone());
        state.on_update_later(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<AppState>().set_update_visible(false);
            }
            app.lock().unwrap().prefs.snooze();
        });
    }
    {
        let (ui_weak, app) = (ui.as_weak(), app.clone());
        state.on_update_skip(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.global::<AppState>().set_update_visible(false);
            }
            let mut a = app.lock().unwrap();
            if let Some(text) = a.found.as_ref().map(|f| f.text.clone()) {
                a.prefs.skip(&text);
            }
        });
    }
    {
        let (ui_weak, app) = (ui.as_weak(), app.clone());
        state.on_update_now(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let Some(found) = app.lock().unwrap().found.clone() else { return };
            let installer = match (&found.installer, win::is_installed_copy()) {
                (Some(i), true) => i.clone(),
                _ => return win::open_url(&found.page), // portable copy: open the release page
            };
            let s = ui.global::<AppState>();
            s.set_update_busy(true);
            s.set_update_msg("Downloading the update… the app will restart by itself.".into());
            let (weak, version) = (ui.as_weak(), found.text.clone());
            std::thread::spawn(move || {
                let result = updater::download_and_run(&installer, &version);
                let _ = weak.upgrade_in_event_loop(move |ui| match result {
                    // The installer reopens the app when it's done.
                    Ok(()) => {
                        Timer::single_shot(Duration::from_secs(1), || std::process::exit(0));
                    }
                    Err(e) => {
                        status(&ui, &e.0, true);
                        let s = ui.global::<AppState>();
                        s.set_update_busy(false);
                        s.set_update_msg("Update failed. You can try again.".into());
                    }
                });
            });
        });
    }

    // ---------- frameless window ----------
    {
        let ui_weak = ui.as_weak();
        state.on_minimize(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.window().set_minimized(true);
            }
        });
    }
    state.on_close(|| {
        let _ = slint::quit_event_loop();
    });
    {
        let ui_weak = ui.as_weak();
        // The bar is client area to Windows, so it never sees a caption double-click: spot it here.
        let last_press = std::cell::Cell::new(None::<std::time::Instant>);
        state.on_drag_window(move || {
            use slint::winit_030::WinitWindowAccessor;
            if let Some(ui) = ui_weak.upgrade() {
                let now = std::time::Instant::now();
                if last_press.get().is_some_and(|t| now - t <= win::double_click_time()) {
                    last_press.set(None);
                    let w = ui.window();
                    w.set_maximized(!w.is_maximized());
                    return;
                }
                last_press.set(Some(now));
                ui.window().with_winit_window(|w| {
                    let _ = w.drag_window();
                });
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        state.on_start_resize(move |edge| {
            use slint::winit_030::{winit::window::ResizeDirection as D, WinitWindowAccessor};
            let dir = match edge.as_str() {
                "n" => D::North,
                "s" => D::South,
                "w" => D::West,
                "e" => D::East,
                "nw" => D::NorthWest,
                "ne" => D::NorthEast,
                "sw" => D::SouthWest,
                _ => D::SouthEast,
            };
            if let Some(ui) = ui_weak.upgrade() {
                ui.window().with_winit_window(|w| {
                    let _ = w.drag_resize_window(dir);
                });
            }
        });
    }
    let cut_corners = {
        let ui_weak = ui.as_weak();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let size = ui.window().size();
                win::round_corners(hwnd_of(&ui), size.width as i32, size.height as i32, ui.window().scale_factor() as f64);
            }
        }
    };
    {
        let cut = cut_corners.clone();
        state.on_resized(move || cut());
    }

    // ---------- start ----------
    sync_swatches();
    ui.show()?;
    render();
    // The native window only exists once the event loop runs, so wait for its handle, then install
    // the frame guard and cut the corners.
    let window_ready = Rc::new(Timer::default());
    {
        let (cut, ui_weak, ready) = (cut_corners.clone(), ui.as_weak(), Rc::downgrade(&window_ready));
        window_ready.start(TimerMode::Repeated, Duration::from_millis(10), move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let hwnd = hwnd_of(&ui);
            if hwnd.is_null() {
                return;
            }
            win::guard_frame(hwnd);
            win::fit_to_work_area(hwnd);
            cut();
            if let Some(t) = ready.upgrade() {
                t.stop();
            }
        });
    }
    let auto_check = Timer::default();
    {
        let c = check.clone();
        auto_check.start(TimerMode::SingleShot, Duration::from_millis(1500), move || c(false));
    }
    slint::run_event_loop()?;
    ui.hide()?;
    Ok(())
}
