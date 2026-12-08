//! Kokoro, the natural voice ("Heart & Sarah blend" by default), on the processor.
//! The same model and voices files the Python app downloaded, run through ONNX
//! Runtime; phonemes come from `phonemes` (matched to Python line for line).
//! A helper thread makes the next sentence while this one plays.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const SAMPLE_RATE: u32 = 24000;
const MAX_PHONEMES: usize = 510;

pub const DEFAULT_VOICE: &str = "Heart & Sarah blend";
const BLENDS: &[(&str, &[(&str, f32)])] = &[
    ("Heart & Sarah blend", &[("af_heart", 0.6), ("af_sarah", 0.4)]),
    ("EDITH-style blend", &[("af_nova", 0.45), ("af_heart", 0.30), ("af_kore", 0.25)]),
];
const ENGLISH: &[(&str, &str)] = &[
    ("af_alloy", "Alloy"), ("af_aoede", "Aoede"), ("af_bella", "Bella"), ("af_heart", "Heart"), ("af_jessica", "Jessica"),
    ("af_kore", "Kore"), ("af_nicole", "Nicole"), ("af_nova", "Nova"), ("af_river", "River"), ("af_sarah", "Sarah"),
    ("af_sky", "Sky"), ("am_adam", "Adam"), ("am_echo", "Echo"), ("am_eric", "Eric"), ("am_fenrir", "Fenrir"),
    ("am_liam", "Liam"), ("am_michael", "Michael"), ("am_onyx", "Onyx"), ("am_puck", "Puck"), ("am_santa", "Santa"),
    ("bf_alice", "Alice"), ("bf_emma", "Emma"), ("bf_isabella", "Isabella"), ("bf_lily", "Lily"), ("bm_daniel", "Daniel"),
    ("bm_fable", "Fable"), ("bm_george", "George"), ("bm_lewis", "Lewis"),
];

/// The voices on the Voice page, in order: the blends, then every English Kokoro voice.
pub fn voice_names() -> Vec<String> {
    BLENDS.iter().map(|b| b.0.to_string()).chain(ENGLISH.iter().map(|(_, l)| format!("Kokoro: {l}"))).collect()
}

/// (speed factor, pause factor): the EDITH-style blend is calm but at a natural, conversational pace.
pub fn cadence(name: &str) -> (f64, f64) { if name == "EDITH-style blend" { (0.98, 1.1) } else { (1.0, 1.0) } }

/// The stock voice behind a single-voice name, like "Kokoro: Bella" or "af_heart".
fn single(name: &str) -> Option<&'static str> {
    ENGLISH.iter().find(|(id, label)| *id == name || name.strip_prefix("Kokoro: ") == Some(*label)).map(|(id, _)| *id)
}

/// British voices read with British pronunciation.
pub fn lang(name: &str) -> &'static str {
    match single(name) { Some(id) if id.starts_with("bf_") || id.starts_with("bm_") => "en-gb", _ => "en-us" }
}

pub fn is_kokoro(name: &str) -> bool { BLENDS.iter().any(|b| b.0 == name) || single(name).is_some() }

fn models_root() -> PathBuf {
    std::env::var("BABYSITTER_MODELS_DIR").ok().filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(crate::paths::data_dir)
}

fn files() -> (PathBuf, PathBuf) {
    let d = models_root().join("models").join("kokoro");
    (d.join("kokoro-v1.0.onnx"), d.join("voices-v1.0.bin"))
}

/// The ONNX Runtime library: sherpa-onnx's copy (1.28) serves hearing and Kokoro both.
fn onnxruntime_dll() -> Option<PathBuf> {
    crate::hearing::library_folder().map(|f| f.join("onnxruntime.dll")).filter(|p| p.is_file())
}

pub fn model_present() -> bool { let (m, v) = files(); m.is_file() && v.is_file() }

/// Why Kokoro can't speak here, or None when it can.
pub fn missing() -> Option<String> {
    let (model, voices) = files();
    if !model.is_file() || !voices.is_file() {
        return Some("Heart and Sarah is not downloaded yet.".into());
    }
    if onnxruntime_dll().is_none() {
        return Some("ONNX Runtime isn't on this PC yet.".into());
    }
    if crate::phonemes::espeak_folder().is_none() {
        return Some("espeak-ng isn't on this PC yet.".into());
    }
    None
}

// ---- the engine -----------------------------------------------------------------------

struct Engine {
    session: ort::session::Session,
    voices: HashMap<String, Vec<f32>>, // 510 x 256 each
    vocab: HashMap<char, i64>,
    styles: HashMap<String, Arc<Vec<f32>>>,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);
static ORT_READY: Lazy<Result<(), String>> = Lazy::new(|| {
    let dll = onnxruntime_dll().ok_or("ONNX Runtime isn't on this PC yet.")?;
    ort::init_from(dll.to_string_lossy().to_string()).with_name("babysitter").commit().map(|_| ()).map_err(|e| format!("ONNX Runtime could not start ({e})."))
});

/// ONNX Runtime, started once for every voice engine.
pub fn ort_ready() -> Result<(), String> { ORT_READY.clone() }

pub fn threads() -> usize { if std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) >= 16 { 8 } else { 4 } }

/// The arrays in a .npz (a zip of .npy files): name -> f32 values.
fn read_npz(path: &std::path::Path) -> Result<HashMap<String, Vec<f32>>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| format!("The voices file could not be read ({e})."))?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).map_err(|e| format!("The voices file is damaged ({e})."))?;
    let mut out = HashMap::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("The voices file is damaged ({e})."))?;
        let name = entry.name().trim_end_matches(".npy").to_string();
        let mut npy = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut npy).map_err(|e| format!("The voices file is damaged ({e})."))?;
        // .npy: magic, version, header length, a dict header, then little-endian f32.
        if npy.len() > 12 && npy[..6] == [0x93, b'N', b'U', b'M', b'P', b'Y'] {
            let (hl, off) = if npy[6] == 1 { (u16::from_le_bytes([npy[8], npy[9]]) as usize, 10) } else { (u32::from_le_bytes([npy[8], npy[9], npy[10], npy[11]]) as usize, 12) };
            let header = String::from_utf8_lossy(&npy[off..(off + hl).min(npy.len())]);
            if header.contains("'<f4'") && !header.contains("'fortran_order': True") {
                let data: Vec<f32> = npy[off + hl..].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
                out.insert(name, data);
            }
        }
    }
    if out.is_empty() {
        return Err("The voices file has no voices in it.".into());
    }
    Ok(out)
}

fn load() -> Result<(), String> {
    // One load at a time: the warm-up and a first sentence used to both load the model.
    static LOADING: Mutex<()> = Mutex::new(());
    let _one = LOADING.lock();
    if ENGINE.lock().is_some() {
        return Ok(());
    }
    if let Some(why) = missing() {
        return Err(why);
    }
    ORT_READY.clone()?;
    let (model, voices) = files();
    let started = std::time::Instant::now();
    let session = ort::session::Session::builder()
        .and_then(|b| b.with_intra_threads(threads()))
        .and_then(|b| b.with_inter_threads(1))
        .and_then(|b| b.with_intra_op_spinning(false))
        .and_then(|b| b.commit_from_file(&model))
        .map_err(|e| format!("Heart and Sarah could not load ({e})."))?;
    let voices = read_npz(&voices)?;
    crate::logsetup::info(format!("Kokoro loaded in {:.1} s ({} voices)", started.elapsed().as_secs_f64(), voices.len()));
    *ENGINE.lock() = Some(Engine { session, voices, vocab: crate::phonemes::default_vocab(), styles: HashMap::new() });
    Ok(())
}

/// Load Kokoro ahead of the first sentence.
pub fn warm() {
    std::thread::spawn(|| {
        if let Err(e) = load() {
            crate::logsetup::info(format!("Natural voice not ready: {e}"));
        }
    });
}

/// Free Kokoro's memory (AI off, game mode). The files stay on disk.
pub fn release() { *ENGINE.lock() = None; }

impl Engine {
    /// A voice's style table (510 rows of 256): a stock voice, or a blend of them.
    fn style(&mut self, name: &str) -> Result<Arc<Vec<f32>>, String> {
        if let Some(s) = self.styles.get(name) {
            return Ok(s.clone());
        }
        let parts: Vec<(&str, f32)> = match single(name) {
            Some(id) => vec![(id, 1.0)],
            None => BLENDS.iter().find(|b| b.0 == name).unwrap_or(&BLENDS[0]).1.to_vec(),
        };
        let mut sum: Vec<f32> = Vec::new();
        for (voice, share) in parts {
            let v = self.voices.get(voice).ok_or(format!("The voice {voice} isn't in the voices file."))?;
            if sum.is_empty() {
                sum = vec![0.0; v.len()];
            }
            for (s, x) in sum.iter_mut().zip(v) {
                *s += x * share;
            }
        }
        let s = Arc::new(sum);
        self.styles.insert(name.to_string(), s.clone());
        Ok(s)
    }

    /// The audio for one batch, and how many frames the model gave each token (pads included).
    fn infer(&mut self, tokens: &[i64], style: &[f32], speed: f32) -> Result<(Vec<f32>, Vec<i64>), String> {
        use ort::value::Tensor;
        let mut ids = Vec::with_capacity(tokens.len() + 2);
        ids.push(0);
        ids.extend_from_slice(tokens);
        ids.push(0);
        let rows = style.len() / 256;
        let row = tokens.len().min(rows).max(1) - 1;
        let style_row = style[row * 256..row * 256 + 256].to_vec();
        let n = ids.len();
        let err = |e: ort::Error| format!("Kokoro could not make the sound ({e}).");
        let ids = Tensor::from_array(([1usize, n], ids)).map_err(err)?;
        let style_t = Tensor::from_array(([1usize, 256], style_row)).map_err(err)?;
        let speed_t = Tensor::from_array(([1usize], vec![speed])).map_err(err)?;
        let inputs = ort::inputs!["input_ids" => ids, "style" => style_t, "speed" => speed_t].map_err(err)?;
        let out = self.session.run(inputs).map_err(err)?;
        let (_, audio) = out["waveform"].try_extract_raw_tensor::<f32>().map_err(err)?;
        let duration = out.get("duration").and_then(|d| d.try_extract_raw_tensor::<i64>().ok()).map(|(_, d)| d.to_vec()).unwrap_or_default();
        Ok((audio.to_vec(), duration))
    }
}

// ---- kokoro-onnx's batching and trimming ------------------------------------------------

const SENTENCE_MARKS: &str = ".!?…";
const CLAUSE_MARKS: &str = ",;:";

fn atoms(p: &str, max: usize, level: usize, out: &mut Vec<String>) {
    let len = p.chars().count();
    if len <= max {
        if !p.is_empty() {
            out.push(p.to_string());
        }
        return;
    }
    for index in level..3 {
        let pieces: Vec<String> = split_at_boundary(p, index);
        if pieces.len() > 1 {
            for piece in pieces {
                atoms(piece.trim(), max, index + 1, out);
            }
            return;
        }
    }
    let chars: Vec<char> = p.chars().collect();
    for c in chars.chunks(max) {
        out.push(c.iter().collect());
    }
}

/// Split on whitespace after a sentence mark (0), a clause mark (1), or any whitespace (2).
fn split_at_boundary(p: &str, level: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut cur = String::new();
    let mut prev: Option<char> = None;
    let mut chars = p.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            let after_mark = match level {
                0 => prev.map(|x| SENTENCE_MARKS.contains(x)).unwrap_or(false),
                1 => prev.map(|x| CLAUSE_MARKS.contains(x)).unwrap_or(false),
                _ => true,
            };
            if after_mark {
                while chars.peek().map(|x| x.is_whitespace()).unwrap_or(false) {
                    chars.next();
                }
                pieces.push(std::mem::take(&mut cur));
                prev = None;
                continue;
            }
        }
        cur.push(c);
        prev = Some(c);
    }
    pieces.push(cur);
    pieces
}

fn pack(lengths: &[usize], limit: usize) -> Vec<(usize, usize)> {
    let mut batches = Vec::new();
    let (mut start, mut size) = (0usize, 0usize);
    for (index, &length) in lengths.iter().enumerate() {
        let candidate = if index == start { length } else { size + 1 + length };
        if candidate > limit && index > start {
            batches.push((start, index));
            start = index;
            size = length;
        } else {
            size = candidate;
        }
    }
    if !lengths.is_empty() {
        batches.push((start, lengths.len()));
    }
    batches
}

/// Balanced batches of at most 510 phonemes, cut at the gentlest boundary.
pub fn split_phonemes(phonemes: &str) -> Vec<String> {
    let mut a = Vec::new();
    atoms(phonemes.trim(), MAX_PHONEMES, 0, &mut a);
    if a.is_empty() {
        return vec![];
    }
    let lengths: Vec<usize> = a.iter().map(|x| x.chars().count()).collect();
    let fewest = pack(&lengths, MAX_PHONEMES).len();
    let (mut low, mut high) = (*lengths.iter().max().unwrap(), MAX_PHONEMES);
    while low < high {
        let middle = (low + high) / 2;
        if pack(&lengths, middle).len() <= fewest { high = middle } else { low = middle + 1 }
    }
    pack(&lengths, low).into_iter().map(|(s, e)| a[s..e].join(" ")).collect()
}

fn pause_after(batch: &str) -> f32 {
    match batch.trim_end().chars().last() {
        Some(c) if SENTENCE_MARKS.contains(c) => 0.25,
        Some(c) if CLAUSE_MARKS.contains(c) => 0.1,
        _ => 0.0,
    }
}

/// librosa.effects.trim(top_db=60, frame 2048, hop 512), as kokoro-onnx ships it.
pub fn librosa_trim(y: &[f32]) -> &[f32] { let (a, b) = librosa_span(y); &y[a..b] }

fn librosa_span(y: &[f32]) -> (usize, usize) {
    const FRAME: usize = 2048;
    const HOP: usize = 512;
    if y.is_empty() {
        return (0, 0);
    }
    let frames = 1 + y.len() / HOP;
    let rms: Vec<f32> = (0..frames)
        .map(|f| {
            let start = (f * HOP) as isize - (FRAME / 2) as isize;
            let mut sum = 0f64;
            for k in 0..FRAME as isize {
                let i = start + k;
                if i >= 0 && (i as usize) < y.len() {
                    let v = y[i as usize] as f64;
                    sum += v * v;
                }
            }
            (sum / FRAME as f64).sqrt() as f32
        })
        .collect();
    let peak = rms.iter().cloned().fold(0f32, f32::max).max(1e-5);
    let db = |x: f32| 20.0 * (x.max(1e-5) / peak).log10();
    let loud: Vec<usize> = (0..frames).filter(|&f| db(rms[f]) > -60.0).collect();
    match (loud.first(), loud.last()) {
        (Some(&a), Some(&b)) => ((a * HOP).min(y.len()), ((b + 1) * HOP).min(y.len())),
        _ => (0, 0),
    }
}

/// kokoro-onnx's pauses.insert: top up the silence after each mark to 0.25 s
/// (sentence) or 0.1 s (clause), splicing only inside a gap the model left.
fn insert_pauses(audio: Vec<f32>, marks: &[(char, f64)]) -> Vec<f32> {
    const FRAME_S: f64 = 0.01;
    let frame = (FRAME_S * SAMPLE_RATE as f64) as usize;
    let reach = (0.15 / FRAME_S) as isize;
    let usable = audio.len() / frame;
    if usable == 0 || marks.is_empty() {
        return audio;
    }
    let loud: Vec<f64> = (0..usable).map(|f| (audio[f * frame..(f + 1) * frame].iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / frame as f64).sqrt()).collect();
    let limit = loud.iter().cloned().fold(0.0, f64::max) * 10f64.powf(-40.0 / 20.0);
    let quiet: Vec<bool> = loud.iter().map(|l| *l <= limit).collect();
    let mut out = Vec::with_capacity(audio.len() + SAMPLE_RATE as usize);
    let mut cut = 0usize;
    for &(mark, end) in marks {
        let target = if SENTENCE_MARKS.contains(mark) { 0.25 } else if CLAUSE_MARKS.contains(mark) { 0.1 } else { continue };
        let at = ((end * SAMPLE_RATE as f64) as usize / frame) as isize;
        let mut order: Vec<isize> = (at - reach..=at + reach).collect();
        order.sort_by_key(|i| (i - at).abs());
        let Some(inside) = order.into_iter().find(|&i| i >= 0 && (i as usize) < quiet.len() && quiet[i as usize]) else { continue };
        let (mut start, mut last) = (inside as usize, inside as usize);
        while start > 0 && quiet[start - 1] { start -= 1 }
        while last + 1 < quiet.len() && quiet[last + 1] { last += 1 }
        let length = last - start + 1;
        let missing = target - length as f64 * FRAME_S;
        if missing <= 0.0 {
            continue;
        }
        let middle = (start + length / 2) * frame;
        if middle < cut {
            continue;
        }
        out.extend_from_slice(&audio[cut..middle]);
        out.extend(std::iter::repeat(0.0).take((missing * SAMPLE_RATE as f64) as usize));
        cut = middle;
    }
    if cut == 0 && out.is_empty() {
        return audio;
    }
    out.extend_from_slice(&audio[cut..]);
    out
}

/// BabySitter's own trim: drop Kokoro's padding and keep a short breath.
pub fn trim_edges(samples: &[f32], rate: u32, lead_ms: u64, tail_ms: u64) -> &[f32] {
    let count = samples.len();
    if count == 0 || rate == 0 {
        return samples;
    }
    let threshold = 0.02f32;
    let window = count.min((rate as f64 * 0.9) as usize);
    let Some(start) = samples[..window].iter().position(|v| v.abs() > threshold) else { return samples };
    let tail_from = (count - window).max(start);
    let end = samples[tail_from..].iter().rposition(|v| v.abs() > threshold).map(|i| tail_from + i + 1).unwrap_or(count);
    let start = start.saturating_sub((rate as u64 * lead_ms / 1000) as usize);
    let end = (end + (rate as u64 * tail_ms / 1000) as usize).min(count);
    if end - start < ((rate / 20) as usize).max(1) {
        return samples;
    }
    &samples[start..end]
}

/// One piece of text as 24 kHz audio, the way kokoro-onnx's create() makes it.
pub fn render(text: &str, voice: &str, speed: f32) -> Result<Vec<f32>, String> {
    load()?;
    let mut guard = ENGINE.lock();
    let engine = guard.as_mut().ok_or("Heart and Sarah isn't loaded.")?;
    let style = engine.style(voice)?;
    let phonemes = crate::phonemes::phonemize(text, lang(voice), &engine.vocab)?;
    let phonemes = phonemes.split_whitespace().collect::<Vec<_>>().join(" ");
    let batches = split_phonemes(&phonemes);
    if batches.is_empty() {
        return Ok(vec![]);
    }
    let mut audio = Vec::new();
    let mut marks: Vec<(char, f64)> = Vec::new(); // each phoneme and when it ends, in seconds
    let last = batches.len() - 1;
    for (i, batch) in batches.iter().enumerate() {
        let known: Vec<char> = batch.chars().filter(|c| engine.vocab.contains_key(c)).collect();
        let tokens: Vec<i64> = known.iter().map(|c| engine.vocab[c]).collect();
        if tokens.is_empty() {
            continue;
        }
        let (raw, duration) = engine.infer(&tokens, &style, speed)?;
        let (head, tail) = librosa_span(&raw);
        let offset = audio.len();
        if !duration.is_empty() {
            // Token edges in samples (kokoro-onnx's token_edges, the leading pad dropped).
            let total: i64 = duration.iter().sum();
            let scale = raw.len() as f64 / total.max(1) as f64;
            let mut acc = 0i64;
            let mut edges = vec![0i64];
            for d in &duration { acc += d; edges.push(((acc as f64) * scale).round() as i64); }
            let edges: Vec<i64> = edges[1..].iter().map(|e| (e - head as i64).clamp(0, (tail - head) as i64)).collect();
            for (k, c) in known.iter().enumerate() {
                if k + 1 < edges.len() {
                    marks.push((*c, (edges[k + 1] as usize + offset) as f64 / SAMPLE_RATE as f64));
                }
            }
        }
        audio.extend_from_slice(&raw[head..tail]);
        if i < last {
            audio.extend(std::iter::repeat(0.0).take((pause_after(batch) * SAMPLE_RATE as f32) as usize));
        }
    }
    Ok(insert_pauses(audio, &marks))
}

// ---- playback -------------------------------------------------------------------------

/// One output stream kept open for a whole reply, fed in small blocks.
struct Player {
    _stream: Option<cpal::Stream>, // None: BABYSITTER_SILENT_AUDIO, the sound is timed but not played
    queue: Arc<Mutex<VecDeque<f32>>>,
    rate: u32,
    channels: usize,
}

// The stream is only touched from the thread that owns the Player.
unsafe impl Send for Player {}

impl Player {
    fn open() -> Result<Player, String> {
        if std::env::var("BABYSITTER_SILENT_AUDIO").map(|v| v == "1").unwrap_or(false) {
            return Ok(Player { _stream: None, queue: Arc::new(Mutex::new(VecDeque::new())), rate: SAMPLE_RATE, channels: 1 });
        }
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or("No speakers or headphones were found.")?;
        let config = device.default_output_config().map_err(|e| format!("The speakers could not be opened ({e})."))?;
        let rate = config.sample_rate().0;
        let channels = config.channels() as usize;
        let queue: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::new()));
        let q = queue.clone();
        let err = |e| crate::logsetup::error(format!("Speakers: {e}"));
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config.into(),
                move |out: &mut [f32], _| {
                    let mut q = q.lock();
                    for s in out.iter_mut() { *s = q.pop_front().unwrap_or(0.0) }
                },
                err,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_output_stream(
                &config.into(),
                move |out: &mut [i16], _| {
                    let mut q = q.lock();
                    for s in out.iter_mut() { *s = (q.pop_front().unwrap_or(0.0).clamp(-1.0, 1.0) * 32767.0) as i16 }
                },
                err,
                None,
            ),
            f => return Err(format!("The speakers use a sample format BabySitter can't write ({f:?}).")),
        }
        .map_err(|e| format!("The speakers could not be opened ({e})."))?;
        stream.play().map_err(|e| format!("The speakers could not start ({e})."))?;
        Ok(Player { _stream: Some(stream), queue, rate, channels })
    }

    /// Play mono audio made at `from` Hz. False when stopped before the end.
    fn play(&self, samples: &[f32], from: u32, stopped: &dyn Fn() -> bool) -> bool {
        if self._stream.is_none() {
            // Silent test playback: take as long as the sound would, and log it.
            let ms = samples.len() as u64 * 1000 / from as u64;
            crate::logsetup::info(format!("Silent playback: {:.2} s", ms as f64 / 1000.0));
            let end = std::time::Instant::now() + Duration::from_millis(ms);
            while std::time::Instant::now() < end {
                if stopped() { return false; }
                std::thread::sleep(Duration::from_millis(10));
            }
            return true;
        }
        let mono = crate::hearing::resample(samples, from, self.rate);
        let block = (self.rate as usize / 100).max(1); // 10 ms
        for chunk in mono.chunks(block) {
            loop {
                if stopped() {
                    self.queue.lock().clear();
                    return false;
                }
                if self.queue.lock().len() < block * self.channels * 6 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            crate::turntaking::publish_playback(chunk);
            let mut q = self.queue.lock();
            for s in chunk {
                for _ in 0..self.channels {
                    q.push_back(*s);
                }
            }
        }
        // Let the last blocks play out.
        while !self.queue.lock().is_empty() {
            if stopped() {
                self.queue.lock().clear();
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }
}

/// Play a saved clip (a filler line). False when stopped or no speakers.
pub fn play_clip(samples: &[f32], rate: u32, stopped: &dyn Fn() -> bool) -> bool {
    match Player::open() {
        Ok(p) => p.play(samples, rate, stopped),
        Err(_) => false,
    }
}

/// Say the pieces in order with a Kokoro voice. Ok(true) when all were said, Ok(false)
/// when stopped. Err only when nothing could be said, so the caller can fall back.
pub fn speak(pieces: &[String], voice: &str, speed_percent: i64, pitch: i64, stopped: Arc<dyn Fn() -> bool + Send + Sync>, phrase: &dyn Fn(&str)) -> Result<bool, String> {
    let (speed_factor, pause_factor) = cadence(voice);
    let speed = (speed_percent as f64 / 100.0 * speed_factor).clamp(0.5, 2.0) as f32;
    let rate = if pitch.abs() < 2 { SAMPLE_RATE } else { ((SAMPLE_RATE as f64) * 2f64.powf(pitch as f64 / 12.0)).clamp(8000.0, 48000.0) as u32 };
    let v = voice.to_string();
    let make: RenderFn = Box::new(move |piece: &str| render(piece, &v, speed).map(|a| (a, SAMPLE_RATE)));
    speak_rendered(pieces, make, pause_factor, Some(rate), stopped, phrase)
}

/// Makes one piece's sound: (samples, their rate).
pub type RenderFn = Box<dyn Fn(&str) -> Result<(Vec<f32>, u32), String> + Send>;

/// The one player for every processor and natural voice (_play_sequence): a helper thread
/// makes the next piece while this one plays. `play_rate` overrides the rate it is played at
/// (Kokoro's pitch). Ok(true) when all was said; Err only when nothing could be said.
pub fn speak_rendered(pieces: &[String], make: RenderFn, pause_factor: f64, play_rate: Option<u32>, stopped: Arc<dyn Fn() -> bool + Send + Sync>, phrase: &dyn Fn(&str)) -> Result<bool, String> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(String, Vec<f32>, u32), String>>(2);
    let done = Arc::new(AtomicBool::new(false));
    let (owned, d, s) = (pieces.to_vec(), done.clone(), stopped.clone());
    std::thread::spawn(move || {
        for piece in owned {
            if d.load(Ordering::SeqCst) || s() {
                break;
            }
            let item = make(&piece).map(|(audio, r)| {
                let tail = (crate::speech::pause_ms(&piece) as f64 * pause_factor) as u64;
                let trimmed = trim_edges(&audio, r, 40, tail).to_vec();
                (piece, trimmed, r)
            });
            let failed = item.is_err();
            if tx.send(item).is_err() || failed {
                break;
            }
        }
    });
    let mut player: Option<Player> = None;
    let mut said_any = false;
    let asked = std::time::Instant::now();
    let result = loop {
        let item = match rx.recv() {
            Ok(i) => i,
            Err(_) => break Ok(true),
        };
        let (piece, audio, made_at) = match item {
            Ok(x) => x,
            Err(e) if !said_any => break Err(e),
            Err(e) => {
                crate::logsetup::error(format!("The voice could not say a sentence ({e})."));
                break Ok(false);
            }
        };
        if stopped() {
            break Ok(false);
        }
        if player.is_none() {
            match Player::open() {
                Ok(p) => player = Some(p),
                Err(e) => break if said_any { Ok(false) } else { Err(e) },
            }
        }
        if !said_any {
            crate::logsetup::info(format!("Natural voice: first words after {:.2} s", asked.elapsed().as_secs_f64()));
        }
        said_any = true;
        if !player.as_ref().unwrap().play(&audio, play_rate.unwrap_or(made_at), &*stopped) {
            break Ok(false);
        }
        phrase(&piece);
    };
    done.store(true, Ordering::SeqCst);
    while rx.try_recv().is_ok() {}
    result
}

#[cfg(test)]
mod tests {
    #[test]
    fn batches_and_trims() {
        assert_eq!(super::split_phonemes("a. b, c"), vec!["a. b, c"]);
        let long = "wˈʌn. ".repeat(200);
        let b = super::split_phonemes(&long);
        assert!(b.len() == 3 && b.iter().all(|x| x.chars().count() <= 510), "{:?}", b.iter().map(|x| x.len()).collect::<Vec<_>>());
        // Python's rule: silence is trimmed when the sound starts within 0.9 s and ends within the last 0.9 s.
        let mut audio = vec![0.0f32; 12000];
        audio.extend(std::iter::repeat(0.5).take(12000));
        audio.extend(vec![0.0f32; 12000]);
        let t = super::trim_edges(&audio, 24000, 40, 180);
        assert_eq!(t.len(), 12000 + 960 + 4320);
    }

    #[test]
    fn renders_heart_and_sarah() {
        // Uses the real model files when this PC has them; nothing is played.
        let real = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("BabySitter");
        if !real.join("models/kokoro/kokoro-v1.0.onnx").is_file() {
            eprintln!("no Kokoro here; skipped");
            return;
        }
        std::env::set_var("BABYSITTER_MODELS_DIR", &real);
        let t = std::time::Instant::now();
        let first = super::render("Fresh start, I kept the important bits.", super::DEFAULT_VOICE, 1.05).unwrap();
        let load = t.elapsed();
        let t = std::time::Instant::now();
        let second = super::render("It's 10:56 AM on Saturday, December 5.", super::DEFAULT_VOICE, 1.05).unwrap();
        eprintln!("first {:.2} s of audio (with loading {:?}); second {:.2} s of audio in {:?}", first.len() as f64 / 24000.0, load, second.len() as f64 / 24000.0, t.elapsed());
        if let Ok(dir) = std::env::var("KOKORO_DUMP") {
            for (i, a) in [&first, &second].iter().enumerate() {
                let pcm: Vec<u8> = a.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
                std::fs::write(format!("{dir}/rs{i}.pcm"), pcm).unwrap();
            }
        }
        assert!(first.len() > 24000 && second.len() > 24000);
        assert!(second.iter().any(|v| v.abs() > 0.05));
    }
}
