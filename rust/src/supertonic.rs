//! Supertonic voices (supertonic 1.3.1, the "supertonic-3" model), on the processor through
//! ONNX Runtime: text clean-up, the duration predictor, the text encoder, eight steps of the
//! vector estimator from random noise, then the vocoder. 44.1 kHz.

use once_cell::sync::Lazy;
use parking_lot::Mutex;
use regex::Regex;

const TOTAL_STEPS: usize = 8;
const MAX_CHUNK: usize = 300;
const SILENCE_SECONDS: f32 = 0.3;

struct Engine {
    dp: ort::session::Session,
    text_enc: ort::session::Session,
    vector_est: ort::session::Session,
    vocoder: ort::session::Session,
    indexer: Vec<i64>,
    sample_rate: u32,
    base_chunk: usize,
    compress: usize,
    latent_dim: usize,
    styles: std::collections::HashMap<String, Style>,
    dir: std::path::PathBuf,
}

#[derive(Clone)]
struct Style {
    ttl: (Vec<usize>, Vec<f32>),
    dp: (Vec<usize>, Vec<f32>),
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

pub fn release() { *ENGINE.lock() = None; }

// ---- text (core.UnicodeProcessor._preprocess_text) ------------------------------------

static EMOJI: Lazy<Regex> = Lazy::new(|| {
    Regex::new("[\u{1f600}-\u{1f64f}\u{1f300}-\u{1f5ff}\u{1f680}-\u{1f6ff}\u{1f700}-\u{1f77f}\u{1f780}-\u{1f7ff}\u{1f800}-\u{1f8ff}\u{1f900}-\u{1f9ff}\u{1fa00}-\u{1fa6f}\u{1fa70}-\u{1faff}\u{2600}-\u{26ff}\u{2700}-\u{27bf}\u{1f1e6}-\u{1f1ff}]+").unwrap()
});
static SPECIAL: Lazy<Regex> = Lazy::new(|| Regex::new(r"[♥☆♡©\\]").unwrap());
static SPACES: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
static ENDING: Lazy<Regex> = Lazy::new(|| Regex::new(r#"[.!?;:,'")\]}…。」』】〉》›»]$"#).unwrap());

const SYMBOLS: &[(&str, &str)] = &[
    ("\u{2013}", "-"), ("\u{2011}", "-"), ("\u{2014}", "-"), ("\u{00af}", " "), ("_", " "), ("\u{201c}", "\""), ("\u{201d}", "\""),
    ("\u{2018}", "'"), ("\u{2019}", "'"), ("\u{00b4}", "'"), ("`", "'"), ("[", " "), ("]", " "), ("|", " "), ("/", " "), ("#", " "),
    ("→", " "), ("←", " "),
];

fn dedupe_quotes(text: &str) -> String {
    // (["'`])\1+ -> \1
    let mut out = String::with_capacity(text.len());
    let mut last: Option<char> = None;
    for c in text.chars() {
        if matches!(c, '"' | '\'' | '`') && last == Some(c) {
            continue;
        }
        out.push(c);
        last = Some(c);
    }
    out
}

pub fn preprocess(text: &str, lang: Option<&str>) -> String {
    use unicode_normalization::UnicodeNormalization;
    let mut t: String = text.nfkd().collect();
    t = EMOJI.replace_all(&t, "").to_string();
    for (a, b) in SYMBOLS {
        t = t.replace(a, b);
    }
    t = SPECIAL.replace_all(&t, "").to_string();
    for (a, b) in [("@", " at "), ("e.g.,", "for example, "), ("i.e.,", "that is, ")] {
        t = t.replace(a, b);
    }
    for (a, b) in [(" ,", ","), (" .", "."), (" !", "!"), (" ?", "?"), (" ;", ";"), (" :", ":"), (" '", "'")] {
        t = t.replace(a, b);
    }
    t = dedupe_quotes(&t);
    t = SPACES.replace_all(&t, " ").trim().to_string();
    if !ENDING.is_match(&t) {
        t.push('.');
    }
    match lang {
        Some(l) => format!("<{l}>{t}</{l}>"),
        None => t,
    }
}

/// Paragraphs, then sentences, packed into chunks of at most 300 characters (utils.chunk_text).
pub fn chunk_text(text: &str) -> Vec<String> {
    static PARA: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n\s*\n+").unwrap());
    static SENT: Lazy<fancy_regex::Regex> = Lazy::new(|| {
        fancy_regex::Regex::new(r"(?<!Mr\.)(?<!Mrs\.)(?<!Ms\.)(?<!Dr\.)(?<!Prof\.)(?<!Sr\.)(?<!Jr\.)(?<!Ph\.D\.)(?<!etc\.)(?<!e\.g\.)(?<!i\.e\.)(?<!vs\.)(?<!Inc\.)(?<!Ltd\.)(?<!Co\.)(?<!Corp\.)(?<!St\.)(?<!Ave\.)(?<!Blvd\.)(?<!\b[A-Z]\.)(?<=[.!?])\s+").unwrap()
    });
    let mut chunks = Vec::new();
    for para in PARA.split(text.trim()).map(str::trim).filter(|p| !p.is_empty()) {
        let mut current = String::new();
        let mut last = 0;
        let mut sentences = Vec::new();
        for m in SENT.find_iter(para).flatten() {
            sentences.push(&para[last..m.start()]);
            last = m.end();
        }
        sentences.push(&para[last..]);
        for s in sentences.into_iter().map(str::trim).filter(|s| !s.is_empty()) {
            if current.chars().count() + s.chars().count() + 1 <= MAX_CHUNK {
                if !current.is_empty() {
                    current.push(' ');
                }
                current.push_str(s);
            } else {
                if !current.is_empty() {
                    chunks.push(current.trim().to_string());
                }
                current = s.to_string();
            }
        }
        if !current.trim().is_empty() {
            chunks.push(current.trim().to_string());
        }
    }
    chunks
}

// ---- the engine -------------------------------------------------------------------------

fn session(path: &std::path::Path) -> Result<ort::session::Session, String> {
    ort::session::Session::builder()
        .and_then(|b| b.with_intra_threads(crate::kokoro::threads()))
        .and_then(|b| b.with_inter_threads(1))
        .and_then(|b| b.with_intra_op_spinning(false))
        .and_then(|b| b.commit_from_file(path))
        .map_err(|e| format!("Supertonic could not load ({e})."))
}

fn load() -> Result<Engine, String> {
    crate::kokoro::ort_ready()?;
    let dir = crate::packs::verify("supertonic")?;
    let onnx = dir.join("onnx");
    let cfg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(onnx.join("tts.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let indexer: Vec<i64> = serde_json::from_str(&std::fs::read_to_string(onnx.join("unicode_indexer.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let n = |a: &str, b: &str| cfg[a][b].as_u64().unwrap_or(0) as usize;
    Ok(Engine {
        dp: session(&onnx.join("duration_predictor.onnx"))?,
        text_enc: session(&onnx.join("text_encoder.onnx"))?,
        vector_est: session(&onnx.join("vector_estimator.onnx"))?,
        vocoder: session(&onnx.join("vocoder.onnx"))?,
        indexer,
        sample_rate: n("ae", "sample_rate") as u32,
        base_chunk: n("ae", "base_chunk_size"),
        compress: n("ttl", "chunk_compress_factor"),
        latent_dim: n("ttl", "latent_dim"),
        styles: Default::default(),
        dir,
    })
}

fn tensor_of(v: &serde_json::Value) -> Result<(Vec<usize>, Vec<f32>), String> {
    let dims: Vec<usize> = v["dims"].as_array().ok_or("A voice style is damaged.")?.iter().map(|d| d.as_u64().unwrap_or(0) as usize).collect();
    let mut flat = Vec::new();
    fn walk(v: &serde_json::Value, out: &mut Vec<f32>) {
        match v {
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            serde_json::Value::Number(n) => out.push(n.as_f64().unwrap_or(0.0) as f32),
            _ => {}
        }
    }
    walk(&v["data"], &mut flat);
    if flat.len() != dims.iter().product::<usize>() {
        return Err("A voice style is damaged.".into());
    }
    Ok((dims, flat))
}

/// Standard normal noise (Box-Muller), as numpy's randn gives.
fn randn(n: usize) -> Vec<f32> {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    (0..n)
        .map(|_| {
            let u1: f64 = rng.gen_range(f64::EPSILON..1.0);
            let u2: f64 = rng.gen();
            ((-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()) as f32
        })
        .collect()
}

impl Engine {
    fn style(&mut self, name: &str) -> Result<Style, String> {
        if let Some(s) = self.styles.get(name) {
            return Ok(s.clone());
        }
        if !name.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err("That Supertonic voice isn't known.".into());
        }
        let path = self.dir.join("voice_styles").join(format!("{name}.json"));
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).map_err(|_| format!("Supertonic has no voice called {name}."))?).map_err(|e| e.to_string())?;
        let s = Style { ttl: tensor_of(&v["style_ttl"])?, dp: tensor_of(&v["style_dp"])? };
        self.styles.insert(name.to_string(), s.clone());
        Ok(s)
    }

    fn chunk(&mut self, text: &str, style: &Style, speed: f32) -> Result<Vec<f32>, String> {
        use ort::value::Tensor;
        let err = |e: ort::Error| format!("Supertonic could not make the sound ({e}).");
        let prepared = preprocess(text, Some("en"));
        // Characters the model has no index for are left out instead of refusing the sentence.
        let ids: Vec<i64> = prepared.chars().filter_map(|c| self.indexer.get(c as usize).copied()).filter(|&i| i >= 0).collect();
        let n = ids.len().max(1);
        let ids = if ids.is_empty() { vec![0] } else { ids };
        let mask = vec![1f32; n];
        let t = |dims: &[usize], v: Vec<f32>| Tensor::from_array((dims.to_vec(), v));
        let ids_t = |ids: &Vec<i64>| Tensor::from_array(([1usize, n], ids.clone()));
        let dur = {
            let out = self
                .dp
                .run(ort::inputs!["text_ids" => ids_t(&ids)?, "style_dp" => t(&style.dp.0, style.dp.1.clone())?, "text_mask" => t(&[1, 1, n], mask.clone())?].map_err(err)?)
                .map_err(err)?;
            let (_, d) = out[0].try_extract_raw_tensor::<f32>().map_err(err)?;
            d.first().copied().unwrap_or(0.5) / speed
        };
        let (emb_shape, emb) = {
            let out = self
                .text_enc
                .run(ort::inputs!["text_ids" => ids_t(&ids)?, "style_ttl" => t(&style.ttl.0, style.ttl.1.clone())?, "text_mask" => t(&[1, 1, n], mask.clone())?].map_err(err)?)
                .map_err(err)?;
            let (shape, e) = out[0].try_extract_raw_tensor::<f32>().map_err(err)?;
            (shape.iter().map(|&d| d as usize).collect::<Vec<_>>(), e.to_vec())
        };
        // sample_noisy_latent
        let sr = self.sample_rate as f32;
        let chunk = (self.base_chunk * self.compress) as f32;
        let latent_len = (((dur * sr) + chunk - 1.0) / chunk) as usize;
        let wav_len = (dur * sr) as i64;
        let latent_used = ((wav_len + chunk as i64 - 1) / chunk as i64) as usize;
        let ldim = self.latent_dim * self.compress;
        let latent_mask: Vec<f32> = (0..latent_len).map(|i| if i < latent_used { 1.0 } else { 0.0 }).collect();
        let mut xt = randn(ldim * latent_len);
        for row in xt.chunks_mut(latent_len) {
            for (x, m) in row.iter_mut().zip(&latent_mask) {
                *x *= m;
            }
        }
        for step in 0..TOTAL_STEPS {
            let out = self
                .vector_est
                .run(
                    ort::inputs![
                        "noisy_latent" => t(&[1, ldim, latent_len], xt)?,
                        "text_emb" => t(&emb_shape, emb.clone())?,
                        "style_ttl" => t(&style.ttl.0, style.ttl.1.clone())?,
                        "text_mask" => t(&[1, 1, n], mask.clone())?,
                        "latent_mask" => t(&[1, 1, latent_len], latent_mask.clone())?,
                        "current_step" => t(&[1], vec![step as f32])?,
                        "total_step" => t(&[1], vec![TOTAL_STEPS as f32])?
                    ]
                    .map_err(err)?,
                )
                .map_err(err)?;
            let (_, next) = out[0].try_extract_raw_tensor::<f32>().map_err(err)?;
            xt = next.to_vec();
        }
        let out = self.vocoder.run(ort::inputs!["latent" => t(&[1, ldim, latent_len], xt)?].map_err(err)?).map_err(err)?;
        let (_, wav) = out[0].try_extract_raw_tensor::<f32>().map_err(err)?;
        Ok(wav.to_vec())
    }
}

/// One piece in a Supertonic voice: (samples, rate). Speed is kept inside 0.7 to 2.0.
pub fn render(style: &str, text: &str, speed: f32) -> Result<(Vec<f32>, u32), String> {
    let mut guard = ENGINE.lock();
    if guard.is_none() {
        let started = std::time::Instant::now();
        *guard = Some(load()?);
        crate::logsetup::info(format!("Supertonic loaded in {:.1} s", started.elapsed().as_secs_f64()));
    }
    let engine = guard.as_mut().unwrap();
    let s = engine.style(style)?;
    let speed = speed.clamp(0.7, 2.0);
    let mut audio = Vec::new();
    let chunks = chunk_text(text);
    for (i, c) in chunks.iter().enumerate() {
        if i > 0 {
            audio.extend(std::iter::repeat(0.0).take((SILENCE_SECONDS * engine.sample_rate as f32) as usize));
        }
        audio.extend(engine.chunk(c, &s, speed)?);
    }
    Ok((audio, engine.sample_rate))
}

#[cfg(test)]
mod tests {
    /// Text clean-up and chunking match supertonic 1.3.1 (tools/supertonic_cases.py).
    #[test]
    fn matches_python() {
        let rows: Vec<serde_json::Value> = serde_json::from_str(include_str!("../testdata/supertonic_cases.json")).unwrap();
        let mut bad = 0;
        for r in &rows {
            let t = r["text"].as_str().unwrap();
            let p = super::preprocess(t, Some("en"));
            let c = super::chunk_text(t);
            if p != r["pre"].as_str().unwrap() || serde_json::json!(c) != r["chunks"] {
                bad += 1;
                if bad <= 10 {
                    eprintln!("{t:?}\n  python {} {}\n  rust   {p:?} {c:?}", r["pre"], r["chunks"]);
                }
            }
        }
        eprintln!("{} rows, {bad} differ", rows.len());
        assert_eq!(bad, 0);
    }

    /// The user's own Supertonic pack, when present: a line of plausible length.
    #[test]
    fn renders_real_pack() {
        let root = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("BabySitter");
        if !root.join("models/packs/supertonic/pack-manifest.json").is_file() || crate::kokoro::ort_ready().is_err() {
            eprintln!("skipped: no Supertonic pack here");
            return;
        }
        std::env::set_var("BABYSITTER_MODELS_DIR", &root);
        let t = std::time::Instant::now();
        let (audio, rate) = super::render("F1", "Hello there, how are you today? I kept the important bits.", 1.0).unwrap();
        let secs = audio.len() as f32 / rate as f32;
        eprintln!("supertonic: {secs:.2} s of audio at {rate} in {:?}", t.elapsed());
        assert_eq!(rate, 44100);
        assert!((1.5..8.0).contains(&secs));
        assert!(audio.iter().any(|v| v.abs() > 0.05));
        super::release();
    }
}
