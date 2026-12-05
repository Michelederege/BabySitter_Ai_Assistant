use std::path::{Path, PathBuf};

fn main() {
    // The hearing bridge: compiled with the Visual Studio compiler, no extra tools needed.
    cc::Build::new().file("native/hear_shim.c").include("native").compile("hear_shim");
    println!("cargo:rerun-if-changed=native/hear_shim.c");
    println!("cargo:rerun-if-changed=native/sherpa-c-api.h");
    copy_speech_libraries();
    // The commit this exe is built from, so the updater knows how far behind it is.
    let commit = std::process::Command::new("git").args(["rev-parse", "HEAD"]).output().ok()
        .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    println!("cargo:rustc-env=BABYSITTER_COMMIT={commit}");
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/refs/heads");
    tauri_build::build()
}

/// Put the speech libraries next to the exe (target\<profile>\sherpa and \espeak), so the
/// app runs without the Python folder. They come from the Python app's packages on this PC:
/// sherpa-onnx 2.0.1 (Apache-2.0) with ONNX Runtime 1.28 (MIT), and espeak-ng (GPL-3.0).
fn copy_speech_libraries() {
    let Some(profile_dir) = std::env::var("OUT_DIR").ok().map(PathBuf::from).and_then(|p| p.ancestors().find(|a| a.file_name().map(|n| n == "build").unwrap_or(false)).and_then(Path::parent).map(Path::to_path_buf)) else {
        println!("cargo:warning=OUT_DIR is not set");
        return;
    };
    let site = Path::new(r"C:\BabySitter\.venv\Lib\site-packages");
    let jobs = [
        (site.join(r"sherpa_onnx\lib"), profile_dir.join("sherpa"), vec!["sherpa-onnx-c-api.dll", "onnxruntime.dll"]),
        (site.join("espeakng_loader"), profile_dir.join("espeak"), vec!["espeak-ng.dll", "espeak-ng-data"]),
        (site.join("vosk"), profile_dir.join("vosk"), vec!["libvosk.dll", "libgcc_s_seh-1.dll", "libstdc++-6.dll", "libwinpthread-1.dll"]),
    ];
    for (from, to, names) in jobs {
        for name in names {
            let (src, dst) = (from.join(name), to.join(name));
            if src.exists() && !dst.exists() {
                if let Err(e) = copy_all(&src, &dst) {
                    println!("cargo:warning=could not copy {} ({e})", src.display());
                }
            } else if !src.exists() && !dst.exists() {
                println!("cargo:warning={} not found; hearing and the natural voice need it next to the exe", src.display());
            }
        }
    }
}

fn copy_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_all(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(src, dst).map(|_| ())
    }
}
