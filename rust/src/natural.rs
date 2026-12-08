//! Natural voices: real narrators and your own recording, through the Chatterbox helper
//! (clone_voice.py). The helper runs in its own Python (data folder\voiceclone\venv), because
//! Chatterbox needs its own torch. It starts the first time a natural voice speaks, stays
//! loaded while the AI is on, and is closed when the AI turns off or game mode starts, so its
//! video memory goes back. One JSON line each way over its standard input and output.

use base64::Engine as _;
use parking_lot::Mutex;
use sha2::Digest;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

const START_SECONDS: u64 = 180;
const SENTENCE_SECONDS: u64 = 90;
const WORKER: &str = include_str!("../../src/babysitter/voiceclone_worker.py");

struct Worker {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    next: u64,
}

static WORKER_PROC: Mutex<Option<Worker>> = Mutex::new(None);
static FALLBACK_NOTE: Mutex<String> = Mutex::new(String::new());

fn root() -> PathBuf { crate::packs::models_root() }

pub fn env_python() -> PathBuf { root().join("voiceclone").join("venv").join("Scripts").join("python.exe") }

pub fn environment_ready() -> bool { env_python().is_file() }

pub fn needs_mib() -> u64 { crate::catalog::CATALOG.chatterbox.needs_mib }

/// The narrator's clip file (models\narrators\<id>.wav or .flac).
pub fn narrator_clip(id: &str) -> Option<PathBuf> {
    let n = crate::catalog::narrator(id)?;
    let ext = if n.source == "lj" { "wav" } else { "flac" };
    Some(root().join("models").join("narrators").join(format!("{}.{ext}", n.id)))
}

pub fn own_clip() -> PathBuf { root().join("models").join("own-voice").join("voice.wav") }
pub fn own_record() -> PathBuf { root().join("models").join("own-voice").join("own-voice.json") }

pub fn own_ready() -> bool {
    own_clip().is_file() && crate::paths::read_json_dict(&own_record()).get("sha256").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false)
}

fn has_clip(id: &str) -> bool {
    if id == crate::catalog::CATALOG.own.id {
        return own_ready();
    }
    narrator_clip(id).map(|p| p.is_file()).unwrap_or(false)
}

fn sha_hex(data: &[u8]) -> String { sha2::Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect() }

/// The clip after its hash check: a narrator's pinned hash, or the one saved with your recording.
fn checked_clip(id: &str) -> Result<PathBuf, String> {
    if id == crate::catalog::CATALOG.own.id {
        let expected = crate::paths::read_json_dict(&own_record()).get("sha256").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let data = std::fs::read(own_clip()).map_err(|_| "Your voice is not recorded yet. Record it on the Voice page.".to_string())?;
        if expected.is_empty() || sha_hex(&data) != expected {
            return Err("Your voice recording was changed since you made it, so it was not used. Record it again.".into());
        }
        return Ok(own_clip());
    }
    let n = crate::catalog::narrator(id).ok_or("That natural voice is not known.")?;
    let path = narrator_clip(id).unwrap();
    let data = std::fs::read(&path).map_err(|_| format!("{} is not downloaded yet.", n.name))?;
    if sha_hex(&data) != n.sha256 {
        return Err(format!("{}'s clip was changed, so it was not used. Download it again.", n.name));
    }
    Ok(path)
}

/// The helper, the Chatterbox pack and this voice's clip are all on this PC.
pub fn ready(id: &str) -> bool { environment_ready() && crate::packs::ready("chatterbox") && has_clip(id) }

pub fn running() -> bool {
    let mut g = WORKER_PROC.lock();
    match g.as_mut() {
        Some(w) => matches!(w.child.try_wait(), Ok(None)),
        None => false,
    }
}

/// The helper script, written beside its Python (it is part of this app, not downloaded).
fn worker_script() -> Result<PathBuf, String> {
    let path = crate::paths::data_dir().join("voiceclone").join("voiceclone_worker.py");
    if std::fs::read_to_string(&path).ok().as_deref() != Some(WORKER) {
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&path, WORKER).map_err(|e| e.to_string())?;
    }
    Ok(path)
}

fn read_line(w: &mut Worker, seconds: u64) -> Result<String, String> {
    match w.lines.recv_timeout(Duration::from_secs(seconds)) {
        Ok(l) => Ok(l),
        Err(RecvTimeoutError::Timeout) => Err(format!("The natural voice stopped answering for {seconds} seconds, so it was closed. Kokoro speaks instead.")),
        Err(RecvTimeoutError::Disconnected) => Ok(String::new()),
    }
}

fn start() -> Result<(), String> {
    // One start at a time. The warm-up when the AI turns on takes about 20 seconds; a reply in that
    // time used to start a second helper, and the first one went on holding its video memory.
    static STARTING: Mutex<()> = Mutex::new(());
    let _one = STARTING.lock();
    if running() {
        return Ok(());
    }
    let model_dir = crate::packs::verify("chatterbox")?;
    let script = worker_script()?;
    let log_path = crate::paths::data_dir().join("logs").join("natural-voice.log");
    let _ = std::fs::create_dir_all(log_path.parent().unwrap());
    let log = std::fs::OpenOptions::new().create(true).append(true).open(&log_path).map_err(|e| e.to_string())?;
    // -I: isolated, so nothing beside the script stands in for Python's own modules.
    let mut cmd = crate::platform::hidden(&env_python().to_string_lossy());
    cmd.args(["-I", &script.to_string_lossy(), &model_dir.to_string_lossy()])
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log));
    let mut child = crate::platform::spawn_hidden(&mut cmd).map_err(|e| format!("The natural voice could not start ({e})."))?;
    let stdin = child.stdin.take().ok_or("The natural voice could not start.")?;
    let stdout = child.stdout.take().ok_or("The natural voice could not start.")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("babysitter-natural-voice".into())
        .spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(l) = line else { break };
                if tx.send(l).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let mut w = Worker { child, stdin, lines: rx, next: 0 };
    let first = match read_line(&mut w, START_SECONDS) {
        Ok(l) => l,
        Err(e) => {
            let _ = w.child.kill();
            return Err(e);
        }
    };
    let hello: serde_json::Value = serde_json::from_str(&first).unwrap_or_else(|_| {
        serde_json::json!({"ready": false, "error": "The natural voice did not start. Its log is in the BabySitter logs folder."})
    });
    if hello["ready"].as_bool() != Some(true) {
        let _ = w.child.kill();
        return Err(hello["error"].as_str().unwrap_or("The natural voice did not start.").to_string());
    }
    crate::logsetup::info(format!("Natural voice helper started on {}", hello["device"].as_str().unwrap_or("?")));
    *WORKER_PROC.lock() = Some(w);
    Ok(())
}

/// Close the helper, so its video memory goes back to the card.
pub fn release() {
    if let Some(mut w) = WORKER_PROC.lock().take() {
        drop(w.stdin);
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Ok(Some(_)) = w.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = w.child.kill();
    }
}

fn kill() {
    if let Some(mut w) = WORKER_PROC.lock().take() {
        let _ = w.child.kill();
    }
}

/// How much feeling a sentence gets (Chatterbox's exaggeration, 0.5 is its default).
pub fn liveliness(text: &str) -> f64 {
    let s = text.trim_end();
    if s.ends_with('!') {
        0.62
    } else if s.ends_with('?') {
        0.55
    } else if s.split_whitespace().count() > 22 {
        0.45
    } else {
        0.5
    }
}

fn speak(text: &str, clip: &std::path::Path, exaggeration: f64) -> Result<(Vec<f32>, u32), String> {
    let mut g = WORKER_PROC.lock();
    let w = g.as_mut().ok_or("The natural voice is not running.")?;
    w.next += 1;
    let job = serde_json::json!({"id": w.next, "text": text, "voice": clip.to_string_lossy(), "exaggeration": exaggeration});
    if writeln!(w.stdin, "{job}").and_then(|_| w.stdin.flush()).is_err() {
        drop(g);
        kill();
        return Err("The natural voice stopped. Kokoro speaks instead.".into());
    }
    let line = match read_line(w, SENTENCE_SECONDS) {
        Ok(l) if !l.is_empty() => l,
        Ok(_) => {
            drop(g);
            release();
            return Err("The natural voice stopped. Kokoro speaks instead.".into());
        }
        Err(e) => {
            drop(g);
            kill();
            return Err(e);
        }
    };
    let reply: serde_json::Value = match serde_json::from_str(&line) {
        Ok(v) => v,
        Err(_) => {
            drop(g);
            kill();
            return Err("The natural voice sent a reply it could not read. Kokoro speaks instead.".into());
        }
    };
    if let Some(e) = reply.get("error").and_then(|e| e.as_str()) {
        return Err(format!("The natural voice could not say that ({}).", e.chars().take(120).collect::<String>()));
    }
    let raw = base64::engine::general_purpose::STANDARD.decode(reply["samples"].as_str().unwrap_or("")).map_err(|_| "The natural voice sent a reply it could not read.".to_string())?;
    let samples: Vec<f32> = raw.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    Ok((samples, reply["rate"].as_u64().unwrap_or(24000) as u32))
}

fn free_mib() -> Option<u64> {
    crate::gpu::read_gpu(false).ok().map(|g| (g.total_mib - g.used_mib).max(0) as u64)
}

/// One sentence in a narrator's voice (or yours).
pub fn render(id: &str, text: &str) -> Result<(Vec<f32>, u32), String> {
    if !ready(id) {
        if id == crate::catalog::CATALOG.own.id && environment_ready() {
            return Err("Your voice is not recorded yet. Record it on the Voice page.".into());
        }
        return Err("The natural voices are not set up yet. Set them up on the Voice and hearing section.".into());
    }
    if !running() {
        if let Some(free) = free_mib() {
            if free < needs_mib() {
                return Err(format!(
                    "The natural voice needs about {} GB of video memory and only {} MB is free, so Kokoro speaks instead.",
                    needs_mib() / 1000,
                    crate::fmt::thousands(free as i64)
                ));
            }
        }
        start()?;
    }
    speak(text, &checked_clip(id)?, liveliness(text))
}

/// Load the helper ahead of the first reply (about 20 seconds), with one unplayed word so the
/// card's first slow sentence happens here.
pub fn warm(id: &str) -> bool {
    if running() || !ready(id) {
        return running();
    }
    if free_mib().map(|f| f < needs_mib()).unwrap_or(false) {
        return false;
    }
    if start().is_err() {
        return false;
    }
    if let Ok(clip) = checked_clip(id) {
        let _ = speak("Okay.", &clip, 0.5);
    }
    true
}

/// A sentence for the screen about the last time Kokoro stood in. Empty after it is read.
pub fn fallback_note() -> String { std::mem::take(&mut *FALLBACK_NOTE.lock()) }
pub fn set_fallback_note(note: &str) { *FALLBACK_NOTE.lock() = note.to_string(); }

#[cfg(test)]
mod tests {
    #[test]
    fn liveliness_like_python() {
        assert_eq!(super::liveliness("Great!"), 0.62);
        assert_eq!(super::liveliness("Really? "), 0.55);
        assert_eq!(super::liveliness(&"word ".repeat(23)), 0.45);
        assert_eq!(super::liveliness("Okay."), 0.5);
    }

    #[test]
    fn narrator_clips_match_their_hashes() {
        let root = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("BabySitter");
        if !root.join("models/narrators").is_dir() {
            eprintln!("skipped: no narrator clips here");
            return;
        }
        std::env::set_var("BABYSITTER_MODELS_DIR", &root);
        for n in &crate::catalog::CATALOG.narrators {
            assert!(super::checked_clip(&n.id).is_ok(), "{} clip", n.id);
        }
    }
}

// ---- your own voice (ownvoice.py) ------------------------------------------------------

const MIN_SPEECH_SECONDS: f32 = 6.0;
const MAX_KEEP_SECONDS: f32 = 20.0;

/// Trim a take to the speech and judge it: Ok(trimmed) or Err(why not), as check_take.
pub fn check_take(samples: &[f32], rate: u32) -> Result<Vec<f32>, String> {
    if samples.is_empty() || samples.iter().fold(0f32, |m, v| m.max(v.abs())) < 1e-4 {
        return Err("The microphone sent silence. Pick the microphone you talk into in Settings, then try again.".into());
    }
    let clipped = samples.iter().filter(|v| v.abs() >= 0.99).count() as f64 / samples.len() as f64;
    if clipped > 0.005 {
        return Err("That was too loud and the sound broke up. Sit a little further from the microphone and try again.".into());
    }
    let size = ((rate as usize) * 20 / 1000).max(1);
    let rms: Vec<f64> = samples.chunks_exact(size).map(|f| (f.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / size as f64).sqrt()).collect();
    let loudest = percentile(&rms, 95.0);
    if loudest < 0.01 {
        return Err("That was too quiet to copy. Move closer to the microphone, or speak up a little, and try again.".into());
    }
    let limit = (0.004f64).max(loudest * 0.12);
    let speaking: Vec<usize> = rms.iter().enumerate().filter(|(_, r)| **r > limit).map(|(i, _)| i).collect();
    let speech_seconds = speaking.len() as f32 * size as f32 / rate as f32;
    if speech_seconds < MIN_SPEECH_SECONDS {
        return Err(format!(
            "I heard about {:.0} seconds of speech and need at least {:.0}. Read the whole passage, then try again.",
            speech_seconds, MIN_SPEECH_SECONDS
        ));
    }
    let pad = (0.15 * rate as f32) as usize;
    let start = (speaking[0] * size).saturating_sub(pad);
    let mut end = ((speaking[speaking.len() - 1] + 1) * size + pad).min(samples.len());
    end = end.min(start + (MAX_KEEP_SECONDS * rate as f32) as usize);
    Ok(samples[start..end].to_vec())
}

/// numpy's default (linear) percentile.
fn percentile(v: &[f64], q: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pos = (s.len() - 1) as f64 * q / 100.0;
    let (lo, hi) = (pos.floor() as usize, pos.ceil() as usize);
    s[lo] + (s[hi] - s[lo]) * (pos - lo as f64)
}

pub fn wav_bytes(samples: &[f32], rate: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    let data_len = (samples.len() * 2) as u32;
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// Keep a checked take. The caller has asked for consent first.
pub fn save_own(samples: &[f32], rate: u32) -> Result<String, String> {
    let trimmed = check_take(samples, rate)?;
    let data = wav_bytes(&trimmed, rate);
    let dir = crate::paths::data_dir().join("models").join("own-voice");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let part = dir.join("voice.part");
    std::fs::write(&part, &data).map_err(|e| e.to_string())?;
    std::fs::rename(&part, dir.join("voice.wav")).map_err(|e| e.to_string())?;
    let seconds = (trimmed.len() as f64 / rate as f64 * 10.0).round() / 10.0;
    let record = serde_json::json!({
        "sha256": sha_hex(&data),
        "seconds": seconds,
        "recorded_at": chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        "consent": "Recorded through the microphone after the consent question: the speaker's own voice, or a present speaker who agreed.",
    });
    std::fs::write(dir.join("own-voice.json"), serde_json::to_string_pretty(&record).unwrap() + "\n").map_err(|e| e.to_string())?;
    Ok(format!("Your voice is saved on this PC ({seconds:.0} seconds). Choose “{}” to use it.", crate::catalog::CATALOG.own.name))
}

pub fn delete_own() -> String {
    let dir = crate::paths::data_dir().join("models").join("own-voice");
    let mut removed = false;
    for f in ["voice.wav", "own-voice.json"] {
        if std::fs::remove_file(dir.join(f)).is_ok() {
            removed = true;
        }
    }
    if removed { "Your voice recording is deleted from this PC.".into() } else { "There was no voice recording to delete.".into() }
}

// ---- narrators (narrators.py) ------------------------------------------------------------

const LJ_ARCHIVE: &str = "https://data.keithito.com/data/speech/LJSpeech-1.1.tar.bz2";
const HIFI_ROWS: &str = "https://datasets-server.huggingface.co/rows?";

fn agent() -> ureq::Agent { ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).user_agent("BabySitter").build() }

/// LJ Speech: the clip is read from the start of the archive, so the 2.6 GB file is not downloaded.
fn lj_clip(member: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let resp = agent().get(LJ_ARCHIVE).call().map_err(|_| "The LJ Speech archive did not answer.".to_string())?;
    let mut archive = tar::Archive::new(bzip2::read::BzDecoder::new(resp.into_reader()));
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut e = entry.map_err(|e| e.to_string())?;
        if e.path().map(|p| p.to_string_lossy() == member).unwrap_or(false) {
            let mut data = Vec::new();
            e.by_ref().take(10_000_000).read_to_end(&mut data).map_err(|e| e.to_string())?;
            return Ok(data);
        }
    }
    Err("The LJ Speech clip was not found in the archive.".into())
}

/// Hi-Fi TTS: one row through Hugging Face's dataset viewer, then its audio.
fn hifi_clip(config: &str, row: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("dataset", "MikhailT/hifi-tts").append_pair("config", config).append_pair("split", "train")
        .append_pair("offset", &row.to_string()).append_pair("length", "1").finish();
    let mut last = String::new();
    for attempt in 0..4u64 {
        let got = (|| -> Result<Vec<u8>, String> {
            let v: serde_json::Value = agent().get(&format!("{HIFI_ROWS}{query}")).call().map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
            let src = v["rows"][0]["row"]["audio"][0]["src"].as_str().ok_or("no audio")?.to_string();
            if !src.starts_with("https://datasets-server.huggingface.co/") {
                return Err("unexpected address".into());
            }
            let mut data = Vec::new();
            agent().get(&src).call().map_err(|e| e.to_string())?.into_reader().take(5_000_000).read_to_end(&mut data).map_err(|e| e.to_string())?;
            Ok(data)
        })();
        match got {
            Ok(d) => return Ok(d),
            Err(e) => last = e,
        }
        std::thread::sleep(Duration::from_secs(4 + attempt * 6));
    }
    crate::logsetup::info(format!("Hi-Fi clip: {last}"));
    Err("Hugging Face's dataset viewer did not answer. Try again in a minute.".into())
}

/// Fetch one narrator's clip. The caller has asked first.
pub fn download_narrator(id: &str) -> Result<String, String> {
    let n = crate::catalog::narrator(id).ok_or("That narrator is not known.")?;
    let data = if n.source == "lj" { lj_clip(&n.member)? } else { hifi_clip(&n.config, n.row)? };
    if sha_hex(&data) != n.sha256 {
        return Err(format!("{}'s clip did not match the one this release expects. Nothing was kept.", n.name));
    }
    let ext = if n.source == "lj" { "wav" } else { "flac" };
    let dir = crate::paths::data_dir().join("models").join("narrators");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let part = dir.join(format!("{}.{ext}.part", n.id));
    std::fs::write(&part, &data).map_err(|e| e.to_string())?;
    std::fs::rename(&part, dir.join(format!("{}.{ext}", n.id))).map_err(|e| e.to_string())?;
    Ok(format!("{} is on this PC.", n.name))
}

// ---- setting up the helper (shell._NaturalSetupJob) ------------------------------------

/// One yes sets up the helper's Python, the Chatterbox model and every narrator's clip.
/// `step` gets a sentence for the screen at each stage.
pub fn setup(step: &dyn Fn(&str)) -> Result<String, String> {
    let c = &crate::catalog::CATALOG.chatterbox;
    if !environment_ready() {
        step("Making the natural voice's own Python (about a minute)…");
        let venv = crate::paths::data_dir().join("voiceclone").join("venv");
        let out = crate::platform::run_hidden(&["py", "-3.12", "-m", "venv", &venv.to_string_lossy()], Duration::from_secs(600))
            .map_err(|_| "Python 3.12 is needed for the natural voices. Install it from python.org, then try again.".to_string())?;
        if out.code != 0 || !environment_ready() {
            return Err("Python 3.12 is needed for the natural voices. Install it from python.org, then try again.".into());
        }
        let py = env_python().to_string_lossy().to_string();
        step("Downloading PyTorch for your graphics card (about 2.5 GB)…");
        let mut args: Vec<&str> = vec![&py, "-m", "pip", "install"];
        args.extend(c.torch.iter().map(String::as_str));
        args.extend(["--index-url", c.torch_index.as_str()]);
        let out = crate::platform::run_hidden(&args, Duration::from_secs(3600)).map_err(|e| e.to_string())?;
        if out.code != 0 {
            return Err("PyTorch did not install. Nothing else was changed; try again later.".into());
        }
        step("Installing Chatterbox…");
        let mut args: Vec<&str> = vec![&py, "-m", "pip", "install"];
        args.extend(c.packages.iter().map(String::as_str));
        let out = crate::platform::run_hidden(&args, Duration::from_secs(3600)).map_err(|e| e.to_string())?;
        if out.code != 0 {
            return Err("Chatterbox did not install. Try again later.".into());
        }
    }
    if !crate::packs::ready("chatterbox") {
        step("Downloading the Chatterbox voice model (3.2 GB)…");
        crate::packs::download("chatterbox", &mut |pct| step(&format!("Downloading the Chatterbox voice model… {pct}%")))?;
    }
    let mut missing = Vec::new();
    for n in &crate::catalog::CATALOG.narrators {
        if narrator_clip(&n.id).map(|p| p.is_file()).unwrap_or(false) {
            continue;
        }
        step(&format!("Fetching {}'s clip…", n.name));
        if let Err(e) = download_narrator(&n.id) {
            crate::logsetup::error(format!("Narrator {}: {e}", n.id));
            missing.push(n.name.clone());
        }
    }
    Ok(if missing.is_empty() {
        "The natural voices are ready. Pick a narrator, or record your own voice.".into()
    } else {
        format!("The natural voices are ready, except {} (try again later).", missing.join(", "))
    })
}

#[cfg(test)]
mod own_tests {
    #[test]
    fn judges_a_take_like_python() {
        let rate = 16000;
        assert!(super::check_take(&vec![0.0; 16000], rate).unwrap_err().contains("silence"));
        assert!(super::check_take(&vec![1.0; 16000], rate).unwrap_err().contains("too loud"));
        assert!(super::check_take(&vec![0.001; 16000], rate).unwrap_err().contains("too quiet"));
        // 2 s of quiet, 8 s of a tone, 2 s of quiet: trimmed to the tone plus 0.15 s each side.
        let mut take = vec![0.0001f32; 32000];
        take.extend((0..128000).map(|i| (i as f32 * 0.05).sin() * 0.3));
        take.extend(vec![0.0001f32; 32000]);
        let kept = super::check_take(&take, rate).unwrap();
        assert_eq!(kept.len(), 128000 + 2 * 2400);
        assert!(super::check_take(&take[..32000 + 48000], rate).unwrap_err().contains("about 3 seconds"));
        let wav = super::wav_bytes(&kept, rate);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len(), 44 + kept.len() * 2);
    }
}

#[cfg(test)]
mod live {
    /// Starts the real helper (the user's own venv and Chatterbox pack) and says one line in
    /// Linda Johnson's voice. Needs about 4 GB of free video memory. Run by hand:
    /// cargo test natural::live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn speaks_with_the_real_helper() {
        let root = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("BabySitter");
        std::env::set_var("BABYSITTER_MODELS_DIR", &root);
        std::env::set_var("BABYSITTER_DATA_DIR", std::env::temp_dir().join("bs-natural-test"));
        assert!(super::ready("lj"), "helper, pack or clip missing");
        let t = std::time::Instant::now();
        let (audio, rate) = super::render("lj", "Good evening. I am reading in a narrator voice.").unwrap();
        eprintln!("first line: {:.2} s of audio at {rate} after {:?}", audio.len() as f32 / rate as f32, t.elapsed());
        let t = std::time::Instant::now();
        let (audio, _) = super::render("lj", "And a second line, now that it is loaded.").unwrap();
        eprintln!("second line: {:.2} s of audio after {:?}", audio.len() as f32 / rate as f32, t.elapsed());
        super::release();
        assert!(!super::running());
    }
}
