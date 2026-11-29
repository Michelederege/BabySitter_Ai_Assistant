"""Small requests answered on this PC without the language model."""

from __future__ import annotations

import re
from dataclasses import dataclass
from datetime import date, datetime, timedelta


@dataclass(frozen=True)
class QuickCommand:
    kind: str
    speech: str = ""
    detail: str = ""
    seconds: int = 0
    when: str = ""


# The polite and filler words people wrap around a request. "Could you
# please just tell me the time real quick" is "tell me the time". Each is
# taken off the front or the end, one at a time, until none is left.
_LEAD = re.compile(
    r"^(?:hey there|hey|hi|hello|yo|okay|ok|alright|all right|so|um+|uh+|er+|right|"
    r"baby\s*sitter|please|"
    r"(?:can|could|would|will) you(?: please)?(?: just)?|"
    r"(?:can|could) i get you to|are you able to|would you be able to|"
    r"i (?:want|need) you to|i'?d like you to|i would like you to|"
    r"do me a favou?r and|go ahead and|just|quickly|quick)\b[\s,]*",
    re.IGNORECASE,
)
_TRAIL = re.compile(
    r"[\s,]*(?:please|thanks|thank you|for me|real quick|quickly|right now|"
    r"if you can|if you could|if you don'?t mind|when you get a chance|for a sec(?:ond)?)\s*[.!?]*$",
    re.IGNORECASE,
)


def strip_lead(text: str) -> str:
    """Drop the openers and closers around a request ("could you please ...
    for me"). The words that were asked for stay, capital letters included.
    """
    raw = (text or "").strip()
    previous = None
    while raw and previous != raw:
        previous = raw
        mind = _MIND.match(raw)
        if mind:
            # "Would you mind telling me the time" asks for "tell me the time".
            rest = raw[mind.end():]
            first, _, after = rest.partition(" ")
            plain = _GERUNDS.get(first.lower())
            raw = f"{plain} {after}".strip() if plain else rest
            continue
        raw = _LEAD.sub("", raw, count=1).strip()
        raw = _TRAIL.sub("", raw).strip()
    return _unit_words(raw)


_MIND = re.compile(r"^(?:would|do) you mind\s+", re.IGNORECASE)
_GERUNDS = {
    "telling": "tell", "checking": "check", "reading": "read", "setting": "set", "reminding": "remind",
    "starting": "start", "pinning": "pin", "saying": "say", "repeating": "repeat", "finding": "find",
    "looking": "look", "opening": "open", "cancelling": "cancel", "canceling": "cancel", "stopping": "stop",
    "scanning": "scan", "summarizing": "summarize", "summarising": "summarise", "making": "make",
    "noting": "note", "remembering": "remember", "giving": "give", "putting": "put", "showing": "show",
}


# "5 mins", "2 hrs", "30 secs", and "a couple of minutes", said as the
# words the clock readers know. Only after a number, so a name like Min stays.
_COUNT_WORD = (
    r"(?:\d+|a|an|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|"
    r"fifteen|twenty|thirty|forty|forty five|fifty|sixty|ninety)"
)
_UNIT_SHORT = (
    (re.compile(rf"\b({_COUNT_WORD})\s*mins?\b", re.IGNORECASE), r"\1 minutes"),
    (re.compile(rf"\b({_COUNT_WORD})\s*hrs?\b", re.IGNORECASE), r"\1 hours"),
    (re.compile(rf"\b({_COUNT_WORD})\s*secs?\b", re.IGNORECASE), r"\1 seconds"),
    (re.compile(r"\ba couple(?: of)? (minutes|hours|seconds)\b", re.IGNORECASE), r"two \1"),
    (re.compile(r"\ba few (minutes|seconds)\b", re.IGNORECASE), r"three \1"),
)


def _unit_words(text: str) -> str:
    for pattern, replacement in _UNIT_SHORT:
        text = pattern.sub(replacement, text)
    return " ".join(text.split())


def _tail(original: str, label: str) -> str:
    match = re.search(rf"\b{re.escape(label)}\b\s*(.*)$", original, flags=re.IGNORECASE)
    if not match:
        return ""
    return match.group(1).strip(" .,")


def strip_typed_name(text: str, name: str) -> str:
    """A typed line without the assistant's name at its start or end.

    Spoken lines lose the name in keyword.strip_wake, which also matches
    sound-alikes. Typed text is exact, so only the name itself is dropped:
    "Carly said hi" stays whole when the name is Kari.
    """
    name = " ".join(str(name or "").split())
    text = (text or "").strip()
    if not name:
        return text
    named = re.match(
        rf"^(?:(?:hey|hi|hello|ok|okay)[\s,]+)?{re.escape(name)}\b[\s,.!:;-]*(?=\S)", text, flags=re.IGNORECASE
    )
    if named:
        text = text[named.end():]
    ending = re.search(rf"(?<=\S)[\s,]+{re.escape(name)}\W*$", text, flags=re.IGNORECASE)
    if ending:
        text = text[: ending.start()]
    return text


_NUMBER_WORD = (
    r"(?:\d{1,2}(?::\d{2})?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|"
    r"[a-z]+teen|twenty|thirty|forty|fifty|o'?clock)"
)
_TIME_HINT = re.compile(
    r"\b(?:\d|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fifteen|twenty|thirty|forty|"
    r"noon|midnight|tomorrow|tonight|morning|afternoon|evening|minutes?|mins?|hours?|am|pm|"
    r"monday|tuesday|wednesday|thursday|friday|saturday|sunday|o'?clock|later)\b"
)


def spoken_forms(text: str) -> str:
    """How hearing engines write a time, put the way the readers expect it.

    "seven a m" became 7 PM (the "a m" was not read), "in like 20 minutes"
    and "remind me in 20 to..." saved a reminder that never rang.
    """
    line = text or ""
    # "seven a m", "6 p m", "8 P. M.": am or pm said letter by letter.
    line = re.sub(
        rf"\b({_NUMBER_WORD})(\s*)([ap])(?:\s*\.\s*|\s+)m\b\.?",
        lambda m: f"{m.group(1)} {m.group(3).lower()}m",
        line,
        flags=re.IGNORECASE,
    )
    # British "half four" is half past four.
    line = re.sub(
        r"\bhalf (one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|\d{1,2})\b(?! (?:hours?|minutes?|mins?)\b)",
        r"half past \1",
        line,
        flags=re.IGNORECASE,
    )
    # "in like 20 minutes", "in about an hour": the hedge is not part of the time.
    line = re.sub(
        r"\bin (?:like |about |around |roughly |approximately |maybe |say |just )+(?=\S)", "in ", line, flags=re.IGNORECASE
    )
    if re.search(r"\b(?:remind|ping|nudge|buzz|tell me|let me know)\b", line, flags=re.IGNORECASE):
        # "Remind me in 20 to check the oven": a bare number after "in" is minutes.
        line = re.sub(
            r"\bin (\d{1,3}|five|ten|fifteen|twenty|thirty|forty|forty five|fifty|sixty|ninety)"
            r"(?= (?:to|about|and)\b|[\s,.!?]*$)",
            r"in \1 minutes",
            line,
            flags=re.IGNORECASE,
        )
    return line


def match_quick_command(text: str) -> QuickCommand | None:
    text = spoken_forms(text)
    found = _match_quick_command(text)
    if found is not None:
        return found
    alt = loosen_heard(text)
    if alt:
        found = _match_quick_command(alt)
        if found is not None:
            return found
    return _loose_command(text)


# Said around a command in conversation: "what's the time then", "sorry, what time is it".
_TRAIL_FILLER = re.compile(
    r"(?:\s+(?:then|again|mate|now|right now|at the moment|please|for me|kari|real quick|quickly|thanks|thank you|a bit))+$"
)
_LEAD_FILLER = re.compile(
    r"^(?:(?:yo|sorry|alright|right|so|well|um|uh|okay|ok|hey|please|can you|could you|would you|will you|no)\s+)+"
)
_CANCEL_WORDS = {"cancel", "stop", "kill", "scrap", "delete", "end", "clear", "remove", "off", "rid", "don't", "dont", "anymore"}
_LOOSE_BLOCK = ("how do ", "how does ", "why ", "who ", "what is a ", "what's a ", "whats a ", "tell me about ", "is the ")


def _loose_command(text: str) -> QuickCommand | None:
    """A short line that missed every exact wording, read by its key words.

    The tables know exact sentences, so "stop my timer" or "have I got any
    emails" went to the chat. Here a short line (nine words or fewer) is
    trimmed of conversational filler and matched by plain key-word rules,
    each with the words that keep it a chat question ("the timer on my oven
    is broken", "my calendar app crashed").
    """
    words = re.findall(r"[a-z0-9']+", strip_lead(text).lower())
    if not words or len(words) > 9 or words[0] in {"and", "also", "plus", "then"}:
        return None  # "and also check my email" continues a goal list; the goals talk reads it
    phrase = " ".join(words)
    trimmed = _LEAD_FILLER.sub("", _TRAIL_FILLER.sub("", phrase)).strip()
    if trimmed and trimmed != phrase:
        found = _match_quick_command(trimmed)
        if found is not None:
            return found
    for candidate in dict.fromkeys(filter(None, (trimmed, phrase))):
        canonical = _canonical_command(candidate)
        if canonical:
            found = _match_quick_command(canonical)
            if found is not None:
                return found
    return None


def _canonical_command(phrase: str) -> str:
    """The table's own wording for a short line, or "" when it is not a command."""
    w = set(phrase.split())
    full = lambda pattern: re.fullmatch(pattern, phrase) is not None  # noqa: E731
    thanks_words = {"thanks", "thank", "you", "so", "much", "very", "cheers", "mate", "ta", "appreciated", "brilliant",
                    "great", "nice", "one", "lovely", "kari", "a", "lot", "awesome", "perfect", "cool", "ok", "okay"}
    if w <= thanks_words and w & {"thanks", "thank", "cheers", "ta", "appreciated"}:
        return "thanks"
    bye_words = {"bye", "goodbye", "good", "night", "see", "you", "ya", "later", "talk", "catch", "for", "now", "kari", "then", "nite"}
    if (w <= bye_words and w & {"bye", "goodbye", "night", "later", "ya", "nite"}) or full(r"that'?s all(?: for now)?"):
        return "goodbye"
    if phrase.startswith(_LOOSE_BLOCK):
        return ""
    timer = bool(w & {"timer", "countdown"})
    # "When does the timer go off" asks; it must never cancel it.
    asking = phrase.startswith(("when", "what", "how", "is ", "does", "will", "has")) or "go off" in phrase or "goes off" in phrase
    if timer and not asking and w & _CANCEL_WORDS and not w & {"broken", "oven", "phone", "app", "microwave"}:
        return "cancel the timer"
    # One reminder at a time: "cancel my reminders" would quietly keep the rest, so it stays with the chat.
    if w & {"reminder", "alarm"} and "reminders" not in w and not asking and w & _CANCEL_WORDS and not w & {"clocks", "annoying", "didn't", "didnt", "go", "went"}:
        return "cancel the reminder"
    if timer and w & {"left", "long", "longer", "remaining", "until", "when", "done", "finished", "still", "running", "going", "almost", "status"} \
            and not w & {"broken", "oven", "phone", "app", "microwave"}:
        return "how long is left"
    if full(r"how long'?s left|how longs left|how long is left|how much longer"):
        return "how long is left"
    if w & {"reminder", "reminders"} and w & {"next", "any", "what", "when", "whens", "when's", "have", "got", "set", "list", "show", "my"} \
            and not w & {"reminded", "sister", "app"} and not w & _CANCEL_WORDS:
        return "what's my next reminder"
    if "date" in w and len(w) <= 7 and not w & {"of", "born", "birthday", "easter", "christmas", "format", "due", "night", "dinner", "a", "with", "my", "first", "go"}:
        return "what is the date"
    if full(r"(?:which|what) day (?:is (?:it|today)|today is)|today is what (?:date|day)"):
        return "what is the date"
    if full(r"what(?:'s| is)? (?:the )?time(?: is it)?|what time(?:'ve we got| have we got| is it)|(?:the )?time|clock(?: please)?|"
            r"what o'?clock is it|how'?s the time looking|time please"):
        return "what time is it"
    if w & {"email", "emails", "mail", "inbox"} and w & {"any", "new", "check", "read", "got", "have", "my", "me"} \
            and not w & {"app", "address", "best", "answer", "write", "send", "late", "many", "sent", "reply", "spam"}:
        return "check my email"
    if w & {"calendar", "agenda", "schedule"} and not w & {"app", "crashed", "mess", "is", "a", "busy", "full", "school", "think", "opinion", "feel", "about"}:
        return "check my calendar"
    if full(r"what (?:do|have) i (?:have|got) on today|what'?s happening today|what'?s on today|anything on today|what am i doing today"):
        return "check my calendar"
    if (("due" in w or w & {"homework", "assignments", "assignment", "coursework"})
            and phrase.startswith(("what", "any", "do i", "is there", "have i", "anything"))
            and not w & {"hard", "said", "teacher", "easy", "help"}):
        return "check blackboard"
    if full(r"give me (?:a |the )?(?:quick )?(?:briefing|rundown)|what'?s the plan for today|what'?s going on today|"
            r"catch me up on today|morning briefing|brief me"):
        return "brief me"
    # About the voice only: "slow down the video" is not about BabySitter's speech.
    if (w & {"talk", "speak", "speaking", "talking", "you", "you're", "youre"}
            or full(r"(?:slow (?:it )?down|speed (?:it )?up)(?: a bit| a little)?")) \
            and w & {"slower", "faster", "quicker", "slowly", "quickly", "slow", "fast", "speed"} \
            and not w & {"sings", "song", "car", "internet", "video", "music", "game", "computer", "pc"}:
        slower = bool(w & {"slower", "slowly", "slow"}) or "too fast" in phrase
        return "talk slower" if slower else "talk faster"
    if not phrase.startswith(("how ", "what ")) and (
        w & {"louder", "quieter"} or "volume" in w
        or full(r"turn (?:it|yourself|your volume|the volume) (?:up|down)(?: a bit)?")
        or "can't hear you" in phrase or "cant hear you" in phrase
        or ("loud" in w and w & {"too", "bit", "you're", "youre", "so"})
    ):
        louder = bool(w & {"louder", "up"}) or "hear you" in phrase or ("be" in w and "loud" in w)
        return "louder" if louder and not w & {"down", "quieter", "too"} else "turn it down"
    if full(r"(?:okay |alright |ok )?(?:stop(?: it| now| talking| speaking)?(?: now)?|shh+|quiet(?: please| now)?|be quiet(?: now)?|"
            r"that'?s enough|you can stop(?: now)?)"):
        return "stop talking"
    if full(r"(?:sorry )?(?:what did you (?:just )?say|what was that|say (?:it|that) again|repeat(?: that| it)?|"
            r"could you say that again|sorry what|can you repeat(?: that)?)"):
        return "say that again"
    if full(r"(?:no )?undo(?: that| it| the last thing)?|take that back"):
        return "undo"
    if full(r"copy (?:that|it|this|your answer|that answer|the answer)"):
        return "copy that"
    if full(r"what (?:can|could) you do(?: for me)?|what things can you do|what are you able to do|what (?:are|r) your commands|"
            r"how can you help(?: me)?|what can you help (?:me )?with"):
        return "what can you do"
    # Only a sentence that is the command itself: "is game mode on the ps5 worth it" is a question.
    if full(r"(?:turn off|switch off|stop|leave|exit|end|quit) game mode|game mode off"):
        return "leave game mode"
    if full(r"(?:(?:switch|turn|put)(?: on)? |go into |enter |start )?game mode(?: on| please)?|(?:switch|turn|put) game mode on"):
        return "game mode"
    if "goals" in w and w & {"my", "what", "show", "list", "read", "tell", "got"} and not w & {"life", "football", "scored"}:
        return "what are my goals"
    if full(r"(?:list )?what (?:do |have )?you (?:know|remember|remembered|have|got)(?: on| about| saved about)? me"):
        return "what do you remember about me"
    if full(r"what (?:have i been doing|did i get done|did i do) today"):
        return "what did i do today"
    if full(r"(?:have a |take a )?look at (?:my|the|what'?s on my) screen|check my screen"):
        return "look at my screen"
    timing = re.fullmatch(r"(?:can you )?(?:time|start timing|time me for|time me) (.+)", phrase)
    if timing and _TIME_HINT.search(timing.group(1)):
        return "set a timer for " + timing.group(1)
    needed = re.fullmatch(r"i need an? (.+?) timer(.*)", phrase)
    if needed:
        return f"set a {needed.group(1)} timer{needed.group(2)}"
    up = re.fullmatch(r"(?:i need to be up|get me up|wake up) (?:at |by )?(.+)", phrase)
    if up and _TIME_HINT.search(up.group(1)):
        return "set an alarm for " + up.group(1)
    given = re.fullmatch(r"give me a reminder (.+)", phrase)
    if given and _TIME_HINT.search(given.group(1)):
        return "remind me " + given.group(1)
    shaped = re.fullmatch(r"set an? (.+?) reminder (to .+|about .+)", phrase)
    if shaped and _TIME_HINT.search(shaped.group(1)):
        return f"remind me {shaped.group(2)} at {shaped.group(1)}"
    return ""


def loosen_heard(text: str) -> str:
    """A misheard command head, only when the words are a known slip.

    The rest of the line stays as it was heard. A line that is already a
    command is not rewritten. Callers try the original first.
    """
    raw = (text or "").strip()
    if not raw:
        return ""
    lowered = raw.lower()
    for source, dest in (
        ("set a time for", "set a timer for"),
        ("set a time or", "set a timer for"),
        ("rewind me", "remind me"),
        ("reminded me", "remind me"),
        ("say that back", "say that again"),
    ):
        if lowered.startswith(source):
            return dest + raw[len(source):]
    words = raw.split()
    if not words:
        return ""
    head = words[0].lower().strip(".,")
    if head == "fine" and any(token in lowered for token in ("pdf", "file", "files", "doc", "docx", "txt")):
        return "find " + " ".join(words[1:])
    if head in {"rewind", "reminded"}:
        return "remind " + " ".join(words[1:])
    return ""


# More of the ordinary ways people say the same thing. Each maps to a phrase
# the tables below already know, so a new wording never needs a new handler.
_SAME_AS = {
    "do you know what time it is": "what time is it",
    "what time is it now": "what time is it",
    "whats the time now": "what time is it",
    "what's the time now": "what time is it",
    "time please": "what time is it",
    "time": "what time is it",
    "the time": "what time is it",
    "current time": "what time is it",
    "got the time": "what time is it",
    "whats the date today": "what is the date",
    "what's the date today": "what is the date",
    "what is the date today": "what is the date",
    "what day is today": "what day is it",
    "what day is it today": "what day is it",
    "whats today": "what day is it",
    "what's today": "what day is it",
    "stop the timer": "cancel the timer",
    "stop timer": "cancel the timer",
    "kill the timer": "cancel the timer",
    "cancel my timer": "cancel the timer",
    "cancel timer": "cancel the timer",
    "undo that": "undo",
    "undo it": "undo",
    "end the timer": "cancel the timer",
    "how long is left on the timer": "what's my next reminder",
    "how much time is left": "what's my next reminder",
    "how much time is left on the timer": "what's my next reminder",
    "how long is left": "what's my next reminder",
    "how much longer": "what's my next reminder",
    "whats left on the timer": "what's my next reminder",
    "what's left on the timer": "what's my next reminder",
    "read my emails": "read my email",
    "read me my emails": "read my email",
    "check my emails": "check my email",
    "any emails": "any new email",
    "did i get any email": "any new email",
    "did i get any emails": "any new email",
    "whats in my inbox": "check my inbox",
    "what's in my inbox": "check my inbox",
    "what do i have today": "check my calendar",
    "whats my schedule": "check my calendar",
    "what's my schedule": "check my calendar",
    "what is my schedule": "check my calendar",
    "whats on today": "check my calendar",
    "what's on today": "check my calendar",
    "whats on my schedule": "check my calendar",
    "what's on my schedule": "check my calendar",
    "do i have anything today": "check my calendar",
    "am i busy today": "check my calendar",
    # Time and date
    "what time's it": "what time is it",
    "what times it": "what time is it",
    "whats the time": "what time is it",
    "do you have the time": "what time is it",
    "have you got the time": "what time is it",
    "what time is it right now": "what time is it",
    "how late is it": "what time is it",
    "what's the date": "what is the date",
    "what date is it": "what is the date",
    "what date is it today": "what is the date",
    "what's today's date": "what is the date",
    "what day of the month is it": "what is the date",
    "what day are we on": "what day is it",
    "what day is it again": "what day is it",
    # Stop talking
    "shut up": "stop talking",
    "quiet": "stop talking",
    "silence": "stop talking",
    "shh": "stop talking",
    "shhh": "stop talking",
    "shush": "stop talking",
    "stop": "stop talking",
    "okay stop": "stop talking",
    "ok stop": "stop talking",
    "enough": "stop talking",
    "enough now": "stop talking",
    "zip it": "stop talking",
    "pipe down": "stop talking",
    "be silent": "stop talking",
    "hold on": "stop talking",
    "hang on": "stop talking",
    "wait": "stop talking",
    "wait wait": "stop talking",
    "stop stop": "stop talking",
    "stop it": "stop talking",
    "that's plenty": "stop talking",
    "thats plenty": "stop talking",
    # Say it again
    "pardon": "say that again",
    "pardon me": "say that again",
    "sorry what": "say that again",
    "sorry come again": "say that again",
    "what was that": "say that again",
    "what did you just say": "say that again",
    "say again": "say that again",
    "say it again": "say that again",
    "one more time": "say that again",
    "repeat": "say that again",
    "repeat it": "say that again",
    "again": "say that again",
    "huh": "say that again",
    "what": "say that again",
    "i didn't catch that": "say that again",
    "i didnt catch that": "say that again",
    "didn't catch that": "say that again",
    "didnt catch that": "say that again",
    "i missed that": "say that again",
    "i didn't hear you": "say that again",
    "i didnt hear you": "say that again",
    # Reminders and timers
    "any reminders": "what's my next reminder",
    "do i have any reminders": "what's my next reminder",
    "what are my reminders": "what's my next reminder",
    "whats coming up": "what's my next reminder",
    "what's coming up": "what's my next reminder",
    "whens the timer done": "what's my next reminder",
    "when's the timer done": "what's my next reminder",
    "when is the timer done": "what's my next reminder",
    "how long until the timer goes off": "what's my next reminder",
    "cancel my alarm": "cancel the reminder",
    "cancel the alarm": "cancel the reminder",
    "turn off my alarm": "cancel the reminder",
    "turn off the alarm": "cancel the reminder",
    "delete my alarm": "cancel the reminder",
    "when is my alarm": "what's my next reminder",
    "when's my alarm": "what's my next reminder",
    "whens my alarm": "what's my next reminder",
    "what time is my alarm": "what's my next reminder",
    "forget the reminder": "cancel the reminder",
    "never mind the reminder": "cancel the reminder",
    "remove the reminder": "cancel the reminder",
    "remove my reminder": "cancel the reminder",
    "forget the timer": "cancel the timer",
    "never mind the timer": "cancel the timer",
    "turn off the timer": "cancel the timer",
    "turn the timer off": "cancel the timer",
    "get rid of the timer": "cancel the timer",
    "scratch that": "undo",
    "take that back": "undo",
    "undo the last thing": "undo",
    # Mail and calendar
    "do i have mail": "check my email",
    "do i have any mail": "check my email",
    "do i have new mail": "check my email",
    "do i have new email": "check my email",
    "do i have any new email": "check my email",
    "do i have any new emails": "check my email",
    "got any mail": "check my email",
    "new emails": "check my email",
    "new email": "check my email",
    "anything in my inbox": "check my email",
    "read me my email": "read my email",
    "what's in my email": "check my email",
    "whats in my email": "check my email",
    "whats on my calendar today": "check my calendar",
    "what's on my calendar today": "check my calendar",
    "what is on my calendar today": "check my calendar",
    "whats my next meeting": "check my calendar",
    "what's my next meeting": "check my calendar",
    "when is my next meeting": "check my calendar",
    "whats my next appointment": "check my calendar",
    "what's my next appointment": "check my calendar",
    "what's on my calendar tomorrow": "check my calendar",
    "whats on my calendar tomorrow": "check my calendar",
    "anything on my calendar": "check my calendar",
    "anything on my calendar today": "check my calendar",
    "whats happening today": "check my calendar",
    "what's happening today": "check my calendar",
    "what's next on my calendar": "check my calendar",
    "whats next on my calendar": "check my calendar",
    "any appointments": "check my calendar",
    "any appointments today": "check my calendar",
    "do i have any appointments": "check my calendar",
    "do i have any meetings": "check my calendar",
    "do i have plans today": "check my calendar",
    # The PC
    "hows my pc doing": "how's my pc",
    "how's my pc doing": "how's my pc",
    "how is my pc doing": "how's my pc",
    "hows the pc": "how's my pc",
    "how's the pc": "how's my pc",
    "is my computer ok": "how's my pc",
    "is my computer okay": "how's my pc",
    "is my pc ok": "how's my pc",
    "is my pc okay": "how's my pc",
    "how busy is my pc": "how's my pc",
    "what do you see": "look at my screen",
    "what can you see": "look at my screen",
    "can you see my screen": "look at my screen",
    "see my screen": "look at my screen",
    "check my screen": "look at my screen",
    # History and memory
    "what were we talking about": "what did we talk about",
    "what were we just talking about": "what did we talk about",
    "where were we": "what did we talk about",
    "what did we just talk about": "what did we talk about",
    "pin that for later": "pin that",
    "save that": "pin that",
    "save that reply": "pin that",
    "keep that": "pin that",
}
# 0.33.0: more of the everyday ways to say commands that already exist.
_MORE_SAME_AS = {
    # Time
    "what's the time please": "what time is it", "tell me what time it is": "what time is it",
    "what hour is it": "what time is it", "clock": "what time is it", "check the time": "what time is it",
    "what's the day today": "what day is it", "which day is it": "what day is it",
    "what month is it": "what is the date", "what year is it": "what is the date", "todays date": "what is the date",
    # Timers and reminders
    "how much time do i have left": "what's my next reminder", "how long do i have": "what's my next reminder",
    "how long have i got": "what's my next reminder", "time left": "what's my next reminder",
    "check the timer": "what's my next reminder", "how's the timer": "what's my next reminder",
    "hows the timer": "what's my next reminder", "is the timer still going": "what's my next reminder",
    "show my reminders": "what's my next reminder", "list my reminders": "what's my next reminder",
    "read my reminders": "what's my next reminder", "what's on my plate": "what's my next reminder",
    "whats on my plate": "what's my next reminder", "what do i need to do": "what's my next reminder",
    "stop the alarm": "cancel the reminder", "kill the alarm": "cancel the reminder",
    "scrap the timer": "cancel the timer", "drop the timer": "cancel the timer", "clear the timer": "cancel the timer",
    "scrap that": "undo", "nevermind that": "undo", "never mind that": "undo", "reverse that": "undo",
    # Mail, calendar, briefing
    "any new messages": "check my email", "check my messages": "check my email", "anything new in my email": "check my email",
    "what's new in my inbox": "check my email", "whats new in my inbox": "check my email",
    "what's on the agenda": "check my calendar", "whats on the agenda": "check my calendar",
    "what's on my agenda": "check my calendar", "whats on my agenda": "check my calendar",
    "do i have anything on": "check my calendar", "am i free": "check my calendar",
    "what does today look like": "check my calendar", "what's planned today": "check my calendar",
    # The PC and the screen
    "how's my pc running": "how's my pc", "hows my pc running": "how's my pc", "is my pc running ok": "how's my pc",
    "how's my computer running": "how's my pc", "check on my pc": "how's my pc", "pc status": "how's my pc",
    "what's on my monitor": "look at my screen", "whats on my monitor": "look at my screen",
    "what is on my monitor": "look at my screen", "describe my screen": "look at my screen",
    "describe the screen": "look at my screen", "what's showing on my screen": "look at my screen",
    "glance at my screen": "look at my screen", "have a look at my screen": "look at my screen",
    # Talking
    "say it slower": "speak slower", "slow it down": "speak slower", "a bit slower": "speak slower",
    "say it faster": "speak faster", "pick up the pace": "speak faster", "a bit faster": "speak faster",
    "stop talking please": "stop talking", "that's all i needed": "stop talking",
    "repeat what you said": "say that again", "say that one more time": "say that again",
    "can you repeat that": "say that again", "could you repeat that": "say that again",
    # Power
    "shut down": "turn off the ai", "turn off": "turn off the ai", "switch off": "turn off the ai",
    "i'm playing a game": "game mode", "im playing a game": "game mode", "free up the graphics card": "game mode",
    "free the gpu": "game mode", "i'm done gaming": "leave game mode", "im done gaming": "leave game mode",
    "back to normal": "leave game mode",
    # Help
    "what are you capable of": "what can you do", "show me what you can do": "what can you do",
    "what commands are there": "what can you do", "give me some examples": "what can you do",
    "commands": "what can you do", "help me out": "what can you do",
    # Found missing by the 0.35.4 voice simulation
    "a bit quieter": "turn it down", "bit quieter": "turn it down", "quieter": "turn it down",
    "lower your voice": "turn it down", "not so loud": "turn it down", "too loud": "turn it down",
    "a bit louder": "louder", "bit louder": "louder", "i can't hear you": "louder", "i cant hear you": "louder",
    "can you talk a bit slower": "talk slower", "talk a bit slower": "talk slower",
    "you're talking too fast": "talk slower", "youre talking too fast": "talk slower", "too fast": "talk slower",
    "you're talking too slow": "talk faster", "youre talking too slow": "talk faster",
    "why": "why did you say that", "how do you know that": "why did you say that", "how do you know": "why did you say that",
    "where did you get that": "why did you say that", "what's your source": "why did you say that",
    "save that to the board": "pin that", "put that on the board": "pin that", "add that to the board": "pin that",
    "any updates": "check for updates", "is there a new version": "check for updates", "update yourself": "check for updates",
    "what's my essay about": "what am i writing", "whats my essay about": "what am i writing",
    "what's my paper about": "what am i writing", "whats my paper about": "what am i writing",
    "what am i working on": "what am i writing",
    "what time we at": "what time is it", "time check": "what time is it", "check the clock": "what time is it",
    "how late is it now": "what time is it", "what's the current time": "what time is it",
    "whats the current time": "what time is it", "gimme the time": "what time is it",
    "date": "what is the date", "today's date": "what is the date", "the date": "what is the date",
    "what day": "what day is it", "what day of the week is it": "what day is it",
    "is the timer done": "what's my next reminder", "timer status": "what's my next reminder",
    "how much time do i have": "what's my next reminder", "how long": "what's my next reminder",
    "no more timer": "cancel the timer", "forget the timer": "cancel the timer",
    "reminders": "what's my next reminder", "what's next": "what's my next reminder", "whats next": "what's my next reminder",
    "anything coming up": "what's my next reminder", "what's coming up": "what's my next reminder",
    "whats coming up": "what's my next reminder", "any reminders": "what's my next reminder",
    "tell me what you know about me": "what do you remember about me",
    "what facts do you have": "what do you remember about me", "what have you saved about me": "what do you remember about me",
    "email": "check my email", "emails": "check my email", "inbox": "check my email", "mail": "check my email",
    "new mail": "check my email", "new emails": "check my email",
    "calendar": "check my calendar", "schedule": "check my calendar", "my schedule": "check my calendar",
    "meetings": "check my calendar", "my calendar": "check my calendar", "anything on today": "check my calendar",
    "anything due": "check blackboard", "whats due": "check blackboard", "what's due": "check blackboard",
    "any school emails": "check my school email", "any school email": "check my school email",
    "what files are on my drive": "what's on my drive", "what's in my drive": "what's on my drive",
    "whats in my drive": "what's on my drive",
    "how did i spend today": "what did i do today", "how did i spend my day": "what did i do today",
    "do my weekly review": "weekly review", "give me my weekly review": "weekly review",
    "that was too long": "rate that shorter", "too long": "rate that shorter",
    "that was too short": "rate that longer", "too short": "rate that longer",
    # Found missing by the 0.35.2 phrase sweep
    "how much time is left on my timer": "what's my next reminder",
    "how long is left on my timer": "what's my next reminder",
    "how much longer on the timer": "what's my next reminder",
    "time left on the timer": "what's my next reminder",
    "do i have any meetings today": "check my calendar", "any meetings today": "check my calendar",
    "what meetings do i have": "check my calendar", "what meetings do i have today": "check my calendar",
    "do i have anything on today": "check my calendar", "what's on today's calendar": "check my calendar",
    "whats due on blackboard": "check blackboard", "what's due on blackboard": "check blackboard",
    "what's due this week": "check blackboard", "whats due this week": "check blackboard",
    "what assignments are due": "check blackboard", "anything due on blackboard": "check blackboard",
    "what homework is due": "check blackboard", "any assignments due": "check blackboard",
    "start game mode": "game mode", "turn on game mode": "game mode", "switch to game mode": "game mode",
    "go into game mode": "game mode", "enter game mode": "game mode",
    "copy that to my clipboard": "copy that", "copy that to the clipboard": "copy that",
    "copy it to my clipboard": "copy that", "copy your answer": "copy that", "copy the answer": "copy that",
    "make your answers shorter": "rate that shorter", "shorter answers please": "rate that shorter",
    "keep your answers short": "rate that shorter", "shorter answers": "rate that shorter",
    "make your answers longer": "rate that longer", "longer answers please": "rate that longer",
    "longer answers": "rate that longer",
    "what's slowing down my pc": "scan my pc", "whats slowing down my pc": "scan my pc",
    "what's slowing my pc down": "scan my pc", "whats slowing my pc down": "scan my pc",
    "what's slowing down my computer": "scan my pc", "whats slowing down my computer": "scan my pc",
    "what's using all my ram": "scan my pc", "whats using all my ram": "scan my pc",
}
for _key, _value in _MORE_SAME_AS.items():
    _SAME_AS.setdefault(_key, _value)

_REQUEST_LIST = {
    "show my requests", "read my requests", "what have i requested", "what have i asked for", "my requests",
    "what's on my requests list", "whats on my requests list", "show my wish list", "show my wishlist",
    "read my wish list", "read my wishlist", "what's on my wishlist", "whats on my wishlist",
    "what's on my wish list", "whats on my wish list", "open my requests", "list my requests",
    "what can't you do yet", "what cant you do yet", "show the request list", "what requests have i made",
}
_REQUEST_REMOVE = re.compile(
    r"^(?:remove|delete|drop|cross off|take off|scratch|clear)\s+(?:the\s+)?(?:request|wish)\s+(?:number\s+)?(\w+)"
    r"(?:\s+from (?:my|the) (?:requests?|wish ?list))?$"
    r"|^(?:request|wish)\s+(?:number\s+)?(\w+)\s+is\s+(?:done|built|finished|in the app)$"
)
_COPY_THAT = {
    "copy that", "copy it", "copy this", "copy the reply", "copy your answer", "copy the answer", "copy what you said",
    "copy the citation", "copy that citation", "put that on the clipboard", "copy that to the clipboard",
    "copy to clipboard", "copy it to the clipboard",
}


def _request_command(phrase: str, original: str) -> QuickCommand | None:
    from babysitter.wishlist import explicit_request

    if phrase in _REQUEST_LIST:
        return QuickCommand("requests")
    removed = _REQUEST_REMOVE.match(phrase)
    if removed:
        word = removed.group(1) or removed.group(2)
        number = int(word) if word.isdigit() else _COUNT.get(word, {"first": 1, "second": 2, "third": 3, "fourth": 4, "fifth": 5}.get(word, 0))
        if number:
            return QuickCommand("request_remove", seconds=number)
    wanted = explicit_request(original)
    if wanted:
        return QuickCommand("request_add", detail=wanted)
    return None


_COUNTDOWN = re.compile(
    r"(?:(?:set|start|make|put on|give me)\s+)?(?:a|an|me a)?\s*([a-z0-9]+(?:\s+and\s+a\s+half)?)\s*"
    r"(second|seconds|minute|minutes|min|mins|hour|hours)\s+timer(?:\s+(?:for|to)\s+(.+))?"
)
_TIMER_ON = re.compile(r"(?:put|set|start)\s+(?:a\s+)?timer\s+on\s+for\s+(.+)")


def _same_as(phrase: str) -> str:
    """The wording the tables know, for a few common other ways of saying it."""
    if phrase in _SAME_AS:
        return _SAME_AS[phrase]
    countdown = _COUNTDOWN.fullmatch(phrase)
    if countdown:
        amount, unit, purpose = countdown.group(1), countdown.group(2), countdown.group(3)
        unit = {"min": "minutes", "mins": "minutes"}.get(unit, unit)
        rebuilt = f"set a timer for {amount} {unit}"
        return rebuilt + (f" to {purpose}" if purpose else "")
    timer_on = _TIMER_ON.fullmatch(phrase)
    if timer_on:
        return "set a timer for " + timer_on.group(1)
    counted = re.fullmatch(r"count ?down(?: from)?(?: for)? (.+)", phrase)
    if counted:
        return "set a timer for " + counted.group(1)
    # "In 15 minutes remind me to stand up", "tomorrow at 9 remind me to call":
    # the time came first, so the reminder words were never reached.
    leading = re.fullmatch(r"(.+?) (?:can you |please )?remind me (.+)", phrase)
    if leading and _TIME_HINT.search(leading.group(1)) and not leading.group(1).startswith(("i ", "what", "how", "why")):
        task = leading.group(2)
        task = task if task.startswith(("to ", "about ")) else f"to {task}"
        when = leading.group(1)
        # "20 minutes remind me...": a length said first means "in".
        if not when.startswith("in ") and re.fullmatch(r"(?:\d+|[a-z]+(?: [a-z]+)?) (?:minutes?|mins?|hours?)", when):
            when = "in " + when
        return f"remind me {task} {when}"
    # "Stretch at 6 pm remind me", "call the bank tomorrow remind me": the task first.
    trailing = re.fullmatch(r"(?:can you |please )?(.+?) remind me(?: please)?", phrase)
    if trailing and _TIME_HINT.search(trailing.group(1)) and not trailing.group(1).startswith(("what", "how", "why", "did", "do ")):
        task = trailing.group(1)
        return "remind me " + (task if task.startswith(("to ", "about ")) else f"to {task}")
    # "Reminder 6 pm stretch", "tell me to stretch at 6", "don't let me forget to...", "make sure i stretch at 6".
    for pattern, lead in (
        (r"reminder (?!for |to |at |in |on )(.+)", "remind me "),
        (r"(?:tell me|let me know|buzz me|alert me) (to .+)", "remind me "),
        (r"(?:tell me|let me know|buzz me|alert me) ((?:in|at|on|tomorrow|tonight) .+)", "remind me "),
        (r"(?:don't|dont|do not) let me forget (?:to )?(.+)", "remind me to "),
        (r"make sure (?:that )?i (.+)", "remind me to "),
    ):
        found = re.fullmatch(pattern, phrase)
        if found and _TIME_HINT.search(found.group(1)):
            return lead + found.group(1)
    # Alarms said loosely: "alarm 7 am", "7 am alarm", "i need an alarm for 7", "wake me 7 am".
    alarm = (
        re.fullmatch(r"(?:i need |i want |give me )?(?:an |my )?alarm (?:for |at )?(.+)", phrase)
        or re.fullmatch(r"(.+?) alarm(?: please)?", phrase)
    )
    if alarm and _TIME_HINT.search(alarm.group(1)) and not phrase.startswith(("set ", "what", "how", "cancel", "stop", "alarm for ", "alarm at ")):
        return "set an alarm for " + alarm.group(1)
    woken = re.fullmatch(
        r"wake me(?: up)? ((?:\d|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\b.*)", phrase
    )
    if woken:
        return "wake me up at " + woken.group(1)
    timed = re.fullmatch(r"time me (?:for )?(.+)", phrase)
    if timed and _TIME_HINT.search(timed.group(1)):
        return "set a timer for " + timed.group(1)
    started = re.fullmatch(r"start the clock (?:for )?(.+)", phrase)
    if started:
        return "set a timer for " + started.group(1)
    return phrase


def _asks_for_my_vram(phrase: str, words: list[str]) -> bool:
    """"vram", "vram left", "how much vram is free": this PC's reading.

    "How much vram do I need for 4k" is a question for the model, so a
    general question about video memory is not read off the card.
    """
    if len(words) <= 3:
        return True
    if any(word in words for word in ("need", "should", "does", "do", "for", "buy", "games", "recommend", "enough")):
        return phrase.startswith(("how much vram do i have", "do i have enough vram"))
    return bool(re.search(r"\b(?:my|free|left|used|using|usage|now|right now|available)\b", phrase))


def _match_quick_command(text: str) -> QuickCommand | None:
    original = strip_lead(text)
    words = re.findall(r"[a-z0-9']+", original.lower())
    phrase = " ".join(words)
    if not phrase:
        # "Thanks", "thank you", "ok thanks": the polite-word trimming takes
        # these off the end of a request ("what time is it, thanks"), so on
        # their own nothing was left and the most common thanks went to the
        # model. Look at the words as said, after any opener.
        said = re.findall(r"[a-z0-9']+", (text or "").lower())
        for start in range(len(said)):
            tail = " ".join(said[start:])
            if tail in _THANKS:
                return QuickCommand("thanks")
            if tail in _GOODBYE:
                return QuickCommand("bye", detail="night" if "night" in tail or "sleep" in tail else "")
        return None
    if phrase in _THANKS:
        return QuickCommand("thanks")
    if phrase in _GOODBYE:
        return QuickCommand("bye", detail="night" if "night" in phrase or "sleep" in phrase else "")
    if phrase in _FRESH_START:
        return QuickCommand("fresh_start")
    if phrase in _MEMORY_QUESTIONS:
        return QuickCommand("memories")
    if phrase in _BRIEFING:
        return QuickCommand("briefing")
    same = _same_as(phrase)
    if same != phrase:
        phrase = same
        original = same
        words = phrase.split()
    if phrase in {"undo", "cancel that"}:
        return QuickCommand("undo", "Okay.")
    from babysitter.citations import cite_command
    from babysitter.screenwatch import watch_command

    watched = watch_command(phrase)
    if watched is not None:
        return QuickCommand(watched[0], detail=watched[1])
    style = cite_command(phrase)
    if style is not None:
        return QuickCommand("cite", detail=style)
    request = _request_command(phrase, original)
    if request is not None:
        return request
    if phrase in _COPY_THAT:
        return QuickCommand("copy")
    if phrase == "cancel the timer":
        # Not "undo": undo only reaches back 10 seconds, and a timer can be
        # stopped at any point before it rings.
        return QuickCommand("cancel_timer")
    if phrase in {"why did you say that", "why did you say that?"}:
        return QuickCommand("why")
    if phrase in {"weekly review", "review my week"}:
        return QuickCommand("weekly")
    rating = _rating(phrase)
    if rating:
        return QuickCommand("rate", detail=rating)
    persona = _persona(phrase)
    if persona is not None:
        return QuickCommand("persona", detail=persona)
    if phrase in _NAME_QUESTIONS:
        return QuickCommand("my_name")
    if phrase in {
        "what time is it",
        "whats the time",
        "what is the time",
        "what's the time",
        "tell me the time",
        "what day is it",
        "what day of the week is it",
        "whats the date",
        "what's the date",
        "what is the date",
        "whats today's date",
        "what's today's date",
        "what is today's date",
        "tell me the date",
    }:
        return QuickCommand("time")
    # "Video memory", "graphics memory", "GPU memory" are vram said in full;
    # "how much video memory is free" ran a whole PC scan instead.
    as_vram = re.sub(r"\b(?:video|graphics(?: card)?|gpu|gpu's|card's) memory\b", "vram", phrase)
    if phrase in {
        "whats my vram",
        "what's my vram",
        "what is my vram",
        "video memory",
        "how much video memory",
    } or ("vram" in as_vram.split() and _asks_for_my_vram(as_vram, as_vram.split())):
        return QuickCommand("vram")
    if phrase in {
        "hows my pc",
        "how's my pc",
        "how is my pc",
        "hows my computer",
        "how's my computer",
        "how is my computer",
        "how is my computer doing",
        "hows my computer doing",
        "how's my computer doing",
        "how is the computer",
        "hows the computer",
        "how's the computer",
        "pc health",
    }:
        return QuickCommand("health")
    if phrase in {
        "look at my screen",
        "look at the screen",
        "whats on my screen",
        "what's on my screen",
        "what is on my screen",
        "whats on the screen",
        "what's on the screen",
        "what is on the screen",
        "what am i looking at",
        "take a look at my screen",
        "take a look at the screen",
    } or phrase.startswith(("what's on my screen ", "whats on my screen ", "what is on my screen ", "what's on the screen ", "whats on the screen ", "what is on the screen ")):
        return QuickCommand("screen")
    if phrase in {
        "read the small text",
        "read the small text on my screen",
        "read the small text on the screen",
    }:
        return QuickCommand("screen_text")
    if _wants_pc_scan(phrase):
        return QuickCommand("scan")
    if phrase in {
        "check my email",
        "check my mail",
        "any new email",
        "any new emails",
        "any new mail",
        "read my email",
        "check email",
        "any unread mail",
        "any mail",
        "do i have email",
        "do i have any email",
        "check inbox",
        "check my inbox",
    }:
        return QuickCommand("mail")
    if phrase in {
        "check my calendar",
        "whats on my calendar",
        "what's on my calendar",
        "what is on my calendar",
        "any meetings",
        "any meetings today",
        "check calendar",
        "am i free today",
        "do i have meetings today",
        "what meetings do i have",
    }:
        return QuickCommand("calendar")
    journal = _journal_command(phrase, original)
    if journal:
        return journal
    search = _search_command(phrase, original)
    if search:
        return search
    from babysitter.goals import match_goal

    goal = match_goal(text)
    if goal is not None:
        return goal
    if phrase.startswith("remember ") and (
        re.match(
            r"^\W*(?:(?:hey|ok(?:ay)?|please|so|um+|uh+)\W+)*(?:can|could|do|would|will) you (?:please )?remember\s+"
            r"(?:the\s+(?:name|title|word|song|movie|film|book|show|game|place|address|number)\s+of\b|what|who|where|when|"
            r"how|which|why|if|whether|anything|my\s+name\b|"
            # "Can you remember things?" asks what it can do; it is not a fact called "things".
            r"(?:things|stuff|everything|a\s+lot|more|that|this|it|me|us|our\s+chats?|conversations?)\W*$)",
            (text or "").lower(),
        )
        or (text or "").strip().endswith("?")
    ):
        # "Can you remember the name of that movie?" asks about a memory; "can you
        # remember the cat is called Moth" is a fact to keep (handled below).
        return None
    if phrase.startswith("remember "):
        detail = _tail(original, "remember")
        # "Remember that my sister is Anna" saves "my sister is Anna".
        first = detail.split()[0].lower().strip(",.") if detail.split() else ""
        if first in _ASKING or detail.lower().startswith(("the time", "that time")):
            return None  # "remember when we talked about dogs" is a question
        if first == "to":
            return None  # "remember to breathe" tells someone to do something; it is not a fact about you
        detail = re.sub(r"^(?:that|this|:)\s+", "", detail, flags=re.IGNORECASE).strip()
        if detail:
            return QuickCommand("remember", detail=detail)
    named = re.match(r"(?:my name is|my name's|my names) ([a-z' -]{2,40})$", phrase)
    if (
        named
        and named.group(1).split()[0] not in _NOT_A_NAME
        and len(named.group(1).split()) <= 3
        and not set(named.group(1).split()) & _NOT_IN_A_NAME
    ):
        # Your own name, kept as a saved fact like any other.
        name = " ".join(word.capitalize() for word in named.group(1).split())
        return QuickCommand("remember", detail=f"My name is {name}")
    for label in (
        "keep in mind that",
        "keep in mind",
        "note to self",
        "make a note that",
        "make a note",
        "note that",
        "jot this down",
        "jot down",
        "don't forget that",
        "dont forget that",
    ):
        if phrase.startswith(label + " "):
            detail = _tail(original, label)
            if detail.lower().startswith("down "):
                return None  # "note that down is a phrase"
            if detail:
                return QuickCommand("remember", detail=detail)
    if phrase in {
        "read my history",
        "read out my history",
        "read the history",
        "read out the history",
        "read my conversation",
        "read out my conversation",
        "what did we talk about",
    }:
        return QuickCommand("history")
    extra = _local_extra(phrase, original)
    if extra is not None:
        return extra
    timer = _timer_command(phrase, original)
    if timer:
        return timer
    reminder = _reminder(phrase, original)
    if reminder:
        return reminder
    named = _timer_as_reminder(phrase, original)
    if named:
        return named
    return None


_SCAN_PHRASES = (
    "scan my pc",
    "scan my computer",
    "scan this pc",
    "scan this computer",
    "scan the pc",
    "scan the computer",
    "scan my hardware",
    "scan my ram",
    "scan my memory",
    "hardware scan",
    "optimize my pc",
    "optimize my computer",
    "optimize this pc",
    "optimize this computer",
    "how can i optimize",
)


_PRESSURE = {"high", "usage", "using", "used", "slow", "full", "check", "scan", "heavy", "eating", "hogging", "free"}


def _wants_pc_scan(phrase: str) -> bool:
    """True when the sentence is asking this PC to look at itself.

    The heard line from a real session was "i'd like you to scan my computer
    my ram usage is very high." That has to scan here. So does "why is my ram
    so high" and "my computer is slow." A web search, a reminder, and a story
    about a memory do not.
    """
    if phrase.startswith(("search ", "remember ", "remind me")):
        return False
    if "ram is in the" in phrase or "memory of" in phrase or "memory from" in phrase:
        return False
    if any(part in phrase for part in _SCAN_PHRASES):
        return True
    words = set(phrase.split())
    if "ram" in words and (words & _PRESSURE or "too much" in phrase):
        return True
    if "memory" in words and (words & _PRESSURE or "too much" in phrase):
        return True
    if "clean up" in phrase and words & {"pc", "computer", "memory", "ram", "hardware"}:
        return True
    machine = bool(words & {"pc", "computer", "hardware"})
    return machine and bool(words & {"scan", "optimize", "slow", "cleanup", "check", "lagging", "laggy", "freezing", "frozen"})


def _journal_command(phrase: str, original: str) -> QuickCommand | None:
    if phrase in {
        "what did i do today",
        "what have i done today",
        "what did i work on today",
        "show my day",
        "my day",
        "todays journal",
        "today's journal",
        "how did my day go",
        "how was my day",
        "hows my day",
        "how's my day",
    }:
        return QuickCommand("journal_today")
    if phrase in {
        "what did i do yesterday",
        "what did i work on yesterday",
        "yesterdays journal",
        "yesterday's journal",
        "how was yesterday",
        "how did yesterday go",
    }:
        return QuickCommand("journal_yesterday")
    for label in ("start task", "start a task", "new task", "start working on"):
        if phrase.startswith(label + " "):
            detail = _tail(original, label.split()[-1])
            if detail:
                return QuickCommand("task_start", detail=detail)
    if phrase in {
        "done",
        "im done",
        "i'm done",
        "task done",
        "done with that",
        "finish task",
        "finish the task",
        "finished the task",
    }:
        return QuickCommand("task_done")
    if phrase in {"pause the journal", "stop the journal", "journal off"}:
        return QuickCommand("journal_pause")
    if phrase in {"resume the journal", "start the journal", "journal on"}:
        return QuickCommand("journal_resume")
    return None


_OPEN_WORDS = {
    "one": 1,
    "two": 2,
    "three": 3,
    "four": 4,
    "five": 5,
    "six": 6,
    "seven": 7,
    "eight": 8,
    "nine": 9,
    "ten": 10,
    "first": 1,
    "second": 2,
    "third": 3,
    "fourth": 4,
    "fifth": 5,
    "sixth": 6,
    "seventh": 7,
    "eighth": 8,
    "ninth": 9,
    "tenth": 10,
}


def _open_index(phrase: str) -> int | None:
    """'open number 2', 'open number two', and 'open the second one'.

    'Open it' and 'open that one' mean the first (often the only) file just
    found; with no list, the shell says to search first, and nothing opens.
    """
    if phrase in {"open it", "open that", "open that one", "open this one", "open that file", "open the file", "open it up"}:
        return 1
    match = re.fullmatch(r"open (?:number |file |the )?([a-z0-9]+)(?: one)?", phrase)
    if not match:
        return None
    token = match.group(1)
    if token.isdigit():
        value = int(token)
        # 0 and numbers past the list still count as asking to open one, so the
        # window says the list's range instead of sending "open 0" to the AI.
        return value if 0 <= value <= 999 else None
    return _OPEN_WORDS.get(token)


def _asks_for_goals(detail: str) -> bool:
    """True when the words name the goals list, not a file."""
    words = re.findall(r"[a-z0-9']+", (detail or "").lower())
    return words in (
        ["goal"],
        ["goals"],
        ["my", "goal"],
        ["my", "goals"],
        ["the", "goal"],
        ["the", "goals"],
    )


def _summary_index(phrase: str) -> int | None:
    """'summarize number 2', 'read number two', 'what's in the second one'."""
    match = re.fullmatch(
        r"(?:summarize|summarise|sum up|read|read me|read out|what's in|whats in|what is in|tell me about)"
        r" (?:number |file |the )?([a-z0-9]+)(?: one| file)?",
        phrase,
    )
    if not match:
        return None
    token = match.group(1)
    if token.isdigit():
        value = int(token)
        return value if 1 <= value <= 99 else None
    return _OPEN_WORDS.get(token)


def _search_command(phrase: str, original: str) -> QuickCommand | None:
    number = _open_index(phrase)
    if number is not None:
        return QuickCommand("open_number", seconds=number)
    number = _summary_index(phrase)
    if number is not None:
        return QuickCommand("summarize_number", seconds=number)
    drive = re.fullmatch(
        r"(?:read|summarize|summarise|sum up|open|what's in|whats in|what is in)"
        r" (?:my |the )?(?:google )?drive (?:file |doc |document )?(?:called |named )?(.{2,80})",
        phrase,
    )
    if drive:
        return QuickCommand("drive_text", detail=drive.group(1).strip())
    heard = phrase.replace("where's", "where is").replace("wheres", "where is")
    for label in ("where is my", "where is the", "show me my"):
        if not heard.startswith(label + " "):
            continue
        detail = _tail(original, label)
        if not detail:
            return None
        from babysitter.filefind import parse_query

        _words, extensions = parse_query(detail)
        tokens = set(re.findall(r"[a-z0-9]+", detail.lower()))
        if extensions or tokens & {"file", "files"}:
            return QuickCommand("find", detail=detail)
        return None
    for label in ("find", "pull up", "look for", "locate"):
        if phrase == label or not phrase.startswith(label + " "):
            continue
        detail = _tail(original, label.split()[-1])
        if not detail:
            return None
        # "find out about ..." and "look for news ..." belong to the model.
        first = detail.split()[0].lower() if detail.split() else ""
        if first in {"out", "news", "information", "info"}:
            return None
        if _asks_for_goals(detail):
            return None
        return QuickCommand("find", detail=detail)
    return None


# "Be quiet" and "be honest" are requests, not names.
_NOT_A_NAME = {
    "quiet", "quick", "quicker", "honest", "careful", "nice", "brief", "short", "shorter",
    "long", "longer", "warm", "warmer", "cool", "cooler", "serious", "funny", "right", "back",
    "ready", "more", "less", "concise", "polite", "kind", "gentle", "direct", "there", "here",
    "done", "a", "an", "the", "my", "it", "that", "this", "clear", "clearer", "specific",
    "precise", "patient", "silent", "still", "calm", "real", "straight", "fast", "faster",
    "slow", "slower", "louder", "softer", "better", "good", "creative", "detailed", "friendly",
    "later", "tomorrow", "soon", "again", "sometime", "tonight", "when", "if", "what", "something",
    "anything", "fine", "okay", "ok", "sure", "nothing", "whatever", "me", "you", "us", "him", "her",
    # "Be nicer", "be funnier": how to speak, not a name.
    "nicer", "kinder", "meaner", "funnier", "smarter", "happier", "friendlier", "calmer", "gentler",
    "sweeter", "cheerier", "quieter", "briefer", "formal", "informal", "casual", "professional",
    "rude", "mean", "sarcastic", "cheerful", "positive", "serious", "polite",
}


# "My name is not important", "my name is spelled with a k": about the name, not the name.
_NOT_IN_A_NAME = {
    "not", "spelled", "spelt", "pronounced", "written", "important", "hard", "difficult", "weird",
    "funny", "long", "short", "too", "very", "so", "really", "actually", "on", "in", "unusual", "common",
}


# UI v3, Today: the daily briefing. Said on request; it is never pushed at you.
_BRIEFING = {
    "brief me", "daily briefing", "my briefing", "give me my briefing", "morning briefing",
    "good morning", "morning", "what's my day look like", "whats my day look like",
    "what does my day look like", "catch me up", "fill me in", "what's up today", "whats up today",
    "what did i miss", "what have i missed", "anything i missed",
}

# Said on its own, thanks gets a short reply here. Loading the model to say
# "you're welcome" took about six seconds when the AI was off.
_THANKS = {
    "thanks", "thank you", "thanks a lot", "thanks so much", "thank you so much", "thank you very much",
    "thanks very much", "many thanks", "cheers", "thx", "ty", "much appreciated", "appreciate it",
    "i appreciate it", "i appreciate that", "thanks for that", "thank you for that", "thanks for the help",
    "thank you for the help", "thanks for your help", "thank you for your help", "great thanks",
    "perfect thanks", "awesome thanks", "cool thanks", "nice thanks", "ok thanks", "okay thanks",
    "great thank you", "perfect thank you", "awesome thank you", "thanks buddy", "thanks mate",
    "thank you kindly", "you're the best", "youre the best", "you're a star", "nice one", "good job",
    "well done", "great job", "that was helpful", "that's helpful", "thats helpful", "very helpful",
}
_GOODBYE = {
    "bye", "goodbye", "good bye", "bye bye", "bye for now", "see you", "see you later", "see ya",
    "see ya later", "catch you later", "talk to you later", "talk later", "talk soon",
    "good night", "goodnight", "night night", "nighty night", "sleep well",
    "that's all", "thats all", "that's all for now", "thats all for now", "that's it for now",
    "thats it for now", "that'll be all", "thatll be all", "that will be all",
    "nothing else", "i'm all set", "im all set",
}
_FRESH_START = {
    "fresh start", "start fresh", "start over", "let's start over", "lets start over", "new topic",
    "change of subject", "change the subject", "let's change the subject", "lets change the subject",
    "new conversation", "start a new conversation", "forget this conversation", "clear the conversation",
    "reset the conversation", "clean slate", "forget what we were talking about",
}

_MEMORY_QUESTIONS = {
    "tell me what you remember", "what have you learned about me", "what have you saved about me",
    "what do you remember about me", "what do you know about me", "what have you remembered",
    "what have you remembered about me", "what do you remember", "what have i told you",
    "what facts do you have", "what are my saved facts", "list my memories", "read my memories",
    "tell me what you know about me", "what do you know", "what's saved about me", "whats saved about me",
}

_NAME_QUESTIONS = {
    "what's your name", "what is your name", "whats your name", "who are you", "what do i call you",
    "what should i call you", "what did i call you", "what's your nickname", "what is your nickname",
    "do you remember your name", "do you remember what i call you", "what are you called",
}

# Every ordinary way of giving it a nickname. One sentence is the whole setup.
_NAMING = (
    r"(?:(?:okay|ok|so|alright|hey)\s+)?(?:from now on\s+)?"
    r"(?:be|become|call yourself|your name is|your name's|be called|your new name is|"
    r"your nickname is|your new nickname is|change your name to|rename yourself(?: to)?|"
    r"(?:i'll|i will|i'm going to|i'm gonna|im going to|im gonna|i want to|i wanna|i'd like to|"
    r"let me|let's|lets|can i|could i|may i|we'll|i shall)\s+call you|"
    r"call you|you're called|you are called|answer to)\s+([a-z' -]{2,40})"
)
# Words that end the sentence but are not part of the name.
_NAME_TAIL = {"please", "now", "okay", "ok", "instead", "from", "on", "then", "thanks", "thank", "you"}


def _persona(phrase: str) -> str | None:
    """A name to answer to, or "" to drop it. None when this is not about a persona."""
    if phrase in {"be yourself", "go back to being yourself", "stop being edith", "drop the persona", "no persona"}:
        return ""
    match = re.fullmatch(_NAMING, phrase)
    if not match:
        return None
    name = match.group(1).strip()
    words = name.split()
    while words and words[-1] in _NAME_TAIL:
        words.pop()
    name = " ".join(words)
    if not 1 <= len(words) <= 2 or words[0] in _NOT_A_NAME:
        return None
    return name


def _rating(phrase: str) -> str:
    table = {
        "rate that shorter": "shorter",
        "too long": "shorter",
        "rate that longer": "longer",
        "too short": "longer",
        "rate that warmer": "warmer",
        "too cold": "warmer",
        "rate that cooler": "cooler",
        "too warm": "cooler",
        "rate that just right": "just right",
        "that was just right": "just right",
    }
    return table.get(phrase, "")


_HOUR_WORDS = {
    "one": 1,
    "two": 2,
    "three": 3,
    "four": 4,
    "five": 5,
    "six": 6,
    "seven": 7,
    "eight": 8,
    "nine": 9,
    "ten": 10,
    "eleven": 11,
    "twelve": 12,
}
_MINUTE_WORDS = {
    "five": 5,
    "ten": 10,
    "fifteen": 15,
    "twenty": 20,
    "twenty five": 25,
    "thirty": 30,
    "forty": 40,
    "forty five": 45,
    "forty-five": 45,
    "fifty": 50,
    "fifty five": 55,
    "half": 30,
    "quarter": 15,
}
# These only mean a reminder when a time comes with them.
_ALARM_LABELS = (
    "set an alarm for", "set an alarm at", "set my alarm for", "set the alarm for",
    "set alarm for", "set an alarm", "set alarm", "alarm for", "alarm at",
)
_NEEDS_A_TIME = {"wake me up", "wake me", "ping me", "nudge me", "give me a shout", *_ALARM_LABELS}
# "Remind me what ..." and "remember when ..." ask about something; they save nothing.
_ASKING = {"what", "what's", "whats", "who", "who's", "whos", "how", "why", "where", "which", "whether", "if", "of", "when"}

_REMINDER_LABELS = (
    # An alarm is a reminder at a clock time; it rings like one. Longest first.
    *_ALARM_LABELS,
    "wake me up",
    "wake me",
    "ping me",
    "nudge me",
    "give me a shout",
    "set me a reminder",
    "set a reminder",
    "set reminder",
    "add a reminder",
    "add reminder",
    "make a reminder",
    "remind me",
    "don't forget to",
    "dont forget to",
)


# Said for "what can you do". Only things that really work, so the model is
# never the one guessing what BabySitter can do.
HELP_SPEECH = (
    "I can tell the time, set timers, reminders and alarms, read your mail and calendar, "
    "give you a morning briefing, find files on this PC, remember things you tell me, "
    "watch one of your monitors and read it, cite the web page you're on in MLA, APA or other styles, "
    "and answer questions. The full list is on the screen."
)
HELP_DETAIL = "\n".join([
    "Time: what time is it · what's the date",
    "Timers: set a timer for 10 minutes · how long is left · stop the timer",
    "Reminders: remind me at 5 to call mom · set an alarm for 7 am · what's my next reminder · cancel the reminder",
    "Mail and calendar (once an account is linked): check my email · what's on my calendar · brief me",
    "Weather (asks before it goes online): what's the weather · will it rain today · my town is …",
    "Files: find my essay · open number 2 · open it · summarize number 1 · read my drive file …",
    "Memory: remember that … · what do you remember about me · note to self …",
    "Goals: what are my goals · add a goal to … · mark goal done",
    "Your PC: scan my PC · check for updates",
    "Your monitors: look at monitor one · watch my left screen · stop watching · read my screen · copy the text on monitor two",
    "Citations (from the page in your browser): cite this in MLA · APA citation · Chicago footnote · cite this in all formats · now in Harvard",
    "Requests I can't do yet: show my requests · I wish you could … · remove request 2",
    "Copy: copy that (the last reply or citation)",
    "Look something up (asks before it goes online): look up …",
    "Talking: say that again · new topic · speak slower · speak faster · call yourself …",
    "Power: game mode · leave game mode · turn off the AI",
    "Your own words work too (AI on): put dentist on Friday at 3 · give me twenty minutes · my sister's birthday is March 4. I'll say what I'll do and wait for yes.",
    "Anything else is a question for the AI.",
])

_HELP = {
    "help", "help me", "what can you do", "what can i say", "what can i ask you", "what can i ask",
    "what commands do you know", "what are your commands", "list your commands", "how do i use you",
    "how do you work", "what do you do", "what are you able to do", "what can you help me with",
}
_SLOWER = {
    "speak slower", "talk slower", "speak more slowly", "talk more slowly", "slow down", "slower",
    "slow down please", "you're talking too fast", "youre talking too fast", "you talk too fast",
}
_FASTER = {
    "speak faster", "talk faster", "speak more quickly", "talk more quickly", "speed up", "faster",
    "hurry up", "you're talking too slow", "youre talking too slow", "you talk too slow", "you talk too slowly",
}
_VOLUME = {
    "louder", "speak up", "speak louder", "talk louder", "turn it up", "turn the volume up", "volume up",
    "turn up the volume", "turn it down", "turn the volume down", "volume down", "turn down the volume",
    "mute", "unmute", "softer", "speak softer", "talk softer", "be louder",
}
_POWER_OFF = {
    "turn off the ai", "turn the ai off", "turn yourself off", "switch off the ai", "switch the ai off",
    "shut yourself down", "shut down the ai", "power off", "power down", "ai off", "go to sleep",
}
_GAME_LOAD = {
    "how much is the game using", "how much gpu is the game using", "how much is my game using",
    "how hard is the game working", "how hard is my gpu working", "how hard is the graphics card working",
    "how busy is my gpu", "how busy is the gpu", "how busy is the graphics card", "how busy is my graphics card",
    "what's using my gpu", "whats using my gpu", "what is using my gpu", "what's using the graphics card",
    "whats using the graphics card", "is the game using a lot", "is my game heavy", "gpu usage", "game gpu usage",
    "should you turn off for this game", "should you step aside", "can you stay on while i game",
}
_GAME_ON = {"game mode", "switch to game mode", "go to game mode", "enter game mode", "gaming mode", "turn on game mode", "i'm gaming", "im gaming"}
_GAME_OFF = {"leave game mode", "exit game mode", "stop game mode", "turn off game mode", "come back", "load the brain", "wake up"}


def _local_extra(phrase: str, original: str) -> QuickCommand | None:
    """Phrases that name one local action and carry no extra words."""
    del original
    if phrase in _HELP:
        return QuickCommand("help")
    if phrase in _SLOWER:
        return QuickCommand("voice_speed", seconds=-10)
    if phrase in _FASTER:
        return QuickCommand("voice_speed", seconds=10)
    if phrase in _VOLUME:
        return QuickCommand("volume")
    if phrase in _POWER_OFF:
        return QuickCommand("power_off")
    if phrase in _GAME_LOAD:
        return QuickCommand("game_load")
    if phrase in _GAME_ON:
        return QuickCommand("game_mode")
    if phrase in _GAME_OFF:
        return QuickCommand("leave_game")
    if phrase in {
        "check for updates",
        "check for an update",
        "check for update",
        "are there any updates",
        "is there an update",
        "is babysitter up to date",
        "are you up to date",
    }:
        return QuickCommand("check_update")
    if phrase in {
        "update babysitter",
        "update the app",
        "update the application",
        "update the software",
        "update yourself",
        "install the update",
        "install updates",
    }:
        return QuickCommand("apply_update")
    if phrase in {
        "check my drive",
        "whats on my drive",
        "what's on my drive",
        "show my drive",
        "show my google drive",
    }:
        return QuickCommand("drive")
    if phrase in {
        "check my school email",
        "check school email",
        "school email",
        "read my school email",
    }:
        return QuickCommand("school_mail")
    if phrase in {
        "check blackboard",
        "whats on blackboard",
        "what's on blackboard",
        "what is on blackboard",
        "show blackboard",
    }:
        return QuickCommand("blackboard")
    if phrase in {
        "what am i writing",
        "what i'm writing",
        "what am i writing right now",
        "read my draft",
        "read this draft",
        "read my paper",
        "what document am i writing",
    }:
        return QuickCommand("draft")
    if phrase in {
        "what is my next reminder",
        "what's my next reminder",
        "whats my next reminder",
        "when is my next reminder",
        "when's my next reminder",
        "whens my next reminder",
        "next reminder",
        "what reminders do i have",
        "do i have a reminder",
        "do i have any reminders",
        "what have i got coming up",
        "what have i got on",
        "what's coming up",
        "whats coming up",
        "what is coming up",
        "anything coming up",
        "is anything coming up",
        "do i have anything coming up",
        "what do i have coming up",
        "what's next on my list",
        "what's on my list",
    }:
        return QuickCommand("next_reminder")
    if phrase in {
        "cancel my reminder",
        "cancel the reminder",
        "delete my reminder",
        "delete the reminder",
        "clear my reminder",
        "clear the reminder",
    }:
        return QuickCommand("cancel_reminder")
    if phrase in {
        "say that again",
        "repeat that",
        "repeat the last thing",
        "what did you say",
        "come again",
    }:
        return QuickCommand("repeat")
    if phrase in {
        "stop talking",
        "stop speaking",
        "be quiet",
        "hush",
        "that's enough",
        "thats enough",
    }:
        return QuickCommand("hush")
    if phrase in {"pin that", "pin this", "pin it", "pin the reply"}:
        return QuickCommand("pin")
    return None


_ONES = {
    "one": 1,
    "two": 2,
    "three": 3,
    "four": 4,
    "five": 5,
    "six": 6,
    "seven": 7,
    "eight": 8,
    "nine": 9,
}
_TEENS = {
    "ten": 10,
    "eleven": 11,
    "twelve": 12,
    "thirteen": 13,
    "fourteen": 14,
    "fifteen": 15,
    "sixteen": 16,
    "seventeen": 17,
    "eighteen": 18,
    "nineteen": 19,
}
_TENS = {"twenty": 20, "thirty": 30, "forty": 40, "fifty": 50, "sixty": 60, "seventy": 70, "eighty": 80, "ninety": 90}
_COUNT = {**_ONES, **_TEENS, **_TENS, "zero": 0}
_HOUR_TOKEN = (
    r"midnight|noon|twelve|eleven|ten|nine|eight|seven|six|five|four|three|two|one|\d{1,2}"
)
_MINUTE_TOKEN = (
    r"(?:twenty|thirty|forty|fifty)(?:\s+(?:one|two|three|four|five|six|seven|eight|nine))?"
    r"|nineteen|eighteen|seventeen|sixteen|fifteen|fourteen|thirteen|twelve|eleven|ten"
    r"|nine|eight|seven|six|five|four|three|two|one"
    r"|half|quarter|o'clock|oclock|\d{1,2}"
)
_SHIFT_RE = re.compile(
    rf"\b(?:a\s+)?(quarter|half)\s+(past|after|to|till|til)\s+({_HOUR_TOKEN})(?:\s+(am|pm))?\b"
)
_AT_RE = re.compile(
    rf"\bat\s+({_HOUR_TOKEN})(?:\s+({_MINUTE_TOKEN}))?(?:\s+(am|pm))?\b"
)
# "Remind me 6 pm stretch": a clock with am or pm needs no "at" in front.
_AMPM_RE = re.compile(
    rf"\b({_HOUR_TOKEN})(?:\s+({_MINUTE_TOKEN}))?\s+(am|pm)\b"
)
_REL_RE = re.compile(
    r"\bin\s+(an?\s+hour\s+and\s+a\s+half|hour\s+and\s+a\s+half|a\s+minute\s+and\s+a\s+half"
    r"|half\s+an?\s+hour|half\s+a\s+minute|an?\s+hour|an?\s+minute|an?\s+second"
    r"|(?:[a-z]+(?:\s+[a-z]+)?|\d+)(?:\s+and\s+a\s+half)?"
    r"\s+(?:seconds|second|minutes|minute|hours|hour))\b"
)
_BARE_AMPM = re.compile(r"(\d{1,2})(?::(\d{2}))?\s*(am|pm)")
_BARE_CLOCK = re.compile(r"(\d{1,2}):(\d{2})")
_DURATION_RE = re.compile(
    r"^(an hour and a half|a hour and a half|hour and a half|a minute and a half"
    r"|half an hour|half a hour|half hour|half a minute|an hour|a hour|a minute|a second)"
    r"|^((?:[a-z]+(?:\s+[a-z]+)?)|\d+)(?:\s+and\s+a\s+half)?"
    r"\s+(seconds|second|minutes|minute|hours|hour)\b"
)


def reminder_fields(text: str, when_text: str, now: datetime) -> tuple[str, str]:
    """The words to keep, and the clock time as text. An empty clock means it will not ring."""
    note = " ".join((text or "").split())
    clock_text = " ".join((when_text or "").split())
    located = _locate_when(clock_text, now) if clock_text else None
    if located is None and note:
        located = _locate_when(note, now)
        if located is not None and not clock_text:
            note = _cut_when(note, located[1]) or "Reminder"
    elif located is not None and not clock_text:
        note = _cut_when(note, located[1]) or "Reminder"
    moment = None if located is None else located[0]
    if not note:
        note = "Reminder"
    due = moment.isoformat(timespec="seconds") if moment else ""
    return note, due


_FOR_CLOCK = re.compile(
    r"^(?:for\s+)?(\d{1,2}(?::\d{2})?(?:\s*(?:am|pm|a\.m\.?|p\.m\.?))?)"
    r"(?=\s*$|\s+(?:to|that|about|so|tomorrow|today|tonight|on|next|this|in the)\b)",
    re.IGNORECASE,
)


def _for_clock(detail: str, *, alarm: bool = False) -> str:
    """ "for 5 to call mom" and an alarm's bare "7" name a clock time: "at 5 …", "at 7".

    Before 0.29.0, "set a reminder for 5 to call mom" was saved with no time at
    all. "For 5 minutes" is a length of time and is left alone, and a bare
    number only counts after an alarm's words ("set an alarm for 7").
    """
    text = detail.strip()
    starts_with_for = text.lower().startswith("for ")
    if not starts_with_for and not alarm:
        return detail
    # "set a reminder for 5 minutes to stretch" is "in 5 minutes".
    length = re.match(
        r"^for\s+((?:\d+|a|an|one|two|three|four|five|ten|fifteen|twenty|thirty|forty five|a couple of|a few)\s+"
        r"(?:seconds?|secs?|minutes?|mins?|hours?|hrs?))\b",
        text,
        re.IGNORECASE,
    )
    if length:
        return f"in {length.group(1)}{text[length.end():]}"
    match = _FOR_CLOCK.match(text)
    if not match:
        return detail
    return f"at {match.group(1)}{text[match.end():]}"


def _reminder(phrase: str, original: str) -> QuickCommand | None:
    for label in _REMINDER_LABELS:
        if phrase != label and not phrase.startswith(label + " "):
            continue
        detail = _tail(original, label)
        if not detail:
            return None
        detail = _for_clock(detail, alarm=label in _ALARM_LABELS)
        now = datetime.now().astimezone()
        located = _locate_when(detail, now)
        if located is None:
            # Spoken numbers: "set a reminder for one forty one" (a real reminder
            # on his PC, saved with no time) and "set an alarm for seven". Read
            # as "at …", kept only when a clock time comes straight after "at".
            lowered = detail.lower()
            rest = detail[4:] if lowered.startswith("for ") else (detail if label in _ALARM_LABELS and not lowered.startswith("at ") else "")
            if rest:
                retry = f"at {rest}"
                found = _locate_when(retry, now)
                if found is not None and found[1][0] <= 3:
                    detail, located = retry, found
        if located is None:
            if label in _NEEDS_A_TIME:
                return None  # "ping me the details", "wake me up inside": not reminders
            first = detail.split()[0].lower().strip(",.") if detail.split() else ""
            if first in _ASKING - {"when", "if"}:
                return None  # "remind me what photosynthesis is" is a question
            return QuickCommand("remind", detail=detail, when="")
        moment, span = located
        waking = label.startswith("wake")
        if waking and not re.search(r"\b(?:am|pm|a\.m|p\.m|noon|midnight|tonight|evening|afternoon)\b", detail.lower()) and moment.hour >= 13:
            # "Wake me up at 7" means the morning, not 7 this evening: the
            # same day's morning if it is still ahead, else the next one.
            morning = _wall_clock(moment.date(), moment.hour - 12, moment.minute, now)
            moment = morning if morning > now else _wall_clock(moment.date() + timedelta(days=1), moment.hour - 12, moment.minute, now)
        alarm = label in _ALARM_LABELS
        detail = _cut_when(detail, span) or ("Wake up" if waking else "Alarm" if alarm else "Reminder")
        return QuickCommand("remind", detail=detail, when=moment.isoformat(timespec="seconds"))
    return None


def clock_in(text: str, now: datetime) -> datetime | None:
    """The next time this sentence names. None when it names no clock time."""
    found = _locate_when(text, now, clocks_only=True)
    return None if found is None else found[0]


def _wall_clock(day, hour: int, minute: int, now: datetime) -> datetime:
    """This clock time on that day, with the offset that day really has.

    datetime.now().astimezone() carries today's fixed offset. Reused for
    tomorrow across a daylight-saving change, it put the reminder an hour
    off. A time in this PC's own zone takes that day's offset instead.
    """
    zone = now.tzinfo
    if zone is not None and now.utcoffset() == now.astimezone().utcoffset():
        return datetime(day.year, day.month, day.day, hour, minute).astimezone()
    return datetime(day.year, day.month, day.day, hour, minute, tzinfo=zone)


def _on_day(now: datetime, days: int, hour: int, minute: int) -> datetime:
    day = (now + timedelta(days=days)).date()
    return _wall_clock(day, hour, minute, now)


def _next_clock(
    hour: int,
    minute: int,
    ampm: str | None,
    now: datetime,
    earliest_day: int = 0,
    *,
    absolute: bool = False,
) -> datetime | None:
    if minute < 0 or minute > 59 or hour < 0 or hour > 23:
        return None
    if absolute:
        hours = [hour]
    elif ampm:
        if hour == 0 or hour > 12:
            return None
        chosen = 0 if hour == 12 and ampm == "am" else hour % 12
        if ampm == "pm" and chosen != 12:
            chosen += 12
        if hour == 12 and ampm == "pm":
            chosen = 12
        hours = [chosen]
    elif hour > 12:
        hours = [hour]
    elif hour == 0:
        hours = [0]
    elif hour == 12:
        # Bare 12 is noon. Midnight is the word midnight, or 12 am.
        hours = [12]
    else:
        hours = [hour, hour + 12]
    best: datetime | None = None
    for extra in (earliest_day, earliest_day + 1):
        day = (now + timedelta(days=extra)).date()
        for chosen_hour in hours:
            candidate = _wall_clock(day, chosen_hour, minute, now)
            if candidate <= now:
                continue
            if best is None or candidate < best:
                best = candidate
    return best


def _without_clock(detail: str) -> str:
    located = _locate_when(detail, datetime.now().astimezone())
    if located is None:
        cleaned = re.sub(r"\btomorrow\b", " ", detail, flags=re.IGNORECASE)
        return " ".join(cleaned.split()).strip(" .,")
    return _cut_when(detail, located[1])


def _fold_clock(text: str) -> tuple[str, list[int]]:
    """Lower case for matching, and where each folded character sits in the original.

    ``a.m.`` becomes ``am`` and a hyphen becomes a space. The index list maps
    a folded position back onto the note the person actually said.
    """
    raw = text or ""
    lower = raw.lower()
    folded: list[str] = []
    origin: list[int] = []
    index = 0
    while index < len(lower):
        if lower.startswith(("a.m", "p.m"), index) and index > 0 and lower[index - 1].isdigit():
            folded.append(" ")  # "9a.m." is "9 am"
            origin.append(index)
        if lower.startswith(("a.m.", "p.m."), index):
            word = "am" if lower[index] == "a" else "pm"
            folded.extend(word)
            origin.extend((index, index))
            index += 4
            continue
        if lower.startswith(("a.m", "p.m"), index):
            word = "am" if lower[index] == "a" else "pm"
            folded.extend(word)
            origin.extend((index, index))
            index += 3
            continue
        if (
            lower.startswith(("am", "pm"), index)
            and index > 0
            and lower[index - 1].isdigit()
            and (index + 2 >= len(lower) or not lower[index + 2].isalpha())
        ):
            # "6pm" reads as "6 pm": glued, the time was never found, so a
            # reminder typed "at 6pm" was saved with no time and never rang.
            folded.append(" ")
            origin.append(index)
        folded.append(" " if lower[index] == "-" else lower[index])
        origin.append(index)
        index += 1
    return "".join(folded), origin


def _map_span(origin: list[int], span: tuple[int, int], length: int) -> tuple[int, int]:
    start, end = span
    if not origin or start >= len(origin):
        return length, length
    orig_start = origin[min(start, len(origin) - 1)]
    orig_end = length if end >= len(origin) else origin[end]
    return orig_start, max(orig_start, orig_end)


def _cover_words(folded: str, span: tuple[int, int], day_span: tuple[int, int] | None = None) -> tuple[int, int]:
    """Include a leading 'at' and the day words ("tomorrow", "on Friday"), so they leave the note."""
    start, end = span
    lead = re.search(r"\bat\s+$", folded[:start])
    if lead:
        start = lead.start()
    word = re.search(r"\btomorrow\b", folded)
    if word:
        start = min(start, word.start())
        end = max(end, word.end())
    if day_span is not None:
        start = min(start, day_span[0])
        end = max(end, day_span[1])
    part = re.search(r"\b(?:this|in the|tomorrow)\s+(?:morning|afternoon|evening)\b|\btonight\b", folded)
    if part:
        start = min(start, part.start())
        end = max(end, part.end())
    return start, end


_WEEKDAYS = {
    "monday": 0, "tuesday": 1, "wednesday": 2, "thursday": 3, "friday": 4, "saturday": 5, "sunday": 6,
}
_MONTHS = {
    "january": 1, "jan": 1, "february": 2, "feb": 2, "march": 3, "mar": 3, "april": 4, "apr": 4,
    "may": 5, "june": 6, "jun": 6, "july": 7, "jul": 7, "august": 8, "aug": 8,
    "september": 9, "sept": 9, "sep": 9, "october": 10, "oct": 10, "november": 11, "nov": 11,
    "december": 12, "dec": 12,
}
_ORDINALS = {
    "first": 1, "second": 2, "third": 3, "fourth": 4, "fifth": 5, "sixth": 6, "seventh": 7, "eighth": 8,
    "ninth": 9, "tenth": 10, "eleventh": 11, "twelfth": 12, "thirteenth": 13, "fourteenth": 14,
    "fifteenth": 15, "sixteenth": 16, "seventeenth": 17, "eighteenth": 18, "nineteenth": 19,
    "twentieth": 20, "thirtieth": 30, "thirty first": 31,
}
for _word, _n in list(_ORDINALS.items()):
    if 1 <= _n <= 9:
        _ORDINALS[f"twenty {_word}"] = 20 + _n
_DAY_NUMBER = r"(\d{1,2})(?:st|nd|rd|th)?|(" + "|".join(sorted(_ORDINALS, key=len, reverse=True)) + r")"
_MONTH_NAMES = "|".join(sorted(_MONTHS, key=len, reverse=True))
_MONTH_FIRST = re.compile(rf"\b(?:on\s+)?(?:the\s+)?({_MONTH_NAMES})\.?\s+(?:the\s+)?(?:{_DAY_NUMBER})\b")
# "On the 1st", "on the fifteenth": a day of this month, or next month once it has gone.
_BARE_DATE = re.compile(
    r"\bon\s+the\s+(?:(\d{1,2})(?:st|nd|rd|th)|(" + "|".join(sorted(_ORDINALS, key=len, reverse=True)) + r"))\b"
    # Only as a date when a time, the end, or the note follows: "on the 2nd floor" is a place.
    r"(?=\s*$|\s*[,.]|\s+(?:at|to|about|for|by|in the|morning|afternoon|evening|night|remind)\b)"
)
_DAY_FIRST = re.compile(rf"\b(?:on\s+)?the\s+(?:{_DAY_NUMBER})\s+of\s+({_MONTH_NAMES})\b")
_WEEKDAY_RE = re.compile(r"\b(?:on\s+)?(?:(next|this|coming|this coming)\s+)?(monday|tuesday|wednesday|thursday|friday|saturday|sunday)\b")
_DAY_AFTER = re.compile(r"\b(?:the\s+)?day after tomorrow\b")
_IN_DAYS = re.compile(
    r"\bin\s+(\d+|a couple of|an?|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|fourteen|twenty|thirty)\s+"
    r"(days?|weeks?)\b"
)


def _meridian(hour: int, ampm: str | None) -> str | None:
    """am or pm for a bare hour, from what the sentence implies.

    "day" (a day was named: "tomorrow at 3", "Friday at 9"): 1 to 5 is the
    afternoon, because nobody books the dentist at 3 AM; 6 to 11 the morning,
    since "tomorrow at 6" is as often an early start as an evening.
    "tonight": 1 to 4 is after midnight, the rest the evening.
    """
    if ampm in {"am", "pm"}:
        return ampm
    if ampm == "day":
        return "pm" if 1 <= hour <= 5 else "am" if 6 <= hour <= 11 else None
    if ampm == "tonight":
        return "am" if 1 <= hour <= 4 else "pm" if 5 <= hour <= 11 else None
    return None


def _day_number(digits: str | None, word: str | None) -> int | None:
    if digits:
        return int(digits)
    return _ORDINALS.get(" ".join((word or "").split()))


def _named_day(folded: str, now: datetime) -> tuple[int, tuple[int, int], int] | None:
    """Days from today that the words name, their slice, and how many days it may roll on (0: never).

    "Friday" said on a Friday after the time has passed means next Friday, so
    a weekday naming today may move on seven days. A date never moves.
    """
    after = _DAY_AFTER.search(folded)
    if after:
        return 2, after.span(), 0
    ahead = _IN_DAYS.search(folded)
    if ahead:
        count = 1 if ahead.group(1) in {"a", "an", "one"} else 2 if ahead.group(1) == "a couple of" else _count_words(ahead.group(1))
        if count is not None and 0 < count <= 366:
            days = count * (7 if ahead.group(2).startswith("week") else 1)
            return days, ahead.span(), 0
    for pattern, month_group, digit_group, word_group in ((_MONTH_FIRST, 1, 2, 3), (_DAY_FIRST, 3, 1, 2)):
        match = pattern.search(folded)
        if not match:
            continue
        number = _day_number(match.group(digit_group), match.group(word_group))
        month = _MONTHS[match.group(month_group)]
        if number is None or not 1 <= number <= 31:
            continue
        today = now.date()
        # February 29 waits for the next leap year; any other date is this year or next.
        for year in range(today.year, today.year + (5 if (month, number) == (2, 29) else 2)):
            try:
                day = date(year, month, number)
            except ValueError:
                day = None
            if day is not None and day >= today:
                return (day - today).days, match.span(), 0
        return None
    match = _BARE_DATE.search(folded)
    if match:
        number = _day_number(match.group(1), match.group(2))
        if number is not None and 1 <= number <= 31:
            today = now.date()
            year, month = today.year, today.month
            # Today counts (the time may still be ahead); the 31st skips short months.
            # Said on the day after its time has gone, it rolls to the next month that has it.
            found: list[date] = []
            for _ in range(15):
                try:
                    day = date(year, month, number)
                except ValueError:
                    day = None
                if day is not None and day >= today:
                    found.append(day)
                    if len(found) == 2:
                        break
                year, month = (year + 1, 1) if month == 12 else (year, month + 1)
            if found:
                roll = (found[1] - found[0]).days if len(found) == 2 and found[0] == today else 0
                return (found[0] - today).days, match.span(), roll
    match = _WEEKDAY_RE.search(folded)
    if match:
        ahead = (_WEEKDAYS[match.group(2)] - now.weekday()) % 7
        if match.group(1) == "next" and ahead == 0:
            ahead = 7
        return ahead, match.span(), 7 if ahead == 0 else 0
    return None


def _cut_when(detail: str, span: tuple[int, int]) -> str:
    start, end = span
    kept = detail[:start] + " " + detail[end:]
    return " ".join(kept.split()).strip(" .,")


def _count_words(text: str) -> int | None:
    parts = (text or "").split()
    if len(parts) == 1 and parts[0].isdigit():
        return int(parts[0])
    if len(parts) == 1:
        return _COUNT.get(parts[0])
    if len(parts) == 2 and parts[0] in _TENS and parts[1] in _ONES:
        return _TENS[parts[0]] + _ONES[parts[1]]
    return None


def _minute_value(word: str) -> int | None:
    word = (word or "").strip()
    if word in {"", "o'clock", "oclock"}:
        return 0
    if word == "half":
        return 30
    if word == "quarter":
        return 15
    if word in _MINUTE_WORDS and " " not in word and "-" not in word:
        return _MINUTE_WORDS[word]
    value = _count_words(word)
    if value is None or value > 59:
        return None
    return value


def _to_24(hour: int, ampm: str) -> int:
    if hour == 12 and ampm == "am":
        return 0
    if hour == 12 and ampm == "pm":
        return 12
    if ampm == "pm" and hour < 12:
        return hour + 12
    return hour


def _absolute_shift(base: int, delta: int, now: datetime, earliest: int) -> datetime | None:
    total = (base * 60 + delta) % (24 * 60)
    return _next_clock(total // 60, total % 60, None, now, earliest, absolute=True)


def _from_shift(match: re.Match[str], now: datetime, earliest: int, implied: str | None = None) -> datetime | None:
    kind, direction, hour_token, ampm = match.group(1), match.group(2), match.group(3), match.group(4) or implied
    delta = 30 if kind == "half" else 15
    if direction in {"to", "till", "til"}:
        delta = -delta
    if hour_token == "midnight":
        return _absolute_shift(0, delta, now, earliest)
    if hour_token == "noon":
        return _absolute_shift(12, delta, now, earliest)
    hour = int(hour_token) if hour_token.isdigit() else _HOUR_WORDS.get(hour_token)
    if hour is None:
        return None
    ampm = _meridian(hour, ampm)
    if ampm:
        if hour == 0 or hour > 12:
            return None
        return _absolute_shift(_to_24(hour, ampm), delta, now, earliest)
    if hour == 12:
        stayed = 12 * 60 + delta
        if 12 * 60 <= stayed < 13 * 60:
            return _absolute_shift(12, delta, now, earliest)
        best: datetime | None = None
        for base in (0, 12):
            moment = _absolute_shift(base, delta, now, earliest)
            if moment is not None and (best is None or moment < best):
                best = moment
        return best
    if hour > 12:
        return _absolute_shift(hour, delta, now, earliest)
    best = None
    for meridian in ("am", "pm"):
        moment = _absolute_shift(_to_24(hour, meridian), delta, now, earliest)
        if moment is not None and (best is None or moment < best):
            best = moment
    return best


def _from_at(match: re.Match[str], now: datetime, earliest: int, implied: str | None = None) -> datetime | None:
    word = match.group(1)
    minute_word = match.group(2) or ""
    ampm = match.group(3) or implied
    minute = _minute_value(minute_word)
    if minute is None:
        return None
    if word == "midnight":
        # Hour 0 on the 24-hour clock: "am" with hour 0 is refused as a
        # 12-hour reading, so "at midnight" never rang.
        return _next_clock(0, minute, None, now, earliest, absolute=True)
    if word == "noon":
        return _next_clock(12, minute, "pm", now, earliest)
    hour = int(word) if word.isdigit() else _HOUR_WORDS.get(word)
    if hour is None:
        return None
    return _next_clock(hour, minute, _meridian(hour, ampm), now, earliest)


def _relative_seconds(piece: str) -> int | None:
    text = " ".join((piece or "").split())
    named = {
        "an hour and a half": 90 * 60,
        "a hour and a half": 90 * 60,
        "hour and a half": 90 * 60,
        "a minute and a half": 90,
        "half an hour": 30 * 60,
        "half a hour": 30 * 60,
        "half hour": 30 * 60,
        "half a minute": 30,
        "an hour": 3600,
        "a hour": 3600,
        "a minute": 60,
        "an minute": 60,
        "a second": 1,
        "an second": 1,
    }
    if text in named:
        return named[text]
    match = re.fullmatch(
        r"((?:[a-z]+(?:\s+[a-z]+)?)|\d+)(?:\s+and\s+a\s+half)?\s+(seconds|second|minutes|minute|hours|hour)",
        text,
    )
    if not match:
        return None
    count = _count_words(match.group(1))
    if count is None:
        return None
    unit = match.group(2)
    half = "and a half" in text
    if unit.startswith("hour"):
        seconds = count * 3600 + (1800 if half else 0)
    elif unit.startswith("minute"):
        seconds = count * 60 + (30 if half else 0)
    elif half:
        return None
    else:
        seconds = count
    if seconds < 1 or seconds > 24 * 3600:
        return None
    return seconds


def _locate_when(
    text: str, now: datetime, *, clocks_only: bool = False
) -> tuple[datetime, tuple[int, int]] | None:
    """The moment, and the slice of text that named it."""
    if not (text or "").strip():
        return None
    folded, origin = _fold_clock(text)
    named = None if clocks_only else _named_day(folded, now)
    day_span = named[1] if named else None

    def placed(moment: datetime, span: tuple[int, int]) -> tuple[datetime, tuple[int, int]]:
        return moment, _map_span(origin, _cover_words(folded, span, day_span), len(text))

    earliest = 1 if re.search(r"\btomorrow\b", folded) else 0
    if named is not None:
        earliest = named[0]
    # "Tomorrow morning at 8", "Friday evening at 7": the part of the day says am or pm.
    implied = (
        "am" if re.search(r"\bmorning\b", folded)
        else "pm" if re.search(r"\b(?:afternoon|evening)\b", folded)
        else "tonight" if re.search(r"\btonight\b", folded)
        else "day" if (named is not None or earliest)
        else None
    )

    def on_that_day(read) -> datetime | None:
        moment = read(earliest)
        if moment is not None and named is not None and moment.date() != (now + timedelta(days=earliest)).date():
            # The time on the named day has gone: the same weekday next week, or
            # for a date, no reading at all (it never slides to the day after).
            moment = read(earliest + named[2]) if named[2] else None
        return moment

    colon = re.search(r"(?:\bat\s+)?\b(\d{1,2}):(\d{2})\s*(am|pm)?\b", folded)
    if colon:
        moment = on_that_day(
            lambda day: _next_clock(
                int(colon.group(1)), int(colon.group(2)), _meridian(int(colon.group(1)), colon.group(3) or implied), now, day
            )
        )
        if moment is not None:
            return placed(moment, colon.span())
    for pattern, reader in ((_SHIFT_RE, _from_shift), (_AT_RE, _from_at), (_AMPM_RE, _from_at)):
        match = pattern.search(folded)
        if not match:
            continue
        moment = on_that_day(lambda day, match=match, reader=reader: reader(match, now, day, implied))
        if moment is None:
            continue
        return placed(moment, match.span())
    if clocks_only:
        return None
    if named is not None and named[0] == 0 and named[2] and _BARE_DATE.fullmatch(folded[named[1][0]:named[1][1]]):
        # "On the 31st to pay", said on the 31st after 9: the next month's.
        morning = _on_day(now, 0, 9, 0)
        return placed(morning if morning > now else _on_day(now, named[2], 9, 0), named[1])
    if named is not None and named[0] > 0 and not _REL_RE.search(folded):
        said = folded[named[1][0]:named[1][1]]
        # "Remind me on Friday to pay rent": that morning, like "tomorrow". A
        # bare weekday inside the note ("the bins are Thursday") stays words.
        if not (_WEEKDAY_RE.fullmatch(said) and re.match(r"(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday)\b", said)):
            return placed(_on_day(now, named[0], 9, 0), named[1])
    stripped = folded.strip()
    pad = len(folded) - len(folded.lstrip())
    numbered = _BARE_AMPM.fullmatch(stripped)
    if numbered:
        moment = _next_clock(
            int(numbered.group(1)),
            int(numbered.group(2) or 0),
            numbered.group(3),
            now,
            earliest,
        )
        if moment is not None:
            return placed(moment, (pad, pad + len(stripped)))
    hours = _BARE_CLOCK.fullmatch(stripped)
    if hours:
        hour = int(hours.group(1))
        minute = int(hours.group(2))
        if 0 <= hour <= 23:
            moment = _next_clock(hour, minute, None, now, earliest)
            if moment is not None:
                return placed(moment, (pad, pad + len(stripped)))
    if re.fullmatch(r"tomorrow", stripped):
        return placed(_on_day(now, 1, 9, 0), (pad, pad + len(stripped)))
    relative = _REL_RE.search(folded)
    if relative:
        seconds = _relative_seconds(relative.group(1))
        span = relative.span()
        # "In 1 hour 30 minutes": the second part counts too, and leaves the note.
        while seconds is not None:
            more = re.match(r"\s+(?:and\s+)?", folded[span[1]:])
            after = folded[span[1] + (more.end() if more else 0):]
            extra = _DURATION_RE.match(after)
            part = _relative_seconds(extra.group(1) or extra.group(0)) if extra else None
            if part is None or part >= seconds or seconds + part > 24 * 3600:
                break
            seconds += part
            span = (span[0], span[1] + (more.end() if more else 0) + extra.end())
        if seconds is not None and not earliest:
            # Counted on the real clock: across a clock change the wall time is the new one.
            return placed((now + timedelta(seconds=seconds)).astimezone(), span)
    if earliest:
        word = re.search(r"\btomorrow\b", folded)
        if word:
            return placed(_on_day(now, 1, 9, 0), word.span())
    morning = re.search(r"\b(?:first thing )?in the morning\b|\bfirst thing\b", folded)
    # Only when no clock is said: "six thirty in the morning" is read as 6:30 by the caller's retry.
    said_a_number = re.search(r"\b(?:\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\b", folded)
    if morning and not clocks_only and not said_a_number:
        # "Remind me to call the bank in the morning": the next 9 o'clock.
        today = _on_day(now, 0, 9, 0)
        return placed(today if today > now else _on_day(now, 1, 9, 0), morning.span())
    return None


def spoken_clock(moment: datetime) -> str:
    return moment.strftime("%I:%M %p").lstrip("0")


def spoken_when(moment: datetime, now: datetime | None = None) -> str:
    """The clock, plus tomorrow when the time is not today."""
    clock = spoken_clock(moment)
    current = now or datetime.now().astimezone()
    if moment.date() == current.date():
        return clock
    if moment.date() == (current + timedelta(days=1)).date():
        return f"{clock} tomorrow"
    ahead = (moment.date() - current.date()).days
    if 1 < ahead < 7:
        return f"{clock} on {moment.strftime('%A')}"
    return f"{clock} on {moment.strftime('%A, %B')} {moment.day}"


def when_from(text: str, now: datetime) -> datetime | None:
    """A clock time, a bare '6:00 PM', 'tomorrow', or 'in 20 minutes'. None when the words name no time."""
    found = _locate_when(text, now)
    return None if found is None else found[0]


def _duration_in(tail: str) -> tuple[int, str] | None:
    """Seconds, and the words after 'to' or 'for'. None when the tail names no length."""
    text = " ".join((tail or "").split())
    match = _DURATION_RE.match(text)
    if not match:
        return None
    seconds = _relative_seconds(match.group(1) or match.group(0))
    rest = text[match.end() :].strip()
    if seconds is None:
        return None
    # "An hour thirty": after hours, a bare number is minutes.
    if seconds % 3600 == 0:
        bare_minutes = re.match(r"(?:and\s+)?(\d{1,2}|[a-z]+(?: [a-z]+)?)(?=\s*$|\s+(?:to|for)\b)", rest)
        count = _count_words(bare_minutes.group(1)) if bare_minutes else None
        if count is not None and 0 < count < 60:
            seconds += count * 60
            rest = rest[bare_minutes.end():].strip()
    # "1 hour 30 minutes", "an hour and 15 minutes": the parts add up.
    for _ in range(2):
        more = _DURATION_RE.match(re.sub(r"^and\s+", "", rest))
        if not more:
            break
        part = _relative_seconds(more.group(1) or more.group(0))
        if part is None or part >= seconds:
            break
        seconds += part
        rest = re.sub(r"^and\s+", "", rest)[more.end() :].strip()
    if seconds > 24 * 3600:
        return None
    purpose = ""
    led = re.match(r"(?:to|for)\s+(.+)$", rest)
    if led:
        purpose = led.group(1).strip(" .")
    elif rest:
        return None
    return seconds, purpose


def _timer_command(phrase: str, original: str) -> QuickCommand | None:
    match = re.search(r"\btimer(?:\s+for)?\s+(.+)$", phrase)
    if not match:
        return None
    parsed = _duration_in(match.group(1))
    if parsed is None:
        # "Set a timer 10", "timer for ten": a number with no unit is minutes.
        bare = re.fullmatch(r"(\d{1,3}|[a-z]+(?: [a-z]+)?)(?:\s+(?:for|to)\s+(.+))?", match.group(1).strip())
        count = _count_words(bare.group(1)) if bare else None
        if count is None or not 0 < count <= 180:
            return None
        parsed = (count * 60, (bare.group(2) or "").strip(" ."))
    seconds, purpose = parsed
    if purpose:
        raw = re.search(rf"\b(?:to|for)\s+{re.escape(purpose)}\s*$", original, flags=re.IGNORECASE)
        if raw:
            purpose = original[raw.start() :].split(None, 1)[-1].strip(" .")
    return QuickCommand("timer", seconds=seconds, detail=purpose)


def _timer_as_reminder(phrase: str, original: str) -> QuickCommand | None:
    """'Set a timer' with no countdown is a reminder. A countdown is handled first."""
    for label in ("set a timer", "set timer", "start a timer", "start timer"):
        if phrase != label and not phrase.startswith(label + " "):
            continue
        now = datetime.now().astimezone()
        detail = _tail(original, label)
        located = _locate_when(detail, now) if detail else None
        if located is None and not detail:
            moment = now + timedelta(minutes=5)
            detail = "Timer"
            when = moment.isoformat(timespec="seconds")
        elif located is not None:
            moment, span = located
            detail = _cut_when(detail, span) or "Timer"
            when = moment.isoformat(timespec="seconds")
        else:
            when = ""
        return QuickCommand("remind", detail=detail or "Timer", when=when)
    return None


def _timer_seconds(phrase: str) -> int:
    match = re.search(r"timer(?: for)? (.+)$", phrase)
    if not match:
        return 0
    parsed = _duration_in(match.group(1))
    if parsed is None:
        return 0
    return parsed[0]


def timer_label(seconds: int) -> str:
    if seconds % 3600 == 0:
        hours = seconds // 3600
        return f"{hours} hour" if hours == 1 else f"{hours} hours"
    if seconds % 60 == 0:
        minutes = seconds // 60
        return f"{minutes} minute" if minutes == 1 else f"{minutes} minutes"
    return f"{seconds} second" if seconds == 1 else f"{seconds} seconds"
