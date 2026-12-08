//! Pins, reminders, and memories. All of them stay in the personal folder.

use crate::timeutil::{new_id, parse_iso};
use chrono::{DateTime, Local};
use serde_json::{Map, Value};
use std::path::PathBuf;

pub type Item = Map<String, Value>;
const PRIVATE_LISTS: &[&str] = &["memory.json"];

pub fn get(item: &Item, k: &str) -> String {
    match item.get(k) { Some(Value::String(s)) => s.clone(), Some(Value::Null) | None => String::new(), Some(v) => v.to_string() }
}

fn collapse(t: &str) -> String { t.split_whitespace().collect::<Vec<_>>().join(" ") }

pub fn load_list(name: &str) -> Vec<Item> {
    let path = crate::paths::data_dir().join(name);
    if !path.is_file() { return vec![]; }
    let parsed = crate::privatefile::read_private(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let Some(Value::Array(raw)) = parsed else { keep_unreadable(&path); return vec![]; };
    let mut items: Vec<Item> = raw.into_iter().filter_map(|v| match v { Value::Object(m) => Some(m), _ => None }).collect();
    let mut seen = std::collections::HashSet::new();
    let mut changed = false;
    for it in items.iter_mut() {
        let id = match it.get("id") { Some(Value::String(s)) if !s.is_empty() && !seen.contains(s) => s.clone(), _ => { changed = true; let n = new_id(10); it.insert("id".into(), Value::String(n.clone())); n } };
        seen.insert(id);
    }
    if changed { let _ = save_list(name, &items); }
    items
}

fn keep_unreadable(path: &PathBuf) {
    if !path.is_file() { return; }
    let backup = path.with_file_name(format!("{}.bak", path.file_name().unwrap().to_string_lossy()));
    let target = if !backup.exists() { backup } else {
        path.with_file_name(format!("{}.broken-{}", path.file_name().unwrap().to_string_lossy(), Local::now().format("%Y%m%d-%H%M%S")))
    };
    let _ = std::fs::rename(path, target);
}

pub fn save_list(name: &str, items: &[Item]) -> std::io::Result<()> {
    let path = crate::paths::data_dir().join(name);
    let arr = Value::Array(items.iter().cloned().map(Value::Object).collect());
    let text = serde_json::to_string_pretty(&arr).unwrap_or_else(|_| "[]".into()) + "\n";
    if PRIVATE_LISTS.contains(&name) { return crate::privatefile::write_private(&path, &text); }
    crate::paths::write_text_safely(&path, &text)
}

/// One change at a time: each change reads the whole list and writes it back, so two at once
/// (a reminder ringing while you add one) would lose one of them.
static CHANGE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// Hold this while reading a list, changing it, and saving it back yourself (load_list, then save_list).
/// Don't call add_item, update_item, restore_item or remove_item while holding it.
pub fn hold() -> parking_lot::MutexGuard<'static, ()> { CHANGE.lock() }

pub fn add_item(name: &str, fields: &[(&str, Value)]) -> Item {
    let _one = CHANGE.lock();
    let mut items = load_list(name);
    let mut it = Item::new();
    it.insert("id".into(), Value::String(new_id(10)));
    for (k, v) in fields { it.insert((*k).into(), v.clone()); }
    items.push(it.clone());
    let _ = save_list(name, &items);
    it
}

pub fn update_item(name: &str, id: &str, fields: &[(&str, Value)]) -> bool {
    let _one = CHANGE.lock();
    let mut items = load_list(name);
    for it in items.iter_mut() {
        if get(it, "id") == id {
            for (k, v) in fields { it.insert((*k).into(), v.clone()); }
            let _ = save_list(name, &items);
            return true;
        }
    }
    false
}

pub fn restore_item(name: &str, item: &Item) {
    let id = get(item, "id");
    let _one = CHANGE.lock();
    let mut items: Vec<Item> = load_list(name).into_iter().filter(|i| get(i, "id") != id).collect();
    items.push(item.clone());
    let _ = save_list(name, &items);
}

pub fn remove_item(name: &str, id: &str) {
    let _one = CHANGE.lock();
    let items: Vec<Item> = load_list(name).into_iter().filter(|i| get(i, "id") != id).collect();
    let _ = save_list(name, &items);
}

pub fn remaining_clock(due: &str, now: DateTime<Local>, fired: &str) -> String {
    if fired == "yes" { return String::new(); }
    let Some(m) = parse_iso(due) else { return String::new() };
    let secs = (m - now).num_seconds();
    if secs <= 0 { return "now".into(); }
    let (d, rem) = (secs / 86400, secs % 86400);
    let (h, rem) = (rem / 3600, rem % 3600);
    let (mi, s) = (rem / 60, rem % 60);
    if d > 0 { return format!("{d}d {h}h"); }
    if h > 0 { return format!("{h}:{mi:02}:{s:02}"); }
    format!("{mi}:{s:02}")
}

pub fn reminder_line(item: &Item, now: DateTime<Local>) -> String {
    let mut text = collapse(&get(item, "text"));
    if text.is_empty() { text = "Reminder".into(); }
    let due = get(item, "due").trim().to_string();
    let fired = get(item, "fired");
    let clock = if due.is_empty() { String::new() } else {
        parse_iso(&due).map(|m| m.format("%a %I:%M %p").to_string().replace(" 0", " ")).unwrap_or(due.clone())
    };
    let mut line = text.clone();
    if !clock.is_empty() && !text.contains(&clock) { line = format!("{clock} — {text}"); }
    let left = remaining_clock(&due, now, &fired);
    if !left.is_empty() { line += &format!(" — {left}"); }
    if fired == "yes" { line += " — already said"; }
    line
}

fn waiting(items: &[Item]) -> (Vec<(DateTime<Local>, &Item)>, usize) {
    let mut w = vec![];
    let mut untimed = 0;
    for it in items {
        if get(it, "fired") == "yes" { continue; }
        let due = get(it, "due");
        if due.trim().is_empty() { untimed += 1; continue; }
        if let Some(m) = parse_iso(&due) { w.push((m, it)); }
    }
    w.sort_by_key(|p| p.0);
    (w, untimed)
}

pub fn next_reminder_line(items: &[Item], now: DateTime<Local>) -> String {
    let (w, untimed) = waiting(items);
    if w.is_empty() {
        return if untimed > 0 { "A reminder is saved with no clock, so it is not counting down.".into() } else { "No reminder is counting down.".into() };
    }
    let it = w[0].1;
    let left = remaining_clock(&get(it, "due"), now, "");
    let mut words = collapse(&get(it, "text"));
    if words.is_empty() { words = "Reminder".into(); }
    let extra = match w.len() - 1 { 0 => String::new(), 1 => " 1 more counting down.".into(), n => format!(" {n} more counting down.") };
    format!("{words} — {left}{extra}")
}

fn plural(n: i64, w: &str) -> String { format!("{n} {w}{}", if n != 1 { "s" } else { "" }) }

pub fn spoken_length(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < 60 { return plural(s, "second"); }
    let (m, sec) = (s / 60, s % 60);
    if m < 10 { return plural(m, "minute") + &if sec > 0 { format!(" {}", plural(sec, "second")) } else { String::new() }; }
    let total = (s as f64 / 60.0).round() as i64;
    if total < 60 { return format!("{total} minutes"); }
    let (h, mi) = (total / 60, total % 60);
    if h >= 24 { let d = (h as f64 / 24.0).round() as i64; return format!("about {}", plural(d, "day")); }
    plural(h, "hour") + &if mi > 0 { format!(" {}", plural(mi, "minute")) } else { String::new() }
}

pub fn next_reminder_speech(items: &[Item], now: DateTime<Local>) -> String {
    let (w, untimed) = waiting(items);
    if w.is_empty() {
        return if untimed > 0 { "You have a reminder saved with no time, so it isn't counting down.".into() } else { "Nothing is counting down.".into() };
    }
    let (m, it) = w[0];
    let left = spoken_length((m - now).num_seconds());
    let mut words = collapse(&get(it, "text")).trim_end_matches('.').to_string();
    let lowered = words.to_lowercase();
    let mut sentence = if lowered.is_empty() || lowered == "reminder" { format!("Your next reminder is in {left}.") }
        else if lowered.starts_with("timer") { format!("{}{} left on the timer.", left[..1].to_uppercase(), &left[1..]) }
        else if lowered == "alarm" { format!("Your alarm goes off in {left}.") }
        else { if lowered.starts_with("to ") { words = words[3..].to_string(); } format!("In {left}: {words}.") };
    match w.len() - 1 { 0 => {}, 1 => sentence += " One more after that.", n => sentence += &format!(" {n} more after that.") }
    sentence
}

pub fn pin_kind(pin: &Item) -> String {
    let k = get(pin, "kind").to_lowercase();
    if ["note", "list", "reply", "fact", "picture"].contains(&k.as_str()) { return k; }
    let body = get(pin, "body");
    let lines: Vec<String> = body.replace(" | ", "\n").split('\n').map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    let listy = |l: &str| { let two: String = l.chars().take(2).collect(); let t = two.trim_end_matches('.'); (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit())) || l.starts_with('-') || l.starts_with('•') };
    if lines.len() >= 2 && lines.iter().all(|l| listy(l)) { return "list".into(); }
    if format!(" {body}").contains(" 1. ") && body.contains(" 2. ") { return "list".into(); }
    "note".into()
}

pub fn hero_path() -> PathBuf { crate::paths::data_dir().join("hero.png") }
