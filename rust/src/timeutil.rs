//! Python-compatible ISO date-time parsing and printing.

use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, TimeZone};

/// datetime.fromisoformat for the shapes BabySitter writes. A time with no zone is local.
pub fn parse_iso(text: &str) -> Option<DateTime<Local>> {
    let t = text.trim();
    if t.is_empty() { return None; }
    if let Ok(d) = DateTime::<FixedOffset>::parse_from_rfc3339(t) { return Some(d.with_timezone(&Local)); }
    for f in ["%Y-%m-%dT%H:%M:%S%.f%:z", "%Y-%m-%dT%H:%M%:z", "%Y-%m-%d %H:%M:%S%.f%:z", "%Y-%m-%d %H:%M%:z"] {
        if let Ok(d) = DateTime::<FixedOffset>::parse_from_str(t, f) { return Some(d.with_timezone(&Local)); }
    }
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(n) = NaiveDateTime::parse_from_str(t, f) { return Local.from_local_datetime(&n).earliest(); }
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d") { return Local.from_local_datetime(&d.and_hms_opt(0, 0, 0)?).earliest(); }
    None
}

/// isoformat(timespec="seconds") with the local offset, the shape reminders are saved in.
pub fn iso_seconds(d: &DateTime<Local>) -> String { d.format("%Y-%m-%dT%H:%M:%S%:z").to_string() }
pub fn iso_minutes(d: &DateTime<Local>) -> String { d.format("%Y-%m-%dT%H:%M%:z").to_string() }

/// "%I:%M %p" with the leading zero dropped, as the Python app says times.
pub fn clock12(d: &DateTime<Local>) -> String { d.format("%I:%M %p").to_string().trim_start_matches('0').to_string() }

pub fn new_id(len: usize) -> String {
    use rand::Rng;
    let mut r = rand::thread_rng();
    (0..len).map(|_| format!("{:x}", r.gen_range(0..16))).collect()
}
