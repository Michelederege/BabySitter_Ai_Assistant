//! Talks to Ollama on this computer only (127.0.0.1:11434). Never through a shell.

use crate::security::{bind_is_private, bind_is_public, LOCAL_HOST, OLLAMA_PORT};
use crate::{log_error, log_info};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::net::{SocketAddr, TcpStream};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const IDLE_KEEP_ALIVE: &str = "5m";

/// Added when an answer reaches its length limit, so it never just stops mid-sentence.
pub const CUT_SHORT: &str = " … That's where I ran out of room. Want the rest?";

/// Memory mode: while a game runs on a PC with plenty of RAM, the model runs in system memory
/// on the processor, so the game keeps the whole graphics card. Measured on this PC (64 GB,
/// 7900X): 6 threads write as fast as 12, because memory speed is the limit, not cores.
static MEMORY_ONLY: AtomicBool = AtomicBool::new(false);
pub const MEMORY_THREADS: u32 = 6;
pub fn set_memory_only(on: bool) { MEMORY_ONLY.store(on, Ordering::SeqCst); }
pub fn memory_only() -> bool { MEMORY_ONLY.load(Ordering::SeqCst) }

/// The request as sent. Every request that runs a model goes through here, because one that
/// leaves out the placement would quietly load the model back onto the graphics card.
pub fn placed(body: &Value) -> Value { placed_with(body, memory_only()) }

fn placed_with(body: &Value, in_memory: bool) -> Value {
    let mut b = body.clone();
    if in_memory && (b.get("messages").is_some() || b.get("prompt").is_some()) {
        if !b["options"].is_object() { b["options"] = json!({}); }
        b["options"]["num_gpu"] = json!(0);
        b["options"]["num_thread"] = json!(MEMORY_THREADS);
    }
    b
}

#[derive(Debug, Clone)]
pub struct OllamaError(pub String);
impl std::fmt::Display for OllamaError { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.0) } }
impl From<String> for OllamaError { fn from(s: String) -> Self { OllamaError(s) } }
pub type OResult<T> = Result<T, OllamaError>;

#[derive(Debug, Clone, serde::Serialize)]
pub struct LoadedModel { pub name: String, pub size_bytes: u64, pub vram_bytes: u64, pub context_length: u32 }

impl LoadedModel {
    pub fn gpu_label(&self) -> String { gpu_placement_label(self.size_bytes, self.vram_bytes) }
}

pub fn spill_problem(m: &LoadedModel) -> Option<String> {
    if m.size_bytes == 0 { return None; }
    if m.size_bytes.saturating_sub(m.vram_bytes) > 512 * 1024 * 1024 {
        return Some("Needs you: the model spilled out of video memory and will be slow. In NVIDIA Control Panel, set CUDA Sysmem Fallback Policy to Prefer No Sysmem Fallback for ollama.exe, then quit Ollama from its tray and start it again.".into());
    }
    None
}

pub fn context_problem(m: &LoadedModel, wanted: u32) -> Option<String> {
    if m.context_length == 0 || m.context_length >= wanted { return None; }
    Some(format!("Needs you: Ollama loaded {} of context, not {}. Quit Ollama from its tray icon and start it again so the context setting applies.",
        crate::fmt::thousands(m.context_length as i64), crate::fmt::thousands(wanted as i64)))
}

pub fn gpu_placement_label(size: u64, vram: u64) -> String {
    if size == 0 { return "size unknown".into(); }
    let ratio = vram as f64 / size as f64;
    if ratio >= 0.98 { return "100% on the GPU".into(); }
    if vram == 0 { return "in system memory, not on the GPU".into(); }
    format!("{}% on the GPU", (ratio * 100.0).round() as i64)
}

pub fn parse_ollama_version(text: &str) -> Option<(u32, u32, u32)> {
    let re = regex::Regex::new(r"(\d+)\.(\d+)\.(\d+)").unwrap();
    let c = re.captures(text)?;
    Some((c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?))
}

pub fn classify_ollama_process(name: &str) -> Option<&'static str> {
    match name.trim().to_lowercase().as_str() {
        "ollama app.exe" => Some("tray"),
        "ollama.exe" | "ollama" => Some("server"),
        _ => None,
    }
}

pub fn find_ollama_executable() -> Option<String> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let c = dir.join("ollama.exe");
            if c.is_file() { return Some(c.to_string_lossy().into_owned()); }
        }
    }
    let mut cands = vec![];
    if let Ok(l) = std::env::var("LOCALAPPDATA") { cands.push(std::path::PathBuf::from(l).join("Programs").join("Ollama").join("ollama.exe")); }
    if let Ok(p) = std::env::var("ProgramFiles") { cands.push(std::path::PathBuf::from(p).join("Ollama").join("ollama.exe")); }
    if let Ok(p) = std::env::var("ProgramFiles(x86)") { cands.push(std::path::PathBuf::from(p).join("Ollama").join("ollama.exe")); }
    cands.push(crate::paths::home_dir().join("AppData").join("Local").join("Programs").join("Ollama").join("ollama.exe"));
    cands.into_iter().find(|c| c.is_file()).map(|c| c.to_string_lossy().into_owned())
}

pub fn models_from_ps(payload: &Value) -> Vec<LoadedModel> {
    let mut out = vec![];
    if let Some(items) = payload.get("models").and_then(Value::as_array) {
        for item in items {
            let name = item.get("name").or_else(|| item.get("model")).and_then(Value::as_str).unwrap_or("");
            if name.is_empty() { continue; }
            out.push(LoadedModel {
                name: name.into(),
                size_bytes: item.get("size").and_then(Value::as_u64).unwrap_or(0),
                vram_bytes: item.get("size_vram").and_then(Value::as_u64).unwrap_or(0),
                context_length: item.get("context_length").and_then(Value::as_u64).unwrap_or(0) as u32,
            });
        }
    }
    out
}

fn friendly_http(code: u16, detail: &str, model: &str) -> String {
    let l = detail.to_lowercase();
    if l.contains("out of memory") || (l.contains("memory") && l.contains("cuda")) {
        return "Needs you: not enough video memory. A game or another app may be using the card. Nothing was changed.".into();
    }
    if code == 404 || l.contains("not found") {
        let shown = if model.is_empty() { "that model" } else { model };
        return format!("The model {shown} is not downloaded. BabySitter does not download it for you in this phase. When you are ready, open a terminal and run: ollama pull {shown}");
    }
    if !detail.is_empty() { return format!("Ollama returned an error ({code}): {detail}"); }
    format!("Ollama returned an error ({code}).")
}

fn friendly_network(e: &str) -> String {
    if e.to_lowercase().contains("timed out") || e.to_lowercase().contains("timeout") { return "Ollama took too long to answer.".into(); }
    "Could not reach Ollama at 127.0.0.1:11434. It may be off.".into()
}

pub fn server_env(num_ctx: u32) -> Vec<(&'static str, String)> {
    vec![
        ("OLLAMA_HOST", format!("{LOCAL_HOST}:{OLLAMA_PORT}")),
        ("OLLAMA_CONTEXT_LENGTH", num_ctx.clamp(2048, 16384).to_string()),
        ("OLLAMA_FLASH_ATTENTION", "1".into()),
        // q8_0 is near-lossless for Qwen and far gentler on Gemma 4 than q4_0.
        ("OLLAMA_KV_CACHE_TYPE", "q8_0".into()),
        ("OLLAMA_NUM_PARALLEL", "1".into()),
        ("OLLAMA_MAX_LOADED_MODELS", "1".into()),
        ("OLLAMA_KEEP_ALIVE", "5m".into()),
        ("OLLAMA_NO_CLOUD", "1".into()),
    ]
}

/// Counts and speeds from a finished stream line. No words.
pub fn stats_from_stream_line(v: &Value) -> serde_json::Map<String, Value> {
    let mut s = serde_json::Map::new();
    if !v.get("done").and_then(Value::as_bool).unwrap_or(false) { return s; }
    let int = |k: &str| v.get(k).and_then(Value::as_i64);
    if let Some(n) = int("prompt_eval_count") { s.insert("prompt_tokens".into(), json!(n)); }
    if let Some(n) = int("eval_count") { s.insert("gen_tokens".into(), json!(n)); }
    if let Some(n) = int("load_duration") { s.insert("load_ms".into(), json!(n / 1_000_000)); }
    if let Some(ns) = int("prompt_eval_duration").filter(|n| *n > 0) {
        s.insert("prompt_ms".into(), json!((ns / 1_000_000).max(1)));
        if let Some(t) = int("prompt_eval_count").filter(|t| *t > 0) { s.insert("prompt_tps".into(), json!((t as f64 / (ns as f64 / 1e9)) as i64)); }
    }
    if let Some(ns) = int("eval_duration").filter(|n| *n > 0) {
        s.insert("gen_ms".into(), json!((ns / 1_000_000).max(1)));
        if let Some(t) = int("eval_count").filter(|t| *t > 0) { s.insert("gen_tps".into(), json!((t as f64 / (ns as f64 / 1e9)) as i64)); }
    }
    s
}

pub struct OllamaClient {
    proc_: Mutex<Option<Child>>,
    we_started: AtomicBool,
    pub last_turn_stats: Mutex<serde_json::Map<String, Value>>,
    agent: ureq::Agent,
}

impl Default for OllamaClient { fn default() -> Self { Self::new() } }

impl OllamaClient {
    pub fn new() -> Self {
        OllamaClient {
            proc_: Mutex::new(None),
            we_started: AtomicBool::new(false),
            last_turn_stats: Mutex::new(Default::default()),
            agent: ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(3)).build(),
        }
    }

    pub fn base_url(&self) -> String { format!("http://{LOCAL_HOST}:{OLLAMA_PORT}") }
    pub fn we_started_server(&self) -> bool { self.we_started.load(Ordering::SeqCst) }

    pub fn port_open_t(&self, timeout: Duration) -> bool {
        let addr: SocketAddr = format!("{LOCAL_HOST}:{OLLAMA_PORT}").parse().unwrap();
        TcpStream::connect_timeout(&addr, timeout).is_ok()
    }
    pub fn port_open(&self) -> bool { self.port_open_t(Duration::from_millis(100)) }

    pub fn endpoint_is_private(&self) -> Option<bool> {
        let addrs = crate::netinfo::listen_addresses(OLLAMA_PORT)?;
        if addrs.is_empty() { return None; }
        if bind_is_public(&addrs) { return Some(false); }
        Some(bind_is_private(&addrs))
    }

    pub fn read_version_text(&self) -> (String, Option<String>) {
        let Some(exe) = find_ollama_executable() else { return (String::new(), Some("Ollama is not installed, or it is not on the PATH.".into())) };
        match crate::platform::run_hidden(&[&exe, "--version"], Duration::from_secs(8)) {
            Ok(o) => ((o.stdout + &o.stderr).trim().to_string(), None),
            Err(e) => (String::new(), Some(format!("Could not run ollama --version ({e})."))),
        }
    }

    fn request(&self, method: &str, path: &str, body: Option<&Value>, timeout: Duration) -> OResult<Value> {
        let url = format!("{}{}", self.base_url(), path);
        let model = body.and_then(|b| b.get("model")).and_then(Value::as_str).unwrap_or("").to_string();
        if method != "GET" { log_info!("{method} {path} model={model}"); }
        let req = self.agent.request(method, &url).timeout(timeout);
        let res = match body { Some(b) => req.send_json(placed(b)), None => req.call() };
        match res {
            Ok(r) => {
                let text = r.into_string().map_err(|e| OllamaError(friendly_network(&e.to_string())))?;
                if text.trim().is_empty() { return Ok(json!({})); }
                serde_json::from_str(&text).map_err(|_| OllamaError("Ollama answered with something that was not JSON.".into()))
            }
            Err(ureq::Error::Status(code, r)) => {
                let detail: String = r.into_string().unwrap_or_default().chars().take(500).collect();
                Err(OllamaError(friendly_http(code, &detail, &model)))
            }
            Err(e) => Err(OllamaError(friendly_network(&e.to_string()))),
        }
    }

    pub fn ask_json(&self, model: &str, system: &str, prompt: &str, num_ctx: u32, schema: &Value, num_batch: Option<u32>, timeout: Duration) -> OResult<serde_json::Map<String, Value>> {
        self.ask_json_with(model, system, prompt, num_ctx, schema, num_batch, 120, json!(IDLE_KEEP_ALIVE), timeout)
    }

    /// `ask_json` with a longer answer and the caller's keep-alive. Pass the loaded model's own
    /// keep-alive and context, or Ollama reloads it or lets it go after five idle minutes.
    #[allow(clippy::too_many_arguments)]
    pub fn ask_json_with(&self, model: &str, system: &str, prompt: &str, num_ctx: u32, schema: &Value, num_batch: Option<u32>, num_predict: u32, keep_alive: Value, timeout: Duration) -> OResult<serde_json::Map<String, Value>> {
        let mut options = json!({"num_ctx": num_ctx, "temperature": 0, "num_predict": num_predict});
        if let Some(b) = num_batch { options["num_batch"] = json!(b); }
        let body = json!({
            "model": model,
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": prompt}],
            "stream": false, "think": false, "format": schema, "keep_alive": keep_alive, "options": options,
        });
        let reply = self.request("POST", "/api/chat", Some(&body), timeout)?;
        let content = reply.pointer("/message/content").and_then(Value::as_str).unwrap_or("");
        match serde_json::from_str::<Value>(content) {
            Ok(Value::Object(m)) => Ok(m),
            _ => Err(OllamaError("The model's answer was not the expected shape.".into())),
        }
    }

    /// Stream one reply. `on_piece` gets each new piece; returning false stops early. Nothing is logged.
    pub fn stream_chat(&self, body: &Value, cancel: &Arc<AtomicBool>, mut on_piece: impl FnMut(&str) -> bool) -> OResult<()> {
        let model = body.get("model").and_then(Value::as_str).unwrap_or("").to_string();
        log_info!("POST /api/chat model={model}");
        *self.last_turn_stats.lock() = Default::default();
        let url = format!("{}/api/chat", self.base_url());
        // A limit on silence, not on the whole answer: a long thought-through answer keeps sending
        // pieces for minutes and must not be thrown away part-way. Ollama goes quiet only while it
        // reads the question before the first piece, which from system memory can take a while.
        let limit = if memory_only() { 600 } else { 180 };
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(3))
            .timeout_read(Duration::from_secs(limit))
            .timeout_write(Duration::from_secs(30))
            .build();
        let res = agent.post(&url).send_json(placed(body));
        let resp = match res {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) => {
                let detail: String = r.into_string().unwrap_or_default().chars().take(500).collect();
                return Err(OllamaError(friendly_http(code, &detail, &model)));
            }
            Err(e) => {
                if cancel.load(Ordering::SeqCst) { return Ok(()); }
                return Err(OllamaError(friendly_network(&e.to_string())));
            }
        };
        let mut thought = String::new();
        let answered = self.read_stream(BufReader::new(resp.into_reader()), cancel, &mut on_piece, &mut thought)?;
        // Thinking that used the whole budget leaves no answer: ask again without thinking, handing
        // over the working so far so the answer builds on it instead of starting cold.
        if !answered && !cancel.load(Ordering::SeqCst) && body.get("think").and_then(Value::as_bool).unwrap_or(false) {
            log_info!("Thinking used the whole budget with no answer; asking again without thinking, with its working.");
            return self.stream_chat(&finish_from_thinking(body, &thought), cancel, on_piece);
        }
        Ok(())
    }

    /// Hands each piece of a streamed answer to `on_piece`. True when any answer text came.
    fn read_stream(&self, reader: impl BufRead, cancel: &Arc<AtomicBool>, on_piece: &mut dyn FnMut(&str) -> bool, thought: &mut String) -> OResult<bool> {
        let mut answered = false;
        for line in reader.lines() {
            if cancel.load(Ordering::SeqCst) { break; }
            let line = match line { Ok(l) => l, Err(e) => { if cancel.load(Ordering::SeqCst) { return Ok(answered); } return Err(OllamaError(friendly_network(&e.to_string()))); } };
            let t = line.trim();
            if t.is_empty() { continue; }
            let v: Value = serde_json::from_str(t).map_err(|_| OllamaError("Ollama answered with something that was not JSON.".into()))?;
            if let Some(err) = v.get("error").and_then(Value::as_str).filter(|e| !e.trim().is_empty()) {
                return Err(OllamaError(err.trim().into()));
            }
            let stats = stats_from_stream_line(&v);
            if !stats.is_empty() { *self.last_turn_stats.lock() = stats; }
            if let Some(t) = v.pointer("/message/thinking").and_then(Value::as_str) {
                thought.push_str(t);
            }
            if let Some(piece) = v.pointer("/message/content").and_then(Value::as_str) {
                if !piece.is_empty() {
                    answered = true;
                    if !on_piece(piece) { break; }
                }
            }
            if v.get("done").and_then(Value::as_bool).unwrap_or(false) {
                // The answer reached its length limit mid-sentence: say so and offer the rest
                // (a plain "yes" carries on, see speech::go_on_prompt).
                if answered && v.get("done_reason").and_then(Value::as_str) == Some("length") {
                    log_info!("The answer reached its length limit.");
                    on_piece(CUT_SHORT);
                }
                break;
            }
        }
        Ok(answered)
    }

    }

/// The thinking's last part that goes back with the question (about 2,000 tokens).
const WORKING_KEPT: usize = 8000;

/// The same question again without thinking, for when the thinking used the whole budget. The
/// model's own working goes along, so the answer finishes the reasoning instead of starting cold:
/// a model that thinks in long circles (the uncensored ones do) otherwise loses all of it.
pub fn finish_from_thinking(body: &Value, thought: &str) -> Value {
    let mut plain = body.clone();
    plain["think"] = json!(false);
    let ctx = plain.pointer("/options/num_ctx").and_then(Value::as_i64).unwrap_or(0);
    if let Some(n) = plain.pointer("/options/num_predict").and_then(Value::as_i64) {
        plain["options"]["num_predict"] = json!((n - crate::prompt::think_tokens(ctx)).max(256));
    }
    let thought = thought.trim();
    if thought.is_empty() { return plain; }
    let start = thought.char_indices().map(|(i, _)| i).find(|i| thought.len() - i <= WORKING_KEPT).unwrap_or(0);
    let working = &thought[start..];
    if let Some(last) = plain.get_mut("messages").and_then(Value::as_array_mut).and_then(|m| m.last_mut()) {
        let q = last["content"].as_str().unwrap_or("").to_string();
        last["content"] = json!(format!(
            "{q}\n\n(Your own working on this so far{}:\n{working}\n\nStop working it out now. Check that working, then give your answer to the question in your usual spoken style. Don't mention these notes.)",
            if start > 0 { ", its last part" } else { "" }
        ));
    }
    plain
}

impl OllamaClient {
    pub fn installed_models(&self) -> OResult<Vec<String>> {
        let p = self.request("GET", "/api/tags", None, Duration::from_secs(8))?;
        Ok(p.get("models").and_then(Value::as_array).map(|a| a.iter().filter_map(|m| m.get("name").and_then(Value::as_str).map(String::from)).collect()).unwrap_or_default())
    }

    pub fn running_models(&self) -> OResult<Vec<LoadedModel>> {
        Ok(models_from_ps(&self.request("GET", "/api/ps", None, Duration::from_secs(5))?))
    }

    pub fn delete_model(&self, name: &str) -> OResult<()> {
        let n = name.trim();
        if n.is_empty() { return Err(OllamaError("Type or choose a model name first.".into())); }
        self.request("DELETE", "/api/delete", Some(&json!({"model": n})), Duration::from_secs(30)).map(|_| ())
    }

    pub fn on_keep_alive(&self) -> Value { if self.we_started_server() { json!(-1) } else { json!("30m") } }

    pub fn preload(&self, model: &str, num_ctx: u32, num_batch: Option<u32>) -> OResult<()> {
        let mut options = json!({"num_ctx": num_ctx});
        if let Some(b) = num_batch { options["num_batch"] = json!(b); }
        let body = json!({"model": model, "messages": [], "stream": false, "keep_alive": self.on_keep_alive(), "options": options});
        self.request("POST", "/api/chat", Some(&body), Duration::from_secs(240)).map(|_| ())
    }

    pub fn unload_all(&self) -> OResult<Vec<String>> {
        let mut out = vec![];
        for m in self.running_models()? {
            if self.request("POST", "/api/generate", Some(&json!({"model": m.name, "keep_alive": 0})), Duration::from_secs(60)).is_err() {
                self.request("POST", "/api/generate", Some(&json!({"model": m.name, "keep_alive": 0, "prompt": " "})), Duration::from_secs(60))?;
            }
            out.push(m.name);
        }
        Ok(out)
    }

    pub fn start_server(&self, num_ctx: u32) -> OResult<()> {
        if self.port_open() { return Ok(()); }
        let exe = find_ollama_executable().ok_or_else(|| OllamaError("Ollama is not installed, or BabySitter cannot find ollama.exe. Install it from https://ollama.com/download and open BabySitter again.".into()))?;
        let log = std::fs::OpenOptions::new().create(true).append(true).open(crate::paths::ollama_log_path())
            .map_err(|e| OllamaError(format!("Could not start Ollama ({e}).")))?;
        let log2 = log.try_clone().map_err(|e| OllamaError(format!("Could not start Ollama ({e}).")))?;
        let mut cmd = crate::platform::hidden(&exe);
        cmd.arg("serve").stdin(std::process::Stdio::null()).stdout(log).stderr(log2);
        for (k, v) in server_env(num_ctx) { cmd.env(k, v); }
        let child = crate::platform::spawn_hidden(&mut cmd).map_err(|e| OllamaError(format!("Could not start Ollama ({e}).")))?;
        log_info!("Started Ollama hidden (pid {}).", child.id());
        *self.proc_.lock() = Some(child);
        self.we_started.store(true, Ordering::SeqCst);
        Ok(())
    }

    pub fn wait_until_up(&self, timeout_s: f64, cancel: &Arc<AtomicBool>, progress: &dyn Fn(&str)) -> OResult<bool> {
        let mut waited = 0.0;
        let mut told = false;
        while waited < timeout_s {
            if cancel.load(Ordering::SeqCst) { return Ok(false); }
            if self.port_open() { return Ok(true); }
            if self.child_exited() {
                let tail = tail(&crate::paths::ollama_log_path(), 400);
                return Err(OllamaError(format!("Ollama quit as soon as it started. {}", if tail.is_empty() { "The log was empty.".to_string() } else { format!("It said: {tail}") })));
            }
            if waited >= 12.0 && !told {
                told = true;
                progress("Working: Ollama is upgrading its model storage. The first launch after an update can sit for a few minutes.");
            }
            std::thread::sleep(Duration::from_millis(400));
            waited += 0.4;
        }
        Ok(self.port_open())
    }

    fn child_exited(&self) -> bool {
        let mut g = self.proc_.lock();
        match g.as_mut() { Some(c) => matches!(c.try_wait(), Ok(Some(_))) && !self.port_open(), None => false }
    }

    pub fn stop_server(&self) {
        if let Some(mut c) = self.proc_.lock().take() {
            crate::procs::terminate_tree(c.id());
            let _ = c.kill();
            let _ = c.wait();
        }
        for pid in crate::procs::pids_where(|n| classify_ollama_process(n) == Some("server")) {
            crate::procs::terminate_tree(pid);
        }
        self.we_started.store(false, Ordering::SeqCst);
    }

    pub fn abort(&self) { self.stop_server(); }

    pub fn tray_names(&self) -> Vec<String> {
        crate::procs::names_where(|n| classify_ollama_process(n) == Some("tray"))
    }

    pub fn close_tray(&self) -> Vec<String> {
        let names = self.tray_names();
        for pid in crate::procs::pids_where(|n| classify_ollama_process(n) == Some("tray")) { crate::procs::terminate_tree(pid); }
        names
    }
}

fn tail(path: &std::path::Path, limit: usize) -> String {
    let Ok(data) = std::fs::read(path) else { return String::new() };
    let start = data.len().saturating_sub(limit);
    String::from_utf8_lossy(&data[start..]).trim().to_string()
}

pub fn log_failure(e: &OllamaError) { log_error!("{}", e.0); }

#[cfg(test)]
mod memory_placement {
    use super::*;

    #[test]
    fn memory_mode_keeps_every_model_request_off_the_card() {
        let chat = json!({"model": "m", "messages": [], "options": {"num_ctx": 8192}});
        let unload = json!({"model": "m", "keep_alive": 0});
        assert_eq!(placed_with(&chat, false), chat, "nothing changes on the card");
        let p = placed_with(&chat, true);
        assert_eq!((p["options"]["num_gpu"].clone(), p["options"]["num_thread"].clone(), p["options"]["num_ctx"].clone()), (json!(0), json!(MEMORY_THREADS), json!(8192)));
        let bare = placed_with(&json!({"model": "m", "prompt": "hi"}), true);
        assert_eq!(bare["options"]["num_gpu"], json!(0), "a request with no options gets them");
        assert_eq!(placed_with(&unload, true), unload, "unloading runs nothing");
    }
}

#[cfg(test)]
mod cut_short {
    use super::*;

    fn read(lines: &[Value]) -> (String, bool) {
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let mut said = String::new();
        let answered = OllamaClient::new().read_stream(std::io::Cursor::new(text), &Arc::new(AtomicBool::new(false)), &mut |p: &str| { said.push_str(p); true }, &mut String::new()).unwrap();
        (said, answered)
    }

    /// An answer that hits its length limit ends with an offer of the rest, never mid-sentence.
    #[test]
    fn a_cut_answer_says_so() {
        let piece = |t: &str| json!({"message": {"content": t}, "done": false});
        let (said, answered) = read(&[piece("Tie each capacitor ground"), piece(" straight down through a via"), json!({"done": true, "done_reason": "length"})]);
        assert!(answered);
        assert_eq!(said, format!("Tie each capacitor ground straight down through a via{CUT_SHORT}"));
        assert!(said.trim_end().ends_with('?'), "a plain yes then carries on (speech::go_on_prompt)");
        // A finished answer is left alone.
        let (said, _) = read(&[piece("Use 4.7 kilohms."), json!({"done": true, "done_reason": "stop"})]);
        assert_eq!(said, "Use 4.7 kilohms.");
        // Thinking that used everything leaves no answer at all: no note, and the caller asks again.
        let thought = json!({"message": {"content": "", "thinking": "hmm"}, "done": false});
        let (said, answered) = read(&[thought, json!({"done": true, "done_reason": "length"})]);
        assert_eq!((said.as_str(), answered), ("", false));
        // "yes" after the note asks the model for the rest.
        assert!(crate::speech::go_on_prompt("yes", &format!("Tie it down{CUT_SHORT}")).starts_with(crate::speech::GO_ON_START));
    }
}

#[cfg(test)]
mod finish_tests {
    use serde_json::json;

    /// Out of thinking room: the second ask has thinking off, the answer's own room, and the
    /// working so far (its last part when long) under the question.
    #[test]
    fn the_retry_carries_the_working() {
        let body = json!({"model": "qwen3.5-heretic:9b", "think": true,
            "options": {"num_ctx": 8192, "num_predict": 512 + crate::prompt::think_tokens(8192)},
            "messages": [{"role": "system", "content": "Be brief."}, {"role": "user", "content": "Two 10k resistors in parallel?"}]});
        let r = super::finish_from_thinking(&body, "Parallel: R = R1*R2/(R1+R2) = 100M/20k = 5k.");
        assert_eq!(r["think"], json!(false));
        assert_eq!(r["options"]["num_predict"], json!(512));
        let q = r["messages"][1]["content"].as_str().unwrap();
        assert!(q.starts_with("Two 10k resistors in parallel?") && q.contains("= 5k.") && q.contains("give your answer"), "{q}");
        assert_eq!(r["messages"][0]["content"], json!("Be brief."));
        let long = format!("{}THE END", "é".repeat(9000));
        let r = super::finish_from_thinking(&body, &long);
        let q = r["messages"][1]["content"].as_str().unwrap();
        assert!(q.contains("its last part") && q.contains("THE END") && q.len() < 9000, "{}", q.len());
        let r = super::finish_from_thinking(&body, "  ");
        assert_eq!(r["messages"][1]["content"], json!("Two 10k resistors in parallel?"));
    }
}
