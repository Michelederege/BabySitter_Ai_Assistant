//! "One moment." and friends, saved once as audio in the voice's own folder and played
//! when a reply hasn't started 1.5 seconds after the question. Kokoro voices only:
//! a Kokoro clip in front of the Windows voice would sound like two people.

use std::path::{Path, PathBuf};

pub const PHRASES: [&str; 3] = ["One moment.", "Still working.", "Give me a second."];

fn folder(voice: &str) -> PathBuf {
    let base = crate::paths::data_dir().join("fillers");
    let name = voice.trim();
    if name.is_empty() || name == "Heart & Sarah blend" {
        return base; // the clips saved before voices had their own folders
    }
    let mut slug: String = crate::pyre::rx(r"[^a-z0-9]+").sub(&name.to_lowercase(), "-", 0).trim_matches('-').chars().take(60).collect();
    if slug.is_empty() {
        slug = "voice".into();
    }
    // A changed blend makes its clips again, so "One moment." matches the voice. (The EDITH
    // blend from before this was added keeps the old folder name, which is never used again.)
    if let Some(mix) = crate::kokoro::blend(name) {
        let key: String = mix.iter().map(|(v, w)| format!("{v}:{w:.3};")).collect();
        let hash = key.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193));
        slug = format!("{slug}-{:06x}", hash & 0xFF_FFFF);
    }
    base.join(slug)
}

fn wav_path(voice: &str, index: usize) -> PathBuf {
    folder(voice).join(format!("{}.wav", index % PHRASES.len()))
}

pub fn write_wav(path: &Path, samples: &[f32], rate: u32) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(tmp, path)
}

/// 16-bit mono PCM (what Python and this module write) as samples and rate.
pub fn read_wav(path: &Path) -> Option<(Vec<f32>, u32)> {
    let b = std::fs::read(path).ok()?;
    if b.len() < 44 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return None;
    }
    let (mut pos, mut rate, mut channels, mut bits) = (12, 0u32, 0u16, 0u16);
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let size = u32::from_le_bytes(b[pos + 4..pos + 8].try_into().ok()?) as usize;
        let body = pos + 8;
        if id == b"fmt " && body + 16 <= b.len() {
            channels = u16::from_le_bytes([b[body + 2], b[body + 3]]);
            rate = u32::from_le_bytes(b[body + 4..body + 8].try_into().ok()?);
            bits = u16::from_le_bytes([b[body + 14], b[body + 15]]);
        } else if id == b"data" {
            if bits != 16 || channels == 0 || rate == 0 {
                return None;
            }
            let end = (body + size).min(b.len());
            let samples: Vec<f32> = b[body..end]
                .chunks_exact(2 * channels as usize)
                .map(|f| i16::from_le_bytes([f[0], f[1]]) as f32 / 32768.0)
                .collect();
            return Some((samples, rate));
        }
        pos = body + size + (size & 1);
    }
    None
}

pub fn ready(voice: &str) -> bool {
    (0..PHRASES.len()).all(|i| wav_path(voice, i).is_file())
}

/// Make any clip this voice is missing. Stops early when `busy()` says a turn started.
pub fn prepare(voice: &str, busy: &dyn Fn() -> bool) -> &'static str {
    let mut wrote = false;
    for (i, phrase) in PHRASES.iter().enumerate() {
        if busy() {
            return "skipped";
        }
        let path = wav_path(voice, i);
        if path.metadata().map(|m| m.len() > 44).unwrap_or(false) {
            continue;
        }
        match crate::kokoro::render(phrase, voice, 1.05) {
            Ok(audio) if !audio.is_empty() => {
                if write_wav(&path, &audio, crate::kokoro::SAMPLE_RATE).is_ok() {
                    wrote = true;
                }
            }
            _ => {}
        }
    }
    match (ready(voice), wrote) {
        (true, true) => "ready",
        (true, false) => "cached",
        _ => "incomplete",
    }
}

pub fn clip(voice: &str, index: usize) -> Option<(Vec<f32>, u32)> {
    read_wav(&wav_path(voice, index))
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_round_trip_and_folders() {
        let dir = std::env::temp_dir().join(format!("bs-filler-{}", std::process::id()));
        let p = dir.join("0.wav");
        let samples: Vec<f32> = (0..2400).map(|i| ((i as f32) / 40.0).sin() * 0.5).collect();
        super::write_wav(&p, &samples, 24000).unwrap();
        let (back, rate) = super::read_wav(&p).unwrap();
        assert_eq!((back.len(), rate), (2400, 24000));
        assert!(back.iter().zip(&samples).all(|(a, b)| (a - b).abs() < 1e-3));
        let _ = std::fs::remove_dir_all(dir);
        let edith = super::folder("EDITH-style blend");
        let name = edith.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("edith-style-blend-") && name.len() == "edith-style-blend-".len() + 6, "{name}");
        assert_eq!(super::folder("EDITH-style blend"), edith, "the same blend, the same folder");
        assert!(super::folder("Kokoro: Bella").ends_with("fillers/kokoro-bella"));
        assert!(super::folder("Heart & Sarah blend").ends_with("fillers"));
    }
}

#[cfg(test)]
mod real_clips {
    #[test]
    fn reads_clips_python_saved() {
        // Read-only: the clips the Python version already made, when this PC has them.
        let p = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("BabySitter/fillers/edith-style-blend/0.wav");
        if !p.is_file() {
            return;
        }
        let (s, rate) = super::read_wav(&p).unwrap();
        assert_eq!(rate, 24000);
        assert!(s.len() > 12000, "{}", s.len());
    }
}
