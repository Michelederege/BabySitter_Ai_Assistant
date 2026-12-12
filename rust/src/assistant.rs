//! The conversation: a typed or heard line in, a reply on screen and spoken.
//! Local commands (the time, reminders, timers, goals, memories…) are answered
//! here without the model. Everything else streams from Ollama on this PC.
//! Port of the command path in shell.py.

use crate::commands::{match_quick_command, spoken_clock, spoken_when, strip_typed_name, timer_label, QuickCommand};
use crate::controller::{Controller, Emit};
use crate::deskstore::{add_item, get, load_list, remove_item, save_list, Item};
use crate::phrasing::{rank_texts, spoken_reading, PhraseBook};
use crate::speech;
use crate::timeutil::{iso_seconds, parse_iso};
use chrono::{Duration as CDur, Local};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Replies kept in memory for a glitch report.
const RECENT_KEPT: usize = 5;
const HISTORY_MAX: usize = 20;
const HISTORY_KEEP: usize = 12;
pub const PIN_LIMIT: usize = 12;
const LOCAL: &str = "Read from this PC. The model was not asked.";
const NOT_YET: &str = "That part of BabySitter isn't in this version yet.";
/// How long "undo" still works after a change. Long enough to hear the reply out and answer.
pub const UNDO_SECS: u64 = 30;
/// How long a reminder waits for its title after the question.
const TITLE_WAIT_SECS: u64 = 60;

struct SoftUndo {
    file: String,
    id: String,
    until: Instant,
    /// A goal was just marked done: undo opens it again and takes one off the tally, instead of deleting it.
    reopen_goal: bool,
    /// More entries of the same file made by the same change ("save those sources" keeps several pages).
    also: Vec<String>,
}

/// A change from the PC scan that undo can speak to: a closed app, or a startup item.
enum ScanUndo {
    Closed,
    Startup(String, String),
}

#[derive(Default)]
struct State {
    history: Vec<Value>,
    session_id: String,
    said: String,
    last_reply: Option<(String, String)>,
    full_reply: String,
    more_text: String,
    awaiting_more: bool,
    goals_open: bool,
    goal_last: String,
    soft_undo: Option<SoftUndo>,
    timer_id: String,
    timer_undo_until: Option<Instant>,
    queued_after_load: String,
    queued_question: String,
    rung: HashSet<String>,
    personality: String,
    last_copy: String,
    weekly_offered: bool,
    running_line: String,
    reply: (String, String, String),
    /// Every reply shown since the last fresh start, for Copy all: (heard, spoken, detail).
    transcript: Vec<(String, String, String)>,
    pending_tool: Option<crate::intents::ToolIntent>,
    found_files: Vec<String>,
    found_at: Option<Instant>,
    /// Monitors being watched (Windows numbers). A picture is taken only when you ask.
    watching: Vec<i64>,
    /// A screenshot for the next question only ("what's on my screen").
    pending_images: Vec<String>,
    /// The PC scan's suggestions, one at a time, each waiting for a yes or no.
    suggestions: Vec<crate::pcscan::Suggestion>,
    suggestion_at: usize,
    scan_undo: Option<(ScanUndo, Instant)>,
    scanning: bool,
    /// The command the model worked out, waiting for a yes: (parsed, its sentence).
    suggested: Option<(QuickCommand, String)>,
    /// The newest line sent; a slow suggestion for an older line is dropped.
    latest_line: String,
    /// The last rows read from the linked accounts (the Today page's Inbox).
    inbox_rows: Vec<String>,
    /// The first "what is new" check of this AI session has run.
    google_notified: bool,
    /// The 15-minute checks: while on, and while off (alerts when off).
    google_poll_at: Option<Instant>,
    off_poll_at: Option<Instant>,
    google_week_warned: String,
    /// A Home Assistant command, planned here, waiting for a yes.
    house_command: Option<crate::home::HomeCommand>,
    /// Citations: the usual style, the page waiting for a yes, and the last source (for "now in APA").
    cite_style: String,
    pending_cite: Option<(crate::screen::BrowserPage, String)>,
    last_source: Option<crate::citations::Source>,
    /// What the Citation window shows: its note and the style it was opened in.
    cite_note: String,
    cite_shown: String,
    /// The pages the last web-search answer was built from: (the question, [(title, address)]). Cleared by any other question.
    web_sources: Option<(String, Vec<(String, String)>)>,
    /// Pages "cite your sources" just listed, waiting for "save those sources".
    shown_sources: Vec<crate::citations::Source>,
    shown_sources_for: String,
    /// A reminder saved without a title, waiting for one: (its id, until when).
    title_wanted: Option<(String, Instant)>,
    /// The last few replies and who answered each, for a glitch report. Memory only.
    recent: Vec<Value>,
}

pub struct Assistant {
    pub ctl: Arc<Controller>,
    emit: Emit,
    st: Mutex<State>,
    phrases: Mutex<PhraseBook>,
    ask_cancel: Mutex<Arc<AtomicBool>>,
    asking: Arc<AtomicBool>,
    filler_n: std::sync::atomic::AtomicU64,
    speaking: Arc<AtomicBool>,
}

fn trim_history(h: &mut Vec<Value>) {
    if h.len() > HISTORY_MAX {
        let cut = h.len() - HISTORY_KEEP;
        h.drain(..cut);
    }
}

fn nudge(level: i64, has_rest: bool, fact: &str, weekly: bool) -> String {
    let mut parts = Vec::new();
    if level >= 1 && has_rest {
        parts.push("Say yes to hear the rest.".to_string());
    }
    if level >= 2 && !fact.trim().is_empty() {
        parts.push(format!("A saved fact may matter: {}", fact.trim()));
    }
    if weekly {
        parts.push("The weekly review is ready. Say weekly review.".into());
    }
    parts.join(" ")
}

/// Python's str.title().
fn title_case(s: &str) -> String {
    let mut out = String::new();
    let mut prev = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            if prev { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
            prev = true;
        } else {
            out.push(c);
            prev = false;
        }
    }
    out
}

pub fn weekly_review(memories: &[String], notes: &[String]) -> String {
    let kept: Vec<&str> = memories.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).take(8).collect();
    let recent: Vec<&str> = notes.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).take(5).collect();
    let mut lines = vec!["Here is the week on this PC. No model was loaded for this.".to_string()];
    lines.push(if kept.is_empty() { "No saved facts.".into() } else { format!("Saved facts: {}.", kept.join("; ")) });
    if !recent.is_empty() {
        lines.push(format!("Recent notes: {}.", recent.join("; ")));
    }
    lines.join(" ")
}

fn or_text(s: String, other: &str) -> String {
    if s.is_empty() { other.to_string() } else { s }
}

/// While a reminder waits for its title: a line that is really a command ("what time is it") or a question,
/// so it is handled as usual instead of becoming the title. "No" and "skip" are answers, not requests.
fn looks_like_request(line: &str) -> bool {
    let lower = crate::pyre::squash(&line.to_lowercase());
    if crate::phrasing::spoken_title(line).is_empty() {
        return false;
    }
    // Only commands that steer the conversation skip the title; "check my email later" is a title.
    let steering = ["undo", "hush", "repeat", "help", "time", "next_reminder", "cancel_reminder", "cancel_timer", "timer", "remind",
        "fresh_start", "power_off", "game_mode", "leave_game", "timer_left"];
    if match_quick_command(line).is_some_and(|q| steering.contains(&q.kind.as_str())) {
        return true;
    }
    let first = lower.split_whitespace().next().unwrap_or("");
    let asking = ["what", "what's", "whats", "how", "why", "when", "where", "who", "is", "are", "can", "could", "would", "will", "do", "does", "should"];
    asking.contains(&first) && lower.split_whitespace().count() > 2
}

/// When a reminder rings, said the way it was asked: "10 minutes" for "in 10 minutes", else the clock time.
fn reminder_when_words(due: &str, said: &str) -> String {
    let Some(moment) = parse_iso(due) else { return due.to_string() };
    let relative = crate::pyre::rxi(r"\b(?:in|for)\s+(?:(?:an?|\d+|[a-z]+(?:[ -][a-z]+)?|a couple of)\s+)?(?:half\s+an?\s+)?(?:minutes?|mins?|hours?|hrs?|seconds?|secs?)\b").is_search(said);
    let ahead = (moment - Local::now()).num_seconds() + 1;
    if relative && (1..=12 * 3600).contains(&ahead) {
        let rounded = if ahead >= 60 { ((ahead + 30) / 60) * 60 } else { ahead };
        return timer_label(rounded);
    }
    spoken_when(&moment, None)
}

impl Assistant {
    pub fn new(ctl: Arc<Controller>, emit: Emit) -> Arc<Self> {
        let me = Arc::new(Assistant {
            ctl,
            emit,
            st: Mutex::new(State::default()),
            phrases: Mutex::new(PhraseBook::default()),
            ask_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            asking: Arc::new(AtomicBool::new(false)),
            filler_n: std::sync::atomic::AtomicU64::new(0),
            speaking: Arc::new(AtomicBool::new(false)),
        });
        me.st.lock().personality = crate::personality::session_clause();
        // Weak, so the loop ends with its assistant: an old one (in tests) never rings a newer one's reminder.
        let tick = Arc::downgrade(&me);
        std::thread::Builder::new()
            .name("reminders".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(1000));
                let Some(me) = tick.upgrade() else { break };
                // One bad moment (a damaged reminder, an odd answer from an account) must not end this
                // loop: it used to stop every reminder and alarm until BabySitter was restarted.
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    me.check_reminders();
                    me.account_tick();
                }));
                if r.is_err() {
                    crate::logsetup::error("The reminder check failed once; it carries on.");
                    std::thread::sleep(Duration::from_secs(5));
                }
            })
            .ok();
        me
    }

    fn emit(&self, ev: &str, v: Value) { (self.emit)(ev, v) }
    fn changed(&self, what: &str) { self.emit("changed", json!(what)); }
    pub fn phase(&self, text: &str) { self.emit("phase", json!({"state": self.ctl.state(), "text": text})); }

    pub fn set_reply(&self, heard: &str, spoken: &str, detail: &str) {
        {
            let mut s = self.st.lock();
            s.reply = (heard.into(), spoken.into(), detail.into());
            record_turn(&mut s.transcript, heard, spoken, detail);
        }
        self.emit("reply", json!({"heard": heard, "spoken": spoken, "detail": detail}));
    }

    /// The whole conversation since the last fresh start, as plain text to paste elsewhere.
    pub fn conversation_text(&self) -> String { transcript_text(&self.st.lock().transcript) }

    pub fn current_reply(&self) -> Value {
        let s = self.st.lock();
        json!({"heard": s.reply.0, "spoken": s.reply.1, "detail": s.reply.2})
    }

    pub fn busy(&self) -> bool { self.asking.load(Ordering::SeqCst) }
    pub fn is_speaking(&self) -> bool { self.speaking.load(Ordering::SeqCst) }

    // ---- speaking ---------------------------------------------------------

    pub fn speak(self: &Arc<Self>, text: &str) { self.speak_with(text, false, true); }

    fn speak_with(self: &Arc<Self>, text: &str, queue: bool, remember: bool) {
        let t = text.trim();
        if t.is_empty() {
            return;
        }
        if remember {
            self.st.lock().said = t.to_string();
        }
        let v = crate::voice::speaker();
        if !queue {
            v.stop();
        }
        let prefs = crate::voice::prefs();
        self.speaking.store(true, Ordering::SeqCst);
        self.emit("speaking", json!(true));
        let me = self.clone();
        let done: crate::voice::Done = Box::new(move |finished| {
            if !crate::voice::speaker().speaking() {
                me.speaking.store(false, Ordering::SeqCst);
                me.emit("speaking", json!(false));
                if finished && crate::keyword::running() {
                    // For a few seconds a normal sentence counts without the keyword; after an offer of more, a yes or no does.
                    // A reminder waiting for its title gets a little longer to think of one.
                    let mut secs = me.ctl.settings.lock().followup_seconds;
                    if me.st.lock().title_wanted.is_some() {
                        secs = secs.max(15);
                    }
                    crate::keyword::expect_followup(secs);
                    let st = me.st.lock();
                    crate::keyword::expect_yes_no(st.awaiting_more || st.pending_tool.is_some() || st.suggestion_at < st.suggestions.len());
                }
            }
        });
        v.say(t, &prefs, !queue, None, Some(done));
    }

    /// Stop talking and stop the reply being written.
    pub fn stop(&self) {
        crate::voice::speaker().stop();
        self.ask_cancel.lock().store(true, Ordering::SeqCst);
        self.speaking.store(false, Ordering::SeqCst);
        self.emit("speaking", json!(false));
    }

    // ---- the conversation record -------------------------------------------

    fn note_local(&self, user: &str, assistant: &str) { self.remember_exchange(user, assistant); }

    fn remember_exchange(&self, user: &str, assistant: &str) {
        if user.is_empty() && assistant.is_empty() {
            return;
        }
        let save = self.ctl.settings.lock().save_conversations;
        let mut s = self.st.lock();
        if !user.is_empty() {
            s.history.push(json!({"role": "user", "content": user}));
        }
        if !assistant.is_empty() {
            s.history.push(json!({"role": "assistant", "content": assistant}));
        }
        trim_history(&mut s.history);
        if !save {
            return;
        }
        if s.session_id.is_empty() {
            s.session_id = crate::sessions::begin_session();
        }
        let id = s.session_id.clone();
        drop(s);
        crate::sessions::append_turn(&id, user, assistant);
        self.changed("history");
    }

    /// Keeps a reply for a glitch report (the last few, in memory only).
    fn record(&self, mut v: Value) {
        v["time"] = json!(Local::now().format("%H:%M:%S").to_string());
        let mut s = self.st.lock();
        s.recent.push(v);
        let cut = s.recent.len().saturating_sub(RECENT_KEPT);
        s.recent.drain(..cut);
    }

    /// Saves a glitch report with the last few replies and who answered each. Returns the file
    /// and how many replies it holds.
    pub fn glitch_report(&self, note: &str) -> Result<(std::path::PathBuf, usize), String> {
        let recent = self.st.lock().recent.clone();
        let path = crate::report::glitch(&self.ctl, note, &recent)?;
        crate::logsetup::info(format!("Glitch report saved with {} replies.", recent.len()));
        Ok((path, recent.len()))
    }

    fn local(self: &Arc<Self>, heard: &str, speech: &str, detail: &str) {
        self.record(json!({"by": "BabySitter itself, without the AI (a command or a fixed answer)", "heard": heard, "spoken": speech, "detail": detail}));
        self.set_reply(heard, speech, detail);
        self.note_local(heard, speech);
        self.speak(speech);
    }

    fn last_role(&self, role: &str) -> String {
        self.st
            .lock()
            .history
            .iter()
            .rev()
            .find(|i| i.get("role").and_then(Value::as_str) == Some(role))
            .and_then(|i| i.get("content").and_then(Value::as_str))
            .unwrap_or("")
            .to_string()
    }

    pub fn fresh_start(&self) {
        let mut s = self.st.lock();
        s.history.clear();
        s.transcript.clear();
        s.full_reply.clear();
        s.more_text.clear();
        s.queued_question.clear();
        s.awaiting_more = false;
        s.session_id.clear();
        drop(s);
        self.ctl.remember("Fresh start. The conversation context was cleared.");
    }

    // ---- a line in -----------------------------------------------------------

    /// A typed (or heard) line.
    pub fn on_line(self: &Arc<Self>, raw: &str) {
        let mut text = raw.trim().to_string();
        if text.is_empty() {
            self.set_reply("nothing", "Type something first.", "Nothing was sent.");
            return;
        }
        let keyword = self.ctl.settings.lock().keyword.clone();
        text = strip_typed_name(&text, &keyword);
        let nick = crate::personality::persona_name();
        if !nick.is_empty() {
            text = strip_typed_name(&text, &nick);
        }
        // Speech slips ("opened PCB Map", "set a timer four 10 minutes"): the mended line, but only
        // when it is a command. Everything else goes on as it was said.
        text = crate::commands::as_heard(&text, &[keyword.as_str(), nick.as_str()]);
        self.st.lock().latest_line = text.clone();
        if match_quick_command(&text).is_some_and(|q| q.kind == "undo") {
            self.st.lock().title_wanted = None;
            crate::keyword::expect_any_line(false);
            self.undo();
            return;
        }
        // A reminder just asked for its title: this line is the title, unless it is a command or a question.
        let wanted = self.st.lock().title_wanted.take();
        crate::keyword::expect_any_line(false);
        if let Some((id, _)) = wanted.filter(|w| Instant::now() <= w.1 && !w.0.is_empty()) {
            if !looks_like_request(&text) {
                self.name_reminder(&id, &text);
                return;
            }
        }
        // A scan suggestion waits for one yes or no; anything else drops the rest.
        let suggesting = {
            let st = self.st.lock();
            st.suggestion_at < st.suggestions.len()
        };
        if suggesting {
            if let Some(answer) = crate::intents::suggestion_answer(&text) {
                self.answer_suggestion(answer == "yes", &text);
                return;
            }
            self.st.lock().suggestions.clear();
            crate::keyword::expect_yes_no(self.st.lock().awaiting_more);
        }
        // An offered tool waits for one yes or no; anything else drops the offer.
        let pending = self.st.lock().pending_tool.take();
        if let Some(intent) = pending {
            if let Some(answer) = crate::intents::suggestion_answer(&text) {
                self.answer_tool(intent, answer == "yes", &text);
                return;
            }
        }
        let awaiting = self.st.lock().awaiting_more;
        if awaiting {
            match speech::more_answer(&text) {
                Some("yes") => {
                    self.read_the_rest();
                    return;
                }
                Some("no") => {
                    self.clear_more();
                    self.phase("Okay. I'll stop there.");
                    return;
                }
                _ => self.clear_more(),
            }
        }
        self.send_heard(&text, false);
    }

    fn clear_more(&self) {
        let mut s = self.st.lock();
        s.awaiting_more = false;
        s.more_text.clear();
    }

    fn read_the_rest(self: &Arc<Self>) {
        let (rest, full, heard) = {
            let s = self.st.lock();
            (s.more_text.clone(), s.full_reply.clone(), s.running_line.clone())
        };
        self.clear_more();
        if rest.is_empty() {
            self.phase("There isn't any more to read.");
            return;
        }
        self.set_reply(&heard, &rest, &full);
        self.speak(&rest);
    }

    // ---- the keyword ------------------------------------------------------

    /// Start or stop listening for the keyword, by the setting (only while the AI is on).
    pub fn sync_keyword(self: &Arc<Self>) {
        let (on, keyword, mic, extras) = {
            let s = self.ctl.settings.lock();
            (s.keyword_listening, s.keyword.clone(), s.microphone.clone(), crate::keyword::Extras::from_settings(&s))
        };
        if !on || self.ctl.state() != "on" {
            crate::keyword::stop();
            return;
        }
        let me = self.clone();
        let on_phrase: crate::keyword::OnPhrase = Arc::new(move |vosk, clip, keyword| {
            let me = me.clone();
            std::thread::spawn(move || me.on_voice_phrase(&vosk, clip, keyword));
        });
        let me2 = self.clone();
        let on_status: crate::keyword::OnStatus = Arc::new(move |status| {
            if status == "talk_over" {
                // Heard over the voice (echo subtraction and talk-over both on): stop talking.
                crate::voice::speaker().stop();
                me2.phase("Stopped. I heard you over the voice.");
            }
            me2.emit("keyword", json!(status));
        });
        if let Err(e) = crate::keyword::start(&keyword, &mic, extras, on_phrase, on_status) {
            self.emit("keyword", json!("error"));
            self.phase(&format!("Keyword listening is off: {e}"));
        }
    }

    /// A line from the keyword listener (or a follow-up said without it).
    pub fn on_voice_phrase(self: &Arc<Self>, vosk: &str, clip: Vec<f32>, from_keyword: bool) {
        let local = |t: &str| crate::commands::match_quick_command(t).is_some() || crate::intents::match_tool(t).is_some();
        let words = |t: &str| crate::pyre::words(&t.to_lowercase()).len();
        let plain = |t: &str| crate::pyre::words(&t.to_lowercase()).join(" ");
        // Heard again with Parakeet; the line that is a real command wins (merge_lines in hearing.py).
        let careful = if !clip.is_empty() && crate::hearing::missing().is_none() {
            self.phase("Turning speech into text on this PC.");
            crate::hearing::recognize(&clip).unwrap_or_default()
        } else {
            String::new()
        };
        let (k, h) = (vosk.trim().to_string(), careful.trim().to_string());
        let text = match (local(&h), local(&k)) {
            (true, true) if plain(&h) != plain(&k) => if words(&h) > words(&k) { h } else { k },
            (true, false) => h,
            (false, true) => k,
            _ if !h.is_empty() && !crate::hearing::hallucinated(&h) => h,
            _ => k,
        };
        if text.is_empty() {
            self.set_reply("(nothing caught)", "I didn't catch that.", "Nothing was sent.");
            return;
        }
        if crate::speech::is_filler_sound(&text) {
            self.phase(&format!("Heard only a sound ({text}). Nothing was sent."));
            return;
        }
        let text = if from_keyword {
            let keyword = self.ctl.settings.lock().keyword.clone();
            let stripped = crate::keyword::strip_wake(&text, &keyword);
            if stripped.is_empty() { text } else { stripped }
        } else {
            text
        };
        crate::keyword::expect_followup(0);
        self.on_line(&text);
    }

    /// Talk was let go: read the recording and handle the words like a typed line.
    pub fn on_recording(self: &Arc<Self>, samples: Vec<f32>) {
        if samples.len() < 16000 * 3 / 10 {
            self.phase("Hold Talk while you speak, then let go.");
            return;
        }
        if crate::hearing::dead_silence(&samples) {
            self.set_reply("", "The microphone sends only silence.", "Pick another microphone in Settings, Voice, or check that it isn't muted in Windows.");
            return;
        }
        self.phase("Listening done. Reading what you said…");
        let started = std::time::Instant::now();
        match crate::hearing::recognize(&samples) {
            Ok(text) if !text.trim().is_empty() && !crate::hearing::hallucinated(&text) => {
                crate::logsetup::info(format!("Heard {:.1} s of speech in {:.2} s", samples.len() as f64 / 16000.0, started.elapsed().as_secs_f64()));
                self.on_line(&text);
            }
            Ok(_) => self.phase("I didn't catch that. Hold Talk and try again."),
            Err(e) => self.set_reply("", "I can't hear right now.", &e),
        }
    }

    fn send_heard(self: &Arc<Self>, text: &str, skip_quick: bool) {
        if !skip_quick && self.run_quick(text) {
            return;
        }
        if !skip_quick {
            // A new question for the AI on its own: the last search's pages are no longer behind the answer.
            self.st.lock().web_sources = None;
        }
        let state = self.ctl.state();
        if state == "game" {
            self.st.lock().queued_after_load = text.to_string();
            let mode = self.ctl.reply_mode();
            let gb = ((mode.vram_mib as f64) / 1024.0).round().max(1.0);
            self.set_reply(
                text,
                "Loading the model again. I'll send this when it says On.",
                &format!("Game mode is ending. It needs about {gb} GB of video memory."),
            );
            self.ctl.wake();
            return;
        }
        if state != "on" {
            if state == "off" || state == "starting" || self.ctl.busy() {
                self.st.lock().queued_after_load = text.to_string();
                self.set_reply(text, "Loading the model. I'll send this when it says On.", "Nothing was sent yet.");
                if state == "off" && !self.ctl.busy() {
                    self.ctl.turn_on(false, "");
                }
                return;
            }
            if state == "game" {
                self.set_reply(text, "Game mode is on, so the AI is resting to keep the graphics card free.",
                    "Press \"Load the brain again\" at the bottom, then ask again. Reminders, timers and the time still work. Nothing was sent.");
            } else {
                self.set_reply(text, "The AI needs you before it can answer.",
                    "Press \"Turn the AI on\" at the bottom to try again. If it fails again, Settings, This PC shows what went wrong. Nothing was sent.");
            }
            return;
        }
        // Lethal appliance internals get BabySitter's own answer, never a model's.
        if let Some((speech, detail)) = crate::electronics::lethal_refusal(text) {
            self.local(text, &speech, &detail);
            return;
        }
        // Claim the model before anything else, so two lines sent together never both go.
        if self.asking.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            self.st.lock().queued_question = text.to_string();
            self.phase(&format!("I'll ask this next: {}", text.chars().take(80).collect::<String>()));
            return;
        }
        self.ask(text);
    }

    /// The AI's state changed. A line that waited for the model is sent now.
    pub fn on_state(self: &Arc<Self>, state: &str) {
        if state == "on" {
            crate::hearing::choose(&self.ctl.settings.lock().hearing_engine.clone());
            crate::hearing::warm();
            crate::voice::allow_natural();
            self.sync_keyword();
            let queued = std::mem::take(&mut self.st.lock().queued_after_load);
            let had_queued = !queued.is_empty();
            if had_queued {
                let me = self.clone();
                std::thread::spawn(move || me.send_heard(&queued, true));
            }
            let linked = { let st = self.ctl.settings.lock(); st.google_enabled || st.microsoft_enabled };
            let first = !std::mem::replace(&mut self.st.lock().google_notified, true);
            // A question that waited for the model goes first; the mail check doesn't talk over its answer.
            if linked && first && !had_queued {
                self.start_google("both", false, true, false);
            }
            self.st.lock().google_poll_at = Some(Instant::now());
        } else if state == "off" || state == "game" {
            if state == "off" {
                self.st.lock().google_notified = false;
            }
            self.st.lock().off_poll_at = Some(Instant::now());
            crate::hearing::stop();
            crate::hearing::release();
            crate::voice::release_engines();
            crate::keyword::stop();
            self.ask_cancel.lock().store(true, Ordering::SeqCst);
            let q = std::mem::take(&mut self.st.lock().queued_question);
            if !q.is_empty() {
                self.phase(&format!("Not sent, because the AI isn't on now: {}", q.chars().take(80).collect::<String>()));
            }
        }
    }

    fn send_queued(self: &Arc<Self>) -> bool {
        let q = std::mem::take(&mut self.st.lock().queued_question);
        if q.is_empty() {
            return false;
        }
        if self.ctl.state() != "on" {
            self.phase(&format!("Not sent, because the AI isn't on now: {}", q.chars().take(80).collect::<String>()));
            return false;
        }
        if self.asking.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            self.st.lock().queued_question = q;
            return false;
        }
        self.clear_more();
        self.set_reply(&q, "Sending it to the model on this PC.", "");
        self.ask(&q);
        true
    }

    // ---- the model -------------------------------------------------------------

    fn facts_for(&self, text: &str) -> Vec<String> {
        let items: Vec<String> = load_list("memory.json").iter().map(|i| get(i, "text")).collect();
        rank_texts(text, &items, 2)
    }

    fn ask(self: &Arc<Self>, heard: &str) {
        let previous = self.last_role("assistant");
        let previous_q = self.last_role("user");
        // "Go on" after a reply becomes an explicit request to continue; any other line is sent as it is.
        let go_on = speech::go_on_prompt(heard, &previous);
        let prompt = if go_on.is_empty() { heard.to_string() } else { go_on };
        let mut history = self.st.lock().history.clone();
        // Electronics and PCB questions borrow Expert when the graphics card is free.
        let (mode, swap_note) = self.ctl.mode_for_question(crate::prompt::is_expert(&prompt, &history));
        // A picture asked for once, or the watched monitors taken now (in memory only).
        let mut images = std::mem::take(&mut self.st.lock().pending_images);
        let mut shots: Vec<(Vec<u8>, String)> = Vec::new();
        if images.is_empty() && !self.st.lock().watching.is_empty() {
            let (chosen, _) = self.pick_monitors("");
            // Room for the words read off the screen is kept back from the picture.
            let budget = (1400u32.max(mode.num_ctx.saturating_sub(1700))) / chosen.len().max(1) as u32;
            for m in &chosen {
                let Some(pic) = crate::screen::grab(m) else { continue };
                let (w, h) = crate::screen::fit_screenshot(pic.width, pic.height, mode.image_edge, budget);
                images.push(crate::screen::png_base64(&crate::screen::scaled(&pic, w, h)));
                shots.push((crate::screen::png(&pic), m.label()));
            }
            if !shots.is_empty() {
                // The picture and its words take the room; the last two exchanges stay.
                history = history[history.len().saturating_sub(4)..].to_vec();
                self.phase("Reading the monitor you're watching.");
            }
        }
        let tech = crate::prompt::is_expert(&prompt, &history);
        let facts = self.facts_for(&prompt);
        // The tone ratings and the persona, fixed for this session (persona changes apply at once).
        let personality = self.st.lock().personality.clone();
        let copy_wanted = crate::writing::wants_copy_text(&prompt);
        let note = if copy_wanted { crate::writing::copy_format().to_string() } else { String::new() };
        // The Google Doc being written joins a writing question; it is read on the ask thread.
        let keep = self.ctl.ollama.on_keep_alive();
        let (model, num_ctx, num_batch) = (mode.model, mode.num_ctx as i64, mode.num_batch as i64);
        let settings_now = self.ctl.settings.lock().clone();
        let front = if settings_now.google_enabled { crate::platform::foreground_window_title() } else { String::new() };
        let make_body = {
            let prompt = prompt.clone();
            move |extra: &str| {
                let joined = [note.as_str(), extra].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join("\n");
                crate::prompt::chat_body(model, &prompt, num_ctx, &history, keep, Some(num_batch), &facts, &personality, &joined)
            }
        };
        let cancel = Arc::new(AtomicBool::new(false));
        *self.ask_cancel.lock() = cancel.clone();
        self.asking.store(true, Ordering::SeqCst); // already claimed by the caller; kept for clarity
        self.st.lock().running_line = heard.to_string();
        crate::voice::speaker().stop();
        self.set_reply(heard, "", "Thinking on this PC…");
        self.emit("thinking", json!(true));
        if let Some(n) = &swap_note { self.phase(n); }
        self.cue_filler(&cancel);
        let me = self.clone();
        let heard = heard.to_string();
        std::thread::Builder::new()
            .name("ask".into())
            .spawn(move || {
                let mut text = String::new();
                let mut lead: Option<String> = None;
                let ollama = me.ctl.ollama.clone();
                let writing = if settings_now.google_enabled && crate::accounts::draft_wanted(&prompt, &front) {
                    let limit = if num_ctx <= 4096 { 1600 } else if num_ctx >= 16000 { 7000 } else { 4000 };
                    match crate::accounts::open_draft(&settings_now, &front, limit as usize, false) {
                        Ok(Some((_, note))) => note,
                        _ => crate::accounts::writing_miss(&prompt),
                    }
                } else {
                    String::new()
                };
                // The current project's notes, when they bear on this question.
                let limit = if num_ctx <= 4096 { 800 } else if num_ctx >= 16000 { 3000 } else { 1600 };
                let notes = crate::projnotes::prompt_note(&crate::sources::current_project(), &prompt, tech, limit);
                // A saved datasheet the question names (or "the datasheet"): its matching pages go along.
                let sheet_limit = if num_ctx <= 4096 { 1500 } else if num_ctx >= 16000 { 6000 } else { 3000 };
                let sheet = crate::datasheets::prompt_note(&prompt, sheet_limit).map(|(_, n)| n).unwrap_or_default();
                let writing = [writing, notes, sheet].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
                let mut body = make_body(&writing);
                // Who answers, for a glitch report.
                let started = Instant::now();
                let by = format!(
                    "the AI: {model} (level {}), thinking {}, room for {num_ctx} tokens{}",
                    mode.label,
                    if body["think"].as_bool().unwrap_or(false) { "on" } else { "off" },
                    match images.len() { 0 => String::new(), n => format!(", with {n} picture(s)") }
                );
                let sent = if prompt != heard { prompt.clone() } else { String::new() };
                if let Some(last) = body["messages"].as_array_mut().and_then(|m| m.last_mut()) {
                    if !shots.is_empty() {
                        // The watched monitor's words, read by Windows here, off the window's thread.
                        let limit = if mode.num_ctx <= 4096 { 2600 } else { 7000 } / shots.len();
                        let notes: Vec<String> = shots
                            .iter()
                            .map(|(png, label)| match crate::screen::read_text(png) {
                                Ok(lines) => crate::screen::screen_note(label, &crate::screen::relevant_text(&lines, &prompt, limit)),
                                Err(_) => format!("The picture is {label}. Windows couldn't read its text, so go by the picture."),
                            })
                            .collect();
                        let content = last["content"].as_str().unwrap_or("").to_string();
                        last["content"] = json!(format!("{}\n\nMy question about that screen: {content}", notes.join("\n\n")));
                    }
                    if !images.is_empty() {
                        last["images"] = json!(images);
                    }
                }
                drop(shots);
                let res = ollama.stream_chat(&body, &cancel, |piece| {
                    text.push_str(piece);
                    let shown = speech::strip_thinking(&text);
                    me.emit("piece", json!({"heard": heard, "text": shown}));
                    if lead.is_none() && !tech {
                        if let Some(l) = speech::closed_lead(&shown) {
                            if speech::lead_allowed(&l, &previous) {
                                me.speak(&l);
                                lead = Some(l);
                            }
                        }
                    }
                    !cancel.load(Ordering::SeqCst)
                });
                me.asking.store(false, Ordering::SeqCst);
                me.emit("thinking", json!(false));
                let by = format!("{by}, {:.1} seconds", started.elapsed().as_secs_f64());
                if cancel.load(Ordering::SeqCst) {
                    if let Some(said) = &lead {
                        me.remember_exchange(&heard, said);
                    }
                    me.record(json!({"by": by, "heard": heard, "sent": sent, "spoken": lead.clone().unwrap_or_default(),
                        "answer": speech::strip_thinking(&text), "note": "Stopped before the answer was finished."}));
                    me.phase("Stopped.");
                    return;
                }
                match res {
                    Err(e) => {
                        me.set_reply(&heard, "The model did not answer.", &e.0);
                        me.record(json!({"by": by, "heard": heard, "sent": sent, "spoken": "The model did not answer.", "note": e.0}));
                        me.send_queued();
                    }
                    Ok(()) => {
                        let reply = speech::unrepeated(&speech::strip_thinking(&text), &previous, &prompt, &previous_q);
                        me.asked(&heard, &reply, lead, tech, copy_wanted);
                        let (_, spoken, detail) = me.st.lock().reply.clone();
                        me.record(json!({"by": by, "heard": heard, "sent": sent, "spoken": spoken, "answer": reply, "detail": detail}));
                    }
                }
            })
            .ok();
    }

    /// A second look at an electronics answer's numbers, by the model that's already loaded (no
    /// other model is loaded for it, so nothing is swapped out). It runs after the answer is said;
    /// anything it flags is added to the details, and said briefly. A newer answer wins: the
    /// result is dropped if another reply has replaced this one.
    fn second_look(self: &Arc<Self>, heard: &str, reply: &str) {
        let mode = self.ctl.reply_mode();
        let keep = self.ctl.ollama.on_keep_alive();
        let (me, heard, reply) = (self.clone(), heard.to_string(), reply.to_string());
        std::thread::spawn(move || {
            // Not while a game has the AI in system memory: it would hold up the next question.
            if me.ctl.state() != "on" || crate::ollama::memory_only() { return; }
            me.phase("Taking a second look at the numbers…");
            let schema = json!({"type": "object", "properties": {"wrong": {"type": "array", "items": {"type": "object",
                "properties": {"said": {"type": "string"}, "correct": {"type": "string"}, "why": {"type": "string"}},
                "required": ["said", "correct", "why"]}}}, "required": ["wrong"]});
            let system = "You check the numbers in an electronics answer. Work out each number again from the question's own values with the standard formula, step by step in your head. List only numbers that are clearly wrong: what the answer said, the correct value with units, and one short reason. Ratings, typical values and rules of thumb that are reasonable are not wrong. If you are not sure, leave it out. If nothing is wrong, give an empty list.";
            let prompt = format!("Question: {heard}\n\nAnswer to check:\n{reply}");
            let res = me.ctl.ollama.ask_json_with(mode.model, system, &prompt, mode.num_ctx, &schema, Some(mode.num_batch), 400, keep, std::time::Duration::from_secs(150));
            let current = { let s = me.st.lock(); s.full_reply == reply && s.reply.0 == heard };
            if !current { return; }
            let flagged: Vec<String> = match res {
                Ok(m) => m.get("wrong").and_then(Value::as_array).map(|a| a.iter().filter_map(|w| {
                    let said = w.get("said").and_then(Value::as_str).unwrap_or("").trim();
                    let right = w.get("correct").and_then(Value::as_str).unwrap_or("").trim();
                    let why = w.get("why").and_then(Value::as_str).unwrap_or("").trim();
                    (!said.is_empty() && !right.is_empty() && said.to_lowercase() != right.to_lowercase())
                        .then(|| format!("• It said {said}; the second look says {right}. {why}"))
                }).collect()).unwrap_or_default(),
                Err(e) => {
                    crate::logsetup::info(format!("Second look skipped: {}", e.0));
                    me.phase("");
                    return;
                }
            };
            let (h, spoken, detail) = me.st.lock().reply.clone();
            if flagged.is_empty() {
                me.set_reply(&h, &spoken, &format!("{detail}\n\nSecond look: the numbers hold up."));
                me.phase("Second look: the numbers hold up.");
            } else {
                let n = flagged.len();
                me.set_reply(&h, &spoken, &format!("{detail}\n\nSecond look, by the same model, so check these against a datasheet or a calculator:\n{}", flagged.join("\n")));
                me.phase("");
                if !me.busy() {
                    // Queued after the answer, never cutting it off.
                    me.speak_with(&format!("A second look flagged {} in that answer. It's in the details.", if n == 1 { "one number".to_string() } else { format!("{n} numbers") }), true, false);
                }
            }
        });
    }

    fn asked(self: &Arc<Self>, heard: &str, reply: &str, early: Option<String>, tech: bool, copy_wanted: bool) {
        let had_marks = reply.to_lowercase().contains("<copy>");
        let (mut copy_text, mut reply) = crate::writing::split_copy(reply);
        if !copy_wanted && !had_marks {
            copy_text.clear();
        }
        let (level, copy_on, last_weekly) = {
            let s = self.ctl.settings.lock();
            (s.proactivity, s.copy_suggestions, s.last_weekly_review.clone())
        };
        if level < 3 {
            reply = speech::trim_closing_question(&speech::trim_closing_offer(&reply));
        }
        let (spoken, rest) = speech::voice_and_rest(&reply, tech);
        let mut spoken = if !spoken.is_empty() {
            spoken
        } else {
            early.clone().unwrap_or_else(|| "I don't have an answer for that.".into())
        };
        self.st.lock().last_copy = copy_text.clone();
        if !copy_text.is_empty() && copy_on && crate::platform::set_clipboard(&copy_text) {
            spoken = format!("{spoken} It's copied.");
        }
        if !heard.is_empty()
            && crate::wishlist::looks_like_request(heard)
            && crate::wishlist::reply_says_cannot(&reply)
            && self.save_request(heard)
        {
            spoken = format!("{spoken} I've saved that to your requests.");
        }
        // Electronics numbers: BabySitter's own sum is checked against the answer before anything
        // is said, and the details say where the numbers came from.
        let mut origin = String::new();
        let mut look_again = false;
        if tech && !heard.is_empty() {
            match crate::electronics::calculation(heard) {
                Some(calc) => {
                    origin = format!("Where the numbers came from: BabySitter worked this out on this PC: {calc}");
                    if let crate::electronics::NumberCheck::Differs(right) = crate::electronics::check_numbers(heard, &reply, &calc) {
                        spoken = format!("{spoken} One correction: by my own calculation, it's {right}.");
                        origin = format!("The AI's figure didn't match BabySitter's calculation, so trust the calculation. {origin}");
                    }
                }
                None if crate::electronics::has_values(&reply) => {
                    origin = if crate::datasheets::sheet_for(heard).is_some() {
                        "Where the numbers came from: the AI, reading the datasheet you saved. Check values that matter against it.".into()
                    } else {
                        "Where the numbers came from: the AI's memory, not a calculation. Check values that matter against the datasheet.".into()
                    };
                    look_again = self.ctl.settings.lock().double_check_numbers;
                }
                None => {}
            }
        }
        let remembered = or_text(speech::remembered_reply(&reply, 900), &spoken);
        self.remember_exchange(heard, &remembered);
        let fact = if level >= 2 { self.facts_for(heard).into_iter().next().unwrap_or_default() } else { String::new() };
        let mut weekly = false;
        {
            let mut s = self.st.lock();
            s.last_reply = Some((or_text(spoken.chars().take(80).collect(), "Reply"), reply.clone()));
            s.full_reply = reply.clone();
            s.more_text = rest.clone();
            s.awaiting_more = level >= 1 && !rest.is_empty();
            if level >= 3 && !s.weekly_offered {
                let due = chrono::NaiveDate::parse_from_str(last_weekly.trim(), "%Y-%m-%d")
                    .map(|d| (Local::now().date_naive() - d).num_days() >= 7)
                    .unwrap_or(true);
                if due {
                    weekly = true;
                    s.weekly_offered = true;
                }
            }
        }
        let note = nudge(level, !rest.is_empty(), &fact, weekly);
        let mut detail = if tech { speech::strip_thinking(&reply).trim().to_string() } else { speech::unread_detail(&spoken, &reply) };
        if !copy_text.is_empty() {
            let wh = if copy_on { "On the clipboard, ready to paste with Ctrl+V:" } else { "Say copy that, or press Copy, to copy just this:" };
            detail = format!("{wh}\n\n{copy_text}");
        }
        if !note.is_empty() {
            detail = if detail.is_empty() { note } else { format!("{detail}\n\n{note}") };
        }
        if let Some(sheet) = crate::datasheets::sheet_for(heard) {
            origin = [origin, format!("Used your datasheet: {sheet}.")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
        }
        if !origin.is_empty() {
            detail = if detail.is_empty() { origin } else { format!("{detail}\n\n{origin}") };
        }
        self.set_reply(heard, &spoken, &detail);
        if look_again {
            self.second_look(heard, &reply);
        }
        match early {
            Some(l) => {
                let extra = speech::rest_after_lead(&l, &spoken);
                self.st.lock().said = spoken.clone();
                if !extra.trim().is_empty() {
                    self.speak_with(&extra, true, false);
                }
            }
            None => self.speak(&spoken),
        }
        self.send_queued();
    }

    // ---- local commands ----------------------------------------------------------

    fn run_quick(self: &Arc<Self>, text: &str) -> bool {
        if self.st.lock().goals_open {
            if let Some(f) = crate::goals::goal_followup(text) {
                self.apply_goal(&f, text);
                return true;
            }
        }
        // Resetting a phone: the built-in, checked guide. It works with the AI off too.
        // A reminder or a note about it ("remind me to reset my phone") stays a command.
        if match_quick_command(text).is_none() {
            let history = self.st.lock().history.clone();
            if let Some((speech, detail)) = crate::phonereset::answer(text, &history) {
                self.st.lock().goals_open = false;
                self.local(text, &speech, &detail);
                return true;
            }
        }
        // A program on your list: "open PCBMap".
        if let Some(q) = crate::launcher::command(text) {
            self.st.lock().goals_open = false;
            match crate::launcher::launch(&q.detail) {
                Ok(name) => self.local(text, &format!("Alright, opening {name}."), "From your list of programs in Settings, This PC."),
                Err(e) => self.local(text, &e, "Settings, This PC lists the programs I can open."),
            }
            return true;
        }
        if let Some(answer) = crate::launcher::not_listed(text) {
            self.st.lock().goals_open = false;
            self.local(text, &answer, "Settings, This PC lists the programs I can open.");
            return true;
        }
        if let Some(q) = crate::sources::command(text) {
            self.st.lock().goals_open = false;
            self.do_sources(&q, text);
            return true;
        }
        match match_quick_command(text) {
            Some(q) if q.kind == "undo" => false,
            Some(q) => self.do_quick(&q, text),
            None => {
                self.st.lock().goals_open = false;
                if self.st.lock().last_source.is_some() {
                    let lower = crate::commands::strip_lead(text).to_lowercase();
                    let words: Vec<&str> = lower.split(|c: char| !(c.is_ascii_alphanumeric() || c == '\'')).filter(|w| !w.is_empty()).collect();
                    let style = crate::citations::restyle_command(&words.join(" "));
                    if !style.is_empty() {
                        self.restyle(&style);
                        return true;
                    }
                }
                match crate::intents::match_tool(text) {
                    Some(intent) => {
                        self.offer_tool(intent, text);
                        true
                    }
                    None => self.maybe_house(text) || self.maybe_suggest(text),
                }
            }
        }
    }

    /// A switch or music command, said by you. Planned here, done only after your yes.
    fn maybe_house(self: &Arc<Self>, text: &str) -> bool {
        if crate::home::parse_house(text).is_none() {
            return false;
        }
        let (base, music) = {
            let s = self.ctl.settings.lock();
            (s.home_url.clone(), s.home_music_entity.clone())
        };
        if base.is_empty() || !crate::home::has_token() {
            return false; // no house set up: the words go to the model as an ordinary question
        }
        self.set_reply(text, "Looking in Home Assistant…", "Only your own network. Nothing changes until you say yes.");
        let me = self.clone();
        let heard = text.to_string();
        std::thread::spawn(move || {
            let token = crate::home::load_token();
            let planned = crate::home::list_entities(&base, &token).map(|e| crate::home::plan(&heard, &e, &music));
            match planned {
                Err(e) => me.local(&heard, &e, ""),
                Ok(None) => me.local(&heard, "I couldn't find that in Home Assistant. Nothing was changed.", ""),
                Ok(Some(c)) => {
                    let intent = crate::intents::ToolIntent { kind: "home".into(), action_id: String::new(), query: c.entity_id.clone(), ask: c.ask(), summary: String::new() };
                    me.st.lock().house_command = Some(c);
                    me.offer_tool(intent, &heard);
                }
            }
        });
        true
    }

    /// No command matched, but it sounds like one: the model on this PC says which command
    /// it means. Only a reminder, timer, fact, goal or journal task is offered, after a yes.
    fn maybe_suggest(self: &Arc<Self>, text: &str) -> bool {
        if self.ctl.state() != "on" || !crate::suggest::looks_like_action(text) {
            return false;
        }
        if self.asking.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return false;
        }
        self.st.lock().latest_line = text.to_string();
        self.set_reply(text, "Working out what you'd like done…", "On this PC. Nothing is done until you say yes.");
        self.emit("thinking", json!(true));
        let me = self.clone();
        let heard = text.to_string();
        std::thread::spawn(move || {
            let mode = me.ctl.reply_mode();
            let found = crate::suggest::suggest(&me.ctl.ollama, mode.model, &heard, mode.num_ctx, Some(mode.num_batch));
            me.emit("thinking", json!(false));
            me.asking.store(false, Ordering::SeqCst);
            if me.st.lock().latest_line != heard {
                return; // something newer was said meanwhile
            }
            match found {
                None => me.send_heard(&heard, true),
                Some((command, parsed)) => {
                    let ask = crate::suggest::confirm_line(&parsed, None);
                    me.st.lock().suggested = Some((parsed.clone(), command.clone()));
                    let intent = crate::intents::ToolIntent { kind: "command".into(), action_id: parsed.kind.clone(), query: command, ask, summary: String::new() };
                    me.offer_tool(intent, &heard);
                }
            }
        });
        true
    }

    // ---- tools: offered, then done after one yes ------------------------------

    fn offer_tool(self: &Arc<Self>, mut intent: crate::intents::ToolIntent, text: &str) {
        match intent.kind.as_str() {
            "refuse" => {
                self.set_reply(text, &intent.ask, "Nothing was sent.");
                self.speak(&intent.ask);
                return;
            }
            "set_town" => {
                let place = match crate::weather::clean_place(&intent.query) {
                    Ok(p) => title_case(&p),
                    Err(e) => {
                        self.local(text, &e, "Nothing was saved.");
                        return;
                    }
                };
                self.ctl.settings.lock().weather_place = place.clone();
                self.ctl.save();
                let speech = format!("Got it, {place}. Ask me for the weather any time.");
                self.set_reply("town", &speech, "Saved on this PC. It is sent only when you ask for the weather and say yes.");
                self.speak(&speech);
                return;
            }
            "weather" if intent.query.is_empty() => {
                let place = self.ctl.settings.lock().weather_place.clone();
                if place.is_empty() {
                    let speech = "Which town? Say, my town is, and the name. I'll remember it.";
                    self.set_reply("weather", speech, "Nothing was sent.");
                    self.speak(speech);
                    return;
                }
                intent.ask = format!("Check the weather for {place}? The town name goes to Open-Meteo.");
                intent.query = place;
            }
            "social" => {
                if !self.ctl.settings.lock().social_search_enabled {
                    self.local(text, "Social search is off. Turn it on in Settings. Nothing was sent.", "Settings, Accounts and home: public social search.");
                    return;
                }
                if !crate::social::has_key() {
                    self.local(text, "Save a ScrapeCreators key in Settings first. Nothing was sent.", "Settings, Accounts and home: ScrapeCreators key.");
                    return;
                }
                if let Err(e) = crate::social::prepare(&intent.action_id, &intent.query) {
                    self.local(text, &e, "Nothing was sent.");
                    return;
                }
            }
            _ => {}
        }
        let ask = intent.ask.clone();
        let shown = if intent.query.is_empty() { "tool".to_string() } else { intent.query.clone() };
        let note = if intent.kind == "command" { "Worked out on this PC. Say yes to do it, or no to leave it." } else { "Nothing is sent until you say yes." };
        self.st.lock().pending_tool = Some(intent);
        crate::keyword::expect_yes_no(true);
        self.set_reply(&shown, &ask, note);
        self.speak(&ask);
    }

    fn answer_tool(self: &Arc<Self>, intent: crate::intents::ToolIntent, yes: bool, text: &str) {
        crate::keyword::expect_yes_no(false);
        if intent.kind == "cite" {
            self.cite_answer(yes);
            return;
        }
        if !yes {
            if intent.kind == "command" {
                self.st.lock().suggested = None;
                self.local(&intent.query, "Okay, I left it.", "Nothing was changed.");
            } else {
                self.local(text, "Leaving it. Nothing was sent.", "Nothing was sent.");
            }
            return;
        }
        match intent.kind.as_str() {
            "home" => {
                let Some(c) = self.st.lock().house_command.take() else { return };
                let base = self.ctl.settings.lock().home_url.clone();
                let said = crate::home::run(&c, &base, &crate::home::load_token()).unwrap_or_else(|e| e);
                self.local(&c.name, &said, "Home Assistant on your own network.");
            }
            "command" => {
                let held = self.st.lock().suggested.take();
                if let Some((parsed, command)) = held {
                    self.do_quick(&parsed, &command);
                }
            }
            "weather" => {
                let (place, tomorrow) = (intent.query.clone(), intent.action_id == "tomorrow");
                self.set_reply("weather", &format!("Checking the weather for {place}…"), "Only the town name was sent, to Open-Meteo.");
                let said = crate::weather::check(&place, tomorrow).unwrap_or_else(|e| e);
                self.set_reply("weather", &said, "From Open-Meteo. Only the town name was sent.");
                self.speak(&said);
            }
            "web" => {
                let (on, port) = {
                    let s = self.ctl.settings.lock();
                    (s.searx_enabled, s.searx_port)
                };
                if !on {
                    self.local(text, "Web search is off. Turn on SearXNG in Settings. Nothing was sent.", "Settings, Connections: SearXNG on this PC.");
                    return;
                }
                match crate::weather::searx_results(port, &intent.query) {
                    Err(e) => self.local(text, &e, ""),
                    Ok(results) => {
                        let detail = crate::weather::results_text(&results);
                        // Keep the pages, so "cite your sources" can cite exactly these and nothing invented.
                        let found: Vec<(String, String)> = results.into_iter().filter(|r| !r.1.is_empty()).collect();
                        self.st.lock().web_sources = if found.is_empty() { None } else { Some((intent.query.clone(), found)) };
                        if !intent.summary.is_empty() && self.ctl.state() == "on" {
                            let cut: String = detail.chars().take(2000).collect();
                            self.send_heard(&crate::intents::guarded_prompt(&intent.summary, &cut), true);
                        } else {
                            self.set_reply(&intent.query, "The results are below.", &detail);
                            self.speak("The results are below.");
                        }
                    }
                }
            }
            "social" => {
                let prepared = crate::social::prepare(&intent.action_id, &intent.query);
                let result = prepared.and_then(|(url, _)| {
                    self.set_reply(&intent.query, "Searching public posts…", "Only the words you said yes to were sent, to ScrapeCreators.");
                    crate::social::perform(&intent.action_id, &url)
                });
                match result {
                    Err(e) => self.local(text, &e, ""),
                    Ok((spoken, detail)) => {
                        if !intent.summary.is_empty() && self.ctl.state() == "on" {
                            let cut: String = detail.chars().take(2000).collect();
                            self.send_heard(&crate::intents::guarded_prompt(&intent.summary, &cut), true);
                        } else {
                            self.set_reply(&intent.query, &spoken, &detail);
                            self.speak(&spoken);
                        }
                    }
                }
            }
            _ => self.local(text, "I can't do that in this version of BabySitter yet.", "Nothing was sent."),
        }
    }

    fn do_quick(self: &Arc<Self>, q: &QuickCommand, text: &str) -> bool {
        let k = q.kind.as_str();
        if ["goals", "goal_add", "goal_done", "goal_drop", "goal_show", "goal_count"].contains(&k) {
            self.apply_goal(q, text);
            return true;
        }
        if k != "repeat" && k != "hush" {
            self.st.lock().goals_open = false;
        }
        match k {
            "cancel_timer" => self.cancel_timer(text),
            "thanks" => {
                let s = self.phrases.lock().thanks_reply();
                self.local(text, &s, "Said on this PC. The model was not asked.");
            }
            "bye" => {
                let s = self.phrases.lock().bye_reply(q.detail == "night");
                self.local(text, &s, "Said on this PC. The model was not asked.");
            }
            "fresh_start" => {
                self.fresh_start();
                let s = self.phrases.lock().fresh_start_reply();
                self.set_reply(text, &s, "Pins and memory stay. The conversation so far is not sent with the next question.");
                self.speak(&s);
            }
            "time" => {
                let s = self.phrases.lock().time_reply(Local::now());
                self.local(text, &s, LOCAL);
            }
            "vram" => {
                let gpu = self.ctl.latest_status.lock().as_ref().and_then(|s| s.gpu.clone());
                match gpu {
                    Some(g) => {
                        let s = self.phrases.lock().vram_reply(g.used_mib as i64, g.total_mib as i64);
                        self.local(text, &s, LOCAL);
                    }
                    None => {
                        let s = self.phrases.lock().vram_missing_reply();
                        self.local(text, &s, "nvidia-smi did not report a card.");
                    }
                }
            }
            "health" => {
                let s = match self.ctl.latest_status.lock().as_ref() {
                    Some(sn) => spoken_reading(sn.ram_used_bytes, sn.ram_total_bytes, Some(sn.cpu_percent)),
                    None => spoken_reading(0, 0, None),
                };
                self.local(text, &s, "Read from this PC. Nothing was changed.");
            }
            "requests" => {
                let items = load_list(crate::wishlist::FILE);
                let s = crate::wishlist::spoken_list(&items);
                self.set_reply("requests", &s, &crate::wishlist::sheet_lines(&items).join("\n"));
                self.speak(&s);
            }
            "request_remove" => {
                let s = {
                    let _one = crate::deskstore::hold();
                    let (items, gone) = crate::wishlist::remove_number(load_list(crate::wishlist::FILE), q.seconds);
                    match gone {
                        None => format!("There's no request number {}.", q.seconds),
                        Some(g) => {
                            let _ = save_list(crate::wishlist::FILE, &items);
                            format!("Removed: {}.", get(&g, "text"))
                        }
                    }
                };
                self.changed("requests");
                self.set_reply("requests", &s, "");
                self.speak(&s);
            }
            "request_add" => {
                let added = self.save_request(&q.detail);
                let s = if added { "Saved to your requests." } else { "That's already on your requests list; I counted it again." };
                self.set_reply(&q.detail, s, "It's on the Board, under Requests.");
                self.speak(s);
            }
            "copy" => {
                let (copy, full) = {
                    let s = self.st.lock();
                    (s.last_copy.clone(), s.full_reply.clone())
                };
                let what = if !copy.is_empty() { copy } else { full };
                if what.trim().is_empty() {
                    self.local(text, "There's nothing to copy yet.", "Ask something first.");
                } else if crate::platform::set_clipboard(&crate::writing::strip_copy_marks(&what)) {
                    self.local(text, "Copied. Paste it with Control V.", "On the clipboard.");
                } else {
                    self.local(text, "I couldn't reach the clipboard.", "Nothing was copied.");
                }
            }
            "why" => {
                let query = or_text(self.last_role("user"), text);
                let facts = self.facts_for(&query);
                let hist = self.st.lock().history.clone();
                let start = hist.len().saturating_sub(6);
                let mut lines: Vec<String> = hist[start..]
                    .iter()
                    .map(|i| {
                        let role = if i.get("role").and_then(Value::as_str) == Some("user") { "You" } else { "BabySitter" };
                        let c: String = i.get("content").and_then(Value::as_str).unwrap_or("").chars().take(240).collect();
                        format!("{role}: {c}")
                    })
                    .collect();
                let s = if !facts.is_empty() {
                    lines.push("Saved facts that matched:".into());
                    lines.extend(facts);
                    "I used the recent conversation and the saved facts that matched. Both are on the screen."
                } else {
                    "I used the recent conversation. No saved fact matched. It is on the screen."
                };
                let d = if lines.is_empty() { "Nothing from this conversation was kept.".to_string() } else { lines.join("\n") };
                self.local(text, s, &d);
            }
            "weekly" => {
                let mem: Vec<String> = load_list("memory.json").iter().rev().map(|i| get(i, "text")).collect();
                let notes: Vec<String> = load_list("pins.json").iter().rev().map(|i| or_text(get(i, "title"), &get(i, "body"))).collect();
                let s = weekly_review(&mem, &notes);
                self.ctl.settings.lock().last_weekly_review = Local::now().date_naive().to_string();
                self.ctl.save();
                self.local(text, &s, "Made on this PC from your saved facts and pins.");
            }
            "rate" => {
                if crate::personality::record(&q.detail).is_ok() {
                    let s = "Saved. I'll use that the next time the AI turns on.";
                    self.set_reply("rating", s, "The tone stays fixed until the next time you turn the AI on.");
                    self.speak(s);
                }
            }
            "persona" => {
                let s = if q.detail.is_empty() {
                    crate::personality::clear_persona();
                    "Okay. I'm back to being BabySitter.".to_string()
                } else {
                    match crate::personality::save_persona(&q.detail) {
                        Ok(shown) => format!("{shown} it is. I'll remember that, and I'll answer to it from now on."),
                        Err(e) => e,
                    }
                };
                self.st.lock().personality = crate::personality::session_clause();
                self.local("persona", &s, "Only how I speak changes. The tools, and every confirm, stay the same.");
            }
            "briefing" => self.briefing(text),
            "memories" => {
                let facts: Vec<String> = load_list("memory.json")
                    .iter()
                    .map(|i| get(i, "text").trim().to_string())
                    .filter(|f| !f.is_empty())
                    .collect();
                let s = if facts.is_empty() {
                    "Nothing saved yet. Say remember that, and the fact, and I'll keep it on this PC.".to_string()
                } else {
                    let newest: Vec<String> = facts.iter().rev().take(3).map(|f| PhraseBook::said_back(f)).collect();
                    let n = facts.len();
                    if n > 1 {
                        format!("I've saved {n} things. The newest: {}.", newest.join("; "))
                    } else {
                        format!("Just one thing: {}.", newest[0])
                    }
                };
                let d: Vec<String> = facts.iter().rev().map(|f| format!("• {f}")).collect();
                let d = if d.is_empty() { "Saved on this PC, encrypted.".to_string() } else { d.join("\n") };
                self.set_reply(text, &s, &d);
                self.note_local("memories", &s);
                self.speak(&s);
            }
            "help" | "voice_speed" | "volume" | "power_off" | "game_mode" | "leave_game" => {
                let (s, d) = self.local_control(q);
                self.set_reply(text, &s, &d);
                self.note_local(text, &s);
                if !s.is_empty() {
                    self.speak(&s);
                }
            }
            "my_name" => {
                let name = crate::personality::persona_name();
                let s = if !name.is_empty() {
                    format!("I'm {name}. You gave me that name, and I'll keep it until you say be yourself.")
                } else {
                    "I'm BabySitter. You can give me any name you like. Just say, call yourself, and the name.".into()
                };
                self.local("name", &s, "Answered on this PC.");
            }
            "timer" => self.begin_timer(q.seconds, &q.detail),
            "history" => {
                let all = crate::sessions::list_sessions();
                let s = if all.is_empty() {
                    "No conversations are saved yet.".to_string()
                } else {
                    let n = all.len();
                    format!("{n} conversation{} saved on this PC. They're on the Memory page, under History.", if n == 1 { " is" } else { "s are" })
                };
                let d: Vec<String> = all.iter().take(8).map(|x| format!("{} — {}", x.started, x.preview)).collect();
                self.local(text, &s, &d.join("\n"));
            }
            "next_reminder" => self.speak_next_reminder(text),
            "cancel_reminder" => self.cancel_next_reminder(text),
            "repeat" => {
                let said = self.st.lock().said.clone();
                if said.is_empty() {
                    let s = self.phrases.lock().repeat_missing_reply();
                    self.set_reply(text, &s, "A reply has to finish before it can be repeated.");
                    self.speak(&s);
                } else {
                    self.set_reply(text, &said, "The same line, said again. Nothing was sent.");
                    self.speak(&said);
                }
            }
            "hush" => {
                if self.is_speaking() || self.busy() {
                    self.stop();
                    self.phase("Stopped. Say carry on to hear the rest.");
                } else {
                    let s = self.phrases.lock().hush_reply();
                    self.set_reply("quiet", &s, "Nothing was speaking.");
                    self.speak(&s);
                }
            }
            "pin" => {
                let (ok, msg) = self.pin_reply();
                if ok {
                    let spoken = self.st.lock().reply.1.clone();
                    if !spoken.is_empty() {
                        self.speak(&spoken);
                    }
                } else {
                    self.speak(&msg);
                }
            }
            "remember" | "remind" => {
                let file = if k == "remember" { "memory.json" } else { "schedule.json" };
                let mut shown = if q.detail.trim().is_empty() { text.trim().to_string() } else { q.detail.trim().to_string() };
                if k == "remind" && shown.to_lowercase().starts_with("to ") && shown.len() > 3 {
                    shown = shown[3..].trim().to_string();
                }
                if k == "remind" && !q.when.is_empty() {
                    let when = reminder_when_words(&q.when, text);
                    let lower = shown.to_lowercase();
                    let asks = crate::phrasing::reminder_title(&shown).is_empty() && !["alarm", "wake up", "timer"].contains(&lower.as_str());
                    if asks {
                        // No title given: confirm the time and ask for one. It is saved now, so it rings either way.
                        let s = PhraseBook::reminder_title_question(&when);
                        self.st.lock().title_wanted = Some((String::new(), Instant::now() + Duration::from_secs(TITLE_WAIT_SECS)));
                        let item = self.save_local(file, &shown, "the reminder", &q.when, &s);
                        self.st.lock().title_wanted = Some((get(&item, "id"), Instant::now() + Duration::from_secs(TITLE_WAIT_SECS)));
                        crate::keyword::expect_any_line(true);
                        self.set_reply(text, &s, "Say the title, like: take out the trash. Say no to keep it as Reminder, or undo to cancel it.");
                    } else {
                        let s = self.phrases.lock().reminder_saved_reply(&when, &shown);
                        self.save_local(file, &shown, "the reminder", &q.when, &s);
                    }
                    return true;
                }
                self.save_local(file, &shown, if k == "remember" { "that" } else { "the reminder" }, &q.when, "");
            }
            "journal_today" | "journal_yesterday" => {
                let y = k == "journal_yesterday";
                let day = crate::journal::today() - CDur::days(if y { 1 } else { 0 });
                let rec = crate::journal::load_day(day);
                let s = crate::journal::day_speech(&rec, if y { "yesterday" } else { "today" });
                self.local(text, &s, &crate::journal::day_detail(&rec));
            }
            "task_start" | "task_done" => {
                let mut d = crate::journal::load_day(crate::journal::today());
                let now = Local::now().naive_local();
                let s = if k == "task_start" {
                    crate::journal::start_task(&mut d, &q.detail, now)
                } else {
                    crate::journal::finish_task(&mut d, now, false)
                };
                let _ = crate::journal::save_day(&d);
                self.changed("journal");
                self.local(text, &s, "Written in your journal on this PC.");
            }
            "journal_pause" | "journal_resume" => {
                let paused = k == "journal_pause";
                self.ctl.journal_paused.store(paused, Ordering::SeqCst);
                let s = if paused { "The journal is paused. Nothing is being written down." } else { "The journal is back on." };
                self.changed("journal");
                self.local(text, s, "The journal lives in your BabySitter folder.");
            }
            "find" => self.find_files(text, &q.detail),
            "screen" => {
                if self.st.lock().watching.is_empty() {
                    self.look_at_screen(false);
                } else {
                    // Watching already: "what's on my screen" is a question about that monitor.
                    let me = self.clone();
                    let line = text.to_string();
                    std::thread::spawn(move || me.send_heard(&line, true));
                }
            }
            "glitch" => match self.glitch_report("") {
                Ok((path, n)) => {
                    let s = if n == 0 {
                        "Alright, I saved a glitch report, but there were no replies yet to put in it.".to_string()
                    } else {
                        format!("Alright, I saved a glitch report with the last {}.", if n == 1 { "reply".to_string() } else { format!("{n} replies") })
                    };
                    self.local(text, &s, &format!("Saved on this PC: {}. It holds those replies' words and which AI answered each. Nothing was sent anywhere.", path.display()));
                }
                Err(e) => self.local(text, &e, ""),
            },
            "screen_text" => self.look_at_screen(true),
            "game_load" => self.say_game_load(),
            "cite" => self.cite(&q.detail),
            "scan" => self.begin_scan(),
            "screen_read" | "screen_copy" => self.read_screen(&q.detail, k == "screen_copy"),
            "monitors" => {
                let s = crate::screen::spoken_monitors(&crate::screen::monitors());
                self.local("monitors", &s, "");
            }
            "watch" => self.watch(&q.detail),
            "unwatch" => {
                let was = !std::mem::take(&mut self.st.lock().watching).is_empty();
                let s = if was { "Stopped watching. Nothing was kept." } else { "I wasn't watching a monitor." };
                self.emit("watching", json!(""));
                self.local("watch", s, "");
            }
            "watch_status" => {
                let w = self.st.lock().watching.clone();
                let s = if w.is_empty() {
                    "I'm not watching a monitor. Say \"look at monitor one\" to start.".to_string()
                } else {
                    format!("I'm watching {}.", w.iter().map(|n| format!("monitor {n}")).collect::<Vec<_>>().join(" and "))
                };
                self.local(text, &s, "");
            }
            "open_number" => self.open_numbered(text, q.seconds),
            "mail" | "calendar" | "drive" | "school_mail" | "blackboard" => self.refresh_inbox(text, k),
            "drive_text" => self.read_drive_file(text, &q.detail),
            "draft" => self.read_draft(text),
            "check_update" => {
                self.set_reply(text, "Checking for updates…", "Checking Origin main / GitHub Releases.");
                let (me, text) = (self.clone(), text.to_string());
                std::thread::spawn(move || {
                    let s = match crate::updates::check() { Ok(p) => p.summary, Err(e) => e };
                    me.local(&text, &s, "Nothing was changed.");
                });
            }
            "apply_update" => {
                // The window shows what would change and asks first; nothing is installed by voice alone.
                self.emit("show_window", json!("settings"));
                self.emit("update_offer", json!(null));
                self.local(text, "I'll check for an update and show you what would change before anything is installed.", "");
            }
            "summarize_number" => self.summarize_numbered(text, q.seconds),
            _ => {
                // Screen reading and watching, citations, accounts, updates, PC scans, drafts.
                self.local(text, "I can't do that in this version of BabySitter yet.", NOT_YET);
            }
        }
        true
    }

    fn local_control(&self, q: &QuickCommand) -> (String, String) {
        let state = self.ctl.state();
        match q.kind.as_str() {
            "help" => (crate::commands::help_speech().into(), crate::commands::help_detail().into()),
            "volume" => (
                "I can't change the volume myself. Use your volume keys, or the speaker icon on the taskbar.".into(),
                "BabySitter's voice follows the Windows volume.".into(),
            ),
            "voice_speed" => {
                let path = crate::paths::data_dir().join("voice.json");
                let mut saved = crate::paths::read_json_dict(&path);
                let prefs = crate::voice::prefs();
                let speed = prefs.speed;
                let wanted = (speed + q.seconds).clamp(80, 130);
                if wanted == speed {
                    let edge = if q.seconds < 0 { "slowest" } else { "fastest" };
                    return (format!("That's already my {edge} setting."), "Voice speed goes from 80 to 130 on the Voice page.".into());
                }
                saved.insert("speed".into(), json!(wanted));
                saved.entry("voice").or_insert(json!(prefs.name));
                let _ = crate::paths::write_json(&path, &Value::Object(saved));
                self.changed("voice");
                let word = if q.seconds < 0 { "slower" } else { "faster" };
                (format!("Okay, a little {word}."), format!("Voice speed is now {wanted} (it was {speed}). Saved on this PC."))
            }
            "power_off" => {
                if state == "off" && !self.ctl.busy() {
                    return ("The AI is already off.".into(), String::new());
                }
                self.ctl.turn_off(false, "");
                ("Turning the AI off.".into(), "Same as the Off button. Say or press On to start it again.".into())
            }
            "game_mode" => {
                if state == "game" {
                    return ("Game mode is already on.".into(), String::new());
                }
                if state != "on" {
                    return ("The AI is off, so the graphics card is already free.".into(), "Game mode only matters while the AI is on.".into());
                }
                self.ctl.enter_game(false);
                ("Game mode. Unloading the model so the graphics card is free.".into(), String::new())
            }
            "leave_game" => {
                if state == "game" {
                    self.ctl.wake();
                    return ("Loading the model again.".into(), String::new());
                }
                if state == "on" {
                    return ("I'm here.".into(), String::new());
                }
                ("The AI is off. Press On, or the turn-on key, to start it.".into(), String::new())
            }
            _ => (String::new(), String::new()),
        }
    }

    fn apply_goal(self: &Arc<Self>, q: &QuickCommand, text: &str) {
        let last = self.st.lock().goal_last.clone();
        let turn = {
            let _one = crate::deskstore::hold();
            let Some(goals) = crate::deskstore::load_checked("goals.json") else {
                self.local(text, "I couldn't open your goals just now, so nothing was changed. Try again in a moment.", "Another program was holding the goals file.");
                return;
            };
            let turn = crate::goals::apply_spoken(&goals, q, &last);
            let _ = save_list("goals.json", &turn.items);
            turn
        };
        {
            let mut s = self.st.lock();
            s.goal_last = turn.last_id.clone();
            s.goals_open = true;
            if !turn.added_id.is_empty() {
                s.soft_undo = Some(SoftUndo { file: "goals.json".into(), id: turn.added_id.clone(), until: Instant::now() + Duration::from_secs(UNDO_SECS), reopen_goal: false, also: vec![] });
            }
        }
        let mut speech = turn.speech.clone();
        let mut detail = turn.detail.clone();
        if turn.newly_done {
            let total = crate::goals::add_completed();
            self.st.lock().soft_undo = Some(SoftUndo { file: "goals.json".into(), id: turn.last_id.clone(), until: Instant::now() + Duration::from_secs(UNDO_SECS), reopen_goal: true, also: vec![] });
            speech = format!("{speech} {}", crate::goals::cheer(total));
            detail = format!("Goals completed: {total}\n\n{detail}");
        }
        self.changed("goals");
        let heard: String = text.chars().take(80).collect();
        self.set_reply(if heard.is_empty() { "goals" } else { &heard }, &speech, &detail);
        self.note_local(text, &speech);
        self.speak(&speech);
    }

    pub fn save_request(&self, text: &str) -> bool {
        let _one = crate::deskstore::hold();
        let Some(saved) = crate::deskstore::load_checked(crate::wishlist::FILE) else { return false };
        let (items, added) = crate::wishlist::add(saved, text, Local::now().date_naive());
        let _ = save_list(crate::wishlist::FILE, &items);
        self.changed("requests");
        added
    }

    /// Pin the last reply to the Board. (true, "") when pinned.
    pub fn pin_reply(&self) -> (bool, String) {
        let last = self.st.lock().last_reply.clone();
        let Some((title, body)) = last else {
            self.set_reply("nothing", "Nothing to pin yet.", "Send a reply first, or save a reminder.");
            return (false, "Nothing to pin yet.".into());
        };
        if load_list("pins.json").len() >= PIN_LIMIT {
            self.set_reply("pin", "The board is full.", "Twelve cards is the limit. Unpin one first.");
            return (false, "The board is full.".into());
        }
        add_item(
            "pins.json",
            &[
                ("title", json!(title)),
                ("body", json!(body)),
                ("kind", json!("reply")),
                ("pinned", json!(Local::now().format("%Y-%m-%dT%H:%M").to_string())),
            ],
        );
        self.changed("pins");
        self.set_reply(&title, "Pinned.", "The card stays on this PC.");
        (true, String::new())
    }

    pub fn briefing(self: &Arc<Self>, text: &str) {
        let now = Local::now();
        let h = chrono::Timelike::hour(&now);
        let greet = if h < 12 { "Good morning" } else if h < 18 { "Good afternoon" } else { "Good evening" };
        let mut parts = vec![format!("{greet}. It's {}, {} {}.", now.format("%A"), now.format("%B"), chrono::Datelike::day(&now))];
        let r = crate::deskstore::next_reminder_speech(&load_list("schedule.json"), now);
        let rl = r.to_lowercase();
        if !r.is_empty() && !rl.starts_with("nothing") && !rl.starts_with("you have a reminder saved with no time") {
            parts.push(r);
        }
        let goals: Vec<Item> = load_list("goals.json").into_iter().filter(|g| get(g, "done") != "yes").collect();
        if !goals.is_empty() {
            let first = or_text(get(&goals[0], "text"), &get(&goals[0], "title"));
            let n = goals.len();
            let mut line = format!("You have {n} open goal{}", if n != 1 { "s" } else { "" });
            line += &if first.trim().is_empty() { ".".to_string() } else { format!(", starting with {}.", first.trim()) };
            parts.push(line);
        }
        let s = parts.join(" ");
        self.set_reply(text, &s, "Read from this PC.");
        self.note_local("briefing", &s);
        self.speak(&s);
        let st = self.ctl.settings.lock().clone();
        if st.google_enabled || st.microsoft_enabled {
            self.start_google("both", false, false, false);
        }
    }

    // ---- reminders and timers ---------------------------------------------------------

    fn save_local(self: &Arc<Self>, file: &str, text: &str, noun: &str, due: &str, speech_override: &str) -> Item {
        let mut fields: Vec<(&str, Value)> = vec![("text", json!(text))];
        if !due.is_empty() {
            fields.push(("due", json!(due)));
        }
        let item = add_item(file, &fields);
        self.st.lock().soft_undo = Some(SoftUndo { file: file.into(), id: get(&item, "id"), until: Instant::now() + Duration::from_secs(UNDO_SECS), reopen_goal: false, also: vec![] });
        self.changed(if file.starts_with("schedule") { "schedule" } else { "memory" });
        let s = if !speech_override.is_empty() {
            speech_override.to_string()
        } else if !due.is_empty() {
            let when = parse_iso(due).map(|m| spoken_when(&m, None)).unwrap_or_else(|| due.to_string());
            self.phrases.lock().reminder_saved_reply(&when, text)
        } else if file.starts_with("schedule") {
            self.phrases.lock().untimed_reminder_reply()
        } else {
            self.phrases.lock().memory_saved_reply(if noun == "that" { text } else { "" })
        };
        let heard: String = text.chars().take(80).collect();
        self.set_reply(&heard, &s, &format!("Say undo within {UNDO_SECS} seconds to take it back. It stays on this PC. Nothing was sent."));
        self.note_local(text, &s);
        self.speak(&s);
        item
    }

    /// The answer to "What should the title for this reminder be?".
    fn name_reminder(self: &Arc<Self>, id: &str, said: &str) {
        let title: String = crate::phrasing::spoken_title(said).chars().take(200).collect();
        if title.is_empty() {
            self.local(said, "Alright, it stays as Reminder.", "You can rename it on the Today page.");
            return;
        }
        if !crate::deskstore::update_item("schedule.json", id, &[("text", json!(title))]) {
            self.local(said, "That reminder is gone already, so there's nothing to name.", "Nothing was changed.");
            return;
        }
        self.changed("schedule");
        // Undo now takes back the whole reminder, as it would have before the title.
        self.st.lock().soft_undo = Some(SoftUndo { file: "schedule.json".into(), id: id.to_string(), until: Instant::now() + Duration::from_secs(UNDO_SECS), reopen_goal: false, also: vec![] });
        let s = format!("Alright, the title is: {title}.");
        self.local(said, &s, &format!("Say undo within {UNDO_SECS} seconds to cancel the reminder. It stays on this PC."));
    }

    /// Add a memory fact or a reminder from the pages (no speech).
    pub fn add_quietly(&self, file: &str, text: &str, due: &str) -> Item {
        let mut fields: Vec<(&str, Value)> = vec![("text", json!(text))];
        if !due.is_empty() {
            fields.push(("due", json!(due)));
        }
        let item = add_item(file, &fields);
        self.changed(if file.starts_with("schedule") { "schedule" } else { "memory" });
        item
    }

    pub fn begin_timer(self: &Arc<Self>, seconds: i64, detail: &str) {
        let seconds = seconds.max(1);
        let moment = Local::now() + CDur::seconds(seconds);
        let text: String = crate::pyre::squash(if detail.trim().is_empty() { "Timer" } else { detail }).chars().take(200).collect();
        let text = or_text(text, "Timer");
        let label = timer_label(seconds);
        let s = self.phrases.lock().timer_saved_reply(&label, &text);
        let item = self.save_local("schedule.json", &text, "the reminder", &iso_seconds(&moment), &s);
        {
            let mut st = self.st.lock();
            st.timer_id = get(&item, "id");
            st.timer_undo_until = Some(Instant::now() + Duration::from_secs(UNDO_SECS));
        }
        self.set_reply("timer", &s, &format!("It is a reminder for {label}. It rings while BabySitter is open, even with the AI off. Say undo within {UNDO_SECS} seconds to cancel it."));
    }

    fn timer_waiting(&self) -> bool {
        let id = self.st.lock().timer_id.clone();
        !id.is_empty() && load_list("schedule.json").iter().any(|i| get(i, "id") == id && get(i, "fired") != "yes")
    }

    fn cancel_timer(self: &Arc<Self>, text: &str) {
        if self.timer_waiting() {
            let id = std::mem::take(&mut self.st.lock().timer_id);
            remove_item("schedule.json", &id);
            self.changed("schedule");
            self.local("undo", "Alright, I cancelled the timer.", "Nothing else was changed.");
            return;
        }
        self.local(text, "There isn't a timer running.", "Nothing was changed.");
    }

    pub fn undo(self: &Arc<Self>) {
        let now = Instant::now();
        let (timer_until, timer_id, newest_soft, scan_until) = {
            let s = self.st.lock();
            (s.timer_undo_until, s.timer_id.clone(), s.soft_undo.as_ref().map(|x| (x.id.clone(), x.until)), s.scan_undo.as_ref().map(|x| x.1))
        };
        // Undo takes back the newest change only. Every window is the same length, so the latest deadline is the newest change.
        let soft_is_newer = |t: Instant| newest_soft.as_ref().is_some_and(|(id, u)| *u > t && *id != timer_id);
        let timer_newest = timer_until.is_some_and(|u| !soft_is_newer(u) && scan_until.map_or(true, |s| s <= u));
        if timer_newest && timer_until.is_some_and(|u| now <= u) && self.timer_waiting() {
            {
                let mut s = self.st.lock();
                s.timer_undo_until = None;
                s.timer_id.clear();
                // Undo takes back one change: the last one. Nothing older is left to undo after it.
                s.soft_undo = None;
                s.scan_undo = None;
            }
            remove_item("schedule.json", &timer_id);
            self.changed("schedule");
            self.local("undo", "Alright, I cancelled the timer.", "Nothing else was changed.");
            return;
        }
        let scan = if scan_until.is_some_and(|t| soft_is_newer(t)) { None } else { self.st.lock().scan_undo.take() };
        if scan.as_ref().is_some_and(|s| now <= s.1) {
            let mut st = self.st.lock();
            st.soft_undo = None;
            st.timer_undo_until = None;
        }
        if let Some((u, until)) = scan.filter(|s| now <= s.1) {
            let s = match u {
                ScanUndo::Closed => "I can't reopen it. It is already closed.",
                ScanUndo::Startup(name, command) => {
                    if crate::pcscan::restore_startup(&name, &command) { "Turned it back on at startup." } else { "I could not put that startup item back." }
                }
            };
            let _ = until;
            self.local("undo", s, "Nothing else was changed.");
            return;
        }
        let soft = {
            let mut st = self.st.lock();
            st.timer_undo_until = None;
            st.scan_undo = None;
            st.soft_undo.take()
        };
        if let Some(u) = soft.filter(|u| now <= u.until) {
            if u.reopen_goal {
                // The tally only goes down when the goal is still there to reopen; a goal removed in
                // the meantime used to take a completion off the count anyway.
                let reopened = crate::deskstore::update_item("goals.json", &u.id, &[("done", json!(""))]);
                let total = if reopened { crate::goals::set_completed_count(crate::goals::completed_count() - 1) } else { crate::goals::completed_count() };
                self.changed("goals");
                let name = load_list("goals.json").iter().find(|g| get(g, "id") == u.id).map(|g| get(g, "text")).unwrap_or_default();
                let s = if reopened { format!("Alright, I undid that. {} is open again.", crate::goals::capital(&name)) } else { "That goal was removed already, so there's nothing to reopen.".to_string() };
                self.local("undo", &s, &format!("Goals completed: {total}"));
                return;
            }
            remove_item(&u.file, &u.id);
            for id in &u.also {
                remove_item(&u.file, id);
            }
            if u.id == timer_id {
                self.st.lock().timer_id.clear();
            }
            for w in ["schedule", "memory", "goals", "sources"] {
                self.changed(w);
            }
            let s = self.phrases.lock().undo_note_reply();
            self.local("undo", &s, "Nothing else was changed.");
            return;
        }
        let s = self.phrases.lock().undo_empty_reply();
        self.set_reply("undo", &s, "Nothing was changed.");
        self.speak(&s);
    }

    fn timer_left_speech(&self, items: &[Item]) -> String {
        let id = self.st.lock().timer_id.clone();
        if id.is_empty() {
            return String::new();
        }
        let Some(item) = items.iter().find(|i| get(i, "id") == id && get(i, "fired") != "yes") else { return String::new() };
        let Some(due) = parse_iso(&get(item, "due")) else { return String::new() };
        let secs = (due - Local::now()).num_seconds();
        if secs <= 0 {
            return String::new();
        }
        let (h, m, r) = (secs / 3600, (secs / 60) % 60, secs % 60);
        let plural = |n: i64, w: &str| format!("{n} {w}{}", if n != 1 { "s" } else { "" });
        let mut parts = vec![];
        if h > 0 {
            parts.push(plural(h, "hour"));
        }
        if m > 0 {
            parts.push(plural(m, "minute"));
        }
        if r > 0 && h == 0 {
            parts.push(plural(r, "second"));
        }
        format!("{} left on the timer.", parts.join(" and "))
    }

    fn speak_next_reminder(self: &Arc<Self>, text: &str) {
        let items = load_list("schedule.json");
        let left = self.timer_left_speech(&items);
        if !left.is_empty() && crate::pyre::rx(r"\b(?:left|remaining|timer)\b").is_search(&text.to_lowercase()) {
            self.local(text, &left, "Read from this PC. Nothing was sent.");
            return;
        }
        let now = Local::now();
        let s = crate::deskstore::next_reminder_speech(&items, now);
        let d = format!("{}\nRead from this PC. Nothing was sent.", crate::deskstore::next_reminder_line(&items, now));
        self.local(text, &s, &d);
    }

    fn cancel_next_reminder(self: &Arc<Self>, text: &str) {
        let now = Local::now();
        let far = now + CDur::days(3650);
        let mut waiting: Vec<(chrono::DateTime<Local>, Item)> = load_list("schedule.json")
            .into_iter()
            .filter(|i| get(i, "fired") != "yes")
            .map(|i| (parse_iso(get(&i, "due").trim()).unwrap_or(far), i))
            .collect();
        if waiting.is_empty() {
            let s = "There isn't a reminder waiting.";
            self.set_reply(text, s, "Reminders stay on this PC.");
            self.speak(s);
            return;
        }
        waiting.sort_by_key(|p| p.0);
        let target = &waiting[0].1;
        let id = get(target, "id");
        remove_item("schedule.json", &id);
        {
            let mut s = self.st.lock();
            if !id.is_empty() && id == s.timer_id {
                s.timer_id.clear();
            }
        }
        self.changed("schedule");
        let words = or_text(crate::pyre::squash(&get(target, "text")), "Reminder");
        let s = if words.eq_ignore_ascii_case("alarm") { "Alright, I cancelled the alarm.".to_string() } else { format!("Alright, I cancelled the reminder: {words}.") };
        self.local(text, &s, "It was removed on this PC. Nothing was sent.");
    }

    /// Say a saved reminder once its time has come. Runs every second.
    fn check_reminders(self: &Arc<Self>) {
        let now = Local::now();
        let items = load_list("schedule.json");
        self.emit("countdown", json!(crate::deskstore::next_reminder_line(&items, now)));
        if self.is_speaking() {
            return;
        }
        let mut pending: Option<(usize, chrono::DateTime<Local>)> = None;
        {
            let st = self.st.lock();
            for (i, item) in items.iter().enumerate() {
                let due = get(item, "due");
                if due.is_empty() || get(item, "fired") == "yes" || st.rung.contains(&get(item, "id")) {
                    continue;
                }
                let Some(m) = parse_iso(&due) else { continue };
                if m <= now && pending.is_none_or(|p| m < p.1) {
                    pending = Some((i, m));
                }
            }
        }
        let Some((i, moment)) = pending else { return };
        let id = get(&items[i], "id");
        {
            let mut st = self.st.lock();
            if !id.is_empty() {
                st.rung.insert(id.clone());
            }
            if id == st.timer_id {
                st.timer_id.clear();
            }
        }
        // Only this reminder changes: the list read above may already be older than the file
        // (a reminder added or removed meanwhile), so it is never written back whole.
        if !crate::deskstore::update_item("schedule.json", &id, &[("fired", json!("yes"))]) {
            self.ctl.remember("The reminder was said, but marking it done didn't save.");
        }
        self.changed("schedule");
        let mut s = PhraseBook::ring_line(&get(&items[i], "text"));
        if now - moment > CDur::minutes(15) {
            let day = moment.date_naive();
            let when = if day == now.date_naive() {
                format!("at {}", spoken_clock(&moment))
            } else if day == (now - CDur::days(1)).date_naive() {
                format!("yesterday at {}", spoken_clock(&moment))
            } else {
                format!("on {} {}", moment.format("%A, %B"), chrono::Datelike::day(&moment))
            };
            s = format!("Missed earlier, due {when}. {s}");
        }
        self.set_reply("reminder", &s, "Said on this PC while BabySitter is open. The AI can be off. Nothing was sent.");
        self.emit("notify", json!({"title": "Reminder", "text": s}));
        self.speak(&s);
    }

    // ---- files ---------------------------------------------------------------------

    // ---- the PC scan -----------------------------------------------------------

    /// Read this PC (apps, startup items, Defender) off the window's thread. Only reads.
    fn begin_scan(self: &Arc<Self>) {
        {
            let mut st = self.st.lock();
            if st.scanning {
                return;
            }
            st.scanning = true;
        }
        self.set_reply("scan", "Checking this PC.", "Reading apps, startup items, and Windows Defender. Nothing is changed.");
        let mut games = self.ctl.settings.lock().game_processes.clone();
        if self.ctl.settings.lock().detect_games {
            if let Some(g) = self.ctl.latest_status.lock().as_ref().and_then(|s| s.detected_game.clone()) {
                games.push(g);
            }
        }
        let me = self.clone();
        std::thread::spawn(move || {
            use crate::pcscan::*;
            let rows = collect_rows();
            let startups = collect_startups();
            games.extend(running_game_names());
            let mine = own_pids();
            let procs: Vec<(String, u64, u32)> = rows.iter().map(|r| (r.name.clone(), r.rss, r.pid)).collect();
            let result = scan(&procs, &startups, &games, host_memory(), &mine);
            let apps = top_apps(&rows, 5, &mine);
            let windir = std::env::var("WINDIR").or_else(|_| std::env::var("SystemRoot")).unwrap_or_else(|_| r"C:\Windows".into());
            let temp = std::env::var("TEMP").unwrap_or_default();
            let flags = suspicious(&rows, &startups, &windir, &temp, &|p: &str| std::path::Path::new(p).exists(), &mine);
            let threats = defender_threats();
            let said = report_speech(&apps, &flags, threats.as_deref());
            let detail = report_detail(&apps, &flags, threats.as_deref());
            me.scan_ready(result, said, detail);
        });
    }

    fn scan_ready(self: &Arc<Self>, result: crate::pcscan::ScanResult, said: String, detail: String) {
        let mut parts = vec![said];
        if !result.memory_line.is_empty() {
            parts.push(result.memory_line.clone());
        }
        if result.left_games {
            parts.push("I left games alone.".into());
        }
        let prefix = parts.join(" ");
        {
            let mut st = self.st.lock();
            st.scanning = false;
            st.suggestions = result.suggestions.clone();
            st.suggestion_at = 0;
            st.awaiting_more = false;
        }
        match result.suggestions.first() {
            None => {
                crate::keyword::expect_yes_no(false);
                self.local("scan", &prefix, &detail);
            }
            Some(first) => {
                let speech = format!("{prefix} {}", first.speech);
                crate::keyword::expect_yes_no(true);
                self.local("scan", &speech, &format!("Say yes, or say no. Nothing changes until you say yes.\n\n{detail}"));
            }
        }
    }

    fn answer_suggestion(self: &Arc<Self>, yes: bool, text: &str) {
        let item = {
            let st = self.st.lock();
            st.suggestions.get(st.suggestion_at).cloned()
        };
        let Some(item) = item else { return };
        let result = if !yes {
            "Leaving it.".to_string()
        } else if item.kind == "close_app" {
            let s = crate::pcscan::close_named(&item.name);
            if s.starts_with("Closed") {
                self.st.lock().scan_undo = Some((ScanUndo::Closed, Instant::now() + Duration::from_secs(UNDO_SECS)));
            }
            s
        } else if item.kind == "startup" {
            let (s, previous) = crate::pcscan::apply_startup(&item);
            if let Some(p) = previous {
                self.st.lock().scan_undo = Some((ScanUndo::Startup(item.name.clone(), p), Instant::now() + Duration::from_secs(UNDO_SECS)));
            }
            s
        } else {
            "I left it.".to_string()
        };
        let next = {
            let mut st = self.st.lock();
            st.suggestion_at += 1;
            let n = st.suggestions.get(st.suggestion_at).cloned();
            if n.is_none() {
                st.suggestions.clear();
            }
            n
        };
        match next {
            Some(n) => {
                crate::keyword::expect_yes_no(true);
                self.local(text, &format!("{result} {}", n.speech), &n.speech);
            }
            None => {
                crate::keyword::expect_yes_no(self.st.lock().awaiting_more);
                self.local(text, &format!("{result} That's everything I would change."), "Nothing else was changed.");
            }
        }
    }

    /// After 1.5 s with nothing said yet: "One moment." from the saved clips, in the same voice.
    fn cue_filler(self: &Arc<Self>, cancel: &Arc<AtomicBool>) {
        let me = self.clone();
        let cancel = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let same_turn = Arc::ptr_eq(&*me.ask_cancel.lock(), &cancel);
            let v = crate::voice::speaker();
            if !same_turn || cancel.load(Ordering::SeqCst) || !me.asking.load(Ordering::SeqCst) || v.speaking() {
                crate::logsetup::info(format!(
                    "No filler: same turn {same_turn}, asking {}, speaking {}",
                    me.asking.load(Ordering::SeqCst),
                    v.speaking()
                ));
                return;
            }
            let index = me.filler_n.fetch_add(1, Ordering::SeqCst) as usize;
            let line = crate::fillers::PHRASES[index % crate::fillers::PHRASES.len()];
            me.phase(line);
            crate::logsetup::info(format!("Filler: {line}"));
            let prefs = crate::voice::prefs();
            if prefs.engine != "kokoro" || crate::voice::muted() {
                return;
            }
            let Some((samples, rate)) = crate::fillers::clip(&prefs.name, index) else { return };
            let gen = v.generation();
            // Stops the moment the real reply starts or anything cuts speech off.
            let stopped = || v.speaking() || v.generation() != gen || cancel.load(Ordering::SeqCst);
            crate::kokoro::play_clip(&samples, rate, &stopped);
        });
    }

    // ---- citations of the page in the browser -----------------------------------

    fn style_label(style: &str) -> String {
        crate::citations::style_name(style)
    }

    /// Find the page, ask before fetching it, then format, show and copy the citation.
    fn cite(self: &Arc<Self>, style: &str) {
        let style = if style.is_empty() { self.st.lock().cite_style.clone() } else { style.to_string() };
        let style = if style.is_empty() { "mla".to_string() } else { style };
        let watching = !self.st.lock().watching.is_empty();
        // Not watching: the front browser on any monitor.
        let monitors = if watching { self.pick_monitors("").0 } else { crate::screen::monitors() };
        // Test runs give a made-up page ("title|address"), so the real browser is never read.
        let fake = std::env::var("BABYSITTER_FAKE_PAGE").ok().and_then(|v| v.split_once('|').map(|(t, u)| crate::screen::BrowserPage { title: t.into(), url: u.into(), browser: "test".into() }));
        let Some(page) = fake.or_else(|| crate::screen::browser_page(&monitors)) else {
            // Name the user's own default browser, not a fixed one.
            let browser = crate::platform::default_browser().map(|d| d.1).unwrap_or_else(|| "your browser".into());
            self.local("citation", &format!("I don't see a browser window. Open the page in {browser} and ask again."), "");
            return;
        };
        if page.url.is_empty() {
            self.local("citation", "I found the browser, but I couldn't read its address. Click the page once, then ask again.", &page.title);
            return;
        }
        let host = url::Url::parse(&page.url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
        {
            let mut st = self.st.lock();
            if style != "all" {
                st.cite_style = style.clone();
            }
            st.pending_cite = Some((page.clone(), style.clone()));
        }
        let label = if style == "all" { "every style".to_string() } else { Self::style_label(&style) };
        let title = if page.title.is_empty() { host.clone() } else { page.title.clone() };
        let short: String = title.chars().take(80).collect();
        let intent = crate::intents::ToolIntent {
            kind: "cite".into(),
            action_id: style,
            query: page.url.clone(),
            ask: format!("Cite “{short}” in {label}? I'll load that one page from {host} to read its author and date."),
            summary: String::new(),
        };
        self.offer_tool(intent, "citation");
    }

    fn cite_answer(self: &Arc<Self>, agreed: bool) {
        let Some((page, style)) = self.st.lock().pending_cite.take() else { return };
        let today = crate::citations::today();
        if !agreed {
            // Nothing goes online: the tab's title and address are enough for a start.
            let s = crate::citations::source_from_title(&page.title, &page.url, today);
            self.show_citation(s, &style, "Made from the tab's title only, because nothing was loaded. Check the author and date.");
            return;
        }
        self.set_reply("citation", "Reading the page's details…", "Only that page was loaded.");
        let (source, note) = match crate::citations::fetch_page(&page.url) {
            Ok(html) => (crate::citations::source_from_html(&html, &page.url, today), String::new()),
            Err(e) => (crate::citations::source_from_title(&page.title, &page.url, today), format!("{e} Check the author and date.")),
        };
        self.show_citation(source, &style, &note);
    }

    fn show_citation(self: &Arc<Self>, source: crate::citations::Source, style: &str, note: &str) {
        use crate::citations as c;
        let gaps = c::missing_note(&source);
        let note = [note, gaps.as_str()].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" ");
        let clip = if style == "all" { c::every_style(&source) } else { c::cite(&source, style) };
        let shown = if style == "all" { c::every_style(&source) } else { c::block(&source, style) };
        let html = clip.split("\n\n").map(|part| c::rich(part).replace('\n', "<br>")).collect::<Vec<_>>().join("<br><br>");
        let copied = crate::platform::set_clipboard_rich(&c::plain(&clip), &html);
        {
            let mut st = self.st.lock();
            st.last_copy = c::plain(&clip);
            st.last_source = Some(source);
            st.cite_note = note.clone();
            st.cite_shown = style.to_string();
        }
        self.emit("cite_show", json!(null));
        self.emit("show_cite", json!(null));
        let label = if style == "all" { "Every style is".to_string() } else { format!("The {} citation is", Self::style_label(style)) };
        let mut speech = if copied { format!("{label} on your clipboard and in the Citation window.") } else { format!("{label} in the Citation window. I couldn't reach the clipboard.") };
        if !gaps.is_empty() {
            speech.push(' ');
            speech.push_str(&gaps);
        }
        let detail = if note.is_empty() { c::plain(&shown) } else { format!("{}\n\n{note}", c::plain(&shown)) };
        self.local("citation", &speech, &detail);
    }

    /// "Now in APA": the same source, another style, nothing loaded again.
    fn restyle(self: &Arc<Self>, style: &str) {
        let source = self.st.lock().last_source.clone();
        let Some(source) = source else {
            self.cite(style);
            return;
        };
        if style != "all" {
            self.st.lock().cite_style = style.to_string();
        }
        self.show_citation(source, style, "");
    }

    /// "How much is the game using": the game's share of the card, and what that means for the AI.
    fn say_game_load(self: &Arc<Self>) {
        use crate::fmt::thousands;
        let snap = self.ctl.latest_status.lock().clone();
        let Some(snap) = snap else {
            self.local("graphics card", "I haven't read the graphics card yet. Ask again in a couple of seconds.", "");
            return;
        };
        let state = self.ctl.state();
        let mut speech;
        if let Some(game) = self.ctl.game_match(&snap) {
            let load = snap.load_of(Some(&game));
            let busy = load.as_ref().map(|l| l.busy);
            speech = crate::gamebudget::card_words(&game, busy, load.as_ref().map(|l| l.memory_mib.max(0) as u32)) + ".";
            match busy {
                Some(b) if b >= crate::gamebudget::HEAVY_BUSY => speech.push_str(if state == "game" {
                    " That's heavy, so I stay out of its way in game mode."
                } else if self.ctl.settings.lock().auto_game_mode {
                    " That's heavy. If it stays that way I'll step aside into game mode."
                } else {
                    " That's heavy. Say game mode and I'll step aside."
                }),
                Some(_) => speech.push_str(if state == "on" { " That leaves room, so I can stay on beside it." } else { " That leaves room for me." }),
                None => {}
            }
        } else {
            let loads = snap.gpu_loads.clone().unwrap_or_default();
            let top = loads.iter().max_by(|a, b| a.1.busy.total_cmp(&b.1.busy));
            speech = match top {
                None => "No game is running, and Windows didn't report anything busy on the graphics card.".to_string(),
                Some((_, t)) if t.busy < 5.0 => "No game is running, and the graphics card is nearly idle.".to_string(),
                Some((pid, t)) => {
                    let name = snap.pids_by_name.iter().find(|(_, pids)| pids.contains(pid)).map(|(n, _)| n.clone()).unwrap_or_else(|| "something".into());
                    format!("No game is running. The busiest program on the graphics card is {name}, at {}%.", crate::weather::py_round(t.busy))
                }
            };
        }
        let detail = match &snap.gpu {
            Some(g) => format!(
                "Video memory: {} of {} MB in use, {} MB free.",
                thousands(g.used_mib as i64),
                thousands(g.total_mib as i64),
                thousands((g.total_mib as i64 - g.used_mib as i64).max(0))
            ),
            None => "The card's total memory couldn't be read.".to_string(),
        };
        self.local("graphics card", &speech, &detail);
    }

    // ---- the screen ------------------------------------------------------------

    /// The monitors a spec means. "" is the watched ones, else the main monitor.
    fn pick_monitors(&self, spec: &str) -> (Vec<crate::screen::Monitor>, String) {
        let monitors = crate::screen::monitors();
        let watching = self.st.lock().watching.clone();
        if spec.is_empty() && !watching.is_empty() {
            let chosen: Vec<_> = monitors.iter().filter(|m| watching.contains(&m.number)).cloned().collect();
            if !chosen.is_empty() {
                return (chosen, String::new());
            }
        }
        crate::screen::pick(if spec.is_empty() { "primary" } else { spec }, &monitors, crate::screen::cursor())
    }

    /// One picture of the main monitor, shrunk to fit, sent with one question. Never saved.
    fn look_at_screen(self: &Arc<Self>, full: bool) {
        let mode = self.ctl.reply_mode();
        let (chosen, _) = self.pick_monitors("primary");
        let Some(pic) = chosen.first().and_then(crate::screen::grab) else {
            self.local("screen", "I couldn't take a picture of the screen.", "Nothing was saved.");
            return;
        };
        let native = full && mode.num_ctx > 4096;
        let pic = if native {
            pic
        } else {
            let edge = if full { 1280 } else { mode.image_edge };
            let (w, h) = crate::screen::fit_screenshot(pic.width, pic.height, edge, mode.num_ctx);
            crate::screen::scaled(&pic, w, h)
        };
        let shown = format!("Captured and shrank the picture to {} by {} pixels in memory. It was not saved to disk.", pic.width, pic.height);
        if self.ctl.state() != "on" {
            self.local("screen", "Turn the AI on first, then ask me about the screen. Nothing was sent.", &shown);
            return;
        }
        if self.asking.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            self.local("screen", "I'm still answering. Ask about the screen again in a moment.", "Nothing was sent.");
            return;
        }
        self.st.lock().pending_images = vec![crate::screen::png_base64(&pic)];
        drop(pic);
        self.phase(if native { "Looking at the screen. This takes a few seconds." } else { "Looking at the screen." });
        self.ask("What is on this screen? Answer in two or three plain sentences.");
    }

    /// Windows reads a monitor's words here; they're read out, or put on the clipboard.
    fn read_screen(self: &Arc<Self>, spec: &str, copy: bool) {
        let (chosen, problem) = self.pick_monitors(spec);
        let Some(m) = chosen.first().cloned() else {
            let s = if problem.is_empty() { "I can't find that monitor.".to_string() } else { problem };
            self.local("monitor", &s, "");
            return;
        };
        let Some(pic) = crate::screen::grab(&m) else {
            self.local(&format!("monitor {}", m.number), "I couldn't take a picture of that monitor.", "");
            return;
        };
        let png = crate::screen::png(&pic);
        drop(pic);
        self.phase(&format!("Reading the text on monitor {}.", m.number));
        let heard = format!("monitor {}", m.number);
        let lines = match crate::screen::read_text(&png) {
            Ok(l) => l,
            Err(e) => {
                self.local(&heard, &e, "Nothing was sent anywhere.");
                return;
            }
        };
        let text = lines.join("\n");
        self.st.lock().last_copy = text.clone();
        if text.is_empty() {
            self.local(&heard, &format!("I don't see any text on monitor {}.", m.number), "");
            return;
        }
        if copy {
            let s = if crate::platform::set_clipboard(&text) {
                format!("Copied {} lines of text from monitor {}.", lines.len(), m.number)
            } else {
                "I couldn't reach the clipboard.".to_string()
            };
            self.local(&heard, &s, &text);
            return;
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        let speech = if words.len() <= 70 {
            words.join(" ")
        } else {
            words[..70].join(" ") + "… That's the start. All of it is on the screen; say copy that to copy it."
        };
        self.local(&heard, &speech, &text);
    }

    fn watch(self: &Arc<Self>, spec: &str) {
        let (chosen, problem) = self.pick_monitors(if spec.is_empty() { "cursor" } else { spec });
        if chosen.is_empty() {
            let s = if problem.is_empty() { "I can't find that monitor.".to_string() } else { problem };
            self.local("watch", &s, "");
            return;
        }
        self.st.lock().watching = chosen.iter().map(|m| m.number).collect();
        let names = chosen.iter().map(|m| format!("monitor {}", m.number)).collect::<Vec<_>>().join(" and ");
        let s = if self.ctl.state() == "on" {
            format!("Watching {names}. Ask me anything about what's on it.")
        } else {
            format!("Watching {names}. I can read it out or copy its text now; turn the AI on to ask about it.")
        };
        self.emit("watching", json!(format!("Watching {names}.")));
        self.local(
            "watch",
            &s,
            "A picture is taken only when you ask something, and it stays in memory. Nothing is recorded in between and nothing is saved. Say \"stop watching\" to end it.",
        );
    }

    /// The numbered search result, or None after saying why not.
    fn numbered_found(self: &Arc<Self>, text: &str, number: i64, stale: &str, range_hint: &str) -> Option<String> {
        let (files, at) = {
            let st = self.st.lock();
            (st.found_files.clone(), st.found_at)
        };
        if files.is_empty() {
            self.local(text, "Nothing is on the list. Say find and a file name first.", "The search looks only in your chosen folders.");
            return None;
        }
        if at.map(|t| t.elapsed() > Duration::from_secs(600)).unwrap_or(true) {
            self.st.lock().found_files.clear();
            self.local(text, stale, "A numbered list is good for 10 minutes.");
            return None;
        }
        if number < 1 || number as usize > files.len() {
            self.local(text, &format!("The list goes from 1 to {}.", files.len()), range_hint);
            return None;
        }
        Some(files[number as usize - 1].clone())
    }

    /// Open one listed file like a double-click. A program or script is never started this way.
    fn open_numbered(self: &Arc<Self>, text: &str, number: i64) {
        let Some(path) = self.numbered_found(text, number, "That list is from a while ago, so nothing was opened. Say find again for a fresh one.", "Say open number and one of those.") else { return };
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let speech = if crate::filetext::runs_as_program(&name) {
            format!("{name} is a program, not a document, so it was not started. Its place is on the screen if you want it.")
        } else if crate::paths::opening_blocked() {
            format!("Opened {name}.") // a test run: said as usual, nothing is opened
        } else {
            match crate::platform::open_path(&path) {
                Ok(()) => format!("Opened {name}."),
                Err(e) => format!("Windows could not open {name} ({e})."),
            }
        };
        self.local(text, &speech, &path);
    }

    /// Read a found Word or text file here and have the model sum it up (never uploaded).
    fn summarize_numbered(self: &Arc<Self>, text: &str, number: i64) {
        let Some(path) = self.numbered_found(text, number, "That list is from a while ago. Say find again for a fresh one.", "Say a number from the list.") else { return };
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let body = match crate::filetext::read_file_text(std::path::Path::new(&path)) {
            Ok(b) => b,
            Err(e) => {
                self.local(text, &e, &path);
                return;
            }
        };
        if body.trim().is_empty() {
            self.local(text, &format!("{name} has no words in it that I can read."), &path);
            return;
        }
        if self.ctl.state() != "on" {
            let shown: String = body.chars().take(1200).collect();
            self.local(text, &format!("I read {name}. Turn the AI on and ask again, and I'll sum it up."), &shown);
            return;
        }
        let limit = if self.ctl.reply_mode().num_ctx <= 4096 { 6000 } else { 20000 };
        let summary = format!("Sum up the file {name} in two or three plain sentences, then say the one thing worth acting on, if any.");
        let cut: String = body.chars().take(limit).collect();
        self.send_heard(&crate::intents::guarded_prompt(&summary, &cut), true);
    }

    fn find_files(self: &Arc<Self>, text: &str, detail: &str) {
        let (words, exts) = crate::filefind::parse_query(detail);
        if words.is_empty() && exts.is_empty() {
            self.local(text, "What should I look for? Say find, and part of the file name.", "Nothing was searched.");
            return;
        }
        let mut folders: Vec<std::path::PathBuf> = self.ctl.settings.lock().search_folders.iter().map(std::path::PathBuf::from).collect();
        if folders.is_empty() {
            let home = crate::paths::home_dir();
            folders = ["Documents", "Desktop", "Downloads", "Pictures", "Music", "Videos"].iter().map(|f| home.join(f)).collect();
        }
        let started = Instant::now();
        let mut found: Vec<(std::time::SystemTime, String)> = Vec::new();
        'roots: for root in folders {
            for entry in files_under(&root, 6) {
                if started.elapsed() > Duration::from_secs(6) || found.len() > 400 {
                    break 'roots;
                }
                let name = entry.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                let ext = entry.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                if !exts.is_empty() && !exts.contains(&ext) {
                    continue;
                }
                if !words.iter().all(|w| name.contains(w.as_str())) {
                    continue;
                }
                let when = std::fs::metadata(&entry).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                found.push((when, entry.to_string_lossy().to_string()));
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0));
        found.truncate(10);
        if found.is_empty() {
            self.local(text, "I didn't find a file like that in your usual folders.", "Nothing was opened.");
            return;
        }
        let first = std::path::Path::new(&found[0].1).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let s = if found.len() == 1 { format!("I found one: {first}.") } else { format!("I found {} files. The newest is {first}.", found.len()) };
        let d: Vec<String> = found.iter().enumerate().map(|(i, f)| format!("{}. {}", i + 1, f.1)).collect();
        {
            let mut st = self.st.lock();
            st.found_files = found.iter().map(|f| f.1.clone()).collect();
            st.found_at = Some(Instant::now());
        }
        self.local(text, &s, &format!("{}\nNothing was opened.", d.join("\n")));
    }
}

/// Files under a folder, a few levels deep, skipping hidden and app folders.
fn files_under(root: &std::path::Path, depth: usize) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, d)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name.eq_ignore_ascii_case("node_modules") || name.eq_ignore_ascii_case("AppData") {
                continue;
            }
            match e.file_type() {
                Ok(t) if t.is_dir() => {
                    if d < depth {
                        stack.push((e.path(), d + 1));
                    }
                }
                Ok(t) if t.is_file() => out.push(e.path()),
                _ => {}
            }
            if out.len() > 50_000 {
                return out;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn said_back_and_ring() {
        assert_eq!(PhraseBook::said_back("My sister is Anna"), "Your sister is Anna");
        assert_eq!(PhraseBook::said_back("I'm allergic to nuts"), "You're allergic to nuts");
        assert_eq!(PhraseBook::ring_line("to call mom"), "Time to call mom.");
        assert_eq!(PhraseBook::ring_line("timer"), "Time's up. Your timer is done.");
        assert_eq!(nudge(1, true, "", false), "Say yes to hear the rest.");
    }
    /// The whole local path, as the page drives it: a private data folder, nothing opened, nothing said aloud.
    #[test]
    fn local_commands_end_to_end() {
        let _env = crate::testenv::private();
        // Other tests share this folder and may leave a conversation behind; this one counts its own.
        crate::sessions::wipe_sessions();
        let replies: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(vec![]));
        let r2 = replies.clone();
        let emit: Emit = Arc::new(move |ev: &str, v: Value| {
            if ev == "reply" {
                r2.lock().push(v);
            }
        });
        let mut st = crate::settings::Settings::default();
        st.save_conversations = true;
        let ctl = Controller::new(st, emit.clone());
        let a = Assistant::new(ctl, emit);
        let say = |line: &str| -> String {
            replies.lock().clear();
            a.on_line(line);
            let r = replies.lock().last().cloned().unwrap_or(Value::Null);
            r["spoken"].as_str().unwrap_or("").to_string()
        };
        assert!(say("what time is it").starts_with("It's "));
        assert!(say("remember that my sister is Anna").contains("my sister is Anna"));
        assert_eq!(load_list("memory.json").len(), 1);
        assert!(say("what do you know about me").contains("your sister is Anna"));
        // Undo soon after takes the fact back.
        say("remember that I like green tea");
        assert_eq!(load_list("memory.json").len(), 2);
        say("undo");
        assert_eq!(load_list("memory.json").len(), 1);
        // A timer, then undo cancels it.
        assert!(say("set a timer for 5 minutes").contains("5 minutes"));
        assert_eq!(load_list("schedule.json").len(), 1);
        assert_eq!(say("undo"), "Alright, I cancelled the timer.");
        // Tools: the town is saved here; the weather is only offered, and "no" sends nothing.
        assert_eq!(say("my town is leeds"), "Got it, Leeds. Ask me for the weather any time.");
        assert_eq!(say("what's the weather"), "Check the weather for Leeds? The town name goes to Open-Meteo.");
        assert_eq!(say("no thanks"), "Leaving it. Nothing was sent.");
        assert_eq!(say("search the web for rust books"), "Search your own SearXNG on this PC for rust books?");
        assert_eq!(say("yes"), "Web search is off. Turn on SearXNG in Settings. Nothing was sent.");
        // Found files: a numbered list for 10 minutes; programs are never started; nothing opens in tests.
        let folder = crate::paths::data_dir().join("find-test");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("chemlab notes.txt"), "Titration on Thursday.
Bring goggles.").unwrap();
        std::fs::write(folder.join("chemlab setup.exe"), "not a real program").unwrap();
        a.ctl.settings.lock().search_folders = vec![folder.to_string_lossy().to_string()];
        assert_eq!(say("open number 1"), "Nothing is on the list. Say find and a file name first.");
        assert!(say("find chemlab").starts_with("I found 2 files."));
        assert_eq!(say("open number 7"), "The list goes from 1 to 2.");
        let listed = a.st.lock().found_files.clone();
        let exe = listed.iter().position(|f| f.ends_with(".exe")).unwrap() + 1;
        let txt = listed.iter().position(|f| f.ends_with(".txt")).unwrap() + 1;
        assert!(say(&format!("open number {exe}")).contains("is a program, not a document, so it was not started"));
        assert_eq!(say(&format!("open number {txt}")), "Opened chemlab notes.txt.");
        assert_eq!(say(&format!("summarize number {txt}")), "I read chemlab notes.txt. Turn the AI on and ask again, and I'll sum it up.");
        let _ = std::fs::remove_dir_all(&folder);
        assert!(load_list("schedule.json").is_empty());
        // A reminder two seconds out rings by itself.
        let spoken = say("remind me in 2 seconds to stretch");
        assert!(spoken.contains("stretch"), "{spoken}");
        // Wait for the ring, up to 10 s: with the whole suite running at once the check loop can be a little late.
        let rung_by = |r: &Vec<Value>| r.iter().any(|r| r["spoken"] == "Reminder: stretch.");
        let start = Instant::now();
        while !rung_by(&replies.lock()) && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(250));
        }
        let rung = rung_by(&replies.lock());
        assert!(rung, "the reminder did not ring: {:?}", replies.lock());
        assert_eq!(get(&load_list("schedule.json")[0], "fired"), "yes");
        // Goals.
        let g = say("add a goal to finish the bracket");
        assert!(g.to_lowercase().contains("bracket"), "{g}");
        assert_eq!(load_list("goals.json").len(), 1);
        // Plain replies.
        assert!(!say("thanks").is_empty());
        assert!(!say("help").is_empty());
        assert!(say("call yourself Sam").starts_with("Sam it is"));
        assert!(say("what's your name").starts_with("I'm Sam"));
        say("be yourself");
        // Everything above went into an encrypted History conversation.
        assert_eq!(crate::sessions::list_sessions().len(), 1);
        // A question with the AI off waits for the model (no model is started in a test).
        assert!(say("why is the sky blue").starts_with("Loading the model"));
        // Leave the shared folder as it was found.
        for f in ["memory.json", "schedule.json", "goals.json", "persona.json"] {
            let _ = std::fs::remove_file(crate::paths::data_dir().join(f));
        }
        crate::sessions::wipe_sessions();
    }

    /// The reminder title question, the friendlier undo, and the goals tally, as typed lines.
    #[test]
    fn reminder_title_undo_and_goal_tally() {
        let _env = crate::testenv::private();
        for f in ["schedule.json", "goals.json", "goal_count.json"] {
            let _ = std::fs::remove_file(crate::paths::data_dir().join(f));
        }
        let replies: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(vec![]));
        let r2 = replies.clone();
        let emit: Emit = Arc::new(move |ev: &str, v: Value| {
            if ev == "reply" {
                r2.lock().push(v);
            }
        });
        let ctl = Controller::new(crate::settings::Settings::default(), emit.clone());
        let a = Assistant::new(ctl, emit);
        let say = |line: &str| -> String {
            replies.lock().clear();
            a.on_line(line);
            let r = replies.lock().last().cloned().unwrap_or(Value::Null);
            r["spoken"].as_str().unwrap_or("").to_string()
        };
        let texts = || load_list("schedule.json").iter().map(|i| get(i, "text")).collect::<Vec<_>>();

        // No title: the time is confirmed, then the title is asked for and the next line names it.
        for line in ["remind me in 10 minutes", "set a reminder for 10 minutes", "set a reminder in 10 minutes"] {
            let _ = std::fs::remove_file(crate::paths::data_dir().join("schedule.json"));
            let s = say(line);
            assert_eq!(s, "Alright, the timer will be set for 10 minutes. What should the title for this reminder be?", "{line}");
            assert_eq!(say("take out the trash"), "Alright, the title is: Take out the trash.", "{line}");
            assert_eq!(texts(), vec!["Take out the trash"], "{line}");
        }
        // "Call it ..." works; "no" keeps the stand-in.
        let _ = std::fs::remove_file(crate::paths::data_dir().join("schedule.json"));
        say("remind me in 5 minutes");
        assert_eq!(say("call it laundry"), "Alright, the title is: Laundry.");
        say("remind me in 20 minutes");
        assert_eq!(say("no"), "Alright, it stays as Reminder.");
        assert_eq!(texts(), vec!["Laundry", "Reminder"]);
        // Undo right after the question cancels the reminder, not names it "undo".
        say("remind me in 30 minutes");
        assert_eq!(texts().len(), 3);
        let s = say("yes undo that");
        assert_eq!(s, "Alright, I undid that.");
        assert_eq!(texts().len(), 2);
        // With a title it is one short sentence.
        let s = say("remind me in 15 minutes to stretch");
        assert_eq!(s, "Alright, the timer will be set for 15 minutes. Title: stretch.");
        assert!(!s.contains("undo"));
        // Other ways of saying undo.
        for line in ["undo it please", "please undo", "cancel that", "scratch that", "take it back", "never mind that", "oops undo"] {
            say("remind me in 40 minutes to call the bank");
            let before = texts().len();
            let s = say(line);
            assert_eq!(texts().len(), before - 1, "{line} -> {s}");
        }
        // A timer is short too.
        assert_eq!(say("set a timer for 5 minutes"), "Alright, the timer will be set for 5 minutes.");
        assert_eq!(say("undo"), "Alright, I cancelled the timer.");

        // Goals: the tally starts where it was left and goes up by one per finished goal.
        crate::goals::set_completed_count(9);
        say("add a goal to finish the bracket");
        let done = say("I finished goal 1");
        assert!(done.contains("10 goals completed"), "{done}");
        assert_eq!(crate::goals::completed_count(), 10);
        // Finishing it twice doesn't count twice.
        say("mark goal 1 done");
        assert_eq!(crate::goals::completed_count(), 10);
        // Other ways of saying it: by its words, and "goal 1 is done".
        say("add a goal to clean my room");
        say("add a goal to read chapter four");
        let s = say("I finished cleaning my room");
        assert!(!s.contains("goals completed"), "a loose match should not count: {s}");
        let s = say("I'm done with clean my room");
        assert!(s.contains("11"), "{s}");
        let s = say("goal 1 is done");
        assert!(s.contains("12"), "{s}");
        let s = say("how many goals have I completed");
        assert_eq!(s, "You've completed 12 goals so far. Keep it up!");
        // "Reminder in 5 minutes" is a reminder, not a question for the AI.
        assert!(say("reminder in 5 minutes").starts_with("Alright, the timer will be set for 5 minutes."));
        say("no");
        // Every way of asking for a reminder gets the same answer.
        for line in ["create a reminder for 5 minutes", "make a reminder for 5 minutes", "i need a reminder in 5 minutes",
            "new reminder in 5 minutes", "can you remind me in 5 minutes", "please remind me in 5 minutes", "set a reminder for 5 minutes"] {
            assert_eq!(say(line), "Alright, the timer will be set for 5 minutes. What should the title for this reminder be?", "{line}");
            assert_eq!(say("no"), "Alright, it stays as Reminder.", "{line}");
        }
        // Same answer every time for the same command.
        let first = say("what time is it");
        assert!(first.starts_with("It's "));
        assert_eq!(&say("what time is it")[..5], &first[..5]);
        // Goals by other words.
        say("add a goal to water the plants");
        let s = say("check off goal 1");
        assert!(s.starts_with("Alright, Water the plants is done."), "{s}");
        say("create a goal to fix the bike");
        assert_eq!(say("get rid of goal 1"), "Alright, I removed the goal: Fix the bike.");

        for f in ["schedule.json", "goals.json", "goal_count.json"] {
            let _ = std::fs::remove_file(crate::paths::data_dir().join(f));
        }
        crate::sessions::wipe_sessions();
    }

    /// The new pieces next to the old ones: undo order, goal undo, alarms, the title wait next to other commands.
    #[test]
    fn sources_are_real_and_kept() {
        let _env = crate::testenv::private();
        for f in ["sources.json", "sources_meta.json"] {
            let _ = std::fs::remove_file(crate::paths::data_dir().join(f));
        }
        let replies: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(vec![]));
        let r2 = replies.clone();
        let emit: Emit = Arc::new(move |ev: &str, v: Value| {
            if ev == "reply" {
                r2.lock().push(v);
            }
        });
        let ctl = Controller::new(crate::settings::Settings::default(), emit.clone());
        let a = Assistant::new(ctl, emit);
        let said = |line: &str| -> (String, String) {
            replies.lock().clear();
            a.on_line(line);
            let r = replies.lock().last().cloned().unwrap_or(Value::Null);
            (r["spoken"].as_str().unwrap_or("").to_string(), r["detail"].as_str().unwrap_or("").to_string())
        };
        let say = |line: &str| said(line).0;

        // No search behind the answer: say so, and invent nothing.
        assert!(say("cite your sources").starts_with("That answer came from the AI on this PC"));
        assert_eq!(say("save that citation"), "There's nothing to save yet. Say cite this on a web page, or look something up first.");

        // A search answer: its pages are cited, and kept with the question.
        a.st.lock().web_sources = Some(("why are bees important".into(), vec![
            ("Honeybee - Wikipedia".into(), "https://en.wikipedia.org/wiki/Honeybee".into()),
            ("Why bees matter".into(), "https://www.example.org/bees".into()),
        ]));
        let (s, d) = said("what are your sources");
        assert!(s.starts_with("That answer used 2 web pages."), "{s}");
        assert!(d.contains("Honeybee") && d.contains("example.org"), "{d}");
        assert_eq!(say("i'm working on my bee essay"), "Alright, you're working on Bee essay. Citations you save go there.");
        assert_eq!(say("save those sources"), "Alright, I saved 2 sources to Bee essay.");
        assert_eq!(say("save those sources"), "Those are already saved in Bee essay.");
        // Undo takes back the whole save, both pages.
        assert_eq!(say("undo"), "Alright, I undid that.");
        assert!(say("what are my sources").starts_with("Bee essay has no saved sources yet"));
        assert!(say("what project am i on").starts_with("You're working on Bee essay. It has no saved sources yet."));
        assert_eq!(say("save those sources"), "Alright, I saved 2 sources to Bee essay.");
        assert!(say("what are my sources").starts_with("Bee essay has 2 sources"));
        assert!(said("show my sources").1.contains("Used for: why are bees important"));
        assert!(say("make a works cited").contains("for Bee essay"));
        assert!(say("what project am i on").starts_with("You're working on Bee essay. It has 2 saved sources."));

        // A new project by name, from the window's citation.
        a.st.lock().web_sources = None;
        a.st.lock().last_source = Some(crate::sources::from_result("Cells", "https://example.com/cells"));
        assert_eq!(a.cite_save(), "Saved to Bee essay.");
        assert_eq!(a.cite_save(), "Already saved in Bee essay.");
        assert_eq!(say("save that to my biology report"), "Alright, I saved that to Biology report.");
        assert!(say("list my projects").contains("Biology report, with 1 source"));
        assert_eq!(say("undo"), "Alright, I undid that.");
        assert_eq!(say("list my projects"), "Your projects: Bee essay, with 3 sources; Biology report, with none yet.");
        assert!(say("undo").starts_with("There's nothing to undo"), "one change only");
        // Other commands still work around it.
        assert!(say("what time is it").starts_with("It's "));
        for f in ["sources.json", "sources_meta.json"] {
            let _ = std::fs::remove_file(crate::paths::data_dir().join(f));
        }
    }

    #[test]
    fn features_work_together() {
        let _env = crate::testenv::private();
        for f in ["schedule.json", "goals.json", "goal_count.json", "memory.json"] {
            let _ = std::fs::remove_file(crate::paths::data_dir().join(f));
        }
        let replies: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(vec![]));
        let r2 = replies.clone();
        let emit: Emit = Arc::new(move |ev: &str, v: Value| {
            if ev == "reply" {
                r2.lock().push(v);
            }
        });
        let ctl = Controller::new(crate::settings::Settings::default(), emit.clone());
        let a = Assistant::new(ctl, emit);
        let say = |line: &str| -> String {
            replies.lock().clear();
            a.on_line(line);
            let r = replies.lock().last().cloned().unwrap_or(Value::Null);
            r["spoken"].as_str().unwrap_or("").to_string()
        };
        let reminders = || load_list("schedule.json").iter().map(|i| get(i, "text")).collect::<Vec<_>>();

        // Alarms say alarm, not timer, and never ask for a title.
        assert!(say("set an alarm for 7 am").starts_with("Alright, the alarm will be set for 7:00 AM"));
        assert!(say("wake me up at 6").starts_with("Alright, the alarm will be set for 6:00 AM"));
        assert_eq!(say("undo"), "Alright, I undid that.");
        // Undo takes back the last change only; the alarm before it stays.
        assert_eq!(say("undo"), "There's nothing to undo. A change can be undone for 30 seconds after it's made.");
        assert_eq!(reminders().len(), 1);
        let _ = std::fs::remove_file(crate::paths::data_dir().join("schedule.json"));

        // "Yes" or "okay" to the title question keeps Reminder.
        for answer in ["yes", "okay", "sure"] {
            say("remind me in 5 minutes");
            assert_eq!(say(answer), "Alright, it stays as Reminder.", "{answer}");
        }
        assert_eq!(reminders(), vec!["Reminder", "Reminder", "Reminder"]);
        let _ = std::fs::remove_file(crate::paths::data_dir().join("schedule.json"));

        // A command while the title is awaited is answered; the next line is not taken as a title.
        say("remind me in 5 minutes");
        assert!(say("what time is it").starts_with("It's "));
        assert_eq!(reminders(), vec!["Reminder"]);
        let s = say("laundry");
        assert_ne!(s, "Alright, the title is: Laundry.");
        assert_eq!(reminders(), vec!["Reminder"]);
        let _ = std::fs::remove_file(crate::paths::data_dir().join("schedule.json"));

        // Undo takes back the newest change: a reminder made after a timer, not the timer.
        say("set a timer for 5 minutes");
        say("remind me in 10 minutes to call the bank");
        assert_eq!(reminders().len(), 2);
        assert_eq!(say("undo"), "Alright, I undid that.");
        assert_eq!(reminders(), vec!["Timer"]);
        assert_eq!(say("undo"), "There's nothing to undo. A change can be undone for 30 seconds after it's made.");
        assert_eq!(say("cancel the timer"), "Alright, I cancelled the timer.");
        assert!(reminders().is_empty());

        // Finishing a goal, then undo: the goal opens again and the tally goes back.
        crate::goals::set_completed_count(9);
        say("add a goal to water the plants");
        let s = say("I finished goal 1");
        assert!(s.contains("10"), "{s}");
        assert_eq!(say("undo"), "Alright, I undid that. Water the plants is open again.");
        assert_eq!(crate::goals::completed_count(), 9);
        assert_eq!(load_list("goals.json").len(), 1, "undo must not delete the goal");
        assert_eq!(get(&load_list("goals.json")[0], "done"), "");
        // A timer, then a finished goal, then undo: the goal (newest), not the timer.
        say("set a timer for 3 minutes");
        say("I finished goal 1");
        assert_eq!(crate::goals::completed_count(), 10);
        assert!(say("undo").contains("is open again"));
        assert_eq!(reminders(), vec!["Timer"], "the timer stays");
        assert_eq!(say("cancel the timer"), "Alright, I cancelled the timer.");

        // A memory saved, then undo, still works next to all of this.
        say("remember that my locker is 42");
        assert_eq!(load_list("memory.json").len(), 1);
        assert_eq!(say("undo"), "Alright, I undid that.");
        assert!(load_list("memory.json").is_empty());

        // The briefing still reads reminders and goals.
        say("remind me in 20 minutes to stretch");
        assert!(!say("brief me").is_empty());

        for f in ["schedule.json", "goals.json", "goal_count.json", "memory.json"] {
            let _ = std::fs::remove_file(crate::paths::data_dir().join(f));
        }
        crate::sessions::wipe_sessions();
    }

    #[test]
    fn ranks_by_shared_words() {
        let facts = vec!["my sister is Anna".to_string(), "I like green tea".to_string()];
        assert_eq!(rank_texts("what is my sister called", &facts, 2), vec!["my sister is Anna".to_string()]);
    }
}

// ---- linked accounts (shell._refresh_inbox, _start_google, the 15-minute checks) ----------------

static INBOX_BUSY: AtomicBool = AtomicBool::new(false);
static GOOGLE_BUSY: AtomicBool = AtomicBool::new(false);
static DRIVE_BUSY: AtomicBool = AtomicBool::new(false);
const POLL: Duration = Duration::from_secs(15 * 60);

impl Assistant {
    pub fn inbox_rows(&self) -> Vec<String> { self.st.lock().inbox_rows.clone() }

    fn set_inbox(&self, rows: Vec<String>) {
        self.st.lock().inbox_rows = rows.clone();
        self.emit("inbox", json!(rows));
    }

    fn account_note(&self, text: &str) { self.emit("accounts_note", json!(text)); }

    /// An expired account is one notice with one fix. The rest keep working.
    fn notice_expired(&self, inbox: &crate::accounts::Inbox) {
        if let Some(line) = inbox.problems.iter().find(|l| l.contains("sign-in expired")) {
            let account = line.split(':').next().unwrap_or("An account");
            self.emit("notice", json!(format!("{account}: sign-in expired. Mail and calendar from that account are paused; the rest still work. Sign in again on Settings, Accounts and home.")));
        }
    }

    /// The Inbox list and a spoken summary, every linked account ("check my mail", Check now).
    pub fn refresh_inbox(self: &Arc<Self>, heard: &str, lead: &str) {
        let st = self.ctl.settings.lock().clone();
        let accounts = crate::accounts::linked_accounts(&st);
        let feed = crate::accounts::feed_linked(&st);
        if accounts.is_empty() && !feed {
            self.set_inbox(vec!["Nothing is linked yet. Sign in on Settings, Accounts and home.".into()]);
            let s = "Nothing is linked yet. Sign in to Google, Microsoft or add Blackboard on Settings, Accounts and home. Nothing was sent.";
            self.account_note(s);
            self.local(heard, s, "");
            return;
        }
        if INBOX_BUSY.swap(true, Ordering::SeqCst) {
            self.local(heard, "I'm already reading the linked accounts.", "");
            return;
        }
        drop(accounts);
        self.account_note("Reading linked accounts. Mail, calendar, and Drive names only.");
        self.set_reply(heard, "Reading the linked accounts…", "Read only. The tokens stay out of the log.");
        let (me, heard, lead) = (self.clone(), heard.to_string(), lead.to_string());
        std::thread::spawn(move || {
            let inbox = crate::accounts::read_all(&st, true, false);
            INBOX_BUSY.store(false, Ordering::SeqCst);
            me.set_inbox(if inbox.rows.is_empty() { inbox.problems.clone() } else { inbox.rows.clone() });
            me.notice_expired(&inbox);
            let only = if lead == "mail" || lead == "calendar" { lead.as_str() } else { "" };
            let mut speech = crate::accounts::spoken(&inbox, &lead, only);
            if speech.is_empty() {
                speech = "Nothing new on the linked accounts.".into();
            }
            me.account_note(&speech);
            me.set_reply(&heard, &speech, "Read only. The tokens stay out of the log.");
            me.note_local(&heard, &speech);
            if !me.busy() {
                me.speak(&speech);
            }
        });
    }

    /// Mail and calendar said aloud, or only what is new since the last check. True when a read started.
    fn start_google(self: &Arc<Self>, kind: &str, speak_errors: bool, only_new: bool, off_alert: bool) -> bool {
        let st = self.ctl.settings.lock().clone();
        if !(st.google_enabled || st.microsoft_enabled || st.blackboard_enabled) {
            return false;
        }
        let accounts = crate::accounts::linked_accounts(&st);
        let feed = !only_new && crate::accounts::feed_linked(&st);
        if accounts.is_empty() && !feed {
            return false;
        }
        drop(accounts);
        if GOOGLE_BUSY.swap(true, Ordering::SeqCst) {
            return false;
        }
        let (me, kind) = (self.clone(), kind.to_string());
        std::thread::spawn(move || {
            let inbox = crate::accounts::read_all(&st, feed, only_new);
            GOOGLE_BUSY.store(false, Ordering::SeqCst);
            if !only_new {
                if !inbox.rows.is_empty() {
                    me.set_inbox(inbox.rows.clone());
                }
                me.notice_expired(&inbox);
                let only = if kind == "mail" || kind == "calendar" { kind.as_str() } else { "" };
                let speech = crate::accounts::spoken(&inbox, &kind, only);
                let speech = if speech.is_empty() { "Nothing new on the linked accounts.".to_string() } else { speech };
                let failed = speech.starts_with("Google did not") || speech.starts_with("Google refused") || speech.starts_with("Google sent");
                me.account_note(&speech);
                me.set_reply("google", &speech, "Read only. The tokens stay out of the log.");
                me.note_local("google", &speech);
                if (speak_errors || !failed) && !me.busy() {
                    me.speak(&speech);
                }
                return;
            }
            let seen = crate::accounts::load_seen();
            let (mut speech, updated) = crate::accounts::fresh_lines(&inbox.fresh_ids, &inbox.fresh_titles, &seen);
            if speech.is_empty() {
                if let (true, Some(p)) = (speak_errors, inbox.problems.first()) {
                    speech = p.clone();
                }
            }
            if speech.starts_with("New from ") {
                crate::accounts::save_seen_keeping(&updated, &inbox.fresh_ids);
                me.account_note(&speech);
                me.set_reply("google", &speech, "Read only. The tokens stay out of the log.");
                if off_alert && me.ctl.state() != "on" {
                    // The AI is off: the Windows voice says it, and nothing is loaded.
                    if !me.busy() {
                        me.speak(&speech);
                    }
                    return;
                }
                if !me.busy() {
                    me.speak(&speech);
                }
            } else if speak_errors && !speech.is_empty() {
                me.account_note(&speech);
            }
        });
        true
    }

    /// Every second from the reminders thread: the 15-minute checks and the weekly sign-in warning.
    fn account_tick(self: &Arc<Self>) {
        let state = self.ctl.state();
        let st = self.ctl.settings.lock().clone();
        let linked = st.google_enabled || st.microsoft_enabled;
        if !linked {
            return;
        }
        let due = |at: Option<Instant>| at.map(|t| t.elapsed() >= POLL).unwrap_or(false);
        if state == "on" && due(self.st.lock().google_poll_at) {
            self.st.lock().google_poll_at = Some(Instant::now());
            self.start_google("both", false, true, false);
            self.warn_google_week();
        } else if (state == "off" || state == "game") && st.alerts_when_off && due(self.st.lock().off_poll_at) {
            self.st.lock().off_poll_at = Some(Instant::now());
            // Quiet hours skip it entirely.
            if !crate::quiet::alerts_silenced(st.quiet_hours, &st.quiet_start, &st.quiet_end) {
                self.start_google("both", false, true, true);
                self.warn_google_week();
            }
        }
    }

    /// A day before Google's weekly sign-out, one notice a day.
    fn warn_google_week(&self) {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.st.lock().google_week_warned == today {
            return;
        }
        for w in [crate::accounts::Which::Google, crate::accounts::Which::School] {
            let bundle = crate::accounts::load_bundle(w).ok().flatten();
            let warning = crate::accounts::signout_warning(bundle.as_ref(), w.name(), chrono::Utc::now().timestamp());
            if !warning.is_empty() {
                self.st.lock().google_week_warned = today;
                self.emit("notice", json!(warning));
                self.ctl.remember(&warning);
                return;
            }
        }
    }

    /// One Drive file as plain text. It is read, never uploaded or saved.
    fn read_drive_file(self: &Arc<Self>, text: &str, name: &str) {
        let st = self.ctl.settings.lock().clone();
        if !st.google_enabled {
            self.local(text, "Google is off. Turn it on and sign in on Settings, Accounts and home. Nothing was sent.", "");
            return;
        }
        if DRIVE_BUSY.swap(true, Ordering::SeqCst) {
            self.local(text, "I'm still reading the last Drive file. Ask again in a moment.", "Nothing new was sent.");
            return;
        }
        self.set_reply(text, &format!("Looking in Drive for {name}…"), "Only the file's text is read. Nothing is uploaded.");
        let (me, text, name) = (self.clone(), text.to_string(), name.to_string());
        std::thread::spawn(move || {
            let got = crate::accounts::token_for(crate::accounts::Which::Google, &st.google_client_id)
                .and_then(|t| t.ok_or_else(|| "Google is not signed in. Sign in on Settings, Accounts and home.".to_string()))
                .and_then(|t| crate::accounts::drive_text(&name, &t));
            DRIVE_BUSY.store(false, Ordering::SeqCst);
            match got {
                Err(e) => {
                    me.set_reply(&text, &e, "Nothing was changed in Drive.");
                    me.speak(&e);
                }
                Ok((found, body)) if body.trim().is_empty() => {
                    let s = format!("{found} has no words in it that I can read.");
                    me.set_reply(&text, &s, "Nothing was changed in Drive.");
                    me.speak(&s);
                }
                Ok((found, body)) => {
                    if me.ctl.state() != "on" {
                        let s = format!("I read {found} from Drive. Turn the AI on and ask again, and I'll sum it up.");
                        me.set_reply(&text, &s, &body.chars().take(1200).collect::<String>());
                        me.speak(&s);
                        return;
                    }
                    let limit = if me.ctl.reply_mode().num_ctx <= 4096 { 6000 } else { 20000 };
                    let summary = format!("Sum up the Drive file {found} in two or three plain sentences, then say the one thing worth acting on, if any.");
                    let cut: String = body.chars().take(limit).collect();
                    me.send_heard(&crate::intents::guarded_prompt(&summary, &cut), true);
                }
            }
        });
    }
}

// ---- the Citation window (citation_panel.py) -------------------------------------------------

impl Assistant {
    pub fn cite_view(&self, style: Option<&str>) -> Option<Value> {
        use crate::citations as c;
        let mut st = self.st.lock();
        let source = st.last_source.clone()?;
        let style = match style {
            Some(s) if !s.is_empty() => {
                // A style picked in the window is the new default, as in the Python app.
                if s != "all" {
                    st.cite_style = s.to_string();
                }
                st.cite_shown = s.to_string();
                st.last_copy = c::plain(&if s == "all" { c::every_style(&source) } else { c::cite(&source, s) });
                s.to_string()
            }
            _ => if st.cite_shown.is_empty() { st.cite_style.clone() } else { st.cite_shown.clone() },
        };
        let text = if style == "all" { c::every_style(&source) } else { c::block(&source, &style) };
        let html = text.split("\n\n").map(|p| c::rich(p).replace('\n', "<br>")).collect::<Vec<_>>().join("<br><br>");
        let mut styles: Vec<(String, String)> = c::style_keys().into_iter().map(|k| { let n = c::style_name(&k); (k, n) }).collect();
        styles.push(("all".into(), "Every style".into()));
        Some(json!({"title": if source.title.is_empty() { source.url.clone() } else { source.title.clone() }, "html": html, "note": st.cite_note, "style": style, "styles": styles}))
    }

    pub fn cite_copy(&self, style: &str, plain: bool) -> String {
        use crate::citations as c;
        let Some(source) = self.st.lock().last_source.clone() else { return "There is no citation yet.".into() };
        let clip = if style == "all" { c::every_style(&source) } else { c::cite(&source, style) };
        let ok = if plain {
            crate::platform::set_clipboard(&c::plain(&clip))
        } else {
            let html = clip.split("\n\n").map(|p| c::rich(p).replace('\n', "<br>")).collect::<Vec<_>>().join("<br><br>");
            crate::platform::set_clipboard_rich(&c::plain(&clip), &html)
        };
        self.st.lock().last_copy = c::plain(&clip);
        if ok { "Copied.".into() } else { "The clipboard was busy. Try Copy again.".into() }
    }
}

impl Assistant {
    /// "Read my draft": the Google Doc you are writing, said back, plain text only.
    fn read_draft(self: &Arc<Self>, text: &str) {
        let st = self.ctl.settings.lock().clone();
        if !st.google_enabled {
            self.local(text, "Google is off. Turn it on under Tools, then open the Google Doc. Nothing was read.", "");
            return;
        }
        if DRIVE_BUSY.swap(true, Ordering::SeqCst) {
            self.set_reply("draft", "I'm already reading the Google Doc.", "Nothing else was sent.");
            return;
        }
        let front = crate::platform::foreground_window_title();
        self.set_reply("draft", "Reading the Google Doc you are writing.", "Plain text only. The file stays in Drive.");
        let me = self.clone();
        std::thread::spawn(move || {
            let r = crate::accounts::open_draft(&st, &front, 4000, true);
            DRIVE_BUSY.store(false, Ordering::SeqCst);
            let speech = match r {
                Err(_) => "Sign in with Google on Tools first. Nothing was read.".to_string(),
                Ok(None) => "I don't see a Google Doc on the linked account. Open the doc you are writing, or edit it, and ask again.".to_string(),
                Ok(Some((speech, _))) => speech,
            };
            me.set_reply("draft", &speech, "Read from Google Drive. The file was not downloaded.");
            me.note_local("draft", &speech);
            me.speak(&speech);
        });
    }
}

/// Add a shown reply to the transcript. A status line ("Thinking on this PC…") is replaced
/// by the answer that follows it for the same question.
fn record_turn(t: &mut Vec<(String, String, String)>, heard: &str, spoken: &str, detail: &str) {
    if spoken.trim().is_empty() && detail.trim().is_empty() { return; }
    let entry = (heard.trim().to_string(), spoken.trim().to_string(), detail.trim().to_string());
    match t.last_mut() {
        Some(last) if last.0 == entry.0 && !entry.0.is_empty() => *last = entry,
        _ => t.push(entry),
    }
    if t.len() > 300 { t.remove(0); }
}

fn transcript_text(t: &[(String, String, String)]) -> String {
    t.iter()
        .map(|(heard, spoken, detail)| {
            let mut block = String::new();
            if !heard.is_empty() { block += &format!("You: {heard}\n"); }
            let answer = [spoken.as_str(), detail.as_str()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join("\n\n");
            block += &format!("BabySitter: {answer}");
            block
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod transcript_tests {
    use super::*;

    #[test]
    fn keeps_each_answer_once() {
        let mut t = vec![];
        record_turn(&mut t, "what is ohms law", "", "Thinking on this PC…");
        record_turn(&mut t, "what is ohms law", "Voltage equals current times resistance.", "V = I × R.");
        record_turn(&mut t, "", "", "");
        record_turn(&mut t, "set a timer for 5 minutes", "Timer set for five minutes.", "");
        assert_eq!(t.len(), 2);
        assert_eq!(transcript_text(&t), "You: what is ohms law\nBabySitter: Voltage equals current times resistance.\n\nV = I × R.\n\nYou: set a timer for 5 minutes\nBabySitter: Timer set for five minutes.");
    }
}

#[cfg(test)]
mod title_or_request {
    use super::looks_like_request;

    #[test]
    fn everyday_titles_stay_titles() {
        for t in ["take out the trash", "call mom", "laundry", "check the oven", "stretch", "drink water", "feed the dog", "homework",
            "pick up the kids", "meeting", "start dinner", "turn off the stove", "study for the test", "pay rent", "email the professor",
            "take my medicine", "call it laundry", "it's the dentist", "no", "skip", "move the car", "water the plants", "dentist appointment",
            "finish the bracket", "go to bed", "take a break", "clean my room", "read chapter four", "check my email later"] {
            assert!(!looks_like_request(t), "{t} should become the title");
        }
    }

    #[test]
    fn commands_and_questions_still_work() {
        for t in ["what time is it", "undo", "what's my next reminder", "stop", "say that again", "what can you do",
            "how long is left on my timer", "what's the weather like today", "is it going to rain"] {
            assert!(looks_like_request(t), "{t} should be handled as usual");
        }
    }
}

// ---- the sources library ----------------------------------------------------------------------------

impl Assistant {
    fn cite_style_now(&self) -> String {
        let s = self.st.lock().cite_style.clone();
        if s.is_empty() || s == "all" { "mla".into() } else { s }
    }

    /// Check a KiCad board file and say what was found. Read only; the file isn't changed.
    pub fn check_board(self: &Arc<Self>, name: &str, text: &str) {
        let shown = if name.trim().is_empty() { "the board".to_string() } else { name.trim().to_string() };
        match crate::kicad::check(text) {
            Ok(f) => {
                let (speech, detail) = crate::kicad::report(&shown, &f);
                self.local(&format!("check {shown}"), &speech, &detail);
            }
            Err(e) => self.local(&format!("check {shown}"), &format!("I couldn't check {shown}. {e}"), "Pick the .kicad_pcb file from your KiCad project folder."),
        }
    }

    fn do_sources(self: &Arc<Self>, q: &QuickCommand, text: &str) {
        use crate::sources as src;
        match q.kind.as_str() {
            "pnote_add" => {
                let p = src::current_project();
                crate::projnotes::add(&p, &q.detail);
                self.changed("projnotes");
                self.local(text, &format!("Noted for {p}."), &format!("Kept with {p} on this PC, encrypted. Say \"what are my project notes\" to hear them, or \"delete the last project note\" to take it back."));
            }
            "datasheets_list" => {
                let items = crate::datasheets::list();
                self.local(text, &crate::datasheets::list_speech(&items), "Add or remove them on the Desk page. Only their words are kept, on this PC.");
            }
            "datasheet_forget" => {
                let s = match crate::datasheets::remove_named(&q.detail) {
                    Some(n) => { self.changed("datasheets"); format!("Forgot the {n} datasheet.") }
                    None => format!("I don't have a datasheet for {}.", q.detail),
                };
                self.local(text, &s, "");
            }
            "pnote_list" => {
                let p = src::current_project();
                let items = crate::projnotes::in_project(&p);
                let detail = items.iter().map(|i| format!("• {}", get(i, "text"))).collect::<Vec<_>>().join("\n");
                self.local(text, &crate::projnotes::list_speech(&p, &items), &detail);
            }
            "pnote_undo" => {
                let p = src::current_project();
                let s = match crate::projnotes::remove_last(&p) {
                    Some(i) => { self.changed("projnotes"); format!("Deleted the note: {}.", get(&i, "text")) }
                    None => format!("There are no notes for {p}."),
                };
                self.local(text, &s, "");
            }
            "cite_sources" => self.cite_sources(text),
            "source_save" => self.save_sources(&q.detail, text),
            "source_project" => {
                if q.detail.trim().is_empty() {
                    let p = src::current_project();
                    let n = src::in_project(&p).len();
                    let has = match n { 0 => "no saved sources yet".to_string(), 1 => "1 saved source".to_string(), n => format!("{n} saved sources") };
                    self.local(text, &format!("You're working on {p}. It has {has}."),
                        "Say: I'm working on my history paper, to switch.");
                } else {
                    let p = src::set_current_project(&q.detail);
                    self.changed("sources");
                    self.local(text, &format!("Alright, you're working on {p}. Citations you save go there."), "Saved on this PC.");
                }
            }
            "source_projects" => {
                let s = src::projects_speech(&src::projects(), &src::current_project());
                self.local(text, &s, &format!("Working on: {}", src::current_project()));
            }
            "sources_list" => {
                let p = if q.detail.trim().is_empty() { src::current_project() } else { src::project_name(&q.detail) };
                let items = src::in_project(&p);
                let detail = if items.is_empty() { String::new() } else { src::list_detail(&items, &self.cite_style_now()) };
                self.local(text, &src::list_speech(&p, &items), &detail);
            }
            "works_cited" => {
                let (project, style) = q.detail.split_once('|').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((q.detail.clone(), String::new()));
                let p = if project.trim().is_empty() { src::current_project() } else { src::project_name(&project) };
                let style = if style.is_empty() { self.cite_style_now() } else { style };
                let items = src::in_project(&p);
                if items.is_empty() {
                    self.local(text, &format!("{p} has no saved sources yet, so there's no list to make."), "After a citation, say save that citation.");
                    return;
                }
                let (copied, plain) = self.copy_works_cited(&p, &style);
                let label = Self::style_label(&style);
                let n = items.len();
                let s = if copied {
                    format!("Alright, I copied the {label} {} for {p}. It has {n} {}.", src::list_heading(&style).to_lowercase(), if n == 1 { "source" } else { "sources" })
                } else {
                    format!("Here's the {} for {p}. I couldn't reach the clipboard.", src::list_heading(&style).to_lowercase())
                };
                self.local(text, &s, &plain);
            }
            _ => {}
        }
    }

    /// Copy a project's list (with its heading) as rich text. (copied, the plain text).
    pub fn copy_works_cited(&self, project: &str, style: &str) -> (bool, String) {
        use crate::citations as c;
        let items = crate::sources::in_project(project);
        let body = crate::sources::works_cited(&items, style);
        let heading = crate::sources::list_heading(style);
        let plain = format!("{heading}\n\n{}", c::plain(&body));
        let html = format!("<p style=\"text-align:center\">{heading}</p>{}", body.split("\n\n").map(|p| format!("<p>{}</p>", c::rich(p))).collect::<String>());
        let ok = crate::platform::set_clipboard_rich(&plain, &html);
        self.st.lock().last_copy = plain.clone();
        (ok, plain)
    }

    /// "Cite your sources": the pages the last answer came from, or an honest "there were none".
    fn cite_sources(self: &Arc<Self>, text: &str) {
        use crate::citations as c;
        let web = self.st.lock().web_sources.clone();
        let Some((question, pages)) = web else {
            let (last, was_citation) = {
                let st = self.st.lock();
                (st.last_source.clone(), st.reply.0 == "citation")
            };
            if let Some(s) = last.filter(|_| was_citation) {
                let title = if s.title.is_empty() { s.url.clone() } else { s.title.clone() };
                self.local(text, &format!("The citation is for {title}. Say save that citation to keep it."), &c::plain(&c::cite(&s, &self.cite_style_now())));
                return;
            }
            self.local(text,
                "That answer came from the AI on this PC, not from a web page, so there's no real source to cite. Say look up, and your question, to get an answer with sources.",
                "BabySitter only cites pages it actually used. It never makes up an author, title, date or link.");
            return;
        };
        let style = self.cite_style_now();
        let sources: Vec<c::Source> = pages.iter().map(|(t, u)| crate::sources::from_result(t, u)).collect();
        let detail = sources.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, c::plain(&c::cite(s, &style)))).collect::<Vec<_>>().join("\n\n");
        let n = sources.len();
        {
            let mut st = self.st.lock();
            st.last_source = sources.first().cloned();
            st.shown_sources = sources;
            st.shown_sources_for = question;
        }
        let s = format!("That answer used {n} web {}. {} below, in {}. Say save those sources to keep {}.",
            if n == 1 { "page" } else { "pages" }, if n == 1 { "It's" } else { "They're" }, Self::style_label(&style), if n == 1 { "it" } else { "them" });
        self.local(text, &s, &format!("{detail}\n\nMade from each page's title and address. Check the author and date before you hand it in."));
    }

    /// "Save that citation" / "save those sources to my history paper".
    fn save_sources(self: &Arc<Self>, target: &str, text: &str) {
        use crate::sources as src;
        let (shown, shown_for, last, web) = {
            let st = self.st.lock();
            (st.shown_sources.clone(), st.shown_sources_for.clone(), st.last_source.clone(), st.web_sources.clone())
        };
        let last_was_citation = self.st.lock().reply.0 == "citation";
        // The pages just listed by "cite your sources" first; then the last web answer's pages; then the last citation.
        let (sources, question): (Vec<crate::citations::Source>, String) = if !shown.is_empty() {
            (shown, shown_for)
        } else if let Some((q, pages)) = web.filter(|_| !last_was_citation) {
            (pages.iter().map(|(t, u)| src::from_result(t, u)).collect(), q)
        } else if let Some(s) = last {
            (vec![s], String::new())
        } else {
            self.local(text, "There's nothing to save yet. Say cite this on a web page, or look something up first.", "");
            return;
        };
        let project = if target.trim().is_empty() { src::current_project() } else { src::set_current_project(target) };
        let ids: Vec<String> = sources.iter().filter_map(|s| src::save_id(s, &project, &question)).collect();
        let added = ids.len();
        {
            let mut st = self.st.lock();
            st.shown_sources.clear();
            st.shown_sources_for.clear();
        }
        self.remember_sources_undo(ids);
        self.changed("sources");
        let s = match (added, sources.len()) {
            (0, 1) => format!("That's already saved in {project}."),
            (0, _) => format!("Those are already saved in {project}."),
            (1, 1) => format!("Alright, I saved that to {project}."),
            (a, _) => format!("Alright, I saved {a} {} to {project}.", if a == 1 { "source" } else { "sources" }),
        };
        self.local(text, &s, "On the Desk page, under Sources. Say make a works cited when you're ready.");
    }

    /// The Citation window's Save button: the citation on show, into the current project.
    pub fn cite_save(&self) -> String {
        let Some(s) = self.st.lock().last_source.clone() else { return "There is no citation yet.".into() };
        let project = crate::sources::current_project();
        let id = crate::sources::save_id(&s, &project, "");
        let added = id.is_some();
        self.remember_sources_undo(id.into_iter().collect());
        self.changed("sources");
        if added { format!("Saved to {project}.") } else { format!("Already saved in {project}.") }
    }

    /// Saved sources are a change like any other: "undo" in the next 30 seconds takes them back.
    fn remember_sources_undo(&self, ids: Vec<String>) {
        let Some((first, rest)) = ids.split_first() else { return };
        self.st.lock().soft_undo = Some(SoftUndo {
            file: crate::sources::FILE.into(),
            id: first.clone(),
            until: Instant::now() + Duration::from_secs(UNDO_SECS),
            reopen_goal: false,
            also: rest.to_vec(),
        });
    }
}
