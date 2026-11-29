"""Paste-ready suggestions and the closing question (0.35.5)."""

import pytest

from babysitter.plugins.voice.speech import trim_closing_question
from babysitter.writing import split_copy, strip_copy_marks, wants_copy_text


@pytest.mark.parametrize("line", [
    "Rewrite this to sound more academic: social media is bad",
    "Check my grammar: their going to the libary",
    "Give me a thesis statement for an essay on sleep",
    "Fix the grammar in the paragraph on my screen.",
    "Cite this book in MLA",
    "Summarize the causes of World War One in two sentences.",
    "Give me three synonyms for important.",
    "Write me a short conclusion for my essay",
])
def test_requests_for_text_to_use(line):
    assert wants_copy_text(line)


@pytest.mark.parametrize("line", ["What is a thesis statement?", "How do I write a conclusion?", "Who wrote 1984?", "What's the capital of France?"])
def test_questions_about_writing_are_not_requests(line):
    assert not wants_copy_text(line)


def test_marked_text_is_what_gets_copied_and_the_marks_are_never_said():
    text, clean = split_copy("<copy>They're going to the library tomorrow.</copy> I fixed three words.")
    assert text == "They're going to the library tomorrow."
    assert "<copy>" not in clean and "I fixed three words." in clean
    assert strip_copy_marks("<copy>Hi there.</copy> Done.") == "Hi there. Done."


def test_without_marks_a_lead_in_or_a_quote_is_used():
    text, _ = split_copy("Here is the corrected version: There are many reasons. It affects their sleep. That should read better now.")
    assert text == "There are many reasons. It affects their sleep."
    text, _ = split_copy('Try: "The frequent use of social media harms adolescents." Does that work?')
    assert text == "The frequent use of social media harms adolescents."
    assert split_copy("Canberra is the capital.")[0] == ""


def test_the_nosy_closing_question_goes_and_a_real_one_stays():
    assert trim_closing_question(
        "The capital is Canberra, not Sydney. It was chosen as a compromise in 1908. Did you have to plan a trip there soon?"
    ) == "The capital is Canberra, not Sydney. It was chosen as a compromise in 1908."
    assert trim_closing_question("Did you mean the film or the book?") == "Did you mean the film or the book?"
    assert trim_closing_question("Paris. Do you want more?") == "Paris. Do you want more?"
