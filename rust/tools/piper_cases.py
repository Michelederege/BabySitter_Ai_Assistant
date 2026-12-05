"""Reference clauses for the Piper port: espeakbridge.get_phonemes and the final ids.
Run with the venv's python -I from the repo root."""
import json
import sys

sys.stdout.reconfigure(encoding="utf-8")
from piper import espeakbridge
from piper.phonemize_espeak import ESPEAK_DATA_DIR, EspeakPhonemizer
from piper.phoneme_ids import phonemes_to_ids

espeakbridge.initialize(str(ESPEAK_DATA_DIR))
rows = json.load(open("rust/testdata/phoneme_cases.json", encoding="utf-8"))
texts = []
for r in rows:
    t = r[0] if isinstance(r, list) else r.get("text") or r.get("t")
    if isinstance(t, str) and t.strip():
        texts.append(t)
texts = texts[::12][:420]
texts += [
    "Hello there. How are you? Great!", "Wait: one, two; three.", "It's 3.14 and Dr. Smith is in.", "No punctuation at the end",
    "Really?! Yes...", "Mr. and Mrs. Jones live at 221B Baker St.", "e.g. this, i.e. that.", "\"Quoted,\" she said.",
    "Line one\nLine two.", "It costs $5.99 — cheap!", "(In brackets.) After.", "Okay… so.",
]
out = []
for voice in ["en-us", "en-gb-x-rp"]:
    for t in texts:
        espeakbridge.set_voice(voice)
        clauses = [list(c) for c in espeakbridge.get_phonemes(t)]
        sentences = EspeakPhonemizer().phonemize(voice, t)
        out.append({"voice": voice, "text": t, "clauses": clauses, "sentences": sentences, "ids": [phonemes_to_ids(s) for s in sentences]})
print(json.dumps(out, ensure_ascii=False))
