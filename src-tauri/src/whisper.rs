use crate::media::{make_command, resolve_ffmpeg, resolve_whisper_cli};
use crate::models::*;
use anyhow::{anyhow, Context, Result};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct TimedWord {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone)]
pub struct TimedSegment {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub words: Vec<TimedWord>,
}

/// Converts a #RRGGBB hex string + opacity (0.0..1.0) into ASS color format &HAABBGGRR.
/// Note: ASS alpha is inverted (00 = fully opaque, FF = fully transparent).
fn hex_to_ass_color(hex: &str, opacity: f32) -> String {
    let clean = hex.trim().trim_start_matches('#');
    let (r, g, b) = if clean.len() >= 6 {
        (
            u8::from_str_radix(&clean[0..2], 16).unwrap_or(255),
            u8::from_str_radix(&clean[2..4], 16).unwrap_or(255),
            u8::from_str_radix(&clean[4..6], 16).unwrap_or(255),
        )
    } else {
        (255, 255, 255)
    };
    let alpha = ((1.0 - opacity.clamp(0.0, 1.0)) * 255.0).round() as u8;
    format!("&H{:02X}{:02X}{:02X}{:02X}", alpha, b, g, r)
}

fn format_ass_time(sec: f64) -> String {
    let total_cs = (sec.max(0.0) * 100.0).round() as u64;
    let h = total_cs / 360_000;
    let m = (total_cs % 360_000) / 6_000;
    let s = (total_cs % 6_000) / 100;
    let cs = total_cs % 100;
    format!("{}:{:02}:{:02}.{:02}", h, m, s, cs)
}

fn escape_ass_text(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('{', "\\{")
        .replace('}', "\\}")
        .replace('\n', "\\N")
}

/// Transcribes extracted 16kHz WAV audio using configured Whisper engine (local or Groq/OpenAI API).
pub async fn transcribe_audio(
    wav_path: &Path,
    language_override: Option<&str>,
    config: &AppConfig,
) -> Result<Vec<TimedSegment>> {
    let lang = language_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&config.subtitle.language);

    match config.subtitle.engine.as_str() {
        "groq_api" | "openai_api" | "custom_api" => {
            transcribe_via_api(wav_path, lang, config).await
        }
        _ => transcribe_via_whisper_cli(wav_path, lang, config).await,
    }
}

async fn transcribe_via_whisper_cli(
    wav_path: &Path,
    lang: &str,
    config: &AppConfig,
) -> Result<Vec<TimedSegment>> {
    let cli = resolve_whisper_cli(config).ok_or_else(|| {
        anyhow!(
            "Local whisper-cli executable not found. Set its path in Settings or switch Subtitle Engine to Groq/OpenAI API."
        )
    })?;

    let model = config.paths.whisper_model_path.trim();
    if model.is_empty() || !Path::new(model).exists() {
        return Err(anyhow!(
            "Whisper GGML model file not found. Set whisper_model_path in Settings."
        ));
    }

    let out_base = wav_path.with_extension("whisper_out");
    let mut args = vec![
        "-m".to_string(),
        model.to_string(),
        "-f".to_string(),
        wav_path.to_string_lossy().to_string(),
        "-ojf".to_string(),
        "-of".to_string(),
        out_base.to_string_lossy().to_string(),
        "-t".to_string(),
        config.subtitle.whisper_threads.clamp(1, 16).to_string(),
    ];

    if !lang.is_empty() && lang != "auto" {
        args.push("-l".into());
        args.push(lang.to_string());
    }
    if !config.subtitle.use_gpu {
        args.push("-ng".into());
    }

    let output = make_command(&cli)
        .args(&args)
        .output()
        .await
        .context("Failed to execute whisper-cli")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!(
            "whisper-cli failed: {}",
            stderr.lines().last().unwrap_or("unknown error")
        ));
    }

    let json_path = Path::new(&format!("{}.json", out_base.to_string_lossy())).to_path_buf();
    let raw = std::fs::read_to_string(&json_path)
        .with_context(|| format!("Whisper JSON output not found at {}", json_path.display()))?;
    let _ = std::fs::remove_file(&json_path);

    let val: serde_json::Value = serde_json::from_str(&raw)?;
    let mut segments = Vec::new();

    if let Some(arr) = val.get("transcription").and_then(|v| v.as_array()) {
        for item in arr {
            let text = item
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                continue;
            }
            let start = item
                .get("offsets")
                .and_then(|o| o.get("from"))
                .and_then(|v| v.as_f64())
                .map(|ms| ms / 1000.0)
                .unwrap_or(0.0);
            let end = item
                .get("offsets")
                .and_then(|o| o.get("to"))
                .and_then(|v| v.as_f64())
                .map(|ms| ms / 1000.0)
                .unwrap_or(start + 1.5);

            let mut words = Vec::new();
            if let Some(tokens) = item.get("tokens").and_then(|t| t.as_array()) {
                let mut cur_word = String::new();
                let mut cur_start = start;
                let mut cur_end = start;
                for tok in tokens {
                    let t_str = tok.get("text").and_then(|v| v.as_str()).unwrap_or("");
                    if t_str.starts_with('[') && t_str.ends_with(']') {
                        continue;
                    }
                    let ts = tok
                        .get("offsets")
                        .and_then(|o| o.get("from"))
                        .and_then(|v| v.as_f64())
                        .map(|ms| ms / 1000.0)
                        .unwrap_or(cur_end);
                    let te = tok
                        .get("offsets")
                        .and_then(|o| o.get("to"))
                        .and_then(|v| v.as_f64())
                        .map(|ms| ms / 1000.0)
                        .unwrap_or(ts + 0.15);

                    if t_str.starts_with(' ') && !cur_word.trim().is_empty() {
                        words.push(TimedWord {
                            text: cur_word.trim().to_string(),
                            start: cur_start,
                            end: cur_end.max(cur_start + 0.05),
                        });
                        cur_word = t_str.trim_start().to_string();
                        cur_start = ts;
                        cur_end = te;
                    } else {
                        if cur_word.is_empty() {
                            cur_start = ts;
                        }
                        cur_word.push_str(t_str);
                        cur_end = te;
                    }
                }
                if !cur_word.trim().is_empty() {
                    words.push(TimedWord {
                        text: cur_word.trim().to_string(),
                        start: cur_start,
                        end: cur_end.max(cur_start + 0.05),
                    });
                }
            }

            segments.push(TimedSegment {
                text,
                start,
                end,
                words,
            });
        }
    }

    Ok(segments)
}

async fn transcribe_via_api(
    wav_path: &Path,
    lang: &str,
    config: &AppConfig,
) -> Result<Vec<TimedSegment>> {
    let api_key = config.subtitle.api_key.trim();
    if api_key.is_empty() {
        return Err(anyhow!(
            "Subtitle API key is empty. Configure Groq/OpenAI API key in Settings."
        ));
    }

    let endpoint = match config.subtitle.engine.as_str() {
        "openai_api" => "https://api.openai.com/v1/audio/transcriptions".to_string(),
        "groq_api" => "https://api.groq.com/openai/v1/audio/transcriptions".to_string(),
        _ => config.subtitle.api_url.clone(),
    };

    let model = if config.subtitle.api_model.trim().is_empty() {
        if config.subtitle.engine == "openai_api" {
            "whisper-1".to_string()
        } else {
            "whisper-large-v3-turbo".to_string()
        }
    } else {
        config.subtitle.api_model.clone()
    };

    // Compress WAV to lightweight MP3 before upload for speed & staying under 25MB API limits
    let upload_path = if let Some(ffmpeg) = resolve_ffmpeg(config) {
        let mp3 = wav_path.with_extension("mp3");
        let ok = make_command(&ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-i",
                &wav_path.to_string_lossy(),
                "-b:a",
                "64k",
                &mp3.to_string_lossy(),
            ])
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && mp3.exists() {
            mp3
        } else {
            wav_path.to_path_buf()
        }
    } else {
        wav_path.to_path_buf()
    };

    let bytes = std::fs::read(&upload_path)?;
    let filename = upload_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("audio.mp3")
        .to_string();
    if upload_path != wav_path {
        let _ = std::fs::remove_file(&upload_path);
    }

    let part = reqwest::multipart::Part::bytes(bytes).file_name(filename);
    let mut form = reqwest::multipart::Form::new()
        .part("file", part)
        .text("model", model)
        .text("response_format", "verbose_json")
        .text("timestamp_granularities[]", "word")
        .text("timestamp_granularities[]", "segment");

    if !lang.is_empty() && lang != "auto" {
        form = form.text("language", lang.to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()?;

    let resp = client
        .post(&endpoint)
        .bearer_auth(api_key)
        .multipart(form)
        .send()
        .await
        .context("Whisper API request failed")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!("Whisper API HTTP {}: {}", status, body));
    }

    let val: serde_json::Value = resp.json().await?;
    let mut segments = Vec::new();

    // Parse top-level words if returned
    let mut global_words: Vec<TimedWord> = Vec::new();
    if let Some(arr) = val.get("words").and_then(|v| v.as_array()) {
        for w in arr {
            let word = w
                .get("word")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let start = w.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let end = w.get("end").and_then(|v| v.as_f64()).unwrap_or(start + 0.2);
            if !word.is_empty() {
                global_words.push(TimedWord {
                    text: word,
                    start,
                    end,
                });
            }
        }
    }

    if let Some(arr) = val.get("segments").and_then(|v| v.as_array()) {
        for seg in arr {
            let text = seg
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                continue;
            }
            let start = seg.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let end = seg
                .get("end")
                .and_then(|v| v.as_f64())
                .unwrap_or(start + 1.5);
            let seg_words: Vec<TimedWord> = global_words
                .iter()
                .filter(|w| w.start >= start - 0.1 && w.end <= end + 0.15)
                .cloned()
                .collect();
            segments.push(TimedSegment {
                text,
                start,
                end,
                words: seg_words,
            });
        }
    } else if !global_words.is_empty() {
        let start = global_words.first().map(|w| w.start).unwrap_or(0.0);
        let end = global_words.last().map(|w| w.end).unwrap_or(start + 1.0);
        let text = global_words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        segments.push(TimedSegment {
            text,
            start,
            end,
            words: global_words,
        });
    }

    Ok(segments)
}

/// Writes an ASS subtitle file with TikTok/Hormozi karaoke active-word highlight support.
pub fn write_styled_ass(
    segments: &[TimedSegment],
    template: &VideoTemplate,
    output_path: &Path,
) -> Result<()> {
    let st = &template.subtitle_style;
    let cw = template.canvas_width;
    let ch = template.canvas_height;

    let primary_ass = hex_to_ass_color(&st.primary_color, 1.0);
    let highlight_ass = hex_to_ass_color(&st.highlight_color, 1.0);
    let outline_ass = hex_to_ass_color(&st.outline_color, 1.0);
    let back_ass = hex_to_ass_color(&st.back_color, st.back_opacity);

    let border_style = if st.back_opacity > 0.05 { 3 } else { 1 };
    let bold_flag = if st.bold { -1 } else { 0 };

    // Calculate MarginV from bottom (ASS Alignment=2 anchors bottom-center)
    let target_y = (ch as f32 * (st.y_pct.clamp(5.0, 95.0) / 100.0)).round() as u32;
    let margin_v = ch.saturating_sub(target_y).max(20);

    let mut out = String::new();
    out.push_str("[Script Info]\n");
    out.push_str("ScriptType: v4.00+\n");
    out.push_str(&format!("PlayResX: {}\n", cw));
    out.push_str(&format!("PlayResY: {}\n", ch));
    out.push_str("WrapStyle: 2\n");
    out.push_str("ScaledBorderAndShadow: yes\n\n");

    out.push_str("[V4+ Styles]\n");
    out.push_str("Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n");
    out.push_str(&format!(
        "Style: Default,{},{},{},{},{},{},{},0,0,0,100,100,0,0,{},{:.1},{:.1},2,60,60,{},1\n\n",
        st.font_name,
        st.font_size.max(20),
        primary_ass,
        highlight_ass,
        outline_ass,
        back_ass,
        bold_flag,
        border_style,
        st.outline_width.max(0.0),
        st.shadow_depth.max(0.0),
        margin_v
    ));

    out.push_str("[Events]\n");
    out.push_str("Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n");

    let max_words = st.max_words_per_line.clamp(1, 12);

    for seg in segments {
        // Synthesize word timings evenly if engine did not return word-level timestamps
        let words: Vec<TimedWord> = if !seg.words.is_empty() {
            seg.words.clone()
        } else {
            let parts: Vec<&str> = seg.text.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }
            let dur = (seg.end - seg.start).max(0.2);
            let step = dur / parts.len() as f64;
            parts
                .into_iter()
                .enumerate()
                .map(|(i, w)| TimedWord {
                    text: w.to_string(),
                    start: seg.start + i as f64 * step,
                    end: seg.start + (i + 1) as f64 * step,
                })
                .collect()
        };

        for chunk in words.chunks(max_words) {
            if chunk.is_empty() {
                continue;
            }
            if st.karaoke_highlight {
                // Emit one crisp dialogue event per active word so the spoken word pops in highlight color
                for (active_idx, active_word) in chunk.iter().enumerate() {
                    let ev_start = active_word.start;
                    let ev_end = chunk
                        .get(active_idx + 1)
                        .map(|next| next.start.max(active_word.end))
                        .unwrap_or(active_word.end)
                        .max(ev_start + 0.05);

                    let mut line_str = String::new();
                    for (i, w) in chunk.iter().enumerate() {
                        if i > 0 {
                            line_str.push(' ');
                        }
                        let txt = if st.uppercase {
                            w.text.to_uppercase()
                        } else {
                            w.text.clone()
                        };
                        let escaped = escape_ass_text(&txt);
                        if i == active_idx {
                            line_str.push_str(&format!(
                                "{{\\c{}\\fscx108\\fscy108}}{}{{\\c{}\\fscx100\\fscy100}}",
                                highlight_ass, escaped, primary_ass
                            ));
                        } else {
                            line_str.push_str(&escaped);
                        }
                    }

                    out.push_str(&format!(
                        "Dialogue: 0,{},{},Default,,0,0,0,,{}\n",
                        format_ass_time(ev_start),
                        format_ass_time(ev_end),
                        line_str
                    ));
                }
            } else {
                let ev_start = chunk.first().unwrap().start;
                let ev_end = chunk.last().unwrap().end.max(ev_start + 0.2);
                let joined = chunk
                    .iter()
                    .map(|w| {
                        if st.uppercase {
                            w.text.to_uppercase()
                        } else {
                            w.text.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                out.push_str(&format!(
                    "Dialogue: 0,{},{},Default,,0,0,0,,{}\n",
                    format_ass_time(ev_start),
                    format_ass_time(ev_end),
                    escape_ass_text(&joined)
                ));
            }
        }
    }

    std::fs::write(output_path, out)?;
    Ok(())
}
