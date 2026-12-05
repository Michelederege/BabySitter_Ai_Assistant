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
mod suggest;
mod status;
mod tables;
mod techref;
mod timeutil;
mod voice;
mod fillers;
mod social;
mod turntaking;
mod catalog;
mod piper;
mod supertonic;
mod natural;
mod packs;
mod winhotkey;
mod wishlist;
mod writing;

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
        "off" => ctl.turn_off(false, ""),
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
        .map(|i| json!({"id": deskstore::get(i, "id"), "line": deskstore::reminder_line(i, now), "fired": deskstore::get(i, "fired") == "yes"}))
        .collect()
}

#[tauri::command]
fn goal_rows() -> Vec<Value> {
    goals::goal_rows(&deskstore::load_list("goals.json"))
        .into_iter()
        .map(|(id, line, done)| json!({"id": id, "line": line, "done": done}))
        .collect()
}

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
            *ctl.settings.lock() = next;
            ctl.save();
            if ["keyword_listening", "keyword", "microphone", "vad_enabled", "smart_turn", "echo_cancel", "talk_over"].contains(&key.as_str()) {
                let a = s.a.clone();
                std::thread::spawn(move || a.sync_keyword());
            }
            if key == "hearing_engine" {
                hearing::choose(&ctl.settings.lock().hearing_engine.clone());
            }
            if key == "emergency_hotkey" || key == "power_on_hotkey" {
                let (e, p) = {
                    let st = ctl.settings.lock();
                    (st.emergency_hotkey.clone(), st.power_on_hotkey.clone())
                };
                winhotkey::apply(&e, &p)?.join(" ")
            } else {
                String::new()
            }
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
    let mic = s.a.ctl.settings.lock().microphone.clone();
    voice::speaker().stop();
    keyword::pause(true);
    if let Err(e) = hearing::start(&mic) {
        keyword::pause(false);
        return Err(e);
    }
    let seconds = catalog::CATALOG.own.seconds;
    std::thread::spawn(move || {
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
            app_state, send_line, power, stop, pin_reply, fresh_start, copy_text, speak_text, briefing, start_timer,
            list_items, list_add, list_update, list_remove, reminder_lines, goal_rows, request_lines, request_remove,
            sessions_list, session_load, session_delete, journal_day, set_setting, voices, set_voice, rate_tone,
            open_data_folder, wipe_history, quit, quit_leave_running, show_orb, show_window,
            natural_setup, record_own, record_own_stop, delete_own
        ])
        .setup(move |app| {
            let _ = APP.set(app.handle().clone());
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
            ctl.start();
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running BabySitter");
}
