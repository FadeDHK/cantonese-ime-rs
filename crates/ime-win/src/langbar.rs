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
    DrawTextW, SelectObject, SetBkColor, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER,
    DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_BOLD, HBITMAP, HGDIOBJ, OPAQUE,
    OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::TextServices::{
    ITfLangBarItemButton, ITfLangBarItemButton_Impl, ITfLangBarItemSink, ITfLangBarItem_Impl,
    ITfMenu, ITfSource, ITfSource_Impl, TfLBIClick, TF_LANGBARITEMINFO, TF_LBI_CLK_LEFT,
    TF_LBI_CLK_RIGHT, TF_LBI_ICON, TF_LBI_STYLE_BTN_BUTTON, TF_LBI_STYLE_BTN_MENU,
    TF_LBI_STYLE_SHOWNINTRAY, TF_LBI_TOOLTIP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CopyIcon, CreateIconIndirect, CreatePopupMenu, DestroyMenu, GetCursorPos,
    GetForegroundWindow, SetForegroundWindow, TrackPopupMenuEx, HICON, ICONINFO, MF_SEPARATOR,
    MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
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
            let desc: Vec<u16> = "JyutIME 中／英模式".encode_utf16().collect();
            let copy_len = desc.len().min(info.szDescription.len() - 1);
            info.szDescription.fill(0);
            info.szDescription[..copy_len].copy_from_slice(&desc[..copy_len]);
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
    zh_light: isize,
    zh_dark: isize,
    en_light: isize,
    en_dark: isize,
}

static ICON_CACHE: std::sync::OnceLock<std::sync::Mutex<IconCache>> = std::sync::OnceLock::new();

fn icon_cache() -> &'static std::sync::Mutex<IconCache> {
    ICON_CACHE.get_or_init(|| {
        std::sync::Mutex::new(IconCache {
            light_taskbar: false,
            checked_at: None,
            zh_light: 0,
            zh_dark: 0,
            en_light: 0,
            en_dark: 0,
        })
    })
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
    let base_raw = if let Ok(mut c) = icon_cache().lock() {
        let slot = match (ascii, light_taskbar) {
            (false, true) => &mut c.zh_light,
            (false, false) => &mut c.zh_dark,
            (true, true) => &mut c.en_light,
            (true, false) => &mut c.en_dark,
        };
        if *slot == 0 {
            let h = create_glyph_icon(if ascii { "英" } else { "中" }, light_taskbar);
            *slot = h.0 as isize;
        }
        *slot
    } else {
        0
    };
    if base_raw == 0 {
        return create_glyph_icon(if ascii { "英" } else { "中" }, light_taskbar);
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

fn create_glyph_icon(glyph: &str, light_taskbar: bool) -> HICON {
    const SIZE: i32 = 32;
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            return HICON::default();
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE,
                biHeight: -SIZE,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(color_bmp) = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(hdc);
            return HICON::default();
        };
        if color_bmp.0.is_null() || bits.is_null() {
            let _ = DeleteDC(hdc);
            return HICON::default();
        }

        let old_bmp = SelectObject(hdc, HGDIOBJ(color_bmp.0));

        let font_name: Vec<u16> = "Microsoft JhengHei UI\0".encode_utf16().collect();
        let font = CreateFontW(
            -24,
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
            PCWSTR(font_name.as_ptr()),
        );
        let old_font = if !font.0.is_null() {
            SelectObject(hdc, HGDIOBJ(font.0))
        } else {
            HGDIOBJ::default()
        };

        let _ = SetBkMode(hdc, OPAQUE);
        let _ = SetBkColor(hdc, COLORREF(0x0000_0000));
        let _ = SetTextColor(hdc, COLORREF(0x00FF_FFFF));

        let mut rc = RECT {
            left: 0,
            top: -1,
            right: SIZE,
            bottom: SIZE,
        };
        let mut wtxt: Vec<u16> = glyph.encode_utf16().collect();
        let _ = DrawTextW(
            hdc,
            &mut wtxt,
            &mut rc,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
        );

        let (tr, tg, tb): (u32, u32, u32) = if light_taskbar {
            (0x1A, 0x1A, 0x1A)
        } else {
            (0xFF, 0xFF, 0xFF)
        };
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (SIZE * SIZE) as usize);
        for px in pixels.iter_mut() {
            let r = (*px >> 16) & 0xFF;
            let g = (*px >> 8) & 0xFF;
            let b = *px & 0xFF;
            let a = r.max(g).max(b);
            if a == 0 {
                *px = 0;
            } else {
                let pr = (tr * a) / 255;
                let pg = (tg * a) / 255;
                let pb = (tb * a) / 255;
                *px = (a << 24) | (pr << 16) | (pg << 8) | pb;
            }
        }

        if !old_font.0.is_null() {
            SelectObject(hdc, old_font);
        }
        if !font.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
        SelectObject(hdc, old_bmp);
        let _ = DeleteDC(hdc);

        let mask_bmp = CreateBitmap(SIZE, SIZE, 1, 1, None);
        let icon_info = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let hicon = CreateIconIndirect(&icon_info).unwrap_or_default();
        if !mask_bmp.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(mask_bmp.0));
        }
        let _ = DeleteObject(HGDIOBJ(color_bmp.0));
        hicon
    }
}
