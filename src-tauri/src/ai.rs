use crate::compat::{
    export_job_to_legacy_v1, export_job_to_legacy_v2, format_timestamp_mmss, parse_timestamp_str,
};
use crate::media::fetch_url_transcript;
use crate::models::*;
use anyhow::{anyhow, Context, Result};
use regex::Regex;
use std::collections::BTreeMap;
use std::path::Path;

pub fn is_aq_key(api_key: &str) -> bool {
    api_key.trim().starts_with("AQ.")
}

/// Collects deduplicated Gemini API keys from both gemini_api_key and gemini_api_keys for rotation.
pub fn collect_gemini_keys(config: &AppConfig) -> Vec<String> {
    let mut keys = Vec::new();
    let push_unique = |list: &mut Vec<String>, raw: &str| {
        for part in raw.split(['\n', '\r', ',']) {
            let trimmed = part.trim();
            if !trimmed.is_empty() && !list.iter().any(|k| k == trimmed) {
                list.push(trimmed.to_string());
            }
        }
    };
    push_unique(&mut keys, &config.ai.gemini_api_key);
    for k in &config.ai.gemini_api_keys {
        push_unique(&mut keys, k);
    }
    keys
}

/// Returns ordered candidate endpoints.
/// Google AI Studio (generativelanguage.googleapis.com) accepts both AIza and AQ. keys.
/// If an AQ. key belongs exclusively to Vertex AI Express Mode, we fall back to aiplatform.googleapis.com.
pub fn build_gemini_endpoints(api_key: &str, model: &str) -> Vec<(String, &'static str)> {
    let clean_model = model
        .trim()
        .strip_prefix("models/")
        .unwrap_or(model.trim());
    let target_model = if clean_model.is_empty() {
        "gemini-3.5-flash-lite"
    } else {
        clean_model
    };
    let encoded_model = urlencoding::encode(target_model);

    let mut urls = vec![(
        format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            encoded_model
        ),
        "Google AI Studio",
    )];

    if is_aq_key(api_key) {
        urls.push((
            format!(
                "https://aiplatform.googleapis.com/v1/publishers/google/models/{}:generateContent",
                encoded_model
            ),
            "Vertex AI Express (v1)",
        ));
        urls.push((
            format!(
                "https://aiplatform.googleapis.com/v1beta1/publishers/google/models/{}:generateContent",
                encoded_model
            ),
            "Vertex AI Express (v1beta1)",
        ));
    }

    urls
}

pub fn default_gemini_models() -> Vec<String> {
    vec![
        "gemini-3.5-flash-lite".into(),
        "gemini-3-flash-preview".into(),
        "gemini-flash-lite-latest".into(),
        "gemini-3.1-flash-lite-preview".into(),
        "gemini-3.1-pro-preview".into(),
        "gemini-flash-latest".into(),
        "gemini-pro-latest".into(),
        "gemini-3.8-flash".into(),
    ]
}

fn is_quota_or_key_error(msg: &str) -> bool {
    let low = msg.to_lowercase();
    low.contains("429")
        || low.contains("quota")
        || low.contains("resource_exhausted")
        || low.contains("rate limit")
        || low.contains("api key not valid")
        || low.contains("invalid api key")
        || low.contains("permission_denied")
        || low.contains("http 403")
}

fn is_transient_overload(msg: &str) -> bool {
    let low = msg.to_lowercase();
    low.contains("high demand")
        || low.contains("overloaded")
        || low.contains("try again")
        || low.contains("503")
        || low.contains("429")
        || low.contains("resource_exhausted")
}

fn extract_candidate_text(val: &serde_json::Value) -> Option<String> {
    let parts = val
        .get("candidates")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("content"))
        .and_then(|c| c.get("parts"))
        .and_then(|p| p.as_array())?;

    for part in parts.iter().rev() {
        let is_thought = part
            .get("thought")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if is_thought {
            continue;
        }
        if let Some(txt) = part.get("text").and_then(|t| t.as_str()) {
            return Some(txt.to_string());
        }
    }

    parts
        .first()
        .and_then(|p| p.get("text"))
        .and_then(|t| t.as_str())
        .map(|s| s.to_string())
}

async fn call_gemini_raw_payload(
    api_key: &str,
    model: &str,
    body: &serde_json::Value,
    timeout_secs: u64,
) -> Result<(String, &'static str)> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(anyhow!(
            "Gemini API key is missing. Configure it in Settings or import from TikTok_Tool_Pro."
        ));
    }

    let endpoints = build_gemini_endpoints(key, model);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .build()?;

    let mut last_error = anyhow!("No Gemini endpoint configured");

    for (idx, (url, provider)) in endpoints.iter().enumerate() {
        let resp = client
            .post(url)
            .header("x-goog-api-key", key)
            .header("Content-Type", "application/json")
            .json(body)
            .send()
            .await
            .context("Failed to connect to Google Gemini API")?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();

        if status.is_success() {
            let val: serde_json::Value = serde_json::from_str(&text)?;
            let raw_content = extract_candidate_text(&val)
                .ok_or_else(|| anyhow!("Gemini returned no text candidate"))?;
            return Ok((strip_json_code_fences(&raw_content), *provider));
        }

        let short_err = extract_google_error_message(&text).unwrap_or(text);
        last_error = anyhow!("[{}] HTTP {}: {}", provider, status, short_err);

        let code = status.as_u16();
        if idx == 0 && code != 401 && code != 403 {
            break;
        }
        if idx > 0 && code != 404 {
            break;
        }
    }

    Err(last_error)
}

async fn call_gemini_with_rotation(
    keys: &[String],
    model: &str,
    body: &serde_json::Value,
    timeout_secs: u64,
) -> Result<(String, &'static str)> {
    if keys.is_empty() {
        return Err(anyhow!(
            "No Gemini API key configured. Add one or more keys in Settings."
        ));
    }

    let mut last_err = anyhow!("Gemini call failed");

    for key in keys {
        for attempt in 1..=2u64 {
            match call_gemini_raw_payload(key, model, body, timeout_secs).await {
                Ok(res) => return Ok(res),
                Err(err) => {
                    let msg = err.to_string();
                    last_err = err;
                    // Rotate immediately to next key when quota/key error occurs
                    if is_quota_or_key_error(&msg) && keys.len() > 1 {
                        break;
                    }
                    if attempt < 2 && is_transient_overload(&msg) {
                        tokio::time::sleep(std::time::Duration::from_secs(attempt * 5)).await;
                        continue;
                    }
                    break;
                }
            }
        }
    }

    Err(last_err)
}

fn extract_google_error_message(raw: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    val.get("error")
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
        .map(|s| s.to_string())
}

fn strip_json_code_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        if let Some(inner) = rest.strip_suffix("```") {
            return inner.trim().to_string();
        }
    }
    if let Some(rest) = trimmed.strip_prefix("```") {
        if let Some(inner) = rest.strip_suffix("```") {
            return inner.trim().to_string();
        }
    }
    trimmed.to_string()
}

pub fn segments_to_pipe_text(title_top: &str, cuts: &[AiCutItem]) -> String {
    let clean_name = if title_top.trim().is_empty() {
        "Video"
    } else {
        title_top.trim()
    };
    let mut parts = vec![format!("Name: {}", clean_name)];
    for (idx, c) in cuts.iter().enumerate() {
        let n = idx + 1;
        parts.push(format!("start_{}: {}", n, c.start.trim()));
        parts.push(format!("end_{}: {}", n, c.end.trim()));
        parts.push(format!("title_bottom_{}: {}", n, c.title_bottom.trim()));
    }
    parts.join(" | ")
}

/// Builds a copyable prompt with language rules, optional exact segment count, and strict pipe output format.
pub fn build_copyable_prompt(
    user_prompt: &str,
    target_language: &str,
    exact_count: usize,
    append_format_rules: bool,
    config: &AppConfig,
) -> String {
    let base = if user_prompt.trim().is_empty() {
        config.ai.default_cut_prompt.clone()
    } else {
        user_prompt.trim().to_string()
    };

    let mut out = base;
    if exact_count >= 2 && exact_count <= 20 {
        out.push_str(&format!(
            "\n\nMANDATORY SEGMENT COUNT: Return EXACTLY {} segments (no more, no fewer). Pick the {} highest-retention moments.",
            exact_count, exact_count
        ));
    }

    if !target_language.trim().is_empty() && target_language != "auto" {
        out.push_str(&format!(
            "\n\nMANDATORY OUTPUT LANGUAGE (overrides any other language hint): Write Name and ALL segment titles strictly in {}. Do not mix other languages.",
            target_language.trim()
        ));
    }

    if append_format_rules {
        out.push_str(
            "\n\nSTRICT OUTPUT FORMAT:\nWrite everything on a single line with exact structure:\nName: (series title) | start_1: 00:46 | end_1: 02:46 | title_bottom_1: (part 1 title) | start_2: 03:22 | end_2: 05:10 | title_bottom_2: (part 2 title)",
        );
    }

    out
}

fn clean_parsed_title(s: &str) -> String {
    s.trim()
        .trim_start_matches(|c: char| {
            c.is_whitespace() || matches!(c, ':' | '-' | '.' | '|' | ')' | ']' | '}' | '>' | '*' | '#')
        })
        .trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, '|' | ':' | '-' | '(' | '[' | '{' | '<')
        })
        .trim()
        .to_string()
}

fn is_valid_clock_str(s: &str) -> bool {
    let re = Regex::new(r"^\d{1,3}(:\d{1,2}){0,2}$").unwrap();
    re.is_match(s.trim())
}

fn normalize_clock_str(s: &str) -> Option<String> {
    let sec = parse_timestamp_str(s).ok()?;
    Some(format_timestamp_mmss(sec))
}

/// Multi-format AI response parser inspired by cutYoutube/src/parse.js.
/// Supports: (1) JSON ({name, segments} or {title_top, cuts} or array),
/// (2) Team pipe format (Name: X | start_1: 0:46 | end_1: 2:46 | title_bottom_1: Y),
/// (3) Markdown tables (| P1 | 00:46 | 02:46 | Title |),
/// (4) Line ranges (00:46 - 02:46 Title).
pub fn parse_segments_text(raw: &str) -> Result<AiCutSuggestion> {
    let text = strip_json_code_fences(raw);
    if text.trim().is_empty() {
        return Err(anyhow!("Input text is empty"));
    }

    // Format 1: JSON
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
        let title_top = val
            .get("title_top")
            .or_else(|| val.get("name"))
            .and_then(|v| v.as_str())
            .map(clean_parsed_title)
            .unwrap_or_default();

        let arr_opt = if val.is_array() {
            val.as_array()
        } else {
            val.get("cuts")
                .or_else(|| val.get("segments"))
                .and_then(|v| v.as_array())
        };

        if let Some(arr) = arr_opt {
            let mut cuts = Vec::new();
            for item in arr {
                let s_raw = item
                    .get("start")
                    .map(|v| match v {
                        serde_json::Value::String(st) => st.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                let e_raw = item
                    .get("end")
                    .map(|v| match v {
                        serde_json::Value::String(st) => st.clone(),
                        other => other.to_string(),
                    })
                    .unwrap_or_default();
                let (Ok(s_sec), Ok(e_sec)) =
                    (parse_timestamp_str(&s_raw), parse_timestamp_str(&e_raw))
                else {
                    continue;
                };
                if e_sec <= s_sec {
                    continue;
                }
                let title = item
                    .get("title_bottom")
                    .or_else(|| item.get("title"))
                    .and_then(|v| v.as_str())
                    .map(clean_parsed_title)
                    .unwrap_or_default();
                cuts.push(AiCutItem {
                    start: format_timestamp_mmss(s_sec),
                    end: format_timestamp_mmss(e_sec),
                    title_bottom: title,
                });
            }
            if !cuts.is_empty() {
                let pipe_text = segments_to_pipe_text(&title_top, &cuts);
                return Ok(AiCutSuggestion {
                    title_top,
                    cuts,
                    mode_used: "parsed_json".into(),
                    pipe_text,
                });
            }
        }
    }

    // Format 2: Team Pipe format (Name: X | start_1: 0:46 | end_1: 2:46 | title_bottom_1: Y)
    let start_re = Regex::new(r"(?i)start[_\s]*(\d+)\s*[:=]\s*(\d{1,3}(?::\d{1,2}){0,2})").unwrap();
    let end_re = Regex::new(r"(?i)end[_\s]*(\d+)\s*[:=]\s*(\d{1,3}(?::\d{1,2}){0,2})").unwrap();
    let title_re = Regex::new(r"(?i)title[a-z_\s]*?[_\s](\d+)\s*[:=]\s*([^|\r\n]+)").unwrap();
    let name_re = Regex::new(r"(?i)name\s*[:=]\s*([^|\r\n]+)").unwrap();

    let mut bucket: BTreeMap<usize, (Option<String>, Option<String>, String)> = BTreeMap::new();
    for cap in start_re.captures_iter(&text) {
        if let Ok(n) = cap[1].parse::<usize>() {
            bucket.entry(n).or_default().0 = normalize_clock_str(&cap[2]);
        }
    }
    for cap in end_re.captures_iter(&text) {
        if let Ok(n) = cap[1].parse::<usize>() {
            bucket.entry(n).or_default().1 = normalize_clock_str(&cap[2]);
        }
    }
    for cap in title_re.captures_iter(&text) {
        if let Ok(n) = cap[1].parse::<usize>() {
            bucket.entry(n).or_default().2 = clean_parsed_title(&cap[2]);
        }
    }

    let mut pipe_cuts = Vec::new();
    for (_, (s_opt, e_opt, title)) in bucket {
        if let (Some(s), Some(e)) = (s_opt, e_opt) {
            if parse_timestamp_str(&e).unwrap_or(0.0) > parse_timestamp_str(&s).unwrap_or(0.0) {
                pipe_cuts.push(AiCutItem {
                    start: s,
                    end: e,
                    title_bottom: title,
                });
            }
        }
    }
    if !pipe_cuts.is_empty() {
        let title_top = name_re
            .captures(&text)
            .map(|c| clean_parsed_title(&c[1]))
            .unwrap_or_default();
        let pipe_text = segments_to_pipe_text(&title_top, &pipe_cuts);
        return Ok(AiCutSuggestion {
            title_top,
            cuts: pipe_cuts,
            mode_used: "parsed_pipe".into(),
            pipe_text,
        });
    }

    // Format 3: Markdown table (| P1 | 00:46 | 02:46 | Title |)
    let sep_re = Regex::new(r"^\|[\s:|-]+\|$").unwrap();
    let pnum_re = Regex::new(r"(?i)^P?\d+[.)]?$").unwrap();
    let mut table_cuts = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.matches('|').count() < 2 || sep_re.is_match(line) {
            continue;
        }
        let cells: Vec<&str> = line
            .split('|')
            .map(|c| c.trim())
            .filter(|c| !c.is_empty())
            .collect();
        let time_indices: Vec<usize> = cells
            .iter()
            .enumerate()
            .filter_map(|(i, c)| if is_valid_clock_str(c) { Some(i) } else { None })
            .collect();
        if time_indices.len() < 2 {
            continue;
        }
        let (a, b) = (time_indices[0], time_indices[1]);
        let (Some(s), Some(e)) = (normalize_clock_str(cells[a]), normalize_clock_str(cells[b]))
        else {
            continue;
        };
        if parse_timestamp_str(&e).unwrap_or(0.0) <= parse_timestamp_str(&s).unwrap_or(0.0) {
            continue;
        }
        let title = cells
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                *i != a && *i != b && !is_valid_clock_str(c) && !pnum_re.is_match(c)
            })
            .max_by_key(|(_, c)| c.len())
            .map(|(_, c)| clean_parsed_title(c))
            .unwrap_or_default();
        table_cuts.push(AiCutItem {
            start: s,
            end: e,
            title_bottom: title,
        });
    }
    if !table_cuts.is_empty() {
        let pipe_text = segments_to_pipe_text("", &table_cuts);
        return Ok(AiCutSuggestion {
            title_top: String::new(),
            cuts: table_cuts,
            mode_used: "parsed_table".into(),
            pipe_text,
        });
    }

    // Format 4: Line ranges ("00:46 - 02:46 Title")
    let line_re =
        Regex::new(r"(?i)(\d{1,3}:\d{1,2}(?::\d{1,2})?)\s*(?:-|–|—|->|to|hasta)\s*(\d{1,3}:\d{1,2}(?::\d{1,2})?)(.*)").unwrap();
    let mut line_cuts = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(cap) = line_re.captures(line) {
            let (Some(s), Some(e)) =
                (normalize_clock_str(&cap[1]), normalize_clock_str(&cap[2]))
            else {
                continue;
            };
            if parse_timestamp_str(&e).unwrap_or(0.0) <= parse_timestamp_str(&s).unwrap_or(0.0) {
                continue;
            }
            let after = clean_parsed_title(&cap[3]);
            let before = cap
                .get(0)
                .map(|m| clean_parsed_title(&line[..m.start()]))
                .unwrap_or_default();
            line_cuts.push(AiCutItem {
                start: s,
                end: e,
                title_bottom: if !after.is_empty() { after } else { before },
            });
        }
    }
    if !line_cuts.is_empty() {
        let pipe_text = segments_to_pipe_text("", &line_cuts);
        return Ok(AiCutSuggestion {
            title_top: String::new(),
            cuts: line_cuts,
            mode_used: "parsed_lines".into(),
            pipe_text,
        });
    }

    Err(anyhow!(
        "Could not parse timestamps from input. Supported: JSON, Pipe (Name: X | start_1: ...), Markdown table, or 'MM:SS - MM:SS Title' lines."
    ))
}

pub async fn ai_list_models(api_key: &str) -> Result<Vec<String>> {
    let key = api_key.trim();
    let mut merged = default_gemini_models();
    if key.is_empty() {
        return Ok(merged);
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;

    let resp = client
        .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=100")
        .header("x-goog-api-key", key)
        .send()
        .await;

    let Ok(resp) = resp else {
        return Ok(merged);
    };
    if !resp.status().is_success() {
        return Ok(merged);
    }

    if let Ok(val) = resp.json::<serde_json::Value>().await {
        if let Some(arr) = val.get("models").and_then(|m| m.as_array()) {
            for item in arr {
                let supports_gen = item
                    .get("supportedGenerationMethods")
                    .and_then(|m| m.as_array())
                    .map(|methods| {
                        methods
                            .iter()
                            .any(|x| x.as_str() == Some("generateContent"))
                    })
                    .unwrap_or(false);
                if !supports_gen {
                    continue;
                }
                if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                    let id = name.strip_prefix("models/").unwrap_or(name);
                    if id.starts_with("gemini-")
                        && !id.contains("embedding")
                        && !id.contains("-tts")
                        && !id.contains("-image")
                        && !merged.iter().any(|x| x == id)
                    {
                        merged.push(id.to_string());
                    }
                }
            }
        }
    }

    Ok(merged)
}

/// Two-tier Video-to-JSON analyzer inspired by cutYoutube:
/// Tier 1: Fast timestamped transcript (direct YouTube HTML captionTracks -> yt-dlp fallback).
/// Tier 2: Direct Gemini multimodal YouTube URL inspection at 0.2fps low-res when no captions exist.
pub async fn ai_generate_cuts(
    url_or_empty: &str,
    raw_transcript: &str,
    custom_prompt: &str,
    target_language: &str,
    part_count: usize,
    force_video_mode: bool,
    part_label: &str,
    config: &AppConfig,
) -> Result<AiCutSuggestion> {
    let keys = collect_gemini_keys(config);
    if keys.is_empty() {
        return Err(anyhow!(
            "Gemini API key is missing. Add key(s) in Settings."
        ));
    }

    let url = url_or_empty.trim();
    if url.is_empty() && raw_transcript.trim().is_empty() {
        return Err(anyhow!(
            "Provide a YouTube URL or paste a timestamped transcript."
        ));
    }

    // Resolve transcript (unless force_video_mode is explicitly enabled for a YouTube URL)
    let mut transcript_opt: Option<String> = None;
    let mut mode_used = "transcript".to_string();

    if !raw_transcript.trim().is_empty() {
        transcript_opt = Some(raw_transcript.to_string());
        mode_used = "manual_transcript".into();
    } else if !force_video_mode && !url.is_empty() {
        if let Ok(tr) = fetch_url_transcript(url, target_language, config).await {
            if tr.len() > 40 {
                transcript_opt = Some(tr);
                mode_used = "fast_transcript".into();
            }
        }
    }

    let task_prompt = build_copyable_prompt(
        custom_prompt,
        target_language,
        part_count,
        false,
        config,
    );

    let response_schema = serde_json::json!({
        "type": "OBJECT",
        "properties": {
            "name": { "type": "STRING", "description": "Concise viral top title for the whole series" },
            "segments": {
                "type": "ARRAY",
                "items": {
                    "type": "OBJECT",
                    "properties": {
                        "start": { "type": "STRING", "description": "Start timestamp in mm:ss or h:mm:ss" },
                        "end": { "type": "STRING", "description": "End timestamp in mm:ss or h:mm:ss" },
                        "title": { "type": "STRING", "description": "Engaging hook title for this clip" }
                    },
                    "required": ["start", "end", "title"]
                }
            }
        },
        "required": ["name", "segments"]
    });

    let (parts, gen_config, timeout_secs) = if let Some(tr) = transcript_opt {
        let capped: String = tr.chars().take(55_000).collect();
        (
            serde_json::json!([{
                "text": format!("{}\n\nTimestamped transcript of the video:\n{}", task_prompt, capped)
            }]),
            serde_json::json!({
                "temperature": 0.4,
                "responseMimeType": "application/json",
                "responseSchema": response_schema
            }),
            120u64,
        )
    } else {
        mode_used = "direct_video_multimodal".into();
        (
            serde_json::json!([
                {
                    "fileData": { "fileUri": url },
                    "videoMetadata": { "fps": 0.2 }
                },
                {
                    "text": task_prompt
                }
            ]),
            serde_json::json!({
                "temperature": 0.4,
                "responseMimeType": "application/json",
                "responseSchema": response_schema,
                "mediaResolution": "MEDIA_RESOLUTION_LOW"
            }),
            300u64,
        )
    };

    let body = serde_json::json!({
        "contents": [{
            "role": "user",
            "parts": parts
        }],
        "generationConfig": gen_config
    });

    let (json_text, provider) =
        call_gemini_with_rotation(&keys, &config.ai.gemini_model, &body, timeout_secs).await?;

    let mut parsed = parse_segments_text(&json_text)
        .with_context(|| format!("Failed to parse Gemini JSON output: {}", json_text))?;

    // Normalize optional Part Label prefix (e.g. "PARTE 1: ..." or "PHAN 1: ...")
    let label_clean = part_label.trim();
    if !label_clean.is_empty() {
        let label_re = Regex::new(&format!(r"(?i)^{}\s*\d+\s*:", regex::escape(label_clean))).ok();
        for (i, cut) in parsed.cuts.iter_mut().enumerate() {
            let already = label_re
                .as_ref()
                .map(|r| r.is_match(&cut.title_bottom))
                .unwrap_or(false);
            if !already {
                cut.title_bottom = format!("{} {}: {}", label_clean, i + 1, cut.title_bottom);
            }
        }
    }

    parsed.mode_used = format!("{} via {}", mode_used, provider);
    parsed.pipe_text = segments_to_pipe_text(&parsed.title_top, &parsed.cuts);
    Ok(parsed)
}

pub async fn ai_rewrite_titles(
    title_top: &str,
    titles_bottom: &[String],
    target_language: &str,
    custom_prompt: &str,
    config: &AppConfig,
) -> Result<AiTitleRewrite> {
    let keys = collect_gemini_keys(config);
    let sys = if custom_prompt.trim().is_empty() {
        &config.ai.default_title_prompt
    } else {
        custom_prompt
    };

    let payload = serde_json::json!({
        "title_top": title_top,
        "titles_bottom": titles_bottom,
        "target_language": target_language
    });

    let body = serde_json::json!({
        "systemInstruction": {
            "parts": [{ "text": sys }]
        },
        "contents": [{
            "role": "user",
            "parts": [{
                "text": format!(
                    "Rewrite and localize these titles into target_language '{}'. Preserve exact count of titles_bottom.\nInput JSON:\n{}",
                    target_language,
                    serde_json::to_string_pretty(&payload)?
                )
            }]
        }],
        "generationConfig": {
            "temperature": 0.4,
            "responseMimeType": "application/json"
        }
    });

    let (json_text, _) =
        call_gemini_with_rotation(&keys, &config.ai.gemini_model, &body, 90).await?;

    let parsed: AiTitleRewrite = serde_json::from_str(&json_text)
        .with_context(|| format!("Failed to parse Gemini rewrite JSON: {}", json_text))?;
    Ok(parsed)
}

fn mask_key_tail(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        "***".to_string()
    } else {
        let tail: String = chars[chars.len() - 6..].iter().collect();
        format!("...{}", tail)
    }
}

async fn probe_single_key_fast(client: reqwest::Client, idx: usize, key: String, model: String) -> (usize, bool, String) {
    let started = std::time::Instant::now();
    let tag = format!("#{} ({})", idx + 1, mask_key_tail(&key));

    // Fast auth + quota-ready probe (~300-600ms) on Google AI Studio
    let models_res = client
        .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1")
        .header("x-goog-api-key", &key)
        .send()
        .await;

    match models_res {
        Ok(resp) if resp.status().is_success() => {
            let ms = started.elapsed().as_millis();
            return (idx, true, format!("{}: OK ({}ms)", tag, ms));
        }
        Ok(resp) => {
            let code = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            // If AQ. key failed AI Studio with 401/403, quickly test Vertex AI Express
            if is_aq_key(&key) && (code == 401 || code == 403) {
                let target = if model.trim().is_empty() {
                    "gemini-3.5-flash-lite"
                } else {
                    model.trim()
                };
                let url = format!(
                    "https://aiplatform.googleapis.com/v1/publishers/google/models/{}:generateContent",
                    urlencoding::encode(target)
                );
                let body = serde_json::json!({
                    "contents": [{ "role": "user", "parts": [{ "text": "OK" }] }],
                    "generationConfig": { "maxOutputTokens": 4 }
                });
                if let Ok(vresp) = client
                    .post(&url)
                    .header("x-goog-api-key", &key)
                    .header("Content-Type", "application/json")
                    .json(&body)
                    .send()
                    .await
                {
                    if vresp.status().is_success() {
                        let ms = started.elapsed().as_millis();
                        return (idx, true, format!("{}: OK Vertex ({}ms)", tag, ms));
                    }
                }
            }
            let detail = extract_google_error_message(&text)
                .unwrap_or_else(|| format!("HTTP {}", code));
            return (idx, false, format!("{}: FAIL ({})", tag, detail));
        }
        Err(err) => {
            return (idx, false, format!("{}: ERR ({})", tag, err));
        }
    }
}

pub async fn test_gemini_connection(api_key: &str, model: &str) -> Result<String> {
    let keys: Vec<String> = api_key
        .split(['\n', '\r', ','])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if keys.is_empty() {
        return Err(anyhow!("No API key entered"));
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;

    let started = std::time::Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for (idx, k) in keys.iter().enumerate() {
        set.spawn(probe_single_key_fast(
            client.clone(),
            idx,
            k.clone(),
            model.to_string(),
        ));
    }

    let mut results = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok(item) = joined {
            results.push(item);
        }
    }
    results.sort_by_key(|(idx, _, _)| *idx);

    let ok_count = results.iter().filter(|(_, ok, _)| *ok).count();
    let total = results.len();
    let elapsed_ms = started.elapsed().as_millis();
    let details = results
        .iter()
        .map(|(_, _, msg)| msg.as_str())
        .collect::<Vec<_>>()
        .join(" | ");

    if ok_count == 0 {
        return Err(anyhow!(
            "0/{} key(s) valid ({}ms): {}",
            total,
            elapsed_ms,
            details
        ));
    }

    Ok(format!(
        "{}/{} key OK in {}ms | {}",
        ok_count, total, elapsed_ms, details
    ))
}

/// Saves a batch of generated jobs into a destination folder (e.g. JSON_V1/CAN_LAM) cleanly.
pub fn export_batch_jobs_to_folder(
    jobs: &[RenderJob],
    format: &str,
    folder: &Path,
) -> Result<Vec<String>> {
    std::fs::create_dir_all(folder)?;
    let mut written = Vec::new();
    for (idx, job) in jobs.iter().enumerate() {
        let base_name: String = job
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let clean = if base_name.trim_matches('_').is_empty() {
            format!("video_{:02}", idx + 1)
        } else {
            base_name.chars().take(64).collect()
        };

        let mut dst = folder.join(format!("{}.json", clean));
        if dst.exists() {
            dst = folder.join(format!("{}_{:02}.json", clean, idx + 1));
        }

        let content = match format {
            "v1" => serde_json::to_string_pretty(&export_job_to_legacy_v1(job))?,
            "v2" => serde_json::to_string_pretty(&export_job_to_legacy_v2(job))?,
            _ => serde_json::to_string_pretty(job)?,
        };
        std::fs::write(&dst, content)?;
        written.push(dst.to_string_lossy().to_string());
    }
    Ok(written)
}
