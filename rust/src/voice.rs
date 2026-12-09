//! Speaking. The Windows voice (SAPI, already on every Windows PC) is driven
//! directly over COM on one thread, so there is no helper program to start and
//! no pause between sentences. Stop cuts a sentence off mid-word.
//! While the AI is on, the natural voice (Kokoro, Heart & Sarah by default) speaks
//! instead; with the AI off, or when Kokoro can't load, the Windows voice does.

use crate::speech::{beat_after_opener, pause_ms, speakable, speech_chunks};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

pub type Done = Box<dyn FnOnce(bool) + Send>;
pub type Phrase = Arc<dyn Fn(&str) + Send + Sync>;

enum Cmd {
    Say { text: String, prefs: Prefs, gen: u64, quick: bool, phrase: Option<Phrase>, done: Option<Done> },
    List(Sender<Vec<String>>),
}

pub struct Speaker {
    tx: Mutex<Sender<Cmd>>,
    gen: Arc<AtomicU64>,
    busy: Arc<AtomicU64>,
    pub failed: Arc<AtomicBool>,
}

static SPEAKER: once_cell::sync::Lazy<Speaker> = once_cell::sync::Lazy::new(Speaker::start);

pub fn speaker() -> &'static Speaker { &SPEAKER }

/// BABYSITTER_MUTE=1 (test runs): nothing is said out loud; everything else runs.
pub fn muted() -> bool {
    let v = std::env::var("BABYSITTER_MUTE").unwrap_or_default();
    !(v.trim().is_empty() || v.trim() == "0")
}

static NATURAL: AtomicBool = AtomicBool::new(false);

/// The AI turned on: the natural voice may speak, and it loads now so the first answer isn't slow.
pub fn allow_natural() {
    NATURAL.store(true, Ordering::SeqCst);
    let p = prefs();
    if p.engine == "extra" && crate::catalog::is_natural(&p.name) {
        // A natural voice takes about 20 seconds to load; do it now, not at the first reply.
        if let Some(v) = crate::catalog::extra(&p.name) {
            let id = v.speaker.clone();
            std::thread::spawn(move || { crate::natural::warm(&id); });
        }
    }
    if p.engine == "kokoro" && crate::kokoro::missing().is_none() {
        crate::kokoro::warm();
        // The three filler clips, once per voice, while nothing is being said.
        let name = p.name.clone();
        std::thread::spawn(move || {
            if !crate::fillers::ready(&name) {
                let r = crate::fillers::prepare(&name, &|| speaker().speaking());
                crate::logsetup::info(format!("Filler clips: {r}"));
            }
        });
    }
}

/// Drop any loaded voice engines so their memory is freed (game mode, AI off).
pub fn release_engines() {
    NATURAL.store(false, Ordering::SeqCst);
    crate::kokoro::release();
    crate::piper::release();
    crate::supertonic::release();
    crate::natural::release();
}

impl Speaker {
    fn start() -> Speaker {
        let (tx, rx) = channel::<Cmd>();
        let gen = Arc::new(AtomicU64::new(0));
        let busy = Arc::new(AtomicU64::new(0));
        let failed = Arc::new(AtomicBool::new(false));
        let (g, b, f) = (gen.clone(), busy.clone(), failed.clone());
        std::thread::Builder::new()
            .name("babysitter-voice".into())
            .spawn(move || worker(rx, g, b, f))
            .expect("voice thread");
        Speaker { tx: Mutex::new(tx), gen, busy, failed }
    }

    /// Say this after anything already queued. `done(true)` when it was all said, `done(false)` when cut off.
    pub fn say(&self, text: &str, prefs: &Prefs, quick: bool, phrase: Option<Phrase>, done: Option<Done>) {
        if muted() {
            if let Some(d) = done { d(true) }
            return;
        }
        let gen = self.gen.load(Ordering::SeqCst);
        self.busy.fetch_add(1, Ordering::SeqCst);
        let cmd = Cmd::Say { text: text.to_string(), prefs: prefs.clone(), gen, quick, phrase, done };
        if let Err(e) = self.tx.lock().send(cmd) {
            self.busy.fetch_sub(1, Ordering::SeqCst);
            if let Cmd::Say { done: Some(d), .. } = e.0 { d(false) }
        }
    }

    /// Cut off whatever is being said, and drop what is queued.
    pub fn stop(&self) { self.gen.fetch_add(1, Ordering::SeqCst); }

    pub fn speaking(&self) -> bool { self.busy.load(Ordering::SeqCst) > 0 }

    /// Changes whenever speech is cut off; a filler stops when it moves.
    pub fn generation(&self) -> u64 { self.gen.load(Ordering::SeqCst) }

    /// The Windows voices installed on this PC, by name.
    pub fn voices(&self) -> Vec<String> {
        let (tx, rx) = channel();
        if self.tx.lock().send(Cmd::List(tx)).is_err() {
            return vec![];
        }
        rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default()
    }
}

#[cfg(windows)]
fn worker(rx: Receiver<Cmd>, gen: Arc<AtomicU64>, busy: Arc<AtomicU64>, failed: Arc<AtomicBool>) {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Media::Speech::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let voice: Option<ISpVoice> = unsafe { CoCreateInstance(&SpVoice, None, CLSCTX_ALL).ok() };
    if voice.is_none() {
        failed.store(true, Ordering::SeqCst);
        crate::logsetup::error("The Windows voice could not start.");
    }
    let tokens = || -> Vec<(String, ISpObjectToken)> {
        let mut out = Vec::new();
        unsafe {
            let cat: ISpObjectTokenCategory = match CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL) { Ok(c) => c, Err(_) => return out };
            if cat.SetId(SPCAT_VOICES, false).is_err() {
                return out;
            }
            let Ok(list) = cat.EnumTokens(PCWSTR::null(), PCWSTR::null()) else { return out };
            let mut count = 0u32;
            let _ = list.GetCount(&mut count);
            for i in 0..count {
                let Ok(token) = list.Item(i) else { continue };
                let name = match token.OpenKey(windows::core::w!("Attributes")).and_then(|k| k.GetStringValue(windows::core::w!("Name"))) {
                    Ok(p) => { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }
                    Err(_) => String::new(),
                };
                if !name.is_empty() {
                    out.push((name, token));
                }
            }
        }
        out
    };
    let mut current_voice = String::new();
    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::List(reply) => {
                let _ = reply.send(tokens().into_iter().map(|t| t.0).collect());
            }
            Cmd::Say { text, prefs, gen: asked_gen, quick, phrase, done } => {
                let mut finished = asked_gen == gen.load(Ordering::SeqCst);
                let (wanted, rate) = (prefs.windows_voice.clone(), prefs.rate);
                // The natural voice first, when the AI is on and it can load.
                if finished && prefs.engine == "kokoro" && NATURAL.load(Ordering::SeqCst) && crate::kokoro::is_kokoro(&prefs.name) && crate::kokoro::missing().is_none() {
                    // A voice with a human pace says one sentence at a time; the next is made while one plays.
                    let split = if crate::kokoro::human_pace(&prefs.name) { crate::speech::speech_sentences(&text, 220, quick) } else { speech_chunks(&text, 400, quick) };
                    let mut pieces: Vec<String> = split.iter().map(|c| speakable(c)).filter(|p| !p.is_empty()).collect();
                    if crate::kokoro::cadence(&prefs.name).1 > 1.0 && !pieces.is_empty() {
                        let first = pieces.remove(0);
                        let mut b = beat_after_opener(&first);
                        b.extend(pieces);
                        pieces = b;
                    }
                    let g = gen.clone();
                    let stopped: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(move || asked_gen != g.load(Ordering::SeqCst));
                    let said = |piece: &str| { if let Some(p) = &phrase { p(piece) } };
                    match crate::kokoro::speak(&pieces, &prefs.name, prefs.speed, prefs.pitch, stopped, &said) {
                        Ok(all) => {
                            busy.fetch_sub(1, Ordering::SeqCst);
                            if let Some(d) = done { d(all) }
                            continue;
                        }
                        Err(e) => crate::logsetup::error(format!("Heart and Sarah could not speak, so the Windows voice did: {e}")),
                    }
                }
                // Piper, Supertonic, or a natural voice (narrator or your own), while the AI is on.
                if finished && prefs.engine == "extra" && NATURAL.load(Ordering::SeqCst) {
                    let pieces: Vec<String> = speech_chunks(&text, 220, quick).iter().map(|c| speakable(c)).filter(|p| !p.is_empty()).collect();
                    let g = gen.clone();
                    let stopped: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(move || asked_gen != g.load(Ordering::SeqCst));
                    let said = |piece: &str| { if let Some(p) = &phrase { p(piece) } };
                    match crate::kokoro::speak_rendered(&pieces, extra_renderer(&prefs), Arc::new(|_: &str| 1.0), None, stopped, &said) {
                        Ok(all) => {
                            busy.fetch_sub(1, Ordering::SeqCst);
                            if let Some(d) = done { d(all) }
                            continue;
                        }
                        Err(e) => crate::logsetup::error(format!("{} could not speak, so the Windows voice did: {e}", prefs.name)),
                    }
                }
                match (finished, voice.as_ref()) {
                    (true, Some(v)) => {
                        if !wanted.is_empty() && wanted != current_voice {
                            if let Some((_, token)) = tokens().into_iter().find(|t| t.0 == wanted) {
                                unsafe { let _ = v.SetVoice(&token); }
                                current_voice = wanted.clone();
                            }
                        }
                        unsafe { let _ = v.SetRate(rate.clamp(-10, 10)); }
                        let mut pieces: Vec<String> = Vec::new();
                        for chunk in speech_chunks(&text, 400, quick) {
                            pieces.extend(beat_after_opener(&chunk));
                        }
                        'pieces: for piece in pieces {
                            let said = speakable(&piece);
                            if said.is_empty() {
                                continue;
                            }
                            let wide = HSTRING::from(said.as_str());
                            unsafe {
                                if v.Speak(&wide, (SPF_ASYNC.0 | SPF_IS_NOT_XML.0) as u32, None).is_err() {
                                    failed.store(true, Ordering::SeqCst);
                                    finished = false;
                                    break 'pieces;
                                }
                            }
                            loop {
                                unsafe { let _ = v.WaitUntilDone(30); }
                                if asked_gen != gen.load(Ordering::SeqCst) {
                                    unsafe { let _ = v.Speak(&HSTRING::new(), (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0) as u32, None); }
                                    finished = false;
                                    break 'pieces;
                                }
                                let mut status = SPVOICESTATUS::default();
                                let state = unsafe { v.GetStatus(&mut status, std::ptr::null_mut()) };
                                if state.is_err() || status.dwRunningState == SPRS_DONE.0 as u32 {
                                    break;
                                }
                            }
                            if let Some(p) = &phrase {
                                p(&piece);
                            }
                            let mut left = pause_ms(&piece);
                            while left > 0 {
                                if asked_gen != gen.load(Ordering::SeqCst) {
                                    finished = false;
                                    break 'pieces;
                                }
                                std::thread::sleep(Duration::from_millis(left.min(20)));
                                left = left.saturating_sub(20);
                            }
                        }
                    }
                    _ => finished = false,
                }
                busy.fetch_sub(1, Ordering::SeqCst);
                if let Some(d) = done {
                    d(finished);
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn worker(rx: Receiver<Cmd>, _gen: Arc<AtomicU64>, busy: Arc<AtomicU64>, failed: Arc<AtomicBool>) {
    failed.store(true, Ordering::SeqCst);
    while let Ok(cmd) = rx.recv() {
        if let Cmd::Say { done, .. } = cmd {
            busy.fetch_sub(1, Ordering::SeqCst);
            if let Some(d) = done { d(false) }
        }
    }
}

/// Makes each piece in a Piper, Supertonic or natural voice (engines.render).
pub fn extra_renderer(prefs: &Prefs) -> crate::kokoro::RenderFn {
    let name = prefs.name.clone();
    let speed = (prefs.speed as f32 / 100.0).max(0.5);
    Box::new(move |piece: &str| {
        let v = crate::catalog::extra(&name).ok_or_else(|| format!("Unknown voice {name}."))?;
        match v.engine.as_str() {
            "piper" => crate::piper::render(&v.pack, &v.speaker, piece, speed),
            "supertonic" => crate::supertonic::render(&v.speaker, piece, speed),
            _ => match crate::natural::render(&v.speaker, piece) {
                Ok(x) => Ok(x),
                Err(e) => {
                    // Never silent: Heart and Sarah says the sentence, and the reason is kept for the screen.
                    crate::natural::set_fallback_note(&e);
                    crate::logsetup::info(format!("Natural voice stood down: {e}"));
                    if crate::kokoro::missing().is_some() {
                        return Err(e);
                    }
                    crate::kokoro::render(piece, "Heart & Sarah blend", speed).map(|a| (a, crate::kokoro::SAMPLE_RATE))
                }
            },
        }
    })
}

/// A Piper, Supertonic or natural voice is on this PC (engines.voice_ready).
pub fn extra_ready(name: &str) -> bool {
    match crate::catalog::extra(name) {
        Some(v) if v.engine == "natural" => crate::natural::ready(&v.speaker),
        Some(v) => crate::packs::ready(&v.pack),
        None => false,
    }
}

/// The voice settings saved on this PC (voice.json), as the Python app keeps them.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Prefs {
    pub name: String,
    pub speed: i64,
    pub pitch: i64,
    pub engine: &'static str,
    pub windows_voice: String,
    pub rate: i32,
}

pub fn prefs() -> Prefs {
    let saved = crate::paths::read_json_dict(&crate::paths::data_dir().join("voice.json"));
    let num = |k: &str, d: i64| match saved.get(k) {
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(d),
        Some(serde_json::Value::String(s)) => s.trim().parse().unwrap_or(d),
        _ => d,
    };
    let mut name = saved.get("voice").and_then(|v| v.as_str()).unwrap_or("Heart & Sarah blend").to_string();
    if name.is_empty() || name.ends_with("Neural") {
        name = "Heart & Sarah blend".into();
    }
    let speed = num("speed", 105);
    let pitch = num("pitch", -1);
    let rate = crate::speech::sapi_rate(speed) as i32;
    if crate::catalog::extra(&name).is_some() {
        if extra_ready(&name) {
            return Prefs { name, speed, pitch, engine: "extra", windows_voice: String::new(), rate };
        }
        // The model file is missing, so the Windows voice speaks instead.
        return Prefs { name, speed, pitch, engine: "windows", windows_voice: String::new(), rate };
    }
    if name.starts_with("Microsoft") {
        return Prefs { windows_voice: name.clone(), name, speed, pitch, engine: "windows", rate };
    }
    Prefs { name, speed, pitch, engine: "kokoro", windows_voice: String::new(), rate }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lists_windows_voices() {
        let names = super::speaker().voices();
        eprintln!("voices: {names:?}");
        assert!(!names.is_empty(), "no Windows voice found");
    }
}
