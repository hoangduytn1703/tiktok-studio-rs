use crate::compat::{parse_job_json_file, resolve_effective_template};
use crate::ledger;
use crate::media::{probe_media, probe_tool_status, resolve_ffmpeg, resolve_ffprobe, DownloadManager};
use crate::models::*;
use crate::notifier;
use crate::render::{extract_segment_audio, render_clip_file};
use crate::whisper::{transcribe_audio, write_styled_ass};
use crate::workspace;
use anyhow::{anyhow, Result};
use parking_lot::RwLock;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

pub struct QueueEngine {
    pub jobs: RwLock<Vec<RenderJob>>,
    pub logs: RwLock<Vec<LogLine>>,
    pub cancel_flags: RwLock<HashMap<String, Arc<AtomicBool>>>,
    pub download_mgr: Arc<DownloadManager>,
    pub active_workers: Arc<AtomicUsize>,
    pub is_paused: Arc<AtomicBool>,
    pub sequential_mode: Arc<AtomicBool>,
    pub watcher_running: Arc<AtomicBool>,
    pub seen_watch_files: RwLock<HashSet<String>>,
    pub retry_cooldowns: RwLock<HashMap<String, std::time::Instant>>,
}

impl Default for QueueEngine {
    fn default() -> Self {
        Self {
            jobs: RwLock::new(Vec::new()),
            logs: RwLock::new(Vec::new()),
            cancel_flags: RwLock::new(HashMap::new()),
            download_mgr: Arc::new(DownloadManager::default()),
            active_workers: Arc::new(AtomicUsize::new(0)),
            is_paused: Arc::new(AtomicBool::new(false)),
            sequential_mode: Arc::new(AtomicBool::new(false)),
            watcher_running: Arc::new(AtomicBool::new(false)),
            seen_watch_files: RwLock::new(HashSet::new()),
            retry_cooldowns: RwLock::new(HashMap::new()),
        }
    }
}

impl QueueEngine {
    pub fn push_log(&self, app: &AppHandle, level: &str, job_id: Option<&str>, message: String) {
        let entry = LogLine {
            timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
            level: level.to_string(),
            job_id: job_id.map(|s| s.to_string()),
            message,
        };
        {
            let mut logs = self.logs.write();
            logs.push(entry.clone());
            if logs.len() > 500 {
                let drain_count = logs.len() - 500;
                logs.drain(0..drain_count);
            }
        }
        let _ = app.emit("log-entry", &entry);
    }

    pub fn emit_queue_snapshot(&self, app: &AppHandle) {
        let snapshot = self.jobs.read().clone();
        let _ = app.emit("queue-updated", &snapshot);
    }

    pub fn enqueue_job(&self, app: &AppHandle, mut job: RenderJob) -> RenderJob {
        if job.id.is_empty() {
            job.id = uuid::Uuid::new_v4().to_string();
        }
        job.status = JobStatus::Pending;
        job.progress = 0.0;
        job.stage = "Queued".into();
        job.error = None;
        job.total_parts = if job.concat_cuts {
            1
        } else {
            job.cuts.len().max(1)
        };
        {
            let mut jobs = self.jobs.write();
            jobs.push(job.clone());
        }
        self.push_log(
            app,
            "info",
            Some(&job.id),
            format!("Queued job '{}' ({} part(s))", job.name, job.total_parts),
        );
        self.emit_queue_snapshot(app);
        job
    }

    pub fn cancel_job(&self, app: &AppHandle, job_id: &str) {
        if let Some(flag) = self.cancel_flags.read().get(job_id) {
            flag.store(true, Ordering::Relaxed);
        }
        {
            let mut jobs = self.jobs.write();
            if let Some(j) = jobs.iter_mut().find(|x| x.id == job_id) {
                if j.status == JobStatus::Pending {
                    j.status = JobStatus::Cancelled;
                    j.stage = "Cancelled".into();
                } else if matches!(
                    j.status,
                    JobStatus::Downloading | JobStatus::Transcribing | JobStatus::Rendering
                ) {
                    j.stage = "Cancelling...".into();
                }
            }
        }
        self.push_log(app, "warn", Some(job_id), "Cancellation requested".into());
        self.emit_queue_snapshot(app);
    }

    pub fn active_process_count(&self) -> usize {
        let worker_count = self.active_workers.load(Ordering::Relaxed);
        let running_jobs = self
            .jobs
            .read()
            .iter()
            .filter(|j| {
                matches!(
                    j.status,
                    JobStatus::Downloading | JobStatus::Transcribing | JobStatus::Rendering
                )
            })
            .count();
        worker_count.max(running_jobs)
    }

    pub fn cancel_all_active(&self) {
        let flags = self.cancel_flags.read();
        for flag in flags.values() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    pub fn retry_job(&self, app: &AppHandle, job_id: &str) {
        {
            let mut jobs = self.jobs.write();
            if let Some(j) = jobs.iter_mut().find(|x| x.id == job_id) {
                j.status = JobStatus::Pending;
                j.progress = 0.0;
                j.stage = "Queued".into();
                j.error = None;
                j.fps = 0.0;
                j.speed_x = 0.0;
                j.eta_sec = None;
                j.output_files.clear();
            }
        }
        self.push_log(app, "info", Some(job_id), "Job re-queued for retry".into());
        self.emit_queue_snapshot(app);
    }

    pub fn remove_job(&self, app: &AppHandle, job_id: &str) {
        self.cancel_job(app, job_id);
        {
            let mut jobs = self.jobs.write();
            jobs.retain(|j| j.id != job_id);
        }
        self.emit_queue_snapshot(app);
    }

    pub fn clear_finished(&self, app: &AppHandle) {
        {
            let mut jobs = self.jobs.write();
            jobs.retain(|j| {
                !matches!(
                    j.status,
                    JobStatus::Completed | JobStatus::Failed | JobStatus::Cancelled
                )
            });
        }
        self.emit_queue_snapshot(app);
    }

    /// Scans configured watch folders and queues any new JSON files found.
    pub fn scan_watch_dirs_once(
        &self,
        app: &AppHandle,
        config: &AppConfig,
        data_dir: Option<&Path>,
    ) -> usize {
        let mut added = 0usize;
        let ledger_path = data_dir.map(|d| d.join("processed_sources.json"));
        for w in &config.watcher.watch_dirs {
            if !w.enabled || w.todo_dir.trim().is_empty() {
                continue;
            }
            let dir = Path::new(&w.todo_dir);
            if !dir.exists() || !dir.is_dir() {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .map(|s| s.eq_ignore_ascii_case("json"))
                            .unwrap_or(false)
                })
                .collect();
            files.sort();

            for path in files {
                let key = path.to_string_lossy().to_lowercase();
                if self.seen_watch_files.read().contains(&key) {
                    continue;
                }
                match parse_job_json_file(&path) {
                    Ok(mut job) => {
                        if !w.default_template.trim().is_empty() && job.source_format == "v1" {
                            job.template_id = w.default_template.clone();
                        }
                        if !w.default_channel.trim().is_empty() && job.channel_id.is_none() {
                            job.channel_id = Some(w.default_channel.clone());
                        }
                        if !w.done_dir.trim().is_empty() {
                            job.watch_done_dir = Some(w.done_dir.clone());
                        }
                        if !w.failed_dir.trim().is_empty() {
                            job.watch_failed_dir = Some(w.failed_dir.clone());
                        }
                        self.seen_watch_files.write().insert(key);

                        // Optional duplicate video-ID guard on watch-folder batches
                        if config.monetization.duplicate_guard_enabled {
                            if let Some(ref lp) = ledger_path {
                                let dup = ledger::check_duplicate(
                                    lp,
                                    job.channel_id.as_deref(),
                                    &job.source_video,
                                );
                                if dup.is_duplicate {
                                    if config.monetization.skip_duplicate_on_batch {
                                        self.push_log(
                                            app,
                                            "warn",
                                            None,
                                            format!(
                                                "[DEDUP] Skipped duplicate watch job '{}' (source key: {})",
                                                job.name, dup.source_key
                                            ),
                                        );
                                        continue;
                                    } else {
                                        self.push_log(
                                            app,
                                            "warn",
                                            None,
                                            format!(
                                                "[DEDUP] Warning: '{}' source ({}) was already rendered previously",
                                                job.name, dup.source_key
                                            ),
                                        );
                                    }
                                }
                            }
                        }

                        self.enqueue_job(app, job);
                        added += 1;
                    }
                    Err(err) => {
                        self.seen_watch_files.write().insert(key);
                        self.push_log(
                            app,
                            "error",
                            None,
                            format!("Invalid JSON in watch folder {}: {}", path.display(), err),
                        );
                    }
                }
            }
        }
        added
    }
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "video".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

/// Spawns the background dispatcher loop that launches jobs up to max_workers concurrently.
pub fn spawn_queue_dispatcher(
    app: AppHandle,
    engine: Arc<QueueEngine>,
    config_state: Arc<RwLock<AppConfig>>,
    data_dir: PathBuf,
) {
    tauri::async_runtime::spawn(async move {
        let mut tick_count: u64 = 0;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            tick_count += 1;

            // Periodic watch-folder scan when watcher is active
            if engine.watcher_running.load(Ordering::Relaxed) && tick_count % 4 == 0 {
                let cfg = config_state.read().clone();
                let added = engine.scan_watch_dirs_once(&app, &cfg, Some(&data_dir));
                if added > 0 {
                    engine.push_log(
                        &app,
                        "info",
                        None,
                        format!("Folder watcher discovered {} new JSON job(s)", added),
                    );
                }
            }

            if engine.is_paused.load(Ordering::Relaxed) {
                continue;
            }

            let max_workers = if engine.sequential_mode.load(Ordering::Relaxed) {
                1
            } else {
                config_state.read().hardware.max_workers.clamp(1, 16)
            };
            let active = engine.active_workers.load(Ordering::Relaxed);
            if active >= max_workers {
                continue;
            }

            let next_job_id = {
                let mut jobs = engine.jobs.write();
                let now_inst = std::time::Instant::now();
                let cooldowns = engine.retry_cooldowns.read();

                // Strictly prioritize fresh jobs (download_retry_count == 0) first;
                // deferred rollback retries only run after all fresh links have started/finished.
                let fresh_pos = jobs
                    .iter()
                    .position(|j| j.status == JobStatus::Pending && j.download_retry_count == 0);
                let chosen_pos = fresh_pos.or_else(|| {
                    jobs.iter().position(|j| {
                        j.status == JobStatus::Pending
                            && cooldowns
                                .get(&j.id)
                                .map(|until| now_inst >= *until)
                                .unwrap_or(true)
                    })
                });

                if let Some(pos) = chosen_pos {
                    let job = &mut jobs[pos];
                    job.status = JobStatus::Downloading;
                    job.stage = if job.download_retry_count > 0 {
                        format!(
                            "Retrying download ({}/{})...",
                            job.download_retry_count, job.max_download_retries
                        )
                    } else {
                        "Starting...".into()
                    };
                    Some(job.id.clone())
                } else {
                    None
                }
            };

            let Some(job_id) = next_job_id else {
                continue;
            };

            let cancel_flag = Arc::new(AtomicBool::new(false));
            engine
                .cancel_flags
                .write()
                .insert(job_id.clone(), cancel_flag.clone());
            engine.active_workers.fetch_add(1, Ordering::Relaxed);
            engine.emit_queue_snapshot(&app);

            let app_c = app.clone();
            let eng_c = engine.clone();
            let cfg_snapshot = config_state.read().clone();
            let data_dir_c = data_dir.clone();

            tauri::async_runtime::spawn(async move {
                let started = std::time::Instant::now();
                let result = execute_job(
                    &app_c,
                    &eng_c,
                    &job_id,
                    &cfg_snapshot,
                    &data_dir_c,
                    cancel_flag.clone(),
                )
                .await;
                let elapsed = started.elapsed().as_secs_f64();

                let mut moved_note = String::new();
                let mut history_rec: Option<HistoryEntry> = None;
                let mut job_name_for_log = job_id.clone();
                let mut job_source_for_ledger = String::new();
                let mut job_channel_for_ledger: Option<String> = None;
                let mut was_cancelled = false;
                let mut was_deferred_retry = false;
                let mut deferred_attempt = 0u32;
                let mut deferred_max = 0u32;
                let mut workspace_touched = false;

                {
                    let mut jobs = eng_c.jobs.write();
                    if let Some(pos) = jobs.iter().position(|x| x.id == job_id) {
                        job_name_for_log = jobs[pos].name.clone();
                        job_source_for_ledger = jobs[pos].source_video.clone();
                        job_channel_for_ledger = jobs[pos].channel_id.clone();
                        match &result {
                            Ok(outputs) => {
                                let j = &mut jobs[pos];
                                j.status = JobStatus::Completed;
                                j.progress = 100.0;
                                j.stage = format!("Done in {:.1}s", elapsed);
                                j.output_files = outputs.clone();
                                j.deferred_reason = None;
                                j.eta_sec = Some(0.0);
                                j.finished_at = Some(chrono::Local::now().to_rfc3339());
                                history_rec = Some(HistoryEntry {
                                    name: j.name.clone(),
                                    url: j.source_video.clone(),
                                    parts: outputs.len(),
                                    status: "Completed".into(),
                                    time: chrono::Local::now().format("%H:%M:%S").to_string(),
                                    format: j.source_format.clone(),
                                    template: j.template_id.clone(),
                                    duration_sec: elapsed,
                                    output_files: outputs.clone(),
                                    font_choice: j.legacy_font.clone(),
                                    text_color: j.legacy_text_color.clone(),
                                    bg_color: j.legacy_bg_color.clone(),
                                });

                                // Auto-move JSON from CAN_LAM -> DA_XONG (exact TikTok_Tool_Pro behavior)
                                if cfg_snapshot.watcher.auto_move_completed {
                                    if let (Some(src), Some(done_dir)) =
                                        (&j.source_json_path, &j.watch_done_dir)
                                    {
                                        if let Ok(dst) =
                                            move_json_file(Path::new(src), Path::new(done_dir))
                                        {
                                            let fname = dst
                                                .file_name()
                                                .and_then(|s| s.to_str())
                                                .unwrap_or("");
                                            let ver = if j.source_format.eq_ignore_ascii_case("v1")
                                            {
                                                "v1"
                                            } else {
                                                "v2"
                                            };
                                            workspace::record_json_error(
                                                &data_dir_c,
                                                &format!("{}:{}", ver, fname),
                                                None,
                                            );
                                            moved_note = format!(" (moved JSON to DA_XONG)");
                                            workspace_touched = true;
                                        }
                                    }
                                }
                            }
                            Err(err) => {
                                let raw_err = err.to_string();
                                let is_dl_err = raw_err.starts_with("__DL_ERR__:");
                                let clean_err = raw_err
                                    .strip_prefix("__DL_ERR__:")
                                    .unwrap_or(&raw_err)
                                    .to_string();

                                if cancel_flag.load(Ordering::Relaxed) {
                                    was_cancelled = true;
                                    let j = &mut jobs[pos];
                                    j.status = JobStatus::Cancelled;
                                    j.stage = "Cancelled".into();
                                    j.eta_sec = None;
                                    j.finished_at = Some(chrono::Local::now().to_rfc3339());
                                } else if is_dl_err
                                    && jobs[pos].download_retry_count
                                        < jobs[pos].max_download_retries
                                {
                                    // Rollback & defer to the back of the queue so all other links run first
                                    let mut j = jobs.remove(pos);
                                    j.download_retry_count += 1;
                                    deferred_attempt = j.download_retry_count;
                                    deferred_max = j.max_download_retries;
                                    j.status = JobStatus::Pending;
                                    j.progress = 0.0;
                                    j.fps = 0.0;
                                    j.speed_x = 0.0;
                                    j.eta_sec = None;
                                    j.error = None;
                                    j.deferred_reason = Some(clean_err.clone());
                                    j.stage = format!(
                                        "Deferred retry {}/{} (waiting other links)",
                                        j.download_retry_count, j.max_download_retries
                                    );
                                    let cooldown_sec = (5 * j.download_retry_count as u64).min(20);
                                    eng_c.retry_cooldowns.write().insert(
                                        j.id.clone(),
                                        std::time::Instant::now()
                                            + std::time::Duration::from_secs(cooldown_sec),
                                    );
                                    jobs.push(j);
                                    was_deferred_retry = true;
                                } else {
                                    let j = &mut jobs[pos];
                                    j.status = JobStatus::Failed;
                                    j.stage = "Failed".into();
                                    j.error = Some(clean_err.clone());
                                    j.eta_sec = None;
                                    j.finished_at = Some(chrono::Local::now().to_rfc3339());
                                    if cfg_snapshot.watcher.auto_move_completed {
                                        if let (Some(src), Some(fail_dir)) =
                                            (&j.source_json_path, &j.watch_failed_dir)
                                        {
                                            if let Ok(dst) =
                                                move_json_file(Path::new(src), Path::new(fail_dir))
                                            {
                                                let fname = dst
                                                    .file_name()
                                                    .and_then(|s| s.to_str())
                                                    .unwrap_or("");
                                                let ver = if j
                                                    .source_format
                                                    .eq_ignore_ascii_case("v1")
                                                {
                                                    "v1"
                                                } else {
                                                    "v2"
                                                };
                                                workspace::record_json_error(
                                                    &data_dir_c,
                                                    &format!("{}:{}", ver, fname),
                                                    Some(&clean_err),
                                                );
                                                workspace_touched = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if workspace_touched {
                    let _ = app_c.emit("workspace-updated", true);
                }

                match &result {
                    Ok(outputs) => {
                        eng_c.retry_cooldowns.write().remove(&job_id);
                        eng_c.push_log(
                            &app_c,
                            "success",
                            Some(&job_id),
                            format!(
                                "[OK] Completed '{}' -> {} file(s) in {:.1}s{}",
                                job_name_for_log,
                                outputs.len(),
                                elapsed,
                                moved_note
                            ),
                        );

                        // Persist source video into duplicate-guard ledger
                        let _ = ledger::record_processed_source(
                            &data_dir_c.join("processed_sources.json"),
                            job_channel_for_ledger.as_deref(),
                            &job_source_for_ledger,
                            &job_name_for_log,
                            outputs.len(),
                        );

                        // Dispatch optional AFK completion notification (Zalo / Telegram)
                        if cfg_snapshot.notifications.notify_on_job_complete
                            && (cfg_snapshot.notifications.zalo_enabled
                                || cfg_snapshot.notifications.telegram_enabled)
                        {
                            let notif_cfg = cfg_snapshot.notifications.clone();
                            let ch_label = job_channel_for_ledger
                                .clone()
                                .unwrap_or_else(|| "Default".into());
                            let msg = format!(
                                "[TikTok Studio RS] Render DONE\nJob: {}\nChannel: {}\nOutputs: {} clip(s) in {:.1}s",
                                job_name_for_log,
                                ch_label,
                                outputs.len(),
                                elapsed
                            );
                            let app_n = app_c.clone();
                            let eng_n = eng_c.clone();
                            let jid_n = job_id.clone();
                            tauri::async_runtime::spawn(async move {
                                for (lvl, line) in notifier::notify_all(&notif_cfg, &msg).await {
                                    eng_n.push_log(&app_n, &lvl, Some(&jid_n), line);
                                }
                            });
                        }
                    }
                    Err(err) => {
                        let raw_err = err.to_string();
                        let clean_err = raw_err.strip_prefix("__DL_ERR__:").unwrap_or(&raw_err);
                        if was_deferred_retry {
                            eng_c.push_log(
                                &app_c,
                                "warn",
                                Some(&job_id),
                                format!(
                                    "[ROLLBACK] Download failed for '{}' -> moved to back of queue for retry {}/{} after other links finish ({})",
                                    job_name_for_log, deferred_attempt, deferred_max, clean_err
                                ),
                            );
                        } else {
                            eng_c.retry_cooldowns.write().remove(&job_id);
                            eng_c.push_log(
                                &app_c,
                                "error",
                                Some(&job_id),
                                format!("[ERR] Job '{}' failed: {}", job_name_for_log, clean_err),
                            );

                            if !was_cancelled
                                && cfg_snapshot.notifications.notify_on_job_failed
                                && (cfg_snapshot.notifications.zalo_enabled
                                    || cfg_snapshot.notifications.telegram_enabled)
                            {
                                let notif_cfg = cfg_snapshot.notifications.clone();
                                let msg = format!(
                                    "[TikTok Studio RS] Render FAILED\nJob: {}\nError: {}",
                                    job_name_for_log, clean_err
                                );
                                let app_n = app_c.clone();
                                let eng_n = eng_c.clone();
                                let jid_n = job_id.clone();
                                tauri::async_runtime::spawn(async move {
                                    for (lvl, line) in notifier::notify_all(&notif_cfg, &msg).await {
                                        eng_n.push_log(&app_n, &lvl, Some(&jid_n), line);
                                    }
                                });
                            }
                        }
                    }
                }

                if let Some(entry) = history_rec {
                    append_history_entry(&data_dir_c.join("history_log.json"), entry);
                }

                eng_c.cancel_flags.write().remove(&job_id);
                eng_c.active_workers.fetch_sub(1, Ordering::Relaxed);
                eng_c.emit_queue_snapshot(&app_c);
            });
        }
    });
}

fn move_json_file(src: &Path, dst_dir: &Path) -> Result<PathBuf> {
    if !src.exists() {
        return Err(anyhow!("Source JSON no longer exists"));
    }
    std::fs::create_dir_all(dst_dir)?;
    let fname = src
        .file_name()
        .ok_or_else(|| anyhow!("Missing source file name"))?;
    let mut dst = dst_dir.join(fname);
    if dst.exists() {
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("job");
        let mut idx = 1u32;
        while dst.exists() && idx < 1000 {
            dst = dst_dir.join(format!("{} ({}).json", stem, idx));
            idx += 1;
        }
    }
    std::fs::rename(src, &dst).or_else(|_| {
        std::fs::copy(src, &dst)?;
        std::fs::remove_file(src)
    })?;
    Ok(dst)
}

fn append_history_entry(history_path: &Path, entry: HistoryEntry) {
    let mut map = crate::compat::load_history_file(history_path);
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    map.entry(today).or_default().push(entry);
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = std::fs::write(history_path, json);
    }
}

async fn execute_job(
    app: &AppHandle,
    engine: &QueueEngine,
    job_id: &str,
    config: &AppConfig,
    data_dir: &Path,
    cancel_flag: Arc<AtomicBool>,
) -> Result<Vec<String>> {
    let job = {
        let jobs = engine.jobs.read();
        jobs.iter()
            .find(|j| j.id == job_id)
            .cloned()
            .ok_or_else(|| anyhow!("Job vanished from queue"))?
    };

    if job.cuts.is_empty() {
        return Err(anyhow!("Job has no cut segments"));
    }

    // Resolve directories
    let cache_dir = if !config.hardware.cache_dir.trim().is_empty() {
        PathBuf::from(&config.hardware.cache_dir)
    } else {
        data_dir.join("cache")
    };
    let base_out_dir = if let Some(ref ov) = job.output_dir_override {
        if !ov.trim().is_empty() {
            PathBuf::from(ov)
        } else if !config.hardware.output_dir.trim().is_empty() {
            PathBuf::from(&config.hardware.output_dir)
        } else {
            data_dir.join("outputs")
        }
    } else if !config.hardware.output_dir.trim().is_empty() {
        PathBuf::from(&config.hardware.output_dir)
    } else {
        data_dir.join("outputs")
    };

    let job_folder = base_out_dir.join(sanitize_filename(&job.name));
    std::fs::create_dir_all(&job_folder)?;

    // Determine effective encoder
    let resolved_encoder = if config.hardware.encoder == "auto" {
        let status = probe_tool_status(config).await;
        status.recommended_encoder
    } else {
        config.hardware.encoder.clone()
    };

    // Stage 1: Download / locate source video (deduplicated & cached!)
    update_job_fields(engine, app, job_id, |j| {
        j.status = JobStatus::Downloading;
        j.stage = "Fetching source video...".into();
    });

    let source_path = engine
        .download_mgr
        .ensure_source_video(&job.source_video, config, &cache_dir, |pct, msg| {
            update_job_fields(engine, app, job_id, |j| {
                j.progress = (pct * 0.15).clamp(0.0, 15.0);
                j.stage = format!("Downloading {:.0}%", pct);
            });
            if pct == 0.0 || pct >= 100.0 {
                engine.push_log(app, "info", Some(job_id), msg);
            }
        })
        .await
        .map_err(|e| anyhow!("__DL_ERR__:{}", e))?;

    if cancel_flag.load(Ordering::Relaxed) {
        return Err(anyhow!("Cancelled by user"));
    }

    let template = resolve_effective_template(&job, config);
    let ffmpeg = resolve_ffmpeg(config)
        .ok_or_else(|| anyhow!("FFmpeg binary not found. Configure path in Settings."))?;

    // Apply optional CRP duration guard auto-extend before splitting render units
    let mut working_cuts = job.cuts.clone();
    if config.monetization.crp_guard_enabled && config.monetization.crp_auto_extend {
        let src_dur = if let Some(ffp) = resolve_ffprobe(config) {
            probe_media(&ffp, &source_path)
                .await
                .ok()
                .map(|m| m.duration_sec)
        } else {
            None
        };
        let adjusted = ledger::auto_extend_cuts_for_crp(
            &mut working_cuts,
            job.speed_factor,
            job.concat_cuts,
            config.monetization.crp_min_duration_sec.max(60.5),
            src_dur,
        );
        if adjusted > 0 {
            engine.push_log(
                app,
                "info",
                Some(job_id),
                format!(
                    "[CRP] Auto-extended {} cut(s) to meet >= {:.1}s minimum output duration",
                    adjusted, config.monetization.crp_min_duration_sec
                ),
            );
        }
    }

    // Build render units: V2 concatenates cuts into 1 clip; V1/V3 splits cuts into N clips
    let render_units: Vec<(Vec<CutSegment>, String, String)> = if job.concat_cuts {
        let bot = if !job.title_bottom.trim().is_empty() {
            job.title_bottom.clone()
        } else {
            working_cuts
                .first()
                .map(|c| c.title_bottom.clone())
                .unwrap_or_default()
        };
        let fname = format!("{}.mp4", sanitize_filename(&job.name));
        vec![(working_cuts.clone(), bot, fname)]
    } else {
        working_cuts
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let bot = if !c.title_bottom.trim().is_empty() {
                    c.title_bottom.clone()
                } else {
                    job.title_bottom.clone()
                };
                let fname = format!("{}_part_{:02}.mp4", sanitize_filename(&job.name), i + 1);
                (vec![c.clone()], bot, fname)
            })
            .collect()
    };

    let total_units = render_units.len().max(1);
    let mut outputs = Vec::new();
    let render_phase_start = std::time::Instant::now();

    for (idx, (unit_cuts, title_bottom, filename)) in render_units.into_iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(anyhow!("Cancelled by user"));
        }

        let part_num = idx + 1;
        let out_file = job_folder.join(&filename);
        let mut ass_temp: Option<PathBuf> = None;

        // Stage 2: Optional Auto-Sub transcription (respects template subtitle visibility)
        if job.auto_sub && template.subtitle_style.enabled {
            update_job_fields(engine, app, job_id, |j| {
                j.status = JobStatus::Transcribing;
                j.current_part = part_num;
                j.total_parts = total_units;
                j.stage = format!("Transcribing part {}/{}...", part_num, total_units);
            });
            engine.push_log(
                app,
                "info",
                Some(job_id),
                format!(
                    "Generating subtitles for part {}/{} via {}",
                    part_num, total_units, config.subtitle.engine
                ),
            );

            let wav_tmp = std::env::temp_dir()
                .join(format!("tt_aud_{}_{}.wav", job_id, part_num));
            extract_segment_audio(&ffmpeg, &source_path, &unit_cuts, job.speed_factor, &wav_tmp)
                .await?;

            let segs = transcribe_audio(&wav_tmp, job.sub_language.as_deref(), config).await;
            let _ = std::fs::remove_file(&wav_tmp);

            match segs {
                Ok(segments) if !segments.is_empty() => {
                    let ass_path = std::env::temp_dir()
                        .join(format!("tt_sub_{}_{}.ass", job_id, part_num));
                    write_styled_ass(&segments, &template, &ass_path)?;
                    ass_temp = Some(ass_path);
                    engine.push_log(
                        app,
                        "info",
                        Some(job_id),
                        format!("Generated {} subtitle segments", segments.len()),
                    );
                }
                Ok(_) => {
                    engine.push_log(
                        app,
                        "warn",
                        Some(job_id),
                        "Transcription returned no speech segments; rendering without subtitles"
                            .into(),
                    );
                }
                Err(sub_err) => {
                    engine.push_log(
                        app,
                        "warn",
                        Some(job_id),
                        format!(
                            "Auto-sub skipped due to error: {}. Continuing render.",
                            sub_err
                        ),
                    );
                }
            }
        }

        // Stage 3: Single-pass GPU FFmpeg render
        update_job_fields(engine, app, job_id, |j| {
            j.status = JobStatus::Rendering;
            j.current_part = part_num;
            j.total_parts = total_units;
            j.stage = format!(
                "Rendering part {}/{} ({})",
                part_num, total_units, resolved_encoder
            );
        });
        engine.push_log(
            app,
            "gpu",
            Some(job_id),
            format!(
                "[GPU] Rendering '{}' part {}/{} via {}",
                job.name, part_num, total_units, resolved_encoder
            ),
        );

        let base_pct = 15.0 + (idx as f32 / total_units as f32) * 85.0;
        let span_pct = 85.0 / total_units as f32;
        let remaining_parts_after_this = total_units.saturating_sub(part_num);
        let avg_part_sec = if idx > 0 {
            Some(render_phase_start.elapsed().as_secs_f64() / idx as f64)
        } else {
            None
        };

        let render_result = render_clip_file(
            &job,
            &unit_cuts,
            &job.title_top,
            &title_bottom,
            &source_path,
            ass_temp.as_deref(),
            &out_file,
            config,
            &resolved_encoder,
            cancel_flag.clone(),
            |prog| {
                let current_part_rem = prog.eta_sec.unwrap_or(0.0);
                let total_eta = if remaining_parts_after_this > 0 {
                    let est_per_part = avg_part_sec.unwrap_or_else(|| {
                        if prog.percent > 5.0 && current_part_rem > 0.0 {
                            current_part_rem / ((100.0 - prog.percent as f64) / 100.0).max(0.05)
                        } else {
                            current_part_rem.max(5.0)
                        }
                    });
                    Some(current_part_rem + est_per_part * remaining_parts_after_this as f64)
                } else {
                    prog.eta_sec
                };
                update_job_fields(engine, app, job_id, |j| {
                    j.progress = (base_pct + (prog.percent / 100.0) * span_pct).clamp(0.0, 99.8);
                    j.fps = prog.fps;
                    j.speed_x = prog.speed_x;
                    j.eta_sec = total_eta;
                });
            },
        )
        .await;

        if let Some(ref ap) = ass_temp {
            let _ = std::fs::remove_file(ap);
        }

        render_result?;
        outputs.push(out_file.to_string_lossy().to_string());
    }

    Ok(outputs)
}

fn update_job_fields<F>(engine: &QueueEngine, app: &AppHandle, job_id: &str, f: F)
where
    F: FnOnce(&mut RenderJob),
{
    {
        let mut jobs = engine.jobs.write();
        if let Some(j) = jobs.iter_mut().find(|x| x.id == job_id) {
            f(j);
        }
    }
    engine.emit_queue_snapshot(app);
}
