"""0.35.8: real-world meanings first, checked safety facts, and shorthand said the way people say it."""

import pytest

from babysitter.knowledge import FACT_764, FACT_SEXTORTION, reference_note
from babysitter.ollama import chat_messages
from babysitter.plugins.voice.speech import speakable


@pytest.mark.parametrize("question", ["what is 764", "whats 764?", "who are 764", "what's 764",
                                      "have you heard of 764", "is 764 dangerous for my kid",
                                      "what is seven six four"])
def test_a_question_about_764_gets_the_checked_facts(question):
    note = reference_note(question)
    assert FACT_764 in note
    assert "real" in note and "ZIP code" in note and "FBI" in note


@pytest.mark.parametrize("question", ["what's 764 times 3", "764 plus 12", "is 764 divided by 4 a whole number",
                                      "what is 764 dollars in euros", "add 764 and 300"])
def test_arithmetic_with_764_is_left_alone(question):
    assert FACT_764 not in reference_note(question)


def test_sextortion_gets_the_help_facts():
    note = reference_note("my friend is being sextorted what do i do")
    assert FACT_SEXTORTION in note and "988" in note and "do not pay" in note


@pytest.mark.parametrize("question", ["what time is it", "what's up", "what is the capital of France", "who is Hitler",
                                      "what is photosynthesis", "who is Taylor Swift", "what is BTS", "what is Akatsuki",
                                      "what is the best way to study for a test tomorrow", "set a timer for 5 minutes"])
def test_ordinary_questions_get_no_extra_note(question):
    assert reference_note(question) == ""


def test_the_facts_reach_the_model_with_the_question():
    messages = chat_messages("what is 764")
    assert FACT_764 in messages[-1]["content"]
    assert "Do not assume the person asking is a victim" in messages[-1]["content"]
    assert FACT_764 not in chat_messages("what is the capital of France")[-1]["content"]


@pytest.mark.parametrize("written, said", [
    ("WW2 ended in 1945.", "World War 2 ended in 1945."),
    ("WWII was longer than WWI.", "World War 2 was longer than World War 1."),
    ("After World War II, and WW 1 before it.", "After World War 2, and World War 1 before it."),
    ("Henry VIII had six wives.", "Henry the Eighth had six wives."),
    ("Elizabeth II and Pope John Paul II", "Elizabeth the Second and Pope John Paul the Second"),
    ("Read Part II and Chapter IV.", "Read Part 2 and Chapter 4."),
    ("Type II diabetes", "Type 2 diabetes"),
    ("Mt. Everest, aka Chomolungma", "Mount Everest, also known as Chomolungma"),
    ("built c. 1500", "built around 1500"),
    ("on Jan. 5", "on January 5"),
    ("The 764 network uses Discord.", "The seven six four network uses Discord."),
])
def test_shorthand_is_said_the_way_people_say_it(written, said):
    assert speakable(written) == said


@pytest.mark.parametrize("text", ["I think I can.", "WWE is on tonight.", "764 times 2 is 1528.",
                                  "Room 764 is upstairs.", "X marks the spot.", "I went home."])
def test_ordinary_words_and_numbers_are_not_changed(text):
    assert speakable(text) == text
