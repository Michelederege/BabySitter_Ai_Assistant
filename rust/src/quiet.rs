//! Quiet hours. While they are on, the AI refuses to turn on.

use chrono::{NaiveTime, Timelike};

pub fn parse_hhmm(value: &str) -> Result<NaiveTime, String> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    let bad = || "Use a time like 22:00.".to_string();
    if parts.len() != 2 || !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) { return Err(bad()); }
    let h: u32 = parts[0].parse().map_err(|_| bad())?;
    let m: u32 = parts[1].parse().map_err(|_| bad())?;
    if h > 23 || m > 59 { return Err(bad()); }
    NaiveTime::from_hms_opt(h, m, 0).ok_or_else(bad)
}

pub fn in_quiet_hours_at(enabled: bool, start: &str, end: &str, now: NaiveTime) -> bool {
    if !enabled { return false; }
    let (Ok(b), Ok(f)) = (parse_hhmm(start), parse_hhmm(end)) else { return false };
    let m = NaiveTime::from_hms_opt(now.hour(), now.minute(), 0).unwrap();
    if b == f { return false; }
    if b < f { b <= m && m < f } else { m >= b || m < f }
}

pub fn in_quiet_hours(enabled: bool, start: &str, end: &str) -> bool {
    in_quiet_hours_at(enabled, start, end, chrono::Local::now().time())
}

pub fn quiet_sentence(start: &str, end: &str) -> String {
    format!("Quiet hours are {start} to {end}. The AI stays off. Turn quiet hours off in Settings to start it.")
}

pub fn alerts_silenced(enabled: bool, start: &str, end: &str) -> bool {
    if enabled { in_quiet_hours(true, start, end) } else { in_quiet_hours(true, "22:00", "07:00") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overnight() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        assert!(in_quiet_hours_at(true, "22:00", "07:00", t(23, 0)));
        assert!(in_quiet_hours_at(true, "22:00", "07:00", t(6, 59)));
        assert!(!in_quiet_hours_at(true, "22:00", "07:00", t(7, 0)));
        assert!(!in_quiet_hours_at(true, "22:00", "22:00", t(23, 0)));
    }
}
