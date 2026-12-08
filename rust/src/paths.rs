//! Where BabySitter keeps your files: %LOCALAPPDATA%\BabySitter\.
//! The same folder the Python version used, so settings and memory carry over.

use std::path::{Path, PathBuf};

pub const APP_DIR_NAME: &str = "BabySitter";

pub fn data_dir() -> PathBuf {
    let path = if let Ok(over) = std::env::var("BABYSITTER_DATA_DIR") {
        if over.is_empty() { default_dir() } else { PathBuf::from(over) }
    } else {
        default_dir()
    };
    let _ = std::fs::create_dir_all(&path);
    path
}

fn default_dir() -> PathBuf {
    let root = std::env::var("LOCALAPPDATA").ok().filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| {
        home_dir().join("AppData").join("Local")
    });
    root.join(APP_DIR_NAME)
}

pub fn home_dir() -> PathBuf {
    std::env::var("USERPROFILE").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
}

fn sub(name: &str) -> PathBuf {
    let p = data_dir().join(name);
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn logs_dir() -> PathBuf { sub("logs") }
pub fn secrets_dir() -> PathBuf { sub("secrets") }
pub fn settings_path() -> PathBuf { data_dir().join("settings.json") }
pub fn ollama_log_path() -> PathBuf { logs_dir().join("ollama-serve.log") }
pub fn scrapecreators_key_path() -> PathBuf { secrets_dir().join("scrapecreators.dpapi") }
pub fn google_token_path() -> PathBuf { secrets_dir().join("google.dpapi") }
pub fn google_client_secret_path() -> PathBuf { secrets_dir().join("google-client-secret.dpapi") }
pub fn google_school_token_path() -> PathBuf { secrets_dir().join("google-school.dpapi") }
pub fn blackboard_feed_path() -> PathBuf { secrets_dir().join("blackboard-feed.dpapi") }

/// Write a whole file or nothing: the text goes to a temporary file beside it first.
pub fn write_text_safely(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
    let tmp = path.with_file_name(format!("{}.tmp", path.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::write(&tmp, text.as_bytes())?;
    replace_with_retry(&tmp, path)
}

/// Antivirus and Windows Search open a file for a moment after it changes; wait that out.
pub fn replace_with_retry(tmp: &Path, path: &Path) -> std::io::Result<()> {
    let mut last = None;
    for _ in 0..10 {
        match std::fs::rename(tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("replace failed")))
}

/// A small JSON file as an object, or an empty one if it is missing or damaged.
pub fn read_json_dict(path: &Path) -> serde_json::Map<String, serde_json::Value> {
    read_text_patiently(path)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| match v { serde_json::Value::Object(m) => Some(m), _ => None })
        .unwrap_or_default()
}

pub fn read_json(path: &Path) -> Option<serde_json::Value> {
    read_text_patiently(path).ok().and_then(|t| serde_json::from_str(&t).ok())
}

/// Read a file, waiting out a moment's hold by antivirus or Windows Search (up to a second).
/// Without this, a held file read as empty, and the journal day or saved settings written back
/// after it lost what was in them. A missing file answers at once.
pub fn read_text_patiently(path: &Path) -> std::io::Result<String> {
    let mut last = std::fs::read_to_string(path);
    for _ in 0..20 {
        match &last {
            Ok(_) => break,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData) => break,
            Err(_) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
                last = std::fs::read_to_string(path);
            }
        }
    }
    last
}

pub fn write_json(path: &Path, value: &serde_json::Value) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into()) + "\n";
    write_text_safely(path, &text)
}

/// True when BabySitter must not open any file, folder, program or page (test scripts).
pub fn opening_blocked() -> bool {
    let v = std::env::var("BABYSITTER_NO_OPEN").unwrap_or_default();
    let v = v.trim();
    !(v.is_empty() || v == "0")
}
