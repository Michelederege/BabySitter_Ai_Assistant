"""Follow-up listening (0.36.1): the glitches heard in testing, simulated.

The microphone hears BabySitter's own voice (echo cancellation is off by
default), "okay, thank you" read as a yes, a sentence begun late in the window
was dropped, and an unclear keyword-free line made it ask aloud again.
"""

import pytest

from babysitter.plugins.voice.keyword import ECHO_TAIL_SECONDS, ListenWindow
from babysitter.plugins.voice.speech import followup_phrase, is_thanks, more_answer


class _Clock:
    def __init__(self) -> None:
        self.t = 100.0

    def __call__(self) -> float:
        return self.t


def _window():
    clock = _Clock()
    return ListenWindow(now=clock), clock


def test_its_own_last_sentence_is_thrown_away_when_the_voice_stops():
    window, clock = _window()
    for _ in range(20):                      # BabySitter talking
        assert window.chunk(True, False, True) == "feed"
        clock.t += 0.05
    # The voice stops and the follow-up window opens in the same moment.
    assert window.chunk(False, True, True) == "reset"
    clock.t += 0.05
    assert window.chunk(False, True, True) == "skip"        # the room's echo
    clock.t += ECHO_TAIL_SECONDS
    assert window.chunk(False, True, True) == "feed"
    assert window.finish(True) == (True, True)              # his own words count


def test_a_line_heard_while_it_was_talking_never_counts_without_the_keyword():
    window, clock = _window()
    window.chunk(True, False, True)
    clock.t += 0.05
    assert window.finish(False) == (False, False)           # e.g. its own "No, ..." is not his no
    window.chunk(True, False, True)
    assert window.finish(True) == (False, False)


def test_after_talking_over_it_his_words_are_kept():
    window, clock = _window()
    window.chunk(True, False, True)
    window.barged()
    clock.t += 0.1
    assert window.chunk(False, False, True) == "feed"       # no reset: these are his words


def test_a_sentence_started_inside_the_window_counts_after_it_closes():
    window, clock = _window()
    clock.t += 9.0
    assert window.chunk(False, True, True) == "feed"        # second 9: he starts talking
    clock.t += 3.0                                          # the window closed meanwhile
    assert window.finish(False) == (True, True)


def test_a_sentence_started_after_the_window_does_not_count():
    window, clock = _window()
    window.chunk(False, True, False)                        # window open, only quiet
    clock.t += 11.0
    window.chunk(False, False, True)
    assert window.finish(False) == (False, True)


def test_a_late_start_is_not_kept_forever():
    window, clock = _window()
    window.chunk(False, True, True)
    clock.t += 30.0
    assert window.finish(False)[0] is False


def test_each_sentence_starts_fresh():
    window, clock = _window()
    window.chunk(False, True, True)
    window.finish(True)
    assert window.finish(False) == (False, True)


@pytest.mark.parametrize("line", ["Okay, thank you.", "thanks", "thank you so much", "cool, got it", "perfect thanks",
                                  "got it", "okay cool thanks", "that helps thanks", "awesome", "makes sense thanks"])
def test_thanks_closes_the_conversation(line):
    assert is_thanks(line)
    assert followup_phrase(line) == ""
    assert more_answer(line) == "no"


@pytest.mark.parametrize("line,more", [
    ("yes thanks", "yes"), ("yes please", "yes"), ("okay", "yes"), ("sure thank you", "yes"),
    ("okay so what about the ram", None), ("thanks but how do I fix it", None),
])
def test_yes_and_real_questions_are_not_thanks(line, more):
    assert not is_thanks(line)
    assert more_answer(line) == more


@pytest.fixture
def window_shell(tmp_path, monkeypatch):
    from PySide6.QtWidgets import QApplication

    monkeypatch.setenv("BABYSITTER_DATA_DIR", str(tmp_path))
    app = QApplication.instance() or QApplication([])
    import babysitter.ui.shell as shell_module
    from babysitter.controller import Controller

    controller = Controller()
    shell = shell_module.Shell(controller)
    controller.power.state = "on"
    spoken: list = []
    sent: list = []
    monkeypatch.setattr(shell, "_speak", lambda text, *a, **k: spoken.append(text))
    monkeypatch.setattr(shell, "_send_heard", lambda: sent.append(shell._pending_line))
    monkeypatch.setattr(shell, "_hearing_ready", lambda: False)
    shell.said, shell.sent = spoken, sent
    try:
        yield shell
    finally:
        shell._filler.stop()
        shell.registrar.clear()
        controller.shutdown_threads()
        shell.window.close()
        app.processEvents()


def test_the_listener_knows_when_babysitter_is_talking(window_shell):
    shell = window_shell
    shell._speaking = True
    assert shell._listener.speaking() is True
    shell._speaking = False
    assert shell._listener.speaking() is False


def test_an_unclear_follow_up_is_skipped_quietly(window_shell):
    shell = window_shell
    shell._line_unsure = True
    shell._keyword_phrase("something muffled over there")
    assert shell.said == [] and shell.sent == []


def test_an_unclear_line_with_the_wake_word_is_still_asked_again(window_shell):
    shell = window_shell
    shell._line_unsure = True
    keyword = shell.controller.settings.keyword
    shell._keyword_phrase(f"{keyword} something muffled")
    assert shell.said == ["I didn't catch that clearly. Say it once more."]
