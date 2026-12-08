//! A daily journal of which program was in front. Only names and minutes; it stays on this PC.

use chrono::{Local, NaiveDate, NaiveDateTime};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

pub const SAMPLE_SECONDS: i64 = 30;
pub const KEEP_DAYS: i64 = 90;

pub fn journal_dir() -> PathBuf {
    let p = crate::paths::data_dir().join("journal");
    let _ = std::fs::create_dir_all(&p);
    p
}

fn day_path(day: NaiveDate) -> PathBuf { journal_dir().join(format!("{}.json", day.format("%Y-%m-%d"))) }

#[derive(Clone, Debug)]
pub struct AppEntry { pub seconds: i64, pub first: String, pub last: String }
#[derive(Clone, Debug)]
pub struct Task { pub name: String, pub start: String, pub end: String }
#[derive(Clone, Debug)]
pub struct Day { pub date: String, pub apps: Vec<(String, AppEntry)>, pub tasks: Vec<Task> }

pub fn load_day(day: NaiveDate) -> Day {
    let mut out = Day { date: day.format("%Y-%m-%d").to_string(), apps: vec![], tasks: vec![] };
    let Some(Value::Object(raw)) = crate::paths::read_json(&day_path(day)) else { return out };
    if let Some(Value::Object(apps)) = raw.get("apps") {
        for (name, e) in apps {
            let Value::Object(e) = e else { continue };
            let secs = match e.get("seconds") { Some(Value::Number(n)) => n.as_i64().unwrap_or(0), Some(Value::Null) | None => 0, _ => continue };
            let st = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            out.apps.push((name.clone(), AppEntry { seconds: secs.max(0), first: st("first"), last: st("last") }));
        }
    }
    if let Some(Value::Array(tasks)) = raw.get("tasks") {
        for t in tasks {
            let Some(name) = t.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()) else { continue };
            let st = |k: &str| t.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            out.tasks.push(Task { name: name.chars().take(120).collect(), start: st("start"), end: st("end") });
        }
    }
    out
}

pub fn save_day(d: &Day) -> std::io::Result<()> {
    let mut apps = Map::new();
    for (n, e) in &d.apps { apps.insert(n.clone(), json!({"seconds": e.seconds, "first": e.first, "last": e.last})); }
    let tasks: Vec<Value> = d.tasks.iter().map(|t| json!({"name": t.name, "start": t.start, "end": t.end})).collect();
    crate::paths::write_json(&journal_dir().join(format!("{}.json", d.date)), &json!({"date": d.date, "apps": apps, "tasks": tasks}))
}

pub fn plain_app(name: &str) -> String {
    let b = name.trim();
    if b.to_lowercase().ends_with(".exe") { b[..b.len() - 4].to_string() } else { b.to_string() }
}

fn stamp(m: NaiveDateTime) -> String { m.format("%Y-%m-%dT%H:%M").to_string() }

pub fn record_sample(d: &mut Day, app: &str, moment: NaiveDateTime, seconds: i64, excluded: &[String]) -> bool {
    let name = plain_app(app).to_lowercase();
    if name.is_empty() || name.chars().count() > 120 { return false; }
    if excluded.iter().any(|x| plain_app(x).to_lowercase() == name) { return false; }
    let s = stamp(moment);
    if let Some((_, e)) = d.apps.iter_mut().find(|(n, _)| *n == name) {
        e.seconds += seconds;
        e.last = s;
    } else {
        d.apps.push((name, AppEntry { seconds, first: s.clone(), last: s }));
    }
    true
}

pub fn start_task(d: &mut Day, name: &str, moment: NaiveDateTime) -> String {
    let title: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
    if title.is_empty() { return "Say the task's name, like start task modeling the bracket.".into(); }
    let closing = finish_task(d, moment, true);
    d.tasks.push(Task { name: title.clone(), start: stamp(moment), end: String::new() });
    let opening = format!("Started {title}. Say done when you finish.");
    if closing.is_empty() { opening } else { format!("{closing} {opening}") }
}

pub fn finish_task(d: &mut Day, moment: NaiveDateTime, quiet: bool) -> String {
    if let Some(t) = d.tasks.iter_mut().rev().find(|t| t.end.is_empty()) {
        t.end = stamp(moment);
        // "Done. Math homework took 20 minutes.": a sentence starts with a capital.
        let mut name = t.name.clone();
        if let Some(c) = name.get(..1) { name.replace_range(..1, &c.to_uppercase()); }
        return format!("Done. {name} took {}.", span_label(task_seconds(t)));
    }
    if quiet { String::new() } else { "No task is open. Say start task and its name first.".into() }
}

fn parse_stamp(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok().or_else(|| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok())
}

fn task_seconds(t: &Task) -> i64 {
    match (parse_stamp(&t.start), parse_stamp(&t.end)) { (Some(a), Some(b)) => (b - a).num_seconds().max(0), _ => 0 }
}

pub fn span_label(seconds: i64) -> String {
    let total = seconds.max(0);
    if total < 60 { return "under a minute".into(); }
    let (h, m) = (total / 3600, (total % 3600) / 60);
    let mut parts = vec![];
    if h > 0 { parts.push(if h == 1 { "1 hour".into() } else { format!("{h} hours") }); }
    if m > 0 { parts.push(if m == 1 { "1 minute".into() } else { format!("{m} minutes") }); }
    if parts.is_empty() { "under a minute".into() } else { parts.join(" ") }
}

fn clock(s: &str) -> String {
    parse_stamp(s).map(|m| m.format("%I:%M %p").to_string().trim_start_matches('0').to_string()).unwrap_or_default()
}

pub fn ranked_apps(d: &Day, floor: i64) -> Vec<(String, i64)> {
    let mut rows: Vec<_> = d.apps.iter().filter(|(_, e)| e.seconds >= floor).map(|(n, e)| (n.clone(), e.seconds)).collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1));
    rows
}

fn capitalize(s: &str) -> String { let mut c = s.chars(); match c.next() { Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(), None => String::new() } }

pub fn day_speech(d: &Day, day_word: &str) -> String {
    let apps = ranked_apps(d, 60);
    if apps.is_empty() && d.tasks.is_empty() {
        if !d.apps.is_empty() { return format!("Under a minute is in the journal for {day_word} so far. The details are on the screen."); }
        return format!("Nothing is in the journal for {day_word}. It writes down the front program while the AI is on.");
    }
    let mut parts = vec![];
    if !apps.is_empty() {
        let spoken: Vec<_> = apps.iter().take(3).map(|(n, s)| format!("{} in {n}", span_label(*s))).collect();
        parts.push(format!("{} you spent {}.", capitalize(day_word), spoken.join(", ")));
        if apps.len() > 3 { parts.push(format!("{} more are on the screen.", apps.len() - 3)); }
    }
    let done: Vec<_> = d.tasks.iter().filter(|t| !t.end.is_empty()).take(3).map(|t| t.name.clone()).collect();
    if !done.is_empty() { parts.push(format!("Finished: {}.", done.join(", "))); }
    if let Some(open) = d.tasks.iter().rev().find(|t| t.end.is_empty()) { parts.push(format!("Still open: {}.", open.name)); }
    parts.join(" ")
}

pub fn day_detail(d: &Day) -> String {
    let mut lines = vec![];
    for (name, secs) in ranked_apps(d, 1) {
        let e = &d.apps.iter().find(|(n, _)| *n == name).unwrap().1;
        let (f, l) = (clock(&e.first), clock(&e.last));
        let window = if !f.is_empty() && !l.is_empty() && f != l { format!(" ({f} to {l})") } else { String::new() };
        lines.push(format!("{name} — {}{window}", span_label(secs)));
    }
    if !d.tasks.is_empty() {
        lines.push(String::new());
        lines.push("Tasks:".into());
        for t in &d.tasks {
            let start = clock(&t.start);
            if !t.end.is_empty() { lines.push(format!("{} — {}, started {start}", t.name, span_label(task_seconds(t)))); }
            else { lines.push(format!("{} — still open, started {start}", t.name)); }
        }
    }
    if lines.is_empty() { return "Nothing recorded. The journal writes while the AI is on.".into(); }
    lines.push(String::new());
    lines.push("Only program names and minutes. Nothing left this PC.".into());
    lines.join("\n")
}

fn day_files() -> Vec<(PathBuf, Option<NaiveDate>)> {
    std::fs::read_dir(journal_dir()).map(|rd| rd.flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| { let d = p.file_stem().and_then(|s| NaiveDate::parse_from_str(&s.to_string_lossy(), "%Y-%m-%d").ok()); (p, d) })
        .collect()).unwrap_or_default()
}

pub fn prune(today: NaiveDate) -> usize {
    day_files().into_iter().filter(|(_, d)| d.is_some_and(|d| (today - d).num_days() > KEEP_DAYS))
        .filter(|(p, _)| std::fs::remove_file(p).is_ok()).count()
}

pub fn wipe() -> usize { day_files().into_iter().filter(|(p, _)| std::fs::remove_file(p).is_ok()).count() }

pub fn today() -> NaiveDate { Local::now().date_naive() }
