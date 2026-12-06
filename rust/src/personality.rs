//! Ratings that adjust the tone on the next launch of the AI, and the persona (nickname). Port of personality.py.

use crate::paths::data_dir;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const RATINGS: [&str; 5] = ["shorter", "longer", "warmer", "cooler", "just right"];

fn clause(name: &str) -> &'static str {
    match name {
        "shorter" => "Prefer shorter answers than you otherwise would.",
        "longer" => "You may use the full two or three sentences.",
        "warmer" => "Sound a little warmer.",
        "cooler" => "Sound a little cooler and more direct.",
        "just right" => "Keep the current length and tone.",
        _ => "",
    }
}

pub fn load_counts() -> BTreeMap<String, i64> {
    let mut counts: BTreeMap<String, i64> = RATINGS.iter().map(|r| (r.to_string(), 0)).collect();
    let raw = crate::paths::read_json(&data_dir().join("ratings.json"));
    if let Some(Value::Object(map)) = raw {
        for name in RATINGS {
            let v = match map.get(name) {
                Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
                Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
                _ => 0,
            };
            counts.insert(name.into(), v.max(0));
        }
    }
    counts
}

pub fn record(label: &str) -> Result<BTreeMap<String, i64>, String> {
    let name = label.trim().to_lowercase();
    if !RATINGS.contains(&name.as_str()) {
        return Err(format!("Unknown rating '{label}'."));
    }
    let mut counts = load_counts();
    *counts.entry(name).or_insert(0) += 1;
    let mut obj = serde_json::Map::new();
    for r in RATINGS {
        obj.insert(r.into(), json!(counts[r]));
    }
    crate::paths::write_json(&data_dir().join("ratings.json"), &Value::Object(obj)).map_err(|e| e.to_string())?;
    Ok(counts)
}

pub fn clause_from_counts(counts: &BTreeMap<String, i64>) -> String {
    let mut best = "";
    let mut best_count = 0;
    for name in RATINGS {
        let c = *counts.get(name).unwrap_or(&0);
        if c > best_count {
            best = name;
            best_count = c;
        }
    }
    clause(best).to_string()
}

/// The sentences to add when the AI turns on: the rating, then the persona.
pub fn session_clause() -> String {
    [clause_from_counts(&load_counts()), persona_clause()].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

const EDITH: &str = "Your name is EDITH. Talk like a sharp, relaxed friend: casual and warm, with a dry, understated wit, but always in correct, complete grammar. Use contractions like it's, you'll and that's. Vary your sentence length so you sound natural, not clipped. Lead with the answer, then one useful detail. When you confirm something, keep it easy, such as Done, or Got it. No slang you would not say out loud, no filler like um, and no exclamation marks.";
const PERSONA_LIMITS: &str = " The name changes only how you speak. You still cannot send mail, change a calendar, \
press play, flip a switch, or invent a source.";

pub fn clean_persona_name(name: &str) -> Result<String, String> {
    let filtered: String = name.chars().map(|c| if c.is_alphabetic() || " '-".contains(c) { c } else { ' ' }).collect();
    let w: Vec<&str> = filtered.split_whitespace().collect();
    if !(1..=2).contains(&w.len()) || w.join(" ").chars().count() > 24 {
        return Err("Use a short name, one or two words.".into());
    }
    Ok(w.iter().map(|x| crate::pyre::capitalize(x)).collect::<Vec<_>>().join(" "))
}

pub fn persona_sentence(name: &str) -> Result<String, String> {
    let shown = clean_persona_name(name)?;
    if shown.to_lowercase() == "edith" {
        return Ok(format!("{EDITH}{PERSONA_LIMITS}"));
    }
    Ok(format!("Your name is {shown}. Answer to that name and keep your usual manner.{PERSONA_LIMITS}"))
}

fn persona_path() -> std::path::PathBuf { data_dir().join("persona.json") }

/// Save the persona. Returns its name as it will be shown.
pub fn save_persona(name: &str) -> Result<String, String> {
    let shown = clean_persona_name(name)?;
    crate::paths::write_json(&persona_path(), &json!({"name": shown})).map_err(|e| e.to_string())?;
    Ok(if shown.to_lowercase() == "edith" { "EDITH".into() } else { shown })
}

pub fn clear_persona() { let _ = std::fs::remove_file(persona_path()); }

pub fn persona_name() -> String {
    match crate::paths::read_json(&persona_path()) {
        Some(Value::Object(m)) => {
            let raw = match m.get("name") { Some(Value::String(s)) => s.clone(), Some(Value::Null) | None => String::new(), Some(v) => v.to_string() };
            clean_persona_name(&raw).unwrap_or_default()
        }
        _ => String::new(),
    }
}

pub fn persona_clause() -> String {
    let name = persona_name();
    if name.is_empty() { String::new() } else { persona_sentence(&name).unwrap_or_default() }
}
