//! Cross-platform user configuration (`config.json`) shared by macOS and Windows.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppOption {
    #[serde(default)]
    pub ascii_mode: bool,
}

/// Subset of user preferences synced across devices via Google Drive or `sync_dir`.
/// Local-only fields (`device_id`, `sync_dir`, OAuth credentials) are intentionally excluded.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncedPrefs {
    pub page_size: usize,
    pub emoji_enabled: bool,
    pub prediction_enabled: bool,
    pub hk_variants_enabled: bool,
    pub shift_switch: bool,
    pub auto_space_ttl_secs: i64,
    #[serde(default = "default_candidate_layout")]
    pub candidate_layout: String,
    #[serde(default = "default_font_size")]
    pub font_size: u16,
    pub app_options: BTreeMap<String, AppOption>,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_page_size")]
    pub page_size: usize,
    #[serde(default = "default_true")]
    pub emoji_enabled: bool,
    #[serde(default = "default_true")]
    pub prediction_enabled: bool,
    #[serde(default = "default_true")]
    pub hk_variants_enabled: bool,
    #[serde(default = "default_true")]
    pub shift_switch: bool,
    #[serde(default = "default_ttl")]
    pub auto_space_ttl_secs: i64,
    #[serde(default = "default_candidate_layout")]
    pub candidate_layout: String,
    #[serde(default = "default_font_size")]
    pub font_size: u16,
    #[serde(default)]
    pub sync_dir: Option<PathBuf>,
    #[serde(default = "default_device_id")]
    pub device_id: String,
    #[serde(default = "default_true")]
    pub auto_sync_enabled: bool,
    #[serde(default = "default_auto_sync_interval")]
    pub auto_sync_interval_secs: u64,
    #[serde(default)]
    pub gdrive_client_id: Option<String>,
    #[serde(default)]
    pub gdrive_client_secret: Option<String>,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default = "default_app_options")]
    pub app_options: BTreeMap<String, AppOption>,
}

fn default_page_size() -> usize {
    8
}
fn default_true() -> bool {
    true
}
fn default_ttl() -> i64 {
    10
}
fn default_candidate_layout() -> String {
    "horizontal".to_string()
}
fn default_font_size() -> u16 {
    16
}
fn normalize_layout(layout: &str) -> String {
    if layout == "vertical" {
        "vertical".to_string()
    } else {
        "horizontal".to_string()
    }
}
fn default_auto_sync_interval() -> u64 {
    300
}
fn default_device_id() -> String {
    if cfg!(target_os = "macos") {
        "mac-main".to_string()
    } else if cfg!(target_os = "windows") {
        "win-pc".to_string()
    } else {
        "desktop".to_string()
    }
}

fn default_app_options() -> BTreeMap<String, AppOption> {
    let mut m = BTreeMap::new();
    for app in [
        // macOS terminals, IDEs, launchers
        "com.apple.Terminal",
        "com.googlecode.iterm2",
        "dev.warp.Warp-Stable",
        "com.mitchellh.ghostty",
        "org.alacritty",
        "net.kovidgoyal.kitty",
        "com.microsoft.VSCode",
        "com.todesktop.230313mzl4w4u92", // Cursor
        "com.apple.dt.Xcode",
        "com.apple.Spotlight",
        "com.raycast.macos",
        "com.runningwithcrayons.Alfred",
        "org.vim.MacVim",
        // Windows terminals, IDEs (lowercased exe names)
        "windowsterminal.exe",
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "code.exe",
        "cursor.exe",
        "wezterm-gui.exe",
        "alacritty.exe",
        "wt.exe",
    ] {
        m.insert(app.to_string(), AppOption { ascii_mode: true });
    }
    m
}

impl Default for Config {
    fn default() -> Self {
        Self {
            page_size: default_page_size(),
            emoji_enabled: true,
            prediction_enabled: true,
            hk_variants_enabled: true,
            shift_switch: true,
            auto_space_ttl_secs: default_ttl(),
            candidate_layout: default_candidate_layout(),
            font_size: default_font_size(),
            sync_dir: None,
            device_id: default_device_id(),
            auto_sync_enabled: true,
            auto_sync_interval_secs: default_auto_sync_interval(),
            gdrive_client_id: None,
            gdrive_client_secret: None,
            updated_at: 0,
            app_options: default_app_options(),
        }
    }
}

impl Config {
    pub fn load_or_default(path: &Path) -> Self {
        if path.is_file() {
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(cfg) = serde_json::from_str::<Config>(&raw) {
                    return cfg;
                }
            }
        }
        Self::default()
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("建立設定目錄失敗：{e}"))?;
        }
        let s = serde_json::to_string_pretty(self).map_err(|e| format!("序列化設定失敗：{e}"))?;
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp, s).map_err(|e| format!("寫入設定失敗：{e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("更新設定失敗：{e}"))
    }

    pub fn to_synced_prefs(&self) -> SyncedPrefs {
        SyncedPrefs {
            page_size: self.page_size,
            emoji_enabled: self.emoji_enabled,
            prediction_enabled: self.prediction_enabled,
            hk_variants_enabled: self.hk_variants_enabled,
            shift_switch: self.shift_switch,
            auto_space_ttl_secs: self.auto_space_ttl_secs,
            candidate_layout: normalize_layout(&self.candidate_layout),
            font_size: self.font_size.clamp(13, 24),
            app_options: self.app_options.clone(),
            updated_at: self.updated_at,
        }
    }

    /// Apply synced preferences if remote timestamp is newer than local.
    pub fn apply_synced_prefs(&mut self, remote: &SyncedPrefs) -> bool {
        if remote.updated_at <= self.updated_at {
            return false;
        }
        self.page_size = remote.page_size.clamp(5, 8);
        self.emoji_enabled = remote.emoji_enabled;
        self.prediction_enabled = remote.prediction_enabled;
        self.hk_variants_enabled = remote.hk_variants_enabled;
        self.shift_switch = remote.shift_switch;
        self.auto_space_ttl_secs = remote.auto_space_ttl_secs.clamp(3, 30);
        self.candidate_layout = normalize_layout(&remote.candidate_layout);
        self.font_size = remote.font_size.clamp(13, 24);
        self.app_options = remote.app_options.clone();
        self.updated_at = remote.updated_at;
        true
    }

    pub fn default_ascii_for_app(&self, app_id: &str) -> bool {
        if let Some(opt) = self.app_options.get(app_id) {
            return opt.ascii_mode;
        }
        let lower = app_id.to_lowercase();
        self.app_options
            .get(&lower)
            .map(|o| o.ascii_mode)
            .unwrap_or(false)
    }
}
