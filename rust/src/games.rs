//! Decides when a game is running: a name you typed, or a program from a store's install folder.

pub const STORE_FOLDERS: &[&str] = &["steamapps", "xboxgames", "gog games", "epic games", "riot games"];
pub const EXAMPLE_PATHS: &[&str] = &[
    r"D:\SteamLibrary\steamapps\common\Baldurs Gate 3\bin\bg3.exe",
    r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe",
    r"C:\XboxGames\Forza Horizon 5\Content\ForzaHorizon5.exe",
    r"D:\SteamLibrary\steamapps\common\TheSetup\game.exe",
    r"D:\SteamLibrary\steamapps\common\Steamworks Shared\_CommonRedist\vcredist\2019\VC_redist.x64.exe",
    r"C:\Riot Games\Riot Client\RiotClientServices.exe",
    r"D:\Games\Tools\obs64.exe",
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
];
const NOT_THE_GAME: &[&str] = &["launcher", "riot client", "riotclient", "battle.net", "crashhandler", "crash handler",
    "crashreport", "easyanticheat", "anticheat", "vanguard", "redist", "vcredist", "directx", "dxsetup", "dotnet",
    "unins", "setup", "installer"];
const HELPER_FOLDERS: &[&str] = &["_commonredist", "commonredist", "redist", "redistributables", "vcredist", "directx",
    "dotnet", "easyanticheat", "battleye", "riot client", "installer", "installers", "launcher"];

pub fn looks_like_game_path(path: &str) -> bool {
    let lowered = path.replace('\\', "/").to_lowercase();
    if !lowered.ends_with(".exe") { return false; }
    let parts: Vec<&str> = lowered.split('/').map(str::trim).filter(|p| !p.is_empty()).collect();
    let Some((file, folders)) = parts.split_last() else { return false };
    if !folders.iter().any(|f| STORE_FOLDERS.contains(f)) { return false; }
    if folders.iter().any(|f| HELPER_FOLDERS.contains(f)) { return false; }
    !NOT_THE_GAME.iter().any(|w| file.contains(w))
}

pub fn classified_examples() -> Vec<(String, bool)> {
    EXAMPLE_PATHS.iter().map(|p| (p.to_string(), looks_like_game_path(p))).collect()
}

#[derive(Default)]
pub struct GameWatch { pub suppressed: Option<String> }

impl GameWatch {
    pub fn suppress(&mut self, name: Option<String>) { self.suppressed = name; }
    pub fn auto_switch_target(&mut self, running: Option<&str>) -> Option<String> {
        let r = match running { None => { self.suppressed = None; return None; } Some(r) => r };
        if let Some(s) = &self.suppressed { if s.eq_ignore_ascii_case(r) { return None; } }
        Some(r.to_string())
    }
}

pub fn clean_process_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim().trim_matches('"').trim();
    if trimmed.is_empty() { return Err("Type the program name, for example game.exe.".into()); }
    let base = trimmed.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string();
    if base.is_empty() || base == "." || base == ".." { return Err("That is not a program name.".into()); }
    if base.chars().any(|c| "\\/:*?\"<>|".contains(c)) { return Err("A program name cannot include \\ / : * ? \" < > |.".into()); }
    if base.chars().count() > 120 { return Err("That program name is too long.".into()); }
    Ok(base)
}

pub fn first_matching_game(watchlist: &[String], running: &std::collections::HashSet<String>) -> Option<String> {
    let lower: std::collections::HashSet<String> = running.iter().map(|n| n.to_lowercase()).collect();
    watchlist.iter().find(|e| lower.contains(&e.to_lowercase())).cloned()
}

pub fn should_hide_orb(enabled: bool, foreground: Option<&str>, watchlist: &[String], detected: Option<&str>) -> bool {
    let Some(fg) = foreground.filter(|f| enabled && !f.is_empty()) else { return false };
    if let Some(d) = detected { if d.eq_ignore_ascii_case(fg) { return true; } }
    let set = std::iter::once(fg.to_string()).collect();
    first_matching_game(watchlist, &set).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn examples() {
        let got: Vec<bool> = classified_examples().into_iter().map(|(_, b)| b).collect();
        assert_eq!(got, vec![true, true, true, true, false, false, false, false]);
    }
}
