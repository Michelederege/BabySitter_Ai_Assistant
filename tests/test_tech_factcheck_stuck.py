"""0.36.0: repair questions get checked facts and a detailed answer, a fact check gets a verdict,
and the AI no longer gets stuck on back-to-back questions, a bare yes, or a stray sound."""

from __future__ import annotations

import threading

import pytest

from babysitter import techref
from babysitter.knowledge import FACT_CHECK_NOTE, fact_check_note, own_words, wants_fact_check
from babysitter.ollama import (
    REPLY_TOKENS,
    TECH_REPLY_TOKENS,
    TECH_REPLY_TOKENS_SMALL,
    chat_body,
    chat_messages,
    system_prompt,
)
from babysitter.plugins.voice import speech


# ---------- which questions are repair questions ----------

@pytest.mark.parametrize("question, topic", [
    ("what's the best way to clean a wet laptop?", "liquid"),
    ("I spilled coffee on my keyboard", "liquid"),
    ("my ps5 fell in the pool", "liquid"),
    ("i dropped my phone in the toilet", "liquid"),
    ("there's water in my laptop what do i do", "liquid"),
    ("my pc won't boot", "no_post"),
    ("my computer won't turn on", "no_post"),
    ("what do the beep codes mean", "no_post"),
    ("how do I clear the CMOS", "no_post"),
    ("the DRAM light is on", "no_post"),
    ("fans spin but no display on my pc", "no_post"),
    ("how do I use diode mode to find a short", "board"),
    ("how do I find a short to ground on a motherboard", "board"),
    ("what temperature should I solder at", "board"),
    ("how do I check a mosfet", "board"),
    ("is it safe to discharge a capacitor", "board"),
    ("how do I replace a blown fuse on a laptop board", "board"),
    ("my laptop won't charge", "laptop_console"),
    ("my ps5 has no picture", "laptop_console"),
    ("how do I fix stick drift", "laptop_console"),
    ("my xbox keeps turning off", "laptop_console"),
    ("my laptop hinge is cracked", "laptop_console"),
    ("I keep getting a blue screen", "windows"),
    ("what does IRQL_NOT_LESS_OR_EQUAL mean", "windows"),
    ("how do I run sfc scannow", "windows"),
    ("my computer is really slow", "windows"),
    ("how do I boot into safe mode", "windows"),
    ("how do I remove malware", "windows"),
    ("I think my pc has a virus", "windows"),
    ("how do I check if my ssd is failing", "storage_ram"),
    ("my hard drive is clicking", "storage_ram"),
    ("how do I run memtest", "storage_ram"),
    ("my pc crashes when xmp is on", "storage_ram"),
    ("how do i test my ram", "storage_ram"),
    ("my laptop is overheating", "overheat"),
    ("how do I replace thermal paste", "overheat"),
    ("what cpu temps are too high", "overheat"),
    ("how do I test a power supply", "psu"),
    ("what's the paperclip test", "psu"),
    ("how many watts do I need for an rtx 4070 build", "psu"),
    ("how do I install steam on ubuntu", "linux"),
    ("how do I install a deb file", "linux"),
    ("what is a flatpak", "linux"),
    ("how do I install nvidia drivers on fedora", "linux"),
    ("how do I build from source", "linux"),
    ("how do I find out which linux distro I'm on so I can install stuff", "linux"),
    ("my monitor keeps flickering", "general"),
    ("how do I fix my computer", "general"),
])
def test_a_repair_question_finds_its_topic(question, topic):
    assert topic in techref.topics(question), question


@pytest.mark.parametrize("question", [
    "what time is it", "tell me a joke", "who is Taylor Swift", "what's the best PS5 game",
    "what is the capital of France", "I spilled coffee on my shirt", "is water wet", "my car won't start",
    "what is a capacitor", "what is magnetic flux", "who created Linux", "how do I post on Instagram",
    "I have a virus and a fever", "is it too hot outside", "play pacman", "which laptop should I buy",
    "what's a good gaming pc", "write a poem about my computer", "how are you", "yes", "mm", "what is 764",
    "is it true that the moon is made of cheese", "what's the weather", "I'm tired and my head hurts",
    "should I switch jobs", "my dog won't eat", "the fuse blew in my house", "how do I arch my back",
    "what is a mint julep", "can you fix my essay", "my phone is ringing", "how hot is the sun",
    "what's the best way to study for a test tomorrow", "who won the world series", "no post today on the blog",
    "is the flux capacitor real", "how do I drive a stick shift", "explain snake_case and camelCase",
    "I dropped my keys in the lake", "the power went out", "what's a good keyboard to buy",
    "remind me to charge my laptop", "how many watts is a microwave", "what does a resistor do",
    "my switch is fun", "is ubuntu a word", "what's the temperature outside", "an apt description of him",
    "snap your fingers", "",
])
def test_ordinary_talk_is_not_a_repair_question(question):
    assert techref.topics(question) == [], question
    assert techref.technician_note(question) == ""


def test_a_wet_laptop_that_will_not_turn_on_is_a_liquid_question_first():
    found = techref.topics("I spilled water on my laptop and now it won't turn on")
    assert found[0] == "liquid" and "no_post" not in found


# ---------- what the facts say ----------

def test_the_wet_laptop_facts_are_the_right_ones():
    note = techref.technician_note("what's the best way to clean a wet laptop?")
    for must in ("Do not turn it on", "disconnect the battery", "isopropyl alcohol of 90% or higher",
                 "Rice does not work", "Wiping the outside with a cloth does not fix a spill", "back up the data"):
        assert must in note, must


def test_the_safety_warnings_are_written_plainly():
    assert "Never open a power supply" in techref.PSU
    assert "Never mix modular cables" in techref.PSU
    assert "Never open a computer power supply or a CRT" in techref.BOARD
    assert "discharge them through a resistor, never with a screwdriver" in techref.BOARD
    assert "never pressed, punctured or charged" in techref.LAPTOP_CONSOLE
    assert "do not charge it" in techref.LIQUID
    assert "copy the important data off first" in techref.STORAGE_RAM
    assert "Never run `curl ... | sudo bash`" in techref.LINUX


def test_the_figures_that_must_not_drift():
    # Checked values. A change here should come with a source.
    assert "Leaded 63/37 solder melts at 183 C" in techref.BOARD
    assert "12 V should be 11.4 to 12.6, 5 V 4.75 to 5.25, and 3.3 V 3.14 to 3.47" in techref.PSU
    assert "pin 16 on the 24-pin plug" in techref.PSU
    assert "`DISM /Online /Cleanup-Image /RestoreHealth`, then `sfc /scannow`" in techref.WINDOWS
    assert "`chkdsk C: /f`" in techref.WINDOWS and "`perfmon /rel`" in techref.WINDOWS
    assert "`mdsched.exe`" in techref.STORAGE_RAM and "MemTest86" in techref.STORAGE_RAM
    assert "`cat /etc/os-release`" in techref.LINUX and "`sudo pacman -Syu`" in techref.LINUX
    assert "`sudo apt install ./FILE.deb`" in techref.LINUX and "`sha256sum FILE`" in techref.LINUX
    assert "`powercfg /batteryreport`" in techref.LAPTOP_CONSOLE
    assert "look them up in that motherboard's manual" in techref.NO_POST


def test_every_topic_has_facts_and_none_is_too_long_for_the_context():
    assert set(techref.TOPICS) == {"liquid", "board", "no_post", "psu", "storage_ram", "overheat", "windows",
                                   "laptop_console", "linux", "general", "smoke", "network"}
    for name, facts in techref.TOPICS.items():
        assert 60 <= len(facts.split()) <= 520, name


def test_the_note_asks_for_detail_steps_and_commands_on_the_screen():
    note = techref.technician_note("my pc won't boot")
    assert note.startswith("Technician note for this question.")
    for must in ("give a detailed answer", "the likeliest cause and the cheapest check first",
                 "put each one in a code block", "never say you did", "Do not read this note out"):
        assert must in note, must


def test_two_topics_at_most_and_one_at_the_low_levels():
    question = "my pc won't boot after I replaced the power supply and now I get a blue screen"
    assert len(techref.topics(question)) >= 3
    two = techref.technician_note(question)
    one = techref.technician_note(question, max_topics=1)
    assert techref.NO_POST in two and techref.PSU in two and techref.WINDOWS not in two
    assert techref.NO_POST in one and techref.PSU not in one


# ---------- a follow-up keeps the facts ----------

_REPAIR_TALK = [{"role": "user", "content": "my pc won't boot"}, {"role": "assistant", "content": "Check the power first."}]


@pytest.mark.parametrize("line", ["yes", "and if it still won't?", "what's the next step", "I tried that",
                                  "tell me more", speech.go_on_prompt("yes", "Want the steps?")])
def test_a_follow_up_keeps_the_repair_facts(line):
    found, carried = techref.topics_for(line, _REPAIR_TALK)
    assert found == ["no_post"] and carried is True
    note = techref.technician_note(line, _REPAIR_TALK)
    assert note.startswith("Technician note. The conversation is about a computer repair")
    assert "If the line is about something else, ignore this note" in note and techref.NO_POST in note


@pytest.mark.parametrize("line", ["what's the capital of France", "thanks", "thank you that's all", "never mind",
                                  "who is Taylor Swift", "tell me a joke"])
def test_a_new_subject_after_a_repair_question_gets_no_note(line):
    assert techref.topics_for(line, _REPAIR_TALK) == ([], False)


def test_a_follow_up_with_no_repair_question_before_it_gets_no_note():
    talk = [{"role": "user", "content": "what is the capital of France"}, {"role": "assistant", "content": "Paris."}]
    assert techref.topics_for("tell me more", talk) == ([], False)
    assert techref.topics_for("yes", []) == ([], False)


def test_the_facts_carry_through_a_yes_to_the_question_after_it():
    talk = _REPAIR_TALK + [{"role": "user", "content": "yes"}, {"role": "assistant", "content": "Reseat the RAM."}]
    assert techref.topics_for("and then what", talk) == (["no_post"], True)
    # An unrelated question in between ends it.
    talk = _REPAIR_TALK + [{"role": "user", "content": "who is Taylor Swift"}, {"role": "assistant", "content": "A singer."}]
    assert techref.topics_for("tell me more", talk) == ([], False)


# ---------- only his own words count ----------

def test_wrapped_text_does_not_make_a_repair_question():
    screen = "BSOD help: my pc won't boot after a blue screen\n\nMy question about that screen: what font is this"
    assert techref.topics(screen) == []
    assert techref.topics("you were interrupted after: unplug the laptop battery, it is broken\nwhat's the weather") == []
    from babysitter.intents import guarded_prompt
    from babysitter.writing import COPY_FORMAT

    assert techref.topics(guarded_prompt("Summarize these results.", "My laptop won't charge, is it true?")) == []
    assert not wants_fact_check(guarded_prompt("Summarize these results.", "is it true that"))
    assert techref.topics("reword this sentence about my laptop" + COPY_FORMAT) == []
    assert own_words("you were interrupted after: Hello.\nmy pc won't boot") == "my pc won't boot"
    assert techref.topics("you were interrupted after: Hello.\nmy pc won't boot") == ["no_post"]


# ---------- what reaches the model ----------

def test_the_repair_facts_reach_the_model_with_the_question():
    last = chat_messages("what's the best way to clean a wet laptop?")[-1]["content"]
    assert last.startswith("what's the best way to clean a wet laptop?")
    assert techref.LIQUID in last and "Technician note for this question" in last


def test_an_ordinary_question_reaches_the_model_unchanged():
    assert chat_messages("what is the capital of France")[-1]["content"] == "what is the capital of France"


def test_a_repair_answer_gets_room_to_finish():
    assert chat_body("m", "what is the capital of France", 8192)["options"]["num_predict"] == REPLY_TOKENS == 512
    assert chat_body("m", "my pc won't boot", 8192)["options"]["num_predict"] == TECH_REPLY_TOKENS == 1200
    assert chat_body("m", "my pc won't boot", 4096)["options"]["num_predict"] == TECH_REPLY_TOKENS_SMALL == 800
    assert chat_body("m", "yes", 8192, history=_REPAIR_TALK)["options"]["num_predict"] == TECH_REPLY_TOKENS
    assert chat_body("m", "yes", 8192)["options"]["num_predict"] == REPLY_TOKENS


def test_the_low_levels_get_one_topic():
    question = "my pc won't boot after I replaced the power supply"
    small = chat_body("m", question, 4096)["messages"][-1]["content"]
    large = chat_body("m", question, 8192)["messages"][-1]["content"]
    assert techref.NO_POST in small and techref.PSU not in small
    assert techref.NO_POST in large and techref.PSU in large


def test_the_standing_instructions_allow_commands_only_with_the_note():
    text = system_prompt()
    assert "Do not paste shell commands, PowerShell, or Task Manager steps, unless a technician note" in text
    assert "unless a note on the question asks for a detailed answer" in text
    assert "Never say an earlier answer again word for word" in text
    # The same text for every question, so Ollama's prompt cache holds.
    first = chat_messages("my pc won't boot")[0]["content"]
    assert first == chat_messages("what time is it")[0]["content"] == chat_messages("is it true that bats are blind")[0]["content"]


def test_nothing_here_reaches_past_this_pc():
    import inspect

    from babysitter import knowledge

    for module in (techref, knowledge):
        source = inspect.getsource(module)
        for banned in ("import urllib", "import requests", "import socket", "import subprocess", "http://", "https://",
                       "anthropic", "openai"):
            assert banned not in source, (module.__name__, banned)


# ---------- fact check ----------

@pytest.mark.parametrize("question", [
    "fact check this: the great wall is visible from space", "is it true that we only use 10% of our brains",
    "true or false: bats are blind", "can you verify that Einstein failed math", "is that right?",
    "did Napoleon really lose because of his height", "is that actually true",
    "I heard that goldfish have a 3 second memory, is that so?", "am I right that Sydney is the capital of Australia",
    "is it a myth that cracking knuckles causes arthritis", "is that real or fake", "fact-check that for me",
    "did Marie Antoinette really say let them eat cake", "debunk this for me",
    "is there any truth to the 5 second rule", "how accurate is that",
])
def test_a_fact_check_is_recognised(question):
    assert wants_fact_check(question), question
    assert fact_check_note(question) == FACT_CHECK_NOTE


@pytest.mark.parametrize("question", [
    "what time is it", "tell me a joke", "verify my email address", "what is photosynthesis",
    "did you really like it", "really good pizza near me", "who is Taylor Swift", "is it going to rain",
    "is that a dog", "can you confirm my appointment", "I heard a noise", "what's true love", "check my spelling",
    "how do I verify a checksum", "is it right to tip 20 percent", "really?", "my pc won't boot", "",
])
def test_an_ordinary_question_is_not_a_fact_check(question):
    assert not wants_fact_check(question), question
    assert fact_check_note(question) == ""


def test_the_fact_check_note_asks_for_a_verdict_and_an_honest_not_sure():
    for must in ("Give the verdict first", "true, false, partly true, or not sure", "how sure you are",
                 "do not guess", "say look up, then the claim", "that search asks him first",
                 "Never invent a source", "do not agree just because the question expects a yes"):
        assert must in FACT_CHECK_NOTE, must


def test_look_up_is_the_search_that_asks_first():
    # The note points at "look up ...". That has to be a real command that asks before it searches.
    from babysitter.intents import match_tool

    intent = match_tool("look up the great wall of china visible from space")
    assert intent is not None and intent.kind == "web" and intent.ask.strip().endswith("?")


def test_the_fact_check_note_reaches_the_model():
    last = chat_messages("is it true that bats are blind")[-1]["content"]
    assert last.startswith("is it true that bats are blind") and FACT_CHECK_NOTE in last
    assert FACT_CHECK_NOTE not in chat_messages("are bats mammals")[-1]["content"]


def test_a_repair_fact_check_gets_both_notes():
    last = chat_messages("is it true that rice dries out a wet laptop")[-1]["content"]
    assert techref.LIQUID in last and FACT_CHECK_NOTE in last


# ---------- a sound is not a question ----------

@pytest.mark.parametrize("line", ["Mm.", "mm", "hmm", "Hmm...", "uh", "um", "um, uh", "Mhm.", "ah", "huh?", "uh huh",
                                  "mmm", "er", "erm"])
def test_a_sound_is_not_a_question(line):
    assert speech.is_filler_sound(line), line


@pytest.mark.parametrize("line", ["mom", "oh no", "ham", "um what time is it", "yes", "no", "hmm what about tomorrow",
                                  "why", "a", "I", "hm hm hm hm", "", "ok"])
def test_words_are_not_sounds(line):
    assert not speech.is_filler_sound(line), line


# ---------- a bare yes ----------

@pytest.mark.parametrize("line", ["yes", "Yes.", "yeah", "yes please", "sure", "okay", "yep go ahead", "please"])
def test_a_yes_to_an_offer_is_spelled_out(line):
    sent = speech.go_on_prompt(line, "It's a power fault. Want the steps to test it?")
    assert sent.startswith(speech.GO_ON_START) and "saying yes to the question you just asked" in sent
    assert "Do not repeat" in sent


@pytest.mark.parametrize("line", ["tell me more", "go on", "more details", "continue", "elaborate", "yes", "yeah"])
def test_a_request_for_more_after_a_plain_answer_is_spelled_out(line):
    sent = speech.go_on_prompt(line, "Paris is the capital of France.")
    assert sent.startswith(speech.GO_ON_START) and "Add new detail" in sent


@pytest.mark.parametrize("line, previous", [
    ("okay", "Paris is the capital of France."),      # an acknowledgement
    ("alright", "Paris is the capital of France."),
    ("okay thanks", "Want the steps?"),
    ("no", "Want the steps?"),
    ("yes", ""),                                       # nothing came before
    ("what about Lyon", "Paris is the capital of France."),
    ("yeah but what about tomorrow then", "Want the steps?"),
    ("", "Want the steps?"),
])
def test_other_lines_are_sent_as_they_are(line, previous):
    assert speech.go_on_prompt(line, previous) == ""


def test_the_two_modules_agree_on_how_a_go_on_line_starts():
    assert speech.GO_ON_START == techref.GO_ON_START


# ---------- the same answer twice ----------

_WIPE = "Wipe the keys gently with a microfiber cloth dampened with water. Then let it air dry for a few hours before use."


def test_the_same_answer_again_becomes_a_short_question():
    assert speech.unrepeated(_WIPE, _WIPE, "Mm.") == speech.REPEAT_LINE
    assert speech.unrepeated(_WIPE.replace("gently", "softly"), _WIPE, "yes") == speech.REPEAT_LINE
    assert speech.unrepeated("**" + _WIPE + "**", _WIPE, "yes") == speech.REPEAT_LINE  # marks don't hide it


def test_a_new_answer_is_left_alone():
    fresh = "Don't turn it on. Unplug it, disconnect the battery, and clean the board with isopropyl alcohol."
    assert speech.unrepeated(fresh, _WIPE, "yes") == fresh
    assert speech.unrepeated(_WIPE + " " + fresh + " " + fresh, _WIPE, "yes") != speech.REPEAT_LINE  # it went on to add more
    assert speech.unrepeated(_WIPE, "", "yes") == _WIPE  # nothing before it
    assert speech.unrepeated("It's 4.", "It's 4.", "what is 2 plus 2") == "It's 4."  # a short fact can be the same


def test_asking_for_it_again_gets_it_again():
    assert speech.unrepeated(_WIPE, _WIPE, "say that again") == _WIPE
    assert speech.unrepeated(_WIPE, _WIPE, "can you repeat the steps") == _WIPE


def test_a_long_answer_is_compared_with_the_part_that_was_remembered():
    long_reply = " ".join(f"Step {n} is to check part number {n} carefully and write the result down." for n in range(1, 40))
    remembered = speech.remembered_reply(long_reply)
    assert len(remembered) < len(long_reply)
    assert speech.near_repeat(long_reply, remembered)


def test_an_opening_that_repeats_waits_for_the_whole_reply():
    assert not speech.lead_allowed("Wipe the keys gently with a microfiber cloth dampened with water.", _WIPE)
    assert speech.lead_allowed("Don't turn it on.", _WIPE)
    assert speech.lead_allowed("Yes.", "Yes. It is.")          # too short to mean anything
    assert not speech.lead_allowed("1.", "")                    # a bare list number is not an opening
    assert speech.lead_allowed("Don't turn it on.", "")


# ---------- a detailed answer, spoken ----------

_DETAILED = """Don't turn it on, and unplug the charger now.

1. Hold the power button until it is fully off
2. Disconnect the battery.
3. Clean the board with 99% isopropyl alcohol and a soft brush.

To see the battery's health later, run this:

```
powercfg /batteryreport
```

- Let it dry for 48 hours
- Back up your files as soon as it starts.

Rice doesn't help. A shop can clean it properly. Corrosion can show up weeks later. Keep an eye on it."""


def test_a_detailed_answer_speaks_the_steps_and_keeps_code_on_the_screen():
    spoken, rest = speech.voice_and_rest(_DETAILED, detailed=True)
    assert spoken.startswith("Don't turn it on, and unplug the charger now. Step 1: Hold the power button until it is fully off.")
    assert "Step 3: Clean the board with 99% isopropyl alcohol and a soft brush." in spoken
    assert "powercfg" not in spoken and "powercfg" not in rest and "```" not in spoken
    assert "To see the battery's health later, run this." in spoken
    assert spoken.endswith("Rice doesn't help. " + speech.COMMANDS_ON_SCREEN)
    assert len(speech.sentences(spoken)) == speech.DETAIL_SENTENCES + 1 == 9
    assert rest == "A shop can clean it properly. Corrosion can show up weeks later. Keep an eye on it."


def test_the_ordinary_answer_is_still_short():
    spoken, rest = speech.voice_and_rest(_DETAILED)
    assert spoken == "Don't turn it on, and unplug the charger now."  # a list and code: one line, as before
    plain = "One. Two. Three. Four. Five."
    assert speech.voice_and_rest(plain) == ("One. Two. Three.", "Four. Five.")
    assert speech.voice_and_rest(plain, detailed=True) == (plain, "")


def test_a_detailed_answer_with_only_code_after_it_says_where_the_commands_are():
    reply = "Run the system file check.\n\n```\nsfc /scannow\n```"
    spoken, rest = speech.voice_and_rest(reply, detailed=True)
    assert spoken == "Run the system file check. The commands are on the screen, under Show details." and rest == ""


def test_an_empty_or_code_only_reply_has_nothing_to_say():
    assert speech.voice_and_rest("", detailed=True) == ("", "")
    assert speech.voice_and_rest("```\nsfc /scannow\n```", detailed=True) == ("", "")


def test_error_codes_are_still_spelled_in_a_detailed_answer():
    spoken, _rest = speech.voice_and_rest("The code 0x1A means memory. Test the RAM.", detailed=True)
    assert "0 x 1 A" in spoken


def test_the_rest_after_an_opening_survives_a_heading_or_a_step():
    # The opening was cut from the stream as plain words; the finished reply laid a heading out as its own sentence.
    assert speech.rest_after_lead("Don't turn it on Unplug it.", "Don't turn it on. Unplug it. Then wait.") == "Then wait."
    assert speech.rest_after_lead("Paris.", "Paris. It's on the Seine.") == "It's on the Seine."
    assert speech.rest_after_lead("Something else.", "Paris. It's on the Seine.") == ""


# ---------- the window: back-to-back questions ----------

class _Signal:
    def __init__(self) -> None:
        self.slots: list = []

    def connect(self, slot) -> None:
        self.slots.append(slot)


class _FakeJob:
    """Stands in for the model thread: it records what it was asked and never calls Ollama."""

    made: list = []

    def __init__(self, ollama, model, prompt, num_ctx, history=None, images=None, **kwargs) -> None:
        self.prompt = prompt
        self.history = [dict(item) for item in history or []]
        self.cancel = threading.Event()
        self.running = False
        self.turn = 0
        for name in ("first_token", "lead_ready", "succeeded", "failed", "measured", "finished"):
            setattr(self, name, _Signal())
        _FakeJob.made.append(self)

    def start(self) -> None:
        self.running = True

    def isRunning(self) -> bool:
        return self.running

    def answer(self, shell, reply: str) -> None:
        self.running = False
        shell._asked(reply, self.turn)


@pytest.fixture
def window(tmp_path, monkeypatch):
    from PySide6.QtWidgets import QApplication

    monkeypatch.setenv("BABYSITTER_DATA_DIR", str(tmp_path))
    app = QApplication.instance() or QApplication([])
    import babysitter.ui.shell as shell_module
    from babysitter.controller import Controller

    controller = Controller()
    shell = shell_module.Shell(controller)
    controller.power.state = "on"
    _FakeJob.made = []
    monkeypatch.setattr(shell_module, "_AskJob", _FakeJob)
    monkeypatch.setattr(shell, "_store_job", lambda name, job: setattr(shell, name, job))
    monkeypatch.setattr(shell, "_maybe_suggest", lambda text: False)
    monkeypatch.setattr(shell, "_maybe_house", lambda text: False)
    spoken: list = []
    monkeypatch.setattr(shell, "_speak", lambda text, *a, **k: spoken.append(text))
    shell.said = spoken
    try:
        yield shell
    finally:
        shell._filler.stop()
        shell._ask_job = None
        shell.registrar.clear()
        controller.shutdown_threads()
        shell.window.close()
        app.processEvents()


def _ask(shell, line: str) -> None:
    shell._pending_line = line
    shell._send_heard()


def _pairs(shell) -> list[tuple[str, str]]:
    return [(item["role"], item["content"]) for item in shell._history]


def test_a_second_question_waits_and_is_answered_next(window):
    shell = window
    _ask(shell, "what is the capital of France")
    assert len(_FakeJob.made) == 1
    _ask(shell, "and how many people live in Lyon")
    assert len(_FakeJob.made) == 1                       # not sent yet, and not dropped
    assert shell._queued_question == "and how many people live in Lyon"
    assert shell._pending_line == "what is the capital of France"   # the reply on its way still belongs to this
    _FakeJob.made[0].answer(shell, "Paris.")
    assert len(_FakeJob.made) == 2 and _FakeJob.made[1].prompt == "and how many people live in Lyon"
    assert shell._queued_question == ""
    _FakeJob.made[1].answer(shell, "About 520,000.")
    assert _pairs(shell) == [
        ("user", "what is the capital of France"), ("assistant", "Paris."),
        ("user", "and how many people live in Lyon"), ("assistant", "About 520,000."),
    ]


def test_the_second_question_sees_the_first_answer(window):
    shell = window
    _ask(shell, "what is the capital of France")
    _ask(shell, "and of Spain")
    _FakeJob.made[0].answer(shell, "Paris.")
    assert _FakeJob.made[1].history == [{"role": "user", "content": "what is the capital of France"},
                                        {"role": "assistant", "content": "Paris."}]


def test_only_the_newest_waiting_question_is_kept(window):
    shell = window
    _ask(shell, "what is the capital of France")
    _ask(shell, "and of Spain")
    _ask(shell, "actually, of Portugal")
    _FakeJob.made[0].answer(shell, "Paris.")
    assert [job.prompt for job in _FakeJob.made] == ["what is the capital of France", "actually, of Portugal"]


def test_a_waiting_question_is_sent_when_the_first_one_fails(window):
    shell = window
    _ask(shell, "what is the capital of France")
    _ask(shell, "and of Spain")
    first = _FakeJob.made[0]
    first.running = False
    shell._ask_failed("what is the capital of France", "The model did not answer.", first.turn)
    assert len(_FakeJob.made) == 2 and _FakeJob.made[1].prompt == "and of Spain"


def test_stopping_the_reply_drops_the_waiting_question(window):
    shell = window
    _ask(shell, "what is the capital of France")
    _ask(shell, "and of Spain")
    shell._cut_off()
    assert shell._queued_question == ""
    _FakeJob.made[0].running = False
    shell._speak_done()
    assert len(_FakeJob.made) == 1


def test_a_waiting_question_is_sent_when_the_voice_finishes(window, monkeypatch):
    shell = window
    _ask(shell, "what is the capital of France")
    first = _FakeJob.made[0]
    # This time the voice is "speaking", so the next question goes out when it is done.
    monkeypatch.setattr(shell, "_speak", lambda text, *a, **k: setattr(shell, "_speaking", True))
    _ask(shell, "and of Spain")
    first.answer(shell, "Paris.")
    assert len(_FakeJob.made) == 1
    shell._speak_done()
    assert len(_FakeJob.made) == 2 and _FakeJob.made[1].prompt == "and of Spain"


def test_an_old_answer_finishing_aloud_is_not_recorded_against_the_new_question(window, monkeypatch):
    shell = window
    monkeypatch.setattr(shell, "_speak", lambda text, *a, **k: setattr(shell, "_speaking", True))
    _ask(shell, "what is the capital of France")
    _FakeJob.made[0].answer(shell, "Paris.")
    # Typed while Paris is still being said: the second question starts right away.
    _ask(shell, "what is the capital of Spain")
    assert len(_FakeJob.made) == 2
    shell._speak_done()                                   # "Paris." finishes aloud
    _FakeJob.made[1].answer(shell, "Madrid.")
    assert _pairs(shell) == [
        ("user", "what is the capital of France"), ("assistant", "Paris."),
        ("user", "what is the capital of Spain"), ("assistant", "Madrid."),
    ]


def test_a_timer_set_while_thinking_does_not_take_the_answer(window):
    shell = window
    _ask(shell, "what is the capital of France")
    _ask(shell, "set a timer for 5 minutes")              # handled on this PC, at once
    assert len(_FakeJob.made) == 1 and shell._queued_question == ""
    _FakeJob.made[0].answer(shell, "Paris.")
    pairs = _pairs(shell)
    assert ("user", "what is the capital of France") in pairs
    assert pairs[pairs.index(("user", "what is the capital of France")) + 1] == ("assistant", "Paris.")
    assert ("user", "set a timer for 5 minutes") in pairs
    shell._undo_timer()


# ---------- the window: yes, sounds, and repair answers ----------

def test_a_bare_yes_reaches_the_model_spelled_out(window):
    shell = window
    shell.controller.settings.proactivity = 3              # offers are kept at this level
    _ask(shell, "why is my room cold")
    _FakeJob.made[0].answer(shell, "Probably a draft. Want the ways to find it?")
    _ask(shell, "yes")
    sent = _FakeJob.made[1].prompt
    assert sent.startswith("Yes, go on.") and "saying yes to the question you just asked" in sent
    _FakeJob.made[1].answer(shell, "Hold a candle near the window frame.")
    assert _pairs(shell)[-2:] == [("user", "yes"), ("assistant", "Hold a candle near the window frame.")]


def test_a_yes_with_nothing_before_it_is_sent_as_it_is(window):
    shell = window
    _ask(shell, "yes")
    assert _FakeJob.made[0].prompt == "yes"


def test_a_heard_sound_is_not_sent(window):
    shell = window
    shell._skip_redecode = True
    shell._heard("Mm.")
    assert _FakeJob.made == [] and shell._history == []
    shell._skip_redecode = True
    shell._heard("what is the capital of France")
    assert len(_FakeJob.made) == 1


def test_a_sound_leaves_the_rest_waiting_for_a_yes(window):
    shell = window
    shell._more_text = "The rest of the answer."
    shell._awaiting_more = True
    shell._skip_redecode = True
    shell._heard("hmm")
    assert shell._more_text == "The rest of the answer." and shell._awaiting_more is True


def test_a_repair_answer_is_spoken_at_length_and_shown_whole(window):
    shell = window
    _ask(shell, "what's the best way to clean a wet laptop?")
    assert shell._tech_turn is True
    _FakeJob.made[0].answer(shell, _DETAILED)
    said = shell.said[-1]
    assert "Step 1: Hold the power button until it is fully off." in said and "powercfg" not in said
    shown = shell.window.home.reply_detail.text()
    assert "powercfg /batteryreport" in shown and "1. Hold the power button" in shown   # whole, as written
    assert not shell.window.home.details_button.isHidden()
    assert shell._more_text.endswith("Keep an eye on it.")
    assert shell._tech_turn is False


def test_an_ordinary_answer_is_still_three_sentences(window):
    shell = window
    _ask(shell, "tell me about Paris")
    assert shell._tech_turn is False
    _FakeJob.made[0].answer(shell, "One. Two. Three. Four. Five.")
    assert shell.said[-1] == "One. Two. Three."


def test_a_yes_after_a_repair_answer_is_still_a_repair_turn(window):
    shell = window
    _ask(shell, "my pc won't boot")
    _FakeJob.made[0].answer(shell, "Check the power cable and the switch on the power supply first.")
    _ask(shell, "tell me more")
    assert shell._tech_turn is True
    assert _FakeJob.made[1].prompt.startswith("Yes, go on.")
    body = chat_body("m", _FakeJob.made[1].prompt, 8192, history=_FakeJob.made[1].history)
    assert techref.NO_POST in body["messages"][-1]["content"] and body["options"]["num_predict"] == TECH_REPLY_TOKENS


# ---------- the model thread: the repeat guard ----------

class _Ollama:
    def __init__(self, pieces) -> None:
        self.pieces = pieces
        self.last_turn_stats = {}

    def iter_reply(self, *args, **kwargs):
        yield from self.pieces


def _run_job(pieces, history, prompt="yes"):
    from babysitter.ui.shell import _AskJob

    job = _AskJob(_Ollama(pieces), "m", prompt, 8192, history)
    leads: list = []
    replies: list = []
    job.lead_ready.connect(leads.append)
    job.succeeded.connect(replies.append)
    job.run()                                             # on this thread: no model, no network
    return leads, replies


def test_the_model_thread_does_not_say_the_last_answer_again():
    from PySide6.QtWidgets import QApplication

    QApplication.instance() or QApplication([])
    history = [{"role": "user", "content": "what's the best way to clean a wet laptop?"},
               {"role": "assistant", "content": _WIPE}]
    first, second = _WIPE.split(". ", 1)
    leads, replies = _run_job([first + ". ", second], history, prompt="Mm.")
    assert leads == [] and replies == [speech.REPEAT_LINE]


def test_the_model_thread_passes_a_new_answer_through():
    from PySide6.QtWidgets import QApplication

    QApplication.instance() or QApplication([])
    history = [{"role": "user", "content": "q"}, {"role": "assistant", "content": _WIPE}]
    leads, replies = _run_job(["Don't turn it on. ", "Unplug it and disconnect the battery."], history)
    assert leads == ["Don't turn it on."]
    assert replies == ["Don't turn it on. Unplug it and disconnect the battery."]


def test_the_model_thread_repeats_when_asked_to():
    from PySide6.QtWidgets import QApplication

    QApplication.instance() or QApplication([])
    history = [{"role": "user", "content": "q"}, {"role": "assistant", "content": _WIPE}]
    _leads, replies = _run_job([_WIPE], history, prompt="say that again slowly")
    assert replies == [_WIPE]


def test_the_model_thread_holds_back_a_bare_list_number():
    from PySide6.QtWidgets import QApplication

    QApplication.instance() or QApplication([])
    leads, replies = _run_job(["1. ", "Unplug it. ", "2. Open it."], [])
    assert leads == [] and replies == ["1. Unplug it. 2. Open it."]


# Audit, 1 Dec 2026: phrasings the first version missed, and look-alikes it must leave alone.
@pytest.mark.parametrize("line,topic", [
    ("how do i find a short on a motherboard", "board"),
    ("there's a short on my gpu", "board"),
    ("how do I check for a short", "board"),
    ("computer fans spin but nothing on screen", "no_post"),
    ("my laptop screen is black", "no_post"),
    ("pc smells like burning", "smoke"),
    ("my gpu power cable melted", "smoke"),
    ("my charger is sparking", "smoke"),
    ("my wifi keeps disconnecting", "network"),
    ("usb ports not working", "general"),
    ("computer makes a buzzing noise", "general"),
    ("how do i update my bios", "general"),
    ("how do i make a bootable usb", "general"),
    ("how to clean my pc", "general"),
    ("how do i get rid of a virus on my computer", "windows"),
])
def test_audit_phrasings_are_repair_questions(line, topic):
    assert topic in techref.topics(line)


@pytest.mark.parametrize("line", [
    "i watched a short film on my laptop",
    "write a short story about a computer",
    "i need a short break from my computer",
    "the smoke alarm keeps beeping",
    "we had a bonfire and i smell like smoke",
    "my ice cream melted",
    "where can i buy a usb cable",
    "how do i get rid of a virus",
])
def test_audit_look_alikes_are_not_repair_questions(line):
    assert techref.topics(line) == []


def test_smoke_comes_first_and_says_unplug():
    assert techref.topics("my pc smells like burning and won't turn on")[0] == "smoke"
    assert "unplug it now" in techref.SMOKE and "do not turn it back on" in techref.SMOKE


@pytest.mark.parametrize("line,expected", [
    ("was the moon landing fake", True),
    ("is it true love", False),
    ("is that right turn safe", False),
    ("am i right to be upset", False),
    ("am i right that bats are blind", True),
])
def test_audit_fact_check_phrasings(line, expected):
    from babysitter.knowledge import wants_fact_check

    assert wants_fact_check(line) is expected


def test_a_waiting_question_says_so_when_the_ai_went_off(window):
    shell = window
    _ask(shell, "what is the capital of France")
    _ask(shell, "and of Spain")
    shell.controller.power.state = "off"
    _FakeJob.made[0].answer(shell, "Paris.")
    assert len(_FakeJob.made) == 1 and shell._queued_question == ""
    assert shell.window.home.spoken.text() == "Paris."     # the answer stays on the screen
    assert len(shell.said) == 1                             # and nothing else was sent or said


class _OneReplyModel:
    """Stands in for Ollama: streams one fixed reply."""

    def __init__(self, reply: str) -> None:
        self.reply = reply
        self.last_turn_stats = {}

    def iter_reply(self, *args, **kwargs):
        yield from self.reply.split(" ")[:1]
        yield " " + " ".join(self.reply.split(" ")[1:])


_GI = "The GI Bill gave veterans money for college, home loans, and starting businesses after the war ended."


def _run_one_reply(reply: str, prompt: str, history) -> list:
    from PySide6.QtWidgets import QApplication

    QApplication.instance() or QApplication([])
    import babysitter.ui.shell as shell_module

    job = shell_module._AskJob(_OneReplyModel(reply), "m", prompt, 4096, history)
    out: list = []
    job.succeeded.connect(out.append)
    job.run()
    return out


def test_the_same_question_twice_gets_the_answer_again():
    history = [{"role": "user", "content": "what was the GI Bill?"}, {"role": "assistant", "content": _GI}]
    assert _run_one_reply(_GI, "What was the GI bill", history) == [_GI]


def test_a_stray_line_that_brings_the_same_answer_back_is_caught():
    history = [{"role": "user", "content": "what was the GI Bill?"}, {"role": "assistant", "content": _GI}]
    from babysitter.plugins.voice.speech import REPEAT_LINE

    assert _run_one_reply(_GI, "okay so", history) == [REPEAT_LINE]


def test_yes_to_a_real_question_carries_on_from_the_answer():
    from babysitter.plugins.voice.speech import go_on_prompt

    prompt = go_on_prompt("yes", "Is the laptop still plugged in?")
    assert "take yes as his answer and carry on" in prompt
    assert "do not ask the same question again" in prompt


# Live check, 2 Dec 2026 (qwen3.5:9b): what the real model got wrong, and the fixes.
def test_wifi_on_a_laptop_is_a_network_question_not_charging():
    assert techref.topics("my wifi keeps disconnecting on my laptop") == ["network"]
    assert techref.topics("bluetooth headphones keep cutting out") == ["network"]
    assert techref.topics("my laptop won't charge") == ["laptop_console"]
    assert "Allow the computer to turn off this device to save power" in techref.NETWORK
    assert "`netsh winsock reset`" in techref.NETWORK


def test_apps_not_in_ubuntus_repositories_are_named():
    assert "Discord (the .deb from discord.com" in techref.LINUX
    assert "`apt policy NAME`" in techref.LINUX


def test_no_filler_commands_and_no_guessed_package_names():
    assert "never add one just to have a command" in techref.PREAMBLE
    assert "Never guess a package name" in techref.PREAMBLE


@pytest.mark.parametrize("reply,heard,unheard", [
    ("Run `sudo apt update` first.", "Run the command on the screen first.", "sudo"),
    ("Open `eventvwr.msc` to check.", "Open the command on the screen to check.", "eventvwr"),
    ("That MEMORY_MANAGEMENT code means RAM.", "That MEMORY MANAGEMENT code means RAM.", "MEMORYMANAGEMENT"),
    ("Install `discord` from Flathub.", "Install discord from Flathub.", "`"),
])
def test_detailed_speech_does_not_read_commands_out(reply, heard, unheard):
    from babysitter.plugins.voice.speech import voice_and_rest

    spoken = voice_and_rest(reply, detailed=True)[0]
    assert spoken.startswith(heard) and unheard not in spoken


@pytest.mark.parametrize("line,recent", [
    ("who won the 2026 world cup?", True),
    ("is the iphone 17 out yet?", True),
    ("what's the latest iphone", True),
    ("how much does an rtx 5090 cost", True),
    ("what is the capital of australia", False),
    ("what year did ww2 end", False),
    ("tell me about 2019", False),
])
def test_recent_questions_get_the_date_and_the_memory_warning(line, recent):
    from babysitter.knowledge import is_recent_question, recent_note

    assert is_recent_question(line, 2026) is recent
    note = recent_note(line, "December 02, 2026", 2026)
    assert ("Today is December 02, 2026" in note) is recent
    if recent:
        assert "Never say something has not happened yet" in note


def test_the_recent_note_rides_on_the_question_line():
    from datetime import datetime, timezone

    from babysitter.ollama import chat_messages

    line = chat_messages("who won the 2026 world cup?", now=datetime(2026, 12, 2, tzinfo=timezone.utc))[-1]["content"]
    assert "Recent-events note. Today is December 02, 2026" in line
