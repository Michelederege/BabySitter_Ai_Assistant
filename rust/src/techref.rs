//! Repair questions: which topics a question is about, and the checked note for them. Port of techref.py.

use crate::knowledge::own_words;
use crate::pyre::{words, Re};
use crate::table;
use serde_json::Value;

table!(T, "techref.json");

fn re(name: &str) -> &'static Re { T.re(name) }
fn hit(name: &str, text: &str) -> bool { re(name).is_search(text) }

fn windows_strong(text: &str) -> bool {
    let strong = re("_WINDOWS_STRONG");
    let mut pos = 0;
    while let Some(c) = strong.search_from(text, pos) {
        let m = c.get(0).unwrap();
        let word = m.as_str();
        pos = if m.end() > m.start() { m.end() } else { m.end() + 1 };
        if word.contains('_') && !re("_STOP_CODE").is_full(word) {
            if pos > text.len() { break; }
            continue;
        }
        return true;
    }
    false
}

/// The repair topics a question is about, most urgent first. Empty for ordinary talk.
pub fn topics(question: &str) -> Vec<String> {
    let text = own_words(question);
    let text = text.as_str();
    if text.is_empty() {
        return vec![];
    }
    let pc = hit("_PC", text);
    let laptop = hit("_LAPTOP", text);
    let console = hit("_CONSOLE", text);
    let fault = hit("_FAULT", text);
    let mut found: Vec<&str> = Vec::new();
    let add = |n: &'static str, f: &mut Vec<&str>| if !f.contains(&n) { f.push(n) };
    if hit("_WET", text) && (pc || laptop || console || hit("_GADGET", text)) { add("liquid", &mut found); }
    if hit("_BOARD_STRONG", text) || (hit("_BOARD_WEAK", text) && hit("_BOARD_CONTEXT", text)) { add("board", &mut found); }
    if hit("_SHORT_HUNT", text) || (hit("_SHORT", text) && (pc || laptop || console || hit("_BOARD_CONTEXT", text))) { add("board", &mut found); }
    if hit("_SMOKE", text) && (pc || laptop || console || hit("_SMOKE_SOURCE", text) || hit("_GADGET", text)) { add("smoke", &mut found); }
    if hit("_NO_POST_STRONG", text) || (hit("_NO_POST_WEAK", text) && (pc || laptop)) { add("no_post", &mut found); }
    if hit("_PSU", text) { add("psu", &mut found); }
    if hit("_STORAGE_STRONG", text) || hit("_EXPO", text) { add("storage_ram", &mut found); }
    if hit("_HEAT_STRONG", text) || (hit("_HEAT_WEAK", text) && (pc || laptop || console)) { add("overheat", &mut found); }
    if windows_strong(text) || (hit("_WINDOWS_WEAK", text) && hit("_WINDOWS_CONTEXT", text)) { add("windows", &mut found); }
    if hit("_CONSOLE_STRONG", text) || ((laptop || console) && fault) { add("laptop_console", &mut found); }
    if hit("_LINUX_STRONG", text) || (hit("_LINUX_NAME", text) && hit("_LINUX_TASK", text)) { add("linux", &mut found); }
    if hit("_NETWORK", text) && (fault || pc || laptop || console || hit("_NETWORK_FAULT", text)) {
        add("network", &mut found);
        if !hit("_CONSOLE_STRONG", text) {
            found.retain(|n| *n != "laptop_console");
        }
    }
    let order = T.list("_ORDER");
    let mut ordered: Vec<String> = order.into_iter().filter(|n| found.contains(&n.as_str())).collect();
    if ordered.iter().any(|n| n == "liquid") {
        ordered.retain(|n| !["no_post", "laptop_console", "windows"].contains(&n.as_str()));
    }
    if ordered.is_empty() && fault && (pc || hit("_GADGET_REPAIR", text)) {
        ordered = vec!["general".into()];
    }
    if ordered.is_empty() && hit("_PC_HOWTO", text) {
        ordered = vec!["general".into()];
    }
    ordered
}

fn carries(line: &str) -> bool {
    let text = own_words(line);
    if text.is_empty() {
        return false;
    }
    if text.starts_with(T.s("GO_ON_START")) {
        return true;
    }
    let w = words(&text.to_lowercase());
    let limit = T.value("_CARRY_WORDS").as_u64().unwrap_or(14) as usize;
    if w.is_empty() || w.len() > limit || hit("_DONE", &text) {
        return false;
    }
    if w.len() <= 2 && ["yes", "yeah", "yep", "sure", "ok", "okay", "please", "continue"].contains(&w[0].as_str()) {
        return true;
    }
    hit("_CARRY", &text)
}

/// The topics for this turn, and whether they were carried over from the question before.
pub fn topics_for(question: &str, history: &[Value]) -> (Vec<String>, bool) {
    let own = topics(question);
    if !own.is_empty() {
        return (own, false);
    }
    if !carries(question) {
        return (vec![], false);
    }
    let earlier: Vec<String> = history.iter()
        .filter(|i| i.get("role").and_then(|r| r.as_str()) == Some("user"))
        .map(|i| i.get("content").and_then(|c| c.as_str()).unwrap_or("").to_string())
        .collect();
    let start = earlier.len().saturating_sub(3);
    for line in earlier[start..].iter().rev() {
        let found = topics(line);
        if !found.is_empty() {
            return (found, true);
        }
        if !carries(line) {
            break;
        }
    }
    (vec![], false)
}

pub fn is_technician(question: &str, history: &[Value]) -> bool { !topics_for(question, history).0.is_empty() }

/// The note that goes after the question. Empty for anything that is not a repair question.
pub fn technician_note(question: &str, history: &[Value], max_topics: usize) -> String {
    let (found, carried) = topics_for(question, history);
    if found.is_empty() {
        return String::new();
    }
    let chosen = &found[..found.len().min(max_topics.max(1))];
    let facts: Vec<String> = chosen.iter().map(|n| T.map_s("TOPICS", n).unwrap_or_default()).collect();
    format!("{}{}", T.s(if carried { "FOLLOW_UP" } else { "PREAMBLE" }), facts.join(" "))
}
