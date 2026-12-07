//! The screen: monitors, a picture of one (in memory only), and its words read by
//! Windows' own text recognition (screenwatch.py, pictures.py). Nothing is saved to disk.

use base64::Engine;
use std::io::Write;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub number: i64,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
}

impl Monitor {
    pub fn label(&self) -> String {
        let shape = if self.height > self.width { "portrait" } else { "landscape" };
        let main = if self.primary { ", main" } else { "" };
        format!("monitor {} ({} by {}, {shape}{main})", self.number, self.width, self.height)
    }
}

/// Windows' monitors with its own display numbers, in number order.
#[cfg(windows)]
pub fn monitors() -> Vec<Monitor> {
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
    unsafe extern "system" fn each(h: HMONITOR, _dc: HDC, _r: *mut RECT, data: LPARAM) -> BOOL {
        let found = &mut *(data.0 as *mut Vec<Monitor>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(h, &mut info as *mut _ as *mut MONITORINFO).as_bool() {
            let dev = String::from_utf16_lossy(&info.szDevice);
            let digits: String = dev.trim_end_matches('\0').chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
            let number = digits.parse().unwrap_or(found.len() as i64 + 1);
            let r = info.monitorInfo.rcMonitor;
            found.push(Monitor { number, x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top, primary: info.monitorInfo.dwFlags & 1 == 1 });
        }
        BOOL(1)
    }
    let mut found: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found.sort_by_key(|m| m.number);
    found
}

#[cfg(not(windows))]
pub fn monitors() -> Vec<Monitor> {
    vec![]
}

pub fn cursor() -> Option<(i32, i32)> {
    #[cfg(windows)]
    unsafe {
        let mut p = windows::Win32::Foundation::POINT::default();
        if windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p).is_ok() {
            return Some((p.x, p.y));
        }
    }
    None
}

/// The monitors meant by a spec, or ([], what to say).
pub fn pick(spec: &str, monitors: &[Monitor], cursor: Option<(i32, i32)>) -> (Vec<Monitor>, String) {
    if monitors.is_empty() {
        return (vec![], "I can't find a monitor.".into());
    }
    let main = || monitors.iter().find(|m| m.primary).unwrap_or(&monitors[0]).clone();
    if !spec.is_empty() && spec.chars().all(|c| c.is_ascii_digit()) {
        let wanted: i64 = spec.parse().unwrap_or(0);
        let chosen: Vec<Monitor> = monitors.iter().filter(|m| m.number == wanted).cloned().collect();
        if chosen.is_empty() {
            let plural = if monitors.len() == 1 { "monitor" } else { "monitors" };
            let nums: Vec<String> = monitors.iter().map(|m| m.number.to_string()).collect();
            return (vec![], format!("I only see {} {plural}, numbered {}.", monitors.len(), nums.join(", ")));
        }
        return (chosen, String::new());
    }
    let mut ordered = monitors.to_vec();
    match spec {
        "all" => (monitors.to_vec(), String::new()),
        "primary" => (vec![main()], String::new()),
        "left" | "right" => {
            ordered.sort_by(|a, b| (a.x as f64 + a.width as f64 / 2.0).total_cmp(&(b.x as f64 + b.width as f64 / 2.0)));
            (vec![if spec == "left" { ordered[0].clone() } else { ordered[ordered.len() - 1].clone() }], String::new())
        }
        "top" | "bottom" => {
            ordered.sort_by(|a, b| (a.y as f64 + a.height as f64 / 2.0).total_cmp(&(b.y as f64 + b.height as f64 / 2.0)));
            (vec![if spec == "top" { ordered[0].clone() } else { ordered[ordered.len() - 1].clone() }], String::new())
        }
        "portrait" | "landscape" => match monitors.iter().find(|m| (m.height > m.width) == (spec == "portrait")) {
            Some(m) => (vec![m.clone()], String::new()),
            None => (vec![], format!("None of your monitors is {spec}.")),
        },
        "cursor" if cursor.is_some() => {
            let (x, y) = cursor.unwrap();
            match monitors.iter().find(|m| m.x <= x && x < m.x + m.width && m.y <= y && y < m.y + m.height) {
                Some(m) => (vec![m.clone()], String::new()),
                None => (vec![main()], String::new()),
            }
        }
        _ => (vec![main()], String::new()),
    }
}

pub fn spoken_monitors(monitors: &[Monitor]) -> String {
    match monitors.len() {
        0 => "I can't find a monitor.".into(),
        1 => format!("You have one monitor: {}.", monitors[0].label()),
        n => format!("You have {n} monitors: {}.", monitors.iter().map(|m| m.label()).collect::<Vec<_>>().join("; ")),
    }
}

// ---- pictures ----------------------------------------------------------------

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// A picture of one monitor, taken now, kept in memory.
#[cfg(windows)]
pub fn grab(m: &Monitor) -> Option<Picture> {
    use windows::Win32::Graphics::Gdi::*;
    if m.width <= 0 || m.height <= 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, m.width, m.height);
        let old = SelectObject(mem, bmp);
        let ok = BitBlt(mem, 0, 0, m.width, m.height, screen, m.x, m.y, SRCCOPY | CAPTUREBLT).is_ok();
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = m.width;
        info.bmiHeader.biHeight = -m.height; // top-down
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        let mut bgra = vec![0u8; (m.width * m.height * 4) as usize];
        let lines = if ok { GetDIBits(mem, bmp, 0, m.height as u32, Some(bgra.as_mut_ptr() as *mut _), &mut info, DIB_RGB_COLORS) } else { 0 };
        SelectObject(mem, old);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if lines == 0 {
            return None;
        }
        let mut rgb = Vec::with_capacity((m.width * m.height * 3) as usize);
        for px in bgra.chunks_exact(4) {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        Some(Picture { width: m.width as u32, height: m.height as u32, rgb })
    }
}

#[cfg(not(windows))]
pub fn grab(_m: &Monitor) -> Option<Picture> {
    None
}

/// Shrink by averaging the source pixels each new pixel covers (smooth, like Qt's).
pub fn scaled(p: &Picture, w: u32, h: u32) -> Picture {
    if (w, h) == (p.width, p.height) || w == 0 || h == 0 {
        return Picture { width: p.width, height: p.height, rgb: p.rgb.clone() };
    }
    let mut out = vec![0u8; (w * h * 3) as usize];
    let (sx, sy) = (p.width as f64 / w as f64, p.height as f64 / h as f64);
    for y in 0..h {
        let y0 = (y as f64 * sy) as u32;
        let y1 = (((y + 1) as f64 * sy) as u32).clamp(y0 + 1, p.height);
        for x in 0..w {
            let x0 = (x as f64 * sx) as u32;
            let x1 = (((x + 1) as f64 * sx) as u32).clamp(x0 + 1, p.width);
            let mut sum = [0u32; 3];
            for yy in y0..y1 {
                let row = (yy * p.width) as usize * 3;
                for xx in x0..x1 {
                    let i = row + xx as usize * 3;
                    sum[0] += p.rgb[i] as u32;
                    sum[1] += p.rgb[i + 1] as u32;
                    sum[2] += p.rgb[i + 2] as u32;
                }
            }
            let n = (y1 - y0) * (x1 - x0);
            let o = ((y * w + x) * 3) as usize;
            for c in 0..3 {
                out[o + c] = (sum[c] / n) as u8;
            }
        }
    }
    Picture { width: w, height: h, rgb: out }
}

pub fn png(p: &Picture) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut buf, p.width, p.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        if let Ok(mut w) = enc.write_header() {
            let _ = w.write_image_data(&p.rgb);
        }
    }
    buf
}

pub fn png_base64(p: &Picture) -> String {
    base64::engine::general_purpose::STANDARD.encode(png(p))
}

/// Keep the long edge at or under the limit (pictures.scaled_size).
pub fn scaled_size(width: u32, height: u32, limit: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= limit || long == 0 {
        return (width, height);
    }
    let scale = limit as f64 / long as f64;
    (((width as f64 * scale) as u32).max(1), ((height as f64 * scale) as u32).max(1))
}

/// Qwen counts one image token per 32 by 32 patch. An estimate.
pub fn image_tokens(width: u32, height: u32) -> u32 {
    if width == 0 || height == 0 {
        return 0;
    }
    ((width as u64 * height as u64) / 1024).max(1) as u32
}

/// Shrink until the picture and a short conversation share one context.
pub fn fit_screenshot(width: u32, height: u32, edge: u32, num_ctx: u32) -> (u32, u32) {
    let (mut w, mut h) = scaled_size(width, height, edge);
    let budget = 256.max(num_ctx as i64 - 1200) as u32;
    while image_tokens(w, h) > budget && w.max(h) > 256 {
        (w, h) = scaled_size(w, h, 256.max((w.max(h) as f64 * 0.8) as u32));
    }
    (w, h)
}

// ---- the words on it ---------------------------------------------------------

const OCR_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Storage.Streams.InMemoryRandomAccessStream, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Storage.Streams.DataWriter, Windows.Foundation, ContentType = WindowsRuntime]
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
function Wait-Op($op, [Type]$type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(-1) | Out-Null; $t.Result }
$bytes = [Convert]::FromBase64String([Console]::In.ReadToEnd())
$stream = New-Object Windows.Storage.Streams.InMemoryRandomAccessStream
$writer = New-Object Windows.Storage.Streams.DataWriter($stream)
$writer.WriteBytes($bytes)
$null = Wait-Op ($writer.StoreAsync()) ([UInt32])
$null = Wait-Op ($writer.FlushAsync()) ([Boolean])
$writer.DetachStream() | Out-Null
$stream.Seek(0)
$decoder = Wait-Op ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bitmap = Wait-Op ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
if ($null -eq $engine) { throw 'No Windows text recognition language is installed.' }
$result = Wait-Op ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
foreach ($line in $result.Lines) { $line.Text }
"#;

/// Every line Windows' text recognition finds in a PNG, top to bottom. Runs on this PC.
pub fn read_text(png: &[u8]) -> Result<Vec<String>, String> {
    use std::process::Stdio;
    if png.is_empty() {
        return Ok(vec![]);
    }
    let script: Vec<u8> = OCR_SCRIPT.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(script);
    let mut cmd = crate::platform::hidden("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &encoded])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("Windows PowerShell could not start ({e})."))?;
    crate::platform::end_with_this_app(child.id());
    if let Some(mut input) = child.stdin.take() {
        let data = base64::engine::general_purpose::STANDARD.encode(png);
        std::thread::spawn(move || {
            let _ = input.write_all(data.as_bytes());
        });
    }
    let out_pipe = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut s = Vec::new();
        if let Some(mut p) = out_pipe {
            let _ = std::io::Read::read_to_end(&mut p, &mut s);
        }
        s
    });
    let started = Instant::now();
    let status = loop {
        if let Ok(Some(st)) = child.try_wait() {
            break st;
        }
        if started.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Reading the screen took too long.".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out = String::from_utf8_lossy(&reader.join().unwrap_or_default()).into_owned();
    if !status.success() {
        return Err("Windows could not read the text on the screen.".into());
    }
    Ok(out.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
}

const STOP_WORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "of", "to", "in", "on", "at", "is", "it", "this", "that", "what", "whats",
    "what's", "does", "do", "say", "says", "me", "my", "i", "you", "can", "could", "tell", "about", "for",
    "with", "screen", "monitor", "one", "two", "here", "there", "see", "look", "read", "which", "how", "are",
    "be", "please", "show", "where", "who", "why", "when", "was", "were", "it's", "its", "they", "their",
];

fn key_words(text: &str) -> std::collections::HashSet<String> {
    crate::pyre::words(&text.to_lowercase())
        .into_iter()
        .filter(|w| !STOP_WORDS.contains(&w.as_str()) && w.chars().count() > 1)
        .map(|w| w.chars().take(5).collect())
        .collect()
}

/// The screen's lines that matter to the question, in screen order, inside a budget.
pub fn relevant_text(lines: &[String], question: &str, limit: usize) -> String {
    let lines: Vec<&String> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
    let whole = lines.iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n");
    if whole.chars().count() <= limit {
        return whole;
    }
    let len = |s: &str| s.chars().count();
    let wanted = key_words(question);
    let scores: Vec<usize> = lines.iter().map(|l| key_words(l).intersection(&wanted).count()).collect();
    if wanted.is_empty() || scores.iter().all(|s| *s == 0) {
        let mut out = Vec::new();
        let mut used = 0;
        for l in &lines {
            if used + len(l) + 1 > limit {
                break;
            }
            out.push(l.as_str());
            used += len(l) + 1;
        }
        return out.join("\n") + "\n…";
    }
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|a, b| scores[*b].cmp(&scores[*a]).then(a.cmp(b)));
    let mut keep = std::collections::BTreeSet::new();
    let mut used = 0;
    for index in order {
        if scores[index] == 0 {
            break;
        }
        let block: Vec<usize> = (index.saturating_sub(2)..(index + 3).min(lines.len())).filter(|i| !keep.contains(i)).collect();
        let cost: usize = block.iter().map(|i| len(lines[*i]) + 1).sum();
        if used + cost > limit {
            continue;
        }
        keep.extend(block);
        used += cost;
    }
    let mut out: Vec<&str> = Vec::new();
    let mut previous: i64 = -2;
    for index in keep {
        if index as i64 != previous + 1 && !out.is_empty() {
            out.push("…");
        }
        out.push(lines[index]);
        previous = index as i64;
    }
    out.join("\n")
}

/// How much of the text reads as real words. Desktop icons over a wallpaper come out near 0.5.
pub fn clean_share(text: &str) -> f64 {
    static CLEAN: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"^[A-Za-z][a-z]{1,}$|^[A-Z]{2,}$|^\$?\d[\d.,:/%]*$").unwrap());
    let tokens: Vec<&str> = text.split_whitespace().map(|t| t.trim_matches(|c| ".,:;()'\"!?-".contains(c))).filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return 1.0;
    }
    tokens.iter().filter(|t| CLEAN.is_match(t)).count() as f64 / tokens.len() as f64
}

/// What the model is told about the picture it's given.
pub fn screen_note(label: &str, text: &str) -> String {
    if text.trim().is_empty() {
        return format!("The picture is {label}. Windows found no readable text on it.");
    }
    let warning = if clean_share(text) < 0.62 {
        " Much of it is garbled, probably labels over pictures or icons: go by the picture for those, and never guess a name or a word you can't read."
    } else {
        ""
    };
    format!(
        "The picture is {label}, taken just now. Windows read this text on it (exact words, possibly a few recognition slips). Use it to answer, quote it exactly when asked, and say so if the answer isn't on the screen. Answer as someone looking at the screen: don't mention this text, how it was read, or any slips in it.{warning}\n{text}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_picks() {
        assert_eq!(scaled_size(2560, 1440, 1280), (1280, 720));
        assert_eq!(fit_screenshot(2560, 1440, 896, 4096), (896, 503));
        let ms = vec![
            Monitor { number: 1, x: 0, y: 0, width: 2560, height: 1440, primary: true },
            Monitor { number: 2, x: -1080, y: 0, width: 1080, height: 1920, primary: false },
        ];
        assert_eq!(pick("left", &ms, None).0[0].number, 2);
        assert_eq!(pick("portrait", &ms, None).0[0].number, 2);
        assert_eq!(pick("3", &ms, None).1, "I only see 2 monitors, numbered 1, 2.");
        assert_eq!(pick("cursor", &ms, Some((-5, 10))).0[0].number, 2);
        assert_eq!(spoken_monitors(&ms[..1]), "You have one monitor: monitor 1 (2560 by 1440, landscape, main).");
        let p = Picture { width: 4, height: 2, rgb: vec![200; 24] };
        let s = scaled(&p, 2, 1);
        assert_eq!((s.width, s.height, s.rgb[0]), (2, 1, 200));
        assert_eq!(&png(&s)[1..4], b"PNG");
    }

    #[test]
    fn matches_python() {
        let c: serde_json::Value = serde_json::from_str(include_str!("../testdata/screen_case.json")).unwrap();
        let lines: Vec<String> = c["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
        assert_eq!(relevant_text(&lines, "what is the invoice total?", 400), c["a"].as_str().unwrap());
        assert_eq!(relevant_text(&lines, "hello", 300), c["b"].as_str().unwrap());
        assert!((clean_share("File Edit View x9#k ICONS $4.50 qz") - c["c"].as_f64().unwrap()).abs() < 1e-9);
    }
}

// ---- the browser on a monitor ----------------------------------------------------------

const BROWSERS: &[&str] = &["duckduckgo.exe", "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe"];

#[derive(Clone, Debug, PartialEq)]
pub struct BrowserPage {
    pub url: String,
    pub title: String,
    pub browser: String,
}

/// "Climate - Wikipedia - Google Chrome" is "Climate - Wikipedia".
pub fn page_title(window_title: &str) -> String {
    static TAIL: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| {
        regex::Regex::new(r"(?i)\s+[-—–]\s+(?:DuckDuckGo|Google Chrome|Microsoft\u{200b}?\s*Edge|Mozilla Firefox|Brave|Opera|Vivaldi|Arc)$|\s+and \d+ more pages?$").unwrap()
    });
    let mut title = window_title.to_string();
    // Whatever the Windows default browser is called, its name comes off the end too.
    let default_name = crate::platform::default_browser().map(|d| d.1).unwrap_or_default();
    for _ in 0..2 {
        title = TAIL.replace(&title, "").trim().to_string();
        if !default_name.is_empty() {
            for sep in [" - ", " — ", " – "] {
                let tail = format!("{sep}{default_name}");
                if title.to_lowercase().ends_with(&tail.to_lowercase()) {
                    title.truncate(title.len() - tail.len());
                }
            }
        }
    }
    title.replace("Personal - Microsoft", "").trim_matches(|c| " -—–".contains(c)).to_string()
}

/// The address bar's text as a full address. "en.wikipedia.org/wiki/X" gets the https scheme back.
pub fn clean_address(value: &str) -> String {
    static SCHEME: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"(?i)^[a-z][a-z0-9+.-]*://").unwrap());
    static HTTP: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"(?i)^https?:/").unwrap());
    static BARE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"(?i)^[\w.-]+\.[a-z]{2,}(?:[:/?#].*)?$").unwrap());
    let text = value.trim();
    if text.is_empty() || text.contains(' ') {
        return String::new();
    }
    if SCHEME.is_match(text) {
        return if HTTP.is_match(text) { text.to_string() } else { String::new() };
    }
    if BARE.is_match(text) {
        return format!("https://{text}");
    }
    String::new()
}

/// (hwnd, exe, title, rect), front-most first.
#[cfg(windows)]
fn browser_windows() -> Vec<(isize, String, String, (i32, i32, i32, i32))> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::*;
    let names: std::collections::HashMap<u32, String> = crate::procs::list(false).into_iter().map(|p| (p.pid, p.name.to_lowercase())).collect();
    struct Ctx {
        names: std::collections::HashMap<u32, String>,
        found: Vec<(isize, String, String, (i32, i32, i32, i32))>,
        /// The Windows default browser's program, so any default counts, not only the ones listed.
        default: String,
    }
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
        let ctx = &mut *(data.0 as *mut Ctx);
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Some(exe) = ctx.names.get(&pid).cloned() else { return BOOL(1) };
        if !BROWSERS.contains(&exe.as_str()) && (ctx.default.is_empty() || exe != ctx.default) {
            return BOOL(1);
        }
        let len = GetWindowTextLengthW(hwnd);
        if len == 0 {
            return BOOL(1);
        }
        let mut buf = vec![0u16; len as usize + 1];
        let n = GetWindowTextW(hwnd, &mut buf);
        let mut r = RECT::default();
        let _ = GetWindowRect(hwnd, &mut r);
        ctx.found.push((hwnd.0 as isize, exe, String::from_utf16_lossy(&buf[..n as usize]), (r.left, r.top, r.right, r.bottom)));
        BOOL(1)
    }
    let default = crate::platform::default_browser().map(|d| d.0).unwrap_or_default();
    let mut ctx = Ctx { names, found: vec![], default };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.found
}

fn overlap(r: (i32, i32, i32, i32), m: &Monitor) -> i64 {
    let w = r.2.min(m.x + m.width) - r.0.max(m.x);
    let h = r.3.min(m.y + m.height) - r.1.max(m.y);
    (w.max(0) as i64) * (h.max(0) as i64)
}

const ADDRESS_SCRIPT: &str = r#"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$A = [System.Windows.Automation.AutomationElement]
$el = $A::FromHandle([IntPtr]__HWND__)
$cond = New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)
$e = $el.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
if ($e) { $p = $null; if ($e.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$p)) { $p.Current.Value } }
"#;

/// The front-most browser window on these monitors, and the address it shows. Only reads.
pub fn browser_page(monitors: &[Monitor]) -> Option<BrowserPage> {
    #[cfg(windows)]
    {
        for (hwnd, exe, title, rect) in browser_windows() {
            if !monitors.iter().any(|m| overlap(rect, m) > 0) {
                continue;
            }
            let script: Vec<u8> = ADDRESS_SCRIPT.replace("__HWND__", &hwnd.to_string()).encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            let encoded = base64::engine::general_purpose::STANDARD.encode(script);
            let value = crate::platform::run_hidden(
                &["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &encoded],
                Duration::from_secs(15),
            )
            .ok()
            .filter(|o| o.code == 0)
            .map(|o| o.stdout.trim().lines().next().unwrap_or("").to_string())
            .unwrap_or_default();
            return Some(BrowserPage { url: clean_address(&value), title: page_title(&title), browser: exe });
        }
    }
    let _ = monitors;
    None
}

#[cfg(test)]
mod browser_tests {
    #[test]
    fn titles_and_addresses() {
        assert_eq!(super::page_title("Climate - Wikipedia - Google Chrome"), "Climate - Wikipedia");
        assert_eq!(super::page_title("Bees and 3 more pages - Personal - Microsoft\u{200b} Edge"), "Bees and 3 more pages - Personal");
        assert_eq!(super::clean_address("en.wikipedia.org/wiki/X"), "https://en.wikipedia.org/wiki/X");
        assert_eq!(super::clean_address("file:///C:/x.html"), "");
        assert_eq!(super::clean_address("search words here"), "");
    }
}
