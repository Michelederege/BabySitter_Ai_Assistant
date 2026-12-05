//! Small rules about who BabySitter is allowed to talk to, and checks on what it keeps.

use sha2::{Digest, Sha256};
use std::net::{IpAddr, ToSocketAddrs};

pub const LOCAL_HOST: &str = "127.0.0.1";
pub const OLLAMA_PORT: u16 = 11434;
pub const SCRAPECREATORS_HOST: &str = "api.scrapecreators.com";
pub const KEYWORD_MODEL_URL: &str = "https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip";
pub const KOKORO_MODEL_URLS: [&str; 2] = [
    "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/kokoro-v1.0.onnx",
    "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/voices-v1.0.bin",
];
pub const SILERO_MODEL_URL: &str = "https://github.com/snakers4/silero-vad/raw/v5.1.2/src/silero_vad/data/silero_vad.onnx";
pub const EMBEDDER_MODEL_URLS: [&str; 2] = [
    "https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/resolve/main/onnx/model.onnx",
    "https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/resolve/main/vocab.txt",
];
pub const UPDATE_URL: &str = "https://api.github.com/repos/Michelederege/BabySitter_Ai_Assistant/releases/latest";
pub const RELEASE_DOWNLOAD_PREFIX: &str = "https://github.com/Michelederege/BabySitter_Ai_Assistant/releases/download/";

pub fn download_sha256(url: &str) -> Option<&'static str> {
    Some(match url {
        KEYWORD_MODEL_URL => "30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498",
        u if u == KOKORO_MODEL_URLS[0] => "beb0d1848dee9a49da392cc3df26958d46cfa35d321edf434f52949153f0df3a",
        u if u == KOKORO_MODEL_URLS[1] => "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d",
        SILERO_MODEL_URL => "2623a2953f6ff3d2c1e61740c6cdb7168133479b267dfef114a4a3cc5bdd788f",
        u if u == EMBEDDER_MODEL_URLS[0] => "6fd5d72fe4589f189f8ebc006442dbb529bb7ce38f8082112682524616046452",
        u if u == EMBEDDER_MODEL_URLS[1] => "07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3",
        _ => return None,
    })
}

pub fn bind_is_private(addresses: &[String]) -> bool {
    !addresses.is_empty() && addresses.iter().all(|a| matches!(a.as_str(), "127.0.0.1" | "::1" | "localhost"))
}
pub fn bind_is_public(addresses: &[String]) -> bool {
    addresses.iter().any(|a| matches!(a.as_str(), "0.0.0.0" | "::" | ""))
}

pub fn sha256_file(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 { break; }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

pub fn sha256_bytes(raw: &[u8]) -> String { hex::encode(Sha256::digest(raw)) }

pub fn normalize_sha256(value: &str) -> String {
    let mut t = value.trim().to_lowercase();
    if let Some(rest) = t.strip_prefix("sha256:") { t = rest.trim().to_string(); }
    if t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit()) { t } else { String::new() }
}

pub fn require_matching_file(url: &str, path: &std::path::Path) -> Result<(), String> {
    let expected = download_sha256(url).ok_or("That download is not allowed.")?;
    let got = sha256_file(path).map_err(|e| e.to_string())?;
    if got != expected {
        return Err("That download did not match the file this release expects. Nothing was kept.".into());
    }
    Ok(())
}

/// Check a model file before it is loaded; a file that passed is remembered by size and time.
pub fn require_loaded_file(url: &str, path: &std::path::Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let mtime_ns = meta.modified().ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i128).unwrap_or(0);
    let expected = download_sha256(url).unwrap_or("");
    let key = std::fs::canonicalize(path).unwrap_or(path.to_path_buf()).to_string_lossy().to_lowercase();
    let key = key.trim_start_matches(r"\\?\").to_string();
    let ledger_path = crate::paths::data_dir().join("verified-files.json");
    let mut ledger = crate::paths::read_json_dict(&ledger_path);
    let stamp = serde_json::json!([meta.len(), mtime_ns as i64, expected]);
    if ledger.get(&key) == Some(&stamp) { return Ok(()); }
    if require_matching_file(url, path).is_err() {
        ledger.remove(&key);
        return Err(format!("{} does not match the file this release expects, so it was not loaded. Download it again from the Voice or Memory tab.",
            path.file_name().unwrap_or_default().to_string_lossy()));
    }
    ledger.insert(key, stamp);
    let _ = crate::paths::write_json(&ledger_path, &serde_json::Value::Object(ledger));
    Ok(())
}

pub fn host_is_local(host: &str) -> bool {
    let host = host.trim_matches(|c| c == '[' || c == ']').to_lowercase();
    if host.is_empty() { return false; }
    if let Ok(ip) = host.parse::<IpAddr>() { return ip_is_local(&ip); }
    if host.ends_with(".local") || host.ends_with(".lan") || host.ends_with(".home.arpa") || !host.contains('.') { return true; }
    match (host.as_str(), 80).to_socket_addrs() {
        Ok(addrs) => {
            let list: Vec<_> = addrs.map(|a| a.ip()).collect();
            !list.is_empty() && list.iter().all(ip_is_local)
        }
        Err(_) => false,
    }
}

fn ip_is_local(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        IpAddr::V6(v) => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
    }
}

pub fn clean_home_url(raw: &str) -> Result<String, String> {
    let mut text = raw.trim().trim_end_matches('/').to_string();
    if text.is_empty() { return Err("Type the Home Assistant address, such as homeassistant.local:8123.".into()); }
    if !text.contains("://") { text = format!("http://{text}"); }
    let bad = || "Use an address like homeassistant.local:8123, with no name or password in it.".to_string();
    let parsed = url::Url::parse(&text).map_err(|_| bad())?;
    if !matches!(parsed.scheme(), "http" | "https") || !parsed.username().is_empty() || parsed.password().is_some() || parsed.query().is_some() {
        return Err(bad());
    }
    let host = parsed.host_str().unwrap_or("").to_string();
    if !host_is_local(&host) { return Err("That address is not on your home network, so BabySitter will not talk to it.".into()); }
    let port = parsed.port().map(|p| format!(":{p}")).unwrap_or_default();
    Ok(format!("{}://{}{}", parsed.scheme(), host, port))
}

pub fn clean_google_client_id(value: &str) -> Result<String, String> {
    let t = value.trim();
    if t.is_empty() || t.chars().any(char::is_whitespace) || t.len() < 10 || t.len() > 200 {
        return Err("Paste the OAuth client id from your own Google Cloud desktop client.".into());
    }
    if !t.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err("That does not look like a Google OAuth client id.".into());
    }
    Ok(t.to_string())
}

pub fn clean_google_client_secret(value: &str) -> Result<String, String> {
    let t = value.trim();
    if !(10..=200).contains(&t.len()) || !t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("That does not look like a Google client secret.".into());
    }
    Ok(t.to_string())
}

pub fn clean_microsoft_client_id(value: &str) -> Result<String, String> {
    let t = value.trim().to_lowercase();
    let lens: Vec<usize> = t.split('-').map(str::len).collect();
    if t.len() != 36 || lens != [8, 4, 4, 4, 12] || !t.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("Paste the Application (client) ID from your app registration. It looks like 0a1b2c3d-1234-….".into());
    }
    Ok(t)
}

pub fn require_searx_url(u: &str) -> Result<(), String> {
    let p = url::Url::parse(u).map_err(|_| "That search address is not allowed.")?;
    if p.scheme() != "http" || p.host_str() != Some("127.0.0.1") {
        return Err("Web search only talks to SearXNG on this computer (127.0.0.1).".into());
    }
    if p.path() != "/search" || !p.username().is_empty() || p.password().is_some() {
        return Err("That search address is not allowed.".into());
    }
    Ok(())
}

pub fn require_google_url(u: &str) -> Result<(), String> {
    let p = url::Url::parse(u).map_err(|_| "That Google address is not allowed.")?;
    let host = p.host_str().unwrap_or("").to_lowercase();
    let path = p.path().to_string();
    if p.scheme() != "https" || !p.username().is_empty() || p.password().is_some() {
        return Err("That Google address is not allowed.".into());
    }
    let pairs: Vec<(String, String)> = p.query_pairs().map(|(a, b)| (a.into_owned(), b.into_owned())).collect();
    if pairs.iter().any(|(k, v)| k == "alt" && v.eq_ignore_ascii_case("media")) {
        let re = regex::Regex::new(r"^/drive/v3/files/[A-Za-z0-9_-]{10,200}$").unwrap();
        if !(host == "www.googleapis.com" && re.is_match(&path) && pairs.iter().all(|(k, _)| k == "alt")) {
            return Err("Only one Drive file is read at a time, as plain text.".into());
        }
    }
    if path.trim_end_matches('/').ends_with("/export") {
        let mime = pairs.iter().find(|(k, _)| k == "mimeType").map(|(_, v)| v.to_lowercase()).unwrap_or_default();
        if mime != "text/plain" { return Err("A Google Doc is read as plain text.".into()); }
    }
    if host == "gmail.googleapis.com" && path.starts_with("/gmail/v1/") { return Ok(()); }
    if host == "www.googleapis.com" && path.starts_with("/calendar/v3/") { return Ok(()); }
    if host == "www.googleapis.com" && (path == "/drive/v3/files" || path.starts_with("/drive/v3/files/")) {
        let l = path.to_lowercase();
        if !["upload", "/permissions", "/copy", "/comments", "/revisions"].iter().any(|b| l.contains(b)) { return Ok(()); }
    }
    Err("Google mail, calendar, and Drive only use the read-only addresses.".into())
}
