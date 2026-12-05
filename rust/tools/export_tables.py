import json, os, sys, re, importlib
os.environ["BABYSITTER_NO_OPEN"] = "1"
os.environ["QT_QPA_PLATFORM"] = "offscreen"
sys.path.insert(0, r"C:\BabySitter\src")
outdir = sys.argv[1]

def conv(v, depth=0):
    if isinstance(v, re.Pattern):
        return {"__re__": v.pattern, "i": bool(v.flags & re.IGNORECASE)}
    if isinstance(v, (str, int, float, bool)) or v is None:
        return v
    if isinstance(v, (set, frozenset)):
        items = [conv(x, depth + 1) for x in v]
        try:
            return sorted(items)
        except TypeError:
            return items
    if isinstance(v, (list, tuple)):
        return [conv(x, depth + 1) for x in v]
    if isinstance(v, dict):
        if all(isinstance(k, (str, int)) for k in v):
            return {str(k): conv(x, depth + 1) for k, x in v.items()}
        return [[conv(k), conv(x)] for k, x in v.items()]
    raise TypeError(type(v))

for mod in sys.argv[2:]:
    m = importlib.import_module("babysitter." + mod)
    out = {}
    for name, v in vars(m).items():
        if name.startswith("__") or callable(v) and not isinstance(v, re.Pattern):
            continue
        if type(v).__module__ not in ("builtins", "re") :
            continue
        try:
            out[name] = conv(v)
        except TypeError:
            pass
    path = os.path.join(outdir, mod.replace(".", "_") + ".json")
    json.dump(out, open(path, "w", encoding="utf-8"), indent=1, ensure_ascii=False)
    print(mod, len(out))
