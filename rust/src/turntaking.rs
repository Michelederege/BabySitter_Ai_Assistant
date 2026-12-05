//! Listening extras, each off until its setting is on (turntaking.py).
//!
//! The voice detector notices speech: Silero (through sherpa-onnx) when its checked file is
//! in models\silero, otherwise a quiet-versus-loud check. Smart Turn ends a long sentence
//! sooner and gives a short one longer. Echo subtraction takes the block BabySitter is
//! playing away from the microphone; talk-over only counts when that subtraction ran, so
//! the assistant's own voice cannot interrupt it. None of this uses the graphics card.

use parking_lot::Mutex;
use std::time::{Duration, Instant};

pub const SPEECH_RMS: f64 = 500.0;
/// A block older than this is not "what is playing now".
const FRESH: Duration = Duration::from_millis(300);

static LATEST: Mutex<Option<(Vec<i16>, Instant)>> = Mutex::new(None);

pub fn rms(pcm: &[i16]) -> f64 {
    if pcm.is_empty() {
        return 0.0;
    }
    (pcm.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>() / pcm.len() as f64).sqrt()
}

pub fn is_speech(pcm: &[i16]) -> bool {
    rms(pcm) >= SPEECH_RMS
}

/// The playing block, as int16 (preview_pcm: at most 1600 samples).
pub fn publish_playback(samples: &[f32]) {
    let pcm: Vec<i16> = samples.iter().take(1600).map(|v| (v * 32767.0).clamp(-32767.0, 32767.0) as i16).collect();
    *LATEST.lock() = Some((pcm, Instant::now()));
}

pub fn clear_playback() {
    *LATEST.lock() = None;
}

/// The block playing now, or empty when nothing played in the last 0.3 s.
pub fn latest_playback() -> Vec<i16> {
    match &*LATEST.lock() {
        Some((pcm, at)) if at.elapsed() <= FRESH => pcm.clone(),
        _ => Vec::new(),
    }
}

/// Subtract playback from the microphone. Length follows the microphone.
pub fn residual(mic: &[i16], playback: &[i16]) -> Vec<i16> {
    mic.iter()
        .enumerate()
        .map(|(i, &m)| (m as i32 - playback.get(i).copied().unwrap_or(0) as i32).clamp(-32768, 32767) as i16)
        .collect()
}

/// The chunk to recognize, and whether echo subtraction ran.
pub fn prepare_chunk(chunk: &[i16], echo_cancel: bool, playback: &[i16]) -> (Vec<i16>, bool) {
    if !echo_cancel || playback.is_empty() {
        return (chunk.to_vec(), false);
    }
    (residual(chunk, playback), true)
}

/// Count loud residual chunks; three in a row is talking over the voice.
pub fn barge_in(energy: f64, echo_applied: bool, talk_over: bool, hot: u32) -> (bool, u32) {
    if !talk_over || !echo_applied {
        return (false, 0);
    }
    let hot = if energy >= SPEECH_RMS { hot + 1 } else { 0 };
    (hot >= 3, hot)
}

/// Vosk endpointer delays for Smart Turn, or None to keep the listener's own.
pub fn endpoint_delays(smart_turn: bool, heard_words: usize) -> Option<(f32, f32, f32)> {
    if !smart_turn {
        return None;
    }
    Some(if heard_words >= 8 { (5.0, 0.28, 12.0) } else { (5.0, 0.55, 12.0) })
}

/// True when enabled listening should stop waiting for more of the question.
pub fn finished_by_silence(quiet_chunks: u32, heard_words: usize, smart_turn: bool, vad_enabled: bool) -> bool {
    if (!vad_enabled && !smart_turn) || heard_words == 0 {
        return false;
    }
    let need = if smart_turn && heard_words >= 8 { 2 } else if smart_turn { 4 } else { 5 };
    quiet_chunks >= need
}

// ---- the detector ---------------------------------------------------------------------

extern "C" {
    fn bs_vad_create(model: *const i8) -> *const std::ffi::c_void;
    fn bs_vad_speech(vad: *const std::ffi::c_void, samples: *const f32, n: i32) -> i32;
    fn bs_vad_free(vad: *const std::ffi::c_void);
}

pub enum Vad {
    Energy,
    Silero(*const std::ffi::c_void),
}

// Used only from the listening thread that made it.
unsafe impl Send for Vad {}

impl Vad {
    pub fn id(&self) -> &'static str {
        match self {
            Vad::Energy => "energy",
            Vad::Silero(_) => "silero",
        }
    }
    pub fn speech(&mut self, pcm: &[i16]) -> bool {
        match self {
            Vad::Energy => is_speech(pcm),
            Vad::Silero(p) => {
                let f: Vec<f32> = pcm.iter().map(|&s| s as f32 / 32768.0).collect();
                unsafe { bs_vad_speech(*p, f.as_ptr(), f.len() as i32) != 0 }
            }
        }
    }
}

impl Drop for Vad {
    fn drop(&mut self) {
        if let Vad::Silero(p) = self {
            unsafe { bs_vad_free(*p) };
        }
    }
}

pub fn silero_path() -> std::path::PathBuf {
    std::env::var("BABYSITTER_MODELS_DIR").ok().filter(|p| !p.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(crate::paths::data_dir).join("models").join("silero").join("silero_vad.onnx")
}

/// None when the setting is off. Silero when its file passes the check and loads; otherwise energy.
pub fn open_vad(enabled: bool) -> Option<Vad> {
    if !enabled {
        return None;
    }
    let path = silero_path();
    if !path.is_file() {
        return Some(Vad::Energy);
    }
    if let Err(e) = crate::security::require_loaded_file(crate::security::SILERO_MODEL_URL, &path) {
        crate::logsetup::info(format!("Silero not used: {e}"));
        return Some(Vad::Energy);
    }
    if crate::hearing::library().is_err() {
        return Some(Vad::Energy);
    }
    let c = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap_or_default();
    let p = unsafe { bs_vad_create(c.as_ptr()) };
    if p.is_null() { Some(Vad::Energy) } else { Some(Vad::Silero(p)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_rules_as_python() {
        assert_eq!(rms(&[3, 4]), (12.5f64).sqrt());
        assert_eq!(residual(&[100, -32768, 5], &[200, 10]), vec![-100, -32768, 5]);
        assert_eq!(prepare_chunk(&[1, 2], false, &[1]), (vec![1, 2], false));
        assert_eq!(prepare_chunk(&[1, 2], true, &[]), (vec![1, 2], false));
        assert_eq!(prepare_chunk(&[1, 2], true, &[1]), (vec![0, 2], true));
        let mut hot = 0;
        let mut tripped = false;
        for _ in 0..3 {
            (tripped, hot) = barge_in(900.0, true, true, hot);
        }
        assert!(tripped);
        assert_eq!(barge_in(900.0, false, true, 2), (false, 0));
        assert_eq!(barge_in(10.0, true, true, 2), (false, 0));
        assert_eq!(endpoint_delays(false, 9), None);
        assert_eq!(endpoint_delays(true, 9), Some((5.0, 0.28, 12.0)));
        assert_eq!(endpoint_delays(true, 2), Some((5.0, 0.55, 12.0)));
        assert!(!finished_by_silence(9, 3, false, false));
        assert!(!finished_by_silence(9, 0, true, true));
        assert!(finished_by_silence(2, 8, true, false));
        assert!(!finished_by_silence(3, 7, true, false));
        assert!(finished_by_silence(4, 7, true, false));
        assert!(!finished_by_silence(4, 7, false, true));
        assert!(finished_by_silence(5, 7, false, true));
    }

    #[test]
    fn stale_playback_is_not_subtracted() {
        publish_playback(&[0.5; 2000]);
        assert_eq!(latest_playback().len(), 1600);
        *LATEST.lock() = Some((vec![1], Instant::now() - Duration::from_millis(400)));
        assert!(latest_playback().is_empty());
        clear_playback();
    }

    /// The user's own Silero file, when present: speech in the test recording, none in silence.
    #[test]
    fn silero_hears_speech() {
        let real = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"BabySitter\models\silero\silero_vad.onnx");
        if !real.is_file() || crate::hearing::library().is_err() {
            eprintln!("skipped: no Silero file or library");
            return;
        }
        let c = std::ffi::CString::new(real.to_string_lossy().as_bytes()).unwrap();
        let p = unsafe { bs_vad_create(c.as_ptr()) };
        assert!(!p.is_null());
        let mut vad = Vad::Silero(p);
        let silent = vec![0i16; 800];
        assert!((0..10).all(|_| !vad.speech(&silent)));
        let pack = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("BabySitter/models/packs/parakeet");
        let Some(path) = crate::hearing::find_file(&pack, "0", ".wav") else { eprintln!("skipped: no sample"); return };
        let wav = std::fs::read(path).unwrap();
        let samples: Vec<i16> = crate::hearing::wav_samples(&wav).iter().map(|v| (v * 32767.0) as i16).collect();
        let heard = samples.chunks(800).filter(|c| vad.speech(c)).count();
        eprintln!("speech in {heard} of {} chunks", samples.len() / 800);
        assert!(heard >= 5);
    }
}
