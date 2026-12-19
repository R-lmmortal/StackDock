use crate::{
    error::{AppError, AppResult},
    i18n::tr,
};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/Venustar-ZL/StackDock/releases/latest";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
}

#[derive(Debug, Serialize)]
pub struct Update {
    version: String,
    available: bool,
    notes: String,
    url: String,
}

fn parse_release(bytes: &[u8], current: &str) -> Option<Update> {
    let release: Release = serde_json::from_slice(bytes).ok()?;
    let tag = release.tag_name;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(&tag)).ok()?;
    if release.draft || release.prerelease || !version.pre.is_empty() {
        return None;
    }
    Some(Update {
        available: version
            .cmp_precedence(&Version::parse(current).ok()?)
            .is_gt(),
        version: version.to_string(),
        notes: release
            .body
            .unwrap_or_default()
            .chars()
            .take(6000)
            .collect(),
        url: format!("https://github.com/Venustar-ZL/StackDock/releases/tag/{tag}"),
    })
}

#[tauri::command]
pub async fn check_update() -> AppResult<Update> {
    let offline = |_| {
        AppError::Internal(
            tr(
                "无法连接 GitHub，请检查网络后重试",
                "Cannot reach GitHub. Check your connection and retry.",
            )
            .into(),
        )
    };
    let mut response = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("StackDock")
        .build()
        .map_err(offline)?
        .get(LATEST)
        .send()
        .await
        .map_err(offline)?;
    if matches!(response.status().as_u16(), 403 | 429) {
        return Err(AppError::Internal(
            tr(
                "GitHub 限制请求，请稍后重试",
                "GitHub request limited. Try again later.",
            )
            .into(),
        ));
    }
    let invalid = || {
        AppError::Internal(
            tr(
                "无法获取有效的正式版本信息",
                "No valid stable release information available",
            )
            .into(),
        )
    };
    if !response.status().is_success() {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(offline)? {
        if bytes.len() + chunk.len() > 1024 * 1024 {
            return Err(invalid());
        }
        bytes.extend_from_slice(&chunk);
    }
    parse_release(&bytes, env!("CARGO_PKG_VERSION")).ok_or_else(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_stable_tags_and_fixed_repository_links() {
        let check = |tag: &str, draft: bool, prerelease: bool| {
            let data = serde_json::json!({"tag_name":tag,"body":"Notes","draft":draft,"prerelease":prerelease,"html_url":"https://example.org/"});
            parse_release(data.to_string().as_bytes(), "0.2.0")
        };
        let update = check("v0.10.0", false, false).unwrap();
        assert!(update.available);
        assert_eq!(
            update.url,
            "https://github.com/Venustar-ZL/StackDock/releases/tag/v0.10.0"
        );
        for tag in ["0.1.9", "v0.2.0", "0.2.0+build"] {
            assert!(!check(tag, false, false).unwrap().available);
        }
        for tag in ["v1.0.0-rc.1", "../other", "v1.0.0?test"] {
            assert!(check(tag, false, false).is_none());
        }
        assert!(check("1.0.0", true, false).is_none());
        assert!(check("1.0.0", false, true).is_none());
    }
}
