//! Windows helpers: clipboard, theme, window corners, colour dialog, message box, opening links.

use image::RgbImage;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetWindowLongPtrW, GetWindowRect, IsZoomed, SetWindowLongPtrW, SetWindowPos, GWL_STYLE, MINMAXINFO,
    STYLESTRUCT, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_GETMINMAXINFO,
    WM_NCACTIVATE, WM_NCPAINT, WM_SETICON, WM_SETTEXT, WM_STYLECHANGING, WS_CAPTION, WS_VISIBLE,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreatePolygonRgn, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, MONITORINFO, MONITOR_DEFAULTTONEAREST, WINDING,
};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::UI::Controls::Dialogs::{ChooseColorW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONERROR, MB_YESNO, SW_SHOWNORMAL};

pub const APP_NAME: &str = "QR code maker";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Put an image on the clipboard as a DIB (24-bit, bottom-up), like the Python app.
pub fn copy_image_to_clipboard(img: &RgbImage) -> Result<(), String> {
    let (w, h) = img.dimensions();
    let stride = ((w * 3 + 3) & !3) as usize;
    let mut dib = Vec::with_capacity(40 + stride * h as usize);
    // BITMAPINFOHEADER
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(w as i32).to_le_bytes());
    dib.extend_from_slice(&(h as i32).to_le_bytes()); // positive = bottom-up
    dib.extend_from_slice(&1u16.to_le_bytes()); // planes
    dib.extend_from_slice(&24u16.to_le_bytes()); // bits per pixel
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&((stride * h as usize) as u32).to_le_bytes());
    dib.extend_from_slice(&2835i32.to_le_bytes()); // 72 dpi
    dib.extend_from_slice(&2835i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..h).rev() {
        let start = dib.len();
        for x in 0..w {
            let p = img.get_pixel(x, y).0;
            dib.extend_from_slice(&[p[2], p[1], p[0]]);
        }
        dib.resize(start + stride, 0);
    }

    const CF_DIB: u32 = 8;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("The clipboard is busy. Try again.".into());
        }
        let result = (|| {
            EmptyClipboard();
            let handle = GlobalAlloc(GMEM_MOVEABLE, dib.len());
            if handle.is_null() {
                return Err("Couldn't write to the clipboard.".to_string());
            }
            let ptr = GlobalLock(handle) as *mut u8;
            if ptr.is_null() {
                GlobalFree(handle);
                return Err("Couldn't write to the clipboard.".to_string());
            }
            std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr, dib.len());
            GlobalUnlock(handle);
            if SetClipboardData(CF_DIB, handle as _).is_null() {
                GlobalFree(handle);
                return Err("Couldn't write to the clipboard.".to_string());
            }
            Ok(()) // the system owns the memory now
        })();
        CloseClipboard();
        result
    }
}

/// Match the first paint to the Windows app theme.
pub fn system_prefers_dark() -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|v| v == 0)
        .unwrap_or(false)
}

pub const CORNER_RADIUS: f64 = 12.0;

/// Outline of a w x h rectangle whose corners are superellipses (n = 5) reaching 1.5 x radius along
/// each edge: curvature eases in and out, like Apple's rounded windows. Port of app.py squircle_points.
pub fn squircle_points(w: i32, h: i32, radius: f64) -> Vec<POINT> {
    let (k, n, steps) = (1.5 * radius, 5.0f64, 16);
    let corner: Vec<(f64, f64)> = (0..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64 * std::f64::consts::FRAC_PI_2;
            (k * (1.0 - t.cos().powf(2.0 / n)), k * (1.0 - t.sin().powf(2.0 / n)))
        })
        .collect();
    let (w, h) = (w as f64, h as f64);
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(corner.len() * 4);
    pts.extend(corner.iter().copied());
    pts.extend(corner.iter().rev().map(|&(x, y)| (w - x, y)));
    pts.extend(corner.iter().map(|&(x, y)| (w - x, h - y)));
    pts.extend(corner.iter().rev().map(|&(x, y)| (x, h - y)));
    pts.into_iter().map(|(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 }).collect()
}

/// Cut the borderless window to the squircle outline, so the corners show the desktop.
/// Windows 10 can't round windows by itself, so we cut it (Windows 11 gets the same shape).
pub fn round_corners(hwnd: HWND, width: i32, height: i32, scale: f64) {
    if hwnd.is_null() || width <= 0 || height <= 0 {
        return;
    }
    let pts = squircle_points(width, height, CORNER_RADIUS * scale);
    unsafe {
        if IsZoomed(hwnd) != 0 {
            SetWindowRgn(hwnd, std::ptr::null_mut(), 1); // maximized: square corners, like other apps
            return;
        }
        let rgn = CreatePolygonRgn(pts.as_ptr(), pts.len() as i32, WINDING);
        if !rgn.is_null() {
            SetWindowRgn(hwnd, rgn, 1); // the system owns rgn now
        }
    }
}

/// Cutting the window with SetWindowRgn turns off DWM's frame drawing, so Windows falls back to
/// painting a classic title bar over the app whenever it is activated (after a file dialog, say) or
/// retitled. This hook swallows that painting; the app draws its own bar.
unsafe extern "system" fn frame_guard(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    const WM_NCUAHDRAWCAPTION: u32 = 0x00AE; // themed caption/frame drawing (undocumented)
    const WM_NCUAHDRAWFRAME: u32 = 0x00AF;
    match msg {
        // A frameless window with a resize border maximizes to the monitor size plus that border, so
        // it overhangs every edge. Maximize to the monitor's work area instead (taskbar stays visible).
        WM_GETMINMAXINFO => {
            let r = DefSubclassProc(hwnd, msg, wparam, lparam); // keeps winit's minimum size
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0 {
                let mmi = &mut *(lparam as *mut MINMAXINFO);
                let (w, m) = (mi.rcWork, mi.rcMonitor);
                mmi.ptMaxPosition = POINT { x: w.left - m.left, y: w.top - m.top };
                mmi.ptMaxSize = POINT { x: w.right - w.left, y: w.bottom - w.top };
            }
            r
        }
        // winit keeps WS_CAPTION on frameless windows (hidden via WM_NCCALCSIZE), and Windows' move
        // loop then draws caption buttons over the app. Strip it whenever winit sets the style.
        WM_STYLECHANGING if wparam as i32 == GWL_STYLE => {
            let ss = &mut *(lparam as *mut STYLESTRUCT);
            ss.styleNew &= !WS_CAPTION;
            DefSubclassProc(hwnd, msg, wparam, lparam)
        }
        WM_NCPAINT | WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => 0,
        // lParam -1: update the active state without repainting the non-client area.
        WM_NCACTIVATE => DefWindowProcW(hwnd, msg, wparam, -1),
        // DefWindowProc paints the caption while setting the title or icon; hide the window flag meanwhile.
        WM_SETTEXT | WM_SETICON => {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_VISIBLE as isize));
            let r = DefSubclassProc(hwnd, msg, wparam, lparam);
            SetWindowLongPtrW(hwnd, GWL_STYLE, style);
            r
        }
        _ => DefSubclassProc(hwnd, msg, wparam, lparam),
    }
}

/// Install `frame_guard` on the app window (once; installing again only replaces it).
pub fn guard_frame(hwnd: HWND) {
    if !hwnd.is_null() {
        unsafe {
            SetWindowSubclass(hwnd, Some(frame_guard), 1, 0);
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_CAPTION as isize));
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// Shrink and move the window so it fits on its monitor's work area (a 720 px window is taller
/// than a 1080p screen at 150% scale), keeping a small margin.
pub fn fit_to_work_area(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetWindowRect(hwnd, &mut r) == 0 || mon.is_null() || GetMonitorInfoW(mon, &mut mi) == 0 {
            return;
        }
        let wa = mi.rcWork;
        let margin = 8;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let nw = w.min(wa.right - wa.left - 2 * margin);
        let nh = h.min(wa.bottom - wa.top - 2 * margin);
        let nx = r.left.min(wa.right - margin - nw).max(wa.left + margin);
        let ny = r.top.min(wa.bottom - margin - nh).max(wa.top + margin);
        if (nx, ny, nw, nh) != (r.left, r.top, w, h) {
            SetWindowPos(hwnd, std::ptr::null_mut(), nx, ny, nw, nh, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// Open the Windows colour dialog. Returns "#rrggbb", or None if cancelled.
pub fn choose_color(owner: HWND, current: &str) -> Option<String> {
    static mut CUSTOM: [u32; 16] = [0x00FF_FFFF; 16];
    let [r, g, b] = crate_core_rgb(current);
    let mut cc: CHOOSECOLORW = unsafe { std::mem::zeroed() };
    cc.lStructSize = std::mem::size_of::<CHOOSECOLORW>() as u32;
    cc.hwndOwner = owner;
    cc.rgbResult = r as u32 | (g as u32) << 8 | (b as u32) << 16;
    cc.lpCustColors = std::ptr::addr_of_mut!(CUSTOM) as *mut u32;
    cc.Flags = CC_RGBINIT | CC_FULLOPEN;
    if unsafe { ChooseColorW(&mut cc) } == 0 {
        return None;
    }
    let c = cc.rgbResult;
    Some(format!("#{:02x}{:02x}{:02x}", c & 0xff, (c >> 8) & 0xff, (c >> 16) & 0xff))
}

fn crate_core_rgb(hex: &str) -> [u8; 3] {
    qrmaker::core::rgb(qrmaker::core::valid_color(hex, "#000000"))
}

/// The user's double-click speed (Control Panel > Mouse).
pub fn double_click_time() -> std::time::Duration {
    let ms = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() };
    std::time::Duration::from_millis(if ms == 0 { 500 } else { ms as u64 })
}

/// Open a web page in the default browser.
pub fn open_url(url: &str) {
    let (verb, file) = (wide("open"), wide(url));
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

/// Native message box, usable before any window exists.
pub fn show_error(text: &str, offer_link: Option<&str>) {
    let flags = MB_ICONERROR | if offer_link.is_some() { MB_YESNO } else { 0 };
    let answer = unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide(APP_NAME).as_ptr(), flags) };
    if let (Some(link), IDYES) = (offer_link, answer) {
        open_url(link);
    }
}

/// A writable folder for the app's settings (%LOCALAPPDATA%\QR code maker), the same one the Python app used.
pub fn storage_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    let path = base.join(APP_NAME);
    let _ = std::fs::create_dir_all(&path);
    path
}

/// True for the installed app (Setup puts an uninstaller beside it); false for the portable zip.
pub fn is_installed_copy() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("unins000.exe").exists()))
        .unwrap_or(false)
}
