use crate::models::{CutSegment, DuplicateCheckResult, ProcessedSourceEntry};
use anyhow::Result;
use regex::Regex;
use std::path::Path;
use std::sync::OnceLock;

static YT_ID_RE: OnceLock<Regex> = OnceLock::new();

fn yt_id_regex() -> &'static Regex {
    YT_ID_RE.get_or_init(|| {
        Regex::new(r"(?:youtu\.be/|youtube\.com/(?:watch\?(?:[^&\s]*&)*v=|shorts/|live/|embed/))([A-Za-z0-9_-]{11})")
            .expect("valid youtube regex")
    })
}

/// Normalizes a YouTube URL or local file path into a stable canonical deduplication key.
pub fn normalize_source_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(caps) = yt_id_regex().captures(trimmed) {
        if let Some(id) = caps.get(1) {
            return format!("yt:{}", id.as_str());
        }
    }
    // Normalize file paths or generic URLs cleanly
    trimmed.replace('\\', "/").to_lowercase()
}

pub fn normalize_channel_key(channel_id: Option<&str>) -> String {
    match channel_id.map(|s| s.trim()).filter(|s| !s.is_empty()) {
        Some(c) => c.to_string(),
        None => "_global".to_string(),
    }
}

pub fn load_ledger(path: &Path) -> Vec<ProcessedSourceEntry> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<ProcessedSourceEntry>>(&raw).unwrap_or_default()
}

pub fn save_ledger(path: &Path, entries: &[ProcessedSourceEntry]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(entries)?;
    std::fs::write(path, json)?;
    Ok(())
}

/// Checks whether a source video has already been rendered for the target channel (or any channel).
pub fn check_duplicate(
    path: &Path,
    channel_id: Option<&str>,
    source_raw: &str,
) -> DuplicateCheckResult {
    let source_key = normalize_source_key(source_raw);
    if source_key.is_empty() {
        return DuplicateCheckResult {
            is_duplicate: false,
            source_key,
            matches: Vec::new(),
            other_channel_matches: Vec::new(),
        };
    }

    let entries = load_ledger(path);
    let target_ch = channel_id.map(|s| s.trim()).filter(|s| !s.is_empty());

    let mut same_ch = Vec::new();
    let mut other_ch = Vec::new();

    for e in entries {
        if e.source_key != source_key {
            continue;
        }
        match target_ch {
            Some(ch) => {
                if e.channel_id.eq_ignore_ascii_case(ch) {
                    same_ch.push(e);
                } else {
                    other_ch.push(e);
                }
            }
            None => {
                same_ch.push(e);
            }
        }
    }

    DuplicateCheckResult {
        is_duplicate: !same_ch.is_empty(),
        source_key,
        matches: same_ch,
        other_channel_matches: other_ch,
    }
}

/// Records a successfully rendered source video into the persistent ledger.
pub fn record_processed_source(
    path: &Path,
    channel_id: Option<&str>,
    source_raw: &str,
    job_name: &str,
    output_count: usize,
) -> Result<()> {
    let source_key = normalize_source_key(source_raw);
    if source_key.is_empty() {
        return Ok(());
    }
    let ch = normalize_channel_key(channel_id);
    let mut entries = load_ledger(path);
    let now = chrono::Local::now().to_rfc3339();

    if let Some(existing) = entries
        .iter_mut()
        .find(|e| e.source_key == source_key && e.channel_id.eq_ignore_ascii_case(&ch))
    {
        existing.job_name = job_name.to_string();
        existing.rendered_at = now;
        existing.output_count = existing.output_count.saturating_add(output_count);
    } else {
        entries.push(ProcessedSourceEntry {
            id: uuid::Uuid::new_v4().to_string(),
            channel_id: ch,
            source_key,
            source_raw: source_raw.to_string(),
            job_name: job_name.to_string(),
            rendered_at: now,
            output_count,
        });
    }

    // Keep the most recent 5000 ledger entries
    if entries.len() > 5000 {
        let excess = entries.len() - 5000;
        entries.drain(0..excess);
    }

    save_ledger(path, &entries)
}

/// Computes the real rendered duration (in seconds) of a single cut segment after speed factor.
pub fn effective_cut_duration_sec(cut: &CutSegment, default_speed: f64) -> f64 {
    let speed = cut.speed_override.unwrap_or(default_speed).clamp(0.25, 4.0);
    (cut.end_sec - cut.start_sec).max(0.0) / speed
}

/// Automatically extends cut boundaries so rendered output meets the minimum Creator Rewards Program
/// duration (e.g. >= 62.0s), respecting source_duration_sec when available.
/// Returns the number of cuts modified.
pub fn auto_extend_cuts_for_crp(
    cuts: &mut [CutSegment],
    default_speed: f64,
    concat_cuts: bool,
    min_output_sec: f64,
    source_duration_sec: Option<f64>,
) -> usize {
    if cuts.is_empty() || min_output_sec <= 0.0 {
        return 0;
    }

    if concat_cuts {
        let total: f64 = cuts
            .iter()
            .map(|c| effective_cut_duration_sec(c, default_speed))
            .sum();
        if total + 0.05 >= min_output_sec {
            return 0;
        }
        let deficit_out = min_output_sec - total;
        if let Some(last) = cuts.last_mut() {
            let speed = last.speed_override.unwrap_or(default_speed).clamp(0.25, 4.0);
            let needed_src = deficit_out * speed;
            let mut new_end = last.end_sec + needed_src;
            if let Some(src_dur) = source_duration_sec {
                if src_dur > 1.0 && new_end > src_dur {
                    let overflow = new_end - src_dur;
                    new_end = src_dur;
                    last.start_sec = (last.start_sec - overflow).max(0.0);
                }
            }
            if (new_end - last.end_sec).abs() > 0.01 {
                last.end_sec = new_end;
                return 1;
            }
        }
        return 0;
    }

    let mut adjusted = 0usize;
    for c in cuts.iter_mut() {
        let eff = effective_cut_duration_sec(c, default_speed);
        if eff + 0.05 >= min_output_sec {
            continue;
        }
        let speed = c.speed_override.unwrap_or(default_speed).clamp(0.25, 4.0);
        let needed_src = min_output_sec * speed;
        let orig_start = c.start_sec;
        let orig_end = c.end_sec;

        let mut new_end = c.start_sec + needed_src;
        let mut new_start = c.start_sec;
        if let Some(src_dur) = source_duration_sec {
            if src_dur > 1.0 && new_end > src_dur {
                let overflow = new_end - src_dur;
                new_end = src_dur;
                new_start = (new_start - overflow).max(0.0);
            }
        }
        if (new_end - orig_end).abs() > 0.01 || (new_start - orig_start).abs() > 0.01 {
            c.start_sec = new_start;
            c.end_sec = new_end;
            adjusted += 1;
        }
    }
    adjusted
}
