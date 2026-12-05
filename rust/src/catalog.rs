//! Every voice, model pack and narrator, from the Python app's own tables
//! (tools/voice_catalog.py writes data/voices.json, built into the exe).

use once_cell::sync::Lazy;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Voice {
    pub name: String,
    /// "kokoro", "piper", "supertonic" or "natural"
    pub engine: String,
    pub accent: String,
    pub pack: String,
    /// The speaker inside a pack (a number for Piper), the Supertonic style, the narrator id, or "own".
    pub speaker: String,
    pub licence: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PackInfo {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub size_mb: u32,
    pub archive: Option<(String, String)>,
    /// (path under base, sha256)
    pub files: Vec<(String, String)>,
    pub base: String,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Narrator {
    pub id: String,
    pub name: String,
    pub accent: String,
    pub licence: String,
    pub sha256: String,
    pub source: String,
    pub member: String,
    pub config: String,
    pub row: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Own {
    pub id: String,
    pub name: String,
    pub passage: String,
    pub consent: String,
    pub seconds: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Chatterbox {
    pub needs_mib: u64,
    pub torch_index: String,
    pub torch: Vec<String>,
    pub packages: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Catalog {
    pub voices: Vec<Voice>,
    /// (accent, name, engine label, where) in the Voice tab's order
    pub order: Vec<(String, String, String, String)>,
    pub packs: Vec<PackInfo>,
    pub narrators: Vec<Narrator>,
    pub own: Own,
    pub chatterbox: Chatterbox,
}

pub static CATALOG: Lazy<Catalog> = Lazy::new(|| serde_json::from_str(include_str!("../data/voices.json")).expect("voices.json"));

/// A Piper, Supertonic or natural voice by its saved name.
pub fn extra(name: &str) -> Option<&'static Voice> {
    CATALOG.voices.iter().find(|v| v.name == name && v.engine != "kokoro")
}

pub fn pack(id: &str) -> Option<&'static PackInfo> { CATALOG.packs.iter().find(|p| p.id == id) }

pub fn narrator(id: &str) -> Option<&'static Narrator> { CATALOG.narrators.iter().find(|n| n.id == id) }

/// A voice the Chatterbox helper speaks: a narrator, or your own recording.
pub fn is_natural(name: &str) -> bool { name.starts_with("Narrator: ") || name == CATALOG.own.name }

#[cfg(test)]
mod tests {
    #[test]
    fn loads_the_same_lists_as_python() {
        let c = &*super::CATALOG;
        assert_eq!(c.voices.len(), 216);
        assert_eq!(c.narrators.len(), 8);
        assert!(super::pack("piper-vctk").unwrap().archive.is_some());
        assert_eq!(super::pack("supertonic").unwrap().files.len(), 16);
        assert_eq!(super::extra("Piper VCTK: p236").unwrap().speaker, "1");
        assert!(super::is_natural("Narrator: Linda Johnson (LJ Speech)"));
        assert!(super::extra("Kokoro: Heart").is_none());
    }
}
