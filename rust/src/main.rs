#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]

#[macro_use]
mod logsetup;
mod assistant;
mod citations;
mod commands;
mod controller;
mod deskstore;
mod filefind;
mod filetext;
mod fmt;
mod gamebudget;
mod games;
mod goals;
mod gpu;
mod hearing;
mod home;
mod intents;
mod keyword;
mod weather;
mod phonemes;
mod kokoro;
mod hotkeys;
mod intelligence;
mod journal;
mod knowledge;
mod netinfo;
mod ollama;
mod paths;
mod pcscan;
mod personality;
mod phrasing;
mod platform;
mod power;
mod privatefile;
mod procs;
mod prompt;
mod pyre;
mod quiet;
mod screen;
mod screenwatch;
mod security;
mod sessions;
mod settings;
mod speech;
mod saynum;
mod suggest;
mod status;
mod tables;
mod techref;
mod electronics;
mod phonereset;
mod timeutil;
mod voice;
mod fillers;
mod social;
mod turntaking;
mod catalog;
mod piper;
mod supertonic;
mod natural;
mod accounts;
mod arith;
mod sources;
mod updates;
mod report;
mod projnotes;
mod datasheets;
mod kicad;
mod launcher;
mod packs;
mod winhotkey;
mod wishlist;
mod writing;
mod accuracy_eval;
mod command_audit;

/// Tests share one private data folder, never the real one, and take turns with files.
#[cfg(test)]
pub mod testenv {
    use parking_lot::{Mutex, MutexGuard};
    static LOCK: Mutex<()> = Mutex::new(());
    static ONCE: std::sync::Once = std::sync::Once::new();
    pub fn private() -> MutexGuard<'static, ()> {
        ONCE.call_once(|| {
            let dir = std::env::temp_dir().join(format!("bs-tests-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::env::set_var("BABYSITTER_DATA_DIR", &dir);
            std::env::set_var("BABYSITTER_NO_OPEN", "1");
            std::env::set_var("BABYSITTER_MUTE", "1");
            std::env::set_var("BABYSITTER_NO_CLIPBOARD", "1");
        });
        LOCK.lock()
    }
}

use assistant::Assistant;
use controller::{Controller, Emit};
use once_cell::sync::OnceCell;
use serde_json::{json, Map, Value};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};

static APP: OnceCell<AppHandle> = OnceCell::new();
static ASSISTANT: OnceCell<Arc<Assistant>> = OnceCell::new();

/// Lists the page may read and change. Everything else stays private to the engine.
const LISTS: &[&str] = &["pins.json", "schedule.json", "goals.json", "memory.json", "requests.json"];

struct Shared {
    a: Arc<Assistant>,
}

fn list_ok(name: &str) -> Result<(), String> {
    if LISTS.contains(&name) { Ok(()) } else { Err("That list isn't available.".into()) }
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

// ---- commands the page calls ------------------------------------------------------

#[tauri::command]
fn app_state(s: State<Shared>) -> Value {
    let ctl = &s.a.ctl;
    let st = ctl.settings.lock().clone();
    let mode = ctl.reply_mode();
    json!({
        "state": ctl.state(),
        "busy": ctl.busy(),
        "reply": s.a.current_reply(),
        "settings": st,
        "persona": personality::persona_name(),
        "mode": {"id": mode.id, "label": mode.label, "model": mode.model},
        "modes": intelligence::MODES.iter().map(|m| json!({"id": m.id, "label": m.label, "summary": m.summary, "vram_mib": m.vram_mib})).collect::<Vec<_>>(),
        "status": ctl.latest_status.lock().clone(),
        "history": ctl.history.lock().clone(),
        "voice": voice::prefs(),
        "speaking": s.a.is_speaking(),
        "hearing": hearing::missing().unwrap_or_default(),
        "keyword_missing": keyword::missing().unwrap_or_default(),
        "keyword_running": keyword::running(),
        "thinking": s.a.busy(),
        "journal_paused": s.a.ctl.journal_paused.load(std::sync::atomic::Ordering::SeqCst),
        "version": env!("CARGO_PKG_VERSION"),
        "data_dir": paths::data_dir().to_string_lossy(),
    })
}

#[tauri::command]
fn send_line(s: State<Shared>, text: String) {
    let a = s.a.clone();
    std::thread::spawn(move || a.on_line(&text));
}

#[tauri::command]
fn power(s: State<Shared>, action: String) {
    let ctl = s.a.ctl.clone();
    std::thread::spawn(move || match action.as_str() {
        "on" => ctl.turn_on(false, ""),
        "on_anyway" => ctl.turn_on(true, ""),
        // Ollama was already running (its own tray app started it): restart it under BabySitter, or use it as it is.
        "on_restart" => ctl.turn_on(false, "restart"),
        "on_use" => ctl.turn_on(false, "use"),
        "off" => ctl.turn_off(false, ""),
        // Off left Ollama's tray app running: close it, or leave it.
        "off_close" => ctl.turn_off(false, "close"),
        "off_leave" => ctl.turn_off(false, "leave"),
        "emergency" => ctl.turn_off(true, ""),
        "game" => ctl.enter_game(false),
        "wake" => ctl.wake(),
        _ => {}
    });
}

#[tauri::command]
fn stop(s: State<Shared>) { s.a.stop(); }

/// Talk pressed: the microphone opens, and BabySitter stops talking so you can.
#[tauri::command]
fn listen_start(s: State<Shared>) -> Result<(), String> {
    if s.a.ctl.state() != "on" {
        return Err("Turn the AI on first.".into());
    }
    // Talk would take over the microphone in the middle of recording your voice for the narrator.
    if OWN_RECORDING.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("Your voice is being recorded for the natural voice. Talk works again when it finishes.".into());
    }
    voice::speaker().stop();
    let mic = s.a.ctl.settings.lock().microphone.clone();
    keyword::pause(true);
    if let Err(e) = hearing::start(&mic) {
        keyword::pause(false);
        return Err(e);
    }
    s.a.phase("Listening… let go when you're done.");
    Ok(())
}

/// Talk let go: the microphone closes and the words are read on a worker thread.
#[tauri::command]
fn listen_stop(s: State<Shared>) {
    keyword::pause(false);
    if let Some(samples) = hearing::stop() {
        let a = s.a.clone();
        std::thread::spawn(move || a.on_recording(samples));
    }
}

#[tauri::command]
fn home_token(token: Option<String>) -> Result<Value, String> {
    match token {
        Some(t) if t.is_empty() => home::forget_token(),
        Some(t) => home::save_token(&t)?,
        None => {}
    }
    Ok(json!({"saved": home::has_token()}))
}

#[tauri::command]
fn packs_status() -> Vec<Value> {
    packs::PACKS.iter().map(|p| json!({"id": p.id, "label": p.label, "kind": p.kind, "note": p.note, "size_mb": p.size_mb, "ready": packs::ready(&p.id)})).collect()
}

static DOWNLOADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts one download (the page has already asked). Progress and the end come as events.
#[tauri::command]
fn download_pack(app: AppHandle, id: String) -> Result<(), String> {
    packs::pack(&id).ok_or("That download is not one BabySitter offers.")?;
    if DOWNLOADING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("A download is already running.".into());
    }
    std::thread::spawn(move || {
        let mut last = u32::MAX;
        let result = packs::download(&id, &mut |pct| {
            if pct != last {
                last = pct;
                let _ = app.emit("pack_progress", json!({"id": id, "percent": pct}));
            }
        });
        DOWNLOADING.store(false, std::sync::atomic::Ordering::SeqCst);
        let (ok, message) = match result { Ok(m) => (true, m), Err(e) => (false, e) };
        let _ = app.emit("pack_done", json!({"id": id, "ok": ok, "message": message}));
    });
    Ok(())
}

#[tauri::command]
fn social_key(key: Option<String>) -> Result<Value, String> {
    match key {
        Some(k) if k.is_empty() => social::forget_key(),
        Some(k) => social::save_key(&k)?,
        None => {}
    }
    Ok(json!({"saved": social::has_key()}))
}

#[tauri::command]
fn microphones() -> Vec<String> { hearing::microphones() }

#[tauri::command]
fn pin_reply(s: State<Shared>) -> bool { s.a.pin_reply().0 }

#[tauri::command]
fn fresh_start(s: State<Shared>) {
    s.a.fresh_start();
    s.a.set_reply("fresh start", "Fresh start. What's next?", "Pins and memory stay. The conversation so far is not sent with the next question.");
}

#[tauri::command]
fn copy_text(text: String) -> bool { platform::set_clipboard(&text) }

#[tauri::command]
fn copy_conversation(s: State<Shared>) -> usize {
    let text = s.a.conversation_text();
    if text.is_empty() || !platform::set_clipboard(&text) { return 0; }
    text.matches("BabySitter: ").count()
}

#[tauri::command]
fn speak_text(s: State<Shared>, text: String) { s.a.speak(&text); }

#[tauri::command]
fn briefing(s: State<Shared>) {
    let a = s.a.clone();
    std::thread::spawn(move || a.briefing("brief me"));
}

#[tauri::command]
fn start_timer(s: State<Shared>, seconds: i64) {
    let a = s.a.clone();
    std::thread::spawn(move || a.begin_timer(seconds, "Timer"));
}

#[tauri::command]
fn list_items(name: String) -> Result<Vec<Map<String, Value>>, String> {
    list_ok(&name)?;
    Ok(deskstore::load_list(&name))
}

#[tauri::command]
fn list_add(app: AppHandle, name: String, fields: Map<String, Value>) -> Result<Map<String, Value>, String> {
    list_ok(&name)?;
    if name == "pins.json" && deskstore::load_list(&name).len() >= assistant::PIN_LIMIT {
        return Err("The board is full. Twelve cards is the limit. Unpin one first.".into());
    }
    let pairs: Vec<(&str, Value)> = fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let item = deskstore::add_item(&name, &pairs);
    let _ = app.emit("changed", name.trim_end_matches(".json"));
    Ok(item)
}

#[tauri::command]
fn list_update(app: AppHandle, name: String, id: String, fields: Map<String, Value>) -> Result<bool, String> {
    list_ok(&name)?;
    let pairs: Vec<(&str, Value)> = fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let ok = deskstore::update_item(&name, &id, &pairs);
    let _ = app.emit("changed", name.trim_end_matches(".json"));
    Ok(ok)
}

#[tauri::command]
fn list_remove(app: AppHandle, name: String, id: String) -> Result<(), String> {
    list_ok(&name)?;
    deskstore::remove_item(&name, &id);
    let _ = app.emit("changed", name.trim_end_matches(".json"));
    Ok(())
}

#[tauri::command]
fn reminder_lines() -> Vec<Value> {
    let now = chrono::Local::now();
    deskstore::load_list("schedule.json")
        .iter()
        .map(|i| json!({"id": deskstore::get(i, "id"), "text": deskstore::get(i, "text"), "line": deskstore::reminder_line(i, now), "fired": deskstore::get(i, "fired") == "yes"}))
        .collect()
}

#[tauri::command]
fn goal_rows() -> Vec<Value> {
    // goal_rows gives (shown line, id, text); a done goal's line starts with "Done.".
    goals::goal_rows(&deskstore::load_list("goals.json"))
        .into_iter()
        .map(|(line, id, text)| {
            let done = line.starts_with("Done. ");
            json!({"id": id, "line": line, "text": text, "done": if done { "yes" } else { "" }})
        })
        .collect()
}

/// How many goals have been finished, all time.
#[tauri::command]
fn goal_count() -> i64 { goals::completed_count() }

/// The Board's Done button: mark the goal done and count it. Returns the new total, or None if it was already done.
#[tauri::command]
fn goal_complete(app: AppHandle, id: String) -> Option<i64> {
    // Checked and marked in one step: a quick double click used to count the same goal twice.
    let total = {
        let _one = deskstore::hold();
        let mut items = deskstore::load_list("goals.json");
        let goal = items.iter_mut().find(|i| deskstore::get(i, "id") == id && deskstore::get(i, "done") != "yes")?;
        goal.insert("done".into(), json!("yes"));
        deskstore::save_list("goals.json", &items).ok()?;
        goals::add_completed()
    };
    let _ = app.emit("changed", "goals");
    Some(total)
}

#[tauri::command]
fn goal_cheer(total: i64) -> String { goals::cheer(total) }

#[tauri::command]
fn request_lines() -> Vec<String> {
    let items = deskstore::load_list(wishlist::FILE);
    if items.is_empty() {
        return vec![];
    }
    wishlist::sheet_lines(&items).into_iter().skip(2).collect()
}

#[tauri::command]
fn request_remove(app: AppHandle, number: i64) -> String {
    let _one = deskstore::hold();
    let (items, gone) = wishlist::remove_number(deskstore::load_list(wishlist::FILE), number);
    let _ = app.emit("changed", "requests");
    match gone {
        Some(g) => {
            let _ = deskstore::save_list(wishlist::FILE, &items);
            format!("Removed: {}.", deskstore::get(&g, "text"))
        }
        None => format!("There's no request number {number}."),
    }
}

#[tauri::command]
fn sessions_list(query: String) -> Vec<sessions::Summary> {
    if query.trim().is_empty() { sessions::list_sessions() } else { sessions::search_sessions(&query) }
}

#[tauri::command]
fn session_load(id: String) -> Result<Value, String> { sessions::load_session(&id) }

#[tauri::command]
fn session_delete(app: AppHandle, id: String) -> Result<(), String> {
    sessions::delete_session(&id)?;
    let _ = app.emit("changed", "history");
    Ok(())
}

#[tauri::command]
fn journal_day(offset: i64) -> Value {
    let day = journal::today() - chrono::Duration::days(offset.max(0));
    let d = journal::load_day(day);
    json!({"date": d.date, "speech": journal::day_speech(&d, if offset == 0 { "today" } else { "that day" }), "detail": journal::day_detail(&d)})
}

#[tauri::command]
fn set_setting(app: AppHandle, s: State<Shared>, key: String, value: Value) -> Result<String, String> {
    let ctl = &s.a.ctl;
    let note = match key.as_str() {
        "intelligence" => {
            let id = value.as_str().unwrap_or("").to_string();
            if !intelligence::is_mode(&id) {
                return Err("That brain size isn't known.".into());
            }
            ctl.set_intelligence(&id);
            String::new()
        }
        "start_with_windows" => ctl.set_autostart(value.as_bool().unwrap_or(false)),
        "keep_off_game_cores" => ctl.set_core_avoidance(value.as_bool().unwrap_or(false)),
        "context_tokens" => ctl.set_context(value.as_u64().unwrap_or(0) as u32),
        "uncensored_model" => ctl.set_uncensored(value.as_bool().unwrap_or(false)),
        "quiet_start" | "quiet_end" => {
            let raw = value.as_str().unwrap_or("").trim().to_string();
            let t = quiet::parse_hhmm(&raw).map_err(|_| format!("\"{raw}\" isn't a time I can use. Write it like 22:00 or 07:00 (24-hour clock)."))?;
            let clean = t.format("%H:%M").to_string();
            {
                let mut st = ctl.settings.lock();
                if key == "quiet_start" { st.quiet_start = clean.clone(); } else { st.quiet_end = clean.clone(); }
            }
            ctl.save();
            String::new()
        }
        "emergency_hotkey" | "power_on_hotkey" => {
            let raw = value.as_str().unwrap_or("").trim().to_string();
            hotkeys::parse_hotkey(&raw).map_err(|e| format!("{e} Write it like Ctrl+Alt+F12."))?;
            let (e, p) = {
                let st = ctl.settings.lock();
                if key == "emergency_hotkey" { (raw, st.power_on_hotkey.clone()) } else { (st.emergency_hotkey.clone(), raw) }
            };
            let problems = winhotkey::apply(&e, &p)?;
            {
                let mut st = ctl.settings.lock();
                st.emergency_hotkey = e;
                st.power_on_hotkey = p;
            }
            ctl.save();
            if problems.is_empty() { "Saved. The key works now.".into() } else { problems.join(" ") }
        }
        "searx_port" => {
            // A port that isn't a number from 1 to 65535 used to turn quietly into 8080.
            let raw = match &value { Value::String(t) => t.trim().to_string(), other => other.to_string() };
            let port: i64 = raw.parse().ok().filter(|p| (1..=65535).contains(p))
                .ok_or_else(|| format!("\"{raw}\" isn't a port. Use a number from 1 to 65535, like 8080. Nothing was changed."))?;
            ctl.settings.lock().searx_port = port;
            ctl.save();
            String::new()
        }
        "home_url" => {
            let raw = value.as_str().unwrap_or("").trim().to_string();
            let clean = if raw.is_empty() { String::new() } else { home::clean_base_url(&raw)? };
            ctl.settings.lock().home_url = clean.clone();
            ctl.save();
            if clean.is_empty() { String::new() } else { format!("Saved: {clean}.") }
        }
        _ => {
            let mut map = match serde_json::to_value(&*ctl.settings.lock()) {
                Ok(Value::Object(m)) => m,
                _ => return Err("Settings could not be read.".into()),
            };
            if !map.contains_key(&key) {
                return Err("That setting isn't known.".into());
            }
            map.insert(key.clone(), value);
            let next = settings::settings_from_map(&map);
            // The saved settings were already clean, so a notice here is about the new value
            // (a wake word it can't use, say). Say why and keep what was there, instead of quietly using a default.
            if !next.notices.is_empty() {
                let _ = app.emit("changed", "settings");
                return Err(next.notices.join(" ").replace(" Using baby sitter.", " Nothing was changed.")
                    .replace(" Using the default keys.", " Nothing was changed.").replace(" Using Low.", " Nothing was changed."));
            }
            *ctl.settings.lock() = next;
            ctl.save();
            if ["keyword_listening", "keyword", "microphone", "vad_enabled", "smart_turn", "echo_cancel", "talk_over"].contains(&key.as_str()) {
                let a = s.a.clone();
                std::thread::spawn(move || a.sync_keyword());
            }
            if key == "hearing_engine" {
                hearing::choose(&ctl.settings.lock().hearing_engine.clone());
            }
            String::new()
        }
    };
    let _ = app.emit("changed", "settings");
    Ok(note)
}

#[tauri::command]
fn voices() -> Value {
    // The Voice tab's order (voice_page.ALL_VOICES), each with whether it can speak on this PC now.
    let catalog: Vec<Value> = catalog::CATALOG.order.iter()
        .filter(|(_, _, engine, _)| engine != "Windows" && engine != "Azure")
        .map(|(accent, name, engine, _)| {
            let extra = catalog::extra(name);
            let ready = match extra { Some(_) => voice::extra_ready(name), None => kokoro::missing().is_none() };
            let need = match extra {
                Some(v) if v.speaker == catalog::CATALOG.own.id => "own".to_string(),
                Some(v) if v.engine == "natural" => "natural".to_string(),
                Some(v) => v.pack.clone(),
                None => "kokoro".to_string(),
            };
            json!({"accent": accent, "name": name, "engine": engine, "ready": ready, "need": need})
        })
        .collect();
    json!({
        "windows": voice::speaker().voices(), "natural": kokoro::voice_names(), "natural_missing": kokoro::missing(),
        "prefs": voice::prefs(), "catalog": catalog, "own_ready": natural::own_ready(),
        "natural_setup": natural::environment_ready() && packs::ready("chatterbox"),
        "fallback_note": natural::fallback_note(), "hearing_in_use": hearing::engine_in_use(),
        "own": {"passage": catalog::CATALOG.own.passage, "consent": catalog::CATALOG.own.consent, "seconds": catalog::CATALOG.own.seconds},
    })
}

#[tauri::command]
fn set_voice(app: AppHandle, name: Option<String>, speed: Option<i64>, pitch: Option<i64>) {
    let path = paths::data_dir().join("voice.json");
    let mut saved = paths::read_json_dict(&path);
    if let Some(n) = name {
        saved.insert("voice".into(), json!(n));
    }
    if let Some(sp) = speed {
        saved.insert("speed".into(), json!(sp.clamp(80, 130)));
    }
    if let Some(p) = pitch {
        saved.insert("pitch".into(), json!(p.clamp(-10, 10)));
    }
    let _ = paths::write_json(&path, &Value::Object(saved));
    let _ = app.emit("changed", "voice");
    // A natural voice shares the card, so a model on Medium or High moves to Low.
    let p = voice::prefs();
    if catalog::is_natural(&p.name) {
        if let Some(a) = ASSISTANT.get() {
            let ctl = &a.ctl;
            if ctl.state() == "on" && ctl.loaded_level.lock().as_str() != "low" {
                ctl.remember("A natural voice is chosen, so the AI moves to Low and both fit on the graphics card.");
                ctl.reload_model(Some("low"));
            }
        }
    }
}

// ---- linked accounts ---------------------------------------------------------------------

fn save_settings_with(s: &State<Shared>, f: impl FnOnce(&mut settings::Settings)) {
    let mut st = s.a.ctl.settings.lock();
    f(&mut st);
    let _ = settings::save_settings(&st);
}

#[tauri::command]
fn accounts_status(s: State<Shared>) -> Value {
    use accounts::Which;
    let st = s.a.ctl.settings.lock().clone();
    json!({
        "google_on": st.google_enabled, "google_client": st.google_client_id, "google_secret": !accounts::client_secret().is_empty(),
        "google": accounts::linked(Which::Google), "school": accounts::linked(Which::School),
        "microsoft_on": st.microsoft_enabled, "microsoft_client": st.microsoft_client_id, "microsoft": accounts::linked(Which::Microsoft),
        "blackboard_on": st.blackboard_enabled, "blackboard": accounts::feed_saved(),
        "rows": s.a.inbox_rows(),
    })
}

/// The client_secret_….json Google gave you: the id goes in Settings, the secret is encrypted.
#[tauri::command]
fn google_client_file(s: State<Shared>, text: String) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!("bs-client-{}.json", std::process::id()));
    std::fs::write(&tmp, &text).map_err(|e| e.to_string())?;
    let parsed = accounts::client_from_file(&tmp);
    let _ = std::fs::remove_file(&tmp);
    let (id, secret) = parsed?;
    accounts::save_client_secret(&secret)?;
    save_settings_with(&s, |st| { st.google_client_id = id; st.google_enabled = true; });
    Ok("The Google client is saved. Its secret is encrypted on this PC. Now press Sign in with Google.".into())
}

static SIGN_IN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Google's or Microsoft's own page in your browser; the code comes back to 127.0.0.1:8765.
#[tauri::command]
fn account_sign_in(app: AppHandle, s: State<Shared>, which: String, client_id: Option<String>) -> Result<String, String> {
    use accounts::Which;
    let w = match which.as_str() { "school" => Which::School, "microsoft" => Which::Microsoft, _ => Which::Google };
    let (verifier, challenge) = accounts::pkce_pair();
    let state: String = verifier.chars().take(16).collect();
    let (url, id, secret) = if w == Which::Microsoft {
        let id = security::clean_microsoft_client_id(client_id.as_deref().unwrap_or(&s.a.ctl.settings.lock().microsoft_client_id))?;
        save_settings_with(&s, |st| st.microsoft_client_id = id.clone());
        (accounts::ms_authorization_url(&id, &state, &challenge)?, id, String::new())
    } else {
        let given = client_id.unwrap_or_default();
        let id = security::clean_google_client_id(if given.trim().is_empty() { s.a.ctl.settings.lock().google_client_id.clone() } else { given }.as_str())
            .map_err(|_| "Choose the Google client file first. Nothing was sent.".to_string())?;
        let secret = accounts::client_secret();
        if secret.is_empty() {
            return Err("Choose the Google client file first (Choose the Google client file…). Google needs the client's secret to finish a sign-in. Nothing was sent.".into());
        }
        save_settings_with(&s, |st| { st.google_client_id = id.clone(); st.google_enabled = true; });
        let prompt = if w == Which::School { "select_account consent" } else { "consent" };
        (accounts::google_authorization_url(&id, &state, &challenge, prompt)?, id, secret)
    };
    if SIGN_IN.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("A sign-in is already waiting in your browser.".into());
    }
    let a = s.a.clone();
    std::thread::spawn(move || {
        let service = if w == Which::Microsoft { "Microsoft" } else { "Google" };
        let result = accounts::listen_for_code(&state, service, 180, || { let _ = platform::open_path(&url); })
            .and_then(|code| if w == Which::Microsoft { accounts::ms_exchange(&id, &code, &verifier) } else { accounts::google_exchange(&id, &code, &verifier, &secret) })
            .and_then(|mut bundle| {
                if w != Which::Microsoft {
                    bundle["signed_in_at"] = json!(chrono::Utc::now().timestamp());
                }
                accounts::save_bundle(w, &bundle)
            });
        SIGN_IN.store(false, std::sync::atomic::Ordering::SeqCst);
        let message = match result {
            Ok(()) => {
                {
                    let mut st = a.ctl.settings.lock();
                    if w == Which::Microsoft { st.microsoft_enabled = true } else { st.google_enabled = true }
                    let _ = settings::save_settings(&st);
                }
                let _ = app.emit("changed", "settings");
                a.refresh_inbox("accounts", match w { Which::School => "school_mail", Which::Microsoft => "mail", _ => "all" });
                match w {
                    Which::Microsoft => "Signed in to Microsoft. The sign-in is encrypted on this PC. Outlook shows in Today.".to_string(),
                    _ => format!("Signed in to {}. The token is encrypted on this PC. BabySitter can refresh it.", w.name()),
                }
            }
            Err(e) => e,
        };
        let _ = app.emit("accounts_note", message);
        let _ = app.emit("changed", "accounts");
    });
    Ok(format!("Waiting for {} in your browser. Read-only mail, calendar, and {}.",
        match w { Which::School => "the school Google account", Which::Microsoft => "your Microsoft account", _ => "your Google account" },
        if w == Which::Microsoft { "OneDrive" } else { "Drive" }))
}

#[tauri::command]
fn account_sign_out(app: AppHandle, s: State<Shared>, which: String) -> Result<String, String> {
    use accounts::Which;
    let w = match which.as_str() { "school" => Which::School, "microsoft" => Which::Microsoft, _ => Which::Google };
    accounts::delete(w)?;
    if w == Which::Microsoft {
        save_settings_with(&s, |st| st.microsoft_enabled = false);
    }
    let _ = app.emit("changed", "accounts");
    Ok(format!("Signed out. The {} sign-in was deleted from this PC.", if w == Which::Microsoft { "Microsoft" } else { w.name() }))
}

#[tauri::command]
fn blackboard_save(app: AppHandle, s: State<Shared>, url: String) -> Result<String, String> {
    accounts::save_feed(&url)?;
    save_settings_with(&s, |st| st.blackboard_enabled = true);
    let _ = app.emit("changed", "accounts");
    s.a.refresh_inbox("accounts", "blackboard");
    Ok("The Blackboard link is saved. It is encrypted on this PC and it is not in settings.json.".into())
}

#[tauri::command]
fn blackboard_delete(app: AppHandle, s: State<Shared>) -> String {
    accounts::delete_feed();
    save_settings_with(&s, |st| st.blackboard_enabled = false);
    let _ = app.emit("changed", "accounts");
    "The Blackboard link is deleted from this PC.".into()
}

#[tauri::command]
fn inbox_check(s: State<Shared>) { s.a.refresh_inbox("Check now", "mail"); }

// ---- the Citation window ------------------------------------------------------------------

/// The last citation in a style ("all" is every style): title, rich text, note, styles.
#[tauri::command]
fn cite_view(s: State<Shared>, style: Option<String>) -> Option<Value> { s.a.cite_view(style.as_deref()) }

/// Copy it: with italics (rich) or plain. Picking a style here also makes it the default.
#[tauri::command]
fn cite_copy(s: State<Shared>, style: String, plain: bool) -> String { s.a.cite_copy(&style, plain) }

/// The Citation window's "Save to sources" button.
#[tauri::command]
fn cite_save(s: State<Shared>) -> String { s.a.cite_save() }

/// The Desk's Sources card: every project (the current one marked), and the styles to pick from.
#[tauri::command]
fn sources_overview() -> Value {
    let current = sources::current_project();
    let mut projects: Vec<Value> = sources::projects().into_iter().map(|(n, c)| json!({"name": n, "count": c})).collect();
    // A project with notes but no sources yet is still a project.
    for (n, _) in projnotes::projects() {
        if !projects.iter().any(|p| p["name"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(&n))) { projects.push(json!({"name": n, "count": 0})); }
    }
    if !projects.iter().any(|p| p["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(&current))) {
        projects.insert(0, json!({"name": current, "count": 0}));
    }
    let styles: Vec<Value> = citations::style_keys().into_iter().map(|k| json!([k.clone(), citations::style_name(&k)])).collect();
    json!({"current": current, "projects": projects, "styles": styles})
}

/// One project's sources, each with its citation in the style picked and the question it was saved for.
#[tauri::command]
fn sources_in(project: String, style: String) -> Vec<Value> {
    sources::in_project(&project)
        .iter()
        .map(|i| {
            let src = sources::to_source(i);
            let cite = citations::cite(&src, &style);
            json!({"id": deskstore::get(i, "id"), "title": src.title, "site": src.site, "url": src.url,
                   "question": deskstore::get(i, "question"), "html": citations::rich(&cite), "plain": citations::plain(&cite)})
        })
        .collect()
}

#[tauri::command]
fn source_remove(app: AppHandle, id: String) {
    sources::remove(&id);
    let _ = app.emit("changed", "sources");
}

/// The current project's notes, oldest first.
#[tauri::command]
fn project_notes() -> Value {
    let p = sources::current_project();
    let items: Vec<Value> = projnotes::in_project(&p).iter()
        .map(|i| json!({"id": deskstore::get(i, "id"), "text": deskstore::get(i, "text"), "created": deskstore::get(i, "created")}))
        .collect();
    json!({"project": p, "notes": items})
}

#[tauri::command]
fn project_note_add(app: AppHandle, text: String) -> Result<(), String> {
    if text.trim().is_empty() { return Err("Type the note first.".into()); }
    projnotes::add(&sources::current_project(), &text);
    let _ = app.emit("changed", "projnotes");
    Ok(())
}

#[tauri::command]
fn project_note_remove(app: AppHandle, id: String) {
    projnotes::remove(&id);
    let _ = app.emit("changed", "projnotes");
}

/// The datasheets added, newest last.
#[tauri::command]
fn datasheets_list() -> Vec<Value> {
    datasheets::list().iter().map(|i| json!({"id": deskstore::get(i, "id"), "name": deskstore::get(i, "name"), "words": deskstore::get(i, "words")})).collect()
}

/// Add a datasheet: the file's bytes, base64, read here and never uploaded.
#[tauri::command]
async fn datasheet_add(app: AppHandle, name: String, data: String) -> Result<String, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.as_bytes()).map_err(|_| "That file didn't arrive whole. Try again.".to_string())?;
    let item = tauri::async_runtime::spawn_blocking(move || datasheets::add(&name, &bytes)).await.map_err(|e| e.to_string())??;
    let _ = app.emit("changed", "datasheets");
    Ok(format!("Added {}. Ask about it by its part name, or say \"the datasheet\".", deskstore::get(&item, "name")))
}

#[tauri::command]
fn datasheet_remove(app: AppHandle, id: String) {
    datasheets::remove(&id);
    let _ = app.emit("changed", "datasheets");
}

/// Check a KiCad board file (its text, read by the window). The answer shows on the Talk page.
#[tauri::command]
async fn board_check(s: State<'_, Shared>, name: String, text: String) -> Result<(), String> {
    let a = s.a.clone();
    tauri::async_runtime::spawn_blocking(move || a.check_board(&name, &text)).await.map_err(|e| e.to_string())
}

/// The programs BabySitter may open by voice.
#[tauri::command]
fn programs_list() -> Vec<Value> {
    launcher::shown().iter().map(|i| json!({"id": deskstore::get(i, "id"), "name": deskstore::get(i, "name"), "path": deskstore::get(i, "path")})).collect()
}

#[tauri::command]
fn program_add(app: AppHandle, name: String, path: String) -> Result<String, String> {
    let item = launcher::add(&name, &path)?;
    let _ = app.emit("changed", "programs");
    Ok(format!("Added. Say \"open {}\".", deskstore::get(&item, "name")))
}

#[tauri::command]
fn program_remove(app: AppHandle, id: String) {
    launcher::remove(&id);
    let _ = app.emit("changed", "programs");
}

#[tauri::command]
fn program_open(id: String) -> Result<String, String> { launcher::launch(&id) }

#[tauri::command]
fn source_set_project(app: AppHandle, name: String) -> String {
    let n = sources::set_current_project(&name);
    let _ = app.emit("changed", "sources");
    n
}

/// Copy one saved citation (rich text, italics kept).
#[tauri::command]
fn source_copy(id: String, style: String) -> String {
    let Some(item) = sources::in_project_all().into_iter().find(|i| deskstore::get(i, "id") == id) else { return "That source is gone.".into() };
    let cite = citations::cite(&sources::to_source(&item), &style);
    if platform::set_clipboard_rich(&citations::plain(&cite), &citations::rich(&cite)) { "Copied.".into() } else { "The clipboard was busy. Try again.".into() }
}

/// Copy a project's works cited / references list.
#[tauri::command]
fn works_cited_copy(s: State<Shared>, project: String, style: String) -> String {
    if sources::in_project(&project).is_empty() {
        return "This project has no sources yet.".into();
    }
    let (ok, _) = s.a.copy_works_cited(&project, &style);
    if ok { format!("{} copied.", sources::list_heading(&style)) } else { "The clipboard was busy. Try again.".into() }
}

// ---- updates ----------------------------------------------------------------------------

static UPDATE_PLAN: parking_lot::Mutex<Option<updates::Plan>> = parking_lot::Mutex::new(None);
static UPDATE_JOB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Check Origin main (or GitHub Releases). Reads only; nothing is changed.
#[tauri::command]
async fn update_check() -> Result<Value, String> {
    let plan = tauri::async_runtime::spawn_blocking(updates::check).await.map_err(|e| e.to_string())??;
    let v = plan.to_json();
    *UPDATE_PLAN.lock() = Some(plan);
    Ok(v)
}

/// Install the plan that was checked and shown (the page asked first), then restart.
#[tauri::command]
fn update_install(app: AppHandle) -> Result<(), String> {
    let plan = UPDATE_PLAN.lock().clone().ok_or("Check for updates first.")?;
    if UPDATE_JOB.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("The update is already being installed.".into());
    }
    std::thread::spawn(move || {
        let a2 = app.clone();
        let r = updates::install(&plan, &move |line: &str| { let _ = a2.emit("update_progress", line); });
        UPDATE_JOB.store(false, std::sync::atomic::Ordering::SeqCst);
        match r {
            Ok(()) => {
                log_info!("Update handed to the helper; closing for the restart.");
                if let Some(a) = ASSISTANT.get() {
                    a.ctl.quit_after_stopping();
                } else {
                    app.exit(0);
                }
            }
            Err(e) => { let _ = app.emit("update_progress", e); }
        }
    });
    Ok(())
}

static NATURAL_JOB: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Set up the natural voices (the page has asked): the helper's Python, Chatterbox, the narrators.
#[tauri::command]
fn natural_setup(app: AppHandle) -> Result<(), String> {
    if NATURAL_JOB.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("The natural voices are already being set up.".into());
    }
    std::thread::spawn(move || {
        let a2 = app.clone();
        let r = natural::setup(&move |line: &str| { let _ = a2.emit("natural_progress", line); });
        NATURAL_JOB.store(false, std::sync::atomic::Ordering::SeqCst);
        let (ok, message) = match r { Ok(m) => (true, m), Err(e) => (false, e) };
        let _ = app.emit("natural_done", json!({"ok": ok, "message": message}));
    });
    Ok(())
}

/// Record your own voice for about 15 seconds (consent was asked on the page). Nothing leaves this PC.
#[tauri::command]
fn record_own(app: AppHandle, s: State<Shared>) -> Result<(), String> {
    // One recording at a time. A second click used to start a second countdown that found the
    // microphone already taken and reported "did not record" over the real one.
    if OWN_RECORDING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("Your voice is already being recorded.".into());
    }
    // A stop pressed earlier, with nothing recording, must not end this recording after a second.
    OWN_STOP.store(false, std::sync::atomic::Ordering::SeqCst);
    let mic = s.a.ctl.settings.lock().microphone.clone();
    voice::speaker().stop();
    keyword::pause(true);
    if let Err(e) = hearing::start(&mic) {
        keyword::pause(false);
        OWN_RECORDING.store(false, std::sync::atomic::Ordering::SeqCst);
        return Err(e);
    }
    let seconds = catalog::CATALOG.own.seconds;
    std::thread::spawn(move || {
        struct Done;
        impl Drop for Done { fn drop(&mut self) { OWN_RECORDING.store(false, std::sync::atomic::Ordering::SeqCst); } }
        let _done = Done;
        for left in (1..=seconds).rev() {
            let _ = app.emit("own_progress", left);
            std::thread::sleep(std::time::Duration::from_secs(1));
            if OWN_STOP.swap(false, std::sync::atomic::Ordering::SeqCst) {
                break;
            }
        }
        let taken = hearing::stop_raw();
        keyword::pause(false);
        let (ok, message) = match taken {
            Some((samples, rate)) => match natural::save_own(&samples, rate) { Ok(m) => (true, m), Err(e) => (false, e) },
            None => (false, "The microphone did not record.".to_string()),
        };
        let _ = app.emit("own_done", json!({"ok": ok, "message": message, "setup": natural::environment_ready() && packs::ready("chatterbox")}));
    });
    Ok(())
}

static OWN_STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static OWN_RECORDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
fn record_own_stop() { OWN_STOP.store(true, std::sync::atomic::Ordering::SeqCst); }

#[tauri::command]
fn delete_own() -> String { natural::delete_own() }

#[tauri::command]
fn rate_tone(label: String) -> Result<String, String> {
    personality::record(&label)?;
    Ok("Saved. I'll use that the next time the AI turns on.".into())
}

#[tauri::command]
fn open_data_folder() -> Result<(), String> { platform::open_path(&paths::data_dir().to_string_lossy()) }

/// The glitch button: the last few replies and who answered them, in one file on this PC.
#[tauri::command]
fn glitch_report(s: State<Shared>, note: String) -> Result<Value, String> {
    let (path, n) = s.a.glitch_report(&note)?;
    Ok(json!({"path": path.to_string_lossy(), "count": n}))
}

/// Shows the reports folder (problem and glitch reports).
#[tauri::command]
fn open_reports() { let _ = platform::open_path(&report::reports_dir().to_string_lossy()); }

/// Make a problem report (a zip on this PC, nothing personal in it) and show its folder.
#[tauri::command]
async fn make_report(s: State<'_, Shared>) -> Result<String, String> {
    let a = s.a.clone();
    let path = tauri::async_runtime::spawn_blocking(move || report::make(&a.ctl)).await.map_err(|e| e.to_string())??;
    let _ = platform::open_path(&report::reports_dir().to_string_lossy());
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
fn wipe_history(app: AppHandle) -> usize {
    let n = sessions::wipe_sessions();
    let _ = app.emit("changed", "history");
    n
}

#[tauri::command]
fn quit(app: AppHandle, s: State<Shared>, force: bool) -> String {
    let ctl = &s.a.ctl;
    if force {
        ctl.quit_after_stopping();
        return "wait".into();
    }
    let r = ctl.request_quit();
    if r == "quit" {
        finish(&app);
    }
    r.into()
}

#[tauri::command]
fn quit_leave_running(app: AppHandle) { finish(&app); }

#[tauri::command]
fn show_orb(app: AppHandle, show: bool) {
    if let Some(o) = app.get_webview_window("orb") {
        if show {
            let _ = o.show();
        } else {
            let _ = o.hide();
        }
    }
}

#[tauri::command]
fn show_window(app: AppHandle) { show_main(&app); }

fn finish(app: &AppHandle) {
    if let Some(a) = ASSISTANT.get() {
        a.stop();
        a.ctl.shutdown_threads();
    }
    winhotkey::clear();
    app.exit(0);
}

// ---- start ---------------------------------------------------------------------------

fn main() {
    // The update helper: a copy of the new exe that swaps it in once this window has closed.
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--finish-update" {
        std::process::exit(updates::finish(&args[2]));
    }
    let settings = match settings::load_settings() {
        Ok(s) => s,
        Err(e) => {
            platform::message_box(&format!("BabySitter could not read its settings.\n\n{e}"));
            return;
        }
    };
    let emit: Emit = Arc::new(|ev: &str, v: Value| {
        if ev == "state" {
            if let (Some(a), Some(st)) = (ASSISTANT.get(), v.get("state").and_then(Value::as_str)) {
                a.on_state(st);
            }
        }
        if ev == "show_cite" {
            if let Some(w) = APP.get().and_then(|a| a.get_webview_window("cite")) {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }
        // A question the window must answer brings the window up, even from the tray or a hotkey.
        if ["show_window", "ollama_offer", "tray_prompt", "confirm_old_version", "game_offer"].contains(&ev) {
            if let Some(app) = APP.get() {
                show_main(app);
            }
        }
        if ev == "quit_ready" {
            if let Some(app) = APP.get() {
                finish(app);
            }
            return;
        }
        if let Some(app) = APP.get() {
            let _ = app.emit(ev, v);
        }
    });
    let ctl = Controller::new(settings, emit.clone());
    let a = Assistant::new(ctl.clone(), emit);
    let _ = ASSISTANT.set(a.clone());
    {
        let busy = a.clone();
        *ctl.reply_busy.lock() = Box::new(move || busy.busy() || busy.is_speaking());
        // A natural voice shares the card, so the AI runs on Low while one is chosen.
        *ctl.voice_wants_card.lock() = Box::new(|| catalog::is_natural(&voice::prefs().name));
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .manage(Shared { a: a.clone() })
        .invoke_handler(tauri::generate_handler![home_token,
            social_key,
            packs_status,
            download_pack, 
            listen_start, listen_stop, microphones,
            app_state, send_line, power, stop, pin_reply, fresh_start, copy_text, copy_conversation, speak_text, briefing, start_timer,
            list_items, list_add, list_update, list_remove, reminder_lines, goal_rows, goal_count, goal_complete, goal_cheer, request_lines, request_remove,
            sessions_list, session_load, session_delete, journal_day, set_setting, voices, set_voice, rate_tone,
            open_data_folder, make_report, wipe_history, quit, quit_leave_running, show_orb, show_window,
            natural_setup, record_own, record_own_stop, delete_own,
            accounts_status, google_client_file, account_sign_in, account_sign_out, blackboard_save, blackboard_delete, inbox_check,
            update_check, update_install, cite_view, cite_copy, cite_save, sources_overview, sources_in, source_remove, source_set_project, project_notes, project_note_add, project_note_remove, datasheets_list, datasheet_add, datasheet_remove, board_check, programs_list, program_add, program_remove, program_open,
            source_copy, works_cited_copy, glitch_report, open_reports
        ])
        .setup(move |app| {
            let _ = APP.set(app.handle().clone());
            // A finished update says so once, after the window is up.
            let note = updates::consume_note();
            if !note.is_empty() {
                log_info!("{note}");
                let h = app.handle().clone();
                std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_secs(3)); let _ = h.emit("notice", note); });
            }
            // Tray: open, turn on or off, quit.
            let open = MenuItem::with_id(app, "open", "Open BabySitter", true, None::<&str>)?;
            let on = MenuItem::with_id(app, "on", "Turn the AI on", true, None::<&str>)?;
            let off = MenuItem::with_id(app, "off", "Turn the AI off", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &on, &off, &quit])?;
            let mut tray = TrayIconBuilder::with_id("main").tooltip("BabySitter").menu(&menu).show_menu_on_left_click(false);
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, ev| {
                let Some(a) = ASSISTANT.get() else { return };
                match ev.id.as_ref() {
                    "open" => show_main(app),
                    "on" => {
                        let c = a.ctl.clone();
                        std::thread::spawn(move || c.turn_on(false, ""));
                    }
                    "off" => {
                        let c = a.ctl.clone();
                        std::thread::spawn(move || c.turn_off(false, ""));
                    }
                    "quit" => {
                        show_main(app);
                        let _ = app.emit("quit_asked", Value::Null);
                    }
                    _ => {}
                }
            })
            .on_tray_icon_event(|t, ev| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                    show_main(t.app_handle());
                }
            })
            .build(app)?;

            // Global keys: emergency stop and turn on.
            winhotkey::start(|id| {
                let Some(a) = ASSISTANT.get() else { return };
                let c = a.ctl.clone();
                if id == hotkeys::EMERGENCY_ID {
                    a.stop();
                    std::thread::spawn(move || c.turn_off(true, ""));
                } else if id == hotkeys::POWER_ON_ID {
                    std::thread::spawn(move || c.turn_on(false, ""));
                }
            });
            let (e, p) = {
                let st = ctl.settings.lock();
                (st.emergency_hotkey.clone(), st.power_on_hotkey.clone())
            };
            match winhotkey::apply(&e, &p) {
                Ok(notes) => {
                    for n in notes {
                        ctl.remember(&n);
                    }
                }
                Err(err) => ctl.remember(&err),
            }

            // Closing the window hides it to the tray; Quit is in the tray and on the page.
            if let Some(w) = app.get_webview_window("main") {
                let w2 = w.clone();
                w.on_window_event(move |ev| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                        api.prevent_close();
                        let _ = w2.hide();
                    }
                });
                let _ = w.show();
            }
            // The Citation window stays ready: closing it only hides it.
            if let Some(w) = app.get_webview_window("cite") {
                let w2 = w.clone();
                w.on_window_event(move |ev| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                        api.prevent_close();
                        let _ = w2.hide();
                    }
                });
            }
            ctl.start();
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running BabySitter");
}
