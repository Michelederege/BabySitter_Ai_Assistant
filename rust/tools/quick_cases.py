import ast, json, os, sys, glob
os.environ["BABYSITTER_NO_OPEN"] = "1"
import tempfile; os.environ["BABYSITTER_DATA_DIR"] = tempfile.mkdtemp(prefix="bs-ref-")
sys.path.insert(0, r"C:\BabySitter\src")
from datetime import datetime
import babysitter.commands as c
from babysitter.goals import goal_followup
lines = set()
for path in glob.glob(r"C:\BabySitter\tests\*.py") + glob.glob(r"C:\BabySitter\tests\voice_sim\*.py"):
    try:
        tree = ast.parse(open(path, encoding="utf-8").read())
    except Exception:
        continue
    for node in ast.walk(tree):
        if isinstance(node, ast.Constant) and isinstance(node.value, str):
            s = node.value
            if 1 <= len(s) <= 120 and "\n" not in s and any(ch.isalpha() for ch in s) and not s.startswith(("_", "babysitter", "C:", "http")):
                lines.add(s)
d = json.load(open(r"C:\BabySitter\rust\data\commands.json", encoding="utf-8"))
for k, v in d.items():
    if isinstance(v, list) and all(isinstance(x, str) for x in v):
        lines.update(v)
    if k == "_SAME_AS":
        lines.update(v.keys()); lines.update(v.values())
cases = []
for line in sorted(lines):
    try:
        q = c.match_quick_command(line)
        f = goal_followup(line, [], "")
    except Exception as e:
        continue
    now = datetime(2026, 6, 10, 10, 0, 0).astimezone()
    lw = c.when_from(line, now)
    cases.append({
        "text": line,
        "q": None if q is None else [q.kind, q.speech, q.detail, q.seconds, q.when],
        "f": None if f is None else [f.kind, f.detail],
        "lead": c.strip_lead(line),
        "spoken": c.spoken_forms(line),
        "when_offset": None if lw is None else int((lw - now).total_seconds()),
        "q_when_offset": None if (q is None or not q.when) else int((datetime.fromisoformat(q.when) - datetime.now().astimezone()).total_seconds()),
    })
json.dump(cases, open(sys.argv[1], "w", encoding="utf-8"), ensure_ascii=False, indent=0)
print(len(cases))
