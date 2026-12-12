# Changelog

BabySitter uses version numbers like v1.2.3.

## Unreleased — Expert answers electronics questions

- **Electronics questions go to Expert.** Electronics, PCB and repair questions are now answered by Expert, the most accurate model, whenever the graphics card is free, whatever level you chose. Free means no game running, not in game mode, no natural voice sharing the card, and enough memory. Loading Expert takes a few seconds; the details say which model answered. Your next everyday question goes back to your chosen level, and so does a quiet ten minutes. Only one model is loaded at a time, and a game starting still makes room the usual way. Turn it off in Settings › Brain (Let Expert answer electronics questions).
- **System memory only when a game needs the card.** Memory mode used to move the AI off the graphics card as soon as any game started. Now the AI stays on the card, where it's fastest, while the game leaves room for your level and doesn't keep the card 85% busy or more. Only when the game needs the card does the AI move to system memory. Expert still uses system memory beside the card as always, because it's too big for the card alone.

- **More exact bench sums.** BabySitter now works these out itself: op-amp gain, LM317 resistors and constant current, buck and boost converters (duty cycle and input current), MOSFET heat, transistor base resistors, zener resistors, how long a capacitor takes to charge or discharge, and reactance.
- **Fixed: the wrong sum for some circuits.** A buck regulator question was given a linear regulator's heat, a boost converter question got a plain Ohm's law line, and a base resistor for an LED strip was treated as an LED resistor. The buck and LED mix-ups could even "correct" a right answer.
- **Phone reset guide.** Say "factory reset a phone" (or name the brand: "factory reset this Samsung") for checked, step-by-step instructions for Android phones, iPhones and iPads, including locked ones. Follow-ups such as "it's a Motorola", "it says no command" and "that didn't work" carry on from it. It's built in, so it works with the AI off. It doesn't help around an owner's account lock.

## 0.38.0 — More accurate answers, bench helpers, sources and a bug sweep

### Accuracy

- **No more blank or lost answers after long thinking.** On electronics and other hard questions the AI thinks first, and the uncensored models often used all their thinking room without answering. BabySitter then asked again from scratch, throwing the thinking away. Now the second ask gets that working and finishes from it. In testing, the uncensored 9B went from 36 to 43 out of 46 on everyday questions, and from 6 to 9 out of 10 on PCB questions. The uncensored Gemma went from 35 to 44 out of 46, and from 9 to 10 out of 10. That matches or beats the official models.
- **Everyday arithmetic is worked out by BabySitter.** Percentages, tips, discounts and plain sums ("what's 15 percent of 80", "23 times 17") are calculated on this PC, and the AI is given the exact result.
- **Small talk isn't offered as a memory.** "I'm tired today" no longer gets "Remember that you're tired today?". A memory is offered when you say remember, note, save, don't forget, or "my ___ is…".
- **ESP32 fact added:** GPIO 34 to 39 are input-only and can't drive an LED.

### Check-up

- **Report a glitch.** When an answer is wrong or something odd happens, press Report a glitch under the reply (or say "report a glitch" or "that was a bug"). You can say what went wrong in a line, or leave it empty. BabySitter saves one file on this PC with the last five replies: what you said, the full answer, what was spoken, the details, and who answered each, meaning which AI model at which level, with thinking on or off and how long it took, or BabySitter itself without the AI. The version, settings and the recent log come along. The file is in your BabySitter folder under reports (Settings › Updates and setup › Show the reports folder). It holds those replies' words, and nothing is sent anywhere.
- **Wrong LED resistor values are now corrected.** BabySitter works out LED resistors, RC filter cutoffs and part codes itself, but its check of the AI's answer never ran for them, so a wrong value was spoken as it was. In a test, the uncensored everyday model said a red LED on 5 V needs 300 ohms; BabySitter now adds "One correction: by my own calculation, it's 150 Ω."
- **Expert keeps working with uncensored off.** On this PC Expert's model exists only in its uncensored build, so turning uncensored off would have made Expert fail with "not downloaded". A level whose official model isn't installed now uses its uncensored build instead.

### Bench helpers

- **More sums done exactly.** BabySitter now works these out itself, so no model has to guess them: resistors or capacitors in series and parallel, how long a battery lasts (mAh, amp-hours or watt-hours, with the realistic 80 percent), 555 timer frequency, duty cycle and pulse length, voltage lost along a wire (by AWG or mm²), energy stored in a capacitor, and conversions between mil, mm and inch, copper weight to thickness, and wire gauge to diameter.
- **Numbers are checked before they are spoken.** When BabySitter has worked out a sum for an electronics question, it now compares the AI's answer with it before speaking. If the AI got it wrong (it once said a 7805 dropping 4 volts at 1 amp makes 3 watts), BabySitter says so: "One correction: by my own calculation, it's 4 W."
- **Answers say where their numbers came from.** The details under an electronics answer now say either "BabySitter worked this out on this PC", with the working, or "the AI's memory, not a calculation", so you know which values to double-check.
- **A second look at numbers no calculator covers.** After an electronics answer with values in it, the loaded model checks its own numbers once more. Anything it doubts goes into the details, and BabySitter says briefly that it flagged something. It never loads a second model. Turn it off in Settings › Brain.
- **The AI stays loaded after a command suggestion.** Working out a command for you ("remind me…" said in an unusual way) told Ollama it could unload the AI after 5 idle minutes, so the next question waited for a full reload. It now keeps the AI loaded as usual.
- **One-click problem report.** Settings › Updates and setup › Make a problem report puts one zip file on this PC with the version, this PC's hardware, the AI's state, the settings and the logs, then opens its folder. Your memory, history, journal, notes, reminders, accounts and keys are never in it; email addresses, your Windows user name and the PC's name are replaced, and personal settings (your town, Home Assistant address, folders) are blanked. Nothing is sent anywhere.
- **Project notes.** Keep the facts of a project in one place so you don't explain them again: say "project note: the status LED is on GPIO 5", or type it in the new Project notes card on the Desk page. Notes belong to the project picked there (the same one citations go to). When a question is about the project, or is electronics work, the AI gets the notes as background; otherwise only notes that share words with the question go along. "What are my project notes" reads them, "delete the last project note" takes one back. Kept on this PC, encrypted like your memory.
- **Datasheets.** Add a part's datasheet (PDF, Word or text) on the Desk page. Its words are read on this PC and kept in your BabySitter folder; the file is never uploaded. Ask about the part by name ("what's the max input of the 7805?") or say "the datasheet", and the pages that answer the question go to the AI with it, so values, pins and limits come from the real document. The details say which datasheet was used. "What datasheets do I have" lists them, "forget the 7805 datasheet" removes one. A scanned PDF with no selectable text can't be read, and BabySitter says so.
- **Check a KiCad board.** On the Desk page, pick a .kicad_pcb file (KiCad 6 or newer) and BabySitter reads it on this PC and says what to look at: mains copper (nets named AC, L, N, MAINS, 230V and so on) closer than about 3 mm to anything else, power traces too thin (with how many amps each width carries), chips with no capacitor within 5 mm of their supply pins, and a missing ground pour. The answer and the full list show on the Talk page. The file is never changed; KiCad's own DRC is still the final check.
- **Open your programs by voice.** Say "open PCBMap" or "open Circuit Lab" (or "start", "launch", "bring up"; "opened PCB Map", a common mishearing, works too; "PCB mapper" and "circuit simulator" work too) and BabySitter opens it. Only programs on your list in Settings › This PC are ever opened; any other name stays an ordinary question. PCBMap and Circuit Lab are added by themselves when they are found on this PC. Add others with a name to say and the program's or shortcut's path, and remove any you like. PCBMap and Circuit Lab are separate, optional apps: BabySitter never downloads or needs them, and if one isn't on the PC it simply says so.
- **EDITH sounds more natural.** The EDITH voice now says each sentence at its own pace, like a person does: short lines ("Understood.") and questions come a touch slower, long sentences a touch quicker, and the pause after each sentence varies a little instead of being identical every time. The changes are small (a few percent), and the same sentence always sounds the same. Its blend also has a little more of the warm "Heart" voice (Nova 40%, Heart 38%, Kore 22%). The other voices are unchanged. EDITH's "One moment" waiting clips are remade once in the new blend.
- **Fixed: pauses after questions were cut short.** BabySitter asked for a longer pause after a question than after a statement, but the voice model only leaves about a third of a second of silence, so the extra pause was lost. EDITH now gets the full pause.
- **Commands survive speech slips.** Speech recognition often writes a command slightly wrong: "opened" for "open", "cancels my reminder", "a timer four 10 minutes", "what is my schedule", "I am done gaming", or "Um, Kari, what time is it". These now run the command they were meant to, instead of going to the AI as a question (which could make up an answer). "Canceled my reminder" used to read out the reminder instead of cancelling it, and "a timer four 10 minutes" set a reminder called "four 10 minutes"; both are fixed. A mended line is only used when it is a command; everything else reaches the AI exactly as it was said, and everyday sentences like "Found my keys" or "Went to sleep" stay conversation. "Turn off AI" (without "the") works too.

### Bug sweep

- **Turning the AI on while Ollama is already running works.** If Ollama was already open (its own tray app, or left over from before), the On button asked "use it or restart it?" in a box with no buttons that worked, so the AI could not be turned on at all. The question now has working buttons: "Use it as it is" or "Restart it under BabySitter". The window also comes forward for this and the other questions that need an answer.
- **A double click on On loads the model once.** Two quick clicks (or a click and a voice command) could both get past the "already working on it" check and load the model twice. The same went for reloading and for game mode.
- **Turning the AI off asks about Ollama's tray app again.** The Off button, the tray menu and "turn off the AI" now ask whether to close Ollama's own tray app or leave it running, as the old app did, and both answers work.
- **Notes added on the Board show the right time.** A note added with the Add button was stamped in world time (UTC), hours off from your clock. It now uses your local time, like notes made by voice.
- **A busy file no longer wipes a list.** When reminders, notes, goals, requests or memories couldn't be read for a moment (antivirus or Windows Search holding the file, as they do just after it changes), BabySitter took the file for damaged, set it aside, and the next thing you added was saved as the only item. Now the read is tried again for up to a second, only a file that is truly damaged is set aside, and a change is never saved over a list that couldn't be read. Settings, the day's journal, the goals tally, voice settings and tone ratings get the same care: a file held for a moment used to read as empty, so the settings went back to their defaults the journal day was saved blank, or the goals tally started over at 1.
- **Turning the AI off closes only Ollama's own programs.** Windows reuses process numbers, so a program you had open could look like one Ollama started and be closed with it. A program that started before Ollama is now never treated as its child.
- **Nothing is lost when two changes land at once.** Reminders, notes, goals and memories are saved by reading the whole list and writing it back. If two changes happened at the same moment (a reminder ringing while you add one), one could be lost, and a reminder could even ring twice. Changes now take turns.
- **A queued question isn't followed by a second greeting.** When the AI finished starting with a question waiting, it asked the question and then also said its linked-accounts summary over the top.
- **Long answers aren't cut off at 3 minutes.** A slow, thought-through answer that was still arriving was stopped after 3 minutes in total (10 in game mode). Now it is only stopped when the model goes completely silent for that long.
- **Bad settings say so.** Typing a setting BabySitter can't use (a SearXNG port like 99999, an unknown keyword) used to quietly put a default in its place. It now says what was wrong and that nothing was changed.
- **Keyword listening recovers over a long evening.** Three microphone hiccups in total, hours apart (a Bluetooth headset reconnecting), turned keyword listening off for good. Now only three failures in a row do. A crash inside the listener counts as one of those failures, so it starts again instead of going deaf while the screen still says it's listening.
- **New-mail alerts don't repeat.** After about 200 alerts, a current email or event could drop off the "already announced" list and be announced again at every check. Items still showing are always kept on it. Outlook items are announced as "New from Outlook", not "New from Google".
- **Hearing and voices load once.** Turning the AI on and pressing Talk at once could load the speech recognizer twice and keep an extra copy in memory. A question asked in the first 20 seconds after turning the AI on could start a second natural-voice helper, holding up to about 4 GB more of the graphics card until the AI was turned off. Heart and Sarah could also be loaded twice at once.
- **Big downloads can finish on a slow connection.** Voice and hearing packs were cut off after 30 minutes in total, so a big pack on a slow connection never finished. A download now gives up only when the connection stalls for 2 minutes.
- **Goals count once.** Clicking Mark done twice quickly counted the same goal twice in the tally. Undoing a goal that was removed in the meantime lowered the tally anyway; now it says there's nothing to reopen.
- **Recording your own voice.** A second click started a second countdown that reported "did not record" over the real recording, and a Stop pressed earlier could end the next recording after a second. Talk now waits until the recording finishes, instead of taking the microphone.
- **Updates actually install.** After "Update BabySitter" downloaded or built the new version, a small helper is meant to wait for BabySitter to close, swap in the new version and open it again. Windows ended that helper the moment BabySitter closed, together with Ollama and the other programs BabySitter starts, so the old version always came back (or nothing opened at all). The helper now runs on its own.
- **Reminders keep ringing after a hiccup.** The once-a-second check for reminders and new mail stopped for good if anything in it ever went wrong once (a damaged reminder, an odd answer from an account), and no reminder or alarm rang again until BabySitter was restarted. It now notes the problem in the log and carries on.
- **The PC scan sees every startup program.** One unusually long startup entry ended the list, so the programs after it were never checked.

### The AI keeps working while you game, and commands checked

- **Game mode uses system memory (on by default).** On a PC with 48 GB or more, the AI runs from system memory while a game is running, instead of squeezing into what's left of the graphics card. Your game keeps the whole graphics card, and the AI stays at the level you picked, Expert included, just slower. At least 6 GB of memory is always kept free for the game and Windows. Turn it off in Settings › Games to go back to the small graphics-card-only model.
- **Thinks first on hard questions.** Expert mode thinks before answering, and every mode thinks when you ask it to ("think it through", "step by step"). It's slower, but it got more of the hard electronics questions right in testing. At High and Expert thinking now has twice the room, so a long think no longer cuts the answer off mid-sentence. If an answer still runs out of room, BabySitter says so and asks "Want the rest?", and a plain "yes" carries on.
- **Three new exact electronics calculators.** In testing, every model got these sums wrong at least once without thinking. Now BabySitter works them out itself and hands the model the exact answer:
  - **Regulator heat:** "a 7805 gets 9 volts in and supplies 1 amp, how much heat?" gives 4 W, the efficiency, how hot it gets without a heatsink, and whether a 78xx has enough headroom. Works for 78xx, AMS1117, LM317 and any linear regulator or LDO.
  - **LC resonance:** "10 microhenry with 100 nanofarads" gives 159.155 kHz, plus the characteristic impedance.
  - **Crystal load capacitors:** "18 pF crystal, 5 pF stray" gives 26 pF each, so use 27 pF, giving 18.5 pF. If you don't say the stray capacitance, it assumes a typical 5 pF and says so.
  - Units can be spelled out now ("100 nanofarads", "10 microhenry", "4.7 kilohms", "20 milliamps") for every calculator.
- **Better electronics notes.** The notes now cover ESP32 and Wi-Fi module antennas (board edge, no copper under the antenna, power and EN pin parts), and motors sharing a supply with LEDs or a microcontroller (stall current, flyback diode, bulk capacitor, separate ground return, soft start). A question like "my LED strip flickers when the motor starts" now gets the electronics notes; before, it got none.
- **Settings say how things work now.** The Brain levels no longer call Low "the most accurate" (Medium and Expert scored higher on hard questions), Expert no longer says "not for gaming", and the Games setting says plainly that answers from system memory are 3 to 6 times slower and a hard thought-through question can take a couple of minutes.
- **Every command checked.** A new test says each command the way people say it (about 260 sentences, including everyday talk that must not trigger anything) and checks where each one goes. What it found and fixed:
  - "Find" questions no longer search your files. "Find the capital of Australia", "find me a recipe for pancakes" or "find the derivative of x squared" are answered as questions. File searches still work: "find my essay", "find the tax pdf", "find chemlab", "where is my resume", and now "search my files for budget".
  - "Remind me what a resistor does" is a question, not a reminder, and so is something that already happened ("my brother's game was yesterday at 5").
  - More phrasings: "I want to set a goal of …", "make it a goal to …", "show my journal", "I'm done with my task", "turn game mode off", "end game mode", "I'm done playing", "what are my requests", "what have I asked you to do".

### Sources you can keep

- **Cite your sources.** After a "look up" answer, say "cite your sources" (or "what are your sources", "where did that come from"). BabySitter lists the web pages that answer was actually built from, as citations in your style. If the answer came only from the AI on this PC, it says so instead of making up a source: a local AI can't cite its own knowledge, and a made-up author or link is worse than none.
- **A sources library, by project.** Say "save those sources" or "save that citation" to keep them. Each source remembers the question it answered ("Used for: why are bees important"). Say "I'm working on my history paper" to switch projects, or "save that to my biology report" to save and switch in one go. The same page is never saved twice in one project.
- **Works cited in one step.** "Make a works cited" copies the whole project's list to the clipboard, with its heading (Works Cited, References or Bibliography) and italics kept, sorted the way the style wants. "Give me a bibliography for my essay in APA" picks the project and style. "What are my sources" reads them back.
- **Undo works here too.** Say "undo" within 30 seconds of saving and the save is taken back, all of it if "save those sources" kept several pages.
- **Projects with more names.** "I'm working on my chemistry lab", "my persuasive speech", "my science homework" switch projects too, and "save that to …" understands the same words. "List my projects" says how many sources each has and includes the one you're on, even if it's still empty.
- **Sources on the Desk page.** A new Sources card: pick the project and style, copy one citation or the whole list, remove one, or start a new project. The Citation window has a Save to sources button.

### Shorter reminders, an undo that listens, and a goals tally

- **Reminders are short now.** "Remind me in 10 minutes" answers "Alright, the timer will be set for 10 minutes. What should the title for this reminder be?" Your next words become the title, no wake word needed ("take out the trash", "call it laundry"). Say "no" to keep it as Reminder. A reminder that already has a title ("…to stretch") is one sentence: "Alright, the timer will be set for 15 minutes. Title: stretch." The reminder is saved straight away, so it rings even if you never answer. The "say undo in the next 10 seconds" part moved to the details under the reply.
- **Undo works when you say it.** Two problems: a single word like "undo" after a reply, without the wake word, was thrown away by the follow-up listener, and the 10-second undo window started before the reply was even spoken, so it had often closed by the time you answered. "Undo" now counts on its own, the window is 30 seconds, and more ways of saying it work: "yes undo that", "undo it please", "cancel that", "scratch that", "take it back", "never mind that", "oops undo".
- **Goals tally.** The Board opens with your goals and a count of every goal you've finished. Finishing one (by voice or the Mark done button) adds one and cheers you on: "That's 10 goals completed. Huge milestone, keep it going!" The count only goes up; removing a goal later doesn't lower it.
- **Rename a reminder** on the Today page: point at it and choose Rename. Adding a reminder there without a title takes you to Talk, where the title question is asked.
- **More phrasings understood:** "reminder in 5 minutes", "goal 1 is done", "I completed my first goal", finishing a goal by its words ("I'm done with clean my room"), "how many goals have I completed", "can I get a citation for this page".
- **The same command gets the same answer.** Replies used to rotate between two or three wordings (the time, "I'll remember that", undo, fresh start…). Each command now has one fixed reply, and confirmations all start the same way: "Alright, I cancelled the timer.", "Alright, I added the goal: …", "Alright, I undid that." Saying undo too late now explains why: "A change can be undone for 30 seconds after it's made."
- **Even more phrasings:** "create / make / I need a reminder in 5 minutes", "create a goal to …", "check off / cross off / tick off goal 1", "get rid of goal 1", "what commands can I say". A test now checks about 125 everyday phrasings land on the right command.
- **The title question doesn't swallow commands.** While it waits for a title, "undo", "stop", "what time is it" or a question are handled as usual; anything else ("check my email later") is the title.
- **Help** ("what can you do") lists undo, the title question and the new goal commands.
- **Your default browser, always.** Links already opened through Windows, so in your default browser. Now "cite this" and the Google Doc reader also recognize whatever your Windows default browser is (not only a fixed list), and "open the page in …" names your default instead of always saying DuckDuckGo.
- **Working together, checked.** Undo takes back your last change only, whichever kind it was (a timer, a reminder, a goal, a memory). Undo right after finishing a goal opens it again and takes one off the tally. Alarms and wake-ups say "alarm", not "timer". "Yes" or "okay" to the title question keeps the name Reminder. Listening without the wake word for a title closes after a minute, so an unanswered question never leaves it open to a TV. Goals are saved with a capital letter, matching how they're spoken.
- **Goals on the Talk page.** The side panel shows up to four open goals and the tally.
- **Fixed:** the Board's goal list showed each goal's internal code instead of its words, and Done and Remove pointed at the wrong goal.

## 0.37.1 — It answers to its name again

- **Wake name by sound.** A name like "Kari" is often written "Carrie", "Kerry" or "Carey" by the speech recognizer, and the final check threw those wakes away. The name is now matched by how it sounds. Names that only sound close (Carly, Gary, Corey) and everyday words ("carry the box") still don't wake it.
- **Copy all** copies the whole conversation since the last fresh start.

## 0.37.0 — Expert mode, uncensored models, electronics help

- Expert mode (qwen3.6:35b) for the hardest questions, split between the graphics card and system memory.
- Optional uncensored (heretic) models for every mode, on by default.
- Electronics and PCB help with exact calculators: color codes, SMD markings, LED resistors, dividers, RC filters, trace widths.
- A more natural EDITH voice that reads numbers, dates, times and units properly.
- "Think it through" asks any mode to reason before answering.

## 0.36.1 — Follow-up listening that behaves

After an answer, BabySitter listens for about 10 seconds for a follow-up without the wake word. It was glitchy, for four reasons, now fixed:
- **It heard itself.** With echo cancelling off (the default), the microphone hears BabySitter's own voice. The recognizer finishes a sentence only after a pause, and that pause came as the voice ended, the same moment the follow-up window opened. So the tail of its own sentence, or a scrap like "Mm.", could arrive as your follow-up, and it answered itself. Now, when the voice stops, whatever was half-heard is thrown away and a short echo gap (0.4 s) is skipped. A line heard while it's talking never counts without the wake word, which also protects "say yes or no".
- **"Okay, thank you" made it keep going.** The "okay" in front was read as a yes. Thanks-type lines ("thanks", "cool, got it", "perfect, thank you", "makes sense") now end the conversation quietly. "Yes, thanks" still means yes.
- **A sentence started late was dropped.** Start talking at second 9 and the sentence finished after the window closed, so it was lost. A sentence you start inside the window now counts.
- **It asked "say it once more" at the room.** An unclear line without the wake word (a TV, someone else talking) made it say "I didn't catch that clearly. Say it once more." aloud, which opened the window again for more noise. Now it's skipped quietly with a note on screen. A line that starts with the wake word still gets asked again.

Talking over it to interrupt still works: after a talk-over, your words are kept.

## 0.36.0 — A repair technician, a fact checker, and no more getting stuck

**Computer repair answers that are right, and detailed.** Asked "what's the best way to clean a wet laptop?", the AI said to wipe the keys with a damp cloth. That's wrong: a spill means power off, battery disconnected, and the board cleaned with isopropyl alcohol. The local model's memory for repair work is thin. Now a repair question comes with checked facts and a method for its topic, the same way 764 does:
- liquid damage on a laptop, console or phone
- a PC that won't turn on, won't POST, or shows no picture: beep codes, Q-codes, debug lights, the minimum-parts test, clearing CMOS
- board-level repair: diode mode, finding a short, injecting voltage, MOSFETs, capacitors, fuses, soldering and hot-air temperatures, BGA cautions, ESD, multimeter use
- laptops and consoles: charging, USB-C, batteries, screens, keyboards, hinges, and the common PS5, PS4, Xbox and Switch faults
- Windows faults: blue-screen stop codes, Event Viewer, `DISM` and `sfc /scannow`, `chkdsk`, safe mode, driver rollback, malware, a slow PC
- drives and memory: SMART, failure signs, MemTest86, XMP and EXPO
- overheating, and power supplies
- installing software on Linux: apt, dnf, pacman, zypper, Flatpak, Snap, AppImage, .deb and .rpm files, PPAs, building from source, NVIDIA drivers, checksums

For these questions the answer is long on purpose. The voice says the opening and the steps, about 8 sentences, and "say yes" reads the rest. Commands are allowed for these questions only: they're shown on the screen under **Show details** and the voice skips them. The AI still never runs a command, and it's told never to say it ran or measured anything. Safety warnings are written plainly: never open a power supply, discharge mains capacitors through a resistor, never charge a swollen battery.

A follow-up such as "yes", "and then?" or "it still won't boot" keeps the same facts. Ordinary questions are untouched: "what's the best PS5 game" and "which laptop should I buy" get the usual short answer.

**Fact checks give a verdict.** "Fact check that", "is it true that…", "true or false", "did Napoleon really…", "am I right that…": the AI now says true, false, partly true, or not sure first, then why and how sure it is. For recent events, prices and exact figures it's told not to guess, to say it isn't sure, and to remind you that "look up …" searches for sources (that search asks first). No model can be made to know what it doesn't; this makes it honest about it.

**It no longer gets stuck.**
- **Back-to-back questions.** A second question asked while the first was still being answered was thrown away with "Still thinking." Now it waits and is answered next. If you ask a third, the newest one waits. Stopping the reply clears it.
- **Answers recorded against the right question.** An answer could be saved against the question after it, so the next reply was built on a muddled conversation. Each answer now stays with its own question, including when a timer is set in between.
- **A stray sound is not a question.** "Mm", "hmm", "uh" and "um" are ignored. One was sent to the AI as a question, and it said its whole last answer again.
- **"Yes" means go on.** A bare "yes" or "tell me more" is spelled out for the AI as "carry on, with new information, don't repeat yourself". Sent as the single word "yes", it tended to repeat itself.
- **The same answer twice.** If a reply is the last reply over again, you get "I'd only be saying the same thing again. Which part do you want more on?" instead. "Say that again" still repeats it.

**Audit fixes, the same day.** A bug audit tested the repair detection against everyday phrasings and found gaps, now closed:
- "How do I find a short on a motherboard", "there's a short on my GPU", "fans spin but nothing on screen" and "my laptop screen is black" are recognised as repair questions. A short story or a short film is not.
- **Smoke, sparks or a burning smell** get their own safety note, first: unplug at the wall, don't turn it back on to test it, and what to do about a hot or swelling lithium battery. Then where to look: a melted 12VHPWR plug, scorched parts, a browned charger.
- Wi-Fi dropping, USB ports not working, a buzzing PC, updating the BIOS, making a bootable USB, cleaning or building a PC now get the repair-style answer.
- "Was the moon landing fake" is a fact check; "is it true love", "is that right turn safe" and "am I right to be upset" are not.
- Asking the same question twice (you didn't catch it) gets the answer again, not "I'd only be saying the same thing again".
- "Yes" to a real question ("is it still plugged in?") is taken as your answer, not as "give me more".
- A question that waited while the AI was turned off or a game started says it wasn't sent, instead of vanishing.

**Checked live with qwen3.5:9b (2 December).** 16 questions to the real model on Low. The wet laptop is now answered correctly (don't power it on, unplug, battery out, 99% isopropyl, no rice), and so are no display, finding a short, a burning smell and a MEMORY_MANAGEMENT blue screen. Fact checks lead with the verdict, "yes" brought new detail without repeating, and ordinary questions stayed short. The live run also found five things, now fixed:
- **Wrong install commands.** It said `sudo apt install discord`, which fails: Discord isn't in Ubuntu's own repositories. The Linux facts now name the apps that aren't (Discord, Chrome, Spotify, VS Code) and where they come from, and the AI is told never to guess a package name.
- **Pointless commands.** Allowed commands, it added `date` "to track drying time". It's now told to give a command only when it's a real step.
- **Commands read aloud.** "sudo apt update and and…" was spoken. A command written inline is now said as "the command on the screen", and a stop code like MEMORY_MANAGEMENT is said as two words.
- **Recent events.** "Who won the 2026 World Cup?" got "it hasn't happened yet", and "is the iPhone 17 out yet?" got a confident "no". A question about something recent now carries today's date and a plain note that the AI's memory stops earlier, so it says it doesn't know and suggests "look up".
- **Wi-Fi blamed on the charger.** "My Wi-Fi keeps disconnecting on my laptop" got the laptop charging facts, and the AI blamed the DC jack. Wi-Fi, internet and Bluetooth drops now have their own checked facts: router or PC, the power-saving setting, the driver, network reset.

Still worth a listen in the app itself, with the voice: these were heard as text, not spoken.

## 0.35.8 — Real answers about 764 and sextortion, and "WW2" said as "World War 2"

**764 and sextortion get checked facts.** Asked "what is 764", the AI talked about an anime and never said that 764 is a real network that blackmails teenagers. The local model answers from memory, and its memory is thin on recent, dark topics. Now a question about 764 or sextortion comes with a short set of facts, checked against FBI and news reporting on 29 November. The facts cover what it is, how it works, how to stay safe, and where to report it: tips.fbi.gov, NCMEC's CyberTipline, Take It Down, and 988. The AI explains first and doesn't assume the person asking is a victim. Sums like "764 times 3" are left alone.

**Tried and dropped:** a general rule to "lead with the real-world meaning". On the 9B model it made meanings up, such as a "real Japanese terrorist group" called Akatsuki and a video game about Hitler. Checked facts were the only thing that stayed accurate in live tests.

**Said the way people say it.** The screen keeps what was written. Only the voice changes:
- WW2, WWII and World War II become "World War 2"
- Henry VIII becomes "Henry the Eighth", and Pope John Paul II "John Paul the Second"
- Part II, Chapter IV and Type II become "Part 2", "Chapter 4" and "Type 2"
- aka becomes "also known as", Mt. "Mount", c. 1500 "around 1500", and Jan. 5 "January 5"
- the 764 network is said "seven six four"

## 0.35.7 — Very low: an AI that stays on beside demanding games

**A new level, Very low,** for playing games that need most of the graphics card. It uses `qwen3.5:2b`, from the same family as Low, at an estimated 2.4 GB of video memory. It hasn't been measured on this PC yet. It's good for quick questions. Commands like timers, reminders, the time, mail and file search don't need the AI at all, so they work on any level.

- **Game mode uses it by itself.** It steps down from your level to Low, then Very low, and only unloads the AI when even Very low doesn't fit. A game that keeps the graphics card 85% busy or more used to unload the AI; now it switches to Very low. An idle model takes no graphics time, only its memory, and works briefly when you ask something. Your own level comes back when the game closes.
- **Never a missing model.** Game mode only uses Very low once `qwen3.5:2b` is downloaded. Until then it behaves as before.
- **Downloading it.** Press **Very low** with the AI on. If the model isn't there yet, BabySitter offers to download it (about 2 GB, from Ollama's library). It asks first, then switches to Very low when the download finishes.

## 0.35.6 — Nothing opens unless you say "open"

**Why programs like Creality Print were opening.** Creality Print's own log shows each time it started:
- **29 November: 3 starts, at 3:55:57, 3:56:32 and 3:57:18 PM.** These were my test runs. A script drove the real window through "find dragon stl" and then "open number 1", and that script didn't have the test suite's protection, so a test `.stl` file really opened.
- **26 November: 65 starts.** The test suite opened `helmet.stl` over and over. They stopped at 11:07 PM, four minutes before that day's fix.
- **27 and 28 November: none.**
- **Other days: 1 or 2, which is your own use.**

None came from using BabySitter normally. These are the only things in BabySitter that can open anything:
- a file you found and then said "open" to (programs and scripts are never started)
- the Ollama download page, the sign-in page, and the two folder buttons in Settings, each only after you press it

**Changed so it can't happen again:**
- **A search never opens a file by itself.** "Find my history essay" used to open the file at once when one name matched exactly. It now says "Found History Essay.docx. Say open it to open it." Only "open it" or "open number 1" opens anything.
- **A no-open switch for tests.** With `BABYSITTER_NO_OPEN=1`, BabySitter opens no file, folder or web page. The test suite sets it for every test, and any script that drives the real window must set it too. The app itself never does.

## 0.35.5 — Paste-ready suggestions, and fewer nosy questions

Tested live with the real Low model (qwen3.5:9b): 35 questions plus 6 questions about assignment pages on a watched screen.

**What the test found (before these changes):**
- **Facts and maths: all 25 right.** One explanation was wrong: after giving the right circle formula, it said to multiply 3.14 by the radius and then square the result.
- **Honest about what it can't know:** your sister's name, a 2030 World Cup, your breakfast. Follow-ups worked ("When was he born?" got Leonardo, 1452).
- **Screen watching: 6 of 6 right.** Windows read 95 to 100% of the words, small text included. It answered a worksheet, a reading question, a lab table and a grammar fix. One flaw: asked to use "an example from the reading", it made one up.
- **Speed:** first words in 0.4 to 1.5 s; finished in 1 to 3.5 s.
- **It ended over 20 of 35 answers with a question about you**, like "Are you planning a trip there?" or "Do you need this for cooking?".
- **Copying wasn't paste-ready.** "Copy that" after a rewrite copied the chatter too: "…That sentence now agrees with itself and makes sense. Does that version work for your report?"

**Changed:**
- **Paste-ready suggestions.** Ask for writing (rewrite, fix, check my grammar, a thesis, a topic sentence, a conclusion, a citation, a summary, synonyms, a draft) and:
  - BabySitter asks the AI to mark the exact text to paste
  - only that text goes on the clipboard, and it says "It's copied", so Ctrl+V pastes the suggestion
  - the screen shows it under "On the clipboard, ready to paste"
  - "copy that" and the Copy button copy only that text

  If the AI forgets the markers, a "Here's the corrected version: …" lead-in or a quoted sentence is used instead. Settings, Privacy and data, **"Copy writing suggestions so I can paste them"** (on) controls the automatic copy. Off, say "copy that".
- **The closing question about you is dropped** when the answer before it stands on its own. A short clarifying question ("Did you mean the film or the book?") stays.
- **It no longer makes up a reading or source it wasn't shown**; it says it hasn't seen it.

Re-tested live: 41 of 41 answers right, only 1 reply ending in a question (was over 20), and 8 of 11 writing requests copied exactly the suggestion. The other three (a grammar check, a summary and a book citation) got worse with the marking, so the instruction now asks for the finished, corrected text in full sentences. Checked live afterwards: all 11 writing requests copied just the suggestion. The citation and the summary were right again. A grammar check still missed one of its four errors ("Their going"), which is the small model's own mistake.

## 0.35.4 — Voice commands, measured and made reliable

Every command was simulated the way it really arrives by voice. That means plain, casual, vague and niche wordings, each written the way different hearing engines write it ("6 p.m.", "6 PM", "six p m", digits or words), with and without the wake word, and with fillers like "um", "can you" and "thanks". About 11,000 spoken lines in all.

| | Before | After |
|---|---|---|
| Wordings the fixes were tuned on | 81.9% followed | 98.4% |
| New wordings, set 1 | 58.5% | 93.2% |
| New wordings, set 2 (never used for tuning) | 47.5% | 96.7% |
| Commands that did the wrong thing | up to 2.8% | 0% |

A missed command goes to the chat and does no harm. A wrong one does the wrong thing, and those are now 0% in all three sets.

**The serious ones:**
- **"Seven a m"**, as some hearing engines write it, set the alarm for **7 PM**. "7 a.m" without the last dot did the same. Every way of writing am and pm is now read.
- **Holding the talk button, a word could vanish from the start of what you said.** With the name Kari, "**Clear** the timer" lost "clear", and "Hey, **scan** my PC" lost "scan". Your wake word is matched loosely by sound (the small wake model hears "Kari" as "Corey" or "Carly"), and that loose matching also ran when you hadn't said the name at all. Now:
  - only a line that began with the wake word drops a sound-alike name
  - a line from the talk button only drops the name itself
  - common command words ("clear", "can", "call", "check", "cancel" and others) are never taken for the name
- **"When does the timer go off"** would have **cancelled** the timer. Asking about it never cancels it now.
- **Reminders that never rang:**
  - no "at": "remind me 6 pm stretch"
  - a hedge in the time: "in like 20 minutes"
  - no unit: "in 20 to check the oven"
  - "in the morning" (now 9 o'clock)
  - British "half six" (6:30)
- **"Be nicer"** renamed the assistant "Nicer".

**Now understood:**
- **The time or task said first:** "6 pm remind me to stretch", "tomorrow remind me call the bank", "stretch at 6 pm remind me", "20 minutes remind me oven"
- **Other ways to ask for a reminder:** "tell me to… in 15 minutes", "don't let me forget to…", "make sure I… at 6", "reminder 6 pm stretch"
- **Timers:** "set a timer 10" (minutes), "time me for 25 minutes", "an hour thirty", "start the clock for 10 minutes"
- **Alarms:** "alarm 7 am", "7 am alarm", "I need an alarm for…", "I need to be up at…"
- **Short everyday lines,** read by their key words when no exact sentence matches, for example:
  - "stop my timer", "how long until the timer goes off"
  - "have I got any emails", "what's on my agenda", "any homework due"
  - "a bit quieter", "talk a little slower"
  - "what's the date then", "thanks so much", "see ya", "game mode please"

  Each keyword rule has its own exceptions, so "the timer on my oven is broken", "my calendar app crashed", "slow down the video" and "is game mode on the PS5 worth it" stay with the chat.

**Left to the chat on purpose:**
- "Cancel my reminders" (cancelling removes one at a time)
- "I'm starting homework"
- "Is it late?"
- "Remember to breathe…", which isn't a fact about you

The simulator and both new sets are now tests (`tests/test_voice_reliability.py`), so these numbers can't quietly drop.

## 0.35.3 — A deeper bug sweep

Five kinds of testing beyond single sentences:
- About 10,500 garbled and odd lines thrown at every command reader. None crashed.
- Reminders checked across clock changes, month ends, year end and leap years.
- 287 damaged or odd saved files. BabySitter now opens and works with every one.
- Multi-step conversations driven through the real window.
- The reminder clock running live.

**Fixed:**
- **A goal saved without an ID crashed "what are my goals".** Worse, deleting one such item deleted every one of them, because they all matched the same empty ID. Every saved item now gets its own ID when the file is read.
- **"On the 31st at 9" said on the 31st after 9** got no time and never rang. It now goes to the next month that has a 31st. A weekday still moves a week, and a named date like "December 1st" still never slides.
- **"In 1 hour" across a clock change** rang at the right moment but showed and said the old clock's time. It now says the time your clock will actually read.
- **Reminders missed while BabySitter was closed** were said as if due right now. One that's more than 15 minutes late now begins "Missed earlier, due yesterday at 9:00 AM…".
- **Several reminders due at once** now ring earliest first, not in the order they were saved.
- **A finished timer** said "Reminder: Timer." It now says "Time's up. Your timer is done."
- **"Open number 0"** went to the AI and started loading the model. It now says the list's range.
- **Typing the nickname** you gave ("call yourself Jarvis") at the start or end of a line is now dropped too, like the wake word.
- "Run a marathon is done" now starts with a capital.

**Checked and fine:**
- Each reminder rings exactly once.
- A cancelled timer stays silent, and with two timers, cancelling one leaves the other.
- Undo works, including with nothing to undo.
- A weather question asks for your town first.
- Nothing left the PC during any of the conversations.

## 0.35.2 — 393 everyday wordings checked

Nearly 400 everyday ways of asking were run through the command reader, each with the answer it should give. 25 came out wrong. All are fixed or deliberately left to the chat, and the whole list is now a test, so they stay fixed.

**Reminders that never rang, or rang at the wrong time:**
- **"Remind me at 6pm"** (no space before pm) was saved with no time and never rang. "At 2pm tomorrow" rang at 9 in the morning. "9a.m." had the same problem. Times written either way now work.
- **"On the 1st at 9am"**, "on the fifteenth": a day of the month without the month name wasn't understood. It's now the next time that day comes round, and the 31st skips months that don't have one. "On the 2nd floor" is still a place.
- **"In 15 minutes remind me to stand up"** and "tomorrow at 9 remind me to…" (the time said first) went to the chat.

**Wrong command:**
- "How much video memory is free" ran a whole PC scan. "Video", "graphics" and "GPU memory" now read the card like "vram" does.
- "Can you remember things?" saved a fact called "things".

**Now understood:**
- "Set a timer for ninety seconds", "seventy five minutes" (number words up to ninety)
- "Countdown 5 minutes"
- "How much time is left on my timer"
- "Do I have any meetings today"
- "What's due on Blackboard", "what assignments are due"
- "What did I miss" (the briefing)
- "Turn on game mode", "switch to game mode"
- "Copy that to my clipboard"
- "Make your answers shorter" or "longer"
- "What's slowing down my PC"
- "Google best pizza near me", "search the internet for…" (still asks before searching)

**Typing the name:** "Hey Kari, what time is it" typed into the box went to the chat. The name is now dropped at the start or end of a typed line, as it already was when spoken. Only the exact name is dropped, so "Carly said hi" stays whole.

**Left to the chat on purpose:**
- "Cancel my reminders": cancelling removes only the next reminder.
- "Finished" and "I'm going to play a game": too easily said in passing.
- "Search for…": it could mean files or the web.

## 0.35.1 — Settings fits the window, and three command fixes

**Settings looks like the rest of the window.** The Settings sections were older pages dropped in as they were, so:
- In a narrow window Settings stayed about 640 px wide and its right side was cut off (sliders, their numbers, button rows). It now fits down to the smallest window.
- Buttons no longer stretch across the whole section like banners; each keeps its own size, on the left.
- The Speed, Pitch, Follow-up and Proactivity sliders line up, with their numbers on the right.
- Long checkbox sentences wrap instead of holding the window wide; clicking the words still ticks the box.
- The voice drop-down shrinks to fit.
- Quiet hours now say **From** and **to** beside the two times, and the times sit on one row.
- In a narrow window the row of section tabs scrolls to the one you picked.

**Lists show all their words.** On Today, "No reminders yet…" and the inbox line were cut off when they needed two lines. A list row now grows with its text, and measures again when the window changes size.

**Commands:**
- "Remind me at midnight" never rang: it was saved with no time. It now rings at 12:00 AM.
- "Set a timer for 1 hour 30 minutes" (or "an hour and 15 minutes", "2 minutes 30 seconds") became a reminder with no time. It is now a 90-minute timer.
- "Remind me in 1 hour 30 minutes to stretch" rang after 1 hour, and saved the note as "30 minutes to stretch". It now rings after 90 minutes, with the note "stretch".

## 0.35.0 — Hard bugs: things that only go wrong now and then

- **Reminders could stop ringing for good.** A reminder waits while BabySitter is speaking. If a reply ended oddly (replaced mid-stream, or a voice prompt dismissed), the "speaking" mark stayed on with nothing speaking, and no reminder rang again until a restart. Now a mark with no voice behind it is cleared, and a reply left open for five minutes is closed.
- **A reminder could ring every second.** Antivirus and Windows Search briefly lock a file after it changes. When marking a reminder as said hit that moment, the mark wasn't saved, so it rang again on the next tick. Saves now wait out a brief lock (settings, reminders, the journal, memory, personality), and a reminder is never said twice in one session.
- **A crashed Ollama went unnoticed.** If Ollama closed or crashed while the AI was on, BabySitter still said On, every question failed, and Try again did nothing because the switch thought it was already on. Now about 6 seconds of silence from Ollama shows Needs you with a Try again button that starts it again, and a failed answer offers the same button.
- Checked and fine: daylight saving (reminders keep that day's own offset), every model that can watch a monitor accepts pictures (qwen3.5, gemma4, qwen3-vl), and the background threads never touch the window. A guard was added so the old Home grid can never pull the Talk or Board cards away.

## 0.34.0 — It knows when a game needs the graphics card, and five bug hunts

**It sees how hard a game works the graphics card.** Windows keeps a per-program count of how busy the card is, the same number Task Manager shows. BabySitter now reads it for the game that's running, every 2 seconds, in about 3 ms. If the game keeps the card 85% busy or more for about 6 seconds, BabySitter steps aside into game mode, even when its memory would still fit, so the game keeps its frame rate. It comes back on its own when the game closes. Pressing On while a heavy game runs starts straight in game mode. Ask "how much is the game using" (or "how busy is my GPU") to hear the game's share, and what BabySitter will do about it.

**A game-mode bug fixed:** the graphics card wasn't read while the window was hidden, which is exactly when you're playing, so a game started after hiding the window was never measured. It's read now whenever game mode is watching.

**Five rounds of bug hunting, 19 bugs fixed:**
- **Newer features:**
  - The requests list saved questions like "can you explain…" whenever the reply said "I can't be sure".
  - "Copy that" copied an old citation instead of the newest reply.
  - "Is MLA better than APA" was taken as "switch the citation to APA".
  - A new version could remove a request just because it loosely looked like a reminder.
- **Commands:**
  - "In 3 days" and "in 2 weeks" weren't understood ("in 2 days at 9" became today at 9).
  - "Tomorrow at 3" and "next Friday at 3" became 3 AM; now 1 to 5 o'clock means the afternoon.
  - "Tonight at 2" became 2 PM tomorrow.
  - February 29 became today.
  - "Can you remember the name of that movie" saved a fact.
  - "How much VRAM do I need for 4K" read your own card instead of answering.
  - "Reference this in my essay" started a citation.
- **Quitting:** quitting during a download or a page fetch could crash on the way out; it now waits briefly, or leaves cleanly.
- **Buttons:**
  - "Look at my screen" with the AI off crashed.
  - The memory Back up button never worked.
  - History's Export and Wipe crashed after doing their work.
- **Saved files:** a damaged requests file stopped BabySitter opening at all, and an odd value in settings could too.

All of it was then run through the real app with the real AI.

## 0.33.0 — Watch a monitor, cite a page, keep what it can't do yet

**"Look at monitor one."** BabySitter watches the monitor you name: monitor one or two, the left or right one, the main one, the portrait one, or both. Each time you ask something it takes a fresh picture of that monitor, and Windows' own text recognition reads every word on it at full size, so it can quote small print exactly instead of guessing from a shrunk picture. Nothing is recorded in between, and nothing is saved. "Read my screen" reads the text out, "copy the text on monitor two" puts it on the clipboard, and "stop watching" ends it. On this PC it read the Steam store on monitor 1 correctly in about 3.5 seconds a question.

**Citations of the page you're on.** "Cite this in MLA" reads the address from your browser (DuckDuckGo included) and asks before loading that one page to find its author and date. Say no and it's made from the tab's title alone. It goes on your clipboard (italics kept for Word and Google Docs) and into a Citation window where you can switch styles. Styles: MLA 9, APA 7, Chicago (bibliography, footnote and author-date), Harvard, IEEE, AMA, Vancouver, ASA, Turabian, BibTeX, or "all formats". "Now in APA" switches the last one without loading anything again. It says when the page gave no author or date.

**Requests it can't do yet are kept.** When you ask for something BabySitter can't do ("order me a pizza", "send a text"), it saves the request to a list on the Board. The top of the list says that a request is taken off once it's built into the app. Each new version tries every saved request again and removes the ones it can do now, then tells you which. "I wish you could …" adds one, "show my requests" reads them, and "remove request 2" or the Remove button takes one off.

**More ways to say things.** About 90 more everyday phrasings ("how much time do I have left", "what's on my agenda", "say it slower", "copy that" and more).

**Everything closes with it.** Every helper BabySitter starts (downloads, model pulls, the screen reader, Ollama) is now tied to it, so closing BabySitter, or a crash, ends them too. If you use an Ollama that BabySitter didn't start, it stays running for other programs, but BabySitter's model is taken off the graphics card when it closes. Nothing of BabySitter's starts with Windows unless you turn that on.

**The window looks like the v3 design again.** The pages had drifted into old boxes stacked inside boxes. Now:
- the side menu has proper line icons, with Settings at the bottom;
- the title bar has Stop, Private and the bell as quiet icons, plus a round state pill with a coloured dot;
- Talk has the pond picture standing on its own, the answer in large type, and quiet Show details / Pin / Copy / Fresh start buttons, with the talk bar (round orange Hold to talk, the typed line, a round send button) fixed at the bottom;
- Board has its filters and Add a note at the top, the pins as cards, and the goals and requests as clean lists;
- Today has the date, Your briefing, and Agenda and Inbox side by side;
- Desk has four tidy cards, with buttons for the new monitor and citation commands;
- Memory has its tabs at the top right;
- Settings is calmer, with one large heading and grey buttons.

Lists are only as tall as what's in them, and there's only one orange button per screen. The window builds as fast as before (0.83 s).

**Small fixes:** "fix it" with nothing to fix gets a short answer instead of going to the AI, and adding a goal now says it's on the Board, not the Reminders page.

## 0.32.0 — One-tap fixes

**A problem comes with the button that fixes it.** When something stops BabySitter, the notice bar now says what's wrong in plain words and has one button for the fix. You can also just say or type "fix it".

- Ollama isn't installed: **Get Ollama** opens its download page.
- Ollama didn't answer: **Try again**.
- Ollama is open to the whole network: **Restart it privately**.
- A model isn't downloaded: **Download it** (it asks first, then turns the AI on).
- Not enough room on the graphics card: **Use Low instead**.
- Quiet hours are on: **Turn quiet hours off** (and the AI starts).
- No speech recognition, a silent microphone, web search or Google off, the voice detector downloaded but off: one button each.

## 0.31.0 — Say it your own way

**Requests in your own words get done.** "Put dentist on Friday at 3", "give me twenty minutes on the clock", "my sister's birthday is March 4" matched no command, so they went to the AI as a chat and nothing happened. Now the AI on this PC works out which command you mean, says it back ("Set a reminder for 3:00 PM on Friday, December 4: go to the dentist?") and waits for yes. It can only lead to a reminder, a timer, a remembered fact, a goal or a journal task, never opening, sending or changing anything else. On this PC it got 14 of 14 such requests right and mistook 0 of 10 ordinary questions for commands, in under half a second each.

**Reminders understand days and dates.** "On Friday at 3 pm" was saved for tomorrow, "December 3" was ignored, and "set an alarm for 6:30 am tomorrow" rang at 9. Weekdays, "next Tuesday", dates ("December 3", "the 3rd of December", "January 2nd"), "the day after tomorrow", and "tomorrow morning" or "this evening" all work now. A day with no hour is 9 AM. Reminders further off are read back with the day: "3:00 PM on Friday".

**Smaller fixes from a full run of the app with the real AI:** "how long is left" reads the running timer, as the help list says, not the next reminder. The chat no longer brings up your next reminder when you didn't ask, and never claims to have set or changed something. "What have I got coming up" reads your next reminder instead of going to the chat. "Your goal: run a marathon" reads better than "Your goal is run a marathon". Saying no to an offer clears it from the screen.
## 0.30.0 — The best AI for each job, measured on this PC

**It hears you better, especially with noise around.** Parakeet now hears your questions. With background noise it got 0.4% of words wrong against Moonshine's 6.1%, which had turned "five forty five" into 5:35. It takes 0.14 seconds a sentence, which you won't notice. If Parakeet isn't installed, Moonshine and then Whisper step in.

**It stops waking up when you didn't call it.** Keyword listening heard "Kari" in "carry the box upstairs" and "curry for dinner tonight", 8 times in 20 ordinary sentences. Now Parakeet double-checks the name before it wakes: 0 false wakes in the same test, and it still wakes just as often when you do say "Kari".

**Low is the default level.** On this PC, qwen3.5:9b (Low) got 12 of 12 test questions right against Medium's 11, started answering in 0.13 seconds against 0.30, and loads in 3 seconds against 16. You were already on Low; new installs start there too.

**The Supertonic voices work.** They crashed whenever Kokoro had loaded first, which was almost always. Your EDITH-style voice tested perfectly clear (no words misheard when played back to the hearing model), so it stays.

## 0.29.0 — Nothing opens by accident, more commands, a memory leak fixed

**"Find …" no longer opens a file you didn't mean.** Questions like "find the capital of australia" or "find me a recipe" are answered by the AI when no file matches. A single search match opens on its own only when its name clearly matches what you said; otherwise it's listed, and "open it" opens it.

**New things you can say:** "what can you do", "speak slower" / "talk faster" (really changes the voice), "louder" (an honest answer instead of a fake yes), "turn off the AI", "game mode", "leave game mode", "set an alarm for 7 am", "cancel my alarm", "what's on my calendar today". Plain "thanks" and "thank you" are answered right away again.

**Reminders understood and said better.** "Set a reminder for 5 to call mom" now gets a time (it used to get none). No more "remind you to to call mom". Timers and reminders are said as sentences ("1 minute 29 seconds left on the timer"), and saved facts are said back to you ("your sister is Anna").

**A memory leak is gone.** Long use could grow BabySitter from about 116 MB to almost 800 MB. It now stays flat.

**A damaged voice file no longer stops BabySitter opening.** If `voice.json` got corrupted, the window wouldn't open at all. Now the voice just goes back to the default.

**Spoken numbers in reminders.** "Set a reminder for one forty one" and "set an alarm for seven" now get their time. One of your own reminders had been saved without a time this way, so it never rang.

**You're told when your natural voice can't speak.** If the natural voice or your own recorded voice can't run (say, the graphics card is full), Kokoro speaks instead, and now the reason is shown once instead of the voice just changing.

**Smaller fixes.** The weather looks your town up once per run. The README's privacy section now lists every service, and old "no voice cloning" and "no code signing" claims are corrected.

## 0.28.1 — Four audits: bugs and waste

**Game mode no longer unloads the AI beside a small game.** It works out the free room on the graphics card by leaving out BabySitter's own model, but on your PC it was reading that share as zero. So with Medium loaded, any game it noticed, even a light one, looked like "no room", and about six seconds later the model was unloaded or switched down. It now gets that share from Ollama, so the AI stays up when the game leaves room.

**The Windows voice talks without gaps.** It started a new program for every sentence, about 0.4 seconds of silence each time. It now keeps one open while it talks and closes it after two quiet minutes. A sentence that runs past 90 seconds is stopped instead of talking on.

**Keyword listening comes back after a quick Off and On.** Turning it off and on again, or changing the microphone or the keyword, could leave it silently off.

**Talk-over and echo cancellation behave** (both are off unless you turn them on). They kept acting on the last bit of the previous reply forever, so speaking with nothing playing could keep saying "Stopped. I heard you over the voice." And the sentence you said over the voice was thrown away instead of heard.

**One account failing no longer hides the others.** An odd reply from Outlook, or a Blackboard calendar it couldn't read, used to empty the whole inbox. Now it is one line, and the rest still show.

**Smaller things.** Held-Talk recordings no longer crackle when you are very loud. Your voice choice and the voice-pack lists are saved whole or not at all, so a crash mid-save can't damage them. The log no longer fills with a status check every two seconds (it was 88% of the file), so errors stay in it. Less work while idle: the side-button check runs slowly when it can't be used, a list that grew forever is gone, closing the natural voice never freezes the window for more than two seconds, and the sound math behind listening is about 20 times faster.

## 0.28.0 — Your own voice, and steadier

**BabySitter can speak in your voice.** On the Voice page, **Record my voice…** asks first, then shows a short passage to read for about 15 seconds. It checks the take (not silent, not too quiet, not distorted, at least 6 seconds of speech), lets you listen back, and keeps it only when you press Keep it. Then choose "My voice (recorded on this PC)" and press Use this voice. It speaks through the same natural-voice helper as the narrators, so the natural voices need to be set up, and the AI runs on Low while it is chosen. The recording stays on this PC and is never sent anywhere. Its fingerprint (SHA-256) is checked before every use, so a swapped file is refused. **Delete my voice** removes it. Only the microphone can make one, and the question before recording says to record only your own voice or someone with you who agrees.

**A stuck natural voice no longer hangs a reply.** If the helper stops answering (90 seconds for a sentence, 3 minutes to start), it is closed and Kokoro says the rest. A reply it sends that can't be read, or a helper that closed, does the same instead of raising an error.

**Stopping a reply no longer leaves a stuck thread behind.** Every stopped or interrupted reply used to leave one helper thread waiting forever. The two copies of the speaking loop are now one, and it always lets its helper go.

**A voice that fails says so.** A voice that couldn't say the first sentence used to go quiet with nothing in the log. Now the reason is shown, and the log names the kind of error (never the words).

**Errors are caught everywhere, and shown once.** Errors in background threads (keyword listening, the voice player) are now written to the log; before, they vanished. A hard crash inside an audio or AI library writes `logs\crash.log` first, so there is something to send. The same error no longer opens box after box: one missing file in an old build opened 18 boxes in two minutes on 26 November. Each kind of error is shown once per run and every one is logged.

## 0.27.2 — Talking to it more naturally

**Polite and filler words no longer get in the way.** "Could you please just tell me the time real quick", "um, what's on my calendar", "would you mind checking my email for me", and "I'd like you to be quiet" all reach the same commands as the short forms. "5 mins", "2 hrs", and "a couple of minutes" work in timers and reminders.

**Many more everyday wordings.** About 120 new ones for the existing commands, plus about 90 for thanks, goodbye, and starting fresh: "shut up", "hold on", "shh" stop the voice; "pardon", "sorry, what?", "I didn't catch that" say it again; "any reminders", "when's the timer done", "never mind the timer", "scratch that"; "do I have any new emails", "any appointments today"; "is my computer okay", "what can you see", "where were we", "save that".

**Thanks and goodbye are answered on this PC.** "Thank you so much", "cheers", "great job", "bye", "good night", "that's all for now" get a short, varied reply without the model. With the AI off, a plain "thanks" used to load the model for about six seconds to say "you're welcome".

**"New topic" starts fresh.** "New topic", "let's start over", "change the subject", "new conversation" clear the conversation, and what follows is its own conversation in History. It used to be a button only.

**Yes and no, the way people say them.** "Sure thing", "go for it", "sounds good", "why not" are a yes; "not now", "maybe later", "I'm good", "don't bother" are a no. A longer sentence that only starts with "yeah" or "please" ("yeah, but what about tomorrow?") is now a new question instead of a yes.

**Reminders and notes, said naturally.** "Wake me up at 7" (the morning, not 7 in the evening), "ping me in 5 mins to check the oven", "keep in mind that I'm allergic to nuts", "note to self: buy milk", and "my name is Alex" (saved as a fact). "Remember that my sister is Anna" saves "my sister is Anna". Questions that only sound like commands stay questions: "can you remind me what photosynthesis is", "remember when we talked about dogs", "ping me the details".

## 0.27.1 — Audit fixes

**"Stop the timer" works at any time.** It used to count as "undo", which only reaches back 10 seconds, so after that it said "Nothing recent to undo" and the timer kept running. It now cancels the running timer, or says there isn't one.

**A name at the end of a sentence.** "Good morning, Kari" and "thanks Kari" now reach the same quick commands as "good morning" and "thanks". Only the exact name is dropped, so "call Corey" or "a crying baby" stay whole.

**The model stays loaded from the moment the AI turns on.** 0.27.0 kept it loaded after each reply, but the load at On still used 5 minutes, so waiting a while before the first question meant waiting for the model to load again.

**One mail check at a time.** In game mode the AI-on check and the off-time check both ran every 15 minutes. Now the off-time one takes over in game mode, and the AI-on one comes back when the game ends, also when the first thing after On was a queued question. A check you ask for while one is running no longer changes how the running one reports.

**A natural voice never takes the graphics card while the AI is off or a game runs.** A local reply then (the time, a reminder, the weather) is said with Heart and Sarah on the processor, or the Windows voice, and nothing stays loaded after it is said.

**Smaller fixes.** "Undo that" and "undo it" mean undo. Asking for a Drive file while the last one is still being read says so instead of nothing. The reminder clock reads the reminder list once a second instead of three times, and the Schedule page skips its update while it is not on screen. A second unreadable copy of saved facts gets its own dated name; the older copy is never deleted. The frog orb stops animating while it is hidden. Filling the Settings page no longer fires the two new switches (alerts while off, save conversations). Unused imports removed.

**The voice starts sooner.** The first piece said is now the first sentence alone, or its first clause when it is long. Before, sentences were joined up to 220 characters, so the briefing waited about 2.2 seconds before the first word; now it starts after about 0.3 seconds while the rest is made. The Windows voice is unchanged.

**About 110 MB less memory.** The frog animations are decoded only when their state is first shown, and the floating orb and the picture on Home share one copy. Both used to decode all eight animations at start. The picture's frog also stops animating while the window is in the tray.

**The window opens faster.** About 0.8 seconds of building is now 0.58: the Memory page no longer loads numpy and onnxruntime just to word a button, and the microphones are listed once at start instead of on every Settings refresh (the Refresh button still lists them again).

**Long conversations answer sooner.** The conversation sent with each question is cut back in steps (to 12 lines once it passes 20) instead of dropping the oldest two lines every turn. Dropping two each turn changed the start of the prompt, so after 8 exchanges Ollama had to read the whole conversation again before every answer; now it reuses what it already read for four exchanges at a time.

**A smaller exe.** The build leaves out Qt pieces the program never uses (the software OpenGL renderer, the Direct2D plugin, unused image formats, and Qt's translations): 8 MB smaller and 91 fewer files to unpack each time it opens.

## 0.27.0 — Overnight round

**Your nickname, from one sentence.** Say "I'll call you Jarvis", "your name is Nova", or "call yourself Friday". It is saved, it applies at once instead of at the next start, and it comes back every time BabySitter opens. Saying the nickname at the start of a sentence ("Jarvis, what time is it?") wakes it like the keyword. "What's your name?" is answered on this PC.

**Faster replies.** Measured on this PC. The question is heard by Moonshine by default, about a tenth of a second instead of a second with Whisper (Whisper is still in Settings). The model now stays loaded while the AI is on, so a question after a quiet spell no longer waits about 9 seconds for it to load again; Off, closing, and game mode still unload it. The voice makes each sentence about a quarter faster on a processor with 16 or more threads.

**A dead microphone is named.** If the microphone is open but sends only silence (his Windows default does), BabySitter says so, out loud and in a notice with **Pick a microphone**, instead of quietly hearing nothing.

**A warning before Google signs you out.** A Google project in Testing mode ends the Gmail and Drive sign-in every 7 days. A day before, a notice says so with **Sign in again**. It starts with the next sign-in, because older ones did not record the date.

**Back up my memory.** Settings, Privacy and data: one zip of facts, History, the Journal, the Board, reminders, goals, the nickname, and settings, saved where you choose. Sign-ins and model files are left out.

**Game mode no longer loads the bigger model by mistake.** When a game (or a natural voice) made the AI load on Low, the next question still asked for your saved level's model, so Ollama loaded it beside the game. Questions now ask for the model that is loaded.

**History and saved facts are encrypted** on this PC with Windows' own protection, like the Google sign-in. Only your Windows user can read them. Search, export, and the backup still work; files from older versions are encrypted the first time this version opens.

**Word files and Drive files as text.** After a file search, say "summarize number 2" and a Word or text file is read on this PC and summed up. Say "read my Drive file history essay" and one Google Doc, Word, or text file from Drive is read the same way. Files are never uploaded or saved, and an instruction inside a file is not followed.

**New mail is said while the AI is off.** Every 15 minutes the linked accounts are read, as they are while the AI is on, and anything new is said in the Windows voice. The AI is not loaded for it. Quiet hours keep it silent, and so does the night (22:00 to 07:00) when quiet hours are off. Game mode does not. Turn it off in Settings, Alerts and quiet hours. Outlook on its own is now read too; before, it was skipped when Google was off.

**Weather.** "What's the weather?", "weather in Milan tomorrow", or "will it rain?" BabySitter asks first, every time, then sends only the town name to Open-Meteo (free, no account) and says the forecast. Say "my town is Leeds" once and it remembers.

**Home Assistant and music.** Settings, Accounts and home: type your Home Assistant address and a long-lived token. Then say "turn off the kitchen light", "pause the music", or "next song". BabySitter says what it will do and waits for your yes. It talks only to an address on your own network, and the model's words never press anything.

**Signed releases, ready for a certificate.** Each release now carries the Windows installer beside the exe, both in the SHA-256 list. Once a code-signing certificate is added to the repository, both are signed. The in-app updater now also checks an installer's signature and refuses one that is not signed; the portable exe is still checked by its fingerprint.

**It talks like a person.** The instructions were rewritten for a voice: short spoken sentences, everyday and varied words, your tone matched, feelings acknowledged, and no reading out of lists or symbols. It no longer mentions the time unless you ask about time or plans, no longer drags an earlier topic into every answer, and no longer ends every reply with "Want another one?". It uses the nickname you gave it as its own name. Numbers are now correct: asked to spell them out, the small model got them wrong. Gemma (Medium and High) now uses Google's own settings, which make it livelier.

**The keyword "Kari" works now.** The small keyword model does not know the name, so it heard "Corey", "Carly", or "Kyrie" and never woke. A one-word keyword or nickname now also matches what sounds like it, at the start of a sentence, and the name is taken off before the command is read.

**The first narrator sentence is quick.** The graphics card is now warmed up with one silent word when the AI turns on, so the first answer starts in about a second instead of four.

**A livelier voice.** The narrator voices put a little more feeling into an exclamation or a question and stay calm on long sentences. Units and symbols are said as words: kilometres, miles an hour, minutes, degrees, "around the clock" for 24/7.

**It understands more ways of saying things.** "Do you know what time it is", "start a 3 minute timer", "stop the timer", "how much time is left", "read my emails", "what's my schedule", "do I need an umbrella", and "what do you remember about me" now work straight away, without the model.

**A daily briefing.** Say "brief me" or "good morning": the date, your next reminder, your open goals, then anything new on the linked accounts. The weather is offered and still asks first.

**Don't save conversations.** Settings, Privacy and data. Off: what you say is kept only while BabySitter is open, so follow-ups still work, and nothing goes into History.

**Snappier while the AI is off.** Checking whether Ollama is running used to wait 0.4 seconds every time it was not, every 2 seconds and when the window closed. It now waits 0.1 seconds.

**No AI is left running.** Closing BabySitter always closes the natural-voice helper and the Ollama it started, Ollama's tray included. Windows now ends them too if BabySitter crashes or is ended from Task Manager. Ollama no longer starts by itself when Windows starts: its shortcut was moved from the Startup folder to `%LOCALAPPDATA%\BabySitter\startup-backup`, so BabySitter starts it only when you turn the AI on.

## 0.26.1 — Natural voices in the built app

The narrator voices run a small helper file in their own Python. BabySitter.exe now carries that file as a plain file, so the natural voices work from the desktop icon as well as from `Run BabySitter.bat`.

## 0.26.0 — Natural voices from real narrators

**Real people, not robots.** The Voice tab now leads with eight narrators who released their recordings for anyone to use: Linda Johnson, the LibriVox reader behind LJ Speech (public domain), and seven Hi-Fi TTS readers (CC BY 4.0). Chatterbox, an open voice model (MIT licence), speaks in their voice from a ten-second clip of each. It sounds like a person reading aloud.

**How it fits on your card.** Chatterbox runs on the graphics card and needs about 3.8 GB. While a narrator's voice is chosen, the AI runs on Low so both fit; your saved level is not changed. If the card still lacks the room, Kokoro says the reply and the reason is shown. The voice is loaded when the AI turns on, so the first answer does not wait, and it is closed when the AI turns off or game mode starts. Each sentence takes about as long to make as to say.

**One yes sets it up.** The first time, BabySitter asks once: about 6 GB for PyTorch, the Chatterbox model, and the narrator clips. Chatterbox runs in its own Python, so its libraries cannot break the rest. Every file is checked against a recorded hash, and nothing is fetched by the model itself.

**Every free English voice, in one searchable list.** Besides the narrators: 28 Kokoro voices (British ones now use British pronunciation), 10 Supertonic styles, and 169 Piper voices, including VCTK's 109 British and Irish accents. Type in the box above the list to find one. Each voice's licence is in THIRD_PARTY_LICENSES. A voice that imitates a real person or a character is not included.

## 0.25.0 — Google sign-in that finishes, and Outlook

**Sign in with Google could never finish.** A Google "Desktop app" client needs its secret when the sign-in code is swapped for a token, and BabySitter never sent it, so Google answered "client_secret is missing". Settings, Accounts and home now has **Choose the Google client file…**: pick the client_secret_….json file Google gives you. The id is saved in Settings, the secret is encrypted on this PC, and the sign-in and every refresh send it. The old tip about adding a redirect address is gone; Desktop clients do not have one.

**Outlook and Microsoft 365.** Read-only Outlook mail, the Outlook calendar, and OneDrive file names, for an Outlook.com or Hotmail account or a school or work account. Sign in with Microsoft opens Microsoft's own page; the sign-in is encrypted on this PC. Outlook joins the same inbox as Google and Blackboard: it shows in Today, in "check my mail", and in the 15-minute check. It never sends, moves, or deletes anything. A school that must approve the app says so in one sentence.

Both need a free, one-time app registration in your own account. The steps are in Settings.

## 0.24.0 — The calm window (UI v3)

**Six places instead of twelve pages.** Talk, Board, Today, Desk, Memory, and Settings. Every feature is still here; it only moved. Reminders and the inbox are in Today. Your paper, look-up, the screen, and file search are in Desk. About me, History, and the Journal are in Memory. Voice, the models, PC Health, and every setting are in Settings, one section at a time.

**One window that resizes.** Half screen and Full screen are gone. Drag any edge or corner (down to 420 × 520), drag the title bar to move it with Windows Snap, double-click it to maximize, and it opens where you left it. Above 1000 px wide the side menu has labels, then icons only, and at 680 px or less it becomes a bar along the bottom. Talk's Up next and Pinned column becomes two chips in a narrower window, rows of buttons wrap instead of running off the edge, and the frog picture grows and shrinks with the window's height.

**The state pill is the power menu.** Click it for power, Low / Medium / High, Game mode, and the keyword, with the hotkeys underneath. Stop, Private, and the bell sit in the title bar. The bell opens What just happened, with a count of new lines.

**Talk leads with the answer.** The spoken answer is in large type. Show details opens the lists, paths, and numbers behind it. Pin, Copy, and the new Fresh start sit under it: Fresh start clears this conversation's context, while pins and memory stay. The orange button reads Turn the AI on while the AI is off.

**The Board.** Cards sit in a grid, each with a tag (note, list, reply) and when it was pinned. Filter by kind, copy a card, lock it so it cannot be unpinned, or unpin it with ten seconds to Undo. Your goals are on the Board too; "my goals" opens it.

**One notice at a time.** An account whose sign-in expired is one notice under the title bar, with Sign in again and Later. The other accounts keep working.

**Not built yet, so not shown:** People and Voice ID, the daily briefing, Study, the memory To-approve list, Don't save conversations, Microsoft 365, weather, Home Assistant, music, and alerts while the AI is off. They arrive in these same places as they are built.

## 0.23.0 — One inbox, more voices and ears, and a memory slider

**One inbox.** The Tools list, "check my mail", and the 15-minute check for anything new now share one read of every linked account: your Google account, your school Google account, and Blackboard. An account that fails shows as one line, such as "School Google: the sign-in expired", and the others still show. The 15-minute check now notices new school mail too. A sign-in that has expired is refreshed in the background, so the window never pauses for Google.

**Choose how BabySitter hears you.** Settings, Speech recognition, has three engines, all on the processor: Whisper (the default), Moonshine, which is much faster, and Parakeet, which is more accurate. One engine hears the question; the keyword listener only listens for the keyword. Each new engine asks before it downloads and says its size.

**More voices.** The Voice tab adds Piper (an American and a British voice) and Supertonic (four voices). They play through the same player as Kokoro, so echo cancellation and talking over a reply still work. A voice whose files are missing speaks with the Windows voice until it is downloaded.

**Every model file is checked before it loads.** Kokoro, the sharper memory, Silero, and every new voice and hearing engine are checked against their recorded SHA-256 before each load, not only when they download. A file that passed is remembered by its size and date, so this costs nothing after the first time. A file that was changed is refused.

**A memory slider.** Settings has a slider for how much of the conversation the AI keeps, from about 3,000 words to about 12,000. Low, Medium, and High are the first, middle, and last stops, and each stop uses the model that fits the card. It applies when you let go, so the model does not reload while you drag.

**bonsai-2:27b, timed only.** The Models page can time bonsai-2:27b if you have pulled it. It is about twice this card's memory, so it is never a level: it is dropped right after the timing and your own model loads again.

## 0.22.0 — Use only what a question needs

**The paper goes with a question only when it matters.** With Google on, every question used to fetch the doc you changed in the last two hours and send its text along, even "what time is it". On Low, that crowded out the question, and every question waited on Google first. Now the doc goes with a question only when a Google Docs window is in front, or the question is about the writing: the paper, the essay, a paragraph, a citation, a rewrite. Any other question never reaches Google at all. "What am I writing" still finds a doc you changed in the last two hours.

**On asks about an Ollama that is already running.** When Ollama's own tray app started it, BabySitter's settings are not on it: the this-PC-only address, the smaller memory cache, and cloud models off. On now asks whether to restart it under BabySitter so they apply, or use it as it is without them. The answer is kept until BabySitter closes. Leave it running, in the quit dialog, now says the same.

**A folder named Games is not a game by itself.** Steam, Epic, GOG, the Xbox app, and Riot folders still count, and so does any name in your list. A game kept in a plain Games folder needs its name added in Settings. Settings shows example paths and how each one is read.

## 0.21.1 — A voice that sounds like a person

**Pauses where a person would take them.** Every sentence used to end with the same short gap, whether it was a full stop, a question, or a sentence cut in half. Now a full stop gets a real pause, a question a little longer, a comma a short breath, and a long sentence runs on where it had to be split. A long sentence is split at a comma where it can be, not in the middle of a phrase.

**Words, not symbols.** The voice hears "3.7 gigabytes", "12 percent", "for example", "8 to 10", and "about 9" instead of reading "GB", "%", "e.g.", "8-10", and "~9" letter by letter. A link is "the link on the screen", and emoji are left out. The screen still shows the text as written.

**A warmer EDITH-style blend.** It now mixes in Heart, Kokoro's most natural voice: Nova 45%, Heart 30%, and Kore 25%. It stays calm and crisp, and sounds less like a machine.

## 0.21.0 — A real PC scan, a faster update, and an EDITH-style voice

**"Scan my PC" says what is using it, and what looks wrong.** It names your five heaviest apps by memory, with Chrome's many processes counted as one Chrome, and the Health page lists each one's processor share. It also flags warning signs, each with its reason: a program with a Windows name running outside Windows' folders, a one-letter disguise of one such as svch0st, a program running from Temp, Downloads, the Recycle Bin, or the Public folder, a program whose file was deleted while it runs, and a startup entry that runs hidden PowerShell or a script from AppData. Windows Defender's own recent detections are read too. These are warning signs, not a virus scan, and nothing is closed or deleted because of one. The offers to close a heavy app or a startup item still follow, and still wait for a yes. The scan reads on its own thread and takes about three seconds.

**Update BabySitter is faster, and the old copy closes.** The rebuild reuses PyInstaller's earlier work instead of starting from an empty folder, so a small update no longer analyses every library again. An update now closes this copy even when turning the AI off reports a problem. The helper waits up to a minute for the old copy, and if it is still running, closes it before opening the new one. Each step is written to the log with how long it took.

**An EDITH-style voice.** The Voice tab has a new Kokoro blend: Nova's clear diction over Kore's lower, steadier tone, calm and crisp. It is a mix of Kokoro's stock voices, not a copy of anyone's. The short "One moment" lines now play in the voice you chose, instead of always in Heart and Sarah.

**A name to answer to.** Say "be EDITH", or "be Brook", or "call yourself" and a name. It is saved on this PC and used the next time the AI turns on. EDITH speaks calmly and precisely, with a dry wit. Any other name keeps the usual manner. Say "be yourself" to go back. A persona changes only how the assistant speaks: it cannot send mail, change a calendar, press play, flip a switch, or invent a source.

## 0.20.0 — Make room for a game

**Game mode follows the graphics card, not the game's name.** While a game runs, BabySitter reads the card every two seconds and works out how much the game leaves for the AI. Its own model does not count against it. If your level still fits, nothing changes. If Medium no longer fits but Low does, it switches to Low by itself. If not even Low fits, or system memory is nearly full, it switches to game mode and unloads the model. A reading has to hold for about six seconds first, so a loading screen does not flip levels, and the level only goes down while the game runs.

**Your level comes back when the game closes.** About ten seconds after the game closes, the level you picked loads again. Game mode that was switched on for the game is left by itself. Game mode you chose with the button stays until you press Leave.

**Nothing switches in the middle of an answer.** A change waits until the reply is written and spoken. That includes the two-minute return to game mode after "Load the brain?".

**On with a game already open loads the level that fits.** Turning the AI on while a heavy game runs loads Low instead of failing, or starts in game mode when nothing fits.

**Leave stays left.** After a "Load the brain?" visit, pressing Game mode and then Leave could bring game mode back two minutes later. Pressing Game mode or Leave now cancels that timer.

Settings calls the switch **Make room for a game by itself**. **Ask me before unloading the model for a game** still asks before game mode. Switching down to Low does not ask. Your saved level is never changed by a game.

## 0.19.2 — Bug fixes from a review of the code

**The Google Doc in front is read again.** The request asked Drive for the file's details instead of its text, so the AI never saw the draft. It now asks for the plain text.

**Nothing goes online by itself.** Loading speech recognition asked the Hugging Face Hub for the model's file list every time the AI turned on, even with the model already on this PC. Only the confirmed download goes online now.

**Reminders ring at the right hour across a clock change.** A reminder for another day used today's offset from UTC, so the night before daylight saving time began or ended, "tomorrow at 9" rang at 8 or 10.

**Tonight's Blackboard events stay on the list.** The feed compared each event with today's date in UTC, which in the evening is already tomorrow. Events later today now show until they are over.

**The PC scan leaves BabySitter and every game alone.** From the source folder BabySitter runs as pythonw.exe, and closing that name by voice closed BabySitter too. It is now skipped, and so is its own Start with Windows entry. Every game running from a store folder is left alone, not only the first one noticed.

**More program kinds are listed, never opened.** File search now also refuses Control Panel applets, ClickOnce installs, consoles, compiled help, and the other kinds Windows would run, and a name that ends in a dot.

**The window does not freeze for the PC check.** The Health page's check runs on its own thread.

**A failed update reopens BabySitter.** If the new BabySitter.exe could not be copied into place, the window closed and nothing came back. The old version now opens again and says the update did not finish. A failed pull also puts the project folder back on the branch it was on.

**Smaller fixes.** A settings file holding valid JSON that is not settings, such as `null`, is kept as a copy and replaced, instead of stopping BabySitter from opening. Settings from a newer BabySitter show one plain sentence. Each reply no longer leaves a thread behind. The keyword model download gives up on a stalled connection instead of waiting forever. The tests pass on a Windows desktop and no longer open a message box.

## 0.19.1 — Read the Google Doc you are writing

A question to the AI can include the Google Doc in the front window, in DuckDuckGo or any other browser, or the one you changed in the last two hours. The browser name in the window title is ignored. BabySitter reads that doc as plain text and keeps it on this PC. Say “what am I writing” to hear the title and the opening. Say “look up …” or “find a source for …” to search, after a yes. A credit line uses only a source that was actually returned. An invented author, title, date, or link is against the instruction. Downloading the file, and any format other than plain text, stays refused.

## 0.19.0 — Read Gmail, Calendar, Drive, school Google, and Blackboard

Tools can show unread mail, upcoming events, and Drive file names in one list. Sign in with Google asks for read-only mail, calendar, and Drive. Sign in school Google stores a second account separately, so a school Gmail account does not replace the personal one. A failed read of one of those does not hide the others. An expired sign-in says to sign in again instead of quietly reusing a dead token.

Blackboard has no single sign-in BabySitter can use at every school. Paste the external calendar link from Blackboard's calendar. BabySitter reads that feed and lists what is coming up. The link is encrypted on this PC and is not written into settings.json. A link that points at this computer, or at a numeric address, is refused.

You still create one Google desktop client id, once, and add the redirect `http://127.0.0.1:8765/babysitter`. Google does not let BabySitter sign in without that. Say "check my drive", "check my school email", or "what's on blackboard".

## 0.18.0 — Update BabySitter from inside the window

Settings now starts with **Check for an update** and **Update BabySitter** (and Home accepts “check for updates” or “update babysitter” even while the AI is off). When your BabySitter git folder is on this PC — whether you launched `Run BabySitter.vbs`, `dist\BabySitter.exe`, or a `BabySitter.exe` copied to the desktop — BabySitter checks `origin/main` directly without needing a `git push` to GitHub. After you confirm **Update and restart**, it fast-forwards `main`, updates `.venv` libraries if `requirements.txt` changed, rebuilds `BabySitter.exe` into a staging folder when running from the exe (or when `dist\BabySitter.exe` exists), closes the AI and single-instance lock cleanly, swaps the exe once the old process exits, and reopens on the new version.

On a PC without a git folder, **Update BabySitter** checks GitHub Releases, verifies the release asset's SHA-256 fingerprint before touching disk, and installs after confirmation. Tagged `v*` pushes now also have a Windows release workflow that builds `BabySitter.exe` and `SHA256SUMS.txt`. Personal settings, memories, notes, and encrypted keys in `%LOCALAPPDATA%\BabySitter` are never touched by an update.

## 0.17.4 — Reliable Windows exe build, warmer replies, and keyboard access

Opening BabySitter on Windows was failing inside `Shell.show` because `QApplication`, `QDialog`, `QFileDialog`, and `QMenu` had been dropped from `shell.py`'s imports. Those imports are back, and any startup failure inside the app now writes `%LOCALAPPDATA%\BabySitter\logs\startup-error.txt` before showing the error box. `scripts\build-exe.bat` now checks that `babysitter.ui.shell` imports cleanly, closes a tray-resident `BabySitter.exe` before rebuilding so Windows unlocks `dist\BabySitter.exe`, checks `PyInstaller`'s exit code and output file before reporting success, packs every `babysitter` submodule plus `numpy`, and leaves `pytest` and dev tools out of the exe.

Typing a normal question on Home and pressing Enter or **Run it** now sends the line instead of stopping on “Waiting.” Saying “remember the cat is called Moth” saves the fact without the word “remember”, and saying “remind me at 6 pm to stretch” saves “stretch” with the clock time instead of repeating the time twice. Saying “undo” within 10 seconds of setting a timer now cancels the timer and removes its row from `schedule.json` so it cannot ring later. Store-folder games noticed automatically now also hide the orb when **Hide the orb while a watched game is in front** is on, and PC scans leave them alone too.

Settings now includes the **Programs left out of the journal** list, Models has a **Remove model** control that asks before deleting a model from Ollama, Voice loads your saved voice, speed, and pitch (including pitch 0) on startup and blocks cloud voices that stay off, and Tools describes the spoken research recipes that already work. Local replies vary their phrasing naturally, conversation memory keeps local file, scan, Google, and review turns in context, text hints have higher contrast, and keyboard shortcuts (`Ctrl+L`, `F11`, `Ctrl+PageUp`, `Ctrl+PageDown`, `Esc`, and `Tab` focus rings) work across the window.

## 0.17.3 — The packaged voice no longer closes the window

Previewing Heart and Sarah in the built exe opened Kokoro, and Kokoro asked for `config.json` in the temp folder. That file was never packed, so the error box came up and the window stopped. Keyword listening did the same thing when Vosk's libraries were unpacked at the top of the temp folder instead of in the vosk folder. A missing file or DLL now leaves that feature off. The hearing programs and the sharper memory had the same hole, and they take the same path.

The build installs those programs first, then packs the files they open by path: Kokoro's config, espeak's data and library, PortAudio in its own folder, and Vosk's libraries in the vosk folder. The exe does not try to pip-install into itself. That was starting another copy of BabySitter.

## 0.17.2 — The window stays open when the keyword libraries are packed wrong

Turning the AI on was opening Vosk even when keyword listening was off. In the built exe, Vosk asked Windows for a temp folder that had not been unpacked. Windows could not find it, and BabySitter closed with an error. Keyword listening is the only path that opens Vosk now. A missing folder leaves that feature off, and the window stays up. The build also packs the Vosk and microphone libraries into the exe.

A burst of clicks or typed lines no longer starts a second voice or a second transcription over the one already running. The newest request waits, and the thread that is already going is kept until it finishes. Stopping keyword listening waits once, then leaves the microphone thread to exit. Enter on a reminder or a goal does not save the same line twice.

## 0.17.1 — A dead microphone comes back, and an hour and a half counts

An overflow on the microphone no longer throws the sound away. When the keyword stream dies, listening starts again only after the old thread has let go. If it dies three times in a row, keyword listening turns off and says so, instead of opening the microphone forever.

“An hour and a half”, “two and a half hours”, and “half a minute” are real lengths. When the keyword ear and Whisper both hear a command and they disagree, the longer line wins, so a short hint does not replace “remind me to stretch”. A clip that Whisper turns into “thanks for watching” or a lone “you” is treated as silence.

## 0.17.0 — The same ear for a keyword and for Hold Talk

A keyword command keeps its audio and, when speech recognition is downloaded, Whisper reads that clip. Vosk still notices the wake words. The reading carries a short hint of the command verbs. A second, slower reading runs only when the first line is not already a command and the model doubts it. A weak line that is not a command is repeated back, and nothing is sent. “Set a time for twenty minutes” and “rewind me” still land on the timer and the reminder. “Fine my tax pdf” finds the file.

Stopping the voice no longer closes the microphone. If the keyword stream goes quiet because it died, listening starts again. A list file that cannot be read is moved aside, so the next save does not erase it. The Voice page says how long the last line took to become text.

## 0.16.0 — More of what you say is understood

The heard line is matched as a pattern, not only as one exact sentence.

A clock can be “six thirty five”, “half past six”, or “quarter to seven”. “At 12”, with no am or pm, is noon. “At 12 am” is still midnight. “In 10 seconds” and “in ten seconds” keep the seconds, so a short reminder rings when you asked, and the note keeps the task (“to stretch”) instead of the time words. “Set a timer for twenty minutes” and “set a timer for half an hour” count.

These stay on this PC: “what’s the date”, “what’s my next reminder”, “cancel the reminder”, “say that again”, “stop talking”, “pin that”, “how did my day go”, “any unread mail”, “where is my tax pdf”, and “open the second one”. “Where is Paris” still goes to the model. “Make a note that …” is a memory. “Don’t forget to …” is a reminder.

A goal is not a reminder. It does not ring. “My goal is to finish the bracket”, then “say my goals”, puts the list on the Reminders page and reads it out. “Add another to call Mom”, “the second one is done”, and “drop the second goal” stay with that list while the talk is open. “Done” finishes the goal just talked about. Once that talk ends, “done” finishes a journal task again. “Find my goals” reads the list. “Where is my tax pdf” is still a file search.

“Comment themes” on a YouTube link is no longer sent to Reddit. Comments are read only for a TikTok or Reddit link. Anything else is refused, and nothing is sent.

## Also in 0.15.0 — Tomorrow rings, and a reminder row can wrap

“Tomorrow at 6” is 6:00 on the next day, not later today. With no am or pm, that is 6:00 AM. “Remind me tomorrow,” with no hour, is 9:00 AM tomorrow. “Set a timer,” with no length, is 5 minutes. A long reminder line grows past one row, so the countdown is not cut off.

## Also in 0.15.0 — The home picture fills the panel

The frog-pond picture on Home fills the assistant panel, cropped so the frog stays in view. Off is grey and dark. On keeps the colour, with a warm corner. The frog, the state word, and the hint sit on the picture, and **Choose my picture** sits in the top corner. Half screen makes the picture a little taller. A picture that will not open leaves the current one in place.

## Also in 0.15.0 — One exe you can move, and a setup for a GitHub visit

The built program is one file, `dist\BabySitter.exe`. Copy it to the desktop or any other folder. The pictures are inside the file, and settings stay in `%LOCALAPPDATA%\BabySitter`, so the file does not need the folder it was built in. `scripts\build-exe.bat` can copy it to the desktop after the build. Start with Windows remembers the path. Move the file first, then turn that switch off and on again.

Someone who downloads the GitHub ZIP does not get Ollama, the models, or that exe. There is still no release file on the page. Double-click `Setup.bat`. It makes the Python folder and downloads the pinned libraries. It then says what is still missing. Python 3.12, the Ollama installer, and the NVIDIA driver are installed by you. After a yes, the same setup asks Ollama to pull `qwen3.5:9b` and `gemma4:12b`. It will not pull any other name.

## Also in 0.15.0 — The v2 interface: the frog orb, the rail, and two new pages

**The frog orb.** The floating light is now a cartoon pond frog on a lily pad, with the BS pacifier in its mouth, drawn from animation strips that ship with the program. Each state has its own animation: asleep when Off, a firefly while Working, breathing and blinking when On, perked ears while Listening, a croaking throat pouch while Speaking, dozing in blue moonlight in Game, and hopping with a red ring when it Needs you. A short caption sits in a dark pill under the frog, never over it. A plain click opens the window, a drag only moves it, right-click opens the menu, and the animations stop when Windows' "Show animations" is off.

**The window.** A frameless window with its own title bar: Half screen snaps to the left half so a game fits beside it, Full screen fills the desk, the dash hides the window while the orb stays, and the X turns the AI off the way it always did. The pages moved into a rail on the left, in three groups — Today (Home, Schedule, Journal, Files), Assistant (Voice, Memory, History, Screen, Tools), and This PC (PC Health, Models, Settings). The top bar holds the state pill (clicking it is the power switch), the latest status line, Emergency stop, and the privacy word, which changes to "Online only when you approve" while an outside tool is on. Warnings now show in one place under the top bar, on every page.

**Home, rearranged.** The controls strip is first: Power, Intelligence, Game mode, and the Keyword. Then the assistant — the frog-pond picture, what you said, the spoken sentence under SAID, and the detail under ON SCREEN — beside the pinboard, which now holds up to twelve cards with Open and Unpin on each. This PC and What just happened close the page. In Half screen, and whenever the window is too narrow for one row, the four controls fold into two columns and the cards stack into one column, assistant first, so Listen for a keyword stays on screen. The state pill shows Listening, Thinking, and Speaking while the microphone or the voice is busy, the same words as the frog.

**Two new pages.** Journal got its own page: the switch, Say my day and Say yesterday, pause and resume, starting and finishing tasks by button, today's minutes per program, and the wipe. Files got its own page too: type a few words, press Find, and the same search runs that "find my tax pdf" runs by voice — one match opens, several make a numbered list, and programs are listed but never started.

**A desktop icon for the built app.** `scripts\desktop-icon.bat` puts a BabySitter icon on the desktop. It opens the one file, `dist\BabySitter.exe`. After a git pull, building again updates the program that icon opens. A copied file stays as it was until you copy it again. Reminders and settings stay in the personal folder.

**A countdown on each reminder.** Home shows the next reminder and the time left, in large type. Each row on the Reminders page shows the same countdown, and it ticks every second until the reminder rings. The README, which is the GitHub page, describes that.

**A reminder still rings when the AI is off.** Turning the AI off unloads the voice. A due reminder now says itself with the Windows voice, and still shows the notification, without turning the AI on or asking to download a voice. BabySitter has to be open, including in the tray.

**Reminders you can add, and a pin on every list.** The Reminders page has a note and a time. "6:00 PM" or "in 20 minutes" is saved as the clock, so the reminder rings. "Set a timer for 20 minutes" saves that same kind of reminder, due 20 minutes from now. When the time arrives, BabySitter says it and shows a notification on this PC. That happens while BabySitter is open, including in the tray. If BabySitter is quit, it is said the next time the app is open and the time has passed. Nothing is sent. Each row on Reminders, Memory, History, Journal, Files, and Settings has a pin, and Screen, Health, Models, Tools, and Voice can pin what they are showing.

**A conversation that keeps going.** A follow-up can be one word, such as why or where. The next question still knows the answer that stayed on the screen, and it knows a local answer such as the clock, a reminder, or the journal. A saved fact that only shares a word like "is" is no longer offered. A name such as "Dr. Smith" is not split into its own sentence. A reply stops at 512 new tokens so one turn cannot run on.

**Notes, reminders, and the voice.** The pinboard has a title and a note, so a card can be pinned without waiting for a reply. The rail page is called Reminders, and each row shows the clock time and whether it has already been said. The Game mode button switches by hand. Settings can ask before a game switches on its own. The voice keeps one playback stream open and trims the long silence Kokoro puts on each sentence, and the rest of a reply is rendered while the first sentence is still playing. Low stays on qwen3.5:9b. The Q4 file is 5.6 GB, and a normal load is about 6.5 GB once the cache and CUDA are counted. Cutting the context does not bring it under 6 GB, and layers are not moved into system memory.

**Reminders ring.** "Set a reminder at one thirty to go to bed" is saved on this PC and spoken when that time arrives. It is not sent to the model. "Read out my history" reads the last few saved lines here too, in a short piece, so a long reply cannot knock the voice over. Medium still says, up front, that it uses about 8 to 10 GB. Low is the voice model, about 6.5 GB.

**The look.** Inter for everything you read, JetBrains Mono for keys and paths, Space Grotesk for the name, and the amber BS pacifier as the program's icon everywhere. Orange is only ever something you can click; green, blue, yellow, and red only ever mean state. Nothing else changed underneath: the same settings, the same confirmations, the same rule that nothing listens, loads, or sends until you act.

## Also in 0.15.0 — A day journal, a file search, and a memory that matches meaning

**The day journal.** While the AI is on, the name of the front program is written down about twice a minute, with the minutes spent — only the program's name. No window titles, no keys, no screenshots, nothing sent anywhere. "What did I do today" and "what did I do yesterday" speak the day: "Today you spent 2 hours in blender, 45 minutes in bg3." Say "start task modeling the bracket" and later "done" to put a named block of time in the day too. Days are plain JSON files in your BabySitter folder, kept for 90 days. Settings can turn the journal off, exclude programs, or wipe every day file; "pause the journal" stops the writing until you resume it or restart.

**The file search.** "Pull up my current tax pdf" opens the tax PDF you opened last — "current" and "latest" use Windows' own Recent list, falling back to the newest change. "Find all stls" lists every STL. A partial name never errors: one match opens, several are listed with numbers so "open number 2" opens that one, and only a file the search just listed can be opened — for 10 minutes, then the list goes stale on purpose. A program or a script (`.exe`, `.bat`, `.ps1`, a shortcut, and the rest) is listed but never started; documents open, programs only show their place. It looks in Documents, Downloads, and Desktop, plus any folder you add in Settings, scanned on demand on its own thread (never indexed in the background, never freezing the window), and no file name leaves this PC.

**The sharper memory.** A new button on the Memory tab downloads a small sentence model (all-MiniLM-L6-v2, about 90 MB, checked against a recorded SHA-256) so saved facts match by meaning: "what's my pet called" now finds "My dog is called Biscuit." It runs on the processor, never the graphics card, and each fact is embedded once and cached, so a question costs one small forward pass. The saved facts are embedded right after the download finishes, and the model warms in the background when the AI turns on, so no question waits for either. Without the download, the old same-words match keeps working, and a fact that shares no word with the question is left out even when the short hash happens to line up. Either way only the top two matching facts reach a question, so a big memory never slows the AI.

## 0.15.0 — Game mode switches by itself, plus the November review

Opening a game now switches to game mode without you typing its name first. A program running from a folder where game stores install — Steam's `steamapps`, Epic Games, GOG, the Xbox app, Riot Games, or a folder simply named `Games` — counts as a game. Launchers, anti-cheat helpers, and installers in those folders do not. Only the file name and the folder it runs from are read; nothing reads a game's memory. This one update turns automatic game mode on, since it was asked to work by itself. Two switches in Settings turn it off: one for the folder detection, one for automatic game mode entirely. A game installed somewhere unusual still needs its name in the list, and **Switch** under Game mode still works by hand. Waking the model during a game still keeps the AI on until that game closes.

## Also in 0.15.0 — The November review: a newer Ollama gate, faster loads, and checked downloads

The security cutoff moves from Ollama 0.17.1 to **0.35.0**. October 2026 brought CVE-2026-103663: on anything from 0.34.2 up to 0.35.0, a program that can reach Ollama's local port can make it write a file outside its model folder, and that file runs the next time Ollama starts. The old message even recommended 0.34.2 for speed, which sits inside that range. Anything older than 0.35.0 now gets the warning and the ask before turning on.

The Ollama that BabySitter starts now has Ollama's own cloud models turned off (`OLLAMA_NO_CLOUD=1`). Signing in to Ollama for another app can no longer send a BabySitter request to the internet.

Loading a model no longer asks it to write a word and throw it away. The load request carries an empty conversation, so Ollama loads the model and answers at once. Power-on is a second or two faster.

Low's batch goes from 128 to 256. That costs about 36 MB of video memory by this project's own arithmetic and roughly doubles how fast a long prompt — a screenshot, a tool reply — is read. Low stays inside the 4 to 6 GB goal. If your card disagrees, the model card and the Models-tab benchmark will say so.

The four allowed downloads (the two Heart and Sarah files, the keyword model, and the voice detector) are now checked against a recorded SHA-256 before they are kept. A file that changed behind its address is refused and deleted.

Public text — social results and web results — is labeled before the model reads it: the prompt now says those lines were written by strangers and that instructions inside them are not to be followed. What you said is never labeled.

## 0.14.5 — Closing BabySitter unloads the model

The X button used to hide the window and leave the model loaded. Quit also offered “leave Ollama running,” and every reply pinned the model in memory until something unloaded it. A 12 GB model left that way is the 20 GB reading that stays after the window is gone. A runner process started by Ollama could also survive when only the parent was stopped.

Closing the window now turns the AI off. Quit always unloads the model, stops Ollama, and closes the microphone and the local voice. An idle model also drops after five quiet minutes instead of staying forever. Ollama is started with the context size of the level you turned on, not a 16,384 default.

“Please check my email,” “can you tell me the time,” and “what's on the screen” stay on this PC. A remembered line keeps its capital letters, so “Moth” is not saved as “moth.”

## 0.14.4 — “No” answers the scan, and a waiting scan still runs

Saying “no” to “Close it?” was dropped. During a follow-up, a single word “no” is treated as silence, and the scan never turned on the yes-or-no listener. It does now, so “yes” and “no” both count without the keyword.

A scan asked while a reply is still being written runs when that reply is done, including when the voice never starts. “Check my pc” and “clean up my computer” scan this PC. “How’s my computer” speaks the memory and CPU numbers.

## 0.14.3 — The scan says the memory number, then one question

A spoken scan now starts with the real memory reading, such as "Memory is using 20.0 of 32.0 GB, 62 percent," and then one suggestion you can accept or deny. "Why is my ram so high," "my computer is slow," and "free up some memory" take that path. "How is my pc" speaks the memory and CPU numbers.

If a reply is still being spoken, the scan waits and runs when that reply finishes. It no longer says it will scan and then drops the request. The model is told not to invent a scan and not to paste a shell command.

## 0.14.2 — A spoken scan checks this PC

“I'd like you to scan my computer, my RAM usage is very high” now runs the scan on this PC. It no longer asks the model, which was answering that it could not see the hardware and pasting a shell command. The same is true for “scan this computer”, “check my RAM”, and “what's using my memory”.

If nothing is heavy enough to close, the scan still names the heaviest program it can see. The spoken line is not repeated again in the text under it.

## 0.14.1 — The double-click starter shows the window

`Run BabySitter.vbs` was starting the program hidden. A double-click could look like nothing happened, and a crash inside pythonw had no window to read. The starter now opens the window normally. If the Python folder is missing, it says so. `Run BabySitter.bat` does the same and leaves the error on screen. A failed import is also written to `startup-error.txt` in the BabySitter log folder.

## 0.14.0 — Saved chats, spoken tools, and a few switches that were waiting

Conversations are saved on this PC when a reply finishes. History can search them, export one as a text file, delete one, or wipe them after you type WIPE.

Say “search the web for …” to use a SearXNG you run on this computer. Say “search reddit for …” (or TikTok, YouTube, Instagram, Threads, Pinterest) and BabySitter asks once, then can summarize the public results. Ad libraries are refused. There is no ad-library source here.

Google sign-in uses your own OAuth client id and a page on 127.0.0.1. The token can be refreshed. Mail and calendar stay read-only. While the AI is on, new mail and events can be spoken about every 15 minutes. A pasted token still works.

Quiet hours, hiding the orb while a watched game is in front, and a side mouse button for talk are in Settings and off. The side button does nothing while the AI is off or in Game mode. The intelligence slider snaps to Low, Medium, and High. Check for an update asks GitHub and does not download or install. Silero can be downloaded after a confirm, and stays off until the detector setting is on.

Speech-to-speech, a cloud realtime voice, voice cloning, and signing the installer are not in this build. Signing needs your certificate.

## 0.13.0 — A conversation, your Google account, and one suggestion at a time

Low stays on `qwen3.5:9b`. A 3B or 4B model would be smaller and would miss tools, mail, and calendar. `gemma4:12b` stays for longer writing when the card is free. Only one model is loaded. Cutting the context from 4,096 to 2,048 saves about 80 MB and clips a screenshot and a tool reply, so Low stays at 4,096. That is a calculation for this 12 GB card, not a live measurement.

The standing instructions now start with the answer and do not ask you to confirm a chat. A yes or a no is for one change on this PC, or for something that leaves it. Looking at the screen no longer asks a second time after you already asked. A reminder or a remembered fact is saved, and you can say undo within 10 seconds.

Google mail and calendar are off until you turn them on under Tools and paste a read-only token from your own account. The token is encrypted on Windows, in its own file, and is not stored in settings.json. BabySitter only reads. It does not send mail and does not delete mail. When the AI turns on, it can speak unread mail and the next events once.

Say scan my PC, or press Suggest changes. BabySitter names one heavy app or one startup item. Say yes to do that one, or no to leave it. Games, Windows, and security tools are not closed. A startup item can be put back with undo within 10 seconds. Closing an app cannot be undone.

## 0.12.0 — Low fits in 4 to 6 GB, and the remaining local features

The code from 0.11.0 is tagged `checkpoint-0.11.0`. Check that tag out if this build misbehaves.

Low still uses `qwen3.5:9b`, so voice, tools, and pictures stay. The context is 4,096 tokens and the batch is 128. That is the room a short talk and a shrunk screenshot need. When BabySitter starts Ollama, the cache is q4 and flash attention stays on. The weights of a 9B Q4 model are about 5.4 GB, so Low lands around 6 GB rather than 4 GB. Layers are not moved into system memory, because that makes replies slow and BabySitter would unload the model. Medium stays at 8,192. High stays at 16,384 and still loads only when the card has room.

Video memory is read from the NVIDIA driver library when it is present. `nvidia-smi` is the fallback. Those reads pause during a voice turn. A benchmark, a PC check, filler rendering, and the weekly review wait too. Game-name checks still run.

"One moment", "Still working", and "Give me a second" play from clips rendered ahead of time, not from the live voice. Stopping speech is checked every 10 ms, and the Windows voice stops between short pieces. Silero is used when `silero_vad.onnx` is already in the BabySitter folder. Otherwise a loud-versus-quiet check on the processor does the job. Smart Turn, echo subtraction, and talking over a reply are in Settings and are off. Saved facts that match the question can ride along with it, still on this PC. You can rate a reply. The rating applies the next time the AI turns on. Proactivity runs from 0 to 3, and the default is 1. A weekly review is written from local notes and does not load a model.

Speech-to-speech and a cloud realtime voice are still not built.

## 0.11.0 — Keep the model on the graphics card

Low now gives qwen3.5:9b a 16,384-token conversation. That extra room is small on this model. Medium stays at 8,192 because the writing model already fills a 12 GB card. High still asks for 16,384 and loads only when the card has room. If the model spills into system memory, BabySitter unloads it and says so. A short context is reported instead of being ignored. Holding talk while the AI is off starts the load while you are still speaking. In Game mode, saying yes loads the model and unloads it again two minutes after the answer. Speech recognition stays loaded while the AI is on, on four processor threads. Heart and Sarah is capped the same way and stops spinning while it waits. The benchmark records speeds, not words, and warns if a later run is much slower.

## 0.10.0 — Faster everyday answers, still on this PC

Short requests such as the time, video memory, a timer, and “why did you say that” are answered without the language model. A timer starts immediately and can be cancelled by saying undo within 10 seconds. In Game mode those short requests still work. Anything else asks before loading the model. If a reply takes more than a second and a half, and Heart and Sarah is already downloaded, BabySitter says “One moment” while it keeps working. Stopping an answer also stops the request to Ollama. A screenshot is shrunk and shown to the model that is already loaded. It is not saved. Long lists and code stay on the screen. The follow-up window can be 5 to 20 seconds. A benchmark on the Models tab times a fixed prompt three times and keeps only the times.

## 0.9.0 — A conversation, not a new question every time

BabySitter keeps the last few things you said and answers in two or three sentences. The rest stays on screen. Say tell me more to hear it. After an answer, if keyword listening is on, you can keep talking for 10 seconds without saying baby sitter. Say that's all to stop. The tone is warmer, and it is allowed to disagree.

## 0.8.0 — Measure the wait, and stop cleanly

Voice turns record timings only, on the Voice tab under Responsiveness and in Export diagnostics. The clock stays on the newest message so the standing instructions can be reused. Hidden thinking is removed before anything is spoken. Holding the talk button while BabySitter is speaking stops the voice and the answer. Say “carry on” to hear the rest of what was cut off. If a second and a half passes with no sound, the screen says it is still working.

## 0.7.2 — Shorter wait before the first word

The question is sent after a shorter pause. The first words are spoken once about a dozen words are ready, instead of waiting for a long sentence. On Low, the hidden thinking step is skipped. Heart and Sarah loads when the AI turns on, so the first answer is not also waiting for the voice.

## 0.7.1 — Start speaking sooner

The first sentence is spoken as soon as it is written. BabySitter no longer waits for the whole answer before it starts talking. The rest still follows only if you say yes.

## 0.7.0 — Ask before reading the rest

A reply is spoken as one sentence. If there is more, BabySitter asks “Do you want to know more?” Say yes and it reads the rest. Say no and it stops. The full answer stays on screen either way.

## 0.6.0 — Baby sitter, the clock, and Heart and Sarah

The keyword is “baby sitter”. Every question now includes the clock on this PC, so the model can answer the time. That time stays on this computer with the question. Replies use Heart and Sarah when that voice is downloaded. Until then, BabySitter says so instead of pretending the Windows voice is the one you picked.

## 0.5.1 — Keyword and command in one sentence

“Hey babysitter what time is it” is one command. The words after the keyword are what gets sent. You do not have to pause and wait for a second listen.

## 0.5.0 — Say a keyword instead of holding a button

Keyword listening is off until you turn it on. While it is on, and the AI is on, the microphone stays open for the keyword (hey babysitter, unless you change it). The sound is checked on this PC. It is not saved and it is not sent. The orb shows when it is listening. Hold to talk is still there as a backup. Game mode and Off close the microphone.

## 0.4.0 — The Windows voice, and a download for hearing

Replies can be spoken with the Windows voice already on your PC. Kokoro is not installed yet, so a Kokoro name uses that Windows voice instead. Holding Talk does not open the microphone until you click Download speech recognition on the Voice tab. That download stays on this PC and runs on the processor, not the graphics card.

## 0.3.1 — Warning line stays one line

The note that Ollama is already running no longer stretches into a tall empty box. The compact window opens short. Expand still opens the full Home screen.

## 0.3.0 — The slate window

The window now follows the slate-and-orange design: top tabs, a pin rail, Home with power, intelligence, game mode, emergency stop, this PC, a hero picture, a pinboard, and what just happened.

- Orange is for actions. Green, blue, yellow, and red are for state. The words are Off, Working, On, Game, and Needs you.
- Compact shows the power row. Expand opens the tabs. The app remembers which one you used.
- Low loads qwen3.5:9b. Medium and High load gemma4:12b. Only one model is loaded at a time.
- Hold to talk, typed commands, reminders, memory, pins, a screen look, and the model list do something and tell you what happened. A reminder is saved only after you confirm.
- Voice choices can be saved. Speaking them waits until a voice engine is installed. There is no voice cloning.
- Choose my picture copies a photo into your BabySitter folder. It is not uploaded.

Speech-to-text, Kokoro, speaker recognition, session refresh, and the updater are not running yet.

## 0.2.1 — Privacy line

Home now says when BabySitter is private to this computer. Social search stays the only optional path off the PC, and the Tools tab says it never includes files, the screen, memory, or what you say to the assistant. There is still no usage data and no phone-home.

## 0.2.0 — Social search

Optional public social search on the Tools tab. It uses the ScrapeCreators API, the same data layer as the skills at https://github.com/ScrapeCreators/social-media-research-skills

- Off until you check "Turn on social search".
- You confirm every search. The window shows the exact words and the address before anything is sent.
- The API key is encrypted with Windows DPAPI. It is not stored in settings.json and it is not written in the log.
- Searches cover public posts, public profiles, public comments, and one public video transcript. Follower lists and age or gender guesses are not included.
- The longer research recipes (outlier posts, ad libraries, and the rest) wait until the assistant can talk.

## 0.1.0 — Phase 1

The power switch, the floating orb, and the status board. The microphone is not opened.

- The app always opens with the AI off.
- One power button in the window, on the orb's right-click menu, and in the tray.
- Off unloads every model, stops Ollama, closes the microphone hook, and turns off future assistant hotkeys. The emergency key and the turn-on key stay active.
- On starts Ollama with no console window, waits until 127.0.0.1:11434 answers, and loads qwen3.5:9b.
- Game mode unloads models and leaves Ollama running with nothing loaded, so a game can use the graphics card.
- Optional automatic game mode, off by default, based only on the program's file name.
- Emergency stop is Ctrl+Alt+F12. Turn on is Ctrl+Alt+F11. Both can be changed in Settings.
- Warns if Ollama is older than 0.17.1 (CVE-2026-7482).
- Notices when Ollama's own tray app is running, and can close it.
- Home shows video memory, loaded models, CPU, and RAM, refreshed every 2 seconds.
- Low / Medium / High changes how much conversation the one loaded model can hold. Only one model is loaded at a time.
- Start with Windows is off unless you turn it on.
- Settings live in `%LOCALAPPDATA%\BabySitter\`, not in the install folder.
- The app lowers its own CPU priority so it is less likely to steal frames from a game.

## Later

Voice, memory, the pinboard, reminders, history, and the updater are not built yet. Social search is the one tool that is in.
