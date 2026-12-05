"""Reference answers for home.rs. Run with the venv's python -I from the repo root."""
import json, sys
sys.path.insert(0, "src")
sys.stdout.reconfigure(encoding="utf-8")
import babysitter.home as home
states = [
    {"entity_id": "light.kitchen", "state": "off", "attributes": {"friendly_name": "Kitchen Light"}},
    {"entity_id": "light.bedroom_lamp", "state": "on", "attributes": {"friendly_name": "Bedroom Lamp"}},
    {"entity_id": "switch.desk_fan_plug", "state": "off", "attributes": {"friendly_name": "Desk fan plug"}},
    {"entity_id": "fan.living_room", "state": "off", "attributes": {}},
    {"entity_id": "cover.garage_door", "state": "closed", "attributes": {"friendly_name": "Garage Door"}},
    {"entity_id": "media_player.spotify", "state": "paused", "attributes": {"friendly_name": "Spotify"}},
    {"entity_id": "media_player.kitchen_speaker", "state": "playing", "attributes": {"friendly_name": "Kitchen speaker"}},
    {"entity_id": "sensor.temp", "state": "21", "attributes": {"friendly_name": "Temp"}},
]
class R:
    def __init__(self, data): self.data = data; self.status = 200
    def read(self, n): return json.dumps(self.data).encode()
    def __enter__(self): return self
    def __exit__(self, *a): return False
ents = home.list_entities("http://192.168.1.5:8123", "t" * 30, opener=lambda req, timeout: R(states))
phrases = ["turn on the kitchen light", "turn off the lights in the bedroom", "switch the desk fan on", "turn on the living room fan",
           "turn on the garage", "turn off the garage door", "play music", "next song", "turn the music down", "turn on the ai",
           "turn off it", "turn on the porch", "switch on my bedroom lamp", "turn the kitchen on", "pause the music"]
def show(p):
    c = home.plan(p, ents)
    return f"{c.domain}|{c.service}|{c.entity_id}|{c.ask}" if c else ""
urls = ["homeassistant.local:8123", "http://192.168.1.10:8123/", "https://10.0.0.2", "homeassistant", "http://user:pw@192.168.1.2",
        "8.8.8.8", "http://172.20.1.1:8123", "http://172.40.1.1", "ftp://192.168.1.1", "", "http://[fe80::1]:8123", "127.0.0.1:8123"]
def url(u):
    try: return home.clean_base_url(u)
    except home.HomeError as e: return "ERR " + str(e)
print(json.dumps({"states": states, "plans": [[p, show(p)] for p in phrases], "urls": [[u, url(u)] for u in urls]}, ensure_ascii=False, indent=1))
