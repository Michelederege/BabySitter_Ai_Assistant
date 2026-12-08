//! Datasheets you add, read on this PC. The text is taken out of the PDF (or Word or text
//! file) once, kept in the BabySitter folder, and the parts that bear on a question go to
//! the AI with it, so answers about a part come from its own datasheet instead of memory.
//! Nothing is uploaded; the file itself is not kept, only its words.

use crate::deskstore::{add_item, get, load_list, remove_item, Item};
use crate::pyre::rx;
use serde_json::json;
use std::path::PathBuf;

pub const FILE: &str = "datasheets.json";
const MAX_BYTES: usize = 40 * 1024 * 1024;
const MAX_TEXT: usize = 2_000_000;
const CHUNK: usize = 1100;

fn dir() -> PathBuf {
    let p = crate::paths::data_dir().join("datasheets");
    let _ = std::fs::create_dir_all(&p);
    p
}

fn text_path(id: &str) -> PathBuf {
    // Ids are made here, but keep the name to plain characters all the same.
    let safe: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    dir().join(format!("{safe}.txt"))
}

/// The words in a PDF. A damaged PDF can make the reader panic; that becomes an error.
pub fn pdf_text(data: &[u8]) -> Result<String, String> {
    let owned = data.to_vec();
    match std::panic::catch_unwind(move || pdf_extract::extract_text_from_mem(&owned)) {
        Ok(Ok(t)) => Ok(t),
        Ok(Err(e)) => Err(format!("That PDF couldn't be read ({e}).")),
        Err(_) => Err("That PDF couldn't be read: it may be damaged or locked.".into()),
    }
}

fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let l = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() {
            if !out.ends_with("\n\n") { out.push('\n'); }
        } else {
            out.push_str(&l);
            out.push('\n');
        }
    }
    out.chars().take(MAX_TEXT).collect()
}

/// A short name for the sheet from its file name: "LM7805_datasheet_rev3.pdf" -> "LM7805 datasheet rev3".
pub fn display_name(file_name: &str) -> String {
    let stem = std::path::Path::new(file_name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let n = stem.replace(['_', '-', '.'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() { "Datasheet".into() } else { n.chars().take(80).collect() }
}

/// Words in a name that pick out a part: they mix letters and digits ("lm7805", "esp32", "2n7000").
fn part_keys(name: &str) -> Vec<String> {
    crate::pyre::words(&name.to_lowercase()).into_iter()
        .filter(|w| w.len() >= 3 && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic()))
        .filter(|w| !rx(r"^(?:rev\d+|v\d+|\d+(?:st|nd|rd|th)|20\d\d\w*)$").is_full(w))
        .collect()
}

/// Read a file's words and keep them. Returns the saved entry.
pub fn add(file_name: &str, data: &[u8]) -> Result<Item, String> {
    if data.len() > MAX_BYTES { return Err("That file is over 40 MB. Pick the datasheet itself.".into()); }
    if crate::filetext::runs_as_program(file_name) { return Err("That's a program, not a datasheet. Nothing was opened.".into()); }
    let lower = file_name.to_lowercase();
    let raw = if lower.ends_with(".pdf") { pdf_text(data)? } else { crate::filetext::text_from_bytes(data, file_name)? };
    let text = clean(&raw);
    if text.split_whitespace().count() < 40 {
        return Err("That file has almost no text in it. A scanned PDF is only pictures of pages; find a version with selectable text.".into());
    }
    let name = display_name(file_name);
    // Adding the same sheet again replaces it.
    for i in load_list(FILE) {
        if get(&i, "name").eq_ignore_ascii_case(&name) { remove_inner(&i); }
    }
    let item = add_item(FILE, &[("name", json!(name)), ("chars", json!(text.chars().count())), ("words", json!(text.split_whitespace().count()))]);
    let id = get(&item, "id");
    if let Err(e) = crate::paths::write_text_safely(&text_path(&id), &text) {
        remove_item(FILE, &id);
        return Err(format!("The text couldn't be saved ({e})."));
    }
    Ok(item)
}

fn remove_inner(item: &Item) {
    let id = get(item, "id");
    let _ = std::fs::remove_file(text_path(&id));
    remove_item(FILE, &id);
}

pub fn list() -> Vec<Item> { load_list(FILE) }

pub fn remove(id: &str) {
    if let Some(i) = list().into_iter().find(|i| get(i, "id") == id) { remove_inner(&i); }
}

/// Forget the sheet whose name best matches what was said ("forget the 7805 datasheet").
pub fn remove_named(said: &str) -> Option<String> {
    let sheet = pick(said, false)?;
    let name = get(&sheet, "name");
    remove_inner(&sheet);
    Some(name)
}

/// The sheet a question is about: one whose part name it mentions, or the only/newest one when
/// it says "the datasheet". None when no sheet fits.
fn pick(question: &str, allow_newest: bool) -> Option<Item> {
    let sheets = list();
    if sheets.is_empty() { return None; }
    let q = question.to_lowercase();
    let qwords: Vec<String> = crate::pyre::words(&q);
    let mut best: Option<(usize, Item)> = None;
    for s in &sheets {
        let keys = part_keys(&get(s, "name"));
        // "7805" matches "lm7805", and "esp32" matches "esp32".
        let hits = keys.iter().filter(|k| qwords.iter().any(|w| w == *k || (w.len() >= 3 && w.chars().any(|c| c.is_ascii_digit()) && (k.ends_with(w.as_str()) || w.ends_with(k.as_str()))))).count();
        if hits > 0 && best.as_ref().is_none_or(|(b, _)| hits > *b) { best = Some((hits, s.clone())); }
    }
    if let Some((_, s)) = best { return Some(s); }
    if allow_newest && rx(r"\b(?:the|this|that|my) (?:data ?sheet|datasheet|spec sheet|sheet)\b").is_search(&q) {
        return sheets.last().cloned();
    }
    None
}

/// The name of the datasheet a question would use, if any.
pub fn sheet_for(question: &str) -> Option<String> { pick(question, true).map(|s| get(&s, "name")) }

/// The parts of a datasheet that bear on a question, for the AI: (sheet name, note), or None.
pub fn prompt_note(question: &str, limit: usize) -> Option<(String, String)> {
    let sheet = pick(question, true)?;
    let name = get(&sheet, "name");
    let text = std::fs::read_to_string(text_path(&get(&sheet, "id"))).ok()?;
    let excerpt = relevant(&text, question, limit);
    if excerpt.is_empty() { return None; }
    Some((name.clone(), format!("From the datasheet \"{name}\" that the user saved on this PC. Take values, pins and limits from it, say they come from the datasheet, and if it doesn't cover the question, say so instead of guessing. Excerpts:\n{excerpt}")))
}

const LIGHT: &[&str] = &["a", "an", "the", "is", "are", "to", "of", "and", "or", "in", "on", "for", "my", "i", "it", "that",
    "this", "what", "which", "do", "does", "how", "can", "with", "from", "at", "be", "datasheet", "sheet", "data", "say", "says", "about"];

/// The chunks that share the most words with the question (rare words count more), in page order.
pub fn relevant(text: &str, question: &str, limit: usize) -> String {
    let mut chunks: Vec<String> = vec![];
    let mut cur = String::new();
    for para in text.split("\n\n") {
        if cur.len() + para.len() > CHUNK && !cur.is_empty() { chunks.push(std::mem::take(&mut cur)); }
        if para.len() > CHUNK * 2 {
            let mut piece = String::new();
            for line in para.lines() {
                if piece.len() + line.len() > CHUNK && !piece.is_empty() { chunks.push(std::mem::take(&mut piece)); }
                piece.push_str(line);
                piece.push('\n');
            }
            if !piece.is_empty() { chunks.push(piece); }
        } else {
            cur.push_str(para);
            cur.push_str("\n\n");
        }
    }
    if !cur.trim().is_empty() { chunks.push(cur); }
    let qwords: Vec<String> = crate::pyre::words(&question.to_lowercase()).into_iter().filter(|w| !LIGHT.contains(&w.as_str()) && w.len() >= 2).collect();
    if qwords.is_empty() || chunks.is_empty() { return String::new(); }
    let lowered: Vec<String> = chunks.iter().map(|c| c.to_lowercase()).collect();
    // How many chunks hold each word: a word in every chunk tells nothing.
    let df: Vec<usize> = qwords.iter().map(|w| lowered.iter().filter(|c| c.contains(w.as_str())).count()).collect();
    let n = chunks.len() as f64;
    let mut scored: Vec<(f64, usize)> = lowered.iter().enumerate().map(|(i, c)| {
        let s: f64 = qwords.iter().zip(&df).filter(|(w, _)| c.contains(w.as_str())).map(|(_, d)| (n / (*d as f64)).ln() + 0.3).sum();
        (s, i)
    }).filter(|(s, _)| *s > 0.0).collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut picked: Vec<usize> = vec![];
    let mut used = 0;
    for (_, i) in scored {
        let len = chunks[i].len();
        if used + len > limit { continue; }
        used += len;
        picked.push(i);
        if used > limit * 9 / 10 { break; }
    }
    picked.sort();
    picked.iter().map(|i| chunks[*i].trim().to_string()).collect::<Vec<_>>().join("\n[…]\n")
}

pub fn list_speech(items: &[Item]) -> String {
    match items.len() {
        0 => "You haven't added any datasheets. Add one on the Desk page; it's read on this PC.".into(),
        1 => format!("One datasheet: {}.", get(&items[0], "name")),
        n => format!("{n} datasheets: {}.", items.iter().map(|i| get(i, "name")).collect::<Vec<_>>().join(", ")),
    }
}

/// "what datasheets do I have", "forget the 7805 datasheet".
pub fn command(text: &str) -> Option<crate::commands::QuickCommand> {
    use crate::commands::QuickCommand;
    let l = text.trim().to_lowercase();
    let l = l.trim_end_matches(['.', '!', '?']);
    if rx(r"^(?:what|which) (?:data ?sheets|datasheets) (?:do i have|have i (?:added|saved))|^(?:list|show|read)(?: me)? (?:my|the) (?:data ?sheets|datasheets)$|^my (?:data ?sheets|datasheets)$").is_search(l) {
        return Some(QuickCommand::new("datasheets_list"));
    }
    if let Some(c) = rx(r"^(?:forget|delete|remove) (?:the |my )?(.+?) (?:data ?sheet|datasheet)$").search(l) {
        return Some(QuickCommand::new("datasheet_forget").detail(crate::pyre::gs(&c, 1)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small real PDF with one page of text, built here so the test needs no file.
    fn tiny_pdf(lines: &[&str]) -> Vec<u8> {
        let mut content = String::from("BT /F1 10 Tf 50 750 Td 12 TL\n");
        for l in lines { content += &format!("({}) Tj T*\n", l.replace('(', "\\(").replace(')', "\\)")); }
        content += "ET";
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
            format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), content),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = vec![];
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for o in offsets { out.extend(format!("{o:010} 00000 n \n").as_bytes()); }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }

    #[test]
    fn reads_a_pdf_and_finds_the_right_part() {
        let _private = crate::testenv::private();
        for i in list() { remove(&get(&i, "id")); }
        let mut lines = vec!["LM7805 Positive Voltage Regulator", "Absolute Maximum Ratings", "Input voltage 35 V maximum",
            "Operating junction temperature 0 to 125 C", "Pin 1 Input, Pin 2 Ground, Pin 3 Output"];
        let filler = "The device includes internal current limiting and thermal shutdown for safe operation in many designs";
        for _ in 0..6 { lines.push(filler); }
        let pdf = tiny_pdf(&lines);
        let text = pdf_text(&pdf).expect("pdf text");
        assert!(text.contains("Absolute Maximum Ratings"), "{text}");

        let item = add("LM7805_datasheet_rev2.pdf", &pdf).expect("add");
        assert_eq!(get(&item, "name"), "LM7805 datasheet rev2");
        let (name, note) = prompt_note("what's the max input voltage of the 7805", 3000).expect("note");
        assert_eq!(name, "LM7805 datasheet rev2");
        assert!(note.contains("Input voltage 35 V"), "{note}");
        assert!(prompt_note("what does the datasheet say about pin 2", 3000).is_some());
        assert!(prompt_note("what's the weather tomorrow", 3000).is_none());
        assert!(add("scan.pdf", &tiny_pdf(&["Page 1"])).unwrap_err().contains("almost no text"));
        assert!(pdf_text(b"%PDF-1.4 not really").is_err());
        assert_eq!(remove_named("the 7805").as_deref(), Some("LM7805 datasheet rev2"));
        assert!(list().is_empty());
    }

    #[test]
    fn commands() {
        assert_eq!(command("what datasheets do I have").map(|q| q.kind), Some("datasheets_list".into()));
        let q = command("forget the LM7805 datasheet").unwrap();
        assert_eq!((q.kind.as_str(), q.detail.as_str()), ("datasheet_forget", "lm7805"));
        assert!(command("what is a datasheet").is_none());
        assert_eq!(part_keys("esp32-wroom-32e datasheet en rev1"), vec!["esp32", "32e"]);
    }
}
