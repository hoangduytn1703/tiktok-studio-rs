use crate::models::*;
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use anyhow::{anyhow, Result};
use base64::Engine;
use image::{ImageBuffer, Rgba, RgbaImage};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

pub fn parse_hex_color(hex: &str, alpha_override: Option<u8>) -> Rgba<u8> {
    let clean = hex.trim().trim_start_matches('#');
    let (r, g, b, a) = match clean.len() {
        6 => {
            let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(255);
            let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(255);
            let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(255);
            (r, g, b, 255)
        }
        8 => {
            let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(255);
            let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(255);
            let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(255);
            let a = u8::from_str_radix(&clean[6..8], 16).unwrap_or(255);
            (r, g, b, a)
        }
        3 => {
            let r = u8::from_str_radix(&clean[0..1], 16).unwrap_or(15) * 17;
            let g = u8::from_str_radix(&clean[1..2], 16).unwrap_or(15) * 17;
            let b = u8::from_str_radix(&clean[2..3], 16).unwrap_or(15) * 17;
            (r, g, b, 255)
        }
        _ => (255, 255, 255, 255),
    };
    Rgba([r, g, b, alpha_override.unwrap_or(a)])
}

pub fn discover_fonts(config: &AppConfig) -> Vec<FontEntry> {
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();

    let mut search_dirs: Vec<(PathBuf, &str)> = Vec::new();
    if !config.employee_info.asset_dir.is_empty() {
        let base = PathBuf::from(&config.employee_info.asset_dir);
        search_dirs.push((base.join("fonts"), "asset"));
        search_dirs.push((base.join("FONTS"), "asset"));
        search_dirs.push((base.join("font"), "asset"));
    }
    for root in config.root_map.values() {
        let base = PathBuf::from(root);
        search_dirs.push((base.join("fonts"), "asset"));
        search_dirs.push((base.join("FONTS"), "asset"));
    }

    // Windows system fonts
    search_dirs.push((PathBuf::from(r"C:\Windows\Fonts"), "system"));
    if let Some(local_app) = dirs::data_local_dir() {
        search_dirs.push((
            local_app.join("Microsoft").join("Windows").join("Fonts"),
            "user",
        ));
    }

    for (dir, source) in search_dirs {
        if !dir.exists() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if ext != "ttf" && ext != "otf" {
                    continue;
                }
                let filename = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                let key = filename.to_lowercase();
                if seen.contains(&key) {
                    continue;
                }
                seen.insert(key);
                let name = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&filename)
                    .to_string();
                results.push(FontEntry {
                    name,
                    filename,
                    path: p.to_string_lossy().to_string(),
                    source: source.to_string(),
                });
            }
        }
    }

    results.sort_by(|a, b| {
        let rank_a = if a.source == "asset" { 0 } else { 1 };
        let rank_b = if b.source == "asset" { 0 } else { 1 };
        rank_a.cmp(&rank_b).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    results
}

pub fn resolve_font_path(font_spec: &str, config: &AppConfig) -> Option<PathBuf> {
    let trimmed = font_spec.trim();
    if !trimmed.is_empty() {
        let p = PathBuf::from(trimmed);
        if p.exists() && p.is_file() {
            return Some(p);
        }
    }

    let mut dirs_to_check = Vec::new();
    if !config.employee_info.asset_dir.is_empty() {
        let base = PathBuf::from(&config.employee_info.asset_dir);
        dirs_to_check.push(base.join("fonts"));
        dirs_to_check.push(base.join("FONTS"));
        dirs_to_check.push(base.join("font"));
    }
    for root in config.root_map.values() {
        let base = PathBuf::from(root);
        dirs_to_check.push(base.join("fonts"));
        dirs_to_check.push(base.join("FONTS"));
    }
    dirs_to_check.push(PathBuf::from(r"C:\Windows\Fonts"));
    if let Some(local_app) = dirs::data_local_dir() {
        dirs_to_check.push(local_app.join("Microsoft").join("Windows").join("Fonts"));
    }

    if !trimmed.is_empty() {
        for dir in &dirs_to_check {
            let candidate = dir.join(trimmed);
            if candidate.exists() && candidate.is_file() {
                return Some(candidate);
            }
            for ext in ["ttf", "otf"] {
                let with_ext = dir.join(format!("{}.{}", trimmed, ext));
                if with_ext.exists() && with_ext.is_file() {
                    return Some(with_ext);
                }
            }
        }
    }

    // Reliable Windows fallback fonts with full Latin + Vietnamese glyph coverage
    let fallbacks = [
        "arialbd.ttf",
        "segoeuib.ttf",
        "arial.ttf",
        "segoeui.ttf",
        "calibrib.ttf",
        "tahomabd.ttf",
    ];
    for fb in fallbacks {
        let p = PathBuf::from(r"C:\Windows\Fonts").join(fb);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn load_font(font_spec: &str, config: &AppConfig) -> Result<FontVec> {
    let path = resolve_font_path(font_spec, config)
        .ok_or_else(|| anyhow!("No usable font file found for '{}'", font_spec))?;
    let bytes = std::fs::read(&path)?;
    FontVec::try_from_vec(bytes).map_err(|_| anyhow!("Failed to parse font: {}", path.display()))
}

#[inline]
fn blend_pixel(dst: &mut Rgba<u8>, src: Rgba<u8>, coverage: f32) {
    let sa = (src[3] as f32 / 255.0) * coverage.clamp(0.0, 1.0);
    if sa <= 0.001 {
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.001 {
        return;
    }
    let r = (src[0] as f32 * sa + dst[0] as f32 * da * (1.0 - sa)) / out_a;
    let g = (src[1] as f32 * sa + dst[1] as f32 * da * (1.0 - sa)) / out_a;
    let b = (src[2] as f32 * sa + dst[2] as f32 * da * (1.0 - sa)) / out_a;
    *dst = Rgba([
        r.clamp(0.0, 255.0) as u8,
        g.clamp(0.0, 255.0) as u8,
        b.clamp(0.0, 255.0) as u8,
        (out_a * 255.0).clamp(0.0, 255.0) as u8,
    ]);
}

/// Draws an anti-aliased rounded rectangle using signed distance field (SDF).
fn draw_rounded_rect(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: Rgba<u8>,
) {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let hx = w * 0.5 - r;
    let hy = h * 0.5 - r;

    let x0 = (x.floor() as i32 - 1).max(0);
    let y0 = (y.floor() as i32 - 1).max(0);
    let x1 = ((x + w).ceil() as i32 + 1).min(img.width() as i32 - 1);
    let y1 = ((y + h).ceil() as i32 + 1).min(img.height() as i32 - 1);

    for py in y0..=y1 {
        let dy = (py as f32 + 0.5 - cy).abs() - hy;
        for px in x0..=x1 {
            let dx = (px as f32 + 0.5 - cx).abs() - hx;
            let dist = (dx.max(0.0).hypot(dy.max(0.0))) + dx.max(dy).min(0.0) - r;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.001 {
                let pixel = img.get_pixel_mut(px as u32, py as u32);
                blend_pixel(pixel, color, cov);
            }
        }
    }
}

/// Draws an anti-aliased rounded rectangle border outline (used for video card frame).
pub fn draw_rounded_border(
    img: &mut RgbaImage,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    border_width: f32,
    color: Rgba<u8>,
) {
    if border_width <= 0.5 {
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let hx = w * 0.5 - r;
    let hy = h * 0.5 - r;

    let pad = border_width.ceil() as i32 + 2;
    let x0 = (x.floor() as i32 - pad).max(0);
    let y0 = (y.floor() as i32 - pad).max(0);
    let x1 = ((x + w).ceil() as i32 + pad).min(img.width() as i32 - 1);
    let y1 = ((y + h).ceil() as i32 + pad).min(img.height() as i32 - 1);

    for py in y0..=y1 {
        let dy = (py as f32 + 0.5 - cy).abs() - hy;
        for px in x0..=x1 {
            let dx = (px as f32 + 0.5 - cx).abs() - hx;
            let dist = (dx.max(0.0).hypot(dy.max(0.0))) + dx.max(dy).min(0.0) - r;
            // Ring between outer = border_width/2 and inner = -border_width/2
            let outer_cov = (0.5 - (dist - border_width * 0.5)).clamp(0.0, 1.0);
            let inner_cov = (0.5 - (dist + border_width * 0.5)).clamp(0.0, 1.0);
            let ring_cov = (outer_cov - inner_cov).clamp(0.0, 1.0);
            if ring_cov > 0.001 {
                let pixel = img.get_pixel_mut(px as u32, py as u32);
                blend_pixel(pixel, color, ring_cov);
            }
        }
    }
}

fn measure_line_width(font: &FontVec, scale: PxScale, line: &str) -> f32 {
    let scaled = font.as_scaled(scale);
    let mut width = 0.0f32;
    let mut prev_id = None;
    for ch in line.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(prev) = prev_id {
            width += scaled.kern(prev, id);
        }
        width += scaled.h_advance(id);
        prev_id = Some(id);
    }
    width
}

fn wrap_text(font: &FontVec, scale: PxScale, text: &str, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for raw_para in text.lines() {
        let trimmed = raw_para.trim();
        if trimmed.is_empty() {
            continue;
        }
        let words: Vec<&str> = trimmed.split_whitespace().collect();
        let mut current = String::new();
        for word in words {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{} {}", current, word)
            };
            if measure_line_width(font, scale, &candidate) <= max_width || current.is_empty() {
                current = candidate;
            } else {
                lines.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    lines
}

fn rasterize_line_glyphs(
    img: &mut RgbaImage,
    font: &FontVec,
    scale: PxScale,
    line: &str,
    origin_x: f32,
    baseline_y: f32,
    color: Rgba<u8>,
) {
    let scaled = font.as_scaled(scale);
    let mut caret_x = origin_x;
    let mut prev_id = None;
    let width = img.width() as i32;
    let height = img.height() as i32;

    for ch in line.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(prev) = prev_id {
            caret_x += scaled.kern(prev, id);
        }
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(caret_x, baseline_y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px >= 0 && px < width && py >= 0 && py < height {
                    let pixel = img.get_pixel_mut(px as u32, py as u32);
                    blend_pixel(pixel, color, cov);
                }
            });
        }
        caret_x += scaled.h_advance(id);
        prev_id = Some(id);
    }
}

pub fn draw_text_layer(
    img: &mut RgbaImage,
    layer: &TextLayerConfig,
    override_text: Option<&str>,
    config: &AppConfig,
    scale_factor: f32,
) -> Result<()> {
    if !layer.enabled {
        return Ok(());
    }
    let raw_text = override_text.unwrap_or(&layer.text).trim();
    if raw_text.is_empty() {
        return Ok(());
    }
    let display_text = if layer.uppercase {
        raw_text.to_uppercase()
    } else {
        raw_text.to_string()
    };

    let font = load_font(&layer.font_path, config)?;
    let cw = img.width() as f32;
    let ch = img.height() as f32;
    let font_size = (layer.font_size * scale_factor).max(10.0);
    let scale = PxScale::from(font_size);
    let (pad_x, pad_y) = if layer.box_fit_text {
        ((font_size * 0.22).max(6.0), (font_size * 0.14).max(4.0))
    } else {
        (
            layer.box_padding_x as f32 * scale_factor,
            layer.box_padding_y as f32 * scale_factor,
        )
    };
    let max_box_w = (cw * (layer.max_width_pct / 100.0)).max(60.0);
    let max_text_w = (max_box_w - pad_x * 2.0).max(40.0);

    let lines = wrap_text(&font, scale, &display_text, max_text_w);
    if lines.is_empty() {
        return Ok(());
    }

    let scaled = font.as_scaled(scale);
    let ascent = scaled.ascent();
    let descent = scaled.descent().abs();
    let line_h = font_size * layer.line_height.max(1.0);
    let total_text_h = if lines.len() == 1 {
        ascent + descent
    } else {
        (lines.len() as f32 - 1.0) * line_h + ascent + descent
    };

    let line_widths: Vec<f32> = lines
        .iter()
        .map(|l| measure_line_width(&font, scale, l))
        .collect();
    let max_line_w = line_widths
        .iter()
        .copied()
        .fold(0.0f32, f32::max);

    let center_x = cw * (layer.x_pct / 100.0);
    let center_y = ch * (layer.y_pct / 100.0);

    let box_w = (max_line_w + pad_x * 2.0).min(cw - 8.0);
    let box_h = total_text_h + pad_y * 2.0;
    let box_x = (center_x - box_w * 0.5).clamp(4.0, (cw - box_w - 4.0).max(4.0));
    let box_y = (center_y - box_h * 0.5).clamp(4.0, (ch - box_h - 4.0).max(4.0));

    // Background pill/card + optional frame border
    if layer.box_enabled {
        let box_alpha = (layer.box_opacity.clamp(0.0, 1.0) * 255.0) as u8;
        let box_rgba = parse_hex_color(&layer.box_color, Some(box_alpha));
        let box_rad = layer.box_radius as f32 * scale_factor;
        draw_rounded_rect(img, box_x, box_y, box_w, box_h, box_rad, box_rgba);
        if layer.box_border_width > 0 {
            let border_rgba = parse_hex_color(&layer.box_border_color, Some(255));
            draw_rounded_border(
                img,
                box_x,
                box_y,
                box_w,
                box_h,
                box_rad,
                layer.box_border_width as f32 * scale_factor,
                border_rgba,
            );
        }
    }

    let text_color = parse_hex_color(&layer.text_color, None);
    let stroke_color = parse_hex_color(&layer.stroke_color, None);
    let shadow_color = parse_hex_color(&layer.shadow_color, Some(180));
    let stroke_r = (layer.stroke_width * scale_factor).clamp(0.0, 12.0);

    let first_baseline_y = box_y + pad_y + ascent;

    for (idx, line) in lines.iter().enumerate() {
        let lw = line_widths[idx];
        let origin_x = match layer.align.as_str() {
            "left" => box_x + pad_x,
            "right" => box_x + box_w - pad_x - lw,
            _ => box_x + (box_w - lw) * 0.5,
        };
        let baseline_y = first_baseline_y + idx as f32 * line_h;

        // Drop shadow
        if layer.shadow_enabled {
            let sx = layer.shadow_offset_x as f32 * scale_factor;
            let sy = layer.shadow_offset_y as f32 * scale_factor;
            rasterize_line_glyphs(
                img,
                &font,
                scale,
                line,
                origin_x + sx,
                baseline_y + sy,
                shadow_color,
            );
        }

        // Anti-aliased radial stroke
        if stroke_r >= 0.5 {
            let steps = 12;
            for s in 0..steps {
                let angle = (s as f32 / steps as f32) * std::f32::consts::TAU;
                let ox = angle.cos() * stroke_r;
                let oy = angle.sin() * stroke_r;
                rasterize_line_glyphs(
                    img,
                    &font,
                    scale,
                    line,
                    origin_x + ox,
                    baseline_y + oy,
                    stroke_color,
                );
            }
        }

        // Crisp main text fill
        rasterize_line_glyphs(img, &font, scale, line, origin_x, baseline_y, text_color);
    }

    Ok(())
}

/// Generates a full-canvas transparent PNG containing all static visual overlays:
/// optional video box border + top banner + bottom banner + watermark.
pub fn render_overlay_png(
    template: &VideoTemplate,
    title_top: &str,
    title_bottom: &str,
    config: &AppConfig,
    output_path: &Path,
) -> Result<()> {
    let mut canvas: RgbaImage =
        ImageBuffer::from_pixel(template.canvas_width, template.canvas_height, Rgba([0, 0, 0, 0]));

    // Draw video border ring if enabled
    if template.video_box.border_width > 0 {
        let (bx, by, bw, bh) = compute_video_box_rect(template);
        let border_col = parse_hex_color(&template.video_box.border_color, None);
        draw_rounded_border(
            &mut canvas,
            bx as f32,
            by as f32,
            bw as f32,
            bh as f32,
            template.video_box.border_radius as f32,
            template.video_box.border_width as f32,
            border_col,
        );
    }

    draw_text_layer(&mut canvas, &template.top_text, Some(title_top), config, 1.0)?;
    draw_text_layer(
        &mut canvas,
        &template.bottom_text,
        Some(title_bottom),
        config,
        1.0,
    )?;
    draw_text_layer(&mut canvas, &template.watermark, None, config, 1.0)?;

    canvas.save(output_path)?;
    Ok(())
}

/// Generates an anti-aliased rounded-corner grayscale alpha mask PNG for FFmpeg alphamerge.
pub fn render_rounded_mask_png(w: u32, h: u32, radius: u32, output_path: &Path) -> Result<()> {
    let mut mask: RgbaImage = ImageBuffer::from_pixel(w, h, Rgba([0, 0, 0, 255]));
    draw_rounded_rect(
        &mut mask,
        0.0,
        0.0,
        w as f32,
        h as f32,
        radius as f32,
        Rgba([255, 255, 255, 255]),
    );
    mask.save(output_path)?;
    Ok(())
}

/// Generates a vertical gradient background PNG for FFmpeg (far faster than FFmpeg geq filter).
pub fn render_gradient_bg_png(
    w: u32,
    h: u32,
    top_hex: &str,
    bottom_hex: &str,
    output_path: &Path,
) -> Result<()> {
    let c1 = parse_hex_color(top_hex, Some(255));
    let c2 = parse_hex_color(bottom_hex, Some(255));
    let mut img: RgbaImage = ImageBuffer::new(w, h);
    let denom = (h.saturating_sub(1)).max(1) as f32;
    for y in 0..h {
        let t = y as f32 / denom;
        let r = (c1[0] as f32 * (1.0 - t) + c2[0] as f32 * t) as u8;
        let g = (c1[1] as f32 * (1.0 - t) + c2[1] as f32 * t) as u8;
        let b = (c1[2] as f32 * (1.0 - t) + c2[2] as f32 * t) as u8;
        let px = Rgba([r, g, b, 255]);
        for x in 0..w {
            img.put_pixel(x, y, px);
        }
    }
    img.save(output_path)?;
    Ok(())
}

/// Computes exact even pixel rectangle (x, y, w, h) of the video box on the canvas.
pub fn compute_video_box_rect(template: &VideoTemplate) -> (i32, i32, u32, u32) {
    let cw = template.canvas_width as f32;
    let ch = template.canvas_height as f32;

    let mut bw = ((cw * template.video_box.width_pct / 100.0).round() as u32).clamp(64, template.canvas_width);
    let mut bh = ((ch * template.video_box.height_pct / 100.0).round() as u32).clamp(64, template.canvas_height);

    // Ensure even dimensions for H.264 / NVENC yuv420p compatibility
    if bw % 2 != 0 {
        bw = bw.saturating_sub(1).max(64);
    }
    if bh % 2 != 0 {
        bh = bh.saturating_sub(1).max(64);
    }

    let cx = cw * (template.video_box.x_pct / 100.0);
    let cy = ch * (template.video_box.y_pct / 100.0);
    let bx = (cx - bw as f32 * 0.5).round() as i32;
    let by = (cy - bh as f32 * 0.5).round() as i32;
    (bx, by, bw, bh)
}

/// Renders a fast WYSIWYG preview PNG (scaled down to 432x768) returned as base64 data URL.
pub fn render_live_preview_data_url(
    template: &VideoTemplate,
    title_top: &str,
    title_bottom: &str,
    show_sample_sub: bool,
    config: &AppConfig,
) -> Result<String> {
    let scale_factor = 0.4f32;
    let pw = ((template.canvas_width as f32 * scale_factor).round() as u32).max(180);
    let ph = ((template.canvas_height as f32 * scale_factor).round() as u32).max(320);

    let mut canvas: RgbaImage = ImageBuffer::new(pw, ph);
    let c1 = parse_hex_color(&template.background.color, Some(255));
    let c2 = if template.background.mode == "gradient" {
        parse_hex_color(&template.background.gradient_end, Some(255))
    } else if template.background.mode == "blur_source" {
        Rgba([30, 38, 62, 255])
    } else {
        c1
    };

    for y in 0..ph {
        let t = y as f32 / ph.max(1) as f32;
        let r = (c1[0] as f32 * (1.0 - t) + c2[0] as f32 * t) as u8;
        let g = (c1[1] as f32 * (1.0 - t) + c2[1] as f32 * t) as u8;
        let b = (c1[2] as f32 * (1.0 - t) + c2[2] as f32 * t) as u8;
        for x in 0..pw {
            canvas.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }

    // Draw video box placeholder frame (or split-screen dual panes when enabled)
    let (bx, by, bw, bh) = compute_video_box_rect(template);
    let split_active = template.retention.split_screen_enabled;
    let split_top_h_px =
        (ph as f32) * (template.retention.split_screen_ratio_pct.clamp(30.0, 75.0) / 100.0);
    let split_gap_px = template.retention.split_screen_gap_px as f32 * scale_factor;

    if split_active {
        draw_rounded_rect(
            &mut canvas,
            0.0,
            0.0,
            pw as f32,
            split_top_h_px,
            0.0,
            Rgba([38, 45, 68, 255]),
        );
        let bot_y = (split_top_h_px + split_gap_px).min(ph as f32);
        let bot_h = (ph as f32 - bot_y).max(0.0);
        draw_rounded_rect(
            &mut canvas,
            0.0,
            bot_y,
            pw as f32,
            bot_h,
            0.0,
            Rgba([22, 64, 72, 255]),
        );
    } else {
        let sbx = bx as f32 * scale_factor;
        let sby = by as f32 * scale_factor;
        let sbw = bw as f32 * scale_factor;
        let sbh = bh as f32 * scale_factor;
        let sr = template.video_box.border_radius as f32 * scale_factor;
        draw_rounded_rect(&mut canvas, sbx, sby, sbw, sbh, sr, Rgba([38, 45, 68, 255]));

        if template.video_box.border_width > 0 {
            let border_col = parse_hex_color(&template.video_box.border_color, None);
            draw_rounded_border(
                &mut canvas,
                sbx,
                sby,
                sbw,
                sbh,
                sr,
                (template.video_box.border_width as f32 * scale_factor).max(1.0),
                border_col,
            );
        }
    }

    // Draw optional animated progress bar preview (at 62% filled)
    if template.retention.progress_bar_enabled {
        let bh_s = (template.retention.progress_bar_height.clamp(4, 36) as f32 * scale_factor)
            .max(2.0);
        let (px, py, pw_bar) = match template.retention.progress_bar_position.as_str() {
            "top" => (0.0f32, 0.0f32, pw as f32),
            "bottom" => (0.0f32, (ph as f32 - bh_s).max(0.0), pw as f32),
            _ => {
                if split_active {
                    (0.0f32, (split_top_h_px - bh_s * 0.5).max(0.0), pw as f32)
                } else {
                    (
                        bx as f32 * scale_factor,
                        ((by + bh as i32) as f32 * scale_factor - bh_s).max(0.0),
                        bw as f32 * scale_factor,
                    )
                }
            }
        };
        let bg_a = (template.retention.progress_bar_bg_opacity.clamp(0.0, 1.0) * 255.0) as u8;
        let bg_col = parse_hex_color(&template.retention.progress_bar_bg_color, Some(bg_a));
        let fill_col = parse_hex_color(&template.retention.progress_bar_color, Some(255));
        draw_rounded_rect(&mut canvas, px, py, pw_bar, bh_s, 0.0, bg_col);
        draw_rounded_rect(&mut canvas, px, py, pw_bar * 0.62, bh_s, 0.0, fill_col);
    }

    // Draw real native Rust text banners at preview scale
    let top_preview = if title_top.trim().is_empty() {
        "TOP SERIES HEADLINE"
    } else {
        title_top
    };
    let bot_preview = if title_bottom.trim().is_empty() {
        "PART 1: Viral Clip Subtitle"
    } else {
        title_bottom
    };

    let mut synced_tpl = template.clone();
    synced_tpl.sync_bottom_from_top();
    draw_text_layer(
        &mut canvas,
        &synced_tpl.top_text,
        Some(top_preview),
        config,
        scale_factor,
    )?;
    draw_text_layer(
        &mut canvas,
        &synced_tpl.bottom_text,
        Some(bot_preview),
        config,
        scale_factor,
    )?;
    draw_text_layer(&mut canvas, &synced_tpl.watermark, None, config, scale_factor)?;

    if show_sample_sub && synced_tpl.subtitle_style.enabled {
        let sub_layer = TextLayerConfig {
            enabled: true,
            text: "AUTO SUBTITLE PREVIEW".into(),
            x_pct: 50.0,
            y_pct: synced_tpl.subtitle_style.y_pct,
            max_width_pct: 86.0,
            font_path: synced_tpl.top_text.font_path.clone(),
            font_size: synced_tpl.subtitle_style.font_size as f32,
            uppercase: synced_tpl.subtitle_style.uppercase,
            align: "center".into(),
            line_height: 1.15,
            text_color: synced_tpl.subtitle_style.highlight_color.clone(),
            stroke_width: synced_tpl.subtitle_style.outline_width,
            stroke_color: synced_tpl.subtitle_style.outline_color.clone(),
            shadow_enabled: true,
            shadow_color: "#000000".into(),
            shadow_offset_x: 2,
            shadow_offset_y: 2,
            box_enabled: synced_tpl.subtitle_style.back_opacity > 0.05,
            box_color: synced_tpl.subtitle_style.back_color.clone(),
            box_opacity: synced_tpl.subtitle_style.back_opacity,
            box_radius: 12,
            box_padding_x: 16,
            box_padding_y: 8,
            box_fit_text: false,
            box_border_width: 0,
            box_border_color: "#FFFFFF".into(),
        };
        let _ = draw_text_layer(&mut canvas, &sub_layer, None, config, scale_factor);
    }

    let mut png_bytes = Vec::new();
    canvas.write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    Ok(format!("data:image/png;base64,{}", encoded))
}

#[allow(dead_code)]
pub fn color_map_snapshot(map: &HashMap<String, String>) -> Vec<(String, String)> {
    let mut pairs: Vec<_> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    pairs.sort_by_key(|(k, _)| k.parse::<u32>().unwrap_or(999));
    pairs
}
