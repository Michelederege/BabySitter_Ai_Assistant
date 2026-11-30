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
