//! Cross-platform user configuration (`config.json`) shared by macOS and Windows.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppOption {
    #[serde(default)]
    pub ascii_mode: bool,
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
    #[serde(default)]
    pub sync_dir: Option<PathBuf>,
    #[serde(default = "default_device_id")]
    pub device_id: String,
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
            sync_dir: None,
            device_id: default_device_id(),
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
            fs::create_dir_all(parent).map_err(|e| format!("config mkdir: {e}"))?;
        }
        let s = serde_json::to_string_pretty(self).map_err(|e| format!("config json: {e}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, s).map_err(|e| format!("config write: {e}"))?;
        fs::rename(&tmp, path).map_err(|e| format!("config rename: {e}"))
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
