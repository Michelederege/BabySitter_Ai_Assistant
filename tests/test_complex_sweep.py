"""Bugs found by the 0.35.3 deeper sweep: fuzzing, calendar edges, damaged
files, multi-step conversations, and the reminder clock."""

import json
import os
import random
from datetime import datetime, timedelta

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

from babysitter.commands import match_quick_command, reminder_fields, when_from
from babysitter.intents import match_tool


def _local(*parts) -> datetime:
    return datetime(*parts).astimezone()


def _due(text: str, now: datetime) -> datetime | None:
    _note, due = reminder_fields(text, "", now)
    return datetime.fromisoformat(due) if due else None


def test_a_day_of_the_month_whose_time_has_gone_rolls_to_the_next_month_that_has_it():
    # Said on the 31st after 9: next 31st, not "no time".
    assert _due("on the 31st at 9 to pay", _local(2026, 12, 31, 10, 0)).date().isoformat() == "2027-01-31"
    assert _due("on the 31st at 11 to pay", _local(2026, 12, 31, 10, 0)).date().isoformat() == "2026-12-31"
    # No time said: 9 that morning, or the next month that has the day once 9 has gone.
    assert _due("on the 31st to pay", _local(2027, 1, 31, 8, 0)).date().isoformat() == "2027-01-31"
    assert _due("on the 31st to pay", _local(2027, 1, 31, 10, 0)).date().isoformat() == "2027-03-31"
    assert _due("on the 15th at 9 to pay", _local(2027, 1, 15, 10, 0)).date().isoformat() == "2027-02-15"
    # A weekday still rolls a week, and a named date still never slides.
    assert _due("on sunday at 9 to work", _local(2026, 12, 27, 10, 0)).date().isoformat() == "2027-01-03"
    assert _due("on december 1st to go", _local(2026, 12, 1, 12, 0)) is None


def test_a_length_across_a_clock_change_shows_the_new_wall_time():
    """'In 1 hour' at 1:30 on the spring-forward night rings at 3:30 on the wall clock."""
    now = _local(2027, 3, 14, 1, 30)
    due = _due("in 1 hour to check", now)
    assert due - now == timedelta(hours=1)
    assert due.utcoffset() == due.astimezone().utcoffset()  # the zone that time really has


def test_the_readers_never_crash_on_odd_input():
    random.seed(7)
    words = ("remind me at in on the to for timer set a hour minutes tomorrow tonight noon midnight 6pm 9am "
             "1st 31st 0 99 25:61 -5 1e9 half quarter past next friday december find open number remember "
             "cancel kari hey , . ? ! 😀").split()
    lines = ["", "?", "remind me at", "remind me in 0 minutes", "set a timer for 0 seconds",
             "remind me on the 0th", "remind me on the 32nd", "open number 99999999999999999999", "a" * 5000]
    lines += [" ".join(random.choice(words) for _ in range(random.randint(1, 10))) for _ in range(1500)]
    now = datetime.now().astimezone()
    for line in lines:
        quick = match_quick_command(line)
        match_tool(line)
        when_from(line, now)
        if quick is not None and quick.kind == "timer":
            assert 0 < quick.seconds <= 24 * 3600, line
        if quick is not None and quick.kind == "remind" and quick.when:
            assert datetime.fromisoformat(quick.when) > now - timedelta(minutes=1), line


def test_open_number_zero_is_asked_of_the_list_not_the_ai():
    assert match_quick_command("open number 0").kind == "open_number"
    assert match_quick_command("open number 0").seconds == 0
    assert match_quick_command("open number 5").seconds == 5


def test_saved_items_without_an_id_get_their_own(tmp_path, monkeypatch):
    """A goal with no id crashed 'what are my goals'; removing one id-less item removed them all."""
    monkeypatch.setenv("BABYSITTER_DATA_DIR", str(tmp_path))
    from babysitter.deskstore import load_list, remove_item
    from babysitter.goals import apply_spoken

    (tmp_path / "goals.json").write_text(
        json.dumps([{"text": "run"}, {"text": "swim", "id": ""}, {"text": "read", "id": 5}, {"text": "a", "id": "x"}, {"text": "b", "id": "x"}]),
        encoding="utf-8",
    )
    items = load_list("goals.json")
    ids = [item["id"] for item in items]
    assert all(isinstance(i, str) and i for i in ids) and len(set(ids)) == 5
    assert [item["id"] for item in load_list("goals.json")] == ids  # saved, so they stay the same
    remove_item("goals.json", ids[0])
    assert [item["text"] for item in load_list("goals.json")] == ["swim", "read", "a", "b"]
    turn = apply_spoken([{"text": "only one"}], match_quick_command("what are my goals") or _goals())
    assert "only one" in turn.speech


def _goals():
    from babysitter.goals import match_goal

    return match_goal("what are my goals")


def test_reminders_ring_earliest_first_and_say_when_they_were_missed(tmp_path, monkeypatch):
    monkeypatch.setenv("BABYSITTER_DATA_DIR", str(tmp_path))
    from PySide6.QtWidgets import QApplication

    app = QApplication.instance() or QApplication([])
    import babysitter.ui.shell as sh
    from babysitter.controller import Controller

    now = datetime.now().astimezone()
    stamp = lambda moment: moment.isoformat(timespec="seconds")  # noqa: E731
    (tmp_path / "schedule.json").write_text(json.dumps([
        {"id": "late5", "text": "take the pills", "due": stamp(now - timedelta(minutes=5))},
        {"id": "late2d", "text": "renew the permit", "due": stamp(now - timedelta(days=2))},
        {"id": "timer", "text": "Timer", "due": stamp(now - timedelta(seconds=1))},
    ]), encoding="utf-8")
    monkeypatch.setattr(sh, "default_folders", lambda: [])
    controller = Controller()
    shell = sh.Shell(controller)
    said: list[str] = []
    monkeypatch.setattr(shell, "_speak", lambda text, *a, **k: said.append(text))
    monkeypatch.setattr(shell.tray, "notify", lambda *a, **k: None)
    for _ in range(4):
        shell._check_reminders()
    assert len(said) == 3
    assert said[0].startswith("Missed earlier, due on ") and "renew the permit" in said[0]
    assert said[1] == "Reminder: take the pills."  # five minutes late is not "missed"
    assert said[2] == "Time's up. Your timer is done."
    shell.registrar.clear()
    controller.shutdown_threads()
    app.processEvents()


@pytest.mark.parametrize("typed,name,left", [
    ("Hey Jarvis, what time is it", "Jarvis", "what time is it"),
    ("thanks jarvis", "Jarvis", "thanks"),
    ("Jarvisland is far", "Jarvis", "Jarvisland is far"),
])
def test_a_nickname_is_dropped_from_a_typed_line(typed, name, left):
    from babysitter.commands import strip_typed_name

    assert strip_typed_name(typed, name) == left
