use crate::compat::parse_job_json_file;
use crate::models::*;
use crate::notifier;
use crate::queue::QueueEngine;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

/// Matches a single 5-field cron field expression against a numeric value.
/// Supports "*", "*/step", "a-b", "a-b/step", comma-separated lists, and exact integers.
pub fn cron_field_matches(field: &str, value: u32, min: u32, max: u32) -> bool {
    let trimmed = field.trim();
    if trimmed.is_empty() || trimmed == "*" {
        return true;
    }

    for part in trimmed.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let (range_part, step) = if let Some((left, step_s)) = p.split_once('/') {
            let st = step_s.trim().parse::<u32>().unwrap_or(0);
            if st == 0 {
                continue;
            }
            (left.trim(), st)
        } else {
            (p, 1)
        };

        if range_part == "*" {
            if value >= min && value <= max && (value - min) % step == 0 {
                return true;
            }
            continue;
        }

        if let Some((start_s, end_s)) = range_part.split_once('-') {
            if let (Ok(start), Ok(end)) = (
                start_s.trim().parse::<u32>(),
                end_s.trim().parse::<u32>(),
            ) {
                if start <= end && value >= start && value <= end && (value - start) % step == 0 {
                    return true;
                }
            }
            continue;
        }

        if let Ok(exact) = range_part.parse::<u32>() {
            // In standard cron, Sunday can be 0 or 7
            if exact == value || (min == 0 && max == 7 && exact == 7 && value == 0) {
                return true;
            }
        }
    }

    false
}

/// Checks if a standard 5-field cron expression ("min hour dom month dow") matches a local timestamp.
pub fn cron_matches(expr: &str, dt: &DateTime<Local>) -> bool {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return false;
    }
    let minute = dt.minute();
    let hour = dt.hour();
    let day = dt.day();
    let month = dt.month();
    // Standard cron dow: 0 = Sunday, 1 = Monday .. 6 = Saturday
    let dow = dt.weekday().num_days_from_sunday();

    cron_field_matches(fields[0], minute, 0, 59)
        && cron_field_matches(fields[1], hour, 0, 23)
        && cron_field_matches(fields[2], day, 1, 31)
        && cron_field_matches(fields[3], month, 1, 12)
        && cron_field_matches(fields[4], dow, 0, 7)
}

fn parse_hhmm(raw: &str) -> Option<(u32, u32)> {
    let (h_s, m_s) = raw.trim().split_once(':')?;
    let h = h_s.trim().parse::<u32>().ok()?;
    let m = m_s.trim().parse::<u32>().ok()?;
    if h <= 23 && m <= 59 {
        Some((h, m))
    } else {
        None
    }
}

/// Computes whether a ScheduledTask should fire at the given minute timestamp.
pub fn should_fire_at_minute(
    task: &ScheduledTask,
    now: &DateTime<Local>,
    last_fired_minute: Option<i64>,
) -> bool {
    if !task.enabled {
        return false;
    }
    let current_minute_bucket = now.timestamp() / 60;
    if last_fired_minute == Some(current_minute_bucket) {
        return false;
    }

    match task.trigger_type.as_str() {
        "daily" => {
            let Some((h, m)) = parse_hhmm(&task.time_hhmm) else {
                return false;
            };
            if now.hour() != h || now.minute() != m {
                return false;
            }
            if task.days_of_week.is_empty() {
                return true;
            }
            let iso_dow = now.weekday().number_from_monday() as u8;
            task.days_of_week.contains(&iso_dow)
        }
        "once" => {
            let Some((h, m)) = parse_hhmm(&task.time_hhmm) else {
                return false;
            };
            let Ok(date) = NaiveDate::parse_from_str(task.date_ymd.trim(), "%Y-%m-%d") else {
                return false;
            };
            now.date_naive() == date && now.hour() == h && now.minute() == m
        }
        "interval" => {
            let step = task.interval_minutes.max(1) as i64;
            if let Some(prev_bucket) = last_fired_minute {
                (current_minute_bucket - prev_bucket) >= step
            } else if let Some(ref last_iso) = task.last_run_at {
                if let Ok(parsed) = DateTime::parse_from_rfc3339(last_iso) {
                    let prev = parsed.timestamp() / 60;
                    (current_minute_bucket - prev) >= step
                } else {
                    (current_minute_bucket % step) == 0
                }
            } else {
                (current_minute_bucket % step) == 0
            }
        }
        "cron" => cron_matches(&task.cron_expr, now),
        _ => false,
    }
}

/// Computes the next upcoming fire timestamp string (RFC3339) for UI countdown display.
pub fn compute_next_run_iso(task: &ScheduledTask, now: &DateTime<Local>) -> Option<String> {
    if !task.enabled {
        return None;
    }

    match task.trigger_type.as_str() {
        "once" => {
            let (h, m) = parse_hhmm(&task.time_hhmm)?;
            let date = NaiveDate::parse_from_str(task.date_ymd.trim(), "%Y-%m-%d").ok()?;
            let time = NaiveTime::from_hms_opt(h, m, 0)?;
            let ndt = NaiveDateTime::new(date, time);
            let target = ndt.and_local_timezone(Local).single()?;
            if target > *now {
                Some(target.to_rfc3339())
            } else {
                None
            }
        }
        "interval" => {
            let step = task.interval_minutes.max(1) as i64;
            let base = task
                .last_run_at
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|d| d.with_timezone(&Local));
            let next = if let Some(last_dt) = base {
                let candidate = last_dt + Duration::minutes(step);
                if candidate > *now {
                    candidate
                } else {
                    *now + Duration::minutes(1)
                }
            } else {
                let cur_min = now.timestamp() / 60;
                let rem = step - (cur_min % step);
                let delta = if rem == 0 { step } else { rem };
                let aligned = DateTime::from_timestamp((cur_min + delta) * 60, 0)?
                    .with_timezone(&Local);
                aligned
            };
            Some(next.to_rfc3339())
        }
        "daily" => {
            let (h, m) = parse_hhmm(&task.time_hhmm)?;
            let time = NaiveTime::from_hms_opt(h, m, 0)?;
            for day_offset in 0..=8 {
                let date = now.date_naive() + Duration::days(day_offset);
                let iso_dow = date.weekday().number_from_monday() as u8;
                if !task.days_of_week.is_empty() && !task.days_of_week.contains(&iso_dow) {
                    continue;
                }
                let ndt = NaiveDateTime::new(date, time);
                if let Some(candidate) = ndt.and_local_timezone(Local).single() {
                    if candidate > *now {
                        return Some(candidate.to_rfc3339());
                    }
                }
            }
            None
        }
        "cron" => {
            // Search minute-by-minute up to 7 days ahead (10,080 minutes max, takes <1ms)
            let start_min = (now.timestamp() / 60) + 1;
            for offset in 0..10_080 {
                let Some(dt_utc) = DateTime::from_timestamp((start_min + offset) * 60, 0) else {
                    break;
                };
                let candidate = dt_utc.with_timezone(&Local);
                if cron_matches(&task.cron_expr, &candidate) {
                    return Some(candidate.to_rfc3339());
                }
            }
            None
        }
        _ => None,
    }
}

pub fn refresh_all_next_runs(schedules: &mut [ScheduledTask]) {
    let now = Local::now();
    for task in schedules.iter_mut() {
        task.next_run_at = compute_next_run_iso(task, &now);
    }
}

/// Executes a ScheduledTask action immediately and returns a short status summary.
pub fn execute_scheduled_action(
    app: &AppHandle,
    engine: &QueueEngine,
    config: &AppConfig,
    task: &ScheduledTask,
    data_dir: Option<&Path>,
) -> Result<String, String> {
    match task.action_type.as_str() {
        "scan_watch_folders" => {
            engine.is_paused.store(false, Ordering::Relaxed);
            engine.seen_watch_files.write().clear();
            let count = engine.scan_watch_dirs_once(app, config, data_dir);
            let msg = format!(
                "[CRON] Task '{}' scanned watch folders: queued {} job(s)",
                task.name, count
            );
            engine.push_log(app, "cron", None, msg.clone());
            Ok(msg)
        }
        "run_json_folder" => {
            let dir = Path::new(task.target_path.trim());
            if !dir.exists() || !dir.is_dir() {
                return Err(format!("Folder not found: {}", task.target_path));
            }
            engine.is_paused.store(false, Ordering::Relaxed);
            let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
                .map_err(|e| e.to_string())?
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
            let mut queued = 0usize;
            for f in files {
                if let Ok(mut job) = parse_job_json_file(&f) {
                    if !task.template_override_id.trim().is_empty() {
                        job.template_id = task.template_override_id.clone();
                    }
                    if let Some(parent) = dir.parent() {
                        let done_dir = parent.join("DA_XONG");
                        let fail_dir = parent.join("BI_LOI");
                        if done_dir.exists() {
                            job.watch_done_dir = Some(done_dir.to_string_lossy().to_string());
                        }
                        if fail_dir.exists() {
                            job.watch_failed_dir = Some(fail_dir.to_string_lossy().to_string());
                        }
                    }
                    engine.enqueue_job(app, job);
                    queued += 1;
                }
            }
            let msg = format!(
                "[CRON] Task '{}' queued {} JSON file(s) from {}",
                task.name,
                queued,
                dir.display()
            );
            engine.push_log(app, "cron", None, msg.clone());
            Ok(msg)
        }
        "run_json_file" => {
            let p = Path::new(task.target_path.trim());
            if !p.exists() || !p.is_file() {
                return Err(format!("JSON file not found: {}", task.target_path));
            }
            engine.is_paused.store(false, Ordering::Relaxed);
            let mut job = parse_job_json_file(p).map_err(|e| e.to_string())?;
            if !task.template_override_id.trim().is_empty() {
                job.template_id = task.template_override_id.clone();
            }
            let name = job.name.clone();
            engine.enqueue_job(app, job);
            let msg = format!("[CRON] Task '{}' queued JSON job '{}'", task.name, name);
            engine.push_log(app, "cron", None, msg.clone());
            Ok(msg)
        }
        "resume_queue" => {
            engine.is_paused.store(false, Ordering::Relaxed);
            let msg = format!("[CRON] Task '{}' resumed worker queue", task.name);
            engine.push_log(app, "cron", None, msg.clone());
            let _ = app.emit("queue-flags-changed", (false, engine.watcher_running.load(Ordering::Relaxed)));
            Ok(msg)
        }
        "pause_queue" => {
            engine.is_paused.store(true, Ordering::Relaxed);
            let msg = format!("[CRON] Task '{}' paused worker queue", task.name);
            engine.push_log(app, "cron", None, msg.clone());
            let _ = app.emit("queue-flags-changed", (true, engine.watcher_running.load(Ordering::Relaxed)));
            Ok(msg)
        }
        other => Err(format!("Unknown scheduled action: {}", other)),
    }
}

/// Spawns the background cron scheduler loop that evaluates enabled tasks every 5 seconds.
pub fn spawn_scheduler_loop(
    app: AppHandle,
    engine: Arc<QueueEngine>,
    config_state: Arc<RwLock<AppConfig>>,
    data_dir: PathBuf,
) {
    tauri::async_runtime::spawn(async move {
        let mut last_fired_buckets: HashMap<String, i64> = HashMap::new();

        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let now = Local::now();
            let current_bucket = now.timestamp() / 60;

            let due_tasks: Vec<ScheduledTask> = {
                let cfg = config_state.read();
                cfg.schedules
                    .iter()
                    .filter(|t| {
                        should_fire_at_minute(t, &now, last_fired_buckets.get(&t.id).copied())
                    })
                    .cloned()
                    .collect()
            };

            if due_tasks.is_empty() {
                continue;
            }

            let cfg_snapshot = config_state.read().clone();
            let mut changed = false;

            for task in due_tasks {
                last_fired_buckets.insert(task.id.clone(), current_bucket);
                let res =
                    execute_scheduled_action(&app, &engine, &cfg_snapshot, &task, Some(&data_dir));
                let now_iso = Local::now().to_rfc3339();

                if cfg_snapshot.notifications.notify_on_cron_trigger
                    && (cfg_snapshot.notifications.zalo_enabled
                        || cfg_snapshot.notifications.telegram_enabled)
                {
                    let notif_cfg = cfg_snapshot.notifications.clone();
                    let notif_text = match &res {
                        Ok(summary) => format!("[TikTok Studio RS] Cron Triggered\n{}", summary),
                        Err(err) => format!(
                            "[TikTok Studio RS] Cron Failed\nTask: {}\nError: {}",
                            task.name, err
                        ),
                    };
                    let app_n = app.clone();
                    let eng_n = engine.clone();
                    tauri::async_runtime::spawn(async move {
                        for (lvl, line) in notifier::notify_all(&notif_cfg, &notif_text).await {
                            eng_n.push_log(&app_n, &lvl, None, line);
                        }
                    });
                }

                let mut guard = config_state.write();
                if let Some(stored) = guard.schedules.iter_mut().find(|s| s.id == task.id) {
                    stored.last_run_at = Some(now_iso);
                    stored.run_count = stored.run_count.saturating_add(1);
                    match res {
                        Ok(summary) => {
                            stored.last_status = Some(summary);
                        }
                        Err(err) => {
                            stored.last_status = Some(format!("Error: {}", err));
                            engine.push_log(
                                &app,
                                "error",
                                None,
                                format!("[CRON] Task '{}' failed: {}", stored.name, err),
                            );
                        }
                    }
                    if stored.trigger_type == "once" {
                        stored.enabled = false;
                    }
                    changed = true;
                }
            }

            if changed {
                let updated_schedules = {
                    let mut guard = config_state.write();
                    refresh_all_next_runs(&mut guard.schedules);
                    if let Ok(json) = serde_json::to_string_pretty(&*guard) {
                        let _ = std::fs::write(data_dir.join("config.json"), json);
                    }
                    guard.schedules.clone()
                };
                let _ = app.emit("schedules-updated", &updated_schedules);
            }
        }
    });
}
