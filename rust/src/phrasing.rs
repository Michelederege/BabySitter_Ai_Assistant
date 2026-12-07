//! Warm, natural spoken phrasings that vary without repeating back-to-back. Port of phrasing.py.

use crate::pyre::{rxi, squash};
use chrono::{DateTime, Local};
use std::collections::HashMap;

#[derive(Default)]
pub struct PhraseBook {
    turns: HashMap<&'static str, usize>,
}

fn grouped(n: i64) -> String { crate::fmt::thousands(n) }

impl PhraseBook {
    fn pick(&mut self, key: &'static str, choices: &[String]) -> String {
        let i = self.turns.entry(key).or_insert(0);
        let out = choices[*i % choices.len()].clone();
        *i += 1;
        out
    }

    pub fn time_reply(&mut self, now: DateTime<Local>) -> String {
        let weekday = now.format("%A").to_string();
        let month_day = now.format("%B %d").to_string().replace(" 0", " ");
        let clock = crate::timeutil::clock12(&now);
        // One fixed wording per command, so the same question always gets the same kind of answer.
        format!("It's {clock} on {weekday}, {month_day}.")
    }

    pub fn vram_reply(&mut self, used: i64, total: i64) -> String {
        let (u, t) = (grouped(used), grouped(total));
        format!("Video memory is using {u} of {t} megabytes right now.")
    }

    pub fn vram_missing_reply(&mut self) -> String {
        "I can't read the video memory right now.".into()
    }

    pub fn memory_saved_reply(&mut self, text: &str) -> String {
        let snippet = squash(text);
        let n = snippet.chars().count();
        let short = if n > 0 && n <= 48 { format!("“{snippet}”") } else { "that".into() };
        format!("Alright, I'll remember {short}.")
    }

    /// A saved fact turned round to be said to you: "my sister is Anna" -> "your sister is Anna".
    pub fn said_back(fact: &str) -> String {
        let re = rxi(r"\b(?:i am|i was|i'm|i've|i'd|i'll|im|i|my|mine|me|myself)\b");
        re.sub_fn(fact, 0, |c| {
            let m = c.get(0).unwrap();
            let word = m.as_str();
            let new = match word.to_lowercase().as_str() {
                "i'm" | "im" => "you're", "i am" => "you are", "i've" => "you've", "i'd" => "you'd",
                "i'll" => "you'll", "i was" => "you were", "i" => "you", "my" => "your", "mine" => "yours",
                "me" => "you", "myself" => "yourself", _ => word,
            }.to_string();
            if word.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) && m.start() == 0 {
                crate::pyre::capitalize(&new[..1]) + &new[1..]
            } else {
                new
            }
        })
    }

    /// What is said when a reminder rings.
    pub fn ring_line(note: &str) -> String {
        let clean = squash(note).trim_end_matches('.').to_string();
        let lowered = clean.to_lowercase();
        match lowered.as_str() {
            "" | "reminder" => "Here's your reminder.".into(),
            "alarm" => "It's time. This is your alarm.".into(),
            "wake up" => "Time to wake up.".into(),
            "timer" => "Time's up. Your timer is done.".into(),
            _ if lowered.starts_with("to ") => format!("Time to {}.", clean[3..].trim()),
            _ => format!("Reminder: {clean}."),
        }
    }

    /// Said after a reminder is saved. Kept short: how to undo it is in the details.
    pub fn reminder_saved_reply(&mut self, when_text: &str, note: &str) -> String {
        let title = reminder_title(note);
        let lower = squash(note).to_lowercase();
        if lower == "alarm" || lower == "wake up" {
            return format!("Alright, the alarm will be set for {when_text}.");
        }
        if title.is_empty() {
            return format!("Alright, the timer will be set for {when_text}.");
        }
        format!("Alright, the timer will be set for {when_text}. Title: {title}.")
    }

    /// A reminder said without a title: confirm the time, then ask for one.
    pub fn reminder_title_question(when_text: &str) -> String {
        format!("Alright, the timer will be set for {when_text}. What should the title for this reminder be?")
    }

    pub fn timer_saved_reply(&mut self, label: &str, note: &str) -> String {
        let title = reminder_title(note);
        if title.is_empty() {
            return format!("Alright, the timer will be set for {label}.");
        }
        format!("Alright, the timer will be set for {label}. Title: {title}.")
    }

    pub fn untimed_reminder_reply(&mut self) -> String {
        "Alright, I saved it. It has no time, so it won't ring. Say it again with a time if you want it to ring.".into()
    }

    pub fn thanks_reply(&mut self) -> String {
        let c: Vec<String> = ["You're welcome.", "Anytime.", "Happy to help.", "Of course.", "No problem.", "Glad I could help."].iter().map(|s| s.to_string()).collect();
        self.pick("thanks", &c)
    }

    pub fn bye_reply(&mut self, night: bool) -> String {
        if night {
            let c: Vec<String> = ["Good night.", "Sleep well.", "Night. Talk tomorrow."].iter().map(|s| s.to_string()).collect();
            return self.pick("night", &c);
        }
        let c: Vec<String> = ["Talk soon.", "Okay. I'm here when you need me.", "Bye for now.", "Sounds good. Just say the word if you need anything."]
            .iter().map(|s| s.to_string()).collect();
        self.pick("bye", &c)
    }

    pub fn fresh_start_reply(&mut self) -> String {
        "Fresh start. What's next?".into()
    }

    pub fn hush_reply(&mut self) -> String {
        let c: Vec<String> = ["All quiet.", "Got it, staying quiet.", "Quiet now."].iter().map(|s| s.to_string()).collect();
        self.pick("hush", &c)
    }

    pub fn repeat_missing_reply(&mut self) -> String {
        "There's nothing to repeat yet. Ask me something first.".into()
    }

    pub fn undo_note_reply(&mut self) -> String {
        "Alright, I undid that.".into()
    }

    pub fn undo_empty_reply(&mut self) -> String {
        "There's nothing to undo. A change can be undone for 30 seconds after it's made.".into()
    }
}

/// The words of a reminder worth saying back; "" for a stand-in like "Reminder" or "Timer".
pub fn reminder_title(note: &str) -> String {
    let mut clean = squash(note).trim_end_matches('.').trim().to_string();
    if clean.to_lowercase().starts_with("to ") {
        clean = clean[3..].trim().to_string();
    }
    if ["", "reminder", "timer", "alarm", "wake up"].contains(&clean.to_lowercase().as_str()) {
        return String::new();
    }
    clean
}

/// What was said as a reminder's title, without "call it", "the title is", "it's"…
/// "" when the words decline a title ("no", "skip", "no title").
pub fn spoken_title(said: &str) -> String {
    let clean = squash(said).trim_matches(|c: char| c == '.' || c == '!' || c == ',' || c.is_whitespace()).to_string();
    let lower = clean.to_lowercase();
    let declines = ["no", "nope", "no thanks", "skip", "skip it", "skip that", "none", "no title", "nothing", "doesn't matter",
        "it doesn't matter", "leave it", "leave it blank", "just reminder", "never mind", "nevermind",
        "yes", "yeah", "yep", "ok", "okay", "sure", "fine", "that's fine", "thats fine", "keep it", "keep it as reminder", "reminder"];
    if declines.contains(&lower.as_str()) {
        return String::new();
    }
    let leads = ["the title should be ", "the title is ", "title it ", "title ", "call it ", "name it ", "make it ",
        "it should be ", "it's ", "its ", "it is ", "label it ", "to "];
    let mut rest = clean.as_str();
    let mut again = true;
    while again {
        again = false;
        for lead in leads {
            if rest.len() > lead.len() && rest.to_lowercase().starts_with(lead) {
                rest = rest[lead.len()..].trim_start();
                again = true;
            }
        }
    }
    let rest = rest.trim();
    let mut c = rest.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Saved facts closest to a question, by shared words (embedder.py's hashed ranking).
pub fn rank_texts(query: &str, texts: &[String], k: usize) -> Vec<String> {
    use sha2::{Digest, Sha256};
    const FLOOR: f64 = 0.2;
    const LIGHT: &[&str] = &["a", "an", "the", "is", "are", "was", "were", "be", "to", "of", "and", "or",
        "in", "on", "for", "my", "your", "i", "you", "it", "that", "this", "what", "do", "does", "did", "have", "has", "with", "from", "at"];
    let tokens = |t: &str| crate::pyre::words(&t.to_lowercase());
    let embed = |t: &str| -> Vec<f64> {
        let mut v = vec![0.0f64; 64];
        for tok in tokens(t) {
            let d = Sha256::digest(tok.as_bytes());
            let bucket = (d[0] as usize) % 64;
            v[bucket] += if d[1] % 2 == 0 { 1.0 } else { -1.0 };
        }
        let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
        if norm > 0.0 { v.iter().map(|x| x / norm).collect() } else { v }
    };
    let q: std::collections::HashSet<String> = tokens(query).into_iter().collect();
    let qv = embed(query);
    let mut scored: Vec<(f64, String)> = Vec::new();
    for text in texts {
        let cleaned = text.trim();
        if cleaned.is_empty() {
            continue;
        }
        let own: std::collections::HashSet<String> = tokens(cleaned).into_iter().collect();
        let shared: Vec<&String> = q.intersection(&own).collect();
        if !q.is_empty() && shared.is_empty() {
            continue;
        }
        if !shared.is_empty() && shared.iter().all(|w| LIGHT.contains(&w.as_str())) {
            continue;
        }
        let tv = embed(cleaned);
        let score: f64 = qv.iter().zip(&tv).map(|(a, b)| a * b).sum();
        if score >= FLOOR {
            scored.push((score, cleaned.to_string()));
        }
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut found: Vec<String> = Vec::new();
    for (_, t) in scored {
        if !found.contains(&t) {
            found.push(t);
        }
        if found.len() >= k {
            break;
        }
    }
    found
}

/// What to say for "how is my pc". The numbers, not a pointer at a tab.
pub fn spoken_reading(used: u64, total: u64, cpu: Option<f32>) -> String {
    let mut line = String::new();
    if total > 0 {
        let percent = (100.0 * used as f64 / total as f64).round_ties_even() as i64;
        let gb = 1024f64.powi(3);
        line = format!("Memory is using {:.1} of {:.1} GB, {percent} percent.", used as f64 / gb, total as f64 / gb);
    }
    if let Some(c) = cpu {
        line = format!("{line} CPU is at {:.0} percent.", c).trim().to_string();
    }
    if line.is_empty() {
        return "I don't have a memory reading yet. I did not change anything.".into();
    }
    format!("{line} I did not change anything.")
}
