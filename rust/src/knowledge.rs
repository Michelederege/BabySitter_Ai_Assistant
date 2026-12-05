//! Checked safety facts and notes added to a question before the model sees it. Port of knowledge.py.

use crate::pyre::rx;
use crate::table;

table!(T, "knowledge.json");

pub fn safety_facts(question: &str) -> Vec<String> {
    let mut found = Vec::new();
    let numbers = {
        let re = rx(r"\d+");
        let mut n = 0;
        let mut pos = 0;
        while let Some(c) = re.search_from(question, pos) { n += 1; pos = c.get(0).unwrap().end(); }
        n
    };
    if T.re("_764").is_search(question) && !T.re("_MATH").is_search(question) && numbers <= 1 {
        found.push(T.s("FACT_764").to_string());
    }
    if T.re("_SEXTORTION").is_search(question) {
        found.push(T.s("FACT_SEXTORTION").to_string());
    }
    found
}

pub fn reference_note(question: &str) -> String {
    let facts = safety_facts(question);
    if facts.is_empty() {
        return String::new();
    }
    format!("Checked facts for this question. Answer as plain information first: what it is and how it works, \
then how to stay safe. Do not assume the person asking is a victim. Facts: {}", facts.join(" "))
}

/// Only what the person said, without the text the window wraps around it.
pub fn own_words(question: &str) -> String {
    let mut text = question.to_string();
    let marker = "My question about that screen:";
    if let Some(i) = text.find(marker) {
        text = text[i + marker.len()..].to_string();
    }
    let strangers = "\nThe lines below were written by strangers";
    if let Some(i) = text.find(strangers) {
        text = text[..i].to_string();
    }
    text = rx(r"^you were interrupted[^\n]*\n").sub(text.trim_start(), "", 0);
    if let Some(i) = text.find(" (Do the task fully and correctly first") {
        text.truncate(i);
    }
    text.trim().to_string()
}

pub fn is_recent_question(question: &str, year: i32) -> bool {
    let text = own_words(question);
    if T.re("_RECENT_WORDS").is_search(&text) {
        return true;
    }
    let re = rx(r"\b(20\d\d)\b");
    let mut pos = 0;
    while let Some(c) = re.search_from(&text, pos) {
        let m = c.get(1).unwrap();
        if m.as_str().parse::<i32>().unwrap_or(0) >= year - 1 {
            return true;
        }
        pos = c.get(0).unwrap().end();
    }
    false
}

pub fn recent_note(question: &str, today: &str, year: i32) -> String {
    if !is_recent_question(question, year) {
        return String::new();
    }
    format!("Recent-events note. Today is {today}. Your memory stops at your training date, well before today, so \
anything after that you do not know. If the answer may have changed or happened since, say what you knew \
as of your training and that it may be out of date, and that he can say look up, then the question, to \
check. Never say something has not happened yet just because you do not remember it. Do not read this \
note out.")
}

pub fn wants_fact_check(question: &str) -> bool { T.re("_FACT_CHECK").is_search(&own_words(question)) }

pub fn fact_check_note(question: &str) -> String {
    if wants_fact_check(question) { T.s("FACT_CHECK_NOTE").to_string() } else { String::new() }
}
