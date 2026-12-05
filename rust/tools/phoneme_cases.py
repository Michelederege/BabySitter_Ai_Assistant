"""Reference phonemes for the Rust Kokoro port: the spoken pieces from
testdata/speech_cases.json plus hand-made lines, phonemized exactly as
kokoro-onnx 0.6.1 does it (phonemizer + espeak-ng, punctuation kept, stress kept).

Run: python -I rust/tools/phoneme_cases.py rust/testdata/phoneme_cases.json
"""
import json
import sys
from pathlib import Path

from kokoro_onnx.tokenizer import Tokenizer

HERE = Path(__file__).resolve().parent
EXTRA = [
    "Hello, my world!", "It's 10:56 AM on Saturday, December 5.", "Pi is about 3.14, and a thousand is 1,000.",
    'She said "go home" and left.', "The (quick) brown fox [jumps] {over} the dog.", "Wait... what?",
    "Well — maybe; maybe not: who knows?", "¡Hola! ¿Qué tal?", "Line one\nLine two", "  spaced   out  ",
    "Open Device Manager, find your Wi-Fi adapter, right-click it.", "Run netsh winsock reset, then restart.",
    "I'll remind you to drink water at 11:06 AM, even if the AI is off.", "C++ and C# are languages.",
    "e.g. this, i.e. that", "Mr. Smith's 2nd car costs $20,000.", "«Bonjour»", "“Quoted” words",
    "Use 'single quotes' too.", "Okay.", "Hmm", "...", "", "100%", "A-B-C", "it is 5:30pm", "word, word, word.",
]

def main(out: str) -> None:
    cases = json.loads((HERE.parent / "testdata" / "speech_cases.json").read_text(encoding="utf-8"))["cases"]
    seen, lines = set(), []
    for line in EXTRA + [p for c in cases for key in ("chunks", "chunks2") for p in (c.get(key) or [])]:
        if isinstance(line, str) and line not in seen:
            seen.add(line)
            lines.append(line)
    tok = Tokenizer()
    rows = []
    for line in lines:
        rows.append({"t": line, "us": tok.phonemize(line, "en-us"), "gb": tok.phonemize(line, "en-gb") if len(rows) < 300 else None})
    Path(out).write_text(json.dumps(rows, ensure_ascii=False, indent=0), encoding="utf-8")
    print(len(rows), "lines")

if __name__ == "__main__":
    main(sys.argv[1])
