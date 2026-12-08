//! A KiCad board checker. It reads a .kicad_pcb file (KiCad 6 or newer) on this PC and looks for
//! the mistakes that matter most on a hobby board: mains copper too close to low-voltage copper,
//! power traces too thin for their current, chips without a decoupling capacitor close by, and
//! no ground pour. It reads only; the file is never changed or sent anywhere.
//!
//! Distances are worked out from the copper shapes in the file, with pads treated as circles as
//! wide as their longest side, so a reported gap is never wider than the real one. KiCad's own
//! DRC is still the final word; this catches what DRC doesn't know to look for.

use std::f64::consts::PI;

// ---------------------------------------------------------------- reading the file

#[derive(Debug, Clone)]
enum Sx { Atom(String), List(Vec<Sx>) }

fn parse(text: &str) -> Result<Sx, String> {
    let mut stack: Vec<Vec<Sx>> = vec![vec![]];
    let mut chars = text.char_indices().peekable();
    while let Some((_, c)) = chars.next() {
        match c {
            '(' => stack.push(vec![]),
            ')' => {
                let done = stack.pop().ok_or("The file has an extra closing bracket.")?;
                stack.last_mut().ok_or("The file has an extra closing bracket.")?.push(Sx::List(done));
            }
            '"' => {
                let mut s = String::new();
                while let Some((_, c)) = chars.next() {
                    match c {
                        '\\' => { if let Some((_, n)) = chars.next() { s.push(n); } }
                        '"' => break,
                        _ => s.push(c),
                    }
                }
                stack.last_mut().ok_or("bad file")?.push(Sx::Atom(s));
            }
            c if c.is_whitespace() => {}
            _ => {
                let mut s = String::from(c);
                while let Some(&(_, n)) = chars.peek() {
                    if n.is_whitespace() || n == '(' || n == ')' { break; }
                    s.push(n);
                    chars.next();
                }
                stack.last_mut().ok_or("bad file")?.push(Sx::Atom(s));
            }
        }
    }
    if stack.len() != 1 { return Err("The file ends in the middle of something; it may be cut short.".into()); }
    stack.pop().and_then(|mut v| v.pop()).ok_or_else(|| "The file is empty.".into())
}

impl Sx {
    fn head(&self) -> &str {
        match self { Sx::List(v) => match v.first() { Some(Sx::Atom(a)) => a, _ => "" }, _ => "" }
    }
    fn items(&self) -> &[Sx] { match self { Sx::List(v) => v, _ => &[] } }
    fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Sx> + 'a { self.items().iter().filter(move |c| c.head() == name) }
    fn child(&self, name: &str) -> Option<&Sx> { self.items().iter().find(|c| c.head() == name) }
    fn atom(&self, i: usize) -> Option<&str> { match self.items().get(i) { Some(Sx::Atom(a)) => Some(a), _ => None } }
    fn num(&self, i: usize) -> Option<f64> { self.atom(i)?.parse().ok() }
    fn atoms(&self) -> Vec<&str> { self.items().iter().skip(1).filter_map(|c| match c { Sx::Atom(a) => Some(a.as_str()), _ => None }).collect() }
}

// ---------------------------------------------------------------- the board as shapes

#[derive(Debug, Clone)]
struct Copper {
    net: String,
    layers: Vec<String>,
    /// A line from a to b with a round end of this radius (a pad or via is a point: a == b).
    a: (f64, f64),
    b: (f64, f64),
    r: f64,
    /// What it is, for the report: "U1 pin 3", "a trace", "a via", "the GND pour".
    what: String,
}

#[derive(Debug, Clone)]
struct Pad { reference: String, number: String, net: String, at: (f64, f64), r: f64 }

#[derive(Debug, Default)]
struct Board {
    copper: Vec<Copper>,
    pads: Vec<Pad>,
    /// (net, width, layer)
    traces: Vec<(String, f64, String)>,
    /// (net, layer)
    pours: Vec<(String, String)>,
    footprints: usize,
    outline: Option<((f64, f64), (f64, f64))>,
}

fn xy(s: &Sx) -> Option<(f64, f64)> { Some((s.num(1)?, s.num(2)?)) }

fn net_of(s: &Sx, names: &std::collections::HashMap<String, String>) -> String {
    let Some(n) = s.child("net") else { return String::new() };
    // KiCad 6 to 8 write (net 3 "GND") on pads and (net 3) on tracks; newer files may give the name.
    match (n.atom(1), n.atom(2)) {
        (_, Some(name)) => name.to_string(),
        (Some(id), None) => names.get(id).cloned().unwrap_or_else(|| id.to_string()),
        _ => String::new(),
    }
}

fn copper_layers(s: &Sx) -> Vec<String> {
    let mut out = vec![];
    for l in s.children("layers").chain(s.children("layer")) {
        for a in l.atoms() {
            if a.ends_with(".Cu") { out.push(a.to_string()); }
        }
    }
    out
}

fn shares_layer(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| b.iter().any(|y| x == y || x == "*.Cu" || y == "*.Cu"))
}

fn read_board(text: &str) -> Result<Board, String> {
    let root = parse(text)?;
    if root.head() != "kicad_pcb" { return Err("That isn't a KiCad board file (.kicad_pcb).".into()); }
    let mut names = std::collections::HashMap::new();
    for n in root.children("net") {
        if let (Some(id), Some(name)) = (n.atom(1), n.atom(2)) { names.insert(id.to_string(), name.to_string()); }
    }
    let mut b = Board::default();
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    let mut grow = |p: (f64, f64)| { lo = (lo.0.min(p.0), lo.1.min(p.1)); hi = (hi.0.max(p.0), hi.1.max(p.1)); };
    for item in root.items() {
        match item.head() {
            "segment" | "arc" => {
                let (Some(a), Some(e)) = (item.child("start").and_then(xy), item.child("end").and_then(xy)) else { continue };
                let w = item.child("width").and_then(|w| w.num(1)).unwrap_or(0.2);
                let net = net_of(item, &names);
                let layers = copper_layers(item);
                b.traces.push((net.clone(), w, layers.first().cloned().unwrap_or_default()));
                b.copper.push(Copper { net, layers, a, b: e, r: w / 2.0, what: "a trace".into() });
            }
            "via" => {
                let Some(at) = item.child("at").and_then(xy) else { continue };
                let size = item.child("size").and_then(|s| s.num(1)).unwrap_or(0.6);
                b.copper.push(Copper { net: net_of(item, &names), layers: vec!["*.Cu".into()], a: at, b: at, r: size / 2.0, what: "a via".into() });
            }
            "zone" => {
                let net = item.child("net_name").and_then(|n| n.atom(1)).map(String::from).unwrap_or_else(|| net_of(item, &names));
                let layers = copper_layers(item);
                for l in &layers { b.pours.push((net.clone(), l.clone())); }
                // The poured copper's edges, as thin lines.
                for fp in item.children("filled_polygon") {
                    let layer = fp.child("layer").and_then(|l| l.atom(1)).map(String::from).unwrap_or_else(|| layers.first().cloned().unwrap_or_default());
                    let pts: Vec<(f64, f64)> = fp.child("pts").map(|p| p.children("xy").filter_map(xy).collect()).unwrap_or_default();
                    for i in 0..pts.len() {
                        let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
                        b.copper.push(Copper { net: net.clone(), layers: vec![layer.clone()], a: p, b: q, r: 0.0, what: format!("the {net} pour") });
                    }
                }
            }
            "gr_line" | "gr_rect" | "gr_arc" | "gr_poly" => {
                if item.child("layer").and_then(|l| l.atom(1)) != Some("Edge.Cuts") { continue; }
                for k in ["start", "end", "mid"] { if let Some(p) = item.child(k).and_then(xy) { grow(p); } }
                if let Some(pts) = item.child("pts") { for p in pts.children("xy").filter_map(xy) { grow(p); } }
            }
            "footprint" | "module" => {
                b.footprints += 1;
                let Some(at) = item.child("at") else { continue };
                let (fx, fy) = (at.num(1).unwrap_or(0.0), at.num(2).unwrap_or(0.0));
                let rot = at.num(3).unwrap_or(0.0) * PI / 180.0;
                // KiCad 8 keeps the reference in (property "Reference" "U1"); older files in (fp_text reference "U1").
                let reference = item.children("property").find(|p| p.atom(1) == Some("Reference")).and_then(|p| p.atom(2))
                    .or_else(|| item.children("fp_text").find(|t| t.atom(1) == Some("reference")).and_then(|t| t.atom(2)))
                    .unwrap_or("?").to_string();
                for pad in item.children("pad") {
                    let Some(pat) = pad.child("at") else { continue };
                    let (px, py) = (pat.num(1).unwrap_or(0.0), pat.num(2).unwrap_or(0.0));
                    // Pad offsets turn with the footprint (y points down in KiCad).
                    let x = fx + px * rot.cos() + py * rot.sin();
                    let y = fy - px * rot.sin() + py * rot.cos();
                    let size = pad.child("size").map(|s| s.num(1).unwrap_or(0.0).max(s.num(2).unwrap_or(0.0))).unwrap_or(0.0);
                    let net = net_of(pad, &names);
                    let number = pad.atom(1).unwrap_or("").to_string();
                    let layers = copper_layers(pad);
                    if layers.is_empty() { continue; }
                    b.pads.push(Pad { reference: reference.clone(), number: number.clone(), net: net.clone(), at: (x, y), r: size / 2.0 });
                    b.copper.push(Copper { net, layers, a: (x, y), b: (x, y), r: size / 2.0, what: format!("{reference} pin {number}") });
                }
            }
            _ => {}
        }
    }
    if lo.0 < hi.0 { b.outline = Some((lo, hi)); }
    Ok(b)
}

// ---------------------------------------------------------------- geometry

fn point_seg(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) };
    let (cx, cy) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

fn seg_seg(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> f64 {
    let cross = |o: (f64, f64), p: (f64, f64), q: (f64, f64)| (p.0 - o.0) * (q.1 - o.1) - (p.1 - o.1) * (q.0 - o.0);
    let (d1, d2, d3, d4) = (cross(c, d, a), cross(c, d, b), cross(a, b, c), cross(a, b, d));
    if ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) && d1 != 0.0 && d3 != 0.0 { return 0.0; }
    point_seg(a, c, d).min(point_seg(b, c, d)).min(point_seg(c, a, b)).min(point_seg(d, a, b))
}

/// The gap between two pieces of copper, edge to edge.
fn gap(x: &Copper, y: &Copper) -> f64 { (seg_seg(x.a, x.b, y.a, y.b) - x.r - y.r).max(0.0) }

// ---------------------------------------------------------------- which nets are which

fn short_name(net: &str) -> String { net.rsplit('/').next().unwrap_or(net).to_string() }

fn net_words(net: &str) -> Vec<String> {
    short_name(net).to_uppercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Mains wiring: AC, MAINS, LIVE, NEUTRAL, HV, a 100 to 250 V name, or plain L, N or LINE
/// (LINE_OUT and the like are audio, so LINE counts only on its own).
pub fn is_mains(net: &str) -> bool {
    let w = net_words(net);
    if w.len() == 1 && (w[0] == "L" || w[0] == "N" || w[0] == "LINE") { return true; }
    w.iter().any(|x| {
        ["AC", "MAINS", "LIVE", "NEUTRAL", "HV", "VAC", "ACL", "ACN", "AC1", "AC2"].contains(&x.as_str())
            || x.trim_end_matches("VAC").trim_end_matches('V').parse::<u32>().is_ok_and(|v| (100..=250).contains(&v) && (x.ends_with('V') || x.ends_with("VAC")))
    })
}

pub fn is_ground(net: &str) -> bool { net_words(net).iter().any(|w| w.starts_with("GND") || w == "VSS" || w == "AGND" || w == "DGND" || w == "PGND" || w == "EARTH") }

/// A supply rail: +5V, 3V3, VCC, VDD, VIN, VBUS, VBAT, VMOT and the like. Ground counts too.
pub fn is_power(net: &str) -> bool {
    if is_ground(net) { return true; }
    let n = short_name(net).to_uppercase();
    let n = n.trim_start_matches(['+', '-']);
    rx_power().is_match(n)
}

fn rx_power() -> &'static regex::Regex {
    static R: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"^(?:\d+(?:\.\d+)?V\d*|\d+V\d+|VCC\w*|VDD\w*|VIN\w*|VBUS\w*|VBAT\w*|VSYS|VMOT\w*|VM|V\+|PWR\w*|VOUT\w*|VREG\w*)$").unwrap());
    &R
}

/// What a trace of this width carries at a 10 C rise in 1 oz copper (IPC-2221).
fn amps_for(width_mm: f64, outer: bool) -> f64 {
    let k = if outer { 0.048 } else { 0.024 };
    let area = width_mm / 0.0254 * 1.378; // square mils
    k * 10f64.powf(0.44) * area.powf(0.725)
}

// ---------------------------------------------------------------- the checks

#[derive(Debug, Default)]
pub struct Findings {
    /// Things to fix or look at, most serious first.
    pub problems: Vec<String>,
    /// What looked fine, and plain facts about the board.
    pub fine: Vec<String>,
}

const MAINS_BASIC_MM: f64 = 3.0;
const DECOUPLE_MM: f64 = 5.0;

pub fn check(text: &str) -> Result<Findings, String> {
    let b = read_board(text)?;
    if b.footprints == 0 && b.copper.is_empty() { return Err("That board is empty: no parts and no copper.".into()); }
    let mut f = Findings::default();
    let size = b.outline.map(|(lo, hi)| format!(", {:.1} by {:.1} mm", hi.0 - lo.0, hi.1 - lo.1)).unwrap_or_default();
    let mut layers: Vec<String> = b.copper.iter().flat_map(|c| c.layers.clone()).filter(|l| l != "*.Cu").collect();
    layers.sort();
    layers.dedup();
    f.fine.push(format!("{} parts, {} copper layers{size}.", b.footprints, layers.len().max(1)));

    // 1. Mains copper near anything else.
    let mains: Vec<&Copper> = b.copper.iter().filter(|c| is_mains(&c.net)).collect();
    if !mains.is_empty() {
        let mut worst: Option<(f64, &Copper, &Copper)> = None;
        for m in &mains {
            for o in b.copper.iter().filter(|o| !o.net.is_empty() && !is_mains(&o.net) && shares_layer(&m.layers, &o.layers)) {
                let g = gap(m, o);
                if worst.as_ref().is_none_or(|(w, _, _)| g < *w) { worst = Some((g, m, o)); }
            }
        }
        match worst {
            Some((g, m, o)) if g < MAINS_BASIC_MM => f.problems.push(format!(
                "Mains spacing: {} on {} comes within about {:.2} mm of {} on {} (near x {:.1}, y {:.1}). Keep at least 2.5 to 3 mm for 120 to 230 V, and about 6 mm or a slot where the low-voltage side must be safe to touch (reinforced isolation).",
                m.what, short_name(&m.net), g, o.what, short_name(&o.net), m.a.0, m.a.1)),
            Some((g, _, _)) => f.fine.push(format!("Mains nets keep at least {g:.1} mm from everything else.")),
            None => {}
        }
    }

    // 2. Power traces and what they carry.
    let mut rails: Vec<(String, f64, bool)> = vec![];
    for (net, w, layer) in &b.traces {
        if !is_power(net) { continue; }
        let outer = layer == "F.Cu" || layer == "B.Cu";
        match rails.iter_mut().find(|(n, _, _)| n == net) {
            Some(r) => if *w < r.1 { r.1 = *w; r.2 = outer; },
            None => rails.push((net.clone(), *w, outer)),
        }
    }
    rails.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    for (net, w, outer) in &rails {
        let amps = amps_for(*w, *outer);
        let line = format!("{} has traces as narrow as {:.2} mm, good for about {:.1} A at a 10 C rise in 1 oz copper{}.", short_name(net), w, amps, if *outer { "" } else { " on an inner layer" });
        if *w < 0.3 { f.problems.push(format!("Thin power trace: {line} Widen it if the rail carries more than that, or for motors, LEDs and heaters.")); } else { f.fine.push(line); }
    }

    // 3. A capacitor near each chip's supply pins.
    let mut chips: Vec<&str> = b.pads.iter().filter(|p| p.reference.starts_with('U') || p.reference.starts_with("IC")).map(|p| p.reference.as_str()).collect();
    chips.sort();
    chips.dedup();
    let caps: Vec<&Pad> = b.pads.iter().filter(|p| p.reference.starts_with('C') && p.reference[1..].starts_with(|c: char| c.is_ascii_digit())).collect();
    let mut decoupled = 0;
    for chip in &chips {
        let supply: Vec<&Pad> = b.pads.iter().filter(|p| p.reference == *chip && is_power(&p.net) && !is_ground(&p.net)).collect();
        let mut nets: Vec<&str> = supply.iter().map(|p| p.net.as_str()).collect();
        nets.sort();
        nets.dedup();
        for net in nets {
            let near = supply.iter().filter(|p| p.net == net).flat_map(|p| caps.iter().filter(move |c| c.net == net).map(move |c| {
                let d = ((p.at.0 - c.at.0).powi(2) + (p.at.1 - c.at.1).powi(2)).sqrt();
                (d, c.reference.as_str(), p.number.as_str())
            })).fold(None::<(f64, &str, &str)>, |best, x| if best.is_none_or(|b| x.0 < b.0) { Some(x) } else { best });
            match near {
                None => f.problems.push(format!("No decoupling: {chip} takes {} but no capacitor is connected to {} at all. Put a 100 nF ceramic right at its supply pin, to ground.", short_name(net), short_name(net))),
                Some((d, cap, pin)) if d > DECOUPLE_MM => f.problems.push(format!("Decoupling too far: the nearest capacitor on {} to {chip} pin {pin} is {cap}, {d:.1} mm away. Put a 100 nF ceramic within a few mm of the pin.", short_name(net))),
                Some(_) => decoupled += 1,
            }
        }
    }
    if decoupled > 0 { f.fine.push(format!("{decoupled} chip supply {} a capacitor within {DECOUPLE_MM:.0} mm.", if decoupled == 1 { "pin has" } else { "pins have" })); }

    // 4. A ground pour.
    let ground_pours: Vec<&String> = b.pours.iter().filter(|(n, _)| is_ground(n)).map(|(_, l)| l).collect();
    if ground_pours.is_empty() {
        f.problems.push("No ground pour: a solid ground plane (on a 2-layer board, most of the bottom layer) gives every signal a short return path and is the biggest single layout win.".into());
    } else {
        let mut l: Vec<&str> = ground_pours.iter().map(|s| s.as_str()).collect();
        l.sort();
        l.dedup();
        f.fine.push(format!("Ground is poured on {}.", l.join(" and ")));
    }
    Ok(f)
}

/// (spoken summary, full detail) for a checked board.
pub fn report(file_name: &str, f: &Findings) -> (String, String) {
    let n = f.problems.len();
    let speech = match n {
        0 => format!("I checked {file_name} and found nothing to fix in what I look at: mains spacing, power traces, decoupling and the ground pour. KiCad's own DRC is still worth running."),
        1 => format!("I checked {file_name} and found one thing to look at. {}", first_sentence(&f.problems[0])),
        _ => format!("I checked {file_name} and found {n} things to look at. The first: {}", first_sentence(&f.problems[0])),
    };
    let mut detail = String::new();
    if n > 0 { detail += &format!("To look at:\n{}\n\n", f.problems.iter().map(|p| format!("• {p}")).collect::<Vec<_>>().join("\n")); }
    if !f.fine.is_empty() { detail += &format!("Looks fine:\n{}\n\n", f.fine.iter().map(|p| format!("• {p}")).collect::<Vec<_>>().join("\n")); }
    detail += "Read on this PC; the file wasn't changed. Pads count as circles as wide as their longest side, so real gaps are a little wider. KiCad's DRC is still the final check.";
    (speech, detail)
}

fn first_sentence(s: &str) -> String {
    let end = s.find(". ").map(|i| i + 1).unwrap_or(s.len());
    s[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: &str = r#"(kicad_pcb (version 20221018) (generator pcbnew)
  (net 0 "")
  (net 1 "GND")
  (net 2 "+3V3")
  (net 3 "/AC_L")
  (net 4 "/SENSE")
  (net 5 "+12V")
  (gr_line (start 0 0) (end 60 0) (layer "Edge.Cuts") (width 0.1))
  (gr_line (start 60 0) (end 60 40) (layer "Edge.Cuts") (width 0.1))
  (gr_line (start 60 40) (end 0 40) (layer "Edge.Cuts") (width 0.1))
  (gr_line (start 0 40) (end 0 0) (layer "Edge.Cuts") (width 0.1))
  (footprint "Package_SO:SOIC-8" (layer "F.Cu") (at 20 20 90)
    (fp_text reference "U1" (at 0 0) (layer "F.SilkS"))
    (pad "8" smd rect (at -2.475 -1.905 90) (size 1.95 0.6) (layers "F.Cu" "F.Paste" "F.Mask") (net 2 "+3V3"))
    (pad "4" smd rect (at 2.475 1.905 90) (size 1.95 0.6) (layers "F.Cu" "F.Paste" "F.Mask") (net 1 "GND")))
  (footprint "Capacitor_SMD:C_0603" (layer "F.Cu") (at 19 24)
    (property "Reference" "C1")
    (pad "1" smd roundrect (at -0.775 0) (size 0.9 0.95) (layers "F.Cu") (net 2 "+3V3"))
    (pad "2" smd roundrect (at 0.775 0) (size 0.9 0.95) (layers "F.Cu") (net 1 "GND")))
  (footprint "Package_TO_SOT_SMD:SOT-23" (layer "F.Cu") (at 50 30)
    (property "Reference" "U2")
    (pad "3" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 5 "+12V")))
  (footprint "Connector:Screw_2" (layer "F.Cu") (at 5 5)
    (property "Reference" "J1")
    (pad "1" thru_hole circle (at 0 0) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask") (net 3 "/AC_L")))
  (segment (start 5 5) (end 5 20) (width 1) (layer "F.Cu") (net 3))
  (segment (start 6.5 8) (end 6.5 20) (width 0.25) (layer "F.Cu") (net 4))
  (segment (start 18.2 24) (end 30 24) (width 0.2) (layer "F.Cu") (net 2))
  (segment (start 50 30) (end 55 30) (width 0.5) (layer "F.Cu") (net 5))
)"#;

    #[test]
    fn finds_the_problems_on_a_small_board() {
        let f = check(BOARD).expect("check");
        let all = f.problems.join("\n");
        assert!(all.contains("Mains spacing") && all.contains("AC_L") && all.contains("SENSE"), "{all}");
        // 1 mm wide mains trace at x 5 and a 0.25 mm trace at x 6.5: 1.5 - 0.5 - 0.125 = 0.875 mm.
        assert!(all.contains("about 0.88 mm"), "{all}");
        assert!(all.contains("Thin power trace: +3V3 has traces as narrow as 0.20 mm"), "{all}");
        assert!(all.contains("No decoupling: U2 takes +12V"), "{all}");
        assert!(!all.contains("U1 takes") && !all.contains("to U1"), "{all}");
        assert!(all.contains("No ground pour"), "{all}");
        assert!(f.fine.iter().any(|l| l.contains("60.0 by 40.0 mm")), "{:?}", f.fine);
        assert!(f.fine.iter().any(|l| l.starts_with("+12V has traces as narrow as 0.50 mm")), "{:?}", f.fine);
        let (speech, detail) = report("test.kicad_pcb", &f);
        assert!(speech.starts_with("I checked test.kicad_pcb and found 4 things to look at. The first: Mains spacing"), "{speech}");
        assert!(detail.contains("To look at:") && detail.contains("Looks fine:"));
    }

    #[test]
    fn names_and_bad_files() {
        for n in ["/AC_L", "L", "N", "LINE", "MAINS_IN", "230V", "120VAC", "LIVE"] { assert!(is_mains(n), "{n}"); }
        for n in ["LED1", "/LINE_OUT_AUDIO", "+5V", "N$3", "CLK"] { assert!(!is_mains(n), "{n}"); }
        for n in ["+5V", "+3V3", "3V3", "VCC", "/VBUS", "12V", "GND", "VIN"] { assert!(is_power(n), "{n}"); }
        for n in ["SDA", "/LED_R", "RESET", "V_SENSE"] { assert!(!is_power(n), "{n}"); }
        assert!(check("(kicad_sch (version 1))").unwrap_err().contains("isn't a KiCad board"));
        assert!(check("(kicad_pcb (net 0 \"\")").unwrap_err().contains("cut short"));
        assert!((amps_for(0.8, true) - 2.0).abs() < 0.2, "{}", amps_for(0.8, true));
    }
}
