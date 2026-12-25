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
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Condvar, Mutex};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Input::Ime::{ImmDisableIME, ImmDisableTextFrameService};
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_WARNING,
        NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
        FindWindowW, GetCursorPos, GetMessageW, LoadImageW, PostQuitMessage, RegisterClassExW,
        RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem, ShowWindow,
        TrackPopupMenuEx, TranslateMessage, HICON, IMAGE_ICON, LR_SHARED, MF_CHECKED, MF_DISABLED,
        MF_GRAYED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SW_RESTORE, TPM_BOTTOMALIGN,
        TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, WNDCLASSEXW,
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
    const CMD_TOGGLE_SIMPLIFIED: usize = 1006;
    const CMD_TOGGLE_PUNCT: usize = 1007;
    const CMD_CHECK_UPDATE: usize = 1008;
    const CMD_TOGGLE_ACRYLIC: usize = 1009;
    const CMD_TOGGLE_JP_HINT: usize = 1010;

    static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
    static LAST_OPEN_MS: AtomicU64 = AtomicU64::new(0);
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);
    static SHUTDOWN_LOCK: Mutex<bool> = Mutex::new(false);
    static SHUTDOWN_CV: Condvar = Condvar::new();
    static SYNC_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
    static UPDATE_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

    fn request_shutdown() {
        SHUTDOWN_REQUESTED.store(true, Ordering::Relaxed);
        if let Ok(mut guard) = SHUTDOWN_LOCK.lock() {
            *guard = true;
            SHUTDOWN_CV.notify_all();
        }
    }

    struct SyncGuard;
    impl Drop for SyncGuard {
        fn drop(&mut self) {
            SYNC_IN_PROGRESS.store(false, Ordering::SeqCst);
        }
    }

    struct UpdateGuard;
    impl Drop for UpdateGuard {
        fn drop(&mut self) {
            UPDATE_IN_PROGRESS.store(false, Ordering::SeqCst);
        }
    }

    fn copy_wide_trunc(dst: &mut [u16], text: &str) {
        dst.fill(0);
        let max_units = dst.len().saturating_sub(1);
        let mut i = 0usize;
        for ch in text.chars() {
            let need = ch.len_utf16();
            if i + need > max_units {
                break;
            }
            let mut tmp = [0u16; 2];
            let encoded = ch.encode_utf16(&mut tmp);
            dst[i..i + encoded.len()].copy_from_slice(encoded);
            i += encoded.len();
        }
    }

    fn tray_tip_text(dir: &std::path::Path) -> String {
        let ver = env!("CARGO_PKG_VERSION");
        let Some(last) = ime_core::gdrive::read_last_sync(dir) else {
            return format!("JyutIME 粵拼 v{ver}（左鍵設定，右鍵選單）");
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let diff = now.saturating_sub(last);
        let ago = if diff < 60 {
            "剛剛".to_string()
        } else if diff < 3600 {
            format!("{} 分鐘前", diff / 60)
        } else {
            format!("{} 小時前", diff / 3600)
        };
        format!("JyutIME 粵拼 v{ver}｜上次同步：{ago}")
    }

    fn update_tray_tip(hwnd: HWND, tip: &str) {
        if hwnd.0.is_null() {
            return;
        }
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_TIP,
                ..Default::default()
            };
            copy_wide_trunc(&mut nid.szTip, tip);
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn show_tray_balloon(hwnd: HWND, title: &str, msg: &str, is_warning: bool) {
        if hwnd.0.is_null() {
            return;
        }
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_INFO,
                dwInfoFlags: if is_warning { NIIF_WARNING } else { NIIF_INFO },
                ..Default::default()
            };
            copy_wide_trunc(&mut nid.szInfoTitle, title);
            copy_wide_trunc(&mut nid.szInfo, msg);
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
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
        let hwnd = HWND(TRAY_HWND.load(Ordering::Relaxed) as *mut c_void);
        match ime_core::gdrive::sync_user_dir_snapshot(&dir) {
            Ok(outcome) => {
                update_tray_tip(hwnd, &tray_tip_text(&dir));
                if !is_auto {
                    show_tray_balloon(hwnd, "JyutIME 雲端同步", &outcome.summary.message, false);
                }
            }
            Err(e) => {
                let prefix = if is_auto { "自動同步失敗" } else { "同步失敗" };
                let msg = format!("{prefix}：{e}");
                ime_core::gdrive::write_sync_status(&dir, &msg);
                update_tray_tip(
                    hwnd,
                    &format!("JyutIME 粵拼 v{}｜{prefix}", env!("CARGO_PKG_VERSION")),
                );
                if !is_auto || e.contains("重新登入") {
                    show_tray_balloon(hwnd, "JyutIME 雲端同步", &msg, true);
                }
            }
        }
    }

    fn run_update_check() {
        if UPDATE_IN_PROGRESS
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let _guard = UpdateGuard;
        let hwnd = HWND(TRAY_HWND.load(Ordering::Relaxed) as *mut c_void);
        match ime_core::update_check::check_latest_release(env!("CARGO_PKG_VERSION")) {
            Ok(info) if info.has_update => {
                let msg = format!("發現新版本 v{}（目前 v{}），已開啟下載頁面。", info.latest_version, info.current_version);
                show_tray_balloon(hwnd, "JyutIME 有可用更新", &msg, false);
                let _ = std::process::Command::new("rundll32")
                    .args(["url.dll,FileProtocolHandler", &info.release_url])
                    .spawn();
            }
            Ok(info) => {
                show_tray_balloon(
                    hwnd,
                    "JyutIME 更新檢查",
                    &format!("目前已是最新版本 v{}。", info.current_version),
                    false,
                );
            }
            Err(e) => {
                show_tray_balloon(hwnd, "JyutIME 更新檢查", &e, true);
            }
        }
    }

    fn toggle_config_flag(kind: usize) {
        let dir = user_dir();
        let cfg_path = dir.join("config.json");
        let mut cfg = ime_core::Config::load_or_default(&cfg_path);
        match kind {
            CMD_TOGGLE_SIMPLIFIED => cfg.simplified_chinese = !cfg.simplified_chinese,
            CMD_TOGGLE_PUNCT => cfg.full_width_punct = !cfg.full_width_punct,
            CMD_TOGGLE_ACRYLIC => cfg.win_backdrop_acrylic = !cfg.win_backdrop_acrylic,
            CMD_TOGGLE_JP_HINT => cfg.show_jyutping_hint = !cfg.show_jyutping_hint,
            _ => return,
        }
        cfg.updated_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let _ = cfg.save_to(&cfg_path);
    }

    fn sleep_interruptible(secs: u64) -> bool {
        if SHUTDOWN_REQUESTED.load(Ordering::Relaxed) {
            return false;
        }
        let Ok(guard) = SHUTDOWN_LOCK.lock() else {
            return false;
        };
        if *guard {
            return false;
        }
        let (guard, _) = SHUTDOWN_CV
            .wait_timeout_while(guard, Duration::from_secs(secs), |done| !*done)
            .unwrap_or_else(|e| e.into_inner());
        !*guard && !SHUTDOWN_REQUESTED.load(Ordering::Relaxed)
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
                let mut cached_last_sync_mt: Option<SystemTime> = None;
                let mut cached_last_sync: i64 = 0;
                let dir = user_dir();
                let cfg_path = dir.join("config.json");
                let tok_path = dir.join("gdrive_token.json");
                let last_sync_path = dir.join("last_sync.txt");
                loop {
                    let cfg_mt = file_mtime(&cfg_path);
                    if !cfg_loaded || cfg_mt != cached_cfg_mt {
                        cached_cfg = ime_core::Config::load_or_default(&cfg_path);
                        cached_cfg_mt = cfg_mt;
                        cfg_loaded = true;
                    }
                    let tok_mt = file_mtime(&tok_path);
                    if tok_mt != cached_tok_mt {
                        cached_connected = ime_core::gdrive::status(&dir).connected;
                        cached_tok_mt = tok_mt;
                    }
                    let has_folder = cached_cfg
                        .sync_dir
                        .as_ref()
                        .is_some_and(|p| !p.as_os_str().is_empty());
                    let active = cached_cfg.auto_sync_enabled && (cached_connected || has_folder);
                    if active {
                        let ls_mt = file_mtime(&last_sync_path);
                        if ls_mt != cached_last_sync_mt {
                            cached_last_sync = ime_core::gdrive::read_last_sync(&dir).unwrap_or(0);
                            cached_last_sync_mt = ls_mt;
                        }
                        let interval = cached_cfg.auto_sync_interval_secs.max(60) as i64;
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_secs() as i64)
                            .unwrap_or(0);
                        if now.saturating_sub(cached_last_sync) >= interval
                            && now.saturating_sub(last_attempt_epoch) >= interval
                        {
                            last_attempt_epoch = now;
                            run_sync_once(true);
                            cached_last_sync_mt = file_mtime(&last_sync_path);
                            cached_last_sync = ime_core::gdrive::read_last_sync(&dir).unwrap_or(0);
                        }
                    }
                    let sleep_secs = if active { 30 } else { 60 };
                    if !sleep_interruptible(sleep_secs) {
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
        let mut kill_cmd = std::process::Command::new("taskkill");
        kill_cmd.args(["/F", "/IM", "ctfmon.exe"]);
        {
            use std::os::windows::process::CommandExt;
            kill_cmd.creation_flags(0x08000000);
        }
        let _ = kill_cmd.output();
        let _ = std::process::Command::new(r"C:\Windows\System32\ctfmon.exe").spawn();
    }

    const TRAY_ICON_RES_ID: usize = 1;

    fn add_tray_icon(hwnd: HWND, hinst: HINSTANCE) {
        unsafe {
            // winresource embeds the .ico at resource ID 1 (MAKEINTRESOURCEW(1)).
            let hicon = LoadImageW(
                hinst,
                PCWSTR(std::ptr::without_provenance::<u16>(TRAY_ICON_RES_ID)),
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
            copy_wide_trunc(&mut nid.szTip, &tray_tip_text(&user_dir()));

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
            let mut wbuf = Vec::with_capacity(64);
            let mut add_item = |id: usize, text: &str, flags| {
                wbuf.clear();
                wbuf.extend(text.encode_utf16());
                wbuf.push(0);
                let _ = AppendMenuW(hmenu, flags, id, PCWSTR(wbuf.as_ptr()));
            };
            let cfg = ime_core::Config::load_or_default(&user_dir().join("config.json"));
            let header = format!("JyutIME 粵拼 v{}", env!("CARGO_PKG_VERSION"));
            add_item(0, &header, MF_STRING | MF_DISABLED | MF_GRAYED);
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(CMD_SETTINGS, "開啟 JyutIME 設定…", MF_STRING);
            add_item(CMD_SYNC_NOW, "立即同步 Google Drive", MF_STRING);
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(
                CMD_TOGGLE_SIMPLIFIED,
                "簡體中文輸出 (Ctrl+Shift+F)",
                MF_STRING | if cfg.simplified_chinese { MF_CHECKED } else { MF_UNCHECKED },
            );
            add_item(
                CMD_TOGGLE_PUNCT,
                "中文全形標點 (Ctrl+.)",
                MF_STRING | if cfg.full_width_punct { MF_CHECKED } else { MF_UNCHECKED },
            );
            add_item(
                CMD_TOGGLE_ACRYLIC,
                "半透明玻璃質感",
                MF_STRING | if cfg.win_backdrop_acrylic { MF_CHECKED } else { MF_UNCHECKED },
            );
            add_item(
                CMD_TOGGLE_JP_HINT,
                "顯示粵拼讀音提示",
                MF_STRING | if cfg.show_jyutping_hint { MF_CHECKED } else { MF_UNCHECKED },
            );
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(CMD_DEPLOY, "重新部署輸入法", MF_STRING);
            add_item(CMD_OPEN_DIR, "開啟使用者資料夾", MF_STRING);
            add_item(CMD_CHECK_UPDATE, "檢查更新…", MF_STRING);
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            add_item(CMD_EXIT, "結束 JyutIME 系統匣", MF_STRING);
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
                CMD_TOGGLE_SIMPLIFIED => toggle_config_flag(CMD_TOGGLE_SIMPLIFIED),
                CMD_TOGGLE_PUNCT => toggle_config_flag(CMD_TOGGLE_PUNCT),
                CMD_TOGGLE_ACRYLIC => toggle_config_flag(CMD_TOGGLE_ACRYLIC),
                CMD_TOGGLE_JP_HINT => toggle_config_flag(CMD_TOGGLE_JP_HINT),
                CMD_CHECK_UPDATE => {
                    std::thread::spawn(run_update_check);
                }
                CMD_DEPLOY => redeploy_now(),
                CMD_OPEN_DIR => open_user_dir(),
                CMD_EXIT => {
                    request_shutdown();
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
            request_shutdown();
            remove_tray_icon(hwnd);
            PostQuitMessage(0);
            return LRESULT(0);
        }

        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    pub fn run() {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\JyutIME_Tray_Mutex"));
            if GetLastError() == ERROR_ALREADY_EXISTS {
                if let Ok(h) = mutex {
                    let _ = CloseHandle(h);
                }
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
                if let Ok(h) = mutex {
                    let _ = CloseHandle(h);
                }
                return;
            }
            TRAY_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
            add_tray_icon(hwnd, hinst);
            spawn_auto_sync_loop();

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if let Ok(h) = mutex {
                let _ = CloseHandle(h);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::TRAY_ICON_RES_ID;

        #[test]
        fn tray_icon_resource_id_is_one_not_u16_align() {
            let ptr = std::ptr::without_provenance::<u16>(TRAY_ICON_RES_ID);
            assert_eq!(ptr as usize, 1);
            assert_ne!(ptr as usize, std::ptr::dangling::<u16>() as usize);
        }
    }
}
