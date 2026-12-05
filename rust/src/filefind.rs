//! Finding files on this PC by name. This part reads what is asked for.

use crate::pyre::words;
use crate::table;
use std::collections::BTreeSet;

table!(T, "filefind.json");

/// The name words, and the file kinds (".pdf"), from a spoken request.
pub fn parse_query(text: &str) -> (Vec<String>, BTreeSet<String>) {
    let mut ws = Vec::new();
    let mut extensions = BTreeSet::new();
    for token in words(&text.to_lowercase()) {
        let singular = if token.ends_with('s') && token.chars().count() > 2 { token[..token.len() - 1].to_string() } else { token.clone() };
        if T.has("EXTENSION_WORDS", &token) {
            extensions.insert(format!(".{token}"));
        } else if T.has("EXTENSION_WORDS", &singular) {
            extensions.insert(format!(".{singular}"));
        } else if !T.has("FILLER_WORDS", &token) {
            ws.push(token);
        }
    }
    (ws, extensions)
}
