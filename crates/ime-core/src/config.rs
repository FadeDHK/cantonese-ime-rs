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
    #[serde(default = "default_candidate_theme")]
    pub candidate_theme: String,
    #[serde(default = "default_candidate_density")]
    pub candidate_density: String,
    #[serde(default = "default_font_size")]
    pub font_size: u16,
    #[serde(default = "default_true")]
    pub full_width_punct: bool,
    #[serde(default)]
    pub simplified_chinese: bool,
    #[serde(default)]
    pub show_jyutping_hint: bool,
    #[serde(default)]
    pub caps_lock_switch: bool,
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
    #[serde(default = "default_candidate_theme")]
    pub candidate_theme: String,
    #[serde(default = "default_candidate_density")]
    pub candidate_density: String,
    #[serde(default = "default_font_size")]
    pub font_size: u16,
    #[serde(default = "default_true")]
    pub full_width_punct: bool,
    #[serde(default)]
    pub simplified_chinese: bool,
    #[serde(default)]
    pub show_jyutping_hint: bool,
    #[serde(default)]
    pub caps_lock_switch: bool,
    #[serde(default)]
    pub win_backdrop_acrylic: bool,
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
fn default_candidate_theme() -> String {
    "system".to_string()
}
fn default_candidate_density() -> String {
    "comfortable".to_string()
}
pub fn normalize_candidate_theme(s: &str) -> String {
    match s {
        "slate" | "nord" | "paper" | "ink" => s.to_string(),
        _ => "system".to_string(),
    }
}
pub fn normalize_candidate_density(s: &str) -> String {
    if s == "compact" {
        "compact".to_string()
    } else {
        "comfortable".to_string()
    }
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
        "com.github.wez.wezterm",
        "org.alacritty",
        "net.kovidgoyal.kitty",
        "com.microsoft.VSCode",
        "com.microsoft.VSCodeInsiders",
        "com.todesktop.230313mzl4w4u92", // Cursor
        "dev.zed.Zed",
        "com.sublimetext.4",
        "com.jetbrains.intellij",
        "com.apple.dt.Xcode",
        "com.apple.Spotlight",
        "com.raycast.macos",
        "com.runningwithcrayons.Alfred",
        "org.vim.MacVim",
        "com.apple.ScreenSharing",
        "com.microsoft.rdc.macos",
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
        "git-bash.exe",
        "idea64.exe",
        "nvim.exe",
        "mstsc.exe",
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
            candidate_theme: default_candidate_theme(),
            candidate_density: default_candidate_density(),
            font_size: default_font_size(),
            full_width_punct: true,
            simplified_chinese: false,
            show_jyutping_hint: false,
            caps_lock_switch: false,
            win_backdrop_acrylic: false,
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
        let s = serde_json::to_string_pretty(self).map_err(|e| format!("序列化設定失敗：{e}"))?;
        // config.json may contain gdrive_client_secret; keep it owner-only (0600 on Unix).
        crate::fs_util::atomic_write(path, s.as_bytes(), true)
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
            candidate_theme: normalize_candidate_theme(&self.candidate_theme),
            candidate_density: normalize_candidate_density(&self.candidate_density),
            font_size: self.font_size.clamp(13, 24),
            full_width_punct: self.full_width_punct,
            simplified_chinese: self.simplified_chinese,
            show_jyutping_hint: self.show_jyutping_hint,
            caps_lock_switch: self.caps_lock_switch,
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
        self.candidate_theme = normalize_candidate_theme(&remote.candidate_theme);
        self.candidate_density = normalize_candidate_density(&remote.candidate_density);
        self.font_size = remote.font_size.clamp(13, 24);
        self.full_width_punct = remote.full_width_punct;
        self.simplified_chinese = remote.simplified_chinese;
        self.show_jyutping_hint = remote.show_jyutping_hint;
        self.caps_lock_switch = remote.caps_lock_switch;
        for (k, v) in &remote.app_options {
            self.app_options.insert(k.clone(), v.clone());
        }
        self.updated_at = remote.updated_at;
        true
    }

    pub fn default_ascii_for_app(&self, app_id: &str) -> bool {
        if let Some(opt) = self.app_options.get(app_id) {
            return opt.ascii_mode;
        }
        if app_id.bytes().any(|b| b.is_ascii_uppercase()) {
            let lower = app_id.to_lowercase();
            return self
                .app_options
                .get(&lower)
                .map(|o| o.ascii_mode)
                .unwrap_or(false);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_config_defaults_theme_and_density() {
        let legacy = r#"{"page_size":6,"candidate_layout":"vertical","font_size":18}"#;
        let cfg: Config = serde_json::from_str(legacy).expect("legacy config must deserialize");
        assert_eq!(cfg.page_size, 6);
        assert_eq!(cfg.candidate_layout, "vertical");
        assert_eq!(cfg.font_size, 18);
        assert_eq!(cfg.candidate_theme, "system");
        assert_eq!(cfg.candidate_density, "comfortable");
    }

    #[test]
    fn synced_prefs_roundtrip_and_normalize_theme_density() {
        let mut local = Config {
            updated_at: 10,
            ..Default::default()
        };
        let mut remote = local.to_synced_prefs();
        assert_eq!(remote.candidate_theme, "system");
        assert_eq!(remote.candidate_density, "comfortable");

        remote.candidate_theme = "nord".to_string();
        remote.candidate_density = "compact".to_string();
        remote.updated_at = 20;
        assert!(local.apply_synced_prefs(&remote));
        assert_eq!(local.candidate_theme, "nord");
        assert_eq!(local.candidate_density, "compact");

        remote.candidate_theme = "unknown_theme".to_string();
        remote.candidate_density = "giant".to_string();
        remote.updated_at = 30;
        assert!(local.apply_synced_prefs(&remote));
        assert_eq!(local.candidate_theme, "system");
        assert_eq!(local.candidate_density, "comfortable");
    }

    #[test]
    fn apply_synced_prefs_merges_app_options_per_key() {
        let mut local = Config {
            updated_at: 10,
            ..Default::default()
        };
        local.app_options.clear();
        local
            .app_options
            .insert("com.example.mac-only".to_string(), AppOption { ascii_mode: true });
        local
            .app_options
            .insert("shared.app".to_string(), AppOption { ascii_mode: true });

        let mut remote = local.to_synced_prefs();
        remote.app_options.clear();
        remote
            .app_options
            .insert("win-only.exe".to_string(), AppOption { ascii_mode: true });
        remote
            .app_options
            .insert("shared.app".to_string(), AppOption { ascii_mode: false });
        remote.updated_at = 20;

        assert!(local.apply_synced_prefs(&remote));
        assert_eq!(local.app_options.get("com.example.mac-only").map(|o| o.ascii_mode), Some(true));
        assert_eq!(local.app_options.get("win-only.exe").map(|o| o.ascii_mode), Some(true));
        assert_eq!(local.app_options.get("shared.app").map(|o| o.ascii_mode), Some(false));
    }

    #[test]
    fn default_app_options_includes_new_macos_apps() {
        let cfg = Config::default();
        for id in [
            "com.jetbrains.intellij",
            "com.github.wez.wezterm",
            "com.apple.ScreenSharing",
            "com.microsoft.rdc.macos",
            "dev.zed.Zed",
            "com.sublimetext.4",
            "com.microsoft.VSCodeInsiders",
        ] {
            assert!(cfg.default_ascii_for_app(id), "missing default ascii_mode for {id}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn config_save_sets_private_permissions_on_unix() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "jyutime_config_perm_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.json");
        let cfg = Config {
            gdrive_client_secret: Some("dummy-test-value".to_string()),
            ..Default::default()
        };
        cfg.save_to(&path).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "config.json must be 0600, got {:o}", mode);
        let _ = fs::remove_dir_all(&dir);
    }
}
