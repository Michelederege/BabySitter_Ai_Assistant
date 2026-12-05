//! Citations for the page in the browser. This part reads which style is asked for.

use crate::pyre::{gn, rx, squash};
use crate::table;

table!(T, "citations.json");

/// Display name for a style key ("mla" -> "MLA 9").
pub fn style_name(key: &str) -> String { T.map_s("STYLES", key).unwrap_or_else(|| key.to_uppercase()) }
pub fn style_keys() -> Vec<String> { T.keys("STYLES") }

/// The style named in what he said, "" for none, "all" for every style.
pub fn style_in(said: &str) -> String {
    let text = squash(&said.to_lowercase());
    if let Some(pairs) = T.value("_STYLE_WORDS").as_array() {
        for pair in pairs {
            let pattern = pair[0].as_str().unwrap_or("");
            if rx(pattern).is_search(&text) {
                return pair[1].as_str().unwrap_or("").to_string();
            }
        }
    }
    String::new()
}

/// The style asked for ("" for his usual), or None when it isn't a citation request.
pub fn cite_command(phrase: &str) -> Option<String> {
    for name in ["_CITE_ALSO", "_CITE"] {
        let Some(found) = T.re(name).match_(phrase) else { continue };
        if name == "_CITE" {
            let pre = gn(&found, "pre").unwrap_or("").trim();
            if !pre.is_empty() && style_in(pre).is_empty() && !["a", "an", "the", "web", "website", "page", "full", "proper"].contains(&pre) {
                return None;
            }
        }
        let named = gn(&found, "style").or(gn(&found, "post")).unwrap_or("").trim().to_string();
        if !named.is_empty() && style_in(&named).is_empty() {
            return None;
        }
        return Some(style_in(phrase));
    }
    if T.re("_STYLE_ONLY").is_match(phrase) {
        return Some(style_in(phrase));
    }
    None
}

// ---- restyle -----------------------------------------------------------------------

/// "Now in APA" right after a citation: the style, or "". Only when the words name a style and nothing else.
pub fn restyle_command(phrase: &str) -> String {
    let Some(found) = T.re("_RESTYLE").match_(phrase) else { return String::new() };
    let style = gn(&found, "style").unwrap_or("");
    let lower = style.to_lowercase().replace('.', "");
    let words: Vec<String> = regex::Regex::new(r"[a-z\-]+").unwrap().find_iter(&lower).map(|m| m.as_str().to_string()).collect();
    if words.is_empty() || words.iter().any(|w| !T.has("_STYLE_VOCAB", w)) {
        return String::new();
    }
    style_in(style)
}

// ---- the source --------------------------------------------------------------------

pub const I0: char = '\u{1}';
pub const I1: char = '\u{2}';

fn it(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!("{I0}{text}{I1}") }
}

pub fn plain(text: &str) -> String {
    text.replace([I0, I1], "")
}

/// HTML with <i> for titles, so they stay in italics when pasted into Word or Google Docs.
pub fn rich(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
        .replace(I0, "<i>").replace(I1, "</i>")
}

pub type Parts = (i32, Option<u32>, Option<u32>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub title: String,
    pub authors: Vec<String>,
    pub site: String,
    pub publisher: String,
    pub published: Option<Parts>,
    pub url: String,
    pub accessed: (i32, u32, u32),
    pub doi: String,
    pub journal: String,
    pub volume: String,
    pub issue: String,
    pub pages: String,
}

pub fn today() -> (i32, u32, u32) {
    use chrono::Datelike;
    let d = chrono::Local::now().date_naive();
    (d.year(), d.month(), d.day())
}

fn re_sub(pattern: &str, with: &str, text: &str) -> String {
    rx(pattern).sub(text, with, 0)
}

/// Python's re.split (no groups in the pattern).
fn re_split(pattern: &str, text: &str) -> Vec<String> {
    let r = rx(pattern);
    let mut out = Vec::new();
    let mut last = 0;
    let mut pos = 0;
    while pos <= text.len() {
        let Some(c) = r.search_from(text, pos) else { break };
        let m = c.get(0).unwrap();
        if m.end() == m.start() {
            pos = m.end() + text[m.end()..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            continue;
        }
        out.push(text[last..m.start()].to_string());
        last = m.end();
        pos = m.end();
    }
    out.push(text[last..].to_string());
    out
}

// ---- names and dates ----------------------------------------------------------------

fn is_org(name: &str) -> bool {
    T.re("_ORG_WORDS").is_search(name) || name.split_whitespace().count() == 1
}

/// (given, family, suffix). "Last, First" is understood. An organisation is all family.
pub fn split_name(name: &str) -> (String, String, String) {
    let name = squash(name);
    let name = name.trim_matches(|c| c == ' ' || c == ',');
    if name.is_empty() {
        return Default::default();
    }
    if let Some((family, given)) = name.split_once(',') {
        let given = given.trim();
        if T.has("_SUFFIXES", &given.to_lowercase()) {
            return (String::new(), family.trim().into(), String::new());
        }
        return (given.into(), family.trim().into(), String::new());
    }
    if is_org(name) {
        return (String::new(), name.into(), String::new());
    }
    let mut parts: Vec<&str> = name.split_whitespace().collect();
    let mut suffix = String::new();
    if parts.len() > 2 && T.has("_SUFFIXES", parts[parts.len() - 1].to_lowercase().trim_matches(',')) {
        suffix = parts.pop().unwrap().trim_matches(',').to_string();
    }
    let mut family = vec![parts.pop().unwrap()];
    while parts.len() > 1 && T.has("_PARTICLES", &parts[parts.len() - 1].to_lowercase()) {
        family.insert(0, parts.pop().unwrap());
    }
    (parts.join(" "), family.join(" "), suffix)
}

fn upper_first(p: &str) -> String {
    p.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default()
}

pub fn initials(given: &str, dots: bool, space: bool) -> String {
    let dot = if dots { "." } else { "" };
    let mut pieces = Vec::new();
    for part in given.replace('.', ". ").split_whitespace() {
        if part.contains('-') {
            pieces.push(part.split('-').filter(|p| !p.is_empty()).map(|p| upper_first(p) + dot).collect::<Vec<_>>().join("-"));
        } else {
            pieces.push(upper_first(part) + dot);
        }
    }
    pieces.join(if space { " " } else { "" })
}

fn months(name: &str) -> Vec<String> {
    T.value(name).as_array().map(|a| a.iter().map(|m| m.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default()
}

/// "2023-05-04T10:00Z", "2023-05", "May 4, 2023", "4 May 2023", "2023" as (year, month, day).
pub fn parse_date(value: &str) -> Option<Parts> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(f) = rx(r"^(\d{4})(?:[-/](\d{1,2})(?:[-/](\d{1,2}))?)?").match_(text) {
        let year: i32 = f.get(1).unwrap().as_str().parse().ok()?;
        let month: Option<u32> = f.get(2).and_then(|m| m.as_str().parse().ok());
        let day: Option<u32> = f.get(3).and_then(|m| m.as_str().parse().ok());
        if 1000 < year && year < 2200 && month.map_or(true, |m| (1..=12).contains(&m)) && day.map_or(true, |d| (1..=31).contains(&d)) {
            return Some((year, month, day));
        }
    }
    let lowered = text.to_lowercase();
    let month = months("MONTHS")
        .iter()
        .position(|name| rx(&format!(r"\b{}[a-z]*\.?\b", &name[..3].to_lowercase())).is_search(&lowered))
        .map(|i| i as u32 + 1);
    let year_s = rx(r"\b(1[89]\d\d|2[01]\d\d)\b").search(text).map(|m| m.get(1).unwrap().as_str().to_string())?;
    let rest = text.replace(&year_s, "");
    let day = rx(r"\b(\d{1,2})(?:st|nd|rd|th)?\b(?!\d)").search(&rest).and_then(|d| d.get(1).unwrap().as_str().parse::<u32>().ok());
    let day = day.filter(|d| month.is_some() && (1..=31).contains(d));
    Some((year_s.parse().ok()?, month, day))
}

fn year_of(s: &Source) -> String {
    s.published.map(|p| p.0.to_string()).unwrap_or_default()
}

fn day_month_year(parts: Option<Parts>, months: &[String]) -> String {
    let Some((year, month, day)) = parts else { return String::new() };
    let mut bits = Vec::new();
    if let (Some(d), Some(_)) = (day, month) {
        bits.push(d.to_string());
    }
    if let Some(m) = month {
        bits.push(months[m as usize - 1].clone());
    }
    bits.push(year.to_string());
    bits.join(" ")
}

fn month_day_year(parts: Option<Parts>, months: &[String]) -> String {
    let Some((year, month, day)) = parts else { return String::new() };
    match (month, day) {
        (Some(m), Some(d)) => format!("{} {d}, {year}", months[m as usize - 1]),
        (Some(m), None) => format!("{} {year}", months[m as usize - 1]),
        _ => year.to_string(),
    }
}

fn as_parts(d: (i32, u32, u32)) -> Option<Parts> {
    Some((d.0, Some(d.1), Some(d.2)))
}

fn no_scheme(url: &str) -> String {
    re_sub(r"^https?://", "", url).trim_end_matches('/').to_string()
}

/// Add the closing mark unless the text already ends in one.
fn end1(text: &str) -> String {
    let bare = plain(text);
    match bare.trim_end().chars().last() {
        None => text.to_string(),
        Some(c) if ".?!".contains(c) => text.to_string(),
        _ => format!("{text}."),
    }
}

fn site_differs(s: &Source) -> bool {
    !s.site.is_empty() && !s.authors.iter().any(|a| plain(a).to_lowercase() == s.site.to_lowercase())
}

fn publisher(s: &Source) -> String {
    let p = s.publisher.to_lowercase();
    if !s.publisher.is_empty() && p != s.site.to_lowercase() && !s.authors.iter().any(|a| a.to_lowercase() == p) {
        s.publisher.clone()
    } else {
        String::new()
    }
}

fn title_or_url(s: &Source) -> String {
    if s.title.is_empty() { no_scheme(&s.url) } else { s.title.clone() }
}

fn joined_name(given: &str, family: &str) -> String {
    [given, family].iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" ")
}

fn or_str(a: String, b: &str) -> String {
    if a.is_empty() { b.to_string() } else { a }
}

// ---- each style ----------------------------------------------------------------------

fn first_family(authors: &[String]) -> Option<String> {
    let a0 = authors.first()?;
    let (given, family, suffix) = split_name(a0);
    let mut first = if given.is_empty() { family } else { format!("{family}, {given}") };
    if !suffix.is_empty() {
        first += &format!(", {suffix}");
    }
    Some(first)
}

fn mla_names(authors: &[String]) -> String {
    let Some(first) = first_family(authors) else { return String::new() };
    match authors.len() {
        1 => first,
        2 => {
            let (g2, f2, _) = split_name(&authors[1]);
            format!("{first}, and {}", joined_name(&g2, &f2))
        }
        _ => format!("{first}, et al"),
    }
}

pub fn mla(s: &Source) -> String {
    let mm = months("_MLA_MONTHS");
    let mut parts = Vec::new();
    let names = mla_names(&s.authors);
    if !names.is_empty() {
        parts.push(end1(&names));
    }
    let title = title_or_url(s);
    if !s.journal.is_empty() {
        parts.push(format!("“{}”", end1(&title)));
        let mut bits = vec![it(&s.journal)];
        if !s.volume.is_empty() { bits.push(format!("vol. {}", s.volume)); }
        if !s.issue.is_empty() { bits.push(format!("no. {}", s.issue)); }
        if s.published.is_some() { bits.push(day_month_year(s.published, &mm)); }
        if !s.pages.is_empty() { bits.push(format!("pp. {}", s.pages)); }
        if !s.doi.is_empty() {
            bits.push(format!("https://doi.org/{}", s.doi));
        } else if !s.url.is_empty() {
            bits.push(no_scheme(&s.url));
        }
        parts.push(end1(&bits.join(", ")));
        return parts.join(" ");
    }
    let mut bits;
    if !s.site.is_empty() && s.site.to_lowercase() != title.to_lowercase() {
        parts.push(format!("“{}”", end1(&title)));
        bits = vec![it(&s.site)];
    } else {
        parts.push(end1(&it(&title)));
        bits = vec![];
    }
    let p = publisher(s);
    if !p.is_empty() { bits.push(p); }
    if s.published.is_some() { bits.push(day_month_year(s.published, &mm)); }
    if !s.url.is_empty() { bits.push(no_scheme(&s.url)); }
    if !bits.is_empty() { parts.push(end1(&bits.join(", "))); }
    if s.published.is_none() {
        parts.push(format!("Accessed {}.", day_month_year(as_parts(s.accessed), &mm)));
    }
    parts.join(" ")
}

fn short_title(s: &Source) -> String {
    let src = if s.title.is_empty() { &s.site } else { &s.title };
    let short = re_split(r":|\s[-–—|]\s", src).into_iter().next().unwrap_or_default();
    short.split_whitespace().take(4).collect::<Vec<_>>().join(" ").trim_matches(|c| " ,.;-–—".contains(c)).to_string()
}

fn families(s: &Source) -> Vec<String> {
    s.authors.iter().map(|a| split_name(a).1).collect()
}

pub fn mla_in_text(s: &Source) -> String {
    let f = families(s);
    match f.len() {
        0 => {
            let short = short_title(s);
            if !s.site.is_empty() && s.site != s.title { format!("(“{short}”)") } else { format!("({})", it(&short)) }
        }
        1 => format!("({})", f[0]),
        2 => format!("({} and {})", f[0], f[1]),
        _ => format!("({} et al.)", f[0]),
    }
}

fn apa_name(name: &str) -> String {
    let (given, family, suffix) = split_name(name);
    if given.is_empty() {
        return family;
    }
    let text = format!("{family}, {}", initials(&given, true, true));
    if suffix.is_empty() { text } else { format!("{text}, {suffix}") }
}

fn apa_names(authors: &[String]) -> String {
    let names: Vec<String> = authors.iter().map(|a| apa_name(a)).collect();
    match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        n if n <= 20 => format!("{}, & {}", names[..n - 1].join(", "), names[n - 1]),
        n => format!("{}, . . . {}", names[..19].join(", "), names[n - 1]),
    }
}

fn apa_date(parts: Option<Parts>) -> String {
    let m = months("MONTHS");
    match parts {
        None => "n.d.".into(),
        Some((y, Some(mo), Some(d))) => format!("{y}, {} {d}", m[mo as usize - 1]),
        Some((y, Some(mo), None)) => format!("{y}, {}", m[mo as usize - 1]),
        Some((y, _, _)) => y.to_string(),
    }
}

fn doi_or_url(s: &Source) -> String {
    if s.doi.is_empty() { s.url.clone() } else { format!("https://doi.org/{}", s.doi) }
}

pub fn apa(s: &Source) -> String {
    let title = title_or_url(s);
    let names = apa_names(&s.authors);
    let when = format!("({}).", apa_date(s.published));
    if !s.journal.is_empty() {
        let head = if names.is_empty() { format!("{} {when}", end1(&title)) } else { format!("{} {when}", end1(&names)) };
        let mut bit = it(&s.journal);
        if !s.volume.is_empty() {
            bit += &format!(", {}{}", it(&s.volume), if s.issue.is_empty() { String::new() } else { format!("({})", s.issue) });
        }
        if !s.pages.is_empty() { bit += &format!(", {}", s.pages); }
        let tail = end1(&bit);
        let body = if names.is_empty() { String::new() } else { format!("{} ", end1(&title)) };
        return format!("{head} {body}{tail} {}", doi_or_url(s)).trim().to_string();
    }
    let mut retrieved = String::new();
    if s.published.is_none() && s.site.to_lowercase().contains("wiki") {
        let m = months("MONTHS");
        retrieved = format!("Retrieved {} {}, {}, from ", m[s.accessed.1 as usize - 1], s.accessed.2, s.accessed.0);
    }
    let site = if !s.site.is_empty() && site_differs(s) { format!(" {}", end1(&s.site)) } else { String::new() };
    if !names.is_empty() {
        return format!("{} {when} {}{site} {retrieved}{}", end1(&names), end1(&it(&title)), s.url).trim().to_string();
    }
    format!("{} {when}{site} {retrieved}{}", end1(&it(&title)), s.url).trim().to_string()
}

pub fn apa_in_text(s: &Source) -> String {
    let f = families(s);
    let year = or_str(year_of(s), "n.d.");
    match f.len() {
        0 => format!("({}, {year})", it(&short_title(s))),
        1 => format!("({}, {year})", f[0]),
        2 => format!("({} & {}, {year})", f[0], f[1]),
        _ => format!("({} et al., {year})", f[0]),
    }
}

fn chicago_names(authors: &[String]) -> String {
    let Some(first) = first_family(authors) else { return String::new() };
    let rest: Vec<String> = authors[1..].iter().map(|a| { let (g, f, _) = split_name(a); joined_name(&g, &f) }).collect();
    if authors.len() > 10 {
        let mut all = vec![first];
        all.extend(rest.into_iter().take(6));
        return all.join(", ") + ", et al";
    }
    match rest.len() {
        0 => first,
        1 => format!("{first}, and {}", rest[0]),
        n => {
            let mut all = vec![first];
            all.extend(rest[..n - 1].iter().cloned());
            format!("{}, and {}", all.join(", "), rest[n - 1])
        }
    }
}

pub fn chicago(s: &Source) -> String {
    let m = months("MONTHS");
    let title = title_or_url(s);
    let mut parts = Vec::new();
    let names = chicago_names(&s.authors);
    if !names.is_empty() { parts.push(end1(&names)); }
    if !s.journal.is_empty() {
        parts.push(format!("“{}”", end1(&title)));
        let mut bit = it(&s.journal);
        if !s.volume.is_empty() { bit += &format!(" {}", s.volume); }
        if !s.issue.is_empty() { bit += &format!(", no. {}", s.issue); }
        if let Some(p) = s.published {
            bit += &format!(" ({})", if p.2.is_some() { month_day_year(s.published, &m) } else { year_of(s) });
        }
        if !s.pages.is_empty() { bit += &format!(": {}", s.pages); }
        parts.push(end1(&bit));
        parts.push(end1(&doi_or_url(s)));
        return parts.join(" ");
    }
    parts.push(format!("“{}”", end1(&title)));
    if !s.site.is_empty() && site_differs(s) { parts.push(end1(&s.site)); }
    let p = publisher(s);
    if !p.is_empty() { parts.push(end1(&p)); }
    if s.published.is_some() {
        parts.push(end1(&month_day_year(s.published, &m)));
    } else {
        parts.push(format!("Accessed {}.", month_day_year(as_parts(s.accessed), &m)));
    }
    if !s.url.is_empty() { parts.push(end1(&s.url)); }
    parts.join(" ")
}

fn journal_bits(s: &Source, chicago_style: bool) -> String {
    let mut text = it(&s.journal);
    if chicago_style {
        if !s.volume.is_empty() { text += &format!(" {}", s.volume); }
        if !s.issue.is_empty() { text += &format!(", no. {}", s.issue); }
        if s.published.is_some() { text += &format!(" ({})", year_of(s)); }
        if !s.pages.is_empty() { text += &format!(": {}", s.pages); }
        return text;
    }
    if !s.volume.is_empty() {
        text += &format!(" {}", s.volume);
        if !s.issue.is_empty() { text += &format!("({})", s.issue); }
    }
    if !s.pages.is_empty() { text += &format!(":{}", s.pages); }
    text
}

fn head_of(bits: &[String]) -> String {
    let last = bits[bits.len() - 1].clone();
    if bits.len() > 1 { format!("{}, {last}", bits[..bits.len() - 1].join(", ")) } else { last }
}

pub fn chicago_note(s: &Source) -> String {
    let m = months("MONTHS");
    let title = title_or_url(s);
    let names: Vec<String> = s.authors.iter().map(|a| { let (g, f, _) = split_name(a); joined_name(&g, &f) }).collect();
    let who = match names.len() {
        n if n > 3 => format!("{} et al.", names[0]),
        3 => format!("{}, {}, and {}", names[0], names[1], names[2]),
        _ => names.join(" and "),
    };
    let mut bits = if who.is_empty() { vec![] } else { vec![who] };
    bits.push(format!("“{title},”"));
    if !s.journal.is_empty() {
        let link = doi_or_url(s);
        return format!("1. {} {}", head_of(&bits), journal_bits(s, true)) + &if link.is_empty() { ".".to_string() } else { format!(", {link}.") };
    }
    let mut tail = Vec::new();
    if !s.site.is_empty() && site_differs(s) { tail.push(s.site.clone()); }
    tail.push(if s.published.is_some() { month_day_year(s.published, &m) } else { format!("accessed {}", month_day_year(as_parts(s.accessed), &m)) });
    if !s.url.is_empty() { tail.push(s.url.clone()); }
    format!("1. {} {}.", head_of(&bits), tail.join(", "))
}

pub fn chicago_author_date(s: &Source) -> String {
    let m = months("MONTHS");
    let title = title_or_url(s);
    let names = chicago_names(&s.authors);
    let year = or_str(year_of(s), "n.d.");
    let lead = if !names.is_empty() { end1(&names) } else if !s.site.is_empty() { end1(&s.site) } else { end1(&title) };
    let mut parts = vec![lead, format!("{year}."), format!("“{}”", end1(&title))];
    if !s.journal.is_empty() {
        let mut bit = it(&s.journal) + &if s.volume.is_empty() { String::new() } else { format!(" {}", s.volume) };
        if !s.issue.is_empty() { bit += &format!(" ({})", s.issue); }
        if !s.pages.is_empty() { bit += &format!(": {}", s.pages); }
        parts.push(end1(&bit));
        let link = doi_or_url(s);
        if !link.is_empty() { parts.push(end1(&link)); }
        return parts.join(" ");
    }
    if !s.site.is_empty() && site_differs(s) && !names.is_empty() { parts.push(end1(&s.site)); }
    match s.published {
        Some(p) if p.1.is_some() => parts.push(end1(&month_day_year(s.published, &m).replace(&format!(", {year}"), "").replace(&format!(" {year}"), ""))),
        None => parts.push(format!("Accessed {}.", month_day_year(as_parts(s.accessed), &m))),
        _ => {}
    }
    if !s.url.is_empty() { parts.push(end1(&s.url)); }
    parts.join(" ")
}

fn harvard_names(authors: &[String]) -> String {
    let names: Vec<String> = authors.iter().map(|a| {
        let (g, f, _) = split_name(a);
        if g.is_empty() { f } else { format!("{f}, {}", initials(&g, true, false)) }
    }).collect();
    match names.len() {
        0 => String::new(),
        1 => names[0].clone(),
        n if n > 3 => format!("{} et al.", names[0]),
        n => format!("{} and {}", names[..n - 1].join(", "), names[n - 1]),
    }
}

pub fn harvard(s: &Source) -> String {
    let title = title_or_url(s);
    let hn = harvard_names(&s.authors);
    let names = if !hn.is_empty() { hn } else if !s.site.is_empty() { s.site.clone() } else { title.clone() };
    let year = or_str(year_of(s), "no date");
    let site = if !s.site.is_empty() && s.site != names { format!(" {}", end1(&s.site)) } else { String::new() };
    let accessed = day_month_year(as_parts(s.accessed), &months("MONTHS"));
    if !s.journal.is_empty() {
        let vol = if s.volume.is_empty() { String::new() } else { format!(", {}", s.volume) + &if s.issue.is_empty() { String::new() } else { format!("({})", s.issue) } };
        let pages = if s.pages.is_empty() { String::new() } else { format!(", pp. {}", s.pages) };
        let link = if !s.doi.is_empty() {
            format!(" doi:{}", s.doi)
        } else if !s.url.is_empty() {
            format!(" Available at: {} (Accessed: {accessed})", s.url)
        } else {
            String::new()
        };
        let text = format!("{names} ({year}) ‘{title}’, {}{vol}{pages}.{link}", it(&s.journal));
        return text.trim_end().to_string() + if s.doi.is_empty() { "" } else { "." };
    }
    let named_title = if names != title { end1(&it(&title)) } else { String::new() };
    format!("{names} ({year}) {named_title}{site} Available at: {} (Accessed: {accessed}).", s.url).replace("  ", " ")
}

pub fn harvard_in_text(s: &Source) -> String {
    let f = families(s);
    let year = or_str(year_of(s), "no date");
    match f.len() {
        0 => format!("({}, {year})", if s.site.is_empty() { &s.title } else { &s.site }),
        1 => format!("({}, {year})", f[0]),
        2 => format!("({} and {}, {year})", f[0], f[1]),
        _ => format!("({} et al., {year})", f[0]),
    }
}

pub fn ieee(s: &Source) -> String {
    let im = months("_IEEE_MONTHS");
    let names: Vec<String> = s.authors.iter().map(|a| { let (g, f, _) = split_name(a); format!("{} {f}", initials(&g, true, true)).trim().to_string() }).collect();
    let who = match names.len() {
        n if n > 6 => format!("{} et al.", names[0]),
        n if n > 2 => format!("{}, and {}", names[..n - 1].join(", "), names[n - 1]),
        _ => names.join(" and "),
    };
    let title = title_or_url(s);
    let accessed = month_day_year(as_parts(s.accessed), &im);
    let lead = if who.is_empty() { "[1] ".to_string() } else { format!("[1] {who}, ") };
    if !s.journal.is_empty() {
        let mut bits = vec![format!("“{title},” {}", it(&s.journal))];
        if !s.volume.is_empty() { bits.push(format!("vol. {}", s.volume)); }
        if !s.issue.is_empty() { bits.push(format!("no. {}", s.issue)); }
        if !s.pages.is_empty() { bits.push(format!("pp. {}", s.pages)); }
        if s.published.is_some() { bits.push(month_day_year(s.published, &im)); }
        let tail = if s.doi.is_empty() { ".".to_string() } else { format!(", doi: {}.", s.doi) };
        return lead + &bits.join(", ") + &tail;
    }
    let site = if s.site.is_empty() { String::new() } else { format!(" {}.", it(&s.site)) };
    let published = if s.published.is_some() { format!(" {}.", month_day_year(s.published, &im)) } else { String::new() };
    format!("{lead}“{title},”{site}{published} Accessed: {accessed}. [Online]. Available: {}", s.url)
}

fn ama_names(authors: &[String]) -> String {
    let names: Vec<String> = authors.iter().map(|a| { let (g, f, _) = split_name(a); format!("{f} {}", initials(&g, false, false)).trim().to_string() }).collect();
    if names.len() > 6 { names[..3].join(", ") + ", et al" } else { names.join(", ") }
}

pub fn ama(s: &Source) -> String {
    let m = months("MONTHS");
    let title = title_or_url(s);
    let names = ama_names(&s.authors);
    let mut parts = if names.is_empty() { vec![] } else { vec![end1(&names)] };
    if !s.journal.is_empty() {
        parts.push(end1(&title));
        let mut bit = it(&s.journal) + ".";
        if s.published.is_some() { bit += &format!(" {}", year_of(s)); }
        if !s.volume.is_empty() { bit += &format!(";{}", s.volume); }
        if !s.issue.is_empty() { bit += &format!("({})", s.issue); }
        if !s.pages.is_empty() { bit += &format!(":{}", s.pages); }
        parts.push(end1(&bit));
        if !s.doi.is_empty() { parts.push(format!("doi:{}", s.doi)); }
        return parts.join(" ");
    }
    parts.push(end1(&title));
    if !s.site.is_empty() { parts.push(end1(&it(&s.site))); }
    if s.published.is_some() { parts.push(format!("Published {}.", month_day_year(s.published, &m))); }
    parts.push(format!("Accessed {}.", month_day_year(as_parts(s.accessed), &m)));
    parts.push(s.url.clone());
    parts.join(" ")
}

fn netloc(url: &str) -> String {
    // urlsplit(url).netloc: everything between "//" and the next "/", "?" or "#".
    match url.find("//") {
        Some(i) => {
            let rest = &url[i + 2..];
            rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())].to_string()
        }
        None => String::new(),
    }
}

pub fn vancouver(s: &Source) -> String {
    let names = ama_names(&s.authors);
    let title = title_or_url(s);
    let sm = months("_SHORT_MONTHS");
    let cited = format!("{} {} {}", s.accessed.0, sm[s.accessed.1 as usize - 1], s.accessed.2);
    let year = year_of(s);
    if !s.journal.is_empty() {
        let mut bit = format!("{}. {year}", s.journal);
        if !s.volume.is_empty() { bit += &format!(";{}", s.volume); }
        if !s.issue.is_empty() { bit += &format!("({})", s.issue); }
        if !s.pages.is_empty() { bit += &format!(":{}", s.pages); }
        let doi = if s.doi.is_empty() { String::new() } else { format!(" doi:{}", s.doi) };
        let lead = if names.is_empty() { String::new() } else { end1(&names) + " " };
        return format!("{lead}{} {bit}.{doi}", end1(&title));
    }
    let place = if s.site.is_empty() { no_scheme(&netloc(&s.url)) } else { s.site.clone() };
    let when = if year.is_empty() { String::new() } else { format!("; {year}") };
    let lead = if names.is_empty() { String::new() } else { format!("{} ", end1(&names)) };
    format!("{lead}{title} [Internet]. {place}{when} [cited {cited}]. Available from: {}", s.url)
}

pub fn asa(s: &Source) -> String {
    let m = months("MONTHS");
    let names = chicago_names(&s.authors);
    let year = or_str(year_of(s), "N.d.");
    let title = title_or_url(s);
    let accessed = month_day_year(as_parts(s.accessed), &m);
    let lead = if !names.is_empty() {
        format!("{} {year}.", end1(&names))
    } else {
        format!("{} {year}.", end1(if s.site.is_empty() { &title } else { &s.site }))
    };
    if !s.journal.is_empty() {
        let doi = if !s.doi.is_empty() {
            format!(" doi:{}.", s.doi)
        } else if !s.url.is_empty() {
            format!(" Retrieved {accessed} ({}).", s.url)
        } else {
            String::new()
        };
        return format!("{lead} “{}” {}{doi}", end1(&title), end1(&journal_bits(s, false)));
    }
    let site = if s.site.is_empty() { String::new() } else { format!(" {}", it(&s.site)) };
    let mut month_day = String::new();
    if let Some(p) = s.published {
        if p.1.is_some() {
            month_day = format!(", {}", month_day_year(s.published, &m).replace(&format!(", {year}"), "").replace(&format!(" {year}"), ""));
        }
    }
    format!("{lead} “{}”{site}{month_day}. Retrieved {accessed} ({}).", end1(&title), s.url)
}

pub fn bibtex(s: &Source) -> String {
    let fam = families(s);
    let letters = |t: &str| t.chars().filter(|c| c.is_ascii_lowercase()).collect::<String>();
    let title_src = if s.title.is_empty() { "page".to_string() } else { s.title.clone() };
    let first_word = title_src.split_whitespace().next().unwrap_or("page").to_lowercase();
    let word = or_str(letters(&first_word), "page");
    let base_src = if let Some(f) = fam.first() { f.clone() } else if !s.site.is_empty() { s.site.clone() } else { "web".into() };
    let base = or_str(letters(&base_src.to_lowercase()), "web");
    let key = format!("{base}{}{word}", or_str(year_of(s), "nd"));
    let names = s.authors.iter().map(|a| {
        let (g, f, _) = split_name(a);
        if g.is_empty() { format!("{{{f}}}") } else { format!("{f}, {g}") }
    }).collect::<Vec<_>>().join(" and ");
    let mut fields = Vec::new();
    let kind = if s.journal.is_empty() { "misc" } else { "article" };
    if !names.is_empty() { fields.push(format!("  author = {{{names}}}")); }
    fields.push(format!("  title = {{{{{}}}}}", title_or_url(s)));
    if !s.journal.is_empty() {
        fields.push(format!("  journal = {{{}}}", s.journal));
        let pages = re_sub(r"\s*[-–—]+\s*", "--", &s.pages);
        for (name, value) in [("volume", s.volume.clone()), ("number", s.issue.clone()), ("pages", pages)] {
            if !value.is_empty() { fields.push(format!("  {name} = {{{value}}}")); }
        }
        if !s.doi.is_empty() { fields.push(format!("  doi = {{{}}}", s.doi)); }
    } else if !s.site.is_empty() {
        fields.push(format!("  howpublished = {{{}}}", s.site));
    }
    if let Some(p) = s.published {
        fields.push(format!("  year = {{{}}}", p.0));
        if let Some(mo) = p.1 {
            fields.push(format!("  month = {{{}}}", months("_SHORT_MONTHS")[mo as usize - 1].to_lowercase()));
        }
    }
    if !s.url.is_empty() { fields.push(format!("  url = {{{}}}", s.url)); }
    fields.push(format!("  urldate = {{{:04}-{:02}-{:02}}}", s.accessed.0, s.accessed.1, s.accessed.2));
    format!("@{kind}{{{key},\n{}\n}}", fields.join(",\n"))
}

pub fn cite(s: &Source, style: &str) -> String {
    match style {
        "apa" => apa(s),
        "chicago" | "turabian" => chicago(s),
        "chicago_note" => chicago_note(s),
        "chicago_ad" => chicago_author_date(s),
        "harvard" => harvard(s),
        "ieee" => ieee(s),
        "ama" => ama(s),
        "vancouver" => vancouver(s),
        "asa" => asa(s),
        "bibtex" => bibtex(s),
        _ => mla(s),
    }
}

pub fn in_text(s: &Source, style: &str) -> String {
    match style {
        "mla" => mla_in_text(s),
        "apa" => apa_in_text(s),
        "harvard" => harvard_in_text(s),
        "chicago_ad" => apa_in_text(s).replace(", ", " ").replace(" & ", " and "),
        _ => String::new(),
    }
}

/// One style, ready to paste: the entry, then its in-text form when the style has one.
pub fn block(s: &Source, style: &str) -> String {
    let short = in_text(s, style);
    let label = T.map_s("STYLES", style).unwrap_or_else(|| style.to_string());
    let mut lines = vec![format!("{label}:"), cite(s, style)];
    if !short.is_empty() { lines.push(format!("In text: {short}")); }
    lines.join("\n")
}

pub fn every_style(s: &Source) -> String {
    ["mla", "apa", "chicago", "chicago_note", "chicago_ad", "harvard", "ieee", "ama", "vancouver", "asa", "bibtex"]
        .iter()
        .map(|k| block(s, k))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// What the page didn't say, so it can be checked before handing it in.
pub fn missing_note(s: &Source) -> String {
    let mut gaps = Vec::new();
    if s.authors.is_empty() { gaps.push("no author"); }
    if s.published.is_none() { gaps.push("no date"); }
    if s.title.is_empty() { gaps.push("no title"); }
    if gaps.is_empty() {
        return String::new();
    }
    format!("The page lists {}, so the citation leaves {} out.", gaps.join(" and "), if gaps.len() == 1 { "it" } else { "them" })
}

// ---- reading the page ----------------------------------------------------------------

/// html.unescape for the entities pages use in titles and meta tags.
pub fn unescape(s: &str) -> String {
    const NAMED: &[(&str, &str)] = &[
        ("amp", "&"), ("lt", "<"), ("gt", ">"), ("quot", "\""), ("apos", "'"), ("nbsp", "\u{a0}"), ("ndash", "–"),
        ("mdash", "—"), ("rsquo", "’"), ("lsquo", "‘"), ("ldquo", "“"), ("rdquo", "”"), ("hellip", "…"), ("copy", "©"),
        ("reg", "®"), ("trade", "™"), ("middot", "·"), ("bull", "•"), ("laquo", "«"), ("raquo", "»"), ("eacute", "é"),
        ("egrave", "è"), ("aacute", "á"), ("agrave", "à"), ("iacute", "í"), ("oacute", "ó"), ("uacute", "ú"), ("ntilde", "ñ"),
        ("uuml", "ü"), ("ouml", "ö"), ("auml", "ä"), ("ccedil", "ç"), ("szlig", "ß"), ("deg", "°"), ("times", "×"),
    ];
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let stop = tail[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '#')).map(|e| e + 1).unwrap_or(tail.len());
        let ent = &tail[1..stop];
        let found: Option<String> = if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).map(String::from)
        } else if let Some(dec) = ent.strip_prefix('#') {
            dec.parse().ok().and_then(char::from_u32).map(String::from)
        } else {
            NAMED.iter().find(|(n, _)| *n == ent).map(|(_, v)| v.to_string())
        };
        match found {
            Some(c) => {
                out.push_str(&c);
                rest = if tail[stop..].starts_with(';') { &tail[stop + 1..] } else { &tail[stop..] };
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[derive(Default)]
struct Meta {
    meta: std::collections::HashMap<String, Vec<String>>,
    title: String,
    ld: Vec<String>,
}

fn find_ci(hay: &str, from: usize, needle: &str) -> usize {
    hay[from..].to_ascii_lowercase().find(needle).map(|e| from + e).unwrap_or(hay.len())
}

fn read_meta(page: &str) -> Meta {
    use once_cell::sync::Lazy;
    static TAG: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new(r#"(?s)<(/?)([a-zA-Z][\w:-]*)((?:[^>"']|"[^"]*"|'[^']*')*)>"#).unwrap());
    static ATTR: Lazy<regex::Regex> = Lazy::new(|| regex::Regex::new(r#"([^\s=/>"']+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?"#).unwrap());
    let mut m = Meta::default();
    let mut pos = 0;
    let mut title_seen = false;
    while let Some(t) = TAG.captures_at(page, pos) {
        pos = t.get(0).unwrap().end();
        if &t[1] == "/" {
            continue;
        }
        let tag = t[2].to_lowercase();
        let mut attrs = std::collections::HashMap::new();
        for a in ATTR.captures_iter(&t[3]) {
            let v = a.get(2).or(a.get(3)).or(a.get(4)).map(|x| unescape(x.as_str())).unwrap_or_default();
            attrs.entry(a[1].to_lowercase()).or_insert(v);
        }
        let get = |k: &str| attrs.get(k).cloned().unwrap_or_default();
        match tag.as_str() {
            "meta" => {
                let key = [get("name"), get("property"), get("itemprop")].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
                let key = key.trim().to_lowercase();
                let content = squash(&get("content"));
                if !key.is_empty() && !content.is_empty() {
                    m.meta.entry(key).or_default().push(content);
                }
            }
            "title" if !title_seen => {
                title_seen = true;
                let close = find_ci(page, pos, "</title");
                m.title = unescape(&page[pos..close]);
                pos = close;
            }
            "script" | "style" => {
                let close = find_ci(page, pos, if tag == "script" { "</script" } else { "</style" });
                if tag == "script" && get("type").to_lowercase() == "application/ld+json" {
                    m.ld.push(page[pos..close].to_string());
                }
                pos = close;
            }
            _ => {}
        }
    }
    m
}

fn ld_items(blobs: &[String]) -> Vec<serde_json::Value> {
    fn walk(v: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
        match v {
            serde_json::Value::Object(o) => {
                out.push(v.clone());
                for k in ["@graph", "mainEntity"] {
                    if let Some(x) = o.get(k) {
                        walk(x, out);
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for b in blobs {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(b) {
            walk(&v, &mut out);
        }
    }
    out
}

fn ld_names(v: Option<&serde_json::Value>) -> Vec<String> {
    match v {
        Some(serde_json::Value::String(s)) => vec![s.clone()],
        Some(serde_json::Value::Object(o)) => o.get("name").and_then(|n| n.as_str()).map(|n| vec![n.to_string()]).unwrap_or_default(),
        Some(serde_json::Value::Array(a)) => a.iter().flat_map(|x| ld_names(Some(x))).collect(),
        _ => vec![],
    }
}

fn clean_authors(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        for piece in re_split(r"\s*(?:;|\band\b|&|\|)\s*", name) {
            let piece = crate::pyre::rxi(r"^(?:by|written by)\s+").sub(&squash(&piece), "", 0);
            let piece = piece.trim_matches(|c| c == ' ' || c == ',').to_string();
            if piece.is_empty() || T.re("_NOT_A_PERSON").is_search(&piece) || piece.chars().count() > 80 {
                continue;
            }
            if !out.iter().any(|e| e.to_lowercase() == piece.to_lowercase()) {
                out.push(piece);
            }
        }
    }
    out.truncate(25);
    out
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
        None => String::new(),
    }
}

/// "en.wikipedia.org" is "Wikipedia", "www.nytimes.com" is "Nytimes".
pub fn site_from_host(url: &str) -> String {
    let host = netloc(url).to_lowercase();
    let host = host.split(':').next().unwrap_or("").to_string();
    let host = re_sub(r"^(?:www\d?|m|en|amp)\.", "", &host);
    let parts: Vec<&str> = host.split('.').collect();
    let name = if parts.len() >= 3 && ["co", "com", "org", "ac", "gov", "edu", "net"].contains(&parts[parts.len() - 2]) {
        parts[parts.len() - 3].to_string()
    } else if parts.len() >= 2 {
        parts[parts.len() - 2].to_string()
    } else {
        host.clone()
    };
    capitalize(&name)
}

fn strip_site_from_title(title: &str, site: &str) -> String {
    let title = squash(title);
    if site.is_empty() {
        return title;
    }
    for sep in [" | ", " - ", " — ", " – ", " :: ", " · "] {
        if let Some(i) = title.rfind(sep) {
            let (head, tail) = (&title[..i], &title[i + sep.len()..]);
            if tail.to_lowercase().contains(&site.to_lowercase()) || site.to_lowercase().contains(&tail.to_lowercase()) {
                return head.trim().to_string();
            }
        }
    }
    title
}

fn py_str(v: Option<&serde_json::Value>) -> String {
    match v {
        None | Some(serde_json::Value::Null) => String::new(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Bool(b)) => if *b { "True".into() } else { String::new() },
        Some(other) => other.to_string(),
    }
}

fn is_article(item: &serde_json::Value) -> bool {
    let types = |t: &str| T.has("_ARTICLE_TYPES", &t.to_lowercase());
    match item.get("@type") {
        Some(serde_json::Value::Array(a)) => a.iter().any(|t| types(&py_str(Some(t)))),
        other => types(&py_str(other)),
    }
}

pub fn source_from_html(page: &str, url: &str, accessed: (i32, u32, u32)) -> Source {
    let r = read_meta(page);
    let first = |keys: &[&str]| -> String { keys.iter().find_map(|k| r.meta.get(*k).and_then(|v| v.first().cloned())).unwrap_or_default() };
    let ld = ld_items(&r.ld);
    let article = ld.iter().find(|i| is_article(i)).cloned();
    let art = |k: &str| article.as_ref().map(|a| py_str(a.get(k))).unwrap_or_default();
    let mut site = first(&["og:site_name", "citation_journal_title", "application-name", "al:android:app_name"]);
    if site.is_empty() {
        site = article.as_ref().and_then(|a| ld_names(a.get("publisher")).into_iter().next()).unwrap_or_default();
    }
    if site.is_empty() {
        site = site_from_host(url);
    }
    let mut authors: Vec<String> = r.meta.get("citation_author").cloned().unwrap_or_default();
    if authors.is_empty() {
        authors = r.meta.get("dc.creator").filter(|v| !v.is_empty()).or(r.meta.get("dcterms.creator")).cloned().unwrap_or_default();
    }
    if authors.is_empty() {
        if let Some(a) = &article {
            authors = ld_names(a.get("author"));
        }
    }
    if authors.is_empty() {
        authors = vec![first(&["author", "article:author", "parsely-author", "sailthru.author", "byl"])];
    }
    let mut clean = clean_authors(&authors);
    if !clean.is_empty() && !site.is_empty() && clean.iter().all(|n| n.to_lowercase() == site.to_lowercase()) {
        clean.clear();
    }
    let mut title = first(&["citation_title", "dc.title", "og:title", "twitter:title"]);
    if title.is_empty() && article.is_some() {
        title = or_str(art("headline"), &art("name"));
    }
    if title.is_empty() {
        title = squash(&r.title);
    }
    let title = strip_site_from_title(&unescape(&title), &site);
    let mut published_text = first(&[
        "citation_publication_date", "citation_date", "citation_online_date", "article:published_time", "dc.date", "dcterms.date",
        "date", "pubdate", "publish-date", "parsely-pub-date", "sailthru.date",
    ]);
    if published_text.is_empty() {
        published_text = art("datePublished");
    }
    if site.to_lowercase().contains("wikipedia") {
        // A wiki page has no one publication; style guides use its last edit.
        let modified = or_str(art("dateModified"), &first(&["article:modified_time"]));
        if !modified.is_empty() {
            published_text = modified;
        }
    }
    if published_text.is_empty() {
        published_text = or_str(first(&["article:modified_time", "og:updated_time"]), &art("dateModified"));
    }
    let published = parse_date(&published_text);
    let mut publisher = first(&["citation_publisher", "dc.publisher", "dcterms.publisher"]);
    if publisher.is_empty() {
        publisher = article.as_ref().and_then(|a| ld_names(a.get("publisher")).into_iter().next()).unwrap_or_default();
    }
    let doi = crate::pyre::rxi(r"^(?:doi:|https?://(?:dx\.)?doi\.org/)").sub(&first(&["citation_doi", "dc.identifier", "prism.doi"]), "", 0);
    let doi = if rx(r"^10\.\d{4,}/\S+$").is_match(&doi) { doi } else { String::new() };
    let (start, stop) = (first(&["citation_firstpage"]), first(&["citation_lastpage"]));
    let pages = if start.is_empty() { String::new() } else if !stop.is_empty() && stop != start { format!("{start}–{stop}") } else { start };
    let jt = first(&["citation_journal_title"]);
    let journal = if !jt.is_empty() && (!first(&["citation_volume"]).is_empty() || !doi.is_empty()) { jt } else { String::new() };
    Source {
        title,
        authors: clean,
        site: if journal.is_empty() { site } else { journal.clone() },
        publisher,
        published,
        url: url.to_string(),
        accessed,
        doi,
        journal,
        volume: first(&["citation_volume", "prism.volume"]),
        issue: first(&["citation_issue", "prism.number"]),
        pages,
    }
}

/// Without fetching: the tab's title and the address are all there is.
pub fn source_from_title(window_title: &str, url: &str, accessed: (i32, u32, u32)) -> Source {
    let site = site_from_host(url);
    Source { title: strip_site_from_title(window_title, &site), site, url: url.into(), accessed, ..Default::default() }
}

/// One GET of the page, after a yes. Only http and https; no cookies, no sign-in.
pub fn fetch_page(url: &str) -> Result<String, String> {
    if !crate::pyre::rxi(r"^https?://").is_match(url) {
        return Err("That isn't a web address, so nothing was fetched.".into());
    }
    let resp = ureq::get(url)
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) citation-reader")
        .set("Accept", "text/html,application/xhtml+xml")
        .set("Accept-Language", "en")
        .timeout(std::time::Duration::from_secs(12))
        .call()
        .map_err(|_| "The page didn't load, so I used the tab's title.".to_string())?;
    let kind = resp.content_type().to_lowercase();
    if !kind.contains("html") && !kind.contains("xml") {
        return Err("That address isn't a web page, so I used the tab's title.".into());
    }
    let mut body = Vec::new();
    use std::io::Read;
    resp.into_reader().take(3_000_000).read_to_end(&mut body).map_err(|_| "The page didn't load, so I used the tab's title.".to_string())?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(v: &serde_json::Value) -> Source {
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let acc: Vec<u32> = v["accessed"].as_str().unwrap().split('-').map(|x| x.parse().unwrap()).collect();
        Source {
            title: s("title"),
            authors: v["authors"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().into()).collect(),
            site: s("site"),
            publisher: s("publisher"),
            published: v["published"].as_array().map(|a| {
                (a[0].as_i64().unwrap() as i32, a.get(1).and_then(|x| x.as_u64()).map(|x| x as u32), a.get(2).and_then(|x| x.as_u64()).map(|x| x as u32))
            }),
            url: s("url"),
            accessed: (acc[0] as i32, acc[1], acc[2]),
            doi: s("doi"),
            journal: s("journal"),
            volume: s("volume"),
            issue: s("issue"),
            pages: s("pages"),
        }
    }

    #[test]
    fn matches_python() {
        let c: serde_json::Value = serde_json::from_str(include_str!("../testdata/citation_cases.json")).unwrap();
        let mut bad = 0;
        for case in c["sources"].as_array().unwrap() {
            let s = source(&case["source"]);
            let got = every_style(&s) + "\n\n" + &missing_note(&s) + "\n" + &rich(&mla(&s));
            let want = case["all"].as_str().unwrap();
            if got != want {
                bad += 1;
                for (a, b) in got.lines().zip(want.lines()) {
                    if a != b && bad < 6 {
                        eprintln!("got:  {a:?}\nwant: {b:?}");
                    }
                }
            }
        }
        for case in c["pages"].as_array().unwrap() {
            let got = source_from_html(case["html"].as_str().unwrap(), case["url"].as_str().unwrap(), (2026, 12, 5));
            let want = source(&case["source"]);
            if got != want {
                bad += 1;
                eprintln!("page {}:\n got {got:?}\nwant {want:?}", case["url"]);
            }
        }
        for case in c["phrases"].as_array().unwrap() {
            let p = case[0].as_str().unwrap();
            let date = parse_date(p).map(|d| serde_json::json!([d.0, d.1, d.2])).unwrap_or(serde_json::Value::Null);
            if restyle_command(p) != case[1].as_str().unwrap() || date != case[2] {
                bad += 1;
                eprintln!("phrase {p:?}: {:?} / {date}", restyle_command(p));
            }
        }
        for case in c["hosts"].as_array().unwrap() {
            let got = format!("{}|{}", site_from_host(case[0].as_str().unwrap()), source_from_title(case[1].as_str().unwrap(), case[0].as_str().unwrap(), (2026, 12, 5)).title);
            if got != case[2].as_str().unwrap() {
                bad += 1;
                eprintln!("host {}: {got}", case[0]);
            }
        }
        assert_eq!(bad, 0);
    }
}
