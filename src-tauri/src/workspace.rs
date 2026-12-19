use crate::compat::{export_job_to_legacy_v1, export_job_to_legacy_v2, parse_job_json_file};
use crate::models::{
    AppConfig, RenderJob, WorkspaceDirsInfo, WorkspaceJsonEntry, WorkspaceUploadResult,
};
use anyhow::{anyhow, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Resolves the JSON workspace root (mirrors TikTok_Tool_Pro layout: JSON_V1/{CAN_LAM,DA_XONG,BI_LOI}
/// and JSON_V2/{CAN_LAM,DA_XONG,BI_LOI}). Uses config.workspace_dir if set, else executable folder
/// when writable, else app data_dir.
pub fn resolve_workspace_root(config: &AppConfig, data_dir: &Path) -> PathBuf {
    if !config.workspace_dir.trim().is_empty() {
        return PathBuf::from(config.workspace_dir.trim());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // Avoid writing JSON folders into target/debug or target/release during dev/tests
            let lower = dir.to_string_lossy().to_lowercase();
            let is_cargo_target = lower.contains("\\target\\debug")
                || lower.contains("\\target\\release")
                || lower.contains("/target/debug")
                || lower.contains("/target/release");
            if !is_cargo_target {
                let probe = dir.join(".tt_write_probe");
                if std::fs::write(&probe, b"").is_ok() {
                    let _ = std::fs::remove_file(&probe);
                    return dir.to_path_buf();
                }
            }
        }
    }
    data_dir.to_path_buf()
}

pub fn get_workspace_dirs(config: &AppConfig, data_dir: &Path) -> WorkspaceDirsInfo {
    let root = resolve_workspace_root(config, data_dir);
    let v1 = root.join("JSON_V1");
    let v2 = root.join("JSON_V2");
    WorkspaceDirsInfo {
        root_dir: root.to_string_lossy().to_string(),
        v1_can_lam: v1.join("CAN_LAM").to_string_lossy().to_string(),
        v1_da_xong: v1.join("DA_XONG").to_string_lossy().to_string(),
        v1_bi_loi: v1.join("BI_LOI").to_string_lossy().to_string(),
        v2_can_lam: v2.join("CAN_LAM").to_string_lossy().to_string(),
        v2_da_xong: v2.join("DA_XONG").to_string_lossy().to_string(),
        v2_bi_loi: v2.join("BI_LOI").to_string_lossy().to_string(),
    }
}

/// Ensures JSON_V1/{CAN_LAM,DA_XONG,BI_LOI} and JSON_V2/{CAN_LAM,DA_XONG,BI_LOI} exist.
pub fn ensure_workspace_dirs(config: &AppConfig, data_dir: &Path) -> Result<WorkspaceDirsInfo> {
    let dirs = get_workspace_dirs(config, data_dir);
    for d in [
        &dirs.v1_can_lam,
        &dirs.v1_da_xong,
        &dirs.v1_bi_loi,
        &dirs.v2_can_lam,
        &dirs.v2_da_xong,
        &dirs.v2_bi_loi,
    ] {
        std::fs::create_dir_all(d)?;
    }
    Ok(dirs)
}

fn error_map_path(data_dir: &Path) -> PathBuf {
    data_dir.join("workspace_json_errors.json")
}

pub fn load_json_error_map(data_dir: &Path) -> HashMap<String, String> {
    let Ok(raw) = std::fs::read_to_string(error_map_path(data_dir)) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn record_json_error(data_dir: &Path, filename_key: &str, error_msg: Option<&str>) {
    let mut map = load_json_error_map(data_dir);
    let key = filename_key.to_lowercase();
    match error_msg {
        Some(msg) if !msg.trim().is_empty() => {
            map.insert(key, msg.trim().to_string());
        }
        _ => {
            map.remove(&key);
        }
    }
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = std::fs::create_dir_all(data_dir);
        let _ = std::fs::write(error_map_path(data_dir), json);
    }
}

fn detect_json_version(path: &Path) -> Result<String> {
    let job = parse_job_json_file(path)?;
    if job.source_format.eq_ignore_ascii_case("v1") {
        Ok("v1".to_string())
    } else {
        Ok("v2".to_string())
    }
}

fn bucket_dir_for<'a>(dirs: &'a WorkspaceDirsInfo, version: &str, bucket: &str) -> &'a str {
    let is_v1 = version.eq_ignore_ascii_case("v1");
    match (is_v1, bucket.to_uppercase().as_str()) {
        (true, "DA_XONG") => &dirs.v1_da_xong,
        (true, "BI_LOI") => &dirs.v1_bi_loi,
        (true, _) => &dirs.v1_can_lam,
        (false, "DA_XONG") => &dirs.v2_da_xong,
        (false, "BI_LOI") => &dirs.v2_bi_loi,
        (false, _) => &dirs.v2_can_lam,
    }
}

fn build_entry(
    path: &Path,
    version: &str,
    bucket: &str,
    err_map: &HashMap<String, String>,
) -> WorkspaceJsonEntry {
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("job.json")
        .to_string();
    let meta = std::fs::metadata(path).ok();
    let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified_at = meta
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M:%S").to_string()
        })
        .unwrap_or_default();

    let (title_top, source_video, cuts_count) = match parse_job_json_file(path) {
        Ok(job) => (job.title_top, job.source_video, job.cuts.len()),
        Err(_) => (String::new(), String::new(), 0),
    };

    let err_key = format!("{}:{}", version.to_lowercase(), filename.to_lowercase());
    let last_error = if bucket.eq_ignore_ascii_case("BI_LOI") {
        err_map
            .get(&err_key)
            .cloned()
            .or_else(|| err_map.get(&filename.to_lowercase()).cloned())
    } else {
        None
    };

    WorkspaceJsonEntry {
        filename,
        path: path.to_string_lossy().to_string(),
        version: version.to_lowercase(),
        bucket: bucket.to_uppercase(),
        title_top,
        source_video,
        cuts_count,
        size_bytes,
        modified_at,
        last_error,
    }
}

/// Lists JSON files in CAN_LAM, DA_XONG, or BI_LOI (for v1, v2, or all).
pub fn list_workspace_jsons(
    config: &AppConfig,
    data_dir: &Path,
    version_filter: &str,
    bucket: &str,
) -> Vec<WorkspaceJsonEntry> {
    let dirs = match ensure_workspace_dirs(config, data_dir) {
        Ok(d) => d,
        Err(_) => get_workspace_dirs(config, data_dir),
    };
    let err_map = load_json_error_map(data_dir);
    let versions: Vec<&str> = match version_filter.to_lowercase().as_str() {
        "v1" => vec!["v1"],
        "v2" => vec!["v2"],
        _ => vec!["v1", "v2"],
    };

    let mut out = Vec::new();
    for ver in versions {
        let dir = Path::new(bucket_dir_for(&dirs, ver, bucket));
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.eq_ignore_ascii_case("json"))
                    .unwrap_or(false)
            {
                out.push(build_entry(&p, ver, bucket, &err_map));
            }
        }
    }

    out.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| a.filename.to_lowercase().cmp(&b.filename.to_lowercase()))
    });
    out
}

fn unique_dest_path(dir: &Path, base_filename: &str) -> PathBuf {
    let mut dst = dir.join(base_filename);
    if !dst.exists() {
        return dst;
    }
    let stem = Path::new(base_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("job");
    for i in 1..1000 {
        dst = dir.join(format!("{} ({}).json", stem, i));
        if !dst.exists() {
            return dst;
        }
    }
    dir.join(format!("{}_{}.json", stem, chrono::Local::now().format("%H%M%S")))
}

/// Uploads one or many JSON files (or folders of JSON files) into JSON_V1/CAN_LAM or JSON_V2/CAN_LAM.
pub fn upload_jsons_to_can_lam(
    config: &AppConfig,
    data_dir: &Path,
    input_paths: &[String],
) -> Result<WorkspaceUploadResult> {
    let dirs = ensure_workspace_dirs(config, data_dir)?;
    let err_map = load_json_error_map(data_dir);

    let mut json_files: Vec<PathBuf> = Vec::new();
    for raw in input_paths {
        let p = PathBuf::from(raw.trim());
        if p.is_file() {
            json_files.push(p);
        } else if p.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&p) {
                let mut sub: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|f| {
                        f.is_file()
                            && f.extension()
                                .and_then(|e| e.to_str())
                                .map(|s| s.eq_ignore_ascii_case("json"))
                                .unwrap_or(false)
                    })
                    .collect();
                sub.sort();
                json_files.extend(sub);
            }
        }
    }

    let mut uploaded_v1 = 0usize;
    let mut uploaded_v2 = 0usize;
    let mut errors = Vec::new();
    let mut files = Vec::new();

    for src in json_files {
        let fname = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("job.json")
            .to_string();

        match detect_json_version(&src) {
            Ok(ver) => {
                let dst_dir = Path::new(bucket_dir_for(&dirs, &ver, "CAN_LAM"));
                // If already inside CAN_LAM, keep in place without duplicating
                let already_in_can_lam = src
                    .parent()
                    .map(|par| {
                        par.to_string_lossy()
                            .eq_ignore_ascii_case(&dst_dir.to_string_lossy())
                    })
                    .unwrap_or(false);

                let final_path = if already_in_can_lam {
                    src.clone()
                } else {
                    let dst = unique_dest_path(dst_dir, &fname);
                    if let Err(e) = std::fs::copy(&src, &dst) {
                        errors.push(format!("{}: {}", fname, e));
                        continue;
                    }
                    dst
                };

                if ver == "v1" {
                    uploaded_v1 += 1;
                } else {
                    uploaded_v2 += 1;
                }
                files.push(build_entry(&final_path, &ver, "CAN_LAM", &err_map));
            }
            Err(e) => {
                errors.push(format!("{}: {}", fname, e));
            }
        }
    }

    Ok(WorkspaceUploadResult {
        uploaded_v1,
        uploaded_v2,
        errors,
        files,
    })
}

fn sanitize_json_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        format!("job_{}", chrono::Local::now().format("%H%M%S"))
    } else {
        trimmed.chars().take(64).collect()
    }
}

/// Saves a RenderJob directly into JSON_V1/CAN_LAM or JSON_V2/CAN_LAM using legacy V1/V2 schema
/// (or V3 schema when source_format == "v3"), returning the saved path and wired RenderJob.
pub fn save_job_to_can_lam(
    config: &AppConfig,
    data_dir: &Path,
    mut job: RenderJob,
) -> Result<(PathBuf, RenderJob)> {
    let dirs = ensure_workspace_dirs(config, data_dir)?;
    let is_v1 = job.source_format.eq_ignore_ascii_case("v1");
    let ver = if is_v1 { "v1" } else { "v2" };
    let can_lam_dir = Path::new(bucket_dir_for(&dirs, ver, "CAN_LAM"));
    let done_dir = bucket_dir_for(&dirs, ver, "DA_XONG").to_string();
    let fail_dir = bucket_dir_for(&dirs, ver, "BI_LOI").to_string();

    let stem = sanitize_json_stem(&job.name);
    let target_name = format!("{}.json", stem);
    let existing_in_can_lam = job.source_json_path.as_ref().and_then(|src| {
        let p = PathBuf::from(src);
        let same_dir = p
            .parent()
            .map(|par| {
                par.to_string_lossy()
                    .eq_ignore_ascii_case(&can_lam_dir.to_string_lossy())
            })
            .unwrap_or(false);
        let same_name = p
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case(&target_name))
            .unwrap_or(false);
        if same_dir && same_name {
            Some(p)
        } else {
            None
        }
    });
    let out_path = existing_in_can_lam.unwrap_or_else(|| unique_dest_path(can_lam_dir, &target_name));

    let text = match job.source_format.as_str() {
        "v1" => serde_json::to_string_pretty(&export_job_to_legacy_v1(&job))?,
        "v2" => serde_json::to_string_pretty(&export_job_to_legacy_v2(&job))?,
        _ => serde_json::to_string_pretty(&job)?,
    };
    std::fs::write(&out_path, text)?;

    job.source_json_path = Some(out_path.to_string_lossy().to_string());
    job.watch_done_dir = Some(done_dir);
    job.watch_failed_dir = Some(fail_dir);
    job.max_download_retries = config.download_max_retries;

    Ok((out_path, job))
}

/// Builds a RenderJob from a CAN_LAM file with DA_XONG and BI_LOI destinations automatically attached.
pub fn load_can_lam_job_for_queue(
    path: &Path,
    version: &str,
    config: &AppConfig,
    data_dir: &Path,
) -> Result<RenderJob> {
    let dirs = ensure_workspace_dirs(config, data_dir)?;
    let mut job = parse_job_json_file(path)?;
    let ver = if version.eq_ignore_ascii_case("v1") || job.source_format.eq_ignore_ascii_case("v1")
    {
        "v1"
    } else {
        "v2"
    };
    job.source_json_path = Some(path.to_string_lossy().to_string());
    job.watch_done_dir = Some(bucket_dir_for(&dirs, ver, "DA_XONG").to_string());
    job.watch_failed_dir = Some(bucket_dir_for(&dirs, ver, "BI_LOI").to_string());
    job.max_download_retries = config.download_max_retries;
    Ok(job)
}

/// Moves a workspace JSON file between CAN_LAM, DA_XONG, and BI_LOI cleanly (matching TikTok_Tool_Pro).
pub fn move_workspace_json(
    config: &AppConfig,
    data_dir: &Path,
    src_path: &Path,
    target_bucket: &str,
) -> Result<PathBuf> {
    if !src_path.is_file() {
        return Err(anyhow!("JSON file not found: {}", src_path.display()));
    }
    let dirs = ensure_workspace_dirs(config, data_dir)?;
    let src_lower = src_path.to_string_lossy().to_lowercase();
    let ver = if src_lower.contains("json_v1") {
        "v1"
    } else if src_lower.contains("json_v2") {
        "v2"
    } else if detect_json_version(src_path).unwrap_or_else(|_| "v2".into()) == "v1" {
        "v1"
    } else {
        "v2"
    };

    let dst_dir = Path::new(bucket_dir_for(&dirs, ver, target_bucket));
    std::fs::create_dir_all(dst_dir)?;
    let fname = src_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("job.json");
    let dst = unique_dest_path(dst_dir, fname);

    std::fs::rename(src_path, &dst).or_else(|_| {
        std::fs::copy(src_path, &dst)?;
        std::fs::remove_file(src_path)
    })?;

    if target_bucket.eq_ignore_ascii_case("CAN_LAM")
        || target_bucket.eq_ignore_ascii_case("DA_XONG")
    {
        record_json_error(data_dir, &format!("{}:{}", ver, fname), None);
    }

    Ok(dst)
}

/// Moves all failed JSON files in BI_LOI back into CAN_LAM for clean retry.
pub fn move_all_failed_to_can_lam(
    config: &AppConfig,
    data_dir: &Path,
    version_filter: &str,
) -> Result<Vec<PathBuf>> {
    let failed = list_workspace_jsons(config, data_dir, version_filter, "BI_LOI");
    let mut moved = Vec::new();
    for item in failed {
        if let Ok(dst) = move_workspace_json(config, data_dir, Path::new(&item.path), "CAN_LAM") {
            moved.push(dst);
        }
    }
    Ok(moved)
}
