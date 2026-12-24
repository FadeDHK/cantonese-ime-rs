//! Native Windows 11 Fluent 2 candidate & mode-toast window rendered via Direct2D + DirectWrite + DWM.
//!
//! Architecture & performance notes:
//! - Thread-local STA `UiState` (each TSF UI thread owns its own `ID2D1Factory`, HWND, and render target;
//!   eliminates cross-thread Direct2D UB and cleanly calls `DestroyWindow` + `dll_release()` on `Deactivate`).
//! - Single-pass `CachedFrame` builds every `IDWriteTextLayout` once per update and reuses it on
//!   hover, leave, and repaint (3x fewer DirectWrite COM allocations per keystroke).
//! - `ValidateRect` after direct paint eliminates duplicate `WM_PAINT` double-rendering.
//! - `rt.GetPixelSize()` guard avoids redundant DXGI back-buffer resize on same-size updates.
//! - `D2D1_PRESENT_OPTIONS_IMMEDIATELY` avoids VSync blocking on the host app's typing thread.
//! - Direct `WM_APP_UI_SELECT` / `WM_APP_UI_PAGE` dispatch replaces synthetic `SendInput`
//!   so clicking calculator/URL/version candidates never appends literal digits.

use crate::guids::IME_CLASS_NAME;
use ime_core::CompositionState;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_IMMEDIATELY, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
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
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, KillTimer, PostMessageW,
    RegisterClassExW, SetTimer, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

#[derive(Clone, Copy)]
enum HitAction {
    Select(usize),
    PrevPage,
    NextPage,
}

struct HitRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    action: HitAction,
}

struct MeasuredLayout {
    layout: IDWriteTextLayout,
    width: f32,
    height: f32,
}

struct CachedItem {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    selected: bool,
    lbl: Option<MeasuredLayout>,
    txt: Option<MeasuredLayout>,
    cmt: Option<MeasuredLayout>,
    lbl_x: f32,
    txt_x: f32,
    cmt_x: f32,
}

struct CachedArrow {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hit_idx: usize,
    glyph: Option<MeasuredLayout>,
}

struct CachedFrame {
    width: u32,
    height: u32,
    dpi: i32,
    is_vertical: bool,
    pad_x: f32,
    preedit: Option<MeasuredLayout>,
    preedit_y: f32,
    div_y: f32,
    items: Vec<CachedItem>,
    prev_arrow: Option<CachedArrow>,
    next_arrow: Option<CachedArrow>,
    page_text: Option<(f32, f32, f32, MeasuredLayout)>, // (x, y, box_w, layout)
    toast: Option<(bool, MeasuredLayout)>,             // (is_jy, layout)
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
    service_ptr: usize,
    visible: bool,
    toast_only: bool,
    is_dark: bool,
    accent_rgb: u32,
    cached_dpi: i32,
    cached_font_size: u16,
    hit_rects: Vec<HitRect>,
    hover_idx: Option<usize>,
    res: Option<D2DResources>,
    frame: Option<CachedFrame>,
}

thread_local! {
    static UI_STATE: RefCell<Option<UiState>> = const { RefCell::new(None) };
}

const TOAST_TIMER_ID: usize = 1;
const D2DERR_RECREATE_TARGET_HR: i32 = 0x8899_000Cu32 as i32;
const WM_APP_UI_SELECT: u32 = 0x8000 + 101;
const WM_APP_UI_PAGE: u32 = 0x8000 + 102;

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

fn lighten_rgb(rgb: u32, amt: f32) -> u32 {
    let r = ((rgb >> 16) & 0xFF) as f32;
    let g = ((rgb >> 8) & 0xFF) as f32;
    let b = (rgb & 0xFF) as f32;
    let nr = (r + (255.0 - r) * amt).round().clamp(0.0, 255.0) as u32;
    let ng = (g + (255.0 - g) * amt).round().clamp(0.0, 255.0) as u32;
    let nb = (b + (255.0 - b) * amt).round().clamp(0.0, 255.0) as u32;
    (nr << 16) | (ng << 8) | nb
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
        if sat >= 36 {
            if is_dark {
                return if is_light_rgb(rgb) {
                    rgb
                } else {
                    lighten_rgb(rgb, 0.32)
                };
            } else if !is_light_rgb(rgb) {
                return rgb;
            }
        }
    }
    if is_dark {
        0x60CDFF
    } else {
        0x0067C0
    }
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

fn ensure_d2d_resources(state: &mut UiState, hwnd: HWND, font_size: u16) -> i32 {
    let dpi = get_hwnd_dpi(hwnd);
    let fsize = font_size.clamp(13, 24);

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

fn ensure_render_target(
    res: &mut D2DResources,
    hwnd: HWND,
    width: u32,
    height: u32,
) -> Option<ID2D1HwndRenderTarget> {
    let w = width.max(1);
    let h = height.max(1);
    if let Some(ref rt) = res.rt {
        unsafe {
            let cur = rt.GetPixelSize();
            if cur.width != w || cur.height != h {
                let _ = rt.Resize(&D2D_SIZE_U {
                    width: w,
                    height: h,
                });
            }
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
        pixelSize: D2D_SIZE_U {
            width: w,
            height: h,
        },
        presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
    };
    let created = unsafe { res.d2d.CreateHwndRenderTarget(&rt_props, &hwnd_props).ok() };
    res.brushes = None;
    res.rt = created.clone();
    created
}

fn ensure_brushes(
    res: &mut D2DResources,
    rt: &ID2D1RenderTarget,
    is_dark: bool,
    accent_rgb: u32,
) -> bool {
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
    let horiz_sel_fg = if is_light_rgb(accent_rgb) {
        0x0D1117
    } else {
        0xFFFFFF
    };
    let horiz_sel_muted = if is_light_rgb(accent_rgb) {
        0x1E2630
    } else {
        0xE8E8E8
    };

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

fn build_layout(
    dwrite: &IDWriteFactory,
    fmt: &IDWriteTextFormat,
    text: &str,
) -> Option<MeasuredLayout> {
    if text.is_empty() {
        return None;
    }
    let w = to_wide(text);
    unsafe {
        let layout = dwrite.CreateTextLayout(&w, fmt, 2000.0, 200.0).ok()?;
        let mut m = DWRITE_TEXT_METRICS::default();
        let (width, height) = if layout.GetMetrics(&mut m).is_ok() {
            (m.widthIncludingTrailingWhitespace, m.height)
        } else {
            (0.0, 0.0)
        };
        Some(MeasuredLayout {
            layout,
            width,
            height,
        })
    }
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

pub fn set_service_ptr(ptr: usize) {
    UI_STATE.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(ref mut st) = *slot {
                st.service_ptr = ptr;
            }
        }
    });
}

pub fn is_candidate_visible() -> bool {
    UI_STATE.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|s| s.as_ref().map(|st| st.visible && !st.toast_only))
            .unwrap_or(false)
    })
}

pub fn ensure_window(hinstance: HINSTANCE) -> HWND {
    UI_STATE.with(|cell| {
        if let Ok(slot) = cell.try_borrow() {
            if let Some(ref st) = *slot {
                return HWND(st.hwnd as *mut c_void);
            }
        }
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
        let state = UiState {
            hwnd: hwnd.0 as isize,
            service_ptr: 0,
            visible: false,
            toast_only: false,
            is_dark,
            accent_rgb: detect_accent_rgb(is_dark),
            cached_dpi: 0,
            cached_font_size: 16,
            hit_rects: Vec::with_capacity(10),
            hover_idx: None,
            res: None,
            frame: None,
        };
        if let Ok(mut slot) = cell.try_borrow_mut() {
            *slot = Some(state);
        }
        hwnd
    })
}

pub fn destroy_window() {
    let old = UI_STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut s| s.take()));
    if let Some(mut st) = old {
        st.service_ptr = 0;
        st.frame = None;
        st.res = None;
        if st.hwnd != 0 {
            unsafe {
                let hwnd = HWND(st.hwnd as *mut c_void);
                let _ = KillTimer(hwnd, TOAST_TIMER_ID);
                let _ = DestroyWindow(hwnd);
            }
        }
        crate::win_entry::dll_release();
    }
}

pub fn hide_window() {
    UI_STATE.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(ref mut st) = *slot {
                if !st.visible {
                    return;
                }
                st.visible = false;
                st.toast_only = false;
                st.hover_idx = None;
                if st.hwnd != 0 {
                    unsafe {
                        let hwnd = HWND(st.hwnd as *mut c_void);
                        let _ = KillTimer(hwnd, TOAST_TIMER_ID);
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                }
            }
        }
    });
}

/// Show a sleek Windows 11 Fluent `JY` / `EN` mode badge at the live caret position.
pub fn show_mode_toast(hinstance: HINSTANCE, ascii: bool, x: i32, y: i32) {
    let hwnd = ensure_window(hinstance);
    if hwnd.0.is_null() {
        return;
    }
    let Some((w, h, dpi)) = UI_STATE.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return None;
        };
        let st = slot.as_mut()?;
        st.toast_only = true;
        st.hit_rects.clear();
        st.hover_idx = None;
        let dpi = ensure_d2d_resources(st, hwnd, st.cached_font_size);
        let w = scale(42, dpi) as u32;
        let h = scale(30, dpi) as u32;
        let label = if ascii { "EN" } else { "JY" };
        let toast_layout = st
            .res
            .as_ref()
            .and_then(|r| r.bold_fmt.as_ref().and_then(|fmt| build_layout(&r.dwrite, fmt, label)));
        st.frame = toast_layout.map(|lay| CachedFrame {
            width: w,
            height: h,
            dpi,
            is_vertical: false,
            pad_x: 0.0,
            preedit: None,
            preedit_y: 0.0,
            div_y: 0.0,
            items: Vec::new(),
            prev_arrow: None,
            next_arrow: None,
            page_text: None,
            toast: Some((!ascii, lay)),
        });
        Some((w as i32, h as i32, dpi))
    }) else {
        return;
    };
    unsafe {
        let (cx, cy) = clamp_to_monitor(x, y, w, h, dpi);
        let _ = SetWindowPos(hwnd, None, cx, cy, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    st.visible = true;
                    paint_cached(st, hwnd);
                }
            }
        });
        let _ = ValidateRect(hwnd, None);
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

    let Some((width, height, dpi)) = UI_STATE.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return None;
        };
        let st = slot.as_mut()?;
        unsafe {
            let _ = KillTimer(hwnd, TOAST_TIMER_ID);
        }
        st.toast_only = false;
        st.hit_rects.clear();
        st.hover_idx = None;
        let dpi = ensure_d2d_resources(st, hwnd, comp.font_size);

        let pad_x = scalef(12.0, dpi);
        let pad_y = scalef(9.0, dpi);
        let pill_px = scalef(9.0, dpi);
        let gap = scalef(5.0, dpi);
        let is_vertical = comp.candidate_layout == "vertical";
        let fsize = comp.font_size.clamp(13, 24) as f32;
        let row_h = scalef(fsize + 12.0, dpi);
        let pre_area_h = if show_preedit {
            scalef(fsize + 14.0, dpi)
        } else {
            0.0
        };

        let mut total_w = scalef(120.0, dpi);
        let mut total_h = pad_y * 2.0 + pre_area_h;
        let mut hits: Vec<HitRect> = Vec::with_capacity(comp.page_candidates.len() + 2);
        let mut items: Vec<CachedItem> = Vec::with_capacity(comp.page_candidates.len());
        let mut pre_lay: Option<MeasuredLayout> = None;
        let mut pre_y = 0.0;
        let mut div_y = 0.0;
        let mut prev_arrow: Option<CachedArrow> = None;
        let mut next_arrow: Option<CachedArrow> = None;
        let mut page_text: Option<(f32, f32, f32, MeasuredLayout)> = None;

        if let Some(ref r) = st.res {
            if let (Some(ref main_fmt), Some(ref small_fmt), Some(ref pre_fmt)) =
                (&r.main_fmt, &r.small_fmt, &r.preedit_fmt)
            {
                let pre_w = if show_preedit {
                    let lay = build_layout(&r.dwrite, pre_fmt, &comp.preedit);
                    let (pw, ph) = lay
                        .as_ref()
                        .map(|m| (m.width, m.height))
                        .unwrap_or((0.0, 0.0));
                    pre_y = pad_y + ((pre_area_h - scalef(6.0, dpi) - ph) * 0.5).max(0.0);
                    div_y = pad_y + pre_area_h - scalef(4.0, dpi);
                    pre_lay = lay;
                    pad_x * 2.0 + scalef(10.0, dpi) + pw + scalef(12.0, dpi)
                } else {
                    0.0
                };

                if is_vertical {
                    let mut max_w = pre_w.max(scalef(172.0, dpi));
                    let mut cy = pad_y + pre_area_h;
                    for (idx, item) in comp.page_candidates.iter().enumerate() {
                        let lbl = build_layout(&r.dwrite, small_fmt, &item.label);
                        let txt = build_layout(&r.dwrite, main_fmt, &item.text);
                        let cmt = if item.comment.is_empty() {
                            None
                        } else {
                            build_layout(&r.dwrite, small_fmt, &item.comment)
                        };
                        let w_lbl = lbl.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let w_txt = txt.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let w_cmt = cmt
                            .as_ref()
                            .map(|m| scalef(6.0, dpi) + m.width)
                            .unwrap_or(0.0);
                        let row_w = pad_x * 2.0
                            + pill_px * 2.0
                            + w_lbl
                            + scalef(7.0, dpi)
                            + w_txt
                            + w_cmt
                            + scalef(6.0, dpi);
                        max_w = max_w.max(row_w);

                        let lbl_x = pad_x + pill_px + scalef(2.0, dpi);
                        let txt_x = lbl_x + w_lbl + scalef(7.0, dpi);
                        let cmt_x = txt_x + w_txt + scalef(6.0, dpi);
                        items.push(CachedItem {
                            x: pad_x,
                            y: cy,
                            w: 0.0, // filled with final inner width below
                            h: row_h,
                            selected: idx == comp.highlighted_index,
                            lbl,
                            txt,
                            cmt,
                            lbl_x,
                            txt_x,
                            cmt_x,
                        });
                        hits.push(HitRect {
                            left: pad_x as i32,
                            top: cy as i32,
                            right: max_w as i32,
                            bottom: (cy + row_h) as i32,
                            action: HitAction::Select(idx),
                        });
                        cy += row_h + scalef(2.0, dpi);
                    }
                    if comp.has_prev_page || comp.has_next_page {
                        let nav_y = cy + scalef(2.0, dpi);
                        let nav_h = scalef(22.0, dpi);
                        let nav_w = scalef(28.0, dpi);
                        if comp.has_prev_page {
                            let hit_idx = hits.len();
                            hits.push(HitRect {
                                left: pad_x as i32,
                                top: nav_y as i32,
                                right: (pad_x + nav_w) as i32,
                                bottom: (nav_y + nav_h) as i32,
                                action: HitAction::PrevPage,
                            });
                            prev_arrow = Some(CachedArrow {
                                x: pad_x,
                                y: nav_y,
                                w: nav_w,
                                h: nav_h,
                                hit_idx,
                                glyph: build_layout(&r.dwrite, small_fmt, "‹"),
                            });
                        }
                        if comp.has_next_page {
                            let nx = pad_x + scalef(32.0, dpi);
                            let hit_idx = hits.len();
                            hits.push(HitRect {
                                left: nx as i32,
                                top: nav_y as i32,
                                right: (nx + nav_w) as i32,
                                bottom: (nav_y + nav_h) as i32,
                                action: HitAction::NextPage,
                            });
                            next_arrow = Some(CachedArrow {
                                x: nx,
                                y: nav_y,
                                w: nav_w,
                                h: nav_h,
                                hit_idx,
                                glyph: build_layout(&r.dwrite, small_fmt, "›"),
                            });
                        }
                        cy += nav_h + scalef(4.0, dpi);
                    }
                    let final_w = max_w.ceil().clamp(scalef(90.0, dpi), scalef(1200.0, dpi));
                    let inner_w = final_w - pad_x * 2.0;
                    for it in &mut items {
                        it.w = inner_w;
                    }
                    for hr in &mut hits {
                        if matches!(hr.action, HitAction::Select(_)) {
                            hr.right = (final_w - pad_x).round() as i32;
                        }
                    }
                    total_w = final_w;
                    total_h = cy + pad_y - scalef(2.0, dpi);
                } else {
                    let mut cx = pad_x;
                    let row_y = pad_y + pre_area_h;
                    for (idx, item) in comp.page_candidates.iter().enumerate() {
                        let lbl = build_layout(&r.dwrite, small_fmt, &item.label);
                        let txt = build_layout(&r.dwrite, main_fmt, &item.text);
                        let cmt = if item.comment.is_empty() {
                            None
                        } else {
                            build_layout(&r.dwrite, small_fmt, &item.comment)
                        };
                        let w_lbl = lbl.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let w_txt = txt.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let c_gap = if cmt.is_some() {
                            scalef(5.0, dpi)
                        } else {
                            0.0
                        };
                        let w_cmt = cmt.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let pill_w =
                            pill_px * 2.0 + w_lbl + scalef(5.0, dpi) + w_txt + c_gap + w_cmt;
                        let lbl_x = cx + pill_px;
                        let txt_x = lbl_x + w_lbl + scalef(5.0, dpi);
                        let cmt_x = txt_x + w_txt + c_gap;
                        items.push(CachedItem {
                            x: cx,
                            y: row_y,
                            w: pill_w,
                            h: row_h,
                            selected: idx == comp.highlighted_index,
                            lbl,
                            txt,
                            cmt,
                            lbl_x,
                            txt_x,
                            cmt_x,
                        });
                        hits.push(HitRect {
                            left: cx.round() as i32,
                            top: row_y.round() as i32,
                            right: (cx + pill_w).round() as i32,
                            bottom: (row_y + row_h).round() as i32,
                            action: HitAction::Select(idx),
                        });
                        cx += pill_w + gap;
                    }
                    let arrow_w = scalef(20.0, dpi);
                    let page_lay = if comp.total_pages > 1 {
                        let s = format!("{}/{}", comp.page_no + 1, comp.total_pages);
                        build_layout(&r.dwrite, small_fmt, &s)
                    } else {
                        None
                    };
                    let page_w = page_lay
                        .as_ref()
                        .map(|m| m.width + scalef(6.0, dpi))
                        .unwrap_or(0.0);
                    if comp.has_prev_page {
                        let hit_idx = hits.len();
                        hits.push(HitRect {
                            left: cx.round() as i32,
                            top: row_y.round() as i32,
                            right: (cx + arrow_w).round() as i32,
                            bottom: (row_y + row_h).round() as i32,
                            action: HitAction::PrevPage,
                        });
                        prev_arrow = Some(CachedArrow {
                            x: cx,
                            y: row_y,
                            w: arrow_w,
                            h: row_h,
                            hit_idx,
                            glyph: build_layout(&r.dwrite, small_fmt, "‹"),
                        });
                        cx += arrow_w;
                    }
                    if let Some(pl) = page_lay {
                        page_text = Some((cx, row_y + (row_h - pl.height) * 0.5, page_w, pl));
                        cx += page_w;
                    }
                    if comp.has_next_page {
                        let hit_idx = hits.len();
                        hits.push(HitRect {
                            left: cx.round() as i32,
                            top: row_y.round() as i32,
                            right: (cx + arrow_w).round() as i32,
                            bottom: (row_y + row_h).round() as i32,
                            action: HitAction::NextPage,
                        });
                        next_arrow = Some(CachedArrow {
                            x: cx,
                            y: row_y,
                            w: arrow_w,
                            h: row_h,
                            hit_idx,
                            glyph: build_layout(&r.dwrite, small_fmt, "›"),
                        });
                        cx += arrow_w;
                    }
                    total_w = (cx + pad_x
                        - if comp.has_prev_page || comp.has_next_page {
                            0.0
                        } else {
                            gap
                        })
                    .max(pre_w);
                    total_h = if comp.page_candidates.is_empty() {
                        pad_y * 2.0 + pre_area_h
                    } else {
                        row_y + row_h + pad_y
                    };
                }
            }
        }

        let w = total_w.ceil().clamp(scalef(90.0, dpi), scalef(1200.0, dpi)) as u32;
        let h = total_h.ceil().max(1.0) as u32;
        st.hit_rects = hits;
        st.frame = Some(CachedFrame {
            width: w,
            height: h,
            dpi,
            is_vertical,
            pad_x,
            preedit: pre_lay,
            preedit_y: pre_y,
            div_y,
            items,
            prev_arrow,
            next_arrow,
            page_text,
            toast: None,
        });
        Some((w as i32, h as i32, dpi))
    }) else {
        return;
    };

    unsafe {
        let (cx, cy) = clamp_to_monitor(x, y, width, height, dpi);
        let _ = SetWindowPos(
            hwnd,
            None,
            cx,
            cy,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    st.visible = true;
                    paint_cached(st, hwnd);
                }
            }
        });
        // Prevent Windows from immediately dispatching a redundant WM_PAINT after direct draw.
        let _ = ValidateRect(hwnd, None);
    }
}

fn paint_cached(state: &mut UiState, hwnd: HWND) {
    let is_dark = state.is_dark;
    let accent_rgb = state.accent_rgb;
    let hover_idx = state.hover_idx;
    let Some(ref frame) = state.frame else {
        return;
    };
    let width = frame.width.max(1);
    let height = frame.height.max(1);
    let dpi = frame.dpi;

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

        if let Some((is_jy, ref lay)) = frame.toast {
            let tx = ((width as f32) - lay.width) * 0.5;
            let ty = ((height as f32) - lay.height) * 0.5;
            rt.DrawTextLayout(
                D2D_POINT_2F { x: tx, y: ty },
                &lay.layout,
                if is_jy { b_accent } else { b_text },
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        } else {
            if let Some(ref pre) = frame.preedit {
                let ind_h = scalef(12.0, dpi);
                let ind_y = frame.preedit_y + (pre.height - ind_h) * 0.5;
                let ind = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: frame.pad_x,
                        top: ind_y,
                        right: frame.pad_x + scalef(3.0, dpi),
                        bottom: ind_y + ind_h,
                    },
                    radiusX: scalef(1.5, dpi),
                    radiusY: scalef(1.5, dpi),
                };
                rt.FillRoundedRectangle(&ind, b_accent);
                rt.DrawTextLayout(
                    D2D_POINT_2F {
                        x: frame.pad_x + scalef(8.0, dpi),
                        y: frame.preedit_y,
                    },
                    &pre.layout,
                    b_text,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: frame.pad_x,
                        y: frame.div_y,
                    },
                    D2D_POINT_2F {
                        x: (width as f32) - frame.pad_x,
                        y: frame.div_y,
                    },
                    b_divider,
                    scalef(1.0, dpi),
                    None,
                );
            }

            let radius = scalef(6.0, dpi);
            for (idx, it) in frame.items.iter().enumerate() {
                let is_hov = hover_idx == Some(idx);
                if it.selected || is_hov {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: it.x,
                            top: it.y,
                            right: it.x + it.w,
                            bottom: it.y + it.h,
                        },
                        radiusX: radius,
                        radiusY: radius,
                    };
                    let fill = if it.selected {
                        if frame.is_vertical {
                            b_vsel
                        } else {
                            b_accent
                        }
                    } else {
                        b_hover
                    };
                    rt.FillRoundedRectangle(&rr, fill);
                }
                if frame.is_vertical && it.selected {
                    let bar_h = it.h * 0.56;
                    let bar_y = it.y + (it.h - bar_h) * 0.5;
                    let bar = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: it.x + scalef(2.0, dpi),
                            top: bar_y,
                            right: it.x + scalef(5.0, dpi),
                            bottom: bar_y + bar_h,
                        },
                        radiusX: scalef(1.5, dpi),
                        radiusY: scalef(1.5, dpi),
                    };
                    rt.FillRoundedRectangle(&bar, b_accent);
                }
                let lbl_brush = if it.selected {
                    if frame.is_vertical {
                        b_accent
                    } else {
                        b_hsel_muted
                    }
                } else {
                    b_muted
                };
                let txt_brush = if it.selected && !frame.is_vertical {
                    b_hsel_fg
                } else {
                    b_text
                };
                let cmt_brush = if it.selected && !frame.is_vertical {
                    b_hsel_muted
                } else {
                    b_comment
                };
                if let Some(ref lbl) = it.lbl {
                    rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: it.lbl_x,
                            y: it.y + (it.h - lbl.height) * 0.5,
                        },
                        &lbl.layout,
                        lbl_brush,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                }
                if let Some(ref txt) = it.txt {
                    rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: it.txt_x,
                            y: it.y + (it.h - txt.height) * 0.5,
                        },
                        &txt.layout,
                        txt_brush,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                }
                if let Some(ref cmt) = it.cmt {
                    rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: it.cmt_x,
                            y: it.y + (it.h - cmt.height) * 0.5,
                        },
                        &cmt.layout,
                        cmt_brush,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                }
            }

            let draw_arrow = |arr: &CachedArrow| {
                if hover_idx == Some(arr.hit_idx) {
                    let r = scalef(if frame.is_vertical { 4.0 } else { 5.0 }, dpi);
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: arr.x,
                            top: arr.y,
                            right: arr.x + arr.w,
                            bottom: arr.y + arr.h,
                        },
                        radiusX: r,
                        radiusY: r,
                    };
                    rt.FillRoundedRectangle(&rr, b_hover);
                }
                if let Some(ref gl) = arr.glyph {
                    rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: arr.x + (arr.w - gl.width) * 0.5,
                            y: arr.y + (arr.h - gl.height) * 0.5,
                        },
                        &gl.layout,
                        b_muted,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                }
            };
            if let Some(ref prev) = frame.prev_arrow {
                draw_arrow(prev);
            }
            if let Some((px, py, box_w, ref pl)) = frame.page_text {
                rt.DrawTextLayout(
                    D2D_POINT_2F {
                        x: px + (box_w - pl.width) * 0.5,
                        y: py,
                    },
                    &pl.layout,
                    b_muted,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
            }
            if let Some(ref next) = frame.next_arrow {
                draw_arrow(next);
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

    if msg == WM_APP_UI_SELECT {
        let svc_ptr = UI_STATE.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|s| s.as_ref().map(|st| st.service_ptr))
                .unwrap_or(0)
        });
        if svc_ptr != 0 {
            crate::tsf::dispatch_ui_select(svc_ptr, wparam.0);
        }
        return LRESULT(0);
    }

    if msg == WM_APP_UI_PAGE {
        let svc_ptr = UI_STATE.with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|s| s.as_ref().map(|st| st.service_ptr))
                .unwrap_or(0)
        });
        if svc_ptr != 0 {
            crate::tsf::dispatch_ui_page(svc_ptr, wparam.0 != 0);
        }
        return LRESULT(0);
    }

    if msg == WM_SETTINGCHANGE {
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    st.is_dark = detect_dark_mode();
                    st.accent_rgb = detect_accent_rgb(st.is_dark);
                    apply_dwm_chrome(hwnd, st.is_dark);
                }
            }
        });
        return LRESULT(0);
    }

    if msg == WM_TIMER && wparam.0 == TOAST_TIMER_ID {
        hide_window();
        return LRESULT(0);
    }

    if msg == WM_MOUSEWHEEL {
        let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
        if delta != 0 {
            let next = usize::from(delta < 0);
            let _ = PostMessageW(hwnd, WM_APP_UI_PAGE, WPARAM(next), LPARAM(0));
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
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    if !st.toast_only {
                        let new_hov = st.hit_rects.iter().position(|r| {
                            mx >= r.left && mx <= r.right && my >= r.top && my <= r.bottom
                        });
                        if new_hov != st.hover_idx {
                            st.hover_idx = new_hov;
                            paint_cached(st, hwnd);
                            let _ = ValidateRect(hwnd, None);
                        }
                    }
                }
            }
        });
        return LRESULT(0);
    }

    if msg == WM_MOUSELEAVE {
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    if st.hover_idx.is_some() {
                        st.hover_idx = None;
                        paint_cached(st, hwnd);
                        let _ = ValidateRect(hwnd, None);
                    }
                }
            }
        });
        return LRESULT(0);
    }

    if msg == WM_LBUTTONDOWN {
        let click_x = (lparam.0 & 0xFFFF) as i16 as i32;
        let click_y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
        let action = UI_STATE.with(|cell| {
            let slot = cell.try_borrow().ok()?;
            let st = slot.as_ref()?;
            st.hit_rects
                .iter()
                .find(|r| {
                    click_x >= r.left && click_x <= r.right && click_y >= r.top && click_y <= r.bottom
                })
                .map(|r| r.action)
        });
        if let Some(act) = action {
            match act {
                HitAction::Select(idx) => {
                    let _ = PostMessageW(hwnd, WM_APP_UI_SELECT, WPARAM(idx), LPARAM(0));
                }
                HitAction::PrevPage => {
                    let _ = PostMessageW(hwnd, WM_APP_UI_PAGE, WPARAM(0), LPARAM(0));
                }
                HitAction::NextPage => {
                    let _ = PostMessageW(hwnd, WM_APP_UI_PAGE, WPARAM(1), LPARAM(0));
                }
            }
        }
        return LRESULT(0);
    }

    if msg == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let _ = BeginPaint(hwnd, &mut ps);
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    paint_cached(st, hwnd);
                }
            }
        });
        let _ = EndPaint(hwnd, &ps);
        let _ = ValidateRect(hwnd, None);
        return LRESULT(0);
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}
