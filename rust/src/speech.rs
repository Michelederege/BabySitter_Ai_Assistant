//! Turn a reply into something that can be spoken. A port of plugins/voice/speech.py.
//! The screen keeps the full answer; the voice gets short, plain sentences.

use crate::pyre::{gs, rx, rxi, words};
use crate::table;

table!(T, "plugins_voice_speech.json");

fn chars(s: &str) -> Vec<char> { s.chars().collect() }
fn ccount(s: &str) -> usize { s.chars().count() }
fn cslice(c: &[char], a: usize, b: usize) -> String { c[a.min(c.len())..b.min(c.len())].iter().collect() }
fn letters(text: &str) -> Vec<String> {
    // re.findall(r"[a-z']+", text.lower())
    let lowered = text.to_lowercase();
    lowered.split(|c: char| !(c.is_ascii_lowercase() || c == '\'')).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Drop hidden thinking before anything is spoken or shown.
pub fn strip_thinking(text: &str) -> String {
    let cleaned = rx(r"(?is)<think>.*?</think>").sub(text, " ", 0);
    rx(r"(?is)<think>.*").sub(&cleaned, " ", 0)
}

/// Drop markdown, code fences, and thinking. The words stay.
pub fn plain_speech(text: &str) -> String {
    let text = strip_thinking(text);
    let mut kept: Vec<String> = Vec::new();
    let mut skipping = false;
    for line in text.lines() {
        if line.trim().starts_with("```") {
            skipping = !skipping;
            continue;
        }
        if skipping {
            continue;
        }
        let cleaned = rx(r"[*_#`>|]+").sub(line, "", 0);
        let cleaned = rx(r"\[(.*?)\]\([^)]*\)").sub(&cleaned, r"\1", 0);
        let cleaned = cleaned.trim();
        if !cleaned.is_empty() {
            kept.push(cleaned.to_string());
        }
    }
    rx(r"\s+").sub(&kept.join(" "), " ", 0).trim().to_string()
}

pub fn for_speech(text: &str) -> String { plain_speech(text).chars().take(400).collect() }

const ABBREV: &[&str] = &["mr", "mrs", "ms", "dr", "st", "jr", "sr", "vs", "etc", "prof", "inc", "ltd"];

fn at_sentence_end(spoken: &[char], index: usize) -> bool {
    let ch = spoken[index];
    if !".!?".contains(ch) {
        return false;
    }
    if index + 1 < spoken.len() && spoken[index + 1] != ' ' {
        return false;
    }
    if ch != '.' {
        return true;
    }
    let mut start = index;
    while start > 0 && spoken[start - 1].is_alphabetic() {
        start -= 1;
    }
    !ABBREV.contains(&cslice(spoken, start, index).to_lowercase().as_str())
}

pub fn first_sentence(text: &str) -> String {
    let spoken = plain_speech(text);
    if spoken.is_empty() {
        return String::new();
    }
    let c = chars(&spoken);
    for i in 0..c.len() {
        if at_sentence_end(&c, i) {
            return cslice(&c, 0, i + 1);
        }
    }
    if !".!?".contains(*c.last().unwrap()) {
        return format!("{spoken}.");
    }
    spoken
}

/// What the next turn should still know. The voice keeps the short version.
pub fn remembered_reply(reply: &str, limit: usize) -> String {
    let text = strip_thinking(reply);
    let text = text.replace("```", " ");
    let text = rx(r"[*_#>]+").sub(&text, "", 0);
    let text = rx(r"\s+").sub(&text, " ", 0).trim().to_string();
    if ccount(&text) <= limit {
        return text;
    }
    let head: String = text.chars().take(limit).collect();
    let cut = match head.rfind(' ') { Some(i) => head[..i].to_string(), None => head.clone() };
    let cut = cut.trim_end_matches(['.', ',', ';', ':']).to_string();
    let base = if cut.is_empty() { head } else { cut };
    format!("{}.", base.trim_end())
}

/// A piece that is ready to say. None while the opening is still unfinished.
pub fn closed_lead(text: &str) -> Option<String> {
    let (lead, rest) = lead_and_rest(text);
    if !lead.is_empty() && !rest.is_empty() {
        return Some(lead);
    }
    let spoken = plain_speech(text);
    let cut = spoken.rfind(',')?;
    if cut < 1 || cut >= spoken.len() - 1 {
        return None;
    }
    let mut chunk = spoken[..cut].trim().to_string();
    if chunk.split_whitespace().count() < 8 {
        return None;
    }
    if !chunk.ends_with(['.', '!', '?']) {
        chunk.push('.');
    }
    Some(chunk)
}

fn bare_of(lead: &str) -> String {
    if lead.ends_with(['.', '!', '?']) { lead[..lead.len() - 1].trim_end().to_string() } else { lead.to_string() }
}

/// The sentences still waiting after the opening line was already sent to the voice.
pub fn rest_after_lead(lead: &str, spoken: &str) -> String {
    let bare = bare_of(lead);
    if !bare.is_empty() && spoken.starts_with(&bare) {
        return spoken[bare.len()..].trim_start_matches([' ', '\t', ',', '.', ';', ':', '!', '?']).to_string();
    }
    let wanted = words(&bare.to_lowercase());
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut pos = 0;
    let re = rx(r"[A-Za-z0-9']+");
    while let Some(c) = re.search_from(spoken, pos) {
        let m = c.get(0).unwrap();
        found.push((m.start(), m.end()));
        pos = m.end();
    }
    if !wanted.is_empty() && found.len() >= wanted.len()
        && found[..wanted.len()].iter().zip(&wanted).all(|(s, w)| spoken[s.0..s.1].to_lowercase() == *w)
    {
        return spoken[found[wanted.len() - 1].1..].trim_start_matches([' ', '\t', ',', '.', ';', ':', '!', '?']).to_string();
    }
    String::new()
}

/// The first sentence, then everything else that can be read later.
pub fn lead_and_rest(text: &str) -> (String, String) {
    let spoken = plain_speech(text);
    let lead = first_sentence(&spoken);
    if lead.is_empty() {
        return (String::new(), String::new());
    }
    let rest = spoken.get(lead.len()..).unwrap_or("").trim().to_string();
    (lead, rest)
}

const EXPLICIT_YES: &[&str] = &["yes", "yeah", "yep", "yup", "yea", "ya", "sure", "please", "absolutely", "definitely", "certainly"];
const YES: &[&str] = &["yes", "yeah", "yep", "yup", "yea", "ya", "sure", "please", "ok", "okay", "absolutely", "definitely", "certainly", "alright"];
const NO: &[&str] = &["no", "nope", "nah", "naw"];
const SHORT_ANSWER: usize = 4;

/// True for a closing line such as "okay, thank you", "cool, got it" or "perfect, thanks".
pub fn is_thanks(text: &str) -> bool {
    let w = letters(text);
    if w.is_empty() || w.len() > 6 || w.iter().any(|x| EXPLICIT_YES.contains(&x.as_str())) {
        return false;
    }
    w.iter().all(|x| T.has("_THANKS_WORDS", x)) && w.iter().any(|x| T.has("_THANKS_MARKS", x))
}

/// The words still unread after the part that was already spoken.
pub fn remainder_after(spoken_lead: &str, reply: &str) -> String {
    let plain = plain_speech(reply);
    let lead = spoken_lead.trim();
    if !lead.is_empty() {
        let bare = bare_of(lead);
        if !bare.is_empty() && plain.starts_with(&bare) {
            return plain[bare.len()..].trim_start_matches([' ', '\t', '.', ',', '!', '?', ';', ':']).trim().to_string();
        }
    }
    lead_and_rest(reply).1
}

pub fn is_resume(text: &str) -> bool {
    ["carry on", "what were you saying", "keep going", "continue", "go on"].contains(&letters(text).join(" ").as_str())
}

/// What the model is told after a cut-off. Only the words already spoken.
pub fn interrupt_note(heard: &str) -> String {
    let spoken = heard.trim();
    if spoken.is_empty() { "you were interrupted before you spoke.".into() } else { format!("you were interrupted after: {spoken}") }
}

/// Yes or no to "do you want to know more?" Anything else is a new question.
pub fn more_answer(text: &str) -> Option<&'static str> {
    let w = letters(text);
    if w.is_empty() {
        return None;
    }
    let phrase = w.join(" ");
    let short = w.len() <= SHORT_ANSWER;
    if T.has("_NO_PHRASES", &phrase) || (NO.contains(&w[0].as_str()) && short) || is_thanks(text) {
        return Some("no");
    }
    if T.has("_YES_PHRASES", &phrase) || (YES.contains(&w[0].as_str()) && short) {
        return Some("yes");
    }
    None
}

pub fn sentences(text: &str) -> Vec<String> {
    let spoken = plain_speech(text);
    if spoken.is_empty() {
        return vec![];
    }
    split_sentences(&spoken)
}

fn split_sentences(spoken: &str) -> Vec<String> {
    let c = chars(spoken);
    let mut found = Vec::new();
    let mut start = 0;
    for i in 0..c.len() {
        if at_sentence_end(&c, i) || (".!?".contains(c[i]) && i + 1 == c.len()) {
            let piece = cslice(&c, start, i + 1).trim().to_string();
            if !piece.is_empty() {
                found.push(piece);
            }
            start = i + 1;
        }
    }
    let tail = cslice(&c, start, c.len()).trim().to_string();
    if !tail.is_empty() {
        found.push(tail);
    }
    found
}

/// The part of a reply that was not already shown as the spoken line.
pub fn unread_detail(spoken: &str, reply: &str) -> String {
    let raw = strip_thinking(reply).trim().to_string();
    let lead = plain_speech(spoken);
    if raw.is_empty() || lead.is_empty() {
        return raw;
    }
    let (body, fences) = split_fences(&raw);
    let body_plain = plain_speech(&body);
    let body_rest = if body_plain.starts_with(&lead) {
        body_plain[lead.len()..].trim().to_string()
    } else {
        remainder_after(&lead, &body)
    };
    let mut parts: Vec<String> = Vec::new();
    if !body_rest.is_empty() {
        parts.push(body_rest);
    }
    parts.extend(fences.into_iter().filter(|f| !f.is_empty()));
    parts.join("\n\n").trim().to_string()
}

fn split_fences(text: &str) -> (String, Vec<String>) {
    let re = rx(r"(?s)```.*?```");
    let mut fences = Vec::new();
    let mut pos = 0;
    while let Some(c) = re.search_from(text, pos) {
        let m = c.get(0).unwrap();
        let f = m.as_str().trim().to_string();
        if !f.is_empty() {
            fences.push(f);
        }
        pos = m.end();
    }
    (re.sub(text, " ", 0), fences)
}

/// Two or three sentences to say, and the rest for the screen.
pub fn voice_and_rest(text: &str, detailed: bool) -> (String, String) {
    if detailed {
        return detailed_voice_and_rest(text);
    }
    let parts = sentences(text);
    if parts.is_empty() {
        return (String::new(), String::new());
    }
    if belongs_on_a_card(text) {
        return (spell_codes(&parts[0]), String::new());
    }
    let spoken = parts[..parts.len().min(3)].join(" ");
    let rest = if parts.len() > 3 { parts[3..].join(" ").trim().to_string() } else { String::new() };
    (spell_codes(&spoken), rest)
}

/// Read error codes and KB numbers one character at a time.
pub fn spell_codes(text: &str) -> String {
    let spell = |c: &fancy_regex::Captures| gs(c, 0).chars().map(String::from).collect::<Vec<_>>().join(" ");
    let spoken = rxi(r"\bKB\d+\b").sub_fn(text, 0, spell);
    rx(r"\b0x[0-9A-Fa-f]+\b").sub_fn(&spoken, 0, spell)
}

fn belongs_on_a_card(text: &str) -> bool {
    if text.contains("```") {
        return true;
    }
    text.lines().filter(|l| rx(r"\s*(?:[-*]|\d+[.)])\s+\S").is_match(l)).count() > 3
}

const FOLLOWUP_DONE: &[&str] = &[
    "thanks thats all", "thanks that's all", "thats all", "that's all", "never mind", "nevermind",
    "that's it", "thats it", "nothing else", "no that's all", "no thats all", "i'm good", "im good",
    "all good", "we're done", "were done", "i'm done", "im done", "that'll be all", "thatll be all",
    "i'm all set", "im all set", "all set",
];

/// A hands-free follow-up. Some("") means they are done. None means ignore it.
pub fn followup_phrase(text: &str) -> Option<String> {
    let w = letters(text);
    if w.is_empty() {
        return None;
    }
    let phrase = w.join(" ");
    if FOLLOWUP_DONE.contains(&phrase.as_str()) || is_thanks(text) {
        return Some(String::new());
    }
    if phrase == "tell me more" || phrase == "read the rest" || is_resume(text) || more_answer(text) == Some("yes") {
        return Some(phrase);
    }
    if w.len() == 1 && ["why", "how", "when", "where", "who", "undo"].contains(&w[0].as_str()) {
        return Some(w[0].clone());
    }
    if w.len() < 2 {
        return None;
    }
    Some(phrase)
}

const ROMAN: &[(&str, usize)] = &[
    ("I", 1), ("II", 2), ("III", 3), ("IV", 4), ("V", 5), ("VI", 6), ("VII", 7), ("VIII", 8), ("IX", 9), ("X", 10),
    ("XI", 11), ("XII", 12), ("XIII", 13), ("XIV", 14), ("XV", 15), ("XVI", 16), ("XVII", 17), ("XVIII", 18),
    ("XIX", 19), ("XX", 20), ("XXI", 21), ("XXII", 22), ("XXIII", 23),
];
const ORDINAL: &[&str] = &["", "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth", "Ninth", "Tenth",
    "Eleventh", "Twelfth", "Thirteenth", "Fourteenth", "Fifteenth", "Sixteenth", "Seventeenth",
    "Eighteenth", "Nineteenth", "Twentieth", "Twenty-first", "Twenty-second", "Twenty-third"];
fn roman(s: &str) -> Option<usize> { ROMAN.iter().find(|r| r.0 == s).map(|r| r.1) }

fn say_names(spoken: &str) -> String {
    let mut s = T.re("_WORLD_WAR").sub_fn(spoken, 0, |m| {
        let g1 = gs(m, 1);
        format!("World War {}", roman(g1).map(|n| n.to_string()).unwrap_or_else(|| g1.to_string()))
    });
    s = T.re("_REGNAL").sub_fn(&s, 0, |m| format!("{} the {}", gs(m, 1), ORDINAL[roman(gs(m, 2)).unwrap_or(0)]));
    s = T.re("_NUMBERED").sub_fn(&s, 0, |m| format!("{} {}", gs(m, 1), roman(gs(m, 2)).unwrap_or(0)));
    s = rx(r"\b(Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept|Sep|Oct|Nov|Dec)\.(?=\s\d)")
        .sub_fn(&s, 0, |m| T.map_s("_MONTHS", gs(m, 1)).unwrap_or_default());
    if let Some(pairs) = T.value("_SAY_WORDS").as_array() {
        for pair in pairs {
            s = rx(pair[0].as_str().unwrap_or("")).sub(&s, pair[1].as_str().unwrap_or(""), 0);
        }
    }
    if rxi(r"\b(network|group|FBI|sextortion|extremis|members|Discord)").is_search(&s) {
        s = rx(r"(?<![\d.,$])\b764\b(?![\d.,]\d)").sub(&s, "seven six four", 0);
    }
    s
}

/// The words as a person would say them. Only the voice hears this.
pub fn speakable(text: &str) -> String { speakable_with(text, true) }

/// `numbers` off gives the Python app's reading, which kept digits for the voice to guess.
pub fn speakable_with(text: &str, numbers: bool) -> String {
    let mut spoken = T.re("_EMOJI").sub(text, "", 0);
    spoken = say_names(&spoken);
    if numbers {
        spoken = crate::saynum::say_numbers(&spoken);
    }
    if let Some(pairs) = T.value("_SAY_AS").as_array() {
        for pair in pairs {
            spoken = rx(pair[0].as_str().unwrap_or("")).sub(&spoken, pair[1].as_str().unwrap_or(""), 0);
        }
    }
    rx(r"[ \t]+").sub(&spoken, " ", 0).trim().to_string()
}

/// The breath after a piece, by how it ends.
pub fn pause_ms(piece: &str) -> u64 {
    match piece.trim_end().chars().last() {
        Some('?') => 380,
        Some('.') | Some('!') => 320,
        Some(':') | Some(';') => 220,
        Some(',') | Some('—') | Some('-') => 140,
        _ => 60,
    }
}

/// rfind of `pat` wholly inside chars[0..end], as a char index.
fn rfind_before(c: &[char], pat: &str, end: usize) -> Option<usize> {
    let p: Vec<char> = pat.chars().collect();
    let end = end.min(c.len());
    if p.len() > end {
        return None;
    }
    (0..=end - p.len()).rev().find(|&i| c[i..i + p.len()] == p[..])
}

fn find_between(c: &[char], pat: &str, start: usize, end: usize) -> Option<usize> {
    let p: Vec<char> = pat.chars().collect();
    let end = end.min(c.len());
    if start + p.len() > end {
        return None;
    }
    (start..=end - p.len()).find(|&i| c[i..i + p.len()] == p[..])
}

fn split_long(sentence: &str, limit: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = sentence.trim().to_string();
    while ccount(&rest) > limit {
        let c = chars(&rest);
        let cut = [rfind_before(&c, ", ", limit), rfind_before(&c, "; ", limit), rfind_before(&c, " — ", limit)]
            .iter().map(|x| x.map(|v| v as i64).unwrap_or(-1)).max().unwrap();
        if cut < (limit / 3) as i64 {
            let mut cut = rfind_before(&c, " ", limit).map(|v| v as i64).unwrap_or(-1);
            if cut <= 0 {
                cut = limit as i64;
            }
            let cut = cut as usize;
            pieces.push(cslice(&c, 0, cut).trim().to_string());
            rest = cslice(&c, cut, c.len()).trim().to_string();
            continue;
        }
        let cut = cut as usize;
        pieces.push(cslice(&c, 0, cut + 1).trim().to_string());
        rest = cslice(&c, cut + 1, c.len()).trim().to_string();
    }
    if !rest.is_empty() {
        pieces.push(rest);
    }
    pieces
}

/// Split a short opening sentence off, so the voice gives it its own beat.
pub fn beat_after_opener(text: &str) -> Vec<String> {
    let stripped = text.trim();
    match rx(r"^((?:[A-Z][a-z']*)(?: [a-z']+){0,2}[.!])\s+(?=\S)").match_(stripped) {
        Some(m) => vec![gs(&m, 1).to_string(), stripped[m.get(0).unwrap().end()..].trim().to_string()],
        None if stripped.is_empty() => vec![],
        None => vec![stripped.to_string()],
    }
}

pub const QUICK_FIRST: usize = 90;

fn quick_first(sentence: &str) -> Vec<String> {
    if ccount(sentence) <= QUICK_FIRST {
        return vec![sentence.to_string()];
    }
    let c = chars(sentence);
    match find_between(&c, ", ", 20, QUICK_FIRST) {
        None => vec![sentence.to_string()],
        Some(cut) => vec![cslice(&c, 0, cut + 1).trim().to_string(), cslice(&c, cut + 1, c.len()).trim().to_string()],
    }
}

/// Break a long reading into sentence-sized pieces the voice can say.
pub fn speech_chunks(text: &str, limit: usize, quick_start: bool) -> Vec<String> {
    split_speech(text, limit, quick_start, true)
}

/// The same pieces, but one sentence each (long ones still cut at `limit`), so each sentence
/// can have its own pace (see human_pace).
pub fn speech_sentences(text: &str, limit: usize, quick_start: bool) -> Vec<String> {
    split_speech(text, limit, quick_start, false)
}

fn split_speech(text: &str, limit: usize, quick_start: bool, join: bool) -> Vec<String> {
    let spoken = plain_speech(text);
    if spoken.is_empty() {
        return vec![];
    }
    let c = chars(&spoken);
    let mut sents = Vec::new();
    let mut start = 0;
    for i in 0..c.len() {
        if at_sentence_end(&c, i) || (".!?".contains(c[i]) && i + 1 == c.len()) {
            sents.push(cslice(&c, start, i + 1).trim().to_string());
            start = i + 1;
        }
    }
    let tail = cslice(&c, start, c.len()).trim().to_string();
    if !tail.is_empty() {
        sents.push(tail);
    }
    let mut bounded: Vec<String> = Vec::new();
    for s in sents {
        if ccount(&s) <= limit { bounded.push(s) } else { bounded.extend(split_long(&s, limit)) }
    }
    let mut chunks = Vec::new();
    if quick_start && !bounded.is_empty() {
        let first = quick_first(&bounded[0]);
        chunks.push(first[0].clone());
        let mut next: Vec<String> = first[1..].to_vec();
        next.extend(bounded[1..].iter().cloned());
        bounded = next;
    }
    if !join {
        chunks.extend(bounded);
        return chunks;
    }
    let mut current = String::new();
    for s in bounded {
        if !current.is_empty() && ccount(&current) + 1 + ccount(&s) > limit {
            chunks.push(std::mem::take(&mut current));
            current = s;
        } else {
            current = format!("{current} {s}").trim().to_string();
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// A small change in speed and pause for one sentence: (speed factor, pause factor).
///
/// People don't say every sentence at one speed. A short line like "Understood." or a
/// question comes a touch slower; a long sentence runs a touch quicker. On top of that, a
/// tiny steady wobble worked out from the words, so the same sentence always sounds the
/// same. Pauses move by up to about 15%. It all stays within a few percent, so the voice
/// keeps its character. (The Python app's 0.35.9, number for number.)
pub fn human_pace(piece: &str) -> (f64, f64) {
    let text = piece.trim();
    if text.is_empty() {
        return (1.0, 1.0);
    }
    let words = text.split_whitespace().count();
    let mut speed = if words <= 3 { 0.96 } else if text.ends_with('?') { 0.98 } else if words >= 18 { 1.03 } else if words >= 11 { 1.015 } else { 1.0 };
    let sum: u64 = text.chars().take(80).enumerate().map(|(i, c)| (i as u64 + 1) * c as u64).sum();
    let seed = (sum % 1000) as f64 / 1000.0; // 0 to 1, steady
    speed *= 0.985 + 0.03 * seed; // about 1.5% either way
    let pause = 0.85 + 0.3 * ((seed * 7.31) % 1.0); // 0.85 to 1.15
    // Python's round(x, 4): the exact value, correctly rounded (Rust's formatting does the same).
    let round4 = |x: f64| format!("{x:.4}").parse::<f64>().unwrap_or(x);
    (round4(speed), round4(pause))
}

/// Map the speed slider (80–130) onto the Windows voice rate (−10 to 10).
pub fn sapi_rate(speed_percent: i64) -> i64 { (((speed_percent - 100) as f64) / 5.0).round_ties_even().clamp(-10.0, 10.0) as i64 }

/// Drop one closing offer, when the reply has something before it.
pub fn trim_closing_offer(reply: &str) -> String {
    let text = reply.trim_end();
    let Some(m) = T.re("_OFFER").search(text) else { return reply.to_string() };
    let kept = text[..m.get(0).unwrap().start()].trim_end();
    if kept.split_whitespace().count() < 2 || !kept.ends_with(['.', '!', '?']) {
        return reply.to_string();
    }
    kept.to_string()
}

fn split_after_marks(text: &str) -> Vec<String> {
    // re.split(r"(?<=[.!?])\s+", text)
    let re = rx(r"(?<=[.!?])\s+");
    let mut parts = Vec::new();
    let mut last = 0;
    let mut pos = 0;
    while let Some(c) = re.search_from(text, pos) {
        let m = c.get(0).unwrap();
        parts.push(text[last..m.start()].to_string());
        last = m.end();
        pos = m.end().max(m.start() + 1);
        if pos > text.len() { break; }
    }
    parts.push(text[last..].to_string());
    parts
}

/// Drop a closing question about the user when the answer before it stands on its own.
pub fn trim_closing_question(reply: &str) -> String {
    let text = reply.trim_end();
    if !text.ends_with('?') {
        return reply.to_string();
    }
    let parts = split_after_marks(text);
    if parts.len() < 2 {
        return reply.to_string();
    }
    let last = parts.last().unwrap().trim();
    let kept = parts[..parts.len() - 1].join(" ").trim().to_string();
    if kept.split_whitespace().count() < 8 || !T.re("_CURIOUS").is_match(last) {
        return reply.to_string();
    }
    kept
}

/// True when a heard line is only a sound such as "mm", "hmm", "uh".
pub fn is_filler_sound(text: &str) -> bool {
    let w = letters(text);
    if w.is_empty() || w.len() > 3 {
        return false;
    }
    w.iter().all(|x| T.re("_FILLER_SOUND").is_match(x))
}

pub const GO_ON_START: &str = "Yes, go on";

/// What to send the model for a bare "yes" or "tell me more". Empty for any other line.
pub fn go_on_prompt(line: &str, previous_reply: &str) -> String {
    let last = previous_reply.trim();
    let w = letters(line);
    if last.is_empty() || w.is_empty() {
        return String::new();
    }
    let phrase = w.join(" ");
    let offered = last.ends_with('?');
    let more = T.has("_MORE_PHRASES", &phrase);
    let mut yes = more_answer(line) == Some("yes") && !phrase.contains("thank") && !phrase.contains("that");
    if yes && !offered && ["ok", "okay", "alright", "please"].contains(&w[0].as_str()) {
        yes = false;
    }
    if !(more || yes) {
        return String::new();
    }
    if offered && !more {
        return format!("{GO_ON_START}. (He is saying yes to the question you just asked. If you offered more, give it now, \
with new information. If you asked him something, take yes as his answer and carry on from there. \
Do not repeat what you already said, and do not ask the same question again.)");
    }
    format!("{GO_ON_START}. (He wants more about what you just said. Add new detail you have not given yet. \
Do not repeat the earlier answer.)")
}

fn said_words(text: &str) -> Vec<String> { words(&plain_speech(text).to_lowercase()) }

pub const REPEAT_LINE: &str = "I'd only be saying the same thing again. Which part do you want more on?";

pub fn repeats_start(lead: &str, previous_reply: &str) -> bool {
    let opening = said_words(lead);
    let earlier = said_words(previous_reply);
    opening.len() >= 4 && earlier.len() >= opening.len() && earlier[..opening.len()] == opening[..]
}

/// difflib.SequenceMatcher(None, a, b, autojunk=False).ratio()
pub fn sequence_ratio<T: Eq + std::hash::Hash + Clone>(a: &[T], b: &[T]) -> f64 {
    use std::collections::HashMap;
    let total = a.len() + b.len();
    if total == 0 {
        return 1.0;
    }
    let mut b2j: HashMap<&T, Vec<usize>> = HashMap::new();
    for (j, x) in b.iter().enumerate() {
        b2j.entry(x).or_default().push(j);
    }
    let longest = |alo: usize, ahi: usize, blo: usize, bhi: usize| -> (usize, usize, usize) {
        let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut newj2len: HashMap<usize, usize> = HashMap::new();
            if let Some(js) = b2j.get(&a[i]) {
                for &j in js {
                    if j < blo { continue; }
                    if j >= bhi { break; }
                    let k = j.checked_sub(1).and_then(|p| j2len.get(&p)).copied().unwrap_or(0) + 1;
                    newj2len.insert(j, k);
                    if k > bestsize {
                        besti = i + 1 - k;
                        bestj = j + 1 - k;
                        bestsize = k;
                    }
                }
            }
            j2len = newj2len;
        }
        while besti > alo && bestj > blo && a[besti - 1] == b[bestj - 1] {
            besti -= 1; bestj -= 1; bestsize += 1;
        }
        while besti + bestsize < ahi && bestj + bestsize < bhi && a[besti + bestsize] == b[bestj + bestsize] {
            bestsize += 1;
        }
        (besti, bestj, bestsize)
    };
    let mut queue = vec![(0, a.len(), 0, b.len())];
    let mut matches = 0;
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = longest(alo, ahi, blo, bhi);
        if k > 0 {
            matches += k;
            if alo < i && blo < j { queue.push((alo, i, blo, j)); }
            if i + k < ahi && j + k < bhi { queue.push((i + k, ahi, j + k, bhi)); }
        }
    }
    2.0 * matches as f64 / total as f64
}

/// True when a reply is the previous reply over again, give or take a few words.
pub fn near_repeat(reply: &str, previous_reply: &str, ratio: f64) -> bool {
    let new = said_words(reply);
    let old = said_words(previous_reply);
    if new.len() < 8 || old.len() < 8 {
        return false;
    }
    let shared = new.len().min(old.len());
    let cut = previous_reply.trim().chars().count() >= 850;
    if (shared as f64) < 0.7 * new.len().max(old.len()) as f64 && !(cut && new.len() > old.len()) {
        return false;
    }
    sequence_ratio(&new[..shared], &old[..shared]) >= ratio
}

fn same_question(prompt: &str, previous_question: &str) -> bool {
    let now = words(&crate::knowledge::own_words(prompt).to_lowercase());
    let before = words(&crate::knowledge::own_words(previous_question).to_lowercase());
    !now.is_empty() && now == before
}

/// The reply, or a short question when it only says the last answer again.
pub fn unrepeated(reply: &str, previous_reply: &str, prompt: &str, previous_question: &str) -> String {
    if rxi(r"\b(?:repeat|again|once more|one more time|say that|read (?:it|that) back)\b").is_search(prompt)
        || same_question(prompt, previous_question)
    {
        return reply.to_string();
    }
    if near_repeat(reply, previous_reply, 0.9) {
        return REPEAT_LINE.to_string();
    }
    reply.to_string()
}

/// False for an opening that should wait for the whole reply: a bare list number, or a repeat.
pub fn lead_allowed(lead: &str, previous_reply: &str) -> bool {
    if !rx(r"[A-Za-z]{2}").is_search(lead) {
        return false;
    }
    !repeats_start(lead, previous_reply)
}

pub const DETAIL_SENTENCES: usize = 8;
pub const COMMANDS_ON_SCREEN: &str = "The commands are on the screen, under Show details.";

fn spoken_code(code: &str) -> String {
    let code = code.trim();
    if rxi(r"[\s/\|&;=<>$~]|\.(?:msc|exe|sh|ps1|bat|cpl)$|^(?:sudo|apt|dnf|pacman|flatpak|snap|sfc|dism|chkdsk|cd|ls|cat)\b").is_search(code) {
        return "the command on the screen".into();
    }
    code.to_string()
}

/// A long answer as speech: steps become sentences, and code blocks are left out.
pub fn detail_speech(text: &str) -> String {
    let mut kept: Vec<String> = Vec::new();
    let mut in_code = false;
    for line in strip_thinking(text).lines() {
        let mut stripped = line.trim().to_string();
        if stripped.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || stripped.is_empty() {
            continue;
        }
        let numbered = rx(r"^(\d+)[.)]\s+(.*)$").match_(&stripped).map(|m| (gs(&m, 1).to_string(), gs(&m, 2).to_string()));
        let bullet = rx(r"^[-*•]\s+(.*)$").match_(&stripped).map(|m| gs(&m, 1).to_string());
        let heading = stripped.starts_with('#') || rx(r"\*\*[^*]+\*\*:?").is_full(&stripped);
        if let Some((n, body)) = &numbered {
            stripped = format!("Step {n}: {body}");
        } else if let Some(b) = &bullet {
            stripped = b.clone();
        }
        stripped = rx(r"`([^`]+)`").sub_fn(&stripped, 0, |m| spoken_code(gs(m, 1)));
        stripped = rx(r"(?<=[A-Za-z0-9])_(?=[A-Za-z0-9])").sub(&stripped, " ", 0);
        let cleaned = rx(r"[*_#`>|]+").sub(&stripped, "", 0);
        let mut cleaned = rx(r"\[(.*?)\]\([^)]*\)").sub(&cleaned, r"\1", 0).trim().to_string();
        if cleaned.is_empty() {
            continue;
        }
        if cleaned.ends_with(':') || ((numbered.is_some() || bullet.is_some() || heading) && !cleaned.ends_with(['.', '!', '?'])) {
            cleaned = format!("{}.", cleaned.trim_end_matches([':', ';', ',']));
        }
        kept.push(cleaned);
    }
    rx(r"\s+").sub(&kept.join(" "), " ", 0).trim().to_string()
}

fn detailed_voice_and_rest(text: &str) -> (String, String) {
    let parts = sentences(&detail_speech(text));
    if parts.is_empty() {
        return (String::new(), String::new());
    }
    let n = parts.len().min(DETAIL_SENTENCES);
    let mut spoken = parts[..n].join(" ");
    let rest = parts[n..].join(" ").trim().to_string();
    if text.contains('`') && !spoken.to_lowercase().contains("screen") {
        spoken = format!("{spoken} {COMMANDS_ON_SCREEN}");
    }
    (spell_codes(&spoken), rest)
}


#[cfg(test)]
mod parity {
    use super::*;
    use serde_json::{json, Value};

    fn s(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }

    /// Reply shaping, notes and the prompt, compared with the Python modules on thousands of lines.
    #[test]
    fn matches_python() {
        let _env = crate::testenv::private();
        let all: Value = serde_json::from_str(include_str!("../testdata/speech_cases.json")).unwrap();
        let now = chrono::TimeZone::with_ymd_and_hms(&chrono::Local, 2026, 12, 5, 9, 30, 0).unwrap();
        let mut bad: Vec<String> = Vec::new();
        let mut check = |name: &str, t: &str, want: &Value, got: Value| {
            if *want != got {
                bad.push(format!("{name} {t:?}\n   python {want}\n   rust   {got}"));
            }
        };
        assert_eq!(s(&all["sys"]), crate::prompt::system_prompt("Be brief.", ""), "system prompt");
        for c in all["cases"].as_array().unwrap() {
            let t = c["t"].as_str().unwrap();
            let prev = c["prev"].as_str().unwrap();
            check("plain", t, &c["plain"], json!(plain_speech(t)));
            check("first", t, &c["first"], json!(first_sentence(t)));
            check("closed", t, &c["closed"], json!(closed_lead(t)));
            check("var", t, &c["var"], json!(voice_and_rest(t, false)));
            check("vard", t, &c["vard"], json!(voice_and_rest(t, true)));
            check("speak", t, &c["speak"], json!(speakable_with(t, false)));
            check("chunks", t, &c["chunks"], json!(speech_chunks(t, 400, true)));
            check("chunks2", t, &c["chunks2"], json!(speech_chunks(t, 120, false)));
            check("offer", t, &c["offer"], json!(trim_closing_offer(t)));
            check("question", t, &c["question"], json!(trim_closing_question(t)));
            check("filler", t, &c["filler"], json!(is_filler_sound(t)));
            check("more", t, &c["more"], json!(more_answer(t)));
            check("follow", t, &c["follow"], json!(followup_phrase(t)));
            check("thanks", t, &c["thanks"], json!(is_thanks(t)));
            check("detail", t, &c["detail"], json!(detail_speech(t)));
            check("remember", t, &c["remember"], json!(remembered_reply(t, 900)));
            check("goon", t, &c["goon"], json!(go_on_prompt(t, "Want more?")));
            check("goon2", t, &c["goon2"], json!(go_on_prompt(t, "It is red.")));
            check("unread", t, &c["unread"], json!(unread_detail(&first_sentence(t), t)));
            check("rest_after", t, &c["rest_after"], json!(rest_after_lead(&first_sentence(t), &plain_speech(t))));
            check("near", t, &c["near"], json!(near_repeat(t, prev, 0.9)));
            check("near2", t, &c["near2"], json!(near_repeat(t, &t.replacen(" the ", " a ", 1), 0.9)));
            check("lead_ok", t, &c["lead_ok"], json!(lead_allowed(t, prev)));
            check("beat", t, &c["beat"], json!(beat_after_opener(t)));
            check("copy", t, &c["copy"], json!(crate::writing::wants_copy_text(t)));
            check("split", t, &c["split"], json!(crate::writing::split_copy(t)));
            check("own", t, &c["own"], json!(crate::knowledge::own_words(t)));
            check("ref", t, &c["ref"], json!(crate::knowledge::reference_note(t)));
            check("fact", t, &c["fact"], json!(crate::knowledge::fact_check_note(t)));
            check("recent", t, &c["recent"], json!(crate::knowledge::recent_note(t, "December 05, 2026", 2026)));
            check("topics", t, &c["topics"], json!(crate::techref::topics(t)));
            let hist = vec![json!({"role": "user", "content": prev})];
            check("tech", t, &c["tech"], json!(crate::techref::technician_note(t, &hist, 2)));
            let hist2 = vec![json!({"role": "user", "content": prev}), json!({"role": "assistant", "content": "Okay."})];
            let facts = vec!["a".to_string(), "b".to_string(), "c".to_string()];
            let msgs = crate::prompt::chat_messages(t, &hist2, Some(now), &facts, "", "desk", 0);
            // Electronics questions get BabySitter's own expert note, which Python never had.
            if !crate::electronics::is_electronics(t, &hist2) {
                check("msg", t, &c["msg"], msgs.last().unwrap()["content"].clone());
            }
            if !crate::electronics::is_electronics(t, &[]) {
                check("tokens", t, &c["tokens"], json!(crate::prompt::reply_tokens(t, &[], 4096)));
            }
        }
        let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
        for b in &bad { *kinds.entry(b.split(' ').next().unwrap().to_string()).or_default() += 1; }
        eprintln!("{kinds:?}");
        let mut shown: std::collections::BTreeMap<String, usize> = Default::default();
        for b in &bad {
            let k = b.split(' ').next().unwrap().to_string();
            let n = shown.entry(k).or_default();
            if *n < 3 { eprintln!("{b}"); }
            *n += 1;
        }
        assert!(bad.is_empty(), "{} differences", bad.len());
    }
}

#[cfg(test)]
mod spoken_numbers {
    #[test]
    fn units_and_numbers_together() {
        assert_eq!(super::speakable("It's 3:45 PM and 72°F, about $12.50 for 16GB."),
            "It's three forty-five P M and 72 degrees, about twelve dollars and fifty cents for 16 gigabytes.");
        assert_eq!(super::speakable("Call 555-123-4567 between 9-5."), "Call five five five, one two three, four five six seven between 9 to 5.");
        let c = super::speech_chunks("It's due Dec. 5th at 3:45 p.m. tomorrow. Then rest.", 400, false);
        assert_eq!(c.iter().map(|x| super::speakable(x)).collect::<Vec<_>>().join(" "),
            "It's due December fifth at three forty-five P M tomorrow. Then rest.");
    }
}

#[cfg(test)]
mod human_pace_tests {
    use super::{human_pace, speech_chunks, speech_sentences};

    #[test]
    fn short_lines_and_questions_are_slower_and_long_sentences_quicker() {
        let (short, _) = human_pace("Understood.");
        let (question, _) = human_pace("Want the short version of why it ended?");
        let (long, _) = human_pace(&format!("{}.", vec!["word"; 20].join(" ")));
        assert!(short < 0.98 && question < 1.0 && long > 1.0, "{short} {question} {long}");
        assert!(short < question && question < long);
    }

    #[test]
    fn the_changes_stay_small_and_the_same_sentence_always_sounds_the_same() {
        let lines = ["Done.", "It's 7 o'clock.", "Your timer is done, so take that break now.",
            "World War 2 ended in 1945, when Japan formally surrendered.", "Is that what you meant?"];
        let mut pauses = std::collections::BTreeSet::new();
        for line in lines {
            let (speed, pause) = human_pace(line);
            assert!((0.93..=1.07).contains(&speed) && (0.85..=1.15).contains(&pause), "{line}: {speed} {pause}");
            assert_eq!(human_pace(line), (speed, pause));
            pauses.insert((pause * 10000.0) as i64);
        }
        assert!(pauses.len() > 3, "not one pause length for every sentence");
        assert_eq!(human_pace(""), (1.0, 1.0));
        // The Python app's numbers, so the voice sounds as it did there.
        assert_eq!(human_pace("Understood."), (0.9593, 0.9895));
    }

    /// The Python app's 0.35.9 voice code, run on 913 texts from the test data
    /// (testdata/pace_cases.json): the same sentences and the same pace, number for number.
    #[test]
    fn matches_the_python_voice() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("../testdata/pace_cases.json")).unwrap();
        let strs = |v: &serde_json::Value| -> Vec<String> { v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect() };
        let (mut sentences, mut bad) = (0, Vec::new());
        for c in &cases {
            let text = c["text"].as_str().unwrap();
            let want = strs(&c["sentences"]);
            let got = speech_sentences(text, 220, false);
            if got != want { bad.push(format!("split {text:?}: {got:?} != {want:?}")); }
            let quick = speech_sentences(text, 220, true);
            if quick != strs(&c["quick"]) { bad.push(format!("quick {text:?}: {quick:?} != {:?}", c["quick"])); }
            for (s, p) in want.iter().zip(c["pace"].as_array().unwrap()) {
                sentences += 1;
                let want = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
                if human_pace(s) != want { bad.push(format!("pace {s:?}: {:?} != {want:?}", human_pace(s))); }
            }
        }
        assert!(cases.len() > 900 && sentences > 1400, "{} cases, {sentences} sentences", cases.len());
        assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(8)]);
    }

    /// Said one sentence at a time, a reply has the same words in the same order as before.
    #[test]
    fn no_words_lost_or_moved() {
        fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
            match v {
                serde_json::Value::String(s) => out.push(s.clone()),
                serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
                serde_json::Value::Object(o) => o.iter().for_each(|(k, x)| { out.push(k.clone()); walk(x, out) }),
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/testdata")).unwrap().flatten() {
            if f.path().extension().is_some_and(|e| e == "json") {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(f.path()).unwrap()) { walk(&v, &mut texts); }
            }
        }
        texts.sort();
        texts.dedup();
        // Every character, in order (spaces aside: a word longer than a piece is cut inside it).
        let words = |pieces: Vec<String>| -> String { pieces.concat().chars().filter(|c| !c.is_whitespace()).collect() };
        let mut bad = Vec::new();
        for t in &texts {
            for quick in [false, true] {
                let (one, joined) = (speech_sentences(t, 220, quick), speech_chunks(t, 400, quick));
                if words(one.clone()) != words(joined) { bad.push(t.clone()); }
                if one.iter().any(|p| p.trim().is_empty() || p.chars().count() > 220) { bad.push(format!("piece size: {t:?}")); }
            }
        }
        assert!(texts.len() > 20000, "{}", texts.len());
        assert!(bad.is_empty(), "{} texts differ, first: {:#?}", bad.len(), &bad[..bad.len().min(5)]);
    }

    #[test]
    fn sentences_can_be_kept_apart() {
        let text = "World War 2 ended in 1945. It was long. Want more?";
        assert_eq!(speech_chunks(text, 220, false), vec![text]);
        assert_eq!(speech_sentences(text, 220, false), vec!["World War 2 ended in 1945.", "It was long.", "Want more?"]);
        // The quick first piece still comes first.
        let long = "The resistor limits the current through the LED, so it doesn't burn out when you connect it to five volts. More follows.";
        let s = speech_sentences(long, 220, true);
        assert!(s.len() == 3 && s[0].ends_with(',') && s[2] == "More follows.", "{s:?}");
    }
}
