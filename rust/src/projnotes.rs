//! Project notes: what you want BabySitter to keep in mind for one project (the parts you
//! used, which pin does what, decisions made), so you don't explain them again. They belong
//! to the project you're working on (the same one citations go to), stay on this PC
//! encrypted like the rest of your lists, and join a question as background only when they
//! bear on it.

use crate::deskstore::{add_item, get, load_list, remove_item, Item};
use crate::pyre::rx;
use serde_json::json;

pub const FILE: &str = "project_notes.json";
const MAX_NOTE: usize = 600;

fn same(a: &str, b: &str) -> bool { a.trim().eq_ignore_ascii_case(b.trim()) }

/// Save a note to a project; the words are kept as said, up to 600 characters.
pub fn add(project: &str, text: &str) -> Item {
    let t: String = text.trim().trim_end_matches('.').chars().take(MAX_NOTE).collect();
    add_item(FILE, &[("project", json!(project)), ("text", json!(t))])
}

/// A project's notes, oldest first.
pub fn in_project(project: &str) -> Vec<Item> {
    load_list(FILE).into_iter().filter(|i| same(&get(i, "project"), project)).collect()
}

pub fn remove(id: &str) { remove_item(FILE, id); }

/// Remove the newest note in a project and return it.
pub fn remove_last(project: &str) -> Option<Item> {
    let last = in_project(project).into_iter().last()?;
    remove_item(FILE, &get(&last, "id"));
    Some(last)
}

/// Every project that has notes, with how many.
pub fn projects() -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = vec![];
    for i in load_list(FILE) {
        let p = get(&i, "project");
        match out.iter_mut().find(|(n, _)| same(n, &p)) { Some(e) => e.1 += 1, None => out.push((p, 1)) }
    }
    out
}

/// The notes as background for a question: all of them when the question is about the project
/// or its kind of work, otherwise only notes that share words with it. Limited to `limit` characters.
pub fn prompt_note(project: &str, question: &str, about_the_work: bool, limit: usize) -> String {
    let notes: Vec<String> = in_project(project).iter().map(|i| get(i, "text")).filter(|t| !t.trim().is_empty()).collect();
    if notes.is_empty() { return String::new(); }
    let asks_about = about_the_work || rx(r"\b(?:projects?|my (?:build|board|circuit|pcb|design|paper|essay|pedal|robot|amp))\b").is_search(&question.to_lowercase());
    let chosen: Vec<String> = if asks_about {
        // Newest first, so the latest decisions survive the limit.
        notes.iter().rev().cloned().collect()
    } else {
        // Notes are short ("Q2 is a BC549"), so one shared word that carries meaning is enough.
        const LIGHT: &[&str] = &["a", "an", "the", "is", "are", "was", "be", "to", "of", "and", "or", "in", "on", "for", "my",
            "your", "i", "you", "it", "that", "this", "what", "which", "do", "does", "did", "have", "has", "with", "from", "at",
            "how", "why", "use", "used", "using", "can", "should", "will", "me", "we", "there", "its", "it's", "any", "about"];
        let words = |t: &str| -> std::collections::HashSet<String> {
            crate::pyre::words(&t.to_lowercase()).into_iter().filter(|w| !LIGHT.contains(&w.as_str())).collect()
        };
        let q = words(question);
        let mut scored: Vec<(usize, String)> = notes.iter().map(|n| (words(n).intersection(&q).count(), n.clone())).filter(|(s, _)| *s > 0).collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        scored.into_iter().take(4).map(|(_, n)| n).collect()
    };
    let mut kept = vec![];
    let mut used = 0;
    for n in chosen {
        if used + n.len() > limit { break; }
        used += n.len() + 3;
        kept.push(n);
    }
    if kept.is_empty() { return String::new(); }
    format!("Notes the user keeps for their project \"{project}\" (true for their build; use them when they apply, don't read them out): {}", kept.join(" | "))
}

pub fn list_speech(project: &str, items: &[Item]) -> String {
    match items.len() {
        0 => format!("There are no notes for {project} yet. Say: project note, then what to keep."),
        1 => format!("One note for {project}: {}.", get(&items[0], "text")),
        n if n <= 3 => format!("{n} notes for {project}: {}.", items.iter().map(|i| get(i, "text")).collect::<Vec<_>>().join("; ")),
        n => format!("{n} notes for {project}. The newest: {}. They're all on the Desk page.", get(&items[n - 1], "text")),
    }
}

/// "project note: the LED is on pin 5", "what are my project notes", "delete the last project note".
pub fn command(phrase: &str) -> Option<crate::commands::QuickCommand> {
    use crate::commands::QuickCommand;
    let p = phrase.trim();
    let lower = p.to_lowercase();
    let lower = lower.trim_end_matches(['.', '!', '?']);
    if let Some(c) = rx(r"^(?:please )?(?:add (?:a |this )?(?:project note|note to (?:my|this|the) project|to (?:my|the) project notes)|(?:make a |save a |new )?project note|note (?:for|on) (?:my|this|the) project|remember for (?:my|this|the) project(?: that)?|for (?:my|this|the) project,? (?:remember|note)(?: that)?)[:,]?\s+(.+)$").search(lower) {
        // Keep the note's own capitals: cut the same length off the original line.
        let start = c.get(1)?.start();
        let original = p.get(start..).unwrap_or(c.get(1)?.as_str()).trim();
        let original = original.trim_end_matches(['.', '!', '?']);
        if original.split_whitespace().count() >= 2 {
            return Some(QuickCommand::new("pnote_add").detail(original));
        }
    }
    if rx(r"^(?:(?:what are|what're|read|list|show|show me|tell me|read me|go over)(?: me)? (?:my|the|this) project(?:'s)? notes|(?:my )?project notes|what(?:'s| is) in (?:my|the) project notes|what notes do i have(?: for (?:my|this|the) project)?)(?: please)?$").is_search(lower) {
        return Some(QuickCommand::new("pnote_list"));
    }
    if rx(r"^(?:(?:delete|remove|forget|scratch|drop) (?:the |my )?last project note|(?:delete|remove|forget) that project note)(?: please)?$").is_search(lower) {
        return Some(QuickCommand::new("pnote_undo"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        let k = |t: &str| command(t).map(|q| format!("{}|{}", q.kind, q.detail)).unwrap_or_else(|| "-".into());
        assert_eq!(k("project note: the status LED is on GPIO 5"), "pnote_add|the status LED is on GPIO 5");
        assert_eq!(k("Add a project note, I used a 2N7000 for the relay."), "pnote_add|I used a 2N7000 for the relay");
        assert_eq!(k("remember for this project that the board runs on 3.3V"), "pnote_add|the board runs on 3.3V");
        assert_eq!(k("note for my project: R5 is 4.7k"), "pnote_add|R5 is 4.7k");
        assert_eq!(k("what are my project notes"), "pnote_list|");
        assert_eq!(k("project notes"), "pnote_list|");
        assert_eq!(k("delete the last project note"), "pnote_undo|");
        for t in ["what's a good project for a beginner", "remember my locker code is 4412", "note that down", "project note"] {
            assert_eq!(k(t), "-", "{t}");
        }
    }

    #[test]
    fn notes_join_a_question_when_they_apply() {
        let _private = crate::testenv::private();
        let p = "Pedal test project";
        for i in in_project(p) { remove(&get(&i, "id")); }
        add(p, "The fuzz pedal runs on 9 V from a center-negative jack");
        add(p, "Q1 is a 2N3904, Q2 a BC549");
        let n = prompt_note(p, "which transistor did I use for Q2", false, 2000);
        assert!(n.contains("BC549") && n.starts_with("Notes the user keeps for their project"), "{n}");
        assert!(prompt_note(p, "how do I bias my project", false, 2000).contains("9 V"));
        assert_eq!(prompt_note(p, "what's the capital of France", false, 2000), "");
        assert!(prompt_note(p, "why does it hum", true, 2000).contains("center-negative"));
        assert_eq!(remove_last(p).map(|i| get(&i, "text")).as_deref(), Some("Q1 is a 2N3904, Q2 a BC549"));
        assert!(list_speech(p, &in_project(p)).starts_with("One note for Pedal test project"));
        for i in in_project(p) { remove(&get(&i, "id")); }
    }
}
