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
        .map_err(|e| format!("檢查更新失敗：{e}"))?
        .into_json()
        .map_err(|e| format!("解析更新資訊失敗：{e}"))?;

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
}
