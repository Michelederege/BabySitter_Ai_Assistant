//! The chat request sent to the local model: standing instructions, history, and the
//! notes that ride on the newest line. Port of chat_body / chat_messages in ollama.py.

use crate::table;
use chrono::{DateTime, Local};
use serde_json::{json, Value};

table!(T, "ollama.json");

pub const REPLY_TOKENS: i64 = 512;
pub const TECH_REPLY_TOKENS: i64 = 1200;
pub const SMALL_CONTEXT: i64 = 4096;
pub const TECH_REPLY_TOKENS_SMALL: i64 = 800;
pub const IDLE_KEEP_ALIVE: &str = "5m";

/// The standing instructions, under the nickname when there is one.
pub fn system_prompt(personality: &str, name: &str) -> String {
    let name = if name.is_empty() { crate::personality::persona_name() } else { name.to_string() };
    let base = T.s("VOICE_SYSTEM").replace("{name}", if name.is_empty() { "BabySitter" } else { &name });
    let extra = personality.trim();
    if extra.is_empty() { base } else { format!("{base} {extra}") }
}

/// True when the question is about time, days, or plans, so the clock helps.
pub fn clock_matters(prompt: &str) -> bool { T.re("_TIME_WORDS").is_search(prompt) }

/// Each model family's own recommended sampling for chat.
pub fn sampling_for(model: &str) -> serde_json::Map<String, Value> {
    let v = if model.to_lowercase().starts_with("gemma") {
        json!({"temperature": 1.0, "top_p": 0.95, "top_k": 64})
    } else {
        json!({"temperature": 0.7, "top_p": 0.8, "top_k": 20, "presence_penalty": 1.5})
    };
    v.as_object().unwrap().clone()
}

/// How long a reply may run. A repair question gets room for its steps.
pub fn reply_tokens(prompt: &str, history: &[Value], num_ctx: i64) -> i64 {
    if !crate::techref::is_technician(prompt, history) {
        return REPLY_TOKENS;
    }
    if 0 < num_ctx && num_ctx <= SMALL_CONTEXT { TECH_REPLY_TOKENS_SMALL } else { TECH_REPLY_TOKENS }
}

/// The time zone's own name, as Windows writes it ("Eastern Standard Time").
pub fn zone_name() -> String {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut info = TIME_ZONE_INFORMATION::default();
        let which = GetTimeZoneInformation(&mut info);
        let raw: &[u16] = if which == 2 { &info.DaylightName } else { &info.StandardName };
        let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
        let name = String::from_utf16_lossy(&raw[..end]);
        if !name.is_empty() {
            return name;
        }
    }
    "local time".into()
}

/// The standing instructions stay fixed. The clock is only on the newest line.
pub fn chat_messages(prompt: &str, history: &[Value], now: Option<DateTime<Local>>, facts: &[String],
                     personality: &str, context_note: &str, num_ctx: i64) -> Vec<Value> {
    let moment = now.unwrap_or_else(Local::now);
    let clock = moment.format("%A, %B %d, %Y, %I:%M %p").to_string();
    let mut messages = vec![json!({"role": "system", "content": system_prompt(personality, "")})];
    for item in history {
        let role = item.get("role").and_then(|r| r.as_str()).unwrap_or("");
        let content = item.get("content").and_then(|c| c.as_str()).unwrap_or("");
        if (role == "user" || role == "assistant") && !content.trim().is_empty() {
            messages.push(json!({"role": role, "content": content}));
        }
    }
    let mut line = prompt.to_string();
    if clock_matters(prompt) {
        line += &format!("\n\n(Background, not part of the question. Clock on this PC: {clock}, {}.)", zone_name());
    }
    let saved: Vec<&str> = facts.iter().map(|f| f.trim()).filter(|f| !f.is_empty()).collect();
    if !saved.is_empty() {
        line += &format!(" Saved facts from this PC: {}", saved[..saved.len().min(2)].join(" | "));
    }
    let checked = crate::knowledge::reference_note(prompt);
    if !checked.is_empty() {
        line += &format!("\n\n({checked})");
    }
    let topics = if 0 < num_ctx && num_ctx <= SMALL_CONTEXT { 1 } else { 2 };
    let repair = crate::techref::technician_note(prompt, history, topics);
    if !repair.is_empty() {
        line += &format!("\n\n({repair})");
    }
    let verdict = crate::knowledge::fact_check_note(prompt);
    if !verdict.is_empty() {
        line += &format!("\n\n({verdict})");
    }
    let recent = crate::knowledge::recent_note(prompt, &moment.format("%B %d, %Y").to_string(), chrono::Datelike::year(&moment));
    if !recent.is_empty() {
        line += &format!("\n\n({recent})");
    }
    let desk = context_note.trim();
    if !desk.is_empty() {
        line += &format!(" (For reference only, not part of the question; say it only if asked about it: {desk})");
    }
    messages.push(json!({"role": "user", "content": line}));
    messages
}

/// The local chat request. Voice turns do not use hidden thinking.
#[allow(clippy::too_many_arguments)]
pub fn chat_body(model: &str, prompt: &str, num_ctx: i64, history: &[Value], keep_alive: Value, num_batch: Option<i64>,
                 facts: &[String], personality: &str, context_note: &str) -> Value {
    let mut options = serde_json::Map::new();
    options.insert("num_ctx".into(), json!(num_ctx));
    options.extend(sampling_for(model));
    options.insert("num_predict".into(), json!(reply_tokens(prompt, history, num_ctx)));
    if let Some(b) = num_batch.filter(|b| *b > 0) {
        options.insert("num_batch".into(), json!(b));
    }
    json!({
        "model": model,
        "messages": chat_messages(prompt, history, None, facts, personality, context_note, num_ctx),
        "stream": true,
        "keep_alive": keep_alive,
        "think": false,
        "options": Value::Object(options),
    })
}
