//! Reads GPU, CPU, memory, which models are loaded, and whether a game is running.

use crate::gpu::{GpuInfo, GpuLoadReader, Load};
use crate::ollama::{LoadedModel, OllamaClient};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct StatusSnapshot {
    pub cpu_percent: f32,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub port_open: bool,
    pub models: Vec<LoadedModel>,
    pub models_error: Option<String>,
    pub gpu: Option<GpuInfo>,
    pub gpu_error: Option<String>,
    #[serde(skip)]
    pub process_names: HashSet<String>,
    pub detected_game: Option<String>,
    pub taken_at: f64,
    #[serde(skip)]
    pub pids_by_name: HashMap<String, Vec<u32>>,
    #[serde(skip)]
    pub gpu_loads: Option<HashMap<u32, Load>>,
}

impl StatusSnapshot {
    pub fn load_of(&self, name: Option<&str>) -> Option<Load> {
        let name = name?;
        let loads = self.gpu_loads.as_ref()?;
        let pids = self.pids_by_name.get(&name.to_lowercase()).cloned().unwrap_or_default();
        Some(crate::gpu::load_of(&pids, loads))
    }
}

pub fn with_ollama_share(gpu: Option<GpuInfo>, models: &[LoadedModel]) -> Option<GpuInfo> {
    let mut g = gpu?;
    if g.ollama_mib != 0 || models.is_empty() { return Some(g); }
    let share = (models.iter().map(|m| m.vram_bytes).sum::<u64>() / (1024 * 1024)) as i64;
    if share > 0 { g.ollama_mib = share.min(g.used_mib); }
    Some(g)
}

pub fn probes_paused(charts_paused: bool, defer: bool, keep_reading: bool) -> bool {
    defer || (charts_paused && !keep_reading)
}

pub struct StatusCollector {
    ollama: Arc<OllamaClient>,
    sys: sysinfo::System,
    pub charts_paused: bool,
    pub defer_probes: bool,
    pub keep_reading: bool,
    last_gpu: (Option<GpuInfo>, Option<String>),
    pid_game_cache: HashMap<u32, (String, bool)>,
    load_reader: GpuLoadReader,
    last_loads: Option<HashMap<u32, Load>>,
}

impl StatusCollector {
    pub fn new(ollama: Arc<OllamaClient>) -> Self {
        let mut sys = sysinfo::System::new();
        sys.refresh_cpu_usage();
        StatusCollector { ollama, sys, charts_paused: false, defer_probes: false, keep_reading: false,
            last_gpu: (None, None), pid_game_cache: HashMap::new(), load_reader: GpuLoadReader::default(), last_loads: None }
    }

    pub fn snapshot(&mut self) -> StatusSnapshot {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        let cpu = self.sys.global_cpu_usage();
        let port_open = self.ollama.port_open();
        let (mut models, mut models_error) = (vec![], None);
        if port_open {
            match self.ollama.running_models() { Ok(m) => models = m, Err(e) => models_error = Some(e.0) }
        }
        let paused = probes_paused(self.charts_paused, self.defer_probes, self.keep_reading);
        let (gpu, gpu_error) = if paused { self.last_gpu.clone() } else {
            let r = match crate::gpu::read_gpu(false) { Ok(g) => (Some(g), None), Err(e) => (None, Some(e)) };
            self.last_gpu = r.clone();
            r
        };
        let gpu = with_ollama_share(gpu, &models);
        let (names, detected, by_name) = self.scan_processes();
        if !paused { self.last_loads = self.load_reader.read(); }
        StatusSnapshot {
            cpu_percent: cpu,
            ram_used_bytes: self.sys.used_memory(),
            ram_total_bytes: self.sys.total_memory(),
            port_open, models, models_error, gpu, gpu_error,
            process_names: names, detected_game: detected,
            taken_at: chrono::Utc::now().timestamp_millis() as f64 / 1000.0,
            pids_by_name: by_name,
            gpu_loads: self.last_loads.clone(),
        }
    }

    fn scan_processes(&mut self) -> (HashSet<String>, Option<String>, HashMap<String, Vec<u32>>) {
        let procs = crate::procs::list(true);
        let mut names = HashSet::new();
        let mut detected = None;
        let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
        let mut seen = HashSet::new();
        for p in procs {
            if p.name.is_empty() { continue; }
            names.insert(p.name.clone());
            seen.insert(p.pid);
            by_name.entry(p.name.to_lowercase()).or_default().push(p.pid);
            let is_game = match self.pid_game_cache.get(&p.pid) {
                Some((n, g)) if *n == p.name => *g,
                _ => {
                    let g = !p.exe.is_empty() && crate::games::looks_like_game_path(&p.exe);
                    self.pid_game_cache.insert(p.pid, (p.name.clone(), g));
                    g
                }
            };
            if detected.is_none() && is_game { detected = Some(p.name.clone()); }
        }
        if !seen.is_empty() && self.pid_game_cache.len() > seen.len() { self.pid_game_cache.retain(|k, _| seen.contains(k)); }
        (names, detected, by_name)
    }

    pub fn read_gpu(&self) -> Result<GpuInfo, String> { crate::gpu::read_gpu(true) }
}
