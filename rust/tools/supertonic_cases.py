"""Reference text clean-up and chunks for the Supertonic port. Run with the venv's python -I from the repo root."""
import json
import sys

sys.stdout.reconfigure(encoding="utf-8")
from supertonic.core import UnicodeProcessor
from supertonic.utils import chunk_text

proc = UnicodeProcessor.__new__(UnicodeProcessor)  # only the text steps; no indexer needed
rows = json.load(open("rust/testdata/phoneme_cases.json", encoding="utf-8"))
texts = [r[0] if isinstance(r, list) else r.get("text") or r.get("t") for r in rows][::9][:600]
texts += [
    "Hello 😀 world!!", "“Smart” quotes — and ‘single’ ones", "a_b|c/d#e [x]", "e.g., this; i.e., that", "Hi , there . Ok ?",
    "He said \"\"hi\"\"", "Mr. Smith met Dr. Jones. They talked! Was it fun? Yes.", "No ending", "Ends with »", "© 2026 ♥ test\\",
    "Café naïve résumé", "→ next ← back", "x@y.com", "Para one.\n\nPara two is here.", "A. B. Cee went home. Then left.",
    " ".join(["This is sentence number %d." % i for i in range(40)]),
]
out = [{"text": t, "pre": proc._preprocess_text(t, "en"), "chunks": chunk_text(t)} for t in texts if isinstance(t, str) and t.strip()]
print(json.dumps(out, ensure_ascii=False))
