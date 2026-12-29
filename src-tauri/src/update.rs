//! Is there a newer release? Asks GitHub, and sends nothing about the user.

use serde::Serialize;

const RELEASES: &str = "https://github.com/CartyChris/VibeApp-AI/releases";
const REPO: &str = "https://github.com/CartyChris/VibeApp-AI/";

#[derive(Debug, Serialize)]
pub struct Update {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub url: String,
}

fn parse(v: &str) -> Option<[u64; 3]> {
    let mut parts = v.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u64>().ok());
    let out = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(out)
}

fn is_newer(latest: &str, current: &str) -> bool {
    matches!((parse(latest), parse(current)), (Some(l), Some(c)) if l > c)
}

pub async fn check(http: &reqwest::Client) -> anyhow::Result<Update> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let res = http.get("https://api.github.com/repos/CartyChris/VibeApp-AI/releases/latest")
        .header("User-Agent", "VibeAppAI")
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(8))
        .send().await?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(Update { latest: current.clone(), current, newer: false, url: RELEASES.into() });
    }
    let body: serde_json::Value = res.error_for_status()?.json().await?;
    let latest = body["tag_name"].as_str().unwrap_or_default().to_string();
    let url = body["html_url"].as_str().filter(|u| u.starts_with(REPO)).unwrap_or(RELEASES).to_string();
    Ok(Update { newer: is_newer(&latest, &current), current, latest, url })
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_versions_as_numbers() {
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("v2.0.0", "1.4.0"));
        assert!(!is_newer("v1.4.0", "1.4.0"));
        assert!(!is_newer("v1.3.9", "1.4.0"));
        assert!(!is_newer("nightly", "1.4.0"));
        assert!(!is_newer("v1.5", "1.4.0"));
    }
}
