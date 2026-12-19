use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub const DEFAULT_GITHUB_REPO: &str = "hoangduytn1703/tiktok-studio-rs";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_notes: String,
    pub pub_date: String,
    pub download_url: String,
    pub sha256: Option<String>,
    pub size_bytes: u64,
    pub release_page_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f32,
}

#[derive(Debug, Deserialize)]
struct ReleaseManifest {
    version: String,
    #[serde(default)]
    pub_date: String,
    #[serde(default)]
    notes: String,
    url: String,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    size_bytes: u64,
}

/// Parses a semantic version string such as "v1.2.3" or "1.2.3-beta" into (major, minor, patch).
pub fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let clean = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("");
    let mut parts = clean.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn build_http_client(timeout_sec: u64) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(format!("TikTok-Studio-RS/{}", CURRENT_VERSION))
        .timeout(Duration::from_secs(timeout_sec))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| anyhow!("HTTP client error: {}", e))
}

/// Removes leftover backup executable created by a previous self-update run.
pub fn cleanup_old_update_backup() {
    if let Ok(exe) = std::env::current_exe() {
        let bak = PathBuf::from(format!("{}.bak", exe.to_string_lossy()));
        if bak.is_file() {
            let _ = std::fs::remove_file(&bak);
        }
        if let Some(dir) = exe.parent() {
            let staged = dir.join("tiktok-studio-rs.update.exe");
            if staged.is_file() {
                let _ = std::fs::remove_file(&staged);
            }
        }
    }
}

/// Checks GitHub Releases for a newer version of TikTok Studio RS.
/// Primary path reads releases/latest/download/latest.json (CDN, no API rate limit).
/// Fallback path queries GitHub REST API releases/latest.
pub async fn check_for_updates(repo_override: Option<&str>) -> Result<UpdateCheckResult> {
    let repo = repo_override
        .map(|s| s.trim().trim_matches('/'))
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_GITHUB_REPO);

    let client = build_http_client(15)?;
    let release_page_url = format!("https://github.com/{}/releases/latest", repo);

    // Tier 1: Direct manifest on GitHub Release CDN (fast, unthrottled)
    let manifest_url = format!(
        "https://github.com/{}/releases/latest/download/latest.json",
        repo
    );
    if let Ok(resp) = client
        .get(&manifest_url)
        .header("Accept", "application/json")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(doc) = resp.json::<ReleaseManifest>().await {
                let latest_ver = doc.version.trim().trim_start_matches(['v', 'V']).to_string();
                if !latest_ver.is_empty() && !doc.url.trim().is_empty() {
                    return Ok(UpdateCheckResult {
                        current_version: CURRENT_VERSION.to_string(),
                        has_update: is_newer_version(CURRENT_VERSION, &latest_ver),
                        latest_version: latest_ver,
                        release_notes: doc.notes,
                        pub_date: doc.pub_date,
                        download_url: doc.url,
                        sha256: doc.sha256.filter(|s| !s.trim().is_empty()),
                        size_bytes: doc.size_bytes,
                        release_page_url,
                    });
                }
            }
        }
    }

    // Tier 2: GitHub REST API releases/latest fallback
    let api_url = format!("https://api.github.com/repos/{}/releases/latest", repo);
    let resp = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| anyhow!("Failed to reach GitHub Releases: {}", e))?;

    if resp.status().as_u16() == 404 {
        return Err(anyhow!(
            "No published GitHub Release found yet for {}",
            repo
        ));
    }
    if !resp.status().is_success() {
        return Err(anyhow!(
            "GitHub Releases returned HTTP {}",
            resp.status().as_u16()
        ));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| anyhow!("Invalid GitHub Release JSON: {}", e))?;

    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    if tag.is_empty() {
        return Err(anyhow!("Release tag_name is missing"));
    }

    let notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let pub_date = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let html_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(&release_page_url)
        .to_string();

    let mut download_url = String::new();
    let mut size_bytes = 0u64;
    if let Some(assets) = json.get("assets").and_then(|v| v.as_array()) {
        for asset in assets {
            let name = asset
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_lowercase();
            if name.ends_with(".exe") {
                download_url = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                size_bytes = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                break;
            }
        }
    }

    if download_url.is_empty() {
        return Err(anyhow!(
            "Release v{} does not contain a Windows .exe asset",
            tag
        ));
    }

    Ok(UpdateCheckResult {
        current_version: CURRENT_VERSION.to_string(),
        has_update: is_newer_version(CURRENT_VERSION, &tag),
        latest_version: tag,
        release_notes: notes,
        pub_date,
        download_url,
        sha256: None,
        size_bytes,
        release_page_url: html_url,
    })
}

fn emit_progress(app: &AppHandle, stage: &str, downloaded: u64, total: u64) {
    let pct = if total > 0 {
        ((downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
    } else {
        0.0
    };
    let _ = app.emit(
        "update-progress",
        UpdateProgressEvent {
            stage: stage.to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total,
            percent: pct,
        },
    );
}

/// Downloads the updated portable executable, verifies optional SHA-256 checksum,
/// and spawns a detached Windows swapper script that atomically replaces the running exe and restarts.
pub async fn download_and_install_update(
    app: &AppHandle,
    download_url: &str,
    expected_sha256: Option<&str>,
) -> Result<String> {
    let url = download_url.trim();
    if !url.starts_with("https://") {
        return Err(anyhow!("Update download URL must use HTTPS"));
    }

    let current_exe =
        std::env::current_exe().map_err(|e| anyhow!("Cannot resolve current exe path: {}", e))?;
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| anyhow!("Cannot resolve executable directory"))?;

    let staged_exe = exe_dir.join("tiktok-studio-rs.update.exe");
    let _ = std::fs::remove_file(&staged_exe);

    emit_progress(app, "downloading", 0, 0);

    let client = build_http_client(300)?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| anyhow!("Failed to download update: {}", e))?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "Update download failed with HTTP {}",
            resp.status().as_u16()
        ));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(&staged_exe)
        .map_err(|e| anyhow!("Cannot write update file next to executable: {}", e))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_emit = std::time::Instant::now();

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| anyhow!("Stream interrupted during download: {}", e))?
    {
        file.write_all(&chunk)?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            emit_progress(app, "downloading", downloaded, total_bytes);
            last_emit = std::time::Instant::now();
        }
    }
    file.flush()?;
    drop(file);

    if downloaded < 100_000 {
        let _ = std::fs::remove_file(&staged_exe);
        return Err(anyhow!(
            "Downloaded binary is unexpectedly small ({} bytes)",
            downloaded
        ));
    }

    emit_progress(app, "verifying", downloaded, downloaded.max(total_bytes));
    let actual_sha = hex::encode(hasher.finalize());
    if let Some(exp) = expected_sha256.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !actual_sha.eq_ignore_ascii_case(exp) {
            let _ = std::fs::remove_file(&staged_exe);
            return Err(anyhow!(
                "SHA-256 verification failed (expected {}, got {})",
                exp,
                actual_sha
            ));
        }
    }

    emit_progress(app, "applying", downloaded, downloaded.max(total_bytes));
    spawn_windows_swap_script(&current_exe, &staged_exe)?;

    let app_clone = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(450));
        app_clone.exit(0);
    });

    Ok("Update verified and staged. Restarting application...".to_string())
}

fn spawn_windows_swap_script(current_exe: &Path, staged_exe: &Path) -> Result<()> {
    let pid = std::process::id();
    let bat_path = std::env::temp_dir().join(format!(
        "tt_studio_rs_updater_{}.cmd",
        uuid::Uuid::new_v4()
    ));

    let cur_str = current_exe.to_string_lossy();
    let stg_str = staged_exe.to_string_lossy();
    let bak_str = format!("{}.bak", cur_str);

    // Wait for current process exit, atomically swap binary with rollback safety, relaunch, and self-delete
    let script = format!(
        "@echo off\r\n\
setlocal\r\n\
set \"PID={pid}\"\r\n\
set \"CUR={cur}\"\r\n\
set \"STG={stg}\"\r\n\
set \"BAK={bak}\"\r\n\
set /a TRIES=0\r\n\
:waitloop\r\n\
tasklist /FI \"PID eq %PID%\" 2>nul | find \"%PID%\" >nul\r\n\
if not errorlevel 1 (\r\n\
  set /a TRIES+=1\r\n\
  if %TRIES% GEQ 40 goto do_swap\r\n\
  ping -n 2 127.0.0.1 >nul\r\n\
  goto waitloop\r\n\
)\r\n\
:do_swap\r\n\
if exist \"%BAK%\" del /F /Q \"%BAK%\" >nul 2>&1\r\n\
move /Y \"%CUR%\" \"%BAK%\" >nul 2>&1\r\n\
if errorlevel 1 (\r\n\
  ping -n 2 127.0.0.1 >nul\r\n\
  move /Y \"%CUR%\" \"%BAK%\" >nul 2>&1\r\n\
)\r\n\
move /Y \"%STG%\" \"%CUR%\" >nul 2>&1\r\n\
if errorlevel 1 (\r\n\
  if exist \"%BAK%\" move /Y \"%BAK%\" \"%CUR%\" >nul 2>&1\r\n\
  exit /b 1\r\n\
)\r\n\
start \"\" \"%CUR%\"\r\n\
ping -n 3 127.0.0.1 >nul\r\n\
if exist \"%BAK%\" del /F /Q \"%BAK%\" >nul 2>&1\r\n\
del /F /Q \"%~f0\" >nul 2>&1\r\n",
        pid = pid,
        cur = cur_str,
        stg = stg_str,
        bak = bak_str
    );

    std::fs::write(&bat_path, script)?;

    let mut cmd = std::process::Command::new("cmd.exe");
    cmd.args(["/C", &bat_path.to_string_lossy()]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.spawn()
        .map_err(|e| anyhow!("Failed to launch Windows updater helper: {}", e))?;
    Ok(())
}
