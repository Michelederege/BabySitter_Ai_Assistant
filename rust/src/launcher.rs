//! Programs BabySitter may open by voice ("open PCBMap", "start Circuit Lab"). Only programs on
//! this list, which you add or remove in Settings › This PC, are ever started; a name that isn't
//! on it stays an ordinary question. The list lives on this PC.

use crate::deskstore::{add_item, get, load_list, remove_item, Item};
use crate::pyre::rx;
use serde_json::json;
use std::path::{Path, PathBuf};

pub const FILE: &str = "programs.json";

fn squash(t: &str) -> String { t.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect() }

/// Programs you already have, when they are on this PC: PCBMap (its desktop shortcut) and Circuit Lab.
/// Each comes with other names you might say for it.
fn known() -> Vec<(&'static str, &'static str, PathBuf)> {
    let home = crate::paths::home_dir();
    let mut out = vec![];
    for desk in [home.join("OneDrive").join("Desktop"), home.join("Desktop")] {
        let p = desk.join("PCBMap.lnk");
        if p.is_file() { out.push(("PCBMap", "PCB mapper, PCB map, PCB component lab", p)); break; }
    }
    let lab = home.join("Projects").join("circuit-lab").join("target").join("release").join("circuit-lab.exe");
    if lab.is_file() { out.push(("Circuit Lab", "circuit simulator, circuit sim, simulator", lab)); }
    out
}

/// The list, with the programs you asked for added the first time they're found.
pub fn list() -> Vec<Item> {
    let mut items = load_list(FILE);
    let seeded: Vec<String> = items.iter().map(|i| get(i, "seeded")).filter(|s| !s.is_empty()).collect();
    for (name, also, path) in known() {
        // Each known program is added once; if you remove it, it stays removed.
        if seeded.iter().any(|s| s == name) { continue; }
        if items.iter().any(|i| squash(&get(i, "name")) == squash(name)) { continue; }
        items.push(add_item(FILE, &[("name", json!(name)), ("also", json!(also)), ("path", json!(path.to_string_lossy())), ("seeded", json!(name))]));
    }
    items
}

pub fn add(name: &str, path: &str) -> Result<Item, String> {
    let name = name.trim();
    let path = path.trim().trim_matches('"');
    if name.is_empty() { return Err("Give it a name to say, like PCBMap.".into()); }
    if !Path::new(path).is_file() { return Err(format!("There's no file at {path}. Copy the program's or shortcut's full path.")); }
    if list().iter().any(|i| squash(&get(i, "name")) == squash(name)) { return Err(format!("{name} is already on the list.")); }
    Ok(add_item(FILE, &[("name", json!(name)), ("path", json!(path))]))
}

pub fn remove(id: &str) {
    // A removed known program keeps its "seeded" mark so it isn't added back.
    if let Some(i) = load_list(FILE).into_iter().find(|i| get(i, "id") == id) {
        let seeded = get(&i, "seeded");
        remove_item(FILE, id);
        if !seeded.is_empty() { add_item(FILE, &[("seeded", json!(seeded)), ("removed", json!(true))]); }
    }
}

fn usable(i: &Item) -> bool { !get(i, "name").is_empty() && get(i, "removed") != "true" }

pub fn shown() -> Vec<Item> { list().into_iter().filter(usable).collect() }

/// What was said after "open" (and its forms with "app" and so on), squashed.
fn heard(text: &str) -> Option<[String; 4]> {
    let t = crate::commands::strip_lead(text).to_lowercase();
    let t = t.trim().trim_end_matches(['.', '!', '?']);
    // Speech recognition often hears "open PCBMap" as "opened PCBMap"; the whole sentence must still be just the program.
    let c = rx(r"^(?:please |can you |could you )?(?:open|opened|opens|opening|launch|launched|start|started|run|bring up|pull up|fire up|load)(?: up)? (?:the |my |up )?(.+?)(?: (?:app|application|program))?(?: (?:for me|please|now))?$").search(t)?;
    let said = squash(crate::pyre::gs(&c, 1));
    if said.is_empty() { return None; }
    // "open the scope app" is "scope" here; a program named "Scope App" still matches.
    Some([said.clone(), format!("{said}app"), format!("{said}application"), format!("{said}program")])
}

fn called(names: &[String], heard: &[String; 4]) -> bool {
    names.iter().any(|n| { let n = squash(n); !n.is_empty() && heard.contains(&n) })
}

/// "open PCBMap", "start circuit lab", "launch the pcb map app": the matching program on the list.
pub fn command(text: &str) -> Option<crate::commands::QuickCommand> {
    let heard = heard(text)?;
    let names = |i: &Item| std::iter::once(get(i, "name")).chain(get(i, "also").split(',').map(str::to_string)).collect::<Vec<_>>();
    let hit = shown().into_iter().find(|i| called(&names(i), &heard))?;
    Some(crate::commands::QuickCommand::new("launch").detail(&get(&hit, "id")))
}

/// Separate apps BabySitter knows by name. They're optional: BabySitter never needs them.
const OPTIONAL: [(&str, &str); 2] = [("Circuit Lab", "circuit lab, circuit simulator, circuit sim"), ("PCBMap", "pcbmap, pcb mapper, pcb map")];

/// The answer when one of those is asked for but isn't on the list.
pub fn not_listed(text: &str) -> Option<String> {
    let heard = heard(text)?;
    let (name, _) = OPTIONAL.iter().find(|(_, names)| called(&names.split(',').map(str::to_string).collect::<Vec<_>>(), &heard))?;
    if known().iter().any(|(n, _, _)| n == name) {
        Some(format!("{name} is on this PC but not on my list of programs. Add it back in Settings, This PC."))
    } else {
        Some(format!("{name} isn't on this PC. It's a separate, optional app; BabySitter works without it."))
    }
}

/// Open a program on the list. Returns its name, or why it couldn't.
pub fn launch(id: &str) -> Result<String, String> {
    let item = shown().into_iter().find(|i| get(i, "id") == id).ok_or("That program isn't on the list anymore.")?;
    let (name, path) = (get(&item, "name"), get(&item, "path"));
    if !Path::new(&path).is_file() { return Err(format!("{name} isn't where it was ({path}). Fix it in Settings, This PC.")); }
    crate::platform::open_path(&path)?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_listed_programs() {
        let _private = crate::testenv::private();
        for i in load_list(FILE) { remove_item(FILE, &get(&i, "id")); }
        let exe = std::env::current_exe().unwrap();
        let item = add("Circuit Lab Test", &exe.to_string_lossy()).expect("add");
        let id = get(&item, "id");
        for said in ["open circuit lab test", "Start the Circuit Lab Test app", "please launch circuitlabtest", "opened Circuit Lab Test.", "opening circuit lab test", "hey babysitter open circuit lab test"] {
            assert_eq!(command(said).map(|q| q.detail), Some(id.clone()), "{said}");
        }
        for said in ["I opened circuit lab test yesterday", "open the door", "open my essay", "open 2", "start a timer for 5 minutes", "what's circuit lab test"] {
            assert!(command(said).is_none(), "{said}");
        }
        assert!(add("Nothing", r"C:\no\such\program.exe").unwrap_err().contains("no file"));
        assert!(add("circuit LAB test", &exe.to_string_lossy()).unwrap_err().contains("already"));
        // Tests never open anything.
        assert!(launch(&id).unwrap_err().contains("turned off"));
        remove(&id);
        assert!(command("open circuit lab test").is_none());
        // Other names for a program work too.
        let tool = add_item(FILE, &[("name", json!("Bench Tool")), ("also", json!("bench helper, scope app")), ("path", json!(exe.to_string_lossy()))]);
        for said in ["open bench tool", "open the bench helper", "start scope app"] {
            assert_eq!(command(said).map(|q| q.detail), Some(get(&tool, "id")), "{said}");
        }
        assert!(command("open bench").is_none());
        // Optional apps that aren't on the list get a plain answer instead of going to the AI.
        assert!(not_listed("open the circuit simulator").unwrap().contains("Circuit Lab"));
        assert!(not_listed("open my essay").is_none());
        assert!(not_listed("open bench tool").is_none());
    }
}
