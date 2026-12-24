//! Windows Text Services Framework (TSF) COM processor backed by `ime_core::Engine`.

use crate::keys::{translate_vk, ShiftTapTracker};
use crate::ui;
use ime_core::{ActionResponse, CompiledBundle, Config, Engine, UserDb};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use windows::core::{implement, AsImpl, IUnknownImpl, Interface, Result};
use windows::Win32::Foundation::{BOOL, CloseHandle, HINSTANCE, LPARAM, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext,
    ITfContextComposition, ITfDocumentMgr, ITfEditSession, ITfEditSession_Impl,
    ITfInsertAtSelection, ITfKeyEventSink, ITfKeyEventSink_Impl, ITfKeystrokeMgr,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfTextInputProcessor_Impl,
    ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl, TF_ES_ASYNCDONTCARE,
    TF_ES_READWRITE, TF_ES_SYNC, TF_IAS_QUERYONLY, TF_INVALID_COOKIE,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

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
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        PathBuf::from(full)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase()
    }
}

struct ProcessorState {
    thread_mgr: Option<ITfThreadMgr>,
    client_id: u32,
    sink_cookie: u32,
    composition: Option<ITfComposition>,
    engine: Option<Engine>,
    shift_tracker: ShiftTapTracker,
    hinstance: HINSTANCE,
    last_hwnd: isize,
    last_exe: String,
}

impl ProcessorState {
    fn sync_foreground_app(&mut self) {
        let hwnd = unsafe { GetForegroundWindow() };
        let key = hwnd.0 as isize;
        if key != self.last_hwnd {
            self.last_hwnd = key;
            self.last_exe = foreground_exe_name_for(hwnd);
        }
        if let Some(eng) = self.engine.as_mut() {
            eng.set_client_app(&self.last_exe);
        }
    }
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfCompositionSink
)]
pub struct JyutTextService {
    state: RefCell<ProcessorState>,
}

impl JyutTextService {
    pub fn new(hinstance: HINSTANCE) -> Self {
        Self {
            state: RefCell::new(ProcessorState {
                thread_mgr: None,
                client_id: 0,
                sink_cookie: TF_INVALID_COOKIE,
                composition: None,
                engine: None,
                shift_tracker: ShiftTapTracker::default(),
                hinstance,
                last_hwnd: 0,
                last_exe: String::new(),
            }),
        }
    }

    fn init_engine(hinstance: HINSTANCE) -> Option<Engine> {
        let dir = get_module_dir(hinstance);
        let dat = dir.join("jyutime.dat");
        let bundle = CompiledBundle::load_from_file(&dat).ok()?;
        let user_dir = get_appdata_dir();
        let cfg = Config::load_or_default(&user_dir.join("config.json"));
        let udb = UserDb::load_or_create(user_dir.join("userdb.json"));
        Some(Engine::new(Arc::new(bundle), cfg, udb).with_user_dir(user_dir))
    }

    fn apply_response(
        &self,
        context: &ITfContext,
        resp: &ActionResponse,
        sink: ITfCompositionSink,
    ) {
        let (hinst, existing_comp, client_id) = {
            let st = self.state.borrow();
            (st.hinstance, st.composition.clone(), st.client_id)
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
            out_comp: RefCell::new(None),
            out_rect: RefCell::new(RECT::default()),
        };
        let es: ITfEditSession = session.into();
        let flags = TF_ES_SYNC | TF_ES_READWRITE | TF_ES_ASYNCDONTCARE;
        let hr = unsafe { context.RequestEditSession(client_id, &es, flags) };
        if hr.is_ok() {
            let impl_ref: &CompositionEditSession = unsafe { es.as_impl() };
            self.state.borrow_mut().composition = impl_ref.out_comp.borrow().clone();
            let rect = *impl_ref.out_rect.borrow();
            if resp.state.page_candidates.is_empty() {
                ui::hide_window();
            } else {
                let x = rect.left;
                let y = if rect.bottom > 0 { rect.bottom + 4 } else { rect.top + 24 };
                ui::show_candidates(hinst, &resp.state, x, y);
            }
        }
    }
}

impl ITfTextInputProcessor_Impl for JyutTextService_Impl {
    fn Activate(&self, ptim: Option<&ITfThreadMgr>, tid: u32) -> Result<()> {
        let Some(tm) = ptim else {
            return Ok(());
        };
        let hinst = self.state.borrow().hinstance;
        let engine = JyutTextService::init_engine(hinst);
        {
            let mut st = self.state.borrow_mut();
            st.thread_mgr = Some(tm.clone());
            st.client_id = tid;
            st.engine = engine;
        }
        unsafe {
            let key_mgr: ITfKeystrokeMgr = tm.cast()?;
            let key_sink: ITfKeyEventSink = self.to_interface();
            let _ = key_mgr.AdviseKeyEventSink(tid, &key_sink, true);
            let source: windows::Win32::UI::TextServices::ITfSource = tm.cast()?;
            let tm_sink: ITfThreadMgrEventSink = self.to_interface();
            if let Ok(cookie) = source.AdviseSink(&ITfThreadMgrEventSink::IID, &tm_sink) {
                self.state.borrow_mut().sink_cookie = cookie;
            }
        }
        Ok(())
    }

    fn Deactivate(&self) -> Result<()> {
        ui::hide_window();
        let (tm, tid, cookie) = {
            let mut st = self.state.borrow_mut();
            if let Some(eng) = st.engine.as_mut() {
                eng.flush();
            }
            st.composition = None;
            st.engine = None;
            st.last_hwnd = 0;
            st.last_exe.clear();
            (st.thread_mgr.take(), st.client_id, st.sink_cookie)
        };
        if let Some(tm) = tm {
            unsafe {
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
        self.state.borrow_mut().sync_foreground_app();
        Ok(())
    }

    fn OnTestKeyDown(
        &self,
        _pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        let vk = wparam.0 as u16;
        // Track Shift taps here because TSF only calls OnKeyDown if OnTestKeyDown returns TRUE.
        self.state.borrow_mut().shift_tracker.on_key_down(vk);
        let Some(ev) = translate_vk(vk, lparam.0) else {
            return Ok(BOOL(0));
        };
        let (would_eat, should_hide) = {
            let mut st = self.state.borrow_mut();
            st.sync_foreground_app();
            let Some(eng) = st.engine.as_mut() else {
                return Ok(BOOL(0));
            };
            let eat = eng.would_consume_key(&ev);
            let hide = if !eat && !eng.is_composing() && !eng.state().ascii_mode {
                let _ = eng.reset();
                true
            } else {
                false
            };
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
        let vk = wparam.0 as u16;
        let want_up = self.state.borrow().shift_tracker.would_fire_on_key_up(vk);
        Ok(BOOL(want_up as i32))
    }

    fn OnKeyDown(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        let vk = wparam.0 as u16;
        let Some(ev) = translate_vk(vk, lparam.0) else {
            return Ok(BOOL(0));
        };
        let resp = {
            let mut st = self.state.borrow_mut();
            st.sync_foreground_app();
            let Some(eng) = st.engine.as_mut() else {
                return Ok(BOOL(0));
            };
            eng.process_key(ev)
        };
        if let Some(ctx) = pic {
            let sink: ITfCompositionSink = self.to_interface();
            self.apply_response(ctx, &resp, sink);
        }
        Ok(BOOL(resp.handled as i32))
    }

    fn OnKeyUp(
        &self,
        pic: Option<&ITfContext>,
        wparam: WPARAM,
        _lparam: LPARAM,
    ) -> Result<BOOL> {
        let vk = wparam.0 as u16;
        let fired = self.state.borrow_mut().shift_tracker.on_key_up(vk);
        if fired {
            let (hinst, resp) = {
                let mut st = self.state.borrow_mut();
                let h = st.hinstance;
                let r = st.engine.as_mut().map(|e| e.handle_shift_tap());
                (h, r)
            };
            if let (Some(ctx), Some(r)) = (pic, resp) {
                let sink: ITfCompositionSink = self.to_interface();
                self.apply_response(ctx, &r, sink);
                let mut pt = windows::Win32::Foundation::POINT::default();
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
                }
                ui::show_mode_toast(hinst, r.state.ascii_mode, pt.x + 8, pt.y - 38);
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

impl ITfCompositionSink_Impl for JyutTextService_Impl {
    fn OnCompositionTerminated(
        &self,
        _ecwrite: u32,
        _pcomposition: Option<&ITfComposition>,
    ) -> Result<()> {
        self.state.borrow_mut().composition = None;
        if let Some(eng) = self.state.borrow_mut().engine.as_mut() {
            eng.clear_composition();
        }
        ui::hide_window();
        Ok(())
    }
}

#[implement(ITfEditSession)]
struct CompositionEditSession {
    context: ITfContext,
    existing: Option<ITfComposition>,
    sink: ITfCompositionSink,
    commit_text: Option<String>,
    preedit: String,
    out_comp: RefCell<Option<ITfComposition>>,
    out_rect: RefCell<RECT>,
}

impl ITfEditSession_Impl for CompositionEditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let mut active = self.existing.clone();

            // Commit text (ends existing composition cleanly or inserts at caret)
            if let Some(ref commit) = self.commit_text {
                let w: Vec<u16> = commit.encode_utf16().collect();
                if let Some(comp) = active.take() {
                    if let Ok(range) = comp.GetRange() {
                        let _ = range.SetText(ec, 0, &w);
                    }
                    let _ = comp.EndComposition(ec);
                } else if let Ok(ias) = self.context.cast::<ITfInsertAtSelection>() {
                    let _ = ias.InsertTextAtSelection(
                        ec,
                        windows::Win32::UI::TextServices::INSERT_TEXT_AT_SELECTION_FLAGS(0),
                        &w,
                    );
                }
            }

            // Update or close inline preedit composition
            if self.preedit.is_empty() {
                if let Some(comp) = active.take() {
                    if let Ok(range) = comp.GetRange() {
                        let _ = range.SetText(ec, 0, &[]);
                    }
                    let _ = comp.EndComposition(ec);
                }
            } else {
                let w: Vec<u16> = self.preedit.encode_utf16().collect();
                if active.is_none() {
                    if let (Ok(ctx_comp), Ok(ias)) = (
                        self.context.cast::<ITfContextComposition>(),
                        self.context.cast::<ITfInsertAtSelection>(),
                    ) {
                        if let Ok(range) =
                            ias.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[])
                        {
                            if let Ok(comp) =
                                ctx_comp.StartComposition(ec, &range, &self.sink)
                            {
                                active = Some(comp);
                            }
                        }
                    }
                }
                if let Some(ref comp) = active {
                    if let Ok(range) = comp.GetRange() {
                        let _ = range.SetText(ec, 0, &w);
                        if let Ok(view) = self.context.GetActiveView() {
                            let mut rc = RECT::default();
                            let mut clipped = BOOL(0);
                            if view.GetTextExt(ec, &range, &mut rc, &mut clipped).is_ok() {
                                *self.out_rect.borrow_mut() = rc;
                            }
                        }
                    }
                }
            }

            *self.out_comp.borrow_mut() = active;
        }
        Ok(())
    }
}
