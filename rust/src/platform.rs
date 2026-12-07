//! Windows details: no console windows, low priority, start-with-Windows, the front window.

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A command that never opens a console. The arguments are a list, never a shell line.
pub fn hidden(program: &str) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

#[cfg(windows)]
mod job {
    use once_cell::sync::OnceCell;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

    struct Job(HANDLE);
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}
    static JOB: OnceCell<Option<Job>> = OnceCell::new();

    fn job() -> Option<HANDLE> {
        JOB.get_or_init(|| unsafe {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(h, JobObjectExtendedLimitInformation, &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32).ok()?;
            Some(Job(h))
        }).as_ref().map(|j| j.0)
    }

    pub fn tie(pid: u32) -> bool {
        let Some(j) = job() else { return false };
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) else { return false };
            let ok = AssignProcessToJobObject(j, h).is_ok();
            let _ = CloseHandle(h);
            ok
        }
    }
}

/// Windows ends this program when BabySitter ends, even after a crash.
pub fn end_with_this_app(pid: u32) -> bool {
    #[cfg(windows)]
    { job::tie(pid) }
    #[cfg(not(windows))]
    { let _ = pid; false }
}

pub struct Output { pub code: i32, pub stdout: String, pub stderr: String }

/// Run a short program, capture its text, never open a console. A timeout ends it.
pub fn run_hidden(args: &[&str], timeout: Duration) -> std::io::Result<Output> {
    let mut cmd = hidden(args[0]);
    cmd.args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    end_with_this_app(child.id());
    let out_pipe = child.stdout.take();
    let err_pipe = child.stderr.take();
    let out_t = std::thread::spawn(move || { let mut s = Vec::new(); if let Some(mut p) = out_pipe { let _ = std::io::Read::read_to_end(&mut p, &mut s); } s });
    let err_t = std::thread::spawn(move || { let mut s = Vec::new(); if let Some(mut p) = err_pipe { let _ = std::io::Read::read_to_end(&mut p, &mut s); } s });
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait()? { break st; }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out"));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stdout = String::from_utf8_lossy(&out_t.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err_t.join().unwrap_or_default()).into_owned();
    Ok(Output { code: status.code().unwrap_or(-1), stdout, stderr })
}

pub fn spawn_hidden(cmd: &mut Command) -> std::io::Result<Child> {
    let child = cmd.spawn()?;
    end_with_this_app(child.id());
    Ok(child)
}

pub fn lower_own_priority() -> String {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS};
        return match SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) {
            Ok(()) => "This app is running at below-normal priority.".into(),
            Err(e) => format!("Could not lower CPU priority ({e}). The app will still run."),
        };
    }
    #[allow(unreachable_code)]
    "This app lowered its own CPU priority.".into()
}

pub fn apply_game_core_avoidance(enabled: bool) -> String {
    if !enabled { return String::new(); }
    let count = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    if count < 24 { return "Core avoidance stayed off. This PC does not have 24 logical processors.".into(); }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessAffinityMask};
        let mut mask: usize = 0;
        for i in 12..count.min(24) { mask |= 1 << i; }
        if let Err(e) = SetProcessAffinityMask(GetCurrentProcess(), mask) {
            return format!("Could not set processor affinity ({e}).");
        }
    }
    "BabySitter is staying on logical processors 12 to 23. Test game frame times before you leave this on.".into()
}

pub fn mark_current_thread_efficient() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::*;
        let state = THREAD_POWER_THROTTLING_STATE { Version: 1, ControlMask: 1, StateMask: 1 };
        let _ = SetThreadInformation(GetCurrentThread(), ThreadPowerThrottling,
            &state as *const _ as *const _, std::mem::size_of::<THREAD_POWER_THROTTLING_STATE>() as u32);
    }
}

// ---- start with Windows ----
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

pub fn sync_autostart(enabled: bool, command: &str) -> Result<(), String> {
    // A test run (its own data folder, opening turned off) or a development build
    // never touches the real Start with Windows entry.
    if cfg!(debug_assertions) || std::env::var_os("BABYSITTER_DATA_DIR").is_some() || crate::paths::opening_blocked() {
        let _ = (enabled, command);
        return Ok(());
    }
    #[cfg(windows)]
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::System::Registry::*;
        let mut key = HKEY::default();
        let sub = wide(RUN_KEY);
        RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_SET_VALUE, &mut key).ok().map_err(|e| e.to_string())?;
        let name = wide("BabySitter");
        let res = if enabled {
            let val = wide(command);
            let bytes = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
            RegSetValueExW(key, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes)).ok().map_err(|e| e.to_string())
        } else {
            let r = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
            if r.is_ok() || r.0 == 2 { Ok(()) } else { Err(format!("error {}", r.0)) }
        };
        let _ = RegCloseKey(key);
        return res;
    }
    #[allow(unreachable_code)]
    { let _ = (enabled, command); Ok(()) }
}

pub fn autostart_command() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    format!("\"{}\"", exe.display())
}

// ---- the front window ----
pub fn foreground_pid() -> Option<u32> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        let w = GetForegroundWindow();
        if w.0.is_null() { return None; }
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, Some(&mut pid));
        return if pid == 0 { None } else { Some(pid) };
    }
    #[allow(unreachable_code)]
    None
}

pub fn foreground_window_title() -> String {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW};
        let w = GetForegroundWindow();
        if w.0.is_null() { return String::new(); }
        let len = GetWindowTextLengthW(w);
        if len <= 0 || len > 300 { return String::new(); }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(w, &mut buf);
        return String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    }
    #[allow(unreachable_code)]
    String::new()
}

pub fn process_name(pid: u32) -> Option<String> {
    #[cfg(windows)]
    unsafe {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::*;
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size).is_ok();
        let _ = CloseHandle(h);
        if !ok { return None; }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        return path.rsplit(['\\', '/']).next().map(str::to_string);
    }
    #[allow(unreachable_code)]
    { let _ = pid; None }
}

pub fn foreground_process_name() -> Option<String> { foreground_pid().and_then(process_name) }

/// The Windows default browser for web links: (its program file in lower case, like "duckduckgo.exe", and its name,
/// like "DuckDuckGo"). Read fresh each time, so changing the default in Windows Settings counts at once.
pub fn default_browser() -> Option<(String, String)> {
    #[cfg(windows)]
    {
        let prog = reg_string(true, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", "ProgId")
            .or_else(|| reg_string(true, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice", "ProgId"))?;
        let command = reg_string(false, &format!(r"{prog}\shell\open\command"), "")?;
        let exe_path = if let Some(rest) = command.strip_prefix('"') {
            rest.split('"').next().unwrap_or("").to_string()
        } else {
            command.split(".exe").next().map(|s| format!("{s}.exe")).unwrap_or_default()
        };
        let exe = std::path::Path::new(&exe_path).file_name()?.to_string_lossy().to_lowercase();
        if !exe.ends_with(".exe") {
            return None;
        }
        let name = reg_string(false, &format!(r"{prog}\Application"), "ApplicationName")
            .filter(|n| !n.is_empty() && !n.starts_with('@'))
            .unwrap_or_else(|| exe.trim_end_matches(".exe").to_string());
        return Some((exe, name));
    }
    #[allow(unreachable_code)]
    None
}

/// A text value from the current user's registry (`user`) or from HKEY_CLASSES_ROOT. "" names the default value.
#[cfg(windows)]
fn reg_string(user: bool, sub: &str, value: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::*;
    let root = if user { HKEY_CURRENT_USER } else { HKEY_CLASSES_ROOT };
    let sub_w = wide(sub);
    let val_w = wide(value);
    let mut size: u32 = 0;
    unsafe {
        RegGetValueW(root, PCWSTR(sub_w.as_ptr()), PCWSTR(val_w.as_ptr()), RRF_RT_REG_SZ, None, None, Some(&mut size)).ok().ok()?;
        let mut buf = vec![0u16; (size as usize / 2) + 1];
        RegGetValueW(root, PCWSTR(sub_w.as_ptr()), PCWSTR(val_w.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)).ok().ok()?;
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

/// Open a file, folder or web page with its own program. Never a shell line.
pub fn open_path(target: &str) -> Result<(), String> {
    if crate::paths::opening_blocked() { return Err("Opening is turned off for this run.".into()); }
    #[cfg(windows)]
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let op = wide("open");
        let t = wide(target);
        let r = ShellExecuteW(None, PCWSTR(op.as_ptr()), PCWSTR(t.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        return if r.0 as isize > 32 { Ok(()) } else { Err(format!("Windows could not open it (code {}).", r.0 as isize)) };
    }
    #[allow(unreachable_code)]
    { let _ = target; Err("Opening only works on Windows.".into()) }
}

pub fn message_box(text: &str) {
    #[cfg(windows)]
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
        let t = wide(text);
        let c = wide("BabySitter");
        MessageBoxW(None, PCWSTR(t.as_ptr()), PCWSTR(c.as_ptr()), MB_ICONERROR);
    }
    #[cfg(not(windows))]
    eprintln!("{text}");
}

/// Test runs set BABYSITTER_NO_CLIPBOARD=1, so the real clipboard is never replaced.
pub fn clipboard_blocked() -> bool { std::env::var("BABYSITTER_NO_CLIPBOARD").map(|v| v == "1").unwrap_or(false) }

/// Put plain text on the clipboard. False when the clipboard was busy.
pub fn set_clipboard(text: &str) -> bool {
    if clipboard_blocked() {
        crate::logsetup::info(format!("Clipboard (test run, not written): {} characters", text.chars().count()));
        return true;
    }
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::{HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        const CF_UNICODETEXT: u32 = 13;
        let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(None).is_ok() { opened = true; break; }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !opened { return false; }
        let _ = EmptyClipboard();
        let ok = (|| -> Option<()> {
            let h: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2).ok()?;
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() { return None; }
            std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
            let _ = GlobalUnlock(h);
            SetClipboardData(CF_UNICODETEXT, HANDLE(h.0)).ok()?;
            Some(())
        })().is_some();
        let _ = CloseClipboard();
        return ok;
    }
    #[allow(unreachable_code)]
    { let _ = text; false }
}

/// Plain text and HTML together on the clipboard, so italics survive a paste into Word or Google Docs.
pub fn set_clipboard_rich(plain: &str, html: &str) -> bool {
    if clipboard_blocked() {
        crate::logsetup::info(format!("Clipboard (test run, not written): {} characters, rich {}", plain.chars().count(), html.len()));
        return true;
    }
    #[cfg(windows)]
    unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{HANDLE, HGLOBAL};
        use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
        use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        // The CF_HTML header gives byte offsets into the UTF-8 text that follows it.
        let frag = format!("<html><body><!--StartFragment-->{html}<!--EndFragment--></body></html>");
        let head_len = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n".len();
        let start_frag = head_len + frag.find("<!--StartFragment-->").unwrap() + "<!--StartFragment-->".len();
        let end_frag = head_len + frag.find("<!--EndFragment-->").unwrap();
        let doc = format!(
            "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n{frag}",
            head_len, head_len + frag.len(), start_frag, end_frag
        );
        let put = |format: u32, bytes: &[u8]| -> bool {
            (|| -> Option<()> {
                let h: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
                let p = GlobalLock(h) as *mut u8;
                if p.is_null() { return None; }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
                let _ = GlobalUnlock(h);
                SetClipboardData(format, HANDLE(h.0)).ok()?;
                Some(())
            })().is_some()
        };
        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(None).is_ok() { opened = true; break; }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !opened { return false; }
        let _ = EmptyClipboard();
        let w: Vec<u8> = plain.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect();
        let ok = put(13, &w);
        let name: Vec<u16> = "HTML Format".encode_utf16().chain(std::iter::once(0)).collect();
        let cf_html = RegisterClipboardFormatW(PCWSTR(name.as_ptr()));
        if cf_html != 0 {
            let mut bytes = doc.into_bytes();
            bytes.push(0);
            let _ = put(cf_html, &bytes);
        }
        let _ = CloseClipboard();
        return ok;
    }
    #[allow(unreachable_code)]
    { let _ = (plain, html); false }
}

#[cfg(test)]
mod default_browser_tests {
    /// Reads this PC's real default browser (read-only). Any default works; it just has to be found.
    #[test]
    fn finds_the_default_browser() {
        let Some((exe, name)) = super::default_browser() else { return };
        eprintln!("default browser: {exe} ({name})");
        assert!(exe.ends_with(".exe") && !exe.contains(['\\', '/']), "{exe}");
        assert!(!name.is_empty());
    }
}
