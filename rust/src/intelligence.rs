//! How hard the assistant thinks, and the video-memory budget behind each level.

use once_cell::sync::Lazy;
use parking_lot::RwLock;
use std::collections::HashSet;

pub const MAIN_MODEL: &str = "qwen3.5:9b";
pub const VERY_LOW_MODEL: &str = "qwen3.5:2b";
/// The better game-mode model, used when the game leaves room for it.
pub const GAME_MODEL: &str = "qwen3.5:4b";
pub const GAME_CONTEXT: u32 = 4096;
const GAME_4B_MIB: u32 = 4300;
pub const WRITING_MODEL: &str = "gemma4:12b";
/// Expert: a 35B mixture-of-experts model that thinks with about 3B at a time. Its shared
/// layers fill the card and its experts sit in system memory, so it splits by design.
pub const EXPERT_MODEL: &str = "qwen3.6:35b";
pub const EXPERT_CONTEXT: u32 = 16384;
/// Expert takes the whole card (Ollama fills it, then uses system memory).
const EXPERT_MIB: u32 = 11500;
/// The heretic build of MAIN_MODEL (refusals removed), packaged with the official qwen3.5 renderer and parser.
pub const UNCENSORED_MODEL: &str = "qwen3.5-heretic:9b";
/// Each model BabySitter uses, and its heretic build (refusals removed), packaged in Ollama
/// with the official model's renderer and parser so thinking and tools behave the same.
pub const UNCENSORED: &[(&str, &str)] = &[
    ("qwen3.5:9b", UNCENSORED_MODEL),
    ("qwen3.5:4b", "qwen3.5-heretic:4b"),
    ("qwen3.5:2b", "qwen3.5-heretic:2b"),
    ("gemma4:12b", "gemma4-heretic:12b"),
    ("qwen3.6:35b", "qwen3.6-heretic:35b"),
];

/// Models that are meant to run partly in system memory (Ollama places them itself).
pub fn splits_by_design(model: &str) -> bool { official_for(model) == EXPERT_MODEL }

/// The heretic build of an official model, if there is one.
pub fn uncensored_for(model: &str) -> Option<&'static str> { UNCENSORED.iter().find(|(o, _)| *o == model).map(|(_, h)| *h) }
/// The official model behind a heretic build (or the model itself).
pub fn official_for(model: &str) -> &str { UNCENSORED.iter().find(|(_, h)| *h == model).map(|(o, _)| *o).unwrap_or(model) }
pub const MIN_OLLAMA_VERSION: (u32, u32, u32) = (0, 35, 0);
pub const BENCHMARK_ONLY: &[&str] = &["bonsai-2:27b"];
pub const CONTEXT_STOPS: &[u32] = &[4096, 6144, 8192, 12288, 16384];

// ---- vram.py ----
pub const RTX_4070_TOTAL_MIB: u32 = 12282;
const QWEN9_LAYERS: u64 = 36;
const QWEN9_KV_HEADS: u64 = 8;
const QWEN9_HEAD_DIM: u64 = 128;
const QWEN9_HIDDEN: u64 = 4096;
const Q4_WEIGHT_MIB: u32 = 5734;
const RUNTIME_OVERHEAD_MIB: u32 = 717;
pub const LOW_CONTEXT: u32 = 8192;
pub const LOW_BATCH: u32 = 256;
const LOW_CACHE: &str = "q8_0";
const LOW_FLOOR_MIB: u32 = 4096;
const LOW_CEILING_MIB: u32 = 7168;
const VERY_LOW_MIB: u32 = 2400;

fn cache_scale(cache: &str) -> f64 {
    match cache { "fp16" => 1.0, "q4_0" => 0.28, _ => 0.53 }
}

pub fn kv_mib(num_ctx: u32, cache: &str) -> u32 {
    let bytes = 2 * QWEN9_LAYERS * QWEN9_KV_HEADS * QWEN9_HEAD_DIM * num_ctx as u64 * 2;
    ((bytes as f64 * cache_scale(cache) / (1024.0 * 1024.0)) as u32).max(1)
}

pub fn scratch_mib(num_batch: u32) -> u32 {
    let slab = num_batch as u64 * QWEN9_HIDDEN * QWEN9_LAYERS * 2;
    (slab / (1024 * 1024)) as u32 + 256
}

pub fn low_estimate_mib() -> u32 { Q4_WEIGHT_MIB + kv_mib(LOW_CONTEXT, LOW_CACHE) + RUNTIME_OVERHEAD_MIB }
fn smaller_context_mib() -> u32 { Q4_WEIGHT_MIB + kv_mib(2048, LOW_CACHE) + RUNTIME_OVERHEAD_MIB }

pub fn need_mib(model: &str, num_ctx: u32) -> u32 {
    let name = model.to_lowercase();
    if splits_by_design(model) { return EXPERT_MIB; }
    if [":2b", ":1.7b", ":1b", ":0.8b"].iter().any(|s| name.ends_with(s)) { return VERY_LOW_MIB; }
    if name.ends_with(":4b") { return GAME_4B_MIB; }
    if name.contains("gemma") { return if num_ctx > 8192 { 11000 } else { 9500 }; }
    if name.contains("vl") { return 9000; }
    if num_ctx <= LOW_CONTEXT { return low_estimate_mib().max(LOW_FLOOR_MIB).min(LOW_CEILING_MIB); }
    if num_ctx >= 16384 { return 9000; }
    7500
}

pub fn fits_low_band(used: u32) -> bool { (LOW_FLOOR_MIB..=LOW_CEILING_MIB).contains(&used) }

pub fn floor_note() -> String {
    let saved = low_estimate_mib().saturating_sub(smaller_context_mib());
    format!("Cutting the context from 8,192 to 2,048 would save about {saved} MB and would clip a screenshot, a tool reply, or a long repair answer. Low stays at 8,192.")
}

pub fn low_load_note(name: &str, vram_bytes: u64, num_ctx: u32) -> Option<String> {
    if num_ctx > LOW_CONTEXT || !name.to_lowercase().contains("qwen") { return None; }
    if vram_bytes < 100 * 1024 * 1024 { return None; }
    let used = (vram_bytes / (1024 * 1024)) as u32;
    let shown = format!("{:.1}", used as f64 / 1024.0);
    if used > LOW_CEILING_MIB {
        return Some(format!("Needs you: Low is using about {shown} GB, past 7 GB. The Q4 voice model is about 5.6 GB before the cache. BabySitter does not move layers into system memory, because that makes replies slow."));
    }
    if fits_low_band(used) {
        return Some(format!("Low is using about {shown} GB of video memory. The Q4 file is about 5.6 GB, and the rest is the cache and CUDA."));
    }
    Some(format!("Low is using about {shown} GB of video memory."))
}

pub fn room_for_model(free_mib: Option<i64>, model: &str, num_ctx: u32) -> Option<String> {
    // In memory mode the card isn't used; game mode checked the system memory before choosing.
    if splits_by_design(model) || crate::ollama::memory_only() { return None; }
    let free = free_mib?;
    let need = need_mib(model, num_ctx) as i64;
    if free < need {
        return Some(format!(
            "Needs you: not enough video memory. About {} MB is free, and {model} needs about {} MB.",
            crate::fmt::thousands(free), crate::fmt::thousands(need)
        ));
    }
    None
}

// ---- modes ----
#[derive(Clone, Debug, serde::Serialize)]
pub struct Mode {
    pub id: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub model: &'static str,
    pub num_ctx: u32,
    pub num_batch: u32,
    pub vram_mib: u32,
    pub image_edge: u32,
}

pub static MODES: Lazy<Vec<Mode>> = Lazy::new(|| vec![
    Mode { id: "very_low", label: "Very low",
        summary: "For playing demanding games. Uses qwen3.5:4b, about 4.3 GB, when the game leaves room for it (it follows commands and tools much more reliably), and qwen3.5:2b, about 2.4 GB, when the game needs nearly all the card. Commands like timers and reminders don't need the AI at all. Game mode drops to it by itself when a game needs the card, unless the AI runs from system memory during games (Settings, Games), which keeps your own level.",
        model: VERY_LOW_MODEL, num_ctx: GAME_CONTEXT, num_batch: LOW_BATCH, vram_mib: need_mib(VERY_LOW_MODEL, GAME_CONTEXT), image_edge: 672 },
    Mode { id: "low", label: "Low",
        summary: "The default, and the best for everyday talking: the quickest to answer. For hard electronics, code or reasoning questions, Medium and Expert were more accurate in tests on this PC. Uses qwen3.5:9b for voice, tools, and pictures, with room for 8,192 tokens so a screenshot, a repair log, or a long question still fits, counting the cache.",
        model: MAIN_MODEL, num_ctx: LOW_CONTEXT, num_batch: LOW_BATCH, vram_mib: need_mib(MAIN_MODEL, LOW_CONTEXT), image_edge: 896 },
    Mode { id: "medium", label: "Medium",
        summary: "About 8 to 10 GB of video memory. Uses gemma4:12b, the stronger reasoner, for longer writing, code, and hard repair or electronics questions. Electronics, PCB and repair questions are thought through before answering, in every mode; say \"think it through\" to have any other question reasoned out too. Both take longer. It takes longer to load and to start answering than Low.",
        model: WRITING_MODEL, num_ctx: 8192, num_batch: 512, vram_mib: need_mib(WRITING_MODEL, 8192), image_edge: 1280 },
    Mode { id: "high", label: "High",
        summary: "The writing model with a longer memory. It loads only when the card has room. A cloud brain is not used unless you turn it on, and it still asks first.",
        model: WRITING_MODEL, num_ctx: 16384, num_batch: 512, vram_mib: need_mib(WRITING_MODEL, 16384), image_edge: 1280 },
    Mode { id: "expert", label: "Expert",
        summary: "For the hardest questions: complex repairs, circuit design, long code. Uses qwen3.6:35b, the strongest model this PC can run. It scored best in the accuracy and PCB tests on this PC. It fills the graphics card and about 13 GB of system memory, takes about 20 seconds to load, and answers a little slower than Medium. It thinks technical questions through first, which takes longer. During games it can run from system memory (Settings, Games): much slower, but just as smart.",
        model: EXPERT_MODEL, num_ctx: EXPERT_CONTEXT, num_batch: 512, vram_mib: EXPERT_MIB, image_edge: 1280 },
]);

pub fn is_mode(id: &str) -> bool { MODES.iter().any(|m| m.id == id) }

fn base_mode(id: &str) -> Mode {
    MODES.iter().find(|m| m.id == id).cloned().unwrap_or_else(|| MODES[2].clone())
}

static CONTEXT: RwLock<u32> = RwLock::new(0);
static INSTALLED: Lazy<RwLock<HashSet<String>>> = Lazy::new(|| RwLock::new(HashSet::new()));

pub fn mark_installed(names: &[String]) {
    *INSTALLED.write() = names.iter().map(|n| n.to_lowercase()).collect();
}
pub fn add_installed(model: &str) { INSTALLED.write().insert(model.to_lowercase()); }
pub fn model_ready(model: &str) -> bool {
    let wanted = model.to_lowercase();
    let names = INSTALLED.read();
    names.contains(&wanted) || (!wanted.contains(':') && names.contains(&format!("{wanted}:latest")))
}

pub fn level_for_context(tokens: u32) -> &'static str {
    if tokens <= base_mode("low").num_ctx { "low" } else if tokens <= base_mode("medium").num_ctx { "medium" } else { "high" }
}

pub fn set_context(tokens: u32) -> u32 {
    let v = if CONTEXT_STOPS.contains(&tokens) { tokens } else { 0 };
    *CONTEXT.write() = v;
    v
}

static GAME_PICK: RwLock<&'static str> = RwLock::new(VERY_LOW_MODEL);
static UNCENSORED_ON: RwLock<bool> = RwLock::new(false);

/// Every mode uses its model's heretic build while this is on and the build is installed.
pub fn set_uncensored(on: bool) { *UNCENSORED_ON.write() = on; }
pub fn uncensored_on() -> bool { *UNCENSORED_ON.read() }

/// The model to load in place of `model`: its heretic build when that is on and installed
/// (or before the installed list is known). With it off, the official model, unless only the
/// heretic build is installed (Expert on this PC): then that, rather than an error.
pub fn chosen_model(model: &'static str) -> &'static str {
    let known = !INSTALLED.read().is_empty();
    let heretic = uncensored_for(model);
    if !uncensored_on() {
        if known && !model_ready(model) {
            if let Some(h) = heretic.filter(|h| model_ready(h)) { return h; }
        }
        return model;
    }
    match heretic { Some(h) if !known || model_ready(h) => h, _ => model }
}

/// Choose the game-mode model for the room the game leaves: the 4B when it is
/// installed and fits with half a gigabyte to spare, otherwise the 2B.
pub fn pick_game_model(room_mib: Option<i64>) -> &'static str {
    let roomy = room_mib.is_some_and(|r| need_mib(GAME_MODEL, GAME_CONTEXT) as i64 + 512 <= r);
    let m = if model_ready(GAME_MODEL) && roomy { GAME_MODEL } else { VERY_LOW_MODEL };
    *GAME_PICK.write() = m;
    m
}

pub fn get_mode(id: &str) -> Mode {
    let mut base = base_mode(id);
    if base.id == "very_low" {
        base.model = *GAME_PICK.read();
        base.vram_mib = need_mib(base.model, base.num_ctx);
    }
    base.model = chosen_model(base.model);
    let tokens = *CONTEXT.read();
    if tokens != 0 && level_for_context(tokens) == base.id && tokens != base.num_ctx {
        base.num_ctx = tokens;
        base.vram_mib = need_mib(base.model, tokens);
    }
    base
}

pub fn batch_for(model: &str, num_ctx: u32) -> u32 {
    let model = official_for(model);
    MODES.iter().find(|m| m.model == model && m.num_ctx == num_ctx).map(|m| m.num_batch).unwrap_or(512)
}

pub fn model_choice() -> String {
    format!("Low stays on qwen3.5:9b: the best tool use, instructions, and screenshot reading that fits beside the voice. Game mode uses qwen3.5:4b when the game leaves room, and qwen3.5:2b when it doesn't. gemma4:12b is for longer writing, code, and hard technical questions, and only when the card is free. Expert uses qwen3.6:35b, split between the card and system memory, for the hardest questions. Only one model is loaded. {}", floor_note())
}

#[cfg(test)]
mod uncensored_tests {
    #[test]
    fn every_mode_swaps_only_when_on_and_installed() {
        use super::*;
        let all: Vec<String> = UNCENSORED.iter().flat_map(|(o, h)| [o.to_string(), h.to_string()]).collect();
        mark_installed(&all);
        set_uncensored(false);
        assert_eq!(get_mode("low").model, MAIN_MODEL);
        assert_eq!(get_mode("medium").model, WRITING_MODEL);
        set_uncensored(true);
        assert_eq!(get_mode("low").model, UNCENSORED_MODEL);
        assert_eq!(get_mode("medium").model, "gemma4-heretic:12b");
        assert_eq!(get_mode("high").model, "gemma4-heretic:12b");
        assert_eq!(get_mode("expert").model, "qwen3.6-heretic:35b");
        assert!(splits_by_design("qwen3.6-heretic:35b") && splits_by_design(EXPERT_MODEL) && !splits_by_design(WRITING_MODEL));
        assert!(room_for_model(Some(2_000), "qwen3.6-heretic:35b", EXPERT_CONTEXT).is_none());
        pick_game_model(Some(20_000));
        assert_eq!(get_mode("very_low").model, "qwen3.5-heretic:4b");
        pick_game_model(Some(3_000));
        assert_eq!(get_mode("very_low").model, "qwen3.5-heretic:2b");
        assert_eq!(batch_for(UNCENSORED_MODEL, LOW_CONTEXT), LOW_BATCH);
        assert_eq!(get_mode("very_low").vram_mib, need_mib(VERY_LOW_MODEL, GAME_CONTEXT));
        // A heretic build that isn't installed leaves that mode on the official model.
        mark_installed(&["qwen3.5:9b".into(), "gemma4:12b".into(), "gemma4-heretic:12b".into()]);
        assert_eq!(get_mode("low").model, MAIN_MODEL);
        assert_eq!(get_mode("medium").model, "gemma4-heretic:12b");
        set_uncensored(false);
        // This PC (2026-12-09): uncensored off, but Expert only exists as its heretic build. The
        // other levels use the official models; Expert uses the heretic build rather than fail.
        mark_installed(&["qwen3.5:9b".into(), "qwen3.5-heretic:9b".into(), "gemma4:12b".into(), "gemma4-heretic:12b".into(), "qwen3.6-heretic:35b".into()]);
        assert_eq!(get_mode("low").model, MAIN_MODEL);
        assert_eq!(get_mode("medium").model, WRITING_MODEL);
        assert_eq!(get_mode("expert").model, "qwen3.6-heretic:35b");
    }
}
