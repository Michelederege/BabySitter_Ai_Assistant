//! A request no command matched, turned into one of BabySitter's own commands after a
//! yes (suggest.py). The model only rewrites the line into one command sentence; that
//! goes through the ordinary parser, and only a reminder with a time, a timer, a fact,
//! a goal or a journal task is kept. The question you hear is built from the parsed command.

use crate::commands::{match_quick_command, spoken_when, strip_lead, timer_label, QuickCommand};
use chrono::{DateTime, Duration, Local};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::json;

const ALLOWED: &[&str] = &["remind", "timer", "remember", "goal_add", "task_start"];

static ACTION_START: Lazy<Regex> = Lazy::new(|| Regex::new(
    r"^(?:put|add|schedule|book|set|make|create|remind|note|write|jot|save|keep|log|track|start|begin|wake|alert|ping|nudge|tell me|let me know|don't let me forget|dont let me forget|i need to|i have to|i've got|ive got|i have got|i gotta|i got|i should|i must|i want to remember|my [\w']+(?: \w+)? is|block|plan|give me)\b",
).unwrap());
static TIME_WORD: Lazy<Regex> = Lazy::new(|| Regex::new(
    r"\b(?:\d{1,2}(?::\d{2})?\s*(?:am|pm)?|noon|midnight|tomorrow|tonight|today|morning|afternoon|evening|monday|tuesday|wednesday|thursday|friday|saturday|sunday|next week|minutes?|hours?|january|february|march|april|may|june|july|august|september|october|november|december)\b",
).unwrap());
static QUESTION: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?:what|why|how|who|where|which|is|are|was|were|do|does|did|can i|could i|should i|tell me about|explain)\b").unwrap());
static EVENT: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(?:appointment|meeting|class|practice|game|exam|test|call|dentist|doctor|party|deadline|due|shift|pickup|pick up)\b").unwrap());
static PHRASE_WORDS: Lazy<Regex> = Lazy::new(|| Regex::new(r"[a-z0-9:']+").unwrap());
/// A memory is offered only when the line asks to keep something: "remember", "note", "save",
/// "don't forget", "keep in mind", "my gate code is 4412". "I'm tired today" or "I had a great time
/// at the party" is talk, not a note (an uncensored model turned both into "remember that…").
static KEEP_WORD: Lazy<Regex> = Lazy::new(|| Regex::new(
    r"\b(?:remember|note|notes|save|store|keep in mind|keep track|don't forget|dont forget|do not forget|write (?:it |that |this )?down|jot|log|record)\b|^my [\w']+(?: \w+)? (?:is|are)\b",
).unwrap());

/// Worth one quick try: it starts like an instruction, or names a time without asking something.
pub fn looks_like_action(text: &str) -> bool {
    let lower = strip_lead(text).to_lowercase();
    let phrase = PHRASE_WORDS.find_iter(&lower).map(|m| m.as_str()).collect::<Vec<_>>().join(" ");
    if phrase.is_empty() || phrase.split(' ').count() > 30 || QUESTION.is_match(&phrase) {
        return false;
    }
    // "Remind me what a resistor does" is a question, not a reminder.
    static REMIND_QUESTION: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?:can you |could you |please )?remind me (?:what|how|why|who|which|whether|if|where)\b").unwrap());
    if REMIND_QUESTION.is_match(&phrase) {
        return false;
    }
    // Something that already happened can't be a reminder: "my brother's game was yesterday at 5".
    static PAST: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(?:yesterday|ago|last (?:night|week|month|year|weekend|monday|tuesday|wednesday|thursday|friday|saturday|sunday))\b").unwrap());
    if PAST.is_match(&phrase) {
        return false;
    }
    ACTION_START.is_match(&phrase) || (TIME_WORD.is_match(&phrase) && EVENT.is_match(&phrase))
}

pub fn system_prompt(now: &DateTime<Local>) -> String {
    let today = now.format("%A, %B %d, %Y, %I:%M %p").to_string().replace(" 0", " ");
    format!(
        "You turn one spoken request into exactly one command for a desktop assistant, or nothing.\n\
Right now it is {today}.\n\
The only commands, written exactly in these shapes:\n\
remind me on <weekday or Month day> at <h:mm am/pm> to <thing>\n\
remind me tomorrow at <h:mm am/pm> to <thing>\n\
remind me at <h:mm am/pm> to <thing>\n\
remind me in <number> minutes to <thing>\n\
set a timer for <number> minutes\n\
remember that <fact>\n\
add a goal to <goal>\n\
start a task called <name>\n\
Rules:\n\
- Always write am or pm. With no am or pm, pick the one a person most likely means: an appointment or practice at 3 is 3 pm, waking up at 6:30 is 6:30 am.\n\
- A day with no time at all is 9:00 am.\n\
- <thing> is short, in the person's own words, without 'I have' or 'put': 'go to the dentist', 'doctor's appointment', 'soccer practice'. Waking up is 'wake up'.\n\
- A note, fact or something to keep is 'remember that <fact>'.\n\
- Never add details they did not say.\n\
- A question, a chat, maths, writing, or anything else is an empty command.\n\
Examples:\n\
put dentist on Friday at 3 -> remind me on Friday at 3:00 pm to go to the dentist\n\
make a note that the gate code is 4412 -> remember that the gate code is 4412\n\
block out 4 pm for studying -> remind me at 4:00 pm to study\n\
what's the capital of France -> (empty)\n\
Answer only JSON: {{\"command\": \"...\"}}"
    )
}

fn content_words(text: &str) -> Vec<String> {
    static W: Lazy<Regex> = Lazy::new(|| Regex::new(r"[a-z]{3,}").unwrap());
    const STOP: &[&str] = &["the", "and", "for", "with", "that", "this", "remind", "call", "called", "about", "set", "timer", "minutes", "goal", "task", "start", "add", "remember", "tomorrow"];
    let lower = text.to_lowercase();
    W.find_iter(&lower).map(|m| m.as_str().to_string()).filter(|w| !STOP.contains(&w.as_str())).collect()
}

/// Loosely, so "study" and "studying" are the same word.
fn shares_a_word(kept: &[String], said: &[String]) -> bool {
    kept.iter().any(|a| said.iter().any(|b| {
        let n = a.len().min(b.len()).min(5);
        a[..n] == b[..n]
    }))
}

/// "Wake me at half past six" is the morning, whatever am or pm the model wrote.
fn wake_in_the_morning(heard: &str, mut parsed: QuickCommand) -> QuickCommand {
    static WAKE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\bwake\b|\bget up\b").unwrap());
    static LATE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(?:pm|p\.m|evening|tonight|afternoon)\b").unwrap());
    let lower = heard.to_lowercase();
    if !WAKE.is_match(&lower) || LATE.is_match(&lower) {
        return parsed;
    }
    let Some(moment) = crate::timeutil::parse_iso(&parsed.when) else { return parsed };
    if chrono::Timelike::hour(&moment) < 12 {
        return parsed;
    }
    let mut morning = moment - Duration::hours(12);
    if morning <= Local::now() {
        morning += Duration::days(1);
    }
    parsed.when = crate::timeutil::iso_seconds(&morning);
    parsed
}

/// The model's sentence, parsed by the ordinary parser. None unless it is a kept kind and fits what was said.
pub fn accept(heard: &str, command: &str) -> Option<QuickCommand> {
    let command = command.split_whitespace().collect::<Vec<_>>().join(" ");
    if command.is_empty() || command.chars().count() > 200 {
        return None;
    }
    let mut parsed = match_quick_command(&command)?;
    if !ALLOWED.contains(&parsed.kind.as_str()) {
        return None;
    }
    if parsed.kind == "remember" && !KEEP_WORD.is_match(&strip_lead(heard).to_lowercase()) {
        return None; // talk, not something to keep
    }
    if parsed.kind == "remind" && parsed.when.is_empty() {
        return None; // a reminder that never rings is not worth a question
    }
    if (parsed.kind == "remind" || parsed.kind == "timer") && !TIME_WORD.is_match(&strip_lead(heard).to_lowercase()) {
        return None; // no time was said: the model would be making one up
    }
    if parsed.kind == "remind" {
        parsed = wake_in_the_morning(heard, parsed);
    }
    if parsed.kind == "timer" && parsed.seconds <= 0 {
        return None;
    }
    if parsed.kind != "timer" {
        let kept = content_words(&parsed.detail);
        if !kept.is_empty() && !shares_a_word(&kept, &content_words(heard)) {
            return None;
        }
    }
    Some(parsed)
}

/// The question you hear, built from the parsed command.
pub fn confirm_line(parsed: &QuickCommand, now: Option<DateTime<Local>>) -> String {
    static LEAD: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^(?:to|about)\s+").unwrap());
    static CALLED: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)^called\s+").unwrap());
    let detail = parsed.detail.split_whitespace().collect::<Vec<_>>().join(" ");
    let detail = detail.trim_matches(|c| c == ' ' || c == '.').to_string();
    match parsed.kind.as_str() {
        "remind" => {
            let Some(moment) = crate::timeutil::parse_iso(&parsed.when) else { return String::new() };
            let thing = LEAD.replace(&detail, "").to_string();
            let thing = if thing.is_empty() { "your reminder".to_string() } else { thing };
            format!("Set a reminder for {}: {thing}?", spoken_when(&moment, now))
        }
        "timer" => format!("Start a timer for {}?", timer_label(parsed.seconds)),
        "remember" => format!("Remember that {detail}?"),
        "goal_add" => format!("Add the goal: {detail}?"),
        "task_start" => format!("Start the task {} in your journal?", CALLED.replace(&detail, "")),
        _ => String::new(),
    }
}

/// (command sentence, parsed command), or None. Any failure is None; the line goes to chat as before.
pub fn suggest(client: &crate::ollama::OllamaClient, model: &str, heard: &str, num_ctx: u32, num_batch: Option<u32>) -> Option<(String, QuickCommand)> {
    let schema = json!({"type": "object", "properties": {"command": {"type": "string"}}, "required": ["command"]});
    let lead = strip_lead(heard);
    let prompt = if lead.is_empty() { heard.to_string() } else { lead };
    // The loaded model keeps its own keep-alive: "5m" here used to let it unload after a suggestion.
    let answer = match client.ask_json_with(model, &system_prompt(&Local::now()), &prompt, num_ctx, &schema, num_batch, 120, client.on_keep_alive(), std::time::Duration::from_secs(20)) {
        Ok(a) => a,
        Err(e) => {
            crate::logsetup::info(format!("Command suggestion skipped: {}", e.0));
            return None;
        }
    };
    let command = answer.get("command").and_then(|c| c.as_str()).unwrap_or("").to_string();
    let Some(parsed) = accept(heard, &command) else {
        crate::logsetup::info(format!("Command suggestion: none fitted ({} words from the model).", command.split_whitespace().count()));
        return None;
    };
    Some((command, parsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_python() {
        let _env = crate::testenv::private();
        let c: serde_json::Value = serde_json::from_str(include_str!("../testdata/suggest_cases.json")).unwrap();
        let mut bad = 0;
        for case in c["looks"].as_array().unwrap() {
            if looks_like_action(case[0].as_str().unwrap()) != case[1].as_bool().unwrap() {
                bad += 1;
                eprintln!("looks: {}", case[0]);
            }
        }
        for case in c["accept"].as_array().unwrap() {
            let got = accept(case[0].as_str().unwrap(), case[1].as_str().unwrap()).map(|p| confirm_line(&p, None)).unwrap_or_default();
            let want = case[2].as_str().unwrap();
            // The references were made earlier in the day: a time already past today is tomorrow.
            let later = want.replacen(": ", " tomorrow: ", 1);
            // And a weekday that is tomorrow is said as "tomorrow" ('on Friday' asked on a Thursday).
            let tomorrow = (Local::now() + chrono::Duration::days(1)).format(" on %A").to_string();
            let next_day = want.replacen(&tomorrow, " tomorrow", 1);
            if got != want && got != later && got != next_day {
                bad += 1;
                eprintln!("accept: {} / {} -> {got:?} want {}", case[0], case[1], case[2]);
            }
        }
        assert_eq!(bad, 0);
        assert!(system_prompt(&Local::now()).ends_with("Answer only JSON: {\"command\": \"...\"}"));
    }
}

#[cfg(test)]
mod keep_tests {
    use super::*;

    /// Talk isn't turned into a memory; a line that asks to keep something still is.
    #[test]
    fn a_memory_needs_a_keep_word() {
        for (heard, cmd) in [
            ("I had a great time at the party on saturday", "remember that I had a great time at the party on saturday"),
            ("put simply, I'm tired today", "remember that the user is tired today"),
            ("write me a short poem about the ocean", "remember that the ocean is vast and deep"),
        ] {
            assert!(accept(heard, cmd).is_none(), "{heard}");
        }
        for (heard, cmd) in [
            ("make a note that the gate code is 4412", "remember that the gate code is 4412"),
            ("my wifi password is pickle99", "remember that my wifi password is pickle99"),
            ("don't forget the spare key is under the mat", "remember that the spare key is under the mat"),
            ("save that the printer ink is HP 63", "remember that the printer ink is HP 63"),
        ] {
            assert!(accept(heard, cmd).is_some_and(|p| p.kind == "remember"), "{heard}");
        }
    }
}
