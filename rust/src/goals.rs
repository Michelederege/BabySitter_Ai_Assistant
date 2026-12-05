//! Goals you say out loud. The list stays on this PC, on the Board page.
//! A goal does not ring. A short follow-up only counts while that talk is open.

use crate::commands::{strip_lead, QuickCommand};
use crate::deskstore::Item;
use crate::pyre::{gs, rx, squash, strip_chars, words};
use crate::table;
use serde_json::Value;

table!(T, "goals.json");

fn val(item: &Item, key: &str) -> String {
    match item.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(Value::Bool(false)) => String::new(),
        Some(v) => v.to_string(),
    }
}

/// The goal itself, without a leading to, for, or of.
pub fn clean_goal(detail: &str) -> String {
    let mut text = strip_chars(&squash(detail), " .,").to_string();
    for lead in ["to ", "for ", "of "] {
        if text.to_lowercase().starts_with(lead) {
            text = text[lead.len()..].trim().to_string();
        }
    }
    strip_chars(&text, " .,").to_string()
}

fn phrase_of(text: &str) -> (String, String) {
    let original = strip_lead(text);
    (words(&original.to_lowercase()).join(" "), original)
}

const INDEX: &str = r"\d+|one|two|three|four|five|six|seven|eight|nine|ten|first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth";

/// A full goal sentence. Short follow-ups are handled by goal_followup.
pub fn match_goal(text: &str) -> Option<QuickCommand> {
    let (phrase, original) = phrase_of(text);
    if phrase.is_empty() {
        return None;
    }
    if T.has("_LIST", &phrase) {
        return Some(QuickCommand::new("goals"));
    }
    for label in T.list("_ADD") {
        if phrase == label {
            return Some(QuickCommand::new("goal_add"));
        }
        if phrase.starts_with(&format!("{label} ")) {
            return Some(QuickCommand::new("goal_add").detail(&clean_goal(&tail(&original, &label))));
        }
    }
    for label in T.list("_ACT") {
        let longer = phrase.starts_with(&format!("{label} "));
        if phrase != label && !longer {
            continue;
        }
        let detail = if longer { clean_goal(&tail(&original, &label)) } else { String::new() };
        let first = label.split(' ').next().unwrap_or("");
        let kind = if T.has("_DROP_WORDS", first) { "goal_drop" } else { "goal_done" };
        return Some(QuickCommand::new(kind).detail(&detail));
    }
    if let Some(c) = rx(r"(done with|i finished|finish|finished|complete|drop|remove|delete|mark) (?:the |my )?goal(?: (?:number )?(.+))?").fullmatch(&phrase) {
        let kind = if T.has("_DROP_WORDS", gs(&c, 1)) { "goal_drop" } else { "goal_done" };
        return Some(QuickCommand::new(kind).detail(&goal_target(gs(&c, 2))));
    }
    let placed = format!(r"(done with|i finished|finish|finished|complete|drop|remove|delete|mark) (?:the |my )?({INDEX}) goal(?: (?:as )?done)?");
    if let Some(c) = rx(&placed).fullmatch(&phrase) {
        let kind = if T.has("_DROP_WORDS", gs(&c, 1)) { "goal_drop" } else { "goal_done" };
        return Some(QuickCommand::new(kind).detail(gs(&c, 2)));
    }
    None
}

/// A short line while a goal talk is still open. None for anything else.
pub fn goal_followup(text: &str) -> Option<QuickCommand> {
    let (phrase, original) = phrase_of(text);
    if phrase.is_empty() {
        return None;
    }
    if ["say them again", "read them again", "say that list again"].contains(&phrase.as_str()) {
        return Some(QuickCommand::new("goals"));
    }
    if T.has("_FOLLOW_DONE", &phrase) {
        return Some(QuickCommand::new("goal_done").detail("last"));
    }
    if T.has("_FOLLOW_DROP", &phrase) {
        return Some(QuickCommand::new("goal_drop").detail("last"));
    }
    if let Some(c) = rx(r"(?:add another|another goal|another one)(?: to)?(?: (.+))?").fullmatch(&phrase) {
        let mut detail = String::new();
        if c.get(1).is_some() {
            let mut t = tail(&original, "add another");
            if t.is_empty() { t = tail(&original, "another goal"); }
            if t.is_empty() { t = tail(&original, "another one"); }
            detail = clean_goal(&t);
        }
        return Some(QuickCommand::new("goal_add").detail(&detail));
    }
    let number = T.s("_NUMBER");
    let pointed = rx(&format!(
        r"(?:(done with|finish|finished|complete|drop|remove|delete|mark)\s+)?{number}(?:\s+one|\s+goal)?(?:\s+(?:is\s+)?done)?"
    ))
    .fullmatch(&phrase)?;
    let token = gs(&pointed, 2);
    as_number(token)?;
    let verb = gs(&pointed, 1);
    if T.has("_DROP_WORDS", verb) {
        return Some(QuickCommand::new("goal_drop").detail(token));
    }
    if !verb.is_empty() || phrase.ends_with("done") {
        return Some(QuickCommand::new("goal_done").detail(token));
    }
    Some(QuickCommand::new("goal_show").detail(token))
}

fn is_done(item: &Item) -> bool { val(item, "done") == "yes" }
fn text_of(item: &Item) -> String { squash(&val(item, "text")) }
fn name_of(item: &Item) -> String { let t = text_of(item); if t.is_empty() { "Goal".into() } else { t } }

pub fn open_goals(items: &[Item]) -> Vec<Item> {
    items.iter().filter(|i| !is_done(i) && !val(i, "text").trim().is_empty()).cloned().collect()
}

pub fn goal_line(item: &Item) -> String {
    if is_done(item) { format!("Done. {}", name_of(item)) } else { name_of(item) }
}

/// The lines on the Board: shown text, id, and the words a pin keeps.
pub fn goal_rows(items: &[Item]) -> Vec<(String, String, String)> {
    let mut rows = Vec::new();
    let mut number = 0;
    for item in items {
        let text = name_of(item);
        let id = val(item, "id");
        if is_done(item) {
            rows.push((format!("Done. {text}"), id, text));
            continue;
        }
        number += 1;
        rows.push((format!("{number}. {text}"), id, text));
    }
    rows
}

pub fn goals_speech(items: &[Item]) -> String {
    let pending = open_goals(items);
    let finished = items.iter().filter(|i| is_done(i)).count();
    if pending.is_empty() && finished == 0 {
        return "You don't have a goal yet. Say add a goal, and what it is.".into();
    }
    if pending.is_empty() {
        return "Every goal is done.".into();
    }
    let names: Vec<String> = pending.iter().map(name_of).collect();
    match names.len() {
        1 => format!("Your goal: {}.", names[0]),
        2 => format!("Your goals: {}, and {}.", names[0], names[1]),
        n => {
            let numbered: Vec<String> = names.iter().enumerate().map(|(i, s)| format!("{}. {s}", i + 1)).collect();
            format!("You have {n} goals. {}.", numbered.join(". "))
        }
    }
}

pub fn goals_detail(items: &[Item]) -> String {
    if items.is_empty() {
        return "No goals yet.".into();
    }
    goal_rows(items).into_iter().map(|r| r.0).collect::<Vec<_>>().join("\n")
}

#[derive(Debug, Clone)]
pub struct GoalTurn {
    pub route: String,
    pub speech: String,
    pub detail: String,
    pub items: Vec<Item>,
    pub last_id: String,
    pub added_id: String,
}

fn capital(name: &str) -> String {
    let mut c = name.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
}

/// Apply one goal command to a copy of the list. Nothing is written to disk.
pub fn apply_spoken(items: &[Item], command: &QuickCommand, last_id: &str) -> GoalTurn {
    let mut stored: Vec<Item> = items.to_vec();
    let kind = command.kind.as_str();
    let mut last_id = last_id.to_string();
    let mut added_id = String::new();
    let speech;
    match kind {
        "goals" => {
            speech = goals_speech(&stored);
            let pending = open_goals(&stored);
            last_id = if pending.len() == 1 { val(&pending[0], "id") } else { String::new() };
        }
        "goal_show" => {
            let (found, reason) = resolve(&command.detail, &stored, &last_id, false);
            speech = match found {
                Some(i) => {
                    last_id = val(&stored[i], "id");
                    format!("That one is {}.", name_of(&stored[i]))
                }
                None => reason,
            };
        }
        "goal_add" => {
            let detail = clean_goal(&command.detail);
            if detail.is_empty() {
                speech = "Say the goal after add a goal. Nothing was saved.".into();
            } else if open_goals(&stored).iter().any(|i| val(i, "text").trim().to_lowercase() == detail.to_lowercase()) {
                speech = format!("That's already a goal. {detail}.");
                if let (Some(i), _) = resolve(&detail, &stored, "", false) {
                    last_id = val(&stored[i], "id");
                }
            } else {
                added_id = crate::timeutil::new_id(10);
                let mut item = Item::new();
                item.insert("id".into(), Value::String(added_id.clone()));
                item.insert("text".into(), Value::String(detail.clone()));
                item.insert("done".into(), Value::String(String::new()));
                stored.push(item);
                last_id = added_id.clone();
                speech = format!("Added the goal, {detail}. It is on the Board. Say undo in the next 10 seconds to remove it.");
            }
        }
        "goal_done" | "goal_drop" => {
            let (found, reason) = resolve(&command.detail, &stored, &last_id, true);
            speech = match found {
                None => reason,
                Some(i) => {
                    let name = name_of(&stored[i]);
                    last_id = val(&stored[i], "id");
                    if kind == "goal_drop" {
                        let id = last_id.clone();
                        stored.retain(|it| val(it, "id") != id);
                        last_id.clear();
                        format!("Dropped {name}.")
                    } else if is_done(&stored[i]) {
                        format!("{} is already done.", capital(&name))
                    } else {
                        stored[i].insert("done".into(), Value::String("yes".into()));
                        format!("{} is done. It stays on the Board.", capital(&name))
                    }
                }
            };
        }
        _ => speech = goals_speech(&stored),
    }
    let detail = goals_detail(&stored);
    GoalTurn { route: kind.into(), speech, detail, items: stored, last_id, added_id }
}

fn goal_target(detail: &str) -> String {
    let text = clean_goal(detail);
    let lowered = text.to_lowercase();
    if ["done", "as done", "complete", "completed"].contains(&lowered.as_str()) {
        return String::new();
    }
    let trimmed = rx(r"\s+(?:as\s+)?done$").sub(&lowered, "", 0).trim().to_string();
    if !trimmed.is_empty() && trimmed != lowered && as_number(&trimmed).is_some() {
        return trimmed;
    }
    text
}

/// The index in `items` the words point at, or a sentence saying why not.
fn resolve(detail: &str, items: &[Item], last_id: &str, include_done: bool) -> (Option<usize>, String) {
    let pending: Vec<usize> = (0..items.len()).filter(|&i| !is_done(&items[i]) && !val(&items[i], "text").trim().is_empty()).collect();
    let lowered = squash(detail).to_lowercase();
    let none_open = "You don't have an open goal.".to_string();
    if T.has("_LAST", &lowered) {
        if !last_id.is_empty() {
            let pool: Vec<usize> = if include_done { (0..items.len()).collect() } else { pending.clone() };
            if let Some(&i) = pool.iter().find(|&&i| val(&items[i], "id") == last_id) {
                return (Some(i), String::new());
            }
        }
        return match pending.len() {
            1 => (Some(pending[0]), String::new()),
            0 => (None, none_open),
            _ => (None, which(items, &pending)),
        };
    }
    if let Some(number) = as_number(&lowered) {
        if pending.is_empty() {
            return (None, none_open);
        }
        if number < 1 || number as usize > pending.len() {
            if pending.len() == 1 {
                return (None, format!("There is one goal, {}.", name_of(&items[pending[0]])));
            }
            return (None, format!("The list goes from 1 to {}.", pending.len()));
        }
        return (Some(pending[number as usize - 1]), String::new());
    }
    let mut ws: Vec<String> = words(&lowered)
        .into_iter()
        .filter(|w| !["the", "a", "my", "goal", "number", "to", "as"].contains(&w.as_str()))
        .collect();
    if !ws.is_empty() && ws.iter().all(|w| ["done", "complete", "completed"].contains(&w.as_str())) {
        ws.clear();
    }
    if ws.is_empty() {
        if pending.len() == 1 {
            return (Some(pending[0]), String::new());
        }
        return (None, if pending.is_empty() { none_open } else { which(items, &pending) });
    }
    let named = |pool: &[usize]| -> Vec<usize> {
        pool.iter().copied().filter(|&i| {
            let name = val(&items[i], "text").to_lowercase();
            ws.iter().all(|w| name.contains(w.as_str()))
        }).collect()
    };
    let mut hits = named(&pending);
    if hits.len() == 1 {
        return (Some(hits[0]), String::new());
    }
    if hits.is_empty() && include_done {
        let finished: Vec<usize> = (0..items.len()).filter(|&i| is_done(&items[i])).collect();
        hits = named(&finished);
        if hits.len() == 1 {
            return (Some(hits[0]), String::new());
        }
    }
    if hits.is_empty() {
        return (None, "I don't see that goal.".into());
    }
    (None, which(items, &hits))
}

fn which(items: &[Item], pool: &[usize]) -> String {
    let names: Vec<String> = pool.iter().enumerate().map(|(n, &i)| format!("{}. {}", n + 1, name_of(&items[i]))).collect();
    format!("Which one? {}", names.join(" "))
}

fn as_number(text: &str) -> Option<i64> {
    let mut token = squash(&text.to_lowercase());
    token = rx(r"^(?:the|goal|number)\s+").sub(&token, "", 0);
    token = rx(r"^(?:the|goal|number)\s+").sub(&token, "", 0);
    token = rx(r"\s+(?:one|goal)$").sub(&token, "", 0);
    if crate::pyre::is_digits(&token) {
        return token.parse().ok();
    }
    T.map_i("_ORDINALS", &token)
}

/// The words after a label, matched word by word.
fn tail(original: &str, label: &str) -> String {
    let ws: Vec<&str> = original
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .collect();
    let lowered: Vec<String> = ws.iter().map(|w| w.to_lowercase()).collect();
    let label_words: Vec<&str> = label.split_whitespace().collect();
    if lowered.len() < label_words.len() {
        return String::new();
    }
    for start in 0..=lowered.len() - label_words.len() {
        if lowered[start..start + label_words.len()].iter().zip(&label_words).all(|(a, b)| a == b) {
            return ws[start + label_words.len()..].join(" ");
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn goal_talk() {
        let add = match_goal("add a goal to finish my essay").unwrap();
        assert_eq!((add.kind.as_str(), add.detail.as_str()), ("goal_add", "finish my essay"));
        let turn = apply_spoken(&[], &add, "");
        assert_eq!(turn.items.len(), 1);
        let done = goal_followup("done with that").unwrap();
        let turn = apply_spoken(&turn.items, &done, &turn.last_id);
        assert!(turn.speech.starts_with("Finish my essay is done"));
        assert_eq!(match_goal("what are my goals").unwrap().kind, "goals");
    }
}
