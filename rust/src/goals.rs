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
    // More ways to start a goal, beyond the list from the Python app.
    let extra_add = ["add a new goal to", "add a new goal", "create a goal to", "create a new goal", "create a goal", "make a goal to", "make a new goal",
        "make a goal", "my new goal is to", "my new goal is", "i have a new goal", "start a goal to", "new goal is to",
        // Found by the accuracy test (2026-12-07): these reached neither a command nor the AI's command step.
        "i want to set a goal of", "i want to set a goal to", "i want to add a goal to", "set a goal of", "make it a goal to", "make it my goal to"];
    for label in T.list("_ADD").into_iter().chain(extra_add.iter().map(|s| s.to_string())) {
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
    // More everyday ways of saying a goal is finished, and asking for the tally.
    let finished = r"(?:i (?:just )?(?:finished|completed|did)|i'?ve (?:just )?(?:finished|completed|done)|i'?m done with|i am done with|completed|(?:check|cross|tick|mark) off)";
    if rx(r"how many goals (?:have i|did i|i'?ve|have i got|are|have been)(?: (?:completed|complete|finished|finish|done|do|got done|ticked off))?(?: so far)?(?: now)?|(?:what'?s |what is )?my goal (?:count|tally|score|total)|goals completed|how many goals (?:are )?done").fullmatch(&phrase).is_some() {
        return Some(QuickCommand::new("goal_count"));
    }
    if let Some(c) = rx(&format!(r"(?:goal (?:number )?({INDEX})|(?:the |my )?({INDEX}) goal) is (?:done|finished|complete|completed)")).fullmatch(&phrase) {
        let n = if gs(&c, 1).is_empty() { gs(&c, 2) } else { gs(&c, 1) };
        return Some(QuickCommand::new("goal_done").detail(n));
    }
    if let Some(c) = rx(&format!(r"{finished} (?:the |my )?(?:goal (?:number )?({INDEX})|({INDEX}) goal)")).fullmatch(&phrase) {
        let n = if gs(&c, 1).is_empty() { gs(&c, 2) } else { gs(&c, 1) };
        return Some(QuickCommand::new("goal_done").detail(n));
    }
    if let Some(c) = rx(&format!(r"(?:get rid of|take off|cancel|forget) (?:the |my )?(?:goal (?:number )?({INDEX})|({INDEX}) goal)")).fullmatch(&phrase) {
        let n = if gs(&c, 1).is_empty() { gs(&c, 2) } else { gs(&c, 1) };
        return Some(QuickCommand::new("goal_drop").detail(n));
    }
    // "I finished the bracket": only when those words name exactly one open goal, so ordinary talk isn't caught.
    if let Some(c) = rx(&format!(r"{finished} (.+)")).fullmatch(&phrase) {
        let words = clean_goal(gs(&c, 1));
        let items = crate::deskstore::load_list("goals.json");
        if !words.is_empty() && !open_goals(&items).is_empty() {
            if let (Some(_), _) = resolve(&words, &items, "", false) {
                if words.split_whitespace().any(|w| w.len() > 3) {
                    return Some(QuickCommand::new("goal_done").detail(&words));
                }
            }
        }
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

/// The running count of finished goals. It only goes up: removing a goal later doesn't take one off.
const COUNT_FILE: &str = "goal_count.json";

pub fn completed_count() -> i64 {
    let path = crate::paths::data_dir().join(COUNT_FILE);
    // Patiently: a held file read as 0 and the next goal set the tally back to 1.
    crate::paths::read_text_patiently(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("completed").and_then(|n| n.as_i64()))
        .unwrap_or(0)
        .max(0)
}

pub fn set_completed_count(n: i64) -> i64 {
    let n = n.max(0);
    let path = crate::paths::data_dir().join(COUNT_FILE);
    let _ = crate::paths::write_text_safely(&path, &format!("{}\n", serde_json::json!({ "completed": n })));
    n
}

/// One more goal finished: the new total.
pub fn add_completed() -> i64 { set_completed_count(completed_count() + 1) }

/// A cheer for the count just reached, said after "is done".
pub fn cheer(total: i64) -> String {
    match total {
        1 => "That's your first goal completed. Nice start!".into(),
        t if t % 10 == 0 => format!("That's {t} goals completed. Huge milestone, keep it going!"),
        t if t % 5 == 0 => format!("That's {t} goals completed. You're on a roll!"),
        t => match t % 3 {
            0 => format!("That's goal number {t} completed. Nice work!"),
            1 => format!("That's your {} goal done. Keep it up!", ordinal(t)),
            _ => format!("{t} goals completed now. Great job!"),
        },
    }
}

fn ordinal(n: i64) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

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
    /// A goal went from open to done in this turn (the completed count goes up).
    pub newly_done: bool,
}

pub fn capital(name: &str) -> String {
    let mut c = name.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
}

/// Apply one goal command to a copy of the list. Nothing is written to disk.
pub fn apply_spoken(items: &[Item], command: &QuickCommand, last_id: &str) -> GoalTurn {
    let mut stored: Vec<Item> = items.to_vec();
    let kind = command.kind.as_str();
    let mut last_id = last_id.to_string();
    let mut added_id = String::new();
    let mut newly_done = false;
    let speech;
    match kind {
        "goals" => {
            speech = goals_speech(&stored);
            let pending = open_goals(&stored);
            last_id = if pending.len() == 1 { val(&pending[0], "id") } else { String::new() };
        }
        "goal_count" => {
            let total = completed_count();
            let open = open_goals(&stored).len();
            let left = match open {
                0 => String::new(),
                1 => " One goal is still open.".into(),
                n => format!(" {n} goals are still open."),
            };
            speech = match total {
                0 => format!("You haven't finished a goal yet. You've got this!{left}"),
                1 => format!("You've completed 1 goal so far. Keep it up!{left}"),
                t => format!("You've completed {t} goals so far. Keep it up!{left}"),
            };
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
            let detail = capital(&clean_goal(&command.detail));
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
                speech = format!("Alright, I added the goal: {detail}.");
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
                        format!("Alright, I removed the goal: {name}.")
                    } else if is_done(&stored[i]) {
                        format!("{} is already done.", capital(&name))
                    } else {
                        stored[i].insert("done".into(), Value::String("yes".into()));
                        newly_done = true;
                        format!("Alright, {} is done.", capital(&name))
                    }
                }
            };
        }
        _ => speech = goals_speech(&stored),
    }
    let detail = goals_detail(&stored);
    GoalTurn { route: kind.into(), speech, detail, items: stored, last_id, added_id, newly_done }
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
        assert!(turn.speech.starts_with("Alright, Finish my essay is done"));
        assert_eq!(match_goal("what are my goals").unwrap().kind, "goals");
    }
}
