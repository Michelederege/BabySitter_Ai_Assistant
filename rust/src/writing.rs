//! Text to paste: when a reply should mark it, and how to take it out. Part of writing.py.

use crate::pyre::{gs, rx, rxi, squash};
use crate::table;

table!(T, "writing.json");

pub fn copy_format() -> &'static str { T.s("COPY_FORMAT") }

/// A request for text to use: write, rewrite, fix, cite, a thesis, a summary.
pub fn wants_copy_text(prompt: &str) -> bool {
    let line = squash(prompt);
    if line.is_empty() || T.re("_ASKS_ABOUT_WRITING").is_match(&line) {
        return false;
    }
    T.re("_WRITE_ASK").is_search(&line)
}

/// The reply as it is said and shown: the markers out, their text kept.
pub fn strip_copy_marks(text: &str) -> String {
    let cleaned = rxi(r"\s*</?copy>\s*").sub(text, " ", 0);
    rx(r"[ \t]+").sub(&cleaned, " ", 0).trim().to_string()
}

/// (the text to paste, the reply without the markers). The first is "" when none was found.
pub fn split_copy(reply: &str) -> (String, String) {
    if let Some(m) = rx(r"(?is)<copy>\s*(.*?)\s*(?:</copy>|$)").search(reply) {
        let inner = gs(&m, 1).trim();
        if !inner.is_empty() {
            let t = inner.trim_matches(['"', '“', '”']).trim().to_string();
            return (t, strip_copy_marks(reply));
        }
    }
    let clean = strip_copy_marks(reply);
    if let Some(lead) = T.re("_LEAD_IN").search(&clean) {
        let after = clean[lead.get(0).unwrap().end()..].trim().to_string();
        if let Some(inside) = rx(r#"["“]([^"”]+)["”]"#).match_(&after) {
            if gs(&inside, 1).split_whitespace().count() >= 3 {
                return (gs(&inside, 1).trim().to_string(), clean.clone());
            }
        }
        let cut = rx(r"(?<=[.!?])\s+(?=(?:That (?:should|will|fixes|makes|reads|covers|keeps|way)|Does|Do you|Would|Want|Let me|Hope|I (?:fixed|changed|kept|made|hope))\b)")
            .search(&after).map(|c| c.get(0).unwrap().start()).unwrap_or(after.len());
        let after = after[..cut].trim();
        if after.split_whitespace().count() >= 3 {
            return (after.trim_matches([' ', '"', '“', '”']).to_string(), clean.clone());
        }
    }
    let re = rx(r#"["“]([^"”]{20,})["”]"#);
    let mut best = String::new();
    let mut pos = 0;
    while let Some(c) = re.search_from(&clean, pos) {
        let q = gs(&c, 1);
        if q.split_whitespace().count() >= 6 && q.chars().count() > best.chars().count() {
            best = q.to_string();
        }
        pos = c.get(0).unwrap().end();
    }
    (best.trim().to_string(), clean)
}
