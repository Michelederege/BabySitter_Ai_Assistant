"""Everyday wordings through the command reader: 393 of them, with the right answer.

Found by the 0.35.2 phrase sweep. Each case is a sentence, the command it
should become (None: it goes to the chat), and for reminders and timers the
time or length it must have. "At 6pm" with no space, "on the 1st", and
"in 15 minutes remind me to..." were all wrong before the sweep.
"""

from datetime import datetime

import pytest

from babysitter.commands import match_quick_command, strip_typed_name
from babysitter.intents import match_tool

NOW = datetime.now().astimezone()
C = []


def case(phrase, kind, **checks):
    C.append((phrase, kind, checks))


# ---------- timers ----------
for p, s in [
    ("set a timer for 5 minutes", 300), ("timer for 10 minutes", 600), ("10 minute timer", 600),
    ("set a 20 minute timer", 1200), ("start a timer for 30 seconds", 30), ("set timer 15 minutes", 900),
    ("set a timer for an hour", 3600), ("set a timer for half an hour", 1800),
    ("set a timer for one hour and thirty minutes", 5400), ("set a timer for 1 and a half hours", 5400),
    ("set a timer for ninety seconds", 90), ("set a timer for 45 mins", 2700), ("5 min timer", 300),
    ("can you set a timer for 3 minutes", 180), ("please set a timer for twenty minutes", 1200),
    ("set a timer for 2 hours", 7200), ("timer 8 minutes", 480), ("set a timer for 25 minutes for the pasta", 1500),
    ("put a timer on for 12 minutes", 720), ("start a 1 minute timer", 60), ("set a timer for a minute", 60),
    ("set a timer for 4 minutes and 30 seconds", 270), ("countdown 5 minutes", 300),
    ("set an egg timer for 7 minutes", 420), ("give me a 15 minute timer", 900),
    ("set a timer for 1 hr", 3600), ("set a timer for 10 min", 600), ("set the timer for 6 minutes", 360),
    ("start timer for 2 minutes", 120), ("hey kari set a timer for 9 minutes", 540),
]:
    case(p, "timer", secs=s)
case("cancel the timer", "cancel_timer")
case("stop the timer", "cancel_timer")
case("cancel my timer", "cancel_timer")
case("turn off the timer", "cancel_timer")
case("get rid of the timer", "cancel_timer")
case("how long is left on the timer", "next_reminder")
case("how much time is left", "next_reminder")
case("how much time is left on my timer", "next_reminder")

# ---------- reminders with a clock ----------
case("remind me at 6 pm to stretch", "remind", h=18, m=0, note="stretch")
case("remind me to stretch at 6pm", "remind", h=18, m=0, note="stretch", nonote="6")
case("remind me at 7:30 am to take my pills", "remind", h=7, m=30, note="pills")
case("remind me tomorrow at 9 am to call the bank", "remind", h=9, m=0, day=1, note="bank")
case("remind me tomorrow morning at 8 to go running", "remind", h=8, m=0, day=1, note="running")
case("remind me at noon to eat lunch", "remind", h=12, m=0, note="lunch")
case("remind me at midnight to sleep", "remind", h=0, m=0, note="sleep")
case("remind me at 5 to call mom", "remind", note="mom")
case("remind me at half past 6 to cook", "remind", m=30, note="cook")
case("remind me at quarter to 9 to leave", "remind", m=45, note="leave")
case("remind me at 10:15 pm to lock the door", "remind", h=22, m=15, note="lock")
case("remind me to take the bins out tomorrow at 7 am", "remind", h=7, m=0, day=1, note="bins", nonote="tomorrow")
case("set a reminder for 3 pm to check the oven", "remind", h=15, m=0, note="oven")
case("set a reminder for tomorrow at 10 am dentist", "remind", h=10, m=0, day=1, note="dentist")
case("remind me on friday at 3 pm to submit the essay", "remind", h=15, m=0, note="essay")
case("remind me on december 3 at 9 am about the exam", "remind", h=9, m=0, note="exam")
case("remind me this evening at 7 to call dad", "remind", h=19, m=0, note="dad")
case("remind me tonight at 9 to water the plants", "remind", h=21, m=0, note="plants")
case("wake me up at 7 am", "remind", h=7, m=0)
case("set an alarm for 6:30 am", "remind", h=6, m=30)
case("set an alarm for 6:30 am tomorrow", "remind", h=6, m=30, day=1)
case("alarm at 7", "remind", m=0)
case("remind me at 8 o'clock to feed the cat", "remind", m=0, note="cat")
case("remind me at 4:45 to pick up the kids", "remind", m=45, note="kids")
case("can you remind me at 9 pm to brush my teeth", "remind", h=21, m=0, note="teeth")
case("please remind me at 11 am to email professor", "remind", h=11, m=0, note="professor")
case("remind me at 2pm tomorrow to go to the gym", "remind", h=14, m=0, day=1, note="gym")
case("remind me next tuesday at 10 to pay rent", "remind", m=0, note="rent")
case("remind me at 6 in the evening to stretch", "remind", h=18, m=0, note="stretch")
case("remind me at 7 in the morning to study", "remind", h=7, m=0, note="study")

# ---------- reminders, relative ----------
case("remind me in 10 minutes to check the laundry", "remind", mins=10, note="laundry")
case("remind me in an hour to call back", "remind", mins=60, note="call")
case("remind me in half an hour to stretch", "remind", mins=30, note="stretch")
case("remind me in 2 hours to move the car", "remind", mins=120, note="car")
case("remind me to drink water in 20 minutes", "remind", mins=20, note="water", nonote="20")
case("in 15 minutes remind me to stand up", "remind", mins=15, note="stand")
case("remind me in 1 hour 30 minutes to stretch", "remind", mins=90, note="stretch", nonote="30")
case("remind me in an hour and a half to eat", "remind", mins=90, note="eat")
case("remind me in five minutes to turn off the stove", "remind", mins=5, note="stove")
case("remind me in 3 days to renew my license", "remind", note="license")
case("remind me in a minute to check", "remind", mins=1)
case("remind me in 45 minutes about the meeting", "remind", mins=45, note="meeting")
case("remind me in twenty minutes to take the cake out", "remind", mins=20, note="cake")
case("set a reminder in 30 minutes to stretch", "remind", mins=30, note="stretch")
case("remind me in 2 hours and 15 minutes to leave", "remind", mins=135, note="leave")
case("remind me tomorrow to buy milk", "remind", day=1, note="milk")
case("remind me to call grandma tomorrow", "remind", day=1, note="grandma")
case("what's my next reminder", "next_reminder")
case("who are you", "my_name")
case("what reminders do i have", "next_reminder")
case("what have i got coming up", "next_reminder")
case("cancel the reminder", "cancel_reminder")
case("delete my reminder", "cancel_reminder")
case("cancel my reminders", None)  # only the next one would go: left to the chat

# ---------- time and date ----------
for p in ["what time is it", "what's the time", "whats the time", "time please", "tell me the time",
          "do you know what time it is", "what time is it right now", "got the time", "what's the time now",
          "could you tell me the time please", "hey kari what time is it", "the time", "what is the time",
          "what's the date", "what is today's date", "what day is it", "what day is it today", "what's today's date",
          "what is the date today", "what month is it", "what year is it", "which day is it"]:
    case(p, "time")

# ---------- PC, health, vram ----------
for p, k in [("how is my pc", "health"), ("how's my pc doing", "health"), ("check my pc", "scan"),
             ("how much vram is free", "vram"), ("what's my vram", "vram"), ("how much video memory is free", "vram"),
             ("how much video memory do i have", "vram"), ("scan my pc", "scan"), ("scan my computer", "scan"),
             ("what's slowing down my pc", "scan"), ("why is my pc slow", "scan"), ("run a pc scan", "scan")]:
    case(p, k)

# ---------- mail, calendar, accounts ----------
for p, k in [("check my email", "mail"), ("read my email", "mail"), ("read my emails", "mail"),
             ("any new email", "mail"), ("do i have any new emails", "mail"), ("did i get any emails", "mail"),
             ("check my inbox", "mail"), ("what's in my inbox", "mail"), ("any new mail", "mail"),
             ("check my calendar", "calendar"), ("what's on my calendar", "calendar"), ("what's my schedule", "calendar"),
             ("what do i have today", "calendar"), ("am i busy today", "calendar"), ("what's on my calendar tomorrow", "calendar"),
             ("do i have any meetings today", "calendar"),
             ("check my school email", "school_mail"), ("what's due on blackboard", "blackboard"),
             ("what's on my drive", "drive"), ("brief me", "briefing"), ("good morning", "briefing"),
             ("catch me up", "briefing"), ("give me my briefing", "briefing"), ("what did i miss", "briefing")]:
    case(p, k)

# ---------- voice, power, modes ----------
for p, k in [("shut up", "hush"), ("stop talking", "hush"), ("be quiet", "hush"), ("quiet", "hush"),
             ("hush", "hush"), ("that's enough", "hush"),
             ("talk faster", "voice_speed"), ("speak slower", "voice_speed"), ("slow down", "voice_speed"),
             ("speed up", "voice_speed"), ("talk slower", "voice_speed"),
             ("volume up", "volume"), ("louder", "volume"), ("turn it down", "volume"), ("speak louder", "volume"),
             ("turn the volume down", "volume"),
             ("goodbye", "bye"), ("bye", "bye"), ("good night", "bye"), ("goodnight", "bye"), ("see you later", "bye"),
             ("thanks", "thanks"), ("thank you", "thanks"), ("thank you so much", "thanks"), ("cheers", "thanks"),
             ("turn off", "power_off"), ("turn yourself off", "power_off"), ("turn off the ai", "power_off"),
             ("switch off", "power_off"),
             ("game mode", "game_mode"), ("i'm going to play a game", None), ("start game mode", "game_mode"),
             ("leave game mode", "leave_game"), ("exit game mode", "leave_game"), ("i'm done gaming", "leave_game"),
             ("fresh start", "fresh_start"), ("start over", "fresh_start"), ("new conversation", "fresh_start"),
             ("forget this conversation", "fresh_start"),
             ("say that again", "repeat"), ("repeat that", "repeat"), ("what did you say", "repeat"),
             ("come again", "repeat"), ("pardon", "repeat"),
             ("why did you say that", "why"), ("undo", "undo"), ("undo that", "undo"), ("never mind that", "undo"),
             ("copy that", "copy"), ("copy that to my clipboard", "copy"), ("pin that", "pin"), ("pin this", "pin"),
             ("help", "help"), ("what can you do", "help"), ("what can i say", "help"), ("what commands are there", "help"),
             ("check for updates", "check_update"), ("is there an update", "check_update"),
             ("look at my screen", "screen"), ("what's on my screen", "screen"), ("what am i looking at", "screen"),
             ("read the small text", "screen_text"), ("cite this page", "cite"), ("cite this in apa", "cite"),
             ("what am i writing", "draft"), ("weekly review", "weekly")]:
    case(p, k)

# ---------- memory, journal, files, persona ----------
case("remember my car is blue", "remember", note="car is blue")
case("remember that my sister's birthday is june 4", "remember", note="june 4")
case("remember i'm allergic to peanuts", "remember", note="peanuts")
case("what do you remember about me", "memories")
case("what do you know about me", "memories")
case("start task homework", "task_start", note="homework")
case("i'm starting my essay", None)
case("done", "task_done")
case("i'm done", "task_done")
case("finished", None)
case("what did i do today", "journal_today")
case("what did i do yesterday", "journal_yesterday")
case("pause the journal", "journal_pause")
case("resume the journal", "journal_resume")
case("find my tax pdf", "find", note="tax")
case("find the file called resume", "find", note="resume")
case("where is my dragon stl", "find", note="dragon")
case("open number 2", "open_number")
case("open the first one", "open_number")
case("summarize number 1", "summarize_number")
case("be brook", "persona", note="brook")
case("call yourself jarvis", "persona", note="jarvis")
case("be yourself", "persona")
case("rate that shorter", "rate", note="shorter")
case("make your answers shorter", "rate", note="shorter")
case("i wish you could order pizza", "request_add", note="pizza")
case("read my drive file essay", "drive_text", note="essay")

# ---------- outside tools ----------
for p, k in [("what's the weather", "tool:weather"), ("what's the weather like", "tool:weather"),
             ("do i need an umbrella", "tool:weather"), ("is it going to rain today", "tool:weather"),
             ("how cold is it outside", "tool:weather"), ("what's the temperature outside", "tool:weather"),
             ("weather tomorrow", "tool:weather"), ("will it snow tomorrow", "tool:weather"),
             ("look up ollama release notes", "tool:web"), ("search the web for cheap flights", "tool:web"),
             ("google how to fix a leaky tap", "tool:web"), ("search online for the best gaming mouse", "tool:web"),
             ("my town is leeds", "tool:set_town"), ("i live in manchester", "tool:set_town")]:
    case(p, k)

# ---------- should go to the chat (not a command) ----------
for p in ["what's the capital of france", "who invented the telephone", "how far away is the moon",
          "tell me a joke", "what is 12 times 13", "explain black holes", "how do i make pancakes",
          "what's a good name for a cat", "i'm feeling tired today", "can you help me with my essay",
          "what time zone is japan in", "search for the best gaming mouse", "what time does the sun set in summer", "how long do eggs take to boil",
          "how many hours are in a week", "what's the date of the moon landing", "remind me what a noun is",
          "what's the weather like on mars", "do you remember the titanic movie", "i remember when i was a kid",
          "what's a timer in python", "the meeting is at 3 tomorrow", "my sister is coming at 6",
          "how do alarms work", "why is the sky blue", "what do you think about cats",
          "can you remember the name of that movie with the robots", "how much vram do i need for 4k gaming",
          "what's the best time to study", "is it bad to sleep at midnight", "describe a sunset",
          "write me a poem about frogs", "what's the difference between ram and vram",
          "i'm done with this homework it's so hard", "how was your day", "summarize the french revolution",
          "what does open source mean", "what's the date format in the us",
          "translate hello into spanish", "play me something nice", "what is a reminder app"]:
    case(p, None)

# ---------- second batch ----------
for p, s in [("set a timer for sixty seconds", 60), ("set a timer for seventy five minutes", 4500),
             ("set a timer for 3 hours", 10800), ("timer for twenty five minutes", 1500),
             ("start a timer for 40 seconds", 40), ("set a 90 second timer", 90), ("set a timer for 100 minutes", 6000),
             ("count down from 10 minutes", 600), ("set a timer for 7 mins", 420), ("i need a timer for 4 minutes", 240),
             ("set a timer for 2 minutes please", 120), ("could you start a 30 minute timer", 1800),
             ("set a timer for five and a half minutes", 330), ("ok set a timer for eleven minutes", 660),
             ("set a timer for an hour and 20 minutes", 4800), ("set a timer for 1 hour and 5 minutes", 3900)]:
    case(p, "timer", secs=s)
case("remind me at 6pm to stretch", "remind", h=18, m=0, note="stretch", nonote="6pm")
case("remind me to stretch at 6pm", "remind", h=18, m=0, note="stretch", nonote="6pm")
case("remind me at 9am tomorrow to call the doctor", "remind", h=9, m=0, day=1, note="doctor")
case("remind me at 11:30pm to go to bed", "remind", h=23, m=30, note="bed")
case("remind me at 7AM to run", "remind", h=7, m=0, note="run")
case("remind me at 8 p.m. to call", "remind", h=20, m=0, note="call")
case("remind me at 8p.m. to call", "remind", h=20, m=0, note="call")
case("remind me on the 1st at 9am to pay rent", "remind", h=9, m=0, note="rent", nonote="1st")
case("remind me to pay rent on the 1st", "remind", h=9, m=0, note="rent", nonote="1st")
case("remind me on the fifteenth to renew", "remind", note="renew")
case("remind me in 15 minutes to stand up", "remind", mins=15, note="stand")
case("in 10 minutes remind me to check the oven", "remind", mins=10, note="oven", nonote="minutes")
case("tomorrow at 9 am remind me to call mom", "remind", h=9, m=0, day=1, note="mom")
case("at 5 pm remind me to leave work", "remind", h=17, m=0, note="leave")
case("remind me in 30 mins to stretch", "remind", mins=30, note="stretch")
case("remind me in 1 hour to check the mail", "remind", mins=60, note="mail")
case("remind me in an hour and 15 minutes to move", "remind", mins=75, note="move")
case("remind me the day after tomorrow to return the book", "remind", day=2, note="book")
case("remind me in 2 days at 3 pm to call", "remind", h=15, m=0, day=2, note="call")
case("remind me next week to clean the car", "remind", note="car")
case("remind me at 10 tomorrow morning to work out", "remind", h=10, m=0, day=1, note="work out")
case("remind me tomorrow afternoon at 2 to go shopping", "remind", h=14, m=0, day=1, note="shopping")
case("remind me at 3:15 pm to pick up the parcel", "remind", h=15, m=15, note="parcel")
case("remind me at 12:45 to eat", "remind", m=45, note="eat")
case("remind me about the dentist tomorrow at 10 am", "remind", h=10, m=0, day=1, note="dentist")
case("set a reminder to call john at 4 pm", "remind", h=16, m=0, note="john")
case("set a reminder for 8 am tomorrow", "remind", h=8, m=0, day=1)
case("remind me in 3 hours to take medicine", "remind", mins=180, note="medicine")
case("wake me up tomorrow at 6:45", "remind", m=45, day=1)
case("set an alarm for 7 tomorrow morning", "remind", h=7, m=0, day=1)
case("set an alarm for 5:30am", "remind", h=5, m=30)
for p, k in [("how much graphics memory is free", "vram"), ("how much gpu memory am i using", "vram"),
             ("vram left", "vram"), ("how much vram is free", "vram"), ("what's my video memory", "vram"),
             ("what's slowing down my computer", "scan"), ("my computer is slow", "scan"), ("why is my ram so high", "scan"),
             ("what's using all my ram", "scan"),
             ("any meetings today", "calendar"), ("what meetings do i have today", "calendar"),
             ("what's due this week", "blackboard"), ("what assignments are due", "blackboard"),
             ("what did i miss", "briefing"), ("fill me in", "briefing"),
             ("turn on game mode", "game_mode"), ("switch to game mode", "game_mode"),
             ("copy your answer", "copy"), ("shorter answers please", "rate"), ("make your answers longer", "rate"),
             ("what's the weather like today", "tool:weather"), ("is it cold outside", "tool:weather"),
             ("google best pizza near me", "tool:web"), ("search the internet for train times", "tool:web"),
             ("thanks kari", "thanks"), ("good morning kari", "briefing"), ("night night", "bye"),
             ("stop", "hush"), ("never mind", None), ("cancel that", "undo"),
             ("what's the time in tokyo", None), ("how many minutes are in a day", None),
             ("find the area of a circle with radius 3", "find"), ("find the meaning of life", "find"),
             ("find my resume", "find"), ("find the pdf called taxes", "find"), ("look for my essay docx", "find"),
             ("the bus comes at 6pm", None), ("i have a test on the 1st", None),
             ("my brother is 15 minutes away", None), ("timers are useful", None),
             ("what should i cook tonight", None), ("can you remember things", None),
             ("i'll be home at 7", None), ("in 10 years i want to be a doctor", None),
             ("tell me about the second world war", None), ("what's 15 percent of 80", None)]:
    case(p, k)


def check(q, checks):
    problems = []
    if "secs" in checks and q.seconds != checks["secs"]:
        problems.append(f"seconds {q.seconds} != {checks['secs']}")
    due = None
    if any(k in checks for k in ("h", "m", "day", "mins")):
        if not q.when:
            return ["no time saved (never rings)"]
        due = datetime.fromisoformat(q.when)
        if due <= NOW:
            problems.append(f"time {due:%a %H:%M} is in the past")
    if "h" in checks and due.hour != checks["h"]:
        problems.append(f"hour {due.hour} != {checks['h']}")
    if "m" in checks and due.minute != checks["m"]:
        problems.append(f"minute {due.minute} != {checks['m']}")
    if "day" in checks and (due.date() - NOW.date()).days != checks["day"]:
        problems.append(f"day +{(due.date() - NOW.date()).days} != +{checks['day']}")
    if "mins" in checks:
        gap = (due - NOW).total_seconds() / 60
        if abs(gap - checks["mins"]) > 2:
            problems.append(f"in {gap:.0f} min != {checks['mins']}")
    detail = (getattr(q, "detail", "") or "").lower()
    if "note" in checks and checks["note"].lower() not in detail:
        problems.append(f"note {detail!r} lacks {checks['note']!r}")
    if "nonote" in checks and checks["nonote"].lower() in detail.split():
        problems.append(f"note {detail!r} still has {checks['nonote']!r}")
    return problems



# "Find the derivative of x squared" searches files first and goes to the chat
# when nothing matches: see test_nothing_opens_by_accident.py.


def classify(phrase):
    # The window drops the exact name before reading (Shell._on_command).
    phrase = strip_typed_name(phrase, "kari")
    q = match_quick_command(phrase)
    if q is not None:
        return q.kind, q
    t = match_tool(phrase)
    if t is not None:
        return "tool:" + t.kind, t
    return None, None


@pytest.mark.parametrize("phrase,kind,checks", C, ids=[c[0] for c in C])
def test_everyday_wording(phrase, kind, checks):
    global NOW
    NOW = datetime.now().astimezone()
    got, q = classify(phrase)
    assert got == kind, f"{phrase!r} became {got}" + (f" ({getattr(q, 'detail', '')!r})" if q is not None else "")
    if q is not None and checks:
        assert check(q, checks) == []


def test_a_typed_name_is_dropped_only_when_exact():
    assert strip_typed_name("Hey Kari, what time is it?", "kari") == "what time is it?"
    assert strip_typed_name("thanks Kari", "kari") == "thanks"
    assert strip_typed_name("Carly said hi", "kari") == "Carly said hi"
    assert strip_typed_name("Kari", "kari") == "Kari"
    assert strip_typed_name("what time is it", "") == "what time is it"
