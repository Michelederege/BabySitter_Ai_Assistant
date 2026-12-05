"""Reference answers for suggest.rs. Run with the venv's python -I from the repo root."""
import json, os, sys, tempfile
os.environ["BABYSITTER_DATA_DIR"] = tempfile.mkdtemp()
sys.path.insert(0, "src")
sys.stdout.reconfigure(encoding="utf-8")
from babysitter.suggest import accept, confirm_line, looks_like_action
lines = [c["t"] for c in json.load(open("rust/testdata/intent_cases.json", encoding="utf-8"))]
lines += ["put dentist on Friday at 3", "make a note that the gate code is 4412", "block out 4 pm for studying",
          "i have soccer practice tomorrow at 5", "what's the capital of France", "wake me at 6:30",
          "my locker code is 1234", "dentist appointment on monday at 10", "i gotta call mom later"]
pairs = [
    ("put dentist on Friday at 3", "remind me on Friday at 3:00 pm to go to the dentist"),
    ("make a note that the gate code is 4412", "remember that the gate code is 4412"),
    ("block out 4 pm for studying", "remind me at 4:00 pm to study"),
    ("schedule my haircut", "remind me tomorrow at 9:00 am to get a haircut"),
    ("give me 10 minutes", "set a timer for 10 minutes"),
    ("i want to remember my bike lock is 0420", "remember that the bike lock code is 0420"),
    ("i want to remember my bike lock is 0420", "remember that the moon is cheese"),
    ("add running to my goals", "add a goal to run every day"),
    ("start tracking homework", "start a task called homework"),
    ("open notepad for me", "open notepad"),
    ("wake me tomorrow at 6:30", "remind me tomorrow at 6:30 pm to wake up"),
]
print(json.dumps({
    "looks": [[t, looks_like_action(t)] for t in lines],
    "accept": [[h, c, (confirm_line(p) if (p := accept(h, c)) else "")] for h, c in pairs],
}, ensure_ascii=False))
