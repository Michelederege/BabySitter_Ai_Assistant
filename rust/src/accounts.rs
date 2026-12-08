//! Linked accounts, read only: Gmail, Google Calendar and Drive (a personal and a school
//! account), Outlook mail, the Outlook calendar and OneDrive, and a Blackboard calendar feed
//! (google_account.py, microsoft_account.py, blackboard.py, inbox.py).
//!
//! Only GET requests go to the services, plus the sign-in itself. Nothing is sent, moved,
//! changed or deleted. Each sign-in is encrypted for this Windows user (DPAPI) in its own
//! file, never in settings.json and never in the log or an error message.

use base64::Engine as _;
use serde_json::{json, Value};
use sha2::Digest;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::time::Duration;

type Fetch<'a> = &'a dyn Fn(&str, &str) -> Result<Value, String>;

fn now_secs() -> i64 { chrono::Utc::now().timestamp() }

fn agent(seconds: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(seconds)).redirects(0).user_agent("BabySitter").build()
}

fn cut(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn items<'a>(v: &'a Value, key: &str) -> Vec<&'a serde_json::Map<String, Value>> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).collect()).unwrap_or_default()
}

fn field(m: &serde_json::Map<String, Value>, key: &str) -> String { m.get(key).map(text_of).unwrap_or_default() }

fn or(s: String, fallback: &str) -> String { if s.is_empty() { fallback.to_string() } else { s } }

// ---- Google ------------------------------------------------------------------------------

const GMAIL_LIST_URL: &str = "https://gmail.googleapis.com/gmail/v1/users/me/messages?q=is%3Aunread&maxResults=5";
const GMAIL_VIEW_URL: &str = "https://gmail.googleapis.com/gmail/v1/users/me/messages?q=is%3Aunread&maxResults=8";
const GMAIL_GET_PREFIX: &str = "https://gmail.googleapis.com/gmail/v1/users/me/messages/";
const GMAIL_META: &str = "?format=metadata&metadataHeaders=From&metadataHeaders=Subject&metadataHeaders=Date";
const CALENDAR_URL: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
const DRIVE_LIST_URL: &str = "https://www.googleapis.com/drive/v3/files?pageSize=8&orderBy=modifiedTime%20desc&q=trashed%3Dfalse&fields=files(id,name,modifiedTime)";
const DOCS_LIST_URL: &str = "https://www.googleapis.com/drive/v3/files";
pub const GOOGLE_AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const GOOGLE_TOKEN: &str = "https://oauth2.googleapis.com/token";
pub const GOOGLE_REDIRECT: &str = "http://127.0.0.1:8765/babysitter";
const GOOGLE_SCOPES: &str = "https://www.googleapis.com/auth/gmail.readonly https://www.googleapis.com/auth/calendar.readonly https://www.googleapis.com/auth/drive.readonly";
const DRIVE_FILE_LIMIT: usize = 25 * 1024 * 1024;
/// A Google project in Testing mode ends the sign-in seven days after it was made.
const TESTING_SIGN_IN_DAYS: i64 = 7;

pub fn normalize_google_token(raw: &str) -> Result<String, String> {
    let token = raw.trim();
    if token.is_empty() || token.chars().any(|c| "\r\n\t ".contains(c)) {
        return Err("Paste the token as one line, with no spaces.".into());
    }
    if token.len() < 20 || token.len() > 4096 {
        return Err("That does not look like a Google token.".into());
    }
    if !token.chars().all(|c| c.is_ascii_alphanumeric() || "-._~+/=".contains(c)) {
        return Err("That does not look like a Google token.".into());
    }
    Ok(token.to_string())
}

fn safe_id(v: &str) -> bool { !v.is_empty() && v.chars().count() <= 128 && v.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') }

fn header_of(message: &Value, name: &str, fallback: &str) -> String {
    let wanted = name.to_lowercase();
    for h in message.get("payload").and_then(|p| p.get("headers")).and_then(Value::as_array).into_iter().flatten() {
        if h.get("name").map(text_of).unwrap_or_default().to_lowercase() == wanted {
            let v = h.get("value").map(text_of).unwrap_or_default();
            return cut(&or(v, fallback), 120);
        }
    }
    fallback.to_string()
}

fn subject_of(message: &Value) -> String { or(header_of(message, "Subject", "(no subject)"), "(no subject)") }

pub fn unread_speech(subjects: &[String], extra: usize) -> String {
    let clean: Vec<&str> = subjects.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if clean.is_empty() {
        return "No unread mail.".into();
    }
    let mut speech = format!("Unread mail: {}.", clean.iter().take(3).cloned().collect::<Vec<_>>().join("; "));
    if extra > 0 {
        speech += &format!(" {extra} more unread.");
    }
    speech
}

fn event_start(item: &serde_json::Map<String, Value>) -> String {
    let start = item.get("start").and_then(Value::as_object);
    start.map(|s| or(field(s, "dateTime"), &field(s, "date"))).unwrap_or_default()
}

pub fn event_lines(payload: &Value) -> Vec<String> {
    items(payload, "items")
        .into_iter()
        .map(|item| {
            let summary = cut(&or(field(item, "summary"), "Busy"), 80);
            let when = event_start(item);
            if when.is_empty() { summary } else { format!("{summary} at {when}") }
        })
        .take(5)
        .collect()
}

pub fn calendar_speech(lines: &[String]) -> String {
    if lines.is_empty() {
        return "Nothing coming up on the calendar.".into();
    }
    format!("Coming up: {}.", lines.iter().take(3).cloned().collect::<Vec<_>>().join(". "))
}

fn encode(pairs: &[(&str, &str)]) -> String {
    let mut s = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        s.append_pair(k, v);
    }
    // Python's urlencode writes a space as +, the same as this.
    s.finish()
}

pub fn calendar_request_url(now: chrono::DateTime<chrono::Utc>) -> String {
    let stamp = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    format!("{CALENDAR_URL}?{}", encode(&[("maxResults", "5"), ("singleEvents", "true"), ("orderBy", "startTime"), ("timeMin", &stamp)]))
}

fn bearer_get(url: &str, token: &str, accept: &str, seconds: u64) -> Result<ureq::Response, ureq::Error> {
    agent(seconds).get(url).set("Authorization", &format!("Bearer {token}")).set("Accept", accept).call()
}

/// GET one allowlisted Google address. The token stays in the header.
pub fn google_get_json(url: &str, token: &str) -> Result<Value, String> {
    crate::security::require_google_url(url)?;
    if token.is_empty() || token.chars().any(char::is_whitespace) {
        return Err("There is no Google token saved.".into());
    }
    let resp = match bearer_get(url, token, "application/json", 8) {
        Ok(r) => r,
        Err(ureq::Error::Status(401, _)) => return Err("The Google sign-in expired. Sign in again on Tools.".into()),
        Err(ureq::Error::Status(..)) => return Err("Google refused the read. Mail and the calendar were not changed.".into()),
        Err(_) => return Err("Google did not answer. Mail and the calendar were not changed.".into()),
    };
    let mut raw = Vec::new();
    let _ = resp.into_reader().take(200_000).read_to_end(&mut raw);
    match serde_json::from_slice::<Value>(&raw) {
        Ok(v) if v.is_object() => Ok(v),
        _ => Err("Google sent something BabySitter could not read. Nothing was changed.".into()),
    }
}

fn google_get_bytes(url: &str, token: &str, limit: usize) -> Result<Vec<u8>, String> {
    crate::security::require_google_url(url)?;
    let resp = match bearer_get(url, token, "*/*", 20) {
        Ok(r) => r,
        Err(ureq::Error::Status(..)) => return Err("Google refused the file. Nothing was changed.".into()),
        Err(_) => return Err("The Drive file could not be read. Nothing was changed.".into()),
    };
    let mut raw = Vec::new();
    resp.into_reader().take(limit as u64 + 1).read_to_end(&mut raw).map_err(|_| "The Drive file could not be read. Nothing was changed.".to_string())?;
    if raw.len() > limit {
        return Err("That Drive file is larger than 25 MB, so it was not read.".into());
    }
    Ok(raw)
}

fn google_get_text(url: &str, token: &str) -> Result<String, String> {
    let raw = google_get_bytes(url, token, 80_000).map_err(|e| e.replace("The Drive file", "The Google Doc").replace("the file", "the document"))?;
    let text = String::from_utf8_lossy(&raw[..raw.len().min(80_000)]).to_string();
    if text.contains(token) {
        return Err("The Google Doc could not be shown.".into());
    }
    Ok(text)
}

pub fn drive_search_url(name: &str) -> Result<String, String> {
    let words: String = cut(&name.split_whitespace().collect::<Vec<_>>().join(" "), 80);
    if words.is_empty() {
        return Err("Say part of the file's name.".into());
    }
    let escaped = words.replace('\\', "\\\\").replace('\'', "\\'");
    let q = format!("name contains '{escaped}' and trashed=false");
    Ok(format!(
        "{DOCS_LIST_URL}?{}",
        encode(&[("pageSize", "8"), ("orderBy", "modifiedTime desc"), ("q", &q), ("fields", "files(id,name,modifiedTime,mimeType,size)")])
    ))
}

fn drive_kind(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "application/vnd.google-apps.document" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => ".docx",
        "text/plain" => ".txt",
        "text/markdown" => ".md",
        "text/csv" => ".csv",
        _ => return None,
    })
}

/// One Drive file found by name, as plain text: (its name, its text). Never saved to disk.
pub fn drive_text(name: &str, token: &str) -> Result<(String, String), String> {
    let payload = google_get_json(&drive_search_url(name)?, token)?;
    let files = items(&payload, "files");
    if files.is_empty() {
        return Err(format!("No Drive file has {name} in its name."));
    }
    let Some(item) = files.iter().find(|f| drive_kind(&field(f, "mimeType")).is_some()) else {
        return Err(format!("{} is not a Google Doc, Word file, or text file, so it was not read.", or(field(files[0], "name"), "That file")));
    };
    let (id, fname) = (field(item, "id"), or(field(item, "name"), "file"));
    if !safe_id(&id) {
        return Err("That Drive file could not be read.".into());
    }
    let kind = drive_kind(&field(item, "mimeType")).unwrap();
    let text = if kind == "doc" {
        cut(&google_get_text(&format!("https://www.googleapis.com/drive/v3/files/{id}/export?mimeType=text/plain"), token)?, crate::filetext::TEXT_LIMIT)
    } else {
        let data = google_get_bytes(&format!("https://www.googleapis.com/drive/v3/files/{id}?alt=media"), token, DRIVE_FILE_LIMIT)?;
        let shown = if fname.to_lowercase().ends_with(kind) { fname.clone() } else { format!("{fname}{kind}") };
        crate::filetext::text_from_bytes(&data, &shown)?
    };
    Ok((fname, text))
}

fn mail_view(fetch: Fetch, token: &str, prefix: &str) -> Result<(Vec<String>, String), String> {
    let listing = fetch(GMAIL_VIEW_URL, token)?;
    let messages = items(&listing, "messages");
    if messages.is_empty() {
        return Ok((vec![], if prefix == "Mail" { "No unread mail.".into() } else { format!("No unread {}.", prefix.to_lowercase()) }));
    }
    let (mut rows, mut subjects) = (vec![], vec![]);
    for m in messages.iter().take(8) {
        let id = field(m, "id");
        if !safe_id(&id) {
            continue;
        }
        let detail = fetch(&format!("{GMAIL_GET_PREFIX}{id}{GMAIL_META}"), token)?;
        let subject = subject_of(&detail);
        let sender = header_of(&detail, "From", "Unknown");
        let when = header_of(&detail, "Date", "");
        let mut shown = format!("{prefix} · {sender} · {subject}");
        if !when.is_empty() {
            shown += &format!(" · {}", cut(&when, 32));
        }
        subjects.push(subject);
        rows.push(shown);
    }
    let extra = messages.len().saturating_sub(subjects.len());
    let label = if prefix == "Mail" { "Unread mail".to_string() } else { format!("Unread {}", prefix.to_lowercase()) };
    Ok((rows, unread_speech(&subjects, extra).replacen("Unread mail", &label, 1)))
}

fn calendar_view(fetch: Fetch, token: &str, prefix: &str) -> Result<(Vec<String>, String), String> {
    let payload = fetch(&calendar_request_url(chrono::Utc::now()), token)?;
    let mut rows = vec![];
    for item in items(&payload, "items").into_iter().take(8) {
        let mut shown = format!("{prefix} · {}", cut(&or(field(item, "summary"), "Busy"), 80));
        let when = event_start(item);
        if !when.is_empty() {
            shown += &format!(" · {when}");
        }
        let place = cut(&field(item, "location"), 60);
        if !place.is_empty() {
            shown += &format!(" · {place}");
        }
        rows.push(shown);
    }
    let mut speech = calendar_speech(&event_lines(&payload));
    if prefix != "Calendar" {
        speech = speech.replacen("Coming up", prefix, 1).replace("Nothing coming up on the calendar.", &format!("Nothing coming up on {prefix}."));
    }
    Ok((rows, speech))
}

fn drive_view(fetch: Fetch, token: &str, prefix: &str) -> Result<(Vec<String>, String), String> {
    let payload = fetch(DRIVE_LIST_URL, token)?;
    let (mut rows, mut names) = (vec![], vec![]);
    for item in items(&payload, "files").into_iter().take(8) {
        let name = cut(&or(field(item, "name"), "Untitled"), 80);
        let when = cut(&field(item, "modifiedTime"), 16).replace('T', " ");
        rows.push(if when.is_empty() { format!("{prefix} · {name}") } else { format!("{prefix} · {name} · {when}") });
        names.push(name);
    }
    if names.is_empty() {
        return Ok((vec![], format!("No files in {prefix}.")));
    }
    Ok((rows, format!("{prefix}: {}.", names.iter().take(3).cloned().collect::<Vec<_>>().join(", "))))
}

/// Ids and titles of unread mail and coming events, for "what is new".
fn google_index(fetch: Fetch, token: &str) -> (Vec<String>, Vec<String>) {
    let (mut ids, mut titles) = (vec![], vec![]);
    if let Ok(listing) = fetch(GMAIL_LIST_URL, token) {
        for m in items(&listing, "messages").into_iter().take(5) {
            let id = field(m, "id");
            if !safe_id(&id) {
                continue;
            }
            let Ok(detail) = fetch(&format!("{GMAIL_GET_PREFIX}{id}?format=metadata&metadataHeaders=Subject"), token) else { break };
            ids.push(id);
            titles.push(subject_of(&detail));
        }
    }
    if let Ok(payload) = fetch(&calendar_request_url(chrono::Utc::now()), token) {
        for item in items(&payload, "items").into_iter().take(5) {
            let title = cut(&or(field(item, "summary"), "Busy"), 80);
            let id = or(field(item, "id"), &title);
            if id.chars().any(char::is_whitespace) {
                continue;
            }
            ids.push(cut(&id, 200));
            titles.push(title);
        }
    }
    (ids, titles)
}

/// Rows, short speeches and problems. One failed read does not hide the others.
fn read_google(fetch: Fetch, token: &str, mail: &str, calendar: &str, drive: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut rows, mut speeches, mut problems) = (vec![], vec![], vec![]);
    let calls: [(&str, Box<dyn Fn() -> Result<(Vec<String>, String), String>>); 3] = [
        (mail, Box::new(|| mail_view(fetch, token, mail))),
        (calendar, Box::new(|| calendar_view(fetch, token, calendar))),
        (drive, Box::new(|| drive_view(fetch, token, drive))),
    ];
    for (label, call) in calls.iter() {
        match call() {
            Ok((found, speech)) => {
                rows.extend(found);
                if !speech.is_empty() {
                    speeches.push(speech);
                }
            }
            Err(e) => {
                problems.push(format!("{label}: {e}"));
                rows.push(format!("{label} · could not be read"));
            }
        }
    }
    (rows, speeches, problems)
}

pub fn clean_google_client_secret(v: &str) -> Result<String, String> { crate::security::clean_google_client_secret(v) }

/// The id and secret from the client file Google downloads for a Desktop app.
pub fn client_from_file(path: &std::path::Path) -> Result<(String, String), String> {
    let raw: Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or("That file could not be read. Choose the client_secret_….json file Google gave you.")?;
    let Some(block) = raw.get("installed").filter(|b| b.is_object()) else {
        if raw.get("web").map(Value::is_object).unwrap_or(false) {
            return Err("That is a Web client. In Google Cloud, create a client of type Desktop app instead.".into());
        }
        return Err("That is not a Google client file. Choose the client_secret_….json file for a Desktop app.".into());
    };
    Ok((
        crate::security::clean_google_client_id(&block.get("client_id").map(text_of).unwrap_or_default())?,
        clean_google_client_secret(&block.get("client_secret").map(text_of).unwrap_or_default())?,
    ))
}

/// One sentence when the weekly sign-in ends within a day, else "".
pub fn signout_warning(bundle: Option<&Value>, account: &str, now: i64) -> String {
    let Some(b) = bundle else { return String::new() };
    let signed = b.get("signed_in_at").and_then(Value::as_i64).unwrap_or(0);
    if signed == 0 {
        return String::new();
    }
    let left = signed + TESTING_SIGN_IN_DAYS * 86400 - now;
    if left <= 0 || left > 86400 {
        return String::new();
    }
    let hours = (left / 3600).max(1);
    format!(
        "{account} will ask you to sign in again in about {hours} hour{}. Google ends a test project's sign-in every 7 days. Sign in again now and mail keeps coming.",
        if hours != 1 { "s" } else { "" }
    )
}

// ---- sign-in (OAuth with PKCE, a one-page listener on this PC) -----------------------------

pub fn pkce_pair() -> (String, String) {
    let mut bytes = [0u8; 48];
    rand::Rng::fill(&mut rand::thread_rng(), &mut bytes[..]);
    let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

pub fn google_authorization_url(client_id: &str, state: &str, challenge: &str, prompt: &str) -> Result<String, String> {
    let id = crate::security::clean_google_client_id(client_id)?;
    Ok(format!(
        "{GOOGLE_AUTH}?{}",
        encode(&[
            ("client_id", &id),
            ("redirect_uri", GOOGLE_REDIRECT),
            ("response_type", "code"),
            ("scope", GOOGLE_SCOPES),
            ("state", state),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
            ("access_type", "offline"),
            ("prompt", if prompt.is_empty() { "consent" } else { prompt }),
        ])
    ))
}

pub fn code_from_redirect(path: &str, expected_state: &str, service: &str) -> Result<String, String> {
    let full = if path.contains("://") { path.to_string() } else { format!("http://127.0.0.1{path}") };
    let u = url::Url::parse(&full).map_err(|_| format!("{service} sign-in did not match. Nothing was saved."))?;
    let get = |k: &str| u.query_pairs().find(|(a, _)| a == k).map(|(_, b)| b.into_owned());
    if get("state").unwrap_or_default() != expected_state {
        return Err(format!("{service} sign-in did not match. Nothing was saved."));
    }
    if get("error").is_some() {
        return Err(format!("{service} sign-in was cancelled. Nothing was saved."));
    }
    let code = get("code").unwrap_or_default();
    if code.is_empty() || code.len() > 512 || code.chars().any(char::is_whitespace) {
        return Err(format!("{service} did not return a sign-in code. Nothing was saved."));
    }
    Ok(code)
}

/// One page on 127.0.0.1:8765 that takes the sign-in code. The code is never logged.
pub fn listen_for_code(expected_state: &str, service: &str, seconds: u64, on_ready: impl FnOnce()) -> Result<String, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:8765").map_err(|_| "Sign-in could not listen on this PC. Nothing was saved.".to_string())?;
    listener.set_nonblocking(true).ok();
    on_ready();
    let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(false).ok();
                stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut line = String::new();
                let _ = BufReader::new(&stream).read_line(&mut line);
                let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
                if !path.starts_with("/babysitter") {
                    // A browser asking for its icon: answer and keep waiting.
                    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    continue;
                }
                let result = code_from_redirect(&path, expected_state, service);
                let body: &[u8] = if result.is_ok() { b"You can close this window and go back to BabySitter." } else { b"BabySitter could not finish sign-in. You can close this window." };
                let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = stream.write_all(body);
                return result;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if std::time::Instant::now() > deadline {
                    return Err("Sign-in timed out. Nothing was saved.".into());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return Err("Sign-in could not listen on this PC. Nothing was saved.".into()),
        }
    }
}

fn clean_ms_token(raw: &str) -> Result<String, String> {
    let t = raw.trim();
    if !(20..=16384).contains(&t.len()) || !t.chars().all(|c| c.is_ascii_alphanumeric() || "-._~+/=*!$".contains(c)) {
        return Err("Microsoft sent a token BabySitter will not keep.".into());
    }
    Ok(t.to_string())
}

/// The token reply as a bundle: {access_token, refresh_token, expires_at}.
fn parse_token(payload: &Value, service: &str, now: i64) -> Result<Value, String> {
    if !payload.is_object() || payload.get("error").map(|e| !e.is_null()).unwrap_or(false) {
        let detail = payload.get("error_description").map(text_of).unwrap_or_default();
        if service == "Microsoft" && (detail.contains("AADSTS65001") || detail.to_lowercase().contains("consent")) {
            return Err("Your school has to approve BabySitter before it can read this account. Nothing was saved.".into());
        }
        return Err(format!("{service} refused the sign-in. Nothing was saved."));
    }
    let clean = |s: &str| if service == "Google" { normalize_google_token(s) } else { clean_ms_token(s) };
    let access = clean(&payload.get("access_token").map(text_of).unwrap_or_default())?;
    let refresh = payload.get("refresh_token").map(text_of).unwrap_or_default();
    let refresh = if refresh.is_empty() { refresh } else { clean(&refresh)? };
    let expires = payload.get("expires_in").and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(3600);
    Ok(json!({"access_token": access, "refresh_token": refresh, "expires_at": now + expires.max(60)}))
}

fn post_token(url: &str, fields: &[(&str, &str)], service: &str) -> Result<Value, String> {
    let resp = match agent(12).post(url).set("Accept", "application/json").send_form(fields) {
        Ok(r) => r,
        // Both services explain a refusal in the body.
        Err(ureq::Error::Status(_, r)) => r,
        Err(_) => return Err(format!("{service} did not finish sign-in. Nothing was saved.")),
    };
    let mut raw = Vec::new();
    let _ = resp.into_reader().take(200_000).read_to_end(&mut raw);
    let payload: Value = serde_json::from_slice(&raw).map_err(|_| format!("{service} sent something BabySitter could not read. Nothing was saved."))?;
    parse_token(&payload, service, now_secs())
}

pub fn google_exchange(client_id: &str, code: &str, verifier: &str, secret: &str) -> Result<Value, String> {
    let id = crate::security::clean_google_client_id(client_id)?;
    let mut fields = vec![("client_id", id.as_str()), ("code", code), ("code_verifier", verifier), ("grant_type", "authorization_code"), ("redirect_uri", GOOGLE_REDIRECT)];
    // A Desktop app client needs its secret here (Google says it is not confidential).
    let s = if secret.is_empty() { String::new() } else { clean_google_client_secret(secret)? };
    if !s.is_empty() {
        fields.push(("client_secret", &s));
    }
    post_token(GOOGLE_TOKEN, &fields, "Google")
}

fn google_refresh(client_id: &str, refresh: &str, secret: &str) -> Result<Value, String> {
    let kept = normalize_google_token(refresh)?;
    let id = crate::security::clean_google_client_id(client_id)?;
    let mut fields = vec![("client_id", id.as_str()), ("refresh_token", kept.as_str()), ("grant_type", "refresh_token")];
    let s = if secret.is_empty() { String::new() } else { clean_google_client_secret(secret)? };
    if !s.is_empty() {
        fields.push(("client_secret", &s));
    }
    let mut b = post_token(GOOGLE_TOKEN, &fields, "Google")?;
    if b["refresh_token"].as_str().unwrap_or("").is_empty() {
        b["refresh_token"] = json!(kept);
    }
    Ok(b)
}

// ---- Microsoft -----------------------------------------------------------------------------

pub const MS_AUTH: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
pub const MS_TOKEN: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
/// Register "http://localhost" as a Mobile and desktop redirect; Microsoft ignores the port.
pub const MS_REDIRECT: &str = "http://localhost:8765/babysitter";
const MS_SCOPES: &str = "offline_access User.Read Mail.Read Calendars.Read Files.Read";
const GRAPH: &str = "https://graph.microsoft.com/v1.0/me/";

/// Graph reads of your own mail, calendar and files, and the sign-in pages. Nothing else.
pub fn require_microsoft_url(u: &str) -> Result<(), String> {
    let p = url::Url::parse(u).map_err(|_| "That Microsoft address is not allowed.")?;
    if p.scheme() != "https" || !p.username().is_empty() || p.password().is_some() {
        return Err("That Microsoft address is not allowed.".into());
    }
    let host = p.host_str().unwrap_or("").to_lowercase();
    let path = p.path();
    if host == "graph.microsoft.com" && ["/v1.0/me/mailFolders/inbox/messages", "/v1.0/me/calendarView", "/v1.0/me/drive/recent"].iter().any(|r| path.starts_with(r)) {
        return Ok(());
    }
    if host == "login.microsoftonline.com" && (path == "/common/oauth2/v2.0/authorize" || path == "/common/oauth2/v2.0/token") {
        return Ok(());
    }
    Err("Outlook, the calendar, and OneDrive only use the read-only addresses.".into())
}

pub fn ms_authorization_url(client_id: &str, state: &str, challenge: &str) -> Result<String, String> {
    let id = crate::security::clean_microsoft_client_id(client_id)?;
    let u = format!(
        "{MS_AUTH}?{}",
        encode(&[
            ("client_id", &id),
            ("response_type", "code"),
            ("redirect_uri", MS_REDIRECT),
            ("response_mode", "query"),
            ("scope", MS_SCOPES),
            ("state", state),
            ("code_challenge", challenge),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ])
    );
    require_microsoft_url(&u)?;
    Ok(u)
}

pub fn ms_exchange(client_id: &str, code: &str, verifier: &str) -> Result<Value, String> {
    let id = crate::security::clean_microsoft_client_id(client_id)?;
    post_token(MS_TOKEN, &[("client_id", &id), ("grant_type", "authorization_code"), ("code", code), ("redirect_uri", MS_REDIRECT), ("code_verifier", verifier), ("scope", MS_SCOPES)], "Microsoft")
}

fn ms_refresh(client_id: &str, refresh: &str) -> Result<Value, String> {
    let kept = clean_ms_token(refresh)?;
    let id = crate::security::clean_microsoft_client_id(client_id)?;
    let mut b = post_token(MS_TOKEN, &[("client_id", &id), ("grant_type", "refresh_token"), ("refresh_token", &kept), ("scope", MS_SCOPES)], "Microsoft")?;
    if b["refresh_token"].as_str().unwrap_or("").is_empty() {
        b["refresh_token"] = json!(kept);
    }
    Ok(b)
}

pub fn ms_get_json(url: &str, token: &str) -> Result<Value, String> {
    require_microsoft_url(url)?;
    let resp = match bearer_get(url, token, "application/json", 10) {
        Ok(r) => r,
        Err(ureq::Error::Status(401, _)) => return Err("The Microsoft sign-in expired. Sign in again on Accounts and home.".into()),
        Err(ureq::Error::Status(..)) => return Err("Microsoft refused the read. Nothing was changed.".into()),
        Err(_) => return Err("Microsoft did not answer. Nothing was changed.".into()),
    };
    let mut raw = Vec::new();
    let _ = resp.into_reader().take(400_000).read_to_end(&mut raw);
    match serde_json::from_slice::<Value>(&raw) {
        Ok(v) if v.is_object() => Ok(v),
        _ => Err("Microsoft sent something BabySitter could not read. Nothing was changed.".into()),
    }
}

fn ms_mail_url() -> String {
    format!("{GRAPH}mailFolders/inbox/messages?{}", encode(&[("$filter", "isRead eq false"), ("$top", "8"), ("$select", "id,subject,from,receivedDateTime")]))
}
fn ms_files_url() -> String { format!("{GRAPH}drive/recent?{}", encode(&[("$top", "8")])) }

pub fn ms_calendar_url(now: chrono::DateTime<chrono::Utc>) -> String {
    let f = |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    format!(
        "{GRAPH}calendarView?{}",
        encode(&[
            ("startDateTime", &f(now)),
            ("endDateTime", &f(now + chrono::Duration::days(7))),
            ("$top", "8"),
            ("$orderby", "start/dateTime"),
            ("$select", "id,subject,start,location"),
        ])
    )
}

fn sender(m: &serde_json::Map<String, Value>) -> String {
    let a = m.get("from").and_then(|f| f.get("emailAddress"));
    let pick = |k: &str| a.and_then(|a| a.get(k)).map(text_of).unwrap_or_default();
    cut(&or(or(pick("name"), &pick("address")), "Unknown"), 60)
}

fn read_outlook(fetch: Fetch, token: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut rows, mut speeches, mut problems) = (vec![], vec![], vec![]);
    match fetch(&ms_mail_url(), token) {
        Ok(v) => {
            let mail = items(&v, "value");
            let subjects: Vec<String> = mail.iter().map(|m| cut(&or(field(m, "subject"), "(no subject)"), 120)).collect();
            rows.extend(mail.iter().zip(&subjects).map(|(m, s)| format!("Outlook · {} · {s}", sender(m))));
            speeches.push(if subjects.is_empty() { "No unread Outlook mail.".into() } else { format!("Unread Outlook mail: {}.", subjects.iter().take(3).cloned().collect::<Vec<_>>().join("; ")) });
        }
        Err(e) => {
            problems.push(format!("Outlook: {e}"));
            rows.push("Outlook · could not be read".into());
        }
    }
    match fetch(&ms_calendar_url(chrono::Utc::now()), token) {
        Ok(v) => {
            let events = items(&v, "value");
            let titles: Vec<String> = events.iter().map(|m| cut(&or(field(m, "subject"), "Busy"), 80)).collect();
            for (m, t) in events.iter().zip(&titles) {
                let when = cut(&m.get("start").and_then(|s| s.get("dateTime")).map(text_of).unwrap_or_default(), 16).replace('T', " ");
                rows.push(if when.is_empty() { format!("Outlook calendar · {t}") } else { format!("Outlook calendar · {t} · {when}") });
            }
            speeches.push(if titles.is_empty() { "Nothing coming up on the Outlook calendar.".into() } else { format!("Outlook calendar: {}.", titles.iter().take(3).cloned().collect::<Vec<_>>().join(". ")) });
        }
        Err(e) => {
            problems.push(format!("Outlook calendar: {e}"));
            rows.push("Outlook calendar · could not be read".into());
        }
    }
    match fetch(&ms_files_url(), token) {
        Ok(v) => {
            let names: Vec<String> = items(&v, "value").iter().map(|m| cut(&or(field(m, "name"), "Untitled"), 80)).collect();
            rows.extend(names.iter().map(|n| format!("OneDrive · {n}")));
            if !names.is_empty() {
                speeches.push(format!("OneDrive: {}.", names.iter().take(3).cloned().collect::<Vec<_>>().join(", ")));
            }
        }
        Err(e) => {
            problems.push(format!("OneDrive: {e}"));
            rows.push("OneDrive · could not be read".into());
        }
    }
    (rows, speeches, problems)
}

fn outlook_index(fetch: Fetch, token: &str) -> (Vec<String>, Vec<String>) {
    let (mut ids, mut titles) = (vec![], vec![]);
    for u in [ms_mail_url(), ms_calendar_url(chrono::Utc::now())] {
        let Ok(v) = fetch(&u, token) else { continue };
        for m in items(&v, "value") {
            let id = field(m, "id");
            if !id.is_empty() {
                ids.push(cut(&id, 200));
                titles.push(cut(&or(field(m, "subject"), "Outlook item"), 80));
            }
        }
    }
    (ids, titles)
}

// ---- Blackboard ------------------------------------------------------------------------------

/// Https only, a public host name, and a calendar-shaped path.
pub fn require_feed_url(raw: &str) -> Result<String, String> {
    let u = url::Url::parse(raw.trim()).map_err(|_| "The Blackboard link has to be an https address from your school.".to_string())?;
    let host = u.host_str().unwrap_or("").to_lowercase().trim_end_matches('.').to_string();
    let path = u.path().to_lowercase();
    if u.scheme() != "https" || host.is_empty() || !u.username().is_empty() || u.password().is_some() {
        return Err("The Blackboard link has to be an https address from your school.".into());
    }
    if host == "localhost" || host == "localhost.localdomain" || host.ends_with(".local") || host.ends_with(".internal") {
        return Err("That Blackboard link points at this computer. Nothing was fetched.".into());
    }
    if matches!(u.host(), Some(url::Host::Ipv4(_)) | Some(url::Host::Ipv6(_))) || !host.chars().any(|c| c.is_alphabetic()) {
        return Err("Use the school's web name, not a numeric address. Nothing was fetched.".into());
    }
    if !(path.ends_with(".ics") || path.contains("calendar") || path.contains("webapps") || path.contains("/learn/")) {
        return Err("That link does not look like a Blackboard calendar feed. In Blackboard, open the calendar and copy the external calendar link.".into());
    }
    Ok(u.to_string())
}

fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for raw in text.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        if (raw.starts_with(' ') || raw.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().unwrap().push_str(&raw[1..]);
        } else {
            lines.push(raw.to_string());
        }
    }
    lines
}

/// The event's day on this PC's calendar, as YYYYMMDD. A time ending in Z is UTC.
fn stamp(value: &str) -> String {
    let raw = value.rsplit(':').next().unwrap_or("").trim().to_uppercase();
    if raw.ends_with('Z') {
        if let Ok(t) = chrono::NaiveDateTime::parse_from_str(&raw, "%Y%m%dT%H%M%SZ") {
            return t.and_utc().with_timezone(&chrono::Local).format("%Y%m%d").to_string();
        }
    }
    raw.chars().filter(|c| c.is_ascii_digit()).take(8).collect()
}

/// Upcoming events as (summary, when).
pub fn events_from_ics(text: &str, today: chrono::DateTime<chrono::Local>, limit: usize) -> Vec<(String, String)> {
    let floor = today.format("%Y%m%d").to_string();
    let mut found: Vec<(String, String, String)> = vec![];
    let (mut summary, mut when, mut inside) = (String::new(), String::new(), false);
    for line in unfold(text) {
        if line == "BEGIN:VEVENT" {
            inside = true;
            summary.clear();
            when.clear();
            continue;
        }
        if line == "END:VEVENT" {
            if inside && !summary.trim().is_empty() {
                found.push((stamp(&when), cut(summary.trim(), 80), cut(when.trim(), 40)));
            }
            inside = false;
            continue;
        }
        if !inside {
            continue;
        }
        if line.starts_with("SUMMARY") {
            summary = line.splitn(2, ':').last().unwrap_or("").replace("\\,", ",").replace("\\n", " ");
        } else if line.starts_with("DTSTART") {
            when = line.splitn(2, ':').last().unwrap_or("").to_string();
        }
    }
    let mut upcoming: Vec<_> = found.into_iter().filter(|f| f.0.is_empty() || f.0 >= floor).collect();
    upcoming.sort_by(|a, b| (if a.0.is_empty() { "99999999" } else { &a.0 }).cmp(if b.0.is_empty() { "99999999" } else { &b.0 }));
    upcoming.into_iter().take(limit).map(|(_, s, w)| (s, w)).collect()
}

pub fn blackboard_speech(events: &[(String, String)]) -> String {
    if events.is_empty() {
        return "Nothing coming up on Blackboard.".into();
    }
    format!("Blackboard: {}.", events.iter().take(3).map(|e| e.0.clone()).collect::<Vec<_>>().join(", "))
}

fn blackboard_rows(events: &[(String, String)]) -> Vec<String> {
    events.iter().map(|(s, w)| if w.is_empty() { format!("Blackboard · {s}") } else { format!("Blackboard · {s} · {w}") }).collect()
}

/// GET one checked https feed. Each redirect is checked again.
fn fetch_feed(link: &str) -> Result<String, String> {
    let mut url = require_feed_url(link)?;
    for _ in 0..5 {
        let resp = match agent(12).get(&url).set("Accept", "text/calendar").call() {
            Ok(r) => r,
            Err(_) => return Err("Blackboard did not answer. Nothing was changed.".into()),
        };
        if (300..400).contains(&resp.status()) {
            let next = resp.header("Location").unwrap_or("").to_string();
            let joined = url::Url::parse(&url).and_then(|b| b.join(&next)).map(|u| u.to_string()).unwrap_or(next);
            url = require_feed_url(&joined)?;
            continue;
        }
        let mut raw = Vec::new();
        resp.into_reader().take(1_000_001).read_to_end(&mut raw).map_err(|_| "Blackboard did not answer. Nothing was changed.".to_string())?;
        if raw.len() > 1_000_000 {
            return Err("That Blackboard feed was larger than expected. Nothing was kept.".into());
        }
        return Ok(String::from_utf8_lossy(&raw).to_string());
    }
    Err("Blackboard did not answer. Nothing was changed.".into())
}

// ---- the encrypted files -----------------------------------------------------------------------

fn save_protected(path: &PathBuf, text: &str, description: &str) -> Result<(), String> {
    let blob = crate::privatefile::protect_blob(text.as_bytes(), description).map_err(|_| "Windows could not encrypt it. Nothing was saved.".to_string())?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("dpapi.tmp");
    std::fs::write(&tmp, blob).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn load_protected(path: &PathBuf) -> Result<Option<String>, String> {
    let Ok(data) = std::fs::read(path) else { return Ok(None) };
    if data.is_empty() {
        return Ok(None);
    }
    let raw = crate::privatefile::unprotect_blob(&data).map_err(|_| "Windows could not read the saved sign-in. Sign in again.".to_string())?;
    String::from_utf8(raw).map(Some).map_err(|_| "The saved sign-in was unreadable. Sign in again.".to_string())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Which {
    Google,
    School,
    Microsoft,
}

impl Which {
    pub fn path(self) -> PathBuf {
        match self {
            Which::Google => crate::paths::google_token_path(),
            Which::School => crate::paths::google_school_token_path(),
            Which::Microsoft => crate::paths::secrets_dir().join("microsoft.dpapi"),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Which::Google => "Google",
            Which::School => "School Google",
            Which::Microsoft => "Outlook",
        }
    }
}

pub fn linked(w: Which) -> bool { std::fs::metadata(w.path()).map(|m| m.len() > 0).unwrap_or(false) }

/// The saved bundle; a bare token (saved by hand in the Python app) is read too.
pub fn load_bundle(w: Which) -> Result<Option<Value>, String> {
    let Some(text) = load_protected(&w.path())? else { return Ok(None) };
    let raw = text.trim();
    if raw.starts_with('{') {
        let v: Value = serde_json::from_str(raw).map_err(|_| "The saved sign-in was unreadable. Sign in again.".to_string())?;
        return Ok(Some(v));
    }
    Ok(Some(json!({"access_token": normalize_google_token(raw)?, "refresh_token": "", "expires_at": 0})))
}

pub fn save_bundle(w: Which, bundle: &Value) -> Result<(), String> {
    let mut b = json!({
        "access_token": bundle["access_token"].as_str().unwrap_or(""),
        "refresh_token": bundle["refresh_token"].as_str().unwrap_or(""),
        "expires_at": bundle["expires_at"].as_i64().unwrap_or(0),
    });
    if let Some(s) = bundle.get("signed_in_at").and_then(Value::as_i64).filter(|s| *s > 0) {
        b["signed_in_at"] = json!(s);
    }
    let description = if w == Which::Microsoft { "BabySitter Microsoft sign-in" } else { "BabySitter Google token" };
    save_protected(&w.path(), &serde_json::to_string(&b).unwrap(), description)
}

pub fn delete(w: Which) -> Result<(), String> {
    match std::fs::remove_file(w.path()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("The saved sign-in could not be deleted.".into()),
    }
}

pub fn save_client_secret(secret: &str) -> Result<(), String> {
    save_protected(&crate::paths::google_client_secret_path(), &clean_google_client_secret(secret)?, "BabySitter Google client")
}

pub fn client_secret() -> String {
    load_protected(&crate::paths::google_client_secret_path()).ok().flatten().and_then(|s| clean_google_client_secret(&s).ok()).unwrap_or_default()
}

pub fn save_feed(link: &str) -> Result<(), String> {
    let checked = require_feed_url(link)?;
    save_protected(&crate::paths::blackboard_feed_path(), &checked, "BabySitter Blackboard feed")
}

pub fn feed_saved() -> bool { std::fs::metadata(crate::paths::blackboard_feed_path()).map(|m| m.len() > 0).unwrap_or(false) }

pub fn delete_feed() { let _ = std::fs::remove_file(crate::paths::blackboard_feed_path()); }

fn load_feed() -> Result<Option<String>, String> {
    match load_protected(&crate::paths::blackboard_feed_path()) {
        Ok(Some(s)) => require_feed_url(&s).map(Some),
        Ok(None) => Ok(None),
        Err(_) => Err("The saved Blackboard link could not be read. Save it again.".into()),
    }
}

/// A token that works now, refreshed when it is about to run out. Runs on the reading thread.
pub fn token_for(w: Which, client_id: &str) -> Result<Option<String>, String> {
    let Some(bundle) = load_bundle(w)? else { return Ok(None) };
    let refresh = bundle["refresh_token"].as_str().unwrap_or("").to_string();
    if !refresh.is_empty() && !client_id.is_empty() && bundle["expires_at"].as_i64().unwrap_or(0) < now_secs() + 60 {
        let mut fresh = match w {
            Which::Microsoft => ms_refresh(client_id, &refresh).map_err(|_| "The Microsoft sign-in expired. Sign in again on Accounts and home.".to_string())?,
            _ => google_refresh(client_id, &refresh, &client_secret()).map_err(|_| "The Google sign-in expired. Sign in again on Tools.".to_string())?,
        };
        // A refresh is not a new sign-in.
        if let Some(s) = bundle.get("signed_in_at") {
            fresh["signed_in_at"] = s.clone();
        }
        save_bundle(w, &fresh)?;
        return Ok(fresh["access_token"].as_str().map(str::to_string).filter(|s| !s.is_empty()));
    }
    Ok(bundle["access_token"].as_str().map(str::to_string).filter(|s| !s.is_empty()))
}

// ---- one read of everything (inbox.py) ----------------------------------------------------------

#[derive(Default, Debug, Clone)]
pub struct Inbox {
    pub rows: Vec<String>,
    pub speeches: Vec<String>,
    pub problems: Vec<String>,
    pub fresh_ids: Vec<String>,
    pub fresh_titles: Vec<String>,
}

pub struct Account {
    pub which: Which,
    pub token: Box<dyn Fn() -> Result<Option<String>, String> + Send>,
}

fn problem(account: &str, e: &str) -> String {
    let t = if e.is_empty() { "it could not be read" } else { e };
    let l = t.to_lowercase();
    if l.contains("expired") || l.contains("sign in again") {
        return format!("{account}: the sign-in expired. Sign in again on Tools.");
    }
    format!("{account}: {t}")
}

/// Read every account. One failure is one line; it never hides the rest.
pub fn gather(accounts: Vec<Account>, feed: bool, want_fresh: bool, google: Fetch, microsoft: Fetch, ics: &dyn Fn(&str) -> Result<String, String>) -> Inbox {
    let mut inbox = Inbox::default();
    let mut secrets: Vec<String> = vec![];
    for a in accounts {
        let name = a.which.name();
        let token = match (a.token)() {
            Ok(Some(t)) => t,
            Ok(None) => continue,
            Err(e) => {
                inbox.problems.push(problem(name, &e));
                inbox.rows.push(format!("{name} · could not be read"));
                continue;
            }
        };
        secrets.push(token.clone());
        let (rows, speeches, problems) = match a.which {
            Which::Microsoft => {
                let (r, s, p) = read_outlook(microsoft, &token);
                (r, s, p.into_iter().map(|l| l.splitn(2, ": ").last().unwrap_or("").to_string()).collect::<Vec<_>>())
            }
            Which::Google => read_google(google, &token, "Mail", "Calendar", "Drive"),
            Which::School => read_google(google, &token, "School mail", "School calendar", "School Drive"),
        };
        inbox.rows.extend(rows);
        inbox.speeches.extend(speeches);
        inbox.problems.extend(problems.into_iter().map(|l| format!("{name}: {l}")));
        if want_fresh {
            let (ids, titles) = if a.which == Which::Microsoft { outlook_index(microsoft, &token) } else { google_index(google, &token) };
            inbox.fresh_ids.extend(ids.into_iter().map(|i| format!("{name}:{i}")));
            inbox.fresh_titles.extend(titles);
        }
    }
    if feed {
        match load_feed() {
            Err(e) => {
                inbox.problems.push(format!("Blackboard: {e}"));
                inbox.rows.push("Blackboard · could not be read".into());
            }
            Ok(None) => {}
            Ok(Some(link)) => {
                secrets.push(link.clone());
                match ics(&link) {
                    Ok(text) => {
                        let events = events_from_ics(&text, chrono::Local::now(), 8);
                        inbox.rows.extend(blackboard_rows(&events));
                        inbox.speeches.push(blackboard_speech(&events));
                    }
                    Err(e) => {
                        inbox.problems.push(format!("Blackboard: {e}"));
                        inbox.rows.push("Blackboard · could not be read".into());
                    }
                }
            }
        }
    }
    // Never show a token or the feed link, even if a service echoed one back.
    let hidden = "A linked account answered with something BabySitter will not show.";
    let clean = |l: &String, fallback: &str| if secrets.iter().any(|s| !s.is_empty() && l.contains(s.as_str())) { fallback.to_string() } else { l.clone() };
    Inbox {
        rows: inbox.rows.iter().map(|l| clean(l, hidden)).collect(),
        speeches: inbox.speeches.iter().map(|l| clean(l, hidden)).collect(),
        problems: inbox.problems.iter().map(|l| clean(l, hidden)).collect(),
        fresh_ids: inbox.fresh_ids,
        fresh_titles: inbox.fresh_titles.iter().map(|l| clean(l, "New item")).collect(),
    }
}

fn leads(kind: &str) -> &'static [&'static str] {
    match kind {
        "mail" => &["Unread mail", "No unread mail", "Unread school", "No unread school", "Unread Outlook", "No unread Outlook"],
        "calendar" => &["Coming up", "Nothing coming up", "School calendar", "Blackboard", "Outlook calendar"],
        "drive" => &["Drive:", "No files in Drive", "School Drive"],
        "school_mail" => &["Unread school", "No unread school"],
        "blackboard" => &["Blackboard"],
        _ => &[],
    }
}

fn only(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "mail" => Some(&["Unread mail", "No unread mail", "Unread school", "No unread school", "Unread Outlook", "No unread Outlook"]),
        "calendar" => Some(&["Coming up", "Nothing coming up", "School calendar", "Nothing coming up on School", "Blackboard", "Nothing coming up on Blackboard", "Outlook calendar", "Nothing coming up on the Outlook"]),
        _ => None,
    }
}

/// The spoken summary. `lead` goes first; `only_kind` keeps just that kind.
pub fn spoken(inbox: &Inbox, lead: &str, only_kind: &str) -> String {
    let mut lines = inbox.speeches.clone();
    if let Some(bits) = only(only_kind) {
        lines.retain(|l| bits.iter().any(|b| l.starts_with(b) || l.contains(b)));
    }
    let preferred = leads(lead);
    if !preferred.is_empty() {
        lines.sort_by_key(|l| if preferred.iter().any(|b| l.contains(b)) { 0 } else { 1 });
    }
    let speech = lines.iter().take(4).cloned().collect::<Vec<_>>().join(" ").trim().to_string();
    if !inbox.problems.is_empty() && speech.is_empty() {
        return inbox.problems.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
    }
    if let Some(p) = inbox.problems.first() {
        return format!("{speech} {p}");
    }
    speech
}

/// Speech for items not announced yet, and the updated set.
pub fn fresh_lines(ids: &[String], titles: &[String], seen: &std::collections::BTreeSet<String>) -> (String, std::collections::BTreeSet<String>) {
    let mut updated = seen.clone();
    let mut new = vec![];
    let mut outlook = 0;
    for (id, t) in ids.iter().zip(titles) {
        if id.is_empty() || updated.contains(id) {
            continue;
        }
        if id.starts_with("Outlook:") {
            outlook += 1;
        }
        new.push(t.clone());
        updated.insert(id.clone());
    }
    if new.is_empty() {
        return (String::new(), updated);
    }
    // Outlook items used to be announced as "New from Google" too.
    let from = if outlook == 0 { "Google" } else if outlook == new.len() { "Outlook" } else { "your accounts" };
    (format!("New from {from}: {}.", new.iter().take(3).cloned().collect::<Vec<_>>().join("; ")), updated)
}

/// The linked accounts as the settings say (Google only when it is on).
pub fn linked_accounts(s: &crate::settings::Settings) -> Vec<Account> {
    let mut out = vec![];
    if s.google_enabled {
        for w in [Which::Google, Which::School] {
            if linked(w) {
                let id = s.google_client_id.clone();
                out.push(Account { which: w, token: Box::new(move || token_for(w, &id)) });
            }
        }
    }
    if s.microsoft_enabled && linked(Which::Microsoft) {
        let id = s.microsoft_client_id.clone();
        out.push(Account { which: Which::Microsoft, token: Box::new(move || token_for(Which::Microsoft, &id)) });
    }
    out
}

pub fn feed_linked(s: &crate::settings::Settings) -> bool { s.blackboard_enabled && feed_saved() }

/// The real read, over the network.
pub fn read_all(s: &crate::settings::Settings, feed: bool, want_fresh: bool) -> Inbox {
    gather(linked_accounts(s), feed && feed_linked(s), want_fresh, &google_get_json, &ms_get_json, &fetch_feed)
}

pub fn seen_path() -> PathBuf { crate::paths::data_dir().join("google_seen.json") }

pub fn load_seen() -> std::collections::BTreeSet<String> {
    crate::paths::read_text_patiently(&seen_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

pub fn save_seen(seen: &std::collections::BTreeSet<String>) { save_seen_keeping(seen, &[]) }

/// Keep at most 200 ids, and always the ones the last read still showed. The list was cut by
/// alphabetical order before, so once it passed 200 a current email or event could fall off it
/// and be announced as new again at every check.
pub fn save_seen_keeping(seen: &std::collections::BTreeSet<String>, current: &[String]) {
    let mut kept: Vec<&String> = current.iter().filter(|id| !id.is_empty() && seen.contains(*id)).collect();
    for id in seen {
        if kept.len() >= 200 {
            break;
        }
        if !kept.contains(&id) {
            kept.push(id);
        }
    }
    kept.truncate(200);
    let _ = crate::paths::write_json(&seen_path(), &json!(kept));
}

#[cfg(test)]
mod seen_list {
    #[test]
    fn current_items_are_never_dropped() {
        let _env = crate::testenv::private();
        let old: std::collections::BTreeSet<String> = (0..300).map(|i| format!("a{i:03}")).collect();
        let mut all = old.clone();
        all.insert("zzz-current".into());
        super::save_seen_keeping(&all, &["zzz-current".to_string()]);
        let back = super::load_seen();
        assert_eq!(back.len(), 200);
        assert!(back.contains("zzz-current"), "the item still showing must stay remembered");
        let (speech, _) = super::fresh_lines(&["zzz-current".into()], &["Chem lab".into()], &back);
        assert!(speech.is_empty(), "a current item is never announced twice: {speech}");
        let _ = std::fs::remove_file(super::seen_path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_google(url: &str, _t: &str) -> Result<Value, String> {
        if url.starts_with(GMAIL_VIEW_URL) || url.starts_with(GMAIL_LIST_URL) {
            return Ok(json!({"messages": [{"id": "a1"}, {"id": "b2"}, {"id": "bad id"}]}));
        }
        if url.starts_with(GMAIL_GET_PREFIX) {
            let id = &url[GMAIL_GET_PREFIX.len()..GMAIL_GET_PREFIX.len() + 2];
            return Ok(json!({"payload": {"headers": [{"name": "Subject", "value": format!("Hello {id}")}, {"name": "From", "value": "Ann"}]}}));
        }
        if url.starts_with(CALENDAR_URL) {
            return Ok(json!({"items": [{"id": "e1", "summary": "Chem lab", "start": {"dateTime": "2026-12-10T09:00:00"}, "location": "Room 4"}]}));
        }
        if url.starts_with(DOCS_LIST_URL) {
            return Err("Google refused the read. Mail and the calendar were not changed.".into());
        }
        Err("unexpected".into())
    }

    #[test]
    fn reads_like_python() {
        let accounts = vec![Account { which: Which::School, token: Box::new(|| Ok(Some("tok".into()))) }];
        let inbox = gather(accounts, false, true, &fake_google, &fake_google, &|_| Ok(String::new()));
        assert_eq!(inbox.rows[0], "School mail · Ann · Hello a1");
        assert!(inbox.rows.contains(&"School calendar · Chem lab · 2026-12-10T09:00:00 · Room 4".to_string()));
        assert!(inbox.rows.contains(&"School Drive · could not be read".to_string()));
        assert_eq!(inbox.speeches[0], "Unread school mail: Hello a1; Hello b2. 1 more unread.");
        assert_eq!(inbox.speeches[1], "School calendar: Chem lab at 2026-12-10T09:00:00.");
        assert_eq!(inbox.problems, vec!["School Google: School Drive: Google refused the read. Mail and the calendar were not changed."]);
        assert_eq!(inbox.fresh_ids, vec!["School Google:a1", "School Google:b2", "School Google:e1"]);
        let (speech, seen) = fresh_lines(&inbox.fresh_ids, &inbox.fresh_titles, &Default::default());
        assert_eq!(speech, "New from Google: Hello a1; Hello b2; Chem lab.");
        assert_eq!(fresh_lines(&inbox.fresh_ids, &inbox.fresh_titles, &seen).0, "");
        assert!(spoken(&inbox, "calendar", "calendar").starts_with("School calendar: Chem lab"));
    }

    #[test]
    fn a_token_echoed_back_is_hidden() {
        let echo = |_u: &str, _t: &str| -> Result<Value, String> { Ok(json!({"files": [{"name": "secret-token-value-123"}]})) };
        let accounts = vec![Account { which: Which::Google, token: Box::new(|| Ok(Some("secret-token-value-123".into()))) }];
        let inbox = gather(accounts, false, false, &echo, &echo, &|_| Ok(String::new()));
        assert!(inbox.rows.iter().all(|r| !r.contains("secret-token")));
        assert!(inbox.speeches.iter().all(|r| !r.contains("secret-token")));
    }

    #[test]
    fn expired_is_one_line() {
        let accounts = vec![Account { which: Which::Microsoft, token: Box::new(|| Err("The Microsoft sign-in expired. Sign in again on Accounts and home.".into())) }];
        let inbox = gather(accounts, false, false, &fake_google, &fake_google, &|_| Ok(String::new()));
        assert_eq!(inbox.problems, vec!["Outlook: the sign-in expired. Sign in again on Tools."]);
        assert_eq!(spoken(&inbox, "mail", "mail"), "Outlook: the sign-in expired. Sign in again on Tools.");
    }

    #[test]
    fn outlook_rows() {
        let f = |u: &str, _t: &str| -> Result<Value, String> {
            require_microsoft_url(u)?;
            if u.contains("messages") {
                return Ok(json!({"value": [{"id": "m", "subject": "Quiz", "from": {"emailAddress": {"name": "Prof"}}}]}));
            }
            if u.contains("calendarView") {
                return Ok(json!({"value": [{"id": "c", "subject": "Exam", "start": {"dateTime": "2026-12-11T10:00:00.0000000"}}]}));
            }
            Ok(json!({"value": [{"name": "Essay.docx"}]}))
        };
        let (rows, speeches, problems) = read_outlook(&f, "t");
        assert_eq!(rows, vec!["Outlook · Prof · Quiz", "Outlook calendar · Exam · 2026-12-11 10:00", "OneDrive · Essay.docx"]);
        assert_eq!(speeches, vec!["Unread Outlook mail: Quiz.", "Outlook calendar: Exam.", "OneDrive: Essay.docx."]);
        assert!(problems.is_empty());
        assert!(require_microsoft_url("https://graph.microsoft.com/v1.0/me/sendMail").is_err());
    }

    #[test]
    fn blackboard_feed() {
        assert!(require_feed_url("http://school.edu/calendar.ics").is_err());
        assert!(require_feed_url("https://10.0.0.1/calendar.ics").is_err());
        assert!(require_feed_url("https://bb.local/calendar.ics").is_err());
        assert!(require_feed_url("https://school.edu/page").is_err());
        assert!(require_feed_url("https://learn.school.edu/webapps/calendar/calendarFeed/abc/learn.ics").is_ok());
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Essay due\\, part 1\r\nDTSTART:20991201T120000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Old\r\nDTSTART:20000101\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Quiz\r\n  two\r\nDTSTART;VALUE=DATE:20991115\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let ev = events_from_ics(ics, chrono::Local::now(), 8);
        assert_eq!(ev, vec![("Quiz two".to_string(), "20991115".to_string()), ("Essay due, part 1".to_string(), "20991201T120000".to_string())]);
        assert_eq!(blackboard_speech(&ev), "Blackboard: Quiz two, Essay due, part 1.");
    }

    #[test]
    fn sign_in_pieces() {
        let (v, c) = pkce_pair();
        assert_eq!(v.len(), 64);
        assert_eq!(c, base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(v.as_bytes())));
        assert_eq!(code_from_redirect("/babysitter?state=abc&code=4/xyz", "abc", "Google").unwrap(), "4/xyz");
        assert!(code_from_redirect("/babysitter?state=bad&code=x", "abc", "Google").unwrap_err().contains("did not match"));
        assert!(code_from_redirect("/babysitter?state=abc&error=access_denied", "abc", "Google").unwrap_err().contains("cancelled"));
        let u = google_authorization_url("123456789-abc.apps.googleusercontent.com", "s", "c", "consent").unwrap();
        assert!(u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A8765%2Fbabysitter") && u.contains("access_type=offline"));
        let b = parse_token(&json!({"access_token": "ya29.abcdefghijklmnopqrstuvwxyz", "expires_in": 3599}), "Google", 1000).unwrap();
        assert_eq!(b["expires_at"], 4599);
        assert!(parse_token(&json!({"error": "invalid_grant"}), "Google", 0).is_err());
        assert!(parse_token(&json!({"error": "x", "error_description": "AADSTS65001: consent"}), "Microsoft", 0).unwrap_err().contains("school has to approve"));
        assert_eq!(signout_warning(Some(&json!({"signed_in_at": 0})), "Google", 0), "");
        let w = signout_warning(Some(&json!({"signed_in_at": 1000})), "Google", 1000 + 6 * 86400 + 3600);
        assert!(w.starts_with("Google will ask you to sign in again in about 23 hours."));
        assert!(drive_search_url("my essay").unwrap().contains("name+contains+%27my+essay%27"));
    }
}

// ---- the Google Doc you are writing (writing.py) -------------------------------------------------

const GOOGLE_DOC: &str = "application/vnd.google-apps.document";
const FRESH_MINUTES: i64 = 120;
const WRITING_RULES: &str = "The draft above is the document they are writing. Answer from that text. When they ask how to strengthen it, name a specific change and why it helps. When you use a fact that is not in the draft or this conversation, add a credit line in this shape: Source: Author. Title. Where it was found. Date. Use only a source that was actually given to you. If you do not have one, say you would need to look it up. Do not invent an author, a title, a date, or a link.";
const BROWSERS: [&str; 12] = ["duckduckgo browser", "duckduckgo", "google chrome", "microsoft edge", "mozilla firefox", "chrome", "edge", "firefox", "brave", "opera", "vivaldi", "safari"];

/// The document name in a Google Docs window title; "" for any other window.
pub fn title_from_window(title: &str) -> String {
    let text = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let lowered = text.to_lowercase();
    let Some(at) = lowered.find("google docs") else { return String::new() };
    let trim = |s: &str| s.trim_matches(|c| " -|–—".contains(c)).to_string();
    let mut head = trim(&text[..at]);
    let mut changed = true;
    // The listed browsers plus whatever the Windows default browser is called.
    let mut names: Vec<String> = BROWSERS.iter().map(|b| b.to_string()).collect();
    if let Some((_, name)) = crate::platform::default_browser() {
        names.insert(0, name.to_lowercase());
    }
    while !head.is_empty() && changed {
        changed = false;
        let lh = head.to_lowercase();
        'outer: for b in &names {
            for sep in [" — ", " – ", " - ", " | "] {
                let token = format!("{b}{sep}");
                if lh.starts_with(&token) {
                    head = trim(&head[token.len()..]);
                    changed = true;
                    break 'outer;
                }
            }
        }
    }
    head
}

fn loose(v: &str) -> String { v.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ") }

#[derive(Clone, Debug)]
struct DraftChoice {
    name: String,
    id: String,
    modified: Option<chrono::DateTime<chrono::Utc>>,
    account: usize,
}

fn choices(payload: &Value, account: usize) -> Vec<DraftChoice> {
    items(payload, "files")
        .into_iter()
        .filter(|f| field(f, "mimeType") == GOOGLE_DOC)
        .filter_map(|f| {
            let name = cut(&field(f, "name").split_whitespace().collect::<Vec<_>>().join(" "), 120);
            let id = field(f, "id");
            let modified = chrono::DateTime::parse_from_rfc3339(&field(f, "modifiedTime")).ok().map(|d| d.with_timezone(&chrono::Utc));
            (!name.is_empty() && safe_id(&id)).then_some(DraftChoice { name, id, modified, account })
        })
        .collect()
}

fn pick_draft(found: &[DraftChoice], window_title: &str, now: chrono::DateTime<chrono::Utc>, allow_stale: bool) -> Option<DraftChoice> {
    let newest = |list: Vec<&DraftChoice>| list.into_iter().max_by_key(|c| c.modified.unwrap_or(chrono::DateTime::<chrono::Utc>::MIN_UTC)).cloned();
    let wanted = loose(&title_from_window(window_title));
    if wanted.chars().count() >= 2 {
        let matched: Vec<&DraftChoice> = found.iter().filter(|c| loose(&c.name) == wanted).collect();
        if !matched.is_empty() {
            return newest(matched);
        }
    }
    let n = newest(found.iter().collect())?;
    if allow_stale {
        return Some(n);
    }
    n.modified.filter(|m| now - *m <= chrono::Duration::minutes(FRESH_MINUTES)).map(|_| n)
}

/// Keep the opening and the ending, which is where the writing is happening.
pub fn clip_draft(text: &str, limit: usize) -> String {
    let clean = text.replace("\r\n", "\n").replace('\r', "\n").trim().to_string();
    let limit = limit.max(400);
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= limit {
        return clean;
    }
    let head = (limit / 3).max(40);
    let tail = limit - head - 5;
    if tail < 40 {
        return chars[..limit].iter().collect();
    }
    let h: String = chars[..head].iter().collect();
    let t: String = chars[chars.len() - tail..].iter().collect();
    format!("{}\n…\n{}", h.trim_end(), t.trim_start())
}

fn opening_of(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= 180 {
        return flat;
    }
    format!("{}…", flat.chars().take(179).collect::<String>().trim_end())
}

const WRITING_MARKS: [&str; 21] = ["paper", "essay", "draft", "paragraph", "thesis", "citation", "cite", "my writing", "this doc", "my doc", "the doc", "introduction", "conclusion", "sentence", "wording", "proofread", "rewrite", "reword", "bibliography", "works cited", "source for"];

pub fn asks_about_writing(prompt: &str) -> bool {
    let l = prompt.to_lowercase();
    WRITING_MARKS.iter().any(|m| l.contains(m))
}

/// Only a question that needs the paper carries it: a Docs window in front, or a writing question.
pub fn draft_wanted(prompt: &str, window_title: &str) -> bool { !title_from_window(window_title).is_empty() || asks_about_writing(prompt) }

pub fn writing_miss(prompt: &str) -> String {
    if asks_about_writing(prompt) {
        "No Google Doc is in the front window, and none was changed in the last two hours. Do not invent the draft.".into()
    } else {
        String::new()
    }
}

/// (speech, note for the model). None when no doc fits. A failed account doesn't hide the other.
pub fn read_open_draft(tokens: &[String], window_title: &str, limit: usize, allow_stale: bool, fetch: Fetch, text_of_doc: &dyn Fn(&str, &str) -> Result<String, String>) -> Option<(String, String)> {
    let list_url = format!(
        "{DOCS_LIST_URL}?{}",
        encode(&[("pageSize", "10"), ("orderBy", "modifiedTime desc"), ("q", "mimeType='application/vnd.google-apps.document' and trashed=false"), ("fields", "files(id,name,modifiedTime,mimeType)")])
    );
    let usable: Vec<&String> = tokens.iter().filter(|t| !t.is_empty()).collect();
    let mut found = vec![];
    for (i, t) in usable.iter().enumerate() {
        if let Ok(p) = fetch(&list_url, t) {
            found.extend(choices(&p, i));
        }
    }
    let choice = pick_draft(&found, window_title, chrono::Utc::now(), allow_stale)?;
    let doc_url = format!("https://www.googleapis.com/drive/v3/files/{}/export?mimeType=text/plain", choice.id);
    let Ok(text) = text_of_doc(&doc_url, usable[choice.account]) else {
        let s = format!("The Google Doc {} could not be read. Nothing in it was changed.", choice.name);
        return Some((s.clone(), s));
    };
    let when = choice.modified.map(|m| m.format("%Y-%m-%d %H:%M UTC").to_string()).unwrap_or_else(|| "recently".into());
    let note = format!("Open Google Doc \"{}\", changed {when}. This text is on this PC and is the draft they are writing.\n{}\n{WRITING_RULES}", choice.name, clip_draft(&text, limit));
    if usable.iter().any(|t| note.contains(t.as_str())) {
        let h = "The Google Doc could not be shown.".to_string();
        return Some((h.clone(), h));
    }
    let start = opening_of(&text);
    let mut speech = format!("You're writing {}.", choice.name);
    if !start.is_empty() {
        speech += &format!(" It opens with: {start}");
    }
    Some((speech, note))
}

/// The real read: every linked Google account's token, then the doc.
pub fn open_draft(s: &crate::settings::Settings, window_title: &str, limit: usize, allow_stale: bool) -> Result<Option<(String, String)>, String> {
    let tokens: Vec<String> = [Which::Google, Which::School].iter().filter(|w| linked(**w)).filter_map(|w| token_for(*w, &s.google_client_id).ok().flatten()).collect();
    if tokens.is_empty() {
        return Err("no token".into());
    }
    Ok(read_open_draft(&tokens, window_title, limit, allow_stale, &google_get_json, &google_get_text))
}

#[cfg(test)]
mod draft_tests {
    use super::*;

    #[test]
    fn picks_the_doc_in_front() {
        assert_eq!(title_from_window("Essay - Google Docs - DuckDuckGo"), "Essay");
        assert_eq!(title_from_window("DuckDuckGo — Essay - Google Docs"), "Essay");
        assert_eq!(title_from_window("Notepad"), "");
        let now = chrono::Utc::now();
        let stamp = |mins: i64| (now - chrono::Duration::minutes(mins)).to_rfc3339();
        let list = json!({"files": [
            {"id": "aaa", "name": "Essay", "mimeType": GOOGLE_DOC, "modifiedTime": stamp(600)},
            {"id": "bbb", "name": "Lab notes", "mimeType": GOOGLE_DOC, "modifiedTime": stamp(30)},
            {"id": "ccc", "name": "Sheet", "mimeType": "application/vnd.google-apps.spreadsheet", "modifiedTime": stamp(1)},
        ]});
        let fetch = |_u: &str, _t: &str| -> Result<Value, String> { Ok(list.clone()) };
        let text = |u: &str, _t: &str| -> Result<String, String> { Ok(if u.contains("aaa") { "My essay begins here.".into() } else { "Lab notes text.".into() }) };
        let (speech, note) = read_open_draft(&["tok".into()], "Essay - Google Docs - Google Chrome", 4000, false, &fetch, &text).unwrap();
        assert_eq!(speech, "You're writing Essay. It opens with: My essay begins here.");
        assert!(note.starts_with("Open Google Doc \"Essay\"") && note.ends_with(WRITING_RULES));
        // Nothing in front: the doc changed in the last two hours.
        assert!(read_open_draft(&["tok".into()], "Notepad", 4000, false, &fetch, &text).unwrap().0.contains("Lab notes"));
        assert!(draft_wanted("make my thesis stronger", "Notepad"));
        assert!(!draft_wanted("what time is it", "Notepad"));
        let long = "a".repeat(5000);
        let clipped = clip_draft(&long, 1000);
        assert!(clipped.contains("\n…\n") && clipped.chars().count() < 1010);
    }
}
