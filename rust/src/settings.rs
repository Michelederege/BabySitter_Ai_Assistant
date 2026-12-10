//! Settings saved as one JSON file with a schema version. Same file and shape as the Python app.

use serde::Serialize;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: i64 = 15;
pub const DEFAULT_EMERGENCY: &str = "Ctrl+Alt+F12";
pub const DEFAULT_POWER_ON: &str = "Ctrl+Alt+F11";
pub const DEFAULT_KEYWORD: &str = "baby sitter";

#[derive(Clone, Debug, Serialize)]
pub struct Settings {
    pub schema_version: i64,
    pub intelligence: String,
    pub start_with_windows: bool,
    pub orb_always_on_top: bool,
    pub emergency_hotkey: String,
    pub power_on_hotkey: String,
    pub auto_game_mode: bool,
    pub game_mode_ask: bool,
    pub alerts_when_off: bool,
    pub save_conversations: bool,
    pub copy_suggestions: bool,
    pub detect_games: bool,
    pub game_processes: Vec<String>,
    pub orb_x: Option<i64>,
    pub orb_y: Option<i64>,
    pub social_search_enabled: bool,
    pub window_expanded: bool,
    pub quit_turns_ai_off: bool,
    pub keyword_listening: bool,
    pub keyword: String,
    pub followup_seconds: i64,
    pub keep_off_game_cores: bool,
    /// During games, run the AI from system memory so the game keeps the graphics card (48 GB of RAM or more).
    pub game_ai_in_ram: bool,
    pub vad_enabled: bool,
    pub smart_turn: bool,
    pub echo_cancel: bool,
    pub talk_over: bool,
    /// Electronics answers with numbers get a second look by the loaded model (and the sums are always checked).
    pub double_check_numbers: bool,
    /// Electronics, PCB and repair questions go to Expert when the graphics card is free; everyday talk stays on the chosen level.
    pub expert_for_electronics: bool,
    /// Every mode uses the heretic build of its model (refusals removed). On by default.
    pub uncensored_model: bool,
    pub proactivity: i64,
    pub last_weekly_review: String,
    pub google_enabled: bool,
    pub google_client_id: String,
    pub blackboard_enabled: bool,
    pub quiet_hours: bool,
    pub quiet_start: String,
    pub quiet_end: String,
    pub hide_orb_for_games: bool,
    pub side_button: bool,
    pub searx_enabled: bool,
    pub searx_port: i64,
    pub journal_enabled: bool,
    pub journal_excluded: Vec<String>,
    pub search_folders: Vec<String>,
    pub microphone: String,
    pub hearing_engine: String,
    pub context_tokens: i64,
    pub microsoft_enabled: bool,
    pub microsoft_client_id: String,
    pub weather_place: String,
    pub home_url: String,
    pub home_music_entity: String,
    #[serde(skip)]
    pub notices: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            schema_version: SCHEMA_VERSION,
            intelligence: "low".into(),
            start_with_windows: false,
            orb_always_on_top: true,
            emergency_hotkey: DEFAULT_EMERGENCY.into(),
            power_on_hotkey: DEFAULT_POWER_ON.into(),
            auto_game_mode: true,
            game_mode_ask: false,
            alerts_when_off: true,
            save_conversations: true,
            copy_suggestions: true,
            detect_games: true,
            game_processes: vec![],
            orb_x: None,
            orb_y: None,
            social_search_enabled: false,
            window_expanded: false,
            quit_turns_ai_off: true,
            keyword_listening: false,
            keyword: DEFAULT_KEYWORD.into(),
            followup_seconds: 10,
            keep_off_game_cores: false,
            game_ai_in_ram: true,
            vad_enabled: false,
            smart_turn: false,
            echo_cancel: false,
            talk_over: false,
            double_check_numbers: true,
            expert_for_electronics: true,
            uncensored_model: true,
            proactivity: 1,
            last_weekly_review: String::new(),
            google_enabled: false,
            google_client_id: String::new(),
            blackboard_enabled: false,
            quiet_hours: false,
            quiet_start: "22:00".into(),
            quiet_end: "07:00".into(),
            hide_orb_for_games: false,
            side_button: false,
            searx_enabled: false,
            searx_port: 8080,
            journal_enabled: true,
            journal_excluded: vec![],
            search_folders: vec![],
            microphone: String::new(),
            hearing_engine: "parakeet".into(),
            context_tokens: 0,
            microsoft_enabled: false,
            microsoft_client_id: String::new(),
            weather_place: String::new(),
            home_url: String::new(),
            home_music_entity: String::new(),
            notices: vec![],
        }
    }
}

impl Settings {
    pub fn to_value(&self) -> Value { serde_json::to_value(self).unwrap_or(Value::Null) }
}

pub fn clean_keyword(text: &str) -> Result<String, String> {
    let re = regex::Regex::new("[a-z]+").unwrap();
    let lower = text.to_lowercase();
    let words: Vec<&str> = re.find_iter(&lower).map(|m| m.as_str()).collect();
    if !(1..=4).contains(&words.len()) { return Err("Use one to four words, such as baby sitter.".into()); }
    if words.iter().any(|w| w.len() < 2 || w.len() > 20) { return Err("Each word should be between 2 and 20 letters.".into()); }
    Ok(words.join(" "))
}

fn as_int(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(*b as i64),
        _ => None,
    }
}

fn truthy(v: Option<&Value>, default: bool) -> bool {
    match v {
        None => default,
        Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0) != 0.0,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn s(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(t)) => t.clone(),
        Some(other) => other.to_string(),
    }
}

fn collapse(t: &str) -> String { t.split_whitespace().collect::<Vec<_>>().join(" ") }

fn set_default(m: &mut Map<String, Value>, k: &str, v: Value) { m.entry(k.to_string()).or_insert(v); }

pub fn migrate(data: Map<String, Value>) -> Result<Map<String, Value>, String> {
    let mut m = data;
    let mut version = as_int(m.get("schema_version")).unwrap_or(0);
    if version > SCHEMA_VERSION {
        return Err("These settings were saved by a newer BabySitter. Update the app before opening them.".into());
    }
    if version < 1 { version = 1; }
    if version < 2 { m.insert("social_search_enabled".into(), json!(false)); version = 2; }
    if version < 3 { set_default(&mut m, "window_expanded", json!(false)); set_default(&mut m, "quit_turns_ai_off", json!(true)); version = 3; }
    if version < 4 { set_default(&mut m, "keyword_listening", json!(false)); set_default(&mut m, "keyword", json!("hey babysitter")); version = 4; }
    if version < 5 {
        let cur = s(m.get("keyword")).trim().to_lowercase();
        if ["", "hey babysitter", "babysitter"].contains(&cur.as_str()) { m.insert("keyword".into(), json!("baby sitter")); }
        version = 5;
    }
    if version < 6 { set_default(&mut m, "followup_seconds", json!(10)); version = 6; }
    if version < 7 { set_default(&mut m, "keep_off_game_cores", json!(false)); version = 7; }
    if version < 8 {
        for (k, v) in [("vad_enabled", json!(false)), ("smart_turn", json!(false)), ("echo_cancel", json!(false)),
                       ("talk_over", json!(false)), ("proactivity", json!(1)), ("last_weekly_review", json!(""))] { set_default(&mut m, k, v); }
        version = 8;
    }
    if version < 9 { m.insert("google_enabled".into(), json!(false)); version = 9; }
    if version < 10 {
        for (k, v) in [("google_client_id", json!("")), ("quiet_hours", json!(false)), ("quiet_start", json!("22:00")),
                       ("quiet_end", json!("07:00")), ("hide_orb_for_games", json!(false)), ("side_button", json!(false)),
                       ("searx_enabled", json!(false)), ("searx_port", json!(8080))] { set_default(&mut m, k, v); }
        version = 10;
    }
    if version < 11 { m.insert("detect_games".into(), json!(true)); m.insert("auto_game_mode".into(), json!(true)); version = 11; }
    if version < 12 {
        set_default(&mut m, "journal_enabled", json!(true)); set_default(&mut m, "journal_excluded", json!([]));
        set_default(&mut m, "search_folders", json!([])); version = 12;
    }
    if version < 13 { set_default(&mut m, "game_mode_ask", json!(false)); version = 13; }
    if version < 14 {
        let e = s(m.get("hearing_engine"));
        if e.is_empty() || e == "whisper" { m.insert("hearing_engine".into(), json!("moonshine")); }
        version = 14;
    }
    if version < 15 {
        let e = s(m.get("hearing_engine"));
        if e.is_empty() || e == "moonshine" { m.insert("hearing_engine".into(), json!("parakeet")); }
    }
    if let Value::Object(defaults) = Settings::default().to_value() {
        for (k, v) in defaults { m.entry(k).or_insert(v); }
    }
    m.insert("schema_version".into(), json!(SCHEMA_VERSION));
    Ok(m)
}

fn clean_list(v: Option<&Value>, limit: usize, f: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let Some(Value::Array(items)) = v else { return vec![] };
    let mut out: Vec<String> = vec![];
    let mut seen = std::collections::HashSet::new();
    for item in items.iter().take(limit) {
        let Value::String(t) = item else { continue };
        if let Some(name) = f(t) {
            if !name.is_empty() && seen.insert(name.to_lowercase()) { out.push(name); }
        }
    }
    out
}

fn clock(v: Option<&Value>, default: &str) -> String {
    crate::quiet::parse_hhmm(&s(v)).map(|t| t.format("%H:%M").to_string()).unwrap_or_else(|_| default.into())
}

pub fn settings_from_map(d: &Map<String, Value>) -> Settings {
    let mut notices = vec![];
    let mut intelligence = match d.get("intelligence") { Some(Value::String(t)) => t.clone(), None => "low".into(), Some(other) => other.to_string() };
    if !crate::intelligence::is_mode(&intelligence) {
        notices.push(format!("Saved intelligence '{intelligence}' is not Low, Medium, or High. Using Low."));
        intelligence = "low".into();
    }
    let mut emergency = s(d.get("emergency_hotkey")); if emergency.is_empty() { emergency = DEFAULT_EMERGENCY.into(); }
    let mut power_on = s(d.get("power_on_hotkey")); if power_on.is_empty() { power_on = DEFAULT_POWER_ON.into(); }
    match (crate::hotkeys::canonical_hotkey(&emergency), crate::hotkeys::canonical_hotkey(&power_on)) {
        (Ok(a), Ok(b)) if a.to_lowercase() != b.to_lowercase() => { emergency = a; power_on = b; }
        (Ok(_), Ok(_)) => { notices.push("The on key and the emergency key were the same. Using the default keys.".into()); emergency = DEFAULT_EMERGENCY.into(); power_on = DEFAULT_POWER_ON.into(); }
        (Err(e), _) | (_, Err(e)) => { notices.push(format!("{e} Using the default keys.")); emergency = DEFAULT_EMERGENCY.into(); power_on = DEFAULT_POWER_ON.into(); }
    }
    let keyword_raw = { let k = s(d.get("keyword")); if k.is_empty() { DEFAULT_KEYWORD.to_string() } else { k } };
    let keyword = clean_keyword(&keyword_raw).unwrap_or_else(|e| { notices.push(format!("{e} Using baby sitter.")); DEFAULT_KEYWORD.into() });
    let orb = |k: &str| match d.get(k) { Some(Value::Number(n)) if n.is_i64() => n.as_i64(), _ => None };
    let hearing = s(d.get("hearing_engine"));
    let context_tokens = as_int(d.get("context_tokens")).filter(|t| crate::intelligence::CONTEXT_STOPS.contains(&(*t as u32))).unwrap_or(0);
    let weekly = { let t = s(d.get("last_weekly_review")).trim().to_string();
        let parts: Vec<&str> = t.split('-').collect();
        if t.len() == 10 && parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) { t } else { String::new() } };
    let port = as_int(d.get("searx_port")).filter(|p| (1..=65535).contains(p)).unwrap_or(8080);
    let gid = s(d.get("google_client_id"));
    let mid = s(d.get("microsoft_client_id"));
    let home = s(d.get("home_url"));
    Settings {
        schema_version: SCHEMA_VERSION,
        intelligence,
        start_with_windows: truthy(d.get("start_with_windows"), false),
        orb_always_on_top: truthy(d.get("orb_always_on_top"), true),
        emergency_hotkey: emergency,
        power_on_hotkey: power_on,
        auto_game_mode: truthy(d.get("auto_game_mode"), true),
        game_mode_ask: truthy(d.get("game_mode_ask"), false),
        alerts_when_off: truthy(d.get("alerts_when_off"), true),
        save_conversations: truthy(d.get("save_conversations"), true),
        copy_suggestions: truthy(d.get("copy_suggestions"), true),
        detect_games: truthy(d.get("detect_games"), true),
        game_processes: clean_list(d.get("game_processes"), 50, |t| crate::games::clean_process_name(t).ok()),
        orb_x: orb("orb_x"),
        orb_y: orb("orb_y"),
        social_search_enabled: truthy(d.get("social_search_enabled"), false),
        window_expanded: truthy(d.get("window_expanded"), false),
        quit_turns_ai_off: truthy(d.get("quit_turns_ai_off"), true),
        keyword_listening: truthy(d.get("keyword_listening"), false),
        keyword,
        followup_seconds: as_int(d.get("followup_seconds")).unwrap_or(10).clamp(5, 20),
        keep_off_game_cores: truthy(d.get("keep_off_game_cores"), false),
        game_ai_in_ram: truthy(d.get("game_ai_in_ram"), true),
        vad_enabled: truthy(d.get("vad_enabled"), false),
        smart_turn: truthy(d.get("smart_turn"), false),
        echo_cancel: truthy(d.get("echo_cancel"), false),
        talk_over: truthy(d.get("talk_over"), false),
        double_check_numbers: truthy(d.get("double_check_numbers"), true),
        expert_for_electronics: truthy(d.get("expert_for_electronics"), true),
        uncensored_model: truthy(d.get("uncensored_model"), true),
        proactivity: as_int(d.get("proactivity")).unwrap_or(1).clamp(0, 3),
        last_weekly_review: weekly,
        google_enabled: truthy(d.get("google_enabled"), false),
        google_client_id: if gid.trim().is_empty() { String::new() } else { crate::security::clean_google_client_id(&gid).unwrap_or_default() },
        blackboard_enabled: truthy(d.get("blackboard_enabled"), false),
        quiet_hours: truthy(d.get("quiet_hours"), false),
        quiet_start: clock(d.get("quiet_start"), "22:00"),
        quiet_end: clock(d.get("quiet_end"), "07:00"),
        hide_orb_for_games: truthy(d.get("hide_orb_for_games"), false),
        side_button: truthy(d.get("side_button"), false),
        searx_enabled: truthy(d.get("searx_enabled"), false),
        searx_port: port,
        journal_enabled: truthy(d.get("journal_enabled"), true),
        journal_excluded: clean_list(d.get("journal_excluded"), 50, |t| Some(collapse(t).chars().take(120).collect())),
        search_folders: clean_list(d.get("search_folders"), 20, |t| Some(t.trim().chars().take(500).collect())),
        microphone: collapse(&s(d.get("microphone"))).chars().take(200).collect(),
        hearing_engine: if ["whisper", "moonshine", "parakeet"].contains(&hearing.as_str()) { hearing } else { "parakeet".into() },
        context_tokens,
        microsoft_enabled: truthy(d.get("microsoft_enabled"), false),
        microsoft_client_id: if mid.is_empty() { String::new() } else { crate::security::clean_microsoft_client_id(&mid).unwrap_or_default() },
        weather_place: collapse(&s(d.get("weather_place"))).chars().take(60).collect(),
        home_url: if home.trim().is_empty() { String::new() } else { crate::security::clean_home_url(&home).unwrap_or_default() },
        home_music_entity: s(d.get("home_music_entity")).chars().take(120).collect(),
        notices,
    }
}

pub fn load_settings_from(path: &Path) -> Result<Settings, String> {
    if !path.exists() {
        let st = Settings::default();
        let _ = save_settings_to(&st, path);
        return Ok(st);
    }
    // A file held for a moment (antivirus, Windows Search) is read again rather than taken for
    // damaged: that used to put every setting back to its default.
    let mut bytes = std::fs::read(path);
    for _ in 0..20 {
        if bytes.is_ok() { break; }
        std::thread::sleep(std::time::Duration::from_millis(50));
        bytes = std::fs::read(path);
    }
    let bytes = bytes.map_err(|e| format!("settings.json could not be read ({e}). Close any program using it and open BabySitter again."))?;
    let raw = match String::from_utf8(bytes).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        Some(Value::Object(m)) => m,
        _ => return Ok(start_fresh(path)),
    };
    let original = as_int(raw.get("schema_version")).unwrap_or(0);
    let st = settings_from_map(&migrate(raw)?);
    if original != SCHEMA_VERSION || !st.notices.is_empty() { let _ = save_settings_to(&st, path); }
    Ok(st)
}

pub fn load_settings() -> Result<Settings, String> { load_settings_from(&crate::paths::settings_path()) }

fn start_fresh(path: &Path) -> Settings {
    let mut backup: PathBuf = path.with_file_name("settings.json.bak");
    if std::fs::rename(path, &backup).is_err() { backup = path.to_path_buf(); }
    let mut st = Settings::default();
    st.notices.push(format!("The settings file could not be read. A copy was kept as {}, and a fresh settings file was started. Start with Windows is off.",
        backup.file_name().unwrap_or_default().to_string_lossy()));
    let _ = save_settings_to(&st, path);
    st
}

pub fn save_settings_to(st: &Settings, path: &Path) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(&st.to_value()).unwrap_or_default() + "\n";
    if let Some(p) = path.parent() { std::fs::create_dir_all(p)?; }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    crate::paths::replace_with_retry(&tmp, path)
}

pub fn save_settings(st: &Settings) -> std::io::Result<()> { save_settings_to(st, &crate::paths::settings_path()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_file_migrates() {
        let m: Map<String, Value> = serde_json::from_str(r#"{"schema_version": 3, "intelligence": "medium", "keyword": "babysitter"}"#).unwrap();
        let st = settings_from_map(&migrate(m).unwrap());
        assert_eq!(st.intelligence, "medium");
        assert_eq!(st.keyword, "baby sitter");
        assert_eq!(st.hearing_engine, "parakeet");
        assert!(st.detect_games);
    }
    #[test]
    fn newer_refused() {
        let m: Map<String, Value> = serde_json::from_str(r#"{"schema_version": 99}"#).unwrap();
        assert!(migrate(m).is_err());
    }
}
