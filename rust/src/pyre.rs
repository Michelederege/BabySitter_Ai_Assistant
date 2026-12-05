//! Python-style regular expressions over fancy-regex.
//!
//! The Python app's patterns use look-arounds, so they run here unchanged.
//! `search`, `match_` and `fullmatch` behave like Python's `re` functions
//! (match anchors at the start, fullmatch at both ends). Spans are byte
//! offsets into the &str given.

use fancy_regex::{Captures, Regex};
use once_cell::sync::{Lazy, OnceCell};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;

pub struct Re {
    pattern: String,
    icase: bool,
    search: OnceCell<Regex>,
    anchored: OnceCell<Regex>,
    full: OnceCell<Regex>,
}

fn build(prefix: &str, pattern: &str, suffix: &str, icase: bool) -> Regex {
    let flags = if icase { "(?i)" } else { "" };
    let text = format!("{flags}{prefix}(?:{pattern}){suffix}");
    Regex::new(&text).unwrap_or_else(|e| panic!("bad pattern {pattern:?}: {e}"))
}

impl Re {
    pub fn new(pattern: &str, icase: bool) -> Re {
        Re {
            pattern: pattern.to_string(),
            icase,
            search: OnceCell::new(),
            anchored: OnceCell::new(),
            full: OnceCell::new(),
        }
    }
    fn s(&self) -> &Regex { self.search.get_or_init(|| build("", &self.pattern, "", self.icase)) }
    fn a(&self) -> &Regex { self.anchored.get_or_init(|| build(r"\A", &self.pattern, "", self.icase)) }
    fn f(&self) -> &Regex { self.full.get_or_init(|| build(r"\A", &self.pattern, r"\z", self.icase)) }

    pub fn search<'t>(&self, text: &'t str) -> Option<Captures<'t>> { self.s().captures(text).ok().flatten() }
    pub fn match_<'t>(&self, text: &'t str) -> Option<Captures<'t>> { self.a().captures(text).ok().flatten() }
    pub fn fullmatch<'t>(&self, text: &'t str) -> Option<Captures<'t>> { self.f().captures(text).ok().flatten() }
    pub fn is_search(&self, text: &str) -> bool { self.s().is_match(text).unwrap_or(false) }
    pub fn is_match(&self, text: &str) -> bool { self.a().is_match(text).unwrap_or(false) }
    pub fn is_full(&self, text: &str) -> bool { self.f().is_match(text).unwrap_or(false) }

    /// Search starting at byte `pos` (like Python's pattern.search(text, pos), with \b seeing the left context).
    pub fn search_from<'t>(&self, text: &'t str, pos: usize) -> Option<Captures<'t>> {
        self.s().captures_from_pos(text, pos).ok().flatten()
    }

    /// Python `sub` with a function; `count` 0 means every match.
    pub fn sub_fn(&self, text: &str, count: usize, mut f: impl FnMut(&Captures) -> String) -> String {
        let mut out = String::new();
        let mut last = 0;
        let mut done = 0;
        let mut pos = 0;
        while pos <= text.len() {
            let Some(c) = self.search_from(text, pos) else { break };
            let m = c.get(0).unwrap();
            out.push_str(&text[last..m.start()]);
            out.push_str(&f(&c));
            last = m.end();
            done += 1;
            if count > 0 && done >= count { break; }
            pos = if m.end() == m.start() {
                // step past an empty match by one character
                match text[m.end()..].chars().next() {
                    Some(ch) => { out.push(ch); last = m.end() + ch.len_utf8(); m.end() + ch.len_utf8() }
                    None => break,
                }
            } else {
                m.end()
            };
        }
        out.push_str(&text[last.min(text.len())..]);
        out
    }

    /// Python `sub` with a template that uses \1 or \g<1> for groups.
    pub fn sub(&self, text: &str, template: &str, count: usize) -> String {
        self.sub_fn(text, count, |c| expand(template, c))
    }
}

/// Expand \1 and \g<name> in a Python replacement template.
pub fn expand(template: &str, c: &Captures) -> String {
    let mut out = String::new();
    let chars: Vec<char> = template.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if next.is_ascii_digit() {
                let n = next.to_digit(10).unwrap() as usize;
                out.push_str(c.get(n).map(|m| m.as_str()).unwrap_or(""));
                i += 2;
                continue;
            }
            if next == 'g' && i + 2 < chars.len() && chars[i + 2] == '<' {
                if let Some(end) = chars[i + 3..].iter().position(|&x| x == '>') {
                    let name: String = chars[i + 3..i + 3 + end].iter().collect();
                    let value = match name.parse::<usize>() {
                        Ok(n) => c.get(n).map(|m| m.as_str()),
                        Err(_) => c.name(&name).map(|m| m.as_str()),
                    };
                    out.push_str(value.unwrap_or(""));
                    i += 4 + end;
                    continue;
                }
            }
            let mapped = match next { 'n' => Some('\n'), 't' => Some('\t'), '\\' => Some('\\'), _ => None };
            if let Some(m) = mapped {
                out.push(m);
                i += 2;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

static CACHE: Lazy<Mutex<HashMap<(String, bool), Arc<Re>>>> = Lazy::new(|| Mutex::new(HashMap::new()));

/// A compiled pattern, kept for reuse.
pub fn rx(pattern: &str) -> Arc<Re> { rxf(pattern, false) }
/// The same, ignoring case.
pub fn rxi(pattern: &str) -> Arc<Re> { rxf(pattern, true) }

pub fn rxf(pattern: &str, icase: bool) -> Arc<Re> {
    let key = (pattern.to_string(), icase);
    let mut cache = CACHE.lock();
    cache.entry(key).or_insert_with(|| Arc::new(Re::new(pattern, icase))).clone()
}

/// Group text, or None when the group did not take part.
pub fn g<'t>(c: &Captures<'t>, i: usize) -> Option<&'t str> { c.get(i).map(|m| m.as_str()) }
/// Group text, or "".
pub fn gs<'t>(c: &Captures<'t>, i: usize) -> &'t str { c.get(i).map(|m| m.as_str()).unwrap_or("") }
pub fn gn<'t>(c: &Captures<'t>, name: &str) -> Option<&'t str> { c.name(name).map(|m| m.as_str()) }
pub fn span(c: &Captures) -> (usize, usize) { let m = c.get(0).unwrap(); (m.start(), m.end()) }

pub fn escape(text: &str) -> String { regex::escape(text) }

/// Python's re.findall(r"[a-z0-9']+", text) on already-lowered text.
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '\'' {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

/// Python's str.strip(chars).
pub fn strip_chars<'a>(text: &'a str, chars: &str) -> &'a str { text.trim_matches(|c| chars.contains(c)) }

/// " ".join(text.split())
pub fn squash(text: &str) -> String { text.split_whitespace().collect::<Vec<_>>().join(" ") }

pub fn is_digits(text: &str) -> bool { !text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) }

/// Python's str.capitalize(): first letter upper, the rest lower.
pub fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(f) => f.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn python_semantics() {
        assert!(rx("a|ab").is_full("ab"));
        assert!(!rx("b").is_match("ab"));
        assert!(rx("b").is_search("ab"));
        assert_eq!(rx(r"(\d+) min").sub("5 min and 6 min", r"\1 minutes", 0), "5 minutes and 6 minutes");
        assert_eq!(rx(r"x*").sub("ab", "-", 0), "-a-b-");
        assert_eq!(rx(r"(?<=\S)[\s,]+kari\W*$").sub("hello kari!", "", 0), "hello");
        assert_eq!(words("what's   the TIME 5"), vec!["what's", "the", "5"]);
    }
}
