use crate::media::{make_command, resolve_ffmpeg, resolve_yt_dlp};
use crate::models::{AppConfig, DownloadTaskItem};
use crate::queue::QueueEngine;
use anyhow::{anyhow, Result};
use parking_lot::RwLock;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};

pub struct YouTubeDownloader {
    pub tasks: RwLock<Vec<DownloadTaskItem>>,
    pub is_running: Arc<AtomicBool>,
    pub stop_flag: Arc<AtomicBool>,
}

impl Default for YouTubeDownloader {
    fn default() -> Self {
        Self {
            tasks: RwLock::new(Vec::new()),
            is_running: Arc::new(AtomicBool::new(false)),
            stop_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl YouTubeDownloader {
    pub fn emit_snapshot(&self, app: &AppHandle) {
        let list = self.tasks.read().clone();
        let _ = app.emit("ytdl-updated", &list);
    }

    pub fn enqueue_urls(
        &self,
        app: &AppHandle,
        urls: Vec<String>,
        output_dir: String,
        quality: String,
        max_retries: u32,
    ) -> Vec<DownloadTaskItem> {
        let mut added = Vec::new();
        {
            let mut list = self.tasks.write();
            for raw in urls {
                let u = raw.trim();
                if u.is_empty() {
                    continue;
                }
                let item = DownloadTaskItem {
                    id: uuid::Uuid::new_v4().to_string(),
                    url: u.to_string(),
                    title: u.to_string(),
                    status: "pending".to_string(),
                    progress: 0.0,
                    speed_text: String::new(),
                    output_path: None,
                    retry_count: 0,
                    max_retries,
                    last_error: None,
                    quality: quality.clone(),
                    output_dir: output_dir.clone(),
                };
                added.push(item.clone());
                list.push(item);
            }
        }
        self.emit_snapshot(app);
        added
    }

    pub fn retry_failed(&self, app: &AppHandle) -> usize {
        let mut count = 0usize;
        {
            let mut list = self.tasks.write();
            for item in list.iter_mut() {
                if item.status == "failed" || item.status == "cancelled" {
                    item.status = "pending".to_string();
                    item.progress = 0.0;
                    item.retry_count = 0;
                    item.last_error = None;
                    item.speed_text.clear();
                    count += 1;
                }
            }
        }
        self.emit_snapshot(app);
        count
    }

    pub fn remove_task(&self, app: &AppHandle, id: &str) {
        {
            let mut list = self.tasks.write();
            list.retain(|x| x.id != id);
        }
        self.emit_snapshot(app);
    }

    pub fn clear_completed(&self, app: &AppHandle) {
        {
            let mut list = self.tasks.write();
            list.retain(|x| x.status != "completed");
        }
        self.emit_snapshot(app);
    }

    pub fn stop_batch(&self, app: &AppHandle) {
        self.stop_flag.store(true, Ordering::Relaxed);
        self.emit_snapshot(app);
    }

    /// Selects the next task to download: strictly processes ALL fresh "pending" links first,
    /// then retries "deferred" links (rollback queue) after all other links have finished.
    pub fn pick_next_task_id(&self) -> Option<(String, bool)> {
        let list = self.tasks.read();
        if let Some(t) = list.iter().find(|x| x.status == "pending") {
            return Some((t.id.clone(), false));
        }
        if let Some(t) = list.iter().find(|x| x.status == "deferred") {
            return Some((t.id.clone(), true));
        }
        None
    }

    /// Applies rollback-to-back retry when a download fails:
    /// cleans staging dir, increments retry_count, moves task to back of list as "deferred"
    /// if retries remain, otherwise marks "failed".
    pub fn handle_download_failure(&self, app: &AppHandle, task_id: &str, err_msg: String) -> bool {
        let mut deferred = false;
        {
            let mut list = self.tasks.write();
            if let Some(pos) = list.iter().position(|x| x.id == task_id) {
                let mut item = list.remove(pos);
                if item.retry_count < item.max_retries {
                    item.retry_count += 1;
                    item.status = "deferred".to_string();
                    item.progress = 0.0;
                    item.speed_text.clear();
                    item.last_error = Some(err_msg);
                    // Move to very end so all other links run first
                    list.push(item);
                    deferred = true;
                } else {
                    item.status = "failed".to_string();
                    item.speed_text.clear();
                    item.last_error = Some(err_msg);
                    list.insert(pos, item);
                }
            }
        }
        self.emit_snapshot(app);
        deferred
    }
}

/// Spawns the batch downloader worker if not already running.
pub fn start_downloader_worker(
    app: AppHandle,
    downloader: Arc<YouTubeDownloader>,
    queue_engine: Arc<QueueEngine>,
    config: AppConfig,
) {
    if downloader
        .is_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    downloader.stop_flag.store(false, Ordering::Relaxed);

    tauri::async_runtime::spawn(async move {
        loop {
            if downloader.stop_flag.load(Ordering::Relaxed) {
                let mut list = downloader.tasks.write();
                for t in list.iter_mut() {
                    if t.status == "downloading" {
                        t.status = "cancelled".into();
                    }
                }
                drop(list);
                downloader.emit_snapshot(&app);
                break;
            }

            let Some((task_id, is_retry_pass)) = downloader.pick_next_task_id() else {
                break;
            };

            if is_retry_pass {
                queue_engine.push_log(
                    &app,
                    "warn",
                    None,
                    "[YT-DL] Starting deferred rollback retry after other links finished..."
                        .to_string(),
                );
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                if downloader.stop_flag.load(Ordering::Relaxed) {
                    break;
                }
            }

            let task = {
                let mut list = downloader.tasks.write();
                if let Some(t) = list.iter_mut().find(|x| x.id == task_id) {
                    t.status = "downloading".into();
                    t.progress = 0.0;
                    Some(t.clone())
                } else {
                    None
                }
            };
            let Some(task) = task else {
                continue;
            };
            downloader.emit_snapshot(&app);

            queue_engine.push_log(
                &app,
                "info",
                None,
                format!(
                    "[YT-DL] Downloading{} {}",
                    if task.retry_count > 0 {
                        format!(" (retry {}/{})", task.retry_count, task.max_retries)
                    } else {
                        String::new()
                    },
                    task.url
                ),
            );

            let res = run_single_ytdlp_download(
                &task,
                &config,
                downloader.stop_flag.clone(),
                |pct, speed, title_opt| {
                    let mut list = downloader.tasks.write();
                    if let Some(t) = list.iter_mut().find(|x| x.id == task_id) {
                        t.progress = pct;
                        if !speed.is_empty() {
                            t.speed_text = speed;
                        }
                        if let Some(title) = title_opt {
                            t.title = title;
                        }
                    }
                    drop(list);
                    downloader.emit_snapshot(&app);
                },
            )
            .await;

            match res {
                Ok(out_path) => {
                    let fname = out_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("video.mp4")
                        .to_string();
                    {
                        let mut list = downloader.tasks.write();
                        if let Some(t) = list.iter_mut().find(|x| x.id == task_id) {
                            t.status = "completed".into();
                            t.progress = 100.0;
                            t.title = fname.clone();
                            t.output_path = Some(out_path.to_string_lossy().to_string());
                            t.last_error = None;
                        }
                    }
                    downloader.emit_snapshot(&app);
                    queue_engine.push_log(
                        &app,
                        "success",
                        None,
                        format!("[YT-DL] Downloaded OK -> {}", out_path.display()),
                    );
                }
                Err(err) => {
                    if downloader.stop_flag.load(Ordering::Relaxed) {
                        let mut list = downloader.tasks.write();
                        if let Some(t) = list.iter_mut().find(|x| x.id == task_id) {
                            t.status = "cancelled".into();
                        }
                        drop(list);
                        downloader.emit_snapshot(&app);
                        break;
                    }
                    let err_s = err.to_string();
                    let was_deferred =
                        downloader.handle_download_failure(&app, &task_id, err_s.clone());
                    if was_deferred {
                        queue_engine.push_log(
                            &app,
                            "warn",
                            None,
                            format!(
                                "[YT-DL] Rollback & deferred to end of queue ({}/{}): {} | {}",
                                task.retry_count + 1,
                                task.max_retries,
                                task.url,
                                err_s
                            ),
                        );
                    } else {
                        queue_engine.push_log(
                            &app,
                            "error",
                            None,
                            format!("[YT-DL] Failed permanently: {} | {}", task.url, err_s),
                        );
                    }
                }
            }
        }

        downloader.is_running.store(false, Ordering::SeqCst);
        downloader.emit_snapshot(&app);
    });
}

async fn run_single_ytdlp_download<F>(
    task: &DownloadTaskItem,
    config: &AppConfig,
    stop_flag: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(f32, String, Option<String>),
{
    let yt_dlp = resolve_yt_dlp(config)
        .ok_or_else(|| anyhow!("yt-dlp not found. Configure path in Settings."))?;
    let ffmpeg = resolve_ffmpeg(config);

    let out_dir = PathBuf::from(&task.output_dir);
    std::fs::create_dir_all(&out_dir)?;

    // Isolate download in staging folder so any failure rolls back with zero leftover partial files
    let stage_dir = out_dir.join(format!(".tt_dl_{}", &task.id[..8.min(task.id.len())]));
    let _ = std::fs::remove_dir_all(&stage_dir);
    std::fs::create_dir_all(&stage_dir)?;

    let res = async {
        let format_str = match task.quality.as_str() {
            "720p" => "bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/best[height<=720][ext=mp4]/best",
            "audio_mp3" => "bestaudio/best",
            "best" => "bestvideo[ext=mp4]+bestaudio[ext=m4a]/best[ext=mp4]/best",
            _ => "bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/best[height<=1080][ext=mp4]/best",
        };

        let out_tpl = stage_dir
            .join("%(title).80s [%(id)s].%(ext)s")
            .to_string_lossy()
            .to_string();

        let mut args = vec![
            "--newline".to_string(),
            "--no-playlist".to_string(),
            "--restrict-filenames".to_string(),
            "-f".to_string(),
            format_str.to_string(),
            "--concurrent-fragments".to_string(),
            config.yt_dlp.concurrent_fragments.max(1).to_string(),
            "-o".to_string(),
            out_tpl,
        ];

        if task.quality == "audio_mp3" {
            args.extend(["-x".into(), "--audio-format".into(), "mp3".into()]);
        } else {
            args.extend(["--merge-output-format".into(), "mp4".into()]);
        }

        if let Some(ref ff) = ffmpeg {
            if let Some(dir) = Path::new(ff).parent() {
                args.push("--ffmpeg-location".into());
                args.push(dir.to_string_lossy().to_string());
            }
        }
        if !config.yt_dlp.cookies_file.trim().is_empty() {
            args.push("--cookies".into());
            args.push(config.yt_dlp.cookies_file.trim().to_string());
        } else if !config.yt_dlp.cookies_browser.trim().is_empty() {
            args.push("--cookies-from-browser".into());
            args.push(config.yt_dlp.cookies_browser.trim().to_string());
        }
        if !config.yt_dlp.proxy.trim().is_empty() {
            args.push("--proxy".into());
            args.push(config.yt_dlp.proxy.trim().to_string());
        }
        args.push(task.url.clone());

        let mut child = make_command(&yt_dlp)
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| anyhow!("Failed to spawn yt-dlp: {}", e))?;

        let pct_re = regex::Regex::new(r"(\d+(?:\.\d+)?)%").unwrap();
        let spd_re = regex::Regex::new(r"at\s+([^\s]+/s)").unwrap();

        if let Some(stdout) = child.stdout.take() {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if stop_flag.load(Ordering::Relaxed) {
                    let _ = child.kill().await;
                    return Err(anyhow!("Cancelled by user"));
                }
                if let Some(caps) = pct_re.captures(&line) {
                    if let Ok(pct) = caps[1].parse::<f32>() {
                        let spd = spd_re
                            .captures(&line)
                            .and_then(|c| c.get(1))
                            .map(|m| m.as_str().to_string())
                            .unwrap_or_default();
                        on_progress(pct.clamp(0.0, 99.0), spd, None);
                    }
                }
            }
        }

        let status = child.wait().await?;
        if !status.success() {
            let mut err_msg = String::new();
            if let Some(mut se) = child.stderr.take() {
                use tokio::io::AsyncReadExt;
                let _ = se.read_to_string(&mut err_msg).await;
            }
            return Err(anyhow!(
                "{}",
                err_msg.lines().last().unwrap_or("yt-dlp exited with error")
            ));
        }

        // Locate finished output file inside staging dir and move cleanly to output_dir
        let finished = std::fs::read_dir(&stage_dir)?
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.is_file()
                    && !p
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|s| s.eq_ignore_ascii_case("part") || s.eq_ignore_ascii_case("ytdl"))
                        .unwrap_or(false)
            })
            .ok_or_else(|| anyhow!("Download completed but output file was not found"))?;

        let fname = finished
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("video.mp4");
        let mut dst = out_dir.join(fname);
        if dst.exists() {
            let stem = finished
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("video");
            let ext = finished
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("mp4");
            dst = out_dir.join(format!(
                "{}_{}.{}",
                stem,
                chrono::Local::now().format("%H%M%S"),
                ext
            ));
        }

        std::fs::rename(&finished, &dst).or_else(|_| {
            std::fs::copy(&finished, &dst)?;
            std::fs::remove_file(&finished)
        })?;

        Ok(dst)
    }
    .await;

    // Always remove staging directory (full rollback on error, zero clutter on success)
    let _ = std::fs::remove_dir_all(&stage_dir);
    res
}
