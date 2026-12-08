//! Downloading the two models the Rust app needs on a new PC: the Kokoro voice and
//! the Parakeet hearing pack. Nothing downloads until the user clicks and confirms.
//! Each file is pinned to a SHA-256; a mismatch keeps nothing. Archives are listed
//! first and refused if any entry is a link or would land outside the pack folder.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub struct Pack {
    pub id: String,
    pub label: String,
    /// "voice" or "hearing"
    pub kind: String,
    pub size_mb: u32,
    /// (url, sha256, path under the folder) for plain files
    pub files: Vec<(String, String, String)>,
    /// (url, sha256) of a .tar.bz2
    pub archive: Option<(String, String)>,
    pub note: String,
}

const KOKORO_BASE: &str = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1/";
const SHERPA: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/";
const SUPERTONIC: &str = "https://huggingface.co/Supertone/supertonic-3/resolve/724fb5abbf5502583fb520898d45929e62f02c0b/";
const CHATTERBOX: &str = "https://huggingface.co/ResembleAI/chatterbox/resolve/5bb1f6ee58e50c3b8d408bc82a6d3740c2db6e18/";

/// Kokoro first, then every pack the Python app offers (modelpacks.py), in its order.
pub static PACKS: once_cell::sync::Lazy<Vec<Pack>> = once_cell::sync::Lazy::new(|| {
    let mut all = vec![Pack {
        id: "kokoro".into(),
        label: "Natural voice (Kokoro)".into(),
        kind: "voice".into(),
        size_mb: 337,
        files: vec![
            (format!("{KOKORO_BASE}kokoro-v1.0.onnx"), "beb0d1848dee9a49da392cc3df26958d46cfa35d321edf434f52949153f0df3a".into(), "kokoro-v1.0.onnx".into()),
            (format!("{KOKORO_BASE}voices-v1.0.bin"), "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d".into(), "voices-v1.0.bin".into()),
        ],
        archive: None,
        note: String::new(),
    }];
    all.push(Pack {
        id: "silero".into(),
        label: "Sharper voice detector (Silero)".into(),
        kind: "hearing".into(),
        size_mb: 3,
        files: vec![(crate::security::SILERO_MODEL_URL.into(), crate::security::download_sha256(crate::security::SILERO_MODEL_URL).unwrap_or("").into(), "silero_vad.onnx".into())],
        archive: None,
        note: "Used only when the voice detector is on in Settings.".into(),
    });
    for p in &crate::catalog::CATALOG.packs {
        all.push(Pack {
            id: p.id.clone(),
            label: p.label.clone(),
            kind: p.kind.clone(),
            size_mb: p.size_mb,
            files: p.files.iter().map(|(rel, sha)| (format!("{}{rel}", p.base), sha.clone(), rel.clone())).collect(),
            archive: p.archive.clone(),
            note: p.note.clone(),
        });
    }
    all
});

pub fn pack(id: &str) -> Option<&'static Pack> { PACKS.iter().find(|p| p.id == id) }

/// Where packs are read from: the data folder, or BABYSITTER_MODELS_DIR in test runs (read only).
pub fn models_root() -> PathBuf {
    std::env::var("BABYSITTER_MODELS_DIR").ok().filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(crate::paths::data_dir)
}

pub fn pack_dir(id: &str) -> PathBuf { models_root().join("models").join("packs").join(id) }

/// On this PC: its list of checked files is there (modelpacks.ready).
pub fn ready(id: &str) -> bool {
    match id {
        "kokoro" => crate::kokoro::model_present(),
        "parakeet" => crate::hearing::parakeet_present(),
        "silero" => models_root().join("models").join("silero").join("silero_vad.onnx").is_file(),
        _ => pack_dir(id).join("pack-manifest.json").is_file(),
    }
}

/// The pack folder after every file is checked against its hash (by size and change time,
/// then by hash if either changed), the same rule as Python's verify.
pub fn verify(id: &str) -> Result<PathBuf, String> {
    let label = pack(id).map(|p| p.label.clone()).unwrap_or_else(|| id.to_string());
    let dir = pack_dir(id);
    let manifest = dir.join("pack-manifest.json");
    let text = std::fs::read_to_string(&manifest).map_err(|_| format!("{label} is not downloaded yet."))?;
    let mut entries: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&text).map_err(|_| format!("{label} is not downloaded yet."))?;
    let mut changed = false;
    for (rel, v) in entries.iter_mut() {
        let sha = v.get(0).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let size = v.get(1).and_then(|x| x.as_u64()).unwrap_or(0);
        let mtime = v.get(2).and_then(|x| x.as_u64()).unwrap_or(0);
        let path = dir.join(rel);
        let meta = std::fs::metadata(&path).map_err(|_| format!("A {label} file is missing. Download it again."))?;
        let ns = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as u64).unwrap_or(0);
        if meta.len() == size && ns == mtime {
            continue;
        }
        if sha256_file(&path).map_err(|e| e.to_string())? != sha {
            return Err(format!("A {label} file was changed, so it was not loaded. Download it again."));
        }
        *v = serde_json::json!([sha, meta.len(), ns]);
        changed = true;
    }
    if changed && std::env::var("BABYSITTER_MODELS_DIR").map(|v| v.is_empty()).unwrap_or(true) {
        let tmp = dir.join("pack-manifest.json.tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(&serde_json::Value::Object(entries)).unwrap()).is_ok() {
            let _ = std::fs::rename(tmp, manifest);
        }
    }
    Ok(dir)
}

/// The first file in a pack whose name matches (`*` allowed once), wherever the archive put it.
pub fn find(dir: &Path, pattern: &str) -> Result<PathBuf, String> {
    let (head, tail) = pattern.split_once('*').unwrap_or((pattern, ""));
    let exact = !pattern.contains('*');
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let hit = if exact { n == pattern } else { n.len() >= head.len() + tail.len() && n.starts_with(head) && n.ends_with(tail) };
            if hit {
                found.push(p);
            }
        }
    }
    found.sort();
    found.into_iter().next().ok_or_else(|| format!("The model pack is missing {pattern}. Download it again."))
}

fn folder(id: &str) -> PathBuf {
    let models = crate::paths::data_dir().join("models");
    match id {
        "kokoro" => models.join("kokoro"),
        "silero" => models.join("silero"),
        _ => models.join("packs").join(id),
    }
}

fn allowed(url: &str) -> bool { [KOKORO_BASE, SHERPA, SUPERTONIC, CHATTERBOX, crate::security::SILERO_MODEL_URL, crate::security::RELEASE_DOWNLOAD_PREFIX].iter().any(|b| url.starts_with(b)) }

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
pub fn fetch_checked(url: &str, expected: &str, dest: &Path, progress: &mut dyn FnMut(u64)) -> Result<(), String> { fetch(url, expected, dest, progress) }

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
        // Give up only when the connection goes quiet for two minutes. A 30-minute limit on the whole
        // download used to cut off a big pack on a slow connection every time, so it could never finish.
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(30))
            .timeout_read(std::time::Duration::from_secs(120))
            .build();
        let resp = agent.get(url).call().map_err(|_| "The download did not start. Check the internet connection.".to_string())?;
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
    if let Some((url, sha)) = &p.archive {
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
    let plain = id == "kokoro" || id == "silero";
    if p.archive.is_none() && !p.files.is_empty() && !plain {
        // Plain files go to a staging folder too, and a manifest is written, as Python does.
        let staging = dest.with_file_name(format!("{id}.staging"));
        let _ = std::fs::remove_dir_all(&staging);
        let result = (|| -> Result<(), String> {
            for (url, sha, rel) in &p.files {
                fetch(url, sha, &staging.join(rel), &mut |n| progress((((done_before + n) * 99) / total.max(1)).min(99) as u32))?;
                done_before += staging.join(rel).metadata().map(|m| m.len()).unwrap_or(0);
            }
            write_manifest(&staging)
        })();
        if let Err(e) = result {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::rename(&staging, &dest).map_err(|e| e.to_string())?;
    }
    for (url, sha, name) in p.files.iter().filter(|_| plain) {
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
        let (url, sha, name) = &super::PACKS[0].files[1];
        let dir = std::env::temp_dir().join(format!("bs-dl-{}", std::process::id()));
        let mut seen = 0u64;
        super::fetch(url, sha, &dir.join(name), &mut |n| seen = n).unwrap();
        assert!(seen > 20_000_000);
        assert_eq!(super::sha256_file(&dir.join(name)).unwrap(), *sha);
        // A wrong fingerprint keeps nothing.
        let wrong = super::fetch(url, &"0".repeat(64), &dir.join("again.bin"), &mut |_| {});
        assert!(wrong.is_err() && !dir.join("again.bin").exists() && !dir.join("again.bin.part").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
