//! Windows 11 taskbar IME indicator (`中` / `英`) + project icon quick-menu
//! implemented via TSF `ITfLangBarItemButton` (`GUID_LBI_INPUTMODE` + menu button).

use crate::guids::CLSID_JYUTIME;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::{implement, w, Interface, Result, BSTR, GUID, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, E_FAIL, HINSTANCE, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    DrawTextW, SelectObject, SetBkColor, SetBkMode, SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
    DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_BOLD, HBITMAP, HGDIOBJ, OPAQUE,
    OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::TextServices::{
    ITfLangBarItemButton, ITfLangBarItemButton_Impl, ITfLangBarItemSink, ITfLangBarItem_Impl,
    ITfMenu, ITfSource, ITfSource_Impl, TfLBIClick, TF_LANGBARITEMINFO, TF_LBI_CLK_LEFT,
    TF_LBI_CLK_RIGHT, TF_LBI_ICON, TF_LBI_STYLE_BTN_BUTTON, TF_LBI_STYLE_BTN_MENU,
    TF_LBI_STYLE_SHOWNINTRAY, TF_LBI_TOOLTIP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CopyIcon, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu,
    GetCursorPos, GetForegroundWindow, SetForegroundWindow, TrackPopupMenuEx, HICON, ICONINFO,
    MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
};

/// Standard TSF `GUID_LBI_INPUTMODE` so Windows 11 places the mode indicator (`中` / `英`)
/// directly in the taskbar tray.
pub const GUID_LBI_INPUTMODE: GUID = GUID::from_u128(0x2c77a81e_41cc_4178_a3a7_5f8a987568e6);

const MENU_ID_SETTINGS: u32 = 1;
const MENU_ID_DEPLOY: u32 = 2;
const MENU_ID_TOGGLE: u32 = 3;
const MENU_ID_RELOAD: u32 = 4;
const SINK_COOKIE: u32 = 1;

pub struct LangBarShared {
    pub ascii_mode: AtomicBool,
    pub pending_toggle: AtomicBool,
    pub pending_reload: AtomicBool,
    module_dir: PathBuf,
    user_dir: PathBuf,
}

impl LangBarShared {
    pub fn new(_hinstance: HINSTANCE, module_dir: PathBuf, user_dir: PathBuf) -> Self {
        Self {
            ascii_mode: AtomicBool::new(false),
            pending_toggle: AtomicBool::new(false),
            pending_reload: AtomicBool::new(false),
            module_dir,
            user_dir,
        }
    }

    pub fn launch_settings(&self) {
        let exe = self.module_dir.join("jyutime-settings.exe");
        if exe.is_file() {
            let _ = std::process::Command::new(&exe)
                .current_dir(&self.module_dir)
                .spawn();
        }
    }

    pub fn trigger_deploy(&self) {
        let _ = std::fs::create_dir_all(&self.user_dir);
        let stamp = self.user_dir.join("deploy.stamp");
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let _ = std::fs::write(stamp, ts.to_string());
        self.pending_reload.store(true, Ordering::Relaxed);
    }

    fn handle_menu_cmd(&self, wid: u32, btn: Option<&LangBarButton_Impl>) {
        match wid {
            MENU_ID_SETTINGS => self.launch_settings(),
            MENU_ID_DEPLOY => self.trigger_deploy(),
            MENU_ID_TOGGLE => {
                let prev = self.ascii_mode.load(Ordering::Relaxed);
                self.ascii_mode.store(!prev, Ordering::Relaxed);
                self.pending_toggle.store(true, Ordering::Relaxed);
                if let Some(b) = btn {
                    b.notify_update();
                }
            }
            MENU_ID_RELOAD => {
                self.pending_reload.store(true, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    fn show_fallback_popup(&self, pt: &POINT, btn: Option<&LangBarButton_Impl>) {
        unsafe {
            let Ok(hmenu) = CreatePopupMenu() else {
                return;
            };
            let add = |id: usize, text: &str| {
                let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                let _ = AppendMenuW(hmenu, MF_STRING, id, PCWSTR(w.as_ptr()));
            };
            add(MENU_ID_SETTINGS as usize, "開啟 JyutIME 設定…");
            add(MENU_ID_DEPLOY as usize, "重新部署 JyutIME (熱重載詞庫與設定)");
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            add(MENU_ID_TOGGLE as usize, "切換中／英文模式 (Shift)");
            add(MENU_ID_RELOAD as usize, "重新載入設定");

            let mut pos = *pt;
            if pos.x == 0 && pos.y == 0 {
                let _ = GetCursorPos(&mut pos);
            }
            let fg = GetForegroundWindow();
            if !fg.0.is_null() {
                let _ = SetForegroundWindow(fg);
            }
            let cmd = TrackPopupMenuEx(
                hmenu,
                (TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_BOTTOMALIGN).0,
                pos.x,
                pos.y,
                HWND::default(),
                None,
            );
            let _ = DestroyMenu(hmenu);
            if cmd.0 > 0 {
                self.handle_menu_cmd(cmd.0 as u32, btn);
            }
        }
    }
}

struct LangBarSinkSlot {
    sink: Option<ITfLangBarItemSink>,
}

/// Primary `中` / `英` mode indicator button (`GUID_LBI_INPUTMODE`).
#[implement(ITfLangBarItemButton, ITfSource)]
pub struct LangBarButton {
    shared: Arc<LangBarShared>,
    sink_slot: RefCell<LangBarSinkSlot>,
}

impl LangBarButton {
    pub fn new(shared: Arc<LangBarShared>) -> Self {
        Self {
            shared,
            sink_slot: RefCell::new(LangBarSinkSlot { sink: None }),
        }
    }

    pub fn notify_update(&self) {
        let sink = self
            .sink_slot
            .try_borrow()
            .ok()
            .and_then(|s| s.sink.clone());
        if let Some(sink) = sink {
            unsafe {
                let _ = sink.OnUpdate(TF_LBI_ICON | TF_LBI_TOOLTIP);
            }
        }
    }

    fn toggle_from_ui(&self) {
        let prev = self.shared.ascii_mode.load(Ordering::Relaxed);
        self.shared.ascii_mode.store(!prev, Ordering::Relaxed);
        self.shared.pending_toggle.store(true, Ordering::Relaxed);
        self.notify_update();
    }
}

impl ITfLangBarItem_Impl for LangBarButton_Impl {
    fn GetInfo(&self, pinfo: *mut TF_LANGBARITEMINFO) -> Result<()> {
        if pinfo.is_null() {
            return Err(E_FAIL.into());
        }
        unsafe {
            let info = &mut *pinfo;
            info.clsidService = CLSID_JYUTIME;
            info.guidItem = GUID_LBI_INPUTMODE;
            info.dwStyle =
                TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_BTN_MENU | TF_LBI_STYLE_SHOWNINTRAY;
            info.ulSort = 0;
            info.szDescription.fill(0);
            let max_len = info.szDescription.len() - 1;
            for (dst, ch) in info.szDescription[..max_len]
                .iter_mut()
                .zip("JyutIME 中／英模式".encode_utf16())
            {
                *dst = ch;
            }
        }
        Ok(())
    }

    fn GetStatus(&self) -> Result<u32> {
        Ok(0)
    }

    fn Show(&self, _fshow: BOOL) -> Result<()> {
        Ok(())
    }

    fn GetTooltipString(&self) -> Result<BSTR> {
        let ascii = self.shared.ascii_mode.load(Ordering::Relaxed);
        let tip = if ascii {
            "JyutIME：英文模式（左鍵切換，右鍵選單）"
        } else {
            "JyutIME：中文模式（左鍵切換，右鍵選單）"
        };
        Ok(BSTR::from(tip))
    }
}

impl ITfLangBarItemButton_Impl for LangBarButton_Impl {
    fn OnClick(&self, click: TfLBIClick, pt: &POINT, _prcarea: *const RECT) -> Result<()> {
        if click == TF_LBI_CLK_LEFT {
            self.toggle_from_ui();
        } else if click == TF_LBI_CLK_RIGHT {
            self.shared.show_fallback_popup(pt, Some(self));
        }
        Ok(())
    }

    fn InitMenu(&self, pmenu: Option<&ITfMenu>) -> Result<()> {
        let Some(menu) = pmenu else {
            return Ok(());
        };
        populate_tsf_menu(menu);
        Ok(())
    }

    fn OnMenuSelect(&self, wid: u32) -> Result<()> {
        self.shared.handle_menu_cmd(wid, Some(self));
        Ok(())
    }

    fn GetIcon(&self) -> Result<HICON> {
        let ascii = self.shared.ascii_mode.load(Ordering::Relaxed);
        let light_taskbar = is_system_light_theme_cached();
        let icon = cached_glyph_icon(ascii, light_taskbar);
        if icon.0.is_null() {
            Err(E_FAIL.into())
        } else {
            Ok(icon)
        }
    }

    fn GetText(&self) -> Result<BSTR> {
        let ascii = self.shared.ascii_mode.load(Ordering::Relaxed);
        Ok(BSTR::from(if ascii { "英" } else { "中" }))
    }
}

impl ITfSource_Impl for LangBarButton_Impl {
    fn AdviseSink(&self, riid: *const GUID, punk: Option<&windows::core::IUnknown>) -> Result<u32> {
        advise_langbar_sink(&self.sink_slot, riid, punk)
    }

    fn UnadviseSink(&self, dwcookie: u32) -> Result<()> {
        unadvise_langbar_sink(&self.sink_slot, dwcookie)
    }
}

fn populate_tsf_menu(menu: &ITfMenu) {
    unsafe {
        let add = |id: u32, text: &str| {
            let w: Vec<u16> = text.encode_utf16().collect();
            let _ = menu.AddMenuItem(
                id,
                0,
                HBITMAP::default(),
                HBITMAP::default(),
                &w,
                std::ptr::null_mut(),
            );
        };
        add(MENU_ID_SETTINGS, "開啟 JyutIME 設定…");
        add(MENU_ID_DEPLOY, "重新部署 JyutIME");
        add(MENU_ID_TOGGLE, "切換中／英文模式 (Shift)");
        add(MENU_ID_RELOAD, "重新載入設定");
    }
}

fn advise_langbar_sink(
    slot_cell: &RefCell<LangBarSinkSlot>,
    riid: *const GUID,
    punk: Option<&windows::core::IUnknown>,
) -> Result<u32> {
    if riid.is_null() {
        return Err(E_FAIL.into());
    }
    let Some(unk) = punk else {
        return Err(E_FAIL.into());
    };
    unsafe {
        if *riid != ITfLangBarItemSink::IID {
            return Err(windows::Win32::Foundation::E_NOINTERFACE.into());
        }
        let sink: ITfLangBarItemSink = unk.cast()?;
        if let Ok(mut slot) = slot_cell.try_borrow_mut() {
            slot.sink = Some(sink);
        }
        Ok(SINK_COOKIE)
    }
}

fn unadvise_langbar_sink(slot_cell: &RefCell<LangBarSinkSlot>, dwcookie: u32) -> Result<()> {
    if dwcookie == SINK_COOKIE {
        if let Ok(mut slot) = slot_cell.try_borrow_mut() {
            slot.sink = None;
        }
    }
    Ok(())
}

struct IconCache {
    light_taskbar: bool,
    checked_at: Option<std::time::Instant>,
    icon_size: i32,
    zh_light: isize,
    zh_dark: isize,
    en_light: isize,
    en_dark: isize,
}

impl IconCache {
    fn clear_icons(&mut self) {
        for slot in [
            &mut self.zh_light,
            &mut self.zh_dark,
            &mut self.en_light,
            &mut self.en_dark,
        ] {
            if *slot != 0 {
                unsafe {
                    let _ = DestroyIcon(HICON(*slot as *mut c_void));
                }
                *slot = 0;
            }
        }
    }
}

static ICON_CACHE: std::sync::OnceLock<std::sync::Mutex<IconCache>> = std::sync::OnceLock::new();

fn icon_cache() -> &'static std::sync::Mutex<IconCache> {
    ICON_CACHE.get_or_init(|| {
        std::sync::Mutex::new(IconCache {
            light_taskbar: false,
            checked_at: None,
            icon_size: 0,
            zh_light: 0,
            zh_dark: 0,
            en_light: 0,
            en_dark: 0,
        })
    })
}

fn taskbar_icon_size() -> i32 {
    let dpi = unsafe { GetDpiForSystem() } as i32;
    let raw = if dpi > 0 {
        (32 * dpi + 48) / 96
    } else {
        32
    };
    raw.clamp(32, 64) & !1
}

fn is_system_light_theme_cached() -> bool {
    if let Ok(mut c) = icon_cache().lock() {
        let fresh = c
            .checked_at
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(5));
        if fresh {
            return c.light_taskbar;
        }
        let val = is_system_light_theme();
        c.light_taskbar = val;
        c.checked_at = Some(std::time::Instant::now());
        return val;
    }
    is_system_light_theme()
}

fn cached_glyph_icon(ascii: bool, light_taskbar: bool) -> HICON {
    let size = taskbar_icon_size();
    let base_raw = if let Ok(mut c) = icon_cache().lock() {
        if c.icon_size != size {
            c.clear_icons();
            c.icon_size = size;
        }
        let slot = match (ascii, light_taskbar) {
            (false, true) => &mut c.zh_light,
            (false, false) => &mut c.zh_dark,
            (true, true) => &mut c.en_light,
            (true, false) => &mut c.en_dark,
        };
        if *slot == 0 {
            let h = create_glyph_icon(if ascii { "英" } else { "中" }, light_taskbar, size);
            *slot = h.0 as isize;
        }
        *slot
    } else {
        0
    };
    if base_raw == 0 {
        return create_glyph_icon(if ascii { "英" } else { "中" }, light_taskbar, size);
    }
    unsafe { CopyIcon(HICON(base_raw as *mut c_void)).unwrap_or_default() }
}

fn is_system_light_theme() -> bool {
    let mut val: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    status.is_ok() && val != 0
}

/// Render a crisp, 2x-supersampled grayscale anti-aliased 32bpp premultiplied HICON
/// with a deterministic zeroed AND mask and guaranteed GDI cleanup on every path.
fn create_glyph_icon(glyph: &str, light_taskbar: bool, target_size: i32) -> HICON {
    let size = target_size.clamp(16, 64);
    let hi = size * 2;
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return HICON::default();
        }

        let make_dib = |dim: i32| -> Option<(HBITMAP, *mut c_void)> {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: dim,
                    biHeight: -dim,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            if bmp.is_invalid() || bits.is_null() {
                if !bmp.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(bmp.0));
                }
                return None;
            }
            Some((bmp, bits))
        };

        let Some((hi_bmp, hi_bits)) = make_dib(hi) else {
            let _ = DeleteDC(hdc);
            return HICON::default();
        };
        let Some((out_bmp, out_bits)) = make_dib(size) else {
            let _ = DeleteObject(HGDIOBJ(hi_bmp.0));
            let _ = DeleteDC(hdc);
            return HICON::default();
        };

        let old_bmp = SelectObject(hdc, HGDIOBJ(hi_bmp.0));
        if old_bmp.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(out_bmp.0));
            let _ = DeleteObject(HGDIOBJ(hi_bmp.0));
            let _ = DeleteDC(hdc);
            return HICON::default();
        }

        let font_height = -((hi * 3) / 4);
        let font = CreateFontW(
            font_height,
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
            ANTIALIASED_QUALITY.0 as u32,
            FF_DONTCARE.0 as u32,
            w!("Microsoft JhengHei UI"),
        );
        let old_font = if !font.is_invalid() {
            SelectObject(hdc, HGDIOBJ(font.0))
        } else {
            HGDIOBJ::default()
        };

        let _ = SetBkMode(hdc, OPAQUE);
        let _ = SetBkColor(hdc, COLORREF(0x0000_0000));
        let _ = SetTextColor(hdc, COLORREF(0x00FF_FFFF));

        let mut rc = RECT {
            left: 0,
            top: -(hi / 32),
            right: hi,
            bottom: hi,
        };
        let mut wbuf = [0u16; 8];
        let mut wlen = 0usize;
        for u in glyph.encode_utf16() {
            if wlen >= wbuf.len() {
                break;
            }
            wbuf[wlen] = u;
            wlen += 1;
        }
        let _ = DrawTextW(
            hdc,
            &mut wbuf[..wlen],
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
        );

        let (tr, tg, tb): (u32, u32, u32) = if light_taskbar {
            (0x1A, 0x1A, 0x1A)
        } else {
            (0xFF, 0xFF, 0xFF)
        };
        let hi_px = std::slice::from_raw_parts(hi_bits as *const u32, (hi * hi) as usize);
        let out_px = std::slice::from_raw_parts_mut(out_bits as *mut u32, (size * size) as usize);
        let hi_u = hi as usize;
        let sz_u = size as usize;
        for y in 0..sz_u {
            let y0 = y * 2 * hi_u;
            let y1 = y0 + hi_u;
            for x in 0..sz_u {
                let x0 = x * 2;
                let sample = |p: u32| -> u32 {
                    let r = (p >> 16) & 0xFF;
                    let g = (p >> 8) & 0xFF;
                    let b = p & 0xFF;
                    (r + g + b) / 3
                };
                let cov = (sample(hi_px[y0 + x0])
                    + sample(hi_px[y0 + x0 + 1])
                    + sample(hi_px[y1 + x0])
                    + sample(hi_px[y1 + x0 + 1])
                    + 2)
                    / 4;
                if cov == 0 {
                    out_px[y * sz_u + x] = 0;
                } else {
                    let pr = (tr * cov + 127) / 255;
                    let pg = (tg * cov + 127) / 255;
                    let pb = (tb * cov + 127) / 255;
                    out_px[y * sz_u + x] = (cov << 24) | (pr << 16) | (pg << 8) | pb;
                }
            }
        }

        if !old_font.is_invalid() && !old_font.0.is_null() {
            SelectObject(hdc, old_font);
        }
        if !font.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
        SelectObject(hdc, old_bmp);
        let _ = DeleteObject(HGDIOBJ(hi_bmp.0));
        let _ = DeleteDC(hdc);

        // Deterministic zeroed 1bpp AND mask so Windows honors the 32bpp alpha channel cleanly.
        let mask_stride = ((size + 15) / 16) * 2;
        let mask_bytes = vec![0u8; (mask_stride * size) as usize];
        let mask_bmp = CreateBitmap(
            size,
            size,
            1,
            1,
            Some(mask_bytes.as_ptr() as *const c_void),
        );
        let hicon = if !mask_bmp.is_invalid() {
            let icon_info = ICONINFO {
                fIcon: BOOL(1),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask_bmp,
                hbmColor: out_bmp,
            };
            let h = CreateIconIndirect(&icon_info).unwrap_or_default();
            let _ = DeleteObject(HGDIOBJ(mask_bmp.0));
            h
        } else {
            HICON::default()
        };
        let _ = DeleteObject(HGDIOBJ(out_bmp.0));
        hicon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyph_icon_renders_valid_hicon_at_multiple_dpis() {
        for size in [32, 48, 64] {
            for (glyph, light) in [("中", false), ("中", true), ("英", false), ("英", true)] {
                let h = create_glyph_icon(glyph, light, size);
                assert!(!h.0.is_null(), "failed to create icon for {glyph} light={light} size={size}");
                unsafe {
                    let _ = DestroyIcon(h);
                }
            }
        }
    }
}
