//! Small requests answered on this PC without the language model.
//! A line-for-line port of commands.py; the word lists come from data/commands.json.

use crate::pyre::{capitalize, escape, g, gs, is_digits, rx, rxi, span, squash, strip_chars, words, Re};
use crate::table;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Timelike};
use fancy_regex::Captures;
use serde::Serialize;
use std::collections::HashSet;

table!(T, "commands.json");

pub type Dt = DateTime<Local>;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct QuickCommand {
    pub kind: String,
    pub speech: String,
    pub detail: String,
    pub seconds: i64,
    pub when: String,
}

impl QuickCommand {
    pub fn new(kind: &str) -> Self { QuickCommand { kind: kind.into(), ..Default::default() } }
    pub fn speech(mut self, s: &str) -> Self { self.speech = s.into(); self }
    pub fn detail(mut self, s: &str) -> Self { self.detail = s.into(); self }
    pub fn seconds(mut self, n: i64) -> Self { self.seconds = n; self }
    pub fn when(mut self, s: &str) -> Self { self.when = s.into(); self }
}

fn qc(kind: &str) -> Option<QuickCommand> { Some(QuickCommand::new(kind)) }

fn starts_any(text: &str, heads: &[&str]) -> bool { heads.iter().any(|h| text.starts_with(h)) }
fn wset(phrase: &str) -> HashSet<&str> { phrase.split_whitespace().collect() }
fn any_in(w: &HashSet<&str>, items: &[&str]) -> bool { items.iter().any(|i| w.contains(i)) }
fn subset(w: &HashSet<&str>, items: &[&str]) -> bool { w.iter().all(|x| items.contains(x)) }
fn first_word_lower(text: &str) -> String {
    text.split_whitespace().next().map(|w| strip_chars(&w.to_lowercase(), ",.").to_string()).unwrap_or_default()
}

// ---------- trimming ----------

/// Drop the openers and closers around a request ("could you please ... for me").
/// Command verbs as speech recognition sometimes writes them: "open the" heard as "opened",
/// "cancel" as "cancels". Only regular endings; "went" or "found" are real words people say.
const HEARD_VERBS: &[(&str, &str)] = &[
    ("opened", "open"), ("opens", "open"), ("started", "start"), ("starts", "start"), ("stopped", "stop"), ("stops", "stop"),
    ("checked", "check"), ("checks", "check"), ("canceled", "cancel"), ("cancelled", "cancel"), ("cancels", "cancel"),
    ("turned", "turn"), ("turns", "turn"), ("reminded", "remind"), ("reminds", "remind"), ("showed", "show"), ("shows", "show"),
    ("copied", "copy"), ("copies", "copy"), ("looked", "look"), ("looks", "look"), ("searched", "search"), ("searches", "search"),
    ("scanned", "scan"), ("scans", "scan"), ("saved", "save"), ("saves", "save"), ("removed", "remove"), ("removes", "remove"),
    ("deleted", "delete"), ("deletes", "delete"), ("cited", "cite"), ("cites", "cite"), ("added", "add"), ("adds", "add"),
    ("switched", "switch"), ("switches", "switch"), ("exited", "exit"), ("exits", "exit"), ("marked", "mark"), ("marks", "mark"),
    ("called", "call"), ("calls", "call"), ("talked", "talk"), ("talks", "talk"), ("watched", "watch"), ("watches", "watch"),
    ("summarized", "summarize"), ("summarizes", "summarize"), ("summarised", "summarise"), ("summarises", "summarise"),
    ("listed", "list"), ("lists", "list"), ("launched", "launch"), ("launches", "launch"), ("paused", "pause"), ("pauses", "pause"),
    ("resumed", "resume"), ("resumes", "resume"), ("closed", "close"), ("closes", "close"), ("briefed", "brief"), ("briefs", "brief"),
    ("finished", "finish"), ("finishes", "finish"), ("dropped", "drop"), ("drops", "drop"), ("killed", "kill"), ("kills", "kill"),
    ("pulled", "pull"), ("pulls", "pull"), ("loaded", "load"), ("loads", "load"), ("created", "create"), ("creates", "create"),
    ("repeated", "repeat"), ("repeats", "repeat"), ("remembered", "remember"), ("remembers", "remember"), ("undoes", "undo"),
    ("sets", "set"), ("finds", "find"), ("makes", "make"), ("gives", "give"), ("goes", "go"), ("leaves", "leave"), ("speaks", "speak"),
    ("tells", "tell"), ("shuts", "shut"), ("runs", "run"), ("brings", "bring"), ("reads", "read"), ("keeps", "keep"),
];

/// Words that follow "too" when it really is "too" (too much, too loud).
const TOO_REALLY: &[&str] = &["much", "many", "long", "late", "early", "big", "small", "hot", "cold", "loud", "quiet", "fast", "slow",
    "high", "low", "far", "close", "bad", "good", "hard", "soon", "tired", "busy", "bright", "dark", "quick", "often", "little", "short"];

fn number_word(w: &str) -> bool {
    is_digits(w) || ["a", "an", "one", "two", "three", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "fifteen", "twenty",
        "thirty", "forty", "fifty", "sixty", "ninety", "half"].contains(&w)
}

/// A heard line with the usual speech-recognition slips mended: the lead-in and the assistant's
/// name dropped (also after an "um"), "opened" → "open" at the start, "four 10 minutes" →
/// "for 10 minutes", "too" → "to", "what is" → "what's". Only for trying as a command.
pub fn mend_heard(text: &str, names: &[&str]) -> String {
    // The lead-in stays ("can you remember the name of…" is a question); only a name that came
    // after an "um" is dropped, with the "um".
    let mut s = text.trim().to_string();
    for n in names {
        let after_lead = strip_lead(&s);
        let without = strip_typed_name(&after_lead, n);
        if squash(&without) != squash(&after_lead) { s = without; }
    }
    let mut out: Vec<String> = s.split_whitespace().map(str::to_string).collect();
    let bare = |w: &str| w.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric() && c != '\'').to_string();
    // The verb the command starts with, after any lead-in: "Um, opened PCB Map" → "Um, open PCB Map".
    let verb = bare(strip_lead(&s).split_whitespace().next().unwrap_or(""));
    if let Some((_, base)) = HEARD_VERBS.iter().find(|(heard, _)| *heard == verb) {
        if let Some(i) = out.iter().position(|w| bare(w) == verb) {
            let tail: String = out[i].chars().rev().take_while(|c| !c.is_alphanumeric()).collect::<Vec<_>>().into_iter().rev().collect();
            out[i] = format!("{base}{tail}");
        }
    }
    for i in 0..out.len() {
        let w = bare(&out[i]);
        let next = out.get(i + 1).map(|n| bare(n));
        let fixed = match w.as_str() {
            "four" if next.as_deref().is_some_and(number_word) => "for",
            "too" if next.as_deref().is_some_and(|n| !n.is_empty() && !TOO_REALLY.contains(&n)) => "to",
            "whats" => "what's", "hows" => "how's", "wheres" => "where's", "whens" => "when's", "thats" => "that's",
            "im" => "I'm", "dont" => "don't", "cant" => "can't", "ive" => "I've", "youre" => "you're",
            _ => continue,
        };
        // Keep any punctuation that was stuck to the word.
        let tail: String = out[i].chars().rev().take_while(|c| !c.is_alphanumeric()).collect::<Vec<_>>().into_iter().rev().collect();
        out[i] = format!("{fixed}{tail}");
    }
    let mut joined = out.join(" ");
    for (long, short) in [("what is", "what's"), ("i am", "I'm"), ("it is", "it's"), ("do not", "don't"), ("how is", "how's"), ("where is", "where's"), ("that is", "that's")] {
        joined = rxi(&format!(r"\b{long}\b")).sub(&joined, short, 0);
    }
    joined
}

/// Whether a line runs a command (or offers one) rather than going to the AI.
pub fn is_command(text: &str) -> bool {
    crate::launcher::command(text).is_some() || crate::sources::command(text).is_some() || match_quick_command(text).is_some()
        || crate::intents::match_tool(text).is_some()
}

/// The line to act on: the mended one when it is a command (so "canceled my reminder" cancels it
/// and "a timer four 10 minutes" is a timer, not a reminder called "four"). Anything else goes on
/// exactly as it was said.
pub fn as_heard(text: &str, names: &[&str]) -> String {
    let mended = mend_heard(text, names);
    if mended.trim().is_empty() || squash(&mended) == squash(text) || !is_command(&mended) {
        return text.to_string();
    }
    mended
}

pub fn strip_lead(text: &str) -> String {
    let mut raw = text.trim().to_string();
    let mut previous: Option<String> = None;
    while !raw.is_empty() && previous.as_deref() != Some(raw.as_str()) {
        previous = Some(raw.clone());
        if let Some(mind) = T.re("_MIND").match_(&raw) {
            let rest = raw[span(&mind).1..].to_string();
            let (first, after) = match rest.find(' ') {
                Some(i) => (rest[..i].to_string(), rest[i + 1..].to_string()),
                None => (rest.clone(), String::new()),
            };
            raw = match T.map_s("_GERUNDS", &first.to_lowercase()) {
                Some(plain) => format!("{plain} {after}").trim().to_string(),
                None => rest,
            };
            continue;
        }
        raw = T.re("_LEAD").sub(&raw, "", 1).trim().to_string();
        raw = T.re("_TRAIL").sub(&raw, "", 0).trim().to_string();
    }
    unit_words(&raw)
}

fn unit_words(text: &str) -> String {
    let mut text = text.to_string();
    if let Some(pairs) = T.value("_UNIT_SHORT").as_array() {
        for pair in pairs {
            let pattern = pair[0]["__re__"].as_str().unwrap_or("");
            let icase = pair[0]["i"].as_bool().unwrap_or(false);
            let repl = pair[1].as_str().unwrap_or("");
            text = crate::pyre::rxf(pattern, icase).sub(&text, repl, 0);
        }
    }
    squash(&text)
}

/// The words after `label` in the original line.
pub fn tail(original: &str, label: &str) -> String {
    let re = rxi(&format!(r"\b{}\b\s*(.*)$", escape(label)));
    match re.search(original) {
        Some(c) => strip_chars(gs(&c, 1), " .,").to_string(),
        None => String::new(),
    }
}

/// A typed line without the assistant's name at its start or end.
pub fn strip_typed_name(text: &str, name: &str) -> String {
    let name = squash(name);
    let mut text = text.trim().to_string();
    if name.is_empty() {
        return text;
    }
    let lead = rxi(&format!(r"^(?:(?:hey|hi|hello|ok|okay)[\s,]+)?{}\b[\s,.!:;-]*(?=\S)", escape(&name)));
    if let Some(c) = lead.match_(&text) {
        text = text[span(&c).1..].to_string();
    }
    let ending = rxi(&format!(r"(?<=\S)[\s,]+{}\W*$", escape(&name)));
    if let Some(c) = ending.search(&text) {
        text = text[..span(&c).0].to_string();
    }
    text
}

/// How hearing engines write a time, put the way the readers expect it.
pub fn spoken_forms(text: &str) -> String {
    let number = T.s("_NUMBER_WORD");
    let mut line = rxi(&format!(r"\b({number})(\s*)([ap])(?:\s*\.\s*|\s+)m\b\.?"))
        .sub_fn(text, 0, |c| format!("{} {}m", gs(c, 1), gs(c, 3).to_lowercase()));
    line = rxi(r"\bhalf (one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|\d{1,2})\b(?! (?:hours?|minutes?|mins?)\b)")
        .sub(&line, r"half past \1", 0);
    line = rxi(r"\bin (?:like |about |around |roughly |approximately |maybe |say |just )+(?=\S)").sub(&line, "in ", 0);
    if rxi(r"\b(?:remind|ping|nudge|buzz|tell me|let me know)\b").is_search(&line) {
        line = rxi(r"\bin (\d{1,3}|five|ten|fifteen|twenty|thirty|forty|forty five|fifty|sixty|ninety)(?= (?:to|about|and)\b|[\s,.!?]*$)")
            .sub(&line, r"in \1 minutes", 0);
    }
    line
}

pub fn match_quick_command(text: &str) -> Option<QuickCommand> {
    let text = spoken_forms(text);
    if let Some(found) = match_inner(&text) {
        return Some(found);
    }
    let alt = loosen_heard(&text);
    if !alt.is_empty() {
        if let Some(found) = match_inner(&alt) {
            return Some(found);
        }
    }
    loose_command(&text)
}

fn loose_command(text: &str) -> Option<QuickCommand> {
    let ws = words(&strip_lead(text).to_lowercase());
    if ws.is_empty() || ws.len() > 9 || ["and", "also", "plus", "then"].contains(&ws[0].as_str()) {
        return None;
    }
    let phrase = ws.join(" ");
    let trimmed = T.re("_LEAD_FILLER").sub(&T.re("_TRAIL_FILLER").sub(&phrase, "", 0), "", 0).trim().to_string();
    if !trimmed.is_empty() && trimmed != phrase {
        if let Some(found) = match_inner(&trimmed) {
            return Some(found);
        }
    }
    let mut candidates: Vec<&str> = Vec::new();
    for c in [trimmed.as_str(), phrase.as_str()] {
        if !c.is_empty() && !candidates.contains(&c) {
            candidates.push(c);
        }
    }
    for candidate in candidates {
        let canonical = canonical_command(candidate);
        if !canonical.is_empty() {
            if let Some(found) = match_inner(&canonical) {
                return Some(found);
            }
        }
    }
    None
}

fn canonical_command(phrase: &str) -> String {
    let w = wset(phrase);
    let full = |p: &str| rx(p).is_full(phrase);
    const THANKS_WORDS: &[&str] = &["thanks", "thank", "you", "so", "much", "very", "cheers", "mate", "ta", "appreciated", "brilliant",
        "great", "nice", "one", "lovely", "kari", "a", "lot", "awesome", "perfect", "cool", "ok", "okay"];
    if subset(&w, THANKS_WORDS) && any_in(&w, &["thanks", "thank", "cheers", "ta", "appreciated"]) {
        return "thanks".into();
    }
    const BYE_WORDS: &[&str] = &["bye", "goodbye", "good", "night", "see", "you", "ya", "later", "talk", "catch", "for", "now", "kari", "then", "nite"];
    if (subset(&w, BYE_WORDS) && any_in(&w, &["bye", "goodbye", "night", "later", "ya", "nite"])) || full(r"that'?s all(?: for now)?") {
        return "goodbye".into();
    }
    if T.list("_LOOSE_BLOCK").iter().any(|h| phrase.starts_with(h.as_str())) {
        return String::new();
    }
    let cancel: Vec<&str> = T.set("_CANCEL_WORDS").iter().map(|s| s.as_str()).collect();
    let timer = any_in(&w, &["timer", "countdown"]);
    let asking = starts_any(phrase, &["when", "what", "how", "is ", "does", "will", "has"]) || phrase.contains("go off") || phrase.contains("goes off");
    let appliance = ["broken", "oven", "phone", "app", "microwave"];
    if timer && !asking && any_in(&w, &cancel) && !any_in(&w, &appliance) {
        return "cancel the timer".into();
    }
    if any_in(&w, &["reminder", "alarm"]) && !w.contains("reminders") && !asking && any_in(&w, &cancel)
        && !any_in(&w, &["clocks", "annoying", "didn't", "didnt", "go", "went"])
    {
        return "cancel the reminder".into();
    }
    if timer && any_in(&w, &["left", "long", "longer", "remaining", "until", "when", "done", "finished", "still", "running", "going", "almost", "status"])
        && !any_in(&w, &appliance)
    {
        return "how long is left".into();
    }
    if full(r"how long'?s left|how longs left|how long is left|how much longer") {
        return "how long is left".into();
    }
    if any_in(&w, &["reminder", "reminders"]) && any_in(&w, &["next", "any", "what", "when", "whens", "when's", "have", "got", "set", "list", "show", "my"])
        && !any_in(&w, &["reminded", "sister", "app"]) && !any_in(&w, &cancel)
    {
        return "what's my next reminder".into();
    }
    if w.contains("date") && w.len() <= 7
        && !any_in(&w, &["of", "born", "birthday", "easter", "christmas", "format", "due", "night", "dinner", "a", "with", "my", "first", "go"])
    {
        return "what is the date".into();
    }
    if full(r"(?:which|what) day (?:is (?:it|today)|today is)|today is what (?:date|day)") {
        return "what is the date".into();
    }
    if full(r"what(?:'s| is)? (?:the )?time(?: is it)?|what time(?:'ve we got| have we got| is it)|(?:the )?time|clock(?: please)?|what o'?clock is it|how'?s the time looking|time please") {
        return "what time is it".into();
    }
    if any_in(&w, &["email", "emails", "mail", "inbox"]) && any_in(&w, &["any", "new", "check", "read", "got", "have", "my", "me"])
        && !any_in(&w, &["app", "address", "best", "answer", "write", "send", "late", "many", "sent", "reply", "spam"])
    {
        return "check my email".into();
    }
    if any_in(&w, &["calendar", "agenda", "schedule"])
        && !any_in(&w, &["app", "crashed", "mess", "is", "a", "busy", "full", "school", "think", "opinion", "feel", "about"])
    {
        return "check my calendar".into();
    }
    if full(r"what (?:do|have) i (?:have|got) on today|what'?s happening today|what'?s on today|anything on today|what am i doing today") {
        return "check my calendar".into();
    }
    if (w.contains("due") || any_in(&w, &["homework", "assignments", "assignment", "coursework"]))
        && starts_any(phrase, &["what", "any", "do i", "is there", "have i", "anything"])
        && !any_in(&w, &["hard", "said", "teacher", "easy", "help"])
    {
        return "check blackboard".into();
    }
    if full(r"give me (?:a |the )?(?:quick )?(?:briefing|rundown)|what'?s the plan for today|what'?s going on today|catch me up on today|morning briefing|brief me") {
        return "brief me".into();
    }
    if (any_in(&w, &["talk", "speak", "speaking", "talking", "you", "you're", "youre"]) || full(r"(?:slow (?:it )?down|speed (?:it )?up)(?: a bit| a little)?"))
        && any_in(&w, &["slower", "faster", "quicker", "slowly", "quickly", "slow", "fast", "speed"])
        && !any_in(&w, &["sings", "song", "car", "internet", "video", "music", "game", "computer", "pc"])
    {
        let slower = any_in(&w, &["slower", "slowly", "slow"]) || phrase.contains("too fast");
        return if slower { "talk slower" } else { "talk faster" }.into();
    }
    if !starts_any(phrase, &["how ", "what "])
        && (any_in(&w, &["louder", "quieter"]) || w.contains("volume")
            || full(r"turn (?:it|yourself|your volume|the volume) (?:up|down)(?: a bit)?")
            || phrase.contains("can't hear you") || phrase.contains("cant hear you")
            || (w.contains("loud") && any_in(&w, &["too", "bit", "you're", "youre", "so"])))
    {
        let louder = any_in(&w, &["louder", "up"]) || phrase.contains("hear you") || (w.contains("be") && w.contains("loud"));
        return if louder && !any_in(&w, &["down", "quieter", "too"]) { "louder" } else { "turn it down" }.into();
    }
    if full(r"(?:okay |alright |ok )?(?:stop(?: it| now| talking| speaking)?(?: now)?|shh+|quiet(?: please| now)?|be quiet(?: now)?|that'?s enough|you can stop(?: now)?)") {
        return "stop talking".into();
    }
    if full(r"(?:sorry )?(?:what did you (?:just )?say|what was that|say (?:it|that) again|repeat(?: that| it)?|could you say that again|sorry what|can you repeat(?: that)?)") {
        return "say that again".into();
    }
    if full(r"what (?:commands|things) can i (?:say|use|ask(?: you)?)|what can i (?:say|ask)(?: you)?|(?:list|show me|tell me) (?:your|the) commands|how do i use (?:you|this)") {
        return "what can you do".into();
    }
    if full(r"(?:can|could|may) (?:i|you) (?:please )?(?:get|have|make|give me|grab)(?: me)? (?:a |the )?citation(?: for)?(?: (?:this|the) (?:page|website|site|article|tab))?(?: please)?|i need (?:a |the )?citation(?: for)?(?: (?:this|the) (?:page|website|site|article|tab))?") {
        return "cite this page".into();
    }
    if full(r"(?:(?:yes|yeah|yep|yup|ok|okay|no|actually|oh|oops|wait|please|can you|could you|go ahead and)[ ,]+)*(?:undo(?: that| it| this| the last thing| the last one| that one| that reminder| the reminder| that timer)?|(?:cancel|scratch)(?: that| it| this| the last thing| the last one| that one))(?: back)?(?:,? please)?|take (?:that|it) back(?:,? please)?|never ?mind that|i (?:didn'?t|did not) mean (?:that|to)|that'?s (?:wrong|not right|a mistake)") {
        return "undo".into();
    }
    if full(r"copy (?:that|it|this|your answer|that answer|the answer)") {
        return "copy that".into();
    }
    if full(r"what (?:can|could) you do(?: for me)?|what things can you do|what are you able to do|what (?:are|r) your commands|how can you help(?: me)?|what can you help (?:me )?with") {
        return "what can you do".into();
    }
    if full(r"(?:turn off|switch off|stop|leave|exit|end|quit) game mode|game mode off") {
        return "leave game mode".into();
    }
    if full(r"(?:(?:switch|turn|put)(?: on)? |go into |enter |start )?game mode(?: on| please)?|(?:switch|turn|put) game mode on") {
        return "game mode".into();
    }
    if w.contains("goals") && any_in(&w, &["my", "what", "show", "list", "read", "tell", "got"]) && !any_in(&w, &["life", "football", "scored"]) {
        return "what are my goals".into();
    }
    if full(r"(?:list )?what (?:do |have )?you (?:know|remember|remembered|have|got)(?: on| about| saved about)? me") {
        return "what do you remember about me".into();
    }
    if full(r"what (?:have i been doing|did i get done|did i do) today") {
        return "what did i do today".into();
    }
    if full(r"(?:have a |take a )?look at (?:my|the|what'?s on my) screen|check my screen") {
        return "look at my screen".into();
    }
    let hint = T.re("_TIME_HINT");
    if let Some(c) = rx(r"(?:can you )?(?:time|start timing|time me for|time me) (.+)").fullmatch(phrase) {
        if hint.is_search(gs(&c, 1)) {
            return format!("set a timer for {}", gs(&c, 1));
        }
    }
    if let Some(c) = rx(r"i need an? (.+?) timer(.*)").fullmatch(phrase) {
        return format!("set a {} timer{}", gs(&c, 1), gs(&c, 2));
    }
    if let Some(c) = rx(r"(?:i need to be up|get me up|wake up) (?:at |by )?(.+)").fullmatch(phrase) {
        if hint.is_search(gs(&c, 1)) {
            return format!("set an alarm for {}", gs(&c, 1));
        }
    }
    if let Some(c) = rx(r"give me a reminder (.+)").fullmatch(phrase) {
        if hint.is_search(gs(&c, 1)) {
            return format!("remind me {}", gs(&c, 1));
        }
    }
    if let Some(c) = rx(r"set an? (.+?) reminder (to .+|about .+)").fullmatch(phrase) {
        if hint.is_search(gs(&c, 1)) {
            return format!("remind me {} at {}", gs(&c, 2), gs(&c, 1));
        }
    }
    String::new()
}

/// A misheard command head, only when the words are a known slip.
pub fn loosen_heard(text: &str) -> String {
    let raw = text.trim();
    if raw.is_empty() {
        return String::new();
    }
    let lowered = raw.to_lowercase();
    for (source, dest) in [
        ("set a time for", "set a timer for"),
        ("set a time or", "set a timer for"),
        ("rewind me", "remind me"),
        ("reminded me", "remind me"),
        ("say that back", "say that again"),
    ] {
        if lowered.starts_with(source) && raw.is_char_boundary(source.len()) {
            return format!("{dest}{}", &raw[source.len()..]);
        }
    }
    let ws: Vec<&str> = raw.split_whitespace().collect();
    if ws.is_empty() {
        return String::new();
    }
    let head = strip_chars(&ws[0].to_lowercase(), ".,").to_string();
    if head == "fine" && ["pdf", "file", "files", "doc", "docx", "txt"].iter().any(|t| lowered.contains(t)) {
        return format!("find {}", ws[1..].join(" "));
    }
    if head == "rewind" || head == "reminded" {
        return format!("remind {}", ws[1..].join(" "));
    }
    String::new()
}

fn request_command(phrase: &str, original: &str) -> Option<QuickCommand> {
    if T.has("_REQUEST_LIST", phrase) {
        return qc("requests");
    }
    if let Some(c) = T.re("_REQUEST_REMOVE").match_(phrase) {
        let word = g(&c, 1).or(g(&c, 2)).unwrap_or("");
        let number = if is_digits(word) {
            word.parse().unwrap_or(0)
        } else {
            T.map_i("_COUNT", word).unwrap_or(match word {
                "first" => 1, "second" => 2, "third" => 3, "fourth" => 4, "fifth" => 5, _ => 0,
            })
        };
        if number != 0 {
            return Some(QuickCommand::new("request_remove").seconds(number));
        }
    }
    let wanted = crate::wishlist::explicit_request(original);
    if !wanted.is_empty() {
        return Some(QuickCommand::new("request_add").detail(&wanted));
    }
    None
}

/// The wording the tables know, for a few common other ways of saying it.
fn same_as(phrase: &str) -> String {
    if let Some(v) = T.map_s("_SAME_AS", phrase) {
        return v;
    }
    if let Some(c) = T.re("_COUNTDOWN").fullmatch(phrase) {
        let unit = match gs(&c, 2) { "min" | "mins" => "minutes", u => u };
        let mut rebuilt = format!("set a timer for {} {unit}", gs(&c, 1));
        if let Some(purpose) = g(&c, 3) {
            rebuilt.push_str(&format!(" to {purpose}"));
        }
        return rebuilt;
    }
    if let Some(c) = T.re("_TIMER_ON").fullmatch(phrase) {
        return format!("set a timer for {}", gs(&c, 1));
    }
    if let Some(c) = rx(r"count ?down(?: from)?(?: for)? (.+)").fullmatch(phrase) {
        return format!("set a timer for {}", gs(&c, 1));
    }
    let hint = T.re("_TIME_HINT");
    if let Some(c) = rx(r"(.+?) (?:can you |please )?remind me (.+)").fullmatch(phrase) {
        let when0 = gs(&c, 1);
        if hint.is_search(when0) && !starts_any(when0, &["i ", "what", "how", "why"]) {
            let task = gs(&c, 2);
            let task = if starts_any(task, &["to ", "about "]) { task.to_string() } else { format!("to {task}") };
            let mut when = when0.to_string();
            if !when.starts_with("in ") && rx(r"(?:\d+|[a-z]+(?: [a-z]+)?) (?:minutes?|mins?|hours?)").is_full(&when) {
                when = format!("in {when}");
            }
            return format!("remind me {task} {when}");
        }
    }
    if let Some(c) = rx(r"(?:can you |please )?(.+?) remind me(?: please)?").fullmatch(phrase) {
        let task = gs(&c, 1);
        if hint.is_search(task) && !starts_any(task, &["what", "how", "why", "did", "do "]) {
            let task = if starts_any(task, &["to ", "about "]) { task.to_string() } else { format!("to {task}") };
            return format!("remind me {task}");
        }
    }
    for (pattern, lead) in [
        (r"reminder (?!for |to |at |in |on )(.+)", "remind me "),
        (r"(?:a )?reminder ((?:in|at) .+)", "remind me "),
        (r"(?:please )?(?:create|make|add|start|set up|give me|i need|i want|new)(?: me)?(?: a| an)?(?: new)? reminder ((?:in|at|for|on|tomorrow|tonight|to) .+)", "set a reminder "),
        (r"(?:tell me|let me know|buzz me|alert me) (to .+)", "remind me "),
        (r"(?:tell me|let me know|buzz me|alert me) ((?:in|at|on|tomorrow|tonight) .+)", "remind me "),
        (r"(?:don't|dont|do not) let me forget (?:to )?(.+)", "remind me to "),
        (r"make sure (?:that )?i (.+)", "remind me to "),
    ] {
        if let Some(c) = rx(pattern).fullmatch(phrase) {
            if hint.is_search(gs(&c, 1)) {
                return format!("{lead}{}", gs(&c, 1));
            }
        }
    }
    let alarm = rx(r"(?:i need |i want |give me )?(?:an |my )?alarm (?:for |at )?(.+)").fullmatch(phrase)
        .or_else(|| rx(r"(.+?) alarm(?: please)?").fullmatch(phrase));
    if let Some(c) = alarm {
        if hint.is_search(gs(&c, 1)) && !starts_any(phrase, &["set ", "what", "how", "cancel", "stop", "alarm for ", "alarm at "]) {
            return format!("set an alarm for {}", gs(&c, 1));
        }
    }
    if let Some(c) = rx(r"wake me(?: up)? ((?:\d|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\b.*)").fullmatch(phrase) {
        return format!("wake me up at {}", gs(&c, 1));
    }
    if let Some(c) = rx(r"time me (?:for )?(.+)").fullmatch(phrase) {
        if hint.is_search(gs(&c, 1)) {
            return format!("set a timer for {}", gs(&c, 1));
        }
    }
    if let Some(c) = rx(r"start the clock (?:for )?(.+)").fullmatch(phrase) {
        return format!("set a timer for {}", gs(&c, 1));
    }
    phrase.to_string()
}

fn asks_for_my_vram(phrase: &str, ws: &[&str]) -> bool {
    if ws.len() <= 3 {
        return true;
    }
    if ["need", "should", "does", "do", "for", "buy", "games", "recommend", "enough"].iter().any(|x| ws.contains(x)) {
        return starts_any(phrase, &["how much vram do i have", "do i have enough vram"]);
    }
    rx(r"\b(?:my|free|left|used|using|usage|now|right now|available)\b").is_search(phrase)
}

const TIME_PHRASES: &[&str] = &[
    "what time is it", "whats the time", "what is the time", "what's the time", "tell me the time", "what day is it",
    "what day of the week is it", "whats the date", "what's the date", "what is the date", "whats today's date",
    "what's today's date", "what is today's date", "tell me the date",
];
const HEALTH_PHRASES: &[&str] = &[
    "hows my pc", "how's my pc", "how is my pc", "hows my computer", "how's my computer", "how is my computer",
    "how is my computer doing", "hows my computer doing", "how's my computer doing", "how is the computer",
    "hows the computer", "how's the computer", "pc health",
];
/// Saving a glitch report (the last few replies and who answered them).
const GLITCH_PHRASES: &[&str] = &[
    "report a glitch", "report a bug", "report that", "report that glitch", "report that bug", "report this", "report this glitch", "report this bug",
    "that was a glitch", "that was a bug", "that's a glitch", "thats a glitch", "that's a bug", "thats a bug", "log a bug", "log a glitch",
    "log that as a bug", "log that as a glitch", "save a bug report", "save a glitch report", "make a bug report", "make a glitch report",
    "bug report", "glitch report", "file a bug report",
];
const SCREEN_PHRASES: &[&str] = &[
    "look at my screen", "look at the screen", "whats on my screen", "what's on my screen", "what is on my screen",
    "whats on the screen", "what's on the screen", "what is on the screen", "what am i looking at",
    "take a look at my screen", "take a look at the screen",
];
const MAIL_PHRASES: &[&str] = &[
    "check my email", "check my mail", "any new email", "any new emails", "any new mail", "read my email", "check email",
    "any unread mail", "any mail", "do i have email", "do i have any email", "check inbox", "check my inbox",
];
const CALENDAR_PHRASES: &[&str] = &[
    "check my calendar", "whats on my calendar", "what's on my calendar", "what is on my calendar", "any meetings",
    "any meetings today", "check calendar", "am i free today", "do i have meetings today", "what meetings do i have",
];
const HISTORY_PHRASES: &[&str] = &[
    "read my history", "read out my history", "read the history", "read out the history", "read my conversation",
    "read out my conversation", "what did we talk about",
];
const NOTE_LABELS: &[&str] = &[
    "keep in mind that", "keep in mind", "note to self", "make a note that", "make a note", "note that",
    "jot this down", "jot down", "don't forget that", "dont forget that",
];

fn match_inner(text: &str) -> Option<QuickCommand> {
    let mut original = strip_lead(text);
    let mut phrase = words(&original.to_lowercase()).join(" ");
    if phrase.is_empty() {
        let said = words(&text.to_lowercase());
        for start in 0..said.len() {
            let tail_words = said[start..].join(" ");
            if T.has("_THANKS", &tail_words) {
                return qc("thanks");
            }
            if T.has("_GOODBYE", &tail_words) {
                let night = tail_words.contains("night") || tail_words.contains("sleep");
                return Some(QuickCommand::new("bye").detail(if night { "night" } else { "" }));
            }
        }
        return None;
    }
    if T.has("_THANKS", &phrase) {
        return qc("thanks");
    }
    if T.has("_GOODBYE", &phrase) {
        let night = phrase.contains("night") || phrase.contains("sleep");
        return Some(QuickCommand::new("bye").detail(if night { "night" } else { "" }));
    }
    if T.has("_FRESH_START", &phrase) {
        return qc("fresh_start");
    }
    if T.has("_MEMORY_QUESTIONS", &phrase) {
        return qc("memories");
    }
    if T.has("_BRIEFING", &phrase) {
        return qc("briefing");
    }
    let same = same_as(&phrase);
    if same != phrase {
        phrase = same.clone();
        original = same;
    }
    let phrase = phrase.as_str();
    let original = original.as_str();
    if phrase == "undo" || phrase == "cancel that" {
        return Some(QuickCommand::new("undo").speech("Okay."));
    }
    if let Some((kind, spec)) = crate::screenwatch::watch_command(phrase) {
        return Some(QuickCommand::new(kind).detail(&spec));
    }
    if let Some(style) = crate::citations::cite_command(phrase) {
        return Some(QuickCommand::new("cite").detail(&style));
    }
    if let Some(r) = request_command(phrase, original) {
        return Some(r);
    }
    if GLITCH_PHRASES.contains(&phrase) {
        return qc("glitch");
    }
    if T.has("_COPY_THAT", phrase) {
        return qc("copy");
    }
    if phrase == "cancel the timer" {
        return qc("cancel_timer");
    }
    if phrase == "why did you say that" || phrase == "why did you say that?" {
        return qc("why");
    }
    if phrase == "weekly review" || phrase == "review my week" {
        return qc("weekly");
    }
    let rating = rating(phrase);
    if !rating.is_empty() {
        return Some(QuickCommand::new("rate").detail(rating));
    }
    if let Some(name) = persona(phrase) {
        return Some(QuickCommand::new("persona").detail(&name));
    }
    if T.has("_NAME_QUESTIONS", phrase) {
        return qc("my_name");
    }
    if TIME_PHRASES.contains(&phrase) {
        return qc("time");
    }
    let as_vram = rx(r"\b(?:video|graphics(?: card)?|gpu|gpu's|card's) memory\b").sub(phrase, "vram", 0);
    let vram_words: Vec<&str> = as_vram.split_whitespace().collect();
    if ["whats my vram", "what's my vram", "what is my vram", "video memory", "how much video memory"].contains(&phrase)
        || (vram_words.contains(&"vram") && asks_for_my_vram(&as_vram, &vram_words))
    {
        return qc("vram");
    }
    if HEALTH_PHRASES.contains(&phrase) {
        return qc("health");
    }
    if SCREEN_PHRASES.contains(&phrase)
        || starts_any(phrase, &["what's on my screen ", "whats on my screen ", "what is on my screen ", "what's on the screen ", "whats on the screen ", "what is on the screen "])
    {
        return qc("screen");
    }
    if ["read the small text", "read the small text on my screen", "read the small text on the screen"].contains(&phrase) {
        return qc("screen_text");
    }
    if wants_pc_scan(phrase) {
        return qc("scan");
    }
    if MAIL_PHRASES.contains(&phrase) {
        return qc("mail");
    }
    if CALENDAR_PHRASES.contains(&phrase) {
        return qc("calendar");
    }
    if let Some(j) = journal_command(phrase, original) {
        return Some(j);
    }
    if let Some(s) = search_command(phrase, original) {
        return Some(s);
    }
    if let Some(goal) = crate::goals::match_goal(text) {
        return Some(goal);
    }
    let raw_text = text;
    if phrase.starts_with("remember ")
        && (rx(concat!(
            r"^\W*(?:(?:hey|ok(?:ay)?|please|so|um+|uh+)\W+)*(?:can|could|do|would|will) you (?:please )?remember\s+",
            r"(?:the\s+(?:name|title|word|song|movie|film|book|show|game|place|address|number)\s+of\b|what|who|where|when|",
            r"how|which|why|if|whether|anything|my\s+name\b|",
            r"(?:things|stuff|everything|a\s+lot|more|that|this|it|me|us|our\s+chats?|conversations?)\W*$)"
        ))
        .is_match(&raw_text.to_lowercase())
            || raw_text.trim().ends_with('?'))
    {
        return None;
    }
    if phrase.starts_with("remember ") {
        let detail = tail(original, "remember");
        let first = first_word_lower(&detail);
        let low = detail.to_lowercase();
        if T.has("_ASKING", &first) || low.starts_with("the time") || low.starts_with("that time") {
            return None;
        }
        if first == "to" {
            return None;
        }
        let detail = rxi(r"^(?:that|this|:)\s+").sub(&detail, "", 0).trim().to_string();
        if !detail.is_empty() {
            return Some(QuickCommand::new("remember").detail(&detail));
        }
    }
    if let Some(c) = rx(r"(?:my name is|my name's|my names) ([a-z' -]{2,40})$").match_(phrase) {
        let parts: Vec<&str> = gs(&c, 1).split_whitespace().collect();
        if !parts.is_empty()
            && !T.has("_NOT_A_NAME", parts[0])
            && parts.len() <= 3
            && !parts.iter().any(|p| T.has("_NOT_IN_A_NAME", p))
        {
            let name: Vec<String> = parts.iter().map(|p| capitalize(p)).collect();
            return Some(QuickCommand::new("remember").detail(&format!("My name is {}", name.join(" "))));
        }
    }
    for label in NOTE_LABELS {
        if phrase.starts_with(&format!("{label} ")) {
            let detail = tail(original, label);
            if detail.to_lowercase().starts_with("down ") {
                return None;
            }
            if !detail.is_empty() {
                return Some(QuickCommand::new("remember").detail(&detail));
            }
        }
    }
    if HISTORY_PHRASES.contains(&phrase) {
        return qc("history");
    }
    if let Some(extra) = local_extra(phrase) {
        return Some(extra);
    }
    if let Some(t) = timer_command(phrase, original) {
        return Some(t);
    }
    if let Some(r) = reminder(phrase, original) {
        return Some(r);
    }
    timer_as_reminder(phrase, original)
}

fn wants_pc_scan(phrase: &str) -> bool {
    if starts_any(phrase, &["search ", "remember ", "remind me"]) {
        return false;
    }
    if phrase.contains("ram is in the") || phrase.contains("memory of") || phrase.contains("memory from") {
        return false;
    }
    if T.list("_SCAN_PHRASES").iter().any(|p| phrase.contains(p.as_str())) {
        return true;
    }
    let w = wset(phrase);
    let pressure = w.iter().any(|x| T.has("_PRESSURE", x));
    if w.contains("ram") && (pressure || phrase.contains("too much")) {
        return true;
    }
    if w.contains("memory") && (pressure || phrase.contains("too much")) {
        return true;
    }
    if phrase.contains("clean up") && any_in(&w, &["pc", "computer", "memory", "ram", "hardware"]) {
        return true;
    }
    let machine = any_in(&w, &["pc", "computer", "hardware"]);
    machine && any_in(&w, &["scan", "optimize", "slow", "cleanup", "check", "lagging", "laggy", "freezing", "frozen"])
}

fn journal_command(phrase: &str, original: &str) -> Option<QuickCommand> {
    if [
        "what did i do today", "what have i done today", "what did i work on today", "show my day", "my day",
        "todays journal", "today's journal", "how did my day go", "how was my day", "hows my day", "how's my day",
        "show my journal", "show me my journal", "open my journal", "read my journal", "my journal",
    ].contains(&phrase) {
        return qc("journal_today");
    }
    if [
        "what did i do yesterday", "what did i work on yesterday", "yesterdays journal", "yesterday's journal",
        "how was yesterday", "how did yesterday go",
    ].contains(&phrase) {
        return qc("journal_yesterday");
    }
    for label in ["start task", "start a task", "new task", "start working on"] {
        if phrase.starts_with(&format!("{label} ")) {
            let detail = tail(original, label.rsplit(' ').next().unwrap());
            // "start a task called math homework" is the task "math homework".
            let lower = detail.to_lowercase();
            let detail = ["called ", "named "].iter().find(|w| lower.starts_with(**w)).map_or(detail.as_str(), |w| detail[w.len()..].trim()).to_string();
            if !detail.is_empty() {
                return Some(QuickCommand::new("task_start").detail(&detail));
            }
        }
    }
    if ["done", "im done", "i'm done", "task done", "done with that", "finish task", "finish the task", "finished the task",
        "i'm done with my task", "im done with my task", "i'm done with the task", "im done with the task", "i finished my task",
        "i finished the task", "my task is done", "the task is done", "end the task", "stop the task"].contains(&phrase) {
        return qc("task_done");
    }
    if ["pause the journal", "stop the journal", "journal off"].contains(&phrase) {
        return qc("journal_pause");
    }
    if ["resume the journal", "start the journal", "journal on"].contains(&phrase) {
        return qc("journal_resume");
    }
    None
}

fn open_index(phrase: &str) -> Option<i64> {
    if ["open it", "open that", "open that one", "open this one", "open that file", "open the file", "open it up"].contains(&phrase) {
        return Some(1);
    }
    let c = rx(r"open (?:number |file |the )?([a-z0-9]+)(?: one)?").fullmatch(phrase)?;
    let token = gs(&c, 1);
    if is_digits(token) {
        let value: i64 = token.parse().unwrap_or(-1);
        return if (0..=999).contains(&value) { Some(value) } else { None };
    }
    T.map_i("_OPEN_WORDS", token)
}

fn asks_for_goals(detail: &str) -> bool {
    let w = words(&detail.to_lowercase());
    let w: Vec<&str> = w.iter().map(|s| s.as_str()).collect();
    [vec!["goal"], vec!["goals"], vec!["my", "goal"], vec!["my", "goals"], vec!["the", "goal"], vec!["the", "goals"]].contains(&w)
}

fn summary_index(phrase: &str) -> Option<i64> {
    let c = rx(concat!(
        r"(?:summarize|summarise|sum up|read|read me|read out|what's in|whats in|what is in|tell me about)",
        r" (?:number |file |the )?([a-z0-9]+)(?: one| file)?"
    ))
    .fullmatch(phrase)?;
    let token = gs(&c, 1);
    if is_digits(token) {
        let value: i64 = token.parse().unwrap_or(0);
        return if (1..=99).contains(&value) { Some(value) } else { None };
    }
    T.map_i("_OPEN_WORDS", token)
}

fn search_command(phrase: &str, original: &str) -> Option<QuickCommand> {
    if let Some(n) = open_index(phrase) {
        return Some(QuickCommand::new("open_number").seconds(n));
    }
    if let Some(n) = summary_index(phrase) {
        return Some(QuickCommand::new("summarize_number").seconds(n));
    }
    if let Some(c) = rx(concat!(
        r"(?:read|summarize|summarise|sum up|open|what's in|whats in|what is in)",
        r" (?:my |the )?(?:google )?drive (?:file |doc |document )?(?:called |named )?(.{2,80})"
    ))
    .fullmatch(phrase)
    {
        return Some(QuickCommand::new("drive_text").detail(gs(&c, 1).trim()));
    }
    let heard = phrase.replace("where's", "where is").replace("wheres", "where is");
    for label in ["where is my", "where is the", "show me my"] {
        if !heard.starts_with(&format!("{label} ")) {
            continue;
        }
        let detail = tail(original, label);
        if detail.is_empty() {
            return None;
        }
        if names_a_file(&detail, false) {
            return Some(QuickCommand::new("find").detail(&detail));
        }
        return None;
    }
    for label in ["search my files for", "search my computer for", "search my pc for", "search this pc for", "search the computer for"] {
        if phrase.starts_with(&format!("{label} ")) {
            let detail = tail(original, label.rsplit(' ').next().unwrap());
            if !detail.is_empty() { return Some(QuickCommand::new("find").detail(&detail)); }
        }
    }
    for label in ["find", "pull up", "look for", "locate"] {
        if phrase == label || !phrase.starts_with(&format!("{label} ")) {
            continue;
        }
        let detail = tail(original, label.rsplit(' ').next().unwrap());
        if detail.is_empty() {
            return None;
        }
        let first = detail.split_whitespace().next().map(|w| w.to_lowercase()).unwrap_or_default();
        if ["out", "news", "information", "info"].contains(&first.as_str()) {
            return None;
        }
        if asks_for_goals(&detail) {
            return None;
        }
        // Only a file: "find the area of a circle" or "find me a recipe" is a question.
        if !names_a_file(&detail, true) {
            return None;
        }
        return Some(QuickCommand::new("find").detail(&detail));
    }
    None
}

/// Words that name a document someone keeps on their PC.
const DOCUMENT_WORDS: &[&str] = &["file", "files", "folder", "folders", "document", "documents", "doc", "docs", "paper", "papers", "essay",
    "essays", "report", "reports", "resume", "cv", "notes", "invoice", "invoices", "receipt", "receipts", "spreadsheet", "spreadsheets",
    "presentation", "presentations", "slides", "homework", "assignment", "assignments", "worksheet", "screenshot", "screenshots", "photo",
    "photos", "picture", "pictures", "video", "videos", "recording", "recordings", "download", "downloads", "song", "songs", "taxes",
    "statement", "statements", "letter", "contract", "manual", "datasheet", "datasheets", "schematic", "schematics", "gerber", "gerbers"];

/// Words that make a "find …" a question or a shopping trip, not a file on this PC.
const NOT_A_FILE: &[&str] = &["best", "good", "great", "cheap", "free", "online", "website", "websites", "app", "apps", "software",
    "recipe", "recipes", "ideas", "way", "ways", "how", "why", "what", "like", "similar", "near", "nearby", "answer", "meaning"];

/// A search target that is a file: "my essay", "the tax pdf", "resume.docx", "the file called budget".
/// After find / look for (`loose`), "my anything" counts, and "a …" / "me …" never does.
fn names_a_file(detail: &str, loose: bool) -> bool {
    let lowered = detail.to_lowercase();
    let tokens: Vec<&str> = lowered.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit())).filter(|t| !t.is_empty()).collect();
    let first = tokens.first().copied().unwrap_or("");
    if loose && ["a", "an", "me", "some", "us", "someone", "somebody", "time", "out"].contains(&first) {
        return false;
    }
    if tokens.iter().any(|t| NOT_A_FILE.contains(t)) {
        return false;
    }
    let (_w, extensions) = crate::filefind::parse_query(detail);
    if !extensions.is_empty() || tokens.iter().any(|t| DOCUMENT_WORDS.contains(t) || *t == "called" || *t == "named") {
        return true;
    }
    // "find chemlab", "find dragons", "find all dragons": a short bare name is a file name.
    let bare = tokens.iter().filter(|t| **t != "all").count();
    loose && (first == "my" || first == "all" || bare <= 2 && first != "the" || detail.contains('.') && !detail.contains(' '))
}

/// A name to answer to, or "" to drop it. None when this is not about a persona.
fn persona(phrase: &str) -> Option<String> {
    if ["be yourself", "go back to being yourself", "stop being edith", "drop the persona", "no persona"].contains(&phrase) {
        return Some(String::new());
    }
    let c = rx(T.s("_NAMING")).fullmatch(phrase)?;
    let name = gs(&c, 1).trim().to_string();
    let mut parts: Vec<&str> = name.split_whitespace().collect();
    while parts.last().map(|w| T.has("_NAME_TAIL", w)).unwrap_or(false) {
        parts.pop();
    }
    if !(1..=2).contains(&parts.len()) || T.has("_NOT_A_NAME", parts[0]) {
        return None;
    }
    Some(parts.join(" "))
}

fn rating(phrase: &str) -> &'static str {
    match phrase {
        "rate that shorter" | "too long" => "shorter",
        "rate that longer" | "too short" => "longer",
        "rate that warmer" | "too cold" => "warmer",
        "rate that cooler" | "too warm" => "cooler",
        "rate that just right" | "that was just right" => "just right",
        _ => "",
    }
}

pub fn help_speech() -> &'static str { T.s("HELP_SPEECH") }
pub fn help_detail() -> &'static str { T.s("HELP_DETAIL") }

fn local_extra(phrase: &str) -> Option<QuickCommand> {
    if T.has("_HELP", phrase) { return qc("help"); }
    if T.has("_SLOWER", phrase) { return Some(QuickCommand::new("voice_speed").seconds(-10)); }
    if T.has("_FASTER", phrase) { return Some(QuickCommand::new("voice_speed").seconds(10)); }
    if T.has("_VOLUME", phrase) { return qc("volume"); }
    if T.has("_POWER_OFF", phrase) { return qc("power_off"); }
    if T.has("_GAME_LOAD", phrase) { return qc("game_load"); }
    if T.has("_GAME_ON", phrase) { return qc("game_mode"); }
    if T.has("_GAME_OFF", phrase) { return qc("leave_game"); }
    let table: &[(&[&str], &str)] = &[
        (&["check for updates", "check for an update", "check for update", "are there any updates", "is there an update",
           "is babysitter up to date", "are you up to date"], "check_update"),
        (&["update babysitter", "update the app", "update the application", "update the software", "update yourself",
           "install the update", "install updates"], "apply_update"),
        (&["check my drive", "whats on my drive", "what's on my drive", "show my drive", "show my google drive"], "drive"),
        (&["check my school email", "check school email", "school email", "read my school email"], "school_mail"),
        (&["check blackboard", "whats on blackboard", "what's on blackboard", "what is on blackboard", "show blackboard"], "blackboard"),
        (&["what am i writing", "what i'm writing", "what am i writing right now", "read my draft", "read this draft",
           "read my paper", "what document am i writing"], "draft"),
        (&["what is my next reminder", "what's my next reminder", "whats my next reminder", "when is my next reminder",
           "when's my next reminder", "whens my next reminder", "next reminder", "what reminders do i have",
           "do i have a reminder", "do i have any reminders", "what have i got coming up", "what have i got on",
           "what's coming up", "whats coming up", "what is coming up", "anything coming up", "is anything coming up",
           "do i have anything coming up", "what do i have coming up", "what's next on my list", "what's on my list"], "next_reminder"),
        (&["cancel my reminder", "cancel the reminder", "delete my reminder", "delete the reminder", "clear my reminder",
           "clear the reminder"], "cancel_reminder"),
        (&["say that again", "repeat that", "repeat the last thing", "what did you say", "come again"], "repeat"),
        (&["stop talking", "stop speaking", "be quiet", "hush", "that's enough", "thats enough"], "hush"),
        (&["pin that", "pin this", "pin it", "pin the reply"], "pin"),
    ];
    for (phrases, kind) in table {
        if phrases.contains(&phrase) {
            return qc(kind);
        }
    }
    None
}

// ---------- reminders and clock times ----------

/// The words to keep, and the clock time as text. An empty clock means it will not ring.
pub fn reminder_fields(text: &str, when_text: &str, now: Dt) -> (String, String) {
    let mut note = squash(text);
    let clock_text = squash(when_text);
    let mut located = if clock_text.is_empty() { None } else { locate_when(&clock_text, now, false) };
    if located.is_none() && !note.is_empty() {
        located = locate_when(&note, now, false);
        if let Some((_, sp)) = located {
            if clock_text.is_empty() {
                note = or_default(cut_when(&note, sp), "Reminder");
            }
        }
    } else if let Some((_, sp)) = located {
        if clock_text.is_empty() {
            note = or_default(cut_when(&note, sp), "Reminder");
        }
    }
    if note.is_empty() {
        note = "Reminder".into();
    }
    let due = located.map(|(m, _)| crate::timeutil::iso_seconds(&m)).unwrap_or_default();
    (note, due)
}

fn or_default(text: String, fallback: &str) -> String { if text.is_empty() { fallback.to_string() } else { text } }

fn for_clock(detail: &str, alarm: bool) -> String {
    let text = detail.trim();
    let starts_with_for = text.to_lowercase().starts_with("for ");
    if !starts_with_for && !alarm {
        return detail.to_string();
    }
    if let Some(c) = rxi(concat!(
        r"^for\s+((?:\d+|a|an|one|two|three|four|five|ten|fifteen|twenty|thirty|forty five|a couple of|a few)\s+",
        r"(?:seconds?|secs?|minutes?|mins?|hours?|hrs?))\b"
    ))
    .match_(text)
    {
        return format!("in {}{}", gs(&c, 1), &text[span(&c).1..]);
    }
    match T.re("_FOR_CLOCK").match_(text) {
        Some(c) => format!("at {}{}", gs(&c, 1), &text[span(&c).1..]),
        None => detail.to_string(),
    }
}

fn reminder(phrase: &str, original: &str) -> Option<QuickCommand> {
    for label in T.list("_REMINDER_LABELS") {
        if phrase != label && !phrase.starts_with(&format!("{label} ")) {
            continue;
        }
        let detail = tail(original, &label);
        if detail.is_empty() {
            return None;
        }
        let alarm = T.has("_ALARM_LABELS", &label);
        let mut detail = for_clock(&detail, alarm);
        let now = Local::now();
        let mut located = locate_when(&detail, now, false);
        if located.is_none() {
            let lowered = detail.to_lowercase();
            let rest = if lowered.starts_with("for ") {
                detail[4..].to_string()
            } else if alarm && !lowered.starts_with("at ") {
                detail.clone()
            } else {
                String::new()
            };
            if !rest.is_empty() {
                let retry = format!("at {rest}");
                if let Some(found) = locate_when(&retry, now, false) {
                    if found.1 .0 <= 3 {
                        detail = retry;
                        located = Some(found);
                    }
                }
            }
        }
        let Some((mut moment, sp)) = located else {
            if T.has("_NEEDS_A_TIME", &label) {
                return None;
            }
            let first = first_word_lower(&detail);
            if T.has("_ASKING", &first) && first != "when" && first != "if" {
                return None;
            }
            return Some(QuickCommand::new("remind").detail(&detail).when(""));
        };
        let waking = label.starts_with("wake");
        if waking
            && !rx(r"\b(?:am|pm|a\.m|p\.m|noon|midnight|tonight|evening|afternoon)\b").is_search(&detail.to_lowercase())
            && moment.hour() >= 13
        {
            let morning = wall_clock(moment.date_naive(), moment.hour() - 12, moment.minute(), now);
            moment = if morning > now {
                morning
            } else {
                wall_clock(moment.date_naive() + Duration::days(1), moment.hour() - 12, moment.minute(), now)
            };
        }
        let fallback = if waking { "Wake up" } else if alarm { "Alarm" } else { "Reminder" };
        let detail = or_default(cut_when(&detail, sp), fallback);
        return Some(QuickCommand::new("remind").detail(&detail).when(&crate::timeutil::iso_seconds(&moment)));
    }
    None
}

/// The next time this sentence names. None when it names no clock time.
pub fn clock_in(text: &str, now: Dt) -> Option<Dt> { locate_when(text, now, true).map(|f| f.0) }

/// This clock time on that day, with the offset that day really has.
fn wall_clock(day: NaiveDate, hour: u32, minute: u32, _now: Dt) -> Dt {
    let naive = day.and_hms_opt(hour.min(23), minute.min(59), 0).unwrap();
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(t) => t,
        chrono::LocalResult::Ambiguous(a, _) => a,
        chrono::LocalResult::None => Local
            .from_local_datetime(&(naive + Duration::hours(1)))
            .earliest()
            .unwrap_or_else(|| Local.from_utc_datetime(&naive)),
    }
}

fn on_day(now: Dt, days: i64, hour: u32, minute: u32) -> Dt {
    let day = (now + Duration::days(days)).date_naive();
    wall_clock(day, hour, minute, now)
}

fn next_clock(hour: i64, minute: i64, ampm: Option<&str>, now: Dt, earliest_day: i64, absolute: bool) -> Option<Dt> {
    if !(0..=59).contains(&minute) || !(0..=23).contains(&hour) {
        return None;
    }
    let hours: Vec<i64> = if absolute {
        vec![hour]
    } else if let Some(ampm) = ampm {
        if hour == 0 || hour > 12 {
            return None;
        }
        let mut chosen = if hour == 12 && ampm == "am" { 0 } else { hour % 12 };
        if ampm == "pm" && chosen != 12 {
            chosen += 12;
        }
        if hour == 12 && ampm == "pm" {
            chosen = 12;
        }
        vec![chosen]
    } else if hour > 12 {
        vec![hour]
    } else if hour == 0 {
        vec![0]
    } else if hour == 12 {
        vec![12]
    } else {
        vec![hour, hour + 12]
    };
    let mut best: Option<Dt> = None;
    for extra in [earliest_day, earliest_day + 1] {
        let day = (now + Duration::days(extra)).date_naive();
        for &h in &hours {
            let candidate = wall_clock(day, h as u32, minute as u32, now);
            if candidate <= now {
                continue;
            }
            if best.map(|b| candidate < b).unwrap_or(true) {
                best = Some(candidate);
            }
        }
    }
    best
}

/// The note without its clock words.
pub fn without_clock(detail: &str) -> String {
    match locate_when(detail, Local::now(), false) {
        None => {
            let cleaned = rxi(r"\btomorrow\b").sub(detail, " ", 0);
            strip_chars(&squash(&cleaned), " .,").to_string()
        }
        Some((_, sp)) => cut_when(detail, sp),
    }
}

/// Lower case for matching, and where each folded byte sits in the original (byte offsets).
fn fold_clock(text: &str) -> (String, Vec<usize>) {
    let chars: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i, c.to_lowercase().next().unwrap_or(c))).collect();
    let n = chars.len();
    let starts = |i: usize, pat: &str| pat.chars().enumerate().all(|(k, pc)| i + k < n && chars[i + k].1 == pc);
    let mut folded = String::new();
    let mut origin: Vec<usize> = Vec::new();
    let push = |folded: &mut String, origin: &mut Vec<usize>, c: char, o: usize| {
        folded.push(c);
        for _ in 0..c.len_utf8() {
            origin.push(o);
        }
    };
    let mut i = 0;
    while i < n {
        let o = chars[i].0;
        let digit_before = i > 0 && chars[i - 1].1.is_ascii_digit();
        if (starts(i, "a.m") || starts(i, "p.m")) && digit_before {
            push(&mut folded, &mut origin, ' ', o);
        }
        if starts(i, "a.m.") || starts(i, "p.m.") {
            let word = if chars[i].1 == 'a' { "am" } else { "pm" };
            for c in word.chars() { push(&mut folded, &mut origin, c, o); }
            i += 4;
            continue;
        }
        if starts(i, "a.m") || starts(i, "p.m") {
            let word = if chars[i].1 == 'a' { "am" } else { "pm" };
            for c in word.chars() { push(&mut folded, &mut origin, c, o); }
            i += 3;
            continue;
        }
        if (starts(i, "am") || starts(i, "pm")) && digit_before && (i + 2 >= n || !chars[i + 2].1.is_alphabetic()) {
            push(&mut folded, &mut origin, ' ', o);
        }
        let c = if chars[i].1 == '-' { ' ' } else { chars[i].1 };
        push(&mut folded, &mut origin, c, o);
        i += 1;
    }
    (folded, origin)
}

fn map_span(origin: &[usize], sp: (usize, usize), length: usize) -> (usize, usize) {
    let (start, end) = sp;
    if origin.is_empty() || start >= origin.len() {
        return (length, length);
    }
    let orig_start = origin[start.min(origin.len() - 1)];
    let orig_end = if end >= origin.len() { length } else { origin[end] };
    (orig_start, orig_start.max(orig_end))
}

fn cover_words(folded: &str, sp: (usize, usize), day_span: Option<(usize, usize)>) -> (usize, usize) {
    let (mut start, mut end) = sp;
    if let Some(lead) = rx(r"\bat\s+$").search(&folded[..start]) {
        start = span(&lead).0;
    }
    if let Some(word) = rx(r"\btomorrow\b").search(folded) {
        let s = span(&word);
        start = start.min(s.0);
        end = end.max(s.1);
    }
    if let Some(d) = day_span {
        start = start.min(d.0);
        end = end.max(d.1);
    }
    if let Some(part) = rx(r"\b(?:this|in the|tomorrow)\s+(?:morning|afternoon|evening)\b|\btonight\b").search(folded) {
        let s = span(&part);
        start = start.min(s.0);
        end = end.max(s.1);
    }
    (start, end)
}

fn meridian(hour: i64, ampm: Option<&str>) -> Option<&'static str> {
    match ampm {
        Some("am") => Some("am"),
        Some("pm") => Some("pm"),
        Some("day") => if (1..=5).contains(&hour) { Some("pm") } else if (6..=11).contains(&hour) { Some("am") } else { None },
        Some("tonight") => if (1..=4).contains(&hour) { Some("am") } else if (5..=11).contains(&hour) { Some("pm") } else { None },
        _ => None,
    }
}

fn day_number(digits: Option<&str>, word: Option<&str>) -> Option<i64> {
    if let Some(d) = digits.filter(|d| !d.is_empty()) {
        return d.parse().ok();
    }
    T.map_i("_ORDINALS", &squash(word.unwrap_or("")))
}

fn weekday_index(name: &str) -> Option<i64> { T.map_i("_WEEKDAYS", name) }

/// Days from today that the words name, their slice, and how many days it may roll on (0: never).
fn named_day(folded: &str, now: Dt) -> Option<(i64, (usize, usize), i64)> {
    if let Some(after) = T.re("_DAY_AFTER").search(folded) {
        return Some((2, span(&after), 0));
    }
    if let Some(ahead) = T.re("_IN_DAYS").search(folded) {
        let word = gs(&ahead, 1);
        let count = match word {
            "a" | "an" | "one" => Some(1),
            "a couple of" => Some(2),
            other => count_words(other),
        };
        if let Some(count) = count {
            if count > 0 && count <= 366 {
                let days = count * if gs(&ahead, 2).starts_with("week") { 7 } else { 1 };
                return Some((days, span(&ahead), 0));
            }
        }
    }
    let today = now.date_naive();
    for (name, month_group, digit_group, word_group) in [("_MONTH_FIRST", 1, 2, 3), ("_DAY_FIRST", 3, 1, 2)] {
        let Some(m) = T.re(name).search(folded) else { continue };
        let number = day_number(g(&m, digit_group), g(&m, word_group));
        let month = T.map_i("_MONTHS", gs(&m, month_group)).unwrap_or(0);
        let Some(number) = number.filter(|n| (1..=31).contains(n)) else { continue };
        let years = if (month, number) == (2, 29) { 5 } else { 2 };
        for year in today.year()..today.year() + years {
            if let Some(day) = NaiveDate::from_ymd_opt(year, month as u32, number as u32) {
                if day >= today {
                    return Some(((day - today).num_days(), span(&m), 0));
                }
            }
        }
        return None;
    }
    if let Some(m) = T.re("_BARE_DATE").search(folded) {
        if let Some(number) = day_number(g(&m, 1), g(&m, 2)).filter(|n| (1..=31).contains(n)) {
            let (mut year, mut month) = (today.year(), today.month());
            let mut found: Vec<NaiveDate> = Vec::new();
            for _ in 0..15 {
                if let Some(day) = NaiveDate::from_ymd_opt(year, month, number as u32) {
                    if day >= today {
                        found.push(day);
                        if found.len() == 2 {
                            break;
                        }
                    }
                }
                if month == 12 { year += 1; month = 1; } else { month += 1; }
            }
            if !found.is_empty() {
                let roll = if found.len() == 2 && found[0] == today { (found[1] - found[0]).num_days() } else { 0 };
                return Some(((found[0] - today).num_days(), span(&m), roll));
            }
        }
    }
    if let Some(m) = T.re("_WEEKDAY_RE").search(folded) {
        let wd = weekday_index(gs(&m, 2)).unwrap_or(0);
        let mut ahead = (wd - now.weekday().num_days_from_monday() as i64).rem_euclid(7);
        if g(&m, 1) == Some("next") && ahead == 0 {
            ahead = 7;
        }
        return Some((ahead, span(&m), if ahead == 0 { 7 } else { 0 }));
    }
    None
}

/// The note with the slice that named the time cut out.
pub fn cut_when(detail: &str, sp: (usize, usize)) -> String {
    let (start, end) = (sp.0.min(detail.len()), sp.1.min(detail.len()));
    let kept = format!("{} {}", &detail[..start], &detail[end..]);
    strip_chars(&squash(&kept), " .,").to_string()
}

fn count_words(text: &str) -> Option<i64> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() == 1 && is_digits(parts[0]) {
        return parts[0].parse().ok();
    }
    if parts.len() == 1 {
        return T.map_i("_COUNT", parts[0]);
    }
    if parts.len() == 2 {
        if let (Some(t), Some(o)) = (T.map_i("_TENS", parts[0]), T.map_i("_ONES", parts[1])) {
            return Some(t + o);
        }
    }
    None
}

fn minute_value(word: &str) -> Option<i64> {
    let word = word.trim();
    match word {
        "" | "o'clock" | "oclock" => return Some(0),
        "half" => return Some(30),
        "quarter" => return Some(15),
        _ => {}
    }
    if !word.contains(' ') && !word.contains('-') {
        if let Some(v) = T.map_i("_MINUTE_WORDS", word) {
            return Some(v);
        }
    }
    count_words(word).filter(|v| *v <= 59)
}

fn to_24(hour: i64, ampm: &str) -> i64 {
    if hour == 12 && ampm == "am" { 0 } else if hour == 12 && ampm == "pm" { 12 } else if ampm == "pm" && hour < 12 { hour + 12 } else { hour }
}

fn absolute_shift(base: i64, delta: i64, now: Dt, earliest: i64) -> Option<Dt> {
    let total = (base * 60 + delta).rem_euclid(24 * 60);
    next_clock(total / 60, total % 60, None, now, earliest, true)
}

fn hour_of(token: &str) -> Option<i64> {
    if is_digits(token) { token.parse().ok() } else { T.map_i("_HOUR_WORDS", token) }
}

fn earlier(a: Option<Dt>, b: Option<Dt>) -> Option<Dt> {
    match (a, b) {
        (Some(x), Some(y)) => Some(if y < x { y } else { x }),
        (x, None) => x,
        (None, y) => y,
    }
}

fn from_shift(m: &Captures, now: Dt, earliest: i64, implied: Option<&str>) -> Option<Dt> {
    let kind = gs(m, 1);
    let direction = gs(m, 2);
    let hour_token = gs(m, 3);
    let ampm = g(m, 4).or(implied);
    let mut delta = if kind == "half" { 30 } else { 15 };
    if ["to", "till", "til"].contains(&direction) {
        delta = -delta;
    }
    if hour_token == "midnight" {
        return absolute_shift(0, delta, now, earliest);
    }
    if hour_token == "noon" {
        return absolute_shift(12, delta, now, earliest);
    }
    let hour = hour_of(hour_token)?;
    if let Some(ampm) = meridian(hour, ampm) {
        if hour == 0 || hour > 12 {
            return None;
        }
        return absolute_shift(to_24(hour, ampm), delta, now, earliest);
    }
    if hour == 12 {
        let stayed = 12 * 60 + delta;
        if (12 * 60..13 * 60).contains(&stayed) {
            return absolute_shift(12, delta, now, earliest);
        }
        return earlier(absolute_shift(0, delta, now, earliest), absolute_shift(12, delta, now, earliest));
    }
    if hour > 12 {
        return absolute_shift(hour, delta, now, earliest);
    }
    earlier(absolute_shift(to_24(hour, "am"), delta, now, earliest), absolute_shift(to_24(hour, "pm"), delta, now, earliest))
}

fn from_at(m: &Captures, now: Dt, earliest: i64, implied: Option<&str>) -> Option<Dt> {
    let word = gs(m, 1);
    let minute = minute_value(gs(m, 2))?;
    let ampm = g(m, 3).or(implied);
    if word == "midnight" {
        return next_clock(0, minute, None, now, earliest, true);
    }
    if word == "noon" {
        return next_clock(12, minute, Some("pm"), now, earliest, false);
    }
    let hour = hour_of(word)?;
    next_clock(hour, minute, meridian(hour, ampm), now, earliest, false)
}

fn relative_seconds(piece: &str) -> Option<i64> {
    let text = squash(piece);
    let named = match text.as_str() {
        "an hour and a half" | "a hour and a half" | "hour and a half" => Some(90 * 60),
        "a minute and a half" => Some(90),
        "half an hour" | "half a hour" | "half hour" => Some(30 * 60),
        "half a minute" => Some(30),
        "an hour" | "a hour" => Some(3600),
        "a minute" | "an minute" => Some(60),
        "a second" | "an second" => Some(1),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let m = rx(r"((?:[a-z]+(?:\s+[a-z]+)?)|\d+)(?:\s+and\s+a\s+half)?\s+(seconds|second|minutes|minute|hours|hour)").fullmatch(&text)?;
    let count = count_words(gs(&m, 1))?;
    let unit = gs(&m, 2);
    let half = text.contains("and a half");
    let seconds = if unit.starts_with("hour") {
        count * 3600 + if half { 1800 } else { 0 }
    } else if unit.starts_with("minute") {
        count * 60 + if half { 30 } else { 0 }
    } else if half {
        return None;
    } else {
        count
    };
    if !(1..=24 * 3600).contains(&seconds) {
        return None;
    }
    Some(seconds)
}

/// The moment, and the slice of text that named it.
pub fn locate_when(text: &str, now: Dt, clocks_only: bool) -> Option<(Dt, (usize, usize))> {
    if text.trim().is_empty() {
        return None;
    }
    let (folded, origin) = fold_clock(text);
    let folded = folded.as_str();
    let named = if clocks_only { None } else { named_day(folded, now) };
    let day_span = named.map(|n| n.1);
    let placed = |moment: Dt, sp: (usize, usize)| (moment, map_span(&origin, cover_words(folded, sp, day_span), text.len()));
    let mut earliest: i64 = if rx(r"\btomorrow\b").is_search(folded) { 1 } else { 0 };
    if let Some(n) = named {
        earliest = n.0;
    }
    let implied: Option<&str> = if rx(r"\bmorning\b").is_search(folded) {
        Some("am")
    } else if rx(r"\b(?:afternoon|evening)\b").is_search(folded) {
        Some("pm")
    } else if rx(r"\btonight\b").is_search(folded) {
        Some("tonight")
    } else if named.is_some() || earliest != 0 {
        Some("day")
    } else {
        None
    };
    let on_that_day = |read: &dyn Fn(i64) -> Option<Dt>| -> Option<Dt> {
        let mut moment = read(earliest);
        if let (Some(m), Some(n)) = (moment, named) {
            if m.date_naive() != (now + Duration::days(earliest)).date_naive() {
                moment = if n.2 != 0 { read(earliest + n.2) } else { None };
            }
        }
        moment
    };
    if let Some(colon) = rx(r"(?:\bat\s+)?\b(\d{1,2}):(\d{2})\s*(am|pm)?\b").search(folded) {
        let hour: i64 = gs(&colon, 1).parse().unwrap_or(99);
        let minute: i64 = gs(&colon, 2).parse().unwrap_or(99);
        let ampm = g(&colon, 3).or(implied);
        let moment = on_that_day(&|day| next_clock(hour, minute, meridian(hour, ampm), now, day, false));
        if let Some(m) = moment {
            return Some(placed(m, span(&colon)));
        }
    }
    let readers: [(&Re, fn(&Captures, Dt, i64, Option<&str>) -> Option<Dt>); 3] =
        [(T.re("_SHIFT_RE"), from_shift), (T.re("_AT_RE"), from_at), (T.re("_AMPM_RE"), from_at)];
    for (pattern, reader) in readers {
        let Some(m) = pattern.search(folded) else { continue };
        let Some(moment) = on_that_day(&|day| reader(&m, now, day, implied)) else { continue };
        return Some(placed(moment, span(&m)));
    }
    if clocks_only {
        return None;
    }
    if let Some(n) = named {
        if n.0 == 0 && n.2 != 0 && T.re("_BARE_DATE").is_full(&folded[n.1 .0..n.1 .1]) {
            let morning = on_day(now, 0, 9, 0);
            return Some(placed(if morning > now { morning } else { on_day(now, n.2, 9, 0) }, n.1));
        }
        if n.0 > 0 && !T.re("_REL_RE").is_search(folded) {
            let said = &folded[n.1 .0..n.1 .1];
            if !(T.re("_WEEKDAY_RE").is_full(said) && rx(r"(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday)\b").is_match(said)) {
                return Some(placed(on_day(now, n.0, 9, 0), n.1));
            }
        }
    }
    let stripped = folded.trim();
    let pad = folded.len() - folded.trim_start().len();
    let whole = (pad, pad + stripped.len());
    if let Some(m) = T.re("_BARE_AMPM").fullmatch(stripped) {
        let hour: i64 = gs(&m, 1).parse().unwrap_or(99);
        let minute: i64 = g(&m, 2).unwrap_or("0").parse().unwrap_or(99);
        if let Some(moment) = next_clock(hour, minute, g(&m, 3), now, earliest, false) {
            return Some(placed(moment, whole));
        }
    }
    if let Some(m) = T.re("_BARE_CLOCK").fullmatch(stripped) {
        let hour: i64 = gs(&m, 1).parse().unwrap_or(99);
        let minute: i64 = gs(&m, 2).parse().unwrap_or(99);
        if (0..=23).contains(&hour) {
            if let Some(moment) = next_clock(hour, minute, None, now, earliest, false) {
                return Some(placed(moment, whole));
            }
        }
    }
    if stripped == "tomorrow" {
        return Some(placed(on_day(now, 1, 9, 0), whole));
    }
    if let Some(relative) = T.re("_REL_RE").search(folded) {
        let mut seconds = relative_seconds(gs(&relative, 1));
        let mut sp = span(&relative);
        while let Some(s) = seconds {
            let more_end = rx(r"\s+(?:and\s+)?").match_(&folded[sp.1..]).map(|c| span(&c).1).unwrap_or(0);
            let after = &folded[sp.1 + more_end..];
            let Some(extra) = T.re("_DURATION_RE").match_(after) else { break };
            let part = relative_seconds(g(&extra, 1).unwrap_or(gs(&extra, 0)));
            let Some(part) = part else { break };
            if part >= s || s + part > 24 * 3600 {
                break;
            }
            seconds = Some(s + part);
            sp = (sp.0, sp.1 + more_end + span(&extra).1);
        }
        if let Some(s) = seconds {
            if earliest == 0 {
                return Some(placed(now + Duration::seconds(s), sp));
            }
        }
    }
    if earliest != 0 {
        if let Some(word) = rx(r"\btomorrow\b").search(folded) {
            return Some(placed(on_day(now, 1, 9, 0), span(&word)));
        }
    }
    let morning = rx(r"\b(?:first thing )?in the morning\b|\bfirst thing\b").search(folded);
    let said_a_number = rx(r"\b(?:\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\b").is_search(folded);
    if let Some(m) = morning {
        if !said_a_number {
            let today = on_day(now, 0, 9, 0);
            return Some(placed(if today > now { today } else { on_day(now, 1, 9, 0) }, span(&m)));
        }
    }
    None
}

pub fn spoken_clock(moment: &Dt) -> String { crate::timeutil::clock12(moment) }

/// The clock, plus tomorrow when the time is not today.
pub fn spoken_when(moment: &Dt, now: Option<Dt>) -> String {
    let clock = spoken_clock(moment);
    let current = now.unwrap_or_else(Local::now);
    let (md, cd) = (moment.date_naive(), current.date_naive());
    if md == cd {
        return clock;
    }
    if md == (current + Duration::days(1)).date_naive() {
        return format!("{clock} tomorrow");
    }
    let ahead = (md - cd).num_days();
    if 1 < ahead && ahead < 7 {
        return format!("{clock} on {}", moment.format("%A"));
    }
    format!("{clock} on {} {}", moment.format("%A, %B"), moment.day())
}

/// A clock time, a bare '6:00 PM', 'tomorrow', or 'in 20 minutes'. None when the words name no time.
pub fn when_from(text: &str, now: Dt) -> Option<Dt> { locate_when(text, now, false).map(|f| f.0) }

fn duration_in(tail_text: &str) -> Option<(i64, String)> {
    let text = squash(tail_text);
    let m = T.re("_DURATION_RE").match_(&text)?;
    let mut seconds = relative_seconds(g(&m, 1).unwrap_or(gs(&m, 0)))?;
    let mut rest = text[span(&m).1..].trim().to_string();
    if seconds % 3600 == 0 {
        if let Some(bare) = rx(r"(?:and\s+)?(\d{1,2}|[a-z]+(?: [a-z]+)?)(?=\s*$|\s+(?:to|for)\b)").match_(&rest) {
            if let Some(count) = count_words(gs(&bare, 1)) {
                if count > 0 && count < 60 {
                    seconds += count * 60;
                    rest = rest[span(&bare).1..].trim().to_string();
                }
            }
        }
    }
    for _ in 0..2 {
        let cut = rx(r"^and\s+").sub(&rest, "", 0);
        let Some(more) = T.re("_DURATION_RE").match_(&cut) else { break };
        let Some(part) = relative_seconds(g(&more, 1).unwrap_or(gs(&more, 0))) else { break };
        if part >= seconds {
            break;
        }
        seconds += part;
        rest = cut[span(&more).1..].trim().to_string();
    }
    if seconds > 24 * 3600 {
        return None;
    }
    let mut purpose = String::new();
    if let Some(led) = rx(r"(?:to|for)\s+(.+)$").match_(&rest) {
        purpose = strip_chars(gs(&led, 1), " .").to_string();
    } else if !rest.is_empty() {
        return None;
    }
    Some((seconds, purpose))
}

fn timer_command(phrase: &str, original: &str) -> Option<QuickCommand> {
    let m = rx(r"\btimer(?:\s+for)?\s+(.+)$").search(phrase)?;
    let tail_text = gs(&m, 1);
    let (seconds, mut purpose) = match duration_in(tail_text) {
        Some(p) => p,
        None => {
            let bare = rx(r"(\d{1,3}|[a-z]+(?: [a-z]+)?)(?:\s+(?:for|to)\s+(.+))?").fullmatch(tail_text.trim())?;
            let count = count_words(gs(&bare, 1))?;
            if !(1..=180).contains(&count) {
                return None;
            }
            (count * 60, strip_chars(gs(&bare, 2), " .").to_string())
        }
    };
    if !purpose.is_empty() {
        if let Some(raw) = rxi(&format!(r"\b(?:to|for)\s+{}\s*$", escape(&purpose))).search(original) {
            let from = &original[span(&raw).0..];
            let after = from.trim_start().splitn(2, char::is_whitespace).nth(1).unwrap_or(from);
            purpose = strip_chars(after.trim_start(), " .").to_string();
        }
    }
    Some(QuickCommand::new("timer").seconds(seconds).detail(&purpose))
}

fn timer_as_reminder(phrase: &str, original: &str) -> Option<QuickCommand> {
    for label in ["set a timer", "set timer", "start a timer", "start timer"] {
        if phrase != label && !phrase.starts_with(&format!("{label} ")) {
            continue;
        }
        let now = Local::now();
        let mut detail = tail(original, label);
        let located = if detail.is_empty() { None } else { locate_when(&detail, now, false) };
        let when = match located {
            None if detail.is_empty() => {
                detail = "Timer".into();
                crate::timeutil::iso_seconds(&(now + Duration::minutes(5)))
            }
            Some((moment, sp)) => {
                detail = or_default(cut_when(&detail, sp), "Timer");
                crate::timeutil::iso_seconds(&moment)
            }
            None => String::new(),
        };
        return Some(QuickCommand::new("remind").detail(&or_default(detail, "Timer")).when(&when));
    }
    None
}

pub fn timer_seconds(phrase: &str) -> i64 {
    rx(r"timer(?: for)? (.+)$").search(phrase).and_then(|m| duration_in(gs(&m, 1))).map(|p| p.0).unwrap_or(0)
}

pub fn timer_label(seconds: i64) -> String {
    if seconds % 3600 == 0 {
        let h = seconds / 3600;
        return if h == 1 { "1 hour".into() } else { format!("{h} hours") };
    }
    if seconds % 60 == 0 {
        let m = seconds / 60;
        return if m == 1 { "1 minute".into() } else { format!("{m} minutes") };
    }
    if seconds == 1 { "1 second".into() } else { format!("{seconds} seconds") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(text: &str) -> String { match_quick_command(text).map(|c| c.kind).unwrap_or_default() }

    #[test]
    fn common_lines() {
        assert_eq!(kind("what time is it"), "time");
        assert_eq!(kind("Could you please tell me the time real quick"), "time");
        assert_eq!(kind("thanks"), "thanks");
        assert_eq!(kind("stop my timer"), "cancel_timer");
        assert_eq!(kind("scan my computer my ram usage is very high"), "scan");
        assert_eq!(kind("what is photosynthesis"), "");
        assert_eq!(kind("open number 2"), "open_number");
        let t = match_quick_command("set a timer for 10 minutes to check the oven").unwrap();
        assert_eq!((t.kind.as_str(), t.seconds, t.detail.as_str()), ("timer", 600, "check the oven"));
        let r = match_quick_command("remind me at 5 pm to call mom").unwrap();
        assert_eq!(r.kind, "remind");
        assert_eq!(r.detail, "to call mom");
        assert!(r.when.contains("T17:00:00"));
        let n = match_quick_command("my name is anna").unwrap();
        assert_eq!(n.detail, "My name is Anna");
        assert_eq!(match_quick_command("call yourself edith").unwrap().detail, "edith");
    }

    #[test]
    fn clock_parsing() {
        let now = Local.with_ymd_and_hms(2026, 3, 4, 10, 0, 0).unwrap();
        let (m, _) = locate_when("in 1 hour 30 minutes", now, false).unwrap();
        assert_eq!((m - now).num_minutes(), 90);
        let (m, _) = locate_when("tomorrow at 3", now, false).unwrap();
        assert_eq!((m.day(), m.hour()), (5, 15));
        let (m, _) = locate_when("at half past four", now, false).unwrap();
        assert_eq!((m.hour(), m.minute()), (16, 30));
        let (m, sp) = locate_when("call mom at 6pm", now, false).unwrap();
        assert_eq!(m.hour(), 18);
        assert_eq!(cut_when("call mom at 6pm", sp), "call mom");
        assert_eq!(spoken_when(&m, Some(now)), "6:00 PM");
    }
}

#[cfg(test)]
mod parity {
    use super::*;
    use serde_json::Value;

    /// Every sentence from the Python tests and tables, answered the same way as commands.py.
    #[test]
    fn matches_python() {
        let cases: Vec<Value> = serde_json::from_str(include_str!("../testdata/quick_cases.json")).unwrap();
        let mut bad = Vec::new();
        let now = Local.with_ymd_and_hms(2026, 6, 10, 10, 0, 0).unwrap();
        for case in &cases {
            let text = case["text"].as_str().unwrap();
            let want = &case["q"];
            let got = match_quick_command(text);
            let same = match (want, &got) {
                (Value::Null, None) => true,
                (Value::Array(w), Some(g)) => {
                    let when_ok = match (w[4].as_str().unwrap(), g.when.as_str()) {
                        ("", "") => true,
                        (a, b) if !a.is_empty() && !b.is_empty() => {
                            // A clock time ("at 3 pm") is the same moment; a span ("in 20 minutes") is the same
                            // distance from the moment each side was asked.
                            let (pa, pb) = (crate::timeutil::parse_iso(a), crate::timeutil::parse_iso(b));
                            // A clock time that had not passed when the reference was made, but has now,
                            // rolls to tomorrow on both sides: the same time of day a day later.
                            let same_moment = matches!((pa, pb), (Some(x), Some(y)) if (x - y).num_seconds().abs() <= 120
                                || [43_200, 86_400].iter().any(|d| ((y - x).num_seconds() - d).abs() <= 120) && y > Local::now() && x < Local::now()
                                // The reference was recorded on an earlier day: "tomorrow" then is the same time of
                                // day, whole days earlier, than "tomorrow" now. A bare clock time ("two thirty") is the
                                // next one, so it can also move by half a day once that time has passed today.
                                || { let r = (y - x).num_seconds().rem_euclid(43_200); (r <= 120 || r >= 43_080) && y > x && y > Local::now() });
                            let same_span = match (case["q_when_offset"].as_i64(), pb) {
                                (Some(off), Some(y)) => ((y - Local::now()).num_seconds() - off).abs() <= 120,
                                _ => false,
                            };
                            same_moment || same_span
                        }
                        _ => false,
                    };
                    w[0] == g.kind.as_str() && w[1] == g.speech.as_str() && w[2] == g.detail.as_str() && w[3].as_i64() == Some(g.seconds) && when_ok
                }
                _ => false,
            };
            if !same {
                bad.push(format!("{text:?}: python {want} rust {got:?}"));
            }
            if case["lead"].as_str().unwrap() != strip_lead(text) {
                bad.push(format!("strip_lead {text:?}: python {:?} rust {:?}", case["lead"], strip_lead(text)));
            }
            if case["spoken"].as_str().unwrap() != spoken_forms(text) {
                bad.push(format!("spoken {text:?}: python {:?} rust {:?}", case["spoken"], spoken_forms(text)));
            }
            let lw = when_from(text, now).map(|m| (m - now).num_seconds());
            let ok = match (case["when_offset"].as_i64(), lw) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() <= 120,
                _ => false,
            };
            if !ok {
                bad.push(format!("when_from {text:?}: python {} rust {lw:?}", case["when_offset"]));
            }
            let f = crate::goals::goal_followup(text).map(|c| (c.kind, c.detail));
            let fw = &case["f"];
            let fok = match (fw, &f) {
                (Value::Null, None) => true,
                (Value::Array(w), Some((k, d))) => w[0] == k.as_str() && w[1] == d.as_str(),
                _ => false,
            };
            if !fok {
                bad.push(format!("followup {text:?}: python {fw} rust {f:?}"));
            }
        }
        for line in bad.iter().take(60) {
            eprintln!("{line}");
        }
        assert!(bad.is_empty(), "{} of {} cases differ", bad.len(), cases.len());
    }
}

#[cfg(test)]
mod button_phrases {
    use super::*;

    /// Every line a button on the page sends must reach the right action.
    #[test]
    fn every_button_line_is_understood() {
        let kind = |t: &str| match_quick_command(t).map(|q| q.kind).unwrap_or_default();
        assert_eq!(kind("what's on my screen"), "screen");
        assert_eq!(kind("read the small text on my screen"), "screen_text");
        assert_eq!(kind("pause the journal"), "journal_pause");
        assert_eq!(kind("resume the journal"), "journal_resume");
        assert_eq!(kind("find essay pdf"), "find");
        assert_eq!(kind("weekly review"), "weekly");
        assert!(kind("remind me at 6 to stretch").starts_with("remind"), "{}", kind("remind me at 6 to stretch"));
        let web = crate::intents::match_tool("search the web for cheap 12v power supplies");
        assert!(match_quick_command("search the web for cheap 12v power supplies").is_none());
        assert_eq!(web.map(|w| w.query), Some("cheap 12v power supplies".to_string()));
    }
}

/// Prints how everyday phrasings are read. Run: cargo test probe_phrasings -- --ignored --nocapture
#[cfg(test)]
mod probe {
    use super::*;

    #[test]
    #[ignore]
    fn probe_phrasings() {
        let lines = [
            // reminders and timers
            "remind me in 10 minutes", "set a reminder for 10 minutes", "set a reminder in 10 minutes", "remind me at 3pm",
            "set a reminder for 3 pm", "can you remind me in an hour", "remind me tomorrow at 9", "reminder in 5 minutes", "a reminder at 6",
            "remind me in half an hour to call mom", "set a 10 minute timer", "set a timer for 10 minutes", "timer 5 minutes",
            "start a timer for 2 minutes", "how long is left on my timer", "how much time is left", "cancel the timer",
            "stop the timer", "what's my next reminder", "what reminders do I have", "cancel my reminder", "delete the reminder",
            "wake me up at 7", "set an alarm for 7 am",
            // undo
            "undo", "undo that", "yes undo", "yes undo that", "undo it please", "please undo that", "cancel that", "cancel it",
            "scratch that", "take it back", "never mind that", "oops undo", "no undo", "i didn't mean that",
            // goals
            "add a goal", "add a goal to finish the bracket", "new goal clean my room", "my goals", "what are my goals",
            "show my goals", "i finished goal 1", "mark goal 1 done", "goal 1 is done", "i completed my first goal",
            "i finished the bracket", "complete goal two", "remove goal 1", "delete goal 2", "how many goals have i completed",
            // memory, pins, misc
            "remember that my locker is 42", "what do you remember", "pin that", "copy that", "say that again", "stop",
            "what time is it", "what's the date", "brief me", "what can you do", "help", "fresh start", "thank you",
            // citations
            "cite this", "cite this page", "cite this in apa", "give me a citation", "can i get a citation for this page",
            "make a citation", "cite this website in mla", "now in apa", "citation please", "what's the source",
            "give me the sources", "cite your sources", "where did you get that",
        ];
        for l in lines {
            let k = match match_quick_command(l) {
                Some(q) => format!("{} | {} | {}", q.kind, q.detail, q.when),
                None => match crate::goals::match_goal(l) {
                    Some(q) => format!("goal:{} | {}", q.kind, q.detail),
                    None => "-- (goes to the AI)".to_string(),
                },
            };
            println!("{l:45} => {k}");
        }
    }
}

/// Every everyday way of saying a command lands on the same command. Run: cargo test same_intent -- --nocapture
#[cfg(test)]
mod same_intent {
    use super::*;

    fn kind_of(line: &str) -> String {
        match_quick_command(line).map(|q| q.kind).or_else(|| crate::goals::match_goal(line).map(|q| q.kind)).unwrap_or_else(|| "AI".into())
    }

    #[test]
    fn same_intent() {
        let groups: &[(&str, &[&str])] = &[
            ("time", &["what time is it", "what's the time", "tell me the time", "do you know what time it is", "what time is it right now", "time please"]),
            ("timer", &["set a timer for 5 minutes", "5 minute timer", "set a 5 minute timer", "start a 5 minute timer", "timer for 5 minutes",
                "can you set a timer for 5 minutes", "start a timer for 5 minutes", "put a timer on for 5 minutes"]),
            ("remind", &["remind me in 5 minutes", "set a reminder for 5 minutes", "reminder in 5 minutes", "can you remind me in 5 minutes",
                "remind me in 5 minutes to stretch", "please remind me in 5 minutes", "create a reminder for 5 minutes", "make a reminder for 5 minutes",
                "add a reminder for 5 minutes", "new reminder in 5 minutes", "i need a reminder in 5 minutes", "set a reminder in 5 minutes to stretch",
                "remind me at 6 to stretch", "remind me tomorrow at 9", "set a reminder for 6 pm"]),
            ("next_reminder", &["what's my next reminder", "what reminders do i have", "do i have any reminders", "list my reminders", "show my reminders",
                "when is my next reminder", "read my reminders"]),
            ("cancel_reminder", &["cancel my reminder", "cancel the reminder", "delete the reminder", "remove my reminder", "cancel my next reminder"]),
            ("cancel_timer", &["cancel the timer", "stop the timer", "cancel my timer", "turn off the timer", "end the timer"]),
            ("undo", &["undo", "undo that", "yes undo", "undo it please", "please undo that", "cancel that", "scratch that", "take it back", "never mind that", "oops undo"]),
            ("goal_add", &["add a goal to finish the bracket", "new goal finish the bracket", "set a goal to finish the bracket", "add goal finish the bracket",
                "create a goal to finish the bracket", "make a goal to finish the bracket", "my new goal is to finish the bracket",
                "i want to set a goal of finishing the bracket", "make it a goal to finish the bracket", "set a goal of finishing the bracket"]),
            ("goals", &["my goals", "what are my goals", "show my goals", "list my goals", "read my goals", "what goals do i have", "tell me my goals"]),
            ("goal_done", &["i finished goal 1", "mark goal 1 done", "goal 1 is done", "i completed goal 1", "complete goal 1", "check off goal 1",
                "finished goal 1", "mark goal 1 as complete", "cross off goal 1", "tick off goal 1", "i completed my first goal", "mark the first goal done"]),
            ("goal_count", &["how many goals have i completed", "how many goals have i finished", "how many goals did i complete", "what's my goal count",
                "how many goals have i done"]),
            ("goal_drop", &["remove goal 1", "delete goal 1", "drop goal 1", "get rid of goal 1"]),
            ("remember", &["remember that my locker is 42", "remember my locker is 42", "don't forget that my locker is 42", "please remember that my locker is 42"]),
            ("memories", &["what do you remember", "what do you know about me", "what have you remembered", "what do you remember about me"]),
            ("briefing", &["brief me", "give me a briefing", "morning briefing", "what's the plan for today", "catch me up on today"]),
            ("help", &["what can you do", "help", "what are your commands", "what commands can i say", "how can you help me"]),
            ("cite", &["cite this", "cite this page", "give me a citation", "make a citation", "citation please", "can i get a citation for this page",
                "cite this website", "i need a citation for this page"]),
            ("repeat", &["say that again", "repeat that", "what did you say", "can you repeat that"]),
            ("pin", &["pin that", "pin this", "pin it"]),
            ("copy", &["copy that", "copy it", "copy the answer"]),
        ];
        let mut bad = vec![];
        for (want, lines) in groups {
            for l in lines.iter() {
                let got = kind_of(l);
                if &got != want {
                    bad.push(format!("{l:45} wanted {want:16} got {got}"));
                }
            }
        }
        for b in &bad {
            eprintln!("{b}");
        }
        assert!(bad.is_empty(), "{} phrasings land somewhere else", bad.len());
    }
}
