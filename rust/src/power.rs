//! The on / off / game-mode switch. The app always starts off.

use crate::fmt::{format_mib, thousands};
use crate::intelligence::{batch_for, low_load_note, room_for_model};
use crate::ollama::{context_problem, spill_problem, OllamaClient, OllamaError};
use crate::status::StatusCollector;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const OFF: &str = "off";
pub const STARTING: &str = "starting";
pub const ON: &str = "on";
pub const GAME: &str = "game";
pub const ERROR: &str = "error";

#[derive(Clone, Debug, serde::Serialize)]
pub struct PowerResult { pub state: String, pub message: String, pub ok: bool, pub needs_tray_close: bool, pub tray_names: Vec<String> }

impl PowerResult {
    pub fn new(state: &str, message: impl Into<String>, ok: bool) -> Self {
        PowerResult { state: state.into(), message: message.into().trim().to_string(), ok, needs_tray_close: false, tray_names: vec![] }
    }
}

/// The microphone switch and the push-to-talk keys follow this.
#[derive(Default)]
pub struct Gates { pub armed: AtomicBool, pub assistant_keys: AtomicBool }

pub struct PowerService {
    pub ollama: Arc<OllamaClient>,
    pub probe: Arc<Mutex<StatusCollector>>,
    pub gates: Arc<Gates>,
    pub state: Mutex<String>,
    load_note: Mutex<String>,
}

type Progress<'a> = &'a dyn Fn(&str);

impl PowerService {
    pub fn new(ollama: Arc<OllamaClient>, probe: Arc<Mutex<StatusCollector>>, gates: Arc<Gates>) -> Self {
        PowerService { ollama, probe, gates, state: Mutex::new(OFF.into()), load_note: Mutex::new(String::new()) }
    }
    pub fn state(&self) -> String { self.state.lock().clone() }
    fn set(&self, s: &str) { *self.state.lock() = s.into(); }
    #[cfg(test)]
    pub fn force_state(&self, s: &str) { self.set(s); }

    fn free_mib(&self) -> Option<i64> {
        self.probe.lock().read_gpu().ok().map(|g| g.total_mib - g.used_mib)
    }

    pub fn turn_on(&self, model: &str, num_ctx: u32, cancel: &Arc<AtomicBool>, game_name: Option<&str>, progress: Progress, restart_ollama: bool) -> PowerResult {
        if self.state() == ON && !cancel.load(Ordering::SeqCst) { return PowerResult::new(ON, "The AI is already on.", true); }
        self.set(STARTING);
        self.load_note.lock().clear();
        progress("Starting Ollama in the background…");
        let private;
        let r: Result<Option<PowerResult>, OllamaError> = (|| {
            if cancel.load(Ordering::SeqCst) { return Ok(Some(self.cancelled())); }
            if restart_ollama && self.ollama.port_open() && !self.ollama.we_started_server() {
                progress("Restarting Ollama under BabySitter so its settings apply…");
                self.ollama.close_tray();
                self.ollama.stop_server();
                for _ in 0..40 {
                    if !self.ollama.port_open() || cancel.load(Ordering::SeqCst) { break; }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            if !self.ollama.port_open() {
                self.ollama.start_server(num_ctx)?;
                progress("Waiting for Ollama to answer on this computer…");
                let up = self.ollama.wait_until_up(180.0, cancel, progress)?;
                if cancel.load(Ordering::SeqCst) { return Ok(Some(self.cancelled())); }
                if !up {
                    self.stop_if_we_started();
                    return Ok(Some(self.fail("Ollama did not answer at 127.0.0.1:11434. If you just installed it, restart the PC and try again.")));
                }
            }
            Ok(None)
        })();
        match r {
            Ok(Some(res)) => return res,
            Ok(None) => {}
            Err(e) => {
                if cancel.load(Ordering::SeqCst) { return self.cancelled(); }
                self.stop_if_we_started();
                return self.fail(&e.0);
            }
        }
        private = self.ollama.endpoint_is_private();
        if private == Some(false) {
            self.stop_if_we_started();
            return self.fail("Ollama is listening on the whole network, not only this computer. Turn the AI off and let BabySitter start it, or quit Ollama's own tray app and try again.");
        }
        if cancel.load(Ordering::SeqCst) { return self.cancelled(); }
        if let Some(game) = game_name {
            let mut res = self.enter_game_mode(progress);
            res.message = format!("{game} is running, so no model was loaded. Game mode is on and the graphics card is free.");
            return res;
        }
        progress(&format!("Loading {model}. The first time can take a minute…"));
        let r: Result<Option<PowerResult>, OllamaError> = (|| {
            let mut free = self.free_mib();
            if room_for_model(free, model, num_ctx).is_some() && self.ollama.port_open() {
                self.ollama.unload_all()?;
                free = self.free_mib();
            }
            if let Some(blocked) = room_for_model(free, model, num_ctx) {
                self.stop_if_we_started();
                return Ok(Some(self.fail(&blocked)));
            }
            self.ollama.preload(model, num_ctx, Some(batch_for(model, num_ctx)))?;
            if let Some(placed) = self.after_load(model, num_ctx) { return Ok(Some(placed)); }
            if cancel.load(Ordering::SeqCst) { return Ok(Some(self.cancelled())); }
            Ok(None)
        })();
        match r {
            Ok(Some(res)) => return res,
            Ok(None) => {}
            Err(e) => {
                if cancel.load(Ordering::SeqCst) { return self.cancelled(); }
                self.stop_if_we_started();
                return self.fail(&e.0);
            }
        }
        self.gates.armed.store(true, Ordering::SeqCst);
        self.gates.assistant_keys.store(true, Ordering::SeqCst);
        self.set(ON);
        let where_ = if self.ollama.we_started_server() { "Ollama was started with no window, and only this computer can reach it." } else { "Ollama was already running, so BabySitter used it." };
        let privacy = if private.is_none() && !self.ollama.we_started_server() { " I could not check whether other computers can reach Ollama." } else { "" };
        let note = std::mem::take(&mut *self.load_note.lock());
        let extra = if note.is_empty() { String::new() } else { format!(" {note}") };
        PowerResult::new(ON, format!("The AI is on. {model} is loaded ({} of context). {where_}{privacy}{extra}", thousands(num_ctx as i64)), true)
    }

    pub fn reload_model(&self, model: &str, num_ctx: u32, cancel: &Arc<AtomicBool>, progress: Progress) -> PowerResult {
        let st = self.state();
        if st == GAME { return PowerResult::new(GAME, "The model is unloaded in game mode. The new setting applies when you wake it.", true); }
        if st != ON { return PowerResult::new(&st, "Turn the AI on before reloading the model.", false); }
        self.load_note.lock().clear();
        progress("Reloading the model with the new intelligence setting…");
        let r: Result<Option<PowerResult>, OllamaError> = (|| {
            if cancel.load(Ordering::SeqCst) { return Ok(Some(self.cancelled())); }
            if self.ollama.port_open() { self.ollama.unload_all()?; }
            if let Some(blocked) = room_for_model(self.free_mib(), model, num_ctx) { return Ok(Some(self.fail(&blocked))); }
            self.ollama.preload(model, num_ctx, Some(batch_for(model, num_ctx)))?;
            Ok(self.after_load(model, num_ctx))
        })();
        match r {
            Ok(Some(res)) => return res,
            Ok(None) => {}
            Err(e) => return self.fail(&e.0),
        }
        self.set(ON);
        let note = std::mem::take(&mut *self.load_note.lock());
        let extra = if note.is_empty() { String::new() } else { format!(" {note}") };
        PowerResult::new(ON, format!("Reloaded {model} with {} of context.{extra}", thousands(num_ctx as i64)), true)
    }

    fn after_load(&self, model: &str, num_ctx: u32) -> Option<PowerResult> {
        let running = self.ollama.running_models().ok()?;
        let family = model.split(':').next().unwrap_or(model);
        let m = running.iter().find(|m| m.name.contains(family))?;
        // In memory mode the whole model is in system memory on purpose.
        if crate::ollama::memory_only() {
            if m.vram_bytes > 512 * 1024 * 1024 {
                *self.load_note.lock() = format!("Memory mode asked for system memory, but {:.1} GB went onto the graphics card.", m.vram_bytes as f64 / 1e9);
            }
            return None;
        }
        if let Some(sp) = spill_problem(m).filter(|_| !crate::intelligence::splits_by_design(model)) {
            let _ = self.ollama.unload_all();
            self.stop_if_we_started();
            return Some(self.fail(&sp));
        }
        let mut notes = vec![];
        if let Some(s) = context_problem(m, num_ctx) { notes.push(s); }
        if let Some(b) = low_load_note(&m.name, m.vram_bytes, num_ctx) { notes.push(b); }
        if !notes.is_empty() { *self.load_note.lock() = notes.join(" "); }
        None
    }

    pub fn enter_game_mode(&self, progress: Progress) -> PowerResult {
        progress("Unloading models so the graphics card is free…");
        if self.ollama.port_open() {
            if let Err(e) = self.ollama.unload_all() { return self.fail(&format!("Game mode could not unload the model. {e}")); }
            match self.ollama.running_models() {
                Ok(still) if !still.is_empty() => {
                    let names: Vec<_> = still.iter().map(|m| m.name.clone()).collect();
                    return self.fail(&format!("Game mode could not unload: {}.", names.join(", ")));
                }
                Err(e) => return self.fail(&format!("Game mode could not unload the model. {e}")),
                _ => {}
            }
        }
        self.gates.armed.store(true, Ordering::SeqCst);
        self.gates.assistant_keys.store(true, Ordering::SeqCst);
        self.set(GAME);
        PowerResult::new(GAME, "Game mode. Models are unloaded so the graphics card is free. The microphone stays closed, and Ollama stays running with nothing loaded.", true)
    }

    /// tray_choice is "ask", "close", or "leave".
    pub fn turn_off(&self, emergency: bool, tray_choice: &str, progress: Progress) -> PowerResult {
        progress("Turning the AI off…");
        self.gates.armed.store(false, Ordering::SeqCst);
        self.gates.assistant_keys.store(false, Ordering::SeqCst);
        let mut notes: Vec<String> = vec![];
        let before = self.probe.lock().read_gpu().ok().map(|g| g.used_mib);
        if self.ollama.port_open() {
            progress("Unloading models…");
            match self.ollama.unload_all() {
                Ok(names) if !names.is_empty() => notes.push(format!("Unloaded {}.", names.join(", "))),
                Ok(_) => {}
                Err(e) => notes.push(format!("Could not unload cleanly ({e}). Stopping Ollama anyway.")),
            }
        }
        let tray = self.ollama.tray_names();
        let choice = if emergency { "close" } else { tray_choice };
        if !tray.is_empty() && choice == "ask" {
            self.set(ERROR);
            let mut r = PowerResult::new(ERROR, "Models were unloaded, but Ollama's own tray app is still running. It can load a model again and hold the graphics card. Close it?", false);
            r.needs_tray_close = true;
            r.tray_names = tray;
            return r;
        }
        if !tray.is_empty() && choice == "close" {
            progress("Closing Ollama's tray app…");
            if !self.ollama.close_tray().is_empty() {
                notes.push(if emergency { "Emergency stop also closed Ollama's tray app so it could not reload a model.".into() } else { "Closed Ollama's tray app.".into() });
            }
        }
        progress("Stopping Ollama…");
        self.ollama.stop_server();
        self.confirm_off(before, &notes)
    }

    fn confirm_off(&self, before: Option<i64>, notes: &[String]) -> PowerResult {
        if self.ollama.port_open() {
            return self.fail(&format!("The AI is not fully off. Something is still listening on port 11434. {}", notes.join(" ")));
        }
        let (held, detail) = match self.probe.lock().read_gpu() {
            Err(e) => (None, if e.is_empty() { "Video memory could not be checked.".into() } else { e }),
            Ok(g) => {
                let (held, d) = crate::gpu::explain_gpu_hold(Some(g.ollama_mib));
                let mut d = format!("{d} Video memory in use is {} of {}.", format_mib(g.used_mib), format_mib(g.total_mib));
                if let Some(b) = before { d += &format!(" Before the shutdown it was {}.", format_mib(b)); }
                (held, d)
            }
        };
        if held == Some(true) { return self.fail(&format!("{detail} {}", notes.join(" "))); }
        self.set(OFF);
        let mut msg = format!("The AI is off. Nothing is listening on port 11434. {detail}");
        if !notes.is_empty() { msg += &format!(" {}", notes.join(" ")); }
        if held.is_none() { msg += " Look at the video memory card to be sure the model is gone."; }
        PowerResult::new(OFF, msg, true)
    }

    fn stop_if_we_started(&self) { if self.ollama.we_started_server() { self.ollama.stop_server(); } }

    pub fn fail(&self, message: &str) -> PowerResult {
        self.set(ERROR);
        self.gates.armed.store(false, Ordering::SeqCst);
        self.gates.assistant_keys.store(false, Ordering::SeqCst);
        PowerResult::new(ERROR, message, false)
    }

    fn cancelled(&self) -> PowerResult { PowerResult::new(&self.state(), "Stopped while starting.", false) }
}
