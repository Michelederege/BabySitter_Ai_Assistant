"""Reference answers of the keyword matching in plugins/voice/keyword.py.
Run: python -I rust/tools/keyword_cases.py rust/testdata/keyword_cases.json
"""
import json
import os
import sys
import tempfile
from pathlib import Path

os.environ["BABYSITTER_DATA_DIR"] = tempfile.mkdtemp(prefix="bs-keyword-")
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))

import babysitter.plugins.voice.keyword as kw  # noqa: E402

PHRASES = """baby sitter what time is it
hey babysitter set a timer for five minutes
babysitter
hey baby sitter
okay babysitter remind me to stretch
kari what time is it
hey kari what's the weather
corey what time is it
hey corey turn off
carly set a timer
he car what time is it
hey car what time is it
carry the box upstairs
curry for dinner tonight
clear the timer
car keys are on the table
hey scan my pc
hey can you help
call corey later
jarvis open the notes
hey jarvis what's up
okay jarvis
jervis read this
computer lights on
hey computer
the computer is slow
Kari, what time is it?
Kari've got a question
Kary what's up
Karri set a timer
Hey Kari, set a timer for 10 minutes.
Good morning, Kari
thanks Kari
Thanks, Jarvis.
Baby sitter, what's on my schedule?
Babysitter remind me at 6 to call mom.
what time is it babysitter
what is the time
[unk] babysitter what time
hello kari
a kari stop
hay kari
hey hey kari
kyrie play some music
""".strip().split("\n")

def main(out: str) -> None:
    here = Path(__file__).resolve().parent.parent / "testdata"
    lines = PHRASES + [c["text"] for c in json.loads((here / "quick_cases.json").read_text(encoding="utf-8"))[:800]]
    rows = []
    for nick in ["", "Kari", "Jarvis"]:
        kw._nickname_tokens = (lambda n: (lambda: kw._tokens(n)))(nick)
        for keyword in ["baby sitter", "kari", "hey jarvis", "computer"]:
            for t in lines:
                rows.append({"t": t, "k": keyword, "n": nick, "c": kw.command_after_keyword(t, keyword),
                             "f": kw.first_word_is_name(t, keyword), "s": kw.strip_wake(t, keyword)})
    Path(out).write_text(json.dumps(rows, ensure_ascii=False), encoding="utf-8")
    print(len(rows), "rows,", sum(1 for r in rows if r["c"] is not None), "wake")

if __name__ == "__main__":
    main(sys.argv[1])
