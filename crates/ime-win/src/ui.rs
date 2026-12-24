//! Native Windows 11 Light/Dark rounded candidate window rendered via Win32 GDI + DWM.
//! Caches GDI fonts per DPI, listens to `WM_SETTINGCHANGE` for theme changes,
//! clamps to monitor work area, renders `‹ ›` arrows and comments, and supports mouse click selection.

use crate::guids::IME_CLASS_NAME;
use ime_core::CompositionState;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::{Mutex, OnceLock};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, GetDC, GetDeviceCaps, GetMonitorInfoW,
    GetTextExtentPoint32W, InvalidateRect, MonitorFromPoint, ReleaseDC, RoundRect, SelectObject,
    SetBkMode, SetTextColor, TextOutW, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    FF_DONTCARE, FW_BOLD, FW_NORMAL, HFONT, LOGPIXELSX, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, KillTimer, RegisterClassExW, SetTimer, SetWindowPos,
    ShowWindow, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

struct HitRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    digit_vk: u16,
}

struct UiState {
    hwnd: isize,
    comp: CompositionState,
    is_dark: bool,
    accent_color: u32,
    toast_only: bool,
    toast_text: String,
    main_font: isize,
    small_font: isize,
    bold_font: isize,
    cached_dpi: i32,
    cached_font_size: u16,
    hit_rects: Vec<HitRect>,
}

static UI_STATE: OnceLock<Mutex<UiState>> = OnceLock::new();
const TOAST_TIMER_ID: usize = 1;

fn detect_accent_color() -> u32 {
    let mut val: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("ColorizationColor"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    if status.is_ok() {
        // Convert ARGB (0xAARRGGBB) to Win32 COLORREF (0x00BBGGRR)
        let r = (val >> 16) & 0xFF;
        let g = (val >> 8) & 0xFF;
        let b = val & 0xFF;
        (b << 16) | (g << 8) | r
    } else {
        0x00D47800 // Windows blue (#0078D4)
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
    if status.is_ok() {
        val == 0
    } else {
        false
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn scale(px: i32, dpi: i32) -> i32 {
    ((px as f32) * (dpi as f32) / 96.0).round() as i32
}

unsafe fn ensure_fonts(state: &mut UiState, hwnd: HWND) -> (HFONT, HFONT, HFONT, i32) {
    let hdc = GetDC(hwnd);
    let dpi = if !hdc.0.is_null() {
        let d = GetDeviceCaps(hdc, LOGPIXELSX);
        let _ = ReleaseDC(hwnd, hdc);
        if d > 0 { d } else { 96 }
    } else {
        96
    };
    let fsize = state.comp.font_size.clamp(13, 24);

    if state.cached_dpi != dpi
        || state.cached_font_size != fsize
        || state.main_font == 0
        || state.small_font == 0
        || state.bold_font == 0
    {
        if state.main_font != 0 {
            let _ = DeleteObject(HFONT(state.main_font as *mut c_void));
        }
        if state.small_font != 0 {
            let _ = DeleteObject(HFONT(state.small_font as *mut c_void));
        }
        if state.bold_font != 0 {
            let _ = DeleteObject(HFONT(state.bold_font as *mut c_void));
        }
        let main = CreateFontW(
            -scale(fsize as i32, dpi),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            FF_DONTCARE.0 as u32,
            w!("Noto Sans HK"),
        );
        let small = CreateFontW(
            -scale((fsize.saturating_sub(4)).max(10) as i32, dpi),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            FF_DONTCARE.0 as u32,
            w!("Noto Sans HK"),
        );
        let bold = CreateFontW(
            -scale(13, dpi),
            0,
            0,
            0,
            FW_BOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            FF_DONTCARE.0 as u32,
            w!("Segoe UI"),
        );
        state.main_font = main.0 as isize;
        state.small_font = small.0 as isize;
        state.bold_font = bold.0 as isize;
        state.cached_dpi = dpi;
        state.cached_font_size = fsize;
    }
    (
        HFONT(state.main_font as *mut c_void),
        HFONT(state.small_font as *mut c_void),
        HFONT(state.bold_font as *mut c_void),
        dpi,
    )
}

unsafe fn measure_width(hdc: windows::Win32::Graphics::Gdi::HDC, text: &str) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let w = to_wide(text);
    let mut sz = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &w[..w.len() - 1], &mut sz);
    sz.cx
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
    let margin = scale(4, dpi);
    let mut cx = x;
    let mut cy = y;
    if cy + height > work.bottom - margin {
        // Flip above caret line when overflowing bottom edge
        cy = (y - height - scale(28, dpi)).max(work.top + margin);
    }
    if cx + width > work.right - margin {
        cx = (work.right - width - margin).max(work.left + margin);
    }
    if cx < work.left + margin {
        cx = work.left + margin;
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
        let class_name = to_wide(IME_CLASS_NAME);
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
                200,
                36,
                HWND::default(),
                None,
                hinstance,
                None,
            )
            .unwrap_or_default()
        };
        // Enable Windows 11 rounded corners when supported
        let corner = DWMWCP_ROUNDSMALL;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const c_void,
                size_of::<i32>() as u32,
            );
        }
        Mutex::new(UiState {
            hwnd: hwnd.0 as isize,
            comp: CompositionState::default(),
            is_dark: detect_dark_mode(),
            accent_color: detect_accent_color(),
            toast_only: false,
            toast_text: String::new(),
            main_font: 0,
            small_font: 0,
            bold_font: 0,
            cached_dpi: 0,
            cached_font_size: 16,
            hit_rects: Vec::with_capacity(8),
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
                unsafe {
                    let hwnd = HWND(guard.hwnd as *mut c_void);
                    let _ = KillTimer(hwnd, TOAST_TIMER_ID);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
        }
    }
}

/// Show a brief rounded `JY` / `EN` mode badge on Shift toggle.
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
            let (_, _, _, dpi) = unsafe { ensure_fonts(&mut guard, hwnd) };
            dpi
        } else {
            return;
        }
    } else {
        return;
    };
    let w = scale(44, dpi);
    let h = scale(32, dpi);
    unsafe {
        let (cx, cy) = clamp_to_monitor(x, y, w, h, dpi);
        let _ = SetWindowPos(hwnd, None, cx, cy, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(hwnd, None, false);
        let _ = SetTimer(hwnd, TOAST_TIMER_ID, 600, None);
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
            let (main_font, small_font, _, dpi) = unsafe { ensure_fonts(&mut guard, hwnd) };
            let hdc = unsafe { GetDC(hwnd) };
            let pad_x = scale(10, dpi);
            let pill_pad = scale(6, dpi);
            let gap = scale(6, dpi);
            let is_vertical = guard.comp.candidate_layout == "vertical";
            let row_h = scale((guard.comp.font_size.clamp(13, 24) as i32) + 12, dpi);
            let pre_h = if show_preedit { scale(24, dpi) } else { 0 };
            let mut total_w = pad_x * 2;
            let mut total_h = pre_h + scale(10, dpi);
            let mut preedit_w = 0;

            let mut hits: Vec<HitRect> = Vec::with_capacity(guard.comp.page_candidates.len());
            if !hdc.0.is_null() {
                unsafe {
                    let old = SelectObject(hdc, small_font);
                    if show_preedit {
                        preedit_w = pad_x + measure_width(hdc, &guard.comp.preedit) + pad_x;
                    }
                    if is_vertical {
                        let mut max_w = preedit_w.max(scale(150, dpi));
                        let mut cy = pre_h + scale(4, dpi);
                        for item in &guard.comp.page_candidates {
                            let _ = SelectObject(hdc, small_font);
                            let lbl = format!("{} ", item.label);
                            let w_lbl = measure_width(hdc, &lbl);
                            let _ = SelectObject(hdc, main_font);
                            let w_txt = measure_width(hdc, &item.text);
                            let mut w_cmt = 0;
                            if !item.comment.is_empty() {
                                let _ = SelectObject(hdc, small_font);
                                let cmt = format!(" {}", item.comment);
                                w_cmt = measure_width(hdc, &cmt);
                            }
                            let pill_w = pill_pad + w_lbl + w_txt + w_cmt + pill_pad;
                            max_w = max_w.max(pad_x + pill_w + pad_x);
                            if let Some(digit) = item.label.bytes().next() {
                                if (b'1'..=b'8').contains(&digit) {
                                    hits.push(HitRect {
                                        left: pad_x,
                                        top: cy,
                                        right: max_w,
                                        bottom: cy + row_h,
                                        digit_vk: digit as u16,
                                    });
                                }
                            }
                            cy += row_h + scale(2, dpi);
                        }
                        for hr in &mut hits {
                            hr.right = max_w - pad_x;
                        }
                        total_w = max_w;
                        total_h = cy + scale(4, dpi);
                    } else {
                        let mut cx = pad_x;
                        if guard.comp.has_prev_page {
                            cx += measure_width(hdc, "‹") + gap;
                        }
                        for item in &guard.comp.page_candidates {
                            let start_x = cx;
                            let _ = SelectObject(hdc, small_font);
                            let lbl = format!("{} ", item.label);
                            let w_lbl = measure_width(hdc, &lbl);

                            let _ = SelectObject(hdc, main_font);
                            let w_txt = measure_width(hdc, &item.text);

                            let mut w_cmt = 0;
                            if !item.comment.is_empty() {
                                let _ = SelectObject(hdc, small_font);
                                let cmt = format!(" {}", item.comment);
                                w_cmt = measure_width(hdc, &cmt);
                            }
                            let pill_w = pill_pad + w_lbl + w_txt + w_cmt + pill_pad;
                            if let Some(digit) = item.label.bytes().next() {
                                if (b'1'..=b'8').contains(&digit) {
                                    hits.push(HitRect {
                                        left: start_x,
                                        top: pre_h,
                                        right: start_x + pill_w,
                                        bottom: pre_h + row_h + scale(8, dpi),
                                        digit_vk: digit as u16,
                                    });
                                }
                            }
                            cx += pill_w + gap;
                        }
                        if guard.comp.has_next_page {
                            let _ = SelectObject(hdc, small_font);
                            cx += measure_width(hdc, "›") + gap;
                        }
                        total_w = (cx + pad_x - gap).max(preedit_w);
                        total_h = if guard.comp.page_candidates.is_empty() {
                            pre_h + scale(6, dpi)
                        } else {
                            pre_h + row_h + scale(10, dpi)
                        };
                    }
                    SelectObject(hdc, old);
                    let _ = ReleaseDC(hwnd, hdc);
                }
            }
            guard.hit_rects = hits;
            (total_w.clamp(scale(80, dpi), scale(1200, dpi)), total_h, dpi)
        } else {
            return;
        }
    } else {
        return;
    };

    unsafe {
        let (cx, cy) = clamp_to_monitor(x, y, width, height, dpi);
        let _ = SetWindowPos(hwnd, None, cx, cy, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(hwnd, None, false);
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
    const WM_TIMER: u32 = 0x0113;
    const WM_LBUTTONDOWN: u32 = 0x0201;

    if msg == WM_SETTINGCHANGE {
        if let Some(mutex) = UI_STATE.get() {
            if let Ok(mut guard) = mutex.lock() {
                guard.is_dark = detect_dark_mode();
                guard.accent_color = detect_accent_color();
            }
        }
        return LRESULT(0);
    }

    if msg == WM_TIMER && wparam.0 == TOAST_TIMER_ID {
        let _ = KillTimer(hwnd, TOAST_TIMER_ID);
        let _ = ShowWindow(hwnd, SW_HIDE);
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
        let screen_hdc = BeginPaint(hwnd, &mut ps);
        if let Some(mutex) = UI_STATE.get() {
            if let Ok(mut guard) = mutex.lock() {
                let mut rc = RECT::default();
                rc.right = ps.rcPaint.right.max(1);
                rc.bottom = ps.rcPaint.bottom.max(1);

                // Offscreen GDI double buffer to prevent flicker during fast typing
                let mem_dc = CreateCompatibleDC(screen_hdc);
                let mem_bmp = CreateCompatibleBitmap(screen_hdc, rc.right, rc.bottom);
                let old_bmp = SelectObject(mem_dc, mem_bmp);
                let hdc = if !mem_dc.0.is_null() && !mem_bmp.0.is_null() {
                    mem_dc
                } else {
                    screen_hdc
                };

                let (main_font, small_font, bold_font, dpi) = ensure_fonts(&mut guard, hwnd);

                let (bg, border, text_col, label_col, comment_col, hilite_bg, hilite_text) =
                    if guard.is_dark {
                        (
                            COLORREF(0x002C2C2C),
                            COLORREF(0x00454545),
                            COLORREF(0x00FFFFFF),
                            COLORREF(0x00B0B0B0),
                            COLORREF(0x00909090),
                            COLORREF(guard.accent_color),
                            COLORREF(0x00FFFFFF),
                        )
                    } else {
                        (
                            COLORREF(0x00F9F9F9),
                            COLORREF(0x00E0E0E0),
                            COLORREF(0x001A1A1A),
                            COLORREF(0x00707070),
                            COLORREF(0x00888888),
                            COLORREF(guard.accent_color),
                            COLORREF(0x00FFFFFF),
                        )
                    };

                let bg_brush = CreateSolidBrush(bg);
                let border_pen = CreatePen(PS_SOLID, 1, border);
                let old_brush = SelectObject(hdc, bg_brush);
                let old_pen = SelectObject(hdc, border_pen);
                let _ = RoundRect(hdc, 0, 0, rc.right, rc.bottom, scale(10, dpi), scale(10, dpi));
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);
                let _ = DeleteObject(bg_brush);
                let _ = DeleteObject(border_pen);

                let _ = SetBkMode(hdc, TRANSPARENT);
                let old_font = SelectObject(hdc, small_font);

                if guard.toast_only {
                    let _ = SelectObject(hdc, bold_font);
                    let _ = SetTextColor(hdc, text_col);
                    let tw = measure_width(hdc, &guard.toast_text);
                    let tx = (rc.right - tw) / 2;
                    let ty = (rc.bottom - scale(16, dpi)) / 2;
                    let wtxt = to_wide(&guard.toast_text);
                    let _ = TextOutW(hdc, tx, ty, &wtxt[..wtxt.len() - 1]);
                } else {
                    let pad_x = scale(10, dpi);
                    let pill_pad = scale(6, dpi);
                    let gap = scale(6, dpi);
                    let is_vertical = guard.comp.candidate_layout == "vertical";
                    let row_h = scale((guard.comp.font_size.clamp(13, 24) as i32) + 12, dpi);
                    let show_preedit = !guard.comp.preedit.is_empty() && !guard.comp.is_prediction;
                    let pre_h = if show_preedit {
                        let _ = SetTextColor(hdc, text_col);
                        let pre_w = to_wide(&guard.comp.preedit);
                        let _ = TextOutW(hdc, pad_x, scale(4, dpi), &pre_w[..pre_w.len() - 1]);
                        scale(24, dpi)
                    } else {
                        0
                    };

                    if is_vertical {
                        let mut cy = pre_h + scale(4, dpi);
                        for (idx, item) in guard.comp.page_candidates.iter().enumerate() {
                            let is_hilited = idx == guard.comp.highlighted_index;
                            let lbl = format!("{} ", item.label);
                            let cmt = if item.comment.is_empty() {
                                String::new()
                            } else {
                                format!(" {}", item.comment)
                            };
                            if is_hilited {
                                let hb = CreateSolidBrush(hilite_bg);
                                let hp = CreatePen(PS_SOLID, 0, hilite_bg);
                                let ob = SelectObject(hdc, hb);
                                let op = SelectObject(hdc, hp);
                                let _ = RoundRect(
                                    hdc,
                                    pad_x,
                                    cy,
                                    rc.right - pad_x,
                                    cy + row_h,
                                    scale(6, dpi),
                                    scale(6, dpi),
                                );
                                SelectObject(hdc, ob);
                                SelectObject(hdc, op);
                                let _ = DeleteObject(hb);
                                let _ = DeleteObject(hp);
                            }
                            let mut tx = pad_x + pill_pad;
                            let _ = SelectObject(hdc, small_font);
                            let _ = SetTextColor(hdc, if is_hilited { hilite_text } else { label_col });
                            let lbl_w = to_wide(&lbl);
                            let _ = TextOutW(hdc, tx, cy + scale(7, dpi), &lbl_w[..lbl_w.len() - 1]);
                            tx += measure_width(hdc, &lbl);

                            let _ = SelectObject(hdc, main_font);
                            let _ = SetTextColor(hdc, if is_hilited { hilite_text } else { text_col });
                            let txt_w = to_wide(&item.text);
                            let _ = TextOutW(hdc, tx, cy + scale(4, dpi), &txt_w[..txt_w.len() - 1]);
                            tx += measure_width(hdc, &item.text);

                            if !cmt.is_empty() {
                                let _ = SelectObject(hdc, small_font);
                                let _ = SetTextColor(hdc, if is_hilited { hilite_text } else { comment_col });
                                let cmt_w = to_wide(&cmt);
                                let _ = TextOutW(hdc, tx, cy + scale(7, dpi), &cmt_w[..cmt_w.len() - 1]);
                            }
                            cy += row_h + scale(2, dpi);
                        }
                    } else {
                        let mut cx = pad_x;
                        let cy_main = pre_h + scale(8, dpi);
                        let cy_small = pre_h + scale(11, dpi);

                        if guard.comp.has_prev_page {
                            let _ = SetTextColor(hdc, label_col);
                            let g = to_wide("‹");
                            let _ = TextOutW(hdc, cx, cy_small, &g[..g.len() - 1]);
                            cx += measure_width(hdc, "‹") + gap;
                        }

                        for (idx, item) in guard.comp.page_candidates.iter().enumerate() {
                            let is_hilited = idx == guard.comp.highlighted_index;
                            let lbl = format!("{} ", item.label);
                            let cmt = if item.comment.is_empty() {
                                String::new()
                            } else {
                                format!(" {}", item.comment)
                            };

                            let _ = SelectObject(hdc, small_font);
                            let w_lbl = measure_width(hdc, &lbl);
                            let w_cmt = measure_width(hdc, &cmt);

                            let _ = SelectObject(hdc, main_font);
                            let w_txt = measure_width(hdc, &item.text);

                            let pill_w = pill_pad + w_lbl + w_txt + w_cmt + pill_pad;
                            if is_hilited {
                                let hb = CreateSolidBrush(hilite_bg);
                                let hp = CreatePen(PS_SOLID, 0, hilite_bg);
                                let ob = SelectObject(hdc, hb);
                                let op = SelectObject(hdc, hp);
                                let _ = RoundRect(
                                    hdc,
                                    cx,
                                    pre_h + scale(4, dpi),
                                    cx + pill_w,
                                    pre_h + row_h + scale(4, dpi),
                                    scale(6, dpi),
                                    scale(6, dpi),
                                );
                                SelectObject(hdc, ob);
                                SelectObject(hdc, op);
                                let _ = DeleteObject(hb);
                                let _ = DeleteObject(hp);
                            }

                            let mut tx = cx + pill_pad;
                            let _ = SelectObject(hdc, small_font);
                            let _ = SetTextColor(hdc, if is_hilited { hilite_text } else { label_col });
                            let lbl_w = to_wide(&lbl);
                            let _ = TextOutW(hdc, tx, cy_small, &lbl_w[..lbl_w.len() - 1]);
                            tx += w_lbl;

                            let _ = SelectObject(hdc, main_font);
                            let _ = SetTextColor(hdc, if is_hilited { hilite_text } else { text_col });
                            let txt_w = to_wide(&item.text);
                            let _ = TextOutW(hdc, tx, cy_main, &txt_w[..txt_w.len() - 1]);
                            tx += w_txt;

                            if !cmt.is_empty() {
                                let _ = SelectObject(hdc, small_font);
                                let _ = SetTextColor(hdc, if is_hilited { hilite_text } else { comment_col });
                                let cmt_w = to_wide(&cmt);
                                let _ = TextOutW(hdc, tx, cy_small, &cmt_w[..cmt_w.len() - 1]);
                            }

                            cx += pill_w + gap;
                        }

                        if guard.comp.has_next_page {
                            let _ = SelectObject(hdc, small_font);
                            let _ = SetTextColor(hdc, label_col);
                            let g = to_wide("›");
                            let _ = TextOutW(hdc, cx, cy_small, &g[..g.len() - 1]);
                        }
                    }
                }

                SelectObject(hdc, old_font);
                if hdc == mem_dc {
                    let _ = BitBlt(screen_hdc, 0, 0, rc.right, rc.bottom, mem_dc, 0, 0, SRCCOPY);
                    SelectObject(mem_dc, old_bmp);
                    let _ = DeleteObject(mem_bmp);
                    let _ = DeleteDC(mem_dc);
                }
            }
        }
        let _ = EndPaint(hwnd, &ps);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
