"""Turn a reply into something that can be spoken.

The screen can keep the full answer. The voice gets a short, plain sentence.
Symbols and code fences are left out so they are not read aloud.
"""

from __future__ import annotations

import re


def strip_thinking(text: str) -> str:
    """Drop hidden thinking before anything is spoken or shown."""
    cleaned = re.sub(r"<think>.*?</think>", " ", text or "", flags=re.IGNORECASE | re.DOTALL)
    cleaned = re.sub(r"<think>.*", " ", cleaned, flags=re.IGNORECASE | re.DOTALL)
    return cleaned


def plain_speech(text: str) -> str:
    """Drop markdown, code fences, and thinking. The words stay."""
    text = strip_thinking(text)
    kept: list[str] = []
    skipping_code = False
    for line in (text or "").splitlines():
        stripped = line.strip()
        if stripped.startswith("```"):
            skipping_code = not skipping_code
            continue
        if skipping_code:
            continue
        cleaned = re.sub(r"[*_#`>|]+", "", line)
        cleaned = re.sub(r"\[(.*?)\]\([^)]*\)", r"\1", cleaned)
        cleaned = cleaned.strip()
        if cleaned:
            kept.append(cleaned)
    spoken = " ".join(kept)
    spoken = re.sub(r"\s+", " ", spoken).strip()
    return spoken


def for_speech(text: str) -> str:
    """A short piece for one spoken line."""
    return plain_speech(text)[:400]


# A dot after one of these is not the end of a sentence. "Dr. Smith is here."
_ABBREV = {"mr", "mrs", "ms", "dr", "st", "jr", "sr", "vs", "etc", "prof", "inc", "ltd"}


def _at_sentence_end(spoken: str, index: int) -> bool:
    """True when this mark ends a sentence, not an abbreviation."""
    if spoken[index] not in ".!?":
        return False
    if index + 1 < len(spoken) and spoken[index + 1] != " ":
        return False
    if spoken[index] != ".":
        return True
    start = index
    while start > 0 and spoken[start - 1].isalpha():
        start -= 1
    return spoken[start:index].lower() not in _ABBREV


def first_sentence(text: str) -> str:
    spoken = plain_speech(text)
    if not spoken:
        return ""
    for index in range(len(spoken)):
        if _at_sentence_end(spoken, index):
            return spoken[: index + 1]
    if spoken[-1] not in ".!?":
        return spoken + "."
    return spoken


def remembered_reply(reply: str, limit: int = 900) -> str:
    """What the next turn should still know. The voice keeps the short version."""
    text = strip_thinking(reply or "")
    text = re.sub(r"```", " ", text)
    text = re.sub(r"[*_#>]+", "", text)
    text = re.sub(r"\s+", " ", text).strip()
    if len(text) <= limit:
        return text
    cut = text[:limit].rsplit(" ", 1)[0].rstrip(".,;:")
    return (cut or text[:limit]).rstrip() + "."


def closed_lead(text: str) -> str | None:
    """A piece that is ready to say. None while the opening is still unfinished."""
    lead, rest = lead_and_rest(text)
    if lead and rest:
        return lead
    spoken = plain_speech(text)
    cut = spoken.rfind(",")
    if cut < 1 or cut >= len(spoken) - 1:
        return None
    chunk = spoken[:cut].strip()
    if len(chunk.split()) < 8:
        return None
    if chunk[-1] not in ".!?":
        chunk += "."
    return chunk


def rest_after_lead(lead: str, spoken: str) -> str:
    """The sentences still waiting after the opening line was already sent to the voice."""
    bare = lead[:-1].rstrip() if (lead or "")[-1:] in ".!?" else (lead or "")
    if bare and (spoken or "").startswith(bare):
        return spoken[len(bare) :].lstrip(" \t,.;:!?")
    # The same words with different marks between them: a heading or a list
    # step that became its own sentence when the whole reply was laid out.
    wanted = re.findall(r"[a-z0-9']+", bare.lower())
    found = list(re.finditer(r"[A-Za-z0-9']+", spoken or ""))
    if wanted and len(found) >= len(wanted) and [m.group(0).lower() for m in found[: len(wanted)]] == wanted:
        return spoken[found[len(wanted) - 1].end() :].lstrip(" \t,.;:!?")
    return ""


def lead_and_rest(text: str) -> tuple[str, str]:
    """The first sentence, then everything else that can be read later."""
    spoken = plain_speech(text)
    lead = first_sentence(spoken)
    if not lead:
        return "", ""
    return lead, spoken[len(lead) :].strip()


_YES = {"yes", "yeah", "yep", "yup", "yea", "ya", "sure", "please", "ok", "okay", "absolutely", "definitely", "certainly", "alright"}
_NO = {"no", "nope", "nah", "naw"}
_YES_PHRASES = {
    "tell me more", "read it", "read the rest", "go ahead", "go on", "go for it", "do it", "please do",
    "yes please", "sure thing", "of course", "why not", "sounds good", "that sounds good", "i'd like that",
    "id like that", "i would like that", "keep going", "let's hear it", "lets hear it", "let's do it",
    "lets do it", "carry on", "continue", "more please", "and", "and then", "what else", "go on then",
}
_NO_PHRASES = {
    "no thanks", "no thank you", "thats enough", "that's enough", "stop", "not now", "not right now",
    "maybe later", "later", "i'm good", "im good", "i'm fine", "im fine", "all good", "that's fine",
    "thats fine", "don't bother", "dont bother", "skip it", "forget it", "never mind", "nevermind",
    "no need", "not really", "i'm okay", "im okay", "i'm all set", "im all set", "all set",
    "that's it", "thats it", "that'll do", "thatll do", "pass",
}
# "Yeah, but what about tomorrow?" is a new question, not a yes. A yes or no
# word counts on its own only in a short answer.
_SHORT_ANSWER = 4

# "Okay, thank you." was sent to the AI as a follow-up question (26 Nov 2026):
# the "okay" in front read as a yes. A line made only of thanks and agreement
# words closes the conversation. "Yes, thanks" still means yes.
_THANKS_WORDS = {
    "okay", "ok", "alright", "thanks", "thank", "you", "cool", "great", "perfect", "awesome", "nice", "got", "it",
    "cheers", "much", "so", "very", "sounds", "good", "that", "that's", "thats", "helps", "helped", "appreciate",
    "appreciated", "brilliant", "lovely", "amazing", "wonderful", "makes", "sense", "understood", "gotcha", "kk",
}
_THANKS_MARKS = {"thanks", "thank", "cool", "perfect", "awesome", "got", "cheers", "appreciate", "appreciated",
                 "brilliant", "lovely", "amazing", "wonderful", "sense", "understood", "gotcha", "helps", "helped"}
_EXPLICIT_YES = {"yes", "yeah", "yep", "yup", "yea", "ya", "sure", "please", "absolutely", "definitely", "certainly"}


def is_thanks(text: str) -> bool:
    """True for a closing line such as "okay, thank you", "cool, got it" or "perfect, thanks"."""
    words = re.findall(r"[a-z']+", (text or "").lower())
    if not words or len(words) > 6 or any(word in _EXPLICIT_YES for word in words):
        return False
    return all(word in _THANKS_WORDS for word in words) and any(word in _THANKS_MARKS for word in words)


def remainder_after(spoken_lead: str, reply: str) -> str:
    """The words still unread after the part that was already spoken."""
    plain = plain_speech(reply)
    lead = (spoken_lead or "").strip()
    if lead:
        bare = lead[:-1].rstrip() if lead[-1] in ".!?" else lead
        if bare and plain.startswith(bare):
            return plain[len(bare) :].lstrip(" \t.,!?;:").strip()
    return lead_and_rest(reply)[1]


_RESUME = {"carry on", "what were you saying", "keep going", "continue", "go on"}


def is_resume(text: str) -> bool:
    """True when the user wants the cut-off answer to continue."""
    words = re.findall(r"[a-z']+", (text or "").lower())
    return " ".join(words) in _RESUME


def interrupt_note(heard: str) -> str:
    """What the model is told after a cut-off. Only the words already spoken."""
    spoken = (heard or "").strip()
    if not spoken:
        return "you were interrupted before you spoke."
    return f"you were interrupted after: {spoken}"


def more_answer(text: str) -> str | None:
    """Yes or no to “do you want to know more?” Anything else is a new question."""
    words = re.findall(r"[a-z']+", (text or "").lower())
    if not words:
        return None
    phrase = " ".join(words)
    short = len(words) <= _SHORT_ANSWER
    if phrase in _NO_PHRASES or (words[0] in _NO and short) or is_thanks(text):
        return "no"
    if phrase in _YES_PHRASES or (words[0] in _YES and short):
        return "yes"
    return None


_ONE_WORD_FOLLOWUP = {"why", "how", "when", "where", "who"}


def sentences(text: str) -> list[str]:
    spoken = plain_speech(text)
    if not spoken:
        return []
    found: list[str] = []
    start = 0
    for index, _char in enumerate(spoken):
        if _at_sentence_end(spoken, index) or (spoken[index] in ".!?" and index + 1 == len(spoken)):
            piece = spoken[start : index + 1].strip()
            if piece:
                found.append(piece)
            start = index + 1
    tail = spoken[start:].strip()
    if tail:
        found.append(tail)
    return found


def unread_detail(spoken: str, reply: str) -> str:
    """The part of a reply that was not already shown as the spoken line.

    The window has one line for what was said and another for the rest.
    The rest must not start by repeating that spoken line.
    """
    raw = strip_thinking(reply or "").strip()
    lead = plain_speech(spoken)
    if not raw or not lead:
        return raw
    body, fences = _split_fences(raw)
    body_plain = plain_speech(body)
    if body_plain.startswith(lead):
        body_rest = body_plain[len(lead) :].strip()
    else:
        body_rest = remainder_after(lead, body)
    parts = [part for part in (body_rest, *fences) if part]
    return "\n\n".join(parts).strip()


def _split_fences(text: str) -> tuple[str, list[str]]:
    fences = re.findall(r"```.*?```", text or "", flags=re.DOTALL)
    body = re.sub(r"```.*?```", " ", text or "", flags=re.DOTALL)
    return body, [fence.strip() for fence in fences if fence.strip()]


def voice_and_rest(text: str, detailed: bool = False) -> tuple[str, str]:
    """Two or three sentences to say, and the rest for the screen.

    Code and lists longer than three items stay on the screen. The voice
    says one line about them. A repair answer (detailed) is spoken at
    length instead, steps included; its code blocks still stay on the screen.
    """
    if detailed:
        return _detailed_voice_and_rest(text)
    parts = sentences(text)
    if not parts:
        return "", ""
    if _belongs_on_a_card(text):
        return spell_codes(parts[0]), ""
    spoken = " ".join(parts[:3])
    rest = " ".join(parts[3:]).strip()
    return spell_codes(spoken), rest


def spell_codes(text: str) -> str:
    """Read error codes and KB numbers one character at a time."""

    def spell(match) -> str:
        return " ".join(match.group(0))

    spoken = re.sub(r"\bKB\d+\b", spell, text or "", flags=re.IGNORECASE)
    return re.sub(r"\b0x[0-9A-Fa-f]+\b", spell, spoken)


def _belongs_on_a_card(text: str) -> bool:
    if "```" in (text or ""):
        return True
    bullets = 0
    for line in (text or "").splitlines():
        if re.match(r"\s*(?:[-*]|\d+[.)])\s+\S", line):
            bullets += 1
    return bullets > 3


def followup_phrase(text: str) -> str | None:
    """A hands-free follow-up. Empty means they are done. None means ignore it."""
    words = re.findall(r"[a-z']+", (text or "").lower())
    if not words:
        return None
    phrase = " ".join(words)
    if phrase in {
        "thanks thats all", "thanks that's all", "thats all", "that's all", "never mind", "nevermind",
        "that's it", "thats it", "nothing else", "no that's all", "no thats all", "i'm good", "im good",
        "all good", "we're done", "were done", "i'm done", "im done", "that'll be all", "thatll be all",
        "i'm all set", "im all set", "all set",
    } or is_thanks(text):
        return ""
    if phrase in {"tell me more", "read the rest"} or is_resume(text) or more_answer(text) == "yes":
        return phrase
    if len(words) == 1 and words[0] in _ONE_WORD_FOLLOWUP:
        return words[0]
    if len(words) < 2:
        return None
    return phrase


# Written shorthand a person would never read aloud letter by letter.
_SAY_AS = (
    (r"\be\.g\.,?", "for example,"),
    (r"\bi\.e\.,?", "that is,"),
    (r"\betc\.", "and so on."),
    (r"\bvs\.?(?=\s)", "versus"),
    (r"\bw/(?=\s)", "with"),
    (r"\bapprox\.", "about"),
    (r"(?<=\d)\s?TB\b", " terabytes"),
    (r"(?<=\d)\s?GB\b", " gigabytes"),
    (r"(?<=\d)\s?MB\b", " megabytes"),
    (r"(?<=\d)\s?KB\b", " kilobytes"),
    (r"(?<=\d)\s?GHz\b", " gigahertz"),
    (r"(?<=\d)\s?ms\b", " milliseconds"),
    (r"(?<=\d)\s?%", " percent"),
    (r"(?<=\d)\s?°F\b", " degrees"),
    (r"(?<=\d)\s?°C\b", " degrees Celsius"),
    (r"(?<=\d)\s?-\s?(?=\d)", " to "),
    (r"~\s?(?=\d)", "about "),
    (r"\s&\s", " and "),
    (r"\band/or\b", "and or"),
    (r"https?://\S+", "the link on the screen"),
    (r"(?<=\d)\s?km/h\b", " kilometres an hour"),
    (r"(?<=\d)\s?mph\b", " miles an hour"),
    (r"(?<=\d)\s?km\b", " kilometres"),
    (r"(?<=\d)\s?cm\b", " centimetres"),
    (r"(?<=\d)\s?mm\b", " millimetres"),
    (r"(?<=\d)\s?kg\b", " kilograms"),
    (r"(?<=\d)\s?lbs?\b", " pounds"),
    (r"(?<=\d)\s?ft\b", " feet"),
    (r"(?<=\d)\s?mins?\b", " minutes"),
    (r"(?<=\d)\s?hrs?\b", " hours"),
    (r"(?<=\d)\s?°(?![CF])", " degrees"),
    (r"\b24/7\b", "around the clock"),
    (r"(?<=\d)\s?x\s?(?=\d)", " by "),
    (r"(?<=\d)\s?\+\s?(?=\d)", " plus "),
    (r"(?<=\d)\s?=\s?(?=\d)", " equals "),
    (r"#(?=\d)", "number "),
    (r"\s/\s", " or "),
    (r"\s@\s", " at "),
    (r"\bQ&A\b", "Q and A"),
    (r"\bASAP\b", "as soon as possible"),
    (r"\bFYI\b", "just so you know"),
    (r"\bw/o\b", "without"),
    (r"\s?\.\.\.\s?", ", "),
    (r"…", ","),
)
_EMOJI = re.compile("[\U0001F300-\U0001FAFF☀-➿️]")


_ROMAN = {"I": 1, "II": 2, "III": 3, "IV": 4, "V": 5, "VI": 6, "VII": 7, "VIII": 8, "IX": 9, "X": 10,
          "XI": 11, "XII": 12, "XIII": 13, "XIV": 14, "XV": 15, "XVI": 16, "XVII": 17, "XVIII": 18, "XIX": 19,
          "XX": 20, "XXI": 21, "XXII": 22, "XXIII": 23}
_ORDINAL = ("", "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth", "Ninth", "Tenth",
            "Eleventh", "Twelfth", "Thirteenth", "Fourteenth", "Fifteenth", "Sixteenth", "Seventeenth",
            "Eighteenth", "Nineteenth", "Twentieth", "Twenty-first", "Twenty-second", "Twenty-third")
_ROMAN_RE = r"(XXIII|XXII|XXI|XX|XIX|XVIII|XVII|XVI|XV|XIV|XIII|XII|XI|X|IX|VIII|VII|VI|V|IV|III|II|I)"
# Rulers and popes: "Henry VIII" is said "Henry the Eighth".
_REGNAL = re.compile(
    r"\b(Henry|Elizabeth|George|Louis|Edward|Charles|William|James|Richard|Mary|Peter|Catherine|Napoleon|"
    r"John Paul|Benedict|Leo|Pius|Gregory|Innocent|Clement|Philip|Frederick|Alexander|Nicholas|Ivan|Ramesses|"
    r"Ramses|Amenhotep|Thutmose|Ptolemy|Constantine|Justinian|Otto|Wilhelm|Ferdinand|Isabella|Victor Emmanuel|"
    r"Gustav|Gustavus|Christian|Haakon|Olaf|Harald|Carl|Juan Carlos|Felipe|Malcolm|David|Robert|Stephen|John|"
    r"Pope [A-Z][a-z]+)\s+" + _ROMAN_RE + r"\b(?!\.\d)"
)
# Parts, chapters and the like: "Part II" is said "Part 2".
_NUMBERED = re.compile(
    r"\b(Part|Chapter|Phase|Type|Act|Volume|Book|Episode|Article|Title|Stage|Level|Section|Class|Category|"
    r"Schedule|Appendix|Unit|Round|Grade|Tier|Rocky|Star Wars Episode)\s+" + _ROMAN_RE + r"\b"
)
_WORLD_WAR = re.compile(r"\b(?:WW\s?|World War\s+)(III|II|I|[1-3])\b(?!\.\d)")
_MONTHS = {"Jan": "January", "Feb": "February", "Mar": "March", "Apr": "April", "Jun": "June", "Jul": "July",
           "Aug": "August", "Sep": "September", "Sept": "September", "Oct": "October", "Nov": "November",
           "Dec": "December"}
# Written shortcuts with a fixed spoken form. The screen keeps what was written.
_SAY_WORDS = (
    (r"\ba\.k\.a\.?(?=\s)|\baka\b|\bAKA\b", "also known as"),
    (r"\b[Bb]tw\b|\bBTW\b", "by the way"),
    (r"\b[Ii]mo\b|\bIMO\b", "in my opinion"),
    (r"\b[Tt]bh\b|\bTBH\b", "to be honest"),
    (r"\bgovt\.?(?=\s)", "government"),
    (r"\bMt\.(?=\s[A-Z])", "Mount"),
    (r"\bFt\.(?=\s[A-Z])", "Fort"),
    (r"\bc\.\s?(?=\d{3,4}\b)", "around "),
    (r"\bca\.\s?(?=\d{3,4}\b)", "around "),
    (r"(?<=\d)\s?BCE\b", " B C E"),
    (r"\bU\.S\.A\.", "U S A"),
    (r"\bU\.S\.(?=\s|$)", "U S"),
    (r"\bU\.K\.(?=\s|$)", "U K"),
)


def _say_names(spoken: str) -> str:
    """Names and numbers written one way and said another: WW2 is "World War 2"."""
    spoken = _WORLD_WAR.sub(lambda m: "World War " + str(_ROMAN.get(m.group(1), m.group(1))), spoken)
    spoken = _REGNAL.sub(lambda m: f"{m.group(1)} the {_ORDINAL[_ROMAN[m.group(2)]]}", spoken)
    spoken = _NUMBERED.sub(lambda m: f"{m.group(1)} {_ROMAN[m.group(2)]}", spoken)
    spoken = re.sub(
        r"\b(Jan|Feb|Mar|Apr|Jun|Jul|Aug|Sept|Sep|Oct|Nov|Dec)\.(?=\s\d)", lambda m: _MONTHS[m.group(1)], spoken
    )
    for pattern, said in _SAY_WORDS:
        spoken = re.sub(pattern, said, spoken)
    # The 764 network is said "seven six four", not "seven hundred sixty-four".
    if re.search(r"\b(network|group|FBI|sextortion|extremis|members|Discord)", spoken, re.IGNORECASE):
        spoken = re.sub(r"(?<![\d.,$])\b764\b(?![\d.,]\d)", "seven six four", spoken)
    return spoken


def speakable(text: str) -> str:
    """The words as a person would say them. Only the voice hears this; the
    screen keeps the original. "3.7 GB" read as "three point seven G B" is
    much of what sounds like a machine."""
    spoken = _EMOJI.sub("", text or "")
    spoken = _say_names(spoken)
    for pattern, said in _SAY_AS:
        spoken = re.sub(pattern, said, spoken)
    return re.sub(r"[ \t]+", " ", spoken).strip()


def pause_ms(piece: str) -> int:
    """The breath after a piece, by how it ends, the way a person paces it.

    A full stop gets a real pause, a question a little longer, a comma a
    short one. A piece cut in mid-sentence runs straight on. One fixed gap
    after everything was part of the robotic rhythm.
    """
    end = (piece or "").rstrip()[-1:]
    if end == "?":
        return 380
    if end in {".", "!"}:
        return 320
    if end in {":", ";"}:
        return 220
    if end in {",", "—", "-"}:
        return 140
    return 60


def _split_long(sentence: str, limit: int) -> list[str]:
    """A sentence over the limit, cut at commas where it can be, then at words."""
    pieces: list[str] = []
    rest = sentence.strip()
    while len(rest) > limit:
        cut = max(rest.rfind(", ", 0, limit), rest.rfind("; ", 0, limit), rest.rfind(" — ", 0, limit))
        if cut < limit // 3:
            cut = rest.rfind(" ", 0, limit)
            if cut <= 0:
                cut = limit
            pieces.append(rest[:cut].strip())
            rest = rest[cut:].strip()
            continue
        pieces.append(rest[: cut + 1].strip())
        rest = rest[cut + 1 :].strip()
    if rest:
        pieces.append(rest)
    return pieces


# A short opener that is its own sentence: "Done." "Understood." "Of course."
_OPENER = re.compile(r"^((?:[A-Z][a-z']*)(?: [a-z']+){0,2}[.!])\s+(?=\S)")


def beat_after_opener(text: str) -> list[str]:
    """Split a short opening sentence off, so the voice gives it its own beat.

    A measured speaker says "Understood." and pauses before the rest. Spoken
    in one breath with what follows, the opener runs into the answer.
    """
    stripped = (text or "").strip()
    match = _OPENER.match(stripped)
    if not match:
        return [stripped] if stripped else []
    return [match.group(1), stripped[match.end():].strip()]


# A first sentence longer than this is cut at its first comma, so the first
# sound comes sooner. Measured with Kokoro on this PC: 20 characters take
# 0.42 s to make, 76 take 1.1 s, and 175 take 2.2 s.
QUICK_FIRST = 90


def _quick_first(sentence: str) -> list[str]:
    if len(sentence) <= QUICK_FIRST:
        return [sentence]
    cut = sentence.find(", ", 20, QUICK_FIRST)
    if cut < 0:
        return [sentence]
    return [sentence[: cut + 1].strip(), sentence[cut + 1 :].strip()]


def speech_chunks(text: str, limit: int = 400, quick_start: bool = False) -> list[str]:
    """Break a long reading into sentence-sized pieces the voice can say.

    With quick_start, the first piece is the first sentence alone (its first
    clause when it is long), so the voice starts while the rest is made.
    Later pieces are joined up to the limit as before."""
    spoken = plain_speech(text)
    if not spoken:
        return []
    sentences: list[str] = []
    start = 0
    for index, _char in enumerate(spoken):
        if _at_sentence_end(spoken, index) or (spoken[index] in ".!?" and index + 1 == len(spoken)):
            sentences.append(spoken[start : index + 1].strip())
            start = index + 1
    tail = spoken[start:].strip()
    if tail:
        sentences.append(tail)
    chunks: list[str] = []
    current = ""
    bounded: list[str] = []
    for sentence in sentences:
        if len(sentence) <= limit:
            bounded.append(sentence)
            continue
        bounded.extend(_split_long(sentence, limit))
    if quick_start and len(bounded) > 0:
        first = _quick_first(bounded[0])
        chunks.append(first[0])
        bounded = first[1:] + bounded[1:]
    for sentence in bounded:
        if current and len(current) + 1 + len(sentence) > limit:
            chunks.append(current)
            current = sentence
        else:
            current = f"{current} {sentence}".strip()
    if current:
        chunks.append(current)
    return chunks


def alert_voice(prefs: dict, *, kokoro_ready: bool, windows_ok: bool) -> dict | None:
    """How to say a reminder without turning the AI on.

    Kokoro is unloaded when the AI turns off. The Windows voice is used then.
    None means there is no voice, so the notification stands on its own.
    """
    chosen = dict(prefs or {})
    engine = chosen.get("engine")
    if engine == "kokoro" and kokoro_ready:
        return chosen
    if engine == "windows" and windows_ok:
        return chosen
    if not windows_ok:
        return None
    try:
        speed = int(chosen.get("speed") or 100)
    except (TypeError, ValueError):
        speed = 100
    return {
        "engine": "windows",
        "name": "Windows",
        "windows_voice": "",
        "speed": speed,
        "pitch": 0,
        "rate": sapi_rate(speed),
        "label": "Windows",
    }


def sapi_rate(speed_percent: int) -> int:
    """Map the speed slider (80–130) onto the Windows voice rate (−10 to 10)."""
    try:
        speed = int(speed_percent)
    except (TypeError, ValueError):
        speed = 100
    return max(-10, min(10, round((speed - 100) / 5)))


# The closing offers a small model adds to nearly every reply: "Want another
# one?", "Would you like a tip?", "Does that help?". Said every turn, they are
# the most robotic thing it does. A real question ("Which town?") is kept.
_OFFER = re.compile(
    r"(?:\s|^)(?:(?:so|or|and),?\s+)?(?:want|wanna|would you like|do you want|did you want|would it help|do you need me|need me to|should i|should we|shall we|shall i|does that help|"
    r"does that make sense|is there anything|anything else|need anything|how about we|let me know|"
    r"is there a specific|are you curious|curious about|ready to)[^.?!]*\?\s*$",
    re.IGNORECASE,
)


def trim_closing_offer(reply: str) -> str:
    """Drop one closing offer, when the reply has something before it. The answer stays whole."""
    text = (reply or "").rstrip()
    match = _OFFER.search(text)
    if not match:
        return reply
    kept = text[: match.start()].rstrip()
    if len(kept.split()) < 2 or kept[-1:] not in ".!?":
        return reply
    return kept



_CURIOUS = re.compile(
    r"^(?:are|do|did|does|is|have|has|was|were|would|will|could|can|which|what|how|or|anything)\b[^?]*\byou(?:r|'re|'ve)?\b[^?]*\?$",
    re.IGNORECASE,
)


def trim_closing_question(reply: str) -> str:
    """Drop a closing question about the user when the answer before it stands on its own.

    "Are you planning a trip there?", "Do you need this for cooking?": the small
    model asked one after nearly every answer (20 of 35 in the 0.35.5 test).
    A short reply that is mostly a question ("Did you mean the film or the
    book?") is kept: that one needs the answer.
    """
    text = (reply or "").rstrip()
    if not text.endswith("?"):
        return reply
    parts = re.split(r"(?<=[.!?])\s+", text)
    if len(parts) < 2:
        return reply
    last = parts[-1].strip()
    kept = " ".join(parts[:-1]).strip()
    if len(kept.split()) < 8 or not _CURIOUS.match(last):
        return reply
    return kept



# Sounds, not words. Whisper wrote a stray "Mm." (1 Dec 2026), it went to the
# model as a question, and the model said its whole last answer again.
_FILLER_SOUND = re.compile(r"^(?:m+|h+m+|m+h+m+|u+h+|u+m+|u+h+m+|e+r+|e+r+m+|a+h+|o+h+|huh|h+u+h+)$")


def is_filler_sound(text: str) -> bool:
    """True when a heard line is only a sound such as "mm", "hmm", "uh" or "um, uh"."""
    words = re.findall(r"[a-z']+", (text or "").lower())
    if not words or len(words) > 3:
        return False
    return all(_FILLER_SOUND.match(word) for word in words)


# The first words of a rewritten "yes". techref.GO_ON_START is the same text.
GO_ON_START = "Yes, go on"
_MORE_PHRASES = {
    "tell me more", "more", "more details", "more detail", "more please", "go on", "go ahead", "continue",
    "keep going", "carry on", "elaborate", "and then", "what else", "tell me more about that",
    "give me more details", "give me more detail", "i want more details", "more info", "more information",
}
_AGREE_ONLY = {"ok", "okay", "alright", "please"}


def go_on_prompt(line: str, previous_reply: str) -> str:
    """What to send the model for a bare "yes" or "tell me more". Empty for any other line.

    A small model that is sent the single word "yes" tends to say its last
    answer again. So the yes is spelled out: carry on, with new information.
    """
    last = (previous_reply or "").strip()
    words = re.findall(r"[a-z']+", (line or "").lower())
    if not last or not words:
        return ""
    phrase = " ".join(words)
    offered = last.endswith("?")
    more = phrase in _MORE_PHRASES
    yes = more_answer(line) == "yes" and "thank" not in phrase and "that" not in phrase
    if yes and not offered and words[0] in _AGREE_ONLY:
        yes = False  # "okay" after a plain statement is an acknowledgement, not a request
    if not (more or yes):
        return ""
    if offered and not more:
        # The question before may have been an offer ("want the steps?") or a
        # real question ("is it still plugged in?"). The note covers both.
        return (
            f"{GO_ON_START}. (He is saying yes to the question you just asked. If you offered more, give it now, "
            "with new information. If you asked him something, take yes as his answer and carry on from there. "
            "Do not repeat what you already said, and do not ask the same question again.)"
        )
    return (
        f"{GO_ON_START}. (He wants more about what you just said. Add new detail you have not given yet. "
        "Do not repeat the earlier answer.)"
    )


def _said_words(text: str) -> list[str]:
    return re.findall(r"[a-z0-9']+", plain_speech(text).lower())


REPEAT_LINE = "I'd only be saying the same thing again. Which part do you want more on?"
_ASKED_AGAIN = re.compile(r"\b(?:repeat|again|once more|one more time|say that|read (?:it|that) back)\b", re.IGNORECASE)


def repeats_start(lead: str, previous_reply: str) -> bool:
    """True when an opening sentence is the opening of the reply before it."""
    opening = _said_words(lead)
    earlier = _said_words(previous_reply)
    return len(opening) >= 4 and earlier[: len(opening)] == opening


def near_repeat(reply: str, previous_reply: str, ratio: float = 0.9) -> bool:
    """True when a reply is the previous reply over again, give or take a few words.

    The remembered copy of a long reply is cut at about 900 characters, so only
    the part both have is compared when the earlier one was cut.
    """
    from difflib import SequenceMatcher

    new = _said_words(reply)
    old = _said_words(previous_reply)
    if len(new) < 8 or len(old) < 8:
        return False
    shared = min(len(new), len(old))
    cut = len((previous_reply or "").strip()) >= 850
    if shared < 0.7 * max(len(new), len(old)) and not (cut and len(new) > len(old)):
        return False
    return SequenceMatcher(None, new[:shared], old[:shared], autojunk=False).ratio() >= ratio


def _same_question(prompt: str, previous_question: str) -> bool:
    """True when he asked the same thing as last time, so the same answer is the right one."""
    from babysitter.knowledge import own_words

    now = re.findall(r"[a-z0-9']+", own_words(prompt or "").lower())
    before = re.findall(r"[a-z0-9']+", own_words(previous_question or "").lower())
    return bool(now) and now == before


def unrepeated(reply: str, previous_reply: str, prompt: str = "", previous_question: str = "") -> str:
    """The reply, or a short question when it only says the last answer again.

    Asking the same question twice (he didn't catch it) gets the answer again.
    """
    if _ASKED_AGAIN.search(prompt or "") or _same_question(prompt, previous_question):
        return reply
    if near_repeat(reply, previous_reply):
        return REPEAT_LINE
    return reply


def lead_allowed(lead: str, previous_reply: str = "") -> bool:
    """False for an opening that should wait for the whole reply: a bare list number, or a repeat."""
    if not re.search(r"[A-Za-z]{2}", lead or ""):
        return False
    return not repeats_start(lead, previous_reply)


# A repair answer is spoken at length: the opening and the steps, about this
# many sentences. The rest, and every command, is on the screen.
DETAIL_SENTENCES = 8
# The window folds the full answer behind its Show details button.
COMMANDS_ON_SCREEN = "The commands are on the screen, under Show details."


def detail_speech(text: str) -> str:
    """A long answer as speech: steps become sentences, and code blocks are left out."""
    kept: list[str] = []
    in_code = False
    for line in strip_thinking(text or "").splitlines():
        stripped = line.strip()
        if stripped.startswith("```"):
            in_code = not in_code
            continue
        if in_code or not stripped:
            continue
        numbered = re.match(r"^(\d+)[.)]\s+(.*)$", stripped)
        bullet = re.match(r"^[-*•]\s+(.*)$", stripped)
        heading = stripped.startswith("#") or bool(re.fullmatch(r"\*\*[^*]+\*\*:?", stripped))
        if numbered:
            stripped = f"Step {numbered.group(1)}: {numbered.group(2)}"
        elif bullet:
            stripped = bullet.group(1)
        # An inline command ("run `sudo apt update`") is not read out character by
        # character (heard live, 2 Dec 2026); the screen has it. A stop code such as
        # MEMORY_MANAGEMENT is said as words, not run together.
        stripped = re.sub(r"`([^`]+)`", _spoken_code, stripped)
        stripped = re.sub(r"(?<=[A-Za-z0-9])_(?=[A-Za-z0-9])", " ", stripped)
        cleaned = re.sub(r"[*_#`>|]+", "", stripped)
        cleaned = re.sub(r"\[(.*?)\]\([^)]*\)", r"\1", cleaned).strip()
        if not cleaned:
            continue
        if cleaned.endswith(":") or ((numbered or bullet or heading) and cleaned[-1] not in ".!?"):
            # "Run this:" before a code block, a heading, a step: each is its own sentence aloud.
            cleaned = cleaned.rstrip(":;,") + "."
        kept.append(cleaned)
    return re.sub(r"\s+", " ", " ".join(kept)).strip()


def _spoken_code(match) -> str:
    """How an inline code span sounds: a command is pointed to, a plain name is said."""
    code = match.group(1).strip()
    if re.search(r"[\s/\|&;=<>$~]|\.(?:msc|exe|sh|ps1|bat|cpl)$|^(?:sudo|apt|dnf|pacman|flatpak|snap|sfc|dism|chkdsk|cd|ls|cat)\b", code, re.IGNORECASE):
        return "the command on the screen"
    return code


def _detailed_voice_and_rest(text: str) -> tuple[str, str]:
    parts = sentences(detail_speech(text))
    if not parts:
        return "", ""
    spoken = " ".join(parts[:DETAIL_SENTENCES])
    rest = " ".join(parts[DETAIL_SENTENCES:]).strip()
    if "`" in (text or "") and "screen" not in spoken.lower():
        spoken = f"{spoken} {COMMANDS_ON_SCREEN}"
    return spell_codes(spoken), rest
