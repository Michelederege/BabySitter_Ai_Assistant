//! The keyword ("baby sitter", or the name you gave it): matching, as in keyword.py.
//! Vosk's small model listens all the time and hears names by sound; Parakeet
//! hears the clip again before a wake counts. Matched to Python in `cargo test keyword`.

use once_cell::sync::Lazy;

const OPENERS: &[&str] = &["hey", "hi", "he", "okay", "ok", "a", "hay", "hello"];
const NEVER_A_NAME: &[&str] = &[
    "can", "could", "call", "come", "keep", "cut", "check", "clear", "close", "copy", "count",
    "cancel", "create", "clean", "cart", "care", "car", "cars", "key", "keys", "carry", "curry",
    "kill", "kick", "quit", "quiet", "quick", "cool", "cold", "color", "colour", "current",
];

pub fn clean_keyword(text: &str) -> Result<String, String> { crate::settings::clean_keyword(text) }

/// One form for "baby sitter" and "babysitter".
fn tokens(text: &str) -> Vec<String> {
    static W: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new(r"[a-z']+").unwrap());
    let lower = text.to_lowercase();
    let mut out = Vec::new();
    for m in W.find_iter(&lower) {
        match m.as_str() {
            "unk" => {}
            "babysitter" => out.extend(["baby".to_string(), "sitter".to_string()]),
            w => out.push(w.to_string()),
        }
    }
    out
}

fn nickname_tokens() -> Vec<String> { tokens(&crate::personality::persona_name()) }

/// The words after the keyword in the same sentence. None: no keyword. Some(""): only the keyword.
pub fn command_after_keyword(text: &str, keyword: &str) -> Option<String> { after_keyword(text, keyword, &nickname_tokens()) }

fn after_keyword(text: &str, keyword: &str, nick: &[String]) -> Option<String> {
    let words = tokens(text);
    let key = tokens(&clean_keyword(keyword).ok()?);
    if words.len() >= key.len() {
        for i in 0..=words.len() - key.len() {
            if words[i..i + key.len()] == key[..] {
                return Some(words[i + key.len()..].join(" ").trim().to_string());
            }
        }
    }
    if key.len() == 1 {
        if let Some(after) = after_sound_alike(&words, &key[0]) {
            return Some(after);
        }
    }
    after_nickname(&words, nick)
}

/// A rough spoken form: letters that sound alike are made the same.
fn sound_key(word: &str) -> String {
    let mut text = word.to_lowercase();
    for (a, b) in [("ph", "f"), ("ck", "k"), ("qu", "kw"), ("x", "ks"), ("c", "k"), ("q", "k"), ("z", "s"), ("y", "i")] {
        text = text.replace(a, b);
    }
    let mut out = String::new();
    for c in text.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// difflib.SequenceMatcher(None, a, b).ratio(), exactly (no junk, short strings).
pub fn ratio(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let mut b2j: std::collections::HashMap<char, Vec<usize>> = std::collections::HashMap::new();
    for (j, c) in b.iter().enumerate() {
        b2j.entry(*c).or_default().push(j);
    }
    let longest = |alo: usize, ahi: usize, blo: usize, bhi: usize| -> (usize, usize, usize) {
        let (mut bi, mut bj, mut bs) = (alo, blo, 0usize);
        let mut j2len: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for i in alo..ahi {
            let mut next = std::collections::HashMap::new();
            if let Some(js) = b2j.get(&a[i]) {
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = if j > 0 { j2len.get(&(j - 1)).copied().unwrap_or(0) } else { 0 } + 1;
                    next.insert(j, k);
                    if k > bs {
                        bi = i + 1 - k;
                        bj = j + 1 - k;
                        bs = k;
                    }
                }
            }
            j2len = next;
        }
        while bi > alo && bj > blo && a[bi - 1] == b[bj - 1] {
            bi -= 1;
            bj -= 1;
            bs += 1;
        }
        while bi + bs < ahi && bj + bs < bhi && a[bi + bs] == b[bj + bs] {
            bs += 1;
        }
        (bi, bj, bs)
    };
    let mut queue = vec![(0, a.len(), 0, b.len())];
    let mut matched = 0usize;
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = longest(alo, ahi, blo, bhi);
        if k > 0 {
            matched += k;
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    2.0 * matched as f64 / (a.len() + b.len()) as f64
}

fn strip_marks(w: &str) -> String { w.to_lowercase().trim_matches(|c| ".,!?".contains(c)).to_string() }

/// True when a heard word is close enough in sound to the name.
pub fn sounds_like(heard: &str, name: &str) -> bool {
    let plain = strip_marks(heard);
    if NEVER_A_NAME.contains(&plain.as_str()) && plain != name.to_lowercase() {
        return false;
    }
    let (a, b) = (sound_key(heard), sound_key(name));
    if a.is_empty() || b.is_empty() || a.chars().next() != b.chars().next() || (a.chars().count() as i64 - b.chars().count() as i64).abs() > 2 {
        return false;
    }
    ratio(&a, &b) >= 0.66
}

fn after_sound_alike(words: &[String], name: &str) -> Option<String> {
    let start = if !words.is_empty() && OPENERS.contains(&words[0].as_str()) && words.len() > 1 { 1 } else { 0 };
    let name_key = sound_key(name);
    if words.len() > start && sound_key(&words[start]).chars().count() >= name_key.chars().count() && sounds_like(&words[start], name) {
        return Some(words[start + 1..].join(" ").trim().to_string());
    }
    if start == 1 && words.len() > 1 && edits(&sound_key(&words[1]), &name_key) <= 1 && sound_key(&words[1]).chars().count() >= name_key.chars().count() {
        return Some(words[2..].join(" ").trim().to_string());
    }
    let piece = if start == 1 { sound_key(&words[1]) } else { String::new() };
    let allowed_short = ["car", "cars", "care", "key", "keys"];
    let w1 = if start == 1 { strip_marks(&words[1]) } else { String::new() };
    if start == 1
        && piece.chars().next().is_some()
        && piece.chars().next() == name_key.chars().next()
        && piece.chars().count() < name_key.chars().count()
        && !(NEVER_A_NAME.contains(&w1.as_str()) && !allowed_short.contains(&w1.as_str()))
        && sounds_like(&format!("{}{}", words[0], words[1]), &format!("hey{name}"))
    {
        return Some(words[2..].join(" ").trim().to_string());
    }
    None
}

/// The nickname works as a keyword too, at the start: "Jarvis, ..." or "hey Jarvis, ...".
fn after_nickname(words: &[String], name: &[String]) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let start = if !words.is_empty() && ["hey", "okay", "ok", "hi"].contains(&words[0].as_str()) { 1 } else { 0 };
    if words.len() >= start + name.len() && words[start..start + name.len()] == name[..] {
        return Some(words[start + name.len()..].join(" ").trim().to_string());
    }
    if name.len() == 1 {
        return after_sound_alike(words, &name[0]);
    }
    None
}

fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (row[j + 1] + 1).min(row[j] + 1).min(prev + usize::from(x != *y));
            prev = cur;
        }
    }
    row[b.len()]
}

/// The sound with each run of vowels made one: "Kari", "Carrie", "Kerry" and "Carey" all become "kara".
/// The first vowel keeps its sound (a and e alike), so "Corey" and "Kyrie" stay apart, as do
/// "Carly" ("karla"), "Carl" and "Gary".
fn skeleton(word: &str) -> String {
    let mut out = String::new();
    let mut first = true;
    let mut in_vowel = false;
    for c in sound_key(word).chars() {
        if "aeiou".contains(c) {
            if in_vowel { continue; }
            in_vowel = true;
            out.push(if first { if c == 'e' { 'a' } else { c } } else { 'a' });
            first = false;
        } else {
            in_vowel = false;
            if !out.ends_with(c) { out.push(c); }
        }
    }
    out
}

/// True when a careful hearing starts with the keyword or nickname (one letter of slack).
pub fn first_word_is_name(text: &str, keyword: &str) -> bool { first_is_name(text, keyword, &nickname_tokens()) }

fn first_is_name(text: &str, keyword: &str, nick: &[String]) -> bool {
    let words: Vec<String> = tokens(text).into_iter().map(|w| w.split('\'').next().unwrap_or("").to_string()).collect();
    let start = if !words.is_empty() && OPENERS.contains(&words[0].as_str()) && words.len() > 1 { 1 } else { 0 };
    if words.len() <= start {
        return false;
    }
    let heard = &words[start];
    let Ok(clean) = clean_keyword(keyword) else { return false };
    let mut names: Vec<String> = tokens(&clean).into_iter().filter(|t| !OPENERS.contains(&t.as_str())).take(1).collect();
    names.extend(nick.iter().take(1).cloned());
    if names.iter().any(|n| heard == n || heard.starts_with(n.as_str()) || (n.chars().count() >= 3 && edits(heard, n) <= 1)) {
        return true;
    }
    // Spelled another way but said the same: "Kari" is written "Carrie", "Kerry" or "Carey".
    let alike = names.iter().any(|n| n.chars().count() >= 3 && skeleton(heard) == skeleton(n));
    if !alike {
        return false;
    }
    // An everyday word ("carry", "care") is the name only when it's said like one:
    // after "hey" or "okay", or set off on its own ("Carry, what time is it?").
    if !NEVER_A_NAME.contains(&heard.as_str()) {
        return true;
    }
    let set_off = text.split_whitespace().nth(start).is_some_and(|w| w.ends_with([',', '.', '!', '?']));
    start == 1 || set_off
}

/// The sentence without the keyword or nickname it starts (or ends) with, capitals kept.
pub fn strip_wake(text: &str, keyword: &str) -> String { strip_wake_with(text, keyword, &nickname_tokens()) }

fn strip_wake_with(text: &str, keyword: &str, nick: &[String]) -> String {
    let original = text.trim();
    let words: Vec<&str> = original.split_whitespace().collect();
    for count in 1..=4 {
        if count >= words.len() {
            break;
        }
        let head = words[..count].join(" ");
        if clean_keyword(keyword).is_err() {
            return original.to_string();
        }
        if after_keyword(&head, keyword, nick).as_deref() == Some("") {
            let rest = words[count..].join(" ");
            return strip_trailing_name(rest.trim_start_matches(|c| " ,.!?:;-".contains(c)), keyword, nick);
        }
    }
    strip_trailing_name(original, keyword, nick)
}

fn strip_trailing_name(text: &str, keyword: &str, nick: &[String]) -> String {
    static NOT_WORD: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new(r"[^a-z']").unwrap());
    let words: Vec<&str> = text.split_whitespace().collect();
    let plain: Vec<String> = words.iter().map(|w| NOT_WORD.replace_all(&w.to_lowercase(), "").into_owned()).collect();
    let mut key = tokens(keyword);
    while key.first().map(|k| OPENERS.contains(&k.as_str())).unwrap_or(false) {
        key.remove(0);
    }
    for name in [&key[..], nick] {
        if !name.is_empty() && words.len() > name.len() && plain[plain.len() - name.len()..] == name[..] {
            return words[..words.len() - name.len()].join(" ").trim_end_matches(|c| " ,.!?:;-".contains(c)).to_string();
        }
    }
    text.to_string()
}

// ---- Vosk -------------------------------------------------------------------------------

use parking_lot::Mutex;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Vosk {
    model_new: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    model_free: unsafe extern "C" fn(*mut c_void),
    rec_new: unsafe extern "C" fn(*mut c_void, f32) -> *mut c_void,
    rec_free: unsafe extern "C" fn(*mut c_void),
    accept: unsafe extern "C" fn(*mut c_void, *const c_char, c_int) -> c_int,
    result: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    partial: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    final_result: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    delays: Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32)>,
}

static VOSK: once_cell::sync::OnceCell<Result<Vosk, String>> = once_cell::sync::OnceCell::new();

fn vosk_folder() -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            places.push(d.join("vosk"));
        }
    }
    let repo = std::fs::read_to_string(crate::paths::data_dir().join("repo_location.txt")).unwrap_or_default();
    for root in [repo.trim().to_string(), r"C:\BabySitter".to_string()] {
        if !root.is_empty() {
            places.push(std::path::Path::new(&root).join(r".venv\Lib\site-packages\vosk"));
        }
    }
    places.into_iter().find(|p| p.join("libvosk.dll").is_file())
}

fn models_root() -> PathBuf {
    std::env::var("BABYSITTER_MODELS_DIR").ok().filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(crate::paths::data_dir)
}

fn model_dir() -> PathBuf { models_root().join("models").join("vosk").join("vosk-model-small-en-us-0.15") }

/// Why keyword listening can't start, or None when it can.
pub fn missing() -> Option<String> {
    if vosk_folder().is_none() {
        return Some("Keyword listening (Vosk) isn't on this PC yet.".into());
    }
    if !model_dir().join("am").is_dir() {
        return Some("The keyword model isn't downloaded yet.".into());
    }
    None
}

fn vosk() -> Result<&'static Vosk, String> {
    VOSK.get_or_init(|| {
        use windows::core::{PCSTR, PCWSTR};
        use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR};
        let folder = vosk_folder().ok_or("Keyword listening (Vosk) isn't on this PC yet.")?;
        let w: Vec<u16> = folder.join("libvosk.dll").to_string_lossy().encode_utf16().chain([0]).collect();
        let lib = unsafe { LoadLibraryExW(PCWSTR(w.as_ptr()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }
            .map_err(|e| format!("Vosk could not be loaded ({e})."))?;
        let get = |n: &str| unsafe { GetProcAddress(lib, PCSTR(format!("{n}\0").as_ptr())) };
        macro_rules! f {
            ($n:expr) => {
                unsafe { std::mem::transmute(get($n).ok_or(format!("Vosk is missing {}.", $n))?) }
            };
        }
        if let Some(level) = get("vosk_set_log_level") {
            let level: unsafe extern "C" fn(c_int) = unsafe { std::mem::transmute(level) };
            unsafe { level(-1) };
        }
        Ok(Vosk {
            model_new: f!("vosk_model_new"),
            model_free: f!("vosk_model_free"),
            rec_new: f!("vosk_recognizer_new"),
            rec_free: f!("vosk_recognizer_free"),
            accept: f!("vosk_recognizer_accept_waveform"),
            result: f!("vosk_recognizer_result"),
            partial: f!("vosk_recognizer_partial_result"),
            final_result: f!("vosk_recognizer_final_result"),
            delays: get("vosk_recognizer_set_endpointer_delays").map(|p| unsafe { std::mem::transmute(p) }),
        })
    })
    .as_ref()
    .map_err(|e| e.clone())
}

struct Model(*mut c_void);
unsafe impl Send for Model {}
impl Drop for Model {
    fn drop(&mut self) { if let Ok(v) = vosk() { unsafe { (v.model_free)(self.0) } } }
}

struct Rec(*mut c_void);
impl Drop for Rec {
    fn drop(&mut self) { if let Ok(v) = vosk() { unsafe { (v.rec_free)(self.0) } } }
}

impl Rec {
    fn new(model: &Model) -> Rec {
        let v = vosk().unwrap();
        let r = unsafe { (v.rec_new)(model.0, 16000.0) };
        if let Some(d) = v.delays {
            // 0.35 s of quiet ends the sentence, instead of waiting a full second.
            unsafe { d(r, 5.0, 0.35, 15.0) };
        }
        Rec(r)
    }
    /// True when a sentence just ended.
    fn accept(&self, pcm: &[i16]) -> bool {
        let v = vosk().unwrap();
        unsafe { (v.accept)(self.0, pcm.as_ptr() as *const c_char, (pcm.len() * 2) as c_int) != 0 }
    }
    /// Smart Turn's endpointer delays.
    fn tune(&self, d: (f32, f32, f32)) {
        if let Some(f) = vosk().unwrap().delays {
            unsafe { f(self.0, d.0, d.1, d.2) };
        }
    }
    fn text(&self, which: u8) -> String {
        let v = vosk().unwrap();
        let p = unsafe {
            match which {
                0 => (v.result)(self.0),
                1 => (v.partial)(self.0),
                _ => (v.final_result)(self.0),
            }
        };
        if p.is_null() {
            return String::new();
        }
        let json = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
        v.get(if which == 1 { "partial" } else { "text" }).and_then(|t| t.as_str()).unwrap_or("").trim().to_string()
    }
}

// ---- the listener ---------------------------------------------------------------------

/// A phrase heard: (what Vosk heard, the recording as 16 kHz samples, it came with the keyword).
pub type OnPhrase = Arc<dyn Fn(String, Vec<f32>, bool) + Send + Sync>;
pub type OnStatus = Arc<dyn Fn(&str) + Send + Sync>;

static STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static FOLLOWUP_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
static YES_NO: AtomicBool = AtomicBool::new(false);
static ANY_LINE_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
static PAUSED: AtomicBool = AtomicBool::new(false);

/// The listening extras (Settings, Voice), read when listening starts.
#[derive(Clone, Copy, Debug, Default)]
pub struct Extras {
    pub vad: bool,
    pub smart_turn: bool,
    pub echo_cancel: bool,
    /// Talk-over: only with echo subtraction on (shell.py).
    pub talk_over: bool,
}

impl Extras {
    pub fn from_settings(s: &crate::settings::Settings) -> Extras {
        Extras { vad: s.vad_enabled, smart_turn: s.smart_turn, echo_cancel: s.echo_cancel, talk_over: s.talk_over && s.echo_cancel }
    }
}

/// The chunk to recognize, and whether echo subtraction ran (KeywordListener._hear).
fn hear(chunk: &[i16], x: Extras) -> (Vec<i16>, bool) {
    if !x.echo_cancel && !x.talk_over && !x.vad {
        return (chunk.to_vec(), false);
    }
    crate::turntaking::prepare_chunk(chunk, x.echo_cancel, &crate::turntaking::latest_playback())
}

fn is_speech(vad: &mut Option<crate::turntaking::Vad>, chunk: &[i16]) -> bool {
    match vad {
        Some(v) => v.speech(chunk),
        None => crate::turntaking::is_speech(chunk),
    }
}

pub fn running() -> bool { STOP.lock().as_ref().map(|s| !s.load(Ordering::SeqCst)).unwrap_or(false) }

/// For a few seconds after an answer, a normal sentence counts without the keyword.
pub fn expect_followup(seconds: i64) {
    *FOLLOWUP_UNTIL.lock() = if seconds > 0 { Some(Instant::now() + Duration::from_secs(seconds as u64)) } else { None };
}
fn followup_open() -> bool { FOLLOWUP_UNTIL.lock().map(|t| Instant::now() < t).unwrap_or(false) }

/// After an offer of more, a plain yes or no counts without the keyword.
pub fn expect_yes_no(on: bool) { YES_NO.store(on, Ordering::SeqCst); }

/// After a question that wants words back (a reminder's title), any phrase counts without the keyword.
/// It closes by itself after a minute, so a question left unanswered never leaves the microphone wide open.
pub fn expect_any_line(on: bool) { *ANY_LINE_UNTIL.lock() = if on { Some(Instant::now() + Duration::from_secs(60)) } else { None }; }
fn any_line_open() -> bool { ANY_LINE_UNTIL.lock().map(|t| Instant::now() < t).unwrap_or(false) }

/// While Talk is held, the keyword listener lets that recording have the microphone.
pub fn pause(on: bool) { PAUSED.store(on, Ordering::SeqCst); }

pub fn stop() {
    if let Some(s) = STOP.lock().take() {
        s.store(true, Ordering::SeqCst);
    }
}

/// Start listening for the keyword (a fresh listener replaces an old one).
pub fn start(keyword: &str, mic: &str, extras: Extras, on_phrase: OnPhrase, on_status: OnStatus) -> Result<(), String> {
    if let Some(why) = missing() {
        return Err(why);
    }
    let keyword = clean_keyword(keyword)?;
    stop();
    let flag = Arc::new(AtomicBool::new(false));
    *STOP.lock() = Some(flag.clone());
    let mic = mic.to_string();
    std::thread::Builder::new()
        .name("babysitter-keyword".into())
        .spawn(move || {
            let mut deaths = 0;
            while !flag.load(Ordering::SeqCst) {
                let began = Instant::now();
                // A crash inside counts as one failure, so the listener restarts instead of going deaf
                // while the screen still says it is listening.
                let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listen(&keyword, &mic, extras, &flag, &on_phrase, &on_status)));
                match run.unwrap_or_else(|_| Err("the listener stopped unexpectedly".into())) {
                    Ok(()) => break,
                    Err(e) => {
                        crate::logsetup::error(format!("Keyword listening: {e}"));
                        // Three failures in a row give up; a hiccup after a good long run starts the count again,
                        // so a headset that reconnects now and then over an evening doesn't end listening for good.
                        if began.elapsed() > Duration::from_secs(60) {
                            deaths = 0;
                        }
                        deaths += 1;
                        if deaths >= 3 || flag.load(Ordering::SeqCst) {
                            // Given up: say so to the rest of the app too (running() was still true).
                            flag.store(true, Ordering::SeqCst);
                            on_status("microphone");
                            break;
                        }
                        on_status("restart");
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Turns any input rate into 16 kHz, keeping its place between blocks.
struct Resampler {
    from: f64,
    pos: f64,
    buf: Vec<f32>,
}

impl Resampler {
    fn push(&mut self, input: &[f32], out: &mut Vec<i16>) {
        self.buf.extend_from_slice(input);
        let step = self.from / 16000.0;
        while self.pos + 1.0 < self.buf.len() as f64 {
            let j = self.pos as usize;
            let t = (self.pos - j as f64) as f32;
            let v = self.buf[j] + (self.buf[j + 1] - self.buf[j]) * t;
            out.push((v.clamp(-1.0, 1.0) * 32767.0) as i16);
            self.pos += step;
        }
        let used = (self.pos as usize).min(self.buf.len());
        self.buf.drain(..used);
        self.pos -= used as f64;
    }
}

/// The microphone as 16 kHz int16 blocks. With BABYSITTER_FAKE_MIC, a test recording is
/// played into it once, then silence; the real microphone is never opened then.
fn open_mic(mic: &str) -> Result<(Option<cpal::Stream>, std::sync::mpsc::Receiver<Vec<i16>>, Arc<AtomicBool>), String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<i16>>(600);
    let died = Arc::new(AtomicBool::new(false));
    if let Ok(path) = std::env::var("BABYSITTER_FAKE_MIC") {
        if !path.is_empty() {
            let samples = crate::hearing::wav_samples(&std::fs::read(&path).map_err(|e| format!("The test recording could not be read ({e})."))?);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                let mut pcm: Vec<i16> = samples.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
                pcm.extend(std::iter::repeat(0).take(16000 * 4));
                for block in pcm.chunks(800) {
                    if tx.send(block.to_vec()).is_err() { return; }
                    std::thread::sleep(Duration::from_millis(50));
                }
                // Quiet room noise afterwards, so the stream looks alive.
                let mut n = 0u32;
                loop {
                    let block: Vec<i16> = (0..800).map(|i| (((i as u32 * 7919 + n) % 21) as i16) - 10).collect();
                    n += 1;
                    if tx.send(block).is_err() { return; }
                    std::thread::sleep(Duration::from_millis(50));
                }
            });
            return Ok((None, rx, died));
        }
    }
    let host = cpal::default_host();
    let device = if mic.trim().is_empty() { None } else { host.input_devices().ok().and_then(|mut d| d.find(|x| x.name().map(|n| n == mic).unwrap_or(false))) };
    let device = device.or_else(|| host.default_input_device()).ok_or("No microphone was found.")?;
    let config = device.default_input_config().map_err(|e| format!("The microphone could not be opened ({e})."))?;
    let channels = config.channels() as usize;
    let mut rs = Resampler { from: config.sample_rate().0 as f64, pos: 0.0, buf: Vec::new() };
    let mut pending: Vec<i16> = Vec::new();
    let d2 = died.clone();
    let mut feed = move |mono: &[f32]| {
        rs.push(mono, &mut pending);
        while pending.len() >= 800 {
            let block: Vec<i16> = pending.drain(..800).collect();
            let _ = tx.try_send(block); // a full queue drops audio rather than blocking the device
        }
    };
    let err = move |e| { crate::logsetup::error(format!("Microphone: {e}")); d2.store(true, Ordering::SeqCst); };
    let mono = move |data: &[f32], ch: usize| -> Vec<f32> { data.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect() };
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(&config.into(), move |d: &[f32], _| feed(&mono(d, channels)), err, None),
        cpal::SampleFormat::I16 => device.build_input_stream(&config.into(), move |d: &[i16], _| {
            let f: Vec<f32> = d.iter().map(|v| *v as f32 / 32768.0).collect();
            feed(&mono(&f, channels))
        }, err, None),
        f => return Err(format!("The microphone sends a sample format BabySitter can't read ({f:?}).")),
    }
    .map_err(|e| format!("The microphone could not be opened ({e})."))?;
    stream.play().map_err(|e| format!("The microphone could not start ({e})."))?;
    Ok((Some(stream), rx, died))
}

fn to_f32(pcm: &[i16]) -> Vec<f32> { pcm.iter().map(|v| *v as f32 / 32768.0).collect() }

fn rms(pcm: &[i16]) -> f64 {
    if pcm.is_empty() { return 0.0; }
    (pcm.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / pcm.len() as f64).sqrt()
}

/// A second, careful hearing before a wake counts: Parakeet tells "Kari" from "carry".
/// Without Parakeet, or if the check fails, the wake counts (a broken check must never make it deaf).
fn wake_confirmed(clip: &[i16], keyword: &str) -> bool {
    if crate::hearing::missing().is_some() {
        return true;
    }
    match crate::hearing::recognize(&to_f32(clip)) {
        Ok(text) => first_word_is_name(&text, keyword),
        Err(_) => true,
    }
}

/// Decides which keyword-free lines are yours (ListenWindow in keyword.py).
struct Window {
    was_speaking: bool,
    echo_until: Instant,
    heard_voice: bool,
    started_in_window_at: Option<Instant>,
    barged_at: Option<Instant>,
}

impl Window {
    fn chunk(&mut self, speaking: bool, followup: bool, is_speech: bool) -> &'static str {
        let now = Instant::now();
        if self.was_speaking && !speaking {
            self.was_speaking = false;
            // Cut off by talking over it: the words that interrupted it are kept.
            if self.barged_at.map(|t| t.elapsed() > Duration::from_secs(2)).unwrap_or(true) {
                // It finished by itself: what the recognizer holds is its own voice.
                self.echo_until = now + Duration::from_millis(400);
                self.heard_voice = false;
                self.started_in_window_at = None;
                return "reset";
            }
        }
        if speaking {
            self.was_speaking = true;
            self.heard_voice = true;
        }
        if now < self.echo_until {
            return "skip";
        }
        if followup && is_speech && self.started_in_window_at.is_none() {
            self.started_in_window_at = Some(now);
        }
        "feed"
    }
    fn barged(&mut self) {
        self.barged_at = Some(Instant::now());
    }
    fn finish(&mut self, followup: bool) -> (bool, bool) {
        let late = self.started_in_window_at.map(|t| t.elapsed() <= Duration::from_secs(10)).unwrap_or(false);
        let clean = !self.heard_voice;
        self.heard_voice = self.was_speaking;
        self.started_in_window_at = None;
        (clean && (followup || late), clean)
    }
}

fn listen(keyword: &str, mic: &str, extras: Extras, stop: &AtomicBool, on_phrase: &OnPhrase, on_status: &OnStatus) -> Result<(), String> {
    vosk()?;
    let path = CString::new(model_dir().to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let model = Model(unsafe { (vosk()?.model_new)(path.as_ptr()) });
    if model.0.is_null() {
        return Err("The keyword model could not load.".into());
    }
    crate::logsetup::info(format!("Keyword model loaded in {:.1} s", started.elapsed().as_secs_f64()));
    let (_stream, audio, died) = open_mic(mic)?;
    let mut rec = Rec::new(&model);
    let mut utterance: Vec<i16> = Vec::new();
    let mut window = Window { was_speaking: false, echo_until: Instant::now(), heard_voice: false, started_in_window_at: None, barged_at: None };
    let mut vad = crate::turntaking::open_vad(extras.vad);
    if let Some(v) = &vad {
        crate::logsetup::info(format!("Voice detector: {}", v.id()));
    }
    let mut hot = 0u32;
    let (mut silent_seen, mut silence_done) = (0usize, false);
    let mut quiet_gaps = 0;
    on_status("armed");
    while !stop.load(Ordering::SeqCst) {
        let chunk = match audio.recv_timeout(Duration::from_millis(200)) {
            Ok(c) => { quiet_gaps = 0; c }
            Err(_) => {
                quiet_gaps += 1;
                if quiet_gaps >= 15 || died.load(Ordering::SeqCst) {
                    return Err("The microphone stopped sending sound.".into());
                }
                continue;
            }
        };
        if PAUSED.load(Ordering::SeqCst) {
            utterance.clear();
            continue;
        }
        if !silence_done {
            if chunk.iter().any(|v| v.abs() > 3) {
                silence_done = true;
            } else {
                silent_seen += chunk.len();
                if silent_seen >= 16000 * 6 {
                    silence_done = true;
                    on_status("silent");
                }
            }
        }
        utterance.extend_from_slice(&chunk);
        if utterance.len() > 16000 * 20 {
            let cut = utterance.len() - 16000 * 20;
            utterance.drain(..cut);
        }
        let (chunk, echoed) = hear(&chunk, extras);
        let speaking = crate::voice::speaker().speaking();
        let followup = followup_open();
        let speech_now = followup && if extras.vad { is_speech(&mut vad, &chunk) } else { rms(&chunk) >= 500.0 };
        match window.chunk(speaking, followup, speech_now) {
            "reset" => { rec = Rec::new(&model); utterance.clear(); continue; }
            "skip" => { utterance.clear(); continue; }
            _ => {}
        }
        if echoed {
            let tripped;
            (tripped, hot) = crate::turntaking::barge_in(crate::turntaking::rms(&chunk), true, extras.talk_over, hot);
            if tripped {
                // Once per interruption; the words that interrupted still go to the recognizer.
                hot = 0;
                window.barged();
                on_status("talk_over");
            }
        }
        if !rec.accept(&chunk) {
            continue;
        }
        let clip = std::mem::take(&mut utterance);
        let heard = rec.text(0);
        let command = command_after_keyword(&heard, keyword);
        let (followup_ok, yes_no_ok) = window.finish(followup_open());
        let Some(mut command) = command else {
            let plain_followup = followup_ok && (crate::speech::followup_phrase(&heard).is_some() || (any_line_open() && !heard.trim().is_empty()));
            let yes_no = YES_NO.load(Ordering::SeqCst) && yes_no_ok && matches!(crate::speech::more_answer(&heard), Some("yes") | Some("no"));
            if plain_followup || yes_no {
                on_phrase(heard, to_f32(&clip), false);
                rec = Rec::new(&model);
                on_status("armed");
            }
            continue;
        };
        if !wake_confirmed(&clip, keyword) {
            continue; // a look-alike ("carry", "curry"): not the name after all
        }
        let mut clip = clip;
        if command.is_empty() {
            on_status("capturing");
            let (c, more) = capture_question(&model, &audio, stop, extras, &mut vad);
            command = c;
            clip.extend(more);
        }
        if !command.is_empty() && !stop.load(Ordering::SeqCst) {
            on_phrase(command, to_f32(&clip), true);
        }
        rec = Rec::new(&model);
        if !stop.load(Ordering::SeqCst) {
            on_status("armed");
        }
    }
    Ok(())
}

/// Only the keyword was heard: the question follows within 8 seconds.
fn capture_question(model: &Model, audio: &std::sync::mpsc::Receiver<Vec<i16>>, stop: &AtomicBool, x: Extras, vad: &mut Option<crate::turntaking::Vad>) -> (String, Vec<i16>) {
    use crate::turntaking::{endpoint_delays, finished_by_silence};
    let rec = Rec::new(model);
    if let Some(d) = endpoint_delays(x.smart_turn, 0) {
        rec.tune(d);
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut captured = Vec::new();
    let mut quiet = 0u32;
    while Instant::now() < deadline && !stop.load(Ordering::SeqCst) {
        let Ok(chunk) = audio.recv_timeout(Duration::from_millis(200)) else { continue };
        captured.extend_from_slice(&chunk);
        let (chunk, _) = hear(&chunk, x);
        if x.vad || x.smart_turn {
            if is_speech(vad, &chunk) { quiet = 0 } else { quiet += 1 }
        }
        if rec.accept(&chunk) {
            let text = rec.text(0);
            if !text.is_empty() && text != "[unk]" {
                return (text, captured);
            }
        }
        if !x.vad && !x.smart_turn {
            continue;
        }
        let heard_words = rec.text(1).split_whitespace().count();
        if x.smart_turn && heard_words > 0 {
            if let Some(d) = endpoint_delays(true, heard_words) {
                rec.tune(d);
            }
        }
        if finished_by_silence(quiet, heard_words, x.smart_turn, x.vad) {
            break;
        }
    }
    let last = rec.text(2);
    (if last == "[unk]" { String::new() } else { last }, captured)
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_python() {
        let rows: Vec<serde_json::Value> = serde_json::from_str(include_str!("../testdata/keyword_cases.json")).unwrap();
        let mut bad = 0;
        for r in &rows {
            let (t, k, n) = (r["t"].as_str().unwrap(), r["k"].as_str().unwrap(), r["n"].as_str().unwrap());
            let nick = super::tokens(n);
            let c = super::after_keyword(t, k, &nick);
            let f = super::first_is_name(t, k, &nick);
            let s = super::strip_wake_with(t, k, &nick);
            let ok = c.as_deref() == r["c"].as_str() && r["c"].is_null() == c.is_none() && f == r["f"].as_bool().unwrap() && s == r["s"].as_str().unwrap();
            if !ok {
                bad += 1;
                if bad <= 20 {
                    eprintln!("{t:?} key {k:?} nick {n:?}\n  python c={} f={} s={}\n  rust   c={c:?} f={f} s={s:?}", r["c"], r["f"], r["s"]);
                }
            }
        }
        eprintln!("{} rows, {bad} differ", rows.len());
        assert_eq!(bad, 0);
    }

    #[test]
    fn difflib_ratio() {
        assert!((super::ratio("kari", "kori") - 0.75).abs() < 1e-9);
        assert!((super::ratio("abcd", "bcde") - 0.75).abs() < 1e-9);
        assert_eq!(super::ratio("", "abc"), 0.0);
    }
}

/// The real listener on a test recording, with every extra on. Run by hand:
/// BABYSITTER_FAKE_MIC=<wav> cargo test listens_with_extras -- --ignored --nocapture
#[cfg(test)]
mod live {
    #[test]
    #[ignore]
    fn listens_with_extras() {
        use std::sync::{Arc, Mutex};
        let got: Arc<Mutex<Vec<String>>> = Arc::default();
        let g = got.clone();
        let on_phrase: super::OnPhrase = Arc::new(move |t, _clip, kw| g.lock().unwrap().push(format!("{t} (keyword {kw})")));
        let statuses: Arc<Mutex<Vec<String>>> = Arc::default();
        let s2 = statuses.clone();
        let on_status: super::OnStatus = Arc::new(move |s| s2.lock().unwrap().push(s.to_string()));
        let extras = super::Extras { vad: true, smart_turn: true, echo_cancel: true, talk_over: true };
        super::start("baby sitter", "", extras, on_phrase, on_status).expect("start");
        std::thread::sleep(std::time::Duration::from_secs(10));
        super::stop();
        eprintln!("phrases: {:?}\nstatuses: {:?}", got.lock().unwrap(), statuses.lock().unwrap());
        assert!(!got.lock().unwrap().is_empty());
    }
}

#[cfg(test)]
mod live_wake {
    /// Run with WAKE_DIR=<folder of 16 kHz WAVs>: what each listener hears, and whether it wakes.
    #[test]
    #[ignore]
    fn wake_clips() {
        let Ok(dir) = std::env::var("WAKE_DIR") else { return };
        let real = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("BabySitter");
        crate::hearing::load_from(&real).expect("hearing");
        let keyword = std::env::var("WAKE_KEYWORD").unwrap_or("kari".into());
        let path = std::ffi::CString::new(super::model_dir().to_string_lossy().as_bytes()).unwrap();
        let model = super::Model(unsafe { (super::vosk().unwrap().model_new)(path.as_ptr()) });
        let (mut woke, mut total) = (0, 0);
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wav")).collect();
        files.sort();
        for f in files {
            let pcm: Vec<i16> = crate::hearing::wav_samples(&std::fs::read(&f).unwrap()).iter().map(|v| (v * 32767.0) as i16).collect();
            let mut padded = pcm.clone();
            padded.extend(std::iter::repeat(0i16).take(16000));
            let rec = super::Rec::new(&model);
            let mut heard = vec![];
            for c in padded.chunks(1600) {
                if rec.accept(c) { heard.push(rec.text(0)); }
            }
            heard.push(rec.text(2));
            let heard: Vec<String> = heard.into_iter().filter(|h| !h.is_empty()).collect();
            let vosk_ok = heard.iter().any(|h| super::command_after_keyword(h, &keyword).is_some());
            let careful = crate::hearing::recognize(&super::to_f32(&pcm)).unwrap_or_default();
            let confirm = super::first_word_is_name(&careful, &keyword);
            total += 1;
            if vosk_ok && confirm { woke += 1; }
            println!("{:<34} vosk {:<5} {:?} | parakeet {:<5} {:?}", f.file_name().unwrap().to_string_lossy(), vosk_ok, heard, confirm, careful);
        }
        println!("WOKE {woke} of {total}");
    }
}

#[cfg(test)]
mod spelled_alike {
    use super::*;

    #[test]
    fn the_name_spelled_another_way_still_wakes() {
        let nick = vec!["kari".to_string()];
        for t in ["Carrie, what time is it?", "Hey Carrie, set a timer.", "Hey Carry.", "Okay Carrie, turn it down.", "Kerry, what's the weather?", "Carey."] {
            assert!(first_is_name(t, "kari", &nick), "{t}");
        }
        for t in ["Carry the box upstairs.", "Care about it later.", "Can you help me?", "Gary went home."] {
            assert!(!first_is_name(t, "kari", &nick), "{t}");
        }
        assert_eq!(after_keyword("okay carry turn the volume down", "kari", &nick).as_deref(), Some("turn the volume down"));
        assert_eq!(after_keyword("carry the box upstairs", "kari", &nick), None);
    }
}
