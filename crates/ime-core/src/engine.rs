//! Stateful cross-platform Cantonese + English IME engine (`Engine`).

use crate::config::Config;
use crate::custom_words::CustomWords;
use crate::dict::{has_cjk, is_emoji_or_symbol_only, CompiledBundle};
use crate::english::lookup_english;
use crate::gdrive::{self, GDriveStatus, SyncSummary};
use crate::predict::predict_next_with_userdb;
use crate::segmenter::{lookup_cantonese, CantMatchKind};
use crate::shortcuts::{is_calc_input, lookup_shortcuts, ShortcutPriority};
use crate::userdb::UserDb;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl Modifiers {
    pub fn has_shortcut_mod(&self) -> bool {
        self.ctrl || self.alt || self.super_key
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyCode {
    Char(char),
    Space,
    Return,
    BackSpace,
    Delete,
    Escape,
    Tab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub modifiers: Modifiers,
}

impl KeyEvent {
    pub fn char(c: char) -> Self {
        Self {
            code: KeyCode::Char(c),
            modifiers: Modifiers::default(),
        }
    }
    pub fn key(code: KeyCode) -> Self {
        Self {
            code,
            modifiers: Modifiers::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateItem {
    pub label: String,
    pub text: String,
    pub comment: String,
    pub is_emoji: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompositionState {
    pub preedit: String,
    pub cursor_pos: usize,
    pub page_candidates: Vec<CandidateItem>,
    pub highlighted_index: usize,
    pub page_no: usize,
    pub total_pages: usize,
    pub has_prev_page: bool,
    pub has_next_page: bool,
    pub ascii_mode: bool,
    pub is_prediction: bool,
    pub emoji_enabled: bool,
    pub prediction_enabled: bool,
    pub hk_variants_enabled: bool,
    pub candidate_layout: String,
    pub font_size: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResponse {
    pub handled: bool,
    pub commit_text: Option<String>,
    pub state: CompositionState,
}

#[derive(Debug, Clone)]
pub struct EngineAction {
    pub handled: bool,
    pub commit_text: Option<String>,
}

#[derive(Debug, Clone)]
struct InternalCand {
    text: String,
    comment: String,
    /// UserDB key code (empty for non-learnable items like emoji/calc/date/predict).
    learn_code: String,
    /// Display preedit for the inline composing area.
    preedit: String,
    /// Input bytes consumed when committed (used for partial-prefix commits).
    consumed_len: usize,
    is_english: bool,
    is_emoji: bool,
    is_prediction: bool,
}

#[derive(Debug, Clone, Default)]
struct AppSession {
    ascii_mode: bool,
    space_armed_at: Option<i64>,
    punct_armed_at: Option<i64>,
    last_commit: String,
    last_commit_is_pred: bool,
    last_commit_is_punct: bool,
    pred_iters: usize,
    quote_double_open: bool,
    quote_single_open: bool,
}

pub struct Engine {
    bundle: Arc<CompiledBundle>,
    pub config: Config,
    pub userdb: UserDb,
    pub custom_words: CustomWords,
    user_dir: Option<PathBuf>,
    current_app: String,
    apps: HashMap<String, AppSession>,
    input: String,
    cursor: usize,
    candidates: Vec<InternalCand>,
    highlighted: usize,
    is_prediction_menu: bool,
    /// Override clock for deterministic TTL testing (`None` uses real system time).
    clock_override: Option<i64>,
}

impl Engine {
    pub fn new(bundle: Arc<CompiledBundle>, config: Config, userdb: UserDb) -> Self {
        let mut eng = Self {
            bundle,
            config,
            userdb,
            custom_words: CustomWords::in_memory(),
            user_dir: None,
            current_app: "default".to_string(),
            apps: HashMap::new(),
            input: String::new(),
            cursor: 0,
            candidates: Vec::new(),
            highlighted: 0,
            is_prediction_menu: false,
            clock_override: None,
        };
        eng.apps.insert("default".to_string(), AppSession::default());
        eng
    }

    pub fn with_user_dir(mut self, dir: PathBuf) -> Self {
        self.custom_words = CustomWords::load_or_create(dir.join("custom_words.json"));
        self.user_dir = Some(dir);
        self
    }

    pub fn set_clock_for_test(&mut self, epoch_secs: Option<i64>) {
        self.clock_override = epoch_secs;
    }

    fn now(&self) -> i64 {
        self.clock_override.unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0)
        })
    }

    fn session(&self) -> &AppSession {
        self.apps
            .get(&self.current_app)
            .unwrap_or_else(|| self.apps.get("default").unwrap())
    }

    fn session_mut(&mut self) -> &mut AppSession {
        let key = self.current_app.clone();
        self.apps.entry(key).or_default()
    }

    fn is_armed(ts: Option<i64>, now: i64, ttl: i64) -> bool {
        ts.is_some_and(|t| (now - t) <= ttl)
    }

    fn clear_armed(&mut self) {
        let s = self.session_mut();
        s.space_armed_at = None;
        s.punct_armed_at = None;
    }

    /// Switch active client app (macOS Bundle ID or Windows exe name), applying `app_options`.
    pub fn set_client_app(&mut self, app_id: &str) {
        let id = if app_id.is_empty() {
            "default"
        } else {
            app_id
        };
        if self.current_app == id {
            return;
        }
        let _ = self.userdb.flush();
        self.clear_composition();
        self.current_app = id.to_string();
        if !self.apps.contains_key(id) {
            let default_ascii = self.config.default_ascii_for_app(id);
            self.apps.insert(
                id.to_string(),
                AppSession {
                    ascii_mode: default_ascii,
                    ..AppSession::default()
                },
            );
        }
    }

    pub fn is_idle_ascii(&self) -> bool {
        self.session().ascii_mode && self.input.is_empty() && !self.is_prediction_menu
    }

    pub fn is_composing(&self) -> bool {
        !self.input.is_empty()
    }

    pub fn flush(&mut self) {
        let _ = self.userdb.flush();
    }

    pub fn take_userdb_flushed(&mut self) -> bool {
        self.userdb.take_just_flushed()
    }

    pub fn shift_switch_enabled(&self) -> bool {
        self.config.shift_switch
    }

    /// Directly commit the candidate at `page_index` on the current page without synthetic key events.
    pub fn select_page_candidate(&mut self, page_index: usize) -> ActionResponse {
        let page_size = self.config.page_size.max(1);
        let page_start = (self.highlighted / page_size) * page_size;
        let idx = page_start + page_index;
        let action = if idx < self.candidates.len() {
            self.commit_candidate(idx)
        } else {
            EngineAction {
                handled: false,
                commit_text: None,
            }
        };
        self.make_response(action)
    }

    /// Directly turn the candidate page without synthetic PageUp/PageDown key events.
    pub fn page_move(&mut self, next: bool) -> ActionResponse {
        if next {
            self.next_page();
        } else {
            self.prev_page();
        }
        self.make_response(EngineAction {
            handled: true,
            commit_text: None,
        })
    }

    /// Reload `config.json` from `user_dir` and refresh current candidate state live.
    pub fn reload_config(&mut self) -> ActionResponse {
        if let Some(dir) = &self.user_dir {
            self.config = Config::load_or_default(&dir.join("config.json"));
        }
        if !self.config.prediction_enabled && self.is_prediction_menu {
            self.clear_composition();
        }
        if !self.input.is_empty() {
            self.refresh_candidates();
        }
        self.make_response(EngineAction {
            handled: false,
            commit_text: None,
        })
    }

    /// Reload `custom_words.json` from `user_dir` live.
    pub fn reload_custom_words(&mut self) -> ActionResponse {
        if let Some(dir) = &self.user_dir {
            self.custom_words = CustomWords::load_or_create(dir.join("custom_words.json"));
        }
        if !self.input.is_empty() {
            self.refresh_candidates();
        }
        self.make_response(EngineAction {
            handled: false,
            commit_text: None,
        })
    }

    /// Merge updates written to `userdb.json` by another process (e.g. background cloud sync)
    /// without losing uncommitted local counts or triggering a redundant flush loop.
    pub fn merge_userdb_from_disk(&mut self) {
        if let Some(dir) = &self.user_dir {
            let path = dir.join("userdb.json");
            if path.is_file() {
                let disk = UserDb::load_or_create(path);
                self.userdb.merge_from_disk_snapshot(&disk);
            }
        }
    }

    /// Hot-swap the compiled dictionary bundle (`jyutime.dat`) live while keeping `userdb`.
    pub fn reload_dictionary(&mut self, bundle: Arc<CompiledBundle>) {
        self.bundle = bundle;
        if !self.input.is_empty() {
            self.refresh_candidates();
        }
    }

    /// Commit raw uncommitted input (e.g. on macOS `commitComposition` blur/click-away).
    pub fn commit_raw(&mut self) -> ActionResponse {
        let commit_text = if !self.input.is_empty() {
            let raw = self.input.clone();
            self.clear_composition();
            self.clear_armed();
            self.session_mut().pred_iters = 0;
            self.record_non_learn_commit(&raw, false, false);
            Some(raw)
        } else {
            self.clear_composition();
            self.clear_armed();
            self.session_mut().pred_iters = 0;
            None
        };
        let _ = self.userdb.flush();
        self.make_response(EngineAction {
            handled: commit_text.is_some(),
            commit_text,
        })
    }

    pub fn clear_composition(&mut self) {
        self.input.clear();
        self.cursor = 0;
        self.candidates.clear();
        self.highlighted = 0;
        self.is_prediction_menu = false;
    }

    pub fn reset(&mut self) -> ActionResponse {
        self.clear_composition();
        self.clear_armed();
        self.session_mut().pred_iters = 0;
        self.make_response(EngineAction {
            handled: false,
            commit_text: None,
        })
    }

    pub fn handle_shift_tap(&mut self) -> ActionResponse {
        if !self.config.shift_switch {
            return self.make_response(EngineAction {
                handled: false,
                commit_text: None,
            });
        }
        let commit_text = if !self.input.is_empty() {
            let raw = self.input.clone();
            self.clear_composition();
            self.clear_armed();
            Some(raw)
        } else {
            self.clear_composition();
            self.clear_armed();
            None
        };
        let next_ascii = !self.session().ascii_mode;
        self.session_mut().ascii_mode = next_ascii;
        self.make_response(EngineAction {
            handled: false,
            commit_text,
        })
    }

    pub fn toggle_option(&mut self, name: &str) -> ActionResponse {
        match name {
            "emoji" | "emoji_enabled" => {
                self.config.emoji_enabled = !self.config.emoji_enabled;
                if !self.input.is_empty() {
                    self.refresh_candidates();
                }
            }
            "prediction" | "prediction_enabled" => {
                self.config.prediction_enabled = !self.config.prediction_enabled;
                if !self.config.prediction_enabled && self.is_prediction_menu {
                    self.clear_composition();
                }
            }
            "hk_variants" | "hk_variants_enabled" => {
                self.config.hk_variants_enabled = !self.config.hk_variants_enabled;
                if !self.input.is_empty() {
                    self.refresh_candidates();
                }
            }
            "ascii_mode" => {
                let next = !self.session().ascii_mode;
                self.clear_composition();
                self.session_mut().ascii_mode = next;
            }
            _ => {}
        }
        self.config.updated_at = self.now();
        if let Some(dir) = &self.user_dir {
            let _ = self.config.save_to(&dir.join("config.json"));
        }
        self.make_response(EngineAction {
            handled: true,
            commit_text: None,
        })
    }

    pub fn sync_userdb(&mut self) -> Result<usize, String> {
        let Some(sync_dir) = self.config.sync_dir.clone() else {
            return Err("尚未設定同步資料夾。".to_string());
        };
        self.userdb.sync_with_dir(&sync_dir, &self.config.device_id)
    }

    /// Full sync (userdb + custom words + synced prefs) via Google Drive `appDataFolder` or `sync_dir`.
    pub fn sync_all(&mut self) -> Result<SyncSummary, String> {
        let (ud, cfg, udb, cw) = self.sync_snapshot();
        let outcome = gdrive::sync_snapshot_io(ud.as_deref(), &cfg, &udb, &cw)?;
        self.apply_sync_outcome(&outcome);
        Ok(outcome.summary)
    }

    /// Capture lightweight clones under the engine lock so network sync runs lock-free.
    pub fn sync_snapshot(&mut self) -> (Option<PathBuf>, Config, UserDb, CustomWords) {
        let _ = self.userdb.flush();
        (
            self.user_dir.clone(),
            self.config.clone(),
            self.userdb.clone(),
            self.custom_words.clone(),
        )
    }

    /// Merge completed background sync output back into the live engine state.
    pub fn apply_sync_outcome(&mut self, outcome: &gdrive::SyncIoOutcome) {
        self.userdb.merge_from(&outcome.merged_userdb);
        let _ = self.userdb.flush();
        if self.custom_words.merge_from(&outcome.merged_custom_words) {
            let _ = self.custom_words.save_to_self();
        }
        if let Some(ref prefs) = outcome.synced_prefs {
            if self.config.apply_synced_prefs(prefs) {
                if let Some(dir) = &self.user_dir {
                    let _ = self.config.save_to(&dir.join("config.json"));
                }
            }
        }
        if !self.input.is_empty() {
            self.refresh_candidates();
        }
    }

    /// Return `(learned_phrases, learned_bigrams, active_custom_words)`.
    pub fn userdb_stats(&self) -> (usize, usize, usize) {
        let (p, b) = self.userdb.stats();
        (p, b, self.custom_words.active_count())
    }

    /// Clear all learned phrase frequencies and personal bigrams immediately.
    pub fn clear_userdb(&mut self) {
        self.userdb.clear_all();
        if !self.input.is_empty() {
            self.refresh_candidates();
        }
    }

    pub fn gdrive_status(&self) -> GDriveStatus {
        match &self.user_dir {
            Some(dir) => gdrive::status(dir),
            None => GDriveStatus::default(),
        }
    }

    pub fn gdrive_logout(&mut self) {
        if let Some(dir) = &self.user_dir {
            gdrive::logout(dir);
        }
    }

    pub fn state(&self) -> CompositionState {
        let page_size = self.config.page_size.max(1);
        let total_pages = if self.candidates.is_empty() {
            0
        } else {
            (self.candidates.len() + page_size - 1) / page_size
        };
        let page_no = self.highlighted / page_size;
        let start = page_no * page_size;
        let end = (start + page_size).min(self.candidates.len());
        let page_candidates = self.candidates[start..end]
            .iter()
            .enumerate()
            .map(|(idx, c)| CandidateItem {
                label: (idx + 1).to_string(),
                text: c.text.clone(),
                comment: c.comment.clone(),
                is_emoji: c.is_emoji,
            })
            .collect();

        let preedit = if self.input.is_empty() {
            String::new()
        } else if let Some(first) = self.candidates.first() {
            let raw_core = self.input.chars().filter(|&c| c != ' ' && c != '\'').count();
            let pre_core = first.preedit.chars().filter(|&c| c != ' ' && c != '\'').count();
            if !first.preedit.is_empty() && !self.is_prediction_menu && pre_core == raw_core {
                first.preedit.clone()
            } else {
                self.input.clone()
            }
        } else {
            self.input.clone()
        };
        let cursor_pos = if self.input.is_empty() || self.is_prediction_menu {
            0
        } else {
            map_raw_cursor_to_preedit(&self.input, self.cursor, &preedit)
        };

        let s = self.session();
        CompositionState {
            preedit,
            cursor_pos,
            page_candidates,
            highlighted_index: self.highlighted.saturating_sub(start),
            page_no,
            total_pages,
            has_prev_page: page_no > 0,
            has_next_page: end < self.candidates.len(),
            ascii_mode: s.ascii_mode,
            is_prediction: self.is_prediction_menu,
            emoji_enabled: self.config.emoji_enabled,
            prediction_enabled: self.config.prediction_enabled,
            hk_variants_enabled: self.config.hk_variants_enabled,
            candidate_layout: self.config.candidate_layout.clone(),
            font_size: self.config.font_size.clamp(13, 24),
        }
    }

    pub fn make_response(&self, action: EngineAction) -> ActionResponse {
        ActionResponse {
            handled: action.handled,
            commit_text: action.commit_text,
            state: self.state(),
        }
    }

    /// Pure read-only predicate mirroring `process_key_inner`'s `handled` result.
    /// Used by Windows TSF `OnTestKeyDown` so non-consumed keys pass through in 1 press.
    pub fn would_consume_key(&self, ev: &KeyEvent) -> bool {
        // Ctrl+BackSpace / Ctrl+Delete forgets highlighted learned word while composing
        if ev.modifiers.ctrl
            && !ev.modifiers.alt
            && !ev.modifiers.super_key
            && !self.input.is_empty()
            && matches!(ev.code, KeyCode::BackSpace | KeyCode::Delete)
        {
            return true;
        }
        if ev.modifiers.has_shortcut_mod() {
            return false;
        }
        if self.session().ascii_mode {
            return false;
        }

        let now = self.now();
        let ttl = self.config.auto_space_ttl_secs;
        let idle_consumes_char = |c: char| -> bool {
            if is_smart_punct_key(c) && Self::is_armed(self.session().punct_armed_at, now, ttl) {
                let last = self.session().last_commit.trim_end();
                if last
                    .as_bytes()
                    .last()
                    .is_some_and(|b| b.is_ascii_alphanumeric())
                {
                    return true;
                }
            }
            is_composition_start(c) || is_chinese_punct_key(c)
        };

        if self.is_prediction_menu && self.input.is_empty() {
            return match ev.code {
                KeyCode::Escape
                | KeyCode::Up
                | KeyCode::PageUp
                | KeyCode::Down
                | KeyCode::PageDown => true,
                KeyCode::BackSpace
                | KeyCode::Delete
                | KeyCode::Return
                | KeyCode::Tab
                | KeyCode::Home
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::End => false,
                KeyCode::Space => {
                    let last = self.session().last_commit.trim();
                    let last_is_english = !last.is_empty()
                        && !has_cjk(last)
                        && last.chars().any(|c| c.is_ascii_alphabetic());
                    !last_is_english
                }
                KeyCode::Char(c) if ('1'..='8').contains(&c) => {
                    let page_size = self.config.page_size.max(1);
                    let page_start = (self.highlighted / page_size) * page_size;
                    let idx = page_start + ((c as u8 - b'1') as usize);
                    if idx < self.candidates.len() {
                        true
                    } else {
                        idle_consumes_char(c)
                    }
                }
                KeyCode::Char(c) => idle_consumes_char(c),
                _ => false,
            };
        }

        if self.input.is_empty() {
            return match ev.code {
                KeyCode::Char(c) => idle_consumes_char(c),
                _ => false,
            };
        }

        !matches!(ev.code, KeyCode::Unknown)
    }

    pub fn process_key(&mut self, ev: KeyEvent) -> ActionResponse {
        let action = self.process_key_inner(ev);
        self.make_response(action)
    }

    fn process_key_inner(&mut self, ev: KeyEvent) -> EngineAction {
        let now = self.now();
        let ttl = self.config.auto_space_ttl_secs;

        // Ctrl+BackSpace / Ctrl+Delete forgets the highlighted candidate from UserDB while composing
        if ev.modifiers.ctrl
            && !ev.modifiers.alt
            && !ev.modifiers.super_key
            && !self.input.is_empty()
            && matches!(ev.code, KeyCode::BackSpace | KeyCode::Delete)
        {
            self.forget_highlighted();
            return EngineAction {
                handled: true,
                commit_text: None,
            };
        }

        // Shortcut modifiers (Ctrl/Alt/Super) reset armed flags & pass through
        if ev.modifiers.has_shortcut_mod() {
            self.clear_armed();
            if self.is_prediction_menu {
                self.clear_composition();
            }
            return EngineAction {
                handled: false,
                commit_text: None,
            };
        }

        // ASCII direct mode: pass everything straight through
        if self.session().ascii_mode {
            return EngineAction {
                handled: false,
                commit_text: None,
            };
        }

        // --- Prediction-only menu handling (mirrors our fixed hk_predict_processor) ---
        if self.is_prediction_menu && self.input.is_empty() {
            match ev.code {
                KeyCode::Escape => {
                    self.clear_composition();
                    self.clear_armed();
                    self.session_mut().pred_iters = 0;
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                KeyCode::BackSpace
                | KeyCode::Delete
                | KeyCode::Return
                | KeyCode::Tab
                | KeyCode::Home
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::End => {
                    self.clear_composition();
                    self.clear_armed();
                    self.session_mut().pred_iters = 0;
                    return EngineAction {
                        handled: false, // pass straight through in ONE press!
                        commit_text: None,
                    };
                }
                KeyCode::Space => {
                    let last = self.session().last_commit.trim().to_string();
                    let last_is_english =
                        !last.is_empty() && !has_cjk(&last) && last.chars().any(|c| c.is_ascii_alphabetic());
                    if last_is_english {
                        self.clear_composition();
                        self.clear_armed();
                        self.session_mut().pred_iters = 0;
                        return EngineAction {
                            handled: false, // normal space, never hijack "meeting notes" -> "meeting room"!
                            commit_text: None,
                        };
                    }
                    return self.commit_candidate(self.highlighted);
                }
                KeyCode::Up | KeyCode::PageUp => {
                    self.prev_page();
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                KeyCode::Down | KeyCode::PageDown => {
                    self.next_page();
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                KeyCode::Char(c) if ('1'..='8').contains(&c) => {
                    let page_size = self.config.page_size.max(1);
                    let page_start = (self.highlighted / page_size) * page_size;
                    let idx = page_start + ((c as u8 - b'1') as usize);
                    if idx < self.candidates.len() {
                        return self.commit_candidate(idx);
                    }
                }
                KeyCode::Char(c) if is_smart_punct_key(c) => {
                    if Self::is_armed(self.session().punct_armed_at, now, ttl) {
                        let last = self.session().last_commit.trim_end().to_string();
                        if last.as_bytes().last().is_some_and(|b| b.is_ascii_alphanumeric()) {
                            self.clear_composition();
                            self.clear_armed();
                            let out = c.to_string();
                            self.record_non_learn_commit(&out, true, false);
                            return EngineAction {
                                handled: true,
                                commit_text: Some(out),
                            };
                        }
                    }
                    self.clear_composition();
                    // Fall through to idle punctuation handling below
                }
                KeyCode::Char(c) if is_composition_start(c) => {
                    self.clear_composition();
                    // Fall through to start new composition with `c`
                }
                _ => {
                    self.clear_composition();
                    // Fall through to idle handling
                }
            }
        }

        // --- Idle (not composing) ---
        if self.input.is_empty() {
            match ev.code {
                KeyCode::Space
                | KeyCode::Return
                | KeyCode::BackSpace
                | KeyCode::Delete
                | KeyCode::Escape
                | KeyCode::Tab
                | KeyCode::Up
                | KeyCode::Down
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::PageUp
                | KeyCode::PageDown
                | KeyCode::Home
                | KeyCode::End => {
                    self.clear_armed();
                    return EngineAction {
                        handled: false,
                        commit_text: None,
                    };
                }
                KeyCode::Char(c) => {
                    // Smart half-width punctuation right after a fresh English commit
                    if is_smart_punct_key(c) && Self::is_armed(self.session().punct_armed_at, now, ttl)
                    {
                        let last = self.session().last_commit.trim_end().to_string();
                        if last.as_bytes().last().is_some_and(|b| b.is_ascii_alphanumeric()) {
                            self.clear_armed();
                            let out = c.to_string();
                            self.record_non_learn_commit(&out, true, false);
                            return EngineAction {
                                handled: true,
                                commit_text: Some(out),
                            };
                        }
                    }
                    if is_composition_start(c) {
                        self.input.push(c);
                        self.cursor = self.input.len();
                        self.refresh_candidates();
                        return EngineAction {
                            handled: true,
                            commit_text: None,
                        };
                    }
                    // Direct Chinese full-width punctuation
                    if let Some(punct) = self.map_chinese_punct(c) {
                        self.clear_armed();
                        self.record_non_learn_commit(&punct, true, false);
                        return EngineAction {
                            handled: true,
                            commit_text: Some(punct),
                        };
                    }
                    self.clear_armed();
                    return EngineAction {
                        handled: false,
                        commit_text: None,
                    };
                }
                _ => {
                    return EngineAction {
                        handled: false,
                        commit_text: None,
                    };
                }
            }
        }

        // --- Composing state ---
        match ev.code {
            KeyCode::Escape => {
                self.clear_composition();
                self.clear_armed();
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::BackSpace => {
                if self.cursor > 0 {
                    let prev = self.cursor - 1;
                    self.input.remove(prev);
                    self.cursor = prev;
                    if self.input.is_empty() {
                        self.clear_composition();
                    } else {
                        self.refresh_candidates();
                    }
                }
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::Delete => {
                if self.cursor < self.input.len() {
                    self.input.remove(self.cursor);
                    if self.input.is_empty() {
                        self.clear_composition();
                    } else {
                        self.refresh_candidates();
                    }
                }
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::Return => {
                let raw = self.input.clone();
                self.clear_composition();
                self.clear_armed();
                self.record_non_learn_commit(&raw, false, false);
                EngineAction {
                    handled: true,
                    commit_text: Some(raw),
                }
            }
            KeyCode::Space => {
                if self.candidates.is_empty() {
                    let raw = self.input.clone();
                    self.clear_composition();
                    self.clear_armed();
                    self.record_non_learn_commit(&raw, false, false);
                    EngineAction {
                        handled: true,
                        commit_text: Some(raw),
                    }
                } else {
                    self.commit_candidate(self.highlighted)
                }
            }
            KeyCode::Up | KeyCode::PageUp => {
                self.prev_page();
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::Down | KeyCode::PageDown => {
                self.next_page();
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::Left => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                }
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::Right => {
                if self.cursor < self.input.len() {
                    self.cursor += 1;
                }
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::Home => {
                self.cursor = 0;
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::End => {
                self.cursor = self.input.len();
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::Tab => {
                if !self.candidates.is_empty() {
                    if ev.modifiers.shift {
                        if self.highlighted == 0 {
                            self.highlighted = self.candidates.len() - 1;
                        } else {
                            self.highlighted -= 1;
                        }
                    } else if self.highlighted + 1 < self.candidates.len() {
                        self.highlighted += 1;
                    } else {
                        self.highlighted = 0;
                    }
                }
                EngineAction {
                    handled: true,
                    commit_text: None,
                }
            }
            KeyCode::Char(c) => {
                // Calculator input accepts digits, operators, parens, dot, percent, space
                if self.input.starts_with('=') && is_calc_body_char(c) {
                    self.input.insert(self.cursor, c);
                    self.cursor += 1;
                    self.refresh_candidates();
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                // Symbol input (`/arrow`, `/date`, `/time`)
                if self.input.starts_with('/') && c.is_ascii_alphanumeric() {
                    self.input.insert(self.cursor, c);
                    self.cursor += 1;
                    self.refresh_candidates();
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                // Number selection keys 1..=8 (disabled when already typing URL/version like `v0.1.0` or `google.com`)
                let page_size = self.config.page_size.max(1);
                let in_paging = self.highlighted >= page_size;
                let in_url_or_ident = self.input.contains('.') || self.input.contains('@');
                if !in_url_or_ident && ('1'..='8').contains(&c) && !self.candidates.is_empty() {
                    let page_start = (self.highlighted / page_size) * page_size;
                    let idx = page_start + ((c as u8 - b'1') as usize);
                    if idx < self.candidates.len() {
                        return self.commit_candidate(idx);
                    }
                }
                // Smart URL / filename / version / email continuity in Chinese mode
                let is_url_dot = c == '.' && !in_paging && self.is_url_or_ident_context();
                let is_url_cont = in_url_or_ident
                    && (c.is_ascii_alphanumeric()
                        || matches!(c, '.' | '/' | ':' | '-' | '_' | '@'));
                let is_email_at = c == '@'
                    && !self.input.is_empty()
                    && self
                        .input
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-');
                let is_version_digit = c.is_ascii_digit()
                    && (self.input == "v" || self.input == "V" || self.input.ends_with('.'));
                if is_url_dot || is_url_cont || is_email_at || is_version_digit {
                    self.input.insert(self.cursor, c);
                    self.cursor += 1;
                    self.refresh_candidates();
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                // Standard Rime `-` / `=` paging while composing Cantonese/English (not calculator `=expr`)
                if !self.input.starts_with('=') && !self.candidates.is_empty() {
                    if c == '=' {
                        self.next_page();
                        return EngineAction {
                            handled: true,
                            commit_text: None,
                        };
                    }
                    if c == '-' {
                        self.prev_page();
                        return EngineAction {
                            handled: true,
                            commit_text: None,
                        };
                    }
                }
                if in_paging && c == ',' {
                    self.prev_page();
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                if in_paging && c == '.' {
                    self.next_page();
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                // Continue composing ASCII letters or apostrophe
                if c.is_ascii_alphabetic() || c == '\'' {
                    self.input.insert(self.cursor, c);
                    self.cursor += 1;
                    self.refresh_candidates();
                    return EngineAction {
                        handled: true,
                        commit_text: None,
                    };
                }
                // Punctuation while composing commits highlighted candidate + punctuation!
                let mut combined = String::new();
                let mut last_was_en = false;
                if let Some(sel) = self.candidates.get(self.highlighted).cloned() {
                    last_was_en = sel.is_english;
                    let commit_act = self.commit_candidate(self.highlighted);
                    if let Some(t) = commit_act.commit_text {
                        combined.push_str(&t);
                    }
                }
                let p_str = if last_was_en && is_smart_punct_key(c) {
                    c.to_string()
                } else {
                    self.map_chinese_punct(c).unwrap_or_else(|| c.to_string())
                };
                combined.push_str(&p_str);
                self.clear_composition();
                self.clear_armed();
                self.record_non_learn_commit(&p_str, true, false);
                EngineAction {
                    handled: true,
                    commit_text: Some(combined),
                }
            }
            _ => EngineAction {
                handled: false,
                commit_text: None,
            },
        }
    }

    fn is_url_or_ident_context(&self) -> bool {
        if self.input.contains('.')
            || self.input.contains('@')
            || self.input.bytes().any(|b| b.is_ascii_digit())
            || self.input.eq_ignore_ascii_case("www")
            || self.input.eq_ignore_ascii_case("http")
            || self.input.eq_ignore_ascii_case("https")
        {
            return true;
        }
        self.candidates.first().is_some_and(|c| c.is_english)
    }

    fn forget_highlighted(&mut self) {
        let Some(cand) = self.candidates.get(self.highlighted).cloned() else {
            return;
        };
        if cand.is_emoji {
            return;
        }
        let raw_lower = self.input.to_lowercase();
        let mut changed = false;
        if !cand.learn_code.is_empty() {
            changed |= self.userdb.forget(&cand.learn_code, &cand.text);
        }
        if raw_lower.len() <= 3 && raw_lower != cand.learn_code {
            changed |= self.userdb.forget(&raw_lower, &cand.text);
        }
        if changed {
            self.refresh_candidates();
        }
    }

    fn prev_page(&mut self) {
        let page_size = self.config.page_size.max(1);
        if self.highlighted >= page_size {
            self.highlighted = ((self.highlighted / page_size) - 1) * page_size;
        } else {
            self.highlighted = 0;
        }
    }

    fn next_page(&mut self) {
        let page_size = self.config.page_size.max(1);
        let next = ((self.highlighted / page_size) + 1) * page_size;
        if next < self.candidates.len() {
            self.highlighted = next;
        }
    }

    fn commit_candidate(&mut self, idx: usize) -> EngineAction {
        let Some(cand) = self.candidates.get(idx).cloned() else {
            return EngineAction {
                handled: false,
                commit_text: None,
            };
        };
        let now = self.now();
        let was_pred = cand.is_prediction;
        let out_text = cand.text.clone();
        let consumed = cand.consumed_len;
        let is_partial = !was_pred
            && consumed > 0
            && consumed < self.input.len()
            && self.input.is_char_boundary(consumed);
        let raw_lower = self.input.to_lowercase();
        let (prev_commit, prev_is_punct) = {
            let s = self.session();
            (s.last_commit.clone(), s.last_commit_is_punct)
        };

        // Learn Cantonese phrases, shorthand picks & personal bigrams in UserDB (debounced flush)
        if !cand.learn_code.is_empty() && !cand.is_emoji {
            self.userdb.record(&cand.learn_code, &out_text, now);
            if !was_pred && raw_lower.len() <= 3 && raw_lower != cand.learn_code && has_cjk(&out_text)
            {
                self.userdb.record(&raw_lower, &out_text, now);
            }
            if !prev_is_punct && !prev_commit.is_empty() && has_cjk(&prev_commit) && has_cjk(&out_text)
            {
                self.userdb.record_bigram(&prev_commit, &out_text, now);
            }
            let _ = self.userdb.maybe_flush(now);
        } else if !cand.is_emoji
            && !prev_is_punct
            && !prev_commit.is_empty()
            && has_cjk(&prev_commit)
            && has_cjk(&out_text)
        {
            self.userdb.record_bigram(&prev_commit, &out_text, now);
            let _ = self.userdb.maybe_flush(now);
        }

        // Update delayed English auto-space & smart punct flags
        let trimmed = out_text.trim_start();
        let is_en_word = !trimmed.is_empty()
            && !has_cjk(trimmed)
            && trimmed.chars().any(|c| c.is_ascii_alphabetic())
            && trimmed.as_bytes().last().is_some_and(|b| b.is_ascii_alphanumeric());

        {
            let s = self.session_mut();
            s.last_commit = trimmed.to_string();
            s.last_commit_is_pred = was_pred;
            s.last_commit_is_punct = false;
            if is_en_word {
                s.space_armed_at = Some(now);
                s.punct_armed_at = Some(now);
            } else {
                s.space_armed_at = None;
                s.punct_armed_at = None;
            }
            if was_pred {
                s.pred_iters += 1;
            } else {
                s.pred_iters = 0;
            }
        }

        if is_partial {
            let rem = self.input[consumed..].trim_start_matches('\'').to_string();
            if rem.is_empty() {
                self.clear_composition();
                self.maybe_open_prediction();
            } else {
                self.input = rem;
                self.cursor = self.input.len();
                self.refresh_candidates();
            }
        } else {
            self.clear_composition();
            self.maybe_open_prediction();
        }

        EngineAction {
            handled: true,
            commit_text: Some(out_text),
        }
    }

    fn record_non_learn_commit(&mut self, text: &str, is_punct: bool, is_pred: bool) {
        let s = self.session_mut();
        s.last_commit = text.to_string();
        s.last_commit_is_punct = is_punct;
        s.last_commit_is_pred = is_pred;
        if is_punct {
            s.pred_iters = 0;
        }
    }

    fn maybe_open_prediction(&mut self) {
        if !self.config.prediction_enabled || self.session().ascii_mode {
            return;
        }
        let s = self.session();
        if s.last_commit_is_punct || s.last_commit.is_empty() {
            return;
        }
        if s.pred_iters >= 3 {
            self.session_mut().pred_iters = 0;
            return;
        }
        let preds = predict_next_with_userdb(
            &self.bundle,
            &self.userdb,
            &s.last_commit,
            self.config.page_size.max(1),
            self.now(),
        );
        if preds.is_empty() {
            return;
        }
        self.is_prediction_menu = true;
        self.highlighted = 0;
        self.candidates = preds
            .into_iter()
            .map(|text| InternalCand {
                text,
                comment: String::new(),
                learn_code: String::new(),
                preedit: String::new(),
                consumed_len: 0,
                is_english: false,
                is_emoji: false,
                is_prediction: true,
            })
            .collect();
    }

    fn push_with_emoji(
        &self,
        out: &mut Vec<InternalCand>,
        seen: &mut HashSet<String>,
        cand: InternalCand,
        real_idx: &mut usize,
        emoji_total: &mut usize,
    ) {
        let idx = *real_idx;
        *real_idx += 1;
        let emoji_lookup_key = cand.text.trim_start().to_string();
        if seen.insert(cand.text.clone()) {
            out.push(cand);
        }
        // Keep page 1 clean: at most 2 emojis for #1, 1 emoji for #2–#3, max 3 total.
        if !self.config.emoji_enabled || emoji_lookup_key.is_empty() || idx >= 3 || *emoji_total >= 3 {
            return;
        }
        let per_cand_cap = if idx == 0 { 2 } else { 1 };
        let remaining = 3 - *emoji_total;
        let take_n = per_cand_cap.min(remaining);
        if let Some(emojis) = self.bundle.emoji_for(&emoji_lookup_key) {
            for em in emojis.into_iter().take(take_n) {
                if seen.insert(em.to_string()) {
                    out.push(InternalCand {
                        text: em.to_string(),
                        comment: String::new(),
                        learn_code: String::new(),
                        preedit: String::new(),
                        consumed_len: self.input.len(),
                        is_english: false,
                        is_emoji: true,
                        is_prediction: false,
                    });
                    *emoji_total += 1;
                }
            }
        }
    }

    fn refresh_candidates(&mut self) {
        self.is_prediction_menu = false;
        self.highlighted = 0;
        self.candidates.clear();
        let raw = self.input.clone();
        if raw.is_empty() {
            return;
        }

        let now = self.now();
        let space_armed = Self::is_armed(self.session().space_armed_at, now, self.config.auto_space_ttl_secs);
        let input_len = raw.len();
        let apply_hk = self.config.hk_variants_enabled;

        let mut out: Vec<InternalCand> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut real_idx: usize = 0;
        let mut emoji_total: usize = 0;

        // 1. Bare `=` punctuator
        if raw == "=" {
            for sym in ["=", "々", "〃"] {
                out.push(InternalCand {
                    text: sym.to_string(),
                    comment: String::new(),
                    learn_code: String::new(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                });
            }
            self.candidates = out;
            return;
        }

        // 2. Calculator (`=expr`)
        if is_calc_input(&raw) {
            for sc in lookup_shortcuts(&raw) {
                out.push(InternalCand {
                    text: sc.text,
                    comment: sc.comment,
                    learn_code: String::new(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                });
            }
            self.candidates = out;
            return;
        }

        // 3. `/date`, `/time`, and `/symbol` lookup
        if raw.starts_with('/') {
            for sc in lookup_shortcuts(&raw) {
                out.push(InternalCand {
                    text: sc.text,
                    comment: sc.comment,
                    learn_code: String::new(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                });
            }
            for sym in self.bundle.symbols_iter(&raw) {
                if seen.insert(sym.to_string()) {
                    out.push(InternalCand {
                        text: sym.to_string(),
                        comment: String::new(),
                        learn_code: String::new(),
                        preedit: raw.clone(),
                        consumed_len: raw.len(),
                        is_english: false,
                        is_emoji: is_emoji_or_symbol_only(sym),
                        is_prediction: false,
                    });
                }
            }
            self.candidates = out;
            return;
        }

        // 3b. Raw URL / email / version / filename (`google.com`, `v0.1.0`, `app.tsx`, `a@b.com`)
        if raw.contains('.') || raw.contains('@') {
            let out_txt = if space_armed && !raw.starts_with(' ') {
                format!(" {raw}")
            } else {
                raw.clone()
            };
            self.candidates.push(InternalCand {
                text: out_txt,
                comment: String::new(),
                learn_code: String::new(),
                preedit: raw.clone(),
                consumed_len: raw.len(),
                is_english: true,
                is_emoji: false,
                is_prediction: false,
            });
            return;
        }

        // 4. High-priority date/time triggers (`rq`, `ddate`, `sj`, `ttime`)
        let shortcuts = lookup_shortcuts(&raw);
        for sc in &shortcuts {
            if sc.priority == ShortcutPriority::High {
                if seen.insert(sc.text.clone()) {
                    out.push(InternalCand {
                        text: sc.text.clone(),
                        comment: sc.comment.clone(),
                        learn_code: String::new(),
                        preedit: raw.clone(),
                        consumed_len: raw.len(),
                        is_english: false,
                        is_emoji: false,
                        is_prediction: false,
                    });
                }
            }
        }

        // 5. High-priority user custom words + built-in custom phrases (`m`, `tst`, `cwb`, `ssp`, `ft`, `wfh`, `asap`, `dllm`)
        let raw_lower = raw.to_lowercase();
        for (txt, _w) in self.custom_words.lookup(&raw_lower) {
            let is_en = !has_cjk(txt) && txt.chars().any(|c| c.is_ascii_alphabetic());
            let out_txt = if is_en && space_armed && !txt.starts_with(' ') {
                format!(" {txt}")
            } else if apply_hk && has_cjk(txt) {
                self.bundle.convert_hk_display(txt)
            } else {
                txt.clone()
            };
            self.push_with_emoji(
                &mut out,
                &mut seen,
                InternalCand {
                    text: out_txt,
                    comment: String::new(),
                    learn_code: String::new(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: is_en,
                    is_emoji: false,
                    is_prediction: false,
                },
                &mut real_idx,
                &mut emoji_total,
            );
        }
        for (txt, _w) in self.bundle.custom_phrases_iter(&raw_lower) {
            let is_en = !has_cjk(txt) && txt.chars().any(|c| c.is_ascii_alphabetic());
            let out_txt = if is_en && space_armed && !txt.starts_with(' ') {
                format!(" {txt}")
            } else if apply_hk && has_cjk(txt) {
                self.bundle.convert_hk_display(txt)
            } else {
                txt.to_string()
            };
            self.push_with_emoji(
                &mut out,
                &mut seen,
                InternalCand {
                    text: out_txt,
                    comment: String::new(),
                    learn_code: String::new(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: is_en,
                    is_emoji: false,
                    is_prediction: false,
                },
                &mut real_idx,
                &mut emoji_total,
            );
        }

        let has_upper = raw.bytes().any(|b| b.is_ascii_uppercase());
        let (en_exact, en_comp) = lookup_english(&self.bundle, &raw, 6, 8);

        // Prioritize exact English when user typed uppercase OR just committed an English word within TTL
        let mut en_exact_emitted = false;
        if (has_upper || space_armed) && !en_exact.is_empty() {
            for em in &en_exact {
                let out_txt = if space_armed && !em.text.starts_with(' ') {
                    format!(" {}", em.text)
                } else {
                    em.text.clone()
                };
                self.push_with_emoji(
                    &mut out,
                    &mut seen,
                    InternalCand {
                        text: out_txt,
                        comment: String::new(),
                        learn_code: String::new(),
                        preedit: raw.clone(),
                        consumed_len: raw.len(),
                        is_english: true,
                        is_emoji: false,
                        is_prediction: false,
                    },
                    &mut real_idx,
                    &mut emoji_total,
                );
            }
            en_exact_emitted = true;
        }

        // 6. Context-aware Cantonese lookup (split into real vs sentence/completion/fuzzy-ee vs partial)
        let prev_cjk = {
            let s = self.session();
            if !s.last_commit_is_punct && !s.last_commit.is_empty() && has_cjk(&s.last_commit) {
                Some(s.last_commit.clone())
            } else {
                None
            }
        };
        let cant_matches = lookup_cantonese(&self.bundle, &self.userdb, &raw, prev_cjk.as_deref(), now);
        let mut cn_strong = Vec::new();
        let mut cn_comp_pool: Vec<(u64, InternalCand)> = Vec::new();
        let mut cn_top_comp = Vec::new();
        let mut cn_demoted = Vec::new();
        let mut cn_partial = Vec::new();
        let mut demoted_comp_count = 0usize;
        for m in cant_matches {
            let disp = if apply_hk {
                if m.code == "daam" || raw_lower == "daam" {
                    self.bundle.convert_hk_variants(&m.text)
                } else {
                    self.bundle.convert_hk_display(&m.text)
                }
            } else {
                m.text.clone()
            };
            let preedit_syls = m.preedit.split_whitespace().count();
            let disp_chars = disp.chars().count();
            let score = m.score;
            let ic = InternalCand {
                text: disp,
                comment: String::new(),
                learn_code: m.code,
                preedit: m.preedit,
                consumed_len: m.matched_len,
                is_english: false,
                is_emoji: false,
                is_prediction: false,
            };
            match m.kind {
                CantMatchKind::Phrase => {
                    if m.is_fuzzy_ee_multi && input_len >= 4 {
                        cn_demoted.push(ic);
                    } else if m.is_strong_phrase {
                        cn_strong.push(ic);
                    } else {
                        cn_comp_pool.push((score, ic));
                    }
                }
                CantMatchKind::Abbrev => {
                    // Exact 3-letter English word (`shy`, `yet`, `zoo`, `the`) beats 3-letter initial abbrev (`受害人`).
                    if input_len >= 3 && !en_exact.is_empty() {
                        cn_demoted.push(ic);
                    } else {
                        cn_strong.push(ic);
                    }
                }
                CantMatchKind::Completion => {
                    if !m.is_fuzzy_ee_multi
                        && disp_chars <= 4
                        && disp_chars <= preedit_syls + 2
                        && m.score >= 150_000
                        && cn_top_comp.len() < 2
                    {
                        cn_top_comp.push(ic);
                    } else if demoted_comp_count < 6 {
                        demoted_comp_count += 1;
                        cn_demoted.push(ic);
                    }
                }
                CantMatchKind::Sentence => {
                    let allow_sent_over_en = en_exact.is_empty() || input_len > 4;
                    if allow_sent_over_en
                        && ((!space_armed && m.is_high_confidence_sent) || input_len < 3)
                    {
                        cn_strong.push(ic);
                    } else if !space_armed && !m.is_fuzzy_ee_multi && en_exact.is_empty() {
                        cn_comp_pool.push((score, ic));
                    } else {
                        cn_demoted.push(ic);
                    }
                }
                CantMatchKind::Partial => cn_partial.push(ic),
            }
        }
        cn_comp_pool.sort_by(|a, b| b.0.cmp(&a.0));

        let mut cn_real = cn_strong;
        if en_exact.is_empty() {
            for (_, ic) in cn_comp_pool.drain(..) {
                cn_real.push(ic);
            }
        } else {
            for (_, ic) in cn_comp_pool.drain(..) {
                cn_demoted.push(ic);
            }
        }

        // Preserve academic `噉` on page 2 when single-syllable `gam` normalizes to `咁`
        if apply_hk && raw_lower == "gam" {
            let pos = cn_real.len().min(8);
            cn_real.insert(
                pos,
                InternalCand {
                    text: "噉".to_string(),
                    comment: String::new(),
                    learn_code: "gam".to_string(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                },
            );
        }

        // 7. 2-letter HK place shortcuts (inserted after top 2 real Cantonese words!)
        let hk_place_cands: Vec<InternalCand> = self
            .bundle
            .hk_places_iter(&raw_lower)
            .map(|(txt, _)| {
                let disp = if apply_hk {
                    self.bundle.convert_hk_display(txt)
                } else {
                    txt.to_string()
                };
                InternalCand {
                    text: disp,
                    comment: String::new(),
                    learn_code: String::new(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                }
            })
            .collect();

        // Emit top real Cantonese + hk_places after #2
        let mut place_inserted = false;
        let mut cn_real_count = 0usize;
        for ic in cn_real {
            self.push_with_emoji(&mut out, &mut seen, ic, &mut real_idx, &mut emoji_total);
            cn_real_count += 1;
            if cn_real_count == 2 && !hk_place_cands.is_empty() && !place_inserted {
                for p in &hk_place_cands {
                    self.push_with_emoji(
                        &mut out,
                        &mut seen,
                        p.clone(),
                        &mut real_idx,
                        &mut emoji_total,
                    );
                }
                place_inserted = true;
            }
        }
        if !place_inserted {
            for p in hk_place_cands {
                self.push_with_emoji(&mut out, &mut seen, p, &mut real_idx, &mut emoji_total);
            }
        }

        let has_en_exact = !en_exact.is_empty();
        let had_cn_real = cn_real_count > 0;

        // 8. Exact English words (beat fabricated sentences, completions & fuzzy-ee multi-syllable matches!)
        if !en_exact_emitted {
            for em in en_exact {
                let out_txt = if space_armed && !em.text.starts_with(' ') {
                    format!(" {}", em.text)
                } else {
                    em.text.clone()
                };
                self.push_with_emoji(
                    &mut out,
                    &mut seen,
                    InternalCand {
                        text: out_txt,
                        comment: String::new(),
                        learn_code: String::new(),
                        preedit: raw.clone(),
                        consumed_len: raw.len(),
                        is_english: true,
                        is_emoji: false,
                        is_prediction: false,
                    },
                    &mut real_idx,
                    &mut emoji_total,
                );
            }
        }

        // 9. Low-priority date/time (`date` / `time` exact input -> AFTER English words!)
        for sc in shortcuts {
            if sc.priority == ShortcutPriority::Low && seen.insert(sc.text.clone()) {
                out.push(InternalCand {
                    text: sc.text,
                    comment: sc.comment,
                    learn_code: String::new(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                });
            }
        }

        // 10. Top high-frequency short completions (e.g. `唔好意思` on `mhou`)
        for ic in cn_top_comp {
            self.push_with_emoji(&mut out, &mut seen, ic, &mut real_idx, &mut emoji_total);
        }

        // 11. Partial-prefix Cantonese selection right on page 1 for Cantonese inputs
        let defer_partial = has_en_exact && !had_cn_real;
        if !defer_partial {
            for ic in cn_partial.drain(..) {
                self.push_with_emoji(&mut out, &mut seen, ic, &mut real_idx, &mut emoji_total);
            }
        }

        // 12. Demoted sentences, noisy completions & fuzzy-ee multi-syllable Cantonese
        for ic in cn_demoted {
            self.push_with_emoji(&mut out, &mut seen, ic, &mut real_idx, &mut emoji_total);
        }

        // 13. English prefix completions
        for em in en_comp {
            let out_txt = if space_armed && !em.text.starts_with(' ') {
                format!(" {}", em.text)
            } else {
                em.text.clone()
            };
            self.push_with_emoji(
                &mut out,
                &mut seen,
                InternalCand {
                    text: out_txt,
                    comment: String::new(),
                    learn_code: String::new(),
                    preedit: raw.clone(),
                    consumed_len: raw.len(),
                    is_english: true,
                    is_emoji: false,
                    is_prediction: false,
                },
                &mut real_idx,
                &mut emoji_total,
            );
        }

        // 14. Deferred partial-prefix fallbacks (for pure exact English words like `meeting`/`date`)
        for ic in cn_partial {
            self.push_with_emoji(&mut out, &mut seen, ic, &mut real_idx, &mut emoji_total);
        }

        self.candidates = out;
    }

    fn map_chinese_punct(&mut self, c: char) -> Option<String> {
        let s = self.session_mut();
        let out = match c {
            ',' => "，",
            '.' => "。",
            '?' => "？",
            '!' => "！",
            ':' => "：",
            ';' => "；",
            '(' => "（",
            ')' => "）",
            '[' => "「",
            ']' => "」",
            '{' => "『",
            '}' => "』",
            '\\' => "、",
            '^' => "……",
            '_' => "——",
            '"' => {
                s.quote_double_open = !s.quote_double_open;
                if s.quote_double_open { "“" } else { "”" }
            }
            '\'' => {
                s.quote_single_open = !s.quote_single_open;
                if s.quote_single_open { "‘" } else { "’" }
            }
            _ => return None,
        };
        Some(out.to_string())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.userdb.flush();
    }
}

/// Map a byte cursor position in `raw` (e.g. `"mgoi"`, cursor 2) to its UTF-16 offset
/// inside the segmented `preedit` string (e.g. `"m goi"`, cursor 3).
fn map_raw_cursor_to_preedit(raw: &str, raw_cursor: usize, preedit: &str) -> usize {
    if raw_cursor == 0 {
        return 0;
    }
    if preedit == raw {
        return raw_cursor.min(preedit.len());
    }
    let clamped = raw_cursor.min(raw.len());
    let target_non_sep = raw[..clamped]
        .chars()
        .filter(|&c| c != '\'' && c != ' ')
        .count();
    if target_non_sep == 0 {
        return 0;
    }
    let mut matched = 0usize;
    let mut utf16_pos = 0usize;
    for ch in preedit.chars() {
        utf16_pos += ch.len_utf16();
        if ch != ' ' && ch != '\'' {
            matched += 1;
            if matched == target_non_sep {
                return utf16_pos;
            }
        }
    }
    preedit.encode_utf16().count()
}

fn is_chinese_punct_key(c: char) -> bool {
    matches!(
        c,
        ',' | '.'
            | '?'
            | '!'
            | ':'
            | ';'
            | '('
            | ')'
            | '['
            | ']'
            | '{'
            | '}'
            | '\\'
            | '^'
            | '_'
            | '"'
            | '\''
    )
}

fn is_smart_punct_key(c: char) -> bool {
    matches!(c, ',' | '.' | ';' | ':' | '?' | '!' | '(' | ')' | '"' | '\'')
}

fn is_composition_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '=' || c == '/'
}

fn is_calc_body_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '/' | '^' | '(' | ')' | '.' | '%' | ' ')
}
