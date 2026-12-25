//! View model and background tasks for JyutIME Windows Settings.

use crate::theme::{icons, IconGlyph, ToastKind, ToastNotification};
use chrono::{DateTime, Local, TimeZone};
use ime_core::config::{normalize_candidate_density, normalize_candidate_theme};
use ime_core::gdrive::{self, GDriveStatus, SyncIoOutcome};
use ime_core::update_check::{self, UpdateInfo};
use ime_core::userdb::UserDbRow;
use ime_core::{AppOption, Config, CustomWordEntry, CustomWords, UserDb};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Typing,
    Sync,
    CustomWords,
    UserDb,
    Apps,
}

impl Section {
    pub const ALL: &'static [Section] = &[
        Section::Appearance,
        Section::Typing,
        Section::Sync,
        Section::CustomWords,
        Section::UserDb,
        Section::Apps,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Appearance => "外觀與主題",
            Section::Typing => "輸入與智能",
            Section::Sync => "雲端同步",
            Section::CustomWords => "自訂詞條",
            Section::UserDb => "學習詞庫",
            Section::Apps => "預設英文程式",
        }
    }

    pub fn icon(self) -> IconGlyph {
        match self {
            Section::Appearance => icons::APPEARANCE,
            Section::Typing => icons::TYPING,
            Section::Sync => icons::SYNC,
            Section::CustomWords => icons::CUSTOM_WORDS,
            Section::UserDb => icons::USER_DB,
            Section::Apps => icons::APPS,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PreviewBackdrop {
    Dark,
    Light,
    Wallpaper,
}

pub enum BgEvent {
    LoginDone(Result<GDriveStatus, String>),
    SyncDone(Box<Result<SyncIoOutcome, String>>),
    UpdateChecked(Result<UpdateInfo, String>),
}

pub struct CachedUserDbRow {
    pub raw_key: String,
    pub code: String,
    pub text: String,
    pub label: String,
    pub count_label: String,
    pub is_bigram: bool,
}

pub struct CachedAppRow {
    pub id: String,
    pub display_name: String,
    pub is_win: bool,
}

pub struct SettingsModel {
    pub user_dir: PathBuf,
    pub selected: Section,
    pub preview_backdrop: PreviewBackdrop,
    pub config: Config,
    pub custom_words: CustomWords,
    pub userdb: UserDb,
    pub gdrive_status: GDriveStatus,
    pub last_sync_epoch: Option<i64>,
    pub status_message: String,
    pub word_status_message: String,
    pub show_clear_confirm: bool,
    pub show_advanced_oauth: bool,
    pub gdrive_client_id: String,
    pub gdrive_client_secret: String,
    pub is_busy: bool,
    pub word_search: String,
    pub new_word_code: String,
    pub new_word_text: String,
    pub editing_original: Option<(String, String)>,
    pub app_search: String,
    pub new_app_id: String,
    pub running_apps_cache: Vec<String>,
    pub show_running_picker: bool,
    pub userdb_search: String,
    pub userdb_filter: u8, // 0=all, 1=phrases, 2=bigrams
    pub userdb_status: String,
    pub sandbox_text: String,
    pub update_info: Option<UpdateInfo>,
    pub update_status: String,
    pub checking_update: bool,
    pub toast: Option<ToastNotification>,
    last_disk_poll: Instant,
    last_sync_file_mtime: Option<SystemTime>,
    last_status_file_mtime: Option<SystemTime>,
    last_config_mtime: Option<SystemTime>,
    rx: Option<Receiver<BgEvent>>,
    cached_userdb_stats: (usize, usize),
    userdb_cache_valid: bool,
    userdb_cache_query: String,
    userdb_cache_filter: u8,
    userdb_cache: Vec<CachedUserDbRow>,
    custom_words_cache_valid: bool,
    custom_words_cache_query: String,
    custom_words_cache: Vec<CustomWordEntry>,
    apps_cache_valid: bool,
    apps_cache_query: String,
    apps_cache: Vec<CachedAppRow>,
}

impl SettingsModel {
    pub fn new() -> Self {
        let user_dir = get_user_dir();
        let _ = fs::create_dir_all(&user_dir);
        let mut config = Config::load_or_default(&user_dir.join("config.json"));
        config.candidate_theme = normalize_candidate_theme(&config.candidate_theme);
        config.candidate_density = normalize_candidate_density(&config.candidate_density);
        let custom_words = CustomWords::load_or_create(user_dir.join("custom_words.json"));
        let userdb = UserDb::load_or_create(user_dir.join("userdb.json"));
        let cached_userdb_stats = userdb.stats();
        let gdrive_status = gdrive::status(&user_dir);
        let last_sync_epoch = gdrive::read_last_sync(&user_dir);
        let status_message = gdrive::read_sync_status(&user_dir).unwrap_or_default();
        let last_sync_file_mtime = file_mtime(&user_dir.join("last_sync.txt"));
        let last_status_file_mtime = file_mtime(&user_dir.join("sync_status.txt"));
        let last_config_mtime = file_mtime(&user_dir.join("config.json"));
        let gdrive_client_id = config.gdrive_client_id.clone().unwrap_or_default();
        let gdrive_client_secret = config.gdrive_client_secret.clone().unwrap_or_default();
        Self {
            user_dir,
            selected: Section::Appearance,
            preview_backdrop: PreviewBackdrop::Wallpaper,
            config,
            custom_words,
            userdb,
            gdrive_status,
            last_sync_epoch,
            status_message,
            word_status_message: String::new(),
            show_clear_confirm: false,
            show_advanced_oauth: false,
            gdrive_client_id,
            gdrive_client_secret,
            is_busy: false,
            word_search: String::new(),
            new_word_code: String::new(),
            new_word_text: String::new(),
            editing_original: None,
            app_search: String::new(),
            new_app_id: String::new(),
            running_apps_cache: Vec::new(),
            show_running_picker: false,
            userdb_search: String::new(),
            userdb_filter: 0,
            userdb_status: String::new(),
            sandbox_text: String::new(),
            update_info: None,
            update_status: String::new(),
            checking_update: false,
            toast: None,
            last_disk_poll: Instant::now(),
            last_sync_file_mtime,
            last_status_file_mtime,
            last_config_mtime,
            rx: None,
            cached_userdb_stats,
            userdb_cache_valid: false,
            userdb_cache_query: String::new(),
            userdb_cache_filter: 0,
            userdb_cache: Vec::new(),
            custom_words_cache_valid: false,
            custom_words_cache_query: String::new(),
            custom_words_cache: Vec::new(),
            apps_cache_valid: false,
            apps_cache_query: String::new(),
            apps_cache: Vec::new(),
        }
    }

    pub fn push_toast(&mut self, msg: impl Into<String>, kind: ToastKind) {
        self.toast = Some(ToastNotification::new(msg, kind));
    }

    pub fn userdb_stats(&self) -> (usize, usize) {
        self.cached_userdb_stats
    }

    pub fn poll_bg(&mut self, poll_interval: Duration, force_disk_poll: bool) {
        if self.toast.as_ref().is_some_and(ToastNotification::is_expired) {
            self.toast = None;
        }
        if let Some(ref rx) = self.rx {
            if let Ok(evt) = rx.try_recv() {
                self.rx = None;
                self.is_busy = false;
                match evt {
                    BgEvent::LoginDone(res) => match res {
                        Ok(st) => {
                            self.gdrive_status = st;
                            self.status_message = "已成功登入 Google Drive，正在準備同步…".to_string();
                            self.push_toast("已登入 Google Drive，正在同步…", ToastKind::Success);
                            self.sync_now();
                        }
                        Err(e) => {
                            let msg = format!("登入失敗：{e}");
                            self.status_message = msg.clone();
                            self.push_toast(msg, ToastKind::Error);
                        }
                    },
                    BgEvent::SyncDone(boxed) => match *boxed {
                        Ok(outcome) => {
                            self.userdb = UserDb::load_or_create(self.user_dir.join("userdb.json"));
                            self.cached_userdb_stats = self.userdb.stats();
                            self.custom_words =
                                CustomWords::load_or_create(self.user_dir.join("custom_words.json"));
                            self.config = Config::load_or_default(&self.user_dir.join("config.json"));
                            self.config.candidate_theme =
                                normalize_candidate_theme(&self.config.candidate_theme);
                            self.config.candidate_density =
                                normalize_candidate_density(&self.config.candidate_density);
                            self.gdrive_client_id =
                                self.config.gdrive_client_id.clone().unwrap_or_default();
                            self.gdrive_client_secret =
                                self.config.gdrive_client_secret.clone().unwrap_or_default();
                            self.last_config_mtime = file_mtime(&self.user_dir.join("config.json"));
                            self.last_sync_epoch = gdrive::read_last_sync(&self.user_dir);
                            self.last_sync_file_mtime =
                                file_mtime(&self.user_dir.join("last_sync.txt"));
                            self.last_status_file_mtime =
                                file_mtime(&self.user_dir.join("sync_status.txt"));
                            self.gdrive_status = gdrive::status(&self.user_dir);
                            self.status_message = outcome.summary.message.clone();
                            self.push_toast(outcome.summary.message, ToastKind::Success);
                            self.userdb_cache_valid = false;
                            self.custom_words_cache_valid = false;
                            self.apps_cache_valid = false;
                        }
                        Err(e) => {
                            let msg = format!("同步失敗：{e}");
                            self.status_message = msg.clone();
                            self.push_toast(msg, ToastKind::Error);
                        }
                    },
                    BgEvent::UpdateChecked(res) => {
                        self.checking_update = false;
                        match res {
                            Ok(info) => {
                                if info.has_update {
                                    let msg = format!(
                                        "發現新版本 v{}（目前 v{}）",
                                        info.latest_version, info.current_version
                                    );
                                    self.update_status = msg.clone();
                                    self.push_toast(msg, ToastKind::Info);
                                } else {
                                    let msg = format!("目前已是最新版本 v{}。", info.current_version);
                                    self.update_status = msg.clone();
                                    self.push_toast(msg, ToastKind::Success);
                                }
                                self.update_info = Some(info);
                            }
                            Err(e) => {
                                self.update_status = e.clone();
                                self.push_toast(e, ToastKind::Error);
                            }
                        }
                    }
                }
            }
        }
        self.poll_external_sync(poll_interval, force_disk_poll);
    }

    fn poll_external_sync(&mut self, poll_interval: Duration, force: bool) {
        if self.is_busy || (!force && self.last_disk_poll.elapsed() < poll_interval) {
            return;
        }
        self.last_disk_poll = Instant::now();

        let sync_mt = file_mtime(&self.user_dir.join("last_sync.txt"));
        if sync_mt != self.last_sync_file_mtime {
            self.last_sync_file_mtime = sync_mt;
            self.last_sync_epoch = gdrive::read_last_sync(&self.user_dir);
            self.userdb = UserDb::load_or_create(self.user_dir.join("userdb.json"));
            self.cached_userdb_stats = self.userdb.stats();
            self.custom_words = CustomWords::load_or_create(self.user_dir.join("custom_words.json"));
            self.gdrive_status = gdrive::status(&self.user_dir);
            self.userdb_cache_valid = false;
            self.custom_words_cache_valid = false;
            let cfg_mt = file_mtime(&self.user_dir.join("config.json"));
            if cfg_mt != self.last_config_mtime {
                self.last_config_mtime = cfg_mt;
                self.config = Config::load_or_default(&self.user_dir.join("config.json"));
                self.config.candidate_theme =
                    normalize_candidate_theme(&self.config.candidate_theme);
                self.config.candidate_density =
                    normalize_candidate_density(&self.config.candidate_density);
                self.gdrive_client_id = self.config.gdrive_client_id.clone().unwrap_or_default();
                self.gdrive_client_secret =
                    self.config.gdrive_client_secret.clone().unwrap_or_default();
                self.apps_cache_valid = false;
            }
        }

        let status_mt = file_mtime(&self.user_dir.join("sync_status.txt"));
        if status_mt != self.last_status_file_mtime {
            self.last_status_file_mtime = status_mt;
            if let Some(msg) = gdrive::read_sync_status(&self.user_dir) {
                self.status_message = msg;
            }
        }
    }

    pub fn save_config(&mut self) {
        self.config.candidate_theme = normalize_candidate_theme(&self.config.candidate_theme);
        self.config.candidate_density = normalize_candidate_density(&self.config.candidate_density);
        let cid = self.gdrive_client_id.trim();
        let csec = self.gdrive_client_secret.trim();
        self.config.gdrive_client_id = if cid.is_empty() { None } else { Some(cid.to_string()) };
        self.config.gdrive_client_secret = if csec.is_empty() { None } else { Some(csec.to_string()) };
        self.config.updated_at = now_epoch();
        let path = self.user_dir.join("config.json");
        if let Err(e) = self.config.save_to(&path) {
            self.status_message = e.clone();
            self.push_toast(e, ToastKind::Error);
        } else {
            self.last_config_mtime = file_mtime(&path);
        }
    }

    pub fn clear_learning_history(&mut self) {
        self.userdb.clear_all();
        let _ = self.userdb.flush();
        self.cached_userdb_stats = self.userdb.stats();
        self.userdb_cache_valid = false;
        self.status_message = "已清除本機學習紀錄。".to_string();
        self.push_toast("已清除本機學習紀錄。", ToastKind::Info);
    }

    pub fn login_google_drive(&mut self) {
        if self.is_busy {
            return;
        }
        self.save_config();
        let Some(cid) = gdrive::effective_client_id(self.config.gdrive_client_id.as_deref()) else {
            self.show_advanced_oauth = true;
            self.status_message = "尚未內建 Google OAuth Client ID，請先展開進階設定填寫。".to_string();
            self.push_toast("請先填寫 Google OAuth Client ID。", ToastKind::Error);
            return;
        };
        let csec = gdrive::effective_client_secret(self.config.gdrive_client_secret.as_deref());
        let dir = self.user_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.is_busy = true;
        self.status_message = "已開啟瀏覽器，請完成 Google Drive 授權…".to_string();
        thread::spawn(move || {
            let res = gdrive::login_with_loopback(&dir, &cid, csec.as_deref())
                .map(|_| gdrive::status(&dir));
            let _ = tx.send(BgEvent::LoginDone(res));
        });
    }

    pub fn logout_google_drive(&mut self) {
        gdrive::logout(&self.user_dir);
        self.gdrive_status = gdrive::status(&self.user_dir);
        self.status_message = "已登出 Google Drive。".to_string();
        self.push_toast("已登出 Google Drive。", ToastKind::Info);
    }

    pub fn sync_now(&mut self) {
        if self.is_busy {
            return;
        }
        self.save_config();
        let dir = self.user_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.is_busy = true;
        self.status_message = "正在背景同步…".to_string();
        thread::spawn(move || {
            let res = gdrive::sync_user_dir_snapshot(&dir);
            let _ = tx.send(BgEvent::SyncDone(Box::new(res)));
        });
    }

    pub fn check_for_updates(&mut self) {
        if self.is_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.is_busy = true;
        self.checking_update = true;
        self.update_status = "正在檢查最新版本…".to_string();
        thread::spawn(move || {
            let res = update_check::check_latest_release(env!("CARGO_PKG_VERSION"));
            let _ = tx.send(BgEvent::UpdateChecked(res));
        });
    }

    pub fn remove_userdb_entry(&mut self, raw_key: &str, label: &str) {
        if self.userdb.remove_key(raw_key) {
            self.cached_userdb_stats = self.userdb.stats();
            self.userdb_cache_valid = false;
            let msg = format!("已刪除學習紀錄：{label}");
            self.userdb_status = msg.clone();
            self.push_toast(msg, ToastKind::Info);
        }
    }

    pub fn cached_userdb_rows(&mut self) -> &[CachedUserDbRow] {
        let q = self.userdb_search.trim();
        let filter = self.userdb_filter;
        if !self.userdb_cache_valid
            || self.userdb_cache_filter != filter
            || self.userdb_cache_query != q
        {
            let filter_bg = match filter {
                1 => Some(false),
                2 => Some(true),
                _ => None,
            };
            let rows: Vec<UserDbRow> = self.userdb.list_entries(q, filter_bg);
            self.userdb_cache = rows
                .into_iter()
                .map(|row| {
                    let label = format!("{} → {}", row.code, row.text);
                    let count_label = format!("{} 次", row.count);
                    CachedUserDbRow {
                        raw_key: row.raw_key,
                        code: row.code,
                        text: row.text,
                        label,
                        count_label,
                        is_bigram: row.is_bigram,
                    }
                })
                .collect();
            self.userdb_cache_query.clear();
            self.userdb_cache_query.push_str(q);
            self.userdb_cache_filter = filter;
            self.userdb_cache_valid = true;
        }
        &self.userdb_cache
    }

    pub fn open_url(url: &str) {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }

    pub fn open_windows_color_settings() {
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.arg("ms-settings:colors");
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let _ = cmd.spawn();
    }

    pub fn choose_sync_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("選擇備用本機同步資料夾")
            .pick_folder()
        {
            self.config.sync_dir = Some(folder);
            self.save_config();
            self.status_message = "已更新備用同步資料夾。".to_string();
            self.push_toast("已更新備用同步資料夾。", ToastKind::Success);
        }
    }

    pub fn open_config_folder(&self) {
        let _ = fs::create_dir_all(&self.user_dir);
        let _ = std::process::Command::new("explorer.exe")
            .arg(&self.user_dir)
            .spawn();
    }

    pub fn redeploy_now(&mut self) {
        self.save_config();
        let _ = self.custom_words.save_to_self();
        let _ = fs::create_dir_all(&self.user_dir);
        let stamp = self.user_dir.join("deploy.stamp");
        let ts = chrono::Utc::now().timestamp_millis();
        let _ = fs::write(stamp, ts.to_string());
        // Refresh Windows TSF host (ctfmon.exe) without requiring Windows logout
        #[cfg(target_os = "windows")]
        {
            let mut kill_cmd = std::process::Command::new("taskkill");
            kill_cmd.args(["/F", "/IM", "ctfmon.exe"]);
            {
                use std::os::windows::process::CommandExt;
                kill_cmd.creation_flags(0x08000000);
            }
            let _ = kill_cmd.output();
            let _ = std::process::Command::new(r"C:\Windows\System32\ctfmon.exe").spawn();
        }
        let msg = "已重新部署！詞庫與設定已熱重載（無需登出）。";
        self.status_message = msg.to_string();
        self.push_toast(msg, ToastKind::Success);
    }

    pub fn last_sync_text(&self) -> String {
        let Some(ts) = self.last_sync_epoch else {
            return "尚未同步".to_string();
        };
        if let Some(dt) = Local.timestamp_opt(ts, 0).single() {
            let d: DateTime<Local> = dt;
            d.format("%Y-%m-%d %H:%M:%S").to_string()
        } else {
            "尚未同步".to_string()
        }
    }

    pub fn cached_custom_words(&mut self) -> &[CustomWordEntry] {
        let q = self.word_search.trim();
        if !self.custom_words_cache_valid || self.custom_words_cache_query != q {
            self.custom_words_cache = self.active_custom_words();
            self.custom_words_cache_query.clear();
            self.custom_words_cache_query.push_str(q);
            self.custom_words_cache_valid = true;
        }
        &self.custom_words_cache
    }

    pub fn active_custom_words(&self) -> Vec<CustomWordEntry> {
        let q = self.word_search.trim().to_lowercase();
        let mut items: Vec<CustomWordEntry> = self
            .custom_words
            .entries
            .iter()
            .filter(|e| !e.deleted)
            .filter(|e| {
                q.is_empty()
                    || e.code.to_lowercase().contains(&q)
                    || e.text.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| a.code.cmp(&b.code).then_with(|| a.text.cmp(&b.text)));
        items
    }

    pub fn begin_edit_word(&mut self, item: &CustomWordEntry) {
        self.editing_original = Some((item.code.clone(), item.text.clone()));
        self.new_word_code = item.code.clone();
        self.new_word_text = item.text.clone();
    }

    pub fn cancel_edit_word(&mut self) {
        self.editing_original = None;
        self.new_word_code.clear();
        self.new_word_text.clear();
    }

    pub fn save_custom_word(&mut self) {
        let code = self.new_word_code.trim().to_lowercase();
        let text = self.new_word_text.trim().to_string();
        if code.is_empty() || text.is_empty() {
            let msg = "請同時填寫編碼及詞語。";
            self.word_status_message = msg.to_string();
            self.push_toast(msg, ToastKind::Error);
            return;
        }
        let now = now_epoch();
        let was_edit = self.editing_original.is_some();
        if let Some((orig_code, orig_text)) = self.editing_original.take() {
            if orig_code != code || orig_text != text {
                self.custom_words.remove(&orig_code, &orig_text, now);
            }
        }
        self.custom_words.upsert(&code, &text, 500_000, now);
        let _ = self.custom_words.save_to_self();
        self.custom_words_cache_valid = false;
        self.new_word_code.clear();
        self.new_word_text.clear();
        let msg = if was_edit {
            format!("已更新：{code} → {text}")
        } else {
            format!("已新增：{code} → {text}")
        };
        self.word_status_message = msg.clone();
        self.push_toast(msg, ToastKind::Success);
    }

    pub fn remove_custom_word(&mut self, code: &str, text: &str) {
        self.custom_words.remove(code, text, now_epoch());
        let _ = self.custom_words.save_to_self();
        self.custom_words_cache_valid = false;
        let msg = format!("已刪除：{code} → {text}");
        self.word_status_message = msg.clone();
        self.push_toast(msg, ToastKind::Info);
    }

    pub fn export_custom_words_tsv(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("匯出自訂詞條 (TSV)")
            .set_file_name("jyutime_custom_words.tsv")
            .add_filter("TSV", &["tsv", "txt"])
            .save_file()
        else {
            return;
        };
        let mut lines = Vec::new();
        for e in self.active_custom_words() {
            lines.push(format!("{}\t{}", e.code, e.text));
        }
        match fs::write(&path, lines.join("\n")) {
            Ok(_) => {
                let msg = format!("已匯出 {} 筆自訂詞條。", lines.len());
                self.word_status_message = msg.clone();
                self.push_toast(msg, ToastKind::Success);
            }
            Err(e) => {
                let msg = format!("匯出失敗：{e}");
                self.word_status_message = msg.clone();
                self.push_toast(msg, ToastKind::Error);
            }
        }
    }

    pub fn import_custom_words_tsv(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("匯入自訂詞條 (TSV)")
            .add_filter("TSV / 文字檔", &["tsv", "txt"])
            .pick_file()
        else {
            return;
        };
        let Ok(content) = fs::read_to_string(&path) else {
            let msg = "讀取檔案失敗。";
            self.word_status_message = msg.to_string();
            self.push_toast(msg, ToastKind::Error);
            return;
        };
        let now = now_epoch();
        let mut added = 0usize;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = trimmed.split('\t').collect();
            if parts.len() >= 2 {
                let code = parts[0].trim();
                let text = parts[1].trim();
                if !code.is_empty() && !text.is_empty() {
                    self.custom_words.upsert(code, text, 500_000, now);
                    added += 1;
                }
            }
        }
        let _ = self.custom_words.save_to_self();
        self.custom_words_cache_valid = false;
        let msg = format!("已匯入 {added} 筆自訂詞條。");
        self.word_status_message = msg.clone();
        self.push_toast(msg, ToastKind::Success);
    }

    pub fn cached_apps(&mut self) -> &[CachedAppRow] {
        let q = self.app_search.trim();
        if !self.apps_cache_valid || self.apps_cache_query != q {
            let ids = self.filtered_app_ids();
            self.apps_cache = ids
                .into_iter()
                .map(|id| {
                    let is_win = id.to_lowercase().ends_with(".exe");
                    let display_name = resolve_app_display_name(&id);
                    CachedAppRow {
                        id,
                        display_name,
                        is_win,
                    }
                })
                .collect();
            self.apps_cache_query.clear();
            self.apps_cache_query.push_str(q);
            self.apps_cache_valid = true;
        }
        &self.apps_cache
    }

    pub fn apps_cache_ref(&self) -> &[CachedAppRow] {
        &self.apps_cache
    }

    pub fn filtered_app_ids(&self) -> Vec<String> {
        let q = self.app_search.trim().to_lowercase();
        let mut keys: Vec<String> = self
            .config
            .app_options
            .keys()
            .filter(|id| {
                if q.is_empty() {
                    return true;
                }
                let name = resolve_app_display_name(id).to_lowercase();
                id.to_lowercase().contains(&q) || name.contains(&q)
            })
            .cloned()
            .collect();
        keys.sort_by(|a, b| {
            let a_win = a.to_lowercase().ends_with(".exe");
            let b_win = b.to_lowercase().ends_with(".exe");
            b_win.cmp(&a_win).then_with(|| a.cmp(b))
        });
        keys
    }

    pub fn add_app(&mut self, raw: &str) {
        let id = raw.trim().to_string();
        if id.is_empty() {
            return;
        }
        let key = if id.to_lowercase().ends_with(".exe") {
            id.to_lowercase()
        } else {
            id
        };
        let display = resolve_app_display_name(&key);
        self.config
            .app_options
            .insert(key, AppOption { ascii_mode: true });
        self.apps_cache_valid = false;
        self.new_app_id.clear();
        self.save_config();
        self.push_toast(format!("已加入預設英文程式：{display}"), ToastKind::Success);
    }

    pub fn remove_app(&mut self, id: &str) {
        self.config.app_options.remove(id);
        self.apps_cache_valid = false;
        self.save_config();
        self.push_toast(format!("已移除：{id}"), ToastKind::Info);
    }

    pub fn refresh_running_apps(&mut self) {
        self.running_apps_cache = list_running_exe_names();
    }
}

pub fn get_user_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("JyutIME"))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn file_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn now_epoch() -> i64 {
    Local::now().timestamp()
}

pub fn resolve_app_display_name(app_id: &str) -> String {
    let lower = app_id.to_lowercase();
    let known = match lower.as_str() {
        "windowsterminal.exe" | "wt.exe" => Some("Windows Terminal"),
        "cmd.exe" => Some("命令提示字元 (CMD)"),
        "powershell.exe" => Some("Windows PowerShell"),
        "pwsh.exe" => Some("PowerShell 7"),
        "code.exe" => Some("Visual Studio Code"),
        "cursor.exe" => Some("Cursor"),
        "wezterm-gui.exe" => Some("WezTerm"),
        "alacritty.exe" => Some("Alacritty"),
        "com.apple.terminal" => Some("Terminal (macOS)"),
        "com.googlecode.iterm2" => Some("iTerm2 (macOS)"),
        "dev.warp.warp-stable" => Some("Warp (macOS)"),
        "com.mitchellh.ghostty" => Some("Ghostty (macOS)"),
        "org.alacritty" => Some("Alacritty (macOS)"),
        "net.kovidgoyal.kitty" => Some("kitty (macOS)"),
        "com.microsoft.vscode" => Some("VS Code (macOS)"),
        "com.todesktop.230313mzl4w4u92" => Some("Cursor (macOS)"),
        "com.apple.dt.xcode" => Some("Xcode (macOS)"),
        "com.apple.spotlight" => Some("Spotlight (macOS)"),
        "com.raycast.macos" => Some("Raycast (macOS)"),
        "com.runningwithcrayons.alfred" => Some("Alfred (macOS)"),
        "org.vim.macvim" => Some("MacVim (macOS)"),
        _ => None,
    };
    if let Some(n) = known {
        return n.to_string();
    }
    if let Some(stripped) = app_id.strip_suffix(".exe").or_else(|| app_id.strip_suffix(".EXE")) {
        return stripped.to_string();
    }
    app_id.split('.').next_back().unwrap_or(app_id).to_string()
}

#[cfg(target_os = "windows")]
fn list_running_exe_names() -> Vec<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    let mut set = BTreeSet::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                if name.ends_with(".exe")
                    && !matches!(
                        name.as_str(),
                        "system" | "svchost.exe" | "csrss.exe" | "smss.exe" | "wininit.exe" | "services.exe" | "lsass.exe" | "conhost.exe"
                    )
                {
                    set.insert(name);
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    set.into_iter().collect()
}

#[cfg(not(target_os = "windows"))]
fn list_running_exe_names() -> Vec<String> {
    Vec::new()
}
