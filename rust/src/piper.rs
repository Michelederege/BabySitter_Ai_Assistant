//! Piper voices (VITS), on the processor through ONNX Runtime, as piper-tts 1.8 makes them:
//! espeak-ng's IPA for each clause, Piper's phoneme ids, then one model run per sentence.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::Path;

pub struct Voice {
    session: ort::session::Session,
    espeak_voice: String,
    id_map: HashMap<String, Vec<i64>>,
    noise_scale: f32,
    length_scale: f32,
    noise_w: f32,
    speakers: u32,
    pub rate: u32,
}

static LOADED: Mutex<Vec<(String, Voice)>> = Mutex::new(Vec::new());

pub fn release() { LOADED.lock().clear(); }

fn load(pack_id: &str) -> Result<Voice, String> {
    crate::kokoro::ort_ready()?;
    let dir = crate::packs::verify(pack_id)?;
    let model = crate::packs::find(&dir, "*.onnx")?;
    let config_path = model.with_file_name(format!("{}.json", model.file_name().unwrap().to_string_lossy()));
    let config: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&config_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let session = ort::session::Session::builder()
        .and_then(|b| b.with_intra_threads(crate::kokoro::threads()))
        .and_then(|b| b.with_inter_threads(1))
        .and_then(|b| b.with_intra_op_spinning(false))
        .and_then(|b| b.commit_from_file(&model))
        .map_err(|e| format!("That Piper voice could not load ({e})."))?;
    Ok(voice_from(session, &config))
}

fn voice_from(session: ort::session::Session, config: &serde_json::Value) -> Voice {
    let f = |k: &str, d: f64| config["inference"][k].as_f64().unwrap_or(d) as f32;
    let id_map = config["phoneme_id_map"]
        .as_object()
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_array().map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default())).collect())
        .unwrap_or_default();
    Voice {
        session,
        espeak_voice: config["espeak"]["voice"].as_str().unwrap_or("en-us").to_string(),
        id_map,
        noise_scale: f("noise_scale", 0.667),
        length_scale: f("length_scale", 1.0),
        noise_w: f("noise_w", 0.8),
        speakers: config["num_speakers"].as_u64().unwrap_or(1) as u32,
        rate: config["audio"]["sample_rate"].as_u64().unwrap_or(22050) as u32,
    }
}

/// Text to phonemes grouped by sentence (EspeakPhonemizer.phonemize, without vowel clusters).
pub fn phonemize(text: &str, voice: &str) -> Result<Vec<Vec<String>>, String> {
    static LANG: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"\([^)]+\)").unwrap());
    let mut all = Vec::new();
    let mut sentence: Vec<String> = Vec::new();
    for (phonemes, term, end) in crate::phonemes::piper_clauses(text, voice)? {
        let mut p = LANG.replace_all(&phonemes, "").to_string();
        p.push_str(&term);
        if [",", ":", ";"].contains(&term.as_str()) {
            p.push(' ');
        }
        sentence.extend(nfd(&p).chars().map(|c| c.to_string()));
        if end {
            all.push(std::mem::take(&mut sentence));
        }
    }
    if !sentence.is_empty() {
        all.push(sentence);
    }
    Ok(all)
}

fn nfd(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfd().collect()
}

/// Phonemes to ids: ^ _ then each phoneme followed by _, then $ (phoneme_ids.phonemes_to_ids).
pub fn ids(phonemes: &[String], map: &HashMap<String, Vec<i64>>) -> Vec<i64> {
    let get = |k: &str| map.get(k).cloned().unwrap_or_default();
    let mut out = get("^");
    out.extend(get("_"));
    for p in phonemes {
        let Some(v) = map.get(p) else { continue };
        out.extend(v);
        out.extend(get("_"));
    }
    out.extend(get("$"));
    out
}

impl Voice {
    fn sentence(&mut self, ids: Vec<i64>, length_scale: f32, speaker: Option<i64>) -> Result<Vec<f32>, String> {
        use ort::value::Tensor;
        let err = |e: ort::Error| format!("Piper could not make the sound ({e}).");
        let n = ids.len();
        let input = Tensor::from_array(([1usize, n], ids)).map_err(err)?;
        let lengths = Tensor::from_array(([1usize], vec![n as i64])).map_err(err)?;
        let scales = Tensor::from_array(([3usize], vec![self.noise_scale, length_scale, self.noise_w])).map_err(err)?;
        let out = if self.speakers > 1 {
            let sid = Tensor::from_array(([1usize], vec![speaker.unwrap_or(0)])).map_err(err)?;
            self.session.run(ort::inputs!["input" => input, "input_lengths" => lengths, "scales" => scales, "sid" => sid].map_err(err)?).map_err(err)?
        } else {
            self.session.run(ort::inputs!["input" => input, "input_lengths" => lengths, "scales" => scales].map_err(err)?).map_err(err)?
        };
        let (_, audio) = out[0].try_extract_raw_tensor::<f32>().map_err(err)?;
        // normalize_audio: scaled to the full range, as piper does by default.
        let peak = audio.iter().fold(0f32, |m, v| m.max(v.abs()));
        Ok(if peak < 1e-8 { vec![0.0; audio.len()] } else { audio.iter().map(|v| v / peak).collect() })
    }

    /// All sentences of one piece, joined. Piper's length scale is the inverse of speed.
    pub fn synthesize(&mut self, text: &str, speed: f32, speaker: Option<i64>) -> Result<Vec<f32>, String> {
        let length = 1.0 / speed.max(0.5);
        let mut audio = Vec::new();
        for sentence in phonemize(text, &self.espeak_voice)? {
            if sentence.is_empty() {
                continue;
            }
            let ids = ids(&sentence, &self.id_map);
            audio.extend(self.sentence(ids, length, speaker)?);
        }
        Ok(audio)
    }
}

/// One piece in a Piper voice: (samples, rate). The pack loads on first use.
pub fn render(pack_id: &str, speaker: &str, text: &str, speed: f32) -> Result<(Vec<f32>, u32), String> {
    let mut loaded = LOADED.lock();
    if !loaded.iter().any(|(id, _)| id == pack_id) {
        let started = std::time::Instant::now();
        let v = load(pack_id)?;
        crate::logsetup::info(format!("Piper {pack_id} loaded in {:.1} s", started.elapsed().as_secs_f64()));
        loaded.push((pack_id.to_string(), v));
    }
    let voice = &mut loaded.iter_mut().find(|(id, _)| id == pack_id).unwrap().1;
    let sid = speaker.parse::<i64>().ok();
    let audio = voice.synthesize(text, speed, sid)?;
    Ok((audio, voice.rate))
}

#[allow(dead_code)]
pub fn config_path_for(model: &Path) -> std::path::PathBuf { model.with_file_name(format!("{}.json", model.file_name().unwrap().to_string_lossy())) }

#[cfg(test)]
mod tests {
    /// Clauses and ids match piper-tts 1.8 on the same sentences (tools/piper_cases.py).
    #[test]
    fn matches_python() {
        if crate::phonemes::espeak_folder().is_none() {
            eprintln!("skipped: no espeak");
            return;
        }
        let rows: Vec<serde_json::Value> = serde_json::from_str(include_str!("../testdata/piper_cases.json")).unwrap();
        let map: std::collections::HashMap<String, Vec<i64>> = {
            let cfg: serde_json::Value = serde_json::from_str(include_str!("../testdata/piper_id_map.json")).unwrap();
            cfg.as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect())).collect()
        };
        let (mut bad_clauses, mut bad_ids) = (0, 0);
        for r in &rows {
            let (voice, text) = (r["voice"].as_str().unwrap(), r["text"].as_str().unwrap());
            let got = crate::phonemes::piper_clauses(text, voice).unwrap();
            let got_json: Vec<serde_json::Value> = got.iter().map(|(p, t, e)| serde_json::json!([p, t, e])).collect();
            // piper-tts 1.8's own espeak build adds a glide mark (ʲ) between some words; the voices
            // were trained before it, so it is left out here. Everything else must match.
            let want = serde_json::from_str::<serde_json::Value>(&r["clauses"].to_string().replace('ʲ', "")).unwrap();
            if serde_json::Value::Array(got_json.clone()) != want {
                bad_clauses += 1;
                if bad_clauses <= 12 {
                    eprintln!("{voice} {text:?}\n  python {}\n  rust   {}", r["clauses"], serde_json::Value::Array(got_json));
                }
            }
            let sentences = super::phonemize(text, voice).unwrap();
            let ids: Vec<Vec<i64>> = sentences.iter().map(|s| super::ids(s, &map)).collect();
            let want_ids: Vec<Vec<String>> = serde_json::from_value::<Vec<Vec<String>>>(r["sentences"].clone()).unwrap()
                .into_iter().map(|s| s.into_iter().filter(|p| p != "ʲ").collect()).collect();
            if ids != want_ids.iter().map(|s| super::ids(s, &map)).collect::<Vec<_>>() {
                bad_ids += 1;
            }
        }
        eprintln!("{} rows: {bad_clauses} clause lists differ, {bad_ids} id lists differ", rows.len());
        assert_eq!(bad_ids, 0);
        assert_eq!(bad_clauses, 0);
    }
}

#[cfg(test)]
mod sound {
    /// The user's own Piper packs, when present: about as long as piper-tts makes them
    /// (77,568 and 54,016 samples for this line; VITS adds a little randomness).
    #[test]
    fn renders_real_packs() {
        let root = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("BabySitter");
        if !root.join("models/packs/piper-jenny/pack-manifest.json").is_file() || crate::kokoro::ort_ready().is_err() {
            eprintln!("skipped: no Piper pack here");
            return;
        }
        std::env::set_var("BABYSITTER_MODELS_DIR", &root);
        for (pack, speaker, python) in [("piper-jenny", "", 77568f32), ("piper-vctk", "1", 54016f32)] {
            let t = std::time::Instant::now();
            let (audio, rate) = super::render(pack, speaker, "Hello there, how are you today? I kept the important bits.", 1.05).unwrap();
            eprintln!("{pack}: {} samples at {rate} in {:?}", audio.len(), t.elapsed());
            assert_eq!(rate, 22050);
            let ratio = audio.len() as f32 / python;
            assert!((0.85..1.15).contains(&ratio), "{pack} length ratio {ratio}");
            assert!(audio.iter().any(|v| v.abs() > 0.5));
        }
        super::release();
    }
}
