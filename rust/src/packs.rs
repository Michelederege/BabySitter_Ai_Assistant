//! Downloading the two models the Rust app needs on a new PC: the Kokoro voice and
//! the Parakeet hearing pack. Nothing downloads until the user clicks and confirms.
//! Each file is pinned to a SHA-256; a mismatch keeps nothing. Archives are listed
//! first and refused if any entry is a link or would land outside the pack folder.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub struct Pack {
    pub id: &'static str,
    pub label: &'static str,
    pub size_mb: u32,
    /// (url, sha256, file name under the folder) for plain files
    pub files: &'static [(&'static str, &'static str, &'static str)],
    /// (url, sha256) of a .tar.bz2
    pub archive: Option<(&'static str, &'static str)>,
}

const KOKORO_BASE: &str = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/";
const SHERPA_ASR: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/";

pub const PACKS: &[Pack] = &[
    Pack {
        id: "kokoro",
        label: "Natural voice (Kokoro)",
        size_mb: 337,
        files: &[
            ("https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/kokoro-v1.0.onnx", "beb0d1848dee9a49da392cc3df26958d46cfa35d321edf434f52949153f0df3a", "kokoro-v1.0.onnx"),
            ("https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/voices-v1.0.bin", "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d", "voices-v1.0.bin"),
        ],
        archive: None,
    },
    Pack {
        id: "parakeet",
        label: "Hearing (Parakeet)",
        size_mb: 482,
        files: &[],
        archive: Some((
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8.tar.bz2",
            "6fc4426b54aa549a0019b8a75b8dea59164e71790a37ac56a045ad57f915f714",
        )),
    },
];

pub fn pack(id: &str) -> Option<&'static Pack> { PACKS.iter().find(|p| p.id == id) }

pub fn ready(id: &str) -> bool {
    match id {
        "kokoro" => crate::kokoro::model_present(),
        "parakeet" => crate::hearing::parakeet_present(),
        _ => false,
    }
}

fn folder(id: &str) -> PathBuf {
    let models = crate::paths::data_dir().join("models");
    if id == "kokoro" { models.join("kokoro") } else { models.join("packs").join(id) }
}

fn allowed(url: &str) -> bool { url.starts_with(KOKORO_BASE) || url.starts_with(SHERPA_ASR) }

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// One file, kept only when its hash matches. `progress(bytes so far)`.
fn fetch(url: &str, expected: &str, dest: &Path, progress: &mut dyn FnMut(u64)) -> Result<(), String> {
    if !allowed(url) {
        return Err("That model address is not allowed.".into());
    }
    if dest.is_file() && sha256_file(dest).map(|h| h == expected).unwrap_or(false) {
        return Ok(()); // already here and whole
    }
    std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
    let part = dest.with_extension(format!("{}.part", dest.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let result = (|| -> Result<(), String> {
        let resp = ureq::get(url).timeout(std::time::Duration::from_secs(1800)).call().map_err(|_| "The download did not start. Check the internet connection.".to_string())?;
        let mut reader = resp.into_reader();
        let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 1 << 19];
        let mut total = 0u64;
        loop {
            let n = reader.read(&mut buf).map_err(|_| "The download did not finish.".to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            total += n as u64;
            progress(total);
        }
        Ok(())
    })();
    let ok = result.is_ok() && sha256_file(&part).map(|h| h == expected).unwrap_or(false);
    if !ok {
        let _ = std::fs::remove_file(&part);
        return Err(result.err().map(|e| format!("{e} Nothing was kept.")).unwrap_or_else(|| "That download did not match the file this release expects. Nothing was kept.".into()));
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())
}

fn tar_exe() -> PathBuf {
    let win = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    PathBuf::from(win).join("System32").join("tar.exe")
}

/// The entries of an archive, refused if any is a link, absolute, or climbs out with "..".
pub fn check_archive(archive: &Path) -> Result<(), String> {
    let tar = tar_exe().to_string_lossy().to_string();
    let arch = archive.to_string_lossy().to_string();
    let out = crate::platform::run_hidden(&[&tar, "-tvjf", &arch], std::time::Duration::from_secs(300)).map_err(|_| "Windows could not read the download.".to_string())?;
    if out.code != 0 {
        return Err("Windows could not read the download. Nothing was kept.".into());
    }
    for line in out.stdout.lines().filter(|l| !l.trim().is_empty()) {
        let kind = line.chars().next().unwrap_or('-');
        let name = line.split_whitespace().skip(8).collect::<Vec<_>>().join(" ");
        let bad_path = name.starts_with('/') || name.starts_with('\\') || name.contains(':') || name.split(['/', '\\']).any(|p| p == "..");
        if !matches!(kind, '-' | 'd') || bad_path || line.contains(" -> ") || line.contains(" link to ") {
            return Err("The model download contained an unsafe path. Nothing was kept.".into());
        }
    }
    Ok(())
}

fn extract(archive: &Path, into: &Path) -> Result<(), String> {
    check_archive(archive)?;
    let (tar, arch, dir) = (tar_exe().to_string_lossy().to_string(), archive.to_string_lossy().to_string(), into.to_string_lossy().to_string());
    let out = crate::platform::run_hidden(&[&tar, "-xjf", &arch, "-C", &dir], std::time::Duration::from_secs(900)).map_err(|_| "Windows could not unpack the download.".to_string())?;
    if out.code != 0 {
        return Err("Windows could not unpack the download. Nothing was kept.".into());
    }
    Ok(())
}

/// The same list Python writes: each file's hash, size and change time, so both apps trust the pack.
fn write_manifest(dir: &Path) -> Result<(), String> {
    let mut entries = serde_json::Map::new();
    let mut stack = vec![dir.to_path_buf()];
    let mut files = Vec::new();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p) } else { files.push(p) }
        }
    }
    files.sort();
    for p in files {
        let rel = p.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
        if rel == "pack-manifest.json" || rel == "pack-manifest.json.tmp" {
            continue;
        }
        let m = p.metadata().map_err(|e| e.to_string())?;
        let ns = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as u64).unwrap_or(0);
        entries.insert(rel, serde_json::json!([sha256_file(&p).map_err(|e| e.to_string())?, m.len(), ns]));
    }
    let tmp = dir.join("pack-manifest.json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&serde_json::Value::Object(entries)).unwrap()).map_err(|e| e.to_string())?;
    std::fs::rename(tmp, dir.join("pack-manifest.json")).map_err(|e| e.to_string())
}

/// Download one pack. The caller has already asked. `progress(percent)`.
pub fn download(id: &str, progress: &mut dyn FnMut(u32)) -> Result<String, String> {
    let p = pack(id).ok_or("That download is not one BabySitter offers.")?;
    let total = p.size_mb as u64 * 1024 * 1024;
    let mut done_before = 0u64;
    let dest = folder(id);
    if let Some((url, sha)) = p.archive {
        let staging = dest.with_file_name(format!("{id}.staging"));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
        let result = (|| -> Result<(), String> {
            let archive = staging.join("download.tar.bz2");
            fetch(url, sha, &archive, &mut |n| progress(((n * 95) / total.max(1)).min(95) as u32))?;
            progress(96);
            extract(&archive, &staging)?;
            let _ = std::fs::remove_file(&archive);
            write_manifest(&staging)
        })();
        if let Err(e) = result {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::rename(&staging, &dest).map_err(|e| e.to_string())?;
    }
    for (url, sha, name) in p.files {
        fetch(url, sha, &dest.join(name), &mut |n| progress((((done_before + n) * 99) / total.max(1)).min(99) as u32))?;
        done_before += dest.join(name).metadata().map(|m| m.len()).unwrap_or(0);
    }
    progress(100);
    crate::logsetup::info(format!("Downloaded {}.", p.label));
    Ok(format!("{} is ready.", p.label))
}

#[cfg(test)]
mod tests {
    #[test]
    fn hashes_and_refuses_unsafe_archives() {
        let dir = std::env::temp_dir().join(format!("bs-packs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(super::sha256_file(&f).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(!super::allowed("https://example.com/kokoro-v1.0.onnx"));
        // A safe archive passes; one with "../" in it is refused. Made with Windows' own tar.
        let tar = super::tar_exe();
        if tar.is_file() {
            let run = |args: &[&str]| std::process::Command::new(&tar).args(args).current_dir(&dir).status().unwrap();
            std::fs::create_dir_all(dir.join("in/sub")).unwrap();
            std::fs::write(dir.join("in/sub/x.txt"), b"x").unwrap();
            run(&["-cjf", "good.tar.bz2", "-C", "in", "sub"]);
            assert!(super::check_archive(&dir.join("good.tar.bz2")).is_ok());
            let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata");
            assert!(super::check_archive(&data.join("unsafe_dots.tar.bz2")).is_err());
            assert!(super::check_archive(&data.join("unsafe_link.tar.bz2")).is_err());
            let out = dir.join("out");
            std::fs::create_dir_all(&out).unwrap();
            super::extract(&dir.join("good.tar.bz2"), &out).unwrap();
            assert!(out.join("sub/x.txt").is_file());
            super::write_manifest(&out).unwrap();
            assert!(std::fs::read_to_string(out.join("pack-manifest.json")).unwrap().contains("sub/x.txt"));
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod online {
    /// Downloads the 27 MB Kokoro voice list into a temp folder. Run by hand: cargo test packs -- --ignored
    #[test]
    #[ignore]
    fn downloads_and_checks_a_real_file() {
        let (url, sha, name) = super::PACKS[0].files[1];
        let dir = std::env::temp_dir().join(format!("bs-dl-{}", std::process::id()));
        let mut seen = 0u64;
        super::fetch(url, sha, &dir.join(name), &mut |n| seen = n).unwrap();
        assert!(seen > 20_000_000);
        assert_eq!(super::sha256_file(&dir.join(name)).unwrap(), sha);
        // A wrong fingerprint keeps nothing.
        let wrong = super::fetch(url, &"0".repeat(64), &dir.join("again.bin"), &mut |_| {});
        assert!(wrong.is_err() && !dir.join("again.bin").exists() && !dir.join("again.bin.part").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
