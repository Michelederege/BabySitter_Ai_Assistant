//! Numbers the way people say them: dates, times, money, phone numbers,
//! years, versions and model numbers become words before any voice reads them.

use fancy_regex::{Captures, Regex};
use std::cell::RefCell;
use std::collections::HashMap;

const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August",
    "September", "October", "November", "December"];
const MONTH_RX: &str = "January|February|March|April|May|June|July|August|September|October|November|December";

/// 1234 -> "one thousand two hundred thirty-four".
pub fn cardinal(n: u64) -> String {
    if n < 20 { return ONES[n as usize].into(); }
    if n < 100 {
        let t = TENS[(n / 10) as usize];
        return if n % 10 == 0 { t.into() } else { format!("{t}-{}", ONES[(n % 10) as usize]) };
    }
    if n < 1000 {
        let h = format!("{} hundred", ONES[(n / 100) as usize]);
        return if n % 100 == 0 { h } else { format!("{h} {}", cardinal(n % 100)) };
    }
    for (size, name) in [(1_000_000_000_000u64, "trillion"), (1_000_000_000, "billion"), (1_000_000, "million"), (1000, "thousand")] {
        if n >= size {
            let head = format!("{} {name}", cardinal(n / size));
            return if n % size == 0 { head } else { format!("{head} {}", cardinal(n % size)) };
        }
    }
    unreachable!()
}

/// 23 -> "twenty-third".
pub fn ordinal(n: u64) -> String {
    let c = cardinal(n);
    let (head, last) = match c.rfind(|ch: char| ch == ' ' || ch == '-') {
        Some(i) => (c[..=i].to_string(), c[i + 1..].to_string()),
        None => (String::new(), c.clone()),
    };
    let last = match last.as_str() {
        "one" => "first".into(), "two" => "second".into(), "three" => "third".into(), "five" => "fifth".into(),
        "eight" => "eighth".into(), "nine" => "ninth".into(), "twelve" => "twelfth".into(),
        w if w.ends_with('y') => format!("{}ieth", &w[..w.len() - 1]),
        w => format!("{w}th"),
    };
    head + &last
}

/// Four digits read in pairs, as for years and model numbers: 2026 -> "twenty twenty-six",
/// 1905 -> "nineteen oh five", 1900 -> "nineteen hundred", 2005 -> "two thousand five".
pub fn pairs(n: u64) -> String {
    if !(1000..10000).contains(&n) { return cardinal(n); }
    if (2000..2010).contains(&n) || n % 1000 == 0 { return cardinal(n); }
    let (hi, lo) = (n / 100, n % 100);
    match lo {
        0 => format!("{} hundred", cardinal(hi)),
        1..=9 => format!("{} oh {}", cardinal(hi), cardinal(lo)),
        _ => format!("{} {}", cardinal(hi), cardinal(lo)),
    }
}

fn digit_by_digit(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).map(|c| if c == '0' { "oh".to_string() } else { cardinal(c as u64 - '0' as u64) })
        .collect::<Vec<_>>().join(" ")
}

fn num(s: &str) -> Option<u64> { s.replace(',', "").parse().ok() }

fn year(y: u64) -> String { pairs(y) }

fn date_words(month: u64, day: u64, year_part: Option<u64>) -> Option<String> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) { return None; }
    let mut s = format!("{} {}", MONTHS[month as usize - 1], ordinal(day));
    if let Some(y) = year_part { s += &format!(", {}", year(y)); }
    Some(s)
}

fn clock(h: u64, m: u64, half: Option<&str>) -> Option<String> {
    if h > 23 || m > 59 { return None; }
    let (h, half) = match half {
        Some(x) => { if h == 0 || h > 12 { return None; } (h, Some(x.to_uppercase())) }
        None if h == 0 => (12, Some("AM".to_string())),
        None if h > 12 => (h - 12, Some("PM".to_string())),
        None => (h, None),
    };
    let mins = match m {
        0 if half.is_some() => String::new(),
        0 => " o'clock".into(),
        1..=9 => format!(" oh {}", cardinal(m)),
        _ => format!(" {}", cardinal(m)),
    };
    // Spaced letters so every engine says "P M", never the word "am".
    let tail = half.map(|x| format!(" {}", x.chars().map(String::from).collect::<Vec<_>>().join(" "))).unwrap_or_default();
    Some(format!("{}{mins}{tail}", cardinal(h)))
}

fn money(sym: &str, whole: &str, cents: Option<&str>, scale: Option<&str>) -> Option<String> {
    let (one, many, small, smalls) = match sym {
        "$" => ("dollar", "dollars", "cent", "cents"),
        "€" => ("euro", "euros", "cent", "cents"),
        "£" => ("pound", "pounds", "penny", "pence"),
        _ => return None,
    };
    let n = num(whole)?;
    if let Some(sc) = scale {
        let word = match sc { "k" | "K" | "thousand" => "thousand", "M" | "million" => "million",
            "B" | "bn" | "billion" => "billion", "trillion" => "trillion", _ => return None };
        let point = cents.map(|c| format!(" point {}", c.chars().map(|d| cardinal(d as u64 - '0' as u64)).collect::<Vec<_>>().join(" "))).unwrap_or_default();
        return Some(format!("{}{point} {word} {many}", cardinal(n)));
    }
    let c = cents.map(|c| if c.len() == 1 { format!("{c}0") } else { c.to_string() }).and_then(|c| c.parse::<u64>().ok()).unwrap_or(0);
    let main = format!("{} {}", cardinal(n), if n == 1 { one } else { many });
    Some(match (n, c) {
        (0, 0) => format!("zero {many}"),
        (0, c) => format!("{} {}", cardinal(c), if c == 1 { small } else { smalls }),
        (_, 0) => main,
        (_, c) => format!("{main} and {} {}", cardinal(c), if c == 1 { small } else { smalls }),
    })
}

fn fraction(a: u64, b: u64) -> Option<String> {
    if a == 0 || a >= b || !(2..=16).contains(&b) { return None; }
    let unit = match b { 2 => "half".to_string(), 4 => "quarter".to_string(), _ => ordinal(b) };
    if a == 1 { return Some(format!("one {unit}")); }
    let plural = if unit == "half" { "halves".to_string() } else { format!("{unit}s") };
    Some(format!("{} {plural}", cardinal(a)))
}

fn suffix_letters(s: &str) -> String {
    match s {
        "" => String::new(),
        "Ti" => " Ti".into(),
        _ => format!(" {}", s.chars().map(|c| if c.is_ascii_digit() { cardinal(c as u64 - '0' as u64) } else { c.to_string() }).collect::<Vec<_>>().join(" ")),
    }
}

/// Four or five digit model numbers: 4070 -> "forty seventy", 13900 -> "thirteen nine hundred".
fn model_number(d: &str) -> String {
    let n: u64 = d.parse().unwrap_or(0);
    if d.len() == 5 {
        let (hi, lo) = (n / 1000, n % 1000);
        return if lo == 0 { format!("{} thousand", cardinal(hi)) } else if lo < 100 { format!("{} oh {}", cardinal(hi), cardinal(lo)) } else { format!("{} {}", cardinal(hi), cardinal(lo)) };
    }
    pairs(n)
}

thread_local! {
    static CACHE: RefCell<HashMap<&'static str, Regex>> = RefCell::new(HashMap::new());
}

/// Replace every match of `pattern`; a None from `f` leaves that match alone.
fn sub(text: &str, pattern: &'static str, f: impl Fn(&Captures) -> Option<String>) -> String {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let re = c.entry(pattern).or_insert_with(|| Regex::new(pattern).expect(pattern));
        let mut out = String::with_capacity(text.len() + 16);
        let mut last = 0;
        for caps in re.captures_iter(text).flatten() {
            let m = caps.get(0).unwrap();
            if let Some(rep) = f(&caps) {
                out.push_str(&text[last..m.start()]);
                out.push_str(&rep);
                last = m.end();
            }
        }
        out.push_str(&text[last..]);
        out
    })
}

static PATS: [once_cell::sync::OnceCell<String>; 3] = [once_cell::sync::OnceCell::new(), once_cell::sync::OnceCell::new(), once_cell::sync::OnceCell::new()];
fn once(i: usize, f: impl FnOnce() -> String) -> &'static str { PATS[i].get_or_init(f).as_str() }

fn g<'a>(c: &'a Captures, i: usize) -> Option<&'a str> { c.get(i).map(|m| m.as_str()) }

const UNITS: &str = r"(?!\s?(?:%|°|(?i:[kmgt]i?b|ms|ghz|mhz|hz|px|bytes?|mb/s|fps|rpm|w|watts?|v|volts?|mm|cm|km|kg|lbs?)\b))";

/// Rewrite numbers in `text` so they are read aloud the natural way.
pub fn say_numbers(text: &str) -> String {
    if !text.chars().any(|c| c.is_ascii_digit()) { return text.to_string(); }
    let mut t = text.to_string();

    // Dates: 2026-12-05, 12/05/2026, Dec 5th, 2026, 5 December 2026.
    t = sub(&t, r"\b(\d{4})-(\d{1,2})-(\d{1,2})\b(?!-)", |c| {
        date_words(num(g(c, 2)?)?, num(g(c, 3)?)?, Some(num(g(c, 1)?)?))
    });
    t = sub(&t, r"(?<![\d/])\b(\d{1,2})/(\d{1,2})/(\d{4}|\d{2})\b(?![\d/])", |c| {
        let (a, b) = (num(g(c, 1)?)?, num(g(c, 2)?)?);
        let mut y = num(g(c, 3)?)?;
        if y < 100 { y += 2000; }
        let (m, d) = if a > 12 && b <= 12 { (b, a) } else { (a, b) };
        date_words(m, d, Some(y))
    });
    t = sub(&t, r"\b(Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept?|Oct|Nov|Dec)\.?(?=\s+\d)", |c| {
        let a = g(c, 1)?;
        MONTHS.iter().find(|m| m.starts_with(&a[..3])).map(|m| m.to_string())
    });
    t = sub(&t, r"\b(Mon|Tues?|Wed|Thu(?:rs?)?|Fri|Sat|Sun)\.?(?=,)", |c| {
        let a = g(c, 1)?;
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"].iter().find(|d| d.starts_with(&a[..3])).map(|d| d.to_string())
    });
    t = sub(&t, once(0, || format!(r"\b({MONTH_RX})\s+(\d{{1,2}})(?:st|nd|rd|th)?\b(?:,?\s+(\d{{4}})\b)?")), |c| {
        let d = num(g(c, 2)?)?;
        if !(1..=31).contains(&d) { return None; }
        let mut s = format!("{} {}", g(c, 1)?, ordinal(d));
        if let Some(y) = g(c, 3) { s += &format!(", {}", year(num(y)?)); }
        Some(s)
    });
    t = sub(&t, once(1, || format!(r"\b(\d{{1,2}})(?:st|nd|rd|th)?\s+(?:of\s+)?({MONTH_RX})\b(?:,?\s+(\d{{4}})\b)?")), |c| {
        let d = num(g(c, 1)?)?;
        if !(1..=31).contains(&d) { return None; }
        let mut s = format!("the {} of {}", ordinal(d), g(c, 2)?);
        if let Some(y) = g(c, 3) { s += &format!(", {}", year(num(y)?)); }
        Some(s)
    });

    // Times: 3:45 PM, 9am, 15:30.
    t = sub(&t, r"\b(\d{1,2}):(\d{2})(?::\d{2})?\s*([AaPp])\.?\s?[Mm]\b(?:\.(?=\s+[a-z]|,))?", |c| {
        clock(num(g(c, 1)?)?, num(g(c, 2)?)?, Some(&format!("{}m", g(c, 3)?)))
    });
    t = sub(&t, r"\b(\d{1,2})\s?([AaPp])\.?\s?[Mm]\b(?:\.(?=\s+[a-z]|,))?", |c| clock(num(g(c, 1)?)?, 0, Some(&format!("{}m", g(c, 2)?))));
    t = sub(&t, r"(?<![\d:.])\b([01]?\d|2[0-3]):([0-5]\d)\b(?![:\d])", |c| clock(num(g(c, 1)?)?, num(g(c, 2)?)?, None));

    // Money: $12.50, $1,200, $5k, €3.
    t = sub(&t, r"([$€£])\s?(\d{1,3}(?:,\d{3})+|\d+)(?:\.(\d{1,2}))?(?:\s?(k|K|thousand|million|M|billion|bn|B|trillion)\b)?", |c| {
        money(g(c, 1)?, g(c, 2)?, g(c, 3), g(c, 4))
    });

    // Phone numbers, read in groups of digits.
    t = sub(&t, r"(?:\+?1[\s.-])?(?:\((\d{3})\)\s?|\b(\d{3})[\s.-])(\d{3})[.-](\d{4})\b", |c| {
        let area = g(c, 1).or(g(c, 2))?;
        Some(format!("{}, {}, {}", digit_by_digit(area), digit_by_digit(g(c, 3)?), digit_by_digit(g(c, 4)?)))
    });

    // Addresses and versions: 192.168.1.1, v0.37.0.
    t = sub(&t, r"\b(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})\b", |c| {
        Some((1..=4).map(|i| cardinal(num(g(c, i).unwrap()).unwrap_or(0))).collect::<Vec<_>>().join(" dot "))
    });
    t = sub(&t, r"\b[vV]?(\d+)\.(\d+)\.(\d+)\b", |c| {
        Some((1..=3).map(|i| cardinal(num(g(c, i).unwrap()).unwrap_or(0))).collect::<Vec<_>>().join(" point "))
    });

    // Model numbers: RTX 4070, 7900X, 4070 Ti, i9-13900K.
    t = sub(&t, r"\b([A-Z]{2,}|Radeon|Ryzen \d|Core i\d|i\d)[\s-](\d{4,5})(Ti|[A-Z]{1,2}\d?D?)?\b", |c| {
        Some(format!("{} {}{}", g(c, 1)?, model_number(g(c, 2)?), suffix_letters(g(c, 3).unwrap_or(""))))
    });
    t = sub(&t, r"\b(\d{4,5})(Ti|X3D|XT|KF|KS|[XKF])\b", |c| {
        Some(format!("{}{}", model_number(g(c, 1)?), suffix_letters(g(c, 2)?)))
    });

    // Years: ranges, decades, and years after words like "in" or "since".
    t = sub(&t, r"\b(1[1-9]\d\d|20\d\d)\s?[-–]\s?(1[1-9]\d\d|20\d\d|\d\d)\b", |c| {
        let a = num(g(c, 1)?)?;
        let mut b = num(g(c, 2)?)?;
        if b < 100 { b += a / 100 * 100; }
        if b <= a { return None; }
        Some(format!("{} to {}", year(a), year(b)))
    });
    t = sub(&t, r"\b(1[1-9]\d0|20\d0)s\b", |c| {
        let w = year(num(g(c, 1)?)?);
        Some(if let Some(s) = w.strip_suffix('y') { format!("{s}ies") } else { format!("{w}s") })
    });
    t = sub(&t, once(2, || format!(r"(?i)\b(in|since|by|until|till|from|before|after|during|of|year|around|circa|spring|summer|fall|autumn|winter|early|late|mid)\s+(1[1-9]\d\d|20\d\d)\b{UNITS}(?![.,]\d)")), |c| {
        Some(format!("{} {}", g(c, 1)?, year(num(g(c, 2)?)?)))
    });

    // Ordinals, fractions, "No. 5".
    t = sub(&t, r"\b(\d{1,9})(st|nd|rd|th)\b", |c| Some(ordinal(num(g(c, 1)?)?)));
    t = sub(&t, r"(?<![\d/.])\b(\d{1,2})/(\d{1,2})\b(?![\d/])", |c| {
        match (g(c, 1)?, g(c, 2)?) {
            ("24", "7") => None,
            ("50", "50") => Some("fifty-fifty".into()),
            (a, b) => fraction(num(a)?, num(b)?),
        }
    });
    t = sub(&t, r"\bNo\.\s?(?=\d)", |_| Some("number ".into()));
    say_units(&t)
}

/// Electrical units after a number: 4.7 kΩ, 20 mA, 3.3V, 100nF, 16 MHz.
fn say_units(text: &str) -> String {
    let mut t = text.to_string();
    const UNITS: [(&str, &str); 30] = [
        ("MΩ", "megohms"), ("kΩ", "kilohms"), ("Ω", "ohms"), ("kohms?", "kilohms"),
        ("mAh", "milliamp hours"), ("Ah", "amp hours"), ("kWh", "kilowatt hours"), ("Wh", "watt hours"),
        ("µA", "microamps"), ("uA", "microamps"), ("mA", "milliamps"), ("A", "amps"),
        ("mV", "millivolts"), ("kV", "kilovolts"), ("VAC", "volts AC"), ("VDC", "volts DC"), ("V", "volts"),
        ("mW", "milliwatts"), ("kW", "kilowatts"), ("W", "watts"),
        ("pF", "picofarads"), ("nF", "nanofarads"), ("µF", "microfarads"), ("uF", "microfarads"),
        ("µH", "microhenries"), ("uH", "microhenries"), ("mH", "millihenries"),
        ("kHz", "kilohertz"), ("MHz", "megahertz"), ("Hz", "hertz"),
    ];
    static PATTERNS: once_cell::sync::Lazy<Vec<(&'static str, &'static str)>> = once_cell::sync::Lazy::new(|| {
        UNITS.iter().map(|(unit, words)| (&*Box::leak(format!(r"(?<=\d)\s?{unit}(?![\w/])").into_boxed_str()), *words)).collect()
    });
    for (pattern, words) in PATTERNS.iter() {
        t = sub_cached(&t, pattern, words);
    }
    // A bare C after a temperature, as in "350 C".
    sub(&t, r"(?<=\d)\s?C\b(?![\w+#])", |_| Some(" degrees C".into()))
}

/// Put the spoken unit in place of the symbol.
fn sub_cached(text: &str, pattern: &'static str, words: &str) -> String {
    sub(text, pattern, |_| Some(format!(" {words}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_for_numbers() {
        assert_eq!(cardinal(0), "zero");
        assert_eq!(cardinal(1234567), "one million two hundred thirty-four thousand five hundred sixty-seven");
        assert_eq!(ordinal(23), "twenty-third");
        assert_eq!(ordinal(12), "twelfth");
        assert_eq!(ordinal(40), "fortieth");
        assert_eq!(pairs(2026), "twenty twenty-six");
        assert_eq!(pairs(2005), "two thousand five");
        assert_eq!(pairs(1905), "nineteen oh five");
        assert_eq!(pairs(1900), "nineteen hundred");
    }

    #[test]
    fn reads_like_a_person() {
        let cases = [
            ("It's 3:45 PM.", "It's three forty-five P M."),
            ("Meet at 9am.", "Meet at nine A M."),
            ("At 3:45 p.m. tomorrow.", "At three forty-five P M tomorrow."),
            ("At 15:30 today.", "At three thirty P M today."),
            ("Starts at 10:05.", "Starts at ten oh five."),
            ("Noon is 12:00.", "Noon is twelve o'clock."),
            ("On 12/05/2026.", "On December fifth, twenty twenty-six."),
            ("Due 2026-12-05.", "Due December fifth, twenty twenty-six."),
            ("Fri, Dec 5th, 2026.", "Friday, December fifth, twenty twenty-six."),
            ("On 5 December 2026.", "On the fifth of December, twenty twenty-six."),
            ("By March 3.", "By March third."),
            ("It costs $12.50.", "It costs twelve dollars and fifty cents."),
            ("About $1,200 total.", "About one thousand two hundred dollars total."),
            ("Just $1.", "Just one dollar."),
            ("Only $0.99.", "Only ninety-nine cents."),
            ("Raised $5k.", "Raised five thousand dollars."),
            ("Worth $1.5 million.", "Worth one point five million dollars."),
            ("Call 555-123-4567.", "Call five five five, one two three, four five six seven."),
            ("Call (800) 555-0100.", "Call eight oh oh, five five five, oh one oh oh."),
            ("Version 0.37.0 is out.", "Version zero point thirty-seven point zero is out."),
            ("Ping 192.168.1.1 now.", "Ping one hundred ninety-two dot one hundred sixty-eight dot one dot one now."),
            ("An RTX 4070 card.", "An RTX forty seventy card."),
            ("A Ryzen 9 7900X chip.", "A Ryzen 9 seventy-nine hundred X chip."),
            ("The i9-13900K.", "The i9 thirteen nine hundred K."),
            ("Born in 1990.", "Born in nineteen ninety."),
            ("Since 2009 it has run.", "Since two thousand nine it has run."),
            ("The 1990s were loud.", "The nineteen nineties were loud."),
            ("From 2024-2026.", "From twenty twenty-four to twenty twenty-six."),
            ("In 2048 MB of memory.", "In 2048 MB of memory."),
            ("The 1st, 2nd and 23rd.", "The first, second and twenty-third."),
            ("Add 1/2 a cup and 3/4 more.", "Add one half a cup and three quarters more."),
            ("Open 24/7.", "Open 24/7."),
            ("It's No. 5.", "It's number 5."),
            ("Room 101 has 3.5 chairs.", "Room 101 has 3.5 chairs."),
            ("No digits here.", "No digits here."),
            ("Use a 4.7 kΩ pull-up.", "Use a 4.7 kilohms pull-up."),
            ("It draws 20mA at 3.3V.", "It draws 20 milliamps at 3.3 volts."),
            ("A 100nF and a 10 µF cap.", "A 100 nanofarads and a 10 microfarads cap."),
            ("Set the iron to 350 C.", "Set the iron to 350 degrees C."),
            ("A 16 MHz crystal, 2A fuse, 5W resistor.", "A 16 megahertz crystal, 2 amps fuse, 5 watts resistor."),
            ("A 220Ω resistor on 12 VDC.", "A 220 ohms resistor on 12 volts DC."),
            ("A 5000 mAh pack.", "A 5000 milliamp hours pack."),
            ("USB-C and Type C stay.", "USB-C and Type C stay."),
        ];
        let bad: Vec<String> = cases.iter().filter(|(i, o)| say_numbers(i) != *o)
            .map(|(i, o)| format!("{i:?}\n  want {o:?}\n  got  {:?}", say_numbers(i))).collect();
        assert!(bad.is_empty(), "\n{}", bad.join("\n"));
    }
}
