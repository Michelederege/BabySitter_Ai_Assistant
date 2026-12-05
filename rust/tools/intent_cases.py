"""Reference answers of intents.match_tool for the Rust port.
Run: python -I rust/tools/intent_cases.py rust/testdata/intent_cases.json
"""
import json
import os
import sys
import tempfile
from pathlib import Path

os.environ["BABYSITTER_DATA_DIR"] = tempfile.mkdtemp(prefix="bs-intents-")
ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "src"))

from babysitter.intents import match_tool  # noqa: E402

EXTRA = """what's the weather
what is the weather like in Milan tomorrow
weather in new york
how's the weather today
forecast for leeds this week
temperature outside
is it going to rain tomorrow
will it snow in Oslo tonight
do I need an umbrella today
what's it like outside
is it cold outside
how cold is it
rain today
my town is Leeds
I live in San Francisco
set the weather to rome
Search the web for best rust books
web search for cheap flights to Rome
Google how to fix a tap
google it
search online for flights
look up photosynthesis for my essay
find a source for climate change effects.
find sources for the French revolution for this paper
search youtube for lofi music
search tiktok for cooking hacks
Search Reddit for keyboard advice
search bing for cats
read the comments on https://www.tiktok.com/@a/video/1
comments on https://reddit.com/r/x/comments/1
comment themes https://example.com/post
check my search credits
how many credits
outlier posts about ai tools
creator notes for @someone
trends about
product demand for standing desks
what are the ad libraries for meta
hey babysitter search the web for rust
please google the weather
WEATHER
What's the weather in St. Louis?""".split("\n")

def main(out: str) -> None:
    here = Path(__file__).resolve().parent.parent / "testdata"
    lines = EXTRA + [c["text"] for c in json.loads((here / "quick_cases.json").read_text(encoding="utf-8"))]
    rows, seen = [], set()
    for t in lines:
        if t in seen:
            continue
        seen.add(t)
        m = match_tool(t)
        rows.append({"t": t, "m": None if m is None else [m.kind, m.action_id, m.query, m.ask, m.summary]})
    Path(out).write_text(json.dumps(rows, ensure_ascii=False, indent=0), encoding="utf-8")
    print(len(rows), "lines,", sum(1 for r in rows if r["m"]), "match a tool")

if __name__ == "__main__":
    main(sys.argv[1])
