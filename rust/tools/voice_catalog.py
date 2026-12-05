"""The voice list, model packs and narrators for the Rust app, exported from the Python app's own tables.
Run with the venv's python -I from the repo root: writes rust/data/voices.json."""
import json
import sys
from dataclasses import asdict

sys.path.insert(0, "src")
from babysitter import ownvoice
from babysitter.modelpacks import PACKS
from babysitter.narrators import NARRATORS
from babysitter.plugins.voice.clone_voice import CHATTERBOX, NEEDS_MIB, PACKAGES, TORCH_INDEX
from babysitter.ui.pages.voice_page import ALL_VOICES
from babysitter.voice_catalog import catalog

out = {
    "voices": [asdict(v) for v in catalog()],
    "order": [[accent, name, engine, where] for accent, name, engine, where in ALL_VOICES],
    "packs": [
        {"id": p.id, "label": p.label, "kind": p.kind, "size_mb": p.size_mb, "archive": list(p.archive) if p.archive else None,
         "files": [list(f) for f in p.files], "base": p.base, "note": p.note}
        for p in PACKS.values()
    ],
    "narrators": [asdict(n) for n in NARRATORS],
    "own": {"id": ownvoice.OWN_ID, "name": ownvoice.OWN_NAME, "passage": ownvoice.PASSAGE, "consent": ownvoice.CONSENT,
            "seconds": ownvoice.RECORD_SECONDS},
    "chatterbox": {"needs_mib": NEEDS_MIB, "torch_index": TORCH_INDEX, "torch": list(PACKAGES), "packages": list(CHATTERBOX)},
}
with open("rust/data/voices.json", "w", encoding="utf-8") as f:
    json.dump(out, f, ensure_ascii=False, indent=1)
print(len(out["voices"]), "voices,", len(out["packs"]), "packs,", len(out["narrators"]), "narrators")
