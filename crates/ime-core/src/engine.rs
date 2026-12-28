//! Stateful cross-platform Cantonese + English IME engine (`Engine`).

use crate::config::Config;
use crate::custom_words::CustomWords;
use crate::dict::{has_cjk, is_emoji_or_symbol_only, CompiledBundle};
use crate::english::lookup_english;
use crate::gdrive::{self, GDriveStatus, SyncSummary};
use crate::predict::predict_next_with_userdb;
use crate::segmenter::{lookup_cantonese_cached, CantMatchKind, FxHashSet, SegmenterCache};
use crate::shortcuts::{is_calc_input, lookup_shortcuts, ShortcutPriority};
use crate::userdb::UserDb;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;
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
    #[serde(default = "default_true_state")]
    pub full_width_punct: bool,
    #[serde(default)]
    pub simplified_chinese: bool,
    #[serde(default)]
    pub show_jyutping_hint: bool,
    #[serde(default)]
    pub win_backdrop_acrylic: bool,
    pub candidate_layout: String,
    #[serde(default = "default_candidate_theme_state")]
    pub candidate_theme: String,
    #[serde(default = "default_candidate_density_state")]
    pub candidate_density: String,
    pub font_size: u16,
}

fn default_true_state() -> bool {
    true
}
fn default_candidate_theme_state() -> String {
    "system".to_string()
}
fn default_candidate_density_state() -> String {
    "comfortable".to_string()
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
    learn_code: Arc<str>,
    /// Display preedit for the inline composing area.
    preedit: Arc<str>,
    /// Input bytes consumed when committed (used for partial-prefix commits).
    consumed_len: usize,
    is_english: bool,
    is_emoji: bool,
    is_prediction: bool,
}

const SELF_HEAL_WINDOW_SECS: i64 = 30;
const AUTO_PHRASE_MAX_CHARS: usize = 12;

#[derive(Debug, Clone)]
struct LastLearnedCommit {
    raw_input: String,
    learn_code: String,
    text: String,
    prev_commit: String,
    at_epoch: i64,
    backspaced: bool,
}

#[derive(Debug, Clone, Default)]
struct AppSession {
    ascii_mode: bool,
    space_armed_at: Option<i64>,
    punct_armed_at: Option<i64>,
    last_idle_digit_at: Option<i64>,
    last_commit: String,
    last_commit_is_pred: bool,
    last_commit_is_punct: bool,
    pred_iters: usize,
    quote_double_open: bool,
    quote_single_open: bool,
    partial_chain_code: String,
    partial_chain_text: String,
    partial_chain_count: usize,
    last_learned: Option<LastLearnedCommit>,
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
    seg_cache: SegmenterCache,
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
            seg_cache: SegmenterCache::new(),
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
        s.last_idle_digit_at = None;
    }

    fn clear_partial_chain(&mut self) {
        let s = self.session_mut();
        s.partial_chain_code.clear();
        s.partial_chain_text.clear();
        s.partial_chain_count = 0;
    }

    fn mark_last_learned_backspaced(&mut self, now: i64) {
        if let Some(ref mut ll) = self.session_mut().last_learned {
            if (now - ll.at_epoch) <= SELF_HEAL_WINDOW_SECS {
                ll.backspaced = true;
            } else {
                self.session_mut().last_learned = None;
            }
        }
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

    pub fn caps_lock_switch_enabled(&self) -> bool {
        self.config.caps_lock_switch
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
                self.seg_cache.invalidate_viterbi();
            }
        }
    }

    /// Hot-swap the compiled dictionary bundle (`jyutime.dat`) live while keeping `userdb`.
    pub fn reload_dictionary(&mut self, bundle: Arc<CompiledBundle>) {
        self.bundle = bundle;
        self.seg_cache.clear_all();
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
        self.seg_cache.clear_incremental();
        self.clear_partial_chain();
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
            "full_width_punct" => {
                self.config.full_width_punct = !self.config.full_width_punct;
            }
            "simplified_chinese" => {
                self.config.simplified_chinese = !self.config.simplified_chinese;
            }
            "show_jyutping_hint" => {
                self.config.show_jyutping_hint = !self.config.show_jyutping_hint;
            }
            "caps_lock_switch" => {
                self.config.caps_lock_switch = !self.config.caps_lock_switch;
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
        let outcome = gdrive::sync_snapshot_io(ud.as_deref(), &cfg, udb, cw)?;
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
        self.seg_cache.invalidate_viterbi();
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
        self.seg_cache.invalidate_viterbi();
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
            self.candidates.len().div_ceil(page_size)
        };
        let page_no = self.highlighted / page_size;
        let start = page_no * page_size;
        let end = (start + page_size).min(self.candidates.len());
        let simplified = self.config.simplified_chinese;
        let show_jp = self.config.show_jyutping_hint;
        let page_candidates = self.candidates[start..end]
            .iter()
            .enumerate()
            .map(|(idx, c)| {
                let text = if simplified && !c.is_english && !c.is_emoji && has_cjk(&c.text) {
                    fast2s::convert(&c.text)
                } else {
                    c.text.clone()
                };
                let comment = if c.comment.is_empty()
                    && show_jp
                    && !c.is_english
                    && !c.is_emoji
                    && !c.is_prediction
                    && !c.learn_code.is_empty()
                {
                    c.learn_code.to_string()
                } else {
                    c.comment.clone()
                };
                CandidateItem {
                    label: (idx + 1).to_string(),
                    text,
                    comment,
                    is_emoji: c.is_emoji,
                }
            })
            .collect();

        let preedit = if self.input.is_empty() {
            String::new()
        } else if let Some(first) = self.candidates.first() {
            let raw_core = self.input.chars().filter(|&c| c != ' ' && c != '\'').count();
            let pre_core = first.preedit.chars().filter(|&c| c != ' ' && c != '\'').count();
            if !first.preedit.is_empty() && !self.is_prediction_menu && pre_core == raw_core {
                first.preedit.to_string()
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
            full_width_punct: self.config.full_width_punct,
            simplified_chinese: self.config.simplified_chinese,
            show_jyutping_hint: self.config.show_jyutping_hint,
            win_backdrop_acrylic: self.config.win_backdrop_acrylic,
            candidate_layout: self.config.candidate_layout.clone(),
            candidate_theme: crate::config::normalize_candidate_theme(&self.config.candidate_theme),
            candidate_density: crate::config::normalize_candidate_density(
                &self.config.candidate_density,
            ),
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
        // Ctrl+. toggles full-width / half-width Chinese punctuation
        if ev.modifiers.ctrl
            && !ev.modifiers.alt
            && !ev.modifiers.super_key
            && !ev.modifiers.shift
            && matches!(ev.code, KeyCode::Char('.'))
        {
            return true;
        }
        // Ctrl+Shift+F toggles Traditional (HK) / Simplified Chinese output
        if ev.modifiers.ctrl
            && ev.modifiers.shift
            && !ev.modifiers.alt
            && !ev.modifiers.super_key
            && matches!(ev.code, KeyCode::Char('f' | 'F'))
        {
            return true;
        }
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
        let full_punct = self.config.full_width_punct;
        let idle_consumes_char = |c: char| -> bool {
            if is_numeric_punct_key(c)
                && Self::is_armed(self.session().last_idle_digit_at, now, ttl)
            {
                return true;
            }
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
            is_composition_start(c) || (full_punct && is_chinese_punct_key(c))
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

        // Ctrl+. toggles full-width / half-width Chinese punctuation
        if ev.modifiers.ctrl
            && !ev.modifiers.alt
            && !ev.modifiers.super_key
            && !ev.modifiers.shift
            && matches!(ev.code, KeyCode::Char('.'))
        {
            self.config.full_width_punct = !self.config.full_width_punct;
            self.config.updated_at = now;
            if let Some(dir) = &self.user_dir {
                let _ = self.config.save_to(&dir.join("config.json"));
            }
            return EngineAction {
                handled: true,
                commit_text: None,
            };
        }

        // Ctrl+Shift+F toggles Traditional (HK) / Simplified Chinese output
        if ev.modifiers.ctrl
            && ev.modifiers.shift
            && !ev.modifiers.alt
            && !ev.modifiers.super_key
            && matches!(ev.code, KeyCode::Char('f' | 'F'))
        {
            self.config.simplified_chinese = !self.config.simplified_chinese;
            self.config.updated_at = now;
            if let Some(dir) = &self.user_dir {
                let _ = self.config.save_to(&dir.join("config.json"));
            }
            return EngineAction {
                handled: true,
                commit_text: None,
            };
        }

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
                KeyCode::BackSpace => {
                    self.clear_composition();
                    self.clear_armed();
                    self.mark_last_learned_backspaced(now);
                    self.session_mut().pred_iters = 0;
                    return EngineAction {
                        handled: false, // pass straight through in ONE press!
                        commit_text: None,
                    };
                }
                KeyCode::Delete
                | KeyCode::Return
                | KeyCode::Tab
                | KeyCode::Home
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::End => {
                    self.clear_composition();
                    self.clear_armed();
                    self.session_mut().last_learned = None;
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
                KeyCode::BackSpace => {
                    self.clear_armed();
                    self.mark_last_learned_backspaced(now);
                    return EngineAction {
                        handled: false,
                        commit_text: None,
                    };
                }
                KeyCode::Space
                | KeyCode::Return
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
                    self.session_mut().last_learned = None;
                    return EngineAction {
                        handled: false,
                        commit_text: None,
                    };
                }
                KeyCode::Char(c) => {
                    // Smart ASCII numeric punctuation (`3.14`, `12:30`, `1,000`) right after a digit
                    if is_numeric_punct_key(c)
                        && Self::is_armed(self.session().last_idle_digit_at, now, ttl)
                    {
                        self.clear_armed();
                        let out = c.to_string();
                        self.record_non_learn_commit(&out, true, false);
                        return EngineAction {
                            handled: true,
                            commit_text: Some(out),
                        };
                    }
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
                        self.session_mut().last_idle_digit_at = None;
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
                    if c.is_ascii_digit() {
                        self.session_mut().last_idle_digit_at = Some(now);
                        self.session_mut().last_commit_is_punct = false;
                    }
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
        if raw_lower.len() <= 3 && raw_lower != cand.learn_code.as_ref() {
            changed |= self.userdb.forget(&raw_lower, &cand.text);
        }
        if changed {
            self.seg_cache.invalidate_viterbi();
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
        let commit_out = if self.config.simplified_chinese
            && !cand.is_english
            && !cand.is_emoji
            && has_cjk(&out_text)
        {
            fast2s::convert(&out_text)
        } else {
            out_text.clone()
        };
        let consumed = cand.consumed_len;
        let is_partial = !was_pred
            && consumed > 0
            && consumed < self.input.len()
            && self.input.is_char_boundary(consumed);
        let raw_lower = self.input.to_lowercase();
        let (prev_commit, prev_is_punct, prev_learned) = {
            let s = self.session_mut();
            (
                s.last_commit.clone(),
                s.last_commit_is_punct,
                s.last_learned.take(),
            )
        };

        // Check self-healing correction: user committed A, hit BackSpace, retyped same code, chose B
        let is_correction = !was_pred
            && !cand.is_emoji
            && !cand.learn_code.is_empty()
            && prev_learned.as_ref().is_some_and(|ll| {
                ll.backspaced
                    && (now - ll.at_epoch) <= SELF_HEAL_WINDOW_SECS
                    && (raw_lower == ll.raw_input || cand.learn_code.as_ref() == ll.learn_code)
                    && out_text != ll.text
            });

        if is_correction {
            if let Some(ll) = prev_learned.as_ref() {
                self.userdb.demote_soft(&ll.learn_code, &ll.text, now);
                if ll.raw_input.len() <= 3 && ll.raw_input != ll.learn_code {
                    self.userdb.demote_soft(&ll.raw_input, &ll.text, now);
                }
                if !ll.prev_commit.is_empty() {
                    self.userdb.demote_bigram_soft(&ll.prev_commit, &ll.text, now);
                }
            }
            self.userdb.record_correction(&cand.learn_code, &out_text, now);
            if !raw_lower.is_empty()
                && raw_lower.len() <= 3
                && raw_lower != cand.learn_code.as_ref()
                && has_cjk(&out_text)
            {
                self.userdb.record_correction(&raw_lower, &out_text, now);
            }
            if !prev_is_punct && !prev_commit.is_empty() && has_cjk(&prev_commit) && has_cjk(&out_text)
            {
                self.userdb.record_bigram(&prev_commit, &out_text, now);
            }
            self.seg_cache.invalidate_viterbi();
            let _ = self.userdb.maybe_flush(now);
        } else if !cand.learn_code.is_empty() && !cand.is_emoji {
            // Learn Cantonese phrases, shorthand picks & personal bigrams in UserDB (debounced flush)
            self.userdb.record(&cand.learn_code, &out_text, now);
            if !was_pred && raw_lower.len() <= 3 && raw_lower != cand.learn_code.as_ref() && has_cjk(&out_text)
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

        // Auto-phrase discovery across partial commits in the same composition
        let learnable_cjk_piece = !was_pred
            && !cand.is_english
            && !cand.is_emoji
            && !cand.learn_code.is_empty()
            && has_cjk(&out_text);
        if learnable_cjk_piece {
            if is_partial {
                let s = self.session_mut();
                if !s.partial_chain_code.is_empty() {
                    s.partial_chain_code.push(' ');
                }
                s.partial_chain_code.push_str(&cand.learn_code);
                s.partial_chain_text.push_str(&out_text);
                s.partial_chain_count += 1;
            } else {
                let combined = {
                    let s = self.session_mut();
                    if s.partial_chain_count > 0 {
                        let code = format!("{} {}", s.partial_chain_code, cand.learn_code);
                        let text = format!("{}{}", s.partial_chain_text, out_text);
                        s.partial_chain_code.clear();
                        s.partial_chain_text.clear();
                        s.partial_chain_count = 0;
                        Some((code, text))
                    } else {
                        None
                    }
                };
                if let Some((full_code, full_text)) = combined {
                    let ch_len = full_text.chars().count();
                    if (2..=AUTO_PHRASE_MAX_CHARS).contains(&ch_len) {
                        self.userdb.record(&full_code, &full_text, now);
                        self.seg_cache.invalidate_viterbi();
                        let _ = self.userdb.maybe_flush(now);
                    }
                }
            }
        } else {
            self.clear_partial_chain();
        }

        // Track last learnable commit for self-healing correction detection
        let next_last_learned = if !was_pred && !cand.is_emoji && !cand.learn_code.is_empty() {
            Some(LastLearnedCommit {
                raw_input: raw_lower,
                learn_code: cand.learn_code.to_string(),
                text: out_text.clone(),
                prev_commit: if !prev_is_punct { prev_commit } else { String::new() },
                at_epoch: now,
                backspaced: false,
            })
        } else {
            None
        };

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
            s.last_idle_digit_at = None;
            s.last_learned = next_last_learned;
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
            commit_text: Some(commit_out),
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
        let empty_arc: Arc<str> = Arc::from("");
        self.candidates = preds
            .into_iter()
            .map(|text| InternalCand {
                text,
                comment: String::new(),
                learn_code: Arc::clone(&empty_arc),
                preedit: Arc::clone(&empty_arc),
                consumed_len: 0,
                is_english: false,
                is_emoji: false,
                is_prediction: true,
            })
            .collect();
    }

    #[allow(clippy::too_many_arguments)]
    fn push_with_emoji(
        bundle: &CompiledBundle,
        emoji_enabled: bool,
        input_len: usize,
        out: &mut Vec<InternalCand>,
        seen: &mut FxHashSet<String>,
        cand: InternalCand,
        real_idx: &mut usize,
        emoji_total: &mut usize,
    ) {
        let idx = *real_idx;
        *real_idx += 1;
        let want_emoji = emoji_enabled && idx < 3 && *emoji_total < 3;
        let emoji_range = if want_emoji {
            let key = cand.text.trim_start();
            if key.is_empty() {
                None
            } else if let Some(r) = bundle.emoji_range(key) {
                Some(r)
            } else if key.bytes().any(|b| b.is_ascii_uppercase()) {
                let lower = key.to_lowercase();
                bundle.emoji_range(&lower)
            } else {
                None
            }
        } else {
            None
        };
        if seen.insert(cand.text.clone()) {
            out.push(cand);
        }
        // Keep page 1 clean: at most 2 emojis for #1, 1 emoji for #2–#3, max 3 total.
        if let Some(range) = emoji_range {
            let empty_arc: Arc<str> = Arc::from("");
            let per_cand_cap = if idx == 0 { 2 } else { 1 };
            let remaining = 3 - *emoji_total;
            let take_n = per_cand_cap.min(remaining);
            for em in bundle.str_val_iter(range).take(take_n) {
                if seen.insert(em.to_string()) {
                    out.push(InternalCand {
                        text: em.to_string(),
                        comment: String::new(),
                        learn_code: Arc::clone(&empty_arc),
                        preedit: Arc::clone(&empty_arc),
                        consumed_len: input_len,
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
        if self.input.is_empty() {
            return;
        }

        let now = self.now();
        let space_armed = Self::is_armed(
            self.session().space_armed_at,
            now,
            self.config.auto_space_ttl_secs,
        );
        let apply_hk = self.config.hk_variants_enabled;
        let emoji_enabled = self.config.emoji_enabled;
        let raw_len = self.input.len();
        let bundle = &self.bundle;
        let userdb = &self.userdb;
        let raw: &str = self.input.as_str();
        let input_len = raw.len();

        let mut out: Vec<InternalCand> = Vec::with_capacity(48);
        let mut seen: FxHashSet<String> =
            FxHashSet::with_capacity_and_hasher(64, BuildHasherDefault::default());
        let mut real_idx: usize = 0;
        let mut emoji_total: usize = 0;
        let empty_arc: Arc<str> = Arc::from("");
        let raw_arc: Arc<str> = Arc::from(raw);

        // 1. Bare `=` punctuator
        if raw == "=" {
            for sym in ["=", "々", "〃"] {
                out.push(InternalCand {
                    text: sym.to_string(),
                    comment: String::new(),
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                });
            }
            self.candidates = out;
            return;
        }

        // 2. Calculator (`=expr`)
        if is_calc_input(raw) {
            for sc in lookup_shortcuts(raw) {
                out.push(InternalCand {
                    text: sc.text,
                    comment: sc.comment,
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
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
            for sc in lookup_shortcuts(raw) {
                out.push(InternalCand {
                    text: sc.text,
                    comment: sc.comment,
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                });
            }
            for sym in bundle.symbols_iter(raw) {
                if seen.insert(sym.to_string()) {
                    out.push(InternalCand {
                        text: sym.to_string(),
                        comment: String::new(),
                        learn_code: Arc::clone(&empty_arc),
                        preedit: Arc::clone(&raw_arc),
                        consumed_len: raw_len,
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
                raw.to_string()
            };
            self.candidates.push(InternalCand {
                text: out_txt,
                comment: String::new(),
                learn_code: Arc::clone(&empty_arc),
                preedit: Arc::clone(&raw_arc),
                consumed_len: raw_len,
                is_english: true,
                is_emoji: false,
                is_prediction: false,
            });
            return;
        }

        // 4. High-priority date/time triggers (`rq`, `ddate`, `sj`, `ttime`)
        let shortcuts = lookup_shortcuts(raw);
        for sc in &shortcuts {
            if sc.priority == ShortcutPriority::High && seen.insert(sc.text.clone()) {
                out.push(InternalCand {
                    text: sc.text.clone(),
                    comment: sc.comment.clone(),
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                });
            }
        }

        // 5. High-priority user custom words + built-in custom phrases (`m`, `tst`, `cwb`, `ssp`, `ft`, `wfh`, `asap`, `dllm`)
        let has_upper = raw.bytes().any(|b| b.is_ascii_uppercase());
        let raw_lower_cow: Cow<'_, str> = if has_upper {
            Cow::Owned(raw.to_lowercase())
        } else {
            Cow::Borrowed(raw)
        };
        let raw_lower = raw_lower_cow.as_ref();
        for (txt, _w) in self.custom_words.lookup(raw_lower) {
            let is_en = !has_cjk(txt) && txt.chars().any(|c| c.is_ascii_alphabetic());
            let out_txt = if is_en && space_armed && !txt.starts_with(' ') {
                format!(" {txt}")
            } else if apply_hk && has_cjk(txt) {
                bundle.convert_hk_display(txt)
            } else {
                txt.clone()
            };
            Self::push_with_emoji(
                bundle,
                emoji_enabled,
                raw_len,
                &mut out,
                &mut seen,
                InternalCand {
                    text: out_txt,
                    comment: String::new(),
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
                    is_english: is_en,
                    is_emoji: false,
                    is_prediction: false,
                },
                &mut real_idx,
                &mut emoji_total,
            );
        }
        // Promote curated HK proper-cased English acronyms/brands (`OK`, `MTR`, `PayMe`, `WFH`, `FPS`, `PDF`, `WhatsApp`, `GitHub`)
        // right after user's own custom words so they aren't clobbered by obscure 1-char homophones or expanded custom phrases.
        if let Some(hk_disp) = crate::english::hk_english_exact_display(raw) {
            let out_txt = if space_armed && !hk_disp.starts_with(' ') {
                format!(" {hk_disp}")
            } else {
                hk_disp.to_string()
            };
            Self::push_with_emoji(
                bundle,
                emoji_enabled,
                raw_len,
                &mut out,
                &mut seen,
                InternalCand {
                    text: out_txt,
                    comment: String::new(),
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
                    is_english: true,
                    is_emoji: false,
                    is_prediction: false,
                },
                &mut real_idx,
                &mut emoji_total,
            );
        }
        for (txt, _w) in bundle.custom_phrases_iter(raw_lower) {
            let is_en = !has_cjk(txt) && txt.chars().any(|c| c.is_ascii_alphabetic());
            let out_txt = if is_en && space_armed && !txt.starts_with(' ') {
                format!(" {txt}")
            } else if apply_hk && has_cjk(txt) {
                bundle.convert_hk_display(txt)
            } else {
                txt.to_string()
            };
            Self::push_with_emoji(
                bundle,
                emoji_enabled,
                raw_len,
                &mut out,
                &mut seen,
                InternalCand {
                    text: out_txt,
                    comment: String::new(),
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
                    is_english: is_en,
                    is_emoji: false,
                    is_prediction: false,
                },
                &mut real_idx,
                &mut emoji_total,
            );
        }

        let (en_exact, en_comp) = lookup_english(bundle, raw, 6, 8);

        // Prioritize exact English when user typed uppercase OR just committed an English word within TTL
        let mut en_exact_emitted = false;
        if (has_upper || space_armed) && !en_exact.is_empty() {
            for em in &en_exact {
                let out_txt = if space_armed && !em.text.starts_with(' ') {
                    format!(" {}", em.text)
                } else {
                    em.text.clone()
                };
                Self::push_with_emoji(
                    bundle,
                    emoji_enabled,
                    raw_len,
                    &mut out,
                    &mut seen,
                    InternalCand {
                        text: out_txt,
                        comment: String::new(),
                        learn_code: Arc::clone(&empty_arc),
                        preedit: Arc::clone(&raw_arc),
                        consumed_len: raw_len,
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
        let prev_cjk: Option<&str> = self
            .apps
            .get(&self.current_app)
            .or_else(|| self.apps.get("default"))
            .and_then(|s| {
                if !s.last_commit_is_punct && !s.last_commit.is_empty() && has_cjk(&s.last_commit) {
                    Some(s.last_commit.as_str())
                } else {
                    None
                }
            });
        let cant_matches = lookup_cantonese_cached(
            bundle,
            userdb,
            raw,
            prev_cjk,
            now,
            &mut self.seg_cache,
        );
        let mut cn_strong = Vec::with_capacity(cant_matches.len().min(32));
        let mut cn_comp_pool: Vec<(u64, InternalCand)> = Vec::new();
        let mut cn_top_comp = Vec::new();
        let mut cn_demoted = Vec::new();
        let mut cn_partial = Vec::new();
        let mut demoted_comp_count = 0usize;
        for m in cant_matches {
            let disp = if apply_hk {
                let cow = if m.code.as_ref() == "daam" || raw_lower == "daam" {
                    bundle.convert_hk_variants_cow(m.text.as_ref())
                } else {
                    bundle.convert_hk_display_cow(m.text.as_ref())
                };
                match cow {
                    Cow::Borrowed(_) => m.text.into_owned(),
                    Cow::Owned(s) => s,
                }
            } else {
                m.text.into_owned()
            };
            let score = m.score;
            let disp_chars_and_syls = if m.kind == CantMatchKind::Completion {
                (disp.chars().count(), m.preedit.split_whitespace().count())
            } else {
                (0, 0)
            };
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
                    let (disp_chars, preedit_syls) = disp_chars_and_syls;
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
        cn_comp_pool.sort_by_key(|a| std::cmp::Reverse(a.0));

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
                    learn_code: Arc::from("gam"),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                },
            );
        }

        // 7. 2-letter HK place shortcuts (inserted after top 2 real Cantonese words!)
        let mut hk_place_cands: Vec<InternalCand> = Vec::new();
        for (txt, _w) in bundle.hk_places_iter(raw_lower) {
            let disp = if apply_hk {
                bundle.convert_hk_display(txt)
            } else {
                txt.to_string()
            };
            hk_place_cands.push(InternalCand {
                text: disp,
                comment: String::new(),
                learn_code: Arc::clone(&empty_arc),
                preedit: Arc::clone(&raw_arc),
                consumed_len: raw_len,
                is_english: false,
                is_emoji: false,
                is_prediction: false,
            });
        }

        // Emit top real Cantonese + hk_places after #2
        let mut place_inserted = false;
        let mut cn_real_count = 0usize;
        for ic in cn_real {
            Self::push_with_emoji(
                bundle,
                emoji_enabled,
                raw_len,
                &mut out,
                &mut seen,
                ic,
                &mut real_idx,
                &mut emoji_total,
            );
            cn_real_count += 1;
            if cn_real_count == 2 && !hk_place_cands.is_empty() && !place_inserted {
                for p in &hk_place_cands {
                    Self::push_with_emoji(
                        bundle,
                        emoji_enabled,
                        raw_len,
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
                Self::push_with_emoji(
                    bundle,
                    emoji_enabled,
                    raw_len,
                    &mut out,
                    &mut seen,
                    p,
                    &mut real_idx,
                    &mut emoji_total,
                );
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
                    em.text
                };
                Self::push_with_emoji(
                    bundle,
                    emoji_enabled,
                    raw_len,
                    &mut out,
                    &mut seen,
                    InternalCand {
                        text: out_txt,
                        comment: String::new(),
                        learn_code: Arc::clone(&empty_arc),
                        preedit: Arc::clone(&raw_arc),
                        consumed_len: raw_len,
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
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
                    is_english: false,
                    is_emoji: false,
                    is_prediction: false,
                });
            }
        }

        // 10. Top high-frequency short completions (e.g. `唔好意思` on `mhou`)
        for ic in cn_top_comp {
            Self::push_with_emoji(
                bundle,
                emoji_enabled,
                raw_len,
                &mut out,
                &mut seen,
                ic,
                &mut real_idx,
                &mut emoji_total,
            );
        }

        // 11. Partial-prefix Cantonese selection right on page 1 for Cantonese inputs
        let defer_partial = has_en_exact && !had_cn_real;
        if !defer_partial {
            for ic in cn_partial.drain(..) {
                Self::push_with_emoji(
                    bundle,
                    emoji_enabled,
                    raw_len,
                    &mut out,
                    &mut seen,
                    ic,
                    &mut real_idx,
                    &mut emoji_total,
                );
            }
        }

        // 12. Demoted sentences, noisy completions & fuzzy-ee multi-syllable Cantonese
        for ic in cn_demoted {
            Self::push_with_emoji(
                bundle,
                emoji_enabled,
                raw_len,
                &mut out,
                &mut seen,
                ic,
                &mut real_idx,
                &mut emoji_total,
            );
        }

        // 13. English prefix completions
        for em in en_comp {
            let out_txt = if space_armed && !em.text.starts_with(' ') {
                format!(" {}", em.text)
            } else {
                em.text
            };
            Self::push_with_emoji(
                bundle,
                emoji_enabled,
                raw_len,
                &mut out,
                &mut seen,
                InternalCand {
                    text: out_txt,
                    comment: String::new(),
                    learn_code: Arc::clone(&empty_arc),
                    preedit: Arc::clone(&raw_arc),
                    consumed_len: raw_len,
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
            Self::push_with_emoji(
                bundle,
                emoji_enabled,
                raw_len,
                &mut out,
                &mut seen,
                ic,
                &mut real_idx,
                &mut emoji_total,
            );
        }

        self.candidates = out;
    }

    fn map_chinese_punct(&mut self, c: char) -> Option<String> {
        if !self.config.full_width_punct {
            return None;
        }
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
            '<' => "《",
            '>' => "》",
            '~' => "～",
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
/// Always returns UTF-16 code units across all branches.
fn map_raw_cursor_to_preedit(raw: &str, raw_cursor: usize, preedit: &str) -> usize {
    if raw_cursor == 0 {
        return 0;
    }
    let mut clamped = raw_cursor.min(raw.len());
    while clamped > 0 && !raw.is_char_boundary(clamped) {
        clamped -= 1;
    }
    if preedit == raw {
        return raw[..clamped].encode_utf16().count();
    }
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
            | '<'
            | '>'
            | '~'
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

fn is_numeric_punct_key(c: char) -> bool {
    matches!(c, '.' | ':' | ',')
}

fn is_composition_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '=' || c == '/'
}

fn is_calc_body_char(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '+' | '-' | '*' | '/' | '^' | '(' | ')' | '.' | '%' | ' ')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_engine() -> Engine {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let bundle = CompiledBundle::load_from_file(&manifest.join("../../data/jyutime.dat"))
            .expect("load jyutime.dat");
        Engine::new(Arc::new(bundle), Config::default(), UserDb::in_memory())
    }

    fn type_seq_output(eng: &mut Engine, seq: &str) -> String {
        let mut out = String::new();
        for ch in seq.chars() {
            let ev = KeyEvent::char(ch);
            let will_consume = eng.would_consume_key(&ev);
            let resp = eng.process_key(ev);
            assert_eq!(
                will_consume, resp.handled,
                "would_consume_key mismatch for {ch:?} in {seq:?}"
            );
            if let Some(t) = resp.commit_text {
                out.push_str(&t);
            } else if !resp.handled {
                out.push(ch);
            }
        }
        out
    }

    #[test]
    fn smart_numeric_punctuation_stays_ascii() {
        let mut eng = test_engine();
        eng.set_clock_for_test(Some(1000));
        assert_eq!(type_seq_output(&mut eng, "3.14"), "3.14");
        eng.reset();
        assert_eq!(type_seq_output(&mut eng, "12:30"), "12:30");
        eng.reset();
        assert_eq!(type_seq_output(&mut eng, "1,000"), "1,000");
        eng.reset();
        assert_eq!(type_seq_output(&mut eng, "1,000.50"), "1,000.50");

        // BackSpace or Space breaks numeric arming so `.` returns to full-width `。`
        eng.reset();
        eng.process_key(KeyEvent::char('3'));
        eng.process_key(KeyEvent::key(KeyCode::BackSpace));
        assert_eq!(
            eng.process_key(KeyEvent::char('.')).commit_text.as_deref(),
            Some("。")
        );
        eng.reset();
        eng.process_key(KeyEvent::char('3'));
        eng.process_key(KeyEvent::key(KeyCode::Space));
        assert_eq!(
            eng.process_key(KeyEvent::char('.')).commit_text.as_deref(),
            Some("。")
        );
    }

    #[test]
    fn self_healing_correction_demotes_mistake_and_boosts_fix() {
        let mut eng = test_engine();
        eng.config.emoji_enabled = false;
        eng.set_clock_for_test(Some(2000));
        // Type `mgoi`, pick a wrong non-emoji candidate mistakenly
        for ch in "mgoi".chars() {
            eng.process_key(KeyEvent::char(ch));
        }
        let wrong_pos = eng
            .state()
            .page_candidates
            .iter()
            .enumerate()
            .find(|(i, c)| *i > 0 && !c.is_emoji)
            .map(|(i, _)| i)
            .expect("need a second non-emoji candidate on mgoi");
        let wrong = eng.state().page_candidates[wrong_pos].text.clone();
        let right = eng.state().page_candidates[0].text.clone();
        let wrong_code = eng.candidates[wrong_pos].learn_code.to_string();
        assert_ne!(wrong, right);
        assert!(!wrong_code.is_empty());
        let r1 = eng.process_key(KeyEvent::char(char::from_digit((wrong_pos + 1) as u32, 10).unwrap()));
        assert_eq!(r1.commit_text.as_deref(), Some(wrong.as_str()));
        assert!(eng.userdb.boost(&wrong_code, &wrong, 2000) > 0);

        // User immediately hits BackSpace (dismissing prediction menu) and retypes `mgoi`, picks `right`
        eng.set_clock_for_test(Some(2002));
        let bs = eng.process_key(KeyEvent::key(KeyCode::BackSpace));
        assert!(!bs.handled);
        for ch in "mgoi".chars() {
            eng.process_key(KeyEvent::char(ch));
        }
        let right_idx = eng
            .state()
            .page_candidates
            .iter()
            .position(|c| c.text == right)
            .expect("right candidate missing");
        let right_code = eng.candidates[right_idx].learn_code.to_string();
        eng.process_key(KeyEvent::char(char::from_digit((right_idx + 1) as u32, 10).unwrap()));

        assert_eq!(eng.userdb.boost(&wrong_code, &wrong, 2002), 0);
        assert!(eng.userdb.boost(&right_code, &right, 2002) > 0);
        assert_eq!(eng.userdb.entries[&format!("{right_code}\t{right}")].count, 2);
    }

    #[test]
    fn auto_phrase_discovery_across_partial_commits() {
        let mut eng = test_engine();
        eng.config.emoji_enabled = false;
        eng.set_clock_for_test(Some(3000));
        for ch in "ngoseungheuisikfaan".chars() {
            eng.process_key(KeyEvent::char(ch));
        }
        let (partial_pos, part_code, part_text) = eng
            .candidates
            .iter()
            .enumerate()
            .find(|(_, c)| {
                !c.is_emoji
                    && !c.learn_code.is_empty()
                    && c.consumed_len > 0
                    && c.consumed_len < eng.input.len()
            })
            .map(|(i, c)| (i, c.learn_code.to_string(), c.text.clone()))
            .expect("expected at least one partial candidate on ngoseungheuisikfaan");
        let r1 = eng.process_key(KeyEvent::char(char::from_digit((partial_pos + 1) as u32, 10).unwrap()));
        assert_eq!(r1.commit_text.as_deref(), Some(part_text.as_str()));
        assert!(!eng.input.is_empty(), "partial commit should keep remaining input");

        // Commit the rest of the composition
        let rest_code = eng.candidates[0].learn_code.to_string();
        let rest_text = eng.candidates[0].text.clone();
        let r2 = eng.process_key(KeyEvent::key(KeyCode::Space));
        assert_eq!(r2.commit_text.as_deref(), Some(rest_text.as_str()));

        let combined_code = format!("{part_code} {rest_code}");
        let combined_text = format!("{part_text}{rest_text}");
        assert!(
            eng.userdb.boost(&combined_code, &combined_text, 3000) > 0,
            "expected auto-discovered phrase ({combined_code:?} -> {combined_text:?}) in userdb"
        );
    }

    #[test]
    fn map_raw_cursor_to_preedit_returns_utf16_in_all_branches() {
        assert_eq!(map_raw_cursor_to_preedit("mgoi", 0, "m goi"), 0);
        assert_eq!(map_raw_cursor_to_preedit("mgoi", 2, "m goi"), 3);
        assert_eq!(map_raw_cursor_to_preedit("mgoi", 2, "mgoi"), 2);
        // Non-BMP emoji: 4 UTF-8 bytes, 2 UTF-16 code units
        let emoji_raw = "a😀b";
        assert_eq!(map_raw_cursor_to_preedit(emoji_raw, 5, emoji_raw), 3);
        assert_eq!(map_raw_cursor_to_preedit(emoji_raw, 6, emoji_raw), 4);
        assert_eq!(map_raw_cursor_to_preedit("a😀b", 5, "a 😀 b"), 4);
        // CJK char: 3 UTF-8 bytes, 1 UTF-16 code unit
        let cjk_raw = "你好";
        assert_eq!(map_raw_cursor_to_preedit(cjk_raw, 3, cjk_raw), 1);
        assert_eq!(map_raw_cursor_to_preedit(cjk_raw, 6, cjk_raw), 2);
        // Mid-char byte offset clamps safely to previous boundary
        assert_eq!(map_raw_cursor_to_preedit(emoji_raw, 3, emoji_raw), 1);
    }
}
