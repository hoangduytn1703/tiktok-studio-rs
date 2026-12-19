use crate::models::*;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyV1Json {
    pub url: String,
    #[serde(default)]
    pub title_top: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_choice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_override: Option<VideoTemplate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_ratio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_factor: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_sub: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_video: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outro_video: Option<String>,
    #[serde(default)]
    pub cuts: Vec<LegacyV1Cut>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyV1Cut {
    pub start: serde_json::Value,
    pub end: serde_json::Value,
    #[serde(default)]
    pub title_bottom: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyV2Json {
    #[serde(default)]
    pub version: String,
    pub source_video: String,
    #[serde(default)]
    pub crop_ratio: Option<String>,
    #[serde(default)]
    pub hook_video: Option<String>,
    #[serde(default)]
    pub bg_code: Option<String>,
    #[serde(default)]
    pub speed_factor: Option<f64>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub top_content: String,
    #[serde(default)]
    pub bot_content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<LegacyStyleRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_override: Option<VideoTemplate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outro_video: Option<String>,
    #[serde(default)]
    pub auto_sub: bool,
    #[serde(default)]
    pub parts: Vec<LegacyV2Part>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyV2Part {
    pub start: serde_json::Value,
    pub end: serde_json::Value,
    #[serde(default)]
    pub flip: bool,
}

pub fn parse_timestamp_value(val: &serde_json::Value) -> Result<f64> {
    match val {
        serde_json::Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| anyhow!("Invalid numeric timestamp")),
        serde_json::Value::String(s) => parse_timestamp_str(s),
        _ => Err(anyhow!("Unsupported timestamp value type")),
    }
}

pub fn parse_timestamp_str(raw: &str) -> Result<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(0.0);
    }
    if let Ok(sec) = s.parse::<f64>() {
        return Ok(sec.max(0.0));
    }
    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        2 => {
            let m: f64 = parts[0].trim().parse().context("Invalid minutes")?;
            let sec: f64 = parts[1].trim().parse().context("Invalid seconds")?;
            Ok((m * 60.0 + sec).max(0.0))
        }
        3 => {
            let h: f64 = parts[0].trim().parse().context("Invalid hours")?;
            let m: f64 = parts[1].trim().parse().context("Invalid minutes")?;
            let sec: f64 = parts[2].trim().parse().context("Invalid seconds")?;
            Ok((h * 3600.0 + m * 60.0 + sec).max(0.0))
        }
        _ => Err(anyhow!("Unrecognized timestamp format: {}", s)),
    }
}

pub fn format_timestamp_mmss(sec: f64) -> String {
    let total = sec.max(0.0).round() as u64;
    let hours = total / 3600;
    let mins = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{:02}:{:02}:{:02}", hours, mins, secs)
    } else {
        format!("{:02}:{:02}", mins, secs)
    }
}

pub fn parse_job_json_str(
    content: &str,
    default_name: &str,
    source_path: Option<String>,
) -> Result<RenderJob> {
    let val: serde_json::Value =
        serde_json::from_str(content).context("Failed to parse JSON job file")?;

    // Check V3 native format first
    if val.get("source_format").is_some() && val.get("template_id").is_some() {
        let mut job: RenderJob = serde_json::from_value(val)?;
        if job.id.is_empty() {
            job.id = uuid::Uuid::new_v4().to_string();
        }
        if job.name.is_empty() {
            job.name = default_name.to_string();
        }
        job.source_json_path = source_path;
        job.status = JobStatus::Pending;
        job.progress = 0.0;
        job.stage = "Queued".into();
        job.total_parts = if job.concat_cuts {
            1
        } else {
            job.cuts.len().max(1)
        };
        return Ok(job);
    }

    // Check Legacy V2 format
    let is_v2 = val
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.eq_ignore_ascii_case("v2"))
        .unwrap_or(false)
        || (val.get("source_video").is_some() && val.get("parts").is_some());

    if is_v2 {
        let v2: LegacyV2Json = serde_json::from_value(val)?;
        let mut cuts = Vec::new();
        for p in &v2.parts {
            let start_sec = parse_timestamp_value(&p.start).unwrap_or(0.0);
            let end_sec = parse_timestamp_value(&p.end).unwrap_or(start_sec + 30.0);
            if end_sec > start_sec {
                cuts.push(CutSegment {
                    start_sec,
                    end_sec,
                    title_bottom: v2.bot_content.clone(),
                    flip: p.flip,
                    speed_override: None,
                });
            }
        }
        if cuts.is_empty() {
            return Err(anyhow!("V2 job contains no valid time segments"));
        }
        let template_id = v2.template.unwrap_or_else(|| "tem2".to_string());
        let mut job = RenderJob::default();
        job.name = default_name.to_string();
        job.source_format = "v2".into();
        job.source_json_path = source_path;
        job.source_video = v2.source_video;
        job.template_id = template_id;
        job.template_override = v2.template_override;
        job.channel_id = v2.channel_id.filter(|s| !s.trim().is_empty());
        job.bg_code = v2.bg_code;
        job.hook_video = v2.hook_video.filter(|s| !s.trim().is_empty());
        job.outro_video = v2.outro_video.filter(|s| !s.trim().is_empty());
        job.crop_ratio = v2.crop_ratio;
        job.speed_factor = v2.speed_factor.unwrap_or(1.0).clamp(0.25, 4.0);
        job.auto_sub = v2.auto_sub;
        job.title_top = v2.top_content;
        job.title_bottom = v2.bot_content;
        if let Some(style) = v2.style {
            job.legacy_font = Some(style.font);
            job.legacy_text_color = Some(style.color);
            job.legacy_bg_color = Some(style.bg);
        } else {
            job.legacy_font = None;
            job.legacy_text_color = None;
            job.legacy_bg_color = None;
        }
        job.cuts = cuts;
        job.concat_cuts = true;
        job.total_parts = 1;
        return Ok(job);
    }

    // Check Legacy V1 format
    if val.get("url").is_some() && val.get("cuts").is_some() {
        let v1: LegacyV1Json = serde_json::from_value(val)?;
        let mut cuts = Vec::new();
        for c in &v1.cuts {
            let start_sec = parse_timestamp_value(&c.start).unwrap_or(0.0);
            let end_sec = parse_timestamp_value(&c.end).unwrap_or(start_sec + 30.0);
            if end_sec > start_sec {
                cuts.push(CutSegment {
                    start_sec,
                    end_sec,
                    title_bottom: c.title_bottom.clone(),
                    flip: false,
                    speed_override: None,
                });
            }
        }
        if cuts.is_empty() {
            return Err(anyhow!("V1 job contains no valid cut segments"));
        }
        let mut job = RenderJob::default();
        job.name = default_name.to_string();
        job.source_format = "v1".into();
        job.source_json_path = source_path;
        job.source_video = v1.url;
        job.template_id = v1
            .template_id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "v1_classic".into());
        job.template_override = v1.template_override;
        job.channel_id = v1.channel_id.filter(|s| !s.trim().is_empty());
        job.crop_ratio = v1.crop_ratio;
        if let Some(spd) = v1.speed_factor {
            job.speed_factor = spd.clamp(0.25, 4.0);
        }
        if let Some(sub) = v1.auto_sub {
            job.auto_sub = sub;
        }
        job.bg_code = v1.bg_code.filter(|s| !s.trim().is_empty());
        job.hook_video = v1.hook_video.filter(|s| !s.trim().is_empty());
        job.outro_video = v1.outro_video.filter(|s| !s.trim().is_empty());
        job.title_top = v1.title_top;
        job.legacy_font = v1.font_choice;
        job.legacy_text_color = v1.text_color;
        job.legacy_bg_color = v1.bg_color;
        job.total_parts = cuts.len();
        job.cuts = cuts;
        job.concat_cuts = false;
        return Ok(job);
    }

    Err(anyhow!(
        "Unrecognized JSON job schema (expected V1, V2, or V3 format)"
    ))
}

pub fn parse_job_json_file(path: &Path) -> Result<RenderJob> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read job file: {}", path.display()))?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("job")
        .to_string();
    parse_job_json_str(&content, &stem, Some(path.to_string_lossy().to_string()))
}

pub fn export_job_to_legacy_v1(job: &RenderJob) -> LegacyV1Json {
    let is_json_tpl = job.template_id == "__from_json__";
    LegacyV1Json {
        url: job.source_video.clone(),
        title_top: job.title_top.clone(),
        font_choice: if is_json_tpl {
            job.legacy_font.clone().or_else(|| Some("1".into()))
        } else {
            job.legacy_font.clone()
        },
        text_color: if is_json_tpl {
            job.legacy_text_color.clone().or_else(|| Some("1".into()))
        } else {
            job.legacy_text_color.clone()
        },
        bg_color: if is_json_tpl {
            job.legacy_bg_color.clone().or_else(|| Some("2".into()))
        } else {
            job.legacy_bg_color.clone()
        },
        template_id: if is_json_tpl {
            None
        } else {
            Some(job.template_id.clone())
        },
        template_override: if is_json_tpl {
            None
        } else {
            job.template_override.clone()
        },
        channel_id: job.channel_id.clone(),
        crop_ratio: job.crop_ratio.clone(),
        speed_factor: if (job.speed_factor - 1.0).abs() > 0.001 {
            Some(job.speed_factor)
        } else {
            None
        },
        auto_sub: if job.auto_sub { Some(true) } else { None },
        bg_code: job.bg_code.clone(),
        hook_video: job.hook_video.clone(),
        outro_video: job.outro_video.clone(),
        cuts: job
            .cuts
            .iter()
            .map(|c| LegacyV1Cut {
                start: serde_json::Value::String(format_timestamp_mmss(c.start_sec)),
                end: serde_json::Value::String(format_timestamp_mmss(c.end_sec)),
                title_bottom: if c.title_bottom.is_empty() {
                    job.title_bottom.clone()
                } else {
                    c.title_bottom.clone()
                },
            })
            .collect(),
    }
}

pub fn export_job_to_legacy_v2(job: &RenderJob) -> LegacyV2Json {
    let is_json_tpl = job.template_id == "__from_json__";
    let has_legacy_style = job.legacy_font.is_some()
        || job.legacy_text_color.is_some()
        || job.legacy_bg_color.is_some();
    LegacyV2Json {
        version: "v2".into(),
        source_video: job.source_video.clone(),
        crop_ratio: job.crop_ratio.clone().or_else(|| Some("4:3".into())),
        hook_video: job.hook_video.clone(),
        bg_code: job.bg_code.clone(),
        speed_factor: Some(job.speed_factor),
        template: Some(if is_json_tpl {
            "tem2".to_string()
        } else {
            job.template_id.clone()
        }),
        top_content: job.title_top.clone(),
        bot_content: job.title_bottom.clone(),
        style: if is_json_tpl || has_legacy_style {
            Some(LegacyStyleRef {
                font: job.legacy_font.clone().unwrap_or_else(|| "1".into()),
                color: job.legacy_text_color.clone().unwrap_or_else(|| "1".into()),
                bg: job.legacy_bg_color.clone().unwrap_or_else(|| "1".into()),
            })
        } else {
            None
        },
        template_override: if is_json_tpl {
            None
        } else {
            job.template_override.clone()
        },
        channel_id: job.channel_id.clone(),
        outro_video: job.outro_video.clone(),
        auto_sub: job.auto_sub,
        parts: job
            .cuts
            .iter()
            .map(|c| LegacyV2Part {
                start: serde_json::Value::from(c.start_sec),
                end: serde_json::Value::from(c.end_sec),
                flip: c.flip,
            })
            .collect(),
    }
}

/// Resolves a legacy background asset code such as "N.v.1" or direct file path.
/// Format: "<employee_code>.<type:v|i>.<index>" mapped via AppConfig::root_map.
pub fn resolve_bg_asset(bg_code: &str, config: &AppConfig) -> Option<(PathBuf, bool)> {
    let trimmed = bg_code.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Direct path check first
    let direct = PathBuf::from(trimmed);
    if direct.exists() && direct.is_file() {
        let is_video = is_video_extension(&direct);
        return Some((direct, is_video));
    }

    // Legacy pattern: "<emp>.<v|i>.<index>"
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() >= 3 {
        let emp_code = parts[0];
        let kind = parts[1].to_lowercase();
        let idx = parts[2];
        let is_video = kind.starts_with('v');

        let root = config
            .root_map
            .get(emp_code)
            .cloned()
            .or_else(|| {
                if !config.employee_info.asset_dir.is_empty() {
                    Some(config.employee_info.asset_dir.clone())
                } else {
                    None
                }
            })?;

        let root_path = PathBuf::from(&root);
        let subdirs: Vec<&str> = if is_video {
            vec![
                "v",
                "video",
                "videos",
                "bg_video",
                "bg/v",
                "BG_VIDEO",
                "BG/V",
                "backgrounds",
                "",
            ]
        } else {
            vec![
                "i",
                "img",
                "image",
                "images",
                "bg_image",
                "bg/i",
                "BG_IMAGE",
                "BG/I",
                "backgrounds",
                "",
            ]
        };

        let exts: Vec<&str> = if is_video {
            vec!["mp4", "mov", "mkv", "webm", "avi"]
        } else {
            vec!["png", "jpg", "jpeg", "webp", "bmp"]
        };

        for sub in &subdirs {
            let dir = if sub.is_empty() {
                root_path.clone()
            } else {
                root_path.join(sub)
            };
            if !dir.exists() {
                continue;
            }
            for ext in &exts {
                let candidates = [
                    dir.join(format!("{}.{}", idx, ext)),
                    dir.join(format!("bg_{}.{}", idx, ext)),
                    dir.join(format!("BG_{}.{}", idx, ext)),
                    dir.join(format!("{}_{}.{}", kind, idx, ext)),
                ];
                for c in candidates {
                    if c.exists() && c.is_file() {
                        return Some((c, is_video));
                    }
                }
            }
        }
    }

    None
}

pub fn resolve_hook_asset(hook_ref: &str, config: &AppConfig) -> Option<PathBuf> {
    let trimmed = hook_ref.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = PathBuf::from(trimmed);
    if direct.exists() && direct.is_file() {
        return Some(direct);
    }

    let mut roots = Vec::new();
    if !config.employee_info.asset_dir.is_empty() {
        roots.push(PathBuf::from(&config.employee_info.asset_dir));
    }
    for v in config.root_map.values() {
        roots.push(PathBuf::from(v));
    }

    for root in roots {
        for sub in ["hooks", "hook", "HOOK", "HOOKS", ""] {
            let base = if sub.is_empty() {
                root.clone()
            } else {
                root.join(sub)
            };
            let direct_sub = base.join(trimmed);
            if direct_sub.exists() && direct_sub.is_file() {
                return Some(direct_sub);
            }
            for ext in ["mp4", "mov", "mkv", "webm"] {
                let p = base.join(format!("{}.{}", trimmed, ext));
                if p.exists() && p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn is_video_extension(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v")
}

pub fn is_image_extension(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp")
}

pub fn is_audio_extension(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(ext.as_str(), "mp3" | "wav" | "m4a" | "aac" | "ogg" | "flac")
}

pub fn resolve_outro_asset(outro_ref: &str, config: &AppConfig) -> Option<PathBuf> {
    let trimmed = outro_ref.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = PathBuf::from(trimmed);
    if direct.exists() && direct.is_file() {
        return Some(direct);
    }

    let mut roots = Vec::new();
    if !config.employee_info.asset_dir.is_empty() {
        roots.push(PathBuf::from(&config.employee_info.asset_dir));
    }
    for v in config.root_map.values() {
        roots.push(PathBuf::from(v));
    }

    for root in roots {
        for sub in ["outros", "outro", "OUTRO", "OUTROS", "cta", ""] {
            let base = if sub.is_empty() {
                root.clone()
            } else {
                root.join(sub)
            };
            let direct_sub = base.join(trimmed);
            if direct_sub.exists() && direct_sub.is_file() {
                return Some(direct_sub);
            }
            for ext in ["mp4", "mov", "mkv", "webm"] {
                let p = base.join(format!("{}.{}", trimmed, ext));
                if p.exists() && p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Resolves a split-screen retention video from either a direct video file, a directory of videos
/// (picking one variably per render), or a named file inside configured asset roots.
pub fn resolve_split_screen_video(path_or_dir: &str, config: &AppConfig) -> Option<PathBuf> {
    let trimmed = path_or_dir.trim();
    let pick_from_dir = |dir: &Path| -> Option<PathBuf> {
        let entries = std::fs::read_dir(dir).ok()?;
        let mut videos: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_video_extension(p))
            .collect();
        if videos.is_empty() {
            return None;
        }
        videos.sort();
        let rand_byte = uuid::Uuid::new_v4().as_bytes()[0] as usize;
        Some(videos[rand_byte % videos.len()].clone())
    };

    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.is_file() && is_video_extension(&p) {
            return Some(p);
        }
        if p.is_dir() {
            if let Some(chosen) = pick_from_dir(&p) {
                return Some(chosen);
            }
        }
    }

    let mut roots = Vec::new();
    if !config.employee_info.asset_dir.is_empty() {
        roots.push(PathBuf::from(&config.employee_info.asset_dir));
    }
    for v in config.root_map.values() {
        roots.push(PathBuf::from(v));
    }

    for root in roots {
        for sub in ["retention", "split", "gameplay", "RETENTION", "SPLIT"] {
            let dir = root.join(sub);
            if !dir.exists() {
                continue;
            }
            if !trimmed.is_empty() {
                let candidate = dir.join(trimmed);
                if candidate.is_file() && is_video_extension(&candidate) {
                    return Some(candidate);
                }
            } else if let Some(chosen) = pick_from_dir(&dir) {
                return Some(chosen);
            }
        }
    }
    None
}

/// Applies legacy V1/V2 style codes ("1".."10") onto a resolved VideoTemplate when no explicit template_override exists.
pub fn resolve_effective_template(job: &RenderJob, config: &AppConfig) -> VideoTemplate {
    let has_override = job.template_override.is_some();
    let is_json_template = job.template_id == "__from_json__";
    let mut tpl = if let Some(ref ov) = job.template_override {
        ov.clone()
    } else if is_json_template {
        let fallback_id = if job.source_format.eq_ignore_ascii_case("v2") {
            "tem2"
        } else {
            "v1_classic"
        };
        config
            .templates
            .get(fallback_id)
            .cloned()
            .unwrap_or_else(VideoTemplate::v1_classic)
    } else {
        config
            .templates
            .get(&job.template_id)
            .cloned()
            .unwrap_or_else(VideoTemplate::v1_classic)
    };

    if let Some(ref crop) = job.crop_ratio {
        if !crop.trim().is_empty() {
            tpl.video_box.crop_ratio = crop.clone();
        }
    }

    if let Some(ref ch_id) = job.channel_id {
        if let Some(ch) = config.channels.get(ch_id) {
            if !ch.watermark_text.trim().is_empty() && !has_override {
                tpl.watermark.enabled = true;
                tpl.watermark.text = ch.watermark_text.clone();
            }
            if !ch.default_outro_video.trim().is_empty()
                && tpl.retention.outro_video_path.trim().is_empty()
                && !has_override
            {
                tpl.retention.outro_enabled = true;
                tpl.retention.outro_video_path = ch.default_outro_video.clone();
            }
        }
    }

    // Apply legacy style map for JSON-template / raw V1-V2 jobs only when legacy codes are present
    if !has_override
        && (is_json_template || job.source_format == "v1" || job.source_format == "v2")
    {
        if let Some(ref f_code) = job.legacy_font {
            if let Some(font_file) = config.legacy_style_map.fonts.get(f_code) {
                tpl.top_text.font_path = font_file.clone();
                tpl.bottom_text.font_path = font_file.clone();
            }
        }
        if let Some(ref c_code) = job.legacy_text_color {
            if let Some(hex) = config.legacy_style_map.text_colors.get(c_code) {
                tpl.top_text.text_color = hex.clone();
                tpl.bottom_text.text_color = hex.clone();
            }
        }
        if let Some(ref b_code) = job.legacy_bg_color {
            if let Some(hex) = config.legacy_style_map.bg_colors.get(b_code) {
                tpl.top_text.box_color = hex.clone();
                tpl.bottom_text.box_color = hex.clone();
            }
        }
    }

    tpl.sync_bottom_from_top();

    // If bg_code resolves to a valid asset, switch background mode automatically
    if let Some(ref code) = job.bg_code {
        if let Some((asset_path, is_video)) = resolve_bg_asset(code, config) {
            tpl.background.mode = if is_video {
                "asset_video".into()
            } else {
                "asset_image".into()
            };
            tpl.background.asset_path = asset_path.to_string_lossy().to_string();
        }
    }

    tpl
}

/// Imports settings from an existing TikTok_Tool_Pro config.json into AppConfig.
pub fn import_legacy_config_json(path: &Path, current: &mut AppConfig) -> Result<String> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("Cannot read legacy config: {}", path.display()))?;
    let val: serde_json::Value = serde_json::from_str(&raw)?;

    let mut summary = Vec::new();

    if let Some(emp) = val.get("employee_info") {
        if let Some(name) = emp.get("name").and_then(|v| v.as_str()) {
            current.employee_info.name = name.to_string();
        }
        if let Some(code) = emp.get("code").and_then(|v| v.as_str()) {
            current.employee_info.code = code.to_string();
        }
        if let Some(dir) = emp.get("asset_dir").and_then(|v| v.as_str()) {
            current.employee_info.asset_dir = dir.to_string();
        }
        summary.push("employee_info");
    }

    if let Some(rmap) = val.get("root_map").and_then(|v| v.as_object()) {
        for (k, v) in rmap {
            if let Some(s) = v.as_str() {
                current.root_map.insert(k.clone(), s.to_string());
            }
        }
        summary.push("root_map");
    }

    if let Some(mw) = val
        .get("hardware_settings")
        .and_then(|h| h.get("max_workers"))
        .or_else(|| val.get("max_workers"))
        .and_then(|v| v.as_u64())
    {
        current.hardware.max_workers = (mw as usize).clamp(1, 16);
        summary.push("max_workers");
    }

    if let Some(key) = val.get("gemini_api_key").and_then(|v| v.as_str()) {
        if !key.trim().is_empty() {
            current.ai.gemini_api_key = key.to_string();
            summary.push("gemini_api_key");
        }
    }

    if let Some(chs) = val.get("channels").and_then(|v| v.as_object()) {
        for (id, ch_val) in chs {
            let mut preset = ChannelPreset::default();
            if let Some(n) = ch_val.get("channel_name").and_then(|v| v.as_str()) {
                preset.channel_name = n.to_string();
            }
            if let Some(t) = ch_val.get("default_template").and_then(|v| v.as_str()) {
                preset.default_template = t.to_string();
            }
            if let Some(c) = ch_val.get("default_crop").and_then(|v| v.as_str()) {
                preset.default_crop = c.to_string();
            }
            if let Some(bt) = ch_val.get("default_bg_type").and_then(|v| v.as_str()) {
                preset.default_bg_type = bt.to_string();
            }
            if let Some(bi) = ch_val.get("default_bg_index").and_then(|v| v.as_str()) {
                preset.default_bg_index = bi.to_string();
            }
            let emp_code = if current.employee_info.code.is_empty() {
                "N".to_string()
            } else {
                current.employee_info.code.clone()
            };
            preset.default_bg_code = format!(
                "{}.{}.{}",
                emp_code, preset.default_bg_type, preset.default_bg_index
            );
            if let Some(st) = ch_val.get("default_style") {
                if let Some(f) = st.get("font").and_then(|v| v.as_str()) {
                    preset.default_style.font = f.to_string();
                }
                if let Some(c) = st.get("color").and_then(|v| v.as_str()) {
                    preset.default_style.color = c.to_string();
                }
                if let Some(b) = st.get("bg").and_then(|v| v.as_str()) {
                    preset.default_style.bg = b.to_string();
                }
            }
            current.channels.insert(id.clone(), preset);
        }
        summary.push("channels");
    }

    if let Some(v1p) = val.get("v1_presets").and_then(|v| v.as_object()) {
        for (id, p_val) in v1p {
            let mut preset = V1Preset::default();
            if let Some(n) = p_val.get("name").and_then(|v| v.as_str()) {
                preset.name = n.to_string();
            }
            if let Some(f) = p_val.get("font").and_then(|v| v.as_str()) {
                preset.font = f.to_string();
            }
            if let Some(c) = p_val.get("color").and_then(|v| v.as_str()) {
                preset.color = c.to_string();
            }
            if let Some(b) = p_val.get("bg").and_then(|v| v.as_str()) {
                preset.bg = b.to_string();
            }
            current.v1_presets.insert(id.clone(), preset);
        }
        summary.push("v1_presets");
    }

    // Automatically discover sibling JSON_V1 / JSON_V2 folders next to config.json
    if let Some(parent) = path.parent() {
        let v1_todo = parent.join("JSON_V1").join("CAN_LAM");
        if v1_todo.exists() {
            let todo_str = v1_todo.to_string_lossy().to_string();
            if !current
                .watcher
                .watch_dirs
                .iter()
                .any(|w| w.todo_dir.eq_ignore_ascii_case(&todo_str))
            {
                current.watcher.watch_dirs.push(WatchDirectoryConfig {
                    id: uuid::Uuid::new_v4().to_string(),
                    label: "Legacy JSON_V1".into(),
                    todo_dir: todo_str,
                    done_dir: parent
                        .join("JSON_V1")
                        .join("DA_XONG")
                        .to_string_lossy()
                        .to_string(),
                    failed_dir: parent
                        .join("JSON_V1")
                        .join("BI_LOI")
                        .to_string_lossy()
                        .to_string(),
                    default_template: "v1_classic".into(),
                    default_channel: String::new(),
                    enabled: true,
                });
                summary.push("JSON_V1 watch folder");
            }
        }
        let v2_todo = parent.join("JSON_V2").join("CAN_LAM");
        if v2_todo.exists() {
            let todo_str = v2_todo.to_string_lossy().to_string();
            if !current
                .watcher
                .watch_dirs
                .iter()
                .any(|w| w.todo_dir.eq_ignore_ascii_case(&todo_str))
            {
                current.watcher.watch_dirs.push(WatchDirectoryConfig {
                    id: uuid::Uuid::new_v4().to_string(),
                    label: "Legacy JSON_V2".into(),
                    todo_dir: todo_str,
                    done_dir: parent
                        .join("JSON_V2")
                        .join("DA_XONG")
                        .to_string_lossy()
                        .to_string(),
                    failed_dir: parent
                        .join("JSON_V2")
                        .join("BI_LOI")
                        .to_string_lossy()
                        .to_string(),
                    default_template: "tem2".into(),
                    default_channel: String::new(),
                    enabled: true,
                });
                summary.push("JSON_V2 watch folder");
            }
        }
    }

    Ok(format!("Imported: {}", summary.join(", ")))
}

pub fn load_history_file(path: &Path) -> HashMap<String, Vec<HistoryEntry>> {
    let raw = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => return HashMap::new(),
    };

    // Compatible with both our extended HistoryEntry and legacy TikTok_Tool_Pro history_log.json
    let parsed: HashMap<String, Vec<serde_json::Value>> = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return HashMap::new(),
    };

    let mut out = HashMap::new();
    for (date, list) in parsed {
        let mut entries = Vec::new();
        for item in list {
            entries.push(HistoryEntry {
                name: item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("job")
                    .to_string(),
                url: item
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                parts: item.get("parts").and_then(|v| v.as_u64()).unwrap_or(1) as usize,
                status: item
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Completed")
                    .to_string(),
                time: item
                    .get("time")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                format: item
                    .get("format")
                    .and_then(|v| v.as_str())
                    .unwrap_or("v1")
                    .to_string(),
                template: item
                    .get("template")
                    .and_then(|v| v.as_str())
                    .unwrap_or("v1_classic")
                    .to_string(),
                duration_sec: item
                    .get("duration_sec")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0),
                output_files: item
                    .get("output_files")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default(),
                font_choice: item
                    .get("font_choice")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                text_color: item
                    .get("text_color")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                bg_color: item
                    .get("bg_color")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            });
        }
        out.insert(date, entries);
    }
    out
}
