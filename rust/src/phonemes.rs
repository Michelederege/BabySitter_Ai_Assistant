//! Text to phonemes for Kokoro, done exactly as kokoro-onnx 0.6.1 does it:
//! phonemizer 3.6 (espeak backend, punctuation kept, stress kept) over espeak-ng 1.52.
//! Checked against Python on every spoken piece in testdata (`cargo test phonemes`).

use fancy_regex::Regex;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};

// ---- espeak-ng ----------------------------------------------------------------------

type InitFn = unsafe extern "C" fn(c_int, c_int, *const c_char, c_int) -> c_int;
type VoiceFn = unsafe extern "C" fn(*const c_char) -> c_int;
type PhonemesFn = unsafe extern "C" fn(*mut *const c_void, c_int, c_int) -> *const c_char;

struct Espeak {
    set_voice: VoiceFn,
    to_phonemes: PhonemesFn,
    voice: String,
}

// espeak-ng keeps global state: one caller at a time.
static ESPEAK: Mutex<Option<Espeak>> = Mutex::new(None);

/// The folder with espeak-ng.dll and espeak-ng-data.
pub fn espeak_folder() -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            places.push(d.join("espeak"));
        }
    }
    places.push(crate::paths::data_dir().join("models").join("espeak"));
    let repo = std::fs::read_to_string(crate::paths::data_dir().join("repo_location.txt")).unwrap_or_default();
    for root in [repo.trim().to_string(), r"C:\BabySitter".to_string()] {
        if !root.is_empty() {
            places.push(Path::new(&root).join(r".venv\Lib\site-packages\espeakng_loader"));
        }
    }
    places.into_iter().find(|p| p.join("espeak-ng.dll").is_file() && p.join("espeak-ng-data").join("phontab").is_file())
}

fn load_espeak() -> Result<Espeak, String> {
    use windows::core::{PCSTR, PCWSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR};
    let folder = espeak_folder().ok_or("espeak-ng isn't on this PC.")?;
    let dll: Vec<u16> = folder.join("espeak-ng.dll").to_string_lossy().encode_utf16().chain([0]).collect();
    let lib = unsafe { LoadLibraryExW(PCWSTR(dll.as_ptr()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }
        .map_err(|e| format!("espeak-ng could not be loaded ({e})."))?;
    let get = |name: &str| unsafe { GetProcAddress(lib, PCSTR(format!("{name}\0").as_ptr())) };
    let (Some(init), Some(voice), Some(ph)) = (get("espeak_Initialize"), get("espeak_SetVoiceByName"), get("espeak_TextToPhonemes")) else {
        return Err("espeak-ng is missing a function BabySitter needs.".into());
    };
    let init: InitFn = unsafe { std::mem::transmute(init) };
    // espeak-ng accepts the data folder itself (it holds phontab). 0x02: synchronous, no audio.
    let data = CString::new(folder.join("espeak-ng-data").to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    if unsafe { init(0x02, 0, data.as_ptr(), 0) } <= 0 {
        return Err("espeak-ng could not start.".into());
    }
    Ok(Espeak { set_voice: unsafe { std::mem::transmute(voice) }, to_phonemes: unsafe { std::mem::transmute(ph) }, voice: String::new() })
}

/// espeak's IPA for one chunk, as phonemizer's wrapper gives it ('_' between phonemes).
fn espeak_ipa(text: &str, lang: &str) -> Result<String, String> {
    let mut guard = ESPEAK.lock();
    if guard.is_none() {
        *guard = Some(load_espeak()?);
    }
    let es = guard.as_mut().unwrap();
    let voice = if lang == "en-gb" { "gmw/en" } else { "gmw/en-US" };
    if es.voice != voice {
        let name = CString::new(voice).unwrap();
        if unsafe { (es.set_voice)(name.as_ptr()) } != 0 {
            return Err(format!("espeak-ng has no voice for {lang}."));
        }
        es.voice = voice.to_string();
    }
    let c = CString::new(text.replace('\0', "")).unwrap();
    let mut ptr: *const c_void = c.as_ptr() as *const c_void;
    let mode: c_int = (('_' as c_int) << 8) | 0x02;
    let mut parts = Vec::new();
    while !ptr.is_null() {
        let out = unsafe { (es.to_phonemes)(&mut ptr, 1, mode) };
        if !out.is_null() {
            let s = unsafe { CStr::from_ptr(out) }.to_string_lossy().into_owned();
            if !s.is_empty() {
                parts.push(s);
            }
        }
    }
    Ok(parts.join(" "))
}

/// Piper's clauses: (IPA, terminator, end of sentence) for each clause espeak reads, with an
/// espeak voice name such as "en-us" or "en-gb-x-rp". The terminator is the punctuation that
/// ended the clause in the text (espeakbridge.get_phonemes reads it from espeak's flags).
pub fn piper_clauses(text: &str, voice: &str) -> Result<Vec<(String, String, bool)>, String> {
    let mut guard = ESPEAK.lock();
    if guard.is_none() {
        *guard = Some(load_espeak()?);
    }
    let es = guard.as_mut().unwrap();
    if es.voice != voice {
        let name = CString::new(voice).map_err(|e| e.to_string())?;
        if unsafe { (es.set_voice)(name.as_ptr()) } != 0 {
            return Err(format!("espeak-ng has no voice called {voice}."));
        }
        es.voice = voice.to_string();
    }
    let bytes = text.replace('\0', "");
    let c = CString::new(bytes.clone()).unwrap();
    let start = c.as_ptr() as usize;
    let mut ptr: *const c_void = c.as_ptr() as *const c_void;
    let mut out = Vec::new();
    while !ptr.is_null() {
        let before = ptr as usize - start;
        let got = unsafe { (es.to_phonemes)(&mut ptr, 1, 0x02) };
        let after = if ptr.is_null() { bytes.len() } else { ptr as usize - start };
        let phonemes = if got.is_null() { String::new() } else { unsafe { CStr::from_ptr(got) }.to_string_lossy().into_owned() };
        let consumed = bytes.get(before.min(bytes.len())..after.min(bytes.len())).unwrap_or("");
        let last_clause = ptr.is_null();
        // espeak reads one character past the clause; that character belongs to the next one.
        let mut own: Vec<char> = consumed.chars().collect();
        if !last_clause {
            own.pop();
        }
        while own.last().map(|c| c.is_whitespace()).unwrap_or(false) {
            own.pop();
        }
        let mut run = Vec::new();
        while let Some(&c) = own.last() {
            if ".?!,:;…—".contains(c) {
                run.insert(0, c);
                own.pop();
            } else {
                break;
            }
        }
        let run: String = run.into_iter().collect();
        let (term, end) = if phonemes.is_empty() && last_clause {
            (String::new(), true)
        } else if run.starts_with("...") || run.starts_with('…') {
            (String::new(), false)
        } else {
            match run.chars().next() {
                Some(c) if ".?!".contains(c) => (c.to_string(), true),
                Some('—') => (";".to_string(), false), // espeak reads a long dash as a pause
                Some(c) => (c.to_string(), false),
                None => (String::new(), last_clause),
            }
        };
        out.push((phonemes, term, end));
    }
    Ok(out)
}

// ---- phonemizer -----------------------------------------------------------------------

const INLINE_MARKS: &str = "\"«»“”‘’„‹›()[]{}";

static MARKS: Lazy<Regex> = Lazy::new(|| {
    // phonemizer's default marks ;:,.!?¡¿—…"«»“”(){}[] with ',' and '.' kept inside numbers.
    let others = regex::escape(";:!?¡¿—…\"«»“”(){}[]");
    Regex::new(&format!(r"(\s*(?:[{others}]|(?<![0-9])[,.]|[,.](?![0-9]))+\s*)+")).unwrap()
});

#[derive(Clone, Debug)]
enum Part {
    Chunk(usize),
    Mark(String),
}

fn py_strip(s: &str) -> &str { s.trim_matches(|c: char| c.is_whitespace()) }

/// phonemizer's _postprocess_line, with separator phone='' word=' ', strip=False.
fn postprocess(line: &str) -> String {
    let mut line = py_strip(line).replace('\n', " ").replace("  ", " ");
    if line.contains("__") {
        static UNDERSCORES: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new("_+").unwrap());
        line = UNDERSCORES.replace_all(&line, "_").into_owned();
    }
    let line = line.replace("_ ", " ");
    if line.is_empty() {
        return String::new();
    }
    let words: Vec<String> = line.split(' ').map(|w| format!("{}_", py_strip(w)).replace('_', "")).collect();
    words.join(" ") + " "
}

fn preserve(lines: &[String]) -> (Vec<String>, Vec<Vec<Part>>) {
    let mut chunks = Vec::new();
    let mut out = Vec::new();
    for line in lines {
        let mut parts = Vec::new();
        let mut cursor = 0;
        for m in MARKS.find_iter(line).flatten() {
            if m.start() > cursor {
                parts.push(Part::Chunk(chunks.len()));
                chunks.push(line[cursor..m.start()].to_string());
            }
            parts.push(Part::Mark(m.as_str().to_string()));
            cursor = m.end();
        }
        if cursor < line.len() {
            parts.push(Part::Chunk(chunks.len()));
            chunks.push(line[cursor..].to_string());
        }
        out.push(parts);
    }
    (chunks, out)
}

fn is_inline(mark: &str) -> bool {
    let m: String = mark.split_whitespace().collect();
    !m.is_empty() && m.chars().all(|c| INLINE_MARKS.contains(c))
}

fn inline_groups(lines: &[Vec<Part>]) -> Vec<Vec<usize>> {
    let mut groups = Vec::new();
    for parts in lines {
        let mut group: Vec<usize> = Vec::new();
        for (num, part) in parts.iter().enumerate() {
            let Part::Chunk(c) = part else { continue };
            let joins = !group.is_empty()
                && num >= 2
                && matches!(&parts[num - 2], Part::Chunk(p) if Some(p) == group.last())
                && matches!(&parts[num - 1], Part::Mark(m) if is_inline(m));
            if joins {
                group.push(*c);
            } else {
                if group.len() > 1 {
                    groups.push(std::mem::take(&mut group));
                }
                group = vec![*c];
            }
        }
        if group.len() > 1 {
            groups.push(group);
        }
    }
    groups
}

fn words(text: &str) -> Vec<&str> { text.split(' ').filter(|w| !w.is_empty()).collect() }

/// A group phonemized as a whole, cut back into one part per chunk (or None when unsure).
fn context(text: &[String], group: &[usize], phonemized: &str) -> Option<Vec<String>> {
    let counts: Vec<usize> = group.iter().map(|c| words(&text[*c]).len()).collect();
    if counts.iter().any(|c| *c == 0) || words(phonemized).len() != counts.iter().sum::<usize>() {
        return None;
    }
    let mut starts = std::collections::HashSet::new();
    let mut acc = 0;
    for c in &counts[..counts.len() - 1] {
        acc += c;
        starts.insert(acc);
    }
    let pieces: Vec<&str> = phonemized.split(' ').collect();
    let mut cuts = vec![0];
    let mut nwords = 0;
    for (num, piece) in pieces.iter().enumerate() {
        if !piece.is_empty() {
            if starts.contains(&nwords) {
                cuts.push(num);
            }
            nwords += 1;
        }
    }
    cuts.push(pieces.len());
    Some(cuts.windows(2).map(|w| pieces[w[0]..w[1]].join(" ")).collect())
}

fn restore(text: &[String], lines: &[Vec<Part>], ctx: &[(Vec<usize>, String)]) -> Vec<String> {
    let mut position: HashMap<usize, (usize, usize)> = HashMap::new();
    for (num, parts) in lines.iter().enumerate() {
        for (pos, part) in parts.iter().enumerate() {
            if let Part::Chunk(c) = part {
                position.insert(*c, (num, pos));
            }
        }
    }
    let mut in_context: HashMap<usize, String> = HashMap::new();
    for (group, phonemized) in ctx {
        let places: Vec<Option<&(usize, usize)>> = group.iter().map(|c| position.get(c)).collect();
        if places.iter().any(|p| p.is_none()) {
            continue;
        }
        let ok = places.windows(2).all(|w| {
            let (a, b) = (w[0].unwrap(), w[1].unwrap());
            *b == (a.0, a.1 + 2) && matches!(&lines[a.0][a.1 + 1], Part::Mark(m) if is_inline(m))
        });
        if !ok {
            continue;
        }
        if let Some(parts) = context(text, group, phonemized) {
            for (c, p) in group.iter().zip(parts) {
                in_context.insert(*c, p);
            }
        }
    }
    let mut out = Vec::new();
    for line in lines {
        let mut punctuated = String::new();
        let mut mark: Option<String> = None;
        for part in line {
            match part {
                Part::Mark(m) => {
                    if punctuated.ends_with(' ') {
                        punctuated.pop();
                    }
                    punctuated.push_str(m);
                    mark = Some(m.clone());
                }
                Part::Chunk(c) => {
                    let chunk = in_context.get(c).unwrap_or(&text[*c]);
                    if !chunk.is_empty() {
                        punctuated.push_str(chunk);
                        mark = None;
                    }
                }
            }
        }
        if let Some(m) = mark {
            if !m.ends_with(' ') {
                punctuated.push(' ');
            }
        }
        out.push(punctuated);
    }
    out
}

/// phonemizer.phonemize(text, lang, preserve_punctuation=True, with_stress=True).
pub fn phonemize_raw(text: &str, lang: &str) -> Result<String, String> {
    let lines: Vec<String> = text
        .trim_matches(|c| c == '\r' || c == '\n')
        .split('\n')
        .map(|l| l.trim_end_matches('\r').trim_matches(|c| c == '\r' || c == '\n').to_string())
        .filter(|l| !py_strip(l).is_empty())
        .collect();
    if lines.is_empty() {
        return Ok(String::new());
    }
    let (chunks, parts) = preserve(&lines);
    let groups = inline_groups(&parts);
    let mut all = chunks.clone();
    all.extend(groups.iter().map(|g| g.iter().map(|c| chunks[*c].as_str()).collect::<Vec<_>>().join(" ")));
    let mut done = Vec::with_capacity(all.len());
    for c in &all {
        done.push(postprocess(&espeak_ipa(c, lang)?));
    }
    let ctx: Vec<(Vec<usize>, String)> = groups.into_iter().zip(done[chunks.len()..].iter().cloned()).collect();
    Ok(restore(&done[..chunks.len()], &parts, &ctx).join("\n"))
}

/// Kokoro's tokenizer.phonemize: phonemes kept only when the model knows them.
pub fn phonemize(text: &str, lang: &str, vocab: &HashMap<char, i64>) -> Result<String, String> {
    let raw = phonemize_raw(text.trim(), lang)?;
    let kept: String = raw.chars().filter(|c| vocab.contains_key(c)).collect();
    Ok(kept.trim().to_string())
}

/// The vocabulary kokoro-onnx ships (config.json), used when the model carries none.
pub fn default_vocab() -> HashMap<char, i64> {
    static V: Lazy<HashMap<char, i64>> = Lazy::new(|| {
        let raw: HashMap<String, i64> = serde_json::from_str(include_str!("../data/kokoro_vocab.json")).unwrap_or_default();
        raw.into_iter().filter_map(|(k, v)| k.chars().next().filter(|_| k.chars().count() == 1).map(|c| (c, v))).collect()
    });
    V.clone()
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_python() {
        if super::espeak_folder().is_none() {
            eprintln!("espeak-ng not here; skipped");
            return;
        }
        let rows: Vec<serde_json::Value> = serde_json::from_str(include_str!("../testdata/phoneme_cases.json")).unwrap();
        let vocab = super::default_vocab();
        let mut bad = 0;
        for r in &rows {
            let t = r["t"].as_str().unwrap();
            for (key, lang) in [("us", "en-us"), ("gb", "en-gb")] {
                let Some(want) = r[key].as_str() else { continue };
                let got = super::phonemize(t, lang, &vocab).unwrap();
                if got != want {
                    bad += 1;
                    if bad <= 15 {
                        eprintln!("{lang} {t:?}\n  want {want:?}\n  got  {got:?}");
                    }
                }
            }
        }
        eprintln!("{} lines, {bad} differ", rows.len());
        assert_eq!(bad, 0);
    }
}
