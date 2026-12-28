//! Lightweight GitHub Releases update checker for JyutIME.

use std::time::Duration;

const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/FadeDHK/cantonese-ime-rs/releases/latest";
const RELEASES_PAGE_URL: &str =
    "https://github.com/FadeDHK/cantonese-ime-rs/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
}

pub fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

fn safe_release_url(candidate: Option<&str>) -> String {
    match candidate {
        Some(url) if url.starts_with("https://github.com/") => url.to_string(),
        _ => RELEASES_PAGE_URL.to_string(),
    }
}

fn format_update_error(err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(403, _) => {
            "GitHub API 請求次數已達上限，請稍後再試。".to_string()
        }
        ureq::Error::Status(404, _) => {
            "找不到最新版本資訊，請稍後再試。".to_string()
        }
        ureq::Error::Status(429, _) => {
            "請求過於頻繁，請稍後再試。".to_string()
        }
        ureq::Error::Status(code, _) => {
            format!("無法連線至更新伺服器（HTTP {code}），請稍後再試。")
        }
        ureq::Error::Transport(t) => match t.kind() {
            ureq::ErrorKind::Dns => {
                "無法解析更新伺服器位址，請檢查網路連線。".to_string()
            }
            ureq::ErrorKind::ConnectionFailed => {
                "無法連線至 GitHub 更新伺服器，請確認網路連線或代理設定。".to_string()
            }
            ureq::ErrorKind::Io => {
                let msg = t.to_string().to_lowercase();
                if msg.contains("timed out") || msg.contains("timeout") {
                    "連線逾時，請檢查網路狀態後再試。".to_string()
                } else {
                    "網路連線異常，請稍後再試。".to_string()
                }
            }
            _ => "網路連線失敗，請稍後再試。".to_string(),
        },
    }
}

pub fn check_latest_release(current_version: &str) -> Result<UpdateInfo, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(10))
        .build();
    let val: serde_json::Value = agent
        .get(RELEASES_LATEST_URL)
        .set("User-Agent", "JyutIME-UpdateChecker")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(format_update_error)?
        .into_json()
        .map_err(|_| "解析更新資訊失敗，請稍後再試。".to_string())?;

    let raw_tag = val["tag_name"]
        .as_str()
        .ok_or_else(|| "GitHub 回應缺少 tag_name。".to_string())?;
    let latest_clean = raw_tag.trim().trim_start_matches(['v', 'V']).to_string();
    let release_url = safe_release_url(val["html_url"].as_str());

    let has_update = match (parse_semver(current_version), parse_semver(raw_tag)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    };

    Ok(UpdateInfo {
        current_version: current_version.trim().trim_start_matches(['v', 'V']).to_string(),
        latest_version: latest_clean,
        has_update,
        release_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("v0.5.0"), Some((0, 5, 0)));
        assert_eq!(parse_semver("0.4.2"), Some((0, 4, 2)));
        assert_eq!(parse_semver("V1.2.3-rc.1"), Some((1, 2, 3)));
        assert!(parse_semver("v0.5.0") > parse_semver("0.4.2"));
        assert_eq!(parse_semver("v0.5.0"), parse_semver("0.5.0"));
        assert!(parse_semver("invalid").is_none());
    }

    #[test]
    fn release_url_rejects_untrusted_schemes() {
        assert_eq!(
            safe_release_url(Some("https://github.com/FadeDHK/cantonese-ime-rs/releases/tag/v0.5.1")),
            "https://github.com/FadeDHK/cantonese-ime-rs/releases/tag/v0.5.1"
        );
        assert_eq!(safe_release_url(Some("javascript:alert(1)")), RELEASES_PAGE_URL);
        assert_eq!(safe_release_url(Some("http://evil.example/x")), RELEASES_PAGE_URL);
    }

    #[test]
    fn format_update_error_maps_http_statuses() {
        let resp_403 = ureq::Response::new(403, "Forbidden", "").unwrap();
        assert_eq!(
            format_update_error(ureq::Error::Status(403, resp_403)),
            "GitHub API 請求次數已達上限，請稍後再試。"
        );
        let resp_404 = ureq::Response::new(404, "Not Found", "").unwrap();
        assert_eq!(
            format_update_error(ureq::Error::Status(404, resp_404)),
            "找不到最新版本資訊，請稍後再試。"
        );
        let resp_502 = ureq::Response::new(502, "Bad Gateway", "").unwrap();
        assert_eq!(
            format_update_error(ureq::Error::Status(502, resp_502)),
            "無法連線至更新伺服器（HTTP 502），請稍後再試。"
        );
    }
}
