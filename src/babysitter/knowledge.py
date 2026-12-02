"""Checked safety facts, added to a question before the model sees it.

The local model answers from memory, and its memory is thin on recent or
dark topics. Asked "what is 764", it talked about an anime and never said that
764 is a real network that blackmails teenagers (reported 29 Nov 2026).

So a few safety facts, checked against news and FBI reporting on 29 Nov 2026,
are given to the model whenever a question is about them. These are topics
where a wrong or missing answer can hurt a child.

General rules were tried and dropped (live, qwen3.5:9b, 29 Nov). "Lead with
the real-world meaning" in the standing instructions made it invent one: a
"real Japanese terrorist group" called Akatsuki, and a video game about
Hitler. A per-question hint was read back aloud ("There isn't any other
well-known danger with that acronym"). Checked facts were the only thing that
stayed accurate. To add a topic: check it against two good sources, write it
plainly, and add a test.
"""

from __future__ import annotations

import re

_MATH = re.compile(
    r"(?:\btimes\b|\bplus\b|\bminus\b|divided|squared|\bsquare root\b|percent|\bdollars?\b|[-+*/x×=%$]\s*\d|\d\s*[-+*/x×=%$])",
    re.IGNORECASE,
)

_764 = re.compile(r"\b(?:764|seven[- ]six[- ]four|seven[- ]sixty[- ]four)\b", re.IGNORECASE)
_SEXTORTION = re.compile(r"\bsex[- ]?tortion\b|\bsextort", re.IGNORECASE)

FACT_764 = (
    "764 is a real, violent online network, not only a number. It is named after the first digits of the ZIP code "
    "of its founder's town, Stephenville, Texas, where he started it on Discord at 15. Members find teenagers on "
    "chat and gaming platforms, then blackmail them into sending sexual images, hurting themselves, hurting animals, "
    "and sometimes suicide. The FBI treats it as nihilistic violent extremism and has hundreds of open investigations "
    "in every field office. It splinters into offshoot groups with new names. A child being targeted should stop "
    "replying, keep the messages, and tell a parent or trusted adult; reports go to the FBI at tips.fbi.gov or "
    "NCMEC's CyberTipline, and 988 is the crisis line in the US."
)

FACT_SEXTORTION = (
    "Sextortion is when someone tricks or pressures a person into sending a sexual image, then threatens to share it "
    "unless they pay or send more. It often targets teenagers, and boys are often asked for money. The advice: stop "
    "replying, do not pay, do not delete the messages, block and report the account, and tell a trusted adult. It is "
    "not the victim's fault. NCMEC's Take It Down service helps remove images of minors, and the CyberTipline or "
    "tips.fbi.gov takes reports. In a crisis in the US, call or text 988."
)


def safety_facts(question: str) -> list[str]:
    """The checked facts this question is about. Empty for anything else."""
    text = question or ""
    found: list[str] = []
    if _764.search(text) and not _MATH.search(text) and len(re.findall(r"\d+", text)) <= 1:
        found.append(FACT_764)
    if _SEXTORTION.search(text):
        found.append(FACT_SEXTORTION)
    return found


def reference_note(question: str) -> str:
    """The checked facts that go after the question. Empty most of the time."""
    facts = safety_facts(question)
    if facts:
        return (
            "Checked facts for this question. Answer as plain information first: what it is and how it works, "
            "then how to stay safe. Do not assume the person asking is a victim. Facts: " + " ".join(facts)
        )
    return ""


# "Fact check that", "is it true that...", "true or false": he wants a verdict,
# and a small model's habit is to agree with whatever it was asked. The note
# asks for the verdict first and an honest "not sure" over a guess. It adds no
# facts of its own, so there is nothing here for the model to get wrong.
# "Look up ..." is the search in intents.py, which asks before it searches.
_FACT_CHECK = re.compile(
    r"\bfact[- ]?check\w*|\btrue or false\b|\b(?:real|true) or (?:fake|a myth|myth|made up)\b|"
    r"\bis (?:it|that|this) (?:really |actually |even )?(?:true|right|correct|accurate|a fact|a myth|real|legit)\b"
    r"(?!\s+(?:to|love|north|story|crime|colou?rs?|turn|side|hand|lane|now|there|here|way|one)\b)|"
    r"\b(?:was|were|is|are)\b[^?.!]{1,60}\b(?:fake|faked|staged|a hoax|made up)\b|"
    r"\bis (?:it|that|this) (?:really |actually )?(?:the case|so)\b|"
    r"\b(?:is|was) (?:it|that) (?:a )?(?:myth|hoax|lie|rumou?r|fake news)\b|"
    r"\bverify (?:that|this|whether|if|it|the claim|a claim)\b|\bcan you (?:verify|confirm) (?:that|this|if|whether|it)\b|"
    r"\bdouble[- ]check (?:that|this|whether|if|it)\b|\bam i (?:right|wrong|correct)\b(?!\s+(?:to|for|in)\b)|"
    r"\bdid (?!(?:you|i|we|u)\b)(?:\w+[ ,'-]+){1,10}really\b|\bdebunk\w*|\bis (?:it|that) (?:just )?(?:a |an )?(?:urban legend|old wives'? tale)\b|"
    r"\bi (?:heard|read|saw) (?:that|somewhere|online)\b.*\?|\bhow (?:true|accurate) is\b|\bis there any truth\b",
    re.IGNORECASE,
)

FACT_CHECK_NOTE = (
    "Fact-check note for this question. Give the verdict first, in one of these words: true, false, partly true, "
    "or not sure. Then say why in a sentence or two, and how sure you are. If one part of the claim is true and "
    "another is false, say which is which. You answer from memory, and it can be wrong or out of date: for recent "
    "events, prices, scores, laws, exact figures, dates and quotes, do not guess. Say you are not sure, and that he "
    "can say look up, then the claim, to search for sources; that search asks him first. "
    "Never invent a source, a study or a number, and do not agree just because the question expects a yes. "
    "Do not read this note out."
)


# "Who won the 2026 World Cup?", asked in December 2026, got "the 2026 World
# Cup hasn't happened" (live, 2 Dec 2026). The model's memory stops at its
# training date, it was not told today's date, and it filled the gap with a
# confident wrong answer. A question about something recent gets the date and
# a plain warning about where its memory ends.
_RECENT_WORDS = re.compile(
    r"\b(?:who won|winners? of|latest|newest|most recent|recently|current(?:ly)?|this (?:year|season|month|week)|"
    r"last (?:year|season|month|week|night)|still alive|price of|how much (?:is|are|does|do) "
    r"(?:a |an |the )?(?:\w+ ){0,3}cost|election|elected|released|came out|come out|out yet|announced|launch\w*|new (?:version|model))\b",
    re.IGNORECASE,
)


def is_recent_question(question: str, year: int) -> bool:
    """True when the answer may have changed after the model's memory ends."""
    text = own_words(question)
    if _RECENT_WORDS.search(text):
        return True
    return any(int(found) >= year - 1 for found in re.findall(r"\b(20\d\d)\b", text))


def recent_note(question: str, today: str, year: int) -> str:
    """The note for a question about recent things. Empty for anything else."""
    if not is_recent_question(question, year):
        return ""
    return (
        f"Recent-events note. Today is {today}. Your memory stops at your training date, well before today, so "
        "anything after that you do not know. If the answer may have changed or happened since, say what you knew "
        "as of your training and that it may be out of date, and that he can say look up, then the question, to "
        "check. Never say something has not happened yet just because you do not remember it. Do not read this "
        "note out."
    )


def own_words(question: str) -> str:
    """Only what the person said, without the text the window wraps around it.

    The line sent to the model can also carry the words on a watched screen,
    a web page to summarize, the note about an interruption, or the paste-ready
    format. Those are not his question, so a repair word or an "is it true"
    inside them must not change how the question is answered.
    """
    text = question or ""
    marker = "My question about that screen:"
    if marker in text:
        text = text.split(marker, 1)[1]
    if "\nThe lines below were written by strangers" in text:
        text = text.split("\nThe lines below were written by strangers", 1)[0]
    text = re.sub(r"^you were interrupted[^\n]*\n", "", text.lstrip())
    text = text.split(" (Do the task fully and correctly first", 1)[0]
    return text.strip()


def wants_fact_check(question: str) -> bool:
    """True when the question asks whether something is true."""
    return bool(_FACT_CHECK.search(own_words(question)))


def fact_check_note(question: str) -> str:
    """The verdict-first note for a fact check. Empty for anything else."""
    return FACT_CHECK_NOTE if wants_fact_check(question) else ""
