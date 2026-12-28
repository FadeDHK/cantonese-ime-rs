//! C-ABI bridge for Swift (`JyutIME.app` on macOS) and any external host.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use ime_core::{
    ActionResponse, CompiledBundle, Config, Engine, KeyCode, KeyEvent, Modifiers, UserDb,
};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub struct JyutEngine {
    inner: Mutex<Engine>,
    user_dir: Option<PathBuf>,
}

fn lock_guard(engine: &JyutEngine) -> MutexGuard<'_, Engine> {
    engine.inner.lock().unwrap_or_else(|e| e.into_inner())
}

fn cstr_as_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr).to_str().ok() }
}

fn string_into_cstr(json: String) -> *mut c_char {
    match CString::new(json) {
        Ok(cs) => cs.into_raw(),
        Err(e) => {
            let cleaned: Vec<u8> = e.into_vec().into_iter().filter(|&b| b != 0).collect();
            unsafe { CString::from_vec_unchecked(cleaned) }.into_raw()
        }
    }
}

fn response_to_cstr(resp: &ActionResponse) -> *mut c_char {
    let json = serde_json::to_string(resp)
        .unwrap_or_else(|_| r#"{"handled":false,"commit_text":null,"state":{"preedit":"","cursor_pos":0,"page_candidates":[],"highlighted_index":0,"page_no":0,"total_pages":0,"has_prev_page":false,"has_next_page":false,"ascii_mode":false,"is_prediction":false,"emoji_enabled":true,"prediction_enabled":true,"hk_variants_enabled":true,"full_width_punct":true,"simplified_chinese":false,"show_jyutping_hint":false,"win_backdrop_acrylic":false,"candidate_layout":"horizontal","candidate_theme":"system","candidate_density":"comfortable","font_size":16}}"#.to_string());
    string_into_cstr(json)
}

/// Create a new `JyutEngine` loading `data_path` (`jyutime.dat`) and persisting
/// user settings/frequencies in `user_dir` (may be NULL for in-memory only).
#[no_mangle]
pub extern "C" fn jyutime_create(
    data_path: *const c_char,
    user_dir: *const c_char,
) -> *mut JyutEngine {
    let Some(dp) = cstr_as_str(data_path) else {
        return std::ptr::null_mut();
    };
    let Ok(bundle) = CompiledBundle::load_from_file(Path::new(dp)) else {
        return std::ptr::null_mut();
    };
    let ud = cstr_as_str(user_dir).map(PathBuf::from);
    let (config, userdb) = if let Some(ref dir) = ud {
        let cfg = Config::load_or_default(&dir.join("config.json"));
        let udb = UserDb::load_or_create(dir.join("userdb.json"));
        (cfg, udb)
    } else {
        (Config::default(), UserDb::in_memory())
    };
    let mut engine = Engine::new(Arc::new(bundle), config, userdb);
    if let Some(ref dir) = ud {
        engine = engine.with_user_dir(dir.clone());
    }
    Box::into_raw(Box::new(JyutEngine {
        inner: Mutex::new(engine),
        user_dir: ud,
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
    let id = cstr_as_str(app_id).unwrap_or("");
    let mut guard = unsafe { lock_guard(&*engine) };
    guard.set_client_app(id);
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
        0 => cstr_as_str(ch_utf8)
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
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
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
    let resp = {
        let guard = unsafe { lock_guard(&*engine) };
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
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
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
    let mut guard = unsafe { lock_guard(&*engine) };
    guard.flush();
}

/// Reload `config.json` from `user_dir` live without restarting the IME.
#[no_mangle]
pub extern "C" fn jyutime_reload_config(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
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
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
        guard.reload_custom_words()
    };
    response_to_cstr(&resp)
}

fn json_to_cstr<T: serde::Serialize>(val: &T) -> *mut c_char {
    let s = serde_json::to_string(val).unwrap_or_else(|_| "{}".to_string());
    string_into_cstr(s)
}

/// Sync user frequencies, personal bigrams, custom words, and preferences.
/// Captures a lightweight snapshot, drops the engine mutex during network/disk I/O,
/// then briefly re-locks to merge results so typing is never blocked.
#[no_mangle]
pub extern "C" fn jyutime_sync_all(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let (ud, cfg, udb, cw) = {
        let mut guard = unsafe { lock_guard(&*engine) };
        guard.sync_snapshot()
    };
    let res = ime_core::gdrive::sync_snapshot_io(ud.as_deref(), &cfg, udb, cw);
    let summary = match res {
        Ok(outcome) => {
            let mut guard = unsafe { lock_guard(&*engine) };
            guard.apply_sync_outcome(&outcome);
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
    let (phrases, bigrams, custom_words) = {
        let guard = unsafe { lock_guard(&*engine) };
        guard.userdb_stats()
    };
    json_to_cstr(&serde_json::json!({
        "phrases": phrases,
        "bigrams": bigrams,
        "custom_words": custom_words
    }))
}

#[derive(serde::Serialize)]
struct UserDbRowDto {
    raw_key: String,
    code: String,
    text: String,
    count: u32,
    last_used: i64,
    is_bigram: bool,
}

const USERDB_LIST_LIMIT: usize = 200;

/// List learned UserDB entries as a JSON array of `UserDbRow` (capped at 200).
/// `filter_bigram`: `-1` = all, `0` = phrases only, `1` = bigrams only.
#[no_mangle]
pub extern "C" fn jyutime_userdb_list(
    engine: *mut JyutEngine,
    query: *const c_char,
    filter_bigram: c_int,
) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let q = cstr_as_str(query).unwrap_or("");
    let filter = match filter_bigram {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    let rows: Vec<UserDbRowDto> = {
        let guard = unsafe { lock_guard(&*engine) };
        guard
            .userdb
            .list_entries_limited(q, filter, USERDB_LIST_LIMIT)
            .into_iter()
            .map(|r| UserDbRowDto {
                raw_key: r.raw_key,
                code: r.code,
                text: r.text,
                count: r.count,
                last_used: r.last_used,
                is_bigram: r.is_bigram,
            })
            .collect()
    };
    json_to_cstr(&rows)
}

/// Remove a single learned UserDB entry by raw key, flushing its tombstone to disk
/// and invalidating the engine's Viterbi cache. Returns JSON `{ok, removed}`.
#[no_mangle]
pub extern "C" fn jyutime_userdb_remove(
    engine: *mut JyutEngine,
    raw_key: *const c_char,
) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let key = cstr_as_str(raw_key).unwrap_or("");
    let removed = if key.is_empty() {
        false
    } else {
        let mut guard = unsafe { lock_guard(&*engine) };
        let ok = guard.userdb.remove_key(key);
        if ok {
            guard.merge_userdb_from_disk();
        }
        ok
    };
    json_to_cstr(&serde_json::json!({
        "ok": removed,
        "removed": removed
    }))
}

/// Check GitHub Releases for a newer version of JyutIME.
/// Returns JSON `UpdateInfo` or `{"error": "..."}`.
#[no_mangle]
pub extern "C" fn jyutime_check_updates() -> *mut c_char {
    let out = match ime_core::update_check::check_latest_release(env!("CARGO_PKG_VERSION")) {
        Ok(info) => serde_json::json!({
            "current_version": info.current_version,
            "latest_version": info.latest_version,
            "has_update": info.has_update,
            "release_url": info.release_url
        }),
        Err(msg) => serde_json::json!({
            "error": msg
        }),
    };
    json_to_cstr(&out)
}

/// Directly select and commit the candidate at `index` on the current page.
#[no_mangle]
pub extern "C" fn jyutime_select_candidate(
    engine: *mut JyutEngine,
    index: usize,
) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
        guard.select_page_candidate(index)
    };
    response_to_cstr(&resp)
}

/// Directly turn the candidate page (`next != 0` = next page, `0` = previous page).
#[no_mangle]
pub extern "C" fn jyutime_page_candidates(
    engine: *mut JyutEngine,
    next: c_int,
) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
        guard.page_move(next != 0)
    };
    response_to_cstr(&resp)
}

/// Toggle `ascii_mode` on a CapsLock tap when `caps_lock_switch` is enabled.
/// Matches Windows CapsLock tap semantics (commits raw preedit and flips mode
/// even if `shift_switch` is disabled).
#[no_mangle]
pub extern "C" fn jyutime_caps_tap(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
        if !guard.caps_lock_switch_enabled() {
            ActionResponse {
                handled: false,
                commit_text: None,
                state: guard.state(),
            }
        } else {
            let prev_ascii = guard.state().ascii_mode;
            let was_shift = guard.config.shift_switch;
            guard.config.shift_switch = true;
            let mut r = guard.handle_shift_tap();
            guard.config.shift_switch = was_shift;
            r.handled = r.state.ascii_mode != prev_ascii || r.commit_text.is_some();
            r
        }
    };
    response_to_cstr(&resp)
}

/// Clear all learned UserDB frequencies and personal bigrams immediately.
#[no_mangle]
pub extern "C" fn jyutime_clear_userdb(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    {
        let mut guard = unsafe { lock_guard(&*engine) };
        guard.clear_userdb();
    }
    json_to_cstr(&serde_json::json!({
        "ok": true
    }))
}

/// Return current Google Drive connection status as JSON `{connected, email}` without locking `Engine`.
#[no_mangle]
pub extern "C" fn jyutime_gdrive_status(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let st = match unsafe { &(*engine).user_dir } {
        Some(dir) => ime_core::gdrive::status(dir),
        None => ime_core::GDriveStatus::default(),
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
    let raw_cid = cstr_as_str(client_id);
    let raw_csec = cstr_as_str(client_secret);
    let cid = ime_core::gdrive::effective_client_id(raw_cid).unwrap_or_default();
    let csec = ime_core::gdrive::effective_client_secret(raw_csec);
    let dir = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support/JyutIME"))
        .unwrap_or_else(|| PathBuf::from("."));
    let out = match ime_core::gdrive::login_with_loopback(&dir, &cid, csec.as_deref()) {
        Ok(tok) => {
            let mut guard = unsafe { lock_guard(&*engine) };
            if let Some(manual_id) = raw_cid.map(str::trim).filter(|s| !s.is_empty()) {
                guard.config.gdrive_client_id = Some(manual_id.to_string());
            }
            if let Some(manual_sec) = raw_csec.map(str::trim).filter(|s| !s.is_empty()) {
                guard.config.gdrive_client_secret = Some(manual_sec.to_string());
            }
            let _ = guard.config.save_to(&dir.join("config.json"));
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
    {
        let mut guard = unsafe { lock_guard(&*engine) };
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
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
        guard.handle_shift_tap()
    };
    response_to_cstr(&resp)
}

#[no_mangle]
pub extern "C" fn jyutime_reset(engine: *mut JyutEngine) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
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
    let name = cstr_as_str(opt_name).unwrap_or("");
    let resp = {
        let mut guard = unsafe { lock_guard(&*engine) };
        guard.toggle_option(name)
    };
    response_to_cstr(&resp)
}

/// Returns number of merged peer files (>= 0) on success, or -1 if `sync_dir` is unset / failed.
#[no_mangle]
pub extern "C" fn jyutime_sync_userdb(engine: *mut JyutEngine) -> c_int {
    if engine.is_null() {
        return -1;
    }
    let res = {
        let mut guard = unsafe { lock_guard(&*engine) };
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_user_dir(prefix: &str) -> PathBuf {
        let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "jyutime_ffi_{prefix}_{}_{}",
            std::process::id(),
            n
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn create_test_engine(user_dir: &Path) -> *mut JyutEngine {
        let dat = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/jyutime.dat");
        let dat_c = CString::new(dat.to_string_lossy().into_owned()).unwrap();
        let dir_c = CString::new(user_dir.to_string_lossy().into_owned()).unwrap();
        let eng = jyutime_create(dat_c.as_ptr(), dir_c.as_ptr());
        assert!(!eng.is_null(), "jyutime_create failed with {:?}", dat);
        eng
    }

    fn take_json(ptr: *mut c_char) -> serde_json::Value {
        assert!(!ptr.is_null(), "unexpected null JSON string pointer");
        let s = unsafe { CStr::from_ptr(ptr).to_str().unwrap().to_owned() };
        jyutime_free_string(ptr);
        serde_json::from_str(&s).unwrap_or_else(|e| panic!("invalid json {s:?}: {e}"))
    }

    fn type_ascii(eng: *mut JyutEngine, text: &str) -> serde_json::Value {
        let mut last = serde_json::Value::Null;
        for ch in text.chars() {
            let cs = CString::new(ch.to_string()).unwrap();
            last = take_json(jyutime_process_key(eng, 0, cs.as_ptr(), 0));
        }
        last
    }

    #[test]
    fn get_state_includes_v050_fields() {
        let dir = temp_user_dir("state");
        let eng = create_test_engine(&dir);
        let val = take_json(jyutime_get_state(eng));
        let st = &val["state"];
        assert!(st.get("candidate_theme").is_some());
        assert!(st.get("candidate_density").is_some());
        assert!(st.get("full_width_punct").is_some());
        assert!(st.get("simplified_chinese").is_some());
        assert!(st.get("show_jyutping_hint").is_some());
        assert_eq!(st["candidate_theme"], "system");
        assert_eq!(st["candidate_density"], "comfortable");
        assert_eq!(st["full_width_punct"], true);
        assert_eq!(st["simplified_chinese"], false);
        assert_eq!(st["show_jyutping_hint"], false);
        jyutime_destroy(eng);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn userdb_list_and_remove_filter_and_persist() {
        let dir = temp_user_dir("userdb");
        let eng = create_test_engine(&dir);
        {
            let mut guard = unsafe { lock_guard(&*eng) };
            guard.userdb.record("nei hou", "你好", 1_000);
            guard.userdb.record("m goi", "唔該", 2_000);
            guard.userdb.record_bigram("去", "食", 3_000);
            guard.flush();
        }

        let all = take_json(jyutime_userdb_list(eng, std::ptr::null(), -1));
        assert_eq!(all.as_array().unwrap().len(), 3);

        let phrases = take_json(jyutime_userdb_list(eng, std::ptr::null(), 0));
        assert_eq!(phrases.as_array().unwrap().len(), 2);
        assert!(phrases
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["is_bigram"] == false));

        let bigrams = take_json(jyutime_userdb_list(eng, std::ptr::null(), 1));
        assert_eq!(bigrams.as_array().unwrap().len(), 1);
        assert_eq!(bigrams[0]["is_bigram"], true);
        assert_eq!(bigrams[0]["text"], "食");

        let q = CString::new("唔該").unwrap();
        let filtered = take_json(jyutime_userdb_list(eng, q.as_ptr(), -1));
        assert_eq!(filtered.as_array().unwrap().len(), 1);
        let raw_key = filtered[0]["raw_key"].as_str().unwrap().to_string();

        let key_c = CString::new(raw_key.as_str()).unwrap();
        let rm1 = take_json(jyutime_userdb_remove(eng, key_c.as_ptr()));
        assert_eq!(rm1["ok"], true);
        assert_eq!(rm1["removed"], true);

        let rm2 = take_json(jyutime_userdb_remove(eng, key_c.as_ptr()));
        assert_eq!(rm2["ok"], false);
        assert_eq!(rm2["removed"], false);

        let after = take_json(jyutime_userdb_list(eng, std::ptr::null(), 0));
        assert_eq!(after.as_array().unwrap().len(), 1);

        let disk = fs::read_to_string(dir.join("userdb.json")).unwrap();
        let disk_json: serde_json::Value = serde_json::from_str(&disk).unwrap();
        assert!(disk_json["deleted_keys"].get(&raw_key).is_some());

        // Null pointer guards
        assert!(jyutime_userdb_list(std::ptr::null_mut(), std::ptr::null(), -1).is_null());
        assert!(jyutime_userdb_remove(std::ptr::null_mut(), key_c.as_ptr()).is_null());

        jyutime_destroy(eng);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn select_candidate_and_page_candidates_work() {
        let dir = temp_user_dir("select_page");
        let eng = create_test_engine(&dir);

        let typed = type_ascii(eng, "si");
        let st = &typed["state"];
        assert!(
            st["total_pages"].as_u64().unwrap() >= 2,
            "expected multiple pages for 'si', got {st}"
        );
        assert_eq!(st["page_no"], 0);

        let next = take_json(jyutime_page_candidates(eng, 1));
        assert_eq!(next["handled"], true);
        assert_eq!(next["state"]["page_no"], 1);
        let expected_text = next["state"]["page_candidates"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();

        let prev = take_json(jyutime_page_candidates(eng, 0));
        assert_eq!(prev["handled"], true);
        assert_eq!(prev["state"]["page_no"], 0);

        // Move back to page 1 and directly select candidate 0 on that page
        let _ = take_json(jyutime_page_candidates(eng, 1));
        let sel = take_json(jyutime_select_candidate(eng, 0));
        assert_eq!(sel["handled"], true);
        assert_eq!(sel["commit_text"].as_str(), Some(expected_text.as_str()));

        // Null pointer guards
        assert!(jyutime_select_candidate(std::ptr::null_mut(), 0).is_null());
        assert!(jyutime_page_candidates(std::ptr::null_mut(), 1).is_null());

        jyutime_destroy(eng);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn caps_tap_respects_config_flag() {
        let dir = temp_user_dir("caps");
        let eng = create_test_engine(&dir);
        let opt = CString::new("caps_lock_switch").unwrap();

        // Disabled by default -> no-op
        let r0 = take_json(jyutime_caps_tap(eng));
        assert_eq!(r0["handled"], false);
        assert_eq!(r0["state"]["ascii_mode"], false);

        // Enable caps_lock_switch and disable shift_switch -> CapsLock still toggles
        let _ = take_json(jyutime_toggle_option(eng, opt.as_ptr()));
        {
            let mut guard = unsafe { lock_guard(&*eng) };
            guard.config.shift_switch = false;
        }
        let r1 = take_json(jyutime_caps_tap(eng));
        assert_eq!(r1["handled"], true);
        assert_eq!(r1["state"]["ascii_mode"], true);

        let r2 = take_json(jyutime_caps_tap(eng));
        assert_eq!(r2["handled"], true);
        assert_eq!(r2["state"]["ascii_mode"], false);

        assert!(jyutime_caps_tap(std::ptr::null_mut()).is_null());

        jyutime_destroy(eng);
        let _ = fs::remove_dir_all(&dir);
    }
}
