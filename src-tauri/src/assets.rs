use crate::compat::{is_audio_extension, is_image_extension, is_video_extension};
use crate::media::{make_command, resolve_ffmpeg};
use crate::models::{AppConfig, AssetItem};
use anyhow::{anyhow, Result};
use base64::Engine;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn extract_numeric_index(stem: &str) -> Option<String> {
    let s = stem.trim();
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
        return Some(s.to_string());
    }
    let lower = s.to_lowercase();
    for prefix in ["bg_", "v_", "i_"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return Some(rest.to_string());
            }
        }
    }
    None
}

/// Scans configured employee asset directory and root_map folders for backgrounds, hooks, outros,
/// split-screen retention clips, BGM tracks, and custom fonts.
pub fn scan_asset_library(config: &AppConfig) -> Vec<AssetItem> {
    let mut roots: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_roots = HashSet::new();

    if !config.employee_info.asset_dir.trim().is_empty() {
        let p = PathBuf::from(config.employee_info.asset_dir.trim());
        let key = p.to_string_lossy().to_lowercase();
        if p.is_dir() && seen_roots.insert(key) {
            let code = if config.employee_info.code.trim().is_empty() {
                "N".to_string()
            } else {
                config.employee_info.code.trim().to_string()
            };
            roots.push((code, p));
        }
    }

    for (code, dir_str) in &config.root_map {
        if dir_str.trim().is_empty() {
            continue;
        }
        let p = PathBuf::from(dir_str.trim());
        let key = p.to_string_lossy().to_lowercase();
        if p.is_dir() && seen_roots.insert(key) {
            roots.push((code.clone(), p));
        }
    }

    let mut items = Vec::new();
    let mut seen_files = HashSet::new();

    let dir_specs: &[(&str, &str)] = &[
        ("v", "bg_video"),
        ("video", "bg_video"),
        ("videos", "bg_video"),
        ("bg_video", "bg_video"),
        ("BG_VIDEO", "bg_video"),
        ("bg/v", "bg_video"),
        ("BG/V", "bg_video"),
        ("i", "bg_image"),
        ("img", "bg_image"),
        ("image", "bg_image"),
        ("images", "bg_image"),
        ("bg_image", "bg_image"),
        ("BG_IMAGE", "bg_image"),
        ("bg/i", "bg_image"),
        ("BG/I", "bg_image"),
        ("backgrounds", "bg_auto"),
        ("hooks", "hook"),
        ("hook", "hook"),
        ("HOOK", "hook"),
        ("HOOKS", "hook"),
        ("outros", "outro"),
        ("outro", "outro"),
        ("OUTRO", "outro"),
        ("OUTROS", "outro"),
        ("cta", "outro"),
        ("retention", "retention"),
        ("split", "retention"),
        ("gameplay", "retention"),
        ("RETENTION", "retention"),
        ("SPLIT", "retention"),
        ("bgm", "bgm"),
        ("music", "bgm"),
        ("audio", "bgm"),
        ("BGM", "bgm"),
        ("MUSIC", "bgm"),
        ("fonts", "font"),
        ("font", "font"),
        ("FONTS", "font"),
    ];

    for (root_code, root_dir) in roots {
        for (subdir, cat_hint) in dir_specs {
            let dir = root_dir.join(subdir);
            if !dir.is_dir() {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let path_str = p.to_string_lossy().to_string();
                let key = path_str.to_lowercase();
                if !seen_files.insert(key) {
                    continue;
                }

                let is_vid = is_video_extension(&p);
                let is_img = is_image_extension(&p);
                let is_aud = is_audio_extension(&p);
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let is_font = ext == "ttf" || ext == "otf";

                let category = match *cat_hint {
                    "bg_video" if is_vid => "bg_video",
                    "bg_image" if is_img => "bg_image",
                    "bg_auto" if is_vid => "bg_video",
                    "bg_auto" if is_img => "bg_image",
                    "hook" if is_vid => "hook",
                    "outro" if is_vid => "outro",
                    "retention" if is_vid => "retention",
                    "bgm" if is_aud => "bgm",
                    "font" if is_font => "font",
                    _ => continue,
                };

                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("asset")
                    .to_string();
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                let bg_code = if category == "bg_video" {
                    extract_numeric_index(stem).map(|idx| format!("{}.v.{}", root_code, idx))
                } else if category == "bg_image" {
                    extract_numeric_index(stem).map(|idx| format!("{}.i.{}", root_code, idx))
                } else {
                    None
                };

                let size_bytes = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                let mut hasher = Sha256::new();
                hasher.update(path_str.as_bytes());
                let id = hex::encode(hasher.finalize())[..12].to_string();

                items.push(AssetItem {
                    id,
                    category: category.to_string(),
                    name,
                    path: path_str,
                    bg_code,
                    size_bytes,
                    root_code: root_code.clone(),
                    is_video: is_vid,
                });
            }
        }
    }

    items.sort_by(|a, b| {
        a.category
            .cmp(&b.category)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    items
}

/// Generates or loads a cached JPEG thumbnail data URL (max 260px) for any image or video asset.
pub async fn get_asset_thumbnail(
    path: &Path,
    config: &AppConfig,
    cache_dir: &Path,
) -> Result<String> {
    if !path.is_file() {
        return Err(anyhow!("Asset file does not exist"));
    }

    let meta = std::fs::metadata(path)?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut hasher = Sha256::new();
    hasher.update(path.to_string_lossy().as_bytes());
    hasher.update(modified.to_le_bytes());
    hasher.update(meta.len().to_le_bytes());
    let key = hex::encode(hasher.finalize())[..16].to_string();

    let thumb_dir = cache_dir.join("thumb_cache");
    std::fs::create_dir_all(&thumb_dir)?;
    let thumb_path = thumb_dir.join(format!("{}.jpg", key));

    if !thumb_path.is_file() {
        if is_image_extension(path) {
            let p_clone = path.to_path_buf();
            let t_clone = thumb_path.clone();
            tokio::task::spawn_blocking(move || -> Result<()> {
                let img = image::open(&p_clone)?;
                let thumb = img.thumbnail(260, 260);
                thumb.to_rgb8().save_with_format(&t_clone, image::ImageFormat::Jpeg)?;
                Ok(())
            })
            .await
            .map_err(|e| anyhow!("Thumbnail task join error: {}", e))??;
        } else if is_video_extension(path) {
            let ffmpeg = resolve_ffmpeg(config).ok_or_else(|| anyhow!("FFmpeg not found"))?;
            let status = make_command(&ffmpeg)
                .args([
                    "-y",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-ss",
                    "0.5",
                    "-i",
                    &path.to_string_lossy(),
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=260:-2",
                    "-q:v",
                    "6",
                    &thumb_path.to_string_lossy(),
                ])
                .status()
                .await?;
            if !status.success() || !thumb_path.is_file() {
                let st2 = make_command(&ffmpeg)
                    .args([
                        "-y",
                        "-hide_banner",
                        "-loglevel",
                        "error",
                        "-i",
                        &path.to_string_lossy(),
                        "-frames:v",
                        "1",
                        "-vf",
                        "scale=260:-2",
                        "-q:v",
                        "6",
                        &thumb_path.to_string_lossy(),
                    ])
                    .status()
                    .await?;
                if !st2.success() || !thumb_path.is_file() {
                    return Err(anyhow!("Failed to extract video thumbnail"));
                }
            }
        } else {
            return Err(anyhow!("Asset type does not support visual thumbnails"));
        }
    }

    let bytes = std::fs::read(&thumb_path)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:image/jpeg;base64,{}", b64))
}

/// Initializes standard asset subdirectories (v, i, hooks, outros, retention, bgm, fonts).
pub fn init_asset_folders(base_dir: &Path) -> Result<Vec<String>> {
    let subdirs = ["v", "i", "hooks", "outros", "retention", "bgm", "fonts"];
    let mut created = Vec::new();
    std::fs::create_dir_all(base_dir)?;
    for sub in subdirs {
        let p = base_dir.join(sub);
        std::fs::create_dir_all(&p)?;
        created.push(p.to_string_lossy().to_string());
    }
    Ok(created)
}
