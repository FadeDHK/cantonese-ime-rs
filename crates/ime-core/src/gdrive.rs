//! Cross-platform Google Drive OAuth 2.0 (Loopback + PKCE) and `appDataFolder` sync.
//! Syncs `userdb.json` (frequencies + personal bigrams), `custom_words.json`, and `prefs.json`.

use crate::config::{Config, SyncedPrefs};
use crate::custom_words::CustomWords;
use crate::userdb::UserDb;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn http_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
    })
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

const TOKEN_FILE: &str = "gdrive_token.json";
const LAST_SYNC_FILE: &str = "last_sync.txt";
const SYNC_STATUS_FILE: &str = "sync_status.txt";
const REMOTE_USERDB: &str = "jyutime_userdb.json";
const REMOTE_CUSTOM: &str = "jyutime_custom_words.json";
const REMOTE_PREFS: &str = "jyutime_prefs.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GDriveToken {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    pub expires_at: i64,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GDriveStatus {
    pub connected: bool,
    pub email: Option<String>,
    pub has_builtin_client_id: bool,
}

pub fn has_builtin_client_id() -> bool {
    option_env!("JYUTIME_GDRIVE_CLIENT_ID").is_some_and(|s| !s.trim().is_empty())
}

pub fn effective_client_id(override_id: Option<&str>) -> Option<String> {
    override_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            option_env!("JYUTIME_GDRIVE_CLIENT_ID")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        })
}

pub fn effective_client_secret(override_sec: Option<&str>) -> Option<String> {
    override_sec
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            option_env!("JYUTIME_GDRIVE_CLIENT_SECRET")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        })
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncSummary {
    pub ok: bool,
    pub backend: String,
    pub message: String,
    pub merged_userdb: usize,
    pub custom_words_count: usize,
    pub prefs_updated: bool,
}

/// Self-contained result of network/folder sync I/O executed outside the `Engine` mutex.
#[derive(Debug, Clone)]
pub struct SyncIoOutcome {
    pub summary: SyncSummary,
    pub merged_userdb: UserDb,
    pub merged_custom_words: CustomWords,
    pub synced_prefs: Option<SyncedPrefs>,
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn parse_query(qs: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in qs.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), percent_decode(v));
        }
    }
    map
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

pub fn load_token(user_dir: &Path) -> Option<GDriveToken> {
    let p = user_dir.join(TOKEN_FILE);
    let raw = fs::read_to_string(p).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_token(user_dir: &Path, token: &GDriveToken) -> Result<(), String> {
    let p = user_dir.join(TOKEN_FILE);
    let data = serde_json::to_string_pretty(token).map_err(|e| format!("序列化憑證失敗：{e}"))?;
    crate::fs_util::atomic_write(&p, data.as_bytes(), true)
}

pub fn read_last_sync(user_dir: &Path) -> Option<i64> {
    fs::read_to_string(user_dir.join(LAST_SYNC_FILE))
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
}

pub fn write_last_sync(user_dir: &Path, epoch: i64) {
    let p = user_dir.join(LAST_SYNC_FILE);
    let _ = crate::fs_util::atomic_write(&p, epoch.to_string().as_bytes(), false);
}

pub fn read_sync_status(user_dir: &Path) -> Option<String> {
    fs::read_to_string(user_dir.join(SYNC_STATUS_FILE))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn write_sync_status(user_dir: &Path, msg: &str) {
    let p = user_dir.join(SYNC_STATUS_FILE);
    let _ = crate::fs_util::atomic_write(&p, msg.as_bytes(), false);
}

pub fn logout(user_dir: &Path) {
    let p = user_dir.join(TOKEN_FILE);
    let _ = fs::remove_file(p);
}

pub fn status(user_dir: &Path) -> GDriveStatus {
    let builtin = has_builtin_client_id();
    match load_token(user_dir) {
        Some(tok) if !tok.access_token.is_empty() || tok.refresh_token.is_some() => GDriveStatus {
            connected: true,
            email: tok.email,
            has_builtin_client_id: builtin,
        },
        _ => GDriveStatus {
            connected: false,
            email: None,
            has_builtin_client_id: builtin,
        },
    }
}

fn generate_pkce() -> (String, String, String) {
    let mut verifier_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut verifier_bytes);
    let verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);

    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(hasher.finalize());

    let mut state_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut state_bytes);
    let state = URL_SAFE_NO_PAD.encode(state_bytes);
    (verifier, challenge, state)
}

/// Interactive OAuth 2.0 loopback login with PKCE (`drive.appdata email` scopes only).
pub fn login_with_loopback(
    user_dir: &Path,
    client_id: &str,
    client_secret: Option<&str>,
) -> Result<GDriveToken, String> {
    let cid = client_id.trim();
    if cid.is_empty() {
        return Err("請先填寫 Google OAuth Client ID。".to_string());
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("無法啟動本機回調連接埠：{e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("無法讀取連接埠：{e}"))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}");
    let (verifier, challenge, state) = generate_pkce();

    let scope = "https://www.googleapis.com/auth/drive.appdata email";
    let auth_url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&access_type=offline&prompt=consent&state={}",
        url_encode(cid),
        url_encode(&redirect_uri),
        url_encode(scope),
        url_encode(&challenge),
        url_encode(&state),
    );
    open_browser(&auth_url);

    // Wait up to 180 seconds for the browser redirect
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("設定逾時失敗：{e}"))?;
    let deadline = now_epoch() + 180;
    let mut stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if now_epoch() >= deadline {
                    return Err("Google 登入已逾時，請重新嘗試。".to_string());
                }
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(e) => return Err(format!("接收瀏覽器回調失敗：{e}")),
        }
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .map_err(|e| format!("讀取回調請求失敗：{e}"))?;

    let path = request_line
        .split_whitespace()
        .nth(1)
        .unwrap_or("/");
    let query_str = path.split_once('?').map(|(_, q)| q).unwrap_or("");
    let params = parse_query(query_str);

    let send_html = |stream: &mut std::net::TcpStream, body: &str| {
        let html = format!(
            "<!DOCTYPE html><html lang=\"zh-Hant\"><head><meta charset=\"utf-8\"><title>JyutIME 授權</title></head><body style=\"font-family:-apple-system,sans-serif;text-align:center;padding:48px;\">{body}</body></html>"
        );
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
            html.len()
        );
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
    };

    if let Some(err) = params.get("error") {
        let escaped = escape_html(err);
        send_html(&mut stream, &format!("<h2>授權已取消</h2><p>{escaped}</p>"));
        return Err(format!("Google 授權失敗：{err}"));
    }
    if params.get("state").map(|s| s.as_str()) != Some(state.as_str()) {
        send_html(&mut stream, "<h2>授權驗證失敗</h2><p>state 參數不相符，請重新登入。</p>");
        return Err("OAuth state 驗證失敗。".to_string());
    }
    let Some(code) = params.get("code") else {
        send_html(&mut stream, "<h2>授權失敗</h2><p>未收到授權碼。</p>");
        return Err("未收到 Google 授權碼。".to_string());
    };

    send_html(
        &mut stream,
        "<h2>JyutIME 登入成功</h2><p>您可以關閉此分頁並返回設定視窗。</p>",
    );

    let mut form: Vec<(&str, &str)> = vec![
        ("code", code.as_str()),
        ("client_id", cid),
        ("redirect_uri", redirect_uri.as_str()),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier.as_str()),
    ];
    if let Some(sec) = client_secret.map(str::trim).filter(|s| !s.is_empty()) {
        form.push(("client_secret", sec));
    }

    let resp_json: serde_json::Value = http_agent()
        .post("https://oauth2.googleapis.com/token")
        .timeout(Duration::from_secs(20))
        .send_form(&form)
        .map_err(|e| format!("交換 Google 權杖失敗：{e}"))?
        .into_json()
        .map_err(|e| format!("解析 Google 權杖失敗：{e}"))?;

    let access_token = resp_json["access_token"]
        .as_str()
        .ok_or_else(|| "Google 回應缺少 access_token。".to_string())?
        .to_string();
    let refresh_token = resp_json["refresh_token"].as_str().map(|s| s.to_string());
    let expires_in = resp_json["expires_in"].as_i64().unwrap_or(3600);
    let email = fetch_user_email(&access_token).ok();

    let token = GDriveToken {
        access_token,
        refresh_token,
        expires_at: now_epoch() + expires_in,
        email,
    };
    save_token(user_dir, &token)?;
    Ok(token)
}

fn fetch_user_email(access_token: &str) -> Result<String, String> {
    let val: serde_json::Value = http_agent()
        .get("https://www.googleapis.com/oauth2/v2/userinfo")
        .set("Authorization", &format!("Bearer {access_token}"))
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| format!("讀取帳號資訊失敗：{e}"))?
        .into_json()
        .map_err(|e| format!("解析帳號資訊失敗：{e}"))?;
    val["email"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "找不到 email 欄位。".to_string())
}

enum DriveErr {
    Unauthorized(String),
    NotFound(String),
    Other(String),
}

impl DriveErr {
    fn from_ureq(prefix: &str, err: ureq::Error) -> Self {
        match err {
            ureq::Error::Status(401, _) => {
                Self::Unauthorized(format!("{prefix}：HTTP 401 未授權"))
            }
            ureq::Error::Status(404, _) => {
                Self::NotFound(format!("{prefix}：HTTP 404 找不到檔案"))
            }
            other => Self::Other(format!("{prefix}：{other}")),
        }
    }

    fn into_message(self) -> String {
        match self {
            Self::Unauthorized(m) | Self::NotFound(m) | Self::Other(m) => m,
        }
    }
}

fn ensure_valid_token(
    user_dir: &Path,
    client_id: &str,
    client_secret: Option<&str>,
    force_refresh: bool,
) -> Result<GDriveToken, String> {
    let mut tok = load_token(user_dir)
        .ok_or_else(|| "尚未登入 Google 帳號。".to_string())?;
    if !force_refresh && tok.expires_at > now_epoch() + 60 && !tok.access_token.is_empty() {
        return Ok(tok);
    }
    let Some(ref rt) = tok.refresh_token else {
        return Err("Google 登入憑證已過期，請重新登入 Google Drive。".to_string());
    };
    let mut form: Vec<(&str, &str)> = vec![
        ("client_id", client_id.trim()),
        ("refresh_token", rt.as_str()),
        ("grant_type", "refresh_token"),
    ];
    if let Some(sec) = client_secret.map(str::trim).filter(|s| !s.is_empty()) {
        form.push(("client_secret", sec));
    }
    let resp = match http_agent()
        .post("https://oauth2.googleapis.com/token")
        .timeout(Duration::from_secs(20))
        .send_form(&form)
    {
        Ok(r) => r,
        Err(ureq::Error::Status(code @ (400 | 401), r)) => {
            let body = r.into_string().unwrap_or_default();
            if body.contains("invalid_grant") || code == 400 || code == 401 {
                return Err("Google 登入授權已過期或已撤銷，請重新登入 Google Drive。".to_string());
            }
            return Err(format!("更新 Google 權杖失敗：HTTP {code}"));
        }
        Err(e) => return Err(format!("更新 Google 權杖失敗：{e}")),
    };
    let resp_json: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("解析更新權杖失敗：{e}"))?;
    tok.access_token = resp_json["access_token"]
        .as_str()
        .ok_or_else(|| "更新回應缺少 access_token。".to_string())?
        .to_string();
    tok.expires_at = now_epoch() + resp_json["expires_in"].as_i64().unwrap_or(3600);
    save_token(user_dir, &tok)?;
    Ok(tok)
}

fn list_app_files(agent: &ureq::Agent, access_token: &str) -> Result<HashMap<String, String>, DriveErr> {
    let url = "https://www.googleapis.com/drive/v3/files?spaces=appDataFolder&q=trashed%3Dfalse&fields=files(id,name)&pageSize=20";
    let val: serde_json::Value = agent
        .get(url)
        .set("Authorization", &format!("Bearer {access_token}"))
        .timeout(Duration::from_secs(20))
        .call()
        .map_err(|e| DriveErr::from_ureq("查詢 Google Drive 檔案失敗", e))?
        .into_json()
        .map_err(|e| DriveErr::Other(format!("解析檔案清單失敗：{e}")))?;
    let mut map = HashMap::new();
    if let Some(arr) = val["files"].as_array() {
        for f in arr {
            if let (Some(name), Some(id)) = (f["name"].as_str(), f["id"].as_str()) {
                map.insert(name.to_string(), id.to_string());
            }
        }
    }
    Ok(map)
}

fn download_app_file(agent: &ureq::Agent, access_token: &str, file_id: &str) -> Result<String, DriveErr> {
    let url = format!("https://www.googleapis.com/drive/v3/files/{file_id}?alt=media");
    agent
        .get(&url)
        .set("Authorization", &format!("Bearer {access_token}"))
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| DriveErr::from_ureq("下載 Google Drive 檔案失敗", e))?
        .into_string()
        .map_err(|e| DriveErr::Other(format!("讀取下載內容失敗：{e}")))
}

fn upload_app_file(
    agent: &ureq::Agent,
    access_token: &str,
    name: &str,
    json_content: &str,
    existing_id: Option<&str>,
) -> Result<(), DriveErr> {
    let boundary = "jyutime_boundary_2026";
    let metadata = if existing_id.is_some() {
        serde_json::json!({ "name": name }).to_string()
    } else {
        serde_json::json!({ "name": name, "parents": ["appDataFolder"] }).to_string()
    };
    let body = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{json_content}\r\n--{boundary}--\r\n"
    );
    let ct = format!("multipart/related; boundary={boundary}");
    if let Some(id) = existing_id {
        let url = format!("https://www.googleapis.com/upload/drive/v3/files/{id}?uploadType=multipart");
        agent
            .patch(&url)
            .set("Authorization", &format!("Bearer {access_token}"))
            .set("Content-Type", &ct)
            .timeout(Duration::from_secs(30))
            .send_string(&body)
            .map_err(|e| DriveErr::from_ureq("更新 Google Drive 檔案失敗", e))?;
    } else {
        let url = "https://www.googleapis.com/upload/drive/v3/files?uploadType=multipart";
        agent
            .post(url)
            .set("Authorization", &format!("Bearer {access_token}"))
            .set("Content-Type", &ct)
            .timeout(Duration::from_secs(30))
            .send_string(&body)
            .map_err(|e| DriveErr::from_ureq("上傳 Google Drive 檔案失敗", e))?;
    }
    Ok(())
}

/// Perform full sync I/O on owned snapshots with NO `Engine` lock held.
/// Reuses one `ureq::Agent` (TLS keep-alive), lists `appDataFolder` in a single request,
/// retries once after force-refreshing the token on HTTP 401 (reusing the same owned
/// snapshots with zero extra clones because CRDT `merge_from` is idempotent),
/// and skips redundant uploads when serialized JSON matches remote contents.
pub fn sync_snapshot_io(
    user_dir: Option<&Path>,
    config: &Config,
    mut userdb: UserDb,
    mut custom_words: CustomWords,
) -> Result<SyncIoOutcome, String> {
    // 1. Prefer Google Drive `appDataFolder` when connected
    if let Some(dir) = user_dir {
        if load_token(dir).is_some() {
            if let Some(cid) = effective_client_id(config.gdrive_client_id.as_deref()) {
                let csec = effective_client_secret(config.gdrive_client_secret.as_deref());
                let tok = ensure_valid_token(dir, &cid, csec.as_deref(), false)?;
                let (summary, synced_prefs) = match sync_via_gdrive_in_place(
                    &tok.access_token,
                    config,
                    &mut userdb,
                    &mut custom_words,
                ) {
                    Ok(res) => res,
                    Err(DriveErr::Unauthorized(_)) => {
                        let refreshed = ensure_valid_token(dir, &cid, csec.as_deref(), true)?;
                        sync_via_gdrive_in_place(
                            &refreshed.access_token,
                            config,
                            &mut userdb,
                            &mut custom_words,
                        )
                        .map_err(|e| e.into_message())?
                    }
                    Err(e) => return Err(e.into_message()),
                };
                return Ok(SyncIoOutcome {
                    summary,
                    merged_userdb: userdb,
                    merged_custom_words: custom_words,
                    synced_prefs,
                });
            }
        }
    }

    // 2. Fallback: local sync folder (`sync_dir`, e.g. Google Drive Desktop / iCloud / OneDrive)
    if let Some(sync_dir) = config.sync_dir.clone() {
        return sync_via_folder_snapshot(&sync_dir, config, userdb, custom_words);
    }

    Err("尚未登入 Google Drive，亦未設定本機同步資料夾。".to_string())
}

/// Sync `userdb`, `custom_words`, and `prefs` via Google Drive `appDataFolder` if signed in,
/// otherwise fall back to local `config.sync_dir` if configured.
pub fn sync_all(
    user_dir: Option<&Path>,
    config: &mut Config,
    userdb: &mut UserDb,
    custom_words: &mut CustomWords,
) -> Result<SyncSummary, String> {
    let outcome = sync_snapshot_io(user_dir, config, userdb.clone(), custom_words.clone())?;
    userdb.merge_from(&outcome.merged_userdb);
    let _ = userdb.save_if_dirty();
    custom_words.merge_from(&outcome.merged_custom_words);
    let _ = custom_words.save_to_self();
    if let Some(ref prefs) = outcome.synced_prefs {
        if config.apply_synced_prefs(prefs) {
            if let Some(ud) = user_dir {
                let _ = config.save_to(&ud.join("config.json"));
            }
        }
    }
    Ok(outcome.summary)
}

fn sync_via_gdrive_in_place(
    access_token: &str,
    config: &Config,
    userdb: &mut UserDb,
    custom_words: &mut CustomWords,
) -> Result<(SyncSummary, Option<SyncedPrefs>), DriveErr> {
    let agent = http_agent();
    let files = list_app_files(agent, access_token)?;

    // UserDB (frequencies + personal bigrams)
    let mut merged_userdb = 0usize;
    let mut udb_id = files.get(REMOTE_USERDB).map(|s| s.as_str());
    let mut remote_udb_raw: Option<String> = None;
    if let Some(id) = udb_id {
        match download_app_file(agent, access_token, id) {
            Ok(raw) => {
                if let Ok(remote) = serde_json::from_str::<UserDb>(&raw) {
                    userdb.merge_from(&remote);
                    merged_userdb = 1;
                }
                remote_udb_raw = Some(raw);
            }
            Err(DriveErr::NotFound(_)) => {
                udb_id = None;
            }
            Err(e) => return Err(e),
        }
    }
    let udb_json = serde_json::to_string(&*userdb)
        .map_err(|e| DriveErr::Other(format!("序列化詞頻失敗：{e}")))?;
    let mut uploaded = 0usize;
    if remote_udb_raw.as_deref() != Some(udb_json.as_str()) {
        upload_app_file(agent, access_token, REMOTE_USERDB, &udb_json, udb_id)?;
        uploaded += 1;
    }

    // Custom words (LWW with tombstone)
    let mut cw_id = files.get(REMOTE_CUSTOM).map(|s| s.as_str());
    let mut remote_cw_raw: Option<String> = None;
    if let Some(id) = cw_id {
        match download_app_file(agent, access_token, id) {
            Ok(raw) => {
                if let Ok(remote) = serde_json::from_str::<CustomWords>(&raw) {
                    custom_words.merge_from(&remote);
                }
                remote_cw_raw = Some(raw);
            }
            Err(DriveErr::NotFound(_)) => {
                cw_id = None;
            }
            Err(e) => return Err(e),
        }
    }
    let cw_json = serde_json::to_string_pretty(&*custom_words)
        .map_err(|e| DriveErr::Other(format!("序列化自訂詞條失敗：{e}")))?;
    if remote_cw_raw.as_deref() != Some(cw_json.as_str()) {
        upload_app_file(agent, access_token, REMOTE_CUSTOM, &cw_json, cw_id)?;
        uploaded += 1;
    }

    // Synced preferences (LWW by `updated_at`)
    let mut local_cfg = config.clone();
    let mut prefs_updated = false;
    let mut synced_prefs: Option<SyncedPrefs> = None;
    let mut prefs_id = files.get(REMOTE_PREFS).map(|s| s.as_str());
    let mut remote_prefs_raw: Option<String> = None;
    if let Some(id) = prefs_id {
        match download_app_file(agent, access_token, id) {
            Ok(raw) => {
                if let Ok(remote) = serde_json::from_str::<SyncedPrefs>(&raw) {
                    if local_cfg.apply_synced_prefs(&remote) {
                        prefs_updated = true;
                        synced_prefs = Some(remote);
                    }
                }
                remote_prefs_raw = Some(raw);
            }
            Err(DriveErr::NotFound(_)) => {
                prefs_id = None;
            }
            Err(e) => return Err(e),
        }
    }
    let prefs_json = serde_json::to_string_pretty(&local_cfg.to_synced_prefs())
        .map_err(|e| DriveErr::Other(format!("序列化偏好設定失敗：{e}")))?;
    if remote_prefs_raw.as_deref() != Some(prefs_json.as_str()) {
        upload_app_file(agent, access_token, REMOTE_PREFS, &prefs_json, prefs_id)?;
        uploaded += 1;
    }

    let detail = match (prefs_updated, uploaded == 0) {
        (true, _) => "，已更新偏好設定",
        (false, true) => "，資料已是最新",
        _ => "",
    };

    Ok((
        SyncSummary {
            ok: true,
            backend: "google_drive".to_string(),
            message: format!(
                "Google Drive 同步完成（自訂詞條 {} 筆{detail}）。",
                custom_words.active_count(),
            ),
            merged_userdb,
            custom_words_count: custom_words.active_count(),
            prefs_updated,
        },
        synced_prefs,
    ))
}

fn sync_via_folder_snapshot(
    sync_dir: &Path,
    config: &Config,
    mut userdb: UserDb,
    mut custom_words: CustomWords,
) -> Result<SyncIoOutcome, String> {
    let merged_userdb = userdb.sync_with_dir(sync_dir, &config.device_id)?;

    // Custom words
    let cw_path = sync_dir.join("custom_words.json");
    if cw_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&cw_path) {
            if let Ok(remote) = serde_json::from_str::<CustomWords>(&raw) {
                custom_words.merge_from(&remote);
            }
        }
    }
    custom_words.save_to(&cw_path)?;

    // Synced preferences
    let mut local_cfg = config.clone();
    let mut prefs_updated = false;
    let mut synced_prefs: Option<SyncedPrefs> = None;
    let prefs_path = sync_dir.join("prefs.json");
    if prefs_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&prefs_path) {
            if let Ok(remote) = serde_json::from_str::<SyncedPrefs>(&raw) {
                if local_cfg.apply_synced_prefs(&remote) {
                    prefs_updated = true;
                    synced_prefs = Some(remote);
                }
            }
        }
    }
    let prefs_json = serde_json::to_string_pretty(&local_cfg.to_synced_prefs())
        .map_err(|e| format!("序列化偏好設定失敗：{e}"))?;
    crate::fs_util::atomic_write(&prefs_path, prefs_json.as_bytes(), false)?;

    Ok(SyncIoOutcome {
        summary: SyncSummary {
            ok: true,
            backend: "folder".to_string(),
            message: format!(
                "同步資料夾已完成合併（{} 份詞頻檔，自訂詞條 {} 筆{}）。",
                merged_userdb,
                custom_words.active_count(),
                if prefs_updated { "，已更新偏好設定" } else { "" }
            ),
            merged_userdb,
            custom_words_count: custom_words.active_count(),
            prefs_updated,
        },
        merged_userdb: userdb,
        merged_custom_words: custom_words,
        synced_prefs,
    })
}

/// Perform a full lock-free sync for `user_dir` by reading fresh snapshots from disk,
/// running network/folder I/O, then re-reading & merging latest local changes before saving.
pub fn sync_user_dir_snapshot(user_dir: &Path) -> Result<SyncIoOutcome, String> {
    fs::create_dir_all(user_dir).map_err(|e| format!("建立使用者目錄失敗：{e}"))?;
    let cfg = Config::load_or_default(&user_dir.join("config.json"));
    let udb = UserDb::load_or_create(user_dir.join("userdb.json"));
    let cw = CustomWords::load_or_create(user_dir.join("custom_words.json"));

    let outcome = sync_snapshot_io(Some(user_dir), &cfg, udb, cw)?;

    let mut latest_udb = UserDb::load_or_create(user_dir.join("userdb.json"));
    latest_udb.merge_from(&outcome.merged_userdb);
    let _ = latest_udb.flush();

    let mut latest_cw = CustomWords::load_or_create(user_dir.join("custom_words.json"));
    latest_cw.merge_from(&outcome.merged_custom_words);
    let _ = latest_cw.save_to_self();

    if let Some(ref prefs) = outcome.synced_prefs {
        let mut latest_cfg = Config::load_or_default(&user_dir.join("config.json"));
        if latest_cfg.apply_synced_prefs(prefs) {
            let _ = latest_cfg.save_to(&user_dir.join("config.json"));
        }
    }

    write_last_sync(user_dir, now_epoch());
    write_sync_status(user_dir, &outcome.summary.message);
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_user_dir_snapshot_writes_status_and_merges_folder() {
        let base = std::env::temp_dir().join(format!(
            "jyutime_gdrive_test_{}_{}",
            std::process::id(),
            now_epoch()
        ));
        let user_dir = base.join("user");
        let sync_dir = base.join("sync");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&user_dir).unwrap();
        fs::create_dir_all(&sync_dir).unwrap();

        let cfg = Config {
            sync_dir: Some(sync_dir.clone()),
            device_id: "win-test".to_string(),
            ..Default::default()
        };
        cfg.save_to(&user_dir.join("config.json")).unwrap();

        let mut local_udb = UserDb::load_or_create(user_dir.join("userdb.json"));
        local_udb.record("m goi", "唔該", 100);
        local_udb.flush().unwrap();

        let mut remote_udb = UserDb::in_memory();
        remote_udb.record("ji gaa", "而家", 200);
        remote_udb.save_to(&sync_dir.join("mac-test.userdb.json")).unwrap();

        let mut remote_cw = CustomWords::in_memory();
        remote_cw.upsert("testcode", "測試詞", 500_000, 300);
        remote_cw.save_to(&sync_dir.join("custom_words.json")).unwrap();

        let outcome = sync_user_dir_snapshot(&user_dir).expect("sync should succeed");
        assert!(outcome.summary.ok);
        assert!(read_last_sync(&user_dir).is_some());
        assert_eq!(read_sync_status(&user_dir).as_deref(), Some(outcome.summary.message.as_str()));

        let merged_udb = UserDb::load_or_create(user_dir.join("userdb.json"));
        assert_eq!(merged_udb.entries["m goi\t唔該"].count, 1);
        assert_eq!(merged_udb.entries["ji gaa\t而家"].count, 1);

        let merged_cw = CustomWords::load_or_create(user_dir.join("custom_words.json"));
        assert!(merged_cw.entries.iter().any(|e| e.code == "testcode" && e.text == "測試詞"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn sync_user_dir_snapshot_preserves_clear_history() {
        let base = std::env::temp_dir().join(format!(
            "jyutime_gdrive_clear_test_{}_{}",
            std::process::id(),
            now_epoch()
        ));
        let user_dir = base.join("user");
        let sync_dir = base.join("sync");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&user_dir).unwrap();
        fs::create_dir_all(&sync_dir).unwrap();

        let cfg = Config {
            sync_dir: Some(sync_dir.clone()),
            device_id: "win-clear".to_string(),
            ..Default::default()
        };
        cfg.save_to(&user_dir.join("config.json")).unwrap();

        let mut remote_udb = UserDb::in_memory();
        remote_udb.record("m goi", "唔該", 100);
        remote_udb.record("ji gaa", "而家", 500);
        remote_udb.save_to(&sync_dir.join("mac.userdb.json")).unwrap();

        let mut local_udb = UserDb::load_or_create(user_dir.join("userdb.json"));
        local_udb.record("m goi", "唔該", 100);
        local_udb.clear_all_at(300);

        let outcome = sync_user_dir_snapshot(&user_dir).expect("sync should succeed");
        assert!(outcome.summary.ok);

        let merged = UserDb::load_or_create(user_dir.join("userdb.json"));
        assert_eq!(merged.cleared_at, 300);
        assert!(!merged.entries.contains_key("m goi\t唔該"));
        assert_eq!(merged.entries["ji gaa\t而家"].count, 1);

        let _ = fs::remove_dir_all(&base);
    }
}
