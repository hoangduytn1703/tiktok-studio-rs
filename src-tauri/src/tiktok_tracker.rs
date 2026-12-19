use crate::models::{TikTokStatSnapshot, TrackedTikTokChannel};
use anyhow::{anyhow, Result};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tokio::sync::Mutex;

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36";
const HISTORY_LIMIT: usize = 400;

static FETCH_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static HANDLE_RE: OnceLock<Regex> = OnceLock::new();
static REHYDRATION_RE: OnceLock<Regex> = OnceLock::new();

fn fetch_lock() -> &'static Mutex<()> {
    FETCH_LOCK.get_or_init(|| Mutex::new(()))
}

fn handle_regex() -> &'static Regex {
    HANDLE_RE.get_or_init(|| {
        Regex::new(r"(?:tiktok\.com/)?@([A-Za-z0-9._]{2,32})").expect("valid tiktok handle regex")
    })
}

fn rehydration_regex() -> &'static Regex {
    REHYDRATION_RE.get_or_init(|| {
        Regex::new(
            r#"(?s)<script[^>]*id="__UNIVERSAL_DATA_FOR_REHYDRATION__"[^>]*>(.*?)</script>"#,
        )
        .expect("valid rehydration regex")
    })
}

/// Normalizes a TikTok @handle or profile URL into (lowercase_handle, canonical_url).
pub fn normalize_tiktok_handle(input: &str) -> Result<(String, String)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("TikTok handle or URL is empty"));
    }
    if let Some(caps) = handle_regex().captures(trimmed) {
        if let Some(m) = caps.get(1) {
            let h = m.as_str().trim_end_matches('/').to_lowercase();
            return Ok((h.clone(), format!("https://www.tiktok.com/@{}", h)));
        }
    }
    let clean = trimmed
        .trim_start_matches('@')
        .trim_matches('/')
        .to_lowercase();
    if clean.len() >= 2
        && clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
    {
        return Ok((clean.clone(), format!("https://www.tiktok.com/@{}", clean)));
    }
    Err(anyhow!("Invalid TikTok handle or URL: {}", trimmed))
}

pub fn load_tracked_channels(path: &Path) -> Vec<TrackedTikTokChannel> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<TrackedTikTokChannel>>(&raw).unwrap_or_default()
}

pub fn save_tracked_channels(path: &Path, list: &[TrackedTikTokChannel]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(list)?;
    std::fs::write(path, json)?;
    Ok(())
}

pub struct FetchedTikTokProfile {
    pub handle: String,
    pub nickname: String,
    pub avatar: String,
    pub verified: bool,
    pub followers: u64,
    pub following: u64,
    pub hearts: u64,
    pub videos: u64,
}

fn find_user_info_node(val: &serde_json::Value, depth: usize) -> Option<&serde_json::Value> {
    if depth > 12 {
        return None;
    }
    if let Some(obj) = val.as_object() {
        let has_user = obj
            .get("user")
            .and_then(|u| u.get("uniqueId"))
            .and_then(|s| s.as_str())
            .is_some();
        let has_stats = obj.contains_key("statsV2") || obj.contains_key("stats");
        if has_user && has_stats {
            return Some(val);
        }
        for v in obj.values() {
            if let Some(found) = find_user_info_node(v, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

fn parse_stat_u64(v: Option<&serde_json::Value>) -> Option<u64> {
    let val = v?;
    if let Some(n) = val.as_u64() {
        return Some(n);
    }
    if let Some(n) = val.as_i64() {
        return if n >= 0 { Some(n as u64) } else { None };
    }
    if let Some(s) = val.as_str() {
        let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
        return digits.parse::<u64>().ok();
    }
    None
}

/// Parses TikTok public profile metrics from HTML rehydration JSON (uses exact statsV2 when available).
pub fn parse_tiktok_profile_html(html: &str) -> Result<FetchedTikTokProfile> {
    let caps = rehydration_regex().captures(html);
    let Some(caps) = caps else {
        if html.contains("SlardarWAF") || html.contains("slardar_us_waf") || html.len() < 5000 {
            return Err(anyhow!(
                "TikTok temporarily gated automated refresh (WAF/challenge). Please retry later or update stats manually."
            ));
        }
        return Err(anyhow!(
            "Could not locate TikTok profile data in page HTML"
        ));
    };

    let json_raw = caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let data: serde_json::Value = serde_json::from_str(json_raw)
        .map_err(|_| anyhow!("Failed to parse TikTok profile JSON payload"))?;

    let Some(info) = find_user_info_node(&data, 0) else {
        let detail = data
            .get("__DEFAULT_SCOPE__")
            .and_then(|d| d.get("webapp.user-detail"));
        let code = detail
            .and_then(|d| d.get("statusCode"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        if code == 10221 || code == 10222 {
            return Err(anyhow!("TikTok channel not found or unavailable"));
        }
        return Err(anyhow!(
            "TikTok profile stats not present (private account or gated response, code {})",
            code
        ));
    };

    let user = info.get("user").ok_or_else(|| anyhow!("Missing user object"))?;
    let v2 = info.get("statsV2");
    let v1 = info.get("stats");
    let pick = |k: &str| {
        parse_stat_u64(v2.and_then(|o| o.get(k)))
            .or_else(|| parse_stat_u64(v1.and_then(|o| o.get(k))))
    };

    let followers = pick("followerCount").ok_or_else(|| anyhow!("Missing followerCount"))?;
    let following = pick("followingCount").unwrap_or(0);
    let hearts = pick("heartCount")
        .or_else(|| pick("heart"))
        .unwrap_or(0);
    let videos = pick("videoCount").unwrap_or(0);

    let handle = user
        .get("uniqueId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_lowercase();
    let nickname = user
        .get("nickname")
        .and_then(|v| v.as_str())
        .unwrap_or(&handle)
        .to_string();
    let avatar = user
        .get("avatarThumb")
        .or_else(|| user.get("avatarMedium"))
        .or_else(|| user.get("avatarLarger"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let verified = user
        .get("verified")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    Ok(FetchedTikTokProfile {
        handle,
        nickname,
        avatar,
        verified,
        followers,
        following,
        hearts,
        videos,
    })
}

fn find_local_chromium_browser() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(env_p) = std::env::var("TIKTOK_BROWSER_PATH") {
        if !env_p.trim().is_empty() {
            candidates.push(PathBuf::from(env_p));
        }
    }
    #[cfg(target_os = "windows")]
    {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        let pf86 = std::env::var("ProgramFiles(x86)")
            .unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();

        candidates.push(PathBuf::from(&pf).join(r"Google\Chrome\Application\chrome.exe"));
        candidates.push(PathBuf::from(&pf86).join(r"Google\Chrome\Application\chrome.exe"));
        if !local.is_empty() {
            candidates.push(PathBuf::from(&local).join(r"Google\Chrome\Application\chrome.exe"));
        }
        candidates.push(PathBuf::from(&pf86).join(r"Microsoft\Edge\Application\msedge.exe"));
        candidates.push(PathBuf::from(&pf).join(r"Microsoft\Edge\Application\msedge.exe"));
        candidates.push(PathBuf::from(&pf).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// Fetches public TikTok profile stats using a local Chromium/Edge headless DOM dump.
/// Never attempts to bypass CAPTCHAs; reports cleanly if TikTok gates the request.
pub async fn fetch_tiktok_public_stats(
    url: &str,
    profile_dir: &Path,
) -> Result<FetchedTikTokProfile> {
    let _guard = fetch_lock().lock().await;
    let browser = find_local_chromium_browser().ok_or_else(|| {
        anyhow!("Chrome or Edge browser not found on this machine for TikTok profile refresh")
    })?;
    std::fs::create_dir_all(profile_dir)?;

    let mut cmd = tokio::process::Command::new(&browser);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--disable-sync",
        "--mute-audio",
        "--hide-scrollbars",
        "--window-size=1280,900",
        "--virtual-time-budget=10000",
        &format!("--user-data-dir={}", profile_dir.to_string_lossy()),
        &format!("--user-agent={}", BROWSER_UA),
        "--dump-dom",
        url,
    ]);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(0x08000000);
    }

    let output = tokio::time::timeout(std::time::Duration::from_secs(35), cmd.output())
        .await
        .map_err(|_| anyhow!("Browser timed out while loading TikTok profile page"))??;

    let html = String::from_utf8_lossy(&output.stdout);
    parse_tiktok_profile_html(&html)
}

/// Appends or replaces today's snapshot in channel history (keeping up to HISTORY_LIMIT days).
pub fn upsert_daily_snapshot(
    history: &mut Vec<TikTokStatSnapshot>,
    followers: u64,
    following: u64,
    hearts: u64,
    videos: u64,
) {
    let now = chrono::Local::now();
    let day = now.format("%Y-%m-%d").to_string();
    let entry = TikTokStatSnapshot {
        day: day.clone(),
        at: now.to_rfc3339(),
        followers,
        following,
        hearts,
        videos,
    };
    history.retain(|h| h.day != day);
    history.push(entry);
    history.sort_by(|a, b| a.day.cmp(&b.day));
    if history.len() > HISTORY_LIMIT {
        let drain_n = history.len() - HISTORY_LIMIT;
        history.drain(0..drain_n);
    }
}
