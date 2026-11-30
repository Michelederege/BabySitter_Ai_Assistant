"""Very low (0.35.7): a small model that stays loaded beside a demanding game."""

import pytest

from babysitter import intelligence
from babysitter.gamebudget import ORDER, GameBudget, fitting_level, small_fits
from babysitter.intelligence import MODES, VERY_LOW_MODEL, mark_installed, model_ready
from babysitter.vram import VERY_LOW_MIB


@pytest.fixture(autouse=True)
def _nothing_installed():
    mark_installed([])
    yield
    mark_installed([])


def test_very_low_is_the_smallest_level_and_fits_in_two_and_a_half_gigabytes():
    mode = MODES["very_low"]
    assert mode.model == VERY_LOW_MODEL == "qwen3.5:2b"
    assert mode.vram_mib == VERY_LOW_MIB <= 2560
    assert ORDER[-1] == "very_low"
    assert mode.vram_mib < MODES["low"].vram_mib


def test_game_mode_never_steps_down_to_a_model_that_isnt_downloaded():
    assert fitting_level("low", 3000) is None
    mark_installed(["qwen3.5:9b"])
    assert not model_ready(VERY_LOW_MODEL)
    assert fitting_level("medium", 3000) is None
    mark_installed(["qwen3.5:9b", "qwen3.5:2b"])
    assert fitting_level("medium", 3000) == "very_low"
    assert fitting_level("low", 7000) == "low"
    assert fitting_level("low", 2000) is None  # not even Very low fits


def _reading(budget, *, busy, room_used, loaded="low", chosen="low"):
    action = None
    for _ in range(3):  # a reading must hold for three checks
        action = budget.decide(
            game="cs2.exe", state="on", chosen=chosen, loaded=loaded,
            gpu=(12282, room_used, 0 if loaded is None else 0), ram_free=8 * 1024 ** 3, game_busy=busy,
        )
    return action


def test_a_busy_game_keeps_very_low_instead_of_losing_the_ai():
    mark_installed(["qwen3.5:9b", "qwen3.5:2b"])
    action = _reading(GameBudget(), busy=97.0, room_used=8700)
    assert action.kind == "lower" and action.level == "very_low"
    assert "Very low" in action.reason


def test_without_the_small_model_a_busy_game_still_gets_game_mode():
    action = _reading(GameBudget(), busy=97.0, room_used=8700)
    assert action.kind == "game"


def test_already_on_very_low_a_busy_game_changes_nothing():
    mark_installed(["qwen3.5:2b"])
    action = _reading(GameBudget(), busy=97.0, room_used=8700, loaded="very_low")
    assert action.kind == "none"


def test_no_room_even_for_very_low_means_game_mode():
    mark_installed(["qwen3.5:2b"])
    assert not small_fits(1500)
    action = _reading(GameBudget(), busy=97.0, room_used=11000)
    assert action.kind == "game"


def test_a_download_marks_the_model_ready():
    assert not model_ready("qwen3.5:2b")
    intelligence.add_installed("qwen3.5:2b")
    assert model_ready("qwen3.5:2b")


def test_very_low_can_be_picked_and_saved(tmp_path, monkeypatch):
    monkeypatch.setenv("BABYSITTER_DATA_DIR", str(tmp_path))
    from babysitter.settings import load_settings, save_settings

    settings = load_settings()
    settings.intelligence = "very_low"
    save_settings(settings)
    assert load_settings().intelligence == "very_low"
