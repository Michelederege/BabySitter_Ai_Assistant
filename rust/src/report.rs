//! A problem report: one zip file, made on this PC, with what is needed to find a bug and
//! nothing personal. It is never sent anywhere; you decide whether to share it.
//!
//! In it: the version, this PC's hardware, the AI's state, the settings with personal values
//! blanked, the recent events and the logs. Not in it: memory, history, the journal, notes,
//! reminders, linked accounts, keys or tokens. Email addresses, your Windows user name and the
//! PC's name are replaced in every file, and anything that looks like a key in a link is hidden.

use std::io::Write;
use std::path::{Path, PathBuf};

/// Settings that say something about you or your home, blanked in the report.
const PERSONAL_SETTINGS: &[&str] = &[
    "google_client_id", "microsoft_client_id", "home_url", "home_music_entity", "weather_place",
    "journal_excluded", "search_folders", "last_weekly_review",
];

/// The tail of each log, so a report stays small enough to share.
const LOG_TAIL: usize = 2 * 1024 * 1024;

pub fn reports_dir() -> PathBuf {
    let p = crate::paths::data_dir().join("reports");
    let _ = std::fs::create_dir_all(&p);
    p
}

/// Hide what would identify you: email addresses, the Windows user name, the PC's name, and
/// values of anything named like a key, token, secret, password or code.
pub fn scrub(text: &str) -> String {
    let mut t = text.to_string();
    let email = regex::Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap();
    t = email.replace_all(&t, "<email>").to_string();
    let secret = regex::Regex::new(r"(?i)\b(access_token|refresh_token|token|api_?key|key|secret|client_secret|password|code)=([^&\s]+)").unwrap();
    t = secret.replace_all(&t, "$1=<hidden>").to_string();
    for (var, shown) in [("USERNAME", "<you>"), ("COMPUTERNAME", "<pc>")] {
        if let Ok(v) = std::env::var(var) {
            let v = v.trim();
            if v.len() >= 2 {
                let re = regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(v))).unwrap();
                t = re.replace_all(&t, shown).to_string();
            }
        }
    }
    t
}

/// The settings as JSON, with personal values blanked.
pub fn settings_text(settings: &crate::settings::Settings) -> String {
    let mut v = settings.to_value();
    if let Some(m) = v.as_object_mut() {
        for k in PERSONAL_SETTINGS {
            if let Some(x) = m.get_mut(*k) {
                *x = match x {
                    serde_json::Value::Array(a) if a.is_empty() => serde_json::json!([]),
                    serde_json::Value::String(s) if s.is_empty() => serde_json::json!(""),
                    _ => serde_json::json!("<set, not shown>"),
                };
            }
        }
    }
    scrub(&serde_json::to_string_pretty(&v).unwrap_or_default())
}

pub fn tail(path: &Path, limit: usize) -> Option<String> {
    let data = std::fs::read(path).ok()?;
    let start = data.len().saturating_sub(limit);
    let text = String::from_utf8_lossy(&data[start..]).to_string();
    // Start at a whole line when the front was cut.
    Some(if start > 0 { text.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or(text) } else { text })
}

pub fn about(ctl: &crate::controller::Controller) -> String {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    let mut lines = vec![
        format!("BabySitter {} (commit {})", env!("CARGO_PKG_VERSION"), crate::updates::BUILT_COMMIT),
        format!("Made: {}", chrono::Local::now().format("%Y-%m-%d %H:%M")),
        format!("Windows: {}", sysinfo::System::long_os_version().unwrap_or_default()),
        format!("Processor: {cpu} ({} threads)", sys.cpus().len()),
        format!("Memory: {:.1} GB, {:.1} GB in use", sys.total_memory() as f64 / 1e9, sys.used_memory() as f64 / 1e9),
        format!("AI: {} (chosen level {}, loaded level {})", ctl.state(), ctl.settings.lock().intelligence, ctl.loaded_level.lock()),
        format!("Game mode AI in system memory: {}", crate::ollama::memory_only()),
    ];
    if let Some(v) = ctl.version.lock().as_ref() {
        lines.push(format!("Ollama: {} ({})", v.raw.trim(), v.message));
    }
    if ctl.ollama.port_open() {
        match ctl.ollama.installed_models() {
            Ok(m) => lines.push(format!("Models installed: {}", m.join(", "))),
            Err(e) => lines.push(format!("Models installed: could not read ({})", e.0)),
        }
    } else {
        lines.push("Ollama is not running.".into());
    }
    if let Some(s) = ctl.latest_status.lock().as_ref() {
        lines.push(format!("Last status: {}", serde_json::to_string(s).unwrap_or_default()));
    }
    scrub(&lines.join("\n"))
}

const README: &str = "BabySitter problem report\r\n\r\n\
This file was made on your PC when you asked for it. It has not been sent anywhere.\r\n\
To get help with a problem, share it with whoever is helping you.\r\n\r\n\
In it: about.txt (version, this PC's hardware, the AI's state), settings.json (with personal\r\n\
values blanked), recent-events.txt, and the BabySitter and Ollama logs.\r\n\r\n\
Not in it: your memory, history, journal, notes, reminders, goals, linked accounts, keys or\r\n\
tokens. Email addresses, your Windows user name and the PC's name were replaced in every file.\r\n";

/// Make the report and return where it is.
pub fn make(ctl: &crate::controller::Controller) -> Result<PathBuf, String> {
    let name = format!("BabySitter problem report {}.zip", chrono::Local::now().format("%Y-%m-%d %H%M%S"));
    let path = reports_dir().join(name);
    let file = std::fs::File::create(&path).map_err(|e| format!("Couldn't make the report file ({e})."))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut add = |name: &str, text: &str| -> Result<(), String> {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(text.as_bytes()).map_err(|e| e.to_string())
    };
    let result = (|| {
        add("README.txt", README)?;
        add("about.txt", &about(ctl))?;
        add("settings.json", &settings_text(&ctl.settings.lock().clone()))?;
        add("recent-events.txt", &scrub(&ctl.history.lock().join("\n")))?;
        let logs = crate::paths::logs_dir();
        for f in ["babysitter.log", "babysitter.log.1", "babysitter.log.2", "babysitter.log.3", "ollama-serve.log"] {
            if let Some(text) = tail(&logs.join(f), LOG_TAIL) {
                add(&format!("logs/{f}.txt"), &scrub(&text))?;
            }
        }
        Ok::<(), String>(())
    })();
    let finished = zip.finish().map_err(|e| e.to_string());
    if let Err(e) = result.and(finished.map(|_| ())) {
        let _ = std::fs::remove_file(&path);
        return Err(format!("Couldn't make the report ({e}). Nothing was kept."));
    }
    Ok(path)
}

/// A glitch report: the last few replies, who answered each (which AI model at which level,
/// with or without thinking, or BabySitter itself with no AI), plus the version, settings and
/// recent log. One plain-text file in the reports folder, kept on this PC; it is made only
/// when you ask, so it holds those replies' words (unlike the problem report).
pub fn glitch(ctl: &crate::controller::Controller, note: &str, recent: &[serde_json::Value]) -> Result<PathBuf, String> {
    let now = chrono::Local::now();
    let mode = ctl.reply_mode();
    let mut t = String::from("BabySitter glitch report\n");
    t += &format!("Saved {}\n", now.format("%Y-%m-%d %H:%M:%S"));
    t += &format!("What went wrong, in your words: {}\n", if note.trim().is_empty() { "(not given)" } else { note.trim() });
    t += &format!("The AI level now: {} ({}); the AI is {}.\n", mode.label, mode.model, ctl.state());
    t += &format!("\n== The last {} replies, oldest first ==\n", recent.len());
    if recent.is_empty() { t += "(none since BabySitter started)\n"; }
    for (i, r) in recent.iter().enumerate() {
        let get = |k: &str| r.get(k).and_then(serde_json::Value::as_str).unwrap_or("").trim().to_string();
        t += &format!("\n--- Reply {} ---\n", i + 1);
        for (k, label) in [("time", "Time"), ("by", "Answered by"), ("heard", "You said"), ("sent", "Sent to the AI"), ("spoken", "Spoken"), ("answer", "Full answer"), ("detail", "Details shown"), ("note", "Note")] {
            let v = get(k);
            // The full answer is left out when it is exactly what was spoken.
            if v.is_empty() || (k == "answer" && v == get("spoken")) || (k == "sent" && v == get("heard")) { continue; }
            t += &format!("{label}: {v}\n");
        }
    }
    t += "\n== This PC and BabySitter ==\n";
    t += &about(ctl);
    t += "\n\n== Settings ==\n";
    t += &settings_text(&ctl.settings.lock().clone());
    t += "\n\n== Recent log ==\n";
    t += &scrub(&tail(&crate::paths::logs_dir().join("babysitter.log"), 12_000).unwrap_or_default());
    let path = reports_dir().join(format!("BabySitter glitch report {}.txt", now.format("%Y-%m-%d %H%M%S")));
    std::fs::write(&path, t).map_err(|e| format!("Couldn't save the glitch report ({e})."))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_personal_things() {
        let t = scrub("mail from someone.name@example.com, GET /token?code=abc123&state=x refresh_token=zzz");
        assert!(!t.contains("example.com") && !t.contains("abc123") && !t.contains("zzz"), "{t}");
        assert!(t.contains("<email>") && t.contains("code=<hidden>") && t.contains("state=x"), "{t}");
        if let Ok(u) = std::env::var("USERNAME") {
            if u.len() >= 2 {
                let t = scrub(&format!(r"C:\Users\{u}\AppData\Local\BabySitter"));
                assert!(t.contains(r"C:\Users\<you>\AppData") && !t.contains(&u), "{t}");
            }
        }
    }

    #[test]
    fn makes_a_zip_with_the_expected_files() {
        let _private = crate::testenv::private();
        let emit: crate::controller::Emit = std::sync::Arc::new(|_: &str, _: serde_json::Value| {});
        let ctl = crate::controller::Controller::new(crate::settings::Settings::default(), emit);
        let path = make(&ctl).expect("report");
        let names: Vec<String> = {
            let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
            (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect()
        };
        let _ = std::fs::remove_file(&path);
        for want in ["README.txt", "about.txt", "settings.json", "recent-events.txt"] {
            assert!(names.iter().any(|n| n == want), "{want} missing from {names:?}");
        }
        assert!(!names.iter().any(|n| n.contains("memory") || n.contains("session") || n.contains("secret")), "{names:?}");
    }

    #[test]
    fn blanks_personal_settings() {
        let mut s = crate::settings::Settings::default();
        s.weather_place = "Springfield".into();
        s.home_url = "http://192.168.1.20:8123".into();
        let t = settings_text(&s);
        assert!(!t.contains("Springfield") && !t.contains("192.168.1.20"), "{t}");
        assert!(t.contains("\"weather_place\": \"<set, not shown>\"") && t.contains("\"intelligence\""), "{t}");
    }
}

#[cfg(test)]
mod glitch_tests {
    use serde_json::json;

    /// The report names who answered each reply and keeps the words; a spoken answer that is
    /// the whole answer isn't written twice.
    #[test]
    fn glitch_report_says_who_answered() {
        let _private = crate::testenv::private();
        let emit: crate::controller::Emit = std::sync::Arc::new(|_: &str, _: serde_json::Value| {});
        let ctl = crate::controller::Controller::new(crate::settings::Settings::default(), emit);
        let recent = vec![
            json!({"time": "14:02:10", "by": "the AI: qwen3.5-heretic:9b (level Low), thinking off, room for 8192 tokens, 3.1 seconds",
                "heard": "What resistor do I need for a red LED on 5V?", "spoken": "Use 300 ohms.", "answer": "Use 300 ohms.", "detail": "Where the numbers came from: …"}),
            json!({"time": "14:02:40", "by": "BabySitter itself, without the AI (a command or a fixed answer)", "heard": "report a glitch", "spoken": "Alright."}),
        ];
        let path = super::glitch(&ctl, "It said 300 ohms, should be 150.", &recent).expect("report");
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(text.contains("It said 300 ohms, should be 150."));
        assert!(text.contains("Answered by: the AI: qwen3.5-heretic:9b (level Low), thinking off"));
        assert!(text.contains("You said: What resistor do I need for a red LED on 5V?"));
        assert_eq!(text.matches("Use 300 ohms.").count(), 1, "{text}");
        assert!(text.contains("Answered by: BabySitter itself"));
        assert!(text.contains("== Settings ==") && text.contains("== Recent log =="));
    }
}
