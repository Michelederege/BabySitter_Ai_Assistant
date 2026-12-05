//! Turns words like Ctrl+Alt+F12 into a Windows hotkey (RegisterHotKey, no keyboard hook).

pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;
pub const MOD_NOREPEAT: u32 = 0x4000;
pub const EMERGENCY_ID: i32 = 1;
pub const POWER_ON_ID: i32 = 2;

const BLOCKED: &[&str] = &["CTRL+C", "CTRL+V", "CTRL+X", "CTRL+Z", "CTRL+A", "CTRL+S", "CTRL+Y", "ALT+F4", "CTRL+ESC", "CTRL+ALT+DELETE", "ALT+TAB"];

fn vk_for(key: &str) -> Result<u32, String> {
    let up = key.to_uppercase();
    if let Some(n) = up.strip_prefix('F').and_then(|r| r.parse::<u32>().ok()) {
        if (1..=24).contains(&n) { return Ok(0x70 + n - 1); }
    }
    let chars: Vec<char> = up.chars().collect();
    if chars.len() == 1 && (chars[0].is_ascii_uppercase() || chars[0].is_ascii_digit()) { return Ok(chars[0] as u32); }
    Err(format!("I don't know the key '{key}'. Use a letter, a number, or F1 through F24."))
}

fn canonical(mods: u32, key: &str) -> String {
    let mut p = vec![];
    if mods & MOD_CONTROL != 0 { p.push("Ctrl".to_string()); }
    if mods & MOD_ALT != 0 { p.push("Alt".to_string()); }
    if mods & MOD_SHIFT != 0 { p.push("Shift".to_string()); }
    if mods & MOD_WIN != 0 { p.push("Win".to_string()); }
    p.push(key.to_uppercase());
    p.join("+")
}

/// (modifier flags with no-repeat, virtual key, clean label)
pub fn parse_hotkey(text: &str) -> Result<(u32, u32, String), String> {
    let t = text.replace('-', "+");
    let parts: Vec<&str> = t.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 { return Err("Use at least one modifier, such as Ctrl+Alt+F12.".into()); }
    let mut mods = 0;
    for part in &parts[..parts.len() - 1] {
        match part.to_uppercase().as_str() {
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "ALT" => mods |= MOD_ALT,
            "SHIFT" => mods |= MOD_SHIFT,
            "WIN" | "WINDOWS" | "META" => mods |= MOD_WIN,
            _ => return Err(format!("'{part}' is not Ctrl, Alt, Shift, or Win.")),
        }
    }
    let key = parts[parts.len() - 1];
    let label = canonical(mods, key);
    if BLOCKED.contains(&label.to_uppercase().as_str()) {
        return Err(format!("{label} is reserved for Windows or for editing text. Pick another."));
    }
    let vk = vk_for(key)?;
    Ok((mods | MOD_NOREPEAT, vk, label))
}

pub fn canonical_hotkey(text: &str) -> Result<String, String> { parse_hotkey(text).map(|(_, _, l)| l) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses() {
        assert_eq!(canonical_hotkey("ctrl+alt+f12").unwrap(), "Ctrl+Alt+F12");
        assert!(canonical_hotkey("F12").is_err());
        assert!(canonical_hotkey("ctrl+c").is_err());
    }
}
