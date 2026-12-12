//! Every command, said the ways people say it, and everyday sentences that must stay chat.
//! Probe (prints where each line goes): cargo test command_probe -- --ignored --nocapture

#[cfg(test)]
mod audit {
    use crate::commands::match_quick_command;

    /// What each line becomes, in the same order as Assistant::on_line and run_quick:
    /// "kind|detail" for a command, "tool:kind|query" for an action offered with a yes,
    /// "restyle|style" for a citation follow-up (only right after a citation), "ai_suggest" when
    /// the AI is asked which command it means, or "-" for a question to the AI.
    pub fn route(raw: &str) -> String {
        let text = crate::commands::strip_typed_name(raw.trim(), crate::settings::DEFAULT_KEYWORD);
        let text = crate::commands::strip_typed_name(&text, "kari");
        let text = crate::commands::as_heard(&text, &[crate::settings::DEFAULT_KEYWORD, "kari"]);
        if match_quick_command(&text).is_none() && crate::phonereset::answer(&text, &[]).is_some() { return "phone_reset|".into(); }
        if let Some(q) = crate::launcher::command(&text) { return format!("{}|{}", q.kind, q.detail); }
        if let Some(q) = crate::sources::command(&text) { return format!("{}|{}", q.kind, q.detail); }
        if let Some(q) = match_quick_command(&text) { return format!("{}|{}", q.kind, q.detail); }
        let lower = crate::commands::strip_lead(&text).to_lowercase();
        let words: Vec<&str> = lower.split(|c: char| !(c.is_ascii_alphanumeric() || c == '\'')).filter(|w| !w.is_empty()).collect();
        let style = crate::citations::restyle_command(&words.join(" "));
        if !style.is_empty() { return format!("restyle|{style}"); }
        if let Some(t) = crate::intents::match_tool(&text) { return format!("tool:{}|{}", t.kind, t.query); }
        if crate::suggest::looks_like_action(&text) { return "ai_suggest".into(); }
        "-".into()
    }

    /// The commands the help screen promises, each said several ways.
    pub const SAID: &[(&str, &[&str])] = &[
        ("phone_reset", &["factory reset a phone", "how do I factory reset my phone", "help me reset this android phone", "I forgot the passcode to my iphone", "wipe my old samsung", "can you help me factory reset a cricket phone"]),
        ("time", &["what time is it", "What time is it?", "kari what time is it", "um what's the time", "do you know what time it is", "tell me the time please"]),
        ("date", &["what's the date", "what is today's date", "what day is it today", "what's today's date please"]),
        ("timer", &["set a timer for 10 minutes", "timer for 10 minutes", "start a 10 minute timer", "can you set a timer for ten minutes", "10 minute timer please", "set a 1 hour timer"]),
        ("timer_left", &["how long is left", "how much time is left on the timer", "how long left on my timer", "time left?"]),
        ("cancel_timer", &["stop the timer", "cancel the timer", "turn off the timer", "kill the timer"]),
        ("remind_ask", &["remind me in 10 minutes", "reminder in 5 minutes", "set a reminder for 20 minutes", "make a reminder in 15 minutes"]),
        ("remind", &["remind me at 5 to call mom", "remind me tomorrow at 9 to take out the trash", "remind me in 15 minutes to stretch", "set an alarm for 7 am", "wake me up at 6:30", "remind me on friday at 3 to pay rent"]),
        ("next_reminder", &["what's my next reminder", "when is my next reminder", "do I have any reminders", "what reminders do I have"]),
        ("cancel_reminder", &["cancel the reminder", "cancel my reminder", "delete the reminder", "remove my reminder"]),
        ("undo", &["undo", "cancel that", "scratch that", "take it back", "undo that please", "oops undo"]),
        ("mail", &["check my email", "do I have any new emails", "read my email", "any new mail"]),
        ("calendar", &["what's on my calendar", "what's on my calendar today", "do I have anything today", "what's my schedule tomorrow"]),
        ("briefing", &["brief me", "give me my briefing", "morning briefing", "what's my day look like"]),
        ("weather", &["what's the weather", "will it rain today", "how's the weather tomorrow", "is it going to snow tonight", "do I need an umbrella today"]),
        ("set_town", &["my town is Leeds", "set my town to Boston", "I live in Chicago"]),
        ("find", &["find my essay", "find my history essay pdf", "search my files for budget", "where is my resume"]),
        ("open_number", &["open number 2", "open the second one", "open it", "open number one"]),
        ("summarize_number", &["summarize number 1", "summarize the first one", "sum up number 2"]),
        ("drive_text", &["read my drive file budget", "read my google drive file notes"]),
        ("remember", &["remember that my locker is 214", "note to self buy milk", "remember my bike lock code is 4412", "don't forget that I'm allergic to peanuts"]),
        ("memories", &["what do you remember about me", "what do you know about me", "what have I told you"]),
        ("goals", &["what are my goals", "show my goals", "list my goals"]),
        ("goal_add", &["add a goal to run a 5k", "new goal read more", "set a goal to save money", "make it a goal to read 20 books", "I want to set a goal of running a 5k", "create a goal to learn guitar"]),
        ("goal_done", &["I finished goal 1", "check off goal 2", "goal 1 is done", "I completed my first goal", "mark goal 3 as done"]),
        ("goal_drop", &["remove goal 3", "delete goal 2", "get rid of goal 1", "drop my second goal"]),
        ("goal_count", &["how many goals have I completed", "how many goals have I finished", "how many goals did I do"]),
        ("scan", &["scan my PC", "scan my computer", "check my pc for problems", "run a pc scan"]),
        ("check_update", &["check for updates", "are there any updates", "is there a new version"]),
        ("watch", &["look at monitor one", "watch my left screen", "watch monitor 2", "keep an eye on my right screen"]),
        ("unwatch", &["stop watching", "stop watching my screen", "stop looking at my screen"]),
        ("glitch", &["report a glitch", "report a bug", "that was a glitch", "That's a bug.", "report that", "log that as a bug", "Kari, report a glitch", "bug report"]),
        ("screen_read", &["read my screen", "read what's on my screen", "read the text on my screen"]),
        ("screen_copy", &["copy the text on monitor two", "copy the text on my screen"]),
        ("cite", &["cite this in MLA", "APA citation", "chicago footnote", "cite this in all formats", "now in Harvard", "cite this page", "give me a citation for this page"]),
        ("cite_sources", &["cite your sources", "what are your sources", "where did that come from"]),
        ("source_save", &["save that citation", "save those sources", "save that to my history paper"]),
        ("source_project", &["I'm working on my history paper", "what project am I on"]),
        ("sources_list", &["what are my sources", "show my sources"]),
        ("works_cited", &["make a works cited", "give me a bibliography for my essay in APA"]),
        ("requests", &["show my requests", "list my requests", "what are my requests", "what have I asked you to do"]),
        ("request_add", &["I wish you could play music", "I wish you could order pizza"]),
        ("request_remove", &["remove request 2", "delete request 1"]),
        ("copy", &["copy that", "copy it", "copy that to my clipboard", "copy the citation"]),
        ("web", &["look up the tallest building in the world", "search the web for cheap flights", "google how to fix a tap", "look up photosynthesis"]),
        ("repeat", &["say that again", "what did you say", "repeat that", "can you repeat that"]),
        ("fresh_start", &["new topic", "let's start over", "fresh start", "change of subject"]),
        ("voice_speed", &["speak slower", "speak faster", "slow down", "talk faster please"]),
        ("persona", &["call yourself Jarvis", "your name is Kari now", "I'll call you Jarvis"]),
        ("my_name", &["what's your name", "what should I call you", "who are you"]),
        ("remember", &["my name is Sam"]),
        ("game_mode", &["game mode", "switch to game mode", "go into game mode", "turn on game mode"]),
        ("leave_game", &["leave game mode", "exit game mode", "I'm done gaming", "turn game mode off"]),
        ("power_off", &["turn off the AI", "shut down the AI", "turn yourself off", "go to sleep"]),
        ("help", &["what can you do", "help", "what commands can I say", "what can I say"]),
        ("hush", &["stop talking", "be quiet", "shush", "stop"]),
        ("volume", &["turn it up", "louder", "turn the volume down", "volume to 50 percent"]),
        ("thanks", &["thanks", "thank you", "thanks a lot"]),
        ("bye", &["bye", "goodbye", "see you later", "good night"]),
        ("vram", &["how much vram do I have", "how much video memory is free", "what's my vram"]),
        ("journal_today", &["what did I do today", "show my journal", "how did I spend my day"]),
        ("task_start", &["start a task called math homework", "start working on my science project"]),
        ("task_done", &["I'm done with my task", "finish the task", "task done"]),
    ];

    /// Everyday sentences with command words in them. None of these may run a command.
    pub const CHAT: &[&str] = &[
        "what time does the store close", "I have some time to kill", "my timer broke yesterday", "remind me what a resistor does",
        "remind me how ohm's law works", "can you remember the name of that movie with the robot", "what's the weather like on mars",
        "I copied that from wikipedia", "my screen is cracked", "find out why my code crashes", "help me write an essay about bees",
        "how do I undo a git commit", "cancel my netflix subscription", "how do I cancel a timer on my phone", "what's a good name for a cat",
        "call my mom", "read me a story", "copy the homework from my friend", "is it worth upgrading my graphics card",
        "I scanned the document yesterday", "the game was really fun", "stop the war",
        "how do I report a bug on github", "I found a bug in my code", "there's a bug in my room", "report that to the police", "what's a glitch in a video game",
        "open the pod bay doors", "what are the sources of vitamin c", "I'm working on my car", "save the whales", "look at this mess",
        "my brother's game was yesterday at 5", "I had a great time at the party on saturday", "how many minutes are in 3 hours",
        "explain how a timer circuit works", "what's the best way to remember vocabulary", "how do I set an alarm on my iphone",
        "why do cats sleep so much", "tell me about the history of rome", "what's my sister's name",
        // "Find" questions that used to search files.
        "find the capital of australia", "find the derivative of x squared", "find the area of a circle with radius 3",
        "find a word that rhymes with orange", "find me a recipe for pancakes", "find directions to the mall", "find a good movie to watch",
        "find time for a walk", "find the answer to question three", "find the meaning of life", "find the best video editing software",
        "find a source for the armory show for this paper", "where is my phone", "where is the bathroom", "look for a job",
    ];

    /// File searches that must still work.
    pub const FILES: &[&str] = &["find my essay", "find my cv", "find my tax pdf", "find the file called resume", "find the history paper",
        "find the pdf called invoice", "look for my notes", "look for my essay docx", "pull up my current tax pdf", "where is my tax pdf",
        "where is my resume", "find all stls", "find essay pdf", "search my files for budget", "locate my schematic", "find my kicad project",
        "find chemlab", "find dragons", "find all dragons"];

    /// What each group may land on. A tool (weather, web, town) is offered with a yes; a citation
    /// restyle only works right after a citation; the time command also says the date, and the
    /// next-reminder command also says how long is left on the timer.
    fn accepted(group: &str) -> &'static [&'static str] {
        match group {
            "date" => &["time"],
            "timer_left" => &["next_reminder"],
            "remind_ask" => &["remind"],
            "weather" => &["tool:weather"],
            "set_town" => &["tool:set_town"],
            "web" => &["tool:web"],
            "cite" => &["cite", "restyle"],
            _ => &[],
        }
    }

    /// Every command said every way lands on the right command; everyday talk never runs one;
    /// file searches still work and "find" questions don't search files.
    #[test]
    fn every_command_works_as_intended() {
        let _env = crate::testenv::private();
        let mut wrong = vec![];
        for (group, lines) in SAID {
            for l in *lines {
                let r = route(l);
                let kind = r.split('|').next().unwrap_or("");
                let ok = kind == *group || accepted(group).contains(&kind);
                if !ok { wrong.push(format!("{l:?} should be {group}, is {r}")); }
            }
        }
        for l in CHAT {
            let r = route(l);
            // A question, or at most an offer that waits for a yes. Never a command that runs.
            if !(r == "-" || r == "ai_suggest" || r.starts_with("tool:")) { wrong.push(format!("{l:?} should be chat, is {r}")); }
        }
        for l in ["remind me what a resistor does", "my brother's game was yesterday at 5", "find the area of a circle with radius 3", "find me a recipe for pancakes"] {
            if route(l) != "-" { wrong.push(format!("{l:?} should go straight to the AI, is {}", route(l))); }
        }
        for l in FILES {
            if !route(l).starts_with("find|") { wrong.push(format!("{l:?} should search files, is {}", route(l))); }
        }
        // Names come out clean: what was asked for, without the words around it.
        for (l, want) in [("start a task called math homework", "task_start|math homework"), ("add a goal to run a 5k", "goal_add|run a 5k"),
            ("remind me in 15 minutes to stretch", "remind|to stretch"), ("search my files for budget", "find|budget"),
            ("remember that my locker is 214", "remember|my locker is 214"), ("save that to my history paper", "source_save|my history paper")] {
            if route(l) != want { wrong.push(format!("{l:?} should be {want}, is {}", route(l))); }
        }
        assert!(wrong.is_empty(), "{} lines are wrong:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    #[ignore]
    fn command_probe() {
        let _env = crate::testenv::private();
        for (want, lines) in SAID {
            for l in *lines { eprintln!("SAID {want:<16} {l:<52} -> {}", route(l)); }
        }
        for l in CHAT { eprintln!("CHAT {l:<69} -> {}", route(l)); }
        for l in FILES { eprintln!("FILE {l:<69} -> {}", route(l)); }
    }
}

#[cfg(test)]
mod task_reply {
    /// The task-done reply starts its sentence with a capital, whatever the name was typed as.
    #[test]
    fn task_done_reads_as_a_sentence() {
        let moment = chrono::Local::now().naive_local();
        let mut d = crate::journal::Day { date: String::new(), apps: vec![], tasks: vec![] };
        crate::journal::start_task(&mut d, "math homework", moment);
        assert_eq!(crate::journal::finish_task(&mut d, moment, false), "Done. Math homework took under a minute.");
    }
}

#[cfg(test)]
mod speech {
    //! Commands the way speech recognition writes them down: capitals and full stops, fillers,
    //! "four" for "for", digits for numbers, "opened" for "open". Probe:
    //! cargo test speech_variants_probe -- --ignored --nocapture
    use super::audit::{route, CHAT, SAID};

    const NUMBERS: &[(&str, &str)] = &[("1", "one"), ("2", "two"), ("3", "three"), ("5", "five"), ("6", "six"), ("7", "seven"), ("9", "nine"),
        ("10", "ten"), ("15", "fifteen"), ("20", "twenty"), ("50", "fifty")];
    const PAST: &[(&str, &str, &str)] = &[("open", "opened", "opens"), ("set", "set", "sets"), ("start", "started", "starts"), ("stop", "stopped", "stops"),
        ("check", "checked", "checks"), ("cancel", "canceled", "cancels"), ("turn", "turned", "turns"), ("remind", "reminded", "reminds"),
        ("find", "found", "finds"), ("show", "showed", "shows"), ("copy", "copied", "copies"), ("look", "looked", "looks"),
        ("search", "searched", "searches"), ("scan", "scanned", "scans"), ("save", "saved", "saves"), ("remove", "removed", "removes"),
        ("delete", "deleted", "deletes"), ("cite", "cited", "cites"), ("add", "added", "adds"), ("make", "made", "makes"), ("give", "gave", "gives"),
        ("switch", "switched", "switches"), ("leave", "left", "leaves"), ("exit", "exited", "exits"), ("mark", "marked", "marks"),
        ("call", "called", "calls"), ("speak", "spoke", "speaks"), ("talk", "talked", "talks"), ("watch", "watched", "watches"),
        ("summarize", "summarized", "summarizes"), ("read", "read", "reads"), ("undo", "undid", "undoes"), ("brief", "briefed", "briefs"),
        ("finish", "finished", "finishes"), ("drop", "dropped", "drops"), ("kill", "killed", "kills"), ("go", "went", "goes"), ("shut", "shut", "shuts")];

    fn cap(s: &str) -> String { let mut c = s.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }
    fn swap_word(s: &str, from: &str, to: &str) -> Option<String> {
        let w: Vec<&str> = s.split(' ').collect();
        if !w.iter().any(|x| x.eq_ignore_ascii_case(from)) { return None; }
        Some(w.iter().map(|x| if x.eq_ignore_ascii_case(from) { to } else { x }).collect::<Vec<_>>().join(" "))
    }

    pub fn variants(l: &str) -> Vec<(&'static str, String)> {
        let base = l.trim_end_matches(['?', '.', '!']).to_string();
        let mut v = vec![
            ("Sentence.", format!("{}.", cap(&base))),
            ("Question?", format!("{}?", cap(&base))),
            ("Um, x", format!("Um, {base}.")),
            ("Uh x", format!("uh {base}")),
            ("Okay, x", format!("Okay, {base}.")),
            ("So x", format!("So {base}")),
            ("Hey, x", format!("Hey, {base}.")),
            ("x please", format!("{base} please")),
            ("x, thanks", format!("{}, thanks.", cap(&base))),
            ("can you x", format!("Can you {base}?")),
            ("could you please x", format!("Could you please {base}?")),
            ("please x", format!("Please {base}.")),
        ];
        for (from, to) in [("for", "four"), ("to", "too"), ("two", "to"), ("what's", "whats"), ("what's", "what is"), ("I'm", "im"), ("I'm", "I am"), ("don't", "dont"),
            ("a", ""), ("the", ""), ("my", "the"), ("percent", "%")] {
            if let Some(s) = swap_word(&base, from, to) { v.push(("word swap", s.split_whitespace().collect::<Vec<_>>().join(" "))); }
        }
        for (d, w) in NUMBERS {
            if let Some(s) = swap_word(&base, d, w) { v.push(("digit→word", s)); }
            if let Some(s) = swap_word(&base, w, d) { v.push(("word→digit", s)); }
        }
        if let Some(i) = base.find(|c: char| c.is_ascii_digit()) {
            let after = &base[i..];
            if let Some(sp) = after.find(" minute") { v.push(("10-minute", format!("{}{}-{}", &base[..i], &after[..sp], &after[sp + 1..]))); }
        }
        let first = base.split(' ').next().unwrap_or("").to_lowercase();
        if let Some((_, past, third)) = PAST.iter().find(|(b, _, _)| *b == first) {
            let rest = &base[first.len()..];
            if *past != first { v.push(("past tense", format!("{past}{rest}"))); }
            v.push(("-s", format!("{third}{rest}")));
            v.push(("Past.", format!("{}{rest}.", cap(past))));
        }
        v
    }

    fn ok(group: &str, r: &str) -> bool {
        let kind = r.split('|').next().unwrap_or("");
        kind == group || match group {
            "date" => kind == "time", "timer_left" => kind == "next_reminder", "remind_ask" => kind == "remind",
            "weather" => kind == "tool:weather", "set_town" => kind == "tool:set_town", "web" => kind == "tool:web",
            "cite" => kind == "restyle", _ => false,
        }
    }

    #[test]
    #[ignore]
    fn speech_variants_probe() {
        let _env = crate::testenv::private();
        let (mut total, mut missed, mut wrong) = (0, vec![], vec![]);
        for (group, lines) in SAID {
            for l in *lines {
                if !ok(group, &route(l)) { continue; } // the clean line itself is the audit's business
                for (kind, said) in variants(l) {
                    total += 1;
                    let r = route(&said);
                    if ok(group, &r) { continue; }
                    let line = format!("{group:<16} {kind:<12} {said:<55} -> {r}");
                    if r == "-" || r == "ai_suggest" { missed.push(line) } else { wrong.push(line) }
                }
            }
        }
        let mut chat_wrong = vec![];
        for l in CHAT {
            for (kind, said) in variants(l) {
                let r = route(&said);
                if !(r == "-" || r == "ai_suggest" || r.starts_with("tool:")) { chat_wrong.push(format!("{kind:<12} {said:<60} -> {r}")); }
            }
        }
        eprintln!("{total} spoken versions of commands; {} fell through to the AI, {} ran the wrong command; {} chat versions ran a command", missed.len(), wrong.len(), chat_wrong.len());
        for l in &wrong { eprintln!("WRONG {l}"); }
        for l in &chat_wrong { eprintln!("CHAT  {l}"); }
        for l in &missed { eprintln!("MISS  {l}"); }
    }
}

#[cfg(test)]
mod heard {
    use super::audit::route;

    /// Speech-recognition slips still run the command they were meant to.
    #[test]
    fn slips_still_run_their_command() {
        let _env = crate::testenv::private();
        let mut wrong = vec![];
        for (said, want) in [
            ("Canceled my reminder.", "cancel_reminder"), ("Removes my reminder.", "cancel_reminder"),
            ("Set a timer four 10 minutes.", "timer"), ("set a timer four ten minutes", "timer"),
            ("What is my schedule tomorrow?", "calendar"), ("I am done gaming.", "leave_game"), ("I am done with my task", "task_done"),
            ("Um, Kari, what time is it?", "time"), ("Checks for updates.", "check_update"), ("Checked for updates.", "check_update"),
            ("Started a 10 minute timer.", "timer"), ("Stopped the timer.", "cancel_timer"), ("Opened number 2.", "open_number"),
            ("Switched to game mode.", "game_mode"), ("switch too game mode", "game_mode"), ("Turned off the AI.", "power_off"),
            ("whats the weather", "tool:weather"), ("Turn off AI.", "power_off"), ("shut down AI", "power_off"), ("Searched the web for cheap flights.", "tool:web"), ("Copied that.", "copy"),
        ] {
            let r = route(said);
            if r.split('|').next() != Some(want) { wrong.push(format!("{said:?} should be {want}, is {r}")); }
        }
        // Mending never turns ordinary talk into a command.
        for said in ["Found my keys!", "Went to sleep.", "Called my mom yesterday.", "Opened a can of beans.", "Watched a movie last night.",
            "Started a new job today.", "Checked the oven.", "Turned twenty today.", "I'm too tired.", "Me too.", "It is what it is.",
            "What is a resistor?", "I am so hungry", "Stopped by the store", "Saved a lot of money this month", "Looked everywhere for it",
            "Reads like a novel", "Shows up late every day", "Added sugar to the tea", "Four people came", "too many cooks"] {
            let r = route(said);
            if !(r == "-" || r == "ai_suggest") { wrong.push(format!("{said:?} should be chat, is {r}")); }
        }
        assert!(wrong.is_empty(), "{} lines are wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}
