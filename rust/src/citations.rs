//! Citations for the page in the browser. This part reads which style is asked for.

use crate::pyre::{gn, rx, squash};
use crate::table;

table!(T, "citations.json");

/// Display name for a style key ("mla" -> "MLA 9").
pub fn style_name(key: &str) -> String { T.map_s("STYLES", key).unwrap_or_else(|| key.to_uppercase()) }
pub fn style_keys() -> Vec<String> { T.keys("STYLES") }

/// The style named in what he said, "" for none, "all" for every style.
pub fn style_in(said: &str) -> String {
    let text = squash(&said.to_lowercase());
    if let Some(pairs) = T.value("_STYLE_WORDS").as_array() {
        for pair in pairs {
            let pattern = pair[0].as_str().unwrap_or("");
            if rx(pattern).is_search(&text) {
                return pair[1].as_str().unwrap_or("").to_string();
            }
        }
    }
    String::new()
}

/// The style asked for ("" for his usual), or None when it isn't a citation request.
pub fn cite_command(phrase: &str) -> Option<String> {
    for name in ["_CITE_ALSO", "_CITE"] {
        let Some(found) = T.re(name).match_(phrase) else { continue };
        if name == "_CITE" {
            let pre = gn(&found, "pre").unwrap_or("").trim();
            if !pre.is_empty() && style_in(pre).is_empty() && !["a", "an", "the", "web", "website", "page", "full", "proper"].contains(&pre) {
                return None;
            }
        }
        let named = gn(&found, "style").or(gn(&found, "post")).unwrap_or("").trim().to_string();
        if !named.is_empty() && style_in(&named).is_empty() {
            return None;
        }
        return Some(style_in(phrase));
    }
    if T.re("_STYLE_ONLY").is_match(phrase) {
        return Some(style_in(phrase));
    }
    None
}
