"""The worst bugs the 0.35.4 voice simulation found, one test each."""

from datetime import datetime

import pytest

from babysitter.commands import match_quick_command
from babysitter.plugins.voice.keyword import strip_wake


def _clock(line: str) -> tuple[int, int]:
    quick = match_quick_command(line)
    assert quick is not None and quick.when, line
    due = datetime.fromisoformat(quick.when)
    return due.hour, due.minute


@pytest.mark.parametrize("line", ["set an alarm for seven a m", "alarm at 7 a.m", "set an alarm for 7 a. m.", "wake me at seven a m"])
def test_am_written_any_way_is_the_morning(line):
    """'seven a m' (how some hearing engines write it) set the alarm for 7 PM."""
    assert _clock(line) == (7, 0)


@pytest.mark.parametrize("line", ["Clear the timer.", "Hey scan my pc.", "hey my town is leeds", "Hey can you remind me", "Hey call mom"])
def test_a_line_without_the_name_keeps_its_first_words(line):
    """With the name Kari, "clear" and "hey scan" were taken for the name and dropped."""
    assert strip_wake(line, "kari") == line


@pytest.mark.parametrize("line", ["Corey what time is it", "hey Corey what time is it", "he car what time is it", "Kari, clear the timer"])
def test_the_name_heard_loosely_after_the_wake_word_still_goes(line):
    assert not strip_wake(line, "kari").lower().startswith(("corey", "he car", "kari", "hey"))


def test_asking_about_the_timer_never_cancels_it():
    assert match_quick_command("when does the timer go off").kind == "next_reminder"
    assert match_quick_command("stop my timer").kind == "cancel_timer"


@pytest.mark.parametrize("line,expected", [
    ("set a timer 10", 600), ("timer for ten", 600), ("time me for 25 minutes", 1500),
    ("set a timer for an hour thirty", 5400), ("start the clock for 10 minutes", 600),
])
def test_timer_lengths_said_loosely(line, expected):
    quick = match_quick_command(line)
    assert quick.kind == "timer" and quick.seconds == expected


@pytest.mark.parametrize("line", [
    "remind me 6 pm stretch", "reminder 6 p.m. stretch", "stretch at 6 pm remind me", "6 p.m. remind me to stretch",
    "remind me at half six in the evening to stretch",
])
def test_reminders_without_at_or_in_another_order_still_ring(line):
    hour, minute = _clock(line)
    assert (hour, minute) in {(18, 0), (18, 30)}


def test_in_like_twenty_minutes_and_a_bare_number_ring():
    for line in ("remind me in like 20 minutes to check the oven", "remind me in 20 to check the oven", "20 minutes remind me oven"):
        quick = match_quick_command(line)
        gap = (datetime.fromisoformat(quick.when) - datetime.now().astimezone()).total_seconds() / 60
        assert 18 < gap < 22, line


@pytest.mark.parametrize("line", [
    "be nicer", "please can you remember the name of that movie", "remember to breathe is good advice",
    "what do you think of my schedule", "is game mode on the ps5 worth it", "slow down the video", "cancel my reminders",
    "the timer on my oven is broken", "i have so many emails to answer", "and also check my email",
])
def test_ordinary_sentences_stay_with_the_chat(line):
    assert match_quick_command(line) is None
