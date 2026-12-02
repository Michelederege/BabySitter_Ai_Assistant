"""Checked repair facts, added to a computer question before the model sees it.

Asked "what's the best way to clean a wet laptop?", the 9B model said to wipe
the keys with a damp cloth (1 Dec 2026). The right answer is to cut the power,
disconnect the battery and clean the board with isopropyl alcohol. The model's
memory for repair work is thin, the same way it was for 764.

This follows the lesson in knowledge.py: broad rules in the standing
instructions made the model invent things, and checked facts added to the
question kept it accurate. So a repair question is matched to a topic here, and
that topic's facts and method travel with the question. The note also lifts
the short-answer rule for that one turn and allows commands in code blocks,
which the window shows and the voice does not read. Nothing here runs a
command.

Only standard practice goes in. To add or change a fact: check it against the
maker's documentation or two good repair sources, write it plainly, and add a
test. A wrong fact here is worse than no fact, because the model repeats it
with confidence.
"""

from __future__ import annotations

import re

_I = re.IGNORECASE

# What the first line of a "yes, go on" request looks like once the window has
# rewritten it (speech.go_on_prompt). A line that starts this way continues the
# repair question before it.
GO_ON_START = "Yes, go on"

_NEG = (
    r"(?:won'?t|will not|doesn'?t|does not|didn'?t|isn'?t|is not|not|stopped|stops|can'?t|cannot|no longer|refuses to|"
    r"fails to|failed to)"
)
_VERB = (
    r"(?:work\w*|turn\w*|boot\w*|charg\w*|start\w*|power\w*|connect\w*|read\w*|display\w*|show\w*|respond\w*|"
    r"detect\w*|recogni[sz]\w*|load\w*|open\w*|spin\w*|eject\w*|output\w*|post|com(?:e|ing) on|wak\w*)"
)
# Words that say something is wrong. "Which laptop should I buy" has none.
_FAULT = re.compile(
    rf"\b(?:{_NEG}\s+(?:\w+\s+)?{_VERB}|broken|broke|fix\w*|repair\w*|replac\w*|dead|died|damaged?|cracked|faulty|"
    r"issues?|problems?|errors?|crash\w*|freez\w*|froze|frozen|overheat\w*|flicker\w*|drift\w*|stuck|troubleshoot\w*|"
    r"diagnos\w*|no (?:picture|signal|power|sound|video|display|image|lights?)|shut(?:s|ting)? (?:off|down)|"
    r"turn(?:s|ing|ed)? (?:itself )?off|restart(?:s|ing)|rebooting|slow|laggy|lagging|stutter\w*|beep\w*|"
    r"blue light|black screen|swollen|bulging|loose|wobbl\w*|keeps? \w+ing|bricked|disconnect\w*|"
    r"drop(?:s|ping)? (?:out|connection)|noise|noisy|buzz\w*|whin\w*|clicking|grinding|rattl\w*)\b",
    _I,
)
_PC = re.compile(
    r"\b(?:pc|computer|desktop|laptop|notebook|macbook|chromebook|motherboard|mobo|mainboard|gpu|graphics card|"
    r"video card|cpu|processor|monitor|gaming rig|tower|workstation|all[- ]in[- ]one)\b",
    _I,
)
_LAPTOP = re.compile(r"\b(?:laptop|notebook|macbook|chromebook|thinkpad|ultrabook)\b", _I)
_CONSOLE = re.compile(
    r"\b(?:ps[345]|playstation|xbox|nintendo switch|switch (?:lite|oled|dock)|steam deck|joy[- ]?cons?|"
    r"dualsense|dualshock|game console|games console|console)\b|\bmy switch\b",
    _I,
)
_GADGET = re.compile(
    r"\b(?:phone|iphone|ipad|tablet|keyboard|controller|electronics|device|headphones|earbuds|camera|kindle|"
    r"smartwatch|watch|router|mouse)\b",
    _I,
)
_WET = re.compile(
    r"\b(?:spill\w*|spilt|wet|water[- ]?damaged?|liquid|soaked|soaking|submerged|drenched|"
    r"(?:got|get|getting) (?:some )?water (?:in|on|inside)|water (?:in|on|inside|into|all over) (?:my|the|a|it)|"
    r"(?:coffee|soda|juice|beer|tea|wine|milk|coke|drink|water|soup) (?:on|in|into|onto|over|all over) (?:my|the|a|it)|"
    r"(?:dropped|fell|fallen) .{0,30}\b(?:water|toilet|pool|sink|bath|bathtub|lake|sea|puddle)|"
    r"rained on|in the rain)\b",
    _I,
)

_NO_POST_STRONG = re.compile(
    r"\b(?:(?:won'?t|will not|doesn'?t|does not|not|can'?t|fails to) (?:boot|post)\b|no post\b(?! (?:on|in|to|about))|"
    r"beep codes?|q[- ]?codes?|debug leds?|ez debug|(?:dram|vga|cpu|boot) (?:led|light)|clear(?:ing)? (?:the )?cmos|"
    r"cmos (?:battery|reset|clear)|reset(?:ting)? (?:the )?(?:bios|cmos)|boot ?loops?|bios flashback|"
    r"memory training|post screen|stuck (?:on|at) (?:the )?(?:bios|post|motherboard logo|boot screen))",
    _I,
)
_NO_POST_WEAK = re.compile(
    rf"\b(?:{_NEG} (?:turn(?:ing)? on|power(?:ing)? (?:on|up)|start(?:ing)?(?: up)?|com(?:e|ing) on)|no display|no signal|"
    r"black screen|blank screen|no power|no picture|no lights?|beeps?|beeping|dead|"
    r"nothing on (?:the )?(?:screen|monitor|display)|screen (?:is|stays|goes|went|turns|turned) (?:black|blank)|"
    r"fans? (?:spin|spins|spinning|come on|comes on|turn on|turns on) but)\b",
    _I,
)

_BOARD_STRONG = re.compile(
    r"\b(?:diode mode|multimeters?|short(?:ed)? to ground|dead short|mosfets?|vrm|solder\w*|desolder\w*|resolder\w*|"
    r"reball\w*|bga|boardviews?|micro[- ]?solder\w*|board[- ]level|pcbs?|logic board|freeze spray|thermal camera|"
    r"inject(?:ing)? voltage|voltage injection|tvs diodes?|smd|hot[- ]air (?:station|gun|rework)|rework station|"
    r"bench (?:power )?supply|discharg\w+ (?:a |the |those |these )?(?:\w+ )?capacitors?|"
    r"(?:swollen|bulging|blown|leaking|bad|burnt|shorted) capacitors?|circuit board)\b",
    _I,
)
_BOARD_WEAK = re.compile(
    r"\b(?:capacitors?|fuses?|flux|schematics?|continuity|esd|anti[- ]?static|static electricity|traces?|"
    r"short circuits?|shorted|reflow\w*|hot air|voltage drop|resistors?|inductors?|coils?|ic chip|burnt|burned)\b",
    _I,
)
_BOARD_CONTEXT = re.compile(
    r"\b(?:board|motherboard|mobo|repair\w*|fix\w*|replac\w*|laptop|console|gpu|graphics card|charger|psu|"
    r"power supply|ps[345]|xbox|phone|macbook|component|chip|rail)\b",
    _I,
)

_CONSOLE_STRONG = re.compile(
    r"\b(?:stick drift|joy[- ]?con drift|hdmi port|usb[- ]?c (?:pd|power delivery)|power delivery|dc jack|charging port|"
    r"charge port|swollen battery|bulging battery|battery report|blue light of death|red ring)\b",
    _I,
)

_WINDOWS_STRONG = re.compile(
    r"\b(?:blue ?screens?|bsod|stop codes?|event viewer|reliability monitor|sfc|scannow|dism|chkdsk|check disk|"
    r"safe mode|startup repair|system restore|driver roll ?back|roll(?:ing)? back (?:a |the |my )?(?:\w+ )?drivers?|"
    r"malware|ransomware|spyware|adware|trojan|bootrec|bcdboot|minidump|irql|whea|dpc watchdog|video tdr|"
    r"critical process died|inaccessible boot device|kernel[- ]power|kernel security check|page fault in nonpaged|"
    r"memory management error|reset this pc|in[- ]place upgrade|repair install|task manager|"
    r"windows (?:update )?(?:error|won'?t|will not|doesn'?t|crash\w*|freez\w*|is slow|keeps|repair|reinstall\w*|"
    r"recovery|corrupt\w*|stuck)|(?:reinstall\w*|repair\w*|reset\w*) windows)\b|\b0x[0-9a-f]{4,8}\b|"
    r"\b[A-Z]{3,}(?:_[A-Z0-9]+){1,}\b",
    _I,
)
_STOP_CODE = re.compile(r"\b[A-Z]{3,}(?:_[A-Z0-9]+){1,}\b")
_WINDOWS_WEAK = re.compile(
    r"\b(?:virus(?:es)?|infected|drivers?|slow|sluggish|laggy|lagging|freez\w*|froze|frozen|crash\w*|hang(?:s|ing)?|"
    r"restart(?:s|ing) (?:itself|randomly|by itself|on its own)|won'?t (?:shut ?down|update|wake)|"
    r"update (?:failed|fails|stuck|broke))\b",
    _I,
)
_WINDOWS_CONTEXT = re.compile(r"\b(?:windows|pc|computer|desktop|laptop|notebook)\b", _I)

_STORAGE_STRONG = re.compile(
    r"\b(?:crystal ?disk ?info|bad sectors?|reallocated sectors?|memtest\w*|memory diagnostic|xmp|docp|"
    r"s\.m\.a\.r\.t\.?|smart (?:data|status|test|errors?|values?|attributes?|warning)|"
    r"(?:ssd|hdd|nvme|hard ?drive|hard ?disk|m\.2|drive|disk) (?:is |are |might be |may be |health|fail\w*|dying|"
    r"dead|click\w*|test|check|not (?:detected|showing|recognized|recognised|found))|"
    r"(?:failing|dying|clicking|dead|bad|corrupt\w*) (?:ssd|hdd|nvme|hard ?drive|hard ?disk|drive|disk)|"
    r"(?:bad|faulty|failing|dead|test\w*|check\w*|unstable) (?:my |the )?(?:ram|memory stick|dimm|memory)|"
    r"(?:ram|dimm|memory stick) (?:is |are |might be |test\w*|check\w*|error\w*|fail\w*|fault\w*|bad|unstable|"
    r"stick|slot))\b",
    _I,
)
_EXPO = re.compile(r"\bexpo\b.{0,60}\b(?:ram|ddr\d?|bios|memory|profile|amd|ryzen)\b|"
                   r"\b(?:ram|ddr\d?|bios|memory|profile|amd|ryzen)\b.{0,60}\bexpo\b", _I)

_HEAT_STRONG = re.compile(
    r"\b(?:thermal paste|thermal compound|re-?past\w*|thermal throttl\w*|thermal pads?|(?:cpu|gpu) temp\w*|"
    r"heat ?sinks?|liquid metal|fan curve|aio|cpu cooler)\b",
    _I,
)
_HEAT_WEAK = re.compile(
    r"\b(?:overheat\w*|too hot|running hot|runs hot|gets (?:really |very |so )?hot|temps?|temperatures?|"
    r"fans? (?:\w+ ){0,2}(?:loud|noisy|always|constantly|spinning|maxed)|loud fans?|thermal)\b",
    _I,
)

_PSU = re.compile(
    r"\b(?:power suppl(?:y|ies)|psu|paper ?clip test|12vhpwr|12v[- ]2x6|modular cables?|80 ?plus|"
    r"(?:12|5|3\.3) ?v(?:olt)? rails?|pcie (?:power )?cables?|"
    r"watt(?:s|age)? .{0,40}\b(?:pc|gpu|graphics card|build|rtx|radeon|ryzen)|"
    r"(?:pc|gpu|graphics card|build|rtx|radeon) .{0,40}\bwatt(?:s|age)?)\b",
    _I,
)

_LINUX_STRONG = re.compile(
    r"\b(?:apt(?:-get)? (?:install|update|upgrade|remove|purge)|dnf|zypper|flatpaks?|flathub|appimages?|ppas?|sudo|"
    r"os-release|sha256sum|sha ?256|checksums?|from source|pacman -\w+|deb (?:file|package)|rpm (?:file|package)|"
    r"rpm fusion|aur|pkgbuild|dpkg|snap (?:install|package|store)|snapd)\b|\.(?:deb|rpm|appimage)\b",
    _I,
)
_LINUX_NAME = re.compile(
    r"\b(?:linux|ubuntu|debian|fedora|arch|mint|pop!?[_ ]?os|manjaro|endeavouros|opensuse|suse|kali|rhel|"
    r"rocky linux|almalinux|zorin|wsl|steamos|raspberry pi os|raspbian|pacman|apt|snap)\b",
    _I,
)
_LINUX_TASK = re.compile(
    r"\b(?:install\w*|uninstall\w*|remov\w*|updat\w*|upgrad\w*|packages?|drivers?|software|programs?|apps?|"
    r"set ?up|download\w*|commands?|terminal|repos?|repositor\w*|dependenc\w*|errors?|broken|fix\w*|compil\w*|build)\b",
    _I,
)

LIQUID = (
    "Liquid damage. Do not turn it on and do not charge it. Unplug the charger at once, hold the power button until "
    "it is fully off, and disconnect the battery as soon as possible: take it out if it comes out, and on a sealed "
    "laptop open the bottom cover and unplug the battery connector. Power on a wet board is what does the damage: "
    "it shorts and burns parts, and corrosion starts within hours. Tip the device so the liquid runs away from the "
    "board, a laptop open and face down like a tent. Wiping the outside with a cloth does not fix a spill, because "
    "the liquid that matters is inside. Rice does not work: it does not pull liquid out and it delays the real fix. "
    "A hair dryer or an oven can warp parts and push liquid further in. The real fix: open it, disconnect the "
    "battery, and clean residue and corrosion off the board with isopropyl alcohol of 90% or higher, 99% is best, "
    "and a soft brush, including under connectors and metal shields. Plain water can dry out, but coffee, soda, "
    "juice, beer and salt water leave a conductive, corrosive residue that must be cleaned off. Let it dry "
    "completely before the battery goes back, and wait at least 24 to 48 hours if it could not be opened. If it "
    "works afterwards, back up the data straight away, because corrosion can cause a failure weeks later. A laptop "
    "keyboard that took the spill often has to be replaced. A battery that is swollen, hot or was soaked is a fire "
    "risk: do not charge it, and take it to a battery recycling point. A repair shop that does board cleaning, "
    "ideally with an ultrasonic cleaner, is the right place if he does not want to open it."
)

NO_POST = (
    "No POST, no power or no display. Sort it first: no power at all, with no fans or lights; power but no picture; "
    "turning on and off in a loop; or a picture but Windows does not load. No power at all: check the wall socket "
    "and cable, the switch on the back of the power supply, the 24-pin motherboard plug and the 4 or 8 pin CPU "
    "power plug, then rule out the case button by briefly touching the two power-switch pins on the front-panel "
    "header with a screwdriver tip. Power but no picture: check the monitor's input and cable, plug the monitor "
    "into the graphics card and not the motherboard, reseat the RAM and try one stick in the slot the manual names "
    "(usually A2, the second slot from the CPU), reseat the graphics card and its power cables, then clear CMOS: "
    "power off and unplugged, short the two CLR_CMOS pins for a few seconds or use the rear button, or take the "
    "coin cell out for a few minutes. Read the board's own clues. Debug LEDs marked CPU, DRAM, VGA and BOOT show the "
    "stage it stopped at. A two-digit Q-code display and beep codes mean different things on different boards and "
    "BIOS makers, so look them up in that motherboard's manual and never guess a code's meaning. On a new DDR5 "
    "build, the first boot can sit on a black screen for a few minutes while it trains the memory, which is normal. "
    "A new CPU on an older board may need a BIOS update first, and many boards have a BIOS Flashback button that "
    "works without a CPU. Minimum configuration test: the board on its cardboard box outside the case with only the "
    "CPU, cooler, one RAM stick, graphics and the power supply, then add parts back one at a time. A standoff in the "
    "wrong place under the board can short it. Bent pins in the CPU socket, or on an AM4 CPU, cause no POST and "
    "memory errors. Swapping in a known-good part proves a fault, and guessing does not. A laptop with no power: try "
    "a known-good charger, then unplug it, disconnect the battery, hold the power button for 30 seconds, and try on "
    "the charger alone."
)

BOARD = (
    "Board-level repair. Safety first. Unplug the device and disconnect the battery before measuring resistance or "
    "using diode mode. Never open a computer power supply or a CRT. Capacitors on the mains side of power supplies, "
    "TVs and monitors can hold a dangerous charge after unplugging: measure them, and discharge them through a "
    "resistor, never with a screwdriver. Use an ESD wrist strap or touch grounded metal first. Never puncture, bend "
    "or heat a lithium battery. Method: look before measuring. Under good light and magnification, look for burnt, "
    "cracked or missing parts, corrosion, swollen capacitors and damaged connectors. Then measure with the power "
    "off. In diode mode with the red probe on ground and the black probe on the test point, a healthy power rail "
    "usually reads about 0.2 to 0.7, a reading near 0 is a short to ground, and OL is open. CPU and GPU core rails "
    "normally read very low, a few ohms or less, and that is not a fault. Compare with a known-good board, or a "
    "schematic and boardview, when there is one. To find a short, inject voltage into the shorted rail from a "
    "current-limited bench supply, set at or below that rail's normal voltage and starting around 1 volt, then find "
    "the part that warms up with a thermal camera, or with isopropyl alcohol or freeze spray, which clears first "
    "over the hot part. Never inject more than the rail's own voltage, because that kills the chips on it. Usual "
    "culprits: ceramic capacitors, which fail short; MOSFETs, where a shorted high-side MOSFET puts the input "
    "voltage onto the CPU rail; and fuses, which should read near 0 ohms, and a blown fuse usually means something "
    "after it shorted, so find that first. With the power on, check rails in order: the input voltage, the "
    "always-on 3.3 and 5 volt rails, the enable signals, then the rest, and the first missing rail is where to "
    "look. Soldering: use flux on every joint. Leaded 63/37 solder melts at 183 C and lead-free at about 217 to "
    "227 C. Set the iron to about 320 to 370 C, hotter for large ground planes, and hot air to about 350 to 400 C "
    "with moderate airflow, shielding plastic connectors and small parts nearby. Mixing in leaded solder makes a "
    "lead-free joint easier to remove. Clean flux off with isopropyl alcohol. BGA chips such as GPUs and console "
    "processors: reflowing or baking a board is a short-lived fix at best, and a real reball or replacement needs a "
    "rework station, stencils and practice. Multimeter: voltage is measured across the part with power on; "
    "resistance, continuity and diode mode only with power off; never put the probes across a power source in "
    "current mode, and move the red lead out of the amps socket afterwards."
)

LAPTOP_CONSOLE = (
    "Laptops and consoles. Disconnect the battery before touching anything inside. Laptop will not charge: test "
    "with a known-good charger of the right wattage, and look in the charge port for bent or burnt pins. A USB-C "
    "laptop needs a charger and a cable that both support USB Power Delivery at enough watts; a USB-C power meter "
    "shows what was agreed, and one stuck at 5 volts did not negotiate, which points at the cable, the port or its "
    "controller chip. On barrel-plug laptops the DC jack or its small cable is a common, cheap failure. Battery: "
    "the Windows command `powercfg /batteryreport` writes a report that compares design capacity with full charge "
    "capacity. A swollen battery, seen as a lifting trackpad or case, must be replaced and never pressed, punctured "
    "or charged. Screen: shine a torch at a dark screen, and a faint picture means the backlight failed; an external "
    "monitor separates a screen fault from a graphics fault; lines or flicker that change as the lid moves point at "
    "the display cable. Keyboard: one dead key can be dirt, while a dead row or group of keys is the ribbon cable "
    "or the keyboard itself, and many laptop keyboards are riveted into the top case. Hinges: a stiff or cracked "
    "hinge breaks its plastic mounts and can crush the display cable, so fix it early. Consoles: try another HDMI "
    "cable, TV input and wall socket before opening anything, and opening it can end the warranty. PS5: no picture "
    "with bent pins in the socket is a damaged HDMI port, the best-known PS5 fault, and replacing it takes hot air "
    "and soldering practice; the PS5 uses liquid metal on its processor, which conducts electricity, so do not take "
    "the heatsink off without a full guide. PS4: a blue light that never turns white has several causes, among them "
    "the HDMI port or its chip, the power supply, and the hard drive; safe mode is reached by holding the power "
    "button until the second beep. Xbox One and Series: no picture is often the HDMI port or the HDMI retimer chip "
    "behind it. Nintendo Switch: stick drift is a worn joystick and the fix is a new stick; not charging is often "
    "the USB-C port or the M92T36 charging chip; a completely flat Switch can need 15 to 30 minutes on the official "
    "charger before it shows anything. Overheating and loud fans on any of them: clean the dust out first, then "
    "replace the thermal paste."
)

WINDOWS = (
    "Windows faults. Back up important files before any repair. Get evidence first. Reliability Monitor, opened "
    "with `perfmon /rel`, shows crashes day by day. Event Viewer, `eventvwr.msc`, under Windows Logs then System, "
    "shows errors: Kernel-Power 41 means the PC lost power or froze without shutting down, and WHEA-Logger entries "
    "mean hardware errors. For a blue screen, write down the stop code and any file name on it. "
    "MEMORY_MANAGEMENT and PAGE_FAULT_IN_NONPAGED_AREA point at RAM or a driver. IRQL_NOT_LESS_OR_EQUAL and "
    "SYSTEM_SERVICE_EXCEPTION are usually drivers. DPC_WATCHDOG_VIOLATION is often a storage driver or SSD firmware. "
    "VIDEO_TDR_FAILURE is the graphics driver or card. WHEA_UNCORRECTABLE_ERROR is hardware: the CPU, an overclock, "
    "voltage or heat. CRITICAL_PROCESS_DIED and INACCESSIBLE_BOOT_DEVICE point at system files or the drive. Crash "
    "dumps are in C:\\Windows\\Minidump. System file repair, in an administrator terminal and in this order: "
    "`DISM /Online /Cleanup-Image /RestoreHealth`, then `sfc /scannow`, then restart. Disk check: `chkdsk C: /f` "
    "fixes file system errors at the next restart; `chkdsk C: /r` also scans for bad sectors and takes hours, and "
    "on a drive that may be failing, copy the data off first. Drivers: in Device Manager, a device's Properties, "
    "Driver tab, has Roll Back Driver; for graphics, install the current driver from NVIDIA, AMD or Intel. A bad "
    "update: Settings, Windows Update, Update history, Uninstall updates. Safe mode: hold Shift and click Restart, "
    "then Troubleshoot, Advanced options, Startup Settings, Restart, and press 4, or 5 for networking. If Windows "
    "will not start, three interrupted boots in a row open the same recovery menu, which also has Startup Repair, "
    "System Restore and Uninstall Updates. Slow PC: Task Manager, Ctrl+Shift+Esc, shows whether CPU, memory, disk "
    "or GPU is full and which program is doing it; then check the Startup apps tab, free disk space, drive health, "
    "temperatures and malware. Windows on a hard disk is slow whatever is done, and an SSD is the fix. Malware: run "
    "a full scan in Windows Security, then the Microsoft Defender Offline scan under Virus & threat protection, "
    "Scan options, which restarts and scans before Windows loads; remove browser extensions and startup items he "
    "does not recognise; after an infection, change passwords from a clean device. Registry cleaners and driver "
    "updater programs cause faults and do not fix them. Last resorts, in order: System Restore, a repair install "
    "that keeps files and apps (run Windows setup from inside Windows), then Reset this PC."
)

STORAGE_RAM = (
    "Storage and memory. Drive health is read from SMART data with CrystalDiskInfo, which is free, or in PowerShell "
    "with `Get-PhysicalDisk | Select-Object FriendlyName, MediaType, HealthStatus`. On a hard disk the attributes "
    "that matter are Reallocated Sectors, Current Pending Sectors and Uncorrectable Sectors: a count above zero "
    "that keeps growing means replace the drive. On an SSD they are percentage used or life remaining, available "
    "spare, and media errors. Hard disk failure signs: clicking or grinding, very slow file access, corrupted or "
    "vanishing files, long freezes. SSD failure signs: it disappears from the BIOS, turns read-only, or freezes the "
    "PC; SSDs often fail with no warning, so a Good status is not a promise. With a failing drive, stop using it "
    "and copy the important data off first, most important first, before any chkdsk, scan or repair. A clicking "
    "drive with data that matters goes to a recovery lab; opening it or putting it in a freezer destroys it. Do not "
    "defragment an SSD. Bad RAM causes random blue screens, corrupted files, failed installs and crashes in "
    "different programs. Test it with Windows Memory Diagnostic, `mdsched.exe`, which runs at the next restart and "
    "is a quick check, or with MemTest86 or MemTest86+ started from a USB stick, which is the thorough test: let it "
    "finish at least one full pass, and several hours or overnight is better. Any error at all is a fail. Then test "
    "one stick at a time, and in another slot, to tell a bad stick from a bad slot. XMP on Intel and EXPO on AMD "
    "are memory overclocking profiles and a common cause of crashes: turn the profile off in the BIOS and test "
    "again. If the errors stop, the RAM is fine at standard speed and that profile was not stable on that board; a "
    "BIOS update or a slightly lower speed often fixes it. Four sticks at high DDR5 speeds, and mixed kits, are "
    "often unstable."
)

OVERHEAT = (
    "Overheating. Measure before fixing: HWiNFO or HWMonitor show CPU and GPU temperatures, at idle and under load. "
    "A rough guide: 30 to 50 C at idle and 60 to 85 C under load are normal for a desktop. Modern desktop CPUs are "
    "built to run up to their limit under heavy load and then slow down, 95 C on Ryzen 7000 and later and 100 C on "
    "recent Intel, so reaching it in a heavy job is not by itself a fault, but reaching it at idle or light load "
    "is. Gaming laptops commonly sit at 85 to 95 C under load. Graphics cards at 65 to 85 C under load are normal. "
    "Signs of trouble: sudden shutdowns under load, fans at full speed all the time, and stutter that starts a few "
    "minutes into a game, which is thermal throttling. Causes, cheapest first: blocked vents, or a laptop on a bed "
    "or sofa; dust in the fans, filters and heatsink fins, blown out with compressed air while holding the fan "
    "still; a dead or unplugged fan or pump; a cooler that is not seated flat, or still has the plastic film on its "
    "base; dried thermal paste on a machine several years old; a case with poor airflow, which wants intake at the "
    "front and exhaust at the back and top. Repasting: clean the old paste off with isopropyl alcohol and a "
    "lint-free cloth, put a pea-sized dot in the middle, and tighten the cooler evenly in a cross pattern. Thermal "
    "pads on laptops and graphics cards must be replaced with the same thickness. Liquid metal conducts electricity "
    "and attacks aluminium, so it is not for a first repaste. A liquid cooler with a dead pump shows a very hot CPU "
    "while the radiator stays cool."
)

PSU = (
    "Power supplies. Never open a power supply: its capacitors can hold a dangerous charge after it is unplugged, "
    "and nothing inside is worth the risk. Replace it. Never mix modular cables between power supply brands or "
    "models, even when the plug fits: the wiring at the power supply end differs, and the wrong cable destroys "
    "drives and boards. Signs of a failing supply: no power at all, shutting off or restarting under load, clicking "
    "and not starting, a burning smell, and random restarts with Kernel-Power 41 in Event Viewer. First checks: "
    "the wall socket and cable, the rear switch, and every plug pushed home at both ends. The paperclip test: with "
    "the supply disconnected from the motherboard, bridge PS_ON, pin 16 on the 24-pin plug and green on older "
    "supplies, to any ground pin, then switch on. The fan spinning shows only that it turns on, not that it holds "
    "its voltages under load, and on some supplies the fan stays still at low load. A proper check is a multimeter "
    "on the rails, a PSU tester, or swapping in a known-good supply. ATX allows plus or minus 5%: 12 V should be "
    "11.4 to 12.6, 5 V 4.75 to 5.25, and 3.3 V 3.14 to 3.47. Software voltage readings are often wrong, so trust "
    "a multimeter. Wattage: follow the graphics card maker's recommended supply, or add the graphics card and CPU "
    "peak power plus about 100 watts for the rest and leave 20 to 30% spare. High-end graphics cards draw short "
    "spikes well above their rating. A 12VHPWR or 12V-2x6 plug must be pushed fully in and not bent sharply near "
    "the plug, because a partly seated plug can melt. A high-power card should get a separate PCIe cable for each "
    "socket, not one cable with two plugs. 80 Plus is an efficiency rating, not a quality rating."
)

LINUX = (
    "Linux software installation. Find the distribution first, because the package manager depends on it: "
    "`cat /etc/os-release`. Debian, Ubuntu, Mint and Pop!_OS use apt: `sudo apt update` then "
    "`sudo apt install NAME`; remove with `sudo apt remove NAME`; update everything with "
    "`sudo apt update && sudo apt upgrade`; search with `apt search WORD`. Many popular apps are not in "
    "Ubuntu's own repositories, so apt with their name fails: Discord (the .deb from discord.com, Flathub, or "
    "`sudo snap install discord`), Chrome (Google's .deb), Spotify and VS Code (Snap, Flathub or the maker's "
    "repository). Check first with `apt policy NAME`. Fedora and the RHEL family use dnf: "
    "`sudo dnf install NAME` and `sudo dnf upgrade`. Arch, Manjaro and EndeavourOS use pacman: "
    "`sudo pacman -S NAME`, and `sudo pacman -Syu` for a full upgrade; never run `pacman -Sy NAME` without the u, "
    "because partial upgrades break Arch. openSUSE uses zypper: `sudo zypper install NAME`, and Tumbleweed upgrades "
    "with `sudo zypper dup`. Where to get software, best first: the distribution's own repository; then Flatpak "
    "from Flathub, `flatpak install flathub APP_ID`, which works on any distribution, or Snap on Ubuntu, "
    "`sudo snap install NAME`; then the software maker's official repository or package; then an AppImage, which is "
    "one file, `chmod +x FILE.AppImage` then run it, and it does not update itself; building from source is last. "
    "A downloaded .deb: `sudo apt install ./FILE.deb`, where the ./ matters and apt brings in the dependencies. "
    "A downloaded .rpm: `sudo dnf install ./FILE.rpm`. Do not install a package built for a different distribution "
    "or release. PPAs on Ubuntu and other third-party repositories run with full root trust and can replace system "
    "packages: add only ones he trusts, and they are a common cause of failed release upgrades. The AUR on Arch is "
    "user-submitted, so read the PKGBUILD before building. Building from source: install the build tools, "
    "`sudo apt install build-essential` on Debian and Ubuntu, read the project's README or INSTALL file, then "
    "follow its steps, commonly `./configure`, `make`, `sudo make install`, or cmake or meson; the result goes in "
    "/usr/local and the package manager does not track or update it. NVIDIA drivers: use the distribution's "
    "packages, not the .run installer from NVIDIA's site. Ubuntu: `sudo ubuntu-drivers install`. Fedora: enable RPM "
    "Fusion, then `sudo dnf install akmod-nvidia`, and wait a few minutes for the module to build before "
    "restarting. Arch: the nvidia packages from the official repositories, as the Arch wiki describes for that "
    "card. With Secure Boot on, the driver module has to be signed, which means enrolling a key at the next "
    "restart, or it will not load. Verify a downloaded ISO or installer with `sha256sum FILE` and compare the "
    "result with the checksum on the project's official site. Never run `curl ... | sudo bash` from a site he does "
    "not trust: download the script, read it, then run it. Common failures: `sudo apt --fix-broken install` "
    "repairs broken dependencies; 'could not get lock' means another package tool is running, so wait for it and "
    "do not delete the lock file; 'command not found' after an install usually clears in a new terminal."
)

NETWORK = (
    "Wi-Fi and network drops. First find out whether it is this PC or the network: if phones and other devices "
    "drop at the same time, it is the router or the internet connection, so restart the modem and router (unplug "
    "for 30 seconds) and, if it keeps happening, call the internet provider. If only this PC drops: forget the "
    "network and join it again; move closer or try the other band (2.4 GHz reaches further, 5 GHz is faster but "
    "shorter range); update the Wi-Fi adapter driver from the laptop maker or the chip maker (Intel, Realtek, "
    "MediaTek), or roll it back if the drops began after an update. In Device Manager, open the Wi-Fi adapter, "
    "Power Management tab, and untick 'Allow the computer to turn off this device to save power'. Windows can "
    "reset its network settings: Settings, Network and internet, Advanced network settings, Network reset; or in "
    "an administrator terminal `netsh winsock reset` and `ipconfig /flushdns`, then restart. A desktop's Wi-Fi card "
    "needs its antennas screwed on. Event Viewer, under Applications and Services Logs, Microsoft, Windows, "
    "WLAN-AutoConfig, records each disconnect. If a cable to the router is stable while Wi-Fi drops, the fault is "
    "the wireless side: the adapter, its driver, or interference. Bluetooth devices on 2.4 GHz and a USB 3 port "
    "or hub right next to the adapter can interfere."
)

SMOKE = (
    "Smoke, sparks or a burning smell. Safety first: switch it off at the wall and unplug it now, and do not turn "
    "it back on to test it. For a laptop, phone or console, unplug the charger too. A lithium battery that is "
    "swelling, hissing, very hot or smoking can catch fire: do not charge it or press on it, move it away from "
    "anything that burns if that is safe, and if it flames, get people away and call the emergency number. Once it "
    "is cold and unplugged, look for the source: a melted or browned connector (a graphics card's 12VHPWR or "
    "12V-2x6 plug is a known one), scorched or bulging parts on the board, a charger or cable that is discoloured. "
    "A power supply that smelled burnt is replaced, never opened. Parts that burned are replaced, and the board "
    "around them is checked for a short before power goes back on."
)

GENERAL = (
    "General method for a computer fault. Ask what changed just before it started: an update, a new part, a "
    "spill, a move, a power cut. Back up important data before trying fixes. Find out whether it is hardware or "
    "software: a fault that also shows in the BIOS, in safe mode, or from a bootable USB stick is hardware; one "
    "that disappears there is software or a driver. Check the cheap things first: cables, power, a restart, "
    "another port, another cable. Change one thing at a time and test after each change. Swapping in a known-good "
    "part proves a fault, and guessing does not. Write down exact error messages and codes."
)

TOPICS = {
    "liquid": LIQUID,
    "board": BOARD,
    "no_post": NO_POST,
    "psu": PSU,
    "storage_ram": STORAGE_RAM,
    "overheat": OVERHEAT,
    "windows": WINDOWS,
    "laptop_console": LAPTOP_CONSOLE,
    "linux": LINUX,
    "general": GENERAL,
    "smoke": SMOKE,
    "network": NETWORK,
}

# The most urgent topic first. A wet laptop that won't turn on is a liquid
# question before it is a no-power question.
_ORDER = ("smoke", "liquid", "board", "no_post", "psu", "storage_ram", "overheat", "windows", "network", "laptop_console", "linux")

PREAMBLE = (
    "Technician note for this question. It is a computer repair question, so the short-answer rule is lifted for "
    "this reply: give a detailed answer. Say the single most important thing first in one plain sentence, then the "
    "steps in order, the likeliest cause and the cheapest check first, and say what each result means. Commands are "
    "allowed in this reply: put each one in a code block, which the screen shows and the voice skips, and say in "
    "words what it does. Give a command only when it is a real step of this fix; never add one just to have a "
    "command, and a hardware fault may need none. Never guess a package name: say where the app comes from. You have not run, measured or checked anything on this PC, so never say you did. Give any "
    "safety warning before the step it belongs to. Use the checked facts below and do not contradict them. If the "
    "question needs a detail that is not in them and you are not sure of it, say you are not sure. Do not read this "
    "note out. Checked facts: "
)

FOLLOW_UP = (
    "Technician note. The conversation is about a computer repair, and this line may continue it. If it does, "
    "answer in detail with new information, steps in order, commands in code blocks for the screen, and never "
    "claim to have run anything. If the line is about something else, ignore this note. Do not read this note "
    "out. Checked facts for the repair: "
)

_CARRY = re.compile(
    r"\b(?:it|that|this|those|these|steps?|next|then|still|same|again|also|instead|another|else|tried|more|"
    r"didn'?t|doesn'?t|won'?t|what if|what about|how do i|why|and|now what|okay so|after that)\b",
    _I,
)
_DONE = re.compile(r"\b(?:thanks?|thank you|never ?mind|that'?s all|that'?s it|i'?m good|all set|bye|goodbye)\b", _I)
_CARRY_WORDS = 14


def topics(question: str) -> list[str]:
    """The repair topics a question is about, most urgent first. Empty for ordinary talk."""
    from babysitter.knowledge import own_words

    text = own_words(question)
    if not text:
        return []
    pc = bool(_PC.search(text))
    laptop = bool(_LAPTOP.search(text))
    console = bool(_CONSOLE.search(text))
    fault = bool(_FAULT.search(text))
    found: set[str] = set()
    if _WET.search(text) and (pc or laptop or console or _GADGET.search(text)):
        found.add("liquid")
    if _BOARD_STRONG.search(text) or (_BOARD_WEAK.search(text) and _BOARD_CONTEXT.search(text)):
        found.add("board")
    if _SHORT_HUNT.search(text) or (_SHORT.search(text) and (pc or laptop or console or _BOARD_CONTEXT.search(text))):
        found.add("board")
    if _SMOKE.search(text) and (pc or laptop or console or _SMOKE_SOURCE.search(text) or _GADGET.search(text)):
        found.add("smoke")
    if _NO_POST_STRONG.search(text) or (_NO_POST_WEAK.search(text) and (pc or laptop)):
        found.add("no_post")
    if _PSU.search(text):
        found.add("psu")
    if _STORAGE_STRONG.search(text) or _EXPO.search(text):
        found.add("storage_ram")
    if _HEAT_STRONG.search(text) or (_HEAT_WEAK.search(text) and (pc or laptop or console)):
        found.add("overheat")
    if _windows_strong(text) or (_WINDOWS_WEAK.search(text) and _WINDOWS_CONTEXT.search(text)):
        found.add("windows")
    if _CONSOLE_STRONG.search(text) or ((laptop or console) and fault):
        found.add("laptop_console")
    if _LINUX_STRONG.search(text) or (_LINUX_NAME.search(text) and _LINUX_TASK.search(text)):
        found.add("linux")
    if _NETWORK.search(text) and (fault or pc or laptop or console or _NETWORK_FAULT.search(text)):
        found.add("network")
        if not _CONSOLE_STRONG.search(text):
            # "My laptop's Wi-Fi keeps dropping" is a network question. The laptop
            # charging facts sent the model to the DC jack (live, 2 Dec 2026).
            found.discard("laptop_console")
    ordered = [name for name in _ORDER if name in found]
    if "liquid" in ordered:
        # A spill explains the no-power and the fault words; the spill facts come first and alone.
        ordered = [name for name in ordered if name not in {"no_post", "laptop_console", "windows"}]
    if not ordered and fault and (pc or _GADGET_REPAIR.search(text)):
        ordered = ["general"]
    if not ordered and _PC_HOWTO.search(text):
        ordered = ["general"]
    return ordered


_GADGET_REPAIR = re.compile(
    r"\b(?:monitor|router|printer|keyboard|mouse|webcam|usb (?:ports?|drives?|sticks?)|usb|wi-?fi|internet|ethernet|"
    r"bluetooth|speakers?|headset|headphones|microphone|mic)\b",
    _I,
)
_NETWORK = re.compile(r"\b(?:wi-?fi|wireless|internet|ethernet|router|modem|network|bluetooth|lan|ping|packet loss)\b", _I)
_NETWORK_FAULT = re.compile(r"\b(?:disconnect\w*|drop\w*|keeps? (?:going|cutting) out|cuts? out|no internet|"
                            r"won'?t connect|can'?t connect|not connecting|limited connectivity|slow)\b", _I)
# A short to find: "find a short", "a short on my gpu". Not a short story or film.
_SHORT = re.compile(
    r"\b(?:a|the|any|dead) shorts?\b(?!\s+(?:story|stories|film|films|movie|video|clip|list|answer|version|time|"
    r"while|break|walk|term|cut|notice|drive|trip|distance|hair|sleeve|track))",
    _I,
)
_SHORT_HUNT = re.compile(r"\b(?:find|finding|check|checking|locate|locating|trace|tracing|test|testing|measure|look) "
                         r"(?:for )?(?:a|the|any) short\b", _I)
# Smoke, sparks or a burning smell from a machine: safety comes before anything else.
_SMOKE = re.compile(
    r"\b(?:smells? (?:like )?(?:burning|burnt|smoke|electrical|plastic)|burning smell|burnt smell|smoke|smoking|"
    r"sparks?|sparking|melted|melting)\b",
    _I,
)
_SMOKE_SOURCE = re.compile(r"\b(?:charger|cable|plug|outlet|socket|power strip|battery|gpu|graphics card|board|"
                           r"power supply|psu|adapter)\b", _I)
# How-to jobs on a computer that are not faults but still want steps and commands.
_PC_HOWTO = re.compile(
    r"\b(?:bootable usb|boot from (?:a )?usb|(?:update|updating|flash|flashing|upgrade|upgrading) (?:the |my )?bios|"
    r"bios update|clean(?:ing)? (?:out )?(?:my |the |a )?(?:pc|computer|laptop|keyboard|fans?|dust)|"
    r"build(?:ing)? (?:a |my )?(?:gaming )?(?:pc|computer)|(?:install|reinstall)(?:ing)? windows|"
    r"upgrad(?:e|ing) (?:my |the )?(?:ram|ssd|gpu|cpu|graphics card|storage)|overclock\w*|undervolt\w*)\b",
    _I,
)


def _windows_strong(text: str) -> bool:
    for match in _WINDOWS_STRONG.finditer(text):
        word = match.group(0)
        # A stop code is written in capitals with underscores; "snake_case" is not one.
        if "_" in word and not _STOP_CODE.fullmatch(word):
            continue
        return True
    return False


def _carries(line: str) -> bool:
    """True for a short line that leans on the question before it: "yes", "and then?", "it still won't"."""
    from babysitter.knowledge import own_words

    text = own_words(line)
    if not text:
        return False
    if text.startswith(GO_ON_START):
        return True
    words = re.findall(r"[a-z0-9']+", text.lower())
    if not words or len(words) > _CARRY_WORDS or _DONE.search(text):
        return False
    if len(words) <= 2 and words[0] in {"yes", "yeah", "yep", "sure", "ok", "okay", "please", "continue"}:
        return True
    return bool(_CARRY.search(text))


def topics_for(question: str, history=None) -> tuple[list[str], bool]:
    """The topics for this turn, and whether they were carried over from the question before.

    A follow-up such as "yes" or "and if it still won't boot?" names no topic of
    its own. It keeps the topics of the repair question it follows, so the
    second answer has the same facts as the first.
    """
    own = topics(question)
    if own:
        return own, False
    if not _carries(question):
        return [], False
    earlier = [
        str(item.get("content") or "")
        for item in history or []
        if isinstance(item, dict) and item.get("role") == "user"
    ]
    for line in reversed(earlier[-3:]):
        found = topics(line)
        if found:
            return found, True
        if not _carries(line):
            break
    return [], False


def is_technician(question: str, history=None) -> bool:
    """True when this turn gets the detailed, repair-style answer."""
    return bool(topics_for(question, history)[0])


def technician_note(question: str, history=None, max_topics: int = 2) -> str:
    """The note that goes after the question. Empty for anything that is not a repair question."""
    found, carried = topics_for(question, history)
    if not found:
        return ""
    chosen = found[: max(1, int(max_topics))]
    facts = " ".join(TOPICS[name] for name in chosen)
    return (FOLLOW_UP if carried else PREAMBLE) + facts
