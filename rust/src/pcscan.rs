//! "Scan my PC" (pcscan.py, pcreport.py): the top apps, anything that looks wrong, and
//! Windows Defender's own recent finds. Everything here only reads. A suggestion (close
//! a heavy app, turn off one startup item) is applied only after a spoken yes.

use std::collections::{HashMap, HashSet};

const HEAVY_BYTES: u64 = 700 * 1024 * 1024;
const PROTECTED_PROCESSES: &[&str] = &[
    "system", "registry", "csrss", "lsass", "smss", "wininit", "services", "svchost", "explorer", "dwm", "babysitter",
    "ollama", "audiodg", "securityhealthservice", "securityhealthsystray", "msmpeng", "winlogon", "fontdrvhost", "sihost",
    "ctfmon", "searchhost", "startmenuexperiencehost", "textinputhost", "runtimebroker", "dllhost", "conhost", "idle",
];
const PROTECTED_STARTUP: &[&str] = &["babysitter", "securityhealth", "windowsdefender", "window security", "riot vanguard", "easyanticheat"];
const SYSTEM_NAMES: &[&str] = &[
    "svchost", "lsass", "csrss", "winlogon", "services", "smss", "wininit", "dwm", "taskhostw", "conhost", "rundll32",
    "spoolsv", "explorer", "ctfmon", "sihost", "fontdrvhost", "dllhost", "runtimebroker", "searchindexer", "taskmgr",
    "regsvr32", "lsaiso",
];
const NOT_AN_APP_EXTRA: &[&str] = &[
    "system", "idle", "system idle process", "registry", "memory compression", "memcompression", "secure system", "msmpeng",
    "audiodg", "searchhost", "startmenuexperiencehost", "textinputhost", "shellexperiencehost", "applicationframehost",
    "securityhealthservice", "nissrv", "wmiprvse", "msedgewebview2", "widgets", "phoneexperiencehost", "lockapp",
];
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub kind: String,
    pub speech: String,
    pub name: String,
    pub pid: u32,
    pub command: String,
}

#[derive(Clone, Debug)]
pub struct ScanResult {
    pub suggestions: Vec<Suggestion>,
    pub left_games: bool,
    pub summary: String,
    pub memory_line: String,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub pid: u32,
    pub rss: u64,
    pub cpu: f64,
    pub exe: String,
}

#[derive(Clone, Debug)]
pub struct AppUse {
    pub name: String,
    pub rss: u64,
    pub cpu: f64,
    pub count: usize,
}

#[derive(Clone, Debug)]
pub struct Flag {
    pub name: String,
    pub place: String,
    pub reason: String,
}

fn stem(name: &str) -> String {
    let b = name.trim().to_lowercase();
    b.strip_suffix(".exe").map(str::to_string).unwrap_or(b)
}

fn plain_name(name: &str) -> bool {
    let t = name.trim();
    !t.is_empty() && t.chars().count() <= 120 && !t.contains(['\\', '/', ':', '"'])
}

fn protected_process(name: &str) -> bool {
    PROTECTED_PROCESSES.contains(&stem(name).as_str())
}

fn protected_startup(name: &str) -> bool {
    PROTECTED_STARTUP.contains(&stem(name).as_str())
}

/// Python's f"{x:.1f}" and round(): halves to even.
fn f1(x: f64) -> String {
    format!("{:.1}", x)
}

pub fn memory_sentence(used: u64, total: u64) -> String {
    if total == 0 {
        return String::new();
    }
    let percent = crate::weather::py_round(100.0 * used as f64 / total as f64);
    let gb = 1024f64.powi(3);
    format!("Memory is using {} of {} GB, {percent} percent.", f1(used as f64 / gb), f1(total as f64 / gb))
}

pub fn host_memory() -> (u64, u64) {
    let mut s = sysinfo::System::new();
    s.refresh_memory();
    (s.used_memory(), s.total_memory())
}

/// BabySitter's own process, and the launcher above it.
pub fn own_pids() -> HashSet<u32> {
    let me = std::process::id();
    let mut mine = HashSet::from([me]);
    if let Some(parent) = crate::procs::list(false).into_iter().find(|p| p.pid == me).and_then(|p| p.parent) {
        mine.insert(parent);
    }
    mine
}

/// At most two heavy apps and one startup item. Games are only left alone.
pub fn scan(processes: &[(String, u64, u32)], startups: &[(String, String)], games: &[String], memory: (u64, u64), mine: &HashSet<u32>) -> ScanResult {
    let game_stems: HashSet<String> = games.iter().map(|g| stem(g)).collect();
    let mut suggestions = Vec::new();
    let mut left_games = false;
    let mut ranked = processes.to_vec();
    ranked.sort_by(|a, b| b.1.cmp(&a.1)); // stable, like Python's sorted(reverse=True)
    let mut heaviest: Option<(String, u64)> = None;
    let mut closes = 0;
    for (name, rss, pid) in &ranked {
        if mine.contains(pid) || !plain_name(name) || protected_process(name) {
            continue;
        }
        if game_stems.contains(&stem(name)) {
            left_games = true;
            continue;
        }
        if heaviest.is_none() {
            heaviest = Some((name.clone(), *rss));
        }
        if closes >= 2 || *rss < HEAVY_BYTES {
            continue;
        }
        let gb = *rss as f64 / 1024f64.powi(3);
        suggestions.push(Suggestion { kind: "close_app".into(), speech: format!("{name} is using {} GB. Close it?", f1(gb)), name: name.clone(), pid: *pid, command: String::new() });
        closes += 1;
    }
    for (name, command) in startups.iter().take(8) {
        if !plain_name(name) || protected_startup(name) {
            continue;
        }
        suggestions.push(Suggestion { kind: "startup".into(), speech: format!("{name} starts with Windows. Turn that off?"), name: name.clone(), pid: 0, command: command.clone() });
        break;
    }
    let mut summary = String::new();
    if let Some((n, r)) = heaviest.filter(|h| closes == 0 && h.1 >= 50 * 1024 * 1024) {
        summary = format!("{n} is the heaviest I can see, at {} GB. I would not close it from here.", f1(r as f64 / 1024f64.powi(3)));
    }
    suggestions.truncate(3);
    ScanResult { suggestions, left_games, summary, memory_line: memory_sentence(memory.0, memory.1) }
}

/// The heaviest apps by memory. Chrome's thirty processes count as one Chrome.
pub fn top_apps(rows: &[Row], n: usize, skip: &HashSet<u32>) -> Vec<AppUse> {
    let mut order: Vec<String> = Vec::new();
    let mut grouped: HashMap<String, (String, u64, f64, usize)> = HashMap::new();
    for r in rows {
        let s = stem(&r.name);
        if s.is_empty() || SYSTEM_NAMES.contains(&s.as_str()) || NOT_AN_APP_EXTRA.contains(&s.as_str()) || skip.contains(&r.pid) {
            continue;
        }
        let e = grouped.entry(s.clone()).or_insert_with(|| {
            order.push(s.clone());
            let shown = if r.name.to_lowercase().ends_with(".exe") { r.name[..r.name.len() - 4].to_string() } else { r.name.clone() };
            (shown, 0, 0.0, 0)
        });
        e.1 += r.rss;
        e.2 += r.cpu.max(0.0);
        e.3 += 1;
    }
    let mut apps: Vec<AppUse> = order.iter().map(|s| {
        let g = &grouped[s];
        AppUse { name: g.0.clone(), rss: g.1, cpu: g.2, count: g.3 }
    }).collect();
    // sort(key=(rss, cpu), reverse=True) is stable: ties keep their first-seen order.
    apps.sort_by(|a, b| b.rss.cmp(&a.rss).then(b.cpu.total_cmp(&a.cpu)));
    apps.truncate(n);
    apps
}

fn one_edit(a: &str, b: &str) -> bool {
    if a == b || a.chars().count() != b.chars().count() {
        return false;
    }
    let (ac, bc): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let differ: Vec<usize> = (0..ac.len()).filter(|i| ac[*i] != bc[*i]).collect();
    match differ.as_slice() {
        [_] => true,
        [i, j] if *j == i + 1 => ac[*i] == bc[*j] && ac[*j] == bc[*i],
        _ => false,
    }
}

fn near_miss(s: &str) -> Option<&'static str> {
    if SYSTEM_NAMES.contains(&s) || s.chars().count() < 6 {
        return None;
    }
    let swapped: String = s.chars().map(|c| match c { '0' => 'o', '1' => 'l', '3' => 'e', '5' => 's', c => c }).collect();
    // Python iterates a set here; with one match possible per name the order rarely matters.
    SYSTEM_NAMES.iter().copied().find(|real| real.len() >= 6 && (swapped == *real || one_edit(s, real)))
}

fn risky_place(path: &str, temp: &str) -> Option<&'static str> {
    let lowered = path.replace('/', "\\").to_lowercase();
    if lowered.is_empty() {
        return None;
    }
    let temp = temp.replace('/', "\\").to_lowercase();
    let temp = temp.trim_end_matches('\\');
    if (!temp.is_empty() && lowered.starts_with(&format!("{temp}\\"))) || lowered.contains("\\appdata\\local\\temp\\") {
        return Some("your Temp folder");
    }
    if lowered.contains("\\$recycle.bin\\") {
        return Some("the Recycle Bin");
    }
    if lowered.contains("\\downloads\\") {
        return Some("your Downloads folder");
    }
    if lowered.starts_with("c:\\users\\public\\") {
        return Some("the Public user folder");
    }
    None
}

fn dirname(path: &str) -> String {
    let p = path.replace('/', "\\");
    match p.rfind('\\') {
        Some(0) => "\\".into(),
        Some(i) => {
            let head = &p[..i];
            // ntpath.dirname keeps "C:\" for a file at the root of a drive.
            if head.len() == 2 && head.ends_with(':') { format!("{head}\\") } else { head.to_string() }
        }
        None => match p.find(':') {
            Some(i) if i == 1 => p[..2].to_string(),
            _ => String::new(),
        },
    }
}

fn is_abs(path: &str) -> bool {
    let p = path.replace('/', "\\");
    let b = p.as_bytes();
    (b.len() >= 3 && b[1] == b':' && b[2] == b'\\') || p.starts_with("\\\\")
}

/// Plain reasons to look closer. One flag per program name and reason.
pub fn suspicious(rows: &[Row], startups: &[(String, String)], windir: &str, temp: &str, exists: &dyn Fn(&str) -> bool, skip: &HashSet<u32>) -> Vec<Flag> {
    let windir = windir.replace('/', "\\").to_lowercase();
    let windir = windir.trim_end_matches('\\').to_string();
    let allowed = [windir.clone(), format!("{windir}\\system32"), format!("{windir}\\syswow64"), format!("{windir}\\systemapps")];
    let mut flags: Vec<Flag> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut add = |name: &str, place: &str, reason: String| {
        if seen.insert(format!("{}|{reason}", stem(name))) {
            flags.push(Flag { name: name.into(), place: place.into(), reason });
        }
    };
    for r in rows {
        if skip.contains(&r.pid) || r.name.is_empty() {
            continue;
        }
        let s = stem(&r.name);
        let folder = dirname(&r.exe).trim_end_matches('\\').to_lowercase();
        if SYSTEM_NAMES.contains(&s.as_str()) && !r.exe.is_empty() && !allowed.contains(&folder) {
            add(&r.name, &r.exe, format!("It has the name of a Windows program, but it runs from {}, not from Windows' own folder.", dirname(&r.exe)));
            continue;
        }
        if let Some(real) = near_miss(&s) {
            add(&r.name, if r.exe.is_empty() { "unknown place" } else { &r.exe }, format!("Its name is one letter off Windows' {real}.exe."));
            continue;
        }
        if let Some(place) = risky_place(&r.exe, temp) {
            add(&r.name, &r.exe, format!("It runs from {place}. Installers do that while they run; anything else there is worth a look."));
            continue;
        }
        if is_abs(&r.exe) && !exists(&r.exe) {
            add(&r.name, &r.exe, "Its file was deleted while it kept running.".into());
        }
    }
    static HIDDEN: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| {
        regex::Regex::new(r"powershell[^\n]*(-enc\b|-encodedcommand|-e\s+[a-z0-9+/=]{20,}|-w(indowstyle)?\s+hidden)").unwrap()
    });
    static SCRIPT: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"\b(wscript|cscript|mshta)(\.exe)?\b[^\n]*\\appdata\\").unwrap());
    for (name, command) in startups {
        let lowered = command.to_lowercase();
        let first = if lowered.starts_with('"') {
            lowered.trim_matches('"').split('"').next().unwrap_or("").to_string()
        } else {
            lowered.split(' ').next().unwrap_or("").to_string()
        };
        let place = risky_place(&first, temp);
        let shown: String = command.chars().take(160).collect();
        if HIDDEN.is_match(&lowered) {
            add(name, &shown, "It starts with Windows and runs hidden or encoded PowerShell.".into());
        } else if SCRIPT.is_match(&lowered) {
            add(name, &shown, "It starts with Windows and runs a script from your AppData folder.".into());
        } else if let Some(p) = place {
            add(name, &shown, format!("It starts with Windows from {p}."));
        }
    }
    flags
}

fn size(rss: u64) -> String {
    let gb = rss as f64 / 1024f64.powi(3);
    if gb >= 1.0 {
        format!("{} GB", f1(gb))
    } else {
        format!("{} MB", crate::fmt::thousands(crate::weather::py_round(rss as f64 / 1024f64.powi(2))))
    }
}

/// What is said. The details go on the screen.
pub fn report_speech(apps: &[AppUse], flags: &[Flag], threats: Option<&[String]>) -> String {
    let mut parts = Vec::new();
    if !apps.is_empty() {
        let listed: Vec<String> = apps.iter().map(|a| format!("{} at {}", a.name, size(a.rss))).collect();
        let joined = if listed.len() > 1 { format!("{}, and {}", listed[..listed.len() - 1].join(", "), listed[listed.len() - 1]) } else { listed[0].clone() };
        parts.push(format!("Your top apps by memory are {joined}."));
    }
    if let Some(t) = threats.filter(|t| !t.is_empty()) {
        let active = t.iter().filter(|l| l.contains("still active")).count();
        parts.push(if active > 0 {
            format!("Windows Defender has {active} active threat{}. Open Windows Security now.", if active > 1 { "s" } else { "" })
        } else {
            "Windows Defender found something recently and has handled it.".into()
        });
    }
    if !flags.is_empty() {
        let n = flags.len();
        let names: Vec<&str> = flags.iter().take(3).map(|f| f.name.as_str()).collect();
        parts.push(format!(
            "{n} thing{} look{} suspicious: {}. The reasons are on the Health page. I didn't touch them.",
            if n > 1 { "s" } else { "" },
            if n > 1 { "" } else { "s" },
            names.join(", ")
        ));
    } else if threats.is_some_and(|t| t.is_empty()) {
        parts.push("Nothing looks suspicious, and Defender has no recent detections.".into());
    } else {
        parts.push("Nothing looks suspicious.".into());
    }
    parts.join(" ")
}

pub fn report_detail(apps: &[AppUse], flags: &[Flag], threats: Option<&[String]>) -> String {
    let mut lines = vec!["Top apps by memory:".to_string()];
    for (i, a) in apps.iter().enumerate() {
        let many = if a.count > 1 { format!(", {} processes", a.count) } else { String::new() };
        lines.push(format!("{}. {} — {}, {:.0}% processor{many}", i + 1, a.name, size(a.rss), a.cpu));
    }
    lines.push(String::new());
    if flags.is_empty() {
        lines.push("Nothing looks suspicious.".into());
    } else {
        lines.push("Worth a closer look (nothing was changed):".into());
        for f in flags {
            lines.push(format!("• {} — {}", f.name, f.reason));
            lines.push(format!("  {}", f.place));
        }
    }
    lines.push(String::new());
    match threats {
        None => lines.push("Windows Defender's history could not be read from this account.".into()),
        Some(t) if !t.is_empty() => {
            lines.push("Windows Defender recently found:".into());
            lines.extend(t.iter().map(|l| format!("• {l}")));
        }
        Some(_) => lines.push("Windows Defender has no recent detections.".into()),
    }
    lines.push(String::new());
    lines.push("These are warning signs, not a virus scan. Read only. Nothing left this PC.".into());
    lines.join("\n")
}

// ---- reading this PC -----------------------------------------------------------

/// Every process with its memory and file, and the processor share over one second.
pub fn collect_rows() -> Vec<Row> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut s = System::new();
    let kind = ProcessRefreshKind::nothing().with_memory().with_cpu().with_exe(UpdateKind::OnlyIfNotSet);
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    std::thread::sleep(std::time::Duration::from_secs(1));
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
    s.processes()
        .iter()
        .map(|(pid, p)| Row {
            name: p.name().to_string_lossy().into_owned(),
            pid: pid.as_u32(),
            rss: p.memory(),
            cpu: p.cpu_usage() as f64 / cores,
            exe: p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default(),
        })
        .collect()
}

/// The current user's Run key: (name, command).
pub fn collect_startups() -> Vec<(String, String)> {
    let mut rows = Vec::new();
    #[cfg(windows)]
    unsafe {
        use windows::core::{PCWSTR, PWSTR};
        use windows::Win32::System::Registry::*;
        let sub: Vec<u16> = RUN_KEY.encode_utf16().chain([0]).collect();
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut key).is_err() {
            return rows;
        }
        let mut index = 0;
        loop {
            let mut name = vec![0u16; 512];
            let mut name_len = name.len() as u32;
            let mut data = vec![0u8; 8192];
            let mut data_len = data.len() as u32;
            let mut kind = 0u32;
            let r = RegEnumValueW(key, index, PWSTR(name.as_mut_ptr()), &mut name_len, None, Some(&mut kind), Some(data.as_mut_ptr()), Some(&mut data_len));
            // One entry too long for the buffer is skipped; it used to end the list, hiding every item after it.
            if r == windows::Win32::Foundation::ERROR_MORE_DATA {
                index += 1;
                continue;
            }
            if r.is_err() {
                break;
            }
            let n = String::from_utf16_lossy(&name[..name_len as usize]);
            let units: Vec<u16> = data[..data_len as usize].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            let v = String::from_utf16_lossy(&units).trim_end_matches('\0').to_string();
            rows.push((n, v));
            index += 1;
        }
        let _ = RegCloseKey(key);
    }
    rows
}

const DEFENDER_SCRIPT: &str = "$ErrorActionPreference='Stop'; Get-MpThreat | Select-Object -First 5 ThreatName, IsActive, @{n='Paths';e={($_.Resources | Select-Object -First 2) -join '; '}} | ConvertTo-Json -Compress";

/// Windows Defender's own recent finds, as short lines. None when it cannot be read.
pub fn defender_threats() -> Option<Vec<String>> {
    let out = crate::platform::run_hidden(&["powershell", "-NoProfile", "-NonInteractive", "-Command", DEFENDER_SCRIPT], std::time::Duration::from_secs(20)).ok()?;
    if out.code != 0 {
        return None;
    }
    let text = out.stdout.trim();
    if text.is_empty() {
        return Some(vec![]);
    }
    let data: serde_json::Value = serde_json::from_str(text).ok()?;
    let items = match data {
        serde_json::Value::Array(a) => a,
        other => vec![other],
    };
    Some(
        items
            .iter()
            .filter(|i| i.is_object())
            .map(|i| {
                let name = i["ThreatName"].as_str().filter(|s| !s.is_empty()).unwrap_or("Unknown threat");
                let state = if i["IsActive"].as_bool().unwrap_or(false) { "still active" } else { "handled" };
                let place: String = i["Paths"].as_str().unwrap_or("").chars().take(140).collect();
                if place.is_empty() { format!("{name}, {state}") } else { format!("{name}, {state}, at {place}") }
            })
            .collect(),
    )
}

/// Programs running from a folder where game stores install games.
pub fn running_game_names() -> Vec<String> {
    crate::procs::list(true).into_iter().filter(|p| !p.exe.is_empty() && crate::games::looks_like_game_path(&p.exe)).map(|p| p.name).collect()
}

// ---- changes, after a yes ----------------------------------------------------------

/// Close every process with this name (re-checked now), never BabySitter itself.
pub fn close_named(name: &str) -> String {
    if protected_process(name) || !plain_name(name) {
        return "I left it running. That one stays.".into();
    }
    let want = stem(name);
    let mine = own_pids();
    let found: Vec<u32> = crate::procs::list(false).into_iter().filter(|p| stem(&p.name) == want && !mine.contains(&p.pid)).map(|p| p.pid).collect();
    if found.is_empty() {
        return "It already closed, or it changed. I did not touch it.".into();
    }
    let closed = if crate::paths::opening_blocked() {
        crate::logsetup::info(format!("Test run: {name} was not closed."));
        found.len()
    } else {
        found.iter().filter(|pid| crate::procs::terminate(**pid)).count()
    };
    match closed {
        0 => "I could not close it. Nothing else was changed.".into(),
        1 => format!("Closed {name}."),
        n => format!("Closed {n} {name} processes."),
    }
}

#[cfg(windows)]
fn run_key(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<windows::Win32::System::Registry::HKEY> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::*;
    let sub: Vec<u16> = RUN_KEY.encode_utf16().chain([0]).collect();
    let mut key = HKEY::default();
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, access, &mut key).ok().ok()? };
    Some(key)
}

/// Turn one startup item off (the current user's Run key only). Returns the speech and
/// the old command for undo. A test run changes nothing.
pub fn apply_startup(s: &Suggestion) -> (String, Option<String>) {
    if s.kind != "startup" || protected_startup(&s.name) || !plain_name(&s.name) {
        return ("I left it. That one stays on.".into(), None);
    }
    let previous = collect_startups().into_iter().find(|(n, _)| *n == s.name).map(|(_, c)| c);
    let Some(previous) = previous else {
        return ("I could not change that startup item. Nothing else was touched.".into(), None);
    };
    if crate::paths::opening_blocked() {
        crate::logsetup::info(format!("Test run: the startup item {} was not changed.", s.name));
    } else {
        #[cfg(windows)]
        unsafe {
            use windows::core::PCWSTR;
            use windows::Win32::System::Registry::*;
            let Some(key) = run_key(KEY_SET_VALUE) else {
                return ("I could not change that startup item. Nothing else was touched.".into(), None);
            };
            let name: Vec<u16> = s.name.encode_utf16().chain([0]).collect();
            let r = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
            let _ = RegCloseKey(key);
            if r.is_err() {
                return ("I could not change that startup item. Nothing else was touched.".into(), None);
            }
        }
    }
    (format!("Turned {} off at startup. Say undo to put it back.", s.name), Some(previous))
}

/// Undo: the startup item goes back exactly as it was.
pub fn restore_startup(name: &str, command: &str) -> bool {
    if crate::paths::opening_blocked() {
        return true;
    }
    #[cfg(windows)]
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::*;
        let Some(key) = run_key(KEY_SET_VALUE) else { return false };
        let n: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let v: Vec<u16> = command.encode_utf16().chain([0]).collect();
        let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
        let ok = RegSetValueExW(key, PCWSTR(n.as_ptr()), 0, REG_SZ, Some(bytes)).is_ok();
        let _ = RegCloseKey(key);
        return ok;
    }
    #[allow(unreachable_code)]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_python() {
        let c: serde_json::Value = serde_json::from_str(include_str!("../testdata/pcscan_cases.json")).unwrap();
        let rows: Vec<Row> = c["rows"].as_array().unwrap().iter().map(|r| Row {
            name: r[0].as_str().unwrap().into(), pid: r[1].as_u64().unwrap() as u32, rss: r[2].as_u64().unwrap(), cpu: r[3].as_f64().unwrap(), exe: r[4].as_str().unwrap().into(),
        }).collect();
        let startups: Vec<(String, String)> = c["startups"].as_array().unwrap().iter().map(|s| (s[0].as_str().unwrap().into(), s[1].as_str().unwrap().into())).collect();
        let none = HashSet::from([4242u32]);
        let procs: Vec<(String, u64, u32)> = rows.iter().map(|r| (r.name.clone(), r.rss, r.pid)).collect();
        let result = scan(&procs, &startups, &["eldenring.exe".to_string()], (6 * 1024u64.pow(3), 16 * 1024u64.pow(3)), &none);
        let speeches: Vec<String> = result.suggestions.iter().map(|s| s.speech.clone()).collect();
        assert_eq!(serde_json::json!(speeches), c["scan"]["speeches"]);
        assert_eq!(result.left_games, c["scan"]["left_games"].as_bool().unwrap());
        assert_eq!(result.summary, c["scan"]["summary"].as_str().unwrap());
        assert_eq!(result.memory_line, c["scan"]["memory_line"].as_str().unwrap());
        let apps = top_apps(&rows, 5, &none);
        let exists = |p: &str| !p.contains("gone");
        let flags = suspicious(&rows, &startups, r"C:\Windows", r"C:\Users\X\AppData\Local\Temp", &exists, &none);
        let threats = vec!["Trojan:Win32/Test, handled".to_string()];
        assert_eq!(report_speech(&apps, &flags, Some(&threats)), c["speech"].as_str().unwrap());
        assert_eq!(report_detail(&apps, &flags, Some(&threats)), c["detail"].as_str().unwrap());
        assert_eq!(report_detail(&apps, &[], None), c["detail_none"].as_str().unwrap());
        assert_eq!(report_speech(&apps[..1], &[], Some(&[])), c["speech_clean"].as_str().unwrap());
    }
}
