//! Running programs: names, ids, paths, and stopping a program with the ones it started.

use parking_lot::Mutex;
use once_cell::sync::Lazy;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

static SYS: Lazy<Mutex<System>> = Lazy::new(|| Mutex::new(System::new()));

fn refresh(with_exe: bool) -> parking_lot::MutexGuard<'static, System> {
    let mut s = SYS.lock();
    let kind = if with_exe { ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet) } else { ProcessRefreshKind::nothing() };
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    s
}

#[derive(Clone, Debug)]
pub struct ProcInfo { pub pid: u32, pub name: String, pub exe: String, pub parent: Option<u32>, pub memory: u64, pub started: u64 }

pub fn list(with_exe: bool) -> Vec<ProcInfo> {
    let s = refresh(with_exe);
    s.processes().iter().map(|(pid, p)| ProcInfo {
        pid: pid.as_u32(),
        name: p.name().to_string_lossy().into_owned(),
        exe: p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default(),
        parent: p.parent().map(|x| x.as_u32()),
        memory: p.memory(),
        started: p.start_time(),
    }).collect()
}

pub fn pids_where(f: impl Fn(&str) -> bool) -> Vec<u32> {
    list(false).into_iter().filter(|p| f(&p.name)).map(|p| p.pid).collect()
}

pub fn names_where(f: impl Fn(&str) -> bool) -> Vec<String> {
    list(false).into_iter().filter(|p| f(&p.name)).map(|p| p.name).collect()
}

/// Stop this program and every program it started. A parent kill alone can leave a model loaded.
pub fn terminate_tree(pid: u32) {
    let all = list(false);
    let mut victims = vec![pid];
    let mut i = 0;
    while i < victims.len() {
        let parent = victims[i];
        // Windows reuses process numbers, and a program keeps its parent's number after the parent
        // ends. A program started before this "parent" is not its child, so it is never stopped.
        let parent_started = all.iter().find(|p| p.pid == parent).map(|p| p.started).unwrap_or(0);
        for p in &all {
            let truly_child = parent_started == 0 || p.started == 0 || p.started >= parent_started;
            if p.parent == Some(parent) && truly_child && !victims.contains(&p.pid) { victims.push(p.pid); }
        }
        i += 1;
    }
    let s = refresh(false);
    for v in victims.iter().rev() {
        if let Some(p) = s.process(Pid::from_u32(*v)) { let _ = p.kill(); }
    }
    drop(s);
    // Wait up to 5 s for them to go.
    for _ in 0..50 {
        let s = refresh(false);
        if victims.iter().all(|v| s.process(Pid::from_u32(*v)).is_none()) { return; }
        drop(s);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Stop one program (like Task Manager's End task). True when Windows accepted it.
pub fn terminate(pid: u32) -> bool {
    let s = refresh(false);
    s.process(Pid::from_u32(pid)).map(|p| p.kill()).unwrap_or(false)
}
