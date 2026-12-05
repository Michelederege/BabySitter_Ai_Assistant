//! Word files and plain text files as plain text, on this PC (filetext.py). The file is
//! read here and never uploaded. A Word file is a zip of XML; its words come from
//! word/document.xml. Macros, pictures and links are never run or opened.

use std::path::Path;

pub const TEXT_LIMIT: usize = 80_000;
const FILE_LIMIT: u64 = 25 * 1024 * 1024;
const PLAIN: &[&str] = &["txt", "md", "csv", "log", "json"];
const WORD: &[&str] = &["docx", "docm", "dotx"];

/// Kinds Windows would run. Opening those by voice is how a stray match becomes code running.
pub const NEVER_OPEN: &[&str] = &[
    "exe", "bat", "cmd", "com", "msi", "msix", "scr", "pif", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh",
    "hta", "reg", "lnk", "url", "jar", "py", "pyw", "appx", "cpl", "msp", "mst", "application", "appref-ms", "msc",
    "chm", "scf", "wsc", "sct", "ws", "vb", "psc1", "psd1", "gadget", "diagcab", "settingcontent-ms", "library-ms",
    "search-ms", "website", "xbap", "appxbundle", "msixbundle", "pyz", "pyc",
];

fn suffix(name: &str) -> String {
    Path::new(name.trim_end_matches([' ', '.'])).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn runs_as_program(name: &str) -> bool {
    let s = suffix(name);
    if NEVER_OPEN.contains(&s.as_str()) {
        return true;
    }
    let pathext = std::env::var("PATHEXT").unwrap_or_default().to_lowercase();
    !s.is_empty() && pathext.split(';').any(|p| p.trim().trim_start_matches('.') == s)
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(end) = tail.find(';').filter(|e| *e < 10) else { out.push('&'); rest = &tail[1..]; continue };
        let ent = &tail[1..end];
        let ch = match ent {
            "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => { out.push(c); rest = &tail[end + 1..]; }
            None => { out.push('&'); rest = &tail[1..]; }
        }
    }
    out.push_str(rest);
    out
}

/// The words of a .docx, one paragraph a line; tabs and line breaks kept.
pub fn word_text(data: &[u8], limit: usize) -> Result<String, String> {
    use std::io::Read;
    let bad = || "That Word file could not be read. It may be an old .doc, or damaged.".to_string();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| bad())?;
    let mut entry = zip.by_name("word/document.xml").map_err(|_| bad())?;
    if entry.size() > FILE_LIMIT * 4 {
        return Err("That Word file is too large to read.".into());
    }
    let mut xml = String::new();
    entry.read_to_string(&mut xml).map_err(|_| "That Word file could not be read.".to_string())?;
    let mut lines: Vec<String> = Vec::new();
    let mut size = 0;
    let mut line = String::new();
    let mut in_text = false;
    let mut i = 0;
    let b = xml.as_bytes();
    while i < b.len() {
        if b[i] == b'<' {
            let end = match xml[i..].find('>') { Some(e) => i + e, None => break };
            let tag = &xml[i + 1..end];
            let closing = tag.starts_with('/');
            let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
            match (name, closing) {
                ("w:t", false) => in_text = !tag.ends_with('/'),
                ("w:t", true) => in_text = false,
                ("w:tab", false) => line.push('\t'),
                ("w:br", false) | ("w:cr", false) => line.push('\n'),
                ("w:p", true) => {
                    let l = line.trim_end().to_string();
                    line.clear();
                    if !l.is_empty() {
                        size += l.chars().count() + 1;
                        lines.push(l);
                        if size > limit { break; }
                    }
                }
                _ => {}
            }
            i = end + 1;
        } else {
            let next = xml[i..].find('<').map(|n| i + n).unwrap_or(b.len());
            if in_text {
                line.push_str(&unescape(&xml[i..next]));
            }
            i = next;
        }
    }
    Ok(lines.join("\n").chars().take(limit).collect())
}

/// Text from a file on this PC (Word or plain text), at most TEXT_LIMIT characters.
pub fn read_file_text(path: &Path) -> Result<String, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let s = suffix(&name);
    if !PLAIN.contains(&s.as_str()) && !WORD.contains(&s.as_str()) {
        let kind = if s.is_empty() { "file without an ending".to_string() } else { format!(".{s}") };
        return Err(format!("I can read Word files and plain text files. A {kind} is not read; open it instead."));
    }
    let meta = std::fs::metadata(path).map_err(|_| "That file could not be opened.".to_string())?;
    if meta.len() > FILE_LIMIT {
        return Err("That file is larger than 25 MB, so it was not read.".into());
    }
    let data = std::fs::read(path).map_err(|_| "That file could not be opened.".to_string())?;
    text_from_bytes(&data, &name)
}

/// The text of a file already in memory (a Drive download), by its name's ending.
pub fn text_from_bytes(data: &[u8], name: &str) -> Result<String, String> {
    let s = suffix(name);
    if !PLAIN.contains(&s.as_str()) && !WORD.contains(&s.as_str()) {
        return Err(format!("{name} is not a Word file or a text file, so it was not read."));
    }
    let data = data.to_vec();
    if WORD.contains(&s.as_str()) {
        return word_text(&data, TEXT_LIMIT);
    }
    let text = if let Ok(t) = std::str::from_utf8(data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&data)) {
        t.to_string()
    } else if data.len() >= 2 && data.len() % 2 == 0 {
        let units: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let units = units.strip_prefix(&[0xFEFF]).unwrap_or(&units);
        String::from_utf16(units).unwrap_or_else(|_| data.iter().map(|b| *b as char).collect())
    } else {
        data.iter().map(|b| *b as char).collect()
    };
    Ok(text.replace("\r\n", "\n").replace('\r', "\n").chars().take(TEXT_LIMIT).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn programs_and_text() {
        assert!(super::runs_as_program("setup.exe."));
        assert!(super::runs_as_program("x.PS1"));
        assert!(!super::runs_as_program("essay.docx"));
        assert_eq!(super::unescape("a &amp; b &lt;c&gt; &#233;"), "a & b <c> é");
        let dir = std::env::temp_dir().join(format!("bs-ft-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("notes.txt");
        std::fs::write(&p, "line one\r\nline two").unwrap();
        assert_eq!(super::read_file_text(&p).unwrap(), "line one\nline two");
        assert!(super::read_file_text(&dir.join("x.pdf")).unwrap_err().contains("A .pdf is not read"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
