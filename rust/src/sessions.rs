//! Saved conversations, encrypted in the personal folder.

use crate::privatefile::{read_private, seal_existing, write_private};
use serde_json::{json, Value};
use std::path::PathBuf;

pub fn sessions_dir() -> PathBuf { let p = crate::paths::data_dir().join("sessions"); let _ = std::fs::create_dir_all(&p); p }

fn safe_id(id: &str) -> Result<&str, String> {
    if (10..=32).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) { Ok(id) } else { Err("That conversation is not on this PC.".into()) }
}

fn path(id: &str) -> Result<PathBuf, String> { Ok(sessions_dir().join(format!("{}.json", safe_id(id)?))) }

pub fn begin_session() -> String {
    let id = crate::timeutil::new_id(12);
    let rec = json!({"id": id, "started": crate::timeutil::iso_minutes(&chrono::Local::now()), "turns": []});
    let _ = write(&rec);
    id
}

fn write(rec: &Value) -> std::io::Result<()> {
    let id = rec.get("id").and_then(Value::as_str).unwrap_or("");
    let p = path(id).map_err(std::io::Error::other)?;
    write_private(&p, &(serde_json::to_string_pretty(rec).unwrap_or_default() + "\n"))
}

pub fn load_session(id: &str) -> Result<Value, String> {
    let p = path(id)?;
    if !p.is_file() { return Err("That conversation is not on this PC.".into()); }
    let raw: Value = read_private(&p).ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or("That conversation could not be read.")?;
    if !raw.get("turns").is_some_and(Value::is_array) { return Err("That conversation could not be read.".into()); }
    Ok(raw)
}

pub fn append_turn(id: &str, user: &str, assistant: &str) {
    let Ok(mut rec) = load_session(id) else { return };
    let turns = rec["turns"].as_array_mut().unwrap();
    turns.push(json!({"user": user.chars().take(4000).collect::<String>(), "assistant": assistant.chars().take(8000).collect::<String>()}));
    let n = turns.len();
    if n > 200 { turns.drain(..n - 200); }
    let _ = write(&rec);
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Summary { pub id: String, pub started: String, pub preview: String, pub turns: usize }

fn records() -> Vec<(Summary, Value)> {
    let mut found = vec![];
    let Ok(rd) = std::fs::read_dir(sessions_dir()) else { return found };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().map_or(true, |x| x != "json") { continue; }
        let Some(raw) = read_private(&p).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(Value::is_object) else { continue };
        let turns = raw.get("turns").and_then(Value::as_array).cloned().unwrap_or_default();
        let preview = turns.first().and_then(|t| t.get("user")).and_then(Value::as_str).unwrap_or("").chars().take(80).collect();
        let id = raw.get("id").and_then(Value::as_str).map(String::from).unwrap_or_else(|| p.file_stem().unwrap().to_string_lossy().into());
        found.push((Summary { id, started: raw.get("started").and_then(Value::as_str).unwrap_or("").into(), preview, turns: turns.len() }, raw));
    }
    found.sort_by(|a, b| b.0.started.cmp(&a.0.started));
    found
}

pub fn list_sessions() -> Vec<Summary> { records().into_iter().map(|r| r.0).collect() }

pub fn search_sessions(q: &str) -> Vec<Summary> {
    let needle = q.trim().to_lowercase();
    let recs = records();
    if needle.is_empty() { return recs.into_iter().map(|r| r.0).collect(); }
    recs.into_iter().filter(|(s, r)| {
        let blob: String = r.get("turns").and_then(Value::as_array).map(|t| t.iter().map(|x| format!("{} {} ", x.get("user").and_then(Value::as_str).unwrap_or(""), x.get("assistant").and_then(Value::as_str).unwrap_or(""))).collect()).unwrap_or_default();
        blob.to_lowercase().contains(&needle) || s.started.to_lowercase().contains(&needle)
    }).map(|r| r.0).collect()
}

pub fn export_text(id: &str) -> Result<PathBuf, String> {
    let rec = load_session(id)?;
    let mut lines = vec![format!("BabySitter conversation {}", rec.get("started").and_then(Value::as_str).unwrap_or("")), String::new()];
    for t in rec["turns"].as_array().unwrap() {
        lines.push(format!("You: {}", t.get("user").and_then(Value::as_str).unwrap_or("")));
        lines.push(format!("BabySitter: {}", t.get("assistant").and_then(Value::as_str).unwrap_or("")));
        lines.push(String::new());
    }
    let p = sessions_dir().join(format!("{}.txt", safe_id(id)?));
    std::fs::write(&p, lines.join("\n")).map_err(|e| e.to_string())?;
    Ok(p)
}

pub fn delete_session(id: &str) -> Result<(), String> {
    let p = path(id)?;
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("txt"));
    Ok(())
}

pub fn wipe_sessions() -> usize {
    std::fs::read_dir(sessions_dir()).map(|rd| rd.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json" || x == "txt"))
        .filter(|p| std::fs::remove_file(p).is_ok()).count()).unwrap_or(0)
}

pub fn seal_old_files() -> usize {
    let mut files: Vec<PathBuf> = std::fs::read_dir(sessions_dir()).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
    let mem = crate::paths::data_dir().join("memory.json");
    if mem.is_file() { files.push(mem); }
    seal_existing(&files)
}
