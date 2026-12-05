//! Home Assistant and music, on your own local network only (home.py). BabySitter talks
//! only to the one address you set, and only if it is on this home network. You say the
//! command; BabySitter says what it will do and waits for your yes. The model's words
//! never press play or flip a switch. The access token is encrypted with DPAPI.

use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use std::net::IpAddr;

const SWITCH_DOMAINS: &[&str] = &["light", "switch", "fan", "cover", "input_boolean", "media_player", "climate"];

#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub entity_id: String,
    pub domain: String,
    pub name: String,
    pub state: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HomeCommand {
    pub domain: String,
    pub service: String,
    pub entity_id: String,
    pub name: String,
}

fn verb(service: &str) -> String {
    match service {
        "turn_on" => "turn on", "turn_off" => "turn off", "toggle" => "switch",
        "media_play" => "play", "media_pause" => "pause", "media_next_track" => "skip to the next song on",
        "media_previous_track" => "go back a song on", "volume_up" => "turn up", "volume_down" => "turn down",
        other => return other.replace('_', " "),
    }
    .to_string()
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
        None => String::new(),
    }
}

impl HomeCommand {
    pub fn ask(&self) -> String {
        format!("{} {}?", capitalize(&verb(&self.service)), self.name)
    }
}

fn ip_is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_private() || v.is_loopback() || v.is_link_local() || o[0] == 0 || (o[0] == 198 && (o[1] & 0xfe) == 18)
                || o[0] >= 240 || v.is_documentation() || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        }
        IpAddr::V6(v) => {
            let s = v.segments();
            v.is_loopback() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 || v.to_ipv4_mapped().is_some_and(|m| ip_is_local(IpAddr::V4(m)))
        }
    }
}

fn host_is_local(host: &str) -> bool {
    let host = host.trim_matches(|c| c == '[' || c == ']').to_lowercase();
    if host.is_empty() {
        return false;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return ip_is_local(ip);
    }
    if host.ends_with(".local") || host.ends_with(".lan") || host.ends_with(".home.arpa") || !host.contains('.') {
        return true;
    }
    use std::net::ToSocketAddrs;
    match (host.as_str(), 0).to_socket_addrs() {
        Ok(addrs) => {
            let all: Vec<IpAddr> = addrs.map(|a| a.ip()).collect();
            !all.is_empty() && all.iter().all(|ip| ip_is_local(*ip))
        }
        Err(_) => false,
    }
}

/// The Home Assistant address, checked to be on this network.
pub fn clean_base_url(raw: &str) -> Result<String, String> {
    let mut text = raw.trim().trim_end_matches('/').to_string();
    if text.is_empty() {
        return Err("Type the Home Assistant address, such as homeassistant.local:8123.".into());
    }
    if !text.contains("://") {
        text = format!("http://{text}");
    }
    let bad = || "Use an address like homeassistant.local:8123, with no name or password in it.".to_string();
    let u = url::Url::parse(&text).map_err(|_| bad())?;
    if !["http", "https"].contains(&u.scheme()) || !u.username().is_empty() || u.password().is_some() || u.query().is_some() {
        return Err(bad());
    }
    let host = u.host_str().unwrap_or("").trim_matches(|c| c == '[' || c == ']').to_string();
    if !host_is_local(&host) {
        return Err("That address is not on your home network, so BabySitter will not talk to it.".into());
    }
    Ok(match u.port() {
        Some(p) => format!("{}://{host}:{p}", u.scheme()),
        None => format!("{}://{host}", u.scheme()),
    })
}

fn token_path() -> std::path::PathBuf {
    crate::paths::secrets_dir().join("home-assistant.dpapi")
}

pub fn has_token() -> bool {
    std::fs::metadata(token_path()).map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
}

pub fn save_token(token: &str) -> Result<(), String> {
    let t = token.trim();
    if t.chars().count() < 20 || t.chars().count() > 1000 || t.chars().any(char::is_whitespace) {
        return Err("Paste the long-lived access token from your Home Assistant profile, as one line.".into());
    }
    crate::privatefile::save_secret(&token_path(), t, "BabySitter Home Assistant token").map_err(|e| format!("The token could not be saved ({e})."))
}

pub fn load_token() -> String {
    if !has_token() {
        return String::new();
    }
    crate::privatefile::load_secret(&token_path()).map(|t| t.trim().to_string()).unwrap_or_default()
}

pub fn forget_token() {
    let _ = std::fs::remove_file(token_path());
}

fn request(base: &str, token: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let url = clean_base_url(base)? + path;
    if token.is_empty() {
        return Err("Save the Home Assistant token first, under Settings, Accounts and home.".into());
    }
    let req = if body.is_some() { ureq::post(&url) } else { ureq::get(&url) }
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(6));
    let resp = match body {
        Some(b) => req.send_json(b),
        None => req.call(),
    };
    match resp {
        Ok(r) => Ok(r.into_json::<Value>().unwrap_or(Value::Null)),
        Err(ureq::Error::Status(401, _)) => Err("Home Assistant refused the token. Make a new long-lived token and save it again.".into()),
        Err(ureq::Error::Status(_, _)) => Err("Home Assistant refused that.".into()),
        Err(_) => Err("Home Assistant did not answer. Check that it is on and the address is right.".into()),
    }
}

pub fn list_entities(base: &str, token: &str) -> Result<Vec<Entity>, String> {
    let states = request(base, token, "/api/states", None)?;
    Ok(entities_from(&states))
}

pub fn entities_from(states: &Value) -> Vec<Entity> {
    let mut found = Vec::new();
    for item in states.as_array().into_iter().flatten() {
        let entity = item["entity_id"].as_str().unwrap_or("").to_string();
        let domain = entity.split('.').next().unwrap_or("").to_string();
        if !SWITCH_DOMAINS.contains(&domain.as_str()) {
            continue;
        }
        let tail = entity.split_once('.').map(|x| x.1).unwrap_or(&entity).replace('_', " ");
        let name = item["attributes"]["friendly_name"].as_str().filter(|n| !n.is_empty()).map(String::from).unwrap_or(tail);
        found.push(Entity { entity_id: entity, domain, name, state: item["state"].as_str().unwrap_or("").to_string() });
    }
    found
}

fn words(text: &str) -> Vec<String> {
    static W: Lazy<Regex> = Lazy::new(|| Regex::new(r"[a-z0-9]+").unwrap());
    let lower = text.to_lowercase();
    W.find_iter(&lower).map(|m| m.as_str().to_string()).collect()
}

/// The entity whose name best matches the spoken words. None when no word matches.
pub fn best_match<'a>(spoken: &str, entities: &'a [Entity]) -> Option<&'a Entity> {
    let all = words(spoken);
    let mut wanted: Vec<String> = all.iter().filter(|w| !["the", "my", "a", "in", "on", "off", "lights", "light"].contains(&w.as_str())).cloned().collect();
    if wanted.is_empty() {
        wanted = all.clone();
    }
    let mut best: Option<&Entity> = None;
    let mut best_score = 0.0;
    for e in entities {
        if !SWITCH_DOMAINS.contains(&e.domain.as_str()) {
            continue;
        }
        let tail = e.entity_id.split_once('.').map(|x| x.1).unwrap_or(&e.entity_id);
        let names: std::collections::HashSet<String> = words(&e.name).into_iter().chain(words(tail)).collect();
        let hits = wanted.iter().filter(|w| names.contains(*w) || names.contains(w.trim_end_matches('s'))).count();
        if hits == 0 {
            continue;
        }
        let mut score = hits as f64 / wanted.len().max(1) as f64 + hits as f64 / names.len().max(1) as f64 * 0.5;
        if all.iter().any(|w| w == "light") && e.domain == "light" {
            score += 0.25;
        }
        if score > best_score {
            best = Some(e);
            best_score = score;
        }
    }
    best
}

const MUSIC: &[(&str, &str)] = &[
    ("play music", "media_play"), ("play the music", "media_play"), ("resume the music", "media_play"), ("resume music", "media_play"),
    ("pause music", "media_pause"), ("pause the music", "media_pause"), ("stop the music", "media_pause"), ("stop music", "media_pause"),
    ("next song", "media_next_track"), ("skip this song", "media_next_track"), ("skip song", "media_next_track"),
    ("previous song", "media_previous_track"), ("last song", "media_previous_track"),
    ("turn the music up", "volume_up"), ("music louder", "volume_up"), ("turn up the music", "volume_up"),
    ("turn the music down", "volume_down"), ("music quieter", "volume_down"), ("turn down the music", "volume_down"),
];

/// ("turn_on" | "turn_off", "kitchen light") or ("media_*", "") from the words said.
pub fn parse_house(phrase: &str) -> Option<(String, String)> {
    let text = words(phrase).join(" ");
    if let Some((_, s)) = MUSIC.iter().find(|(p, _)| *p == text) {
        return Some((s.to_string(), String::new()));
    }
    static SWITCH: Lazy<fancy_regex::Regex> = Lazy::new(|| {
        fancy_regex::Regex::new(r"^(?:(turn|switch) (on|off) (?:the |my )?(.+)|(turn|switch) (?:the |my )?(.+?) (on|off))$").unwrap()
    });
    let m = SWITCH.captures(&text).ok()??;
    let (state, target) = match m.get(3) {
        Some(t) => (m.get(2)?.as_str(), t.as_str()),
        None => (m.get(6)?.as_str(), m.get(5)?.as_str()),
    };
    const NOT_HOUSE: &[&str] = &["it", "that", "this", "the ai", "ai", "you", "yourself", "game mode", "the microphone", "listening", "the keyword", "keyword listening", "quiet hours", "the voice"];
    if target.is_empty() || NOT_HOUSE.contains(&target) {
        return None;
    }
    Some((if state == "on" { "turn_on" } else { "turn_off" }.into(), target.to_string()))
}

pub fn plan(phrase: &str, entities: &[Entity], music_entity: &str) -> Option<HomeCommand> {
    let (mut service, target) = parse_house(phrase)?;
    if service.starts_with("media_") || service.starts_with("volume_") {
        let chosen = entities.iter().find(|e| e.entity_id == music_entity).or_else(|| {
            let players: Vec<&Entity> = entities.iter().filter(|e| e.domain == "media_player").collect();
            players.iter().find(|e| e.state == "playing").copied().or(players.first().copied())
        })?;
        return Some(HomeCommand { domain: "media_player".into(), service, entity_id: chosen.entity_id.clone(), name: chosen.name.clone() });
    }
    let e = best_match(&target, entities)?;
    if e.domain == "cover" {
        service = if service == "turn_on" { "open_cover".into() } else { "close_cover".into() };
    }
    Some(HomeCommand { domain: e.domain.clone(), service, entity_id: e.entity_id.clone(), name: e.name.clone() })
}

/// Do one confirmed command. Only ever called after your yes.
pub fn run(c: &HomeCommand, base: &str, token: &str) -> Result<String, String> {
    request(base, token, &format!("/api/services/{}/{}", c.domain, c.service), Some(json!({"entity_id": c.entity_id})))?;
    let v = verb(&c.service);
    Ok(match v.as_str() {
        "turn on" => format!("Turned on {}.", c.name),
        "turn off" => format!("Turned off {}.", c.name),
        "play" => format!("Playing {}.", c.name),
        "pause" => format!("Paused {}.", c.name),
        _ => format!("Done. {} {}.", capitalize(&v), c.name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_python() {
        let c: Value = serde_json::from_str(include_str!("../testdata/home_cases.json")).unwrap();
        let ents = entities_from(&c["states"]);
        for case in c["plans"].as_array().unwrap() {
            let got = plan(case[0].as_str().unwrap(), &ents, "").map(|p| format!("{}|{}|{}|{}", p.domain, p.service, p.entity_id, p.ask())).unwrap_or_default();
            assert_eq!(got, case[1].as_str().unwrap(), "{}", case[0]);
        }
        for case in c["urls"].as_array().unwrap() {
            let got = clean_base_url(case[0].as_str().unwrap()).unwrap_or_else(|e| format!("ERR {e}"));
            assert_eq!(got, case[1].as_str().unwrap(), "{}", case[0]);
        }
        let cmd = HomeCommand { domain: "media_player".into(), service: "media_next_track".into(), entity_id: "media_player.x".into(), name: "Kitchen".into() };
        assert_eq!(cmd.ask(), "Skip to the next song on Kitchen?");
    }
}
