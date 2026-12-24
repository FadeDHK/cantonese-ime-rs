//! View model and background tasks for JyutIME Windows Settings.

use chrono::{DateTime, Local, TimeZone};
use ime_core::gdrive::{self, GDriveStatus, SyncIoOutcome};
use ime_core::{AppOption, Config, CustomWordEntry, CustomWords, UserDb};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Sync,
    CustomWords,
    Apps,
}

impl Section {
    pub const ALL: &'static [Section] = &[
        Section::General,
        Section::Sync,
        Section::CustomWords,
        Section::Apps,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::General => "一般與外觀",
            Section::Sync => "雲端同步",
            Section::CustomWords => "自訂詞條",
            Section::Apps => "預設英文程式",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Section::General => "⚙",
            Section::Sync => "☁",
            Section::CustomWords => "＋",
            Section::Apps => "▦",
        }
    }
}

pub enum BgEvent {
    LoginDone(Result<GDriveStatus, String>),
    SyncDone(Result<SyncIoOutcome, String>),
}

pub struct SettingsModel {
    pub user_dir: PathBuf,
    pub selected: Section,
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
    last_disk_poll: Instant,
    last_sync_file_mtime: Option<SystemTime>,
    last_status_file_mtime: Option<SystemTime>,
    last_config_mtime: Option<SystemTime>,
    rx: Option<Receiver<BgEvent>>,
}

impl SettingsModel {
    pub fn new() -> Self {
        let user_dir = get_user_dir();
        let _ = fs::create_dir_all(&user_dir);
        let config = Config::load_or_default(&user_dir.join("config.json"));
        let custom_words = CustomWords::load_or_create(user_dir.join("custom_words.json"));
        let userdb = UserDb::load_or_create(user_dir.join("userdb.json"));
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
            selected: Section::General,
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
            last_disk_poll: Instant::now(),
            last_sync_file_mtime,
            last_status_file_mtime,
            last_config_mtime,
            rx: None,
        }
    }

    pub fn poll_bg(&mut self) {
        if let Some(ref rx) = self.rx {
            if let Ok(evt) = rx.try_recv() {
                self.rx = None;
                self.is_busy = false;
                match evt {
                    BgEvent::LoginDone(res) => match res {
                        Ok(st) => {
                            self.gdrive_status = st;
                            self.status_message = "已成功登入 Google Drive，正在準備同步…".to_string();
                            self.sync_now();
                        }
                        Err(e) => {
                            self.status_message = format!("登入失敗：{e}");
                        }
                    },
                    BgEvent::SyncDone(res) => match res {
                        Ok(outcome) => {
                            self.userdb = UserDb::load_or_create(self.user_dir.join("userdb.json"));
                            self.custom_words =
                                CustomWords::load_or_create(self.user_dir.join("custom_words.json"));
                            self.config = Config::load_or_default(&self.user_dir.join("config.json"));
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
                            self.status_message = outcome.summary.message;
                        }
                        Err(e) => {
                            self.status_message = format!("同步失敗：{e}");
                        }
                    },
                }
            }
        }
        self.poll_external_sync();
    }

    fn poll_external_sync(&mut self) {
        if self.is_busy || self.last_disk_poll.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_disk_poll = Instant::now();

        let sync_mt = file_mtime(&self.user_dir.join("last_sync.txt"));
        if sync_mt != self.last_sync_file_mtime {
            self.last_sync_file_mtime = sync_mt;
            self.last_sync_epoch = gdrive::read_last_sync(&self.user_dir);
            self.userdb = UserDb::load_or_create(self.user_dir.join("userdb.json"));
            self.custom_words = CustomWords::load_or_create(self.user_dir.join("custom_words.json"));
            self.gdrive_status = gdrive::status(&self.user_dir);
            let cfg_mt = file_mtime(&self.user_dir.join("config.json"));
            if cfg_mt != self.last_config_mtime {
                self.last_config_mtime = cfg_mt;
                self.config = Config::load_or_default(&self.user_dir.join("config.json"));
                self.gdrive_client_id = self.config.gdrive_client_id.clone().unwrap_or_default();
                self.gdrive_client_secret =
                    self.config.gdrive_client_secret.clone().unwrap_or_default();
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
        let cid = self.gdrive_client_id.trim();
        let csec = self.gdrive_client_secret.trim();
        self.config.gdrive_client_id = if cid.is_empty() { None } else { Some(cid.to_string()) };
        self.config.gdrive_client_secret = if csec.is_empty() { None } else { Some(csec.to_string()) };
        self.config.updated_at = now_epoch();
        let path = self.user_dir.join("config.json");
        if let Err(e) = self.config.save_to(&path) {
            self.status_message = e;
        } else {
            self.last_config_mtime = file_mtime(&path);
        }
    }

    pub fn clear_learning_history(&mut self) {
        self.userdb.clear_all();
        let _ = self.userdb.flush();
        self.status_message = "已清除本機學習紀錄。".to_string();
    }

    pub fn login_google_drive(&mut self) {
        if self.is_busy {
            return;
        }
        self.save_config();
        let Some(cid) = gdrive::effective_client_id(self.config.gdrive_client_id.as_deref()) else {
            self.show_advanced_oauth = true;
            self.status_message = "尚未內建 Google OAuth Client ID，請先展開進階設定填寫。".to_string();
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
            let _ = tx.send(BgEvent::SyncDone(res));
        });
    }

    pub fn choose_sync_folder(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("選擇備用本機同步資料夾")
            .pick_folder()
        {
            self.config.sync_dir = Some(folder);
            self.save_config();
            self.status_message = "已更新備用同步資料夾。".to_string();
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
            let _ = std::process::Command::new("taskkill")
                .args(["/F", "/IM", "ctfmon.exe"])
                .output();
            let _ = std::process::Command::new(r"C:\Windows\System32\ctfmon.exe").spawn();
        }
        self.status_message = "已重新部署！全部程式已熱重載詞庫與設定（無需登出）。".to_string();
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
            self.word_status_message = "請同時填寫編碼及詞語。".to_string();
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
        self.new_word_code.clear();
        self.new_word_text.clear();
        self.word_status_message = if was_edit {
            format!("已更新：{code} → {text}")
        } else {
            format!("已新增：{code} → {text}")
        };
    }

    pub fn remove_custom_word(&mut self, code: &str, text: &str) {
        self.custom_words.remove(code, text, now_epoch());
        let _ = self.custom_words.save_to_self();
        self.word_status_message = format!("已刪除：{code} → {text}");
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
                self.word_status_message = format!("已匯出 {} 筆自訂詞條。", lines.len());
            }
            Err(e) => {
                self.word_status_message = format!("匯出失敗：{e}");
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
            self.word_status_message = "讀取檔案失敗。".to_string();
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
        self.word_status_message = format!("已匯入 {added} 筆自訂詞條。");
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
        self.config
            .app_options
            .insert(key, AppOption { ascii_mode: true });
        self.new_app_id.clear();
        self.save_config();
    }

    pub fn remove_app(&mut self, id: &str) {
        self.config.app_options.remove(id);
        self.save_config();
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
