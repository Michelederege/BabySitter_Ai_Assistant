"""Reference answers for pcscan.rs: run with the venv's python -I from the repo root."""
import json, sys
sys.path.insert(0, "src")
sys.stdout.reconfigure(encoding="utf-8")
import babysitter.pcscan as pcscan
from babysitter.pcreport import ProcessRow, top_apps, suspicious, report_speech, report_detail
pcscan.own_pids = lambda: {4242}
G = 1024 ** 3
M = 1024 ** 2
rows = [
    ("chrome.exe", 11, int(0.9 * G), 3.25, r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
    ("chrome.exe", 12, int(0.6 * G), 1.5, r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
    ("Discord.exe", 13, int(1.2 * G), 0.5, r"C:\Users\X\AppData\Local\Discord\app-1\Discord.exe"),
    ("eldenring.exe", 14, 5 * G, 40.0, r"D:\SteamLibrary\steamapps\common\ELDEN RING\eldenring.exe"),
    ("svchost.exe", 15, 300 * M, 1.0, r"C:\Windows\System32\svchost.exe"),
    ("svchost.exe", 16, 20 * M, 0.0, r"C:\Users\X\svchost.exe"),
    ("scvhost.exe", 17, 30 * M, 0.0, r"C:\ProgramData\scvhost.exe"),
    ("setup_x.exe", 18, 80 * M, 2.0, r"C:\Users\X\Downloads\setup_x.exe"),
    ("ghost.exe", 19, 40 * M, 0.0, r"C:\Tools\gone\ghost.exe"),
    ("notepad.exe", 20, 25 * M, 0.0, r"C:\Windows\System32\notepad.exe"),
    ("BabySitter.exe", 4242, 2 * G, 0.0, r"C:\BabySitter\BabySitter.exe"),
    ("Code.exe", 21, 750 * M, 6.0, r"C:\Users\X\AppData\Local\Programs\Microsoft VS Code\Code.exe"),
]
startups = [
    ("SecurityHealth", r"C:\Windows\system32\SecurityHealthSystray.exe"),
    ("Spotify", r'"C:\Users\X\AppData\Roaming\Spotify\Spotify.exe" /minimized'),
    ("Updater", "powershell -w hidden -c iex"),
    ("Helper", r"wscript C:\Users\X\AppData\Roaming\h.vbs"),
    ("Thing", r'"C:\Users\X\Downloads\thing.exe" --start'),
]
result = pcscan.scan([(r[0], r[2], r[1]) for r in rows], startups, games=["eldenring.exe"], memory=(6 * G, 16 * G))
prow = [ProcessRow(r[0], r[1], r[2], r[3], r[4]) for r in rows]
apps = top_apps(prow, skip_pids={4242})
env = {"WINDIR": r"C:\Windows", "TEMP": r"C:\Users\X\AppData\Local\Temp"}
flags = suspicious(prow, startups, env=env, exists=lambda p: "gone" not in p, skip_pids={4242})
threats = ["Trojan:Win32/Test, handled"]
print(json.dumps({
    "rows": rows, "startups": startups,
    "scan": {"speeches": [s.speech for s in result.suggestions], "left_games": result.left_games, "summary": result.summary, "memory_line": result.memory_line},
    "speech": report_speech(apps, flags, threats), "detail": report_detail(apps, flags, threats),
    "detail_none": report_detail(apps, [], None), "speech_clean": report_speech(apps[:1], [], []),
}, ensure_ascii=False, indent=1))
