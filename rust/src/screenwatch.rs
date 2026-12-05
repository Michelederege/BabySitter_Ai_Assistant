//! Watching one monitor: which one he means. (Capture and text reading live in screen.rs.)

use crate::pyre::gn;
use crate::table;

table!(T, "screenwatch.json");

fn word_spec(value: Option<&str>) -> Option<String> {
    let value = value?;
    if !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()) {
        let n: i64 = value.parse().unwrap_or(0);
        if n > 0 && n < 10 {
            return Some(value.to_string());
        }
    }
    if let Some(n) = T.map_i("_NUMBER_WORDS", value) {
        return Some(n.to_string());
    }
    T.map_s("_PLACE_WORDS", value)
}

/// "look at monitor one" is "1"; "watch my left screen" is "left". None when it isn't one.
pub fn monitor_spec(phrase: &str) -> Option<String> {
    let found = T.re("_WATCH").match_(phrase)?;
    for word in [gn(&found, "after"), gn(&found, "word")] {
        if word.is_none() {
            continue;
        }
        if let Some(spec) = word_spec(word) {
            return Some(spec);
        }
    }
    let word = gn(&found, "word");
    if matches!(word, None | Some("my") | Some("the")) && gn(&found, "after").is_none() {
        return if phrase.starts_with("watch") || phrase.starts_with("keep") { Some("cursor".into()) } else { None };
    }
    None
}

fn spec_from(word: Option<&str>, after: Option<&str>) -> String {
    for value in [after, word] {
        if value.map(|v| !v.is_empty()).unwrap_or(false) {
            if let Some(spec) = word_spec(value) {
                return spec;
            }
        }
    }
    String::new()
}

/// (kind, spec) for a watching command, or None. An empty spec means the watched monitor.
pub fn watch_command(phrase: &str) -> Option<(&'static str, String)> {
    if let Some(read) = T.re("_READ").match_(phrase) {
        let word = gn(&read, "word").or(gn(&read, "word2"));
        let after = gn(&read, "after").or(gn(&read, "after2"));
        return Some(("screen_read", spec_from(word, after)));
    }
    if let Some(copy) = T.re("_COPY").match_(phrase) {
        return Some(("screen_copy", spec_from(gn(&copy, "word"), gn(&copy, "after"))));
    }
    if T.has("_STOP", phrase) {
        return Some(("unwatch", String::new()));
    }
    if T.has("_WHICH", phrase) {
        return Some(("watch_status", String::new()));
    }
    if T.has("_LIST", phrase) {
        return Some(("monitors", String::new()));
    }
    monitor_spec(phrase).map(|spec| ("watch", spec))
}
