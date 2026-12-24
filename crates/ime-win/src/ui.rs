//! Native Windows 11 Fluent 2 candidate & mode-toast window rendered via Direct2D + DirectWrite + DWM.
//! Features:
//! - True Windows 11 DWM rounded corners (`DWMWCP_ROUND`), crisp DWM border, and system shadow
//! - Direct2D antialiased rounded selection pills & WinUI 3 vertical accent indicator bar
//! - DirectWrite typography (`Microsoft JhengHei UI` + `Segoe UI`) with full-color Windows 11 Emojis
//! - Live Windows Light/Dark theme + clean Windows 11 Accent Color detection
//! - Hover states, click selection, ‹ › paging arrows, and mouse-wheel page navigation

use crate::guids::IME_CLASS_NAME;
use ime_core::CompositionState;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::{Mutex, OnceLock};
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_METRICS,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetDC, GetDeviceCaps, GetMonitorInfoW, MonitorFromPoint, ReleaseDC,
    ValidateRect, LOGPIXELSX, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, TrackMouseEvent, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    TME_LEAVE, TRACKMOUSEEVENT, VIRTUAL_KEY, VK_NEXT, VK_PRIOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, KillTimer, RegisterClassExW, SetTimer,
    SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

struct HitRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    digit_vk: u16,
}

struct BrushCache {
    is_dark: bool,
    accent_rgb: u32,
    text: ID2D1SolidColorBrush,
    muted: ID2D1SolidColorBrush,
    comment: ID2D1SolidColorBrush,
    accent: ID2D1SolidColorBrush,
    divider: ID2D1SolidColorBrush,
    hover: ID2D1SolidColorBrush,
    vsel: ID2D1SolidColorBrush,
    hsel_fg: ID2D1SolidColorBrush,
    hsel_muted: ID2D1SolidColorBrush,
}

struct D2DResources {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    brushes: Option<BrushCache>,
    main_fmt: Option<IDWriteTextFormat>,
    small_fmt: Option<IDWriteTextFormat>,
    preedit_fmt: Option<IDWriteTextFormat>,
    bold_fmt: Option<IDWriteTextFormat>,
}

struct UiState {
    hwnd: isize,
    comp: CompositionState,
    is_dark: bool,
    accent_rgb: u32, // 0x00RRGGBB
    toast_only: bool,
    toast_text: String,
    cached_dpi: i32,
    cached_font_size: u16,
    hit_rects: Vec<HitRect>,
    hover_idx: Option<usize>,
    res: Option<D2DResources>,
}

static UI_STATE: OnceLock<Mutex<UiState>> = OnceLock::new();
const TOAST_TIMER_ID: usize = 1;
const D2DERR_RECREATE_TARGET_HR: i32 = 0x8899_000Cu32 as i32;

fn rgb_to_d2d(rgb: u32, alpha: f32) -> D2D1_COLOR_F {
    let r = ((rgb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((rgb >> 8) & 0xFF) as f32 / 255.0;
    let b = (rgb & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a: alpha }
}

fn rgb_to_colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    (b << 16) | (g << 8) | r
}

fn is_light_rgb(rgb: u32) -> bool {
    let r = ((rgb >> 16) & 0xFF) as f32;
    let g = ((rgb >> 8) & 0xFF) as f32;
    let b = (rgb & 0xFF) as f32;
    (0.299 * r + 0.587 * g + 0.114 * b) > 155.0
}

fn detect_accent_rgb(is_dark: bool) -> u32 {
    let mut val: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"),
            w!("AccentColorMenu"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if status.is_ok() && (val & 0x00FF_FFFF) != 0 {
        let r = val & 0xFF;
        let g = (val >> 8) & 0xFF;
        let b = (val >> 16) & 0xFF;
        let sat = r.max(g).max(b) - r.min(g).min(b);
        let rgb = (r << 16) | (g << 8) | b;
        // Reject muddy gray/neutral Windows accents and use crisp Fluent Blue instead
        if sat >= 36 {
            if is_dark {
                return if is_light_rgb(rgb) { rgb } else { lighten_rgb(rgb, 0.32) };
            } else if !is_light_rgb(rgb) {
                return rgb;
            }
        }
    }
    if is_dark {
        0x60CDFF // Win11 Dark Fluent Blue
    } else {
        0x0067C0 // Win11 Light Fluent Blue
    }
}

fn lighten_rgb(rgb: u32, amt: f32) -> u32 {
    let r = ((rgb >> 16) & 0xFF) as f32;
    let g = ((rgb >> 8) & 0xFF) as f32;
    let b = (rgb & 0xFF) as f32;
    let nr = (r + (255.0 - r) * amt).round().clamp(0.0, 255.0) as u32;
    let ng = (g + (255.0 - g) * amt).round().clamp(0.0, 255.0) as u32;
    let nb = (b + (255.0 - b) * amt).round().clamp(0.0, 255.0) as u32;
    (nr << 16) | (ng << 8) | nb
}

fn detect_dark_mode() -> bool {
    let mut val: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    status.is_ok() && val == 0
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[inline]
fn scale(px: i32, dpi: i32) -> i32 {
    ((px as f32) * (dpi as f32) / 96.0).round() as i32
}

#[inline]
fn scalef(px: f32, dpi: i32) -> f32 {
    px * (dpi as f32) / 96.0
}

fn get_hwnd_dpi(hwnd: HWND) -> i32 {
    unsafe {
        let hdc = GetDC(hwnd);
        if !hdc.0.is_null() {
            let d = GetDeviceCaps(hdc, LOGPIXELSX);
            let _ = ReleaseDC(hwnd, hdc);
            if d > 0 {
                return d;
            }
        }
    }
    96
}

fn apply_dwm_chrome(hwnd: HWND, is_dark: bool) {
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );
        let dark: i32 = if is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
        let border_col = rgb_to_colorref(if is_dark { 0x454545 } else { 0xDCDCDC });
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_col as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
    }
}

fn ensure_d2d_resources(state: &mut UiState, hwnd: HWND) -> i32 {
    let dpi = get_hwnd_dpi(hwnd);
    let fsize = state.comp.font_size.clamp(13, 24);

    if state.res.is_none() {
        let d2d: Option<ID2D1Factory> =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok() };
        let dwrite: Option<IDWriteFactory> =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok() };
        if let (Some(d2d), Some(dwrite)) = (d2d, dwrite) {
            state.res = Some(D2DResources {
                d2d,
                dwrite,
                rt: None,
                brushes: None,
                main_fmt: None,
                small_fmt: None,
                preedit_fmt: None,
                bold_fmt: None,
            });
        }
    }

    let need_formats = state.cached_dpi != dpi
        || state.cached_font_size != fsize
        || state
            .res
            .as_ref()
            .is_some_and(|r| r.main_fmt.is_none() || r.small_fmt.is_none());

    if need_formats {
        if let Some(ref mut r) = state.res {
            let main_px = scalef(fsize as f32, dpi);
            let small_px = scalef((fsize.saturating_sub(4)).max(10) as f32, dpi);
            let pre_px = scalef((fsize.saturating_sub(2)).max(12) as f32, dpi);
            let toast_px = scalef(13.5, dpi);

            unsafe {
                r.main_fmt = r
                    .dwrite
                    .CreateTextFormat(
                        w!("Microsoft JhengHei UI"),
                        None,
                        DWRITE_FONT_WEIGHT_NORMAL,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        main_px,
                        w!("zh-HK"),
                    )
                    .ok();
                r.small_fmt = r
                    .dwrite
                    .CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        small_px,
                        w!("zh-HK"),
                    )
                    .ok();
                r.preedit_fmt = r
                    .dwrite
                    .CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        pre_px,
                        w!("zh-HK"),
                    )
                    .ok();
                r.bold_fmt = r
                    .dwrite
                    .CreateTextFormat(
                        w!("Segoe UI"),
                        None,
                        DWRITE_FONT_WEIGHT_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        toast_px,
                        w!("en-US"),
                    )
                    .ok();
            }
            state.cached_dpi = dpi;
            state.cached_font_size = fsize;
        }
    }
    dpi
}

fn ensure_render_target(res: &mut D2DResources, hwnd: HWND, width: u32, height: u32) -> Option<ID2D1HwndRenderTarget> {
    let w = width.max(1);
    let h = height.max(1);
    if let Some(ref rt) = res.rt {
        unsafe {
            let _ = rt.Resize(&D2D_SIZE_U { width: w, height: h });
        }
        return Some(rt.clone());
    }
    let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        ..Default::default()
    };
    let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
        hwnd,
        pixelSize: D2D_SIZE_U { width: w, height: h },
        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
    };
    let created = unsafe { res.d2d.CreateHwndRenderTarget(&rt_props, &hwnd_props).ok() };
    res.brushes = None;
    res.rt = created.clone();
    created
}

fn ensure_brushes(res: &mut D2DResources, rt: &ID2D1RenderTarget, is_dark: bool, accent_rgb: u32) -> bool {
    if let Some(ref b) = res.brushes {
        if b.is_dark == is_dark && b.accent_rgb == accent_rgb {
            return true;
        }
    }
    let divider_rgb = if is_dark { 0x3C3C3C } else { 0xE8E8E8 };
    let hover_rgb = if is_dark { 0x3A3A3A } else { 0xF0F0F0 };
    let text_rgb = if is_dark { 0xF5F5F5 } else { 0x1A1A1A };
    let muted_rgb = if is_dark { 0xA8A8A8 } else { 0x6B6B6B };
    let comment_rgb = if is_dark { 0x8E8E8E } else { 0x848484 };
    let vert_sel_bg = if is_dark { 0x353E49 } else { 0xEDF4FC };
    let horiz_sel_fg = if is_light_rgb(accent_rgb) { 0x0D1117 } else { 0xFFFFFF };
    let horiz_sel_muted = if is_light_rgb(accent_rgb) { 0x1E2630 } else { 0xE8E8E8 };

    let mk = |rgb: u32, a: f32| -> Option<ID2D1SolidColorBrush> {
        unsafe { rt.CreateSolidColorBrush(&rgb_to_d2d(rgb, a), None).ok() }
    };
    if let (
        Some(text),
        Some(muted),
        Some(comment),
        Some(accent),
        Some(divider),
        Some(hover),
        Some(vsel),
        Some(hsel_fg),
        Some(hsel_muted),
    ) = (
        mk(text_rgb, 1.0),
        mk(muted_rgb, 1.0),
        mk(comment_rgb, 1.0),
        mk(accent_rgb, 1.0),
        mk(divider_rgb, 1.0),
        mk(hover_rgb, 1.0),
        mk(vert_sel_bg, 1.0),
        mk(horiz_sel_fg, 1.0),
        mk(horiz_sel_muted, 0.9),
    ) {
        res.brushes = Some(BrushCache {
            is_dark,
            accent_rgb,
            text,
            muted,
            comment,
            accent,
            divider,
            hover,
            vsel,
            hsel_fg,
            hsel_muted,
        });
        true
    } else {
        false
    }
}

fn measure_text(dwrite: &IDWriteFactory, fmt: &IDWriteTextFormat, text: &str) -> (f32, f32) {
    if text.is_empty() {
        return (0.0, 0.0);
    }
    let w = to_wide(text);
    unsafe {
        if let Ok(layout) = dwrite.CreateTextLayout(&w, fmt, 2000.0, 200.0) {
            let mut m = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut m).is_ok() {
                return (m.widthIncludingTrailingWhitespace, m.height);
            }
        }
    }
    (0.0, 0.0)
}

fn make_layout(dwrite: &IDWriteFactory, fmt: &IDWriteTextFormat, text: &str) -> Option<IDWriteTextLayout> {
    if text.is_empty() {
        return None;
    }
    let w = to_wide(text);
    unsafe { dwrite.CreateTextLayout(&w, fmt, 2000.0, 200.0).ok() }
}

unsafe fn clamp_to_monitor(x: i32, y: i32, width: i32, height: i32, dpi: i32) -> (i32, i32) {
    let pt = POINT { x, y };
    let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
        return (x, y);
    }
    let work = mi.rcWork;
    let margin = scale(6, dpi);
    let mut cx = x;
    let mut cy = y;
    if cy + height > work.bottom - margin {
        cy = (y - height - scale(28, dpi)).max(work.top + margin);
    }
    if cx + width > work.right - margin {
        cx = (work.right - width - margin).max(work.left + margin);
    }
    if cx < work.left + margin {
        cx = work.left + margin;
    }
    if cy < work.top + margin {
        cy = work.top + margin;
    }
    (cx, cy)
}

unsafe fn send_digit_key(vk: u16) {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
    ];
    let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
}

pub fn ensure_window(hinstance: HINSTANCE) -> HWND {
    let mutex = UI_STATE.get_or_init(|| {
        crate::win_entry::dll_add_ref();
        let class_name: Vec<u16> = IME_CLASS_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassExW(&wc);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                PCWSTR(class_name.as_ptr()),
                w!("JyutIME"),
                WS_POPUP,
                0,
                0,
                220,
                40,
                HWND::default(),
                None,
                hinstance,
                None,
            )
            .unwrap_or_default()
        };
        let is_dark = detect_dark_mode();
        apply_dwm_chrome(hwnd, is_dark);
        Mutex::new(UiState {
            hwnd: hwnd.0 as isize,
            comp: CompositionState::default(),
            is_dark,
            accent_rgb: detect_accent_rgb(is_dark),
            toast_only: false,
            toast_text: String::new(),
            cached_dpi: 0,
            cached_font_size: 16,
            hit_rects: Vec::with_capacity(10),
            hover_idx: None,
            res: None,
        })
    });
    let guard = mutex.lock().unwrap();
    HWND(guard.hwnd as *mut c_void)
}

pub fn hide_window() {
    if let Some(mutex) = UI_STATE.get() {
        if let Ok(mut guard) = mutex.lock() {
            if guard.hwnd != 0 {
                guard.toast_only = false;
                guard.hover_idx = None;
                unsafe {
                    let hwnd = HWND(guard.hwnd as *mut c_void);
                    let _ = KillTimer(hwnd, TOAST_TIMER_ID);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
        }
    }
}

/// Show a sleek Windows 11 Fluent `JY` / `EN` mode badge at the live caret position.
pub fn show_mode_toast(hinstance: HINSTANCE, ascii: bool, x: i32, y: i32) {
    let hwnd = ensure_window(hinstance);
    if hwnd.0.is_null() {
        return;
    }
    let dpi = if let Some(mutex) = UI_STATE.get() {
        if let Ok(mut guard) = mutex.lock() {
            guard.toast_only = true;
            guard.toast_text = if ascii { "EN".to_string() } else { "JY".to_string() };
            guard.hit_rects.clear();
            guard.hover_idx = None;
            ensure_d2d_resources(&mut guard, hwnd)
        } else {
            return;
        }
    } else {
        return;
    };
    let w = scale(42, dpi);
    let h = scale(30, dpi);
    unsafe {
        let (cx, cy) = clamp_to_monitor(x, y, w, h, dpi);
        let _ = SetWindowPos(hwnd, None, cx, cy, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        if let Some(mutex) = UI_STATE.get() {
            if let Ok(mut guard) = mutex.lock() {
                paint_d2d(&mut guard, hwnd, w as u32, h as u32);
            }
        }
        let _ = SetTimer(hwnd, TOAST_TIMER_ID, 650, None);
    }
}

pub fn show_candidates(hinstance: HINSTANCE, comp: &CompositionState, x: i32, y: i32) {
    let show_preedit = !comp.preedit.is_empty() && !comp.is_prediction;
    if comp.page_candidates.is_empty() && !show_preedit {
        hide_window();
        return;
    }
    let hwnd = ensure_window(hinstance);
    if hwnd.0.is_null() {
        return;
    }

    let (width, height, dpi) = if let Some(mutex) = UI_STATE.get() {
        if let Ok(mut guard) = mutex.lock() {
            unsafe {
                let _ = KillTimer(hwnd, TOAST_TIMER_ID);
            }
            guard.toast_only = false;
            guard.comp = comp.clone();
            guard.hit_rects.clear();
            guard.hover_idx = None;
            let dpi = ensure_d2d_resources(&mut guard, hwnd);

            let pad_x = scalef(12.0, dpi);
            let pad_y = scalef(9.0, dpi);
            let pill_px = scalef(9.0, dpi);
            let gap = scalef(5.0, dpi);
            let is_vertical = guard.comp.candidate_layout == "vertical";
            let fsize = guard.comp.font_size.clamp(13, 24) as f32;
            let row_h = scalef(fsize + 12.0, dpi);
            let pre_area_h = if show_preedit { scalef(fsize + 14.0, dpi) } else { 0.0 };

            let mut total_w = scalef(120.0, dpi);
            let mut total_h = pad_y * 2.0 + pre_area_h;

            let mut hits: Vec<HitRect> = Vec::with_capacity(guard.comp.page_candidates.len() + 2);

            if let Some(ref r) = guard.res {
                if let (Some(ref main_fmt), Some(ref small_fmt), Some(ref pre_fmt)) =
                    (&r.main_fmt, &r.small_fmt, &r.preedit_fmt)
                {
                    let pre_w = if show_preedit {
                        pad_x * 2.0 + scalef(10.0, dpi) + measure_text(&r.dwrite, pre_fmt, &guard.comp.preedit).0 + scalef(12.0, dpi)
                    } else {
                        0.0
                    };

                    if is_vertical {
                        let mut max_w = pre_w.max(scalef(172.0, dpi));
                        let mut cy = pad_y + pre_area_h;
                        for item in &guard.comp.page_candidates {
                            let lbl = format!("{}", item.label);
                            let w_lbl = measure_text(&r.dwrite, small_fmt, &lbl).0 + scalef(7.0, dpi);
                            let w_txt = measure_text(&r.dwrite, main_fmt, &item.text).0;
                            let w_cmt = if item.comment.is_empty() {
                                0.0
                            } else {
                                scalef(6.0, dpi) + measure_text(&r.dwrite, small_fmt, &item.comment).0
                            };
                            let row_w = pad_x * 2.0 + pill_px * 2.0 + w_lbl + w_txt + w_cmt + scalef(6.0, dpi);
                            max_w = max_w.max(row_w);
                            if let Some(digit) = item.label.bytes().next() {
                                if (b'1'..=b'8').contains(&digit) {
                                    hits.push(HitRect {
                                        left: pad_x as i32,
                                        top: cy as i32,
                                        right: max_w as i32,
                                        bottom: (cy + row_h) as i32,
                                        digit_vk: digit as u16,
                                    });
                                }
                            }
                            cy += row_h + scalef(2.0, dpi);
                        }
                        if guard.comp.has_prev_page || guard.comp.has_next_page {
                            let nav_y = cy + scalef(2.0, dpi);
                            let nav_h = scalef(22.0, dpi);
                            if guard.comp.has_prev_page {
                                hits.push(HitRect {
                                    left: pad_x as i32,
                                    top: nav_y as i32,
                                    right: (pad_x + scalef(28.0, dpi)) as i32,
                                    bottom: (nav_y + nav_h) as i32,
                                    digit_vk: VK_PRIOR.0,
                                });
                            }
                            if guard.comp.has_next_page {
                                hits.push(HitRect {
                                    left: (pad_x + scalef(32.0, dpi)) as i32,
                                    top: nav_y as i32,
                                    right: (pad_x + scalef(60.0, dpi)) as i32,
                                    bottom: (nav_y + nav_h) as i32,
                                    digit_vk: VK_NEXT.0,
                                });
                            }
                            cy += nav_h + scalef(4.0, dpi);
                        }
                        for hr in &mut hits {
                            if (b'1'..=b'8').contains(&(hr.digit_vk as u8)) {
                                hr.right = (max_w - pad_x).round() as i32;
                            }
                        }
                        total_w = max_w;
                        total_h = cy + pad_y - scalef(2.0, dpi);
                    } else {
                        let mut cx = pad_x;
                        let row_y = pad_y + pre_area_h;
                        for item in &guard.comp.page_candidates {
                            let lbl = format!("{}", item.label);
                            let w_lbl = measure_text(&r.dwrite, small_fmt, &lbl).0 + scalef(5.0, dpi);
                            let w_txt = measure_text(&r.dwrite, main_fmt, &item.text).0;
                            let w_cmt = if item.comment.is_empty() {
                                0.0
                            } else {
                                scalef(5.0, dpi) + measure_text(&r.dwrite, small_fmt, &item.comment).0
                            };
                            let pill_w = pill_px * 2.0 + w_lbl + w_txt + w_cmt;
                            if let Some(digit) = item.label.bytes().next() {
                                if (b'1'..=b'8').contains(&digit) {
                                    hits.push(HitRect {
                                        left: cx.round() as i32,
                                        top: row_y.round() as i32,
                                        right: (cx + pill_w).round() as i32,
                                        bottom: (row_y + row_h).round() as i32,
                                        digit_vk: digit as u16,
                                    });
                                }
                            }
                            cx += pill_w + gap;
                        }
                        let arrow_w = scalef(20.0, dpi);
                        let page_txt = if guard.comp.total_pages > 1 {
                            format!("{}/{}", guard.comp.page_no + 1, guard.comp.total_pages)
                        } else {
                            String::new()
                        };
                        let page_w = if page_txt.is_empty() {
                            0.0
                        } else {
                            measure_text(&r.dwrite, small_fmt, &page_txt).0 + scalef(6.0, dpi)
                        };
                        if guard.comp.has_prev_page {
                            hits.push(HitRect {
                                left: cx.round() as i32,
                                top: row_y.round() as i32,
                                right: (cx + arrow_w).round() as i32,
                                bottom: (row_y + row_h).round() as i32,
                                digit_vk: VK_PRIOR.0,
                            });
                            cx += arrow_w;
                        }
                        cx += page_w;
                        if guard.comp.has_next_page {
                            hits.push(HitRect {
                                left: cx.round() as i32,
                                top: row_y.round() as i32,
                                right: (cx + arrow_w).round() as i32,
                                bottom: (row_y + row_h).round() as i32,
                                digit_vk: VK_NEXT.0,
                            });
                            cx += arrow_w;
                        }
                        total_w = (cx + pad_x - if guard.comp.has_prev_page || guard.comp.has_next_page { 0.0 } else { gap }).max(pre_w);
                        total_h = if guard.comp.page_candidates.is_empty() {
                            pad_y * 2.0 + pre_area_h
                        } else {
                            row_y + row_h + pad_y
                        };
                    }
                }
            }
            guard.hit_rects = hits;
            (
                total_w.ceil().clamp(scalef(90.0, dpi), scalef(1200.0, dpi)) as i32,
                total_h.ceil() as i32,
                dpi,
            )
        } else {
            return;
        }
    } else {
        return;
    };

    unsafe {
        let (cx, cy) = clamp_to_monitor(x, y, width, height, dpi);
        let _ = SetWindowPos(hwnd, None, cx, cy, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        if let Some(mutex) = UI_STATE.get() {
            if let Ok(mut guard) = mutex.lock() {
                paint_d2d(&mut guard, hwnd, width as u32, height as u32);
            }
        }
    }
}

fn paint_d2d(state: &mut UiState, hwnd: HWND, width: u32, height: u32) {
    let dpi = ensure_d2d_resources(state, hwnd);
    let is_dark = state.is_dark;
    let accent_rgb = state.accent_rgb;
    let toast_only = state.toast_only;
    let toast_text = state.toast_text.clone();
    let comp = state.comp.clone();
    let hover_idx = state.hover_idx;

    let Some(ref mut res) = state.res else {
        return;
    };
    let Some(hwnd_rt) = ensure_render_target(res, hwnd, width, height) else {
        return;
    };
    let Ok(rt) = hwnd_rt.cast::<ID2D1RenderTarget>() else {
        return;
    };
    if !ensure_brushes(res, &rt, is_dark, accent_rgb) {
        return;
    }
    let Some(ref brushes) = res.brushes else {
        return;
    };

    let bg_rgb = if is_dark { 0x2B2B2B } else { 0xFCFCFC };

    unsafe {
        rt.BeginDraw();
        rt.Clear(Some(&rgb_to_d2d(bg_rgb, 1.0)));

        let b_text = &brushes.text;
        let b_muted = &brushes.muted;
        let b_comment = &brushes.comment;
        let b_accent = &brushes.accent;
        let b_divider = &brushes.divider;
        let b_hover = &brushes.hover;
        let b_vsel = &brushes.vsel;
        let b_hsel_fg = &brushes.hsel_fg;
        let b_hsel_muted = &brushes.hsel_muted;

        if toast_only {
            if let Some(ref fmt) = res.bold_fmt {
                let (tw, th) = measure_text(&res.dwrite, fmt, &toast_text);
                if let Some(layout) = make_layout(&res.dwrite, fmt, &toast_text) {
                    let tx = ((width as f32) - tw) * 0.5;
                    let ty = ((height as f32) - th) * 0.5;
                    let b = if toast_text == "JY" { b_accent } else { b_text };
                    rt.DrawTextLayout(
                        D2D_POINT_2F { x: tx, y: ty },
                        &layout,
                        b,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                }
            }
        } else if let (Some(ref main_fmt), Some(ref small_fmt), Some(ref pre_fmt)) =
            (&res.main_fmt, &res.small_fmt, &res.preedit_fmt)
        {
            let pad_x = scalef(12.0, dpi);
            let pad_y = scalef(9.0, dpi);
            let pill_px = scalef(9.0, dpi);
            let gap = scalef(5.0, dpi);
            let is_vertical = comp.candidate_layout == "vertical";
            let fsize = comp.font_size.clamp(13, 24) as f32;
            let row_h = scalef(fsize + 12.0, dpi);
            let show_preedit = !comp.preedit.is_empty() && !comp.is_prediction;
            let pre_area_h = if show_preedit { scalef(fsize + 14.0, dpi) } else { 0.0 };

            if show_preedit {
                let (_, ph) = measure_text(&res.dwrite, pre_fmt, &comp.preedit);
                let py = pad_y + ((pre_area_h - scalef(6.0, dpi) - ph) * 0.5).max(0.0);
                // Crisp WinUI 3 accent indicator pill + high-contrast preedit text
                let ind_h = scalef(12.0, dpi);
                let ind_y = py + (ph - ind_h) * 0.5;
                let ind = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: pad_x,
                        top: ind_y,
                        right: pad_x + scalef(3.0, dpi),
                        bottom: ind_y + ind_h,
                    },
                    radiusX: scalef(1.5, dpi),
                    radiusY: scalef(1.5, dpi),
                };
                rt.FillRoundedRectangle(&ind, b_accent);
                if let Some(layout) = make_layout(&res.dwrite, pre_fmt, &comp.preedit) {
                    rt.DrawTextLayout(
                        D2D_POINT_2F { x: pad_x + scalef(8.0, dpi), y: py },
                        &layout,
                        b_text,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                }
                let div_y = pad_y + pre_area_h - scalef(4.0, dpi);
                rt.DrawLine(
                    D2D_POINT_2F { x: pad_x, y: div_y },
                    D2D_POINT_2F { x: (width as f32) - pad_x, y: div_y },
                    b_divider,
                    scalef(1.0, dpi),
                    None,
                );
            }

            if is_vertical {
                let mut cy = pad_y + pre_area_h;
                let row_w = (width as f32) - pad_x * 2.0;
                for (idx, item) in comp.page_candidates.iter().enumerate() {
                    let is_sel = idx == comp.highlighted_index;
                    let is_hov = hover_idx == Some(idx);
                    if is_sel || is_hov {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: pad_x,
                                top: cy,
                                right: pad_x + row_w,
                                bottom: cy + row_h,
                            },
                            radiusX: scalef(6.0, dpi),
                            radiusY: scalef(6.0, dpi),
                        };
                        rt.FillRoundedRectangle(&rr, if is_sel { b_vsel } else { b_hover });
                    }
                    if is_sel {
                        let bar_h = row_h * 0.56;
                        let bar_y = cy + (row_h - bar_h) * 0.5;
                        let bar = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: pad_x + scalef(2.0, dpi),
                                top: bar_y,
                                right: pad_x + scalef(5.0, dpi),
                                bottom: bar_y + bar_h,
                            },
                            radiusX: scalef(1.5, dpi),
                            radiusY: scalef(1.5, dpi),
                        };
                        rt.FillRoundedRectangle(&bar, b_accent);
                    }

                    let mut tx = pad_x + pill_px + scalef(2.0, dpi);
                    let lbl = format!("{}", item.label);
                    let (lw, lh) = measure_text(&res.dwrite, small_fmt, &lbl);
                    if let Some(l_lay) = make_layout(&res.dwrite, small_fmt, &lbl) {
                        rt.DrawTextLayout(
                            D2D_POINT_2F { x: tx, y: cy + (row_h - lh) * 0.5 },
                            &l_lay,
                            if is_sel { b_accent } else { b_muted },
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                    tx += lw + scalef(7.0, dpi);

                    let (tw, th) = measure_text(&res.dwrite, main_fmt, &item.text);
                    if let Some(t_lay) = make_layout(&res.dwrite, main_fmt, &item.text) {
                        rt.DrawTextLayout(
                            D2D_POINT_2F { x: tx, y: cy + (row_h - th) * 0.5 },
                            &t_lay,
                            b_text,
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                    tx += tw;

                    if !item.comment.is_empty() {
                        tx += scalef(6.0, dpi);
                        let (_, ch) = measure_text(&res.dwrite, small_fmt, &item.comment);
                        if let Some(c_lay) = make_layout(&res.dwrite, small_fmt, &item.comment) {
                            rt.DrawTextLayout(
                                D2D_POINT_2F { x: tx, y: cy + (row_h - ch) * 0.5 },
                                &c_lay,
                                b_comment,
                                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                            );
                        }
                    }
                    cy += row_h + scalef(2.0, dpi);
                }

                if comp.has_prev_page || comp.has_next_page {
                    let nav_y = cy + scalef(2.0, dpi);
                    let nav_h = scalef(22.0, dpi);
                    let nav_w = scalef(28.0, dpi);
                    let c_idx = comp.page_candidates.len();
                    if comp.has_prev_page {
                        if hover_idx == Some(c_idx) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: pad_x, top: nav_y, right: pad_x + nav_w, bottom: nav_y + nav_h },
                                radiusX: scalef(4.0, dpi),
                                radiusY: scalef(4.0, dpi),
                            };
                            rt.FillRoundedRectangle(&rr, b_hover);
                        }
                        let (aw, ah) = measure_text(&res.dwrite, small_fmt, "‹");
                        if let Some(al) = make_layout(&res.dwrite, small_fmt, "‹") {
                            rt.DrawTextLayout(
                                D2D_POINT_2F { x: pad_x + (nav_w - aw) * 0.5, y: nav_y + (nav_h - ah) * 0.5 },
                                &al,
                                b_muted,
                                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                            );
                        }
                    }
                    if comp.has_next_page {
                        let nx = pad_x + scalef(32.0, dpi);
                        let n_idx = c_idx + usize::from(comp.has_prev_page);
                        if hover_idx == Some(n_idx) {
                            let rr = D2D1_ROUNDED_RECT {
                                rect: D2D_RECT_F { left: nx, top: nav_y, right: nx + nav_w, bottom: nav_y + nav_h },
                                radiusX: scalef(4.0, dpi),
                                radiusY: scalef(4.0, dpi),
                            };
                            rt.FillRoundedRectangle(&rr, b_hover);
                        }
                        let (aw, ah) = measure_text(&res.dwrite, small_fmt, "›");
                        if let Some(al) = make_layout(&res.dwrite, small_fmt, "›") {
                            rt.DrawTextLayout(
                                D2D_POINT_2F { x: nx + (nav_w - aw) * 0.5, y: nav_y + (nav_h - ah) * 0.5 },
                                &al,
                                b_muted,
                                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                            );
                        }
                    }
                }
            } else {
                let mut cx = pad_x;
                let row_y = pad_y + pre_area_h;
                for (idx, item) in comp.page_candidates.iter().enumerate() {
                    let is_sel = idx == comp.highlighted_index;
                    let is_hov = hover_idx == Some(idx);
                    let lbl = format!("{}", item.label);
                    let (lw, lh) = measure_text(&res.dwrite, small_fmt, &lbl);
                    let (tw, th) = measure_text(&res.dwrite, main_fmt, &item.text);
                    let (cw, ch) = if item.comment.is_empty() {
                        (0.0, 0.0)
                    } else {
                        measure_text(&res.dwrite, small_fmt, &item.comment)
                    };
                    let c_gap = if item.comment.is_empty() { 0.0 } else { scalef(5.0, dpi) };
                    let pill_w = pill_px * 2.0 + lw + scalef(5.0, dpi) + tw + c_gap + cw;

                    if is_sel || is_hov {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: cx,
                                top: row_y,
                                right: cx + pill_w,
                                bottom: row_y + row_h,
                            },
                            radiusX: scalef(6.0, dpi),
                            radiusY: scalef(6.0, dpi),
                        };
                        rt.FillRoundedRectangle(&rr, if is_sel { b_accent } else { b_hover });
                    }

                    let mut tx = cx + pill_px;
                    if let Some(l_lay) = make_layout(&res.dwrite, small_fmt, &lbl) {
                        rt.DrawTextLayout(
                            D2D_POINT_2F { x: tx, y: row_y + (row_h - lh) * 0.5 },
                            &l_lay,
                            if is_sel { b_hsel_muted } else { b_muted },
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                    tx += lw + scalef(5.0, dpi);

                    if let Some(t_lay) = make_layout(&res.dwrite, main_fmt, &item.text) {
                        rt.DrawTextLayout(
                            D2D_POINT_2F { x: tx, y: row_y + (row_h - th) * 0.5 },
                            &t_lay,
                            if is_sel { b_hsel_fg } else { b_text },
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                    tx += tw;

                    if !item.comment.is_empty() {
                        tx += c_gap;
                        if let Some(c_lay) = make_layout(&res.dwrite, small_fmt, &item.comment) {
                            rt.DrawTextLayout(
                                D2D_POINT_2F { x: tx, y: row_y + (row_h - ch) * 0.5 },
                                &c_lay,
                                if is_sel { b_hsel_muted } else { b_comment },
                                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                            );
                        }
                    }

                    cx += pill_w + gap;
                }

                let arrow_w = scalef(20.0, dpi);
                let c_idx = comp.page_candidates.len();
                let page_txt = if comp.total_pages > 1 {
                    format!("{}/{}", comp.page_no + 1, comp.total_pages)
                } else {
                    String::new()
                };
                let page_w = if page_txt.is_empty() {
                    0.0
                } else {
                    measure_text(&res.dwrite, small_fmt, &page_txt).0 + scalef(6.0, dpi)
                };
                if comp.has_prev_page {
                    if hover_idx == Some(c_idx) {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: cx, top: row_y, right: cx + arrow_w, bottom: row_y + row_h },
                            radiusX: scalef(5.0, dpi),
                            radiusY: scalef(5.0, dpi),
                        };
                        rt.FillRoundedRectangle(&rr, b_hover);
                    }
                    let (aw, ah) = measure_text(&res.dwrite, small_fmt, "‹");
                    if let Some(al) = make_layout(&res.dwrite, small_fmt, "‹") {
                        rt.DrawTextLayout(
                            D2D_POINT_2F { x: cx + (arrow_w - aw) * 0.5, y: row_y + (row_h - ah) * 0.5 },
                            &al,
                            b_muted,
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                    cx += arrow_w;
                }
                if !page_txt.is_empty() {
                    let (pw, ph) = measure_text(&res.dwrite, small_fmt, &page_txt);
                    if let Some(pl) = make_layout(&res.dwrite, small_fmt, &page_txt) {
                        rt.DrawTextLayout(
                            D2D_POINT_2F { x: cx + (page_w - pw) * 0.5, y: row_y + (row_h - ph) * 0.5 },
                            &pl,
                            b_muted,
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                    cx += page_w;
                }
                if comp.has_next_page {
                    let n_idx = c_idx + usize::from(comp.has_prev_page);
                    if hover_idx == Some(n_idx) {
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: cx, top: row_y, right: cx + arrow_w, bottom: row_y + row_h },
                            radiusX: scalef(5.0, dpi),
                            radiusY: scalef(5.0, dpi),
                        };
                        rt.FillRoundedRectangle(&rr, b_hover);
                    }
                    let (aw, ah) = measure_text(&res.dwrite, small_fmt, "›");
                    if let Some(al) = make_layout(&res.dwrite, small_fmt, "›") {
                        rt.DrawTextLayout(
                            D2D_POINT_2F { x: cx + (arrow_w - aw) * 0.5, y: row_y + (row_h - ah) * 0.5 },
                            &al,
                            b_muted,
                            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                        );
                    }
                }
            }
        }

        if let Err(e) = rt.EndDraw(None, None) {
            if e.code().0 == D2DERR_RECREATE_TARGET_HR {
                res.brushes = None;
                res.rt = None;
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const WM_PAINT: u32 = 0x000F;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const WM_MOUSEACTIVATE: u32 = 0x0021;
    const WM_TIMER: u32 = 0x0113;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const MA_NOACTIVATE: isize = 3;

    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE);
    }

    if msg == WM_SETTINGCHANGE {
        if let Some(mutex) = UI_STATE.get() {
            if let Ok(mut guard) = mutex.lock() {
                guard.is_dark = detect_dark_mode();
                guard.accent_rgb = detect_accent_rgb(guard.is_dark);
                apply_dwm_chrome(hwnd, guard.is_dark);
            }
        }
        return LRESULT(0);
    }

    if msg == WM_TIMER && wparam.0 == TOAST_TIMER_ID {
        let _ = KillTimer(hwnd, TOAST_TIMER_ID);
        let _ = ShowWindow(hwnd, SW_HIDE);
        return LRESULT(0);
    }

    if msg == WM_MOUSEWHEEL {
        let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
        if delta < 0 {
            send_digit_key(VK_NEXT.0);
        } else if delta > 0 {
            send_digit_key(VK_PRIOR.0);
        }
        return LRESULT(0);
    }

    if msg == WM_MOUSEMOVE {
        let mx = (lparam.0 & 0xFFFF) as i16 as i32;
        let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
        let mut tme = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        let _ = TrackMouseEvent(&mut tme);
        if let Some(mutex) = UI_STATE.get() {
            if let Ok(mut guard) = mutex.lock() {
                if !guard.toast_only {
                    let new_hov = guard
                        .hit_rects
                        .iter()
                        .position(|r| mx >= r.left && mx <= r.right && my >= r.top && my <= r.bottom);
                    if new_hov != guard.hover_idx {
                        guard.hover_idx = new_hov;
                        let mut rc = RECT::default();
                        let _ = GetClientRect(hwnd, &mut rc);
                        paint_d2d(&mut guard, hwnd, rc.right.max(1) as u32, rc.bottom.max(1) as u32);
                    }
                }
            }
        }
        return LRESULT(0);
    }

    if msg == WM_MOUSELEAVE {
        if let Some(mutex) = UI_STATE.get() {
            if let Ok(mut guard) = mutex.lock() {
                if guard.hover_idx.is_some() {
                    guard.hover_idx = None;
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    paint_d2d(&mut guard, hwnd, rc.right.max(1) as u32, rc.bottom.max(1) as u32);
                }
            }
        }
        return LRESULT(0);
    }

    if msg == WM_LBUTTONDOWN {
        let click_x = (lparam.0 & 0xFFFF) as i16 as i32;
        let click_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
        let target_vk = UI_STATE.get().and_then(|m| {
            let guard = m.lock().ok()?;
            guard
                .hit_rects
                .iter()
                .find(|r| click_x >= r.left && click_x <= r.right && click_y >= r.top && click_y <= r.bottom)
                .map(|r| r.digit_vk)
        });
        if let Some(vk) = target_vk {
            send_digit_key(vk);
        }
        return LRESULT(0);
    }

    if msg == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let _ = BeginPaint(hwnd, &mut ps);
        if let Some(mutex) = UI_STATE.get() {
            if let Ok(mut guard) = mutex.lock() {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                paint_d2d(&mut guard, hwnd, rc.right.max(1) as u32, rc.bottom.max(1) as u32);
            }
        }
        let _ = EndPaint(hwnd, &mut ps);
        let _ = ValidateRect(hwnd, None);
        return LRESULT(0);
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}
