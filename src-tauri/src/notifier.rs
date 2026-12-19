use crate::media::make_command;
use crate::models::{AutopilotImportResult, NotificationSettings};
use anyhow::{anyhow, Result};
use base64::Engine;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_ZALO_API_BASE: &str = "https://bot-api.zaloplatforms.com";
pub const DEFAULT_AUTOPILOT_DB_PATH: &str = r"D:\codes\flow-AI\video-autopilot\data\autopilot.db";

pub fn sanitize_token_text(text: &str, token: &str) -> String {
    let mut out = text.to_string();
    let clean = token.trim();
    if !clean.is_empty() && out.contains(clean) {
        out = out.replace(clean, "***");
    }
    out
}

pub fn split_message_chunks(text: &str, max_len: usize) -> Vec<String> {
    let clean = text.trim();
    if clean.is_empty() {
        return Vec::new();
    }
    let limit = max_len.max(100);
    if clean.chars().count() <= limit {
        return vec![clean.to_string()];
    }

    let mut chunks = Vec::new();
    let mut current = String::new();
    for line in clean.lines() {
        if current.chars().count() + line.chars().count() + 1 > limit {
            if !current.is_empty() {
                chunks.push(current.trim().to_string());
                current.clear();
            }
            if line.chars().count() > limit {
                let mut acc = String::new();
                for ch in line.chars() {
                    acc.push(ch);
                    if acc.chars().count() >= limit {
                        chunks.push(acc.clone());
                        acc.clear();
                    }
                }
                if !acc.is_empty() {
                    current = acc;
                }
            } else {
                current.push_str(line);
            }
        } else {
            if !current.is_empty() {
                current.push('\n');
            }
            current.push_str(line);
        }
    }
    if !current.trim().is_empty() {
        chunks.push(current.trim().to_string());
    }
    chunks
}

fn build_http_client(timeout_sec: u64) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_sec))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| anyhow!("Failed to create HTTP client: {}", e))
}

fn normalize_zalo_base(base: &str) -> String {
    let trimmed = base.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_ZALO_API_BASE.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Verifies a Zalo Bot token via Zalo Bot Platform getMe endpoint.
pub async fn zalo_get_me(api_base: &str, token: &str) -> Result<String> {
    let tok = token.trim();
    if tok.is_empty() {
        return Err(anyhow!("Missing Zalo Bot Token"));
    }
    let client = build_http_client(12)?;
    let url = format!("{}/bot{}/getMe", normalize_zalo_base(api_base), tok);
    let resp = client
        .post(&url)
        .json(&serde_json::json!({}))
        .send()
        .await
        .map_err(|e| anyhow!("Zalo getMe failed: {}", sanitize_token_text(&e.to_string(), tok)))?;

    let status = resp.status();
    let body: serde_json::Value = resp.json().await.map_err(|e| {
        anyhow!(
            "Zalo getMe returned invalid JSON (HTTP {}): {}",
            status.as_u16(),
            e
        )
    })?;

    if !status.is_success() || !body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let desc = body
            .get("description")
            .or_else(|| body.get("message"))
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Zalo Bot error");
        return Err(anyhow!(
            "Zalo Bot error (HTTP {}): {}",
            status.as_u16(),
            sanitize_token_text(desc, tok)
        ));
    }

    let name = body
        .get("result")
        .and_then(|r| {
            r.get("display_name")
                .or_else(|| r.get("account_name"))
                .or_else(|| r.get("name"))
                .or_else(|| r.get("id"))
        })
        .and_then(|v| v.as_str())
        .unwrap_or("ZaloBot");
    Ok(name.to_string())
}

/// Sends a message to a Zalo chat_id via Zalo Bot Platform sendMessage endpoint.
pub async fn zalo_send_message(
    api_base: &str,
    token: &str,
    chat_id: &str,
    text: &str,
) -> Result<()> {
    let tok = token.trim();
    let cid = chat_id.trim();
    if tok.is_empty() {
        return Err(anyhow!("Missing Zalo Bot Token"));
    }
    if cid.is_empty() {
        return Err(anyhow!("Missing Zalo Chat ID"));
    }
    let chunks = split_message_chunks(text, 1900);
    if chunks.is_empty() {
        return Ok(());
    }

    let client = build_http_client(15)?;
    let url = format!("{}/bot{}/sendMessage", normalize_zalo_base(api_base), tok);

    for chunk in chunks {
        let resp = client
            .post(&url)
            .json(&serde_json::json!({
                "chat_id": cid,
                "text": chunk
            }))
            .send()
            .await
            .map_err(|e| {
                anyhow!(
                    "Zalo sendMessage network error: {}",
                    sanitize_token_text(&e.to_string(), tok)
                )
            })?;
        let status = resp.status();
        let body: serde_json::Value = resp.json().await.unwrap_or_default();
        if !status.is_success() || !body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            let desc = body
                .get("description")
                .or_else(|| body.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("Send failed");
            return Err(anyhow!(
                "Zalo sendMessage error (HTTP {}): {}",
                status.as_u16(),
                sanitize_token_text(desc, tok)
            ));
        }
    }
    Ok(())
}

/// Polls recent Zalo getUpdates briefly to discover active chat IDs.
pub async fn zalo_discover_chat_ids(api_base: &str, token: &str) -> Result<Vec<String>> {
    let tok = token.trim();
    if tok.is_empty() {
        return Err(anyhow!("Missing Zalo Bot Token"));
    }
    let client = build_http_client(10)?;
    let url = format!("{}/bot{}/getUpdates", normalize_zalo_base(api_base), tok);
    let resp = client
        .post(&url)
        .json(&serde_json::json!({ "timeout": "2" }))
        .send()
        .await
        .map_err(|e| anyhow!("Zalo getUpdates error: {}", sanitize_token_text(&e.to_string(), tok)))?;

    if resp.status().as_u16() == 408 {
        return Ok(Vec::new());
    }
    let body: serde_json::Value = resp.json().await.unwrap_or_default();
    if !body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Ok(Vec::new());
    }

    let mut out = Vec::new();
    let items: Vec<&serde_json::Value> = match body.get("result") {
        Some(serde_json::Value::Array(arr)) => arr.iter().collect(),
        Some(obj @ serde_json::Value::Object(_)) => vec![obj],
        _ => Vec::new(),
    };
    for ev in items {
        if let Some(msg) = ev.get("message") {
            let cid = msg
                .get("chat")
                .and_then(|c| c.get("id"))
                .or_else(|| msg.get("from").and_then(|f| f.get("id")))
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(id) = cid {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    Ok(out)
}

/// Verifies a Telegram Bot token via Telegram Bot API getMe endpoint.
pub async fn telegram_get_me(token: &str) -> Result<String> {
    let tok = token.trim();
    if tok.is_empty() {
        return Err(anyhow!("Missing Telegram Bot Token"));
    }
    let client = build_http_client(12)?;
    let url = format!("https://api.telegram.org/bot{}/getMe", tok);
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| anyhow!("Telegram getMe failed: {}", sanitize_token_text(&e.to_string(), tok)))?;

    let status = resp.status();
    let body: serde_json::Value = resp.json().await.map_err(|e| {
        anyhow!(
            "Telegram getMe returned invalid JSON (HTTP {}): {}",
            status.as_u16(),
            e
        )
    })?;

    if !status.is_success() || !body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let desc = body
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("Invalid Telegram Bot Token");
        return Err(anyhow!(
            "Telegram API error (HTTP {}): {}",
            status.as_u16(),
            sanitize_token_text(desc, tok)
        ));
    }

    let username = body
        .get("result")
        .and_then(|r| r.get("username").or_else(|| r.get("first_name")))
        .and_then(|v| v.as_str())
        .unwrap_or("TelegramBot");
    Ok(username.to_string())
}

/// Sends a message to one or more comma/newline-separated Telegram chat IDs.
pub async fn telegram_send_message(token: &str, chat_id_spec: &str, text: &str) -> Result<()> {
    let tok = token.trim();
    if tok.is_empty() {
        return Err(anyhow!("Missing Telegram Bot Token"));
    }
    let chat_ids: Vec<String> = chat_id_spec
        .replace(',', "\n")
        .replace(';', "\n")
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if chat_ids.is_empty() {
        return Err(anyhow!("Missing Telegram Chat ID"));
    }

    let chunks = split_message_chunks(text, 4000);
    if chunks.is_empty() {
        return Ok(());
    }

    let client = build_http_client(15)?;
    let url = format!("https://api.telegram.org/bot{}/sendMessage", tok);

    for cid in &chat_ids {
        for chunk in &chunks {
            let resp = client
                .post(&url)
                .json(&serde_json::json!({
                    "chat_id": cid,
                    "text": chunk,
                    "disable_web_page_preview": true
                }))
                .send()
                .await
                .map_err(|e| {
                    anyhow!(
                        "Telegram sendMessage failed: {}",
                        sanitize_token_text(&e.to_string(), tok)
                    )
                })?;

            let status = resp.status();
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            if !status.is_success() || !body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                let desc = body
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Telegram sendMessage failed");
                return Err(anyhow!(
                    "Telegram error (HTTP {}): {}",
                    status.as_u16(),
                    sanitize_token_text(desc, tok)
                ));
            }
        }
    }
    Ok(())
}

/// Discovers recent Telegram chat IDs from getUpdates (after user messages /start to the bot).
pub async fn telegram_discover_chat_ids(token: &str) -> Result<Vec<(String, String)>> {
    let tok = token.trim();
    if tok.is_empty() {
        return Err(anyhow!("Missing Telegram Bot Token"));
    }
    let client = build_http_client(12)?;
    let url = format!("https://api.telegram.org/bot{}/getUpdates?limit=20", tok);
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| anyhow!("Telegram getUpdates failed: {}", sanitize_token_text(&e.to_string(), tok)))?;
    let body: serde_json::Value = resp.json().await.unwrap_or_default();
    if !body.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let desc = body
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("Telegram getUpdates failed");
        return Err(anyhow!("{}", sanitize_token_text(desc, tok)));
    }

    let mut seen = std::collections::HashSet::new();
    let mut results = Vec::new();
    if let Some(arr) = body.get("result").and_then(|v| v.as_array()) {
        for upd in arr {
            let chat = upd
                .get("message")
                .or_else(|| upd.get("channel_post"))
                .or_else(|| upd.get("edited_message"))
                .and_then(|m| m.get("chat"));
            if let Some(c) = chat {
                let id_str = c
                    .get("id")
                    .map(|v| {
                        if let Some(i) = v.as_i64() {
                            i.to_string()
                        } else {
                            v.as_str().unwrap_or("").to_string()
                        }
                    })
                    .unwrap_or_default();
                if id_str.is_empty() || !seen.insert(id_str.clone()) {
                    continue;
                }
                let label = c
                    .get("title")
                    .or_else(|| c.get("username"))
                    .or_else(|| c.get("first_name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Chat")
                    .to_string();
                results.push((id_str, label));
            }
        }
    }
    Ok(results)
}

/// Dispatches a notification message to all enabled platforms (Zalo Bot & Telegram Bot).
/// Returns status lines suitable for the application log.
pub async fn notify_all(settings: &NotificationSettings, message: &str) -> Vec<(String, String)> {
    let mut outcomes = Vec::new();

    if settings.zalo_enabled
        && !settings.zalo_bot_token.trim().is_empty()
        && !settings.zalo_chat_ids.is_empty()
    {
        for cid in &settings.zalo_chat_ids {
            if cid.trim().is_empty() {
                continue;
            }
            match zalo_send_message(&settings.zalo_api_base, &settings.zalo_bot_token, cid, message)
                .await
            {
                Ok(()) => outcomes.push((
                    "info".to_string(),
                    format!("[NOTIFY] Sent Zalo notification to {}", cid),
                )),
                Err(e) => outcomes.push((
                    "warn".to_string(),
                    format!("[NOTIFY] Zalo send to {} failed: {}", cid, e),
                )),
            }
        }
    }

    if settings.telegram_enabled
        && !settings.telegram_bot_token.trim().is_empty()
        && !settings.telegram_chat_id.trim().is_empty()
    {
        match telegram_send_message(
            &settings.telegram_bot_token,
            &settings.telegram_chat_id,
            message,
        )
        .await
        {
            Ok(()) => outcomes.push((
                "info".to_string(),
                "[NOTIFY] Sent Telegram notification".to_string(),
            )),
            Err(e) => outcomes.push((
                "warn".to_string(),
                format!("[NOTIFY] Telegram send failed: {}", e),
            )),
        }
    }

    outcomes
}

fn find_python_for_autopilot(db_path: &Path) -> Option<String> {
    if let Some(data_dir) = db_path.parent() {
        if let Some(proj_root) = data_dir.parent() {
            let venv_py = proj_root.join(".venv").join("Scripts").join("python.exe");
            if venv_py.is_file() {
                return Some(venv_py.to_string_lossy().to_string());
            }
        }
    }
    let default_venv = PathBuf::from(r"D:\codes\flow-AI\video-autopilot\.venv\Scripts\python.exe");
    if default_venv.is_file() {
        return Some(default_venv.to_string_lossy().to_string());
    }
    for candidate in ["python", "python3", "py"] {
        if std::process::Command::new(candidate)
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Some(candidate.to_string());
        }
    }
    None
}

fn decode_b64_secret(encoded: &str) -> String {
    let trimmed = encoded.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// Imports Zalo (and Telegram if present) bot settings from video-autopilot's SQLite database.
pub fn import_from_video_autopilot_sync(
    db_path_opt: Option<&Path>,
    settings: &mut NotificationSettings,
) -> Result<AutopilotImportResult> {
    let db_path = db_path_opt
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_AUTOPILOT_DB_PATH));
    if !db_path.is_file() {
        return Err(anyhow!(
            "video-autopilot database not found at {}",
            db_path.display()
        ));
    }

    let py = find_python_for_autopilot(&db_path)
        .ok_or_else(|| anyhow!("Python runtime not found to read SQLite WAL database"))?;

    let py_script = r#"
import sqlite3, json, sys
db = sys.argv[1]
conn = sqlite3.connect(db)
cur = conn.cursor()
out = {}
for key in ("zalo", "telegram"):
    row = cur.execute("SELECT value FROM app_setting WHERE key = ?", (key,)).fetchone()
    if row and row[0]:
        try:
            out[key] = json.loads(row[0]) if isinstance(row[0], str) else row[0]
        except Exception:
            pass
conn.close()
print(json.dumps(out))
"#;

    let mut cmd = std::process::Command::new(&py);
    cmd.args(["-c", py_script, &db_path.to_string_lossy()]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let output = cmd.output()?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("Failed to read autopilot.db: {}", err.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value = serde_json::from_str(stdout.trim())
        .map_err(|e| anyhow!("Invalid JSON returned from autopilot.db reader: {}", e))?;

    let mut zalo_found = false;
    let mut zalo_chat_count = 0usize;
    if let Some(zalo) = parsed.get("zalo").and_then(|v| v.as_object()) {
        let token = zalo
            .get("bot_token_b64")
            .and_then(|v| v.as_str())
            .map(decode_b64_secret)
            .or_else(|| {
                zalo.get("bot_token")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
            })
            .unwrap_or_default();

        let chat_ids: Vec<String> = zalo
            .get("allowed_chat_ids")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        if !token.is_empty() {
            settings.zalo_bot_token = token;
            settings.zalo_chat_ids = chat_ids.clone();
            settings.zalo_api_base = DEFAULT_ZALO_API_BASE.to_string();
            settings.zalo_enabled = zalo
                .get("notify_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(!chat_ids.is_empty());
            zalo_found = true;
            zalo_chat_count = chat_ids.len();
        }
    }

    let mut telegram_found = false;
    if let Some(tg) = parsed.get("telegram").and_then(|v| v.as_object()) {
        let token = tg
            .get("bot_token_b64")
            .and_then(|v| v.as_str())
            .map(decode_b64_secret)
            .or_else(|| {
                tg.get("bot_token")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
            })
            .unwrap_or_default();
        let chat_id = tg
            .get("chat_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if !token.is_empty() {
            settings.telegram_bot_token = token;
            if !chat_id.is_empty() {
                settings.telegram_chat_id = chat_id;
            }
            settings.telegram_enabled = true;
            telegram_found = true;
        }
    }

    let msg = format!(
        "Zalo Bot: {} ({} chat ID) | Telegram Bot: {}",
        if zalo_found { "imported" } else { "not found" },
        zalo_chat_count,
        if telegram_found {
            "imported"
        } else {
            "not configured in video-autopilot"
        }
    );

    // Keep unused import check clean when make_command isn't needed directly
    let _ = make_command;

    Ok(AutopilotImportResult {
        db_path: db_path.to_string_lossy().to_string(),
        zalo_found,
        zalo_chat_count,
        telegram_found,
        message: msg,
    })
}
