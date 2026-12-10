//! Fit the AI beside a running game, by how much memory the game leaves.

use crate::intelligence::{get_mode, model_ready, MODES};

pub const ORDER: [&str; 5] = ["expert", "high", "medium", "low", "very_low"];
pub const SETTLE_READINGS: u32 = 3;
pub const CLOSED_READINGS: u32 = 5;
pub const RAM_FLOOR_BYTES: u64 = 1024 * 1024 * 1024;
pub const HEAVY_BUSY: f64 = 85.0;

/// Memory mode needs a PC with at least this much RAM (it was designed on 64 GB).
pub const RAM_MODE_MIN_TOTAL: u64 = 48 * 1024 * 1024 * 1024;
/// Left free for the game after the model is in, so a game that grows doesn't run out.
const RAM_HEADROOM_MIB: u64 = 6144;
const MIB: u64 = 1024 * 1024;

/// About how much system memory each level takes when it runs there, at its own context,
/// rounded up from what was measured on 2026-12-07 (Expert 20.7 GB, the 9B 5.7 GB at 4K).
pub fn ram_need_mib(level: &str) -> u64 {
    match level { "expert" => 24576, "high" => 12288, "medium" => 10240, "low" => 8192, _ => 4096 }
}

/// The chosen level can run on the graphics card beside the game: it fits in the room the game
/// leaves and the game isn't keeping the card heavily busy. Unknown room counts as not fitting.
pub fn card_fits(chosen: &str, room: Option<i64>, game_busy: Option<f64>) -> bool {
    if game_busy.is_some_and(|b| b >= HEAVY_BUSY) { return false; }
    room.is_some_and(|r| mode_vram(chosen) as i64 <= r)
}

/// The best level, from the chosen one down, that fits in free system memory with room left for the game.
pub fn ram_level(chosen: &str, free_bytes: u64) -> Option<&'static str> {
    let free = free_bytes / MIB;
    let start = ORDER.iter().position(|l| *l == chosen).unwrap_or(3);
    ORDER[start..].iter().copied().find(|l| ram_need_mib(l) + RAM_HEADROOM_MIB <= free)
}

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
    /// The model was moved into system memory for a game; it goes back to the card when the game closes.
    pub in_ram: bool,
}

impl GameBudget {
    /// Memory mode, checked before the graphics-card rules. None: not decided here, use `decide`.
    /// ram_free counts the memory our own model will give back when it moves (ours_ram).
    pub fn decide_ram(&mut self, game: Option<&str>, state: &str, chosen: &str, loaded: &str, ram_free: Option<u64>, ours_ram: u64, card_fits: bool) -> Option<Action> {
        let Some(game) = game else {
            if !self.in_ram { return None; }
            self.closed_count += 1;
            if self.closed_count < CLOSED_READINGS { return Some(Action::none()); }
            self.closed_count = 0;
            self.in_ram = false;
            let back = if self.restore_to.is_empty() { chosen.to_string() } else { std::mem::take(&mut self.restore_to) };
            return Some(Action::new("from_ram", &back, "The game closed.".into()));
        };
        self.closed_count = 0;
        if state != "on" { return None; }
        let free = ram_free?;
        if self.in_ram {
            if free >= RAM_FLOOR_BYTES { self.pending = None; self.pending_count = 0; return Some(Action::none()); }
            // The game wants more memory: step down one level, or step aside.
            let below = ORDER.iter().position(|l| *l == loaded).and_then(|i| ORDER.get(i + 1)).copied();
            let key = below.unwrap_or("");
            if !self.settled(("ram_low", key)) { return Some(Action::none()); }
            self.pending = None;
            return Some(match below {
                Some(l) => Action::new("to_ram", l, format!("{game} needs more system memory, so I'm moving down to {}.", label(l))),
                None => { self.in_ram = false; Action::new("game", "", format!("{game} is using nearly all the system memory.")) }
            });
        }
        // The card comes first: memory mode is only for a game that leaves the model too little
        // room or keeps the card too busy (the user, 2026-12-10). The card rules handle the rest.
        if card_fits { self.pending = None; self.pending_count = 0; return None; }
        let level = ram_level(chosen, free + ours_ram)?;
        if !self.settled(("to_ram", level)) { return Some(Action::none()); }
        self.pending = None;
        self.in_ram = true;
        if self.restore_to.is_empty() { self.restore_to = chosen.into(); }
        let why = if level == chosen { format!("{game} is running, so {} moves into system memory and the graphics card is all the game's.", label(level)) }
            else { format!("{game} is running. {} doesn't fit in the free system memory, so {} runs there instead and the graphics card is all the game's.", label(chosen), label(level)) };
        Some(Action::new("to_ram", level, why))
    }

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

/// Video memory other programs must leave free before Expert is borrowed for one question.
/// Expert fills the card on purpose; with less room it spills more into system memory and slows down.
pub const BORROW_CARD_MIB: i64 = 8000;
/// Free system memory needed to borrow Expert: on the card it keeps about 13 GB in system memory.
pub const BORROW_RAM_BYTES: u64 = 16 * 1024 * 1024 * 1024;

/// What decides whether an electronics question may borrow Expert.
#[derive(Clone, Debug, Default)]
pub struct BorrowCheck {
    pub setting_on: bool,
    pub ai_on: bool,
    pub power_busy: bool,
    pub game: bool,
    pub in_ram: bool,
    /// The level is already lowered for a game and waits to be put back.
    pub restore_pending: bool,
    pub voice_on_card: bool,
    pub expert_installed: bool,
    /// Room on the card, not counting our own model.
    pub card_room_mib: Option<i64>,
    pub ram_free: Option<u64>,
}

/// Why Expert can't be borrowed now, or None when it can. The card has to be free: no game,
/// not in memory mode, no natural voice sharing the card, and the memory to spare.
pub fn borrow_blocker(c: &BorrowCheck) -> Option<&'static str> {
    if !c.setting_on { return Some("the setting is off"); }
    if !c.ai_on || c.power_busy { return Some("the AI isn't simply on"); }
    if c.game || c.in_ram || c.restore_pending { return Some("a game is using the graphics card"); }
    if c.voice_on_card { return Some("a natural voice shares the graphics card"); }
    if !c.expert_installed { return Some("Expert's model isn't downloaded"); }
    if c.card_room_mib.is_some_and(|r| r < BORROW_CARD_MIB) { return Some("other programs are using the graphics card"); }
    if c.ram_free.is_some_and(|r| r < BORROW_RAM_BYTES) { return Some("system memory is too full"); }
    None
}

#[cfg(test)]
mod borrow_expert {
    use super::*;
    const GB: u64 = 1024 * 1024 * 1024;

    fn free_pc() -> BorrowCheck {
        BorrowCheck { setting_on: true, ai_on: true, expert_installed: true, card_room_mib: Some(11500), ram_free: Some(40 * GB), ..Default::default() }
    }

    #[test]
    fn borrows_only_when_the_card_is_free() {
        assert_eq!(borrow_blocker(&free_pc()), None);
        // Unknown readings don't block: the status reader may not have run yet.
        assert_eq!(borrow_blocker(&BorrowCheck { card_room_mib: None, ram_free: None, ..free_pc() }), None);
        let blocked = [
            BorrowCheck { setting_on: false, ..free_pc() },
            BorrowCheck { ai_on: false, ..free_pc() },
            BorrowCheck { power_busy: true, ..free_pc() },
            BorrowCheck { game: true, ..free_pc() },
            BorrowCheck { in_ram: true, ..free_pc() },
            BorrowCheck { restore_pending: true, ..free_pc() },
            BorrowCheck { voice_on_card: true, ..free_pc() },
            BorrowCheck { expert_installed: false, ..free_pc() },
            BorrowCheck { card_room_mib: Some(6000), ..free_pc() },
            BorrowCheck { ram_free: Some(12 * GB), ..free_pc() },
        ];
        for c in &blocked { assert!(borrow_blocker(c).is_some(), "{c:?}"); }
    }
}

#[cfg(test)]
mod memory_mode {
    use super::*;
    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn the_card_comes_first() {
        let low = mode_vram("low") as i64;
        assert!(card_fits("low", Some(low + 500), Some(40.0)), "room to spare and a calm card: stay on the card");
        assert!(!card_fits("low", Some(low - 500), Some(40.0)), "the game leaves too little room");
        assert!(!card_fits("low", Some(low + 500), Some(95.0)), "the game keeps the card heavily busy");
        assert!(!card_fits("low", None, None), "video memory unknown");
        // While the card fits, memory mode stays out of it and the card rules decide.
        let mut b = GameBudget::default();
        for _ in 0..5 { assert!(b.decide_ram(Some("Game"), "on", "low", "low", Some(40 * GB), 0, true).is_none()); }
        assert!(!b.in_ram);
    }

    #[test]
    fn picks_the_level_that_fits() {
        assert_eq!(ram_level("expert", 40 * GB), Some("expert"));
        assert_eq!(ram_level("expert", 20 * GB), Some("high"), "Expert needs about 24 GB plus room for the game");
        assert_eq!(ram_level("low", 40 * GB), Some("low"), "never above the chosen level");
        assert_eq!(ram_level("very_low", 11 * GB), Some("very_low"));
        assert_eq!(ram_level("low", 9 * GB), None, "too little: the graphics-card rules decide");
    }

    #[test]
    fn moves_in_and_back_out() {
        let mut b = GameBudget::default();
        let step = |b: &mut GameBudget, game: Option<&str>, free: u64| b.decide_ram(game, "on", "expert", "expert", Some(free), 0, false);
        // No game, nothing in memory: not decided here.
        assert!(step(&mut b, None, 50 * GB).is_none());
        // A game: three steady readings, then Expert moves into memory.
        assert_eq!(step(&mut b, Some("Game"), 40 * GB).unwrap().kind, "none");
        assert_eq!(step(&mut b, Some("Game"), 40 * GB).unwrap().kind, "none");
        let a = step(&mut b, Some("Game"), 40 * GB).unwrap();
        assert_eq!((a.kind, a.level.as_str()), ("to_ram", "expert"));
        assert!(b.in_ram);
        // While it plays with memory to spare, nothing changes.
        assert_eq!(step(&mut b, Some("Game"), 10 * GB).unwrap().kind, "none");
        // The game closes: after five readings it goes back to the card.
        for _ in 0..4 { assert_eq!(step(&mut b, None, 40 * GB).unwrap().kind, "none"); }
        let a = step(&mut b, None, 40 * GB).unwrap();
        assert_eq!((a.kind, a.level.as_str()), ("from_ram", "expert"));
        assert!(!b.in_ram);
        assert!(step(&mut b, None, 40 * GB).is_none());
    }

    #[test]
    fn counts_the_memory_our_model_gives_back() {
        let mut b = GameBudget::default();
        // Expert on the card keeps about 13 GB of system memory; moving it frees that first.
        for _ in 0..2 { b.decide_ram(Some("Game"), "on", "expert", "expert", Some(18 * GB), 13 * GB, false); }
        let a = b.decide_ram(Some("Game"), "on", "expert", "expert", Some(18 * GB), 13 * GB, false).unwrap();
        assert_eq!((a.kind, a.level.as_str()), ("to_ram", "expert"));
    }

    #[test]
    fn steps_down_when_the_game_needs_memory() {
        let mut b = GameBudget { in_ram: true, ..Default::default() };
        let low = GB / 2;
        for _ in 0..2 { assert_eq!(b.decide_ram(Some("Game"), "on", "expert", "expert", Some(low), 0, false).unwrap().kind, "none"); }
        let a = b.decide_ram(Some("Game"), "on", "expert", "expert", Some(low), 0, false).unwrap();
        assert_eq!((a.kind, a.level.as_str()), ("to_ram", "high"));
        let mut b = GameBudget { in_ram: true, ..Default::default() };
        for _ in 0..2 { b.decide_ram(Some("Game"), "on", "very_low", "very_low", Some(low), 0, false); }
        assert_eq!(b.decide_ram(Some("Game"), "on", "very_low", "very_low", Some(low), 0, false).unwrap().kind, "game");
        assert!(!b.in_ram);
    }
}
