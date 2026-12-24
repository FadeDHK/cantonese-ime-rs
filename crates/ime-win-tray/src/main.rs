#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "windows"))]
fn main() {}

#[cfg(target_os = "windows")]
fn main() {
    win_tray::run();
}

#[cfg(target_os = "windows")]
mod win_tray {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Input::Ime::{ImmDisableIME, ImmDisableTextFrameService};
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION,
        NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
        FindWindowW, GetCursorPos, GetMessageW, LoadImageW, PostQuitMessage, RegisterClassExW,
        RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem, ShowWindow,
        TrackPopupMenuEx, TranslateMessage, HICON, IMAGE_ICON, LR_SHARED, MF_SEPARATOR, MF_STRING,
        MSG, SW_RESTORE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, WNDCLASSEXW,
    };

    const WM_TRAYICON: u32 = 0x8000 + 42;
    const WM_DESTROY: u32 = 0x0002;
    const WM_CONTEXTMENU: u32 = 0x007B;
    const NIN_SELECT: u32 = 0x0400;
    const NIN_KEYSELECT: u32 = 0x0401;

    const CMD_SETTINGS: usize = 1001;
    const CMD_DEPLOY: usize = 1002;
    const CMD_OPEN_DIR: usize = 1003;
    const CMD_EXIT: usize = 1004;
    const CMD_SYNC_NOW: usize = 1005;

    static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
    static LAST_OPEN_MS: AtomicU64 = AtomicU64::new(0);
    static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);
    static SYNC_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

    struct SyncGuard;
    impl Drop for SyncGuard {
        fn drop(&mut self) {
            SYNC_IN_PROGRESS.store(false, Ordering::SeqCst);
        }
    }

    fn run_sync_once(is_auto: bool) {
        if SYNC_IN_PROGRESS
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let _guard = SyncGuard;
        let dir = user_dir();
        if let Err(e) = ime_core::gdrive::sync_user_dir_snapshot(&dir) {
            let prefix = if is_auto { "自動同步失敗" } else { "同步失敗" };
            ime_core::gdrive::write_sync_status(&dir, &format!("{prefix}：{e}"));
        }
    }

    fn sleep_interruptible(secs: u64) -> bool {
        for _ in 0..secs {
            if SHUTDOWN_REQUESTED.load(Ordering::Relaxed) {
                return false;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        !SHUTDOWN_REQUESTED.load(Ordering::Relaxed)
    }

    fn file_mtime(path: &std::path::Path) -> Option<SystemTime> {
        std::fs::metadata(path).ok()?.modified().ok()
    }

    fn spawn_auto_sync_loop() {
        let _ = std::thread::Builder::new()
            .name("jyutime-auto-sync".to_string())
            .spawn(|| {
                if !sleep_interruptible(10) {
                    return;
                }
                let mut last_attempt_epoch: i64 = 0;
                let mut cached_cfg_mt: Option<SystemTime> = None;
                let mut cached_cfg = ime_core::Config::default();
                let mut cfg_loaded = false;
                let mut cached_tok_mt: Option<SystemTime> = None;
                let mut cached_connected = false;
                loop {
                    let dir = user_dir();
                    let cfg_path = dir.join("config.json");
                    let cfg_mt = file_mtime(&cfg_path);
                    if !cfg_loaded || cfg_mt != cached_cfg_mt {
                        cached_cfg = ime_core::Config::load_or_default(&cfg_path);
                        cached_cfg_mt = cfg_mt;
                        cfg_loaded = true;
                    }
                    let tok_path = dir.join("gdrive_token.json");
                    let tok_mt = file_mtime(&tok_path);
                    if tok_mt != cached_tok_mt {
                        cached_connected = ime_core::gdrive::status(&dir).connected;
                        cached_tok_mt = tok_mt;
                    }
                    let has_folder = cached_cfg
                        .sync_dir
                        .as_ref()
                        .is_some_and(|p| !p.as_os_str().is_empty());
                    if cached_cfg.auto_sync_enabled && (cached_connected || has_folder) {
                        let interval = cached_cfg.auto_sync_interval_secs.max(60) as i64;
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        let last_sync = ime_core::gdrive::read_last_sync(&dir).unwrap_or(0);
                        if now.saturating_sub(last_sync) >= interval
                            && now.saturating_sub(last_attempt_epoch) >= interval
                        {
                            last_attempt_epoch = now;
                            run_sync_once(true);
                        }
                    }
                    if !sleep_interruptible(15) {
                        break;
                    }
                }
            });
    }

    fn module_dir() -> PathBuf {
        let mut buf = [0u16; 512];
        let len = unsafe { GetModuleFileNameW(HINSTANCE::default(), &mut buf) } as usize;
        let path = String::from_utf16_lossy(&buf[..len]);
        PathBuf::from(path)
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn user_dir() -> PathBuf {
        std::env::var_os("APPDATA")
            .map(|p| PathBuf::from(p).join("JyutIME"))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    fn open_settings() {
        unsafe {
            if let Ok(existing) = FindWindowW(PCWSTR::null(), w!("JyutIME 設定")) {
                if !existing.0.is_null() {
                    let _ = ShowWindow(existing, SW_RESTORE);
                    let _ = SetForegroundWindow(existing);
                    return;
                }
            }
        }
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let prev = LAST_OPEN_MS.load(Ordering::Relaxed);
        if prev != 0 && now_ms.saturating_sub(prev) < 600 {
            return;
        }
        LAST_OPEN_MS.store(now_ms, Ordering::Relaxed);

        let dir = module_dir();
        let exe = dir.join("jyutime-settings.exe");
        if exe.is_file() {
            let _ = std::process::Command::new(&exe).current_dir(&dir).spawn();
        }
    }

    fn open_user_dir() {
        let dir = user_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
    }

    fn redeploy_now() {
        let dir = user_dir();
        let _ = std::fs::create_dir_all(&dir);
        let stamp = dir.join("deploy.stamp");
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let _ = std::fs::write(stamp, ts.to_string());
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/IM", "ctfmon.exe"])
            .output();
        let _ = std::process::Command::new(r"C:\Windows\System32\ctfmon.exe").spawn();
    }

    fn add_tray_icon(hwnd: HWND, hinst: HINSTANCE) {
        unsafe {
            let hicon = LoadImageW(
                hinst,
                PCWSTR(1usize as *const u16),
                IMAGE_ICON,
                32,
                32,
                LR_SHARED,
            )
            .map(|h| HICON(h.0))
            .unwrap_or_default();

            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAYICON,
                hIcon: hicon,
                ..Default::default()
            };
            let tip: Vec<u16> = "JyutIME 粵拼（左鍵開啟設定，右鍵選單）".encode_utf16().collect();
            let n = tip.len().min(nid.szTip.len() - 1);
            nid.szTip[..n].copy_from_slice(&tip[..n]);

            let _ = Shell_NotifyIconW(NIM_ADD, &nid);
            nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
        }
    }

    fn remove_tray_icon(hwnd: HWND) {
        unsafe {
            let nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    fn show_context_menu(hwnd: HWND) {
        unsafe {
            let Ok(hmenu) = CreatePopupMenu() else {
                return;
            };
            let add = |id: usize, text: &str| {
                let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                let _ = AppendMenuW(hmenu, MF_STRING, id, PCWSTR(w.as_ptr()));
            };
            add(CMD_SETTINGS, "開啟 JyutIME 設定…");
            add(CMD_SYNC_NOW, "立即雲端同步");
            add(CMD_DEPLOY, "重新部署 JyutIME (熱重載詞庫與設定)");
            add(CMD_OPEN_DIR, "開啟設定資料夾");
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            add(CMD_EXIT, "退出托盤圖示");
            let _ = SetMenuDefaultItem(hmenu, CMD_SETTINGS as u32, 0);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenuEx(
                hmenu,
                (TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN | TPM_BOTTOMALIGN).0,
                pt.x,
                pt.y,
                hwnd,
                None,
            );
            let _ = DestroyMenu(hmenu);

            match cmd.0 as usize {
                CMD_SETTINGS => open_settings(),
                CMD_SYNC_NOW => {
                    std::thread::spawn(|| run_sync_once(false));
                }
                CMD_DEPLOY => redeploy_now(),
                CMD_OPEN_DIR => open_user_dir(),
                CMD_EXIT => {
                    SHUTDOWN_REQUESTED.store(true, Ordering::Relaxed);
                    remove_tray_icon(hwnd);
                    PostQuitMessage(0);
                }
                _ => {}
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let tb_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
        if tb_msg != 0 && msg == tb_msg {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            add_tray_icon(hwnd, HINSTANCE(hinst.0));
            return LRESULT(0);
        }

        if msg == WM_TRAYICON {
            let event = (lparam.0 & 0xFFFF) as u32;
            match event {
                NIN_SELECT | NIN_KEYSELECT => open_settings(),
                WM_CONTEXTMENU => show_context_menu(hwnd),
                _ => {}
            }
            return LRESULT(0);
        }

        if msg == WM_DESTROY {
            SHUTDOWN_REQUESTED.store(true, Ordering::Relaxed);
            remove_tray_icon(hwnd);
            PostQuitMessage(0);
            return LRESULT(0);
        }

        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn run() {
        unsafe {
            let _mutex = CreateMutexW(None, false, w!("Local\\JyutIME_Tray_Mutex"));
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return;
            }
            // Prevent the tray process from loading its own TSF DLL (~18 MB WS savings).
            let _ = ImmDisableIME(u32::MAX);
            let _ = ImmDisableTextFrameService(u32::MAX);

            let hmod = GetModuleHandleW(None).unwrap_or_default();
            let hinst = HINSTANCE(hmod.0);
            let tb_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
            TASKBAR_CREATED_MSG.store(tb_msg, Ordering::Relaxed);

            let class_name = w!("JyutIMETrayWindow");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst,
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                Default::default(),
                class_name,
                w!("JyutIME Tray"),
                Default::default(),
                0,
                0,
                0,
                0,
                HWND::default(),
                None,
                hinst,
                None,
            )
            .unwrap_or_default();

            if hwnd.0.is_null() {
                return;
            }
            add_tray_icon(hwnd, hinst);
            spawn_auto_sync_loop();

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = &raw const _mutex as *const c_void;
        }
    }
}
