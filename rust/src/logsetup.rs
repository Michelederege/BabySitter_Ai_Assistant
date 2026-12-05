//! A small log that never contains a conversation: power changes and errors only.

use parking_lot::Mutex;
use std::io::Write;

static LOCK: Mutex<()> = Mutex::new(());
const MAX_BYTES: u64 = 512_000;

fn write_line(level: &str, text: &str) {
    let _guard = LOCK.lock();
    let path = crate::paths::logs_dir().join("babysitter.log");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > MAX_BYTES {
            for i in (1..3).rev() {
                let from = path.with_file_name(format!("babysitter.log.{i}"));
                let to = path.with_file_name(format!("babysitter.log.{}", i + 1));
                let _ = std::fs::rename(&from, &to);
            }
            let _ = std::fs::rename(&path, path.with_file_name("babysitter.log.1"));
        }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S,%3f");
        let _ = writeln!(f, "{now} {level} {text}");
    }
}

pub fn info(text: impl AsRef<str>) { write_line("INFO", text.as_ref()); }
pub fn error(text: impl AsRef<str>) { write_line("ERROR", text.as_ref()); }

#[macro_export]
macro_rules! log_info { ($($t:tt)*) => { $crate::logsetup::info(format!($($t)*)) }; }
#[macro_export]
macro_rules! log_error { ($($t:tt)*) => { $crate::logsetup::error(format!($($t)*)) }; }
