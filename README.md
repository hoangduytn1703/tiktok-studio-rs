# TikTok Studio RS

High-performance, lightweight Rust + Tauri v2 desktop studio for batch TikTok / Shorts / Reels creation. Designed with single-pass GPU encoding (`NVENC`/`QSV`/`AMF`), built-in AI Video-to-JSON pipeline, monetization safety guards, optional retention overlays, AFK Zalo/Telegram alerts, visual asset manager, TikTok channel tracker, and 1-click in-app GitHub Releases auto-updating.

## Core Features

- **Tiny Portable Binary & Low RAM**: Native Rust backend + Windows WebView2 (~7 MB `.exe`, ~40 MB RAM).
- **Single-Pass GPU Render Pipeline**: Auto-detects `h264_nvenc`, `hevc_nvenc`, `h264_qsv`, `h264_amf` with `libx264` fallback.
- **Native Rust Typography & Masking (`ab_glyph` + `image`)**: Crisp anti-aliased rounded pill banners, strokes, drop shadows, watermarks, and rounded alpha masks rendered in milliseconds.
- **Interactive 9:16 Template Studio**: Drag-and-drop canvas with CapCut-style magnetic snap guides, TikTok safe-zone overlay, and real Rust PNG preview.
- **AI Video-to-JSON Pipeline**: Fast InnerTube ANDROID caption extraction + Gemini multi-key rotation + 1-click end-to-end `Video -> JSON -> GPU Render`.
- **Monetization Safety Guards**:
  - Creator Rewards Program (CRP) `>= 60s` effective duration badge & optional auto-extend.
  - Anti-Fingerprint / Unique-ify mode (subtle random zoom/crop, color jitter, duration-preserving audio pitch shift, full metadata strip).
  - Per-channel Duplicate Video-ID Guard ledger.
- **Optional Retention Enhancers** (all toggleable per template/job):
  - Animated progress bar synced to clip duration.
  - Split-Screen retention layout (single video or auto-rotating clip folder).
  - Auto Outro CTA clip concatenation.
- **Multi-Channel Operations**:
  - Built-in Cronjob scheduler & `CAN_LAM -> DA_XONG / BI_LOI` folder watcher.
  - Windows System Tray background operation with active-job exit confirmation.
  - Zalo Bot & Telegram Bot AFK notifications.
  - Visual Asset Library with cached thumbnails & TikTok Channel Performance Tracker.
- **1-Click In-App Auto-Updater**: Checks GitHub Releases (`latest.json`), verifies SHA-256 checksum, atomically swaps the portable executable, and restarts automatically.

## Quick Start for End Users (Windows 10/11)

1. Download `TikTok-Studio-RS-vX.Y.Z-Windows-Portable.zip` from the [Latest Release](https://github.com/hoangduytn1703/tiktok-studio-rs/releases/latest).
2. Extract to any folder and run `tiktok-studio-rs.exe` (click **More info -> Run anyway** if Windows SmartScreen prompts on first launch).
3. Ensure `ffmpeg` and `yt-dlp` are installed (or place `ffmpeg.exe`, `ffprobe.exe`, `yt-dlp.exe` inside a `bin/` folder next to `tiktok-studio-rs.exe`):
   ```powershell
   winget install yt-dlp.FFmpeg yt-dlp.yt-dlp
   ```
4. When a new version is published, click **Check Updates** in the bottom-left sidebar to update automatically in one click.

## Development & Publishing Updates

```powershell
# Run in development mode
./run-dev.ps1

# Run unit & GPU render tests
cd src-tauri
cargo test -- --nocapture

# Build, tag, and publish a new GitHub Release (automatically updates all users)
./release.ps1 -Version 1.0.1 -Notes "Added feature X and fixed Y"
```
