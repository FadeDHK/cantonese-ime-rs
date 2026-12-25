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
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{s, w, Interface, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1LinearGradientBrush,
    ID2D1RenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_METRICS,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_NONE, DWMWA_BORDER_COLOR,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint,
    GetDC, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, ValidateRect, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, KillTimer, PostMessageW, RegisterClassExW,
    SetTimer, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_SHOWWINDOW, SW_HIDE,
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

#[derive(Clone)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThemePreset {
    System,
    Slate,
    Nord,
    Paper,
    Ink,
}

impl ThemePreset {
    fn from_name(s: &str) -> Self {
        match s {
            "slate" => Self::Slate,
            "nord" => Self::Nord,
            "paper" => Self::Paper,
            "ink" => Self::Ink,
            _ => Self::System,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DensityPreset {
    Comfortable,
    Compact,
}

impl DensityPreset {
    fn from_name(s: &str) -> Self {
        if s == "compact" {
            Self::Compact
        } else {
            Self::Comfortable
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct DensityMetrics {
    pad_x: f32,
    pad_y: f32,
    pill_px: f32,
    pill_gap: f32,
    row_gap_v: f32,
    row_h_extra: f32,
    pre_h_extra: f32,
    popup_radius: f32,
    pill_radius: f32,
    lbl_txt_gap_h: f32,
    lbl_txt_gap_v: f32,
    cmt_gap_h: f32,
    cmt_gap_v_min: f32,
    nav_h: f32,
    nav_btn_w: f32,
    nav_arrow_w: f32,
    chip_px: f32,
    chip_h: f32,
    chip_gap: f32,
    accent_bar_w: f32,
    accent_bar_r: f32,
    vert_bar_ratio: f32,
    toast_w: f32,
    toast_h: f32,
    toast_dot_d: f32,
    toast_dot_gap: f32,
}

fn density_metrics(preset: DensityPreset) -> DensityMetrics {
    match preset {
        DensityPreset::Comfortable => DensityMetrics {
            pad_x: 12.0,
            pad_y: 9.0,
            pill_px: 9.0,
            pill_gap: 5.0,
            row_gap_v: 2.0,
            row_h_extra: 12.0,
            pre_h_extra: 14.0,
            popup_radius: 8.0,
            pill_radius: 6.0,
            lbl_txt_gap_h: 5.0,
            lbl_txt_gap_v: 7.0,
            cmt_gap_h: 5.0,
            cmt_gap_v_min: 12.0,
            nav_h: 24.0,
            nav_btn_w: 26.0,
            nav_arrow_w: 20.0,
            chip_px: 6.0,
            chip_h: 16.0,
            chip_gap: 4.0,
            accent_bar_w: 3.0,
            accent_bar_r: 1.5,
            vert_bar_ratio: 0.56,
            toast_w: 54.0,
            toast_h: 32.0,
            toast_dot_d: 6.0,
            toast_dot_gap: 6.0,
        },
        DensityPreset::Compact => DensityMetrics {
            pad_x: 8.0,
            pad_y: 6.0,
            pill_px: 6.0,
            pill_gap: 3.0,
            row_gap_v: 1.0,
            row_h_extra: 7.0,
            pre_h_extra: 9.0,
            popup_radius: 8.0,
            pill_radius: 4.0,
            lbl_txt_gap_h: 4.0,
            lbl_txt_gap_v: 5.0,
            cmt_gap_h: 4.0,
            cmt_gap_v_min: 8.0,
            nav_h: 20.0,
            nav_btn_w: 22.0,
            nav_arrow_w: 18.0,
            chip_px: 4.0,
            chip_h: 14.0,
            chip_gap: 3.0,
            accent_bar_w: 3.0,
            accent_bar_r: 1.5,
            vert_bar_ratio: 0.56,
            toast_w: 54.0,
            toast_h: 32.0,
            toast_dot_d: 6.0,
            toast_dot_gap: 6.0,
        },
    }
}

#[derive(Clone, Copy, Debug)]
struct ThemePalette {
    bg_top: u32,
    bg_bot: u32,
    bg_alpha: f32,
    border: u32,
    rim: (u32, f32),
    divider: (u32, f32),
    hover: (u32, f32),
    hov_border: (u32, f32),
    vsel: (u32, f32),
    accent: u32,
    hsel_fg: u32,
    hsel_muted: (u32, f32),
    text: u32,
    muted: u32,
    comment: u32,
    sheen_alpha: f32,
    chip_bg_alpha: f32,
    chip_border_alpha: f32,
}

fn resolve_theme_palette(
    preset: ThemePreset,
    is_dark: bool,
    os_accent_rgb: u32,
    is_acrylic: bool,
    sys_transparency: bool,
) -> ThemePalette {
    let pick_alpha = |blur: f32, fallback: f32| -> f32 {
        if !is_acrylic {
            1.0
        } else if sys_transparency {
            blur
        } else {
            fallback
        }
    };
    let auto_sel_fg = |accent: u32| -> (u32, (u32, f32)) {
        if is_light_rgb(accent) {
            (0x0D1117, (0x1E2630, 0.88))
        } else {
            (0xFFFFFF, (0xE8E8E8, 0.92))
        }
    };
    let sheen_alpha = if is_dark { 0.20 } else { 0.28 };
    let chip_bg_alpha = if is_dark { 0.16 } else { 0.12 };
    let chip_border_alpha = 0.30;

    if is_dark {
        match preset {
            ThemePreset::System => {
                let (hsel_fg, hsel_muted) = auto_sel_fg(os_accent_rgb);
                ThemePalette {
                    bg_top: 0x2F2F2F,
                    bg_bot: 0x272727,
                    bg_alpha: pick_alpha(0.64, 0.74),
                    border: if is_acrylic { 0x5C5C5C } else { 0x454545 },
                    rim: (0xFFFFFF, if is_acrylic { 0.16 } else { 0.07 }),
                    divider: (0xFFFFFF, 0.11),
                    hover: (0xFFFFFF, 0.08),
                    hov_border: (0xFFFFFF, 0.10),
                    vsel: (0xFFFFFF, 0.11),
                    accent: os_accent_rgb,
                    hsel_fg,
                    hsel_muted,
                    text: 0xF5F5F5,
                    muted: 0xB0B0B0,
                    comment: 0x929292,
                    sheen_alpha,
                    chip_bg_alpha,
                    chip_border_alpha,
                }
            }
            ThemePreset::Slate => ThemePalette {
                bg_top: 0x243040,
                bg_bot: 0x1C2634,
                bg_alpha: pick_alpha(0.66, 0.76),
                border: if is_acrylic { 0x536B8A } else { 0x3B4E66 },
                rim: (0xDCEAFF, if is_acrylic { 0.18 } else { 0.08 }),
                divider: (0x9DB7D8, 0.14),
                hover: (0xDCEAFF, 0.09),
                hov_border: (0x9DB7D8, 0.16),
                vsel: (0x7CC4FA, 0.16),
                accent: 0x7CC4FA,
                hsel_fg: 0x0D1117,
                hsel_muted: (0x1E2630, 0.88),
                text: 0xEFF4FA,
                muted: 0xA9BACF,
                comment: 0x8499B3,
                sheen_alpha,
                chip_bg_alpha,
                chip_border_alpha,
            },
            ThemePreset::Nord => ThemePalette {
                bg_top: 0x3B4252,
                bg_bot: 0x2E3440,
                bg_alpha: pick_alpha(0.68, 0.78),
                border: if is_acrylic { 0x616E88 } else { 0x4C566A },
                rim: (0xECEFF4, if is_acrylic { 0.16 } else { 0.07 }),
                divider: (0xD8DEE9, 0.13),
                hover: (0x434C5E, 0.85),
                hov_border: (0x616E88, 0.45),
                vsel: (0x88C0D0, 0.18),
                accent: 0x88C0D0,
                hsel_fg: 0x0D1117,
                hsel_muted: (0x1E2630, 0.88),
                text: 0xECEFF4,
                muted: 0xB8C1D1,
                comment: 0x93A1B8,
                sheen_alpha,
                chip_bg_alpha,
                chip_border_alpha,
            },
            ThemePreset::Paper => ThemePalette {
                bg_top: 0x302B26,
                bg_bot: 0x26211D,
                bg_alpha: pick_alpha(0.70, 0.80),
                border: if is_acrylic { 0x62574C } else { 0x4A423A },
                rim: (0xF5E9DA, if is_acrylic { 0.14 } else { 0.06 }),
                divider: (0xE8DCCD, 0.12),
                hover: (0xF5E9DA, 0.08),
                hov_border: (0xE8DCCD, 0.14),
                vsel: (0xE0A47A, 0.18),
                accent: 0xE0A47A,
                hsel_fg: 0x1C1917,
                hsel_muted: (0x2E2824, 0.88),
                text: 0xF5EFE6,
                muted: 0xBDB1A3,
                comment: 0x9C8E7F,
                sheen_alpha,
                chip_bg_alpha,
                chip_border_alpha,
            },
            ThemePreset::Ink => ThemePalette {
                bg_top: 0x141414,
                bg_bot: 0x0B0B0B,
                bg_alpha: pick_alpha(0.76, 0.86),
                border: if is_acrylic { 0x595959 } else { 0x383838 },
                rim: (0xFFFFFF, if is_acrylic { 0.22 } else { 0.12 }),
                divider: (0xFFFFFF, 0.18),
                hover: (0xFFFFFF, 0.12),
                hov_border: (0xFFFFFF, 0.24),
                vsel: (0x4CC2FF, 0.22),
                accent: 0x4CC2FF,
                hsel_fg: 0x000000,
                hsel_muted: (0x141414, 0.90),
                text: 0xFFFFFF,
                muted: 0xC8C8C8,
                comment: 0xA6A6A6,
                sheen_alpha,
                chip_bg_alpha,
                chip_border_alpha,
            },
        }
    } else {
        match preset {
            ThemePreset::System => {
                let (hsel_fg, hsel_muted) = auto_sel_fg(os_accent_rgb);
                ThemePalette {
                    bg_top: 0xFFFFFF,
                    bg_bot: 0xF4F4F4,
                    bg_alpha: pick_alpha(0.68, 0.80),
                    border: if is_acrylic { 0xC8C8C8 } else { 0xD6D6D6 },
                    rim: (0xFFFFFF, if is_acrylic { 0.75 } else { 0.90 }),
                    divider: (0x000000, 0.09),
                    hover: (0x000000, 0.05),
                    hov_border: (0x000000, 0.08),
                    vsel: (os_accent_rgb, 0.12),
                    accent: os_accent_rgb,
                    hsel_fg,
                    hsel_muted,
                    text: 0x1A1A1A,
                    muted: 0x5F5F5F,
                    comment: 0x7A7A7A,
                    sheen_alpha,
                    chip_bg_alpha,
                    chip_border_alpha,
                }
            }
            ThemePreset::Slate => ThemePalette {
                bg_top: 0xF8FBFF,
                bg_bot: 0xEBF2FA,
                bg_alpha: pick_alpha(0.70, 0.82),
                border: if is_acrylic { 0xB2C7E0 } else { 0xC4D4E8 },
                rim: (0xFFFFFF, if is_acrylic { 0.80 } else { 0.92 }),
                divider: (0x1E3A5F, 0.10),
                hover: (0x1E3A5F, 0.06),
                hov_border: (0x2563EB, 0.18),
                vsel: (0x2563EB, 0.11),
                accent: 0x2563EB,
                hsel_fg: 0xFFFFFF,
                hsel_muted: (0xE6EEFF, 0.92),
                text: 0x0F172A,
                muted: 0x475569,
                comment: 0x64748B,
                sheen_alpha,
                chip_bg_alpha,
                chip_border_alpha,
            },
            ThemePreset::Nord => ThemePalette {
                bg_top: 0xF5F7FA,
                bg_bot: 0xE5E9F0,
                bg_alpha: pick_alpha(0.72, 0.82),
                border: if is_acrylic { 0xB8C2D1 } else { 0xC8D0DC },
                rim: (0xFFFFFF, if is_acrylic { 0.80 } else { 0.92 }),
                divider: (0x2E3440, 0.10),
                hover: (0x2E3440, 0.06),
                hov_border: (0x5E81AC, 0.22),
                vsel: (0x5E81AC, 0.13),
                accent: 0x5E81AC,
                hsel_fg: 0xFFFFFF,
                hsel_muted: (0xE5EBF2, 0.92),
                text: 0x2E3440,
                muted: 0x4C566A,
                comment: 0x6B768B,
                sheen_alpha,
                chip_bg_alpha,
                chip_border_alpha,
            },
            ThemePreset::Paper => ThemePalette {
                bg_top: 0xFBF8F1,
                bg_bot: 0xF2ECE0,
                bg_alpha: pick_alpha(0.74, 0.84),
                border: if is_acrylic { 0xCFC2AC } else { 0xDCD2C0 },
                rim: (0xFFFDF8, if is_acrylic { 0.82 } else { 0.94 }),
                divider: (0x44403C, 0.11),
                hover: (0x44403C, 0.06),
                hov_border: (0xB45309, 0.18),
                vsel: (0xB45309, 0.11),
                accent: 0xB45309,
                hsel_fg: 0xFFFFFF,
                hsel_muted: (0xFCEEE2, 0.92),
                text: 0x1C1917,
                muted: 0x57534E,
                comment: 0x78716C,
                sheen_alpha,
                chip_bg_alpha,
                chip_border_alpha,
            },
            ThemePreset::Ink => ThemePalette {
                bg_top: 0xFFFFFF,
                bg_bot: 0xF5F5F5,
                bg_alpha: pick_alpha(0.80, 0.90),
                border: if is_acrylic { 0x9A9A9A } else { 0xB8B8B8 },
                rim: (0xFFFFFF, if is_acrylic { 1.00 } else { 0.90 }),
                divider: (0x000000, 0.14),
                hover: (0x000000, 0.08),
                hov_border: (0x000000, 0.22),
                vsel: (0x005FB8, 0.13),
                accent: 0x005FB8,
                hsel_fg: 0xFFFFFF,
                hsel_muted: (0xE5F0FA, 0.94),
                text: 0x000000,
                muted: 0x3D3D3D,
                comment: 0x595959,
                sheen_alpha,
                chip_bg_alpha,
                chip_border_alpha,
            },
        }
    }
}

struct CachedChip {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    layout: MeasuredLayout,
}

struct CachedFrame {
    width: u32,
    height: u32,
    dpi: i32,
    is_vertical: bool,
    metrics: DensityMetrics,
    has_header: bool,
    preedit: Option<MeasuredLayout>,
    preedit_y: f32,
    preedit_caret_x: Option<f32>,
    header_chips: Vec<CachedChip>,
    div_y: f32,
    footer_div_y: Option<f32>,
    items: Vec<CachedItem>,
    prev_arrow: Option<CachedArrow>,
    next_arrow: Option<CachedArrow>,
    page_text: Option<(f32, f32, f32, MeasuredLayout)>, // (x, y, box_w, layout)
    toast: Option<(bool, MeasuredLayout)>,             // (use_accent, layout)
}

/// Compute grow-only capacity-padded DIB dimensions to avoid per-keystroke
/// `CreateDIBSection`/`DeleteObject`/`DeleteDC` churn as candidate text width changes.
/// Avoids shrinking on short-lived toast transitions; only shrinks if massively oversized.
#[inline]
fn compute_dib_capacity(req_w: u32, req_h: u32, cur_cap_w: u32, cur_cap_h: u32) -> (u32, u32) {
    let min_w = req_w.max(256);
    let min_h = req_h.max(64);
    let target_w = if req_w <= cur_cap_w {
        if cur_cap_w > 2048 && min_w.saturating_mul(4) < cur_cap_w {
            (min_w + 127) & !127
        } else {
            cur_cap_w
        }
    } else {
        let padded = (min_w + 127) & !127;
        padded.max((cur_cap_w + cur_cap_w / 2 + 127) & !127)
    };
    let target_h = if req_h <= cur_cap_h {
        if cur_cap_h > 1024 && min_h.saturating_mul(4) < cur_cap_h {
            (min_h + 63) & !63
        } else {
            cur_cap_h
        }
    } else {
        let padded = (min_h + 63) & !63;
        padded.max((cur_cap_h + cur_cap_h / 2 + 63) & !63)
    };
    (target_w, target_h)
}

struct DibSurface {
    mem_dc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    cap_w: u32,
    cap_h: u32,
    #[allow(dead_code)]
    bits: *mut u8,
}

impl DibSurface {
    fn new(cap_w: u32, cap_h: u32) -> Option<Self> {
        let w = cap_w.max(1);
        let h = cap_h.max(1);
        unsafe {
            let mem_dc = CreateCompatibleDC(HDC::default());
            if mem_dc.is_invalid() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    // Negative height selects a top-down DIB matching Direct2D's origin.
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut raw_bits: *mut c_void = std::ptr::null_mut();
            let hbmp = match CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut raw_bits, None, 0)
            {
                Ok(b) if !b.is_invalid() && !raw_bits.is_null() => b,
                Ok(b) => {
                    if !b.is_invalid() {
                        let _ = DeleteObject(HGDIOBJ(b.0));
                    }
                    let _ = DeleteDC(mem_dc);
                    return None;
                }
                _ => {
                    let _ = DeleteDC(mem_dc);
                    return None;
                }
            };
            let old_obj = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
            if old_obj.is_invalid() {
                let _ = DeleteObject(HGDIOBJ(hbmp.0));
                let _ = DeleteDC(mem_dc);
                return None;
            }
            Some(Self {
                mem_dc,
                hbmp,
                old_obj,
                cap_w: w,
                cap_h: h,
                bits: raw_bits as *mut u8,
            })
        }
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_dc.is_invalid() {
                if !self.old_obj.is_invalid() {
                    let _ = SelectObject(self.mem_dc, self.old_obj);
                }
                if !self.hbmp.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(self.hbmp.0));
                }
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }
}

struct BrushCache {
    theme: ThemePreset,
    is_dark: bool,
    os_accent_rgb: u32,
    is_acrylic: bool,
    sys_transparency: bool,
    bg_grad: ID2D1LinearGradientBrush,
    text: ID2D1SolidColorBrush,
    muted: ID2D1SolidColorBrush,
    comment: ID2D1SolidColorBrush,
    accent: ID2D1SolidColorBrush,
    divider: ID2D1SolidColorBrush,
    hover: ID2D1SolidColorBrush,
    hov_border: ID2D1SolidColorBrush,
    vsel: ID2D1SolidColorBrush,
    hsel_fg: ID2D1SolidColorBrush,
    hsel_muted: ID2D1SolidColorBrush,
    glass_rim: ID2D1SolidColorBrush,
    sheen: ID2D1SolidColorBrush,
    chip_bg: ID2D1SolidColorBrush,
    chip_border: ID2D1SolidColorBrush,
}

struct D2DResources {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    dc_rt: Option<ID2D1DCRenderTarget>,
    dib: Option<DibSurface>,
    brushes: Option<BrushCache>,
    main_fmt: Option<IDWriteTextFormat>,
    small_fmt: Option<IDWriteTextFormat>,
    comment_fmt: Option<IDWriteTextFormat>,
    preedit_fmt: Option<IDWriteTextFormat>,
    chip_fmt: Option<IDWriteTextFormat>,
    bold_fmt: Option<IDWriteTextFormat>,
    digit_layouts: [Option<MeasuredLayout>; 10],
    prev_glyph: Option<MeasuredLayout>,
    next_glyph: Option<MeasuredLayout>,
    chip_simp_glyph: Option<MeasuredLayout>,
    chip_half_glyph: Option<MeasuredLayout>,
    chip_pred_glyph: Option<MeasuredLayout>,
}

struct UiState {
    hwnd: isize,
    service_ptr: usize,
    visible: bool,
    toast_only: bool,
    tracking_mouse: bool,
    last_window_rect: Option<(i32, i32, i32, i32)>,
    is_dark: bool,
    accent_rgb: u32,
    theme_preset: ThemePreset,
    density_preset: DensityPreset,
    acrylic_requested: bool,
    sys_transparency: bool,
    theme_checked_at: Option<Instant>,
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
    (0.299 * r + 0.587 * g + 0.114 * b) > 160.0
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

fn detect_transparency_enabled() -> bool {
    let mut val: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        val != 0
    } else {
        true
    }
}

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}

fn set_window_blur_behind(hwnd: HWND, enable: bool) {
    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_DISABLED: u32 = 0;
    const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
    type SetWindowCompositionAttributeFn =
        unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> i32;
    static FN_CACHE: OnceLock<Option<SetWindowCompositionAttributeFn>> = OnceLock::new();

    unsafe {
        let Some(func) = *FN_CACHE.get_or_init(|| {
            let hmod = GetModuleHandleW(w!("user32.dll")).ok()?;
            let proc_addr = GetProcAddress(hmod, s!("SetWindowCompositionAttribute"))?;
            Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                SetWindowCompositionAttributeFn,
            >(proc_addr))
        }) else {
            return;
        };
        let mut policy = AccentPolicy {
            accent_state: if enable {
                ACCENT_ENABLE_BLURBEHIND
            } else {
                ACCENT_DISABLED
            },
            accent_flags: 0,
            gradient_color: 0,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: &mut policy as *mut AccentPolicy as *mut c_void,
            cb_data: size_of::<AccentPolicy>(),
        };
        let _ = func(hwnd, &mut data);
    }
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

fn get_dpi_for_point(x: i32, y: i32, hwnd: HWND) -> i32 {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        if !hmon.0.is_null() {
            let mut dx = 0u32;
            let mut dy = 0u32;
            if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx > 0 {
                return dx as i32;
            }
        }
        let d = GetDpiForWindow(hwnd);
        if d > 0 {
            return d as i32;
        }
    }
    96
}

fn apply_dwm_chrome(
    hwnd: HWND,
    is_dark: bool,
    preset: ThemePreset,
    os_accent_rgb: u32,
    acrylic: bool,
    sys_transparency: bool,
) {
    let pal = resolve_theme_palette(preset, is_dark, os_accent_rgb, acrylic, sys_transparency);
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
        let border_col = rgb_to_colorref(pal.border);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_col as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
        // Keep DWMSBT_NONE so Windows never paints an opaque inactive-fallback backdrop behind our WS_EX_NOACTIVATE popup.
        let backdrop: u32 = DWMSBT_NONE.0 as u32;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );
        if acrylic {
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            set_window_blur_behind(hwnd, sys_transparency);
        } else {
            set_window_blur_behind(hwnd, false);
            let margins = MARGINS::default();
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
    }
}

fn refresh_system_theme_if_needed(
    st: &mut UiState,
    hwnd: HWND,
    req_acrylic: bool,
    req_theme: ThemePreset,
) {
    let style_changed = req_acrylic != st.acrylic_requested || req_theme != st.theme_preset;
    if st.visible {
        if style_changed {
            st.acrylic_requested = req_acrylic;
            st.theme_preset = req_theme;
            apply_dwm_chrome(
                hwnd,
                st.is_dark,
                st.theme_preset,
                st.accent_rgb,
                st.acrylic_requested,
                st.sys_transparency,
            );
        }
        return;
    }
    let theme_fresh = st
        .theme_checked_at
        .is_some_and(|t| t.elapsed() < Duration::from_secs(3));
    if theme_fresh {
        if style_changed {
            st.acrylic_requested = req_acrylic;
            st.theme_preset = req_theme;
            apply_dwm_chrome(
                hwnd,
                st.is_dark,
                st.theme_preset,
                st.accent_rgb,
                st.acrylic_requested,
                st.sys_transparency,
            );
        }
        return;
    }
    let new_dark = detect_dark_mode();
    let new_accent = detect_accent_rgb(new_dark);
    let new_trans = detect_transparency_enabled();
    let need_chrome = new_dark != st.is_dark
        || new_trans != st.sys_transparency
        || style_changed;
    st.is_dark = new_dark;
    st.accent_rgb = new_accent;
    st.sys_transparency = new_trans;
    st.acrylic_requested = req_acrylic;
    st.theme_preset = req_theme;
    st.theme_checked_at = Some(Instant::now());
    if need_chrome {
        apply_dwm_chrome(
            hwnd,
            st.is_dark,
            st.theme_preset,
            st.accent_rgb,
            st.acrylic_requested,
            st.sys_transparency,
        );
    }
}

fn ensure_d2d_resources(state: &mut UiState, dpi: i32, font_size: u16) -> i32 {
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
                dc_rt: None,
                dib: None,
                brushes: None,
                main_fmt: None,
                small_fmt: None,
                comment_fmt: None,
                preedit_fmt: None,
                chip_fmt: None,
                bold_fmt: None,
                digit_layouts: std::array::from_fn(|_| None),
                prev_glyph: None,
                next_glyph: None,
                chip_simp_glyph: None,
                chip_half_glyph: None,
                chip_pred_glyph: None,
            });
        }
    }

    let need_formats = state.cached_dpi != dpi
        || state.cached_font_size != fsize
        || state.res.as_ref().is_some_and(|r| {
            r.main_fmt.is_none()
                || r.small_fmt.is_none()
                || r.comment_fmt.is_none()
                || r.chip_fmt.is_none()
        });

    if need_formats {
        if let Some(ref mut r) = state.res {
            let f = fsize as f32;
            let main_px = scalef(f, dpi);
            let small_px = scalef((f - 3.5).max(10.0), dpi);
            let pre_px = scalef((f - 1.5).max(11.5), dpi);
            let chip_px = scalef(10.0, dpi);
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
                r.comment_fmt = r
                    .dwrite
                    .CreateTextFormat(
                        w!("Microsoft JhengHei UI"),
                        None,
                        DWRITE_FONT_WEIGHT_NORMAL,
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
                r.chip_fmt = r
                    .dwrite
                    .CreateTextFormat(
                        w!("Microsoft JhengHei UI"),
                        None,
                        DWRITE_FONT_WEIGHT_SEMI_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        chip_px,
                        w!("zh-HK"),
                    )
                    .ok();
                r.bold_fmt = r
                    .dwrite
                    .CreateTextFormat(
                        w!("Microsoft JhengHei UI"),
                        None,
                        DWRITE_FONT_WEIGHT_BOLD,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        toast_px,
                        w!("zh-HK"),
                    )
                    .ok();
            }
            r.digit_layouts = std::array::from_fn(|_| None);
            r.prev_glyph = None;
            r.next_glyph = None;
            r.chip_simp_glyph = None;
            r.chip_half_glyph = None;
            r.chip_pred_glyph = None;
            state.cached_dpi = dpi;
            state.cached_font_size = fsize;
        }
    }
    dpi
}

fn ensure_dc_target_and_dib(
    res: &mut D2DResources,
    width: u32,
    height: u32,
) -> Option<(ID2D1DCRenderTarget, HDC)> {
    let w = width.max(1);
    let h = height.max(1);
    if res.dc_rt.is_none() {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            ..Default::default()
        };
        let created = unsafe { res.d2d.CreateDCRenderTarget(&rt_props).ok()? };
        res.brushes = None;
        res.dc_rt = Some(created);
    }
    let (cur_w, cur_h) = res
        .dib
        .as_ref()
        .map_or((0, 0), |d| (d.cap_w, d.cap_h));
    let (cap_w, cap_h) = compute_dib_capacity(w, h, cur_w, cur_h);
    if res.dib.is_none() || cap_w != cur_w || cap_h != cur_h {
        res.dib = DibSurface::new(cap_w, cap_h);
    }
    let dc_rt = res.dc_rt.as_ref()?.clone();
    let mem_dc = res.dib.as_ref()?.mem_dc;
    Some((dc_rt, mem_dc))
}

fn ensure_brushes(
    res: &mut D2DResources,
    rt: &ID2D1RenderTarget,
    theme: ThemePreset,
    is_dark: bool,
    os_accent_rgb: u32,
    is_acrylic: bool,
    sys_transparency: bool,
) -> bool {
    if let Some(ref b) = res.brushes {
        if b.theme == theme
            && b.is_dark == is_dark
            && b.os_accent_rgb == os_accent_rgb
            && b.is_acrylic == is_acrylic
            && b.sys_transparency == sys_transparency
        {
            return true;
        }
    }
    let pal = resolve_theme_palette(theme, is_dark, os_accent_rgb, is_acrylic, sys_transparency);

    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: rgb_to_d2d(pal.bg_top, pal.bg_alpha),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: rgb_to_d2d(pal.bg_bot, pal.bg_alpha),
        },
    ];
    let bg_grad = unsafe {
        let Ok(col) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        else {
            return false;
        };
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F { x: 0.0, y: 0.0 },
            endPoint: D2D_POINT_2F { x: 0.0, y: 1.0 },
        };
        match rt.CreateLinearGradientBrush(&props, None, &col) {
            Ok(b) => b,
            Err(_) => return false,
        }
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
        Some(hov_border),
        Some(vsel),
        Some(hsel_fg),
        Some(hsel_muted),
        Some(glass_rim),
        Some(sheen),
        Some(chip_bg),
        Some(chip_border),
    ) = (
        mk(pal.text, 1.0),
        mk(pal.muted, 1.0),
        mk(pal.comment, 1.0),
        mk(pal.accent, 1.0),
        mk(pal.divider.0, pal.divider.1),
        mk(pal.hover.0, pal.hover.1),
        mk(pal.hov_border.0, pal.hov_border.1),
        mk(pal.vsel.0, pal.vsel.1),
        mk(pal.hsel_fg, 1.0),
        mk(pal.hsel_muted.0, pal.hsel_muted.1),
        mk(pal.rim.0, pal.rim.1),
        mk(0xFFFFFF, pal.sheen_alpha),
        mk(pal.accent, pal.chip_bg_alpha),
        mk(pal.accent, pal.chip_border_alpha),
    ) {
        res.brushes = Some(BrushCache {
            theme,
            is_dark,
            os_accent_rgb,
            is_acrylic,
            sys_transparency,
            bg_grad,
            text,
            muted,
            comment,
            accent,
            divider,
            hover,
            hov_border,
            vsel,
            hsel_fg,
            hsel_muted,
            glass_rim,
            sheen,
            chip_bg,
            chip_border,
        });
        true
    } else {
        false
    }
}

fn build_layout_raw(
    dwrite: &IDWriteFactory,
    fmt: &IDWriteTextFormat,
    w: &[u16],
) -> Option<MeasuredLayout> {
    unsafe {
        let layout = dwrite.CreateTextLayout(w, fmt, 2000.0, 200.0).ok()?;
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

fn build_layout(
    dwrite: &IDWriteFactory,
    fmt: &IDWriteTextFormat,
    text: &str,
) -> Option<MeasuredLayout> {
    if text.is_empty() {
        return None;
    }
    let mut stack = [0u16; 64];
    let mut len = 0usize;
    let mut overflow = false;
    for unit in text.encode_utf16() {
        if len >= stack.len() {
            overflow = true;
            break;
        }
        stack[len] = unit;
        len += 1;
    }
    if !overflow {
        build_layout_raw(dwrite, fmt, &stack[..len])
    } else {
        let w = to_wide(text);
        build_layout_raw(dwrite, fmt, &w)
    }
}

fn cached_label_layout(
    res: &mut D2DResources,
    fmt: &IDWriteTextFormat,
    label: &str,
) -> Option<MeasuredLayout> {
    if label.len() == 1 {
        let b = label.as_bytes()[0];
        if b.is_ascii_digit() {
            let idx = (b - b'0') as usize;
            if res.digit_layouts[idx].is_none() {
                res.digit_layouts[idx] = build_layout(&res.dwrite, fmt, label);
            }
            return res.digit_layouts[idx].clone();
        }
    }
    build_layout(&res.dwrite, fmt, label)
}

fn cached_arrow_layout(
    res: &mut D2DResources,
    fmt: &IDWriteTextFormat,
    is_next: bool,
) -> Option<MeasuredLayout> {
    let slot = if is_next {
        &mut res.next_glyph
    } else {
        &mut res.prev_glyph
    };
    if slot.is_none() {
        *slot = build_layout(&res.dwrite, fmt, if is_next { "›" } else { "‹" });
    }
    slot.clone()
}

#[derive(Clone, Copy)]
enum ChipKind {
    Simplified,
    HalfPunct,
    Prediction,
}

fn cached_chip_layout(
    res: &mut D2DResources,
    fmt: &IDWriteTextFormat,
    kind: ChipKind,
) -> Option<MeasuredLayout> {
    let (slot, text) = match kind {
        ChipKind::Simplified => (&mut res.chip_simp_glyph, "簡"),
        ChipKind::HalfPunct => (&mut res.chip_half_glyph, "半"),
        ChipKind::Prediction => (&mut res.chip_pred_glyph, "聯想"),
    };
    if slot.is_none() {
        *slot = build_layout(&res.dwrite, fmt, text);
    }
    slot.clone()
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
        let accent_rgb = detect_accent_rgb(is_dark);
        let sys_transparency = detect_transparency_enabled();
        if !hwnd.0.is_null() {
            apply_dwm_chrome(
                hwnd,
                is_dark,
                ThemePreset::System,
                accent_rgb,
                false,
                sys_transparency,
            );
        }
        let state = UiState {
            hwnd: hwnd.0 as isize,
            service_ptr: 0,
            visible: false,
            toast_only: false,
            tracking_mouse: false,
            last_window_rect: None,
            is_dark,
            accent_rgb,
            theme_preset: ThemePreset::System,
            density_preset: DensityPreset::Comfortable,
            acrylic_requested: false,
            sys_transparency,
            theme_checked_at: Some(Instant::now()),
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
                st.tracking_mouse = false;
                st.last_window_rect = None;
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
    show_badge_toast(hinstance, if ascii { "EN" } else { "JY" }, !ascii, x, y);
}

/// Show a sleek Windows 11 Fluent badge toast (`JY`, `EN`, `全`, `半`, `繁`, `簡`) at the caret.
pub fn show_badge_toast(hinstance: HINSTANCE, label: &str, use_accent: bool, x: i32, y: i32) {
    let hwnd = ensure_window(hinstance);
    if hwnd.0.is_null() {
        return;
    }
    let dpi_req = get_dpi_for_point(x, y, hwnd);
    let Some((w, h, dpi)) = UI_STATE.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return None;
        };
        let st = slot.as_mut()?;
        st.toast_only = true;
        st.hit_rects.clear();
        st.hover_idx = None;
        let keep_acrylic = st.acrylic_requested;
        let keep_theme = st.theme_preset;
        refresh_system_theme_if_needed(st, hwnd, keep_acrylic, keep_theme);
        let dpi = ensure_d2d_resources(st, dpi_req, st.cached_font_size);
        let metrics = density_metrics(st.density_preset);
        let w = scale(metrics.toast_w as i32, dpi) as u32;
        let h = scale(metrics.toast_h as i32, dpi) as u32;
        let toast_layout = st
            .res
            .as_ref()
            .and_then(|r| r.bold_fmt.as_ref().and_then(|fmt| build_layout(&r.dwrite, fmt, label)));
        st.frame = toast_layout.map(|lay| CachedFrame {
            width: w,
            height: h,
            dpi,
            is_vertical: false,
            metrics,
            has_header: false,
            preedit: None,
            preedit_y: 0.0,
            preedit_caret_x: None,
            header_chips: Vec::new(),
            div_y: 0.0,
            footer_div_y: None,
            items: Vec::new(),
            prev_arrow: None,
            next_arrow: None,
            page_text: None,
            toast: Some((use_accent, lay)),
        });
        Some((w as i32, h as i32, dpi))
    }) else {
        return;
    };
    unsafe {
        let (cx, cy) = clamp_to_monitor(x, y, w, h, dpi);
        let target_rect = (cx, cy, w, h);
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    if !st.visible || st.last_window_rect != Some(target_rect) {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            cx,
                            cy,
                            w,
                            h,
                            SWP_NOACTIVATE | SWP_NOCOPYBITS | SWP_SHOWWINDOW,
                        );
                        st.last_window_rect = Some(target_rect);
                    }
                    st.visible = true;
                    paint_to_hwnd(st, hwnd);
                }
            }
        });
        let _ = ValidateRect(hwnd, None);
        let _ = SetTimer(hwnd, TOAST_TIMER_ID, 650, None);
    }
}

pub fn show_candidates(hinstance: HINSTANCE, comp: &CompositionState, x: i32, y: i32) {
    let show_preedit = !comp.preedit.is_empty() && !comp.is_prediction;
    let show_pred_header = comp.is_prediction && !comp.page_candidates.is_empty();
    let show_header = show_preedit || show_pred_header;
    if comp.page_candidates.is_empty() && !show_preedit {
        hide_window();
        return;
    }
    let hwnd = ensure_window(hinstance);
    if hwnd.0.is_null() {
        return;
    }

    let req_theme = ThemePreset::from_name(&comp.candidate_theme);
    let req_density = DensityPreset::from_name(&comp.candidate_density);
    let metrics = density_metrics(req_density);

    let dpi_req = get_dpi_for_point(x, y, hwnd);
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
        st.density_preset = req_density;
        refresh_system_theme_if_needed(st, hwnd, comp.win_backdrop_acrylic, req_theme);
        let dpi = ensure_d2d_resources(st, dpi_req, comp.font_size);

        let pad_x = scalef(metrics.pad_x, dpi);
        let pad_y = scalef(metrics.pad_y, dpi);
        let pill_px = scalef(metrics.pill_px, dpi);
        let pill_gap = scalef(metrics.pill_gap, dpi);
        let row_gap_v = scalef(metrics.row_gap_v, dpi);
        let lbl_txt_gap_h = scalef(metrics.lbl_txt_gap_h, dpi);
        let lbl_txt_gap_v = scalef(metrics.lbl_txt_gap_v, dpi);
        let cmt_gap_h = scalef(metrics.cmt_gap_h, dpi);
        let cmt_gap_v_min = scalef(metrics.cmt_gap_v_min, dpi);
        let chip_px = scalef(metrics.chip_px, dpi);
        let chip_h = scalef(metrics.chip_h, dpi);
        let chip_gap = scalef(metrics.chip_gap, dpi);
        let accent_bar_w = scalef(metrics.accent_bar_w, dpi);
        let is_vertical = comp.candidate_layout == "vertical";
        let fsize = comp.font_size.clamp(13, 24) as f32;
        let row_h = scalef(fsize + metrics.row_h_extra, dpi);
        let pre_area_h = if show_header {
            scalef(fsize + metrics.pre_h_extra, dpi)
        } else {
            0.0
        };

        let mut total_w = scalef(120.0, dpi);
        let mut total_h = pad_y * 2.0 + pre_area_h;
        let mut hits: Vec<HitRect> = Vec::with_capacity(comp.page_candidates.len() + 2);
        let mut items: Vec<CachedItem> = Vec::with_capacity(comp.page_candidates.len());
        let mut pre_lay: Option<MeasuredLayout> = None;
        let mut pre_y = 0.0;
        let mut pre_caret_x: Option<f32> = None;
        let mut header_chips: Vec<CachedChip> = Vec::new();
        let mut div_y = 0.0;
        let mut footer_div_y: Option<f32> = None;
        let mut prev_arrow: Option<CachedArrow> = None;
        let mut next_arrow: Option<CachedArrow> = None;
        let mut page_text: Option<(f32, f32, f32, MeasuredLayout)> = None;

        if let Some(ref mut r) = st.res {
            if let (Some(main_fmt), Some(small_fmt), Some(cmt_fmt), Some(pre_fmt), Some(chip_fmt)) = (
                r.main_fmt.clone(),
                r.small_fmt.clone(),
                r.comment_fmt.clone(),
                r.preedit_fmt.clone(),
                r.chip_fmt.clone(),
            ) {
                let header_center_y = pad_y + (pre_area_h - scalef(5.0, dpi)) * 0.5;
                let mut left_header_w = 0.0f32;
                let mut right_chip_layouts: Vec<MeasuredLayout> = Vec::with_capacity(2);
                let mut right_chips_w = 0.0f32;

                if show_header {
                    div_y = pad_y + pre_area_h - scalef(4.0, dpi);
                    if show_pred_header {
                        if let Some(pl) = cached_chip_layout(r, &chip_fmt, ChipKind::Prediction) {
                            let cw = pl.width + chip_px * 2.0;
                            header_chips.push(CachedChip {
                                x: pad_x,
                                y: header_center_y - chip_h * 0.5,
                                w: cw,
                                h: chip_h,
                                layout: pl,
                            });
                            left_header_w = cw;
                        }
                    } else {
                        let lay = build_layout(&r.dwrite, &pre_fmt, &comp.preedit);
                        let (pw, ph) = lay
                            .as_ref()
                            .map(|m| (m.width, m.height))
                            .unwrap_or((0.0, 0.0));
                        pre_y = (header_center_y - ph * 0.5).max(pad_y * 0.5);
                        let text_x = pad_x + accent_bar_w + scalef(6.0, dpi);
                        if let Some(ref m) = lay {
                            let pos_u16: u32 = comp
                                .preedit
                                .chars()
                                .take(comp.cursor_pos)
                                .map(|c| c.len_utf16())
                                .sum::<usize>() as u32;
                            let mut cx = 0.0f32;
                            let mut cy = 0.0f32;
                            let mut hm = DWRITE_HIT_TEST_METRICS::default();
                            let ok = unsafe {
                                m.layout
                                    .HitTestTextPosition(pos_u16, false, &mut cx, &mut cy, &mut hm)
                                    .is_ok()
                            };
                            if ok {
                                pre_caret_x = Some(text_x + cx);
                            }
                        }
                        pre_lay = lay;
                        left_header_w = accent_bar_w + scalef(6.0, dpi) + pw;
                    }

                    if comp.simplified_chinese {
                        if let Some(cl) = cached_chip_layout(r, &chip_fmt, ChipKind::Simplified) {
                            right_chips_w += cl.width + chip_px * 2.0;
                            right_chip_layouts.push(cl);
                        }
                    }
                    if !comp.full_width_punct {
                        if let Some(cl) = cached_chip_layout(r, &chip_fmt, ChipKind::HalfPunct) {
                            if !right_chip_layouts.is_empty() {
                                right_chips_w += chip_gap;
                            }
                            right_chips_w += cl.width + chip_px * 2.0;
                            right_chip_layouts.push(cl);
                        }
                    }
                }

                let pre_w = if show_header {
                    let mid_gap = if right_chips_w > 0.0 {
                        scalef(12.0, dpi)
                    } else {
                        scalef(4.0, dpi)
                    };
                    pad_x * 2.0 + left_header_w + mid_gap + right_chips_w
                } else {
                    0.0
                };

                if is_vertical {
                    let mut max_main_w = 0.0f32;
                    let mut max_cmt_w = 0.0f32;
                    let mut cy = pad_y + pre_area_h;
                    for (idx, item) in comp.page_candidates.iter().enumerate() {
                        let lbl = cached_label_layout(r, &small_fmt, &item.label);
                        let txt = build_layout(&r.dwrite, &main_fmt, &item.text);
                        let cmt = if item.comment.is_empty() {
                            None
                        } else {
                            build_layout(&r.dwrite, &cmt_fmt, &item.comment)
                        };
                        let w_lbl = lbl.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let w_txt = txt.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let w_cmt = cmt.as_ref().map(|m| m.width).unwrap_or(0.0);

                        let lbl_x = pad_x + pill_px + scalef(2.0, dpi);
                        let txt_x = lbl_x + w_lbl + lbl_txt_gap_v;
                        let main_col_w =
                            pill_px + scalef(2.0, dpi) + w_lbl + lbl_txt_gap_v + w_txt;
                        max_main_w = max_main_w.max(main_col_w);
                        max_cmt_w = max_cmt_w.max(w_cmt);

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
                            cmt_x: 0.0, // right-aligned below once final_w is known
                        });
                        hits.push(HitRect {
                            left: pad_x as i32,
                            top: cy as i32,
                            right: 0,
                            bottom: (cy + row_h) as i32,
                            action: HitAction::Select(idx),
                        });
                        cy += row_h + row_gap_v;
                    }

                    let cmt_total_w = if max_cmt_w > 0.0 {
                        cmt_gap_v_min + max_cmt_w
                    } else {
                        0.0
                    };
                    let mut max_w = pre_w
                        .max(pad_x * 2.0 + max_main_w + cmt_total_w + pill_px)
                        .max(scalef(180.0, dpi));

                    if comp.has_prev_page || comp.has_next_page {
                        footer_div_y = Some(cy + scalef(2.0, dpi));
                        let nav_y = cy + scalef(6.0, dpi);
                        let nav_h = scalef(metrics.nav_h, dpi);
                        let nav_w = scalef(metrics.nav_btn_w, dpi);
                        let mut nx = pad_x;
                        if comp.has_prev_page {
                            let hit_idx = hits.len();
                            hits.push(HitRect {
                                left: nx as i32,
                                top: nav_y as i32,
                                right: (nx + nav_w) as i32,
                                bottom: (nav_y + nav_h) as i32,
                                action: HitAction::PrevPage,
                            });
                            prev_arrow = Some(CachedArrow {
                                x: nx,
                                y: nav_y,
                                w: nav_w,
                                h: nav_h,
                                hit_idx,
                                glyph: cached_arrow_layout(r, &small_fmt, false),
                            });
                            nx += nav_w + scalef(2.0, dpi);
                        }
                        if comp.total_pages > 1 {
                            let s = format!("{} / {}", comp.page_no + 1, comp.total_pages);
                            if let Some(pl) = build_layout(&r.dwrite, &cmt_fmt, &s) {
                                let pw = pl.width + scalef(10.0, dpi);
                                page_text =
                                    Some((nx, nav_y + (nav_h - pl.height) * 0.5, pw, pl));
                                nx += pw + scalef(2.0, dpi);
                            }
                        }
                        if comp.has_next_page {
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
                                glyph: cached_arrow_layout(r, &small_fmt, true),
                            });
                            nx += nav_w;
                        }
                        max_w = max_w.max(nx + pad_x);
                        cy = nav_y + nav_h;
                    } else {
                        cy = (cy - row_gap_v).max(pad_y + pre_area_h);
                    }
                    let final_w = max_w.ceil().clamp(scalef(90.0, dpi), scalef(1200.0, dpi));
                    let inner_w = final_w - pad_x * 2.0;
                    let right_edge = final_w - pad_x - pill_px;
                    for it in &mut items {
                        it.w = inner_w;
                        if let Some(ref cmt) = it.cmt {
                            it.cmt_x = (right_edge - cmt.width).max(it.txt_x);
                        }
                    }
                    for hr in &mut hits {
                        if matches!(hr.action, HitAction::Select(_)) {
                            hr.right = (final_w - pad_x).round() as i32;
                        }
                    }
                    total_w = final_w;
                    total_h = cy + pad_y;
                } else {
                    let mut cx = pad_x;
                    let row_y = pad_y + pre_area_h;
                    for (idx, item) in comp.page_candidates.iter().enumerate() {
                        let lbl = cached_label_layout(r, &small_fmt, &item.label);
                        let txt = build_layout(&r.dwrite, &main_fmt, &item.text);
                        let cmt = if item.comment.is_empty() {
                            None
                        } else {
                            build_layout(&r.dwrite, &cmt_fmt, &item.comment)
                        };
                        let w_lbl = lbl.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let w_txt = txt.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let c_gap = if cmt.is_some() { cmt_gap_h } else { 0.0 };
                        let w_cmt = cmt.as_ref().map(|m| m.width).unwrap_or(0.0);
                        let pill_w = pill_px * 2.0 + w_lbl + lbl_txt_gap_h + w_txt + c_gap + w_cmt;
                        let lbl_x = cx + pill_px;
                        let txt_x = lbl_x + w_lbl + lbl_txt_gap_h;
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
                        cx += pill_w + pill_gap;
                    }
                    let arrow_w = scalef(metrics.nav_arrow_w, dpi);
                    let page_lay = if comp.total_pages > 1 {
                        let s = format!("{} / {}", comp.page_no + 1, comp.total_pages);
                        build_layout(&r.dwrite, &cmt_fmt, &s)
                    } else {
                        None
                    };
                    let page_w = page_lay
                        .as_ref()
                        .map(|m| m.width + scalef(8.0, dpi))
                        .unwrap_or(0.0);
                    let has_nav = comp.has_prev_page || comp.has_next_page;
                    if has_nav && !comp.page_candidates.is_empty() {
                        cx += scalef(2.0, dpi);
                    }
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
                            glyph: cached_arrow_layout(r, &small_fmt, false),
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
                            glyph: cached_arrow_layout(r, &small_fmt, true),
                        });
                        cx += arrow_w;
                    }
                    total_w = (cx + pad_x - if has_nav { 0.0 } else { pill_gap }).max(pre_w);
                    total_h = if comp.page_candidates.is_empty() {
                        pad_y * 2.0 + pre_area_h
                    } else {
                        row_y + row_h + pad_y
                    };
                }

                // Right-align micro status chips inside the final popup width.
                if !right_chip_layouts.is_empty() {
                    let final_w_est = total_w
                        .ceil()
                        .clamp(scalef(90.0, dpi), scalef(1200.0, dpi));
                    let mut rx = final_w_est - pad_x;
                    for cl in right_chip_layouts.into_iter().rev() {
                        let cw = cl.width + chip_px * 2.0;
                        rx -= cw;
                        header_chips.push(CachedChip {
                            x: rx,
                            y: header_center_y - chip_h * 0.5,
                            w: cw,
                            h: chip_h,
                            layout: cl,
                        });
                        rx -= chip_gap;
                    }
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
            metrics,
            has_header: show_header,
            preedit: pre_lay,
            preedit_y: pre_y,
            preedit_caret_x: pre_caret_x,
            header_chips,
            div_y,
            footer_div_y,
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
        let target_rect = (cx, cy, width, height);
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    if !st.visible || st.last_window_rect != Some(target_rect) {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            cx,
                            cy,
                            width,
                            height,
                            SWP_NOACTIVATE | SWP_NOCOPYBITS | SWP_SHOWWINDOW,
                        );
                        st.last_window_rect = Some(target_rect);
                    }
                    st.visible = true;
                    paint_to_hwnd(st, hwnd);
                }
            }
        });
        // Prevent Windows from immediately dispatching a redundant WM_PAINT after direct draw.
        let _ = ValidateRect(hwnd, None);
    }
}

fn paint_to_hwnd(state: &mut UiState, hwnd: HWND) {
    unsafe {
        let hdc = GetDC(hwnd);
        if !hdc.is_invalid() {
            paint_cached(state, hwnd, hdc);
            let _ = ReleaseDC(hwnd, hdc);
        }
    }
}

fn paint_cached(state: &mut UiState, _hwnd: HWND, target_dc: HDC) {
    let theme = state.theme_preset;
    let is_dark = state.is_dark;
    let os_accent_rgb = state.accent_rgb;
    let is_acrylic = state.acrylic_requested;
    let sys_transparency = state.sys_transparency;
    let hover_idx = state.hover_idx;
    let Some(ref frame) = state.frame else {
        return;
    };
    let width = frame.width.max(1);
    let height = frame.height.max(1);
    let dpi = frame.dpi;
    let metrics = frame.metrics;
    let pad_x = scalef(metrics.pad_x, dpi);

    let Some(ref mut res) = state.res else {
        return;
    };
    let Some((dc_rt, mem_dc)) = ensure_dc_target_and_dib(res, width, height) else {
        return;
    };
    let bind_rc = RECT {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: height as i32,
    };
    if unsafe { dc_rt.BindDC(mem_dc, &bind_rc) }.is_err() {
        return;
    }
    let Ok(rt) = dc_rt.cast::<ID2D1RenderTarget>() else {
        return;
    };
    if !ensure_brushes(
        res,
        &rt,
        theme,
        is_dark,
        os_accent_rgb,
        is_acrylic,
        sys_transparency,
    ) {
        return;
    }
    let Some(ref brushes) = res.brushes else {
        return;
    };

    unsafe {
        // Grayscale AA preserves per-pixel alpha cleanly without ClearType color fringing.
        rt.SetTextAntialiasMode(if is_acrylic {
            D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE
        } else {
            D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE
        });
        rt.BeginDraw();
        // Clear to transparent so the linear gradient brush writes exact premultiplied alpha.
        rt.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
        brushes.bg_grad.SetStartPoint(D2D_POINT_2F { x: 0.0, y: 0.0 });
        brushes.bg_grad.SetEndPoint(D2D_POINT_2F {
            x: 0.0,
            y: height as f32,
        });
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: width as f32,
                bottom: height as f32,
            },
            &brushes.bg_grad,
        );

        let rim_radius = (scalef(metrics.popup_radius, dpi) - 0.5).max(1.0);
        let rim_rect = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 0.5,
                top: 0.5,
                right: (width as f32) - 0.5,
                bottom: (height as f32) - 0.5,
            },
            radiusX: rim_radius,
            radiusY: rim_radius,
        };
        rt.DrawRoundedRectangle(&rim_rect, &brushes.glass_rim, 1.0, None);
        rt.DrawLine(
            D2D_POINT_2F {
                x: rim_radius,
                y: 0.5,
            },
            D2D_POINT_2F {
                x: (width as f32) - rim_radius,
                y: 0.5,
            },
            &brushes.glass_rim,
            1.0,
            None,
        );

        let b_text = &brushes.text;
        let b_muted = &brushes.muted;
        let b_comment = &brushes.comment;
        let b_accent = &brushes.accent;
        let b_divider = &brushes.divider;
        let b_hover = &brushes.hover;
        let b_hov_border = &brushes.hov_border;
        let b_vsel = &brushes.vsel;
        let b_hsel_fg = &brushes.hsel_fg;
        let b_hsel_muted = &brushes.hsel_muted;
        let b_sheen = &brushes.sheen;
        let b_chip_bg = &brushes.chip_bg;
        let b_chip_border = &brushes.chip_border;

        if let Some((use_accent, ref lay)) = frame.toast {
            let dot_d = scalef(metrics.toast_dot_d, dpi);
            let dot_gap = scalef(metrics.toast_dot_gap, dpi);
            let group_w = dot_d + dot_gap + lay.width;
            let start_x = ((width as f32) - group_w) * 0.5;
            let dot_r = dot_d * 0.5;
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: start_x + dot_r,
                        y: (height as f32) * 0.5,
                    },
                    radiusX: dot_r,
                    radiusY: dot_r,
                },
                if use_accent { b_accent } else { b_muted },
            );
            let ty = ((height as f32) - lay.height) * 0.5;
            rt.DrawTextLayout(
                D2D_POINT_2F {
                    x: start_x + dot_d + dot_gap,
                    y: ty,
                },
                &lay.layout,
                if use_accent { b_accent } else { b_text },
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        } else {
            if frame.has_header {
                if let Some(ref pre) = frame.preedit {
                    let bar_w = scalef(metrics.accent_bar_w, dpi);
                    let bar_r = scalef(metrics.accent_bar_r, dpi);
                    let ind_h = scalef(12.0, dpi);
                    let ind_y = frame.preedit_y + (pre.height - ind_h) * 0.5;
                    let ind = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: pad_x,
                            top: ind_y,
                            right: pad_x + bar_w,
                            bottom: ind_y + ind_h,
                        },
                        radiusX: bar_r,
                        radiusY: bar_r,
                    };
                    rt.FillRoundedRectangle(&ind, b_accent);
                    rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: pad_x + bar_w + scalef(6.0, dpi),
                            y: frame.preedit_y,
                        },
                        &pre.layout,
                        b_text,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                    if let Some(cx) = frame.preedit_caret_x {
                        let ch = pre.height.max(scalef(12.0, dpi));
                        rt.DrawLine(
                            D2D_POINT_2F {
                                x: cx,
                                y: frame.preedit_y + scalef(1.0, dpi),
                            },
                            D2D_POINT_2F {
                                x: cx,
                                y: frame.preedit_y + ch - scalef(1.0, dpi),
                            },
                            b_accent,
                            scalef(1.5, dpi),
                            None,
                        );
                    }
                }

                let chip_r = scalef(3.0, dpi);
                for chip in &frame.header_chips {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: chip.x,
                            top: chip.y,
                            right: chip.x + chip.w,
                            bottom: chip.y + chip.h,
                        },
                        radiusX: chip_r,
                        radiusY: chip_r,
                    };
                    rt.FillRoundedRectangle(&rr, b_chip_bg);
                    let border_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: chip.x + 0.5,
                            top: chip.y + 0.5,
                            right: chip.x + chip.w - 0.5,
                            bottom: chip.y + chip.h - 0.5,
                        },
                        radiusX: (chip_r - 0.5).max(1.0),
                        radiusY: (chip_r - 0.5).max(1.0),
                    };
                    rt.DrawRoundedRectangle(&border_rr, b_chip_border, 1.0, None);
                    rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: chip.x + (chip.w - chip.layout.width) * 0.5,
                            y: chip.y + (chip.h - chip.layout.height) * 0.5,
                        },
                        &chip.layout.layout,
                        b_accent,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                }

                rt.DrawLine(
                    D2D_POINT_2F {
                        x: pad_x,
                        y: frame.div_y,
                    },
                    D2D_POINT_2F {
                        x: (width as f32) - pad_x,
                        y: frame.div_y,
                    },
                    b_divider,
                    1.0,
                    None,
                );
            }

            let radius = scalef(metrics.pill_radius, dpi);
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
                    if !it.selected && is_hov {
                        let hov_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: it.x + 0.5,
                                top: it.y + 0.5,
                                right: it.x + it.w - 0.5,
                                bottom: it.y + it.h - 0.5,
                            },
                            radiusX: (radius - 0.5).max(1.0),
                            radiusY: (radius - 0.5).max(1.0),
                        };
                        rt.DrawRoundedRectangle(&hov_rr, b_hov_border, 1.0, None);
                    }
                    if it.selected && !frame.is_vertical {
                        let sheen_inset = radius.min(it.w * 0.45);
                        rt.DrawLine(
                            D2D_POINT_2F {
                                x: it.x + sheen_inset,
                                y: it.y + 0.75,
                            },
                            D2D_POINT_2F {
                                x: it.x + it.w - sheen_inset,
                                y: it.y + 0.75,
                            },
                            b_sheen,
                            1.0,
                            None,
                        );
                    }
                }
                if frame.is_vertical && it.selected {
                    let bar_w = scalef(metrics.accent_bar_w, dpi);
                    let bar_r = scalef(metrics.accent_bar_r, dpi);
                    let bar_h = it.h * metrics.vert_bar_ratio;
                    let bar_y = it.y + (it.h - bar_h) * 0.5;
                    let bar = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: it.x + scalef(2.0, dpi),
                            top: bar_y,
                            right: it.x + scalef(2.0, dpi) + bar_w,
                            bottom: bar_y + bar_h,
                        },
                        radiusX: bar_r,
                        radiusY: bar_r,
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

            if let Some(fdiv_y) = frame.footer_div_y {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: pad_x,
                        y: fdiv_y,
                    },
                    D2D_POINT_2F {
                        x: (width as f32) - pad_x,
                        y: fdiv_y,
                    },
                    b_divider,
                    1.0,
                    None,
                );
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
                    let hov_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: arr.x + 0.5,
                            top: arr.y + 0.5,
                            right: arr.x + arr.w - 0.5,
                            bottom: arr.y + arr.h - 0.5,
                        },
                        radiusX: (r - 0.5).max(1.0),
                        radiusY: (r - 0.5).max(1.0),
                    };
                    rt.DrawRoundedRectangle(&hov_rr, b_hov_border, 1.0, None);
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

        match rt.EndDraw(None, None) {
            Ok(()) => {
                let _ = BitBlt(
                    target_dc,
                    0,
                    0,
                    width as i32,
                    height as i32,
                    mem_dc,
                    0,
                    0,
                    SRCCOPY,
                );
            }
            Err(e) => {
                if e.code().0 == D2DERR_RECREATE_TARGET_HR {
                    res.brushes = None;
                    res.dc_rt = None;
                }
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
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const WM_MOUSEACTIVATE: u32 = 0x0021;
    const WM_TIMER: u32 = 0x0113;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_MOUSEWHEEL: u32 = 0x020A;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const MA_NOACTIVATE: isize = 3;

    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }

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
                    st.sys_transparency = detect_transparency_enabled();
                    st.theme_checked_at = Some(Instant::now());
                    apply_dwm_chrome(
                        hwnd,
                        st.is_dark,
                        st.theme_preset,
                        st.accent_rgb,
                        st.acrylic_requested,
                        st.sys_transparency,
                    );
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
        UI_STATE.with(|cell| {
            if let Ok(mut slot) = cell.try_borrow_mut() {
                if let Some(ref mut st) = *slot {
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        if TrackMouseEvent(&mut tme).is_ok() {
                            st.tracking_mouse = true;
                        }
                    }
                    if !st.toast_only {
                        let new_hov = st.hit_rects.iter().position(|r| {
                            mx >= r.left && mx <= r.right && my >= r.top && my <= r.bottom
                        });
                        if new_hov != st.hover_idx {
                            st.hover_idx = new_hov;
                            paint_to_hwnd(st, hwnd);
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
                    st.tracking_mouse = false;
                    if st.hover_idx.is_some() {
                        st.hover_idx = None;
                        paint_to_hwnd(st, hwnd);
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
        let hdc = BeginPaint(hwnd, &mut ps);
        if !hdc.is_invalid() {
            UI_STATE.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut() {
                    if let Some(ref mut st) = *slot {
                        paint_cached(st, hwnd, hdc);
                    }
                }
            });
        }
        let _ = EndPaint(hwnd, &ps);
        return LRESULT(0);
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_rt_writes_premultiplied_alpha_and_opaque_foreground() {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap() };
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            ..Default::default()
        };
        let dc_rt = unsafe { d2d.CreateDCRenderTarget(&rt_props).unwrap() };
        let dib = DibSurface::new(64, 32).expect("create 32bpp DIB");
        let rc = RECT {
            left: 0,
            top: 0,
            right: 64,
            bottom: 32,
        };
        unsafe {
            dc_rt.BindDC(dib.mem_dc, &rc).unwrap();
            let rt: ID2D1RenderTarget = dc_rt.cast().unwrap();
            let white = rt
                .CreateSolidColorBrush(&rgb_to_d2d(0xFFFFFF, 1.0), None)
                .unwrap();
            rt.BeginDraw();
            rt.Clear(Some(&rgb_to_d2d(0x1A1A1A, 0.72)));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: 32.0,
                    top: 0.0,
                    right: 64.0,
                    bottom: 32.0,
                },
                &white,
            );
            rt.EndDraw(None, None).unwrap();

            let stride = 64usize * 4;
            let left_off = 16 * stride + 8 * 4;
            let right_off = 16 * stride + 48 * 4;
            let left = std::slice::from_raw_parts(dib.bits.add(left_off), 4);
            let right = std::slice::from_raw_parts(dib.bits.add(right_off), 4);
            assert!(
                (180..=188).contains(&left[3]),
                "expected translucent alpha 180..=188, got {:?}",
                left
            );
            assert_eq!(
                right,
                &[255, 255, 255, 255],
                "expected opaque white BGRA pixel"
            );
        }
    }

    #[test]
    fn dib_capacity_policy_is_grow_only_and_avoids_toast_shrink() {
        let (cw, ch) = compute_dib_capacity(180, 42, 0, 0);
        assert!(cw >= 256 && ch >= 64);

        // Small width growth inside existing capacity does NOT reallocate.
        assert_eq!(compute_dib_capacity(181, 42, cw, ch), (cw, ch));
        assert_eq!(compute_dib_capacity(240, 48, cw, ch), (cw, ch));

        // Short-lived toast (42x30) does NOT shrink the DIB.
        assert_eq!(compute_dib_capacity(42, 30, 512, 128), (512, 128));

        // Growing past capacity pads ahead so subsequent keystrokes stay allocation-free.
        let (gw, gh) = compute_dib_capacity(520, 140, 512, 128);
        assert!(gw >= 520 + 64, "expected width headroom, got {gw}");
        assert!(gh >= 140, "expected height >= 140, got {gh}");

        // Only shrink when massively oversized (>2048px wide or >1024px tall and <25% used).
        let (sw, sh) = compute_dib_capacity(200, 48, 2560, 1280);
        assert!((256..2560).contains(&sw));
        assert!((64..1280).contains(&sh));
    }

    #[test]
    fn dc_rt_bind_subrect_on_padded_dib_writes_exact_bounds_and_alpha() {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap() };
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            ..Default::default()
        };
        let dc_rt = unsafe { d2d.CreateDCRenderTarget(&rt_props).unwrap() };
        let (cap_w, cap_h) = compute_dib_capacity(80, 40, 0, 0);
        let dib = DibSurface::new(cap_w, cap_h).expect("create padded 32bpp DIB");
        assert_eq!(dib.cap_w, cap_w);
        assert_eq!(dib.cap_h, cap_h);

        let stride = (dib.cap_w as usize) * 4;
        unsafe {
            // Sentinel fill outside and inside the target sub-rect.
            let all = std::slice::from_raw_parts_mut(dib.bits, stride * (dib.cap_h as usize));
            for px in all.as_chunks_mut::<4>().0 {
                px.copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);
            }

            let logic_w = 80i32;
            let logic_h = 40i32;
            let rc = RECT {
                left: 0,
                top: 0,
                right: logic_w,
                bottom: logic_h,
            };
            dc_rt.BindDC(dib.mem_dc, &rc).unwrap();
            let rt: ID2D1RenderTarget = dc_rt.cast().unwrap();
            let white = rt
                .CreateSolidColorBrush(&rgb_to_d2d(0xFFFFFF, 1.0), None)
                .unwrap();
            rt.BeginDraw();
            rt.Clear(Some(&rgb_to_d2d(0x1A1A1A, 0.72)));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: 40.0,
                    top: 0.0,
                    right: 80.0,
                    bottom: 40.0,
                },
                &white,
            );
            rt.EndDraw(None, None).unwrap();

            // Inside left half (translucent clear)
            let left = std::slice::from_raw_parts(dib.bits.add(20 * stride + 10 * 4), 4);
            assert!(
                (180..=188).contains(&left[3]),
                "expected translucent alpha 180..=188 inside sub-rect, got {:?}",
                left
            );
            // Inside right half (opaque white)
            let right = std::slice::from_raw_parts(dib.bits.add(20 * stride + 79 * 4), 4);
            assert_eq!(right, &[255, 255, 255, 255]);
            // Immediately outside right boundary (x == 80) must remain untouched sentinel.
            let outside_x = std::slice::from_raw_parts(dib.bits.add(20 * stride + 80 * 4), 4);
            assert_eq!(outside_x, &[0x11, 0x22, 0x33, 0x44]);
            // Immediately outside bottom boundary (y == 40) must remain untouched sentinel.
            let outside_y = std::slice::from_raw_parts(dib.bits.add(40 * stride + 10 * 4), 4);
            assert_eq!(outside_y, &[0x11, 0x22, 0x33, 0x44]);

            // Simulate resize to wider sub-rect reusing the same DIB without reallocation.
            let rc2 = RECT {
                left: 0,
                top: 0,
                right: 120,
                bottom: 50,
            };
            dc_rt.BindDC(dib.mem_dc, &rc2).unwrap();
            rt.BeginDraw();
            rt.Clear(Some(&rgb_to_d2d(0x0067C0, 1.0)));
            rt.EndDraw(None, None).unwrap();

            let grown_px = std::slice::from_raw_parts(dib.bits.add(49 * stride + 119 * 4), 4);
            assert_eq!(grown_px, &[0xC0, 0x67, 0x00, 0xFF]);
            let still_outside = std::slice::from_raw_parts(dib.bits.add(49 * stride + 120 * 4), 4);
            assert_eq!(still_outside, &[0x11, 0x22, 0x33, 0x44]);
        }
    }

    #[test]
    fn all_five_themes_resolve_exact_tokens_across_modes() {
        let presets = [
            ("system", ThemePreset::System),
            ("slate", ThemePreset::Slate),
            ("nord", ThemePreset::Nord),
            ("paper", ThemePreset::Paper),
            ("ink", ThemePreset::Ink),
        ];
        for (name, expected) in presets {
            assert_eq!(ThemePreset::from_name(name), expected);
            for is_dark in [true, false] {
                let solid = resolve_theme_palette(expected, is_dark, 0x0067C0, false, true);
                assert_eq!(solid.bg_alpha, 1.0, "{name} solid must be opaque");
                let blur = resolve_theme_palette(expected, is_dark, 0x0067C0, true, true);
                let fallback = resolve_theme_palette(expected, is_dark, 0x0067C0, true, false);
                assert!(blur.bg_alpha < fallback.bg_alpha);
                assert!(fallback.bg_alpha < 1.0);
                assert_ne!(solid.bg_top, solid.bg_bot, "{name} should have subtle vertical gradient");
            }
        }
        assert_eq!(ThemePreset::from_name("unknown"), ThemePreset::System);
        // Spot-check key spec tokens
        let slate_dark = resolve_theme_palette(ThemePreset::Slate, true, 0x60CDFF, false, true);
        assert_eq!(slate_dark.bg_top, 0x243040);
        assert_eq!(slate_dark.bg_bot, 0x1C2634);
        assert_eq!(slate_dark.accent, 0x7CC4FA);
        assert_eq!(slate_dark.hsel_fg, 0x0D1117);

        let nord_dark = resolve_theme_palette(ThemePreset::Nord, true, 0x60CDFF, true, true);
        assert_eq!(nord_dark.bg_top, 0x3B4252);
        assert_eq!(nord_dark.bg_bot, 0x2E3440);
        assert_eq!(nord_dark.accent, 0x88C0D0);
        assert!((nord_dark.bg_alpha - 0.68).abs() < 1e-6);

        let paper_light = resolve_theme_palette(ThemePreset::Paper, false, 0x0067C0, false, true);
        assert_eq!(paper_light.bg_top, 0xFBF8F1);
        assert_eq!(paper_light.accent, 0xB45309);

        let ink_light = resolve_theme_palette(ThemePreset::Ink, false, 0x0067C0, true, false);
        assert_eq!(ink_light.accent, 0x005FB8);
        assert!((ink_light.bg_alpha - 0.90).abs() < 1e-6);

        // Auto foreground selection threshold (> 160) for System accent
        let sys_bright = resolve_theme_palette(ThemePreset::System, true, 0x60CDFF, false, true);
        assert_eq!(sys_bright.hsel_fg, 0x0D1117);
        let sys_deep = resolve_theme_palette(ThemePreset::System, false, 0x0067C0, false, true);
        assert_eq!(sys_deep.hsel_fg, 0xFFFFFF);
    }

    #[test]
    fn both_density_presets_match_design_spec_metrics() {
        let comf = density_metrics(DensityPreset::from_name("comfortable"));
        let comp = density_metrics(DensityPreset::from_name("compact"));
        assert_eq!(DensityPreset::from_name("anything-else"), DensityPreset::Comfortable);
        assert_eq!(comf.pad_x, 12.0);
        assert_eq!(comf.pad_y, 9.0);
        assert_eq!(comf.pill_radius, 6.0);
        assert_eq!(comf.row_h_extra, 12.0);
        assert_eq!(comp.pad_x, 8.0);
        assert_eq!(comp.pad_y, 6.0);
        assert_eq!(comp.pill_radius, 4.0);
        assert_eq!(comp.row_h_extra, 7.0);
        assert!(comp.row_h_extra < comf.row_h_extra);
        assert!(comp.pre_h_extra < comf.pre_h_extra);
        assert_eq!(comf.toast_w, 54.0);
        assert_eq!(comf.toast_h, 32.0);
    }

    #[test]
    fn linear_gradient_acrylic_render_produces_exact_premultiplied_alpha() {
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap() };
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            ..Default::default()
        };
        let dc_rt = unsafe { d2d.CreateDCRenderTarget(&rt_props).unwrap() };
        let dib = DibSurface::new(64, 64).expect("create DIB");
        let rc = RECT {
            left: 0,
            top: 0,
            right: 64,
            bottom: 64,
        };
        let pal = resolve_theme_palette(ThemePreset::Slate, true, 0x60CDFF, true, true);
        unsafe {
            dc_rt.BindDC(dib.mem_dc, &rc).unwrap();
            let rt: ID2D1RenderTarget = dc_rt.cast().unwrap();
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: rgb_to_d2d(pal.bg_top, pal.bg_alpha),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: rgb_to_d2d(pal.bg_bot, pal.bg_alpha),
                },
            ];
            let col = rt
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .unwrap();
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x: 0.0, y: 0.0 },
                endPoint: D2D_POINT_2F { x: 0.0, y: 64.0 },
            };
            let grad = rt.CreateLinearGradientBrush(&props, None, &col).unwrap();
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            rt.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: 64.0,
                    bottom: 64.0,
                },
                &grad,
            );
            rt.EndDraw(None, None).unwrap();

            let stride = 64usize * 4;
            let top = std::slice::from_raw_parts(dib.bits.add(32 * 4), 4);
            let bot = std::slice::from_raw_parts(dib.bits.add(63 * stride + 32 * 4), 4);
            let expected_a = (pal.bg_alpha * 255.0).round() as i32;
            assert!(
                (top[3] as i32 - expected_a).abs() <= 2,
                "expected top alpha ~{expected_a}, got {:?}",
                top
            );
            assert!(
                (bot[3] as i32 - expected_a).abs() <= 2,
                "expected bot alpha ~{expected_a}, got {:?}",
                bot
            );
            // Top blue channel (Slate bg_top=0x243040) should be brighter than bottom (bg_bot=0x1C2634).
            assert!(top[0] > bot[0], "expected gradient top > bot, got top={top:?} bot={bot:?}");
        }
    }
}
