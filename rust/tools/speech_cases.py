import ast, json, os, sys, glob
os.environ["BABYSITTER_NO_OPEN"] = "1"
import tempfile; os.environ["BABYSITTER_DATA_DIR"] = tempfile.mkdtemp(prefix="bs-ref-")
sys.path.insert(0, r"C:\BabySitter\src")
from datetime import datetime
from babysitter.plugins.voice import speech as sp
from babysitter import knowledge as kn, techref as tr, writing as wr, ollama as ol
texts = set()
for path in glob.glob(r"C:\BabySitter\tests\*.py") + glob.glob(r"C:\BabySitter\tests\voice_sim\*.py"):
    try:
        tree = ast.parse(open(path, encoding="utf-8").read())
    except Exception:
        continue
    for node in ast.walk(tree):
        if isinstance(node, ast.Constant) and isinstance(node.value, str):
            s = node.value
            if 2 <= len(s) <= 3000 and any(ch.isalpha() for ch in s) and not s.startswith(("babysitter.", "C:\\")):
                texts.add(s)
texts = sorted(texts)
now = datetime(2026, 12, 5, 9, 30).astimezone()
cases = []
prev = ""
for s in texts:
    try:
        c = {
            "t": s,
            "plain": sp.plain_speech(s), "first": sp.first_sentence(s), "closed": sp.closed_lead(s),
            "var": list(sp.voice_and_rest(s)), "vard": list(sp.voice_and_rest(s, detailed=True)),
            "speak": sp.speakable(s), "chunks": sp.speech_chunks(s, quick_start=True), "chunks2": sp.speech_chunks(s, limit=120),
            "offer": sp.trim_closing_offer(s), "question": sp.trim_closing_question(s),
            "filler": sp.is_filler_sound(s), "more": sp.more_answer(s), "follow": sp.followup_phrase(s),
            "thanks": sp.is_thanks(s), "detail": sp.detail_speech(s), "remember": sp.remembered_reply(s),
            "goon": sp.go_on_prompt(s, "Want more?"), "goon2": sp.go_on_prompt(s, "It is red."),
            "unread": sp.unread_detail(sp.first_sentence(s), s), "rest_after": sp.rest_after_lead(sp.first_sentence(s), sp.plain_speech(s)),
            "near": sp.near_repeat(s, prev), "near2": sp.near_repeat(s, s.replace(" the ", " a ", 1)),
            "lead_ok": sp.lead_allowed(s, prev), "beat": sp.beat_after_opener(s),
            "copy": wr.wants_copy_text(s), "split": list(wr.split_copy(s)), "own": kn.own_words(s),
            "ref": kn.reference_note(s), "fact": kn.fact_check_note(s), "recent": kn.recent_note(s, "December 05, 2026", 2026),
            "topics": tr.topics(s), "tech": tr.technician_note(s, [{"role": "user", "content": prev}], 2),
            "msg": ol.chat_messages(s, [{"role": "user", "content": prev}, {"role": "assistant", "content": "Okay."}], now=now, facts=["a", "b", "c"], context_note="desk")[-1]["content"],
            "tokens": ol.reply_tokens(s, [], 4096),
            "prev": prev,
        }
    except Exception as e:
        continue
    cases.append(c)
    prev = s
json.dump({"sys": ol.system_prompt("Be brief."), "cases": cases}, open(sys.argv[1], "w", encoding="utf-8"), ensure_ascii=False)
print(len(cases))
