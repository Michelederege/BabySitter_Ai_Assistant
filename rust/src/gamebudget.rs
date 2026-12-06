//! Fit the AI beside a running game, by how much memory the game leaves.

use crate::intelligence::{get_mode, model_ready, MODES};

pub const ORDER: [&str; 5] = ["expert", "high", "medium", "low", "very_low"];
pub const SETTLE_READINGS: u32 = 3;
pub const CLOSED_READINGS: u32 = 5;
pub const RAM_FLOOR_BYTES: u64 = 1024 * 1024 * 1024;
pub const HEAVY_BUSY: f64 = 85.0;

fn mode_vram(id: &str) -> u32 { MODES.iter().find(|m| m.id == id).map(|m| m.vram_mib).unwrap_or(u32::MAX) }
fn label(id: &str) -> &'static str { get_mode(id).label }

pub fn card_words(game: &str, busy: Option<f64>, memory_mib: Option<u32>) -> String {
    let mut parts = vec![];
    if let Some(b) = busy { parts.push(format!("{}% of the graphics card", b.round() as i64)); }
    if let Some(m) = memory_mib.filter(|m| *m > 0) {
        let size = if m >= 1024 { format!("{:.1} GB", m as f64 / 1024.0) } else { format!("{} MB", crate::fmt::thousands(m as i64)) };
        parts.push(if parts.is_empty() { format!("{size} of the graphics card's memory") } else { format!("{size} of its memory") });
    }
    if parts.is_empty() { return format!("{game} is running, but Windows didn't say how hard it's working the graphics card"); }
    format!("{game} is using {}", parts.join(" and "))
}

pub fn room_mib(total: i64, used: i64, ours: i64) -> i64 {
    let others = (used - ours.max(0)).max(0);
    (total - others).max(0)
}

pub fn fitting_level(chosen: &str, room: i64) -> Option<&'static str> {
    let start = ORDER.iter().position(|l| *l == chosen).unwrap_or(1);
    for level in &ORDER[start..] {
        if *level == "very_low" && *level != chosen && !model_ready(crate::intelligence::VERY_LOW_MODEL) { continue; }
        if mode_vram(level) as i64 <= room { return Some(level); }
    }
    None
}

pub fn small_fits(room: Option<i64>) -> bool {
    model_ready(crate::intelligence::VERY_LOW_MODEL) && room.map_or(true, |r| mode_vram("very_low") as i64 <= r)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action { pub kind: &'static str, pub level: String, pub reason: String }

impl Action {
    fn none() -> Self { Action { kind: "none", level: String::new(), reason: String::new() } }
    fn new(kind: &'static str, level: &str, reason: String) -> Self { Action { kind, level: level.into(), reason } }
}

#[derive(Default)]
pub struct GameBudget {
    pub restore_to: String,
    pub auto_game: bool,
    pending: Option<(String, String)>,
    pending_count: u32,
    closed_count: u32,
}

impl GameBudget {
    pub fn entered_game(&mut self, chosen: &str) {
        self.auto_game = true;
        if self.restore_to.is_empty() { self.restore_to = chosen.into(); }
    }
    pub fn forget(&mut self) { *self = GameBudget::default(); }

    fn settled(&mut self, verdict: (&str, &str)) -> bool {
        let v = (verdict.0.to_string(), verdict.1.to_string());
        if self.pending.as_ref() == Some(&v) { self.pending_count += 1; } else { self.pending = Some(v); self.pending_count = 1; }
        self.pending_count >= SETTLE_READINGS
    }

    #[allow(clippy::too_many_arguments)]
    pub fn decide(&mut self, game: Option<&str>, state: &str, chosen: &str, loaded: &str,
                  gpu: Option<(i64, i64, i64)>, ram_free: Option<u64>, may_unload: bool, game_busy: Option<f64>) -> Action {
        let Some(game) = game else {
            self.pending = None; self.pending_count = 0;
            if self.restore_to.is_empty() && !self.auto_game { return Action::none(); }
            self.closed_count += 1;
            if self.closed_count < CLOSED_READINGS { return Action::none(); }
            self.closed_count = 0;
            if state == "game" && self.auto_game {
                self.auto_game = false; self.restore_to.clear();
                return Action::new("leave_game", chosen, "The game closed.".into());
            }
            if state == "on" && !self.restore_to.is_empty() && loaded != self.restore_to {
                let level = std::mem::take(&mut self.restore_to);
                return Action::new("restore", &level, "The game closed.".into());
            }
            self.restore_to.clear(); self.auto_game = false;
            return Action::none();
        };
        self.closed_count = 0;
        if state != "on" { return Action::none(); }
        if let Some(busy) = game_busy.filter(|b| *b >= HEAVY_BUSY) {
            let room_now = gpu.map(|(t, u, o)| room_mib(t, u, o));
            if loaded == "very_low" && room_now.map_or(true, |r| mode_vram("very_low") as i64 <= r) {
                self.pending = None; self.pending_count = 0;
                return Action::none();
            }
            if small_fits(room_now) {
                if !self.settled(("lower", "very_low")) { return Action::none(); }
                self.pending = None;
                if self.restore_to.is_empty() { self.restore_to = chosen.into(); }
                return Action::new("lower", "very_low", format!("{game} is keeping the graphics card {}% busy, so I'm switching to Very low: it stays out of the way until you ask something.", busy.round() as i64));
            }
            if !may_unload || !self.settled(("busy", "")) { return Action::none(); }
            self.pending = None;
            return Action::new("game", "", format!("{game} is keeping the graphics card {}% busy, so I'm stepping aside to keep it smooth.", busy.round() as i64));
        }
        let Some((total, used, ours)) = gpu else {
            if !may_unload || !self.settled(("game", "")) { return Action::none(); }
            self.pending = None;
            return Action::new("game", "", format!("{game} is running, and the video memory could not be read."));
        };
        let room = room_mib(total, used, ours);
        let low_ram = ram_free.is_some_and(|r| r < RAM_FLOOR_BYTES);
        let ceiling = if ORDER.contains(&loaded) { loaded } else { chosen };
        let level = if low_ram { None } else { fitting_level(ceiling, room) };
        if level == Some(ceiling) || (level.is_some() && level.unwrap() == ceiling) {
            self.pending = None; self.pending_count = 0;
            return Action::none();
        }
        let Some(level) = level else {
            if !may_unload || !self.settled(("game", "")) { return Action::none(); }
            self.pending = None;
            let why = if low_ram { "system memory is nearly full".to_string() } else { format!("only about {} MB of video memory is left", crate::fmt::thousands(room)) };
            return Action::new("game", "", format!("{game} is running and {why}."));
        };
        if !self.settled(("lower", level)) { return Action::none(); }
        self.pending = None;
        if self.restore_to.is_empty() { self.restore_to = chosen.into(); }
        Action::new("lower", level, format!("{game} is using the graphics card. About {} MB is left, so {} fits and {} does not.",
            crate::fmt::thousands(room), label(level), label(ceiling)))
    }
}
