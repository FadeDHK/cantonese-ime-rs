//! Windows Text Services Framework (TSF) COM processor backed by `ime_core::Engine`.

use crate::guids::{GUID_DISPLAY_ATTR_INPUT, IME_CLASS_NAME};
use crate::keys::{translate_vk, CapsTapTracker, ShiftTapTracker};
use crate::langbar::{LangBarButton, LangBarShared};
use crate::ui;
use ime_core::{ActionResponse, CompiledBundle, Config, Engine, KeyCode, KeyEvent, UserDb};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime};
use windows::core::{implement, w, AsImpl, IUnknownImpl, Interface, Result, BSTR, GUID, VARIANT};
use windows::Win32::Foundation::{
    BOOL, CloseHandle, E_FAIL, E_INVALIDARG, HINSTANCE, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, SYNCHRONIZATION_ACCESS_RIGHTS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, keybd_event, KEYEVENTF_KEYUP, VK_CAPITAL,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, GUID_COMPARTMENT_KEYBOARD_OPENCLOSE, GUID_PROP_ATTRIBUTE,
    IEnumTfDisplayAttributeInfo, IEnumTfDisplayAttributeInfo_Impl, ITfCategoryMgr,
    ITfCompartmentMgr, ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext,
    ITfContextComposition, ITfDisplayAttributeInfo, ITfDisplayAttributeInfo_Impl,
    ITfDisplayAttributeProvider, ITfDisplayAttributeProvider_Impl, ITfDocumentMgr, ITfEditSession,
    ITfEditSession_Impl, ITfInsertAtSelection, ITfKeyEventSink, ITfKeyEventSink_Impl,
    ITfKeystrokeMgr, ITfLangBarItem, ITfLangBarItemButton, ITfLangBarItemMgr, ITfRange,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfTextInputProcessor_Impl,
    ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl, TF_AE_NONE, TF_ANCHOR_END,
    TF_ANCHOR_START, TF_ATTR_INPUT, TF_CT_NONE, TF_DA_COLOR, TF_DEFAULT_SELECTION,
    TF_DISPLAYATTRIBUTE, TF_ES_ASYNCDONTCARE, TF_ES_READ, TF_ES_READWRITE, TF_ES_SYNC,
    TF_IAS_QUERYONLY, TF_INVALID_COOKIE, TF_LS_DOT, TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo,
    GetWindowThreadProcessId, SetWindowsHookExW, UnhookWindowsHookEx, GUITHREADINFO, HC_ACTION,
    HHOOK, WH_KEYBOARD,
};

struct ActiveHookCtx {
    hook: HHOOK,
    service_ptr: usize,
    shift_tracker: ShiftTapTracker,
    caps_tracker: CapsTapTracker,
    suppress_caps_remaining: u8,
    suppress_caps_until: Option<Instant>,
}

static CAPS_SWITCH_ENABLED: AtomicBool = AtomicBool::new(false);
static INPUT_ATTR_ATOM: OnceLock<u32> = OnceLock::new();

fn get_input_attr_atom() -> u32 {
    *INPUT_ATTR_ATOM.get_or_init(|| unsafe {
        CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
            .and_then(|cat| cat.RegisterGUID(&GUID_DISPLAY_ATTR_INPUT))
            .unwrap_or(0)
    })
}

thread_local! {
    static THREAD_HOOK: RefCell<Option<ActiveHookCtx>> = const { RefCell::new(None) };
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    const VK_RETURN_CODE: u16 = 0x0D;
    const VK_CAPITAL_CODE: u16 = 0x14;
    let mut hook_handle = HHOOK::default();
    let mut fired_service: usize = 0;
    let mut fired_caps_service: usize = 0;
    let mut return_service: usize = 0;
    let mut is_up = false;
    let mut is_repeat = false;
    let caps_enabled = CAPS_SWITCH_ENABLED.load(Ordering::Relaxed);

    THREAD_HOOK.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(ref mut ctx) = *slot {
                hook_handle = ctx.hook;
                if code == HC_ACTION as i32 {
                    let vk = wparam.0 as u16;
                    let flags = lparam.0 as u32;
                    is_up = (flags & 0x8000_0000) != 0;
                    is_repeat = (flags & 0x4000_0000) != 0;
                    if vk == VK_RETURN_CODE {
                        return_service = ctx.service_ptr;
                    }
                    let mut suppress_this_caps = false;
                    if ctx.suppress_caps_remaining > 0 {
                        let expired = ctx
                            .suppress_caps_until
                            .is_none_or(|t| Instant::now() >= t);
                        if expired {
                            ctx.suppress_caps_remaining = 0;
                            ctx.suppress_caps_until = None;
                        } else if vk == VK_CAPITAL_CODE {
                            ctx.suppress_caps_remaining -= 1;
                            if ctx.suppress_caps_remaining == 0 {
                                ctx.suppress_caps_until = None;
                            }
                            suppress_this_caps = true;
                        }
                    }
                    if is_up {
                        if ctx.shift_tracker.on_key_up(vk) {
                            fired_service = ctx.service_ptr;
                        }
                        if caps_enabled && !suppress_this_caps && ctx.caps_tracker.on_key_up(vk) {
                            fired_caps_service = ctx.service_ptr;
                        }
                    } else {
                        ctx.shift_tracker.on_key_down(vk, is_repeat);
                        if caps_enabled && !suppress_this_caps {
                            ctx.caps_tracker.on_key_down(vk, is_repeat);
                        }
                    }
                }
            }
        }
    });

    if return_service != 0 {
        let svc: &JyutTextService_Impl = &*(return_service as *const JyutTextService_Impl);
        let eat = if !is_up {
            svc.try_dismiss_prediction_on_return(is_repeat)
        } else {
            svc.consume_return_up_from_hook()
        };
        if eat {
            return LRESULT(1);
        }
    }

    if fired_service != 0 {
        // Safety: THREAD_HOOK only stores the pointer while JyutTextService_Impl is alive on this STA thread.
        let svc: &JyutTextService_Impl = &*(fired_service as *const JyutTextService_Impl);
        svc.handle_shift_tap_from_hook();
    }

    if fired_caps_service != 0 {
        let svc: &JyutTextService_Impl = &*(fired_caps_service as *const JyutTextService_Impl);
        svc.handle_caps_tap_from_hook();
    }

    CallNextHookEx(hook_handle, code, wparam, lparam)
}

fn suppress_next_synthetic_caps_events() {
    THREAD_HOOK.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(ref mut ctx) = *slot {
                ctx.suppress_caps_remaining = 2;
                ctx.suppress_caps_until = Some(Instant::now() + Duration::from_millis(250));
            }
        }
    });
}

fn install_thread_hook(service_ptr: usize) {
    uninstall_thread_hook(0);
    unsafe {
        let tid = GetCurrentThreadId();
        if let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD, Some(keyboard_hook_proc), None, tid) {
            if !hook.0.is_null() {
                THREAD_HOOK.with(|cell| {
                    if let Ok(mut slot) = cell.try_borrow_mut() {
                        *slot = Some(ActiveHookCtx {
                            hook,
                            service_ptr,
                            shift_tracker: ShiftTapTracker::default(),
                            caps_tracker: CapsTapTracker::default(),
                            suppress_caps_remaining: 0,
                            suppress_caps_until: None,
                        });
                    }
                });
            }
        }
    }
}

fn uninstall_thread_hook(expected_ptr: usize) {
    let old_hook = THREAD_HOOK.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(ref ctx) = *slot {
                if expected_ptr == 0 || ctx.service_ptr == expected_ptr {
                    return slot.take().map(|c| c.hook);
                }
            }
        }
        None
    });
    if let Some(h) = old_hook {
        unsafe {
            let _ = UnhookWindowsHookEx(h);
        }
    }
}

fn get_module_dir(hinst: HINSTANCE) -> PathBuf {
    let mut buf = [0u16; 512];
    let len = unsafe { GetModuleFileNameW(hinst, &mut buf) } as usize;
    let path = String::from_utf16_lossy(&buf[..len]);
    PathBuf::from(path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn get_appdata_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("JyutIME"))
        .unwrap_or_else(|| PathBuf::from("."))
}

static TRACE_ENABLED: OnceLock<bool> = OnceLock::new();
type BundleCacheEntry = (PathBuf, Option<SystemTime>, Arc<CompiledBundle>);
static BUNDLE_CACHE: OnceLock<RwLock<Option<BundleCacheEntry>>> = OnceLock::new();

fn load_shared_bundle(dat: &Path, force_reload: bool) -> std::result::Result<Arc<CompiledBundle>, String> {
    let mt = file_mtime(dat);
    let cache = BUNDLE_CACHE.get_or_init(|| RwLock::new(None));
    if !force_reload {
        if let Ok(guard) = cache.read() {
            if let Some((ref p, cached_mt, ref bundle)) = *guard {
                if p == dat && cached_mt == mt {
                    return Ok(bundle.clone());
                }
            }
        }
    }
    let bundle = Arc::new(CompiledBundle::load_from_file(dat)?);
    if let Ok(mut guard) = cache.write() {
        *guard = Some((dat.to_path_buf(), mt, bundle.clone()));
    }
    Ok(bundle)
}

pub(crate) fn trace_log(msg: &str) {
    let enabled = *TRACE_ENABLED.get_or_init(|| get_appdata_dir().join("debug.flag").is_file());
    if !enabled {
        return;
    }
    let log_path = std::env::temp_dir().join("jyutime_tsf_trace.log");
    let pid = std::process::id();
    let exe = {
        let mut buf = [0u16; 512];
        let len = unsafe { GetModuleFileNameW(HINSTANCE::default(), &mut buf) } as usize;
        let full = String::from_utf16_lossy(&buf[..len]);
        PathBuf::from(full)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("?")
            .to_string()
    };
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
    {
        use std::io::Write;
        let _ = writeln!(f, "[{pid} {exe}] {msg}");
    }
}

fn set_open_close_compartment(tm: &ITfThreadMgr, tid: u32, open: bool) {
    unsafe {
        let Ok(mgr) = tm.cast::<ITfCompartmentMgr>() else {
            return;
        };
        let Ok(comp) = mgr.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE) else {
            return;
        };
        let val = VARIANT::from(if open { 1i32 } else { 0i32 });
        let _ = comp.SetValue(tid, &val);
    }
}

fn is_own_candidate_window(hwnd: windows::Win32::Foundation::HWND) -> bool {
    unsafe {
        let mut buf = [0u16; 128];
        let len = GetClassNameW(hwnd, &mut buf) as usize;
        if len == 0 {
            return false;
        }
        buf[..len].iter().copied().eq(IME_CLASS_NAME.encode_utf16())
    }
}

fn foreground_exe_name_for(hwnd: windows::Win32::Foundation::HWND) -> String {
    unsafe {
        if hwnd.0.is_null() {
            return String::new();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return String::new();
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok {
            return String::new();
        }
        let units = &buf[..size as usize];
        let start = units
            .iter()
            .rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)
            .map_or(0, |i| i + 1);
        String::from_utf16_lossy(&units[start..]).to_lowercase()
    }
}

struct ProcessorState {
    thread_mgr: Option<ITfThreadMgr>,
    client_id: u32,
    sink_cookie: u32,
    hook_service_ptr: usize,
    composition: Option<ITfComposition>,
    engine: Option<Engine>,
    hinstance: HINSTANCE,
    last_hwnd: isize,
    last_exe: String,
    exe_dirty: bool,
    cached_key: Option<(u16, isize, KeyEvent)>,
    last_valid_rect: Option<RECT>,
    user_dir: PathBuf,
    config_mtime: Option<SystemTime>,
    custom_mtime: Option<SystemTime>,
    userdb_mtime: Option<SystemTime>,
    deploy_mtime: Option<SystemTime>,
    last_fs_check: Instant,
    langbar_item: Option<ITfLangBarItem>,
    langbar_btn: Option<ITfLangBarItemButton>,
    langbar_shared: Option<Arc<LangBarShared>>,
    pending_dismiss_return: bool,
    eat_return_up: bool,
}

static TRAY_LAUNCH_ATTEMPTED: AtomicBool = AtomicBool::new(false);

fn ensure_tray_running(module_dir: &Path) {
    if TRAY_LAUNCH_ATTEMPTED.swap(true, Ordering::Relaxed) {
        return;
    }
    unsafe {
        // SYNCHRONIZE (0x00100000)
        if let Ok(h) = OpenMutexW(SYNCHRONIZATION_ACCESS_RIGHTS(0x0010_0000), false, w!("Local\\JyutIME_Tray_Mutex")) {
            let _ = CloseHandle(h);
            return;
        }
    }
    let tray_exe = module_dir.join("jyutime-tray.exe");
    if tray_exe.is_file() {
        let _ = std::process::Command::new(&tray_exe)
            .current_dir(module_dir)
            .spawn();
    }
}

fn is_valid_rect(rc: &RECT) -> bool {
    !(rc.left == 0 && rc.top == 0 && rc.right == 0 && rc.bottom == 0)
        && rc.left > -10000
        && rc.top > -10000
        && rc.left < 20000
        && rc.top < 20000
}

fn fallback_caret_rect() -> RECT {
    unsafe {
        let hwnd = GetForegroundWindow();
        if !hwnd.0.is_null() {
            let tid = GetWindowThreadProcessId(hwnd, None);
            let mut gti = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(tid, &mut gti).is_ok()
                && !gti.hwndCaret.0.is_null()
                && (gti.rcCaret.right > gti.rcCaret.left || gti.rcCaret.bottom > gti.rcCaret.top)
            {
                let mut tl = POINT {
                    x: gti.rcCaret.left,
                    y: gti.rcCaret.top,
                };
                let mut br = POINT {
                    x: gti.rcCaret.right,
                    y: gti.rcCaret.bottom,
                };
                if ClientToScreen(gti.hwndCaret, &mut tl).as_bool()
                    && ClientToScreen(gti.hwndCaret, &mut br).as_bool()
                {
                    let rc = RECT {
                        left: tl.x,
                        top: tl.y,
                        right: br.x,
                        bottom: br.y,
                    };
                    if is_valid_rect(&rc) {
                        return rc;
                    }
                }
            }
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        RECT {
            left: pt.x,
            top: pt.y,
            right: pt.x + 2,
            bottom: pt.y + 22,
        }
    }
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

impl ProcessorState {
    fn sync_langbar_ascii(&self, ascii: bool) {
        if let (Some(ref shared), Some(ref btn)) = (&self.langbar_shared, &self.langbar_btn) {
            let prev = shared.ascii_mode.swap(ascii, Ordering::Relaxed);
            if prev != ascii {
                unsafe {
                    let b: &LangBarButton = btn.as_impl();
                    b.notify_update();
                }
            }
        }
    }

    fn sync_foreground_app(&mut self) {
        let is_composing = self.engine.as_ref().is_some_and(|e| e.is_composing());
        if !is_composing {
            let hwnd = unsafe { GetForegroundWindow() };
            let key = hwnd.0 as isize;
            if key != 0 && key != self.last_hwnd && !is_own_candidate_window(hwnd) {
                let exe = foreground_exe_name_for(hwnd);
                if !exe.is_empty() {
                    self.last_hwnd = key;
                    if exe != self.last_exe {
                        self.last_exe = exe;
                        self.exe_dirty = true;
                    }
                    self.last_valid_rect = None;
                }
            }
        }

        let mut new_ascii: Option<bool> = None;
        let mut toggled_from_bar = false;
        let hinst = self.hinstance;
        let now = Instant::now();
        let pending_reload = self
            .langbar_shared
            .as_ref()
            .is_some_and(|s| s.pending_reload.load(Ordering::Relaxed));
        let should_poll_fs = pending_reload
            || (!is_composing
                && now.duration_since(self.last_fs_check) >= Duration::from_millis(1500));

        if let Some(eng) = self.engine.as_mut() {
            if should_poll_fs {
                self.last_fs_check = now;
                let force_reload = self
                    .langbar_shared
                    .as_ref()
                    .is_some_and(|s| s.pending_reload.swap(false, Ordering::Relaxed));

                let dep_mt = file_mtime(&self.user_dir.join("deploy.stamp"));
                let deployed = force_reload || dep_mt != self.deploy_mtime;
                if deployed {
                    self.deploy_mtime = dep_mt;
                    let dat = get_module_dir(hinst).join("jyutime.dat");
                    if let Ok(bundle) = load_shared_bundle(&dat, true) {
                        eng.reload_dictionary(bundle);
                    }
                }

                let cfg_mt = file_mtime(&self.user_dir.join("config.json"));
                if deployed || cfg_mt != self.config_mtime {
                    self.config_mtime = cfg_mt;
                    let _ = eng.reload_config();
                    CAPS_SWITCH_ENABLED.store(eng.caps_lock_switch_enabled(), Ordering::Relaxed);
                    self.exe_dirty = true;
                }

                let cw_mt = file_mtime(&self.user_dir.join("custom_words.json"));
                if deployed || cw_mt != self.custom_mtime {
                    self.custom_mtime = cw_mt;
                    let _ = eng.reload_custom_words();
                }

                let udb_mt = file_mtime(&self.user_dir.join("userdb.json"));
                if deployed || udb_mt != self.userdb_mtime {
                    self.userdb_mtime = udb_mt;
                    eng.merge_userdb_from_disk();
                }
            }

            if self.exe_dirty && !self.last_exe.is_empty() && !is_composing {
                eng.set_client_app(&self.last_exe);
                self.exe_dirty = false;
            }

            if self
                .langbar_shared
                .as_ref()
                .is_some_and(|s| s.pending_toggle.swap(false, Ordering::Relaxed))
            {
                let r = eng.handle_shift_tap();
                new_ascii = Some(r.state.ascii_mode);
                toggled_from_bar = true;
            } else {
                new_ascii = Some(eng.state().ascii_mode);
            }
        }

        if let Some(ascii) = new_ascii {
            if toggled_from_bar {
                if let Some(ref tm) = self.thread_mgr {
                    set_open_close_compartment(tm, self.client_id, !ascii);
                }
            }
            self.sync_langbar_ascii(ascii);
        }
    }
}

#[implement(ITfDisplayAttributeInfo)]
struct JyutInputDisplayAttr;

impl ITfDisplayAttributeInfo_Impl for JyutInputDisplayAttr_Impl {
    fn GetGUID(&self) -> Result<GUID> {
        Ok(GUID_DISPLAY_ATTR_INPUT)
    }

    fn GetDescription(&self) -> Result<BSTR> {
        Ok(BSTR::from("JyutIME Input Preedit"))
    }

    fn GetAttributeInfo(&self, pda: *mut TF_DISPLAYATTRIBUTE) -> Result<()> {
        if pda.is_null() {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            *pda = TF_DISPLAYATTRIBUTE {
                crText: TF_DA_COLOR {
                    r#type: TF_CT_NONE,
                    ..Default::default()
                },
                crBk: TF_DA_COLOR {
                    r#type: TF_CT_NONE,
                    ..Default::default()
                },
                lsStyle: TF_LS_DOT,
                fBoldLine: BOOL(0),
                crLine: TF_DA_COLOR {
                    r#type: TF_CT_NONE,
                    ..Default::default()
                },
                bAttr: TF_ATTR_INPUT,
            };
        }
        Ok(())
    }

    fn SetAttributeInfo(&self, _pda: *const TF_DISPLAYATTRIBUTE) -> Result<()> {
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        Ok(())
    }
}

#[implement(IEnumTfDisplayAttributeInfo)]
struct JyutDisplayAttrEnum {
    pos: RefCell<usize>,
}

impl IEnumTfDisplayAttributeInfo_Impl for JyutDisplayAttrEnum_Impl {
    fn Clone(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        let p = self.pos.try_borrow().map(|v| *v).unwrap_or(0);
        Ok(JyutDisplayAttrEnum {
            pos: RefCell::new(p),
        }
        .into())
    }

    fn Next(
        &self,
        ulcount: u32,
        rginfo: *mut Option<ITfDisplayAttributeInfo>,
        pcfetched: *mut u32,
    ) -> Result<()> {
        let mut fetched = 0u32;
        if let Ok(mut pos) = self.pos.try_borrow_mut() {
            if *pos == 0 && ulcount > 0 && !rginfo.is_null() {
                unsafe {
                    *rginfo = Some(JyutInputDisplayAttr.into());
                }
                *pos = 1;
                fetched = 1;
            }
        }
        if !pcfetched.is_null() {
            unsafe {
                *pcfetched = fetched;
            }
        }
        if fetched == ulcount {
            Ok(())
        } else {
            Err(windows::Win32::Foundation::S_FALSE.into())
        }
    }

    fn Reset(&self) -> Result<()> {
        if let Ok(mut pos) = self.pos.try_borrow_mut() {
            *pos = 0;
        }
        Ok(())
    }

    fn Skip(&self, ulcount: u32) -> Result<()> {
        if let Ok(mut pos) = self.pos.try_borrow_mut() {
            let next = (*pos).saturating_add(ulcount as usize);
            *pos = next.min(1);
            return if next <= 1 {
                Ok(())
            } else {
                Err(windows::Win32::Foundation::S_FALSE.into())
            };
        }
        Ok(())
    }
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfCompositionSink,
    ITfDisplayAttributeProvider
)]
pub struct JyutTextService {
    state: RefCell<ProcessorState>,
}

impl Drop for JyutTextService {
    fn drop(&mut self) {
        let hook_ptr = self
            .state
            .try_borrow_mut()
            .ok()
            .map(|mut st| std::mem::take(&mut st.hook_service_ptr))
            .unwrap_or(0);
        if hook_ptr != 0 {
            uninstall_thread_hook(hook_ptr);
        }
        crate::win_entry::dll_release();
    }
}

impl JyutTextService {
    pub fn new(hinstance: HINSTANCE) -> Self {
        crate::win_entry::dll_add_ref();
        Self {
            state: RefCell::new(ProcessorState {
                thread_mgr: None,
                client_id: 0,
                sink_cookie: TF_INVALID_COOKIE,
                hook_service_ptr: 0,
                composition: None,
                engine: None,
                hinstance,
                last_hwnd: 0,
                last_exe: String::new(),
                exe_dirty: false,
                cached_key: None,
                last_valid_rect: None,
                user_dir: get_appdata_dir(),
                config_mtime: None,
                custom_mtime: None,
                userdb_mtime: None,
                deploy_mtime: None,
                last_fs_check: Instant::now(),
                langbar_item: None,
                langbar_btn: None,
                langbar_shared: None,
                pending_dismiss_return: false,
                eat_return_up: false,
            }),
        }
    }

    fn init_engine(hinstance: HINSTANCE) -> Option<Engine> {
        let dir = get_module_dir(hinstance);
        let dat = dir.join("jyutime.dat");
        let bundle = match load_shared_bundle(&dat, false) {
            Ok(b) => b,
            Err(e) => {
                trace_log(&format!(
                    "init_engine: failed to load {}: {e}",
                    dat.display()
                ));
                return None;
            }
        };
        let user_dir = get_appdata_dir();
        let cfg = Config::load_or_default(&user_dir.join("config.json"));
        CAPS_SWITCH_ENABLED.store(cfg.caps_lock_switch, Ordering::Relaxed);
        let udb = UserDb::load_or_create(user_dir.join("userdb.json"));
        Some(Engine::new(bundle, cfg, udb).with_user_dir(user_dir))
    }
}

pub(crate) unsafe fn dispatch_ui_select(service_ptr: usize, page_idx: usize) {
    let svc: &JyutTextService_Impl = &*(service_ptr as *const JyutTextService_Impl);
    svc.handle_ui_select(page_idx);
}

pub(crate) unsafe fn dispatch_ui_page(service_ptr: usize, next: bool) {
    let svc: &JyutTextService_Impl = &*(service_ptr as *const JyutTextService_Impl);
    svc.handle_ui_page(next);
}

impl JyutTextService_Impl {
    fn handle_ui_select(&self, page_idx: usize) {
        let (tm, resp) = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return;
            };
            let tm = st.thread_mgr.clone();
            let (resp, flushed) = {
                let Some(eng) = st.engine.as_mut() else {
                    return;
                };
                let r = eng.select_page_candidate(page_idx);
                (r, eng.take_userdb_flushed())
            };
            if flushed {
                st.userdb_mtime = file_mtime(&st.user_dir.join("userdb.json"));
            }
            (tm, resp)
        };
        if !resp.handled {
            return;
        }
        if let Some(ref tm) = tm {
            if let Some(ctx) = focused_context(tm) {
                let sink: ITfCompositionSink = self.to_interface();
                self.apply_response(&ctx, &resp, sink);
            }
        }
    }

    fn handle_ui_page(&self, next: bool) {
        let (tm, resp) = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return;
            };
            let tm = st.thread_mgr.clone();
            let Some(eng) = st.engine.as_mut() else {
                return;
            };
            let r = eng.page_move(next);
            (tm, r)
        };
        if let Some(ref tm) = tm {
            if let Some(ctx) = focused_context(tm) {
                let sink: ITfCompositionSink = self.to_interface();
                self.apply_response(&ctx, &resp, sink);
            }
        }
    }
    fn try_dismiss_prediction_on_return(&self, is_repeat: bool) -> bool {
        let mods = crate::keys::current_modifiers();
        if mods.shift || mods.has_shortcut_mod() {
            return false;
        }
        let dismissed = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return false;
            };
            if is_repeat && st.eat_return_up {
                return true;
            }
            let should_dismiss = st
                .engine
                .as_ref()
                .is_some_and(|eng| !eng.is_composing() && eng.state().is_prediction);
            if should_dismiss {
                if let Some(eng) = st.engine.as_mut() {
                    let _ = eng.reset();
                }
                st.pending_dismiss_return = false;
                st.eat_return_up = true;
                true
            } else {
                false
            }
        };
        if dismissed {
            ui::hide_window();
        }
        dismissed
    }

    fn consume_return_up_from_hook(&self) -> bool {
        if let Ok(mut st) = self.state.try_borrow_mut() {
            if st.eat_return_up {
                st.eat_return_up = false;
                return true;
            }
        }
        false
    }

    fn handle_shift_tap_from_hook(&self) {
        let (hinst, tm, tid, resp, cached_rect) = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return;
            };
            st.sync_foreground_app();
            let h = st.hinstance;
            let tm = st.thread_mgr.clone();
            let tid = st.client_id;
            let rect = st.last_valid_rect;
            let r = st.engine.as_mut().and_then(|e| {
                if !e.shift_switch_enabled() {
                    return None;
                }
                let prev = e.state().ascii_mode;
                let resp = e.handle_shift_tap();
                if resp.state.ascii_mode == prev && resp.commit_text.is_none() {
                    None
                } else {
                    Some(resp)
                }
            });
            (h, tm, tid, r, rect)
        };
        let Some(r) = resp else {
            return;
        };
        let mut live_rect: Option<RECT> = None;
        if let Some(ref tm) = tm {
            set_open_close_compartment(tm, tid, !r.state.ascii_mode);
            if let Some(ctx) = focused_context(tm) {
                if r.commit_text.is_some() || r.state.page_candidates.is_empty() {
                    let sink: ITfCompositionSink = self.to_interface();
                    self.apply_response(&ctx, &r, sink);
                }
                live_rect = query_caret_rect(&ctx, tid);
            } else {
                ui::hide_window();
            }
        }
        if let Ok(mut st) = self.state.try_borrow_mut() {
            st.sync_langbar_ascii(r.state.ascii_mode);
            if let Some(rc) = live_rect {
                st.last_valid_rect = Some(rc);
            }
        }
        let anchor = live_rect
            .or(cached_rect)
            .unwrap_or_else(fallback_caret_rect);
        let toast_y = if anchor.top > 48 {
            anchor.top - 36
        } else {
            anchor.bottom + 4
        };
        ui::show_mode_toast(hinst, r.state.ascii_mode, anchor.left + 4, toast_y);
    }

    fn handle_caps_tap_from_hook(&self) {
        let (hinst, tm, tid, resp, cached_rect) = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return;
            };
            st.sync_foreground_app();
            let h = st.hinstance;
            let tm = st.thread_mgr.clone();
            let tid = st.client_id;
            let rect = st.last_valid_rect;
            let r = st.engine.as_mut().and_then(|e| {
                if !e.caps_lock_switch_enabled() {
                    return None;
                }
                let prev = e.state().ascii_mode;
                let was_shift = e.config.shift_switch;
                e.config.shift_switch = true;
                let resp = e.handle_shift_tap();
                e.config.shift_switch = was_shift;
                if resp.state.ascii_mode == prev && resp.commit_text.is_none() {
                    None
                } else {
                    Some(resp)
                }
            });
            (h, tm, tid, r, rect)
        };
        let Some(r) = resp else {
            return;
        };
        // Restore CapsLock toggle state back off if the short tap turned LED ON.
        // Suppress the exact synthetic down+up pair in the thread hook with a short deadline.
        unsafe {
            if (GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0 {
                suppress_next_synthetic_caps_events();
                keybd_event(VK_CAPITAL.0 as u8, 0, Default::default(), 0);
                keybd_event(VK_CAPITAL.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            }
        }
        let mut live_rect: Option<RECT> = None;
        if let Some(ref tm) = tm {
            set_open_close_compartment(tm, tid, !r.state.ascii_mode);
            if let Some(ctx) = focused_context(tm) {
                if r.commit_text.is_some() || r.state.page_candidates.is_empty() {
                    let sink: ITfCompositionSink = self.to_interface();
                    self.apply_response(&ctx, &r, sink);
                }
                live_rect = query_caret_rect(&ctx, tid);
            } else {
                ui::hide_window();
            }
        }
        if let Ok(mut st) = self.state.try_borrow_mut() {
            st.sync_langbar_ascii(r.state.ascii_mode);
            if let Some(rc) = live_rect {
                st.last_valid_rect = Some(rc);
            }
        }
        let anchor = live_rect
            .or(cached_rect)
            .unwrap_or_else(fallback_caret_rect);
        let toast_y = if anchor.top > 48 {
            anchor.top - 36
        } else {
            anchor.bottom + 4
        };
        ui::show_mode_toast(hinst, r.state.ascii_mode, anchor.left + 4, toast_y);
    }

    fn apply_response(
        &self,
        context: &ITfContext,
        resp: &ActionResponse,
        sink: ITfCompositionSink,
    ) {
        let (hinst, existing_comp, client_id) = {
            let Ok(st) = self.state.try_borrow() else {
                trace_log("apply_response: re-entrant try_borrow failed");
                return;
            };
            (st.hinstance, st.composition.clone(), st.client_id)
        };
        let cursor_utf16: i32 = if resp.state.is_prediction || resp.state.preedit.is_empty() {
            0
        } else {
            resp.state
                .preedit
                .chars()
                .take(resp.state.cursor_pos)
                .map(|c| c.len_utf16())
                .sum::<usize>() as i32
        };
        let session = CompositionEditSession {
            context: context.clone(),
            existing: existing_comp,
            sink,
            commit_text: resp.commit_text.clone(),
            preedit: if resp.state.is_prediction {
                String::new()
            } else {
                resp.state.preedit.clone()
            },
            cursor_utf16,
            out_comp: RefCell::new(None),
            out_rect: RefCell::new(RECT::default()),
        };
        let es: ITfEditSession = session.into();
        let hr = unsafe { context.RequestEditSession(client_id, &es, TF_ES_SYNC | TF_ES_READWRITE) };
        if hr.is_ok() {
            let impl_ref: &CompositionEditSession = unsafe { es.as_impl() };
            let new_comp = impl_ref.out_comp.try_borrow().ok().and_then(|c| c.clone());
            let rect = impl_ref
                .out_rect
                .try_borrow()
                .map(|r| *r)
                .unwrap_or_default();
            let effective_rect = if let Ok(mut st) = self.state.try_borrow_mut() {
                st.composition = new_comp;
                if is_valid_rect(&rect) {
                    st.last_valid_rect = Some(rect);
                    rect
                } else if let Some(cached) = st.last_valid_rect {
                    cached
                } else {
                    fallback_caret_rect()
                }
            } else if is_valid_rect(&rect) {
                rect
            } else {
                fallback_caret_rect()
            };
            if resp.state.page_candidates.is_empty() && (resp.state.preedit.is_empty() || resp.state.is_prediction) {
                ui::hide_window();
            } else {
                let x = effective_rect.left;
                let y = if effective_rect.bottom > effective_rect.top {
                    effective_rect.bottom + 4
                } else {
                    effective_rect.top + 24
                };
                ui::show_candidates(hinst, &resp.state, x, y);
            }
        } else {
            // Sync lock denied (e.g. TF_E_SYNCHRONOUS): reset stale composition ref and schedule async edit
            if let Ok(mut st) = self.state.try_borrow_mut() {
                st.composition = None;
            }
            let _ = unsafe {
                context.RequestEditSession(client_id, &es, TF_ES_READWRITE | TF_ES_ASYNCDONTCARE)
            };
            if resp.state.page_candidates.is_empty() {
                ui::hide_window();
            }
            trace_log(&format!("apply_response: sync RequestEditSession failed: {hr:?}"));
        }
    }
}

fn focused_context(tm: &ITfThreadMgr) -> Option<ITfContext> {
    unsafe {
        let doc: ITfDocumentMgr = tm.GetFocus().ok()?;
        doc.GetTop().ok()
    }
}

impl ITfTextInputProcessor_Impl for JyutTextService_Impl {
    fn Activate(&self, ptim: Option<&ITfThreadMgr>, tid: u32) -> Result<()> {
        trace_log(&format!("Activate(tid={tid}, has_tm={})", ptim.is_some()));
        let Some(tm) = ptim else {
            return Ok(());
        };
        let (hinst, user_dir) = {
            let Ok(st) = self.state.try_borrow() else {
                return Ok(());
            };
            (st.hinstance, st.user_dir.clone())
        };
        let engine = JyutTextService::init_engine(hinst);
        let initial_ascii = engine
            .as_ref()
            .map(|e| e.state().ascii_mode)
            .unwrap_or(false);
        let mod_dir = get_module_dir(hinst);
        ensure_tray_running(&mod_dir);
        let shared = Arc::new(LangBarShared::new(hinst, mod_dir, user_dir));
        shared.ascii_mode.store(initial_ascii, Ordering::Relaxed);
        let btn: ITfLangBarItemButton = LangBarButton::new(shared.clone()).into();
        let Ok(item) = btn.cast::<ITfLangBarItem>() else {
            return Ok(());
        };

        if let Ok(mut st) = self.state.try_borrow_mut() {
            st.thread_mgr = Some(tm.clone());
            st.client_id = tid;
            st.engine = engine;
            st.config_mtime = file_mtime(&st.user_dir.join("config.json"));
            st.custom_mtime = file_mtime(&st.user_dir.join("custom_words.json"));
            st.userdb_mtime = file_mtime(&st.user_dir.join("userdb.json"));
            st.deploy_mtime = file_mtime(&st.user_dir.join("deploy.stamp"));
            st.last_fs_check = Instant::now();
            st.langbar_shared = Some(shared);
            st.langbar_btn = Some(btn);
            st.langbar_item = Some(item.clone());
        } else {
            return Ok(());
        }

        unsafe {
            let key_mgr: ITfKeystrokeMgr = tm.cast()?;
            let key_sink: ITfKeyEventSink = self.to_interface();
            let _ = key_mgr.AdviseKeyEventSink(tid, &key_sink, true);
            let source: windows::Win32::UI::TextServices::ITfSource = tm.cast()?;
            let tm_sink: ITfThreadMgrEventSink = self.to_interface();
            if let Ok(cookie) = source.AdviseSink(&ITfThreadMgrEventSink::IID, &tm_sink) {
                if let Ok(mut st) = self.state.try_borrow_mut() {
                    st.sink_cookie = cookie;
                }
            }
            if let Ok(lb_mgr) = tm.cast::<ITfLangBarItemMgr>() {
                let _ = lb_mgr.AddItem(&item);
            }
        }
        set_open_close_compartment(tm, tid, !initial_ascii);
        let svc_ptr = self as *const JyutTextService_Impl as usize;
        let _ = ui::ensure_window(hinst);
        ui::set_service_ptr(svc_ptr);
        install_thread_hook(svc_ptr);
        if let Ok(mut st) = self.state.try_borrow_mut() {
            st.hook_service_ptr = svc_ptr;
        }
        Ok(())
    }

    fn Deactivate(&self) -> Result<()> {
        trace_log("Deactivate");
        let svc_ptr = self as *const JyutTextService_Impl as usize;
        uninstall_thread_hook(svc_ptr);
        ui::set_service_ptr(0);
        ui::destroy_window();
        let (tm, tid, cookie, lb_item) = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return Ok(());
            };
            if let Some(eng) = st.engine.as_mut() {
                eng.flush();
            }
            st.hook_service_ptr = 0;
            st.composition = None;
            st.engine = None;
            st.last_hwnd = 0;
            st.last_exe.clear();
            st.exe_dirty = false;
            st.cached_key = None;
            st.langbar_btn = None;
            st.langbar_shared = None;
            st.pending_dismiss_return = false;
            st.eat_return_up = false;
            (
                st.thread_mgr.take(),
                st.client_id,
                st.sink_cookie,
                st.langbar_item.take(),
            )
        };
        if let Some(tm) = tm {
            unsafe {
                if let Ok(lb_mgr) = tm.cast::<ITfLangBarItemMgr>() {
                    if let Some(item) = lb_item {
                        let _ = lb_mgr.RemoveItem(&item);
                    }
                }
                if let Ok(key_mgr) = tm.cast::<ITfKeystrokeMgr>() {
                    let _ = key_mgr.UnadviseKeyEventSink(tid);
                }
                if cookie != TF_INVALID_COOKIE {
                    if let Ok(source) = tm.cast::<windows::Win32::UI::TextServices::ITfSource>() {
                        let _ = source.UnadviseSink(cookie);
                    }
                }
            }
        }
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for JyutTextService_Impl {
    fn ActivateEx(&self, ptim: Option<&ITfThreadMgr>, tid: u32, _dwflags: u32) -> Result<()> {
        self.Activate(ptim, tid)
    }
}

impl ITfKeyEventSink_Impl for JyutTextService_Impl {
    fn OnSetFocus(&self, _fforeground: BOOL) -> Result<()> {
        if let Ok(mut st) = self.state.try_borrow_mut() {
            st.sync_foreground_app();
        }
        Ok(())
    }

    fn OnTestKeyDown(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        let vk = wparam.0 as u16;
        let Some(ev) = translate_vk(vk, lparam.0) else {
            if let Ok(mut st) = self.state.try_borrow_mut() {
                st.cached_key = None;
            }
            return Ok(BOOL(0));
        };
        let (would_eat, should_hide) = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return Ok(BOOL(0));
            };
            st.cached_key = Some((vk, lparam.0, ev.clone()));
            st.sync_foreground_app();
            let (ret_action, eat, hide) = {
                let Some(eng) = st.engine.as_mut() else {
                    return Ok(BOOL(0));
                };
                if ev.code == KeyCode::Return && !ev.modifiers.has_shortcut_mod() && !ev.modifiers.shift {
                    if eng.is_composing() {
                        (Some((false, true)), true, false)
                    } else if eng.state().is_prediction {
                        (Some((true, true)), true, false)
                    } else {
                        (Some((false, false)), false, false)
                    }
                } else {
                    let eat = eng.would_consume_key(&ev);
                    let hide = if !eat
                        && !eng.is_composing()
                        && (eng.state().is_prediction || ui::is_candidate_visible())
                        && !matches!(ev.code, KeyCode::Unknown)
                    {
                        let _ = eng.reset();
                        true
                    } else {
                        false
                    };
                    (None, eat, hide)
                }
            };
            if let Some((pending, eat_up)) = ret_action {
                st.pending_dismiss_return = pending;
                st.eat_return_up = eat_up;
                return Ok(BOOL(eat as i32));
            }
            (eat, hide)
        };
        if should_hide {
            ui::hide_window();
        }
        Ok(BOOL(would_eat as i32))
    }

    fn OnTestKeyUp(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> Result<BOOL> {
        const VK_RETURN_CODE: u16 = 0x0D;
        if wparam.0 as u16 == VK_RETURN_CODE {
            if let Ok(st) = self.state.try_borrow() {
                if st.eat_return_up {
                    return Ok(BOOL(1));
                }
            }
        }
        Ok(BOOL(0))
    }

    fn OnKeyDown(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        let vk = wparam.0 as u16;
        let cached = self
            .state
            .try_borrow_mut()
            .ok()
            .and_then(|mut st| st.cached_key.take())
            .and_then(|(cvk, clp, ev)| (cvk == vk && clp == lparam.0).then_some(ev));
        let Some(ev) = cached.or_else(|| translate_vk(vk, lparam.0)) else {
            return Ok(BOOL(0));
        };
        let (dismiss_only, resp, badge_toast) = {
            let Ok(mut st) = self.state.try_borrow_mut() else {
                return Ok(BOOL(0));
            };
            let dismiss = ev.code == KeyCode::Return
                && !ev.modifiers.has_shortcut_mod()
                && !ev.modifiers.shift
                && (st.pending_dismiss_return
                    || st
                        .engine
                        .as_ref()
                        .is_some_and(|eng| !eng.is_composing() && eng.state().is_prediction));
            st.pending_dismiss_return = false;
            if dismiss {
                st.eat_return_up = true;
                let Some(eng) = st.engine.as_mut() else {
                    return Ok(BOOL(0));
                };
                let _ = eng.reset();
                (true, None, None)
            } else {
                let (r, flushed, badge) = {
                    let h = st.hinstance;
                    let rect = st.last_valid_rect;
                    let Some(eng) = st.engine.as_mut() else {
                        return Ok(BOOL(0));
                    };
                    let prev_punct = eng.config.full_width_punct;
                    let prev_simp = eng.config.simplified_chinese;
                    let r = eng.process_key(ev);
                    let badge = if r.state.full_width_punct != prev_punct {
                        Some((h, rect, if r.state.full_width_punct { "全" } else { "半" }, r.state.full_width_punct))
                    } else if r.state.simplified_chinese != prev_simp {
                        Some((h, rect, if r.state.simplified_chinese { "簡" } else { "繁" }, r.state.simplified_chinese))
                    } else {
                        None
                    };
                    (r, eng.take_userdb_flushed(), badge)
                };
                if flushed {
                    st.userdb_mtime = file_mtime(&st.user_dir.join("userdb.json"));
                }
                (false, Some(r), badge)
            }
        };
        if dismiss_only {
            ui::hide_window();
            return Ok(BOOL(1));
        }
        let Some(resp) = resp else {
            return Ok(BOOL(0));
        };
        if let Some((hinst, cached_rect, label, accent)) = badge_toast {
            let anchor = pic
                .and_then(|ctx| {
                    let tid = self.state.try_borrow().ok()?.client_id;
                    query_caret_rect(ctx, tid)
                })
                .or(cached_rect)
                .unwrap_or_else(fallback_caret_rect);
            let toast_y = if anchor.top > 48 {
                anchor.top - 36
            } else {
                anchor.bottom + 4
            };
            ui::show_badge_toast(hinst, label, accent, anchor.left + 4, toast_y);
            if resp.state.page_candidates.is_empty() && resp.state.preedit.is_empty() {
                return Ok(BOOL(resp.handled as i32));
            }
        }
        if let Some(ctx) = pic {
            let sink: ITfCompositionSink = self.to_interface();
            self.apply_response(ctx, &resp, sink);
        }
        Ok(BOOL(resp.handled as i32))
    }

    fn OnKeyUp(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> Result<BOOL> {
        const VK_RETURN_CODE: u16 = 0x0D;
        if wparam.0 as u16 == VK_RETURN_CODE {
            if let Ok(mut st) = self.state.try_borrow_mut() {
                if st.eat_return_up {
                    st.eat_return_up = false;
                    return Ok(BOOL(1));
                }
            }
        }
        Ok(BOOL(0))
    }

    fn OnPreservedKey(
        &self,
        _pic: Option<&ITfContext>,
        _rguid: *const windows_core::GUID,
    ) -> Result<BOOL> {
        Ok(BOOL(0))
    }
}

impl ITfThreadMgrEventSink_Impl for JyutTextService_Impl {
    fn OnInitDocumentMgr(&self, _pdim: Option<&ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _pdim: Option<&ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(
        &self,
        _pdimfocus: Option<&ITfDocumentMgr>,
        _pdimprevfocus: Option<&ITfDocumentMgr>,
    ) -> Result<()> {
        if let Ok(mut st) = self.state.try_borrow_mut() {
            st.cached_key = None;
            st.pending_dismiss_return = false;
            st.eat_return_up = false;
            if let Some(eng) = st.engine.as_mut() {
                if !eng.is_composing() {
                    let _ = eng.reset();
                }
            }
        }
        ui::hide_window();
        Ok(())
    }
    fn OnPushContext(&self, _pic: Option<&ITfContext>) -> Result<()> {
        Ok(())
    }
    fn OnPopContext(&self, _pic: Option<&ITfContext>) -> Result<()> {
        Ok(())
    }
}

impl ITfDisplayAttributeProvider_Impl for JyutTextService_Impl {
    fn EnumDisplayAttributeInfo(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        Ok(JyutDisplayAttrEnum {
            pos: RefCell::new(0),
        }
        .into())
    }

    fn GetDisplayAttributeInfo(&self, guid: *const GUID) -> Result<ITfDisplayAttributeInfo> {
        if guid.is_null() {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            if *guid == GUID_DISPLAY_ATTR_INPUT {
                Ok(JyutInputDisplayAttr.into())
            } else {
                Err(E_FAIL.into())
            }
        }
    }
}

impl ITfCompositionSink_Impl for JyutTextService_Impl {
    fn OnCompositionTerminated(
        &self,
        _ecwrite: u32,
        _pcomposition: Option<&ITfComposition>,
    ) -> Result<()> {
        let should_hide = if let Ok(mut st) = self.state.try_borrow_mut() {
            let had_comp = st.composition.take().is_some();
            let eng_composing = st.engine.as_ref().is_some_and(|e| e.is_composing());
            if had_comp || eng_composing {
                if let Some(eng) = st.engine.as_mut() {
                    eng.clear_composition();
                }
                true
            } else {
                false
            }
        } else {
            false
        };
        if should_hide {
            ui::hide_window();
        }
        Ok(())
    }
}

#[implement(ITfEditSession)]
struct CaretQueryEditSession {
    context: ITfContext,
    out_rect: RefCell<RECT>,
}

impl ITfEditSession_Impl for CaretQueryEditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let mut sel = [TF_SELECTION::default()];
            let mut fetched = 0u32;
            if self
                .context
                .GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut fetched)
                .is_ok()
                && fetched > 0
            {
                if let Some(ref range) = *sel[0].range {
                    capture_range_rect(&self.context, ec, range, &self.out_rect);
                }
                let _ = std::mem::ManuallyDrop::take(&mut sel[0].range);
            }
            let valid = self
                .out_rect
                .try_borrow()
                .map(|r| is_valid_rect(&r))
                .unwrap_or(false);
            if !valid {
                if let Ok(view) = self.context.GetActiveView() {
                    if let Ok(rc) = view.GetScreenExt() {
                        if is_valid_rect(&rc) {
                            if let Ok(mut slot) = self.out_rect.try_borrow_mut() {
                                *slot = RECT {
                                    left: rc.left + 12,
                                    top: rc.top + 8,
                                    right: rc.left + 14,
                                    bottom: rc.top + 30,
                                };
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn query_caret_rect(context: &ITfContext, client_id: u32) -> Option<RECT> {
    let session = CaretQueryEditSession {
        context: context.clone(),
        out_rect: RefCell::new(RECT::default()),
    };
    let es: ITfEditSession = session.into();
    let hr = unsafe { context.RequestEditSession(client_id, &es, TF_ES_SYNC | TF_ES_READ) };
    if hr.is_ok() {
        let impl_ref: &CaretQueryEditSession = unsafe { es.as_impl() };
        if let Ok(r) = impl_ref.out_rect.try_borrow() {
            if is_valid_rect(&r) {
                return Some(*r);
            }
        }
    }
    None
}

#[implement(ITfEditSession)]
struct CompositionEditSession {
    context: ITfContext,
    existing: Option<ITfComposition>,
    sink: ITfCompositionSink,
    commit_text: Option<String>,
    preedit: String,
    cursor_utf16: i32,
    out_comp: RefCell<Option<ITfComposition>>,
    out_rect: RefCell<RECT>,
}

unsafe fn apply_input_display_attr(context: &ITfContext, ec: u32, range: &ITfRange) {
    let atom = get_input_attr_atom();
    if atom == 0 {
        return;
    }
    if let Ok(prop) = context.GetProperty(&GUID_PROP_ATTRIBUTE) {
        let val = VARIANT::from(atom as i32);
        let _ = prop.SetValue(ec, range, &val);
    }
}

unsafe fn move_caret_to_offset(context: &ITfContext, ec: u32, range: &ITfRange, utf16_offset: i32) {
    if let Ok(caret) = range.Clone() {
        let _ = caret.Collapse(ec, TF_ANCHOR_START);
        if utf16_offset > 0 {
            let mut shifted = 0i32;
            let _ = caret.ShiftEnd(ec, utf16_offset, &mut shifted, std::ptr::null());
            let _ = caret.Collapse(ec, TF_ANCHOR_END);
        }
        let mut sel = [TF_SELECTION {
            range: std::mem::ManuallyDrop::new(Some(caret)),
            style: TF_SELECTIONSTYLE {
                ase: TF_AE_NONE,
                fInterimChar: BOOL(0),
            },
        }];
        let _ = context.SetSelection(ec, &sel);
        let _ = std::mem::ManuallyDrop::take(&mut sel[0].range);
    }
}

unsafe fn move_caret_to_end(context: &ITfContext, ec: u32, range: &ITfRange) {
    if let Ok(caret) = range.Clone() {
        let _ = caret.Collapse(ec, TF_ANCHOR_END);
        let mut sel = [TF_SELECTION {
            range: std::mem::ManuallyDrop::new(Some(caret)),
            style: TF_SELECTIONSTYLE {
                ase: TF_AE_NONE,
                fInterimChar: BOOL(0),
            },
        }];
        let _ = context.SetSelection(ec, &sel);
        let _ = std::mem::ManuallyDrop::take(&mut sel[0].range);
    }
}

unsafe fn capture_range_rect(
    context: &ITfContext,
    ec: u32,
    range: &ITfRange,
    out_rect: &RefCell<RECT>,
) {
    if let Ok(view) = context.GetActiveView() {
        let mut rc = RECT::default();
        let mut clipped = BOOL(0);
        if view.GetTextExt(ec, range, &mut rc, &mut clipped).is_ok() && is_valid_rect(&rc) {
            if let Ok(mut slot) = out_rect.try_borrow_mut() {
                *slot = rc;
            }
        }
    }
}

fn with_utf16_slice<R>(s: &str, f: impl FnOnce(&[u16]) -> R) -> R {
    let mut stack = [0u16; 128];
    let mut len = 0usize;
    let mut overflow = false;
    for unit in s.encode_utf16() {
        if len >= stack.len() {
            overflow = true;
            break;
        }
        stack[len] = unit;
        len += 1;
    }
    if !overflow {
        f(&stack[..len])
    } else {
        let heap: Vec<u16> = s.encode_utf16().collect();
        f(&heap)
    }
}

impl ITfEditSession_Impl for CompositionEditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let mut active = self.existing.clone();

            // Commit text (update range, end composition BEFORE advancing caret so Chrome doesn't re-enter)
            if let Some(ref commit) = self.commit_text {
                with_utf16_slice(commit, |w| {
                    let mut committed_ok = false;
                    if let Some(comp) = active.take() {
                        if let Ok(range) = comp.GetRange() {
                            if range.SetText(ec, 0, w).is_ok() {
                                committed_ok = true;
                                let _ = comp.EndComposition(ec);
                                move_caret_to_end(&self.context, ec, &range);
                                capture_range_rect(&self.context, ec, &range, &self.out_rect);
                            } else {
                                let _ = comp.EndComposition(ec);
                            }
                        } else {
                            let _ = comp.EndComposition(ec);
                        }
                    }
                    if !committed_ok {
                        if let Ok(ias) = self.context.cast::<ITfInsertAtSelection>() {
                            if let Ok(range) = ias.InsertTextAtSelection(
                                ec,
                                windows::Win32::UI::TextServices::INSERT_TEXT_AT_SELECTION_FLAGS(0),
                                w,
                            ) {
                                move_caret_to_end(&self.context, ec, &range);
                                capture_range_rect(&self.context, ec, &range, &self.out_rect);
                            }
                        }
                    }
                });
            }

            // Update or close inline preedit composition
            if self.preedit.is_empty() {
                if let Some(comp) = active.take() {
                    if let Ok(range) = comp.GetRange() {
                        let _ = range.SetText(ec, 0, &[]);
                        let _ = comp.EndComposition(ec);
                        move_caret_to_end(&self.context, ec, &range);
                    } else {
                        let _ = comp.EndComposition(ec);
                    }
                }
            } else {
                with_utf16_slice(&self.preedit, |w| {
                    let mut updated = false;
                    if let Some(ref comp) = active {
                        if let Ok(range) = comp.GetRange() {
                            if range.SetText(ec, 0, w).is_ok() {
                                apply_input_display_attr(&self.context, ec, &range);
                                capture_range_rect(&self.context, ec, &range, &self.out_rect);
                                move_caret_to_offset(&self.context, ec, &range, self.cursor_utf16);
                                updated = true;
                            }
                        }
                        if !updated {
                            let _ = comp.EndComposition(ec);
                            active = None;
                        }
                    }
                    if active.is_none() {
                        if let (Ok(ctx_comp), Ok(ias)) = (
                            self.context.cast::<ITfContextComposition>(),
                            self.context.cast::<ITfInsertAtSelection>(),
                        ) {
                            if let Ok(range) = ias.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[]) {
                                if let Ok(comp) = ctx_comp.StartComposition(ec, &range, &self.sink) {
                                    if let Ok(crange) = comp.GetRange() {
                                        if crange.SetText(ec, 0, w).is_ok() {
                                            apply_input_display_attr(&self.context, ec, &crange);
                                            capture_range_rect(&self.context, ec, &crange, &self.out_rect);
                                            move_caret_to_offset(&self.context, ec, &crange, self.cursor_utf16);
                                        }
                                    }
                                    active = Some(comp);
                                }
                            }
                        }
                    }
                });
            }

            if let Ok(mut slot) = self.out_comp.try_borrow_mut() {
                *slot = active;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::with_utf16_slice;

    #[test]
    fn with_utf16_slice_matches_vec_for_stack_and_heap_paths() {
        for sample in [
            "",
            "seungheui",
            "我想去食飯😀",
            &"粵".repeat(128),
            &"粵".repeat(200),
            &"😀".repeat(80),
        ] {
            let expected: Vec<u16> = sample.encode_utf16().collect();
            with_utf16_slice(sample, |got| {
                assert_eq!(got, expected.as_slice());
            });
        }
    }
}
