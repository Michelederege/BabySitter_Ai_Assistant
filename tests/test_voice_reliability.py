"""Voice command reliability, measured by simulation (0.35.4).

tests/voice_sim/simulate.py says every command many ways (plain, casual,
vague, niche), each the way a hearing engine writes it (Whisper's "p.m.",
Parakeet's "PM", a small model's "six thirty p m"), with and without the wake
word and with fillers, and reads each line the way a spoken line is read.
It reports how often the command is followed, missed (sent to the chat), or
wrong (a different action, or the wrong time).

Three sets: the one the fixes were tuned on, and two held out (written
without looking at what the reader does; the second was never used to tune
anything). Before 0.35.4 they scored 81.9%, 58.5% and 47.5%.
"""

import re
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
SIM = ROOT / "tests" / "voice_sim" / "simulate.py"


def _run(tmp_path, cases: str = "") -> tuple[float, float, float]:
    args = [sys.executable, str(SIM), str(tmp_path / "misses.json")]
    if cases:
        args.append(str(ROOT / "tests" / "voice_sim" / cases))
    out = subprocess.run(args, cwd=ROOT, capture_output=True, text=True, timeout=600, env={"PYTHONPATH": str(ROOT / "src"), **__import__("os").environ})
    assert out.returncode == 0, out.stderr[-2000:]
    commands = re.search(r"all commands\s+\d+\s+([\d.]+)%\s+([\d.]+)%\s+([\d.]+)%", out.stdout)
    chat = re.search(r"chat \(no command\)\s+\d+\s+([\d.]+)%", out.stdout)
    assert commands and chat, out.stdout[-2000:]
    return float(commands.group(1)), float(commands.group(3)), float(chat.group(1))


@pytest.mark.parametrize("cases,least", [("", 97.0), ("heldout1.py", 92.0), ("heldout2.py", 95.0)])
def test_spoken_commands_are_followed_and_never_wrong(tmp_path, cases, least):
    followed, wrong, chat_kept = _run(tmp_path, cases)
    assert followed >= least, f"{cases or 'tuning set'}: {followed}% followed, needs {least}%"
    assert wrong == 0.0, f"{cases or 'tuning set'}: {wrong}% of commands did the wrong thing"
    # Chat lines that set off a command: only the accepted, harmless ones (they ask first).
    assert chat_kept >= 94.0
