mod ai;
mod assets;
mod compat;
mod downloader;
mod ledger;
mod media;
mod models;
mod notifier;
mod queue;
mod render;
mod scheduler;
mod text_renderer;
mod tiktok_tracker;
mod updater;
mod whisper;
mod workspace;

use crate::models::*;
use crate::queue::QueueEngine;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use sysinfo::System;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

fn locale_tray_str(key: &str, fallback: &str) -> String {
    let raw = include_str!("../../src/locales/vi.json");
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| {
            v.get("tray")
                .and_then(|t| t.get(key))
                .and_then(|s| s.as_str())
                .map(|s| s.to_string())
        })
        .unwrap_or_else(|| fallback.to_string())
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn apply_native_window_theme(app: &AppHandle, theme: &str) {
    if let Some(win) = app.get_webview_window("main") {
        let native_theme = if theme.eq_ignore_ascii_case("light") {
            tauri::Theme::Light
        } else {
            tauri::Theme::Dark
        };
        let _ = win.set_theme(Some(native_theme));
    }
}

fn handle_quit_with_confirm(app: &AppHandle) {
    let active_count = app
        .try_state::<AppState>()
        .map(|st| st.queue.active_process_count())
        .unwrap_or(0);

    if active_count == 0 {
        app.exit(0);
        return;
    }

    let title = locale_tray_str("quitConfirmTitle", "Confirm Exit");
    let body = locale_tray_str(
        "quitConfirmBody",
        "There are {count} active process(es) running. Stop all and quit?",
    )
    .replace("{count}", &active_count.to_string());
    let yes_lbl = locale_tray_str("quitConfirmYes", "Stop & Quit");
    let cancel_lbl = locale_tray_str("quitConfirmCancel", "Keep Running");

    let app_handle = app.clone();
    app.dialog()
        .message(body)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(yes_lbl, cancel_lbl))
        .show(move |confirmed| {
            if confirmed {
                if let Some(st) = app_handle.try_state::<AppState>() {
                    st.queue.cancel_all_active();
                }
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    app_handle.exit(0);
                });
            }
        });
}

pub struct AppState {
    pub config: Arc<RwLock<AppConfig>>,
    pub queue: Arc<QueueEngine>,
    pub downloader: Arc<downloader::YouTubeDownloader>,
    pub data_dir: PathBuf,
    pub sys: Arc<RwLock<System>>,
}

impl AppState {
    fn config_path(&self) -> PathBuf {
        self.data_dir.join("config.json")
    }

    fn history_path(&self) -> PathBuf {
        self.data_dir.join("history_log.json")
    }

    fn ledger_path(&self) -> PathBuf {
        self.data_dir.join("processed_sources.json")
    }

    fn tiktok_tracker_path(&self) -> PathBuf {
        self.data_dir.join("tiktok_tracker.json")
    }

    fn save_config(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.data_dir).map_err(|e| e.to_string())?;
        let cfg = self.config.read().clone();
        let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
        std::fs::write(self.config_path(), json).map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn load_or_init_config(data_dir: &Path) -> AppConfig {
    let cfg_path = data_dir.join("config.json");
    if cfg_path.exists() {
        if let Ok(raw) = std::fs::read_to_string(&cfg_path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&raw) {
                ensure_default_templates(&mut cfg);
                if cfg.ai.gemini_model == "gemini-2.5-flash"
                    || cfg.ai.gemini_model == "gemini-2.0-flash"
                    || cfg.ai.gemini_model == "gemini-3.8-flash"
                    || cfg.ai.gemini_model.trim().is_empty()
                {
                    cfg.ai.gemini_model = "gemini-3.5-flash-lite".to_string();
                }
                if cfg.notifications.zalo_bot_token.trim().is_empty()
                    && Path::new(notifier::DEFAULT_AUTOPILOT_DB_PATH).is_file()
                {
                    if notifier::import_from_video_autopilot_sync(None, &mut cfg.notifications)
                        .is_ok()
                    {
                        if let Ok(json) = serde_json::to_string_pretty(&cfg) {
                            let _ = std::fs::write(&cfg_path, json);
                        }
                    }
                }
                return cfg;
            }
        }
    }

    let mut cfg = AppConfig::default();
    if Path::new(notifier::DEFAULT_AUTOPILOT_DB_PATH).is_file() {
        let _ = notifier::import_from_video_autopilot_sync(None, &mut cfg.notifications);
    }
    cfg.hardware.output_dir = data_dir.join("outputs").to_string_lossy().to_string();
    cfg.hardware.cache_dir = data_dir.join("cache").to_string_lossy().to_string();
    cfg.hardware.temp_dir = data_dir.join("temp").to_string_lossy().to_string();

    // Auto-populate discovered binaries on first run
    if let Some(p) = media::resolve_ffmpeg(&cfg) {
        cfg.paths.ffmpeg_path = p;
    }
    if let Some(p) = media::resolve_ffprobe(&cfg) {
        cfg.paths.ffprobe_path = p;
    }
    if let Some(p) = media::resolve_yt_dlp(&cfg) {
        cfg.paths.yt_dlp_path = p;
    }

    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(json) = serde_json::to_string_pretty(&cfg) {
        let _ = std::fs::write(&cfg_path, json);
    }
    cfg
}

fn ensure_default_templates(cfg: &mut AppConfig) {
    cfg.templates
        .entry("v1_classic".into())
        .or_insert_with(VideoTemplate::v1_classic);
    cfg.templates
        .entry("tem1".into())
        .or_insert_with(VideoTemplate::tem1_fullscreen);
    cfg.templates
        .entry("tem2".into())
        .or_insert_with(VideoTemplate::tem2_v2_card);
    cfg.templates
        .entry("viral_blur".into())
        .or_insert_with(VideoTemplate::viral_blur_cinema);
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config.read().clone()
}

#[tauri::command]
fn update_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let theme_choice = config.theme.clone();
    {
        let mut guard = state.config.write();
        *guard = config.clone();
        ensure_default_templates(&mut guard);
    }
    state.save_config()?;
    apply_native_window_theme(&app, &theme_choice);
    Ok(state.config.read().clone())
}

#[tauri::command]
fn import_legacy_config(
    state: State<'_, AppState>,
    path: String,
) -> Result<(AppConfig, String), String> {
    let summary = {
        let mut guard = state.config.write();
        compat::import_legacy_config_json(Path::new(&path), &mut guard)
            .map_err(|e| e.to_string())?
    };
    state.save_config()?;
    Ok((state.config.read().clone(), summary))
}

#[tauri::command]
async fn get_tool_status(state: State<'_, AppState>) -> Result<ToolStatus, String> {
    let cfg = state.config.read().clone();
    Ok(media::probe_tool_status(&cfg).await)
}

#[tauri::command]
fn list_fonts(state: State<'_, AppState>) -> Vec<FontEntry> {
    let cfg = state.config.read().clone();
    text_renderer::discover_fonts(&cfg)
}

#[tauri::command]
fn render_preview_image(
    state: State<'_, AppState>,
    template: VideoTemplate,
    title_top: String,
    title_bottom: String,
    show_sample_sub: bool,
) -> Result<String, String> {
    let cfg = state.config.read().clone();
    text_renderer::render_live_preview_data_url(
        &template,
        &title_top,
        &title_bottom,
        show_sample_sub,
        &cfg,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_queue(state: State<'_, AppState>) -> Vec<RenderJob> {
    state.queue.jobs.read().clone()
}

#[tauri::command]
fn get_logs(state: State<'_, AppState>) -> Vec<LogLine> {
    state.queue.logs.read().clone()
}

#[tauri::command]
fn clear_logs(state: State<'_, AppState>) {
    state.queue.logs.write().clear();
}

#[tauri::command]
fn enqueue_job(app: AppHandle, state: State<'_, AppState>, mut job: RenderJob) -> RenderJob {
    if job.max_download_retries == 0 {
        job.max_download_retries = state.config.read().download_max_retries;
    }
    state.queue.enqueue_job(&app, job)
}

// ===== JSON_V1 / JSON_V2 Workspace (CAN_LAM / DA_XONG / BI_LOI) Commands =====

#[tauri::command]
fn get_workspace_dirs(state: State<'_, AppState>) -> WorkspaceDirsInfo {
    let cfg = state.config.read().clone();
    workspace::ensure_workspace_dirs(&cfg, &state.data_dir)
        .unwrap_or_else(|_| workspace::get_workspace_dirs(&cfg, &state.data_dir))
}

#[tauri::command]
fn list_workspace_jsons(
    state: State<'_, AppState>,
    version_filter: String,
    bucket: String,
) -> Vec<WorkspaceJsonEntry> {
    let cfg = state.config.read().clone();
    workspace::list_workspace_jsons(&cfg, &state.data_dir, &version_filter, &bucket)
}

#[tauri::command]
fn upload_jsons_to_can_lam(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<WorkspaceUploadResult, String> {
    let cfg = state.config.read().clone();
    let res = workspace::upload_jsons_to_can_lam(&cfg, &state.data_dir, &paths)
        .map_err(|e| e.to_string())?;
    let total = res.uploaded_v1 + res.uploaded_v2;
    if total > 0 {
        state.queue.push_log(
            &app,
            "success",
            None,
            format!(
                "[JSON] Uploaded {} file(s) into CAN_LAM (V1: {}, V2: {})",
                total, res.uploaded_v1, res.uploaded_v2
            ),
        );
        let _ = app.emit("workspace-updated", true);
    }
    Ok(res)
}

#[tauri::command]
fn save_job_to_can_lam(
    app: AppHandle,
    state: State<'_, AppState>,
    job: RenderJob,
    enqueue_now: bool,
) -> Result<String, String> {
    let cfg = state.config.read().clone();
    let (saved_path, wired_job) =
        workspace::save_job_to_can_lam(&cfg, &state.data_dir, job).map_err(|e| e.to_string())?;
    let _ = app.emit("workspace-updated", true);
    if enqueue_now {
        state.queue.is_paused.store(false, Ordering::Relaxed);
        state.queue.enqueue_job(&app, wired_job);
    }
    Ok(saved_path.to_string_lossy().to_string())
}

#[tauri::command]
fn enqueue_all_can_lam(
    app: AppHandle,
    state: State<'_, AppState>,
    version_filter: String,
    sequential: Option<bool>,
) -> Result<usize, String> {
    let cfg = state.config.read().clone();
    state
        .queue
        .sequential_mode
        .store(sequential.unwrap_or(false), Ordering::Relaxed);
    let entries = workspace::list_workspace_jsons(&cfg, &state.data_dir, &version_filter, "CAN_LAM");
    if entries.is_empty() {
        return Ok(0);
    }

    // Avoid queueing a CAN_LAM file that is already active/pending in the queue
    let active_paths: std::collections::HashSet<String> = state
        .queue
        .jobs
        .read()
        .iter()
        .filter(|j| {
            matches!(
                j.status,
                JobStatus::Pending
                    | JobStatus::Downloading
                    | JobStatus::Transcribing
                    | JobStatus::Rendering
            )
        })
        .filter_map(|j| j.source_json_path.as_ref().map(|s| s.to_lowercase()))
        .collect();

    state.queue.is_paused.store(false, Ordering::Relaxed);
    let mut queued = 0usize;
    for entry in entries {
        if active_paths.contains(&entry.path.to_lowercase()) {
            continue;
        }
        match workspace::load_can_lam_job_for_queue(
            Path::new(&entry.path),
            &entry.version,
            &cfg,
            &state.data_dir,
        ) {
            Ok(job) => {
                state.queue.enqueue_job(&app, job);
                queued += 1;
            }
            Err(err) => {
                state.queue.push_log(
                    &app,
                    "error",
                    None,
                    format!("[JSON] Cannot parse {}: {}", entry.filename, err),
                );
            }
        }
    }
    Ok(queued)
}

#[tauri::command]
fn move_workspace_json(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    target_bucket: String,
) -> Result<String, String> {
    let cfg = state.config.read().clone();
    let dst = workspace::move_workspace_json(
        &cfg,
        &state.data_dir,
        Path::new(&path),
        &target_bucket,
    )
    .map_err(|e| e.to_string())?;
    let _ = app.emit("workspace-updated", true);
    Ok(dst.to_string_lossy().to_string())
}

#[tauri::command]
fn retry_all_failed_jsons(
    app: AppHandle,
    state: State<'_, AppState>,
    version_filter: String,
    start_now: bool,
) -> Result<usize, String> {
    let cfg = state.config.read().clone();
    let moved = workspace::move_all_failed_to_can_lam(&cfg, &state.data_dir, &version_filter)
        .map_err(|e| e.to_string())?;
    let count = moved.len();
    let _ = app.emit("workspace-updated", true);
    if start_now && count > 0 {
        state.queue.is_paused.store(false, Ordering::Relaxed);
        for p in moved {
            let ver = if p.to_string_lossy().to_lowercase().contains("json_v1") {
                "v1"
            } else {
                "v2"
            };
            if let Ok(job) = workspace::load_can_lam_job_for_queue(&p, ver, &cfg, &state.data_dir) {
                state.queue.enqueue_job(&app, job);
            }
        }
    }
    Ok(count)
}

#[tauri::command]
fn delete_workspace_json(app: AppHandle, path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if p.is_file() {
        std::fs::remove_file(p).map_err(|e| e.to_string())?;
        let _ = app.emit("workspace-updated", true);
    }
    Ok(())
}

// ===== Standalone YouTube Batch Downloader with Rollback Retry =====

#[tauri::command]
fn ytdl_get_tasks(state: State<'_, AppState>) -> (Vec<DownloadTaskItem>, bool) {
    (
        state.downloader.tasks.read().clone(),
        state.downloader.is_running.load(Ordering::Relaxed),
    )
}

#[tauri::command]
fn ytdl_add_and_start(
    app: AppHandle,
    state: State<'_, AppState>,
    urls: Vec<String>,
    output_dir: String,
    quality: String,
    max_retries: Option<u32>,
) -> Result<Vec<DownloadTaskItem>, String> {
    let cfg = state.config.read().clone();
    let out_dir = if output_dir.trim().is_empty() {
        if !cfg.hardware.output_dir.trim().is_empty() {
            PathBuf::from(&cfg.hardware.output_dir)
                .join("YouTube_Downloads")
                .to_string_lossy()
                .to_string()
        } else {
            state
                .data_dir
                .join("YouTube_Downloads")
                .to_string_lossy()
                .to_string()
        }
    } else {
        output_dir.trim().to_string()
    };
    let retries = max_retries.unwrap_or(cfg.download_max_retries).min(5);
    let added = state
        .downloader
        .enqueue_urls(&app, urls, out_dir, quality, retries);
    downloader::start_downloader_worker(
        app,
        state.downloader.clone(),
        state.queue.clone(),
        cfg,
    );
    Ok(added)
}

#[tauri::command]
fn ytdl_retry_failed(app: AppHandle, state: State<'_, AppState>) -> usize {
    let count = state.downloader.retry_failed(&app);
    if count > 0 {
        let cfg = state.config.read().clone();
        downloader::start_downloader_worker(
            app,
            state.downloader.clone(),
            state.queue.clone(),
            cfg,
        );
    }
    count
}

#[tauri::command]
fn ytdl_stop(app: AppHandle, state: State<'_, AppState>) {
    state.downloader.stop_batch(&app);
}

#[tauri::command]
fn ytdl_remove_task(app: AppHandle, state: State<'_, AppState>, id: String) {
    state.downloader.remove_task(&app, &id);
}

#[tauri::command]
fn ytdl_clear_completed(app: AppHandle, state: State<'_, AppState>) {
    state.downloader.clear_completed(&app);
}

#[tauri::command]
fn import_job_files(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    enqueue_immediately: bool,
) -> Result<Vec<RenderJob>, String> {
    let mut imported = Vec::new();
    for p in paths {
        let job = compat::parse_job_json_file(Path::new(&p)).map_err(|e| e.to_string())?;
        if enqueue_immediately {
            imported.push(state.queue.enqueue_job(&app, job));
        } else {
            imported.push(job);
        }
    }
    Ok(imported)
}

#[tauri::command]
fn parse_job_json_text(content: String, name: String) -> Result<RenderJob, String> {
    compat::parse_job_json_str(&content, &name, None).map_err(|e| e.to_string())
}

#[tauri::command]
fn export_job_json(job: RenderJob, format: String, output_path: String) -> Result<(), String> {
    let text = match format.as_str() {
        "v1" => serde_json::to_string_pretty(&compat::export_job_to_legacy_v1(&job)),
        "v2" => serde_json::to_string_pretty(&compat::export_job_to_legacy_v2(&job)),
        _ => serde_json::to_string_pretty(&job),
    }
    .map_err(|e| e.to_string())?;

    if let Some(parent) = Path::new(&output_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(&output_path, text).map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_job(app: AppHandle, state: State<'_, AppState>, job_id: String) {
    state.queue.cancel_job(&app, &job_id);
}

#[tauri::command]
fn retry_job(app: AppHandle, state: State<'_, AppState>, job_id: String) {
    state.queue.retry_job(&app, &job_id);
}

#[tauri::command]
fn remove_job(app: AppHandle, state: State<'_, AppState>, job_id: String) {
    state.queue.remove_job(&app, &job_id);
}

#[tauri::command]
fn clear_finished_jobs(app: AppHandle, state: State<'_, AppState>) {
    state.queue.clear_finished(&app);
}

#[tauri::command]
fn set_queue_paused(state: State<'_, AppState>, paused: bool) -> bool {
    state.queue.is_paused.store(paused, Ordering::Relaxed);
    paused
}

#[tauri::command]
fn get_queue_flags(state: State<'_, AppState>) -> (bool, bool) {
    (
        state.queue.is_paused.load(Ordering::Relaxed),
        state.queue.watcher_running.load(Ordering::Relaxed),
    )
}

#[tauri::command]
fn set_watcher_running(app: AppHandle, state: State<'_, AppState>, running: bool) -> bool {
    state.queue.watcher_running.store(running, Ordering::Relaxed);
    if running {
        let cfg = state.config.read().clone();
        let added = state
            .queue
            .scan_watch_dirs_once(&app, &cfg, Some(&state.data_dir));
        state.queue.push_log(
            &app,
            "info",
            None,
            format!("Folder watcher started ({} pending file(s) queued)", added),
        );
    } else {
        state
            .queue
            .push_log(&app, "info", None, "Folder watcher stopped".into());
    }
    running
}

#[tauri::command]
fn scan_watch_folders_now(app: AppHandle, state: State<'_, AppState>) -> usize {
    state.queue.seen_watch_files.write().clear();
    let cfg = state.config.read().clone();
    state
        .queue
        .scan_watch_dirs_once(&app, &cfg, Some(&state.data_dir))
}

#[tauri::command]
fn get_history(state: State<'_, AppState>) -> HashMap<String, Vec<HistoryEntry>> {
    compat::load_history_file(&state.history_path())
}

#[tauri::command]
fn import_legacy_history(
    state: State<'_, AppState>,
    path: String,
) -> Result<(HashMap<String, Vec<HistoryEntry>>, usize), String> {
    let incoming = compat::load_history_file(Path::new(&path));
    let mut current = compat::load_history_file(&state.history_path());
    let mut added = 0usize;
    for (date, items) in incoming {
        let bucket = current.entry(date).or_default();
        for item in items {
            let exists = bucket
                .iter()
                .any(|x| x.name == item.name && x.time == item.time && x.url == item.url);
            if !exists {
                bucket.push(item);
                added += 1;
            }
        }
    }
    std::fs::create_dir_all(&state.data_dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&current).map_err(|e| e.to_string())?;
    std::fs::write(state.history_path(), json).map_err(|e| e.to_string())?;
    Ok((current, added))
}

#[tauri::command]
fn get_system_stats(state: State<'_, AppState>) -> SystemStats {
    let mut sys = state.sys.write();
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let cpu_usage = sys.global_cpu_usage();
    let memory_used_mb = sys.used_memory() / (1024 * 1024);
    let memory_total_mb = sys.total_memory() / (1024 * 1024);

    let jobs = state.queue.jobs.read();
    let pending_jobs = jobs.iter().filter(|j| j.status == JobStatus::Pending).count();
    let completed_jobs = jobs
        .iter()
        .filter(|j| j.status == JobStatus::Completed)
        .count();
    let failed_jobs = jobs.iter().filter(|j| j.status == JobStatus::Failed).count();

    SystemStats {
        cpu_usage,
        memory_used_mb,
        memory_total_mb,
        active_workers: state.queue.active_workers.load(Ordering::Relaxed),
        pending_jobs,
        completed_jobs,
        failed_jobs,
    }
}

#[tauri::command]
async fn ai_generate_cuts(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    transcript: String,
    custom_prompt: String,
    target_language: String,
    part_count: usize,
    force_video_mode: Option<bool>,
    part_label: Option<String>,
) -> Result<AiCutSuggestion, String> {
    let cfg = state.config.read().clone();
    let started = std::time::Instant::now();
    state.queue.push_log(
        &app,
        "info",
        None,
        format!(
            "[AI] Starting Video->JSON analysis ({}) via {}",
            if url.trim().is_empty() {
                "manual transcript"
            } else {
                url.trim()
            },
            cfg.ai.gemini_model
        ),
    );
    let res = ai::ai_generate_cuts(
        &url,
        &transcript,
        &custom_prompt,
        &target_language,
        part_count,
        force_video_mode.unwrap_or(false),
        part_label.as_deref().unwrap_or(""),
        &cfg,
    )
    .await;

    let elapsed = started.elapsed().as_secs_f64();
    match &res {
        Ok(sug) => state.queue.push_log(
            &app,
            "success",
            None,
            format!(
                "[AI] Done in {:.1}s | '{}' -> {} segment(s) ({})",
                elapsed,
                sug.title_top,
                sug.cuts.len(),
                sug.mode_used
            ),
        ),
        Err(e) => state.queue.push_log(
            &app,
            "error",
            None,
            format!("[AI] Failed after {:.1}s: {}", elapsed, e),
        ),
    }

    res.map_err(|e| e.to_string())
}

#[tauri::command]
fn ai_parse_segments_text(text: String) -> Result<AiCutSuggestion, String> {
    ai::parse_segments_text(&text).map_err(|e| e.to_string())
}

#[tauri::command]
fn ai_build_copyable_prompt(
    state: State<'_, AppState>,
    custom_prompt: String,
    target_language: String,
    exact_count: usize,
    append_format_rules: bool,
) -> String {
    let cfg = state.config.read().clone();
    ai::build_copyable_prompt(
        &custom_prompt,
        &target_language,
        exact_count,
        append_format_rules,
        &cfg,
    )
}

#[tauri::command]
fn ai_export_batch_json(
    jobs: Vec<RenderJob>,
    format: String,
    folder: String,
) -> Result<Vec<String>, String> {
    ai::export_batch_jobs_to_folder(&jobs, &format, Path::new(&folder))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn request_app_quit(app: AppHandle) {
    handle_quit_with_confirm(&app);
}

// ===== In-App GitHub Releases Auto-Updater Commands =====

#[tauri::command]
fn get_app_version() -> String {
    updater::CURRENT_VERSION.to_string()
}

#[tauri::command]
async fn check_for_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    repo: Option<String>,
) -> Result<updater::UpdateCheckResult, String> {
    let res = updater::check_for_updates(repo.as_deref()).await;
    match &res {
        Ok(info) => {
            if info.has_update {
                state.queue.push_log(
                    &app,
                    "success",
                    None,
                    format!(
                        "[UPDATE] New version available: v{} (current: v{})",
                        info.latest_version, info.current_version
                    ),
                );
            }
        }
        Err(err) => {
            state.queue.push_log(
                &app,
                "warn",
                None,
                format!("[UPDATE] Check failed: {}", err),
            );
        }
    }
    res.map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
    download_url: String,
    expected_sha256: Option<String>,
) -> Result<String, String> {
    let active = state.queue.active_process_count();
    if active > 0 {
        return Err(format!(
            "There are {} active render job(s) running. Please wait or cancel them before updating.",
            active
        ));
    }
    state.queue.push_log(
        &app,
        "info",
        None,
        format!("[UPDATE] Downloading update from {}", download_url),
    );
    updater::download_and_install_update(&app, &download_url, expected_sha256.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ai_rewrite_titles(
    state: State<'_, AppState>,
    title_top: String,
    titles_bottom: Vec<String>,
    target_language: String,
    custom_prompt: String,
) -> Result<AiTitleRewrite, String> {
    let cfg = state.config.read().clone();
    ai::ai_rewrite_titles(
        &title_top,
        &titles_bottom,
        &target_language,
        &custom_prompt,
        &cfg,
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ai_test_connection(
    app: AppHandle,
    state: State<'_, AppState>,
    api_key: String,
    model: String,
) -> Result<String, String> {
    let res = ai::test_gemini_connection(&api_key, &model).await;
    match &res {
        Ok(msg) => state
            .queue
            .push_log(&app, "success", None, format!("[AI] {}", msg)),
        Err(err) => state
            .queue
            .push_log(&app, "error", None, format!("[AI] Key check failed: {}", err)),
    }
    res.map_err(|e| e.to_string())
}

#[tauri::command]
async fn ai_list_models(api_key: String) -> Result<Vec<String>, String> {
    ai::ai_list_models(&api_key)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_schedules(state: State<'_, AppState>) -> Vec<ScheduledTask> {
    let mut guard = state.config.write();
    scheduler::refresh_all_next_runs(&mut guard.schedules);
    guard.schedules.clone()
}

#[tauri::command]
fn save_schedules(
    app: AppHandle,
    state: State<'_, AppState>,
    mut schedules: Vec<ScheduledTask>,
) -> Result<Vec<ScheduledTask>, String> {
    use tauri::Emitter;
    scheduler::refresh_all_next_runs(&mut schedules);
    {
        let mut guard = state.config.write();
        guard.schedules = schedules.clone();
    }
    state.save_config()?;
    let _ = app.emit("schedules-updated", &schedules);
    Ok(schedules)
}

#[tauri::command]
fn run_schedule_now(
    app: AppHandle,
    state: State<'_, AppState>,
    schedule_id: String,
) -> Result<String, String> {
    use tauri::Emitter;
    let cfg = state.config.read().clone();
    let task = cfg
        .schedules
        .iter()
        .find(|s| s.id == schedule_id)
        .cloned()
        .ok_or_else(|| "Schedule not found".to_string())?;

    let result = scheduler::execute_scheduled_action(
        &app,
        &state.queue,
        &cfg,
        &task,
        Some(&state.data_dir),
    );
    let now_iso = chrono::Local::now().to_rfc3339();

    let updated = {
        let mut guard = state.config.write();
        if let Some(stored) = guard.schedules.iter_mut().find(|s| s.id == schedule_id) {
            stored.last_run_at = Some(now_iso);
            stored.run_count = stored.run_count.saturating_add(1);
            stored.last_status = Some(match &result {
                Ok(m) => m.clone(),
                Err(e) => format!("Error: {}", e),
            });
        }
        scheduler::refresh_all_next_runs(&mut guard.schedules);
        guard.schedules.clone()
    };
    let _ = state.save_config();
    let _ = app.emit("schedules-updated", &updated);
    result
}

#[tauri::command]
fn validate_cron_expr(expr: String) -> Result<Option<String>, String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return Err("Cron expression must have exactly 5 fields: min hour dom month dow".into());
    }
    let mut probe = ScheduledTask::default();
    probe.trigger_type = "cron".into();
    probe.cron_expr = expr;
    probe.enabled = true;
    Ok(scheduler::compute_next_run_iso(&probe, &chrono::Local::now()))
}

#[tauri::command]
fn open_in_explorer(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    let target = if p.is_file() {
        p.parent().unwrap_or(p)
    } else {
        p
    };
    if !target.exists() {
        let _ = std::fs::create_dir_all(target);
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn resolve_bg_preview_path(state: State<'_, AppState>, bg_code: String) -> Option<String> {
    let cfg = state.config.read().clone();
    compat::resolve_bg_asset(&bg_code, &cfg).map(|(p, _)| p.to_string_lossy().to_string())
}

// ===== Group 1: Duplicate Video-ID Guard & Ledger Commands =====

#[tauri::command]
fn check_duplicate_source(
    state: State<'_, AppState>,
    channel_id: Option<String>,
    source_video: String,
) -> DuplicateCheckResult {
    ledger::check_duplicate(&state.ledger_path(), channel_id.as_deref(), &source_video)
}

#[tauri::command]
fn list_processed_sources(state: State<'_, AppState>) -> Vec<ProcessedSourceEntry> {
    let mut list = ledger::load_ledger(&state.ledger_path());
    list.reverse();
    list
}

#[tauri::command]
fn delete_processed_source(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut list = ledger::load_ledger(&state.ledger_path());
    list.retain(|e| e.id != id);
    ledger::save_ledger(&state.ledger_path(), &list).map_err(|e| e.to_string())
}

#[tauri::command]
fn clear_processed_sources(state: State<'_, AppState>) -> Result<(), String> {
    ledger::save_ledger(&state.ledger_path(), &[]).map_err(|e| e.to_string())
}

// ===== Group 4: Zalo & Telegram Notification Commands =====

#[tauri::command]
async fn test_zalo_notify(
    app: AppHandle,
    state: State<'_, AppState>,
    api_base: String,
    token: String,
    chat_ids: Vec<String>,
) -> Result<String, String> {
    let bot_name = notifier::zalo_get_me(&api_base, &token)
        .await
        .map_err(|e| e.to_string())?;
    let targets: Vec<String> = chat_ids
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if targets.is_empty() {
        return Ok(format!(
            "Zalo Bot '{}' verified OK (no chat IDs entered yet)",
            bot_name
        ));
    }
    let test_msg = format!(
        "[TikTok Studio RS] Zalo Bot connection test OK ({})",
        chrono::Local::now().format("%H:%M:%S")
    );
    for cid in &targets {
        notifier::zalo_send_message(&api_base, &token, cid, &test_msg)
            .await
            .map_err(|e| e.to_string())?;
    }
    let summary = format!(
        "Zalo Bot '{}' OK | Sent test message to {} chat(s)",
        bot_name,
        targets.len()
    );
    state
        .queue
        .push_log(&app, "success", None, format!("[NOTIFY] {}", summary));
    Ok(summary)
}

#[tauri::command]
async fn test_telegram_notify(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
    chat_id: String,
) -> Result<String, String> {
    let username = notifier::telegram_get_me(&token)
        .await
        .map_err(|e| e.to_string())?;
    if chat_id.trim().is_empty() {
        return Ok(format!(
            "Telegram Bot '@{}' verified OK (enter Chat ID to send test message)",
            username
        ));
    }
    let test_msg = format!(
        "[TikTok Studio RS] Telegram Bot connection test OK ({})",
        chrono::Local::now().format("%H:%M:%S")
    );
    notifier::telegram_send_message(&token, &chat_id, &test_msg)
        .await
        .map_err(|e| e.to_string())?;
    let summary = format!(
        "Telegram Bot '@{}' OK | Sent test message to {}",
        username,
        chat_id.trim()
    );
    state
        .queue
        .push_log(&app, "success", None, format!("[NOTIFY] {}", summary));
    Ok(summary)
}

#[tauri::command]
async fn discover_zalo_chat_ids(api_base: String, token: String) -> Result<Vec<String>, String> {
    notifier::zalo_discover_chat_ids(&api_base, &token)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn discover_telegram_chat_ids(token: String) -> Result<Vec<(String, String)>, String> {
    notifier::telegram_discover_chat_ids(&token)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn import_autopilot_notify_config(
    state: State<'_, AppState>,
    db_path: Option<String>,
) -> Result<(AppConfig, AutopilotImportResult), String> {
    let path_opt = db_path
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(Path::new);
    let report = {
        let mut guard = state.config.write();
        notifier::import_from_video_autopilot_sync(path_opt, &mut guard.notifications)
            .map_err(|e| e.to_string())?
    };
    state.save_config()?;
    Ok((state.config.read().clone(), report))
}

// ===== Group 4: Visual Asset Library Commands =====

#[tauri::command]
fn scan_asset_library(state: State<'_, AppState>) -> Vec<AssetItem> {
    let cfg = state.config.read().clone();
    assets::scan_asset_library(&cfg)
}

#[tauri::command]
async fn get_asset_thumbnail(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let cfg = state.config.read().clone();
    let cache_dir = state.data_dir.clone();
    assets::get_asset_thumbnail(Path::new(&path), &cfg, &cache_dir)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn init_asset_folders(base_dir: String) -> Result<Vec<String>, String> {
    assets::init_asset_folders(Path::new(&base_dir)).map_err(|e| e.to_string())
}

// ===== Group 4: TikTok Channel Tracker Commands =====

#[tauri::command]
fn list_tracked_tiktok_channels(state: State<'_, AppState>) -> Vec<TrackedTikTokChannel> {
    tiktok_tracker::load_tracked_channels(&state.tiktok_tracker_path())
}

#[tauri::command]
fn upsert_tracked_tiktok_channel(
    state: State<'_, AppState>,
    mut channel: TrackedTikTokChannel,
) -> Result<Vec<TrackedTikTokChannel>, String> {
    let input = if !channel.url.trim().is_empty() {
        channel.url.clone()
    } else {
        channel.handle.clone()
    };
    let (handle, url) = tiktok_tracker::normalize_tiktok_handle(&input).map_err(|e| e.to_string())?;
    channel.handle = handle;
    channel.url = url;
    if channel.id.trim().is_empty() {
        channel.id = uuid::Uuid::new_v4().to_string();
    }
    if channel.nickname.trim().is_empty() {
        channel.nickname = format!("@{}", channel.handle);
    }

    let path = state.tiktok_tracker_path();
    let mut list = tiktok_tracker::load_tracked_channels(&path);
    if let Some(existing) = list
        .iter_mut()
        .find(|c| c.id == channel.id || c.handle.eq_ignore_ascii_case(&channel.handle))
    {
        existing.handle = channel.handle;
        existing.url = channel.url;
        if !channel.nickname.trim().is_empty() {
            existing.nickname = channel.nickname;
        }
        existing.linked_channel_id = channel.linked_channel_id;
        existing.niche = channel.niche;
        existing.winning_template_id = channel.winning_template_id;
        existing.notes = channel.notes;
    } else {
        list.push(channel);
    }
    tiktok_tracker::save_tracked_channels(&path, &list).map_err(|e| e.to_string())?;
    Ok(list)
}

#[tauri::command]
fn remove_tracked_tiktok_channel(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<TrackedTikTokChannel>, String> {
    let path = state.tiktok_tracker_path();
    let mut list = tiktok_tracker::load_tracked_channels(&path);
    list.retain(|c| c.id != id);
    tiktok_tracker::save_tracked_channels(&path, &list).map_err(|e| e.to_string())?;
    Ok(list)
}

#[tauri::command]
fn record_manual_tiktok_stats(
    state: State<'_, AppState>,
    id: String,
    followers: u64,
    following: u64,
    hearts: u64,
    videos: u64,
) -> Result<TrackedTikTokChannel, String> {
    let path = state.tiktok_tracker_path();
    let mut list = tiktok_tracker::load_tracked_channels(&path);
    let ch = list
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(|| "Tracked TikTok channel not found".to_string())?;
    tiktok_tracker::upsert_daily_snapshot(&mut ch.history, followers, following, hearts, videos);
    ch.last_checked_at = Some(chrono::Local::now().to_rfc3339());
    ch.last_error = None;
    let updated = ch.clone();
    tiktok_tracker::save_tracked_channels(&path, &list).map_err(|e| e.to_string())?;
    Ok(updated)
}

#[tauri::command]
async fn refresh_tracked_tiktok_channel(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<TrackedTikTokChannel, String> {
    let path = state.tiktok_tracker_path();
    let list = tiktok_tracker::load_tracked_channels(&path);
    let target = list
        .iter()
        .find(|c| c.id == id)
        .cloned()
        .ok_or_else(|| "Tracked TikTok channel not found".to_string())?;

    let profile_dir = state.data_dir.join("tiktok_profile");
    let fetch_res = tiktok_tracker::fetch_tiktok_public_stats(&target.url, &profile_dir).await;

    let mut list2 = tiktok_tracker::load_tracked_channels(&path);
    let ch = list2
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(|| "Tracked TikTok channel not found".to_string())?;

    match fetch_res {
        Ok(stats) => {
            if !stats.handle.is_empty() {
                ch.handle = stats.handle;
                ch.url = format!("https://www.tiktok.com/@{}", ch.handle);
            }
            if !stats.nickname.is_empty() {
                ch.nickname = stats.nickname;
            }
            if !stats.avatar.is_empty() {
                ch.avatar = stats.avatar;
            }
            ch.verified = stats.verified;
            ch.last_checked_at = Some(chrono::Local::now().to_rfc3339());
            ch.last_error = None;
            tiktok_tracker::upsert_daily_snapshot(
                &mut ch.history,
                stats.followers,
                stats.following,
                stats.hearts,
                stats.videos,
            );
            let updated = ch.clone();
            tiktok_tracker::save_tracked_channels(&path, &list2).map_err(|e| e.to_string())?;
            state.queue.push_log(
                &app,
                "success",
                None,
                format!(
                    "[TRACKER] Refreshed @{}: {} followers, {} likes, {} videos",
                    updated.handle, stats.followers, stats.hearts, stats.videos
                ),
            );
            Ok(updated)
        }
        Err(err) => {
            let err_s = err.to_string();
            ch.last_error = Some(err_s.clone());
            let _ = tiktok_tracker::save_tracked_channels(&path, &list2);
            state.queue.push_log(
                &app,
                "warn",
                None,
                format!("[TRACKER] Refresh @{} failed: {}", target.handle, err_s),
            );
            Err(err_s)
        }
    }
}

/// Runs a self-contained GPU render benchmark using synthetic lavfi test video to prove
/// full pipeline functionality (Rust text PNG + rounded mask + FFmpeg NVENC/x264).
#[tauri::command]
async fn run_pipeline_self_test(state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state.config.read().clone();
    let ffmpeg = media::resolve_ffmpeg(&cfg).ok_or("FFmpeg not found")?;
    let status = media::probe_tool_status(&cfg).await;
    let enc = if cfg.hardware.encoder == "auto" {
        status.recommended_encoder.clone()
    } else {
        cfg.hardware.encoder.clone()
    };

    let test_dir = state.data_dir.join("self_test");
    std::fs::create_dir_all(&test_dir).map_err(|e| e.to_string())?;
    let sample_src = test_dir.join("synthetic_src.mp4");
    let sample_out = test_dir.join("rendered_tiktok_test.mp4");

    // Generate 4s 1280x720 synthetic source video with tone audio
    let gen_status = media::make_command(&ffmpeg)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=1280x720:rate=30:duration=4",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=4",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
            &sample_src.to_string_lossy(),
        ])
        .status()
        .await
        .map_err(|e| e.to_string())?;

    if !gen_status.success() {
        return Err("Failed to generate synthetic test source video".into());
    }

    let mut job = RenderJob::default();
    job.name = "SelfTest".into();
    job.template_id = "viral_blur".into();
    job.title_top = "TIKTOK STUDIO RS GPU PIPELINE".into();
    job.title_bottom = "PART 1: Native Rust + NVENC Render".into();
    job.speed_factor = 1.2;
    job.cuts = vec![CutSegment {
        start_sec: 0.0,
        end_sec: 3.5,
        title_bottom: job.title_bottom.clone(),
        flip: false,
        speed_override: None,
    }];

    let started = std::time::Instant::now();
    let mut last_fps = 0.0f32;
    let mut last_speed = 0.0f32;

    render::render_clip_file(
        &job,
        &job.cuts,
        &job.title_top,
        &job.title_bottom,
        &sample_src,
        None,
        &sample_out,
        &cfg,
        &enc,
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
        |p| {
            if p.fps > 0.0 {
                last_fps = p.fps;
            }
            if p.speed_x > 0.0 {
                last_speed = p.speed_x;
            }
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    let elapsed = started.elapsed().as_secs_f64();
    let size_kb = std::fs::metadata(&sample_out)
        .map(|m| m.len() / 1024)
        .unwrap_or(0);

    Ok(format!(
        "OK | Encoder: {} | Time: {:.2}s | FPS: {:.1} | Speed: {:.2}x | Output: {} ({} KB)",
        enc,
        elapsed,
        last_fps,
        last_speed,
        sample_out.display(),
        size_kb
    ))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("./data"));
            updater::cleanup_old_update_backup();
            let cfg = load_or_init_config(&data_dir);
            apply_native_window_theme(app.handle(), &cfg.theme);
            let _ = workspace::ensure_workspace_dirs(&cfg, &data_dir);
            let config_arc = Arc::new(RwLock::new(cfg));
            let queue_arc = Arc::new(QueueEngine::default());
            let downloader_arc = Arc::new(downloader::YouTubeDownloader::default());
            let sys_arc = Arc::new(RwLock::new(System::new_all()));

            queue::spawn_queue_dispatcher(
                app.handle().clone(),
                queue_arc.clone(),
                config_arc.clone(),
                data_dir.clone(),
            );
            scheduler::spawn_scheduler_loop(
                app.handle().clone(),
                queue_arc.clone(),
                config_arc.clone(),
                data_dir.clone(),
            );

            let enabled_scheds = config_arc
                .read()
                .schedules
                .iter()
                .filter(|s| s.enabled)
                .count();
            let max_w = config_arc.read().hardware.max_workers;
            queue_arc.push_log(
                app.handle(),
                "success",
                None,
                format!(
                    "[SYS] Engine ready | Workers: {} | Active schedules: {}",
                    max_w, enabled_scheds
                ),
            );

            app.manage(AppState {
                config: config_arc,
                queue: queue_arc,
                downloader: downloader_arc,
                data_dir,
                sys: sys_arc,
            });

            // Build native Windows System Tray icon & menu
            let open_item = MenuItem::with_id(
                app,
                "tray_open",
                locale_tray_str("open", "Open TikTok Studio RS"),
                true,
                None::<&str>,
            )?;
            let pause_item = MenuItem::with_id(
                app,
                "tray_toggle_pause",
                locale_tray_str("togglePause", "Pause / Resume Queue"),
                true,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(
                app,
                "tray_quit",
                locale_tray_str("quit", "Quit Completely"),
                true,
                None::<&str>,
            )?;
            let tray_menu = Menu::with_items(app, &[&open_item, &pause_item, &sep, &quit_item])?;

            let tray_icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))
                .ok()
                .or_else(|| app.default_window_icon().cloned());

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .tooltip(locale_tray_str("tooltip", "TikTok Studio RS"))
                .on_menu_event(|app_handle, event| match event.id.as_ref() {
                    "tray_open" => show_main_window(app_handle),
                    "tray_toggle_pause" => {
                        if let Some(st) = app_handle.try_state::<AppState>() {
                            let cur = st.queue.is_paused.load(Ordering::Relaxed);
                            let next = !cur;
                            st.queue.is_paused.store(next, Ordering::Relaxed);
                            let watcher = st.queue.watcher_running.load(Ordering::Relaxed);
                            let _ = app_handle.emit("queue-flags-changed", (next, watcher));
                            st.queue.push_log(
                                app_handle,
                                "info",
                                None,
                                format!(
                                    "[TRAY] Queue workers {}",
                                    if next { "paused" } else { "resumed" }
                                ),
                            );
                        }
                    }
                    "tray_quit" => handle_quit_with_confirm(app_handle),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = tray_icon {
                tray_builder = tray_builder.icon(icon);
            }
            let _ = tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // Hide to system tray so renders, folder watcher, and cron jobs stay alive
                api.prevent_close();
                let _ = window.hide();
                if let Some(st) = window.app_handle().try_state::<AppState>() {
                    st.queue.push_log(
                        window.app_handle(),
                        "info",
                        None,
                        "[TRAY] Window minimized to system tray (running in background)".into(),
                    );
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            update_config,
            import_legacy_config,
            get_tool_status,
            list_fonts,
            render_preview_image,
            get_queue,
            get_logs,
            clear_logs,
            enqueue_job,
            get_workspace_dirs,
            list_workspace_jsons,
            upload_jsons_to_can_lam,
            save_job_to_can_lam,
            enqueue_all_can_lam,
            move_workspace_json,
            retry_all_failed_jsons,
            delete_workspace_json,
            ytdl_get_tasks,
            ytdl_add_and_start,
            ytdl_retry_failed,
            ytdl_stop,
            ytdl_remove_task,
            ytdl_clear_completed,
            import_job_files,
            parse_job_json_text,
            export_job_json,
            cancel_job,
            retry_job,
            remove_job,
            clear_finished_jobs,
            set_queue_paused,
            get_queue_flags,
            set_watcher_running,
            scan_watch_folders_now,
            get_history,
            import_legacy_history,
            get_system_stats,
            ai_generate_cuts,
            ai_parse_segments_text,
            ai_build_copyable_prompt,
            ai_export_batch_json,
            request_app_quit,
            get_app_version,
            check_for_updates,
            install_app_update,
            ai_rewrite_titles,
            ai_test_connection,
            ai_list_models,
            open_in_explorer,
            resolve_bg_preview_path,
            run_pipeline_self_test,
            get_schedules,
            save_schedules,
            run_schedule_now,
            validate_cron_expr,
            check_duplicate_source,
            list_processed_sources,
            delete_processed_source,
            clear_processed_sources,
            test_zalo_notify,
            test_telegram_notify,
            discover_zalo_chat_ids,
            discover_telegram_chat_ids,
            import_autopilot_notify_config,
            scan_asset_library,
            get_asset_thumbnail,
            init_asset_folders,
            list_tracked_tiktok_channels,
            upsert_tracked_tiktok_channel,
            remove_tracked_tiktok_channel,
            record_manual_tiktok_stats,
            refresh_tracked_tiktok_channel,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TikTok Studio RS");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_parse_real_legacy_v1_json() {
        let p = Path::new(r"D:\codes\TikTok_app\TikTok_Tool_Pro\TikTok_Tool_Pro\JSON_V1\DA_XONG\14-01.json");
        if !p.exists() {
            return;
        }
        let job = compat::parse_job_json_file(p).expect("V1 parse failed");
        assert_eq!(job.source_format, "v1");
        assert_eq!(job.cuts.len(), 12);
        assert!(!job.concat_cuts);
        assert_eq!(job.legacy_font.as_deref(), Some("4"));
        assert_eq!(job.legacy_text_color.as_deref(), Some("10"));
        assert_eq!(job.legacy_bg_color.as_deref(), Some("2"));
        assert!((job.cuts[0].start_sec - 94.0).abs() < 0.01);
        assert!((job.cuts[0].end_sec - 187.0).abs() < 0.01);
    }

    #[test]
    fn test_parse_real_legacy_v2_json() {
        let p = Path::new(r"D:\codes\TikTok_app\TikTok_Tool_Pro\TikTok_Tool_Pro\JSON_V2\DA_XONG\1510.03.json");
        if !p.exists() {
            return;
        }
        let job = compat::parse_job_json_file(p).expect("V2 parse failed");
        assert_eq!(job.source_format, "v2");
        assert!(job.concat_cuts);
        assert_eq!(job.template_id, "tem2");
        assert_eq!(job.crop_ratio.as_deref(), Some("4:3"));
        assert_eq!(job.bg_code.as_deref(), Some("N.v.1"));
        assert!((job.speed_factor - 1.2).abs() < 0.01);
        assert!(job.auto_sub);
        assert_eq!(job.cuts.len(), 1);
    }

    #[test]
    fn test_import_real_legacy_config() {
        let p = Path::new(r"D:\codes\TikTok_app\TikTok_Tool_Pro\TikTok_Tool_Pro\config.json");
        if !p.exists() {
            return;
        }
        let mut cfg = AppConfig::default();
        let summary = compat::import_legacy_config_json(p, &mut cfg).expect("Config import failed");
        assert!(summary.contains("channels"));
        assert_eq!(cfg.employee_info.code, "N");
        assert_eq!(cfg.root_map.get("N").map(|s| s.as_str()), Some(r"E:\Ngan"));
        assert!(cfg.channels.contains_key("012-Tri"));
        assert!(cfg.v1_presets.contains_key("M1K1"));
        assert!(!cfg.watcher.watch_dirs.is_empty());
    }

    #[test]
    fn test_native_rust_text_overlay_and_ass_generation() {
        let cfg = AppConfig::default();
        let tpl = VideoTemplate::viral_blur_cinema();
        let tmp = std::env::temp_dir().join("tt_studio_rs_unit_test");
        let _ = std::fs::create_dir_all(&tmp);

        let overlay_path = tmp.join("overlay.png");
        text_renderer::render_overlay_png(
            &tpl,
            "Testing Unicode: Vietnamese & Espanol!",
            "PART 1: Crisp Native Rust Banner",
            &cfg,
            &overlay_path,
        )
        .expect("Overlay PNG failed");
        let meta = std::fs::metadata(&overlay_path).expect("Missing overlay PNG");
        assert!(meta.len() > 1000);

        let mask_path = tmp.join("mask.png");
        text_renderer::render_rounded_mask_png(900, 600, 28, &mask_path).expect("Mask PNG failed");
        assert!(std::fs::metadata(&mask_path).unwrap().len() > 200);

        let ass_path = tmp.join("karaoke.ass");
        let segs = vec![whisper::TimedSegment {
            text: "Hello TikTok Studio Rust".into(),
            start: 0.2,
            end: 2.2,
            words: vec![],
        }];
        whisper::write_styled_ass(&segs, &tpl, &ass_path).expect("ASS generation failed");
        let ass_content = std::fs::read_to_string(&ass_path).unwrap();
        assert!(ass_content.contains("Dialogue:"));
        assert!(ass_content.contains("PlayResX: 1080"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_end_to_end_gpu_ffmpeg_render_pipeline() {
        let cfg = AppConfig::default();
        let Some(ffmpeg) = media::resolve_ffmpeg(&cfg) else {
            return;
        };
        let Some(ffprobe) = media::resolve_ffprobe(&cfg) else {
            return;
        };

        let status = media::probe_tool_status(&cfg).await;
        assert!(status.ffmpeg_ok);
        println!("Recommended encoder: {}", status.recommended_encoder);

        let tmp = std::env::temp_dir().join("tt_studio_rs_e2e_render");
        let _ = std::fs::create_dir_all(&tmp);
        let src = tmp.join("src.mp4");
        let out = tmp.join("tiktok_out.mp4");
        let ass = tmp.join("sub.ass");

        // Create 3-second synthetic 1280x720 video with sine audio
        let st = media::make_command(&ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1280x720:rate=30:duration=3",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=3",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac",
                &src.to_string_lossy(),
            ])
            .status()
            .await
            .expect("Failed to create test video");
        assert!(st.success());

        let tpl = VideoTemplate::viral_blur_cinema();
        let segs = vec![whisper::TimedSegment {
            text: "Rust GPU Video Engine Works Fast".into(),
            start: 0.1,
            end: 2.3,
            words: vec![],
        }];
        whisper::write_styled_ass(&segs, &tpl, &ass).expect("ASS write failed");

        let mut job = RenderJob::default();
        job.name = "E2E_Test".into();
        job.template_id = "viral_blur".into();
        job.title_top = "RUST GPU ENGINE E2E".into();
        job.title_bottom = "PART 1: Single Pass NVENC".into();
        job.speed_factor = 1.2;
        job.cuts = vec![CutSegment {
            start_sec: 0.0,
            end_sec: 2.8,
            title_bottom: job.title_bottom.clone(),
            flip: true,
            speed_override: None,
        }];

        let started = std::time::Instant::now();
        render::render_clip_file(
            &job,
            &job.cuts,
            &job.title_top,
            &job.title_bottom,
            &src,
            Some(&ass),
            &out,
            &cfg,
            &status.recommended_encoder,
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
            |_p| {},
        )
        .await
        .expect("End-to-end render failed");

        let elapsed = started.elapsed().as_secs_f64();
        let info = media::probe_media(&ffprobe, &out)
            .await
            .expect("Output video probe failed");
        println!(
            "Rendered 1080x1920 video in {:.2}s using {} ({}x{}, {:.2}s, audio={})",
            elapsed, status.recommended_encoder, info.width, info.height, info.duration_sec, info.has_audio
        );
        assert_eq!(info.width, 1080);
        assert_eq!(info.height, 1920);
        assert!(info.has_audio);
        assert!(info.duration_sec > 1.5);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_cron_scheduler_matching_and_next_run() {
        use chrono::{Local, TimeZone};
        let dt = Local.with_ymd_and_hms(2026, 12, 19, 8, 30, 0).unwrap();
        assert!(scheduler::cron_matches("30 8 * * *", &dt));
        assert!(scheduler::cron_matches("*/15 8-10 * * *", &dt));
        assert!(!scheduler::cron_matches("0 9 * * *", &dt));

        let mut daily = ScheduledTask::default();
        daily.trigger_type = "daily".into();
        daily.time_hhmm = "08:30".into();
        daily.days_of_week = vec![1, 2, 3, 4, 5, 6, 7];
        assert!(scheduler::should_fire_at_minute(&daily, &dt, None));
        assert!(!scheduler::should_fire_at_minute(
            &daily,
            &dt,
            Some(dt.timestamp() / 60)
        ));

        let next = scheduler::compute_next_run_iso(&daily, &dt);
        assert!(next.is_some());
    }

    #[test]
    fn test_gemini_key_endpoint_routing() {
        let aq_urls = ai::build_gemini_endpoints("AQ.TestKey123", "gemini-3.8-flash");
        assert_eq!(
            aq_urls[0].0,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.8-flash:generateContent"
        );
        assert!(aq_urls[1]
            .0
            .starts_with("https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-3.8-flash:generateContent"));

        let studio_urls = ai::build_gemini_endpoints("AIzaSyTestKey123", "gemini-3.5-flash-lite");
        assert_eq!(studio_urls.len(), 1);
        assert_eq!(
            studio_urls[0].0,
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.5-flash-lite:generateContent"
        );
    }

    #[test]
    fn test_multi_format_segment_parser_and_key_rotation() {
        // 1. Pipe format (cutYoutube standard)
        let pipe = "Name: Secret Billionaire Story | start_1: 0:46 | end_1: 2:46 | title_bottom_1: The Hidden Letter | start_2: 4:10 | end_2: 6:05 | title_bottom_2: Shocking Reveal";
        let res_pipe = ai::parse_segments_text(pipe).expect("pipe parse failed");
        assert_eq!(res_pipe.title_top, "Secret Billionaire Story");
        assert_eq!(res_pipe.cuts.len(), 2);
        assert_eq!(res_pipe.cuts[0].start, "00:46");
        assert_eq!(res_pipe.cuts[0].end, "02:46");
        assert_eq!(res_pipe.cuts[1].title_bottom, "Shocking Reveal");

        // 2. Markdown table format
        let table = "| Part | Start | End | Title |\n| --- | --- | --- | --- |\n| P1 | 01:10 | 02:55 | First twist |\n| P2 | 05:00 | 06:40 | Final showdown |";
        let res_tbl = ai::parse_segments_text(table).expect("table parse failed");
        assert_eq!(res_tbl.cuts.len(), 2);
        assert_eq!(res_tbl.cuts[0].title_bottom, "First twist");

        // 3. Line ranges format
        let lines = "00:30 - 02:15 Opening drama\n04:20 -> 06:00 Big secret";
        let res_lines = ai::parse_segments_text(lines).expect("lines parse failed");
        assert_eq!(res_lines.cuts.len(), 2);
        assert_eq!(res_lines.cuts[1].start, "04:20");

        // 4. Multi-key rotation collection deduplication
        let mut cfg = AppConfig::default();
        cfg.ai.gemini_api_key = "AQ.KeyOne\nAQ.KeyTwo".into();
        cfg.ai.gemini_api_keys = vec!["AQ.KeyTwo".into(), "AIzaKeyThree".into()];
        let keys = ai::collect_gemini_keys(&cfg);
        assert_eq!(keys.len(), 3);
    }

    #[tokio::test]
    async fn test_three_channels_demo_render_automation() {
        let cfg = AppConfig::default();
        let Some(ffmpeg) = media::resolve_ffmpeg(&cfg) else {
            return;
        };
        let Some(ffprobe) = media::resolve_ffprobe(&cfg) else {
            return;
        };

        // Ensure all 3 demo channels exist in default config
        assert!(cfg.channels.contains_key("CH01-DramaVN"));
        assert!(cfg.channels.contains_key("CH02-TechBrief"));
        assert!(cfg.channels.contains_key("CH03-CinemaViral"));

        let status = media::probe_tool_status(&cfg).await;
        assert!(status.ffmpeg_ok);
        let encoder = status.recommended_encoder.clone();

        let demo_root = Path::new(r"D:\codes\TikTok_app\tiktok-studio-rs\demo_outputs");
        let jobs_dir = demo_root.join("jobs");
        let frames_dir = demo_root.join("frames");
        std::fs::create_dir_all(&jobs_dir).expect("create jobs dir");
        std::fs::create_dir_all(&frames_dir).expect("create frames dir");

        // Synthesize a 12-second 1280x720 source video with rich visual bars + audio
        let src_video = demo_root.join("demo_source_12s.mp4");
        let gen = media::make_command(&ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1280x720:rate=30:duration=12",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=520:duration=12",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-c:a",
                "aac",
                &src_video.to_string_lossy(),
            ])
            .status()
            .await
            .expect("generate demo source");
        assert!(gen.success());

        // Define 3 distinct channel demo jobs (V1, V2, V3) with custom banner styles
        let mut tpl_ch1 = VideoTemplate::v1_classic();
        tpl_ch1.watermark.enabled = true;
        tpl_ch1.watermark.text = "@DramaGiaTocVN".into();
        tpl_ch1.top_text.box_color = "#DC2626".into();
        tpl_ch1.top_text.box_opacity = 0.95;
        tpl_ch1.top_text.text_color = "#FFFFFF".into();
        tpl_ch1.top_text.font_size = 56.0;
        tpl_ch1.bottom_text.box_color = "#111827".into();
        tpl_ch1.bottom_text.box_opacity = 0.90;
        tpl_ch1.bottom_text.text_color = "#FFE600".into();

        let mut job1 = RenderJob::default();
        job1.name = "CH01-DramaVN_Demo".into();
        job1.source_format = "v1".into();
        job1.source_video = src_video.to_string_lossy().to_string();
        job1.channel_id = Some("CH01-DramaVN".into());
        job1.template_id = "v1_classic".into();
        job1.template_override = Some(tpl_ch1);
        job1.crop_ratio = Some("16:9".into());
        job1.speed_factor = 1.0;
        job1.title_top = "SECRET FAMILY PLOT TWIST".into();
        job1.title_bottom = "PART 1: Unexpected Confrontation".into();
        job1.cuts = vec![CutSegment {
            start_sec: 0.0,
            end_sec: 3.5,
            title_bottom: "PART 1: Unexpected Confrontation".into(),
            flip: false,
            speed_override: None,
        }];

        let mut job2 = RenderJob::default();
        job2.name = "CH02-TechBrief_Demo".into();
        job2.source_format = "v2".into();
        job2.concat_cuts = true;
        job2.source_video = src_video.to_string_lossy().to_string();
        job2.channel_id = Some("CH02-TechBrief".into());
        job2.template_id = "tem2".into();
        job2.crop_ratio = Some("4:3".into());
        job2.speed_factor = 1.2;
        job2.auto_sub = true;
        job2.title_top = "PALANTIR TECH EMPIRE BRIEF".into();
        job2.title_bottom = "PART 2: 4:3 Card + Auto Sub".into();
        job2.cuts = vec![CutSegment {
            start_sec: 4.0,
            end_sec: 7.5,
            title_bottom: "PART 2: 4:3 Card + Auto Sub".into(),
            flip: true,
            speed_override: None,
        }];

        let mut tpl_ch3 = VideoTemplate::viral_blur_cinema();
        tpl_ch3.watermark.enabled = true;
        tpl_ch3.watermark.text = "@ReviewPhim60s".into();
        tpl_ch3.video_box.anti_copyright_micro_zoom = true;
        tpl_ch3.video_box.anti_copyright_vignette = true;

        let mut job3 = RenderJob::default();
        job3.name = "CH03-CinemaViral_Demo".into();
        job3.source_format = "v3".into();
        job3.source_video = src_video.to_string_lossy().to_string();
        job3.channel_id = Some("CH03-CinemaViral".into());
        job3.template_id = "viral_blur".into();
        job3.template_override = Some(tpl_ch3);
        job3.crop_ratio = Some("16:9".into());
        job3.speed_factor = 1.15;
        job3.auto_sub = true;
        job3.title_top = "CINEMA 60S VIRAL RECAP".into();
        job3.title_bottom = "PART 3: Neon Blur + Karaoke Sub".into();
        job3.cuts = vec![CutSegment {
            start_sec: 8.0,
            end_sec: 11.5,
            title_bottom: "PART 3: Neon Blur + Karaoke Sub".into(),
            flip: false,
            speed_override: None,
        }];

        let demo_specs = [
            ("CH01-DramaVN", job1, None),
            (
                "CH02-TechBrief",
                job2,
                Some("Inside the hidden tech empire surveillance deal"),
            ),
            (
                "CH03-CinemaViral",
                job3,
                Some("Cinema recap sixty seconds viral plot twist"),
            ),
        ];

        for (ch_id, job, sample_sub_text) in demo_specs {
            // Persist exportable job JSON for reference
            let json_path = jobs_dir.join(format!("{}.json", ch_id));
            let json_str = match job.source_format.as_str() {
                "v1" => serde_json::to_string_pretty(&compat::export_job_to_legacy_v1(&job)).unwrap(),
                "v2" => serde_json::to_string_pretty(&compat::export_job_to_legacy_v2(&job)).unwrap(),
                _ => serde_json::to_string_pretty(&job).unwrap(),
            };
            std::fs::write(&json_path, json_str).expect("write demo json");

            // Optional styled ASS subtitle track for auto-sub channels
            let ass_opt = if let Some(text) = sample_sub_text {
                let tpl = compat::resolve_effective_template(&job, &cfg);
                let ass_p = demo_root.join(format!("{}_sub.ass", ch_id));
                let segs = vec![whisper::TimedSegment {
                    text: text.to_string(),
                    start: 0.2,
                    end: 2.6,
                    words: vec![],
                }];
                whisper::write_styled_ass(&segs, &tpl, &ass_p).expect("write demo ass");
                Some(ass_p)
            } else {
                None
            };

            let ch_out_dir = demo_root.join(ch_id);
            std::fs::create_dir_all(&ch_out_dir).expect("create channel out dir");
            let out_mp4 = ch_out_dir.join(format!("{}_demo.mp4", ch_id));

            let t0 = std::time::Instant::now();
            render::render_clip_file(
                &job,
                &job.cuts,
                &job.title_top,
                &job.title_bottom,
                &src_video,
                ass_opt.as_deref(),
                &out_mp4,
                &cfg,
                &encoder,
                Arc::new(std::sync::atomic::AtomicBool::new(false)),
                |_p| {},
            )
            .await
            .expect("channel demo render failed");
            let elapsed = t0.elapsed().as_secs_f64();

            if let Some(ref ap) = ass_opt {
                let _ = std::fs::remove_file(ap);
            }

            let info = media::probe_media(&ffprobe, &out_mp4)
                .await
                .expect("probe channel output");
            assert_eq!(info.width, 1080);
            assert_eq!(info.height, 1920);
            assert!(info.has_audio);
            assert!(info.duration_sec >= 2.4);

            // Extract verification screenshot frame at t=1.2s
            let frame_png = frames_dir.join(format!("{}_frame.png", ch_id));
            let shot = media::make_command(&ffmpeg)
                .args([
                    "-y",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-ss",
                    "1.2",
                    "-i",
                    &out_mp4.to_string_lossy(),
                    "-frames:v",
                    "1",
                    &frame_png.to_string_lossy(),
                ])
                .status()
                .await
                .expect("extract frame");
            assert!(shot.success());

            let kb = std::fs::metadata(&out_mp4).map(|m| m.len() / 1024).unwrap_or(0);
            println!(
                "DEMO OK | {} ({}) | {}x{} | {:.2}s clip rendered in {:.2}s via {} | {} KB | {}",
                ch_id,
                job.source_format.to_uppercase(),
                info.width,
                info.height,
                info.duration_sec,
                elapsed,
                encoder,
                kb,
                out_mp4.display()
            );
        }
    }

    #[test]
    fn test_monetization_crp_guard_and_duplicate_ledger() {
        let k1 = ledger::normalize_source_key("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s");
        let k2 = ledger::normalize_source_key("https://youtu.be/dQw4w9WgXcQ");
        let k3 = ledger::normalize_source_key("https://www.youtube.com/shorts/dQw4w9WgXcQ");
        assert_eq!(k1, "yt:dQw4w9WgXcQ");
        assert_eq!(k1, k2);
        assert_eq!(k2, k3);

        let tmp_dir = std::env::temp_dir().join(format!("tt_ledger_test_{}", uuid::Uuid::new_v4()));
        let ledger_file = tmp_dir.join("processed_sources.json");
        ledger::record_processed_source(
            &ledger_file,
            Some("CH01-DramaVN"),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "demo_job",
            3,
        )
        .expect("record ledger failed");

        let dup_same = ledger::check_duplicate(
            &ledger_file,
            Some("CH01-DramaVN"),
            "https://youtu.be/dQw4w9WgXcQ",
        );
        assert!(dup_same.is_duplicate);
        assert_eq!(dup_same.matches.len(), 1);

        let dup_other = ledger::check_duplicate(
            &ledger_file,
            Some("CH02-TechBrief"),
            "https://youtu.be/dQw4w9WgXcQ",
        );
        assert!(!dup_other.is_duplicate);
        assert_eq!(dup_other.other_channel_matches.len(), 1);

        // CRP auto-extend test at 1.2x speed (60s source -> 50s output -> extend to >= 62s output => 74.4s source)
        let mut cuts = vec![CutSegment {
            start_sec: 10.0,
            end_sec: 70.0,
            title_bottom: "Part 1".into(),
            flip: false,
            speed_override: None,
        }];
        let adjusted = ledger::auto_extend_cuts_for_crp(&mut cuts, 1.2, false, 62.0, Some(300.0));
        assert_eq!(adjusted, 1);
        let eff = ledger::effective_cut_duration_sec(&cuts[0], 1.2);
        assert!(eff >= 61.95);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_notifier_autopilot_import_assets_and_tiktok_parser() {
        // 1. Token redaction & chunking
        let redacted = notifier::sanitize_token_text("Error calling /botSECRET123/send", "SECRET123");
        assert!(!redacted.contains("SECRET123"));
        let chunks = notifier::split_message_chunks(&"a".repeat(250), 100);
        assert_eq!(chunks.len(), 3);

        // 2. Import from local video-autopilot DB if present on machine
        let ap_db = Path::new(notifier::DEFAULT_AUTOPILOT_DB_PATH);
        if ap_db.is_file() {
            let mut notif = NotificationSettings::default();
            let rep = notifier::import_from_video_autopilot_sync(Some(ap_db), &mut notif)
                .expect("autopilot import failed");
            assert!(rep.zalo_found);
            assert!(rep.zalo_chat_count >= 1);
            assert!(!notif.zalo_bot_token.is_empty());
            assert!(!rep.telegram_found);
            println!("Autopilot import verified: {}", rep.message);
        }

        // 3. Asset library scanning
        let tmp_assets =
            std::env::temp_dir().join(format!("tt_assets_test_{}", uuid::Uuid::new_v4()));
        assets::init_asset_folders(&tmp_assets).expect("init folders");
        std::fs::write(tmp_assets.join("v").join("1.mp4"), b"dummy").unwrap();
        std::fs::write(tmp_assets.join("outros").join("cta_part2.mp4"), b"dummy").unwrap();
        let mut cfg = AppConfig::default();
        cfg.employee_info.code = "N".into();
        cfg.employee_info.asset_dir = tmp_assets.to_string_lossy().to_string();
        let found = assets::scan_asset_library(&cfg);
        assert!(found.iter().any(|a| a.bg_code.as_deref() == Some("N.v.1")));
        assert!(found.iter().any(|a| a.category == "outro"));
        let _ = std::fs::remove_dir_all(&tmp_assets);

        // 4. TikTok handle normalization & HTML rehydration parser
        let (h, u) = tiktok_tracker::normalize_tiktok_handle("https://www.tiktok.com/@Demo.User_1/")
            .expect("handle normalize");
        assert_eq!(h, "demo.user_1");
        assert_eq!(u, "https://www.tiktok.com/@demo.user_1");

        let sample_html = r#"<html><head><script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">{"__DEFAULT_SCOPE__":{"webapp.user-detail":{"statusCode":0,"userInfo":{"user":{"uniqueId":"demo_creator","nickname":"Demo Creator","verified":true},"statsV2":{"followerCount":"125430","followingCount":"18","heartCount":"4820190","videoCount":"87"}}}}}</script></head><body></body></html>"#;
        let parsed =
            tiktok_tracker::parse_tiktok_profile_html(sample_html).expect("tiktok parse failed");
        assert_eq!(parsed.handle, "demo_creator");
        assert_eq!(parsed.followers, 125430);
        assert_eq!(parsed.hearts, 4820190);
        assert_eq!(parsed.videos, 87);

        let waf_html = "<html><script>SlardarWAF</script></html>";
        assert!(tiktok_tracker::parse_tiktok_profile_html(waf_html).is_err());

        // 5. Updater semver comparison
        assert_eq!(updater::parse_semver("v1.2.3"), (1, 2, 3));
        assert!(updater::is_newer_version("1.0.0", "1.0.1"));
        assert!(updater::is_newer_version("1.0.9", "1.1.0"));
        assert!(!updater::is_newer_version("1.0.0", "1.0.0"));
        assert!(!updater::is_newer_version("1.2.0", "1.1.9"));
    }

    #[test]
    fn test_workspace_multi_json_upload_and_rollback_retry_order() {
        let tmp = std::env::temp_dir().join(format!("tt_ws_test_{}", uuid::Uuid::new_v4()));
        let src_dir = tmp.join("incoming");
        let ws_dir = tmp.join("workspace");
        let data_dir = tmp.join("data");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&data_dir).unwrap();

        let v1_json = src_dir.join("clip_v1.json");
        std::fs::write(
            &v1_json,
            r#"{"url":"https://youtu.be/dQw4w9WgXcQ","title_top":"V1 Title","cuts":[{"start":"00:10","end":"01:15","title_bottom":"Part 1"}]}"#,
        )
        .unwrap();
        let v2_json = src_dir.join("clip_v2.json");
        std::fs::write(
            &v2_json,
            r#"{"version":"v2","source_video":"https://youtu.be/dQw4w9WgXcQ","template":"tem2","top_content":"V2 Title","bot_content":"Part 1","parts":[{"start":0,"end":70,"flip":false}]}"#,
        )
        .unwrap();

        let mut cfg = AppConfig::default();
        cfg.workspace_dir = ws_dir.to_string_lossy().to_string();

        // 1. Multi-JSON upload auto-sorts V1 -> JSON_V1/CAN_LAM and V2 -> JSON_V2/CAN_LAM
        let up = workspace::upload_jsons_to_can_lam(
            &cfg,
            &data_dir,
            &[
                v1_json.to_string_lossy().to_string(),
                v2_json.to_string_lossy().to_string(),
            ],
        )
        .expect("upload failed");
        assert_eq!(up.uploaded_v1, 1);
        assert_eq!(up.uploaded_v2, 1);
        assert!(up.errors.is_empty());

        let pending = workspace::list_workspace_jsons(&cfg, &data_dir, "all", "CAN_LAM");
        assert_eq!(pending.len(), 2);

        // 2. Move V1 -> DA_XONG and V2 -> BI_LOI, then retry all failed back to CAN_LAM
        let p_v1 = pending.iter().find(|x| x.version == "v1").unwrap();
        let p_v2 = pending.iter().find(|x| x.version == "v2").unwrap();
        workspace::move_workspace_json(&cfg, &data_dir, Path::new(&p_v1.path), "DA_XONG")
            .expect("move to DA_XONG");
        workspace::move_workspace_json(&cfg, &data_dir, Path::new(&p_v2.path), "BI_LOI")
            .expect("move to BI_LOI");

        assert_eq!(
            workspace::list_workspace_jsons(&cfg, &data_dir, "all", "DA_XONG").len(),
            1
        );
        assert_eq!(
            workspace::list_workspace_jsons(&cfg, &data_dir, "all", "BI_LOI").len(),
            1
        );

        let retried = workspace::move_all_failed_to_can_lam(&cfg, &data_dir, "all")
            .expect("retry all failed");
        assert_eq!(retried.len(), 1);
        assert_eq!(
            workspace::list_workspace_jsons(&cfg, &data_dir, "all", "CAN_LAM").len(),
            1
        );

        // 3. Verify YouTube rollback retry strictly runs all fresh links before retrying deferred links
        let dl = downloader::YouTubeDownloader::default();
        {
            let mut list = dl.tasks.write();
            for (id, url) in [("t1", "https://youtu.be/11111111111"), ("t2", "https://youtu.be/22222222222"), ("t3", "https://youtu.be/33333333333")] {
                list.push(DownloadTaskItem {
                    id: id.into(),
                    url: url.into(),
                    title: id.into(),
                    status: "pending".into(),
                    progress: 0.0,
                    speed_text: String::new(),
                    output_path: None,
                    retry_count: 0,
                    max_retries: 2,
                    last_error: None,
                    quality: "1080p".into(),
                    output_dir: tmp.to_string_lossy().to_string(),
                });
            }
        }
        // First pick is t1
        assert_eq!(dl.pick_next_task_id(), Some(("t1".into(), false)));
        // Simulate t1 failing -> moved to back as deferred
        {
            let mut list = dl.tasks.write();
            let mut t1 = list.remove(0);
            t1.status = "deferred".into();
            t1.retry_count = 1;
            list.push(t1);
        }
        // Next pick MUST be fresh t2 (NOT t1!)
        assert_eq!(dl.pick_next_task_id(), Some(("t2".into(), false)));
        // Complete t2 and t3
        {
            let mut list = dl.tasks.write();
            for item in list.iter_mut() {
                if item.id == "t2" || item.id == "t3" {
                    item.status = "completed".into();
                }
            }
        }
        // Only AFTER t2 and t3 finish does t1 get picked as a rollback retry pass!
        assert_eq!(dl.pick_next_task_id(), Some(("t1".into(), true)));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn test_uniqueify_progress_bar_split_screen_and_outro_gpu_render() {
        let cfg = AppConfig::default();
        let Some(ffmpeg) = media::resolve_ffmpeg(&cfg) else {
            return;
        };
        let Some(ffprobe) = media::resolve_ffprobe(&cfg) else {
            return;
        };
        let status = media::probe_tool_status(&cfg).await;
        let encoder = status.recommended_encoder.clone();

        let demo_root = Path::new(r"D:\codes\TikTok_app\tiktok-studio-rs\demo_outputs");
        let frames_dir = demo_root.join("frames");
        let _ = std::fs::create_dir_all(&frames_dir);

        let tmp = std::env::temp_dir().join(format!("tt_ret_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).expect("create tmp");

        let main_src = tmp.join("main.mp4");
        let ret_src = tmp.join("retention.mp4");
        let outro_src = tmp.join("outro.mp4");
        let out_mp4 = demo_root.join("retention_split_pbar_outro_demo.mp4");

        // Synthesize main (3s), retention bottom clip (2s looped), and outro CTA (1.5s)
        for (path, filter, freq, dur) in [
            (&main_src, "testsrc2=size=1280x720:rate=30:duration=3", "440", "3"),
            (&ret_src, "mandelbrot=size=720x720:rate=30", "0", "2"),
            (&outro_src, "smptebars=size=1080x1920:rate=30:duration=1.5", "660", "1.5"),
        ] {
            let mut args = vec![
                "-y".into(),
                "-hide_banner".into(),
                "-loglevel".into(),
                "error".into(),
                "-f".into(),
                "lavfi".into(),
                "-t".into(),
                dur.to_string(),
                "-i".into(),
                filter.to_string(),
            ];
            if freq != "0" {
                args.extend([
                    "-f".into(),
                    "lavfi".into(),
                    "-i".into(),
                    format!("sine=frequency={}:duration={}", freq, dur),
                    "-c:a".into(),
                    "aac".into(),
                ]);
            }
            args.extend([
                "-c:v".into(),
                "libx264".into(),
                "-preset".into(),
                "ultrafast".into(),
                path.to_string_lossy().to_string(),
            ]);
            let st = media::make_command(&ffmpeg)
                .args(&args)
                .status()
                .await
                .expect("gen synthetic clip");
            assert!(st.success());
        }

        let mut tpl = VideoTemplate::v1_classic();
        tpl.video_box.uniqueify_enabled = true;
        tpl.video_box.uniqueify_zoom_jitter = 0.04;
        tpl.video_box.uniqueify_color_jitter = true;
        tpl.video_box.uniqueify_audio_pitch = true;
        tpl.video_box.strip_metadata = true;
        tpl.retention.progress_bar_enabled = true;
        tpl.retention.progress_bar_color = "#FE2C55".into();
        tpl.retention.progress_bar_height = 14;
        tpl.retention.progress_bar_position = "video_bottom".into();
        tpl.retention.split_screen_enabled = true;
        tpl.retention.split_screen_ratio_pct = 55.0;
        tpl.retention.split_screen_video_path = ret_src.to_string_lossy().to_string();
        tpl.retention.outro_enabled = true;
        tpl.retention.outro_video_path = outro_src.to_string_lossy().to_string();

        let mut job = RenderJob::default();
        job.name = "Retention_Uniqueify_Demo".into();
        job.source_format = "v3".into();
        job.template_override = Some(tpl);
        job.speed_factor = 1.0;
        job.title_top = "SPLIT-SCREEN + PROGRESS BAR + UNIQUE-IFY".into();
        job.title_bottom = "PART 1: Auto Outro CTA Appended".into();
        job.cuts = vec![CutSegment {
            start_sec: 0.0,
            end_sec: 2.8,
            title_bottom: job.title_bottom.clone(),
            flip: false,
            speed_override: None,
        }];

        render::render_clip_file(
            &job,
            &job.cuts,
            &job.title_top,
            &job.title_bottom,
            &main_src,
            None,
            &out_mp4,
            &cfg,
            &encoder,
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
            |_p| {},
        )
        .await
        .expect("retention + uniqueify render failed");

        let info = media::probe_media(&ffprobe, &out_mp4)
            .await
            .expect("probe retention output");
        assert_eq!(info.width, 1080);
        assert_eq!(info.height, 1920);
        assert!(info.has_audio);
        // Main (2.8s) + Outro (1.5s) => ~4.3s total
        assert!(
            info.duration_sec >= 3.9,
            "Expected outro appended (>=3.9s), got {:.2}s",
            info.duration_sec
        );

        // Extract two frames to visually verify split-screen + moving progress bar + outro
        for (ts, fname) in [
            ("0.7", "retention_split_pbar_t1.png"),
            ("2.2", "retention_split_pbar_t2.png"),
            ("3.6", "retention_outro_frame.png"),
        ] {
            let shot = media::make_command(&ffmpeg)
                .args([
                    "-y",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-ss",
                    ts,
                    "-i",
                    &out_mp4.to_string_lossy(),
                    "-frames:v",
                    "1",
                    &frames_dir.join(fname).to_string_lossy(),
                ])
                .status()
                .await
                .expect("extract verification frame");
            assert!(shot.success());
        }

        println!(
            "RETENTION + UNIQUEIFY OK | {}x{} | {:.2}s | audio={} | {}",
            info.width,
            info.height,
            info.duration_sec,
            info.has_audio,
            out_mp4.display()
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_schedule_preconfig_template_and_json_preservation() {
        let cfg = AppConfig::default();

        // 1) When schedule leaves template_override_id & channel_override_id empty -> keeps JSON legacy style
        let mut job_from_json = RenderJob::default();
        job_from_json.source_format = "v1".into();
        job_from_json.template_id = "v1_classic".into();
        job_from_json.legacy_font = Some("6".into());
        job_from_json.legacy_text_color = Some("2".into());
        job_from_json.legacy_bg_color = Some("10".into());

        let task_keep_json = ScheduledTask::default();
        scheduler::apply_schedule_overrides(&mut job_from_json, &task_keep_json, &cfg);
        assert_eq!(job_from_json.legacy_font.as_deref(), Some("6"));
        let resolved_json = compat::resolve_effective_template(&job_from_json, &cfg);
        assert_eq!(resolved_json.top_text.text_color, "#FFE600");
        assert_eq!(resolved_json.top_text.box_color, "#CA8A04");

        // 2) When schedule picks a saved template -> clears legacy 1-10 codes so saved template applies 100%
        let mut job_with_tpl = job_from_json.clone();
        let mut task_saved_tpl = ScheduledTask::default();
        task_saved_tpl.template_override_id = "viral_blur".into();
        scheduler::apply_schedule_overrides(&mut job_with_tpl, &task_saved_tpl, &cfg);
        assert_eq!(job_with_tpl.template_id, "viral_blur");
        assert!(job_with_tpl.legacy_font.is_none());
        assert!(job_with_tpl.legacy_text_color.is_none());
        assert!(job_with_tpl.legacy_bg_color.is_none());

        let resolved_tpl = compat::resolve_effective_template(&job_with_tpl, &cfg);
        let expected_viral = cfg.templates.get("viral_blur").expect("viral_blur template");
        assert_eq!(resolved_tpl.top_text.text_color, expected_viral.top_text.text_color);
        assert_eq!(resolved_tpl.top_text.box_color, expected_viral.top_text.box_color);
        assert_eq!(resolved_tpl.bottom_text.text_color, expected_viral.bottom_text.text_color);

        // 3) Verify bottom_same_as_top mirrors top_text style while preserving bottom position
        let mut custom_cfg = cfg.clone();
        if let Some(t) = custom_cfg.templates.get_mut("viral_blur") {
            t.bottom_same_as_top = true;
            t.top_text.box_fit_text = true;
            t.top_text.box_border_width = 3;
            t.top_text.box_border_color = "#25F4EE".into();
            t.bottom_text.y_pct = 84.0;
        }
        let mirrored = compat::resolve_effective_template(&job_with_tpl, &custom_cfg);
        assert!(mirrored.bottom_text.box_fit_text);
        assert_eq!(mirrored.bottom_text.box_border_width, 3);
        assert_eq!(mirrored.bottom_text.box_border_color, "#25F4EE");
        assert!((mirrored.bottom_text.y_pct - 84.0).abs() < 0.01);
    }
}

