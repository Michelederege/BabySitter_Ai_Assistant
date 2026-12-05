//! Reserves two global keys on Windows (emergency stop, turn on) with RegisterHotKey on a
//! thread of its own. No keyboard hook: Windows watches only those two combinations.

use parking_lot::Mutex;
use std::sync::mpsc::{channel, Sender};

pub enum Cmd { Apply(Vec<(i32, u32, u32)>, Sender<Vec<(i32, Result<(), String>)>>), Clear }

static TX: Mutex<Option<(Sender<Cmd>, u32)>> = Mutex::new(None);

#[cfg(windows)]
pub fn start(on_hotkey: impl Fn(i32) + Send + 'static) {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let (tx, rx) = channel::<Cmd>();
    let (ready_tx, ready_rx) = channel::<u32>();
    std::thread::Builder::new().name("hotkeys".into()).spawn(move || unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE); // make the queue
        let _ = ready_tx.send(GetCurrentThreadId());
        let mut ids: Vec<i32> = vec![];
        loop {
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 <= 0 { break; }
            if msg.message == WM_HOTKEY { on_hotkey(msg.wParam.0 as i32); continue; }
            if msg.message == WM_APP + 1 {
                while let Ok(cmd) = rx.try_recv() {
                    for id in ids.drain(..) { let _ = UnregisterHotKey(None, id); }
                    if let Cmd::Apply(list, reply) = cmd {
                        let mut out = vec![];
                        for (id, mods, vk) in list {
                            match RegisterHotKey(None, id, HOT_KEY_MODIFIERS(mods), vk) {
                                Ok(()) => { ids.push(id); out.push((id, Ok(()))); }
                                Err(e) => {
                                    let text = if e.code().0 as u32 == 0x80070581 { "Another program is already using that key combination.".to_string() } else { format!("Windows refused the key ({e}).") };
                                    out.push((id, Err(text)));
                                }
                            }
                        }
                        let _ = reply.send(out);
                    }
                }
            }
        }
    }).ok();
    if let Ok(tid) = ready_rx.recv() { *TX.lock() = Some((tx, tid)); }
}

#[cfg(windows)]
fn send(cmd: Cmd) -> bool {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
    let g = TX.lock();
    let Some((tx, tid)) = g.as_ref() else { return false };
    if tx.send(cmd).is_err() { return false; }
    unsafe { PostThreadMessageW(*tid, WM_APP + 1, WPARAM(0), LPARAM(0)).is_ok() }
}

#[cfg(not(windows))]
pub fn start(_f: impl Fn(i32) + Send + 'static) {}
#[cfg(not(windows))]
fn send(_c: Cmd) -> bool { false }

/// Register the emergency and turn-on keys. Returns sentences for any key that failed.
pub fn apply(emergency: &str, power_on: &str) -> Result<Vec<String>, String> {
    let a = crate::hotkeys::parse_hotkey(emergency)?;
    let b = crate::hotkeys::parse_hotkey(power_on)?;
    if a.2.to_lowercase() == b.2.to_lowercase() { return Err("The emergency key and the turn-on key must be different.".into()); }
    let (rtx, rrx) = channel();
    if !send(Cmd::Apply(vec![(crate::hotkeys::EMERGENCY_ID, a.0, a.1), (crate::hotkeys::POWER_ON_ID, b.0, b.1)], rtx)) {
        return Ok(vec!["Global keys are only available on Windows.".into()]);
    }
    let res = rrx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_default();
    Ok(res.into_iter().filter_map(|(id, r)| r.err().map(|e| format!("Could not reserve {}. {e}", if id == 1 { &a.2 } else { &b.2 }))).collect())
}

pub fn clear() { let _ = send(Cmd::Clear); }
