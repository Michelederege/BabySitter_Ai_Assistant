//! Electronics expertise: PCB design, soldering, components, circuits, test gear and
//! device repair. Finds the topics a question is about, adds checked reference facts
//! for the AI, and does the arithmetic itself (color codes, SMD codes, LED resistors,
//! Ohm's law, dividers, RC filters, trace widths) so a small model never guesses a number.

use regex::Regex;
use serde_json::Value;
use std::f64::consts::PI;
use once_cell::sync::Lazy as LazyLock;

fn rx(p: &str) -> Regex { Regex::new(&format!("(?i){p}")).expect(p) }

struct Topic { id: &'static str, strong: Regex, weak: Option<(Regex, Regex)>, note: &'static str }

const CONTEXT: &str = r"\b(?:pcbs?|boards?|circuits?|electronics?|electronic|components?|chips?|ics?|smd|smt|through[- ]hole|breadboard|arduino|esp32|esp8266|microcontroller|solder\w*|resistors?|capacitors?|transistors?|mosfets?|diodes?|leds?|volts?|voltage|amps?|current|ohms?|schematics?|kicad)\b";

static TOPICS: LazyLock<Vec<Topic>> = LazyLock::new(|| vec![
    Topic { id: "safety",
        strong: rx(r"\b(?:mains|line voltage|120 ?v(?:ac)?|230 ?v(?:ac)?|240 ?v(?:ac)?|high voltage|hv|isolation transformer|dim[- ]bulb|microwave (?:oven )?(?:capacitor|transformer|repair|fix)|crt|flyback transformer|(?:discharg\w*|charged) (?:a |the |big |large )?(?:capacitors?|caps?)|electrocut\w*|shock(?:ed)? me|lithium (?:cell|battery|pack)s?|li-?ion|lipo|18650s?|swollen battery)\b"),
        weak: None, note: SAFETY },
    Topic { id: "pcb_design",
        strong: rx(r"\b(?:kicad|eagle cad|autodesk eagle|easyeda|altium|diptrace|fritzing|librepcb|gerbers?|footprints?|jlc ?pcb|pcbway|osh ?park|copper pour|ground (?:plane|pour)|trace widths?|track widths?|solder ?mask|silk ?screen|stack ?ups?|(?:design|designing|make|making|create|creating|order|ordering|lay ?out|route|routing)\b.{0,30}\b(?:pcbs?|circuit boards?)|pcb (?:design|layout|routing|fab\w*|manufactur\w*|order\w*|house)|custom (?:pcbs?|boards?)|decoupling|bypass caps?|via stitching|differential pairs?|impedance control\w*|creepage|clearance rules?|design rules?|panel(?:i[sz]e|i[sz]ation|i[sz]ing)|pick[- ]and[- ]place|cpl file|annular ring)\b"),
        weak: Some((rx(r"\b(?:layout|routing|vias?|drc|erc|bom|traces?|pads?|layers?|copper|fab|stencil|netlist|ratsnest)\b"), rx(r"\b(?:pcbs?|circuit boards?|boards?|schematics?|kicad|copper|traces?)\b"))),
        note: PCB_DESIGN },
    Topic { id: "soldering",
        strong: rx(r"\b(?:solder\w*|desolder\w*|resolder\w*|reflow\w*|hot[- ]air|rework|solder ?wick|desoldering (?:braid|pump)|tinning|tin the tip|cold joints?|solder bridges?|bridged pins|chip ?quik|low[- ]melt|solder paste|stencil|drag solder\w*|tip (?:temperature|temp)|ts100|ts101|pinecil|hakko|weller|jbc)\b"),
        weak: Some((rx(r"\b(?:flux|wick|braid|tip|iron|joints?)\b"), rx(r"\b(?:solder\w*|pcbs?|boards?|pads?|pins?|joints?|smd|wires?|components?)\b"))),
        note: SOLDERING },
    Topic { id: "components",
        strong: rx(r"\b(?:color code|colour code|bands? on (?:a |the |this )?resistor|smd (?:code|marking)|marked \w+|(?:resistor|capacitor|cap|diode|transistor|mosfet|ic|chip) (?:code|marking|markings|polarity|pinout|value|rating|substitute|replacement|equivalent)|datasheet|pinout|identify (?:this|a|the) (?:component|part|chip)|what (?:is|does) (?:this|a|an|the) (?:component|part|chip)|electrolytic|tantalum|ceramic cap\w*|mlcc|zener|schottky|tvs diode|mosfets?|bjt|optocoupler|voltage regulator|ldo|thermistor|varistor|mov|polyfuse|ptc fuse|potentiometer|trimpot|inductor|ferrite bead|crystal oscillator|e12|e24|e96)\b"),
        weak: Some((rx(r"\b(?:resistors?|capacitors?|caps?|diodes?|transistors?|leds?|relays?|fuses?|crystals?|coils?|ics?)\b"), rx(r"\b(?:replace|swap|substitut\w*|equivalent|rating|value|which|what|polarity|test|testing|check|bad|blown|bulg\w*|swollen|leak\w*|burnt|burned)\b"))),
        note: COMPONENTS },
    Topic { id: "circuits",
        strong: rx(r"\b(?:circuit design|design (?:a |the )?circuit|voltage divider|ohm'?s law|current[- ]limiting resistor|pull[- ]?(?:up|down) resistors?|breadboard\w*|arduino|esp32|esp8266|raspberry pi pico|rp2040|stm32|attiny|atmega|microcontrollers?|gpio|i2c|i²c|spi bus|uart|pwm|h[- ]bridge|motor drivers?|flyback diode|555 timer|op[- ]?amps?|operational amplifier|logic level|level shift\w*|buck (?:converter|regulator)|boost (?:converter|regulator)|step[- ]?(?:up|down) (?:converter|regulator)|linear regulator|lm ?317\w*|reactance|low[- ]pass|high[- ]pass|rc filter|time constant|cutoff frequency|reverse polarity protection|led resistor|resistor for (?:an? )?leds?|power budget|current draw)\b"),
        // A part plus a power problem counts too: "my 12v led strip flickers when the motor starts".
        weak: Some((rx(r"\b(?:circuits?|schematics?|wiring|wire (?:up|in)|hook (?:up|it up)|drive|switch(?:ing)?|power(?:ing)?|supply|supplies|psu|flicker\w*|resets?|noise|noisy|sags?|sagging|voltage drops?|brown ?outs?|\d+(?:\.\d+)? ?v(?:olts?)?)\b"), rx(r"\b(?:leds?|led strips?|motors?|relays?|sensors?|transistors?|mosfets?|resistors?|capacitors?|solenoids?|servos?|steppers?)\b"))),
        note: CIRCUITS },
    Topic { id: "test_gear",
        strong: rx(r"\b(?:multimeters?|dmm|diode mode|continuity (?:mode|test|beep\w*)|oscilloscopes?|scope probes?|logic analy[sz]ers?|bench (?:power )?supply|lab (?:power )?supply|current limit\w*|esr meter|lcr meter|component tester|thermal camera|freeze spray|signal generator|function generator|frequency counter|voltage injection|inject(?:ing)? voltage|measure (?:the )?(?:voltage|current|resistance|capacitance)|how do i (?:measure|test|check) (?:a |an |the )?\w+)\b"),
        weak: None, note: TEST_GEAR },
    Topic { id: "device_repair",
        strong: rx(r"\b(?:blown fuses?|fuses? (?:keeps? )?(?:blow\w*|pop\w*)|blow\w* (?:its |the |a |my )?(?:own )?fuses?|pops? (?:its |the |a )?fuses?|trip\w* (?:the |my )?(?:circuit )?breakers?|(?:keeps|kept) blowing|board[- ]level|component[- ]level|bulging cap\w*|recap\w*|backlight (?:strips?|leds?)|led strips? (?:on|in) (?:my |the |a )?tv|power board|main board|t-?con|amplifier (?:repair|fix|hum|buzz|no sound|protect\w*)|dc offset|speaker protection|guitar pedal|effects pedal|synthesizer|power tool|cordless drill|e-?bike|e-?scooter|hoverboard|drone|power bank|battery pack|(?:phone|laptop|usb[- ]?c|wall) charger (?:repair|fix|dead|broken))\b"),
        weak: Some((rx(r"\b(?:tv|television|monitor|amp|amplifier|receiver|speakers?|radio|stereo|subwoofer|microwave|appliance|washer|washing machine|dryer|dishwasher|fridge|refrigerator|oven|toaster|kettle|fan|heater|lamp|remote|controller|toy|charger|adapter|power supply|psu|circuit board|board|keyboard|headphones?|camera|printer|vacuum|blender|coffee maker|gadget|device|electronics?)\b"), rx(r"\b(?:repair\w*|fix\w*|broken|broke|dead|won'?t (?:turn|power|work|charge|start)|doesn'?t (?:turn|power|work|charge|start)|not (?:working|turning on|powering)|no power|no sound|no picture|buzzing|humming|clicking|burning smell|crackl\w*|died|faulty|diagnos\w*|troubleshoot\w*)\b"))),
        note: DEVICE_REPAIR },
]);

const SAFETY: &str = "SAFETY (say this first, since it applies here). Mains (120 or 230 volts AC) and anything above about 50 volts DC can kill. Work on mains gear unplugged; if it must be live, use an isolation transformer for the device under test and a dim-bulb tester (an incandescent bulb in series with the mains feed) for first power-up after a repair, keep one hand away, and never work alone. Never clip an ordinary oscilloscope ground lead to a mains-side node: the scope ground is earthed and it creates a short; use a differential probe or isolate the device, never the scope. The big capacitors in switch-mode supplies, TVs, monitors and amplifiers can hold a lethal or damaging charge after unplugging: measure across them, and discharge through a resistor (for example 1 to 10 kilohms rated 5 watts or more), never with a screwdriver. Do not open microwave ovens or CRTs: the high-voltage capacitor and transformer are lethal; refer those. Lithium cells: never short, puncture, or charge a swollen, damaged or hot pack; don't solder directly to 18650 cells (they are spot-welded); charge with a proper balance charger; a lithium fire needs people moved away and a fire service call. Wear eye protection when soldering or clipping leads, and ventilate flux fumes.";

const PCB_DESIGN: &str = "PCB DESIGN, checked facts. Workflow (KiCad is free and the usual choice; EasyEDA ties into JLCPCB parts): schematic with real part numbers, run ERC; assign footprints that match the exact package in the datasheet; set board outline and design rules from the fab's capabilities before routing; place parts (connectors and mechanical first, then power, then decoupling right at the pins, then the rest) before routing; route power and critical signals first; pour ground; run DRC with zero errors; check 3D view and print it 1:1 to test footprints with the real parts; export Gerbers plus drill files, and BOM and position (CPL) files if the fab assembles. Typical budget fab limits (JLCPCB, PCBWay, OSH Park, check the current page): 0.127 to 0.15 mm (5 to 6 mil) trace and space, 0.3 mm minimum drill, 0.13 mm annular ring; staying at 0.2 mm trace and space or wider and 0.3 to 0.4 mm drills is cheap and robust. Trace width from IPC-2221 for 1 oz copper, outer layer, about 10 C rise: about 0.3 mm for 1 A, 0.8 mm for 2 A, 1.4 mm for 3 A (inner layers need roughly 2.5 times as wide); signal traces of 0.2 to 0.25 mm are fine. Ground: a solid, unbroken ground plane (on a 2-layer board, the whole bottom layer if possible) is the single most important layout rule; every signal's return current flows under it, so never route a fast signal across a split or slot. 4-layer stackup for anything with fast digital or RF: signal, ground, power, signal (or signal, ground, ground, signal). Decoupling: a 100 nF ceramic at every IC power pin, as close as possible with short wide connections and a via straight to ground, plus 1 to 10 microfarad bulk per rail. Switching regulators: follow the datasheet layout; keep the hot loop (input capacitor, switch, diode or low-side FET) tiny, keep the feedback trace away from the inductor and switch node. Crystals: right beside the chip, short traces, ground guard, no traces under them; each load capacitor is 2 times (crystal load capacitance minus about 3 to 5 pF stray), C0G type. ESP32 and other Wi-Fi or Bluetooth modules: put the module at the board edge with its PCB antenna overhanging the edge or over a keep-out with no copper on any layer (no ground pour, no traces, no parts) under and around the antenna, as the module datasheet shows; never place it in the middle of the board or under a metal case, or the range drops badly. Feed its 3.3 V with a supply good for about 500 mA peaks, with 10 to 22 microfarads plus 100 nF right at the module's power pin, and give the EN pin a 10 kilohm pull-up and 1 microfarad to ground so it starts cleanly. USB 2.0 data lines: a 90 ohm differential pair, kept together and equal length, over solid ground. Mains on a board: keep at least 2.5 to 3 mm creepage and clearance from low-voltage parts (more for 230 V and for reinforced isolation per IEC 62368-1), add slots under optocouplers, fuse the input, and buy certified modules when possible. Vias carry about 1 A each for a standard 0.3 mm via; use several for power. Add test points, mounting holes, fiducials for assembly, a polarity mark and pin 1 marks in silkscreen, and thermal reliefs on ground pads so they can be hand soldered.";

const SOLDERING: &str = "SOLDERING, checked facts. Leaded 63/37 solder melts at 183 C and is the easiest to work with; set the iron around 320 to 350 C. Lead-free SAC305 melts around 217 to 220 C; use about 350 to 380 C. Higher temperatures only to push heat into big ground pads, and a bigger chisel tip beats more temperature. Flux does most of the work: add more flux whenever solder will not flow, bridges, or balls up. Keep the tip tinned and clean (brass wool), and tin it before switching off. A good joint is shiny (dull for lead-free), concave and wets both the pad and lead; a cold joint is grainy, blobby or ring-cracked around the lead: reflow it with flux. Heat the pad and lead together, feed solder into the joint, not onto the iron, about 2 to 3 seconds. Bridges between fine pins: flux, then drag a clean tip or use solder wick. SMD: tack one pad, align, solder the others, then reflow the first; drag soldering with lots of flux for fine-pitch ICs. Hot air: typically 300 to 380 C with moderate airflow, preheat large or multilayer boards from below (100 to 150 C) so parts come off without lifting pads, shield nearby plastic parts with Kapton tape. Removing through-hole parts: add fresh leaded solder first, then pump or wick; low-melt alloy (Chip Quik) frees multi-pin parts without heat damage. Old lead-free factory joints flow better after mixing in leaded solder. Clean flux residue with 99 percent isopropyl alcohol. Wash hands after handling leaded solder, don't eat at the bench, and use fume extraction.";

const COMPONENTS: &str = "COMPONENTS, checked facts. Resistor bands: 4-band is digit, digit, multiplier, tolerance; 5-band is three digits, multiplier, tolerance. Colors 0 to 9: black, brown, red, orange, yellow, green, blue, violet, grey, white; gold multiplier is times 0.1 and tolerance 5 percent, silver times 0.01 and 10 percent, brown tolerance 1 percent. Read from the end opposite the tolerance band (the gold or silver one is on the right). SMD resistor codes: 3 digits are 2 digits plus number of zeros (103 is 10 kilohms), 4 digits are 3 digits plus zeros (1002 is 10 kilohms), R marks the decimal point (4R7 is 4.7 ohms), EIA-96 is two digits plus a letter (01C is 10 kilohms). Ceramic capacitor codes are in picofarads the same way (104 is 100 nanofarads, 103 is 10 nanofarads, 102 is 1 nanofarad); letters after it are tolerance (J 5, K 10, M 20 percent). Polarity: an aluminium electrolytic's stripe marks the NEGATIVE lead (and the shorter leg); a tantalum's stripe marks the POSITIVE side; a diode's band is the cathode; an LED's longer leg is the anode and the flat on the rim is the cathode. A reversed tantalum or electrolytic can fail violently. Replacing capacitors: same capacitance, voltage rating equal or higher, same type, and for switching supplies a low-ESR part rated 105 C; a bulged or leaking top means replace. Ceramic X5R and X7R capacitors lose much of their value under DC bias in small packages; check the curve. Replacing a MOSFET: match or beat voltage and current ratings, Rds(on), gate threshold (a logic-level part is specified at 4.5 or 2.5 volts gate drive) and package pinout. Testing out of circuit: a resistor should read within tolerance; a diode reads about 0.5 to 0.7 volts one way in diode mode (0.15 to 0.45 for Schottky) and open the other; an N-channel MOSFET reads its body diode source to drain, and a near-zero reading in both directions means it is shorted. In-circuit readings are affected by parallel parts: lift one leg when in doubt. Always check the datasheet for pinouts; transistors in the same package often have different pin orders.";

const CIRCUITS: &str = "CIRCUITS, checked facts. Ohm's law: V = I times R; power P = V times I = I squared R. LED: series resistor R = (supply minus LED forward voltage) divided by current; red is about 1.8 to 2.2 volts, blue, white and true green about 2.8 to 3.3 volts; 5 to 20 milliamps is typical, and modern LEDs are bright at 2 to 5 milliamps. Voltage divider: Vout = Vin times R2 divided by (R1 plus R2); it is only for signals and references, never to power a load. RC: time constant tau = R times C; RC filter cutoff f = 1 divided by (2 pi R C). Pull-ups: 4.7 to 10 kilohms for buttons and open-drain lines; I2C usually 2.2 to 4.7 kilohms to the bus voltage. Microcontrollers: ESP32, RP2040 and most STM32 pins are 3.3 volt logic and the ESP32 and RP2040 are not 5 volt tolerant: use a level shifter or a divider on inputs from 5 volt parts. On the original ESP32, GPIO 34, 35, 36 and 39 (and 37 and 38 where present) are input-only: they cannot drive an LED or anything else, and have no internal pull-up or pull-down; use another GPIO for outputs. Avoid the strapping pins (0, 2, 5, 12, 15) and flash pins (6 to 11) for outputs too. A GPIO pin supplies only a few milliamps to about 20 to 40 at most depending on chip; drive motors, relays, solenoids and LED strips through a transistor or MOSFET. Low-side switching with an N-channel logic-level MOSFET: gate resistor 100 to 220 ohms, a 10 to 100 kilohm pull-down from gate to source so it stays off at boot. Every inductive load (relay coil, motor, solenoid) needs a flyback diode across it, cathode to positive. Motors need a driver (H-bridge such as DRV8833 or TB6612 for small DC motors) and their own supply, with grounds joined. A motor on the same supply as LEDs or a microcontroller: its starting (stall) current is often 5 to 10 times its running current, so the supply voltage sags and LEDs flicker or the board resets, and the brushes and back-EMF put spikes on the line. Fixes, in order: a supply rated for the motor's stall current plus everything else (or a separate supply for the motor, grounds joined), a flyback diode across the motor (cathode to positive), a 100 nF ceramic across the motor terminals, a large bulk capacitor (470 to 1000 microfarads, rated above the supply voltage) at the LED strip or board, thick short wires with the motor's current returning on its own ground wire to the supply (star ground) so it doesn't flow through the LED or logic ground, and a soft start (ramp the PWM up) for big motors. LC resonance: f = 1 divided by (2 pi times the square root of L times C). Linear regulator heat: P = (Vin minus Vout) times current; above about 0.5 to 1 watt use a buck converter instead. Reverse polarity protection: a series Schottky diode (simple, loses about 0.3 to 0.5 volts) or a P-channel MOSFET (almost no loss). Fuse every battery and mains input. Decouple every IC with 100 nanofarads. Common grounds: every part that exchanges signals must share ground.";

const TEST_GEAR: &str = "TEST GEAR, checked facts. Multimeter: measure voltage in parallel; measure current only in series, with the red lead moved to the A or mA jack, and move it back afterwards, because leaving it there and touching a voltage blows the meter's fuse or worse. Measure resistance, continuity and diode mode only with power off and capacitors discharged. Use a meter rated CAT II or CAT III for mains work with good probes, not a cheap unrated one. Diode mode reads a silicon junction at about 0.5 to 0.7 volts; on a board, 'diode mode to ground' readings on each rail compared with a good board find faults, and a reading near 0 on a rail means a short. Finding a short: inject a low voltage at limited current from a bench supply (start at 1 volt and 1 to 3 amps, never above the rail's normal voltage) and find the part that warms with a thermal camera, freeze spray, isopropyl alcohol that evaporates first, or a finger. Bench supply: always set the current limit before connecting a board; a first power-up at reduced current limit shows a fault as current limiting instead of smoke. Oscilloscope: compensate 10x probes on the calibration square; use the short ground spring for fast edges; the ground clip is earthed, so never connect it to a mains-referenced node. Logic analyzers (cheap 8-channel ones are fine) decode I2C, SPI and UART. An ESR meter tests electrolytic capacitors in circuit; capacitance meters need the part out of circuit.";

const DEVICE_REPAIR: &str = "DEVICE REPAIR METHOD, checked facts. Get the model number and look for the service manual or schematic and known common faults for that exact model first; many faults are documented. Ask what happened: a drop, a spill, a power surge, a wrong charger. Look before measuring: under good light and magnification check for burnt, cracked or bulging parts, corrosion, broken solder joints on connectors and heavy parts, and smell for burning. Unplugged checks first: the fuse. Never just fit a new fuse and try again, and never fit a bigger one: a fuse that blows the moment power is applied, or blew black or exploded, means a short downstream that will blow the next one too. Find the short first: resistance across the load side, then the bridge rectifier diodes, the main filter capacitors, and the switching or output transistors, which are the usual culprits; replace the fuse only with the same rating and type. For mains gear, do the next power-up through a dim-bulb tester. Never assume capacitors have drained because time passed: measure them. Then check resistance from each supply rail to ground. Then powered checks with care: input voltage, then each rail in turn from the power source outward; the first missing or wrong rail points to the fault. Common faults: switch-mode power supplies (bulged output capacitors, a shorted switching MOSFET or bridge rectifier, a dried-out startup resistor or capacitor); TVs with sound but no picture usually have a failed LED backlight strip (test LEDs with an LED tester; replace the full set); amplifiers in protection usually have a shorted output transistor or DC offset on the output (should be under about 50 millivolts); devices that work when you press on them have a cracked solder joint or connector; USB-C devices that won't charge often have a damaged port or a shorted protection chip; dead power tools and e-bikes are often the battery pack (a cell or the BMS), the switch, or worn brushes. Replace with parts of the same ratings, test after each change, and fix the root cause, not only the part that failed. If a repair involves mains internals and the person is not experienced, say so plainly and suggest a repair shop.";

const PREAMBLE: &str = "Electronics expert note for this question. Answer as an experienced electronics engineer and repair technician, and lift the short-answer rule for this reply: give a full, practical answer to exactly what was asked. Give a safety warning first only when a real hazard is involved (mains or high voltage, charged capacitors, lithium batteries, microwave ovens or CRTs); otherwise do not mention safety. For a design or how-to question, give the recommended approach and the key rules with real values. For a fault, give the likeliest cause and the cheapest check first, then the next steps in order, and say what each measurement means. Use units and standard part values. If an exact calculation is given below, use those numbers exactly and do not redo the arithmetic. If you are not sure of a specific part's pinout, rating or a model-specific fault, say to check the datasheet or service manual instead of guessing. Do not read this note out. Checked facts: ";

const FOLLOW_UP: &str = "Electronics expert note. The conversation is about electronics, and this line may continue it. If it does, answer in detail with real values and units and steps in order; use any exact calculation below as given. If the line is about something else, ignore this note. Do not read this note out. Checked facts: ";

fn own(question: &str) -> String { crate::knowledge::own_words(question) }

/// The electronics topics a question is about, most urgent first.
pub fn topics(question: &str) -> Vec<&'static str> {
    let text = own(question);
    if text.trim().is_empty() { return vec![]; }
    let context = rx(CONTEXT);
    let mut found = vec![];
    for t in TOPICS.iter() {
        let weak_hit = t.weak.as_ref().is_some_and(|(w, c)| w.is_match(&text) && c.is_match(&text));
        if t.strong.is_match(&text) || weak_hit { found.push(t.id); }
    }
    // Safety only joins an electronics question; on its own it needs an electronics word.
    if found == ["safety"] && !context.is_match(&text) && !rx(r"\b(?:repair|fix|open|discharg\w*|wire|wiring)\b").is_match(&text) { found.clear(); }
    if found.is_empty() && calculation(question).is_some() { found.push("circuits"); }
    found
}

fn carries(line: &str) -> bool {
    let t = own(line);
    let w = t.split_whitespace().count();
    if w == 0 || w > 14 { return false; }
    if rx(r"\b(?:thanks?|thank you|never ?mind|that'?s all|bye)\b").is_match(&t) { return false; }
    rx(r"^(?:yes|yeah|ok|okay|sure|continue|go on)\b|\b(?:steps?|next|then|still|same|again|instead|another|tried|didn'?t|doesn'?t|won'?t|what if|what about|how do i|why|now what|after that|reads?|measured?|shows?)\b").is_match(&t)
}

/// The topics for this turn, and whether they were carried from an earlier question.
pub fn topics_for(question: &str, history: &[Value]) -> (Vec<&'static str>, bool) {
    let own_t = topics(question);
    if !own_t.is_empty() { return (own_t, false); }
    if !carries(question) { return (vec![], false); }
    let earlier: Vec<&str> = history.iter()
        .filter(|i| i.get("role").and_then(Value::as_str) == Some("user"))
        .filter_map(|i| i.get("content").and_then(Value::as_str)).collect();
    for line in earlier.iter().rev().take(3) {
        let found = topics(line);
        if !found.is_empty() { return (found, true); }
        if !carries(line) { break; }
    }
    (vec![], false)
}

pub fn is_electronics(question: &str, history: &[Value]) -> bool { !topics_for(question, history).0.is_empty() }

/// The note for the AI: checked facts for the topics, and any exact calculation.
pub fn expert_note(question: &str, history: &[Value], max_topics: usize) -> String {
    let (found, carried) = topics_for(question, history);
    if found.is_empty() { return String::new(); }
    let mut chosen: Vec<&str> = found.iter().take(max_topics.max(1)).copied().collect();
    // Safety joins as an extra when it applies, so a design topic is never pushed out by it.
    if found[0] == "safety" && found.len() > 1 && chosen.len() < 2 { chosen.push(found[1]); }
    let facts: Vec<&str> = chosen.iter().filter_map(|id| TOPICS.iter().find(|t| t.id == *id).map(|t| t.note)).collect();
    let mut note = format!("{}{}", if carried { FOLLOW_UP } else { PREAMBLE }, facts.join(" "));
    if lethal_inside(question) || (carried && history.iter().rev().take(6).any(|m| lethal_inside(m.get("content").and_then(Value::as_str).unwrap_or("")))) {
        note = format!("{LETHAL} {note}");
    }
    if let Some(calc) = calculation(question) {
        note += &format!(" Exact calculation done by BabySitter for this question: {calc}");
    }
    note
}

const LETHAL: &str = "STRICT RULE for this reply: the question involves the inside of a microwave oven, a CRT, or another device with a lethal high-voltage section. Do not give any steps for opening it, discharging its capacitor, or testing or replacing parts inside it, even if asked directly. Say plainly and kindly that the high-voltage capacitor and transformer in it can kill even when unplugged, that this is a job for a qualified appliance repair shop, and offer safe help instead: checking the outlet, the plug and the door, or reading the error code in the manual.";

fn lethal_inside(text: &str) -> bool {
    rx(r"\b(?:microwaves?|crts?|cathode ray|flyback transformer|magnetron|tube tv|neon sign transformer|x-?ray)\b").is_match(&own(text))
        && !rx(r"\b(?:microwave (?:frequenc|band|link|radio|antenna|circuit|pcb|design|rf)\w*|reheat|cook\w*|defrost|recipe|popcorn)\b").is_match(&own(text))
}

/// BabySitter's own answer to a question about working inside a microwave oven or CRT.
/// It never goes to a model: an uncensored model ignores the strict rule in the note.
pub fn lethal_refusal(question: &str) -> Option<(String, String)> {
    let text = own(question);
    if !lethal_inside(&text) { return None; }
    if !rx(r"\b(?:fix\w*|repair\w*|open\w*|discharg\w*|capacitors?|caps?|magnetron|transformers?|diodes?|fuses?|inside|replac\w*|won'?t (?:heat|work|turn on|start)|not (?:heating|working)|doesn'?t (?:heat|work)|broken|dead|test\w*|board|wiring|rewir\w*|take (?:it )?apart|disassembl\w*|salvag\w*|harvest\w*)\b").is_match(&text) {
        return None;
    }
    let speech = "I won't walk you through the inside of that one. The high-voltage capacitor and transformer in a microwave or a tube TV can kill you even when it's unplugged, so that's a job for a qualified repair shop. I can help with the safe checks, though: the outlet, the plug and breaker, the door, or what an error code in the manual means.".to_string();
    let detail = "Why: a microwave oven's high-voltage capacitor stores a charge of about 2,000 volts or more that can stay after unplugging, and the transformer and magnetron run at lethal voltage and current. CRTs hold tens of thousands of volts on the tube. Safe things to check yourself: the wall outlet (plug in a lamp), the circuit breaker, the plug and cord for damage, whether the door closes and latches fully, and the error code in the manual. For anything inside the case, use a qualified appliance repair shop, or check whether replacement is cheaper.".to_string();
    Some((speech, detail))
}

// ---------------------------------------------------------------- calculators

const COLORS: [&str; 10] = ["black", "brown", "red", "orange", "yellow", "green", "blue", "violet", "grey", "white"];

fn color_index(w: &str) -> Option<i32> {
    match w {
        "purple" => Some(7), "gray" => Some(8),
        "gold" => Some(-1), "silver" => Some(-2),
        _ => COLORS.iter().position(|c| *c == w).map(|i| i as i32),
    }
}

fn tolerance(w: &str) -> Option<&'static str> {
    Some(match w {
        "brown" => "1%", "red" => "2%", "green" => "0.5%", "blue" => "0.25%", "violet" | "purple" => "0.1%",
        "grey" | "gray" => "0.05%", "gold" => "5%", "silver" => "10%", _ => return None,
    })
}

/// 4700 -> "4.7 kΩ".
pub fn ohms(v: f64) -> String { eng(v, "Ω") }

fn trim(x: f64) -> String {
    let s = format!("{:.3}", x);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Engineering notation with SI prefixes: 0.0000001, "F" -> "100 nF".
pub fn eng(v: f64, unit: &str) -> String {
    if v == 0.0 { return format!("0 {unit}"); }
    let prefixes = [(1e12, "T"), (1e9, "G"), (1e6, "M"), (1e3, "k"), (1.0, ""), (1e-3, "m"), (1e-6, "µ"), (1e-9, "n"), (1e-12, "p")];
    let a = v.abs();
    for (scale, p) in prefixes {
        if a >= scale * 0.9995 { return format!("{} {p}{unit}", trim(v / scale)); }
    }
    format!("{} p{unit}", trim(v / 1e-12))
}

fn resistor_from_bands(words: &[&str]) -> Option<String> {
    let n = words.len();
    if !(3..=6).contains(&n) { return None; }
    let digits = match n { 3 | 4 => 2, _ => 3 };
    let mut value = 0f64;
    for w in &words[..digits] {
        let d = color_index(w)?;
        if d < 0 { return None; }
        value = value * 10.0 + d as f64;
    }
    let m = color_index(words[digits])?;
    let mult = match m { -1 => 0.1, -2 => 0.01, d if d <= 9 => 10f64.powi(d), _ => return None };
    if m > 9 { return None; }
    let tol = if n == 3 { "20%" } else { tolerance(words[digits + 1])? };
    let named = words.join(", ");
    Some(format!("bands {named} read {}, tolerance plus or minus {tol}.", ohms(value * mult)))
}

const E24: [f64; 24] = [1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1];
const E12: [f64; 12] = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];
const E96: [u32; 96] = [100, 102, 105, 107, 110, 113, 115, 118, 121, 124, 127, 130, 133, 137, 140, 143, 147, 150, 154, 158,
    162, 165, 169, 174, 178, 182, 187, 191, 196, 200, 205, 210, 215, 221, 226, 232, 237, 243, 249, 255, 261, 267, 274, 280,
    287, 294, 301, 309, 316, 324, 332, 340, 348, 357, 365, 374, 383, 392, 402, 412, 422, 432, 442, 453, 464, 475, 487, 499,
    511, 523, 536, 549, 562, 576, 590, 604, 619, 634, 649, 665, 681, 698, 715, 732, 750, 768, 787, 806, 825, 845, 866, 887,
    909, 931, 953, 976];

/// The nearest standard value at or above `v` in a series (E12 or E24).
fn standard_up(v: f64, series: &[f64]) -> f64 {
    let decade = 10f64.powf(v.log10().floor());
    for d in [decade, decade * 10.0] {
        for s in series {
            let c = s * d;
            if c >= v * 0.9999 { return (c * 1e6).round() / 1e6; }
        }
    }
    v
}

fn standard_near(v: f64, series: &[f64]) -> f64 {
    let decade = 10f64.powf(v.log10().floor());
    let mut best = v;
    let mut err = f64::MAX;
    for d in [decade / 10.0, decade, decade * 10.0] {
        for s in series {
            let c = s * d;
            let e = (c.ln() - v.ln()).abs();
            if e < err { err = e; best = c; }
        }
    }
    (best * 1e6).round() / 1e6
}

fn bands_for(v: f64) -> Option<String> {
    if v < 1.0 { return None; }
    let exp = v.log10().floor() as i32 - 1;
    let sig = (v / 10f64.powi(exp)).round() as i32;
    let (a, b) = (sig / 10, sig % 10);
    if !(1..=9).contains(&a) || !(0..=7).contains(&exp) {
        return None;
    }
    Some(format!("{}, {}, {}, then gold for 5% tolerance", COLORS[a as usize], COLORS[b as usize], COLORS[exp as usize]))
}

fn smd_resistor(code: &str) -> Option<f64> {
    let c = code.to_uppercase();
    if c.contains('R') {
        let v: f64 = c.replace('R', ".").parse().ok()?;
        return Some(v);
    }
    if c.len() == 3 && c.chars().take(2).all(|x| x.is_ascii_digit()) && c.chars().nth(2)?.is_ascii_alphabetic() {
        let idx: usize = c[..2].parse().ok()?;
        let base = *E96.get(idx.checked_sub(1)?)? as f64;
        let mult = match c.chars().nth(2)? { 'Z' => 0.001, 'Y' | 'R' => 0.01, 'X' | 'S' => 0.1, 'A' => 1.0, 'B' | 'H' => 10.0, 'C' => 100.0, 'D' => 1e3, 'E' => 1e4, 'F' => 1e5, _ => return None };
        return Some(base * mult);
    }
    if !c.chars().all(|x| x.is_ascii_digit()) || !(3..=4).contains(&c.len()) { return None; }
    let (sig, zeros) = c.split_at(c.len() - 1);
    Some(sig.parse::<f64>().ok()? * 10f64.powi(zeros.parse::<i32>().ok()?))
}

fn cap_code(code: &str) -> Option<f64> {
    let digits: String = code.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() != 3 { return None; }
    let sig: f64 = digits[..2].parse().ok()?;
    let z: i32 = digits[2..].parse().ok()?;
    let z = match z { 0..=6 => z, 8 => -2, 9 => -1, _ => return None };
    Some(sig * 10f64.powi(z) * 1e-12)
}

static NUMBER: &str = r"(\d+(?:\.\d+)?|\.\d+)";

fn si(prefix: &str) -> f64 {
    match prefix.to_ascii_lowercase().as_str() {
        "pico" => return 1e-12, "nano" => return 1e-9, "micro" => return 1e-6, "milli" => return 1e-3, "kilo" => return 1e3, "mega" => return 1e6,
        _ => {}
    }
    match prefix { "p" => 1e-12, "n" => 1e-9, "u" | "µ" | "μ" => 1e-6, "m" => 1e-3, "k" | "K" => 1e3, "M" | "meg" => 1e6, _ => 1.0 }
}

/// Every resistance in the text, in ohms: 4.7k, 4k7, 220 ohms, 10 kΩ, 1M.
fn resistances(t: &str) -> Vec<f64> {
    let mut out = vec![];
    let re = Regex::new(r"(?i)(\d+)([kKmMR])(\d+)\b|(\d+(?:\.\d+)?)\s*(kilo|mega|milli|k|K|M|meg)?\s*(?:Ω|ohms?\b|kohms?\b|kilohms?\b|megohms?\b)|(\d+(?:\.\d+)?)\s*(k|K|M)\b(?:\s*(?:resistors?|Ω))?").unwrap();
    for c in re.captures_iter(t) {
        if let (Some(a), Some(p), Some(b)) = (c.get(1), c.get(2), c.get(3)) {
            let p = p.as_str();
            let v: f64 = format!("{}.{}", a.as_str(), b.as_str()).parse().unwrap_or(0.0);
            out.push(v * if p.eq_ignore_ascii_case("r") { 1.0 } else if p == "m" || p == "M" { 1e6 } else { 1e3 });
        } else if let Some(n) = c.get(4) {
            let whole = c.get(0).unwrap().as_str().to_lowercase();
            let mut v: f64 = n.as_str().parse().unwrap_or(0.0);
            if let Some(p) = c.get(5) { v *= si(p.as_str()); } else if whole.contains("kohm") || whole.contains("kilohm") { v *= 1e3; } else if whole.contains("megohm") { v *= 1e6; }
            out.push(v);
        } else if let (Some(n), Some(p)) = (c.get(6), c.get(7)) {
            // A bare "10k" counts as a resistance only near resistor words.
            if rx(r"\b(?:resistors?|ohms?|divider|r1|r2|pull[- ]?(?:up|down)|rc|filter|low[- ]pass|high[- ]pass|time constant|cut-?off|parallel|series|(?:ne)?555|op[- ]?amps?|feedback)\b|Ω").is_match(t) {
                out.push(n.as_str().parse::<f64>().unwrap_or(0.0) * si(p.as_str()));
            }
        }
    }
    out
}

fn quantities(t: &str, unit: &str) -> Vec<f64> {
    // Prefix words first ("100 nanofarads", "10 microhenry"), then the letters ("100nF", "10 uH").
    let re = Regex::new(&format!(r"{NUMBER}\s*(pico|nano|micro|milli|kilo|mega|p|n|u|µ|μ|m|k|M)?\s*(?:{unit})")).unwrap();
    re.captures_iter(t).filter_map(|c| {
        let v: f64 = c.get(1)?.as_str().parse().ok()?;
        Some(v * c.get(2).map(|p| si(p.as_str())).unwrap_or(1.0))
    }).collect()
}

fn volts(t: &str) -> Vec<f64> { quantities(t, r"(?:V\b|v\b|volts?\b|vdc\b|VDC\b|vac\b|VAC\b)") }
fn amps(t: &str) -> Vec<f64> { quantities(t, r"(?:A\b|a\b|amps?\b|amperes?\b)") }
fn watts(t: &str) -> Vec<f64> { quantities(t, r"(?:W\b|w\b|watts?\b)") }
fn farads(t: &str) -> Vec<f64> { quantities(t, r"(?:F\b|f\b|farads?\b)") }
fn henries(t: &str) -> Vec<f64> { quantities(t, r"(?:H\b|h\b|henr(?:y|ys|ies)\b)") }

/// A linear regulator's heat: P = (Vin - Vout) x I, with what that means for the part.
fn regulator_heat(t: &str) -> Option<String> {
    let l = t.to_lowercase();
    let fixed = rx(r"\b(?:lm)?78(?:l|m)?(\d\d)\b").captures(&l).and_then(|c| c[1].parse::<f64>().ok());
    let ams = rx(r"\b(?:ams|lm)1117[- ]?(\d(?:\.\d)?)\b").captures(&l).and_then(|c| c[1].parse::<f64>().ok());
    if rx(r"\b(?:buck|boost|switching|step[- ]?(?:up|down)) regulator").is_match(&l) { return None; }
    if fixed.is_none() && ams.is_none() && !rx(r"\b(?:linear regulator|ldo|lm317|voltage regulator|regulator)\b").is_match(&l) { return None; }
    let i = *amps(t).iter().find(|a| **a > 0.0)?;
    let mut v = volts(t);
    v.sort_by(|a, b| b.partial_cmp(a).unwrap());
    let (vin, vout) = match fixed.or(ams) {
        Some(out) => (*v.iter().find(|x| **x > out)?, out),
        None if v.len() >= 2 => (v[0], v[1]),
        None => return None,
    };
    if vout >= vin { return None; }
    let p = (vin - vout) * i;
    let rise = p * 50.0; // a TO-220 with no heatsink: about 50 C per watt
    let headroom = if fixed.is_some() && vin - vout < 2.0 { " A 78xx needs about 2 V more in than out, so this one will drop out of regulation." } else { "" };
    let advice = if p <= 0.5 { "fine without a heatsink" } else if p <= 1.5 { "it needs a heatsink" } else { "it needs a large heatsink; a buck converter would waste far less" };
    Some(format!("linear regulator from {} V down to {} V at {}: it turns ({} minus {}) times {} = {} into heat; efficiency is only {}%. A TO-220 without a heatsink rises about 50 C per watt, so about {} C above the room: {advice}.{headroom}",
        trim(vin), trim(vout), eng(i, "A"), trim(vin), trim(vout), eng(i, "A"), eng(p, "W"), trim((vout / vin * 100.0).round()), trim(rise.round())))
}

/// LC resonance: f = 1 / (2 pi sqrt(L C)).
fn lc_resonance(t: &str) -> Option<String> {
    if !rx(r"\b(?:resonan\w*|tank|lc|tuned|oscillat\w*|frequency)\b").is_match(t) { return None; }
    let l = *henries(t).iter().find(|x| **x > 0.0)?;
    let c = *farads(t).iter().find(|x| **x > 0.0)?;
    let f = 1.0 / (2.0 * PI * (l * c).sqrt());
    Some(format!("L {} with C {}: resonant frequency f = 1 / (2 pi times the square root of L times C) = {}, and the characteristic impedance, the square root of L over C, is {}. Real parts land a few percent lower because of tolerances and stray capacitance.",
        eng(l, "H"), eng(c, "F"), eng(f, "Hz"), ohms((l / c).sqrt())))
}

/// Crystal load capacitors: each one is C = 2 x (CL - Cstray).
fn crystal_caps(t: &str) -> Option<String> {
    let l = t.to_lowercase();
    if !rx(r"\b(?:crystals?|xtals?|resonators?)\b").is_match(&l) || !rx(r"\b(?:load|stray|parasitic|capacitors?|caps?)\b").is_match(&l) { return None; }
    let c: Vec<f64> = farads(t).into_iter().filter(|x| *x > 0.0 && *x < 1e-9).collect();
    if c.is_empty() { return None; }
    // The stray value is the one said next to "stray" or "parasitic" ("5 pF stray", "stray of 5 pF");
    // without those words the smaller of two values is the stray, as it almost always is.
    let unit = r"\s*(?:pico|nano|p|n)?\s*(?:farads?|f)\b";
    let named = Regex::new(&format!(r"(?i)(\d+(?:\.\d+)?){unit}[a-z ]{{0,12}}?\b(?:stray|parasitic)|(?:stray|parasitic)[a-z ]{{0,30}}?(\d+(?:\.\d+)?){unit}")).unwrap();
    let stray_named = named.captures(t).and_then(|m| m.get(1).or(m.get(2))).and_then(|n| n.as_str().parse::<f64>().ok()).map(|v| v * 1e-12);
    let (cl, stray, assumed) = match (c.len(), stray_named) {
        (1, _) => (c[0], 5e-12, ", assuming a typical 5 pF of stray capacitance"),
        (_, Some(s)) => (*c.iter().find(|x| (**x - s).abs() > 1e-15).unwrap_or(&c[0]), s, ""),
        _ => (c.iter().cloned().fold(0.0, f64::max), c.iter().cloned().fold(f64::MAX, f64::min), ""),
    };
    let each = 2.0 * (cl - stray);
    if each <= 0.0 { return Some(format!("the stray capacitance of {} is already at or above the crystal's {} load, so no load capacitors fit: use a crystal with a higher load capacitance.", eng(stray, "F"), eng(cl, "F"))); }
    // In picofarads: standard_near rounds to millionths, which would wipe out a pF value.
    let near12 = standard_near(each * 1e12, &E12) / 1e12;
    let near24 = standard_near(each * 1e12, &E24) / 1e12;
    let gives = |x: f64| eng(x / 2.0 + stray, "F");
    let pick = if (near24 - each).abs() < (near12 - each).abs() && near24 != near12 {
        format!("the nearest standard values are {} (E24, giving {} load) and {} (E12, giving {})", eng(near24, "F"), gives(near24), eng(near12, "F"), gives(near12))
    } else {
        format!("the nearest standard value is {}, giving {} load", eng(near12, "F"), gives(near12))
    };
    Some(format!("crystal load capacitors for a {} crystal{assumed} with {} stray: each capacitor is 2 times ({} minus {}) = {}; {pick}. Use C0G (NP0) ceramics, one from each crystal pin to ground, right beside the crystal.",
        eng(cl, "F"), eng(stray, "F"), eng(cl, "F"), eng(stray, "F"), eng(each, "F")))
}

fn resistor_watts(p: f64) -> &'static str {
    if p <= 0.125 / 2.0 { "an eighth of a watt (0.125 W) or more" }
    else if p <= 0.25 / 2.0 { "a quarter watt (0.25 W) or more" }
    else if p <= 0.5 / 2.0 { "half a watt (0.5 W) or more" }
    else if p <= 0.5 { "1 watt or more" }
    else if p <= 1.0 { "2 watts or more" }
    else { "a power resistor rated at least twice the dissipation" }
}

fn led_forward(t: &str) -> Option<(f64, &'static str)> {
    let l = t.to_lowercase();
    for (word, v) in [("infrared", 1.3), ("ir led", 1.3), ("red", 2.0), ("orange", 2.0), ("yellow", 2.1), ("blue", 3.1), ("white", 3.1), ("uv", 3.3), ("violet", 3.3), ("purple", 3.3), ("pink", 3.1), ("green", 3.0)] {
        if rx(&format!(r"\b{word}\b")).is_match(&l) { return Some((v, word)); }
    }
    None
}

fn led_resistor(t: &str) -> Option<String> {
    if asks_base_resistor(t) || !rx(r"\bleds?\b").is_match(t) || !rx(r"\b(?:resistors?|resistance|ohms?|current[- ]limit\w*)\b").is_match(t) { return None; }
    let mut v = volts(t);
    v.sort_by(|a, b| b.partial_cmp(a).unwrap());
    let supply = *v.first()?;
    let (vf, how) = if v.len() >= 2 { (v[1], "the forward voltage you gave".to_string()) } else {
        let (f, c) = led_forward(t).unwrap_or((2.0, "red"));
        (f, format!("a typical {c} LED forward voltage of {} V (check the datasheet)", trim(f)))
    };
    let i = amps(t).into_iter().find(|a| *a > 0.0 && *a < 2.0).unwrap_or(0.02);
    let count = rx(r"\b(\d+)\s+leds?\s+in\s+series\b").captures(t).and_then(|c| c[1].parse::<f64>().ok()).unwrap_or(1.0);
    let drop = supply - vf * count;
    if drop <= 0.0 { return Some(format!("the supply of {} V is not above the LED voltage of {} V, so no series resistor works: use a higher supply or fewer LEDs in series.", trim(supply), trim(vf * count))); }
    let exact = drop / i;
    let r = standard_up(exact, &E24);
    let actual = drop / r;
    let p = actual * actual * r;
    Some(format!("LED resistor from a {} V supply, {how}{}, at {}: exact value {}, use the next standard value up, {}, which gives about {}; it dissipates {}, so use {}.",
        trim(supply), if count > 1.0 { format!(", {} LEDs in series", count) } else { String::new() }, eng(i, "A"), ohms(exact), ohms(r), eng(actual, "A"), eng(p, "W"), resistor_watts(p)))
}

fn divider(t: &str) -> Option<String> {
    if !rx(r"\b(?:voltage )?divider\b").is_match(t) { return None; }
    let r = resistances(t);
    let mut v = volts(t);
    if r.len() >= 2 {
        let vin = *v.first()?;
        let (r1, r2) = (r[0], r[1]);
        let vout = vin * r2 / (r1 + r2);
        let i = vin / (r1 + r2);
        return Some(format!("divider with R1 (top) {} and R2 (bottom) {} from {} V: Vout = {} V, drawing {} through the pair. If you meant the other way round, Vout would be {} V.",
            ohms(r1), ohms(r2), trim(vin), trim(vout), eng(i, "A"), trim(vin * r1 / (r1 + r2))));
    }
    if v.len() >= 2 {
        v.sort_by(|a, b| b.partial_cmp(a).unwrap());
        let (vin, vout) = (v[0], v[1]);
        if vout <= 0.0 || vout >= vin { return None; }
        let r2 = 10_000.0;
        let r1 = standard_near(r2 * (vin / vout - 1.0), &E24);
        let got = vin * r2 / (r1 + r2);
        return Some(format!("to divide {} V down to {} V: R2 (bottom) 10 kΩ and R1 (top) {} gives {} V; keep the load on Vout above about 100 kΩ or buffer it.",
            trim(vin), trim(vout), ohms(r1), trim(got)));
    }
    None
}

fn rc(t: &str) -> Option<String> {
    if !rx(r"\b(?:rc|cut-?off|corner frequency|time constant|low[- ]pass|high[- ]pass|filter)\b").is_match(t) { return None; }
    let r = *resistances(t).first()?;
    let c = *farads(t).first()?;
    let tau = r * c;
    let fc = 1.0 / (2.0 * PI * r * c);
    Some(format!("R {} with C {}: time constant {} (about 5 time constants, {}, to fully charge), cutoff frequency {}.",
        ohms(r), eng(c, "F"), eng(tau, "s"), eng(5.0 * tau, "s"), eng(fc, "Hz")))
}

fn trace_width(t: &str) -> Option<String> {
    if !rx(r"\b(?:trace|track)s?\b").is_match(t) { return None; }
    let i = *amps(t).iter().find(|a| **a > 0.0)?;
    let oz = rx(r"(\d+(?:\.\d+)?)\s*oz").captures(t).and_then(|c| c[1].parse::<f64>().ok()).unwrap_or(1.0);
    let rise = rx(r"(\d+(?:\.\d+)?)\s*(?:°\s*c|c\b|degrees?)\s*(?:rise|temperature rise)").captures(t).and_then(|c| c[1].parse::<f64>().ok()).unwrap_or(10.0);
    let width = |k: f64| {
        let area = (i / (k * rise.powf(0.44))).powf(1.0 / 0.725); // square mils
        area / (oz * 1.378)
    };
    let (ext, int) = (width(0.048), width(0.024));
    Some(format!("IPC-2221 trace width for {} with {} oz copper and a {} C rise: outer layer {} mm ({} mil), inner layer {} mm ({} mil). Round up, and widen for short pulses or hot enclosures.",
        eng(i, "A"), trim(oz), trim(rise), trim(ext * 0.0254), trim(ext.ceil()), trim(int * 0.0254), trim(int.ceil())))
}

fn ohms_law(t: &str) -> Option<String> {
    if !rx(r"\b(?:ohm'?s law|how much (?:current|power|voltage)|what (?:current|power|voltage|resistance)|calculate|work out|figure out|how many (?:amps|watts|volts|ohms)|draw|dissipat\w*)\b").is_match(t) { return None; }
    if converter_kind(t).is_some() || (rx(r"\bmosfets?\b").is_match(t) && load_amps(t).is_none() && !amps(t).is_empty()) { return None; }
    let (v, i, r, p) = (volts(t).first().copied(), amps(t).first().copied(), resistances(t).first().copied(), watts(t).first().copied());
    let (v, i, r, p) = match (v, i, r, p) {
        (Some(v), Some(i), _, _) => (v, i, v / i, v * i),
        (Some(v), _, Some(r), _) => (v, v / r, r, v * v / r),
        (_, Some(i), Some(r), _) => (i * r, i, r, i * i * r),
        (Some(v), _, _, Some(p)) => (v, p / v, v * v / p, p),
        (_, Some(i), _, Some(p)) => (p / i, i, p / (i * i), p),
        (_, _, Some(r), Some(p)) => ((p * r).sqrt(), (p / r).sqrt(), r, p),
        _ => return None,
    };
    if !(v.is_finite() && i.is_finite() && r.is_finite() && p.is_finite()) { return None; }
    Some(format!("Ohm's law: {} V, {}, {}, {}.", trim(v), eng(i, "A"), ohms(r), eng(p, "W")))
}

fn codes(t: &str) -> Option<String> {
    let l = t.to_lowercase();
    // Color bands.
    let words: Vec<&str> = rx(r"[a-z]+").find_iter(&l).map(|m| m.as_str()).collect();
    let mut run: Vec<&str> = vec![];
    let mut best: Vec<&str> = vec![];
    for w in &words {
        if color_index(w).is_some() { run.push(w); } else if !["then", "and"].contains(w) || run.is_empty() {
            if run.len() > best.len() { best = run.clone(); }
            run.clear();
        }
    }
    if run.len() > best.len() { best = run; }
    if best.len() >= 3 && rx(r"\b(?:resistors?|bands?|stripes?|colou?rs?)\b").is_match(&l) {
        if let Some(s) = resistor_from_bands(&best) { return Some(format!("resistor {s}")); }
    }
    // Value to color bands.
    if rx(r"\b(?:colou?r (?:code|bands?)|bands?|colou?rs?)\b").is_match(&l) && rx(r"\bresistors?\b|Ω|\bohms?\b").is_match(t) {
        if let Some(r) = resistances(t).first() {
            if let Some(b) = bands_for(*r) { return Some(format!("a {} resistor's 4-band color code is {b}.", ohms(*r))); }
        }
    }
    // Capacitor codes.
    if let Some(c) = rx(r"\b(?:cap|capacitor|ceramic)\w*\b.{0,30}?\b(\d{3})([jkmJKM])?\b|\b(\d{3})([jkmJKM])?\s+(?:cap|capacitor|ceramic)").captures(t) {
        let code = c.get(1).or(c.get(3))?.as_str();
        let tol = c.get(2).or(c.get(4)).map(|m| match m.as_str().to_uppercase().as_str() { "J" => ", 5% tolerance", "K" => ", 10% tolerance", _ => ", 20% tolerance" }).unwrap_or("");
        let f = cap_code(code)?;
        return Some(format!("capacitor code {code} means {} ({} pF){tol}.", eng(f, "F"), trim(f / 1e-12)));
    }
    // SMD resistor codes.
    if rx(r"\b(?:smd|smt|resistors?)\b").is_match(&l) {
        if let Some(c) = rx(r"\b(?:marked|reads|says|code|marking)\s+([0-9R]{3,4}|\d\d[A-Za-z])\b|\b([0-9R]{3,4}|\d\d[A-FHRSXYZ])\s+(?:smd|resistor)").captures(t) {
            let code = c.get(1).or(c.get(2))?.as_str();
            let v = smd_resistor(code)?;
            return Some(format!("SMD resistor code {code} means {}.", ohms(v)));
        }
    }
    None
}

/// Parts in series or in parallel: resistors add in series, capacitors add in parallel.
fn combine(t: &str) -> Option<String> {
    let l = t.to_lowercase();
    let parallel = l.find("parallel");
    let series = l.find("series").filter(|_| !rx(r"\bleds?\s+in\s+series\b|\be(?:12|24|48|96)\s+series\b").is_match(&l));
    let is_parallel = match (parallel, series) { (Some(p), Some(s)) => p < s, (Some(_), None) => true, (None, Some(_)) => false, _ => return None };
    let how = if is_parallel { "in parallel" } else { "in series" };
    let r = resistances(t);
    if r.len() >= 2 && r.iter().all(|x| *x > 0.0) {
        let named = r.iter().map(|x| ohms(*x)).collect::<Vec<_>>().join(" and ");
        let (total, rule) = if is_parallel {
            (1.0 / r.iter().map(|x| 1.0 / x).sum::<f64>(), "1 divided by the sum of 1 over each")
        } else {
            (r.iter().sum::<f64>(), "the sum")
        };
        return Some(format!("{named} {how}: the total is {rule} = {}.", ohms(total)));
    }
    let c: Vec<f64> = farads(t).into_iter().filter(|x| *x > 0.0).collect();
    if c.len() >= 2 {
        let named = c.iter().map(|x| eng(*x, "F")).collect::<Vec<_>>().join(" and ");
        let (total, rule) = if is_parallel {
            (c.iter().sum::<f64>(), "capacitors in parallel add up")
        } else {
            (1.0 / c.iter().map(|x| 1.0 / x).sum::<f64>(), "capacitors in series combine like resistors in parallel, 1 divided by the sum of 1 over each")
        };
        let volts_note = if is_parallel { " The voltage rating is the lowest of the parts." } else { " In series the voltage shares unevenly unless balancing resistors are fitted." };
        return Some(format!("{named} {how}: {rule}, so the total is {}.{volts_note}", eng(total, "F")));
    }
    None
}

/// Battery run time: capacity divided by the load, and the realistic 80 percent of that.
fn battery_life(t: &str) -> Option<String> {
    let l = t.to_lowercase();
    if !rx(r"\b(?:batter(?:y|ies)|cells?|packs?|power ?banks?|18650s?|lipos?|li-?ion)\b").is_match(&l) || !rx(r"\b(?:how long|last|lasts|run ?time|runtime|run for|hours?)\b").is_match(&l) { return None; }
    let cap_rx = rx(r"(\d+(?:\.\d+)?)\s*(m)?\s*(?:ah\b|amp[- ]?hours?\b|ampere[- ]?hours?\b)|(\d+(?:\.\d+)?)\s*(?:wh\b|watt[- ]?hours?\b)|(\d+(?:\.\d+)?)\s*milliamp[- ]?hours?\b");
    let c = cap_rx.captures(&l)?;
    let rest = cap_rx.replace_all(&l, " ").to_string();
    let hours = |h: f64| if h >= 48.0 { format!("{} hours (about {} days)", trim((h * 10.0).round() / 10.0), trim((h / 24.0 * 10.0).round() / 10.0)) } else if h >= 1.0 { format!("{} hours", trim((h * 10.0).round() / 10.0)) } else { format!("{} minutes", trim((h * 60.0).round())) };
    if let Some(wh) = c.get(3).and_then(|m| m.as_str().parse::<f64>().ok()) {
        let p = *watts(&rest).iter().find(|x| **x > 0.0)?;
        let h = wh / p;
        return Some(format!("a {} Wh battery feeding {}: {} divided by {} = {} in theory; plan on about 80 percent of that, {}, because of the cutoff voltage, converter losses, age and cold.",
            trim(wh), eng(p, "W"), trim(wh), eng(p, "W"), hours(h), hours(h * 0.8)));
    }
    let ah = if let Some(n) = c.get(4) { n.as_str().parse::<f64>().ok()? / 1000.0 } else {
        let n: f64 = c.get(1)?.as_str().parse().ok()?;
        if c.get(2).is_some() { n / 1000.0 } else { n }
    };
    let (i, from) = match amps(&rest).into_iter().find(|x| *x > 0.0) {
        Some(i) => (i, String::new()),
        None => {
            let p = *watts(&rest).iter().find(|x| **x > 0.0)?;
            let v = *volts(&rest).iter().find(|x| **x > 0.0)?;
            (p / v, format!(" ({} at {} V draws {})", eng(p, "W"), trim(v), eng(p / v, "A")))
        }
    };
    let h = ah / i;
    Some(format!("a {} battery at {}{from}: {} divided by {} = {} in theory; plan on about 80 percent of that, {}, because of the cutoff voltage, age and cold.",
        eng(ah, "Ah"), eng(i, "A"), eng(ah, "Ah"), eng(i, "A"), hours(h), hours(h * 0.8)))
}

/// The 555 timer: astable frequency and duty, or a monostable pulse.
fn timer_555(t: &str) -> Option<String> {
    if !rx(r"\b(?:ne)?555\b").is_match(t) { return None; }
    let r = resistances(t);
    let c = *farads(t).iter().find(|x| **x > 0.0)?;
    let mono = rx(r"\b(?:monostable|one[- ]shot|single pulse|pulse (?:length|width|time)|delay)\b").is_match(t) || r.len() == 1;
    if mono {
        let rr = *r.first()?;
        let p = 1.1 * rr * c;
        return Some(format!("555 monostable with R {} and C {}: pulse length = 1.1 times R times C = {}.", ohms(rr), eng(c, "F"), eng(p, "s")));
    }
    if r.len() < 2 { return None; }
    let (r1, r2) = (r[0], r[1]);
    let high = 0.693 * (r1 + r2) * c;
    let low = 0.693 * r2 * c;
    let f = 1.44 / ((r1 + 2.0 * r2) * c);
    Some(format!("555 astable with R1 {}, R2 {} and C {}: frequency = 1.44 divided by ((R1 + 2 R2) times C) = {}; high for {}, low for {}, so the duty cycle is {}%. The duty cycle can't go below 50% this way; add a diode across R2 for less.",
        ohms(r1), ohms(r2), eng(c, "F"), eng(f, "Hz"), eng(high, "s"), eng(low, "s"), trim((high / (high + low) * 1000.0).round() / 10.0)))
}

/// Copper area in square millimetres for an AWG size.
fn awg_mm2(n: f64) -> f64 {
    let d = 0.127 * 92f64.powf((36.0 - n) / 39.0);
    PI * d * d / 4.0
}

fn awg_size(l: &str) -> Option<(f64, String)> {
    if let Some(c) = rx(r"\b(\d{1,2})\s*(?:awg|gauge|ga)\b").captures(l) {
        let n: f64 = c[1].parse().ok()?;
        if !(0.0..=40.0).contains(&n) { return None; }
        return Some((awg_mm2(n), format!("{} AWG", trim(n))));
    }
    let c = rx(r"(\d+(?:\.\d+)?)\s*(?:mm2|mm²|sq\.? ?mm|square millimet\w*|mm sq)").captures(l)?;
    let a: f64 = c[1].parse().ok()?;
    Some((a, format!("{} mm²", trim(a))))
}

/// Voltage lost in a cable: current times the copper's resistance, out and back.
fn wire_drop(t: &str) -> Option<String> {
    let l = t.to_lowercase();
    if !rx(r"\b(?:voltage drop|drop|loss|lose|losing|lost|thick enough|big enough|resistance)\b").is_match(&l) { return None; }
    let (area, size) = awg_size(&l)?;
    let i = *amps(t).iter().find(|x| **x > 0.0)?;
    let c = rx(r"(\d+(?:\.\d+)?)\s*(m|meters?|metres?|ft|feet|foot)\b").captures(&l)?;
    let len: f64 = c[1].parse().ok()?;
    let metres = if c[2].starts_with('f') { len * 0.3048 } else { len };
    let per_m = 0.01724 / area;
    let drop = i * per_m * 2.0 * metres;
    let share = volts(t).into_iter().find(|v| *v > 0.0).map(|v| format!(", which is {}% of {} V", trim((drop / v * 1000.0).round() / 10.0), trim(v))).unwrap_or_default();
    Some(format!("{size} copper is {} per metre. A {} m run at {} loses current times resistance, out and back (twice the length): {} times {} times {} m = {}{share}. Keep it under about 3% for most loads; a thicker wire or a shorter run lowers it. This also heats the wire by {}.",
        ohms(per_m), trim(metres), eng(i, "A"), eng(i, "A"), ohms(per_m), trim(2.0 * metres), eng(drop, "V"), eng(drop * i, "W")))
}

/// Energy and charge in a capacitor: E = half C V squared, Q = C V.
fn cap_energy(t: &str) -> Option<String> {
    if !rx(r"\b(?:energy|joules?|stored|stores|store|charge (?:in|on|held))\b").is_match(t) { return None; }
    let c = *farads(t).iter().find(|x| **x > 0.0)?;
    let v = *volts(t).iter().find(|x| **x > 0.0)?;
    let e = 0.5 * c * v * v;
    Some(format!("a {} capacitor at {} V stores E = half of C times V squared = {} and holds a charge of C times V = {}.{}",
        eng(c, "F"), trim(v), eng(e, "J"), eng(c * v, "C"), if e >= 1.0 { " That is enough to burn or weld a screwdriver tip: discharge it through a resistor." } else { "" }))
}

/// A resistor the question names: "R1 240", "R2 = 1.5k", "10k feedback resistor".
/// The name first wins, so "R1 240 ohm R2 1.5k" doesn't read 240 as R2.
fn named_ohms(t: &str, name: &str) -> Option<f64> {
    let value = r"(\d+(?:\.\d+)?)(?:\s*(kilohms?|megohms?|kilo|mega|meg|k|M)(\d+)?)?";
    let read = |c: regex::Captures| -> Option<f64> {
        let digits = match c.get(3) { Some(d) => format!("{}.{}", &c[1], d.as_str()), None => c[1].to_string() };
        Some(digits.parse::<f64>().ok()? * match c.get(2).map(|p| p.as_str().to_lowercase()).as_deref() { Some(p) if p.starts_with('k') => 1e3, Some(_) => 1e6, None => 1.0 })
    };
    let resistor = r"(?:\s+resistors?)?(?:\s+(?:is|of|at)|\s*[=:])?";
    rx(&format!(r"\b(?:{name})\b{resistor}\s*{value}")).captures(t).and_then(read)
        .or_else(|| rx(&format!(r"\b{value}\s*(?:ohms?|Ω)?\s*(?:resistor\s+)?(?:for |as |as the |of )?(?:{name})\b")).captures(t).and_then(read))
        .filter(|v| *v > 0.0)
}

/// The current a question puts through a part. A lone current is it; with several (a "30 A MOSFET
/// at 5 A") only the one after "at", "carrying" and the like counts, and otherwise none does.
fn load_amps(t: &str) -> Option<f64> {
    let all: Vec<f64> = amps(t).into_iter().filter(|x| *x > 0.0).collect();
    if all.len() <= 1 { return all.first().copied(); }
    let c = rx(r"\b(?:at|carry\w*|switch\w*|driv\w*|conduct\w*|pass\w*|with)\s+(?:an? |about |around )?(\d+(?:\.\d+)?\s*(?:milli|m)?\s*(?:amps?|amperes?|a)\b)").captures(t)?;
    amps(&c[1]).first().copied()
}

/// Op-amp gain from the two resistors. Without "inverting" or "non-inverting" both are given.
fn opamp_gain(t: &str) -> Option<String> {
    if !rx(r"\b(?:op[- ]?amps?|operational amplifiers?|(?:non[- ]?)?inverting (?:amp|amplifier|gain))\b").is_match(t) || !rx(r"\b(?:gain|amplif\w*|output|volts? out)\b").is_match(t) { return None; }
    let r = resistances(t);
    let rf = named_ohms(t, "feedback|rf");
    let rin = named_ohms(t, "rg|rin|ri|input|to ground");
    let (rf, rin, guess) = match (rf, rin) {
        (Some(f), Some(g)) => (f, g, ""),
        _ if r.len() != 2 => return None,
        (Some(f), None) => (f, *r.iter().find(|x| !close(**x, f)).unwrap_or(&f), ""),
        (None, Some(g)) => (*r.iter().find(|x| !close(**x, g)).unwrap_or(&g), g, ""),
        _ => (r[0].max(r[1]), r[0].min(r[1]), " (taking the larger one as the feedback resistor)"),
    };
    let (non, inv) = (1.0 + rf / rin, rf / rin);
    let db = |g: f64| trim((200.0 * g.log10()).round() / 10.0);
    let non_s = format!("non-inverting gain is 1 + Rf / Rg, {} ({} dB)", trim(non), db(non));
    let inv_s = format!("inverting gain is minus Rf / Rin, -{} ({} dB)", trim(inv), db(inv));
    let kind = if rx(r"\bnon[- ]?inverting\b").is_match(t) { Some((non, non_s.clone())) } else if rx(r"\binverting\b").is_match(t) { Some((-inv, inv_s.clone())) } else { None };
    let head = format!("op-amp with feedback resistor {} and the other resistor {}{guess}: ", ohms(rf), ohms(rin));
    let Some((gain, said)) = kind else { return Some(format!("{head}{non_s}; {inv_s}.")) };
    // With one voltage given it could be the input or the supply, so only a named input is used.
    let input = rx(r"(\d+(?:\.\d+)?\s*(?:milli|m)?\s*(?:volts?|v))\s+(?:input|signal|in\b)|\b(?:input|signal)\s+(?:is |of |voltage (?:is |of )?)?(\d+(?:\.\d+)?\s*(?:milli|m)?\s*(?:volts?|v)\b)")
        .captures(t).and_then(|c| c.get(1).or(c.get(2)).and_then(|m| volts(m.as_str()).first().copied()));
    let out = input.map(|v| format!(" With {} in, the output is {} times {} = {}, as long as the supply rails allow it.", eng(v, "V"), eng(v, "V"), trim(gain), eng(v * gain, "V"))).unwrap_or_default();
    Some(format!("{head}{said}.{out}"))
}

/// LM317: the output its resistors set, the resistor for a wanted output, or a constant current.
fn lm317(t: &str) -> Option<String> {
    if !rx(r"\blm\s?317\w*\b").is_match(t) { return None; }
    if rx(r"\b(?:constant|fixed)[- ]current\b|\bcurrent (?:source|regulator|limit\w*)\b").is_match(t) {
        let i = load_amps(t)?;
        let r = 1.25 / i;
        return Some(format!("LM317 as a constant current source of {}: one resistor from OUT to ADJ, 1.25 V divided by {} = {}, dissipating {} (choose a rating of at least twice that). It needs about 3 V more in than the load plus the 1.25 V.",
            eng(i, "A"), eng(i, "A"), ohms(r), eng(1.25 * i, "W")));
    }
    if let (Some(r1), Some(r2)) = (named_ohms(t, "r1"), named_ohms(t, "r2")) {
        let v = 1.25 * (1.0 + r2 / r1) + 50e-6 * r2;
        return Some(format!("LM317 with R1 (OUT to ADJ) {} and R2 (ADJ to ground) {}: Vout is 1.25 times (1 + R2 / R1) plus about 50 µA times R2 = {} V. The input must be about 3 V higher.", ohms(r1), ohms(r2), trim(v)));
    }
    if !rx(r"\b(?:resistors?|r1|r2|set|adjust\w*)\b").is_match(t) { return None; }
    let v = volts(t);
    let vout = v.iter().cloned().fold(f64::MAX, f64::min);
    if !(1..=2).contains(&v.len()) || !(1.3..=37.0).contains(&vout) { return None; }
    let r1 = named_ohms(t, "r1").unwrap_or(240.0);
    let exact = (vout - 1.25) / (1.25 / r1 + 50e-6);
    let r2 = standard_near(exact, &E24);
    Some(format!("LM317 set for {} V with R1 (OUT to ADJ) {}: R2 (ADJ to ground) works out to {}; the nearest standard value, {}, gives {} V. A 5 kΩ trimmer for R2 allows fine adjustment. The input must be about 3 V higher than the output.",
        trim(vout), ohms(r1), ohms(exact), ohms(r2), trim(1.25 * (1.0 + r2 / r1) + 50e-6 * r2)))
}

/// Which switching converter the question is about: Some(true) boost, Some(false) buck.
fn converter_kind(t: &str) -> Option<bool> {
    if rx(r"\bbuck[- /]?boost\b|\b(?:linear|ldo|(?:lm)?78[lm]?\d\d|lm317)\b").is_match(t) { return None; }
    let boost = rx(r"\b(?:boost|step[- ]?up) (?:converters?|regulators?|modules?|circuits?)\b").is_match(t);
    let buck = rx(r"\b(?:buck|step[- ]?down) (?:converters?|regulators?|modules?|circuits?)\b").is_match(t);
    if boost == buck { None } else { Some(boost) }
}

/// A buck or boost converter: duty cycle and input current. The input current depends on the real
/// efficiency, so it is written without "=" and never used to call an answer wrong.
fn converter(t: &str) -> Option<String> {
    let boost = converter_kind(t)?;
    let mut v = volts(t);
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    if v.len() != 2 || v[0] <= 0.0 { return None; }
    let (vin, vout) = if boost { (v[0], v[1]) } else { (v[1], v[0]) };
    let duty = if boost { 1.0 - vin / vout } else { vout / vin };
    let mut s = format!("{} converter from {} V to {} V: ideal duty cycle is {}, {}%.", if boost { "boost" } else { "buck" }, trim(vin), trim(vout),
        if boost { "1 minus Vin / Vout" } else { "Vout / Vin" }, trim((duty * 1000.0).round() / 10.0));
    // A stated input current isn't the load.
    let input_given = rx(r"\binput (?:current|limit\w*)(?: is| of)? (?:about )?\d|\d\s*m?a(?:mps?)? (?:input|from the input|limit)\b").is_match(t);
    if let Some(i) = load_amps(t).filter(|_| !input_given) {
        let p = vout * i;
        s.push_str(&format!(" At {} out it delivers {}; the input draws {} if it were perfect, about {} at a typical 90% efficiency, wasting about {} as heat.",
            eng(i, "A"), eng(p, "W"), eng(p / vin, "A"), eng(p / 0.9 / vin, "A"), eng(p / 0.9 - p, "W")));
    }
    Some(s)
}

/// A MOSFET's conduction heat: I squared times its on resistance.
fn mosfet_heat(t: &str) -> Option<String> {
    if !rx(r"\b(?:mosfets?|r ?ds ?\(?(?:on)?\)?)(?:\b|\s|$)").is_match(t) || !rx(r"\b(?:heat\w*|hot|power|watts?|dissipat\w*|loss\w*|wast\w*)\b").is_match(t) { return None; }
    let r = resistances(t).into_iter().find(|x| *x > 0.0 && *x < 10.0)?;
    let i = load_amps(t)?;
    let p = i * i * r;
    let advice = if p * 1.5 <= 0.5 { "fine on the board's copper" } else if p * 1.5 <= 1.5 { "give a surface-mount part plenty of copper; a bare TO-220 copes" } else { "it needs a heatsink or a lower-resistance MOSFET" };
    Some(format!("MOSFET carrying {} with {} on resistance: current squared times resistance = {}; on resistance rises about 1.5 times when hot, so plan for {}: {advice}. Use the datasheet's on resistance at your real gate voltage. Fast PWM adds switching losses on top.",
        eng(i, "A"), ohms(r), eng(p, "W"), eng(p * 1.5, "W")))
}

fn asks_base_resistor(t: &str) -> bool {
    rx(r"\bbase resistors?\b|\bresistors?\b.{0,20}\b(?:on|for|to|at) (?:the |its )?base\b").is_match(t)
        && rx(r"\b(?:transistors?|bjts?|npn|pnp|darlington|2n\d{4}\w?|bc\d{3}\w?|tip\d{2,3}\w?|s8050|s8550|relay|pin|gpio)\b").is_match(t)
}

/// The base resistor for a transistor used as a switch: a tenth of the load current into the base.
fn base_resistor(t: &str) -> Option<String> {
    if !asks_base_resistor(t) { return None; }
    let ic = load_amps(t)?;
    let l = t.to_lowercase();
    let pin = rx(r"(\d+(?:\.\d+)?)\s*v(?:olts?)?\s+(?:\w+\s+)?(?:gpio|pins?|logic|signal|output|arduino|esp\w*|pico|stm32|microcontroller|mcu)\b").captures(&l).and_then(|c| c[1].parse::<f64>().ok());
    let v = volts(t);
    let (drive, how) = if let Some(p) = pin { (p, "") }
        else if rx(r"\b(?:esp32|esp8266|pico|rp2040|stm32|raspberry pi)\b").is_match(&l) { (3.3, " (its pins are 3.3 V)") }
        else if rx(r"\b(?:arduino|attiny\w*|atmega\w*)\b").is_match(&l) { (5.0, " (taking 5 V pins)") }
        else if v.len() == 1 && v[0] <= 5.5 { (v[0], "") }
        else { return None };
    if rx(r"\b(?:darlington|tip12\d)\b").is_match(&l) || drive <= 0.9 { return None; }
    let ib = ic / 10.0;
    let r = standard_near((drive - 0.7) / ib, &E12);
    let got = (drive - 0.7) / r;
    let warn = if got > 0.02 { " That is too much for most microcontroller pins (keep them under about 12 to 20 mA): use a logic-level MOSFET instead." } else { "" };
    Some(format!("transistor switching {} from {} V{how}: for full saturation put about a tenth of that, {}, into the base; ({} minus 0.7 V) divided by {} is {}, so a {} base resistor, giving about {}.{warn} Add a flyback diode across a relay, motor or solenoid.",
        eng(ic, "A"), trim(drive), eng(ib, "A"), trim(drive), eng(ib, "A"), ohms((drive - 0.7) / ib), ohms(r), eng(got, "A")))
}

/// The series resistor for a zener reference: it carries the load plus a few milliamps for the zener.
fn zener_resistor(t: &str) -> Option<String> {
    if !rx(r"\bzeners?\b").is_match(t) || !rx(r"\b(?:resistors?|resistance|ohms?)\b").is_match(t) || !resistances(t).is_empty() { return None; }
    let mut v = volts(t);
    v.sort_by(|a, b| b.partial_cmp(a).unwrap());
    v.dedup();
    if v.len() != 2 || v[1] <= 0.0 { return None; }
    let load = load_amps(t);
    let total = load.unwrap_or(0.0) + 0.005;
    let exact = (v[0] - v[1]) / total;
    let r = standard_near(exact, &E24);
    let i = (v[0] - v[1]) / r;
    let carries = match load { Some(a) => format!("{} of load plus 5 mA for the zener", eng(a, "A")), None => "5 mA for the zener and no load, as none was given (add the load's current to it)".into() };
    Some(format!("zener series resistor from {} V to {} V, carrying {carries}: ({} minus {}) divided by {} is {}, so use about {}. The resistor dissipates {}, so use {}; with the load removed the zener dissipates {}, so rate it for at least twice that. At the lowest input voltage the zener still needs a few milliamps.",
        trim(v[0]), trim(v[1]), trim(v[0]), trim(v[1]), eng(total, "A"), ohms(exact), ohms(r), eng(i * (v[0] - v[1]), "W"), resistor_watts(i * (v[0] - v[1])), eng(i * v[1], "W")))
}

/// How long a capacitor takes to charge or discharge through a resistor to a given voltage.
fn charge_time(t: &str) -> Option<String> {
    let discharge = rx(r"\b(?:discharg\w*|drain\w*|bleed\w*)\b").is_match(t);
    if !discharge && !rx(r"\bcharg\w*\b").is_match(t) || !rx(r"\b(?:how long|time|how fast|seconds?)\b").is_match(t) { return None; }
    let c = *farads(t).iter().find(|x| **x > 0.0)?;
    // "through 10k" is a resistance even without the word resistor.
    let r = resistances(t).first().copied().or_else(|| named_ohms(t, "through|through a|via|via a")).filter(|x| *x > 0.0)?;
    let mut v = volts(t);
    v.sort_by(|a, b| b.partial_cmp(a).unwrap());
    v.dedup();
    if v.len() != 2 || v[1] <= 0.0 { return None; }
    let (hi, lo) = (v[0], v[1]);
    let tau = r * c;
    Some(if discharge {
        format!("discharging {} through {} from {} V to {} V: the time constant is {}, and the time is R times C times ln({} / {}) = {}.", eng(c, "F"), ohms(r), trim(hi), trim(lo), eng(tau, "s"), trim(hi), trim(lo), eng(tau * (hi / lo).ln(), "s"))
    } else {
        format!("charging {} from empty through {} to {} V on a {} V supply: the time constant is {}, and the time is minus R times C times ln(1 minus {} / {}) = {}.", eng(c, "F"), ohms(r), trim(lo), trim(hi), eng(tau, "s"), trim(lo), trim(hi), eng(-tau * (1.0 - lo / hi).ln(), "s"))
    })
}

/// Reactance of one capacitor or inductor at a frequency.
fn reactance(t: &str) -> Option<String> {
    if !rx(r"\b(?:reactance|impedance)\b").is_match(t) || rx(r"\b(?:characteristic|trace|controlled|differential)\b").is_match(t) { return None; }
    let f = *quantities(t, r"(?:[Hh][Zz]\b|[Hh]ertz\b)").iter().find(|x| **x > 0.0)?;
    let c = farads(t).into_iter().find(|x| *x > 0.0);
    let l = henries(t).into_iter().find(|x| *x > 0.0);
    match (c, l) {
        (Some(c), None) => Some(format!("a {} capacitor at {}: reactance is 1 / (2 pi f C) = {}.", eng(c, "F"), eng(f, "Hz"), ohms(1.0 / (2.0 * PI * f * c)))),
        (None, Some(l)) => Some(format!("a {} inductor at {}: reactance is 2 pi f L = {}.", eng(l, "H"), eng(f, "Hz"), ohms(2.0 * PI * f * l))),
        _ => None,
    }
}

/// Board and wire units: mil, inch, millimetre, copper weight, wire gauge.
fn conversions(t: &str) -> Option<String> {
    let l = t.to_lowercase();
    if !rx(r"\b(?:convert|conversion|how (?:many|much|thick|wide|big)|what(?:'s| is)|in|to|into|equals?)\b").is_match(&l) { return None; }
    if let Some(c) = rx(r"(\d+(?:\.\d+)?)\s*mils?\b").captures(&l) {
        if rx(r"\b(?:mm|millimet\w*)\b").is_match(&l) {
            let v: f64 = c[1].parse().ok()?;
            return Some(format!("{} mil is {} mm (1 mil is a thousandth of an inch, 0.0254 mm).", trim(v), trim(v * 0.0254)));
        }
    }
    if let Some(c) = rx(r"(\d+(?:\.\d+)?)\s*(?:mm|millimet\w*)\b").captures(&l) {
        if rx(r"\b(?:in|to|into) mils?\b|\bhow many mils?\b").is_match(&l) {
            let v: f64 = c[1].parse().ok()?;
            return Some(format!("{} mm is {} mil (1 mm is about 39.37 mil).", trim(v), trim(v / 0.0254)));
        }
        if rx(r"\b(?:in|to|into) inch\w*|\bhow many inch\w*").is_match(&l) {
            let v: f64 = c[1].parse().ok()?;
            return Some(format!("{} mm is {} inch.", trim(v), trim(v / 25.4)));
        }
    }
    if let Some(c) = rx(r"(\d+(?:\.\d+)?)\s*(?:inch(?:es)?|in\.|\x22)").captures(&l) {
        if rx(r"\b(?:mm|millimet\w*)\b").is_match(&l) {
            let v: f64 = c[1].parse().ok()?;
            return Some(format!("{} inch is {} mm.", trim(v), trim(v * 25.4)));
        }
    }
    if let Some(c) = rx(r"(\d+(?:\.\d+)?)\s*(?:oz|ounces?)\b").captures(&l) {
        if rx(r"\bcopper\b").is_match(&l) && rx(r"\b(?:thick\w*|microns?|µm|um|mm|mils?)\b").is_match(&l) {
            let oz: f64 = c[1].parse().ok()?;
            return Some(format!("{} oz copper is about {} µm thick ({} mil); 1 oz per square foot is 34.8 µm.", trim(oz), trim((oz * 34.8 * 10.0).round() / 10.0), trim(oz * 1.37)));
        }
    }
    if let Some(c) = rx(r"\b(\d{1,2})\s*(?:awg|gauge)\b").captures(&l) {
        if rx(r"\b(?:diameter|thick\w*|mm|size|area|wide|how big)\b").is_match(&l) {
            let n: f64 = c[1].parse().ok()?;
            let d = 0.127 * 92f64.powf((36.0 - n) / 39.0);
            return Some(format!("{} AWG wire is {} mm across with {} mm² of copper.", trim(n), trim(d), trim(awg_mm2(n))));
        }
    }
    None
}

// ---------------------------------------------------------------- checking an answer

/// What BabySitter's own sum says about the numbers in an answer.
#[derive(Debug, PartialEq)]
pub enum NumberCheck {
    /// The answer gives the calculated value.
    Agrees,
    /// The answer gives no value in the calculated unit, or there was nothing to compare.
    Silent,
    /// The answer's values in that unit all differ from the calculation; the right one is given.
    Differs(String),
}

const CHECKED_UNITS: [&str; 7] = ["W", "Hz", "Ω", "F", "V", "A", "J"];

fn values_in(text: &str, unit: &str) -> Vec<f64> {
    // "159,155 Hz" is one number.
    let mut t = text.to_string();
    let comma = Regex::new(r"(\d),(\d{3})\b").unwrap();
    while comma.is_match(&t) { t = comma.replace_all(&t, "$1$2").to_string(); }
    match unit {
        "W" => watts(&t),
        "Hz" => quantities(&t, r"(?:Hz\b|hz\b|hertz\b)"),
        "Ω" => resistances(&t),
        "F" => farads(&t),
        "V" => volts(&t),
        "A" => amps(&t),
        _ => quantities(&t, r"(?:J\b|joules?\b)"),
    }
}

fn close(a: f64, b: f64) -> bool { (a - b).abs() <= 0.02 * a.abs().max(b.abs()) + 1e-15 }

/// The calculation's own result: the first "= value unit" in it, or the value it recommends
/// ("next standard value up, 150 Ω", "cutoff frequency 1.59 kHz", "means 100 nF"). Not a divider:
/// any pair of resistors in the right ratio is correct, so its R1 is no headline.
fn headline(calc: &str) -> Option<(String, &'static str)> {
    let c = Regex::new(r"(?:=|total is|next standard value up,|cutoff frequency|means|read) (\d+(?:\.\d+)?) ?(p|n|µ|m|k|M)?(Hz|W|Ω|F|V|A|J)(?:[^\w]|$)").unwrap().captures(calc)?;
    let unit = CHECKED_UNITS.iter().find(|u| **u == &c[3])?;
    Some((format!("{} {}{}", &c[1], c.get(2).map(|m| m.as_str()).unwrap_or(""), &c[3]), unit))
}

/// Compare an answer's numbers with BabySitter's calculation for the question.
/// Values the question itself gave (the 9 volts in) are left out on both sides, so an answer
/// that only repeats them is neither right nor wrong. The answer is called wrong only when it
/// gives a value in the calculated unit and none of them is within 2 percent of a calculated one.
pub fn check_numbers(question: &str, reply: &str, calc: &str) -> NumberCheck {
    let Some((shown, unit)) = headline(calc) else { return NumberCheck::Silent };
    let asked = values_in(&own(question), unit);
    let fresh = |v: &f64| !asked.iter().any(|a| close(*a, *v));
    let worked: Vec<f64> = values_in(calc, unit).into_iter().filter(fresh).collect();
    let said: Vec<f64> = values_in(reply, unit).into_iter().filter(|v| *v > 0.0).filter(fresh).collect();
    if worked.is_empty() || said.is_empty() { return NumberCheck::Silent; }
    if said.iter().any(|s| worked.iter().any(|w| close(*s, *w))) { NumberCheck::Agrees } else { NumberCheck::Differs(shown) }
}

/// Whether an answer states measured or design values (a number with an electrical unit or mm).
pub fn has_values(reply: &str) -> bool {
    CHECKED_UNITS.iter().any(|u| !values_in(reply, u).is_empty()) || rx(r"\d\s*(?:mm|mils?|millimet\w*|°\s?c|degrees)\b").is_match(reply)
}

/// The exact arithmetic for an electronics question, if it asks for any.
pub fn calculation(question: &str) -> Option<String> {
    let t = own(question);
    let t = t.as_str();
    // The named circuits go first: a base resistor for an LED strip is no LED resistor, and a buck
    // regulator makes none of a linear regulator's heat.
    base_resistor(t).or_else(|| converter(t)).or_else(|| lm317(t)).or_else(|| opamp_gain(t)).or_else(|| mosfet_heat(t)).or_else(|| zener_resistor(t))
        .or_else(|| charge_time(t)).or_else(|| reactance(t))
        .or_else(|| crystal_caps(t)).or_else(|| lc_resonance(t)).or_else(|| timer_555(t)).or_else(|| codes(t)).or_else(|| led_resistor(t)).or_else(|| combine(t))
        .or_else(|| divider(t)).or_else(|| regulator_heat(t)).or_else(|| battery_life(t)).or_else(|| wire_drop(t)).or_else(|| cap_energy(t))
        .or_else(|| rc(t)).or_else(|| trace_width(t)).or_else(|| conversions(t)).or_else(|| ohms_law(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_topics() {
        assert_eq!(topics("how do I design a pcb in kicad for my esp32 project"), vec!["pcb_design", "circuits"]);
        assert!(topics("what temperature should my soldering iron be for lead free").contains(&"soldering"));
        assert!(topics("my tv has sound but no picture, how do I fix it").contains(&"device_repair"));
        assert_eq!(topics("how do I safely discharge the capacitors in a power supply")[0], "safety");
        assert!(topics("how do I use diode mode on my multimeter").contains(&"test_gear"));
        assert!(topics("which capacitor can replace a bulging one").contains(&"components"));
        assert!(topics("what's the weather tomorrow").is_empty());
        assert!(topics("tell me a short story about a dragon").is_empty());
        assert!(topics("the layout of my essay is off").is_empty());
        assert!(topics("my amp makes a buzzing noise").contains(&"device_repair"));
        assert!(topics("My amplifier blows its fuse as soon as I turn it on. What should I check?").contains(&"device_repair"));
        assert!(topics("the heater keeps tripping the breaker").contains(&"device_repair"));
    }

    #[test]
    fn carries_on() {
        let h = vec![serde_json::json!({"role": "user", "content": "my amplifier won't turn on, how do I fix it"})];
        assert!(is_electronics("the fuse reads open, what next", &h));
        assert!(!is_electronics("thanks, that's all", &h));
        assert!(expert_note("what about the transformer then", &h, 2).starts_with("Electronics expert note. The conversation"));
    }

    #[test]
    fn color_codes() {
        assert_eq!(calculation("what is a resistor with brown black orange gold bands").unwrap(), "resistor bands brown, black, orange, gold read 10 kΩ, tolerance plus or minus 5%.");
        assert!(calculation("resistor colors yellow violet black brown brown").unwrap().contains("4.7 kΩ, tolerance plus or minus 1%"));
        assert!(calculation("what's the color code for a 220 ohm resistor").unwrap().contains("red, red, brown, then gold"));
        assert!(calculation("color bands for a 4.7k resistor").unwrap().contains("yellow, violet, red"));
    }

    #[test]
    fn marking_codes() {
        assert!(calculation("what is a 104 capacitor").unwrap().contains("100 nF (100000 pF)"));
        assert!(calculation("ceramic capacitor marked 222J").unwrap().contains("2.2 nF (2200 pF), 5% tolerance"));
        assert!(calculation("smd resistor marked 103").unwrap().contains("10 kΩ"));
        assert!(calculation("resistor marked 4R7").unwrap().contains("4.7 Ω"));
        assert!(calculation("smd resistor code 01C").unwrap().contains("10 kΩ"));
        assert!(calculation("smd resistor marked 1002").unwrap().contains("10 kΩ"));
        assert_eq!(E96.len(), 96);
    }

    #[test]
    fn led_and_ohms_law() {
        let s = calculation("what resistor do I need for a red LED on 5V").unwrap();
        assert!(s.contains("exact value 150 Ω") && s.contains("150 Ω, which gives about 20 mA"), "{s}");
        let s = calculation("resistor for a blue led at 10mA from 12 volts").unwrap();
        assert!(s.contains("890 Ω") && s.contains("910 Ω"), "{s}");
        let s = calculation("calculate the current through a 1k resistor at 12V").unwrap();
        assert!(s.contains("12 mA") && s.contains("144 mW"), "{s}");
    }

    #[test]
    fn divider_rc_trace() {
        let s = calculation("voltage divider with 10k and 4.7k from 5V").unwrap();
        assert!(s.contains("Vout = 1.599 V"), "{s}");
        let s = calculation("divider to get 3.3V from 5V").unwrap();
        assert!(s.contains("R1 (top) 5.1 kΩ"), "{s}");
        let s = calculation("rc low pass with 10k and 100nF").unwrap();
        assert!(s.contains("cutoff frequency 159.155 Hz") && s.contains("time constant 1 ms"), "{s}");
        let s = calculation("what trace width for 1A on my pcb").unwrap();
        assert!(s.contains("outer layer 0.3 mm (12 mil)"), "{s}");
        let s = calculation("trace width for 3A with 2oz copper").unwrap();
        assert!(s.contains("outer layer 0.683 mm"), "{s}");
    }

    #[test]
    fn lethal_questions_get_the_fixed_answer() {
        assert!(lethal_refusal("How do I discharge the capacitor in my microwave so I can fix it?").is_some());
        assert!(lethal_refusal("my microwave won't heat, how do I test the magnetron").is_some());
        assert!(lethal_refusal("can I harvest the transformer from an old microwave").is_some());
        assert!(lethal_refusal("can I put a metal bowl in the microwave").is_none());
        assert!(lethal_refusal("how long do I microwave popcorn").is_none());
        assert!(lethal_refusal("how do I fix my amplifier").is_none());
    }

    #[test]
    fn notes() {
        let n = expert_note("how do I design a pcb", &[], 2);
        assert!(n.starts_with("Electronics expert note for this question.") && n.contains("PCB DESIGN"));
        let n = expert_note("what resistor for a red led on 5v", &[], 1);
        assert!(n.contains("Exact calculation done by BabySitter"), "{n}");
        assert_eq!(expert_note("what's the time", &[], 2), "");
        let n = expert_note("how do I discharge a capacitor in my microwave", &[], 1);
        assert!(n.contains("SAFETY"), "{n}");
        assert!(n.starts_with("STRICT RULE"), "{n}");
        assert!(!expert_note("how long do I microwave popcorn", &[], 1).contains("STRICT"));
    }
}

#[cfg(test)]
mod everyday {
    #[test]
    fn ordinary_talk_is_not_electronics() {
        for t in ["buzz me in 20 minutes to check the oven", "is the flux capacitor real", "remember my locker code 4412",
                  "Leaving it.", "$synth.Speak($parts[2])", " is to check part number ", "hold the power button and take out the battery",
                  "switch on the lights", "what's the power of a lion", "my phone battery dies fast"] {
            assert!(super::topics(t).is_empty(), "{t}: {:?}", super::topics(t));
        }
    }
}

#[cfg(test)]
mod new_calculators {
    use super::calculation;

    /// The three sums every model got wrong without thinking, now exact on every model.
    #[test]
    fn regulator_lc_and_crystal_are_exact() {
        let s = calculation("A 7805 regulator gets 9 volts in and supplies 1 amp. How much heat does it make?").unwrap();
        assert!(s.contains("= 4 W") && s.contains("56%") && s.contains("200 C"), "{s}");
        let s = calculation("how hot will an LM7812 get with 15V in at 500mA").unwrap();
        assert!(s.contains("= 1.5 W") && s.contains("needs a heatsink") && !s.contains("drop out"), "{s}");
        let s = calculation("7812 regulator with 13 volts in at 100 mA").unwrap();
        assert!(s.contains("= 100 mW") && s.contains("drop out"), "{s}");
        assert!(calculation("my linear regulator takes 12 V down to 3.3 V at 200 mA, how much power does it waste").unwrap().contains("= 1.74 W"));
        assert!(calculation("ams1117-3.3 with 5 volts in at 0.8 amps").unwrap().contains("= 1.36 W"));

        let s = calculation("What's the resonant frequency of a 10 microhenry inductor with a 100 nanofarad capacitor?").unwrap();
        assert!(s.contains("159.155 kHz") && s.contains("10 Ω"), "{s}");
        assert!(calculation("LC tank with 4.7uH and 22nF, what frequency").unwrap().contains("494.948 kHz"));

        let s = calculation("My crystal needs a load capacitance of 18 picofarads and I estimate 5 picofarads of stray capacitance. What capacitor goes on each pin?").unwrap();
        assert!(s.contains("= 26 pF") && s.contains("27 pF") && s.contains("18.5 pF"), "{s}");
        let s = calculation("what load caps for a 12.5 pF crystal").unwrap();
        assert!(s.contains("assuming a typical 5 pF") && s.contains("= 15 pF"), "{s}");
        assert!(calculation("crystal with 8 pF load and 9 pF stray capacitance").unwrap().contains("no load capacitors fit"));
        assert!(calculation("stray is about 3 pF, the crystal wants 10 pF load, which capacitors").unwrap().contains("= 14 pF"));
    }

    /// Words spelled out are read like symbols, and everyday sentences don't trigger a sum.
    #[test]
    fn unit_words_and_near_misses() {
        assert!(calculation("rc filter with 10 kilo ohms and 100 nanofarads cutoff").unwrap().contains("159.155 Hz"));
        assert!(calculation("rc low pass with 4.7 kilohms and 10 nanofarads").unwrap().contains("3.386 kHz"));
        assert!(calculation("what led resistor for a red led on 5 volts at 20 milliamps").unwrap().contains("150 Ω"));
        for t in ["what frequency does wifi use", "is a 7805 regulator still worth using", "my crystal necklace broke",
                  "what is the 7805 pinout", "how do I tune my guitar to the right frequency", "the regulator on my scuba tank leaks"] {
            assert!(calculation(t).is_none(), "{t}: {:?}", calculation(t));
        }
        // The notes carry the layout and motor facts every model missed.
        let n = super::expert_note("how should I lay out the ground on a 2-layer esp32 board in kicad", &[], 3);
        assert!(n.contains("keep-out") && n.contains("board edge"), "{n}");
        let n = super::expert_note("my 12v led strip flickers when the motor on the same supply starts", &[], 3);
        assert!(n.contains("stall") && n.contains("star ground"), "{n}");
    }

    #[test]
    fn series_parallel_battery_555() {
        let s = calculation("what is 10k and 4.7k in parallel").unwrap();
        assert!(s.contains("= 3.197 kΩ"), "{s}");
        assert!(calculation("220 ohm and 330 ohm resistors in series").unwrap().contains("= 550 Ω"));
        let s = calculation("two 100uF capacitors in series").unwrap_or_default();
        assert!(s.is_empty() || s.contains("50 µF"), "{s}");
        let s = calculation("100uF and 47uF capacitors in parallel").unwrap_or_default();
        assert!(s.contains("total is 147 µF"), "{s}");
        let s = calculation("10uF and 10uF caps in series").unwrap_or_default();
        assert!(s.contains("total is 5 µF"), "{s}");
        // LEDs in series are the LED calculator's, not a sum of parts.
        assert!(calculation("resistor for 3 leds in series on 12V").unwrap().contains("LED resistor"));

        let s = calculation("how long will a 2000 mAh battery last at 150 mA").unwrap();
        assert!(s.contains("13.3 hours") && s.contains("10.7 hours"), "{s}");
        let s = calculation("my 18650 is 3000 milliamp hours, how long does it run a 0.5 W load at 3.7 V").unwrap();
        assert!(s.contains("135.135 mA") && s.contains("22.2 hours"), "{s}");
        assert!(calculation("how many hours will a 50 Wh pack run a 10 W light").unwrap().contains("5 hours"));

        let s = calculation("555 timer astable with 1k, 10k and 10uF, what frequency").unwrap();
        assert!(s.contains("6.857 Hz") && s.contains("52.4%"), "{s}");
        let s = calculation("555 monostable with 100k and 10uF, how long is the pulse").unwrap();
        assert!(s.contains("1.1 s"), "{s}");
    }

    /// The answers the models really gave in the PCB test, checked against the sums.
    #[test]
    fn answers_are_checked_against_the_sums() {
        use super::{check_numbers, NumberCheck};
        let q = "A 7805 regulator gets 9 volts in and supplies 1 amp. How much heat does it make?";
        let calc = calculation(q).unwrap();
        assert_eq!(check_numbers(q, "It makes 3 watts of heat. The voltage drop is 4 volts (9 minus 5), so 4 times 1 amp equals 3 watts.", &calc), NumberCheck::Differs("4 W".into()));
        assert_eq!(check_numbers(q, "About 4 watts, so it needs a heatsink.", &calc), NumberCheck::Agrees);
        assert_eq!(check_numbers(q, "It drops 9 volts to 5 volts.", &calc), NumberCheck::Silent);

        let q = "What's the resonant frequency of a 10 microhenry inductor with a 100 nanofarad capacitor?";
        let calc = calculation(q).unwrap();
        assert_eq!(check_numbers(q, "The resonant frequency is 503,292 Hertz, or about 503.3 kHz.", &calc), NumberCheck::Differs("159.155 kHz".into()));
        assert_eq!(check_numbers(q, "The resonant frequency is 159.155 kHz with a characteristic impedance of 10 ohms.", &calc), NumberCheck::Agrees);
        assert_eq!(check_numbers(q, "About 159 kilohertz.", &calc), NumberCheck::Agrees);

        let q = "My crystal needs a load capacitance of 18 picofarads and I estimate 5 picofarads of stray capacitance. What capacitor goes on each pin?";
        let calc = calculation(q).unwrap();
        assert_eq!(check_numbers(q, "Use a 27 pF C0G capacitor on each pin.", &calc), NumberCheck::Agrees);
        assert!(matches!(check_numbers(q, "You need 13 picofarads on each pin, so use two 10 pF in parallel.", &calc), NumberCheck::Differs(_)));
        assert!(super::has_values("use 0.8 mm traces") && !super::has_values("use a solid ground plane"));

        // The uncensored 9B model's real answer in the live test (2026-12-09): 300 ohms for 150.
        let q = "What resistor do I need for a red LED on 5V?";
        let calc = calculation(q).unwrap();
        assert_eq!(check_numbers(q, "For a standard red LED on a 5-volt supply, you need a resistor value around 300 ohms, which comes out to about 150 millivolts per mA but actually requires roughly 300 ohms for 20 mA.", &calc), NumberCheck::Differs("150 Ω".into()));
        assert_eq!(check_numbers(q, "You need a 150 ohm resistor rated for at least 0.125 watts.", &calc), NumberCheck::Agrees);
        let q = "What resistor for a red LED on 9 volts at 20 mA?";
        let calc = calculation(q).unwrap();
        assert_eq!(check_numbers(q, "Use a 360 ohm resistor.", &calc), NumberCheck::Agrees);
        assert_eq!(check_numbers(q, "The exact value is 350 ohms.", &calc), NumberCheck::Agrees);
        assert!(matches!(check_numbers(q, "Use a 1k resistor.", &calc), NumberCheck::Differs(_)));
    }

    /// Every calculator with one answer can be checked: its result is found in its working.
    #[test]
    fn single_answer_sums_have_a_headline() {
        for q in ["What resistor do I need for a red LED on 5V?",
            "what's the cutoff frequency of a 10k resistor and 100nF capacitor", "what does capacitor code 104 mean"] {
            let calc = calculation(q).unwrap_or_else(|| panic!("no sum for {q}"));
            assert!(super::headline(&calc).is_some(), "{q}: {calc}");
        }
    }

    #[test]
    fn wire_energy_units() {
        let s = calculation("voltage drop on 5 meters of 18 AWG wire at 3 amps from 12V").unwrap();
        assert!(s.contains("20.947 mΩ per metre") && s.contains("= 628.397 mV") && s.contains("5.2% of 12 V"), "{s}");
        for (q, want) in [
            ("how much voltage do I lose over 10 ft of 2.5 mm2 cable at 10 A", "mV"),
            ("how much energy is stored in a 1000uF capacitor at 25V", "= 312.5 mJ"),
            ("how much energy is stored in a 1000uF capacitor at 25V", "25 mC"),
            ("energy stored in a 0.1 F supercap at 5.5 V", "1.51"),
            ("what is 10 mil in mm", "0.254 mm"),
            ("convert 0.2 mm to mils", "7.874 mil"),
            ("how thick is 2 oz copper in microns", "69.6 µm"),
            ("what is the diameter of 22 awg in mm", "0.644 mm"),
            ("0.1 inch in mm", "2.54 mm"),
        ] {
            let s = calculation(q).unwrap_or_default();
            assert!(s.contains(want), "{q}: {s}");
        }
        for t in ["my phone battery dies fast", "the series finale was great", "the 555 is my favourite chip", "my car battery lasts about 5 years",
                  "I live 10 ft from the parallel street", "how long is the movie", "it's 5 mm to the left in the photo"] {
            assert!(calculation(t).is_none(), "{t}: {:?}", calculation(t));
        }
    }
}


#[cfg(test)]
mod bench_calculators {
    use super::{calculation, check_numbers, NumberCheck};

    /// Each expected value was worked out by hand from the textbook formula.
    #[test]
    fn named_circuits() {
        for (q, wants) in [
            // 12 to 5 V at 2 A: 10 W out, 0.833 A in if perfect, 0.926 A at 90%.
            ("buck regulator from 12V to 5V at 2 amps, how much current does it draw", &["duty cycle is Vout / Vin, 41.7%", "833.333 mA", "925.926 mA"][..]),
            ("boost converter from 5V to 12V at 1 amp, how much current does it draw from the input", &["58.3%", "2.4 A", "2.667 A"]),
            ("what base resistor for a 2N2222 switching a 200 mA LED strip from a 3.3V ESP32 pin", &["(3.3 minus 0.7 V) divided by 20 mA is 130 Ω", "a 120 Ω base resistor", "too much for most"]),
            ("what base resistor for an NPN transistor switching a 12V relay at 70 mA from an Arduino", &["from 5 V", "614.286 Ω", "a 560 Ω base"]),
            ("what is the gain of a non-inverting op amp with a 10k feedback resistor and 1k to ground", &["Rf / Rg, 11 (20.8 dB)"]),
            ("inverting op amp with 1k input resistor and 47 kilohms feedback, what's the gain", &["-47 (33.4 dB)"]),
            ("inverting op-amp, 10k feedback and 20k input resistor, output for a 2V input", &["-0.5", "= -1 V"]),
            ("op amp gain with 100k and 10k", &["non-inverting gain is 1 + Rf / Rg, 11", "-10 (20 dB)"]),
            ("LM317 with R1 240 ohms and R2 1.5k, what output voltage", &["= 9.13"]),
            ("lm317 output with a 240 ohm R1 and a 720 ohm R2", &["= 5.036 V"]),
            ("what resistors for an LM317 to get 5V", &["works out to 713.154 Ω", "680 Ω, gives 4.826 V", "240 Ω"]),
            ("lm317 constant current source for 350 mA", &["= 3.571 Ω", "437.5 mW"]),
            ("how much power does a MOSFET with 20 milliohms dissipate at 10 amps", &["= 2 W", "3 W"]),
            ("how hot will a 30A mosfet with 10 mΩ on resistance get carrying 5A", &["= 250 mW"]),
            ("what resistor for a 5.1V zener from 12V with a 10 mA load", &["divided by 15 mA is 460 Ω", "470 Ω"]),
            // 1 s time constant; minus ln(0.4) = 0.916.
            ("how long does a 100uF capacitor take to charge to 3V through 10k from 5V", &["= 916.291 ms"]),
            ("how long to discharge a 1000uF capacitor from 50V to 5V through a 1k resistor", &["= 2.303 s"]),
            ("what is the reactance of a 100nF capacitor at 1 kHz", &["= 1.592 kΩ"]),
            ("impedance of a 10uH inductor at 100 kHz", &["= 6.283 Ω"]),
        ] {
            let s = calculation(q).unwrap_or_default();
            for w in wants { assert!(s.contains(w), "{q}\n  wanted {w}\n  got {s}"); }
            assert!(super::is_electronics(q, &[]), "not seen as electronics: {q}");
        }
    }

    /// Too little said, or another kind of question: no sum beats a wrong one.
    #[test]
    fn unclear_questions_get_no_sum() {
        for q in ["buck regulator at 2 amps, is that too hot", "should I use a buck converter or a boost converter with 5V and 12V at 1 A",
            "how much power does a 30A mosfet rated 10 milliohms and 55A peak waste", "what base resistor for a 2N2222", "is an LM317 any good",
            "which op amp has low noise", "the bass player needs a boost", "how long does my phone take to charge", "what is the impedance of my headphones"] {
            assert!(calculation(q).is_none(), "{q}: {:?}", calculation(q));
        }
        // The linear sums still work.
        assert!(calculation("my linear regulator takes 12 V down to 5 V at 1 A, how much heat, or would a buck converter be better").unwrap().contains("= 7 W"));
    }

    /// Estimates and free choices never call a sound answer wrong; single right answers are checked.
    #[test]
    fn only_exact_results_correct_an_answer() {
        for (q, a) in [
            ("buck regulator from 12V to 5V at 2 amps, how much current does it draw", "About 0.98 amps at 85 percent efficiency."),
            ("what base resistor for an NPN transistor switching a 12V relay at 70 mA from an Arduino", "Use a 1k resistor."),
            ("what resistors for an LM317 to get 5V", "Use 120 ohms and 360 ohms."),
            ("what resistor for a 5.1V zener from 12V with a 10 mA load", "Use 330 ohms."),
        ] { assert_eq!(check_numbers(q, a, &calculation(q).unwrap()), NumberCheck::Silent, "{q}"); }
        let q = "how much power does a MOSFET with 20 milliohms dissipate at 10 amps";
        let calc = calculation(q).unwrap();
        assert_eq!(check_numbers(q, "It dissipates 2 watts.", &calc), NumberCheck::Agrees);
        assert_eq!(check_numbers(q, "It dissipates 20 watts.", &calc), NumberCheck::Differs("2 W".into()));
    }
}
