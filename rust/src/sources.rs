//! The sources library: citations you chose to keep, in projects ("History paper"), each with the question it
//! answered. Only real pages go in: one you cited from the browser, or one a web search answer was built from.
//! Nothing here is made up, and nothing leaves this PC.

use crate::citations::{self as c, Source};
use crate::commands::QuickCommand;
use crate::deskstore::{add_item, get, load_list, remove_item, Item};
use crate::pyre::{gs, rx, squash, words};
use serde_json::{json, Value};

pub const FILE: &str = "sources.json";
const META: &str = "sources_meta.json";
pub const GENERAL: &str = "General";

// ---- the project you're working on -------------------------------------------------------------

pub fn current_project() -> String {
    let path = crate::paths::data_dir().join(META);
    crate::paths::read_text_patiently(&path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("project").and_then(|p| p.as_str()).map(String::from))
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| GENERAL.into())
}

pub fn set_current_project(name: &str) -> String {
    let name = project_name(name);
    let path = crate::paths::data_dir().join(META);
    let _ = crate::paths::write_text_safely(&path, &format!("{}\n", json!({ "project": name })));
    name
}

/// "my history paper project" -> "History paper". Case is ignored when matching an existing project.
pub fn project_name(said: &str) -> String {
    let mut ws: Vec<String> = squash(said).trim_matches(|c: char| c == '.' || c == ',' || c == '!' || c == '?').split_whitespace().map(String::from).collect();
    while ws.first().is_some_and(|w| ["my", "the", "a", "an", "to", "for", "in", "into", "on"].contains(&w.to_lowercase().as_str())) {
        ws.remove(0);
    }
    while ws.last().is_some_and(|w| ["project", "sources", "source", "list", "folder", "citations", "please"].contains(&w.to_lowercase().as_str())) {
        ws.pop();
    }
    let joined = ws.join(" ");
    if joined.is_empty() {
        return GENERAL.into();
    }
    // Reuse the spelling of a project that already exists.
    if let Some(known) = projects().into_iter().map(|p| p.0).find(|p| p.eq_ignore_ascii_case(&joined)) {
        return known;
    }
    let mut ch = joined.chars();
    ch.next().map(|f| f.to_uppercase().collect::<String>() + &ch.as_str().to_lowercase()).unwrap_or_default()
}

// ---- stored sources -----------------------------------------------------------------------------

fn date_text(p: &Option<c::Parts>) -> String {
    match p {
        Some((y, Some(m), Some(d))) => format!("{y:04}-{m:02}-{d:02}"),
        Some((y, Some(m), None)) => format!("{y:04}-{m:02}"),
        Some((y, None, _)) => format!("{y:04}"),
        None => String::new(),
    }
}

fn to_fields(s: &Source, project: &str, question: &str) -> Vec<(&'static str, Value)> {
    vec![
        ("project", json!(project)),
        ("question", json!(question)),
        ("title", json!(s.title)),
        ("authors", json!(s.authors)),
        ("site", json!(s.site)),
        ("publisher", json!(s.publisher)),
        ("published", json!(date_text(&s.published))),
        ("url", json!(s.url)),
        ("accessed", json!(format!("{:04}-{:02}-{:02}", s.accessed.0, s.accessed.1, s.accessed.2))),
        ("doi", json!(s.doi)),
        ("journal", json!(s.journal)),
        ("volume", json!(s.volume)),
        ("issue", json!(s.issue)),
        ("pages", json!(s.pages)),
        ("saved", json!(chrono::Local::now().format("%Y-%m-%d %H:%M").to_string())),
    ]
}

pub fn to_source(item: &Item) -> Source {
    let accessed = c::parse_date(&get(item, "accessed")).map(|(y, m, d)| (y, m.unwrap_or(1), d.unwrap_or(1))).unwrap_or_else(c::today);
    let authors = item.get("authors").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    Source {
        title: get(item, "title"),
        authors,
        site: get(item, "site"),
        publisher: get(item, "publisher"),
        published: c::parse_date(&get(item, "published")),
        url: get(item, "url"),
        accessed,
        doi: get(item, "doi"),
        journal: get(item, "journal"),
        volume: get(item, "volume"),
        issue: get(item, "issue"),
        pages: get(item, "pages"),
    }
}

/// Keep a source in a project. false when that page is already in that project.
pub fn save(source: &Source, project: &str, question: &str) -> bool { save_id(source, project, question).is_some() }

/// Like save, with the new entry's id (so undo can take it back).
pub fn save_id(source: &Source, project: &str, question: &str) -> Option<String> {
    let key = if source.url.is_empty() { source.title.to_lowercase() } else { source.url.trim_end_matches('/').to_lowercase() };
    let dup = load_list(FILE).iter().any(|i| {
        let k = if get(i, "url").is_empty() { get(i, "title").to_lowercase() } else { get(i, "url").trim_end_matches('/').to_lowercase() };
        k == key && get(i, "project").eq_ignore_ascii_case(project)
    });
    if dup {
        return None;
    }
    Some(get(&add_item(FILE, &to_fields(source, project, question)), "id"))
}

pub fn remove(id: &str) { remove_item(FILE, id); }

/// Every saved source, in any project.
pub fn in_project_all() -> Vec<Item> { load_list(FILE) }

/// Every project with how many sources it has, the current one first, then by name.
pub fn projects() -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = vec![];
    for i in load_list(FILE) {
        let p = get(&i, "project");
        let p = if p.trim().is_empty() { GENERAL.to_string() } else { p };
        match counts.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&p)) {
            Some(e) => e.1 += 1,
            None => counts.push((p, 1)),
        }
    }
    counts.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    counts
}

pub fn in_project(project: &str) -> Vec<Item> {
    load_list(FILE).into_iter().filter(|i| {
        let p = get(i, "project");
        let p = if p.trim().is_empty() { GENERAL.to_string() } else { p };
        p.eq_ignore_ascii_case(project)
    }).collect()
}

/// A works cited / references list in one style, sorted the way the styles want it (by the entry's text).
/// Numbered styles (IEEE, Vancouver, AMA) keep the order the sources were saved in.
pub fn works_cited(items: &[Item], style: &str) -> String {
    let mut entries: Vec<String> = items.iter().map(|i| c::cite(&to_source(i), style)).collect();
    let numbered = ["ieee", "vancouver", "ama"].contains(&style);
    if numbered {
        return entries.iter().enumerate().map(|(n, e)| format!("[{}] {}", n + 1, e)).collect::<Vec<_>>().join("\n\n");
    }
    entries.sort_by_key(|e| c::plain(e).trim_start_matches(|ch: char| !ch.is_alphanumeric()).to_lowercase());
    entries.join("\n\n")
}

/// The heading a list of sources gets in each style.
pub fn list_heading(style: &str) -> &'static str {
    match style {
        "mla" => "Works Cited",
        "chicago" | "chicago_note" => "Bibliography",
        _ => "References",
    }
}

// ---- web search results -------------------------------------------------------------------------

/// A search result as a source: its title and address, and today as the day it was read.
pub fn from_result(title: &str, url: &str) -> Source {
    c::source_from_title(title, url, c::today())
}

// ---- what you say -------------------------------------------------------------------------------

/// The words that make a name a piece of school work: "my history paper", "the chemistry lab".
/// "I'm working on …" and "save that to …" both use this list, so they agree.
const SCHOOL_WORK: &str = "paper|essay|project|report|assignment|thesis|dissertation|research|homework|presentation|lab|speech|article|proposal";

/// Sources commands. detail is the project named, if any.
pub fn command(text: &str) -> Option<QuickCommand> {
    if let Some(q) = crate::projnotes::command(&crate::commands::strip_lead(text)) {
        return Some(q);
    }
    if let Some(q) = crate::datasheets::command(&crate::commands::strip_lead(text)) {
        return Some(q);
    }
    let phrase = words(&crate::commands::strip_lead(text).to_lowercase()).join(" ");
    if phrase.is_empty() {
        return None;
    }
    let p = phrase.as_str();
    // "Cite your sources" / "what are your sources": the pages the last answer came from.
    if rx(r"(?:can you |please |could you )?(?:cite|list|show|give me|tell me|what are|what were|what's|whats|what is|where are)(?: me)? (?:your|the|those|its) (?:sources?|references|citations)(?: for (?:that|this|it))?(?: please)?|(?:sources?|references)(?: for (?:that|this)| please)?|what (?:sources?|websites?|pages?|sites?) did you use|where did that (?:come from|answer come from)|is that (?:sourced|from a source)|show (?:me )?(?:the )?sources").fullmatch(p).is_some() {
        return Some(QuickCommand::new("cite_sources"));
    }
    // Saving: "save that citation", "save that to my history paper", "add these sources to my essay".
    if let Some(c) = rx(r"(?:please )?(?:save|keep|add|store|put)(?: (?:that|this|it|those|these|them|the))?(?: (?:citation|citations|source|sources|page|reference|references))?(?: (?:to|in|into|for|under) (.+?))?(?: please)?").fullmatch(p) {
        let target = gs(&c, 1).trim();
        let named_thing = rx(r"(?:save|keep|add|store|put) (?:that|this|it|those|these|them|the)?\s*(?:citation|citations|source|sources|page|reference|references)").is_search(p);
        let to_project = !target.is_empty() && (rx(r"\b(?:sources|class)\b").is_search(target) || rx(&format!(r"\b(?:{SCHOOL_WORK})\b")).is_search(target));
        if named_thing || to_project {
            return Some(QuickCommand::new("source_save").detail(if target.is_empty() { "" } else { target }));
        }
    }
    // The project you're working on.
    if let Some(c) = rx(r"(?:i'?m|i am) (?:working on|writing) (?:my |the |a )?(.+?)(?: now)?|(?:switch|change|set)(?: my)? (?:project|sources?) to (.+)|(?:switch|change) to (?:my |the )?(.+?) (?:project|sources)|(?:start|make|create|new)(?: a)?(?: new)? project (?:called |named |for )?(.+)").fullmatch(p) {
        let name = (1..=4).map(|i| gs(&c, i)).find(|s| !s.is_empty()).unwrap_or("");
        // "I'm working on…" only when it names a paper: short, ending with the word, and asking for nothing.
        let n_words = name.split_whitespace().count();
        let is_paper = if p.starts_with('i') {
            rx(&format!("(?:{SCHOOL_WORK})")).fullmatch(name.split_whitespace().last().unwrap_or("")).is_some() && n_words <= 4
        } else {
            n_words <= 5
        };
        if !name.is_empty() && is_paper {
            return Some(QuickCommand::new("source_project").detail(name));
        }
    }
    if rx(r"(?:what|which) project (?:am i (?:on|in|working on)|is (?:this|it))|what am i working on").fullmatch(p).is_some() {
        return Some(QuickCommand::new("source_project"));
    }
    // A works cited list.
    if let Some(c) = rx(r"(?:make|build|create|give me|copy|show|read)?(?: me)?(?: (?:a|my|the))? ?(?:works cited|bibliography|reference list|references list|list of references|citation list|my references)(?: (?:page|list))?(?: (?:for|from) (?:my |the )?(.+?))?(?: in (\w+))?(?: please)?").fullmatch(p) {
        let project = gs(&c, 1).to_string();
        let style = crate::citations::style_in(gs(&c, 2));
        let detail = if style.is_empty() { project } else { format!("{project}|{style}") };
        return Some(QuickCommand::new("works_cited").detail(&detail));
    }
    // Listing what's saved.
    if let Some(c) = rx(r"(?:what are|read|list|show|show me|tell me)(?: me)? (?:my|the) (?:saved )?(?:sources|citations|saved citations|saved sources)(?: (?:for|in) (?:my |the )?(.+))?|how many (?:sources|citations) (?:do i have|have i saved)(?: (?:for|in) (?:my |the )?(.+))?|(?:what are|list|show)(?: me)? my projects").fullmatch(p) {
        let project = if !gs(&c, 1).is_empty() { gs(&c, 1) } else { gs(&c, 2) };
        let kind = if p.ends_with("projects") { "source_projects" } else { "sources_list" };
        return Some(QuickCommand::new(kind).detail(project));
    }
    None
}

/// The spoken list of a project's sources, short.
pub fn list_speech(project: &str, items: &[Item]) -> String {
    match items.len() {
        0 => format!("{project} has no saved sources yet. After a citation, say save that citation."),
        n => {
            let titles: Vec<String> = items.iter().take(3).map(|i| { let t = get(i, "title"); if t.is_empty() { get(i, "site") } else { t } }).collect();
            let more = if n > 3 { format!(", and {} more", n - 3) } else { String::new() };
            let noun = if n == 1 { "source" } else { "sources" };
            format!("{project} has {n} {noun}: {}{more}.", titles.join("; "))
        }
    }
}

/// "Your projects: Bee essay, with 2 sources; History paper, with none yet." The project
/// you're working on is named even before anything is saved to it.
pub fn projects_speech(all: &[(String, usize)], current: &str) -> String {
    if all.is_empty() {
        return "You don't have any saved sources yet.".into();
    }
    let mut all = all.to_vec();
    if !current.trim().is_empty() && !all.iter().any(|(n, _)| n.eq_ignore_ascii_case(current)) {
        all.push((current.to_string(), 0));
    }
    let parts: Vec<String> = all.iter().map(|(n, c)| match c {
        0 => format!("{n}, with none yet"),
        1 => format!("{n}, with 1 source"),
        c => format!("{n}, with {c} sources"),
    }).collect();
    format!("Your projects: {}.", parts.join("; "))
}

/// The detail lines under a list: each source, and the question it was saved for.
pub fn list_detail(items: &[Item], style: &str) -> String {
    items.iter().map(|i| {
        let q = get(i, "question");
        let entry = c::plain(&c::cite(&to_source(i), style));
        if q.is_empty() { entry } else { format!("{entry}\n   Used for: {q}") }
    }).collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(line: &str) -> String { command(line).map(|q| format!("{}|{}", q.kind, q.detail)).unwrap_or_else(|| "-".into()) }

    #[test]
    fn reads_what_you_say() {
        for l in ["cite your sources", "what are your sources", "give me the sources", "what's the source", "where did that come from",
            "what websites did you use", "show me the sources", "sources please", "list your sources", "can you cite your sources"] {
            assert_eq!(kind(l), "cite_sources|", "{l}");
        }
        assert_eq!(kind("save that citation"), "source_save|");
        assert_eq!(kind("save this source"), "source_save|");
        assert_eq!(kind("save those sources"), "source_save|");
        assert_eq!(kind("keep that citation"), "source_save|");
        assert_eq!(kind("save that to my history paper"), "source_save|my history paper");
        assert_eq!(kind("add these sources to my essay"), "source_save|my essay");
        assert_eq!(kind("save that citation for my lab report"), "source_save|my lab report");
        assert_eq!(kind("i'm working on my history paper"), "source_project|history paper");
        assert_eq!(kind("switch to my english essay project"), "source_project|english essay");
        assert_eq!(kind("start a new project called climate essay"), "source_project|climate essay");
        assert_eq!(kind("i am working on my chemistry lab"), "source_project|chemistry lab");
        assert_eq!(kind("i'm writing my persuasive speech"), "source_project|persuasive speech");
        assert_eq!(kind("i'm working on my science homework"), "source_project|science homework");
        assert_eq!(kind("save that to my chemistry lab"), "source_save|my chemistry lab");
        assert_eq!(kind("save that to my history class"), "source_save|my history class");
        assert_eq!(kind("what project am i on"), "source_project|");
        assert_eq!(kind("make a works cited"), "works_cited|");
        assert_eq!(kind("make a works cited for my history paper"), "works_cited|history paper");
        assert_eq!(kind("give me a bibliography for the essay in apa"), "works_cited|essay|apa");
        assert_eq!(kind("works cited"), "works_cited|");
        assert_eq!(kind("what are my sources"), "sources_list|");
        assert_eq!(kind("show my sources for history paper"), "sources_list|history paper");
        assert_eq!(kind("list my projects"), "source_projects|");
        // Ordinary talk is left alone.
        for l in ["i'm writing an essay about bees can you help", "i'm working on my essay about the war", "save the world", "i'm working on it", "keep going", "add milk to my list", "i am working on my car", "put it on my calendar",
            "what's the weather", "save my game", "i'm working on my homework can you help", "i'm writing a speech for my brother's wedding",
            "i am working on my lab safety rules and need ideas", "save it to my desktop"] {
            assert_eq!(kind(l), "-", "{l}");
        }
    }

    #[test]
    fn project_names() {
        let _env = crate::testenv::private();
        let _ = std::fs::remove_file(crate::paths::data_dir().join(FILE));
        assert_eq!(project_name("my history paper"), "History paper");
        assert_eq!(project_name("the Climate Essay project"), "Climate essay");
        assert_eq!(project_name(""), GENERAL);
    }

    #[test]
    fn saves_and_lists() {
        let _env = crate::testenv::private();
        let _ = std::fs::remove_file(crate::paths::data_dir().join(FILE));
        let a = from_result("Honeybee - Wikipedia", "https://en.wikipedia.org/wiki/Honeybee");
        let b = from_result("Why bees matter", "https://www.example.org/bees");
        assert!(save(&a, "Bee essay", "why are bees important"));
        assert!(!save(&a, "Bee essay", "again"), "the same page twice in one project");
        assert!(save(&a, "Biology", ""), "the same page in another project is fine");
        assert!(save(&b, "Bee essay", "why are bees important"));
        assert_eq!(projects(), vec![("Bee essay".to_string(), 2), ("Biology".to_string(), 1)]);
        assert_eq!(projects_speech(&projects(), "History paper"), "Your projects: Bee essay, with 2 sources; Biology, with 1 source; History paper, with none yet.");
        assert_eq!(projects_speech(&projects(), "bee essay"), "Your projects: Bee essay, with 2 sources; Biology, with 1 source.");
        assert_eq!(projects_speech(&[], "History paper"), "You don't have any saved sources yet.");
        let list = works_cited(&in_project("bee essay"), "mla");
        assert!(list.find("Honeybee").unwrap() < list.find("Why bees").unwrap(), "{list}");
        assert!(list_speech("Bee essay", &in_project("Bee essay")).starts_with("Bee essay has 2 sources"));
        assert!(list_detail(&in_project("Bee essay"), "mla").contains("Used for: why are bees important"));
        let back = to_source(&in_project("Biology")[0]);
        assert_eq!((back.title.as_str(), back.url.as_str()), (a.title.as_str(), a.url.as_str()));
        let _ = std::fs::remove_file(crate::paths::data_dir().join(FILE));
    }
}
