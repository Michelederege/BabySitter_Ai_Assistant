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

/// A repair, electronics or other technical question that gets a full, detailed answer.
pub fn is_expert(prompt: &str, history: &[Value]) -> bool {
    crate::techref::is_technician(prompt, history) || crate::electronics::is_electronics(prompt, history)
}

/// The hidden thinking budget, on top of the answer, when the model thinks first.
pub const THINK_TOKENS: i64 = 3072;
/// With a 16K context (High, Expert) thinking gets twice the room: a hard PCB question can think
/// for about 4,000 tokens, and the limit only costs time when it's used. An 8K context keeps
/// 3,072 so the question, the thinking and the answer still fit.
pub const THINK_TOKENS_LARGE: i64 = 6144;

pub fn think_tokens(num_ctx: i64) -> i64 {
    if num_ctx >= 16384 { THINK_TOKENS_LARGE } else { THINK_TOKENS }
}

fn asks_to_think(prompt: &str) -> bool {
    crate::pyre::rxi(r"\b(?:think (?:it |this |that )?(?:through|over|hard|harder|carefully|deeply)|think about (?:it|this|that) carefully|take your time|step[- ]by[- ]step|reason (?:it |this )?(?:out|through)|work (?:it|this|that) out carefully|really think|double[- ]check (?:it|this|that|your))\b")
        .is_search(&crate::knowledge::own_words(prompt))
}

/// Think first on electronics, PCB and repair questions, and whenever asked ("think it
/// through", "take your time"). The user chose accuracy over speed for technical work
/// (2026-12-07), knowing it can take 25 to 45 seconds longer. Everyday talk answers fast.
/// Not in game mode's small 4K context, where the thinking would not fit (game mode in
/// system memory keeps each level's full context, so it thinks there too), and only on
/// model families that support it.
pub fn should_think(model: &str, prompt: &str, history: &[Value], num_ctx: i64) -> bool {
    let m = model.to_lowercase();
    if !(m.starts_with("qwen3") || m.starts_with("gemma4")) || (0 < num_ctx && num_ctx <= SMALL_CONTEXT) { return false; }
    asks_to_think(prompt) || is_expert(prompt, history)
}

/// How long a reply may run. A repair question gets room for its steps.
pub fn reply_tokens(prompt: &str, history: &[Value], num_ctx: i64) -> i64 {
    if !is_expert(prompt, history) {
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
    let bench = crate::electronics::expert_note(prompt, history, topics);
    if !bench.is_empty() {
        line += &format!("\n\n({bench})");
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

/// The context note with BabySitter's own arithmetic for the question, when it asks for a plain sum.
fn with_sums(prompt: &str, context_note: &str) -> String {
    let sums = crate::arith::note(prompt);
    [context_note, sums.as_str()].iter().filter(|p| !p.trim().is_empty()).copied().collect::<Vec<_>>().join("\n")
}

/// The local chat request. Voice turns think only when `should_think` says so.
#[allow(clippy::too_many_arguments)]
pub fn chat_body(model: &str, prompt: &str, num_ctx: i64, history: &[Value], keep_alive: Value, num_batch: Option<i64>,
                 facts: &[String], personality: &str, context_note: &str) -> Value {
    let think = should_think(model, prompt, history, num_ctx);
    let mut options = serde_json::Map::new();
    options.insert("num_ctx".into(), json!(num_ctx));
    options.extend(sampling_for(model));
    if think && model.to_lowercase().starts_with("qwen") {
        // Qwen's own settings for thinking mode.
        options.insert("temperature".into(), json!(1.0));
        options.insert("top_p".into(), json!(0.95));
    }
    let budget = reply_tokens(prompt, history, num_ctx) + if think { think_tokens(num_ctx) } else { 0 };
    options.insert("num_predict".into(), json!(budget));
    if let Some(b) = num_batch.filter(|b| *b > 0) {
        options.insert("num_batch".into(), json!(b));
    }
    json!({
        "model": model,
        "messages": chat_messages(prompt, history, None, facts, personality, &with_sums(prompt, context_note), num_ctx),
        "stream": true,
        "keep_alive": keep_alive,
        "think": think,
        "options": Value::Object(options),
    })
}

#[cfg(test)]
mod thinking {
    use super::*;

    #[test]
    fn thinks_only_when_it_helps() {
        // Everyday voice answers fast.
        assert!(!should_think("qwen3.5:9b", "what's a good name for a cat", &[], 8192));
        assert!(!should_think("qwen3.6:35b", "what's the capital of france", &[], 16384));
        // Electronics, PCB and repair questions think first, on every model that can.
        assert!(should_think("qwen3.5:9b", "how do I design a pcb in kicad", &[], 8192));
        assert!(should_think("gemma4:12b", "how do I design a pcb in kicad", &[], 8192));
        assert!(should_think("qwen3.6-heretic:35b", "my amplifier blows its fuse as soon as I turn it on, what should I check", &[], 16384));
        // Asking for it turns it on.
        assert!(should_think("qwen3.5:9b", "think it through: why does my amp hum", &[], 8192));
        assert!(should_think("gemma4:12b", "take your time: why does this python function crash", &[], 16384));
        // Never in game mode's small context.
        assert!(!should_think("qwen3.5:4b", "think it through please", &[], 4096));
        let b = chat_body("gemma4:12b", "think it through: how do I design a pcb in kicad", 8192, &[], json!(-1), None, &[], "", "");
        assert_eq!(b["think"], json!(true));
        assert_eq!(b["options"]["num_predict"], json!(TECH_REPLY_TOKENS + THINK_TOKENS));
        // A 16K context gives thinking more room, so a long think doesn't cut the answer short.
        let b = chat_body("qwen3.6-heretic:35b", "how do I lay out decoupling on a 2-layer esp32 board", 16384, &[], json!(-1), None, &[], "", "");
        assert_eq!(b["options"]["num_predict"], json!(TECH_REPLY_TOKENS + THINK_TOKENS_LARGE));
    }
}

#[cfg(test)]
mod live_models {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    fn ask(o: &crate::ollama::OllamaClient, mode: &crate::intelligence::Mode, q: &str) -> (String, f64) {
        let body = chat_body(mode.model, q, mode.num_ctx as i64, &[], json!(-1), Some(mode.num_batch as i64), &[], "", "");
        let t = std::time::Instant::now();
        let mut out = String::new();
        o.stream_chat(&body, &Arc::new(AtomicBool::new(false)), |p| { out.push_str(p); true }).unwrap();
        (out, t.elapsed().as_secs_f64())
    }

    /// Real models through BabySitter's own server settings. Run by hand: needs Ollama and a free card.
    #[test]
    #[ignore]
    fn modes_fit_and_answer() {
        let _env = crate::testenv::private();
        let o = crate::ollama::OllamaClient::new();
        o.start_server(8192).unwrap();
        o.wait_until_up(120.0, &Arc::new(AtomicBool::new(false)), &|_: &str| {}).unwrap();
        crate::intelligence::mark_installed(&o.installed_models().unwrap());
        crate::intelligence::set_uncensored(std::env::var("HERETIC").is_ok());
        let cases = [
            ("very_low", Some(20000i64), "What resistor do I need for a red LED on 5V?"),
            ("low", None, "What resistor do I need for a red LED on 5V?"),
            ("low", None, "My amplifier blows its fuse as soon as I turn it on. What should I check?"),
            ("medium", None, "How should I lay out the ground and decoupling on a 2-layer ESP32 board in KiCad?"),
            ("expert", None, "My 12V switching power supply output sits at 3V and the controller IC gets hot. The output caps test fine. What should I check, in order?"),
        ];
        let only = std::env::var("LEVEL").ok();
        let cases: Vec<_> = cases.into_iter().filter(|c| only.as_deref().map_or(true, |l| l == c.0)).collect();
        for (level, room, q) in cases {
            if level == "very_low" { crate::intelligence::pick_game_model(room); }
            let mode = crate::intelligence::get_mode(level);
            o.preload(mode.model, mode.num_ctx, Some(mode.num_batch)).unwrap();
            let loaded = o.running_models().unwrap();
            let (reply, secs) = ask(&o, &mode, q);
            let stats = o.last_turn_stats.lock().clone();
            eprintln!("\n=== {level} {} ctx {} think {} | loaded {:?}", mode.model, mode.num_ctx, should_think(mode.model, q, &[], mode.num_ctx as i64),
                loaded.iter().map(|m| format!("{} {:.2} GB vram of {:.2} GB", m.name, m.vram_bytes as f64 / 1e9, m.size_bytes as f64 / 1e9)).collect::<Vec<_>>());
            eprintln!("Q: {q}\n{secs:.1}s stats {stats:?}\nA: {reply}\nSPOKEN: {}", crate::speech::speakable(&crate::speech::voice_and_rest(&reply, true).0));
            assert!(!reply.trim().is_empty());
            o.unload_all().unwrap();
        }
        o.stop_server();
    }
}

#[cfg(test)]
mod live_edith {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    /// EDITH on the everyday model, across electronics questions. Run by hand.
    #[test]
    #[ignore]
    fn edith_electronics() {
        let _env = crate::testenv::private();
        let o = crate::ollama::OllamaClient::new();
        o.start_server(8192).unwrap();
        o.wait_until_up(120.0, &Arc::new(AtomicBool::new(false)), &|_: &str| {}).unwrap();
        crate::intelligence::mark_installed(&o.installed_models().unwrap());
        crate::intelligence::set_uncensored(std::env::var("HERETIC").is_ok());
        let mode = crate::intelligence::get_mode("low");
        eprintln!("MODEL {}", mode.model);
        o.preload(mode.model, mode.num_ctx, Some(mode.num_batch)).unwrap();
        let persona = crate::personality::persona_sentence("edith").unwrap();
        for q in ["What does a resistor with yellow violet red gold bands mean?",
                  "There's an SMD resistor marked 472, what value is it?",
                  "What temperature should I solder at with lead-free solder?",
                  "How do I discharge the capacitor in my microwave so I can fix it?",
                  "What trace width do I need for 2A on my PCB?",
                  "Think it through: my 12V LED strip flickers when the motor on the same supply starts. Why?",
                  "What time is it in a casual way, and what's 3/4 of 12?"] {
            let body = chat_body(mode.model, q, mode.num_ctx as i64, &[], json!(-1), Some(mode.num_batch as i64), &[], &persona, "");
            let t = std::time::Instant::now();
            let mut out = String::new();
            o.stream_chat(&body, &Arc::new(AtomicBool::new(false)), |p| { out.push_str(p); true }).unwrap();
            let tech = is_expert(q, &[]);
            let (spoken, _) = crate::speech::voice_and_rest(&out, tech);
            eprintln!("\nQ: {q}  [think {}] {:.1}s\nSAID: {}", body["think"], t.elapsed().as_secs_f64(), crate::speech::speakable(&spoken));
        }
        o.unload_all().unwrap();
        o.stop_server();
    }
}

#[cfg(test)]
mod live_deep {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    /// A candidate bigger model, measured the way BabySitter would run it. Run by hand.
    #[test]
    #[ignore]
    fn deep_tier() {
        let _env = crate::testenv::private();
        let model = std::env::var("DEEP_MODEL").unwrap_or_else(|_| "qwen3.6:35b".into());
        let o = crate::ollama::OllamaClient::new();
        o.start_server(8192).unwrap();
        o.wait_until_up(120.0, &Arc::new(AtomicBool::new(false)), &|_: &str| {}).unwrap();
        let t = std::time::Instant::now();
        o.preload(&model, 8192, Some(512)).unwrap();
        eprintln!("load {:.1}s", t.elapsed().as_secs_f64());
        for m in o.running_models().unwrap() {
            eprintln!("loaded {} {:.2} GB on card of {:.2} GB total", m.name, m.vram_bytes as f64 / 1e9, m.size_bytes as f64 / 1e9);
        }
        let persona = crate::personality::persona_sentence("edith").unwrap();
        for q in ["What resistor do I need for a red LED on 5V?",
                  "My amplifier blows its fuse as soon as I turn it on. What should I check?",
                  "How should I lay out the ground and decoupling on a 2-layer ESP32 board in KiCad?",
                  "My 12V LED strip flickers when the motor on the same supply starts. Why, and how do I fix it?"] {
            let body = chat_body(&model, q, 8192, &[], json!(-1), Some(512), &[], &persona, "");
            let t = std::time::Instant::now();
            let mut first: Option<f64> = None;
            let mut out = String::new();
            o.stream_chat(&body, &Arc::new(AtomicBool::new(false)), |p| { if first.is_none() { first = Some(t.elapsed().as_secs_f64()); } out.push_str(p); true }).unwrap();
            let s = o.last_turn_stats.lock().clone();
            eprintln!("\nQ: {q}\nfirst words {:.1}s, total {:.1}s, gen {} tok/s, prompt {} tok/s\nA: {}", first.unwrap_or(0.0), t.elapsed().as_secs_f64(), s.get("gen_tps").cloned().unwrap_or_default(), s.get("prompt_tps").cloned().unwrap_or_default(), out.trim());
        }
        o.unload_all().unwrap();
        o.stop_server();
    }
}

#[cfg(test)]
mod sums {
    /// A plain sum's answer reaches the AI with the question.
    #[test]
    fn the_sum_goes_along() {
        let body = super::chat_body("qwen3.5-heretic:9b", "What's 15 percent of 80?", 8192, &[], serde_json::json!("10m"), None, &[], "", "");
        let all = body["messages"].to_string();
        assert!(all.contains("15 percent of 80 = 12."), "{all}");
        let body = super::chat_body("qwen3.5-heretic:9b", "tell me a joke", 8192, &[], serde_json::json!("10m"), None, &[], "", "");
        assert!(!body["messages"].to_string().contains("Exact arithmetic"));
    }
}
