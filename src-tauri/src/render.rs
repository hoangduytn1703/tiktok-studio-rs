use crate::compat::{
    resolve_effective_template, resolve_hook_asset, resolve_outro_asset, resolve_split_screen_video,
};
use crate::media::{make_command, probe_media, resolve_ffmpeg, resolve_ffprobe};
use crate::models::*;
use crate::text_renderer::{
    compute_video_box_rect, render_gradient_bg_png, render_overlay_png, render_rounded_mask_png,
};
use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};

#[derive(Debug, Clone)]
pub struct RenderProgress {
    pub percent: f32,
    pub fps: f32,
    pub speed_x: f32,
    pub eta_sec: Option<f64>,
}

/// Escapes a filesystem path for FFmpeg's libass/subtitles filter on Windows.
pub fn escape_ffmpeg_filter_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    s.replace(':', "\\:").replace('\'', "\\'")
}

fn parse_crop_ratio(spec: &str) -> Option<f64> {
    let trimmed = spec.trim().to_lowercase();
    if trimmed.is_empty() || trimmed == "original" || trimmed == "none" {
        return None;
    }
    if let Some((w_s, h_s)) = trimmed.split_once(':') {
        let w: f64 = w_s.trim().parse().ok()?;
        let h: f64 = h_s.trim().parse().ok()?;
        if w > 0.0 && h > 0.0 {
            return Some(w / h);
        }
    }
    None
}

/// Builds chained FFmpeg atempo filters for arbitrary playback speed (0.25x to 4.0x).
fn build_atempo_chain(speed: f64) -> String {
    let mut remaining = speed.clamp(0.25, 4.0);
    let mut parts = Vec::new();
    while remaining > 2.0 {
        parts.push("atempo=2.0".to_string());
        remaining /= 2.0;
    }
    while remaining < 0.5 {
        parts.push("atempo=0.5".to_string());
        remaining /= 0.5;
    }
    parts.push(format!("atempo={:.4}", remaining));
    parts.join(",")
}

/// Extracts a clean audio WAV (16kHz mono) for Whisper transcription or clip preview.
pub async fn extract_segment_audio(
    ffmpeg_path: &str,
    source_video: &Path,
    cuts: &[CutSegment],
    speed_factor: f64,
    out_audio_path: &Path,
) -> Result<()> {
    if cuts.is_empty() {
        return Err(anyhow!("No cuts provided for audio extraction"));
    }

    if cuts.len() == 1 {
        let c = &cuts[0];
        let dur = (c.end_sec - c.start_sec).max(0.5);
        let speed = c.speed_override.unwrap_or(speed_factor).clamp(0.25, 4.0);
        let mut args = vec![
            "-y".to_string(),
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-ss".to_string(),
            format!("{:.3}", c.start_sec.max(0.0)),
            "-t".to_string(),
            format!("{:.3}", dur),
            "-i".to_string(),
            source_video.to_string_lossy().to_string(),
            "-vn".to_string(),
            "-ac".to_string(),
            "1".to_string(),
            "-ar".to_string(),
            "16000".to_string(),
        ];
        if (speed - 1.0).abs() > 0.005 {
            args.push("-af".into());
            args.push(build_atempo_chain(speed));
        }
        args.push(out_audio_path.to_string_lossy().to_string());

        let st = make_command(ffmpeg_path).args(&args).status().await?;
        if !st.success() {
            return Err(anyhow!("FFmpeg audio extraction failed"));
        }
        return Ok(());
    }

    // Multiple concatenated cuts
    let mut filter = String::new();
    let mut concat_inputs = String::new();
    for (idx, c) in cuts.iter().enumerate() {
        let speed = c.speed_override.unwrap_or(speed_factor).clamp(0.25, 4.0);
        let atempo = if (speed - 1.0).abs() > 0.005 {
            format!(",{}", build_atempo_chain(speed))
        } else {
            String::new()
        };
        filter.push_str(&format!(
            "[0:a]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS{}[a{}];",
            c.start_sec.max(0.0),
            c.end_sec.max(c.start_sec + 0.5),
            atempo,
            idx
        ));
        concat_inputs.push_str(&format!("[a{}]", idx));
    }
    filter.push_str(&format!(
        "{}concat=n={}:v=0:a=1[aout]",
        concat_inputs,
        cuts.len()
    ));

    let st = make_command(ffmpeg_path)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            &source_video.to_string_lossy(),
            "-filter_complex",
            &filter,
            "-map",
            "[aout]",
            "-ac",
            "1",
            "-ar",
            "16000",
            &out_audio_path.to_string_lossy(),
        ])
        .status()
        .await?;

    if !st.success() {
        return Err(anyhow!("FFmpeg multi-segment audio extraction failed"));
    }
    Ok(())
}

/// Renders one output video file (either a single cut or concatenated segments) using a single
/// optimized FFmpeg filter_complex pass with GPU NVENC acceleration and native Rust PNG overlays.
pub async fn render_clip_file<F>(
    job: &RenderJob,
    cuts: &[CutSegment],
    title_top: &str,
    title_bottom: &str,
    source_video: &Path,
    subtitle_ass: Option<&Path>,
    output_path: &Path,
    config: &AppConfig,
    resolved_encoder: &str,
    cancel_flag: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<()>
where
    F: FnMut(RenderProgress),
{
    if cuts.is_empty() {
        return Err(anyhow!("No cut segments to render"));
    }

    let ffmpeg = resolve_ffmpeg(config)
        .ok_or_else(|| anyhow!("FFmpeg not found. Configure path in Settings."))?;
    let ffprobe = resolve_ffprobe(config);

    let template = resolve_effective_template(job, config);
    let cw = template.canvas_width;
    let ch = template.canvas_height;
    let fps = if template.fps > 0 {
        template.fps
    } else {
        config.hardware.default_fps.max(24)
    };
    let (bx, by, bw, bh) = compute_video_box_rect(&template);

    let src_has_audio = if let Some(ref ffp) = ffprobe {
        probe_media(ffp, source_video)
            .await
            .map(|m| m.has_audio)
            .unwrap_or(true)
    } else {
        true
    };

    let work_dir = std::env::temp_dir().join(format!("tt_work_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&work_dir)?;

    let render_res = async {
        // Resolve optional split-screen retention clip early so overlay & mask match layout
        let split_screen_path = if template.retention.split_screen_enabled {
            resolve_split_screen_video(&template.retention.split_screen_video_path, config)
        } else {
            None
        };
        let split_active = split_screen_path.is_some();
        let split_top_h = (((ch as f32)
            * template.retention.split_screen_ratio_pct.clamp(30.0, 75.0)
            / 100.0)
            .round() as u32)
            & !1;
        let split_gap = template.retention.split_screen_gap_px.min(40) & !1;
        let split_bot_y = (split_top_h + split_gap).min(ch.saturating_sub(64));
        let split_bot_h = ch.saturating_sub(split_bot_y) & !1;

        // 1. Pre-render crisp combined text/border overlay PNG natively in Rust (<8ms)
        let overlay_png = work_dir.join("overlay.png");
        let mut overlay_tpl = template.clone();
        if split_active {
            // Suppress single-box border when rendering full-width split-screen layout
            overlay_tpl.video_box.border_width = 0;
        }
        render_overlay_png(&overlay_tpl, title_top, title_bottom, config, &overlay_png)?;

        // 2. Pre-render optional rounded-corner alpha mask PNG (blazing fast vs FFmpeg geq)
        let mask_png = if !split_active && template.video_box.border_radius > 0 {
            let p = work_dir.join("mask.png");
            render_rounded_mask_png(bw, bh, template.video_box.border_radius, &p)?;
            Some(p)
        } else {
            None
        };

        // 3. Pre-render optional gradient background PNG
        let gradient_png = if template.background.mode == "gradient" {
            let p = work_dir.join("bg_gradient.png");
            render_gradient_bg_png(
                cw,
                ch,
                &template.background.color,
                &template.background.gradient_end,
                &p,
            )?;
            Some(p)
        } else {
            None
        };

        // Calculate expected main clip output duration for progress bar + ETA
        let mut main_dur_sec = 0.0f64;
        for c in cuts {
            let speed = c.speed_override.unwrap_or(job.speed_factor).clamp(0.25, 4.0);
            main_dur_sec += (c.end_sec - c.start_sec).max(0.5) / speed;
        }
        let mut expected_dur = main_dur_sec;

        // Check optional hook video
        let hook_path = job
            .hook_video
            .as_deref()
            .and_then(|h| resolve_hook_asset(h, config));
        let (hook_has_audio, hook_dur_sec) =
            if let (Some(ref hp), Some(ref ffp)) = (&hook_path, &ffprobe) {
                if let Ok(info) = probe_media(ffp, hp).await {
                    expected_dur += info.duration_sec;
                    (info.has_audio, info.duration_sec.max(0.5))
                } else {
                    (true, 2.0)
                }
            } else {
                (true, 2.0)
            };

        // Check optional outro CTA video (job override > template retention setting)
        let outro_ref = job
            .outro_video
            .as_deref()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                if template.retention.outro_enabled
                    && !template.retention.outro_video_path.trim().is_empty()
                {
                    Some(template.retention.outro_video_path.trim())
                } else {
                    None
                }
            });
        let outro_path = outro_ref.and_then(|r| resolve_outro_asset(r, config));
        let (outro_has_audio, outro_dur_sec) =
            if let (Some(ref op), Some(ref ffp)) = (&outro_path, &ffprobe) {
                if let Ok(info) = probe_media(ffp, op).await {
                    expected_dur += info.duration_sec;
                    (info.has_audio, info.duration_sec.max(0.5))
                } else {
                    (true, 3.0)
                }
            } else {
                (true, 3.0)
            };

        // Check optional BGM audio
        let bgm_path = if !template.audio.bgm_path.trim().is_empty()
            && Path::new(&template.audio.bgm_path).exists()
        {
            Some(PathBuf::from(&template.audio.bgm_path))
        } else {
            None
        };

        // Per-render uniqueify jitter parameters (anti-fingerprint mode)
        let rand_bytes = *uuid::Uuid::new_v4().as_bytes();
        let u_enabled = template.video_box.uniqueify_enabled;
        let u_zoom_mult = if u_enabled {
            let spread = template.video_box.uniqueify_zoom_jitter.clamp(0.01, 0.12);
            1.02 + (rand_bytes[0] as f32 / 255.0) * spread
        } else {
            1.0
        };
        let u_crop_bias_x = if u_enabled {
            (rand_bytes[1] as f32 / 255.0) * 2.0 - 1.0
        } else {
            0.0
        };
        let u_crop_bias_y = if u_enabled {
            (rand_bytes[2] as f32 / 255.0) * 2.0 - 1.0
        } else {
            0.0
        };
        let (u_bright_delta, u_contrast_mult, u_sat_mult, u_gamma) =
            if u_enabled && template.video_box.uniqueify_color_jitter {
                (
                    ((rand_bytes[3] as f32 / 255.0) * 2.0 - 1.0) * 0.022,
                    1.0 + ((rand_bytes[4] as f32 / 255.0) * 2.0 - 1.0) * 0.03,
                    1.0 + ((rand_bytes[5] as f32 / 255.0) * 2.0 - 1.0) * 0.05,
                    1.0 + ((rand_bytes[6] as f32 / 255.0) * 2.0 - 1.0) * 0.025,
                )
            } else {
                (0.0, 1.0, 1.0, 1.0)
            };
        let u_pitch_factor: Option<f64> =
            if u_enabled && template.video_box.uniqueify_audio_pitch && src_has_audio {
                let sign = if rand_bytes[7] % 2 == 0 { 1.0 } else { -1.0 };
                let mag = 0.012 + (rand_bytes[8] as f64 / 255.0) * 0.013;
                Some(1.0 + sign * mag)
            } else {
                None
            };

        // Fast-path input seeking when rendering a single cut (massive speed win on long YouTube videos)
        let single_fast_seek = cuts.len() == 1;

        let mut inputs: Vec<Vec<String>> = Vec::new();
        // Input 0: main source video
        if single_fast_seek {
            let c = &cuts[0];
            let dur = (c.end_sec - c.start_sec).max(0.5);
            inputs.push(vec![
                "-ss".into(),
                format!("{:.3}", c.start_sec.max(0.0)),
                "-t".into(),
                format!("{:.3}", dur),
                "-i".into(),
                source_video.to_string_lossy().to_string(),
            ]);
        } else {
            inputs.push(vec!["-i".into(), source_video.to_string_lossy().to_string()]);
        }

        // Input 1: pre-rendered text & border overlay PNG
        let overlay_idx = inputs.len();
        inputs.push(vec![
            "-loop".into(),
            "1".into(),
            "-i".into(),
            overlay_png.to_string_lossy().to_string(),
        ]);

        // Optional Input: rounded corner alpha mask PNG
        let mask_idx = if let Some(ref mp) = mask_png {
            let idx = inputs.len();
            inputs.push(vec![
                "-loop".into(),
                "1".into(),
                "-i".into(),
                mp.to_string_lossy().to_string(),
            ]);
            Some(idx)
        } else {
            None
        };

        // Optional Input: external background asset (video, image, or gradient PNG)
        let bg_asset_idx = if let Some(ref gp) = gradient_png {
            let idx = inputs.len();
            inputs.push(vec![
                "-loop".into(),
                "1".into(),
                "-i".into(),
                gp.to_string_lossy().to_string(),
            ]);
            Some((idx, false))
        } else if (template.background.mode == "asset_video"
            || template.background.mode == "asset_image")
            && !template.background.asset_path.trim().is_empty()
            && Path::new(&template.background.asset_path).exists()
        {
            let is_vid = template.background.mode == "asset_video";
            let idx = inputs.len();
            if is_vid {
                inputs.push(vec![
                    "-stream_loop".into(),
                    "-1".into(),
                    "-i".into(),
                    template.background.asset_path.clone(),
                ]);
            } else {
                inputs.push(vec![
                    "-loop".into(),
                    "1".into(),
                    "-i".into(),
                    template.background.asset_path.clone(),
                ]);
            }
            Some((idx, is_vid))
        } else {
            None
        };

        // Optional Input: split-screen bottom retention video (looped seamlessly)
        let split_idx = if let Some(ref sp) = split_screen_path {
            let idx = inputs.len();
            inputs.push(vec![
                "-stream_loop".into(),
                "-1".into(),
                "-i".into(),
                sp.to_string_lossy().to_string(),
            ]);
            Some(idx)
        } else {
            None
        };

        // Optional Input: hook video
        let hook_idx = if let Some(ref hp) = hook_path {
            let idx = inputs.len();
            inputs.push(vec!["-i".into(), hp.to_string_lossy().to_string()]);
            Some(idx)
        } else {
            None
        };

        // Optional Input: outro CTA video
        let outro_idx = if let Some(ref op) = outro_path {
            let idx = inputs.len();
            inputs.push(vec!["-i".into(), op.to_string_lossy().to_string()]);
            Some(idx)
        } else {
            None
        };

        // Optional Input: background music
        let bgm_idx = if let Some(ref bp) = bgm_path {
            let idx = inputs.len();
            inputs.push(vec![
                "-stream_loop".into(),
                "-1".into(),
                "-i".into(),
                bp.to_string_lossy().to_string(),
            ]);
            Some(idx)
        } else {
            None
        };

        // Build FFmpeg filter_complex graph
        let mut fg = Vec::<String>::new();

        // Step A: Prepare main video + audio stream (trim/concat/speed/flip/pitch)
        if single_fast_seek {
            let c = &cuts[0];
            let speed = c.speed_override.unwrap_or(job.speed_factor).clamp(0.25, 4.0);
            let mut v_ops = vec!["setpts=PTS-STARTPTS".to_string()];
            if (speed - 1.0).abs() > 0.005 {
                v_ops.push(format!("setpts=PTS/{:.4}", speed));
            }
            if c.flip {
                v_ops.push("hflip".into());
            }
            v_ops.push(format!("fps={}", fps));
            fg.push(format!("[0:v]{}[main_v_raw]", v_ops.join(",")));

            if src_has_audio {
                let mut a_ops = vec![
                    "asetpts=PTS-STARTPTS".to_string(),
                    "aresample=48000".to_string(),
                ];
                if let Some(pitch) = u_pitch_factor {
                    a_ops.push(format!("asetrate={:.1}", 48000.0 * pitch));
                    a_ops.push("aresample=48000".to_string());
                    let compensated = (speed / pitch).clamp(0.25, 4.0);
                    if (compensated - 1.0).abs() > 0.003 {
                        a_ops.push(build_atempo_chain(compensated));
                    }
                } else if (speed - 1.0).abs() > 0.005 {
                    a_ops.push(build_atempo_chain(speed));
                }
                if (template.audio.volume - 1.0).abs() > 0.01 {
                    a_ops.push(format!("volume={:.3}", template.audio.volume.max(0.0)));
                }
                if template.audio.normalize {
                    a_ops.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
                }
                a_ops.push("aformat=channel_layouts=stereo".into());
                fg.push(format!("[0:a]{}[main_a_raw]", a_ops.join(",")));
            } else {
                let seg_dur = (c.end_sec - c.start_sec).max(0.5) / speed;
                fg.push(format!(
                    "anullsrc=r=48000:cl=stereo,atrim=0:{:.3}[main_a_raw]",
                    seg_dur
                ));
            }
        } else {
            let mut concat_in = String::new();
            for (idx, c) in cuts.iter().enumerate() {
                let speed = c.speed_override.unwrap_or(job.speed_factor).clamp(0.25, 4.0);
                let mut v_ops = vec![
                    format!(
                        "trim=start={:.3}:end={:.3}",
                        c.start_sec.max(0.0),
                        c.end_sec.max(c.start_sec + 0.5)
                    ),
                    "setpts=PTS-STARTPTS".into(),
                ];
                if (speed - 1.0).abs() > 0.005 {
                    v_ops.push(format!("setpts=PTS/{:.4}", speed));
                }
                if c.flip {
                    v_ops.push("hflip".into());
                }
                v_ops.push(format!("fps={}", fps));
                fg.push(format!("[0:v]{}[sv{}]", v_ops.join(","), idx));

                if src_has_audio {
                    let mut a_ops = vec![
                        format!(
                            "atrim=start={:.3}:end={:.3}",
                            c.start_sec.max(0.0),
                            c.end_sec.max(c.start_sec + 0.5)
                        ),
                        "asetpts=PTS-STARTPTS".into(),
                    ];
                    if (speed - 1.0).abs() > 0.005 {
                        a_ops.push(build_atempo_chain(speed));
                    }
                    a_ops.push("aresample=48000,aformat=channel_layouts=stereo".into());
                    fg.push(format!("[0:a]{}[sa{}]", a_ops.join(","), idx));
                } else {
                    let seg_dur = (c.end_sec - c.start_sec).max(0.5) / speed;
                    fg.push(format!(
                        "anullsrc=r=48000:cl=stereo,atrim=0:{:.3}[sa{}]",
                        seg_dur, idx
                    ));
                }
                concat_in.push_str(&format!("[sv{}][sa{}]", idx, idx));
            }
            fg.push(format!(
                "{}concat=n={}:v=1:a=1[main_v_raw][main_a_pre]",
                concat_in,
                cuts.len()
            ));

            let mut a_post = Vec::new();
            if let Some(pitch) = u_pitch_factor {
                a_post.push(format!("asetrate={:.1}", 48000.0 * pitch));
                a_post.push("aresample=48000".into());
                a_post.push(build_atempo_chain((1.0 / pitch).clamp(0.5, 2.0)));
            }
            if (template.audio.volume - 1.0).abs() > 0.01 {
                a_post.push(format!("volume={:.3}", template.audio.volume.max(0.0)));
            }
            if template.audio.normalize {
                a_post.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
            }
            if a_post.is_empty() {
                fg.push("[main_a_pre]anull[main_a_raw]".into());
            } else {
                fg.push(format!("[main_a_pre]{}[main_a_raw]", a_post.join(",")));
            }
        }

        // Step B: Background stream ([bg_layer] at cw x ch)
        let fg_src_label = if !split_active && template.background.mode == "blur_source" {
            fg.push("[main_v_raw]split=2[v_for_bg][v_for_fg]".into());
            // Blur at half resolution for 4x speed boost, then scale up to full canvas
            let half_w = (cw / 2).max(160);
            let half_h = (ch / 2).max(160);
            let sigma = (template.background.blur_sigma * 0.5).clamp(2.0, 60.0);
            let mut bg_ops = vec![
                format!(
                    "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}",
                    half_w, half_h, half_w, half_h
                ),
                format!("gblur=sigma={:.1}", sigma),
                format!("scale={}:{}:flags=fast_bilinear", cw, ch),
            ];
            if template.background.dim_opacity > 0.01 {
                bg_ops.push(format!(
                    "drawbox=x=0:y=0:w=iw:h=ih:color=black@{:.2}:t=fill",
                    template.background.dim_opacity.clamp(0.0, 0.95)
                ));
            }
            bg_ops.push("setsar=1".into());
            fg.push(format!("[v_for_bg]{}[bg_layer]", bg_ops.join(",")));
            "[v_for_fg]"
        } else {
            if !split_active {
                if let Some((idx, _is_vid)) = bg_asset_idx {
                    let mut bg_ops = vec![
                        format!(
                            "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}",
                            cw, ch, cw, ch
                        ),
                        format!("fps={}", fps),
                        "setsar=1".into(),
                    ];
                    if template.background.dim_opacity > 0.01
                        && template.background.mode != "gradient"
                    {
                        bg_ops.push(format!(
                            "drawbox=x=0:y=0:w=iw:h=ih:color=black@{:.2}:t=fill",
                            template.background.dim_opacity.clamp(0.0, 0.95)
                        ));
                    }
                    fg.push(format!("[{}:v]{}[bg_layer]", idx, bg_ops.join(",")));
                } else {
                    let hex = template
                        .background
                        .color
                        .trim()
                        .trim_start_matches('#');
                    let safe_hex = if hex.len() == 6 { hex } else { "09090B" };
                    fg.push(format!(
                        "color=c=0x{}:s={}x{}:r={}[bg_layer]",
                        safe_hex, cw, ch, fps
                    ));
                }
            } else {
                let hex = template
                    .background
                    .color
                    .trim()
                    .trim_start_matches('#');
                let safe_hex = if hex.len() == 6 { hex } else { "09090B" };
                fg.push(format!(
                    "color=c=0x{}:s={}x{}:r={}[bg_layer]",
                    safe_hex, cw, ch, fps
                ));
            }
            "[main_v_raw]"
        };

        // Step C: Foreground cropped/styled video box ([fg_ready])
        let (target_w, target_h) = if split_active {
            (cw, split_top_h.max(64))
        } else {
            (bw, bh)
        };

        let mut fg_ops: Vec<String> = Vec::new();
        if !split_active {
            if let Some(target_ar) = parse_crop_ratio(&template.video_box.crop_ratio) {
                fg_ops.push(format!(
                    "crop='if(gt(a,{ar:.5}),ih*{ar:.5},iw)':'if(gt(a,{ar:.5}),ih,iw/{ar:.5})'",
                    ar = target_ar
                ));
            }
        }

        let zoom = template.video_box.zoom.clamp(1.0, 3.0)
            * if template.video_box.anti_copyright_micro_zoom {
                1.04
            } else {
                1.0
            }
            * u_zoom_mult;

        if !split_active && template.video_box.fit_mode == "contain" {
            fg_ops.push(format!(
                "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2:black",
                target_w, target_h, target_w, target_h
            ));
        } else {
            let sw = ((target_w as f32 * zoom).round() as u32).max(target_w);
            let sh = ((target_h as f32 * zoom).round() as u32).max(target_h);
            if u_enabled && (sw > target_w + 2 || sh > target_h + 2) {
                let max_dx = ((sw.saturating_sub(target_w)) / 2).min(12) as i32;
                let max_dy = ((sh.saturating_sub(target_h)) / 2).min(12) as i32;
                let dx = (u_crop_bias_x * max_dx as f32).round() as i32;
                let dy = (u_crop_bias_y * max_dy as f32).round() as i32;
                fg_ops.push(format!(
                    "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}:'max(0,min(iw-ow,(iw-ow)/2+({})))':'max(0,min(ih-oh,(ih-oh)/2+({})))'",
                    sw, sh, target_w, target_h, dx, dy
                ));
            } else {
                fg_ops.push(format!(
                    "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}",
                    sw, sh, target_w, target_h
                ));
            }
        }

        let eff_brightness = (template.video_box.brightness + u_bright_delta).clamp(-0.5, 0.5);
        let eff_contrast = (template.video_box.contrast * u_contrast_mult).clamp(0.5, 2.0);
        let eff_saturation = (template.video_box.saturation * u_sat_mult).clamp(0.0, 2.5);
        let eff_gamma = u_gamma.clamp(0.7, 1.4);

        if eff_brightness.abs() > 0.005
            || (eff_contrast - 1.0).abs() > 0.005
            || (eff_saturation - 1.0).abs() > 0.005
            || (eff_gamma - 1.0).abs() > 0.005
        {
            fg_ops.push(format!(
                "eq=brightness={:.3}:contrast={:.3}:saturation={:.3}:gamma={:.3}",
                eff_brightness, eff_contrast, eff_saturation, eff_gamma
            ));
        }
        if template.video_box.anti_copyright_vignette {
            fg_ops.push("vignette=angle=PI/6".into());
        }
        fg_ops.push("setsar=1".into());

        if let Some(m_idx) = mask_idx {
            fg_ops.push("format=rgba".into());
            fg.push(format!("{}{}[fg_rgba]", fg_src_label, fg_ops.join(",")));
            fg.push(format!("[{}:v]format=gray[mask_g]", m_idx));
            fg.push("[fg_rgba][mask_g]alphamerge[fg_ready]".into());
        } else {
            fg.push(format!("{}{}[fg_ready]", fg_src_label, fg_ops.join(",")));
        }

        // Step D: Composite foreground (and optional split-screen retention clip) + Rust PNG banner layer
        if let Some(s_idx) = split_idx {
            fg.push(format!(
                "[{}:v]scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},fps={},setsar=1[ret_ready]",
                s_idx, cw, split_bot_h.max(64), cw, split_bot_h.max(64), fps
            ));
            fg.push("[bg_layer][fg_ready]overlay=x=0:y=0:shortest=1[split_top]".into());
            fg.push(format!(
                "[split_top][ret_ready]overlay=x=0:y={}:shortest=1[comp_bg_fg]",
                split_bot_y
            ));
        } else {
            fg.push(format!(
                "[bg_layer][fg_ready]overlay=x={}:y={}:shortest=1[comp_bg_fg]",
                bx, by
            ));
        }
        fg.push(format!(
            "[comp_bg_fg][{}:v]overlay=x=0:y=0:shortest=1[comp_text]",
            overlay_idx
        ));

        // Step D2: Optional animated retention progress bar
        let after_pbar_label = if template.retention.progress_bar_enabled {
            let bar_h = template.retention.progress_bar_height.clamp(4, 36);
            let (bar_x, bar_y, bar_w) = match template.retention.progress_bar_position.as_str() {
                "top" => (0i32, 0i32, cw),
                "bottom" => (0i32, ch.saturating_sub(bar_h) as i32, cw),
                _ => {
                    if split_active {
                        (0i32, split_top_h.saturating_sub(bar_h / 2) as i32, cw)
                    } else {
                        (bx, (by + bh as i32 - bar_h as i32).max(0), bw)
                    }
                }
            };
            let fill_raw = template
                .retention
                .progress_bar_color
                .trim()
                .trim_start_matches('#');
            let fill_hex = if fill_raw.len() == 6 {
                fill_raw
            } else {
                "FE2C55"
            };
            let bg_raw = template
                .retention
                .progress_bar_bg_color
                .trim()
                .trim_start_matches('#');
            let bg_hex = if bg_raw.len() == 6 { bg_raw } else { "FFFFFF" };
            let bg_op = template.retention.progress_bar_bg_opacity.clamp(0.0, 1.0);
            let bar_dur = main_dur_sec.max(0.5);

            fg.push(format!(
                "color=c=0x{}:s={}x{}:r={},format=rgba,colorchannelmixer=aa={:.2}[pbar_bg]",
                bg_hex, bar_w, bar_h, fps, bg_op
            ));
            fg.push(format!(
                "color=c=0x{}:s={}x{}:r={},format=rgba[pbar_fill]",
                fill_hex, bar_w, bar_h, fps
            ));
            fg.push(format!(
                "[pbar_bg][pbar_fill]overlay=x='-w+w*min(1,t/{:.3})':y=0:format=auto[pbar_anim]",
                bar_dur
            ));
            fg.push(format!(
                "[comp_text][pbar_anim]overlay=x={}:y={}:shortest=1[comp_pbar]",
                bar_x, bar_y
            ));
            "[comp_pbar]"
        } else {
            "[comp_text]"
        };

        // Step E: Burn styled ASS subtitles if generated
        let main_video_out = if let Some(ass_path) = subtitle_ass {
            let escaped = escape_ffmpeg_filter_path(ass_path);
            fg.push(format!("{}ass='{}'[comp_sub]", after_pbar_label, escaped));
            "[comp_sub]"
        } else {
            after_pbar_label
        };

        // Step F: Optional prepend hook video & append outro CTA video
        let mut concat_segments: Vec<(&str, &str)> = Vec::new();
        if let Some(h_idx) = hook_idx {
            fg.push(format!(
                "[{}:v]scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},fps={},setsar=1,format=yuv420p[hook_v]",
                h_idx, cw, ch, cw, ch, fps
            ));
            if hook_has_audio {
                fg.push(format!(
                    "[{}:a]aresample=48000,aformat=channel_layouts=stereo[hook_a]",
                    h_idx
                ));
            } else {
                fg.push(format!(
                    "anullsrc=r=48000:cl=stereo,atrim=0:{:.3}[hook_a]",
                    hook_dur_sec
                ));
            }
            concat_segments.push(("[hook_v]", "[hook_a]"));
        }

        if hook_idx.is_some() || outro_idx.is_some() {
            fg.push(format!("{}format=yuv420p[main_v_fmt]", main_video_out));
            concat_segments.push(("[main_v_fmt]", "[main_a_raw]"));
        }

        if let Some(o_idx) = outro_idx {
            fg.push(format!(
                "[{}:v]scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},fps={},setsar=1,format=yuv420p[outro_v]",
                o_idx, cw, ch, cw, ch, fps
            ));
            if outro_has_audio {
                fg.push(format!(
                    "[{}:a]aresample=48000,aformat=channel_layouts=stereo[outro_a]",
                    o_idx
                ));
            } else {
                fg.push(format!(
                    "anullsrc=r=48000:cl=stereo,atrim=0:{:.3}[outro_a]",
                    outro_dur_sec
                ));
            }
            concat_segments.push(("[outro_v]", "[outro_a]"));
        }

        let (final_v_label, final_a_label) = if concat_segments.len() >= 2 {
            let mut concat_str = String::new();
            for (v_lbl, a_lbl) in &concat_segments {
                concat_str.push_str(v_lbl);
                concat_str.push_str(a_lbl);
            }
            fg.push(format!(
                "{}concat=n={}:v=1:a=1[v_final][a_pre_bgm]",
                concat_str,
                concat_segments.len()
            ));
            ("[v_final]", "[a_pre_bgm]")
        } else {
            fg.push(format!("{}format=yuv420p[v_final]", main_video_out));
            ("[v_final]", "[main_a_raw]")
        };

        // Step G: Mix optional background music
        let mapped_audio = if let Some(b_idx) = bgm_idx {
            fg.push(format!(
                "[{}:a]aresample=48000,aformat=channel_layouts=stereo,volume={:.3}[bgm_a]",
                b_idx,
                template.audio.bgm_volume.clamp(0.0, 1.5)
            ));
            fg.push(format!(
                "{}[bgm_a]amix=inputs=2:duration=first:dropout_transition=2[a_final]",
                final_a_label
            ));
            "[a_final]"
        } else {
            final_a_label
        };

        let filter_complex = fg.join(";");

        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Try selected hardware encoder first; fallback to libx264 if NVENC/QSV/AMF fails
        let encoders_to_try: Vec<&str> = if resolved_encoder == "libx264" {
            vec!["libx264"]
        } else {
            vec![resolved_encoder, "libx264"]
        };

        let mut last_err = anyhow!("Render did not run");
        for enc in encoders_to_try {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(anyhow!("Cancelled by user"));
            }

            let mut args: Vec<String> = vec![
                "-y".into(),
                "-hide_banner".into(),
                "-loglevel".into(),
                "error".into(),
                "-progress".into(),
                "pipe:1".into(),
            ];

            for inp in &inputs {
                args.extend(inp.iter().cloned());
            }

            args.push("-filter_complex".into());
            args.push(filter_complex.clone());
            args.push("-map".into());
            args.push(final_v_label.into());
            args.push("-map".into());
            args.push(mapped_audio.into());

            // Video encoder flags tuned for speed + high TikTok visual clarity
            match enc {
                "h264_nvenc" | "hevc_nvenc" => {
                    args.extend([
                        "-c:v".into(),
                        enc.into(),
                        "-preset".into(),
                        config.hardware.nvenc_preset.clone(),
                        "-rc".into(),
                        "vbr".into(),
                        "-cq".into(),
                        config.hardware.quality_cq.clamp(14, 36).to_string(),
                        "-b:v".into(),
                        if config.hardware.video_bitrate_kbps > 0 {
                            format!("{}k", config.hardware.video_bitrate_kbps)
                        } else {
                            "0".into()
                        },
                    ]);
                }
                "h264_qsv" => {
                    args.extend([
                        "-c:v".into(),
                        "h264_qsv".into(),
                        "-global_quality".into(),
                        config.hardware.quality_cq.clamp(16, 36).to_string(),
                    ]);
                }
                "h264_amf" => {
                    args.extend([
                        "-c:v".into(),
                        "h264_amf".into(),
                        "-quality".into(),
                        "speed".into(),
                        "-qp_i".into(),
                        config.hardware.quality_cq.clamp(16, 36).to_string(),
                        "-qp_p".into(),
                        config.hardware.quality_cq.clamp(16, 36).to_string(),
                    ]);
                }
                _ => {
                    args.extend([
                        "-c:v".into(),
                        "libx264".into(),
                        "-preset".into(),
                        "veryfast".into(),
                        "-crf".into(),
                        config.hardware.quality_cq.clamp(16, 32).to_string(),
                    ]);
                }
            }

            args.extend([
                "-pix_fmt".into(),
                "yuv420p".into(),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                format!("{}k", config.hardware.audio_bitrate_kbps.clamp(96, 320)),
                "-movflags".into(),
                "+faststart".into(),
                "-shortest".into(),
            ]);
            if template.video_box.strip_metadata || template.video_box.uniqueify_enabled {
                args.extend([
                    "-map_metadata".into(),
                    "-1".into(),
                    "-fflags".into(),
                    "+bitexact".into(),
                ]);
            }
            args.push(output_path.to_string_lossy().to_string());

            match run_ffmpeg_with_progress(
                &ffmpeg,
                &args,
                expected_dur.max(0.5),
                cancel_flag.clone(),
                &mut on_progress,
            )
            .await
            {
                Ok(()) => return Ok(()),
                Err(e) => {
                    last_err = e;
                    if cancel_flag.load(Ordering::Relaxed) {
                        return Err(anyhow!("Cancelled by user"));
                    }
                }
            }
        }

        Err(last_err)
    }
    .await;

    let _ = std::fs::remove_dir_all(&work_dir);
    render_res
}

async fn run_ffmpeg_with_progress<F>(
    ffmpeg: &str,
    args: &[String],
    expected_dur_sec: f64,
    cancel_flag: Arc<AtomicBool>,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(RenderProgress),
{
    let mut child = make_command(ffmpeg)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Failed to spawn FFmpeg")?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("Failed to attach FFmpeg stdout"))?;
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(mut se) = stderr {
            use tokio::io::AsyncReadExt;
            let _ = se.read_to_string(&mut buf).await;
        }
        buf
    });

    let mut reader = BufReader::new(stdout).lines();
    let mut fps = 0.0f32;
    let mut speed_x = 0.0f32;
    let mut out_time_us = 0i64;

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = child.kill().await;
            return Err(anyhow!("Cancelled by user"));
        }

        match tokio::time::timeout(std::time::Duration::from_millis(250), reader.next_line()).await
        {
            Ok(Ok(Some(line))) => {
                if let Some((k, v)) = line.split_once('=') {
                    let val = v.trim();
                    match k.trim() {
                        "fps" => {
                            if let Ok(parsed) = val.parse::<f32>() {
                                fps = parsed;
                            }
                        }
                        "speed" => {
                            if let Ok(parsed) = val.trim_end_matches('x').parse::<f32>() {
                                speed_x = parsed;
                            }
                        }
                        "out_time_us" => {
                            if let Ok(parsed) = val.parse::<i64>() {
                                out_time_us = parsed.max(0);
                            }
                        }
                        "progress" => {
                            let cur_sec = out_time_us as f64 / 1_000_000.0;
                            let pct = if val == "end" {
                                100.0
                            } else {
                                ((cur_sec / expected_dur_sec) * 100.0).clamp(0.0, 99.5) as f32
                            };
                            let eta_sec = if speed_x > 0.05 && val != "end" {
                                Some(((expected_dur_sec - cur_sec).max(0.0)) / speed_x as f64)
                            } else {
                                None
                            };
                            on_progress(RenderProgress {
                                percent: pct,
                                fps,
                                speed_x,
                                eta_sec,
                            });
                        }
                        _ => {}
                    }
                }
            }
            Ok(Ok(None)) => break,
            Ok(Err(_)) => break,
            Err(_) => {
                // Timeout tick to check cancel_flag responsively
                continue;
            }
        }
    }

    let status = child.wait().await?;
    let err_output = stderr_task.await.unwrap_or_default();

    if !status.success() {
        let tail = err_output
            .lines()
            .rev()
            .take(5)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(anyhow!(
            "FFmpeg failed (code {:?}): {}",
            status.code(),
            tail
        ));
    }

    Ok(())
}
