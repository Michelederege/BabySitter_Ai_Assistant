//! Connects the window to the power switch. Slow work runs on background threads so the
//! window stays responsive. Signals become events the window listens to.

use crate::gamebudget::{fitting_level, room_mib, small_fits, GameBudget, HEAVY_BUSY};
use crate::games::{clean_process_name, first_matching_game, GameWatch};
use crate::intelligence::{get_mode, mark_installed};
use crate::ollama::{classify_ollama_process, OllamaClient};
use crate::power::{Gates, PowerResult, PowerService, ERROR, GAME, OFF, ON, STARTING};
use crate::settings::{save_settings, Settings};
use crate::status::{StatusCollector, StatusSnapshot};
use crate::{log_error, log_info};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// How long a borrowed Expert stays loaded without an electronics question.
const BORROW_IDLE: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, serde::Serialize)]
pub struct VersionReport { pub found: bool, pub version: Option<(u32, u32, u32)>, pub raw: String, pub older: bool, pub message: String, pub tray_running: bool }

pub fn version_message(found: Option<(u32, u32, u32)>, raw: &str, missing: Option<String>) -> (bool, bool, String) {
    if let Some(m) = missing { return (false, false, m); }
    let Some(v) = found else {
        let shown: String = if raw.trim().is_empty() { "no text".into() } else { raw.trim().chars().take(240).collect() };
        return (true, true, format!("I could not read the Ollama version, so I'm treating it as too old. It said: {shown}"));
    };
    let dotted = format!("{}.{}.{}", v.0, v.1, v.2);
    let min = crate::intelligence::MIN_OLLAMA_VERSION;
    if v < min {
        return (true, true, format!("Ollama {dotted} is older than {}.{}.{}. Anything older has a critical security flaw (CVE-2026-103663): a program on this PC can make Ollama write a file outside its model folder and run it. Update Ollama itself before you turn the AI on. ollama pull only refreshes models, not the engine. The download page is https://ollama.com/download", min.0, min.1, min.2));
    }
    (true, false, format!("Ollama {dotted} is new enough."))
}

pub fn check_ollama(o: &OllamaClient) -> VersionReport {
    let (raw, missing) = o.read_version_text();
    let parsed = if missing.is_none() { crate::ollama::parse_ollama_version(&raw) } else { None };
    let (found, older, message) = version_message(parsed, &raw, missing);
    VersionReport { found, version: parsed, raw, older, message, tray_running: !o.tray_names().is_empty() }
}

enum Job { On { model: String, ctx: u32, game: Option<String>, restart: bool }, Reload { model: String, ctx: u32 }, Game, Off { emergency: bool, tray: String }, Quit }

struct Inner {
    busy: bool,
    pending_off: Option<(bool, String)>,
    quit_after_off: bool,
    emergency_latched: bool,
    accepted_old_version: bool,
    outside_ollama_choice: String,
    game_prompt_open: bool,
    journal_last: Option<Instant>,
    ollama_gone: u32,
}

pub struct Controller {
    pub settings: Mutex<Settings>,
    pub ollama: Arc<OllamaClient>,
    pub probe: Arc<Mutex<StatusCollector>>,
    pub power: Arc<PowerService>,
    pub gates: Arc<Gates>,
    pub games: Mutex<GameWatch>,
    pub budget: Mutex<GameBudget>,
    pub loaded_level: Mutex<String>,
    /// Expert borrowed for electronics questions: the level it was borrowed from, and when it last answered.
    pub borrowed: Mutex<Option<(String, Instant)>>,
    pub cancel: Arc<AtomicBool>,
    pub version: Mutex<Option<VersionReport>>,
    pub latest_status: Mutex<Option<StatusSnapshot>>,
    pub history: Mutex<Vec<String>>,
    pub force_quit: AtomicBool,
    pub journal_paused: AtomicBool,
    pub reply_busy: Mutex<Box<dyn Fn() -> bool + Send + Sync>>,
    pub voice_wants_card: Mutex<Box<dyn Fn() -> bool + Send + Sync>>,
    inner: Mutex<Inner>,
    jobs: Mutex<Option<Sender<Job>>>,
    stop_status: Arc<AtomicBool>,
    priority_note: String,
    emit: Emit,
    pub status_ticks: AtomicU32,
}

impl Controller {
    pub fn new(settings: Settings, emit: Emit) -> Arc<Self> {
        crate::intelligence::set_context(settings.context_tokens.max(0) as u32);
        crate::intelligence::set_uncensored(settings.uncensored_model);
        let ollama = Arc::new(OllamaClient::new());
        let probe = Arc::new(Mutex::new(StatusCollector::new(ollama.clone())));
        let gates = Arc::new(Gates::default());
        let power = Arc::new(PowerService::new(ollama.clone(), probe.clone(), gates.clone()));
        let priority_note = crate::platform::lower_own_priority();
        let _ = crate::platform::apply_game_core_avoidance(settings.keep_off_game_cores);
        Arc::new(Controller {
            settings: Mutex::new(settings), ollama, probe, power, gates,
            games: Mutex::new(GameWatch::default()), budget: Mutex::new(GameBudget::default()),
            loaded_level: Mutex::new(String::new()), borrowed: Mutex::new(None), cancel: Arc::new(AtomicBool::new(false)),
            version: Mutex::new(None), latest_status: Mutex::new(None), history: Mutex::new(vec![]),
            force_quit: AtomicBool::new(false), journal_paused: AtomicBool::new(false),
            reply_busy: Mutex::new(Box::new(|| false)), voice_wants_card: Mutex::new(Box::new(|| false)),
            inner: Mutex::new(Inner { busy: false, pending_off: None, quit_after_off: false, emergency_latched: false,
                accepted_old_version: false, outside_ollama_choice: String::new(), game_prompt_open: false, journal_last: None, ollama_gone: 0 }),
            jobs: Mutex::new(None), stop_status: Arc::new(AtomicBool::new(false)), priority_note, emit,
            status_ticks: AtomicU32::new(0),
        })
    }

    pub fn state(&self) -> String { self.power.state() }
    pub fn busy(&self) -> bool { self.inner.lock().busy }
    fn emit_state(&self, state: &str, msg: &str) { (self.emit)("state", json!({"state": state, "message": msg})); }
    fn notice(&self, t: &str) { (self.emit)("notice", json!(t)); }
    pub fn save(&self) { let s = self.settings.lock().clone(); if let Err(e) = save_settings(&s) { log_error!("Could not save settings: {e}"); } }

    pub fn start(self: &Arc<Self>) {
        self.remember(&self.priority_note.clone());
        self.remember("BabySitter opened with the AI off. Nothing is listening.");
        let notices = std::mem::take(&mut self.settings.lock().notices);
        for n in &notices { self.remember(n); self.notice(n); }
        if !notices.is_empty() { self.save(); }
        let _ = self.sync_autostart();
        let sealed = crate::sessions::seal_old_files();
        if sealed > 0 { log_info!("Encrypted {sealed} History and fact files left in plain text by an older version."); }
        crate::journal::prune(crate::journal::today());
        self.emit_state(OFF, "The AI is off. Nothing is listening.");
        // The power worker.
        let (tx, rx) = channel::<Job>();
        *self.jobs.lock() = Some(tx);
        let me = self.clone();
        std::thread::Builder::new().name("power".into()).spawn(move || {
            while let Ok(job) = rx.recv() {
                if matches!(job, Job::Quit) { return; }
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| me.dispatch(job)));
                let result = match res {
                    Ok((r, ok_load)) => {
                        if ok_load && r.ok { if let Ok(names) = me.ollama.installed_models() { mark_installed(&names); } }
                        r
                    }
                    Err(_) => { log_error!("Power job failed."); PowerResult::new(ERROR, "Something broke inside the power switch.", false) }
                };
                me.on_job(result);
            }
        }).ok();
        // The status reader, every 2 seconds.
        let me = self.clone();
        std::thread::Builder::new().name("status".into()).spawn(move || {
            crate::platform::mark_current_thread_efficient();
            let report = check_ollama(&me.ollama);
            me.on_version(report);
            while !me.stop_status.load(Ordering::SeqCst) {
                let snap = me.probe.lock().snapshot();
                me.on_status(snap);
                for _ in 0..20 { if me.stop_status.load(Ordering::SeqCst) { return; } std::thread::sleep(Duration::from_millis(100)); }
            }
        }).ok();
    }

    fn dispatch(&self, job: Job) -> (PowerResult, bool) {
        let emit = self.emit.clone();
        let me_state = self.power.clone();
        let history = &self.history;
        let progress = move |t: &str| {
            let st = me_state.state();
            let shown = if st != OFF { st } else { STARTING.into() };
            { let mut h = history.lock(); h.push(t.to_string()); let n = h.len(); if n > 12 { h.drain(..n - 12); } }
            log_info!("{t}");
            emit("state", json!({"state": shown, "message": t}));
        };
        match job {
            Job::On { model, ctx, game, restart } => (self.power.turn_on(&model, ctx, &self.cancel, game.as_deref(), &progress, restart), true),
            Job::Reload { model, ctx } => (self.power.reload_model(&model, ctx, &self.cancel, &progress), true),
            Job::Game => (self.power.enter_game_mode(&progress), false),
            Job::Off { emergency, tray } => (self.power.turn_off(emergency, &tray, &progress), false),
            Job::Quit => (PowerResult::new(ERROR, "", false), false),
        }
    }

    fn submit(&self, job: Job) { if let Some(tx) = self.jobs.lock().as_ref() { let _ = tx.send(job); } }

    pub fn shutdown_threads(&self) {
        self.stop_all_ai();
        self.stop_status.store(true, Ordering::SeqCst);
        self.submit(Job::Quit);
    }

    pub fn stop_all_ai(&self) {
        crate::voice::release_engines();
        if self.ollama.we_started_server() { self.ollama.stop_server(); }
        else if self.ollama.port_open_t(Duration::from_millis(300)) { let _ = self.ollama.unload_all(); }
    }

    pub fn turn_on(&self, ignore_old_version: bool, ollama_choice: &str) {
        let (q, a, b) = { let s = self.settings.lock(); (s.quiet_hours, s.quiet_start.clone(), s.quiet_end.clone()) };
        if crate::quiet::in_quiet_hours(q, &a, &b) {
            let m = crate::quiet::quiet_sentence(&a, &b);
            self.remember(&m);
            self.emit_state(&self.state(), &m);
            return;
        }
        {
            let v = self.version.lock().clone();
            let mut inner = self.inner.lock();
            if let Some(v) = v { if v.older && !ignore_old_version && !inner.accepted_old_version { drop(inner); (self.emit)("confirm_old_version", json!(v.message)); return; } }
            if ignore_old_version { inner.accepted_old_version = true; }
            if !ollama_choice.is_empty() { inner.outside_ollama_choice = ollama_choice.into(); }
            if !inner.busy && inner.outside_ollama_choice.is_empty() && !self.ollama.we_started_server() && self.ollama.port_open() {
                drop(inner);
                (self.emit)("ollama_offer", Value::Null);
                return;
            }
            if inner.busy {
                drop(inner);
                self.remember("Still working on the last power change.");
                self.emit_state(&self.state(), "Still working on the last power change.");
                return;
            }
            // Claimed while still holding the lock: a quick double click used to pass the check twice
            // and load the model twice.
            inner.busy = true;
        }
        *self.borrowed.lock() = None;
        let (level, game) = self.level_for_start();
        self.pick_game_model(&level);
        let mode = get_mode(&level);
        *self.loaded_level.lock() = level;
        self.cancel.store(false, Ordering::SeqCst);
        let restart = {
            let mut inner = self.inner.lock();
            inner.emergency_latched = false;
            inner.outside_ollama_choice == "restart" && !self.ollama.we_started_server()
        };
        self.set_busy(true);
        self.emit_state(STARTING, &format!("Starting… loading {}.", mode.model));
        self.submit(Job::On { model: mode.model.into(), ctx: mode.num_ctx, game, restart });
    }

    fn level_for_start(&self) -> (String, Option<String>) {
        let s = self.settings.lock().clone();
        let mut chosen = s.intelligence.clone();
        if (self.voice_wants_card.lock())() && chosen != "low" {
            self.remember("A natural voice is chosen, so the AI loads on Low and both fit on the graphics card.");
            chosen = "low".into();
        }
        crate::ollama::set_memory_only(false);
        self.budget.lock().in_ram = false;
        let snap = self.latest_status.lock().clone();
        let Some(snap) = snap.filter(|_| s.auto_game_mode) else { return (chosen, None) };
        let Some(game) = self.game_match(&snap) else { return (chosen, None) };
        // A game is already running. If the chosen level fits on the card beside it, it starts there;
        // otherwise, with plenty of RAM, it starts in system memory and leaves the card alone.
        let start_room = snap.gpu.as_ref().map(|g| room_mib(g.total_mib, g.used_mib, g.ollama_mib));
        let start_busy = snap.load_of(Some(game.as_str())).map(|l| l.busy);
        if self.memory_mode_allowed(&snap) && !crate::gamebudget::card_fits(&chosen, start_room, start_busy) {
            let free = snap.ram_total_bytes.saturating_sub(snap.ram_used_bytes);
            if let Some(level) = crate::gamebudget::ram_level(&chosen, free) {
                crate::ollama::set_memory_only(true);
                { let mut b = self.budget.lock(); b.in_ram = true; b.restore_to = chosen.clone(); b.auto_game = false; }
                self.remember(&format!("{game} is running, so {} starts in system memory and the graphics card is all the game's.", get_mode(level).label));
                return (level.into(), None);
            }
        }
        let may_unload = self.games.lock().auto_switch_target(Some(&game)).is_some();
        let busy = snap.load_of(Some(game.as_str())).map(|l| l.busy);
        if let (Some(b), Some(g)) = (busy, snap.gpu.as_ref()) {
            if b >= HEAVY_BUSY {
                let room_now = room_mib(g.total_mib, g.used_mib, g.ollama_mib);
                if small_fits(Some(room_now)) {
                    if chosen != "very_low" { let mut bud = self.budget.lock(); bud.entered_game(&chosen); bud.restore_to = chosen.clone(); }
                    self.remember(&format!("{game} is keeping the graphics card {}% busy, so the AI starts on Very low.", b.round() as i64));
                    return ("very_low".into(), None);
                }
            }
        }
        if may_unload && busy.is_some_and(|b| b >= HEAVY_BUSY) {
            self.budget.lock().entered_game(&chosen);
            self.remember(&format!("{game} is keeping the graphics card {}% busy, so game mode starts instead.", busy.unwrap().round() as i64));
            return (chosen, Some(game));
        }
        let Some(g) = snap.gpu.as_ref() else { return (chosen, may_unload.then_some(game)) };
        let room = room_mib(g.total_mib, g.used_mib, g.ollama_mib);
        match fitting_level(&chosen, room) {
            None => {
                if may_unload { self.budget.lock().entered_game(&chosen); return (chosen, Some(game)); }
                ("low".into(), None)
            }
            Some(level) => {
                if level != chosen {
                    self.budget.lock().restore_to = chosen.clone();
                    self.remember(&format!("{game} is running. About {} MB of video memory is left, so {} is loading instead of {}.",
                        crate::fmt::thousands(room), get_mode(level).label, get_mode(&chosen).label));
                }
                (level.into(), None)
            }
        }
    }

    pub fn reply_mode(&self) -> crate::intelligence::Mode {
        let mut l = self.loaded_level.lock().clone();
        if l.is_empty() { l = self.settings.lock().intelligence.clone(); }
        get_mode(&l).clone()
    }

    /// The mode that answers this question. Electronics, PCB and repair questions borrow Expert
    /// when the graphics card is free (the user ranks accuracy first, 2026-12-09); Ollama swaps
    /// the model for that question. The next everyday question goes back to the level that was
    /// loaded. Only one model is ever loaded. The second value is a line to show while it swaps.
    pub fn mode_for_question(&self, tech: bool) -> (crate::intelligence::Mode, Option<String>) {
        let loaded = { let l = self.loaded_level.lock().clone(); if l.is_empty() { self.settings.lock().intelligence.clone() } else { l } };
        let held = self.borrowed.lock().clone();
        if let Some((from, _)) = held {
            if loaded != "expert" {
                // Something else reloaded in the meantime (a game, a level change).
                *self.borrowed.lock() = None;
            } else if tech {
                *self.borrowed.lock() = Some((from, Instant::now()));
                return (get_mode("expert"), None);
            } else {
                *self.borrowed.lock() = None;
                self.pick_game_model(&from);
                *self.loaded_level.lock() = from.clone();
                let m = get_mode(&from);
                self.remember(&format!("An everyday question, so {} ({}) answers again and Expert unloads.", m.label, m.model));
                let note = format!("Switching back to {}.", m.label);
                return (m, Some(note));
            }
        }
        if !tech || loaded == "expert" { return (get_mode(&loaded), None); }
        if let Some(why) = crate::gamebudget::borrow_blocker(&self.borrow_check()) {
            log_info!("An electronics question stays on {}: {why}.", get_mode(&loaded).label);
            return (get_mode(&loaded), None);
        }
        *self.borrowed.lock() = Some((loaded.clone(), Instant::now()));
        *self.loaded_level.lock() = "expert".into();
        let m = get_mode("expert");
        self.remember(&format!("An electronics question and the graphics card is free, so Expert ({}) answers it instead of {}.", m.model, get_mode(&loaded).label));
        (m, Some("Asking Expert, the most accurate for electronics. Loading it takes a few seconds.".into()))
    }

    fn borrow_check(&self) -> crate::gamebudget::BorrowCheck {
        let snap = self.latest_status.lock().clone();
        let (in_ram, restore_pending) = { let b = self.budget.lock(); (b.in_ram, !b.restore_to.is_empty()) };
        crate::gamebudget::BorrowCheck {
            setting_on: self.settings.lock().expert_for_electronics,
            ai_on: self.state() == ON,
            power_busy: self.busy(),
            game: snap.as_ref().and_then(|s| self.game_match(s)).is_some(),
            in_ram: in_ram || crate::ollama::memory_only(),
            restore_pending,
            voice_on_card: (self.voice_wants_card.lock())(),
            expert_installed: crate::intelligence::model_ready(get_mode("expert").model),
            card_room_mib: snap.as_ref().and_then(|s| s.gpu.as_ref()).map(|g| room_mib(g.total_mib, g.used_mib, g.ollama_mib)),
            ram_free: snap.as_ref().filter(|s| s.ram_total_bytes > 0).map(|s| s.ram_total_bytes.saturating_sub(s.ram_used_bytes)),
        }
    }

    /// Borrowed Expert holds the whole card and about 13 GB of system memory. After 10 minutes
    /// without an electronics question, the level it was borrowed from loads again.
    fn return_borrowed_if_idle(&self) {
        let from = match self.borrowed.lock().as_ref() {
            Some((f, t)) if t.elapsed() >= BORROW_IDLE => f.clone(),
            _ => return,
        };
        if self.busy() || self.state() != ON || (self.reply_busy.lock())() { return; }
        if self.loaded_level.lock().as_str() != "expert" { *self.borrowed.lock() = None; return; }
        self.remember(&format!("No electronics questions for 10 minutes, so {} loads again and Expert unloads.", get_mode(&from).label));
        self.reload_model(Some(&from));
    }

    /// Game mode: the 4B when the game leaves room for it, otherwise the 2B.
    fn pick_game_model(&self, level: &str) {
        if level != "very_low" { return; }
        // In system memory the card's room doesn't matter: the better 4B always fits there.
        let room = if crate::ollama::memory_only() { Some(i64::MAX / 2) } else {
            self.latest_status.lock().as_ref().and_then(|s| s.gpu.as_ref().map(|g| crate::gamebudget::room_mib(g.total_mib, g.used_mib, g.ollama_mib)))
        };
        let m = crate::intelligence::pick_game_model(room);
        self.remember(&format!("Game mode uses {m}."));
    }

    pub fn reload_model(&self, level: Option<&str>) {
        if !self.claim() { return; }
        *self.borrowed.lock() = None;
        if level.is_none() { self.budget.lock().restore_to.clear(); }
        let mut level = level.map(String::from).unwrap_or_else(|| self.settings.lock().intelligence.clone());
        if (self.voice_wants_card.lock())() && level != "low" { level = "low".into(); }
        self.pick_game_model(&level);
        let mode = get_mode(&level);
        *self.loaded_level.lock() = level;
        self.cancel.store(false, Ordering::SeqCst);
        self.set_busy(true);
        self.submit(Job::Reload { model: mode.model.into(), ctx: mode.num_ctx });
    }

    pub fn enter_game(&self, auto: bool) {
        if self.busy() { return; }
        let st = self.state();
        if st == OFF { self.notice("Turn the AI on first. Game mode unloads a model that is already loaded."); return; }
        if st == GAME { return; }
        if auto { let c = self.settings.lock().intelligence.clone(); self.budget.lock().entered_game(&c); } else { self.budget.lock().forget(); }
        self.games.lock().suppress(None);
        if !self.claim() { return; }
        *self.borrowed.lock() = None;
        self.submit(Job::Game);
    }

    pub fn wake(&self) {
        let m = self.latest_status.lock().clone().and_then(|s| self.game_match(&s));
        self.budget.lock().forget();
        self.games.lock().suppress(m);
        self.turn_on(false, "");
    }

    pub fn game_match(&self, snap: &StatusSnapshot) -> Option<String> {
        let s = self.settings.lock();
        first_matching_game(&s.game_processes, &snap.process_names).or_else(|| if s.detect_games { snap.detected_game.clone() } else { None })
    }

    pub fn turn_off(&self, emergency: bool, tray_choice: &str) {
        // No choice given (the Off button, the tray, a voice command): ask about Ollama's tray app, as the Python app did.
        let mut tray_choice = if tray_choice.is_empty() { "ask".to_string() } else { tray_choice.to_string() };
        if emergency {
            self.inner.lock().emergency_latched = true;
            self.cancel.store(true, Ordering::SeqCst);
            self.ollama.abort();
            tray_choice = "close".into();
        }
        let (busy, latched) = { let i = self.inner.lock(); (i.busy, i.emergency_latched) };
        if busy {
            self.inner.lock().pending_off = Some((emergency || latched, tray_choice));
            self.cancel.store(true, Ordering::SeqCst);
            if emergency || self.ollama.we_started_server() { self.ollama.abort(); }
            self.remember("Stopping…");
            return;
        }
        self.start_off(emergency || latched, &tray_choice);
    }

    /// "quit", "ask", or "wait".
    pub fn request_quit(&self) -> &'static str {
        if self.busy() {
            self.inner.lock().quit_after_off = true;
            self.turn_off(false, "close");
            return "wait";
        }
        let st = self.state();
        if [ON, GAME, STARTING, ERROR].contains(&st.as_str()) || self.ollama.port_open() || self.ollama.we_started_server() { return "ask"; }
        "quit"
    }

    pub fn quit_after_stopping(&self) { self.inner.lock().quit_after_off = true; self.turn_off(false, "close"); }

    pub fn set_intelligence(&self, id: &str) {
        if !crate::intelligence::is_mode(id) { return; }
        { let mut s = self.settings.lock(); s.intelligence = id.into(); s.context_tokens = 0; }
        crate::intelligence::set_context(0);
        self.save();
        self.budget.lock().restore_to.clear();
        let st = self.state();
        (self.emit)("reload_offered", json!(st == ON));
        if st == GAME { self.remember("Intelligence saved. It applies the next time the model loads."); }
    }

    /// Every mode on the heretic builds, or on the official models. Reloads at once when the AI is on.
    pub fn set_uncensored(&self, on: bool) -> String {
        self.settings.lock().uncensored_model = on;
        self.save();
        crate::intelligence::set_uncensored(on);
        if self.ollama.port_open() {
            if let Ok(names) = self.ollama.installed_models() { crate::intelligence::mark_installed(&names); }
        }
        let missing: Vec<&str> = if on {
            crate::intelligence::UNCENSORED.iter().map(|(_, h)| *h).filter(|h| !crate::intelligence::model_ready(h)).collect()
        } else { vec![] };
        let level = self.loaded_level.lock().clone();
        let st = self.state();
        let mut note = if on { "Uncensored models are on for every mode.".to_string() } else { "Back to the official models.".to_string() };
        if !missing.is_empty() && self.ollama.port_open() {
            note += &format!(" Not installed, so those modes stay official: {}.", missing.join(", "));
        }
        if st == ON && !self.busy() && !level.is_empty() {
            self.reload_model(Some(&level));
            note += &format!(" Reloading {}.", crate::intelligence::get_mode(&level).model);
        } else {
            note += " It applies the next time a model loads.";
        }
        note
    }

    pub fn set_context(&self, tokens: u32) -> String {
        let t = crate::intelligence::set_context(tokens);
        let level = if t != 0 { crate::intelligence::level_for_context(t).to_string() } else { self.settings.lock().intelligence.clone() };
        { let mut s = self.settings.lock(); s.context_tokens = t as i64; s.intelligence = level.clone(); }
        self.budget.lock().restore_to.clear();
        self.save();
        let st = self.state();
        if st == ON && !self.busy() { self.reload_model(None); }
        else if st == GAME { self.remember("The memory setting is saved. It applies the next time the model loads."); }
        level
    }

    pub fn set_autostart(&self, on: bool) -> String { self.settings.lock().start_with_windows = on; self.save(); self.sync_autostart() }

    pub fn set_core_avoidance(&self, on: bool) -> String {
        self.settings.lock().keep_off_game_cores = on;
        self.save();
        let note = crate::platform::apply_game_core_avoidance(on);
        if !on { return "Core avoidance is off.".into(); }
        if note.is_empty() { "Core avoidance is on.".into() } else { note }
    }

    pub fn add_game(&self, name: &str) -> Result<String, String> {
        let c = clean_process_name(name)?;
        { let mut s = self.settings.lock(); if !s.game_processes.iter().any(|g| g.eq_ignore_ascii_case(&c)) { s.game_processes.push(c.clone()); } }
        self.save();
        Ok(c)
    }
    pub fn remove_game(&self, name: &str) { self.settings.lock().game_processes.retain(|g| !g.eq_ignore_ascii_case(name)); self.save(); }

    pub fn add_journal_excluded(&self, name: &str) -> Result<String, String> {
        let c = clean_process_name(name)?;
        {
            let mut s = self.settings.lock();
            if s.journal_excluded.len() >= 50 { return Err("Fifty excluded programs is the limit. Remove one first.".into()); }
            if !s.journal_excluded.iter().any(|g| g.eq_ignore_ascii_case(&c)) { s.journal_excluded.push(c.clone()); }
        }
        self.save();
        Ok(c)
    }
    pub fn remove_journal_excluded(&self, name: &str) { self.settings.lock().journal_excluded.retain(|g| !g.eq_ignore_ascii_case(name)); self.save(); }

    fn start_off(&self, emergency: bool, tray: &str) {
        *self.borrowed.lock() = None;
        crate::ollama::set_memory_only(false);
        self.budget.lock().in_ram = false;
        self.set_busy(true);
        self.emit_state(STARTING, "Turning off…");
        self.submit(Job::Off { emergency, tray: tray.into() });
    }

    fn on_job(&self, result: PowerResult) {
        let (pending, latched) = {
            let mut i = self.inner.lock();
            i.busy = false;
            (i.pending_off.take(), i.emergency_latched)
        };
        if let Some((em, choice)) = pending {
            if result.state != OFF { self.start_off(em, &choice); return; }
        }
        if result.message == "Stopped while starting." && !result.ok {
            self.start_off(latched, if latched { "close" } else { "ask" });
            return;
        }
        self.set_busy(false);
        self.apply(result);
    }

    fn apply(&self, r: PowerResult) {
        self.remember(&r.message);
        log_info!("Power -> {}: {}", r.state, r.message);
        self.emit_state(&r.state, &r.message);
        if r.needs_tray_close { (self.emit)("tray_prompt", json!(r.message)); return; }
        if r.state == ON { (self.emit)("reload_offered", json!(false)); }
        let quit_after = self.inner.lock().quit_after_off;
        if quit_after {
            if (r.state == OFF && r.ok) || self.force_quit.load(Ordering::SeqCst) {
                (self.emit)("quit_ready", Value::Null);
            } else {
                self.inner.lock().quit_after_off = false;
                self.notice(&format!("I didn't close the app, because the AI may still be running. {}", r.message));
            }
        }
    }

    fn on_status(&self, snap: StatusSnapshot) {
        *self.latest_status.lock() = Some(snap.clone());
        self.status_ticks.fetch_add(1, Ordering::Relaxed);
        let st = self.state();
        let auto = self.settings.lock().auto_game_mode;
        self.probe.lock().keep_reading = auto && (st == ON || st == GAME);
        (self.emit)("status", serde_json::to_value(&snap).unwrap_or(Value::Null));
        self.journal_tick();
        self.watch_ollama(&snap);
        self.return_borrowed_if_idle();
        if self.busy() || !auto || !(st == ON || st == GAME) { return; }
        if (self.reply_busy.lock())() { return; }
        let game = self.game_match(&snap);
        let may_unload = match &game { Some(g) => self.games.lock().auto_switch_target(Some(g)).is_some(), None => { self.games.lock().auto_switch_target(None); false } };
        let gpu = snap.gpu.as_ref().map(|g| (g.total_mib, g.used_mib, g.ollama_mib));
        let ram_free = (snap.ram_total_bytes > 0).then(|| snap.ram_total_bytes.saturating_sub(snap.ram_used_bytes));
        let (chosen, loaded) = { let s = self.settings.lock(); let l = self.loaded_level.lock().clone(); (s.intelligence.clone(), if l.is_empty() { s.intelligence.clone() } else { l }) };
        let busy = snap.load_of(game.as_deref()).map(|l| l.busy);
        // Memory mode first, but only when the chosen level doesn't fit on the card beside the game
        // (or the game keeps the card heavily busy): then the AI moves off the card instead of shrinking.
        if self.memory_mode_allowed(&snap) {
            let ours_ram = if game.is_some() && !self.budget.lock().in_ram { self.our_ram_bytes() } else { 0 };
            let room = gpu.map(|(t, u, o)| room_mib(t, u, o));
            let fits = crate::gamebudget::card_fits(&chosen, room, busy);
            let ram_action = self.budget.lock().decide_ram(game.as_deref(), &st, &chosen, &loaded, ram_free, ours_ram, fits);
            if let Some(a) = ram_action { self.carry_out(a, game); return; }
        } else if self.budget.lock().in_ram {
            // Turned off mid-game: back onto the graphics card, and the card rules take over.
            self.budget.lock().in_ram = false;
            self.carry_out(crate::gamebudget::Action { kind: "from_ram", level: chosen.clone(), reason: "Memory mode was turned off.".into() }, game);
            return;
        }
        let action = self.budget.lock().decide(game.as_deref(), &st, &chosen, &loaded, gpu, ram_free, may_unload, busy);
        self.carry_out(action, game);
    }

    /// The setting is on and this PC has the memory for it.
    fn memory_mode_allowed(&self, snap: &StatusSnapshot) -> bool {
        self.settings.lock().game_ai_in_ram && snap.ram_total_bytes >= crate::gamebudget::RAM_MODE_MIN_TOTAL
    }

    /// System memory our loaded model holds now (Expert on the card keeps part of itself there).
    fn our_ram_bytes(&self) -> u64 {
        self.ollama.running_models().map(|ms| ms.iter().map(|m| m.size_bytes.saturating_sub(m.vram_bytes)).sum()).unwrap_or(0)
    }

    fn watch_ollama(&self, snap: &StatusSnapshot) {
        let mut i = self.inner.lock();
        if i.busy || self.state() != ON || snap.port_open { i.ollama_gone = 0; return; }
        i.ollama_gone += 1;
        if i.ollama_gone < 3 { return; }
        i.ollama_gone = 0;
        drop(i);
        *self.power.state.lock() = ERROR.into();
        let m = "Ollama stopped unexpectedly, so the AI can't answer. Press Try again to start it.";
        self.remember(m);
        self.emit_state(ERROR, m);
    }

    fn carry_out(&self, a: crate::gamebudget::Action, game: Option<String>) {
        match a.kind {
            "lower" => { self.remember(&format!("{} Switching to {} until the game closes.", a.reason, get_mode(&a.level).label)); self.reload_model(Some(&a.level)); }
            "restore" => { self.remember(&format!("{} Going back to {}.", a.reason, get_mode(&a.level).label)); self.reload_model(Some(&a.level)); }
            "to_ram" => {
                crate::ollama::set_memory_only(true);
                self.remember(&format!("{} Answers come slower while the game runs, and a hard question it thinks through can take a couple of minutes, but it stays just as smart.", a.reason));
                self.reload_model(Some(&a.level));
            }
            "from_ram" => {
                crate::ollama::set_memory_only(false);
                self.remember(&format!("{} Moving {} back onto the graphics card.", a.reason, get_mode(&a.level).label));
                self.reload_model(Some(&a.level));
            }
            "leave_game" => { self.remember(&format!("{} Leaving game mode and loading the model again.", a.reason)); self.turn_on(false, ""); }
            "game" if game.is_some() => {
                if self.settings.lock().game_mode_ask {
                    let mut i = self.inner.lock();
                    if i.game_prompt_open { return; }
                    i.game_prompt_open = true;
                    drop(i);
                    (self.emit)("game_offer", json!(game.unwrap()));
                    return;
                }
                self.remember(&format!("{} Switching to game mode.", a.reason));
                crate::ollama::set_memory_only(false);
                self.budget.lock().in_ram = false;
                self.enter_game(true);
            }
            _ => {}
        }
    }

    pub fn game_prompt_closed(&self) { self.inner.lock().game_prompt_open = false; }

    fn journal_tick(&self) {
        let (enabled, excluded) = { let s = self.settings.lock(); (s.journal_enabled, s.journal_excluded.clone()) };
        if !enabled || self.journal_paused.load(Ordering::SeqCst) { return; }
        let st = self.state();
        if st != ON && st != GAME { return; }
        {
            let mut i = self.inner.lock();
            if let Some(last) = i.journal_last { if last.elapsed().as_secs() < crate::journal::SAMPLE_SECONDS as u64 { return; } }
            i.journal_last = Some(Instant::now());
        }
        let Some(app) = crate::platform::foreground_process_name() else { return };
        let now = chrono::Local::now().naive_local();
        let mut day = crate::journal::load_day(now.date());
        if crate::journal::record_sample(&mut day, &app, now, crate::journal::SAMPLE_SECONDS, &excluded) {
            if let Err(e) = crate::journal::save_day(&day) { log_error!("Could not write the journal: {e}"); }
        }
    }

    fn on_version(&self, r: VersionReport) {
        self.remember(&r.message);
        *self.version.lock() = Some(r.clone());
        (self.emit)("version", serde_json::to_value(&r).unwrap_or(Value::Null));
    }

    pub fn tray_is_running(&self) -> bool {
        match self.latest_status.lock().as_ref() {
            None => self.version.lock().as_ref().is_some_and(|v| v.tray_running),
            Some(s) => s.process_names.iter().any(|n| classify_ollama_process(n) == Some("tray")),
        }
    }

    pub fn close_tray_now(&self) -> String {
        if self.ollama.close_tray().is_empty() { return "The Ollama tray app was not running.".into(); }
        self.remember("Closed the Ollama tray app.");
        "Closed the Ollama tray app.".into()
    }

    pub fn sync_autostart(&self) -> String {
        let on = self.settings.lock().start_with_windows;
        if let Err(e) = crate::platform::sync_autostart(on, &crate::platform::autostart_command()) {
            self.settings.lock().start_with_windows = false;
            self.save();
            let m = format!("Could not change Start with Windows ({e}). It is off.");
            self.remember(&m);
            return m;
        }
        if on { "BabySitter will start when you sign in to Windows. The AI will still start off.".into() } else { "BabySitter will not start with Windows.".into() }
    }

    fn set_busy(&self, b: bool) { self.inner.lock().busy = b; (self.emit)("busy", json!(b)); }

    /// Become busy unless already busy, in one step (checking, then setting, let two clicks both through).
    fn claim(&self) -> bool {
        {
            let mut i = self.inner.lock();
            if i.busy { return false; }
            i.busy = true;
        }
        (self.emit)("busy", json!(true));
        true
    }

    pub fn remember(&self, text: &str) {
        if text.is_empty() { return; }
        let mut h = self.history.lock();
        h.push(text.into());
        let n = h.len();
        if n > 12 { h.drain(..n - 12); }
        drop(h);
        log_info!("{text}");
    }
}

#[cfg(test)]
mod expert_for_electronics {
    use super::*;

    fn controller(setting_on: bool) -> Arc<Controller> {
        let s = Settings { intelligence: "very_low".into(), expert_for_electronics: setting_on, ..Settings::default() };
        let ctl = Controller::new(s, Arc::new(|_: &str, _: Value| {}));
        ctl.power.force_state(ON);
        *ctl.loaded_level.lock() = "very_low".into();
        crate::intelligence::add_installed(get_mode("expert").model);
        ctl
    }

    #[test]
    fn electronics_borrows_expert_and_everyday_talk_gives_it_back() {
        let _env = crate::testenv::private();
        let ctl = controller(true);
        let (m, note) = ctl.mode_for_question(false);
        assert_eq!((m.id, note), ("very_low", None), "everyday talk stays on the chosen level");
        let (m, note) = ctl.mode_for_question(true);
        assert_eq!(m.id, "expert");
        assert!(note.is_some(), "the swap is shown");
        assert_eq!(ctl.loaded_level.lock().as_str(), "expert");
        let (m, note) = ctl.mode_for_question(true);
        assert_eq!((m.id, note), ("expert", None), "a follow-up stays on Expert without a new note");
        let (m, note) = ctl.mode_for_question(false);
        assert_eq!(m.id, "very_low");
        assert!(note.is_some());
        assert_eq!(ctl.loaded_level.lock().as_str(), "very_low");
        assert!(ctl.borrowed.lock().is_none());
        assert_eq!(ctl.mode_for_question(false).1, None);
    }

    #[test]
    fn stays_put_when_off_or_in_game_mode_or_already_expert() {
        let _env = crate::testenv::private();
        let ctl = controller(false);
        assert_eq!(ctl.mode_for_question(true).0.id, "very_low", "setting off");
        let ctl = controller(true);
        ctl.power.force_state(GAME);
        assert_eq!(ctl.mode_for_question(true).0.id, "very_low", "game mode");
        let ctl = controller(true);
        ctl.budget.lock().restore_to = "low".into();
        assert_eq!(ctl.mode_for_question(true).0.id, "very_low", "lowered for a game");
        // Chosen Expert is never "given back" to anything.
        let ctl = controller(true);
        *ctl.loaded_level.lock() = "expert".into();
        let (m, note) = ctl.mode_for_question(true);
        assert_eq!((m.id, note), ("expert", None));
        assert_eq!(ctl.mode_for_question(false).0.id, "expert");
    }

    #[test]
    fn a_reload_ends_the_borrow() {
        let _env = crate::testenv::private();
        let ctl = controller(true);
        ctl.mode_for_question(true);
        // A game lowered the level while Expert was borrowed.
        *ctl.loaded_level.lock() = "low".into();
        let (m, note) = ctl.mode_for_question(false);
        assert_eq!((m.id, note), ("low", None));
        assert!(ctl.borrowed.lock().is_none());
    }
}
