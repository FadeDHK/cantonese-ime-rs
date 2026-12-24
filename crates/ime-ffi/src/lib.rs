//! C-ABI bridge for Swift (`JyutIME.app` on macOS) and any external host.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use ime_core::{
    ActionResponse, CompiledBundle, Config, Engine, KeyCode, KeyEvent, Modifiers, UserDb,
};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub struct JyutEngine {
    inner: Mutex<Engine>,
}

fn cstr_to_string(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr).to_str().ok().map(|s| s.to_string()) }
}

fn response_to_cstr(resp: &ActionResponse) -> *mut c_char {
    let json = serde_json::to_string(resp)
        .unwrap_or_else(|_| r#"{"handled":false,"commit_text":null,"state":{"preedit":"","cursor_pos":0,"page_candidates":[],"highlighted_index":0,"page_no":0,"total_pages":0,"has_prev_page":false,"has_next_page":false,"ascii_mode":false,"is_prediction":false,"emoji_enabled":true,"prediction_enabled":true,"hk_variants_enabled":true,"candidate_layout":"horizontal","font_size":16}}"#.to_string());
    CString::new(json).unwrap().into_raw()
}

/// Create a new `JyutEngine` loading `data_path` (`jyutime.dat`) and persisting
/// user settings/frequencies in `user_dir` (may be NULL for in-memory only).
#[no_mangle]
pub extern "C" fn jyutime_create(
    data_path: *const c_char,
    user_dir: *const c_char,
) -> *mut JyutEngine {
    let Some(dp) = cstr_to_string(data_path) else {
        return std::ptr::null_mut();
    };
    let Ok(bundle) = CompiledBundle::load_from_file(&PathBuf::from(dp)) else {
        return std::ptr::null_mut();
    };
    let ud = cstr_to_string(user_dir).map(PathBuf::from);
    let (config, userdb) = if let Some(ref dir) = ud {
        let cfg = Config::load_or_default(&dir.join("config.json"));
        let udb = UserDb::load_or_create(dir.join("userdb.json"));
        (cfg, udb)
    } else {
        (Config::default(), UserDb::in_memory())
    };
    let mut engine = Engine::new(Arc::new(bundle), config, userdb);
    if let Some(dir) = ud {
        engine = engine.with_user_dir(dir);
    }
    Box::into_raw(Box::new(JyutEngine {
        inner: Mutex::new(engine),
    }))
}

#[no_mangle]
pub extern "C" fn jyutime_destroy(engine: *mut JyutEngine) {
    if !engine.is_null() {
        unsafe {
            drop(Box::from_raw(engine));
        }
    }
}

#[no_mangle]
pub extern "C" fn jyutime_set_client_app(engine: *mut JyutEngine, app_id: *const c_char) {
    if engine.is_null() {
        return;
    }
    let id = cstr_to_string(app_id).unwrap_or_default();
    if let Ok(mut guard) = unsafe { (*engine).inner.lock() } {
        guard.set_client_app(&id);
    }
}

/// Keycode constants shared with Swift (`macOS`):
/// 0 = char (use `ch_utf8`), 1 = Space, 2 = Return, 3 = BackSpace, 4 = Delete,
/// 5 = Escape, 6 = Tab, 7 = Up, 8 = Down, 9 = Left, 10 = Right,
/// 11 = PageUp, 12 = PageDown, 13 = Home, 14 = End.
/// Modifier bitmask: 1 = shift, 2 = ctrl, 4 = alt, 8 = super/command.
#[no_mangle]
pub extern "C" fn jyutime_process_key(
    engine: *mut JyutEngine,
    keycode: c_int,
    ch_utf8: *const c_char,
    modifiers: c_int,
) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let code = match keycode {
        0 => cstr_to_string(ch_utf8)
            .and_then(|s| s.chars().next())
            .map(KeyCode::Char)
            .unwrap_or(KeyCode::Unknown),
        1 => KeyCode::Space,
        2 => KeyCode::Return,
        3 => KeyCode::BackSpace,
        4 => KeyCode::Delete,
        5 => KeyCode::Escape,
        6 => KeyCode::Tab,
        7 => KeyCode::Up,
        8 => KeyCode::Down,
        9 => KeyCode::Left,
        10 => KeyCode::Right,
        11 => KeyCode::PageUp,
        12 => KeyCode::PageDown,
        13 => KeyCode::Home,
        14 => KeyCode::End,
        _ => KeyCode::Unknown,
    };
    let mods = Modifiers {
        shift: (modifiers & 1) != 0,
        ctrl: (modifiers & 2) != 0,
        alt: (modifiers & 4) != 0,
        super_key: (modifiers & 8) != 0,
    };
    let resp = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.process_key(KeyEvent {
            code,
            modifiers: mods,
        })
    };
    response_to_cstr(&resp)
}

/// Fast zero-JSON check: returns 1 when idle in ASCII mode (pass keystrokes straight through).
#[no_mangle]
pub extern "C" fn jyutime_is_ascii_fast(engine: *mut JyutEngine) -> c_int {
    if engine.is_null() {
        return 0;
    }
    let is_ascii = unsafe {
        (*engine)
            .inner
            .lock()
            .map(|g| g.is_idle_ascii())
            .unwrap_or(false)
    };
    if is_ascii { 1 } else { 0 }
}

/// Read-only snapshot of the current composition state (does not advance engine state).
#[no_mangle]
pub extern "C" fn jyutime_get_state(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = unsafe {
        let guard = (*engine).inner.lock().unwrap();
        ActionResponse {
            handled: false,
            commit_text: None,
            state: guard.state(),
        }
    };
    response_to_cstr(&resp)
}

/// Commit raw uncommitted preedit text (e.g. on macOS `commitComposition`) and flush UserDB.
#[no_mangle]
pub extern "C" fn jyutime_commit_raw(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.commit_raw()
    };
    response_to_cstr(&resp)
}

/// Flush pending UserDB writes to disk immediately.
#[no_mangle]
pub extern "C" fn jyutime_flush(engine: *mut JyutEngine) {
    if engine.is_null() {
        return;
    }
    if let Ok(mut guard) = unsafe { (*engine).inner.lock() } {
        guard.flush();
    }
}

/// Reload `config.json` from `user_dir` live without restarting the IME.
#[no_mangle]
pub extern "C" fn jyutime_reload_config(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.reload_config()
    };
    response_to_cstr(&resp)
}

/// Reload `custom_words.json` from `user_dir` live.
#[no_mangle]
pub extern "C" fn jyutime_reload_custom_words(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.reload_custom_words()
    };
    response_to_cstr(&resp)
}

fn json_to_cstr<T: serde::Serialize>(val: &T) -> *mut c_char {
    let s = serde_json::to_string(val).unwrap_or_else(|_| "{}".to_string());
    CString::new(s).unwrap().into_raw()
}

/// Sync user frequencies, personal bigrams, custom words, and preferences.
/// Captures a lightweight snapshot, drops the engine mutex during network/disk I/O,
/// then briefly re-locks to merge results so typing is never blocked.
#[no_mangle]
pub extern "C" fn jyutime_sync_all(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let (ud, cfg, udb, cw) = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.sync_snapshot()
    };
    let res = ime_core::gdrive::sync_snapshot_io(ud.as_deref(), &cfg, &udb, &cw);
    let summary = match res {
        Ok(outcome) => {
            if let Ok(mut guard) = unsafe { (*engine).inner.lock() } {
                guard.apply_sync_outcome(&outcome);
            }
            outcome.summary
        }
        Err(msg) => ime_core::SyncSummary {
            ok: false,
            backend: String::new(),
            message: msg,
            merged_userdb: 0,
            custom_words_count: 0,
            prefs_updated: false,
        },
    };
    json_to_cstr(&summary)
}

/// Return learned UserDB statistics `{phrases, bigrams, custom_words}` as JSON.
#[no_mangle]
pub extern "C" fn jyutime_userdb_stats(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let (phrases, bigrams, custom_words) = unsafe {
        let guard = (*engine).inner.lock().unwrap();
        guard.userdb_stats()
    };
    json_to_cstr(&serde_json::json!({
        "phrases": phrases,
        "bigrams": bigrams,
        "custom_words": custom_words
    }))
}

/// Clear all learned UserDB frequencies and personal bigrams immediately.
#[no_mangle]
pub extern "C" fn jyutime_clear_userdb(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.clear_userdb();
    }
    json_to_cstr(&serde_json::json!({
        "ok": true
    }))
}

/// Return current Google Drive connection status as JSON `{connected, email}`.
#[no_mangle]
pub extern "C" fn jyutime_gdrive_status(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let st = unsafe {
        let guard = (*engine).inner.lock().unwrap();
        guard.gdrive_status()
    };
    json_to_cstr(&st)
}

/// Blocking OAuth 2.0 loopback login (must be called from a background thread).
#[no_mangle]
pub extern "C" fn jyutime_gdrive_login(
    engine: *mut JyutEngine,
    client_id: *const c_char,
    client_secret: *const c_char,
) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let raw_cid = cstr_to_string(client_id);
    let raw_csec = cstr_to_string(client_secret);
    let cid = ime_core::gdrive::effective_client_id(raw_cid.as_deref()).unwrap_or_default();
    let csec = ime_core::gdrive::effective_client_secret(raw_csec.as_deref());
    let dir = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support/JyutIME"))
        .unwrap_or_else(|| PathBuf::from("."));
    let out = match ime_core::gdrive::login_with_loopback(&dir, &cid, csec.as_deref()) {
        Ok(tok) => {
            if let Ok(mut guard) = unsafe { (*engine).inner.lock() } {
                if let Some(manual_id) = raw_cid.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    guard.config.gdrive_client_id = Some(manual_id);
                }
                if let Some(manual_sec) = raw_csec.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    guard.config.gdrive_client_secret = Some(manual_sec);
                }
                let _ = guard.config.save_to(&dir.join("config.json"));
            }
            serde_json::json!({
                "ok": true,
                "email": tok.email,
                "message": "Google Drive 登入成功。"
            })
        }
        Err(msg) => serde_json::json!({
            "ok": false,
            "email": null,
            "message": msg
        }),
    };
    json_to_cstr(&out)
}

/// Clear stored Google Drive OAuth token.
#[no_mangle]
pub extern "C" fn jyutime_gdrive_logout(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.gdrive_logout();
    }
    json_to_cstr(&serde_json::json!({
        "ok": true,
        "message": "已登出 Google Drive。"
    }))
}

#[no_mangle]
pub extern "C" fn jyutime_shift_tap(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.handle_shift_tap()
    };
    response_to_cstr(&resp)
}

#[no_mangle]
pub extern "C" fn jyutime_reset(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.reset()
    };
    response_to_cstr(&resp)
}

#[no_mangle]
pub extern "C" fn jyutime_toggle_option(
    engine: *mut JyutEngine,
    opt_name: *const c_char,
) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let name = cstr_to_string(opt_name).unwrap_or_default();
    let resp = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.toggle_option(&name)
    };
    response_to_cstr(&resp)
}

/// Returns number of merged peer files (>= 0) on success, or -1 if `sync_dir` is unset / failed.
#[no_mangle]
pub extern "C" fn jyutime_sync_userdb(engine: *mut JyutEngine) -> c_int {
    if engine.is_null() {
        return -1;
    }
    let res = unsafe {
        let mut guard = (*engine).inner.lock().unwrap();
        guard.sync_userdb()
    };
    match res {
        Ok(n) => n as c_int,
        Err(_) => -1,
    }
}

#[no_mangle]
pub extern "C" fn jyutime_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            drop(CString::from_raw(ptr));
        }
    }
}
