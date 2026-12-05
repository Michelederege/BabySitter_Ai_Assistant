//! Video memory from the NVIDIA driver (NVML, then nvidia-smi), and each program's share of
//! the card from Windows' own counters (the ones Task Manager shows).

use std::collections::HashMap;
use std::time::Duration;

#[derive(Clone, Debug, serde::Serialize)]
pub struct GpuInfo { pub used_mib: i64, pub total_mib: i64, pub ollama_mib: i64, pub index_note: String }

pub fn gpu_from_pairs(devices: &[(i64, i64)]) -> Result<GpuInfo, String> {
    let rows: Vec<_> = devices.iter().filter(|(_, t)| *t > 0).collect();
    let Some(best) = rows.iter().max_by_key(|r| r.1) else { return Err("The NVIDIA driver did not report video memory.".into()) };
    let note = if rows.len() > 1 { format!("{} GPUs found. Showing the largest.", rows.len()) } else { String::new() };
    Ok(GpuInfo { used_mib: best.0, total_mib: best.1, ollama_mib: 0, index_note: note })
}

pub fn parse_gpu_memory_csv(text: &str) -> Result<GpuInfo, String> {
    let mut rows = vec![];
    for line in text.lines() {
        let p: Vec<&str> = line.split(',').map(str::trim).collect();
        if p.len() < 2 { continue; }
        if let (Ok(u), Ok(t)) = (p[0].parse::<i64>(), p[1].parse::<i64>()) { rows.push((u, t)); }
    }
    if rows.is_empty() {
        return Err(if text.to_lowercase().contains("fail") { "The NVIDIA driver did not report video memory." } else { "nvidia-smi did not report video memory." }.into());
    }
    gpu_from_pairs(&rows)
}

pub fn parse_compute_apps_csv(text: &str) -> i64 {
    let mut total = 0;
    for line in text.lines() {
        let p: Vec<&str> = line.split(',').map(str::trim).collect();
        if p.len() < 3 { continue; }
        let name = p[1..p.len() - 1].join(",").to_lowercase();
        if let Ok(m) = p[p.len() - 1].parse::<i64>() { if name.contains("ollama") { total += m; } }
    }
    total
}

// ---- NVML ----
#[cfg(windows)]
mod nvml {
    use once_cell::sync::OnceCell;
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    #[repr(C)]
    #[derive(Default)]
    struct Memory { total: u64, free: u64, used: u64 }
    type Count = unsafe extern "C" fn(*mut u32) -> i32;
    type Handle = unsafe extern "C" fn(u32, *mut *mut std::ffi::c_void) -> i32;
    type MemInfo = unsafe extern "C" fn(*mut std::ffi::c_void, *mut Memory) -> i32;
    struct Api { count: Count, handle: Handle, mem: MemInfo }
    unsafe impl Send for Api {}
    unsafe impl Sync for Api {}
    static API: OnceCell<Option<Api>> = OnceCell::new();

    fn api() -> Option<&'static Api> {
        API.get_or_init(|| unsafe {
            let lib = LoadLibraryW(w!("nvml.dll")).ok()?;
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(GetProcAddress(lib, s!("nvmlInit_v2"))?);
            if init() != 0 { return None; }
            Some(Api {
                count: std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetCount_v2"))?),
                handle: std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetHandleByIndex_v2"))?),
                mem: std::mem::transmute(GetProcAddress(lib, s!("nvmlDeviceGetMemoryInfo"))?),
            })
        }).as_ref()
    }

    pub fn devices() -> Option<Vec<(i64, i64)>> {
        let a = api()?;
        unsafe {
            let mut n = 0u32;
            if (a.count)(&mut n) != 0 { return None; }
            let mut out = vec![];
            for i in 0..n {
                let mut h = std::ptr::null_mut();
                if (a.handle)(i, &mut h) != 0 { continue; }
                let mut m = Memory::default();
                if (a.mem)(h, &mut m) != 0 { continue; }
                out.push(((m.used / (1024 * 1024)) as i64, (m.total / (1024 * 1024)) as i64));
            }
            if out.is_empty() { None } else { Some(out) }
        }
    }
}

#[cfg(not(windows))]
mod nvml { pub fn devices() -> Option<Vec<(i64, i64)>> { None } }

fn smi(args: &[&str]) -> std::io::Result<crate::platform::Output> {
    let mut all = vec!["nvidia-smi"];
    all.extend_from_slice(args);
    crate::platform::run_hidden(&all, Duration::from_secs(5))
}

fn ollama_mib_from_smi() -> Option<i64> {
    let o = smi(&["--query-compute-apps=pid,process_name,used_memory", "--format=csv,noheader,nounits"]).ok()?;
    (o.code == 0).then(|| parse_compute_apps_csv(&o.stdout))
}

/// The card's reading. `processes` also asks how much Ollama holds (slower).
pub fn read_gpu(processes: bool) -> Result<GpuInfo, String> {
    if let Some(devs) = nvml::devices() {
        if let Ok(mut g) = gpu_from_pairs(&devs) {
            if processes { if let Some(m) = ollama_mib_from_smi() { g.ollama_mib = m; } }
            return Ok(g);
        }
    }
    let o = match smi(&["--query-gpu=memory.used,memory.total", "--format=csv,noheader,nounits"]) {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err("nvidia-smi was not found. Install the NVIDIA driver, which includes it.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => return Err("nvidia-smi took too long.".into()),
        Err(e) => return Err(format!("Could not run nvidia-smi ({e}).")),
    };
    if o.code != 0 {
        let detail = if o.stderr.trim().is_empty() { o.stdout.trim().to_string() } else { o.stderr.trim().to_string() };
        if detail.to_lowercase().contains("not found") { return Err("nvidia-smi was not found.".into()); }
        return Err(if detail.is_empty() { "nvidia-smi failed.".into() } else { detail.chars().take(300).collect() });
    }
    let mut g = parse_gpu_memory_csv(&o.stdout)?;
    if let Some(m) = ollama_mib_from_smi() { g.ollama_mib = m; }
    Ok(g)
}

// ---- per-program load (PDH) ----
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Load { pub busy: f64, pub memory_mib: i64 }

pub fn per_engine_busy(rows: &[(String, f64)]) -> HashMap<u32, f64> {
    let re = regex::Regex::new(r"pid_(\d+)_").unwrap();
    let mut totals: HashMap<(u32, String), f64> = HashMap::new();
    for (name, value) in rows {
        let Some(c) = re.captures(name) else { continue };
        let pid: u32 = c[1].parse().unwrap_or(0);
        let kind = name.rsplit_once("engtype_").map(|(_, k)| k.to_string()).unwrap_or_else(|| "other".into());
        *totals.entry((pid, kind)).or_default() += value.max(0.0);
    }
    let mut busy: HashMap<u32, f64> = HashMap::new();
    for ((pid, _), v) in totals {
        let e = busy.entry(pid).or_default();
        *e = e.max(v).min(100.0);
    }
    busy
}

pub fn per_process_memory(rows: &[(String, f64)]) -> HashMap<u32, i64> {
    let re = regex::Regex::new(r"pid_(\d+)_").unwrap();
    let mut mem = HashMap::new();
    for (name, value) in rows {
        let Some(c) = re.captures(name) else { continue };
        *mem.entry(c[1].parse().unwrap_or(0)).or_default() += (value.max(0.0) / (1024.0 * 1024.0)) as i64;
    }
    mem
}

pub fn load_of(pids: &[u32], loads: &HashMap<u32, Load>) -> Load {
    Load {
        busy: pids.iter().map(|p| loads.get(p).map_or(0.0, |l| l.busy)).sum::<f64>().min(100.0),
        memory_mib: pids.iter().map(|p| loads.get(p).map_or(0, |l| l.memory_mib)).sum(),
    }
}

#[cfg(windows)]
pub struct GpuLoadReader { query: isize, engine: isize, memory: Option<isize>, primed: bool, available: bool }

#[cfg(windows)]
impl Default for GpuLoadReader { fn default() -> Self { GpuLoadReader { query: 0, engine: 0, memory: None, primed: false, available: true } } }

#[cfg(windows)]
impl GpuLoadReader {
    fn open(&mut self) -> bool {
        use windows::core::w;
        use windows::Win32::System::Performance::*;
        if self.query != 0 { return true; }
        if !self.available { return false; }
        unsafe {
            let mut q = 0isize;
            if PdhOpenQueryW(None, 0, &mut q) != 0 { self.available = false; return false; }
            let mut e = 0isize;
            if PdhAddEnglishCounterW(q, w!(r"\GPU Engine(*)\Utilization Percentage"), 0, &mut e) != 0 {
                PdhCloseQuery(q); self.available = false; return false;
            }
            let mut m = 0isize;
            self.memory = (PdhAddEnglishCounterW(q, w!(r"\GPU Process Memory(*)\Dedicated Usage"), 0, &mut m) == 0).then_some(m);
            self.query = q; self.engine = e;
        }
        true
    }

    fn rows(counter: isize) -> Vec<(String, f64)> {
        use windows::Win32::System::Performance::*;
        unsafe {
            let mut size = 0u32; let mut count = 0u32;
            let st = PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if st != 0x800007D2u32 || size == 0 { return vec![]; }
            let mut buf = vec![0u8; size as usize];
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W)) != 0 { return vec![]; }
            let items = std::slice::from_raw_parts(buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, count as usize);
            items.iter().filter(|i| i.FmtValue.CStatus == 0 || i.FmtValue.CStatus == 1)
                .map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)).collect()
        }
    }

    /// {pid: Load}, or None when the counters can't be read. The first call only primes.
    pub fn read(&mut self) -> Option<HashMap<u32, Load>> {
        use windows::Win32::System::Performance::PdhCollectQueryData;
        if !self.open() { return None; }
        unsafe { if PdhCollectQueryData(self.query) != 0 { return None; } }
        if !self.primed { self.primed = true; return Some(HashMap::new()); }
        let busy = per_engine_busy(&Self::rows(self.engine));
        let mem = self.memory.map(|m| per_process_memory(&Self::rows(m))).unwrap_or_default();
        let mut out = HashMap::new();
        for pid in busy.keys().chain(mem.keys()) {
            out.insert(*pid, Load { busy: busy.get(pid).copied().unwrap_or(0.0), memory_mib: mem.get(pid).copied().unwrap_or(0) });
        }
        Some(out)
    }
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct GpuLoadReader;
#[cfg(not(windows))]
impl GpuLoadReader { pub fn read(&mut self) -> Option<HashMap<u32, Load>> { None } }

pub fn explain_gpu_hold(held: Option<i64>) -> (Option<bool>, String) {
    match held {
        None => (None, "Video memory could not be checked.".into()),
        Some(h) if h > 0 => (Some(true), format!("Ollama is still using about {} of video memory.", crate::fmt::format_mib(h))),
        _ => (Some(false), "Ollama is not holding video memory.".into()),
    }
}
