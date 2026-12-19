use crate::models::*;
use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn make_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Discovers an external executable by checking explicit config path, local binary dirs,
/// legacy TikTok_Tool_Pro sibling folder, and system PATH.
pub fn find_binary(explicit: &str, names: &[&str]) -> Option<String> {
    if !explicit.trim().is_empty() {
        let p = PathBuf::from(explicit.trim());
        if p.exists() && p.is_file() {
            return Some(p.to_string_lossy().to_string());
        }
    }

    // Check relative to executable and current working directory
    let mut local_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            local_dirs.push(dir.to_path_buf());
            local_dirs.push(dir.join("bin"));
            local_dirs.push(dir.join("tools"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        local_dirs.push(cwd.clone());
        local_dirs.push(cwd.join("bin"));
        local_dirs.push(cwd.join("tools"));
        if let Some(parent) = cwd.parent() {
            local_dirs.push(parent.join("TikTok_Tool_Pro").join("TikTok_Tool_Pro"));
        }
    }

    for dir in &local_dirs {
        for name in names {
            let candidate = dir.join(name);
            if candidate.exists() && candidate.is_file() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
    }

    // Search system PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.exists() && candidate.is_file() {
                    return Some(candidate.to_string_lossy().to_string());
                }
            }
        }
    }

    None
}

pub fn resolve_ffmpeg(config: &AppConfig) -> Option<String> {
    find_binary(&config.paths.ffmpeg_path, &["ffmpeg.exe", "ffmpeg"])
}

pub fn resolve_ffprobe(config: &AppConfig) -> Option<String> {
    find_binary(&config.paths.ffprobe_path, &["ffprobe.exe", "ffprobe"])
}

pub fn resolve_yt_dlp(config: &AppConfig) -> Option<String> {
    find_binary(&config.paths.yt_dlp_path, &["yt-dlp.exe", "yt-dlp"])
}

pub fn resolve_whisper_cli(config: &AppConfig) -> Option<String> {
    find_binary(
        &config.paths.whisper_cli_path,
        &["whisper-cli.exe", "whisper.exe", "main.exe", "whisper-cli"],
    )
}

/// Probes available hardware and software video encoders by testing a tiny 1-frame null encode.
pub async fn probe_tool_status(config: &AppConfig) -> ToolStatus {
    let ffmpeg = resolve_ffmpeg(config).unwrap_or_default();
    let ffprobe = resolve_ffprobe(config).unwrap_or_default();
    let yt_dlp = resolve_yt_dlp(config).unwrap_or_default();
    let whisper = resolve_whisper_cli(config).unwrap_or_default();

    let candidates = [
        ("h264_nvenc", "NVIDIA NVENC H.264 (GPU)", true),
        ("hevc_nvenc", "NVIDIA NVENC HEVC/H.265 (GPU)", true),
        ("h264_qsv", "Intel QuickSync H.264 (GPU)", true),
        ("h264_amf", "AMD AMF H.264 (GPU)", true),
        ("libx264", "x264 Software H.264 (CPU)", false),
    ];

    let mut encoders = Vec::new();
    let mut recommended = "libx264".to_string();

    if !ffmpeg.is_empty() {
        for (id, name, is_hw) in candidates {
            let ok = test_ffmpeg_encoder(&ffmpeg, id).await;
            if ok && recommended == "libx264" && is_hw {
                recommended = id.to_string();
            }
            encoders.push(EncoderInfo {
                id: id.to_string(),
                name: name.to_string(),
                hardware: is_hw,
                available: ok,
            });
        }
    }

    ToolStatus {
        ffmpeg_ok: !ffmpeg.is_empty(),
        ffmpeg_path: ffmpeg,
        ffprobe_ok: !ffprobe.is_empty(),
        ffprobe_path: ffprobe,
        yt_dlp_ok: !yt_dlp.is_empty(),
        yt_dlp_path: yt_dlp,
        whisper_ok: !whisper.is_empty(),
        whisper_path: whisper,
        encoders,
        recommended_encoder: recommended,
    }
}

async fn test_ffmpeg_encoder(ffmpeg_path: &str, encoder: &str) -> bool {
    let output = make_command(ffmpeg_path)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=256x256:d=0.1",
            "-frames:v",
            "1",
            "-c:v",
            encoder,
            "-f",
            "null",
            "-",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;

    matches!(output, Ok(st) if st.success())
}

pub async fn probe_media(ffprobe_path: &str, input_path: &Path) -> Result<MediaInfo> {
    let output = make_command(ffprobe_path)
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            &input_path.to_string_lossy(),
        ])
        .output()
        .await
        .context("Failed to execute ffprobe")?;

    if !output.status.success() {
        return Err(anyhow!("ffprobe failed for {}", input_path.display()));
    }

    let val: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    let duration_sec = val
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|d| d.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let mut width = 1920u32;
    let mut height = 1080u32;
    let mut fps = 30.0f64;
    let mut has_audio = false;

    if let Some(streams) = val.get("streams").and_then(|s| s.as_array()) {
        for stream in streams {
            let codec_type = stream
                .get("codec_type")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if codec_type == "video" {
                if let Some(w) = stream.get("width").and_then(|v| v.as_u64()) {
                    width = w as u32;
                }
                if let Some(h) = stream.get("height").and_then(|v| v.as_u64()) {
                    height = h as u32;
                }
                if let Some(rate) = stream.get("avg_frame_rate").and_then(|v| v.as_str()) {
                    if let Some((num_s, den_s)) = rate.split_once('/') {
                        let num: f64 = num_s.parse().unwrap_or(30.0);
                        let den: f64 = den_s.parse().unwrap_or(1.0);
                        if den > 0.0 && num > 0.0 {
                            fps = num / den;
                        }
                    }
                }
            } else if codec_type == "audio" {
                has_audio = true;
            }
        }
    }

    Ok(MediaInfo {
        duration_sec,
        width,
        height,
        fps,
        has_audio,
    })
}

pub fn is_url(source: &str) -> bool {
    let s = source.trim().to_lowercase();
    s.starts_with("http://") || s.starts_with("https://")
}

/// Manages per-URL deduplicated download locks so concurrent workers never download the same URL twice.
#[derive(Default)]
pub struct DownloadManager {
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl DownloadManager {
    fn lock_for(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut guard = self.locks.lock();
        guard
            .entry(key.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    pub async fn ensure_source_video<F>(
        &self,
        source: &str,
        config: &AppConfig,
        cache_dir: &Path,
        mut on_progress: F,
    ) -> Result<PathBuf>
    where
        F: FnMut(f32, String),
    {
        let trimmed = source.trim();
        if !is_url(trimmed) {
            let local = PathBuf::from(trimmed);
            if local.exists() && local.is_file() {
                return Ok(local);
            }
            return Err(anyhow!("Local source video not found: {}", trimmed));
        }

        std::fs::create_dir_all(cache_dir)?;

        let mut hasher = Sha256::new();
        hasher.update(trimmed.as_bytes());
        let hash = hex::encode(hasher.finalize());
        let short_hash = &hash[..16];

        let url_lock = self.lock_for(short_hash);
        let _permit = url_lock.lock().await;

        // Check existing cached file first
        for ext in ["mp4", "mkv", "webm", "mov"] {
            let cached = cache_dir.join(format!("src_{}.{}", short_hash, ext));
            if cached.exists() && cached.metadata().map(|m| m.len() > 10_000).unwrap_or(false) {
                on_progress(100.0, format!("Cache hit: {}", cached.display()));
                return Ok(cached);
            }
        }

        let yt_dlp = resolve_yt_dlp(config)
            .ok_or_else(|| anyhow!("yt-dlp executable not found. Configure path in Settings."))?;
        let ffmpeg = resolve_ffmpeg(config);

        let target_template = cache_dir
            .join(format!("src_{}.%(ext)s", short_hash))
            .to_string_lossy()
            .to_string();

        let mut args = vec![
            "--newline".to_string(),
            "--no-playlist".to_string(),
            "-f".to_string(),
            config.yt_dlp.format_selector.clone(),
            "--merge-output-format".to_string(),
            "mp4".to_string(),
            "--concurrent-fragments".to_string(),
            config.yt_dlp.concurrent_fragments.max(1).to_string(),
            "-o".to_string(),
            target_template,
        ];

        if let Some(ref ff) = ffmpeg {
            if let Some(dir) = Path::new(ff).parent() {
                args.push("--ffmpeg-location".into());
                args.push(dir.to_string_lossy().to_string());
            }
        }
        if !config.yt_dlp.cookies_file.trim().is_empty() {
            args.push("--cookies".into());
            args.push(config.yt_dlp.cookies_file.trim().to_string());
        } else if !config.yt_dlp.cookies_browser.trim().is_empty() {
            args.push("--cookies-from-browser".into());
            args.push(config.yt_dlp.cookies_browser.trim().to_string());
        }
        if !config.yt_dlp.proxy.trim().is_empty() {
            args.push("--proxy".into());
            args.push(config.yt_dlp.proxy.trim().to_string());
        }

        args.push(trimmed.to_string());

        on_progress(0.0, format!("Downloading source video via yt-dlp..."));

        let mut child = make_command(&yt_dlp)
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Failed to launch yt-dlp")?;

        let pct_re = regex::Regex::new(r"(\d+(?:\.\d+)?)%").unwrap();
        if let Some(stdout) = child.stdout.take() {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if let Some(caps) = pct_re.captures(&line) {
                    if let Ok(pct) = caps[1].parse::<f32>() {
                        on_progress(pct.clamp(0.0, 100.0), line);
                    }
                }
            }
        }

        let status = child.wait().await?;
        if !status.success() {
            let mut err_msg = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                use tokio::io::AsyncReadExt;
                let _ = stderr.read_to_string(&mut err_msg).await;
            }
            // Rollback any partial/corrupt files left by the failed download attempt
            cleanup_partial_downloads(cache_dir, &format!("src_{}", short_hash));
            return Err(anyhow!(
                "yt-dlp download failed (exit {:?}): {}",
                status.code(),
                err_msg.lines().last().unwrap_or("unknown error")
            ));
        }

        for ext in ["mp4", "mkv", "webm", "mov"] {
            let cached = cache_dir.join(format!("src_{}.{}", short_hash, ext));
            if cached.exists() {
                on_progress(100.0, format!("Downloaded: {}", cached.display()));
                return Ok(cached);
            }
        }

        cleanup_partial_downloads(cache_dir, &format!("src_{}", short_hash));
        Err(anyhow!(
            "yt-dlp finished but cached video file was not found in {}",
            cache_dir.display()
        ))
    }
}

/// Deletes any incomplete or temporary files matching a prefix after a failed download (clean rollback).
pub fn cleanup_partial_downloads(dir: &Path, prefix: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            if name.starts_with(prefix) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}

fn extract_youtube_video_id(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if let Some(idx) = trimmed.find("youtu.be/") {
        let rest = &trimmed[idx + 9..];
        let id = rest.split(['?', '&', '/']).next().unwrap_or("");
        if id.len() >= 6 {
            return Some(id.to_string());
        }
    }
    if let Some(idx) = trimmed.find("v=") {
        let rest = &trimmed[idx + 2..];
        let id = rest.split(['&', '#', '/']).next().unwrap_or("");
        if id.len() >= 6 {
            return Some(id.to_string());
        }
    }
    if let Some(idx) = trimmed.find("/shorts/") {
        let rest = &trimmed[idx + 8..];
        let id = rest.split(['?', '&', '/']).next().unwrap_or("");
        if id.len() >= 6 {
            return Some(id.to_string());
        }
    }
    None
}

fn parse_json3_transcript(raw: &str) -> String {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return String::new();
    };
    let Some(events) = val.get("events").and_then(|v| v.as_array()) else {
        return String::new();
    };
    let mut lines = Vec::new();
    let mut last_text = String::new();
    for ev in events {
        let Some(segs) = ev.get("segs").and_then(|v| v.as_array()) else {
            continue;
        };
        let mut combined = String::new();
        for s in segs {
            if let Some(u) = s.get("utf8").and_then(|v| v.as_str()) {
                combined.push_str(u);
            }
        }
        let cleaned = combined.split_whitespace().collect::<Vec<_>>().join(" ");
        if cleaned.is_empty() || cleaned == last_text {
            continue;
        }
        last_text = cleaned.clone();
        let ms = ev.get("tStartMs").and_then(|v| v.as_u64()).unwrap_or(0);
        let total_sec = ms / 1000;
        let m = total_sec / 60;
        let s = total_sec % 60;
        lines.push(format!("[{}:{:02}] {}", m, s, cleaned));
    }
    lines.join("\n")
}

fn map_language_to_iso(lang: &str) -> Option<&'static str> {
    let low = lang.trim().to_lowercase();
    match low.as_str() {
        "vi" | "vietnamese" | "tiếng việt" | "tieng viet" => Some("vi"),
        "en" | "english" | "tiếng anh" => Some("en"),
        "es" | "spanish" | "tây ban nha" | "tay ban nha" => Some("es"),
        "fr" | "french" | "tiếng pháp" => Some("fr"),
        "pt" | "portuguese" => Some("pt"),
        "zh" | "chinese" => Some("zh"),
        "ja" | "japanese" => Some("ja"),
        "ko" | "korean" => Some("ko"),
        _ => None,
    }
}

fn pick_best_caption_track<'a>(
    tracks: &'a [serde_json::Value],
    prefer_lang: &str,
) -> Option<&'a serde_json::Value> {
    let mut prefer = Vec::new();
    if let Some(iso) = map_language_to_iso(prefer_lang) {
        prefer.push(iso);
    }
    for l in ["vi", "en", "es"] {
        if !prefer.contains(&l) {
            prefer.push(l);
        }
    }
    prefer
        .iter()
        .find_map(|code| {
            tracks.iter().find(|t| {
                t.get("languageCode")
                    .and_then(|v| v.as_str())
                    .map(|lc| {
                        let low = lc.to_lowercase();
                        low == *code || low.starts_with(&format!("{}-", code))
                    })
                    .unwrap_or(false)
            })
        })
        .or_else(|| tracks.first())
}

/// Ultra-fast Tier-1 transcript fetch via YouTube InnerTube ANDROID player API (~1-2s, no yt-dlp needed).
async fn fetch_transcript_innertube_android(url: &str, prefer_lang: &str) -> Result<String> {
    let vid = extract_youtube_video_id(url)
        .ok_or_else(|| anyhow!("Not a recognized YouTube video URL"))?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()?;

    let payload = serde_json::json!({
        "context": {
            "client": {
                "clientName": "ANDROID",
                "clientVersion": "20.10.38",
                "hl": "en",
                "gl": "US"
            }
        },
        "videoId": vid
    });

    let resp: serde_json::Value = client
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header(
            "User-Agent",
            "com.google.android.youtube/20.10.38 (Linux; U; Android 14)",
        )
        .header("Content-Type", "application/json")
        .json(&payload)
        .send()
        .await?
        .json()
        .await?;

    let tracks = resp
        .get("captions")
        .and_then(|c| c.get("playerCaptionsTracklistRenderer"))
        .and_then(|r| r.get("captionTracks"))
        .and_then(|t| t.as_array())
        .ok_or_else(|| anyhow!("No captionTracks in InnerTube response"))?;

    let chosen = pick_best_caption_track(tracks, prefer_lang)
        .ok_or_else(|| anyhow!("No usable caption track"))?;
    let base_url = chosen
        .get("baseUrl")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("Caption track missing baseUrl"))?;

    let sep = if base_url.contains('?') { '&' } else { '?' };
    let cap_url = format!("{}{}fmt=json3", base_url, sep);

    let cap_body = client
        .get(&cap_url)
        .header(
            "User-Agent",
            "com.google.android.youtube/20.10.38 (Linux; U; Android 14)",
        )
        .send()
        .await?
        .text()
        .await?;

    let transcript = parse_json3_transcript(&cap_body);
    if transcript.trim().len() < 40 {
        return Err(anyhow!("InnerTube caption body was empty"));
    }
    Ok(transcript)
}

/// Fetches a timestamped transcript from a YouTube URL.
/// Tier 1: Ultra-fast InnerTube ANDROID API (~1-2s).
/// Tier 2: yt-dlp web_safari fallback (for cookies/restricted videos).
pub async fn fetch_url_transcript(url: &str, lang: &str, config: &AppConfig) -> Result<String> {
    if let Ok(fast) = fetch_transcript_innertube_android(url, lang).await {
        return Ok(fast);
    }

    let yt_dlp = resolve_yt_dlp(config)
        .ok_or_else(|| anyhow!("yt-dlp executable not found. Configure path in Settings."))?;

    let tmp_dir = std::env::temp_dir().join(format!("tt_sub_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir)?;

    let iso_pref = map_language_to_iso(lang).unwrap_or("en");
    let lang_groups: Vec<String> = vec![format!("{},en,vi,es", iso_pref), iso_pref.to_string()];

    let mut found_path: Option<PathBuf> = None;
    let mut last_stderr = String::new();

    for sub_langs in lang_groups {
        let out_tmpl = tmp_dir.join("sub.%(ext)s").to_string_lossy().to_string();
        let mut args = vec![
            "--skip-download".to_string(),
            "--write-subs".to_string(),
            "--write-auto-subs".to_string(),
            "--sub-langs".to_string(),
            sub_langs,
            "--sub-format".to_string(),
            "json3/vtt/srt/best".to_string(),
            "--extractor-args".to_string(),
            "youtube:player_client=default,web_safari".to_string(),
            "--no-playlist".to_string(),
            "--no-warnings".to_string(),
            "-o".to_string(),
            out_tmpl,
        ];

        if !config.yt_dlp.cookies_file.trim().is_empty() {
            args.push("--cookies".into());
            args.push(config.yt_dlp.cookies_file.trim().to_string());
        } else if !config.yt_dlp.cookies_browser.trim().is_empty() {
            args.push("--cookies-from-browser".into());
            args.push(config.yt_dlp.cookies_browser.trim().to_string());
        }
        if !config.yt_dlp.proxy.trim().is_empty() {
            args.push("--proxy".into());
            args.push(config.yt_dlp.proxy.trim().to_string());
        }
        args.push(url.trim().to_string());

        let output = make_command(&yt_dlp).args(&args).output().await?;
        last_stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if let Ok(entries) = std::fs::read_dir(&tmp_dir) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|ext| {
                            ext.eq_ignore_ascii_case("json3")
                                || ext.eq_ignore_ascii_case("vtt")
                                || ext.eq_ignore_ascii_case("srt")
                        })
                        .unwrap_or(false)
                })
                .collect();
            candidates.sort();
            if let Some(first) = candidates.into_iter().next() {
                found_path = Some(first);
                break;
            }
        }
    }

    let result = if let Some(sub_path) = found_path {
        let raw = std::fs::read_to_string(&sub_path)?;
        let is_json3 = sub_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("json3"))
            .unwrap_or(false);
        let parsed = if is_json3 {
            parse_json3_transcript(&raw)
        } else {
            compact_vtt_to_transcript(&raw)
        };
        if parsed.trim().is_empty() {
            Err(anyhow!("Downloaded subtitle file was empty"))
        } else {
            Ok(parsed)
        }
    } else {
        Err(anyhow!(
            "No subtitles available for URL. Details: {}",
            last_stderr.lines().last().unwrap_or("none")
        ))
    };

    let _ = std::fs::remove_dir_all(&tmp_dir);
    result
}

/// Converts raw VTT/SRT subtitle text into compact timestamped lines for Gemini context efficiency.
fn compact_vtt_to_transcript(raw: &str) -> String {
    let time_re = regex::Regex::new(r"(\d{2}:\d{2}:\d{2})[.,]\d+\s*-->").unwrap();
    let tag_re = regex::Regex::new(r"<[^>]+>").unwrap();

    let mut out = Vec::new();
    let mut current_ts = String::new();
    let mut last_line = String::new();

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("WEBVTT")
            || line.starts_with("Kind:")
            || line.starts_with("Language:")
            || line.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        if let Some(caps) = time_re.captures(line) {
            let ts = &caps[1];
            // Strip leading 00: if under 1 hour
            current_ts = if let Some(rest) = ts.strip_prefix("00:") {
                rest.to_string()
            } else {
                ts.to_string()
            };
            continue;
        }
        let cleaned = tag_re.replace_all(line, "").trim().to_string();
        if cleaned.is_empty() || cleaned == last_line {
            continue;
        }
        last_line = cleaned.clone();
        if !current_ts.is_empty() {
            out.push(format!("[{}] {}", current_ts, cleaned));
        } else {
            out.push(cleaned);
        }
    }

    out.join("\n")
}
