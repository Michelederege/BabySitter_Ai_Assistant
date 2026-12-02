"""Voice command reliability simulation.

Every command BabySitter knows, said many ways (plain, polite, vague, niche),
each multiplied by how a spoken line really arrives: with or without the wake
word, with fillers, as different hearing engines write it (digits or words,
"p.m." or "PM" or "p m", punctuation or none). Each line goes through the same
steps a spoken line does: strip_wake -> match_quick_command (which retries
known mishearings) -> match_tool.

Outcomes per line:
  followed  - the right command, with the right time/length/words
  wrong     - a different command, or the right one with a wrong time (bad: it acts wrongly)
  missed    - went to the chat (harmless, but not followed; with the AI on, the
              "act on request" fallback may still catch reminders, timers, facts, goals, tasks)
For the "should stay chat" set, any command is a false trigger.
"""
import json
import random
import re
import sys
from collections import defaultdict
from datetime import datetime, timedelta

sys.path.insert(0, "src")  # run from the project folder
from babysitter.commands import match_quick_command  # noqa: E402
from babysitter.intents import match_tool  # noqa: E402
from babysitter.plugins.voice.keyword import strip_wake  # noqa: E402

random.seed(11)
NOW = datetime.now().astimezone()
CASES = []  # (intent, tier, phrase, expected kind(s), checks)


def add(intent, tier, phrases, kinds, **checks):
    kinds = kinds if isinstance(kinds, (set, tuple, list)) else {kinds}
    for p in phrases:
        CASES.append((intent, tier, p, set(kinds), checks))


# tier: common / casual / vague / niche
# ---------------- time and date ----------------
add("time", "common", ["what time is it", "what's the time", "tell me the time", "time please", "what time is it right now"], "time")
add("time", "casual", ["got the time", "what's the time now", "do you know what time it is", "how late is it", "what time we at"], "time")
add("time", "vague", ["time", "the time", "clock", "time check", "is it late"], "time")
add("time", "niche", ["what hour is it", "check the clock", "how late is it now", "what's the current time", "gimme the time"], "time")
add("date", "common", ["what's the date", "what day is it", "what's today's date", "what is the date today"], "time")
add("date", "casual", ["what day is it today", "what's today", "which day is it", "what month is it"], "time")
add("date", "vague", ["date", "today's date", "what day", "the date"], "time")
add("date", "niche", ["what year is it", "what's the date today please", "is it monday", "what day of the week is it"], "time")

# ---------------- timers ----------------
add("timer", "common", ["set a timer for 10 minutes", "set a 10 minute timer", "10 minute timer", "timer for 10 minutes", "start a timer for 10 minutes"], "timer", secs=600)
add("timer", "casual", ["can you set a timer for 10 minutes", "put a timer on for 10 minutes", "give me a 10 minute timer", "set me a timer for 10 minutes", "start a 10 minute timer"], "timer", secs=600)
add("timer", "vague", ["timer 10 minutes", "10 minutes timer", "timer for ten", "set a timer 10", "10 minutes please timer"], "timer", secs=600)
add("timer", "niche", ["countdown 10 minutes", "count down from 10 minutes", "start the clock for 10 minutes", "egg timer 10 minutes", "set a timer for ten minutes for the pasta"], "timer", secs=600)
add("timer_long", "common", ["set a timer for an hour and a half", "set a timer for 1 hour 30 minutes", "set a timer for 90 minutes"], "timer", secs=5400)
add("timer_long", "niche", ["set a timer for one and a half hours", "timer for an hour thirty", "set a timer for ninety minutes"], "timer", secs=5400)
add("timer_left", "common", ["how long is left on the timer", "how much time is left", "how much time is left on the timer", "check the timer"], "next_reminder")
add("timer_left", "casual", ["how long have i got", "how much longer", "time left", "how's the timer"], "next_reminder")
add("timer_left", "vague", ["how long", "is the timer done", "timer status", "how much time do i have"], "next_reminder")
add("cancel_timer", "common", ["cancel the timer", "stop the timer", "cancel my timer", "turn off the timer"], "cancel_timer")
add("cancel_timer", "casual", ["kill the timer", "get rid of the timer", "scrap the timer", "clear the timer"], "cancel_timer")
add("cancel_timer", "vague", ["stop timer", "no more timer", "forget the timer", "end the timer"], "cancel_timer")

# ---------------- reminders ----------------
add("remind_clock", "common", ["remind me at 6 pm to stretch", "remind me to stretch at 6 pm", "set a reminder for 6 pm to stretch", "remind me at 6pm to stretch", "remind me at six p.m. to stretch"], "remind", h=18, m=0, note="stretch")
add("remind_clock", "casual", ["can you remind me to stretch at 6 pm", "please remind me at 6 in the evening to stretch", "at 6 pm remind me to stretch", "remind me this evening at 6 to stretch", "could you remind me at 6 pm to stretch"], "remind", h=18, m=0, note="stretch")
add("remind_clock", "vague", ["remind me 6 pm stretch", "stretch at 6 pm remind me", "reminder 6 pm stretch", "remind me to stretch tonight at 6", "6 pm remind me to stretch"], "remind", h=18, m=0, note="stretch")
add("remind_clock", "niche", ["don't let me forget to stretch at 6 pm", "ping me at 6 pm to stretch", "nudge me at 6 pm to stretch", "give me a shout at 6 pm to stretch", "make sure i stretch at 6 pm"], "remind", h=18, m=0, note="stretch")
add("remind_rel", "common", ["remind me in 20 minutes to check the oven", "remind me to check the oven in 20 minutes", "in 20 minutes remind me to check the oven", "set a reminder in 20 minutes to check the oven"], "remind", mins=20, note="oven")
add("remind_rel", "casual", ["can you remind me in twenty minutes to check the oven", "remind me in like 20 minutes to check the oven", "remind me to check on the oven in 20 minutes please", "in twenty minutes remind me to check the oven"], "remind", mins=20, note="oven")
add("remind_rel", "vague", ["remind me in 20 to check the oven", "oven in 20 minutes remind me", "20 minutes remind me oven", "remind me about the oven in 20 minutes"], "remind", mins=20, note="oven")
add("remind_rel", "niche", ["ping me in 20 minutes about the oven", "tell me to check the oven in 20 minutes", "let me know in 20 minutes to check the oven", "buzz me in 20 minutes to check the oven", "check the oven in 20 minutes remind me"], "remind", mins=20, note="oven")
add("remind_day", "common", ["remind me tomorrow at 9 am to call the bank", "remind me to call the bank tomorrow at 9 am", "set a reminder for tomorrow at 9 am to call the bank", "remind me tomorrow morning at 9 to call the bank"], "remind", h=9, m=0, day=1, note="bank")
add("remind_day", "casual", ["can you remind me tomorrow at nine to call the bank", "tomorrow at 9 am remind me to call the bank", "remind me at 9 tomorrow morning to call the bank", "remind me first thing tomorrow at 9 to call the bank"], "remind", h=9, m=0, day=1, note="bank")
add("remind_day", "vague", ["remind me tomorrow to call the bank", "call the bank tomorrow remind me", "remind me to call the bank in the morning", "tomorrow remind me call the bank"], "remind", day=1, note="bank")
add("alarm", "common", ["set an alarm for 7 am", "wake me up at 7 am", "set an alarm for 7 am tomorrow", "wake me at 7 am"], "remind", h=7, m=0)
add("alarm", "casual", ["can you wake me up at 7 am", "alarm at 7 am", "i need an alarm for 7 am", "set my alarm for 7 am"], "remind", h=7, m=0)
add("alarm", "vague", ["alarm 7 am", "wake me 7 am", "7 am alarm", "get me up at 7 am"], "remind", h=7, m=0)
add("next_reminder", "common", ["what's my next reminder", "what reminders do i have", "what have i got coming up", "show my reminders"], "next_reminder")
add("next_reminder", "casual", ["any reminders", "what's on my plate", "what do i need to do", "list my reminders"], "next_reminder")
add("next_reminder", "vague", ["reminders", "what's next", "anything coming up", "what's coming up"], "next_reminder")
add("cancel_reminder", "common", ["cancel the reminder", "delete my reminder", "cancel my reminder", "remove the reminder"], "cancel_reminder")
add("cancel_reminder", "casual", ["stop the alarm", "turn off the alarm", "never mind the reminder", "forget the reminder"], "cancel_reminder")

# ---------------- memory and facts ----------------
add("remember", "common", ["remember my locker code is 4412", "remember that my locker code is 4412", "remember my locker code 4412"], "remember", note="4412")
add("remember", "casual", ["can you remember my locker code is 4412", "please remember that my locker code is 4412", "make a note that my locker code is 4412", "note that my locker code is 4412"], "remember", note="4412")
add("remember", "niche", ["don't forget that my locker code is 4412", "jot down my locker code is 4412", "keep in mind my locker code is 4412", "save this my locker code is 4412"], "remember", note="4412")
add("memories", "common", ["what do you remember about me", "what do you know about me", "what have you saved about me"], "memories")
add("memories", "casual", ["what do you remember", "what facts do you have", "tell me what you know about me"], "memories")

# ---------------- accounts ----------------
add("mail", "common", ["check my email", "read my email", "any new email", "check my inbox", "do i have any new emails"], "mail")
add("mail", "casual", ["any emails", "did i get any emails", "read me my emails", "what's in my inbox", "any new messages"], "mail")
add("mail", "vague", ["email", "emails", "inbox", "mail", "new mail"], "mail")
add("calendar", "common", ["check my calendar", "what's on my calendar", "what's my schedule", "what do i have today", "am i busy today"], "calendar")
add("calendar", "casual", ["do i have any meetings today", "what's on today", "anything on today", "what's on my schedule", "do i have anything today"], "calendar")
add("calendar", "vague", ["calendar", "schedule", "my day", "meetings"], {"calendar", "briefing", "journal_today"})
add("blackboard", "common", ["what's on blackboard", "check blackboard", "what's due on blackboard", "what assignments are due"], "blackboard")
add("blackboard", "casual", ["anything due", "what homework is due", "what's due this week", "any assignments due"], "blackboard")
add("school_mail", "common", ["check my school email", "read my school email", "any school emails"], "school_mail")
add("drive", "common", ["what's on my drive", "check my drive", "what files are on my drive"], "drive")
add("briefing", "common", ["brief me", "good morning", "catch me up", "give me my briefing", "daily briefing"], "briefing")
add("briefing", "casual", ["what did i miss", "fill me in", "what's my day look like", "morning", "what's up today"], "briefing")
add("weather", "common", ["what's the weather", "what's the weather like", "is it going to rain", "do i need an umbrella", "what's the weather tomorrow"], "tool:weather")
add("weather", "casual", ["how cold is it outside", "is it cold outside", "what's the temperature outside", "will it snow tomorrow", "is it sunny"], "tool:weather")
add("weather", "vague", ["weather", "forecast", "rain today", "how hot is it"], "tool:weather")
add("web", "common", ["look up ollama release notes", "search the web for cheap flights", "google cheap flights", "search online for cheap flights"], "tool:web")
add("web", "casual", ["can you look up cheap flights", "look up cheap flights for me", "search the internet for cheap flights", "web search for cheap flights"], "tool:web")
add("set_town", "common", ["my town is leeds", "i live in leeds", "set my town to leeds"], "tool:set_town")

# ---------------- this PC ----------------
add("health", "common", ["how is my pc", "how's my pc doing", "how is my computer", "pc status"], {"health", "scan"})
add("vram", "common", ["how much vram is free", "what's my vram", "how much video memory is free", "vram left"], "vram")
add("vram", "casual", ["how much graphics memory is free", "how much gpu memory am i using", "what's my video memory", "vram"], "vram")
add("scan", "common", ["scan my pc", "scan my computer", "why is my pc slow", "what's slowing down my pc"], "scan")
add("scan", "casual", ["my computer is slow", "why is my ram so high", "what's using all my ram", "check my pc for problems"], "scan")

# ---------------- voice and power ----------------
add("hush", "common", ["stop talking", "be quiet", "shut up", "quiet", "stop"], "hush")
add("hush", "casual", ["that's enough", "okay stop", "hush", "enough", "please stop talking"], "hush")
add("volume", "common", ["volume up", "louder", "turn it down", "speak louder", "turn the volume down"], "volume")
add("volume", "casual", ["can you speak up", "a bit quieter", "lower your voice", "talk louder", "volume down"], "volume")
add("speed", "common", ["talk faster", "speak slower", "slow down", "speed up", "talk slower"], "voice_speed")
add("speed", "casual", ["can you talk a bit slower", "you're talking too fast", "speak faster please", "slower please"], "voice_speed")
add("bye", "common", ["goodbye", "bye", "good night", "see you later", "goodnight"], "bye")
add("thanks", "common", ["thanks", "thank you", "thank you so much", "cheers", "thanks a lot"], "thanks")
add("power_off", "common", ["turn off", "turn yourself off", "turn off the ai", "switch off", "power off"], "power_off")
add("game_mode", "common", ["game mode", "start game mode", "turn on game mode", "switch to game mode"], "game_mode")
add("leave_game", "common", ["leave game mode", "exit game mode", "i'm done gaming", "load the brain"], "leave_game")
add("fresh_start", "common", ["fresh start", "start over", "new conversation", "forget this conversation"], "fresh_start")
add("repeat", "common", ["say that again", "repeat that", "what did you say", "come again", "pardon"], "repeat")
add("why", "common", ["why did you say that", "why", "how do you know that"], "why")
add("undo", "common", ["undo", "undo that", "never mind that", "cancel that", "scrap that"], "undo")
add("copy", "common", ["copy that", "copy that to my clipboard", "copy your answer", "copy the answer"], "copy")
add("pin", "common", ["pin that", "pin this", "pin it", "save that to the board"], "pin")
add("help", "common", ["help", "what can you do", "what can i say", "what commands are there"], "help")
add("update", "common", ["check for updates", "is there an update", "any updates"], "check_update")

# ---------------- desk ----------------
add("screen", "common", ["look at my screen", "what's on my screen", "what am i looking at", "can you see my screen"], "screen")
add("screen_text", "common", ["read the small text", "read my screen", "what does this say"], {"screen_text", "screen", "screen_read"})
add("cite", "common", ["cite this page", "cite this in apa", "make a citation for this page"], "cite")
add("draft", "common", ["what am i writing", "what's my essay about", "feedback on my draft"], {"draft"})
add("find", "common", ["find my tax pdf", "find the file called resume", "where is my dragon stl", "look for my essay docx"], "find")
add("open_number", "common", ["open number 2", "open the second one", "open number two", "open it"], "open_number")

# ---------------- journal, goals, persona, requests ----------------
add("journal_today", "common", ["what did i do today", "what have i done today", "how did i spend today"], "journal_today")
add("journal_yesterday", "common", ["what did i do yesterday"], "journal_yesterday")
add("task", "common", ["start task homework", "start a task called homework", "i'm starting homework"], "task_start", note="homework")
add("task_done", "common", ["done", "i'm done", "task done", "finished the task"], "task_done")
add("journal_pause", "common", ["pause the journal", "stop the journal", "resume the journal"], {"journal_pause", "journal_resume"})
add("goals", "common", ["what are my goals", "show my goals", "list my goals"], "goals")
add("goal_add", "common", ["add a goal run a marathon", "set a goal to run a marathon", "my goal is to run a marathon", "new goal run a marathon"], "goal_add", note="marathon")
add("persona", "common", ["call yourself jarvis", "be brook", "your name is jarvis", "be yourself"], "persona")
add("rate", "common", ["rate that shorter", "make your answers shorter", "shorter answers please", "that was too long"], "rate")
add("request_add", "common", ["i wish you could order pizza", "i wish you could cook"], "request_add")
add("requests", "common", ["what have i asked for", "show my requests"], "requests")
add("weekly", "common", ["weekly review", "do my weekly review"], "weekly")

# ---------------- should stay with the chat ----------------
CHAT = ["what's the capital of france", "who invented the telephone", "tell me a joke", "what is 12 times 13",
        "how do i make pancakes", "i'm feeling tired today", "what time zone is japan in", "how long do eggs take to boil",
        "remind me what a noun is", "what's the weather like on mars", "do you remember the titanic movie",
        "i remember when i was a kid", "the meeting is at 3 tomorrow", "my sister is coming at 6", "how do alarms work",
        "why is the sky blue", "can you remember the name of that movie", "how much vram do i need for 4k",
        "what's the best time to study", "write me a poem about frogs", "i'm done with this homework it's so hard",
        "what does open source mean", "translate hello into spanish", "be nicer", "be honest with me",
        "i'll be home at 7", "in 10 years i want to be a doctor", "the bus comes at 6pm", "stop being so formal",
        "what's a good timer app", "my mail is late today", "what's the weather been like this year",
        "is it cold in iceland", "how many minutes in an hour", "pin the tail on the donkey is a game",
        "copy what i say", "repeat after me hello", "help me write an email", "find out who won the game",
        "look at this from my side", "i need to remember to breathe", "what do you think of my schedule",
        "my goal in life is happiness", "remember when we went to paris", "turn off the lights", "open the pod bay doors",
        "game of thrones is good", "how do you start a new conversation with someone", "why do cats purr",
        "good morning america is on tv", "what is a calendar"]
for p in CHAT:
    CASES.append(("(stay chat)", "chat", p, {None}, {}))

if len(sys.argv) > 2:
    CASES.clear()
    exec(open(sys.argv[2], encoding="utf-8").read())

# ---------------- how a spoken line arrives ----------------
NUM = {0: "zero", 1: "one", 2: "two", 3: "three", 4: "four", 5: "five", 6: "six", 7: "seven", 8: "eight", 9: "nine", 10: "ten",
       11: "eleven", 12: "twelve", 13: "thirteen", 14: "fourteen", 15: "fifteen", 16: "sixteen", 17: "seventeen",
       18: "eighteen", 19: "nineteen", 20: "twenty", 30: "thirty", 40: "forty", 45: "forty five", 50: "fifty", 60: "sixty",
       90: "ninety"}


def words(n):
    if n in NUM:
        return NUM[n]
    if n < 100:
        return f"{NUM[n // 10 * 10]} {NUM[n % 10]}"
    return str(n)


def digits_to_words(text):
    text = re.sub(r"\b(\d{1,2}):(\d{2})\b", lambda m: f"{words(int(m.group(1)))} {words(int(m.group(2))) if m.group(2) != '00' else ''}".strip(), text)
    return re.sub(r"\b(\d{1,2})\b", lambda m: words(int(m.group(1))), text)


NUMWORD = r"(?:\d{1,2}(?::\d{2})?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)"


def meridian(text, am, pm):
    """Only an am/pm that follows a number: "am I busy" stays as it is."""
    text = re.sub(rf"\b({NUMWORD})\s*am\b", lambda m: m.group(1) + am, text)
    return re.sub(rf"\b({NUMWORD})\s*pm\b", lambda m: m.group(1) + pm, text)


QUESTION = {"what", "what's", "how", "is", "do", "did", "can", "any", "who", "why", "will", "am"}
ENGINES = {
    # as typed in the list
    "plain": lambda t: t,
    # Whisper style: capital, punctuation, digits, "p.m."
    "whisper": lambda t: meridian(t[:1].upper() + t[1:], " a.m.", " p.m.") + ("?" if t.split()[0] in QUESTION else "."),
    # Parakeet style: capital, PM in caps, full stop
    "parakeet": lambda t: meridian(t[:1].upper() + t[1:], " AM", " PM") + ".",
    # Moonshine / small-model style: lower case, numbers as words, "p m"
    "words": lambda t: meridian(digits_to_words(t), " a m", " p m"),
}
WAKE = ["", "kari ", "kari, ", "hey kari ", "okay kari "]
LEAD = ["", "", "", "um ", "so ", "okay ", "uh can you ", "hey ", "please "]
TAIL = ["", "", "", " please", " thanks", " for me", " real quick"]


def spoken_variants(phrase):
    out = set()
    for engine, fn in ENGINES.items():
        out.add((engine, fn(phrase)))
    for _ in range(6):
        engine = random.choice(list(ENGINES))
        line = random.choice(LEAD) + phrase + random.choice(TAIL)
        out.add((engine, random.choice(WAKE) + ENGINES[engine](line)))
    return sorted(out)


from babysitter.commands import strip_typed_name  # noqa: E402


def classify(line):
    # Said after the wake word: the name is heard loosely. Held button: exact name only.
    if re.match(r"^(?:hey |okay )?kari\b", line, flags=re.IGNORECASE):
        text = strip_wake(line, "kari") or line
    else:
        text = strip_typed_name(line, "kari")
    q = match_quick_command(text)
    if q is not None:
        return q.kind, q
    t = match_tool(text)
    if t is not None:
        return "tool:" + t.kind, t
    return None, None


def check(q, checks, line=""):
    if not checks:
        return True
    now = datetime.now().astimezone()
    want = checks.get("secs")
    if want is not None and getattr(q, "seconds", None) not in (want if isinstance(want, set) else {want}):
        return False
    if any(k in checks for k in ("h", "m", "day", "mins")):
        if not getattr(q, "when", ""):
            return False
        due = datetime.fromisoformat(q.when)
        if "h" in checks and due.hour != checks["h"]:
            return False
        if "m" in checks and due.minute != checks["m"]:
            return False
        if "day" in checks:
            days = (due.date() - now.date()).days
            # "In the morning" said between midnight and dawn is the morning about to
            # come, today's date. Only a line without "tomorrow" may land on today.
            # (Failed at 00:16 on 2 Dec 2026: the reader was right, the check was not.)
            coming_morning = (
                checks["day"] == 1 and days == 0 and now.hour < 5 and due > now
                and "tomorrow" not in line.lower() and "morning" in line.lower()
            )
            if days != checks["day"] and not coming_morning:
                return False
        if "mins" in checks and abs((due - now).total_seconds() / 60 - checks["mins"]) > 2:
            return False
    if "note" in checks and checks["note"] not in (getattr(q, "detail", "") or "").lower():
        return False
    return True


results = defaultdict(lambda: defaultdict(int))
tiers = defaultdict(lambda: defaultdict(int))
engines = defaultdict(lambda: defaultdict(int))
examples = defaultdict(list)
for intent, tier, phrase, kinds, checks in CASES:
    for engine, line in spoken_variants(phrase):
        got, q = classify(line)
        if tier == "chat":
            outcome = "followed" if got is None else "wrong"
        elif got in kinds and check(q, checks, line):
            outcome = "followed"
        elif got is None:
            outcome = "missed"
        else:
            outcome = "wrong"
        results[intent][outcome] += 1
        tiers[tier][outcome] += 1
        engines[engine][outcome] += 1
        if outcome != "followed" and len(examples[intent]) < 400:
            detail = "" if q is None else f" -> {got}" + (f" {getattr(q, 'detail', '')!r}" if getattr(q, "detail", "") else "") + (f" @{q.when[11:16]}" if getattr(q, "when", "") else "") + (f" {q.seconds}s" if getattr(q, "seconds", 0) else "")
            examples[intent].append(f"{outcome}: {line!r}{detail}")


def pct(d, key="followed"):
    total = sum(d.values())
    return 100.0 * d[key] / total if total else 0.0


def table(title, groups):
    print(f"\n{title}")
    print(f"  {'':22} {'lines':>6} {'followed':>9} {'missed':>8} {'wrong':>7}")
    for name, d in groups:
        total = sum(d.values())
        print(f"  {name:22} {total:6} {pct(d):8.1f}% {pct(d, 'missed'):7.1f}% {pct(d, 'wrong'):6.1f}%")


total = defaultdict(int)
for intent, d in results.items():
    if intent != "(stay chat)":
        for k, v in d.items():
            total[k] += v
print(f"{sum(sum(d.values()) for d in results.values())} spoken lines from {len(CASES)} phrasings")
table("Overall (commands only)", [("all commands", total)])
table("By how it was said", [(t, tiers[t]) for t in ("common", "casual", "vague", "niche")] + [("chat (no command)", tiers["chat"])])
table("By hearing engine style", sorted(engines.items()))
table("By command", sorted(results.items(), key=lambda kv: pct(kv[1])))
json.dump({k: v for k, v in examples.items()}, open(sys.argv[1] if len(sys.argv) > 1 else "voicesim-misses.json", "w"), indent=1)
