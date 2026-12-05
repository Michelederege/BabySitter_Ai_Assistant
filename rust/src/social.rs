//! Public social search through ScrapeCreators: public posts, public profiles, public
//! comments and one public video's transcript. No follower lists, no guessing anyone's
//! age or gender. Runs only after the user said yes to the exact words; the key is
//! encrypted on this PC and never logged or shown.

use serde_json::Value;

pub const API_ROOT: &str = "https://api.scrapecreators.com";

/// (id, label, summary, path, kind, param, note, timeout seconds)
pub struct Action {
    pub id: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub path: &'static str,
    pub kind: &'static str,
    pub param: &'static str,
    pub note: &'static str,
    pub timeout: u64,
}

macro_rules! act {
    ($id:expr, $label:expr, $summary:expr, $path:expr, $kind:expr, $param:expr, $note:expr) => {
        act!($id, $label, $summary, $path, $kind, $param, $note, 45)
    };
    ($id:expr, $label:expr, $summary:expr, $path:expr, $kind:expr, $param:expr, $note:expr, $t:expr) => {
        Action { id: $id, label: $label, summary: $summary, path: $path, kind: $kind, param: $param, note: $note, timeout: $t }
    };
}

pub const ACTIONS: &[Action] = &[
    act!("tiktok-posts", "TikTok — search posts", "search public TikTok posts", "/v1/tiktok/search/keyword", "query", "query", "Public TikTok posts that match those words. About 1 credit."),
    act!("tiktok-hashtag", "TikTok — search a hashtag", "search a public TikTok hashtag", "/v1/tiktok/search/hashtag", "hashtag", "hashtag", "Public posts under that hashtag. About 1 credit."),
    act!("instagram-reels", "Instagram — search reels", "search public Instagram reels", "/v2/instagram/reels/search", "query", "query", "Public reels. About 1 credit."),
    act!("youtube", "YouTube — search videos", "search public YouTube videos", "/v1/youtube/search", "query", "query", "Public videos. About 1 credit."),
    act!("reddit", "Reddit — search posts", "search public Reddit posts", "/v1/reddit/search", "query", "query", "Public posts. About 1 credit."),
    act!("threads", "Threads — search posts", "search public Threads posts", "/v1/threads/search", "query", "query", "Public posts. About 1 credit."),
    act!("pinterest", "Pinterest — search pins", "search public Pinterest pins", "/v1/pinterest/search", "query", "query", "Public pins. About 1 credit."),
    act!("tiktok-profile", "TikTok — look up a public profile", "look up one public TikTok profile", "/v1/tiktok/profile", "handle", "handle", "That profile's public page. About 1 credit."),
    act!("instagram-profile", "Instagram — look up a public profile", "look up one public Instagram profile", "/v1/instagram/profile", "handle", "handle", "That profile's public page. About 1 credit."),
    act!("youtube-channel", "YouTube — look up a channel", "look up one public YouTube channel", "/v1/youtube/channel", "handle", "handle", "That channel's public page. About 1 credit."),
    act!("twitter-profile", "X — look up a public profile", "look up one public X profile", "/v1/twitter/profile", "handle", "handle", "That profile's public page. About 1 credit."),
    act!("youtube-transcript", "YouTube — transcript of one video", "fetch the transcript of one public YouTube video", "/v1/youtube/video/transcript", "url", "url", "The words spoken in that public video. About 1 credit. Long videos may be refused.", 60),
    act!("tiktok-comments", "TikTok — comments on one video", "fetch public comments on one TikTok video", "/v1/tiktok/video/comments", "url", "url", "Public comments on that video. About 1 credit."),
    act!("reddit-comments", "Reddit — comments on one post", "fetch public comments on one Reddit post", "/v1/reddit/post/comments", "url", "url", "Public comments. About 1 credit."),
    act!("credits", "Check credits left", "ask how many ScrapeCreators credits are left", "/v1/credit/balance", "none", "", "Only your key is sent. No search words.", 20),
];

pub fn action(id: &str) -> Result<&'static Action, String> {
    ACTIONS.iter().find(|a| a.id == id).ok_or_else(|| "That search is not one BabySitter offers.".to_string())
}

fn clean(kind: &str, raw: &str) -> Result<String, String> {
    let mut text = raw.trim().to_string();
    if kind == "none" {
        return Ok(String::new());
    }
    if text.is_empty() {
        return Err("Type something to search for.".into());
    }
    if text.chars().count() > 300 {
        return Err("That is too long. Shorten it and try again.".into());
    }
    match kind {
        "handle" => {
            if let Some(t) = text.strip_prefix('@') {
                text = t.to_string();
            }
            if text.is_empty() || text.chars().any(|c| " /\\?#@".contains(c)) {
                return Err("Use the public name only, without @ or a web address.".into());
            }
        }
        "hashtag" => {
            if let Some(t) = text.strip_prefix('#') {
                text = t.trim().to_string();
            }
            if text.is_empty() || text.chars().any(char::is_whitespace) {
                return Err("Use one hashtag, without the # and without spaces.".into());
            }
        }
        "url" => {
            let u = url::Url::parse(&text).map_err(|_| "Paste a full public link. It must start with https.".to_string())?;
            if !["http", "https"].contains(&u.scheme()) || u.host_str().unwrap_or("").is_empty() {
                return Err("Paste a full public link. It must start with https.".into());
            }
            if !u.username().is_empty() || u.password().is_some() {
                return Err("Remove any login from that link before searching.".into());
            }
        }
        "query" => {}
        _ => return Err("That search is not one BabySitter offers.".into()),
    }
    Ok(text)
}

fn allowed(url: &str) -> bool {
    url::Url::parse(url)
        .map(|u| u.scheme() == "https" && u.host_str() == Some("api.scrapecreators.com") && u.username().is_empty() && u.password().is_none())
        .unwrap_or(false)
}

/// The address that will be called, and the words shown before the yes.
pub fn prepare(action_id: &str, raw: &str) -> Result<(String, String), String> {
    let a = action(action_id)?;
    let value = clean(a.kind, raw)?;
    let query = if a.param.is_empty() { String::new() } else { url::form_urlencoded::Serializer::new(String::new()).append_pair(a.param, &value).finish() };
    let url = format!("{API_ROOT}{}{}", a.path, if query.is_empty() { String::new() } else { format!("?{query}") });
    if !allowed(&url) {
        return Err("Social search only talks to api.scrapecreators.com.".into());
    }
    Ok((url, value))
}

pub fn key_path() -> std::path::PathBuf { crate::paths::secrets_dir().join("scrapecreators.dpapi") }

pub fn normalize_key(raw: &str) -> Result<String, String> {
    let key = raw.trim();
    if key.is_empty() || key.chars().any(|c| "\r\n\t ".contains(c)) {
        return Err("Paste the key as one line, with no spaces.".into());
    }
    if key.len() < 8 || key.len() > 200 {
        return Err("That does not look like a ScrapeCreators API key.".into());
    }
    Ok(key.to_string())
}

pub fn save_key(raw: &str) -> Result<(), String> {
    let key = normalize_key(raw)?;
    crate::privatefile::save_secret(&key_path(), &key, "BabySitter ScrapeCreators key").map_err(|_| "The key could not be saved.".to_string())
}

pub fn forget_key() { let _ = std::fs::remove_file(key_path()); }

pub fn has_key() -> bool { key_path().metadata().map(|m| m.len() > 0).unwrap_or(false) }

pub fn redact(text: &str, secret: &str) -> String {
    if !secret.is_empty() && text.contains(secret) { text.replace(secret, "[key hidden]") } else { text.to_string() }
}

fn http_message(code: u16, body: &str, key: &str) -> String {
    match code {
        401 | 403 => "ScrapeCreators rejected the API key. Check the key in Settings.".into(),
        402 => "ScrapeCreators says this account is out of credits.".into(),
        429 => "ScrapeCreators asked you to wait. Try again in a minute.".into(),
        _ => {
            let cleaned: String = redact(body, key).replace('\n', " ").trim().chars().take(240).collect();
            if cleaned.is_empty() { format!("ScrapeCreators returned an error ({code}).") } else { format!("ScrapeCreators returned an error ({code}). {cleaned}") }
        }
    }
}

/// After the yes: one GET. Returns (spoken, detail).
pub fn perform(action_id: &str, url: &str) -> Result<(String, String), String> {
    let a = action(action_id)?;
    let key = crate::privatefile::load_secret(&key_path()).and_then(|k| normalize_key(&k).ok()).unwrap_or_default();
    if key.is_empty() {
        return Err("Save a ScrapeCreators key in Settings first. Nothing was sent.".into());
    }
    if !allowed(url) || !url.starts_with(&format!("{API_ROOT}{}", a.path)) {
        return Err("That search address is not allowed.".into());
    }
    let resp = ureq::get(url).set("x-api-key", &key).set("Accept", "application/json").timeout(std::time::Duration::from_secs(a.timeout)).call();
    let body = match resp {
        Ok(r) => {
            let mut b = Vec::new();
            use std::io::Read;
            r.into_reader().take(2_000_000).read_to_end(&mut b).map_err(|_| "ScrapeCreators took too long to answer.".to_string())?;
            b
        }
        Err(ureq::Error::Status(code, r)) => {
            let raw: String = r.into_string().unwrap_or_default().chars().take(8000).collect();
            return Err(http_message(code, &raw, &key));
        }
        Err(_) => return Err("ScrapeCreators could not be reached. Check your internet connection.".into()),
    };
    let text = redact(&String::from_utf8_lossy(&body), &key);
    let payload: Value = serde_json::from_str(&text).map_err(|_| "ScrapeCreators sent something that was not a result.".to_string())?;
    if payload.get("success") == Some(&Value::Bool(false)) {
        let m = payload.get("message").or(payload.get("error")).and_then(|v| v.as_str()).unwrap_or("The search was refused.");
        return Err(redact(m, &key).chars().take(400).collect());
    }
    if a.id == "credits" {
        let line = match find_credit(&payload, 0) {
            Some(c) => format!("Credits left: {c}"),
            None => "ScrapeCreators answered, but the credit number was not in the usual place.".into(),
        };
        return Ok((line.clone(), line));
    }
    let mut lines = summarize(&payload, 12);
    if lines.is_empty() {
        let snippet: String = text.trim().replace('\n', " ").chars().take(600).collect();
        lines = if snippet.is_empty() {
            vec!["ScrapeCreators answered with nothing to show.".into()]
        } else {
            vec!["ScrapeCreators answered, but there was no public post to list.".into(), snippet]
        };
    }
    let extra = if lines.len() >= 12 { "\nShowing the first 12." } else { "" };
    Ok((format!("Found {} public results for {}.", lines.len().min(12), a.label), lines.join("\n") + extra))
}

fn find_credit(node: &Value, depth: usize) -> Option<String> {
    let obj = node.as_object().filter(|_| depth <= 4)?;
    for k in ["credits", "credit", "balance", "creditCount", "credit_count", "remaining"] {
        match obj.get(k) {
            Some(Value::Number(n)) => {
                let f = n.as_f64().unwrap_or(0.0);
                return Some(if f.fract() == 0.0 { (f as i64).to_string() } else { n.to_string() });
            }
            Some(Value::String(s)) if !s.trim().is_empty() => return Some(s.trim().chars().take(40).collect()),
            _ => {}
        }
    }
    obj.values().filter(|v| v.is_object()).find_map(|v| find_credit(v, depth + 1))
}

const TEXT_KEYS: &[&str] = &["desc", "text", "title", "caption", "description", "full_name", "name", "nickname"];
const URL_KEYS: &[&str] = &["url", "share_url", "link", "permalink", "video_url", "tweet_url"];
const WHO_KEYS: &[&str] = &["unique_id", "username", "handle", "nickname"];

fn first_str(node: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| node.get(*k).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(String::from))
}

fn cut(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn line_from(node: &serde_json::Map<String, Value>) -> Option<String> {
    let text = first_str(node, TEXT_KEYS);
    let url = first_str(node, URL_KEYS);
    let mut who = first_str(node, WHO_KEYS);
    if who.is_none() {
        if let Some(Value::Object(author)) = node.get("author") {
            let mut keys = WHO_KEYS.to_vec();
            keys.push("name");
            who = first_str(author, &keys);
        }
    }
    let web = url.as_deref().map(|u| u.starts_with("http")).unwrap_or(false);
    if text.is_none() && !web {
        return None;
    }
    let mut parts = Vec::new();
    if let Some(w) = who { parts.push(cut(&w, 80)); }
    if let Some(t) = text { parts.push(cut(&t.split_whitespace().collect::<Vec<_>>().join(" "), 180)); }
    if web { parts.push(cut(url.as_deref().unwrap(), 300)); }
    if parts.is_empty() { None } else { Some(parts.join(" — ")) }
}

fn walk(node: &Value, found: &mut Vec<String>, depth: usize) {
    if depth > 5 || found.len() > 40 {
        return;
    }
    match node {
        Value::Object(o) => {
            if let Some(l) = line_from(o) {
                found.push(l);
            }
            for v in o.values() {
                if v.is_object() || v.is_array() {
                    walk(v, found, depth + 1);
                }
            }
        }
        Value::Array(a) => a.iter().take(30).for_each(|v| walk(v, found, depth + 1)),
        _ => {}
    }
}

/// One line per public post or profile: who — what — link. Duplicates dropped.
pub fn summarize(payload: &Value, limit: usize) -> Vec<String> {
    let mut found = Vec::new();
    walk(payload, &mut found, 0);
    let mut seen = std::collections::HashSet::new();
    found.into_iter().filter(|l| seen.insert(l.clone())).take(limit).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_python() {
        let c: serde_json::Value = serde_json::from_str(include_str!("../testdata/social_cases.json")).unwrap();
        for case in c["prepare"].as_array().unwrap() {
            let got = match super::prepare(case[0].as_str().unwrap(), case[1].as_str().unwrap()) {
                Ok((url, _)) => url,
                Err(e) => format!("ERR {e}"),
            };
            assert_eq!(got, case[2].as_str().unwrap().replace("on the Tools tab", "in Settings"), "{case}");
        }
        for case in c["summaries"].as_array().unwrap() {
            let got: Vec<String> = super::summarize(&case[0], 12);
            let want: Vec<String> = case[1].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            assert_eq!(got, want);
        }
        for case in c["credits"].as_array().unwrap() {
            assert_eq!(super::find_credit(&case[0], 0), case[1].as_str().map(String::from), "{case}");
        }
    }
}
