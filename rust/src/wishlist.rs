//! Requests BabySitter could not do yet, kept so they can be built later.
//! Only the words of the request are kept, on this PC, with the day it was asked.

use crate::deskstore::Item;
use crate::pyre::{gs, rxi, squash, strip_chars, words};
use crate::table;
use serde_json::Value;

table!(T, "wishlist.json");

pub const FILE: &str = "requests.json";

pub fn sheet_header() -> &'static str { T.s("SHEET_HEADER") }

/// A line asking BabySitter to do something, not a question about the world.
pub fn looks_like_request(line: &str) -> bool {
    let text = squash(line);
    if text.is_empty() || (text.ends_with('?') && !rxi(r"^(?:can|could|would|will) you\b").is_match(&text)) {
        return false;
    }
    T.re("_REQUEST_START").is_match(&text)
}

pub fn reply_says_cannot(reply: &str) -> bool { T.re("_CANNOT").is_search(reply) }

/// The request in "I wish you could …" or "add to my requests: …", or "".
pub fn explicit_request(line: &str) -> String {
    let text = squash(line);
    let text = text.trim_end_matches(['.', '!']);
    match T.re("_EXPLICIT").match_(text) {
        Some(c) => strip_chars(gs(&c, 1), " .,:").to_string(),
        None => String::new(),
    }
}

fn times(item: &Item) -> i64 {
    let n = match item.get("times") {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(1),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(1),
        _ => 1,
    };
    n.max(1)
}

fn text(item: &Item) -> String {
    match item.get("text") { Some(Value::String(s)) => squash(s), _ => String::new() }
}

fn key(t: &str) -> String { words(&t.to_lowercase()).join(" ") }

/// The list with the request added. False when the same words were already there.
pub fn add(mut items: Vec<Item>, request: &str, today: chrono::NaiveDate) -> (Vec<Item>, bool) {
    let w: String = squash(request).chars().take(300).collect();
    if w.is_empty() {
        return (items, false);
    }
    let k = key(&w);
    for item in items.iter_mut() {
        if key(&text(item)) == k {
            let n = times(item) + 1;
            item.insert("times".into(), Value::from(n));
            return (items, false);
        }
    }
    let mut item = Item::new();
    item.insert("id".into(), Value::String(crate::timeutil::new_id(10)));
    item.insert("text".into(), Value::String(w));
    item.insert("asked".into(), Value::String(today.format("%Y-%m-%d").to_string()));
    item.insert("times".into(), Value::from(1));
    items.push(item);
    (items, true)
}

/// Remove the request at its shown number (1 is the first).
pub fn remove_number(mut items: Vec<Item>, number: i64) -> (Vec<Item>, Option<Item>) {
    if number < 1 || number as usize > items.len() {
        return (items, None);
    }
    let gone = items.remove(number as usize - 1);
    (items, Some(gone))
}

/// Split into (still wanted, built since). can_do says whether a command handles it now.
pub fn now_possible(items: Vec<Item>, can_do: impl Fn(&str) -> bool) -> (Vec<Item>, Vec<Item>) {
    let (mut kept, mut built) = (Vec::new(), Vec::new());
    for item in items {
        let t = text(&item);
        if !t.is_empty() && can_do(&t) { built.push(item) } else { kept.push(item) }
    }
    (kept, built)
}

pub fn sheet_lines(items: &[Item]) -> Vec<String> {
    let mut lines = vec![sheet_header().to_string(), String::new()];
    if items.is_empty() {
        lines.push("Nothing saved yet. When I can't do something you ask, it's added here.".into());
        return lines;
    }
    for (i, item) in items.iter().enumerate() {
        let n = times(item);
        let asked = if n > 1 { format!(" ({n} times)") } else { String::new() };
        let t = text(item);
        let when = match item.get("asked") { Some(Value::String(s)) if !s.is_empty() => s.clone(), _ => "some time ago".into() };
        lines.push(format!("{}. {} — asked {when}{asked}", i + 1, if t.is_empty() { "(empty)".into() } else { t }));
    }
    lines
}

pub fn spoken_list(items: &[Item]) -> String {
    if items.is_empty() {
        return "Your requests list is empty.".into();
    }
    let first: Vec<String> = items.iter().take(3).map(|i| { let t = text(i); if t.is_empty() { "(empty)".into() } else { t } }).collect();
    if items.len() == 1 {
        return format!("You have one request saved: {}.", first[0]);
    }
    format!("You have {} requests saved. The first ones: {}.", items.len(), first.join("; "))
}
