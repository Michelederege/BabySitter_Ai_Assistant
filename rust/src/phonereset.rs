//! The built-in guide for factory resetting a phone or tablet. BabySitter answers these itself,
//! never a model: a wrong button or a made-up way past an owner lock is worse than no answer.
//! Steps checked 2026-12-12 against support.apple.com/118430 and /119858, Google's Pixel help
//! (answer/16493042), and the Samsung, Motorola, LG, TCL and Alcatel pages of Samsung, AT&T,
//! Verizon and T-Mobile. Where sources disagree both button pairs are given.

use regex::Regex;
use serde_json::Value;

fn hit(p: &str, t: &str) -> bool { Regex::new(&format!("(?i){p}")).expect(p).is_match(t) }

const DEVICE: &str = r"(?:(?:cell|smart|mobile|android|cricket)?\s?phones?|androids?|iphones?|ipads?|tablets?|samsung|galaxy|pixel|motorola|moto|lg|cricket|oneplus|tcl|alcatel)";
/// Every spoken answer of the guide holds these words, so a follow-up can tell it is about it.
const MARK: &str = "phone reset";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Make { IPad, IPhone, Samsung, Pixel, Motorola, Lg, OnePlus, Other }

fn make(t: &str) -> Option<Make> {
    [(r"\bipads?\b", Make::IPad), (r"\b(?:iphones?|apple)\b", Make::IPhone), (r"\b(?:samsung|galaxy)\b", Make::Samsung),
     (r"\b(?:google )?pixel\b", Make::Pixel), (r"\b(?:motorola|moto)\b", Make::Motorola), (r"\blg\b", Make::Lg), (r"\bone ?plus\b", Make::OnePlus),
     (r"\b(?:tcl|alcatel|cricket|nokia|zte|blu|xiaomi|redmi|android)\b", Make::Other)]
        .into_iter().find(|(p, _)| hit(p, t)).map(|(_, m)| m)
}

fn asks_reset(t: &str) -> bool {
    if hit(r"\b(?:tvs?|television|watch|earbuds|buds|headphones?|headset|router|modem|monitor|soundbar|fridge|washer|phone (?:number|bill|plan|case|link)|network settings|app|screen (?:clean|wipe)|clean)\b", t) { return false; }
    let device = format!(r"\b{DEVICE}\b");
    (hit(r"\b(?:factory|hard|master)[- ]?(?:data )?reset\w*\b", t) && hit(&device, t))
        || hit(&format!(r"\b(?:reset|wipe|erase)\s+(?:(?:my|this|that|the|a|an|these|those|old|used|locked|whole|entire)\s+){{0,3}}(?:\w+\s+)?{DEVICE}(?:\s+\w+)?\s*(?:$|[.?!,]|(?:if|when|that|without|so|because|i|from|with|to factory|completely)\b)"), t)
        || hit(&format!(r"\b(?:forgot\w*|don'?t (?:know|have)|can(?:'?t|not) (?:get|remember)|lost)\b.{{0,20}}\b(?:passcodes?|pin|pattern|password)\b.{{0,15}}\b(?:to|of|for|on)\b.{{0,15}}\b{DEVICE}\s*(?:$|[.?!,])"), t)
        || hit(&format!(r"\blocked out of\b.{{0,15}}\b{DEVICE}\s*(?:$|[.?!,])"), t)
}

fn asks_account_lock(t: &str, context: bool) -> bool {
    hit(r"\b(?:frp|factory reset protection|activation lock|locked to (?:the |an? |its )?(?:previous |old )?owner)\b", t)
        || hit(r"\b(?:bypass|get (?:past|around)|remove|skip|unlock|crack)\b.{0,30}\b(?:google|icloud|apple) (?:account |id )?(?:lock|verification|account)\b", t)
        || (context && hit(r"\b(?:asks?|asking|wants?|needs?|says?)\b.{0,40}\b(?:google|apple|icloud|owner'?s?|previous|old|original)\b.{0,20}(?:account|id|pin|password|login|email|passcode)\b", t))
}

/// The guide's answer (spoken, details) when the line asks about resetting a phone, or carries on
/// from the guide: the make, "it says no command", "it wants a Google account".
pub fn answer(line: &str, history: &[Value]) -> Option<(String, String)> {
    let t = crate::knowledge::own_words(line).replace('\u{2019}', "'");
    let t = t.trim();
    if t.len() > 300 { return None; } // pasted text, not a question about a phone in hand
    let recent: Vec<&str> = history.iter().rev().take(6).filter_map(|i| i.get("content").and_then(Value::as_str)).collect();
    let context = history.iter().rev().take(6).any(|i| i.get("role").and_then(Value::as_str) == Some("assistant")
        && i.get("content").and_then(Value::as_str).is_some_and(|c| c.contains(MARK)));
    if asks_account_lock(t, context) { return Some(account_lock()); }
    if context && hit(r"\bno command\b", t) {
        return Some(("That's normal in a phone reset. Hold Power, tap Volume Up once, then let go of both. The recovery menu appears. Then choose Wipe data, factory reset.".into(),
            "\"No command\" with a fallen robot is the screen just before the recovery menu. If it doesn't open the first time, try again: keep Power held down, and press Volume Up only briefly.".into()));
    }
    if context && hit(r"\b(?:no menu|nothing happen\w*|(?:did not|didn't|doesn't|not|isn't) work\w*|(?:just|only) (?:turns on|starts|boots|restarts)|(?:won't|can't) turn (?:it )?off)\b", t) {
        return Some(("Let's try the phone reset again. Hold Power and Volume Down for up to 30 seconds to force a restart. The moment the screen goes black, switch to the other pair, Power and Volume Up, and keep holding until a menu appears.".into(),
            "If it still starts normally:\n- Charge it for 30 minutes first.\n- Plug it into the PC with a cable that carries data. Many newer Samsungs open the menu only while connected.\n- Let go as soon as the logo appears, or keep holding past it: models differ.\n- Check that the volume buttons really click. A worn or wet button stops this from working.\n- Look up the exact model number on the maker's support site.".into()));
    }
    let short = t.split_whitespace().count() <= 7;
    if asks_reset(t) || (context && short && make(t).is_some()) {
        // "How do I reset it" after "it's a Samsung" keeps the make from the lines before.
        let m = make(t).filter(|m| *m != Make::Other).or_else(|| if context { recent.iter().find_map(|c| make(c).filter(|m| *m != Make::Other && !c.contains(MARK))) } else { None });
        return Some(match m {
            Some(m @ (Make::IPhone | Make::IPad)) => apple(m, t),
            m => android(m.unwrap_or(Make::Other), make(t).is_some()),
        });
    }
    None
}

const AFTER: &str = "AFTERWARDS\n- Normal setup screen: it's ready to use.\n- It asks for the previous owner's account or PIN: it's still locked to its owner. I can't get around that. Only the owner can clear it, or sometimes the maker with proof of purchase.";
const FOUND: &str = "IF THE PHONE WAS FOUND, BOUGHT USED OR THROWN AWAY\n- Check that it isn't lost or stolen. The IMEI is often on the SIM tray or the back, or dial *#06#. Enter it at stolenphonechecker.org. If it's flagged, or the screen shows a message from the owner, hand it to the carrier or the police.\n- Don't charge or open a phone with a swollen battery: it's a fire risk.";

fn android(m: Make, named: bool) -> (String, String) {
    let (name, buttons, spoken) = match m {
        Make::Samsung => ("Samsung", "Plug it into the PC with a data cable (many newer Samsungs need this). Hold Volume Up and the Side (Power) button until the logo appears, then let go. Models with a Home button: hold Volume Up, Home and Power, no cable needed. Models with a Bixby button: hold Volume Up, Bixby and Power.",
            "plug it into the PC, then hold Power and Volume Up until the logo appears"),
        Make::Pixel => ("Pixel", "Hold Power and Volume Down for up to 30 seconds until the Fastboot screen shows. If an older Pixel doesn't react, try Power and Volume Up. Press a volume key until it says Recovery Mode, then press Power.",
            "hold Power and Volume Down until a menu shows, use a volume key to reach Recovery Mode, and press Power"),
        Make::Motorola => ("Motorola", "Hold Power and Volume Down until a menu shows. Press a volume key until it says Recovery Mode, then press Power.",
            "hold Power and Volume Down until a menu shows, use a volume key to reach Recovery Mode, and press Power"),
        Make::Lg => ("LG", "Hold Power and Volume Down. When the LG logo appears, quickly let go of Power and hold it again, without letting go of Volume Down. When it asks about a factory data reset, choose Yes with Volume Down, press Power, and confirm the same way.",
            "hold Power and Volume Down. When the LG logo appears, let go of Power and quickly hold it again, still holding Volume Down"),
        Make::OnePlus => ("OnePlus", "Hold Power and Volume Down until a menu shows. If nothing happens, try Power and Volume Up. Pick a language if it asks.",
            "hold Power and Volume Down until a menu shows. If nothing happens, try Power and Volume Up"),
        _ => ("Android", "Hold Power and Volume Up until the logo or a menu appears. If that doesn't work, try Power and Volume Down. If it offers Recovery mode, choose that with the volume keys and Power.",
            "hold Power and Volume Up until a menu appears. If that doesn't work, try Power and Volume Down"),
    };
    let wipe_spoken = if m == Make::Lg { "Then answer Yes to the factory data reset" } else { "Then choose Wipe data, factory reset, with the volume keys, and press Power" };
    let ask = if m == Make::Other { if named { " If you know the brand, such as Samsung or Motorola, tell me and I'll narrow down the buttons." } else { " What brand is it? I can narrow down the buttons." } } else { "" };
    let speech = format!("Here's the {}phone reset. It erases everything for good. Charge it to about half, turn it off, then {spoken}. {wipe_spoken}. Show details has the full steps.{ask}",
        if m == Make::Other { String::new() } else { format!("{name} ") });
    let wipe = if m == Make::Lg { "" } else { "\n4. If it says \"No command\", hold Power and tap Volume Up once.\n5. Use the volume keys to reach Wipe data/factory reset, press Power, and confirm.\n6. Choose Reboot system now." };
    let detail = format!("This erases everything on it. The buttons are on the phone itself: a locked phone can't be wiped from the PC.\n\nIF YOU CAN UNLOCK IT\nBack up, remove the Google account in Settings, Accounts, then use Settings, System, Reset options, Erase all data (Samsung: General management, Reset).\n\nIF IT'S LOCKED ({name})\n1. Charge it to about 50%.\n2. Turn it off. If it wants a passcode for that, hold Power and Volume Down for 10 to 30 seconds and do step 3 as the screen goes black.\n3. {buttons}{wipe}\n\n{AFTER}\n\n{FOUND}");
    (speech, detail)
}

fn apple(m: Make, t: &str) -> (String, String) {
    let (name, spoken, steps) = if m == Make::IPad {
        ("iPad", "With a Home button, hold Home and the top button. Without one, tap the volume button nearest the top button, tap the other one, then hold the top button",
         "1. Turn it off, and wait a minute.\n2. Connect it to the PC with a USB cable.\n3. With a Home button: hold Home and the top (or side) button together. Without one: press and quickly release the volume button nearest the top button, then the other one, then hold the top button.")
    } else {
        let spoken = if hit(r"\biphone (?:7|seven)\b", t) { "Connect the cable and straight away hold Volume Down" }
            else if hit(r"\biphone (?:[456]s?|six|five|four)\b", t) { "Connect the cable and straight away hold the Home button" }
            else if hit(r"\biphone (?:8|x[rs]?|1\d|eight|ten|eleven|twelve)\b", t) { "Connect the cable and straight away hold the side button" }
            else { "Connect the cable and straight away hold the side button. On an iPhone 7 it's Volume Down, and on a 6s or older it's the Home button" };
        ("iPhone", spoken,
         "1. Turn it off: hold the side button (with Volume Down on Face ID models) until the slider appears, and drag it.\n2. Connect the cable to the PC first, then to the iPhone, and straight away hold its button:\n   - iPhone 8 and later, SE 2nd and 3rd generation: the side button\n   - iPhone 7 and 7 Plus: Volume Down\n   - iPhone 6s and earlier, SE 1st generation: the Home button\n3. Don't let go when the Apple logo appears.")
    };
    let speech = format!("Here's the {name} phone reset. It erases everything for good. Install Apple Devices from the Microsoft Store, and turn the {name} off. {spoken}. Keep holding until you see a computer and a cable, then choose Restore on the PC. If it's locked to an Apple Account afterwards, only the owner can clear that. Show details has the full steps.")
        .replace("iPad phone reset", "iPad guide. It works like a phone reset");
    let detail = format!("This erases everything on it.\n\nIF YOU CAN UNLOCK IT\nBack up, then use Settings, General, Transfer or Reset, Erase All Content and Settings. That also signs out of the Apple Account.\n\nIF IT'S LOCKED\nInstall Apple Devices from the Microsoft Store and open it.\n{steps}\n4. Keep holding until a picture of a computer and a cable appears, then let go. If you see the passcode screen, turn it off and start again.\n5. In Apple Devices, choose the {name}, then Restore.\n6. If the download takes over 15 minutes and it leaves that screen, let the download finish, then do steps 1 to 5 again.\n\n{AFTER} On Apple devices this shows as \"Locked to Owner\".\n\n{FOUND}");
    (speech, detail)
}

fn account_lock() -> (String, String) {
    ("That lock ties it to the owner's account, and a phone reset doesn't remove it. I can't help get around it, because a thrown-away phone and a stolen one look the same. If it's yours, recover the account. If you bought it, ask the seller to remove it from theirs.".into(),
     "WAYS THAT WORK\n- Your own Google account: accounts.google.com/signin/recovery. After a new password, wait 24 hours before resetting again.\n- Your own Apple Account: iforgot.apple.com.\n- Bought used: the previous owner can remove the phone from their account online, without having it in hand.\n- You have proof of purchase: Apple or the phone's maker may be able to unlock it.\n\nIF THE OWNER CAN'T BE FOUND\nCheck the IMEI at stolenphonechecker.org and hand it in if it's flagged. Otherwise recycle it, or keep it for parts such as the screen and cameras.".into())
}

#[cfg(test)]
mod tests {
    use super::{answer, MARK};
    use serde_json::{json, Value};

    fn after(user: &str) -> Vec<Value> {
        let (speech, _) = answer(user, &[]).unwrap();
        vec![json!({"role": "user", "content": user}), json!({"role": "assistant", "content": speech})]
    }

    #[test]
    fn reset_questions_get_the_guide() {
        for (q, want) in [
            ("factory reset a phone", "What brand is it?"), ("how do I factory reset an android cricket phone", "Power and Volume Up"),
            ("I got these phones from a dump and I need to factory reset them", "Power and Volume Up"),
            ("help me reset this phone", "Power and Volume Up"), ("wipe my old samsung", "plug it into the PC"), ("how do I erase my phone", "What brand"),
            ("hard reset a moto g", "Recovery Mode"), ("factory reset my pixel 7", "Power and Volume Down"), ("factory reset an LG phone", "LG logo"),
            ("I forgot the passcode to my iPhone", "side button. On an iPhone 7"), ("factory reset an iphone 7", "hold Volume Down"),
            ("reset my ipad if I forgot the passcode", "With a Home button"), ("I'm locked out of my phone", "Volume Up"),
            ("I don't know the pin for this phone", "Volume Up"), ("factory reset an iPhone 6s", "hold the Home button"),
        ] {
            let (speech, detail) = answer(q, &[]).unwrap_or_else(|| panic!("no guide for {q}"));
            assert!(speech.contains(want), "{q}\n  wanted {want}\n  got {speech}");
            assert!(speech.contains("erases everything") && speech.contains(MARK), "{q}: {speech}");
            assert!(detail.contains("stolenphonechecker.org") && detail.contains("locked to its owner"), "{q}: {detail}");
        }
    }

    #[test]
    fn follow_ups_carry_on() {
        let h = after("how do I factory reset a phone");
        for (line, want) in [("it's a Samsung", "plug it into the PC"), ("motorola", "Recovery Mode"), ("it says no command", "tap Volume Up once"),
            ("that didn't work", "Power and Volume Up"), ("now it's asking for the previous owner's google account", "can't help get around it")] {
            let (speech, _) = answer(line, &h).unwrap_or_else(|| panic!("nothing for {line}"));
            assert!(speech.contains(want), "{line}: {speech}");
            assert!(answer(line, &[]).is_none(), "{line} without the guide before it");
        }
        // Not tied up in the guide: another subject goes on as usual.
        assert!(answer("what's the weather like", &h).is_none());
    }

    #[test]
    fn owner_locks_are_never_bypassed() {
        for q in ["how do I bypass FRP on a samsung", "bypass the google account lock", "remove icloud lock from an iphone", "how to get past activation lock"] {
            assert!(answer(q, &[]).unwrap().0.contains("can't help get around it"), "{q}");
        }
    }

    #[test]
    fn other_lines_are_left_alone() {
        for q in ["reset my phone number", "factory reset my LG TV", "wipe my phone screen clean", "reset the timer", "factory reset my router",
            "erase the photos from my phone", "I forgot my password", "reset network settings on my phone", "where is my phone", "who won the cricket",
            "my phone won't charge", "wipe my conversation history", "factory reset windows", "what's a good samsung phone", "pixel art ideas",
            "remind me to reset my phone tomorrow at 5", "does resetting a phone delete photos", "I lost my phone"] {
            assert!(answer(q, &[]).is_none(), "{q}: {:?}", answer(q, &[]));
        }
    }
}
