//! Check for updates and install them after you say yes (updates.py, selfupdate.py).
//!
//! With the BabySitter git folder on this PC, updates come from Origin main: a fast-forward
//! only, then `cargo build --release` into the updates folder, so the running exe is never
//! touched mid-build. Without the folder, GitHub Releases is checked for a Rust build, and its
//! SHA-256 fingerprint is checked before anything is replaced. Either way a small helper copy
//! waits for this window to close, swaps the exe, and opens BabySitter again.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// The commit this exe was built from (build.rs), or "".
pub const BUILT_COMMIT: &str = env!("BABYSITTER_COMMIT");

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub available: bool,
    pub can_install: bool,
    /// "git" or "github"
    pub source: String,
    pub target: String,
    pub headlines: Vec<String>,
    pub summary: String,
    pub confirm: String,
    pub repo: String,
    pub asset_url: String,
    pub asset_sha: String,
}

impl Plan {
    pub fn to_json(&self) -> Value {
        json!({"available": self.available, "can_install": self.can_install, "source": self.source, "target": self.target,
               "headlines": self.headlines, "summary": self.summary, "confirm": self.confirm})
    }
}

fn numbers(text: &str) -> Vec<u64> {
    let v: Vec<u64> = text
        .trim_start_matches(['v', 'V'])
        .split('.')
        .filter_map(|p| {
            let d: String = p.chars().take_while(|c| c.is_ascii_digit()).collect();
            d.parse().ok()
        })
        .collect();
    if v.is_empty() { vec![0] } else { v }
}

pub fn is_newer(remote: &str, current: &str) -> bool {
    let (mut l, mut r) = (numbers(remote), numbers(current));
    let w = l.len().max(r.len());
    l.resize(w, 0);
    r.resize(w, 0);
    l > r
}

/// version = "x.y.z" from a Cargo.toml.
pub fn cargo_version(text: &str) -> String {
    let re = regex::Regex::new(r#"(?m)^version\s*=\s*"([^"]+)""#).unwrap();
    re.captures(text).map(|c| c[1].trim().to_string()).unwrap_or_default()
}

pub fn updates_dir() -> PathBuf {
    let d = crate::paths::data_dir().join("updates");
    let _ = std::fs::create_dir_all(&d);
    d
}

// ---- the git folder ------------------------------------------------------------------------

fn is_repo(folder: &Path) -> bool { folder.join(".git").exists() && folder.join("rust").join("Cargo.toml").is_file() }

fn hint_path() -> PathBuf { updates_dir().join("repo-path.txt") }

/// The BabySitter git folder, when it is on this PC.
pub fn find_repo() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("BABYSITTER_REPO_DIR") {
        let v = v.trim().to_string();
        if v.is_empty() || v.eq_ignore_ascii_case("none") {
            return None;
        }
        return Some(PathBuf::from(v)).filter(|p| is_repo(p));
    }
    let exe = std::env::current_exe().ok();
    let mut candidates: Vec<PathBuf> = exe.iter().flat_map(|e| e.ancestors().skip(1).take(4).map(Path::to_path_buf).collect::<Vec<_>>()).collect();
    if let Ok(saved) = std::fs::read_to_string(hint_path()) {
        candidates.push(PathBuf::from(saved.trim()));
    }
    candidates.push(PathBuf::from(r"C:\BabySitter"));
    if let Some(home) = std::env::var_os("USERPROFILE") {
        candidates.push(PathBuf::from(home).join("BabySitter"));
    }
    let found = candidates.into_iter().find(|c| is_repo(c))?;
    let _ = std::fs::write(hint_path(), found.to_string_lossy().as_bytes());
    Some(found)
}

fn git(repo: &Path, args: &[&str], seconds: u64) -> Result<String, String> {
    let r = repo.to_string_lossy().to_string();
    let mut all = vec!["git", "-C", r.as_str()];
    all.extend_from_slice(args);
    let out = crate::platform::run_hidden(&all, Duration::from_secs(seconds)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { "Git is not installed on this PC.".to_string() } else { format!("Could not run git ({e}).") }
    })?;
    if out.code != 0 {
        let first = out.stderr.lines().chain(out.stdout.lines()).find(|l| !l.trim().is_empty()).unwrap_or("git returned an error").trim().to_string();
        return Err(format!("Git could not finish ({first})."));
    }
    Ok(out.stdout.trim().to_string())
}

fn dirty(repo: &Path) -> Result<Vec<String>, String> {
    let out = git(repo, &["status", "--porcelain", "--untracked-files=no"], 15).map_err(|_| "Git could not check local changes.".to_string())?;
    Ok(out
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let e = if l.len() > 3 { l[3..].trim() } else { l.trim() };
            e.split(" -> ").last().unwrap_or(e).to_string()
        })
        .collect())
}

fn check_git(repo: &Path) -> Result<Plan, String> {
    git(repo, &["fetch", "origin", "main"], 25).map_err(|e| format!("Could not reach Origin main from {}. Make sure this PC is online. ({e})", repo.display()))?;
    let origin = git(repo, &["rev-parse", "origin/main"], 15)?;
    let mut plan = Plan { source: "git".into(), repo: repo.to_string_lossy().into(), ..Default::default() };
    let Ok(remote_toml) = git(repo, &["show", "origin/main:rust/Cargo.toml"], 15) else {
        plan.target = CURRENT.into();
        plan.summary = "Origin main doesn't have the Rust app yet (it is still on its own branch). Nothing was changed. Merge it into main, then updates come from there.".into();
        return Ok(plan);
    };
    let remote = { let v = cargo_version(&remote_toml); if v.is_empty() { CURRENT.to_string() } else { v } };
    plan.target = remote.clone();
    // How far this exe is behind: from the commit it was built from, else from the folder's HEAD.
    let base = if !BUILT_COMMIT.is_empty() && git(repo, &["cat-file", "-e", &format!("{BUILT_COMMIT}^{{commit}}")], 10).is_ok() { BUILT_COMMIT.to_string() } else { "HEAD".to_string() };
    let behind: usize = if base == origin { 0 } else { git(repo, &["rev-list", "--count", &format!("{base}..origin/main"), "--", "rust"], 15)?.parse().unwrap_or(0) };
    if behind == 0 && !is_newer(&remote, CURRENT) {
        plan.summary = format!("BabySitter {CURRENT} is already up to date with Origin main. Nothing was changed.");
        return Ok(plan);
    }
    plan.available = true;
    plan.headlines = git(repo, &["log", "--format=%s", "-n", "5", &format!("{base}..origin/main"), "--", "rust"], 15)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let n = behind.max(plan.headlines.len()).max(1);
    let label = if n == 1 { "1 new update".to_string() } else { format!("{n} new updates") };
    let branch = git(repo, &["rev-parse", "--abbrev-ref", "HEAD"], 15).unwrap_or_default();
    let changed = dirty(repo)?;
    if !changed.is_empty() {
        let more = if changed.len() > 3 { format!(" (+{} more)", changed.len() - 3) } else { String::new() };
        plan.summary = format!("Origin main has {remote} ready, and your folder has unsaved edits in {}{more}. Save or revert those edits first so BabySitter does not overwrite them.", changed.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
        return Ok(plan);
    }
    if branch != "main" {
        // Unlike the Python app, the folder is not switched to main: work on another branch stays put.
        plan.summary = format!("Origin main has {label} ready (version {remote}), but your folder is on the {branch} branch, so it was left alone. Switch it to main to update from here.");
        return Ok(plan);
    }
    if cargo().is_none() {
        plan.summary = format!("Origin main has {label} ready (version {remote}). Rust (cargo) is needed to build it, and it was not found on this PC.");
        return Ok(plan);
    }
    plan.can_install = true;
    plan.summary = format!("Origin main has {label} ready (version {remote}; you are on {CURRENT}). Click Update BabySitter to install and restart. Nothing was changed yet.");
    let bullets = plan.headlines.iter().map(|h| format!("- {h}")).collect::<Vec<_>>().join("\n");
    plan.confirm = format!(
        "Pull {label} from Origin main into {} and update to {remote}? BabySitter is rebuilt (a few minutes) and opens again.\n\n{}Your settings, memories, notes, and saved keys stay untouched.",
        repo.display(),
        if bullets.is_empty() { String::new() } else { format!("Changes waiting on Origin main:\n{bullets}\n\n") }
    );
    Ok(plan)
}

fn cargo() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".cargo").join("bin").join("cargo.exe"));
    if let Some(h) = home.filter(|p| p.is_file()) {
        return Some(h);
    }
    crate::platform::run_hidden(&["cargo", "--version"], Duration::from_secs(10)).ok().filter(|o| o.code == 0).map(|_| PathBuf::from("cargo"))
}

// ---- GitHub Releases -------------------------------------------------------------------------

/// A Rust build in the release: (url, sha256). The fingerprint is the asset's own digest, or SHA256SUMS.txt.
pub fn pick_asset(payload: &Value, sums: &dyn Fn(&str) -> Option<String>) -> Option<(String, String)> {
    let assets = payload.get("assets")?.as_array()?;
    let sums_url = assets.iter().find_map(|a| {
        let n = a["name"].as_str().unwrap_or("").to_lowercase();
        ["sha256sums.txt", "sha256sum.txt", "checksums.txt"].contains(&n.as_str()).then(|| a["browser_download_url"].as_str().unwrap_or("").to_string())
    });
    let table: Vec<(String, String)> = sums_url
        .filter(|u| u.starts_with(crate::security::RELEASE_DOWNLOAD_PREFIX))
        .and_then(|u| sums(&u))
        .map(|t| {
            t.lines()
                .filter_map(|l| {
                    let p: Vec<&str> = l.split_whitespace().collect();
                    (p.len() >= 2 && p[0].len() == 64).then(|| (p[p.len() - 1].trim_start_matches(['*', '.', '/', '\\']).to_lowercase(), p[0].to_lowercase()))
                })
                .collect()
        })
        .unwrap_or_default();
    for a in assets {
        let name = a["name"].as_str().unwrap_or("").to_lowercase();
        let url = a["browser_download_url"].as_str().unwrap_or("");
        if !(name.ends_with(".exe") && name.contains("rust")) || !url.starts_with(crate::security::RELEASE_DOWNLOAD_PREFIX) {
            continue;
        }
        let digest = a["digest"].as_str().unwrap_or("").trim_start_matches("sha256:").to_lowercase();
        let digest = if digest.len() == 64 { digest } else { table.iter().find(|(n, _)| *n == name).map(|(_, d)| d.clone()).unwrap_or_default() };
        if digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some((url.to_string(), digest));
        }
    }
    None
}

fn get_text(url: &str, limit: u64) -> Result<String, String> {
    use std::io::Read;
    let resp = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).user_agent("BabySitter").build().get(url).call().map_err(|_| "GitHub did not answer. Nothing was downloaded.".to_string())?;
    let mut s = String::new();
    resp.into_reader().take(limit).read_to_string(&mut s).map_err(|_| "GitHub did not answer. Nothing was downloaded.".to_string())?;
    Ok(s)
}

fn check_github() -> Result<Plan, String> {
    let payload: Value = serde_json::from_str(&get_text(crate::security::UPDATE_URL, 2_000_000)?).map_err(|_| "GitHub did not return a release.".to_string())?;
    let tag = payload["tag_name"].as_str().unwrap_or("").trim().to_string();
    let mut plan = Plan { source: "github".into(), target: if tag.is_empty() { CURRENT.into() } else { tag.clone() }, ..Default::default() };
    if tag.is_empty() {
        plan.summary = "No published release yet. Nothing was downloaded.".into();
        return Ok(plan);
    }
    if !is_newer(&tag, CURRENT) {
        plan.summary = format!("You are on {CURRENT}, and {tag} is not newer. Nothing was downloaded.");
        return Ok(plan);
    }
    plan.available = true;
    match pick_asset(&payload, &|u| get_text(u, 64_000).ok()) {
        None => plan.summary = format!("Version {tag} is published, but it has no Rust build with a fingerprint, so nothing was downloaded."),
        Some((url, sha)) => {
            plan.can_install = true;
            plan.asset_url = url;
            plan.asset_sha = sha;
            plan.summary = format!("Version {tag} is ready on GitHub (you are on {CURRENT}). BabySitter did not download it yet. Click Update BabySitter to download it, check its SHA-256 fingerprint, and restart.");
            plan.confirm = format!("Download BabySitter {tag} from GitHub, check its SHA-256 fingerprint, and restart BabySitter?\n\nYour settings, memories, notes, and saved keys stay untouched.");
        }
    }
    Ok(plan)
}

/// Origin main when the git folder is on this PC, else GitHub Releases.
pub fn check() -> Result<Plan, String> {
    match find_repo() {
        Some(repo) => check_git(&repo),
        None => check_github(),
    }
}

// ---- installing ------------------------------------------------------------------------------

/// Build or download the new exe, then hand over to the helper. Ok(()) means: quit now.
pub fn install(plan: &Plan, step: &dyn Fn(&str)) -> Result<(), String> {
    if !plan.can_install {
        return Err(plan.summary.clone());
    }
    let staged = updates_dir().join("BabySitter-new.exe");
    let _ = std::fs::remove_file(&staged);
    if plan.source == "git" {
        let repo = PathBuf::from(&plan.repo);
        step("Checking local files…");
        if !dirty(&repo)?.is_empty() {
            return Err("Your project folder has unsaved edits. Nothing was overwritten.".into());
        }
        if git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"], 15)? != "main" {
            return Err("Your project folder is not on main, so it was left alone.".into());
        }
        step("Fetching latest changes from Origin main…");
        git(&repo, &["fetch", "origin", "main"], 30)?;
        step("Applying latest commits from Origin main…");
        git(&repo, &["merge", "--ff-only", "origin/main"], 30)?;
        step("Building the new BabySitter (this takes a few minutes)…");
        let cargo = cargo().ok_or("Rust (cargo) was not found on this PC.")?;
        let target = updates_dir().join("target");
        let manifest = repo.join("rust").join("Cargo.toml");
        let out = crate::platform::run_hidden(
            &[&cargo.to_string_lossy(), "build", "--release", "--manifest-path", &manifest.to_string_lossy(), "--target-dir", &target.to_string_lossy()],
            Duration::from_secs(3600),
        )
        .map_err(|e| format!("The build could not start ({e})."))?;
        if out.code != 0 {
            crate::logsetup::error(format!("Update build failed: {}", out.stderr.lines().rev().take(15).collect::<Vec<_>>().join(" | ")));
            return Err("The new version did not build, so the old one was kept. The folder has the new code; the log has the details.".into());
        }
        std::fs::copy(target.join("release").join("BabySitter.exe"), &staged).map_err(|_| "The new BabySitter.exe was missing, so the old one was kept.".to_string())?;
    } else {
        step("Downloading the new version and checking its fingerprint…");
        crate::packs::fetch_checked(&plan.asset_url, &plan.asset_sha, &staged, &mut |_| {})?;
    }
    step("Restarting BabySitter…");
    hand_over(&staged, &plan.target)
}

/// Write the plan for the helper and start it from its own copy, so nothing holds the old exe.
fn hand_over(staged: &Path, to_version: &str) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let manifest = updates_dir().join("pending-update.json");
    let plan = json!({"wait_pid": std::process::id(), "from": CURRENT, "to": to_version, "staged": staged, "target": me});
    std::fs::write(&manifest, serde_json::to_string_pretty(&plan).unwrap()).map_err(|e| e.to_string())?;
    let helper = updates_dir().join("finish-update.exe");
    std::fs::copy(staged, &helper).map_err(|e| format!("The update helper could not be prepared ({e})."))?;
    // The helper must outlive this window: it does its work after BabySitter closes. It used to be
    // tied to BabySitter like Ollama is (spawn_hidden), so Windows ended it the moment BabySitter
    // closed and the new version was never put in place. It is started on its own, and outside any
    // job BabySitter itself was started in, when Windows allows that.
    let start = |flags: u32| {
        let mut cmd = std::process::Command::new(&helper);
        cmd.args(["--finish-update", &manifest.to_string_lossy()]).current_dir(updates_dir());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(flags);
        }
        #[cfg(not(windows))]
        let _ = flags;
        cmd.spawn()
    };
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    start(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB)
        .or_else(|_| start(CREATE_NO_WINDOW))
        .map_err(|e| format!("The update helper could not start ({e})."))?;
    Ok(())
}

fn pid_alive(pid: u32) -> bool { crate::procs::list(false).iter().any(|p| p.pid == pid) }

/// The helper: wait for the old window to close, swap the exe, write a note, open it again.
pub fn finish(manifest_arg: &str) -> i32 {
    let dir = updates_dir();
    let manifest = PathBuf::from(manifest_arg);
    if manifest.parent().map(|p| p != dir).unwrap_or(true) {
        return 1;
    }
    let Some(plan) = std::fs::read_to_string(&manifest).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return 1 };
    let pid = plan["wait_pid"].as_u64().unwrap_or(0) as u32;
    for _ in 0..240 {
        if pid == 0 || !pid_alive(pid) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let (staged, target) = (PathBuf::from(plan["staged"].as_str().unwrap_or("")), PathBuf::from(plan["target"].as_str().unwrap_or("")));
    let mut failed = String::new();
    if !staged.is_file() {
        failed = "The new BabySitter.exe was missing, so the old one was kept.".into();
    } else {
        let mut ok = false;
        for _ in 0..40 {
            if std::fs::copy(&staged, &target).is_ok() {
                ok = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        if !ok {
            failed = format!("{} could not be replaced. Another program may have it open. The old version was kept. Try the update again.", target.file_name().unwrap_or_default().to_string_lossy());
        }
    }
    let mut note = json!({"from": plan["from"], "to": plan["to"]});
    if !failed.is_empty() {
        note["failed"] = json!(failed);
    }
    let _ = std::fs::write(dir.join("last-update.json"), note.to_string());
    let _ = std::fs::remove_file(&manifest);
    // The old or the new one opens either way, so a failed swap never leaves no window.
    let _ = std::process::Command::new(&target).spawn();
    if failed.is_empty() { 0 } else { 1 }
}

/// One sentence about an update that just finished, shown once.
pub fn consume_note() -> String {
    let path = updates_dir().join("last-update.json");
    let Some(note) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return String::new() };
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(updates_dir().join("BabySitter-new.exe"));
    if let Some(f) = note["failed"].as_str() {
        return f.to_string();
    }
    format!("BabySitter updated from {} to {}.", note["from"].as_str().unwrap_or("?"), note["to"].as_str().unwrap_or(CURRENT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_like_python() {
        assert!(is_newer("v0.38.0", "0.37.0"));
        assert!(is_newer("0.37.1", "0.37"));
        assert!(!is_newer("0.37.0", "0.37.0"));
        assert!(!is_newer("v0.36.9b", "0.37.0"));
        assert_eq!(cargo_version("[package]\nname = \"x\"\nversion = \"0.38.2\"\n"), "0.38.2");
    }

    #[test]
    fn only_a_fingerprinted_rust_build_is_picked() {
        let base = crate::security::RELEASE_DOWNLOAD_PREFIX;
        let sha = "a".repeat(64);
        let payload = json!({"assets": [
            {"name": "BabySitter.exe", "browser_download_url": format!("{base}v1/BabySitter.exe"), "digest": format!("sha256:{sha}")},
            {"name": "BabySitter-Rust.exe", "browser_download_url": format!("{base}v1/BabySitter-Rust.exe")},
            {"name": "SHA256SUMS.txt", "browser_download_url": format!("{base}v1/SHA256SUMS.txt")},
        ]});
        let sums = |_u: &str| Some(format!("{} *BabySitter-Rust.exe\n", "b".repeat(64)));
        assert_eq!(pick_asset(&payload, &sums), Some((format!("{base}v1/BabySitter-Rust.exe"), "b".repeat(64))));
        assert_eq!(pick_asset(&payload, &|_| None), None);
        let elsewhere = json!({"assets": [{"name": "BabySitter-Rust.exe", "browser_download_url": "https://example.com/x.exe", "digest": format!("sha256:{sha}")}]});
        assert_eq!(pick_asset(&elsewhere, &|_| None), None);
    }

    /// The helper swaps the file and writes the note. Two harmless Windows programs stand in
    /// for the old and new BabySitter (the "new" one, hostname.exe, is what gets opened).
    #[test]
    fn helper_swaps_and_notes() {
        let _env = crate::testenv::private();
        let dir = updates_dir();
        let fake = std::env::temp_dir().join(format!("bs-update-test-{}", std::process::id()));
        std::fs::create_dir_all(&fake).unwrap();
        let sys = PathBuf::from(std::env::var("SystemRoot").unwrap_or("C:/Windows".into())).join("System32");
        let (target, staged) = (fake.join("BabySitter.exe"), dir.join("BabySitter-new.exe"));
        std::fs::copy(sys.join("whoami.exe"), &target).unwrap();
        std::fs::copy(sys.join("hostname.exe"), &staged).unwrap();
        let manifest = dir.join("pending-update.json");
        std::fs::write(&manifest, json!({"wait_pid": 0, "from": "0.37.0", "to": "0.38.0", "staged": staged, "target": target}).to_string()).unwrap();
        assert_eq!(finish(&fake.join("elsewhere.json").to_string_lossy()), 1, "a plan outside the updates folder is refused");
        assert_eq!(finish(&manifest.to_string_lossy()), 0);
        assert_eq!(std::fs::read(&target).unwrap(), std::fs::read(sys.join("hostname.exe")).unwrap());
        assert!(!manifest.exists());
        assert_eq!(consume_note(), "BabySitter updated from 0.37.0 to 0.38.0.");
        assert_eq!(consume_note(), "");
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&fake);
    }

    /// The real folder on this PC: reads only (git fetch, log, status). Run by hand.
    #[test]
    #[ignore]
    fn checks_the_real_folder() {
        let plan = check().unwrap();
        eprintln!("{plan:?}");
        assert!(!plan.summary.is_empty());
    }
}
