//! Hearing: the microphone opens only while Talk is held, and Parakeet (sherpa-onnx,
//! on the processor) turns the recording into words. The same model files the
//! Python app downloaded are used; nothing is sent anywhere.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::Arc;

extern "C" {
    fn bs_hear_load(module: *mut std::ffi::c_void) -> i32;
    fn bs_parakeet_create(encoder: *const i8, decoder: *const i8, joiner: *const i8, tokens: *const i8, threads: i32) -> *const std::ffi::c_void;
    fn bs_recognize(rec: *const std::ffi::c_void, samples: *const f32, n: i32) -> *mut i8;
    fn bs_recognizer_free(rec: *const std::ffi::c_void);
    fn bs_free(p: *mut i8);
}

struct Recognizer(*const std::ffi::c_void);
unsafe impl Send for Recognizer {}

static ENGINE: Mutex<Option<Recognizer>> = Mutex::new(None);

/// The folder holding sherpa-onnx-c-api.dll and onnxruntime.dll.
pub fn library_folder() -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            places.push(d.join("sherpa"));
            places.push(d.to_path_buf());
        }
    }
    places.push(crate::paths::data_dir().join("models").join("sherpa-onnx"));
    // The Python app's copy, where BabySitter was installed from source.
    let repo = std::fs::read_to_string(crate::paths::data_dir().join("repo_location.txt")).unwrap_or_default();
    for root in [repo.trim().to_string(), r"C:\BabySitter".to_string()] {
        if !root.is_empty() {
            places.push(Path::new(&root).join(".venv").join("Lib").join("site-packages").join("sherpa_onnx").join("lib"));
        }
    }
    places.into_iter().find(|p| p.join("sherpa-onnx-c-api.dll").is_file())
}

pub fn find_file(folder: &Path, prefix: &str, ext: &str) -> Option<PathBuf> { find(folder, prefix, ext) }

fn find(folder: &Path, prefix: &str, ext: &str) -> Option<PathBuf> {
    let mut stack = vec![folder.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if n.starts_with(prefix) && n.ends_with(ext) {
                return Some(p);
            }
        }
    }
    None
}

/// The Parakeet model files, when the pack is on this PC.
fn parakeet_files() -> Option<[PathBuf; 4]> { parakeet_files_in(&models_root()) }

pub fn parakeet_present() -> bool { parakeet_files().is_some() }

/// The folder whose models\ holds the packs. Tests point BABYSITTER_MODELS_DIR at the real
/// data folder, so a temporary data folder still finds them (they are only read).
fn models_root() -> PathBuf {
    std::env::var("BABYSITTER_MODELS_DIR").ok().filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(crate::paths::data_dir)
}

fn parakeet_files_in(data: &Path) -> Option<[PathBuf; 4]> {
    let pack = data.join("models").join("packs").join("parakeet");
    Some([find(&pack, "encoder", ".onnx")?, find(&pack, "decoder", ".onnx")?, find(&pack, "joiner", ".onnx")?, find(&pack, "tokens", ".txt")?])
}

/// Why hearing can't start, or None when it is ready.
pub fn missing() -> Option<String> {
    if library_folder().is_none() {
        return Some("The speech recognition library isn't on this PC yet.".into());
    }
    if parakeet_files().is_none() {
        return Some("The Parakeet hearing pack isn't downloaded yet.".into());
    }
    if cpal::default_host().default_input_device().is_none() {
        return Some("No microphone was found.".into());
    }
    None
}

/// Load a DLL by full path; its own folder is searched for what it needs (onnxruntime.dll).
fn load_library(path: &Path) -> *mut std::ffi::c_void {
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR};
    let w: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
    match unsafe { LoadLibraryExW(PCWSTR(w.as_ptr()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) } {
        Ok(h) => h.0,
        Err(e) => {
            crate::logsetup::error(format!("Could not load {}: {e}", path.display()));
            std::ptr::null_mut()
        }
    }
}

fn threads() -> i32 {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    (n / 2).clamp(1, 4) as i32
}

/// Load sherpa-onnx itself (once). Parakeet, Moonshine, the voices and the detector all use it.
pub fn library() -> Result<(), String> {
    static LOADED: Mutex<bool> = Mutex::new(false);
    let mut done = LOADED.lock();
    if *done {
        return Ok(());
    }
    let folder = library_folder().ok_or("The speech recognition library isn't on this PC yet.")?;
    let r = unsafe { bs_hear_load(load_library(&folder.join("sherpa-onnx-c-api.dll"))) };
    if r != 0 {
        return Err(format!("The speech recognition library could not be loaded from {} (code {r}).", folder.display()));
    }
    *done = true;
    Ok(())
}

fn load() -> Result<(), String> { load_from(&models_root()) }

fn load_from(data: &Path) -> Result<(), String> {
    if ENGINE.lock().is_some() {
        return Ok(());
    }
    library()?;
    let files = parakeet_files_in(data).ok_or("The Parakeet hearing pack isn't downloaded yet.")?;
    let c: Vec<std::ffi::CString> = files.iter().map(|p| std::ffi::CString::new(p.to_string_lossy().as_bytes()).unwrap_or_default()).collect();
    let rec = unsafe { bs_parakeet_create(c[0].as_ptr(), c[1].as_ptr(), c[2].as_ptr(), c[3].as_ptr(), threads()) };
    if rec.is_null() {
        return Err("Parakeet could not start. The pack may be damaged; download it again on the Voice page.".into());
    }
    *ENGINE.lock() = Some(Recognizer(rec));
    Ok(())
}

/// Load Parakeet ahead of time (when the AI turns on), so the first question isn't slow.
pub fn warm() {
    std::thread::spawn(|| {
        if let Err(e) = load() {
            crate::logsetup::info(format!("Hearing not ready: {e}"));
        }
    });
}

/// Free Parakeet's memory (AI off, game mode). The files stay on disk.
pub fn release() {
    if let Some(r) = ENGINE.lock().take() {
        unsafe { bs_recognizer_free(r.0) };
    }
}

/// Words in 16 kHz mono samples.
pub fn recognize(samples: &[f32]) -> Result<String, String> {
    load()?;
    let guard = ENGINE.lock();
    let rec = guard.as_ref().ok_or("Hearing isn't loaded.")?;
    let p = unsafe { bs_recognize(rec.0, samples.as_ptr(), samples.len() as i32) };
    if p.is_null() {
        return Ok(String::new());
    }
    let text = unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().trim().to_string();
    unsafe { bs_free(p) };
    Ok(text)
}

/// A whole line speech engines invent from silence.
pub fn hallucinated(text: &str) -> bool {
    let words = crate::pyre::words(&text.to_lowercase()).join(" ");
    ["thanks for watching", "thank you for watching", "thanks for listening", "you"].contains(&words.as_str())
}

// ---- the microphone ---------------------------------------------------------------

struct Recording {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
}

// cpal streams stay on the thread that holds the Mutex; access is serialized.
unsafe impl Send for Recording {}

static MIC: Mutex<Option<Recording>> = Mutex::new(None);

/// For tests: BABYSITTER_FAKE_MIC names a 16 kHz 16-bit WAV that "the microphone" hears,
/// so the whole flow can be checked without recording anything.
static FAKE: Mutex<Option<Vec<f32>>> = Mutex::new(None);

/// None: no test file is set. Some(Err): one is set but unreadable, and the real
/// microphone must not open in its place.
fn fake_mic() -> Option<Result<Vec<f32>, String>> {
    let path = std::env::var("BABYSITTER_FAKE_MIC").ok().filter(|p| !p.is_empty())?;
    Some(std::fs::read(&path).map(|b| wav_samples(&b)).map_err(|e| format!("The test recording {path} could not be read ({e}).")))
}

/// The samples of a 16-bit PCM WAV, mixed to mono (the rate is assumed to be 16 kHz).
pub fn wav_samples(bytes: &[u8]) -> Vec<f32> {
    let channels = if bytes.len() > 24 { u16::from_le_bytes([bytes[22], bytes[23]]).max(1) as usize } else { 1 };
    // Find the "data" chunk rather than assuming a 44-byte header.
    let start = bytes.windows(4).position(|w| w == b"data").map(|i| i + 8).unwrap_or(44).min(bytes.len());
    let pcm: Vec<f32> = bytes[start..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
    pcm.chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect()
}

/// The microphones Windows offers, by name.
pub fn microphones() -> Vec<String> {
    cpal::default_host().input_devices().map(|d| d.filter_map(|x| x.name().ok()).collect()).unwrap_or_default()
}

/// Open the microphone (the one named in settings, else the Windows default).
pub fn start(name: &str) -> Result<(), String> {
    if MIC.lock().is_some() {
        return Ok(());
    }
    if let Some(fake) = fake_mic() {
        let samples = fake?;
        crate::logsetup::info(format!("Test microphone: {:.1} s from BABYSITTER_FAKE_MIC", samples.len() as f64 / 16000.0));
        *FAKE.lock() = Some(samples);
        return Ok(());
    }
    let host = cpal::default_host();
    let device = if name.trim().is_empty() {
        None
    } else {
        host.input_devices().ok().and_then(|mut d| d.find(|x| x.name().map(|n| n == name).unwrap_or(false)))
    };
    let device = device.or_else(|| host.default_input_device()).ok_or("No microphone was found.")?;
    let config = device.default_input_config().map_err(|e| format!("The microphone could not be opened ({e})."))?;
    let rate = config.sample_rate().0;
    let channels = config.channels() as usize;
    let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(rate as usize * 10)));
    let sink = samples.clone();
    let err = |e| crate::logsetup::error(format!("Microphone: {e}"));
    let push = move |data: &[f32]| {
        let mut s = sink.lock();
        if s.len() > rate as usize * 120 {
            return; // two minutes is plenty for one question
        }
        for frame in data.chunks(channels) {
            s.push(frame.iter().sum::<f32>() / channels as f32);
        }
    };
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => device.build_input_stream(&config.into(), move |d: &[f32], _| push(d), err, None),
        cpal::SampleFormat::I16 => {
            let mut buf = Vec::new();
            device.build_input_stream(&config.into(), move |d: &[i16], _| { buf.clear(); buf.extend(d.iter().map(|v| *v as f32 / 32768.0)); push(&buf) }, err, None)
        }
        cpal::SampleFormat::U16 => {
            let mut buf = Vec::new();
            device.build_input_stream(&config.into(), move |d: &[u16], _| { buf.clear(); buf.extend(d.iter().map(|v| (*v as f32 - 32768.0) / 32768.0)); push(&buf) }, err, None)
        }
        f => return Err(format!("The microphone sends a sample format BabySitter can't read ({f:?}).")),
    }
    .map_err(|e| format!("The microphone could not be opened ({e})."))?;
    stream.play().map_err(|e| format!("The microphone could not start ({e})."))?;
    *MIC.lock() = Some(Recording { stream, samples, rate });
    Ok(())
}

pub fn listening() -> bool { MIC.lock().is_some() || FAKE.lock().is_some() }

/// Close the microphone. Returns the recording as 16 kHz mono, or None when it was never opened.
pub fn stop() -> Option<Vec<f32>> {
    if let Some(samples) = FAKE.lock().take() {
        return Some(samples);
    }
    let rec = MIC.lock().take()?;
    drop(rec.stream);
    let raw = std::mem::take(&mut *rec.samples.lock());
    Some(resample(&raw, rec.rate, 16000))
}

/// Linear resampling: plenty for speech going into a 16 kHz model.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let n = (input.len() as f64 / ratio) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * ratio;
            let j = x as usize;
            let t = (x - j as f64) as f32;
            let a = input[j];
            let b = *input.get(j + 1).unwrap_or(&a);
            a + (b - a) * t
        })
        .collect()
}

/// True when the microphone was open but sent nothing (a dead default device).
pub fn dead_silence(samples: &[f32]) -> bool {
    samples.len() >= 16000 * 8 / 10 && samples.iter().all(|v| v.abs() <= 3.0 / 32768.0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn hears_the_test_recording() {
        // Uses the Parakeet pack's own sample, when this PC has it. Nothing is recorded.
        let real = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("BabySitter");
        let Some(wav) = super::find(&real.join("models/packs/parakeet"), "0", ".wav") else { eprintln!("no Parakeet pack here; skipped"); return };
        super::load_from(&real).expect("load");
        let pcm = super::wav_samples(&std::fs::read(&wav).unwrap());
        let started = std::time::Instant::now();
        let text = super::recognize(&pcm).expect("recognize");
        eprintln!("heard in {:?}: {text}", started.elapsed());
        assert!(!text.is_empty());
    }
}

